//! Drum machines in the app core: the step editor pane, the
//! Edit button's "create a pattern" path and the per-device-type import rule.
//!
//! # Imports
//!
//! `UiAction::ImportSamples` goes through the same worker, asset cache and one-`SetZones`
//! step as for the sampler; only the zone rule differs, by device type
//! ([`AppCore::import_zones`]): a sampler maps the files with `auto_map`, a drum machine puts
//! them on the pad under `at_key` (`with_pad_files`, velocity layers) or, with no key, fills
//! the empty pads in order (`fill_empty_pads`; files left over are counted in the status
//! message). Maps go to the engine exactly as for the sampler (`takes_samples`).
//!
//! # Step editor pane
//!
//! [`Pane::StepEditor`](crate::Pane::StepEditor) shows [`StepEditorView`] in place of the
//! arrangement, exclusive with the piano roll, the sample editor and the console (the shell
//! owns the console). It opens on [`UiAction::OpenStepEditor`] (a `None` clip is resolved
//! with [`StepEditorView::resolve_clip`]: the selected note clip of the drum machine's track,
//! else the clip under the playhead, else the empty state), on a double-click on a note clip
//! of a drum machine's track in the arrangement (the arrangement emits `OpenPianoRoll`; the
//! app branches by device type; the piano roll stays reachable with View > Piano Roll), and
//! on View > Step Editor. It closes on [`UiAction::CloseStepEditor`], when the device or the
//! clip goes away (`is_present`), and on a new or opened document.
//!
//! # Creating a pattern
//!
//! [`UiAction::CreateStepClip`] adds a note clip of `16 x 1/16` (one 4/4 bar) with that grid
//! at the playhead snapped to the bar. The clip is one undo step: an `AddClip`, or, if the
//! device has no track yet, a `Command::Batch` of `AddTrack` and `AddClip`, so one undo takes
//! the clip and the new track away together.

use super::AppCore;
use crate::sink::EngineSink;
use atomik_model::{
    Clip, ClipContent, ClipId, Command, DeviceKey, RackDevice, SongCommand, StepGrid,
    StepResolution, ZoneDoc, auto_map, fill_empty_pads, pad_of_key, with_pad_files,
};
use atomik_ui::StepEditorView;

/// The drum machine's device type.
pub(super) const DRUM_MACHINE: &str = "atomik.drum-machine";

/// The grid of a new pattern: 16 steps of 1/16, no swing.
const NEW_GRID: StepGrid = StepGrid {
    resolution: StepResolution::Sixteenth,
    steps: 16,
    swing: 0,
};

/// One pad of the starter kit: `(pad, module, [(param without the `padN.` prefix, value)])`.
/// Modules: 1 kick, 2 snare, 3 hat, 4 tom, 5 tone, 6 noise.
type StarterPad = (u8, u8, &'static [(&'static str, f32)]);

/// The kit a new drum machine plays with no sample: synthesised pads on the GM keys (kick on
/// pad 1, rim 2, snare 3, clap 4, low tom 6, closed hat 7, mid tom 10, open hat 11, crash 14),
/// so a pattern sounds right away and any drum pattern lands on the usual drums. The closed and
/// the open hat share a choke group, as in the factory kits.
const STARTER_KIT: &[StarterPad] = &[
    (
        1,
        1,
        &[
            ("body", 0.65),
            ("snap", 0.3),
            ("sweep", 0.55),
            ("tune", -2.0),
            ("decay", 420.0),
        ],
    ),
    (
        2,
        5,
        &[
            ("body", 0.9),
            ("snap", 0.95),
            ("sweep", 0.0),
            ("tune", 17.0),
            ("decay", 70.0),
            ("level", -4.0),
        ],
    ),
    (
        3,
        2,
        &[
            ("body", 0.65),
            ("snap", 0.5),
            ("tune", -3.0),
            ("decay", 240.0),
        ],
    ),
    (
        4,
        6,
        &[
            ("body", 0.45),
            ("snap", 0.35),
            ("sweep", 0.3),
            ("decay", 170.0),
            ("level", -2.0),
        ],
    ),
    (
        6,
        4,
        &[
            ("body", 0.5),
            ("snap", 0.3),
            ("sweep", 0.5),
            ("tune", -3.0),
            ("decay", 320.0),
            ("pan", -0.25),
        ],
    ),
    (
        7,
        3,
        &[
            ("body", 0.45),
            ("snap", 0.5),
            ("decay", 55.0),
            ("level", -5.0),
            ("pan", 0.2),
            ("choke", 1.0),
        ],
    ),
    (
        10,
        4,
        &[
            ("body", 0.5),
            ("snap", 0.3),
            ("sweep", 0.5),
            ("tune", 4.0),
            ("decay", 280.0),
            ("pan", 0.25),
        ],
    ),
    (
        11,
        3,
        &[
            ("body", 0.45),
            ("snap", 0.55),
            ("decay", 300.0),
            ("level", -6.0),
            ("pan", 0.2),
            ("choke", 1.0),
        ],
    ),
    (
        14,
        3,
        &[
            ("body", 0.6),
            ("snap", 0.7),
            ("decay", 900.0),
            ("level", -8.0),
        ],
    ),
];

