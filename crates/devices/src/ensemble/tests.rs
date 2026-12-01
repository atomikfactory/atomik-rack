//! Ensemble tests, all through `DeviceHarness` (every `process` is allocation-guarded).
#![allow(clippy::float_cmp, clippy::needless_range_loop)]

use super::*;
use crate::test_support::{
    IdleRun, assert_keys, harness, run_signal, sine, skip_matches_process, sweep_params_min_max,
    tone_amplitude,
};
use atomik_testkit::harness::DeviceHarness;

const IN: [&str; 2] = ["in_l", "in_r"];
const OUT: [&str; 2] = ["out_l", "out_r"];

fn ensemble() -> DeviceHarness {
    harness(Box::new(Ensemble::new()))
}

/// Deterministic noise in -0.5..0.5.
fn noise(n: usize) -> f32 {
    let s = (n as u32).wrapping_mul(2_654_435_761).rotate_left(11) ^ 0x68e3_1da4;
    (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
}

fn rms(y: &[f32]) -> f64 {
    (y.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / y.len() as f64).sqrt()
}

/// How much the amplitude of a steady tone moves: the spread of its level in windows of 480
/// samples, relative to the mean.
fn level_swing(h: &mut DeviceHarness) -> f64 {
    let y = run_signal(h, &IN, sine(1_000.0, 0.4), 750, &["out_l"]);
    let levels: Vec<f64> = y[0][24_000..]
        .chunks(480)
        .map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs())) as f64)
        .collect();
    let mean = levels.iter().sum::<f64>() / levels.len() as f64;
    let (lo, hi) = levels
        .iter()
        .fold((f64::MAX, 0.0f64), |(l, h), v| (l.min(*v), h.max(*v)));
    (hi - lo) / mean
}

#[test]
fn descriptor_validates() {
    assert_keys(
        &DESCRIPTOR,
        &[
            "voices",
            "rate",
            "depth",
            "delay",
            "spread",
            "shape",
            "skew",
            "detune",
            "tone",
            "mix",
            "depth_cv_trim",
            "bypass",
        ],
        &["in_l", "in_r", "depth_cv_in", "out_l", "out_r"],
    );
}

#[test]
fn a_mix_of_zero_is_the_dry_input_bit_for_bit() {
    let mut h = ensemble();
    h.set_param("mix", 0.0);
    let y = run_signal(&mut h, &IN, noise, 50, &["out_l", "out_r"]);
    for n in 0..50 * BATCH {
        assert_eq!(y[0][n].to_bits(), noise(n).to_bits());
        assert_eq!(y[1][n].to_bits(), noise(n).to_bits());
    }
}

#[test]
fn one_voice_without_depth_is_the_input_delayed_by_the_centre() {
    let mut h = ensemble();
    h.set_param("voices", 1.0);
    h.set_param("depth", 0.0);
    h.set_param("delay", 10.0);
    h.set_param("tone", 20_000.0);
    h.set_param("mix", 1.0);
    let y = run_signal(&mut h, &IN, noise, 40, &["out_l", "out_r"]);
    let d = 480;
    let g = std::f32::consts::FRAC_1_SQRT_2;
    for n in d + 4..40 * BATCH {
        let want = noise(n - d) * g;
        assert!((y[0][n] - want).abs() < 1e-4, "{n}: {} vs {want}", y[0][n]);
        assert!((y[1][n] - want).abs() < 1e-4);
    }
}

#[test]
fn the_voices_make_the_level_of_a_steady_tone_move() {
    let mut still = ensemble();
    still.set_param("depth", 0.0);
    let mut moving = ensemble();
    moving.set_param("depth", 1.0);
    moving.set_param("rate", 2.0);
    let (a, b) = (level_swing(&mut still), level_swing(&mut moving));
    assert!(a < 0.05, "{a}");
    assert!(b > 0.2, "{b}");
}

#[test]
fn the_cv_adds_to_the_depth() {
    let mut a = ensemble();
    a.set_param("depth", 0.0);
    *a.input_mut("depth_cv_in") = [1.0; BATCH];
    let mut b = ensemble();
    b.set_param("depth", 0.0);
    b.set_param("rate", 2.0);
    a.set_param("rate", 2.0);
    assert!(level_swing(&mut a) > 0.2);
    assert!(level_swing(&mut b) < 0.05);
}

#[test]
fn spread_decides_how_far_apart_the_channels_are() {
    let apart = |spread: f32| {
        let mut h = ensemble();
        h.set_param("mix", 1.0);
        h.set_param("spread", spread);
        h.set_param("voices", 4.0);
        let y = run_signal(&mut h, &IN, noise, 200, &OUT);
        let d: Vec<f32> = y[0].iter().zip(&y[1]).map(|(l, r)| l - r).collect();
        rms(&d[6_400..]) / rms(&y[0][6_400..])
    };
    assert!(apart(0.0) < 1e-4, "{}", apart(0.0));
    assert!(apart(1.0) > 0.3, "{}", apart(1.0));
}

