//! Tests of the streaming phase-vocoder shifter.
#![allow(clippy::float_cmp)]

use super::*;

const SR: u32 = 48_000;

fn run(sh: &mut RtShifter, x: &[f32]) -> Vec<f32> {
    let mut y = Vec::with_capacity(x.len());
    let mut ol = [0.0f32; MAX_BLOCK];
    let mut or = [0.0f32; MAX_BLOCK];
    for chunk in x.chunks(MAX_BLOCK) {
        let n = chunk.len();
        sh.process(chunk, chunk, &mut ol[..n], &mut or[..n]);
        y.extend_from_slice(&ol[..n]);
    }
    y
}

fn vowel(f0: f64, frames: usize) -> Vec<f32> {
    let sr = f64::from(SR);
    let coeffs: Vec<(f64, f64, f64)> = [(800.0, 90.0), (2_400.0, 160.0)]
        .iter()
        .map(|(f, bw)| {
            let r = (-std::f64::consts::PI * bw / sr).exp();
            let theta = std::f64::consts::TAU * f / sr;
            (2.0 * r * theta.cos(), -r * r, 1.0 - r)
        })
        .collect();
    let mut state = [[0.0f64; 2]; 2];
    let mut phase = 0.0f64;
    let mut out = Vec::new();
    for _ in 0..frames {
        phase += f0 / sr;
        let mut y = 0.0;
        if phase >= 1.0 {
            phase -= 1.0;
            y = 1.0;
        }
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

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

#[test]
fn the_frame_and_the_latency_follow_the_rate() {
    assert_eq!(latency_for(48_000), 2_048);
    assert_eq!(latency_for(44_100), 2_048);
    assert_eq!(latency_for(96_000), 4_096);
    assert_eq!(RtShifter::new(48_000).latency(), 2_048);
}

#[test]
fn at_ratio_one_the_sound_comes_back_delayed_by_the_latency() {
    let x = vowel(160.0, 48_000);
    let mut sh = RtShifter::new(SR);
    let y = run(&mut sh, &x);
    let d = sh.latency();
    let worst = (12_000..x.len())
        .map(|n| (y[n] - x[n - d]).abs())
        .fold(0.0, f32::max);
    assert!(worst < 5.0e-3, "worst {worst}");
}

#[test]
fn a_tone_moves_by_the_ratio() {
    for st in [7.0f64, -5.0, 12.0, -12.0] {
        let x: Vec<f32> = (0..96_000)
            .map(|n| (0.5 * (std::f64::consts::TAU * 440.0 * n as f64 / 48_000.0).sin()) as f32)
            .collect();
        let mut sh = RtShifter::new(SR);
        sh.set_shift((st / 12.0).exp2(), 1.0, true);
        let y = run(&mut sh, &x);
        let got = crate::test_util::dominant_hz(&y[48_000..96_000], 48_000.0);
        let want = 440.0 * (st / 12.0).exp2();
        assert!(cents(got, want).abs() < 15.0, "{st}: {got} vs {want}");
    }
}

#[test]
fn the_formants_stay_move_with_the_pitch_or_move_on_their_own() {
    let x = vowel(130.0, 144_000);
    let want = centroid(&x[96_000..144_000]);
    let shifted = |ratio: f64, formant: f64, preserve: bool| -> f64 {
        let mut sh = RtShifter::new(SR);
        sh.set_shift(ratio, formant, preserve);
        centroid(&run(&mut sh, &x)[96_000..144_000])
    };
    let kept = shifted(1.5, 1.0, true);
    let followed = shifted(1.5, 1.0, false);
    let moved = shifted(1.0, 1.4, true);
    assert!((kept / want - 1.0).abs() < 0.15, "kept {kept} vs {want}");
    assert!(followed / want > 1.2, "followed {followed} vs {want}");
    assert!(moved / want > 1.15, "moved {moved} vs {want}");
}

#[test]
fn the_same_input_gives_the_same_bits_and_silence_stays_silent() {
    let x = vowel(200.0, 24_000);
    let (mut a, mut b) = (RtShifter::new(SR), RtShifter::new(SR));
    a.set_shift(1.26, 1.0, true);
    b.set_shift(1.26, 1.0, true);
    let (ya, yb) = (run(&mut a, &x), run(&mut b, &x));
    assert!(ya.iter().zip(&yb).all(|(p, q)| p.to_bits() == q.to_bits()));
    let mut s = RtShifter::new(SR);
    s.set_shift(1.5, 1.0, true);
    assert!(run(&mut s, &vec![0.0; 9_600]).iter().all(|v| *v == 0.0));
}
