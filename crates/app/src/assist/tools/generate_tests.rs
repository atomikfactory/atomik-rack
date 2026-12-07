//! The generator tools through the registry: `gen_drums`, `gen_chords`, `note_tool` and `theory`
//! (valid, invalid and truncated arguments), their drafts, and the properties that make them
//! safe to hand to a proposal: the same seed gives the same draft, the bars and keys are what
//! was asked, and nothing changes the song.

use super::generate::{ChordPlan, generate_voiced, parse_symbol};
use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::*;
use crate::sink::RecordingSink;
use atomik_core::progression::{self, BEATS, Extend, Key, KeyMode, MAX_SLOTS, Mood, Spread};
use atomik_core::theory::{Scale, ScaleKind};
use atomik_model::assist_ops::{KeySpec, NoteSpec};
use proptest::prelude::*;
use serde_json::{Value, json};

type Core = AppCore<RecordingSink>;

fn started() -> (Core, ToolRegistry) {
    let mut c = small_song();
    c.set_assist_limits(roomy());
    begin(&mut c);
    (c, ToolRegistry::new())
}

fn bare() -> (Core, ToolRegistry) {
    let mut c = core();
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

/// The draft id a generator's result starts with (`draft draft:g1: ...`).
fn draft_id(text: &str) -> String {
    text.split_whitespace()
        .nth(1)
        .expect("a draft id")
        .trim_end_matches(':')
        .to_owned()
}

fn draft(c: &Core, text: &str) -> Vec<NoteSpec> {
    c.assist()
        .draft(&draft_id(text))
        .expect("the draft is in the store")
        .to_vec()
}

fn key_of(n: &NoteSpec) -> u8 {
    n.key.key().unwrap()
}

fn clip_alias(c: &mut Core, name: &str) -> String {
    let id = c
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter())
        .flat_map(|l| l.clips.iter())
        .find(|cl| cl.name.as_deref() == Some(name))
        .unwrap()
        .id;
    c.sync_aliases();
    c.assist().aliases().clip_alias(id).unwrap()
}

#[test]
fn the_generators_are_read_tools_with_closed_schemas_and_name_the_landing() {
    let t = ToolRegistry::new();
    for name in ["gen_drums", "gen_chords", "note_tool", "theory"] {
        let tool = t.get(name).unwrap_or_else(|| panic!("no tool {name}"));
        assert_eq!(tool.kind, ToolKind::Read, "{name}");
        assert_eq!(tool.schema["additionalProperties"], false, "{name}");
    }
    for name in ["gen_drums", "gen_chords"] {
        let d = t.get(name).unwrap().description;
        for word in ["draft", "add_clip", "add_take", "create_instrument", "AI:"] {
            assert!(d.contains(word), "{name} does not say `{word}`");
        }
    }
    let d = t.get("note_tool").unwrap().description;
    assert!(d.contains("write_notes") && d.contains("add_take"));
}

// ------------------------------------------------------------------------ gen_drums

#[test]
fn gen_drums_drafts_a_beat_and_changes_nothing() {
    let (mut c, t) = started();
    let proposals = c.assist().proposals().len();
    let revision = c.document().revision();
    let r = call(
        &mut c,
        &t,
        "gen_drums",
        json!({"style": "four_on_the_floor", "bars": 4, "fill_every": 4, "seed": 3}),
    );
    let text = ok(&r).to_owned();
    assert!(text.starts_with("draft draft:g1: "), "{text}");
    assert!(text.contains("over 4 bars"), "{text}");
    assert!(text.contains("C2 kick"), "{text}");
    let notes = draft(&c, &text);
    assert!(notes.len() > 40, "{}", notes.len());
    assert_eq!(c.document().revision(), revision, "a generator never edits");
    assert_eq!(c.assist().proposals().len(), proposals);
}

#[test]
fn gen_drums_is_deterministic_per_seed() {
    let (mut c, t) = bare();
    let args = |seed: u32| json!({"style": "broken_beat", "bars": 2, "density": 0.2, "seed": seed});
    let a = ok(&call(&mut c, &t, "gen_drums", args(9))).to_owned();
    let b = ok(&call(&mut c, &t, "gen_drums", args(9))).to_owned();
    let other = ok(&call(&mut c, &t, "gen_drums", args(10))).to_owned();
    assert_ne!(draft_id(&a), draft_id(&b), "every call is a new draft");
    assert_eq!(draft(&c, &a), draft(&c, &b));
    assert_ne!(draft(&c, &a), draft(&c, &other));
}

