//! `session_assist`: the assistant on the headless session with a scripted model. The pane and
//! its cards can be read with `session_texts`; nothing is sent anywhere.

use atomik_mcp::{Args, Paths, Server, ToolOutput};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap()
}

fn call(s: &mut Server, name: &str, args: Value) -> ToolOutput {
    s.call_tool(name, &Args::new(Some(&args)))
}

fn ok(s: &mut Server, name: &str, args: Value) -> Value {
    let r = call(s, name, args);
    assert!(!r.is_error, "{name}: {}", r.first_text());
    r.parsed()
}

fn server() -> Server {
    let mut s = Server::new(Paths::new(repo(), &[]));
    ok(&mut s, "session_open", json!({}));
    s
}

fn script() -> Value {
    json!([
        {"tool_calls": [{"name": "song_summary", "args": {}}]},
        {"tool_calls": [{"name": "propose", "args": {
            "title": "Faster",
            "summary": "A quicker tempo.",
            "items": [{"title": "Tempo", "ops": [{"op": "set_tempo", "bpm": 133}]}]
        }}]},
        {"text": "Preview it first.", "usage": {"input": 1200, "output": 40}}
    ])
}

fn all_texts(s: &mut Server) -> Vec<String> {
    let v = ok(s, "session_texts", json!({}));
    v["texts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["text"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_scripted_request_returns_the_conversation_and_a_card_and_changes_nothing() {
    let mut s = server();
    let before = ok(&mut s, "session_status", json!({}));
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "a faster tempo", "script": script()}),
    );
    let conversation = r["conversation"].as_array().unwrap();
    assert_eq!(conversation[0], json!({"user": "a faster tempo"}));
    assert_eq!(
        conversation[1]["activity"],
        json!(["Read the song", "Drafted a proposal"])
    );
    let cards = r["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0]["id"], "p1");
    assert_eq!(cards[0]["title"], "Faster");
    assert_eq!(cards[0]["destructive"], false);
    assert!(
        cards[0]["diff"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l.as_str().is_some_and(|l| l.contains("133")))
    );
    assert_eq!(r["unused_turns"], 0);
    let after = ok(&mut s, "session_status", json!({}));
    assert_eq!(
        before["can_undo"], after["can_undo"],
        "nothing applies without an accept"
    );
    // The pane shows the conversation and the card.
    let texts = all_texts(&mut s);
    for t in ["a faster tempo", "Faster", "Preview", "Accept", "Reject"] {
        assert!(texts.iter().any(|x| x == t), "{t}: {texts:?}");
    }
}

#[test]
fn a_card_is_previewed_and_accepted_as_one_undo_step() {
    let mut s = server();
    ok(
        &mut s,
        "session_assist",
        json!({"message": "faster", "script": script()}),
    );
    let r = ok(
        &mut s,
        "session_assist",
        json!({"action": "preview", "proposal": "p1"}),
    );
    assert_eq!(r["cards"][0]["previewing"], true);
    let r = ok(
        &mut s,
        "session_assist",
        json!({"action": "accept", "proposal": "p1"}),
    );
    assert_eq!(r["cards"][0]["status"], "Accepted");
    assert_eq!(r["undo_label"], "Assistant: Faster");
    let status = ok(&mut s, "session_status", json!({}));
    assert_eq!(status["can_undo"], true);
}

#[test]
fn a_failed_request_reads_as_its_reason() {
    let mut s = server();
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "hi", "script": [{"error": "auth"}]}),
    );
    let last = r["conversation"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(last, json!({"end": "auth"}));
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "hi", "script": [{"text": "partial", "stop": "max_tokens"}]}),
    );
    assert_eq!(
        r["conversation"].as_array().unwrap().last().unwrap(),
        &json!({"end": "max_tokens"})
    );
    let r = call(
        &mut s,
        "session_assist",
        json!({"message": "hi", "script": [{"error": "nonsense"}]}),
    );
    assert!(r.is_error);
}

#[test]
fn a_scripted_question_uses_the_explain_tools_and_the_pane_shows_the_citation_as_a_link() {
    let mut s = server();
    let r = ok(
        &mut s,
        "session_assist",
        json!({
            "message": "what does help mode do?",
            "script": [
                {"tool_calls": [
                    {"name": "manual_search", "args": {"query": "help mode", "lang": "en"}},
                    {"name": "manual_section", "args": {"anchor": "help-mode"}},
                    {"name": "device_help", "args": {"type_id": "atomik.drum-machine", "query": "pads"}},
                    {"name": "control_help", "args": {"id": "transport.play"}}
                ]},
                {"text": "It explains the control under the pointer. [Manual: Help Mode]"}
            ]
        }),
    );
    let conversation = r["conversation"].as_array().unwrap();
    assert_eq!(
        conversation[1]["activity"],
        json!([
            "Searched the manual",
            "Read the manual",
            "Read the device help",
            "Read the control help"
        ])
    );
    assert_eq!(r["unused_turns"], 0);
    assert_eq!(r["unmet"], json!([]));
    // The pane draws the answer with its citation as a link under it.
    let texts = all_texts(&mut s);
    assert!(texts.iter().any(|t| t == "Manual: Help Mode"), "{texts:?}");
}
