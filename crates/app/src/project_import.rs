//! Song files of other DAWs (Reason 12 to 14, and DAWproject from Bitwig Studio, Studio One and
//! Cubase) as an arrangement import.
//!
//! Two steps, each on a worker. [`spawn_plan`] reads the file with [`atomik_interchange`] into
//! a [`ProjectPlan`]: the tracks that hold clips, each with the closest Atomik instrument for a
//! track that plays notes, and what cannot be brought over. The app shows the plan in the import
//! dialog, where the user leaves tracks out, picks other instruments and decides on the song's
//! tempo, meter and loop. [`spawn_project`] then stores every recording the chosen audio clips
//! play in the project's bundle at the session rate and maps the choices onto a
//! [`ProjectImport`]; the UI thread registers the assets and applies it in one undo step, see
//! `app_core_project.rs`.

use crate::audio_import::{DoneGuard, Loaded, Msg, load_asset_for};
use crate::stream_source::StreamRule;
use atomik_audio_file::{AudioData, Bundle, DEFAULT_MAX_SAMPLES};
use atomik_core::{BEAT_UNITS, MAX_BEATS_PER_BAR, MeterEvent};
use atomik_device_sdk::{PluginLayout, PluginRef, PluginStateBlob};
use atomik_interchange::dawproject::{self, AudioSource, DawProjectFile};
use atomik_interchange::reason::{self, Limits, ReasonFile, TempoChange};
use atomik_model::song::TempoEvent;
use atomik_model::{
    Clip, ClipContent, ClipId, CreateSource, Note, ProjectAudioClip, ProjectImport, ProjectTrack,
    ProjectTrackContent, TEMPO_MAX, TEMPO_MIN,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

/// File extensions of the song files the import reads.
pub const PROJECT_EXTENSIONS: [&str; 2] = ["reason", "dawproject"];

/// The instrument of a track whose device has no closer Atomik match.
const FALLBACK_INSTRUMENT: &str = "atomik.poly-synth";

/// The instruments the import dialog offers for a track that plays notes, in the order its
/// arrows step through them (those the registry does not hold are skipped).
pub const INSTRUMENT_CHOICES: [&str; 13] = [
    "atomik.poly-synth",
    "atomik.wavetable-synth",
    "atomik.fm-synth",
    "atomik.fm6-synth",
    "atomik.semi-modular",
    "atomik.mono-bass",
    "atomik.organ",
    "atomik.plucked",
    "atomik.physical",
    "atomik.graintable",
    "atomik.granular",
    "atomik.sampler",
    "atomik.drum-machine",
];

/// An installed plugin that matches the one a track of the song plays.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanPlugin {
    /// The plugin.
    pub plugin: PluginRef,
    /// Its name.
    pub name: String,
    /// Its scanned layout.
    pub layout: PluginLayout,
    /// Where it was found.
    pub path_hint: Option<String>,
    /// The state the song saved for it (only for the same VST3 plugin).
    pub state: Option<PluginStateBlob>,
}

impl PlanPlugin {
    /// The registry type id the plan's instrument names it by.
    pub fn type_id(&self) -> String {
        self.plugin.type_id()
    }
}

/// One track of the song, as the import dialog offers it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanTrack {
    /// Index into the song's tracks.
    pub index: usize,
    /// The track's name.
    pub name: String,
    /// What it plays in the song (its device's type, readable).
    pub source: String,
    /// It holds audio clips (an audio track); otherwise note clips.
    pub audio: bool,
    /// Its clips.
    pub clips: usize,
    /// It is brought in.
    pub include: bool,
    /// The Atomik instrument it gets: a built-in type id, or the type id of [`Self::plugin`]
    /// (empty for an audio track).
    pub instrument: String,
    /// The installed plugin that matches the song's, when there is one.
    pub plugin: Option<PlanPlugin>,
}

/// A song read, before anything is stored: what the import dialog shows.
#[derive(Debug, Clone)]
pub struct ProjectPlan {
    /// The file.
    pub path: PathBuf,
    /// The file's name.
    pub name: String,
    /// The song as read.
    pub song: reason::Song,
    /// The tracks that hold clips, top to bottom.
    pub tracks: Vec<PlanTrack>,
    /// Take the song's tempo, meter and loop.
    pub song_settings: bool,
    /// What cannot be brought over, whatever is chosen.
    pub left_out: Vec<String>,
}