#[test]
fn gen_drums_takes_a_kit_a_swing_and_every_style() {
    let (mut c, t) = bare();
    for style in ["four_on_the_floor", "broken_beat", "half_time", "straight"] {
        let r = call(
            &mut c,
            &t,
            "gen_drums",
            json!({"style": style, "bars": 1, "kit": [36, "D2", 42], "swing": 30, "accent": 0.5, "variation": 0.5}),
        );
        let notes = draft(&c, ok(&r));
        assert!(!notes.is_empty(), "{style}");
        assert!(
            notes.iter().all(|n| [36, 38, 42].contains(&key_of(n))),
            "{style}"
        );
    }
}

#[test]
fn gen_drums_refuses_bad_arguments_and_says_what_is_wrong() {
    let (mut c, t) = bare();
    let cases = [
        (json!({"style": "polka"}), "style"),
        (json!({"bars": 0}), "bars"),
        (json!({"bars": 33}), "bars"),
        (json!({"density": 2}), "density"),
        (json!({"swing": 80}), "swing"),
        (json!({"seed": -1}), "seed"),
        (json!({"kit": ["H9"]}), "H9"),
        (json!({"kit": [200]}), "200"),
        (json!({"loudness": 3}), "not an argument"),
        (json!({"bars": "four"}), "expected integer"),
    ];
    for (args, word) in cases {
        let r = call(&mut c, &t, "gen_drums", args.clone());
        assert!(err(&r).contains(word), "{args}: {}", r.content);
    }
    let kit: Vec<u8> = (30..47).collect();
    let r = call(&mut c, &t, "gen_drums", json!({"kit": kit}));
    assert!(err(&r).contains("at most 16"), "{}", r.content);
    // Truncated JSON, as a cut-off stream leaves it.
    let r = c.assist_tool_call(&t, "gen_drums", "{\"bars\": 4, \"sty", 0);
    assert!(err(&r).contains("not valid JSON"));
    assert!(
        c.assist().draft("draft:g1").is_none(),
        "no draft from a refused call"
    );
}

#[test]
fn a_draft_over_the_note_limit_is_refused() {
    let mut c = core();
    c.set_assist_limits(RequestLimits {
        notes_per_proposal: 10,
        ..roomy()
    });
    begin(&mut c);
    let t = ToolRegistry::new();
    let r = call(&mut c, &t, "gen_drums", json!({"bars": 4}));
    assert!(err(&r).contains("at most 10"), "{}", r.content);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn drums_are_as_long_as_asked_on_the_kit_and_repeatable(
        style in 0usize..4,
        bars in 1u32..=8,
        seed in any::<u32>(),
        density in -1.0f64..=1.0,
        kit in prop::sample::subsequence(vec![36u8, 38, 39, 42, 46, 49, 41], 2..=7),
    ) {
        let styles = ["four_on_the_floor", "broken_beat", "half_time", "straight"];
        let (mut c, t) = bare();
        let args = json!({"style": styles[style], "bars": bars, "seed": seed, "density": density, "kit": kit, "fill_every": 4});
        let r = call(&mut c, &t, "gen_drums", args.clone());
        if r.is_error {
            // A sparse kit without a kick at a low density may write no hits at all: that is
            // an answer to the model (a sentence), and nothing is drafted.
            prop_assert!(r.content.contains("wrote no hits"), "{}", r.content);
            prop_assert!(c.assist().draft("draft:g1").is_none(), "nothing was drafted");
            let again = call(&mut c, &t, "gen_drums", args);
            prop_assert!(again.is_error && again.content == r.content, "the same answer again");
            return Ok(());
        }
        let notes = draft(&c, ok(&r));
        prop_assert!(!notes.is_empty());
        for n in &notes {
            prop_assert!(kit.contains(&key_of(n)));
            prop_assert!(n.start >= 0.0 && n.start < f64::from(bars) * 4.0, "{}", n.start);
            prop_assert!(n.len > 0.0 && (1..=127).contains(&n.vel));
        }
        let again = call(&mut c, &t, "gen_drums", args);
        prop_assert_eq!(notes, draft(&c, ok(&again)));
    }
}

