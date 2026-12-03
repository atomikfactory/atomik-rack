//! Tests of Physical Model: the descriptor, every model and exciter pair at every sample rate (a
//! sensible level, finite, in tune), the tuning over the keyboard, the exciters (the pluck and
//! strike position and hardness, the bow, the breath, the audio input), the release, the expression
//! lanes, voices and stealing, the controllers, and the real-time, rest and determinism contracts.

#![allow(clippy::needless_range_loop, clippy::float_cmp)]

use super::*;
use crate::test_support::{
    SR, assert_bend_range, assert_keys, assert_sustain_pedal, assert_volume_and_expression, on,
    sweep_params_min_max,
};
use atomik_core::ExprKind;
use atomik_testkit::harness::DeviceHarness;
use atomik_testkit::signal::{db, max_step, peak, rms};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

const OUT: [&str; 2] = ["out_l", "out_r"];
const RATES: [f64; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

/// Test-only window into the voice allocator, updated at the end of every `process`.
#[derive(Debug, Default)]
pub struct Probe {
    /// Per voice: 0 when free, else 1 + the key it answers to.
    pub keys: [AtomicU32; MAX_VOICES],
}

impl Probe {
    fn keys(&self) -> Vec<u8> {
        let mut k: Vec<u8> = self
            .keys
            .iter()
            .map(|a| a.load(Ordering::Relaxed))
            .filter(|v| *v > 0)
            .map(|v| (v - 1) as u8)
            .collect();
        k.sort_unstable();
        k
    }
}

const MODEL: [&str; 3] = ["string", "bar", "tube"];
const EXCITER: [&str; 5] = ["pluck", "strike", "bow", "breath", "input"];

fn key_hz(key: f64) -> f64 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

fn fresh_at(sr: f64) -> DeviceHarness {
    DeviceHarness::new(Box::new(PhysicalModel::new()), sr)
}

fn fresh() -> DeviceHarness {
    fresh_at(SR)
}

fn set(h: &mut DeviceHarness, p: &[(&str, f32)]) {
    for (k, v) in p {
        h.set_param(k, *v);
    }
}

/// A device with `model` and `exciter` (indices) chosen and `more` set.
fn voiced_at(sr: f64, model: usize, exciter: usize, more: &[(&str, f32)]) -> DeviceHarness {
    let mut h = fresh_at(sr);
    set(
        &mut h,
        &[("model", model as f32), ("exciter", exciter as f32)],
    );
    set(&mut h, more);
    h
}

/// A noisy input at about 0.3 on both inputs.
fn feed_noise(h: &mut DeviceHarness) {
    let mut x = [0.0f32; BATCH];
    let mut s = 7u32;
    for v in &mut x {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *v = 0.3 * ((s >> 8) as f32 / (1u32 << 23) as f32 - 1.0);
    }
    *h.input_mut("in_l") = x;
    *h.input_mut("in_r") = x;
}

fn play(key: u8, velocity: f32) -> NoteKind {
    NoteKind::On { key, velocity }
}

fn expr(key: u8, kind: ExprKind, value: f32) -> NoteKind {
    NoteKind::NoteExpr { key, kind, value }
}

/// Renders `frames` frames with the events `(frame, kind)` at their own frames.
fn run(mut h: DeviceHarness, events: &[(usize, NoteKind)], frames: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for b in 0..frames.div_ceil(BATCH) {
        for (at, kind) in events {
            if at / BATCH == b {
                h.push_note(
                    "notes_in",
                    NoteEvent {
                        offset: (at % BATCH) as u16,
                        kind: *kind,
                    },
                );
            }
        }
        let o = h.render(1, &OUT);
        l.extend_from_slice(&o[0]);
        r.extend_from_slice(&o[1]);
    }
    (l, r)
}

/// One note on `key` at full velocity, held, with a noise input where it is wanted.
fn note(mut h: DeviceHarness, key: u8, frames: usize) -> Vec<f32> {
    feed_noise(&mut h);
    run(h, &[(0, play(key, 1.0))], frames).0
}

/// The strongest component near `guess`, by golden-section search of the Hann-windowed spectrum.
fn fit_hz(x: &[f32], sr: f64, guess: f64) -> f64 {
    let n = x.len();
    let win: Vec<f64> = (0..n)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())
        .collect();
    let mag = |f: f64| -> f64 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, s) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * f * i as f64 / sr;
            let v = f64::from(*s) * win[i];
            re += v * a.cos();
            im += v * a.sin();
        }
        re * re + im * im
    };
    let (mut lo, mut hi) = (guess * 0.985, guess * 1.015);
    let phi = 0.618_033_988_749_895;
    let (mut a, mut b) = (hi - phi * (hi - lo), lo + phi * (hi - lo));
    let (mut fa, mut fb) = (mag(a), mag(b));
    for _ in 0..40 {
        if fa > fb {
            hi = b;
            b = a;
            fb = fa;
            a = hi - phi * (hi - lo);
            fa = mag(a);
        } else {
            lo = a;
            a = b;
            fa = fb;
            b = lo + phi * (hi - lo);
            fb = mag(b);
        }
    }
    0.5 * (lo + hi)
}

