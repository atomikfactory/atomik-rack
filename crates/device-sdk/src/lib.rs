//! Atomik Rack device SDK: static device descriptors, the [`Device`] trait, the per-batch
//! [`ProcessContext`] and the device [`Registry`].
//!
//! This crate is a stable contract: public changes need review.

mod context;
mod descriptor;
pub mod headphone;
mod midi_tap;
mod modulation;
mod panel;
mod player;
mod plugin;
mod plugin_category;
mod registry;
mod reserve;
mod samples;
mod scope;

pub use context::ProcessContext;
pub use descriptor::{
    DescriptorError, DeviceDescriptor, DeviceKind, Direction, SocketDescriptor, SocketId,
    SocketKind,
};
pub use midi_tap::{MIDI_TAP_EVENTS, MidiEvent, MidiTap, releases as midi_releases};
pub use modulation::{
    MAX_MOD_SOURCES, MAX_MOD_TARGETS, MOD_SLOT_FIELDS, MOD_SLOT_PARAMS, MOD_SLOTS, ModBus,
    ModField, ModSource, ModTables, ModTarget, is_mod_slot_key, join_params, mod_param_key,
    mod_slot_params,
};
pub use panel::{ControlKind, PanelControl, PanelLayout, PanelSocket, RACK_UNIT, RACK_WIDTH};
pub use player::{
    CURVE_ROWS, CurveStep, CvSeqData, DRUM_LANES, DrumData, DrumLane, DrumPattern, DrumRole,
    DrumStep, MAX_CV_PATTERNS, MAX_DRUM_PATTERNS, MAX_FLAM, MAX_PATTERNS, MAX_RATCHET,
    MAX_STEP_PATTERNS, MAX_STEPS, PatternData, PlayerData, PlayerDataRef, SeqResolution, StepData,
    StepSeqData,
};
pub use plugin::{
    AUX_OUT_KEYS, CLAP_PREFIX, CV_AMOUNT_KEYS, CV_DEST_KEYS, CV_IN_KEYS, Channels, LayoutChange,
    LazyDescriptor, MAX_AUX_OUTPUTS, MAX_INTERNED_DESCRIPTORS, MAX_PLUGIN_PARAMS, MPE_SEND_KEY,
    PLUGIN_CV_INPUTS, PluginFormat, PluginKindHint, PluginLayout, PluginParamInfo, PluginRef,
    PluginStandIn, PluginStateBlob, RunMode, VST3_PREFIX, descriptor_for, descriptor_for_shared,
    is_plugin_type_id,
};
pub use plugin_category::{EffectKind, PluginCategory, PluginClass};
pub use registry::{DeviceEntry, DeviceFactory, Registry, RegistryError};
pub use reserve::{Reserver, Spare, apply_param, reserve_param, reserve_samples};
pub use samples::{
    LoopMode, MAX_RR_LEN, MAX_VEL_XFADE, MAX_ZONE_GROUPS, SampleBuffer, SampleMap, SampleMapError,
    SampleMapRef, TriggerMode, ZONE_CUTOFF_RANGE, ZONE_ENV_MS, ZONE_FILTER_MODES, ZONE_GAIN_RANGE,
    ZONE_TRANSPOSE_RANGE, ZONE_TUNE_RANGE, Zone, ZoneEnv, ZoneExt, ZoneFilter, velocity_fade,
    velocity_to_7bit,
};
pub use scope::{LARGE_SCOPE_FRAMES, SCOPE_FRAMES, ScopeTap};

use atomik_core::{ParamId, SampleRate};
use std::sync::Arc;

/// Maximum number of values a device can publish through [`Device::meter_values`].
pub const MAX_METER_VALUES: usize = 64;

/// Information passed to [`Device::prepare`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrepareInfo {
    /// Sample rate the device will run at.
    pub sample_rate: SampleRate,
    /// Deterministic seed for any pseudo-random source in the device.
    pub seed: u64,
}

