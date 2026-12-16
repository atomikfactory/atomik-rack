//! The generators end to end: a scripted model asks for a part, the loop calls the generator,
//! the model proposes the draft where it belongs (a new `AI:` lane, a take over a clip, a new
//! track), the user accepts, and the whole thing is one undo step.

use super::tests::{pump, request};
use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::{BAR, add_clip, add_track, core};
use crate::assist::tools::AssistHost;
use crate::assist::tools::generate::{ChordPlan, generate_voiced};
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeProvider, Reply};
use atomik_core::progression::{self, Extend, Key, KeyMode, MAX_SLOTS, Mood, Spread};
use serde_json::{Value, json};

type Core = AppCore<RecordingSink>;

/// A song with a bass track (`t1`) holding a four-bar clip called Riff.
fn song() -> Core {
    let mut c = core();
    let t = add_track(&mut c, "Bass");
    add_clip(&mut c, &t, 1, 4, 8, Some("Riff"));
    c
}

fn run(c: &mut Core, text: &str, script: FakeProvider) -> AssistAgent {
    let mut agent = AssistAgent::inline(None);
    agent.start(c, request(text, script)).unwrap();
    pump(&mut agent, c);
    agent
}

fn lane_names(c: &Core, track: usize) -> Vec<Option<String>> {
    c.doc().song.tracks[track]
        .lanes
        .iter()
        .map(|l| l.name.clone())
        .collect()
}

fn lane_notes(c: &Core, track: usize, lane: usize) -> usize {
    c.doc().song.tracks[track].lanes[lane]
        .clips
        .iter()
        .map(|cl| match &cl.content {
            atomik_model::ClipContent::Notes(n) => n.len(),
            _ => 0,
        })
        .sum()
}

fn riff_notes(c: &Core) -> Vec<atomik_model::Note> {
    match &c.doc().song.tracks[0].lanes[0].clips[0].content {
        atomik_model::ClipContent::Notes(n) => n.to_vec(),
        _ => panic!("not notes"),
    }
}

