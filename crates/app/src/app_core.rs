//! [`AppCore`]: the window-free heart of the app (no winit, no GPU).

use crate::clipboard::Clipboard;
use crate::record::{ControllerPass, InputQuantize, RecordedNote, Take};
use crate::record_over::{KeepEvents, RecordMode, keep_events_follow_up, note_take_command};
use crate::sink::EngineSink;
use crate::stage_timer::{StageClock, Stages};
use crate::target::{NoteTarget, Target};
use atomik_core::{NoteKind, ParamId, SampleRate, Tempo, Ticks};
use atomik_device_sdk::{DeviceDescriptor, Registry, SocketId};
use atomik_engine::{
    DeviceInstanceId, Endpoint, EngineConfig, EngineError, Graph, GraphError,
    MAX_COMPENSATION_SECONDS, PdcReport, PreRoll, SongCompiler, SongPosition, SongTiming, Topology,
    TransportCommand, TransportState, compile_song,
};
use atomik_model::console::{
    BUS_TYPE, CHANNEL_TYPE, MASTER_TYPE, SOLO_SILENCE_PARAM, VCA_DB_PARAM, VCA_MUTE_PARAM,
    VCA_SOLO_PARAM, VcaFeed,
};
use atomik_model::{
    ClipContent, ClipId, Command, DeviceKey, Document, ExpandedDevice, ExpandedRack, INTERFACE_KEY,
    ModelError, RackDevice, RackDoc, SocketRef, SongCommand, SyncOp, WorkflowCommand, empty_doc,
    new_project_doc, register_stand_ins, save_patch,
};
use atomik_render::project::song_input_live_ara;
use atomik_ui::kurbo::Point;
use atomik_ui::{
    ArrangementView, AudioEditorView, Canvas, ChannelMeters, ChordSheetView, ChordTrainerView,
    ConsoleView, ContainerEditorView, Help, PianoRollView, PluginParamsView, RackView,
    SampleEditorView, SeqEditorView, SliceEditorView, StepEditorView, TabEditorView, Theme,
    TransportAction, TransportBar, UiAction, UiEvent,
};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// File errors.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Reading or writing a file failed.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// The file is not a valid project or patch.
    #[error(transparent)]
    Model(#[from] ModelError),
    /// `save` without a project file name (new, or opened from a patch): use save-as.
    #[error("the project has no file name yet; use Save As")]
    NoPath,
    /// The project bundle (audio files) could not be written.
    #[error("project audio: {0}")]
    Audio(#[from] atomik_audio_file::AudioFileError),
}

/// Velocity of auditioned notes (piano-roll keyboard and note edits).
pub const AUDITION_VELOCITY: f32 = 0.8;

pub use crate::settings::DEFAULT_METRONOME_GAIN;

/// The extension of project files.
pub const PROJECT_EXTENSION: &str = "atomik";

/// A part of the window that receives events (layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pane {
    /// The rack view (top).
    Rack,
    /// The transport bar.
    Transport,
    /// The arrangement (below the transport bar).
    Arrangement,
    /// The piano roll (in place of the arrangement).
    PianoRoll,
    /// The tab editor (in place of the arrangement, like the piano roll).
    TabEditor,
    /// The chord sheet pane: the song's chords-over-lyrics sheets (in place of the arrangement).
    ChordSheet,
    /// The chord trainer pane: drills for changing between chords (in place of the arrangement).
    ChordTrainer,
    /// The console (in place of the arrangement, or maximised).
    Console,
    /// The sample editor (in place of the arrangement).
    SampleEditor,
    /// The step editor (in place of the arrangement).
    StepEditor,
    /// The slice editor (in place of the arrangement).
    SliceEditor,
    /// The audio clip editor (in place of the arrangement).
    AudioEditor,
    /// The sequencer grid editor (in place of the arrangement).
    SeqEditor,
    /// The container editor, splits and macros (in place of the arrangement).
    ContainerEditor,
    /// The plugin parameter pane (in place of the arrangement).
    PluginParams,
    /// The file browser, docked on the left of the window.
    FileBrowser,
    /// The Piano Keys strip, docked above the status bar.
    PianoKeys,
    /// The Track Panel, docked on the right of the window.
    TrackPanel,
    /// The Undo History panel, docked on the right of the window (left of the Track Panel).
    History,
    /// The Assistant pane, docked on the right of the window (left of the Undo History panel),
    /// or filling a window of its own.
    Assistant,
    /// The clip launcher (in place of the arrangement).
    Launcher,
    /// The Spectrum EQ window: it fills a window of its own.
    SpectrumEq,
    /// The Video window: it fills a window of its own.
    Video,
    /// The Recording Meter window: it fills a window of its own.
    RecordingMeter,
    /// The Fretboard window: it fills a window of its own.
    Fretboard,
    /// The Big Meter window: the rack view's meter, drawn in a window of its own.
    BigMeter,
}

/// Space around the Big Meter in its window, logical pixels.
pub const BIG_METER_MARGIN: f64 = 8.0;

/// The size of the Big Meter window: the meter and its margin. The window is never smaller.
pub fn big_meter_window_size() -> atomik_ui::kurbo::Size {
    let meter = atomik_ui::RackView::big_meter_size();
    atomik_ui::kurbo::Size::new(
        meter.width + 2.0 * BIG_METER_MARGIN,
        meter.height + 2.0 * BIG_METER_MARGIN,
    )
}
/// The values an effect can publish at most (the EQ's 18 is the largest) with headroom.
pub const FX_METER_CAPACITY: usize = 64;

/// Metered outputs of a console channel or bus: main out left/right, then the gain-reduction CV.
pub const CHANNEL_METER_SOCKETS: [&str; 3] = ["out_l", "out_r", "gr_cv_out"];
/// Metered outputs of the master: main out left/right, then the bus compressor's GR CV.
pub const MASTER_METER_SOCKETS: [&str; 3] = ["main_l", "main_r", "gr_cv_out"];

/// One frame of a strip's meters from its three metered outputs.
///
/// - Output peak/RMS: the `out_l`/`out_r` (master: `main_l`/`main_r`) readings as they are
///   (linear amplitude; the peak is the largest sample since the previous read, the RMS is over
///   the last engine batch).
/// - Gain reduction: `gr_cv_out` carries `1 - g` (g = the dynamics' linear gain), so the view's
///   gain factor is `1 - peak(gr_cv_out)`, clamped to 0..=1. The CV's *peak* is used, so the
///   deepest reduction since the previous frame is shown even when it lasted less than a frame.
/// - A missing reading (not metered yet, or the routing is being swapped) reads as silence
///   (and no reduction).
pub fn channel_meters(
    out_l: Option<atomik_engine::MeterReading>,
    out_r: Option<atomik_engine::MeterReading>,
    gr_cv: Option<atomik_engine::MeterReading>,
) -> ChannelMeters {
    let l = out_l.unwrap_or_default();
    let r = out_r.unwrap_or_default();
    let reduction = gr_cv.map_or(0.0, |g| g.peak);
    let gr = if reduction.is_finite() {
        (1.0 - reduction).clamp(0.0, 1.0)
    } else {
        1.0
    };
    ChannelMeters {
        out_peak_l: l.peak,
        out_peak_r: r.peak,
        out_rms_l: l.rms,
        out_rms_r: r.rms,
        gr,
    }
}

/// What [`AppCore::feed_device_meters`] remembers of a device: the publish sequence and the
/// values it last fed the view, and whether the view settled on them (a feed of the same values
/// again would change nothing, see `RackView::set_device_meter_values`).
#[derive(Debug, Default)]
struct MeterFeed {
    seq: u64,
    raw: Vec<f32>,
    settled: bool,
}

impl MeterFeed {
    /// Whether `values` are bit for bit the ones fed last and the view had settled on them.
    fn unchanged(&self, values: &[f32]) -> bool {
        self.settled
            && self.raw.len() == values.len()
            && self
                .raw
                .iter()
                .zip(values)
                .all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

/// How one edit sits in the undo history and whether it is a step of an assistant proposal. It
/// is an argument of [`AppCore::apply_command_as`], so a caller cannot forget to set it or leave
/// it set for the next edit. Only the combinations the app uses are named constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EditMode {
    /// The edit folds into the undo step before it (a follow-up of that step).
    join: bool,
    /// The edit is a step of the open patch or stretch trial: no undo entry (see
    /// `Document::apply_trial`).
    trial: bool,
    /// The edit is a command of an assistant proposal: the creation chain's app-side extras
    /// (arming bookkeeping, selecting what was made) stay out of it.
    assist: bool,
    /// The edit follows the view (the record arm that follows the selection): no undo entry,
    /// and the saved baseline follows it, so it never marks the song unsaved.
    silent: bool,
}

impl EditMode {
    /// An ordinary edit: its own undo step.
    pub(crate) const NORMAL: Self = Self {
        join: false,
        trial: false,
        assist: false,
        silent: false,
    };
    /// A follow-up folded into the undo step before it.
    pub(crate) const JOIN: Self = Self {
        join: true,
        ..Self::NORMAL
    };
    /// A change that follows the view: no undo entry, never unsaved.
    pub(crate) const SILENT: Self = Self {
        silent: true,
        ..Self::NORMAL
    };
    /// A step of the open trial: no undo entry.
    pub(crate) const TRIAL: Self = Self {
        trial: true,
        ..Self::NORMAL
    };
    /// A command of a proposal being previewed: a trial step that keeps the app-side extras out.
    pub(crate) const PROPOSAL_STEP: Self = Self {
        trial: true,
        assist: true,
        ..Self::NORMAL
    };

    /// The mode of a follow-up of an edit made under this one: it joins that edit's undo step,
    /// or stays a step of the same trial (a trial has no undo entry to join).
    pub(crate) const fn following(self) -> Self {
        Self {
            join: !self.trial,
            ..self
        }
    }

    /// [`Self::JOIN`] when `join`, else [`Self::NORMAL`].
    pub(crate) const fn joined(join: bool) -> Self {
        Self {
            join,
            ..Self::NORMAL
        }
    }

    /// [`Self::TRIAL`] when `trial`, else [`Self::NORMAL`].
    pub(crate) const fn trial(trial: bool) -> Self {
        Self {
            trial,
            ..Self::NORMAL
        }
    }
}

/// The app state without a window: document, registry, rack view, the device key ↔ engine id
/// map, the engine topology and the engine sink.
///
/// # Engine sync rules
///
/// - Engine ids are allocated monotonically from 1 and never reused while an engine lives.
///   [`Self::rebuild_engine`] (open, new, audio restart) starts a fresh engine and
///   assigns 1, 2, 3… in rack order, exactly like `atomik-render` builds a patch, so devices are
///   prepared with the same seeds as the offline render of the saved file.
/// - The [`SyncOp`]s of one edit are processed in order: `DeviceAdded` inserts the device with
///   its stored params (a container: its whole inside) (the `ParamChanged`s that follow for it are folded into the insert),
///   `RoutingChanged` rebuilds the [`Topology`] from the document and submits its routing,
///   `DeviceRemoved` removes the instance (always after the routing that dropped it),
///   `ParamChanged`, `TempoChanged` and `TuneChanged` go to the sink, `ViewChanged` needs no engine work.
/// - **Song.** `SongChanged` and `TempoChanged` mark the song stale; it is
///   rebuilt ([`atomik_render::project::song_input`]: effective tracks, flattened notes and automation, the tempo
///   map), compiled ([`compile_song`]) and submitted before the next device or routing op of
///   the same edit, else after the last op. So an added device is inserted and routed before
///   a song that uses it, and a removed device's track leaves the song before the routing
///   without it and before `remove_device`. A clone of the submitted snapshot is kept for
///   recording and position maths. The engine loop follows the song loop (`SetLoop` is sent
///   when the loop changes, and after every tempo change).
/// - **Samplers.** A sampler gets its sample map right after its insert (so after
///   every restart too, in the restart order) and on every `ZonesChanged`, one
///   [`EngineSink::set_device_samples`] call each; see `app_core_samples.rs` for how the map
///   is built (always RAM) and when assets arriving later resend it.
/// - **Containers.** The engine never sees a container: it gets [`RackDoc::expand`] (ids
///   1, 2, 3... in the expansion order on a restart, devices keyed by path key, a container
///   standing for its `~split` device and its inside). See `app_core_containers.rs` for the
///   container ops, macro values, split params and notes through the split.
/// - Engine errors never undo an edit; they are shown like a rejected command.
///
/// # Transport
///
/// [`TransportAction`]s map to [`TransportCommand`]s: Play, Stop, TogglePlay (by the app's
/// play state), ReturnToZero = `Locate(0)`, `Locate(t)`. ToggleLoop is the undoable song
/// edit `SetLoop` with the flag inverted (the engine follows through the song sync).
/// ToggleMetronome flips the click (`Metronome { enabled, gain }`). ToggleRecord starts a
/// [`Take`] on the armed tracks (and plays) or ends it; Stop and Locate end it too.
/// [`Self::frame`] reads the engine's transport state and shows it in the views.
pub struct AppCore<S: EngineSink> {
    registry: Registry,
    /// The in-process clipboard; New and Open keep it.
    clipboard: Clipboard,
    /// The system clipboard Copy writes to and Paste reads from, so another instance can paste
    /// what this one copied (see `clipboard_os`).
    os_clipboard: std::cell::RefCell<Box<dyn crate::clipboard_os::OsClipboard>>,
    /// The last look at the system clipboard for the Paste menu: when, and the kind of the other
    /// instance's copy found there.
    os_peek: std::cell::Cell<Option<(std::time::Instant, Option<crate::clipboard::ClipboardKind>)>>,
    /// Where the clips on the clipboard were copied and where they were last pasted (see
    /// `app_core_clipboard.rs`).
    clip_paste: clipboard_ops::ClipPasteMemo,
    /// The channel settings the last Copy Channel Settings took.
    settings_clip: Option<atomik_model::ChannelSettingsClip>,
    /// The transitions made in this session: the boundary, the kind and the undo depth after the
    /// step (an undo takes the ones it undid off), for the warning about a kind on most
    /// boundaries.
    transitions: Vec<(i64, atomik_model::transition::TransitionKind, usize)>,
    /// The strips a Delete Channel asked to confirm (their tracks hold clips): the same call
    /// again on the same strips deletes them.
    strip_delete_ask: Option<Vec<DeviceKey>>,
    /// Tracks the creation chain armed: the next auto-route disarms them
    /// (and only them). Session state, forgotten when a document is replaced.
    auto_armed: Vec<DeviceKey>,
    /// Manual Rec: selecting a track no longer arms it (session state).
    manual_rec: bool,
    /// The skin a device the user creates gets (see `app_core_skin`).
    default_skin: Option<atomik_ui::skin::SkinId>,
    /// The skin last chosen on a device of each type, which goes before `default_skin` (see
    /// `app_core_skin`).
    type_skins: std::collections::BTreeMap<String, String>,
    /// The track the master keyboard plays in Separated mode (session state, forgotten when a
    /// document is replaced).
    mki: Option<DeviceKey>,
    /// How the master keyboard picks its track (the Workflow preference).
    master_keyboard: crate::master_keyboard::MasterKeyboard,
    /// The arrangement's selected track the last arming followed (see `follow_arrangement_track`).
    arranged_track: Option<DeviceKey>,
    /// A new arrangement track selection awaits its pointer release to hand the keys to the rack.
    arrangement_track_changed: bool,
    /// The console selection the last arming followed (see `follow_console_selection`).
    console_selection: Vec<DeviceKey>,
    /// The device selected in the rack that the last arming followed (see
    /// `follow_rack_selection`).
    rack_selection: Option<DeviceKey>,
    /// The snapshot the mix was last stored, updated, recalled or compared with (see
    /// `app_core_snapshots.rs`); view state, forgotten when a document is replaced.
    snapshot_hint: Option<u32>,
    /// The morph between two snapshots that is playing, and how long a morph takes (see
    /// `app_core_snapshots.rs`).
    snapshot_morph: Option<snapshots::SnapshotMorph>,
    morph_seconds: f32,
    /// The song position of the last frame that played, for the markers that recall snapshots.
    marker_seen: Option<i64>,
    /// The loop wraps the engine had counted at the last frame, for the reference that follows
    /// the loop (see `app_core_reference.rs`).
    reference_loops_seen: Option<u64>,
    /// MIDI learn, the mapping runtime and the held mapped moves (see `app_core_midimap.rs`).
    midi: midimap::MidiControl,
    /// The current macro bank, the last touched params, the search index (see `app_core_macros.rs`).
    macros: macro_ops::MacroState,
    /// The webcam controller: the camera target, the pinch, the camera and the model download
    /// (see `app_core_vision.rs`).
    vision: vision::VisionCore,
    /// The Separate Stems dialog, its worker and the backend (see `app_core_stems.rs`).
    stems: stems::StemsState,
    /// The song file read for the import dialog, while the dialog shows (see
    /// `app_core_project.rs`).
    project_plan: Option<crate::project_import::ProjectPlan>,
    /// The control surfaces that are set up, each with its own driver and ports (see
    /// `app_core_surface.rs`).
    surfaces: Vec<crate::surface::SurfaceHost>,
    /// The commands the function keys of the surfaces asked for, until the shell runs them.
    surface_commands: Vec<String>,
    /// A plain click selected exactly one strip: the shell moves the focus to the rack.
    rack_focus_request: bool,
    /// `follow_console_selection` saw a new console selection (cleared by the pane event).
    selection_changed: bool,
    document: Document,
    /// The machine's memory as the limits see it: `None` reads the system on every use, a test
    /// injects a figure ([`AppCore::set_memory_info`]).
    memory: Option<crate::platform::memory::MemoryInfo>,
    /// A render that may not fit was asked about, and this is its key: asking again for the
    /// same one goes on.
    memory_ack: Option<String>,
    /// The note that older undo steps were dropped was shown (once per session).
    undo_trim_noted: bool,
    view: RackView,
    ids: BTreeMap<DeviceKey, DeviceInstanceId>,
    /// The MIDI Out ports last handed to the sink (see `app_core_midi_out.rs`).
    midi_out_sent: Vec<(DeviceInstanceId, Option<String>)>,
    next_id: u32,
    topology: Topology,
    sink: S,
    file: Option<PathBuf>,
    /// The songs opened or saved lately (see `recent`).
    recent: crate::recent::RecentFiles,
    /// Where `recent` is kept (`None`: in memory only).
    recent_path: Option<PathBuf>,
    saved: RackDoc,
    /// Counts the baselines `saved` has had (see `set_saved`).
    saved_gen: u64,
    /// `is_dirty` for the (document revision, saved generation) it was last computed at.
    dirty_memo: std::cell::Cell<Option<(u64, u64, bool)>>,
    /// What `combine_menu` last asked the model: the document revision and the selection it asked
    /// about, and the answer (the plan is made on a copy of the document, so it is made once).
    combine_memo: std::cell::RefCell<Option<(u64, Vec<DeviceKey>, bool)>>,
    /// The document revision every view was last synced at by `after_view_change`.
    views_synced_at: Option<u64>,
    /// The edit being synced moved or rewrote a clip and nothing else (the devices, the cables and
    /// the console are what they were): `after_view_change` leaves the rack and the console as
    /// they are. Set by `apply_command` right before `sync_ops`, taken by it.
    clip_only_edit: bool,
    /// How many times a sync of the views read the rack and the console (a diagnostic for tests).
    device_view_syncs: u64,
    /// Time spent in the stages of the latest [`AppCore::rebuild_engine`].
    rebuild_stages: Stages,
    /// Time spent in the stages of the latest [`AppCore::open_str`].
    open_stages: Stages,
    target: Arc<NoteTarget>,
    rejection: Option<String>,
    /// The last message was news ([`AppCore::inform`]), not an error.
    rejection_is_info: bool,
    /// The last "channel is locked" message shown: not shown again until a gesture ends or a command
    /// goes through, so a drag on a locked fader reports once.
    lock_notice: Option<String>,
    /// A safe-mode run (`--safe`): only the window title reads it.
    safe_mode: bool,
    arrangement: ArrangementView,
    piano_roll: PianoRollView,
    tab_editor: TabEditorView,
    /// The clock that stamps key events for the tab editor (see [`TabClock`]).
    tab_clock: TabClock,
    /// The note clip open in the tab editor.
    tab_clip: Option<ClipId>,
    chord_sheet: ChordSheetView,
    /// Whether the chord sheet pane is open.
    sheet_open: bool,
    chord_trainer: ChordTrainerView,
    /// Whether the chord trainer pane is open.
    trainer_open: bool,
    /// The click and the listener of the chord trainer.
    trainer_audio: trainer_ops::TrainerAudio,
    sample_editor: SampleEditorView,
    step_editor: StepEditorView,
    slice_editor: SliceEditorView,
    audio_editor: AudioEditorView,
    seq_editor: SeqEditorView,
    container_editor: ContainerEditorView,
    /// The container editor is shown (the view has no close of its own).
    container_open: bool,
    /// The params the engine has for each split device (only the changed ones are re-sent).
    split_sent: BTreeMap<DeviceKey, BTreeMap<String, f32>>,
    /// Every (flat device, param) a macro drives and the value the engine has for it, so that a
    /// macro change sends only what moved and a removed mapping can release its param.
    macro_sent: BTreeMap<(DeviceKey, String), f32>,
    /// The flat devices whose published meter values feed the views (metered effects, players).
    meter_devices: Vec<DeviceKey>,
    /// The flat plugin devices: their meter values carry the drop and late-batch counters.
    plugin_devices: Vec<DeviceKey>,
    /// The VCA feed last sent to each strip (a strip not listed has the default one), so only
    /// a change reaches the engine; forgotten when the engine is rebuilt.
    vca_sent: BTreeMap<DeviceKey, VcaFeed>,
    /// The groups that have a level lane with their members, as the engine song was last built
    /// from them.
    vca_lanes: Vec<(u32, Vec<DeviceKey>)>,
    /// The spectrum and phase meter devices of the flat rack and their analysis state.
    analysers: analysers::Analysers,
    observed: observed::Observed,
    /// The Graintable devices of the flat rack and their live peaks feed (`app_core_grain_view.rs`).
    grain_views: grain_view::GrainViews,
    /// The audio track tuners that show and what the engine was told about them.
    tuners: tuner::Tuners,
    /// The EQs whose analyser the engine was told to run.
    eq_live: eq_live::EqLive,
    /// The EQs whose scope tap shows their spectrum (see `app_core_eq_spectrum.rs`).
    eq_spectra: eq_spectrum::EqSpectra,
    /// The tonal balance meters, their targets and learning (see `app_core_tonal.rs`).
    tonal: tonal::Tonal,
    /// The resonance finder of the dynamic EQ (see `app_core_resonance.rs`).
    resonance: resonance_finder::Finder,
    /// Learn from kick of the Sidechain Tool (see `app_core_duck_learn.rs`).
    duck_learn: duck_learner::Learner,
    /// The blind A/B test and the loudness match readouts.
    blind: blind::Blind,
    /// The SAMPLE button's recording and input choice.
    sampling: sampling::Sampling,
    /// The note player preview that runs (see `app_core_preview.rs`).
    player_preview: Option<preview_ops::PlayerPreview>,
    /// The reference tracks session: selection, listening, level match (see
    /// `app_core_reference.rs`).
    reference: reference_ops::ReferenceState,
    /// What Find Repetition found (see [`repetition`]).
    repetition: repetition::RepetitionState,
    /// The strip the bass-read panel reads and what it found (see [`bass_read`]).
    bass_read: bass_read::BassReadState,
    /// The master measurement of the Delivery panel (see [`delivery`]).
    delivery: delivery::DeliveryState,
    /// The Peak Surgeon: the scanned clip and its peaks (see [`surgeon`]).
    surgeon: surgeon::SurgeonState,
    /// The Sound Analyst: the analysed file, its proposed patch and the patch made (see
    /// [`sound`]).
    sound: sound::SoundState,
    /// What the wavetable editor read from the device it edits (see `app_core_wavetable.rs`).
    wavetable: wavetable_edit::WavetableState,
    /// The translation lens of the live output (see [`lens`]).
    lens: lens::LensState,
    /// The decision zone: readings of the mix and the references (see `app_core_zone.rs`).
    zone: zone_ops::ZoneState,
    /// The library clip preview that plays through a track (see `app_core_clip_preview.rs`).
    clip_preview: Option<clip_preview_ops::LiveClipPreview>,
    /// The library patch preview that renders on a worker (see `app_core_patch_preview.rs`).
    patch_preview: Option<patch_preview_ops::PatchPreview>,
    /// The keyboard preview of the selected library patch (see `app_core_live_preview.rs`).
    live_follow: live_follow_ops::LiveFollowState,
    /// The kick and bass check: the picked tracks and the worker (see `app_core_kick_bass.rs`).
    kick_bass: kick_bass_ops::KickBass,
    /// The pattern clipboard both sequencer views last agreed on.
    pattern_clip_seen: (
        Option<atomik_model::PatternDoc>,
        Option<atomik_model::CurvePatternDoc>,
    ),
    /// The counter the drum generator draws its seeds and character from.
    drum_draws: u64,
    transport_bar: TransportBar,
    piano_clip: Option<ClipId>,
    /// The tempo map and meters of the song last submitted (ticks <-> frames, count-in,
    /// recording conversion): not a copy of the song.
    timing: Option<SongTiming>,
    sent_loop: Option<(i64, i64, bool)>,
    /// Compiles the song reusing the tracks an edit did not touch (equal to a full compile).
    song_compiler: SongCompiler,
    playing: bool,
    metronome: bool,
    metronome_gain: f32,
    /// The master tune new projects start with (cents, from the settings).
    default_tune: f32,
    /// Bars of click counted in before a recording starts (0 = off).
    pre_count_bars: u8,
    /// The practice session: the runtime speed, the count-in and the speed trainer.
    practice: crate::practice::Practice,
    /// Decides which passes of the loop count for the speed trainer.
    pass_judge: Box<dyn crate::practice::PassJudge>,
    /// The engine's loop count at the last frame the trainer looked.
    last_pass_loops: Option<u64>,
    /// Listen and grade: the input tap, the tracker, the results of the session.
    listen: listen_ops::Listen,
    /// The length the pre-count toggle returns to (1 to 4).
    pre_count_resume: u8,
    quantize: InputQuantize,
    /// The seconds of the latest frame (the clock of the taps).
    now_seconds: f64,
    /// The merge group of the tempo taps of the sequence in progress.
    tap_merge: u64,
    /// The rows of the MIDI routing table (see `app_core_routes.rs`).
    midi_routes: Vec<crate::settings::MidiRoute>,
    /// The taps of the tap-tempo button.
    tap: crate::tap_tempo::TapTempo,
    /// Stop returns the playhead to where playback started (the second Stop goes to the start).
    return_to_start_on_stop: bool,
    /// Where playback last started from.
    last_start: Option<i64>,
    /// What a finished MIDI take does with the clips already on its lane.
    record_mode: RecordMode,
    /// What a note edit does with notes that start past their clip's end.
    keep_events: KeepEvents,
    /// Which imported audio files are warped to the song tempo.
    warp_imports: crate::import_warp::WarpImports,
    import_placement: crate::import_warp::ImportPlacement,
    /// The stretch mode of a clip warped on import, and whether the file's tempo is detected.
    import_warp_mode: atomik_model::WarpMode,
    import_detect_tempo: bool,
    /// Where File > Import Audio puts files: the track and the start.
    import_destination: crate::import_warp::ImportDestination,
    import_position: crate::import_warp::ImportPosition,
    /// The note clip an open drag edited, to complete under `keep_events` when the drag ends.
    keep_pending: Option<ClipId>,
    /// New tracks take the next colour of the palette (Interface > Colour new tracks).
    auto_color: bool,
    /// How many automatic versions a save keeps (Settings; see [`AppCore::set_keep_versions`]).
    keep_versions: u32,
    /// The backup copies of saved projects (Settings > Backup; see `app_core_backup.rs`).
    backup: backup::BackupState,
    /// The level browser previews play at, in dB (the browser's level control; see
    /// [`AppCore::set_preview_db`]).
    preview_db: f32,
    /// The ticks per quarter note File > Export MIDI writes (File > MIDI Export Resolution).
    midi_resolution: crate::midi_file::MidiResolution,
    /// A MIDI import as a song also detects the chords of its notes for the chord lane when the
    /// file names none ([`Self::set_midi_chords_from_notes`]).
    midi_chords_from_notes: bool,
    /// The take group the file the import dialog returns becomes a take of (Import File as
    /// Take), until the dialog answers.
    take_import: Option<u32>,
    /// The assistant's proposals, drafts and aliases (see `app_core_assist`).
    assist: crate::assist::AssistState,
    /// The Assistant pane (see `app_core_assist_pane`).
    assistant_view: atomik_ui::AssistantView,
    /// What the pane asked of the shell (send, stop, clear...).
    assist_requests: Vec<atomik_ui::AssistantAction>,
    /// The items the user left checked on each proposal's card.
    assist_checked: BTreeMap<String, Vec<String>>,
    /// A clip-edge stretch drag is open as a trial (`app_core_workflow`).
    stretch_open: bool,
    take: Option<Take>,
    /// Automation recording: the armed lanes and the running take's lane recorders.
    autorec: autorec::AutoRec,
    /// What the controls show for automated params (see `app_core_autoview`).
    autoview: autoview::AutoView,
    position: i64,
    recorded: Vec<RecordedNote>,
    console: ConsoleView,
    /// Metered endpoints per console strip (channels in console order, then the master).
    meter_points: Vec<(DeviceKey, [Endpoint; 3])>,
    /// The console strips' readings of this frame, kept by [`AppCore::update_console_meters`] for
    /// the meters in the track headers: a read resets the peak, so a frame is read once.
    /// One per entry of `meter_points`, in order; a buffer kept from frame to frame.
    frame_readings: Vec<ChannelMeters>,
    /// [`Self::frame_readings`] holds a frame the headers have not used yet.
    readings_fresh: bool,
    /// The engine latency epoch the current routing was compiled with.
    latency_epoch: u64,
    /// Per-channel latency readouts of the current routing (frames).
    readouts: Vec<(DeviceKey, u32)>,
    /// Latency of the slowest signal reaching the interface outputs (the master's), in frames.
    output_latency: u32,
    /// The current routing hit the 10 s compensation limit.
    pdc_limit: bool,
    /// Audio cables of the current routing that arrive later than a sibling cable and are not
    /// delayed to match: how many, and the most frames any is early by.
    pdc_misaligned: (usize, u32),
    /// The Audio I/O panel's metered endpoints.
    io_meters: io_ops::IoMeters,
    /// The per-device CPU readout (View > Show Device CPU).
    cpu: cpu_ops::CpuMeters,
    /// The CV cables shown with an activity indicator on the back.
    cv_taps: io_ops::CvTaps,
    /// How many meters the CV indicators may fill the bank up to (the engine's
    /// [`atomik_engine::METER_CAPACITY`]; a field so a test can shrink it).
    meter_capacity: usize,
    /// Project bundle, imported assets, peaks and background workers.
    audio: AudioState,
    /// Host inputs, host outputs, sample rate and switched-off channels the running engine was
    /// built with (a change of any of them in the document restarts the engine).
    engine_shape: (u16, u16, u32, atomik_core::ChannelsOff),
    /// A Play waiting for the streamer's read-ahead: UI frames waited so far.
    pending_play: Option<u32>,
    /// The count-in the waiting Play starts with, if any.
    pending_pre_roll: Option<PreRoll>,
    /// Effect meter feed: the last publish sequence and values applied per device.
    fx_meter_seq: BTreeMap<DeviceKey, MeterFeed>,
    /// The rack view's [`RackView::rebuild_count`] when the meters were last fed: a rebuilt panel
    /// starts empty, so the values are fed again.
    fx_meter_rebuilds: u64,
    /// Effect meter feed: the reused read buffer (never reallocated after construction).
    fx_meter_buf: Vec<f32>,
    /// Momentary params (the gain tool's RESET): the device, the param and the frames left before
    /// it is sent 0 again (see [`UiAction::PulseParam`]).
    param_pulses: Vec<(DeviceKey, String, u8)>,
    /// The preset list the name on a plugin window's strip opens (the strip's own pop-up window
    /// shows it).
    plugin_preset_popup: atomik_ui::PluginPresetPopup,
    /// The plugin parameter pane and whether it is shown.
    plugin_params: PluginParamsView,
    plugin_params_open: bool,
    file_browser: atomik_ui::FileBrowserView,
    /// The Piano Keys strip and the router that keeps its note offs with their note ons.
    piano_keys: atomik_ui::PianoKeysView,
    /// The fretboard window's view (the strip under the tab staff is the tab editor's own).
    fretboard: atomik_ui::FretboardView,
    /// The fretboard window is open (it is fed only then).
    fretboard_window: bool,
    /// The Track Panel, whether it shows, and the revision and track it was built for.
    track_panel: atomik_ui::TrackPanelView,
    track_panel_on: bool,
    track_panel_stamp: Option<(u64, Option<DeviceKey>)>,
    /// The Undo History panel, whether it shows (this session only), the revision and time it
    /// was built for, and when the steps were made.
    history: atomik_ui::HistoryView,
    /// The clip launcher view and what the core keeps for it.
    launcher_view: atomik_ui::LauncherView,
    launch: launcher_core::LauncherCore,
    history_on: bool,
    history_stamp: Option<(u64, u64, bool)>,
    history_times: history_core::StepTimes,
    history_clock: history_core::HistoryClock,
    history_opened: f64,
    /// The Spectrum EQ window: its view and what the analyser feed remembers.
    spectrum_eq: atomik_ui::spectrum_eq::SpectrumEqView,
    video_win: atomik_ui::VideoView,
    /// The Recording Meter window: large input meters of the armed tracks.
    rec_meter: atomik_ui::RecordingMeterView,
    viewer: video_view::ViewerState,
    /// The video row of the arrangement: its thumbnail worker.
    thumbs: video_thumbs::ThumbState,
    speq: spectrum_eq::SpectrumEqState,
    /// The floating meter panels of strips and plugin devices (`app_core_meter_panels.rs`).
    meter_panels: meter_panels::MeterPanelsState,
    keys_router: crate::target::NoteRouter,
    browser: browser::BrowserState,
    /// The templates folder as it was last listed ([`AppCore::templates`]).
    templates: templates::TemplatesState,
    /// The archive job that runs ([`AppCore::start_archive_export`]).
    archive: archive::ArchiveState,
    /// FFmpeg and the films prepared with it ([`AppCore::check_ffmpeg`]).
    video: video::VideoState,
    /// The ARA sessions of the song (see `app_core_ara.rs`). Declared before the plugins so the
    /// plugins' documents end before the manager that loaded them.
    ara: ara_core::AraSessions,
    /// Third-party plugins: the manager, the catalog, the instances. Declared after
    /// the sink so the engine's devices drop before the manager that owns their plugins.
    plugins: plugins::PluginState,
    /// Where each device last took a patch from, the patch browsing target and the lists it
    /// steps through.
    patches: patches::PatchState,
    /// The A/B settings slots of the devices being compared (session state, never saved).
    ab: ab::AbState,
}

impl<S: EngineSink + std::fmt::Debug> std::fmt::Debug for AppCore<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppCore")
            .field("file", &self.file)
            .field("devices", &self.doc().devices.len())
            .field("ids", &self.ids)
            .field("sink", &self.sink)
            .finish_non_exhaustive()
    }
}

