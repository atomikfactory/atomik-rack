//! The protocol: JSON-RPC 2.0 messages, one per line, with the MCP methods a tool server needs.

use crate::session::Session;
use crate::tool::{Args, Content, Paths, ToolOutput};
use crate::{b64, session, tier1};
use serde_json::{Value, json};

/// The protocol revision this server speaks; a client asking for another is answered with this
/// one and decides whether to continue.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// What the model reads once, when it connects.
const INSTRUCTIONS: &str = "Atomik Rack QA tools. Stateless: list_devices, project_inspect, \
validate, bounce (project or patch to WAV, with the audio report), analyze_audio, compare_audio \
(against a reference render), list_plugins, library_list (the items of a library folder). Stateful (one headless app at a time): session_open, \
then session_commands / session_command (menu commands), session_pointer and session_key (input), \
session_texts (every text the UI draws, with positions), session_screenshot (PNG), session_status, \
session_set_param (turn a device's knob: a channel strip's trim, polarity, parallel compressor or an insert's bypass), session_meters (what the spectrum, phase meter and loudness meter devices show at a position), session_bounce (render what the session holds), session_save, session_close. The rack and the mixer can be detached into windows of their own (session_command view.detach_rack, view.detach_console): session_pointer, session_key, session_texts and session_screenshot then take a `window` (main, rack, console, spectrum-eq, browser, piano-keys, video, fretboard, big-meter, recording-meter or assistant), session_status lists the windows, and session_window focuses, resizes or closes one. The session has no \
audio device: it checks the model, the UI and the bounce, not live playback. Paths are relative to \
the server's working directory and must lie inside its allowed folders.";

/// A tool: its definition for `tools/list` and the function a call runs.
pub struct Tool {
    /// The tool's name.
    pub name: &'static str,
    /// Builds the definition (name, description, input schema).
    pub definition: fn() -> Value,
    /// Runs a call; `Err` is a failed call with that message.
    pub run: fn(&mut Server, &Args) -> Result<ToolOutput, String>,
}

/// Every tool, in the order `tools/list` shows them.
pub fn all_tools() -> impl Iterator<Item = &'static Tool> {
    tier1::TOOLS
        .iter()
        .chain(session::TOOLS.iter())
        .chain(crate::midi_tools::TOOLS.iter())
        .chain(crate::macro_tools::TOOLS.iter())
        .chain(crate::library_tools::TOOLS.iter())
        .chain(crate::assist_tools::TOOLS.iter())
}

/// The server state: the folders it may touch and the open session.
pub struct Server {
    paths: Paths,
    session: Option<Session>,
}

impl Server {
    /// A server confined to `paths`.
    pub fn new(paths: Paths) -> Self {
        Self {
            paths,
            session: None,
        }
    }

    /// The path policy.
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    /// The open session, if any.
    pub fn session_mut(&mut self) -> Option<&mut Session> {
        self.session.as_mut()
    }

    /// The open session, or the error a tool returns when there is none.
    ///
    /// # Errors
    /// A message that says to call `session_open`.
    pub fn require_session(&mut self) -> Result<&mut Session, String> {
        self.session
            .as_mut()
            .ok_or_else(|| "no open session: call session_open first".to_string())
    }

    /// Replaces the session (the old one is dropped).
    pub fn set_session(&mut self, session: Option<Session>) {
        self.session = session;
    }

    /// Runs the tool `name`; every failure is a result with `is_error`.
    pub fn call_tool(&mut self, name: &str, args: &Args) -> ToolOutput {
        match all_tools().find(|t| t.name == name) {
            None => ToolOutput::error(format!("unknown tool `{name}`")),
            Some(tool) => (tool.run)(self, args).unwrap_or_else(ToolOutput::error),
        }
    }

