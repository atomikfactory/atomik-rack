//! The engine boundary of [`crate::AppCore`]: [`EngineSink`], implemented by the live session
//! (an [`atomik_engine::EngineHandle`] plus audio and MIDI) and by [`RecordingSink`] in tests.

use crate::record::RecordedNote;
use crate::target::{NoteTarget, Target};
use atomik_core::{NoteKind, ParamId, Tempo};
use atomik_device_sdk::{Device, PlayerDataRef, SampleMapRef};
use atomik_engine::{
    DeviceInstanceId, Endpoint, EngineConfig, EngineError, MeterReading, PreviewStream, RecordTap,
    ReferenceSettings, RoutingPlan, SongInput, SongSnapshot, TapChannel, TapControls, Topology,
    TransportCommand, TransportState,
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Where [`crate::AppCore`] sends engine operations.
///
/// Every method runs on the UI thread and must not block on the audio thread.
pub trait EngineSink {
    /// Replaces the engine with a fresh, empty one built from `config` (open, new, audio
    /// restart). The core then inserts every device with ids 1, 2, 3… and submits one routing.
    fn reset(&mut self, config: &EngineConfig);
    /// [`atomik_engine::EngineHandle::insert_device`].
    fn insert_device(
        &mut self,
        id: DeviceInstanceId,
        device: Box<dyn Device>,
        params: &[(ParamId, f32)],
    ) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::remove_device`].
    fn remove_device(&mut self, id: DeviceInstanceId) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::submit_routing`].
    fn submit_routing(&mut self, plan: RoutingPlan) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::set_device_samples`]: installs a sampler's
    /// sample map (`None` clears it) in queue order after the device's insert.
    fn set_device_samples(
        &mut self,
        id: DeviceInstanceId,
        map: Option<SampleMapRef>,
    ) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::set_device_player_data`]: installs a step
    /// sequencer's pattern data (`None` clears it) in queue order after the device's insert.
    fn set_device_player_data(
        &mut self,
        id: DeviceInstanceId,
        data: Option<PlayerDataRef>,
    ) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::set_param`].
    fn set_param(
        &mut self,
        id: DeviceInstanceId,
        param: ParamId,
        plain: f32,
    ) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::set_tempo`].
    fn set_tempo(&mut self, tempo: Tempo) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::set_master_tune`].
    fn set_master_tune(&mut self, cents: f32, glide: bool) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::collect_garbage`]; called once per UI frame.
    fn collect_garbage(&mut self) -> usize;
    /// [`atomik_engine::EngineHandle::submit_song`]. `input` is what `song` was
    /// compiled from (the fake records it; the live session ignores it).
    fn submit_song(&mut self, input: &SongInput, song: SongSnapshot) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::transport`].
    fn transport(&mut self, command: TransportCommand) -> Result<(), EngineError>;
    /// [`atomik_engine::EngineHandle::transport_state`]: the latest published state (the
    /// default state when no engine runs).
    fn transport_state(&self) -> TransportState;
    /// Sends one live note to `target` now, on the live note path (audition).
    fn live_note(&mut self, target: Target, kind: NoteKind) -> Result<(), EngineError>;
    /// Plays one note of played input (the Piano Keys) to `target` as a note from the MIDI
    /// input is: on the live note path, and offered to the take recorder when its device is
    /// armed. Audition ([`Self::live_note`]) is never recorded.
    fn play_note(&mut self, target: Target, kind: NoteKind) -> Result<(), EngineError>;
    /// Arms (non-empty) or disarms (empty) MIDI recording: live notes routed to one of
    /// `devices` are captured with their engine frame.
    fn set_recording(&mut self, devices: &[DeviceInstanceId]);
    /// Taps the notes the engine devices `devices` receive (empty removes every tap): what a
    /// player stack generates for its instrument, for Direct Record. The notes come back from
    /// [`Self::drain_recorded`] with the device id. The default does nothing (no engine).
    fn set_note_taps(&mut self, _devices: &[DeviceInstanceId]) {}
    /// [`atomik_engine::EngineHandle::preview_player`]: the note players that run a preview clock
    /// (the song transport stands still and they play from their pattern start); empty stops
    /// every preview. A device already previewing keeps its clock, one that is not starts a new
    /// one. The default does nothing (no engine).
    fn set_previews(&mut self, _devices: &[DeviceInstanceId]) {}
    /// Moves the captured live notes into `out` (oldest first).
    fn drain_recorded(&mut self, out: &mut Vec<RecordedNote>);
    /// [`atomik_engine::EngineHandle::launch_states`]: what the clip launcher's tracks do, one
    /// entry per launch track of the last submitted song. The default reports nothing.
    fn launch_states(&self, out: &mut Vec<atomik_engine::LaunchState>) {
        out.clear();
    }
    /// [`atomik_engine::EngineHandle::next_launch_event`]: the next launch or stop the player made.
    fn next_launch_event(&mut self) -> Option<atomik_engine::LaunchEvent> {
        None
    }
    /// [`atomik_engine::EngineHandle::hold_automation`]: the song player leaves these
    /// `(device, param)` lanes alone (empty releases them). A take that writes automation
    /// holds the lanes it writes. The default does nothing (no engine).
    fn hold_automation(&mut self, _lanes: &[(DeviceInstanceId, ParamId)]) {}
    /// The live-notes target cell the sink's MIDI input reads, if it has one; the core
    /// publishes the target there. `None` (the default) makes the core create its own.
    fn note_target(&self) -> Option<Arc<NoteTarget>> {
        None
    }
    /// The control hub the sink's MIDI input fills (the mappings read it); `None` (the default)
    /// makes the core create its own, which only injected messages reach.
    fn control_hub(&self) -> Option<Arc<crate::midi_control::ControlHub>> {
        None
    }
    /// [`atomik_engine::EngineHandle::latency_epoch`]: when it moves, the core
    /// refills the latencies and resubmits the routing. 0 when no engine runs.
    fn latency_epoch(&self) -> u64 {
        0
    }
    /// [`atomik_engine::EngineHandle::fill_latencies`]: copies the engine's
    /// `Device::latency_frames()` into `topology` before a compile.
    fn fill_latencies(&self, _topology: &mut Topology) {}
    /// [`atomik_engine::Meters::read`]: reads (and resets the peak of) a metered
    /// output; `None` when it is not metered or no engine runs. Lock-free.
    fn read_meter(&self, _endpoint: Endpoint) -> Option<MeterReading> {
        None
    }
    /// [`atomik_engine::Meters::device_values`]: the values a device published with
    /// `Device::meter_values` into `out`, as `(count, publish sequence)`; `None` when the
    /// device publishes nothing or no engine runs. Lock-free.
    fn read_device_meter_values(
        &self,
        _id: DeviceInstanceId,
        _out: &mut [f32],
    ) -> Option<(usize, u64)> {
        None
    }
    /// [`atomik_engine::timing::set_enabled`]: starts or stops timing every device's
    /// processing (the per-device CPU readout). Without an engine it does nothing.
    fn set_cpu_timing(&mut self, _on: bool) {}
    /// [`atomik_engine::Meters::device_cpu`]: the processing time of a device and the audio time
    /// rendered, as one sample; `None` while the timing is off or the device is not in the
    /// engine. Lock-free.
    fn read_device_cpu(&self, _id: DeviceInstanceId) -> Option<atomik_engine::timing::CpuSample> {
        None
    }
    /// [`atomik_engine::Meters::scope_tap`]: copies the newest frames of the scope tap of a
    /// spectrum or phase meter device into `left` and `right` (oldest first, at most their
    /// length) and returns `(frames copied, the tap's write position)`; `None` when the device
    /// has no tap or no engine runs. Lock-free.
    fn read_device_scope(
        &self,
        _id: DeviceInstanceId,
        _left: &mut [f32],
        _right: &mut [f32],
    ) -> Option<(usize, u64)> {
        None
    }
    /// [`atomik_device_sdk::ScopeTap::set_live`] of the scope tap of a device: tells a console
    /// strip or a plugin device that a meter panel looks at its output (the device writes its
    /// tap only while this is on). Returns whether the device has a tap; without an engine it
    /// does nothing and returns false.
    fn set_device_scope_live(&mut self, _id: DeviceInstanceId, _live: bool) -> bool {
        false
    }
    /// [`atomik_device_sdk::ScopeTap::set_observed`] of the scope tap of a device: tells a
    /// mastering device or a phase meter whether a panel (or any other reader) wants its
    /// display-only metering. Sent when it changes. Returns whether the device has a tap; without
    /// an engine it does nothing and returns false.
    fn set_device_observed(&mut self, _id: DeviceInstanceId, _observed: bool) -> bool {
        false
    }
    /// [`atomik_device_sdk::ScopeTap::set_pre`] of the scope tap of a device: whether a meter
    /// panel wants the signal before the fader (a plugin device: before the plugin) instead of
    /// after it. Sent every frame like the live flag. Returns whether the device has a tap.
    fn set_device_scope_point(&mut self, _id: DeviceInstanceId, _pre: bool) -> bool {
        false
    }
    /// [`atomik_device_sdk::ScopeTap::reserve`] of the scope tap of a device: makes the ring of a
    /// console strip, the master, an EQ or a plugin device (256 KiB, on the calling thread, which
    /// is never the audio thread) before something that is not the live flag makes the device
    /// write (the Spectrum EQ window's `internal.tap_live`). Returns whether the device has a tap.
    fn reserve_device_scope(&mut self, _id: DeviceInstanceId) -> bool {
        false
    }
    /// [`atomik_device_sdk::ScopeTap::reserve_large`] of the scope tap of a device: allocates the
    /// large ring (1 MiB, on the calling thread, which is never the audio thread) so that
    /// analysis windows of 32768 and 65536 points work. Returns whether the device has a tap.
    fn reserve_device_scope_large(&mut self, _id: DeviceInstanceId) -> bool {
        false
    }
    /// The output port each MIDI Out device chose, by device id (`None`: the settings' port).
    /// The sink sends the device's messages there. The default does nothing (no MIDI).
    fn set_midi_out_ports(&mut self, _ports: &[(DeviceInstanceId, Option<String>)]) {}
    /// What MIDI clock is doing: whether the clock is sent, and whether (and to what) the
    /// transport follows an external one. The default is nothing, so the transport is the app's.
    fn sync_status(&self) -> crate::status::SyncStatus {
        crate::status::SyncStatus::default()
    }
    /// What the MIDI output thread has sent so far; all zero without one.
    fn midi_out_stats(&self) -> atomik_midi_io::out::OutStats {
        atomik_midi_io::out::OutStats::default()
    }
    /// [`atomik_engine::EngineHandle::record_tap_gained`]: starts copying the host input
    /// `channels` into a ring of `capacity_frames` for the audio recorder, each through its
    /// strip of `controls` (the track's input gain and clip-safe switch). `None` when no engine
    /// runs (the default).
    fn start_audio_record(
        &mut self,
        _channels: &[TapChannel],
        _capacity_frames: usize,
        _controls: Arc<TapControls>,
    ) -> Option<RecordTap> {
        None
    }
    /// [`atomik_engine::EngineHandle::stop_record_tap`]: stops the tap (frames in the ring
    /// stay drainable).
    fn stop_audio_record(&mut self) {}
    /// The compensation in frames that moves a recording onto the timeline
    /// ([`crate::audio_record::record_offset_frames`]: the measured input and output latencies,
    /// the engine FIFO and the user offset).
    fn record_offset_frames(&self) -> i64 {
        crate::audio_record::record_offset_frames(0, 0, 0)
    }
    /// Streamed audio the engine could not deliver in time so far
    /// ([`atomik_engine::EngineHandle::stream_underruns`]).
    fn stream_underruns(&self) -> u64 {
        0
    }
    /// [`atomik_engine::EngineHandle::stream_primed`]: every streamed track has its read-ahead
    /// (true when nothing streams or no engine runs).
    fn stream_primed(&self) -> bool {
        true
    }
    /// The streaming threshold override in bytes (the hidden setting), if any.
    fn stream_threshold_bytes(&self) -> Option<u64> {
        None
    }
    /// The audio budget override in bytes (the hidden setting), if any.
    fn stream_budget_bytes(&self) -> Option<u64> {
        None
    }
    /// The channel counts of the host audio device, `(inputs, outputs)`, while a stream runs
    /// (the Audio I/O lamps turn red for a cabled socket the device does
    /// not have). `None` for the offline sink and while audio is off: every channel counts as
    /// available.
    fn host_channels(&self) -> Option<(u16, u16)> {
        None
    }
    /// Whether an engine exists to take devices (false while audio is off). Plugin instances are
    /// only created while it does, since a device handed to no engine is dropped at once.
    fn has_engine(&self) -> bool {
        true
    }
    /// Why no engine runs, when the last start failed (shown on plugin panels that wait).
    fn engine_error(&self) -> Option<String> {
        None
    }
    /// Whether the audio stream is being opened: [`Self::has_engine`] is false until it is, and
    /// the control calls made meanwhile are kept for the engine. False for a sink that opens
    /// nothing.
    fn audio_starting(&self) -> bool {
        false
    }
    /// [`atomik_engine::EngineHandle::preview_start`]: plays a file browser preview (live only;
    /// the engine fades a previous one out). Without an engine the stream is dropped, which its
    /// feed sees as abandoned.
    fn preview_start(&mut self, _stream: PreviewStream, _gain: f32) -> Result<(), EngineError> {
        Ok(())
    }
    /// [`atomik_engine::EngineHandle::preview_stop`].
    fn preview_stop(&mut self) -> Result<(), EngineError> {
        Ok(())
    }
    /// [`atomik_engine::EngineHandle::preview_active`]: false when no engine runs.
    fn preview_active(&self) -> bool {
        false
    }
    /// [`atomik_engine::EngineHandle::reference_start`]: loads a reference stream and applies
    /// the settings (live only). Without an engine the stream is dropped.
    fn reference_start(
        &mut self,
        _stream: PreviewStream,
        _settings: ReferenceSettings,
    ) -> Result<(), EngineError> {
        Ok(())
    }
    /// [`atomik_engine::EngineHandle::reference_set`].
    fn reference_set(&mut self, _settings: ReferenceSettings) -> Result<(), EngineError> {
        Ok(())
    }
    /// The short-term loudness of the mix in LUFS the engine measures while the reference voice
    /// is told to measure; `None` while it is not measured or no engine runs.
    fn reference_level(&self) -> Option<f32> {
        None
    }
    /// [`atomik_engine::EngineHandle::lens_set`]: the translation lens of the live output.
    fn lens_set(&mut self, _settings: atomik_engine::LensSettings) -> Result<(), EngineError> {
        Ok(())
    }
}

