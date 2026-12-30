//! The files the keyboard and workflow settings live in:
//! `keymap.json` (the user's changes over a profile, see [`atomik_ui::keymap::UserKeymap`]) and
//! `workflow.json` (the workflow preferences), both next to `settings.json`.
//!
//! - Loading is lenient. A missing file is the defaults. `keymap.json` that is not a JSON object
//!   is renamed `keymap.json.bad` (the same for `workflow.json`) and the defaults are used with a
//!   status message; entries of the wrong shape inside a readable file are skipped.
//! - Saving is atomic (a temporary file next to the target, then a rename) and canonical (sorted,
//!   no timestamps), so a crash never leaves half a file and an unchanged setting writes
//!   identical bytes.
//! - `workflow.json` keeps fields this build does not know (a newer build or a later step of the
//!   phase, such as the rack layout flags), so saving never drops them.

use crate::focus_follows::FocusFollows;
use crate::import_warp::{ImportDestination, ImportPlacement, ImportPosition, WarpImports};
use crate::master_keyboard::MasterKeyboard;
use crate::midi_file::MidiResolution;
use crate::performance::Performance;
use crate::record_over::{KeepEvents, RecordMode};
use atomik_model::ThinLevel;
use atomik_ui::keymap::UserKeymap;
use atomik_ui::skin::SkinId;
use atomik_ui::widget::KnobRange;
use atomik_ui::{LanguageChoice, ThemeChoice};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The user keymap file name.
pub const KEYMAP_FILE: &str = "keymap.json";
/// The workflow preferences file name.
pub const WORKFLOW_FILE: &str = "workflow.json";

/// The keymap file next to a settings file.
pub fn keymap_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name(KEYMAP_FILE)
}

/// The workflow file next to a settings file.
pub fn workflow_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name(WORKFLOW_FILE)
}

/// A loaded value and what to tell the user about it, if anything.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded<T> {
    /// The value (the defaults when the file was missing or unusable).
    pub value: T,
    /// A message for the status bar.
    pub status: Option<String>,
}

/// Workflow preferences: what is saved in `workflow.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkflowPrefs {
    /// Creating a device wires it up (device, channel, song track, keyboard target) in one step
    /// (default on).
    pub auto_route: bool,
    /// The device browser stays open after creating a device (default off).
    pub create_keeps_browser_open: bool,
    /// Views follow the playhead while playing.
    pub follow_song: bool,
    /// The arrangement shows the automation lane of the parameter being touched (default off).
    pub follow_selection: bool,
    /// Buttons show a short help text after the pointer rests on them (default on).
    pub show_tooltips: bool,
    /// The rack is shown (the F6 layout flag; view state, not part of the project).
    pub rack_visible: bool,
    /// The one-time notice of the keys that moved with the standard keymap was shown.
    pub keys_notice_seen: bool,
    /// The library folder the user chose (`None`: the default, see
    /// [`crate::settings::default_library_dir`]).
    pub library_folder: Option<PathBuf>,
    /// Minutes between autosave snapshots of a changed project (0: off, default 5).
    pub autosave_minutes: u32,
    /// Start with the song that was open last time, when no project is named on the command
    /// line (default off).
    pub open_last_project: bool,
    /// The start screen (new song, templates, recent songs) shows when the app starts with no
    /// project to open (default on).
    pub show_start_screen: bool,
    /// The "Guided tours" card shows in the strip of the start screen (default on;
    /// Help > First Song Tour starts the guide either way).
    pub show_guide_card: bool,
    /// A guided tour was closed or finished: the card is not offered again by itself (default
    /// off; Help starts either tour at any time, and ticking the card's check box offers it again).
    pub guide_tour_closed: bool,
    /// Stop returns the playhead to where playback started; a second Stop goes to the start
    /// (default off).
    pub return_to_start_on_stop: bool,
    /// What a finished MIDI take does with the clips already on its lane (default Replace).
    pub record_mode: RecordMode,
    /// What a note edit does with notes that start past their clip's end (default Keep).
    pub keep_events: KeepEvents,
    /// Which imported audio files are warped to the song tempo (default Loops only).
    pub warp_imports: WarpImports,
    /// Where audio files dropped into the arrangement start.
    pub import_placement: ImportPlacement,
    /// Which track File > Import Audio puts files on (default: the selected audio track, else new
    /// tracks).
    pub import_destination: ImportDestination,
    /// Where File > Import Audio starts the files (default: at the playhead).
    pub import_position: ImportPosition,
    /// The stretch mode a freshly imported audio clip is warped with (default Beats).
    pub import_warp_mode: atomik_model::WarpMode,
    /// Whether the tempo of an imported file is detected from its metadata and its length
    /// (default on).
    pub import_detect_tempo: bool,
    /// Which octave number middle C (note 60) carries in every note name (default C4).
    pub middle_c: atomik_core::MiddleC,
    /// How the master keyboard picks its track (default Standard: it follows the selection).
    pub master_keyboard: MasterKeyboard,
    /// Which of the two foci of the open songs (Play and Input) go to the song you work in
    /// (default Both).
    pub focus_follows: FocusFollows,
    /// The colour theme: dark, light, or whichever the operating system uses (default dark).
    pub theme: ThemeChoice,
    /// The theme in use when it is not one of the three choices above: `synthwave`, or
    /// `user:<file>` for a theme of the themes folder (empty: the choice above decides). A theme
    /// that is gone falls back to the choice.
    pub theme_id: String,
    /// The size of every window's content in percent: 75 to 200 in steps of 25 (default 100).
    pub app_zoom: u16,
    /// The skin a new device gets when its type has it (`None`, the default: the standard
    /// panel). Songs that are loaded keep their own.
    pub new_device_skin: Option<SkinId>,
    /// The skin last chosen on an instrument of each type (type id to skin id, or `standard`):
    /// what a new one of that type gets before `new_device_skin`.
    pub instrument_skins: BTreeMap<String, String>,
    /// How far a knob or fader has to be dragged to sweep its range (default Normal).
    pub knob_range: KnobRange,
    /// Hovering any control shows its name and value (default off: only an automated or driven
    /// control says so).
    pub value_tooltips: bool,
    /// How hard recorded and drawn automation is thinned (default Normal, 0.5 % of the range).
    pub automation_thinning: ThinLevel,
    /// A new track takes the next colour of the palette (default off).
    pub auto_color: bool,
    /// The ticks per quarter note of the MIDI files File > Export MIDI writes (default the
    /// native 15 360).
    pub midi_resolution: MidiResolution,
    /// The project File > New opens instead of the starter project (set by File > New from
    /// Template > Use Song as Default Song; `None`: the starter project).
    pub default_song: Option<PathBuf>,
    /// The folder the session scratch bundle (the audio of a song that has no folder yet) is
    /// made in (`None`: the OS temporary folder).
    pub scratch_folder: Option<PathBuf>,
    /// The folder holding the `ffmpeg` and `ffprobe` programs video uses (`None`: search the
    /// system path).
    pub ffmpeg_folder: Option<PathBuf>,
    /// What Reverse Clips does with the notes of a clip when no mode is named (default: each
    /// note mirrors as a bar).
    pub reverse_mode: ReverseMode,
    /// How many automatic versions of a project a save keeps (1 to [`MAX_KEEP_VERSIONS`],
    /// default 20; named and protected versions are never pruned).
    pub keep_versions: u32,
    /// The frame rate, render size and automatic worker count (default Auto: Low power on a
    /// machine with four or fewer logical CPUs; see [`crate::performance`]).
    pub performance: Performance,
    /// The answer to "Check for new versions once a day?": `None` until the user answers (the
    /// program then makes no request), `Some(true)` for Yes, `Some(false)` for No.
    pub update_check: Option<bool>,
    /// The language of the interface: the system's (default), or one of the program's.
    pub language: LanguageChoice,
    /// The level the file browser's previews play at, in dB ([`MIN_PREVIEW_DB`] to
    /// [`MAX_PREVIEW_DB`], default 0): audio files, patches and clips.
    pub preview_db: f32,
    /// The folder every saved project is also copied into (`None`: no backup copies).
    pub backup_folder: Option<PathBuf>,
    /// How many backup copies of a project stay (1 to [`MAX_BACKUP_KEEP`], default 10).
    pub backup_keep: u32,
    /// Whether a backup copy brings the audio the project uses (default on).
    pub backup_audio: bool,
    /// The webcam controller's settings.
    pub camera: CameraPrefs,
    /// How Separate Stems makes the stems: the built-in split (default) or the Spleeter model.
    pub stems_method: atomik_ui::StemsMethod,
    /// Fields this build does not know, kept as they were.
    pub extra: BTreeMap<String, Value>,
}

/// Which hand turns the knob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HandChoice {
    /// Either hand.
    #[default]
    Either,
    /// Only the left hand.
    Left,
    /// Only the right hand.
    Right,
}

impl HandChoice {
    /// Every choice, in button order.
    pub const ALL: [HandChoice; 3] = [HandChoice::Either, HandChoice::Left, HandChoice::Right];

    /// The id used in `workflow.json`.
    pub fn id(self) -> &'static str {
        match self {
            HandChoice::Either => "either",
            HandChoice::Left => "left",
            HandChoice::Right => "right",
        }
    }

    /// The choice with this id.
    pub fn from_id(id: &str) -> Option<HandChoice> {
        HandChoice::ALL.into_iter().find(|m| m.id() == id)
    }

    /// The text on the settings button.
    pub fn label(self) -> &'static str {
        match self {
            HandChoice::Either => "Either",
            HandChoice::Left => "Left",
            HandChoice::Right => "Right",
        }
    }

    /// Whether a hand the model labels `letter` (`L` or `R`) may turn the knob.
    pub fn allows(self, letter: char) -> bool {
        match self {
            HandChoice::Either => true,
            HandChoice::Left => letter == 'L',
            HandChoice::Right => letter == 'R',
        }
    }
}

