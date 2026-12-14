//! The assistant's tools: the only things the model can do, and where the guard rails are.
//!
//! A [`Tool`] is a name, a description, a JSON Schema for its arguments
//! (`additionalProperties: false` at the top, as plain `serde_json::Value` so the provider layer
//! can map it to its own tool definition), a handler and a [`ToolKind`] (cheap read, analysis,
//! proposal). The [`ToolRegistry`] holds the tools and is the **only** way in: whatever the model
//! asks for goes through [`ToolRegistry::call`], which, in this order and whatever the model said:
//!
//! 1. counts the call against the request's limits ([`RequestRun`]): tool calls, analyses,
//!    proposals, wall time;
//! 2. finds the tool (a name that is not in the registry is an error result, nothing else
//!    exists);
//! 3. parses the arguments: truncated or invalid JSON, or something that is not an object, is an
//!    error result, never a panic;
//! 4. refuses a path or an address anywhere in the arguments (nothing takes one: things are
//!    named by alias);
//! 5. validates the arguments against the tool's schema;
//! 6. runs the handler, which checks its aliases against the conversation's map and checks its
//!    own limits;
//! 7. cuts the result to a fixed size.
//!
//! No tool changes the song. Read tools read it; `propose` and `revise_proposal` only write
//! proposals, which do nothing until the user accepts them. The AI-1 tools are `song_summary`,
//! `get_notes`, `get_device`, `find_params`, `device_types`, `selection`, `propose` and
//! `revise_proposal`. The analysis tools (`analysis.rs`: `check_mix`, `masking`, `meters`,
//! `kick_bass`, `energy_map`, `resonances`, `chords_from_audio`, `bounce_report`; `strip_stats`
//! in `strip_stats.rs`; `measure_proposal` in `measure.rs`, the song before and after a
//! proposal) run on a worker over a copy of the song and answer in numbers. They are the one kind
//! of tool whose answer comes later: [`ToolRegistry::begin`] starts them ([`Begun::Pending`]) and
//! [`ToolRegistry::poll`] collects the answer once a frame, so the interface thread never waits;
//! ending the request stops them. The explain tools (`manual_search`, `manual_section`,
//! `device_help`, `control_help`, in `explain.rs`) read the program's own manual and help.
//! `library_items` (`library.rs`) lists the user's library by opaque ids, never by path.

mod analysis;
mod arp;
#[cfg(test)]
mod arp_tests;
mod edit;
mod explain;
pub(crate) mod generate;
#[cfg(test)]
mod generate_tests;
mod grid;
mod library;
#[cfg(test)]
pub(crate) mod library_tests;
mod limits;
mod lines;
#[cfg(test)]
mod lines_tests;
mod measure;
mod propose;
mod read;
mod schema;
mod strip_stats;
#[cfg(test)]
mod strip_stats_tests;
mod theory;

pub use super::measure::MeasureQuery;
pub use grid::{find_clip, key_name, to_beats};
pub use library::{LibraryEntry, LibraryListing, LibraryQuery};
pub use limits::{RequestBudget, RequestGate, RequestLimits, RequestRun, ToolKind, WallTime};
pub use schema::validate;

use super::analysis::{Answer, Measured, Output, Spec};
use super::findings::Findings;
use super::summary::{SelectionInfo, SummaryOptions};
use super::text::looks_like_path;
use super::{AssistReport, ProposalDraft, ProposalItem};
use atomik_device_sdk::Registry;
use atomik_model::RackDoc;
use atomik_model::assist_alias::AliasMap;
use atomik_model::assist_ops::NoteSpec;
use serde_json::Value;
use std::borrow::Cow;
use std::cell::Cell;

/// The most bytes a tool result holds; the rest is cut and says so.
pub const MAX_RESULT_BYTES: usize = 48_000;

