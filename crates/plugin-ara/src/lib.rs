//! The host side of ARA (Audio Random Access), format-neutral: how the host describes a song to
//! an ARA plug-in and lets it read the song's audio.
//!
//! ARA lets a plug-in read the audio of clips at any position, keep its own edit state per
//! clip, and give back edited audio. This crate is the host's half of the interface, over the
//! types of [`atomik_ara_api`]:
//!
//! * [`graph`]: the graph of a document ([`GraphSpec`]: musical context, region sequences, audio
//!   sources, audio modifications, playback regions) and [`plan`], the pure planner that turns a
//!   change of the song into an ordered list of [`GraphOp`]s, with [`apply_ops`] as the pure twin
//!   of the plug-in that checks an order. No `unsafe` and no plug-in.
//! * [`AraHost`]: one plug-in's factory, the agreed API generation and the counted
//!   initialisation, and [`DocumentController`]: one document of that plug-in, with its edit
//!   cycles, sample access, notifications and the guard that keeps it alive longer than every
//!   instance bound to it. It registers itself with the plugin seam, so a format backend can bind
//!   an instance to it by id.
//! * [`AraDocument`]: the seam the owner of a document calls (begin and poll), over a
//!   [`LocalAraDocument`] in this process or the sandbox's remote one.
//! * The interface tables the plug-in calls: audio access over a [`SourceOpener`] (reads on the
//!   plug-in's threads, exact, silent outside the file, 32 or 64 bit), the musical context's
//!   content (tempo entries and bar signatures, built from the song's tempo map through a
//!   [`TempoLookup`] by [`musical_context`]), model updates, transport requests, and the archive
//!   writer and reader.
//!
//! * [`render_patch`]: what a bound playback renderer makes of a stretch of one source, driven
//!   block by block with the song's transport, as a [`Patch`] in source time that is copied into
//!   the buffer of its edit without touching what lies outside its range.
//!
//! Nothing here runs on an audio thread. Every `extern "C"` entry catches panics. The crate is
//! the only one of the host that holds `unsafe`; each block says why it is sound.

mod access;
mod context;
mod controller;
mod document;
mod error;
mod events;
pub mod graph;
mod host;
mod opener;
mod props;
mod render;
mod state;
mod tables;

pub use access::{MemoryOpener, SourceOpener, SourceRead};
pub use context::{TempoLookup, musical_context};
pub use controller::{ApplyOutcome, BindGuard, DocumentController};
pub use document::{AraAnswer, AraDocument, CallId, LocalAraDocument};
pub use error::AraError;
pub use events::{AnalysisState, AraEvent, PlaybackRequest};
pub use graph::{
    BarPoint, Color, ContextSpec, GraphError, GraphOp, GraphSpec, MAX_PERSISTENT_ID,
    ModificationId, ModificationSpec, RegionId, RegionSpec, SequenceId, SequenceSpec, SourceId,
    SourceSpec, TempoPoint, apply_op, apply_ops, plan, plan_teardown, valid_persistent,
};
pub use host::{AraAssert, AraHost, DocumentConfig, take_asserts};
pub use opener::{AraOpenConfig, AraOpener, AraOpening, LocalAraOpener, PendingAraOpen};
pub use render::{MAX_PATCH_FRAMES, Patch, RenderError, RenderJob, render_patch};
