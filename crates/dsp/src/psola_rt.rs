//! A streaming pitch-synchronous overlap-add (PSOLA) engine: it moves the pitch of a monophonic
//! voice or instrument by a ratio that changes grain by grain, keeps the spectral envelope (the
//! formants) where it was or lets it follow, and has a fixed latency. The real-time companion of
//! the offline [`crate::stretch::psola`], allocation-free after construction.
//!
//! # How it works
//!
//! ```text
//! input -> mono -> RtPitch (period per hop) ----------------------.
//!   |        '--> low-pass --> epoch marks, one per period ---.    |
//!   |                                                          v   v
//!   '-> stereo ring ------------------ grains (Hann, 2 periods) -> overlap-add -> output
//!                                       at synthesis marks, P / ratio apart
//! ```
//!
//! * **Analysis marks** sit on the positive peaks of the low-passed mono sound, one period apart
//!   (the tracker gives the period, the search covers a quarter of it either way).
//! * **Synthesis marks** step by the period divided by the ratio the [`Retarget`] gives at that
//!   point. Each takes the grain of the nearest analysis mark: an asymmetric Hann window from the
//!   mark before to the mark after, read from both channels, overlap-added and divided by the sum
//!   of the windows (where the windows leave a gap the unshifted sound fills it). The step to the
//!   next synthesis mark is the period over the ratio; at ratio exactly 1 it is the spacing of
//!   the analysis marks, so the synthesis marks are the analysis marks and the windows add up to
//!   one: the sound comes back as it went in (to rounding).
//! * **Formants.** Grains are not resampled, so the envelope stays where it was while the
//!   harmonics move. `preserve` below 1 reads the grain at the speed `ratio^(1 - preserve)`, which
//!   moves the envelope with the pitch by that fraction (0 is the plain resampling of a
//!   transposed recording); `set_formant_ratio` multiplies that speed by a factor of its own, so
//!   the formants can be moved with or without the pitch.
//! * **Unvoiced sound** (breath, consonants, silence) passes unshifted, `delay` samples late,
//!   and fades in and out of the shifted sound over 5 ms.
//!
//! # Delay
//!
//! Everything lags the input by [`RtPsola::latency`] frames, `ceil(3 sr / low_hz) + 72`: a
//! grain needs the next mark, which needs the next period of the sound. The same delay holds for
//! the unvoiced sound and for the dry sound of `mix`, and for the shifted sound it holds on
//! average (the grains stay centred on the analysis marks), so the device's reported latency is
//! exact. A lower `low_hz` means a larger delay.
//!
//! The mix and the processing run block by block (at most [`MAX_BLOCK`] frames); only IEEE
//! `+ - * /`, `sqrt` and this crate's deterministic `exp2`, `log2` and cosine are used.

use crate::det_math::{exp2_det, log2_det};
use crate::det_trig::cos_cycles;
use crate::pitch_rt::RtPitch;

/// The longest block [`RtPsola::process`] takes (the engine's batch).
pub const MAX_BLOCK: usize = 64;
/// The lowest pitch the engine can be set to look for, Hz.
pub const LOWEST_HZ: f32 = 70.0;
/// The highest pitch the engine can be set to look for, Hz.
pub const HIGHEST_HZ: f32 = 1_600.0;
/// Hop of the pitch analysis, milliseconds.
const HOP_MS: f32 = 5.0;
/// Fade between the shifted and the unshifted sound, milliseconds.
const FADE_MS: f32 = 5.0;
/// Periods of the lowest pitch the output lags the input by (the grains read up to 1.5 periods
/// beyond the newest mark, and a mark needs the next period of the sound).
const LOOKAHEAD: f32 = 3.0;
const MARKS: usize = 512;
const HISTORY: usize = 64;

