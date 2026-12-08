//! The send log: a record for every request, written by the transport and not by its callers.
//!
//! The adapters can only reach the network through a [`Transport`], and a [`Transport`] writes a
//! [`SendLogRecord`] for every request it is asked to make: one that is refused (an address that
//! is not allowed), one that fails to connect, one that is answered, one that is cut short or
//! dropped half-read. Nothing can be sent without a record. The file that keeps the records and
//! the view that shows them belong to the application ([`SendLogSink`] is the seam).

use crate::http::{HttpError, HttpPost, HttpRequest, HttpResponse, header_value, parse_url};
use crate::message::Usage;
use serde::{Deserialize, Serialize};
use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// What stands in the log in place of a key.
pub const REDACTED: &str = "\u{2022}\u{2022}\u{2022}\u{2022}";

/// One request, as the user will see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SendLogRecord {
    /// When it was made, in seconds since the Unix epoch.
    pub time_secs: u64,
    /// The provider kind id (`anthropic`, `ollama`, ...).
    pub provider: String,
    /// The host the request went to.
    pub host: String,
    /// Whether the host is this computer.
    pub local: bool,
    /// The model.
    pub model: String,
    /// The provider's request id, when it gave one.
    pub request_id: Option<String>,
    /// The status code of the answer; `None` when there was none.
    pub status: Option<u16>,
    /// Why the request failed or ended early, in words; `None` for a request that finished.
    pub error: Option<String>,
    /// Bytes of the request body sent.
    pub bytes_up: u64,
    /// Bytes of the answer received.
    pub bytes_down: u64,
    /// Tokens used; `None` when unknown.
    pub usage: Option<Usage>,
    /// The cost in dollars; `None` when the model has no price.
    pub cost_usd: Option<f64>,
    /// What the request carried ("summary rev 18342", "notes of c21", "messages: 4").
    pub kinds: Vec<String>,
    /// The request as sent, the key redacted: the method and address, the headers, the body.
    pub request_text: String,
}

/// Where records go. The application's implementation writes the log file and feeds the view.
pub trait SendLogSink: Send + Sync {
    /// Takes one record. Called once per request, from the worker.
    fn record(&self, record: SendLogRecord);
}

/// What the caller knows about a request before it is sent.
#[derive(Debug, Clone, Default)]
pub struct ExchangeMeta {
    /// The provider kind id.
    pub provider: String,
    /// The model.
    pub model: String,
    /// What the request carries.
    pub kinds: Vec<String>,
}

/// What the caller learns by reading the answer.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    /// The provider's request id, when it came in the body rather than a header.
    pub request_id: Option<String>,
    /// The tokens used.
    pub usage: Option<Usage>,
    /// The cost.
    pub cost_usd: Option<f64>,
    /// Why it ended badly, in words.
    pub error: Option<String>,
}

/// The seconds since the Unix epoch.
// Justification: stamps the send log for the user; the worker thread of the assistant only,
// never the engine or anything rendered.
#[allow(clippy::disallowed_methods)]
pub fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The way to the network: an [`HttpPost`] that cannot be used without writing records.
#[derive(Clone)]
pub struct Transport {
    inner: Arc<dyn HttpPost>,
    sink: Arc<dyn SendLogSink>,
    clock: fn() -> u64,
}

impl std::fmt::Debug for Transport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Transport").finish_non_exhaustive()
    }
}

impl Transport {
    /// A transport over `inner` that writes every request to `sink`.
    pub fn new(inner: Arc<dyn HttpPost>, sink: Arc<dyn SendLogSink>) -> Self {
        Self {
            inner,
            sink,
            clock: unix_seconds,
        }
    }

    /// The same transport with another clock (tests).
    #[must_use]
    pub fn with_clock(mut self, clock: fn() -> u64) -> Self {
        self.clock = clock;
        self
    }

