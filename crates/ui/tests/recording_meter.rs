//! The Recording Meter window (UI half): rows for the armed tracks, the console's ballistics, the
//! clip latch and its click, the repaint rule, the tooltips and a display-list golden.
//! Regenerate the golden with
//! `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-ui --test recording_meter`.

mod support;

use atomik_ui::kurbo::{Point, Rect, Size};
use atomik_ui::{DisplayList, RecMeterInput, RecordingMeterView, Theme, UiEvent};
use std::path::PathBuf;
use support::*;

const UPDATE_ENV: &str = "ATOMIK_UPDATE_GOLDEN";

fn check(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os(UPDATE_ENV).is_some_and(|v| v == "1") {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {}; run with {UPDATE_ENV}=1", path.display()))
        .replace("\r\n", "\n");
    assert!(
        expected == actual,
        "{name} differs from golden (regenerate with {UPDATE_ENV}=1)"
    );
}

fn input(device: &str, name: &str, peaks: [f32; 2], stereo: bool) -> RecMeterInput {
    RecMeterInput {
        device: key(device),
        name: name.to_string(),
        peaks,
        stereo,
    }
}

fn view() -> RecordingMeterView {
    let mut v = RecordingMeterView::new(Theme::dark());
    v.handle(&UiEvent::Resize(Size::new(460.0, 220.0)));
    v
}

fn paint(v: &mut RecordingMeterView) -> DisplayList {
    let mut dl = DisplayList::new();
    v.paint(&mut dl);
    dl
}

fn click(v: &mut RecordingMeterView, p: Point) {
    v.handle(&down(p));
    v.handle(&up(p));
}

#[test]
fn with_no_armed_track_the_window_says_so() {
    let mut v = view();
    v.feed(&[], 0.0);
    assert!(v.rows().is_empty());
    let dl = paint(&mut v);
    assert!(
        dl.texts().contains(&"No track is armed"),
        "{:?}",
        dl.texts()
    );
    assert!(v.lamp_center(0).is_none());
    assert!(v.help_at(Point::new(30.0, 30.0)).is_none());
}

#[test]
fn every_armed_track_has_a_row_with_the_names_the_bars_and_the_readout() {
    let mut v = view();
    v.feed(
        &[
            input("guitar", "Guitar", [0.5, 0.25], true),
            input("vocal", "Vocal", [0.1, 0.0], false),
        ],
        0.0,
    );
    let rows = v.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].device, key("guitar"));
    assert!(rows[0].stereo && !rows[1].stereo);
    // 0.5 is -6 dB, 0.25 is -12 dB (instant attack); the mono row reads its left peak only.
    assert!((rows[0].level_db[0] + 6.0).abs() < 0.1, "{:?}", rows[0]);
    assert!((rows[0].level_db[1] + 12.0).abs() < 0.1, "{:?}", rows[0]);
    assert!((rows[1].level_db[0] + 20.0).abs() < 0.1, "{:?}", rows[1]);
    assert_eq!(rows[0].readout, "-6.0");
    let dl = paint(&mut v);
    for text in ["Guitar", "Vocal", "-6.0 dB", "-20.0 dB"] {
        assert!(dl.texts().contains(&text), "{text}: {:?}", dl.texts());
    }
    // The rows do not overlap, and the mono row has one bar where the stereo row has two.
    assert!(v.row_rect(0).y1 <= v.row_rect(1).y0);
    assert!(v.bar_center(0).unwrap().y < v.bar_center(1).unwrap().y);
}

#[test]
fn the_bars_fall_at_the_console_rate_and_the_hold_stays_then_goes() {
    let mut v = view();
    v.feed(&[input("a", "A", [1.0, 1.0], true)], 0.0);
    let level = v.rows()[0].level_db[0];
    assert!(level.abs() < 0.1);
    // A second of silence: the bar has fallen, the hold tick has not yet.
    v.feed(&[input("a", "A", [0.0, 0.0], true)], 0.2);
    v.feed(&[input("a", "A", [0.0, 0.0], true)], 0.4);
    v.feed(&[input("a", "A", [0.0, 0.0], true)], 0.6);
    let row = &v.rows()[0];
    assert!(row.level_db[0] < level - 3.0, "{row:?}");
    assert!(row.hold_db > -1.0, "the hold tick stays: {row:?}");
    // Long after the hold time the tick has fallen too.
    for k in 1..=40 {
        v.feed(
            &[input("a", "A", [0.0, 0.0], true)],
            0.6 + 0.2 * f64::from(k),
        );
    }
    let row = &v.rows()[0];
    assert!(row.hold_db < -20.0, "{row:?}");
    assert!(row.readout.starts_with('-'));
}

