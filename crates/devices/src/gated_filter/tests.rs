//! Gated filter tests, all through `DeviceHarness` (every `process` is allocation-guarded).
#![allow(clippy::float_cmp)]

use super::*;
use crate::test_support::{
    IdleRun, assert_keys, harness, run_signal, sine, sine_gain_db, skip_matches_process,
    sweep_params_min_max, tone_amplitude,
};
use atomik_testkit::harness::DeviceHarness;

const IN: [&str; 2] = ["in_l", "in_r"];

fn filter() -> DeviceHarness {
    harness(Box::new(GatedFilter::new()))
}

/// Every band's mix at 0: the device is the all-pass of the split.
fn passive() -> DeviceHarness {
    let mut h = filter();
    for b in ["low", "mid", "high"] {
        h.set_param(&format!("{b}.mix"), 0.0);
    }
    h
}

/// A device that gates only the low band (threshold -20 dB, 40 dB deep) and leaves the others open.
fn low_gate() -> DeviceHarness {
    let mut h = filter();
    h.set_param("low.threshold", -20.0);
    h.set_param("low.range", 40.0);
    h.set_param("low.release", 20.0);
    h.set_param("mid.mix", 0.0);
    h.set_param("high.mix", 0.0);
    h
}

fn level(h: &mut DeviceHarness, hz: f64, amp: f64) -> f64 {
    let y = run_signal(h, &IN, sine(hz, amp), 300, &["out_l"]);
    let start = 150 * BATCH;
    tone_amplitude(&y[0][start..start + 9_600], hz, start)
}

#[test]
fn descriptor_validates() {
    let mut params = vec!["crossover.low", "crossover.high"];
    for b in ["low", "mid", "high"] {
        for k in ["threshold", "range", "attack", "release", "source", "mix"] {
            params.push(Box::leak(format!("{b}.{k}").into_boxed_str()));
        }
    }
    params.extend(["output", "bypass"]);
    assert_keys(
        &DESCRIPTOR,
        &params,
        &[
            "in_l",
            "in_r",
            "sc_l",
            "sc_r",
            "out_l",
            "out_r",
            "low_env_out",
            "mid_env_out",
            "high_env_out",
        ],
    );
}

#[test]
fn the_three_bands_add_up_to_a_flat_magnitude() {
    let mut h = passive();
    for hz in [50.0, 200.0, 1_000.0, 2_500.0, 9_000.0] {
        let g = sine_gain_db(&mut h, &IN, "out_l", hz, 0.3, 0.3);
        assert!(g.abs() < 0.2, "{hz} Hz: {g} dB");
    }
}

#[test]
fn a_gate_closes_a_quiet_band_and_lets_a_loud_one_through() {
    let mut h = low_gate();
    let quiet = level(&mut h, 50.0, 0.02);
    let mut h = low_gate();
    let loud = level(&mut h, 50.0, 0.5);
    assert!(quiet < 0.02 * 0.03, "closed: {quiet}");
    assert!((loud / 0.5 - 1.0).abs() < 0.03, "open: {loud}");
}

#[test]
fn a_gate_leaves_the_other_bands_alone() {
    let mut h = low_gate();
    // A quiet high tone is not gated (the high band's mix is 0).
    let y = level(&mut h, 6_000.0, 0.02);
    assert!((y / 0.02 - 1.0).abs() < 0.05, "{y}");
}

#[test]
fn a_range_of_zero_never_gates() {
    let mut h = low_gate();
    h.set_param("low.range", 0.0);
    let y = level(&mut h, 50.0, 0.02);
    assert!((y / 0.02 - 1.0).abs() < 0.05, "{y}");
}

#[test]
fn the_mix_blends_the_open_and_the_gated_band() {
    let mut h = low_gate();
    h.set_param("low.mix", 0.5);
    let y = level(&mut h, 50.0, 0.02);
    // Half the band passes, the gated half is 40 dB down.
    assert!((y / 0.02 - 0.505).abs() < 0.03, "{y}");
}