/// The params that give a new drum machine the starter kit.
pub(super) fn starter_kit_params() -> Vec<(String, f32)> {
    let mut out = Vec::new();
    for (pad, module, params) in STARTER_KIT {
        out.push((format!("pad{pad}.module"), f32::from(*module)));
        for (name, value) in *params {
            out.push((format!("pad{pad}.{name}"), *value));
        }
    }
    out
}

/// The zones after importing `files` into `device`, and the names of the files that found no
/// pad (a drum machine's background drop with more files than empty pads; in the byte order
/// of the file names, the last ones). A granular sampler's one zone is the first file, replacing
/// the old zones.
pub(super) fn zones_after_import(
    device: &RackDevice,
    files: &[(String, String, u64)],
    at_key: Option<u8>,
    add: bool,
) -> (Vec<ZoneDoc>, Vec<String>) {
    if device.type_id == DRUM_MACHINE {
        return match at_key.and_then(pad_of_key) {
            Some(pad) => (with_pad_files(&device.zones, pad, files), Vec::new()),
            None => {
                let (zones, dropped) = fill_empty_pads(&device.zones, files);
                let mut names: Vec<&String> = files.iter().map(|f| &f.1).collect();
                names.sort();
                let skip = names.len() - dropped.min(names.len());
                (zones, names.into_iter().skip(skip).cloned().collect())
            }
        };
    }
    if add && super::samples::is_granular_type(&device.type_id) {
        // The granular sampler keeps its zones and gains one per file.
        let mut zones = device.zones.clone();
        zones.extend(auto_map(files, at_key));
        return (zones, Vec::new());
    }
    if super::samples::takes_one_sample(&device.type_id) {
        // One sample: the first file replaces the old one.
        return (auto_map(&files[..files.len().min(1)], at_key), Vec::new());
    }
    let mut zones = device.zones.clone();
    zones.extend(auto_map(files, at_key));
    (zones, Vec::new())
}

impl<S: EngineSink> AppCore<S> {
    // ------------------------------------------------------------------ step editor pane

    /// The step editor.
    pub fn step_editor(&self) -> &StepEditorView {
        &self.step_editor
    }

    /// The step editor, mutably (bounds, scale, focus).
    pub fn step_editor_mut(&mut self) -> &mut StepEditorView {
        &mut self.step_editor
    }

    /// The drum machine open in the step editor (shown in place of the arrangement).
    pub fn step_editor_device(&self) -> Option<&DeviceKey> {
        self.step_editor.device()
    }

    fn is_drum_machine(&self, device: &DeviceKey) -> bool {
        self.doc()
            .device(device)
            .is_some_and(|d| d.type_id == DRUM_MACHINE)
    }

    /// The drum machine whose track holds clip `id`, if any.
    pub(super) fn drum_device_of_clip(&self, id: ClipId) -> Option<DeviceKey> {
        let (track, _, _) = self.doc().song.clip(id)?;
        let device = track.device.clone();
        self.is_drum_machine(&device).then_some(device)
    }

    /// Opens the step editor on a drum machine (ignored for other devices) and a clip; `None`
    /// resolves the selected note clip of its track, else the clip under the playhead, else
    /// the empty state. It replaces the piano roll and the sample editor.
    pub fn open_step_editor(&mut self, device: DeviceKey, clip: Option<ClipId>) {
        if self.refuse_inner(&device, "the step editor") {
            return;
        }
        if !self.is_drum_machine(&device) {
            return;
        }
        let clip = clip.or_else(|| {
            let selected = self.arrangement.selected_clips().first().copied();
            StepEditorView::resolve_clip(self.doc(), &device, selected, self.position)
        });
        self.close_piano_roll();
        self.close_sample_editor();
        self.close_slice_editor();
        self.close_audio_editor();
        self.close_seq_editor();
        self.close_container_editor();
        if let Some(id) = clip {
            self.loop_short_pattern(id);
        }
        self.step_editor.open(device, clip);
        self.step_editor.sync(self.document.doc(), &self.registry);
    }