/// The built-in device registry (the devices of `atomik-devices`).
pub fn default_registry() -> Registry {
    let mut registry = Registry::new();
    // The built-in set is fixed; its descriptors are validated by atomik-devices' tests.
    atomik_devices::register_all(&mut registry).expect("built-in devices register cleanly");
    registry
}

pub use atomik_model::stress::without_console;

/// The engine configuration for a document (host inputs as the document's `input_channels`).
pub fn engine_config(doc: &RackDoc) -> EngineConfig {
    EngineConfig {
        // The model only accepts the standard rates and 20..=999 BPM (validated on load and
        // by `SetTempo`), so the fallbacks are unreachable for a document.
        sample_rate: SampleRate::new(f64::from(doc.sample_rate))
            .unwrap_or_else(|_| SampleRate::new(48_000.0).expect("48 kHz is valid")),
        tempo: Tempo::new(doc.tempo_bpm)
            .unwrap_or_else(|_| Tempo::new(120.0).expect("120 BPM is valid")),
        // The interface's `in_1..in_N` sockets: the rack's cables from them resolve. Until the
        // duplex input stream exists they carry silence (missing host channels read as zeros).
        input_channels: doc.input_channels,
        output_channels: doc.output_channels,
        seed: doc.seed,
        // The switched-off channels belong to the device the project plays on: an offline sink
        // keeps them, and a bounce (which is built by the render crate) ignores them.
        channels_off: doc.channels_off,
    }
}

/// The first notes input of a descriptor.
pub fn notes_input(desc: &DeviceDescriptor) -> Option<SocketId> {
    atomik_render::project::notes_input(desc)
}

impl<S: EngineSink> AppCore<S> {
    /// A core with an empty rack ([`atomik_model::empty_doc`]); the engine is reset and gets
    /// one (empty) routing.
    pub fn new(sink: S) -> Self {
        Self::with_doc(sink, empty_doc(), None)
    }

    /// A core showing `doc` (e.g. a patch given on the command line), loaded from `file`.
    pub fn with_doc(sink: S, doc: RackDoc, file: Option<PathBuf>) -> Self {
        Self::with_registry(sink, default_registry(), doc, file)
    }

    /// A core with its own device registry (e.g. [`without_console`] for rack-only tests).
    pub fn with_registry(sink: S, registry: Registry, doc: RackDoc, file: Option<PathBuf>) -> Self {
        let theme = Theme::dark();
        let mut view = RackView::new(theme.clone());
        view.set_layout_provider(atomik_devices::panel_layout);
        let config = engine_config(&doc);
        let target = sink.note_target().unwrap_or_default();
        let hub = sink.control_hub().unwrap_or_default();
        let mut core = Self {
            registry,
            clipboard: Clipboard::new(),
            os_clipboard: std::cell::RefCell::new(crate::clipboard_os::default_clipboard()),
            os_peek: std::cell::Cell::new(None),
            clip_paste: clipboard_ops::ClipPasteMemo::default(),
            settings_clip: None,
            transitions: Vec::new(),
            strip_delete_ask: None,
            auto_armed: Vec::new(),
            manual_rec: false,
            default_skin: None,
            type_skins: std::collections::BTreeMap::new(),
            mki: None,
            master_keyboard: crate::master_keyboard::MasterKeyboard::default(),
            arranged_track: None,
            arrangement_track_changed: false,
            console_selection: Vec::new(),
            rack_selection: None,
            snapshot_hint: None,
            snapshot_morph: None,
            marker_seen: None,
            reference_loops_seen: None,
            morph_seconds: snapshots::DEFAULT_MORPH_SECONDS,
            midi: midimap::MidiControl::new(hub),
            macros: macro_ops::MacroState::default(),
            vision: vision::VisionCore::default(),
            stems: stems::StemsState::default(),
            project_plan: None,
            surfaces: Vec::new(),
            surface_commands: Vec::new(),
            rack_focus_request: false,
            selection_changed: false,
            saved: doc.clone(),
            saved_gen: 0,
            dirty_memo: std::cell::Cell::new(None),
            combine_memo: std::cell::RefCell::new(None),
            views_synced_at: None,
            clip_only_edit: false,
            device_view_syncs: 0,
            rebuild_stages: Stages::new(),
            open_stages: Stages::new(),
            document: Document::new(doc),
            // The unit tests do not depend on the machine they run on.
            memory: cfg!(test).then_some(crate::platform::memory::MemoryInfo::UNKNOWN),
            memory_ack: None,
            undo_trim_noted: false,
            view,
            ids: BTreeMap::new(),
            midi_out_sent: Vec::new(),
            next_id: 1,
            topology: Topology::new(&config),
            sink,
            file,
            recent: crate::recent::RecentFiles::default(),
            recent_path: None,
            target,
            rejection: None,
            rejection_is_info: false,
            lock_notice: None,
            safe_mode: false,
            arrangement: ArrangementView::new(theme.clone()),
            piano_roll: PianoRollView::new(theme.clone()),
            tab_editor: TabEditorView::new(theme.clone()),
            tab_clock: TabClock::new(),
            tab_clip: None,
            chord_sheet: ChordSheetView::new(theme.clone()),
            sheet_open: false,
            chord_trainer: ChordTrainerView::new(theme.clone()),
            trainer_open: false,
            trainer_audio: trainer_ops::TrainerAudio::default(),
            sample_editor: SampleEditorView::new(theme.clone()),
            step_editor: StepEditorView::new(theme.clone()),
            slice_editor: SliceEditorView::new(theme.clone()),
            audio_editor: AudioEditorView::new(theme.clone()),
            seq_editor: SeqEditorView::new(theme.clone()),
            container_editor: ContainerEditorView::new(theme.clone()),
            container_open: false,
            split_sent: BTreeMap::new(),
            macro_sent: BTreeMap::new(),
            meter_devices: Vec::new(),
            plugin_devices: Vec::new(),
            vca_sent: BTreeMap::new(),
            vca_lanes: Vec::new(),
            analysers: analysers::Analysers::default(),
            observed: observed::Observed::default(),
            grain_views: grain_view::GrainViews::default(),
            tuners: tuner::Tuners::default(),
            eq_live: eq_live::EqLive::default(),
            eq_spectra: eq_spectrum::EqSpectra::default(),
            tonal: tonal::Tonal::default(),
            resonance: resonance_finder::Finder::default(),
            duck_learn: duck_learner::Learner::default(),
            blind: blind::Blind::default(),
            sampling: sampling::Sampling::default(),
            player_preview: None,
            reference: reference_ops::ReferenceState::new(),
            repetition: repetition::RepetitionState::default(),
            bass_read: bass_read::BassReadState::default(),
            delivery: delivery::DeliveryState::default(),
            surgeon: surgeon::SurgeonState::default(),
            sound: sound::SoundState::default(),
            wavetable: wavetable_edit::WavetableState::default(),
            lens: lens::LensState::default(),
            zone: zone_ops::ZoneState::new(),
            clip_preview: None,
            patch_preview: None,
            live_follow: live_follow_ops::LiveFollowState::default(),
            kick_bass: kick_bass_ops::KickBass::default(),
            pattern_clip_seen: (None, None),
            drum_draws: clock_entropy(),
            transport_bar: TransportBar::new(theme.clone()),
            console: ConsoleView::new(theme.clone()),
            meter_points: Vec::new(),
            frame_readings: Vec::new(),
            readings_fresh: false,
            latency_epoch: 0,
            readouts: Vec::new(),
            output_latency: 0,
            pdc_limit: false,
            pdc_misaligned: (0, 0),
            io_meters: io_ops::IoMeters::default(),
            cpu: cpu_ops::CpuMeters::default(),
            cv_taps: io_ops::CvTaps::default(),
            meter_capacity: atomik_engine::METER_CAPACITY,
            audio: AudioState::new(),
            engine_shape: (0, 0, 0, atomik_core::ChannelsOff::NONE),
            pending_play: None,
            pending_pre_roll: None,
            fx_meter_seq: BTreeMap::new(),
            fx_meter_rebuilds: 0,
            fx_meter_buf: vec![0.0; FX_METER_CAPACITY],
            param_pulses: Vec::new(),
            plugin_preset_popup: atomik_ui::PluginPresetPopup::new(theme.clone()),
            plugin_params: PluginParamsView::new(theme),
            file_browser: atomik_ui::FileBrowserView::new(Theme::dark()),
            piano_keys: atomik_ui::PianoKeysView::new(Theme::dark()),
            fretboard: atomik_ui::FretboardView::new(Theme::dark()),
            fretboard_window: false,
            track_panel: atomik_ui::TrackPanelView::new(Theme::dark()),
            track_panel_on: false,
            track_panel_stamp: None,
            history: atomik_ui::HistoryView::new(Theme::dark()),
            launcher_view: atomik_ui::LauncherView::new(Theme::dark()),
            launch: launcher_core::LauncherCore::default(),
            history_on: false,
            history_stamp: None,
            history_times: history_core::StepTimes::default(),
            history_clock: history_core::HistoryClock::start(),
            history_opened: 0.0,
            spectrum_eq: atomik_ui::spectrum_eq::SpectrumEqView::new(Theme::dark()),
            video_win: atomik_ui::VideoView::new(Theme::dark()),
            rec_meter: atomik_ui::RecordingMeterView::new(Theme::dark()),
            viewer: video_view::ViewerState::default(),
            thumbs: video_thumbs::ThumbState::default(),
            speq: spectrum_eq::SpectrumEqState::default(),
            meter_panels: meter_panels::MeterPanelsState::default(),
            keys_router: crate::target::NoteRouter::new(),
            browser: browser::BrowserState::default(),
            templates: templates::TemplatesState::default(),
            archive: archive::ArchiveState::default(),
            video: video::VideoState::default(),
            plugin_params_open: false,
            ara: ara_core::AraSessions::default(),
            plugins: plugins::PluginState::new(),
            patches: patches::PatchState::default(),
            ab: ab::AbState::default(),
            piano_clip: None,
            timing: None,
            sent_loop: None,
            song_compiler: SongCompiler::new(),
            playing: false,
            metronome: false,
            metronome_gain: DEFAULT_METRONOME_GAIN,
            default_tune: 0.0,
            pre_count_bars: 0,
            practice: crate::practice::Practice::default(),
            listen: listen_ops::Listen::default(),
            pass_judge: Box::new(crate::practice::EveryPass),
            last_pass_loops: None,
            pre_count_resume: 1,
            quantize: InputQuantize::OFF,
            now_seconds: 0.0,
            tap_merge: 0,
            midi_routes: Vec::new(),
            tap: crate::tap_tempo::TapTempo::default(),
            return_to_start_on_stop: false,
            last_start: None,
            record_mode: RecordMode::default(),
            keep_events: KeepEvents::default(),
            warp_imports: crate::import_warp::WarpImports::default(),
            import_placement: crate::import_warp::ImportPlacement::default(),
            import_warp_mode: atomik_model::WarpMode::Beats,
            import_detect_tempo: true,
            import_destination: crate::import_warp::ImportDestination::default(),
            import_position: crate::import_warp::ImportPosition::default(),
            keep_pending: None,
            auto_color: false,
            keep_versions: crate::keymap_store::DEFAULT_KEEP_VERSIONS,
            backup: backup::BackupState::default(),
            preview_db: 0.0,
            midi_resolution: crate::midi_file::MidiResolution::default(),
            midi_chords_from_notes: false,
            take_import: None,
            assist: crate::assist::AssistState::default(),
            assistant_view: atomik_ui::AssistantView::new(Theme::dark()),
            assist_requests: Vec::new(),
            assist_checked: BTreeMap::new(),
            stretch_open: false,
            take: None,
            autorec: autorec::AutoRec::new(),
            autoview: autoview::AutoView::default(),
            position: 0,
            recorded: Vec::new(),
        };
        // The engine measures every device all the time; View > Show Device CPU only shows it.
        core.sink.set_cpu_timing(true);
        core.apply_memory_limits();
        core.audio_reset();
        core.rebuild_engine();
        core.audio_opened();
        core.video_opened();
        core.midi_maps_changed();
        core
    }

    /// The machine's memory figures: the injected ones, else the system's.
    pub fn memory_info(&self) -> crate::platform::memory::MemoryInfo {
        self.memory
            .unwrap_or_else(crate::platform::memory::MemoryInfo::read)
    }

    /// Makes the limits that follow the machine's memory use `info` instead of the system's (a
    /// test of a small machine), and applies the undo budget to the open document.
    pub fn set_memory_info(&mut self, info: crate::platform::memory::MemoryInfo) {
        self.memory = Some(info);
        self.apply_memory_limits();
    }

    /// Whether a render that needs about `needed` bytes must be asked about first: the free memory
    /// when it is, `None` when it fits, when the system does not say, or when the same `key` was
    /// asked about just before (this call then forgets it, so the question comes back next time).
    pub(super) fn memory_ask(&mut self, key: &str, needed: u64) -> Option<u64> {
        let free = self.memory_info().available?;
        if needed <= free {
            self.memory_ack = None;
            return None;
        }
        if self.memory_ack.as_deref() == Some(key) {
            self.memory_ack = None;
            return None;
        }
        self.memory_ack = Some(key.to_owned());
        Some(free)
    }

    /// Forgets the render that was asked about (its dialog closed without going on).
    pub fn forget_memory_question(&mut self) {
        self.memory_ack = None;
    }

    /// Says once per session that the undo history dropped its oldest steps.
    fn note_undo_trim(&mut self) {
        if self.document.take_undo_trimmed() && !self.undo_trim_noted {
            self.undo_trim_noted = true;
            self.report("Older undo steps were dropped to keep memory in check");
        }
    }

    /// Gives the open document the undo budget that fits the machine.
    fn apply_memory_limits(&mut self) {
        let bytes = crate::memory_limits::undo_bytes_for(self.memory_info().total);
        self.document
            .set_undo_limits(atomik_model::MAX_UNDO_STEPS, bytes);
    }

    /// The device registry.
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The document with its history.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// The current rack.
    pub fn doc(&self) -> &RackDoc {
        self.document.doc()
    }

    /// The rack view.
    pub fn view(&self) -> &RackView {
        &self.view
    }

    /// The rack view, mutably (zoom, flip, cable visibility, browser…). Call
    /// [`Self::after_view_change`] after selecting a device through it.
    pub fn view_mut(&mut self) -> &mut RackView {
        &mut self.view
    }

    /// The engine sink.
    pub fn sink(&self) -> &S {
        &self.sink
    }

    /// The engine sink, mutably.
    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    /// The engine routing model (mirrors the document's cables with engine ids).
    pub fn topology(&self) -> &Topology {
        &self.topology
    }

    /// The engine instance id of a device.
    pub fn device_id(&self, key: &DeviceKey) -> Option<DeviceInstanceId> {
        self.ids.get(key).copied()
    }

    /// The file the rack was loaded from or last saved to.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// The songs opened or saved lately, newest first.
    pub fn recent(&self) -> &[PathBuf] {
        self.recent.paths()
    }

    /// Keeps the recent list in `path` (read now; written whenever it changes).
    pub fn set_recent_path(&mut self, path: PathBuf) {
        self.recent = crate::recent::RecentFiles::load(&path);
        self.recent_path = Some(path);
    }

    /// Takes the recent list another song changed (its first `pinned` songs are pinned). The
    /// other song writes the file, so nothing is saved here.
    pub fn adopt_recent(&mut self, paths: &[PathBuf], pinned: usize) {
        self.recent = crate::recent::RecentFiles::from_parts(paths, pinned);
    }

    /// How many songs at the start of [`AppCore::recent`] are pinned.
    pub fn pinned_count(&self) -> usize {
        self.recent.pinned_count()
    }

    /// Whether `path` is a pinned song.
    pub fn is_pinned(&self, path: &Path) -> bool {
        self.recent.is_pinned(path)
    }

    /// Pins a song of the recent list (it stays at the top of it); false when it is not listed,
    /// pinned already, or the limit of pinned songs is reached.
    pub fn pin_recent(&mut self, path: &Path) -> bool {
        let done = self.recent.pin(path);
        if done {
            self.store_recent();
        }
        done
    }

    /// Unpins a song; it stays in the list as the newest of the songs that are not pinned.
    pub fn unpin_recent(&mut self, path: &Path) -> bool {
        let done = self.recent.unpin(path);
        if done {
            self.store_recent();
        }
        done
    }

    /// Forgets every recent song that is not pinned.
    pub fn clear_recent(&mut self) {
        if self.recent.clear() {
            self.store_recent();
        }
    }

    /// Drops `path` from the recent list (the song is gone).
    pub fn forget_recent(&mut self, path: &Path) {
        if self.recent.remove(path) {
            self.store_recent();
        }
    }

    /// Puts the current project file first in the recent list.
    pub(super) fn note_recent(&mut self) {
        let Some(file) = self.file.clone().filter(|p| is_project_path(p)) else {
            return;
        };
        if self.recent.push(&file) {
            self.store_recent();
        }
    }

    /// Writes the recent list; a failure is not worth a message (the list is a convenience).
    fn store_recent(&self) {
        if let Some(path) = &self.recent_path {
            let _ = self.recent.save(path);
        }
    }

    /// True when the rack differs from the last opened or saved state.
    ///
    /// The structural compare runs once per document change or new baseline, not once per
    /// call; undoing back to the saved state is still clean because the compare is kept.
    pub fn is_dirty(&self) -> bool {
        let at = (self.document.revision(), self.saved_gen);
        if let Some((rev, generation, dirty)) = self.dirty_memo.get()
            && (rev, generation) == at
        {
            return dirty;
        }
        let dirty = self.doc() != &self.saved;
        self.dirty_memo.set(Some((at.0, at.1, dirty)));
        dirty
    }

    /// Copies the record arm of every track to the saved baseline: the arm follows the selection
    fn saved_follow_arming(&mut self) {
        let doc = self.document.doc();
        let arms: Vec<(DeviceKey, bool)> = self
            .saved
            .song
            .tracks
            .iter()
            .filter_map(|t| {
                let now = doc.song.track(&t.device)?;
                (now.armed != t.armed).then(|| (t.device.clone(), now.armed))
            })
            .collect();
        if arms.is_empty() {
            return;
        }
        let song = std::sync::Arc::make_mut(&mut self.saved.song);
        for (device, armed) in arms {
            if let Some(t) = song.tracks.iter_mut().find(|t| t.device == device) {
                t.armed = armed;
            }
        }
        self.saved_gen += 1;
    }

    /// Takes `doc` as the state the rack is compared with (open, save, the plugin layout syncs).
    pub(super) fn set_saved(&mut self, doc: RackDoc) {
        self.saved = doc;
        self.saved_gen += 1;
    }

    /// Marks this run as a safe-mode run: the window title says so.
    pub fn set_safe_mode(&mut self, on: bool) {
        self.safe_mode = on;
    }

    /// The window title: `Atomik Rack — <file name>` (`Untitled` without a file), with ` *`
    /// when there are unsaved changes (rack or song). A song with a title in its information
    /// shows it instead, with the file name after it in brackets.
    pub fn title(&self) -> String {
        let file = self
            .file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let song = self.doc().info.title.trim();
        let name = match (song.is_empty(), file) {
            (true, Some(file)) => file,
            (true, None) => "Untitled".to_string(),
            (false, Some(file)) => format!("{song} ({file})"),
            (false, None) => song.to_string(),
        };
        let dirty = if self.is_dirty() { " *" } else { "" };
        let safe = if self.safe_mode { " [Safe mode]" } else { "" };
        format!("Atomik Rack \u{2014} {name}{dirty}{safe}")
    }

