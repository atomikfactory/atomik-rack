//! The real client against a server on this computer (plain `http` on 127.0.0.1, which only the
//! tests may use): the redirect rules, the size limit, the stall time and the cancel.

use super::*;
use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

const HOST: &[&str] = &["127.0.0.1"];

/// Serves `route(path)` to every connection until the test process ends. A route gives the head
/// (status line and headers, without the blank line) and the body pieces with a pause after each.
type Reply = (String, Vec<(Vec<u8>, Duration)>);

fn serve(route: impl Fn(&str) -> Reply + Send + Sync + 'static) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let route = std::sync::Arc::new(route);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let route = std::sync::Arc::clone(&route);
            std::thread::spawn(move || answer(stream, &*route));
        }
    });
    port
}

fn answer(stream: TcpStream, route: &dyn Fn(&str) -> Reply) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
    }
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let (head, pieces) = route(&path);
    let mut out = stream;
    let _ = out.write_all(format!("{head}\r\nConnection: close\r\n\r\n").as_bytes());
    for (bytes, pause) in pieces {
        if out.write_all(&bytes).is_err() || out.flush().is_err() {
            return;
        }
        std::thread::sleep(pause);
    }
}

fn ok(len: usize, pieces: Vec<(Vec<u8>, Duration)>) -> Reply {
    (format!("HTTP/1.1 200 OK\r\nContent-Length: {len}"), pieces)
}

fn redirect(to: &str) -> Reply {
    (
        format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0"),
        vec![],
    )
}

fn file(url: String, size: u64, hosts: &'static [&'static str]) -> ModelFile {
    ModelFile {
        name: "f.bin",
        url: Box::leak(url.into_boxed_str()),
        size,
        sha256: "",
        redirect_hosts: hosts,
    }
}

fn fetcher() -> UreqFetcher {
    UreqFetcher {
        plain_http: true,
        stall_override: Some(Duration::from_millis(400)),
    }
}

fn collect(f: &UreqFetcher, file: &ModelFile) -> (Result<(), FetchError>, Vec<u8>) {
    let mut got = Vec::new();
    let r = f.fetch_file(file, &mut |c| {
        got.extend_from_slice(c);
        true
    });
    (r, got)
}

#[test]
fn the_redirect_policy_accepts_only_an_exact_https_host_of_the_list() {
    let hosts = ["release-assets.githubusercontent.com"];
    let good = "https://release-assets.githubusercontent.com/github-production-release-asset/1/x?sig=a%2Fb";
    assert_eq!(redirect_target(good, &hosts).unwrap(), good);
    // The host name is not case sensitive.
    assert!(redirect_target("https://Release-Assets.GitHubUserContent.com/x", &hosts).is_ok());
    for bad in [
        // another host, a host that contains the allowed one, one that ends with it
        "https://objects.githubusercontent.com/x",
        "https://release-assets.githubusercontent.com.evil.example/x",
        "https://evilrelease-assets.githubusercontent.com/x",
        "https://example.com/release-assets.githubusercontent.com",
        // user info that makes the real host something else
        "https://release-assets.githubusercontent.com@evil.example/x",
        "https://evil.example\\@release-assets.githubusercontent.com/x",
        // not https, not absolute, a port, nothing
        "http://release-assets.githubusercontent.com/x",
        "//release-assets.githubusercontent.com/x",
        "/github-production-release-asset/1",
        "ftp://release-assets.githubusercontent.com/x",
        "https://release-assets.githubusercontent.com:8443/x",
        "https://release-assets.githubusercontent.com:443/x",
        "https:///x",
        "",
    ] {
        assert!(
            matches!(redirect_target(bad, &hosts), Err(FetchError::Failed(_))),
            "{bad:?} must be refused"
        );
    }
    // A file that names no host follows no redirect at all.
    assert!(redirect_target(good, &[]).is_err());
}

#[test]
fn a_redirect_to_a_listed_host_is_followed_and_the_body_is_read() {
    let body: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
    let b = body.clone();
    let port = serve(move |path| match path {
        "/start" => redirect("http://127.0.0.1:1/never"),
        _ => ok(b.len(), vec![(b.clone(), Duration::ZERO)]),
    });
    // The first answer redirects to a listed host (this one, by its port).
    let target = format!("http://127.0.0.1:{port}/file");
    let port2 = serve({
        let target = target.clone();
        move |_| redirect(&target)
    });
    let f = file(format!("http://127.0.0.1:{port2}/start"), 70_000, HOST);
    let (r, got) = collect(&fetcher(), &f);
    assert_eq!(r, Ok(()));
    assert_eq!(got, body);
}

