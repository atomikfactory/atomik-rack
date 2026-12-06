//! `gen_arp` through the registry: the arpeggiator played offline over the song's chords, chord
//! symbols or a clip. The properties that make it safe to hand to a proposal: the same seed gives
//! the same draft, the notes follow the chords, rate, gate, octaves, swing and the step pattern
//! are what was asked, and the song never changes.

use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::*;
use crate::sink::RecordingSink;
use atomik_model::assist_ops::NoteSpec;
use serde_json::{Value, json};

type Core = AppCore<RecordingSink>;

fn started() -> (Core, ToolRegistry) {
    let mut c = small_song();
    c.set_assist_limits(roomy());
    begin(&mut c);
    (c, ToolRegistry::new())
}

fn ok(r: &ToolResult) -> &str {
    assert!(!r.is_error, "unexpected error: {}", r.content);
    &r.content
}

fn err(r: &ToolResult) -> &str {
    assert!(r.is_error, "unexpected success: {}", r.content);
    &r.content
}

fn draft_id(text: &str) -> String {
    text.split_whitespace()
        .nth(1)
        .expect("a draft id")
        .trim_end_matches(':')
        .to_owned()
}

fn arp(c: &mut Core, t: &ToolRegistry, args: Value) -> Vec<NoteSpec> {
    let r = call(c, t, "gen_arp", args);
    let id = draft_id(ok(&r));
    c.assist().draft(&id).expect("the draft is held").to_vec()
}

fn key_of(n: &NoteSpec) -> u8 {
    n.key.key().unwrap()
}

/// The chord that plays `beat` beats after the start of song bar `from_bar`.
fn chord_at(c: &Core, from_bar: u32, beat: f64) -> atomik_model::harmony::ChordEvent {
    let table = c.doc().song.meter_table();
    let start = table.map().bar_start(from_bar);
    *c.doc()
        .song
        .harmony
        .chord_at(start + (beat * atomik_core::PPQ as f64).round() as i64)
        .expect("a chord there")
}

#[test]
fn gen_arp_is_a_read_tool_with_a_closed_schema_that_names_the_device_params() {
    let t = ToolRegistry::new();
    let tool = t.get("gen_arp").expect("gen_arp");
    assert_eq!(tool.kind, ToolKind::Read);
    assert_eq!(tool.schema["additionalProperties"], false);
    for word in [
        "draft",
        "add_clip",
        "add_take",
        "AI:",
        "Mode",
        "Rate",
        "Octaves",
        "Gate",
        "Swing",
        "Random seed",
        "Pattern",
    ] {
        assert!(tool.description.contains(word), "no `{word}`");
    }
    for key in [
        "source", "bars", "order", "rate", "octaves", "gate", "swing", "steps", "seed", "chords",
        "clip",
    ] {
        assert!(tool.schema["properties"].get(key).is_some(), "no `{key}`");
    }
}

#[test]
fn an_arp_from_the_verse_chords_in_sixteenths_over_two_octaves() {
    let (mut c, t) = started();
    let revision = c.document().revision();
    let r = call(
        &mut c,
        &t,
        "gen_arp",
        json!({"from_bar": 5, "bars": 4, "order": "up", "rate": "1/16", "octaves": 2}),
    );
    let text = ok(&r).to_owned();
    assert!(text.starts_with("draft draft:g1: "), "{text}");
    assert!(text.contains("over 4 bars"), "{text}");
    let notes = c.assist().draft("draft:g1").unwrap().to_vec();
    // Sixteen sixteenths a bar, four bars, every step plays.
    assert_eq!(notes.len(), 64, "{text}");
    for (i, n) in notes.iter().enumerate() {
        assert!(
            (n.start - i as f64 * 0.25).abs() < 1e-3,
            "note {i} at {}",
            n.start
        );
        // The default gate is 80 % of the step.
        assert!((n.len - 0.2).abs() < 0.01, "note {i} is {} long", n.len);
        let chord = chord_at(&c, 5, n.start);
        assert!(
            chord.contains(key_of(n)),
            "note {i}: {} is not in {}",
            key_of(n),
            chord.symbol()
        );
    }
    // Two octaves: the figure climbs more than an octave inside a chord.
    let first_bar: Vec<u8> = notes[..16].iter().map(key_of).collect();
    let lo = *first_bar.iter().min().unwrap();
    let hi = *first_bar.iter().max().unwrap();
    assert!(hi - lo > 12, "{first_bar:?}");
    // And the song is untouched.
    assert_eq!(c.document().revision(), revision);
}