    /// The latest rejected command or engine error (also shown by the view until the next
    /// click).
    pub fn last_rejection(&self) -> Option<&str> {
        self.rejection.as_deref()
    }

    // ------------------------------------------------------------------ edits

    /// Applies a command and syncs the engine and the view. On rejection nothing changes and
    /// the view shows the error.
    pub fn apply_command(&mut self, command: Command) -> Result<(), ModelError> {
        self.apply_command_as(command, EditMode::NORMAL)
    }

    /// [`Self::apply_command`] under an [`EditMode`]: how the edit sits in the undo history and
    /// whether it is a step of a proposal. The mode belongs to this one command.
    pub(crate) fn apply_command_as(
        &mut self,
        mut command: Command,
        mode: EditMode,
    ) -> Result<(), ModelError> {
        // A plugin the command names gets the layout the catalog holds now.
        self.refresh_plugin_command(&mut command);
        // Anything but a step of the patch trial accepts the trial first (it is one undo step).
        let trial = mode.trial;
        if !trial {
            self.commit_patch_browse();
            self.commit_stretch();
            // An edit of the user's ends the preview of a proposal: the song goes back to what
            // it was and the edit then applies to that.
            self.end_assist_preview();
        }
        // Converting the loop of an audio clip to one clip is a render, then a command.
        let Some(command) = self.render_audio_loops(command) else {
            return Ok(());
        };
        // Joining audio clips of different files is a render, then a command.
        let Some(command) = self.render_clip_joins(command) else {
            return Ok(());
        };
        // A paste with audio from a song at another rate is a conversion, then the paste.
        let Some(command) = self.convert_pasted_audio(command) else {
            return Ok(());
        };
        // A setup choice on a guitar amp becomes the batch that loads it.
        let command = self.expand_setup(command);
        // Muting an automation lane holds the value it gave.
        let command = self.hold_on_mute(command);
        // The creation chain tells the model which tracks an earlier auto-route armed.
        // (A proposal's commands carry what they need: it never arms a track or moves the
        // selection.)
        let mut command = command;
        let mut mode = mode;
        if !mode.assist && !mode.trial && self.give_wheel_an_instrument(&mut command)? {
            // The wheel and its instrument are one undo step.
            mode.join = true;
        }
        let command = if mode.assist {
            command
        } else {
            self.prepare_creation(command)
        };
        // A workflow command (paste, duplicate, join) selects what it created once it ran.
        let workflow = match &command {
            Command::Workflow(w) if !mode.assist => {
                let w = w.clone();
                let pre = self.workflow_pre(&w);
                Some((w, pre))
            }
            _ => None,
        };
        // A device that goes away takes its latest plugin state into the undo history: a command
        // that cannot remove or replace one leaves the plugin to its background capture.
        if !Self::command_keeps_plugins(&command) {
            self.plugins_flush_dirty(false);
        }
        let merge = param_merge(&command);
        let clip_edit = is_clip_edit(&command);
        // A group's fader, mute or solo moved by hand is a move of its lane's param, for
        // recording.
        let vca_move = match &command {
            Command::Console(atomik_model::ConsoleCommand::SetVcaLevel { vca, db, .. }) => Some((
                *vca,
                atomik_model::VcaLaneKind::Level,
                atomik_model::clamp_vca_db(*db),
            )),
            Command::Console(atomik_model::ConsoleCommand::SetVcaMute { vca, on }) => Some((
                *vca,
                atomik_model::VcaLaneKind::Mute,
                if *on { 1.0 } else { 0.0 },
            )),
            Command::Console(atomik_model::ConsoleCommand::SetVcaSolo { vca, on }) => Some((
                *vca,
                atomik_model::VcaLaneKind::Solo,
                if *on { 1.0 } else { 0.0 },
            )),
            _ => None,
        };
        // Any edit of the user's other than the morph's own steps takes the mix over.
        if !matches!(
            command,
            Command::Console(atomik_model::ConsoleCommand::MorphSnapshots { .. })
                | Command::Console(atomik_model::ConsoleCommand::MorphFromMix { .. })
        ) {
            self.snapshot_morph = None;
        }
        let hint = self.snapshot_hint_after(&command);
        // A tempo edit may leave frozen renders out of step; the freeze renders them again.
        let frozen_edit = match &command {
            Command::Song(SongCommand::DragTempoMap { .. } | SongCommand::DragMeterMap { .. }) => {
                Some(true)
            }
            Command::Song(
                SongCommand::FreezeTrack { .. }
                | SongCommand::RefreezeTrack { .. }
                | SongCommand::UnfreezeTrack { .. },
            )
            | Command::RegisterAsset { .. } => None,
            _ => Some(false),
        };
        let joined = mode.join;
        let tracks_before = self.tracks_before_command();
        let note_edit = if joined || self.keep_events == KeepEvents::Keep {
            None
        } else {
            note_edit_of(&command)
        };
        // What a combine or a move leaves behind is told once it went through.
        let moved_notes = match &command {
            Command::Container(c) => self
                .document
                .doc()
                .container_move_notes(&self.registry, c)
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        // A MakeUnique tells which edit is the copy of which: the plugin clones the modification.
        let unique = self.ara_unique_before(&command);
        // The devices there are, to tell the ones this command makes (for the default skin).
        let skin_before =
            (self.skins_new_devices() && !mode.silent && skin_ops::creates_devices(&command))
                .then(|| skin_ops::device_types(self.document.doc()));
        let applied = catch_unwind(AssertUnwindSafe(|| {
            if mode.silent {
                self.document.apply_silent(command, &self.registry)
            } else if trial {
                self.document.apply_trial(command, &self.registry)
            } else if joined {
                self.document.apply_joined(command, &self.registry)
            } else {
                self.document.apply(command, &self.registry)
            }
        }));
        let Ok(applied) = applied else {
            return Err(self.after_internal_error("a command"));
        };
        match applied {
            Ok(ops) => {
                if mode.silent {
                    self.saved_follow_arming();
                }
                match note_edit {
                    // A drag: the clip is completed when it ends.
                    Some((id, true)) => self.keep_pending = Some(id),
                    Some((id, false)) => self.complete_note_edit(id),
                    None => {}
                }
                if let Some(hint) = hint {
                    self.snapshot_hint = hint;
                    self.console.set_snapshot_hint(hint);
                }
                self.ab_edit_made();
                self.clip_only_edit = clip_edit && matches!(ops.as_slice(), [SyncOp::SongChanged]);
                self.sync_ops(&ops);
                self.camera_prune();
                let mut ops = ops;
                if let (Some((vca, kind, value)), false, Some(master)) = (
                    vca_move,
                    ops.is_empty(),
                    self.document.doc().console.master.clone(),
                ) {
                    ops.push(SyncOp::ParamChanged {
                        key: master,
                        param: atomik_model::vca_lane_key_of(vca, kind),
                        value,
                    });
                }
                self.capture_automation(&ops, merge);
                if let Some((w, pre)) = workflow {
                    self.workflow_post(&w, pre);
                }
                if let Some(before) = skin_before {
                    self.skin_new_devices(&before, mode);
                }
                self.colour_new_tracks(tracks_before);
                self.note_history_times();
                self.release_dropped_assets();
                self.ara_unique_after(unique);
                self.ara_sync();
                if let Some(dragging) = frozen_edit {
                    self.after_edit_for_frozen(dragging);
                }
                if !moved_notes.is_empty() {
                    self.report(moved_notes.join(" "));
                }
                let skipped = self.document.take_lock_skips();
                if skipped.is_empty() {
                    self.lock_notice = None;
                } else {
                    self.report_locked(&skipped);
                }
                Ok(())
            }
            Err(e) => {
                if let ModelError::Locked(message) = &e {
                    self.note_locked(message.clone());
                } else {
                    self.reject(e.to_string());
                }
                Err(e)
            }
        }
    }

    /// Handles an action emitted by [`RackView::handle`].
    pub fn handle_action(&mut self, action: UiAction) {
        match action {
            UiAction::Command(c) => {
                // In MIDI Learn mode a change to a control arms it instead; otherwise a
                // rejection is already reported to the view. A turned knob of a param a macro
                // drives moves the macro's range.
                if !self.learn_swallows(&c)
                    && let Some(c) = self.redirect_driven_edit(c)
                {
                    let _ = self.apply_command(c);
                }
            }
            UiAction::CopyStrips { strips, to } => {
                self.copy_strips_to(&strips, to);
            }
            UiAction::StretchStep {
                ids,
                percent,
                from_start,
            } => self.stretch_step(ids, percent, from_start),
            UiAction::ScaleStep {
                ids,
                percent,
                from_end,
            } => self.scale_step(ids, percent, from_end),
            UiAction::StretchEnd { commit } => self.end_stretch(commit),
            UiAction::CrossfadeStep { later, delta } => self.crossfade_step(later, delta),
            UiAction::CrossfadeLengthStep { later, delta } => {
                self.crossfade_length_step(later, delta);
            }
            UiAction::CrossfadeEnd { commit } => self.end_stretch(commit),
            UiAction::Launcher(action) => self.launcher_action(action),
            UiAction::ClipsDragged { ids, pos } => self.clips_dragged(&ids, pos),
            UiAction::Assistant(a) => self.handle_assistant_action(a),
            UiAction::HistoryGoto(row) => {
                self.history_goto(row);
            }
            UiAction::EndMerge => {
                self.lock_notice = None;
                if let Some(id) = self.keep_pending.take() {
                    self.complete_note_edit(id);
                }
                self.document.end_merge();
                self.release_automation();
                self.end_frozen_drag();
            }
            // The param being touched: the arrangement follows it when it is set to.
            UiAction::ParamTouched { device, param } => self.param_touched(&device, &param),
            UiAction::SetMasterKeyboard(track) => self.set_master_keyboard_track(track),
            UiAction::ToggleManualRec => self.set_manual_rec(!self.manual_rec),
            UiAction::ToggleTempoArm => self.toggle_tempo_arm(),
            UiAction::SpectrumEqStep(delta) => self.spectrum_eq_step(delta),
            UiAction::SpectrumEqFollow(follow) => self.spectrum_eq_follow(follow),
            UiAction::ToggleLaneArm { device, param } => {
                self.toggle_automation_arm(&device, &param);
            }
            // "Set Tempo..." on a tempo point: the transport bar's tempo entry takes that event.
            UiAction::EditTempoPoint(i) => self.transport_bar.begin_tempo_edit(Some(i)),
            UiAction::Undo => {
                self.undo();
            }
            UiAction::Redo => {
                self.redo();
            }
            // A device picked in the console (an insert slot) is selected in the rack too.
            UiAction::Select(key) => self.view.set_selected(Some(key)),
            UiAction::RevealInRack(key) => {
                self.view.set_selected(Some(key.clone()));
                self.view.reveal_key(&key);
            }
            // EDIT on an insert row of the console: the rack scrolls to the strip with its
            // insert area unfolded and the effect selected.
            UiAction::EditInsert(key) => {
                self.view
                    .reveal_insert(self.document.doc(), &self.registry, &key);
            }
            UiAction::AddEmptyChannel => {
                self.add_mix_channel();
            }
            UiAction::OpenBrowser => {}
            // A note clip of a drum machine opens in the step editor (View > Piano Roll
            // still opens it in the piano roll).
            UiAction::OpenPianoRoll(id) => match self.drum_device_of_clip(id) {
                Some(device) => self.open_step_editor(device, Some(id)),
                None => self.open_piano_roll(id),
            },
            UiAction::AddClipParamLane { clip } => self.add_clip_param_lane(clip),
            UiAction::OpenTrackControllers(device) => {
                self.open_track_controllers(device);
            }
            UiAction::ClosePianoRoll => self.close_piano_roll(),
            UiAction::OpenSampleEditor(key) => self.open_sample_editor(key),
            UiAction::SetTuner { device, on } => self.set_tuner(device, on),
            UiAction::PreviewPlayer(device) => self.toggle_player_preview(&device),
            // The Chord Wheel panel: the wheel, the cards and the buttons of one device.
            UiAction::WheelSetChord {
                device,
                slot,
                chord,
            } => {
                self.wheel_choose(&device, usize::from(slot), chord);
            }
            UiAction::WheelToggleLock { device, slot } => {
                self.wheel_toggle_lock(&device, usize::from(slot));
            }
            UiAction::WheelSetSlots { device, slots } => {
                self.wheel_set_slots(&device, usize::from(slots));
            }
            UiAction::WheelGenerate(device) => {
                self.wheel_generate(&device);
            }
            UiAction::WheelToChordLane(device) => {
                self.wheel_to_chord_lane(&device);
            }
            UiAction::WheelToClip(device) => {
                self.wheel_to_clip(&device);
            }
            UiAction::FindResonances(device) => self.find_resonances(&device),
            UiAction::CutResonances(device) => self.cut_resonances(&device),
            UiAction::LearnDuck(device) => self.learn_duck(&device),
            UiAction::PulseParam { device, param } => self.pulse_param(device, param),
            UiAction::SpectrumCurve { device, index } => self.pick_spectrum_curve(&device, index),
            UiAction::TonalTarget { device, op } => self.tonal_action(&device, op),
            UiAction::MeterButton {
                device,
                kind,
                toggle,
            } => {
                if toggle {
                    self.toggle_meter_panel(&device, kind);
                } else {
                    let _ = self.open_meter_panel(&device, kind);
                }
            }
            UiAction::SampleInto { device, at_key } => self.sample_into(device, at_key),
            UiAction::CycleSamplingInput => self.cycle_sampling_input(),
            UiAction::EditSample {
                device,
                zone,
                all_uses,
                edit,
            } => self.edit_sample(&device, zone, all_uses, edit),
            UiAction::CloseSampleEditor => self.close_sample_editor(),
            UiAction::OpenStepEditor { device, clip } => self.open_step_editor(device, clip),
            UiAction::CloseStepEditor => self.close_step_editor(),
            UiAction::CreateStepClip { device } => self.create_step_clip(device),
            UiAction::OpenSeqEditor { device } => self.open_seq_editor(device),
            UiAction::GenerateDrums {
                device,
                index,
                randomise,
            } => self.generate_drums(device, index, randomise),
            UiAction::OpenContainerEditor { device, macros } => {
                self.open_container_editor(device, macros)
            }
            UiAction::CloseContainerEditor => self.close_container_editor(),
            // The view switched its scope itself; the host needs nothing more.
            UiAction::EnterContainer { .. } | UiAction::ExitContainer { .. } => {}
            UiAction::CloseSeqEditor => self.close_seq_editor(),
            UiAction::SelectPattern { device, index } => {
                self.select_pattern(&device, usize::from(index))
            }
            UiAction::OpenSliceEditor(key) => self.open_slice_editor(key),
            UiAction::CloseSliceEditor => self.close_slice_editor(),
            UiAction::OpenAudioEditor(id) => self.open_audio_editor(id),
            UiAction::CopyTakes { group, takes } => self.copy_takes(group, &takes),
            UiAction::PasteTakes { group } => self.paste_takes(group),
            UiAction::CloseAudioEditor => self.close_audio_editor(),
            UiAction::ClipToSlicer(id) => self.clip_to_slicer(id),
            UiAction::FlattenComp(group) => self.flatten_comp(group),
            UiAction::DetectTransients { clip, sensitivity } => {
                self.detect_transients(clip, sensitivity)
            }
            UiAction::AnalyseVocal { clip, sensitivity } => self.analyse_vocal(clip, sensitivity),
            UiAction::CancelVocalAnalysis => self.cancel_vocal(),
            UiAction::AuditionSpan {
                clip,
                asset,
                start_frame,
                end_frame,
                reverse,
                gain_db,
            } => self.audition_span(clip, &asset, (start_frame, end_frame), reverse, gain_db),
            UiAction::StopAudition => self.stop_audition(),
            UiAction::SliceLoop { device, mode } => self.slice_loop(device, mode),
            UiAction::SlicesToTrack { device } => self.slices_to_track(device),
            UiAction::ImportSamples {
                paths,
                device,
                at_key,
            } => self.drop_samples(paths, device, at_key),
            UiAction::AuditionVelocity {
                device,
                key,
                velocity,
                on,
            } => self.audition_velocity(&device, key, velocity, on),
            UiAction::Transport(t) => {
                if !self.learn_swallows_transport(t) {
                    self.transport_action(t);
                }
            }
            UiAction::SetMetronomeGain(gain) => self.set_metronome_gain(gain),
            UiAction::SetInputQuantize(grid) => {
                self.set_input_quantize(grid.map_or(InputQuantize::OFF, InputQuantize::on));
            }
            UiAction::Browse(b) => self.browse(b),
            UiAction::Audition { device, key, on } => self.audition(&device, key, on),
            UiAction::DeviceAb { device, request } => self.ab_request(&device, request),
            UiAction::KeysNote { key, velocity, on } => self.keys_note(key, velocity, on),
            a @ (UiAction::OpenPluginGui { .. }
            | UiAction::OpenPluginParams { .. }
            | UiAction::ClosePluginParams
            | UiAction::ReloadPlugin { .. }
            | UiAction::SkipPlugin { .. }
            | UiAction::AutomatePluginParam { .. }
            | UiAction::LoadPluginPreset { .. }
            | UiAction::StepPluginPreset { .. }
            | UiAction::OpenPluginPresets { .. }
            | UiAction::PluginParamTexts { .. }
            | UiAction::PluginSettings(_)
            | UiAction::PluginBanner(_)
            | UiAction::PluginLearn { .. }
            | UiAction::PluginDock { .. }) => {
                self.plugin_action(&a);
            }
            UiAction::ImportAudio {
                paths,
                target,
                tick,
            } => {
                let tick = self.import_placement.tick(tick, self.snapped_playhead());
                self.import_audio(paths, target, tick);
            }
            UiAction::ImportMidi { paths, lane, tick } => {
                for path in &paths {
                    self.import_midi_at(path, lane.clone(), tick);
                }
            }
            UiAction::InsertLibrary {
                path,
                container,
                slot,
            } => self.load_library_item(&path, LoadTarget::Rack { container, slot }),
            UiAction::ReplaceWithLibrary { path, device } => {
                self.load_library_item(&path, LoadTarget::Replace(device));
            }
            UiAction::InsertLibraryTrack { path, place } => {
                self.load_library_item(&path, LoadTarget::NewTrack(place));
            }
            UiAction::ApplyLibraryPatch { path, device } => {
                self.load_library_item(&path, LoadTarget::Device(device));
            }
            UiAction::DevicePatch {
                device,
                op: atomik_ui::PatchOp::Previous,
            } => self.step_patch(&device, -1),
            UiAction::DevicePatch {
                device,
                op: atomik_ui::PatchOp::Next,
            } => self.step_patch(&device, 1),
            UiAction::InsertLibraryClip {
                path,
                track,
                lane,
                tick,
            } => self.load_library_item(
                &path,
                LoadTarget::Track {
                    device: track,
                    lane,
                    tick,
                },
            ),
            // `UiAction` is non-exhaustive: later phases may add actions.
            _ => {}
        }
        self.after_view_change();
    }

    /// Forwards a UI event to the rack view and handles the resulting actions, which are
    /// returned for the shell (selection, browser).
    pub fn handle_event(&mut self, event: &UiEvent) -> Vec<UiAction> {
        self.handle_pane_event(Pane::Rack, event)
    }

    /// What the button at `pos` of `pane` does, for its tooltip (`pos` in the coordinates the
    /// pane's events use; the rack's are relative to the rack's own origin, so is its answer).
    pub fn help_in_pane(&self, pane: Pane, pos: Point) -> Option<Help> {
        self.help_in_pane_with(pane, pos, false)
    }

    /// [`Self::help_in_pane`]; with `knobs` the rack also answers for its knobs and faders (Help
    /// Mode explains every control, the tooltips leave those to their value readout).
    pub fn help_in_pane_with(&self, pane: Pane, pos: Point, knobs: bool) -> Option<Help> {
        match pane {
            Pane::Rack => self.view.help_at_with(pos, knobs),
            Pane::Transport => self.transport_bar.help_at(pos),
            Pane::Arrangement => self.arrangement.help_at(pos),
            Pane::PianoRoll => self.piano_roll.help_at(pos),
            Pane::TabEditor => self.tab_editor.help_at(pos),
            Pane::ChordSheet => self.chord_sheet.help_at(pos),
            Pane::ChordTrainer => self.chord_trainer.help_at(pos),
            Pane::Console => self.console.help_at(pos),
            Pane::SampleEditor => self.sample_editor.help_at(pos),
            Pane::StepEditor => self.step_editor.help_at(pos),
            Pane::SliceEditor => self.slice_editor.help_at(pos),
            Pane::AudioEditor => self.audio_editor.help_at(pos),
            Pane::SeqEditor => self.seq_editor.help_at(pos),
            Pane::ContainerEditor => self.container_editor.help_at(pos),
            Pane::PluginParams => self.plugin_params.help_at(pos),
            Pane::FileBrowser => self.file_browser.help_at(pos),
            Pane::PianoKeys => self.piano_keys.help_at(pos),
            Pane::TrackPanel => self.track_panel.help_at(pos),
            Pane::History => self.history.help_at(pos),
            Pane::Assistant => self.assistant_view.help_at(pos),
            Pane::Launcher => self.launcher_view.help_at(pos),
            Pane::SpectrumEq => self.spectrum_eq.help_at(pos),
            Pane::Video => self.video_win.help_at(pos),
            Pane::RecordingMeter => self.rec_meter.help_at(pos),
            Pane::Fretboard => self.fretboard.help_at(pos),
            Pane::BigMeter => self
                .view
                .big_meter_help_at_origin(Point::new(BIG_METER_MARGIN, BIG_METER_MARGIN), pos),
        }
    }

    /// Forwards a UI event to one pane's view (in that view's coordinates: the rack view's
    /// own, the sequencer views' window-logical ones) and handles the actions.
    pub fn handle_pane_event(&mut self, pane: Pane, event: &UiEvent) -> Vec<UiAction> {
        let revision = self.document.revision();
        let doc = self.document.doc();
        let actions = match pane {
            Pane::Rack => {
                self.view.set_doc_revision(Some(revision));
                let actions = self.view.handle(event, doc, &self.registry);
                self.view.set_doc_revision(None);
                actions
            }
            Pane::Transport => self.transport_bar.handle(event, doc, &self.registry),
            Pane::Arrangement => {
                self.arrangement.set_doc_revision(Some(revision));
                let actions = self.arrangement.handle(event, doc, &self.registry);
                self.arrangement.set_doc_revision(None);
                actions
            }
            Pane::PianoRoll => {
                self.piano_roll.set_doc_revision(Some(revision));
                let actions = self.piano_roll.handle(event, doc, &self.registry);
                self.piano_roll.set_doc_revision(None);
                actions
            }
            Pane::TabEditor => {
                self.tab_editor.stamp(self.tab_clock.now());
                self.tab_editor.set_doc_revision(Some(revision));
                let actions = self.tab_editor.handle(event, doc, &self.registry);
                self.tab_editor.set_doc_revision(None);
                actions
            }
            Pane::ChordSheet => {
                self.chord_sheet.set_doc_revision(Some(revision));
                let actions = self.chord_sheet.handle(event, doc, &self.registry);
                self.chord_sheet.set_doc_revision(None);
                actions
            }
            Pane::ChordTrainer => self.chord_trainer.handle(event, doc, &self.registry),
            Pane::Console => self.console.handle(event, doc, &self.registry),
            Pane::SampleEditor => self.sample_editor.handle(event, doc, &self.registry),
            Pane::StepEditor => self.step_editor.handle(event, doc, &self.registry),
            Pane::SliceEditor => self.slice_editor.handle(event, doc, &self.registry),
            Pane::AudioEditor => self.audio_editor.handle(event, doc, &self.registry),
            Pane::SeqEditor => self.seq_editor.handle(event, doc, &self.registry),
            Pane::ContainerEditor => self.container_editor.handle(event, doc, &self.registry),
            Pane::PluginParams => self.plugin_params.handle(event, doc, &self.registry),
            Pane::FileBrowser => self.file_browser.handle(event),
            Pane::PianoKeys => self.piano_keys.handle(event),
            Pane::TrackPanel => self.track_panel.handle(event),
            Pane::History => self.history.handle(event),
            Pane::Assistant => self.assistant_view.handle(event),
            Pane::Launcher => self.launcher_view.handle(event),
            Pane::SpectrumEq => self.spectrum_eq.handle(event),
            Pane::Video => self.video_win.handle(event),
            Pane::RecordingMeter => self.rec_meter.handle(event),
            Pane::Fretboard => self.fretboard.handle(event),
            Pane::BigMeter => self.big_meter_window_event(event),
        };
        for action in &actions {
            self.handle_action(action.clone());
        }
        if pane == Pane::Arrangement {
            self.follow_arrangement_track(event);
        }
        if pane == Pane::Rack {
            self.follow_rack_selection();
        }
        if pane == Pane::Console {
            self.follow_console_selection();
            // A plain click (no Shift/Ctrl) that left exactly one strip selected hands the keys
            // to the rack; multi-selection keeps the console (Ctrl+G, scroll keys).
            let plain = matches!(
                event,
                UiEvent::PointerUp { modifiers, .. } if !modifiers.shift && !modifiers.command()
            );
            self.rack_focus_request |=
                plain && self.selection_changed && self.console.selected_strips().len() == 1;
            self.selection_changed = false;
        }
        let idle = actions.is_empty()
            && matches!(
                event,
                UiEvent::PointerMove { .. }
                    | UiEvent::PointerLeave
                    | UiEvent::ModifiersChanged { .. }
            );
        if pane == Pane::TabEditor {
            self.sync_fretboard();
        }
        self.after_pane_event(idle);
        actions
    }

    /// Undoes the last step; false when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        // With a proposal previewed, Undo ends the preview (like Escape) and does nothing else.
        if self.assist.preview.is_some() {
            self.end_assist_preview();
            return false;
        }
        self.commit_patch_browse();
        self.plugins_flush_dirty(true);
        let crossing = self.ab_before_step(false);
        let depth = self.document.undo_depth();
        let done = catch_unwind(AssertUnwindSafe(|| self.document.try_undo()));
        if matches!(done, Ok(Ok(Some(_)))) {
            // The piano roll selects again what the undone edit was made on.
            self.piano_roll.undo_selection(depth);
        }
        let undone = self.after_history_step(done, "undo");
        if undone {
            self.ab_after_step(crossing, false);
        }
        // A transition that was undone no longer counts.
        let depth = self.document.undo_depth();
        self.transitions.retain(|t| t.2 <= depth);
        undone
    }

