//! Spectral grains: a stream of short-time spectra of a source, played back as overlapped frames.
//!
//! A [`SpectralLane`] makes one frame of `N` samples every `N/4` samples (periodic Hann analysis
//! and synthesis windows, whose product sums to a constant 1.5 over the four-fold overlap).
//! Each frame is a *spectral grain*: it takes the spectrum of the source at a start the caller
//! chooses (so a position, a scan and a spray move it), keeps the magnitudes and builds the
//! phases itself, as a phase vocoder does.
//!
//! * **Phases.** Two windows of the source, one hop apart, are analysed with one complex FFT
//!   (the first in the real part, the second in the imaginary part). The unit complex number
//!   `X2 conj(X1)` of a bin is how far that partial turns in a hop; the lane multiplies a
//!   running unit phasor per bin by it, so a frame read from the same place of a sustained sound
//!   continues the partials of the frame before: a frozen spectrum sounds as a steady tone, not
//!   as a buzz of repeated grains. No angle is computed (only `+ - * /` and `sqrt`), so the
//!   output is the same bit for bit on every platform.
//! * **Pitch.** The source is read at `step` frames per output frame, like a grain of the
//!   sample engine: a step of 2 is an octave up, with the spectrum moved with it.
//! * **Shift.** `shift_bins` moves every partial up (or down) by that many bins of `rate / N`
//!   Hz, which breaks the harmonic series (a frequency shift, not a transposition). With the
//!   hop at a quarter of the frame, the extra turn per hop is a power of the imaginary unit.
//! * **Blur.** `blur` (0 to 1) smooths the magnitudes over up to 24 bins either side and over
//!   time (frame to frame), which smears the partials into a wash.
//! * **Level.** A frame reproduces the windowed source, so a steady tone keeps its amplitude.
//!
//! Every buffer is allocated by [`SpectralLane::new`]; nothing allocates afterwards.

use std::sync::Arc;

use crate::grain::GrainSource;
use crate::spectral::{Fft, frame_for_rate};

/// The frame length of the lane for a sample rate (1024 up to 60 kHz, 2048 above).
pub fn frame_len(sample_rate: f32) -> usize {
    frame_for_rate(sample_rate, 1_024)
}

/// The most bins the blur reaches either side.
pub const MAX_BLUR_BINS: usize = 24;
/// Overlap-add gain of four Hann-squared windows.
const OLA_GAIN: f32 = 1.5;
/// Below this a bin carries no phase of its own.
const TINY: f32 = 1.0e-20;

/// The shared tables of the lanes of one sample rate: the transform and the window.
#[derive(Debug, Clone)]
pub struct SpectralTables {
    fft: Arc<Fft>,
    window: Arc<[f32]>,
    n: usize,
}

impl SpectralTables {
    /// The tables of a frame of `n` samples (a power of two).
    pub fn new(n: usize) -> Self {
        let window: Vec<f32> = (0..n)
            .map(|i| 0.5 - 0.5 * crate::det_trig::cos_cycles(i as f64 / n as f64) as f32)
            .collect();
        Self {
            fft: Arc::new(Fft::new(n)),
            window: window.into(),
            n,
        }
    }

    /// The frame length.
    pub fn frame(&self) -> usize {
        self.n
    }
}

/// What a frame does to the spectrum it takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpectralParams {
    /// Source frames read per output frame (the pitch ratio; limited to `1/8..=8`).
    pub step: f64,
    /// Smoothing of the magnitudes, `0..=1`.
    pub blur: f32,
    /// Frequency shift in bins (limited to the frame).
    pub shift_bins: i32,
}

/// One stream of spectral grains.
#[derive(Debug, Clone)]
pub struct SpectralLane {
    tables: SpectralTables,
    hop: usize,
    re: Vec<f32>,
    im: Vec<f32>,
    /// The unit turn per hop of each source bin, and the unit phase of the first window.
    turn_re: Vec<f32>,
    turn_im: Vec<f32>,
    first_re: Vec<f32>,
    first_im: Vec<f32>,
    /// The magnitudes of the frame, then smoothed over the bins, and the memory over time.
    mag: Vec<f32>,
    smooth: Vec<f32>,
    memory: Vec<f32>,
    /// The running phasor of each output bin.
    phase_re: Vec<f32>,
    phase_im: Vec<f32>,
    primed: bool,
    ola: Vec<f32>,
    read: usize,
    countdown: usize,
}

