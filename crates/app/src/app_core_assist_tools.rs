//! The assistant's tools on the app core: the host the tools read through, and the request that
//! runs them.
//!
//! [`AppCore`] implements [`AssistHost`]: the tools read the song as the proposals see it (never
//! a preview), the conversation's aliases and the proposal store, and draft or revise proposals
//! through the same code the cards use. A request ([`AppCore::assist_begin_request`]) is the
//! unit of the limits: [`AppCore::assist_tool_call`] runs one tool for the running request and
//! counts it; one request runs at a time per project.
//!
//! The limits and the "anonymise names" option are settings that a new or opened project keeps.

use super::*;
use crate::assist::tools::{
    AssistHost, RequestLimits, RequestRun, Revision, ToolRegistry, ToolResult,
};
use crate::assist::{AssistReport, ProposalDraft, SelectionInfo, SummaryOptions};
use atomik_model::assist_alias::AliasMap;
use std::borrow::Cow;

impl<S: EngineSink> AppCore<S> {
    /// The limits every request runs under.
    pub fn assist_limits(&self) -> &RequestLimits {
        &self.assist.limits
    }

    /// Sets the limits of the requests that begin from now on (the proposal ones are brought
    /// down to what the store enforces).
    pub fn set_assist_limits(&mut self, limits: RequestLimits) {
        self.assist.limits = limits.clamped();
    }

    /// Whether names go to the model as `Track 3`, `Synth 2`.
    pub fn assist_anonymise(&self) -> bool {
        self.assist.anonymise
    }

    /// Sets "anonymise names".
    pub fn set_assist_anonymise(&mut self, on: bool) {
        self.assist.anonymise = on;
        self.assist.summary.clear();
    }

    /// Tells the tools which pane has the keyboard (`piano roll`); `None` when unknown.
    pub fn set_assist_focus(&mut self, pane: Option<&str>) {
        self.assist.focus = pane.map(str::to_owned);
    }

    /// Tells the tools which control Help Mode is explaining (its help id); `None` when Help
    /// Mode is off or no control was pointed at.
    pub fn set_assist_help_control(&mut self, id: Option<&str>) {
        self.assist.help_control = id.map(str::to_owned);
    }

    /// Tells the manual tools the language of the interface (`en` or `fr`): what they answer in
    /// when the model does not name one.
    pub fn set_assist_language(&mut self, code: &str) {
        self.assist.language = code.to_owned();
    }

    /// Begins a request at `now_ms` (the caller's monotonic clock) and returns its id. Its budget
    /// is made here, once, from the limits; `local`: its provider runs on this computer, so it has
    /// no time limit.
    ///
    /// # Errors
    /// A sentence for the user: a request is running for this project, or six began in the last
    /// minute.
    pub fn assist_begin_request(
        &mut self,
        created: &str,
        now_ms: u64,
        local: bool,
    ) -> Result<String, String> {
        let limits = self.assist.limits.clone();
        let run = self.assist.gate.begin(&limits, local, created, now_ms)?;
        let id = run.id.clone();
        self.assist.run = Some(run);
        Ok(id)
    }

    /// Ends the running request (answered, stopped or failed): the next may begin.
    pub fn assist_end_request(&mut self) {
        // An analysis (a measurement too) the request asked for and did not wait for has no one
        // to answer.
        self.assist.analyses.cancel_all();
        self.assist.run = None;
        self.assist.gate.end();
    }

    /// The running request, if any.
    pub fn assist_run(&self) -> Option<&RequestRun> {
        self.assist.run.as_ref()
    }

    /// Runs the tool `name` for the running request, counting it against the limits. Without a
    /// running request the result is an error.
    pub fn assist_tool_call(
        &mut self,
        tools: &ToolRegistry,
        name: &str,
        args: &str,
        now_ms: u64,
    ) -> ToolResult {
        self.assist_with_run(|core, run| tools.call(core, run, name, args, now_ms))
            .unwrap_or_else(|| ToolResult {
                is_error: true,
                content: "no request is running".to_owned(),
            })
    }