    /// Redoes the last undone step; false when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        if self.assist.preview.is_some() {
            self.end_assist_preview();
            return false;
        }
        self.commit_patch_browse();
        self.plugins_flush_dirty(false);
        let crossing = self.ab_before_step(true);
        let done = catch_unwind(AssertUnwindSafe(|| self.document.try_redo()));
        if matches!(done, Ok(Ok(Some(_)))) {
            self.piano_roll.redo_selection();
        }
        let redone = self.after_history_step(done, "redo");
        if redone {
            self.ab_after_step(crossing, true);
        }
        redone
    }

    /// The end of an undo or a redo: syncs what it changed; a step that does not fit the
    /// document, or a panic inside it, is reported and leaves the document as it was.
    fn after_history_step(
        &mut self,
        done: std::thread::Result<Result<Option<Vec<SyncOp>>, ModelError>>,
        what: &str,
    ) -> bool {
        match done {
            Ok(Ok(Some(ops))) => {
                self.assist_reconcile_applied();
                self.sync_ops(&ops);
                self.refresh_missing();
                self.ara_sync();
                // Undoing or redoing a tempo edit may leave renders out of step.
                self.auto_rerender(false);
                true
            }
            Ok(Ok(None)) => false,
            Ok(Err(e)) => {
                log::error!("{what} failed: {e}");
                self.reject(format!("Cannot {what}: {e}"));
                false
            }
            Err(_) => {
                self.after_internal_error(what);
                false
            }
        }
    }

    /// A panic of the UI thread was contained: the drag-merge group that may be open ends, so the
    /// next edit starts a step of its own.
    pub(crate) fn drop_gestures(&mut self) {
        self.document.end_merge();
    }

    /// A panic was caught around a command, an undo or a redo: the document is only read while a
    /// command is planned and every edit checks before it changes anything, so what was open
    /// stays as it was. Tells the user, closes the drag-merge group and asks for an emergency
    /// recovery snapshot (the panic hook has written the crash report).
    fn after_internal_error(&mut self, what: &str) -> ModelError {
        self.document.end_merge();
        let intact = self.document.doc().validate().is_ok();
        log::error!("internal error in {what}; document intact: {intact}");
        let message = if intact {
            "Internal error, document restored".to_owned()
        } else {
            "Internal error: the document may be damaged, save a copy and restart".to_owned()
        };
        self.reject(message.clone());
        if intact {
            self.request_recovery_snapshot();
        }
        ModelError::Invalid(message)
    }

    /// Selects a device (or none) and retargets live notes.
    pub fn select(&mut self, key: Option<DeviceKey>) {
        self.view.set_selected(key);
        self.after_view_change();
    }

    /// Re-syncs the views and publishes the live-notes target. Call after changing a view
    /// directly: this is the forced variant, it reads every view again whatever the revision.
    /// [`Self::after_pane_event`] is the gated one.
    pub fn after_view_change(&mut self) {
        self.sync_views(false);
    }

    /// How many syncs of the views read the rack and the console since the program started (a
    /// diagnostic: a clip edit adds none).
    pub fn device_view_syncs(&self) -> u64 {
        self.device_view_syncs
    }

    /// [`Self::after_view_change`]; with `clip_only` (an edit that moved or rewrote clips and
    /// nothing else) the rack and the console are left alone unless the values the controls show
    /// moved: they read the devices, the cables and the console, which that edit did not touch.
    fn sync_views(&mut self, clip_only: bool) {
        let revision = self.document.revision();
        // The controls show the automation at the playhead (and the param an edit just moved
        // its new value): the views below sync with the values of this moment.
        let shown_moved = self.update_shown_values();
        let devices_unchanged = clip_only && !shown_moved;
        let doc = self.document.doc();
        if !devices_unchanged {
            self.device_view_syncs += 1;
            self.view.sync(doc, &self.registry);
        }
        self.arrangement.sync_at(doc, &self.registry, revision);
        self.piano_roll.set_undo_depth(self.document.undo_depth());
        self.piano_roll.sync_at(doc, &self.registry, revision);
        self.tab_editor.sync_at(doc, &self.registry, revision);
        self.chord_sheet.sync_at(doc, &self.registry, revision);
        self.chord_trainer.sync_at(doc, &self.registry, revision);
        self.sync_roll_labels();
        self.sync_song_key_filter();
        self.sync_fretboard();
        let doc = self.document.doc();
        self.view
            .set_clip_scale(self.piano_clip.and_then(|_| self.piano_roll.scale()));
        self.sample_editor.sync(doc, &self.registry);
        self.step_editor.sync(doc, &self.registry);
        self.slice_editor.sync(doc, &self.registry);
        self.audio_editor.sync(doc, &self.registry);
        self.seq_editor.sync(doc, &self.registry);
        self.container_editor.sync(doc, &self.registry);
        if self.plugin_params_open {
            self.plugin_params.sync(doc, &self.registry);
        }
        self.sample_editor
            .set_missing_assets(self.audio.missing.iter().map(|m| m.hash.clone()));
        self.slice_editor
            .set_missing_assets(self.audio.missing.iter().map(|m| m.hash.clone()));
        self.audio_editor
            .set_missing_assets(self.audio.missing.iter().map(|m| m.hash.clone()));
        // The clip inspector shows what the arrangement has selected.
        self.transport_bar
            .set_inspector(self.arrangement.audio_inspector());
        self.transport_bar.sync(doc, &self.registry);
        if !devices_unchanged {
            self.console.sync(doc, &self.registry);
        }
        self.sync_track_panel();
        self.sync_history();
        self.sync_launcher();
        // The sampler was removed: the arrangement shows again.
        if self.sample_editor.device().is_some() && !self.sample_editor.is_present() {
            self.close_sample_editor();
        }
        if self.step_editor.device().is_some() && !self.step_editor.is_present() {
            self.close_step_editor();
        }
        if self.slice_editor.device().is_some() && !self.slice_editor.is_present() {
            self.close_slice_editor();
        }
        if self.audio_editor.clip().is_some() && !self.audio_editor.is_present() {
            self.close_audio_editor();
        }
        if self.seq_editor.device().is_some() && !self.seq_editor.is_present() {
            self.close_seq_editor();
        }
        if self.container_open && !self.container_editor.is_present() {
            self.close_container_editor();
        }
        if self.plugin_params_open && !self.plugin_params.is_present() {
            self.close_plugin_params();
        }
        self.share_pattern_clipboard();
        self.sync_midi_marks();
        self.follow_selected_device();
        self.target.set(self.notes_target());
        self.publish_midi_routes();
        self.sync_master_keyboard_marker();
        self.views_synced_at = Some(revision);
    }

    /// What follows an event of `pane`, `idle` when it was a pointer move or a modifier change
    /// that sent no action. An idle event of a document that has not changed since the views
    /// last synced has nothing to read: only the shown automation values are forwarded (the
    /// three views that show them sync when one changed). Every other event takes
    /// [`Self::after_view_change`], as does the first one after the document changed.
    fn after_pane_event(&mut self, idle: bool) {
        if idle && self.views_synced_at == Some(self.document.revision()) {
            if self.update_shown_values() {
                let doc = self.document.doc();
                self.view.sync(doc, &self.registry);
                self.console.sync(doc, &self.registry);
                if self.plugin_params_open {
                    self.plugin_params.sync(doc, &self.registry);
                }
            }
            return;
        }
        self.after_view_change();
    }

    // ------------------------------------------------------------------ files

    /// The master tune a new project starts with ([`AppCore::new_document`],
    /// [`AppCore::new_document_at`]); a value outside +/-100 cents is taken as 0.
    pub fn set_default_tune(&mut self, cents: f32) {
        let ok = cents.is_finite() && cents.abs() <= atomik_model::MASTER_TUNE_MAX_CENTS;
        self.default_tune = if ok && cents != 0.0 { cents } else { 0.0 };
    }

    /// The master tune a new project starts with.
    pub fn default_tune(&self) -> f32 {
        self.default_tune
    }

    /// Replaces the rack with the starter project (Audio I/O, the locked
    /// master and the two `main` cables; a fresh engine and an empty undo history).
    pub fn new_document(&mut self) {
        let mut doc = new_project_doc();
        doc.tune_cents = self.default_tune;
        self.replace(doc, None);
    }

    /// Opens project or patch JSON as if read from `path`. On error nothing changes. What the
    /// file had that the document does not (see [`atomik_model::load_project_with_warnings`]) is
    /// logged and counted in a toast.
    pub fn open_str(&mut self, json: &str, path: Option<PathBuf>) -> Result<(), AppError> {
        self.open_str_in(json, path, &[])
    }

    /// [`AppCore::open_str`] that also looks for the plugin state files of the text in the bundle
    /// folders `more` (the folder of a recovery snapshot).
    pub(super) fn open_str_in(
        &mut self,
        json: &str,
        path: Option<PathBuf>,
        more: &[PathBuf],
    ) -> Result<(), AppError> {
        let mut clock = StageClock::start();
        let mut stages = Stages::new();
        let (doc, warnings) = self.load_project_text(json, path.as_deref(), more)?;
        clock.lap(&mut stages, "parse");
        // The plugins of the file that are not installed get stand-ins built from its layouts.
        register_stand_ins(&doc, &mut self.registry)?;
        clock.lap(&mut stages, "stand-ins");
        self.replace(doc, path);
        // `replace` ran the engine rebuild: its stages go in place of its own lump.
        let mut replace = Stages::new();
        clock.lap(&mut replace, "replace");
        stages.extend(&self.rebuild_stages);
        stages.push(
            "other",
            replace.total().saturating_sub(self.rebuild_stages.total()),
        );
        self.plugins_after_open();
        self.report_load_warnings(&warnings);
        clock.lap(&mut stages, "plugins");
        log::info!("{}", stages.line("opened the project"));
        self.open_stages = stages;
        Ok(())
    }

    /// Where the time of the latest [`AppCore::open_str`] went: `parse`, `stand-ins`, then the
    /// stages of the engine rebuild (`build`: engine reset and the flattened rack, `devices`:
    /// one device inserted per rack device, `compile`: the routing, `submit`: the song and the
    /// live settings, `sync`: the views), then `other` (the rest of the replace) and `plugins`.
    /// Empty before the first open.
    pub fn open_stages(&self) -> &Stages {
        &self.open_stages
    }

    /// Logs each warning of a project load and tells the user how many items were ignored.
    fn report_load_warnings(&mut self, warnings: &[String]) {
        for warning in warnings {
            log::warn!("opening the project: {warning}");
        }
        let n = warnings.len();
        if n > 0 {
            let items = if n == 1 { "item" } else { "items" };
            self.reject(format!("{n} {items} ignored while opening (see the log)"));
        }
    }

    /// Replaces the rack with `doc` (e.g. a generated stress rack), with no file name.
    pub fn open_doc(&mut self, doc: RackDoc) {
        // A generated document may use plugin types the registry does not know yet.
        let _ = register_stand_ins(&doc, &mut self.registry);
        self.replace(doc, None);
        self.plugins_after_open();
    }

    /// Writes the rack as a patch v2 file (no song) to `path`; the current file and the
    /// saved state do not change.
    ///
    /// A patch has no plugin objects, so a rack with plugin devices is refused with a message
    /// naming them (use Save As for a project).
    pub fn export_patch(&self, path: &Path) -> Result<(), AppError> {
        let plugins = self.doc().plugin_devices();
        if !plugins.is_empty() {
            let names: Vec<String> = plugins.iter().map(|(_, d)| d.name.clone()).collect();
            return Err(AppError::Model(ModelError::BadPlugin(format!(
                "a patch cannot hold third-party plugins ({}); save a project instead",
                names.join(", ")
            ))));
        }
        write_file(path, &save_patch(self.doc()))
    }

    fn replace(&mut self, doc: RackDoc, file: Option<PathBuf>) {
        // A save that is still writing finishes first: it works on the old project.
        self.settle_save();
        // A new document does not keep the old one's plugin instances.
        self.plugins_discard_on_next_reset();
        self.plugin_params_open = false;
        self.set_saved(doc.clone());
        self.end_patch_browse_for_new_document();
        self.ab_reset();
        self.end_assist_for_new_document();
        self.document = Document::new(doc);
        self.apply_memory_limits();
        // The new project's plugin params that a plugin's own table leaves out stay listed.
        self.plugins_pin_document_params();
        self.file = file;
        self.history_opened = self.history_clock.now();
        self.history_stamp = None;
        self.rejection = None;
        self.auto_armed.clear();
        self.mki = None;
        self.arranged_track = None;
        self.console_selection.clear();
        self.rack_selection = None;
        self.snapshot_hint = None;
        self.snapshot_morph = None;
        self.console.set_snapshot_hint(None);
        self.midi_replaced();
        self.view.set_selected(None);
        self.close_piano_roll();
        self.close_sample_editor();
        self.close_step_editor();
        self.close_slice_editor();
        self.close_audio_editor();
        self.close_seq_editor();
        self.close_container_editor();
        // A new project shows the top level of the rack (the scope is view state).
        self.view.set_scope(&[]);
        self.arrangement.set_selected_clips(&[]);
        self.arrangement.set_selected_track(None);
        self.arrangement.set_selected_points(ClipId(0), &[]);
        self.position = 0;
        // The practice speed is not part of a project: a new one plays at its own tempo.
        self.practice.reset_for_project();
        self.last_pass_loops = None;
        self.audio_reset();
        self.rebuild_engine();
        self.audio_opened();
        self.video_opened();
        // A project saved while a frozen track waited for its render at a new tempo.
        self.auto_rerender(false);
    }

    // ------------------------------------------------------------------ engine

    /// True when the document's channel counts or sample rate differ from the running engine's.
    fn engine_shape_changed(&self) -> bool {
        let d = self.doc();
        (
            d.input_channels,
            d.output_channels,
            d.sample_rate,
            d.channels_off,
        ) != self.engine_shape
    }

    /// [`Self::rebuild_engine`] for an edit of the document (a rate, a channel count):
    /// the transport comes back at the tick it was at and keeps playing if it was. Reverb and
    /// delay tails and notes that sounded do not survive the new engine.
    fn rebuild_engine_in_place(&mut self) {
        let (position, was_playing) = (self.position, self.playing);
        self.rebuild_engine();
        if position > 0 {
            self.locate(position);
        }
        if was_playing {
            self.play();
        }
    }

    /// Starts a fresh engine from the document: reset, then every device inserted with its
    /// stored params under ids 1, 2, 3… in rack order, then one routing, the song, the
    /// engine loop and the metronome. The transport starts stopped; a take in progress ends
    /// without a clip.
    pub fn rebuild_engine(&mut self) {
        let mut clock = StageClock::start();
        let mut stages = Stages::new();
        if self.take.take().is_some() {
            self.sink.set_recording(&[]);
            self.sink.set_note_taps(&[]);
        }
        self.cancel_automation_take();
        self.cancel_audio_recording();
        self.cancel_sampling();
        self.listen_engine_lost();
        // The new engine has no preview clock on any device.
        self.forget_player_preview();
        self.forget_clip_preview();
        self.playing = false;
        self.pending_play = None;
        self.pending_pre_roll = None;
        let config = engine_config(self.doc());
        self.engine_shape = (
            config.input_channels,
            config.output_channels,
            self.doc().sample_rate,
            config.channels_off,
        );
        self.audio.monitor_sent.clear();
        self.plugins_before_reset();
        self.sink.reset(&config);
        self.plugins_after_reset();
        self.reference_after_reset();
        self.lens_after_reset();
        // A fresh engine starts in tune; a project that is not has its tune in force at once.
        if self.doc().tune_cents.to_bits() != 0 {
            let result = self.sink.set_master_tune(self.doc().tune_cents, false);
            self.engine_result(result);
        }
        self.ids.clear();
        self.split_sent.clear();
        self.vca_sent.clear();
        self.fx_meter_seq.clear();
        self.analysers.restart();
        self.observed.restart();
        self.grain_views.restart();
        self.tuners.restart();
        self.eq_live.restart();
        self.eq_spectra.restart();
        self.tonal.restart();
        self.blind.restart();
        self.speq.restart();
        self.meter_panels.restart();
        self.next_id = 1;
        self.sent_loop = None;
        // Containers are compiled away: the engine gets the expanded rack.
        let expanded = self.doc().expand(&self.registry);
        self.macro_sent = containers::macro_values(&expanded);
        self.macros.glides.clear();
        self.meter_devices = plugins::metered_with_plugins(&expanded);
        self.plugin_devices = plugins::plugin_keys(&expanded);
        self.analysers
            .set_devices(analysers::analyser_keys(&expanded));
        self.observed.set_devices(&expanded);
        self.grain_views.set_devices(&expanded);
        clock.lap(&mut stages, "build");
        for device in &expanded.devices {
            // A frozen device keeps its place in the id order but is not built.
            if device.frozen {
                self.next_id += 1;
                continue;
            }
            self.insert_flat(device);
        }
        self.plugins_after_rebuild();
        clock.lap(&mut stages, "devices");
        // The new sink session knows no ports yet.
        self.midi_out_sent.clear();
        self.push_midi_out_ports();
        self.submit_routing_with(&expanded);
        clock.lap(&mut stages, "compile");
        self.push_solo_silence();
        self.push_vca_feeds();
        self.push_monitor_live();
        self.push_tuner_live();
        self.submit_song(true);
        self.send_metronome();
        // A rebuild in place (a rate edit) keeps the practice speed; a new project reset it.
        if self.practice.speed() != 100 {
            self.send_practice_speed();
        }
        clock.lap(&mut stages, "submit");
        self.show_transport();
        self.sync_io_host();
        self.after_view_change();
        clock.lap(&mut stages, "sync");
        self.rebuild_stages = stages;
    }

    /// Per-frame housekeeping: drops what the engine handed back, reads the transport state,
    /// converts recorded live notes and shows the position in the views.
    pub fn frame(&mut self) {
        self.sink.collect_garbage();
        self.release_pulses();
        self.note_undo_trim();
        self.plugins_frame();
        self.poll_background();
        self.camera_frame();
        self.stems_frame();
        self.poll_live_follow();
        // The kick and bass worker's answer is taken before the panels read it: the platform
        // stops ticking once nothing is busy, so a frame that read the old progress would be
        // the last one painted.
        self.poll_kick_bass();
        self.feed_sampling();
        // A device latency changed (e.g. a channel's `latency.adjust`): recompile with it.
        if self.sink.latency_epoch() != self.latency_epoch {
            self.submit_routing();
        }
        self.drive_pending_play();
        self.poll_launcher();
        // Auto monitoring follows the transport (stopped or recording).
        self.push_monitor_live();
        let state = self.sink.transport_state();
        if state.playing || state.engine_frame > 0 {
            self.position = state.tick;
        }
        self.snapshot_marker_frame(state.playing, state.tick);
        self.reference_loop_frame(state.playing, state.loop_count);
        // Following a MIDI clock, the clock starts and stops the transport: the buttons show it.
        if self.sink.sync_status().following {
            self.playing = state.playing;
        }
        self.feed_take(&state);
        self.stop_failed_audio_take();
        self.feed_listen(&state);
        self.feed_player_preview();
        self.show_transport();
        self.feed_song_harmony();
        self.feed_automation_values();
        self.feed_device_meters();
        self.feed_device_scopes();
        self.feed_observed();
        self.feed_graintable_views();
        self.feed_tuners();
        self.feed_spectrum_eq();
        self.feed_meter_panels();
        self.sync_inserts_folded();
        self.video_frame();
        self.feed_eq_analysers();
        self.feed_eq_spectra();
        self.feed_tonal();
        self.poll_resonances();
        self.poll_duck_learn();
        self.feed_match_gains();
        self.sync_io_host();
        self.feed_io_meters();
        self.feed_cpu_loads();
        self.reference_frame();
        self.energy_frame();
        self.zone_frame();
        self.browser_frame();
    }

    /// Frames a momentary param stays at 1 before it goes back to 0: the engine reads params at
    /// the start of a batch, so it has to be up for at least one of them.
    const PULSE_FRAMES: u8 = 2;

    /// A press of a momentary button ([`UiAction::PulseParam`]): the param goes to the device as
    /// 1 now and as 0 a couple of frames later. Through the engine only: the project keeps the
    /// param at 0, so there is no document change and no undo step.
    fn pulse_param(&mut self, device: DeviceKey, param: String) {
        let momentary = containers::type_of(self.doc(), &device)
            .and_then(|t| self.registry.get(&t))
            .and_then(|f| f.descriptor.param_by_key(&param))
            .is_some_and(|p| matches!(p.unit, atomik_core::Unit::Toggle));
        if !momentary {
            return;
        }
        self.send_param(&device, &param, 1.0);
        self.param_pulses.push((device, param, Self::PULSE_FRAMES));
    }

    /// Lets go of the momentary params whose time is up (once per frame).
    fn release_pulses(&mut self) {
        if self.param_pulses.is_empty() {
            return;
        }
        let mut pulses = std::mem::take(&mut self.param_pulses);
        pulses.retain_mut(|(device, param, left)| {
            *left = left.saturating_sub(1);
            if *left > 0 {
                return true;
            }
            self.send_param(device, param, 0.0);
            false
        });
        self.param_pulses = pulses;
    }

    /// Feeds the rack view the values every metered effect publishes
    /// (`Device::meter_values`: compressor GR, EQ analyser, reverb tail, distortion peaks,
    /// mastering loudness), once per frame from [`Self::frame`].
    ///
    /// It covers every device of a type with a visual that publishes values
    /// ([`atomik_ui::fx::FxKind::meter_count`] above 0), whether or not its panel is on
    /// screen (cheap: a lock-free read per effect; the view repaints only for visible
    /// panels). A device whose publish sequence did not move since the last feed is skipped, so
    /// a paused engine costs no view work; while the engine runs the sequence moves with every
    /// batch, so a device whose values are bit for bit the ones fed last, and which its panel
    /// settled on, is skipped as well. Allocation-free after the first feed of a device (one key
    /// clone and one values copy), with one reused buffer.
    pub fn feed_device_meters(&mut self) {
        let mut buf = std::mem::take(&mut self.fx_meter_buf);
        let rebuilds = self.view.rebuild_count();
        if rebuilds != self.fx_meter_rebuilds {
            self.fx_meter_rebuilds = rebuilds;
            for feed in self.fx_meter_seq.values_mut() {
                feed.settled = false;
            }
        }
        // Effects with a display and the note players (the sequencer's cursor, the
        // arpeggiator's held and upcoming keys) publish values; the list holds the
        // flat devices, so the ones inside containers are fed by their path key.
        for key in &self.meter_devices {
            let Some(id) = self.ids.get(key) else {
                continue;
            };
            let Some((n, seq)) = self.sink.read_device_meter_values(*id, &mut buf) else {
                continue;
            };
            let values = &buf[..n];
            let feed = match self.fx_meter_seq.get_mut(key) {
                Some(feed) if feed.seq == seq => continue,
                Some(feed) => {
                    feed.seq = seq;
                    feed
                }
                None => self.fx_meter_seq.entry(key.clone()).or_insert(MeterFeed {
                    seq,
                    ..MeterFeed::default()
                }),
            };
            if self.seq_editor.device() == Some(key) {
                self.seq_editor.set_meter_values(values);
            }
            // The sequence moves with every batch while the engine runs, so a device that
            // publishes the same values (a quiet effect, a stopped player) is told apart by
            // its values: once the panel settled on them, feeding them again is skipped.
            if feed.unchanged(values) {
                continue;
            }
            feed.settled = !self.view.set_device_meter_values(key, values);
            feed.raw.clear();
            feed.raw.extend_from_slice(values);
        }
        self.fx_meter_buf = buf;
    }

    /// The drops, late sandbox batches and bad blocks the plugins in the rack report, summed:
    /// `(plugin_drops, late_sandbox_batches, bad_plugin_blocks)`. Each plugin device publishes
    /// them as running totals among its meter values (see `atomik_plugin_host`'s device); this
    /// is a lock-free read per plugin, for the status bar a few times a second.
    pub fn plugin_overload(&self) -> (u64, u64, u64) {
        // Positions of the counters in a plugin device's meter values.
        const DROPPED: usize = 4;
        const LATE: usize = 5;
        const BAD: usize = 6;
        let mut buf = [0.0_f32; BAD + 1];
        let (mut dropped, mut late, mut bad) = (0.0_f64, 0.0_f64, 0.0_f64);
        for key in &self.plugin_devices {
            let Some(id) = self.ids.get(key) else {
                continue;
            };
            let Some((n, _)) = self.sink.read_device_meter_values(*id, &mut buf) else {
                continue;
            };
            if n > LATE {
                dropped += f64::from(buf[DROPPED]);
                late += f64::from(buf[LATE]);
            }
            if n > BAD {
                bad += f64::from(buf[BAD]);
            }
        }
        (dropped as u64, late as u64, bad as u64)
    }

    fn sync_ops(&mut self, ops: &[SyncOp]) {
        let clip_only = std::mem::take(&mut self.clip_only_edit);
        // The settings slots of a device that went away or changed type go with it.
        self.ab_prune();
        // Devices (flat keys) inserted by this edit: they already got their stored params.
        let mut inserted: Vec<DeviceKey> = Vec::new();
        // The expansion of the document, computed once for the edit when an op needs it (the
        // document does not change while its ops are processed).
        let mut expanded: Option<ExpandedRack> = None;
        // (song stale, tempo changed): flushed before device and routing ops, and at the end.
        let mut stale = (false, false);
        // A freeze or unfreeze: the devices the frozen tracks leave and take come and go live,
        // see `sync_frozen_in` and `sync_frozen_out`.
        let frozen_changed = ops.iter().any(|op| matches!(op, SyncOp::FrozenChanged));
        if frozen_changed {
            let exp = expanded.get_or_insert_with(|| self.doc().expand(&self.registry));
            self.sync_frozen_in(exp, &mut inserted);
        }
        // Keys that this edit both adds and removes: a replacement (or its undo) hands a new
        // device the old one's key. The model reports the additions first and the removals last
        // (so routing never names a missing device), which for such a key would remove the NEW
        // device and its pending plugin instance. The old engine device is set aside when the
        // new one comes and is the one that goes at the removal.
        let replaced: BTreeSet<&DeviceKey> = ops
            .iter()
            .filter_map(|op| match op {
                SyncOp::DeviceAdded(k) => Some(k),
                _ => None,
            })
            .filter(|k| {
                ops.iter()
                    .any(|op| matches!(op, SyncOp::DeviceRemoved(r) if r == *k))
            })
            .collect();
        let mut retiring: BTreeMap<DeviceKey, DeviceInstanceId> = BTreeMap::new();
        for op in ops {
            if matches!(
                op,
                SyncOp::DeviceAdded(_) | SyncOp::DeviceRemoved(_) | SyncOp::RoutingChanged
            ) {
                self.flush_song(&mut stale);
            }
            match op {
                SyncOp::DeviceAdded(key) => {
                    let exp = expanded.get_or_insert_with(|| self.doc().expand(&self.registry));
                    // A container stands for its whole inside: its `~split` and every
                    // inner device, in the expansion's order.
                    let subtree = containers::subtree(self.document.doc(), exp, key);
                    if replaced.contains(key) {
                        for flat in containers::flat_keys_of(&self.ids, key) {
                            if let Some(old) = self.ids.remove(&flat) {
                                retiring.insert(flat, old);
                            }
                        }
                    }
                    for device in subtree {
                        // A freeze in the same edit already inserted what it needs.
                        if self.ids.contains_key(&device.key) {
                            continue;
                        }
                        self.fx_meter_seq.remove(&device.key);
                        self.audio.monitor_sent.remove(&device.key);
                        self.insert_flat(device);
                        inserted.push(device.key.clone());
                    }
                    self.fx_meter_seq.remove(key);
                    self.audio.monitor_sent.remove(key);
                    // A new strip starts from the default feed.
                    self.vca_sent.remove(key);
                    inserted.push(key.clone());
                }
                SyncOp::DeviceRemoved(key) if replaced.contains(key) => {
                    self.retire_replaced(key, &mut retiring);
                    self.fx_meter_seq.remove(key);
                    self.audio.monitor_sent.remove(key);
                    self.vca_sent.remove(key);
                }
                SyncOp::DeviceRemoved(key) => {
                    for flat in containers::flat_keys_of(&self.ids, key) {
                        self.remove_flat(&flat);
                    }
                    self.fx_meter_seq.remove(key);
                    self.audio.monitor_sent.remove(key);
                    self.vca_sent.remove(key);
                }
                // A new channel count or sample rate needs a new engine: the restart below
                // submits it.
                SyncOp::RoutingChanged if self.engine_shape_changed() => {}
                SyncOp::RoutingChanged => {
                    let exp = expanded.get_or_insert_with(|| self.doc().expand(&self.registry));
                    self.submit_routing_with(exp);
                }
                SyncOp::ParamChanged { key, param, value } => {
                    self.note_param_edit(key, param);
                    if inserted.contains(key) || self.echo_suppressed() {
                        // A device inserted by this edit already got its stored params; a
                        // value the plugin's own window made is not sent back to it.
                    } else if param == atomik_model::BYPASS_PARAM
                        && containers::is_container(self.doc(), key)
                    {
                        // A container's bypass is its split's `bypass` param: the engine crossfades
                        // and the inside keeps running, so no device or cable comes or goes.
                        let exp = expanded.get_or_insert_with(|| self.doc().expand(&self.registry));
                        self.send_split_params(exp, key);
                    } else if self.doc().resolve(key).is_some_and(|d| {
                        d.inner.is_some() || d.type_id == atomik_model::MACRO_BANK_TYPE
                    }) {
                        // A container's or a bank's macro: one `set_param` per target.
                        let exp = expanded.get_or_insert_with(|| self.doc().expand(&self.registry));
                        self.send_macro_values(exp);
                        // A target with a lane of its own plays that lane with the macro added:
                        // a move of the macro changes the song.
                        if self.doc().bank_shapes_lanes(key) {
                            stale.0 = true;
                        }
                    } else {
                        self.send_param(key, param, *value);
                        // The number of frames of an imported table is made where the map is
                        // made: a new count sends the wavetable synth its map again.
                        if param == "table.frames"
                            && self
                                .doc()
                                .resolve(key)
                                .is_some_and(|d| d.type_id == samples::WAVETABLE)
                        {
                            self.send_samples(key);
                        }
                    }
                }
                SyncOp::TempoChanged(bpm) => {
                    if let Ok(tempo) = Tempo::new(*bpm) {
                        let result = self.sink.set_tempo(tempo);
                        self.engine_result(result);
                    }
                    stale = (true, true);
                }
                SyncOp::ViewChanged => {}
                // A change of the master tune: the engine glides to it at the next boundary.
                SyncOp::TuneChanged(cents) => {
                    let result = self.sink.set_master_tune(*cents, true);
                    self.engine_result(result);
                }
                // Plugin pins, run mode, power or link: power and run mode reach the
                // live instance, a relink makes the engine rebuild.
                SyncOp::PluginChanged { .. } => self.plugins_sync_op(op),
                // A patch (or its undo) replaced a plugin's state: the live instance takes it.
                SyncOp::PluginStateChanged { device } => self.plugin_state_changed(device),
                SyncOp::SongChanged => stale.0 = true,
                // The graph changes (devices leave, a player comes): done live, before the loop and
                // after it.
                SyncOp::FrozenChanged => {}
                // A sampler inserted by this edit already got its map after the insert.
                SyncOp::ZonesChanged(key) => {
                    if !inserted.contains(key) {
                        self.send_samples(key);
                    }
                }
                // A device inserted by this edit already got its slots with its params.
                SyncOp::ModSlotsChanged { device } => {
                    if !inserted.contains(device) {
                        self.send_mod_slots(device);
                    }
                }
                // A sequencer inserted by this edit already got its data after the insert.
                SyncOp::PatternsChanged { device } => {
                    if !inserted.contains(device) {
                        self.send_player_data(device);
                    }
                }
                // A mapping edit: every mapped target, and the params a removed mapping frees.
                SyncOp::MacrosChanged { .. } => {
                    let exp = expanded.get_or_insert_with(|| self.doc().expand(&self.registry));
                    self.send_macro_values(exp);
                    // Automation of a macro lane expands per target: the song follows the mapping.
                    stale.0 = true;
                }
                // The `~split` device's params come from the splits.
                SyncOp::SplitsChanged { container } => {
                    let exp = expanded.get_or_insert_with(|| self.doc().expand(&self.registry));
                    self.send_split_params(exp, container);
                }
                SyncOp::MidiMapsChanged => self.midi_maps_changed(),
                SyncOp::ConsoleChanged => {
                    // A group's level lane plays on its members: new members, a new song.
                    let lanes = self.doc().vca_lanes();
                    if lanes != self.vca_lanes {
                        self.vca_lanes = lanes;
                        stale.0 = true;
                    }
                    if self.topology.compensation() != self.doc().console.compensation
                        || self.topology.align_inputs() != self.doc().console.align_returns
                    {
                        self.submit_routing();
                    }
                    self.push_solo_silence();
                    self.push_vca_feeds();
                }
            }
        }
        // A bank or a target that came or went changes what the macros drive: the targets of a
        // removed bank get their stored values back and those of a restored one the macro's.
        let membership = ops.iter().any(|op| {
            matches!(
                op,
                SyncOp::DeviceAdded(_) | SyncOp::DeviceRemoved(_) | SyncOp::FrozenChanged
            )
        });
        if membership && (!self.macro_sent.is_empty() || !self.doc().macros.assigns.is_empty()) {
            let exp = expanded.get_or_insert_with(|| self.doc().expand(&self.registry));
            self.send_macro_values(exp);
        }
        if let Some(exp) = &expanded {
            self.macro_sent = containers::macro_values(exp);
            self.meter_devices = plugins::metered_with_plugins(exp);
            self.plugin_devices = plugins::plugin_keys(exp);
            self.analysers.set_devices(analysers::analyser_keys(exp));
            self.observed.set_devices(exp);
            self.grain_views.set_devices(exp);
        }
        self.flush_song(&mut stale);
        if frozen_changed {
            let exp = expanded.get_or_insert_with(|| self.doc().expand(&self.registry));
            self.sync_frozen_out(exp);
        }
        self.push_midi_out_ports();
        if self.engine_shape_changed() {
            // The host stream opens the document's channel counts and rate: restart the engine
            // where the transport was.
            self.rebuild_engine_in_place();
            return;
        }
        self.push_monitor_live();
        if let Some(id) = self.piano_clip
            && self.doc().song.clip_or_take(id).is_none()
        {
            self.close_piano_roll();
        }
        if let Some(id) = self.tab_clip
            && self.doc().song.clip_or_take(id).is_none()
        {
            self.close_tab_editor();
        }
        if let Some(device) = self.piano_roll.track()
            && !self
                .doc()
                .song
                .track(device)
                .is_some_and(|t| !t.is_audio() && !t.is_automation_only())
        {
            self.close_piano_roll();
        }
        self.sync_views(clip_only);
    }

    fn flush_song(&mut self, stale: &mut (bool, bool)) {
        if stale.0 {
            self.submit_song(stale.1);
        }
        *stale = (false, false);
    }

    /// Builds, compiles and submits the song; then syncs the engine loop (always when
    /// `tempo_changed`, else only when the song loop differs from what was sent).
    fn submit_song(&mut self, tempo_changed: bool) {
        // ARA renders first: a warp job of an ARA clip reads the buffer the clip plays, and its
        // key carries the buffer's generation.
        self.sync_ara_renders();
        // Warped clips play their rendered buffers: start what is missing, drop what is stale.
        self.sync_warps();
        self.show_warp_calc();
        let live = self.ara_live();
        let ids = &self.ids;
        let input = song_input_live_ara(
            self.document.doc(),
            &self.registry,
            |k| ids.get(k).copied(),
            self.audio.assets(),
            &self.audio.warps,
            &live,
        );
        // The clip launcher's slots join the snapshot; the engine publishes their state in this
        // order.
        let plans = atomik_render::project::launch_input_ara(
            self.document.doc(),
            &self.registry,
            |k| ids.get(k).copied(),
            self.audio.assets(),
            &live,
        );
        let launch_inputs: Vec<_> = plans.iter().map(|p| p.input.clone()).collect();
        let launch_tracks: Vec<_> = plans
            .iter()
            .map(|p| (p.track.clone(), p.input.device))
            .collect();
        let compiled = self.song_compiler.compile(&input);
        // Debug builds prove every incremental compile equal to a full one.
        #[cfg(debug_assertions)]
        match (&compiled, compile_song(&input)) {
            (Ok(a), Ok(b)) => debug_assert!(a.content_eq(&b), "incremental song compile differs"),
            (Err(a), Err(b)) => debug_assert_eq!(*a, b),
            _ => debug_assert!(false, "incremental song compile differs in outcome"),
        }
        match compiled.and_then(|s| s.with_launch(&launch_inputs)) {
            Ok(snapshot) => {
                self.timing = Some(snapshot.timing());
                self.set_launch_tracks(launch_tracks);
                let result = self.sink.submit_song(&input, snapshot);
                self.engine_result(result);
            }
            Err(e) => self.reject(format!("song: {e}")),
        }
        let song = &self.document.doc().song;
        let wanted = (song.loop_range.0, song.loop_range.1, song.loop_enabled);
        if tempo_changed || self.sent_loop != Some(wanted) {
            self.sent_loop = Some(wanted);
            self.send_transport(TransportCommand::SetLoop {
                start: Ticks(wanted.0),
                end: Ticks(wanted.1),
                enabled: wanted.2,
            });
        }
    }

    /// A device that took the place (and key) of `key` has been inserted: the engine devices
    /// set aside for `key` and its inside go now, and what the plugin glue holds for the old
    /// device goes with them, unless the new one is a plugin (its instance is queued by then).
    fn retire_replaced(
        &mut self,
        key: &DeviceKey,
        retiring: &mut BTreeMap<DeviceKey, DeviceInstanceId>,
    ) {
        let prefix = format!("{}/", key.0);
        let old: Vec<DeviceKey> = retiring
            .keys()
            .filter(|k| *k == key || k.0.starts_with(&prefix))
            .cloned()
            .collect();
        let new_is_plugin = self.doc().resolve(key).is_some_and(|d| d.plugin.is_some());
        if new_is_plugin {
            self.close_plugin_window(key);
        } else {
            self.plugins_device_removed(key);
        }
        for flat in old {
            if let Some(id) = retiring.remove(&flat) {
                let result = self.sink.remove_device(id);
                self.engine_result(result);
            }
        }
    }

    /// Creates the flat device `device` and hands it to the sink (which prepares it off the RT
    /// thread) with its stored params (macro values applied), under the next id. The container
    /// itself has no engine device: only the expansion's devices come here.
    fn insert_flat(&mut self, device: &ExpandedDevice) {
        // A plugin device is inserted as its stand-in (or, after an engine restart, as the live
        // device of its parked instance); the instance itself is created by a later frame.
        let plugin_device = match &device.plugin {
            Some(pd) => self.plugin_device_for_insert(device, pd),
            None => None,
        };
        let Some(factory) = self.registry.get(&device.type_id) else {
            let message = format!("unknown device type `{}`", device.type_id);
            self.reject(message);
            return;
        };
        let desc = plugin_device
            .as_ref()
            .map_or(factory.descriptor, |(_, d)| *d);
        let params: Vec<(ParamId, f32)> = device
            .params
            .iter()
            .filter_map(|(k, v)| desc.param_by_key(k).map(|p| (p.id, *v)))
            .collect();
        if device.type_id == atomik_model::SPLIT_TYPE {
            let sent = self.full_split_params(&device.params);
            self.split_sent.insert(device.key.clone(), sent);
        }
        let instance = match plugin_device {
            Some((device, _)) => device,
            None => match self.registry.create(&device.type_id) {
                Some(instance) => instance,
                None => {
                    let message = format!("unknown device type `{}`", device.type_id);
                    self.reject(message);
                    return;
                }
            },
        };
        let id = DeviceInstanceId(self.next_id);
        self.next_id += 1;
        self.ids.insert(device.key.clone(), id);
        let result = self.sink.insert_device(id, instance, &params);
        self.engine_result(result);
        // Insert, then samples, then pattern data: the engine applies them in queue order.
        self.send_samples_after_insert(&device.key);
        self.send_player_data(&device.key);
    }

    fn send_param(&mut self, key: &DeviceKey, param: &str, value: f32) {
        let Some(id) = self.ids.get(key).copied() else {
            return;
        };
        let Some(pid) = containers::type_of(self.doc(), key)
            .and_then(|t| self.registry.get(&t))
            .and_then(|f| f.descriptor.param_by_key(param))
            .map(|p| p.id)
        else {
            return;
        };
        let result = self.sink.set_param(id, pid, value);
        self.engine_result(result);
    }

    /// Sends a device the structure of its modulation slots (`SyncOp::ModSlotsChanged`): the
    /// source, target and via params of every slot, so a slot that was removed goes quiet. The
    /// amounts travel as ordinary params.
    fn send_mod_slots(&mut self, key: &DeviceKey) {
        let Some(mods) = self.doc().resolve(key).map(|d| d.mods.clone()) else {
            return;
        };
        for (param, value) in atomik_model::engine_params(&mods, true) {
            self.send_param(key, &param, value);
        }
    }

    /// Pushes [`RackDoc::solo_silence`] into every console strip's (channel's or bus's)
    /// `internal.solo_silence` param, through the engine only (never a model command: the
    /// param is not stored, saved or undoable).
    fn push_solo_silence(&mut self) {
        let silence = self.doc().solo_silence(&self.registry);
        for (key, silent) in silence {
            let Some(type_id) = self.doc().device(&key).map(|d| d.type_id.clone()) else {
                continue;
            };
            let Some(pid) = self
                .registry
                .get(&type_id)
                .and_then(|f| f.descriptor.param_by_key(SOLO_SILENCE_PARAM))
                .map(|p| p.id)
            else {
                continue;
            };
            if let Some(id) = self.ids.get(&key).copied() {
                let value = if silent { 1.0 } else { 0.0 };
                let result = self.sink.set_param(id, pid, value);
                self.engine_result(result);
            }
        }
    }

    /// Pushes [`RackDoc::vca_feeds`] into the strips' `internal.vca_db`, `internal.vca_mute` and
    /// `internal.vca_solo` params, through the engine only (like `internal.solo_silence`: never a
    /// model command, not stored, saved or undoable). Only what changed since the last push is
    /// sent, so a fader drag costs one param.
    fn push_vca_feeds(&mut self) {
        for (key, feed) in self.doc().vca_feeds() {
            let sent = self.vca_sent.get(&key).copied().unwrap_or(VcaFeed::NONE);
            if sent == feed {
                continue;
            }
            let Some(id) = self.ids.get(&key).copied() else {
                continue;
            };
            let Some(type_id) = self.doc().device(&key).map(|d| d.type_id.clone()) else {
                continue;
            };
            let changes = [
                (
                    VCA_DB_PARAM,
                    feed.db,
                    sent.db.to_bits() != feed.db.to_bits(),
                ),
                (
                    VCA_MUTE_PARAM,
                    f32::from(u8::from(feed.mute)),
                    sent.mute != feed.mute,
                ),
                (
                    VCA_SOLO_PARAM,
                    f32::from(u8::from(feed.solo)),
                    sent.solo != feed.solo,
                ),
            ];
            for (param, value, changed) in changes {
                if !changed {
                    continue;
                }
                let Some(pid) = self
                    .registry
                    .get(&type_id)
                    .and_then(|f| f.descriptor.param_by_key(param))
                    .map(|p| p.id)
                else {
                    continue;
                };
                let result = self.sink.set_param(id, pid, value);
                self.engine_result(result);
            }
            if feed.is_none() {
                self.vca_sent.remove(&key);
            } else {
                self.vca_sent.insert(key, feed);
            }
        }
    }

    /// Rebuilds the topology from the document (nodes in rack order, cables in canonical
    /// order) and submits its routing.
    ///
    /// The topology also gets the console's compensation switch, a meter on every
    /// console strip's outputs ([`CHANNEL_METER_SOCKETS`], [`MASTER_METER_SOCKETS`]) and the
    /// engine's current device latencies ([`EngineSink::fill_latencies`]); the compiled PDC
    /// report feeds the console view's latency readouts and warning.
    fn submit_routing(&mut self) {
        let expanded = self.doc().expand(&self.registry);
        self.submit_routing_with(&expanded);
    }

    /// [`Self::submit_routing`] for the expansion of the current document (the engine graph is
    /// the flat rack).
    fn submit_routing_with(&mut self, expanded: &ExpandedRack) {
        let epoch = self.sink.latency_epoch();
        let doc = self.document.doc();
        let config = engine_config(doc);
        let mut topology = Topology::new(&config);
        topology.set_compensation(doc.console.compensation);
        topology.set_align_inputs(doc.console.align_returns);
        let mut problems = Vec::new();
        for device in &expanded.devices {
            // A frozen device may still be in the engine (a freeze applied live removes it after
            // this routing): the routing leaves it out, and the engine accepts its removal.
            if device.frozen {
                continue;
            }
            let (Some(id), Some(f)) = (
                self.ids.get(&device.key),
                self.registry.get(&device.type_id),
            ) else {
                continue;
            };
            if let Err(e) = topology.add_node(*id, f.descriptor) {
                problems.push(format!("{}: {e}", device.key));
            }
        }
        for cable in &expanded.cables {
            let ends = (
                self.endpoint(&topology, &cable.from),
                self.endpoint(&topology, &cable.to),
            );
            let result = match ends {
                (Some(from), Some(to)) => topology.connect(from, to),
                _ => Err(GraphError::UnknownSocket),
            };
            if let Err(e) = result {
                problems.push(format!("{} -> {}: {e}", cable.from, cable.to));
            }
        }
        for (head, members) in &expanded.park_groups {
            if let Some(head) = self.ids.get(head) {
                let members = members
                    .iter()
                    .filter_map(|m| self.ids.get(m).copied())
                    .collect();
                topology.set_park_group(*head, members);
            }
        }
        let console = &doc.console;
        let strips = console
            .channels
            .iter()
            .map(|c| (&c.channel, CHANNEL_TYPE, CHANNEL_METER_SOCKETS))
            .chain(
                console
                    .buses
                    .iter()
                    .map(|b| (&b.bus, BUS_TYPE, CHANNEL_METER_SOCKETS)),
            )
            .chain(
                console
                    .master
                    .iter()
                    .map(|m| (m, MASTER_TYPE, MASTER_METER_SOCKETS)),
            );
        let mut meter_points = Vec::new();
        for (key, type_id, sockets) in strips {
            let is_type = doc.device(key).is_some_and(|d| d.type_id == type_id);
            let ends = sockets.map(|s| {
                self.endpoint(
                    &topology,
                    &SocketRef {
                        device: key.clone(),
                        socket: s.to_string(),
                    },
                )
            });
            if let (true, [Some(l), Some(r), Some(g)]) = (is_type, ends) {
                for e in [l, r, g] {
                    // Outputs of a node of the topology: always accepted.
                    let _ = topology.add_meter(e);
                }
                meter_points.push((key.clone(), [l, r, g]));
            }
        }
        // The Audio I/O sockets' meters (read-only; they never touch a sample).
        let mut io_meters = self.plan_io_meters(&mut topology, expanded, &meter_points);
        let cv_taps = self.plan_cv_taps(&mut topology, expanded, &meter_points, &mut io_meters);
        self.sink.fill_latencies(&mut topology);
        let compiled = topology.compile();
        self.topology = topology;
        self.meter_points = meter_points;
        // The kept readings follow the old points: drop them (a frame reads them again).
        self.frame_readings.clear();
        self.readings_fresh = false;
        self.io_meters = io_meters;
        self.cv_taps = cv_taps;
        self.latency_epoch = epoch;
        for p in problems {
            self.reject(format!("engine routing: {p}"));
        }
        match compiled {
            Ok(plan) => {
                self.show_pdc(plan.pdc_report());
                self.show_early_cables(expanded, plan.pdc_report());
                let result = self.sink.submit_routing(plan);
                self.engine_result(result);
            }
            Err(e) => self.reject(format!("engine routing: {e}")),
        }
    }

    /// Latency readouts and the limit warning from a compiled routing. A channel's readout is
    /// its output latency (`out_l` in the report: the latency of everything up to and
    /// including the channel, inserts and `latency.adjust` included), so the largest readout
    /// is the path latency the other channels are delayed to; the readout does not change
    /// when compensation is switched off.
    fn show_pdc(&mut self, report: &PdcReport) {
        let latency_of = |e: Endpoint| {
            report
                .latencies
                .iter()
                .find(|(x, _)| *x == e)
                .map(|(_, l)| *l)
        };
        let console = &self.document.doc().console;
        let channels: Vec<&DeviceKey> = console
            .channels
            .iter()
            .map(|c| &c.channel)
            .chain(console.buses.iter().map(|b| &b.bus))
            .collect();
        self.readouts = self
            .meter_points
            .iter()
            .filter(|(k, _)| channels.contains(&k))
            .map(|(k, ends)| (k.clone(), latency_of(ends[0]).unwrap_or(0)))
            .collect();
        self.output_latency = report.output_latency;
        self.pdc_limit = report.limit_exceeded;
        self.pdc_misaligned = (
            report.misaligned.len(),
            report.misaligned.iter().map(|m| m.2).max().unwrap_or(0),
        );
        self.console.set_latency_readouts(&self.readouts);
        self.console.set_total_latency(report.output_latency);
        self.console.set_pdc_warning(self.pdc_limit);
    }

    /// Tells the rack view which cables arrive early (the engine's report of the audio cables
    /// that reach a device ahead of a sibling and are not delayed to match), mapped back from
    /// the flat cable of the expansion to the cable of the view that shows it. A cable that
    /// has no counterpart in one view (a splice through a container) gets no dot.
    fn show_early_cables(&mut self, expanded: &ExpandedRack, report: &PdcReport) {
        let rate = f64::from(self.document.doc().sample_rate);
        let mut early = Vec::new();
        if !report.misaligned.is_empty() {
            for cable in &expanded.cables {
                let (Some(from), Some(to)) = (
                    self.endpoint(&self.topology, &cable.from),
                    self.endpoint(&self.topology, &cable.to),
                ) else {
                    continue;
                };
                let Some(m) = report
                    .misaligned
                    .iter()
                    .find(|(f, t, _)| *f == from && *t == to)
                else {
                    continue;
                };
                if let Some((scope, view_cable)) = atomik_model::scoped_cable(cable) {
                    early.push((scope, view_cable, m.2, rate));
                }
            }
        }
        self.view.set_early_cables(early);
    }

    /// Per-channel latency readouts of the current routing, in console order (frames).
    pub fn latency_readouts(&self) -> &[(DeviceKey, u32)] {
        &self.readouts
    }

    /// True when the current routing had to switch compensation off because a delay would
    /// exceed [`MAX_COMPENSATION_SECONDS`].
    pub fn pdc_limit_exceeded(&self) -> bool {
        self.pdc_limit
    }

    /// The alert for the status bar while compensation is disabled by the limit, or while some
    /// cables reach a device out of step with their siblings and return alignment is off.
    pub fn pdc_alert(&self) -> Option<String> {
        if self.pdc_limit {
            return Some(format!(
                "delay compensation off: a delay would exceed {MAX_COMPENSATION_SECONDS:.0} s"
            ));
        }
        let (count, frames) = self.pdc_misaligned;
        (count > 0).then(|| {
            let cables = if count == 1 { "cable" } else { "cables" };
            format!("{count} {cables} out of step by up to {frames} frames (Mixer > Align Returns)")
        })
    }

    /// This frame's meter values per console strip (channels in console order, then the
    /// master), read lock-free from the engine; see [`channel_meters`].
    pub fn console_meter_readings(&self) -> Vec<(DeviceKey, ChannelMeters)> {
        self.console_readings_with(&[])
    }

    /// The values the device `key` publishes for the UI (gain reduction, loudness, band
    /// energies...) into `out`, as `(count, publish sequence)`; `None` for an unknown device,
    /// one that publishes nothing, or while no engine runs. Poll once per frame; lock-free.
    pub fn device_meter_values(&self, key: &DeviceKey, out: &mut [f32]) -> Option<(usize, u64)> {
        let id = *self.ids.get(key)?;
        self.sink.read_device_meter_values(id, out)
    }

    /// Feeds the console view this frame's meters, then the monotonic time in seconds (call
    /// once per frame while the console shows, or the rack shows a mix channel panel); the rack's
    /// mix channel panels get the same peaks. The readings are kept for
    /// [`Self::feed_rec_input`], which feeds the track headers from the same read.
    pub fn update_console_meters(&mut self, now_seconds: f64) {
        // The endpoints read earlier this frame (a read resets the peak); the cache stays for
        // the CV feed and is cleared by the next frame's read.
        let shared = std::mem::take(&mut self.io_meters.shared);
        let mut readings = std::mem::take(&mut self.frame_readings);
        self.console_readings_into(&shared, &mut readings);
        self.io_meters.shared = shared;
        self.console.set_meters_of(
            self.meter_points
                .iter()
                .map(|(key, _)| key)
                .zip(readings.iter().copied()),
        );
        self.console.set_frame_time(now_seconds);
        // The mix channel panels of the rack show the same peaks as the console strips.
        for (key, _) in &self.meter_points {
            if let Some(m) = self.console.meter(key) {
                let peaks = [m.peak[0].level_db, m.peak[1].level_db];
                self.view.set_mix_meters(key, peaks);
            }
        }
        self.frame_readings = readings;
        self.readings_fresh = true;
    }

    /// The console view.
    pub fn console(&self) -> &ConsoleView {
        &self.console
    }

    /// Whether the last console click asks for the rack to take the focus (a plain click that
    /// selected one strip); reading it clears it.
    pub fn take_rack_focus_request(&mut self) -> bool {
        std::mem::take(&mut self.rack_focus_request)
    }

    /// The console view, mutably (bounds, scale, focus).
    pub fn console_mut(&mut self) -> &mut ConsoleView {
        &mut self.console
    }

    fn endpoint(&self, topology: &Topology, socket: &SocketRef) -> Option<Endpoint> {
        let device = if socket.device.as_str() == INTERFACE_KEY {
            Graph::INTERFACE
        } else {
            *self.ids.get(&socket.device)?
        };
        let id = topology
            .descriptor(device)?
            .socket_by_key(&socket.socket)?
            .id;
        Some(Endpoint { device, socket: id })
    }

    fn engine_result(&mut self, result: Result<(), EngineError>) {
        if let Err(e) = result {
            self.reject(format!("engine: {e}"));
        }
    }

    /// Shows an error in the view (until the next click) in the red style and records it as the
    /// last rejection. A message that is news, not a refusal, goes through [`Self::inform`].
    pub fn report(&mut self, message: impl Into<String>) {
        self.reject(message.into());
    }

    /// Tells the user something that went well ("Created Reverb on insert 1 of Mono Bass"): the
    /// view shows it until the next click in a neutral style, not in the error colours. It is
    /// recorded as the last message like an error is ([`Self::last_rejection`]).
    pub fn inform(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.view.notify_info(message.clone());
        self.console.notify_info(message.clone());
        self.rejection = Some(message);
        self.rejection_is_info = true;
    }

    /// Whether the last message ([`Self::last_rejection`]) was news ([`Self::inform`]) rather
    /// than an error.
    pub fn last_message_is_info(&self) -> bool {
        self.rejection.is_some() && self.rejection_is_info
    }

    /// Tells the user, once per gesture, that locked strips were left out of an edit.
    pub(super) fn report_locked(&mut self, strips: &[DeviceKey]) {
        let Some(first) = strips.first() else {
            return;
        };
        let name = self
            .doc()
            .device(first)
            .map_or_else(|| first.0.clone(), |d| d.name.clone());
        self.note_locked(format!("Channel {name} is locked"));
    }

    fn note_locked(&mut self, message: String) {
        if self.lock_notice.as_ref() == Some(&message) {
            return;
        }
        self.lock_notice = Some(message.clone());
        self.reject(message);
    }

    fn reject(&mut self, message: String) {
        self.view.notify_rejected(message.clone());
        // The console shows it too: it may be maximised over the rack.
        self.console.notify_rejected(message.clone());
        self.rejection = Some(message);
        self.rejection_is_info = false;
    }

    // ------------------------------------------------------------------ output buses

    /// The console strips "Route to new output bus" acts on. With the console focused it is the
    /// console's selection (when it has one); otherwise the rack's selection, where a channel or
    /// bus device stands for itself and an instrument for its channel.
    pub fn strips_to_route(&self, console_focus: bool) -> Vec<DeviceKey> {
        if console_focus {
            let selected = self.console.selected_strips();
            if !selected.is_empty() {
                return selected;
            }
        }
        let console = &self.doc().console;
        let mut strips: Vec<DeviceKey> = Vec::new();
        for key in self.view.selection() {
            let strip =
                if console.channel_index(&key).is_some() || console.bus_index(&key).is_some() {
                    Some(key)
                } else {
                    console.channel_of(&key).map(|c| c.channel.clone())
                };
            if let Some(strip) = strip
                && !strips.contains(&strip)
            {
                strips.push(strip);
            }
        }
        strips
    }

    /// Ctrl/Cmd+G: creates a bus named `Bus n` and routes the selected channels (and buses) to
    /// it, in one undo step; the new bus is then selected in the console. False, with a message,
    /// when nothing is selected or the model refuses.
    pub fn route_selection_to_new_bus(&mut self, console_focus: bool) -> bool {
        let strips = self.strips_to_route(console_focus);
        if strips.is_empty() {
            self.reject("Select one or more channels to route to a new output bus".into());
            return false;
        }
        let bus = atomik_model::console::new_bus_key(self.doc());
        let name = self.doc().console.default_bus_name();
        let command =
            Command::Console(atomik_model::ConsoleCommand::RouteToNewBus { strips, name });
        if self.apply_command(command).is_err() {
            return false;
        }
        self.console.set_selected_strips(&[bus]);
        self.after_view_change();
        true
    }

    // ------------------------------------------------------------------ VCA groups

    /// The console strips the VCA commands act on, by what has the focus: the console's selection
    /// (when it has one), the arrangement's selected tracks (each as its console channel, a
    /// selected folder standing for its tracks), else the rack's selection as for
    /// [`Self::strips_to_route`].
    pub fn strips_for_vca(&self, pane: Pane) -> Vec<DeviceKey> {
        if pane == Pane::Arrangement {
            let console = &self.doc().console;
            let mut strips: Vec<DeviceKey> = Vec::new();
            for track in self.arrangement().selected_tracks() {
                if let Some(c) = console.channel_of(&track)
                    && !strips.contains(&c.channel)
                {
                    strips.push(c.channel.clone());
                }
            }
            if !strips.is_empty() {
                return strips;
            }
        }
        self.strips_to_route(pane == Pane::Console)
    }

    /// What the Mixer menu's VCA items can do with the selection `pane` has.
    pub fn vca_menu(&self, pane: Pane) -> crate::commands::VcaMenu {
        let strips = self.strips_for_vca(pane);
        let console = &self.doc().console;
        crate::commands::VcaMenu {
            can_create: !strips.is_empty(),
            can_add: !strips.is_empty() && !console.vcas.is_empty(),
            can_remove: strips.iter().any(|s| console.vca_of(s).is_some()),
            can_delete: !console.vcas.is_empty(),
            can_route: console.vcas.iter().any(|v| !v.members.is_empty()),
            can_unroute: console.vcas.iter().any(|v| v.bus.is_some()),
            can_nest: console.vcas.len() >= 2,
            can_unnest: console.vcas.iter().any(|v| v.parent.is_some()),
            can_folder: self.followable_folder(pane).is_some(),
            can_route_folder: self.routable_folder(pane).is_some(),
            can_unroute_folder: self
                .routable_folder(pane)
                .is_some_and(|f| console.folder_route(f).is_some()),
        }
    }

    /// The track folder Create VCA from Folder works on: the folder selected in the arrangement
    /// when no group follows it and one of its tracks has a console channel.
    fn followable_folder(&self, pane: Pane) -> Option<u32> {
        if pane != Pane::Arrangement {
            return None;
        }
        let folder = self.arrangement().selected_group()?;
        let doc = self.doc();
        let free = doc.console.vcas.iter().all(|v| v.follows != Some(folder));
        (free && !doc.folder_strips(folder).is_empty()).then_some(folder)
    }

    /// The track folder the folder routing commands work on: in the arrangement, the folder
    /// selected there; in the console, the innermost folder that holds the tracks of every
    /// selected channel strip. Either way one of its tracks must have a console channel.
    fn routable_folder(&self, pane: Pane) -> Option<u32> {
        let folder = match pane {
            Pane::Arrangement => self.arrangement().selected_group()?,
            Pane::Console => self.console_selection_folder()?,
            _ => return None,
        };
        (!self.doc().folder_route_strips(folder).is_empty()).then_some(folder)
    }

    /// The innermost track folder that holds the track of every selected console channel, none
    /// when the selection is empty, holds a strip that is no channel with a track, or the
    /// tracks share no folder.
    fn console_selection_folder(&self) -> Option<u32> {
        let doc = self.doc();
        let strips = self.strips_to_route(true);
        let mut tracks = Vec::new();
        for strip in &strips {
            let i = doc.console.channel_index(strip)?;
            let source = doc.console.channels[i].source.clone()?;
            doc.song.track(&source)?;
            tracks.push(source);
        }
        let leaf = doc.song.track_group(tracks.first()?);
        doc.song.org.chain(leaf).into_iter().rev().find(|f| {
            let inside = doc.song.group_tracks(*f);
            tracks.iter().all(|t| {
                inside
                    .iter()
                    .any(|i| doc.song.tracks.get(*i).is_some_and(|x| x.device == *t))
            })
        })
    }

    /// Mixer > Route Folder to New Bus (`bus` none: a bus called `<folder name> Bus`, numbered
    /// when that name is taken) or to the bus at place `bus` of the console (from 1), in one undo step.
    /// False, with a message, when no folder is selected, there is no such bus or the model
    /// refuses.
    pub fn route_folder(&mut self, pane: Pane, bus: Option<u32>) -> bool {
        let Some(folder) = self.routable_folder(pane) else {
            self.reject("Select a track folder (with a track that has a channel) to route".into());
            return false;
        };
        let doc = self.doc();
        let command = match bus {
            None => atomik_model::ConsoleCommand::RouteFolderToNewBus {
                folder,
                name: doc.folder_bus_name(folder),
            },
            Some(n) => {
                let Some(target) = doc.console.buses.get(n as usize - 1) else {
                    self.reject(format!("There is no bus number {n}"));
                    return false;
                };
                atomik_model::ConsoleCommand::RouteFolderToBus {
                    folder,
                    bus: target.bus.clone(),
                }
            }
        };
        self.apply_command(Command::Console(command)).is_ok()
    }

    /// Mixer > Stop Routing Folder: the channels of the selected folder go back to the master,
    /// and the bus Route Folder made goes when nothing else uses it.
    /// False, with a message, when no folder is selected or it is not routed.
    pub fn unroute_folder(&mut self, pane: Pane) -> bool {
        let routed = self
            .routable_folder(pane)
            .filter(|f| self.doc().console.folder_route(*f).is_some());
        let Some(folder) = routed else {
            self.reject("Select a track folder that plays into a bus".into());
            return false;
        };
        let command = Command::Console(atomik_model::ConsoleCommand::UnrouteFolder { folder });
        self.apply_command(command).is_ok()
    }

    /// Mixer > Create VCA from Folder: a group named after the selected folder (or `VCA n` when
    /// that name is taken) that follows the folder, in one undo step. False, with a message, when
    /// no folder is selected or the model refuses.
    pub fn create_vca_for_folder(&mut self, pane: Pane) -> bool {
        let Some(folder) = self.followable_folder(pane) else {
            self.reject(
                "Select a track folder (with no VCA following it) to make a VCA from".into(),
            );
            return false;
        };
        let doc = self.doc();
        let named = doc.song.org.group(folder).map(|g| g.name.clone());
        let name = named
            .filter(|n| doc.console.vca_by_name(n).is_none())
            .unwrap_or_else(|| doc.console.default_vca_name());
        let command =
            Command::Console(atomik_model::ConsoleCommand::CreateVcaForFolder { folder, name });
        self.apply_command(command).is_ok()
    }

    /// Mixer > Create VCA from Selection: a group named `VCA n` over the selected strips (they
    /// leave the groups they were in), in one undo step. False, with a message, when nothing is
    /// selected or the model refuses.
    pub fn create_vca_from_selection(&mut self, pane: Pane) -> bool {
        let members = self.strips_for_vca(pane);
        if members.is_empty() {
            self.reject("Select one or more channels or tracks to make a VCA from".into());
            return false;
        }
        let name = self.doc().console.default_vca_name();
        let command = Command::Console(atomik_model::ConsoleCommand::CreateVca {
            name,
            members: members.clone(),
        });
        if self.apply_command(command).is_err() {
            return false;
        }
        self.console.set_selected_strips(&members);
        self.after_view_change();
        true
    }

    /// Mixer > Add to VCA: the selected strips join group `vca`, or the last group when none is
    /// named, in one undo step. False, with a message, when there is nothing to add or no group.
    pub fn add_selection_to_vca(&mut self, pane: Pane, vca: Option<u32>) -> bool {
        let strips = self.strips_for_vca(pane);
        if strips.is_empty() {
            self.reject("Select one or more channels or tracks to add to a VCA".into());
            return false;
        }
        let Some(id) = vca.or_else(|| self.doc().console.vcas.last().map(|v| v.id)) else {
            self.reject("There is no VCA group yet: use Create VCA from Selection".into());
            return false;
        };
        let command = Command::Console(atomik_model::ConsoleCommand::AssignToVca {
            vca: Some(id),
            strips,
        });
        self.apply_command(command).is_ok()
    }

    /// Mixer > Remove from VCA: the selected strips leave their groups, in one undo step.
    pub fn remove_selection_from_vca(&mut self, pane: Pane) -> bool {
        let strips = self.strips_for_vca(pane);
        if strips.is_empty() {
            self.reject("Select one or more channels or tracks to take out of their VCAs".into());
            return false;
        }
        let command =
            Command::Console(atomik_model::ConsoleCommand::AssignToVca { vca: None, strips });
        self.apply_command(command).is_ok()
    }

    /// Mixer > Delete VCA: group `vca`, or else the groups the selected strips are in (each one
    /// undo step; the members keep their faders). False, with a message, when no group matches.
    pub fn delete_vca(&mut self, pane: Pane, vca: Option<u32>) -> bool {
        let ids = self.vca_ids(pane, vca);
        if ids.is_empty() {
            self.reject("Select a channel in a VCA group to delete it".into());
            return false;
        }
        ids.into_iter().all(|id| {
            self.apply_command(Command::Console(atomik_model::ConsoleCommand::DeleteVca {
                vca: id,
            }))
            .is_ok()
        })
    }

    /// The groups a group command works on: `vca` when it is named, else the groups the selected
    /// strips are in.
    fn vca_ids(&self, pane: Pane, vca: Option<u32>) -> Vec<u32> {
        if let Some(id) = vca {
            return vec![id];
        }
        let console = &self.doc().console;
        let mut ids: Vec<u32> = Vec::new();
        for s in self.strips_for_vca(pane) {
            if let Some(g) = console.vca_of(&s)
                && !ids.contains(&g.id)
            {
                ids.push(g.id);
            }
        }
        ids
    }

    /// Mixer > Route Group to New Bus: each group `vca` names (else the groups the selected strips
    /// are in) plays into a new bus named after the group (`Bus n` when that name is taken), one
    /// undo step each. False, with a message, when no group matches or the model refuses.
    pub fn route_vca(&mut self, pane: Pane, vca: Option<u32>) -> bool {
        let ids = self.vca_ids(pane, vca);
        if ids.is_empty() {
            self.reject("Select a channel in a VCA group to route it to a bus".into());
            return false;
        }
        ids.into_iter().all(|id| {
            let console = &self.doc().console;
            let Some(group) = console.vca(id) else {
                self.reject(format!("There is no VCA group {id}"));
                return false;
            };
            let name = if console.bus_by_name(&group.name).is_none() {
                group.name.clone()
            } else {
                console.default_bus_name()
            };
            self.apply_command(Command::Console(
                atomik_model::ConsoleCommand::RouteVcaToNewBus { vca: id, name },
            ))
            .is_ok()
        })
    }

    /// Mixer > Stop Routing Group: the members of each group `vca` names (else of the groups the
    /// selected strips are in) go back to the master. False, with a message, when no group that
    /// plays into a bus matches.
    pub fn unroute_vca(&mut self, pane: Pane, vca: Option<u32>) -> bool {
        let console = &self.doc().console;
        let ids: Vec<u32> = self
            .vca_ids(pane, vca)
            .into_iter()
            .filter(|id| console.vca(*id).is_some_and(|g| g.bus.is_some()))
            .collect();
        if ids.is_empty() {
            self.reject("Select a channel in a VCA group that plays into a bus".into());
            return false;
        }
        ids.into_iter().all(|id| {
            self.apply_command(Command::Console(atomik_model::ConsoleCommand::UnrouteVca {
                vca: id,
            }))
            .is_ok()
        })
    }

    /// Mixer > Nest Group in Group: each group the selected strips are in goes inside the group
    /// `parent` (else the last group), one undo step each. A group that is the parent itself is
    /// skipped. False, with a message, when no group can be nested or the model refuses.
    pub fn nest_vca(&mut self, pane: Pane, parent: Option<u32>) -> bool {
        let Some(parent) = parent.or_else(|| self.doc().console.vcas.last().map(|v| v.id)) else {
            self.reject("There is no VCA group yet: use Create VCA from Selection".into());
            return false;
        };
        let ids: Vec<u32> = self
            .vca_ids(pane, None)
            .into_iter()
            .filter(|id| *id != parent)
            .collect();
        if ids.is_empty() {
            self.reject(
                "Select a channel in another VCA group to put that group inside this one".into(),
            );
            return false;
        }
        ids.into_iter().all(|id| {
            self.apply_command(Command::Console(
                atomik_model::ConsoleCommand::SetVcaParent {
                    vca: id,
                    parent: Some(parent),
                },
            ))
            .is_ok()
        })
    }

    /// Mixer > Take Group Out of Group: group `vca` (else the groups the selected strips are in)
    /// goes back to the top, one undo step each. False, with a message, when none is inside a group.
    pub fn unnest_vca(&mut self, pane: Pane, vca: Option<u32>) -> bool {
        let console = &self.doc().console;
        let ids: Vec<u32> = self
            .vca_ids(pane, vca)
            .into_iter()
            .filter(|id| console.vca(*id).is_some_and(|g| g.parent.is_some()))
            .collect();
        if ids.is_empty() {
            self.reject("Select a channel in a VCA group that is inside another group".into());
            return false;
        }
        ids.into_iter().all(|id| {
            self.apply_command(Command::Console(
                atomik_model::ConsoleCommand::SetVcaParent {
                    vca: id,
                    parent: None,
                },
            ))
            .is_ok()
        })
    }

    // ------------------------------------------------------------------ channel strip upgrades

    /// What the Mixer menu's polarity and insert bypass items can do with the selection `pane`
    /// has.
    pub fn strip_menu(&self, pane: Pane) -> crate::commands::StripMenu {
        let strips = self.strips_for_vca(pane);
        let settings = self.settings_strips(pane);
        let doc = self.doc();
        crate::commands::StripMenu {
            can_polarity: !strips.is_empty(),
            can_bypass: strips
                .iter()
                .any(|s| atomik_model::inserts_bypassed(doc, &self.registry, s).is_some()),
            can_copy_settings: !settings.is_empty(),
            can_paste_settings: !settings.is_empty() && self.has_copied_settings(),
            can_reset: !settings.is_empty(),
            can_clear_inserts: settings
                .iter()
                .any(|s| !atomik_model::insert_chain(doc, &self.registry, s).is_empty()),
            can_sort: self.strips_to_sort(pane).len() >= 2,
            meter_mode: self.console.meter_mode(),
        }
    }

    /// Mixer > Toggle Polarity: the selected strips' `input.phase`, in one undo step: all
    /// inverted switch back to normal, otherwise every strip is inverted. False, with a message,
    /// when nothing is selected.
    pub fn toggle_polarity(&mut self, pane: Pane) -> bool {
        let strips = self.strips_for_vca(pane);
        if strips.is_empty() {
            self.reject("Select one or more channels or tracks to flip the polarity of".into());
            return false;
        }
        let inverted = |core: &Self, s: &DeviceKey| {
            core.doc()
                .device(s)
                .and_then(|d| d.params.get("input.phase"))
                .is_some_and(|v| *v >= 0.5)
        };
        let all = strips.iter().all(|s| inverted(self, s));
        let commands: Vec<Command> = strips
            .iter()
            .filter(|s| inverted(self, s) == all)
            .map(|s| Command::SetParam {
                key: s.clone(),
                param: "input.phase".into(),
                value: if all { 0.0 } else { 1.0 },
                merge: None,
            })
            .collect();
        self.apply_batch(commands)
    }

    /// Mixer > Bypass All Inserts: the insert effects of the selected strips and their dynamics
    /// and EQ sections that are in use, in one undo step: when every one that can be bypassed
    /// already is, they switch back in, otherwise all are bypassed. Each effect keeps its delay
    /// compensation, and so does a compressor with look-ahead. False, with a message, when
    /// nothing is selected or the strips have nothing to bypass.
    pub fn bypass_all_inserts(&mut self, pane: Pane) -> bool {
        let strips = self.strips_for_vca(pane);
        if strips.is_empty() {
            self.reject("Select one or more channels or tracks to bypass the inserts of".into());
            return false;
        }
        let doc = self.doc();
        let states: Vec<bool> = strips
            .iter()
            .filter_map(|s| atomik_model::inserts_bypassed(doc, &self.registry, s))
            .collect();
        if states.is_empty() {
            self.reject(
                "The selected strips have no insert effects, dynamics or EQ to bypass".into(),
            );
            return false;
        }
        let bypass = !states.iter().all(|on| *on);
        let commands: Vec<Command> = strips
            .iter()
            .flat_map(|s| atomik_model::bypass_inserts_commands(doc, &self.registry, s, bypass))
            .collect();
        self.apply_batch(commands)
    }

    /// Applies `commands` as one undo step (a single command as itself); true when the step
    /// was made or there was nothing to change.
    fn apply_batch(&mut self, mut commands: Vec<Command>) -> bool {
        match commands.len() {
            0 => true,
            1 => self.apply_command(commands.remove(0)).is_ok(),
            _ => self.apply_command(Command::Batch(commands)).is_ok(),
        }
    }

    // ------------------------------------------------------------------ live notes

    /// The notes input in the engine that takes the notes sent to device `key`: for a device
    /// with a track, where the track's notes enter (the top of its player stack), else, or when
    /// that cannot take notes, its own.
    fn target_of(&self, key: &DeviceKey) -> Option<Target> {
        let entry = containers::entry_of(self.doc(), key);
        [entry, key].into_iter().find_map(|k| self.own_target_of(k))
    }

    /// The engine id of the instrument of `track` when it records Direct (its flag is on and a
    /// player stack sits above the instrument), else `None`.
    pub(crate) fn direct_instrument(
        &self,
        track: &atomik_model::Track,
    ) -> Option<DeviceInstanceId> {
        if !track.direct_record || self.doc().notes_entry(track) == &track.device {
            return None;
        }
        self.own_target_of(&track.device).map(|(id, _)| id)
    }

    /// The notes input of device `key` in the engine, if it has one.
    fn own_target_of(&self, key: &DeviceKey) -> Option<Target> {
        // A container's notes go through its `~split` device.
        let (flat, type_id) = containers::notes_device(self.doc(), key)?;
        let socket = notes_input(self.registry.get(&type_id)?.descriptor)?;
        Some((*self.ids.get(&flat)?, socket))
    }

    /// Where live MIDI notes go. In Separated master keyboard mode: the track chosen with its
    /// header arrow, while it has a notes input. Otherwise, with record-armed tracks: the
    /// selected device (or the container it is inside) if it is armed, else the track selected
    /// in the arrangement if it is armed, else the first armed track's device (an armed track
    /// receives the keyboard). Otherwise the selected device's first notes input if it has
    /// one, else the first device in rack order with a notes input.
    pub fn notes_target(&self) -> Option<Target> {
        // A library preview that follows the keyboard takes every note (see
        // `app_core_live_preview.rs`).
        if self.live_follow_has_keys() {
            return Some(crate::preview_notes::PREVIEW_TARGET);
        }
        let doc = self.doc();
        if self.master_keyboard == crate::master_keyboard::MasterKeyboard::Separated
            && let Some(target) = self.mki.as_ref().and_then(|k| self.target_of(k))
        {
            return Some(target);
        }
        // What is selected may sit inside a container (a view-local key there): the track it
        // belongs to is the outermost device of its path, so tweaking an inner device keeps the
        // keyboard on the armed track that was playing.
        let selected_path = self.view.selected_path();
        let owner = selected_path.as_ref().map(|k| doc.owner_device(k));
        let selected = owner.as_ref();
        let mut armed = doc.song.tracks.iter().filter(|t| t.armed);
        if let Some(first) = armed.next() {
            // A selection that is no armed track (an effect, a device inside a container, an
            // empty rack scope) leaves the keyboard on the track selected in the arrangement
            // while that one is armed, never on "the first armed track" it happens to be.
            let is_armed = |k: &&DeviceKey| doc.song.track(k).is_some_and(|t| t.armed);
            let pick = selected
                .filter(is_armed)
                .or_else(|| self.arrangement.selected_track().filter(is_armed))
                .unwrap_or(&first.device);
            if let Some(target) = self.target_of(pick) {
                return Some(target);
            }
        }
        // With no armed track the selected device itself plays, inner devices directly.
        selected_path
            .as_ref()
            .and_then(|k| self.target_of(k))
            .or_else(|| doc.devices.iter().find_map(|d| self.target_of(&d.key)))
    }

    /// The device live notes go to (see [`Self::notes_target`]).
    pub fn notes_target_device(&self) -> Option<&RackDevice> {
        let (id, _) = self.notes_target()?;
        let key = self.ids.iter().find(|(_, v)| **v == id)?.0;
        // A container's split stands for the container.
        let key = containers::container_of_split(key);
        self.doc().resolve(&key)
    }

    /// The name of the device the engine knows as instance `id` (a faulted device, for the
    /// status line), if it is still in the rack.
    pub fn device_name_of_instance(&self, id: u32) -> Option<String> {
        let key = self.ids.iter().find(|(_, v)| v.0 == id)?.0;
        let key = containers::container_of_split(key);
        self.doc().resolve(&key).map(|d| d.name.clone())
    }

    /// The shared live-notes target cell, read by the MIDI input thread.
    pub fn note_target_cell(&self) -> &Arc<NoteTarget> {
        &self.target
    }

    // ------------------------------------------------------------------ painting

    /// Paints the rack view (physical pixels; see the `atomik-ui` hosting contract).
    pub fn paint(&mut self, canvas: &mut dyn Canvas) {
        self.view.set_doc_revision(Some(self.document.revision()));
        self.view.paint(canvas, self.document.doc(), &self.registry);
        self.view.set_doc_revision(None);
    }

    /// Paints one pane (physical pixels; the sequencer views draw inside their bounds).
    pub fn paint_pane(&mut self, pane: Pane, canvas: &mut dyn Canvas) {
        let revision = self.document.revision();
        let doc = self.document.doc();
        match pane {
            Pane::Rack => {
                self.view.set_doc_revision(Some(revision));
                self.view.paint(canvas, doc, &self.registry);
                self.view.set_doc_revision(None);
            }
            Pane::Transport => self.transport_bar.paint(canvas, doc, &self.registry),
            Pane::Arrangement => {
                self.arrangement.set_doc_revision(Some(revision));
                self.arrangement.paint(canvas, doc, &self.registry);
                self.arrangement.set_doc_revision(None);
            }
            Pane::PianoRoll => {
                self.piano_roll.set_doc_revision(Some(revision));
                self.piano_roll.paint(canvas, doc, &self.registry);
                self.piano_roll.set_doc_revision(None);
            }
            Pane::TabEditor => {
                self.tab_editor.set_doc_revision(Some(revision));
                self.tab_editor.paint(canvas, doc, &self.registry);
                self.tab_editor.set_doc_revision(None);
            }
            Pane::ChordSheet => {
                self.chord_sheet.set_doc_revision(Some(revision));
                self.chord_sheet.paint(canvas, doc, &self.registry);
                self.chord_sheet.set_doc_revision(None);
            }
            Pane::ChordTrainer => self.chord_trainer.paint(canvas, doc, &self.registry),
            Pane::Console => {
                self.console.set_doc_revision(Some(revision));
                self.console.paint(canvas, doc, &self.registry);
                self.console.set_doc_revision(None);
            }
            Pane::SampleEditor => self.sample_editor.paint(canvas, doc, &self.registry),
            Pane::StepEditor => self.step_editor.paint(canvas, doc, &self.registry),
            Pane::SliceEditor => self.slice_editor.paint(canvas, doc, &self.registry),
            Pane::AudioEditor => self.audio_editor.paint(canvas, doc, &self.registry),
            Pane::SeqEditor => self.seq_editor.paint(canvas, doc, &self.registry),
            Pane::ContainerEditor => self.container_editor.paint(canvas, doc, &self.registry),
            Pane::PluginParams => self.plugin_params.paint(canvas, doc, &self.registry),
            Pane::FileBrowser => self.file_browser.paint(canvas),
            Pane::PianoKeys => self.piano_keys.paint(canvas),
            Pane::TrackPanel => self.track_panel.paint(canvas),
            Pane::History => self.history.paint(canvas),
            Pane::Assistant => self.assistant_view.paint(canvas),
            Pane::Launcher => self.launcher_view.paint(canvas),
            Pane::SpectrumEq => self.spectrum_eq.paint(canvas),
            Pane::Video => self.video_win.paint(canvas),
            Pane::RecordingMeter => self.rec_meter.paint(canvas),
            Pane::Fretboard => {
                self.sync_fretboard();
                self.fretboard.paint(canvas)
            }
            // The shell paints it: it knows the window's scale.
            Pane::BigMeter => {}
        }
    }

    // ------------------------------------------------------------------ big meter window

    /// A press on the Big Meter drawn in its window (window logical units); the meter's own
    /// buttons answer, and a command they ask for comes back as an action.
    fn big_meter_window_event(&mut self, event: &UiEvent) -> Vec<UiAction> {
        let mut out = Vec::new();
        if let UiEvent::PointerDown { pos, button, .. } = event {
            let origin = Point::new(BIG_METER_MARGIN, BIG_METER_MARGIN);
            self.view
                .big_meter_press_at(origin, *pos, *button, &mut out);
        }
        out
    }

    // ------------------------------------------------------------------ sequencer views

    /// The arrangement view.
    pub fn arrangement(&self) -> &ArrangementView {
        &self.arrangement
    }

    /// The arrangement view, mutably (bounds, scale, focus).
    pub fn arrangement_mut(&mut self) -> &mut ArrangementView {
        &mut self.arrangement
    }

    /// The piano roll.
    pub fn piano_roll(&self) -> &PianoRollView {
        &self.piano_roll
    }

    /// The piano roll, mutably (bounds, scale, focus).
    pub fn piano_roll_mut(&mut self) -> &mut PianoRollView {
        &mut self.piano_roll
    }

    /// The transport bar.
    pub fn transport_bar(&self) -> &TransportBar {
        &self.transport_bar
    }

    /// The transport bar, mutably (bounds, scale, focus).
    pub fn transport_bar_mut(&mut self) -> &mut TransportBar {
        &mut self.transport_bar
    }

    /// The clip open in the piano roll (shown in place of the arrangement).
    pub fn piano_roll_clip(&self) -> Option<ClipId> {
        self.piano_clip
    }

    /// Opens a note clip in the piano roll (ignored for other clips).
    pub fn open_piano_roll(&mut self, id: ClipId) {
        let is_notes = self
            .doc()
            .song
            .clip_or_take(id)
            .is_some_and(|(_, c)| c.content.is_notes());
        if is_notes {
            self.close_tab_editor();
            self.close_chord_sheet();
            self.close_chord_trainer();
            self.close_sample_editor();
            self.close_step_editor();
            self.close_slice_editor();
            self.close_audio_editor();
            self.close_seq_editor();
            self.close_container_editor();
            self.release_piano_roll_audition();
            self.piano_roll.open(id);
            self.piano_clip = Some(id);
            self.piano_roll.sync(self.document.doc(), &self.registry);
            self.sync_roll_labels();
            self.sync_clip_scale();
        }
    }

    /// Opens the piano roll on the controller lanes the track of `device` holds outside its clips
    /// (`Track::controllers`): false, and nothing changes, for a track that plays no notes.
    pub fn open_track_controllers(&mut self, device: DeviceKey) -> bool {
        let plays_notes = self
            .doc()
            .song
            .track(&device)
            .is_some_and(|t| !t.is_audio() && !t.is_automation_only());
        if !plays_notes {
            return false;
        }
        self.close_sample_editor();
        self.close_step_editor();
        self.close_slice_editor();
        self.close_audio_editor();
        self.close_seq_editor();
        self.close_tab_editor();
        self.close_chord_sheet();
        self.close_chord_trainer();
        self.close_container_editor();
        self.release_piano_roll_audition();
        self.piano_roll.open_track(device);
        self.piano_clip = None;
        self.piano_roll.sync(self.document.doc(), &self.registry);
        self.sync_clip_scale();
        true
    }

    /// Opens the track controller lanes of the selected track: the track of the first selected
    /// clip, else the selected track, else the selected device's track, else the first note
    /// track of the song. False when the song has no note track.
    pub fn open_track_controllers_default(&mut self) -> bool {
        let song = &self.doc().song;
        let plays_notes = |t: &atomik_model::Track| !t.is_audio() && !t.is_automation_only();
        let device = self
            .arrangement
            .selected_clips()
            .into_iter()
            .find_map(|id| song.clip(id).map(|(t, _, _)| t))
            .or_else(|| {
                self.arrangement
                    .selected_track()
                    .and_then(|k| song.track(k))
            })
            .or_else(|| self.view.selected().and_then(|k| song.track(k)))
            .filter(|t| plays_notes(t))
            .or_else(|| song.tracks.iter().find(|t| plays_notes(t)))
            .map(|t| t.device.clone());
        device.is_some_and(|d| self.open_track_controllers(d))
    }

    /// Whether the piano roll is open, on a clip or on a track's own controller lanes.
    pub fn piano_roll_open(&self) -> bool {
        self.piano_clip.is_some() || self.piano_roll.track().is_some()
    }

    /// Names the keys of the piano roll after what plays on them: on a drum machine track each
    /// pad that has a sample is named after its file, without the extension. Any other track
    /// shows plain note names. Display only: the notes keep their keys.
    pub fn sync_roll_labels(&mut self) {
        let doc = self.document.doc();
        let labels = self
            .piano_roll
            .track_device()
            .and_then(|key| doc.device(key))
            .filter(|d| d.type_id == "atomik.drum-machine")
            .map(|d| {
                (1..=atomik_model::PAD_COUNT)
                    .filter_map(|pad| {
                        let zone = atomik_model::pad_zones(&d.zones, pad).next()?;
                        let meta = doc.assets.get(&d.zones[zone].asset)?;
                        let name = std::path::Path::new(&meta.original_name)
                            .file_stem()
                            .map_or_else(
                                || meta.original_name.clone(),
                                |s| s.to_string_lossy().into_owned(),
                            );
                        Some((atomik_model::pad_key(pad), name))
                    })
                    .collect::<Vec<_>>()
            });
        self.piano_roll.set_key_labels(labels);
    }

    /// Tells the rack the scale of the clip open in the piano roll (the FROM CLIP button of a
    /// Key & Chord panel is enabled by it).
    fn sync_clip_scale(&mut self) {
        let scale = self.piano_clip.and_then(|_| self.piano_roll.scale());
        self.view.set_clip_scale(scale);
    }

    /// Opens the piano roll on the first selected note clip of the arrangement, else the
    /// first note clip of the selected device's track, else the song's first note clip.
    /// False when the song has no note clip.
    pub fn open_piano_roll_default(&mut self) -> bool {
        let song = &self.doc().song;
        let is_notes = |id: &ClipId| song.clip(*id).is_some_and(|(_, _, c)| c.content.is_notes());
        let first_in = |t: &atomik_model::Track| {
            t.lanes
                .iter()
                .filter(|l| l.kind.is_notes())
                .flat_map(|l| l.clips.iter())
                .map(|c| c.id)
                .next()
        };
        let id = self
            .arrangement
            .selected_clips()
            .into_iter()
            .find(is_notes)
            .or_else(|| {
                self.view
                    .selected()
                    .and_then(|k| song.track(k))
                    .and_then(first_in)
            })
            .or_else(|| song.tracks.iter().find_map(first_in));
        match id {
            Some(id) => {
                self.open_piano_roll(id);
                true
            }
            None => false,
        }
    }

    /// Releases the note a Left/Right step in the piano roll is sounding.
    fn release_piano_roll_audition(&mut self) {
        for action in self.piano_roll.release_audition() {
            self.handle_action(action);
        }
    }

    /// Per-frame clock of the piano roll (`now` in seconds): ends the note a step sounds.
    pub fn piano_roll_tick(&mut self, now: f64) {
        for action in self.piano_roll.tick(now) {
            self.handle_action(action);
        }
    }

    /// Closes the piano roll (the arrangement shows again).
    pub fn close_piano_roll(&mut self) {
        self.close_tab_editor();
        self.release_piano_roll_audition();
        self.piano_roll.close();
        self.piano_clip = None;
        self.sync_clip_scale();
    }

    // ------------------------------------------------------------------ transport

    /// The tempo map and meters of the last submitted song (tick ↔ frame maths, recording).
    pub fn song_timing(&self) -> Option<&SongTiming> {
        self.timing.as_ref()
    }

    /// Whether the app asked the engine to play.
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Whether a take is being recorded.
    pub fn is_recording(&self) -> bool {
        self.take.is_some()
    }

    /// Whether the metronome is on.
    pub fn metronome(&self) -> bool {
        self.metronome
    }

    /// The metronome level (linear gain).
    pub fn metronome_gain(&self) -> f32 {
        self.metronome_gain
    }

    /// Sets the metronome level (clamped to 0..=1) and sends it to the engine.
    pub fn set_metronome_gain(&mut self, gain: f32) {
        self.metronome_gain = if gain.is_finite() {
            gain.clamp(0.0, 1.0)
        } else {
            DEFAULT_METRONOME_GAIN
        };
        self.send_metronome();
    }

    /// Bars of pre-count a recording starts with (0 = off).
    pub fn pre_count_bars(&self) -> u8 {
        self.pre_count_bars
    }

    /// Sets the pre-count (clamped to 0..=4 bars); a non-zero length is the one the toggle
    /// returns to.
    pub fn set_pre_count_bars(&mut self, bars: u8) {
        self.pre_count_bars = bars.min(crate::settings::MAX_PRE_COUNT_BARS);
        if self.pre_count_bars > 0 {
            self.pre_count_resume = self.pre_count_bars;
        }
        self.show_transport();
    }

    /// The length the pre-count toggle switches to: off when it is on, else the length it had.
    pub fn pre_count_toggled(&self) -> u8 {
        if self.pre_count_bars > 0 {
            0
        } else {
            self.pre_count_resume
        }
    }

    /// The input quantize applied to recorded notes.
    pub fn input_quantize(&self) -> InputQuantize {
        self.quantize
    }

    /// Sets the input quantize for the next takes.
    pub fn set_input_quantize(&mut self, quantize: InputQuantize) {
        self.quantize = quantize;
    }

    /// What a finished MIDI take does with the clips already on its lane.
    pub fn record_mode(&self) -> RecordMode {
        self.record_mode
    }

    /// Sets the record mode for the next takes.
    pub fn set_record_mode(&mut self, mode: RecordMode) {
        self.record_mode = mode;
    }

    /// What a note edit does with notes that start past their clip's end.
    pub fn keep_events(&self) -> KeepEvents {
        self.keep_events
    }

    /// Sets the keep-events policy (see [`crate::record_over`]).
    pub fn set_keep_events(&mut self, policy: KeepEvents) {
        self.keep_events = policy;
    }

    /// Which imported audio files are warped to the song tempo.
    pub fn warp_imports(&self) -> crate::import_warp::WarpImports {
        self.warp_imports
    }

    /// Where audio files dropped into the arrangement start.
    pub fn import_placement(&self) -> crate::import_warp::ImportPlacement {
        self.import_placement
    }

    /// Sets where the next dropped audio files start.
    pub fn set_import_placement(&mut self, mode: crate::import_warp::ImportPlacement) {
        self.import_placement = mode;
    }

    /// Sets where File > Import Audio puts the next files: on which track and from where.
    pub fn set_import_destination(
        &mut self,
        destination: crate::import_warp::ImportDestination,
        position: crate::import_warp::ImportPosition,
    ) {
        self.import_destination = destination;
        self.import_position = position;
    }

    /// Sets the stretch mode a clip warped on import gets, and whether the tempo of the file is
    /// detected (its metadata and the length of its bars) for the next imports.
    pub fn set_import_warp_options(&mut self, mode: atomik_model::WarpMode, detect_tempo: bool) {
        self.import_warp_mode = mode;
        self.import_detect_tempo = detect_tempo;
    }

    /// Sets the warp-on-import choice for the next imports.
    pub fn set_warp_imports(&mut self, mode: crate::import_warp::WarpImports) {
        self.warp_imports = mode;
    }

    /// Completes the edit of note clip `id` under the keep-events policy: the follow-up commands
    /// join the undo step of the edit.
    fn complete_note_edit(&mut self, id: ClipId) {
        let commands = keep_events_follow_up(self.doc(), id, self.keep_events);
        for command in commands {
            // A rejection is already reported.
            let _ = self.apply_command_as(command, EditMode::JOIN);
        }
    }

    /// The transport position shown (song ticks): the engine's when it runs, else the last
    /// locate.
    pub fn position(&self) -> i64 {
        self.position
    }

    /// Runs a transport request (see the type docs).
    pub fn transport_action(&mut self, action: TransportAction) {
        // The transport belongs to the MIDI clock being followed.
        if matches!(
            action,
            TransportAction::Play
                | TransportAction::Stop
                | TransportAction::TogglePlay
                | TransportAction::ReturnToZero
                | TransportAction::Locate(_)
                | TransportAction::Bars(_)
                | TransportAction::GoLocator(_)
                | TransportAction::TapTempo
                | TransportAction::ToggleRecord
        ) && self.sink.sync_status().following
        {
            self.reject(
                "the transport follows the MIDI clock: switch Options > Sync > Follow MIDI Clock off to use it"
                    .to_string(),
            );
            return;
        }
        match action {
            TransportAction::Play => self.play_counted(),
            TransportAction::Stop => self.stop(),
            TransportAction::TogglePlay if self.playing => self.stop(),
            TransportAction::TogglePlay => self.play_counted(),
            TransportAction::ReturnToZero => self.locate(0),
            TransportAction::Locate(tick) => self.locate(tick.max(0)),
            TransportAction::Bars(bars) => self.locate_bars(bars),
            TransportAction::GoLocator(right) => self.go_locator(right),
            TransportAction::TapTempo => self.tap_tempo(),
            TransportAction::Dub => self.dub(false),
            TransportAction::Alt => self.dub(true),
            TransportAction::ToggleLoop => {
                let song = &self.doc().song;
                let command = SongCommand::SetLoop {
                    range: song.loop_range,
                    enabled: !song.loop_enabled,
                };
                // A rejection is already reported.
                let _ = self.apply_command(Command::Song(command));
            }
            TransportAction::ToggleRecord if self.take.is_some() => {
                let state = self.sink.transport_state();
                self.finish_take(&state);
                self.finish_launch_rec(state.tick);
            }
            TransportAction::ToggleRecord if self.launch.rec.is_some() => {
                let state = self.sink.transport_state();
                self.finish_launch_rec(state.tick);
            }
            // With Record Launches on, a pass of launches needs no armed track.
            TransportAction::ToggleRecord
                if self.launch.record
                    && !self.doc().song.tracks.iter().any(|t| t.armed)
                    && !self.has_armed_lanes() =>
            {
                self.begin_launch_rec();
                if !self.playing {
                    self.play();
                }
            }
            TransportAction::ToggleRecord => {
                self.start_recording();
                if self.launch.record && self.take.is_some() {
                    self.begin_launch_rec();
                }
            }
            TransportAction::ToggleMetronome => {
                self.metronome = !self.metronome;
                self.send_metronome();
            }
            TransportAction::ToggleAutoLanes => {
                let on = !self.autorec.auto_create;
                self.set_auto_create_lanes(on);
            }
            TransportAction::ToggleClipParams => {
                let on = !self.autorec.clip_params;
                self.set_clip_param_recording(on);
            }
            TransportAction::ClipParamMode(mode) => self.set_clip_param_mode(mode),
            TransportAction::ClearOverride => self.clear_override(),
        }
        self.push_monitor_live();
        self.show_transport();
    }

    fn send_transport(&mut self, command: TransportCommand) {
        let result = self.sink.transport(command);
        self.engine_result(result);
    }

    fn send_metronome(&mut self) {
        self.send_transport(TransportCommand::Metronome {
            enabled: self.metronome,
            gain: self.metronome_gain,
        });
    }

    fn play(&mut self) {
        self.play_from(None);
    }

    /// Starts playback, after `count_in` when there is one (the transport holds its position
    /// while the click counts).
    fn play_from(&mut self, count_in: Option<PreRoll>) {
        // The song plays: a player preview and a clip preview give way to it.
        self.stop_player_preview();
        self.stop_clip_preview();
        if !self.playing {
            self.last_start = Some(self.position);
        }
        // Streamed audio is prefetched only while the engine renders: wait for the read-ahead
        // (a few UI frames), so playback does not start with an underrun.
        if self.sink.stream_primed() {
            self.send_transport(play_command(count_in));
        } else {
            self.pending_play = Some(0);
            self.pending_pre_roll = count_in;
        }
        self.playing = true;
    }

    /// The count-in a recording started now would have: the pre-count's bars at the position
    /// the transport stands at. `None` when the pre-count is off, the transport already runs or
    /// there is no song to count tempo and meter from.
    fn recording_count_in(&self) -> Option<PreRoll> {
        if self.playing || self.pre_count_bars == 0 {
            return None;
        }
        let rate = f64::from(self.doc().sample_rate);
        self.timing
            .as_ref()?
            .pre_roll(Ticks(self.position.max(0)), self.pre_count_bars, rate)
    }

    fn stop(&mut self) {
        let was_active = self.playing || self.take.is_some();
        self.pending_play = None;
        self.pending_pre_roll = None;
        let state = self.sink.transport_state();
        self.send_transport(TransportCommand::Stop);
        self.playing = false;
        self.finish_take(&state);
        self.finish_launch_rec(state.tick);
        self.clear_override();
        if self.return_to_start_on_stop {
            // Stop goes back to where playback started; a second Stop goes to the start.
            let target = if was_active { self.last_start } else { Some(0) };
            if let Some(tick) = target {
                self.locate(tick);
            }
        }
    }

    fn locate(&mut self, tick: i64) {
        // A take assumes an uninterrupted transport: a jump ends it.
        let state = self.sink.transport_state();
        self.finish_take(&state);
        self.clear_override();
        self.send_transport(TransportCommand::Locate(Ticks(tick)));
        self.position = tick;
        // A reference that is heard and follows the playhead goes where the playhead went.
        self.reference_after_seek();
    }

    fn start_recording(&mut self) {
        // The song is about to be written to: a previewed proposal goes first.
        self.end_assist_preview();
        if self.practice.speed() != 100 {
            self.reject(
                "recording needs the practice speed at 100%: set it back first".to_string(),
            );
            return;
        }
        if !self.doc().song.tracks.iter().any(|t| t.armed) && !self.has_armed_lanes() {
            self.reject(
                "recording needs an armed track, automation lane or the tempo lane: arm one with its R button in the arrangement, or turn on Auto-create lanes"
                    .to_string(),
            );
            return;
        }
        let audio = self.armed_audio_tracks();
        let song = &self.doc().song;
        // Direct Record: the engine id of the instrument of each such track (its notes input
        // is tapped, and the take records what arrives there).
        let mut direct: Vec<DeviceInstanceId> = Vec::new();
        let tracks: Vec<(DeviceInstanceId, DeviceKey, usize)> = song
            .tracks
            .iter()
            .filter(|t| t.armed && !audio.contains(&t.device))
            .filter_map(|t| {
                let lane = self.arrangement.record_lane(&t.device);
                if let Some(id) = self.direct_instrument(t) {
                    direct.push(id);
                    return Some((id, t.device.clone(), lane));
                }
                // The take records what is played into the track's entry: the input notes,
                // before the players of its stack.
                let (entry, _) = self.target_of(&t.device)?;
                Some((entry, t.device.clone(), lane))
            })
            .collect();
        let loop_range = song.loop_enabled.then_some(song.loop_range);
        let meter = song.meter_table();
        let audio_started = !audio.is_empty() && self.start_audio_recording(&audio);
        let automation_started = self.start_automation_take();
        if tracks.is_empty() && !audio_started && !automation_started {
            // A take that only listens for pattern changes goes with it.
            self.cancel_automation_take();
            // Nothing can record: the reason was reported.
            return;
        }
        let count_in = self.recording_count_in();
        // A track with several lanes armed for recording writes its take to each of them.
        let lane_sets: Vec<(DeviceKey, Vec<usize>)> = tracks
            .iter()
            .map(|(_, d, _)| (d.clone(), self.arrangement.take_lanes(d)))
            .collect();
        let mut take = Take::new(tracks, loop_range, meter)
            .counting_in(count_in.is_some())
            .controllers_to_tracks(true);
        for (device, lanes) in &lane_sets {
            take = take.to_lanes(device, lanes);
        }
        self.sink.set_recording(&take.devices());
        self.sink.set_note_taps(&direct);
        self.take = Some(take);
        if !self.playing {
            self.play_from(count_in);
        }
    }

    /// Converts newly captured notes with the latest transport state.
    fn feed_take(&mut self, state: &TransportState) {
        self.feed_take_inputs();
        self.feed_audio_take(state);
        self.advance_automation(state);
        let Some(take) = &mut self.take else {
            return;
        };
        self.recorded.clear();
        self.sink.drain_recorded(&mut self.recorded);
        let sample_rate = f64::from(self.document.doc().sample_rate);
        if let Some(timing) = &self.timing {
            take.feed(&self.recorded, state, |s, frame| {
                timing.position_at(s, frame, sample_rate)
            });
        }
    }

    /// Ends the take at the transport position of `state` and writes its clips: per track one
    /// `AddClip`, or one `NewTakeGroup` when the loop made several passes, or in Layer mode one
    /// merge into the clip under the take (one undo step each; see [`crate::record_over`]).
    fn finish_take(&mut self, state: &TransportState) {
        if self.take.is_none() {
            return;
        }
        self.feed_take(state);
        let Some(take) = self.take.take() else {
            return;
        };
        self.sink.set_recording(&[]);
        self.sink.set_note_taps(&[]);
        self.finish_audio_take();
        let param_passes = self.finish_automation_take(state);
        let take = take.with_param_passes(param_passes);
        let stop = SongPosition {
            song_frame: state.song_frame,
            tick: Ticks(state.tick),
            loop_count: state.loop_count,
        };
        // A track with several laps (the loop wrapped) gets one take group, the laps stacked as
        // takes with the last one playing; a single lap is a plain clip as before.
        let lanes = take.lanes().clone();
        let mut by_device: Vec<(DeviceKey, Vec<atomik_model::Clip>)> = Vec::new();
        let finished = take.finish_all(stop, self.quantize);
        for (device, clip) in finished.clips {
            match by_device.iter_mut().find(|(d, _)| *d == device) {
                Some((_, clips)) => clips.push(clip),
                None => by_device.push((device, vec![clip])),
            }
        }
        for (device, clips) in by_device {
            // The lanes picked when the take began, less any that are gone by now (or no longer
            // note lanes); the first lane when none is left.
            let mut targets: Vec<usize> = lanes
                .get(&device)
                .map(|ls| {
                    ls.iter()
                        .copied()
                        .filter(|l| {
                            self.doc()
                                .song
                                .track(&device)
                                .is_some_and(|t| t.is_note_lane(*l))
                        })
                        .collect()
                })
                .unwrap_or_default();
            if targets.is_empty() {
                targets.push(0);
            }
            // Alt Lanes: every pass of a loop recording on a lane of its own.
            if self.record_mode == RecordMode::AltLanes
                && clips.len() > 1
                && self.write_alt_lane_passes(&device, &clips)
            {
                self.document.end_merge();
                continue;
            }
            // Two armed lanes with a split rule: each gets the notes of its side.
            let split = self
                .arrangement
                .lane_split(&device)
                .filter(|_| targets.len() == 2);
            // Each lane is written exactly as a single-lane take is; the lanes after the first
            // join its undo step, so a take is one step however many lanes it went to.
            let mut written = false;
            for (at, lane) in targets.iter().copied().enumerate() {
                let laps: Vec<atomik_model::Clip> = match split {
                    Some(split) => clips
                        .iter()
                        .filter_map(|c| atomik_model::split_clip(c, split, at == 1))
                        .collect(),
                    None => clips.clone(),
                };
                if laps.is_empty() {
                    continue;
                }
                let command =
                    note_take_command(self.doc(), device.clone(), lane, laps, self.record_mode);
                // A rejection is already reported.
                written |= self
                    .apply_command_as(command, EditMode::joined(written))
                    .is_ok();
            }
            self.document.end_merge();
        }
        self.write_controller_passes(finished.passes);
    }

    /// Lays the controller events a take recorded without notes over the tracks' own controller
    /// lanes: per track one `SetTrackControllers` (one undo step) in which each pass replaces
    /// what the lanes held in the time it covered.
    fn write_controller_passes(&mut self, passes: Vec<(DeviceKey, ControllerPass)>) {
        let mut by_track: Vec<(DeviceKey, Vec<atomik_model::controller::ControllerLane>)> =
            Vec::new();
        for (device, pass) in passes {
            let at = match by_track.iter().position(|(d, _)| *d == device) {
                Some(at) => at,
                None => {
                    let base = self
                        .doc()
                        .song
                        .track(&device)
                        .map(|t| t.controllers.clone())
                        .unwrap_or_default();
                    by_track.push((device, base));
                    by_track.len() - 1
                }
            };
            let lanes = &mut by_track[at].1;
            *lanes = atomik_model::controller_edit::replace_range(
                lanes,
                &pass.lanes,
                pass.from,
                pass.to,
            );
        }
        for (device, lanes) in by_track {
            // A rejection (a frozen track) is already reported.
            let _ = self.apply_command(Command::Song(SongCommand::SetTrackControllers {
                device,
                lanes,
                merge: None,
            }));
            self.document.end_merge();
        }
    }

    /// Shows the transport state in the views.
    fn show_transport(&mut self) {
        let recording = self.take.is_some();
        // The views follow the playhead only while the transport runs.
        self.arrangement.set_playing(self.playing);
        self.piano_roll.set_playing(self.playing);
        self.tab_editor.set_playing(self.playing);
        self.chord_sheet.set_playing(self.playing);
        self.arrangement.set_playhead(self.position);
        self.arrangement.set_recording(recording);
        self.arrangement
            .set_take_ghosts(self.take_preview().unwrap_or_default());
        self.transport_bar.set_click_gain(self.metronome_gain);
        self.arrangement.set_armed_lanes(&self.autorec.armed);
        self.arrangement.set_tempo_armed(self.autorec.tempo_armed);
        self.arrangement.set_snapshot_names(
            self.document
                .doc()
                .console
                .snapshots
                .iter()
                .map(|s| (s.id, s.name.as_str(), s.color)),
        );
        self.piano_roll.set_playhead(self.position);
        self.tab_editor.set_playhead(self.position);
        self.chord_sheet.set_playhead(self.position);
        let practice = self.practice_state();
        self.tab_editor.set_practice(practice);
        self.sync_fretboard();
        self.chord_sheet.set_practice(practice);
        self.push_listen_grades();
        self.transport_bar.set_jobs(&self.background_jobs());
        self.transport_bar.set_state(atomik_ui::TransportState {
            playing: self.playing,
            recording,
            metronome: self.metronome,
            position: self.position,
            pre_count: self.pre_count_bars,
            count_in: self.sink.transport_state().pre_roll_beat,
            auto_lanes: self.autorec.auto_create,
            overrides: self.autorec.overridden.len().min(usize::from(u8::MAX)) as u8,
            quantize: self.quantize.grid(),
            following: self.sink.sync_status().following,
            camera: self.camera_is_on(),
        });
    }

    /// Plays (`on`) or releases a key on a device through the live note path.
    pub fn audition(&mut self, device: &DeviceKey, key: u8, on: bool) {
        let kind = if on {
            NoteKind::On {
                key,
                velocity: AUDITION_VELOCITY,
            }
        } else {
            NoteKind::Off { key }
        };
        self.live_note_to(device, kind);
    }

    /// Sends one live note to `device` on the live note path.
    ///
    /// A note player (sequencer, arpeggiator) is not played itself: the note goes to what its
    /// notes output is cabled to ([`Self::audition_targets`]), so the grid editor's audition
    /// sounds the instrument the pattern drives.
    pub(super) fn live_note_to(&mut self, device: &DeviceKey, kind: NoteKind) {
        for target in self.audition_targets(device) {
            let result = self.sink.live_note(target, kind);
            self.engine_result(result);
        }
    }

    /// Sends one live note to the notes input of the pad or key owner `device` itself
    /// ([`Self::own_audition_targets`]).
    pub(super) fn live_note_own(&mut self, device: &DeviceKey, kind: NoteKind) {
        for target in self.own_audition_targets(device) {
            let result = self.sink.live_note(target, kind);
            self.engine_result(result);
        }
    }
}