/// What the camera does with the hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraMode {
    /// A pinch and a twist turn the last clicked knob (the default).
    #[default]
    Knob,
    /// The camera is a MIDI controller named Camera: its messages can be mapped to anything.
    Midi,
    /// Both: the twist turns the clicked knob and the other controls send MIDI (the twist
    /// controller is not sent, so one gesture never drives two targets).
    Both,
}

impl CameraMode {
    /// Every mode, in button order.
    pub const ALL: [CameraMode; 3] = [CameraMode::Knob, CameraMode::Midi, CameraMode::Both];

    /// The id used in `workflow.json`.
    pub fn id(self) -> &'static str {
        match self {
            CameraMode::Knob => "knob",
            CameraMode::Midi => "midi",
            CameraMode::Both => "both",
        }
    }

    /// The mode with this id.
    pub fn from_id(id: &str) -> Option<CameraMode> {
        CameraMode::ALL.into_iter().find(|m| m.id() == id)
    }

    /// The text on the settings button.
    pub fn label(self) -> &'static str {
        match self {
            CameraMode::Knob => "Turn clicked knob",
            CameraMode::Midi => "MIDI controller",
            CameraMode::Both => "Both",
        }
    }

    /// Whether a pinch and a twist turn the clicked knob in this mode.
    pub fn turns_knob(self) -> bool {
        matches!(self, CameraMode::Knob | CameraMode::Both)
    }

    /// Whether the camera sends its MIDI controls in this mode.
    pub fn sends_midi(self) -> bool {
        matches!(self, CameraMode::Midi | CameraMode::Both)
    }
}

/// The least a full turn of the twist may be, in degrees (a calibration of a short wrist twist
/// goes this low).
pub const MIN_FULL_TURN: u16 = 30;
/// The most a full turn of the twist may be, in degrees.
pub const MAX_FULL_TURN: u16 = 360;
/// The least the pinch sensitivity may be, in percent.
pub const MIN_SENSITIVITY: u16 = 50;
/// The most the pinch sensitivity may be, in percent.
pub const MAX_SENSITIVITY: u16 = 150;
/// The least twist dead zone, in tenths of a degree.
pub const MIN_DEAD_ZONE: u16 = 5;
/// The most twist dead zone, in tenths of a degree.
pub const MAX_DEAD_ZONE: u16 = 60;

/// The webcam controller's settings (saved in `workflow.json` under `camera`, never in a
/// project).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraPrefs {
    /// The camera to use (`None`: the first one).
    pub camera: Option<String>,
    /// Which hand turns the knob.
    pub hand: HandChoice,
    /// The twist of a whole range, in degrees ([`MIN_FULL_TURN`] to [`MAX_FULL_TURN`], default
    /// 150: about what a wrist turns from one side to the other). Calibration measures it.
    pub full_turn: u16,
    /// A twist smaller than this is held back, in tenths of a degree ([`MIN_DEAD_ZONE`] to
    /// [`MAX_DEAD_ZONE`], default 15). Calibration sets it from how much a still hand shakes.
    pub dead_zone: u16,
    /// The twist turns the other way (calibration sets it when twisting right reads as left).
    pub reverse: bool,
    /// A hand near the camera turns the knob finer (default on).
    pub fine: bool,
    /// How easily a pinch is seen, in percent of the default thresholds ([`MIN_SENSITIVITY`] to
    /// [`MAX_SENSITIVITY`], default 100).
    pub sensitivity: u16,
    /// The camera preview box shows while the camera is on (default on).
    pub preview: bool,
    /// What the hands do (default: turn the clicked knob).
    pub mode: CameraMode,
    /// The pinch and open palm notes also play the selected instrument, as a keyboard would
    /// (default off: the camera is a controller, not an instrument, so a track listening to
    /// all inputs never gets its notes).
    pub play_notes: bool,
    /// The command each gesture runs (default: none, so nothing happens by surprise; see
    /// [`crate::camera_gestures`]). Saved only when it has a row.
    pub gestures: Vec<crate::camera_gestures::GestureBinding>,
}

impl Default for CameraPrefs {
    fn default() -> Self {
        Self {
            camera: None,
            hand: HandChoice::Either,
            full_turn: 150,
            dead_zone: 15,
            reverse: false,
            fine: true,
            sensitivity: 100,
            preview: true,
            mode: CameraMode::Knob,
            play_notes: false,
            gestures: Vec::new(),
        }
    }
}

impl CameraPrefs {
    /// The prefs of a `camera` object, bad or missing fields taking their defaults.
    fn from_value(value: Option<&Value>) -> CameraPrefs {
        let defaults = CameraPrefs::default();
        let Some(obj) = value.and_then(Value::as_object) else {
            return defaults;
        };
        let number = |name: &str, min: u16, max: u16, default: u16| {
            obj.get(name)
                .and_then(Value::as_u64)
                .map_or(default, |n| n.clamp(u64::from(min), u64::from(max)) as u16)
        };
        CameraPrefs {
            camera: obj
                .get("camera")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty() && c.len() <= 200 && !c.chars().any(char::is_control))
                .map(str::to_owned),
            hand: obj
                .get("hand")
                .and_then(Value::as_str)
                .and_then(HandChoice::from_id)
                .unwrap_or(defaults.hand),
            full_turn: number(
                "full_turn",
                MIN_FULL_TURN,
                MAX_FULL_TURN,
                defaults.full_turn,
            ),
            dead_zone: number(
                "dead_zone",
                MIN_DEAD_ZONE,
                MAX_DEAD_ZONE,
                defaults.dead_zone,
            ),
            reverse: obj
                .get("reverse")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.reverse),
            fine: obj
                .get("fine")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.fine),
            sensitivity: number(
                "sensitivity",
                MIN_SENSITIVITY,
                MAX_SENSITIVITY,
                defaults.sensitivity,
            ),
            preview: obj
                .get("preview")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.preview),
            mode: obj
                .get("mode")
                .and_then(Value::as_str)
                .and_then(CameraMode::from_id)
                .unwrap_or(defaults.mode),
            play_notes: obj
                .get("play_notes")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.play_notes),
            gestures: obj
                .get("gestures")
                .and_then(Value::as_array)
                .map(|rows| gesture_rows(rows))
                .unwrap_or_default(),
        }
    }

    /// The `camera` object of `workflow.json`.
    fn to_value(&self) -> Value {
        let mut map = Map::new();
        if let Some(camera) = &self.camera {
            map.insert("camera".into(), Value::String(camera.clone()));
        }
        map.insert("hand".into(), Value::String(self.hand.id().into()));
        map.insert("full_turn".into(), Value::from(self.full_turn));
        map.insert("dead_zone".into(), Value::from(self.dead_zone));
        map.insert("reverse".into(), Value::Bool(self.reverse));
        map.insert("fine".into(), Value::Bool(self.fine));
        map.insert("sensitivity".into(), Value::from(self.sensitivity));
        map.insert("preview".into(), Value::Bool(self.preview));
        map.insert("mode".into(), Value::String(self.mode.id().into()));
        map.insert("play_notes".into(), Value::Bool(self.play_notes));
        if !self.gestures.is_empty() {
            let rows = self
                .gestures
                .iter()
                .map(|b| {
                    let mut row = Map::new();
                    row.insert("gesture".into(), Value::String(b.gesture.id().into()));
                    row.insert("hand".into(), Value::String(b.hand.id().into()));
                    row.insert("command".into(), Value::String(b.command.clone()));
                    Value::Object(row)
                })
                .collect();
            map.insert("gestures".into(), Value::Array(rows));
        }
        Value::Object(map)
    }
}

/// The rows of a `gestures` array: a row that is not a known gesture of a known hand with a
/// sane command id is dropped, and so is everything past the limit.
fn gesture_rows(rows: &[Value]) -> Vec<crate::camera_gestures::GestureBinding> {
    rows.iter()
        .filter_map(|row| {
            let row = row.as_object()?;
            let gesture = atomik_model::CameraGesture::from_id(row.get("gesture")?.as_str()?)?;
            let hand = HandChoice::from_id(row.get("hand")?.as_str()?)?;
            let command = row.get("command")?.as_str()?;
            (!command.is_empty()
                && command.chars().count() <= atomik_model::MAX_COMMAND_CHARS
                && !command.chars().any(char::is_control))
            .then(|| crate::camera_gestures::GestureBinding {
                gesture,
                hand,
                command: command.to_owned(),
            })
        })
        .take(crate::camera_gestures::MAX_ROWS)
        .collect()
}

/// How many automatic versions a save keeps when the preference is not set.
pub const DEFAULT_KEEP_VERSIONS: u32 = 20;
/// How many backup copies of a project stay when the preference is not set.
pub const DEFAULT_BACKUP_KEEP: u32 = 10;
/// The most backup copies of a project the preference allows.
pub const MAX_BACKUP_KEEP: u32 = atomik_audio_file::MAX_BACKUPS as u32;
/// The most automatic versions the preference may ask for.
pub const MAX_KEEP_VERSIONS: u32 = 1000;
/// The quietest preview level, in dB.
pub const MIN_PREVIEW_DB: f32 = atomik_ui::PREVIEW_DB_MIN;
/// The loudest preview level, in dB.
pub const MAX_PREVIEW_DB: f32 = atomik_ui::PREVIEW_DB_MAX;

/// How Reverse Clips treats notes when the command names no mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReverseMode {
    /// Each note is mirrored as a bar on the piano roll: its end becomes its start.
    #[default]
    Bars,
    /// Only the starts are mirrored and every note keeps its length.
    Starts,
}

impl ReverseMode {
    /// Every choice.
    pub const ALL: [ReverseMode; 2] = [ReverseMode::Bars, ReverseMode::Starts];