/// What the tools need from the app: a read-only view of the song as the proposals see it, the
/// conversation's aliases and settings, and the proposal store. Implemented by the app core;
/// tests may implement it for a fake.
pub trait AssistHost {
    /// The song the model reads: the document itself, or while a proposal is previewed the
    /// document as it was before the preview. With its [`atomik_model::Document::revision`].
    fn base(&self) -> (Cow<'_, RackDoc>, u64);
    /// The device registry.
    fn registry(&self) -> &Registry;
    /// Gives the things of the song that have no alias one (call before reading aliases).
    fn sync_aliases(&mut self);
    /// The conversation's aliases.
    fn aliases(&self) -> &AliasMap;
    /// Whether names go to the model as `Track 3`, `Synth 2`.
    fn anonymise(&self) -> bool;
    /// What the user has selected.
    fn selection(&self) -> SelectionInfo;
    /// The language of the interface (`en` or `fr`) as the running request carries it: the
    /// default language of the manual tools.
    fn language(&self) -> &str {
        "en"
    }
    /// The song summary text (aliases synced, cached per revision).
    fn summary(&mut self, opts: &SummaryOptions) -> String;
    /// How many notes the draft `id` holds, if there is such a draft.
    fn draft_notes(&self, id: &str) -> Option<usize>;
    /// Keeps notes a generator made until a proposal places them; returns the draft's id
    /// (`draft:g3`), which an op's `notes` names.
    fn add_draft(&mut self, notes: Vec<NoteSpec>) -> String;
    /// The library items that match `query`, each with its id for this conversation. The default
    /// has no library.
    fn library_items(&mut self, _query: &LibraryQuery) -> LibraryListing {
        LibraryListing::default()
    }
    /// The chord lane the newest open proposal of `request` would leave (its id and the
    /// harmony), when it writes chords that are not in the song yet. The default has none.
    fn drafted_harmony(&self, _request: &str) -> Option<(String, atomik_model::Harmony)> {
        None
    }
    /// The findings of the conversation's analyses, with their ids (`f1`), for the `apply_fix`
    /// op to name.
    fn findings(&mut self) -> &mut Findings;
    /// Starts an analysis on a worker, over a copy of the song as [`Self::base`] reads it, and
    /// returns its run id. The default has no workers.
    ///
    /// # Errors
    /// A sentence for the model.
    fn analysis_start(&mut self, _spec: &Spec) -> Result<u64, String> {
        Err("analyses are not available here".to_owned())
    }
    /// The answer of run `id` if it is there; `None` while it runs.
    fn analysis_poll(&mut self, _id: u64) -> Option<Answer> {
        Some(Err("analyses are not available here".to_owned()))
    }
    /// Waits for the answer of run `id` (tests and the QA tools; the app polls).
    fn analysis_wait(&mut self, _id: u64) -> Answer {
        Err("analyses are not available here".to_owned())
    }
    /// The request that drafted proposal `id`.
    fn proposal_request(&self, id: &str) -> Option<String>;
    /// Takes the numbers a `measure_proposal` run brought back: keeps them on the proposal (its
    /// card shows them) and gives the text for the model (see
    /// [`crate::app_core::AppCore::assist_measured`]). The default cannot measure.
    ///
    /// # Errors
    /// A sentence for the model.
    fn measured(&mut self, _found: Measured) -> Result<String, String> {
        Err("measuring is not available here".to_owned())
    }
    /// Drafts a proposal (see [`crate::app_core::AppCore::assist_propose`]).
    ///
    /// # Errors
    /// A sentence for the model.
    fn propose(&mut self, draft: ProposalDraft) -> Result<AssistReport, String>;
    /// Replaces parts of an open proposal that has nothing applied yet.
    ///
    /// # Errors
    /// A sentence for the model.
    fn revise(&mut self, id: &str, change: Revision) -> Result<AssistReport, String>;
}

/// What `revise_proposal` changes: what is `None` stays.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Revision {
    /// A new title.
    pub title: Option<String>,
    /// A new summary.
    pub summary: Option<String>,
    /// The new list of items, replacing all of them.
    pub items: Option<Vec<ProposalItem>>,
}

/// What a handler knows about the request it runs for.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    /// The request (`r3`).
    pub request: &'a str,
    /// When it began, as the caller wrote it.
    pub created: &'a str,
    /// The budget it runs under.
    pub budget: &'a RequestBudget,
    /// The proposals the request has drafted so far.
    pub proposals: u32,
    /// Set by a handler that drafted a proposal (it counts against the request's proposals).
    pub drafted: &'a Cell<bool>,
}

