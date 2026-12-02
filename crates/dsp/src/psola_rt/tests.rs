//! Tests of the streaming PSOLA engine on synthetic voiced signals.
#![allow(clippy::float_cmp)]

use super::*;
use crate::pitch_rt::RtPitch;

const SR: f32 = 48_000.0;

/// A vowel: a pulse train at `f0` (optionally gliding to `f0_end`) through two resonators.
fn vowel(f0: f64, f0_end: f64, formants: [(f64, f64); 2], frames: usize) -> Vec<f32> {
    let sr = f64::from(SR);
    let coeffs: Vec<(f64, f64, f64)> = formants
        .iter()
        .map(|(f, bw)| {
            let r = (-std::f64::consts::PI * bw / sr).exp();
            let theta = std::f64::consts::TAU * f / sr;
            (2.0 * r * theta.cos(), -r * r, 1.0 - r)
        })
        .collect();
    let mut state = [[0.0f64; 2]; 2];
    let mut phase = 0.0f64;
    let mut out = Vec::with_capacity(frames);
    for n in 0..frames {
        let f = f0 + (f0_end - f0) * n as f64 / frames as f64;
        phase += f / sr;
        let mut x = 0.0;
        if phase >= 1.0 {
            phase -= 1.0;
            x = 1.0;
        }
        let mut y = x;
        for (k, (a1, a2, g)) in coeffs.iter().enumerate() {
            let v = g * y + a1 * state[k][0] + a2 * state[k][1];
            state[k][1] = state[k][0];
            state[k][0] = v;
            y = v;
        }
        out.push(y as f32);
    }
    let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    out.iter().map(|v| v * 0.5 / peak).collect()
}

fn run(e: &mut RtPsola, x: &[f32], ctl: &mut dyn Retarget) -> Vec<f32> {
    let mut y = Vec::with_capacity(x.len());
    let mut ol = [0.0f32; MAX_BLOCK];
    let mut or = [0.0f32; MAX_BLOCK];
    for chunk in x.chunks(MAX_BLOCK) {
        let n = chunk.len();
        e.process(chunk, chunk, &mut ol[..n], &mut or[..n], ctl);
        y.extend_from_slice(&ol[..n]);
    }
    y
}

