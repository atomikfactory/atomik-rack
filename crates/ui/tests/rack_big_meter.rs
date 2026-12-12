//! The Big Meter overlay of the rack view: shown from the View switch, fed by the per-socket
//! peaks the app sets, moved by the frame clock, with its pair, mode, hold and clip buttons.
//! The golden regenerates with `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-ui --test
//! rack_big_meter`.

mod support;

use atomik_ui::big_meter::{BigHit, HoldMode, Layout, MeterMode, pairs};
use atomik_ui::{RackView, UiAction};
use support::starter::*;
use support::*;

fn setup() -> (atomik_model::Document, atomik_device_sdk::Registry) {
    let reg = registry();
    (starter(), reg)
}

fn press(
    v: &mut RackView,
    doc: &atomik_model::RackDoc,
    reg: &atomik_device_sdk::Registry,
    p: atomik_ui::kurbo::Point,
) -> Vec<UiAction> {
    let a = v.handle(&down(p), doc, reg);
    let _ = v.handle(&up(p), doc, reg);
    a
}

/// Ticks the view `frames` times at 60 Hz from `start`, feeding `peaks` each frame.
fn feed(v: &mut RackView, peaks: &[f32], start: f64, frames: usize) -> f64 {
    let mut t = start;
    for _ in 0..frames {
        v.set_io_peaks(peaks);
        t += 1.0 / 60.0;
        v.tick(t);
    }
    t
}

#[test]
fn the_overlay_is_off_until_switched_on_and_leaves_the_rack_alone() {
    let (d, reg) = setup();
    let doc = d.doc();
    let mut v = view(doc, &reg);
    assert!(!v.big_meter_visible() && v.big_meter_rect().is_none());
    let off = paint_json(&mut v, doc, &reg);
    v.set_big_meter_visible(true);
    assert!(v.big_meter_rect().is_some());
    let on = paint_json(&mut v, doc, &reg);
    assert_ne!(on, off);
    check_golden("rack_big_meter_1x.json", &on);
    v.set_big_meter_visible(false);
    assert_eq!(paint_json(&mut v, doc, &reg), off);
}

#[test]
fn the_peaks_of_the_shown_pair_move_the_levels_with_the_frame_clock() {
    let (d, reg) = setup();
    let doc = d.doc();
    let mut v = view(doc, &reg);
    v.set_big_meter_visible(true);
    let n = v.io_socket_count();
    assert!(n >= 4, "the starter has two inputs and two outputs: {n}");
    // The main output (output pair 1-2, after the two inputs) is shown first, so the meter moves
    // with what plays. Left at -6 dBFS, right silent.
    assert_eq!(v.big_pair_index(), 1);
    assert!(!v.big_meter().chosen);
    let mut peaks = vec![0.0; n];
    peaks[2] = 0.5;
    let t = feed(&mut v, &peaks, 0.0, 120);
    let m = v.big_meter();
    assert_eq!(m.mode, MeterMode::Vu);
    assert!((m.channels[0].db + 6.0).abs() < 0.3, "{}", m.channels[0].db);
    assert!(m.channels[1].db < -50.0);
    // A hot peak on the other pair does not touch this one.
    let mut other = vec![0.0; n];
    other[0] = 1.5;
    other[1] = 1.5;
    feed(&mut v, &other, t, 10);
    assert!(!v.big_meter().channels[0].clip);
}

