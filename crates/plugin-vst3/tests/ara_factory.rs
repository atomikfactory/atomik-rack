//! The ARA factory of a plugin, as the code that hosts a document gets it from the backend: the
//! description the scan read, the library kept loaded for as long as the handle lives, and a
//! refusal for a plugin that has no ARA class (or whose ARA class the host cannot use).

mod support;

use std::sync::Mutex;
use support::*;

const ARA: &str = "atomik-test-vst3-ara";
const ARA_BAD: &str = "atomik-test-vst3-ara-bad";
const PLAIN: &str = "atomik-test-vst3";

/// The library keeps process-wide records: the tests of this file take turns.
static SERIAL: Mutex<()> = Mutex::new(());

fn turn() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[test]
fn the_handle_carries_the_description_the_scan_read_and_a_factory() {
    let _t = turn();
    let k = kit_of(Format::Vst3, ARA);
    let scanned = k.backend.scan_file(&k.path).unwrap();
    for plugin in &scanned {
        let handle = k
            .backend
            .open_ara_factory(&plugin.plugin)
            .expect("an ARA plugin gives its factory");
        assert_eq!(Some(handle.info()), plugin.ara.as_ref());
        assert_ne!(handle.factory(), 0, "the address of the plugin's factory");
        let (address, info, _keeper) = handle.into_parts();
        assert_ne!(address, 0);
        assert_eq!(Some(&info), plugin.ara.as_ref());
    }
}

#[test]
fn a_plugin_without_an_ara_class_or_one_the_host_cannot_use_has_no_factory() {
    let _t = turn();
    let k = kit_of(Format::Vst3, PLAIN);
    for plugin in k.backend.scan_file(&k.path).unwrap() {
        let e = k.backend.open_ara_factory(&plugin.plugin).unwrap_err();
        assert!(e.to_string().contains("no ARA class"), "{e}");
    }
    // A plugin that speaks only the first ARA generation was listed as a plain one.
    let k = kit_of(Format::Vst3, ARA_BAD);
    let scanned = k.backend.scan_file(&k.path).unwrap();
    let old = scanned
        .iter()
        .find(|p| p.layout.name.contains("Old Generation"))
        .expect("the old-generation plugin");
    assert!(old.ara.is_none());
    assert!(k.backend.open_ara_factory(&old.plugin).is_err());
    // A plugin the backend was never told of.
    let unknown = atomik_device_sdk::PluginRef {
        format: atomik_device_sdk::PluginFormat::Vst3,
        id: "0".repeat(32),
    };
    assert!(k.backend.open_ara_factory(&unknown).is_err());
}
