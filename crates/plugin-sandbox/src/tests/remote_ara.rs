//! [`RemoteAraDocument`] against a fake ARA child: answers by id, the graph that follows answers,
//! the order of notes and answers, late answers and NOT RESPONDING, the end of the process, an
//! archive in parts, and every bound.

use super::eventually;
use crate::fake::{AraFake, ara_transport};
use crate::group::Hub;
use crate::link::LiveGuard;
use crate::remote_ara::{PendingAraDocument, RemoteAraDocument};
use atomik_plugin_ara::{
    AnalysisState, AraAnswer, AraDocument, AraError, AraEvent, CallId, GraphOp, ModificationId,
    RegionId, RegionSpec, SequenceId, SequenceSpec, SourceId,
};
use atomik_plugin_host::{AraInfo, ara_controller};
use atomik_plugin_ipc::ara::{MAX_ARA_ARCHIVE, MAX_ARA_PART, MAX_ARA_TEXT, WireAraErrorKind};
use atomik_plugin_ipc::{FromGroup, ToGroup};
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

fn info() -> AraInfo {
    AraInfo {
        factory_id: "f".into(),
        name: "Fake ARA".into(),
        vendor: "v".into(),
        version: "1".into(),
        url: "u".into(),
        generation: (4, 6),
        archive_id: "fake.archive".into(),
        compatible_archive_ids: Vec::new(),
        transformations: 0,
        content_types: Vec::new(),
    }
}

/// An open document over a fake child, with the quiet time of NOT RESPONDING.
fn open(quiet: Duration) -> (RemoteAraDocument, AraFake) {
    let live = Arc::new(AtomicUsize::new(0));
    let (transport, fake) = ara_transport();
    let hub = Hub::start(transport, LiveGuard::new(&live));
    let id = atomik_plugin_host::register_ara_controller(Arc::as_ptr(&hub) as usize);
    let mut pending = PendingAraDocument::new(hub, id, 1, Duration::from_secs(30), quiet);
    fake.say(
        &FromGroup::AraOpened {
            id: 1,
            info: info(),
            generation: 6,
        },
        None,
    );
    let mut doc = None;
    eventually("the document to open", || {
        doc = pending.poll().map(|r| r.expect("it opens"));
        doc.is_some()
    });
    (doc.expect("a document"), fake)
}

/// The musical context a graph needs before anything hangs from it.
fn context_op() -> GraphOp {
    GraphOp::PutContext {
        spec: atomik_plugin_ara::ContextSpec {
            name: "c".into(),
            tempo: vec![
                atomik_plugin_ara::TempoPoint {
                    frame: 0,
                    quarter: 0.0,
                },
                atomik_plugin_ara::TempoPoint {
                    frame: 48_000,
                    quarter: 2.0,
                },
            ],
            bars: Vec::new(),
        },
    }
}

fn sequence_op(n: u64) -> GraphOp {
    GraphOp::PutSequence {
        id: SequenceId(n),
        spec: SequenceSpec {
            name: format!("Track {n}"),
            order: 0,
            color: None,
        },
    }
}

/// Polls the document until the call answers.
fn answer_of(doc: &mut RemoteAraDocument, id: CallId) -> Result<AraAnswer, AraError> {
    let mut got = None;
    eventually("the answer", || {
        let _ = doc.poll();
        got = doc.poll_call(id);
        got.is_some()
    });
    got.expect("an answer")
}

fn request_id(msg: &ToGroup) -> u64 {
    match msg {
        ToGroup::AraApply { id, .. }
        | ToGroup::AraSetAccess { id, .. }
        | ToGroup::AraStore { id }
        | ToGroup::AraRestore { id, .. }
        | ToGroup::AraBlobPart { id, .. }
        | ToGroup::AraPreserving { id, .. }
        | ToGroup::AraRequestAnalysis { id, .. }
        | ToGroup::AraClose { id }
        | ToGroup::AraOpen { id, .. } => *id,
        ToGroup::Attach { .. } => 0,
    }
}