/// A tool's handler: the arguments are already validated against its schema.
pub type Handler = fn(&mut dyn AssistHost, &Call<'_>, &Value) -> Result<String, String>;

/// What an analysis tool asked of the workers: the resolved [`Spec`] and the arguments it came
/// from (the report reads what it needs of them, such as `top`).
#[derive(Debug, Clone)]
pub struct Plan {
    /// What to run.
    pub spec: Spec,
    /// The validated arguments.
    pub args: Value,
}

/// The first half of an analysis tool: checks the arguments against the song and resolves them.
pub type Planner = fn(&mut dyn AssistHost, &Call<'_>, &Value) -> Result<Plan, String>;

/// The second half: turns the worker's answer into the result text (and stores the findings).
pub type Reporter = fn(&mut dyn AssistHost, &Plan, Output) -> Result<String, String>;

/// One tool.
#[derive(Clone)]
pub struct Tool {
    /// The name the model calls it by.
    pub name: &'static str,
    /// What it does, for the model.
    pub description: &'static str,
    /// The activity line a call that worked leaves in the conversation, in English (the
    /// interface translates it).
    pub activity: &'static str,
    /// What it costs against the limits.
    pub kind: ToolKind,
    /// The JSON Schema of its arguments.
    pub schema: Value,
    /// An explaining request may call it: it only reads the song or the program's own help.
    pub explains: bool,
    /// Added to the error when its arguments do not fit its schema: how the arguments are shaped.
    pub repair_hint: &'static str,
    /// The activity line a call that failed leaves in the conversation; most failures leave none.
    pub on_failure: Option<&'static str>,
    handler: Handler,
    /// An analysis tool's two halves; its `handler` is never called.
    analysis: Option<(Planner, Reporter)>,
}

fn not_a_plain_tool(_: &mut dyn AssistHost, _: &Call<'_>, _: &Value) -> Result<String, String> {
    Err("this tool runs on a worker".to_owned())
}

impl Tool {
    /// A tool, with the activity line a call that worked leaves in the conversation.
    pub fn new(
        name: &'static str,
        description: &'static str,
        activity: &'static str,
        kind: ToolKind,
        schema: Value,
        handler: Handler,
    ) -> Self {
        Self {
            name,
            description,
            activity,
            kind,
            schema,
            explains: false,
            repair_hint: "",
            on_failure: None,
            handler,
            analysis: None,
        }
    }

    /// An explaining request may call it.
    #[must_use]
    pub fn explains(mut self) -> Self {
        self.explains = true;
        self
    }

    /// Adds `hint` to the error when the arguments do not fit the schema.
    #[must_use]
    pub fn repair_hint(mut self, hint: &'static str) -> Self {
        self.repair_hint = hint;
        self
    }

    /// The activity line a call that failed leaves in the conversation.
    #[must_use]
    pub fn on_failure(mut self, line: &'static str) -> Self {
        self.on_failure = Some(line);
        self
    }

    /// An analysis tool: `plan` resolves the arguments on the interface thread, a worker runs
    /// the analysis on a copy of the song, `report` writes the result. It counts against the
    /// request's analyses.
    pub fn analysis(
        name: &'static str,
        description: &'static str,
        activity: &'static str,
        schema: Value,
        plan: Planner,
        report: Reporter,
    ) -> Self {
        Self {
            name,
            description,
            activity,
            kind: ToolKind::Analysis,
            schema,
            explains: false,
            repair_hint: "",
            on_failure: None,
            handler: not_a_plain_tool,
            analysis: Some((plan, report)),
        }
    }
}

/// An analysis that was started and is not answered yet.
#[derive(Debug, Clone)]
pub struct PendingCall {
    id: u64,
    tool: &'static str,
    plan: Plan,
}

/// What starting a tool call gives: the result, or an analysis to wait for.
#[derive(Debug)]
pub enum Begun {
    /// The result is ready.
    Done(ToolResult),
    /// A worker runs it: poll [`ToolRegistry::poll`] until it answers.
    Pending(PendingCall),
}

impl std::fmt::Debug for Tool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tool")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// What a tool call gives back to the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    /// The call failed: `content` says why, in a sentence the model can act on.
    pub is_error: bool,
    /// The text of the result.
    pub content: String,
}

impl ToolResult {
    fn ok(content: String) -> Self {
        Self {
            is_error: false,
            content: cut(content),
        }
    }

    fn err(content: impl Into<String>) -> Self {
        Self {
            is_error: true,
            content: cut(content.into()),
        }
    }
}

fn cut(mut text: String) -> String {
    if text.len() > MAX_RESULT_BYTES {
        let mut end = MAX_RESULT_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n[result cut: ask for a smaller part]");
    }
    text
}

/// The tools, and the one way to call them (see the module documentation).
#[derive(Debug, Clone)]
pub struct ToolRegistry {
    tools: Vec<Tool>,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolRegistry {
    /// The AI-1 tools.
    pub fn new() -> Self {
        let mut tools = read::tools();
        tools.extend(propose::tools());
        // The generators on the app's engines (AI-2): drums, chords, arpeggios, note tools, theory.
        tools.extend(generate::tools());
        // The explain tools (AI-6): the manual and the help, read only.
        tools.extend(explain::tools());
        // The line generators (AI-2): bassline and melody drafts.
        tools.extend(lines::tools());
        // The library (AI-3): the user's items by id.
        tools.extend(library::tools());
        // The analyses (AI-4): the program's own measurements as numbers, run on workers.
        tools.extend(analysis::tools());
        // Per-strip stats and the masking matrix (AI-4): the same render as Check Mix.
        tools.extend(strip_stats::tools());
        // The numbers of a proposal before and after (AI-4): an analysis too.
        tools.extend(measure::tools());
        Self { tools }
    }

    /// Adds a tool (later phases add generators and analyses this way).
    pub fn register(&mut self, tool: Tool) {
        self.tools.push(tool);
    }

    /// The tools, in the order the model is told about them.
    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    /// The tool called `name`.
    pub fn get(&self, name: &str) -> Option<&Tool> {
        self.tools.iter().find(|t| t.name == name)
    }

    /// The tools a request may call: all of them, or for an explaining request only those that
    /// explain. The tools offered to the model and the check on every call both ask this.
    pub fn offered(&self, explaining: bool) -> impl Iterator<Item = &Tool> {
        self.tools.iter().filter(move |t| !explaining || t.explains)
    }

    /// The activity line the call of `name` leaves in the conversation: the tool's line when it
    /// worked, its failure line (if any) when it failed. `None` for a name that is no tool.
    pub fn activity_line(&self, name: &str, failed: bool) -> Option<&'static str> {
        let tool = self.get(name)?;
        if failed {
            tool.on_failure
        } else {
            Some(tool.activity)
        }
    }

    /// The checks every call goes through, in order (the module documentation lists them): the
    /// limits, the tool, the arguments. The tool and its parsed arguments, or the error result.
    fn prepare(
        &self,
        run: &mut RequestRun,
        name: &str,
        args: &str,
        now_ms: u64,
    ) -> Result<(&Tool, Value), ToolResult> {
        let kind = self.get(name).map_or(ToolKind::Read, |t| t.kind);
        if let Err(e) = run.begin_call(kind, now_ms) {
            return Err(ToolResult::err(e));
        }
        let Some(tool) = self.get(name) else {
            let names: Vec<&str> = self.tools.iter().map(|t| t.name).collect();
            return Err(ToolResult::err(format!(
                "there is no tool `{name}`; the tools are: {}",
                names.join(", ")
            )));
        };
        if run.explaining && !tool.explains {
            let allowed: Vec<&str> = self.offered(true).map(|t| t.name).collect();
            return Err(ToolResult::err(format!(
                "`{name}` is not available in this request: it only explains (use {}) and proposes nothing",
                allowed.join(", ")
            )));
        }
        let text = if args.trim().is_empty() { "{}" } else { args };
        let value: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                return Err(ToolResult::err(format!(
                    "the arguments of `{name}` are not valid JSON ({e}); send one complete JSON object"
                )));
            }
        };
        if !value.is_object() {
            return Err(ToolResult::err(format!(
                "the arguments of `{name}` must be a JSON object"
            )));
        }
        let mut strings = Vec::new();
        schema::strings(&value, &mut strings);
        if strings.iter().any(|s| looks_like_path(s)) {
            return Err(ToolResult::err(
                "paths and addresses are not accepted: name things by their alias (t3, d12, c41)",
            ));
        }
        if let Err(e) = validate(&tool.schema, &value, "") {
            return Err(ToolResult::err(format!(
                "invalid arguments for `{name}`: {e}{}",
                tool.repair_hint
            )));
        }
        Ok((tool, value))
    }

    /// Starts the tool `name`: a plain tool runs now and gives its result; an analysis tool
    /// resolves its arguments, starts a worker on a copy of the song and gives a
    /// [`PendingCall`] to poll ([`Self::poll`]), so the interface thread never waits for it.
    /// The checks and the limits are those of [`Self::call`].
    pub fn begin(
        &self,
        host: &mut dyn AssistHost,
        run: &mut RequestRun,
        name: &str,
        args: &str,
        now_ms: u64,
    ) -> Begun {
        let (tool, value) = match self.prepare(run, name, args, now_ms) {
            Ok(found) => found,
            Err(result) => return Begun::Done(result),
        };
        let drafted = Cell::new(false);
        let call = Call {
            request: &run.id,
            created: &run.created,
            budget: &run.budget,
            proposals: run.proposals(),
            drafted: &drafted,
        };
        if let Some((plan, _)) = tool.analysis {
            let started = plan(host, &call, &value).and_then(|plan| {
                let id = host.analysis_start(&plan.spec)?;
                Ok(PendingCall {
                    id,
                    tool: tool.name,
                    plan,
                })
            });
            return match started {
                Ok(pending) => Begun::Pending(pending),
                Err(e) => Begun::Done(ToolResult::err(e)),
            };
        }
        let result = (tool.handler)(host, &call, &value);
        if drafted.get() {
            run.proposal_drafted();
        }
        Begun::Done(match result {
            Ok(content) => ToolResult::ok(content),
            Err(e) => ToolResult::err(e),
        })
    }

    /// The result of a started analysis, once its worker has answered; `None` while it runs.
    pub fn poll(&self, host: &mut dyn AssistHost, pending: &PendingCall) -> Option<ToolResult> {
        let answer = host.analysis_poll(pending.id)?;
        Some(self.finish(host, pending, answer))
    }

    fn finish(
        &self,
        host: &mut dyn AssistHost,
        pending: &PendingCall,
        answer: Answer,
    ) -> ToolResult {
        let Some((_, report)) = self.get(pending.tool).and_then(|t| t.analysis) else {
            return ToolResult::err("this tool does not run on a worker");
        };
        match answer.and_then(|output| report(host, &pending.plan, output)) {
            Ok(content) => ToolResult::ok(content),
            Err(e) => ToolResult::err(format!("the analysis did not finish: {e}")),
        }
    }

    /// Runs the tool `name` with `args` (the JSON text the model wrote) for the request `run`, at
    /// `now_ms` on the caller's monotonic clock, and waits for an analysis to finish: for tests
    /// and the QA tools. The app starts tools with [`Self::begin`] and polls. Never panics on bad
    /// arguments.
    pub fn call(
        &self,
        host: &mut dyn AssistHost,
        run: &mut RequestRun,
        name: &str,
        args: &str,
        now_ms: u64,
    ) -> ToolResult {
        match self.begin(host, run, name, args, now_ms) {
            Begun::Done(result) => result,
            Begun::Pending(pending) => {
                let answer = host.analysis_wait(pending.id);
                self.finish(host, &pending, answer)
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod analysis_tests;
#[cfg(test)]
mod explain_tests;
#[cfg(test)]
mod tests;
