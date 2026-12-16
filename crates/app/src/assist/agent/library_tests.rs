//! The library for the assistant end to end: a scripted model looks in the library, proposes
//! items from it, the user accepts, and the whole thing is one undo step. Also: a moved item
//! reads as a sentence, a card whose item moved goes stale, a sound put on a device that is in the
//! song is destructive, and a property test over random valid uses.

use super::tests::{pump, request};
use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::{add_clip, add_track};
use crate::assist::tools::AssistHost;
use crate::assist::tools::library_tests::{Tmp, library_core};
use crate::assist::tools::{LibraryListing, LibraryQuery};
use crate::assist::{ProposalDraft, ProposalItem, Status};
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeProvider, Reply};
use atomik_model::{ClipContent, load_project, save_project};
use proptest::prelude::*;
use serde_json::{Value, json};

type Core = AppCore<RecordingSink>;

fn run(c: &mut Core, text: &str, script: FakeProvider) -> AssistAgent {
    let mut agent = AssistAgent::inline(None);
    agent.start(c, request(text, script)).unwrap();
    pump(&mut agent, c);
    agent
}

fn cutoff(c: &Core, track: usize) -> f64 {
    let key = &c.doc().song.tracks[track].device;
    f64::from(c.doc().device(key).unwrap().params["filter.cutoff"])
}

fn listing(c: &mut Core) -> LibraryListing {
    c.library_items(&LibraryQuery {
        section: None,
        query: String::new(),
        limit: 100,
    })
}

/// The id of the item called `name`.
fn id(c: &mut Core, name: &str) -> String {
    listing(c)
        .entries
        .into_iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no item {name}"))
        .id
}

fn propose(c: &mut Core, ops: Value) -> Result<String, String> {
    let n = c.assist().proposals().len() + 1;
    let draft = ProposalDraft {
        request: format!("r{n}"),
        created: "2026-12-06T10:00:00Z".to_owned(),
        title: "from the library".to_owned(),
        summary: String::new(),
        items: vec![ProposalItem {
            id: "i1".to_owned(),
            title: "library".to_owned(),
            depends_on: Vec::new(),
            ops: serde_json::from_value(ops).expect("ops parse"),
        }],
    };
    c.assist_propose(draft).map(|r| r.id)
}

#[test]
fn a_warm_pad_on_a_new_track_and_a_kick_on_the_drum_lane_are_one_undo_step() {
    let tmp = Tmp::new("e2e");
    let mut c = library_core(&tmp);
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call("library_items", json!({"query": "warm pad"})))
        .then(Reply::tool_call("library_items", json!({"query": "kick"})))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Warm pad and a kick",
                "summary": "A warm pad on a new track and the Kick 01 pattern on a drum lane at bar 1.",
                "items": [
                    {"title": "Warm pad on a new track",
                     "ops": [{"op": "load_library_item", "item": "lib1", "name": "Warm pad", "ref": "$P"}]},
                    {"title": "Drum track with a lane",
                     "ops": [
                        {"op": "create_instrument", "type_id": "atomik.drum-machine", "name": "Drums", "ref": "$D"},
                        {"op": "add_note_lane", "track": "$D", "name": "kick", "ref": "$L"}]},
                    {"title": "Kick 01 at bar 1", "depends_on": ["i2"],
                     "ops": [{"op": "load_library_item", "item": "lib2", "lane": "$L", "start_bar": 1, "ref": "$K"}]}
                ]
            }),
        ))
        .then(Reply::text("Preview it, then accept."));
    let handle = script.handle();
    let mut agent = run(
        &mut c,
        "a warm pad on a new track and a kick on the drum lane",
        script,
    );
    assert!(handle.unmet().is_empty());
    let seen = handle.requests();
    assert!(seen[0].tools.iter().any(|t| t.name == "library_items"));
    assert!(
        seen[0].system.contains("library_items"),
        "the prompt tells the model about the library"
    );
    assert_eq!(
        c.doc(),
        &before,
        "nothing is applied before the user accepts"
    );
    let card = c.assist().proposal("p1").expect("a card");
    assert!(!card.proposal.destructive);
    assert!(
        card.diff.iter().any(|l| l.contains("Warm pad")),
        "{:?}",
        card.diff
    );
    // No path in what the model was told (the tool results are in its next request).
    let tool_texts = format!("{:?}", handle.requests().last().unwrap().messages);
    assert!(
        !tool_texts.contains("atomik-assist-library"),
        "{tool_texts}"
    );
    assert!(!tool_texts.contains(".atomikpatch"));

    let report = c.assist_accept("p1", None).unwrap();
    assert!(!report.destructive);
    assert_eq!(c.doc().song.tracks.len(), 2);
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    assert!(
        (cutoff(&c, 0) - 900.0).abs() < 1.0,
        "the pad's sound is loaded"
    );
    let drums = &c.doc().song.tracks[1];
    let lane = drums.lanes.last().unwrap();
    assert_eq!(lane.name.as_deref(), Some("AI: kick"));
    assert_eq!(lane.clips.len(), 1);
    assert_eq!(lane.clips[0].start, 0, "bar 1");
    assert_eq!(lane.clips[0].name.as_deref(), Some("Kick 01"));
    let ClipContent::Notes(notes) = &lane.clips[0].content else {
        panic!("not notes")
    };
    assert_eq!(notes.len(), 2);
    assert!(
        !c.doc().song.tracks[0].armed,
        "the assistant never arms a track"
    );
    let after = c.doc().clone();
    assert!(c.undo());
    assert_eq!(c.doc(), &before, "one undo puts everything back");
    assert!(c.redo());
    assert_eq!(c.doc(), &after);
    agent.shutdown(&mut c);
}

