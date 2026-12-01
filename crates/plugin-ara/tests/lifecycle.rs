//! The host core against the strict ARA test plugin, loaded as a VST3 library (and, for the whole
//! life of a document, as a CLAP library too) in the test process and bound through the format's
//! backend: a whole life of a document (create, edit cycles of
//! every kind of edit, sample access on and off, an analysis that reads the whole source through
//! the host's tables, store, destroy) with the plug-in's strict checks reporting nothing, the
//! rules about instances that outlive nothing, and the plug-ins the host must refuse.

mod support;

use atomik_device_sdk::RunMode;
use atomik_plugin_ara::*;
use atomik_plugin_host::{ActivateConfig, AraRoles};
use std::path::PathBuf;
use support::*;

#[test]
fn a_whole_life_cycle_gives_the_plugin_nothing_to_report() {
    let _t = turn();
    whole_life_cycle(Rig::open(ARA));
}

#[test]
fn a_whole_life_cycle_over_clap_gives_the_plugin_nothing_to_report() {
    let _t = turn();
    whole_life_cycle(Rig::open_clap(ARA_CLAP));
}

fn whole_life_cycle(rig: Rig) {
    let opener = files();
    let (host, mut doc) = open_document(&rig, "Atomik Test ARA", opener.clone());
    assert_eq!(
        doc.generation(),
        6,
        "the host speaks the newest generation the plug-in does"
    );
    assert_eq!(host.name(), "Atomik Test ARA");

    // Create: the whole graph in one cycle, an instance bound to it, access on, the analysis of
    // both sources reads every sample through the host's tables.
    let mut graph = base();
    go(&mut doc, &graph);
    let (mut bound, manager, guard) = instance(&rig, &doc, AraRoles::ALL);
    assert_eq!(bound.ara_roles(), Some(AraRoles::ALL));
    let processor = bound
        .activate(&ActivateConfig {
            sample_rate: f64::from(RATE),
            frames: 64,
            mode: RunMode::Offline,
        })
        .expect("the bound instance activates");
    doc.set_access(SourceId(1), true).unwrap();
    doc.set_access(SourceId(2), true).unwrap();
    assert!(doc.access(SourceId(1)) && doc.access(SourceId(2)));
    let events = poll_until(&mut doc, "both analyses", |e| {
        completed(e, 1) && completed(e, 2)
    });
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AraEvent::ReadErrors { .. } | AraEvent::Log(_))),
        "{events:?}"
    );
    assert!(
        opener.opened() >= 2,
        "the plug-in's readers went through the opener"
    );
    // With no edit a modification preserves the signal; the plug-in may also say it is not
    // sure, never that it is wrong the other way.
    assert_eq!(doc.preserving(ModificationId(1)).unwrap(), Some(true));
    doc.request_analysis(SourceId(2)).unwrap();

    // Update: every property the edits can change, in place.
    graph.name = "Song, second take".into();
    graph.context.as_mut().unwrap().name = "Second take".into();
    graph.context.as_mut().unwrap().tempo[1].quarter = 4.0;
    graph.sequences.get_mut(&SequenceId(2)).unwrap().name = "Renamed".into();
    graph.sequences.get_mut(&SequenceId(2)).unwrap().color = None;
    graph.sources.get_mut(&SourceId(2)).unwrap().name = "Mono, renamed".into();
    graph
        .modifications
        .get_mut(&ModificationId(2))
        .unwrap()
        .name = "Mono edit".into();
    graph.regions.get_mut(&RegionId(1)).unwrap().play_start = 24_000;
    graph.regions.get_mut(&RegionId(1)).unwrap().color = Some([1, 2, 3]);
    let out = go(&mut doc, &graph);
    assert!(out.access_off.is_empty(), "nothing here touches the audio");
    assert!(doc.access(SourceId(1)) && doc.access(SourceId(2)));

    // A region moves to another sequence, and a sequence goes away and another comes.
    graph.regions.get_mut(&RegionId(3)).unwrap().sequence = SequenceId(1);
    graph.sequences.remove(&SequenceId(2));
    graph.sequences.insert(SequenceId(3), sequence(3));
    graph.regions.get_mut(&RegionId(2)).unwrap().sequence = SequenceId(3);
    go(&mut doc, &graph);

    // A path that changes alone makes no call and keeps access: the opener takes the new file.
    opener.insert("source-1-moved.wav", ramp(20_000, 2));
    graph.sources.get_mut(&SourceId(1)).unwrap().path = PathBuf::from("source-1-moved.wav");
    let before = opener.opened();
    let out = go(&mut doc, &graph);
    assert!(out.access_off.is_empty() && doc.access(SourceId(1)));
    assert_eq!(
        opener.opened(),
        before,
        "no reader was reopened for a moved file"
    );

    // The audio itself changes: access goes off first, the plug-in drops its readers and starts
    // the analysis again when it is switched on again.
    graph.sources.get_mut(&SourceId(1)).unwrap().frames = 26_000;
    graph.sources.get_mut(&SourceId(1)).unwrap().path = PathBuf::from("source-1-long.wav");
    let out = go(&mut doc, &graph);
    assert_eq!(out.access_off, [SourceId(1)]);
    poll_until(&mut doc, "the analysis again", |e| completed(e, 1));

    // A persistent id changes: the source, its modifications and their regions are made again.
    graph.sources.get_mut(&SourceId(1)).unwrap().persistent = "src-1-b".into();
    graph
        .modifications
        .get_mut(&ModificationId(1))
        .unwrap()
        .persistent = "mod-1-b".into();
    graph
        .modifications
        .get_mut(&ModificationId(3))
        .unwrap()
        .persistent = "mod-3-b".into();
    let out = go(&mut doc, &graph);
    assert_eq!(out.access_off, [SourceId(1)]);
    poll_until(&mut doc, "the analysis of the new source", |e| {
        completed(e, 1)
    });

    // A new edit as a copy, then everything of the first source goes to the undo history (the
    // plug-in keeps it deactivated) and comes back.
    graph.modifications.insert(
        ModificationId(4),
        ModificationSpec {
            clone_of: Some(ModificationId(1)),
            ..modification(1, 4)
        },
    );
    graph
        .regions
        .insert(RegionId(4), region(4, 1, 1_000, 2_000));
    go(&mut doc, &graph);
    let alive = graph.clone();
    for id in [1, 3, 4] {
        graph
            .regions
            .retain(|_, r| r.modification != ModificationId(id));
        graph
            .modifications
            .get_mut(&ModificationId(id))
            .unwrap()
            .dormant = true;
    }
    graph.sources.get_mut(&SourceId(1)).unwrap().dormant = true;
    let out = go(&mut doc, &graph);
    assert!(
        out.access_off.is_empty() && !doc.access(SourceId(1)),
        "a deactivated source is not read"
    );
    assert!(
        doc.set_access(SourceId(1), true).is_err(),
        "a deactivated source cannot be read"
    );
    let out = go(&mut doc, &alive);
    assert!(out.access_off.is_empty());
    doc.set_access(SourceId(1), true).unwrap();
    poll_until(&mut doc, "the analysis after the undo", |e| completed(e, 1));

    // An edit the interface would refuse sends nothing and leaves the document usable.
    let refused = doc.apply(&[GraphOp::DropSource {
        id: SourceId(2),
        keep_for_undo: false,
    }]);
    assert!(matches!(refused, Err(AraError::Graph(_))));
    assert_eq!(doc.graph(), &alive.without_hints());
    assert!(doc.failure().is_none());

    // Store: the plug-in writes its archive through the host's writer.
    let archive = doc.store().expect("the document is stored");
    assert!(!archive.is_empty());

    // The document refuses to end while an instance is bound to it; once the instance is gone
    // it ends, and the registration with it.
    assert_eq!(doc.bound_instances(), 1);
    assert!(matches!(doc.destroy(), Err(AraError::InstancesAlive(1))));
    assert!(doc.failure().is_none() && doc.graph().sources.len() == 2);
    bound.deactivate(processor);
    drop(bound);
    drop(manager);
    drop(guard);
    let id = doc.id();
    doc.destroy().expect("the document ends");
    assert_eq!(doc.open_readers(), 0);
    assert!(atomik_plugin_host::ara_controller(id).is_none());
    assert!(matches!(doc.apply(&[]), Err(AraError::Invalid(_))));
    drop(doc);
    assert_eq!(
        rig.module.init_count(),
        1,
        "the host still holds ARA initialised"
    );
    drop(host);
    assert_eq!(
        rig.module.init_count(),
        0,
        "ARA was uninitialised with the last host"
    );
    rig.assert_clean();
}

