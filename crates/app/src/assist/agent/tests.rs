//! The agent loop against a scripted model on a headless app core: the loop, the tool budget,
//! Stop, the limits and how each way of ending reads. The agents run inline (a turn per poll, no
//! thread, no sleeping); the tests of the worker thread itself say so and keep their waits.

use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::{add_clip, add_track, core};
use crate::assist::tools::WallTime;
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeHandle, FakeProvider, Reply, maker_of};
use atomik_ai::{Effort, PriceTable, ProviderError, StopReason, Usage};
use serde_json::json;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

pub fn request(text: &str, provider: FakeProvider) -> StartRequest {
    StartRequest {
        text: text.to_owned(),
        maker: maker_of(provider),
        model: "fake-model".into(),
        effort: Effort::Medium,
        prices: PriceTable::builtin(),
        include_selection: true,
        time_range: None,
        created: "2026-12-05T10:00:00Z".into(),
        language: "en".into(),
        attachment: None,
        inline: None,
        local: false,
    }
}

/// Polls an inline agent until the request ends: a turn per poll, so it is a handful of polls.
pub fn pump(agent: &mut AssistAgent, core: &mut AppCore<RecordingSink>) {
    for _ in 0..5_000 {
        agent.poll(core);
        if !agent.busy() {
            return;
        }
    }
    panic!("the request did not end");
}

/// Polls until the request ends, waiting between polls for a worker thread (the agent's own, or
/// the one of a measurement). The bound only ends a request that hangs: a measurement renders, and
/// the coverage run renders many times slower than a plain build.
pub fn pump_waiting(agent: &mut AssistAgent, core: &mut AppCore<RecordingSink>) {
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_secs(300) {
        agent.poll(core);
        if !agent.busy() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the request did not end");
}

fn song() -> AppCore<RecordingSink> {
    let mut c = core();
    let t = add_track(&mut c, "Bass");
    add_clip(&mut c, &t, 1, 4, 8, Some("Riff"));
    c
}

fn kinds(agent: &AssistAgent) -> Vec<&'static str> {
    agent
        .chat()
        .entries
        .iter()
        .map(|e| match e {
            Entry::User(_) => "user",
            Entry::Assistant(_) => "assistant",
            Entry::Activity(_) => "activity",
            Entry::Card { .. } => "card",
            Entry::Cost { .. } => "cost",
            Entry::End(_) => "end",
        })
        .collect()
}

fn propose_args() -> serde_json::Value {
    json!({
        "title": "A faster tempo",
        "summary": "Sets 120 bpm.",
        "items": [{"title": "Tempo", "ops": [{"op": "set_tempo", "bpm": 120.0}]}]
    })
}

#[test]
fn a_plain_answer_streams_into_the_conversation() {
    // On the worker thread: it starts with the first request and ends with the assistant.
    let mut c = song();
    let mut agent = AssistAgent::new(None);
    assert!(
        !agent.worker_running(),
        "no worker before the first request"
    );
    let provider = FakeProvider::new().then(
        Reply::text("A bass line is a good start.").with_usage(Usage {
            input_tokens: 900,
            output_tokens: 12,
            ..Usage::default()
        }),
    );
    agent
        .start(&mut c, request("what next?", provider))
        .unwrap();
    assert!(agent.worker_running());
    pump_waiting(&mut agent, &mut c);
    assert_eq!(kinds(&agent), ["user", "assistant", "cost"]);
    assert_eq!(
        agent.chat().entries[1],
        Entry::Assistant("A bass line is a good start.".into())
    );
    // The model's side of the conversation: the user turn (summary + words) and its answer.
    assert_eq!(agent.chat().messages.len(), 2);
    assert!(c.assist_run().is_none(), "the request is over");
    agent.shutdown(&mut c);
    assert!(!agent.worker_running());
}