/// What decides the ratio of each grain.
pub trait Retarget {
    /// The pitch ratio (output pitch over input pitch, 1 for none) of the grain at frame `at` of
    /// the input, where the voice sings `f0_hz`; `dt` is the time to the next grain, seconds.
    fn ratio(&mut self, at: i64, f0_hz: f32, dt: f32) -> f32;

    /// The voiced stretch the grains followed is over.
    fn voice_off(&mut self) {}
}

/// A fixed ratio.
#[derive(Debug, Clone, Copy)]
pub struct FixedRatio(pub f32);

impl Retarget for FixedRatio {
    fn ratio(&mut self, _at: i64, _f0_hz: f32, _dt: f32) -> f32 {
        self.0
    }
}

/// The delay in frames of an engine that looks for pitches down to `low_hz`.
pub fn latency_for(sample_rate: f32, low_hz: f32) -> usize {
    (LOOKAHEAD * sample_rate / low_hz).ceil() as usize + MAX_BLOCK + 8
}

#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

/// The streaming engine (see the module docs).
#[derive(Debug, Clone)]
pub struct RtPsola {
    sample_rate: f32,
    low_hz: f32,
    high_hz: f32,
    p_min: f32,
    p_max: f32,
    delay: usize,
    hop: usize,
    since_hop: usize,
    preserve: f32,
    formant: f32,
    mix: f32,
    mix_now: f32,
    // The input rings.
    xl: Vec<f32>,
    xr: Vec<f32>,
    lp: Vec<f32>,
    mask: usize,
    have: i64,
    lp_a: f32,
    lp_y: [f32; 2],
    tracker: RtPitch,
    // The pitch history: (frame the estimate describes, period or 0).
    hist: [(i64, f32); HISTORY],
    hist_n: u64,
    last_p: f32,
    // The analysis marks.
    marks: Vec<i64>,
    mark_n: u64,
    active: bool,
    active_until: i64,
    start_at: Option<i64>,
    // The synthesis.
    synth_on: bool,
    s_next: f64,
    cached: Option<(i64, f32)>,
    acc_l: Vec<f64>,
    acc_r: Vec<f64>,
    wsum: Vec<f64>,
    out_mask: usize,
    /// The next output frame.
    o: i64,
    /// The voiced mix, 0..=1.
    v: f32,
}

impl RtPsola {
    /// An engine for `sample_rate`, set to look between `low_hz` and `high_hz` (within
    /// [`LOWEST_HZ`] and [`HIGHEST_HZ`]; allocates everything it will ever use).
    pub fn new(sample_rate: f32, low_hz: f32, high_hz: f32) -> Self {
        let p_cap = (sample_rate / LOWEST_HZ).ceil() as usize + 2;
        let delay_cap = latency_for(sample_rate, LOWEST_HZ);
        let in_len = (delay_cap + 4 * p_cap + 256).next_power_of_two();
        let out_len = (8 * p_cap + 256).next_power_of_two();
        let mut e = Self {
            sample_rate,
            low_hz,
            high_hz,
            p_min: 2.0,
            p_max: 2.0,
            delay: 0,
            hop: 1,
            since_hop: 0,
            preserve: 1.0,
            formant: 1.0,
            mix: 1.0,
            mix_now: 1.0,
            xl: vec![0.0; in_len],
            xr: vec![0.0; in_len],
            lp: vec![0.0; in_len],
            mask: in_len - 1,
            have: 0,
            lp_a: 1.0,
            lp_y: [0.0; 2],
            tracker: RtPitch::new(sample_rate, LOWEST_HZ, HIGHEST_HZ),
            hist: [(0, 0.0); HISTORY],
            hist_n: 0,
            last_p: 0.0,
            marks: vec![0; MARKS],
            mark_n: 0,
            active: false,
            active_until: i64::MAX,
            start_at: None,
            synth_on: false,
            s_next: 0.0,
            cached: None,
            acc_l: vec![0.0; out_len],
            acc_r: vec![0.0; out_len],
            wsum: vec![0.0; out_len],
            out_mask: out_len - 1,
            o: 0,
            v: 0.0,
        };
        e.set_range(low_hz, high_hz);
        e
    }

