//! The spectral (FFT) vocoder stage: the carrier's spectrum shaped by the modulator's spectral
//! envelope.
//!
//! # Method
//!
//! A frame of `n` samples (1024 at 48 kHz, longer at higher rates) is analysed every `n / 4`
//! samples with a Hann window. Per frame:
//!
//! 1. The modulator and the two carrier channels are transformed (two complex FFTs, the
//!    modulator and the left carrier sharing one).
//! 2. The modulator's log magnitude is smoothed by **cepstral liftering**: its cepstrum is cut
//!    at `q` coefficients with a raised-cosine taper (the `resolution`: few coefficients give a
//!    broad vowel-like envelope, many follow the detail), and the smoothing runs twice, the
//!    second time on the larger of the spectrum and the first smoothing, so the envelope rides
//!    on the harmonics of a voice instead of sinking between them.
//! 3. The `formant` shift moves the envelope along the frequency axis by a ratio (the envelope
//!    is read at `f / ratio`), leaving the carrier's pitch where it is.
//! 4. Each bin has a follower with the attack and release times of the vocoder (one step per
//!    frame), and the carrier's bins are scaled by the envelope.
//! 5. The two carrier channels are transformed back together and overlap-added.
//!
//! The gain of a bin is the envelope in "white noise" units: a modulator of white noise with
//! an rms of `s` scales the carrier by `s` at every frequency. The latency is the frame length
//! ([`SpectralVocoder::latency_frames`]).
//!
//! The FFT is the one of [`crate::spectral`] (twiddles from the deterministic sine), the
//! logarithm and the exponential are the deterministic ones: the result is bit-identical on
//! every platform. Everything is allocated in [`SpectralVocoder::new`]; processing never
//! allocates.

use crate::det_trig::cos_cycles;
use crate::spectral::{Fft, frame_for_rate};
use crate::{exp2_det, flush_denormal, log2_det};

/// The frame length asked for at 48 kHz.
pub const BASE_FRAME: usize = 1024;
/// Fewest lifter coefficients (the broadest envelope).
pub const MIN_LIFTER: usize = 8;
/// The resolution of a new stage.
pub const DEFAULT_RESOLUTION: f32 = 0.6;
/// Largest formant shift in semitones each way.
pub const MAX_SHIFT_SEMITONES: f32 = 12.0;
/// Overlap-add gain of four Hann-squared windows.
const OLA_GAIN: f32 = 1.5;
/// The least magnitude the logarithm sees (about -140 dB).
const FLOOR: f32 = 1.0e-7;
/// Passes of the cepstral smoothing (the second one rides the peaks).
const PASSES: usize = 2;
/// Log offset (natural log) that puts the envelope of a noise at its rms level: the mean of
/// the log of a Rayleigh magnitude lies 0.2886 below the log of its rms.
const LOG_BIAS: f32 = 0.03;

/// The stage. See the module documentation.
#[derive(Debug, Clone)]
pub struct SpectralVocoder {
    sample_rate: f32,
    n: usize,
    hop: usize,
    fft: Fft,
    window: Vec<f32>,
    /// `1 / sqrt(sum of the squared window)`: a bin magnitude to a white-noise level.
    norm: f32,
    ring: [Vec<f32>; 3],
    acc: [Vec<f32>; 2],
    re: Vec<f32>,
    im: Vec<f32>,
    /// The carrier spectra, real and imaginary parts: left, right.
    car: [[Vec<f32>; 2]; 2],
    log_mag: Vec<f32>,
    smooth: Vec<f32>,
    follow: Vec<f32>,
    taper: Vec<f32>,
    lifter: usize,
    ratio: f32,
    attack: f32,
    release: f32,
    t: usize,
}