#[test]
fn a_moved_or_deleted_item_is_a_sentence_for_the_model() {
    let tmp = Tmp::new("moved");
    let mut c = library_core(&tmp);
    let warm = id(&mut c, "Warm Pad");
    std::fs::remove_file(tmp.path("Library/Patches/Warm Pad.atomikpatch")).unwrap();
    let e = propose(&mut c, json!([{"op": "load_library_item", "item": warm}])).unwrap_err();
    assert!(e.contains("is gone or has moved"), "{e}");
    assert!(e.contains("library_items"), "{e}");
    assert!(e.contains("Warm Pad"), "the name, not a path: {e}");
    assert!(!e.contains("atomik-assist-library"), "{e}");
    // An id the conversation never had.
    let e = propose(
        &mut c,
        json!([{"op": "load_library_item", "item": "lib99"}]),
    )
    .unwrap_err();
    assert!(e.contains("not a library item of this conversation"), "{e}");
    // A damaged file.
    let kick = id(&mut c, "Kick 01");
    std::fs::write(tmp.path("Library/Clips/Kick 01.atomikclip"), "not a clip").unwrap();
    let e = propose(
        &mut c,
        json!([{"op": "load_library_item", "item": kick, "lane": "t1.l1", "start_bar": 1}]),
    )
    .unwrap_err();
    assert!(e.contains("cannot be loaded"), "{e}");
}

#[test]
fn an_item_that_is_not_placeable_says_why() {
    let tmp = Tmp::new("refused");
    let mut c = library_core(&tmp);
    add_track(&mut c, "Keys");
    let stack = id(&mut c, "Stack");
    let e = propose(&mut c, json!([{"op": "load_library_item", "item": stack}])).unwrap_err();
    assert!(e.contains("several devices"), "{e}");
    let audio = id(&mut c, "Loop 120");
    let e = propose(&mut c, json!([{"op": "load_library_item", "item": audio}])).unwrap_err();
    assert!(e.contains("audio loop"), "{e}");
    assert!(e.contains("drag it into the arrangement"), "{e}");
    // A patch of another device type than the one it is aimed at.
    let slap = id(&mut c, "Slap");
    let e = propose(
        &mut c,
        json!([{"op": "load_library_item", "item": slap, "device": "t1"}]),
    )
    .unwrap_err();
    assert!(e.contains("not for"), "{e}");
}

#[test]
fn a_patch_on_a_device_in_the_song_is_destructive_and_replaces_only_its_sound() {
    let tmp = Tmp::new("destructive");
    let mut c = library_core(&tmp);
    let keys = add_track(&mut c, "Keys");
    add_clip(&mut c, &keys, 1, 2, 4, Some("Riff"));
    let before = c.doc().clone();
    let warm = id(&mut c, "Warm Pad");
    let p = propose(
        &mut c,
        json!([{"op": "load_library_item", "item": warm, "device": "t1"}]),
    )
    .unwrap();
    let card = c.assist().proposal(&p).unwrap();
    assert!(card.proposal.destructive, "the card is marked");
    let report = c.assist_accept(&p, None).unwrap();
    assert!(report.destructive);
    assert!((cutoff(&c, 0) - 900.0).abs() < 1.0);
    // The track's name and its clip are the user's, untouched.
    assert_eq!(
        c.doc().song.tracks[0].lanes[0].clips,
        before.song.tracks[0].lanes[0].clips
    );
    assert_eq!(
        c.doc().device(&keys).unwrap().name,
        before.device(&keys).unwrap().name
    );
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
}