#[test]
fn a_call_goes_out_and_its_answer_comes_back_by_id_and_the_graph_follows_the_answer() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    assert_eq!(doc.info().name, "Fake ARA");
    assert_eq!(doc.generation(), 6);
    let ops = vec![context_op(), sequence_op(1), sequence_op(2)];
    let call = doc.begin_apply(ops.clone());
    let (msg, blob) = fake.next();
    assert!(blob.is_none());
    let ToGroup::AraApply { id, ops: sent } = msg else {
        panic!("{msg:?}")
    };
    assert_eq!(sent, ops, "the edits went out as they were given");
    assert!(
        doc.graph().sequences.is_empty(),
        "the graph is the child's, not the request"
    );
    assert!(doc.poll_call(call).is_none(), "not answered yet");
    fake.say(
        &FromGroup::AraApplied {
            id,
            access_off: vec![7],
        },
        None,
    );
    let answer = answer_of(&mut doc, call).expect("applies");
    let AraAnswer::Applied(outcome) = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(outcome.access_off, vec![SourceId(7)]);
    assert_eq!(doc.graph().sequences.len(), 2);
    assert!(doc.poll_call(call).is_none(), "an answer is given once");
}

#[test]
fn every_kind_of_call_has_its_own_request_and_answer() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    let access = doc.begin_set_access(SourceId(3), true);
    let (msg, _) = fake.next();
    assert!(matches!(
        msg,
        ToGroup::AraSetAccess {
            source: 3,
            on: true,
            ..
        }
    ));
    fake.say(
        &FromGroup::AraOk {
            id: request_id(&msg),
        },
        None,
    );
    assert_eq!(answer_of(&mut doc, access), Ok(AraAnswer::Done));

    let preserving = doc.begin_preserving(ModificationId(4));
    let (msg, _) = fake.next();
    assert!(matches!(
        msg,
        ToGroup::AraPreserving {
            modification: 4,
            ..
        }
    ));
    fake.say(
        &FromGroup::AraPreserving {
            id: request_id(&msg),
            value: Some(true),
        },
        None,
    );
    assert_eq!(
        answer_of(&mut doc, preserving),
        Ok(AraAnswer::Preserving(Some(true)))
    );

    let analysis = doc.begin_request_analysis(SourceId(5));
    let (msg, _) = fake.next();
    assert!(matches!(msg, ToGroup::AraRequestAnalysis { source: 5, .. }));
    fake.say(
        &FromGroup::AraOk {
            id: request_id(&msg),
        },
        None,
    );
    assert_eq!(answer_of(&mut doc, analysis), Ok(AraAnswer::Done));

    let close = doc.begin_close();
    let (msg, _) = fake.next();
    assert!(matches!(msg, ToGroup::AraClose { .. }));
    fake.say(
        &FromGroup::AraErr {
            id: request_id(&msg),
            kind: WireAraErrorKind::InstancesAlive,
            at: None,
            text: "2".into(),
        },
        None,
    );
    assert_eq!(
        answer_of(&mut doc, close),
        Err(AraError::InstancesAlive(2)),
        "an error keeps its kind"
    );
}

#[test]
fn an_error_of_an_edit_keeps_the_place_of_the_edit() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    let call = doc.begin_apply(vec![context_op(), sequence_op(1)]);
    let (msg, _) = fake.next();
    fake.say(
        &FromGroup::AraErr {
            id: request_id(&msg),
            kind: WireAraErrorKind::Graph,
            at: Some(2),
            text: "no".into(),
        },
        None,
    );
    let Err(AraError::Graph(e)) = answer_of(&mut doc, call) else {
        panic!("a graph error")
    };
    assert_eq!((e.index, e.text.as_str()), (2, "no"));
    assert!(
        doc.graph().sequences.is_empty(),
        "a failed cycle changes nothing here"
    );
}