/// Nanoseconds since the Unix epoch: where the drum generator's seed draws start, so every launch
/// writes other patterns (never used by the engine, and a saved pattern is stored, not redrawn).
#[allow(clippy::disallowed_methods)]
// Justification: the wall clock only starts a seed counter; no audio or saved state depends on it.
fn clock_entropy() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
}

/// The command that starts playback, with a count-in when there is one.
fn play_command(count_in: Option<PreRoll>) -> TransportCommand {
    count_in.map_or(TransportCommand::Play, TransportCommand::PlayWithPreRoll)
}

/// A command that moves or rewrites existing clips and does nothing else: a clip dragged or
/// resized, a clip's notes or points edited. Neither the devices, the cables nor the console
/// change, which is what the rack and the console views read.
fn is_clip_edit(command: &Command) -> bool {
    matches!(
        command,
        Command::Song(SongCommand::SetClipGeometry { .. } | SongCommand::SetClipContent { .. })
    )
}

/// The drag-merge id of a parameter command (the first one inside a batch): `Some` means a
/// control is being held.
fn param_merge(command: &Command) -> Option<u64> {
    match command {
        Command::SetParam { merge, .. } => *merge,
        Command::Console(atomik_model::ConsoleCommand::SetVcaLevel { merge, .. }) => *merge,
        Command::Batch(commands) => commands.iter().find_map(param_merge),
        _ => None,
    }
}

