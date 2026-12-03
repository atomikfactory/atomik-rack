//! Pitch-synchronous grains: the period of a source around a position, and the pitch mark near
//! it, so that grains one or two periods long can be started in step with the sound they read.
//!
//! * **Period.** [`period_at`] runs the normalised square-difference function (the clarity
//!   measure of the streaming tracker in [`crate::pitch_rt`]) over a window of two of the longest
//!   periods centred on the position. A first pass on a copy decimated to about 12 kHz takes the
//!   first strong peak of the function; a second pass at the full rate looks one decimated step
//!   either side of it and a parabola through the best lag gives the period to a fraction of a
//!   sample. A source that is quiet, or whose best peak is below the clarity floor, has no
//!   period (`None`).
//! * **Pitch mark.** [`mark_near`] is the position of the highest sample within half a period of
//!   a position: a grain centred there starts at the same point of the cycle each time.
//!
//! Nothing allocates (the decimated copy lives on the stack) and only IEEE `+ - * /` are used, so
//! the answers are the same on every platform.

use crate::grain::GrainSource;

/// The lowest pitch searched, in Hz (the longest period, which sizes the window).
pub const MIN_HZ: f32 = 50.0;
/// The highest pitch searched, in Hz.
pub const MAX_HZ: f32 = 1_000.0;
/// The rate of the first pass, about.
const COARSE_HZ: f32 = 12_000.0;
/// Room of the stack copy: two of the longest periods at the coarse rate, with a margin.
const COARSE_MAX: usize = 2 * (COARSE_HZ / MIN_HZ) as usize + 64;
/// Room of the full-rate window: two of the longest periods at 192 kHz.
const FULL_MAX: usize = 8_192;
/// The peak of the normalised function a period must reach.
const CLARITY: f32 = 0.55;
/// A peak counts when it is this share of the highest one (the shortest such peak wins, which
/// keeps an octave error away).
const PEAK_SHARE: f32 = 0.9;
/// Below this mean square a window is silence.
const SILENCE: f32 = 1.0e-8;

/// The mono sample of `src` at `pos` frames: the mean of its two channels.
#[inline]
fn mono(src: &GrainSource<'_>, pos: f64) -> f32 {
    let (l, r) = src.read_linear(pos);
    0.5 * (l + r)
}

/// The normalised square difference of the `n` samples `x` at lag `lag` (`0..n`): 1 for a
/// perfectly periodic signal at that lag, near 0 for none.
fn nsdf(x: &[f32], lag: usize) -> f32 {
    let n = x.len();
    let (mut acf, mut norm) = (0.0f32, 0.0f32);
    for i in 0..n - lag {
        acf += x[i] * x[i + lag];
        norm += x[i] * x[i] + x[i + lag] * x[i + lag];
    }
    if norm <= 0.0 { 0.0 } else { 2.0 * acf / norm }
}

