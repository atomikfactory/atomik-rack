//! What a scan learns of the ARA side of a plugin: the static description of the plugin's ARA
//! factory, nothing else. The ARA test library lists the plugin's ARA description; a class that
//! misbehaves in the scan is listed as a plain plugin with the reason; plugins without an ARA
//! class have no ARA side; and the scan neither initialises ARA nor creates a document (the
//! test plug-in is strict about both).

mod support;

use atomik_ara_api::{kARAContentTypeNotes, kARAPlaybackTransformationNoChanges};
use atomik_plugin_host::{ScanEvent, ScanResult, ScannedPlugin};
use std::sync::Mutex;
use support::ara_host::Module;
use support::*;

const ARA: &str = "atomik-test-vst3-ara";
const ARA_BAD: &str = "atomik-test-vst3-ara-bad";

/// The library keeps process-wide records: the tests of this file take turns.
static SERIAL: Mutex<()> = Mutex::new(());

fn turn() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn scan(package: &str) -> (Kit, Vec<ScannedPlugin>) {
    let k = kit_of(Format::Vst3, package);
    let found = k.backend.scan_file(&k.path).unwrap();
    (k, found)
}

#[test]
fn the_ara_plugins_carry_the_static_description_of_their_factory() {
    let _t = turn();
    let (_, found) = scan(ARA);
    let normal = found[0].ara.as_ref().expect("the plugin has an ARA side");
    assert_eq!(normal.factory_id, "org.atomik.test.ara.normal");
    assert_eq!(normal.name, "Atomik Test ARA");
    assert_eq!(
        normal.name, found[0].layout.name,
        "the ARA name is the class name"
    );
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
    let legacy = found[1]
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
    let (k, found) = scan(ARA);
    assert!(found.iter().all(|p| p.ara.is_some()));
    // The same library, as the backend loaded it: no `initializeARA` call is open and the
    // plug-in recorded no misuse (a document made or a factory started without the host's
    // configuration would be one).
    let m = Module::open_path(&k.path);
    assert_eq!(m.init_count(), 0);
    assert_eq!(m.violations(), 0);
}

#[test]
fn a_class_that_misbehaves_in_the_scan_is_a_plain_plugin_with_the_reason() {
    let _t = turn();
    let (_, found) = scan(ARA_BAD);
    let by = |suffix: &str| {
        found
            .iter()
            .find(|p| p.layout.name.ends_with(suffix))
            .unwrap_or_else(|| panic!("{suffix}"))
    };
    // Generation 1.0 only: the plugin is listed, with no ARA side and the reason.
    let old = by("Old Generation");
    assert!(old.ara.is_none());
    assert!(old.unsupported.is_none(), "still a usable plain plugin");
    let note = old
        .ara_note
        .as_deref()
        .expect("the reason for the scan log");
    assert!(note.contains("generation 2 to 2"), "{note}");
    // The other classes of the library are fine as far as the scan can tell (their faults show
    // later, at work).
    for suffix in [
        "Crash In Restore",
        "Crash On Reader",
        "Hang In Edit",
        "Short Table",
    ] {
        let p = by(suffix);
        assert!(p.ara.is_some(), "{suffix}");
        assert!(p.ara_note.is_none(), "{suffix}");
    }
}

#[test]
fn plugins_without_an_ara_class_have_no_ara_side() {
    let _t = turn();
    for package in ["atomik-test-vst3", "atomik-test-vst3-variants"] {
        let (_, found) = scan(package);
        assert!(!found.is_empty(), "{package}");
        for p in found {
            assert!(p.ara.is_none(), "{package}: {}", p.layout.name);
            assert!(p.ara_note.is_none(), "{package}: {}", p.layout.name);
        }
    }
}

#[test]
fn the_streamed_scan_reports_the_ara_side_with_each_finished_class_only() {
    let _t = turn();
    let k = kit_of(Format::Vst3, ARA);
    let mut announced = Vec::new();
    let mut done = Vec::new();
    k.backend
        .scan_file_each(&k.path, &[], &mut |event| match event {
            ScanEvent::Classes(all) => announced = all,
            ScanEvent::Class(p) => done.push(p),
        })
        .unwrap();
    assert_eq!(announced.len(), 2);
    assert!(
        announced.iter().all(|p| p.ara.is_none()),
        "nothing is read before the class is"
    );
    assert_eq!(done.len(), 2);
    assert!(done.iter().all(|p| p.ara.is_some()));
    // What the scanner prints is what the parent reads back, the ARA side included.
    let result = ScanResult {
        path: k.path.clone(),
        format: atomik_device_sdk::PluginFormat::Vst3,
        plugins: done.clone(),
        error: None,
    };
    let back = ScanResult::from_json(&result.to_json()).unwrap();
    assert_eq!(back.plugins, done);
}
