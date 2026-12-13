//! The line generators: `gen_bassline` and `gen_melody`.
//!
//! Both are pure seeded code in `atomik_core::linegen`; these handlers only turn the song into
//! its input (the chord timeline, the key, the kick of a drum clip, the bars) and the result
//! into a **draft**: the notes wait in the proposal store (`draft:g3`) until a `propose` places
//! them with an op (`add_clip` with `"notes": "draft:g3"`). Nothing here changes the song, and the
//! same arguments (the seed included) always give the same notes.

use super::grid::{clip_notes, find_clip, key_name};
use super::{AssistHost, Call, Tool, ToolKind};
use crate::assist::MAX_NOTES;
use crate::midi_file::{MidiTrack, detect_chords_from_notes};
use atomik_core::linegen::{
    BassOptions, BassPattern, ChordSpan, Contour, Feel, LineNote, MAX_STEPS, MelodyOptions,
    STEPS_PER_BEAT, bassline, melody,
};
use atomik_core::progression::Chord;
use atomik_core::theory::{Scale, ScaleKind};
use atomik_core::{MeterMap, PPQ};
use atomik_model::assist_ops::{ChordSpec, KeySpec, NoteSpec};
use atomik_model::{ClipContent, MidiData, Note, parse_chord};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// The most bars one call writes.
const MAX_BARS: u32 = 128;
/// Ticks in a sixteenth note, the generators' step.
const STEP: i64 = PPQ / STEPS_PER_BEAT as i64;
/// The bass range when none is given: E1 to E3.
const BASS_RANGE: (u8, u8) = (28, 52);
/// The melody range when none is given: C4 to C6.
const MELODY_RANGE: (u8, u8) = (60, 84);
/// The notes of a result that are listed.
const LISTED: usize = 24;

/// The name of the bassline tool.
pub const GEN_BASSLINE: &str = "gen_bassline";
/// The name of the melody tool.
pub const GEN_MELODY: &str = "gen_melody";

fn parse<T: for<'de> Deserialize<'de>>(args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|e| format!("invalid arguments: {e}"))
}

fn key_schema(what: &str) -> Value {
    json!({
        "type": ["integer", "string"],
        "description": format!("{what}: a MIDI key number or a note name with middle C = C4 (key 60), for example 36 or \"C2\"")
    })
}

fn range_schema(what: &str, default: (u8, u8)) -> Value {
    json!({
        "type": "object",
        "description": format!(
            "the lowest and highest key of {what} (default {} to {}); at least 12 semitones apart",
            key_name(default.0),
            key_name(default.1)
        ),
        "properties": {
            "low": key_schema("the lowest key"),
            "high": key_schema("the highest key")
        },
        "required": ["low", "high"],
        "additionalProperties": false
    })
}

fn chords_schema() -> Value {
    json!({
        "type": "array",
        "minItems": 1,
        "maxItems": 256,
        "description": "chords written out instead of read from the song: bar from 1, beat from 1 (default 1), beats long (default: until the next chord, or the end of the bar), symbol like Am7, F#m7b5, C/G",
        "items": {
            "type": "object",
            "properties": {
                "bar": {"type": "integer", "minimum": 1},
                "beat": {"type": "integer", "minimum": 1},
                "beats": {"type": "number", "minimum": 0},
                "symbol": {"type": "string", "minLength": 1, "maxLength": 24}
            },
            "required": ["bar", "symbol"],
            "additionalProperties": false
        }
    })
}

