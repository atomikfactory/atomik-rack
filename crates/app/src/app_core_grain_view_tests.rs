//! The Graintable's live view feed: the tap of a Graintable is switched on only while a slot reads
//! the live input (and, in the windowed app, its panel is on screen), the newest peaks reach the
//! rack view, a tap that did not move is not read again, and a device that reads only its sample
//! or a table costs nothing.

use super::*;
use crate::sink::RecordingSink;
use atomik_devices::graintable::{DESCRIPTOR, LIVE_BINS};
use atomik_model::{Command, DeviceKey};

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_string())
}

fn set(c: &mut AppCore<RecordingSink>, k: &str, p: &str, v: f32) {
    c.apply_command(Command::SetParam {
        key: key(k),
        param: p.into(),
        value: v,
        merge: None,
    })
    .unwrap_or_else(|e| panic!("{k} {p}: {e}"));
}

fn rack(only_shown: bool) -> AppCore<RecordingSink> {
    let mut c = AppCore::new(RecordingSink::new());
    c.set_analyse_only_shown(only_shown);
    c.apply_command(Command::AddDevice {
        index: usize::MAX,
        type_id: DESCRIPTOR.type_id.into(),
        key: Some(key("gt")),
    })
    .unwrap();
    c
}

fn bins(n: usize, head: u64) -> (Vec<f32>, Vec<f32>, u64) {
    let l: Vec<f32> = (0..n).map(|i| (i % 10) as f32 / 10.0).collect();
    (l.clone(), l, head)
}

fn live(c: &AppCore<RecordingSink>) -> bool {
    let id = c.device_id(&key("gt")).expect("an id");
    c.sink().scopes_live.contains(&id)
}

#[test]
fn a_device_that_reads_no_live_input_is_never_switched_on() {
    let mut c = rack(false);
    let id = c.device_id(&key("gt")).unwrap();
    c.sink_mut().device_scopes.insert(id, bins(50, 50));
    c.frame();
    c.frame();
    assert!(!live(&c), "the default patch reads its sample");
    assert!(c.view().graintable_live(&key("gt")).is_empty());
    assert_eq!(c.graintable_devices(), &[key("gt")]);
    assert!(!c.graintable_live_on(&key("gt")));
    // A table, and a slot that is off with a live source, read nothing live either.
    set(&mut c, "gt", "slot_a.engine", 2.0);
    set(&mut c, "gt", "slot_a.source", 1.0);
    c.frame();
    assert!(!live(&c));
}

#[test]
fn a_slot_on_the_live_source_switches_the_tap_on_and_the_peaks_reach_the_view() {
    let mut c = rack(false);
    let id = c.device_id(&key("gt")).unwrap();
    set(&mut c, "gt", "slot_a.source", 1.0);
    c.frame();
    assert!(live(&c) && c.graintable_live_on(&key("gt")));
    assert!(
        c.view().graintable_live(&key("gt")).is_empty(),
        "no peaks yet"
    );
    c.sink_mut().device_scopes.insert(id, bins(50, 50));
    c.frame();
    assert_eq!(c.view().graintable_live(&key("gt")).len(), 50);
    // The same write position: not read again, even though the frames behind it changed.
    c.sink_mut().device_scopes.insert(id, bins(30, 50));
    c.frame();
    assert_eq!(c.view().graintable_live(&key("gt")).len(), 50, "skipped");
    c.sink_mut().device_scopes.insert(id, bins(30, 80));
    c.frame();
    assert_eq!(c.view().graintable_live(&key("gt")).len(), 30);
    // At most one window of bins is read.
    c.sink_mut()
        .device_scopes
        .insert(id, bins(LIVE_BINS + 100, 500));
    c.frame();
    assert_eq!(c.view().graintable_live(&key("gt")).len(), LIVE_BINS);
    // Back to the sample: the tap is switched off again and keeps its last picture.
    set(&mut c, "gt", "slot_a.source", 0.0);
    c.frame();
    assert!(!live(&c) && !c.graintable_live_on(&key("gt")));
    assert_eq!(c.view().graintable_live(&key("gt")).len(), LIVE_BINS);
}

#[test]
fn the_pitch_sync_and_spectral_engines_read_the_live_input_too() {
    for engine in [3.0, 4.0] {
        let mut c = rack(false);
        set(&mut c, "gt", "slot_b.engine", engine);
        set(&mut c, "gt", "slot_b.source", 1.0);
        c.frame();
        assert!(live(&c), "engine {engine}");
    }
}

#[test]
fn a_panel_that_is_not_shown_does_not_keep_the_tap_on() {
    let mut c = rack(true);
    set(&mut c, "gt", "slot_a.source", 1.0);
    c.frame();
    assert!(live(&c), "shown");
    let id = c.device_id(&key("gt")).unwrap();
    c.sink_mut().device_scopes.insert(id, bins(20, 20));
    c.frame();
    assert_eq!(c.view().graintable_live(&key("gt")).len(), 20);
    // Minimised: the tap goes off and the device is told it is not observed.
    c.set_rack_window_shown(false);
    c.frame();
    assert!(!live(&c));
    assert!(c.sink().unobserved.contains(&id));
    c.sink_mut().device_scopes.insert(id, bins(25, 99));
    c.frame();
    assert_eq!(
        c.view().graintable_live(&key("gt")).len(),
        20,
        "nothing is read while it is hidden"
    );
    // Shown again: on again, and the first read is whatever the tap holds now.
    c.set_rack_window_shown(true);
    c.frame();
    assert!(live(&c));
    assert!(!c.sink().unobserved.contains(&id));
    assert_eq!(c.view().graintable_live(&key("gt")).len(), 25);
}

#[test]
fn a_new_engine_starts_the_tap_over() {
    let mut c = rack(false);
    set(&mut c, "gt", "slot_a.source", 1.0);
    c.frame();
    assert!(live(&c));
    c.rebuild_engine();
    c.frame();
    assert!(live(&c), "switched on again for the new engine's device");
}
