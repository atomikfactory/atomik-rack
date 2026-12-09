//! The socket side: a listener on 127.0.0.1 that lets in one client with the run's token, and
//! hands its lines to the interface thread. No thread here touches the song.

use super::{HANDSHAKE_TIMEOUT, MAX_LINE_BYTES, PortFile, WIRE_VERSION};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// What the socket threads tell the interface thread.
#[derive(Debug)]
pub enum Event {
    /// A client gave the right token and is connected.
    Connected {
        /// The connection (counts up from 1 in a run).
        conn: u64,
        /// The client's name, as it gave it (`claude-code`), cut and cleaned.
        client: String,
        /// Where the replies go.
        reply: Sender<String>,
    },
    /// One JSON-RPC message of the client.
    Line {
        /// The connection.
        conn: u64,
        /// The message.
        line: String,
    },
    /// The connection ended.
    Closed {
        /// The connection.
        conn: u64,
    },
}

/// The listener of a run: while it lives, the port file says where it is.
pub struct Endpoint {
    port: u16,
    token: String,
    file: Option<PathBuf>,
    stop: Arc<AtomicBool>,
    /// The open connection, so that stopping can close it.
    open: Arc<Mutex<Option<TcpStream>>>,
    rx: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint")
            .field("port", &self.port)
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

impl Endpoint {
    /// Listens on 127.0.0.1 at a port the system picks, with a new token, and writes the port
    /// file `file` (none in tests, which read [`Self::port`] and [`Self::token`]).
    ///
    /// # Errors
    /// The socket or the file could not be made.
    pub fn start(file: Option<PathBuf>, version: &str) -> std::io::Result<Self> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
        let port = listener.local_addr()?.port();
        let token = super::new_token();
        if let Some(path) = &file {
            PortFile {
                version: WIRE_VERSION,
                port,
                token: token.clone(),
                pid: std::process::id(),
                app: version.to_owned(),
            }
            .write(path)?;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let open = Arc::new(Mutex::new(None));
        let (tx, rx) = channel();
        let thread = {
            let stop = Arc::clone(&stop);
            let open = Arc::clone(&open);
            let token = token.clone();
            let app = version.to_owned();
            std::thread::Builder::new()
                .name("live-mcp".into())
                .spawn(move || accept_loop(&listener, &token, &app, &stop, &open, &tx))?
        };
        Ok(Self {
            port,
            token,
            file,
            stop,
            open,
            rx,
            thread: Some(thread),
        })
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The token a client must give.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The next event of the socket threads, if there is one (never waits).
    pub fn try_event(&self) -> Option<Event> {
        self.rx.try_recv().ok()
    }

    /// Closes the open connection, if any (the listener stays).
    pub fn disconnect(&self) {
        if let Some(s) = self.open.lock().ok().and_then(|mut o| o.take()) {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(path) = &self.file {
            let _ = std::fs::remove_file(path);
        }
        self.disconnect();
        // Wakes the blocking accept so the thread sees the flag.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn accept_loop(
    listener: &TcpListener,
    token: &str,
    app: &str,
    stop: &Arc<AtomicBool>,
    open: &Arc<Mutex<Option<TcpStream>>>,
    tx: &Sender<Event>,
) {
    let next = AtomicU64::new(1);
    let busy = Arc::new(AtomicBool::new(false));
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else { continue };
        // Only this computer: the listener is bound to 127.0.0.1, this is a second guard.
        if !stream.peer_addr().is_ok_and(|a| a.ip().is_loopback()) {
            continue;
        }
        let conn = next.fetch_add(1, Ordering::SeqCst);
        let token = token.to_owned();
        let app = app.to_owned();
        let busy = Arc::clone(&busy);
        let open = Arc::clone(open);
        let tx = tx.clone();
        let _ = std::thread::Builder::new()
            .name("live-mcp-conn".into())
            .spawn(move || serve(stream, conn, &token, &app, &busy, &open, &tx));
    }
}

/// Reads one line of at most [`MAX_LINE_BYTES`]; `None` at the end or on an error or a line
/// that is too long (the connection then ends).
pub(crate) fn read_line(reader: &mut impl BufRead) -> Option<String> {
    let mut buf = Vec::new();
    let n = reader
        .take(MAX_LINE_BYTES as u64 + 1)
        .read_until(b'\n', &mut buf)
        .ok()?;
    if n == 0 || (buf.len() > MAX_LINE_BYTES && buf.last() != Some(&b'\n')) {
        return None;
    }
    String::from_utf8(buf).ok()
}

fn say(stream: &mut TcpStream, value: &Value) {
    let _ = writeln!(stream, "{value}");
    let _ = stream.flush();
}

/// Compares in time that does not depend on where the texts differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn client_name(v: &Value) -> String {
    let raw = v.get("client").and_then(Value::as_str).unwrap_or("");
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect::<String>()
        .trim()
        .to_owned();
    if clean.is_empty() {
        "MCP client".to_owned()
    } else {
        clean
    }
}

fn serve(
    mut stream: TcpStream,
    conn: u64,
    token: &str,
    app: &str,
    busy: &Arc<AtomicBool>,
    open: &Arc<Mutex<Option<TcpStream>>>,
    tx: &Sender<Event>,
) {
    let _ = stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let hello = read_line(&mut reader)
        .and_then(|l| serde_json::from_str::<Value>(&l).ok())
        .unwrap_or(Value::Null);
    let given = hello.get("token").and_then(Value::as_str).unwrap_or("");
    if !same(given, token) {
        say(
            &mut stream,
            &json!({"ok": false, "error": "the token is not this run's: restart the MCP client after Atomik Rack started"}),
        );
        return;
    }
    if busy.swap(true, Ordering::SeqCst) {
        say(
            &mut stream,
            &json!({"ok": false, "error": "another MCP client is connected to Atomik Rack"}),
        );
        return;
    }
    let _ = stream.set_read_timeout(None);
    say(
        &mut stream,
        &json!({"ok": true, "app": app, "version": WIRE_VERSION}),
    );
    if let (Ok(mut o), Ok(s)) = (open.lock(), stream.try_clone()) {
        *o = Some(s);
    }
    let (reply_tx, reply_rx) = channel::<String>();
    let writer = stream.try_clone().ok().and_then(|mut out| {
        std::thread::Builder::new()
            .name("live-mcp-write".into())
            .spawn(move || {
                for line in reply_rx {
                    if writeln!(out, "{line}").is_err() || out.flush().is_err() {
                        break;
                    }
                }
            })
            .ok()
    });
    let _ = tx.send(Event::Connected {
        conn,
        client: client_name(&hello),
        reply: reply_tx,
    });
    while let Some(line) = read_line(&mut reader) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if tx
            .send(Event::Line {
                conn,
                line: line.to_owned(),
            })
            .is_err()
        {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
    if let Ok(mut o) = open.lock() {
        *o = None;
    }
    // Free before the interface thread hears of it, so the next client is let in.
    busy.store(false, Ordering::SeqCst);
    let _ = tx.send(Event::Closed { conn });
    // The writer ends when the interface thread drops the reply sender.
    drop(writer);
}