/// A song read and mapped, its audio stored, ready for the UI thread.
pub(crate) struct ImportedProject {
    /// The file's name.
    pub name: String,
    /// The stored recordings, ready for the engine and the views.
    pub loaded: Vec<Loaded>,
    /// What to apply.
    pub import: ProjectImport,
    /// What was not brought over.
    pub left_out: Vec<String>,
}

/// Starts a worker that reads the song file `path` and sends [`Msg::ProjectPlanned`].
pub(crate) fn spawn_plan(tx: Sender<Msg>, generation: u64, path: PathBuf) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-project-read".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let result = read_plan(&path);
            let _ = tx.send(Msg::ProjectPlanned {
                generation,
                path,
                result: Box::new(result),
            });
        })
        .map(|_| ())
}

/// Starts a worker that stores the recordings `plan` needs in `bundle` at `rate`, maps it and
/// sends [`Msg::Project`].
pub(crate) fn spawn_project(
    tx: Sender<Msg>,
    generation: u64,
    mut bundle: Bundle,
    rate: u32,
    mut rule: StreamRule,
    plan: ProjectPlan,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-project-import".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let path = plan.path.clone();
            let result = read_project(&mut bundle, &plan, rate, &mut rule);
            let _ = tx.send(Msg::Project {
                generation,
                path,
                result: Box::new(result),
            });
        })
        .map(|_| ())
}

/// An open song file of either kind: what [`read_plan`] and [`read_project`] read from. Both
/// readers return the same [`reason::Song`]; they differ in where a recording's audio is.
enum SongFile {
    Reason(Box<ReasonFile>),
    DawProject(Box<DawProjectFile>),
}

impl SongFile {
    /// Opens `path`: a zip (by its first bytes, or the `.dawproject` extension) is a DAWproject,
    /// anything else a Reason song.
    fn open(path: &Path) -> Result<Self, String> {
        let zip_magic = std::fs::File::open(path)
            .and_then(|mut f| {
                use std::io::Read;
                let mut head = [0u8; 4];
                f.read_exact(&mut head).map(|()| head == *b"PK\x03\x04")
            })
            .unwrap_or(false);
        let by_name = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dawproject"));
        if zip_magic || by_name {
            DawProjectFile::open(path, dawproject::Limits::default())
                .map(|f| Self::DawProject(Box::new(f)))
                .map_err(|e| e.to_string())
        } else {
            ReasonFile::open(path, Limits::default())
                .map(|f| Self::Reason(Box::new(f)))
                .map_err(|e| e.to_string())
        }
    }

    fn song(&self) -> &reason::Song {
        match self {
            Self::Reason(f) => &f.song,
            Self::DawProject(f) => &f.song,
        }
    }

    /// The audio of recording `blob` of the song.
    fn read_audio(&mut self, blob: usize) -> Result<AudioData, String> {
        match self {
            Self::Reason(f) => {
                let rate = f.song.blobs[blob].sample_rate;
                let channels = f.read_audio(blob).map_err(|e| e.to_string())?;
                AudioData::new(rate, channels).map_err(|e| e.to_string())
            }
            Self::DawProject(f) => {
                let decoded = match f.audio(blob).map_err(|e| e.to_string())? {
                    AudioSource::Bytes { bytes, ext } => {
                        atomik_audio_file::decode_vec_with(bytes, Some(&ext), DEFAULT_MAX_SAMPLES)
                    }
                    AudioSource::File(path) => {
                        atomik_audio_file::decode_file_with(&path, DEFAULT_MAX_SAMPLES)
                    }
                };
                decoded.map(|d| d.audio).map_err(|e| e.to_string())
            }
        }
    }