#[test]
fn a_redirect_to_another_host_is_refused() {
    let port = serve(|_| redirect("http://localhost:1/x"));
    let f = file(format!("http://127.0.0.1:{port}/a"), 10, HOST);
    let (r, got) = collect(&fetcher(), &f);
    assert!(
        matches!(&r, Err(FetchError::Failed(m)) if m.contains("not an allowed host")),
        "{r:?}"
    );
    assert!(got.is_empty());
}

#[test]
fn a_file_without_hosts_gets_no_redirect_and_a_plain_fetch_neither() {
    let port = serve(|_| redirect("http://127.0.0.1:1/x"));
    let url = format!("http://127.0.0.1:{port}/a");
    // A small file with no list: the plain path, the redirect is an answer that is not 200.
    let f = file(url.clone(), 10, &[]);
    assert_eq!(collect(&fetcher(), &f).0, Err(FetchError::Status(302)));
    assert_eq!(
        fetcher().fetch(&url, &mut |_| true),
        Err(FetchError::Status(302))
    );
}

#[test]
fn a_chain_of_redirects_stops_after_the_limit() {
    let port = std::sync::Arc::new(std::sync::atomic::AtomicU16::new(0));
    let p = std::sync::Arc::clone(&port);
    let listener_port = serve(move |_| {
        let me = p.load(Ordering::SeqCst);
        redirect(&format!("http://127.0.0.1:{me}/again"))
    });
    port.store(listener_port, Ordering::SeqCst);
    let f = file(format!("http://127.0.0.1:{listener_port}/a"), 10, HOST);
    let (r, _) = collect(&fetcher(), &f);
    assert!(
        matches!(&r, Err(FetchError::Failed(m)) if m.contains("too many redirects")),
        "{r:?}"
    );
}

#[test]
fn the_size_of_the_file_is_the_most_that_is_read() {
    // The file says 100 bytes, the server has 10 000: the read stops after the size (plus one
    // byte, so the store can see it is too long) instead of taking the 64 MiB of a plain fetch.
    let port = serve(|_| ok(10_000, vec![(vec![1u8; 10_000], Duration::ZERO)]));
    let f = file(format!("http://127.0.0.1:{port}/a"), 100, HOST);
    let (r, got) = collect(&fetcher(), &f);
    assert!(got.len() <= 101, "read {} bytes", got.len());
    assert!(r.is_err() || got.len() == 101);
}

#[test]
#[allow(clippy::disallowed_methods)]
// Justification: the test measures that the failure came after the stall time, not the pause.
fn a_connection_that_goes_quiet_fails_after_the_stall_time_not_the_total_time() {
    let port = serve(|_| {
        ok(
            1000,
            vec![
                (vec![1u8; 10], Duration::from_secs(5)),
                (vec![1u8; 990], Duration::ZERO),
            ],
        )
    });
    let f = file(format!("http://127.0.0.1:{port}/a"), 1000, HOST);
    let started = std::time::Instant::now();
    let (r, got) = collect(&fetcher(), &f);
    assert!(
        matches!(&r, Err(FetchError::Failed(m)) if m.contains("no data for")),
        "{r:?}"
    );
    assert_eq!(got.len(), 10);
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "it waited the whole pause"
    );
}

#[test]
fn a_slow_but_steady_download_is_never_cut() {
    // Ten pieces, one every 150 ms (1.5 s in all) with a stall time of 400 ms.
    let pieces: Vec<(Vec<u8>, Duration)> = (0..10)
        .map(|i| (vec![i as u8; 100], Duration::from_millis(150)))
        .collect();
    let port = serve(move |_| ok(1000, pieces.clone()));
    let f = file(format!("http://127.0.0.1:{port}/a"), 1000, HOST);
    let (r, got) = collect(&fetcher(), &f);
    assert_eq!(r, Ok(()));
    assert_eq!(got.len(), 1000);
}

#[test]
fn the_sink_can_stop_a_download() {
    let pieces: Vec<(Vec<u8>, Duration)> = (0..50)
        .map(|_| (vec![0u8; 1000], Duration::from_millis(20)))
        .collect();
    let port = serve(move |_| ok(50_000, pieces.clone()));
    let f = file(format!("http://127.0.0.1:{port}/a"), 50_000, HOST);
    let mut calls = 0;
    let r = fetcher().fetch_file(&f, &mut |_| {
        calls += 1;
        calls < 3
    });
    assert_eq!(r, Err(FetchError::Stopped));
    assert_eq!(calls, 3);
}

#[test]
fn a_server_error_is_reported_with_its_status() {
    let port = serve(|_| {
        (
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0".to_owned(),
            vec![],
        )
    });
    let f = file(format!("http://127.0.0.1:{port}/a"), 10, HOST);
    assert_eq!(collect(&fetcher(), &f).0, Err(FetchError::Status(404)));
}