    /// Sets the pitch range looked for, Hz (clamped to the engine's limits), which sets the
    /// latency; restarts the engine.
    pub fn set_range(&mut self, low_hz: f32, high_hz: f32) {
        self.low_hz = low_hz.clamp(LOWEST_HZ, HIGHEST_HZ / 2.0);
        self.high_hz = high_hz.clamp(self.low_hz * 1.5, HIGHEST_HZ);
        self.p_max = self.sample_rate / self.low_hz;
        self.p_min = (self.sample_rate / self.high_hz).max(2.0);
        self.delay = latency_for(self.sample_rate, self.low_hz);
        self.hop = ((HOP_MS * 0.001 * self.sample_rate).round() as usize).max(MAX_BLOCK);
        // A two-pole low-pass at six times the lowest pitch, for the marks.
        let fc = 6.0 * self.low_hz;
        self.lp_a = 1.0
            - exp2_det(-std::f32::consts::TAU * fc / self.sample_rate * std::f32::consts::LOG2_E);
        self.tracker.set_range(self.low_hz, self.high_hz);
        self.reset();
    }

    /// The latency in frames.
    pub fn latency(&self) -> usize {
        self.delay
    }

    /// How far the formants follow the pitch: 1 keeps them, 0 moves them with it.
    pub fn set_preserve(&mut self, preserve: f32) {
        self.preserve = finite(preserve).clamp(0.0, 1.0);
    }

    /// Moves the formants by a factor of their own on top of `preserve` (1 for none, `0.5..=2`).
    pub fn set_formant_ratio(&mut self, ratio: f32) {
        self.formant = finite(ratio).clamp(0.5, 2.0);
    }

    /// The share of the shifted sound in the output (the rest is the input, `latency` late).
    pub fn set_mix(&mut self, mix: f32) {
        self.mix = finite(mix).clamp(0.0, 1.0);
    }

    /// Frames the engine has taken in since the last reset.
    pub fn input_count(&self) -> i64 {
        self.have
    }

    /// Back to the start: no sound, no marks, no history.
    pub fn reset(&mut self) {
        self.xl.fill(0.0);
        self.xr.fill(0.0);
        self.lp.fill(0.0);
        self.acc_l.fill(0.0);
        self.acc_r.fill(0.0);
        self.wsum.fill(0.0);
        self.have = 0;
        self.lp_y = [0.0; 2];
        self.tracker.reset();
        self.since_hop = 0;
        self.hist_n = 0;
        self.last_p = 0.0;
        self.mark_n = 0;
        self.active = false;
        self.active_until = i64::MAX;
        self.start_at = None;
        self.synth_on = false;
        self.s_next = 0.0;
        self.cached = None;
        self.o = -(self.delay as i64);
        self.v = 0.0;
        self.mix_now = self.mix;
    }

    #[inline]
    fn mark(&self, i: u64) -> i64 {
        self.marks[i as usize % MARKS]
    }

    /// The period at input frame `t`: interpolated between the estimates around it, `None` where
    /// the sound is not voiced.
    fn period_at(&self, t: i64) -> Option<f32> {
        if self.hist_n == 0 {
            return None;
        }
        let oldest = self.hist_n.saturating_sub(HISTORY as u64);
        let mut i = self.hist_n - 1;
        // The newest estimate at or before `t` (the oldest when `t` is older than all).
        while i > oldest && self.hist[i as usize % HISTORY].0 > t {
            i -= 1;
        }
        let (t0, p0) = self.hist[i as usize % HISTORY];
        if p0 <= 0.0 {
            return None;
        }
        if i + 1 < self.hist_n {
            let (t1, p1) = self.hist[(i + 1) as usize % HISTORY];
            if p1 > 0.0 && t1 > t0 && t > t0 {
                let f = ((t - t0) as f32 / (t1 - t0) as f32).min(1.0);
                return Some(p0 + (p1 - p0) * f);
            }
        }
        Some(p0)
    }

