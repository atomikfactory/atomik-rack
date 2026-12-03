//! Tests of the organ's second manual and pedal bass: the split routes a key to the lower
//! drawbars, the pedal plays its 16' and 8' at their own volume, the percussion stays on the upper
//! manual, and with both points off the sound is bit for bit what it was whatever the new params say.

use super::*;
use crate::test_support::{SR, harness, off, on, sweep_params_min_max, tone_amplitude};
use atomik_testkit::harness::DeviceHarness;
use atomik_testkit::signal::{peak, rms};

const OUT: [&str; 2] = ["out_l", "out_r"];

fn hz(key: f64) -> f64 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}

fn organ() -> DeviceHarness {
    let mut h = harness(Box::new(Organ::new()));
    h.set_param("key.click", 0.0);
    h
}

/// The amplitude of `freq` in the last second of a render of `keys` held.
fn level(h: &mut DeviceHarness, keys: &[u8], freq: f64) -> f64 {
    for k in keys {
        h.push_note("notes_in", on(0, *k, 1.0));
    }
    let batches = (1.3 * SR / BATCH as f64).ceil() as usize;
    let out = h.render(batches, &OUT).remove(0);
    let n = SR as usize;
    tone_amplitude(&out[out.len() - n..], freq, out.len() - n)
}

fn set(h: &mut DeviceHarness, p: &[(&str, f32)]) {
    for (k, v) in p {
        h.set_param(k, *v);
    }
}

#[test]
fn the_new_params_are_pinned() {
    let keys: Vec<&str> = DESCRIPTOR.params.iter().map(|p| p.key).skip(21).collect();
    assert_eq!(
        keys,
        [
            "split.point",
            "lower.drawbar.16",
            "lower.drawbar.5_1_3",
            "lower.drawbar.8",
            "lower.drawbar.4",
            "lower.drawbar.2_2_3",
            "lower.drawbar.2",
            "lower.drawbar.1_3_5",
            "lower.drawbar.1_1_3",
            "lower.drawbar.1",
            "pedal.point",
            "pedal.16",
            "pedal.8",
            "pedal.level",
        ]
    );
    let d = |k: &str| DESCRIPTOR.param_by_key(k).unwrap();
    assert_eq!(d("split.point").default, 0.0);
    assert_eq!(d("pedal.point").default, 0.0);
    assert_eq!(LOWER_KEYS.map(|k| d(k).default), LOWER_DEFAULT);
    assert_eq!(DESCRIPTOR.validate(), Ok(()));
}

#[test]
fn with_both_points_off_the_lower_and_pedal_params_change_nothing() {
    let render = |lower: f32, pedal: f32| -> Vec<f32> {
        let mut h = organ();
        set(
            &mut h,
            &[
                ("lower.drawbar.8", lower),
                ("lower.drawbar.1", lower),
                ("pedal.16", pedal),
                ("pedal.8", pedal),
                ("pedal.level", -6.0),
                ("perc.mode", 1.0),
                ("scanner.type", 4.0),
            ],
        );
        h.push_note("notes_in", on(0, 40, 1.0));
        h.push_note("notes_in", on(3, 64, 1.0));
        h.push_note("notes_in", off(40, 40));
        h.render(60, &OUT).remove(0)
    };
    assert_eq!(render(0.0, 0.0), render(8.0, 8.0));
}

#[test]
fn a_key_below_the_split_plays_the_lower_drawbars() {
    // Upper: the 8' alone. Lower: the 4' alone. A key below the split sounds an octave above itself.
    let mut h = organ();
    set(
        &mut h,
        &[
            ("drawbar.16", 0.0),
            ("drawbar.5_1_3", 0.0),
            ("drawbar.8", 8.0),
            ("lower.drawbar.8", 0.0),
            ("lower.drawbar.4", 8.0),
            ("split.point", 60.0),
        ],
    );
    let key = 48.0;
    let at_4 = level(&mut h, &[48], hz(key + 12.0));
    let at_8 = {
        let mut h2 = organ();
        set(
            &mut h2,
            &[
                ("drawbar.16", 0.0),
                ("drawbar.5_1_3", 0.0),
                ("drawbar.8", 8.0),
                ("lower.drawbar.8", 0.0),
                ("lower.drawbar.4", 8.0),
                ("split.point", 60.0),
            ],
        );
        level(&mut h2, &[48], hz(key))
    };
    assert!(at_4 > 0.1, "{at_4}");
    assert!(
        at_8 < 0.01 * at_4,
        "the main 8' is not heard below the split: {at_8}"
    );
    // A key at or above the split plays the main drawbars.
    let mut h = organ();
    set(
        &mut h,
        &[
            ("drawbar.16", 0.0),
            ("drawbar.5_1_3", 0.0),
            ("drawbar.8", 8.0),
            ("lower.drawbar.8", 0.0),
            ("lower.drawbar.4", 8.0),
            ("split.point", 60.0),
        ],
    );
    let main = level(&mut h, &[60], hz(60.0));
    assert!(main > 0.1, "{main}");
}