#[test]
fn dropping_the_document_ends_it_and_a_document_is_made_again_from_the_same_host() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let (host, mut doc) = open_document(&rig, "Atomik Test ARA", files());
    go(&mut doc, &base());
    doc.set_access(SourceId(1), true).unwrap();
    // Dropped with a graph, access on and an analysis maybe running.
    drop(doc);
    assert_eq!(rig.module.init_count(), 1);
    let mut doc = host
        .create_document(DocumentConfig {
            name: "Again".to_string(),
            rate: RATE,
            opener: files(),
        })
        .expect("a second document of the same host");
    go(&mut doc, &base());
    drop(doc);
    drop(host);
    assert_eq!(rig.module.init_count(), 0);
    rig.assert_clean();
}

#[test]
fn two_documents_of_one_plugin_are_independent() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let (host, mut a) = open_document(&rig, "Atomik Test ARA", files());
    let mut b = host
        .create_document(DocumentConfig {
            name: "Other".to_string(),
            rate: RATE,
            opener: files(),
        })
        .expect("a second document");
    assert_ne!(a.id(), b.id());
    go(&mut a, &base());
    let mut other = base();
    other.regions.clear();
    other.modifications.clear();
    go(&mut b, &other);
    a.set_access(SourceId(1), true).unwrap();
    assert!(a.access(SourceId(1)) && !b.access(SourceId(1)));
    poll_until(&mut a, "the analysis of the first document", |e| {
        completed(e, 1)
    });
    drop(a);
    assert!(b.poll().is_ok());
    drop(b);
    drop(host);
    assert_eq!(rig.module.init_count(), 0);
    rig.assert_clean();
}