/// One call recorded by [`RecordingSink`].
#[derive(Debug, Clone, PartialEq)]
pub enum SinkCall {
    /// [`EngineSink::reset`].
    Reset {
        /// Sample rate in Hz.
        sample_rate: f64,
        /// Tempo in BPM.
        tempo_bpm: f64,
        /// Output channels.
        output_channels: u16,
        /// Patch seed.
        seed: u64,
        /// The interface channels that are switched off.
        channels_off: atomik_core::ChannelsOff,
    },
    /// [`EngineSink::insert_device`].
    Insert {
        /// Instance id.
        id: DeviceInstanceId,
        /// Device type id (from the instance's descriptor).
        type_id: &'static str,
        /// Params applied after prepare.
        params: Vec<(ParamId, f32)>,
    },
    /// [`EngineSink::remove_device`].
    Remove(DeviceInstanceId),
    /// [`EngineSink::submit_routing`]: the plan's processing order.
    Routing(Vec<DeviceInstanceId>),
    /// [`EngineSink::hold_automation`].
    Hold(Vec<(DeviceInstanceId, ParamId)>),
    /// [`EngineSink::set_param`].
    Param {
        /// Device.
        id: DeviceInstanceId,
        /// Param.
        param: ParamId,
        /// Plain value.
        plain: f32,
    },
    /// [`EngineSink::set_device_samples`]: the map that was sent (`None` clears it).
    Samples {
        /// Device.
        id: DeviceInstanceId,
        /// The map.
        map: Option<SampleMapRef>,
    },
    /// [`EngineSink::set_device_player_data`]: the data that was sent (`None` clears it).
    PlayerData {
        /// Device.
        id: DeviceInstanceId,
        /// The pattern data.
        data: Option<PlayerDataRef>,
    },
    /// [`EngineSink::set_tempo`] in BPM.
    Tempo(f64),
    /// [`EngineSink::set_master_tune`]: cents and whether the engine glides.
    Tune {
        /// The master tune in cents.
        cents: f32,
        /// Glide to it (a live change) rather than start there.
        glide: bool,
    },
    /// [`EngineSink::submit_song`]: the input the snapshot was compiled from.
    Song(SongInput),
    /// [`EngineSink::transport`].
    Transport(TransportCommand),
    /// [`EngineSink::live_note`].
    LiveNote {
        /// Target device and socket.
        target: Target,
        /// The event.
        kind: NoteKind,
    },
    /// [`EngineSink::play_note`].
    PlayNote {
        /// Target device and socket.
        target: Target,
        /// The event.
        kind: NoteKind,
    },
    /// [`EngineSink::set_recording`].
    Recording(Vec<DeviceInstanceId>),
    /// [`EngineSink::set_previews`]: the players that preview afterwards.
    PlayerPreviews(Vec<DeviceInstanceId>),
    /// [`EngineSink::preview_start`] (the stream itself is held in
    /// [`RecordingSink::previews`]).
    PreviewStart {
        /// Linear gain.
        gain: f32,
    },
    /// [`EngineSink::preview_stop`].
    PreviewStop,
    /// [`EngineSink::reference_start`] (the stream is held in
    /// [`RecordingSink::reference_streams`]).
    ReferenceStart(ReferenceSettings),
    /// [`EngineSink::reference_set`].
    ReferenceSet(ReferenceSettings),
    /// [`EngineSink::lens_set`].
    LensSet(atomik_engine::LensSettings),
}

