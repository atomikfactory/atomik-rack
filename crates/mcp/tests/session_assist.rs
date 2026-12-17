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

/// The ops that put a draft on a new `AI:` lane of a new instrument track.
fn place_draft(draft: &str, bars: u32, name: &str) -> Value {
    json!([
        {"op": "create_instrument", "type_id": "atomik.poly-synth", "name": format!("AI: {name}"), "ref": "$T"},
        {"op": "add_note_lane", "track": "$T", "name": format!("AI: {name}"), "ref": "$L"},
        {"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": bars, "notes": draft,
         "name": format!("AI: {name}")}
    ])
}

fn accept_and_undo_once(s: &mut Server, title: &str) {
    let r = ok(
        s,
        "session_assist",
        json!({"action": "accept", "proposal": "p1"}),
    );
    assert_eq!(r["cards"][0]["status"], "Accepted");
    assert_eq!(r["undo_label"], format!("Assistant: {title}"));
    ok(s, "session_command", json!({"id": "edit.undo"}));
    let status = ok(s, "session_status", json!({}));
    assert_eq!(status["can_undo"], false, "one undo step took it all back");
}

#[test]
fn a_walking_bass_under_the_chords_is_drafted_proposed_accepted_and_undone_in_one_step() {
    let mut s = server();
    let script = json!([
        {"tool_calls": [{"name": "gen_bassline", "args": {
            "chords": [
                {"bar": 1, "symbol": "Am", "beats": 8}, {"bar": 3, "symbol": "F", "beats": 8},
                {"bar": 5, "symbol": "C", "beats": 8}, {"bar": 7, "symbol": "G", "beats": 8}],
            "pattern": "walking", "seed": 2}}]},
        {"tool_calls": [{"name": "propose", "args": {
            "title": "Walking bass",
            "summary": "A walking bass under the four chords.",
            "items": [{"title": "Bass line", "ops": place_draft("draft:g1", 8, "Bass")}]}}]},
        {"text": "Preview it, then accept."}
    ]);
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "a walking bass under the chords", "script": script}),
    );
    assert_eq!(
        r["conversation"][1]["activity"],
        json!(["Generated a bassline", "Drafted a proposal"])
    );
    assert_eq!(r["unmet"], json!([]));
    let cards = r["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0]["title"], "Walking bass");
    let diff = cards[0]["diff"].to_string();
    assert!(diff.contains("AI: Bass"), "{diff}");
    // Drafting changed nothing.
    let status = ok(&mut s, "session_status", json!({}));
    assert_eq!(status["can_undo"], false);
    accept_and_undo_once(&mut s, "Walking bass");
}

#[test]
fn a_rising_melody_over_bars_nine_to_sixteen_is_drafted_and_accepted_in_one_step() {
    let mut s = server();
    let script = json!([
        {"tool_calls": [{"name": "gen_melody", "args": {
            "scale": {"root": "A", "type": "natural_minor"},
            "contour": "rising", "from_bar": 9, "to_bar": 16, "seed": 5}}]},
        {"tool_calls": [{"name": "propose", "args": {
            "title": "Rising melody",
            "items": [{"title": "Melody", "ops": place_draft("draft:g1", 8, "Melody")}]}}]},
        {"text": "Here is a rising melody."}
    ]);
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "a rising melody over bars 9-16", "script": script}),
    );
    assert_eq!(
        r["conversation"][1]["activity"],
        json!(["Generated a melody", "Drafted a proposal"])
    );
    assert_eq!(r["unmet"], json!([]));
    assert_eq!(r["cards"][0]["title"], "Rising melody");
    accept_and_undo_once(&mut s, "Rising melody");
}

#[test]
fn a_generator_that_is_given_nothing_to_follow_says_so_to_the_model() {
    let mut s = server();
    let script = json!([
        {"tool_calls": [{"name": "gen_bassline", "args": {}}]},
        {"text": "There are no chords yet."}
    ]);
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "a bass", "script": script}),
    );
    assert_eq!(r["cards"], json!([]));
    assert_eq!(r["unmet"], json!([]));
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

fn track_count(s: &mut Server) -> usize {
    let status = ok(s, "session_status", json!({}));
    status["document"]["song"]["tracks"]
        .as_array()
        .unwrap()
        .len()
}

