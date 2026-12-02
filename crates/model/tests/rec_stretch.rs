//! The record stretch choice of an audio track: the values and the warp a new recording gets.

use atomik_core::{REC_STRETCH_MODES, REC_STRETCH_PARAM};
use atomik_model::{
    WARP_BPM_MAX, WARP_BPM_MIN, WarpMode, WarpSettings, rec_stretch_mode, recorded_warp,
};

#[test]
fn the_values_name_the_engines_in_the_order_of_the_choices() {
    assert_eq!(REC_STRETCH_PARAM, "rec_stretch");
    assert_eq!(REC_STRETCH_MODES, ["off", "beats", "tonal", "repitch"]);
    assert_eq!(rec_stretch_mode(0.0), None);
    assert_eq!(rec_stretch_mode(1.0), Some(WarpMode::Beats));
    assert_eq!(rec_stretch_mode(2.0), Some(WarpMode::Tonal));
    assert_eq!(rec_stretch_mode(3.0), Some(WarpMode::Repitch));
    // Each choice is a mode id the commands know.
    for (i, id) in REC_STRETCH_MODES.iter().enumerate().skip(1) {
        assert_eq!(rec_stretch_mode(i as f32), WarpMode::from_id(id));
    }
}

#[test]
fn a_value_that_is_not_a_choice_leaves_the_clip_as_recorded() {
    for v in [-1.0, 0.4, 3.6, 4.0, 99.0, f32::NAN, f32::INFINITY] {
        let expected = if v.round() as i32 == 0 || !v.is_finite() {
            None
        } else {
            rec_stretch_mode(v.round())
        };
        assert_eq!(rec_stretch_mode(v), expected, "{v}");
    }
    assert_eq!(rec_stretch_mode(f32::NAN), None);
    assert_eq!(rec_stretch_mode(4.0), None);
    assert_eq!(rec_stretch_mode(-1.0), None);
}

#[test]
fn a_recorded_clip_follows_the_tempo_from_the_tempo_it_was_recorded_at() {
    let w = recorded_warp(WarpMode::Tonal, 96.5);
    assert!(w.enabled);
    assert_eq!(w.mode, WarpMode::Tonal);
    assert_eq!(w.source_bpm, 96.5);
    // Everything else is the default: no transposition, no markers.
    assert_eq!(
        WarpSettings {
            enabled: false,
            mode: WarpMode::Beats,
            source_bpm: 120.0,
            ..w.clone()
        },
        WarpSettings::default()
    );
    // A tempo out of the range is brought into it.
    assert_eq!(recorded_warp(WarpMode::Beats, 1.0).source_bpm, WARP_BPM_MIN);
    assert_eq!(
        recorded_warp(WarpMode::Beats, 9999.0).source_bpm,
        WARP_BPM_MAX
    );
}