#[test]
fn a_four_bar_house_beat_lands_on_a_new_lane_in_one_undo_step() {
    let mut c = song();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "gen_drums",
            json!({"style": "four_on_the_floor", "bars": 4, "fill_every": 4, "seed": 3}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Four-bar house beat",
                "summary": "A four-on-the-floor beat on a new lane of Bass.",
                "items": [
                    {"title": "New lane", "ops": [{"op": "add_note_lane", "track": "t1", "name": "house beat", "ref": "$L"}]},
                    {"title": "Four bars of drums", "depends_on": ["i1"],
                     "ops": [{"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": 4, "notes": "draft:g1", "name": "House beat"}]}
                ]
            }),
        ))
        .then(Reply::text("Preview it, then accept."));
    let handle = script.handle();
    let mut agent = run(&mut c, "make a four-bar house beat", script);
    assert!(handle.unmet().is_empty());
    assert_eq!(
        c.doc(),
        &before,
        "nothing is applied before the user accepts"
    );
    let seen = handle.requests();
    assert!(seen[0].tools.iter().any(|t| t.name == "gen_drums"));
    assert!(
        seen[0].system.contains("gen_drums"),
        "the prompt tells the model to use generators"
    );
    let drafted = c.assist().draft("draft:g1").unwrap().len();
    assert!(drafted > 40);
    let card = c.assist().proposal("p1").expect("a card");
    assert!(!card.diff.is_empty());
    let report = c.assist_accept("p1", None).unwrap();
    assert!(!report.destructive);
    assert_eq!(report.notes, drafted);
    assert_eq!(
        lane_names(&c, 0),
        [None, Some("AI: house beat".to_owned())],
        "a new lane named AI: ..., the user's own lane untouched"
    );
    assert_eq!(lane_notes(&c, 0, 1), drafted);
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn chords_for_the_verse_in_a_minor_go_to_the_chord_lane_and_a_new_lane() {
    let mut c = song();
    let before = c.doc().clone();
    let key = Key::new(9, KeyMode::Minor);
    let plan = ChordPlan {
        key,
        mood: Mood::Melancholy,
        spice: 0.3,
        slots: 4,
        beats: Some(4),
        locks: [None; MAX_SLOTS],
        seed: 2,
        spread: Spread::Close,
        register: 1,
        extend: Extend::AsWritten,
    };
    let chords = generate_voiced(&plan);
    // The verse starts at bar 5: one chord a bar, the symbols the generator gave.
    let specs: Vec<Value> = chords
        .iter()
        .enumerate()
        .map(|(i, ch)| {
            json!({"bar": 5 + i, "symbol": progression::symbol_in(key, ch.chord), "beats": 4})
        })
        .collect();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "gen_chords",
            json!({"key": "A minor", "mood": "melancholy", "slots": 4, "beats_per_chord": 4, "seed": 2, "spice": 0.3}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Verse chords",
                "items": [
                    {"title": "Chord lane, bars 5-8", "ops": [{"op": "write_chords", "chords": specs, "mode": "merge"}]},
                    {"title": "Voiced chords on a new lane", "ops": [
                        {"op": "add_note_lane", "track": "t1", "name": "verse chords", "ref": "$L"},
                        {"op": "add_clip", "lane": "$L", "start_bar": 5, "bars": 4, "notes": "draft:g1"}]}
                ]
            }),
        ))
        .then(Reply::text("Chords for the verse, in A minor."));
    let handle = script.handle();
    let mut agent = run(&mut c, "chords for the verse in A minor", script);
    assert!(handle.unmet().is_empty());
    assert_eq!(c.doc(), &before);
    let depth = c.document().undo_depth();
    c.assist_accept("p1", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    let first = chords[0].chord;
    let at_verse = c
        .doc()
        .song
        .harmony
        .chord_at(4 * BAR)
        .expect("a chord at bar 5");
    assert_eq!((at_verse.root, at_verse.quality), (first.root, first.kind));
    assert_eq!(lane_names(&c, 0)[1].as_deref(), Some("AI: verse chords"));
    assert!(lane_notes(&c, 0, 1) >= 12);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn humanize_a_clip_is_computed_on_a_copy_and_replaces_in_one_undo_step() {
    let mut c = song();
    c.sync_aliases();
    let id = c.doc().song.tracks[0].lanes[0].clips[0].id;
    let alias = c.assist().aliases().clip_alias(id).unwrap();
    let before = c.doc().clone();
    let original = riff_notes(&c);
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "note_tool",
            json!({"clip": alias, "tool": "humanize", "args": {"humanize_time": 0.4, "humanize_velocity": 0.4}, "seed": 5}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Humanize the riff",
                "items": [{"title": "Loosen the timing and velocity",
                           "ops": [{"op": "write_notes", "clip": alias, "notes": "draft:g1", "mode": "replace"}]}]
            }),
        ))
        .then(Reply::text("Done: accept to loosen it up."));
    let handle = script.handle();
    let mut agent = run(&mut c, &format!("humanize clip {alias}"), script);
    assert!(handle.unmet().is_empty());
    assert_eq!(c.doc(), &before, "the clip is untouched until accept");
    let depth = c.document().undo_depth();
    let report = c.assist_accept("p1", None).unwrap();
    assert!(report.destructive, "replacing notes is marked destructive");
    let after = riff_notes(&c);
    assert_eq!(after.len(), original.len());
    assert_ne!(after, original);
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    assert_eq!(riff_notes(&c), original);
    agent.shutdown(&mut c);
}