    /// Runs `f` on the running request, taken out of the core while `f` has the core; `None`
    /// when no request runs. A request that `f` ended (the app ended it while a tool ran) stays
    /// ended.
    pub(crate) fn assist_with_run<R>(
        &mut self,
        f: impl FnOnce(&mut Self, &mut RequestRun) -> R,
    ) -> Option<R> {
        let mut run = self.assist.run.take()?;
        let out = f(self, &mut run);
        if self.assist.gate.busy() {
            self.assist.run = Some(run);
        }
        Some(out)
    }
}

impl<S: EngineSink> AssistHost for AppCore<S> {
    fn base(&self) -> (Cow<'_, RackDoc>, u64) {
        if self.assist.preview.is_some() && self.document.in_trial() {
            let (base, revision) = self.assist_base();
            (Cow::Owned(base.doc().clone()), revision)
        } else {
            (Cow::Borrowed(self.document.doc()), self.document.revision())
        }
    }

    fn registry(&self) -> &Registry {
        &self.registry
    }

    fn sync_aliases(&mut self) {
        if self.assist.preview.is_some() && self.document.in_trial() {
            let (base, _) = self.assist_base();
            self.assist.aliases.sync(base.doc());
        } else {
            self.assist.aliases.sync(self.document.doc());
        }
    }

    fn aliases(&self) -> &AliasMap {
        &self.assist.aliases
    }

    fn anonymise(&self) -> bool {
        self.assist.anonymise
    }

    fn selection(&self) -> SelectionInfo {
        SelectionInfo {
            focused: self.assist.focus.clone(),
            tracks: self.arrangement.selected_tracks(),
            clips: self.arrangement.selected_clips(),
            devices: self.view.selected_path().into_iter().collect(),
            help_control: self.assist.help_control.clone(),
        }
    }

    fn language(&self) -> &str {
        if self.assist.language.is_empty() {
            "en"
        } else {
            &self.assist.language
        }
    }

    fn summary(&mut self, opts: &SummaryOptions) -> String {
        self.sync_aliases();
        let owned;
        let (rack, revision): (&RackDoc, u64) =
            if self.assist.preview.is_some() && self.document.in_trial() {
                let (base, revision) = self.assist_base();
                owned = base;
                (owned.doc(), revision)
            } else {
                (self.document.doc(), self.document.revision())
            };
        let state = &mut self.assist;
        state
            .summary
            .get(rack, &self.registry, &state.aliases, revision, opts)
            .to_owned()
    }

    fn draft_notes(&self, id: &str) -> Option<usize> {
        self.assist.draft(id).map(<[_]>::len)
    }

    fn add_draft(&mut self, notes: Vec<atomik_model::assist_ops::NoteSpec>) -> String {
        self.assist_add_draft(notes)
    }

    fn drafted_harmony(&self, request: &str) -> Option<(String, atomik_model::Harmony)> {
        self.assist_drafted_harmony(request)
    }

    fn findings(&mut self) -> &mut crate::assist::Findings {
        &mut self.assist.findings
    }

    fn analysis_start(&mut self, spec: &crate::assist::AnalysisSpec) -> Result<u64, String> {
        self.assist_analysis_start(spec)
    }

    fn analysis_poll(&mut self, id: u64) -> Option<crate::assist::analysis::Answer> {
        self.assist_analysis_poll(id)
    }

    fn analysis_wait(&mut self, id: u64) -> crate::assist::analysis::Answer {
        self.assist_analysis_wait(id)
    }

    fn proposal_request(&self, id: &str) -> Option<String> {
        self.assist.proposal(id).map(|e| e.proposal.request.clone())
    }

    fn library_items(
        &mut self,
        query: &crate::assist::tools::LibraryQuery,
    ) -> crate::assist::tools::LibraryListing {
        self.assist_library_list(query)
    }

    fn measured(&mut self, found: crate::assist::analysis::Measured) -> Result<String, String> {
        self.assist_measured(found)
    }

    fn propose(&mut self, draft: ProposalDraft) -> Result<AssistReport, String> {
        self.assist_propose(draft)
    }

    fn revise(&mut self, id: &str, change: Revision) -> Result<AssistReport, String> {
        self.assist_revise(id, change)
    }
}
