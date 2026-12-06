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
fn a_generator_script_drafts_a_beat_on_a_new_track_and_it_is_accepted_as_one_undo_step() {
    let mut s = server();
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "make a four-bar house beat", "script": [
            {"tool_calls": [{"name": "gen_drums", "args": {"style": "four_on_the_floor", "bars": 4, "fill_every": 4, "seed": 3}}]},
            {"tool_calls": [{"name": "propose", "args": {
                "title": "House beat",
                "summary": "Four bars of four-on-the-floor drums on a new track.",
                "items": [{"title": "A drum track and its notes", "ops": [
                    {"op": "create_instrument", "type_id": "atomik.drum-machine", "name": "AI drums", "ref": "$T"},
                    {"op": "add_note_lane", "track": "$T", "name": "house beat", "ref": "$L"},
                    {"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": 4, "notes": "draft:g1"}]}]
            }}]},
            {"text": "Preview it, then accept."}
        ]}),
    );
    assert_eq!(
        r["conversation"][1]["activity"],
        json!(["Generated drums", "Drafted a proposal"])
    );
    assert_eq!(r["unused_turns"], 0);
    assert_eq!(r["cards"][0]["title"], "House beat");
    let r = ok(
        &mut s,
        "session_assist",
        json!({"action": "accept", "proposal": "p1"}),
    );
    assert_eq!(r["cards"][0]["status"], "Accepted");
    assert_eq!(r["undo_label"], "Assistant: House beat");
}

#[test]
fn a_theory_and_chords_script_runs_through_the_same_tools() {
    let mut s = server();
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "chords in A minor", "script": [
            {"tool_calls": [
                {"name": "theory", "args": {"op": "scale_notes", "root": "A", "scale": "natural_minor"}},
                {"name": "gen_chords", "args": {"key": "A minor", "mood": "melancholy", "seed": 2}}]},
            {"text": "Here is a progression in A minor."}
        ]}),
    );
    assert_eq!(
        r["conversation"][1]["activity"],
        json!(["Looked up theory", "Generated chords"])
    );
    assert_eq!(r["unused_turns"], 0);
}

#[test]
fn an_arp_script_runs_through_the_same_tools() {
    let mut s = server();
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "arpeggiate Am F C G", "script": [
            {"tool_calls": [
                {"name": "gen_arp", "args": {"source": "chords", "chords": ["Am", "F", "C", "G"],
                    "rate": "1/16", "octaves": 2}}]},
            {"text": "Here is an arpeggio over Am F C G."}
        ]}),
    );
    assert_eq!(
        r["conversation"][1]["activity"],
        json!(["Generated an arpeggio"])
    );
    assert_eq!(r["unused_turns"], 0);
}