/// A preview stream held by [`RecordingSink`] so its feed is not abandoned while a test runs.
pub struct HeldStream(pub PreviewStream);

impl std::fmt::Debug for HeldStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HeldStream")
    }
}

/// A fake engine that records every call (garbage collection is counted, not recorded). It can
/// be told to fail the next call.
#[derive(Debug, Default)]
pub struct RecordingSink {
    /// Calls in order.
    pub calls: Vec<SinkCall>,
    /// `collect_garbage` calls.
    pub garbage_collections: usize,
    /// When set, the next fallible call returns this error (and records nothing).
    pub fail_next: Option<EngineError>,
    /// What [`EngineSink::transport_state`] returns (tests script the engine timeline).
    pub state: TransportState,
    /// What [`EngineSink::drain_recorded`] hands out next (tests script live input).
    pub recorded: Vec<RecordedNote>,
    /// What [`EngineSink::launch_states`] returns (tests script the launcher).
    pub launch_state: Vec<atomik_engine::LaunchState>,
    /// What [`EngineSink::next_launch_event`] hands out next, oldest first.
    pub launch_events: std::collections::VecDeque<atomik_engine::LaunchEvent>,
    /// The devices armed for recording ([`EngineSink::set_recording`]).
    pub armed: Vec<DeviceInstanceId>,
    /// The devices whose received notes are tapped ([`EngineSink::set_note_taps`]).
    pub note_taps: Vec<DeviceInstanceId>,
    /// The note players that preview ([`EngineSink::set_previews`]).
    pub player_previews: Vec<DeviceInstanceId>,
    /// The engine frame [`EngineSink::play_note`] stamps on a note it captures (tests move it).
    pub live_frame: u64,
    /// What [`EngineSink::fill_latencies`] reports per device (tests script latencies).
    pub latencies: BTreeMap<DeviceInstanceId, u32>,
    /// What [`EngineSink::latency_epoch`] returns.
    pub epoch: u64,
    /// What [`EngineSink::read_meter`] returns per endpoint (not reset on read).
    pub meters: BTreeMap<Endpoint, MeterReading>,
    /// When set, a read spends the endpoint's reading (a second read of it finds nothing until
    /// the test inserts one again), like the real meter bank, whose reads reset the peak.
    pub spend_meters_on_read: bool,
    /// The endpoints already spent by [`Self::spend_meters_on_read`].
    pub spent_meters: std::sync::Mutex<std::collections::BTreeSet<Endpoint>>,
    /// What [`EngineSink::read_device_meter_values`] returns per device: the values and the
    /// publish sequence.
    pub device_values: BTreeMap<DeviceInstanceId, (Vec<f32>, u64)>,
    /// What [`EngineSink::read_device_cpu`] returns per device while `cpu_timing` is on.
    pub cpu: BTreeMap<DeviceInstanceId, atomik_engine::timing::CpuSample>,
    /// What the last [`EngineSink::set_cpu_timing`] set.
    pub cpu_timing: bool,
    /// What [`EngineSink::read_device_scope`] returns per device: the frames (left, right) and
    /// the tap's write position.
    pub device_scopes: BTreeMap<DeviceInstanceId, (Vec<f32>, Vec<f32>, u64)>,
    /// The devices [`EngineSink::set_device_scope_live`] switched on and not off again.
    pub scopes_live: std::collections::BTreeSet<DeviceInstanceId>,
    /// The devices [`EngineSink::set_device_observed`] told that nothing looks (not told again).
    pub unobserved: std::collections::BTreeSet<DeviceInstanceId>,
    /// How often [`EngineSink::set_device_observed`] was called.
    pub observed_calls: usize,
    /// The devices [`EngineSink::set_device_scope_point`] last asked for the pre-fader point.
    pub scopes_pre: std::collections::BTreeSet<DeviceInstanceId>,
    /// The devices [`EngineSink::reserve_device_scope`] was called for, with the number of calls.
    pub scopes_reserved: BTreeMap<DeviceInstanceId, u32>,
    /// The devices [`EngineSink::reserve_device_scope_large`] was called for, with the number of
    /// calls.
    pub scopes_large: BTreeMap<DeviceInstanceId, u32>,
    /// The PDC report of the last submitted routing.
    pub pdc: Option<atomik_engine::PdcReport>,
    /// What [`EngineSink::stream_budget_bytes`] returns.
    pub stream_budget: Option<u64>,
    /// What [`EngineSink::stream_threshold_bytes`] returns.
    pub stream_threshold: Option<u64>,
    /// When set, [`EngineSink::stream_primed`] reports false (the streamer has no read-ahead).
    pub unprimed: bool,
    /// When set, [`EngineSink::has_engine`] reports false (audio off).
    pub no_engine: bool,
    /// The ports last given to [`EngineSink::set_midi_out_ports`], and how many times it was called.
    pub midi_out_ports: Vec<(DeviceInstanceId, Option<String>)>,
    /// Calls of [`EngineSink::set_midi_out_ports`].
    pub midi_out_pushes: usize,
    /// What [`EngineSink::sync_status`] returns (tests script a followed clock).
    pub sync: crate::status::SyncStatus,
    /// What [`EngineSink::host_channels`] returns.
    pub host_channels: Option<(u16, u16)>,
    /// The preview stream the fake keeps alive (at most one: a new start replaces it, a stop
    /// drops it, as the engine retires streams). Nothing reads it; its feed sees it as playing.
    pub previews: Vec<HeldStream>,
    /// The reference stream the fake keeps alive (a new start replaces it).
    pub reference_streams: Vec<HeldStream>,
    /// What [`EngineSink::reference_level`] returns (tests script the mix loudness).
    pub mix_lufs: Option<f32>,
}