#[test]
fn the_sidechain_opens_the_gate_of_a_band_that_follows_it() {
    let make = |sc_amp: f64| {
        let mut h = low_gate();
        h.set_param("low.source", 1.0);
        h.set_connected("sc_l", true);
        let signal = sine(50.0, 0.02);
        let side = sine(50.0, sc_amp);
        let mut out = Vec::new();
        for b in 0..300 {
            let mut x = [0.0f32; BATCH];
            let mut s = [0.0f32; BATCH];
            for i in 0..BATCH {
                x[i] = signal(b * BATCH + i);
                s[i] = side(b * BATCH + i);
            }
            *h.input_mut("in_l") = x;
            *h.input_mut("in_r") = x;
            *h.input_mut("sc_l") = s;
            h.process();
            out.extend_from_slice(h.output("out_l"));
        }
        tone_amplitude(&out[9_600..19_200], 50.0, 9_600)
    };
    let loud_key = make(0.5);
    let silent_key = make(0.0);
    assert!((loud_key / 0.02 - 1.0).abs() < 0.05, "{loud_key}");
    assert!(silent_key < 0.02 * 0.03, "{silent_key}");
}

#[test]
fn a_sidechain_band_with_nothing_cabled_follows_the_input() {
    let mut h = low_gate();
    h.set_param("low.source", 1.0);
    let quiet = level(&mut h, 50.0, 0.02);
    let mut h = low_gate();
    h.set_param("low.source", 1.0);
    let loud = level(&mut h, 50.0, 0.5);
    assert!(quiet < 0.02 * 0.03 && (loud / 0.5 - 1.0).abs() < 0.03);
}

#[test]
fn the_attack_sets_how_fast_a_gate_opens() {
    let rise = |attack: f32| {
        let mut h = low_gate();
        h.set_param("low.attack", attack);
        let y = run_signal(&mut h, &IN, sine(50.0, 0.5), 40, &["out_l"]);
        // The peak of the first 5 ms against the peak of the last 20 ms.
        let early = y[0][..240].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let late = y[0][1_500..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        early / late
    };
    let fast = rise(0.1);
    let slow = rise(100.0);
    assert!(slow < fast * 0.6, "{fast} vs {slow}");
}

#[test]
fn the_envelope_outputs_follow_their_band() {
    let mut h = low_gate();
    let y = run_signal(
        &mut h,
        &IN,
        sine(50.0, 0.5),
        100,
        &["low_env_out", "mid_env_out", "high_env_out"],
    );
    let end = y[0].len() - 64;
    let peak = |v: &[f32]| v[end..].iter().fold(0.0f32, |m, x| m.max(*x));
    assert!(peak(&y[0]) > 0.3, "{}", peak(&y[0]));
    assert!(peak(&y[1]) < 0.02, "{}", peak(&y[1]));
    assert!(peak(&y[2]) < 0.02, "{}", peak(&y[2]));
}

#[test]
fn the_output_is_bounded_and_the_same_every_time() {
    let run = || {
        let mut h = filter();
        run_signal(
            &mut h,
            &IN,
            |n| {
                let s = (n as u32).wrapping_mul(2_654_435_761).rotate_left(9) ^ 0x5bd1_e995;
                ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 6.0
            },
            200,
            &["out_l", "out_r", "low_env_out"],
        )
    };
    let (a, b) = (run(), run());
    for c in 0..3 {
        assert!(
            a[c].iter()
                .zip(&b[c])
                .all(|(x, y)| x.to_bits() == y.to_bits())
        );
        assert!(a[c].iter().all(|v| v.is_finite() && v.abs() < 20.0));
    }
}

#[test]
fn every_param_at_its_ends_keeps_the_output_finite() {
    let mut h = filter();
    sweep_params_min_max(&mut h, &DESCRIPTOR);
}

#[test]
fn skipping_it_in_silence_changes_no_bit() {
    let make = || {
        let mut h = filter();
        h.set_param("low.threshold", -20.0);
        h.set_param("high.source", 1.0);
        h
    };
    let skipped = skip_matches_process(
        &make,
        &IdleRun {
            ins: &["in_l", "in_r"],
            outs: &[
                "out_l",
                "out_r",
                "low_env_out",
                "mid_env_out",
                "high_env_out",
            ],
            batches: 9_000,
            sound: &|n| n < 40 || (4_000..4_020).contains(&n),
            edit: &|n, h| {
                if n == 1_000 {
                    h.set_param("mid.range", 20.0);
                    true
                } else {
                    false
                }
            },
        },
    );
    assert!(skipped > 2_000, "skipped {skipped}");
}