    /// The id used in `workflow.json`.
    pub fn id(self) -> &'static str {
        match self {
            ReverseMode::Bars => "bars",
            ReverseMode::Starts => "starts",
        }
    }

    /// The choice with this id.
    pub fn from_id(id: &str) -> Option<ReverseMode> {
        ReverseMode::ALL.into_iter().find(|m| m.id() == id)
    }

    /// The text on the settings button.
    pub fn label(self) -> &'static str {
        match self {
            ReverseMode::Bars => "Notes as bars",
            ReverseMode::Starts => "Note starts",
        }
    }

    /// Whether notes mirror as bars.
    pub fn graphical(self) -> bool {
        self == ReverseMode::Bars
    }

    /// The other choice.
    pub fn next(self) -> ReverseMode {
        match self {
            ReverseMode::Bars => ReverseMode::Starts,
            ReverseMode::Starts => ReverseMode::Bars,
        }
    }
}

/// The application zoom steps, in percent.
pub const ZOOM_STEPS: [u16; 6] = [75, 100, 125, 150, 175, 200];

/// `percent` as the nearest zoom step (the saved value of a hand-edited file may be anything).
pub fn nearest_zoom(percent: u64) -> u16 {
    ZOOM_STEPS
        .into_iter()
        .min_by_key(|s| u64::from(*s).abs_diff(percent))
        .unwrap_or(100)
}

impl Default for WorkflowPrefs {
    fn default() -> Self {
        Self {
            auto_route: true,
            create_keeps_browser_open: false,
            follow_song: false,
            follow_selection: false,
            show_tooltips: true,
            rack_visible: true,
            keys_notice_seen: false,
            library_folder: None,
            autosave_minutes: 5,
            open_last_project: false,
            show_start_screen: true,
            show_guide_card: true,
            guide_tour_closed: false,
            return_to_start_on_stop: false,
            record_mode: RecordMode::default(),
            keep_events: KeepEvents::default(),
            warp_imports: WarpImports::default(),
            import_placement: ImportPlacement::default(),
            import_destination: ImportDestination::default(),
            import_position: ImportPosition::default(),
            import_warp_mode: atomik_model::WarpMode::Beats,
            import_detect_tempo: true,
            middle_c: atomik_core::MiddleC::default(),
            master_keyboard: MasterKeyboard::default(),
            focus_follows: FocusFollows::default(),
            theme: ThemeChoice::default(),
            theme_id: String::new(),
            app_zoom: 100,
            new_device_skin: None,
            instrument_skins: BTreeMap::new(),
            knob_range: KnobRange::default(),
            value_tooltips: false,
            automation_thinning: ThinLevel::default(),
            auto_color: false,
            midi_resolution: MidiResolution::default(),
            default_song: None,
            scratch_folder: None,
            ffmpeg_folder: None,
            reverse_mode: ReverseMode::default(),
            keep_versions: DEFAULT_KEEP_VERSIONS,
            performance: Performance::default(),
            update_check: None,
            language: LanguageChoice::System,
            preview_db: 0.0,
            backup_folder: None,
            backup_keep: DEFAULT_BACKUP_KEEP,
            backup_audio: true,
            camera: CameraPrefs::default(),
            stems_method: atomik_ui::StemsMethod::Builtin,
            extra: BTreeMap::new(),
        }
    }
}

