//! What both adapters share: the retry, the cancel, the streaming loop, the error mapping.

use crate::error::ProviderError;
use crate::http::{HttpRequest, MAX_RESPONSE, map_read_error};
use crate::message::{ChatRequest, Flow, Part, StreamEvent};
use crate::sendlog::{ExchangeMeta, Outcome, Sent, Transport};
use crate::sse::{SseEvent, SseParser};
use serde_json::Value;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How an overloaded provider is retried: once, after a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// The pause before the one retry.
    pub backoff: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            backoff: Duration::from_secs(2),
        }
    }
}

impl RetryPolicy {
    /// No pause (tests).
    pub fn immediate() -> Self {
        Self {
            backoff: Duration::ZERO,
        }
    }
}

pub(crate) fn cancelled(cancel: Option<&Arc<AtomicBool>>) -> bool {
    cancel.is_some_and(|c| c.load(Ordering::Relaxed))
}

pub(crate) fn check_cancel(cancel: Option<&Arc<AtomicBool>>) -> Result<(), ProviderError> {
    if cancelled(cancel) {
        Err(ProviderError::Cancelled)
    } else {
        Ok(())
    }
}

/// Sleeps `total`, waking often to see a cancel.
fn sleep_cancellable(
    total: Duration,
    cancel: Option<&Arc<AtomicBool>>,
) -> Result<(), ProviderError> {
    let slice = Duration::from_millis(50);
    let mut left = total;
    while !left.is_zero() {
        check_cancel(cancel)?;
        let step = left.min(slice);
        std::thread::sleep(step);
        left -= step;
    }
    check_cancel(cancel)
}

/// Runs `attempt`; when it fails as overloaded before anything reached the receiver, waits and
/// runs it once more. The closure sets its flag when it delivered an event.
pub(crate) fn with_retry<T>(
    retry: &RetryPolicy,
    cancel: Option<&Arc<AtomicBool>>,
    mut attempt: impl FnMut(&mut bool) -> Result<T, ProviderError>,
) -> Result<T, ProviderError> {
    let mut retried = false;
    loop {
        let mut delivered = false;
        match attempt(&mut delivered) {
            Err(ProviderError::Overloaded { .. }) if !delivered && !retried => {
                retried = true;
                sleep_cancellable(retry.backoff, cancel)?;
            }
            other => return other,
        }
    }
}

/// Hands events to the caller and notes that it did; the caller's `Stop` becomes a cancel.
pub(crate) struct Emitter<'a> {
    on: &'a mut dyn FnMut(StreamEvent) -> Flow,
    pub delivered: bool,
}

impl<'a> Emitter<'a> {
    pub fn new(on: &'a mut dyn FnMut(StreamEvent) -> Flow) -> Self {
        Self {
            on,
            delivered: false,
        }
    }

    pub fn emit(&mut self, event: StreamEvent) -> Result<(), ProviderError> {
        self.delivered = true;
        match (self.on)(event) {
            Flow::Continue => Ok(()),
            Flow::Stop => Err(ProviderError::Cancelled),
        }
    }
}

/// What a handler says after an event.
pub(crate) enum Step {
    Continue,
    Done,
}

/// Reads the answer chunk by chunk into events. Returns whether the stream said it was done
/// (`false`: the connection ended first).
pub(crate) fn pump_sse(
    body: &mut dyn Read,
    cancel: Option<&Arc<AtomicBool>>,
    mut handle: impl FnMut(SseEvent) -> Result<Step, ProviderError>,
) -> Result<bool, ProviderError> {
    let mut parser = SseParser::new();
    let mut buf = vec![0u8; 8 << 10];
    loop {
        check_cancel(cancel)?;
        let n = body.read(&mut buf).map_err(|e| map_read_error(&e))?;
        if n == 0 {
            if let Some(last) = parser.finish()
                && let Step::Done = handle(last)?
            {
                return Ok(true);
            }
            return Ok(false);
        }
        for event in parser.feed(&buf[..n]) {
            if let Step::Done = handle(event)? {
                return Ok(true);
            }
        }
    }
}

/// Reads the rest of a body, up to `cap` bytes.
pub(crate) fn read_capped(body: &mut dyn Read, cap: u64) -> Result<Vec<u8>, ProviderError> {
    let mut out = Vec::new();
    Read::take(&mut *body, cap + 1)
        .read_to_end(&mut out)
        .map_err(|e| map_read_error(&e))?;
    if out.len() as u64 > cap {
        return Err(ProviderError::TooLarge("the answer is over 8 MiB".into()));
    }
    Ok(out)
}

