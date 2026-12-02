//! The start, the control channel and the exit rules of the child (AC-12, AC-18).

mod support;

use atomik_plugin_ipc::{FromChild, PROTOCOL_VERSION, ToChild, WireErrorKind};
use std::process::Command;
use std::time::Duration;
use support::{PATIENCE, Spawn, TestParent, host_binary};

#[test]
fn the_child_says_hello_first_with_its_protocol_and_pid() {
    let mut p = TestParent::spawn(&Spawn::null("null.gain"));
    let hello = p.hello();
    assert_eq!(
        hello,
        FromChild::Hello {
            protocol: PROTOCOL_VERSION,
            pid: p.pid()
        }
    );
}

#[test]
fn bad_arguments_print_the_usage_and_exit_with_2() {
    let out = Command::new(host_binary())
        .arg("vst2")
        .output()
        .expect("the child runs");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty(), "stdout is for frames only");
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage:"));
}

#[test]
fn a_block_of_another_protocol_version_ends_the_child_with_exit_3_and_a_clear_line() {
    let mut p =
        TestParent::spawn(&Spawn::null("null.gain").with_block_version(PROTOCOL_VERSION + 1));
    let status = p.wait_exit(PATIENCE).expect("the child ends");
    assert_eq!(status.code(), Some(3));
    let said = p.stderr();
    assert!(said.contains("protocol"), "{said}");
    assert!(
        p.recv(Duration::from_millis(100)).is_none(),
        "no frame is sent"
    );
}

#[test]
fn a_parent_that_speaks_another_protocol_ends_the_child_with_exit_3() {
    let mut p = TestParent::spawn(&Spawn::null("null.gain"));
    let _ = p.recv(PATIENCE).expect("hello");
    p.send(&ToChild::Hello {
        protocol: PROTOCOL_VERSION + 1,
    });
    let status = p.wait_exit(PATIENCE).expect("the child ends");
    assert_eq!(status.code(), Some(3));
    assert!(p.stderr().contains("protocol"), "{}", p.stderr());
}

#[test]
fn a_closed_stdin_ends_the_child_with_exit_0_promptly() {
    let mut p = TestParent::spawn(&Spawn::null("null.gain"));
    p.hello();
    p.close_stdin();
    let status = p.wait_exit(PATIENCE).expect("it ends in time");
    assert_eq!(status.code(), Some(0));
}

#[test]
fn shutdown_ends_the_child_with_exit_0() {
    let mut p = TestParent::spawn(&Spawn::null("null.gain"));
    p.hello();
    p.send(&ToChild::Shutdown);
    let status = p.wait_exit(PATIENCE).expect("it ends in time");
    assert_eq!(status.code(), Some(0));
}

#[test]
fn a_request_before_instantiate_is_answered_with_an_error() {
    let mut p = TestParent::spawn(&Spawn::null("null.gain"));
    p.hello();
    let (reply, _) = p.call(|id| ToChild::LatencyFrames { id }, None);
    match reply {
        FromChild::Err { kind, text, .. } => {
            assert_eq!(kind, WireErrorKind::Failed);
            assert!(text.contains("instantiate"), "{text}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_unknown_plugin_fails_instantiate_with_unknown_plugin() {
    let mut p = TestParent::spawn(&Spawn::null("null.nothing"));
    p.hello();
    let (reply, _) = p.call(|id| ToChild::Instantiate { id }, None);
    match reply {
        FromChild::Err { kind, text, .. } => {
            assert_eq!(kind, WireErrorKind::UnknownPlugin);
            assert!(text.contains("null.nothing"), "{text}");
        }
        other => panic!("{other:?}"),
    }
}

// ----- a state stream that breaks a rule is refused, never a dead child --------------------------

/// Starts a null plugin and instantiates it.
fn instantiated() -> TestParent {
    let mut p = TestParent::spawn(&Spawn::null("null.gain"));
    p.hello();
    p.instantiate();
    p
}

/// Everything the child wrote to stderr once it holds `text`, or after 30 seconds without it.
fn wait_for_stderr(p: &TestParent, text: &str) -> String {
    // Justification: the child writes its log line on its own clock, after it has answered.
    #[allow(clippy::disallowed_methods)]
    let limit = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let said = p.stderr();
        // Justification: a bounded wait for the child's stderr against the wall clock.
        #[allow(clippy::disallowed_methods)]
        let late = std::time::Instant::now() >= limit;
        if said.contains(text) || late {
            return said;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The child answers a request again after a state stream it refused.
fn assert_alive(p: &mut TestParent) {
    match p.call(|id| ToChild::LatencyFrames { id }, None).0 {
        FromChild::Latency { .. } => {}
        other => panic!("the child answered {other:?}"),
    }
}

#[test]
fn a_malformed_state_stream_is_answered_with_an_error_and_the_child_lives() {
    let mut p = instantiated();
    // A head, then a chunk that starts where the state does not: refused as a restore that came
    // without its state, and the request is answered.
    let id = p.id();
    p.send(&ToChild::RestoreStateBegin { id, total: 100 });
    p.send_blob(&ToChild::StateChunk { id, offset: 7 }, Some(&[1; 10]));
    match p.wait_reply(id).0 {
        FromChild::Err { kind, .. } => assert_eq!(kind, WireErrorKind::Failed),
        other => panic!("{other:?}"),
    }
    // The child answers before it has written its log line: wait for the text.
    let said = wait_for_stderr(&p, "state stream was refused");
    assert!(said.contains("state stream was refused"), "{said}");
    assert_alive(&mut p);
    // A chunk with no head is ignored, and the child goes on.
    p.send_blob(&ToChild::StateChunk { id: 99, offset: 0 }, Some(&[1; 10]));
    assert_alive(&mut p);
    // A head over the cap of the channel is refused before anything is held.
    let id = p.id();
    p.send(&ToChild::RestoreStateBegin {
        id,
        total: atomik_plugin_ipc::MAX_STATE_BYTES + 1,
    });
    match p.wait_reply(id).0 {
        FromChild::Err { .. } => {}
        other => panic!("{other:?}"),
    }
    assert_alive(&mut p);
}

#[test]
fn a_well_formed_stream_of_three_chunks_restores_the_state() {
    let mut p = instantiated();
    let id = p.id();
    // The null plugin's state starts with a finite number (8 bytes), then anything.
    let mut state = 1.0f64.to_le_bytes().to_vec();
    state.extend(std::iter::repeat_n(0u8, 40));
    p.send(&ToChild::RestoreStateBegin {
        id,
        total: state.len() as u64,
    });
    for (i, piece) in state.chunks(16).enumerate() {
        p.send_blob(
            &ToChild::StateChunk {
                id,
                offset: (i * 16) as u64,
            },
            Some(piece),
        );
    }
    assert_eq!(p.wait_reply(id).0, FromChild::Ok { id });
    assert_alive(&mut p);
}