#[test]
fn the_pedal_plays_a_16_and_an_8_at_its_own_level() {
    let setup = |sixteen: f32, eight: f32, db: f32| -> DeviceHarness {
        let mut h = organ();
        set(
            &mut h,
            &[
                ("drawbar.16", 0.0),
                ("drawbar.5_1_3", 0.0),
                ("drawbar.8", 0.0),
                ("pedal.point", 40.0),
                ("pedal.16", sixteen),
                ("pedal.8", eight),
                ("pedal.level", db),
            ],
        );
        h
    };
    let key = 36.0;
    // The 16' is an octave below the key, the 8' at the key.
    let a16 = level(&mut setup(8.0, 0.0, 0.0), &[36], hz(key - 12.0));
    let a8 = level(&mut setup(0.0, 8.0, 0.0), &[36], hz(key));
    assert!(a16 > 0.1 && a8 > 0.1, "{a16} {a8}");
    assert!(level(&mut setup(8.0, 0.0, 0.0), &[36], hz(key)) < 0.01 * a16);
    // The level is in decibels.
    let quiet = level(&mut setup(8.0, 0.0, -6.0), &[36], hz(key - 12.0));
    let ratio = 20.0 * (quiet / a16).log10();
    assert!((ratio + 6.0).abs() < 0.2, "{ratio} dB");
    // A key at the top of the pedal or above plays the manuals, not the pedal.
    let mut h = setup(8.0, 8.0, 0.0);
    set(&mut h, &[("drawbar.8", 8.0)]);
    let upper = level(&mut h, &[40], hz(40.0 - 12.0));
    assert!(upper < 0.01 * a16, "{upper}");
}

#[test]
fn the_pedal_wins_over_the_split_and_the_percussion_is_the_upper_manual_only() {
    let perc_level = |split: f32, pedal: f32, key: u8| -> f32 {
        let mut h = organ();
        set(
            &mut h,
            &[
                ("drawbar.16", 0.0),
                ("drawbar.5_1_3", 0.0),
                ("drawbar.8", 0.0),
                ("lower.drawbar.8", 0.0),
                ("lower.drawbar.4", 0.0),
                ("pedal.16", 0.0),
                ("perc.mode", 1.0),
                ("perc.decay", 1.0),
                ("split.point", split),
                ("pedal.point", pedal),
            ],
        );
        h.push_note("notes_in", on(0, key, 1.0));
        peak(&h.render(30, &OUT)[0])
    };
    // On the upper manual the percussion sounds, on the lower manual and the pedal it does not.
    assert!(perc_level(0.0, 0.0, 60) > 0.01);
    assert!(perc_level(70.0, 0.0, 60) < 1e-6, "lower manual");
    assert!(perc_level(70.0, 62.0, 60) < 1e-6, "pedal below the split");
}

#[test]
fn the_manuals_share_the_voices_and_are_finite_at_every_setting() {
    let mut h = organ();
    set(&mut h, &[("split.point", 60.0), ("pedal.point", 40.0)]);
    for k in 20..60u8 {
        h.push_note("notes_in", on((k - 20) as u16 % 60, k, 1.0));
    }
    let out = h.render(200, &OUT);
    assert!(out.iter().flatten().all(|s| s.is_finite() && s.abs() < 2.0));
    assert!(rms(&out[0]) > 0.001);
    sweep_params_min_max(&mut h, &DESCRIPTOR);
}