/// The words of an error body: the provider's own message, or the start of the text.
fn error_words(body: &[u8]) -> (String, Option<String>) {
    let json: Option<Value> = serde_json::from_slice(body).ok();
    if let Some(v) = &json {
        let message = v
            .pointer("/error/message")
            .and_then(Value::as_str)
            .or_else(|| v.get("error").and_then(Value::as_str))
            .or_else(|| v.get("message").and_then(Value::as_str));
        let id = v
            .get("request_id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        if let Some(m) = message {
            return (m.chars().take(500).collect(), id);
        }
    }
    let text = String::from_utf8_lossy(body);
    (text.trim().chars().take(300).collect(), None)
}

/// The error for an answer that is not a success.
pub(crate) fn status_error(
    status: u16,
    retry_after: Option<&str>,
    body: &[u8],
    header_request_id: Option<String>,
) -> ProviderError {
    let (message, body_request_id) = error_words(body);
    let message = if message.is_empty() {
        format!("HTTP {status}")
    } else {
        message
    };
    match status {
        401 | 403 => ProviderError::Auth(message),
        429 => ProviderError::RateLimit {
            retry_after: retry_after
                .and_then(|s| s.trim().parse::<u64>().ok())
                .map(Duration::from_secs),
            message,
        },
        500..=599 => ProviderError::Overloaded { status, message },
        400..=499 => ProviderError::BadRequest {
            message,
            request_id: header_request_id.or(body_request_id),
        },
        _ => ProviderError::Protocol(format!("HTTP {status}: {message}")),
    }
}

/// Reads the error body of a failed answer and maps it.
pub(crate) fn read_status_error(sent: &mut Sent) -> ProviderError {
    let mut body = Vec::new();
    // A failed read leaves what was read: the status alone says enough.
    let _ = (&mut sent.body).take(64 << 10).read_to_end(&mut body);
    let retry_after = sent.header("retry-after").map(str::to_owned);
    status_error(
        sent.status,
        retry_after.as_deref(),
        &body,
        sent.request_id(),
    )
}

/// One request that answers with one JSON document (the model list, a non-streaming turn).
/// `outcome` reads the tokens and the cost from the document for the log.
pub(crate) fn fetch_json(
    transport: &Transport,
    meta: &ExchangeMeta,
    request: HttpRequest,
    outcome: impl FnOnce(&Value) -> Outcome,
) -> Result<Value, ProviderError> {
    let mut sent = transport.send(meta, request)?;
    if !(200..300).contains(&sent.status) {
        let err = read_status_error(&mut sent);
        sent.finish(Outcome {
            error: Some(err.to_string()),
            ..Outcome::default()
        });
        return Err(err);
    }
    let read = read_capped(&mut sent.body, MAX_RESPONSE);
    let parsed = read.and_then(|bytes| {
        serde_json::from_slice::<Value>(&bytes)
            .map_err(|e| ProviderError::Protocol(format!("the answer is not JSON: {e}")))
    });
    match parsed {
        Ok(value) => {
            let out = outcome(&value);
            sent.finish(out);
            Ok(value)
        }
        Err(e) => {
            sent.finish(Outcome {
                error: Some(e.to_string()),
                ..Outcome::default()
            });
            Err(e)
        }
    }
}

/// What the request carries, for the send log: the caller's labels and the counts seen here.
pub(crate) fn kinds_for(req: &ChatRequest) -> Vec<String> {
    let mut kinds = req.content_kinds.clone();
    kinds.push(format!("messages: {}", req.messages.len()));
    if !req.tools.is_empty() {
        kinds.push(format!("tool definitions: {}", req.tools.len()));
    }
    let (mut results, mut images, mut clips) = (0usize, 0usize, 0usize);
    for m in &req.messages {
        for p in &m.parts {
            match p {
                Part::ToolResult { .. } => results += 1,
                Part::Image(_) => images += 1,
                Part::Audio(_) => clips += 1,
                _ => {}
            }
        }
    }
    if results > 0 {
        kinds.push(format!("tool results: {results}"));
    }
    if images > 0 {
        kinds.push(format!("images: {images}"));
    }
    if clips > 0 {
        kinds.push(format!("audio clips: {clips}"));
    }
    kinds
}

/// The arguments of a tool call: the parsed JSON, or the raw text as a string when it is not
/// valid JSON. Nothing at all is `{}`.
pub(crate) fn parse_args(raw: &str) -> Value {
    if raw.trim().is_empty() {
        return Value::Object(serde_json::Map::new());
    }
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_owned()))
}

/// The arguments as the text a provider wants back.
pub(crate) fn args_text(args: &Value) -> String {
    match args {
        Value::String(raw) => raw.clone(),
        other => other.to_string(),
    }
}
