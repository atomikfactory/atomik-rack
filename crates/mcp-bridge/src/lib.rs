//! `atomik-mcp-bridge`: an MCP server over stdio that passes an MCP client's tool calls to the
//! song open in the running Atomik Rack.
//!
//! ```text
//! MCP client ──stdio──> this program ──127.0.0.1:<port>, token──> Atomik Rack (live endpoint)
//! ```
//!
//! The app writes where it listens, and the token of the run, to `live-mcp.json` next to its
//! `settings.json` while Settings > Assistant lets MCP clients work on the song
//! ([`default_port_file`]). This program reads that file, connects, sends
//! `{"token": ..., "client": ...}` as its first line and, once the app answers `{"ok": true}`,
//! passes the JSON-RPC lines both ways. It answers `initialize` and `ping` itself, so the client
//! starts even when the app is closed; then `tools/list` holds one tool, [`STATUS_TOOL`], that
//! says what to do, and every call is retried against the app. When the app answers again the
//! client is told the tools changed (`notifications/tools/list_changed`).
//!
//! The app does the work and keeps the rules (see `crates/app/src/live_mcp`): this program never
//! reads the song and never changes it.

use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The file the app writes.
pub const PORT_FILE: &str = "live-mcp.json";
/// The version of the wire between this program and the app.
pub const WIRE_VERSION: u64 = 1;
/// The protocol revision this program speaks.
pub const PROTOCOL_VERSION: &str = "2025-06-18";
/// The longest line either side accepts.
pub const MAX_LINE_BYTES: usize = 4 << 20;
/// The one tool there is while the app cannot be reached.
pub const STATUS_TOOL: &str = "atomik_status";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const INVALID_REQUEST: i64 = -32600;
const PARSE_ERROR: i64 = -32700;
const INTERNAL_ERROR: i64 = -32603;

/// What the client reads once, when it connects.
pub const INSTRUCTIONS: &str = "Atomik Rack, live: the song open in the user's running Atomik Rack. \
Call atomik_guide first: it gives the rules the in-app assistant follows (aliases such as t3, d12, c41; \
how to write proposals). Read with song_summary, get_notes, get_device, find_params, selection; \
draft notes with the generators; measure with the analyses. Changes are only ever proposals \
(propose, revise_proposal): the user previews and accepts them in the app's Assistant pane, \
nothing is applied by you. If the only tool is atomik_status, Atomik Rack is not reachable: call it to learn why.";

/// The app's settings folder for this platform, from the environment (`APPDATA`, `HOME`,
/// `XDG_CONFIG_HOME`): the same rule as the app's `settings::config_dir`.
pub fn config_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let var = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        var("APPDATA").map(|d| d.join("Atomik Rack"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support/Atomik Rack"))
    } else {
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))
            .map(|d| d.join("atomik-rack"))
    }
}

/// Where the app writes [`PORT_FILE`] for this user.
pub fn default_port_file() -> Option<PathBuf> {
    config_dir(&|k| std::env::var_os(k)).map(|d| d.join(PORT_FILE))
}

/// Reads one line of at most [`MAX_LINE_BYTES`]. `Ok(None)` at the end; a longer line is an
/// error (the connection or the input then ends).
///
/// # Errors
/// Reading failed, or the line is too long or not UTF-8.
pub fn read_line(reader: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    let n = reader
        .take(MAX_LINE_BYTES as u64 + 1)
        .read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > MAX_LINE_BYTES && buf.last() != Some(&b'\n') {
        return Err(std::io::Error::other("the line is too long"));
    }
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| std::io::Error::other("the line is not UTF-8"))
}

/// Where the replies go: the bridge's stdout (shared with the thread that reads the app).
pub type Out = Arc<Mutex<Box<dyn Write + Send>>>;

fn emit(out: &Out, value: &Value) {
    if let Ok(mut w) = out.lock() {
        let _ = writeln!(w, "{value}");
        let _ = w.flush();
    }
}

