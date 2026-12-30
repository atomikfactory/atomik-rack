//! The analysis tools end to end: a scripted model asks to check the mix, the loop starts the
//! analysis on a worker without blocking, collects the numbers a few frames later, gives them to
//! the model, and the reply names the findings by their ids.

use super::*;
use crate::assist::test_support::{add_clip, add_track, core};
use crate::assist::tools::analysis_tests::song;
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeProvider, Reply};
use atomik_ai::{Message, Part};
use serde_json::json;
use std::time::Duration;

fn tool_results(messages: &[Message]) -> Vec<(bool, String)> {
    messages
        .iter()
        .flat_map(|m| m.parts.iter())
        .filter_map(|p| match p {
            Part::ToolResult {
                is_error, content, ..
            } => Some((*is_error, content.clone())),
            _ => None,
        })
        .collect()
}

/// Polls until the request ends, as `pump_waiting` does, and counts the polls.
fn pump_slow(agent: &mut AssistAgent, c: &mut crate::app_core::AppCore<RecordingSink>) -> usize {
    let mut frames = 0;
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_secs(300) {
        agent.poll(c);
        frames += 1;
        if !agent.busy() {
            return frames;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the request did not end");
}

#[test]
fn check_my_mix_runs_check_mix_and_the_reply_names_the_finding_ids() {
    let mut c = song();
    let before = c.doc().clone();
    let mut agent = AssistAgent::new(None);
    let provider = FakeProvider::new()
        .then(Reply::tool_call("check_mix", json!({})))
        .then(Reply::text(
            "The bass root sits under 40 Hz (f1): small speakers will not reproduce it.",
        ));
    let handle = provider.handle();
    agent
        .start(&mut c, super::tests::request("check my mix", provider))
        .unwrap();
    pump_slow(&mut agent, &mut c);
    assert!(handle.unmet().is_empty());
    let seen = handle.requests();
    assert!(
        seen[0].tools.iter().any(|t| t.name == "check_mix"),
        "the tool is offered"
    );
    assert!(
        seen[0].system.contains("Analysing the mix"),
        "the prompt tells the model how to use the analyses"
    );
    let results = tool_results(&seen[1].messages);
    assert_eq!(results.len(), 1);
    let (is_error, text) = &results[0];
    assert!(!is_error, "{text}");
    assert!(text.starts_with("MIXCHECK range=bars 1-2"), "{text}");
    assert!(text.contains("FINDING f1 kind=bass_root"), "{text}");
    let reply = agent
        .chat()
        .entries
        .iter()
        .find_map(|e| match e {
            Entry::Assistant(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap();
    assert!(reply.contains("(f1)"), "{reply}");
    assert!(
        c.assist().finding("f1").is_some(),
        "the id the reply names is in the store"
    );
    assert!(
        agent
            .chat()
            .entries
            .iter()
            .any(|e| matches!(e, Entry::Activity(l) if l.iter().any(|x| x == "Checked the mix")))
    );
    assert_eq!(c.doc(), &before, "an analysis never changes the song");
    assert!(c.assist().proposals().is_empty());
    agent.shutdown(&mut c);
}

#[test]
fn the_interface_keeps_polling_while_an_analysis_runs() {
    let mut c = song();
    let mut agent = AssistAgent::new(None);
    let provider = FakeProvider::new()
        .then(Reply::tool_call("masking", json!({})))
        .then(Reply::tool_call("meters", json!({"at_bar": 2})))
        .then(Reply::text("Done."));
    agent
        .start(
            &mut c,
            super::tests::request("is anything masking?", provider),
        )
        .unwrap();
    let frames = pump_slow(&mut agent, &mut c);
    assert!(
        frames > 2,
        "the loop returned to the interface between the start and the answer ({frames} frames)"
    );
    assert_eq!(c.assist_analyses_running(), 0);
    agent.shutdown(&mut c);
}

#[test]
fn stopping_a_request_stops_its_analysis() {
    let mut c = song();
    let mut agent = AssistAgent::new(None);
    let provider = FakeProvider::new().then(Reply::tool_call("bounce_report", json!({})));
    agent
        .start(&mut c, super::tests::request("measure it", provider))
        .unwrap();
    // Let the call reach the interface and start its worker, then stop.
    for _ in 0..2_000 {
        agent.poll(&mut c);
        if c.assist_analyses_running() > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    agent.stop(&mut c);
    assert_eq!(c.assist_analyses_running(), 0);
    assert!(!agent.busy());
    agent.shutdown(&mut c);
}

#[test]
fn an_empty_song_is_an_error_the_model_can_read() {
    let mut c = core();
    let t = add_track(&mut c, "Bass");
    add_clip(&mut c, &t, 1, 4, 8, None);
    let mut agent = AssistAgent::new(None);
    let provider = FakeProvider::new()
        .then(Reply::tool_call("chords_from_audio", json!({})))
        .then(Reply::text("There is no audio to read chords from."));
    let handle = provider.handle();
    agent
        .start(
            &mut c,
            super::tests::request("what chords are in the audio?", provider),
        )
        .unwrap();
    pump_slow(&mut agent, &mut c);
    let seen = handle.requests();
    let results = tool_results(&seen[1].messages);
    assert!(results[0].0, "{}", results[0].1);
    assert!(results[0].1.contains("no audio clip"), "{}", results[0].1);
    agent.shutdown(&mut c);
}

#[test]
fn why_is_my_low_end_muddy_reads_the_strip_stats_and_the_reply_cites_them() {
    let mut c = song();
    let before = c.doc().clone();
    let mut agent = AssistAgent::new(None);
    let provider = FakeProvider::new()
        .then(Reply::tool_call("strip_stats", json!({"top": 3})))
        .then(Reply::text(
            "The kick and the bass share the lows: the kick covers the bass there (see its MASK line).",
        ));
    let handle = provider.handle();
    agent
        .start(
            &mut c,
            super::tests::request("why is my low end muddy?", provider),
        )
        .unwrap();
    pump_slow(&mut agent, &mut c);
    assert!(handle.unmet().is_empty());
    let seen = handle.requests();
    assert!(
        seen[0].tools.iter().any(|t| t.name == "strip_stats"),
        "the tool is offered"
    );
    assert!(
        seen[0].system.contains("strip_stats is the one for"),
        "the prompt says when to use it"
    );
    let results = tool_results(&seen[1].messages);
    assert_eq!(results.len(), 1);
    let (is_error, text) = &results[0];
    assert!(!is_error, "{text}");
    assert!(text.starts_with("MIX range=bars 1-2 master: I="), "{text}");
    assert!(text.contains("\nSTRIP t"), "{text}");
    assert!(text.contains("bands(dB rel master): "), "{text}");
    assert!(
        agent.chat().entries.iter().any(
            |e| matches!(e, Entry::Activity(l) if l.iter().any(|x| x == "Read the strip stats"))
        )
    );
    assert_eq!(c.doc(), &before, "an analysis never changes the song");
    agent.shutdown(&mut c);
}
