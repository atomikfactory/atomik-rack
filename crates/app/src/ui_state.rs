//! Window state that belongs to the app, not to a project: the rack/arrangement
//! split, whether the arrangement shows, and the recording input quantize; it also holds
//! whether the console shows in the lower pane and whether it is maximised.
//!
//! Saved as `ui-state.json` next to `settings.json` (see [`crate::settings`]) whenever it
//! changes; a missing or unreadable file gives the defaults. Unlike `settings.json` it is
//! written without asking: it holds no device choices.
//!
//! ```json
//! { "rack_split": 0.5, "show_song": true, "input_quantize": "1/16",
//!   "show_console": false, "console_maximised": false,
//!   "show_console_links": false, "show_tempo_lane": false,
//!   "show_split_arrangement": false, "split_fraction": 0.5,
//!   "show_marker_strip": true, "show_song_overview": true, "show_inspector": false, "show_marker_list": false,
//!   "show_rack_navigator": true,
//!   "track_zoom": 1.0, "piano_roll_key_height": 12.0,
//!   "piano_roll_snap_scale": false, "piano_roll_fold": "off",
//!   "audio_editor_mode": "overview", "fade_unit": "ms",
//!   "plugin_windows": { "clap.vendor.synth": { "x": 120, "y": 80, "w": 900, "h": 600 } },
//!   "windows": { "rack": { "detached": true, "geom": { "x": 40, "y": 60, "width": 1200.0,
//!                "height": 700.0, "maximised": false, "monitor": "DISPLAY1" } } } }
//! ```

use crate::record::InputQuantize;
use crate::windows::WindowsState;
use atomik_ui::arrangement::{DEFAULT_SPLIT_FRACTION, clamp_split_fraction, clamp_track_zoom};
use atomik_ui::big_meter::{
    DEFAULT_VU_REFERENCE_DB, HoldMode, MAX_VU_REFERENCE_DB, MIN_VU_REFERENCE_DB, MeterMode,
};
use atomik_ui::key_rows::Fold;
use atomik_ui::piano_roll::{KEY_HEIGHT, MAX_KEY_HEIGHT, MIN_KEY_HEIGHT};
use atomik_ui::timeline::Snap;
use atomik_ui::{
    AudioMode, DEFAULT_OCTAVE, DEFAULT_VELOCITY, FadeUnit, FileBrowserView, OCTAVES, SnapMode,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The UI state file name.
pub const UI_STATE_FILE: &str = "ui-state.json";
/// Default share of the content height given to the rack.
pub const DEFAULT_RACK_SPLIT: f64 = 0.5;
/// Default share of the file browser panel's height given to its tree.
pub const DEFAULT_TREE_FRACTION: f64 = 0.4;

/// Most plugin types whose window position is kept.
pub const MAX_PLUGIN_WINDOWS: usize = 256;
/// The smallest editor window kept, in pixels.
pub const MIN_PLUGIN_WINDOW: u32 = 64;
/// The largest editor window kept, in pixels.
pub const MAX_PLUGIN_WINDOW: u32 = 16_384;

/// Where a plugin's editor window was: the position of its outer frame and the size of the
/// editor, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginWindowGeom {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Editor width.
    pub w: u32,
    /// Editor height.
    pub h: u32,
}

/// The geometries with sizes inside the limits, and at most [`MAX_PLUGIN_WINDOWS`] of them.
fn sanitized_geoms(
    geoms: BTreeMap<String, PluginWindowGeom>,
) -> BTreeMap<String, PluginWindowGeom> {
    geoms
        .into_iter()
        .filter(|(_, g)| {
            (MIN_PLUGIN_WINDOW..=MAX_PLUGIN_WINDOW).contains(&g.w)
                && (MIN_PLUGIN_WINDOW..=MAX_PLUGIN_WINDOW).contains(&g.h)
                && g.x.unsigned_abs() < 1 << 20
                && g.y.unsigned_abs() < 1 << 20
        })
        .take(MAX_PLUGIN_WINDOWS)
        .collect()
}

