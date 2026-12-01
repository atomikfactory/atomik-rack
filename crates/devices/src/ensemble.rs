//! `atomik.ensemble`: a multi-voice chorus. One to eight voices read a single modulated delay
//! line of the mono sum; each voice runs its own LFO phase and a slightly different rate, and the
//! voices are spread across the stereo field. The shape of the modulation is bent by two curve
//! controls, from a sine to a triangle and from even to skewed.
//!
//! # Signal flow
//!
//! ```text
//! m = (L + R) / 2 -> delay line (Hermite reads)
//! voice i reads at  centre + depth * curve(phase_i)  ms,   gain 1/sqrt(V), panned across the field
//! wet = sum of the voices -> tone (one-pole low-pass)
//! out = dry * (1 - mix) + wet * mix              (dry stays stereo)
//! ```
//!
//! * **Voices** (1..8) share one line. Voice `i` has a fixed start phase (`i` times 0.382, the
//!   golden-ratio step, so any number of voices is spread over the cycle without gaps) and
//!   runs at `rate` times `1 + 0.08 detune o_i`, `o_i` in -1..+1 across the eight voices, so the
//!   voices drift against each other. The pan of voice `i` of `V` is `-spread + 2 spread i / (V - 1)`
//!   (centre for one voice) with a constant-power law, and the gain of each is `1 / sqrt(V)`. A
//!   change of the number of voices or of the spread crossfades (10 ms).
//! * **Curve.** The phase `p` is first bent to `p - 0.15 skew sin(2 pi p)` (skew -1..+1: the sweep
//!   hurries through one half of the cycle and lingers in the other; the map is always
//!   increasing), and the modulation is `(1 - shape) sin(2 pi p') + shape tri(p')`, `shape` 0
//!   being a sine and 1 a triangle.
//! * **Delay.** `delay` (2..30 ms) is the centre and `depth` (0..1, plus `depth_cv_in` times
//!   `depth_cv_trim`, the batch mean) times 8 ms the swing. A read is clamped to the line.
//! * **Tone** (1..20 kHz) is a one-pole low-pass on the wet signal; at 20 kHz it is out of the
//!   path. `mix` 0 is the dry input bit for bit.
//! * Rate, depth, delay, the voice gains and the mix are smoothed per batch (10 ms). Deterministic
//!   maths (`sin_cycles`, `exp2_det`); non-finite input samples count as 0; no latency; the
//!   line is allocated in `prepare`.
//! * Idle: once the line holds only zeros, the tone filter is at rest and the smoothers are on
//!   their targets, a silent batch writes `+0.0` and only moves the voice phases, and the device
//!   says it is quiescent; `idle_advance` moves the phases exactly as `process` would.

use crate::bypass::{Bypassable, bypass_param};
use crate::cv_in::{batch_mean, clean};
use crate::tool_support::{audio_in, audio_out, count, cv_in, expo, finite, linear, trim};
use atomik_core::{BATCH, ParamDescriptor, ParamId, Unit};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, PrepareInfo, ProcessContext,
    SocketDescriptor, SocketId,
};
use atomik_dsp::{BlockSmoother, ModDelay, Ramp, exp2_det, flush_denormal, sin_cycles};

const P_VOICES: u32 = 0;
const P_RATE: u32 = 1;
const P_DEPTH: u32 = 2;
const P_DELAY: u32 = 3;
const P_SPREAD: u32 = 4;
const P_SHAPE: u32 = 5;
const P_SKEW: u32 = 6;
const P_DETUNE: u32 = 7;
const P_TONE: u32 = 8;
const P_MIX: u32 = 9;
const P_DEPTH_TRIM: u32 = 10;

/// Most voices.
const MAX_VOICES: usize = 8;
/// Swing in ms at `depth` 1.
const DEPTH_MS: f32 = 8.0;
/// Longest centre delay in ms.
const MAX_DELAY_MS: f32 = 30.0;
/// The golden-ratio step of the start phases.
const PHASE_STEP: f64 = 0.381_966_011_250_105;
const SMOOTH_MS: f32 = 10.0;
/// At or above this the tone filter is out of the path.
const TONE_OFF_HZ: f32 = 19_500.0;

