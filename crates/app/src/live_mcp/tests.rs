//! The token, the port file and the endpoint's handshake, on a real loopback socket.

use super::*;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;

fn hello(port: u16, token: &str) -> (TcpStream, Value) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    writeln!(s, "{}", json!({"token": token, "client": "test-client"})).unwrap();
    let mut r = BufReader::new(s.try_clone().unwrap());
    // Through the endpoint's own bounded reader, as the app reads a client.
    let line = endpoint::read_line(&mut r).unwrap();
    (s, serde_json::from_str(&line).unwrap())
}

fn next_event(e: &Endpoint) -> Event {
    for _ in 0..1_000 {
        if let Some(ev) = e.try_event() {
            return ev;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("no event");
}

#[test]
fn tokens_are_long_hex_and_differ() {
    let a = new_token();
    let b = new_token();
    assert_eq!(a.len(), 32);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
}

#[test]
fn the_port_file_is_written_and_goes_with_the_endpoint() {
    let dir = std::env::temp_dir().join(format!("atomik-live-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = port_file(&dir.join("settings.json"));
    // A file a crashed run left is replaced.
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, "old").unwrap();
    let e = Endpoint::start(Some(file.clone()), "Atomik Rack test").unwrap();
    let read: PortFile = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(read.port, e.port());
    assert_eq!(read.token, e.token());
    assert_eq!(read.version, WIRE_VERSION);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "only this user reads it");
    }
    drop(e);
    assert!(!file.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_the_right_token_and_one_client_at_a_time_get_in() {
    let e = Endpoint::start(None, "test").unwrap();
    let (_, no) = hello(e.port(), "wrong");
    assert_eq!(no["ok"], false);
    let (mut first, yes) = hello(e.port(), e.token());
    assert_eq!(yes["ok"], true);
    let Event::Connected { client, reply, .. } = next_event(&e) else {
        panic!("not connected")
    };
    assert_eq!(client, "test-client");
    let (_, second) = hello(e.port(), e.token());
    assert_eq!(second["ok"], false);
    assert!(second["error"].as_str().unwrap().contains("another"));
    // Lines go to the interface thread and replies come back.
    writeln!(
        first,
        "{}",
        json!({"jsonrpc": "2.0", "id": 1, "method": "ping"})
    )
    .unwrap();
    let Event::Line { line, .. } = next_event(&e) else {
        panic!("no line")
    };
    assert!(line.contains("ping"));
    reply.send("{\"pong\":1}".to_owned()).unwrap();
    let mut r = BufReader::new(first.try_clone().unwrap());
    let mut got = String::new();
    r.read_line(&mut got).unwrap();
    assert_eq!(got.trim(), "{\"pong\":1}");
    // Disconnect: the client reads the end, the interface thread hears it.
    e.disconnect();
    let mut rest = String::new();
    assert_eq!(r.read_line(&mut rest).unwrap_or(0), 0);
    assert!(matches!(next_event(&e), Event::Closed { .. }));
    // And another client may come in.
    let (_, again) = hello(e.port(), e.token());
    assert_eq!(again["ok"], true);
}

#[test]
fn the_command_names_the_bridge() {
    let c = claude_command(std::path::Path::new(
        "C:/Program Files/Atomik Rack/atomik-mcp-bridge.exe",
    ));
    assert_eq!(
        c,
        "claude mcp add atomik-rack -- \"C:/Program Files/Atomik Rack/atomik-mcp-bridge.exe\""
    );
}