impl RecordingSink {
    /// An empty recorder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the recorded calls, leaving the list empty.
    pub fn take(&mut self) -> Vec<SinkCall> {
        std::mem::take(&mut self.calls)
    }

    fn record(&mut self, call: SinkCall) -> Result<(), EngineError> {
        if let Some(e) = self.fail_next.take() {
            return Err(e);
        }
        self.calls.push(call);
        Ok(())
    }
}

impl EngineSink for RecordingSink {
    fn sync_status(&self) -> crate::status::SyncStatus {
        self.sync.clone()
    }

    fn set_midi_out_ports(&mut self, ports: &[(DeviceInstanceId, Option<String>)]) {
        self.midi_out_ports = ports.to_vec();
        self.midi_out_pushes += 1;
    }

    fn reset(&mut self, config: &EngineConfig) {
        self.calls.push(SinkCall::Reset {
            sample_rate: config.sample_rate.hz(),
            tempo_bpm: config.tempo.bpm(),
            output_channels: config.output_channels,
            seed: config.seed,
            channels_off: config.channels_off,
        });
    }

    fn insert_device(
        &mut self,
        id: DeviceInstanceId,
        device: Box<dyn Device>,
        params: &[(ParamId, f32)],
    ) -> Result<(), EngineError> {
        self.record(SinkCall::Insert {
            id,
            type_id: device.descriptor().type_id,
            params: params.to_vec(),
        })
    }

