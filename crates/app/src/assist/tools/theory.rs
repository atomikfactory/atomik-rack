//! `theory`: music theory answers from the program's own tables, so the model does not recite
//! them from memory: the notes of a scale or a chord, the roman numerals of a progression,
//! chords that follow a chord, and the key of a clip. A pure read.

use super::generate::{parse, parse_key, parse_symbol, pc_of};
use super::grid;
use super::{AssistHost, Call, Tool, ToolKind};
use atomik_core::progression::{self, Chord, Mood, Strength};
use atomik_core::theory::{MAX_CHORD_KEYS, Scale, ScaleKind, chord_into, pitch_name};
use atomik_model::assist_ops::KeySpec;
use atomik_model::detect_key;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

const OPS: [&str; 5] = [
    "scale_notes",
    "chord_notes",
    "roman_numerals",
    "next_chords",
    "key_from_notes",
];

/// The most chords `roman_numerals` reads.
const MAX_CHORDS: usize = 32;

pub(super) fn tool() -> Tool {
    let scales: Vec<&str> = ScaleKind::ALL.into_iter().map(ScaleKind::id).collect();
    Tool::new(
        "theory",
        "Music theory from the program's own tables (read-only; it changes nothing). op scale_notes {root, scale, octave}: the notes of a scale; chord_notes {symbol, octave}: the notes of a chord such as Am7 or F#m7b5/C in root position; roman_numerals {key, chords: [symbols]}: the roman numeral of each chord in a key; next_chords {key, chord, mood, spice}: chords that can follow a chord, best first; key_from_notes {clip}: the key a note clip points to, or {notes: [keys]}. Keys are written like \"A minor\" or \"F# major\"; octave 4 is the one with middle C (C4 = 60).",
        "Looked up theory",
        ToolKind::Read,
        json!({
            "type": "object",
            "properties": {
                "op": {"type": "string", "enum": OPS},
                "root": {"type": "string", "maxLength": 3, "description": "a note name (A, F#, Bb)"},
                "scale": {"type": "string", "enum": scales},
                "octave": {"type": "integer", "minimum": -1, "maximum": 8, "description": "4 when missing for scales, 3 for chords"},
                "symbol": {"type": "string", "maxLength": 16, "description": "a chord symbol (Am7, F#m7b5, C/G)"},
                "key": {"type": "string", "maxLength": 20, "description": "like \"A minor\" or \"F# major\" (the song's key when missing)"},
                "chords": {"type": "array", "maxItems": MAX_CHORDS, "items": {"type": "string", "maxLength": 16}},
                "chord": {"type": "string", "maxLength": 16, "description": "the chord to follow"},
                "mood": {"type": "string", "enum": ["pop", "uplifting", "melancholy", "dark", "dreamy", "jazz", "neo_soul", "lofi", "cinematic", "anthem", "blues", "modal"]},
                "spice": {"type": "number", "minimum": 0, "maximum": 1},
                "clip": {"type": "string", "pattern": "^c[1-9][0-9]*$", "description": "a note clip, by alias"},
                "notes": {"type": "array", "maxItems": 512, "items": {"type": ["integer", "string"]}, "description": "keys, MIDI numbers or names"}
            },
            "required": ["op"],
            "additionalProperties": false
        }),
        theory,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TheoryArgs {
    op: String,
    #[serde(default)]
    root: Option<String>,
    #[serde(default)]
    scale: Option<String>,
    #[serde(default)]
    octave: Option<i32>,
    #[serde(default)]
    symbol: Option<String>,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    chords: Option<Vec<String>>,
    #[serde(default)]
    chord: Option<String>,
    #[serde(default)]
    mood: Option<String>,
    #[serde(default)]
    spice: Option<f64>,
    #[serde(default)]
    clip: Option<String>,
    #[serde(default)]
    notes: Option<Vec<KeySpec>>,
}

fn named(keys: &[u8]) -> String {
    keys.iter()
        .map(|k| format!("{} ({k})", grid::key_name(*k)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The key of pitch class `pc` in `octave` (`C4` is 60); `None` off the keyboard.
fn key_in(pc: u8, octave: i32) -> Option<u8> {
    u8::try_from((octave + 1) * 12 + i32::from(pc))
        .ok()
        .filter(|k| *k <= 127)
}

fn theory(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: TheoryArgs = parse(args)?;
    match a.op.as_str() {
        "scale_notes" => scale_notes(&a),
        "chord_notes" => chord_notes(&a),
        "roman_numerals" => roman_numerals(host, &a),
        "next_chords" => next_chords(host, &a),
        "key_from_notes" => key_from_notes(host, &a),
        other => Err(format!(
            "`op` must be one of {}, not `{other}`",
            OPS.join(", ")
        )),
    }
}

fn scale_notes(a: &TheoryArgs) -> Result<String, String> {
    let root = a
        .root
        .as_deref()
        .ok_or("`scale_notes` needs `root` and `scale`")?;
    let id = a
        .scale
        .as_deref()
        .ok_or("`scale_notes` needs `root` and `scale`")?;
    let pc = pc_of(root).ok_or_else(|| format!("`{root}` is not a note name (A, F#, Bb)"))?;
    let kind = ScaleKind::from_id(id).ok_or_else(|| format!("`{id}` is not a scale id"))?;
    let scale = Scale::new(pc, kind);
    let octave = a.octave.unwrap_or(4);
    let base = key_in(pc, octave).ok_or("that octave is off the keyboard")?;
    let mut keys: Vec<u8> = kind
        .intervals()
        .iter()
        .filter_map(|i| base.checked_add(*i).filter(|k| *k <= 127))
        .collect();
    if let Some(top) = base.checked_add(12).filter(|k| *k <= 127) {
        keys.push(top);
    }
    Ok(format!(
        "{} {} (pitch classes {}): {}\n",
        pitch_name(scale.root),
        kind.label(),
        (0..12u8)
            .filter(|p| scale.contains(*p))
            .map(pitch_name)
            .collect::<Vec<_>>()
            .join(" "),
        named(&keys)
    ))
}

fn chord_notes(a: &TheoryArgs) -> Result<String, String> {
    let symbol = a.symbol.as_deref().ok_or("`chord_notes` needs `symbol`")?;
    let chord = parse_symbol(symbol)?;
    let octave = a.octave.unwrap_or(3);
    let root = key_in(chord.root, octave).ok_or("that octave is off the keyboard")?;
    let mut keys = [0u8; MAX_CHORD_KEYS];
    let n = chord_into(root, chord.kind, 0, &mut keys);
    let mut text = format!(
        "{} in root position: {}",
        progression::symbol(chord),
        named(&keys[..n])
    );
    if let Some(bass) = chord.bass {
        let _ = write!(text, "; bass note {}", pitch_name(bass));
    }
    text.push('\n');
    Ok(text)
}

fn mood_of(name: Option<&str>) -> Result<Mood, String> {
    let name = name.unwrap_or("pop");
    [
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
    ]
    .iter()
    .position(|m| *m == name)
    .and_then(Mood::from_index)
    .ok_or_else(|| format!("`{name}` is not a mood"))
}

fn key_arg(host: &dyn AssistHost, a: &TheoryArgs) -> Result<progression::Key, String> {
    match a.key.as_deref() {
        Some(k) => parse_key(k),
        None => super::generate::song_key(host)
            .ok_or_else(|| "the song has no key: give `key`, like \"A minor\"".to_owned()),
    }
}

fn roman_numerals(host: &dyn AssistHost, a: &TheoryArgs) -> Result<String, String> {
    let key = key_arg(host, a)?;
    let list = a.chords.as_ref().ok_or("`roman_numerals` needs `chords`")?;
    if list.is_empty() || list.len() > MAX_CHORDS {
        return Err(format!("`chords` holds 1 to {MAX_CHORDS} symbols"));
    }
    let mut out = format!(
        "in {} {}:\n",
        progression::symbol_in(
            key,
            Chord::new(key.root, atomik_core::theory::ChordKind::Major)
        ),
        if key.mode == progression::KeyMode::Minor {
            "minor"
        } else {
            "major"
        }
    );
    for text in list {
        let chord = parse_symbol(text)?;
        let _ = writeln!(
            out,
            "{} = {}",
            progression::symbol_in(key, chord),
            progression::roman(key, chord)
        );
    }
    Ok(out)
}

fn next_chords(host: &dyn AssistHost, a: &TheoryArgs) -> Result<String, String> {
    let key = key_arg(host, a)?;
    let after = parse_symbol(a.chord.as_deref().ok_or("`next_chords` needs `chord`")?)?;
    let mood = mood_of(a.mood.as_deref())?;
    let spice = a.spice.unwrap_or(0.5);
    if !(0.0..=1.0).contains(&spice) {
        return Err("`spice` must be 0 to 1".to_owned());
    }
    let mut out = format!("after {}:\n", progression::symbol_in(key, after));
    for (chord, strength) in progression::suggest_next(key, mood, after, spice as f32)
        .into_iter()
        .take(8)
    {
        let how = match strength {
            Strength::Strong => "strong",
            Strength::Colour => "colour",
            Strength::Surprise => "surprise",
        };
        let _ = writeln!(
            out,
            "{} ({}) {how}",
            progression::symbol_in(key, chord),
            progression::roman(key, chord)
        );
    }
    Ok(out)
}

fn key_from_notes(host: &mut dyn AssistHost, a: &TheoryArgs) -> Result<String, String> {
    let weights: Vec<(u8, i64)> = match (&a.clip, &a.notes) {
        (Some(alias), None) => {
            host.sync_aliases();
            let id = host.aliases().clip(alias).map_err(|e| e.to_string())?;
            let (rack, _) = host.base();
            let (_, _, clip) = grid::find_clip(&rack, id)
                .ok_or_else(|| format!("`{alias}` is no longer in the song"))?;
            if !matches!(clip.content, atomik_model::ClipContent::Notes(_)) {
                return Err(format!("`{alias}` is not a note clip"));
            }
            grid::clip_notes(clip)
                .into_iter()
                .filter(|(_, n)| !n.muted)
                .map(|(_, n)| (n.key, n.length))
                .collect()
        }
        (None, Some(keys)) => {
            let mut out = Vec::with_capacity(keys.len());
            for k in keys {
                out.push((k.key()?, 1));
            }
            out
        }
        _ => return Err("`key_from_notes` needs `clip` or `notes`, one of them".to_owned()),
    };
    let guess = detect_key(&weights).ok_or("there are no notes to read a key from")?;
    let clear = match guess.confidence {
        c if c > 0.7 => "clear",
        c if c > 0.5 => "probable",
        _ => "uncertain",
    };
    Ok(format!(
        "{} {} ({clear}, confidence {:.2}) from {} notes\n",
        pitch_name(guess.key.root),
        guess.key.scale.id(),
        guess.confidence,
        weights.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_core::progression::MAX_SLOTS;

    #[test]
    fn keys_in_an_octave() {
        assert_eq!(key_in(0, 4), Some(60));
        assert_eq!(key_in(9, 3), Some(57));
        assert_eq!(key_in(11, 9), None);
        assert_eq!(key_in(0, -1), Some(0));
    }

    #[test]
    fn the_max_slots_fit_the_chord_list() {
        const { assert!(MAX_CHORDS >= MAX_SLOTS) };
    }
}