#[test]
fn an_invalid_edit_list_is_refused_without_sending_anything() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    // A region on a modification that is not in the graph: the twin of the plug-in refuses it.
    let bad = GraphOp::PutRegion {
        id: RegionId(1),
        spec: RegionSpec {
            modification: ModificationId(9),
            sequence: SequenceId(1),
            mod_start: 0,
            frames: 1,
            play_start: 0,
            name: "x".into(),
            color: None,
        },
    };
    let call = doc.begin_apply(vec![bad]);
    assert!(matches!(doc.poll_call(call), Some(Err(AraError::Graph(_)))));
    // Edits over a bound: refused here too.
    let long = GraphOp::SetDocument {
        name: "n".repeat(MAX_ARA_TEXT + 1),
    };
    let call = doc.begin_apply(vec![long]);
    assert!(matches!(
        doc.poll_call(call),
        Some(Err(AraError::Invalid(_)))
    ));
    // An archive over the bound.
    let call = doc.begin_restore(
        Vec::new(),
        vec![0u8; MAX_ARA_ARCHIVE + 1],
        "fake.archive".to_string(),
    );
    assert!(matches!(
        doc.poll_call(call),
        Some(Err(AraError::Invalid(_)))
    ));
    // Nothing of that reached the child: the next thing it gets is the sentinel.
    let sentinel = doc.begin_preserving(ModificationId(1));
    let (msg, _) = fake.next();
    assert!(
        matches!(msg, ToGroup::AraPreserving { .. }),
        "the first request the child got: {msg:?}"
    );
    let _ = sentinel;
}

#[test]
fn only_one_edit_cycle_is_out_at_a_time() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    let first = doc.begin_apply(vec![context_op(), sequence_op(1)]);
    let (msg, _) = fake.next();
    let second = doc.begin_apply(vec![sequence_op(2)]);
    assert!(matches!(
        doc.poll_call(second),
        Some(Err(AraError::Invalid(_)))
    ));
    let store = doc.begin_store();
    assert!(matches!(
        doc.poll_call(store),
        Some(Err(AraError::Invalid(_)))
    ));
    fake.say(
        &FromGroup::AraApplied {
            id: request_id(&msg),
            access_off: Vec::new(),
        },
        None,
    );
    answer_of(&mut doc, first).expect("applies");
    // Free again.
    let third = doc.begin_apply(vec![sequence_op(2)]);
    let (msg, _) = fake.next();
    fake.say(
        &FromGroup::AraApplied {
            id: request_id(&msg),
            access_off: Vec::new(),
        },
        None,
    );
    answer_of(&mut doc, third).expect("applies");
    assert_eq!(doc.graph().sequences.len(), 2);
}

#[test]
fn a_note_is_handed_out_before_the_answer_that_follows_it() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    let call = doc.begin_set_access(SourceId(1), true);
    let (msg, _) = fake.next();
    let note = AraEvent::DocumentDataChanged;
    fake.say(
        &FromGroup::AraNote {
            event: note.clone(),
        },
        None,
    );
    fake.say(
        &FromGroup::AraOk {
            id: request_id(&msg),
        },
        None,
    );
    // Both are here; the answer is held back until the note was taken.
    eventually("the note and the answer to arrive", || {
        doc.arrived() == (1, 1)
    });
    assert!(doc.poll_call(call).is_none(), "the note comes first");
    assert_eq!(doc.poll(), vec![note]);
    assert_eq!(doc.poll_call(call), Some(Ok(AraAnswer::Done)));
}

#[test]
fn an_answer_does_not_wait_for_a_note_that_came_after_it() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    let call = doc.begin_set_access(SourceId(1), true);
    let (msg, _) = fake.next();
    fake.say(
        &FromGroup::AraOk {
            id: request_id(&msg),
        },
        None,
    );
    fake.say(
        &FromGroup::AraNote {
            event: AraEvent::DocumentDataChanged,
        },
        None,
    );
    eventually("the answer and the note to arrive", || {
        doc.arrived() == (1, 1)
    });
    assert_eq!(
        doc.poll_call(call),
        Some(Ok(AraAnswer::Done)),
        "the note came after: it does not hold the answer"
    );
    assert_eq!(doc.poll(), vec![AraEvent::DocumentDataChanged]);
}

