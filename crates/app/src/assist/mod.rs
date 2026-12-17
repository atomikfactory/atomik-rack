//! The assistant's proposals: how the AI co-producer's edits are drafted, previewed and accepted.
//!
//! The model never edits the song. It writes a **proposal**: a titled list of items, each a few
//! ops in the vocabulary of [`atomik_model::assist_ops`], naming things by alias
//! ([`atomik_model::assist_alias`]). Nothing happens until the user acts:
//!
//! * **Draft** ([`AppCore::assist_propose`](crate::app_core::AppCore::assist_propose)): the ops
//!   are compiled to commands and applied to a *copy* of the song. A refused op comes back as
//!   an error sentence for the model; the card's diff is `doc_compare` of the copy against the
//!   song. Notes from generators wait in the store as drafts.
//! * **Preview**: the commands are applied to the song as a *trial*
//!   ([`atomik_model::Document::apply_trial`]): the song really changes, so every view shows it
//!   and the engine plays it, and nothing is on the undo stack. Cancelling puts the song and the
//!   redo history back; any edit of the user's does the same (the proposal stays).
//! * **Accept**: the trial becomes **one undo step** called `Assistant: <title>`. Accepting
//!   without a preview applies and commits at once; accepting only some items applies those and
//!   what they depend on.
//! * **Reject**: the proposal is kept and can be opened again.
//! * **Stale**: when the song has changed since the draft, the ops are compiled again against
//!   it; if they still apply the card says so and shows the fresh diff, else it is stale with
//!   the reason.
//!
//! Preview and accept are refused while recording; they work while playing.
//!
//! Proposals, drafts and aliases are app data: the project file does not change.
//!
//! What the model reads and calls lives in [`tools`]: the song summary ([`summary`]), the read
//! tools, the proposal tools and the limits of a request. Names of the user's reach the model only
//! quoted, escaped and capped ([`text`]).

pub mod agent;
pub mod analysis;
pub mod audio;
mod base;
pub mod findings;
mod fixes;
pub mod inline;
mod library;
pub mod measure;
pub(crate) mod meters;
mod proposal;
mod store;
mod summary;
pub mod teach;
mod text;
pub mod tools;

pub use analysis::{AnalysisRuns, Output as AnalysisOutput, Spec as AnalysisSpec};
pub(crate) use base::BaseCache;
pub use base::BaseSong;
pub use findings::{FindingKind, Findings, StoredFinding};
pub(crate) use fixes::AssistFindings;
pub use fixes::FindingFixes;
pub use inline::{
    AnchorView, INLINE_RULES, InlineAnchor, InlineAsk, InlineContext, InlinePreset, InlineRequest,
    InlineTarget, ResolvedTarget, TargetKind,
};
pub(crate) use library::AssistLibrary;
pub use library::LibraryIds;
pub use measure::{Deltas, MeasureQuery};
pub use proposal::{
    MAX_ITEMS, MAX_NOTES, MAX_OPS, MAX_PER_REQUEST, Proposal, ProposalDraft, ProposalItem, Touches,
    check_items, closure, uncheck,
};
pub(crate) use store::{AppliedStep, Preview};
pub use store::{AssistState, Note, ProposalEntry, Status};
pub use summary::{
    Detail, SelectionInfo, SummaryCache, SummaryOptions, TOKEN_BUDGET, estimate_tokens,
};
pub use text::{LONG_CAP, NAME_CAP, clean, looks_like_path, quote};

/// Why a lifecycle call did nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistError {
    /// Recording: the song is being written and cannot change under the user.
    Recording,
    /// No proposal with this id.
    NoProposal(String),
    /// The proposal is not open (accepted or rejected).
    NotOpen(String),
    /// Nothing is left to apply (every chosen item is in the song, or none is chosen).
    NothingToApply,
    /// The item ids are wrong.
    BadItems(String),
    /// The proposal no longer applies; the text says why.
    Stale(String),
    /// The song refused a command that compiled; the preview was taken back.
    Refused(String),
}

impl std::fmt::Display for AssistError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssistError::Recording => {
                f.write_str("Recording is on: stop it to preview or accept a proposal")
            }
            AssistError::NoProposal(id) => write!(f, "There is no proposal `{id}`"),
            AssistError::NotOpen(id) => write!(f, "The proposal `{id}` is not open"),
            AssistError::NothingToApply => f.write_str("Nothing is left to apply"),
            AssistError::BadItems(m) | AssistError::Refused(m) => f.write_str(m),
            AssistError::Stale(m) => write!(f, "The song changed and this no longer applies: {m}"),
        }
    }
}

impl std::error::Error for AssistError {}

/// What a draft, a preview or an accept tells the card.
#[derive(Debug, Clone, PartialEq)]
pub struct AssistReport {
    /// The proposal.
    pub id: String,
    /// The items applied (previewed or accepted), in order.
    pub items: Vec<String>,
    /// What changes, as `doc_compare` lines.
    pub diff: Vec<String>,
    /// A remark (the song changed and it still applies).
    pub note: Option<Note>,
    /// Whether an item takes something away.
    pub destructive: bool,
    /// How many notes it writes.
    pub notes: usize,
}

#[cfg(test)]
mod command_tests;

#[cfg(test)]
mod fix_tests;

#[cfg(test)]
mod measure_tests;

#[cfg(test)]
mod summary_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