fn ok_reply(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error_reply(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// The connection to the app, with the ids of the requests it has not answered.
struct Link {
    stream: TcpStream,
    pending: Arc<Mutex<Vec<Value>>>,
    alive: Arc<Mutex<bool>>,
}

/// The bridge: the client's side of the protocol and the connection to the app.
pub struct Bridge {
    port_file: Option<PathBuf>,
    out: Out,
    client: String,
    initialized: bool,
    link: Option<Link>,
    /// Why the app could not be reached the last time.
    why: String,
}

impl Bridge {
    /// A bridge that finds the app through `port_file` and writes replies to `out`.
    pub fn new(port_file: Option<PathBuf>, out: Out) -> Self {
        Self {
            port_file,
            out,
            client: "MCP client".to_owned(),
            initialized: false,
            link: None,
            why: String::new(),
        }
    }

    /// Whether the app is connected.
    pub fn connected(&self) -> bool {
        self.link
            .as_ref()
            .is_some_and(|l| l.alive.lock().is_ok_and(|a| *a))
    }

    /// Why the app could not be reached, the last time it was tried.
    pub fn why(&self) -> &str {
        &self.why
    }

    /// Handles one line of the client.
    pub fn handle_line(&mut self, line: &str) {
        let message: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                emit(
                    &self.out,
                    &error_reply(Value::Null, PARSE_ERROR, &format!("not JSON: {e}")),
                );
                return;
            }
        };
        let Some(object) = message.as_object() else {
            emit(
                &self.out,
                &error_reply(Value::Null, INVALID_REQUEST, "a message is a JSON object"),
            );
            return;
        };
        let id = object.get("id").cloned();
        let method = object.get("method").and_then(Value::as_str).unwrap_or("");
        match (method, id) {
            ("initialize", Some(id)) => {
                if let Some(name) = message
                    .pointer("/params/clientInfo/name")
                    .and_then(Value::as_str)
                {
                    self.client = name.chars().take(40).collect();
                }
                let asked = message
                    .pointer("/params/protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or(PROTOCOL_VERSION);
                // Answer the client's revision when it is one this program knows.
                let version = if ["2024-11-05", "2025-03-26", "2025-06-18"].contains(&asked) {
                    asked
                } else {
                    PROTOCOL_VERSION
                };
                emit(
                    &self.out,
                    &ok_reply(
                        id,
                        json!({
                            "protocolVersion": version,
                            "capabilities": { "tools": { "listChanged": true } },
                            "serverInfo": { "name": "atomik-rack", "version": env!("CARGO_PKG_VERSION") },
                            "instructions": INSTRUCTIONS,
                        }),
                    ),
                );
            }
            ("ping", Some(id)) => emit(&self.out, &ok_reply(id, json!({}))),
            ("notifications/initialized", None) => {
                self.initialized = true;
                // Connect early, so the first tools/list already has the app's tools.
                let _ = self.ensure_link();
            }
            (m, None) if m.starts_with("notifications/") => {}
            (_, None) => {}
            (_, Some(id)) => self.forward(&message, id, method),
        }
    }

    fn forward(&mut self, message: &Value, id: Value, method: &str) {
        if self.ensure_link() {
            let link = self.link.as_mut().map(|l| {
                if let Ok(mut p) = l.pending.lock() {
                    p.push(id.clone());
                }
                writeln!(l.stream, "{message}").and_then(|()| l.stream.flush())
            });
            if matches!(link, Some(Ok(()))) {
                return;
            }
            // The write failed: the app went. Take the id back and answer as below.
            if let Some(l) = &self.link
                && let Ok(mut p) = l.pending.lock()
            {
                p.retain(|x| *x != id);
            }
            self.link = None;
            self.why = "Atomik Rack closed the connection".to_owned();
        }
        let reply = match method {
            "tools/list" => ok_reply(id, json!({ "tools": [status_tool()] })),
            "tools/call" => {
                let name = message
                    .pointer("/params/name")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let text = self.why.clone();
                ok_reply(
                    id,
                    json!({ "content": [{ "type": "text", "text": text }], "isError": name != STATUS_TOOL }),
                )
            }
            _ => error_reply(id, INTERNAL_ERROR, &self.why),
        };
        emit(&self.out, &reply);
    }

    /// Connects when there is no live connection; true when there is one.
    fn ensure_link(&mut self) -> bool {
        if self.connected() {
            return true;
        }
        self.link = None;
        match self.connect() {
            Ok(link) => {
                self.link = Some(link);
                self.why.clear();
                if self.initialized {
                    emit(
                        &self.out,
                        &json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }),
                    );
                }
                true
            }
            Err(why) => {
                self.why = why;
                false
            }
        }
    }

    fn connect(&self) -> Result<Link, String> {
        let off = "Atomik Rack is not running, or it does not let MCP clients in: open Atomik Rack and turn on Settings > Assistant > Let MCP clients work on the open song, then call the tool again.";
        let Some(path) = &self.port_file else {
            return Err(off.to_owned());
        };
        let text = std::fs::read_to_string(path).map_err(|_| off.to_owned())?;
        let file: Value = serde_json::from_str(&text)
            .map_err(|_| format!("{} is not readable: restart Atomik Rack", path.display()))?;
        if file.get("version").and_then(Value::as_u64) != Some(WIRE_VERSION) {
            return Err(
                "This atomik-mcp-bridge and the running Atomik Rack are different versions: use the bridge installed with the app"
                    .to_owned(),
            );
        }
        let port = file
            .get("port")
            .and_then(Value::as_u64)
            .and_then(|p| u16::try_from(p).ok())
            .ok_or_else(|| format!("{} has no port: restart Atomik Rack", path.display()))?;
        let token = file.get("token").and_then(Value::as_str).unwrap_or("");
        let gone =
            "Atomik Rack is not answering: it may have closed. Start it and call the tool again.";
        let mut stream = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            CONNECT_TIMEOUT,
        )
        .map_err(|_| gone.to_owned())?;
        let _ = stream.set_nodelay(true);
        writeln!(
            stream,
            "{}",
            json!({ "token": token, "client": self.client })
        )
        .map_err(|_| gone.to_owned())?;
        let _ = stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
        let read_half = stream.try_clone().map_err(|e| e.to_string())?;
        let mut reader = BufReader::new(read_half);
        let answer = read_line(&mut reader)
            .ok()
            .flatten()
            .and_then(|l| serde_json::from_str::<Value>(&l).ok())
            .ok_or_else(|| gone.to_owned())?;
        if answer.get("ok").and_then(Value::as_bool) != Some(true) {
            let e = answer
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Atomik Rack refused the connection");
            return Err(format!("Atomik Rack refused the connection: {e}"));
        }
        let _ = stream.set_read_timeout(None);
        let pending = Arc::new(Mutex::new(Vec::new()));
        let alive = Arc::new(Mutex::new(true));
        {
            let pending = Arc::clone(&pending);
            let alive = Arc::clone(&alive);
            let out = Arc::clone(&self.out);
            std::thread::Builder::new()
                .name("app-reader".into())
                .spawn(move || pump(reader, &out, &pending, &alive))
                .map_err(|e| e.to_string())?;
        }
        Ok(Link {
            stream,
            pending,
            alive,
        })
    }
}