static PARAMS: [ParamDescriptor; 12] = [
    count(P_VOICES, "voices", "Voices", 1.0, 8.0, 4.0),
    expo(P_RATE, "rate", "Rate", 0.05, 10.0, 0.6, Unit::Hz),
    linear(P_DEPTH, "depth", "Depth", 0.0, 1.0, 0.5, Unit::Percent),
    expo(P_DELAY, "delay", "Delay", 2.0, 30.0, 12.0, Unit::Ms),
    linear(P_SPREAD, "spread", "Spread", 0.0, 1.0, 1.0, Unit::Percent),
    linear(P_SHAPE, "shape", "Wave shape", 0.0, 1.0, 0.0, Unit::Percent),
    linear(P_SKEW, "skew", "Skew", -1.0, 1.0, 0.0, Unit::Percent),
    linear(P_DETUNE, "detune", "Detune", 0.0, 1.0, 0.3, Unit::Percent),
    expo(
        P_TONE,
        "tone",
        "Tone",
        1_000.0,
        20_000.0,
        12_000.0,
        Unit::Hz,
    ),
    linear(P_MIX, "mix", "Mix", 0.0, 1.0, 0.5, Unit::Percent),
    trim(P_DEPTH_TRIM, "depth_cv_trim", "Depth CV trim"),
    bypass_param(11),
];

const IN_L: SocketId = SocketId(0);
const IN_R: SocketId = SocketId(1);
const DEPTH_CV: SocketId = SocketId(2);
const OUT_L: SocketId = SocketId(3);
const OUT_R: SocketId = SocketId(4);

static SOCKETS: [SocketDescriptor; 5] = [
    audio_in(0, "in_l", "In L"),
    audio_in(1, "in_r", "In R"),
    cv_in(2, "depth_cv_in", "Depth CV"),
    audio_out(3, "out_l", "Out L"),
    audio_out(4, "out_r", "Out R"),
];

/// Static description of the ensemble.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    stages: &[],
    type_id: "atomik.ensemble",
    name: "Ensemble",
    kind: DeviceKind::Effect,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// Factory registering [`Ensemble`].
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: crate::bypass::matched(&DESCRIPTOR),
        create: || Box::new(Bypassable::new(Ensemble::new())),
    }
}

/// The triangle with the same phase as the sine: 0 at `p` 0, +1 at a quarter, -1 at three quarters.
#[inline]
fn triangle(p: f64) -> f64 {
    let q = p + 0.25;
    let q = q - q.floor();
    1.0 - 4.0 * (q - 0.5).abs()
}

/// The modulation curve at phase `p` (cycles, 0..1): the skewed phase, then the blend of sine
/// and triangle.
#[inline]
pub fn curve(p: f64, shape: f64, skew: f64) -> f64 {
    let bent = p - 0.15 * skew * sin_cycles(p);
    (1.0 - shape) * sin_cycles(bent) + shape * triangle(bent)
}

/// Left and right gain of voice `i` of `voices` at spread `spread`: constant power, `1/sqrt(V)`.
fn voice_gains(i: usize, voices: usize, spread: f32) -> [f32; 2] {
    let pan = if voices > 1 {
        spread * (2.0 * i as f32 / (voices - 1) as f32 - 1.0)
    } else {
        0.0
    };
    let cycles = f64::from(pan + 1.0) * 0.125;
    let norm = 1.0 / (voices as f32).sqrt();
    [
        sin_cycles(0.25 - cycles) as f32 * norm,
        sin_cycles(cycles) as f32 * norm,
    ]
}

/// The ensemble device.
#[derive(Debug, Clone)]
pub struct Ensemble {
    sample_rate: f32,
    voices: usize,
    rate: f32,
    depth: f32,
    delay_ms: f32,
    spread: f32,
    shape: f32,
    skew: f32,
    detune: f32,
    tone: f32,
    mix: f32,
    depth_trim: f32,
    fresh: bool,
    rate_sm: BlockSmoother,
    depth_sm: BlockSmoother,
    delay_sm: BlockSmoother,
    mix_sm: BlockSmoother,
    gain_sm: [[BlockSmoother; 2]; MAX_VOICES],
    phase: [f64; MAX_VOICES],
    line: ModDelay,
    tone_y: [f32; 2],
    rest: bool,
}

impl Default for Ensemble {
    fn default() -> Self {
        Self::new()
    }
}