/// The text field `name` of a preferences object as a path (`None` when absent, not text, or
/// empty).
fn path_field(obj: &Map<String, Value>, name: &str) -> Option<PathBuf> {
    obj.get(name)
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

impl WorkflowPrefs {
    /// Parses `workflow.json` leniently: a missing or wrongly typed field takes its default,
    /// unknown fields are kept. An error means the text is not a JSON object.
    pub fn from_json(text: &str) -> Result<WorkflowPrefs, String> {
        let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let obj = value
            .as_object()
            .ok_or_else(|| "the workflow file must be a JSON object".to_string())?;
        let defaults = WorkflowPrefs::default();
        let flag =
            |name: &str, default: bool| obj.get(name).and_then(Value::as_bool).unwrap_or(default);
        Ok(WorkflowPrefs {
            auto_route: flag("auto_route", defaults.auto_route),
            create_keeps_browser_open: flag(
                "create_keeps_browser_open",
                defaults.create_keeps_browser_open,
            ),
            follow_song: flag("follow_song", defaults.follow_song),
            follow_selection: flag("follow_selection", defaults.follow_selection),
            show_tooltips: flag("show_tooltips", defaults.show_tooltips),
            rack_visible: flag("rack_visible", defaults.rack_visible),
            keys_notice_seen: flag("keys_notice_seen", defaults.keys_notice_seen),
            library_folder: obj
                .get("library_folder")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
                .map(PathBuf::from),
            autosave_minutes: obj
                .get("autosave_minutes")
                .and_then(Value::as_u64)
                .map_or(defaults.autosave_minutes, |m| m.min(240) as u32),
            open_last_project: flag("open_last_project", defaults.open_last_project),
            show_start_screen: flag("show_start_screen", defaults.show_start_screen),
            show_guide_card: flag("show_guide_card", defaults.show_guide_card),
            guide_tour_closed: flag("guide_tour_closed", defaults.guide_tour_closed),
            return_to_start_on_stop: flag(
                "return_to_start_on_stop",
                defaults.return_to_start_on_stop,
            ),
            record_mode: obj
                .get("record_mode")
                .and_then(Value::as_str)
                .and_then(RecordMode::from_id)
                .unwrap_or(defaults.record_mode),
            keep_events: obj
                .get("keep_events")
                .and_then(Value::as_str)
                .and_then(KeepEvents::from_id)
                .unwrap_or(defaults.keep_events),
            warp_imports: obj
                .get("warp_imports")
                .and_then(Value::as_str)
                .and_then(WarpImports::from_id)
                .unwrap_or(defaults.warp_imports),
            import_placement: obj
                .get("import_placement")
                .and_then(Value::as_str)
                .and_then(ImportPlacement::from_id)
                .unwrap_or(defaults.import_placement),
            import_destination: obj
                .get("import_destination")
                .and_then(Value::as_str)
                .and_then(ImportDestination::from_id)
                .unwrap_or(defaults.import_destination),
            import_position: obj
                .get("import_position")
                .and_then(Value::as_str)
                .and_then(ImportPosition::from_id)
                .unwrap_or(defaults.import_position),
            import_warp_mode: obj
                .get("import_warp_mode")
                .and_then(Value::as_str)
                .and_then(atomik_model::WarpMode::from_id)
                .unwrap_or(defaults.import_warp_mode),
            import_detect_tempo: obj
                .get("import_detect_tempo")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.import_detect_tempo),
            middle_c: obj
                .get("middle_c")
                .and_then(Value::as_str)
                .and_then(atomik_core::MiddleC::from_id)
                .unwrap_or(defaults.middle_c),
            master_keyboard: obj
                .get("master_keyboard")
                .and_then(Value::as_str)
                .and_then(MasterKeyboard::from_id)
                .unwrap_or(defaults.master_keyboard),
            focus_follows: obj
                .get("focus_follows")
                .and_then(Value::as_str)
                .and_then(FocusFollows::from_id)
                .unwrap_or(defaults.focus_follows),
            theme: obj
                .get("theme")
                .and_then(Value::as_str)
                .and_then(ThemeChoice::from_id)
                .unwrap_or(defaults.theme),
            theme_id: obj
                .get("theme_id")
                .and_then(Value::as_str)
                .filter(|id| id.len() <= 80 && !id.chars().any(char::is_control))
                .map(str::to_owned)
                .unwrap_or_default(),
            app_zoom: obj
                .get("app_zoom")
                .and_then(Value::as_u64)
                .map_or(defaults.app_zoom, nearest_zoom),
            new_device_skin: obj
                .get("new_device_skin")
                .and_then(Value::as_str)
                .and_then(SkinId::from_id)
                .filter(|s| s.shared()),
            instrument_skins: obj
                .get("instrument_skins")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect(),
            knob_range: obj
                .get("knob_range")
                .and_then(Value::as_str)
                .and_then(KnobRange::from_id)
                .unwrap_or(defaults.knob_range),
            value_tooltips: flag("value_tooltips", defaults.value_tooltips),
            automation_thinning: obj
                .get("automation_thinning")
                .and_then(Value::as_str)
                .and_then(ThinLevel::from_id)
                .unwrap_or(defaults.automation_thinning),
            auto_color: flag("auto_color", defaults.auto_color),
            midi_resolution: obj
                .get("midi_resolution")
                .and_then(Value::as_str)
                .and_then(MidiResolution::from_id)
                .unwrap_or(defaults.midi_resolution),
            default_song: path_field(obj, "default_song"),
            scratch_folder: path_field(obj, "scratch_folder"),
            ffmpeg_folder: path_field(obj, "ffmpeg_folder"),
            reverse_mode: obj
                .get("reverse_mode")
                .and_then(Value::as_str)
                .and_then(ReverseMode::from_id)
                .unwrap_or(defaults.reverse_mode),
            keep_versions: obj
                .get("keep_versions")
                .and_then(Value::as_u64)
                .map_or(defaults.keep_versions, |n| {
                    n.clamp(1, u64::from(MAX_KEEP_VERSIONS)) as u32
                }),
            performance: obj
                .get("performance")
                .and_then(Value::as_str)
                .and_then(Performance::from_id)
                .unwrap_or(defaults.performance),
            update_check: obj.get("update_check").and_then(Value::as_bool),
            language: obj
                .get("language")
                .and_then(Value::as_str)
                .map_or(LanguageChoice::System, LanguageChoice::from_code),
            preview_db: obj
                .get("preview_db")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
                .map_or(defaults.preview_db, |v| {
                    (v as f32).clamp(MIN_PREVIEW_DB, MAX_PREVIEW_DB).round()
                }),
            backup_folder: path_field(obj, "backup_folder"),
            backup_keep: obj
                .get("backup_keep")
                .and_then(Value::as_u64)
                .map_or(defaults.backup_keep, |n| {
                    n.clamp(1, u64::from(MAX_BACKUP_KEEP)) as u32
                }),
            backup_audio: flag("backup_audio", defaults.backup_audio),
            camera: CameraPrefs::from_value(obj.get("camera")),
            stems_method: obj
                .get("stems_method")
                .and_then(Value::as_str)
                .and_then(atomik_ui::StemsMethod::from_id)
                .unwrap_or_default(),
            extra: obj
                .iter()
                .filter(|(k, _)| {
                    !matches!(
                        k.as_str(),
                        "auto_route"
                            | "show_tooltips"
                            | "create_keeps_browser_open"
                            | "follow_song"
                            | "follow_selection"
                            | "rack_visible"
                            | "keys_notice_seen"
                            | "library_folder"
                            | "autosave_minutes"
                            | "open_last_project"
                            | "show_start_screen"
                            | "show_guide_card"
                            | "guide_tour_closed"
                            | "return_to_start_on_stop"
                            | "record_mode"
                            | "keep_events"
                            | "warp_imports"
                            | "import_placement"
                            | "import_destination"
                            | "import_position"
                            | "import_warp_mode"
                            | "import_detect_tempo"
                            | "middle_c"
                            | "master_keyboard"
                            | "focus_follows"
                            | "theme"
                            | "theme_id"
                            | "app_zoom"
                            | "new_device_skin"
                            | "instrument_skins"
                            | "knob_range"
                            | "value_tooltips"
                            | "automation_thinning"
                            | "auto_color"
                            | "midi_resolution"
                            | "default_song"
                            | "scratch_folder"
                            | "ffmpeg_folder"
                            | "reverse_mode"
                            | "keep_versions"
                            | "performance"
                            | "update_check"
                            | "language"
                            | "preview_db"
                            | "backup_folder"
                            | "backup_keep"
                            | "backup_audio"
                            | "camera"
                            | "stems_method"
                    )
                })
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        })
    }

    /// The canonical text: the known fields in a fixed order, then the unknown ones sorted.
    pub fn to_json(&self) -> String {
        let mut map = Map::new();
        map.insert("auto_route".into(), Value::Bool(self.auto_route));
        map.insert(
            "create_keeps_browser_open".into(),
            Value::Bool(self.create_keeps_browser_open),
        );
        map.insert("follow_song".into(), Value::Bool(self.follow_song));
        map.insert(
            "follow_selection".into(),
            Value::Bool(self.follow_selection),
        );
        map.insert("show_tooltips".into(), Value::Bool(self.show_tooltips));
        map.insert("rack_visible".into(), Value::Bool(self.rack_visible));
        map.insert(
            "keys_notice_seen".into(),
            Value::Bool(self.keys_notice_seen),
        );
        map.insert(
            "autosave_minutes".into(),
            Value::from(self.autosave_minutes),
        );
        map.insert(
            "open_last_project".into(),
            Value::Bool(self.open_last_project),
        );
        map.insert(
            "show_start_screen".into(),
            Value::Bool(self.show_start_screen),
        );
        map.insert("show_guide_card".into(), Value::Bool(self.show_guide_card));
        map.insert(
            "guide_tour_closed".into(),
            Value::Bool(self.guide_tour_closed),
        );
        map.insert(
            "return_to_start_on_stop".into(),
            Value::Bool(self.return_to_start_on_stop),
        );
        map.insert(
            "record_mode".into(),
            Value::String(self.record_mode.id().into()),
        );
        map.insert(
            "keep_events".into(),
            Value::String(self.keep_events.id().into()),
        );
        map.insert(
            "warp_imports".into(),
            Value::String(self.warp_imports.id().into()),
        );
        map.insert(
            "import_placement".into(),
            Value::String(self.import_placement.id().into()),
        );
        map.insert(
            "import_destination".into(),
            Value::String(self.import_destination.id().into()),
        );
        map.insert(
            "import_position".into(),
            Value::String(self.import_position.id().into()),
        );
        map.insert(
            "import_warp_mode".into(),
            Value::String(self.import_warp_mode.id().into()),
        );
        map.insert(
            "import_detect_tempo".into(),
            Value::Bool(self.import_detect_tempo),
        );
        map.insert("middle_c".into(), Value::String(self.middle_c.id().into()));
        map.insert(
            "master_keyboard".into(),
            Value::String(self.master_keyboard.id().into()),
        );
        map.insert(
            "focus_follows".into(),
            Value::String(self.focus_follows.id().into()),
        );
        map.insert("theme".into(), Value::String(self.theme.id().into()));
        if !self.theme_id.is_empty() {
            map.insert("theme_id".into(), Value::String(self.theme_id.clone()));
        }
        map.insert("app_zoom".into(), Value::from(self.app_zoom));
        if let Some(skin) = self.new_device_skin {
            map.insert("new_device_skin".into(), Value::String(skin.id().into()));
        }
        if !self.instrument_skins.is_empty() {
            let skins = self.instrument_skins.iter();
            map.insert(
                "instrument_skins".into(),
                Value::Object(skins.map(|(k, v)| (k.clone(), v.clone().into())).collect()),
            );
        }
        map.insert(
            "knob_range".into(),
            Value::String(self.knob_range.id().into()),
        );
        map.insert("value_tooltips".into(), Value::Bool(self.value_tooltips));
        map.insert(
            "automation_thinning".into(),
            Value::String(self.automation_thinning.id().into()),
        );
        map.insert("auto_color".into(), Value::Bool(self.auto_color));
        map.insert(
            "reverse_mode".into(),
            Value::String(self.reverse_mode.id().into()),
        );
        map.insert(
            "midi_resolution".into(),
            Value::String(self.midi_resolution.id().into()),
        );
        map.insert("keep_versions".into(), Value::from(self.keep_versions));
        map.insert(
            "performance".into(),
            Value::String(self.performance.id().into()),
        );
        if let Some(answer) = self.update_check {
            map.insert("update_check".into(), Value::Bool(answer));
        }
        if self.language != LanguageChoice::System {
            map.insert(
                "language".into(),
                Value::String(self.language.code().into()),
            );
        }
        map.insert("preview_db".into(), Value::from(f64::from(self.preview_db)));
        map.insert("backup_keep".into(), Value::from(self.backup_keep));
        map.insert("backup_audio".into(), Value::Bool(self.backup_audio));
        map.insert("camera".into(), self.camera.to_value());
        if self.stems_method != atomik_ui::StemsMethod::Builtin {
            map.insert(
                "stems_method".into(),
                Value::String(self.stems_method.id().into()),
            );
        }
        if let Some(folder) = &self.library_folder {
            map.insert(
                "library_folder".into(),
                Value::String(folder.to_string_lossy().into_owned()),
            );
        }
        for (name, path) in [
            ("default_song", &self.default_song),
            ("scratch_folder", &self.scratch_folder),
            ("ffmpeg_folder", &self.ffmpeg_folder),
            ("backup_folder", &self.backup_folder),
        ] {
            if let Some(path) = path {
                map.insert(
                    name.into(),
                    Value::String(path.to_string_lossy().into_owned()),
                );
            }
        }
        for (k, v) in &self.extra {
            map.insert(k.clone(), v.clone());
        }
        // Plain data with string keys: serialization cannot fail.
        let mut text = serde_json::to_string_pretty(&Value::Object(map)).expect("prefs serialize");
        text.push('\n');
        text
    }
}

/// Writes `text` to `path` atomically: a temporary file in the same folder, then a rename.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    crate::recovery::atomic_write(path, text.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()))
}

use crate::recovery::quarantine;

fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn unusable(path: &Path, why: &str) -> String {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    match quarantine(path) {
        Some(bad) => format!(
            "{name} could not be read ({why}); it was kept as {} and the defaults are used",
            bad.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        ),
        None => format!("{name} could not be read ({why}); the defaults are used"),
    }
}

/// Loads `keymap.json`: the defaults when missing, the defaults and a message when unusable
/// (the file is renamed `.bad`), the entries that are usable otherwise.
pub fn load_user_keymap(path: &Path) -> Loaded<UserKeymap> {
    let text = match read(path) {
        Ok(Some(t)) => t,
        Ok(None) => {
            return Loaded {
                value: UserKeymap::default(),
                status: None,
            };
        }
        Err(e) => {
            return Loaded {
                value: UserKeymap::default(),
                status: Some(e),
            };
        }
    };
    match UserKeymap::from_json(&text) {
        Ok((user, notes)) => Loaded {
            value: user,
            status: (!notes.is_empty()).then(|| format!("keymap.json: {}", notes.join("; "))),
        },
        Err(why) => Loaded {
            value: UserKeymap::default(),
            status: Some(unusable(path, &why)),
        },
    }
}

/// Saves `keymap.json` (atomic, canonical).
pub fn save_user_keymap(path: &Path, user: &UserKeymap) -> Result<(), String> {
    write_atomic(path, &user.to_json())
}

/// Loads `workflow.json` (see [`load_user_keymap`] for the rules).
pub fn load_workflow(path: &Path) -> Loaded<WorkflowPrefs> {
    let text = match read(path) {
        Ok(Some(t)) => t,
        Ok(None) => {
            return Loaded {
                value: WorkflowPrefs::default(),
                status: None,
            };
        }
        Err(e) => {
            return Loaded {
                value: WorkflowPrefs::default(),
                status: Some(e),
            };
        }
    };
    match WorkflowPrefs::from_json(&text) {
        Ok(p) => Loaded {
            value: p,
            status: None,
        },
        Err(why) => Loaded {
            value: WorkflowPrefs::default(),
            status: Some(unusable(path, &why)),
        },
    }
}

