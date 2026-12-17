//! The proposal store: the proposals of a conversation with their state, the draft notes the
//! generators left, and the aliases the ops use.
//!
//! The store is plain data. The lifecycle (preview, accept, reject) lives on the app core
//! (`app_core_assist.rs`), which owns the song; the store only keeps what must outlive a card:
//! a rejected proposal stays here and can be opened again.

use super::AssistReport;
use super::proposal::{Proposal, ProposalItem};
use super::summary::SummaryCache;
use super::tools::{RequestGate, RequestLimits, RequestRun};
use atomik_model::assist_alias::AliasMap;
use atomik_model::assist_compile::RefTable;
use atomik_model::assist_ops::NoteSpec;
use std::collections::BTreeMap;

/// Where a proposal stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Waiting for the user; can be previewed and accepted.
    Open,
    /// Every item is in the song.
    Accepted,
    /// The user closed it; it stays and can be opened again.
    Rejected,
    /// It no longer applies to the song; the reason is the model's error text.
    Stale(String),
}

/// A short remark about how a proposal was applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// The song changed since the proposal was drafted, and it still applies (its diff is the
    /// fresh one).
    Rebased,
}

impl Note {
    /// The sentence the card shows.
    pub fn text(self) -> &'static str {
        match self {
            Note::Rebased => "The song changed since this was proposed; it still applies.",
        }
    }
}

/// One proposal and what the app knows about it.
#[derive(Debug, Clone)]
pub struct ProposalEntry {
    /// The proposal as the model wrote it.
    pub proposal: Proposal,
    /// Where it stands.
    pub status: Status,
    /// The items already in the song (a partial accept leaves the others open).
    pub applied: Vec<String>,
    /// What changes, as `doc_compare` lines, as of the last compile.
    pub diff: Vec<String>,
    /// A remark from the last compile.
    pub note: Option<Note>,
    /// The numbers before and after, when the model measured the proposal
    /// (`measure_proposal`); the card shows them.
    pub measured: Option<super::measure::Deltas>,
    /// The `$refs` of the items applied so far: what later items may name.
    pub(crate) refs: RefTable,
    /// The undo steps that applied items of it, oldest first: undo and redo mark the items
    /// applied or not by these (see `AppCore::assist_reconcile_applied`).
    pub(crate) steps: Vec<AppliedStep>,
    /// The inline ask this proposal answers (its target and where its card appears); `None` for
    /// a proposal of the pane.
    pub inline: Option<super::InlineContext>,
}

/// One accept: the undo step it made, the items it applied and the `$refs` known afterwards.
#[derive(Debug, Clone)]
pub(crate) struct AppliedStep {
    /// The stamp of the undo step (`None` when the document made no step of its own).
    pub(crate) stamp: Option<u64>,
    pub(crate) items: Vec<String>,
    pub(crate) refs: RefTable,
}

impl ProposalEntry {
    /// The item with this id.
    pub fn item(&self, id: &str) -> Option<&ProposalItem> {
        self.proposal.items.iter().find(|i| i.id == id)
    }

    /// The ids of the items not yet in the song.
    pub fn remaining(&self) -> Vec<String> {
        self.proposal
            .items
            .iter()
            .filter(|i| !self.applied.contains(&i.id))
            .map(|i| i.id.clone())
            .collect()
    }
}

/// An open preview: which items of which proposal are applied to the song as a trial.
#[derive(Debug, Clone)]
pub(crate) struct Preview {
    /// The proposal.
    pub(crate) id: String,
    /// The items applied, in order.
    pub(crate) items: Vec<String>,
    /// The document's revision just before the trial began.
    pub(crate) revision: u64,
    /// The `$refs` of the items so far and of these.
    pub(crate) refs: RefTable,
    /// What the card is told.
    pub(crate) report: AssistReport,
}