    fn remove_device(&mut self, id: DeviceInstanceId) -> Result<(), EngineError> {
        self.record(SinkCall::Remove(id))
    }

    fn submit_routing(&mut self, plan: RoutingPlan) -> Result<(), EngineError> {
        let pdc = plan.pdc_report().clone();
        self.record(SinkCall::Routing(plan.order().to_vec()))?;
        self.pdc = Some(pdc);
        Ok(())
    }

    fn set_device_samples(
        &mut self,
        id: DeviceInstanceId,
        map: Option<SampleMapRef>,
    ) -> Result<(), EngineError> {
        self.record(SinkCall::Samples { id, map })
    }

    fn set_device_player_data(
        &mut self,
        id: DeviceInstanceId,
        data: Option<PlayerDataRef>,
    ) -> Result<(), EngineError> {
        self.record(SinkCall::PlayerData { id, data })
    }

    fn set_param(
        &mut self,
        id: DeviceInstanceId,
        param: ParamId,
        plain: f32,
    ) -> Result<(), EngineError> {
        self.record(SinkCall::Param { id, param, plain })
    }

    fn set_tempo(&mut self, tempo: Tempo) -> Result<(), EngineError> {
        self.record(SinkCall::Tempo(tempo.bpm()))
    }

    fn set_master_tune(&mut self, cents: f32, glide: bool) -> Result<(), EngineError> {
        self.record(SinkCall::Tune { cents, glide })
    }

