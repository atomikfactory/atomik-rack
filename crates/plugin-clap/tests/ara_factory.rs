//! The ARA factory of a CLAP plugin, as the code that hosts a document gets it from the backend:
//! the description the scan read, the library kept loaded for as long as the handle lives, and a
//! refusal for a plugin that has no entry in the library's ARA factory (or whose entry the host
//! cannot use).

mod support;

use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_plugin_host::PluginBackend;
use std::sync::Mutex;
use support::*;

const ARA: &str = "atomik-test-clap-ara";
const ARA_BAD: &str = "atomik-test-clap-ara-bad";
const PLAIN: &str = "atomik-test-clap";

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
    let (backend, path) = backend_for(ARA);
    let scanned = backend.scan_file(&path).unwrap();
    assert_eq!(scanned.len(), 2);
    for plugin in &scanned {
        let handle = backend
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
fn each_plugin_gets_its_own_factory_whatever_the_order_of_the_two_lists() {
    let _t = turn();
    let (backend, _path) = backend_for(ARA);
    let normal = backend
        .open_ara_factory(&clap_ref("atomik.test.ara"))
        .unwrap();
    let legacy = backend
        .open_ara_factory(&clap_ref("atomik.test.ara.legacy"))
        .unwrap();
    assert_ne!(normal.factory(), legacy.factory());
    assert_eq!(normal.info().name, "Atomik Test ARA");
    assert_eq!(legacy.info().name, "Atomik Test ARA Legacy");
}

#[test]
fn a_plugin_without_an_ara_entry_or_one_the_host_cannot_use_has_no_factory() {
    let _t = turn();
    let (backend, path) = backend_for(PLAIN);
    for plugin in backend.scan_file(&path).unwrap() {
        let e = backend.open_ara_factory(&plugin.plugin).unwrap_err();
        assert!(e.to_string().contains("no ARA factory"), "{e}");
    }
    // A plugin that speaks only the first ARA generation was listed as a plain one.
    let (backend, path) = backend_for(ARA_BAD);
    let scanned = backend.scan_file(&path).unwrap();
    let old = scanned
        .iter()
        .find(|p| p.layout.name.contains("Old Generation"))
        .expect("the old-generation plugin");
    assert!(old.ara.is_none());
    assert!(backend.open_ara_factory(&old.plugin).is_err());
    // A plugin the backend was never told of.
    let unknown = PluginRef {
        format: PluginFormat::Clap,
        id: "atomik.test.nothing".to_string(),
    };
    assert!(backend.open_ara_factory(&unknown).is_err());
}

#[test]
fn the_factory_stays_valid_after_the_backend_is_gone() {
    let _t = turn();
    let (backend, _path) = backend_for(ARA);
    let handle = backend
        .open_ara_factory(&clap_ref("atomik.test.ara"))
        .unwrap();
    let address = handle.factory();
    drop(backend);
    // The keeper holds the library: the description is still readable through the address.
    // SAFETY: the address is the plugin's static `ARAFactory`; the handle keeps its library loaded
    // and initialised, and `structSize` is the first member (read by value).
    let size = unsafe {
        atomik_ara_api::read_member!(
            address as *const atomik_ara_api::ARAFactory,
            atomik_ara_api::ARAFactory,
            structSize
        )
    };
    assert!(size >= atomik_ara_api::kARAFactoryMinSize);
    drop(handle);
}
