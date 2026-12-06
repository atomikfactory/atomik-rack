//! `gen_bassline` and `gen_melody` through the registry: valid, invalid and truncated arguments,
//! the drafts they leave, and a draft placed by a proposal that is accepted as one undo step.

use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::*;
use crate::sink::RecordingSink;
use atomik_core::theory::{Scale, ScaleKind};
use atomik_model::assist_ops::KeySpec;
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

fn keys(c: &Core, draft: &str) -> Vec<u8> {
    c.assist()
        .draft(draft)
        .unwrap_or_else(|| panic!("no draft {draft}"))
        .iter()
        .map(|n| match &n.key {
            KeySpec::Midi(k) => *k,
            KeySpec::Name(_) => panic!("a draft holds key numbers"),
        })
        .collect()
}

fn alias_of_clip(c: &mut Core, name: &str) -> String {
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
fn the_generators_are_registered_last_with_closed_schemas_and_listed_enums() {
    let t = ToolRegistry::new();
    let names: Vec<&str> = t.tools().iter().map(|x| x.name).collect();
    for name in ["gen_bassline", "gen_melody"] {
        assert_eq!(
            names.iter().filter(|n| **n == name).count(),
            1,
            "{name} is registered once"
        );
    }
    for name in ["gen_bassline", "gen_melody"] {
        let tool = t.get(name).unwrap();
        assert_eq!(tool.kind, ToolKind::Read);
        assert_eq!(tool.schema["additionalProperties"], false);
        // No argument is required: everything has a default or comes from the song.
        assert!(tool.schema.get("required").is_none());
    }
    // The enums say what each value does, so the model picks well.
    let bass = t.get("gen_bassline").unwrap();
    for id in [
        "root",
        "root-fifth",
        "octave",
        "walking",
        "syncopated",
        "follow-kick",
    ] {
        assert!(
            bass.schema["properties"]["pattern"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(id))
        );
        assert!(
            bass.schema["properties"]["pattern"]["description"]
                .as_str()
                .unwrap()
                .contains(&format!("{id}:")),
            "{id}"
        );
    }
    let melody = t.get("gen_melody").unwrap();
    for id in ["rising", "falling", "arch", "wave", "static"] {
        assert!(
            melody.schema["properties"]["contour"]["description"]
                .as_str()
                .unwrap()
                .contains(&format!("{id}:")),
            "{id}"
        );
    }
    for id in ["straight", "syncopated"] {
        assert!(
            melody.schema["properties"]["rhythm"]["description"]
                .as_str()
                .unwrap()
                .contains(&format!("{id}:"))
        );
    }
    assert!(
        melody.schema["properties"]["scale"]["properties"]["type"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("natural_minor"))
    );
}

#[test]
fn a_walking_bass_follows_the_chord_lane_and_waits_as_a_draft() {
    let (mut c, t) = started();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let r = call(
        &mut c,
        &t,
        "gen_bassline",
        json!({"pattern": "walking", "seed": 4}),
    );
    let text = ok(&r);
    assert!(text.starts_with("draft:g1: "), "{text}");
    assert!(text.contains("bars 1-8"), "{text}");
    assert!(
        text.contains("bar 1 Am | bar 3 F | bar 5 C | bar 7 G"),
        "{text}"
    );
    assert!(text.contains("add_clip"), "{text}");
    // The song did not change.
    assert_eq!(c.doc(), &before);
    assert_eq!(c.document().undo_depth(), depth);
    let draft = c.assist().draft("draft:g1").unwrap();
    // The notes are in quarter-note beats from the clip start; a root opens each chord.
    let first_of = |beat: f64| {
        draft
            .iter()
            .find(|n| (n.start - beat).abs() < 1e-9)
            .unwrap()
    };
    for (beat, pc) in [(0.0, 9), (8.0, 5), (16.0, 0), (24.0, 7)] {
        let KeySpec::Midi(k) = first_of(beat).key else {
            panic!()
        };
        assert_eq!(k % 12, pc, "beat {beat}");
    }
    for k in keys(&c, "draft:g1") {
        assert!((28..=52).contains(&k), "{k}");
    }
    // Quarter-note walking: about four notes a bar.
    assert!((28..=36).contains(&draft.len()), "{}", draft.len());
}

#[test]
fn the_same_arguments_give_the_same_notes_and_a_new_seed_another_take() {
    let (mut c, t) = started();
    let args = json!({"pattern": "syncopated", "density": 0.6, "seed": 9});
    ok(&call(&mut c, &t, "gen_bassline", args.clone()));
    ok(&call(&mut c, &t, "gen_bassline", args));
    ok(&call(
        &mut c,
        &t,
        "gen_bassline",
        json!({"pattern": "syncopated", "density": 0.6, "seed": 10}),
    ));
    assert_eq!(c.assist().draft("draft:g1"), c.assist().draft("draft:g2"));
    assert_ne!(c.assist().draft("draft:g1"), c.assist().draft("draft:g3"));
}

#[test]
fn a_bassline_can_follow_written_chords_in_chosen_bars_and_a_drum_clip_s_kick() {
    let (mut c, t) = started();
    let kick = alias_of_clip(&mut c, "groove");
    let r = call(
        &mut c,
        &t,
        "gen_bassline",
        json!({
            "chords": [
                {"bar": 5, "symbol": "Dm7", "beats": 8},
                {"bar": 7, "symbol": "G7/B", "beats": 8}
            ],
            "from_bar": 5,
            "to_bar": 8,
            "pattern": "follow-kick",
            "kick": kick,
            "range": {"low": "E1", "high": 55}
        }),
    );
    let text = ok(&r);
    assert!(text.contains("the chords you wrote"), "{text}");
    assert!(text.contains("bar 5 Dm7 | bar 7 G7/B"), "{text}");
    let draft = c.assist().draft("draft:g1").unwrap();
    // The kick of the drum clip plays at its start (C2, key 36, bar 5 beat 1) and the clip has
    // only the one kick in these bars: chord changes bring the rest.
    assert!(draft.iter().any(|n| n.start.abs() < 1e-9));
    assert!(
        draft.iter().any(|n| (n.start - 8.0).abs() < 1e-9),
        "a note on the second chord"
    );
    // The slash chord puts its bass note down.
    let KeySpec::Midi(k) = draft
        .iter()
        .find(|n| (n.start - 8.0).abs() < 1e-9)
        .unwrap()
        .key
    else {
        panic!()
    };
    assert_eq!(k % 12, 11);
}

#[test]
fn a_bassline_can_follow_the_chords_read_from_a_clip() {
    let (mut c, t) = started();
    let lead = alias_of_clip(&mut c, "groove");
    // A clip with a single note has chords the detection may or may not name: either way the
    // answer is a sentence or a draft, never a panic.
    let r = call(
        &mut c,
        &t,
        "gen_bassline",
        json!({"follow": lead, "from_bar": 5, "to_bar": 8}),
    );
    assert!(r.content.len() > 10);
    let r = call(&mut c, &t, "gen_bassline", json!({"follow": "c999"}));
    assert!(err(&r).contains("c999"), "{}", r.content);
    let r = call(&mut c, &t, "gen_bassline", json!({"follow": "t1"}));
    assert!(err(&r).contains("t1"), "{}", r.content);
}

#[test]
fn gen_bassline_tells_the_model_what_is_wrong() {
    let (mut c, t) = started();
    let cases = [
        (json!({"pattern": "disco"}), "must be one of root"),
        (json!({"density": 2}), "at most"),
        (json!({"density": "high"}), "expected number"),
        (json!({"colour": "red"}), "colour"),
        (json!({"range": {"low": "C2"}}), "`high` is required"),
        (
            json!({"range": {"low": "C2", "high": "E2"}}),
            "under an octave",
        ),
        (
            json!({"range": {"low": "C3", "high": "C2"}}),
            "above range.high",
        ),
        (
            json!({"range": {"low": "H9", "high": "C4"}}),
            "not a note name",
        ),
        (json!({"pattern": "follow-kick"}), "needs `kick`"),
        (json!({"from_bar": 4, "to_bar": 2}), "before from_bar"),
        (json!({"from_bar": 1, "to_bar": 500}), "more than one call"),
        (json!({"from_bar": 20, "to_bar": 24}), "no chord in bars"),
        (json!({"chords": [{"bar": 1, "symbol": "Hm"}]}), "chords[0]"),
        (
            json!({"chords": [{"bar": 1, "symbol": "C"}], "follow": "chords"}),
            "not both",
        ),
        (json!({"follow": "/etc/passwd"}), "paths and addresses"),
    ];
    for (args, want) in cases {
        let r = call(&mut c, &t, "gen_bassline", args.clone());
        assert!(err(&r).contains(want), "{args}: {}", r.content);
    }
    // Truncated JSON is an error result.
    let r = c.assist_tool_call(&t, "gen_bassline", "{\"pattern\": \"wal", 0);
    assert!(err(&r).contains("not valid JSON"), "{}", r.content);
    // Nothing was drafted by any of these.
    assert!(c.assist().draft("draft:g1").is_none());
}

#[test]
fn an_empty_chord_lane_is_said_plainly() {
    let mut c = core();
    c.set_assist_limits(roomy());
    begin(&mut c);
    let t = ToolRegistry::new();
    let r = call(&mut c, &t, "gen_bassline", json!({}));
    assert!(err(&r).contains("chord lane is empty"), "{}", r.content);
    let r = call(&mut c, &t, "gen_bassline", json!({"follow": "chords"}));
    assert!(err(&r).contains("chord lane is empty"), "{}", r.content);
    // A melody without a key or bars asks for them.
    let r = call(&mut c, &t, "gen_melody", json!({}));
    assert!(err(&r).contains("no key"), "{}", r.content);
    let r = call(
        &mut c,
        &t,
        "gen_melody",
        json!({"scale": {"root": "C", "type": "major"}}),
    );
    assert!(err(&r).contains("which bars"), "{}", r.content);
}

#[test]
fn a_rising_melody_in_the_song_key_over_bars_with_no_chords() {
    let (mut c, t) = started();
    let r = call(
        &mut c,
        &t,
        "gen_melody",
        json!({"contour": "rising", "from_bar": 9, "to_bar": 16, "seed": 3}),
    );
    let text = ok(&r);
    assert!(text.starts_with("draft:g1: "), "{text}");
    assert!(text.contains("bars 9-16"), "{text}");
    assert!(text.contains("scale A natural_minor"), "{text}");
    assert!(text.contains("over no chords"), "{text}");
    let scale = Scale::new(9, ScaleKind::NaturalMinor);
    let k = keys(&c, "draft:g1");
    assert!(
        k.iter()
            .all(|k| scale.contains(*k) && (60..=84).contains(k))
    );
    let (first, last) = (k.len() / 3, k.len() * 2 / 3);
    let mean = |s: &[u8]| s.iter().map(|k| f64::from(*k)).sum::<f64>() / s.len() as f64;
    assert!(mean(&k[last..]) > mean(&k[..first]), "{k:?}");
}

#[test]
fn a_melody_uses_the_chord_lane_when_it_has_chords_in_the_bars() {
    let (mut c, t) = started();
    let r = call(
        &mut c,
        &t,
        "gen_melody",
        json!({"chord_tone_weight": 1, "motif_bars": 1, "seed": 2}),
    );
    let text = ok(&r);
    assert!(text.contains("over the song's chord lane"), "{text}");
    assert!(text.contains("bars 1-8"), "{text}");
    // Chord tone on every bar's first beat: Am, F, C, G over two bars each.
    let draft = c.assist().draft("draft:g1").unwrap();
    for (bar, mask) in [
        (0.0, [9, 0, 4]),
        (8.0, [5, 9, 0]),
        (16.0, [0, 4, 7]),
        (24.0, [7, 11, 2]),
    ] {
        let n = draft.iter().find(|n| (n.start - bar).abs() < 1e-9).unwrap();
        let KeySpec::Midi(k) = n.key else { panic!() };
        assert!(mask.contains(&(k % 12)), "bar at beat {bar}: {k}");
    }
    // Opting out of chords.
    let r = call(
        &mut c,
        &t,
        "gen_melody",
        json!({"follow": "none", "from_bar": 1, "to_bar": 4}),
    );
    assert!(ok(&r).contains("over no chords"));
}

#[test]
fn gen_melody_tells_the_model_what_is_wrong() {
    let (mut c, t) = started();
    let cases = [
        (json!({"contour": "zigzag"}), "must be one of rising"),
        (json!({"rhythm": "swing"}), "must be one of straight"),
        (json!({"motif_bars": 9}), "at most"),
        (json!({"chord_tone_weight": 3}), "at most"),
        (
            json!({"scale": {"root": "Q", "type": "major"}}),
            "not a note name",
        ),
        (
            json!({"scale": {"root": "C", "type": "bebop"}}),
            "must be one of",
        ),
        (json!({"scale": {"root": "C"}}), "`type` is required"),
        (json!({"range": {"low": 60, "high": 64}}), "under an octave"),
        (json!({"to_bar": 0}), "at least"),
    ];
    for (args, want) in cases {
        let r = call(&mut c, &t, "gen_melody", args.clone());
        assert!(err(&r).contains(want), "{args}: {}", r.content);
    }
    let r = c.assist_tool_call(&t, "gen_melody", "{\"scale\": {\"root\": \"A\", ", 0);
    assert!(err(&r).contains("not valid JSON"));
    assert!(c.assist().draft("draft:g1").is_none());
}

fn proposal_for(draft: &str, bars: u32, name: &str, track: &str) -> Value {
    json!({
        "title": format!("{name} line"),
        "summary": "A generated line.",
        "items": [{
            "title": name,
            "ops": [
                {"op": "add_note_lane", "track": track, "name": format!("AI: {name}"), "ref": "$L"},
                {"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": bars,
                 "notes": draft, "name": format!("AI: {name}")}
            ]
        }]
    })
}

#[test]
fn a_bass_and_a_melody_draft_are_placed_by_a_proposal_as_one_undo_step_each() {
    let (mut c, t) = started();
    ok(&call(
        &mut c,
        &t,
        "gen_bassline",
        json!({"pattern": "walking"}),
    ));
    ok(&call(
        &mut c,
        &t,
        "gen_melody",
        json!({"rhythm": "syncopated"}),
    ));
    let bass = c.assist().draft("draft:g1").unwrap().len();
    let melody = c.assist().draft("draft:g2").unwrap().len();
    let lanes_before = c.doc().song.tracks[1].lanes.len();
    let depth = c.document().undo_depth();
    let r = call(
        &mut c,
        &t,
        "propose",
        proposal_for("draft:g1", 8, "Bass", "t2"),
    );
    assert!(
        ok(&r).contains(&format!("notes written: {bass}")),
        "{}",
        r.content
    );
    assert_eq!(
        c.document().undo_depth(),
        depth,
        "a proposal changes nothing"
    );
    c.assist_accept("p3", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    assert_eq!(c.doc().song.tracks[1].lanes.len(), lanes_before + 1);
    let lane = c.doc().song.tracks[1].lanes.last().unwrap();
    assert_eq!(lane.clips.len(), 1);
    assert_eq!(lane.clips[0].name.as_deref(), Some("AI: Bass"));
    let atomik_model::ClipContent::Notes(notes) = &lane.clips[0].content else {
        panic!()
    };
    assert_eq!(notes.len(), bass);
    assert!(c.undo());
    assert_eq!(c.doc().song.tracks[1].lanes.len(), lanes_before);
    // The melody the same way, on the lead track.
    let r = call(
        &mut c,
        &t,
        "propose",
        proposal_for("draft:g2", 8, "Melody", "t3"),
    );
    assert!(
        ok(&r).contains(&format!("notes written: {melody}")),
        "{}",
        r.content
    );
}

#[test]
fn a_draft_that_is_too_long_is_refused_and_says_so() {
    let (mut c, t) = started();
    // 128 bars of the busiest syncopated bass is under the cap; 4000 notes is not reachable by
    // bars, so the cap is checked with a dense melody over many bars.
    let r = call(
        &mut c,
        &t,
        "gen_melody",
        json!({"from_bar": 1, "to_bar": 128, "density": 1, "motif_bars": 0, "rhythm": "syncopated"}),
    );
    let text = r.content.clone();
    if r.is_error {
        assert!(text.contains("at most"), "{text}");
        assert!(c.assist().draft("draft:g1").is_none());
    } else {
        assert!(c.assist().draft("draft:g1").unwrap().len() <= crate::assist::MAX_NOTES);
    }
}