/// Saves `workflow.json` (atomic, canonical).
pub fn save_workflow(path: &Path, prefs: &WorkflowPrefs) -> Result<(), String> {
    write_atomic(path, &prefs.to_json())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_ui::keymap::{BindingDef, Context, Profile};

    /// A fresh directory under the system temp dir (never the real config directory).
    fn dir(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("atomik-keymap-store-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn user() -> UserKeymap {
        UserKeymap {
            profile: Some(Profile::Legacy),
            bindings: vec![BindingDef {
                command: "edit.duplicate".into(),
                arg: None,
                context: Context::Global,
                chords: vec!["Cmd+Shift+D".into()],
                os: None,
            }],
            ..UserKeymap::default()
        }
    }

    #[test]
    fn the_files_sit_next_to_settings_json() {
        let s = Path::new("cfg").join("settings.json");
        assert_eq!(keymap_path(&s), Path::new("cfg").join("keymap.json"));
        assert_eq!(workflow_path(&s), Path::new("cfg").join("workflow.json"));
    }

    #[test]
    fn a_missing_keymap_file_is_the_defaults_without_a_message() {
        let d = dir("missing");
        let l = load_user_keymap(&d.join(KEYMAP_FILE));
        assert_eq!(l.value, UserKeymap::default());
        assert_eq!(l.status, None);
        let w = load_workflow(&d.join(WORKFLOW_FILE));
        assert_eq!(w.value, WorkflowPrefs::default());
        assert_eq!(w.status, None);
    }

    #[test]
    fn the_keymap_round_trips_through_an_atomic_canonical_save() {
        let d = dir("roundtrip");
        let p = d.join(KEYMAP_FILE);
        save_user_keymap(&p, &user()).unwrap();
        assert!(
            !d.join("keymap.json.tmp").exists(),
            "the temporary file is renamed away"
        );
        let first = std::fs::read(&p).unwrap();
        let l = load_user_keymap(&p);
        assert_eq!(l.value, user());
        assert_eq!(l.status, None);
        save_user_keymap(&p, &l.value).unwrap();
        assert_eq!(
            std::fs::read(&p).unwrap(),
            first,
            "saving again is byte-identical"
        );
        // Overwriting replaces the old content.
        save_user_keymap(&p, &UserKeymap::default()).unwrap();
        assert_eq!(load_user_keymap(&p).value, UserKeymap::default());
    }

    #[test]
    fn a_corrupt_keymap_is_kept_as_bad_and_the_defaults_are_used() {
        let d = dir("corrupt");
        let p = d.join(KEYMAP_FILE);
        std::fs::write(&p, "{ not json").unwrap();
        let l = load_user_keymap(&p);
        assert_eq!(l.value, UserKeymap::default());
        let status = l.status.unwrap();
        assert!(status.contains("keymap.json.bad"), "{status}");
        assert!(!p.exists());
        assert_eq!(
            std::fs::read_to_string(d.join("keymap.json.bad")).unwrap(),
            "{ not json"
        );
        // A second corrupt file replaces the first .bad.
        std::fs::write(&p, "[]").unwrap();
        assert!(load_user_keymap(&p).status.is_some());
        assert_eq!(
            std::fs::read_to_string(d.join("keymap.json.bad")).unwrap(),
            "[]"
        );
    }

    #[test]
    fn bad_entries_in_a_readable_keymap_are_skipped_with_a_message() {
        let d = dir("entries");
        let p = d.join(KEYMAP_FILE);
        std::fs::write(
            &p,
            r#"{"bindings": [{"command": "edit.undo", "context": "global", "chords": ["Cmd+U"]}, 5]}"#,
        )
        .unwrap();
        let l = load_user_keymap(&p);
        assert_eq!(l.value.bindings.len(), 1);
        assert!(l.status.unwrap().contains("bindings[1]"));
        assert!(p.exists(), "a readable file stays");
    }

    #[test]
    fn workflow_defaults_are_auto_route_on_and_the_browser_closing() {
        let w = WorkflowPrefs::default();
        assert!(w.auto_route && !w.create_keeps_browser_open);
        let parsed = WorkflowPrefs::from_json("{}").unwrap();
        assert_eq!(parsed, w, "an empty file is the defaults");
    }

    #[test]
    fn workflow_loading_is_lenient_and_unknown_fields_survive_a_save() {
        let w = WorkflowPrefs::from_json(
            r#"{"auto_route": false, "follow_song": "yes", "rack_visible": false, "zoom": {"a": 1}}"#,
        )
        .unwrap();
        assert!(!w.auto_route);
        assert!(!w.follow_song, "a wrongly typed field takes its default");
        assert!(!w.rack_visible, "the rack flag is a known field now");
        assert_eq!(w.extra.len(), 1);
        let text = w.to_json();
        assert!(
            text.contains("rack_visible") && text.contains("zoom"),
            "{text}"
        );
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap(), w);
        assert!(WorkflowPrefs::from_json("[1]").is_err());
        assert!(WorkflowPrefs::from_json("nope").is_err());
    }

    #[test]
    fn the_layout_flag_and_the_notice_flag_round_trip() {
        let d = WorkflowPrefs::default();
        assert!(d.rack_visible && !d.keys_notice_seen);
        let w = WorkflowPrefs {
            rack_visible: false,
            keys_notice_seen: true,
            ..d
        };
        assert_eq!(WorkflowPrefs::from_json(&w.to_json()).unwrap(), w);
        assert!(w.to_json().contains("\"keys_notice_seen\": true"));
        // A tour closed or finished is remembered; a file from before has it off.
        assert!(!d.guide_tour_closed);
        let closed = WorkflowPrefs {
            guide_tour_closed: true,
            ..WorkflowPrefs::default()
        };
        assert!(closed.to_json().contains("\"guide_tour_closed\": true"));
        let back = WorkflowPrefs::from_json("{\"guide_tour_closed\": true}").unwrap();
        assert!(back.guide_tour_closed && back.show_guide_card);
        assert!(!WorkflowPrefs::from_json("{}").unwrap().guide_tour_closed);
    }

    #[test]
    fn the_interface_preferences_default_to_how_the_app_always_looked_and_round_trip() {
        let d = WorkflowPrefs::default();
        assert_eq!(d.theme, ThemeChoice::Dark);
        assert_eq!(d.app_zoom, 100);
        assert_eq!(d.knob_range, KnobRange::Normal);
        assert!(!d.value_tooltips);
        let w = WorkflowPrefs {
            theme: ThemeChoice::System,
            app_zoom: 150,
            knob_range: KnobRange::VeryPrecise,
            value_tooltips: true,
            ..d
        };
        let text = w.to_json();
        for field in [
            "\"theme\": \"system\"",
            "\"app_zoom\": 150",
            "\"knob_range\": \"very_precise\"",
            "\"value_tooltips\": true",
        ] {
            assert!(text.contains(field), "{field} in {text}");
        }
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap(), w);
        // Saving again is byte-identical.
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap().to_json(), text);
    }

    /// An old file keeps working: `dark` gives Dark and no theme id; a theme id is kept only
    /// when it is written and is plain text.
    #[test]
    fn an_old_theme_setting_still_gives_its_theme_and_a_theme_id_round_trips() {
        let old = WorkflowPrefs::from_json(r#"{"theme": "dark"}"#).unwrap();
        assert_eq!((old.theme, old.theme_id.as_str()), (ThemeChoice::Dark, ""));
        let light = WorkflowPrefs::from_json(r#"{"theme": "light"}"#).unwrap();
        assert_eq!(light.theme, ThemeChoice::Light);
        assert!(
            !old.to_json().contains("theme_id"),
            "not written when empty"
        );
        let w = WorkflowPrefs {
            theme_id: "user:night-drive".into(),
            ..old
        };
        let text = w.to_json();
        assert!(
            text.contains("\"theme_id\": \"user:night-drive\""),
            "{text}"
        );
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap(), w);
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap().to_json(), text);
        let odd = WorkflowPrefs::from_json(r#"{"theme_id": 5}"#).unwrap();
        assert_eq!(odd.theme_id, "");
        let odd = WorkflowPrefs::from_json(r#"{"theme_id": "a\nb"}"#).unwrap();
        assert_eq!(odd.theme_id, "");
        assert!(w.extra.is_empty(), "theme_id is a known field");
    }

    #[test]
    fn the_midi_export_resolution_preference_round_trips_and_falls_back_to_native() {
        let d = WorkflowPrefs::default();
        assert_eq!(d.midi_resolution, MidiResolution::Native);
        let w = WorkflowPrefs {
            midi_resolution: MidiResolution::Ppq960,
            ..d
        };
        let text = w.to_json();
        assert!(text.contains("\"midi_resolution\": \"960\""), "{text}");
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap(), w);
        let bad = WorkflowPrefs::from_json(r#"{"midi_resolution": "7680"}"#).unwrap();
        assert_eq!(bad.midi_resolution, MidiResolution::Native);
        assert!(!bad.extra.contains_key("midi_resolution"));
    }

    #[test]
    fn the_middle_c_preference_defaults_to_c4_and_round_trips() {
        let d = WorkflowPrefs::default();
        assert_eq!(d.middle_c, atomik_core::MiddleC::C4);
        let w = WorkflowPrefs {
            middle_c: atomik_core::MiddleC::C3,
            ..d
        };
        let text = w.to_json();
        assert!(text.contains("\"middle_c\": \"c3\""), "{text}");
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap(), w);
        let bad = WorkflowPrefs::from_json(r#"{"middle_c": "c5"}"#).unwrap();
        assert_eq!(bad.middle_c, atomik_core::MiddleC::C4);
        assert!(!bad.extra.contains_key("middle_c"));
    }

    #[test]
    fn the_reverse_mode_preference_round_trips_and_falls_back_to_bars() {
        let d = WorkflowPrefs::default();
        assert_eq!(d.reverse_mode, ReverseMode::Bars);
        assert!(d.reverse_mode.graphical());
        let w = WorkflowPrefs {
            reverse_mode: ReverseMode::Starts,
            ..d
        };
        let text = w.to_json();
        assert!(text.contains("\"reverse_mode\": \"starts\""), "{text}");
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap(), w);
        let bad = WorkflowPrefs::from_json(r#"{"reverse_mode": "sideways"}"#).unwrap();
        assert_eq!(bad.reverse_mode, ReverseMode::Bars);
        assert!(!bad.extra.contains_key("reverse_mode"));
        assert_eq!(ReverseMode::Bars.next(), ReverseMode::Starts);
        assert_eq!(ReverseMode::Starts.next(), ReverseMode::Bars);
    }

    #[test]
    fn the_versions_kept_preference_round_trips_and_stays_in_range() {
        let d = WorkflowPrefs::default();
        assert_eq!(d.keep_versions, 20);
        let w = WorkflowPrefs {
            keep_versions: 50,
            ..d
        };
        let text = w.to_json();
        assert!(text.contains("\"keep_versions\": 50"), "{text}");
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap(), w);
        let low = WorkflowPrefs::from_json(r#"{"keep_versions": 0}"#).unwrap();
        assert_eq!(low.keep_versions, 1);
        let high = WorkflowPrefs::from_json(r#"{"keep_versions": 99999}"#).unwrap();
        assert_eq!(high.keep_versions, MAX_KEEP_VERSIONS);
        let bad = WorkflowPrefs::from_json(r#"{"keep_versions": "many"}"#).unwrap();
        assert_eq!(bad.keep_versions, 20);
    }

    #[test]
    fn the_performance_preference_defaults_to_auto_and_round_trips() {
        assert_eq!(WorkflowPrefs::default().performance, Performance::Auto);
        // A file from before the setting, and one with a word that is not a choice.
        let old = WorkflowPrefs::from_json(r#"{"keep_versions": 7}"#).unwrap();
        assert_eq!(old.performance, Performance::Auto);
        let bad = WorkflowPrefs::from_json(r#"{"performance": "turbo"}"#).unwrap();
        assert_eq!(bad.performance, Performance::Auto);
        for choice in Performance::ALL {
            let w = WorkflowPrefs {
                performance: choice,
                ..WorkflowPrefs::default()
            };
            let text = w.to_json();
            assert!(
                text.contains(&format!("\"performance\": \"{}\"", choice.id())),
                "{text}"
            );
            let back = WorkflowPrefs::from_json(&text).unwrap();
            assert_eq!(back.performance, choice);
            assert_eq!(back, w);
            assert!(
                back.extra.is_empty(),
                "a known field is not kept as unknown"
            );
        }
    }

    #[test]
    fn the_preview_level_is_saved_clamped_and_whole() {
        assert_eq!(WorkflowPrefs::default().preview_db, 0.0);
        let w = WorkflowPrefs {
            preview_db: -18.0,
            ..WorkflowPrefs::default()
        };
        let text = w.to_json();
        assert!(text.contains("\"preview_db\": -18.0"), "{text}");
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap().preview_db, -18.0);
        for (text, want) in [
            (r#"{"preview_db": -300}"#, -60.0),
            (r#"{"preview_db": 40}"#, 6.0),
            (r#"{"preview_db": -3.4}"#, -3.0),
            (r#"{"preview_db": "loud"}"#, 0.0),
            (r#"{}"#, 0.0),
        ] {
            assert_eq!(
                WorkflowPrefs::from_json(text).unwrap().preview_db,
                want,
                "{text}"
            );
        }
        // A known field is not kept among the unknown ones.
        assert!(
            !WorkflowPrefs::from_json(r#"{"preview_db": 2}"#)
                .unwrap()
                .extra
                .contains_key("preview_db")
        );
    }

    #[test]
    fn the_automation_thinning_preference_round_trips_and_falls_back_to_normal() {
        let d = WorkflowPrefs::default();
        assert_eq!(d.automation_thinning, ThinLevel::Normal);
        let w = WorkflowPrefs {
            automation_thinning: ThinLevel::Heavy,
            ..d
        };
        let text = w.to_json();
        assert!(
            text.contains("\"automation_thinning\": \"heavy\""),
            "{text}"
        );
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap(), w);
        let bad = WorkflowPrefs::from_json(r#"{"automation_thinning": "extreme"}"#).unwrap();
        assert_eq!(bad.automation_thinning, ThinLevel::Normal);
    }

    #[test]
    fn a_workflow_file_from_before_the_interface_preferences_loads_with_their_defaults() {
        // What an older build wrote: no interface fields, and a field this build knows nothing of.
        let old = r#"{
  "auto_route": false,
  "autosave_minutes": 10,
  "follow_song": true,
  "future_option": [1, 2]
}"#;
        let w = WorkflowPrefs::from_json(old).unwrap();
        assert!(!w.auto_route && w.follow_song && w.autosave_minutes == 10);
        assert_eq!(
            (w.theme, w.app_zoom, w.knob_range, w.value_tooltips),
            (ThemeChoice::Dark, 100, KnobRange::Normal, false)
        );
        assert!(w.extra.contains_key("future_option"), "unknown fields stay");
        let saved = w.to_json();
        assert!(saved.contains("future_option"));
        assert_eq!(WorkflowPrefs::from_json(&saved).unwrap(), w);
    }

    #[test]
    fn a_hand_edited_interface_preference_falls_back_or_snaps_to_a_choice() {
        let w = WorkflowPrefs::from_json(
            r#"{"theme": "sepia", "app_zoom": 130, "knob_range": 3, "value_tooltips": "yes"}"#,
        )
        .unwrap();
        assert_eq!(
            w.theme,
            ThemeChoice::Dark,
            "an unknown theme is the default"
        );
        assert_eq!(w.app_zoom, 125, "a zoom snaps to the nearest step");
        assert_eq!(w.knob_range, KnobRange::Normal);
        assert!(!w.value_tooltips);
        for (given, want) in [(0, 75), (74, 75), (87, 75), (88, 100), (10_000, 200)] {
            assert_eq!(nearest_zoom(given), want, "{given}");
        }
    }

    #[test]
    fn the_library_folder_defaults_to_none_and_round_trips() {
        assert_eq!(WorkflowPrefs::default().library_folder, None);
        assert_eq!(WorkflowPrefs::from_json("{}").unwrap().library_folder, None);
        let w = WorkflowPrefs {
            library_folder: Some(PathBuf::from("D:/Sounds/Library")),
            ..WorkflowPrefs::default()
        };
        let text = w.to_json();
        assert!(text.contains("\"library_folder\""), "{text}");
        assert_eq!(WorkflowPrefs::from_json(&text).unwrap(), w);
        // Default is not written; a wrongly typed or empty value means the default.
        assert!(
            !WorkflowPrefs::default()
                .to_json()
                .contains("library_folder")
        );
        for bad in [r#"{"library_folder": 3}"#, r#"{"library_folder": ""}"#] {
            assert_eq!(WorkflowPrefs::from_json(bad).unwrap().library_folder, None);
        }
        assert!(
            WorkflowPrefs::from_json(r#"{"library_folder": 3}"#)
                .unwrap()
                .extra
                .is_empty()
        );
    }

    #[test]
    fn workflow_saves_canonically_and_persists() {
        let d = dir("workflow");
        let p = d.join(WORKFLOW_FILE);
        let w = WorkflowPrefs {
            auto_route: false,
            create_keeps_browser_open: true,
            ..WorkflowPrefs::default()
        };
        save_workflow(&p, &w).unwrap();
        let first = std::fs::read(&p).unwrap();
        let l = load_workflow(&p);
        assert_eq!(l.value, w);
        save_workflow(&p, &l.value).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), first);
        let text = String::from_utf8(first).unwrap();
        assert!(text.ends_with("}\n"));
        assert!(text.find("auto_route").unwrap() < text.find("follow_song").unwrap());
    }

    #[test]
    fn a_corrupt_workflow_file_is_kept_as_bad_too() {
        let d = dir("workflow-bad");
        let p = d.join(WORKFLOW_FILE);
        std::fs::write(&p, "{{").unwrap();
        let l = load_workflow(&p);
        assert_eq!(l.value, WorkflowPrefs::default());
        assert!(l.status.unwrap().contains("workflow.json.bad"));
        assert!(d.join("workflow.json.bad").exists());
    }

    #[test]
    fn show_tooltips_is_on_by_default_and_round_trips_through_workflow_json() {
        assert!(WorkflowPrefs::default().show_tooltips);
        // A file from before the preference has it on.
        assert!(WorkflowPrefs::from_json("{}").unwrap().show_tooltips);
        // A wrongly typed value is the default too.
        assert!(
            WorkflowPrefs::from_json(r#"{"show_tooltips": 3}"#)
                .unwrap()
                .show_tooltips
        );
        let d = dir("tooltips");
        let p = d.join(WORKFLOW_FILE);
        let off = WorkflowPrefs {
            show_tooltips: false,
            ..WorkflowPrefs::default()
        };
        save_workflow(&p, &off).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"show_tooltips\": false"), "{text}");
        assert_eq!(load_workflow(&p).value, off);
        // The unknown fields of a newer build are kept and this one is not one of them.
        assert!(off.extra.is_empty());
    }

    #[test]
    fn saving_creates_the_directory() {
        let d = dir("mkdir");
        let p = d.join("deeper").join("still").join(KEYMAP_FILE);
        save_user_keymap(&p, &user()).unwrap();
        assert!(p.exists());
    }

    #[test]
    fn warp_on_import_defaults_to_loops_only_and_round_trips() {
        use crate::import_warp::WarpImports;
        assert_eq!(WorkflowPrefs::default().warp_imports, WarpImports::Loops);
        assert_eq!(
            WorkflowPrefs::from_json("{}").unwrap().warp_imports,
            WarpImports::Loops
        );
        let p = WorkflowPrefs::from_json(r#"{"warp_imports": 7}"#).unwrap();
        assert_eq!(p.warp_imports, WarpImports::Loops);
        for mode in WarpImports::ALL {
            let set = WorkflowPrefs {
                warp_imports: mode,
                ..WorkflowPrefs::default()
            };
            let text = set.to_json();
            assert!(text.contains(&format!("\"warp_imports\": \"{}\"", mode.id())));
            let back = WorkflowPrefs::from_json(&text).unwrap();
            assert_eq!(back, set);
            assert!(back.extra.is_empty());
        }
    }

    #[test]
    fn the_import_warp_mode_and_tempo_detection_default_and_round_trip() {
        let d = WorkflowPrefs::default();
        assert_eq!(d.import_warp_mode, atomik_model::WarpMode::Beats);
        assert!(d.import_detect_tempo);
        let odd =
            WorkflowPrefs::from_json(r#"{"import_warp_mode": 3, "import_detect_tempo": "x"}"#)
                .unwrap();
        assert_eq!(odd.import_warp_mode, atomik_model::WarpMode::Beats);
        assert!(odd.import_detect_tempo);
        for mode in atomik_model::WarpMode::ALL {
            let set = WorkflowPrefs {
                import_warp_mode: mode,
                import_detect_tempo: false,
                ..WorkflowPrefs::default()
            };
            let back = WorkflowPrefs::from_json(&set.to_json()).unwrap();
            assert_eq!(back, set);
            assert!(back.extra.is_empty());
        }
    }

    #[test]
    fn the_import_destination_and_position_default_and_round_trip() {
        let d = WorkflowPrefs::default();
        assert_eq!(d.import_destination, ImportDestination::Auto);
        assert_eq!(d.import_position, ImportPosition::Playhead);
        let odd = WorkflowPrefs::from_json(r#"{"import_destination": 4, "import_position": "x"}"#)
            .unwrap();
        assert_eq!(odd.import_destination, ImportDestination::Auto);
        assert_eq!(odd.import_position, ImportPosition::Playhead);
        for destination in ImportDestination::ALL {
            for position in ImportPosition::ALL {
                let set = WorkflowPrefs {
                    import_destination: destination,
                    import_position: position,
                    ..WorkflowPrefs::default()
                };
                let back = WorkflowPrefs::from_json(&set.to_json()).unwrap();
                assert_eq!(back, set);
                assert!(back.extra.is_empty());
            }
        }
    }

    #[test]
    fn the_record_mode_and_keep_events_round_trip_and_default_to_replace_and_keep() {
        let d = WorkflowPrefs::default();
        assert_eq!(
            (d.record_mode, d.keep_events),
            (RecordMode::Replace, KeepEvents::Keep)
        );
        let p = WorkflowPrefs::from_json("{}").unwrap();
        assert_eq!(
            (p.record_mode, p.keep_events),
            (RecordMode::Replace, KeepEvents::Keep)
        );
        // An unknown name or a wrongly typed value is the default.
        let p = WorkflowPrefs::from_json(r#"{"record_mode": "nope", "keep_events": 3}"#).unwrap();
        assert_eq!(
            (p.record_mode, p.keep_events),
            (RecordMode::Replace, KeepEvents::Keep)
        );
        let set = WorkflowPrefs {
            record_mode: RecordMode::Layer,
            keep_events: KeepEvents::NewClip,
            ..WorkflowPrefs::default()
        };
        let text = set.to_json();
        assert!(text.contains("\"record_mode\": \"layer\""), "{text}");
        assert!(text.contains("\"keep_events\": \"new_clip\""), "{text}");
        let back = WorkflowPrefs::from_json(&text).unwrap();
        assert_eq!(back, set);
        assert!(back.extra.is_empty());
    }

    #[test]
    fn autosave_minutes_round_trips_defaults_to_five_and_is_clamped() {
        assert_eq!(WorkflowPrefs::default().autosave_minutes, 5);
        assert_eq!(WorkflowPrefs::from_json("{}").unwrap().autosave_minutes, 5);
        let off = WorkflowPrefs::from_json("{\"autosave_minutes\": 0}").unwrap();
        assert_eq!(off.autosave_minutes, 0);
        assert_eq!(WorkflowPrefs::from_json(&off.to_json()).unwrap(), off);
        let big = WorkflowPrefs::from_json("{\"autosave_minutes\": 99999}").unwrap();
        assert_eq!(big.autosave_minutes, 240);
        assert!(!big.extra.contains_key("autosave_minutes"));
    }

    #[test]
    fn open_last_project_round_trips_and_defaults_to_off() {
        assert!(!WorkflowPrefs::default().open_last_project);
        assert!(!WorkflowPrefs::from_json("{}").unwrap().open_last_project);
        let on = WorkflowPrefs::from_json("{\"open_last_project\": true}").unwrap();
        assert!(on.open_last_project);
        assert!(on.to_json().contains("\"open_last_project\": true"));
        assert_eq!(WorkflowPrefs::from_json(&on.to_json()).unwrap(), on);
        assert!(!on.extra.contains_key("open_last_project"));
        // A wrongly typed value is the default.
        let bad = WorkflowPrefs::from_json("{\"open_last_project\": \"yes\"}").unwrap();
        assert!(!bad.open_last_project);
    }
}

#[cfg(test)]
mod master_keyboard_tests {
    use super::*;
    use crate::master_keyboard::MasterKeyboard;

    #[test]
    fn the_master_keyboard_mode_is_saved_and_defaults_to_standard() {
        assert_eq!(
            WorkflowPrefs::default().master_keyboard,
            MasterKeyboard::Standard
        );
        // An older file has no such field; a wrong value is the default.
        let old = WorkflowPrefs::from_json("{}").unwrap();
        assert_eq!(old.master_keyboard, MasterKeyboard::Standard);
        let bad = WorkflowPrefs::from_json(r#"{"master_keyboard": 3}"#).unwrap();
        assert_eq!(bad.master_keyboard, MasterKeyboard::Standard);
        let set = WorkflowPrefs {
            master_keyboard: MasterKeyboard::Separated,
            ..WorkflowPrefs::default()
        };
        let text = set.to_json();
        assert!(
            text.contains("\"master_keyboard\": \"separated\""),
            "{text}"
        );
        let back = WorkflowPrefs::from_json(&text).unwrap();
        assert_eq!(back, set);
        assert!(
            back.extra.is_empty(),
            "the field is known, not kept as extra"
        );
    }
}

#[cfg(test)]
mod packaging_tests {
    use super::*;

    #[test]
    fn the_default_song_and_the_scratch_folder_default_to_none_and_round_trip() {
        let none = WorkflowPrefs::default();
        assert_eq!(
            (none.default_song.clone(), none.scratch_folder.clone()),
            (None, None)
        );
        let text = none.to_json();
        assert!(!text.contains("default_song") && !text.contains("scratch_folder"));
        let set = WorkflowPrefs {
            default_song: Some(PathBuf::from("/songs/Default Song.atomik")),
            scratch_folder: Some(PathBuf::from("/scratch")),
            ..WorkflowPrefs::default()
        };
        let text = set.to_json();
        assert!(
            text.contains("\"default_song\": \"/songs/Default Song.atomik\""),
            "{text}"
        );
        assert!(text.contains("\"scratch_folder\": \"/scratch\""), "{text}");
        let back = WorkflowPrefs::from_json(&text).unwrap();
        assert_eq!(back, set);
        assert!(back.extra.is_empty(), "known fields are not kept as extra");
        assert_eq!(back.to_json(), text, "the text is canonical");
    }

    #[test]
    fn the_language_defaults_to_the_system_and_round_trips() {
        assert_eq!(WorkflowPrefs::default().language, LanguageChoice::System);
        assert_eq!(
            WorkflowPrefs::from_json("{}").unwrap().language,
            LanguageChoice::System
        );
        assert!(!WorkflowPrefs::default().to_json().contains("language"));
        for choice in LanguageChoice::ALL {
            let prefs = WorkflowPrefs {
                language: choice,
                ..WorkflowPrefs::default()
            };
            let text = prefs.to_json();
            assert_eq!(
                text.contains("\"language\""),
                choice != LanguageChoice::System
            );
            assert_eq!(WorkflowPrefs::from_json(&text).unwrap().language, choice);
        }
        for bad in [r#"{"language": 3}"#, r#"{"language": "klingon"}"#] {
            assert_eq!(
                WorkflowPrefs::from_json(bad).unwrap().language,
                LanguageChoice::System
            );
        }
    }

    #[test]
    fn the_update_check_answer_is_unasked_until_the_user_answers() {
        assert_eq!(WorkflowPrefs::default().update_check, None);
        assert_eq!(WorkflowPrefs::from_json("{}").unwrap().update_check, None);
        assert!(!WorkflowPrefs::default().to_json().contains("update_check"));
        for answer in [true, false] {
            let set = WorkflowPrefs {
                update_check: Some(answer),
                ..WorkflowPrefs::default()
            };
            let text = set.to_json();
            assert!(
                text.contains(&format!("\"update_check\": {answer}")),
                "{text}"
            );
            let back = WorkflowPrefs::from_json(&text).unwrap();
            assert_eq!(back, set);
            assert!(back.extra.is_empty());
            assert_eq!(back.to_json(), text);
        }
        for bad in [
            r#"{"update_check": "yes"}"#,
            r#"{"update_check": 1}"#,
            r#"{"update_check": null}"#,
        ] {
            assert_eq!(WorkflowPrefs::from_json(bad).unwrap().update_check, None);
        }
    }

    #[test]
    fn the_ffmpeg_folder_defaults_to_none_and_round_trips() {
        assert_eq!(WorkflowPrefs::default().ffmpeg_folder, None);
        assert_eq!(WorkflowPrefs::from_json("{}").unwrap().ffmpeg_folder, None);
        assert!(!WorkflowPrefs::default().to_json().contains("ffmpeg_folder"));
        let set = WorkflowPrefs {
            ffmpeg_folder: Some(PathBuf::from("/opt/ffmpeg/bin")),
            ..WorkflowPrefs::default()
        };
        let text = set.to_json();
        assert!(
            text.contains("\"ffmpeg_folder\": \"/opt/ffmpeg/bin\""),
            "{text}"
        );
        let back = WorkflowPrefs::from_json(&text).unwrap();
        assert_eq!(back, set);
        assert!(back.extra.is_empty());
        assert_eq!(back.to_json(), text);
        for bad in [r#"{"ffmpeg_folder": ""}"#, r#"{"ffmpeg_folder": 7}"#] {
            assert_eq!(WorkflowPrefs::from_json(bad).unwrap().ffmpeg_folder, None);
        }
    }

    #[test]
    fn the_backup_settings_default_off_and_round_trip() {
        let d = WorkflowPrefs::default();
        assert_eq!(d.backup_folder, None);
        assert_eq!((d.backup_keep, d.backup_audio), (10, true));
        let old = WorkflowPrefs::from_json("{}").unwrap();
        assert_eq!(old, d);
        assert!(!d.to_json().contains("backup_folder"));
        let set = WorkflowPrefs {
            backup_folder: Some(PathBuf::from("/mnt/other/backups")),
            backup_keep: 25,
            backup_audio: false,
            ..WorkflowPrefs::default()
        };
        let text = set.to_json();
        assert!(
            text.contains("\"backup_folder\": \"/mnt/other/backups\""),
            "{text}"
        );
        assert!(text.contains("\"backup_keep\": 25"), "{text}");
        assert!(text.contains("\"backup_audio\": false"), "{text}");
        let back = WorkflowPrefs::from_json(&text).unwrap();
        assert_eq!(back, set);
        assert!(back.extra.is_empty());
        assert_eq!(back.to_json(), text);
        // The count is kept between 1 and 50; a wrong type or an empty folder is the default.
        let low = WorkflowPrefs::from_json(r#"{"backup_keep": 0}"#).unwrap();
        assert_eq!(low.backup_keep, 1);
        let high = WorkflowPrefs::from_json(r#"{"backup_keep": 900}"#).unwrap();
        assert_eq!(high.backup_keep, MAX_BACKUP_KEEP);
        let bad = WorkflowPrefs::from_json(
            r#"{"backup_keep": "ten", "backup_audio": 3, "backup_folder": ""}"#,
        )
        .unwrap();
        assert_eq!(
            (bad.backup_keep, bad.backup_audio, bad.backup_folder),
            (10, true, None)
        );
    }

    #[test]
    fn an_empty_or_wrongly_typed_path_is_none() {
        let p = WorkflowPrefs::from_json(r#"{"default_song": "", "scratch_folder": 4}"#).unwrap();
        assert_eq!((p.default_song, p.scratch_folder), (None, None));
        let old = WorkflowPrefs::from_json("{}").unwrap();
        assert_eq!(old.default_song, None);
    }
}

#[cfg(test)]
mod camera_tests {
    use super::*;

    #[test]
    fn the_camera_settings_default_to_a_150_degree_turn_with_fine_control_and_the_preview_on() {
        let d = WorkflowPrefs::default().camera;
        assert_eq!(
            (
                d.camera.clone(),
                d.hand,
                d.full_turn,
                d.dead_zone,
                d.reverse,
                d.fine,
                d.sensitivity,
                d.preview,
                d.mode,
                d.play_notes
            ),
            (
                None,
                HandChoice::Either,
                150,
                15,
                false,
                true,
                100,
                true,
                CameraMode::Knob,
                false
            )
        );
    }

    #[test]
    fn they_round_trip_through_workflow_json_and_are_not_extra_fields() {
        let set = WorkflowPrefs {
            camera: CameraPrefs {
                camera: Some("Front Camera".into()),
                hand: HandChoice::Right,
                full_turn: 180,
                dead_zone: 8,
                reverse: true,
                fine: false,
                sensitivity: 120,
                preview: false,
                mode: CameraMode::Both,
                play_notes: true,
                gestures: vec![
                    crate::camera_gestures::GestureBinding {
                        gesture: atomik_model::CameraGesture::Fist,
                        hand: HandChoice::Left,
                        command: "transport.stop".into(),
                    },
                    crate::camera_gestures::GestureBinding {
                        gesture: atomik_model::CameraGesture::SwipeRight,
                        hand: HandChoice::Either,
                        command: "edit.redo".into(),
                    },
                ],
            },
            ..WorkflowPrefs::default()
        };
        let text = set.to_json();
        assert!(text.contains("\"camera\": {"), "{text}");
        assert!(text.contains("\"full_turn\": 180"), "{text}");
        let back = WorkflowPrefs::from_json(&text).unwrap();
        assert_eq!(back, set);
        assert!(
            back.extra.is_empty(),
            "the field is known, not kept as extra"
        );
        assert_eq!(back.to_json(), text, "the text is canonical");
    }

    #[test]
    fn the_stem_method_is_remembered_and_the_default_writes_nothing() {
        use atomik_ui::StemsMethod;
        let default = WorkflowPrefs::default();
        assert_eq!(default.stems_method, StemsMethod::Builtin);
        assert!(
            !default.to_json().contains("stems_method"),
            "the default is not written"
        );
        let set = WorkflowPrefs {
            stems_method: StemsMethod::Spleeter,
            ..WorkflowPrefs::default()
        };
        let text = set.to_json();
        assert!(text.contains("\"stems_method\": \"spleeter\""), "{text}");
        let back = WorkflowPrefs::from_json(&text).unwrap();
        assert_eq!(back, set);
        assert!(back.extra.is_empty(), "known, not kept as extra");
        assert_eq!(back.to_json(), text, "the text is canonical");
        // A value this build does not know falls back to the built-in split.
        let bad = WorkflowPrefs::from_json(r#"{"stems_method": "magic"}"#).unwrap();
        assert_eq!(bad.stems_method, StemsMethod::Builtin);
        let bad = WorkflowPrefs::from_json(r#"{"stems_method": 3}"#).unwrap();
        assert_eq!(bad.stems_method, StemsMethod::Builtin);
    }

    #[test]
    fn bad_values_are_clamped_or_defaulted() {
        let p = WorkflowPrefs::from_json(
            r#"{"camera": {"full_turn": 5, "dead_zone": 900, "reverse": 1, "sensitivity": 900, "hand": "both", "fine": 3, "camera": ""}}"#,
        )
        .unwrap()
        .camera;
        assert_eq!(p.full_turn, MIN_FULL_TURN);
        assert_eq!(p.dead_zone, MAX_DEAD_ZONE);
        assert!(!p.reverse, "not a flag: the default");
        assert_eq!(p.sensitivity, MAX_SENSITIVITY);
        assert_eq!(p.hand, HandChoice::Either);
        assert!(p.fine, "not a flag: the default");
        assert_eq!(p.camera, None);
        let p = WorkflowPrefs::from_json(r#"{"camera": {"mode": "x", "play_notes": 1}}"#)
            .unwrap()
            .camera;
        assert_eq!((p.mode, p.play_notes), (CameraMode::Knob, false));
        let p = WorkflowPrefs::from_json(r#"{"camera": 7}"#).unwrap().camera;
        assert_eq!(p, CameraPrefs::default());
    }

    #[test]
    fn the_gesture_table_is_empty_by_default_and_not_saved_while_it_is() {
        let d = WorkflowPrefs::default();
        assert!(d.camera.gestures.is_empty());
        assert!(!d.to_json().contains("gestures"), "{}", d.to_json());
    }

    #[test]
    fn bad_gesture_rows_are_dropped_and_the_good_ones_kept() {
        let p = WorkflowPrefs::from_json(
            r#"{"camera": {"gestures": [
                {"gesture": "fist", "hand": "left", "command": "transport.stop"},
                {"gesture": "wink", "hand": "left", "command": "transport.stop"},
                {"gesture": "peace", "hand": "third", "command": "transport.stop"},
                {"gesture": "point", "hand": "either", "command": ""},
                {"gesture": "point", "hand": "either"},
                7,
                {"gesture": "thumbs_up", "hand": "either", "command": "transport.record"}
            ]}}"#,
        )
        .unwrap()
        .camera;
        let rows: Vec<(&str, &str)> = p
            .gestures
            .iter()
            .map(|b| (b.gesture.id(), b.command.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("fist", "transport.stop"),
                ("thumbs_up", "transport.record")
            ]
        );
        let p = WorkflowPrefs::from_json(r#"{"camera": {"gestures": 3}}"#)
            .unwrap()
            .camera;
        assert!(p.gestures.is_empty());
    }

    #[test]
    fn the_hand_choice_filters_by_the_models_label() {
        assert!(HandChoice::Either.allows('L') && HandChoice::Either.allows('R'));
        assert!(HandChoice::Left.allows('L') && !HandChoice::Left.allows('R'));
        assert!(HandChoice::Right.allows('R') && !HandChoice::Right.allows('L'));
    }
}

#[cfg(test)]
mod focus_follows_tests {
    use super::*;

    #[test]
    fn the_focus_choice_is_saved_and_defaults_to_both() {
        assert_eq!(WorkflowPrefs::default().focus_follows, FocusFollows::Both);
        let old = WorkflowPrefs::from_json("{}").unwrap();
        assert_eq!(old.focus_follows, FocusFollows::Both);
        let bad = WorkflowPrefs::from_json(r#"{"focus_follows": 3}"#).unwrap();
        assert_eq!(bad.focus_follows, FocusFollows::Both);
        let set = WorkflowPrefs {
            focus_follows: FocusFollows::PlayOnly,
            ..WorkflowPrefs::default()
        };
        let text = set.to_json();
        assert!(text.contains("\"focus_follows\": \"play\""), "{text}");
        let back = WorkflowPrefs::from_json(&text).unwrap();
        assert_eq!(back, set);
        assert!(!back.extra.contains_key("focus_follows"));
    }
}
