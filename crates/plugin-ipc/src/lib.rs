//! The wire of the plugin sandbox: what the app process and an `atomik-plugin-host` child
//! share. No plugin format and no process spawning live here.
//!
//! * The shared audio block (one per plugin instance): a fixed `#[repr(C)]` layout mapped by
//!   both processes, with one request area and one response area, exchanged by sequence
//!   numbers. The engine side ([`ParentPort`]) never allocates, locks or makes a blocking call.
//! * The [`Doorbell`]: a cross-process wake-up whose `ring` never blocks.
//! * The control channel: length-prefixed JSON frames with an optional binary payload, and the
//!   messages in both directions.
//! * The group envelope: slot frames that let one child host several instances (see [`group`]).
//! * The ARA messages of a child that holds an ARA document, and their bounds (see [`ara`]).
//!
//! The contract is `not-for-git/plan/sandbox/03-interfaces.md`, section B.

#[cfg(windows)]
pub mod acl;
pub mod ara;
pub mod block;
pub mod child;
pub mod codec;
pub mod deadline;
pub mod doorbell;
pub mod frame;
pub mod group;
pub mod layout;
pub mod lifetime;
pub mod message;
pub mod parent;
pub mod state_stream;
pub mod stdio;

pub use block::{SharedBlock, block_file_name, default_block_dir, sweep_stale_blocks};
pub use child::{ChildPort, ChildWaker, MAX_PARK, Request};
pub use codec::{AudioOp, Before};
pub use deadline::Deadline;
pub use doorbell::{Doorbell, DoorbellName};
pub use frame::{read_frame, read_frame_filtered, read_frame_with, write_frame, write_frame_with};
pub use group::{
    FromGroup, GROUP_SLOT, MAX_GROUP_INSTANCES, SlotWriter, ToGroup, WireRoles, from_group_frame,
    read_from_group, read_slot_frame, read_to_group, to_group_frame, write_slot_frame,
};
pub use layout::{
    BLOCK_SIZE, MAGIC, MAX_CHANNELS, MAX_EVENTS_IN, MAX_EVENTS_OUT, MAX_FRAME_BYTES,
    MAX_GUI_DIMENSION, MAX_LOG_BYTES, MAX_REPLY_JSON_BYTES, PANIC_LOG_PREFIX, PROTOCOL_VERSION,
};
pub use message::{
    FromChild, MAX_PRESET_TEXT, MAX_PRESETS, ToChild, WireChannels, WireErrorKind, WireKind,
    WireLayout, WireLevel, WireParam, WireParent, WirePhase, WirePreset, into_backend_error,
};
pub use parent::{DeathHandle, ParentPort, Poll, ProcessorInfo, Response, Ticket};
pub use state_stream::{
    MAX_STATE_BYTES, STATE_CHUNK_BYTES, StateAssembler, Step, needs_stream, restore_frames,
    write_state_reply,
};
pub use stdio::take_frame_stdout;
