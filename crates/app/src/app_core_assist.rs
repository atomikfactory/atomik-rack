//! The assistant's proposals on the app core: draft, preview, accept, reject (see
//! [`crate::assist`] for the model of it).
//!
//! * **Draft** ([`AppCore::assist_propose`]) compiles the ops on a copy of the song and keeps
//!   the proposal; the live song is not touched. It works while recording and while another
//!   proposal is previewed (the copy is the song as it was before that preview).
//! * **Preview** ([`AppCore::assist_preview`]) applies the compiled commands as a trial of the
//!   document, through the same command path as a user's edit (so the engine, the views and the
//!   sync see it as any change); no undo step exists until it is accepted.
//! * **Accept** ([`AppCore::assist_accept`]) commits the trial as one undo step named
//!   `Assistant` ([`atomik_model::ASSISTANT_LABEL`]); the app remembers the proposal's title for
//!   that step ([`AppCore::assist_step_title`], the Undo History rows). Without a preview it
//!   applies and commits at once. With a subset of items it applies those and what they depend
//!   on.
//! * Any edit of the user's, an undo or a redo, a patch audition, a stretch drag or a new
//!   recording ends the preview ([`AppCore::end_assist_preview`]): the song and the redo history
//!   are put back, and the proposal stays.
//! * **Stale**: when the song's revision is not the one the proposal was drafted against, its
//!   ops are compiled again against the song as it is. They still apply: the report carries a
//!   note and the fresh diff. They do not: the proposal is marked stale with the reason.
//!
//! Preview and accept are refused while recording and work while playing.

use super::*;
use crate::assist::tools::Revision;
use crate::assist::{
    AssistError, AssistReport, MAX_NOTES, MAX_PER_REQUEST, Note, Preview, ProposalDraft,
    ProposalEntry, ProposalItem, Status, Touches, check_items, closure,
};
use atomik_model::assist_compile::{
    CompileEnv, Compiled, RefTable, Touches as CompiledTouches, compile_ops,
};
use atomik_model::{ASSISTANT_LABEL, compare_docs};

/// What compiling some items made.
pub(super) struct Built {
    /// The copy of the song the commands were applied to: the song after them.
    pub(super) after: Document,
    pub(super) compiled: Compiled,
    /// The `$refs` of the items before this one and of this one.
    pub(super) refs: RefTable,
}

/// A proposal ready to apply: the items to go in and what they do.
struct Prepared {
    todo: Vec<String>,
    built: Built,
    report: AssistReport,
}

impl<S: EngineSink> AppCore<S> {
    /// The assistant's proposals, drafts and aliases.
    pub fn assist(&self) -> &crate::assist::AssistState {
        &self.assist
    }

    /// Holds notes a generator drafted until a proposal applies them; the id (`draft:g1`) is
    /// what an op's `notes` names.
    pub fn assist_add_draft(&mut self, notes: Vec<atomik_model::assist_ops::NoteSpec>) -> String {
        self.assist.add_draft(notes)
    }

    /// Remembers what finding `id` (the id an analysis tool lists it under) fixes, so that an
    /// `apply_fix` op can name it. A finding listed again under the same id replaces the old one.
    pub fn assist_set_finding_fix(&mut self, id: &str, fix: crate::fix_batch::FindingFix) {
        self.assist.findings.set_fix(id, fix);
    }

