//! Crusher tests, all through `DeviceHarness` (every `process` is allocation-guarded).
#![allow(clippy::float_cmp)]

use super::*;
use crate::test_support::{
    assert_keys, harness, run_signal, sine, sweep_params_min_max, tone_amplitude,
};
use atomik_testkit::harness::DeviceHarness;

const IN: [&str; 2] = ["in_l", "in_r"];

fn crusher() -> DeviceHarness {
    harness(Box::new(Crusher::new()))
}

/// A device that is as close to a plain wire as it gets: no squash, no drive, an open lowpass.
fn plain() -> DeviceHarness {
    let mut h = crusher();
    h.set_param("squash", 0.0);
    h.set_param("drive", 0.0);
    h.set_param("cutoff", 20_000.0);
    h.set_param("resonance", 0.0);
    h
}

/// The amplitude of `hz` in the output for a sine of `amp` (measured over whole cycles after
/// the first 200 batches).
fn level(h: &mut DeviceHarness, hz: f64, amp: f64) -> f64 {
    let y = run_signal(h, &IN, sine(hz, amp), 400, &["out_l"]);
    let start = 200 * BATCH;
    tone_amplitude(&y[0][start..start + 9_600], hz, start)
}

/// The share of the output power that is not the fundamental.
fn distortion_share(h: &mut DeviceHarness, hz: f64, amp: f64) -> f64 {
    let y = run_signal(h, &IN, sine(hz, amp), 400, &["out_l"]);
    let start = 200 * BATCH;
    let w = &y[0][start..start + 9_600];
    let total: f64 = w.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / w.len() as f64;
    let fund = tone_amplitude(w, hz, start).powi(2) / 2.0;
    ((total - fund) / total).max(0.0)
}

#[test]
fn descriptor_validates() {
    assert_keys(
        &DESCRIPTOR,
        &[
            "input",
            "squash",
            "distortion",
            "drive",
            "filter_type",
            "cutoff",
            "resonance",
            "follow_amount",
            "follow_attack",
            "follow_release",
            "lfo_depth",
            "lfo_rate",
            "lfo_shape",
            "cutoff_cv_trim",
            "drive_cv_trim",
            "mix",
            "output",
            "bypass",
        ],
        &[
            "in_l",
            "in_r",
            "cutoff_cv_in",
            "drive_cv_in",
            "out_l",
            "out_r",
            "env_cv_out",
            "lfo_cv_out",
        ],
    );
}

#[test]
fn a_mix_of_zero_is_the_input_bit_for_bit() {
    let mut h = crusher();
    h.set_param("mix", 0.0);
    h.set_param("distortion", 4.0);
    h.set_param("drive", 1.0);
    let signal = sine(130.0, 0.4);
    let y = run_signal(&mut h, &IN, &signal, 50, &["out_l"]);
    for (n, v) in y[0].iter().enumerate() {
        assert_eq!(v.to_bits(), signal(n).to_bits(), "sample {n}");
    }
}

#[test]
fn squash_narrows_the_gap_between_loud_and_quiet() {
    let ratio = |squash: f32| {
        let mut loud = plain();
        loud.set_param("squash", squash);
        let mut quiet = plain();
        quiet.set_param("squash", squash);
        level(&mut loud, 200.0, 0.5) / level(&mut quiet, 200.0, 0.05)
    };
    let (off, on) = (ratio(0.0), ratio(1.0));
    assert!(on < off * 0.5, "{off} -> {on}");
}

#[test]
fn every_distortion_adds_content_that_the_clean_signal_does_not_have() {
    for (ty, name) in DISTORTIONS.iter().enumerate() {
        let mut clean = plain();
        clean.set_param("distortion", ty as f32);
        let mut dirty = plain();
        dirty.set_param("distortion", ty as f32);
        dirty.set_param("drive", 1.0);
        let (a, b) = (
            distortion_share(&mut clean, 200.0, 0.4),
            distortion_share(&mut dirty, 200.0, 0.4),
        );
        assert!(b > 0.05 && b > a + 0.03, "{name}: {a} -> {b}");
    }
}

#[test]
fn rectify_doubles_the_frequency() {
    let mut h = plain();
    h.set_param("distortion", 3.0);
    h.set_param("drive", 1.0);
    let y = run_signal(&mut h, &IN, sine(200.0, 0.4), 400, &["out_l"]);
    let start = 200 * BATCH;
    let w = &y[0][start..start + 9_600];
    assert!(tone_amplitude(w, 400.0, start) > 3.0 * tone_amplitude(w, 200.0, start));
}

#[test]
fn the_filter_types_shape_the_spectrum() {
    let gain = |ty: f32, hz: f64| {
        let mut h = plain();
        h.set_param("filter_type", ty);
        h.set_param("cutoff", 1_000.0);
        level(&mut h, hz, 0.02) / 0.02
    };
    assert!(
        gain(0.0, 100.0) > 0.9 && gain(0.0, 10_000.0) < 0.05,
        "lowpass"
    );
    // The curve is anti-aliased with a half-sample average, which takes about 2 dB off 10 kHz.
    assert!(
        gain(2.0, 100.0) < 0.05 && gain(2.0, 8_000.0) > 0.8,
        "highpass"
    );
    assert!(
        (gain(1.0, 1_000.0) - 1.0).abs() < 0.1 && gain(1.0, 100.0) < 0.3,
        "bandpass"
    );
    assert!(gain(3.0, 1_000.0) < 0.1 && gain(3.0, 100.0) > 0.9, "notch");
}

