//! MIDI files in the app core: File > Import MIDI and File > Export MIDI (clip, track, song).
//!
//! The conversion between files and the model is in [`crate::midi_file`]; this module picks what
//! to export, reads and writes the files and applies an import as one undo step.
//!
//! **Export** writes the note clip open in the piano roll or selected in the arrangement
//! (type 0), the selected note track (type 0 with the song's tempo map, meter and markers) or
//! the whole song (type 1), at the resolution File > MIDI Export Resolution chose (the native
//! 15 360 ticks per quarter note, 960 or 480). The command is disabled when there is nothing to
//! write.
//!
//! **Import** has two forms:
//! - *Import MIDI* puts the whole file in **one clip** on the selected note track at the snapped
//!   playhead (all MIDI tracks and channels merged, controllers included, the song's tempo and
//!   meter untouched). With no note track selected, it makes **new tracks** instead, one per
//!   MIDI track and channel with notes, each with a poly synth, all at the playhead.
//! - *Import MIDI as Song* always makes new tracks, from tick 0, and also takes the file's
//!   tempo map and meter map (they replace the song's) and its markers (added to the song's).
//!
//! **Groove from a file.** [`AppCore::groove_from_midi`] reads a MIDI file the way an import does
//! but adds no clip: the onsets and velocities of all its notes are measured against a step
//! (as EXTRACT GROOVE FROM CLIP measures a clip) and the result is added to the song's groove
//! library under the file's name. It is one undo step. The quantize panel's FROM MIDI FILE
//! button picks the file, and a MIDI file dropped on the open panel does the same.
//!
//! A MIDI file dropped on the window always makes new tracks at the playhead (the selection does
//! not matter). Dropped on the arrangement ([`AppCore::import_midi_at`]) it goes where it lands:
//! on a note lane it is one clip on that lane at the snapped drop position (a file of several
//! tracks and channels is merged into the one clip, as *Import MIDI* does); below the tracks it
//! makes new tracks starting at the drop position. Double-clicking a MIDI file in the file
//! browser is *Import MIDI*. All of them are one undo step and select the new clips. A file
//! that cannot be read is reported by name; nothing changes then.

use super::*;
use crate::midi_file::{self, MidiResolution, MidiSong, MidiTrack};
use atomik_model::groove::{MAX_GROOVE_NAME, builtin_groove, extract_groove};
use atomik_model::{
    ClipContent, ImportedTrack, MidiImport, StepResolution, TrackSound, WorkflowCommand,
};

/// The instrument a track made by a MIDI import plays.
pub const IMPORT_INSTRUMENT: &str = "atomik.poly-synth";

/// The biggest MIDI file read (a real file is a few hundred kilobytes at most).
const MAX_MIDI_BYTES: u64 = 64 * 1024 * 1024;

/// What File > Export MIDI writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiExport {
    /// The selected note clip.
    Clip,
    /// The selected note track.
    Track,
    /// The whole song.
    Song,
}

impl MidiExport {
    /// What the user has to do first when there is nothing to export.
    pub fn needs(self) -> &'static str {
        match self {
            MidiExport::Clip => "select a note clip to export",
            MidiExport::Track => "select a note track to export",
            MidiExport::Song => "the song has no note tracks to export",
        }
    }

    /// The word for messages and file names.
    pub fn word(self) -> &'static str {
        match self {
            MidiExport::Clip => "clip",
            MidiExport::Track => "track",
            MidiExport::Song => "song",
        }
    }
}

/// Where an import puts the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ImportMode {
    /// One clip on the selected note track, else new tracks.
    Auto,
    /// New tracks at the playhead.
    Tracks,
    /// New tracks from the start, with the tempo map, meter map and markers.
    Song,
}

/// Where on the timeline an import goes, when the gesture said (a drop on the arrangement);
/// the default is the snapped playhead and whatever the selection gives.
#[derive(Debug, Clone, Default)]
pub(super) struct Place {
    /// The snapped song tick of the first clip.
    pub(super) tick: Option<i64>,
    /// The note lane (the track's instrument, an index into its lanes) of a drop on a lane.
    lane: Option<(DeviceKey, usize)>,
}