/// The period, in samples of `src`, of the sound around `centre` (a position in frames), or
/// `None` for sound that is quiet or not periodic. `low_hz` and `high_hz` bound the pitch
/// (clamped to [`MIN_HZ`], [`MAX_HZ`]).
pub fn period_at(
    src: &GrainSource<'_>,
    centre: f64,
    sample_rate: f32,
    low_hz: f32,
    high_hz: f32,
) -> Option<f32> {
    if src.is_empty() || sample_rate <= 0.0 || !sample_rate.is_finite() {
        return None;
    }
    let (low, high) = (low_hz.clamp(MIN_HZ, MAX_HZ), high_hz.clamp(MIN_HZ, MAX_HZ));
    let (low, high) = (low.min(high), low.max(high));
    let dec = ((sample_rate / COARSE_HZ).round() as usize).max(1);
    let max_lag = ((sample_rate / low / dec as f32).ceil() as usize).clamp(4, COARSE_MAX / 2 - 1);
    let min_lag = ((sample_rate / high / dec as f32).floor() as usize).clamp(2, max_lag - 1);
    let n = 2 * max_lag;
    let mut x = [0.0f32; COARSE_MAX];
    let x = &mut x[..n];
    let start = centre - (n * dec) as f64 * 0.5;
    let mut energy = 0.0f32;
    for (i, v) in x.iter_mut().enumerate() {
        let at = start + (i * dec) as f64;
        let mut sum = 0.0f32;
        for d in 0..dec {
            sum += mono(src, at + d as f64);
        }
        *v = sum / dec as f32;
        energy += *v * *v;
    }
    if energy / (n as f32) < SILENCE {
        return None;
    }
    // The coarse function over the lags, and its highest value.
    let mut best = 0.0f32;
    let mut curve = [0.0f32; COARSE_MAX / 2];
    #[allow(clippy::needless_range_loop)] // `lag` is the value as well as the index
    for lag in min_lag..=max_lag {
        let v = nsdf(x, lag);
        curve[lag] = v;
        best = best.max(v);
    }
    if best < CLARITY {
        return None;
    }
    // The first local maximum that is nearly as high as the highest.
    let mut coarse = None;
    for lag in min_lag..=max_lag {
        let (a, b, c) = (
            if lag > min_lag { curve[lag - 1] } else { -1.0 },
            curve[lag],
            if lag < max_lag { curve[lag + 1] } else { -1.0 },
        );
        if b >= a && b > c && b >= PEAK_SHARE * best {
            coarse = Some(lag);
            break;
        }
    }
    let lag = coarse?;
    if dec == 1 {
        return Some(refine(&curve, lag, min_lag, max_lag));
    }
    // The fine pass: the full-rate function one coarse step either side of the coarse lag.
    let full = 2 * max_lag * dec;
    let mut y = [0.0f32; FULL_MAX];
    let cap = y.len();
    let m = full.min(cap);
    let y = &mut y[..m];
    let start = centre - m as f64 * 0.5;
    for (i, v) in y.iter_mut().enumerate() {
        *v = mono(src, start + i as f64);
    }
    let centre_lag = lag * dec;
    let lo = centre_lag.saturating_sub(dec).max(1);
    let hi = (centre_lag + dec).min(m / 2);
    if lo + 2 > hi {
        return Some(centre_lag as f32);
    }
    let mut fine = [0.0f32; 64];
    let count = (hi - lo + 1).min(fine.len());
    let (mut top, mut top_at) = (-2.0f32, lo);
    for (j, slot) in fine.iter_mut().enumerate().take(count) {
        *slot = nsdf(y, lo + j);
        if *slot > top {
            top = *slot;
            top_at = lo + j;
        }
    }
    let j = top_at - lo;
    if j == 0 || j + 1 >= count {
        return Some(top_at as f32);
    }
    let (a, b, c) = (fine[j - 1], fine[j], fine[j + 1]);
    let denom = a - 2.0 * b + c;
    let delta = if denom != 0.0 {
        (0.5 * (a - c) / denom).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    Some(top_at as f32 + delta)
}

/// A parabola through the coarse peak at `lag` (the period when there is no decimation).
fn refine(curve: &[f32], lag: usize, min_lag: usize, max_lag: usize) -> f32 {
    if lag <= min_lag || lag >= max_lag {
        return lag as f32;
    }
    let (a, b, c) = (curve[lag - 1], curve[lag], curve[lag + 1]);
    let denom = a - 2.0 * b + c;
    let delta = if denom != 0.0 {
        (0.5 * (a - c) / denom).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    lag as f32 + delta
}

/// The position of the highest sample of `src` within half a `period` of `centre`.
pub fn mark_near(src: &GrainSource<'_>, centre: f64, period: f32) -> f64 {
    let half = (0.5 * period).max(1.0) as i64;
    let base = centre.round();
    let (mut best, mut at) = (f32::MIN, base);
    for d in -half..=half {
        let p = base + d as f64;
        let v = mono(src, p);
        if v > best {
            best = v;
            at = p;
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, sr: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let p = std::f32::consts::TAU * hz * t;
                0.6 * p.sin() + 0.3 * (2.0 * p).sin() + 0.2 * (3.0 * p).sin()
            })
            .collect()
    }

    #[test]
    fn the_period_of_a_harmonic_tone_is_found_at_every_rate() {
        for sr in [44_100.0f32, 48_000.0, 96_000.0] {
            for hz in [90.0f32, 220.0, 440.0, 700.0] {
                let x = tone(hz, sr, 20_000);
                let src = GrainSource::mono(&x, 0, x.len() as u64);
                let p = period_at(&src, 10_000.0, sr, MIN_HZ, MAX_HZ).expect("voiced");
                let want = sr / hz;
                assert!(
                    (p - want).abs() < 0.02 * want,
                    "{hz} Hz at {sr}: {p} not {want}"
                );
            }
        }
    }

    #[test]
    fn silence_and_noise_have_no_period() {
        let zeros = vec![0.0f32; 20_000];
        let src = GrainSource::mono(&zeros, 0, zeros.len() as u64);
        assert!(period_at(&src, 10_000.0, 48_000.0, MIN_HZ, MAX_HZ).is_none());
        let mut state = 12_345u32;
        let noise: Vec<f32> = (0..20_000)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            })
            .collect();
        let src = GrainSource::mono(&noise, 0, noise.len() as u64);
        assert!(period_at(&src, 10_000.0, 48_000.0, MIN_HZ, MAX_HZ).is_none());
    }

    #[test]
    fn the_range_keeps_an_octave_error_away() {
        let x = tone(110.0, 48_000.0, 20_000);
        let src = GrainSource::mono(&x, 0, x.len() as u64);
        let p = period_at(&src, 10_000.0, 48_000.0, 80.0, 400.0).unwrap();
        assert!((p - 48_000.0 / 110.0).abs() < 8.0, "{p}");
    }

    #[test]
    fn the_mark_is_a_peak_and_repeats_every_period() {
        let x = tone(200.0, 48_000.0, 20_000);
        let src = GrainSource::mono(&x, 0, x.len() as u64);
        let period = 48_000.0 / 200.0;
        let a = mark_near(&src, 10_000.0, period);
        let b = mark_near(&src, 10_000.0 + f64::from(period), period);
        assert!(((b - a) - f64::from(period)).abs() <= 1.0, "{a} {b}");
    }
}