    /// The song as the proposals see it: the document itself, or, while a proposal is previewed,
    /// the document as it was before the preview. With the revision it had then.
    ///
    /// Built once per document revision while a preview shows (see
    /// [`crate::assist::BaseSong`]), so reads at one revision share one copy.
    pub(super) fn assist_base(&self) -> crate::assist::BaseSong<'static> {
        let preview = self
            .assist
            .preview
            .as_ref()
            .filter(|_| self.document.in_trial());
        let key = (self.document.revision(), preview.map(|p| p.revision));
        self.assist.base.get(key, || match preview {
            Some(p) => {
                let mut base = self.document.clone();
                match base.cancel_trial() {
                    Ok(_) => (base, p.revision),
                    Err(_) => (Document::new(self.document.doc().clone()), p.revision),
                }
            }
            None => (
                Document::new(self.document.doc().clone()),
                self.document.revision(),
            ),
        })
    }

    /// The song the tools read: [`Self::assist_base`] while a preview shows, else the live
    /// document, borrowed (no copy).
    pub(super) fn assist_base_view(&self) -> crate::assist::BaseSong<'_> {
        if self.assist.preview.is_some() && self.document.in_trial() {
            self.assist_base()
        } else {
            crate::assist::BaseSong::live(&self.document)
        }
    }

    /// The chord lane the newest open proposal of `request` leaves, when it writes chords that
    /// are not in the song yet: the proposal's id and the song's harmony after its items that are
    /// not applied. `None` when no open proposal of the request changes the chord lane (or one
    /// no longer compiles). The generators that follow the chords use it.
    pub(crate) fn assist_drafted_harmony(
        &self,
        request: &str,
    ) -> Option<(String, atomik_model::Harmony)> {
        let base = self.assist_base();
        let revision = base.revision();
        for entry in self.assist.entries.iter().rev() {
            if entry.proposal.request != request || entry.status != Status::Open {
                continue;
            }
            let list: Vec<&ProposalItem> = entry
                .proposal
                .items
                .iter()
                .filter(|i| !entry.applied.contains(&i.id))
                .collect();
            let refs = if entry.proposal.base_revision == revision {
                entry.refs.clone()
            } else {
                RefTable::new()
            };
            let Ok(built) = self.assist_compile(base.document(), &list, refs) else {
                continue;
            };
            let harmony = &built.after.doc().song.harmony;
            if harmony.chords != base.rack().song.harmony.chords {
                return Some((entry.proposal.id.clone(), harmony.clone()));
            }
        }
        None
    }

    /// Compiles `items` in order on a copy of `base`, with `refs` from items already applied.
    pub(super) fn assist_compile(
        &self,
        base: &Document,
        items: &[&ProposalItem],
        mut refs: RefTable,
    ) -> Result<Built, String> {
        let mut after = Document::new(base.doc().clone());
        let library = crate::assist::AssistLibrary {
            ids: &self.assist.library,
            registry: &self.registry,
        };
        let findings = crate::assist::AssistFindings {
            fixes: self.assist.findings.fixes(),
        };
        let env = CompileEnv {
            registry: &self.registry,
            aliases: &self.assist.aliases,
            drafts: &self.assist.drafts,
            library: &library,
            findings: &findings,
        };
        let mut all = Compiled::default();
        for item in items {
            let c = compile_ops(&mut after, &env, &item.ops, &mut refs)
                .map_err(|e| format!("item `{}`: {e}", item.id))?;
            all.commands.extend(c.commands);
            all.touches.tracks.extend(c.touches.tracks);
            all.touches.devices.extend(c.touches.devices);
            all.touches.clips.extend(c.touches.clips);
            all.destructive |= c.destructive;
            all.notes += c.notes;
        }
        if all.notes > MAX_NOTES {
            return Err(format!(
                "a proposal writes at most {MAX_NOTES} notes (this one writes {})",
                all.notes
            ));
        }
        Ok(Built {
            after,
            compiled: all,
            refs,
        })
    }

    /// What a compile touched, by alias: only things that are in the song now. What the ops make
    /// has no alias yet and is not a touch (the card lists it under "What changes").
    fn assist_touches(&self, touched: &CompiledTouches) -> Touches {
        let aliases = &self.assist.aliases;
        Touches {
            tracks: touched
                .tracks
                .iter()
                .filter_map(|k| aliases.track_alias(k))
                .collect(),
            devices: touched
                .devices
                .iter()
                .filter_map(|k| aliases.device_alias(k))
                .collect(),
            clips: touched
                .clips
                .iter()
                .filter_map(|c| aliases.clip_alias(*c))
                .collect(),
        }
    }

    /// Checks the items of a draft against `base`: the shape, each item alone with what it
    /// depends on (or the user could not check it by itself), then all together.
    fn assist_check_draft(&self, base: &Document, items: &[ProposalItem]) -> Result<Built, String> {
        check_items(items)?;
        for item in items {
            let ids = closure(items, std::slice::from_ref(&item.id))?;
            let own: Vec<&ProposalItem> = items.iter().filter(|i| ids.contains(&i.id)).collect();
            self.assist_compile(base, &own, RefTable::new())?;
        }
        let all: Vec<&ProposalItem> = items.iter().collect();
        self.assist_compile(base, &all, RefTable::new())
    }

    // ------------------------------------------------------------------ draft

    /// Drafts a proposal: compiles every item (each with what it depends on, then all together)
    /// on a copy of the song, and keeps it open. The song does not change.
    ///
    /// # Errors
    /// A sentence for the model: the shape of the items is wrong, a limit is passed, or an op is
    /// refused (with the item and the op named).
    pub fn assist_propose(&mut self, draft: ProposalDraft) -> Result<AssistReport, String> {
        let base = self.assist_base();
        let revision = base.revision();
        self.assist.aliases.sync(base.rack());
        if draft.title.trim().is_empty() {
            return Err("a proposal needs a title".to_owned());
        }
        if self.assist.drafted_for(&draft.request) >= MAX_PER_REQUEST {
            return Err(format!(
                "one request may draft at most {MAX_PER_REQUEST} proposals"
            ));
        }
        let built = self.assist_check_draft(base.document(), &draft.items)?;
        let diff = compare_docs(base.rack(), built.after.doc(), &self.registry)
            .without_cable_counts()
            .lines();
        let touches = self.assist_touches(&built.compiled.touches);
        let id = self.assist.next_proposal_id();
        let inline = self.assist.inline.get(&draft.request).cloned();
        let items: Vec<String> = draft.items.iter().map(|i| i.id.clone()).collect();
        let report = AssistReport {
            id: id.clone(),
            items,
            diff: diff.clone(),
            note: None,
            destructive: built.compiled.destructive,
            notes: built.compiled.notes,
        };
        self.assist.entries.push(ProposalEntry {
            proposal: crate::assist::Proposal {
                id,
                request: draft.request,
                base_revision: revision,
                created: draft.created,
                title: draft.title,
                summary: draft.summary,
                items: draft.items,
                touches,
                destructive: built.compiled.destructive,
            },
            status: Status::Open,
            applied: Vec::new(),
            steps: Vec::new(),
            diff,
            note: None,
            measured: None,
            refs: RefTable::new(),
            inline,
        });
        Ok(report)
    }

    /// Replaces the title, the summary and/or the items of a proposal that is open, has nothing
    /// applied and is not being previewed (a stale one may be revised: that is how it is fixed).
    /// The result is checked like a new draft against the song as it is now; the song does not
    /// change.
    ///
    /// # Errors
    /// A sentence for the model: no such proposal, it is accepted, rejected, partly applied or
    /// previewed, or the new items are refused.
    pub fn assist_revise(&mut self, id: &str, change: Revision) -> Result<AssistReport, String> {
        let base = self.assist_base();
        let revision = base.revision();
        self.assist.aliases.sync(base.rack());
        let entry = self
            .assist
            .proposal(id)
            .ok_or_else(|| format!("there is no proposal `{id}`"))?;
        match entry.status {
            Status::Accepted => return Err(format!("`{id}` is already in the song")),
            Status::Rejected => {
                return Err(format!(
                    "the user rejected `{id}`: draft a new proposal if they ask again"
                ));
            }
            Status::Open | Status::Stale(_) => {}
        }
        if !entry.applied.is_empty() {
            return Err(format!(
                "part of `{id}` is already in the song: draft a new proposal for the rest"
            ));
        }
        if self.assist.previewing() == Some(id) {
            return Err(format!(
                "the user is looking at a preview of `{id}`: wait for them to answer it"
            ));
        }
        let title = change.title.unwrap_or_else(|| entry.proposal.title.clone());
        if title.trim().is_empty() {
            return Err("a proposal needs a title".to_owned());
        }
        let summary = change
            .summary
            .unwrap_or_else(|| entry.proposal.summary.clone());
        let items = change.items.unwrap_or_else(|| entry.proposal.items.clone());
        let built = self.assist_check_draft(base.document(), &items)?;
        let diff = compare_docs(base.rack(), built.after.doc(), &self.registry)
            .without_cable_counts()
            .lines();
        let touches = self.assist_touches(&built.compiled.touches);
        let report = AssistReport {
            id: id.to_owned(),
            items: items.iter().map(|i| i.id.clone()).collect(),
            diff: diff.clone(),
            note: None,
            destructive: built.compiled.destructive,
            notes: built.compiled.notes,
        };
        if let Some(e) = self.assist.proposal_mut(id) {
            e.proposal.title = title;
            e.proposal.summary = summary;
            e.proposal.items = items;
            e.proposal.touches = touches;
            e.proposal.destructive = built.compiled.destructive;
            e.proposal.base_revision = revision;
            e.status = Status::Open;
            e.applied.clear();
            e.steps.clear();
            e.diff = diff;
            e.note = None;
            e.measured = None;
            e.refs = RefTable::new();
        }
        Ok(report)
    }

    // ------------------------------------------------------------------ preview and accept

    /// Compiles the items to apply of proposal `id` against the song as it is now (with the
    /// stale handling of the module documentation).
    fn assist_prepare(
        &mut self,
        id: &str,
        items: Option<&[String]>,
    ) -> Result<Prepared, AssistError> {
        let base = self.assist_base();
        let revision = base.revision();
        self.assist.aliases.sync(base.rack());
        let entry = self
            .assist
            .proposal(id)
            .ok_or_else(|| AssistError::NoProposal(id.to_owned()))?;
        if matches!(entry.status, Status::Accepted | Status::Rejected) {
            return Err(AssistError::NotOpen(id.to_owned()));
        }
        let chosen = match items {
            Some(c) => closure(&entry.proposal.items, c).map_err(AssistError::BadItems)?,
            None => entry.proposal.items.iter().map(|i| i.id.clone()).collect(),
        };
        let todo: Vec<String> = chosen
            .into_iter()
            .filter(|i| !entry.applied.contains(i))
            .collect();
        if todo.is_empty() {
            return Err(AssistError::NothingToApply);
        }
        let rebased = entry.proposal.base_revision != revision;
        let list: Vec<&ProposalItem> = entry
            .proposal
            .items
            .iter()
            .filter(|i| todo.contains(&i.id))
            .collect();
        let built = self.assist_compile(base.document(), &list, entry.refs.clone());
        let built = match built {
            Ok(b) => b,
            Err(reason) => {
                if let Some(e) = self.assist.proposal_mut(id) {
                    e.status = Status::Stale(reason.clone());
                }
                return Err(AssistError::Stale(reason));
            }
        };
        let diff = compare_docs(base.rack(), built.after.doc(), &self.registry)
            .without_cable_counts()
            .lines();
        let note = rebased.then_some(Note::Rebased);
        let touches = self.assist_touches(&built.compiled.touches);
        if let Some(e) = self.assist.proposal_mut(id) {
            e.status = Status::Open;
            e.proposal.base_revision = revision;
            e.diff.clone_from(&diff);
            e.note = note;
            if rebased {
                e.proposal.touches = touches;
                // The numbers were of the song before it changed.
                e.measured = None;
            }
        }
        let report = AssistReport {
            id: id.to_owned(),
            items: todo.clone(),
            diff,
            note,
            destructive: built.compiled.destructive,
            notes: built.compiled.notes,
        };
        Ok(Prepared {
            todo,
            built,
            report,
        })
    }

    /// Applies compiled commands to the song as a trial and records the preview.
    fn assist_apply_trial(&mut self, id: &str, p: Prepared) -> Result<(), AssistError> {
        let revision = self.document.revision();
        self.assist.preview = Some(Preview {
            id: id.to_owned(),
            items: p.todo,
            revision,
            refs: p.built.refs,
            report: p.report,
        });
        for command in p.built.compiled.commands {
            let applied = self.apply_command_as(command, EditMode::PROPOSAL_STEP);
            if let Err(e) = applied {
                self.end_assist_preview();
                return Err(AssistError::Refused(format!(
                    "The song refused a step of the proposal: {e}"
                )));
            }
        }
        Ok(())
    }

    /// Previews proposal `id` (the checked `items` and what they depend on; `None` is every item
    /// not yet applied): the song changes as a trial and nothing is on the undo stack. Another
    /// preview is ended first.
    ///
    /// # Errors
    /// [`AssistError`]: recording, no such proposal, not open, stale, or a refused step.
    pub fn assist_preview(
        &mut self,
        id: &str,
        items: Option<&[String]>,
    ) -> Result<AssistReport, AssistError> {
        if self.is_recording() {
            return Err(AssistError::Recording);
        }
        self.end_assist_preview();
        self.commit_patch_browse();
        self.commit_stretch();
        let prepared = self.assist_prepare(id, items)?;
        let report = prepared.report.clone();
        self.assist_apply_trial(id, prepared)?;
        Ok(report)
    }

    /// Ends the open preview: the song and the redo history are put back as they were before
    /// it, and every proposal drafted against that state stays up to date with it. The proposal
    /// stays. Does nothing without a preview.
    pub fn end_assist_preview(&mut self) {
        let Some(preview) = self.assist.preview.take() else {
            return;
        };
        match catch_unwind(AssertUnwindSafe(|| self.document.cancel_trial())) {
            Ok(Ok(ops)) => {
                self.sync_ops(&ops);
                self.refresh_missing();
            }
            Ok(Err(e)) => {
                log::error!("cancelling a proposal preview failed: {e}");
                self.reject(format!("Cannot put the song back: {e}"));
            }
            Err(_) => {
                self.after_internal_error("a proposal preview");
            }
        }
        // The song is what it was, under a new revision: what was drafted against the old one
        // is not stale.
        let now = self.document.revision();
        for entry in &mut self.assist.entries {
            if entry.proposal.base_revision == preview.revision {
                entry.proposal.base_revision = now;
            }
        }
    }

    /// Whether a proposal is being previewed.
    pub fn assist_previewing(&self) -> Option<&str> {
        self.assist.previewing()
    }

    /// Accepts proposal `id` as one undo step named `Assistant: <title>`: the open preview of the
    /// same items becomes the step; otherwise the items are applied and committed at once.
    /// `items` are the checked ones (their dependencies come with them); `None` is every item
    /// not yet applied. A partial accept leaves the proposal open for the rest.
    ///
    /// # Errors
    /// [`AssistError`]: recording, no such proposal, not open, stale, or a refused step.
    pub fn assist_accept(
        &mut self,
        id: &str,
        items: Option<&[String]>,
    ) -> Result<AssistReport, AssistError> {
        if self.is_recording() {
            return Err(AssistError::Recording);
        }
        let open = self.assist.preview.as_ref().filter(|p| p.id == id);
        let same = match (open, self.assist.proposal(id)) {
            (Some(p), Some(entry)) if self.document.in_trial() => {
                let chosen = match items {
                    Some(c) => closure(&entry.proposal.items, c).ok(),
                    None => Some(entry.proposal.items.iter().map(|i| i.id.clone()).collect()),
                };
                chosen.is_some_and(|c: Vec<String>| {
                    let todo: Vec<String> = c
                        .into_iter()
                        .filter(|i| !entry.applied.contains(i))
                        .collect();
                    todo == p.items
                })
            }
            _ => false,
        };
        if !same {
            self.end_assist_preview();
            self.commit_patch_browse();
            self.commit_stretch();
            let prepared = self.assist_prepare(id, items)?;
            self.assist_apply_trial(id, prepared)?;
        }
        let Some(preview) = self.assist.preview.take() else {
            return Err(AssistError::NothingToApply);
        };
        let depth = self.document.undo_depth();
        self.document.commit_trial_as(ASSISTANT_LABEL);
        self.release_dropped_assets();
        // The history list names the step by the title: it builds again.
        self.history_stamp = None;
        self.note_history_times();
        let title = self
            .assist
            .proposal(id)
            .map(|e| e.proposal.title.clone())
            .unwrap_or_default();
        let mut stamp = None;
        if self.document.undo_depth() > depth
            && let Some(step) = self
                .document
                .history()
                .nth(self.document.history_position().saturating_sub(1))
        {
            self.assist.titles.insert(step.stamp, title);
            stamp = Some(step.stamp);
        }
        if let Some(entry) = self.assist.proposal_mut(id) {
            entry.steps.push(crate::assist::AppliedStep {
                stamp,
                items: preview.items.clone(),
                refs: preview.refs.clone(),
            });
            entry.applied.extend(preview.items.iter().cloned());
            entry.refs = preview.refs;
            entry.status = if entry.remaining().is_empty() {
                Status::Accepted
            } else {
                Status::Open
            };
            entry.note = preview.report.note;
            entry.proposal.base_revision = self.document.revision();
        }
        // Other proposals were drafted against a song that is no longer this one.
        let base = self.assist_base();
        self.assist.aliases.sync(base.rack());
        Ok(preview.report)
    }

    /// Closes proposal `id` without applying it (a preview of it ends). It stays in the store
    /// and [`AppCore::assist_reopen`] opens it again.
    ///
    /// # Errors
    /// No such proposal, or it is accepted already.
    pub fn assist_reject(&mut self, id: &str) -> Result<(), AssistError> {
        if self.assist.previewing() == Some(id) {
            self.end_assist_preview();
        }
        let entry = self
            .assist
            .proposal_mut(id)
            .ok_or_else(|| AssistError::NoProposal(id.to_owned()))?;
        if entry.status == Status::Accepted {
            return Err(AssistError::NotOpen(id.to_owned()));
        }
        entry.status = Status::Rejected;
        Ok(())
    }

    /// Opens a rejected proposal again.
    ///
    /// # Errors
    /// No such proposal, or it is not rejected.
    pub fn assist_reopen(&mut self, id: &str) -> Result<(), AssistError> {
        let entry = self
            .assist
            .proposal_mut(id)
            .ok_or_else(|| AssistError::NoProposal(id.to_owned()))?;
        if entry.status != Status::Rejected {
            return Err(AssistError::NotOpen(id.to_owned()));
        }
        entry.status = Status::Open;
        Ok(())
    }

    /// The name of the undo step with this stamp when an accepted proposal made it:
    /// `Assistant: <title>`.
    pub(super) fn assist_title_of(&self, stamp: u64) -> Option<String> {
        self.assist
            .titles
            .get(&stamp)
            .map(|t| format!("{ASSISTANT_LABEL}: {t}"))
    }

    /// Makes the proposals say what the song says after an undo or a redo: an item is applied
    /// when the undo step that applied it is applied now, and the `$refs` are those of the
    /// newest such step. A step that left the history (a new edit dropped the redo side) has
    /// applied nothing any more. Keyed on the step stamps, never on the documents.
    pub(crate) fn assist_reconcile_applied(&mut self) {
        let position = self.document.history_position();
        let live: Vec<u64> = self.document.history().map(|s| s.stamp).collect();
        let active: Vec<u64> = self
            .document
            .history()
            .take(position)
            .map(|s| s.stamp)
            .collect();
        for entry in &mut self.assist.entries {
            if entry.steps.is_empty() {
                continue;
            }
            entry
                .steps
                .retain(|s| s.stamp.is_none_or(|st| live.contains(&st)));
            let mut applied = Vec::new();
            let mut refs = RefTable::new();
            for s in &entry.steps {
                if s.stamp.is_none_or(|st| active.contains(&st)) {
                    applied.extend(s.items.iter().cloned());
                    refs = s.refs.clone();
                }
            }
            entry.applied = applied;
            entry.refs = refs;
            let done = entry.remaining().is_empty();
            match entry.status {
                Status::Accepted if !done => entry.status = Status::Open,
                Status::Open if done => entry.status = Status::Accepted,
                _ => {}
            }
        }
    }

    /// The name of the step Undo would undo when an accepted proposal made it
    /// (`Assistant: Bassline for the drop`); `None` for any other step.
    pub fn assist_step_title(&self) -> Option<String> {
        let at = self.document.history_position().checked_sub(1)?;
        let step = self.document.history().nth(at)?;
        self.assist_title_of(step.stamp)
    }

    /// The title of the proposal whose undo step Undo would undo, `None` for any other step.
    pub fn assist_step_proposal_title(&self) -> Option<String> {
        let at = self.document.history_position().checked_sub(1)?;
        let step = self.document.history().nth(at)?;
        self.assist.titles.get(&step.stamp).cloned()
    }

    /// A project was opened or started: the proposals belonged to the old one.
    pub(super) fn end_assist_for_new_document(&mut self) {
        self.assist.reset();
    }
}
