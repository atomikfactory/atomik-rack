//! Atomik Rack audio engine: the editable [`Graph`], its compilation into an immutable
//! [`RenderPlan`], the real-time [`Engine`] with its non-RT [`EngineHandle`], and the
//! [`render_offline`] helper.
//!
//!
mod arena;
mod audio;
mod audio_follow;
mod audio_stretch;
mod console;
mod controllers;
mod engine;
mod fault;
mod graph;
mod interface;
mod io_peaks;
mod launch;
mod lens;
mod live;
mod load_gate;
mod offline;
mod phase_lock;
mod plan;
mod player;
mod preview;
mod preview_clock;
mod record;
mod reference;
mod seq;
mod stream;
mod sync;
pub mod timing;
mod tune;
mod workers;

pub use arena::{RoutingPlan, Topology, set_default_idle_skip};
pub use atomik_core::harmony::{ChordMark, KeyMark, ScaleSlot, ScaleTable, SongChord, SongHarmony};
pub use atomik_dsp::lens::{LensSettings, Voicing as LensVoicing};
pub use audio::{
    AssetId, Knot, SongAsset, SongAudioRegion, SongAudioTrack, SongFadeCurve, SongWarpMode,
    StreamSource, sin_quarter,
};
pub use console::{
    MAX_COMPENSATION_SECONDS, MAX_METER_VALUES, METER_CAPACITY, MeterReading, Meters, PdcReport,
};
pub use controllers::{RAMP_STEP, SongController, SongControllerKind};
pub use engine::{
    CONTROL_QUEUE_CAPACITY, DEFAULT_ARENA_CAPACITY, Engine, EngineError, EngineHandle, HotEdit,
    NOTE_QUEUE_CAPACITY, PARAM_QUEUE_CAPACITY, PLAN_QUEUE_CAPACITY, RETIRE_QUEUE_CAPACITY,
    SONG_EVENT_CAPACITY, ScheduledNote, TRANSPORT_QUEUE_CAPACITY, TimedEdit, new_engine,
    new_engine_with_arena, new_engine_with_options,
};
pub use graph::{Cable, DeviceInstanceId, Endpoint, EngineConfig, Graph, GraphError};
pub use interface::{INTERFACE_TYPE_ID, MAX_INTERFACE_CHANNELS, interface_descriptor};
pub use io_peaks::IoPeaks;
pub use launch::{
    LaunchAudioInput, LaunchCell, LaunchCommand, LaunchEvent, LaunchGrid, LaunchSlotInput,
    LaunchState, LaunchTrackInput, MAX_LAUNCH_TRACKS,
};
pub use live::{EngineOptions, FrameClock, LIVE_RELEASE_HEADROOM, LiveNoteSender, WorkerConfig};
pub use load_gate::{GateMode, set_default_gate_mode};
pub use offline::{
    OfflineError, OfflineJob, render_offline, render_offline_scripted, render_offline_song,
    render_offline_with, try_render_offline, try_render_offline_scripted, try_render_offline_song,
    try_render_offline_with,
};
pub use phase_lock::LockStrength;
pub use plan::{RELEASE_HEADROOM, RenderPlan};
pub use player::{HOLD_CAPACITY, lane_value};
pub use preview::{
    PREVIEW_RING_FRAMES, PreviewFeed, PreviewMonitor, PreviewStream, preview_channel,
};
pub use record::{LIMIT_RELEASE_FRAMES, RecordTap, TapChannel, TapControls};
pub use reference::{
    REFERENCE_FLOOR_LUFS, ReferenceBand, ReferenceSettings, ReferenceShared, ReferenceSolo,
};
pub use seq::{
    MAX_SPEED, MIN_SPEED, PreRoll, SongAutomation, SongCompiler, SongCurve, SongError,
    SongExprPoint, SongExpression, SongInput, SongNote, SongPoint, SongPosition, SongSnapshot,
    SongTempo, SongTiming, SongTrack, TransportCommand, TransportState, compile_song,
};
pub use sync::{
    CLOCK, CONTINUE, ExternalClock, ExternalState, SONG_POSITION, START, STOP, SyncConfig, SyncOut,
    TICKS_PER_CLOCK, TICKS_PER_POSITION, clocks_in, song_position_bytes, song_position_ticks,
};
#[doc(hidden)]
pub use workers::{WORKER_SPIN_LIMIT, WorkerStats};

#[cfg(test)]
atomik_testkit::install_alloc_guard!();
