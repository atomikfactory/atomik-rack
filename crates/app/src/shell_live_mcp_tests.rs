//! The live MCP endpoint on a headless shell: a fake client on a real loopback socket reads the
//! song and drafts a proposal, whose card appears in the Assistant pane; nothing changes until
//! the user accepts; the switch, the consent box and the port file.

use super::assistant_e2e_tests::song;
use super::assistant_tests::{Config, size};
use super::*;
use crate::assist::agent::Entry;
use crate::assistant_tab::AssistantAction;
use crate::session::NullBackend;
use atomik_ai::testing::FakeHttp;
use serde_json::{Value, json};
use std::io::{BufReader, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

struct Client {
    stream: TcpStream,
    lines: Receiver<Value>,
    next: u64,
}

impl Client {
    fn connect(s: &mut Shell<NullBackend>, token: Option<&str>) -> (Self, Value) {
        let e = s.live_mcp().endpoint().expect("listening");
        let token = token.map_or_else(|| e.token().to_owned(), str::to_owned);
        let mut stream = TcpStream::connect(("127.0.0.1", e.port())).unwrap();
        writeln!(
            stream,
            "{}",
            json!({"token": token, "client": "claude-code"})
        )
        .unwrap();
        let (tx, rx) = channel();
        let read = stream.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut r = BufReader::new(read);
            loop {
                // Through the endpoint's own bounded reader, as the bridge reads the app.
                let Some(line) = crate::live_mcp::endpoint::read_line(&mut r) else {
                    return;
                };
                if tx.send(serde_json::from_str(&line).unwrap()).is_err() {
                    return;
                }
            }
        });
        let mut c = Self {
            stream,
            lines: rx,
            next: 1,
        };
        let hello = c.wait(s);
        (c, hello)
    }

    /// Runs frames until the next line from the app arrives.
    fn wait(&mut self, s: &mut Shell<NullBackend>) -> Value {
        for _ in 0..5_000 {
            s.frame();
            if let Ok(v) = self.lines.try_recv() {
                return v;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the app did not answer");
    }

    fn request(&mut self, s: &mut Shell<NullBackend>, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        writeln!(
            self.stream,
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
        )
        .unwrap();
        let reply = self.wait(s);
        assert_eq!(reply["id"], id, "{reply}");
        reply
    }

    fn call(&mut self, s: &mut Shell<NullBackend>, tool: &str, args: Value) -> (bool, String) {
        let r = self.request(s, "tools/call", json!({"name": tool, "arguments": args}));
        (
            r["result"]["isError"].as_bool().unwrap(),
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_owned(),
        )
    }
}

fn on(cfg: &Config) -> Shell<NullBackend> {
    let mut s = cfg.shell(&Arc::new(FakeHttp::new()));
    song(&mut s, "Night Bass");
    s.assistant_mut().set_mcp_clients(true).unwrap();
    s.frame();
    assert!(s.live_mcp().listening());
    s
}

#[test]
fn a_client_reads_the_song_and_its_proposal_waits_in_the_pane_for_the_user() {
    let cfg = Config::new();
    let mut s = on(&cfg);
    // No provider is set up: the pane is there for the client's cards all the same.
    assert!(!s.assistant().prefs().enabled);
    let (mut c, hello) = Client::connect(&mut s, None);
    assert_eq!(hello["ok"], true);
    let tools = c.request(&mut s, "tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for want in [
        "atomik_guide",
        "song_summary",
        "get_notes",
        "propose",
        "gen_drums",
        "check_mix",
    ] {
        assert!(names.contains(&want), "{want} missing from {names:?}");
    }
    let (err, guide) = c.call(&mut s, "atomik_guide", json!({}));
    assert!(!err && guide.contains("Assistant pane"));
    let (err, summary) = c.call(&mut s, "song_summary", json!({}));
    assert!(!err, "{summary}");
    assert!(summary.contains("Night Bass"), "{summary}");
    let revision = s.core().document().revision();
    let before = s.core().doc().clone();
    let (err, text) = c.call(
        &mut s,
        "propose",
        json!({
            "title": "Lower the bass",
            "summary": "The bass a little quieter.",
            "items": [{"title": "Fader to -4 dB", "ops": [{"op": "set_mix", "track": "t1", "fader_db": -4.0}]}]
        }),
    );
    assert!(!err, "{text}");
    // A card waits in the pane; the song is as it was.
    let proposals = s.core().assist().proposals();
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].proposal.title, "Lower the bass");
    let id = proposals[0].proposal.id.clone();
    assert!(
        s.agent
            .chat()
            .entries
            .iter()
            .any(|e| matches!(e, Entry::Card { proposal, .. } if *proposal == id))
    );
    assert!(
        s.agent.chat().entries.iter().any(
            |e| matches!(e, Entry::Activity(l) if l.iter().any(|x| x == "Drafted a proposal"))
        )
    );
    assert!(s.assistant_pane_shown());
    assert_eq!(s.core().document().revision(), revision);
    assert_eq!(*s.core().doc(), before);
    // The client's request holds the gate: the pane's own cannot start meanwhile.
    assert!(s.live_mcp().owns_request());
    // A path is refused as it is for the in-app model.
    let (err, why) = c.call(&mut s, "get_notes", json!({"clip": "D:/music/song.atomik"}));
    assert!(err, "{why}");
    // An unknown tool is an error result, not a crash.
    let (err, _) = c.call(&mut s, "apply_everything", json!({}));
    assert!(err);
}

