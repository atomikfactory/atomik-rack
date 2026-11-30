//! The document seam over a plug-in in this process: [`LocalAraDocument`] opened from the factory
//! a format backend found, driven only through [`AraDocument`] (begin and poll), against the
//! strict ARA test plugin.

mod support;

use atomik_plugin_ara::*;
use atomik_plugin_host::testing::vst3_test_plugin;
use atomik_plugin_host::{AraBinding, AraRoles, PluginBackend, mark_main_thread};
use atomik_plugin_vst3::Vst3Backend;
use support::*;

fn open(name: &str) -> (Vst3Backend, LocalAraDocument) {
    mark_main_thread();
    let file = vst3_test_plugin(ARA).expect("the test plugin builds");
    let backend = Vst3Backend::new();
    backend.register_plugin_file(&ara_plugin().id, &file);
    let handle = backend
        .open_ara_factory(&ara_plugin())
        .expect("the plugin's ARA factory");
    assert_eq!(handle.info().name, "Atomik Test ARA");
    let doc = LocalAraDocument::open(handle, name, RATE, files()).expect("a document");
    (backend, doc)
}

/// Begins a call and takes its answer: a document in this process has it at once.
fn answer(
    doc: &mut LocalAraDocument,
    begin: impl FnOnce(&mut LocalAraDocument) -> CallId,
) -> Result<AraAnswer, AraError> {
    let id = begin(doc);
    let first = doc.poll_call(id).expect("answered before begin returned");
    assert!(doc.poll_call(id).is_none(), "an answer is given once");
    first
}

#[test]
fn a_local_document_answers_every_call_at_once_and_once() {
    let _t = turn();
    let (_backend, mut doc) = open("Song");
    assert_eq!(doc.info().name, "Atomik Test ARA");
    assert!(doc.generation() >= 4);
    assert!(!doc.is_lost() && doc.lost_reason().is_none() && doc.not_responding().is_none());

    let g = base();
    let ops = plan(doc.graph(), &g);
    let Ok(AraAnswer::Applied(outcome)) = answer(&mut doc, |d| d.begin_apply(ops)) else {
        panic!("the edit cycle failed");
    };
    assert!(outcome.access_off.is_empty(), "nothing was switched off");
    assert_eq!(doc.graph(), &g.without_hints());
    for s in [SourceId(1), SourceId(2)] {
        assert_eq!(
            answer(&mut doc, |d| d.begin_set_access(s, true)),
            Ok(AraAnswer::Done)
        );
    }
    assert_eq!(
        answer(&mut doc, |d| d.begin_preserving(ModificationId(1))),
        Ok(AraAnswer::Preserving(Some(true)))
    );
    assert_eq!(
        answer(&mut doc, |d| d.begin_request_analysis(SourceId(1))),
        Ok(AraAnswer::Done)
    );
    let Ok(AraAnswer::Archive(bytes)) = answer(&mut doc, |d| d.begin_store()) else {
        panic!("the store failed");
    };
    assert!(!bytes.is_empty());
}

#[test]
fn a_refused_call_fails_through_its_answer_and_leaves_the_graph() {
    let _t = turn();
    let (_backend, mut doc) = open("Song");
    // A region on a modification that is not there: the twin refuses it before the plug-in.
    let before = doc.graph().clone();
    let mut bad = base();
    bad.regions.insert(RegionId(9), region(77, 1, 0, 10));
    let ops = plan(doc.graph(), &bad);
    let result = answer(&mut doc, |d| d.begin_apply(ops));
    assert!(result.is_err(), "{result:?}");
    assert_eq!(doc.graph(), &before);
    // Access for a source that is not there.
    assert!(answer(&mut doc, |d| d.begin_set_access(SourceId(5), true)).is_err());
    // A restore under an archive id the plug-in does not read.
    let good = base();
    let ops = plan(doc.graph(), &good);
    let result = answer(&mut doc, |d| {
        d.begin_restore(ops, vec![1, 2, 3], "not.an.archive.id".to_string())
    });
    assert!(matches!(result, Err(AraError::ArchiveId(_))), "{result:?}");
}

#[test]
fn a_region_has_a_handle_while_it_is_in_the_graph() {
    let _t = turn();
    let (_backend, mut doc) = open("Song");
    assert!(doc.region_handle(RegionId(1)).is_none());
    let g = base();
    let ops = plan(doc.graph(), &g);
    answer(&mut doc, |d| d.begin_apply(ops)).expect("applies");
    assert!(doc.region_handle(RegionId(1)).is_some());
    assert!(doc.region_handle(RegionId(99)).is_none());
}

#[test]
fn closing_waits_for_the_instances_and_then_ends_the_document() {
    let _t = turn();
    let (backend, mut doc) = open("Song");
    let g = base();
    let ops = plan(doc.graph(), &g);
    answer(&mut doc, |d| d.begin_apply(ops)).expect("applies");
    let guard = doc.controller().bind_guard();
    let (_device_end, manager) =
        atomik_plugin_host::plugin_channel(atomik_plugin_host::InstanceId(77_001));
    let instance = backend
        .instantiate_with(
            &ara_plugin(),
            atomik_plugin_host::HostHandle::new(manager.messenger()),
            atomik_plugin_host::InstantiateOptions {
                ara: Some(AraBinding {
                    document: doc.id(),
                    known: AraRoles::ALL,
                    assigned: AraRoles::PLAYBACK,
                }),
            },
        )
        .expect("a bound instance");
    let result = answer(&mut doc, |d| d.begin_close());
    assert!(
        matches!(result, Err(AraError::InstancesAlive(1))),
        "{result:?}"
    );
    drop(instance);
    drop(guard);
    assert_eq!(answer(&mut doc, |d| d.begin_close()), Ok(AraAnswer::Done));
}