/// The amplitude of the component at `hz` over the whole slice.
fn amp_at(x: &[f32], hz: f64, sr: f64) -> f64 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, s) in x.iter().enumerate() {
        let a = std::f64::consts::TAU * hz * i as f64 / sr;
        re += f64::from(*s) * a.cos();
        im += f64::from(*s) * a.sin();
    }
    2.0 * (re * re + im * im).sqrt() / x.len() as f64
}

fn window(x: &[f32], from_s: f64, len_s: f64) -> &[f32] {
    let a = (from_s * SR) as usize;
    &x[a..a + (len_s * SR) as usize]
}

#[test]
fn the_descriptor_is_pinned() {
    assert_keys(
        &DESCRIPTOR,
        &[
            "voices",
            "model",
            "exciter",
            "res.decay",
            "res.brightness",
            "res.release",
            "exc.position",
            "exc.hardness",
            "exc.attack",
            "vel.sens",
            "press.amount",
            "string.stiffness",
            "bar.tuning",
            "bar.material",
            "pipe.type",
            "breath.pressure",
            "breath.noise",
            "breath.stiffness",
            "bow.pressure",
            "bow.speed",
            "input.level",
            "body",
            "body.mix",
            "out.gain",
            "out.width",
            "bend.range",
        ],
        &["notes_in", "in_l", "in_r", "out_l", "out_r"],
    );
    assert_eq!(DESCRIPTOR.type_id, "atomik.physical");
    assert_eq!(DESCRIPTOR.kind, DeviceKind::Instrument);
    assert_eq!(MODELS.len(), 3);
    assert_eq!(EXCITERS.len(), 5);
}

#[test]
fn every_param_at_its_ends_stays_finite_under_the_allocation_guard_for_every_pair() {
    for model in 0..3 {
        for exciter in 0..5 {
            let mut h = voiced_at(SR, model, exciter, &[]);
            feed_noise(&mut h);
            h.push_note("notes_in", on(0, 60, 1.0));
            h.push_note("notes_in", on(1, 36, 0.4));
            // The sweep sets the model and exciter too, so each pair is covered on the way.
            sweep_params_min_max(&mut h, &DESCRIPTOR);
        }
    }
}

#[test]
fn every_pair_sounds_at_a_sensible_level_at_every_sample_rate() {
    for sr in RATES {
        for model in 0..3 {
            for exciter in 0..5 {
                let h = voiced_at(sr, model, exciter, &[]);
                let x = note(h, 57, (1.0 * sr) as usize);
                let p = peak(&x);
                assert!(
                    (0.03..2.5).contains(&p),
                    "{} + {} at {sr}: peak {p}",
                    MODEL[model],
                    EXCITER[exciter]
                );
                assert!(x.iter().all(|s| s.is_finite()));
            }
        }
    }
}

/// The keys a model is tuned on at `sr`.
fn keys_for(model: usize, sr: f64) -> Vec<u8> {
    let top = if sr > 100_000.0 { 96 } else { 88 };
    match model {
        2 => vec![36, 45, 52, 60, 69, 76, 84],
        _ => (28..=top).step_by(6).collect(),
    }
}

/// The offset in cents of the strongest component near the key's pitch, for one note.
fn tuning_error(sr: f64, model: usize, exciter: usize, more: &[(&str, f32)], key: u8) -> f64 {
    let settle = if exciter >= 2 { 0.9 } else { 0.5 };
    let want = key_hz(f64::from(key));
    let h = voiced_at(sr, model, exciter, more);
    let frames = (1.4 * sr) as usize;
    let x = note(h, key, frames);
    let from = (settle * sr) as usize;
    let n = ((0.35 * sr) as usize).max(16_384);
    let w = &x[from..from + n];
    // The pitch is read from the strongest of the first three harmonics (a bowed string or a
    // tube can have little of its fundamental), which has the same error in cents.
    let k = (1..=3)
        .max_by(|a, b| {
            amp_at(w, want * f64::from(*a), sr).total_cmp(&amp_at(w, want * f64::from(*b), sr))
        })
        .unwrap_or(1);
    let got = fit_hz(w, sr, want * f64::from(k)) / f64::from(k);
    cents(got, want)
}

