//! `run_command` end to end: a scripted model asks for commands inside a proposal, the user
//! accepts, and the whole thing is one undo step; a command off the allow-list is refused with
//! a sentence the model can act on and nothing changes.

use super::tests::{pump, request};
use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::{add_clip, add_track, core};
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeProvider, Reply};
use atomik_model::ClipContent;
use serde_json::json;

type Core = AppCore<RecordingSink>;

/// A bass track (`t1`) with a four-bar clip (`c1`) and a lead track (`t2`) with a two-bar clip
/// (`c2`) whose notes run through both bars.
fn song() -> Core {
    let mut c = core();
    let bass = add_track(&mut c, "Bass");
    add_clip(&mut c, &bass, 1, 4, 8, Some("Riff"));
    let lead = add_track(&mut c, "Lead");
    add_clip(&mut c, &lead, 1, 2, 24, Some("Tune"));
    c
}

fn run(c: &mut Core, text: &str, script: FakeProvider) -> AssistAgent {
    let mut agent = AssistAgent::inline(None);
    agent.start(c, request(text, script)).unwrap();
    pump(&mut agent, c);
    agent
}

fn notes(c: &Core, track: usize) -> Vec<Vec<atomik_model::Note>> {
    c.doc().song.tracks[track].lanes[0]
        .clips
        .iter()
        .map(|cl| match &cl.content {
            ClipContent::Notes(n) => n.to_vec(),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn quantize_the_bass_and_reverse_the_last_bar_of_the_lead_is_one_undo_step() {
    let mut c = song();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Tighten the bass, flip the lead's last bar",
                "summary": "Quantizes the bass clip to eighths and reverses the last bar of the lead.",
                "items": [
                    {"title": "Quantize the bass", "ops": [
                        {"op": "run_command", "id": "sequencer.track_tool",
                         "args": {"tracks": ["t1"], "tool": "quantize", "grid_beats": 0.5}}]},
                    {"title": "Reverse the last bar of the lead", "ops": [
                        {"op": "run_command", "id": "sequencer.split_at_playhead",
                         "args": {"clips": ["c2"], "bar": 2}, "ref": "$R"},
                        {"op": "run_command", "id": "sequencer.reverse_clips",
                         "args": {"clips": ["$R"], "mode": "bars"}}]}
                ]
            }),
        ))
        .then(Reply::text("Preview it, then accept."));
    let handle = script.handle();
    let mut agent = run(
        &mut c,
        "quantize the bass clip and reverse the last bar of the lead",
        script,
    );
    assert!(handle.unmet().is_empty());
    assert_eq!(
        c.doc(),
        &before,
        "nothing is applied before the user accepts"
    );
    let seen = handle.requests();
    let propose = seen[0].tools.iter().find(|t| t.name == "propose").unwrap();
    for allowed in atomik_model::assist_commands::ALLOWED {
        assert!(
            propose.description.contains(allowed.id),
            "the description lists {}",
            allowed.id
        );
    }
    assert!(seen[0].system.contains("Running commands"));
    let card = c.assist().proposal("p1").expect("a card");
    assert!(!card.diff.is_empty());
    assert!(!card.proposal.destructive);

    let report = c.assist_accept("p1", None).unwrap();
    assert!(!report.destructive);
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    let bass = notes(&c, 0);
    assert_ne!(bass, notes_of(&before, 0), "the bass moved to the grid");
    assert!(
        bass[0].iter().all(|n| n.tick % (atomik_core::PPQ / 2) == 0),
        "on eighths"
    );
    let lead = notes(&c, 1);
    assert_eq!(lead.len(), 2, "the lead clip was cut at bar 2");
    assert_eq!(
        lead[0],
        notes_of(&before, 1)[0],
        "the first half keeps its notes: a cut never loses any"
    );
    assert_ne!(lead[1], lead[0], "the last bar was reversed");
    assert!(c.undo());
    assert_eq!(c.doc(), &before, "undo restores the song");
    assert!(c.redo());
    agent.shutdown(&mut c);
}

fn notes_of(doc: &atomik_model::RackDoc, track: usize) -> Vec<Vec<atomik_model::Note>> {
    doc.song.tracks[track].lanes[0]
        .clips
        .iter()
        .map(|cl| match &cl.content {
            ClipContent::Notes(n) => n.to_vec(),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn a_command_off_the_list_comes_back_to_the_model_as_a_sentence_and_changes_nothing() {
    let mut c = song();
    let before = c.doc().clone();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({"title": "Save it", "items": [
                {"title": "save", "ops": [{"op": "run_command", "id": "file.save"}]}]}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({"title": "Undo it", "items": [
                {"title": "undo", "ops": [{"op": "run_command", "id": "edit.undo"}]}]}),
        ))
        .then(Reply::text("Those are for you to do by hand."));
    let handle = script.handle();
    let mut agent = run(&mut c, "save the project and undo my last edit", script);
    assert!(handle.unmet().is_empty());
    assert_eq!(c.doc(), &before);
    assert!(c.assist().proposals().is_empty(), "no card was made");
    let seen = handle.requests();
    let last = format!("{:?}", seen.last().unwrap().messages);
    assert!(
        last.contains("is not a command the assistant may run"),
        "the model was told why: {last}"
    );
    agent.shutdown(&mut c);
}