#[test]
fn the_loop_reads_then_drafts_and_the_song_does_not_change() {
    let mut c = song();
    let before = c.document().revision();
    let mut agent = AssistAgent::inline(None);
    let provider = FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::tool_call("propose", propose_args()))
        .then(Reply::text("I drafted it: preview it first."));
    let handle: FakeHandle = provider.handle();
    agent
        .start(&mut c, request("make it faster", provider))
        .unwrap();
    pump(&mut agent, &mut c);
    assert_eq!(kinds(&agent), ["user", "activity", "card", "assistant"]);
    assert_eq!(
        agent.chat().entries[1],
        Entry::Activity(vec!["Read the song".into(), "Drafted a proposal".into()])
    );
    assert_eq!(c.assist().proposals().len(), 1);
    assert_eq!(
        c.document().revision(),
        before,
        "nothing applies without accept"
    );
    // The model was offered the tools and the summary came in the user turn, not the system prompt.
    let seen = handle.requests();
    assert_eq!(seen.len(), 3);
    assert!(seen[0].tools.iter().any(|t| t.name == "propose"));
    assert!(!seen[0].system.contains("SONG tempo"));
    assert!(seen[0].messages[0].text().contains("SONG tempo"));
    assert!(handle.unmet().is_empty());
    agent.shutdown(&mut c);
}

#[test]
fn a_tool_error_goes_back_to_the_model_and_the_loop_goes_on() {
    let mut c = song();
    let mut agent = AssistAgent::inline(None);
    let provider = FakeProvider::new()
        .then(Reply::tool_call("no_such_tool", json!({})))
        .then(Reply::text("Sorry, let me answer directly."));
    let handle = provider.handle();
    agent.start(&mut c, request("hi", provider)).unwrap();
    pump(&mut agent, &mut c);
    let seen = handle.requests();
    let last = seen[1].messages.last().unwrap();
    assert!(matches!(
        &last.parts[0],
        atomik_ai::Part::ToolResult { is_error: true, content, .. } if content.contains("no tool")
    ));
    assert_eq!(kinds(&agent).last(), Some(&"assistant"));
    agent.shutdown(&mut c);
}

#[test]
fn one_call_runs_each_frame_when_the_budget_is_spent() {
    let mut c = song();
    let mut agent = AssistAgent::inline(None);
    let provider = FakeProvider::new()
        .then(
            Reply::tool_call("selection", json!({}))
                .and_tool_call("selection", json!({}))
                .and_tool_call("selection", json!({})),
        )
        .then(Reply::text("done"));
    agent.start(&mut c, request("go", provider)).unwrap();
    // With no budget at all, each poll still runs exactly one call: the first poll runs the turn
    // and the first call.
    agent.poll_with_budget(&mut c, 0);
    assert_eq!(
        c.assist_run().map_or(0, |r| r.calls()),
        1,
        "one call in the first frame"
    );
    agent.poll_with_budget(&mut c, 0);
    assert_eq!(c.assist_run().map_or(0, |r| r.calls()), 2);
    agent.poll_with_budget(&mut c, 0);
    assert_eq!(c.assist_run().map_or(0, |r| r.calls()), 3);
    for _ in 0..10 {
        agent.poll_with_budget(&mut c, 0);
        if !agent.busy() {
            break;
        }
    }
    assert!(!agent.busy());
    agent.shutdown(&mut c);
}