#[test]
fn a_variation_of_a_clip_lands_as_a_take_and_the_original_stays_in_the_group() {
    let mut c = song();
    c.sync_aliases();
    let id = c.doc().song.tracks[0].lanes[0].clips[0].id;
    let alias = c.assist().aliases().clip_alias(id).unwrap();
    let before = c.doc().clone();
    let original = riff_notes(&c);
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "note_tool",
            json!({"clip": alias, "tool": "alter_notes", "args": {"chance": 0.6}, "seed": 4}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "A variation of the riff",
                "items": [{"title": "A take over the riff",
                           "ops": [{"op": "add_take", "clip": alias, "notes": "draft:g1", "name": "AI: variation"}]}]
            }),
        ))
        .then(Reply::text("A variation, as a take: your riff is still under it."));
    let handle = script.handle();
    let mut agent = run(&mut c, "make a variation of the riff", script);
    assert!(handle.unmet().is_empty());
    assert_eq!(c.doc(), &before);
    let report = c.assist_accept("p1", None).unwrap();
    assert!(!report.destructive, "nothing of the user's is replaced");
    let groups: Vec<_> = c.doc().song.take_groups().collect();
    assert_eq!(groups.len(), 1);
    let takes = &groups[0].2.takes;
    assert_eq!(takes.len(), 2);
    let notes = |cl: &atomik_model::Clip| match &cl.content {
        atomik_model::ClipContent::Notes(n) => n.to_vec(),
        _ => panic!(),
    };
    assert_eq!(notes(&takes[0]), original, "the original is the take below");
    assert_ne!(notes(&takes[1]), original);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn a_part_for_a_track_that_does_not_exist_creates_the_instrument_first() {
    let mut c = song();
    let before = c.doc().clone();
    let script = FakeProvider::new()
        .then(Reply::tool_call("gen_drums", json!({"style": "half_time", "bars": 2, "seed": 8})))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Half-time drums on a new track",
                "items": [{"title": "A drum machine with two bars", "ops": [
                    {"op": "create_instrument", "type_id": "atomik.drum-machine", "name": "AI drums", "ref": "$T"},
                    {"op": "add_note_lane", "track": "$T", "name": "half time", "ref": "$L"},
                    {"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": 2, "notes": "draft:g1"}]}]
            }),
        ))
        .then(Reply::text("A new drum track with a half-time beat."));
    let handle = script.handle();
    let mut agent = run(&mut c, "add half-time drums", script);
    assert!(handle.unmet().is_empty());
    assert_eq!(c.doc(), &before);
    let depth = c.document().undo_depth();
    c.assist_accept("p1", None).unwrap();
    assert_eq!(c.doc().song.tracks.len(), before.song.tracks.len() + 1);
    let new = c.doc().song.tracks.len() - 1;
    assert_eq!(
        lane_names(&c, new).last().unwrap().as_deref(),
        Some("AI: half time")
    );
    assert!(lane_notes(&c, new, lane_names(&c, new).len() - 1) > 10);
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn an_arp_from_the_verse_chords_lands_on_a_new_lane_in_one_undo_step() {
    let mut c = song();
    crate::assist::test_support::run(
        &mut c,
        json!([{"op": "write_chords", "mode": "replace", "chords": [
            {"bar": 5, "symbol": "Am", "beats": 8}, {"bar": 7, "symbol": "F", "beats": 8}]}]),
    );
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "gen_arp",
            json!({"source": "chord_lane", "from_bar": 5, "bars": 4, "order": "up",
                   "rate": "1/16", "octaves": 2, "gate": 80}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Verse arp",
                "summary": "A sixteenth-note arpeggio over the verse chords on a new lane.",
                "items": [
                    {"title": "New lane", "ops": [{"op": "add_note_lane", "track": "t1", "name": "verse arp", "ref": "$L"}]},
                    {"title": "Four bars of arpeggio", "depends_on": ["i1"],
                     "ops": [{"op": "add_clip", "lane": "$L", "start_bar": 5, "bars": 4, "notes": "draft:g1", "name": "Verse arp"}]}
                ]
            }),
        ))
        .then(Reply::text("Preview it, then accept."));
    let handle = script.handle();
    let mut agent = run(
        &mut c,
        "an arp from the verse chords, sixteenths, two octaves",
        script,
    );
    assert!(handle.unmet().is_empty());
    assert_eq!(
        c.doc(),
        &before,
        "nothing is applied before the user accepts"
    );
    let seen = handle.requests();
    assert!(seen[0].tools.iter().any(|t| t.name == "gen_arp"));
    assert!(seen[0].system.contains("gen_arp"));
    let drafted = c.assist().draft("draft:g1").unwrap().len();
    assert_eq!(drafted, 64);
    let report = c.assist_accept("p2", None).unwrap();
    assert!(!report.destructive);
    assert_eq!(report.notes, drafted);
    assert_eq!(
        lane_names(&c, 0),
        [None, Some("AI: verse arp".to_owned())],
        "a new AI: lane, the user's own lane untouched"
    );
    assert_eq!(lane_notes(&c, 0, 1), drafted);
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}