fn pitch_of(y: &[f32]) -> f64 {
    let mut t = RtPitch::new(SR, 70.0, 1_600.0);
    let mut last = 0.0;
    for chunk in y.chunks(256) {
        t.push(chunk);
        if chunk.len() == 256 {
            let e = t.analyse();
            if e.period > 0.0 {
                last = f64::from(SR) / f64::from(e.period);
            }
        }
    }
    last
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

/// The magnitude-weighted centroid of the spectrum between 200 and 3500 Hz.
fn centroid(y: &[f32]) -> f64 {
    let m = crate::test_util::spectrum(y);
    let (mut num, mut den) = (0.0, 0.0);
    for (k, v) in m.iter().enumerate() {
        let hz = k as f64 * f64::from(SR) / y.len() as f64;
        if (200.0..3_500.0).contains(&hz) {
            num += hz * v;
            den += v;
        }
    }
    num / den
}

const A: [(f64, f64); 2] = [(800.0, 90.0), (2_400.0, 160.0)];

#[test]
fn the_latency_follows_the_lowest_pitch_and_the_rate() {
    assert_eq!(latency_for(48_000.0, 70.0), 2_058 + 64 + 8);
    let e = RtPsola::new(SR, 130.0, 1_000.0);
    assert_eq!(e.latency(), latency_for(SR, 130.0));
    assert!(latency_for(96_000.0, 130.0) > latency_for(48_000.0, 130.0));
}

#[test]
fn at_ratio_one_the_sound_comes_back_delayed_by_the_latency() {
    let x = vowel(140.0, 140.0, A, 48_000);
    let mut e = RtPsola::new(SR, 110.0, 1_000.0);
    let d = e.latency();
    let y = run(&mut e, &x, &mut FixedRatio(1.0));
    let mut worst = 0.0f32;
    for n in 12_000..x.len() {
        worst = worst.max((y[n] - x[n - d]).abs());
    }
    assert!(worst < 1.0e-4, "worst {worst}");
    // Before the first sample has gone through, silence.
    assert!(y[..d].iter().all(|v| *v == 0.0));
}

#[test]
fn a_fixed_ratio_moves_the_pitch_by_that_ratio() {
    for (f0, ratio) in [(150.0, 1.5), (220.0, 0.8), (180.0, 1.06), (300.0, 0.94)] {
        let x = vowel(f0, f0, A, 48_000);
        let mut e = RtPsola::new(SR, 110.0, 1_000.0);
        let y = run(&mut e, &x, &mut FixedRatio(ratio as f32));
        let got = pitch_of(&y[24_000..]);
        let want = f0 * ratio;
        assert!(
            cents(got, want).abs() < 12.0,
            "{f0} Hz x {ratio}: {got} Hz, wanted {want}"
        );
    }
}

#[test]
fn preserved_formants_keep_the_envelope_and_unpreserved_ones_follow_the_pitch() {
    let x = vowel(130.0, 130.0, A, 96_000);
    let want = centroid(&x[48_000..96_000]);
    let ratio = 1.5;
    let mut kept = RtPsola::new(SR, 110.0, 1_000.0);
    kept.set_preserve(1.0);
    let y_kept = run(&mut kept, &x, &mut FixedRatio(ratio));
    let mut moved = RtPsola::new(SR, 110.0, 1_000.0);
    moved.set_preserve(0.0);
    let y_moved = run(&mut moved, &x, &mut FixedRatio(ratio));
    let c_kept = centroid(&y_kept[48_000..96_000]);
    let c_moved = centroid(&y_moved[48_000..96_000]);
    assert!(
        (c_kept / want - 1.0).abs() < 0.12,
        "kept {c_kept} vs {want}"
    );
    assert!(c_moved / want > 1.25, "moved {c_moved} vs {want}");
}

#[test]
fn a_glide_is_followed_and_the_run_is_repeatable() {
    let x = vowel(130.0, 200.0, A, 96_000);
    let mut a = RtPsola::new(SR, 110.0, 1_000.0);
    let ya = run(&mut a, &x, &mut FixedRatio(1.25));
    let mut b = RtPsola::new(SR, 110.0, 1_000.0);
    let yb = run(&mut b, &x, &mut FixedRatio(1.25));
    assert!(ya.iter().zip(&yb).all(|(p, q)| p.to_bits() == q.to_bits()));
    let end = pitch_of(&ya[80_000..]);
    assert!(cents(end, 200.0 * 1.25).abs() < 60.0, "{end}");
}

#[test]
fn silence_stays_silent_and_the_dry_mix_is_the_delayed_input() {
    let mut e = RtPsola::new(SR, 110.0, 1_000.0);
    let y = run(&mut e, &vec![0.0; 9_600], &mut FixedRatio(1.3));
    assert!(y.iter().all(|v| *v == 0.0));

    let x = vowel(150.0, 150.0, A, 24_000);
    let mut e = RtPsola::new(SR, 110.0, 1_000.0);
    e.set_mix(0.0);
    let d = e.latency();
    let y = run(&mut e, &x, &mut FixedRatio(1.4));
    for n in d..x.len() {
        assert_eq!(y[n].to_bits(), x[n - d].to_bits(), "frame {n}");
    }
}

#[test]
fn noise_that_is_not_voiced_passes_unchanged() {
    let mut seed = 99u32;
    let x: Vec<f32> = (0..48_000)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            0.2 * ((seed >> 8) as f32 / 8_388_608.0 - 1.0)
        })
        .collect();
    let mut e = RtPsola::new(SR, 110.0, 1_000.0);
    let d = e.latency();
    let y = run(&mut e, &x, &mut FixedRatio(1.3));
    let same = (d..x.len())
        .filter(|n| (y[*n] - x[*n - d]).abs() < 1.0e-6)
        .count();
    assert!(same * 10 > (x.len() - d) * 9, "{same} of {}", x.len() - d);
}

#[test]
fn the_formants_move_on_their_own_without_the_pitch() {
    let x = vowel(150.0, 150.0, A, 96_000);
    let want = centroid(&x[48_000..96_000]);
    for (factor, up) in [(1.4f32, true), (0.75, false)] {
        let mut e = RtPsola::new(SR, 110.0, 1_000.0);
        e.set_formant_ratio(factor);
        let y = run(&mut e, &x, &mut FixedRatio(1.0));
        let got = pitch_of(&y[48_000..]);
        assert!(cents(got, 150.0).abs() < 15.0, "pitch {got}");
        let c = centroid(&y[48_000..96_000]);
        if up {
            assert!(c / want > 1.15, "up: {c} vs {want}");
        } else {
            assert!(c / want < 0.9, "down: {c} vs {want}");
        }
    }
}