#[test]
fn a_wrong_token_and_a_second_client_are_refused() {
    let cfg = Config::new();
    let mut s = on(&cfg);
    let (_, no) = Client::connect(&mut s, Some("nope"));
    assert_eq!(no["ok"], false);
    let (_first, yes) = Client::connect(&mut s, None);
    assert_eq!(yes["ok"], true);
    // The endpoint answers the client first and tells the app next.
    for _ in 0..5_000 {
        s.frame();
        if s.live_mcp().client().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(s.live_mcp().client(), Some("claude-code"));
    let (_, second) = Client::connect(&mut s, None);
    assert_eq!(second["ok"], false);
}

#[test]
fn the_switch_writes_the_port_file_and_off_closes_everything() {
    let cfg = Config::new();
    let mut s = on(&cfg);
    let file = cfg.0.join(crate::live_mcp::PORT_FILE);
    let read: crate::live_mcp::PortFile =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(Some(read.port), s.live_mcp().endpoint().map(|e| e.port()));
    let (mut c, _) = Client::connect(&mut s, None);
    let (err, _) = c.call(&mut s, "song_summary", json!({}));
    assert!(!err);
    s.assistant_mut().set_mcp_clients(false).unwrap();
    s.frame();
    assert!(!s.live_mcp().listening());
    assert!(!file.exists());
    assert!(
        s.core().assist_run().is_none(),
        "the client's request ended"
    );
    // The client sees the end of the connection.
    let mut ended = false;
    for _ in 0..2_000 {
        if c.lines.try_recv().is_err() && TcpStream::connect(("127.0.0.1", read.port)).is_err() {
            ended = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(ended);
}

#[test]
fn turning_it_on_asks_the_consent_question_and_no_leaves_it_off() {
    let cfg = Config::new();
    let mut s = cfg.shell(&Arc::new(FakeHttp::new()));
    s.assistant_action(AssistantAction::McpClients(true));
    let d = s.consent_dialog().expect("the question opens");
    assert!(d.entry().is_none());
    assert_eq!(d.title(), "Let MCP clients work on the song?");
    let no = d.no_button(size()).center();
    super::assistant_tests::click(&mut s, no);
    assert!(s.consent_dialog().is_none());
    assert!(!s.assistant().prefs().mcp_clients);
    s.frame();
    assert!(!s.live_mcp().listening());
    s.assistant_action(AssistantAction::McpClients(true));
    let yes = s.consent_dialog().unwrap().yes_button(size()).center();
    super::assistant_tests::click(&mut s, yes);
    assert!(s.assistant().prefs().mcp_clients);
    // Kept in assistant.json.
    let saved = std::fs::read_to_string(cfg.0.join("assistant.json")).unwrap();
    assert!(saved.contains("\"mcp_clients\": true"), "{saved}");
    s.frame();
    assert!(s.live_mcp().listening());
}