/// The line generators.
pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            GEN_BASSLINE,
            "Generate a bassline under a chord timeline and keep it as a draft (nothing changes in the song). The result names the draft (draft:g1); place it with `propose`: add_clip{lane, start_bar: from_bar, bars, notes: \"draft:g1\", name: \"AI: Bass\"} on a new note lane. The same seed gives the same notes; change the seed for another take. Roots fall on chord changes, no note crosses a chord change and every note is inside the range. Following the chord lane, it uses the chords a proposal of this request writes with write_chords and has not had accepted yet (the result says \"the chords drafted in p1\"), else the song's chord lane; `chords` you give always win.",
            "Generated a bassline",
            ToolKind::Read,
            json!({
                "type": "object",
                "properties": {
                    "follow": {
                        "type": "string",
                        "description": "which chords to follow: \"chords\" (the song's chord lane, the default) or a clip alias (c41) whose notes are read as chords"
                    },
                    "chords": chords_schema(),
                    "from_bar": {"type": "integer", "minimum": 1, "description": "first bar, 1-based (default: where the chords begin)"},
                    "to_bar": {"type": "integer", "minimum": 1, "description": "last bar, included (default: where the chords end); at most 128 bars"},
                    "pattern": {
                        "type": "string",
                        "enum": ["root", "root-fifth", "octave", "walking", "syncopated", "follow-kick"],
                        "description": "root: the root, as often as the density says; root-fifth: root with the fifth on beats 2 and 4; octave: root, jumping an octave on offbeat eighths; walking: chord tones by step on the beats, passing notes at high densities, a semitone approach into the next chord; syncopated: offbeats, and a note just before a change that already plays the next root; follow-kick: plays where the kick plays (needs `kick`), always on chord changes. Default root."
                    },
                    "range": range_schema("the bass", BASS_RANGE),
                    "density": {"type": "number", "minimum": 0, "maximum": 1, "description": "0 is a note per chord, 1 is the busiest the pattern gets; more density only adds notes (default 0.5)"},
                    "seed": {"type": "integer", "minimum": 0, "description": "the random seed (default 1)"},
                    "kick": {"type": "string", "description": "for follow-kick: the alias (c12) of a drum clip; its kick notes (key 35 or 36, else its lowest key) set where the bass plays"}
                },
                "additionalProperties": false
            }),
            gen_bassline,
        ),
        Tool::new(
            GEN_MELODY,
            "Generate a melody in a scale and keep it as a draft (nothing changes in the song). The result names the draft (draft:g1); place it with `propose`: add_clip{lane, start_bar: from_bar, bars, notes: \"draft:g1\", name: \"AI: Melody\"} on a new note lane. The same seed gives the same notes; change the seed for another take. Every note is in the scale and the range, steps are preferred to leaps, a leap is followed by a step back, a motif repeats with variation, and phrases (four bars) end on the tonic, the third or the fifth of the scale (the last one on the tonic). Following the chords, it uses the chords a proposal of this request writes with write_chords and has not had accepted yet (the result says \"the chords drafted in p1\"), else the song's chord lane; `chords` you give always win. A key set by that proposal is the default scale.",
            "Generated a melody",
            ToolKind::Read,
            json!({
                "type": "object",
                "properties": {
                    "scale": {
                        "type": "object",
                        "description": "the key of the melody (default: the song's key)",
                        "properties": {
                            "root": {"type": "string", "description": "the root note: A, F#, Bb"},
                            "type": {
                                "type": "string",
                                "enum": ScaleKind::ALL.iter().filter(|k| **k != ScaleKind::Chromatic).map(|k| k.id()).collect::<Vec<_>>(),
                                "description": "the scale id (major, natural_minor, dorian, ...)"
                            }
                        },
                        "required": ["root", "type"],
                        "additionalProperties": false
                    },
                    "follow": {
                        "type": "string",
                        "description": "chords the strong beats favour: \"chords\" (the song's chord lane), a clip alias (c41) whose notes are read as chords, or \"none\". Default: the chord lane when it has chords in the bars, else none"
                    },
                    "chords": chords_schema(),
                    "from_bar": {"type": "integer", "minimum": 1, "description": "first bar, 1-based (default: where the chords begin)"},
                    "to_bar": {"type": "integer", "minimum": 1, "description": "last bar, included (default: where the chords end); at most 128 bars"},
                    "range": range_schema("the melody", MELODY_RANGE),
                    "contour": {
                        "type": "string",
                        "enum": ["rising", "falling", "arch", "wave", "static"],
                        "description": "rising: from low to high over the melody; falling: from high to low; arch: up to the middle and back down; wave: up and down twice in every phrase; static: around the middle of the range. Default arch."
                    },
                    "density": {"type": "number", "minimum": 0, "maximum": 1, "description": "0 is about one note a bar, 1 is mostly eighths; more density only adds notes (default 0.5)"},
                    "motif_bars": {"type": "integer", "minimum": 0, "maximum": 4, "description": "bars of the motif that repeats with variation through the phrases; 0 writes every bar fresh (default 2)"},
                    "chord_tone_weight": {"type": "number", "minimum": 0, "maximum": 1, "description": "how strongly strong beats go to chord tones; 1 puts every bar's first note on one (default 0.7)"},
                    "rhythm": {
                        "type": "string",
                        "enum": ["straight", "syncopated"],
                        "description": "straight: on the beats and eighths between; syncopated: mostly off the beat. Default straight."
                    },
                    "seed": {"type": "integer", "minimum": 0, "description": "the random seed (default 1)"}
                },
                "additionalProperties": false
            }),
            gen_melody,
        ),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RangeArg {
    low: KeySpec,
    high: KeySpec,
}

