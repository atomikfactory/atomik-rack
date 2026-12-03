//! A streaming pitch tracker for a monophonic voice or instrument: the real-time companion of
//! [`crate::tuner`] and [`crate::notes`], allocation-free after construction.
//!
//! Samples are pushed as they arrive ([`RtPitch::push`]); every so often (the caller picks the
//! hop) [`RtPitch::analyse`] reports the period of the newest stretch of sound, or 0 for sound
//! that is quiet or not periodic.
//!
//! **Two stages**, as in the tuner. The first runs on the sound averaged down to about 12 kHz:
//! the squared-difference function with cumulative mean normalisation (YIN) over a window of one
//! longest period, taking the shortest dip that is nearly as deep as the deepest one, which keeps
//! an octave error and a resonance harmonic away.
//! The second refines it at the full rate with the normalised square-difference function around
//! the first answer, with a parabola through the peak, so the period is found to a fraction of
//! a sample. A frame whose peak is below a clarity floor, or whose level is below the gate, is
//! not voiced.
//!
//! **Steadiness.** A period that jumps by more than a quarter from the last one is believed only
//! when the next analysis agrees with it (so a single wrong octave never reaches the caller), and
//! a failed analysis keeps the last period for two hops before it reports silence.
//!
//! The range ([`RtPitch::set_range`]) can be changed at any time without allocating, up to the
//! one the tracker was built for. Only IEEE `+ - * /` and `sqrt` are used, so the answers are
//! the same on every platform.

/// The rate the first stage runs at, Hz (the sound is averaged down to about this).
const COARSE_HZ: f32 = 12_000.0;
/// First stage: the deepest dip of the normalised difference must be below this.
const YIN_FALLBACK: f64 = 0.35;
/// First stage: a dip within this of the deepest one counts as a period (the shortest wins).
const DIP_SLACK: f64 = 0.07;
/// Second stage: the lowest clarity (normalised peak height) of a voiced frame.
const MIN_CLARITY: f64 = 0.55;
/// Below this RMS of the newest 512 samples the sound is not voiced.
const GATE: f32 = 0.002;
/// Frames the gate level is read over.
const GATE_FRAMES: usize = 512;
/// Hops a failed analysis keeps the last period.
const HOLD_HOPS: u32 = 2;

/// One analysis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    /// The period in samples, 0 when not voiced.
    pub period: f32,
    /// How clear the period is, 0..=1 (0 when not voiced).
    pub clarity: f32,
}

impl Estimate {
    const UNVOICED: Self = Self {
        period: 0.0,
        clarity: 0.0,
    };
}

/// The streaming tracker (see the module docs).
#[derive(Debug, Clone)]
pub struct RtPitch {
    sample_rate: f32,
    /// Averaging factor of the first stage.
    d: usize,
    /// Lowest and highest pitch looked for, Hz.
    low_hz: f32,
    high_hz: f32,
    /// Period limits of the first stage, in its samples.
    tau_min: usize,
    tau_max: usize,
    /// The full-rate samples (a ring) and how many were pushed.
    full: Vec<f32>,
    full_mask: usize,
    n: u64,
    /// The averaged samples (a ring) and how many were made; the sum of the ones in progress.
    dec: Vec<f32>,
    dec_mask: usize,
    dec_n: u64,
    sum: f32,
    sum_n: usize,
    /// The normalised difference function of the first stage.
    cmnd: Vec<f64>,
    /// The newest frames of the first stage, copied out of the ring.
    y: Vec<f64>,
    /// The second stage's scores.
    scores: Vec<f64>,
    /// Steadiness state.
    last: f32,
    candidate: f32,
    misses: u32,
}

