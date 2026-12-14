//! The interface-thread side: runs the client's MCP messages against the app core, through the
//! assistant's tool registry, inside a frame budget.

use super::{Endpoint, Event, IDLE_MS};
use crate::app_core::AppCore;
use crate::assist::tools::{Begun, PendingCall, ToolRegistry, ToolResult};
use crate::sink::EngineSink;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::mpsc::Sender;

/// The protocol revision answered to `initialize` (the bridge answers it itself; this is for a
/// client that talks to the socket directly, such as the tests).
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// The tool that only this endpoint has: the rules the in-app model is given.
pub const GUIDE_TOOL: &str = "atomik_guide";

const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const PARSE_ERROR: i64 = -32700;

/// What the shell writes in the conversation after a frame.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// A client connected (its name).
    pub connected: Option<String>,
    /// The client went.
    pub disconnected: bool,
    /// The tools that answered, for the quiet lines of the pane.
    pub activity: Vec<String>,
    /// The proposals drafted: id and title.
    pub cards: Vec<(String, String)>,
    /// Something happened (the pane is redrawn).
    pub changed: bool,
}

struct Client {
    conn: u64,
    name: String,
    reply: Sender<String>,
}

struct Waiting {
    id: Value,
    tool: String,
    pending: PendingCall,
    before: usize,
}

/// The live endpoint and the client's state on the interface thread.
#[derive(Default)]
pub struct McpSession {
    endpoint: Option<Endpoint>,
    client: Option<Client>,
    queue: VecDeque<(u64, String)>,
    waiting: Vec<Waiting>,
    /// The running assistant request is the client's.
    owns_request: bool,
    last_call_ms: u64,
}

impl std::fmt::Debug for McpSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpSession")
            .field("endpoint", &self.endpoint)
            .field("client", &self.client.as_ref().map(|c| &c.name))
            .finish_non_exhaustive()
    }
}

impl McpSession {
    /// Whether it listens.
    pub fn listening(&self) -> bool {
        self.endpoint.is_some()
    }

    /// The endpoint, while it listens.
    pub fn endpoint(&self) -> Option<&Endpoint> {
        self.endpoint.as_ref()
    }

    /// The connected client's name.
    pub fn client(&self) -> Option<&str> {
        self.client.as_ref().map(|c| c.name.as_str())
    }

    /// Whether the running assistant request is the client's.
    pub fn owns_request(&self) -> bool {
        self.owns_request
    }

    /// Starts listening (the port file is `file`, none in tests).
    ///
    /// # Errors
    /// The socket or the file could not be made.
    pub fn start(&mut self, file: Option<std::path::PathBuf>, app: &str) -> std::io::Result<()> {
        if self.endpoint.is_none() {
            self.endpoint = Some(Endpoint::start(file, app)?);
        }
        Ok(())
    }

    /// Stops listening: the client is cut off, its request ends, the port file goes.
    pub fn stop<S: EngineSink>(&mut self, core: &mut AppCore<S>) {
        self.drop_client(core);
        self.endpoint = None;
        self.queue.clear();
    }

    fn drop_client<S: EngineSink>(&mut self, core: &mut AppCore<S>) {
        self.client = None;
        self.waiting.clear();
        self.end_request(core);
        if let Some(e) = &self.endpoint {
            e.disconnect();
        }
    }

    fn end_request<S: EngineSink>(&mut self, core: &mut AppCore<S>) {
        if self.owns_request {
            self.owns_request = false;
            if core.assist_run().is_some() {
                core.assist_end_request();
            }
        }
    }

