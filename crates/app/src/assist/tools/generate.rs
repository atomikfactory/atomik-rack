//! The generator tools: `gen_drums`, `gen_chords` and `gen_arp` (see [`super::arp`]), and what they share with `note_tool` and
//! `theory` (see [`super::edit`] and [`super::theory`]).
//!
//! A generator returns a **draft**: notes the proposal store holds under an id (`draft:g3`) until
//! a proposal's op names it, plus a few words about what it wrote. It never changes the song; only
//! `propose` places a draft, on a new `AI:` note lane, as a take over a clip, or with a
//! `create_instrument` for a track that does not exist yet (the landing rules are in the tool
//! descriptions and the system prompt). Every generator is a pure function of its arguments and a
//! seed: the same call gives the same draft.
//!
//! * `gen_drums` plays the drum generator's rules offline
//!   ([`atomik_devices::drum_generator::render_hits`]): [`generate_pattern`](atomik_devices::drum_generator::generate_pattern)
//!   writes the rhythm and the device's own rules (variation, ghost notes, fills, accent) play it
//!   over the bars.
//! * `gen_chords` is the chord wheel's generator ([`progression::generate`]) voiced with
//!   [`progression::voice`], and returns the chord symbols too, so the model can also write them
//!   to the chord lane with `write_chords`.

use super::{AssistHost, Call, Tool, ToolKind};
use atomik_core::PPQ;
use atomik_core::progression::{
    self, BEATS, Chord, Extend, Key, KeyMode, MAX_SLOTS, Mood, Spread, VoiceOpts, Voicing,
};
use atomik_core::theory::{ChordKind, ScaleKind};
use atomik_device_sdk::DrumRole;
use atomik_devices::drum_generator::{DrumSpec, DrumStyle, MAX_RENDER_BARS, render_hits};
use atomik_model::assist_ops::{KeySpec, NoteSpec};
use atomik_model::parse_chord;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// The most bars of one drum draft.
pub const MAX_DRUM_BARS: u32 = 32;

pub(super) fn parse<T: for<'de> Deserialize<'de>>(args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|e| format!("invalid arguments: {e}"))
}

/// The pitch class of a note name (`A`, `F#`, `Bb`; any case for the letter).
pub(super) fn pc_of(text: &str) -> Option<u8> {
    let mut chars = text.trim().chars();
    let base: i32 = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let shift = match chars.as_str() {
        "" => 0,
        "#" | "\u{266f}" => 1,
        "b" | "\u{266d}" => -1,
        _ => return None,
    };
    Some((base + shift).rem_euclid(12) as u8)
}

/// A key as the progression tools take it: `A minor`, `F# major`, `Bb`, `Am`, `C#m`.
pub(super) fn parse_key(text: &str) -> Result<Key, String> {
    let bad = || {
        format!(
            "`{text}` is not a key: write the root and the mode, like \"A minor\" or \"F# major\""
        )
    };
    let text = text.trim();
    let split = text
        .char_indices()
        .nth(1)
        .map(|(i, c)| {
            if matches!(c, '#' | 'b' | '\u{266f}' | '\u{266d}') {
                i + c.len_utf8()
            } else {
                i
            }
        })
        .unwrap_or(text.len());
    let (root, rest) = text.split_at(split.min(text.len()));
    let pc = pc_of(root).ok_or_else(bad)?;
    let mode = match rest.trim().to_lowercase().as_str() {
        "" | "major" | "maj" | "ionian" => KeyMode::Major,
        "m" | "min" | "minor" | "aeolian" | "natural_minor" | "natural minor" => KeyMode::Minor,
        _ => return Err(bad()),
    };
    Ok(Key::new(pc, mode))
}

/// The song's key as a major or minor key (the modes read as their major or minor side), if it
/// has one.
pub(super) fn song_key(host: &dyn AssistHost) -> Option<Key> {
    let (rack, _) = host.base();
    let k = rack.song.harmony.key_at(0)?;
    let mode = match k.scale {
        ScaleKind::Major
        | ScaleKind::Lydian
        | ScaleKind::Mixolydian
        | ScaleKind::MajorPentatonic => KeyMode::Major,
        _ => KeyMode::Minor,
    };
    Some(Key::new(k.root, mode))
}

