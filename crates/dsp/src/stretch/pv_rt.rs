//! A streaming phase-vocoder pitch shifter with formant control, for any material (a mix, a
//! chord, a voice), with a fixed latency of one frame. Allocation-free after construction.
//!
//! # How it works
//!
//! Frames of `N` samples (about 43 ms: 2048 at 48 kHz) at a hop of `N / 4`, Hann windows for the
//! analysis and again for the synthesis (the squared windows add up to a constant 1.5, divided
//! out), per channel.
//!
//! 1. **Analysis.** The windowed frame is transformed; each bin gives a magnitude and a phase.
//!    The phase advance since the last frame, less what a bin-centred sinusoid would advance, is
//!    the bin's deviation from its centre, so the true frequency of what the bin hears is known
//!    to a fraction of a bin.
//! 2. **Formants.** The spectral envelope of the frame is found by cepstral liftering (the same
//!    as the offline tonal engine, see [`super::formant`]). With a pitch ratio `r` and a formant
//!    factor `s`, bin `k` is multiplied by `E(k r / s) / E(k)` before it moves, so after it has
//!    moved to bin `k r` the envelope there is `E(f / s)`: `s = 1` keeps the formants where they
//!    were, `s = r` lets them follow the pitch (no correction at all).
//! 3. **Shift.** Bin `k` moves to bin `round(k r)` with its frequency multiplied by `r`;
//!    bins that meet add their magnitudes and the strongest gives the frequency.
//! 4. **Synthesis.** Each bin's phase accumulates the advance its frequency asks for, the frame
//!    is transformed back, windowed and overlap-added.
//!
//! With `r = 1`, no formant move and the phases started from the analysis, the output is the
//! input (to the accuracy of the deterministic arctangent). The first frame starts every phase
//! from the analysis.
//!
//! # Delay
//!
//! The output lags the input by exactly `N` frames: [`RtShifter::latency`].
//!
//! Only IEEE `+ - * /`, `sqrt`, `round` and this crate's deterministic arctangent, sine, cosine,
//! `log2` and `exp2` are used, so the same input gives the same bits on every platform. The two
//! channels are shifted on their own.

use super::fft::{Fft, atan2_det, sin_cos_det};
use super::formant::{Envelope, gains};
use crate::det_trig::cos_cycles;

/// The longest block [`RtShifter::process`] takes.
pub const MAX_BLOCK: usize = 64;
/// Overlap-add gain of four Hann-squared windows.
const OLA_GAIN: f64 = 1.5;

/// The frame length for a sample rate: a power of two of about 40 ms.
pub fn frame_for_rate(sample_rate: u32) -> usize {
    ((0.04 * f64::from(sample_rate)) as usize)
        .next_power_of_two()
        .clamp(1024, 8192)
}

/// The latency in frames at `sample_rate`.
pub fn latency_for(sample_rate: u32) -> usize {
    frame_for_rate(sample_rate)
}

#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

/// The streaming shifter (see the module docs).
#[derive(Debug, Clone)]
pub struct RtShifter {
    n: usize,
    hop: usize,
    half: usize,
    sample_rate: u32,
    fft: Fft,
    env: Envelope,
    window: Vec<f64>,
    inb: [Vec<f32>; 2],
    acc: [Vec<f64>; 2],
    ready: [Vec<f32>; 2],
    prev: [Vec<f64>; 2],
    sum: [Vec<f64>; 2],
    fresh: bool,
    written: i64,
    since: usize,
    out_pos: usize,
    // Scratch.
    re: Vec<f64>,
    im: Vec<f64>,
    zr: Vec<f64>,
    zi: Vec<f64>,
    mag: Vec<f64>,
    freq: Vec<f64>,
    syn_mag: Vec<f64>,
    syn_freq: Vec<f64>,
    best: Vec<f64>,
    lenv: Vec<f64>,
    gain: Vec<f64>,
    // Settings.
    ratio: f64,
    formant: f64,
    preserve: bool,
}

impl RtShifter {
    /// A shifter for `sample_rate` (allocates everything it will use).
    pub fn new(sample_rate: u32) -> Self {
        let n = frame_for_rate(sample_rate);
        let half = n / 2;
        let window: Vec<f64> = (0..n)
            .map(|i| 0.5 - 0.5 * cos_cycles(i as f64 / n as f64))
            .collect();
        let ch = |len: usize| [vec![0.0f64; len], vec![0.0f64; len]];
        let chf = |len: usize| [vec![0.0f32; len], vec![0.0f32; len]];
        Self {
            n,
            hop: n / 4,
            half,
            sample_rate,
            fft: Fft::new(n),
            env: Envelope::new(n, sample_rate),
            window,
            inb: chf(n),
            acc: ch(2 * n),
            ready: chf(n / 4),
            prev: ch(half + 1),
            sum: ch(half + 1),
            fresh: true,
            written: 0,
            since: 0,
            out_pos: 0,
            re: vec![0.0; n],
            im: vec![0.0; n],
            zr: vec![0.0; n],
            zi: vec![0.0; n],
            mag: vec![0.0; half + 1],
            freq: vec![0.0; half + 1],
            syn_mag: vec![0.0; half + 1],
            syn_freq: vec![0.0; half + 1],
            best: vec![0.0; half + 1],
            lenv: vec![0.0; half + 1],
            gain: vec![1.0; half + 1],
            ratio: 1.0,
            formant: 1.0,
            preserve: true,
        }
    }