impl SpectralVocoder {
    /// A stage for `sample_rate` with the default settings. Allocates.
    pub fn new(sample_rate: f32) -> Self {
        let n = frame_for_rate(sample_rate, BASE_FRAME);
        let bins = n / 2 + 1;
        let window: Vec<f32> = (0..n)
            .map(|i| {
                let s = crate::det_trig::sin_cycles(i as f64 / (2.0 * n as f64));
                (s * s) as f32
            })
            .collect();
        let energy: f32 = window.iter().map(|w| w * w).sum();
        let mut me = Self {
            sample_rate,
            n,
            hop: n / 4,
            fft: Fft::new(n),
            window,
            norm: 1.0 / energy.sqrt(),
            ring: std::array::from_fn(|_| vec![0.0; n]),
            acc: [vec![0.0; n], vec![0.0; n]],
            re: vec![0.0; n],
            im: vec![0.0; n],
            car: std::array::from_fn(|_| std::array::from_fn(|_| vec![0.0; bins])),
            log_mag: vec![0.0; bins],
            smooth: vec![0.0; bins],
            follow: vec![0.0; bins],
            taper: vec![0.0; bins],
            lifter: 0,
            ratio: 1.0,
            attack: 1.0,
            release: 0.1,
            t: 0,
        };
        me.set_resolution(DEFAULT_RESOLUTION);
        me
    }

    /// The latency in samples: the frame length.
    pub fn latency_frames(&self) -> u32 {
        self.n as u32
    }

    /// The most lifter coefficients: a quarter of the frame.
    fn max_lifter(&self) -> usize {
        self.n / 4
    }

    /// The number of lifter coefficients the current resolution gives.
    pub fn lifter(&self) -> usize {
        self.lifter
    }

    /// Sets the envelope resolution `0..=1`: the number of cepstral coefficients runs from
    /// [`MIN_LIFTER`] to a quarter of the frame on a logarithmic scale.
    pub fn set_resolution(&mut self, resolution: f32) {
        let r = if resolution.is_finite() {
            resolution.clamp(0.0, 1.0)
        } else {
            DEFAULT_RESOLUTION
        };
        let span = log2_det(self.max_lifter() as f32 / MIN_LIFTER as f32);
        let q = (MIN_LIFTER as f32 * exp2_det(r * span)).round() as usize;
        let q = q.clamp(MIN_LIFTER, self.max_lifter());
        if q != self.lifter {
            self.lifter = q;
            for (d, w) in self.taper.iter_mut().enumerate() {
                *w = if d <= q {
                    0.5 * (1.0 + cos_cycles(d as f64 / (2.0 * (q + 1) as f64)) as f32)
                } else {
                    0.0
                };
            }
        }
    }

    /// Sets the formant shift in semitones (`-12..=12`): the envelope moves up for a positive
    /// value.
    pub fn set_formant(&mut self, semitones: f32) {
        let s = if semitones.is_finite() {
            semitones.clamp(-MAX_SHIFT_SEMITONES, MAX_SHIFT_SEMITONES)
        } else {
            0.0
        };
        self.ratio = exp2_det(s / 12.0);
    }

    /// Sets the follower times in ms (one step per frame).
    pub fn set_times(&mut self, attack_ms: f32, release_ms: f32) {
        let step_ms = self.hop as f32 * 1000.0 / self.sample_rate;
        let pole = |ms: f32| 1.0 - exp2_det(-step_ms / ms.max(0.01) * std::f32::consts::LOG2_E);
        self.attack = pole(attack_ms);
        self.release = pole(release_ms);
    }

    /// Clears the rings, the overlap-add buffers and the followers.
    pub fn reset(&mut self) {
        for r in &mut self.ring {
            r.fill(0.0);
        }
        for a in &mut self.acc {
            a.fill(0.0);
        }
        self.follow.fill(0.0);
        self.t = 0;
    }

    /// Processes one sample of the modulator and of the stereo carrier; the output is the
    /// result for the input of `latency_frames()` samples ago. Non-finite input counts as 0.
    #[inline]
    pub fn process(&mut self, modulator: f32, carrier_l: f32, carrier_r: f32) -> (f32, f32) {
        let slot = self.t % self.n;
        let out = (self.acc[0][slot], self.acc[1][slot]);
        self.acc[0][slot] = 0.0;
        self.acc[1][slot] = 0.0;
        let clean = |x: f32| if x.is_finite() { x } else { 0.0 };
        self.ring[0][slot] = clean(modulator);
        self.ring[1][slot] = clean(carrier_l);
        self.ring[2][slot] = clean(carrier_r);
        self.t += 1;
        if self.t.is_multiple_of(self.hop) {
            self.frame_step();
        }
        if self.t >= 2 * self.n {
            self.t -= self.n; // keeps `t % n` and `t % hop` unchanged
        }
        out
    }