/// The key to use: the argument, or else the song's.
fn key_or_song(host: &dyn AssistHost, key: Option<&str>) -> Result<Key, String> {
    match key {
        Some(k) => parse_key(k),
        None => song_key(host)
            .ok_or_else(|| "the song has no key: give `key`, like \"A minor\"".to_owned()),
    }
}

/// `Am`, `F#m7`: a chord symbol as a progression chord.
pub(super) fn parse_symbol(text: &str) -> Result<Chord, String> {
    let s = parse_chord(text).map_err(|e| format!("`{text}`: {e}"))?;
    let chord = Chord::new(s.root, s.quality);
    Ok(match s.bass {
        Some(b) => chord.over(b),
        None => chord,
    })
}

fn seed_schema() -> Value {
    json!({"type": "integer", "minimum": 0, "maximum": 4_294_967_295u64,
        "description": "the same seed gives the same result; another seed another take"})
}

/// The generator tools: `gen_drums`, `gen_chords`, `note_tool` and `theory`.
pub fn tools() -> Vec<Tool> {
    let mut v = vec![drums_tool(), chords_tool()];
    v.push(super::arp::tool());
    v.push(super::edit::tool());
    v.push(super::theory::tool());
    v
}

/// What a draft is and where it goes (the landing rules), for the generators' descriptions.
macro_rules! landing {
    () => {
        "The result is a draft (an id like draft:g1) that changes nothing: place it in a proposal with add_clip { lane, start_bar, bars, notes: \"draft:g1\" } on a NEW note lane (add_note_lane with a name like \"AI: drums\"; the user's own clips are not touched), or, to vary a clip that already exists, as a take with add_take { clip, notes: \"draft:g1\" }. For a part on a track that does not exist yet, start the proposal with create_instrument (built-in instruments only) and put the clip on a new lane of that track."
    };
}

// ---------------------------------------------------------------------- gen_drums

const STYLES: [&str; 4] = ["four_on_the_floor", "broken_beat", "half_time", "straight"];

fn drums_tool() -> Tool {
    Tool::new(
        "gen_drums",
        concat!(
            "Generate a drum pattern with the drum generator's rules: the style writes the rhythm, density, variation, fills and accent shape it, the seed picks one result. Returns a draft of drum notes on the kit's keys (kick 36, snare 38, clap 39, closed hat 42, open hat 46, toms 41-50, crash 49 by default) and a short description. Written for 4/4 bars. ",
            "Use it instead of writing drum notes by hand. ",
            landing!()
        ),
        "Generated drums",
        ToolKind::Read,
        json!({
            "type": "object",
            "properties": {
                "style": {"type": "string", "enum": STYLES, "description": "the starting rhythm (four_on_the_floor when missing)"},
                "bars": {"type": "integer", "minimum": 1, "maximum": MAX_DRUM_BARS, "description": "how many bars (4 when missing)"},
                "density": {"type": "number", "minimum": -1, "maximum": 1, "description": "below 0 thins the hits, above 0 adds some (0 when missing)"},
                "variation": {"type": "number", "minimum": 0, "maximum": 1, "description": "how often a bar moves hits a step and gains ghost notes (0.25 when missing)"},
                "fill_every": {"type": "integer", "minimum": 0, "maximum": 16, "description": "every n-th bar ends in a fill; 0 is none (the default)"},
                "fill_amount": {"type": "number", "minimum": 0, "maximum": 1, "description": "how much of that bar the fill covers (0.25 when missing)"},
                "accent": {"type": "number", "minimum": 0, "maximum": 1, "description": "pushes the strong positions (0 when missing)"},
                "swing": {"type": "integer", "minimum": 0, "maximum": 75, "description": "swing in percent of a step; 0 is straight (the default)"},
                "kit": {"type": "array", "maxItems": 16, "items": {"type": ["integer", "string"]}, "description": "the key of each lane, MIDI numbers or names (C1 is 36); a lane's role (kick, snare, hat, ...) is that of its key in the usual drum layout. The default kit is keys 36 to 51."},
                "seed": seed_schema()
            },
            "additionalProperties": false
        }),
        gen_drums,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DrumsArgs {
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    bars: Option<u32>,
    #[serde(default)]
    density: Option<f64>,
    #[serde(default)]
    variation: Option<f64>,
    #[serde(default)]
    fill_every: Option<u32>,
    #[serde(default)]
    fill_amount: Option<f64>,
    #[serde(default)]
    accent: Option<f64>,
    #[serde(default)]
    swing: Option<u32>,
    #[serde(default)]
    kit: Option<Vec<KeySpec>>,
    #[serde(default)]
    seed: Option<u32>,
}

fn in_range(what: &str, v: f64, lo: f64, hi: f64) -> Result<f64, String> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(v)
    } else {
        Err(format!("`{what}` must be {lo} to {hi}"))
    }
}