impl<S: EngineSink> AppCore<S> {
    fn is_note_track(&self, device: &DeviceKey) -> bool {
        self.doc()
            .song
            .track(device)
            .is_some_and(|t| t.lanes.first().is_some_and(|l| l.kind.is_notes()))
    }

    /// The note clip File > Export MIDI Clip writes: the first note clip selected in the
    /// arrangement, else the clip open in the piano roll.
    pub fn midi_clip_source(&self) -> Option<ClipId> {
        let song = &self.doc().song;
        let note_clip = |id: &ClipId| {
            song.clip(*id)
                .is_some_and(|(_, _, c)| matches!(c.content, ClipContent::Notes(_)))
        };
        self.arrangement
            .selected_clips()
            .into_iter()
            .find(note_clip)
            .or_else(|| self.piano_clip.filter(note_clip))
    }

    /// The note track File > Export MIDI Track writes and File > Import MIDI fills: the track
    /// selected in the arrangement, else the track of a selected or open clip, else the
    /// selected device when it has a note track.
    pub fn midi_track_source(&self) -> Option<DeviceKey> {
        let song = &self.doc().song;
        let of_clip = |id: ClipId| song.clip(id).map(|(t, _, _)| t.device.clone());
        self.arrangement
            .selected_track()
            .cloned()
            .or_else(|| {
                self.arrangement
                    .selected_clips()
                    .into_iter()
                    .find_map(of_clip)
            })
            .or_else(|| self.piano_clip.and_then(of_clip))
            .filter(|d| self.is_note_track(d))
            .or_else(|| {
                self.view
                    .selected()
                    .cloned()
                    .filter(|d| self.is_note_track(d))
            })
    }

    /// The ticks per quarter note a MIDI file is written at.
    pub fn midi_resolution(&self) -> MidiResolution {
        self.midi_resolution
    }

    /// Chooses the resolution of the MIDI files written from now on (the shell keeps it in the
    /// workflow preferences).
    pub fn set_midi_resolution(&mut self, resolution: MidiResolution) {
        self.midi_resolution = resolution;
    }

    /// True when File > Export MIDI can write `what`.
    pub fn can_export_midi(&self, what: MidiExport) -> bool {
        match what {
            MidiExport::Clip => self.midi_clip_source().is_some(),
            MidiExport::Track => self.midi_track_source().is_some(),
            MidiExport::Song => self
                .doc()
                .song
                .tracks
                .iter()
                .any(|t| self.is_note_track(&t.device)),
        }
    }

    pub(super) fn device_name(&self, key: &DeviceKey) -> String {
        self.doc()
            .device(key)
            .map_or_else(|| key.0.clone(), |d| d.name.clone())
    }

