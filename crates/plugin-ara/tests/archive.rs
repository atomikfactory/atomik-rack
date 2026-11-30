//! Archives against the strict ARA test plugin: what a plug-in stores comes back through a restore
//! into a new document (the render after equals the render before, bit for bit), an archive of an
//! older kind the plug-in lists is accepted and one of a kind it does not list is refused before
//! anything is sent, and a restore that fails inside the edit cycle ends the cycle and leaves the
//! document failed for good.

mod support;

use atomik_plugin_ara::*;
use atomik_test_ara_core::archive::{ARCHIVE_ID_V1, Archive, ArchivedModification, decode, encode};
use atomik_test_ara_core::{Flavor, archive_ids, factory, snapshot, take_violations};
use std::sync::Arc;
use support::*;

/// Every region of the bed rendered whole: `(region, channels)`.
fn render_all(bed: &mut Bed) -> Vec<(u64, Vec<Vec<f32>>)> {
    (1..=5)
        .map(|id| (id, bed.render(id, None).channels))
        .collect()
}

#[test]
fn store_destroy_create_restore_gives_a_plugin_whose_render_equals_the_render_before() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let edits = [
        edit_of((1_000, 9_000), 500, false),
        edit_of((3_000, 4_000), 1_000, true),
    ];

    let mut bed = Bed::open(&rig, Song::stepped_and_ramped(), Start::Fresh);
    bed.edit((1_000, 9_000), 500, false);
    bed.edit((3_000, 4_000), 1_000, true);
    let before = render_all(&mut bed);
    for (id, channels) in &before {
        assert!(
            same_bits(channels, &bed.expected(*id, None, &edits)),
            "region {id}"
        );
    }
    let archive = bed.doc.store().expect("the document is stored");
    let id = bed.host.archive_id().to_string();
    assert!(!archive.is_empty());
    // The whole document and its plug-in go away.
    drop(bed);
    assert_eq!(rig.module.init_count(), 0, "ARA was uninitialised");

    // A new document of the same plug-in, made again from the song and restored from the archive.
    let mut after_bed = Bed::open(
        &rig,
        Song::stepped_and_ramped(),
        Start::Restore {
            archive: &archive,
            id: &id,
        },
    );
    assert_eq!(
        after_bed.doc.preserving(ModificationId(1)).unwrap(),
        Some(false),
        "the plug-in knows its edits again"
    );
    let after = render_all(&mut after_bed);
    for ((id, a), (_, b)) in before.iter().zip(&after) {
        assert!(
            same_bits(a, b),
            "region {id}: the render after the restore is the render before"
        );
    }
    // Without the restore the same graph renders the asset: the archive is what made the edits.
    drop(after_bed);
    let mut plain = Bed::open(&rig, Song::stepped_and_ramped(), Start::Fresh);
    assert!(!same_bits(&plain.render(1, None).channels, &before[0].1));
    drop(plain);
    rig.assert_clean();
}

#[test]
fn an_archive_of_an_older_kind_the_plugin_lists_is_restored() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let (own, compatible) = archive_ids(Flavor::Normal);
    assert_eq!(compatible, [ARCHIVE_ID_V1]);
    // The older kind, written by the plug-in's codec; it has no inversion flag, only a gain.
    let edit = edit_of((2_000, 5_000), 250, false);
    let old = encode(
        &Archive {
            sources: vec!["src-1".into()],
            modifications: vec![ArchivedModification {
                id: "mod-1".into(),
                source: "src-1".into(),
                edits: vec![edit],
            }],
        },
        1,
    );
    let host_ids = {
        // SAFETY: the factory is the library's static data, valid while the rig holds it.
        let host = unsafe { AraHost::open(rig.factory("Atomik Test ARA")) }.unwrap();
        assert_eq!(host.archive_id(), own);
        assert!(host.accepts_archive_id(ARCHIVE_ID_V1) && host.accepts_archive_id(own));
        assert!(!host.accepts_archive_id("atomik.test.ara.archive.3"));
        host.compatible_archive_ids().to_vec()
    };
    assert_eq!(host_ids, [ARCHIVE_ID_V1]);
    let mut bed = Bed::open(
        &rig,
        Song::stepped_and_ramped(),
        Start::Restore {
            archive: &old,
            id: ARCHIVE_ID_V1,
        },
    );
    // The modification of the archive has its edit; the other one, not in the archive, none.
    assert!(same_bits(
        &bed.render(1, None).channels,
        &bed.expected(1, None, &[edit])
    ));
    assert!(same_bits(
        &bed.render(5, None).channels,
        &bed.expected(5, None, &[])
    ));
    drop(bed);
    rig.assert_clean();
}