    /// Whether the sound is voiced at frame `t`, and the frame it next changes (or `i64::MAX`).
    fn voiced_span(&self, t: i64) -> (bool, i64) {
        if self.hist_n == 0 {
            return (false, i64::MAX);
        }
        let oldest = self.hist_n.saturating_sub(HISTORY as u64);
        let mut i = self.hist_n - 1;
        while i > oldest && self.hist[i as usize % HISTORY].0 > t {
            i -= 1;
        }
        let (t0, p0) = self.hist[i as usize % HISTORY];
        let voiced = p0 > 0.0 && t >= t0;
        let mut j = i + 1;
        while j < self.hist_n {
            let (tj, pj) = self.hist[j as usize % HISTORY];
            if (pj > 0.0) != voiced {
                return (voiced, tj);
            }
            j += 1;
        }
        (voiced, i64::MAX)
    }

    /// The positive peak of the low-passed sound in `[a, b)` (the first of equal ones).
    fn peak(&self, a: i64, b: i64) -> i64 {
        let mut best = a;
        let mut best_v = self.lp[(a as usize) & self.mask];
        for i in a + 1..b {
            let v = self.lp[(i as usize) & self.mask];
            if v > best_v {
                best = i;
                best_v = v;
            }
        }
        best
    }

    fn analyse(&mut self) {
        let e = self.tracker.analyse();
        let t_c = self.have - self.p_max as i64;
        self.hist[self.hist_n as usize % HISTORY] = (t_c, e.period);
        self.hist_n += 1;
        if e.period > 0.0 {
            self.last_p = e.period.clamp(self.p_min, self.p_max);
            if !self.active {
                self.active = true;
                self.active_until = i64::MAX;
                self.start_at = Some(t_c.max(0));
            }
        } else if self.active {
            self.active = false;
            self.active_until = t_c;
            self.start_at = None;
        }
    }

    /// Pushes the marks the data allows.
    fn find_marks(&mut self) {
        while self.active {
            if let Some(t) = self.start_at {
                let p = self.period_at(t).unwrap_or(self.last_p).max(self.p_min);
                if self.have < t + p as i64 + 4 {
                    return;
                }
                let m = self.peak(t, t + p as i64);
                self.push_mark(m);
                self.start_at = None;
                continue;
            }
            let last = self.mark(self.mark_n - 1);
            let p = self
                .period_at(last)
                .unwrap_or(self.last_p)
                .clamp(self.p_min, self.p_max);
            if self.have < last + (1.5 * p) as i64 + 4 {
                return;
            }
            let pred = last as f32 + p;
            let lo = ((pred - p * 0.25) as i64).max(last + 1);
            let hi = ((pred + p * 0.25) as i64 + 1).max(lo + 1);
            let m = self.peak(lo, hi);
            self.push_mark(m);
        }
    }

    fn push_mark(&mut self, m: i64) {
        self.marks[self.mark_n as usize % MARKS] = m;
        self.mark_n += 1;
        if !self.synth_on {
            self.synth_on = true;
            self.s_next = m as f64;
            self.cached = None;
        }
    }

    /// Reads the grain's source at input frame `c + u * rho` of channel `ch`.
    #[inline]
    fn source(&self, ch: &[f32], pos: f64) -> f32 {
        let i = pos.floor();
        let t = (pos - i) as f32;
        let i = i as i64;
        let at = |k: i64| -> f32 {
            if k < 0 || k >= self.have {
                0.0
            } else {
                ch[(k as usize) & self.mask]
            }
        };
        crate::sample_read::hermite4(at(i - 1), at(i), at(i + 1), at(i + 2), t)
    }