#[test]
fn a_request_to_a_model_on_this_computer_has_no_wall_time_limit() {
    let mut c = song();
    let mut limits = c.assist_limits().clone();
    limits.wall_ms = 0;
    c.set_assist_limits(limits);
    // A provider elsewhere keeps the limit.
    let mut agent = AssistAgent::inline(None);
    let provider = FakeProvider::new().then(Reply::text("done"));
    agent.start(&mut c, request("hello", provider)).unwrap();
    assert_eq!(
        c.assist_run().map(|r| r.budget.wall()),
        Some(WallTime::Limited(0))
    );
    pump(&mut agent, &mut c);
    agent.shutdown(&mut c);
    // One on this computer is watched, not timed: a tool call long after the limit still runs.
    let mut agent = AssistAgent::inline(None);
    let provider = FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::text("done"));
    let mut req = request("hello", provider);
    req.local = true;
    agent.start(&mut c, req).unwrap();
    assert_eq!(
        c.assist_run().map(|r| r.budget.wall()),
        Some(WallTime::Untimed)
    );
    pump(&mut agent, &mut c);
    assert!(
        !matches!(
            agent.chat().entries.last(),
            Some(Entry::End(EndKind::Limit(_)))
        ),
        "{:?}",
        agent.chat().entries.last()
    );
    let results: Vec<String> = agent
        .chat()
        .messages
        .iter()
        .flat_map(|m| m.parts.iter())
        .filter_map(|p| match p {
            atomik_ai::Part::ToolResult { content, .. } => Some(format!("{content:?}")),
            _ => None,
        })
        .collect();
    assert!(!results.is_empty());
    assert!(
        results.iter().all(|r| !r.contains("time limit")),
        "{results:?}"
    );
    agent.shutdown(&mut c);
}

#[test]
fn a_runaway_model_is_ended_at_the_limit() {
    let mut c = song();
    let mut limits = c.assist_limits().clone();
    limits.tool_calls = 2;
    c.set_assist_limits(limits);
    let mut agent = AssistAgent::inline(None);
    let mut provider = FakeProvider::new();
    for _ in 0..12 {
        provider = provider.then(Reply::tool_call("song_summary", json!({})));
    }
    agent
        .start(&mut c, request("loop forever", provider))
        .unwrap();
    pump(&mut agent, &mut c);
    assert!(matches!(
        agent.chat().entries.last(),
        Some(Entry::End(EndKind::Limit(why))) if why.contains("tool calls")
    ));
    // The conversation stays valid: no call without its result.
    let m = &agent.chat().messages;
    let calls: usize = m.iter().map(|m| m.tool_calls().count()).sum();
    let results: usize = m
        .iter()
        .flat_map(|m| m.parts.iter())
        .filter(|p| matches!(p, atomik_ai::Part::ToolResult { .. }))
        .count();
    assert_eq!(calls, results);
    assert!(c.assist_run().is_none());
    agent.shutdown(&mut c);
}

#[test]
fn stop_ends_the_request_at_once_and_a_new_one_can_start() {
    // On the worker thread: the stopped request answers later, and a new one starts at once.
    let mut c = song();
    let mut agent = AssistAgent::new(None);
    let provider = FakeProvider::new().then(Reply::text("a very long answer ").and_text("more"));
    // The worker waits to make its provider until Stop is pressed, so the answer cannot be
    // finished before it (on a fast machine it was, and the history then held it).
    let (release, wait) = mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    let inner = maker_of(provider);
    let gated: ProviderMaker = Arc::new(move || {
        if let Ok(w) = wait.lock() {
            let _ = w.recv();
        }
        inner()
    });
    let mut req = request("talk", FakeProvider::new());
    req.maker = gated;
    agent.start(&mut c, req).unwrap();
    agent.stop(&mut c);
    let _ = release.send(());
    assert!(!agent.busy());
    assert!(c.assist_run().is_none(), "the gate is open again");
    assert_eq!(
        agent.chat().entries.last(),
        Some(&Entry::End(EndKind::Stopped))
    );
    // What the model had not finished is not kept; the user's turn is.
    assert_eq!(agent.chat().messages.len(), 1);
    // The next request runs; what the stopped one still says is ignored.
    let again = FakeProvider::new().then(Reply::text("hello"));
    agent.start(&mut c, request("again", again)).unwrap();
    pump_waiting(&mut agent, &mut c);
    assert!(
        agent
            .chat()
            .entries
            .iter()
            .any(|e| *e == Entry::Assistant("hello".into()))
    );
    agent.shutdown(&mut c);
}