    /// The cepstral smoothing of `log_mag` into `smooth`.
    fn smooth_log_spectrum(&mut self) {
        let n = self.n;
        let bins = n / 2 + 1;
        let q = self.lifter;
        for pass in 0..PASSES {
            for k in 0..bins {
                let v = if pass == 0 {
                    self.log_mag[k]
                } else {
                    self.log_mag[k].max(self.smooth[k])
                };
                self.re[k] = v;
                if k != 0 && k != n / 2 {
                    self.re[n - k] = v;
                }
            }
            self.im.fill(0.0);
            self.fft.inverse(&mut self.re, &mut self.im);
            for i in 0..n {
                let d = i.min(n - i);
                self.re[i] = if d <= q {
                    self.re[i] * self.taper[d]
                } else {
                    0.0
                };
            }
            self.im.fill(0.0);
            self.fft.forward(&mut self.re, &mut self.im);
            self.smooth[..bins].copy_from_slice(&self.re[..bins]);
        }
    }

    /// Analyses the newest `n` samples, shapes the carrier and overlap-adds the result.
    fn frame_step(&mut self) {
        let n = self.n;
        let bins = n / 2 + 1;
        let start = self.t % n; // the oldest sample of the frame
        // The modulator and the left carrier in one transform.
        for i in 0..n {
            let k = (start + i) % n;
            let w = self.window[i];
            self.re[i] = self.ring[0][k] * w;
            self.im[i] = self.ring[1][k] * w;
        }
        self.fft.forward(&mut self.re, &mut self.im);
        let mut peak = 0.0f32;
        for k in 0..bins {
            let m = (n - k) % n;
            let (zr, zi) = (self.re[k], self.im[k]);
            let (cr, ci) = (self.re[m], -self.im[m]);
            let (mr, mi) = (0.5 * (zr + cr), 0.5 * (zi + ci));
            self.car[0][0][k] = 0.5 * (zi - ci);
            self.car[0][1][k] = -0.5 * (zr - cr);
            let mag = (mr * mr + mi * mi).sqrt() * self.norm;
            peak = peak.max(mag);
            self.log_mag[k] = log2_det(mag.max(FLOOR)) * std::f32::consts::LN_2;
        }
        // The right carrier.
        for i in 0..n {
            let k = (start + i) % n;
            self.re[i] = self.ring[2][k] * self.window[i];
        }
        self.im.fill(0.0);
        self.fft.forward(&mut self.re, &mut self.im);
        self.car[1][0][..bins].copy_from_slice(&self.re[..bins]);
        self.car[1][1][..bins].copy_from_slice(&self.im[..bins]);

        // The envelope, moved by the formant ratio, into the followers.
        if peak > 0.0 {
            self.smooth_log_spectrum();
        }
        let top = (bins - 1) as f32;
        for k in 0..bins {
            let src = (k as f32 / self.ratio).min(top);
            let i0 = src as usize;
            let i1 = (i0 + 1).min(bins - 1);
            let f = src - i0 as f32;
            let target = if peak > 0.0 {
                let s = self.smooth[i0] * (1.0 - f) + self.smooth[i1] * f + LOG_BIAS;
                exp2_det(s * std::f32::consts::LOG2_E)
            } else {
                0.0
            };
            let c = if target > self.follow[k] {
                self.attack
            } else {
                self.release
            };
            self.follow[k] = flush_denormal(self.follow[k] + (target - self.follow[k]) * c);
        }

        // Shape and repack: Z' = Y_L + j Y_R, Z'[N-k] = conj Y_L + j conj Y_R.
        for k in 0..bins {
            let g = self.follow[k];
            let (lr, li) = (self.car[0][0][k] * g, self.car[0][1][k] * g);
            let (rr, ri) = (self.car[1][0][k] * g, self.car[1][1][k] * g);
            self.re[k] = lr - ri;
            self.im[k] = li + rr;
            if k != 0 && k != n / 2 {
                self.re[n - k] = lr + ri;
                self.im[n - k] = rr - li;
            }
        }
        self.fft.inverse(&mut self.re, &mut self.im);
        for i in 0..n {
            let k = (start + i) % n;
            let w = self.window[i] / OLA_GAIN;
            self.acc[0][k] += self.re[i] * w;
            self.acc[1][k] += self.im[i] * w;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{noise, rms};

    const SR: f32 = 48_000.0;

    fn run(v: &mut SpectralVocoder, m: &[f32], c: &[f32]) -> Vec<f32> {
        m.iter()
            .zip(c)
            .map(|(a, b)| v.process(*a, *b, *b).0)
            .collect()
    }

    /// Power of `x` in `lo..hi` Hz, by a Hann-windowed FFT of the last `n` samples.
    fn band_power(x: &[f32], lo: f32, hi: f32) -> f64 {
        let n = 8192.min(x.len().next_power_of_two() / 2);
        let fft = Fft::new(n);
        let tail = &x[x.len() - n..];
        let mut re: Vec<f32> = tail
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos();
                v * w
            })
            .collect();
        let mut im = vec![0.0; n];
        fft.forward(&mut re, &mut im);
        let hz = |k: usize| k as f32 * SR / n as f32;
        (1..n / 2)
            .filter(|k| (lo..hi).contains(&hz(*k)))
            .map(|k| f64::from(re[k] * re[k] + im[k] * im[k]))
            .sum()
    }