#[test]
fn a_plucked_and_a_struck_string_are_within_a_cent_over_the_keyboard_at_every_sample_rate() {
    for sr in RATES {
        for exciter in [0, 1] {
            for key in keys_for(0, sr) {
                let off = tuning_error(sr, 0, exciter, &[], key).abs();
                assert!(
                    off < 1.0,
                    "{} key {key} at {sr}: {off:.3} cents",
                    EXCITER[exciter]
                );
            }
        }
    }
}

#[test]
fn a_struck_bar_is_within_a_cent_over_the_keyboard_at_every_sample_rate() {
    for sr in RATES {
        for exciter in [0, 1] {
            for key in keys_for(1, sr) {
                // Metal, so the mode that is fitted is still ringing after 0.5 s.
                let more = [("bar.material", 1.0), ("res.brightness", 1.0)];
                let off = tuning_error(sr, 1, exciter, &more, key).abs();
                assert!(
                    off < 1.0,
                    "{} key {key} at {sr}: {off:.3} cents",
                    EXCITER[exciter]
                );
            }
        }
    }
}

#[test]
fn a_bowed_string_is_in_tune_over_the_keyboard_at_every_sample_rate() {
    for sr in RATES {
        for key in keys_for(0, sr) {
            let off = tuning_error(sr, 0, 2, &[], key).abs();
            // The stick-slip pulls the pitch a little at the top of the keyboard.
            assert!(off < 8.0, "bow key {key} at {sr}: {off:.3} cents");
        }
    }
}

#[test]
fn a_blown_reed_and_a_blown_flute_are_in_tune_at_every_sample_rate() {
    for sr in RATES {
        for (tube, limit) in [(0.0f32, 3.0), (1.0, 5.0)] {
            for key in keys_for(2, sr) {
                let off = tuning_error(sr, 2, 3, &[("pipe.type", tube)], key).abs();
                assert!(off < limit, "tube {tube} key {key} at {sr}: {off:.3} cents");
            }
        }
    }
}

#[test]
fn a_struck_or_plucked_tube_is_in_tune() {
    for exciter in [0, 1] {
        for tube in [0.0f32, 1.0] {
            for key in [40u8, 52, 64, 76] {
                let more = [("pipe.type", tube), ("res.brightness", 0.9)];
                let off = tuning_error(SR, 2, exciter, &more, key).abs();
                assert!(
                    off < 2.0,
                    "{} tube {tube} key {key}: {off:.3} cents",
                    EXCITER[exciter]
                );
            }
        }
    }
}

#[test]
fn the_master_tune_and_the_pitch_bend_move_the_pitch() {
    let want = key_hz(57.0);
    let mut h = fresh();
    h.time_mut().tune_cents = 40.0;
    let x = note(h, 57, 48_000);
    let tuned = want * (40.0f64 / 1200.0).exp2();
    let got = fit_hz(&x[8_000..8_000 + 16_384], SR, tuned);
    assert!(
        (cents(got, want) - 40.0).abs() < 1.0,
        "{}",
        cents(got, want)
    );

    for model in 0..3 {
        let exciter = if model == 2 { 3 } else { 0 };
        let bend = NoteKind::PitchBend { value: 0.5 };
        let h = voiced_at(SR, model, exciter, &[("res.brightness", 0.9)]);
        let (x, _) = run(h, &[(0, bend), (4, play(57, 1.0))], 72_000);
        let got = fit_hz(
            &x[20_000..20_000 + 16_384],
            SR,
            want * 2f64.powf(1.0 / 12.0),
        );
        assert!(
            (cents(got, want) - 100.0).abs() < 3.0,
            "{}: {}",
            MODEL[model],
            cents(got, want)
        );
    }
}