#[test]
fn a_beat_from_one_sentence_is_one_card_with_parts_a_partial_accept_and_one_undo_step() {
    let mut s = server();
    let chords = json!([
        {"bar": 1, "symbol": "Am", "beats": 4}, {"bar": 2, "symbol": "F", "beats": 4},
        {"bar": 3, "symbol": "C", "beats": 4}, {"bar": 4, "symbol": "G", "beats": 4}
    ]);
    let message = "a 92 bpm boom-bap beat in A minor: drums, bass, chords, a reverb bus";
    let script = json!([
            {"tool_calls": [{"name": "song_summary", "args": {}}]},
            {"tool_calls": [{"name": "gen_drums", "args": {"style": "broken_beat", "bars": 4, "swing": 30, "seed": 92}}]},
            {"tool_calls": [{"name": "gen_chords", "args": {"key": "A minor", "slots": 4, "beats_per_chord": 4,
                "locked": ["Am", "F", "C", "G"]}}]},
            {"tool_calls": [{"name": "gen_bassline", "args": {"chords": chords, "pattern": "root-fifth",
                "from_bar": 1, "to_bar": 4, "seed": 5}}]},
            {"tool_calls": [{"name": "propose", "args": {
                "title": "Boom-bap beat",
                "summary": "Drums, a chord pad and a bass on new tracks, the chords on the chord lane and a reverb the pad and drums send to.",
                "items": [
                    {"title": "92 bpm in A minor", "ops": [
                        {"op": "set_tempo", "bpm": 92},
                        {"op": "set_key", "root": "A", "scale": "natural_minor"}]},
                    {"title": "Chords on the chord lane", "ops": [
                        {"op": "write_chords", "chords": chords, "mode": "merge"}]},
                    {"title": "Drums", "ops": [
                        {"op": "create_instrument", "type_id": "atomik.drum-machine", "name": "AI drums", "ref": "$D"},
                        {"op": "add_note_lane", "track": "$D", "name": "boom-bap", "ref": "$DL"},
                        {"op": "add_clip", "lane": "$DL", "start_bar": 1, "bars": 4, "notes": "draft:g1"}]},
                    {"title": "Chord pad", "ops": [
                        {"op": "create_instrument", "type_id": "atomik.poly-synth", "name": "AI chords", "ref": "$C"},
                        {"op": "add_note_lane", "track": "$C", "name": "chords", "ref": "$CL"},
                        {"op": "add_clip", "lane": "$CL", "start_bar": 1, "bars": 4, "notes": "draft:g2"}]},
                    {"title": "Bass", "depends_on": ["i2"], "ops": [
                        {"op": "create_instrument", "type_id": "atomik.mono-bass", "name": "AI bass", "ref": "$B"},
                        {"op": "add_note_lane", "track": "$B", "name": "bass", "ref": "$BL"},
                        {"op": "add_clip", "lane": "$BL", "start_bar": 1, "bars": 4, "notes": "draft:g3"}]},
                    {"title": "A reverb on a send return", "depends_on": ["i3"], "ops": [
                        {"op": "add_return", "type_id": "atomik.space-reverb", "name": "Room", "ref": "$R"}]},
                    {"title": "The pad and the drums send to the reverb", "depends_on": ["i3", "i4", "i6"], "ops": [
                        {"op": "set_mix", "track": "$C", "send": {"to": "$R", "level_db": -10}},
                        {"op": "set_mix", "track": "$D", "send": {"to": "$R", "level_db": -18}}]}
                ]
            }}]},
            {"text": "One card with seven parts: preview it, then accept it or uncheck what you do not want."}
    ]);
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": message, "script": script.clone()}),
    );
    assert_eq!(
        r["conversation"][1]["activity"],
        json!([
            "Read the song",
            "Generated drums",
            "Generated chords",
            "Generated a bassline",
            "Drafted a proposal"
        ])
    );
    assert_eq!(r["unused_turns"], 0);
    assert_eq!(r["unmet"], json!([]));
    assert_eq!(
        r["cards"].as_array().unwrap().len(),
        1,
        "one card, not one per part"
    );
    let items = r["cards"][0]["items"].as_array().unwrap();
    assert_eq!(items.len(), 7);
    assert!(
        items
            .iter()
            .all(|i| i["checked"] == true && i["destructive"] == false)
    );
    // Nothing changed before the accept.
    let tracks = track_count(&mut s);
    // The pane shows the card and its parts.
    let texts = all_texts(&mut s);
    for t in [
        "Boom-bap beat",
        "Chord pad",
        "Preview",
        "Accept",
        "What changes",
    ] {
        assert!(texts.iter().any(|x| x == t), "{t}: {texts:?}");
    }
    // Accepting only the sends brings what they need (drums, pad, reverb) and nothing else.
    let r = ok(
        &mut s,
        "session_assist",
        json!({"action": "accept", "proposal": "p1", "items": ["i7"]}),
    );
    assert_eq!(r["undo_label"], "Assistant: Boom-bap beat");
    assert_eq!(track_count(&mut s), tracks + 2, "drums and pad, no bass");
    ok(&mut s, "session_command", json!({"id": "edit.undo"}));
    assert_eq!(track_count(&mut s), tracks, "one undo step");
    // The same request again, and the whole card of it.
    ok(
        &mut s,
        "session_assist",
        json!({"message": message, "script": script}),
    );
    ok(
        &mut s,
        "session_assist",
        json!({"action": "accept", "proposal": "p2"}),
    );
    assert_eq!(track_count(&mut s), tracks + 3);
    ok(&mut s, "session_command", json!({"id": "edit.undo"}));
    assert_eq!(
        track_count(&mut s),
        tracks,
        "one undo step puts it all back"
    );
}