    /// A drum machine the user just created plays the starter kit instead of 16 empty sample
    /// pads. It joins the creation's undo step. A machine that already has a module or a sample
    /// on a pad is left alone (a restored song and a loaded kit set their own pads).
    pub(super) fn give_starter_kit(&mut self, pre_keys: &std::collections::BTreeSet<DeviceKey>) {
        let doc = self.doc();
        let fresh: Vec<DeviceKey> = doc
            .devices
            .iter()
            .filter(|d| d.type_id == DRUM_MACHINE && !pre_keys.contains(&d.key))
            .filter(|d| d.zones.is_empty() && !d.params.keys().any(|k| k.ends_with(".module")))
            .map(|d| d.key.clone())
            .collect();
        for key in fresh {
            let batch = starter_kit_params()
                .into_iter()
                .map(|(param, value)| Command::SetParam {
                    key: key.clone(),
                    param,
                    value,
                    merge: None,
                })
                .collect();
            self.join_next = true;
            // A rejection is reported to the view; the machine keeps its empty pads.
            let _ = self.apply_command(Command::Batch(batch));
            self.join_next = false;
        }
    }

    /// A drum clip longer than its pattern (drawn over four bars, with a one-bar pattern) repeats
    /// the pattern: its loop length is set to the pattern length, in one undo step. Only a note
    /// clip with no loop yet, no offset and no note outside the pattern is changed, so a
    /// recorded or imported clip that fills its length is left as it is.
    fn loop_short_pattern(&mut self, id: ClipId) {
        let Some((_, _, clip)) = self.doc().song.clip(id) else {
            return;
        };
        let ClipContent::Notes(notes) = &clip.content else {
            return;
        };
        let grid = clip.grid.unwrap_or(atomik_ui::step_editor::DEFAULT_GRID);
        let pattern = grid.resolution.ticks() * i64::from(grid.steps);
        if clip.loop_length.is_some()
            || clip.offset != 0
            || clip.length <= pattern
            || notes.iter().any(|n| n.tick < 0 || n.tick >= pattern)
        {
            return;
        }
        let command = Command::Song(SongCommand::SetClipGeometry {
            id,
            start: clip.start,
            length: clip.length,
            offset: 0,
            loop_length: Some(pattern),
            muted: clip.muted,
            merge: None,
        });
        // A clip the model refuses (a pattern too short for the length) stays as it was.
        let _ = self.apply_command(command);
        self.document.end_merge();
    }

    /// The drum machine the step editor opens on by default: the selected one, else the first one
    /// of the rack. `None` when the rack has no drum machine.
    pub(super) fn default_drum_machine(&self) -> Option<DeviceKey> {
        let doc = self.doc();
        let is_drum = |d: &RackDevice| d.type_id == DRUM_MACHINE;
        self.view
            .selected()
            .and_then(|k| doc.device(k))
            .filter(|d| is_drum(d))
            .or_else(|| doc.devices.iter().find(|d| is_drum(d)))
            .map(|d| d.key.clone())
    }

    /// Opens the step editor on the selected drum machine, else the first one of the rack.
    /// False when the rack has no drum machine.
    pub fn open_step_editor_default(&mut self) -> bool {
        match self.default_drum_machine() {
            Some(key) => {
                self.open_step_editor(key, None);
                true
            }
            None => false,
        }
    }

    /// Closes the step editor (the arrangement shows again).
    pub fn close_step_editor(&mut self) {
        self.step_editor.close();
    }

    // ------------------------------------------------------------------ creating a pattern

    /// Adds a one-bar `16 x 1/16` note clip on the drum machine's track at the playhead
    /// snapped to the bar (the track is created with it if the device has none, in one undo
    /// step) and opens the step editor on it.
    pub fn create_step_clip(&mut self, device: DeviceKey) {
        if self.refuse_inner(&device, "a step clip") {
            return;
        }
        if !self.is_drum_machine(&device) {
            return self.reject(format!("{device} is not a drum machine"));
        }
        let song = &self.doc().song;
        let start = song.nearest_bar_line(self.position).max(0);
        let has_track = song.track(&device).is_some();
        let step = NEW_GRID.resolution.ticks();
        let clip = Clip {
            id: ClipId(0),
            start,
            length: step * i64::from(NEW_GRID.steps),
            offset: 0,
            loop_length: None,
            muted: false,
            scale: None,
            param_lanes: Vec::new(),
            midi: Default::default(),
            groove: None,
            follow_song_key: true,
            pattern_offset: 0,
            controllers: Vec::new(),
            name: None,
            color: None,
            grid: Some(NEW_GRID),
            content: ClipContent::Notes(Vec::new().into()),
        };
        let add_clip = Command::Song(SongCommand::AddClip {
            device: device.clone(),
            lane: 0,
            clip,
        });
        let command = if has_track {
            add_clip
        } else {
            Command::Batch(vec![
                Command::Song(SongCommand::AddTrack {
                    device: device.clone(),
                }),
                add_clip,
            ])
        };
        let added = self.apply_command(command);
        self.document.end_merge();
        if added.is_err() {
            return;
        }
        let id = self.document.last_clip_id();
        self.arrangement
            .set_selected_clips(&id.into_iter().collect::<Vec<_>>());
        self.open_step_editor(device, id);
    }
}