    pub(super) fn project_name(&self) -> String {
        self.file
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| "Song".to_owned(), |n| n.to_string_lossy().into_owned())
    }

    /// The file name the export dialog offers (without the extension).
    pub fn midi_export_name(&self, what: MidiExport) -> String {
        let name = match what {
            MidiExport::Clip => self
                .midi_clip_source()
                .and_then(|id| self.doc().song.clip(id))
                .map(|(t, _, _)| self.device_name(&t.device)),
            MidiExport::Track => self.midi_track_source().map(|d| self.device_name(&d)),
            MidiExport::Song => None,
        };
        name.unwrap_or_else(|| self.project_name())
    }

    /// The bytes of the MIDI file for `what`, or why there are none.
    fn midi_bytes(&self, what: MidiExport) -> Result<Vec<u8>, String> {
        let song = &self.doc().song;
        match what {
            MidiExport::Clip => {
                let id = self.midi_clip_source().ok_or(what.needs())?;
                let (track, _, clip) = song.clip(id).ok_or("the clip is gone")?;
                // A named clip is exported under its own name.
                let name = clip
                    .name
                    .clone()
                    .unwrap_or_else(|| self.device_name(&track.device));
                Ok(midi_file::clip_file(
                    song,
                    clip,
                    &name,
                    self.midi_resolution,
                ))
            }
            MidiExport::Track => {
                let device = self.midi_track_source().ok_or(what.needs())?;
                let track = song.track(&device).ok_or("the track is gone")?;
                Ok(midi_file::track_file(
                    song,
                    track,
                    &self.device_name(&device),
                    self.midi_resolution,
                ))
            }
            MidiExport::Song => {
                if !self.can_export_midi(MidiExport::Song) {
                    return Err(what.needs().to_owned());
                }
                Ok(midi_file::song_file(
                    song,
                    &self.project_name(),
                    &|k| self.device_name(k),
                    self.midi_resolution,
                ))
            }
        }
    }

    /// Writes the MIDI file for `what` to `path` and says so (or why not) in the view.
    pub fn export_midi(&mut self, what: MidiExport, path: &Path) {
        let message = match self.midi_bytes(what).and_then(|bytes| {
            crate::recovery::atomic_write(path, &bytes)
                .map_err(|e| format!("{}: {e}", path.display()))
        }) {
            Ok(()) => format!(
                "Exported the {} to {}",
                what.word(),
                path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned()
                )
            ),
            Err(e) => e,
        };
        self.report(message);
    }

    /// Reads the file at `path` and imports it (see the module docs): `as_song` also takes the
    /// tempo map, the meter map and the markers and always makes new tracks.
    pub fn import_midi(&mut self, path: &Path, as_song: bool) {
        let mode = if as_song {
            ImportMode::Song
        } else {
            ImportMode::Auto
        };
        self.import_midi_as(path, mode, Place::default());
    }

    /// Reads the file at `path` and always makes new tracks from it, at the snapped playhead,
    /// whatever is selected (what a MIDI file dropped on the window does).
    pub fn import_midi_tracks(&mut self, path: &Path) {
        self.import_midi_as(path, ImportMode::Tracks, Place::default());
    }

    /// Imports the file at `path` where it was dropped on the arrangement, at the snapped song
    /// tick `tick`: with `lane` (the track's instrument and an index into its lanes) the whole
    /// file becomes one clip on that note lane, as File > Import MIDI makes it on a selected
    /// track; with `None` (dropped below the tracks) it makes new tracks. A lane that is not a
    /// note lane any more is reported and nothing changes.
    pub fn import_midi_at(&mut self, path: &Path, lane: Option<(DeviceKey, usize)>, tick: i64) {
        let mode = if lane.is_some() {
            ImportMode::Auto
        } else {
            ImportMode::Tracks
        };
        let place = Place {
            tick: Some(tick.max(0)),
            lane,
        };
        self.import_midi_as(path, mode, place);
    }

    /// Puts all the notes of the MIDI file at `path` in slot `row` of note track `device` as one
    /// launcher clip (a MIDI file dropped on a slot). A file that cannot be read, has no notes or
    /// does not fit a slot is reported and nothing changes.
    pub fn import_midi_slot(&mut self, path: &Path, device: DeviceKey, row: usize) {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let result = read_midi(path).and_then(|midi| {
            let clip = midi.merged().into_clip(0, &self.doc().song);
            if !clip.content.is_notes() {
                return Err("the file has no notes".to_owned());
            }
            self.apply_command(Command::Song(SongCommand::Launcher(
                atomik_model::LauncherCommand::SetSlot {
                    device,
                    row,
                    clip: atomik_model::LauncherClip {
                        clip,
                        quantize: None,
                    },
                },
            )))
            .map_err(|e| e.to_string())
        });
        if let Err(e) = result {
            self.report(format!("{name}: {e}"));
        }
    }

    /// Measures the feel of the MIDI file at `path` as a groove and adds it to the song's
    /// library: all the notes of all its tracks and channels count, from the start of the file
    /// (its bar 1 is the song's), measured against `step` in `slots` slots (see
    /// `extract_groove`). The groove is called after the file (a taken name gets a number);
    /// returns its name, `None` after a reported failure (an unreadable file, a file without
    /// notes). One undo step.
    pub fn groove_from_midi(
        &mut self,
        path: &Path,
        step: StepResolution,
        slots: usize,
    ) -> Option<String> {
        let file = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let result = read_midi(path).and_then(|midi| {
            let notes = midi.merged().notes;
            if notes.is_empty() {
                return Err("the file has no notes to measure".to_owned());
            }
            let name = self.free_groove_name(path);
            let groove = extract_groove(&name, &notes, 0, step, slots)?;
            self.apply_command(Command::Song(SongCommand::SetGroove(groove)))
                .map_err(|e| e.to_string())?;
            Ok((name, notes.len()))
        });
        match result {
            Ok((name, count)) => {
                self.report(format!(
                    "Added the groove {name} from {count} notes of {file}"
                ));
                Some(name)
            }
            Err(e) => {
                self.report(format!("{file}: {e}"));
                None
            }
        }
    }

    /// The name for a groove made from the file at `path`: its name without the extension, cut
    /// to what a groove name allows, and numbered when the song or the built-in grooves have it.
    fn free_groove_name(&self, path: &Path) -> String {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Groove".to_owned());
        self.free_groove_name_from(&stem)
    }

    /// The name for a groove called `stem`: cut to what a groove name allows and numbered when
    /// the song or the built-in grooves have it.
    pub(super) fn free_groove_name_from(&self, stem: &str) -> String {
        let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>().trim().to_owned();
        let taken = |n: &str| self.doc().song.groove(n).is_some() || builtin_groove(n).is_some();
        let base = cut(stem, MAX_GROOVE_NAME);
        if !taken(&base) {
            return base;
        }
        (2..)
            .map(|i| {
                let suffix = format!(" {i}");
                let room = MAX_GROOVE_NAME - suffix.chars().count();
                format!("{}{suffix}", cut(stem, room))
            })
            .find(|n| !taken(n))
            .expect("an unused name")
    }

    /// Reads the MIDI file at `path` and adds it as a new take of note take group `group` (Import
    /// File as Take): all its tracks and channels are merged into the one take, which starts
    /// where the group starts and plays over its extent like a new recording.
    pub fn import_midi_take(&mut self, path: &Path, group: u32) {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        if let Err(e) = self.add_midi_take(path, group, &name) {
            self.report(format!("{name}: {e}"));
        }
    }

    fn add_midi_take(&mut self, path: &Path, group: u32, name: &str) -> Result<(), String> {
        let (start, notes) = match self.doc().song.take_group(group) {
            Some((_, _, g)) => (g.range().0, g.takes.iter().all(|c| c.content.is_notes())),
            None => return Err("that take group is gone".into()),
        };
        if !notes {
            return Err("this group holds audio: import an audio file as its take".into());
        }
        let midi = read_midi(path)?;
        let count: usize = midi.tracks.iter().map(|t| t.notes.len()).sum();
        let clip = midi.merged().into_clip(start, &self.doc().song);
        self.apply_command(Command::Song(SongCommand::AddTake { group, clip }))
            .map_err(|e| e.to_string())?;
        self.report(format!("Imported {count} notes from {name} as a take"));
        Ok(())
    }

    /// Whether a MIDI import as a song detects the chords of its notes when the file names none
    /// (off by default).
    pub fn midi_chords_from_notes(&self) -> bool {
        self.midi_chords_from_notes
    }

    /// Turns the chord detection of a MIDI import on or off.
    pub fn set_midi_chords_from_notes(&mut self, on: bool) {
        self.midi_chords_from_notes = on;
    }

    fn import_midi_as(&mut self, path: &Path, mode: ImportMode, place: Place) {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let result = read_midi(path).and_then(|song| self.apply_midi(song, mode, place, &name));
        if let Err(e) = result {
            self.report(format!("{name}: {e}"));
        }
    }

    fn apply_midi(
        &mut self,
        midi: MidiSong,
        mode: ImportMode,
        place: Place,
        name: &str,
    ) -> Result<(), String> {
        let message =
            self.apply_midi_with(IMPORT_INSTRUMENT, Vec::new(), midi, mode, place, name)?;
        self.report(message);
        Ok(())
    }

    /// [`Self::apply_midi`] with the instrument of the new tracks chosen, returning the message
    /// instead of reporting it (the tab import adds its warnings to it).
    pub(super) fn apply_midi_with(
        &mut self,
        instrument: &str,
        sounds: Vec<TrackSound>,
        midi: MidiSong,
        mode: ImportMode,
        place: Place,
        name: &str,
    ) -> Result<String, String> {
        let as_song = mode == ImportMode::Song;
        let playhead = place.tick.unwrap_or_else(|| self.snapped_playhead());
        let mut lane_pick = None;
        let target = if let Some((device, lane)) = place.lane {
            let note_lane = self
                .doc()
                .song
                .track(&device)
                .is_some_and(|t| t.is_note_lane(lane));
            if !note_lane {
                return Err("drop the MIDI file on a note lane of an instrument track".into());
            }
            lane_pick = Some(lane);
            Some(device)
        } else if mode == ImportMode::Auto {
            self.midi_track_source()
        } else {
            None
        };
        let notes: usize = midi.tracks.iter().map(|t| t.notes.len()).sum();
        let left_out = match midi.skipped {
            0 => String::new(),
            n => format!(
                "; {n} channel{} with only program changes left out",
                plural(n)
            ),
        };
        if let Some(device) = target {
            let clip = midi.merged().into_clip(playhead, &self.doc().song);
            // The note lane picked in the arrangement (the first one without a pick).
            let lane = lane_pick.unwrap_or_else(|| self.arrangement.record_lane(&device));
            let add = SongCommand::AddClip { device, lane, clip };
            self.apply_command(Command::Song(add))
                .map_err(|e| e.to_string())?;
            let id = self.document.last_clip_id();
            self.after_view_change();
            self.arrangement
                .set_selected_clips(&id.into_iter().collect::<Vec<_>>());
            return Ok(format!(
                "Imported {notes} notes from {name} as one clip{left_out}"
            ));
        }
        let start = if as_song { 0 } else { playhead };
        // A meter that is going to replace the song's decides the bar a short track rounds to.
        let mut scratch = self.doc().song.as_ref().clone();
        if as_song && let Some(meter) = &midi.meter {
            scratch.meter.clone_from(meter);
        }
        let count = midi.tracks.len();
        let detected = if as_song && midi.chords.is_empty() && self.midi_chords_from_notes {
            crate::midi_file::detect_chords_from_notes(&midi.tracks)
        } else {
            Vec::new()
        };
        let tracks: Vec<ImportedTrack> = midi
            .tracks
            .into_iter()
            .map(|t: MidiTrack| ImportedTrack {
                name: t.name.clone(),
                controllers: t.own_lanes(start),
                clip: t.has_clip().then(|| t.into_clip(start, &scratch)),
            })
            .collect();
        // Chords: the chord symbols the file names, else (when asked) the chords of its notes.
        let chords = if !as_song {
            Vec::new()
        } else if midi.chords.is_empty() && self.midi_chords_from_notes {
            detected
        } else {
            midi.chords
        };
        let import = MidiImport {
            instrument: instrument.to_owned(),
            sounds,
            tracks,
            tempo: midi.tempo.filter(|_| as_song),
            meter: midi.meter.filter(|_| as_song),
            markers: if as_song { midi.markers } else { Vec::new() },
            ranges: if as_song { midi.ranges } else { Vec::new() },
            chords,
            key: midi.key.filter(|_| as_song),
        };
        let song_data = if as_song {
            let tempo = import.tempo.as_ref().map_or(0, Vec::len);
            let markers = import.markers.len();
            let ranges = import.ranges.len();
            let ranges = if ranges > 0 {
                format!(" and {ranges} range{}", plural(ranges))
            } else {
                String::new()
            };
            let chords = import.chords.len();
            let chords = if chords > 0 {
                format!(", {chords} chord{}", plural(chords))
            } else {
                String::new()
            };
            format!(
                " with {tempo} tempo event{} and {markers} marker{}{ranges}{chords}",
                plural(tempo),
                plural(markers)
            )
        } else {
            String::new()
        };
        self.apply_command(Command::Workflow(WorkflowCommand::ImportMidi(import)))
            .map_err(|e| e.to_string())?;
        Ok(format!(
            "Imported {count} track{} ({notes} notes) from {name}{song_data}{left_out}",
            plural(count)
        ))
    }
}

pub(super) fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// Reads and converts the file at `path`.
pub(super) fn read_midi(path: &Path) -> Result<MidiSong, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_MIDI_BYTES {
        return Err(format!(
            "the file is {size} bytes, too large for a MIDI file"
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    midi_file::read_song(&bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "app_core_midi_tests.rs"]
mod tests;
