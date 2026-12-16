//! The arrangement ops end to end: a scripted model reads the song and proposes copies and
//! inserted bars, the user accepts, and the whole thing is one undo step.

use super::tests::{pump, request};
use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::{BAR, add_clip, add_track, core, run as setup};
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeProvider, Reply};
use serde_json::json;

type Core = AppCore<RecordingSink>;

/// Drums (`t1`) with an eight-bar groove in a section called verse (`s1`), and an empty bass
/// (`t2`).
fn song() -> Core {
    let mut c = core();
    let drums = add_track(&mut c, "Drums");
    add_track(&mut c, "Bass");
    add_clip(&mut c, &drums, 1, 8, 16, Some("groove"));
    setup(
        &mut c,
        json!([{"op": "add_section", "name": "verse", "from_bar": 1, "to_bar": 8}]),
    );
    c
}

fn run(c: &mut Core, text: &str, script: FakeProvider) -> AssistAgent {
    let mut agent = AssistAgent::inline(None);
    agent.start(c, request(text, script)).unwrap();
    pump(&mut agent, c);
    agent
}

fn drum_clips(c: &Core) -> Vec<(i64, i64)> {
    let mut v: Vec<(i64, i64)> = c.doc().song.tracks[0].lanes[0]
        .clips
        .iter()
        .map(|x| (x.start, x.length))
        .collect();
    v.sort_unstable();
    v
}

#[test]
fn an_eight_bar_intro_from_the_verse_is_one_proposal_and_one_undo_step() {
    let mut c = song();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "An eight-bar intro",
                "summary": "Eight empty bars open at the start and the verse's groove is copied into them.",
                "items": [
                    {"title": "Make room for eight bars", "ops": [
                        {"op": "insert_bars", "at_bar": 1, "count": 8}]},
                    {"title": "Copy the verse into them", "depends_on": ["i1"], "ops": [
                        {"op": "copy_range", "from_bar": 9, "to_bar": 16, "at_bar": 1},
                        {"op": "add_section", "name": "intro", "from_bar": 1, "to_bar": 8}]}
                ]
            }),
        ))
        .then(Reply::text("Preview it, then accept."));
    let handle = script.handle();
    let mut agent = run(
        &mut c,
        "make an 8-bar intro by copying the first 8 bars of the verse to the start and insert 8 bars before it",
        script,
    );
    assert!(handle.unmet().is_empty());
    assert_eq!(
        c.doc(),
        &before,
        "nothing is applied before the user accepts"
    );
    let seen = handle.requests();
    assert!(
        seen[0].system.contains("insert_bars"),
        "the prompt tells the model about the arrangement ops"
    );
    let report = c.assist_accept("p2", None).unwrap();
    assert!(!report.destructive);
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    assert_eq!(drum_clips(&c), [(0, 8 * BAR), (8 * BAR, 8 * BAR)]);
    let ranges: Vec<(&str, i64)> = c
        .doc()
        .song
        .ranges
        .iter()
        .map(|r| (r.name.as_str(), r.start))
        .collect();
    assert_eq!(ranges, [("intro", 0), ("verse", 8 * BAR)]);
    assert!(c.undo());
    assert_eq!(c.doc(), &before, "one undo puts everything back");
    agent.shutdown(&mut c);
}

#[test]
fn deleting_bars_is_marked_destructive_and_listed_first() {
    let mut c = song();
    let before = c.doc().clone();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Shorter verse, and a copy",
                "items": [
                    {"title": "Duplicate the verse", "ops": [
                        {"op": "duplicate_section", "section": "s1"}]},
                    {"title": "Cut bars 7 and 8", "ops": [
                        {"op": "delete_bars", "from_bar": 7, "to_bar": 8}]}
                ]
            }),
        ))
        .then(Reply::text("Done."));
    let mut agent = run(&mut c, "double the verse and cut its last two bars", script);
    let card = c.assist_card("p2", "x");
    let marks: Vec<(String, bool)> = card
        .items
        .iter()
        .map(|i| (i.id.clone(), i.destructive))
        .collect();
    assert_eq!(
        marks,
        [("i2".to_owned(), true), ("i1".to_owned(), false)],
        "the cut is listed first and marked"
    );
    assert!(c.assist().proposal("p2").unwrap().proposal.destructive);
    c.assist_accept("p2", None).unwrap();
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn a_range_with_nothing_in_it_reaches_the_model_as_a_sentence() {
    let mut c = song();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Copy the bass",
                "items": [{"title": "Copy", "ops": [
                    {"op": "copy_range", "from_bar": 1, "to_bar": 4, "at_bar": 9, "tracks": ["t2"]}]}]
            }),
        ))
        .then(Reply::text("The bass has nothing there."));
    let handle = script.handle();
    let mut agent = run(&mut c, "copy the bass into bar 9", script);
    let seen = handle.requests();
    let last = format!("{:?}", seen.last().unwrap().messages);
    assert!(last.contains("nothing to copy"), "{last}");
    assert!(c.assist().proposal("p2").is_none());
    agent.shutdown(&mut c);
}

#[test]
fn a_duplicated_section_brings_its_chords_and_one_undo_puts_everything_back() {
    let mut c = song();
    setup(
        &mut c,
        json!([{"op": "write_chords", "mode": "replace", "chords": [
            {"bar": 1, "symbol": "Am", "beats": 16}, {"bar": 5, "symbol": "F", "beats": 16}]}]),
    );
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Repeat the verse",
                "items": [{"title": "Duplicate the verse", "ops": [
                    {"op": "duplicate_section", "section": "s1"}]}]
            }),
        ))
        .then(Reply::text("Done."));
    let mut agent = run(&mut c, "repeat the verse", script);
    let id = c.assist().proposals().last().unwrap().proposal.id.clone();
    c.assist_accept(&id, None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    let ticks: Vec<i64> = c.doc().song.harmony.chords.iter().map(|x| x.tick).collect();
    assert_eq!(ticks, [0, 4 * BAR, 8 * BAR, 12 * BAR]);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}