#[test]
fn the_decay_param_sets_the_fall_of_a_string_and_of_a_bar() {
    for (model, tolerance) in [(0usize, 0.25), (1, 0.35)] {
        let decay_ms = 2_000.0f32;
        let more = [
            ("res.decay", decay_ms),
            ("res.brightness", 0.9),
            ("bar.material", 1.0),
            ("string.stiffness", 0.0),
            ("bar.tuning", 3.0),
        ];
        let h = voiced_at(SR, model, 0, &more);
        let key = 52u8;
        let hz = key_hz(f64::from(key));
        // The decay shortens for higher keys by (220 Hz / f)^0.35.
        let t60 = f64::from(decay_ms) * 0.001 * (220.0 / hz).powf(0.35);
        let x = note(h, key, (4.5 * SR) as usize);
        let (t0, t1) = (0.3, 0.3 + t60 * 0.5);
        let amp = |t: f64| amp_at(window(&x, t, 0.2), hz, SR);
        let fall = f64::from(db((amp(t1) / amp(t0)) as f32)).abs();
        let want = 60.0 * (t1 - t0) / t60;
        assert!(
            (fall - want).abs() < want * tolerance,
            "{}: fell {fall:.1} dB, wanted {want:.1}",
            MODEL[model]
        );
    }
}

#[test]
fn a_released_resonator_is_damped_and_a_long_release_lets_it_ring() {
    for model in 0..3 {
        let ring = |release: f32| -> f32 {
            let mut h = voiced_at(
                SR,
                model,
                1,
                &[("res.release", release), ("res.decay", 8_000.0)],
            );
            feed_noise(&mut h);
            let off = NoteKind::Off { key: 52 };
            let (x, _) = run(h, &[(0, play(52, 1.0)), (24_000, off)], 96_000);
            // The level a second after the release, against the level at the release.
            db(rms(window(&x, 1.5, 0.1)) / rms(window(&x, 0.3, 0.1)))
        };
        let (muted, free) = (ring(20.0), ring(20_000.0));
        assert!(muted < -50.0, "{}: damper {muted} dB", MODEL[model]);
        assert!(free > muted + 20.0, "{}: let ring {free} dB", MODEL[model]);
    }
}

#[test]
fn a_pitch_expression_bends_the_note_without_a_click() {
    let key = 55u8;
    let base = key_hz(f64::from(key));
    let mut events = vec![(0usize, play(key, 1.0))];
    let start = 12_000usize;
    for i in 0..=150usize {
        let v = (i as f32 / 150.0).min(1.0);
        events.push((start + i * 32, expr(key, ExprKind::Tuning, v)));
    }
    let (x, _) = run(fresh(), &events, 48_000);
    let top = base * 2f64.powf(1.0 / 12.0);
    let after = fit_hz(&x[30_000..30_000 + 16_384], SR, top);
    assert!(
        (cents(after, base) - 100.0).abs() < 1.0,
        "{} cents",
        cents(after, base)
    );
    let (plain, _) = run(fresh(), &[(0, play(key, 1.0))], 48_000);
    let during = max_step(&x[start..start + 4_800]);
    let reference = max_step(&plain[start..start + 4_800]);
    assert!(
        during < reference * 1.5,
        "bend step {during}, plain {reference}"
    );
}

#[test]
fn a_pre_bend_in_the_note_expression_starts_on_pitch() {
    let key = 55u8;
    let want = key_hz(f64::from(key) + 2.0);
    let events = [
        (0usize, play(key, 1.0)),
        (0, expr(key, ExprKind::Tuning, 2.0)),
    ];
    let (x, _) = run(fresh(), &events, 24_000);
    let got = fit_hz(&x[2_000..2_000 + 8_192], SR, want);
    assert!(cents(got, want).abs() < 3.0, "{}", cents(got, want));
}

#[test]
fn velocity_sets_the_level_and_the_sensitivity_removes_it() {
    for exciter in [0usize, 1, 2, 3] {
        let level = |vel: f32, sens: f32| -> f32 {
            let mut h = voiced_at(SR, if exciter == 3 { 2 } else { 0 }, exciter, &[]);
            h.set_param("vel.sens", sens);
            let (x, _) = run(h, &[(0, play(60, vel))], 36_000);
            rms(&x[16_000..30_000])
        };
        assert!(
            level(1.0, 0.7) > 1.2 * level(0.3, 0.7),
            "{}: {} {}",
            EXCITER[exciter],
            level(1.0, 0.7),
            level(0.3, 0.7)
        );
        let (a, b) = (level(1.0, 0.0), level(0.2, 0.0));
        assert_eq!(
            a.to_bits(),
            b.to_bits(),
            "{}: no sensitivity, no difference",
            EXCITER[exciter]
        );
    }
}