impl Ensemble {
    /// An ensemble with default params at 48 kHz (`prepare` sets the real rate).
    pub fn new() -> Self {
        let mut e = Self {
            sample_rate: 48_000.0,
            voices: 4,
            rate: 0.6,
            depth: 0.5,
            delay_ms: 12.0,
            spread: 1.0,
            shape: 0.0,
            skew: 0.0,
            detune: 0.3,
            tone: 12_000.0,
            mix: 0.5,
            depth_trim: 1.0,
            fresh: true,
            rate_sm: BlockSmoother::new(0.6),
            depth_sm: BlockSmoother::new(0.5),
            delay_sm: BlockSmoother::new(12.0),
            mix_sm: BlockSmoother::new(0.5),
            gain_sm: [[BlockSmoother::new(0.0); 2]; MAX_VOICES],
            phase: [0.0; MAX_VOICES],
            line: Self::line_for(48_000.0),
            tone_y: [0.0; 2],
            rest: false,
        };
        e.set_times();
        e.reset();
        e
    }

    fn line_for(sample_rate: f32) -> ModDelay {
        let max = ((MAX_DELAY_MS + DEPTH_MS) * 0.001 * sample_rate).ceil() as usize + 8;
        let mut line = ModDelay::new(max);
        line.track_zeros();
        line
    }

    fn set_times(&mut self) {
        let sr = self.sample_rate;
        self.rate_sm.set_time(SMOOTH_MS, sr, BATCH);
        self.depth_sm.set_time(SMOOTH_MS, sr, BATCH);
        self.delay_sm.set_time(SMOOTH_MS, sr, BATCH);
        self.mix_sm.set_time(SMOOTH_MS, sr, BATCH);
        for g in self.gain_sm.iter_mut().flatten() {
            g.set_time(SMOOTH_MS, sr, BATCH);
        }
    }

    fn tone_coefficient(&self) -> f32 {
        if self.tone >= TONE_OFF_HZ {
            1.0
        } else {
            1.0 - exp2_det(
                -std::f32::consts::TAU * self.tone / self.sample_rate * std::f32::consts::LOG2_E,
            )
        }
    }

    /// The per-sample phase increments for a rate in Hz.
    fn increments(&self, rate: f32) -> [f64; MAX_VOICES] {
        let mut inc = [0.0; MAX_VOICES];
        for (i, v) in inc.iter_mut().enumerate() {
            let offset = (i as f64 - 3.5) / 3.5;
            *v = f64::from(rate) * (1.0 + 0.08 * f64::from(self.detune) * offset)
                / f64::from(self.sample_rate);
        }
        inc
    }

    /// The voice gain targets of this setting.
    fn gain_targets(&self) -> [[f32; 2]; MAX_VOICES] {
        let mut t = [[0.0; 2]; MAX_VOICES];
        for (i, g) in t.iter_mut().enumerate().take(self.voices) {
            *g = voice_gains(i, self.voices, self.spread);
        }
        t
    }

    fn advance_phases(&mut self, inc: &[f64; MAX_VOICES]) {
        for (p, d) in self.phase.iter_mut().zip(inc) {
            let next = *p + d;
            *p = next - next.floor();
        }
    }
}