/// The best a chord pair has done in the chord trainer (see [`UiState::chord_trainer_scores`]).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrainerScore {
    /// The most chord changes per minute reached with a clean hit rate.
    pub cpm: f32,
    /// The best hit rate, 0 to 1.
    pub hit_rate: f32,
    /// The drills that counted.
    pub sessions: u32,
}

/// Window state (see the module docs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    /// Share of the rack + song height given to the rack (0..1).
    pub rack_split: f64,
    /// The arrangement (or piano roll) area is shown.
    pub show_song: bool,
    /// Input quantize applied to recorded notes.
    pub input_quantize: InputQuantize,
    /// The console shows in the lower pane instead of the arrangement.
    pub show_console: bool,
    /// The console is maximised over the rack.
    pub console_maximised: bool,
    /// The channel to master links are drawn as cables in the rack.
    pub show_console_links: bool,
    /// The arrangement shows the tempo lane.
    pub show_tempo_lane: bool,
    /// The arrangement shows the energy lane under the tempo lane. An absent key means hidden.
    pub show_energy_lane: bool,
    /// The arrangement shows the key lane above its track lanes. An absent key means hidden.
    pub show_key_lane: bool,
    /// The arrangement shows the chord lane above its track lanes. An absent key means hidden.
    pub show_chord_lane: bool,
    /// The arrangement shows the video row above its lanes (when the song has a film). An absent
    /// key means shown.
    pub show_video_row: bool,
    /// The video row is collapsed to a thin bar. An absent key means open.
    pub video_row_collapsed: bool,
    /// Import Video imports the film's audio too. An absent key means off.
    pub video_import_audio: bool,
    /// The arrangement shows the marker strip under its ruler. An absent key in the file means
    /// shown.
    pub show_marker_strip: bool,
    /// The arrangement shows the song overview strip under its ruler. An absent key in the file
    /// means shown.
    pub show_song_overview: bool,
    /// The arrangement shows two panes, one above the other (View > Split Arrangement). An
    /// absent key means one pane.
    pub show_split_arrangement: bool,
    /// The top pane's share of the split arrangement's height (see
    /// `atomik_ui::arrangement::clamp_split_fraction`). An absent key means half.
    pub split_fraction: f64,
    /// The arrangement shows the inspector strip under its lanes. An absent key means hidden.
    pub show_inspector: bool,
    /// The arrangement shows the marker list at its right edge.
    pub show_marker_list: bool,
    /// The rack navigator (the overview strip at the right of the rack) shows. An absent key in
    /// the file means shown.
    pub show_rack_navigator: bool,
    /// The arrangement's vertical zoom (1 is the default track height; see
    /// `atomik_ui::arrangement::clamp_track_zoom`). An absent key means 1.
    pub track_zoom: f64,
    /// The piano roll's key row height in pixels (`6..=48`). An absent key means 12.
    pub piano_roll_key_height: f64,
    /// The piano roll snaps drawn notes, drags and transposes to the scale of the clip. An
    /// absent key means off.
    pub piano_roll_snap_scale: bool,
    /// The snap resolution of the arrangement. An absent key means the default (1/16).
    pub arrangement_snap: Snap,
    /// The snap resolution of the piano roll. An absent key means the default (1/16).
    pub piano_roll_snap: Snap,
    /// Whether moves snap to grid lines or by whole steps, in both views. An absent key means
    /// grid lines.
    pub snap_mode: SnapMode,
    /// Drawing, moving or stepping to a note in the piano roll plays it. An absent key means on.
    pub piano_roll_audition: bool,
    /// The piano roll draws the notes of the other clips of the track faint behind the open
    /// clip. An absent key means on.
    pub piano_roll_neighbours: bool,
    /// Which keys the piano roll shows (`"off"`, `"scale"` or `"used"`). An absent key means
    /// every key.
    pub piano_roll_fold: Fold,
    /// The octave of the Piano Keys strip (its lowest key is `12 * octave`). An absent key
    /// means the default (5).
    pub piano_keys_octave: u8,
    /// The velocity of the Piano Keys' typed keys and clicks (1 to 127). An absent key means
    /// the default (98). Whether the Piano Keys window is open is `windows.piano_keys`.
    pub piano_keys_velocity: u8,
    /// The size of the Video window picture (`"fit"`, `"half"`, `"full"` or `"double"`). An
    /// absent key means fit. Whether the window is open is `windows.video`.
    pub video_size: atomik_ui::VideoSize,
    /// The Video window shows the timecode over the picture. An absent key means yes.
    pub video_timecode: bool,
    /// The Video window shows the frame number over the picture. An absent key means no.
    pub video_frame_number: bool,
    /// The fretboard strip shows under the Tab Editor staff (or in its window). An absent key
    /// means shown. Whether the window is open is `windows.fretboard`.
    pub show_fretboard: bool,
    /// The fretboard is mirrored for a left-handed player. An absent key means no.
    pub fretboard_left_handed: bool,
    /// What the fretboard dots say (`"notes"`, `"frets"` or `"intervals"`). An absent key means
    /// note names.
    pub fretboard_labels: atomik_ui::FretLabels,
    /// The fretboard shows the voicing of the chord at the playhead. An absent key means no.
    pub fretboard_voicing: bool,
    /// The manual latency offset of listen and grade, milliseconds (positive places the played
    /// notes earlier). An absent key means 0. Set by the calibration or the offset command.
    pub listen_offset_ms: i32,
    /// The chord trainer's best scores per chord pair (the pair is `Am|C`, the names sorted). They
    /// are the user's, never part of a project. An absent key means no scores.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub chord_trainer_scores: BTreeMap<String, TrainerScore>,
    /// The mode the audio clip editor opens in (`"overview"` or `"slice"`). An absent key means
    /// overview.
    pub audio_editor_mode: AudioMode,
    /// The unit the clip inspector shows audio fades in (`"ms"` or `"ticks"`). An absent key
    /// means milliseconds.
    pub fade_unit: FadeUnit,
    /// Link faders in the console: a level of a strip in a VCA group moves the group's levels.
    /// An absent key means off.
    pub link_faders: bool,
    /// The ballistics of the console strip meters (`"peak"`, `"ppm"` or `"vu"`). An absent key
    /// means peak.
    pub meter_mode: MeterMode,
    /// View > CPU Meters is on. An absent key means off.
    pub show_cpu_meters: bool,
    /// View > Big Meter is on. An absent key means off.
    pub big_meter_visible: bool,
    /// The Big Meter's ballistics (`"vu"`, `"ppm"` or `"peak"`). An absent key means VU.
    pub big_meter_mode: MeterMode,
    /// The Big Meter's hold marker (`"off"`, `"timed"` or `"infinite"`). An absent key means timed.
    pub big_meter_hold: HoldMode,
    /// What 0 VU reads on the Big Meter, dBFS (a value outside -24 to -9 is brought into it). An
    /// absent key means -18.
    pub big_meter_reference_db: f32,
    /// The pair the Big Meter shows, by its left socket on the Audio I/O panel (`"out_3"`, `"in_1"`),
    /// not by its place in the list: another interface that has no such pair shows the first
    /// output pair instead. An absent key (or `null`) means the first output pair.
    pub big_meter_pair: Option<String>,
    /// How long a snapshot morph takes, in seconds (1 to 8; Mixer > Morph Time). An absent key
    /// means 2.
    pub morph_seconds: u8,
    /// The file browser panel shows on the left.
    pub file_browser_visible: bool,
    /// The Assistant pane shows on the right (docked, or in its window). It shows only while the
    /// assistant is on.
    pub assistant_visible: bool,
    /// The width the user gave the file browser column.
    pub file_browser_width: f64,
    /// The share of the panel's height given to its folder tree (the rest is the file list).
    pub file_browser_tree_fraction: f64,
    /// Selecting a file previews it at once. The sub-folder search is not kept.
    pub file_browser_auto_preview: bool,
    /// The folder the file list showed last.
    pub file_browser_folder: Option<PathBuf>,
    /// The folder the patch browser last used for each device type (type id to folder), so
    /// Browse on a device opens where its type was last browsed. Absent entries mean the
    /// library's Patches folder.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub patch_folders: BTreeMap<String, PathBuf>,
    /// Where each plugin's editor window was last, per plugin type id: the next window of that
    /// plugin opens there. Absent entries mean the platform's choice.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub plugin_windows: BTreeMap<String, PluginWindowGeom>,
    /// Which panes live in their own window and where every window was. An absent key means
    /// everything attached.
    pub windows: WindowsState,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            rack_split: DEFAULT_RACK_SPLIT,
            show_song: true,
            input_quantize: InputQuantize::OFF,
            show_console: false,
            console_maximised: false,
            show_console_links: false,
            show_tempo_lane: false,
            show_energy_lane: false,
            show_key_lane: false,
            show_chord_lane: false,
            show_video_row: true,
            video_row_collapsed: false,
            video_import_audio: false,
            show_marker_strip: true,
            show_song_overview: true,
            show_split_arrangement: false,
            split_fraction: DEFAULT_SPLIT_FRACTION,
            show_inspector: false,
            show_marker_list: false,
            show_rack_navigator: true,
            track_zoom: 1.0,
            piano_roll_key_height: KEY_HEIGHT,
            piano_roll_snap_scale: false,
            arrangement_snap: Snap::default(),
            piano_roll_snap: Snap::default(),
            snap_mode: SnapMode::default(),
            piano_roll_audition: true,
            piano_roll_neighbours: true,
            piano_roll_fold: Fold::Off,
            piano_keys_octave: DEFAULT_OCTAVE,
            piano_keys_velocity: DEFAULT_VELOCITY,
            video_size: atomik_ui::VideoSize::Fit,
            video_timecode: true,
            video_frame_number: false,
            show_fretboard: true,
            fretboard_left_handed: false,
            fretboard_labels: atomik_ui::FretLabels::Notes,
            fretboard_voicing: false,
            listen_offset_ms: 0,
            chord_trainer_scores: BTreeMap::new(),
            audio_editor_mode: AudioMode::Overview,
            fade_unit: FadeUnit::Ms,
            link_faders: false,
            meter_mode: MeterMode::Peak,
            show_cpu_meters: false,
            big_meter_visible: false,
            big_meter_mode: MeterMode::Vu,
            big_meter_hold: HoldMode::Timed,
            big_meter_reference_db: DEFAULT_VU_REFERENCE_DB,
            big_meter_pair: None,
            morph_seconds: 2,
            file_browser_visible: false,
            assistant_visible: false,
            file_browser_width: FileBrowserView::DEFAULT_WIDTH,
            file_browser_tree_fraction: DEFAULT_TREE_FRACTION,
            file_browser_auto_preview: true,
            file_browser_folder: None,
            patch_folders: BTreeMap::new(),
            plugin_windows: BTreeMap::new(),
            windows: WindowsState::default(),
        }
    }
}

