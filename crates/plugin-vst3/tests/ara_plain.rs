//! The ARA test plugin libraries load as plain VST3 effects in the existing host: the scan lists
//! the audio classes (an ARA main factory class is not a plugin), an instance that no ARA document
//! binds passes its input through, bit for bit. The ARA side itself is exercised from the host
//! work that follows; here only what must keep working without it.
// Justification: copies of the same f32 samples are compared bit for bit.
#![allow(clippy::float_cmp)]

atomik_testkit::install_alloc_guard!();

mod support;

use atomik_core::BATCH;
use atomik_device_sdk::{Channels, RunMode};
use atomik_plugin_host::ScannedPlugin;
use support::*;

const ARA: &str = "atomik-test-vst3-ara";
const ARA_BAD: &str = "atomik-test-vst3-ara-bad";

/// The class id of a plugin of the ARA libraries (`atomik_test_vst3_ara`, `..._ara_bad`).
fn ara_id(library_word: u32, n: u32) -> String {
    format!(
        "{:08x}{:08x}{:08x}{n:08x}",
        library_word, 0x4A5B_4C01u32, 0x8D2E_1F00u32
    )
}

fn scan(package: &str) -> (Kit, Vec<ScannedPlugin>) {
    let k = kit_of(Format::Vst3, package);
    let found = k.backend.scan_file(&k.path).unwrap();
    (k, found)
}

#[test]
fn the_ara_library_lists_its_two_effects_and_not_its_ara_classes() {
    let (_, found) = scan(ARA);
    let ids: Vec<&str> = found.iter().map(|p| p.plugin.id.as_str()).collect();
    assert_eq!(ids, [ara_id(0xA70F_1C10, 1), ara_id(0xA70F_1C10, 2)]);
    let names: Vec<&str> = found.iter().map(|p| p.layout.name.as_str()).collect();
    assert_eq!(names, ["Atomik Test ARA", "Atomik Test ARA Legacy"]);
    for p in &found {
        assert!(p.unsupported.is_none(), "{:?}", p.unsupported);
        assert_eq!(p.layout.main_in, Some(Channels::Stereo));
        assert_eq!(p.layout.main_out, Some(Channels::Stereo));
        // The editor's six controls.
        let params: Vec<u32> = p.layout.params.iter().map(|q| q.id).collect();
        assert_eq!(params, [1, 2, 3, 4, 5, 6]);
    }
}

#[test]
fn the_misbehaving_ara_library_scans_as_five_plain_effects() {
    let (_, found) = scan(ARA_BAD);
    let names: Vec<&str> = found.iter().map(|p| p.layout.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Atomik Test ARA Crash In Restore",
            "Atomik Test ARA Crash On Reader",
            "Atomik Test ARA Hang In Edit",
            "Atomik Test ARA Old Generation",
            "Atomik Test ARA Short Table",
        ]
    );
    assert!(found.iter().all(|p| p.unsupported.is_none()));
}

#[test]
fn an_unbound_instance_passes_its_input_through_bit_for_bit() {
    let (k, found) = scan(ARA);
    for p in &found {
        let mut rig = rig_for(&*k.backend, &p.plugin, RunMode::Realtime);
        let mut h = rig.harness();
        let mut l = [0.0f32; BATCH];
        let mut r = [0.0f32; BATCH];
        for (i, (a, b)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            *a = (i as f32 + 1.0) / 100.0;
            *b = -(i as f32 + 1.0) / 77.0;
        }
        *h.input_mut("in_l") = l;
        *h.input_mut("in_r") = r;
        for _ in 0..3 {
            h.process();
            assert_eq!(&h.output("out_l")[..], &l[..], "{}", p.layout.name);
            assert_eq!(&h.output("out_r")[..], &r[..], "{}", p.layout.name);
        }
    }
}