#[test]
fn the_strike_hardness_and_the_pluck_hardness_open_the_sound() {
    let high = |model: usize, exciter: usize, hardness: f32| -> f32 {
        let mut h = voiced_at(SR, model, exciter, &[("exc.hardness", hardness)]);
        h.set_param("res.brightness", 1.0);
        let x = note(h, 52, 24_000);
        // A crude high-pass, the second difference.
        let hp: Vec<f32> = x.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]).collect();
        rms(&hp[0..8_000]) / rms(&x[0..8_000])
    };
    for (model, exciter) in [(0, 0), (0, 1), (1, 1), (2, 1)] {
        let (soft, hard) = (high(model, exciter, 0.1), high(model, exciter, 0.9));
        assert!(
            hard > 1.5 * soft,
            "{} + {}: soft {soft}, hard {hard}",
            MODEL[model],
            EXCITER[exciter]
        );
    }
}

#[test]
fn the_position_cancels_the_partials_with_a_node_there() {
    // Struck or plucked half way along a string, the second harmonic is lost; near the end it is
    // there.
    for exciter in [0usize, 1] {
        let ratio = |position: f32| -> f64 {
            let h = voiced_at(
                SR,
                0,
                exciter,
                &[
                    ("exc.position", position),
                    ("res.brightness", 1.0),
                    ("string.stiffness", 0.0),
                ],
            );
            let x = note(h, 45, 24_000);
            let hz = key_hz(45.0);
            amp_at(&x[1_000..9_000], 2.0 * hz, SR) / amp_at(&x[1_000..9_000], hz, SR)
        };
        let (middle, end) = (ratio(1.0), ratio(0.0));
        assert!(
            middle < 0.1 * end,
            "{}: second harmonic {middle} against {end}",
            EXCITER[exciter]
        );
    }
    // A bar struck at the middle loses its even modes too (harmonic tuning).
    let ratio = |position: f32| -> f64 {
        let h = voiced_at(
            SR,
            1,
            1,
            &[
                ("exc.position", position),
                ("bar.tuning", 3.0),
                ("bar.material", 1.0),
            ],
        );
        let x = note(h, 45, 24_000);
        let hz = key_hz(45.0);
        amp_at(&x[1_000..9_000], 2.0 * hz, SR) / amp_at(&x[1_000..9_000], hz, SR)
    };
    assert!(
        ratio(1.0) < 0.2 * ratio(0.0),
        "{} {}",
        ratio(1.0),
        ratio(0.0)
    );
}

#[test]
fn the_bar_material_and_tuning_change_the_partials() {
    let hz = key_hz(60.0);
    let partial = |tuning: f32, material: f32, ratio: f64| -> f64 {
        let h = voiced_at(
            SR,
            1,
            1,
            &[
                ("bar.tuning", tuning),
                ("bar.material", material),
                ("exc.hardness", 1.0),
            ],
        );
        let x = note(h, 60, 24_000);
        amp_at(&x[1_000..7_000], hz * ratio, SR)
    };
    // Wood loses its upper partial sooner than metal.
    assert!(partial(1.0, 0.0, 10.0) < 0.5 * partial(1.0, 1.0, 10.0));
    // The marimba bar has its second partial at four times the pitch, the free bar at 2.756.
    assert!(partial(1.0, 1.0, 4.0) > 5.0 * partial(1.0, 1.0, 2.756));
    assert!(partial(0.0, 1.0, 2.756) > 5.0 * partial(0.0, 1.0, 4.0));
}

#[test]
fn a_bow_sounds_while_the_key_is_held_and_stops_after_it() {
    for model in 0..3 {
        let h = voiced_at(
            SR,
            model,
            2,
            &[
                ("res.release", 150.0),
                ("exc.attack", 30.0),
                ("res.decay", 3_000.0),
            ],
        );
        let off = NoteKind::Off { key: 50 };
        let (x, _) = run(h, &[(0, play(50, 1.0)), (72_000, off)], 120_000);
        let held = rms(&x[40_000..70_000]);
        let after = rms(&x[100_000..120_000]);
        assert!(held > 0.02, "{}: held {held}", MODEL[model]);
        assert!(
            db(after / held) < -40.0,
            "{}: stops {} dB",
            MODEL[model],
            db(after / held)
        );
    }
}