impl RangeArg {
    fn keys(&self) -> Result<(u8, u8), String> {
        let low = self.low.key().map_err(|e| format!("range.low: {e}"))?;
        let high = self.high.key().map_err(|e| format!("range.high: {e}"))?;
        if low > high {
            return Err(format!(
                "range.low ({}) is above range.high ({})",
                key_name(low),
                key_name(high)
            ));
        }
        if high - low < 12 {
            return Err(format!(
                "the range {} to {} is under an octave: give at least 12 semitones",
                key_name(low),
                key_name(high)
            ));
        }
        Ok((low, high))
    }
}

fn range_or(arg: Option<&RangeArg>, default: (u8, u8)) -> Result<(u8, u8), String> {
    arg.map_or(Ok(default), RangeArg::keys)
}

fn fraction(name: &str, x: Option<f64>, default: f64) -> Result<f32, String> {
    let v = x.unwrap_or(default);
    if !v.is_finite() || !(0.0..=1.0).contains(&v) {
        return Err(format!("{name} must be a number from 0 to 1"));
    }
    Ok(v as f32)
}

/// A chord with its place: start tick, length in ticks.
type Placed = (i64, i64, Chord);

/// What the generators work on: the bars and the grid of sixteenths.
struct Frame {
    from_bar: u32,
    to_bar: u32,
    base: i64,
    end: i64,
    total: u32,
    steps_per_bar: u32,
}

impl Frame {
    fn new(map: MeterMap<'_>, from_bar: u32, to_bar: u32) -> Result<Self, String> {
        if to_bar < from_bar {
            return Err(format!("to_bar {to_bar} is before from_bar {from_bar}"));
        }
        let bars = to_bar - from_bar + 1;
        if bars > MAX_BARS {
            return Err(format!(
                "{bars} bars is more than one call writes ({MAX_BARS}): make it in parts"
            ));
        }
        let base = map.bar_start(from_bar);
        let end = map.bar_start(to_bar.saturating_add(1));
        let total = u32::try_from((end - base) / STEP).unwrap_or(u32::MAX);
        if total == 0 || total > MAX_STEPS {
            return Err(format!(
                "bars {from_bar}-{to_bar} are too long for one call"
            ));
        }
        let steps_per_bar = u32::try_from(map.bar_ticks_at(base) / STEP)
            .unwrap_or(16)
            .max(4);
        Ok(Self {
            from_bar,
            to_bar,
            base,
            end,
            total,
            steps_per_bar,
        })
    }

    fn bars(&self) -> u32 {
        self.to_bar - self.from_bar + 1
    }

    fn step(&self, tick: i64) -> u32 {
        let s = (tick - self.base + STEP / 2).div_euclid(STEP);
        u32::try_from(s.max(0)).unwrap_or(u32::MAX).min(self.total)
    }

    /// The chords that sound inside the bars, in steps.
    fn spans(&self, chords: &[Placed]) -> Vec<ChordSpan> {
        chords
            .iter()
            .filter_map(|(tick, len, chord)| {
                let a = (*tick).max(self.base);
                let b = tick.saturating_add(*len).min(self.end);
                let (s, e) = (self.step(a), self.step(b));
                (e > s).then_some(ChordSpan {
                    start: s,
                    len: e - s,
                    chord: *chord,
                })
            })
            .collect()
    }
}

