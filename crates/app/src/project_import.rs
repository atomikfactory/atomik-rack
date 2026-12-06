//! Song files of other DAWs (Reason 12 to 14 for now) as an arrangement import.
//!
//! A worker ([`spawn_project`]) reads the file with [`atomik_interchange`], stores every
//! recording a clip plays in the project's bundle at the session rate, and maps the song onto a
//! [`ProjectImport`]: an instrument track (the closest Atomik instrument) per track with note
//! clips, an audio track per track with audio clips, the tempo and meter maps and the loop. The UI
//! thread then registers the assets and applies the import in one undo step, see
//! `app_core_project.rs`. What could not be brought over (device sounds, mixer settings,
//! automation other than tempo and meter, blocks, plugins) is listed in [`ImportedProject::left_out`].

use crate::audio_import::{DoneGuard, Loaded, Msg, load_asset_for};
use crate::stream_source::StreamRule;
use atomik_audio_file::{AudioData, Bundle};
use atomik_core::{BEAT_UNITS, MAX_BEATS_PER_BAR, MeterEvent};
use atomik_interchange::reason::{self, Limits, ReasonFile, TempoChange};
use atomik_model::song::TempoEvent;
use atomik_model::{
    Clip, ClipContent, ClipId, Note, ProjectAudioClip, ProjectImport, ProjectTrack,
    ProjectTrackContent, TEMPO_MAX, TEMPO_MIN,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

/// File extensions of the song files the import reads.
pub const PROJECT_EXTENSIONS: [&str; 1] = ["reason"];

/// The instrument of a track whose device has no closer Atomik match.
const FALLBACK_INSTRUMENT: &str = "atomik.poly-synth";

/// A song read and mapped, its audio stored, ready for the UI thread.
pub(crate) struct ImportedProject {
    /// The file's name.
    pub name: String,
    /// The stored recordings, ready for the engine and the views.
    pub loaded: Vec<Loaded>,
    /// What to apply.
    pub import: ProjectImport,
    /// One line per instrument track: the source device and the instrument it became.
    pub instruments: Vec<String>,
    /// What was not brought over.
    pub left_out: Vec<String>,
}

/// Starts a worker that reads the song file `path` into `bundle` at `rate` and sends
/// [`Msg::Project`].
pub(crate) fn spawn_project(
    tx: Sender<Msg>,
    generation: u64,
    mut bundle: Bundle,
    rate: u32,
    mut rule: StreamRule,
    path: PathBuf,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-project-import".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let result = read_project(&mut bundle, &path, rate, &mut rule);
            let _ = tx.send(Msg::Project {
                generation,
                path,
                result: Box::new(result),
            });
        })
        .map(|_| ())
}

/// Reads the song at `path`, stores its recordings in `bundle` at `rate` and maps it.
pub(crate) fn read_project(
    bundle: &mut Bundle,
    path: &Path,
    rate: u32,
    rule: &mut StreamRule,
) -> Result<ImportedProject, String> {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let mut file = ReasonFile::open(path, Limits::default()).map_err(|e| e.to_string())?;
    let song = file.song.clone();
    let mut left_out = Vec::new();
    let tempo = song.tempo_map(TEMPO_MIN, TEMPO_MAX);
    let mut meter_notes = Vec::new();
    let meter = meter_map(&song, &mut meter_notes);
    left_out.extend(meter_notes);

    // Each recording a clip plays, stored once: blob index -> (asset, frames, rate).
    let mut stored: BTreeMap<usize, Option<(String, u64)>> = BTreeMap::new();
    let mut loaded: Vec<Loaded> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut tracks = Vec::new();
    let mut instruments = Vec::new();
    let (mut automation, mut blocks, mut skipped_clips) = (0usize, 0usize, 0usize);
    for t in &song.tracks {
        automation += t.automation_clips;
        blocks += t.block_clips;
        let device = song.device(t.device);
        let track_name = device.map_or_else(String::new, |d| {
            if d.name.trim().is_empty() {
                d.display_type().to_owned()
            } else {
                d.name.clone()
            }
        });
        if !t.audio_clips.is_empty() {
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
                            .map_or_else(|| name.clone(), |r| r.name.clone());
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
                    name: track_name,
                    content: ProjectTrackContent::Audio { clips },
                });
            }
        } else if !t.note_clips.is_empty() {
            let instrument = device
                .and_then(reason::closest_instrument)
                .unwrap_or(FALLBACK_INSTRUMENT);
            if let Some(d) = device {
                instruments.push(format!(
                    "{} ({}) as {}",
                    track_name,
                    d.display_type(),
                    instrument.trim_start_matches("atomik.").replace('-', " ")
                ));
            }
            let clips = t.note_clips.iter().map(note_clip).collect();
            tracks.push(ProjectTrack {
                name: track_name,
                content: ProjectTrackContent::Notes {
                    instrument: instrument.to_owned(),
                    clips,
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
    if automation > 0 {
        left_out.push(format!(
            "{automation} automation clip(s) other than tempo and meter"
        ));
    }
    if blocks > 0 {
        left_out.push(format!(
            "{blocks} block clip(s) (blocks are not imported yet)"
        ));
    }
    let plugins: Vec<String> = song
        .devices
        .iter()
        .filter(|d| d.is_plugin())
        .map(|d| d.display_type().to_owned())
        .collect();
    if !plugins.is_empty() {
        left_out.push(format!(
            "{} plugin(s): {}",
            plugins.len(),
            plugins.join(", ")
        ));
    }
    left_out.push(
        "device sounds, mixer settings and effects (the tracks play Atomik instruments)".into(),
    );
    let (l, r) = song.loop_range;
    let import = ProjectImport {
        tracks,
        tempo: Some(
            tempo
                .iter()
                .map(|c| TempoEvent {
                    tick: c.tick,
                    bpm: c.bpm,
                    ramp: c.ramp,
                })
                .collect(),
        ),
        meter: Some(meter),
        loop_range: (l < r).then_some((l, r)),
    };
    Ok(ImportedProject {
        name,
        loaded,
        import,
        instruments,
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
    file: &mut ReasonFile,
    bundle: &mut Bundle,
    blob: usize,
    rate: u32,
    name: &str,
    rule: &mut StreamRule,
) -> Result<(Loaded, u64), String> {
    let source_rate = file.song.blobs[blob].sample_rate;
    let channels = file.read_audio(blob).map_err(|e| e.to_string())?;
    let data = AudioData::new(source_rate, channels).map_err(|e| e.to_string())?;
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
    }
}