/// The note clip a command edits and whether it is a drag step (`true`): the commands the
/// keep-events policy follows up (a note list set by an editor, notes pasted or duplicated).
fn note_edit_of(command: &Command) -> Option<(ClipId, bool)> {
    match command {
        Command::Song(SongCommand::SetClipContent {
            id,
            content: ClipContent::Notes(_),
            merge,
        }) => Some((*id, merge.is_some())),
        Command::Workflow(
            WorkflowCommand::PasteNotes { clip, .. } | WorkflowCommand::DuplicateNotes { clip, .. },
        ) => Some((*clip, false)),
        _ => None,
    }
}

/// True if `path` has the project extension (`.atomik`, any case).
pub fn is_project_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(PROJECT_EXTENSION))
}

fn write_file(path: &Path, text: &str) -> Result<(), AppError> {
    crate::recovery::atomic_write(path, text.as_bytes()).map_err(|source| AppError::Io {
        path: path.to_path_buf(),
        source,
    })
}

impl<S: EngineSink> Drop for AppCore<S> {
    fn drop(&mut self) {
        // An archive job that runs removes its part file when it sees this.
        self.archive.stop();
        // So does a video job: ffmpeg is killed and the part file removed.
        self.video.stop();
        self.audio.remove_scratch();
    }
}