/// The chords written in the arguments, as the song's chord lane would hold them.
fn written_chords(map: MeterMap<'_>, specs: &[ChordSpec]) -> Result<Vec<Placed>, String> {
    let mut starts: Vec<(i64, usize)> = Vec::with_capacity(specs.len());
    for (i, c) in specs.iter().enumerate() {
        let at = |m: String| format!("chords[{i}]: {m}");
        if c.bar == 0 || c.bar > 9_999 {
            return Err(at(format!("bar {} is outside 1..=9999", c.bar)));
        }
        let (num, _) = map.meter_at(map.bar_start(c.bar));
        if c.beat == 0 || c.beat > u32::from(num) {
            return Err(at(format!(
                "beat {} is outside 1..={num} (bar {} has {num} beats)",
                c.beat, c.bar
            )));
        }
        starts.push((map.from_bbt((c.bar, c.beat, 0)), i));
    }
    starts.sort_unstable();
    let mut out = Vec::with_capacity(specs.len());
    for (n, &(tick, i)) in starts.iter().enumerate() {
        let c = &specs[i];
        let sym =
            parse_chord(&c.symbol).map_err(|e| format!("chords[{i}]: `{}`: {e}", c.symbol))?;
        let len = match c.beats {
            Some(b) if b.is_finite() && b > 0.0 => {
                (b * map.beat_ticks_at(tick) as f64).round() as i64
            }
            Some(_) => return Err(format!("chords[{i}]: beats must be above 0")),
            None => {
                starts
                    .get(n + 1)
                    .map_or_else(|| map.next_bar_line(tick), |s| s.0)
                    - tick
            }
        };
        if len <= 0 {
            return Err(format!("chords[{i}]: two chords start at the same place"));
        }
        out.push((
            tick,
            len,
            Chord::new(sym.root, sym.quality).over(sym.bass.unwrap_or(sym.root)),
        ));
    }
    Ok(out)
}

/// The chords of the song's chord lane.
fn lane_chords(harmony: &atomik_model::Harmony) -> Vec<Placed> {
    harmony
        .chords
        .iter()
        .map(|c| {
            (
                c.tick,
                c.length,
                Chord::new(c.root, c.quality).over(c.bass.unwrap_or(c.root)),
            )
        })
        .collect()
}

/// The chords the notes of a clip play (the same reading the MIDI import's "detect chords" uses),
/// at song ticks.
fn clip_chords(host: &dyn AssistHost, alias: &str) -> Result<Vec<Placed>, String> {
    let id = host.aliases().clip(alias).map_err(|e| e.to_string())?;
    let (rack, _) = host.base();
    let (_, _, clip) =
        find_clip(&rack, id).ok_or_else(|| format!("`{alias}` is no longer in the song"))?;
    if !matches!(clip.content, ClipContent::Notes(_)) {
        return Err(format!(
            "`{alias}` is not a note clip: it has no chords to read"
        ));
    }
    let notes: Vec<Note> = clip_notes(clip)
        .into_iter()
        .filter(|(_, n)| !n.muted)
        .map(|(tick, n)| Note::new(tick, n.length, n.key, n.velocity))
        .collect();
    if notes.is_empty() {
        return Err(format!("`{alias}` has no notes to read chords from"));
    }
    let track = MidiTrack {
        name: String::new(),
        notes,
        controllers: Vec::new(),
        midi: MidiData::default(),
        track_controllers: Vec::new(),
        end: 0,
    };
    let found: Vec<Placed> = detect_chords_from_notes(&[track])
        .into_iter()
        .map(|c| {
            (
                c.tick,
                c.length,
                Chord::new(c.root, c.quality).over(c.bass.unwrap_or(c.root)),
            )
        })
        .collect();
    if found.is_empty() {
        return Err(format!(
            "no chords could be read from the notes of `{alias}`"
        ));
    }
    Ok(found)
}