mod library {
    //! The library for the assistant on the session: a patch and a clip saved to the session's
    //! library folder are found by `library_items`, placed by `load_library_item`, accepted as one
    //! undo step, and no path shows in the conversation.

    use super::*;
    use atomik_model::{
        Clip, ClipContent, ClipId, Command, DeviceKey, Document, Note, SongCommand, empty_doc,
        save_project,
    };
    use atomik_render::default_registry;

    const BAR: i64 = 61_440;

    fn fresh(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("mcp-session-assist-library")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A project with a synth `lead` with a track and a one-bar clip of two notes.
    fn project(dir: &Path) -> String {
        let r = default_registry();
        let mut d = Document::new(empty_doc());
        let lead = DeviceKey("lead".to_owned());
        d.apply(
            Command::AddDevice {
                index: 0,
                type_id: "atomik.poly-synth".to_owned(),
                key: Some(lead.clone()),
            },
            &r,
        )
        .unwrap();
        d.apply(
            Command::Song(SongCommand::AddTrack {
                device: lead.clone(),
            }),
            &r,
        )
        .unwrap();
        d.apply(
            Command::Song(SongCommand::AddClip {
                device: lead,
                lane: 0,
                clip: Clip {
                    id: ClipId(0),
                    start: 0,
                    length: BAR,
                    offset: 0,
                    loop_length: None,
                    muted: false,
                    scale: None,
                    param_lanes: Vec::new(),
                    midi: Default::default(),
                    groove: None,
                    follow_song_key: true,
                    pattern_offset: 0,
                    controllers: Vec::new(),
                    name: None,
                    color: None,
                    grid: None,
                    content: ClipContent::Notes(
                        vec![
                            Note::new(0, 3_840, 36, 0.8),
                            Note::new(2 * 15_360, 3_840, 36, 0.8),
                        ]
                        .into(),
                    ),
                },
            }),
            &r,
        )
        .unwrap();
        let path = dir.join("Song.atomik");
        std::fs::write(&path, save_project(d.doc())).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn tracks(s: &mut Server) -> usize {
        let status = ok(s, "session_status", json!({}));
        status["document"]["song"]["tracks"]
            .as_array()
            .unwrap()
            .len()
    }

    #[test]
    fn a_scripted_request_places_a_library_patch_and_clip_in_one_undo_step() {
        let dir = fresh("place");
        let file = project(&dir);
        let lib = dir.join("Library");
        let mut s = Server::new(Paths::new(
            repo(),
            &[PathBuf::from(env!("CARGO_TARGET_TMPDIR"))],
        ));
        ok(
            &mut s,
            "session_open",
            json!({"path": file, "library": lib.to_string_lossy(), "factory": false}),
        );
        ok(
            &mut s,
            "session_library",
            json!({"action": "save_selection", "devices": ["lead"]}),
        );
        ok(
            &mut s,
            "session_library",
            json!({"action": "save_clip", "clip": 1}),
        );
        let before = tracks(&mut s);
        // One step of the pane first, so it follows the opened project before a request starts.
        ok(&mut s, "session_assist", json!({}));
        let r = ok(
            &mut s,
            "session_assist",
            json!({"message": "a pad on a new track and the kick pattern on it", "script": [
                {"tool_calls": [{"name": "library_items", "args": {}}]},
                {"tool_calls": [{"name": "propose", "args": {
                    "title": "Pad and pattern",
                    "summary": "The saved patch on a new track and the saved clip on a lane of it.",
                    "items": [
                        {"title": "Pad", "ops": [
                            {"op": "load_library_item", "item": "lib1", "name": "Pad", "ref": "$P"}]},
                        {"title": "Pattern", "depends_on": ["i1"], "ops": [
                            {"op": "add_note_lane", "track": "$P", "name": "pattern", "ref": "$L"},
                            {"op": "load_library_item", "item": "lib2", "lane": "$L", "start_bar": 3}]}
                    ]}}]},
                {"text": "Preview it, then accept."}
            ]}),
        );
        assert_eq!(
            r["conversation"][1]["activity"],
            json!(["Looked in the library", "Drafted a proposal"])
        );
        assert_eq!(r["unused_turns"], 0);
        assert_eq!(r["cards"][0]["destructive"], false);
        // No path anywhere in what the session reports.
        let shown = r.to_string();
        let lib_text = lib.to_string_lossy().replace('\\', "/");
        assert!(!shown.replace("\\\\", "/").contains(&lib_text), "{shown}");
        assert!(!shown.contains(".atomikpatch") && !shown.contains(".atomikclip"));
        assert_eq!(tracks(&mut s), before, "nothing before the accept");
        let r = ok(
            &mut s,
            "session_assist",
            json!({"action": "accept", "proposal": "p1"}),
        );
        assert_eq!(r["cards"][0]["status"], "Accepted");
        assert_eq!(r["undo_label"], "Assistant: Pad and pattern");
        assert_eq!(tracks(&mut s), before + 1);
        ok(&mut s, "session_command", json!({"id": "edit.undo"}));
        assert_eq!(tracks(&mut s), before, "one undo step");
    }
}

#[test]
fn a_measured_proposal_shows_its_numbers_on_the_card_and_the_song_is_not_changed() {
    let mut s = server();
    ok(
        &mut s,
        "session_assist",
        json!({"message": "a bass", "script": [
            {"tool_calls": [{"name": "propose", "args": {
                "title": "A bass",
                "summary": "One held note.",
                "items": [{"title": "Bass track", "ops": [
                    {"op": "create_instrument", "type_id": "atomik.poly-synth", "name": "Bass", "ref": "$T"},
                    {"op": "add_note_lane", "track": "$T", "name": "AI: bass", "ref": "$L"},
                    {"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": 2,
                     "notes": [{"start": 0, "len": 8, "key": "A2", "vel": 100}]}]}]
            }}]},
            {"text": "Accept it."}
        ]}),
    );
    ok(
        &mut s,
        "session_assist",
        json!({"action": "accept", "proposal": "p1"}),
    );
    let tracks_before = track_count(&mut s);
    let status_before = ok(&mut s, "session_status", json!({}));
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "make the bass quieter and show me the difference", "script": [
            {"tool_calls": [{"name": "propose", "args": {
                "title": "Bass down 6 dB",
                "summary": "The fader to -6 dB.",
                "items": [{"title": "Fader", "ops": [{"op": "set_mix", "track": "t1", "fader_db": -6}]}]
            }}]},
            {"tool_calls": [{"name": "measure_proposal", "args": {"id": "p2", "range": {"from_bar": 1, "to_bar": 2}}}]},
            {"text": "About 6 dB quieter, as measured."}
        ]}),
    );
    assert_eq!(r["unused_turns"], 0);
    let activity: Vec<&str> = r["conversation"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["activity"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        activity.ends_with(&["Drafted a proposal", "Measured a proposal"]),
        "{activity:?}"
    );
    let card = &r["cards"][1];
    assert_eq!(card["id"], "p2");
    let lines: Vec<&str> = card["measured"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(lines[0], "bars 1-2");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("master ") && l.ends_with(" LUFS")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("level t1 ")),
        "{lines:?}"
    );
    // The pane draws them under the card.
    let texts = all_texts(&mut s);
    assert!(texts.iter().any(|x| x == "Measured"), "{texts:?}");
    // Measuring rendered copies: the song is as it was.
    assert_eq!(track_count(&mut s), tracks_before);
    let status_after = ok(&mut s, "session_status", json!({}));
    assert_eq!(status_before["can_undo"], status_after["can_undo"]);
}

