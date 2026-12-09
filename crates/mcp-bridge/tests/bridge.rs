//! The bridge against a fake app on a real loopback socket: the handshake, the lines passed both
//! ways, and what the client reads while the app is closed or goes away.

use atomik_mcp_bridge::{Bridge, Out, STATUS_TOOL};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Shared {
    fn lines(&self) -> Vec<Value> {
        String::from_utf8(self.0.lock().unwrap().clone())
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// Waits (up to 10 s, by counting sleeps) for a line that `pick` accepts.
    fn wait_for(&self, pick: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..1_000 {
            if let Some(v) = self.lines().into_iter().find(|v| pick(v)) {
                return v;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no such line in {:#?}", self.lines());
    }
}

fn bridge(port_file: Option<PathBuf>) -> (Bridge, Shared) {
    let shared = Shared::default();
    let out: Out = Arc::new(Mutex::new(Box::new(shared.clone())));
    (Bridge::new(port_file, out), shared)
}

fn temp_file() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "atomik-bridge-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("live-mcp.json")
}

fn write_port_file(path: &PathBuf, port: u16, token: &str) {
    let text = json!({"version": 1, "port": port, "token": token, "pid": 1, "app": "test"});
    std::fs::write(path, text.to_string()).unwrap();
}

/// A fake app: checks the token, then answers every request with its method and arguments, and
/// sends what it got in the handshake back on `hello`.
fn fake_app(token: &'static str) -> (u16, std::sync::mpsc::Receiver<Value>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let tx = tx.clone();
            std::thread::spawn(move || serve(&mut stream, token, &tx));
        }
    });
    (port, rx)
}

fn serve(stream: &mut TcpStream, token: &str, tx: &std::sync::mpsc::Sender<Value>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let hello: Value = serde_json::from_str(&line).unwrap();
    let _ = tx.send(hello.clone());
    if hello["token"] != token {
        writeln!(stream, "{}", json!({"ok": false, "error": "bad token"})).unwrap();
        return;
    }
    writeln!(
        stream,
        "{}",
        json!({"ok": true, "app": "test", "version": 1})
    )
    .unwrap();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let msg: Value = serde_json::from_str(&line).unwrap();
        if msg["method"] == "tools/call" && msg["params"]["name"] == "hang_up" {
            // Goes without answering.
            let _ = stream.shutdown(std::net::Shutdown::Both);
            return;
        }
        let reply = json!({"jsonrpc": "2.0", "id": msg["id"], "result": {"echo": msg["method"], "params": msg["params"]}});
        writeln!(stream, "{reply}").unwrap();
    }
}

fn init(b: &mut Bridge) {
    b.handle_line(
        &json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18", "clientInfo": {"name": "claude-code"}}})
        .to_string(),
    );
    b.handle_line(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string());
}

#[test]
fn without_the_app_it_starts_and_says_why() {
    let (mut b, out) = bridge(Some(temp_file()));
    init(&mut b);
    let reply = out.wait_for(|v| v["id"] == 0);
    assert_eq!(reply["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(
        reply["result"]["capabilities"]["tools"]["listChanged"],
        true
    );
    assert!(
        reply["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("atomik_guide")
    );
    b.handle_line(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string());
    assert_eq!(out.wait_for(|v| v["id"] == 1)["result"], json!({}));
    b.handle_line(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}).to_string());
    let tools = out.wait_for(|v| v["id"] == 2)["result"]["tools"].clone();
    assert_eq!(tools.as_array().unwrap().len(), 1);
    assert_eq!(tools[0]["name"], STATUS_TOOL);
    b.handle_line(
        &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": STATUS_TOOL}})
            .to_string(),
    );
    let status = out.wait_for(|v| v["id"] == 3)["result"].clone();
    assert_eq!(status["isError"], false);
    assert!(
        status["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Settings > Assistant")
    );
    b.handle_line(
        &json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "song_summary"}})
            .to_string(),
    );
    assert_eq!(out.wait_for(|v| v["id"] == 4)["result"]["isError"], true);
    assert!(!b.connected());
}

#[test]
fn it_passes_the_lines_to_the_app_with_the_token_and_the_client_name() {
    let (port, hello) = fake_app("secret-1");
    let file = temp_file();
    let (mut b, out) = bridge(Some(file.clone()));
    write_port_file(&file, port, "secret-1");
    init(&mut b);
    let shake = hello.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(shake["token"], "secret-1");
    assert_eq!(shake["client"], "claude-code");
    assert!(b.connected());
    // Connected after `initialized`: the client is told the tools changed.
    out.wait_for(|v| v["method"] == "notifications/tools/list_changed");
    b.handle_line(&json!({"jsonrpc": "2.0", "id": 7, "method": "tools/list"}).to_string());
    assert_eq!(
        out.wait_for(|v| v["id"] == 7)["result"]["echo"],
        "tools/list"
    );
    b.handle_line(
        &json!({"jsonrpc": "2.0", "id": "a", "method": "tools/call",
                "params": {"name": "song_summary", "arguments": {"detail": "full"}}})
        .to_string(),
    );
    let r = out.wait_for(|v| v["id"] == "a");
    assert_eq!(r["result"]["params"]["arguments"]["detail"], "full");
}

#[test]
fn a_wrong_token_is_refused_and_said() {
    let (port, hello) = fake_app("right");
    let file = temp_file();
    write_port_file(&file, port, "wrong");
    let (mut b, out) = bridge(Some(file));
    init(&mut b);
    hello.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(!b.connected());
    assert!(b.why().contains("refused"), "{}", b.why());
    b.handle_line(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string());
    assert_eq!(
        out.wait_for(|v| v["id"] == 1)["result"]["tools"][0]["name"],
        STATUS_TOOL
    );
}

#[test]
fn a_call_the_app_leaves_unanswered_gets_an_error_and_the_next_call_reconnects() {
    let (port, hello) = fake_app("t");
    let file = temp_file();
    write_port_file(&file, port, "t");
    let (mut b, out) = bridge(Some(file));
    init(&mut b);
    hello.recv_timeout(Duration::from_secs(10)).unwrap();
    b.handle_line(
        &json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "hang_up"}})
            .to_string(),
    );
    let r = out.wait_for(|v| v["id"] == 9);
    assert_eq!(r["result"]["isError"], true);
    for _ in 0..500 {
        if !b.connected() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!b.connected());
    b.handle_line(&json!({"jsonrpc": "2.0", "id": 10, "method": "tools/list"}).to_string());
    hello.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(
        out.wait_for(|v| v["id"] == 10)["result"]["echo"],
        "tools/list"
    );
}

#[test]
fn the_port_file_argument_and_the_default_folder() {
    let p = atomik_mcp_bridge::port_file_arg(&["--port-file".into(), "x.json".into()]).unwrap();
    assert_eq!(p, Some(PathBuf::from("x.json")));
    assert!(atomik_mcp_bridge::port_file_arg(&["--nope".into()]).is_err());
    let dir = atomik_mcp_bridge::config_dir(&|k| match k {
        "APPDATA" => Some("C:/Users/u/AppData/Roaming".into()),
        "HOME" => Some("/home/u".into()),
        _ => None,
    })
    .unwrap();
    let text = dir.to_string_lossy().replace('\\', "/");
    assert!(
        text.ends_with("Atomik Rack") || text.ends_with(".config/atomik-rack"),
        "{text}"
    );
}