    /// What the reader noted that the song held and cannot be brought over.
    fn static_left_out(&self) -> Vec<String> {
        match self {
            Self::Reason(_) => vec!["device sounds, mixer settings and effects".into()],
            Self::DawProject(f) => f.song.warnings.clone(),
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Reads the song at `path` into a plan: nothing is stored.
pub(crate) fn read_plan(path: &Path) -> Result<ProjectPlan, String> {
    let file = SongFile::open(path)?;
    let left_over = file.static_left_out();
    let song = match file {
        SongFile::Reason(f) => f.song,
        SongFile::DawProject(f) => f.song,
    };
    let mut tracks = Vec::new();
    let (mut automation, mut blocks) = (0usize, 0usize);
    for (index, t) in song.tracks.iter().enumerate() {
        automation += t.automation_clips;
        blocks += t.block_clips;
        let device = song.device(t.device);
        let name = device.map_or_else(String::new, |d| {
            if d.name.trim().is_empty() {
                d.display_type().to_owned()
            } else {
                d.name.clone()
            }
        });
        let source = device.map_or_else(String::new, |d| d.display_type().to_owned());
        if !t.audio_clips.is_empty() {
            tracks.push(PlanTrack {
                index,
                name,
                source,
                audio: true,
                clips: t.audio_clips.len(),
                include: true,
                instrument: String::new(),
                plugin: None,
            });
        } else if !t.note_clips.is_empty() {
            let instrument = device
                .and_then(reason::closest_instrument)
                .unwrap_or(FALLBACK_INSTRUMENT);
            tracks.push(PlanTrack {
                index,
                name,
                source,
                audio: false,
                clips: t.note_clips.len(),
                include: true,
                instrument: instrument.to_owned(),
                plugin: None,
            });
        }
    }
    let mut left_out = Vec::new();
    if automation > 0 {
        left_out.push(format!(
            "{automation} automation clip(s) other than tempo and meter"
        ));
    }
    if blocks > 0 {
        left_out.push(format!("{blocks} block clip(s)"));
    }
    left_out.extend(left_over);
    Ok(ProjectPlan {
        path: path.to_path_buf(),
        name: file_name(path),
        song,
        tracks,
        song_settings: true,
        left_out,
    })
}

/// Stores the recordings the chosen tracks of `plan` play in `bundle` at `rate` and maps the
/// choices.
pub(crate) fn read_project(
    bundle: &mut Bundle,
    plan: &ProjectPlan,
    rate: u32,
    rule: &mut StreamRule,
) -> Result<ImportedProject, String> {
    let mut file = SongFile::open(&plan.path)?;
    let song = file.song().clone();
    let mut left_out = plan.left_out.clone();
    // Clip offsets are times in the song's tempo, whether or not its tempo map comes along.
    let tempo = song.tempo_map(TEMPO_MIN, TEMPO_MAX);
    let meter = if plan.song_settings {
        let mut notes = Vec::new();
        let m = meter_map(&song, &mut notes);
        left_out.extend(notes);
        Some(m)
    } else {
        None
    };
    // Each recording a clip plays, stored once: blob index -> (asset, frames).
    let mut stored: BTreeMap<usize, Option<(String, u64)>> = BTreeMap::new();
    let mut loaded: Vec<Loaded> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut tracks = Vec::new();
    let mut skipped_clips = 0usize;
    for pt in plan.tracks.iter().filter(|p| p.include) {
        let Some(t) = song.tracks.get(pt.index) else {
            continue;
        };
        if pt.audio {
            let mut clips = Vec::new();
            for c in &t.audio_clips {
                let blob = c
                    .recording
                    .and_then(|r| t.recordings.get(r))
                    .and_then(|r| r.blob);
                let Some(blob) = blob else {
                    skipped_clips += 1;
                    continue;
                };
                let asset = match stored.get(&blob) {
                    Some(a) => a.clone(),
                    None => {
                        let rec_name = t
                            .recordings
                            .iter()
                            .find(|r| r.blob == Some(blob))
                            .map_or_else(|| plan.name.clone(), |r| r.name.clone());
                        let a = match store_blob(&mut file, bundle, blob, rate, &rec_name, rule) {
                            Ok((one, frames)) => {
                                let hash = one.hash.clone();
                                if !loaded.iter().any(|l| l.hash == hash) {
                                    loaded.push(one);
                                }
                                Some((hash, frames))
                            }
                            Err(e) => {
                                failed.push(format!("{rec_name}: {e}"));
                                None
                            }
                        };
                        stored.insert(blob, a.clone());
                        a
                    }
                };
                let Some((hash, frames)) = asset else {
                    skipped_clips += 1;
                    continue;
                };
                match audio_clip(&tempo, c, &hash, frames, rate) {
                    Some(clip) => clips.push(clip),
                    None => skipped_clips += 1,
                }
            }
            if !clips.is_empty() {
                tracks.push(ProjectTrack {
                    name: pt.name.clone(),
                    content: ProjectTrackContent::Audio { clips },
                });
            }
        } else {
            let plugin = pt.plugin.as_ref().filter(|p| p.type_id() == pt.instrument);
            let (source, state) = match plugin {
                Some(p) => (
                    CreateSource::Plugin {
                        plugin: p.plugin.clone(),
                        layout: p.layout.clone(),
                        path_hint: p.path_hint.clone(),
                    },
                    p.state.clone(),
                ),
                None => (CreateSource::Type(pt.instrument.clone()), None),
            };
            tracks.push(ProjectTrack {
                name: pt.name.clone(),
                content: ProjectTrackContent::Notes {
                    source,
                    state,
                    clips: t.note_clips.iter().map(note_clip).collect(),
                },
            });
        }
    }
    if !failed.is_empty() {
        left_out.push(format!(
            "{} recording(s) could not be read: {}",
            failed.len(),
            failed.join("; ")
        ));
    }
    if skipped_clips > 0 {
        left_out.push(format!(
            "{skipped_clips} audio clip(s) whose audio is not in the song"
        ));
    }
    let (l, r) = song.loop_range;
    let import = ProjectImport {
        tracks,
        tempo: plan.song_settings.then(|| {
            tempo
                .iter()
                .map(|c| TempoEvent {
                    tick: c.tick,
                    bpm: c.bpm,
                    ramp: c.ramp,
                })
                .collect()
        }),
        meter,
        loop_range: (plan.song_settings && l < r).then_some((l, r)),
    };
    Ok(ImportedProject {
        name: plan.name.clone(),
        loaded,
        import,
        left_out,
    })
}

/// The meter map in the model's terms: signatures the model cannot hold are left out.
fn meter_map(song: &reason::Song, notes: &mut Vec<String>) -> Vec<MeterEvent> {
    let mut out: Vec<MeterEvent> = Vec::new();
    for m in song.meter_map(notes) {
        if m.num == 0 || m.num > MAX_BEATS_PER_BAR || !BEAT_UNITS.contains(&m.den) {
            notes.push(format!(
                "the time signature {}/{} at bar {}",
                m.num, m.den, m.bar
            ));
            continue;
        }
        out.push(MeterEvent::new(m.bar, m.num, m.den));
    }
    if out.first().is_none_or(|m| m.bar != 1) {
        out.insert(0, MeterEvent::new(1, 4, 4));
    }
    out
}

/// Stores blob `blob` of `file` in `bundle` at `rate`; the asset and its stored frames.
fn store_blob(
    file: &mut SongFile,
    bundle: &mut Bundle,
    blob: usize,
    rate: u32,
    name: &str,
    rule: &mut StreamRule,
) -> Result<(Loaded, u64), String> {
    let data = file.read_audio(blob)?;
    let (info, _) = bundle
        .add_sample(data, rate, name)
        .map_err(|e| e.to_string())?;
    let frames = info.frames;
    let mut one = load_asset_for(bundle, &info.hash, rule, true)?;
    one.info = Some(info);
    Ok((one, frames))
}

/// An audio clip of the song: where the recording starts relative to the clip is a time in
/// ticks, which becomes frames through the tempo map. A recording that starts after the clip
/// start moves the clip start to it. `None` when nothing of the recording is left to play.
fn audio_clip(
    tempo: &[TempoChange],
    c: &reason::AudioClip,
    asset: &str,
    frames: u64,
    rate: u32,
) -> Option<ProjectAudioClip> {
    let (mut start, mut length) = (c.start.max(0), c.length.max(1));
    if let Some(micros) = c.offset_micros {
        // The song says where in the recording the clip starts as a time: no tempo involved.
        let source_offset = (micros.max(0) as f64 * f64::from(rate) / 1e6).round() as u64;
        if source_offset >= frames {
            return None;
        }
        return Some(ProjectAudioClip {
            start,
            length,
            asset: asset.to_owned(),
            source_offset,
            gain_db: 0.0,
        });
    }
    let mut offset = c.offset;
    if offset < 0 {
        // The recording starts `-offset` ticks after the clip start.
        start += -offset;
        length -= -offset;
        offset = 0;
    }
    if length <= 0 {
        return None;
    }
    let from = start - offset;
    let seconds = if from >= 0 {
        reason::seconds_at(tempo, start) - reason::seconds_at(tempo, from)
    } else {
        let bpm = tempo.first().map_or(120.0, |c| c.bpm);
        reason::seconds_at(tempo, start)
            + (-from) as f64 / atomik_interchange::PPQ as f64 * 60.0 / bpm
    };
    let source_offset = (seconds * f64::from(rate)).round().max(0.0) as u64;
    if source_offset >= frames {
        return None;
    }
    Some(ProjectAudioClip {
        start,
        length,
        asset: asset.to_owned(),
        source_offset,
        gain_db: 0.0,
    })
}

/// A note clip of the song in the model's terms.
fn note_clip(c: &reason::NoteClip) -> Clip {
    let mut notes: Vec<Note> = c
        .notes
        .iter()
        .map(|n| {
            Note::new(
                n.tick,
                n.length.max(1),
                n.key.min(127),
                f32::from(n.velocity.clamp(1, 127)) / 127.0,
            )
        })
        .collect();
    notes.sort_by_key(|n| (n.tick, n.key));
    // Two notes of one key on one tick (the song can hold them) become one: the longer, the
    // louder.
    notes.dedup_by(|later, kept| {
        if later.tick == kept.tick && later.key == kept.key {
            kept.length = kept.length.max(later.length);
            kept.velocity = kept.velocity.max(later.velocity);
            true
        } else {
            false
        }
    });
    Clip {
        id: ClipId(0),
        start: c.start.max(0),
        length: c.length.max(1),
        offset: 0,
        loop_length: None,
        muted: false,
        name: None,
        color: None,
        grid: None,
        scale: None,
        param_lanes: Vec::new(),
        controllers: Vec::new(),
        midi: Default::default(),
        groove: None,
        follow_song_key: true,
        pattern_offset: 0,
        content: ClipContent::Notes(notes.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: i64 = 4 * atomik_interchange::PPQ;

    fn clip(start: i64, length: i64, offset: i64) -> reason::AudioClip {
        reason::AudioClip {
            start,
            length,
            offset,
            offset_micros: None,
            recording: Some(0),
            recording_name: String::new(),
        }
    }

    #[test]
    fn a_clip_offset_becomes_frames_through_the_tempo() {
        let tempo = [TempoChange {
            tick: 0,
            bpm: 120.0,
            ramp: false,
        }];
        // Four bars into the recording at 120 BPM: 8 seconds.
        let c = audio_clip(
            &tempo,
            &clip(8 * BAR, BAR, 4 * BAR),
            "a",
            48_000 * 20,
            48_000,
        )
        .unwrap();
        assert_eq!(
            (c.start, c.length, c.source_offset),
            (8 * BAR, BAR, 8 * 48_000)
        );
        // A recording that starts one bar after the clip start moves the clip start.
        let c = audio_clip(&tempo, &clip(0, 2 * BAR, -BAR), "a", 48_000 * 20, 48_000).unwrap();
        assert_eq!((c.start, c.length, c.source_offset), (BAR, BAR, 0));
        // Past the end of the recording: nothing to play.
        assert!(audio_clip(&tempo, &clip(8 * BAR, BAR, 4 * BAR), "a", 1000, 48_000).is_none());
    }

    #[test]
    fn a_clip_offset_in_seconds_needs_no_tempo() {
        let mut c = clip(BAR, BAR, 0);
        c.offset_micros = Some(250_000);
        // A quarter second into the recording, whatever the tempo map says.
        let at = audio_clip(&[], &c, "a", 48_000 * 20, 48_000).unwrap();
        assert_eq!((at.start, at.length, at.source_offset), (BAR, BAR, 12_000));
        // Past the end of the recording: nothing to play.
        assert!(audio_clip(&[], &c, "a", 12_000, 48_000).is_none());
    }

    #[test]
    fn notes_become_a_sorted_note_clip() {
        let c = reason::NoteClip {
            start: BAR,
            length: BAR,
            notes: vec![
                reason::Note {
                    tick: 10,
                    length: 0,
                    key: 64,
                    velocity: 127,
                },
                reason::Note {
                    tick: 10,
                    length: 5,
                    key: 60,
                    velocity: 1,
                },
            ],
        };
        let clip = note_clip(&c);
        let ClipContent::Notes(n) = &clip.content else {
            panic!("notes")
        };
        let v: Vec<(i64, u8, i64)> = n.iter().map(|n| (n.tick, n.key, n.length)).collect();
        assert_eq!(v, [(10, 60, 5), (10, 64, 1)]);
        // A note twice on one tick (the song can hold it) becomes one, the longer and louder.
        let twice = reason::NoteClip {
            start: 0,
            length: BAR,
            notes: vec![
                reason::Note {
                    tick: 0,
                    length: 10,
                    key: 60,
                    velocity: 20,
                },
                reason::Note {
                    tick: 0,
                    length: 30,
                    key: 60,
                    velocity: 100,
                },
            ],
        };
        let ClipContent::Notes(n) = &note_clip(&twice).content else {
            panic!("notes")
        };
        let v: Vec<(i64, i64, u8)> = n
            .iter()
            .map(|n| (n.tick, n.length, (n.velocity * 127.0).round() as u8))
            .collect();
        assert_eq!(v, [(0, 30, 100)]);
    }
}