#[path = "app_core_fault.rs"]
mod fault_ops;
pub use fault_ops::FaultBypass;

#[path = "app_core_audio.rs"]
mod audio;
use audio::AudioState;
pub use audio::CollectPreview;

#[path = "app_core_rec_audio.rs"]
mod rec;

#[path = "app_core_rate.rs"]
mod rate;

#[path = "app_core_rate_paste.rs"]
mod rate_paste;

#[path = "app_core_song_drag.rs"]
mod song_drag;

#[path = "app_core_autorec.rs"]
mod autorec;

#[path = "app_core_autoview.rs"]
mod autoview;

#[path = "app_core_samples.rs"]
mod samples;

#[path = "app_core_drums.rs"]
mod drums;

#[path = "app_core_instrument.rs"]
mod instrument;

#[path = "app_core_project.rs"]
mod project;

#[path = "app_core_slicer.rs"]
mod slicer;

#[path = "app_core_audio_editor.rs"]
mod clip_editor;

#[path = "app_core_audition.rs"]
mod audition;

#[path = "app_core_players.rs"]
mod players;

#[path = "app_core_grain_view.rs"]
mod grain_view;

#[path = "app_core_observed.rs"]
mod observed;

#[path = "app_core_analysers.rs"]
mod analysers;
pub use analysers::{LOUDNESS_VALUE_NAMES, MeterReadout, PHASE_VALUE_NAMES};