#[test]
fn the_bow_pressure_and_the_key_pressure_change_a_bowed_note() {
    for model in [0usize, 2] {
        let level = |pressure: f32, swell: Option<f32>| -> f32 {
            let mut h = voiced_at(SR, model, 2, &[("bow.pressure", pressure)]);
            h.set_param("press.amount", 1.0);
            let mut events = vec![(0usize, play(50, 1.0))];
            if let Some(v) = swell {
                events.push((0, expr(50, ExprKind::Pressure, v)));
            }
            let (x, _) = run(h, &events, 60_000);
            rms(&x[30_000..58_000])
        };
        let (light, heavy) = (level(0.1, None), level(0.9, None));
        assert!(
            (light - heavy).abs() > 0.15 * light.max(heavy),
            "{}: {light} {heavy}",
            MODEL[model]
        );
        // A note whose pressure expression is up plays as if the bow pressure were.
        let swelled = level(0.1, Some(1.0));
        assert!(
            (swelled - level(1.0, None)).abs() < 0.05 * swelled.max(1e-3),
            "{}: swell {swelled} against {}",
            MODEL[model],
            level(1.0, None)
        );
    }
}

#[test]
fn channel_and_key_pressure_swell_a_bowed_or_blown_note_like_the_note_pressure() {
    for (model, exciter) in [(0usize, 2usize), (2, 3)] {
        let level = |message: Option<NoteKind>| -> f32 {
            let mut h = voiced_at(
                SR,
                model,
                exciter,
                &[("bow.pressure", 0.1), ("breath.pressure", 0.45)],
            );
            h.set_param("press.amount", 1.0);
            let mut events = vec![(0usize, play(50, 1.0))];
            if let Some(m) = message {
                events.push((0, m));
            }
            let (x, _) = run(h, &events, 60_000);
            rms(&x[30_000..58_000])
        };
        let none = level(None);
        let channel = level(Some(NoteKind::ChannelPressure { value: 1.0 }));
        let key = level(Some(NoteKind::PolyPressure {
            key: 50,
            value: 1.0,
        }));
        let note = level(Some(expr(50, ExprKind::Pressure, 1.0)));
        assert!(
            (channel - none).abs() > 0.1 * channel.max(none),
            "{model}: {none} {channel}"
        );
        assert_eq!(
            channel.to_bits(),
            key.to_bits(),
            "{model}: channel and key pressure"
        );
        assert_eq!(
            channel.to_bits(),
            note.to_bits(),
            "{model}: and the note's own"
        );
    }
}

#[test]
fn the_breath_pressure_decides_whether_a_reed_sounds_and_noise_adds_hiss() {
    let level = |pressure: f32, noise: f32, tube: f32| -> f32 {
        let h = voiced_at(
            SR,
            2,
            3,
            &[
                ("breath.pressure", pressure),
                ("breath.noise", noise),
                ("pipe.type", tube),
            ],
        );
        let (x, _) = run(h, &[(0, play(52, 1.0))], 60_000);
        rms(&x[40_000..58_000])
    };
    assert!(level(0.1, 0.2, 0.0) < 0.02, "{}", level(0.1, 0.2, 0.0));
    assert!(level(0.8, 0.2, 0.0) > 0.1, "{}", level(0.8, 0.2, 0.0));
    assert!(level(0.8, 0.2, 1.0) > 0.03, "{}", level(0.8, 0.2, 1.0));
    // Hiss: the part of the sound that is not the tone grows with the noise.
    let hiss = |noise: f32| -> f64 {
        let h = voiced_at(SR, 2, 3, &[("breath.noise", noise), ("pipe.type", 1.0)]);
        let (x, _) = run(h, &[(0, play(76, 1.0))], 60_000);
        let w = &x[40_000..58_000];
        // Between the first two partials there is only noise.
        let hz = key_hz(76.0);
        [1.5, 2.5, 3.5]
            .iter()
            .map(|k| amp_at(w, k * hz, SR))
            .sum::<f64>()
            / amp_at(w, hz, SR)
    };
    assert!(hiss(1.0) > hiss(0.0), "{} {}", hiss(1.0), hiss(0.0));
}

#[test]
fn a_breath_on_a_string_and_a_bar_is_a_noise_the_resonator_rings_with() {
    for model in [0usize, 1] {
        let level = |breath: f32| -> f32 {
            let h = voiced_at(SR, model, 3, &[("breath.pressure", breath)]);
            let (x, _) = run(h, &[(0, play(52, 1.0))], 48_000);
            rms(&x[24_000..46_000])
        };
        assert!(level(0.9) > 2.0 * level(0.3), "{}", MODEL[model]);
        assert!(level(0.0) < 1e-6, "{}: no breath, no sound", MODEL[model]);
    }
}