/// Where the chords came from, for the result.
enum Source {
    Lane,
    /// The chord lane a proposal of this request would leave (its id).
    Drafted(String),
    Clip(String),
    Written,
    None,
}

impl Source {
    fn says(&self) -> String {
        match self {
            Source::Lane => "the song's chord lane".to_owned(),
            Source::Drafted(id) => format!("the chords drafted in {id}"),
            Source::Clip(a) => format!("the chords read from clip {a}"),
            Source::Written => "the chords you wrote".to_owned(),
            Source::None => "no chords".to_owned(),
        }
    }
}

/// The chords an argument pair asks for (`chords` written out, else `follow`), at song ticks. With
/// `lane_by_default` the chord lane is used when `follow` is missing and the lane has chords.
fn resolve_chords(
    host: &dyn AssistHost,
    map: MeterMap<'_>,
    follow: Option<&str>,
    written: Option<&[ChordSpec]>,
    lane_by_default: bool,
    drafted: Option<&(String, atomik_model::Harmony)>,
) -> Result<(Vec<Placed>, Source), String> {
    if let Some(specs) = written {
        if follow.is_some_and(|f| f != "none") {
            return Err("give `chords` or `follow`, not both".to_owned());
        }
        return Ok((written_chords(map, specs)?, Source::Written));
    }
    let (rack, _) = host.base();
    // The chord lane to follow: the one the request's open proposal writes, else the song's.
    let (lane_of, lane_source) = match drafted {
        Some((id, h)) => (h, Source::Drafted(id.clone())),
        None => (&rack.song.harmony, Source::Lane),
    };
    match follow {
        Some("none") => Ok((Vec::new(), Source::None)),
        Some("chords") => {
            let lane = lane_chords(lane_of);
            if lane.is_empty() {
                return Err("the song's chord lane is empty: write chords first (a proposal with write_chords), or pass `chords`".to_owned());
            }
            Ok((lane, lane_source))
        }
        Some(alias) => {
            drop(rack);
            Ok((clip_chords(host, alias)?, Source::Clip(alias.to_owned())))
        }
        None => {
            let lane = lane_chords(lane_of);
            if !lane.is_empty() {
                Ok((lane, lane_source))
            } else if lane_by_default {
                Ok((Vec::new(), Source::None))
            } else {
                Err("there is nothing to follow: the song's chord lane is empty. Write chords first, or pass `chords`, or `follow` a clip".to_owned())
            }
        }
    }
}

/// The bars a call covers: what it said, else where the chords are.
fn bars_of(
    map: MeterMap<'_>,
    from: Option<u32>,
    to: Option<u32>,
    chords: &[Placed],
) -> Result<(u32, u32), String> {
    let first = chords.iter().map(|c| c.0).min();
    let last = chords.iter().map(|c| c.0 + c.1).max();
    let from = match (from, first) {
        (Some(f), _) => f,
        (None, Some(t)) => map.bar_at(t),
        (None, None) => return Err("say which bars: from_bar and to_bar".to_owned()),
    };
    let to = match (to, last) {
        (Some(t), _) => t,
        (None, Some(t)) => map.bar_at((t - 1).max(0)).max(from),
        (None, None) => return Err("say which bars: from_bar and to_bar".to_owned()),
    };
    Ok((from, to))
}

/// The chords of the frame as `bar symbol` text.
fn chord_line(map: MeterMap<'_>, frame: &Frame, spans: &[ChordSpan]) -> String {
    let mut s = String::new();
    for (i, sp) in spans.iter().enumerate() {
        if i == 8 {
            let _ = write!(s, " | +{} more", spans.len() - 8);
            break;
        }
        let tick = frame.base + i64::from(sp.start) * STEP;
        let (bar, beat, _) = map.bbt(tick);
        let c = sp.chord;
        let symbol = atomik_model::format_chord(c.root, c.kind, c.bass);
        if i > 0 {
            s.push_str(" | ");
        }
        if beat == 1 {
            let _ = write!(s, "bar {bar} {symbol}");
        } else {
            let _ = write!(s, "bar {bar} beat {beat} {symbol}");
        }
    }
    s
}