    fn collect_garbage(&mut self) -> usize {
        self.garbage_collections += 1;
        0
    }

    fn submit_song(&mut self, input: &SongInput, _song: SongSnapshot) -> Result<(), EngineError> {
        self.record(SinkCall::Song(input.clone()))
    }

    fn transport(&mut self, command: TransportCommand) -> Result<(), EngineError> {
        self.record(SinkCall::Transport(command))
    }

    fn transport_state(&self) -> TransportState {
        self.state
    }

    fn live_note(&mut self, target: Target, kind: NoteKind) -> Result<(), EngineError> {
        self.record(SinkCall::LiveNote { target, kind })
    }

    fn play_note(&mut self, target: Target, kind: NoteKind) -> Result<(), EngineError> {
        self.record(SinkCall::PlayNote { target, kind })?;
        // Like the live session: a note to an armed device is captured with its frame.
        if self.armed.contains(&target.0) && !matches!(kind, NoteKind::AllOff) {
            self.recorded.push(RecordedNote {
                device: target.0,
                kind,
                frame: self.live_frame,
            });
        }
        Ok(())
    }

    fn set_recording(&mut self, devices: &[DeviceInstanceId]) {
        self.armed = devices.to_vec();
        self.calls.push(SinkCall::Recording(devices.to_vec()));
    }