    /// Sends `request`. The record is written when the answer has been read ([`Sent::finish`]),
    /// when [`Sent`] is dropped, or at once when the request fails before an answer.
    pub fn send(&self, meta: &ExchangeMeta, request: HttpRequest) -> Result<Sent, HttpError> {
        let (host, local) = parse_url(&request.url).map_or_else(
            |_| (String::new(), false),
            |p| {
                let local = crate::http::is_local_host(&p.host);
                (p.host, local)
            },
        );
        let mut record = SendLogRecord {
            time_secs: (self.clock)(),
            provider: meta.provider.clone(),
            host,
            local,
            model: meta.model.clone(),
            request_id: None,
            status: None,
            error: None,
            bytes_up: request.body.len() as u64,
            bytes_down: 0,
            usage: None,
            cost_usd: None,
            kinds: meta.kinds.clone(),
            request_text: redact_request(&request),
        };
        let checked = crate::http::check_url(&request.url);
        let answer = match checked {
            Ok(_) => self.inner.send(&request),
            Err(e) => Err(e),
        };
        match answer {
            Ok(response) => {
                record.status = Some(response.status);
                record.request_id = header_value(&response.headers, "request-id")
                    .or_else(|| header_value(&response.headers, "x-request-id"))
                    .map(str::to_owned);
                let down = Arc::new(AtomicU64::new(0));
                let HttpResponse {
                    status,
                    headers,
                    body,
                } = response;
                Ok(Sent {
                    status,
                    headers,
                    body: Box::new(CountingReader {
                        inner: body,
                        count: Arc::clone(&down),
                    }),
                    pending: Some(Pending {
                        sink: Arc::clone(&self.sink),
                        record,
                        down,
                    }),
                })
            }
            Err(e) => {
                record.error = Some(e.to_string());
                self.sink.record(record);
                Err(e)
            }
        }
    }
}

struct Pending {
    sink: Arc<dyn SendLogSink>,
    record: SendLogRecord,
    down: Arc<AtomicU64>,
}

impl Pending {
    fn write(mut self, outcome: Outcome) {
        self.record.bytes_down = self.down.load(Ordering::Relaxed);
        if outcome.request_id.is_some() {
            self.record.request_id = outcome.request_id;
        }
        self.record.usage = outcome.usage;
        self.record.cost_usd = outcome.cost_usd;
        self.record.error = outcome.error;
        self.sink.record(self.record);
    }
}

struct CountingReader {
    inner: Box<dyn Read + Send>,
    count: Arc<AtomicU64>,
}

impl Read for CountingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.count.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

/// An answer being read. Ends with [`Sent::finish`]; dropped without it, the record says the
/// request was abandoned.
pub struct Sent {
    /// The status code.
    pub status: u16,
    /// The headers.
    pub headers: Vec<(String, String)>,
    /// The body, counted as it is read.
    pub body: Box<dyn Read + Send>,
    pending: Option<Pending>,
}

impl std::fmt::Debug for Sent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sent")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Sent {
    /// The first header called `name` (any case).
    pub fn header(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }

    /// The provider's request id from the headers.
    pub fn request_id(&self) -> Option<String> {
        self.header("request-id")
            .or_else(|| self.header("x-request-id"))
            .map(str::to_owned)
    }

    /// Writes the record with what the caller learned.
    pub fn finish(mut self, outcome: Outcome) {
        if let Some(pending) = self.pending.take() {
            pending.write(outcome);
        }
    }
}

impl Drop for Sent {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.write(Outcome {
                error: Some("the answer was not read to its end".into()),
                ..Outcome::default()
            });
        }
    }
}

/// Whether a header carries a secret.
fn is_secret_header(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(
        n.as_str(),
        "x-api-key" | "authorization" | "proxy-authorization" | "api-key" | "x-goog-api-key"
    )
}