/// Keeps the notes as a draft and writes the result the model reads.
fn finish(
    host: &mut dyn AssistHost,
    what: &str,
    frame: &Frame,
    notes: &[LineNote],
    detail: &str,
) -> Result<String, String> {
    if notes.is_empty() {
        return Err(format!(
            "nothing was generated for bars {}-{} ({detail}): no note fits there; try a wider range or other bars",
            frame.from_bar, frame.to_bar
        ));
    }
    if notes.len() > MAX_NOTES {
        return Err(format!(
            "that would be {} notes and a proposal writes at most {MAX_NOTES}: ask for fewer bars or a lower density",
            notes.len()
        ));
    }
    let specs: Vec<NoteSpec> = notes
        .iter()
        .map(|n| NoteSpec {
            start: f64::from(n.start) / f64::from(STEPS_PER_BEAT),
            len: f64::from(n.len) / f64::from(STEPS_PER_BEAT),
            key: KeySpec::Midi(n.key),
            vel: n.vel,
        })
        .collect();
    let id = host.add_draft(specs);
    let mut out = format!(
        "{id}: {} notes of {what}, bars {}-{} ({} bars), {detail}.\nPlace it with propose: add_clip{{lane: <a note lane>, start_bar: {}, bars: {}, notes: \"{id}\", name: \"AI: {}\"}} (put it on a new `AI:` lane with add_note_lane; the notes are in quarter-note beats from the clip start).\n",
        notes.len(),
        frame.from_bar,
        frame.to_bar,
        frame.bars(),
        frame.from_bar,
        frame.bars(),
        if what == "bass" { "Bass" } else { "Melody" }
    );
    out.push_str("first notes (bar.beat.16th key len16 vel, positions inside the clip):\n");
    for n in notes.iter().take(LISTED) {
        let bar = n.start / frame.steps_per_bar + 1;
        let in_bar = n.start % frame.steps_per_bar;
        let _ = writeln!(
            out,
            "{bar}.{}.{} {} {} {}",
            in_bar / STEPS_PER_BEAT + 1,
            in_bar % STEPS_PER_BEAT + 1,
            key_name(n.key),
            n.len,
            n.vel
        );
    }
    if notes.len() > LISTED {
        let _ = writeln!(out, "[{} more notes in the draft]", notes.len() - LISTED);
    }
    Ok(out)
}

// -------------------------------------------------------------------------------- gen_bassline

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BassArgs {
    #[serde(default)]
    follow: Option<String>,
    #[serde(default)]
    chords: Option<Vec<ChordSpec>>,
    #[serde(default)]
    from_bar: Option<u32>,
    #[serde(default)]
    to_bar: Option<u32>,
    #[serde(default)]
    pattern: Option<String>,
    #[serde(default)]
    range: Option<RangeArg>,
    #[serde(default)]
    density: Option<f64>,
    #[serde(default)]
    seed: Option<u64>,
    #[serde(default)]
    kick: Option<String>,
}

/// The steps the kick of the drum clip `alias` plays on inside `frame`.
fn kick_steps(host: &dyn AssistHost, alias: &str, frame: &Frame) -> Result<Vec<u32>, String> {
    let id = host.aliases().clip(alias).map_err(|e| e.to_string())?;
    let (rack, _) = host.base();
    let (_, _, clip) =
        find_clip(&rack, id).ok_or_else(|| format!("`{alias}` is no longer in the song"))?;
    if !matches!(clip.content, ClipContent::Notes(_)) {
        return Err(format!(
            "`{alias}` is not a note clip: it has no kick to follow"
        ));
    }
    let inside: Vec<(i64, &Note)> = clip_notes(clip)
        .into_iter()
        .filter(|(t, n)| !n.muted && *t >= frame.base && *t < frame.end)
        .collect();
    let kick_keys: Vec<u8> = if inside.iter().any(|(_, n)| n.key == 36 || n.key == 35) {
        vec![35, 36]
    } else {
        inside
            .iter()
            .map(|(_, n)| n.key)
            .min()
            .into_iter()
            .collect()
    };
    let mut steps: Vec<u32> = inside
        .iter()
        .filter(|(_, n)| kick_keys.contains(&n.key))
        .map(|(t, _)| frame.step(*t))
        .filter(|s| *s < frame.total)
        .collect();
    steps.sort_unstable();
    steps.dedup();
    if steps.is_empty() {
        return Err(format!(
            "`{alias}` has no notes inside bars {}-{} to follow",
            frame.from_bar, frame.to_bar
        ));
    }
    Ok(steps)
}