#[path = "app_core_sample_edit.rs"]
mod sample_edit;

#[path = "app_core_sampling.rs"]
mod sampling;
pub use sampling::{SAMPLE_SECONDS, SamplingInput, TRIGGER_DB, sampling_inputs};

#[path = "app_core_spectrum_eq.rs"]
mod spectrum_eq;

#[path = "app_core_meter_panels.rs"]
mod meter_panels;
pub use meter_panels::CurveFrom;

#[path = "app_core_eq_live.rs"]
mod eq_live;
#[path = "app_core_eq_spectrum.rs"]
mod eq_spectrum;
#[path = "app_core_tonal.rs"]
mod tonal;

#[path = "app_core_blind.rs"]
mod blind;
#[path = "app_core_duck_learn.rs"]
mod duck_learner;
#[path = "app_core_resonance.rs"]
pub(crate) mod resonance_finder;

#[path = "app_core_tuner.rs"]
mod tuner;

#[path = "app_core_jobs.rs"]
mod jobs;

#[path = "app_core_keys.rs"]
mod keys;

#[path = "app_core_rec_meter.rs"]
mod rec_meter;

#[path = "app_core_track_panel.rs"]
mod track_panel_core;

#[path = "app_core_history.rs"]
mod history_core;

#[path = "app_core_launcher.rs"]
mod launcher_core;

#[path = "app_core_containers.rs"]
mod containers;

#[path = "app_core_plugins.rs"]
mod plugins;

#[path = "app_core_ara.rs"]
mod ara_core;
#[path = "app_core_ara_render.rs"]
mod ara_render;
pub use ara_core::{ARA_QUIET_SECS, AraEditorState, AraEditorTarget, AraSessionState, AraStats};

#[path = "app_core_workflow.rs"]
mod workflow;
pub use workflow::PANE_COMMAND_IDS;

#[path = "app_core_setups.rs"]
mod setups;

#[path = "app_core_clip_preview.rs"]
mod clip_preview_ops;
#[path = "app_core_dub.rs"]
mod dub_ops;
#[path = "app_core_kick_bass.rs"]
mod kick_bass_ops;
#[path = "app_core_live_preview.rs"]
mod live_follow_ops;
#[path = "app_core_patch_preview.rs"]
mod patch_preview_ops;
#[path = "app_core_player_stack.rs"]
mod player_stack_ops;
#[path = "app_core_plugin_preview.rs"]
mod plugin_follow_ops;
#[path = "app_core_preview.rs"]
mod preview_ops;
#[path = "app_core_reference.rs"]
mod reference_ops;
#[path = "app_core_takes.rs"]
mod takes_ops;
#[path = "app_core_zone.rs"]
mod zone_ops;

#[path = "app_core_mix.rs"]
mod mix_ops;

#[path = "app_core_settings.rs"]
mod settings_ops;

#[path = "app_core_clipboard.rs"]
mod clipboard_ops;
pub use clipboard_ops::CLIPBOARD_COMMAND_IDS;

#[path = "app_core_os_clipboard.rs"]
mod os_clipboard_ops;

#[path = "app_core_strips.rs"]
mod strip_ops;

#[path = "app_core_snapshots.rs"]
mod snapshots;

#[path = "app_core_midimap.rs"]
mod midimap;

#[path = "app_core_routes.rs"]
mod routes;
pub use routes::{key_modifiers, key_note};

#[path = "app_core_vision.rs"]
mod vision;
pub use vision::calibrate::{CalibrationResult, CalibrationStep, format_tenths};

#[path = "app_core_stems.rs"]
mod stems;

#[path = "app_core_jacks.rs"]
mod jack_ops;

#[path = "app_core_rack_menu.rs"]
mod rack_menu;

#[path = "app_core_macros.rs"]
mod macro_ops;
pub use macro_ops::{Revealed, SEARCH_ROWS};

#[path = "app_core_surface.rs"]
mod surface_ops;
pub use midimap::{GESTURE_TIMEOUT, describe_message};

#[path = "app_core_audio_edit.rs"]
mod audio_edit_ops;
pub use audio_edit_ops::NORMALISE_TARGET_DB;

#[path = "app_core_warp.rs"]
mod warp;
pub use warp::WARP_CACHE_BYTES;

#[path = "app_core_notes.rs"]
mod notes;

#[path = "app_core_export.rs"]
mod export;
pub use export::{export_format, export_request, extra_file, file_extension};

#[path = "app_core_freeze.rs"]
mod freeze;
pub use freeze::{FREEZE_TAIL_SECONDS, FreezeThrough};

#[path = "app_core_quantize.rs"]
mod quantize_ops;
pub use quantize_ops::QuantizeTarget;

#[path = "app_core_midi.rs"]
mod midi_ops;
pub use midi_ops::{IMPORT_INSTRUMENT, MidiExport};

#[path = "app_core_tab.rs"]
mod tab_ops;
pub use atomik_tab::pdf::{PageSize, SheetPdfOptions, TabPdfOptions};
pub use tab_ops::{TabExportFormat, default_page, default_tab_pdf};

#[path = "app_core_tab_editor.rs"]
mod tab_editor_ops;
use tab_editor_ops::TabClock;

#[path = "app_core_fretboard.rs"]
mod fretboard_ops;

#[path = "app_core_practice.rs"]
mod practice_ops;

#[path = "app_core_listen.rs"]
mod listen_ops;

#[path = "app_core_chord_sheet.rs"]
mod chord_sheet_ops;

#[path = "app_core_chord_trainer.rs"]
mod trainer_ops;

#[path = "app_core_editor_tabs.rs"]
mod editor_tab_ops;

#[path = "app_core_assist.rs"]
mod assist_ops;

#[path = "app_core_assist_tools.rs"]
mod assist_tool_ops;

#[path = "app_core_assist_analysis.rs"]
mod assist_analysis_ops;

#[path = "app_core_assist_library.rs"]
mod assist_library_ops;

#[path = "app_core_assist_audio.rs"]
mod assist_audio_ops;

#[path = "app_core_assist_inline.rs"]
mod assist_inline_ops;

#[path = "app_core_assist_pane.rs"]
mod assist_pane_ops;

#[path = "app_core_assist_measure.rs"]
mod assist_measure_ops;

#[path = "app_core_skin.rs"]
mod skin_ops;
pub(crate) use skin_ops::STANDARD_SKIN_ARG;

#[path = "app_core_create.rs"]
mod create_ops;

#[path = "app_core_track_color.rs"]
mod track_color_ops;

#[path = "app_core_io.rs"]
mod io_ops;

#[path = "app_core_wake.rs"]
mod wake_ops;

#[path = "app_core_cpu.rs"]
mod cpu_ops;
pub use cpu_ops::{DeviceCpu, TrackCpu};

#[path = "app_core_browser.rs"]
mod browser;

#[path = "app_core_library.rs"]
mod library;
pub use library::LoadTarget;

#[path = "app_core_templates.rs"]
mod templates;
pub use templates::{
    DEFAULT_SONG_NAME, MAX_TEMPLATES, TEMPLATES_FOLDER, TemplateEntry, TemplatePreview,
    list_templates,
};

#[path = "app_core_guide.rs"]
mod first_steps;
pub use first_steps::{ExampleEntry, MAX_EXAMPLES};

#[path = "app_core_masking.rs"]
mod masking;
pub use masking::DemaskReport;

#[path = "app_core_bass_read.rs"]
mod bass_read;
#[path = "app_core_delivery.rs"]
mod delivery;
#[path = "app_core_duck_from.rs"]
mod duck_from;
pub use duck_from::DuckMenu;
#[path = "app_core_chord_wheel.rs"]
mod chord_wheel_ops;
#[path = "app_core_chords.rs"]
mod chords;
#[path = "app_core_energy.rs"]
mod energy;
#[path = "app_core_harmony.rs"]
mod harmony;
#[path = "app_core_lens.rs"]
mod lens;
#[path = "app_core_mixcheck.rs"]
mod mixcheck;
#[path = "app_core_repetition.rs"]
mod repetition;
#[path = "app_core_reverb_send.rs"]
mod reverb_send;
#[path = "app_core_sound.rs"]
mod sound;
#[path = "app_core_split_sub.rs"]
mod split_sub;
#[path = "app_core_surgeon.rs"]
mod surgeon;
#[path = "app_core_wavetable.rs"]
mod wavetable_edit;

#[path = "app_core_state_files.rs"]
pub(crate) mod state_files;

#[path = "app_core_versions.rs"]
mod versions;
pub use versions::{VersionComparison, VersionRow};

#[path = "app_core_archive.rs"]
mod archive;

#[path = "app_core_backup.rs"]
mod backup;
pub use backup::{BACKUP_THREAD, BackupRow};

#[path = "app_core_share.rs"]
mod share;
pub use share::{
    PluginCredit, SHARE_WARN_BYTES, SHARED_FOLDER, SharePreview, ShareSize, share_credits,
};

#[path = "app_core_video.rs"]
mod video;

#[path = "app_core_video_clip.rs"]
mod video_clip;

#[path = "app_core_video_audio.rs"]
mod video_audio;
pub use video_audio::AudioChoice;

#[path = "app_core_video_view.rs"]
mod video_view;

#[path = "app_core_video_thumbs.rs"]
mod video_thumbs;

#[cfg(test)]
#[path = "app_core_video_clip_tests.rs"]
mod video_clip_tests;

#[cfg(test)]
#[path = "app_core_video_audio_tests.rs"]
mod video_audio_tests;

#[cfg(test)]
#[path = "app_core_video_tests.rs"]
mod video_tests;

#[cfg(test)]
#[path = "app_core_video_view_tests.rs"]
mod video_view_tests;

#[cfg(test)]
#[path = "app_core_video_thumbs_tests.rs"]
mod video_thumbs_tests;

#[path = "app_core_patches.rs"]
mod patches;

#[path = "app_core_ab.rs"]
mod ab;

#[path = "app_core_master_chain.rs"]
mod master_chain;

#[cfg(test)]
#[path = "app_core_master_chain_tests.rs"]
mod master_chain_tests;

#[path = "app_core_midi_out.rs"]
mod midi_out;

#[path = "app_core_headphone.rs"]
mod headphone;

#[path = "app_core_mod_matrix.rs"]
mod mod_matrix;

pub use plugins::{
    DockRequest, DockedEditor, EditorPlacement, LOG_CAPACITY, PluginConfig, PluginPaths,
    PluginWindowInfo, PluginWindowRequest, RECOVERY_KEEP, RECOVERY_PERIOD_SECS, STATE_QUIET_SECS,
};

#[cfg(test)]
#[path = "app_core_autosave_tests.rs"]
mod autosave_tests;

#[cfg(test)]
#[path = "app_core_rec_audio_tests.rs"]
mod rec_audio_tests;

#[cfg(test)]
#[path = "app_core_rate_tests.rs"]
mod rate_tests;

#[cfg(test)]
#[path = "app_core_sample_edit_tests.rs"]
mod sample_edit_tests;

#[cfg(test)]
#[path = "app_core_sampling_tests.rs"]
mod sampling_tests;

#[cfg(test)]
#[path = "app_core_wavetable_tests.rs"]
mod wavetable_tests;

#[cfg(test)]
#[path = "app_core_takes_tests.rs"]
mod takes_tests;

#[cfg(test)]
#[path = "app_core_spectrum_eq_tests.rs"]
mod spectrum_eq_tests;

#[cfg(test)]
#[path = "app_core_meter_panels_tests.rs"]
mod meter_panels_tests;

#[cfg(test)]
#[path = "app_core_eq_live_tests.rs"]
mod eq_live_tests;
#[cfg(test)]
#[path = "app_core_eq_spectrum_tests.rs"]
mod eq_spectrum_tests;
#[cfg(test)]
#[path = "app_core_tonal_tests.rs"]
mod tonal_tests;

#[cfg(test)]
#[path = "app_core_tuner_tests.rs"]
mod tuner_tests;

#[cfg(test)]
#[path = "app_core_export_tests.rs"]
mod export_tests;

#[cfg(test)]
#[path = "app_core_film_tests.rs"]
mod film_tests;

#[cfg(test)]
#[path = "app_core_masking_tests.rs"]
mod masking_tests;

#[cfg(test)]
#[path = "app_core_mixcheck_tests.rs"]
mod mixcheck_tests;

#[cfg(test)]
#[path = "app_core_delivery_tests.rs"]
mod delivery_tests;

#[cfg(test)]
#[path = "app_core_energy_tests.rs"]
mod energy_tests;

#[cfg(test)]
#[path = "app_core_stems_ml_tests.rs"]
mod stems_ml_tests;
#[cfg(test)]
#[path = "app_core_stems_tests.rs"]
mod stems_tests;

#[cfg(test)]
#[path = "app_core_harmony_tests.rs"]
mod harmony_tests;

#[cfg(test)]
#[path = "app_core_translation_tests.rs"]
mod translation_tests;

#[cfg(test)]
#[path = "app_core_duck_from_tests.rs"]
mod duck_from_tests;
#[cfg(test)]
#[path = "app_core_reverb_send_tests.rs"]
mod reverb_send_tests;

#[cfg(test)]
#[path = "app_core_rumble_tests.rs"]
mod rumble_tests;

#[cfg(test)]
#[path = "app_core_transition_tests.rs"]
mod transition_tests;

#[cfg(test)]
#[path = "app_core_sound_tests.rs"]
mod sound_tests;

#[cfg(test)]
#[path = "app_core_repetition_tests.rs"]
mod repetition_tests;

#[cfg(test)]
#[path = "app_core_freeze_tests.rs"]
mod freeze_tests;

#[cfg(test)]
#[path = "app_core_channels_tests.rs"]
mod channels_tests;

#[cfg(test)]
#[path = "app_core_join_tests.rs"]
mod join_tests;

#[cfg(test)]
#[path = "app_core_loops_tests.rs"]
mod loops_tests;

#[cfg(test)]
#[path = "app_core_plugins_tests.rs"]
mod plugins_tests;

#[cfg(test)]
#[path = "app_core_ara_tests.rs"]
mod ara_tests;

#[cfg(test)]
#[path = "app_core_plugin_manager_tests.rs"]
mod plugin_manager_tests;

#[cfg(test)]
#[path = "app_core_revision_tests.rs"]
mod revision_tests;

#[cfg(test)]
#[path = "app_core_plugins_gui_tests.rs"]
mod plugins_gui_tests;

#[cfg(test)]
#[path = "app_core_plugins_qa_tests.rs"]
mod plugins_qa_tests;

#[cfg(test)]
#[path = "app_core_plugins_layout_tests.rs"]
mod plugins_layout_tests;

#[cfg(test)]
#[path = "app_core_plugins_vst3_tests.rs"]
mod plugins_vst3_tests;

#[cfg(test)]
#[path = "app_core_plugins_proxies_tests.rs"]
mod plugins_proxies_tests;

#[cfg(test)]
#[path = "app_core_plugins_real_tests.rs"]
mod plugins_real_tests;

#[cfg(test)]
#[path = "app_core_plugins_latency_tests.rs"]
mod plugins_latency_tests;

#[cfg(test)]
#[path = "app_core_plugins_sandbox_tests.rs"]
mod plugins_sandbox_tests;

#[cfg(test)]
#[path = "app_core_plugins_capture_tests.rs"]
mod plugins_capture_tests;

#[cfg(test)]
#[path = "app_core_plugins_polled_tests.rs"]
mod plugins_polled_tests;

#[cfg(test)]
#[path = "app_core_plugins_presets_tests.rs"]
mod plugins_presets_tests;

#[cfg(test)]
#[path = "app_core_plugin_learn_tests.rs"]
mod plugin_learn_tests;

#[cfg(test)]
#[path = "app_core_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "app_core_autorec_tests.rs"]
mod autorec_tests;

#[cfg(test)]
#[path = "app_core_clip_params_tests.rs"]
mod clip_params_tests;

#[cfg(test)]
#[path = "app_core_autoview_tests.rs"]
mod autoview_tests;

#[cfg(test)]
#[path = "app_core_song_tests.rs"]
mod song_tests;

#[cfg(test)]
#[path = "app_core_tab_editor_tests.rs"]
mod tab_editor_tests;

#[cfg(test)]
#[path = "app_core_practice_tests.rs"]
mod practice_tests;

#[cfg(test)]
#[path = "app_core_listen_tests.rs"]
mod listen_tests;

#[cfg(test)]
#[path = "app_core_chord_sheet_tests.rs"]
mod chord_sheet_tests;

#[cfg(test)]
#[path = "app_core_chord_trainer_tests.rs"]
mod chord_trainer_tests;

#[cfg(test)]
#[path = "app_core_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "app_core_vca_lane_tests.rs"]
mod vca_lane_tests;

#[cfg(test)]
#[path = "app_core_snapshots_tests.rs"]
mod snapshots_tests;

#[cfg(test)]
#[path = "app_core_snapshot_bounce_tests.rs"]
mod snapshot_bounce_tests;

#[cfg(test)]
#[path = "app_core_samples_tests.rs"]
mod samples_tests;

#[cfg(test)]
#[path = "app_core_drums_tests.rs"]
mod drums_tests;

#[cfg(test)]
#[path = "app_core_first_beat_tests.rs"]
mod first_beat_tests;

#[cfg(test)]
#[path = "app_core_instrument_tests.rs"]
mod instrument_tests;

#[cfg(test)]
#[path = "app_core_project_tests.rs"]
mod project_tests;

#[cfg(test)]
#[path = "app_core_slicer_tests.rs"]
mod slicer_tests;

#[cfg(test)]
#[path = "app_core_fx_tests.rs"]
mod fx_tests;

#[cfg(test)]
#[path = "app_core_analyser_tests.rs"]
mod analyser_tests;

#[cfg(test)]
#[path = "app_core_grain_view_tests.rs"]
mod grain_view_tests;

#[cfg(test)]
#[path = "app_core_observed_tests.rs"]
mod observed_tests;

#[cfg(test)]
#[path = "app_core_players_tests.rs"]
mod players_tests;

#[cfg(test)]
#[path = "app_core_stereo_tool_tests.rs"]
mod stereo_tool_tests;

#[cfg(test)]
#[path = "app_core_loudness_meter_tests.rs"]
mod loudness_meter_tests;

#[cfg(test)]
#[path = "app_core_character_tests.rs"]
mod character_tests;

#[cfg(test)]
#[path = "app_core_gain_tool_tests.rs"]
mod gain_tool_tests;

#[cfg(test)]
#[path = "app_core_setups_tests.rs"]
mod setups_tests;

#[cfg(test)]
#[path = "app_core_containers_tests.rs"]
mod containers_tests;

#[cfg(test)]
#[path = "app_core_combine_tests.rs"]
mod combine_tests;

#[cfg(test)]
#[path = "app_core_jacks_tests.rs"]
mod jacks_tests;

#[cfg(test)]
#[path = "app_core_macros_tests.rs"]
mod macros_tests;

#[cfg(test)]
#[path = "app_core_clipboard_tests.rs"]
mod clipboard_tests;

#[cfg(test)]
#[path = "app_core_os_clipboard_tests.rs"]
mod os_clipboard_tests;

#[cfg(test)]
#[path = "app_core_console_select_tests.rs"]
mod console_select_tests;

#[cfg(test)]
#[path = "app_core_master_select_tests.rs"]
mod master_select_tests;

#[cfg(test)]
#[path = "app_core_strips_tests.rs"]
mod strips_tests;

#[cfg(test)]
#[path = "app_core_master_keyboard_tests.rs"]
mod master_keyboard_tests;

#[cfg(test)]
#[path = "app_core_create_tests.rs"]
mod create_tests;

#[cfg(test)]
#[path = "app_core_track_color_tests.rs"]
mod track_color_tests;

#[cfg(test)]
#[path = "app_core_starter_tests.rs"]
mod starter_tests;

#[cfg(test)]
#[path = "app_core_browser_tests.rs"]
mod browser_tests;

#[cfg(test)]
#[path = "app_core_index_tests.rs"]
mod index_tests;

#[cfg(test)]
#[path = "app_core_library_tests.rs"]
mod library_tests;

#[cfg(test)]
#[path = "app_core_factory_build.rs"]
mod factory_build;

#[cfg(test)]
#[path = "app_core_factory_tests.rs"]
mod factory_tests;

#[cfg(test)]
#[path = "app_core_patches_tests.rs"]
mod patches_tests;

#[cfg(test)]
#[path = "app_core_ab_tests.rs"]
mod ab_tests;

#[cfg(test)]
#[path = "app_core_kick_bass_tests.rs"]
mod kick_bass_tests;

#[cfg(test)]
#[path = "app_core_midi_out_tests.rs"]
mod midi_out_tests;

#[cfg(test)]
#[path = "app_core_headphone_tests.rs"]
mod headphone_tests;

#[cfg(test)]
#[path = "app_core_sync_tests.rs"]
mod sync_tests;

#[cfg(test)]
#[path = "app_core_tempo_tests.rs"]
mod tempo_tests;

#[cfg(test)]
#[path = "app_core_launcher_drag_tests.rs"]
mod launcher_drag_tests;

#[cfg(test)]
#[path = "app_core_launcher_tests.rs"]
mod launcher_tests;

#[cfg(test)]
#[path = "app_core_marker_tests.rs"]
mod marker_tests;

#[cfg(test)]
#[path = "app_core_audio_edit_tests.rs"]
mod audio_edit_tests;

#[cfg(test)]
#[path = "app_core_inspector_tests.rs"]
mod inspector_tests;

#[cfg(test)]
#[path = "app_core_warp_tests.rs"]
mod warp_tests;

#[cfg(test)]
#[path = "app_core_audio_editor_tests.rs"]
mod audio_editor_tests;

#[cfg(test)]
#[path = "app_core_audition_tests.rs"]
mod audition_tests;

#[cfg(test)]
#[path = "app_core_keys_tests.rs"]
mod keys_tests;

#[cfg(test)]
#[path = "app_core_blind_tests.rs"]
mod blind_tests;

#[cfg(test)]
#[path = "app_core_reference_tests.rs"]
mod reference_tests;

#[cfg(test)]
#[path = "app_core_zone_tests.rs"]
mod zone_tests;

#[cfg(test)]
#[path = "app_core_jobs_tests.rs"]
mod jobs_tests;

#[cfg(test)]
#[path = "app_core_param_select_tests.rs"]
mod param_select_tests;

#[cfg(test)]
#[path = "app_core_edit_mode_tests.rs"]
mod edit_mode_tests;

#[cfg(test)]
#[path = "app_core_skin_tests.rs"]
mod skin_tests;
