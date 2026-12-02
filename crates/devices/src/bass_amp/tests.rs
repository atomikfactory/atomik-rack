//! Bass amp tests, all through `DeviceHarness` (every `process` is allocation-guarded).
#![allow(clippy::float_cmp)]

use super::*;
use crate::test_support::{
    IdleRun, assert_keys, harness, run_signal, sine, sine_gain_db, skip_matches_process,
    sweep_params_min_max, tone_amplitude,
};
use atomik_testkit::harness::DeviceHarness;

fn amp() -> DeviceHarness {
    harness(Box::new(BassAmp::new()))
}

/// Settings that leave the signal alone apart from the tone filters: a gentle curve, no
/// compression, no cabinet.
fn open() -> DeviceHarness {
    let mut h = amp();
    h.set_param("character", 0.0);
    h.set_param("drive", 0.0);
    h.set_param("compression", 0.0);
    h.set_param("cabinet", 0.0);
    h
}

fn gain(h: &mut DeviceHarness, hz: f64) -> f64 {
    sine_gain_db(h, &["in_l", "in_r"], "out_l", hz, 0.02, 0.2)
}

#[test]
fn descriptor_validates() {
    assert_keys(
        &DESCRIPTOR,
        &[
            "pre_gain",
            "character",
            "drive",
            "bass",
            "mid",
            "mid_freq",
            "treble",
            "compression",
            "cabinet",
            "blend",
            "output",
            "bypass",
        ],
        &["in_l", "in_r", "out_l", "out_r"],
    );
}

#[test]
fn a_blend_of_zero_is_the_pre_gained_input_bit_for_bit() {
    let mut h = amp();
    h.set_param("pre_gain", 6.0);
    h.set_param("drive", 1.0);
    h.set_param("blend", 0.0);
    h.set_param("bass", 9.0);
    let signal = sine(110.0, 0.3);
    let y = run_signal(&mut h, &["in_l", "in_r"], &signal, 80, &["out_l"]);
    let g = lin(6.0);
    for (n, v) in y[0].iter().enumerate() {
        assert_eq!(v.to_bits(), (signal(n) * g).to_bits(), "sample {n}");
    }
}

#[test]
fn the_three_bands_move_their_own_part_of_the_spectrum() {
    let mut flat = open();
    let base = [
        gain(&mut flat, 40.0),
        gain(&mut flat, 650.0),
        gain(&mut flat, 10_000.0),
    ];
    // The curve is smoothed by its anti-aliasing (a half-sample average) and the offset filter
    // sits at 30 Hz, so a flat tone is not exactly 0 dB at the ends of the spectrum.
    assert!(base.iter().all(|g| g.abs() < 2.5), "flat tone: {base:?}");
    let mut h = open();
    h.set_param("bass", 12.0);
    let boost = gain(&mut h, 40.0) - base[0];
    assert!((boost - 11.6).abs() < 1.0, "bass boost {boost}");
    assert!(
        (gain(&mut h, 10_000.0) - base[2]).abs() < 0.3,
        "the bass leaves the highs"
    );
    let mut h = open();
    h.set_param("mid", 12.0);
    let boost = gain(&mut h, 650.0) - base[1];
    assert!(
        (boost - 12.0).abs() < 0.5,
        "mid boost at its centre {boost}"
    );
    assert!(
        (gain(&mut h, 40.0) - base[0]).abs() < 1.5,
        "the mid leaves the lows"
    );
    let mut h = open();
    h.set_param("treble", -12.0);
    let cut = gain(&mut h, 10_000.0) - base[2];
    assert!(cut < -10.0, "treble cut {cut}");
}

#[test]
fn the_mid_sweep_moves_the_centre() {
    let mut h = open();
    h.set_param("mid", 12.0);
    h.set_param("mid_freq", 1_500.0);
    let at_centre = gain(&mut h, 1_500.0);
    let below = gain(&mut h, 300.0);
    assert!((at_centre - 12.0).abs() < 0.6, "{at_centre}");
    assert!(below < 3.0, "{below}");
}

#[test]
fn the_cabinet_rolls_off_the_top_and_the_switch_takes_it_out() {
    let mut on = open();
    on.set_param("cabinet", 1.0);
    let mut off = open();
    let cab = gain(&mut on, 10_000.0);
    assert!(cab < -8.0, "cabinet at 10 kHz {cab}");
    assert!(gain(&mut off, 10_000.0) > cab + 6.0);
    assert!(gain(&mut on, 20.0) < -6.0, "and the very lows");
}

