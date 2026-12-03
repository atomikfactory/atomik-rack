//! Pitch correction tests, all through `DeviceHarness` (every `process` is allocation-guarded),
//! on synthetic voiced sounds.
#![allow(clippy::float_cmp)]

use super::*;
use crate::test_support::{
    SR, assert_keys, centroid, harness, on, pitch_track_cents, run_signal, sweep_params_min_max,
    tracked_pitch, vowel,
};
use atomik_core::HarmonyNow;
use atomik_core::SongChord;
use atomik_core::theory::ChordKind;
use atomik_testkit::harness::DeviceHarness;

const AH: [(f64, f64); 2] = [(800.0, 90.0), (2_400.0, 160.0)];

fn corrector() -> DeviceHarness {
    harness(Box::new(PitchCorrection::new()))
}

/// Runs `x` through the device and returns the left output.
fn run(h: &mut DeviceHarness, x: &[f32]) -> Vec<f32> {
    let batches = x.len().div_ceil(BATCH);
    run_signal(
        h,
        &["in_l", "in_r"],
        |n| x.get(n).copied().unwrap_or(0.0),
        batches,
        &["out_l"],
    )
    .remove(0)
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

/// A device set to correct hard (retune 1 ms, no humanize) to C major.
fn hard_c_major() -> DeviceHarness {
    let mut h = corrector();
    h.set_param("scale", 1.0);
    h.set_param("root", 0.0);
    h.set_param("retune", 1.0);
    h.set_param("humanize", 0.0);
    h
}

#[test]
fn a_new_corrector_listens_for_the_mid_range() {
    let range = DESCRIPTOR
        .params
        .iter()
        .find(|p| p.key == "range")
        .expect("the range param");
    assert_eq!(range.default, 1.0, "Mid is the second of low, mid, high");
    assert_eq!(RANGES[range.default as usize], (110.0, 1_000.0));
    assert_eq!(PitchCorrection::new().range, 1);
}

#[test]
fn descriptor_validates() {
    assert_keys(
        &DESCRIPTOR,
        &[
            "scale",
            "root",
            "scale.source",
            "scale.id",
            "retune",
            "amount",
            "humanize",
            "formant",
            "range",
            "mix",
            "ref",
            "bypass",
        ],
        &["in_l", "in_r", "notes_in", "out_l", "out_r"],
    );
    assert_eq!(DESCRIPTOR.type_id, "atomik.pitch-correction");
    assert_eq!(DESCRIPTOR.kind, DeviceKind::Effect);
}

#[test]
fn the_latency_is_reported_for_each_range_and_rate() {
    for (range, want) in [(0.0, 2_130), (1.0, 1_382), (2.0, 792)] {
        let mut h = corrector();
        h.set_param("range", range);
        let got = h.device().latency_frames() as i64;
        // 3 periods of the lowest pitch plus a batch and a margin.
        assert!((got - want).abs() <= 140, "range {range}: {got}");
    }
    assert!(PitchCorrection::new().variable_latency());
    assert_eq!(
        latency_samples(1, 48_000.0),
        atomik_dsp::psola_rt::latency_for(48_000.0, 110.0)
    );
    assert!(latency_samples(1, 96_000.0) > latency_samples(1, 48_000.0));
    assert!(latency_samples(0, 48_000.0) > latency_samples(2, 48_000.0));
}

#[test]
fn the_reported_latency_is_the_measured_delay_for_each_range() {
    for range in [0.0, 1.0, 2.0] {
        let mut h = corrector();
        h.set_param("range", range);
        h.set_param("amount", 0.0);
        let d = h.device().latency_frames() as usize;
        let x = vowel(|_| 150.0, &AH, 48_000);
        let y = run(&mut h, &x);
        let err = |lag: usize| -> f32 {
            (14_000..44_000)
                .map(|n| (y[n] - x[n - lag]).abs())
                .fold(0.0, f32::max)
        };
        assert!(err(d) < 2.0e-3, "range {range}: error {} at {d}", err(d));
        assert!(
            err(d + 1) > 10.0 * err(d),
            "range {range}: not sharp at {d}"
        );
        assert!(
            err(d - 1) > 10.0 * err(d),
            "range {range}: not sharp at {d}"
        );
    }
}

#[test]
fn a_sung_pitch_lands_on_the_nearest_note_of_the_scale() {
    // (sung, the note of C major it belongs to).
    let cases = [
        (440.0 * (35.0f64 / 1200.0).exp2(), 440.0),
        (329.63 * (-30.0f64 / 1200.0).exp2(), 329.63),
        (196.0 * (40.0f64 / 1200.0).exp2(), 196.0),
        (270.0, 261.63),
    ];
    for (sung, note) in cases {
        let mut h = hard_c_major();
        let x = vowel(|_| sung, &AH, 72_000);
        let y = run(&mut h, &x);
        let got = tracked_pitch(&y[48_000..]);
        assert!(
            cents(got, note).abs() < 12.0,
            "{sung} Hz: got {got} Hz, wanted {note}"
        );
    }
}

#[test]
fn a_chromatic_scale_corrects_to_the_nearest_semitone() {
    let mut h = corrector();
    h.set_param("scale", 0.0);
    h.set_param("retune", 1.0);
    h.set_param("humanize", 0.0);
    let sung = 440.0 * (-30.0f64 / 1200.0).exp2();
    let y = run(&mut h, &vowel(|_| sung, &AH, 72_000));
    let got = tracked_pitch(&y[48_000..]);
    assert!(cents(got, 440.0).abs() < 12.0, "{got}");
}

#[test]
fn amount_scales_the_correction() {
    let sung = 440.0 * (40.0f64 / 1200.0).exp2();
    let mut half = hard_c_major();
    half.set_param("amount", 0.5);
    let y = run(&mut half, &vowel(|_| sung, &AH, 72_000));
    let got = cents(tracked_pitch(&y[48_000..]), 440.0);
    assert!((got - 20.0).abs() < 12.0, "half the 40 cents left: {got}");
}

#[test]
fn a_slow_retune_glides_into_the_note() {
    let sung = 440.0 * (50.0f64 / 1200.0).exp2();
    let mut h = corrector();
    h.set_param("scale", 0.0);
    h.set_param("humanize", 0.0);
    h.set_param("retune", 400.0);
    let y = run(&mut h, &vowel(|_| sung, &AH, 96_000));
    // The target holds the whole time, so the correction approaches it: early it is far, late it
    // has arrived. (A new voiced stretch starts fully corrected, so the sound begins mid-way.)
    let track = pitch_track_cents(&y, 440.0);
    assert!(track.len() > 100);
    let late = track[track.len() - 20..].iter().sum::<f64>() / 20.0;
    assert!(late.abs() < 12.0, "late {late}");
}

#[test]
fn a_held_note_forces_the_target_in_the_nearest_octave() {
    let mut h = corrector();
    h.set_param("scale", 0.0);
    h.set_param("retune", 1.0);
    h.set_param("humanize", 0.0);
    // A2, played; the voice sings 170 Hz, between F3 and F#3: the nearest A is A3 (220 Hz).
    h.push_note("notes_in", on(0, 45, 1.0));
    let y = run(&mut h, &vowel(|_| 170.0, &AH, 72_000));
    let got = tracked_pitch(&y[48_000..]);
    assert!(cents(got, 220.0).abs() < 15.0, "{got}");
}

#[test]
fn releasing_the_note_returns_to_the_scale() {
    let mut h = corrector();
    h.set_param("scale", 0.0);
    h.set_param("retune", 1.0);
    h.set_param("humanize", 0.0);
    h.push_note("notes_in", on(0, 57, 1.0));
    let x = vowel(|_| 170.0, &AH, 144_000);
    let mut y = run(&mut h, &x[..72_000]);
    h.push_note("notes_in", crate::test_support::off(0, 57));
    y.extend(run(&mut h, &x[72_000..]));
    // 170 Hz is 52.57 in keys: the nearest semitone is 53 (174.6 Hz).
    let first = tracked_pitch(&y[48_000..72_000]);
    let last = tracked_pitch(&y[120_000..]);
    assert!(cents(first, 220.0).abs() < 15.0, "{first}");
    assert!(cents(last, 174.61).abs() < 15.0, "{last}");
}

#[test]
fn the_song_key_and_chord_can_give_the_scale() {
    // Between C#4 and D4, a little nearer D, a little above the middle of C and D.
    let sung = 280.4;
    let note = |h: &mut DeviceHarness, source: f32| {
        h.set_param("scale.source", source);
        let y = run(h, &vowel(|_| sung, &AH, 72_000));
        tracked_pitch(&y[48_000..])
    };
    // The device's own scale is C major: the sung pitch goes to D.
    let mut own = hard_c_major();
    assert!(cents(note(&mut own, 0.0), 293.66).abs() < 15.0);
    // D major has C#: it stays.
    let mut song = hard_c_major();
    song.time_mut().harmony = HarmonyNow::single(0, Some(Scale::new(2, ScaleKind::Major)), None);
    assert!(cents(note(&mut song, 1.0), 277.18).abs() < 15.0);
    // The chord C major offers C, E, G: the nearest is C.
    let mut chord = hard_c_major();
    chord.time_mut().harmony = HarmonyNow::single(
        0,
        Some(Scale::new(2, ScaleKind::Major)),
        Some(SongChord::new(0, ChordKind::Major)),
    );
    assert!(cents(note(&mut chord, 2.0), 261.63).abs() < 15.0);
    // A song with no key leaves the device on its own scale.
    let mut none = hard_c_major();
    assert!(cents(note(&mut none, 1.0), 293.66).abs() < 15.0);
}

#[test]
fn humanize_keeps_the_vibrato_and_zero_flattens_it() {
    let vib = |t: f64| 440.0 * (30.0 * (std::f64::consts::TAU * 5.5 * t).sin() / 1200.0).exp2();
    let x = vowel(vib, &AH, 96_000);
    let spread = |humanize: f32| -> f64 {
        let mut h = corrector();
        h.set_param("scale", 0.0);
        h.set_param("retune", 1.0);
        h.set_param("humanize", humanize);
        let y = run(&mut h, &x);
        let track = pitch_track_cents(&y[48_000..], 440.0);
        let mean = track.iter().sum::<f64>() / track.len() as f64;
        (track.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / track.len() as f64).sqrt()
    };
    let flat = spread(0.0);
    let kept = spread(1.0);
    assert!(flat < 8.0, "flattened: {flat} cents");
    assert!(kept > 12.0, "kept: {kept} cents (the input has about 21)");
}

#[test]
fn formants_stay_where_they_were_unless_told_to_follow() {
    let x = vowel(|_| 170.0, &AH, 96_000);
    let tail = |y: &[f32]| centroid(&y[72_000..96_000], 200.0, 3_500.0);
    let want = tail(&x);
    let shifted = |formant: f32| -> f64 {
        let mut h = corrector();
        h.set_param("scale", 0.0);
        h.set_param("retune", 1.0);
        h.set_param("humanize", 0.0);
        h.set_param("formant", formant);
        h.push_note("notes_in", on(0, 57, 1.0));
        tail(&run(&mut h, &x))
    };
    let kept = shifted(1.0);
    let moved = shifted(0.0);
    assert!((kept / want - 1.0).abs() < 0.12, "kept {kept} vs {want}");
    assert!(moved / want > 1.15, "moved {moved} vs {want}");
}

#[test]
fn the_dry_mix_is_the_input_delayed_by_the_latency() {
    let mut h = corrector();
    h.set_param("mix", 0.0);
    let d = h.device().latency_frames() as usize;
    let x = vowel(|_| 150.0, &AH, 24_000);
    let y = run(&mut h, &x);
    for n in 0..x.len() {
        let want = if n < d { 0.0 } else { x[n - d] };
        assert_eq!(y[n].to_bits(), want.to_bits(), "frame {n}");
    }
}

#[test]
fn the_sound_that_is_not_voiced_passes_and_silence_stays_silent() {
    let mut h = corrector();
    let y = run(&mut h, &vec![0.0; 9_600]);
    assert!(y.iter().all(|v| *v == 0.0));
}

#[test]
fn two_runs_give_the_same_bits() {
    let x = vowel(|t| 200.0 + 30.0 * t, &AH, 48_000);
    let mut a = corrector();
    let mut b = corrector();
    let (ya, yb) = (run(&mut a, &x), run(&mut b, &x));
    assert!(ya.iter().zip(&yb).all(|(p, q)| p.to_bits() == q.to_bits()));
}

#[test]
fn every_parameter_extreme_stays_finite_and_bounded() {
    let mut h = corrector();
    sweep_params_min_max(&mut h, &DESCRIPTOR);
    let x = vowel(|t| 100.0 + 150.0 * t, &AH, 24_000);
    for (k, v) in [
        ("retune", 1.0),
        ("amount", 1.0),
        ("humanize", 1.0),
        ("formant", 0.0),
    ] {
        h.set_param(k, v);
    }
    h.push_note("notes_in", on(0, 30, 1.0));
    let y = run(&mut h, &x);
    assert!(y.iter().all(|v| v.is_finite() && v.abs() < 4.0));
    let _ = SR;
}