/// A kick, a bass and a pad, each one held note over two bars, so the mix has tracks that cover
/// each other.
fn muddy_setup() -> Value {
    let track = |name: &str, r: &str, key: &str| {
        let mut ops = vec![
            json!({"op": "create_instrument", "type_id": "atomik.poly-synth", "name": name, "ref": r}),
            json!({"op": "set_param", "device": r, "param": "osc1.wave", "value": 0}),
            json!({"op": "set_param", "device": r, "param": "env.amp.attack", "value": 5}),
            json!({"op": "set_param", "device": r, "param": "env.amp.sustain", "value": 1}),
            json!({"op": "add_note_lane", "track": r, "name": "notes", "ref": format!("{r}L")}),
        ];
        ops.push(
            json!({"op": "add_clip", "lane": format!("{r}L"), "start_bar": 1, "bars": 2,
            "notes": [{"start": 0, "len": 8, "key": key, "vel": 100}]}),
        );
        ops
    };
    let mut ops = track("Kick", "$K", "C2");
    ops.extend(track("Bass", "$B", "D1"));
    ops.extend(track("Pad", "$P", "E3"));
    json!([{"tool_calls": [{"name": "propose", "args": {
        "title": "Three held notes", "summary": "A kick, a bass and a pad.",
        "items": [{"title": "Tracks", "ops": ops}]}}]},
        {"text": "Accept it."}])
}