#[test]
fn stop_shows_stopped_at_once_and_keeps_the_rounds_that_finished() {
    let mut c = song();
    let mut agent = AssistAgent::inline(None);
    let provider = FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::tool_call("selection", json!({})))
        .then(Reply::text("never said"));
    agent
        .start(&mut c, request("look around", provider))
        .unwrap();
    // Two turns, each with its call run.
    agent.poll(&mut c);
    agent.poll(&mut c);
    assert!(agent.busy());
    assert_eq!(c.assist_run().map_or(0, |r| r.calls()), 2);
    agent.stop(&mut c);
    assert!(!agent.busy());
    assert!(c.assist_run().is_none(), "the gate is open again");
    assert_eq!(
        agent.chat().entries.last(),
        Some(&Entry::End(EndKind::Stopped))
    );
    let stopped = agent
        .chat()
        .entries
        .iter()
        .filter(|e| **e == Entry::End(EndKind::Stopped))
        .count();
    assert_eq!(stopped, 1, "Stopped is written once");
    // The user's turn and both finished rounds (call + result): not only the user's turn.
    let m = &agent.chat().messages;
    assert_eq!(m.len(), 5, "{m:?}");
    let calls: usize = m.iter().map(|m| m.tool_calls().count()).sum();
    let results = m
        .iter()
        .flat_map(|m| m.parts.iter())
        .filter(|p| matches!(p, atomik_ai::Part::ToolResult { .. }))
        .count();
    assert_eq!((calls, results), (2, 2));
    // Nothing more comes of the stopped request.
    agent.poll(&mut c);
    assert_eq!(agent.chat().messages.len(), 5);
    assert_eq!(
        agent
            .chat()
            .entries
            .iter()
            .filter(|e| matches!(e, Entry::End(_)))
            .count(),
        1
    );
    // The next request starts from that history.
    let again = FakeProvider::new().then(Reply::text("hello"));
    let handle = again.handle();
    agent.start(&mut c, request("again", again)).unwrap();
    pump(&mut agent, &mut c);
    assert_eq!(handle.requests()[0].messages.len(), 6);
}

#[test]
fn the_history_falls_back_to_the_users_turn_when_the_driver_never_answers() {
    // The worker is busy making its provider when Stop is pressed, so it says nothing for now.
    let mut c = song();
    let mut agent = AssistAgent::new(None);
    let (release, wait) = mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    let slow: ProviderMaker = Arc::new(move || {
        if let Ok(w) = wait.lock() {
            let _ = w.recv();
        }
        Err("too late".to_owned())
    });
    let mut req = request("hello", FakeProvider::new());
    req.maker = slow;
    agent.start(&mut c, req).unwrap();
    agent.stop(&mut c);
    assert!(!agent.busy());
    assert_eq!(
        agent.chat().messages.len(),
        1,
        "what was there plus the user's turn"
    );
    // A request started now is not confused by the one that ends later.
    let again = FakeProvider::new().then(Reply::text("hello"));
    agent.start(&mut c, request("again", again)).unwrap();
    let _ = release.send(());
    pump_waiting(&mut agent, &mut c);
    assert_eq!(
        agent.chat().entries.last(),
        Some(&Entry::Assistant("hello".into()))
    );
    // The first request's user turn (kept) and the second's turn and answer.
    assert_eq!(agent.chat().messages.len(), 3);
    let ends: Vec<_> = agent
        .chat()
        .entries
        .iter()
        .filter(|e| matches!(e, Entry::End(_)))
        .collect();
    assert_eq!(ends, [&Entry::End(EndKind::Stopped)]);
    agent.shutdown(&mut c);
}

