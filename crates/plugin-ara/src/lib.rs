//! The host side of ARA (Audio Random Access), format-neutral: how the host describes a song to
//! an ARA plug-in and lets it read the song's audio.
//!
//! This layer is the graph of a document ([`GraphSpec`]: musical context, region sequences, audio
//! sources, audio modifications, playback regions) and [`plan`], the pure planner that turns a
//! change of the song into an ordered list of [`GraphOp`]s, with [`apply_ops`] as the pure twin
//! of the plug-in that checks an order. No `unsafe` and no plug-in.

pub mod graph;

pub use graph::{
    BarPoint, Color, ContextSpec, GraphError, GraphOp, GraphSpec, MAX_PERSISTENT_ID,
    ModificationId, ModificationSpec, RegionId, RegionSpec, SequenceId, SequenceSpec, SourceId,
    SourceSpec, TempoPoint, apply_op, apply_ops, plan, plan_teardown, valid_persistent,
};