/// The request as text for the log: the line, the headers with every secret replaced by dots,
/// and the body with any occurrence of a secret replaced too (defence in depth: a key must not
/// reach the log through the body either).
pub fn redact_request(request: &HttpRequest) -> String {
    let mut secrets: Vec<&str> = Vec::new();
    let mut out = format!("{} {}\n", request.method.as_str(), request.url);
    for (name, value) in &request.headers {
        if is_secret_header(name) {
            let (scheme, secret) = match value.split_once(' ') {
                Some((s, rest)) if s.eq_ignore_ascii_case("bearer") => (Some(s), rest),
                _ => (None, value.as_str()),
            };
            if !secret.is_empty() {
                secrets.push(secret);
            }
            match scheme {
                Some(s) => out.push_str(&format!("{name}: {s} {REDACTED}\n")),
                None => out.push_str(&format!("{name}: {REDACTED}\n")),
            }
        } else {
            out.push_str(&format!("{name}: {value}\n"));
        }
    }
    out.push('\n');
    out.push_str(&omit_attachments(&String::from_utf8_lossy(&request.body)));
    for secret in secrets {
        if secret.len() >= 4 {
            out = out.replace(secret, REDACTED);
        }
    }
    out
}

/// The shortest run of base64 characters taken for the data of an attachment.
const ATTACHMENT_RUN: usize = 2_000;

/// `text` with the data of every attachment (a long run of base64 characters: a picture or a
/// sound clip, in either provider's shape) replaced by a note of its size, so the viewer shows
/// "audio 3.1 MB bars 25-40" from the request's kinds and never the bytes.
fn omit_attachments(text: &str) -> String {
    let is_b64 = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=');
    let mut out = String::with_capacity(text.len().min(64 * 1024));
    let mut rest = text;
    while !rest.is_empty() {
        let run: usize = rest
            .char_indices()
            .find(|(_, c)| !is_b64(*c))
            .map_or(rest.len(), |(i, _)| i);
        if run >= ATTACHMENT_RUN {
            out.push_str(&format!("[attachment: {} bytes not shown]", run / 4 * 3));
            rest = &rest[run..];
        } else if run > 0 {
            out.push_str(&rest[..run]);
            rest = &rest[run..];
        } else {
            let c = rest.chars().next().map_or(1, char::len_utf8);
            out.push_str(&rest[..c]);
            rest = &rest[c..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_of_an_attachment_never_reaches_the_log_text() {
        let data = "QUJD".repeat(3_000);
        let body = format!(
            "{{\"messages\":[{{\"content\":[{{\"type\":\"input_audio\",\"input_audio\":{{\"data\":\"{data}\",\"format\":\"wav\"}}}}]}}]}}"
        );
        let text = redact_request(&req(&[], &body));
        assert!(!text.contains("QUJDQUJD"));
        assert!(text.contains("[attachment: 9000 bytes not shown]"));
        assert!(
            text.contains("\"format\":\"wav\""),
            "the rest of the body stays"
        );
    }

    fn req(headers: &[(&str, &str)], body: &str) -> HttpRequest {
        HttpRequest::post(
            "https://api.example.com/v1/x",
            headers
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            body.as_bytes().to_vec(),
        )
    }

    #[test]
    fn the_key_headers_are_redacted() {
        let t = redact_request(&req(
            &[
                ("x-api-key", "sk-test-FAKE"),
                ("Authorization", "Bearer sk-test-FAKE2"),
                ("content-type", "application/json"),
            ],
            "{}",
        ));
        assert!(t.contains("x-api-key: \u{2022}\u{2022}\u{2022}\u{2022}"));
        assert!(t.contains("Authorization: Bearer \u{2022}\u{2022}\u{2022}\u{2022}"));
        assert!(t.contains("content-type: application/json"));
        assert!(!t.contains("FAKE"));
    }

    #[test]
    fn a_key_in_the_body_is_scrubbed_too() {
        let t = redact_request(&req(
            &[("x-api-key", "sk-test-FAKE")],
            "{\"text\":\"my key is sk-test-FAKE ok\"}",
        ));
        assert!(!t.contains("sk-test-FAKE"));
        assert!(t.contains("my key is \u{2022}\u{2022}\u{2022}\u{2022} ok"));
    }
}