/// Holds `notes` as a draft, within the request's note limit; returns its id.
pub(super) fn keep_draft(
    host: &mut dyn AssistHost,
    call: &Call<'_>,
    notes: Vec<NoteSpec>,
) -> Result<String, String> {
    let max = call.budget.notes_per_proposal() as usize;
    if notes.len() > max {
        return Err(format!(
            "that draft would hold {} notes and a proposal writes at most {max}: ask for fewer bars or a lower density",
            notes.len()
        ));
    }
    Ok(host.add_draft(notes))
}

fn gen_drums(host: &mut dyn AssistHost, call: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: DrumsArgs = parse(args)?;
    let style_name = a.style.as_deref().unwrap_or(STYLES[0]);
    let style = STYLES
        .iter()
        .position(|s| *s == style_name)
        .map(DrumStyle::from_index)
        .ok_or_else(|| format!("`style` must be one of {}", STYLES.join(", ")))?;
    let defaults = DrumSpec::default();
    let bars = a.bars.unwrap_or(defaults.bars);
    if !(1..=MAX_DRUM_BARS.min(MAX_RENDER_BARS)).contains(&bars) {
        return Err(format!("`bars` must be 1 to {MAX_DRUM_BARS}"));
    }
    let mut kit = Vec::new();
    for k in a.kit.iter().flatten() {
        kit.push(k.key()?);
    }
    let spec = DrumSpec {
        style,
        bars,
        density: in_range("density", a.density.unwrap_or(0.0), -1.0, 1.0)?,
        variation: in_range(
            "variation",
            a.variation.unwrap_or(defaults.variation),
            0.0,
            1.0,
        )?,
        fill_every: a.fill_every.unwrap_or(0).min(16),
        fill_amount: in_range(
            "fill_amount",
            a.fill_amount.unwrap_or(defaults.fill_amount),
            0.0,
            1.0,
        )?,
        accent: in_range("accent", a.accent.unwrap_or(0.0), 0.0, 1.0)?,
        swing: u8::try_from(a.swing.unwrap_or(0).min(75)).unwrap_or(0),
        kit,
        seed: a.seed.unwrap_or(defaults.seed),
    };
    let hits = render_hits(&spec);
    if hits.is_empty() {
        return Err(
            "the generator wrote no hits: raise `density` or give a kit with a kick".to_owned(),
        );
    }
    let mut counts: Vec<(u8, usize)> = Vec::new();
    let notes: Vec<NoteSpec> = hits
        .iter()
        .map(|h| {
            match counts.iter_mut().find(|(k, _)| *k == h.key) {
                Some((_, n)) => *n += 1,
                None => counts.push((h.key, 1)),
            }
            NoteSpec {
                start: h.tick as f64 / PPQ as f64,
                len: h.length as f64 / PPQ as f64,
                key: KeySpec::Midi(h.key),
                vel: h.velocity,
            }
        })
        .collect();
    let total = notes.len();
    let id = keep_draft(host, call, notes)?;
    counts.sort_unstable();
    let mut out = format!(
        "draft {id}: {total} drum notes over {bars} bar{} (4/4), {}, density {}, variation {}, fill every {} bar{}, swing {}, seed {}.\n",
        if bars == 1 { "" } else { "s" },
        style_name.replace('_', " "),
        spec.density,
        spec.variation,
        spec.fill_every,
        if spec.fill_every == 1 { "" } else { "s" },
        spec.swing,
        spec.seed
    );
    out.push_str("lanes:");
    for (key, n) in &counts {
        let _ = write!(
            out,
            " {} {} x{n};",
            super::grid::key_name(*key),
            DrumRole::for_key(*key).label()
        );
    }
    let _ = write!(
        out,
        "\nNotes are quarter-note beats from the start of the clip; the draft is {bars} bar{} long, so a clip for it has bars: {bars}. It changes nothing until a proposal places it: add_clip with notes \"{id}\" on a new \"AI: drums\" lane, or add_take to vary an existing clip.\n",
        if bars == 1 { "" } else { "s" }
    );
    Ok(out)
}