#[test]
fn the_buttons_change_the_pair_the_mode_the_hold_and_the_reference() {
    let (d, reg) = setup();
    let doc = d.doc();
    let mut v = view(doc, &reg);
    v.set_big_meter_visible(true);
    let origin = v.big_meter_rect().unwrap().origin();
    let l = Layout::at(origin);
    let (i, o) = (
        usize::from(doc.input_channels),
        usize::from(doc.output_channels),
    );
    let count = pairs(i, o).len();
    // It starts on the first output pair.
    let start = i.div_ceil(2);
    assert_eq!(v.big_pair_index(), start);
    press(&mut v, doc, &reg, l.next().center());
    assert_eq!(v.big_meter().pair, (start + 1) % count, "wraps around");
    assert!(v.big_meter().chosen);
    press(&mut v, doc, &reg, l.prev().center());
    assert_eq!(v.big_meter().pair, start);
    press(&mut v, doc, &reg, l.prev().center());
    assert_eq!(v.big_meter().pair, (start + count - 1) % count);
    press(&mut v, doc, &reg, l.mode(MeterMode::Ppm).center());
    assert_eq!(v.big_meter().mode, MeterMode::Ppm);
    press(&mut v, doc, &reg, l.hold(HoldMode::Infinite).center());
    assert_eq!(v.big_meter().hold, HoldMode::Infinite);
    // The reference buttons only exist on the VU scale.
    let before = v.big_meter().vu_reference_db;
    press(&mut v, doc, &reg, l.reference_up().center());
    assert_eq!(
        v.big_meter().vu_reference_db,
        before,
        "PPM has no reference"
    );
    press(&mut v, doc, &reg, l.mode(MeterMode::Vu).center());
    press(&mut v, doc, &reg, l.reference_up().center());
    assert_eq!(v.big_meter().vu_reference_db, before + 1.0);
    press(&mut v, doc, &reg, l.reference_down().center());
    press(&mut v, doc, &reg, l.reference_down().center());
    assert_eq!(v.big_meter().vu_reference_db, before - 1.0);
}

#[test]
fn a_clip_lamp_latches_and_a_press_on_it_resets_it() {
    let (d, reg) = setup();
    let doc = d.doc();
    let mut v = view(doc, &reg);
    v.set_big_meter_visible(true);
    let n = v.io_socket_count();
    let mut peaks = vec![0.0; n];
    peaks[2] = 1.2;
    peaks[3] = 1.2;
    let t = feed(&mut v, &peaks, 0.0, 3);
    feed(&mut v, &vec![0.0; n], t, 30);
    assert!(v.big_meter().channels[0].clip && v.big_meter().channels[1].clip);
    let l = Layout::at(v.big_meter_rect().unwrap().origin());
    press(&mut v, doc, &reg, l.clip(1).center());
    assert!(v.big_meter().channels[0].clip && !v.big_meter().channels[1].clip);
}

#[test]
fn a_press_on_the_overlay_never_reaches_the_rack_and_a_hidden_one_takes_none() {
    let (d, reg) = setup();
    let doc = d.doc();
    let mut v = view(doc, &reg);
    v.set_big_meter_visible(true);
    let rect = v.big_meter_rect().unwrap();
    let probe = atomik_ui::kurbo::Point::new(rect.x0 + 3.0, rect.y0 + 3.0);
    assert_eq!(v.big_meter().hit(rect.origin(), probe), Some(BigHit::Body));
    assert!(press(&mut v, doc, &reg, probe).is_empty());
    v.set_big_meter_visible(false);
    assert_eq!(v.big_meter_rect(), None);
}

#[test]
fn a_hidden_overlay_costs_the_feed_nothing_and_a_new_pair_starts_clean() {
    let (d, reg) = setup();
    let doc = d.doc();
    let mut v = view(doc, &reg);
    let n = v.io_socket_count();
    let mut peaks = vec![0.0; n];
    peaks[2] = 0.9;
    feed(&mut v, &peaks, 0.0, 30);
    assert_eq!(v.big_meter().channels[0].db, -60.0, "hidden: not fed");
    v.set_big_meter_visible(true);
    let t = feed(&mut v, &peaks, 1.0, 120);
    assert!(v.big_meter().channels[0].db > -3.0);
    let l = Layout::at(v.big_meter_rect().unwrap().origin());
    press(&mut v, doc, &reg, l.next().center());
    assert_eq!(v.big_meter().channels[0].db, -60.0);
    let _ = t;
}