#[test]
fn the_audio_input_excites_the_resonator_of_the_key_held() {
    for model in 0..3 {
        let hz = key_hz(57.0);
        let tone = |f: f64| -> f32 {
            let mut h = voiced_at(SR, model, 4, &[("exc.attack", 5.0)]);
            let sine: Vec<f32> = (0..BATCH * 1_000)
                .map(|i| (0.3 * (std::f64::consts::TAU * f * i as f64 / SR).sin()) as f32)
                .collect();
            h.push_note("notes_in", on(0, 57, 1.0));
            let mut out = Vec::new();
            for b in 0..1_000 {
                let mut x = [0.0f32; BATCH];
                x.copy_from_slice(&sine[b * BATCH..(b + 1) * BATCH]);
                *h.input_mut("in_l") = x;
                *h.input_mut("in_r") = x;
                out.extend_from_slice(&h.render(1, &["out_l"])[0]);
            }
            rms(&out[40_000..])
        };
        // The input at the pitch of the key is far louder than the same level well off it.
        let (on_pitch, off_pitch) = (tone(hz), tone(hz * 1.37));
        assert!(
            on_pitch > 3.0 * off_pitch,
            "{}: on {on_pitch}, off {off_pitch}",
            MODEL[model]
        );
        // No key, no sound: the input alone does nothing.
        let mut h = voiced_at(SR, model, 4, &[]);
        feed_noise(&mut h);
        assert!(peak(&h.render(20, &["out_l"])[0]) < 1e-9);
    }
}

#[test]
fn a_mono_input_feeds_both_sides_and_a_stereo_input_is_their_mean() {
    let render = |both: bool| -> Vec<f32> {
        let mut h = voiced_at(SR, 0, 4, &[]);
        let mut x = [0.0f32; BATCH];
        for (i, v) in x.iter_mut().enumerate() {
            *v = 0.2 * (i as f32 * 0.2).sin();
        }
        *h.input_mut("in_l") = x;
        if both {
            *h.input_mut("in_r") = x;
        }
        h.push_note("notes_in", on(0, 52, 1.0));
        h.render(20, &["out_l"]).remove(0)
    };
    assert_eq!(render(false), render(true));
}

#[test]
fn the_input_level_scales_the_sound() {
    let level = |db_level: f32| -> f32 {
        let mut h = voiced_at(SR, 0, 4, &[("input.level", db_level)]);
        feed_noise(&mut h);
        let (x, _) = run(h, &[(0, play(52, 1.0))], 30_000);
        rms(&x[10_000..28_000])
    };
    let r = level(0.0) / level(-12.0);
    assert!((r - 4.0).abs() < 0.2, "{r}");
}

#[test]
fn the_body_colours_the_sound_and_none_is_exact() {
    let x0 = note(voiced_at(SR, 0, 0, &[("body", 0.0)]), 52, 24_000);
    let x1 = note(
        voiced_at(SR, 0, 0, &[("body", 1.0), ("body.mix", 1.0)]),
        52,
        24_000,
    );
    let x2 = note(
        voiced_at(SR, 0, 0, &[("body", 1.0), ("body.mix", 0.0)]),
        52,
        24_000,
    );
    assert_ne!(x0, x1);
    assert_eq!(x0, x2, "no mix is no body");
}

#[test]
fn keys_are_spread_by_the_width_and_the_gain_is_in_decibels() {
    let h = voiced_at(SR, 0, 0, &[("out.width", 1.0)]);
    let (l, r) = run(h, &[(0, play(84, 1.0))], 12_000);
    assert!(rms(&r) > 2.0 * rms(&l), "a high key sits to the right");
    let h = voiced_at(SR, 0, 0, &[("out.width", 0.0)]);
    let (l, r) = run(h, &[(0, play(84, 1.0))], 12_000);
    assert_eq!(l, r);
    let level = |g: f32| {
        let h = voiced_at(SR, 0, 0, &[("out.gain", g)]);
        rms(&run(h, &[(0, play(60, 0.5))], 12_000).0)
    };
    assert!((db(level(-6.0) / level(0.0)) + 6.0).abs() < 0.2);
}