#[test]
fn notes_that_nobody_polls_are_capped_and_the_loss_is_reported() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    for i in 0..9_000u64 {
        fake.say(
            &FromGroup::AraNote {
                event: AraEvent::AnalysisProgress {
                    source: SourceId(i % 4),
                    state: AnalysisState::Started,
                },
            },
            None,
        );
    }
    // The sentinel: when its answer is in, every note before it has been through the reader.
    let call = doc.begin_set_access(SourceId(1), true);
    let (msg, _) = fake.next();
    fake.say(
        &FromGroup::AraOk {
            id: request_id(&msg),
        },
        None,
    );
    let mut events = Vec::new();
    eventually("the answer", || {
        events.extend(doc.poll());
        doc.poll_call(call).is_some()
    });
    assert!(
        events.len() < 9_000,
        "the queue is bounded: {}",
        events.len()
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AraEvent::Log(t) if t.contains("dropped"))),
        "the drop is said"
    );
}

#[test]
fn a_call_that_the_child_leaves_unanswered_is_not_responding_until_the_late_answer() {
    let (mut doc, fake) = open(Duration::from_millis(30));
    assert!(doc.not_responding().is_none());
    let call = doc.begin_store();
    let (msg, _) = fake.next();
    eventually("the document to be NOT RESPONDING", || {
        let _ = doc.poll();
        doc.not_responding().is_some()
    });
    assert!(!doc.is_lost(), "a silent process is not a lost one");
    assert!(doc.poll_call(call).is_none());
    // The late answer clears it by itself.
    fake.say(
        &FromGroup::AraArchive {
            id: request_id(&msg),
            bytes: 3,
            parts: 1,
        },
        Some(b"abc"),
    );
    assert_eq!(
        answer_of(&mut doc, call),
        Ok(AraAnswer::Archive(b"abc".to_vec()))
    );
    assert!(doc.not_responding().is_none(), "answering again");
}

#[test]
fn the_end_of_the_process_fails_every_call_and_says_why() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    let pending = doc.begin_store();
    let _ = fake.next();
    fake.fake
        .ctl
        .exit("the plugin process exited with code 9 (0x9)");
    eventually("the document to be lost", || {
        let _ = doc.poll();
        doc.is_lost()
    });
    let reason = doc.lost_reason().expect("a reason");
    assert!(reason.contains("code 9"), "{reason}");
    let Err(AraError::Lost(text)) = answer_of(&mut doc, pending) else {
        panic!("the call that was out fails with the loss")
    };
    assert!(text.contains("code 9"), "{text}");
    for call in [
        doc.begin_apply(vec![sequence_op(1)]),
        doc.begin_set_access(SourceId(1), true),
        doc.begin_store(),
    ] {
        assert!(
            matches!(doc.poll_call(call), Some(Err(AraError::Lost(_)))),
            "a call after the loss"
        );
    }
    assert!(doc.not_responding().is_none());
}

