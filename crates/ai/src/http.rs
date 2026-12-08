//! The network seam of the assistant: one request, one streamed answer.
//!
//! Everything the assistant sends goes through [`HttpPost`]. The real client ([`UreqPost`]) is a
//! small blocking client on rustls; tests use [`crate::testing::FakeHttp`], so no test reaches
//! the network. The address rule lives here ([`check_url`]): HTTPS, except this computer.

use crate::error::ProviderError;
use std::io::{self, Read};
use std::sync::mpsc;
use std::time::Duration;

/// The largest request body, in bytes.
pub const MAX_REQUEST: usize = 4 << 20;
/// The largest request body of a request that carries audio or a picture the user switched on for
/// that one request, in bytes.
pub const MAX_REQUEST_ATTACHMENT: usize = 20 << 20;
/// The largest answer read, in bytes (the whole stream).
pub const MAX_RESPONSE: u64 = 8 << 20;
/// How long a connection may take to open.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the answer may be silent between two chunks of bytes: a slow stream finishes, a
/// dead one fails.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// The idle time for a server on this computer: a model that runs partly on the processor can
/// think for minutes over a long prompt, and Ollama holds a tool call back until it is whole.
pub const LOCAL_IDLE_TIMEOUT: Duration = Duration::from_secs(300);
/// How long the head of the answer may take. Longer than the idle time because a server that
/// does not stream (a local model answering a tool turn in one piece) says nothing until done.
pub const HEAD_TIMEOUT: Duration = Duration::from_secs(300);
/// The upper bound of one whole answer, so a reader that nobody waits for ends by itself.
const BODY_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// The generic User-Agent: the program name and version, nothing else.
pub const USER_AGENT: &str = concat!("atomik-rack/", env!("CARGO_PKG_VERSION"));

/// What the request asks of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// A read (the list of models).
    Get,
    /// A model turn.
    Post,
}

impl Method {
    /// The method's name as sent.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

/// One request: the address, the headers (the key is one of them), the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// GET or POST.
    pub method: Method,
    /// The address.
    pub url: String,
    /// The headers, without the User-Agent (the client adds that one).
    pub headers: Vec<(String, String)>,
    /// The body (empty for GET).
    pub body: Vec<u8>,
    /// The largest body the client sends: [`MAX_REQUEST`], or [`MAX_REQUEST_ATTACHMENT`] for a
    /// request with an attachment ([`HttpRequest::with_attachment_cap`]).
    pub max_body: usize,
}

impl HttpRequest {
    /// A POST.
    pub fn post(url: impl Into<String>, headers: Vec<(String, String)>, body: Vec<u8>) -> Self {
        Self {
            method: Method::Post,
            url: url.into(),
            headers,
            body,
            max_body: MAX_REQUEST,
        }
    }

    /// Raises the body cap to [`MAX_REQUEST_ATTACHMENT`] when `attached` (the request carries
    /// audio or a picture the user switched on for it).
    #[must_use]
    pub fn with_attachment_cap(mut self, attached: bool) -> Self {
        if attached {
            self.max_body = MAX_REQUEST_ATTACHMENT;
        }
        self
    }

    /// A GET.
    pub fn get(url: impl Into<String>, headers: Vec<(String, String)>) -> Self {
        Self {
            method: Method::Get,
            url: url.into(),
            headers,
            body: Vec::new(),
            max_body: MAX_REQUEST,
        }
    }
}

/// The answer: a status, the headers, and the body as a stream of bytes.
pub struct HttpResponse {
    /// The status code.
    pub status: u16,
    /// The headers (names as the server sent them).
    pub headers: Vec<(String, String)>,
    /// The body, read as it arrives.
    pub body: Box<dyn Read + Send>,
}

impl std::fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .finish_non_exhaustive()
    }
}

impl HttpResponse {
    /// The first header called `name` (any case).
    pub fn header(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }
}

/// The first header called `name` (any case) of a list.
pub fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Why no answer came.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    /// The request could not be made (no network, a refused connection, a bad certificate).
    #[error("request failed: {0}")]
    Network(String),
    /// A step took longer than its time.
    #[error("timed out: {0}")]
    TimedOut(String),
    /// The address is neither HTTPS nor on this computer.
    #[error("not an allowed address: {0}")]
    Insecure(String),
    /// The request is over its size limit.
    #[error("request too large: {0}")]
    TooLarge(String),
}

impl From<HttpError> for ProviderError {
    fn from(e: HttpError) -> Self {
        match e {
            HttpError::Network(m) | HttpError::TimedOut(m) => Self::Network(m),
            HttpError::Insecure(m) => Self::InsecureAddress(m),
            HttpError::TooLarge(m) => Self::TooLarge(m),
        }
    }
}