#[test]
fn a_note_struck_again_excites_the_same_voice_and_voices_are_limited_and_stolen() {
    let probe = Arc::new(Probe::default());
    let mut dev = PhysicalModel::new();
    dev.probe = Some(probe.clone());
    let mut h = DeviceHarness::new(Box::new(dev), SR);
    for key in [48, 52, 55] {
        h.push_note("notes_in", on(0, key, 1.0));
    }
    h.render(2, &OUT);
    assert_eq!(probe.keys(), vec![48, 52, 55]);
    h.push_note("notes_in", on(0, 52, 0.5));
    h.render(2, &OUT);
    assert_eq!(
        probe.keys(),
        vec![48, 52, 55],
        "a repeated key takes no new voice"
    );

    // With two voices, a third key steals the oldest.
    let probe = Arc::new(Probe::default());
    let mut dev = PhysicalModel::new();
    dev.probe = Some(probe.clone());
    let mut h = DeviceHarness::new(Box::new(dev), SR);
    h.set_param("voices", 2.0);
    for (i, key) in [48u8, 52, 55].into_iter().enumerate() {
        h.push_note("notes_in", on(0, key, 1.0));
        h.render(1 + i, &OUT);
    }
    h.render(4, &OUT);
    assert_eq!(probe.keys(), vec![52, 55]);
}

#[test]
fn a_stolen_voice_fades_out_without_a_click() {
    let mut h = fresh();
    h.set_param("voices", 1.0);
    h.set_param("res.decay", 20_000.0);
    h.push_note("notes_in", on(0, 48, 1.0));
    let mut out = h.render(60, &["out_l"]).remove(0);
    h.push_note("notes_in", on(0, 72, 1.0));
    out.extend(h.render(60, &["out_l"]).remove(0));
    // The old note fades over 2 ms (96 samples) before the new one starts.
    let step = max_step(&out[BATCH * 60 - 200..BATCH * 60 + 90]);
    assert!(step < 0.05, "step {step}");
    assert!(out.iter().all(|s| s.is_finite()));
}

#[test]
fn the_controllers_work_as_on_the_other_instruments() {
    let steady = || {
        let mut h = fresh();
        set(&mut h, &[("res.decay", 20_000.0), ("res.release", 20.0)]);
        h
    };
    assert_sustain_pedal(steady, &OUT, 48);
    assert_volume_and_expression(steady, &OUT, 48);
    assert_bend_range(steady, &OUT, 48);
}

#[test]
fn it_is_deterministic_and_the_seed_changes_the_noise() {
    let render = |seed: u64| -> Vec<f32> {
        let mut h = DeviceHarness::with_options(Box::new(PhysicalModel::new()), SR, 120.0, seed);
        h.push_note("notes_in", on(0, 55, 0.8));
        h.render(40, &["out_l"]).remove(0)
    };
    assert_eq!(render(1), render(1));
    assert_ne!(render(1), render(2));
}

#[test]
fn the_output_is_the_same_wherever_the_events_fall_in_the_batches() {
    // The control steps are aligned to the sample count, so a note at a given frame sounds the
    // same however the host cut the render before it.
    let a = run(
        fresh(),
        &[(0, play(50, 1.0)), (3_000, play(57, 0.7))],
        12_000,
    );
    let b = run(
        fresh(),
        &[(0, play(50, 1.0)), (3_000, play(57, 0.7))],
        12_288,
    );
    assert_eq!(a.0[..12_000], b.0[..12_000]);
}

#[test]
fn it_rests_after_the_last_voice_and_a_skipped_batch_is_the_same_as_a_run_one() {
    let mut h = fresh();
    set(
        &mut h,
        &[("res.decay", 400.0), ("res.release", 100.0), ("body", 1.0)],
    );
    assert!(!h.device().quiescent(), "not before the first batch");
    h.render(1, &OUT);
    assert!(h.device().quiescent(), "a fresh device is at rest");
    h.push_note("notes_in", on(0, 60, 1.0));
    h.push_note("notes_in", off(60, 60));
    h.render(1, &OUT);
    assert!(!h.device().quiescent(), "a voice sounds");
    let mut rested_at = None;
    for b in 0..3_000 {
        h.render(1, &OUT);
        if h.device().quiescent() && rested_at.is_none() {
            rested_at = Some(b);
        }
    }
    let at = rested_at.expect("it comes to rest");
    assert!(
        at * BATCH > 24_000,
        "after the body had time to ring out: {at}"
    );
    // A param change wakes it for a batch.
    h.set_param("out.gain", -3.0);
    assert!(!h.device().quiescent());
    h.render(20, &OUT);
    assert!(h.device().quiescent());
    // At rest the output is exactly +0.0.
    let o = h.render(1, &OUT);
    assert!(o.iter().all(|c| c.iter().all(|x| x.to_bits() == 0)));
}

fn off(offset: u16, key: u8) -> NoteEvent {
    crate::test_support::off(offset, key)
}