impl Device for Ensemble {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &DESCRIPTOR
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        self.sample_rate = info.sample_rate.hz() as f32;
        self.line = Self::line_for(self.sample_rate);
        self.set_times();
        self.reset();
    }

    fn reset(&mut self) {
        self.fresh = true;
        self.rest = false;
        self.line.clear();
        self.tone_y = [0.0; 2];
        for (i, p) in self.phase.iter_mut().enumerate() {
            let q = i as f64 * PHASE_STEP;
            *p = q - q.floor();
        }
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        let v = finite(plain);
        match id.0 {
            P_VOICES => self.voices = v.round().clamp(1.0, 8.0) as usize,
            P_RATE => self.rate = v.clamp(0.05, 10.0),
            P_DEPTH => self.depth = v.clamp(0.0, 1.0),
            P_DELAY => self.delay_ms = v.clamp(2.0, MAX_DELAY_MS),
            P_SPREAD => self.spread = v.clamp(0.0, 1.0),
            P_SHAPE => self.shape = v.clamp(0.0, 1.0),
            P_SKEW => self.skew = v.clamp(-1.0, 1.0),
            P_DETUNE => self.detune = v.clamp(0.0, 1.0),
            P_TONE => self.tone = v.clamp(1_000.0, 20_000.0),
            P_MIX => self.mix = v.clamp(0.0, 1.0),
            P_DEPTH_TRIM => self.depth_trim = v.clamp(-1.0, 1.0),
            _ => {}
        }
    }

    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        let inputs = [*ctx.input(IN_L), *ctx.input(IN_R)];
        let cv = clean(batch_mean(ctx.input(DEPTH_CV)));
        let depth_target = (self.depth + self.depth_trim * cv).clamp(0.0, 1.0);
        let targets = self.gain_targets();
        if self.fresh {
            self.rate_sm.set_immediate(self.rate);
            self.depth_sm.set_immediate(depth_target);
            self.delay_sm.set_immediate(self.delay_ms);
            self.mix_sm.set_immediate(self.mix);
            for (s, t) in self.gain_sm.iter_mut().zip(targets) {
                s[0].set_immediate(t[0]);
                s[1].set_immediate(t[1]);
            }
            self.fresh = false;
        }
        self.rate_sm.advance(self.rate, BATCH);
        let depth = self.depth_sm.advance(depth_target, BATCH);
        let delay = self.delay_sm.advance(self.delay_ms, BATCH);
        let mix = self.mix_sm.advance(self.mix, BATCH);
        let mut gains = [[Ramp::constant(0.0); 2]; MAX_VOICES];
        for ((s, t), g) in self.gain_sm.iter_mut().zip(targets).zip(&mut gains) {
            g[0] = s[0].advance(t[0], BATCH);
            g[1] = s[1].advance(t[1], BATCH);
        }
        let inc = self.increments(self.rate_sm.value());
        let ms = 0.001 * f64::from(self.sample_rate);
        let (shape, skew) = (f64::from(self.shape), f64::from(self.skew));
        let a = self.tone_coefficient();

        let mut outs = [[0.0f32; BATCH]; 2];
        for n in 0..BATCH {
            let l = finite(inputs[0][n]);
            let r = finite(inputs[1][n]);
            let d_ms = f64::from(delay.at(n));
            let swing = f64::from(depth.at(n) * DEPTH_MS);
            let mut wet = [0.0f32; 2];
            for (i, g) in gains.iter().enumerate() {
                let (gl, gr) = (g[0].at(n), g[1].at(n));
                if gl == 0.0 && gr == 0.0 {
                    continue;
                }
                let m = curve(self.phase[i], shape, skew);
                let tap = self.line.read(((d_ms + swing * m) * ms) as f32);
                wet[0] += tap * gl;
                wet[1] += tap * gr;
            }
            self.line.write(0.5 * (l + r));
            self.advance_phases(&inc);
            for c in 0..2 {
                let y = flush_denormal(self.tone_y[c] + a * (wet[c] - self.tone_y[c]));
                self.tone_y[c] = y;
                let w = if a >= 1.0 { wet[c] } else { y };
                let dry = if c == 0 { l } else { r };
                let m = mix.at(n);
                outs[c][n] = if m <= 0.0 {
                    dry
                } else {
                    dry * (1.0 - m) + w * m
                };
            }
        }
        *ctx.output(OUT_L) = outs[0];
        *ctx.output(OUT_R) = outs[1];

        let settled = |s: &BlockSmoother, t: f32| s.value().to_bits() == t.to_bits();
        self.rest = self.line.holds_only_zeros()
            && self.tone_y.iter().all(|y| y.to_bits() == 0)
            && settled(&self.rate_sm, self.rate)
            && settled(&self.depth_sm, depth_target)
            && settled(&self.delay_sm, self.delay_ms)
            && settled(&self.mix_sm, self.mix)
            && self
                .gain_sm
                .iter()
                .zip(targets)
                .all(|(s, t)| settled(&s[0], t[0]) && settled(&s[1], t[1]));
    }

    fn quiescent(&self) -> bool {
        self.rest
    }

    fn idle_advance(&mut self, frames: usize) {
        let inc = self.increments(self.rate_sm.value());
        for _ in 0..frames {
            self.advance_phases(&inc);
        }
    }
}

#[cfg(test)]
mod tests;
