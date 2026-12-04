//! The real client against a server on this computer (plain `http` on 127.0.0.1, which the
//! address rule allows): the headers, the streaming read, the stall time, the redirect rule,
//! the size caps. No other network is touched.

use atomik_ai::{HttpError, HttpPost, HttpRequest, MAX_RESPONSE, UreqPost};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

/// One answer: the head lines (without the final blank line) and the body pieces with a pause
/// after each. The request head and body that came in are sent to the channel.
type Piece = (Vec<u8>, Duration);

fn serve(head: &'static str, pieces: Vec<Piece>) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            answer(stream, head, &pieces, &tx);
        }
    });
    (port, rx)
}

fn answer(stream: TcpStream, head: &str, pieces: &[Piece], tx: &mpsc::Sender<String>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut seen = String::new();
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
        let end = line == "\r\n";
        seen.push_str(&line);
        if end {
            break;
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).unwrap();
    seen.push_str(&String::from_utf8_lossy(&body));
    let _ = tx.send(seen);
    let mut out = stream;
    let _ = out.write_all(format!("{head}\r\n\r\n").as_bytes());
    for (bytes, pause) in pieces {
        if out.write_all(bytes).is_err() || out.flush().is_err() {
            return;
        }
        std::thread::sleep(*pause);
    }
}

fn post(port: u16) -> HttpRequest {
    HttpRequest::post(
        format!("http://127.0.0.1:{port}/v1/messages"),
        vec![
            ("x-api-key".into(), "sk-test-FAKE".into()),
            ("content-type".into(), "application/json".into()),
        ],
        b"{\"hello\":1}".to_vec(),
    )
}

#[test]
fn a_post_reaches_the_server_with_the_headers_and_a_generic_user_agent() {
    let (port, seen) = serve(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nrequest-id: req_9\r\nconnection: close",
        vec![
            (b"data: one\n\n".to_vec(), Duration::from_millis(30)),
            (b"data: two\n\n".to_vec(), Duration::ZERO),
        ],
    );
    let mut response = UreqPost::new().send(&post(port)).unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.header("request-id"), Some("req_9"));
    let mut text = String::new();
    response.body.read_to_string(&mut text).unwrap();
    assert_eq!(text, "data: one\n\ndata: two\n\n");
    let request = seen
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .to_ascii_lowercase();
    assert!(
        request.starts_with("post /v1/messages http/1.1"),
        "{request}"
    );
    assert!(request.contains("x-api-key: sk-test-fake"));
    assert!(request.contains(&format!(
        "user-agent: atomik-rack/{}",
        env!("CARGO_PKG_VERSION")
    )));
    assert!(!request.contains("cookie"));
    assert!(request.ends_with("{\"hello\":1}"));
}

#[test]
fn a_redirect_is_an_answer_not_a_hop() {
    let (port, _seen) = serve(
        "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:1/elsewhere\r\ncontent-length: 0\r\nconnection: close",
        vec![],
    );
    let response = UreqPost::new().send(&post(port)).unwrap();
    assert_eq!(response.status, 302);
}

#[test]
fn a_silent_connection_fails_after_the_idle_time() {
    let (port, _seen) = serve(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close",
        vec![(b"data: one\n\n".to_vec(), Duration::from_secs(5))],
    );
    let mut response = UreqPost::with_idle(Duration::from_millis(300))
        .send(&post(port))
        .unwrap();
    let mut buf = [0u8; 64];
    let n = response.body.read(&mut buf).unwrap();
    assert!(n > 0, "the first bytes arrive");
    let err = response.body.read(&mut buf).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
}

#[test]
fn an_answer_over_the_cap_is_cut() {
    let big = vec![b'x'; 1 << 20];
    let pieces: Vec<Piece> = (0..10).map(|_| (big.clone(), Duration::ZERO)).collect();
    let (port, _seen) = serve(
        "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\nconnection: close",
        pieces,
    );
    let mut response = UreqPost::new().send(&post(port)).unwrap();
    let mut total = 0u64;
    let mut buf = vec![0u8; 64 << 10];
    let err = loop {
        match response.body.read(&mut buf) {
            Ok(0) => panic!("the answer was not cut at {total}"),
            Ok(n) => total += n as u64,
            Err(e) => break e,
        }
    };
    assert!(total <= MAX_RESPONSE);
    assert!(err.to_string().contains("too large"));
}

#[test]
fn nobody_is_listening() {
    // A port that was free a moment ago.
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let r = UreqPost::new().send(&post(port));
    assert!(matches!(
        r,
        Err(HttpError::Network(_) | HttpError::TimedOut(_))
    ));
}