#[test]
fn a_card_whose_item_moved_before_the_accept_goes_stale_with_the_reason() {
    let tmp = Tmp::new("stale");
    let mut c = library_core(&tmp);
    let before = c.doc().clone();
    let warm = id(&mut c, "Warm Pad");
    let p = propose(&mut c, json!([{"op": "load_library_item", "item": warm}])).unwrap();
    std::fs::rename(
        tmp.path("Library/Patches/Warm Pad.atomikpatch"),
        tmp.path("Library/Patches/Cold Pad.atomikpatch"),
    )
    .unwrap();
    let e = c.assist_accept(&p, None).unwrap_err();
    assert!(e.to_string().contains("gone or has moved"), "{e}");
    assert!(matches!(
        c.assist().proposal(&p).unwrap().status,
        Status::Stale(_)
    ));
    assert_eq!(c.doc(), &before, "nothing is applied on an item that moved");
}

// ------------------------------------------------------------------------ property test

/// One random, valid use of the library.
#[derive(Debug, Clone)]
enum Use {
    NewInstrument(usize),
    ReplaceSound(usize, usize),
    Effect(usize, bool),
    Clip(usize, usize, u32),
}

fn use_strategy() -> impl Strategy<Value = Use> {
    prop_oneof![
        (0usize..3).prop_map(Use::NewInstrument),
        (0usize..2, 0usize..3).prop_map(|(t, p)| Use::ReplaceSound(t, p)),
        (0usize..2, any::<bool>()).prop_map(|(t, master)| Use::Effect(t, master)),
        (0usize..2, 0usize..2, 1u32..24).prop_map(|(c, t, b)| Use::Clip(c, t, b)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Any valid mix of library uses: a draft changes nothing; accepted (with or without a
    /// preview) it is one undo step; undo restores the document; redo gives the accepted song
    /// back; and the song saves and reopens the same.
    #[test]
    fn library_uses_accept_then_undo_restores_the_document(
        uses in proptest::collection::vec(use_strategy(), 1..6),
        preview_first in any::<bool>(),
    ) {
        let tmp = Tmp::new("prop");
        let mut c = library_core(&tmp);
        let one = add_track(&mut c, "One");
        let _two = add_track(&mut c, "Two");
        add_clip(&mut c, &one, 1, 2, 4, Some("Riff"));
        let pads = [id(&mut c, "Warm Pad"), id(&mut c, "Dark Pad"), id(&mut c, "Glass Pluck")];
        let clips = [id(&mut c, "Kick 01"), id(&mut c, "Snare 01")];
        let slap = id(&mut c, "Slap");
        let mut ops = Vec::new();
        let mut destructive = false;
        for u in &uses {
            ops.push(match u {
                Use::NewInstrument(p) => json!({"op": "load_library_item", "item": pads[*p]}),
                Use::ReplaceSound(t, p) => {
                    destructive = true;
                    json!({"op": "load_library_item", "item": pads[*p], "device": format!("t{}", t + 1)})
                }
                Use::Effect(t, master) => if *master {
                    json!({"op": "load_library_item", "item": slap, "master": true})
                } else {
                    json!({"op": "load_library_item", "item": slap, "track": format!("t{}", t + 1)})
                },
                Use::Clip(cl, t, bar) => json!({
                    "op": "load_library_item", "item": clips[*cl],
                    "lane": format!("t{}.l1", t + 1), "start_bar": bar
                }),
            });
        }
        let before = c.doc().clone();
        let Ok(id) = propose(&mut c, Value::Array(ops)) else { return Ok(()); };
        prop_assert_eq!(c.doc(), &before, "a draft changes nothing");
        prop_assert_eq!(c.assist().proposal(&id).unwrap().proposal.destructive, destructive);
        let depth = c.document().undo_depth();
        if preview_first {
            c.assist_preview(&id, None).unwrap();
        }
        c.assist_accept(&id, None).unwrap();
        let after = c.doc().clone();
        prop_assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
        prop_assert!(c.undo());
        prop_assert_eq!(c.doc(), &before);
        prop_assert!(c.redo());
        prop_assert_eq!(c.doc(), &after);
        let text = save_project(&after);
        let back = load_project(&text, c.registry()).unwrap();
        prop_assert_eq!(save_project(&back), text, "reopening and saving again gives the same file");
    }
}