    fn launch_states(&self, out: &mut Vec<atomik_engine::LaunchState>) {
        out.clone_from(&self.launch_state);
    }

    fn next_launch_event(&mut self) -> Option<atomik_engine::LaunchEvent> {
        self.launch_events.pop_front()
    }

    fn drain_recorded(&mut self, out: &mut Vec<RecordedNote>) {
        out.append(&mut self.recorded);
    }

    fn set_note_taps(&mut self, devices: &[DeviceInstanceId]) {
        self.note_taps = devices.to_vec();
    }

    fn set_previews(&mut self, devices: &[DeviceInstanceId]) {
        self.player_previews = devices.to_vec();
        self.calls.push(SinkCall::PlayerPreviews(devices.to_vec()));
    }

    fn hold_automation(&mut self, lanes: &[(DeviceInstanceId, ParamId)]) {
        self.calls.push(SinkCall::Hold(lanes.to_vec()));
    }

    fn latency_epoch(&self) -> u64 {
        self.epoch
    }

    fn fill_latencies(&self, topology: &mut Topology) {
        for (id, frames) in &self.latencies {
            let _ = topology.set_latency(*id, *frames);
        }
    }

    fn read_meter(&self, endpoint: Endpoint) -> Option<MeterReading> {
        let reading = self.meters.get(&endpoint).copied()?;
        if self.spend_meters_on_read
            && let Ok(mut spent) = self.spent_meters.lock()
            && !spent.insert(endpoint)
        {
            return None;
        }
        Some(reading)
    }

    fn read_device_meter_values(
        &self,
        id: DeviceInstanceId,
        out: &mut [f32],
    ) -> Option<(usize, u64)> {
        let (values, seq) = self.device_values.get(&id)?;
        let n = values.len().min(out.len());
        out[..n].copy_from_slice(&values[..n]);
        Some((n, *seq))
    }

    fn set_cpu_timing(&mut self, on: bool) {
        self.cpu_timing = on;
    }

    fn read_device_cpu(&self, id: DeviceInstanceId) -> Option<atomik_engine::timing::CpuSample> {
        self.cpu_timing
            .then(|| self.cpu.get(&id).copied())
            .flatten()
    }

