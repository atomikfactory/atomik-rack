//! The routing ops end to end: a scripted model reads the song and proposes buses, sends,
//! sidechains and cables, the user accepts, and the whole thing is one undo step.

use super::tests::{pump, request};
use super::*;
use crate::app_core::AppCore;
use crate::assist::summary::{SummaryOptions, build};
use crate::assist::test_support::{add_track, core};
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeProvider, Reply};
use atomik_model::assist_alias::AliasMap;
use atomik_model::console::{OutputDest, output_dest};
use atomik_model::{Command, ConsoleCommand, DeviceKey, InsertEffect};
use serde_json::json;

type Core = AppCore<RecordingSink>;

/// Drums (`t1`) and Bass (`t2`); the bass has a compressor on its insert chain.
fn song() -> (Core, DeviceKey) {
    let mut c = core();
    add_track(&mut c, "Drums");
    let bass = add_track(&mut c, "Bass");
    let channel = c.doc().console.channel_of(&bass).unwrap().channel.clone();
    c.apply_command(Command::Console(ConsoleCommand::AddInsert {
        channel,
        slot: 0,
        effect: InsertEffect::New {
            type_id: "atomik.compressor".to_owned(),
        },
    }))
    .unwrap();
    let compressor = c
        .doc()
        .devices
        .iter()
        .find(|d| d.type_id == "atomik.compressor")
        .unwrap()
        .key
        .clone();
    (c, compressor)
}

fn run(c: &mut Core, text: &str, script: FakeProvider) -> AssistAgent {
    let mut agent = AssistAgent::inline(None);
    agent.start(c, request(text, script)).unwrap();
    pump(&mut agent, c);
    agent
}

fn channel(c: &Core, track: usize) -> DeviceKey {
    let t = c.doc().song.tracks[track].device.clone();
    c.doc().console.channel_of(&t).unwrap().channel.clone()
}

#[test]
fn drums_and_bass_to_a_reverb_bus_and_the_bass_compressor_keyed_from_the_kick() {
    let (mut c, compressor) = song();
    let aliases = AliasMap::from_doc(c.doc());
    let comp = aliases.device_alias(&compressor).unwrap();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::tool_call("get_device", json!({"device": comp})))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Reverb bus and a ducked bass",
                "summary": "Drums and bass send to a new reverb at -12 dB; the bass compressor listens to the kick.",
                "items": [
                    {"title": "A reverb return", "ops": [
                        {"op": "add_return", "type_id": "atomik.space-reverb", "name": "Room", "ref": "$R"}]},
                    {"title": "Drums and bass send to it at -12 dB", "depends_on": ["i1"], "ops": [
                        {"op": "set_mix", "track": "t1", "send": {"to": "$R", "level_db": -12}},
                        {"op": "set_mix", "track": "t2", "send": {"to": "$R", "level_db": -12}}]},
                    {"title": "Bass compressor keyed from the drums", "ops": [
                        {"op": "sidechain", "effect": comp, "source": "t1"}]}
                ]
            }),
        ))
        .then(Reply::text("Preview it, then accept."));
    let handle = script.handle();
    let mut agent = run(
        &mut c,
        "send the drums and the bass to a new reverb bus at -12 dB and sidechain the bass compressor from the kick",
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
        seen[0].system.contains("sidechain"),
        "the prompt tells the model it can route"
    );
    let card = c.assist().proposal("p1").expect("a card");
    assert!(!card.diff.is_empty());
    let report = c.assist_accept("p1", None).unwrap();
    assert!(!report.destructive);
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    let ret = c.doc().console.returns[0].clone().expect("a return");
    assert_eq!(c.doc().device(&ret).unwrap().name, "Room");
    for t in 0..2 {
        let p = &c.doc().device(&channel(&c, t)).unwrap().params;
        assert_eq!((p["send1.level"], p["send1.on"]), (-12.0, 1.0));
    }
    let keyed = c
        .doc()
        .cables
        .iter()
        .filter(|cable| cable.to.device == compressor && cable.to.socket.starts_with("sc_in_"))
        .count();
    assert_eq!(keyed, 2);
    assert_eq!(
        c.doc().device(&compressor).unwrap().params["sc_enable"],
        1.0
    );
    // The summary now shows the routing the model needs to reason about.
    let text = build(
        c.doc(),
        c.registry(),
        &AliasMap::from_doc(c.doc()),
        0,
        &SummaryOptions::default(),
    );
    assert!(text.contains("RETURNS r1="), "{text}");
    assert!(text.contains("SIDECHAINS "), "{text}");
    assert!(text.contains("sends:[r1 -12]"), "{text}");
    assert!(c.undo());
    assert_eq!(c.doc(), &before, "one undo puts everything back");
    agent.shutdown(&mut c);
}