#[test]
fn the_same_seed_gives_the_same_arp_and_another_seed_another_one() {
    let (mut c, t) = started();
    let args = |seed: u32| json!({"from_bar": 1, "bars": 2, "order": "random", "rate": "1/16", "octaves": 2, "seed": seed});
    let a = arp(&mut c, &t, args(7));
    let b = arp(&mut c, &t, args(7));
    let d = arp(&mut c, &t, args(8));
    assert_eq!(a, b);
    assert_ne!(a, d, "another seed is another random figure");
    for n in &a {
        let chord = chord_at(&c, 1, n.start);
        assert!(chord.contains(key_of(n)));
    }
    // The orders without chance do not depend on the seed.
    let up = |seed: u32| json!({"from_bar": 1, "bars": 2, "order": "up", "seed": seed});
    assert_eq!(arp(&mut c, &t, up(1)), arp(&mut c, &t, up(2)));
}

#[test]
fn every_order_plays_chord_tones_and_the_chord_order_plays_the_whole_chord() {
    let (mut c, t) = started();
    for order in ["up", "down", "up-down", "random", "as-played", "chord"] {
        let notes = arp(
            &mut c,
            &t,
            json!({"from_bar": 5, "bars": 4, "order": order, "rate": "1/8", "octaves": 2}),
        );
        assert!(!notes.is_empty(), "{order}");
        for n in &notes {
            let chord = chord_at(&c, 5, n.start);
            assert!(
                chord.contains(key_of(n)),
                "{order}: {} in {}",
                key_of(n),
                chord.symbol()
            );
        }
    }
    let chord = arp(
        &mut c,
        &t,
        json!({"from_bar": 5, "bars": 1, "order": "chord", "rate": "1/4"}),
    );
    // Four quarter steps, three notes of C each.
    assert_eq!(chord.len(), 12);
    for step in 0..4 {
        let at = f64::from(step);
        let n = chord.iter().filter(|n| (n.start - at).abs() < 1e-3).count();
        assert_eq!(n, 3, "step {step}");
    }
    // Down is up reversed.
    let up = arp(
        &mut c,
        &t,
        json!({"from_bar": 5, "bars": 1, "order": "up", "rate": "1/8"}),
    );
    let down = arp(
        &mut c,
        &t,
        json!({"from_bar": 5, "bars": 1, "order": "down", "rate": "1/8"}),
    );
    assert!(key_of(&up[0]) < key_of(&up[2]));
    assert!(key_of(&down[0]) > key_of(&down[2]));
}

#[test]
fn rate_gate_octaves_and_swing_are_what_was_asked() {
    let (mut c, t) = started();
    let count = |c: &mut Core, rate: &str| {
        arp(c, &t, json!({"from_bar": 1, "bars": 2, "rate": rate})).len()
    };
    assert_eq!(count(&mut c, "1/4"), 8);
    assert_eq!(count(&mut c, "1/8"), 16);
    assert_eq!(count(&mut c, "1/8T"), 24);
    assert_eq!(count(&mut c, "1/16"), 32);
    assert_eq!(count(&mut c, "1/32"), 64);
    // Legato: each note ends where the next starts.
    let legato = arp(
        &mut c,
        &t,
        json!({"from_bar": 1, "bars": 1, "rate": "1/8", "gate": 100}),
    );
    for w in legato.windows(2) {
        assert!((w[0].start + w[0].len - w[1].start).abs() < 1e-3);
    }
    let short = arp(
        &mut c,
        &t,
        json!({"from_bar": 1, "bars": 1, "rate": "1/8", "gate": 20}),
    );
    assert!((short[0].len - 0.1).abs() < 0.01, "{}", short[0].len);
    // Octaves widen the figure.
    let span = |notes: &[NoteSpec]| {
        let keys: Vec<u8> = notes.iter().map(key_of).collect();
        keys.iter().max().unwrap() - keys.iter().min().unwrap()
    };
    let one = arp(&mut c, &t, json!({"from_bar": 1, "bars": 1, "octaves": 1}));
    let three = arp(&mut c, &t, json!({"from_bar": 1, "bars": 1, "octaves": 3}));
    assert!(span(&three) >= span(&one) + 24);
    // Swing moves the off-beat steps later.
    let straight = arp(&mut c, &t, json!({"from_bar": 1, "bars": 1, "rate": "1/8"}));
    let swung = arp(
        &mut c,
        &t,
        json!({"from_bar": 1, "bars": 1, "rate": "1/8", "swing": 66}),
    );
    assert_eq!(straight[0].start, swung[0].start);
    assert!(
        swung[1].start > straight[1].start + 0.05,
        "{} {}",
        swung[1].start,
        straight[1].start
    );
}