#[test]
fn each_way_of_failing_reads_plainly() {
    let cases: Vec<(Reply, EndKind)> = vec![
        (
            Reply::error(ProviderError::Auth("401".into())),
            EndKind::Auth,
        ),
        (
            Reply::error(ProviderError::RateLimit {
                retry_after: Some(Duration::from_secs(17)),
                message: "slow down".into(),
            }),
            EndKind::RateLimit(Some(17)),
        ),
        (
            Reply::error(ProviderError::Network("no route".into())),
            EndKind::Offline,
        ),
        (
            Reply::text("I cannot help with that.").with_stop(StopReason::Refusal),
            EndKind::Refusal,
        ),
        (
            Reply::text("and then").with_stop(StopReason::MaxTokens),
            EndKind::MaxTokens,
        ),
    ];
    for (reply, expected) in cases {
        let mut c = song();
        let mut agent = AssistAgent::inline(None);
        agent
            .start(&mut c, request("x", FakeProvider::new().then(reply)))
            .unwrap();
        pump(&mut agent, &mut c);
        assert_eq!(
            agent.chat().entries.last(),
            Some(&Entry::End(expected.clone())),
            "{expected:?}"
        );
        assert!(c.assist_run().is_none());
        agent.shutdown(&mut c);
    }
}

#[test]
fn six_requests_a_minute_and_one_at_a_time() {
    let mut c = song();
    let mut agent = AssistAgent::inline(None);
    agent.set_clock(AssistClock::fixed(1_000));
    for i in 0..6 {
        let p = FakeProvider::new().then(Reply::text("ok"));
        agent.start(&mut c, request(&format!("q{i}"), p)).unwrap();
        pump(&mut agent, &mut c);
    }
    let p = FakeProvider::new().then(Reply::text("no"));
    let err = agent.start(&mut c, request("q7", p)).unwrap_err();
    assert!(err.contains("6 requests a minute"), "{err}");
    agent.shutdown(&mut c);
}

#[test]
fn a_second_request_while_one_runs_is_refused() {
    let mut c = song();
    let mut agent = AssistAgent::inline(None);
    let p = FakeProvider::new().then(Reply::text("ok"));
    agent.start(&mut c, request("one", p)).unwrap();
    let q = FakeProvider::new().then(Reply::text("ok"));
    assert!(agent.start(&mut c, request("two", q)).is_err());
    pump(&mut agent, &mut c);
    agent.shutdown(&mut c);
}

#[test]
fn the_conversation_is_kept_per_project_and_cleared_on_request() {
    let dir = std::env::temp_dir().join(format!("atomik-agent-hist-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut c = song();
    let mut agent = AssistAgent::inline(Some(dir.clone()));
    let project = std::path::PathBuf::from("C:/songs/one.atomik");
    agent.set_project(&mut c, Some(project.clone()));
    let p = FakeProvider::new().then(Reply::text("remember me"));
    agent.start(&mut c, request("hello", p)).unwrap();
    pump(&mut agent, &mut c);
    // Another project, then back.
    agent.set_project(&mut c, Some("C:/songs/two.atomik".into()));
    assert!(agent.chat().is_empty());
    agent.set_project(&mut c, Some(project));
    assert!(
        agent
            .chat()
            .entries
            .contains(&Entry::Assistant("remember me".into()))
    );
    agent.clear_history(&mut c);
    assert!(agent.chat().is_empty());
    agent.set_project(&mut c, None);
    agent.set_project(&mut c, Some("C:/songs/one.atomik".into()));
    assert!(agent.chat().is_empty(), "the saved copy is gone too");
    agent.shutdown(&mut c);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn keeping_none_writes_nothing() {
    let dir = std::env::temp_dir().join(format!("atomik-agent-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut c = song();
    let mut agent = AssistAgent::inline(Some(dir.clone()));
    agent.set_keep_history(false);
    agent.set_project(&mut c, Some("C:/songs/one.atomik".into()));
    let p = FakeProvider::new().then(Reply::text("x"));
    agent.start(&mut c, request("hello", p)).unwrap();
    pump(&mut agent, &mut c);
    assert!(!dir.exists() || std::fs::read_dir(&dir).unwrap().next().is_none());
    agent.shutdown(&mut c);
    let _ = std::fs::remove_dir_all(dir);
}