    /// Places the grains the block `[o, o + n)` needs.
    fn synthesise(&mut self, n: usize, ctl: &mut dyn Retarget) {
        let o_end = self.o + n as i64;
        loop {
            if !self.synth_on {
                return;
            }
            let s = self.s_next;
            if !self.active && s > self.active_until as f64 {
                self.synth_on = false;
                self.cached = None;
                ctl.voice_off();
                return;
            }
            let s_i = s.round() as i64;
            let pl = self.period_at(s_i);
            let p = pl.unwrap_or(self.last_p).clamp(self.p_min, self.p_max);
            let newest = self.mark_n;
            if newest == 0 {
                return;
            }
            let last_pos = self.mark(newest - 1);
            if self.active && (last_pos as f64) < s + f64::from(p) * 0.5 {
                return;
            }
            let oldest = newest.saturating_sub(MARKS as u64 - 1);
            let mut g = newest - 1;
            while g > oldest
                && (self.mark(g - 1) as f64 - s).abs() <= (self.mark(g) as f64 - s).abs()
            {
                g -= 1;
            }
            let centre = self.mark(g);
            let cap = (1.5 * self.p_max) as i64;
            let gap_left = if g > oldest {
                centre - self.mark(g - 1)
            } else {
                0
            };
            let gap_right = if g + 1 < newest {
                self.mark(g + 1) - centre
            } else {
                0
            };
            let left = if gap_left > 0 {
                gap_left
            } else if gap_right > 0 {
                gap_right
            } else {
                p as i64
            }
            .clamp(2, cap);
            let right = if gap_right > 0 { gap_right } else { left }.clamp(2, cap);

            // The ratio of this grain (asked once, whatever number of blocks the grain waits).
            let ratio = match self.cached {
                Some((at, r)) if at == s_i => r,
                _ => {
                    let r = if pl.is_some() {
                        let f0 = self.sample_rate / p;
                        let r = ctl.ratio(s_i, f0, p / self.sample_rate);
                        if r.is_finite() {
                            r.clamp(0.25, 4.0)
                        } else {
                            1.0
                        }
                    } else {
                        1.0
                    };
                    self.cached = Some((s_i, r));
                    r
                }
            };
            let unity = (ratio - 1.0).abs() < 1.0e-6;
            let follows = !(unity || self.preserve >= 1.0);
            let moved = (self.formant - 1.0).abs() > 1.0e-6;
            let plain = !follows && !moved;
            let rho = if plain {
                1.0
            } else {
                let follow = if follows {
                    f64::from(exp2_det(log2_det(ratio) * (1.0 - self.preserve)))
                } else {
                    1.0
                };
                (follow * f64::from(self.formant)).clamp(0.5, 1.5)
            };
            let (l_out, r_out) = (left, right);
            if s_i - l_out >= o_end {
                return;
            }
            self.cached = None;

            // The grain.
            let om = self.out_mask;
            for u in -l_out..=r_out {
                let dst = s_i + u;
                if dst < self.o || dst >= self.o + om as i64 {
                    continue;
                }
                let w = if u <= 0 {
                    0.5 - 0.5 * cos_cycles(0.5 * (u + l_out) as f64 / l_out as f64)
                } else {
                    0.5 + 0.5 * cos_cycles(0.5 * u as f64 / r_out as f64)
                };
                let (a, b) = if plain {
                    let k = centre + u;
                    if k < 0 || k >= self.have {
                        (0.0, 0.0)
                    } else {
                        (
                            self.xl[(k as usize) & self.mask],
                            self.xr[(k as usize) & self.mask],
                        )
                    }
                } else {
                    let pos = centre as f64 + u as f64 * rho;
                    (self.source(&self.xl, pos), self.source(&self.xr, pos))
                };
                let d = (dst as usize) & om;
                self.wsum[d] += w;
                self.acc_l[d] += w * f64::from(a);
                self.acc_r[d] += w * f64::from(b);
            }
            // The next synthesis mark: the period over the ratio. At ratio 1 it is the spacing of
            // the analysis marks here, so the synthesis marks are the analysis marks; with a
            // ratio it is the tracker's smooth period, so the whole-sample jitter of the marks
            // does not become a jitter of the new pitch.
            let spacing = if unity {
                let j = if centre as f64 <= s {
                    Some(g)
                } else {
                    g.checked_sub(1).filter(|j| *j >= oldest)
                };
                let spacing = match j {
                    Some(j) if j + 1 < newest => (self.mark(j + 1) - self.mark(j)) as f32,
                    _ => p,
                };
                if spacing < 0.5 * p || spacing > 1.5 * p {
                    p
                } else {
                    spacing
                }
            } else {
                p
            };
            self.s_next = s + f64::from(spacing / ratio).max(2.0);
        }
    }