#[test]
fn the_voice_count_keeps_the_level() {
    let level = |voices: f32| {
        let mut h = ensemble();
        h.set_param("mix", 1.0);
        h.set_param("voices", voices);
        h.set_param("spread", 0.0);
        h.set_param("depth", 0.0);
        let y = run_signal(&mut h, &IN, noise, 300, &["out_l"]);
        rms(&y[0][12_800..])
    };
    // Eight voices with no depth are all at the same delay: a coherent sum of eight.
    // With depth, the taps differ and add up as noise does.
    let mut one = ensemble();
    one.set_param("mix", 1.0);
    one.set_param("voices", 1.0);
    one.set_param("depth", 1.0);
    let mut eight = ensemble();
    eight.set_param("mix", 1.0);
    eight.set_param("voices", 8.0);
    eight.set_param("depth", 1.0);
    eight.set_param("spread", 0.0);
    one.set_param("spread", 0.0);
    let a = rms(&run_signal(&mut one, &IN, noise, 300, &["out_l"])[0][12_800..]);
    let b = rms(&run_signal(&mut eight, &IN, noise, 300, &["out_l"])[0][12_800..]);
    assert!((b / a - 1.0).abs() < 0.3, "{a} vs {b}");
    assert!(level(1.0) > 0.0);
}

#[test]
fn the_tone_darkens_the_wet_signal() {
    let high = |tone: f32| {
        let mut h = ensemble();
        h.set_param("mix", 1.0);
        h.set_param("voices", 1.0);
        h.set_param("depth", 0.0);
        h.set_param("tone", tone);
        let y = run_signal(&mut h, &IN, sine(8_000.0, 0.4), 400, &["out_l"]);
        tone_amplitude(&y[0][12_000..21_600], 8_000.0, 12_000)
    };
    assert!(high(1_000.0) < high(20_000.0) * 0.2);
}

#[test]
fn the_curve_runs_from_a_sine_to_a_triangle_and_the_skew_bends_it() {
    for p in [0.0, 0.1, 0.25, 0.5, 0.75, 0.9] {
        let sin = sin_cycles(p);
        assert!((curve(p, 0.0, 0.0) - sin).abs() < 1e-12);
        assert!((curve(p, 1.0, 0.0) - triangle(p)).abs() < 1e-12);
    }
    assert!((triangle(0.25) - 1.0).abs() < 1e-12 && (triangle(0.75) + 1.0).abs() < 1e-12);
    // The skewed phase is still increasing, so the curve passes through every value.
    for skew in [-1.0, 1.0] {
        let mut last = f64::MIN;
        for i in 0..=1_000 {
            let p = i as f64 / 1_000.0;
            let bent = p - 0.15 * skew * sin_cycles(p);
            assert!(bent > last);
            last = bent;
        }
    }
    assert!((curve(0.1, 0.0, 1.0) - curve(0.1, 0.0, 0.0)).abs() > 0.05);
}

#[test]
fn the_output_is_bounded_and_the_same_every_time() {
    let run = || {
        let mut h = ensemble();
        for (k, v) in [
            ("voices", 8.0),
            ("depth", 1.0),
            ("rate", 10.0),
            ("skew", 1.0),
            ("mix", 1.0),
        ] {
            h.set_param(k, v);
        }
        run_signal(&mut h, &IN, |n| noise(n) * 8.0, 300, &OUT)
    };
    let (a, b) = (run(), run());
    for c in 0..2 {
        assert!(
            a[c].iter()
                .zip(&b[c])
                .all(|(x, y)| x.to_bits() == y.to_bits())
        );
        assert!(a[c].iter().all(|v| v.is_finite() && v.abs() < 16.0));
    }
}

#[test]
fn every_param_at_its_ends_keeps_the_output_finite() {
    let mut h = ensemble();
    sweep_params_min_max(&mut h, &DESCRIPTOR);
}

#[test]
fn skipping_it_in_silence_changes_no_bit() {
    let make = || {
        let mut h = ensemble();
        h.set_param("rate", 3.0);
        h.set_param("tone", 6_000.0);
        h
    };
    let skipped = skip_matches_process(
        &make,
        &IdleRun {
            ins: &IN,
            outs: &OUT,
            batches: 3_000,
            sound: &|n| n < 40 || (1_500..1_520).contains(&n),
            edit: &|n, h| {
                if n == 700 {
                    h.set_param("voices", 6.0);
                    true
                } else {
                    false
                }
            },
        },
    );
    assert!(skipped > 1_000, "skipped {skipped}");
}