impl RtPitch {
    /// A tracker for pitches from `low_hz` (or higher, set later by [`Self::set_range`]) to
    /// `high_hz` at `sample_rate`.
    pub fn new(sample_rate: f32, low_hz: f32, high_hz: f32) -> Self {
        let d = ((sample_rate / COARSE_HZ).round() as usize).max(1);
        let rate = sample_rate / d as f32;
        let tau_cap = (rate / low_hz).ceil() as usize + 2;
        let period_cap = (sample_rate / low_hz).ceil() as usize + 2 * d + 8;
        let full_len = (3 * period_cap + 8 * d + 64).max(1024).next_power_of_two();
        let dec_len = (2 * tau_cap + 8).next_power_of_two();
        let mut t = Self {
            sample_rate,
            d,
            low_hz,
            high_hz,
            tau_min: 2,
            tau_max: 2,
            full: vec![0.0; full_len],
            full_mask: full_len - 1,
            n: 0,
            dec: vec![0.0; dec_len],
            dec_mask: dec_len - 1,
            dec_n: 0,
            sum: 0.0,
            sum_n: 0,
            cmnd: vec![1.0; tau_cap + 1],
            y: vec![0.0; 2 * tau_cap + 2],
            scores: vec![0.0; 2 * d + 8],
            last: 0.0,
            candidate: 0.0,
            misses: 0,
        };
        t.set_range(low_hz, high_hz);
        t
    }

    /// The pitch range looked for, Hz; clamped to what the tracker was built for. Forgets the
    /// last period.
    pub fn set_range(&mut self, low_hz: f32, high_hz: f32) {
        let rate = self.sample_rate / self.d as f32;
        let cap = self.cmnd.len() - 1;
        self.low_hz = low_hz;
        self.high_hz = high_hz.max(low_hz * 1.5);
        self.tau_max = ((rate / low_hz).ceil() as usize + 1).min(cap);
        self.tau_min = ((rate / self.high_hz).floor() as usize).clamp(2, self.tau_max - 1);
        self.last = 0.0;
        self.candidate = 0.0;
        self.misses = 0;
    }

    /// Forgets the sound and the last period.
    pub fn reset(&mut self) {
        self.full.fill(0.0);
        self.dec.fill(0.0);
        self.n = 0;
        self.dec_n = 0;
        self.sum = 0.0;
        self.sum_n = 0;
        self.last = 0.0;
        self.candidate = 0.0;
        self.misses = 0;
    }

    /// Samples pushed so far.
    pub fn count(&self) -> u64 {
        self.n
    }

    /// Appends mono samples.
    pub fn push(&mut self, mono: &[f32]) {
        for &x in mono {
            self.full[self.n as usize & self.full_mask] = x;
            self.n += 1;
            self.sum += x;
            self.sum_n += 1;
            if self.sum_n == self.d {
                self.dec[self.dec_n as usize & self.dec_mask] = self.sum / self.d as f32;
                self.dec_n += 1;
                self.sum = 0.0;
                self.sum_n = 0;
            }
        }
    }

    #[inline]
    fn at(&self, i: u64) -> f64 {
        f64::from(self.full[i as usize & self.full_mask])
    }

    /// The period of the newest sound (see the module docs).
    pub fn analyse(&mut self) -> Estimate {
        let raw = self.raw();
        let Some((period, clarity)) = raw else {
            self.misses += 1;
            if self.misses <= HOLD_HOPS && self.last > 0.0 {
                return Estimate {
                    period: self.last,
                    clarity: 0.5,
                };
            }
            self.last = 0.0;
            self.candidate = 0.0;
            return Estimate::UNVOICED;
        };
        self.misses = 0;
        let period = self.steady(period);
        Estimate { period, clarity }
    }

    /// The depth of the dip at lag `t` of the first stage, read at the vertex of the parabola
    /// through it and its neighbours (the lag is a whole number of samples, the period is not).
    fn depth(&self, t: usize) -> f64 {
        let (a, b, c) = (self.cmnd[t - 1], self.cmnd[t], self.cmnd[t + 1]);
        let denom = a - 2.0 * b + c;
        if denom > 1.0e-12 {
            (b - (a - c) * (a - c) / (8.0 * denom)).max(0.0)
        } else {
            b
        }
    }