    /// Once a frame: takes the socket's events, runs the queued messages until `budget_us` is
    /// spent (at least one), collects the analyses that finished, and ends an idle request.
    /// `now_us` is the caller's monotonic clock; `created` the time as the proposals write it.
    pub fn drive<S: EngineSink>(
        &mut self,
        core: &mut AppCore<S>,
        registry: &ToolRegistry,
        now_us: &dyn Fn() -> u64,
        created: &str,
        budget_us: u64,
    ) -> Outcome {
        let mut out = Outcome::default();
        while let Some(event) = self.endpoint.as_ref().and_then(Endpoint::try_event) {
            match event {
                Event::Connected {
                    conn,
                    client,
                    reply,
                } => {
                    out.connected = Some(client.clone());
                    out.changed = true;
                    self.client = Some(Client {
                        conn,
                        name: client,
                        reply,
                    });
                }
                Event::Line { conn, line } => self.queue.push_back((conn, line)),
                Event::Closed { conn } => {
                    if self.client.as_ref().is_some_and(|c| c.conn == conn) {
                        self.client = None;
                        self.waiting.clear();
                        self.end_request(core);
                        out.disconnected = true;
                        out.changed = true;
                    }
                }
            }
        }
        // A request the app ended (Stop, or the assistant turned off) is no longer the client's.
        if self.owns_request && core.assist_run().is_none() {
            self.owns_request = false;
            self.waiting.clear();
        }
        self.poll_waiting(core, registry, &mut out);
        let started = now_us();
        while let Some((conn, line)) = self.queue.pop_front() {
            if self.client.as_ref().is_none_or(|c| c.conn != conn) {
                continue;
            }
            out.changed = true;
            if let Some(reply) =
                self.handle_line(core, registry, &line, now_us() / 1_000, created, &mut out)
            {
                self.send(&reply);
            }
            if now_us().saturating_sub(started) >= budget_us {
                break;
            }
        }
        if self.owns_request
            && self.waiting.is_empty()
            && (now_us() / 1_000).saturating_sub(self.last_call_ms) > IDLE_MS
        {
            self.end_request(core);
        }
        out
    }

    fn send(&self, reply: &Value) {
        if let Some(c) = &self.client {
            let _ = c.reply.send(reply.to_string());
        }
    }

    fn poll_waiting<S: EngineSink>(
        &mut self,
        core: &mut AppCore<S>,
        registry: &ToolRegistry,
        out: &mut Outcome,
    ) {
        let mut index = 0;
        while index < self.waiting.len() {
            match core.assist_tool_poll(registry, &self.waiting[index].pending) {
                Some(result) => {
                    let w = self.waiting.remove(index);
                    let reply = self.finished(core, &w.tool, w.before, result, out);
                    self.send(&ok_reply(w.id, reply));
                    out.changed = true;
                }
                None => index += 1,
            }
        }
    }