// ------------------------------------------------------------------------ gen_chords

#[test]
fn gen_chords_drafts_voiced_chords_and_lists_the_symbols() {
    let (mut c, t) = started();
    let revision = c.document().revision();
    let r = call(
        &mut c,
        &t,
        "gen_chords",
        json!({"key": "A minor", "mood": "melancholy", "slots": 4, "beats_per_chord": 4, "seed": 2}),
    );
    let text = ok(&r).to_owned();
    assert!(text.contains("4 chords in A minor"), "{text}");
    assert!(text.contains("16 beats (4 bars of 4/4)"), "{text}");
    assert_eq!(text.matches(" 4 beats, bar ").count(), 4, "{text}");
    assert!(text.contains("chords as JSON: [{"), "{text}");
    let notes = draft(&c, &text);
    assert!(notes.len() >= 12);
    assert!(
        notes
            .iter()
            .all(|n| (n.len - 4.0).abs() < 1e-9 && (n.start % 4.0).abs() < 1e-9)
    );
    assert_eq!(c.document().revision(), revision);
}

#[test]
fn gen_chords_reads_the_song_key_keeps_locks_and_refuses_nonsense() {
    let (mut c, t) = started();
    // The small song is in A natural minor.
    let r = call(
        &mut c,
        &t,
        "gen_chords",
        json!({"locked": ["Am", null, "F"], "slots": 4}),
    );
    let text = ok(&r);
    assert!(text.contains("in A minor"), "{text}");
    assert!(text.contains("1. Am "), "{text}");
    assert!(text.contains("3. F "), "{text}");
    let cases = [
        (json!({"key": "H minor"}), "not a key"),
        (json!({"mood": "polka"}), "mood"),
        (json!({"slots": 9}), "slots"),
        (json!({"beats_per_chord": 5}), "beats_per_chord"),
        (json!({"locked": ["Zz"]}), "locked"),
        (json!({"voicing": {"spread": "huge"}}), "spread"),
        (json!({"voicing": {"register": 4}}), "register"),
        (json!({"spice": 1.5}), "spice"),
        (json!({"chords": ["Am"]}), "not an argument"),
    ];
    for (args, word) in cases {
        let r = call(&mut c, &t, "gen_chords", args.clone());
        assert!(err(&r).contains(word), "{args}: {}", r.content);
    }
    let (mut empty, t2) = bare();
    let r = call(&mut empty, &t2, "gen_chords", json!({}));
    assert!(err(&r).contains("no key"), "{}", r.content);
    let r = empty.assist_tool_call(&t2, "gen_chords", "{\"key\": \"A mi", 0);
    assert!(err(&r).contains("not valid JSON"));
}

#[test]
fn gen_chords_voicing_options_change_the_notes() {
    let (mut c, t) = started();
    let make = |c: &mut Core, v: Value| {
        let r = call(
            c,
            &t,
            "gen_chords",
            json!({"key": "C major", "mood": "pop", "seed": 4, "voicing": v}),
        );
        draft(c, ok(&r))
    };
    let close = make(&mut c, json!({"spread": "close", "register": 1}));
    let wide = make(&mut c, json!({"spread": "wide", "register": 1}));
    let high = make(&mut c, json!({"spread": "close", "register": 3}));
    let ninths = make(
        &mut c,
        json!({"spread": "close", "register": 1, "extensions": "ninths"}),
    );
    assert_ne!(close, wide);
    assert!(wide.len() > close.len(), "wide doubles the root");
    assert!(high.iter().map(key_of).min() > close.iter().map(key_of).min());
    assert_ne!(close, ninths);
}