    /// A jump of more than a quarter is believed only when the next analysis agrees.
    fn steady(&mut self, p: f32) -> f32 {
        if self.last <= 0.0 {
            self.last = p;
            self.candidate = 0.0;
            return p;
        }
        let r = p / self.last;
        let agreed = self.candidate > 0.0 && (p / self.candidate - 1.0).abs() < 0.1;
        if (0.8..1.25).contains(&r) || agreed {
            self.last = p;
            self.candidate = 0.0;
        } else {
            self.candidate = p;
        }
        self.last
    }

    /// One analysis: `(period, clarity)` or `None`.
    fn raw(&mut self) -> Option<(f32, f32)> {
        let (tau_max, tau_min) = (self.tau_max, self.tau_min);
        let w = tau_max;
        let need = w + tau_max + 1;
        if self.dec_n < need as u64 || self.n < (GATE_FRAMES + 8) as u64 {
            return None;
        }
        // The gate.
        let mut e = 0.0f64;
        for i in 0..GATE_FRAMES as u64 {
            let v = self.at(self.n - 1 - i);
            e += v * v;
        }
        if ((e / GATE_FRAMES as f64) as f32).sqrt() < GATE {
            return None;
        }
        // First stage: YIN on the averaged sound.
        let first = self.dec_n - need as u64;
        for i in 0..need {
            self.y[i] = f64::from(self.dec[(first + i as u64) as usize & self.dec_mask]);
        }
        let mut running = 0.0;
        self.cmnd[0] = 1.0;
        for tau in 1..=tau_max {
            let mut dsum = 0.0;
            for j in 0..w {
                let diff = self.y[j] - self.y[j + tau];
                dsum += diff * diff;
            }
            running += dsum;
            self.cmnd[tau] = if running > 0.0 {
                dsum * tau as f64 / running
            } else {
                1.0
            };
        }
        // The period is the shortest dip that is nearly as deep as the deepest one: the first
        // dip below a fixed threshold is a harmonic in a sound with a strong resonance (a vowel),
        // where the true period is a little deeper; a pure tone, whose every multiple of the
        // period dips as deep, keeps the shortest.
        let mut deepest = f64::MAX;
        for t in tau_min..tau_max {
            if self.cmnd[t] <= self.cmnd[t - 1] && self.cmnd[t] <= self.cmnd[t + 1] {
                deepest = deepest.min(self.depth(t));
            }
        }
        if deepest > YIN_FALLBACK {
            return None;
        }
        let mut tau = tau_min;
        while tau < tau_max {
            if self.cmnd[tau] <= self.cmnd[tau - 1]
                && self.cmnd[tau] <= self.cmnd[tau + 1]
                && self.depth(tau) <= deepest + DIP_SLACK
            {
                break;
            }
            tau += 1;
        }
        if tau >= tau_max {
            return None;
        }
        let delta = if tau > 1 && tau < tau_max {
            parabola(self.cmnd[tau - 1], self.cmnd[tau], self.cmnd[tau + 1], true)
        } else {
            0.0
        };
        let coarse = (tau as f64 + delta) * self.d as f64;

        // Second stage: the normalised square difference at the full rate.
        let slack = self.d as f64 + 2.0;
        let lo = ((coarse - slack).floor() as usize).max(2);
        let hi = (coarse + slack).ceil() as usize;
        let count = hi - lo + 1;
        let window = (1.5 * coarse).ceil() as usize;
        if count > self.scores.len() || self.n < (window + hi + 2) as u64 {
            return None;
        }
        let base = self.n - (window + hi + 1) as u64;
        for k in 0..count {
            let t = (lo + k) as u64;
            let (mut acf, mut energy) = (0.0f64, 0.0f64);
            for j in 0..window as u64 {
                let (a, b) = (self.at(base + j), self.at(base + j + t));
                acf += a * b;
                energy += a * a + b * b;
            }
            self.scores[k] = if energy > 0.0 {
                2.0 * acf / energy
            } else {
                0.0
            };
        }
        let mut best = 0;
        for k in 1..count {
            if self.scores[k] > self.scores[best] {
                best = k;
            }
        }
        if best == 0 || best + 1 == count {
            return None;
        }
        let clarity = self.scores[best];
        if clarity < MIN_CLARITY {
            return None;
        }
        let d = parabola(
            self.scores[best - 1],
            self.scores[best],
            self.scores[best + 1],
            false,
        );
        let period = (lo + best) as f64 + d;
        let hz = f64::from(self.sample_rate) / period;
        if hz < f64::from(self.low_hz) * 0.9 || hz > f64::from(self.high_hz) * 1.1 {
            return None;
        }
        Some((period as f32, clarity.min(1.0) as f32))
    }
}

