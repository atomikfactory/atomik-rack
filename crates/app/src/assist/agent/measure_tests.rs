//! `measure_proposal` end to end: a scripted model cuts the mud on the bass, measures its own
//! proposal on a worker, reports the numbers, and the card of the proposal shows them. The song
//! is never changed until the user accepts.

use super::tests::request;
use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::{add_clip, add_track, core};
use crate::fix_batch::FindingFix;
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeProvider, Reply};
use atomik_render::mixcheck::Fix as MixFix;
use serde_json::json;
use std::time::Duration;

type Core = AppCore<RecordingSink>;

/// A bass track with a held chord over two bars, and the finding `f1` of a mix check that says
/// its low mids are built up.
fn song() -> Core {
    let mut c = core();
    let bass = add_track(&mut c, "Bass");
    add_clip(&mut c, &bass, 1, 2, 24, Some("Riff"));
    let channel = c.doc().console.channel_of(&bass).unwrap().channel.clone();
    c.assist_set_finding_fix(
        "f1",
        FindingFix::MixCheck(MixFix::CutLowMids { channel, hz: 260.0 }),
    );
    c.sink_mut().take();
    c
}

/// Polls the agent and the background work until the request ends.
fn pump(agent: &mut AssistAgent, core: &mut Core) {
    for _ in 0..10_000 {
        agent.poll(core);
        if !agent.busy() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the request did not end");
}

#[test]
fn the_model_cuts_the_mud_measures_it_and_reports_numbers_the_card_shows() {
    let mut c = song();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Cut the mud on the bass",
                "summary": "A dip in the low mids of the bass.",
                "items": [{"title": "Cut the low mids", "ops": [{"op": "apply_fix", "finding": "f1"}]}]
            }),
        ))
        .then(Reply::tool_call(
            "measure_proposal",
            json!({"id": "p1", "range": {"from_bar": 1, "to_bar": 2}}),
        ))
        .then(Reply::text(
            "The cut takes the low mids down: the master is a little quieter. Listen, then accept.",
        ));
    let handle = script.handle();
    let mut agent = AssistAgent::new(None);
    agent
        .start(
            &mut c,
            request("cut the mud on the bass and show me the difference", script),
        )
        .unwrap();
    pump(&mut agent, &mut c);
    assert!(handle.unmet().is_empty());
    // The model got the numbers in the result of its call.
    let seen = handle.requests();
    assert_eq!(seen.len(), 3);
    let result = format!("{:?}", seen[2].messages);
    assert!(
        result.contains("MEASURED p1 bars 1-2") && result.contains("MASTER I="),
        "{result}"
    );
    assert!(result.contains("STRIP t1"), "{result}");
    assert!(
        seen[0].system.contains("measure_proposal"),
        "the prompt names the tool"
    );
    // The numbers show a cut in the low mids of the strip.
    let d = c.assist().proposal("p1").unwrap().measured.clone().unwrap();
    let cut = d.strips[0]
        .bands
        .iter()
        .filter_map(|b| b.delta())
        .fold(0.0f32, f32::min);
    assert!(cut < -0.5, "the bass lost {cut} dB in its worst band");
    // The card shows them.
    let card = c.assist_card("p1", "");
    assert_eq!(card.measured[0], "bars 1-2");
    assert!(
        card.measured.iter().any(|l| l.starts_with("master ")),
        "{:?}",
        card.measured
    );
    // The conversation says it measured, and nothing changed in the song.
    let activity: Vec<String> = agent
        .chat()
        .entries
        .iter()
        .filter_map(|e| match e {
            Entry::Activity(a) => Some(a.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        activity.iter().any(|a| a == "Measured a proposal"),
        "{activity:?}"
    );
    assert_eq!(c.doc(), &before, "measuring changes nothing");
    assert_eq!(c.document().undo_depth(), depth);
    // The user accepts: the song changes in one undo step, as before the measuring.
    c.assist_accept("p1", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn stop_ends_a_request_that_waits_for_a_measurement() {
    let mut c = song();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Cut the mud",
                "summary": "x",
                "items": [{"title": "Cut", "ops": [{"op": "apply_fix", "finding": "f1"}]}]
            }),
        ))
        .then(Reply::tool_call(
            "measure_proposal",
            json!({"id": "p1", "range": {"from_bar": 1, "to_bar": 2}}),
        ))
        .then(Reply::text("never said"));
    let mut agent = AssistAgent::new(None);
    agent
        .start(&mut c, request("cut the mud and measure it", script))
        .unwrap();
    // Until the measurement is asked for.
    for _ in 0..10_000 {
        agent.poll(&mut c);
        if c.assist_measuring() || !agent.busy() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(c.assist_measuring(), "the render is on its worker");
    agent.stop(&mut c);
    assert!(
        !c.assist_measuring(),
        "stopping the request stops the render"
    );
    assert!(c.assist_run().is_none());
    c.wait_background();
    assert!(c.assist().proposal("p1").unwrap().measured.is_none());
    agent.shutdown(&mut c);
}
