//! What a scan learns of the ARA side of a CLAP plugin: the static description of the plugin's
//! ARA factory, nothing else. The ARA test library lists two plugins in its ARA factory, in the
//! opposite order from its plugin factory, and the scan pairs them by plugin id; an entry that
//! misbehaves in the scan leaves a plain plugin with the reason; plugins of libraries without an
//! ARA factory have no ARA side; and the scan neither initialises ARA nor creates a document (the
//! test plug-in is strict about both).

#[path = "support/ara_host.rs"]
mod ara_host;
mod support;

use ara_host::Hooks;
use atomik_ara_api::{kARAContentTypeNotes, kARAPlaybackTransformationNoChanges};
use atomik_plugin_host::{PluginBackend, ScanEvent, ScannedPlugin};
use std::sync::Mutex;
use support::*;

const ARA: &str = "atomik-test-clap-ara";
const ARA_BAD: &str = "atomik-test-clap-ara-bad";

/// The library keeps process-wide records: the tests of this file take turns.
static SERIAL: Mutex<()> = Mutex::new(());

fn turn() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn scan(package: &str) -> (std::path::PathBuf, Vec<ScannedPlugin>) {
    let (backend, path) = backend_for(package);
    let found = backend.scan_file(&path).unwrap();
    (path, found)
}

fn by_id<'a>(found: &'a [ScannedPlugin], id: &str) -> &'a ScannedPlugin {
    found
        .iter()
        .find(|p| p.plugin.id == id)
        .unwrap_or_else(|| panic!("{id}"))
}

#[test]
fn the_ara_plugins_carry_the_static_description_of_their_factory() {
    let _t = turn();
    let (_, found) = scan(ARA);
    // The plugin factory lists the normal plugin first; the library's ARA factory lists it second.
    assert_eq!(found[0].plugin.id, "atomik.test.ara");
    let normal = found[0].ara.as_ref().expect("the plugin has an ARA side");
    assert_eq!(normal.factory_id, "org.atomik.test.ara.normal");
    assert_eq!(normal.name, "Atomik Test ARA");
    assert_eq!(normal.name, found[0].layout.name);
    assert_eq!(normal.vendor, "Atomik");
    assert_eq!(normal.version, "1.0.0");
    assert_eq!(normal.url, "https://example.invalid/ara");
    assert_eq!(normal.generation, (4, 6));
    assert_eq!(normal.archive_id, "atomik.test.ara.archive.2");
    assert_eq!(normal.compatible_archive_ids, ["atomik.test.ara.archive.1"]);
    assert_eq!(
        normal.transformations,
        kARAPlaybackTransformationNoChanges as u32
    );
    assert_eq!(normal.content_types, [kARAContentTypeNotes as u32]);
    assert!(found[0].ara_note.is_none());

    // The second plugin writes the older archive format and reads nothing older.
    let legacy = by_id(&found, "atomik.test.ara.legacy")
        .ara
        .as_ref()
        .expect("the legacy plugin has one too");
    assert_eq!(legacy.factory_id, "org.atomik.test.ara.legacy");
    assert_eq!(legacy.archive_id, "atomik.test.ara.archive.1");
    assert!(legacy.compatible_archive_ids.is_empty());
}

#[test]
fn a_scan_does_not_start_ara_or_create_a_document() {
    let _t = turn();
    let (path, found) = scan(ARA);
    assert!(found.iter().all(|p| p.ara.is_some()));
    // The same library, as the backend loaded it: no `initializeARA` call is open and the
    // plug-in recorded no misuse (a document made or a factory started without the host's
    // configuration would be one).
    let hooks = Hooks::open(&path);
    assert_eq!(hooks.init_count(), 0);
    assert_eq!(hooks.violations(), 0);
}

#[test]
fn an_entry_that_misbehaves_in_the_scan_is_a_plain_plugin_with_the_reason() {
    let _t = turn();
    let (_, found) = scan(ARA_BAD);
    // Generation 1.0 only: the plugin is listed, with no ARA side and the reason.
    let old = by_id(&found, "atomik.test.ara.old-generation");
    assert!(old.ara.is_none());
    assert!(old.unsupported.is_none(), "still a usable plain plugin");
    let note = old
        .ara_note
        .as_deref()
        .expect("the reason for the scan log");
    assert!(note.contains("generation 2 to 2"), "{note}");
    // The other entries of the library are fine as far as the scan can tell (their faults show
    // later, at work).
    for id in [
        "atomik.test.ara.crash-restore",
        "atomik.test.ara.crash-reader",
        "atomik.test.ara.hang-edit",
        "atomik.test.ara.short-table",
    ] {
        let p = by_id(&found, id);
        assert!(p.ara.is_some(), "{id}");
        assert!(p.ara_note.is_none(), "{id}");
    }
}

#[test]
fn plugins_of_libraries_without_an_ara_factory_have_no_ara_side() {
    let _t = turn();
    for package in ["atomik-test-clap", "atomik-test-clap-variants"] {
        let (_, found) = scan(package);
        assert!(!found.is_empty(), "{package}");
        for p in found {
            assert!(p.ara.is_none(), "{package}: {}", p.layout.name);
            assert!(p.ara_note.is_none(), "{package}: {}", p.layout.name);
        }
    }
}

#[test]
fn the_streamed_scan_reports_the_ara_side_with_each_finished_plugin_only() {
    let _t = turn();
    let (backend, path) = backend_for(ARA);
    let mut announced = Vec::new();
    let mut done = Vec::new();
    backend
        .scan_file_each(&path, &[], &mut |event| match event {
            ScanEvent::Classes(all) => announced = all,
            ScanEvent::Class(p) => done.push(p),
        })
        .unwrap();
    assert_eq!(announced.len(), 2);
    assert!(
        announced.iter().all(|p| p.ara.is_none()),
        "the announcement is made before anything is read"
    );
    assert_eq!(done.len(), 2);
    assert!(done.iter().all(|p| p.ara.is_some()));
}