impl UiState {
    /// The chord trainer's saved best scores (values out of range are brought into it).
    pub fn trainer_scores(&self) -> atomik_tab::trainer::Scores {
        atomik_tab::trainer::Scores::from_rows(self.chord_trainer_scores.iter().map(|(k, s)| {
            (
                k.clone(),
                atomik_tab::trainer::Best {
                    cpm: s.cpm,
                    hit_rate: s.hit_rate,
                    sessions: s.sessions,
                },
            )
        }))
    }

    /// Keeps the chord trainer's best scores.
    pub fn set_trainer_scores(&mut self, scores: &atomik_tab::trainer::Scores) {
        self.chord_trainer_scores = scores
            .rows()
            .map(|(k, b)| {
                (
                    k.to_owned(),
                    TrainerScore {
                        cpm: b.cpm,
                        hit_rate: b.hit_rate,
                        sessions: b.sessions,
                    },
                )
            })
            .collect();
    }

    /// Reads `path`; the defaults when it is missing or invalid (see [`Self::load_checked`]).
    pub fn load(path: &Path) -> Self {
        Self::load_checked(path).0
    }

    /// Reads `path`. A missing file gives the defaults. A file that cannot be parsed is renamed
    /// `<name>.bad` and gives the defaults and a message to show once.
    pub fn load_checked(path: &Path) -> (Self, Option<String>) {
        let Ok(text) = std::fs::read_to_string(path) else {
            return (Self::default(), None);
        };
        match serde_json::from_str::<Self>(&text) {
            Ok(state) => (state.sanitized(), None),
            Err(why) => {
                let note = match crate::recovery::quarantine(path) {
                    Some(bad) => format!(
                        "window state could not be read ({why}); it was kept as {} and the                          defaults are used",
                        bad.file_name()
                            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                    ),
                    None => {
                        format!("window state could not be read ({why}); the defaults are used")
                    }
                };
                (Self::default(), Some(note))
            }
        }
    }

