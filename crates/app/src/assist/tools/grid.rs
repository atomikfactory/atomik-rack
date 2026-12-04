//! The note grid of `get_notes`: one line per note, `bar.beat.16th key len16 vel`.
//!
//! Positions are **song** positions: bar and beat count from 1, the sixteenth counts from 1 in
//! its beat (a beat is a quarter note in x/4, an eighth in x/8). A note that is off the sixteenth
//! grid says by how much: `9.1.2+0.33` is a third of a sixteenth late. `len16` is the length in
//! sixteenth notes (`2`, or `1.5`), `vel` is `1..=127`. Keys are names with middle C as `C4`
//! (key 60), sharps as `#`.
//!
//! The ops that write notes (`write_notes`, `add_clip`) take `start` and `len` in **quarter-note
//! beats from the start of the clip**. The tool says so in its header and [`to_beats`] is the
//! one conversion: `start = song position - clip start`, in quarters; `len = len16 / 4`.

use super::super::summary::SIXTEENTH;
use atomik_core::MeterMap;
use atomik_core::PPQ;
use atomik_model::{Clip, ClipContent, ClipId, Note, RackDoc, Track};

const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// The name of a MIDI key: `C4` is 60.
pub fn key_name(key: u8) -> String {
    format!(
        "{}{}",
        NAMES[usize::from(key % 12)],
        i32::from(key / 12) - 1
    )
}

fn trimmed(x: f64) -> String {
    let s = format!("{x:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A song tick as `bar.beat.16th`, with `+fraction` when it is off the sixteenth grid.
pub fn position(map: MeterMap<'_>, tick: i64) -> String {
    let (bar, beat, in_beat) = map.bbt(tick);
    let in_beat = i64::from(in_beat);
    let sixteenth = in_beat / SIXTEENTH + 1;
    let rest = in_beat % SIXTEENTH;
    if rest == 0 {
        format!("{bar}.{beat}.{sixteenth}")
    } else {
        format!(
            "{bar}.{beat}.{sixteenth}+{}",
            trimmed(rest as f64 / SIXTEENTH as f64)
        )
    }
}

/// A length in ticks as sixteenth notes.
pub fn len16(ticks: i64) -> String {
    if ticks % SIXTEENTH == 0 {
        (ticks / SIXTEENTH).to_string()
    } else {
        trimmed(ticks as f64 / SIXTEENTH as f64)
    }
}

/// A velocity (`0..=1`) as `1..=127`.
pub fn velocity(v: f32) -> u8 {
    (v * 127.0).round().clamp(1.0, 127.0) as u8
}

/// The line of a note at song tick `tick`.
pub fn line(map: MeterMap<'_>, tick: i64, note: &Note) -> String {
    let mut s = format!(
        "{} {} {} {}",
        position(map, tick),
        key_name(note.key),
        len16(note.length),
        velocity(note.velocity)
    );
    if note.muted {
        s.push_str(" muted");
    }
    s
}

/// What a grid line says, in the units the ops take: the note's start and length in quarter-note
/// beats from the start of its clip. `clip_start` and `tick` are song ticks.
pub fn to_beats(clip_start: i64, tick: i64, length: i64) -> (f64, f64) {
    (
        (tick - clip_start) as f64 / PPQ as f64,
        length as f64 / PPQ as f64,
    )
}

/// The clip with this id, with its track and its lane index.
pub fn find_clip(rack: &RackDoc, id: ClipId) -> Option<(&Track, usize, &Clip)> {
    for track in &rack.song.tracks {
        for (i, lane) in track.lanes.iter().enumerate() {
            if let Some(c) = lane.clips.iter().find(|c| c.id == id) {
                return Some((track, i, c));
            }
            for group in &lane.take_groups {
                if let Some(c) = group.takes.iter().find(|c| c.id == id) {
                    return Some((track, i, c));
                }
            }
        }
    }
    None
}

/// The notes of a clip that sound inside it, with their song ticks: the stored notes from the
/// clip's offset for its length, moved to where the clip sits.
pub fn clip_notes(clip: &Clip) -> Vec<(i64, &Note)> {
    let ClipContent::Notes(notes) = &clip.content else {
        return Vec::new();
    };
    notes
        .iter()
        .filter(|n| n.tick >= clip.offset && n.tick < clip.offset + clip.length)
        .map(|n| (clip.start + (n.tick - clip.offset), n))
        .collect()
}