#[test]
fn a_muddy_mix_gets_analysed_cut_and_measured_and_the_card_shows_the_masking_numbers() {
    let mut s = server();
    ok(
        &mut s,
        "session_assist",
        json!({"message": "three tracks", "script": muddy_setup()}),
    );
    ok(
        &mut s,
        "session_assist",
        json!({"action": "accept", "proposal": "p1"}),
    );
    let status_before = ok(&mut s, "session_status", json!({}));
    let r = ok(
        &mut s,
        "session_assist",
        json!({"message": "my mix is muddy", "script": [
            {"tool_calls": [{"name": "strip_stats", "args": {"range": {"from_bar": 1, "to_bar": 2}}}]},
            {"tool_calls": [{"name": "masking", "args": {"range": {"from_bar": 1, "to_bar": 2}}}]},
            {"tool_calls": [{"name": "propose", "args": {
                "title": "Clear the mud",
                "summary": "A dynamic cut for the bass and pad pair and a low-mid bell off the pad.",
                "items": [
                    {"title": "A dynamic cut for the bass and pad pair", "ops": [{"op": "apply_fix", "finding": "f1"}]},
                    {"title": "Low-mid cut on the pad", "ops": [
                        {"op": "add_device", "type_id": "atomik.eq", "track": "t3", "ref": "$E"},
                        {"op": "set_param", "device": "$E", "param": "band3.on", "value": 1},
                        {"op": "set_param", "device": "$E", "param": "band3.freq", "value": 250},
                        {"op": "set_param", "device": "$E", "param": "band3.gain", "value": -4}]}
                ]
            }}]},
            {"tool_calls": [{"name": "measure_proposal", "args": {"id": "p2", "range": {"from_bar": 1, "to_bar": 2}}}]},
            {"text": "Measured: see the card. Preview it, then accept."}
        ]}),
    );
    assert_eq!(r["unused_turns"], 0);
    assert_eq!(r["unmet"].as_array().map_or(0, Vec::len), 0, "{r}");
    let activity: Vec<&str> = r["conversation"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["activity"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        activity.ends_with(&[
            "Read the strip stats",
            "Looked for masking",
            "Drafted a proposal",
            "Measured a proposal"
        ]),
        "{activity:?}"
    );
    let card = &r["cards"][1];
    let lines: Vec<&str> = card["measured"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(lines[0], "bars 1-2");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("masking ") && l.contains(" -> ")),
        "{lines:?}"
    );
    // Nothing changed until the user accepts; accepting is one undo step.
    let status_after = ok(&mut s, "session_status", json!({}));
    assert_eq!(status_before["can_undo"], status_after["can_undo"]);
    assert_eq!(track_count(&mut s), 3);
    ok(
        &mut s,
        "session_assist",
        json!({"action": "accept", "proposal": "p2"}),
    );
    let undone = ok(&mut s, "session_command", json!({"id": "edit.undo"}));
    let _ = undone;
    let status_undone = ok(&mut s, "session_status", json!({}));
    assert_eq!(status_undone["document"], status_before["document"]);
}