#[test]
fn a_kept_pair_is_shown_when_the_interface_has_it_and_the_first_output_pair_when_not() {
    let (d, reg) = setup();
    let doc = d.doc();
    let mut v = view(doc, &reg);
    let (i, o) = (
        usize::from(doc.input_channels),
        usize::from(doc.output_channels),
    );
    let first_out = i.div_ceil(2);
    // Nothing kept: the first output pair, and nothing to keep until the user picks one.
    assert_eq!(v.big_pair_index(), first_out);
    assert_eq!(v.big_pair_key(), None);
    // The keys of this interface restore their pair, whichever place it has in the list.
    let key = pairs(i, o)
        .iter()
        .enumerate()
        .map(|(k, _)| atomik_ui::big_meter::pair_key(i, o, k).unwrap())
        .last()
        .unwrap();
    v.set_big_meter_pair(Some(key.clone()));
    assert_eq!(v.big_pair_index(), pairs(i, o).len() - 1);
    assert_eq!(v.big_pair_key(), Some(key));
    // A key of an interface with more channels falls back, and is kept for when it is back.
    v.set_big_meter_pair(Some("out_63".into()));
    assert_eq!(v.big_pair_index(), first_out);
    assert_eq!(v.big_pair_key().as_deref(), Some("out_63"));
    // Picking a pair replaces it by that pair's key.
    v.set_big_meter_visible(true);
    let l = Layout::at(v.big_meter_rect().unwrap().origin());
    press(&mut v, doc, &reg, l.next().center());
    let shown = v.big_pair_index();
    assert_eq!(
        v.big_pair_key(),
        atomik_ui::big_meter::pair_key(i, o, shown)
    );
}

#[test]
fn every_control_of_the_overlay_has_help_with_an_id_and_the_bare_panel_has_none() {
    let (d, reg) = setup();
    let mut v = view(d.doc(), &reg);
    v.set_big_meter_visible(true);
    let l = Layout::at(v.big_meter_rect().unwrap().origin());
    let spots = [
        (l.prev().center(), "rack.big_meter.pair"),
        (l.next().center(), "rack.big_meter.pair"),
        (l.label().center(), "rack.big_meter.pair"),
        (l.mode(MeterMode::Ppm).center(), "rack.big_meter.mode"),
        (l.hold(HoldMode::Infinite).center(), "rack.big_meter.hold"),
        (l.reference_up().center(), "rack.big_meter.reference"),
        (l.reference_down().center(), "rack.big_meter.reference"),
        (l.clip(0).center(), "rack.big_meter.clip"),
        (l.bar(1).center(), "rack.big_meter.bar"),
        (l.detach().center(), "rack.big_meter.detach"),
        (l.close().center(), "rack.big_meter.close"),
    ];
    for (at, id) in spots {
        let help = v.help_at(at).unwrap_or_else(|| panic!("no help for {id}"));
        assert_eq!(help.id.as_deref(), Some(id));
        assert!(help.rect.contains(at), "{id}");
    }
    // The Big Meter window shows the same meter at its own origin and answers the same.
    let origin = atomik_ui::kurbo::Point::new(8.0, 8.0);
    let local = Layout::at(origin);
    let in_window = v
        .big_meter_help_at_origin(origin, local.detach().center())
        .unwrap();
    assert_eq!(in_window.id.as_deref(), Some("rack.big_meter.detach"));
    // The detach and close buttons name their commands (the tooltip adds the shortcut).
    let detach = v.help_at(l.detach().center()).unwrap();
    assert_eq!(detach.command, Some("view.detach_big_meter"));
    let close = v.help_at(l.close().center()).unwrap();
    assert_eq!(close.command, Some("view.toggle_big_meter"));
    // The panel between the controls says nothing.
    let bare = atomik_ui::kurbo::Point::new(
        l.panel().x0 + 140.0 * atomik_ui::big_meter::SCALE,
        l.panel().y0 + 66.0 * atomik_ui::big_meter::SCALE,
    );
    assert!(v.help_at(bare).is_none());
}
