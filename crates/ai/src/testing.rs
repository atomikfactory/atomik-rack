//! Fakes for tests, public so the application's tests use them too: [`FakeHttp`] (scripted
//! answers over the real transport rules), [`MemorySink`] (the send log in memory) and
//! [`FakeProvider`] (a scripted model). This module is always built (it needs nothing but the
//! standard library); nothing in the program's own code paths uses it.

use crate::error::ProviderError;
use crate::http::{HttpError, HttpPost, HttpRequest, HttpResponse, check_url};
use crate::message::{
    Capabilities, ChatRequest, ChatTurn, Flow, Message, Part, Role, StopReason, StreamEvent, Usage,
};
use crate::provider::{ChatProvider, ModelInfo, ProviderInfo, ProviderKind};
use crate::sendlog::{SendLogRecord, SendLogSink};
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{self, Read};
use std::sync::{Arc, Mutex};

/// One scripted answer of [`FakeHttp`].
#[derive(Debug, Clone)]
pub struct FakeReply {
    status: u16,
    headers: Vec<(String, String)>,
    chunks: Vec<Vec<u8>>,
    then_error: Option<io::ErrorKind>,
    connect_error: Option<HttpError>,
}

impl FakeReply {
    fn base(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            chunks: Vec::new(),
            then_error: None,
            connect_error: None,
        }
    }

    /// A 200 answer whose body arrives in these chunks (cut wherever the test wants).
    pub fn sse(chunks: &[&str]) -> Self {
        let mut r = Self::base(200);
        r.headers
            .push(("content-type".into(), "text/event-stream".into()));
        r.chunks = chunks.iter().map(|c| c.as_bytes().to_vec()).collect();
        r
    }

    /// An answer with a status and a JSON body.
    pub fn json(status: u16, body: &str) -> Self {
        let mut r = Self::base(status);
        r.headers
            .push(("content-type".into(), "application/json".into()));
        r.chunks = vec![body.as_bytes().to_vec()];
        r
    }

    /// A request that fails before any answer.
    pub fn failing(error: HttpError) -> Self {
        let mut r = Self::base(0);
        r.connect_error = Some(error);
        r
    }

    /// Adds a header to the answer.
    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// After the chunks, reading fails with this kind of error (a connection that dies).
    #[must_use]
    pub fn then_io_error(mut self, kind: io::ErrorKind) -> Self {
        self.then_error = Some(kind);
        self
    }
}

struct ChunkReader {
    chunks: VecDeque<Vec<u8>>,
    current: Vec<u8>,
    pos: usize,
    then_error: Option<io::ErrorKind>,
}

impl Read for ChunkReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.pos >= self.current.len() {
            match self.chunks.pop_front() {
                Some(c) => {
                    self.current = c;
                    self.pos = 0;
                }
                None => {
                    return match self.then_error {
                        Some(kind) => Err(io::Error::new(kind, "the connection died")),
                        None => Ok(0),
                    };
                }
            }
        }
        let n = out.len().min(self.current.len() - self.pos);
        out[..n].copy_from_slice(&self.current[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// A client that answers from a script and remembers every request it was given. It applies
/// the address rule like the real one, so a test sees a refused address too.
#[derive(Debug, Default)]
pub struct FakeHttp {
    queue: Mutex<VecDeque<FakeReply>>,
    seen: Mutex<Vec<HttpRequest>>,
}

impl FakeHttp {
    /// A client with no scripted answers (every request fails until one is pushed).
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the answer of the next request not yet answered.
    pub fn push(&self, reply: FakeReply) -> &Self {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(reply);
        }
        self
    }

    /// The requests made so far, in order.
    pub fn requests(&self) -> Vec<HttpRequest> {
        self.seen.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// How many requests were made.
    pub fn count(&self) -> usize {
        self.requests().len()
    }
}

impl HttpPost for FakeHttp {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        check_url(&request.url)?;
        if request.body.len() > request.max_body {
            return Err(HttpError::TooLarge("over the request limit".into()));
        }
        if let Ok(mut seen) = self.seen.lock() {
            seen.push(request.clone());
        }
        let reply = self
            .queue
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front())
            .ok_or_else(|| HttpError::Network("no scripted answer".into()))?;
        if let Some(e) = reply.connect_error {
            return Err(e);
        }
        Ok(HttpResponse {
            status: reply.status,
            headers: reply.headers,
            body: Box::new(ChunkReader {
                chunks: reply.chunks.into(),
                current: Vec::new(),
                pos: 0,
                then_error: reply.then_error,
            }),
        })
    }
}