#[test]
fn an_archive_comes_in_parts_and_a_restore_goes_out_in_parts() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    // Down: the first part with the header, the other after it.
    let call = doc.begin_store();
    let (msg, _) = fake.next();
    let id = request_id(&msg);
    let mut whole = vec![1u8; MAX_ARA_PART];
    whole.extend_from_slice(&[2; 10]);
    fake.say(
        &FromGroup::AraArchive {
            id,
            bytes: whole.len() as u64,
            parts: 2,
        },
        Some(&whole[..MAX_ARA_PART]),
    );
    fake.say(
        &FromGroup::AraBlobPart { id, index: 1 },
        Some(&whole[MAX_ARA_PART..]),
    );
    let Ok(AraAnswer::Archive(got)) = answer_of(&mut doc, call) else {
        panic!("an archive")
    };
    assert!(got == whole, "the archive came back whole");

    // Up: the same archive, in the same two parts.
    let ops = vec![context_op(), sequence_op(1)];
    let call = doc.begin_restore(ops, whole.clone(), "fake.archive".to_string());
    let (first, blob) = fake.next();
    let ToGroup::AraRestore {
        id,
        bytes,
        parts,
        archive_id,
        ..
    } = first
    else {
        panic!("{first:?}")
    };
    assert_eq!((bytes, parts), (whole.len() as u64, 2));
    assert_eq!(archive_id, "fake.archive");
    assert!(blob.as_deref() == Some(&whole[..MAX_ARA_PART]));
    let (second, blob) = fake.next();
    assert_eq!(second, ToGroup::AraBlobPart { id, index: 1 });
    assert_eq!(blob.as_deref(), Some(&whole[MAX_ARA_PART..]));
    fake.say(
        &FromGroup::AraApplied {
            id,
            access_off: Vec::new(),
        },
        None,
    );
    answer_of(&mut doc, call).expect("restores");
    assert_eq!(
        doc.graph().sequences.len(),
        1,
        "the restore's edits made the graph"
    );
}

#[test]
fn an_archive_header_that_lies_fails_the_call_and_takes_nothing() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    for (bytes, parts) in [
        (MAX_ARA_ARCHIVE as u64 + 1, 9),
        (100, 2),
        (MAX_ARA_ARCHIVE as u64, 7),
        (u64::MAX, u32::MAX),
    ] {
        let call = doc.begin_store();
        let (msg, _) = fake.next();
        fake.say(
            &FromGroup::AraArchive {
                id: request_id(&msg),
                bytes,
                parts,
            },
            Some(b"x"),
        );
        assert!(
            matches!(answer_of(&mut doc, call), Err(AraError::Invalid(_))),
            "{bytes} bytes in {parts} parts"
        );
    }
    // A part that is longer than the header said.
    let call = doc.begin_store();
    let (msg, _) = fake.next();
    fake.say(
        &FromGroup::AraArchive {
            id: request_id(&msg),
            bytes: 2,
            parts: 1,
        },
        Some(b"abc"),
    );
    assert!(matches!(
        answer_of(&mut doc, call),
        Err(AraError::Invalid(_))
    ));
}

#[test]
fn a_reply_nobody_asked_for_is_ignored() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    fake.say(&FromGroup::AraOk { id: 999 }, None);
    fake.say(
        &FromGroup::AraApplied {
            id: 998,
            access_off: Vec::new(),
        },
        None,
    );
    fake.say(&FromGroup::AraBlobPart { id: 997, index: 1 }, Some(b"x"));
    let call = doc.begin_set_access(SourceId(1), true);
    let (msg, _) = fake.next();
    fake.say(
        &FromGroup::AraOk {
            id: request_id(&msg),
        },
        None,
    );
    assert_eq!(answer_of(&mut doc, call), Ok(AraAnswer::Done));
}