#[test]
fn a_step_pattern_makes_rests_ties_and_accents() {
    let (mut c, t) = started();
    let rests = arp(
        &mut c,
        &t,
        json!({"from_bar": 1, "bars": 2, "rate": "1/16", "steps": "x."}),
    );
    assert_eq!(rests.len(), 16, "every other sixteenth rests");
    let ties = arp(
        &mut c,
        &t,
        json!({"from_bar": 1, "bars": 1, "rate": "1/16", "steps": "x-.."}),
    );
    // A tie lengthens the note before it over the next step.
    assert!(ties[0].len > 0.25, "{}", ties[0].len);
    let accents = arp(
        &mut c,
        &t,
        json!({"from_bar": 1, "bars": 1, "rate": "1/16", "steps": "Axxx"}),
    );
    assert_eq!(accents[0].vel, 127);
    assert!(accents[1].vel < 127);
    assert_eq!(accents[4].vel, 127);
}

#[test]
fn chord_symbols_are_arpeggiated_in_turn() {
    let (mut c, t) = started();
    let notes = arp(
        &mut c,
        &t,
        json!({"source": "chords", "chords": ["Am", "F", "C/E", "G7"], "beats_per_chord": 4,
               "rate": "1/8", "octaves": 2, "register": 2}),
    );
    // Four chords of four beats: four bars, eight eighths a bar.
    assert_eq!(notes.len(), 32);
    let tones: [&[u8]; 4] = [&[9, 0, 4], &[5, 9, 0], &[0, 4, 7], &[7, 11, 2, 5]];
    for (i, n) in notes.iter().enumerate() {
        let chord = (n.start / 4.0) as usize;
        assert!(
            tones[chord].contains(&(key_of(n) % 12)),
            "note {i}: {} over chord {chord}",
            key_of(n)
        );
    }
    // The register moves where the chords sit.
    let low = arp(
        &mut c,
        &t,
        json!({"source": "chords", "chords": ["Am"], "register": 0, "bars": 1}),
    );
    let high = arp(
        &mut c,
        &t,
        json!({"source": "chords", "chords": ["Am"], "register": 3, "bars": 1}),
    );
    assert!(key_of(&low[0]) + 12 < key_of(&high[0]));
}

#[test]
fn a_clip_is_arpeggiated_from_the_keys_it_holds() {
    let (mut c, t) = started();
    c.sync_aliases();
    let id = c
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter())
        .flat_map(|l| l.clips.iter())
        .find(|cl| cl.name.as_deref() == Some("groove"))
        .unwrap()
        .id;
    let alias = c.assist().aliases().clip_alias(id).unwrap();
    let revision = c.document().revision();
    let notes = arp(
        &mut c,
        &t,
        json!({"source": "clip", "clip": alias, "bars": 2, "rate": "1/16", "order": "up"}),
    );
    assert!(!notes.is_empty());
    // The clip holds C2 at its start: the figure plays that key first.
    assert_eq!(key_of(&notes[0]) % 12, 0);
    assert_eq!(c.document().revision(), revision);
}

#[test]
fn wrong_arguments_are_sentences_and_change_nothing() {
    let (mut c, t) = started();
    let revision = c.document().revision();
    for args in [
        json!({"order": "sideways"}),
        json!({"rate": "1/3"}),
        json!({"octaves": 9}),
        json!({"gate": 2}),
        json!({"bars": 99}),
        json!({"source": "chords"}),
        json!({"source": "chords", "chords": ["Hx"]}),
        json!({"source": "clip"}),
        json!({"source": "clip", "clip": "c999"}),
        json!({"steps": "xyz"}),
        json!({"from_bar": 40, "bars": 2}),
        json!({"extra": 1}),
    ] {
        let r = call(&mut c, &t, "gen_arp", args.clone());
        assert!(!err(&r).is_empty(), "{args}");
    }
    // Truncated JSON never panics.
    let r = c.assist_tool_call(&t, "gen_arp", "{\"order\": \"up\", \"rat", 0);
    assert!(r.is_error);
    assert_eq!(c.document().revision(), revision);
}

#[test]
fn a_song_without_chords_says_where_to_get_some() {
    let mut c = core();
    c.set_assist_limits(roomy());
    begin(&mut c);
    let t = ToolRegistry::new();
    let r = call(&mut c, &t, "gen_arp", json!({}));
    assert!(err(&r).contains("write_chords"), "{}", r.content);
}