impl SpectralLane {
    /// A lane on `tables` (allocates).
    pub fn new(tables: &SpectralTables) -> Self {
        let n = tables.n;
        let bins = n / 2 + 1;
        Self {
            tables: tables.clone(),
            hop: n / 4,
            re: vec![0.0; n],
            im: vec![0.0; n],
            turn_re: vec![0.0; bins],
            turn_im: vec![0.0; bins],
            first_re: vec![0.0; bins],
            first_im: vec![0.0; bins],
            mag: vec![0.0; bins],
            smooth: vec![0.0; bins + 1],
            memory: vec![0.0; bins],
            phase_re: vec![1.0; bins],
            phase_im: vec![0.0; bins],
            primed: false,
            ola: vec![0.0; n],
            read: 0,
            countdown: 0,
        }
    }

    /// Back to the start: nothing sounding, the next sample needs a frame.
    pub fn reset(&mut self) {
        self.ola.fill(0.0);
        self.memory.fill(0.0);
        self.phase_re.fill(1.0);
        self.phase_im.fill(0.0);
        self.primed = false;
        self.read = 0;
        self.countdown = 0;
    }

    /// The frame length, and the hop.
    pub fn frame(&self) -> usize {
        self.tables.n
    }

    /// Whether the next [`SpectralLane::next_sample`] needs a new frame first.
    #[inline]
    pub fn needs_frame(&self) -> bool {
        self.countdown == 0
    }

    /// Makes one frame from `src` read from `start` (frames), and adds it to the output ahead.
    pub fn synthesize(&mut self, src: &GrainSource<'_>, start: f64, p: &SpectralParams) {
        let n = self.tables.n;
        let half = n / 2;
        let step = if p.step.is_finite() {
            p.step.clamp(0.125, 8.0)
        } else {
            1.0
        };
        let hop = self.hop as f64;
        // Two windows one hop apart in the output domain, in one complex transform.
        for i in 0..n {
            let w = self.tables.window[i];
            let (a, b) = (
                src.read(start + i as f64 * step, step),
                src.read(start + (hop + i as f64) * step, step),
            );
            self.re[i] = w * 0.5 * (a.0 + a.1);
            self.im[i] = w * 0.5 * (b.0 + b.1);
        }
        self.tables.fft.forward(&mut self.re, &mut self.im);
        for k in 0..=half {
            let j = (n - k) % n;
            let (zr, zi, yr, yi) = (self.re[k], self.im[k], self.re[j], self.im[j]);
            let (x1r, x1i) = (0.5 * (zr + yr), 0.5 * (zi - yi));
            let (x2r, x2i) = (0.5 * (zi + yi), -0.5 * (zr - yr));
            let m1 = (x1r * x1r + x1i * x1i).sqrt();
            self.mag[k] = m1;
            let (ur, ui) = (x2r * x1r + x2i * x1i, x2i * x1r - x2r * x1i);
            let um = (ur * ur + ui * ui).sqrt();
            if um > TINY {
                self.turn_re[k] = ur / um;
                self.turn_im[k] = ui / um;
            } else {
                self.turn_re[k] = 1.0;
                self.turn_im[k] = 0.0;
            }
            if m1 > TINY {
                self.first_re[k] = x1r / m1;
                self.first_im[k] = x1i / m1;
            } else {
                self.first_re[k] = 1.0;
                self.first_im[k] = 0.0;
            }
        }
        self.blur_magnitudes(p.blur);
        // The output spectrum: bin j takes source bin j - shift.
        let shift = p.shift_bins.clamp(-(half as i32), half as i32);
        let (rot_re, rot_im) = match shift.rem_euclid(4) {
            0 => (1.0f32, 0.0f32),
            1 => (0.0, 1.0),
            2 => (-1.0, 0.0),
            _ => (0.0, -1.0),
        };
        let primed = self.primed;
        for j in 0..=half {
            let k = j as i32 - shift;
            let (mag, tr, ti, fr, fi) = if (0..=half as i32).contains(&k) {
                let k = k as usize;
                (
                    self.smooth[k],
                    self.turn_re[k],
                    self.turn_im[k],
                    self.first_re[k],
                    self.first_im[k],
                )
            } else {
                (0.0, 1.0, 0.0, 1.0, 0.0)
            };
            let (pr, pi) = if primed {
                // The running phasor turns by the bin's turn and the shift's extra turn.
                let (ar, ai) = (
                    self.phase_re[j] * tr - self.phase_im[j] * ti,
                    self.phase_re[j] * ti + self.phase_im[j] * tr,
                );
                (ar * rot_re - ai * rot_im, ar * rot_im + ai * rot_re)
            } else {
                (fr, fi)
            };
            let len = (pr * pr + pi * pi).sqrt();
            let (pr, pi) = if len > TINY {
                (pr / len, pi / len)
            } else {
                (1.0, 0.0)
            };
            self.phase_re[j] = pr;
            self.phase_im[j] = pi;
            self.re[j] = mag * pr;
            self.im[j] = mag * pi;
        }
        self.primed = true;
        self.im[0] = 0.0;
        self.im[half] = 0.0;
        for j in 1..half {
            self.re[n - j] = self.re[j];
            self.im[n - j] = -self.im[j];
        }
        self.tables.fft.inverse(&mut self.re, &mut self.im);
        let scale = 1.0 / OLA_GAIN;
        for i in 0..n {
            let at = (self.read + i) % n;
            self.ola[at] += self.re[i] * self.tables.window[i] * scale;
        }
        self.countdown = self.hop;
    }