    fn read_device_scope(
        &self,
        id: DeviceInstanceId,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Option<(usize, u64)> {
        let (l, r, head) = self.device_scopes.get(&id)?;
        let n = l.len().min(r.len()).min(left.len()).min(right.len());
        left[..n].copy_from_slice(&l[l.len() - n..]);
        right[..n].copy_from_slice(&r[r.len() - n..]);
        Some((n, *head))
    }

    fn set_device_observed(&mut self, id: DeviceInstanceId, observed: bool) -> bool {
        self.observed_calls += 1;
        if observed {
            self.unobserved.remove(&id);
        } else {
            self.unobserved.insert(id);
        }
        true
    }

    fn set_device_scope_live(&mut self, id: DeviceInstanceId, live: bool) -> bool {
        if live {
            self.scopes_live.insert(id);
        } else {
            self.scopes_live.remove(&id);
        }
        true
    }

    fn set_device_scope_point(&mut self, id: DeviceInstanceId, pre: bool) -> bool {
        if pre {
            self.scopes_pre.insert(id);
        } else {
            self.scopes_pre.remove(&id);
        }
        true
    }

    fn reserve_device_scope(&mut self, id: DeviceInstanceId) -> bool {
        *self.scopes_reserved.entry(id).or_default() += 1;
        true
    }

    fn reserve_device_scope_large(&mut self, id: DeviceInstanceId) -> bool {
        *self.scopes_large.entry(id).or_default() += 1;
        true
    }

    fn stream_primed(&self) -> bool {
        !self.unprimed
    }

    fn stream_budget_bytes(&self) -> Option<u64> {
        self.stream_budget
    }

    fn stream_threshold_bytes(&self) -> Option<u64> {
        self.stream_threshold
    }

    fn host_channels(&self) -> Option<(u16, u16)> {
        self.host_channels
    }

    fn has_engine(&self) -> bool {
        !self.no_engine
    }

    fn preview_start(&mut self, stream: PreviewStream, gain: f32) -> Result<(), EngineError> {
        self.record(SinkCall::PreviewStart { gain })?;
        self.previews.clear();
        self.previews.push(HeldStream(stream));
        Ok(())
    }

    fn preview_stop(&mut self) -> Result<(), EngineError> {
        self.record(SinkCall::PreviewStop)?;
        self.previews.clear();
        Ok(())
    }

    fn preview_active(&self) -> bool {
        !self.previews.is_empty()
    }

    fn reference_start(
        &mut self,
        stream: PreviewStream,
        settings: ReferenceSettings,
    ) -> Result<(), EngineError> {
        self.record(SinkCall::ReferenceStart(settings))?;
        self.reference_streams.clear();
        self.reference_streams.push(HeldStream(stream));
        Ok(())
    }

    fn reference_set(&mut self, settings: ReferenceSettings) -> Result<(), EngineError> {
        self.record(SinkCall::ReferenceSet(settings))
    }

    fn reference_level(&self) -> Option<f32> {
        self.mix_lufs
    }

    fn lens_set(&mut self, settings: atomik_engine::LensSettings) -> Result<(), EngineError> {
        self.record(SinkCall::LensSet(settings))
    }
}

/// Test support: after the last engine reset the engine got the new devices first and then a
/// routing that names every one of them. A routing sent before the devices leaves a new track
/// unconnected, so it makes no sound.
#[cfg(test)]
pub(crate) fn assert_new_devices_routed(calls: &[SinkCall]) {
    let last_reset = calls
        .iter()
        .rposition(|c| matches!(c, SinkCall::Reset { .. }))
        .map_or(0, |i| i + 1);
    let calls = &calls[last_reset..];
    let new: Vec<_> = calls
        .iter()
        .filter_map(|c| match c {
            SinkCall::Insert { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    assert!(
        !new.is_empty(),
        "the track and its channel are inserted: {calls:?}"
    );
    let routing = calls
        .iter()
        .rposition(|c| matches!(c, SinkCall::Routing(_)))
        .expect("a routing is sent");
    let last_insert = calls
        .iter()
        .rposition(|c| matches!(c, SinkCall::Insert { .. }))
        .unwrap();
    assert!(
        last_insert < routing,
        "routing before the devices: {calls:?}"
    );
    let SinkCall::Routing(ids) = &calls[routing] else {
        unreachable!()
    };
    for id in new {
        assert!(ids.contains(&id), "{id:?} is not routed: {ids:?}");
    }
}