#[test]
fn a_peak_at_zero_dbfs_lights_the_lamp_until_the_row_is_clicked() {
    let mut v = view();
    v.feed(&[input("a", "A", [0.2, 0.2], true)], 0.0);
    assert!(!v.rows()[0].latched);
    v.feed(&[input("a", "A", [1.2, 0.2], true)], 0.1);
    assert!(v.rows()[0].latched);
    // It stays lit when the signal is gone, and a track that is disarmed loses it.
    v.feed(&[input("a", "A", [0.0, 0.0], true)], 0.5);
    assert!(v.rows()[0].latched);
    let lit = paint(&mut v).to_json();
    // A click on the row clears the lamp and the hold, and reports the track once.
    let p = v.lamp_center(0).unwrap();
    click(&mut v, p);
    assert!(!v.rows()[0].latched);
    assert_eq!(v.take_clears(), vec![key("a")]);
    assert!(v.take_clears().is_empty());
    assert_ne!(paint(&mut v).to_json(), lit);
    // The track's header clears its own latch the same way, without an echo.
    v.feed(&[input("a", "A", [1.5, 0.0], true)], 0.6);
    assert!(v.rows()[0].latched);
    v.clear_latch(&key("a"));
    assert!(!v.rows()[0].latched && v.take_clears().is_empty());
    v.feed(&[input("a", "A", [1.5, 0.0], true)], 0.7);
    v.feed(&[], 0.8);
    v.feed(&[input("a", "A", [0.0, 0.0], true)], 0.9);
    assert!(!v.rows()[0].latched, "a disarmed track loses its latch");
}

#[test]
fn a_quiet_window_does_not_ask_for_a_frame() {
    let mut v = view();
    v.feed(&[input("a", "A", [0.0, 0.0], true)], 0.0);
    let _ = paint(&mut v);
    assert!(!v.needs_repaint());
    v.feed(&[input("a", "A", [0.0, 0.0], true)], 0.1);
    assert!(!v.needs_repaint(), "the same picture needs no repaint");
    v.feed(&[input("a", "A", [0.5, 0.5], true)], 0.2);
    assert!(v.needs_repaint(), "a level change does");
    let _ = paint(&mut v);
    v.feed(&[], 0.3);
    assert!(v.needs_repaint(), "a track that left does");
}

#[test]
fn the_row_and_the_lamp_explain_themselves() {
    let mut v = view();
    v.feed(&[input("a", "A", [0.2, 0.2], true)], 0.0);
    let row = v.help_at(v.bar_center(0).unwrap()).unwrap();
    assert!(row.text.contains("armed track"), "{}", row.text);
    assert_eq!(row.id.as_deref(), Some("modal.recording_meter.row"));
    let lamp = v.help_at(v.lamp_center(0).unwrap()).unwrap();
    assert!(lamp.text.starts_with("Clip lamp"), "{}", lamp.text);
    assert_eq!(lamp.id.as_deref(), Some("modal.recording_meter.lamp"));
}

#[test]
fn a_resize_and_a_scale_change_move_the_rows() {
    let mut v = view();
    v.feed(&[input("a", "A", [0.2, 0.2], true)], 0.0);
    let before = v.row_rect(0);
    v.handle(&UiEvent::Resize(Size::new(800.0, 300.0)));
    let after = v.row_rect(0);
    assert!(after.width() > before.width());
    assert_eq!(v.bounds(), Rect::new(0.0, 0.0, 800.0, 300.0));
    v.handle(&UiEvent::ScaleChanged(2.0));
    assert!(v.needs_repaint());
}

#[test]
fn the_window_matches_golden() {
    let mut v = view();
    v.feed(
        &[
            input("guitar", "Guitar", [0.5, 0.25], true),
            input("vocal", "Vocal", [1.2, 0.0], false),
        ],
        0.0,
    );
    // The lamp of the second row is lit; the bars have the instant attack of the first frame.
    check("recording_meter_1x.json", &paint(&mut v).to_json());
}