    fn db(x: f64) -> f64 {
        10.0 * x.max(1e-30).log10()
    }

    /// Noise shaped by a two-pole lowpass at `hz`: a falling spectrum.
    fn lowpassed(seed: u64, n: usize, hz: f32) -> Vec<f32> {
        let a = 1.0 - (-std::f32::consts::TAU * hz / SR).exp();
        let (mut y1, mut y2) = (0.0f32, 0.0f32);
        noise(seed, n, 1.0)
            .into_iter()
            .map(|x| {
                y1 += (x - y1) * a;
                y2 += (y1 - y2) * a;
                y2
            })
            .collect()
    }

    /// Noise through a resonant peak at `hz` (a two-pole resonator).
    fn resonant(seed: u64, n: usize, hz: f32) -> Vec<f32> {
        let r = 0.97f32;
        let w = std::f32::consts::TAU * hz / SR;
        let (a1, a2) = (-2.0 * r * w.cos(), r * r);
        let (mut y1, mut y2) = (0.0f32, 0.0f32);
        noise(seed, n, 1.0)
            .into_iter()
            .map(|x| {
                let y = x - a1 * y1 - a2 * y2;
                y2 = y1;
                y1 = y;
                y * 0.05
            })
            .collect()
    }

    #[test]
    fn a_silent_modulator_gives_silence() {
        let mut v = SpectralVocoder::new(SR);
        let n = 20_000;
        let out = run(&mut v, &vec![0.0; n], &noise(1, n, 0.5));
        assert!(out.iter().all(|x| x.abs() < 1e-6));
    }

    #[test]
    fn white_noise_modulator_scales_the_carrier_by_its_level() {
        let n = 48_000;
        let mut v = SpectralVocoder::new(SR);
        v.set_times(0.1, 5.0);
        let out = run(&mut v, &noise(2, n, 0.3), &noise(3, n, 0.5));
        let gain = rms(&out[n / 2..]) / rms(&noise(3, n, 0.5)[n / 2..]);
        let expected = rms(&noise(2, n, 0.3)[n / 2..]);
        let err = db(f64::from(gain / expected).powi(2)).abs();
        assert!(err < 2.0, "gain {gain} vs {expected}: {err} dB");
    }