    /// The magnitudes smoothed over `blur` of [`MAX_BLUR_BINS`] bins either side (a running
    /// mean) and over time (a one-pole, slower with more blur), into `smooth`.
    fn blur_magnitudes(&mut self, blur: f32) {
        let bins = self.mag.len();
        let blur = if blur.is_finite() {
            blur.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let radius = (blur * MAX_BLUR_BINS as f32).round() as usize;
        if radius == 0 {
            self.smooth[..bins].copy_from_slice(&self.mag);
        } else {
            // Prefix sums in `smooth` (one longer than the bins), then the means.
            let mut sum = 0.0f32;
            self.smooth[0] = 0.0;
            for k in 0..bins {
                sum += self.mag[k];
                self.smooth[k + 1] = sum;
            }
            for k in 0..bins {
                let (lo, hi) = (k.saturating_sub(radius), (k + radius + 1).min(bins));
                self.mag[k] = (self.smooth[hi] - self.smooth[lo]) / (hi - lo) as f32;
            }
            self.smooth[..bins].copy_from_slice(&self.mag);
        }
        // Over time: the memory follows the frame at a rate that falls with the blur.
        let alpha = 1.0 - 0.9 * blur;
        if self.primed && blur > 0.0 {
            for k in 0..bins {
                self.memory[k] += (self.smooth[k] - self.memory[k]) * alpha;
                self.smooth[k] = self.memory[k];
            }
        } else {
            self.memory.copy_from_slice(&self.smooth[..bins]);
        }
    }

    /// The next output sample (call [`SpectralLane::synthesize`] first when
    /// [`SpectralLane::needs_frame`]).
    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        let y = self.ola[self.read];
        self.ola[self.read] = 0.0;
        self.read += 1;
        if self.read == self.ola.len() {
            self.read = 0;
        }
        self.countdown = self.countdown.saturating_sub(1);
        if y.abs() < 1e-20 { 0.0 } else { y }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, sr: f32, n: usize, amp: f32) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / sr).sin())
            .collect()
    }

    /// Plays `seconds` of the lane over `x` frozen at `at`.
    fn play(x: &[f32], at: f64, p: &SpectralParams, sr: f32, seconds: f32) -> Vec<f32> {
        let tables = SpectralTables::new(frame_len(sr));
        let mut lane = SpectralLane::new(&tables);
        let src = GrainSource::mono(x, 0, x.len() as u64);
        (0..(seconds * sr) as usize)
            .map(|_| {
                if lane.needs_frame() {
                    lane.synthesize(&src, at, p);
                }
                lane.next_sample()
            })
            .collect()
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    fn dominant(x: &[f32], sr: f32) -> f32 {
        // A single-bin scan around the expected region: the strongest of a fine grid.
        let n = x.len();
        let mut best = (0.0f32, 0.0f32);
        let mut hz = 40.0f32;
        while hz < 4_000.0 {
            let (mut s, mut c) = (0.0f32, 0.0f32);
            for (i, v) in x.iter().enumerate() {
                let p = std::f32::consts::TAU * hz * i as f32 / sr;
                s += v * p.sin();
                c += v * p.cos();
            }
            let m = (s * s + c * c).sqrt() / n as f32;
            if m > best.1 {
                best = (hz, m);
            }
            hz += 2.0;
        }
        best.0
    }

    #[test]
    fn a_frozen_tone_keeps_its_pitch_and_its_level() {
        let sr = 48_000.0;
        let x = tone(440.0, sr, 48_000, 0.5);
        let p = SpectralParams {
            step: 1.0,
            blur: 0.0,
            shift_bins: 0,
        };
        let y = play(&x, 20_000.0, &p, sr, 1.0);
        let tail = &y[24_000..];
        assert!((peak(tail) - 0.5).abs() < 0.04, "{}", peak(tail));
        assert!((dominant(&tail[..9_600], sr) - 440.0).abs() < 4.0);
        // Steady: no frame is louder than another by much.
        let (lo, hi) = tail
            .chunks(1_024)
            .map(peak)
            .fold((f32::MAX, 0.0f32), |(l, h), v| (l.min(v), h.max(v)));
        assert!(hi < 1.15 * lo, "{lo} {hi}");
    }

    #[test]
    fn the_step_is_a_transposition_and_the_shift_adds_hertz() {
        let sr = 48_000.0;
        let x = tone(300.0, sr, 96_000, 0.5);
        let up = play(
            &x,
            20_000.0,
            &SpectralParams {
                step: 2.0,
                blur: 0.0,
                shift_bins: 0,
            },
            sr,
            1.0,
        );
        assert!((dominant(&up[24_000..33_600], sr) - 600.0).abs() < 8.0);
        // 16 bins of 48000/1024 = 46.875 Hz is 750 Hz.
        let shifted = play(
            &x,
            20_000.0,
            &SpectralParams {
                step: 1.0,
                blur: 0.0,
                shift_bins: 16,
            },
            sr,
            1.0,
        );
        assert!(
            (dominant(&shifted[24_000..33_600], sr) - 1_050.0).abs() < 12.0,
            "{}",
            dominant(&shifted[24_000..33_600], sr)
        );
        let down = play(
            &x,
            20_000.0,
            &SpectralParams {
                step: 1.0,
                blur: 0.0,
                shift_bins: -4,
            },
            sr,
            1.0,
        );
        assert!((dominant(&down[24_000..33_600], sr) - 112.5).abs() < 8.0);
    }

    #[test]
    fn blur_spreads_the_spectrum() {
        let sr = 48_000.0;
        let x = tone(440.0, sr, 48_000, 0.5);
        let at = |blur: f32| {
            let p = SpectralParams {
                step: 1.0,
                blur,
                shift_bins: 0,
            };
            let y = play(&x, 20_000.0, &p, sr, 1.0);
            let tail = &y[24_000..33_600];
            // Energy away from the tone: the level 200 Hz off against the level at it.
            let level = |hz: f32| {
                let (mut s, mut c) = (0.0f32, 0.0f32);
                for (i, v) in tail.iter().enumerate() {
                    let p = std::f32::consts::TAU * hz * i as f32 / sr;
                    s += v * p.sin();
                    c += v * p.cos();
                }
                (s * s + c * c).sqrt()
            };
            level(560.0) / level(440.0)
        };
        assert!(at(1.0) > 3.0 * at(0.0), "{} {}", at(0.0), at(1.0));
    }

    #[test]
    fn it_is_deterministic_and_finite_on_any_source() {
        let sr = 44_100.0;
        let noise: Vec<f32> = (0..30_000u32)
            .map(|i| {
                let x = i.wrapping_mul(2_654_435_761) ^ (i >> 3);
                (x >> 8) as f32 / (1u32 << 24) as f32 * 4.0 - 2.0
            })
            .collect();
        let p = SpectralParams {
            step: 1.7,
            blur: 0.5,
            shift_bins: 7,
        };
        let a = play(&noise, 9_000.0, &p, sr, 0.5);
        let b = play(&noise, 9_000.0, &p, sr, 0.5);
        assert!(a.iter().all(|v| v.is_finite()));
        assert_eq!(
            a.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            b.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        // An empty source is silence.
        let empty = GrainSource::mono(&[], 0, 0);
        let tables = SpectralTables::new(1_024);
        let mut lane = SpectralLane::new(&tables);
        for _ in 0..4_000 {
            if lane.needs_frame() {
                lane.synthesize(&empty, 0.0, &p);
            }
            assert_eq!(lane.next_sample(), 0.0);
        }
    }
}