#[test]
fn an_archive_of_a_kind_the_plugin_does_not_list_is_refused_before_anything_is_sent() {
    let _t = turn();
    let rig = Rig::open(ARA);
    let (host, mut doc) = open_document(&rig, "Atomik Test ARA", files());
    let song = Song::stepped_and_ramped();
    let ops = plan(doc.graph(), &Bed::graph_for(&song));
    let archive = encode(&Archive::default(), 2);
    for id in ["", "atomik.test.ara.archive.3", "other plug-in"] {
        match doc.restore(&ops, &archive, id) {
            Err(AraError::ArchiveId(found)) => assert_eq!(found, id),
            other => panic!("{other:?}"),
        }
    }
    assert!(
        doc.failure().is_none(),
        "a refusal does not fail the document"
    );
    assert!(
        doc.graph().sources.is_empty(),
        "nothing was sent: no graph was made"
    );
    // The same ops with an id the plug-in reads go through.
    doc.restore(&ops, &archive, host.archive_id())
        .expect("the restore");
    assert_eq!(doc.graph().sources.len(), 2);
    drop(doc);
    drop(host);
    rig.assert_clean();
}

/// The bytes of a good archive, and the ways to damage it.
fn damaged_archives() -> Vec<(&'static str, Vec<u8>)> {
    let good = encode(
        &Archive {
            sources: vec!["src-1".into()],
            modifications: vec![ArchivedModification {
                id: "mod-1".into(),
                source: "src-1".into(),
                edits: vec![edit_of((10, 20), 500, false)],
            }],
        },
        2,
    );
    assert!(decode(&good).is_ok());
    let mut flipped = good.clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 0xFF;
    let mut magic = good.clone();
    magic[0] = b'X';
    vec![
        ("truncated", good[..good.len() / 2].to_vec()),
        ("a flipped byte", flipped),
        ("another magic", magic),
        ("garbage", vec![0xAB; 200]),
        ("empty", Vec::new()),
    ]
}

#[test]
fn a_failure_in_the_plugin_mid_cycle_ends_the_cycle_and_leaves_the_document_failed() {
    // The plug-in linked into the test: its own view of the document says whether the edit cycle
    // was ended.
    let song = Song::stepped_and_ramped();
    for (what, bytes) in damaged_archives() {
        // SAFETY: the factory is the test plug-in's static data, valid for the process.
        let host = unsafe { AraHost::open(factory(Flavor::Normal)) }.expect("the host opens");
        let mut doc = host
            .create_document(DocumentConfig {
                name: "Song".into(),
                rate: RATE,
                opener: files(),
            })
            .expect("a document");
        let ops = plan(doc.graph(), &Bed::graph_for(&song));
        let id = host.archive_id().to_string();
        let error = doc
            .restore(&ops, &bytes, &id)
            .expect_err("a damaged archive does not restore");
        let AraError::Plugin(text) = &error else {
            panic!("{what}: {error:?}")
        };
        assert!(
            text.contains("restoreObjectsFromArchive failed"),
            "{what}: {text}"
        );
        // The cycle was ended even though the restore failed in the middle of it.
        let seen = snapshot(doc.controller_ref()).expect("the plug-in's document");
        assert!(
            !seen.editing,
            "{what}: the plug-in is still in an edit cycle"
        );
        // The document is failed for good, with the first failure, and says so to every call.
        assert!(
            doc.failure()
                .is_some_and(|t| t.contains("restoreObjectsFromArchive"))
        );
        assert!(matches!(doc.apply(&[]), Err(AraError::Failed(_))), "{what}");
        assert!(matches!(doc.poll(), Err(AraError::Failed(_))));
        assert!(matches!(doc.store(), Err(AraError::Failed(_))));
        assert!(matches!(
            doc.restore(&[], &bytes, &id),
            Err(AraError::Failed(_))
        ));
        // It can still be ended: the plug-in's controller goes, nothing is left behind.
        assert!(doc.destroy().is_ok());
        drop(doc);
        drop(host);
    }
    assert_eq!(
        take_violations(),
        vec![],
        "the plug-in found nothing wrong with the host"
    );
    assert_eq!(take_asserts(), vec![]);
}

#[test]
fn a_restore_into_a_document_that_has_no_graph_for_the_archive_skips_what_it_lacks() {
    // The archive names a modification the song no longer has: the plug-in skips it, and the
    // restore still succeeds (an archived state without an object is skipped).
    let _t = turn();
    let rig = Rig::open(ARA);
    let (host, mut doc) = open_document(&rig, "Atomik Test ARA", Arc::new(MemoryOpener::new()));
    let archive = encode(
        &Archive {
            sources: vec!["gone".into()],
            modifications: vec![ArchivedModification {
                id: "mod-gone".into(),
                source: "gone".into(),
                edits: vec![edit_of((0, 10), 500, false)],
            }],
        },
        2,
    );
    doc.restore(&[], &archive, host.archive_id())
        .expect("the restore skips what has no object");
    assert!(doc.failure().is_none());
    drop(doc);
    drop(host);
    rig.assert_clean();
}