/// A rack device. Implementations must be real-time safe in every method except [`Device::prepare`].
pub trait Device: Send + 'static {
    /// The static description of this device type.
    fn descriptor(&self) -> &'static DeviceDescriptor;

    /// Non-RT. The only place a device may allocate. Called before the first `process`
    /// and whenever the sample rate changes. Must leave the device in a reset state.
    fn prepare(&mut self, info: &PrepareInfo);

    /// RT-safe. Clears all audio state (voices, delay lines, smoothers) without allocating.
    fn reset(&mut self);

    /// RT-safe. Sets a parameter to an already-clamped plain value.
    fn set_param(&mut self, id: ParamId, plain: f32);

    /// RT-safe. Processes exactly one batch. Must not allocate, lock or block.
    /// Output batches arrive zeroed.
    fn process(&mut self, ctx: &mut ProcessContext<'_>);

    /// RT-safe. Processes one stage of a multi-stage device. Stage `s` may read
    /// inputs of stage <= `s` and writes outputs of stage `s` (which arrive zeroed). The
    /// default runs [`Device::process`] for stage 0 and does nothing for other stages.
    fn process_stage(&mut self, stage: u8, ctx: &mut ProcessContext<'_>) {
        if stage == 0 {
            self.process(ctx);
        }
    }

    /// RT-safe. Installs a new sample map (or none) and returns a map the caller must drop off
    /// the audio thread: the previous map, a map still draining voices, or
    /// `map` itself when the device takes no samples (the default). Must not allocate.
    fn swap_samples(&mut self, map: Option<SampleMapRef>) -> Option<SampleMapRef> {
        map
    }

    /// RT-safe. Installs new pattern data (or none) and returns data the caller must drop off
    /// the audio thread: the previous data, or `data` itself when the
    /// device takes none (the default). Applies at a batch boundary (the engine calls it
    /// between batches) and must not cut a sounding note. Must not allocate.
    fn swap_player_data(&mut self, data: Option<PlayerDataRef>) -> Option<PlayerDataRef> {
        data
    }

    /// Opt-in to [`Device::meter_values`]. The engine reads it once, when the device is
    /// inserted (after `prepare` and the initial params), and only calls `meter_values` for
    /// devices that answered `true`; every other device costs one bool test per batch and
    /// publishes nothing. Non-RT.
    fn has_meter_values(&self) -> bool {
        false
    }

    /// RT-safe. Writes up to `out.len()` (at most [`MAX_METER_VALUES`]) display values (gain
    /// reduction, loudness, band energies...) into `out` and returns how many it wrote; the
    /// default writes none. Called by the engine on the audio thread once per batch, after the
    /// device's last stage. Values are the latest ones, not accumulated: a device that wants
    /// peak-hold does it itself. Only called when [`Device::has_meter_values`] is true. Must not
    /// allocate, lock or block.
    fn meter_values(&self, _out: &mut [f32]) -> usize {
        0
    }

    /// Opt-in to a [`ScopeTap`]: the ring of recent stereo frames the UI analyses (spectrum,
    /// goniometer). Read once by the engine, when the device is inserted or its plan is
    /// submitted, and handed to the UI through the meter bank; the device keeps its own clone
    /// and pushes every batch it processes. Non-RT; the default is no tap.
    fn scope_tap(&self) -> Option<Arc<ScopeTap>> {
        None
    }

    /// Opt-in to a [`MidiTap`]: the queue of timestamped MIDI messages the app's output thread
    /// sends to a port (the MIDI Out device). Read once by the engine, when the device is
    /// inserted or its plan is submitted, and handed to the app through the meter bank; the device
    /// keeps its own clone and pushes the messages it makes while it processes. Non-RT; the
    /// default is no tap.
    fn midi_tap(&self) -> Option<Arc<MidiTap>> {
        None
    }

    /// RT-safe. Whether the device has gone silent and may be left uncalled while its inputs
    /// stay silent. The engine asks once after the last stage of each `process` and, while the
    /// answer was `true`, does not call `process` (or a stage of it) for a batch in which
    ///
    /// * every audio and CV input (of the stage, for a multi-stage device, less the sockets
    ///   [`Device::idle_ignored_inputs`] names) is `+0.0` in every sample (bitwise: `-0.0` and
    ///   NaN are not),
    /// * no note event, playback batch or parameter change reaches the device, and
    /// * the transport only advances (same tempo, same playing state, no jump of the position),
    ///
    /// and calls [`Device::idle_advance_stage`] (which is [`Device::idle_advance`] for a
    /// single-stage device) once instead. Any other call into the device (`set_param`,
    /// `swap_samples`, `swap_player_data`) makes the engine ask again after the next `process`.
    ///
    /// A multi-stage device is decided stage by stage: a stage that is called (its inputs are not
    /// silent) ends the answer for the stages after it in the same batch, so they are called too
    /// and the engine asks again after the last one; a stage that is skipped leaves the later
    /// ones free to be called or skipped by their own inputs. Such a device must leave what it
    /// hands from one stage to the next exactly as a silent stage would
    /// ([`Device::idle_advance_stage`]).
    ///
    /// **Contract.** A device may answer `true` only if, from its present state, processing a
    /// batch with such inputs would (i) write only `+0.0` to every output, (ii) emit no note,
    /// and (iii) leave the device in exactly the state [`Device::idle_advance`] (BATCH frames)
    /// leaves it in, a state in which it would answer `true` again. Every tail, ramp, smoother
    /// and filter state must already be at its exact resting value. A source (anything that
    /// makes sound or CV from nothing or from the song position) never answers `true`.
    /// Called on the audio thread: no allocation, no lock, cheap. The default is `false`: the
    /// device is called every batch.
    fn quiescent(&self) -> bool {
        false
    }

    /// RT-safe. Advances whatever runs free in the device (an LFO phase, a counter) by `frames`
    /// samples, exactly as `process` would have advanced it over a silent batch; called in
    /// place of `process` for a batch the engine skipped (see [`Device::quiescent`]). The
    /// default does nothing. Same audio-thread rules as `process`.
    fn idle_advance(&mut self, _frames: usize) {}

    /// RT-safe. [`Device::idle_advance`] for stage `stage` of a multi-stage device: what the
    /// stage would have done to the device's state over a silent batch (and nothing else). The
    /// default is `idle_advance`, which is right for a single-stage device (its stage is 0).
    fn idle_advance_stage(&mut self, _stage: u8, frames: usize) {
        self.idle_advance(frames);
    }

    /// Read once, when the engine builds the node (non-RT). Audio or CV inputs that the engine
    /// leaves out of its test that the inputs are silent: an input that only scales what the
    /// device makes from its other inputs (a gain that multiplies a signal that is silent) and so
    /// cannot make a silent batch sound. Empty by default.
    fn idle_ignored_inputs(&self) -> &'static [SocketId] {
        &[]
    }

    /// RT-safe. Whether `stage` of a multi-stage device makes its outputs from the device's own
    /// state whatever its inputs (a gain it publishes, say): the engine then calls it every
    /// batch, also while the device is quiescent, and a call of it does not end the answer for
    /// the stages after it. Only asked of a quiescent multi-stage device. The default is
    /// `false`.
    fn idle_stage_runs(&self, _stage: u8) -> bool {
        false
    }

    /// Processing latency in frames introduced by this device.
    fn latency_frames(&self) -> u32 {
        0
    }

    /// Whether [`Device::latency_frames`] may change after the device was inserted (a parameter,
    /// a plugin reporting a new latency). The engine re-reads the latency of every device that
    /// answers true once per batch; a device that answers false is read once, when it is
    /// inserted, and costs nothing per batch. Read once, non-RT. Any device that overrides
    /// `latency_frames` must also override this to say whether the answer can change; the
    /// default (false) is for the devices that have no latency.
    fn variable_latency(&self) -> bool {
        false
    }

    /// True when the engine must run this device on the audio callback thread and never hand it
    /// to a render worker (plugins that assume a stable thread). Read on the
    /// audio thread each time the device is about to be dispatched, so it may change at run
    /// time; implementations answer from a plain field or an atomic and must not block.
    fn pinned_to_audio_thread(&self) -> bool {
        false
    }

    /// Non-RT. Read once, when the device is inserted: the object the control side asks for
    /// memory the device needs later than [`Device::prepare`] (see [`Reserver`]). It reflects what
    /// the device holds now. The default is `None`: the device holds all it needs.
    fn reserver(&self) -> Option<Box<dyn Reserver>> {
        None
    }

    /// RT-safe. Installs memory a [`Reserver`] made and returns the [`Spare`] to drop off the
    /// audio thread: the memory it replaces (swap the contents, so the box is reused), or
    /// `spare` itself when the device has no use for it (the default). Must not allocate.
    fn install_spare(&mut self, spare: Spare) -> Option<Spare> {
        Some(spare)
    }

    /// RT-safe. Whether the devices of this device's park group (see the engine's `set_park_group`) are
    /// parked: not run, not advanced, outputs `+0.0`. Read at the start of every batch, so a change
    /// takes effect in the next batch. The engine resets a device when it is parked. The default is
    /// `false`; only the container split answers otherwise.
    fn parked(&self) -> bool {
        false
    }

    /// Non-RT. Tells the device whether it runs live or in an offline bounce. Called before the device is inserted; the default ignores it.
    fn set_run_mode(&mut self, _mode: RunMode) {}
}