    /// Writes `path` (creating its directory).
    ///
    /// # Errors
    /// The I/O error.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::recovery::atomic_write(path, (text + "\n").as_bytes())
    }

    /// The split clamped into 0.05..=0.95 (0.5 when not finite), the file browser width to at
    /// least its minimum and its tree share into 0.05..=0.95.
    pub fn sanitized(self) -> Self {
        let rack_split = if self.rack_split.is_finite() {
            self.rack_split.clamp(0.05, 0.95)
        } else {
            DEFAULT_RACK_SPLIT
        };
        let file_browser_width = if self.file_browser_width.is_finite() {
            self.file_browser_width.max(FileBrowserView::MIN_WIDTH)
        } else {
            FileBrowserView::DEFAULT_WIDTH
        };
        let file_browser_tree_fraction = if self.file_browser_tree_fraction.is_finite() {
            self.file_browser_tree_fraction.clamp(0.05, 0.95)
        } else {
            DEFAULT_TREE_FRACTION
        };
        let track_zoom = clamp_track_zoom(self.track_zoom);
        let split_fraction = clamp_split_fraction(self.split_fraction);
        let piano_roll_key_height = if self.piano_roll_key_height.is_finite() {
            self.piano_roll_key_height
                .clamp(MIN_KEY_HEIGHT, MAX_KEY_HEIGHT)
        } else {
            KEY_HEIGHT
        };
        let big_meter_reference_db = if self.big_meter_reference_db.is_finite() {
            self.big_meter_reference_db
                .clamp(MIN_VU_REFERENCE_DB, MAX_VU_REFERENCE_DB)
        } else {
            DEFAULT_VU_REFERENCE_DB
        };
        let piano_keys_octave = self.piano_keys_octave.clamp(OCTAVES.0, OCTAVES.1);
        let piano_keys_velocity = self.piano_keys_velocity.clamp(1, 127);
        Self {
            rack_split,
            big_meter_reference_db,
            piano_keys_octave,
            piano_keys_velocity,
            file_browser_width,
            file_browser_tree_fraction,
            track_zoom,
            split_fraction,
            piano_roll_key_height,
            plugin_windows: sanitized_geoms(self.plugin_windows),
            windows: self.windows.sanitized(),
            ..self
        }
    }
}