fn gen_bassline(
    host: &mut dyn AssistHost,
    call: &Call<'_>,
    args: &Value,
) -> Result<String, String> {
    let a: BassArgs = parse(args)?;
    let pattern = match a.pattern.as_deref() {
        None => BassPattern::Root,
        Some(id) => BassPattern::from_id(id).ok_or_else(|| {
            let ids: Vec<&str> = BassPattern::ALL.iter().map(|p| p.id()).collect();
            format!("`{id}` is not a pattern; use one of {}", ids.join(", "))
        })?,
    };
    let (low, high) = range_or(a.range.as_ref(), BASS_RANGE)?;
    let density = fraction("density", a.density, 0.5)?;
    let seed = a.seed.unwrap_or(1);
    host.sync_aliases();
    let drafted = host.drafted_harmony(call.request);
    let (chords, source, frame, kick) = {
        let (rack, _) = host.base();
        let table = rack.song.meter_table();
        let map = table.map();
        let (chords, source) = resolve_chords(
            host,
            map,
            a.follow.as_deref(),
            a.chords.as_deref(),
            false,
            drafted.as_ref(),
        )?;
        let (from, to) = bars_of(map, a.from_bar, a.to_bar, &chords)?;
        let frame = Frame::new(map, from, to)?;
        let kick = match (pattern, a.kick.as_deref()) {
            (BassPattern::FollowKick, Some(alias)) => kick_steps(host, alias, &frame)?,
            (BassPattern::FollowKick, None) => {
                return Err("the pattern follow-kick needs `kick`: the alias of a drum clip (c12) whose kick the bass follows".to_owned());
            }
            _ => Vec::new(),
        };
        let spans = frame.spans(&chords);
        if spans.is_empty() {
            return Err(format!(
                "there is no chord in bars {from}-{to}: the bass has nothing to play"
            ));
        }
        let text = chord_line(map, &frame, &spans);
        ((spans, text), source, frame, kick)
    };
    let (spans, chord_text) = chords;
    let notes = bassline(
        &spans,
        &BassOptions {
            pattern,
            low,
            high,
            density,
            seed,
            steps_per_bar: frame.steps_per_bar,
            total_steps: frame.total,
            kick,
        },
    );
    let mut detail = format!(
        "pattern {}, range {}-{}, density {density}, seed {seed}; following {}: {chord_text}",
        pattern.id(),
        key_name(low),
        key_name(high),
        source.says()
    );
    if pattern != BassPattern::FollowKick && a.kick.is_some() {
        detail.push_str("; `kick` is only used by follow-kick and was ignored");
    }
    finish(host, "bass", &frame, &notes, &detail)
}