/// A send log kept in memory.
#[derive(Debug, Default)]
pub struct MemorySink {
    records: Mutex<Vec<SendLogRecord>>,
}

impl MemorySink {
    /// An empty log.
    pub fn new() -> Self {
        Self::default()
    }

    /// The records so far, in order.
    pub fn records(&self) -> Vec<SendLogRecord> {
        self.records.lock().map(|r| r.clone()).unwrap_or_default()
    }

    /// How many records.
    pub fn len(&self) -> usize {
        self.records().len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl SendLogSink for MemorySink {
    fn record(&self, record: SendLogRecord) {
        if let Ok(mut r) = self.records.lock() {
            r.push(record);
        }
    }
}

/// A transport over a fresh [`FakeHttp`] and [`MemorySink`], with the handles for assertions
/// and a fixed clock.
pub fn fake_transport() -> (crate::Transport, Arc<FakeHttp>, Arc<MemorySink>) {
    let http = Arc::new(FakeHttp::new());
    let sink = Arc::new(MemorySink::new());
    let transport = crate::Transport::new(
        Arc::clone(&http) as Arc<dyn HttpPost>,
        Arc::clone(&sink) as Arc<dyn SendLogSink>,
    )
    .with_clock(|| 1_700_000_000);
    (transport, http, sink)
}

/// A check on the request a [`FakeProvider`] step is given.
pub type Matcher = Box<dyn Fn(&ChatRequest) -> bool + Send>;

/// A matcher: the last message of the request is a user message whose text contains `needle`.
pub fn last_user_contains(needle: &str) -> Matcher {
    let needle = needle.to_owned();
    Box::new(move |req| {
        req.messages
            .last()
            .is_some_and(|m| m.role == Role::User && m.text().contains(&needle))
    })
}

/// A matcher: the last message carries a result for the tool call `id`.
pub fn ends_with_result_for(id: &str) -> Matcher {
    let id = id.to_owned();
    Box::new(move |req| {
        req.messages.last().is_some_and(|m| {
            m.parts
                .iter()
                .any(|p| matches!(p, Part::ToolResult { id: i, .. } if *i == id))
        })
    })
}

/// A matcher: the tool `name` is on offer.
pub fn offers_tool(name: &str) -> Matcher {
    let name = name.to_owned();
    Box::new(move |req| req.tools.iter().any(|t| t.name == name))
}

enum Item {
    Text(String),
    Tool { name: String, args: Value },
}

/// What a scripted step answers.
pub struct Reply {
    items: Vec<Item>,
    usage: Option<Usage>,
    stop: Option<StopReason>,
    error: Option<ProviderError>,
}

impl Reply {
    fn empty() -> Self {
        Self {
            items: Vec::new(),
            usage: None,
            stop: None,
            error: None,
        }
    }

    /// An answer of text.
    pub fn text(text: &str) -> Self {
        Self::empty().and_text(text)
    }

    /// An answer that calls one tool.
    pub fn tool_call(name: &str, args: Value) -> Self {
        Self::empty().and_tool_call(name, args)
    }

    /// An answer that fails.
    pub fn error(error: ProviderError) -> Self {
        let mut r = Self::empty();
        r.error = Some(error);
        r
    }

    /// Adds text.
    #[must_use]
    pub fn and_text(mut self, text: &str) -> Self {
        self.items.push(Item::Text(text.to_owned()));
        self
    }

    /// Adds a tool call.
    #[must_use]
    pub fn and_tool_call(mut self, name: &str, args: Value) -> Self {
        self.items.push(Item::Tool {
            name: name.to_owned(),
            args,
        });
        self
    }

    /// Sets the tokens reported.
    #[must_use]
    pub fn with_usage(mut self, usage: Usage) -> Self {
        self.usage = Some(usage);
        self
    }

    /// Sets the stop reason (the default is tool use when there is a call, else end of turn).
    #[must_use]
    pub fn with_stop(mut self, stop: StopReason) -> Self {
        self.stop = Some(stop);
        self
    }
}

struct Step {
    expect: Option<Matcher>,
    reply: Reply,
}

/// A provider maker (what the assistant's worker calls to get its provider) that hands out
/// `provider` once, then fails with "the provider was already used". The one place a scripted
/// model is wrapped for the worker: the application's tests and the QA server share it.
pub fn maker_of(
    provider: FakeProvider,
) -> Arc<dyn Fn() -> Result<Box<dyn ChatProvider>, String> + Send + Sync> {
    let slot = Mutex::new(Some(provider));
    Arc::new(move || {
        slot.lock()
            .ok()
            .and_then(|mut s| s.take())
            .map(|p| Box::new(p) as Box<dyn ChatProvider>)
            .ok_or_else(|| "the provider was already used".to_owned())
    })
}

/// What a test can see of a [`FakeProvider`] after it has moved into a worker.
#[derive(Debug, Clone, Default)]
pub struct FakeHandle {
    seen: Arc<Mutex<Vec<ChatRequest>>>,
    unmet: Arc<Mutex<Vec<String>>>,
    left: Arc<Mutex<usize>>,
}

impl FakeHandle {
    /// The requests received, in order.
    pub fn requests(&self) -> Vec<ChatRequest> {
        self.seen.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// The expectations that did not hold.
    pub fn unmet(&self) -> Vec<String> {
        self.unmet.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// How many scripted steps were not used.
    pub fn remaining(&self) -> usize {
        self.left.lock().map(|n| *n).unwrap_or(0)
    }
}

/// A scripted model: deterministic, no network. Each request takes the next step; a step may
/// expect something of the request, and answers with text, tool calls and tokens. It streams
/// the events a real provider would (words, split tool arguments).
pub struct FakeProvider {
    info: ProviderInfo,
    caps: Capabilities,
    models: Vec<ModelInfo>,
    steps: VecDeque<Step>,
    next_call: u32,
    handle: FakeHandle,
}

impl Default for FakeProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeProvider {
    /// A provider with an empty script.
    pub fn new() -> Self {
        Self {
            info: ProviderInfo {
                kind: ProviderKind::Custom,
                display_name: "Fake provider".into(),
                host: "localhost".into(),
                is_local: true,
                model: "fake-model".into(),
            },
            caps: Capabilities {
                tools: true,
                streaming_tools: true,
                image_in: false,
                audio_in: false,
                prompt_cache: false,
                usage_in_stream: true,
            },
            models: vec![ModelInfo {
                id: "fake-model".into(),
                display_name: "Fake model".into(),
                context_window: None,
                max_output: None,
            }],
            steps: VecDeque::new(),
            next_call: 0,
            handle: FakeHandle::default(),
        }
    }

    /// Adds a step with no expectation.
    #[must_use]
    pub fn then(mut self, reply: Reply) -> Self {
        self.steps.push_back(Step {
            expect: None,
            reply,
        });
        self.sync_left();
        self
    }

    /// Adds a step that expects the request to satisfy `matcher`.
    #[must_use]
    pub fn expect_then(mut self, matcher: Matcher, reply: Reply) -> Self {
        self.steps.push_back(Step {
            expect: Some(matcher),
            reply,
        });
        self.sync_left();
        self
    }

    /// Sets what the provider says it can do.
    #[must_use]
    pub fn with_capabilities(mut self, caps: Capabilities) -> Self {
        self.caps = caps;
        self
    }

    /// The handle to inspect the provider from the test after it moved.
    pub fn handle(&self) -> FakeHandle {
        self.handle.clone()
    }

    fn sync_left(&self) {
        if let Ok(mut n) = self.handle.left.lock() {
            *n = self.steps.len();
        }
    }
}

fn bad(message: String) -> ProviderError {
    ProviderError::BadRequest {
        message,
        request_id: None,
    }
}

impl ChatProvider for FakeProvider {
    fn info(&self) -> &ProviderInfo {
        &self.info
    }

    fn capabilities(&self) -> Capabilities {
        self.caps
    }

    fn list_models(&mut self) -> Result<Vec<ModelInfo>, ProviderError> {
        Ok(self.models.clone())
    }

    fn send(
        &mut self,
        req: &ChatRequest,
        on: &mut dyn FnMut(StreamEvent) -> Flow,
    ) -> Result<ChatTurn, ProviderError> {
        let number = self.handle.requests().len() + 1;
        if let Ok(mut s) = self.handle.seen.lock() {
            s.push(req.clone());
        }
        let cancelled = || {
            req.cancel
                .as_ref()
                .is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed))
        };
        if cancelled() {
            return Err(ProviderError::Cancelled);
        }
        let step = self.steps.pop_front();
        self.sync_left();
        let Some(step) = step else {
            let why = format!("request {number}: the script is exhausted");
            if let Ok(mut u) = self.handle.unmet.lock() {
                u.push(why.clone());
            }
            return Err(bad(why));
        };
        if let Some(matcher) = &step.expect
            && !matcher(req)
        {
            let why = format!("request {number}: the expectation of this step did not hold");
            if let Ok(mut u) = self.handle.unmet.lock() {
                u.push(why.clone());
            }
            return Err(bad(why));
        }
        let reply = step.reply;
        let mut parts = Vec::new();
        let mut any_call = false;
        let mut emit = |e: StreamEvent| -> Result<(), ProviderError> {
            if cancelled() {
                return Err(ProviderError::Cancelled);
            }
            match on(e) {
                Flow::Continue => Ok(()),
                Flow::Stop => Err(ProviderError::Cancelled),
            }
        };
        for item in reply.items {
            match item {
                Item::Text(text) => {
                    for word in text.split_inclusive(' ') {
                        emit(StreamEvent::TextDelta(word.to_owned()))?;
                    }
                    parts.push(Part::Text(text));
                }
                Item::Tool { name, args } => {
                    any_call = true;
                    self.next_call += 1;
                    let id = format!("toolu_fake_{}", self.next_call);
                    emit(StreamEvent::ToolCallStart {
                        id: id.clone(),
                        name: name.clone(),
                    })?;
                    let text = args.to_string();
                    let mut cut = text.len() / 2;
                    while !text.is_char_boundary(cut) {
                        cut += 1;
                    }
                    let (a, b) = text.split_at(cut);
                    for piece in [a, b] {
                        if !piece.is_empty() {
                            emit(StreamEvent::ToolArgsDelta {
                                id: id.clone(),
                                json: piece.to_owned(),
                            })?;
                        }
                    }
                    emit(StreamEvent::ToolCallEnd { id: id.clone() })?;
                    parts.push(Part::ToolCall { id, name, args });
                }
            }
        }
        if let Some(e) = reply.error {
            return Err(e);
        }
        let stop = reply.stop.unwrap_or(if any_call {
            StopReason::ToolUse
        } else {
            StopReason::EndTurn
        });
        if let Some(u) = reply.usage {
            emit(StreamEvent::Usage(u))?;
        }
        emit(StreamEvent::Stop(stop.clone()))?;
        Ok(ChatTurn {
            message: Message {
                role: Role::Assistant,
                parts,
            },
            stop,
            usage: reply.usage,
            request_id: Some(format!("fake-{number}")),
        })
    }
}