/// The assistant's state for one project: proposals, drafts, aliases, the open preview and the
/// titles of the undo steps it made.
#[derive(Debug, Default)]
pub struct AssistState {
    pub(crate) entries: Vec<ProposalEntry>,
    pub(crate) drafts: BTreeMap<String, Vec<NoteSpec>>,
    pub(crate) aliases: AliasMap,
    /// The ids `library_items` handed out in this conversation.
    pub(crate) library: super::LibraryIds,
    pub(crate) preview: Option<Preview>,
    /// The song before the preview, built once per revision (see [`super::BaseSong`]).
    pub(crate) base: super::BaseCache,
    /// Undo step stamp -> the proposal title it was made for.
    pub(crate) titles: BTreeMap<u64, String>,
    /// The limits every request runs under (a setting; a new project keeps them).
    pub(crate) limits: RequestLimits,
    /// Whether names go to the model as `Track 3`, `Synth 2` (a setting; a new project keeps it).
    pub(crate) anonymise: bool,
    /// Lets one request run at a time per project, and six a minute.
    pub(crate) gate: RequestGate,
    /// The request that is running, if any.
    pub(crate) run: Option<RequestRun>,
    /// The song summary of the last revision.
    pub(crate) summary: SummaryCache,
    /// The inline asks of this conversation by request id (`r3`): ask, target and anchor.
    pub(crate) inline: BTreeMap<String, super::InlineContext>,
    /// The findings of the analyses, with their ids (`f1`) and what each one's fix needs
    /// (`apply_fix` reads it).
    pub(crate) findings: super::Findings,
    /// The analyses a request started and has not had answered (`measure_proposal` included).
    pub(crate) analyses: super::AnalysisRuns,
    /// The pane that has the keyboard, as the shell last said.
    pub(crate) focus: Option<String>,
    /// The control under the pointer in Help Mode, as the shell last said (its help id).
    pub(crate) help_control: Option<String>,
    /// The language of the interface (`en`, `fr`) the running request carries.
    pub(crate) language: String,
    next_proposal: u32,
    next_draft: u32,
}

impl AssistState {
    /// Forgets everything (a new or opened project).
    pub(crate) fn reset(&mut self) {
        self.analyses.cancel_all();
        let limits = self.limits.clone();
        let anonymise = self.anonymise;
        *self = Self::default();
        self.limits = limits;
        self.anonymise = anonymise;
    }

    /// The proposals, oldest first.
    pub fn proposals(&self) -> &[ProposalEntry] {
        &self.entries
    }

    /// The proposal with this id.
    pub fn proposal(&self, id: &str) -> Option<&ProposalEntry> {
        self.entries.iter().find(|e| e.proposal.id == id)
    }

    pub(crate) fn proposal_mut(&mut self, id: &str) -> Option<&mut ProposalEntry> {
        self.entries.iter_mut().find(|e| e.proposal.id == id)
    }

    /// The findings of the analyses, with their ids.
    pub fn findings(&self) -> &super::Findings {
        &self.findings
    }

    /// The finding `id` (`f3`) the conversation's analyses reported, with what its fix needs.
    pub fn finding(&self, id: &str) -> Option<&super::StoredFinding> {
        self.findings.finding(id)
    }

    /// The aliases of the conversation.
    pub fn aliases(&self) -> &AliasMap {
        &self.aliases
    }

    /// The id of the proposal being previewed.
    pub fn previewing(&self) -> Option<&str> {
        self.preview.as_ref().map(|p| p.id.as_str())
    }

    /// The next proposal id (`p1`, `p2`, ...).
    pub(crate) fn next_proposal_id(&mut self) -> String {
        self.next_proposal += 1;
        format!("p{}", self.next_proposal)
    }

    /// Holds draft notes until a proposal applies them; returns the id ops name (`draft:g1`).
    pub fn add_draft(&mut self, notes: Vec<NoteSpec>) -> String {
        self.next_draft += 1;
        let id = format!("draft:g{}", self.next_draft);
        self.drafts.insert(id.clone(), notes);
        id
    }

    /// The notes of a draft.
    pub fn draft(&self, id: &str) -> Option<&[NoteSpec]> {
        self.drafts.get(id).map(Vec::as_slice)
    }

    /// How many proposals the request has drafted.
    pub(crate) fn drafted_for(&self, request: &str) -> usize {
        self.entries
            .iter()
            .filter(|e| e.proposal.request == request)
            .count()
    }
}