// --------------------------------------------------------------------------------- gen_melody

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScaleArg {
    root: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MelodyArgs {
    #[serde(default)]
    scale: Option<ScaleArg>,
    #[serde(default)]
    follow: Option<String>,
    #[serde(default)]
    chords: Option<Vec<ChordSpec>>,
    #[serde(default)]
    from_bar: Option<u32>,
    #[serde(default)]
    to_bar: Option<u32>,
    #[serde(default)]
    range: Option<RangeArg>,
    #[serde(default)]
    contour: Option<String>,
    #[serde(default)]
    density: Option<f64>,
    #[serde(default)]
    motif_bars: Option<u32>,
    #[serde(default)]
    chord_tone_weight: Option<f64>,
    #[serde(default)]
    rhythm: Option<String>,
    #[serde(default)]
    seed: Option<u64>,
}

fn scale_of(arg: &ScaleArg) -> Result<Scale, String> {
    let probe = KeySpec::Name(format!("{}4", arg.root.trim()))
        .key()
        .map_err(|_| format!("`{}` is not a note name (A, F#, Bb)", arg.root))?;
    let kind = ScaleKind::ALL
        .into_iter()
        .filter(|k| *k != ScaleKind::Chromatic)
        .find(|k| k.id() == arg.kind.trim())
        .ok_or_else(|| {
            let ids: Vec<&str> = ScaleKind::ALL
                .into_iter()
                .filter(|k| *k != ScaleKind::Chromatic)
                .map(ScaleKind::id)
                .collect();
            format!(
                "`{}` is not a scale id; use one of {}",
                arg.kind,
                ids.join(", ")
            )
        })?;
    Ok(Scale::new(probe % 12, kind))
}

fn gen_melody(host: &mut dyn AssistHost, call: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: MelodyArgs = parse(args)?;
    let contour = match a.contour.as_deref() {
        None => Contour::Arch,
        Some(id) => Contour::from_id(id).ok_or_else(|| {
            let ids: Vec<&str> = Contour::ALL.iter().map(|c| c.id()).collect();
            format!("`{id}` is not a contour; use one of {}", ids.join(", "))
        })?,
    };
    let feel = match a.rhythm.as_deref() {
        None => Feel::Straight,
        Some(id) => Feel::from_id(id).ok_or_else(|| {
            let ids: Vec<&str> = Feel::ALL.iter().map(|f| f.id()).collect();
            format!("`{id}` is not a rhythm; use one of {}", ids.join(", "))
        })?,
    };
    let (low, high) = range_or(a.range.as_ref(), MELODY_RANGE)?;
    let density = fraction("density", a.density, 0.5)?;
    let weight = fraction("chord_tone_weight", a.chord_tone_weight, 0.7)?;
    let motif_bars = a.motif_bars.unwrap_or(2);
    if motif_bars > 4 {
        return Err("motif_bars is 0 to 4".to_owned());
    }
    let seed = a.seed.unwrap_or(1);
    host.sync_aliases();
    let drafted = host.drafted_harmony(call.request);
    let (scale, spans, source, frame, chord_text) = {
        let (rack, _) = host.base();
        let table = rack.song.meter_table();
        let map = table.map();
        let scale = match &a.scale {
            Some(s) => scale_of(s)?,
            None => {
                let key = drafted
                    .as_ref()
                    .map_or(rack.song.harmony.key, |(_, h)| h.key.or(rack.song.harmony.key))
                    .ok_or_else(|| {
                    "the song has no key: pass `scale` (for example {\"root\": \"A\", \"type\": \"natural_minor\"})".to_owned()
                })?;
                Scale::new(key.root, key.scale)
            }
        };
        let (chords, source) = resolve_chords(
            host,
            map,
            a.follow.as_deref(),
            a.chords.as_deref(),
            true,
            drafted.as_ref(),
        )?;
        let (from, to) = bars_of(map, a.from_bar, a.to_bar, &chords)?;
        let frame = Frame::new(map, from, to)?;
        let spans = frame.spans(&chords);
        // A chord lane with nothing in these bars is no chords.
        let source = if spans.is_empty() && matches!(source, Source::Lane | Source::Drafted(_)) {
            Source::None
        } else {
            source
        };
        let text = chord_line(map, &frame, &spans);
        (scale, spans, source, frame, text)
    };
    let notes = melody(
        &spans,
        &MelodyOptions {
            scale,
            low,
            high,
            contour,
            density,
            motif_bars,
            chord_tone_weight: weight,
            feel,
            seed,
            steps_per_bar: frame.steps_per_bar,
            total_steps: frame.total,
        },
    );
    let detail = format!(
        "scale {} {}, range {}-{}, contour {}, rhythm {}, density {density}, motif_bars {motif_bars}, chord_tone_weight {weight}, seed {seed}; {}",
        atomik_core::theory::pitch_name(scale.root),
        scale.kind.id(),
        key_name(low),
        key_name(high),
        contour.id(),
        feel.id(),
        if matches!(source, Source::None) {
            "over no chords".to_owned()
        } else {
            format!("over {}: {chord_text}", source.says())
        }
    );
    finish(host, "melody", &frame, &notes, &detail)
}