fn plan(
    key: Key,
    mood: Mood,
    seed: u32,
    slots: usize,
    spread: Spread,
    extend: Extend,
) -> ChordPlan {
    ChordPlan {
        key,
        mood,
        spice: 0.5,
        slots,
        beats: None,
        locks: [None; MAX_SLOTS],
        seed,
        spread,
        register: 1,
        extend,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn generated_chords_are_chord_tones_in_lengths_the_lane_takes_and_read_back_as_symbols(
        root in 0u8..12,
        minor in any::<bool>(),
        mood in 0usize..12,
        seed in any::<u32>(),
        slots in 1usize..=8,
        spread in 0usize..3,
        extend in 0usize..3,
    ) {
        let key = Key::new(root, if minor { KeyMode::Minor } else { KeyMode::Major });
        let p = plan(key, Mood::from_index(mood).unwrap(), seed, slots, Spread::from_index(spread), Extend::from_index(extend));
        let chords = generate_voiced(&p);
        prop_assert_eq!(chords.len(), slots);
        prop_assert_eq!(&chords, &generate_voiced(&p));
        for c in &chords {
            prop_assert!(BEATS.contains(&c.beats));
            prop_assert!(!c.keys.is_empty() && c.keys.windows(2).all(|w| w[0] <= w[1]));
            // Every voiced key is a tone of the chord the symbol names.
            let mask: u16 = c.chord.kind.intervals().iter().fold(0, |m, i| m | 1 << ((c.chord.root + i) % 12));
            for k in &c.keys {
                prop_assert!(mask & (1 << (k % 12)) != 0, "{k} is not in {:?}", c.chord);
            }
            // The symbol the tool writes is one write_chords reads back as the same chord.
            let symbol = progression::symbol_in(key, c.chord);
            let back = parse_symbol(&symbol).unwrap_or_else(|e| panic!("{symbol}: {e}"));
            prop_assert_eq!((back.root, back.kind, back.bass), (c.chord.root, c.chord.kind, c.chord.bass), "{}", symbol);
        }
    }
}

// ------------------------------------------------------------------------ note_tool

fn notes_of(c: &Core, alias: &str) -> Vec<NoteSpec> {
    let id = c.assist().aliases().clip(alias).unwrap();
    let rack = c.doc();
    super::edit::clip_specs(rack, id).unwrap()
}

#[test]
fn note_tool_computes_on_a_copy_and_leaves_the_clip_alone() {
    let (mut c, t) = started();
    let groove = clip_alias(&mut c, "groove");
    let before = notes_of(&c, &groove);
    let revision = c.document().revision();
    for (tool, args) in [
        (
            "humanize",
            json!({"humanize_time": 0.5, "humanize_velocity": 0.5}),
        ),
        ("quantize", json!({"grid_beats": 0.5})),
        ("set_velocity", json!({"vel": 64})),
        ("scale_velocity", json!({"factor": 0.5})),
        ("ramp_velocity", json!({"start": 30, "end": 120})),
        ("randomize_velocity", json!({"amount": 0.4})),
        ("transpose", json!({"semitones": 12})),
        ("transpose_in_scale", json!({"degrees": 2})),
        ("legato", json!({})),
        ("quantize_length", json!({"grid_beats": 0.5})),
        ("alter_notes", json!({"chance": 1})),
        ("randomize_pitch", json!({"range": 3})),
    ] {
        let r = call(
            &mut c,
            &t,
            "note_tool",
            json!({"clip": groove, "tool": tool, "args": args, "seed": 5}),
        );
        let text = ok(&r).to_owned();
        assert!(text.contains("The clip is unchanged"), "{tool}: {text}");
        assert!(
            text.contains("write_notes") && text.contains("add_take"),
            "{tool}"
        );
        assert_eq!(draft(&c, &text).len(), before.len(), "{tool}");
    }
    assert_eq!(c.document().revision(), revision);
    assert_eq!(notes_of(&c, &groove), before);
}

#[test]
fn note_tool_results_are_what_the_tool_promises() {
    let (mut c, t) = started();
    let groove = clip_alias(&mut c, "groove");
    let run = |c: &mut Core, tool: &str, args: Value, seed: u32| {
        let r = call(
            c,
            &t,
            "note_tool",
            json!({"clip": groove, "tool": tool, "args": args, "seed": seed}),
        );
        draft(c, ok(&r))
    };
    // Velocity.
    assert!(
        run(&mut c, "set_velocity", json!({"vel": 64}), 1)
            .iter()
            .all(|n| n.vel == 64)
    );
    // Quantize: every start is on the grid (the clip has a note at 2.1).
    let q = run(
        &mut c,
        "quantize",
        json!({"grid_beats": 0.5, "strength": 1}),
        1,
    );
    assert!(
        q.iter().all(|n| (n.start * 2.0).fract().abs() < 1e-9),
        "{q:?}"
    );
    // Humanize: moves things, the same seed the same way, another seed another way.
    let original = notes_of(&c, &groove);
    let h1 = run(
        &mut c,
        "humanize",
        json!({"humanize_time": 0.8, "humanize_velocity": 0.8}),
        7,
    );
    let h2 = run(
        &mut c,
        "humanize",
        json!({"humanize_time": 0.8, "humanize_velocity": 0.8}),
        7,
    );
    let h3 = run(
        &mut c,
        "humanize",
        json!({"humanize_time": 0.8, "humanize_velocity": 0.8}),
        8,
    );
    assert_eq!(h1, h2);
    assert_ne!(h1, h3);
    assert_ne!(h1, original);
    // Transpose in scale: the song is in A minor, so every key ends up in it, off-scale ones too.
    let a_minor = Scale::new(9, ScaleKind::NaturalMinor);
    for degrees in [-3, -1, 1, 2, 7] {
        let moved = run(&mut c, "transpose_in_scale", json!({"degrees": degrees}), 1);
        assert!(
            moved.iter().all(|n| a_minor.contains(key_of(n))),
            "{degrees}: {moved:?}"
        );
    }
    // ... or in the scale the model names.
    let d_dorian = Scale::new(2, ScaleKind::Dorian);
    let moved = run(
        &mut c,
        "transpose_in_scale",
        json!({"degrees": 1, "root": "D", "scale": "dorian"}),
        1,
    );
    assert!(moved.iter().all(|n| d_dorian.contains(key_of(n))));
    // Semitones.
    let up = run(&mut c, "transpose", json!({"semitones": 12}), 1);
    assert_eq!(
        up.iter().map(key_of).collect::<Vec<_>>(),
        original.iter().map(|n| key_of(n) + 12).collect::<Vec<_>>()
    );
    // Random tools are repeatable per seed.
    assert_eq!(
        run(&mut c, "alter_notes", json!({"chance": 0.7}), 3),
        run(&mut c, "alter_notes", json!({"chance": 0.7}), 3)
    );
}

#[test]
fn note_tool_refuses_what_it_cannot_do() {
    let (mut c, t) = started();
    let groove = clip_alias(&mut c, "groove");
    let cases = [
        (json!({"clip": "c999", "tool": "humanize"}), "c999"),
        (json!({"clip": groove, "tool": "explode"}), "must be one of"),
        (json!({"clip": groove, "tool": "transpose"}), "semitones"),
        (json!({"clip": groove, "tool": "set_velocity"}), "vel"),
        (
            json!({"clip": groove, "tool": "transpose_in_scale"}),
            "degrees",
        ),
        (
            json!({"clip": groove, "tool": "humanize", "args": {"speed": 3}}),
            "not an argument",
        ),
        (json!({"clip": "t1", "tool": "humanize"}), "t1"),
        (json!({"tool": "humanize"}), "`clip` is required"),
    ];
    for (args, word) in cases {
        let r = call(&mut c, &t, "note_tool", args.clone());
        assert!(err(&r).contains(word), "{args}: {}", r.content);
    }
    let r = c.assist_tool_call(&t, "note_tool", "{\"clip\": \"c1\", \"tool\": \"hum", 0);
    assert!(err(&r).contains("not valid JSON"));
}

// ------------------------------------------------------------------------ theory

#[test]
fn theory_answers_from_the_programs_tables() {
    let (mut c, t) = started();
    let say = |c: &mut Core, args: Value| ok(&call(c, &t, "theory", args)).to_owned();
    let s = say(
        &mut c,
        json!({"op": "scale_notes", "root": "A", "scale": "natural_minor"}),
    );
    assert!(s.starts_with("A "), "{s}");
    assert!(
        s.contains("A4 (69), B4 (71), C5 (72), D5 (74), E5 (76), F5 (77), G5 (79), A5 (81)"),
        "{s}"
    );
    let s = say(&mut c, json!({"op": "chord_notes", "symbol": "Am7"}));
    assert!(s.contains("A3 (57), C4 (60), E4 (64), G4 (67)"), "{s}");
    let s = say(
        &mut c,
        json!({"op": "chord_notes", "symbol": "C/G", "octave": 4}),
    );
    assert!(
        s.contains("C4 (60), E4 (64), G4 (67)") && s.contains("bass note G"),
        "{s}"
    );
    let s = say(
        &mut c,
        json!({"op": "roman_numerals", "key": "A minor", "chords": ["Am", "F", "C", "G"]}),
    );
    assert!(
        s.contains("Am = i")
            && s.contains("F = bVI")
            && s.contains("C = bIII")
            && s.contains("G = bVII"),
        "{s}"
    );
    // The song's key when none is given.
    let s = say(
        &mut c,
        json!({"op": "roman_numerals", "chords": ["Am", "Dm"]}),
    );
    assert!(s.contains("Am = i") && s.contains("Dm = iv"), "{s}");
    let s = say(
        &mut c,
        json!({"op": "next_chords", "key": "C major", "chord": "G", "mood": "pop"}),
    );
    assert!(s.lines().count() > 3 && s.contains("strong"), "{s}");
    let groove = clip_alias(&mut c, "groove");
    let s = say(&mut c, json!({"op": "key_from_notes", "clip": groove}));
    assert!(s.contains("notes"), "{s}");
    let s = say(
        &mut c,
        json!({"op": "key_from_notes", "notes": ["C4", "D4", "E4", "F4", "G4", "A4", "B4", "C5", "G4", "E4", "C4"]}),
    );
    assert!(s.starts_with("C major"), "{s}");
}

#[test]
fn theory_refuses_bad_requests() {
    let (mut c, t) = started();
    let cases = [
        (json!({"op": "juggle"}), "must be one of"),
        (json!({}), "`op` is required"),
        (json!({"op": "scale_notes"}), "needs `root`"),
        (
            json!({"op": "scale_notes", "root": "H", "scale": "major"}),
            "not a note name",
        ),
        (json!({"op": "chord_notes"}), "needs `symbol`"),
        (json!({"op": "chord_notes", "symbol": "Qm"}), "Qm"),
        (
            json!({"op": "roman_numerals", "key": "A minor"}),
            "needs `chords`",
        ),
        (
            json!({"op": "next_chords", "key": "A minor"}),
            "needs `chord`",
        ),
        (json!({"op": "key_from_notes"}), "`clip` or `notes`"),
        (json!({"op": "key_from_notes", "notes": []}), "no notes"),
        (json!({"op": "key_from_notes", "clip": "c999"}), "c999"),
    ];
    for (args, word) in cases {
        let r = call(&mut c, &t, "theory", args.clone());
        assert!(err(&r).contains(word), "{args}: {}", r.content);
    }
    let r = c.assist_tool_call(&t, "theory", "{\"op\": \"scale_no", 0);
    assert!(err(&r).contains("not valid JSON"));
}

#[test]
fn a_key_from_a_scale_of_notes_is_that_key() {
    let (mut c, t) = bare();
    for (root, major) in [(0u8, true), (2, true), (9, false), (6, false)] {
        let intervals: &[u8] = if major {
            &[0, 2, 4, 5, 7, 9, 11, 0, 7, 0]
        } else {
            &[0, 2, 3, 5, 7, 8, 10, 0, 7, 0]
        };
        let notes: Vec<KeySpec> = intervals
            .iter()
            .map(|i| KeySpec::Midi(60 + root + i))
            .collect();
        let r = call(
            &mut c,
            &t,
            "theory",
            json!({"op": "key_from_notes", "notes": notes}),
        );
        let text = ok(&r);
        let name = atomik_core::theory::pitch_name(root);
        let mode = if major { "major" } else { "natural_minor" };
        assert!(text.starts_with(&format!("{name} {mode}")), "{text}");
    }
}