#[test]
fn a_plugin_whose_table_ends_early_is_refused_and_leaves_nothing_behind() {
    let _t = turn();
    let rig = Rig::open(ARA_BAD);
    // SAFETY: the factory is the library's static data, valid while the rig holds it.
    let host = unsafe { AraHost::open(rig.factory("Atomik Test ARA Short Table")) }
        .expect("the factory itself is fine");
    let refused = host.create_document(DocumentConfig {
        name: "Short".to_string(),
        rate: RATE,
        opener: files(),
    });
    match refused {
        Err(AraError::Refused(text)) => assert!(text.contains("storeObjectsToArchive"), "{text}"),
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("a short table was accepted"),
    }
    drop(host);
    assert_eq!(rig.module.init_count(), 0);
    rig.assert_clean();
}

#[test]
fn a_plugin_that_speaks_only_an_old_generation_is_refused_before_it_is_started() {
    let _t = turn();
    let rig = Rig::open(ARA_BAD);
    // SAFETY: as above.
    let refused = unsafe { AraHost::open(rig.factory("Atomik Test ARA Old Generation")) };
    match refused {
        Err(AraError::Refused(text)) => assert!(text.contains("generation"), "{text}"),
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("an old generation was accepted"),
    }
    assert_eq!(rig.module.init_count(), 0, "ARA was never initialised");
    rig.assert_clean();
}

#[test]
fn a_null_factory_is_refused() {
    // SAFETY: a null factory is refused before it is read.
    let refused = unsafe { AraHost::open(std::ptr::null()) };
    assert!(matches!(refused, Err(AraError::Refused(_))));
}