#[test]
fn resonance_raises_the_peak_at_the_cutoff() {
    let peak = |res: f32| {
        let mut h = plain();
        h.set_param("cutoff", 1_000.0);
        h.set_param("resonance", res);
        level(&mut h, 1_000.0, 0.01) / 0.01
    };
    assert!(peak(1.0) > 5.0 * peak(0.0));
}

#[test]
fn the_follower_moves_the_cutoff_with_the_level() {
    let through = |amount: f32| {
        let mut h = plain();
        h.set_param("cutoff", 300.0);
        h.set_param("follow_amount", amount);
        h.set_param("follow_attack", 0.5);
        // A loud 2 kHz tone: the more the follower opens the lowpass, the more of it passes.
        level(&mut h, 2_000.0, 0.5)
    };
    assert!(
        through(1.0) > 4.0 * through(0.0),
        "{} {}",
        through(0.0),
        through(1.0)
    );
    assert!(through(-1.0) <= through(0.0));
}

#[test]
fn the_lfo_sweeps_the_cutoff_and_publishes_itself() {
    let mut h = plain();
    h.set_param("cutoff", 500.0);
    h.set_param("lfo_depth", 1.0);
    h.set_param("lfo_rate", 4.0);
    let y = run_signal(
        &mut h,
        &IN,
        sine(2_000.0, 0.3),
        800,
        &["out_l", "lfo_cv_out"],
    );
    let env: Vec<f32> = y[0]
        .chunks(1_200)
        .map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs())))
        .collect();
    let (lo, hi) = env
        .iter()
        .skip(10)
        .fold((f32::MAX, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
    assert!(hi > 4.0 * lo, "the level swings: {lo} .. {hi}");
    let peak = y[1].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!((peak - 1.0).abs() < 0.01, "{peak}");
}

#[test]
fn the_cutoff_cv_moves_the_cutoff() {
    let through = |cv: f32| {
        let mut h = plain();
        h.set_param("cutoff", 300.0);
        *h.input_mut("cutoff_cv_in") = [cv; BATCH];
        level(&mut h, 2_000.0, 0.1)
    };
    assert!(through(1.0) > 10.0 * through(0.0));
    assert!(through(-1.0) < through(0.0));
}

#[test]
fn the_drive_cv_adds_to_the_drive() {
    let mut a = plain();
    a.set_param("distortion", 4.0);
    *a.input_mut("drive_cv_in") = [1.0; BATCH];
    let mut b = plain();
    b.set_param("distortion", 4.0);
    assert!(distortion_share(&mut a, 200.0, 0.4) > distortion_share(&mut b, 200.0, 0.4) + 0.05);
}

#[test]
fn the_envelope_output_follows_the_input_level() {
    let mut h = plain();
    h.set_param("follow_release", 20.0);
    let y = run_signal(&mut h, &IN, sine(300.0, 0.5), 200, &["env_cv_out"]);
    let tail = &y[0][y[0].len() - 64..];
    assert!(tail.iter().all(|v| *v > 0.3 && *v <= 0.5), "{tail:?}");
    let quiet = run_signal(&mut h, &IN, |_| 0.0, 400, &["env_cv_out"]);
    assert!(quiet[0].last().copied().unwrap() < 0.01);
}

#[test]
fn a_change_of_distortion_crossfades_without_a_jump() {
    let mut h = plain();
    h.set_param("drive", 0.7);
    run_signal(&mut h, &IN, sine(150.0, 0.4), 100, &["out_l"]);
    h.set_param("distortion", 1.0);
    let y = run_signal(&mut h, &IN, sine(150.0, 0.4), 10, &["out_l"]);
    let worst = y[0]
        .windows(2)
        .fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(worst < 0.5, "{worst}");
}

#[test]
fn the_output_is_bounded_and_the_same_every_time() {
    let run = || {
        let mut h = crusher();
        for (k, v) in [
            ("input", 24.0),
            ("squash", 1.0),
            ("distortion", 1.0),
            ("drive", 1.0),
            ("resonance", 1.0),
            ("follow_amount", 1.0),
            ("lfo_depth", 1.0),
            ("output", 12.0),
        ] {
            h.set_param(k, v);
        }
        run_signal(
            &mut h,
            &IN,
            |n| {
                let s = (n as u32).wrapping_mul(2_654_435_761).rotate_left(5) ^ 0x2545_f491;
                ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 4.0
            },
            300,
            &["out_l", "out_r", "env_cv_out", "lfo_cv_out"],
        )
    };
    let (a, b) = (run(), run());
    for c in 0..4 {
        assert!(
            a[c].iter()
                .zip(&b[c])
                .all(|(x, y)| x.to_bits() == y.to_bits())
        );
        assert!(
            a[c].iter().all(|v| v.is_finite() && v.abs() < 600.0),
            "output {c}"
        );
    }
}

#[test]
fn every_param_at_its_ends_keeps_the_output_finite() {
    let mut h = crusher();
    sweep_params_min_max(&mut h, &DESCRIPTOR);
}