// ---------------------------------------------------------------------- gen_chords

const MOODS: [&str; 12] = [
    "pop",
    "uplifting",
    "melancholy",
    "dark",
    "dreamy",
    "jazz",
    "neo_soul",
    "lofi",
    "cinematic",
    "anthem",
    "blues",
    "modal",
];

fn chords_tool() -> Tool {
    Tool::new(
        "gen_chords",
        concat!(
            "Generate a chord progression in a key and mood (the chord wheel's generator) and voice it with voice leading. Returns a draft of the voiced chords (one block of notes per chord, lengths in beats) AND the chord symbols with their roman numerals, so you can also write them to the chord lane with write_chords { chords: [{bar, beat, beats, symbol}], mode }. The chord lane is what bass, melody and arpeggio parts follow. Written for 4/4 bars. ",
            landing!()
        ),
        "Generated chords",
        ToolKind::Read,
        json!({
            "type": "object",
            "properties": {
                "key": {"type": "string", "maxLength": 20, "description": "like \"A minor\" or \"F# major\" (the song's key when missing)"},
                "mood": {"type": "string", "enum": MOODS, "description": "the character of the progression (pop when missing)"},
                "spice": {"type": "number", "minimum": 0, "maximum": 1, "description": "how many colour chords (borrowed, secondary dominants, substitutes): 0 plain, 1 adventurous (0.3 when missing)"},
                "slots": {"type": "integer", "minimum": 1, "maximum": MAX_SLOTS, "description": "how many chords (4 when missing)"},
                "beats_per_chord": {"type": "integer", "enum": BEATS, "description": "the same length for every chord, in beats; the mood's own lengths when missing"},
                "locked": {"type": "array", "maxItems": MAX_SLOTS, "items": {"type": ["string", "null"]}, "description": "chord symbols to keep, one per slot, null for a free slot (the others are chosen to lead into and out of them)"},
                "seed": seed_schema(),
                "voicing": {
                    "type": "object",
                    "properties": {
                        "spread": {"type": "string", "enum": ["close", "open", "wide"], "description": "close stacks the chord, open is drop-2, wide doubles the root an octave down (close when missing)"},
                        "register": {"type": "integer", "minimum": 0, "maximum": 3, "description": "0 low (around C2), 1 mid-low (C3), 2 mid (C4), 3 high (C5); 1 when missing"},
                        "extensions": {"type": "string", "enum": ["none", "sevenths", "ninths"], "description": "extend the chords in the key (none when missing)"}
                    },
                    "additionalProperties": false
                }
            },
            "additionalProperties": false
        }),
        gen_chords,
    )
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct VoicingArgs {
    #[serde(default)]
    spread: Option<String>,
    #[serde(default)]
    register: Option<u8>,
    #[serde(default)]
    extensions: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChordsArgs {
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    mood: Option<String>,
    #[serde(default)]
    spice: Option<f64>,
    #[serde(default)]
    slots: Option<usize>,
    #[serde(default)]
    beats_per_chord: Option<u8>,
    #[serde(default)]
    locked: Option<Vec<Option<String>>>,
    #[serde(default)]
    seed: Option<u32>,
    #[serde(default)]
    voicing: Option<VoicingArgs>,
}

/// The progression a call asks for, voiced: for each slot the chord as written (`extended`), its
/// length in beats and its keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoicedChord {
    /// The chord after the extension.
    pub chord: Chord,
    /// Its length in beats.
    pub beats: u8,
    /// Its voiced keys, ascending.
    pub keys: Vec<u8>,
}

/// The progression and voicing both tools of this file share (and the tests drive).
pub struct ChordPlan {
    /// The key.
    pub key: Key,
    /// The mood.
    pub mood: Mood,
    /// How many colour chords.
    pub spice: f32,
    /// How many slots.
    pub slots: usize,
    /// One length for every chord.
    pub beats: Option<u8>,
    /// The chords kept.
    pub locks: [Option<Chord>; MAX_SLOTS],
    /// The seed.
    pub seed: u32,
    /// The voicing.
    pub spread: Spread,
    /// The register (`0..=3`).
    pub register: u8,
    /// The extension.
    pub extend: Extend,
}

/// Generates and voices a plan: the chords with their lengths and keys.
pub fn generate_voiced(plan: &ChordPlan) -> Vec<VoicedChord> {
    let prog = progression::generate(
        plan.key,
        plan.mood,
        plan.spice,
        plan.seed,
        plan.slots,
        &plan.locks,
    );
    let opts = VoiceOpts {
        key: plan.key,
        lead: true,
        register: plan.register,
        spread: plan.spread,
        extend: plan.extend,
    };
    let mut prev: Option<Voicing> = None;
    let mut out = Vec::with_capacity(plan.slots);
    for i in 0..plan.slots.clamp(1, MAX_SLOTS) {
        let chord = prog.chords[i];
        let voicing = progression::voice(chord, prev.as_ref(), opts);
        out.push(VoicedChord {
            chord: progression::extend_chord(plan.key, chord, plan.extend),
            beats: plan.beats.unwrap_or(prog.beats[i]),
            keys: voicing.as_slice().to_vec(),
        });
        prev = Some(voicing);
    }
    out
}

fn gen_chords(host: &mut dyn AssistHost, call: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: ChordsArgs = parse(args)?;
    let key = key_or_song(host, a.key.as_deref())?;
    let mood_name = a.mood.as_deref().unwrap_or("pop");
    let mood = MOODS
        .iter()
        .position(|m| *m == mood_name)
        .and_then(Mood::from_index)
        .ok_or_else(|| format!("`mood` must be one of {}", MOODS.join(", ")))?;
    let spice = in_range("spice", a.spice.unwrap_or(0.3), 0.0, 1.0)? as f32;
    let slots = a.slots.unwrap_or(4);
    if !(1..=MAX_SLOTS).contains(&slots) {
        return Err(format!("`slots` must be 1 to {MAX_SLOTS}"));
    }
    if let Some(b) = a.beats_per_chord
        && !BEATS.contains(&b)
    {
        return Err(format!(
            "`beats_per_chord` must be one of {}",
            BEATS.map(|b| b.to_string()).join(", ")
        ));
    }
    let mut locks = [None; MAX_SLOTS];
    for (i, text) in a.locked.iter().flatten().enumerate().take(MAX_SLOTS) {
        if let Some(t) = text {
            locks[i] = Some(parse_symbol(t).map_err(|e| format!("`locked` slot {}: {e}", i + 1))?);
        }
    }
    let v = a.voicing.unwrap_or_default();
    let spread = match v.spread.as_deref().unwrap_or("close") {
        "close" => Spread::Close,
        "open" => Spread::Open,
        "wide" => Spread::Wide,
        _ => return Err("`voicing.spread` must be close, open or wide".to_owned()),
    };
    let extend = match v.extensions.as_deref().unwrap_or("none") {
        "none" => Extend::AsWritten,
        "sevenths" => Extend::Sevenths,
        "ninths" => Extend::Ninths,
        _ => return Err("`voicing.extensions` must be none, sevenths or ninths".to_owned()),
    };
    let register = v.register.unwrap_or(1);
    if register > 3 {
        return Err("`voicing.register` must be 0 to 3".to_owned());
    }
    let plan = ChordPlan {
        key,
        mood,
        spice,
        slots,
        beats: a.beats_per_chord,
        locks,
        seed: a.seed.unwrap_or(1),
        spread,
        register,
        extend,
    };
    let chords = generate_voiced(&plan);
    let mut notes = Vec::new();
    let mut at = 0.0;
    for c in &chords {
        for (i, &k) in c.keys.iter().enumerate() {
            notes.push(NoteSpec {
                start: at,
                len: f64::from(c.beats),
                key: KeySpec::Midi(k),
                vel: if i == 0 { 92 } else { 84 },
            });
        }
        at += f64::from(c.beats);
    }
    let total_beats = at;
    let bars = (total_beats / 4.0).ceil().max(1.0) as u32;
    let count = notes.len();
    let id = keep_draft(host, call, notes)?;
    let mut out = format!(
        "draft {id}: {count} notes, {slots} chords in {} {}, {} beats ({bars} bar{} of 4/4), {mood_name}, seed {}.\n",
        progression::symbol_in(key, Chord::new(key.root, ChordKind::Major)),
        if key.mode == KeyMode::Minor {
            "minor"
        } else {
            "major"
        },
        total_beats,
        if bars == 1 { "" } else { "s" },
        plan.seed
    );
    out.push_str("chords (symbol, roman numeral, beats):\n");
    let mut list = Vec::new();
    let mut bar_beat = 0.0;
    for (i, c) in chords.iter().enumerate() {
        let symbol = progression::symbol_in(key, c.chord);
        let _ = writeln!(
            out,
            "{}. {symbol} ({}) {} beats, bar {} beat {}",
            i + 1,
            progression::roman(key, c.chord),
            c.beats,
            1 + (bar_beat / 4.0) as u32,
            1 + (bar_beat % 4.0) as u32
        );
        list.push(json!({"symbol": symbol, "beats": c.beats}));
        bar_beat += f64::from(c.beats);
    }
    let _ = writeln!(
        out,
        "chords as JSON: {}",
        serde_json::to_string(&list).unwrap_or_default()
    );
    let _ = writeln!(
        out,
        "To put them on the chord lane use write_chords with a bar and beat for each (the beats above run one after the other from the first). To play them, add_clip with notes \"{id}\" on a new \"AI: chords\" lane, bars: {bars}."
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_read_in_the_ways_people_write_them() {
        let k = |t: &str| parse_key(t).unwrap();
        assert_eq!(k("A minor"), Key::new(9, KeyMode::Minor));
        assert_eq!(k("Am"), Key::new(9, KeyMode::Minor));
        assert_eq!(k("F# major"), Key::new(6, KeyMode::Major));
        assert_eq!(k("Bb"), Key::new(10, KeyMode::Major));
        assert_eq!(k("c#m"), Key::new(1, KeyMode::Minor));
        assert_eq!(k("Eb minor"), Key::new(3, KeyMode::Minor));
        for bad in ["", "H major", "A dorian", "A#x", "major"] {
            assert!(parse_key(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn pitch_classes_read() {
        assert_eq!(pc_of("C"), Some(0));
        assert_eq!(pc_of("Bb"), Some(10));
        assert_eq!(pc_of("e#"), Some(5));
        assert_eq!(pc_of("H"), None);
        assert_eq!(pc_of("Cx"), None);
    }
}
