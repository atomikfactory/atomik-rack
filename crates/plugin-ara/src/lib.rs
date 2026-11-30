//! The host side of ARA (Audio Random Access), format-neutral: how the host describes a song to
//! an ARA plug-in and lets it read the song's audio.
//!
//! This layer is the graph of a document ([`GraphSpec`]: musical context, region sequences, audio
//! sources, audio modifications, playback regions) with [`plan`], the pure planner, and the
//! interface tables the plug-in calls: audio access over a [`SourceOpener`] (reads on the
//! plug-in's threads, exact, silent outside the file, 32 or 64 bit), model updates, transport
//! requests and the archive writer. Every `extern "C"` entry catches panics.

mod access;
mod events;
pub mod graph;
mod state;
mod tables;

pub use access::{MemoryOpener, SourceOpener, SourceRead};
pub use events::{AnalysisState, AraEvent, PlaybackRequest};
pub use graph::{
    BarPoint, Color, ContextSpec, GraphError, GraphOp, GraphSpec, MAX_PERSISTENT_ID,
    ModificationId, ModificationSpec, RegionId, RegionSpec, SequenceId, SequenceSpec, SourceId,
    SourceSpec, TempoPoint, apply_op, apply_ops, plan, plan_teardown, valid_persistent,
};