/// Copies the app's replies to the client; when the app goes, answers what it left unanswered.
fn pump(
    mut reader: BufReader<TcpStream>,
    out: &Out,
    pending: &Arc<Mutex<Vec<Value>>>,
    alive: &Arc<Mutex<bool>>,
) {
    while let Ok(Some(line)) = read_line(&mut reader) {
        let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        if let Some(id) = value.get("id")
            && let Ok(mut p) = pending.lock()
        {
            p.retain(|x| x != id);
        }
        emit(out, &value);
    }
    if let Ok(mut a) = alive.lock() {
        *a = false;
    }
    let left: Vec<Value> = pending
        .lock()
        .map(|mut p| p.drain(..).collect())
        .unwrap_or_default();
    for id in left {
        emit(
            out,
            &ok_reply(
                id,
                json!({ "content": [{ "type": "text", "text": "Atomik Rack closed the connection before it answered: call the tool again once it runs" }], "isError": true }),
            ),
        );
    }
}

fn status_tool() -> Value {
    json!({
        "name": STATUS_TOOL,
        "description": "Atomik Rack cannot be reached right now: call this to learn why and what the user should do. The song's tools appear once it answers.",
        "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
    })
}

/// Runs the bridge on `input` until it ends, writing to `out`.
pub fn run(port_file: Option<PathBuf>, input: &mut impl BufRead, out: Out) {
    let mut bridge = Bridge::new(port_file, Arc::clone(&out));
    loop {
        match read_line(input) {
            Ok(Some(line)) if line.trim().is_empty() => {}
            Ok(Some(line)) => bridge.handle_line(line.trim()),
            Ok(None) => break,
            Err(e) => {
                emit(
                    &out,
                    &error_reply(Value::Null, INVALID_REQUEST, &format!("input ended: {e}")),
                );
                break;
            }
        }
    }
}

/// The path given with `--port-file`, or the default one.
pub fn port_file_arg(args: &[String]) -> Result<Option<PathBuf>, String> {
    let mut found = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--port-file" => {
                found = Some(PathBuf::from(it.next().ok_or("--port-file needs a file")?));
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(found.or_else(default_port_file))
}

/// The port file a path names, for messages.
pub fn show(path: Option<&Path>) -> String {
    path.map_or_else(
        || "(none: no settings folder)".to_owned(),
        |p| p.display().to_string(),
    )
}