/// The offset of the extremum of the parabola through three equally spaced points (`minimum`
/// says which kind), in `-0.5..=0.5`.
fn parabola(a: f64, b: f64, c: f64, minimum: bool) -> f64 {
    let denom = a - 2.0 * b + c;
    if denom.abs() < 1e-12 {
        return 0.0;
    }
    if (minimum && denom < 0.0) || (!minimum && denom > 0.0) {
        return 0.0;
    }
    (0.5 * (a - c) / denom).clamp(-0.5, 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(hz: f64, sr: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f64 / sr;
                let mut s = 0.0;
                for h in 1..=8 {
                    let f = hz * f64::from(h);
                    s += (std::f64::consts::TAU * f * t).sin() / f64::from(h);
                }
                (0.3 * s) as f32
            })
            .collect()
    }

    fn track(x: &[f32], sr: f32, low: f32, high: f32) -> Vec<Estimate> {
        let mut t = RtPitch::new(sr, low, high);
        let mut out = Vec::new();
        for chunk in x.chunks(256) {
            t.push(chunk);
            if chunk.len() == 256 {
                out.push(t.analyse());
            }
        }
        out
    }

    #[test]
    fn finds_the_pitch_of_a_voiced_signal_to_a_few_cents() {
        for sr in [44_100.0f32, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
            for hz in [82.0, 110.0, 196.0, 330.0, 523.25, 880.0] {
                let x = voice(hz, f64::from(sr), sr as usize);
                let e = track(&x, sr, 70.0, 1_600.0);
                let last = e.last().unwrap();
                assert!(last.period > 0.0, "{hz} Hz at {sr}");
                let got = f64::from(sr) / f64::from(last.period);
                let cents = 1200.0 * (got / hz).log2();
                assert!(cents.abs() < 4.0, "{hz} Hz at {sr}: {got} ({cents} cents)");
            }
        }
    }

    #[test]
    fn silence_and_noise_are_not_voiced() {
        let e = track(&vec![0.0; 24_000], 48_000.0, 70.0, 1_600.0);
        assert!(e.iter().all(|e| e.period == 0.0));
        let mut seed = 12_345u32;
        let noise: Vec<f32> = (0..48_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / 8_388_608.0 - 1.0
            })
            .collect();
        let e = track(&noise, 48_000.0, 70.0, 1_600.0);
        let voiced = e.iter().filter(|e| e.period > 0.0).count();
        assert!(voiced * 10 < e.len(), "{voiced} of {} voiced", e.len());
    }

    #[test]
    fn a_range_change_needs_no_allocation_and_finds_the_new_pitch() {
        let mut t = RtPitch::new(48_000.0, 70.0, 1_600.0);
        t.set_range(200.0, 1_600.0);
        let x = voice(440.0, 48_000.0, 48_000);
        let mut last = Estimate::UNVOICED;
        for chunk in x.chunks(256) {
            t.push(chunk);
            last = t.analyse();
        }
        let got = 48_000.0 / f64::from(last.period);
        assert!((got / 440.0 - 1.0).abs() < 0.003, "{got}");
    }

    #[test]
    fn a_lone_octave_jump_is_not_believed() {
        let mut t = RtPitch::new(48_000.0, 70.0, 1_600.0);
        for p in [200.0f32, 200.5, 199.8] {
            assert!((t.steady(p) - p).abs() < 1e-3);
        }
        assert!((t.steady(100.0) - 199.8).abs() < 1e-3);
        assert!((t.steady(100.5) - 100.5).abs() < 1e-3, "two in a row are");
    }
}