#[test]
fn a_region_has_a_handle_that_carries_its_id() {
    let (mut doc, fake) = open(Duration::from_secs(60));
    assert!(doc.region_handle(RegionId(5)).is_none());
    let ops = vec![
        context_op(),
        sequence_op(1),
        GraphOp::PutSource {
            id: SourceId(1),
            spec: atomik_plugin_ara::SourceSpec {
                persistent: "s1".into(),
                name: "s".into(),
                path: "a.wav".into(),
                frames: 1_000,
                rate: 48_000,
                channels: 2,
                dormant: false,
            },
        },
        GraphOp::PutModification {
            id: ModificationId(1),
            spec: atomik_plugin_ara::ModificationSpec {
                source: SourceId(1),
                persistent: "m1".into(),
                name: "m".into(),
                clone_of: None,
                dormant: false,
            },
        },
        GraphOp::PutRegion {
            id: RegionId(5),
            spec: RegionSpec {
                modification: ModificationId(1),
                sequence: SequenceId(1),
                mod_start: 0,
                frames: 100,
                play_start: 0,
                name: "r".into(),
                color: None,
            },
        },
    ];
    let call = doc.begin_apply(ops);
    let (msg, _) = fake.next();
    assert!(
        doc.region_handle(RegionId(5)).is_none(),
        "not before the answer"
    );
    fake.say(
        &FromGroup::AraApplied {
            id: request_id(&msg),
            access_off: Vec::new(),
        },
        None,
    );
    answer_of(&mut doc, call).expect("applies");
    assert_eq!(
        doc.region_handle(RegionId(5)),
        Some(atomik_plugin_host::AraRegionRef(5)),
        "the handle carries the id the child knows the region by"
    );
    assert!(doc.region_handle(RegionId(6)).is_none(), "no such region");
}

#[test]
fn dropping_the_document_tells_the_child_and_forgets_the_registration() {
    let (doc, fake) = open(Duration::from_secs(60));
    let id = doc.id();
    assert!(ara_controller(id).is_some());
    drop(doc);
    let (msg, _) = fake.next();
    assert!(matches!(msg, ToGroup::AraClose { .. }), "{msg:?}");
    assert!(ara_controller(id).is_none());
}

#[test]
fn a_document_that_cannot_open_says_why() {
    let live = Arc::new(AtomicUsize::new(0));
    // The child refuses.
    let (transport, fake) = ara_transport();
    let hub = Hub::start(transport, LiveGuard::new(&live));
    let id = atomik_plugin_host::register_ara_controller(Arc::as_ptr(&hub) as usize);
    let mut pending = PendingAraDocument::new(
        Arc::clone(&hub),
        id,
        1,
        Duration::from_secs(30),
        Duration::from_secs(1),
    );
    assert!(pending.poll().is_none(), "nothing answered yet");
    fake.say(
        &FromGroup::AraErr {
            id: 1,
            kind: WireAraErrorKind::Refused,
            at: None,
            text: "the plug-in cannot be used".into(),
        },
        None,
    );
    let mut result = None;
    eventually("the refusal", || {
        result = pending.poll();
        result.is_some()
    });
    let Some(Err(AraError::Refused(text))) = result else {
        panic!("a refusal")
    };
    assert!(text.contains("cannot be used"));
    assert!(pending.poll().is_none(), "spent");

    // The process ends before it answers.
    let (transport, fake) = ara_transport();
    let hub = Hub::start(transport, LiveGuard::new(&live));
    let id = atomik_plugin_host::register_ara_controller(Arc::as_ptr(&hub) as usize);
    let mut pending =
        PendingAraDocument::new(hub, id, 1, Duration::from_secs(30), Duration::from_secs(1));
    fake.fake
        .ctl
        .exit("the plugin process exited with code 3 (0x3)");
    let mut result = None;
    eventually("the end of the process", || {
        result = pending.poll();
        result.is_some()
    });
    let Some(Err(AraError::Refused(text))) = result else {
        panic!("a refusal")
    };
    assert!(text.contains("code 3"), "{text}");

    // It never answers: the open times out.
    let (transport, _fake) = ara_transport();
    let hub = Hub::start(transport, LiveGuard::new(&live));
    let id = atomik_plugin_host::register_ara_controller(Arc::as_ptr(&hub) as usize);
    let mut pending = PendingAraDocument::new(
        hub,
        id,
        1,
        Duration::from_millis(50),
        Duration::from_secs(1),
    );
    let mut result = None;
    eventually("the timeout", || {
        result = pending.poll();
        result.is_some()
    });
    let Some(Err(AraError::Refused(text))) = result else {
        panic!("a refusal")
    };
    assert!(text.contains("in time"), "{text}");
}