    /// Handles one message; `None` for a notification.
    pub fn handle_line<S: EngineSink>(
        &mut self,
        core: &mut AppCore<S>,
        registry: &ToolRegistry,
        line: &str,
        now_ms: u64,
        created: &str,
        out: &mut Outcome,
    ) -> Option<Value> {
        let message: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                return Some(error_reply(
                    Value::Null,
                    PARSE_ERROR,
                    &format!("not JSON: {e}"),
                ));
            }
        };
        let Some(object) = message.as_object() else {
            return Some(error_reply(
                Value::Null,
                INVALID_REQUEST,
                "a message is a JSON object",
            ));
        };
        let id = object.get("id").cloned();
        let Some(method) = object.get("method").and_then(Value::as_str) else {
            return id.map(|id| error_reply(id, INVALID_REQUEST, "no method"));
        };
        if method.starts_with("notifications/") {
            return None;
        }
        let id = id?;
        let params = object.get("params");
        match method {
            "initialize" => Some(ok_reply(id, initialize_result())),
            "ping" => Some(ok_reply(id, json!({}))),
            "tools/list" => Some(ok_reply(id, json!({ "tools": tool_list(registry) }))),
            "tools/call" => {
                let Some(name) = params.and_then(|p| p.get("name")).and_then(Value::as_str) else {
                    return Some(error_reply(id, INVALID_PARAMS, "tools/call needs a `name`"));
                };
                let args = params
                    .and_then(|p| p.get("arguments"))
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let name = name.to_owned();
                self.call(core, registry, id, &name, &args, now_ms, created, out)
            }
            other => Some(error_reply(
                id,
                METHOD_NOT_FOUND,
                &format!("method not found: {other}"),
            )),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn call<S: EngineSink>(
        &mut self,
        core: &mut AppCore<S>,
        registry: &ToolRegistry,
        id: Value,
        name: &str,
        args: &Value,
        now_ms: u64,
        created: &str,
        out: &mut Outcome,
    ) -> Option<Value> {
        if name == GUIDE_TOOL {
            return Some(ok_reply(id, text_result(&guide(), false)));
        }
        self.last_call_ms = now_ms;
        if let Err(e) = self.ensure_request(core, now_ms, created) {
            return Some(ok_reply(id, text_result(&e, true)));
        }
        let text = args.to_string();
        let before = core.assist().proposals().len();
        let mut begun = core.assist_tool_begin(registry, name, &text, now_ms);
        // The request used up its limits: the client's work goes on in a new one.
        if let Begun::Done(r) = &begun
            && r.is_error
            && is_limit(&r.content)
        {
            self.end_request(core);
            if let Err(e) = self.ensure_request(core, now_ms, created) {
                return Some(ok_reply(id, text_result(&e, true)));
            }
            begun = core.assist_tool_begin(registry, name, &text, now_ms);
        }
        match begun {
            Begun::Done(result) => {
                let reply = self.finished(core, name, before, result, out);
                Some(ok_reply(id, reply))
            }
            Begun::Pending(pending) => {
                self.waiting.push(Waiting {
                    id,
                    tool: name.to_owned(),
                    pending,
                    before,
                });
                None
            }
        }
    }

    fn ensure_request<S: EngineSink>(
        &mut self,
        core: &mut AppCore<S>,
        now_ms: u64,
        created: &str,
    ) -> Result<(), String> {
        if self.owns_request && core.assist_run().is_some() {
            return Ok(());
        }
        self.owns_request = false;
        if core.assist_run().is_some() {
            return Err("Atomik Rack's assistant is answering a request from its own pane: try again in a moment".to_owned());
        }
        // A client of the bridge has no provider here: its requests keep the time limit.
        core.assist_begin_request(created, now_ms, false)?;
        self.owns_request = true;
        Ok(())
    }

    fn finished<S: EngineSink>(
        &self,
        core: &mut AppCore<S>,
        tool: &str,
        before: usize,
        result: ToolResult,
        out: &mut Outcome,
    ) -> Value {
        if !result.is_error {
            out.activity.push(tool.to_owned());
        }
        for entry in core.assist().proposals().iter().skip(before) {
            out.cards
                .push((entry.proposal.id.clone(), entry.proposal.title.clone()));
        }
        text_result(&result.content, result.is_error)
    }
}

fn is_limit(text: &str) -> bool {
    text.starts_with("this request has used its") || text.starts_with("this request has run for")
}

fn text_result(text: &str, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

fn ok_reply(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error_reply(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// What the client reads once, when it connects.
pub const INSTRUCTIONS: &str = "Atomik Rack, live: the song open in the user's running Atomik Rack. \
Call atomik_guide first: it gives the rules the in-app assistant follows (aliases such as t3, d12, c41; \
how to write proposals). Read with song_summary, get_notes, get_device, find_params, selection; \
draft notes with the generators; measure with the analyses. Changes are only ever proposals \
(propose, revise_proposal): the user previews and accepts them in the app's Assistant pane, \
nothing is applied by you.";

fn initialize_result() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": { "tools": { "listChanged": true } },
        "serverInfo": { "name": "atomik-rack-live", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

/// The rules of the in-app model, with what differs for an MCP client.
pub fn guide() -> String {
    let mut text = String::from(
        "You are connected to the song open in the user's running Atomik Rack, through the same tools as its built-in assistant. \
The user sees each tool you call as a quiet line in the Assistant pane, and each proposal as a card there that they preview, accept or reject. \
Nothing you do changes the song until they accept. Your own text is not shown in the app: tell the user in your chat what you proposed and why.\n\n",
    );
    text.push_str(&crate::assist::agent::prompt::system_prompt());
    text
}

/// The tools as MCP lists them: the registry's, and [`GUIDE_TOOL`].
pub fn tool_list(registry: &ToolRegistry) -> Vec<Value> {
    let mut tools = vec![json!({
        "name": GUIDE_TOOL,
        "description": "The rules the in-app assistant follows: aliases, how to read the song, how to write proposals. Call it first.",
        "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
    })];
    tools.extend(
        registry.tools().iter().map(
            |t| json!({ "name": t.name, "description": t.description, "inputSchema": t.schema }),
        ),
    );
    tools
}
