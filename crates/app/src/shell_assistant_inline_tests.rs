//! Inline requests on a shell: a click on the song goes the same way as a message of the pane (the
//! consent question first, the provider, the send log, the one-at-a-time gate), and its cards keep
//! the anchor. Nothing reaches a network.

use super::assistant_e2e_tests::{anthropic_answer, maker, song};
use super::assistant_tests::{Config, claude, prefs_with_claude};
use super::*;
use crate::assist::agent::Entry;
use crate::assist::{AnchorView, InlineAnchor, InlineAsk, InlinePreset, InlineTarget};
use crate::session::NullBackend;
use atomik_ai::testing::{FakeHttp, FakeProvider, Reply};
use serde_json::json;
use std::sync::Arc;

fn anchor() -> InlineAnchor {
    InlineAnchor {
        view: AnchorView::Arrangement,
        x: 10.0,
        y: 20.0,
    }
}

fn clip_target(s: &Shell<NullBackend>) -> InlineTarget {
    InlineTarget::Clip(s.core().doc().song.tracks[0].lanes[0].clips[0].id)
}

fn run_to_end(s: &mut Shell<NullBackend>) {
    for _ in 0..5_000 {
        s.frame();
        if !s.assistant_agent().busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the request did not end");
}

#[test]
fn without_an_agreement_an_inline_ask_sends_nothing_and_the_question_opens() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    song(&mut s, "Bass");
    s.assistant_mut().apply(prefs_with_claude()).unwrap();
    http.push(anthropic_answer("never sent"));
    let target = clip_target(&s);
    let started = s.assistant_inline(
        &target,
        InlineAsk::Preset(InlinePreset::ExplainThis),
        anchor(),
    );
    assert!(started.is_none());
    assert!(s.consent_dialog().is_some(), "the consent question opens");
    assert!(!s.assistant_agent().busy());
    assert!(!s.assistant_agent().worker_running());
    assert_eq!(http.count(), 0);
}

#[test]
fn an_inline_ask_is_sent_logged_and_answered_like_a_message_of_the_pane() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    song(&mut s, "Bass");
    s.assistant_mut().apply(prefs_with_claude()).unwrap();
    s.assistant_mut().grant(&claude()).unwrap();
    http.push(anthropic_answer("It is a clip of eight notes."));
    let target = clip_target(&s);
    let presets = s.assistant_inline_presets(&target);
    assert!(presets.contains(&InlinePreset::ExplainThis));
    let id = s
        .assistant_inline(
            &target,
            InlineAsk::Preset(InlinePreset::ExplainThis),
            anchor(),
        )
        .expect("the request starts");
    run_to_end(&mut s);
    assert_eq!(http.count(), 1);
    let records = s.assistant().send_log().unwrap().read_all();
    assert_eq!(records.len(), 1, "a record for the request");
    let body = String::from_utf8_lossy(&http.requests()[0].body).into_owned();
    assert!(
        body.contains("INLINE ASK explain_this") && body.contains("clip c1 (bars 1-2, track t1)"),
        "{body}"
    );
    assert!(
        !body.contains("\"name\":\"propose\""),
        "no proposal tool is offered"
    );
    let mark = s.core().assist_inline_context(&id).unwrap();
    assert_eq!(mark.anchor, anchor());
    assert_eq!(
        s.assistant_agent().chat().entries[1],
        Entry::Assistant("It is a clip of eight notes.".into())
    );
}

#[test]
fn a_stand_in_provider_runs_an_inline_request_and_the_gate_lets_one_through_at_a_time() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    song(&mut s, "Bass");
    let script = FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::text("Done."));
    s.assistant_qa_start(maker(script));
    let target = clip_target(&s);
    let first = s.assistant_inline(&target, InlineAsk::Custom("what is this?".into()), anchor());
    assert!(first.is_some());
    // While it runs, another is refused: the same gate as the pane.
    let second = s.assistant_inline(&target, InlineAsk::Custom("and this?".into()), anchor());
    assert!(second.is_none());
    run_to_end(&mut s);
    assert!(!s.assistant_agent().busy());
    // A preset that does not fit the target is refused and starts nothing.
    let none = s.assistant_inline(
        &InlineTarget::Arrangement,
        InlineAsk::Preset(InlinePreset::Tighten),
        anchor(),
    );
    assert!(none.is_none());
}