/// A client that sends one request and returns the answer as it arrives.
pub trait HttpPost: Send + Sync {
    /// Sends `request`. A non-2xx status is an answer, not an error.
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError>;
}

/// The parts of an address the program looks at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    /// `https` (true) or `http` (false).
    pub https: bool,
    /// The host (without brackets or port).
    pub host: String,
    /// The path and query, starting with `/` (or empty).
    pub path: String,
}

/// Splits an `http://` or `https://` address. An address with user information, a space or a
/// backslash is refused (it would hide the real host).
pub fn parse_url(url: &str) -> Result<ParsedUrl, HttpError> {
    let bad = |why: &str| HttpError::Insecure(format!("{why}: {url}"));
    let (https, rest) = if let Some(r) = strip_prefix_ci(url, "https://") {
        (true, r)
    } else if let Some(r) = strip_prefix_ci(url, "http://") {
        (false, r)
    } else {
        return Err(bad("the address is not http or https"));
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    if authority.is_empty()
        || authority.contains(['@', ' ', '\\', '\t', '\r', '\n'])
        || url.contains(['\r', '\n'])
    {
        return Err(bad("the address has no usable host"));
    }
    let host = if let Some(inner) = authority.strip_prefix('[') {
        inner.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return Err(bad("the address has no host"));
    }
    Ok(ParsedUrl {
        https,
        host: host.to_owned(),
        path: path.to_owned(),
    })
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s.is_char_boundary(prefix.len()) {
        let (head, tail) = s.split_at(prefix.len());
        head.eq_ignore_ascii_case(prefix).then_some(tail)
    } else {
        None
    }
}

/// Whether `host` is this computer: `localhost`, `127.0.0.1` or `::1`, nothing else.
pub fn is_local_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1"
}

/// The address rule: HTTPS, except `http` to this computer. Returns the parsed address.
pub fn check_url(url: &str) -> Result<ParsedUrl, HttpError> {
    let parsed = parse_url(url)?;
    if parsed.https || is_local_host(&parsed.host) {
        Ok(parsed)
    } else {
        Err(HttpError::Insecure(format!(
            "plain http is only allowed for this computer: {url}"
        )))
    }
}

/// Joins a base address and a path with exactly one `/` between them.
pub fn join_url(base: &str, path: &str) -> String {
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        path.trim_start_matches('/')
    )
}

/// The real client: rustls with the bundled roots, HTTPS only (except this computer), no
/// redirect, no cookie store, a generic User-Agent, a connect time of 10 s and an idle time of
/// 60 s between bytes of the answer (5 min for this computer), an answer cap of 8 MiB and a request cap of 4 MiB. It
/// follows the proxy settings of the environment, except for this computer.
#[derive(Debug, Clone, Copy, Default)]
pub struct UreqPost {
    /// Another idle time than the standard one (tests).
    idle: Option<Duration>,
}

impl UreqPost {
    /// A client with the standard times.
    pub fn new() -> Self {
        Self::default()
    }

    /// A client with another idle time (tests).
    pub fn with_idle(idle: Duration) -> Self {
        Self { idle: Some(idle) }
    }
}

fn map_ureq(e: ureq::Error) -> HttpError {
    match e {
        ureq::Error::Timeout(t) => HttpError::TimedOut(t.to_string()),
        other => HttpError::Network(other.to_string()),
    }
}

impl HttpPost for UreqPost {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        let parsed = check_url(&request.url)?;
        if request.body.len() > request.max_body {
            return Err(HttpError::TooLarge(format!(
                "{} bytes, the limit is {}",
                request.body.len(),
                request.max_body
            )));
        }
        let local = is_local_host(&parsed.host);
        let mut config = ureq::Agent::config_builder()
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(HEAD_TIMEOUT))
            .timeout_send_body(Some(IDLE_TIMEOUT))
            .timeout_recv_body(Some(BODY_TIMEOUT))
            .max_redirects(0)
            .http_status_as_error(false)
            .https_only(!local)
            .user_agent(USER_AGENT);
        if local {
            // A proxy of the environment must never be asked to reach this computer.
            config = config.proxy(None);
        }
        let agent: ureq::Agent = config.build().into();
        let response = match request.method {
            Method::Get => {
                let mut r = agent.get(request.url.as_str());
                for (k, v) in &request.headers {
                    r = r.header(k.as_str(), v.as_str());
                }
                r.call()
            }
            Method::Post => {
                let mut r = agent.post(request.url.as_str());
                for (k, v) in &request.headers {
                    r = r.header(k.as_str(), v.as_str());
                }
                r.send(&request.body[..])
            }
        }
        .map_err(map_ureq)?;
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
            .collect();
        let reader = response
            .into_body()
            .into_with_config()
            .limit(MAX_RESPONSE + (64 << 10))
            .reader();
        Ok(HttpResponse {
            status,
            headers,
            body: Box::new(pump(
                reader,
                self.idle.unwrap_or(if local {
                    LOCAL_IDLE_TIMEOUT
                } else {
                    IDLE_TIMEOUT
                }),
            )?),
        })
    }
}