#[test]
fn a_bus_for_the_drums_and_a_cut_cable_that_is_marked_destructive() {
    let (mut c, _) = song();
    let aliases = AliasMap::from_doc(c.doc());
    let before = c.doc().clone();
    let cable = c
        .doc()
        .cables
        .iter()
        .find(|cable| cable.to.device.0 == "interface")
        .expect("the master plays into the interface")
        .clone();
    let from = aliases.device_alias(&cable.from.device).unwrap();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Drum bus, and unplug the output",
                "items": [
                    {"title": "A drum bus", "ops": [
                        {"op": "create_bus", "name": "Drum bus", "tracks": ["t1"], "ref": "$B"}]},
                    {"title": "Unplug the interface output", "ops": [
                        {"op": "disconnect",
                         "to": {"device": "interface", "port": cable.to.socket},
                         "from": {"device": from, "port": cable.from.socket}}]}
                ]
            }),
        ))
        .then(Reply::text("Done."));
    let mut agent = run(&mut c, "bus the drums and unplug the output", script);
    let card = c.assist_card("p1", "x");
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
    assert!(c.assist().proposal("p1").unwrap().proposal.destructive);
    c.assist_accept("p1", None).unwrap();
    let drums = channel(&c, 0);
    assert!(matches!(output_dest(c.doc(), &drums), OutputDest::Bus(_)));
    assert!(!c.doc().cables.contains(&cable));
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn a_routing_mistake_reaches_the_model_as_a_sentence_it_can_fix() {
    let (mut c, _) = song();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Send to nothing",
                "items": [{"title": "Send", "ops": [
                    {"op": "set_mix", "track": "t1", "send": {"to": "d1", "level_db": -12}}]}]
            }),
        ))
        .then(Reply::text("That did not work."));
    let handle = script.handle();
    let mut agent = run(&mut c, "send the drums to the reverb", script);
    let seen = handle.requests();
    let last = format!("{:?}", seen.last().unwrap().messages);
    assert!(last.contains("not on a send return"), "{last}");
    assert!(c.assist().proposal("p1").is_none());
    agent.shutdown(&mut c);
}

mod properties {
    use super::*;
    use crate::assist::{ProposalDraft, ProposalItem};
    use atomik_model::{load_project, save_project};
    use proptest::prelude::*;
    use serde_json::Value;

    fn routing_op() -> impl Strategy<Value = Vec<Value>> {
        prop_oneof![
            (0u32..3, -40i32..6).prop_map(|(n, db)| vec![
                json!({"op": "add_return", "type_id": "atomik.space-reverb", "ref": format!("$R{n}")}),
                json!({"op": "set_mix", "track": "t1", "send": {"to": format!("$R{n}"), "level_db": db}}),
                json!({"op": "set_mix", "track": "t2", "send": {"to": format!("$R{n}"), "level_db": db}}),
            ]),
            (0u32..3).prop_map(|n| vec![
                json!({"op": "create_bus", "name": format!("Bus {n}"), "tracks": ["t1"], "ref": format!("$B{n}")}),
                json!({"op": "route_to_bus", "strip": "t2", "bus": format!("$B{n}")}),
            ]),
            Just(vec![
                json!({"op": "create_bus", "name": "Both", "tracks": ["t1", "t2"], "ref": "$X"}),
                json!({"op": "route_to_bus", "strip": "t1", "bus": "master"}),
            ]),
            Just(vec![
                json!({"op": "add_device", "type_id": "atomik.compressor", "track": "t2", "ref": "$K"}),
                json!({"op": "sidechain", "effect": "$K", "source": "t1", "pre_fader": true}),
            ]),
            Just(vec![json!({"op": "disconnect", "to": {"device": "interface", "port": "out_1"}})]),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// Random valid routing: accept, then one undo restores the song; redo gives it back;
        /// it saves and reopens as the same song.
        #[test]
        fn routing_accepts_and_undoes_as_one_step(
            groups in proptest::collection::vec(routing_op(), 1..4),
            preview_first in any::<bool>(),
        ) {
            let (mut c, _) = song();
            let before = c.doc().clone();
            let items: Vec<ProposalItem> = groups
                .into_iter()
                .enumerate()
                .map(|(n, ops)| ProposalItem {
                    id: format!("i{}", n + 1),
                    title: format!("part {}", n + 1),
                    depends_on: if n == 0 { Vec::new() } else { vec![format!("i{n}")] },
                    ops: serde_json::from_value(Value::Array(ops)).unwrap(),
                })
                .collect();
            let draft = ProposalDraft {
                request: "r1".to_owned(),
                created: "2026-12-05T10:00:00Z".to_owned(),
                title: "Routing".to_owned(),
                summary: String::new(),
                items,
            };
            // A list that does not apply (a ref used twice, a second cut) is not a case.
            let Ok(report) = c.assist_propose(draft) else { return Ok(()); };
            prop_assert_eq!(c.doc(), &before, "a draft changes nothing");
            let depth = c.document().undo_depth();
            if preview_first {
                c.assist_preview(&report.id, None).unwrap();
            }
            c.assist_accept(&report.id, None).unwrap();
            let after = c.doc().clone();
            prop_assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
            prop_assert!(c.undo());
            prop_assert_eq!(c.doc(), &before);
            prop_assert!(c.redo());
            prop_assert_eq!(c.doc(), &after);
            let text = save_project(&after);
            let back = load_project(&text, c.registry()).unwrap();
            prop_assert_eq!(save_project(&back), text);
        }
    }
}

#[test]
fn the_summary_shows_buses_and_where_strips_play() {
    let (mut c, _) = song();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Drum bus",
                "items": [{"title": "A drum bus", "ops": [
                    {"op": "create_bus", "name": "Drum bus", "tracks": ["t1"], "ref": "$B"}]}]
            }),
        ))
        .then(Reply::text("Done."));
    let mut agent = run(&mut c, "bus the drums", script);
    c.assist_accept("p1", None).unwrap();
    let text = build(
        c.doc(),
        c.registry(),
        &AliasMap::from_doc(c.doc()),
        0,
        &SummaryOptions::default(),
    );
    let buses = text
        .lines()
        .find(|l| l.starts_with("BUSES "))
        .expect("a BUSES line");
    assert!(
        buses.contains("name=\"Drum bus\" in=[t1] out=master"),
        "{buses}"
    );
    let mixer = text.lines().find(|l| l.starts_with("MIXER ")).unwrap();
    assert!(
        mixer.contains("t1 ch=d") && mixer.contains(" out=bus d"),
        "{mixer}"
    );
    let t2 = mixer.split(" | ").find(|e| e.starts_with("t2 ")).unwrap();
    assert!(!t2.contains("out="), "the master is the default: {t2}");
    agent.shutdown(&mut c);
}
