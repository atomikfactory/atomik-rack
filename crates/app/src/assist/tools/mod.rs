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
//! `revise_proposal`. The explain tools (`manual_search`, `manual_section`, `device_help`,
//! `control_help`, in `explain.rs`) read the program's own manual and help. `library_items`
//! (`library.rs`) lists the user's library by opaque ids, never by path. `measure_proposal`
//! (`measure.rs`) is an analysis: it renders the song before and after a proposal on a worker
//! and its answer comes later ([`ToolResult::pending`]).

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
mod theory;

pub use super::measure::MeasureQuery;
pub use grid::{find_clip, key_name, to_beats};
pub use library::{LibraryEntry, LibraryListing, LibraryQuery};
pub use limits::{RequestGate, RequestLimits, RequestRun, ToolKind};
pub use schema::validate;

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
    /// The request that drafted proposal `id`.
    fn proposal_request(&self, id: &str) -> Option<String>;
    /// Starts the offline measurement of a proposal on a worker and returns its ticket (see
    /// [`crate::app_core::AppCore::assist_start_measure`]). The default cannot measure.
    ///
    /// # Errors
    /// A sentence for the model.
    fn start_measure(&mut self, _query: MeasureQuery) -> Result<u64, String> {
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
    /// The limits it runs under.
    pub limits: &'a RequestLimits,
    /// The proposals the request has drafted so far.
    pub proposals: u32,
    /// Set by a handler that drafted a proposal (it counts against the request's proposals).
    pub drafted: &'a Cell<bool>,
    /// Set by a handler whose answer comes later, from a worker: the ticket the app core gives
    /// the result under ([`ToolResult::pending`]).
    pub deferred: &'a Cell<Option<u64>>,
}

/// A tool's handler: the arguments are already validated against its schema.
pub type Handler = fn(&mut dyn AssistHost, &Call<'_>, &Value) -> Result<String, String>;

/// One tool.
#[derive(Clone)]
pub struct Tool {
    /// The name the model calls it by.
    pub name: &'static str,
    /// What it does, for the model.
    pub description: &'static str,
    /// What it costs against the limits.
    pub kind: ToolKind,
    /// The JSON Schema of its arguments.
    pub schema: Value,
    handler: Handler,
}

impl Tool {
    /// A tool.
    pub fn new(
        name: &'static str,
        description: &'static str,
        kind: ToolKind,
        schema: Value,
        handler: Handler,
    ) -> Self {
        Self {
            name,
            description,
            kind,
            schema,
            handler,
        }
    }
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
    /// The text of the result (empty while [`Self::pending`]).
    pub content: String,
    /// The answer is not ready: a worker is making it. The ticket is what
    /// [`crate::app_core::AppCore::assist_measure_result`] gives it back under.
    pub pending: Option<u64>,
}

impl ToolResult {
    fn ok(content: String) -> Self {
        Self {
            is_error: false,
            content: cut(content),
            pending: None,
        }
    }

    fn err(content: impl Into<String>) -> Self {
        Self {
            is_error: true,
            content: cut(content.into()),
            pending: None,
        }
    }

    fn waiting(ticket: u64) -> Self {
        Self {
            is_error: false,
            content: String::new(),
            pending: Some(ticket),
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
        // The numbers of a proposal before and after (AI-4).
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

    /// Runs the tool `name` with `args` (the JSON text the model wrote) for the request `run`, at
    /// `now_ms` on the caller's monotonic clock. Never panics on bad arguments.
    pub fn call(
        &self,
        host: &mut dyn AssistHost,
        run: &mut RequestRun,
        name: &str,
        args: &str,
        now_ms: u64,
    ) -> ToolResult {
        let kind = self.get(name).map_or(ToolKind::Read, |t| t.kind);
        if let Err(e) = run.begin_call(kind, now_ms) {
            return ToolResult::err(e);
        }
        let Some(tool) = self.get(name) else {
            let names: Vec<&str> = self.tools.iter().map(|t| t.name).collect();
            return ToolResult::err(format!(
                "there is no tool `{name}`; the tools are: {}",
                names.join(", ")
            ));
        };
        let text = if args.trim().is_empty() { "{}" } else { args };
        let value: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                return ToolResult::err(format!(
                    "the arguments of `{name}` are not valid JSON ({e}); send one complete JSON object"
                ));
            }
        };
        if !value.is_object() {
            return ToolResult::err(format!("the arguments of `{name}` must be a JSON object"));
        }
        let mut strings = Vec::new();
        schema::strings(&value, &mut strings);
        if strings.iter().any(|s| looks_like_path(s)) {
            return ToolResult::err(
                "paths and addresses are not accepted: name things by their alias (t3, d12, c41)",
            );
        }
        if let Err(e) = validate(&tool.schema, &value, "") {
            return ToolResult::err(format!("invalid arguments for `{name}`: {e}"));
        }
        let drafted = Cell::new(false);
        let deferred = Cell::new(None);
        let result = {
            let call = Call {
                request: &run.id,
                created: &run.created,
                limits: &run.limits,
                proposals: run.proposals(),
                drafted: &drafted,
                deferred: &deferred,
            };
            (tool.handler)(host, &call, &value)
        };
        if drafted.get() {
            run.proposal_drafted();
        }
        match (result, deferred.get()) {
            (Ok(_), Some(ticket)) => ToolResult::waiting(ticket),
            (Ok(content), None) => ToolResult::ok(content),
            (Err(e), _) => ToolResult::err(e),
        }
    }
}

#[cfg(test)]
mod explain_tests;
#[cfg(test)]
mod tests;