    /// Takes in `in_l`/`in_r` (up to [`MAX_BLOCK`] frames) and writes as many frames to
    /// `out_l`/`out_r`, `latency` frames late. `ctl` decides the ratio of each grain.
    pub fn process(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
        ctl: &mut dyn Retarget,
    ) {
        let n = in_l.len().min(in_r.len()).min(out_l.len()).min(out_r.len());
        debug_assert!(n <= MAX_BLOCK);
        let n = n.min(MAX_BLOCK);
        let mut mono = [0.0f32; MAX_BLOCK];
        for i in 0..n {
            let (l, r) = (finite(in_l[i]), finite(in_r[i]));
            let k = (self.have as usize) & self.mask;
            self.xl[k] = l;
            self.xr[k] = r;
            let m = (l + r) * 0.5;
            mono[i] = m;
            self.lp_y[0] += self.lp_a * (m - self.lp_y[0]);
            self.lp_y[1] += self.lp_a * (self.lp_y[0] - self.lp_y[1]);
            self.lp[k] = self.lp_y[1];
            self.have += 1;
        }
        self.tracker.push(&mono[..n]);
        self.since_hop += n;
        if self.since_hop >= self.hop {
            self.since_hop -= self.hop;
            self.analyse();
        }
        self.find_marks();
        self.synthesise(n, ctl);

        // The output.
        let (voiced0, change) = self.voiced_span(self.o);
        let step = 1.0 / (FADE_MS * 0.001 * self.sample_rate);
        let mix_step = (self.mix - self.mix_now) / n.max(1) as f32;
        for i in 0..n {
            let o = self.o + i as i64;
            let voiced = if o < change { voiced0 } else { !voiced0 };
            let target = if voiced { 1.0 } else { 0.0 };
            self.v += (target - self.v).clamp(-step, step);
            self.mix_now += mix_step;
            let dry_l = if o < 0 {
                0.0
            } else {
                self.xl[(o as usize) & self.mask]
            };
            let dry_r = if o < 0 {
                0.0
            } else {
                self.xr[(o as usize) & self.mask]
            };
            let d = (o as usize) & self.out_mask;
            let w = self.wsum[d];
            let (syn_l, syn_r) = if w >= 1.0 {
                ((self.acc_l[d] / w) as f32, (self.acc_r[d] / w) as f32)
            } else {
                let rest = (1.0 - w) as f32;
                (
                    self.acc_l[d] as f32 + rest * dry_l,
                    self.acc_r[d] as f32 + rest * dry_r,
                )
            };
            self.wsum[d] = 0.0;
            self.acc_l[d] = 0.0;
            self.acc_r[d] = 0.0;
            let amount = self.v * self.mix_now;
            out_l[i] = if amount <= 0.0 {
                dry_l
            } else {
                dry_l + amount * (syn_l - dry_l)
            };
            out_r[i] = if amount <= 0.0 {
                dry_r
            } else {
                dry_r + amount * (syn_r - dry_r)
            };
        }
        self.mix_now = self.mix;
        self.o += n as i64;
    }
}

#[cfg(test)]
mod tests;