    #[test]
    fn the_modulators_envelope_is_transferred_to_a_flat_carrier() {
        let n = 96_000;
        let mut v = SpectralVocoder::new(SR);
        v.set_times(0.1, 5.0);
        v.set_resolution(0.8);
        let m = lowpassed(4, n, 600.0);
        let out = run(&mut v, &m, &noise(5, n, 0.5));
        // The output tilts as the modulator does: compare the level drop between octave bands.
        let bands = [
            (250.0, 500.0),
            (500.0, 1000.0),
            (2000.0, 4000.0),
            (4000.0, 8000.0),
        ];
        let m_db: Vec<f64> = bands.iter().map(|b| db(band_power(&m, b.0, b.1))).collect();
        let o_db: Vec<f64> = bands
            .iter()
            .map(|b| db(band_power(&out, b.0, b.1)))
            .collect();
        for i in 1..bands.len() {
            let want = m_db[i] - m_db[0];
            let got = o_db[i] - o_db[0];
            assert!((want - got).abs() < 4.0, "band {i}: {want} dB vs {got} dB");
        }
        assert!(o_db[3] < o_db[0] - 20.0, "{o_db:?}");
    }

    #[test]
    fn the_formant_shift_moves_the_envelope_and_the_resolution_sharpens_it() {
        let n = 96_000;
        let m = resonant(6, n, 1_000.0);
        let c = noise(7, n, 0.5);
        let level = |shift: f32, res: f32| {
            let mut v = SpectralVocoder::new(SR);
            v.set_times(0.1, 5.0);
            v.set_formant(shift);
            v.set_resolution(res);
            let out = run(&mut v, &m, &c);
            (
                db(band_power(&out, 700.0, 1_400.0)),
                db(band_power(&out, 1_400.0, 2_800.0)),
            )
        };
        let (low0, high0) = level(0.0, 0.6);
        assert!(low0 > high0 + 3.0, "{low0} {high0}");
        let (low12, high12) = level(12.0, 0.6);
        assert!(high12 > low12 + 3.0, "{low12} {high12}");
        // A broader envelope (lower resolution) is flatter around the peak.
        let (l_lo, h_lo) = level(0.0, 0.0);
        assert!(
            low0 - high0 > l_lo - h_lo,
            "sharper at the higher resolution"
        );
    }

    #[test]
    fn the_latency_reported_is_the_latency_measured() {
        let n = 12_000;
        let mut v = SpectralVocoder::new(SR);
        v.set_times(0.1, 5.0);
        let mut c = vec![0.0; n];
        c[3_000] = 1.0;
        let out = run(&mut v, &noise(8, n, 0.4), &c);
        let peak = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(i, _)| i)
            .unwrap_or(0);
        let measured = peak as i64 - 3_000;
        let reported = i64::from(v.latency_frames());
        assert!((measured - reported).abs() <= 2, "{measured} vs {reported}");
    }

    #[test]
    fn the_output_is_deterministic_and_finite_for_any_settings() {
        let n = 20_000;
        let go = || {
            let mut v = SpectralVocoder::new(SR);
            let (m, c) = (noise(9, n, 1.0), noise(10, n, 1.0));
            let mut out = Vec::new();
            for (i, (a, b)) in m.iter().zip(&c).enumerate() {
                if i % 997 == 0 {
                    v.set_resolution((i / 997 % 5) as f32 / 4.0);
                    v.set_formant((i / 997) as f32 - 6.0);
                }
                out.push(v.process(*a, *b, *a));
            }
            out
        };
        let (a, b) = (go(), go());
        assert!(a.iter().all(|(l, r)| l.is_finite() && r.is_finite()));
        assert!(
            a.iter()
                .zip(&b)
                .all(|(x, y)| x.0.to_bits() == y.0.to_bits() && x.1.to_bits() == y.1.to_bits())
        );
        let mut v = SpectralVocoder::new(SR);
        assert!(v.process(f32::NAN, f32::INFINITY, 1.0).0.is_finite());
    }
}