#[test]
fn the_character_adds_harmonics_that_grow_with_the_drive() {
    let h2 = |character: f32, drive: f32| {
        let mut h = amp();
        h.set_param("character", character);
        h.set_param("drive", drive);
        h.set_param("compression", 0.0);
        h.set_param("cabinet", 0.0);
        let y = run_signal(&mut h, &["in_l", "in_r"], sine(100.0, 0.5), 400, &["out_l"]);
        let start = 200 * BATCH;
        let w = &y[0][start..start + 12_000];
        let f = tone_amplitude(w, 100.0, start);
        (
            tone_amplitude(w, 200.0, start) / f,
            tone_amplitude(w, 300.0, start) / f,
        )
    };
    let (even_lo, odd_lo) = h2(1.0, 0.2);
    let (_, odd_hi) = h2(1.0, 1.0);
    assert!(odd_hi > odd_lo * 1.5, "{odd_lo} -> {odd_hi}");
    let (even_mid, _) = h2(1.0, 0.3);
    assert!(
        even_mid > 0.02,
        "the tube curve makes even harmonics: {even_mid}"
    );
    assert!(even_lo > 0.02, "{even_lo}");
    let (_, fuzz_odd) = h2(2.0, 1.0);
    assert!(fuzz_odd > 0.1, "{fuzz_odd}");
}
#[test]
fn the_compressor_narrows_the_gap_between_loud_and_quiet() {
    let level = |comp: f32, amp_in: f64| {
        let mut h = open();
        h.set_param("compression", comp);
        let y = run_signal(
            &mut h,
            &["in_l", "in_r"],
            sine(200.0, amp_in),
            400,
            &["out_l"],
        );
        let start = 200 * BATCH;
        tone_amplitude(&y[0][start..start + 12_000], 200.0, start)
    };
    let off = level(0.0, 0.8) / level(0.0, 0.05);
    let on = level(1.0, 0.8) / level(1.0, 0.05);
    assert!(on < off * 0.6, "ratio of loud to quiet {off} -> {on}");
}

#[test]
fn the_output_is_bounded_and_finite_for_loud_noise_and_every_setting() {
    let mut h = amp();
    for (k, v) in [
        ("pre_gain", 24.0),
        ("character", 2.0),
        ("drive", 1.0),
        ("bass", 12.0),
        ("mid", 12.0),
        ("treble", 12.0),
        ("compression", 1.0),
        ("output", 12.0),
    ] {
        h.set_param(k, v);
    }
    let y = run_signal(
        &mut h,
        &["in_l", "in_r"],
        |n| {
            let state = (n as u32).wrapping_mul(2_654_435_761).rotate_left(7) ^ 0x9e37_79b9;
            ((state >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 8.0
        },
        200,
        &["out_l", "out_r"],
    );
    for ch in &y {
        assert!(ch.iter().all(|v| v.is_finite() && v.abs() < 400.0));
    }
}

#[test]
fn two_runs_give_the_same_bits() {
    let run = || {
        let mut h = amp();
        h.set_param("compression", 0.7);
        run_signal(
            &mut h,
            &["in_l", "in_r"],
            sine(97.0, 0.6),
            100,
            &["out_l", "out_r"],
        )
    };
    let (a, b) = (run(), run());
    for c in 0..2 {
        assert!(
            a[c].iter()
                .zip(&b[c])
                .all(|(x, y)| x.to_bits() == y.to_bits())
        );
    }
}

#[test]
fn every_param_at_its_ends_keeps_the_output_finite() {
    let mut h = amp();
    sweep_params_min_max(&mut h, &DESCRIPTOR);
}

#[test]
fn skipping_it_in_silence_changes_no_bit() {
    let make = || {
        let mut h = amp();
        h.set_param("compression", 0.6);
        h.set_param("drive", 0.8);
        h
    };
    let skipped = skip_matches_process(
        &make,
        &IdleRun {
            ins: &["in_l", "in_r"],
            outs: &["out_l", "out_r"],
            batches: 9_000,
            sound: &|n| n < 40 || (4_000..4_020).contains(&n),
            edit: &|n, h| {
                if n == 1_000 {
                    h.set_param("bass", 5.0);
                    true
                } else {
                    false
                }
            },
        },
    );
    assert!(skipped > 2_000, "skipped {skipped}");
}