    /// The latency in frames.
    pub fn latency(&self) -> usize {
        self.n
    }

    /// The pitch ratio (clamped to a quarter..four), the formant factor on top of it (clamped to
    /// half..two) and whether the formants stay where they were while the pitch moves (`false`:
    /// they follow it).
    pub fn set_shift(&mut self, ratio: f64, formant: f64, preserve: bool) {
        self.ratio = if ratio.is_finite() {
            ratio.clamp(0.25, 4.0)
        } else {
            1.0
        };
        self.formant = if formant.is_finite() {
            formant.clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.preserve = preserve;
    }

    /// Back to the start: no sound, no phases.
    pub fn reset(&mut self) {
        for c in 0..2 {
            self.inb[c].fill(0.0);
            self.acc[c].fill(0.0);
            self.ready[c].fill(0.0);
            self.prev[c].fill(0.0);
            self.sum[c].fill(0.0);
        }
        self.fresh = true;
        self.written = 0;
        self.since = 0;
        self.out_pos = 0;
    }

    /// Takes in up to [`MAX_BLOCK`] frames of both channels and writes as many, `latency`
    /// frames late.
    pub fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let len = in_l.len().min(in_r.len()).min(out_l.len()).min(out_r.len());
        debug_assert!(len <= MAX_BLOCK);
        let mask = self.n - 1;
        for i in 0..len {
            out_l[i] = self.ready[0][self.out_pos];
            out_r[i] = self.ready[1][self.out_pos];
            let k = (self.written as usize) & mask;
            self.inb[0][k] = finite(in_l[i]);
            self.inb[1][k] = finite(in_r[i]);
            self.written += 1;
            self.out_pos += 1;
            self.since += 1;
            if self.since == self.hop {
                self.since = 0;
                self.out_pos = 0;
                for c in 0..2 {
                    self.frame(c);
                }
                self.fresh = false;
            }
        }
    }

    /// One frame of channel `c`: analysis, shift, synthesis, overlap-add, and the completed hop
    /// into `ready`.
    fn frame(&mut self, c: usize) {
        let (n, hop, half) = (self.n, self.hop, self.half);
        let mask = n - 1;
        let tau = std::f64::consts::TAU;
        // Analysis.
        for i in 0..n {
            let x = f64::from(self.inb[c][(self.written as usize + i) & mask]);
            self.re[i] = x * self.window[i];
            self.im[i] = 0.0;
        }
        self.fft.run(&mut self.re, &mut self.im, false);
        let advance = tau * hop as f64 / n as f64;
        for k in 0..=half {
            let (r, i) = (self.re[k], self.im[k]);
            self.mag[k] = (r * r + i * i).sqrt();
            let phase = atan2_det(i, r);
            let mut d = phase - self.prev[c][k] - k as f64 * advance;
            self.prev[c][k] = phase;
            d -= tau * (d / tau).round();
            self.freq[k] = k as f64 + d / advance;
            if self.fresh {
                self.sum[c][k] = phase;
            }
        }
        // Formants.
        let ratio = self.ratio;
        let s = if self.preserve {
            self.formant
        } else {
            ratio * self.formant
        };
        let scale = ratio / s;
        let correct = (scale - 1.0).abs() > 1.0e-9;
        if correct {
            self.env.log_envelope(
                &self.fft,
                &self.mag,
                &mut self.zr,
                &mut self.zi,
                &mut self.lenv,
            );
            gains(&self.lenv, scale, &mut self.gain);
        }
        // Shift.
        self.syn_mag.fill(0.0);
        self.best.fill(0.0);
        for k in 0..=half {
            let j = (k as f64 * ratio).round() as usize;
            if j > half {
                break;
            }
            let g = if correct { self.gain[k] } else { 1.0 };
            let m = self.mag[k] * g;
            self.syn_mag[j] += m;
            if m > self.best[j] {
                self.best[j] = m;
                self.syn_freq[j] = self.freq[k] * ratio;
            }
        }
        // Synthesis.
        for j in 0..=half {
            if self.syn_mag[j] <= 0.0 {
                self.syn_freq[j] = j as f64;
            }
            let mut p = if self.fresh {
                self.sum[c][j]
            } else {
                self.sum[c][j] + self.syn_freq[j] * advance
            };
            p -= tau * (p / tau).floor();
            self.sum[c][j] = p;
            let (sn, cs) = sin_cos_det(p);
            self.re[j] = self.syn_mag[j] * cs;
            self.im[j] = self.syn_mag[j] * sn;
        }
        self.im[0] = 0.0;
        self.im[half] = 0.0;
        for j in 1..half {
            self.re[n - j] = self.re[j];
            self.im[n - j] = -self.im[j];
        }
        self.fft.run(&mut self.re, &mut self.im, true);
        // Overlap-add, and the hop that is complete.
        let t0 = self.written - n as i64;
        let amask = 2 * n - 1;
        for i in 0..n {
            let at = ((t0 + i as i64) as usize) & amask;
            self.acc[c][at] += self.re[i] * self.window[i] / OLA_GAIN;
        }
        for i in 0..hop {
            let at = ((t0 + i as i64) as usize) & amask;
            self.ready[c][i] = self.acc[c][at] as f32;
            self.acc[c][at] = 0.0;
        }
    }

    /// The sample rate the shifter was built for.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}

#[cfg(test)]
mod tests;