/// Reads the answer on a thread of its own and hands the chunks over a channel, so the reader
/// the caller holds can give up after an idle time and enforce the size cap.
fn pump(
    mut source: impl Read + Send + 'static,
    idle: Duration,
) -> Result<ChannelReader, HttpError> {
    let (tx, rx) = mpsc::sync_channel::<io::Result<Vec<u8>>>(16);
    std::thread::Builder::new()
        .name("atomik-ai-read".into())
        .spawn(move || {
            let mut buf = vec![0u8; 16 << 10];
            let mut total = 0u64;
            loop {
                match source.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        total += n as u64;
                        if total > MAX_RESPONSE {
                            let _ = tx.send(Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "the answer is too large",
                            )));
                            break;
                        }
                        if tx.send(Ok(buf[..n].to_vec())).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        break;
                    }
                }
            }
        })
        .map_err(|e| HttpError::Network(e.to_string()))?;
    Ok(ChannelReader {
        rx,
        idle,
        chunk: Vec::new(),
        pos: 0,
    })
}

struct ChannelReader {
    rx: mpsc::Receiver<io::Result<Vec<u8>>>,
    idle: Duration,
    chunk: Vec<u8>,
    pos: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if self.pos >= self.chunk.len() {
            match self.rx.recv_timeout(self.idle) {
                Ok(Ok(chunk)) => {
                    self.chunk = chunk;
                    self.pos = 0;
                }
                Ok(Err(e)) => return Err(e),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("no data for {} s", self.idle.as_secs()),
                    ));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(0),
            }
        }
        let n = out.len().min(self.chunk.len() - self.pos);
        out[..n].copy_from_slice(&self.chunk[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// Turns a read error of the answer into a [`ProviderError`].
pub(crate) fn map_read_error(e: &io::Error) -> ProviderError {
    match e.kind() {
        io::ErrorKind::TimedOut => ProviderError::Network(format!("the answer stalled: {e}")),
        io::ErrorKind::InvalidData if e.to_string().contains("too large") => {
            ProviderError::TooLarge("the answer is over 8 MiB".into())
        }
        _ => ProviderError::Network(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn https_is_required_except_for_this_computer() {
        assert!(check_url("https://api.example.com/v1").is_ok());
        assert!(check_url("HTTPS://api.example.com").is_ok());
        assert!(check_url("http://localhost:11434/v1").is_ok());
        assert!(check_url("http://127.0.0.1:1234/v1").is_ok());
        assert!(check_url("http://[::1]:8080/v1").is_ok());
        assert!(check_url("http://LOCALHOST/v1").is_ok());
        for bad in [
            "http://api.example.com/v1",
            "http://192.168.1.5:11434/v1",
            "http://localhost.evil.com/v1",
            "http://127.0.0.2/v1",
            "http://0.0.0.0/v1",
            "http://localhost@evil.com/v1",
            "http://user:pw@localhost/v1",
            "ftp://localhost/",
            "localhost:11434",
            "http:///v1",
            "https://",
            "http://local host/",
        ] {
            assert!(
                matches!(check_url(bad), Err(HttpError::Insecure(_))),
                "{bad} must be refused"
            );
        }
    }

    #[test]
    fn the_host_is_read_without_port_and_brackets() {
        assert_eq!(parse_url("http://[::1]:8080/a?b").unwrap().host, "::1");
        assert_eq!(parse_url("https://a.b:443/x").unwrap().host, "a.b");
        assert_eq!(parse_url("https://a.b/x?y").unwrap().path, "/x?y");
    }

    #[test]
    fn join_keeps_one_slash() {
        assert_eq!(join_url("https://a/v1/", "/models"), "https://a/v1/models");
        assert_eq!(join_url("https://a/v1", "models"), "https://a/v1/models");
    }

    #[test]
    fn the_real_client_refuses_a_remote_plain_http_address_before_any_connection() {
        let r = HttpRequest::get("http://example.invalid/", vec![]);
        assert!(matches!(
            UreqPost::new().send(&r),
            Err(HttpError::Insecure(_))
        ));
    }

    #[test]
    fn the_real_client_refuses_a_request_over_the_cap() {
        let r = HttpRequest::post("https://example.invalid/", vec![], vec![0; MAX_REQUEST + 1]);
        assert!(matches!(
            UreqPost::new().send(&r),
            Err(HttpError::TooLarge(_))
        ));
    }
}