/// The file browser library file name.
pub const LIBRARY_FILE: &str = "library.json";

/// The file browser library (favourites, tags, bookmarks) next to a settings file: the
/// `<config dir>/library.json` of the default settings path.
pub fn library_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name(LIBRARY_FILE)
}

/// The UI state file next to a settings file.
pub fn ui_state_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name(UI_STATE_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_big_meter_pair_round_trips_and_an_older_file_has_none() {
        let dir = std::env::temp_dir().join(format!("atomik-ui-state-pair-{}", std::process::id()));
        let path = dir.join(UI_STATE_FILE);
        let _ = std::fs::remove_file(&path);
        assert_eq!(UiState::default().big_meter_pair, None);
        let s = UiState {
            big_meter_pair: Some("out_3".into()),
            ..UiState::default()
        };
        s.save(&path).unwrap();
        assert_eq!(
            UiState::load(&path).big_meter_pair.as_deref(),
            Some("out_3")
        );
        std::fs::write(&path, r#"{"big_meter_mode": "ppm"}"#).unwrap();
        assert_eq!(UiState::load(&path).big_meter_pair, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_or_bad_files_give_defaults_and_values_round_trip() {
        let dir = std::env::temp_dir().join(format!("atomik-ui-state-{}", std::process::id()));
        let path = dir.join(UI_STATE_FILE);
        let _ = std::fs::remove_file(&path);
        assert_eq!(UiState::load(&path), UiState::default());
        let s = UiState {
            rack_split: 0.3,
            show_song: false,
            input_quantize: InputQuantize::EIGHTH,
            show_console: true,
            console_maximised: true,
            show_console_links: true,
            show_tempo_lane: true,
            show_energy_lane: true,
            show_key_lane: true,
            show_chord_lane: true,
            show_video_row: false,
            video_row_collapsed: true,
            video_import_audio: true,
            show_marker_strip: false,
            show_song_overview: false,
            show_split_arrangement: true,
            split_fraction: 0.3,
            show_inspector: true,
            show_marker_list: true,
            show_rack_navigator: false,
            track_zoom: 1.75,
            piano_roll_key_height: 30.0,
            piano_roll_snap_scale: true,
            piano_roll_fold: Fold::Used,
            audio_editor_mode: AudioMode::Slice,
            fade_unit: FadeUnit::Ticks,
            file_browser_visible: true,
            ..UiState::default()
        };
        s.save(&path).unwrap();
        assert_eq!(UiState::load(&path), s);
        std::fs::write(&path, "{ nope").unwrap();
        assert_eq!(UiState::load(&path), UiState::default());
        std::fs::write(&path, r#"{"rack_split": 7}"#).unwrap();
        assert!((UiState::load(&path).rack_split - 0.95).abs() < 1e-12);
        // The console links key: absent means off; a file from an older version keeps its other
        // values.
        std::fs::write(&path, r#"{"rack_split": 0.4, "show_song": false}"#).unwrap();
        let old = UiState::load(&path);
        assert!(!old.show_console_links);
        assert!(!old.show_tempo_lane, "an older file has no tempo lane");
        assert!(!old.show_energy_lane, "an older file has no energy lane");
        assert!(
            !old.show_key_lane && !old.show_chord_lane,
            "nor key and chord lanes"
        );
        assert!(old.show_video_row, "an older file shows the video row");
        assert!(!old.video_row_collapsed, "an older file has it open");
        assert!(
            !old.video_import_audio,
            "an older file imports the film alone"
        );
        assert!(
            old.show_marker_strip,
            "an older file shows the marker strip"
        );
        assert!(!old.show_marker_list, "an older file has no marker list");
        assert!(!old.show_song);
        assert!(old.show_rack_navigator, "an older file shows the navigator");
        assert!(
            (old.track_zoom - 1.0).abs() < 1e-12
                && (old.piano_roll_key_height - 12.0).abs() < 1e-12,
            "an older file has the default zooms"
        );
        assert!(
            !old.piano_roll_snap_scale && old.piano_roll_fold == Fold::Off,
            "an older file has no snap to scale and no fold"
        );
        std::fs::write(&path, r#"{"piano_roll_fold": "scale"}"#).unwrap();
        assert_eq!(UiState::load(&path).piano_roll_fold, Fold::Scale);
        std::fs::write(&path, r#"{"piano_roll_fold": "sideways"}"#).unwrap();
        assert_eq!(
            UiState::load(&path),
            UiState::default(),
            "an unknown fold: the defaults"
        );
        std::fs::write(
            &path,
            r#"{"split_fraction": 9, "show_split_arrangement": true}"#,
        )
        .unwrap();
        let split = UiState::load(&path);
        assert!(split.show_split_arrangement && (split.split_fraction - 0.85).abs() < 1e-12);
        std::fs::write(&path, r#"{"split_fraction": null}"#).unwrap();
        assert_eq!(UiState::load(&path), UiState::default());
        std::fs::write(&path, r#"{"track_zoom": 99, "piano_roll_key_height": 1}"#).unwrap();
        let wild = UiState::load(&path);
        assert!(
            (wild.track_zoom - 4.0).abs() < 1e-12
                && (wild.piano_roll_key_height - 6.0).abs() < 1e-12
        );
        std::fs::write(
            &path,
            r#"{"track_zoom": null, "piano_roll_key_height": "x"}"#,
        )
        .unwrap();
        assert_eq!(
            UiState::load(&path),
            UiState::default(),
            "unusable values: the defaults"
        );
        // The retired switch of the console devices is ignored: the file still loads whole.
        std::fs::write(
            &path,
            r#"{"show_console_devices": false, "console_notice_seen": true, "show_song": false}"#,
        )
        .unwrap();
        let retired = UiState::load(&path);
        assert!(!retired.show_song, "the other keys of that file still load");
        std::fs::write(&path, r#"{"show_rack_navigator": false}"#).unwrap();
        assert!(!UiState::load(&path).show_rack_navigator);
        assert_eq!(
            ui_state_path(Path::new("a/settings.json")),
            Path::new("a").join(UI_STATE_FILE)
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_file_browser_keys_default_round_trip_and_are_sanitized() {
        let dir = std::env::temp_dir().join(format!("atomik-ui-state-fb-{}", std::process::id()));
        let path = dir.join(UI_STATE_FILE);
        let _ = std::fs::remove_dir_all(&dir);
        // Absent keys are the defaults (an older file keeps loading).
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"show_song": false}"#).unwrap();
        let old = UiState::load(&path);
        assert!(!old.file_browser_visible);
        assert_eq!(old.file_browser_width, FileBrowserView::DEFAULT_WIDTH);
        assert_eq!(old.file_browser_tree_fraction, 0.4);
        assert!(old.file_browser_auto_preview);
        assert_eq!(old.file_browser_folder, None);
        // They round trip, and the recursive search is not among them.
        let s = UiState {
            file_browser_visible: true,
            file_browser_width: 410.0,
            file_browser_tree_fraction: 0.3,
            file_browser_auto_preview: false,
            file_browser_folder: Some(PathBuf::from("samples/drums")),
            ..UiState::default()
        };
        s.save(&path).unwrap();
        assert_eq!(UiState::load(&path), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("recursive"), "{text}");
        // Nonsense values are repaired.
        std::fs::write(
            &path,
            r#"{"file_browser_width": 3, "file_browser_tree_fraction": 7}"#,
        )
        .unwrap();
        let bad = UiState::load(&path);
        assert_eq!(bad.file_browser_width, FileBrowserView::MIN_WIDTH);
        assert_eq!(bad.file_browser_tree_fraction, 0.95);
        std::fs::write(
            &path,
            r#"{"file_browser_width": -1e30, "file_browser_tree_fraction": 0}"#,
        )
        .unwrap();
        let low = UiState::load(&path);
        assert_eq!(low.file_browser_tree_fraction, 0.05);
        assert!(low.file_browser_width >= FileBrowserView::MIN_WIDTH);
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod plugin_window_tests {
    use super::*;

    #[test]
    fn plugin_window_geometry_round_trips_and_an_older_file_has_none() {
        let dir = std::env::temp_dir().join(format!("atomik-ui-state-pw-{}", std::process::id()));
        let path = dir.join(UI_STATE_FILE);
        let mut s = UiState::default();
        s.plugin_windows.insert(
            "clap.vendor.synth".into(),
            PluginWindowGeom {
                x: -1200,
                y: 80,
                w: 900,
                h: 600,
            },
        );
        s.save(&path).unwrap();
        assert_eq!(UiState::load(&path), s);
        std::fs::write(&path, r#"{"rack_split": 0.4}"#).unwrap();
        assert!(UiState::load(&path).plugin_windows.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn nonsense_geometry_is_dropped_and_the_rest_kept() {
        let dir = std::env::temp_dir().join(format!("atomik-ui-state-pw2-{}", std::process::id()));
        let path = dir.join(UI_STATE_FILE);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            r#"{"plugin_windows": {"a": {"x":0,"y":0,"w":1,"h":500}, "b": {"x":5,"y":6,"w":800,"h":500}, "c": {"x":99999999,"y":0,"w":800,"h":500}}}"#,
        )
        .unwrap();
        let loaded = UiState::load(&path);
        assert_eq!(loaded.plugin_windows.len(), 1);
        assert_eq!(loaded.plugin_windows["b"].x, 5);
        std::fs::remove_dir_all(&dir).ok();
    }
}