    /// Handles one decoded message; `None` for a notification (nothing is sent back).
    pub fn handle(&mut self, message: &Value) -> Option<Value> {
        let Some(object) = message.as_object() else {
            return Some(error_reply(
                Value::Null,
                INVALID_REQUEST,
                "a message is a JSON object (batches are not supported)",
            ));
        };
        let id = object.get("id").cloned();
        let Some(method) = object.get("method").and_then(Value::as_str) else {
            // A response to a request of ours (there are none) or garbage.
            return id.map(|id| error_reply(id, INVALID_REQUEST, "no method"));
        };
        let params = object.get("params");
        let result = match method {
            "initialize" => Ok(initialize(params)),
            "ping" => Ok(json!({})),
            "tools/list" => {
                Ok(json!({ "tools": all_tools().map(|t| (t.definition)()).collect::<Vec<_>>() }))
            }
            "tools/call" => self.tools_call(params),
            m if m.starts_with("notifications/") => return None,
            other => Err((METHOD_NOT_FOUND, format!("method not found: {other}"))),
        };
        // A request without an id is a notification: never answered.
        let id = id?;
        Some(match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, message)) => error_reply(id, code, &message),
        })
    }

    /// Handles one line of input: parses it and returns the reply line, if any.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let reply = match serde_json::from_str::<Value>(line) {
            Ok(message) => self.handle(&message)?,
            Err(e) => error_reply(Value::Null, PARSE_ERROR, &format!("parse error: {e}")),
        };
        Some(reply.to_string())
    }

    fn tools_call(&mut self, params: Option<&Value>) -> Result<Value, (i64, String)> {
        let name = params
            .and_then(|p| p.get("name"))
            .and_then(Value::as_str)
            .ok_or((INVALID_PARAMS, "tools/call needs a tool name".to_string()))?;
        if !all_tools().any(|t| t.name == name) {
            return Err((INVALID_PARAMS, format!("unknown tool `{name}`")));
        }
        let output = self.call_tool(name, &Args::new(params.and_then(|p| p.get("arguments"))));
        Ok(output_json(&output))
    }
}

fn initialize(params: Option<&Value>) -> Value {
    let _ = params;
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "atomik-mcp", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn error_reply(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The `tools/call` result of an output.
pub fn output_json(output: &ToolOutput) -> Value {
    let content: Vec<Value> = output
        .content
        .iter()
        .map(|c| match c {
            Content::Text(t) => json!({"type": "text", "text": t}),
            Content::Png(bytes) => {
                json!({"type": "image", "data": b64::encode(bytes), "mimeType": "image/png"})
            }
        })
        .collect();
    json!({"content": content, "isError": output.is_error})
}

/// The longest message, in bytes, the server reads: one line of input. A longer one is skipped and
/// answered with a protocol error, and the server goes on with the next line.
pub const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;

/// One line read from the input.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    /// The line without its line end (a byte that is not UTF-8 is replaced).
    Text(String),
    /// A line over the limit: its length in bytes. The rest of it has been read and dropped.
    TooLong(usize),
}

/// Reads the next line, keeping at most `limit` bytes of it in memory: a longer line is read
/// through to its end without being stored, so a client cannot make the server allocate what it
/// sends. `None` at the end of the input.
///
/// # Errors
/// When the input fails.
pub fn read_line_limited<R: std::io::BufRead>(
    input: &mut R,
    limit: usize,
) -> std::io::Result<Option<Line>> {
    let mut text: Vec<u8> = Vec::new();
    let mut total = 0usize;
    let mut too_long = false;
    let mut any = false;
    loop {
        let chunk = input.fill_buf()?;
        if chunk.is_empty() {
            break;
        }
        any = true;
        let newline = chunk.iter().position(|b| *b == b'\n');
        let content = newline.unwrap_or(chunk.len());
        total = total.saturating_add(content);
        if !too_long && total <= limit {
            text.extend_from_slice(&chunk[..content]);
        } else if !too_long {
            too_long = true;
            text = Vec::new();
        }
        let used = newline.map_or(content, |i| i + 1);
        input.consume(used);
        if newline.is_some() {
            break;
        }
    }
    if !any {
        return Ok(None);
    }
    if too_long {
        return Ok(Some(Line::TooLong(total)));
    }
    if text.last() == Some(&b'\r') {
        text.pop();
    }
    Ok(Some(Line::Text(
        String::from_utf8_lossy(&text).into_owned(),
    )))
}

/// The reply to a line over [`MAX_LINE_BYTES`]: a protocol error with no id (the message was not
/// read, so its id is unknown).
pub fn too_long_reply(length: usize, limit: usize) -> String {
    error_reply(
        Value::Null,
        INVALID_REQUEST,
        &format!("message of {length} bytes is over the limit of {limit} bytes and was skipped"),
    )
    .to_string()
}
