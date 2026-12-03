//! The blocks of the physical-modelling instrument: a modal bar, a mallet, a noisy breath, a bow
//! friction curve and a bore with a reed or a jet. An original design from the textbook of
//! digital waveguides and modal synthesis (Smith, Karplus and Strong, Adrien); the string is
//! [`crate::pluck::PluckString`], the voices and the device are in `atomik-devices`.
//!
//! * **Bar.** [`Bar`] is a bank of up to [`BAR_MODES`] two-pole resonators (a struck bar, a bell,
//!   a chime). Its partials come from a tuning (a free bar, a tuned marimba bar, a bell, a
//!   harmonic set), the decay of each is the sum of a rate that is the same for all (the
//!   `decay`) and one that grows with the square of the frequency (the loss of the material: wood
//!   rings short and dull, metal rings long), and the level of each follows where the bar is
//!   struck. The coefficients and the states are `f64`, so a low bar is in tune at 192 kHz, and a
//!   mode above 45 % of the sample rate is left out.
//! * **Mallet.** [`Mallet`] is the strike: a half-sine pulse of the contact time of the mallet
//!   (a hard mallet is short and bright, a soft one long and dull, and a strong blow is shorter)
//!   with the impulse it gives, run through the comb of the strike position.
//! * **Breath.** [`Breath`] is white noise through a one-pole low-pass at unit variance, for the
//!   noise of a breath and of a bow.
//! * **Bow.** [`bow_injection`] is the stick-slip friction: the bow takes the string with it
//!   while the two move together and lets go beyond a limit force. The value in the loop after
//!   it is between the speed of the loop and the speed of the bow, so the loop stays bounded.
//! * **Bore.** [`Bore`] closes a [`crate::pluck::PluckString`] into a tube: a reed tube is
//!   closed at one end (half a period round the loop, the sign turned: odd partials) and a flute
//!   is open at both (a whole period, with a jet delay in the loop). Blown, the reed is the
//!   pressure-difference table of Smith and the jet is a cubic with a gain that grows with the
//!   breath; the rest of the exciters are added into the loop. The line is shortened by the exact
//!   delays of the loss and of the jet, so the pitch is right at every sample rate.
//!
//! Everything is deterministic for a given seed (`+ - * /`, `sqrt` and the deterministic `exp2`
//! and sine), allocation-free after construction, flushed against denormals, and a value that is
//! not finite clears the block instead of spreading.

use crate::DelayLine;
use crate::det_math::{exp2_det_f64, flush_denormal};
use crate::det_trig::{cos_cycles, sin_cycles};
use crate::pluck::{
    LOOP_GAIN_MAX, LoopShape, MAX_DISPERSION, MAX_HZ_SHARE, MIN_HZ, PluckString, STAGES,
    StringTone, allpass_delay, lowpass_delay, lowpass_gain,
};
use crate::rng::Rng;

#[cfg(test)]
mod tests;

/// Modes of a bar.
pub const BAR_MODES: usize = 12;
/// `3 log2(10)`: a fall by 60 dB as a power of two.
const THREE_LOG2_10: f64 = 9.965_784_284_662_087;
/// The highest mode as a share of the sample rate.
const MODE_LIMIT: f64 = 0.45;
/// The highest mode in Hz: partials above the range of hearing add nothing but peaks, and
/// would make a bar louder at a higher sample rate.
const MODE_LIMIT_HZ: f64 = 20_000.0;
/// The lowest modes whose speed a bow reads, and the highest frequency it reads (a share of the
/// sample rate: the feedback has a sample of delay, which turns it the wrong way beyond a
/// quarter).
const SENSED_MODES: usize = 3;
const SENSED_LIMIT: f64 = 0.15;
/// The most a value in a loop of this module may be.
pub const LOOP_LIMIT: f32 = 4.0;

/// The names of the bar tunings, in the order of [`BAR_RATIOS`].
pub const BAR_TUNING_NAMES: [&str; 4] = ["Free bar", "Marimba", "Bell", "Harmonic"];

/// The frequency of each mode over the first one, per tuning. The free bar is the uniform beam
/// with free ends, the marimba is a bar cut so that its second and third partials are two octaves
/// and three octaves and a third above (1 : 4 : 10), the bell is the set of a struck bell without
/// its hum, the harmonic set is that of a string.
pub static BAR_RATIOS: [[f64; BAR_MODES]; 4] = [
    [
        1.0, 2.756, 5.404, 8.933, 13.344, 18.64, 24.81, 31.87, 39.81, 48.63, 58.34, 68.9,
    ],
    [
        1.0, 4.0, 10.0, 18.0, 28.0, 40.0, 54.0, 70.0, 88.0, 108.0, 130.0, 154.0,
    ],
    [
        1.0, 1.19, 1.5, 2.0, 2.51, 2.66, 3.01, 4.07, 4.17, 5.43, 6.8, 8.2,
    ],
    [
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0,
    ],
];

fn finite_or(x: f32, fallback: f32) -> f32 {
    if x.is_finite() { x } else { fallback }
}

/// What a bar sounds like.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarTone {
    /// Seconds the first mode takes to fall by 60 dB (5 ms to 60 s).
    pub decay_s: f32,
    /// The material, 0 (wood: the higher modes die at once) to 1 (metal or glass: they ring).
    pub material: f32,
    /// A tilt of the loss, 0 (dull: it is four times as strong) to 1 (bright: a quarter).
    pub brightness: f32,
    /// Where the bar is struck, 0 (at an end) to 1 (in the middle: the even modes are lost).
    pub position: f32,
    /// The tuning, an index into [`BAR_RATIOS`].
    pub tuning: usize,
}

#[derive(Debug, Clone, Copy, Default)]
struct Mode {
    /// The input gain that makes a unit impulse ring with the amplitude of the mode's level.
    b0: f64,
    /// The input gain that gives the mode a gain of its level at its resonance (a sustained drive).
    bd: f64,
    /// One over the angle a sample turns the mode by (the speed of a mode in the units of its
    /// position).
    speed: f64,
    a1: f64,
    a2: f64,
    y1: f64,
    y2: f64,
}

/// A bank of up to twelve resonators tuned as a bar.
#[derive(Debug, Clone)]
pub struct Bar {
    sample_rate: f64,
    modes: [Mode; BAR_MODES],
    active: usize,
    boost: f32,
    velocity: f32,
    primed: bool,
    last: [u32; 6],
}

impl Bar {
    /// A silent bar for `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: f64::from(sample_rate.max(8_000.0)),
            modes: [Mode::default(); BAR_MODES],
            active: 0,
            boost: 1.0,
            velocity: 0.0,
            primed: false,
            last: [0; 6],
        }
    }

    /// How much a sustained noise has to be scaled for the first mode to ring with about the
    /// level of the noise (a mode is a narrow band, so a long decay takes in little of it): the
    /// square root of the inverse of the share of the spectrum the mode listens to.
    pub fn boost(&self) -> f32 {
        self.boost
    }

    /// Clears the ringing; the next [`Bar::set`] recomputes the coefficients.
    pub fn reset(&mut self) {
        for m in &mut self.modes {
            m.y1 = 0.0;
            m.y2 = 0.0;
        }
        self.velocity = 0.0;
        self.primed = false;
    }

    /// The speed of the surface of the bar as of the last sample: the change in a sample of each
    /// of the lowest modes over the angle it turns, summed. A bow reads this (a mode is in step with the force on it
    /// in its speed, a quarter of a turn behind in its position).
    pub fn velocity(&self) -> f32 {
        self.velocity
    }

    /// Tunes the bar to `hz` (the first mode; clamped to 20 Hz and the mode limit) with `tone`.
    /// Calling it again with the same arguments does nothing; a sounding bar keeps its states, so
    /// a change glides without a click.
    pub fn set(&mut self, hz: f32, tone: &BarTone) {
        let key = [
            hz.to_bits(),
            tone.decay_s.to_bits(),
            tone.material.to_bits(),
            tone.brightness.to_bits(),
            tone.position.to_bits(),
            tone.tuning as u32,
        ];
        if self.primed && key == self.last {
            return;
        }
        self.last = key;
        self.primed = true;
        let sr = self.sample_rate;
        let f1 = f64::from(finite_or(hz, 220.0)).clamp(20.0, MODE_LIMIT * sr);
        let decay = f64::from(finite_or(tone.decay_s, 1.0)).clamp(0.005, 60.0);
        let material = f64::from(finite_or(tone.material, 0.5)).clamp(0.0, 1.0);
        let bright = f64::from(finite_or(tone.brightness, 0.5)).clamp(0.0, 1.0);
        let place = 0.04 + 0.46 * f64::from(finite_or(tone.position, 0.3)).clamp(0.0, 1.0);
        let ratios = &BAR_RATIOS[tone.tuning.min(BAR_RATIOS.len() - 1)];
        // The loss of the material: a rate (of the 60 dB fall) per second and per (kHz)^2.
        let wood = 3.0;
        let metal = 0.01;
        let loss = (wood + (metal - wood) * material) * exp2_det_f64(2.0 - 4.0 * bright);
        let mut active = 0;
        for (k, (m, &ratio)) in self.modes.iter_mut().zip(ratios).enumerate() {
            let f = f1 * ratio;
            if f > (MODE_LIMIT * sr).min(MODE_LIMIT_HZ) {
                continue;
            }
            active = k + 1;
            let khz = f * 0.001;
            let rate = 1.0 / decay + loss * khz * khz;
            let r = exp2_det_f64(-THREE_LOG2_10 * rate / sr);
            let cycles = f / sr;
            // The level of a mode at the strike position, and the tilt of the partials.
            let shape = sin_cycles(0.5 * (k as f64 + 1.0) * place).abs() + 0.02;
            let gain = shape / ratio.sqrt();
            m.a1 = 2.0 * r * cos_cycles(cycles);
            m.a2 = -r * r;
            m.b0 = gain * sin_cycles(cycles);
            m.bd = 2.0 * (1.0 - r) * m.b0;
            m.speed = if k < SENSED_MODES && cycles < SENSED_LIMIT {
                1.0 / (std::f64::consts::TAU * cycles)
            } else {
                0.0
            };
            if k == 0 {
                self.boost = (std::f64::consts::PI / (2.0 * (1.0 - r))).sqrt() as f32;
            }
        }
        for m in &mut self.modes[active..] {
            *m = Mode::default();
        }
        self.active = active;
    }

    /// One sample of a bar that is struck: `x` is an impulse (a unit impulse rings every mode at
    /// its own level, whatever its decay). Returns the sum of the modes.
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        self.run(x, false)
    }

    /// One sample of a bar that is driven (bowed, blown or fed a sound): every mode has a gain
    /// of its level at its resonance, so a sustained drive does not grow with the decay.
    #[inline]
    pub fn tick_driven(&mut self, x: f32) -> f32 {
        self.run(x, true)
    }

    #[inline]
    fn run(&mut self, x: f32, driven: bool) -> f32 {
        let x = f64::from(x);
        let mut sum = 0.0f64;
        let mut speed = 0.0f64;
        for m in &mut self.modes[..self.active] {
            let b = if driven { m.bd } else { m.b0 };
            let mut y = b * x + m.a1 * m.y1 + m.a2 * m.y2;
            if y.abs() < 1e-30 {
                y = 0.0;
            }
            speed += (y - m.y1) * m.speed;
            m.y2 = m.y1;
            m.y1 = y;
            sum += y;
        }
        if !sum.is_finite() || !speed.is_finite() {
            self.reset();
            return 0.0;
        }
        self.velocity = speed as f32;
        sum as f32
    }
}

/// How a bar, a string or a tube is struck.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrikeParams {
    /// The period of the fundamental in samples (the position comb is a share of it).
    pub period: f32,
    /// The contact time of the mallet, seconds.
    pub contact_s: f32,
    /// The impulse the mallet gives (the sum of the pulse over its samples).
    pub impulse: f32,
    /// Where the blow lands as a share of the length (`0` for no comb).
    pub position: f32,
}

/// The excitation of a strike: a half-sine pulse and the comb of its position.
#[derive(Debug, Clone)]
pub struct Mallet {
    sample_rate: f32,
    line: DelayLine,
    comb: f32,
    index: u32,
    length: u32,
    amp: f32,
    remaining: u32,
}

impl Mallet {
    /// A mallet for `sample_rate` (allocates the comb, non-RT).
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let max_period = (f64::from(sr) / 20.0).ceil() as usize;
        Self {
            sample_rate: sr,
            line: DelayLine::new(max_period / 2 + 8),
            comb: 0.0,
            index: 0,
            length: 0,
            amp: 0.0,
            remaining: 0,
        }
    }

    /// Silences the mallet.
    pub fn reset(&mut self) {
        self.line.clear();
        self.remaining = 0;
        self.length = 0;
        self.index = 0;
    }

    /// True while the pulse is still coming.
    pub fn active(&self) -> bool {
        self.remaining > 0
    }

    /// Starts a blow.
    pub fn start(&mut self, p: &StrikeParams) {
        self.line.clear();
        let sr = f64::from(self.sample_rate);
        let contact = f64::from(finite_or(p.contact_s, 0.002)).clamp(0.000_05, 0.05);
        let n = (contact * sr).round().max(2.0);
        self.length = n as u32;
        self.index = 0;
        // The sum of `sin(pi (i + 1/2) / n)` over a pulse is about `2n / pi`.
        self.amp = finite_or(p.impulse, 0.0).max(0.0) * (std::f64::consts::PI / (2.0 * n)) as f32;
        let period = f64::from(finite_or(p.period, 100.0)).clamp(4.0, sr / 20.0);
        let position = f64::from(finite_or(p.position, 0.0)).clamp(0.0, 0.5);
        let comb = (position * period).min((self.line.max_delay() - 1) as f64);
        self.comb = if comb > 0.0 {
            comb.max(1.0) as f32
        } else {
            0.0
        };
        self.remaining = self.length + self.comb.ceil() as u32 + 2;
    }

    /// The next sample of the blow (0 once it is over).
    #[inline]
    pub fn sample(&mut self) -> f32 {
        if self.remaining == 0 {
            return 0.0;
        }
        self.remaining -= 1;
        let e = if self.index < self.length {
            let phase = 0.5 * (f64::from(self.index) + 0.5) / f64::from(self.length);
            self.index += 1;
            self.amp * sin_cycles(phase) as f32
        } else {
            0.0
        };
        let out = if self.comb > 0.0 {
            e - self.line.read(self.comb)
        } else {
            e
        };
        self.line.write(e);
        out
    }
}

/// White noise through a one-pole low-pass at unit variance.
#[derive(Debug, Clone)]
pub struct Breath {
    sample_rate: f32,
    rng: Rng,
    lp: f32,
    coef: f32,
    norm: f32,
}

impl Breath {
    /// A noise source of `sample_rate`, seeded with `seed`, with the cutoff at 2 kHz.
    pub fn new(sample_rate: f32, seed: u64) -> Self {
        let mut b = Self {
            sample_rate: sample_rate.max(8_000.0),
            rng: Rng::new(seed),
            lp: 0.0,
            coef: 1.0,
            norm: 1.0,
        };
        b.set_cutoff(2_000.0);
        b
    }

    /// Starts a new noise stream from `seed` (the filter is cleared).
    pub fn reseed(&mut self, seed: u64) {
        self.rng = Rng::new(seed);
        self.lp = 0.0;
    }

    /// The low-pass corner in Hz (50 Hz up to 45 % of the sample rate).
    pub fn set_cutoff(&mut self, hz: f32) {
        let sr = f64::from(self.sample_rate);
        let hz = f64::from(finite_or(hz, 2_000.0)).clamp(50.0, MODE_LIMIT * sr);
        let c = 1.0 - exp2_det_f64(-std::f64::consts::TAU * hz / sr * std::f64::consts::LOG2_E);
        self.coef = c as f32;
        // Uniform noise has a variance of 1/3 and the low-pass keeps `c / (2 - c)` of it.
        self.norm = (3.0 * (2.0 - c) / c).sqrt() as f32;
    }

    /// The next sample.
    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        self.lp += self.coef * (self.rng.next_bipolar() - self.lp);
        self.lp * self.norm
    }
}

/// The friction of a bow: how much of the difference `delta` between the speed of the bow and the
/// speed of the string is taken up, `0..=1` (1 while they move together). `slope` is `1` for a
/// heavy bow and `5` for a light one.
#[inline]
pub fn bow_friction(delta: f32, slope: f32) -> f32 {
    let s = (slope * delta).abs() + 0.75;
    let s2 = s * s;
    (1.0 / (s2 * s2)).min(1.0)
}

/// What a bow adds to a loop that returns `returned`: the part of the difference to `speed` that
/// the friction takes up. `returned + bow_injection(..)` is between the two speeds.
#[inline]
pub fn bow_injection(returned: f32, speed: f32, slope: f32) -> f32 {
    let d = speed - returned;
    d * bow_friction(d, slope)
}

/// A string that is bowed: two delay lines (the part between the nut and the bow and the part
/// between the bow and the bridge) with the loss and the stiffness of the string in the bridge
/// path, and the bow in the middle. The bow takes up the difference between its speed and the
/// speed of the string (the two waves that arrive at it) by the friction curve and sends it both
/// ways. Tuned like [`PluckString`]: the lines are the period less the exact delay of the loss
/// and of the dispersion at the fundamental.
#[derive(Debug, Clone)]
pub struct BowedString {
    sample_rate: f64,
    neck: DelayLine,
    bridge: DelayLine,
    lp: f32,
    lp_pole: f32,
    lp_in: f32,
    gain: f32,
    ap: [f32; STAGES],
    ap_coef: f32,
    stages: usize,
    d_neck: f32,
    d_bridge: f32,
    t_neck: f32,
    t_bridge: f32,
    s_neck: f32,
    s_bridge: f32,
    remaining: u32,
    primed: bool,
    last: [u32; 5],
}

impl BowedString {
    /// A silent string for `sample_rate` (allocates the two lines, non-RT).
    pub fn new(sample_rate: f32) -> Self {
        let sr = f64::from(sample_rate.max(8_000.0));
        let max = (sr / MIN_HZ).ceil() as usize + 8;
        Self {
            sample_rate: sr,
            neck: DelayLine::new(max),
            bridge: DelayLine::new(max),
            lp: 0.0,
            lp_pole: 0.0,
            lp_in: 1.0,
            gain: 0.0,
            ap: [0.0; STAGES],
            ap_coef: 0.0,
            stages: 0,
            d_neck: 50.0,
            d_bridge: 50.0,
            t_neck: 50.0,
            t_bridge: 50.0,
            s_neck: 0.0,
            s_bridge: 0.0,
            remaining: 0,
            primed: false,
            last: [0; 5],
        }
    }

    /// Silences the string; the next [`BowedString::set_pitch`] jumps to its pitch.
    pub fn reset(&mut self) {
        self.neck.clear();
        self.bridge.clear();
        self.lp = 0.0;
        self.ap = [0.0; STAGES];
        self.primed = false;
        self.remaining = 0;
    }

    /// Tunes the string to `hz` (clamped like [`PluckString::set_pitch`]) with the loop of `tone`
    /// and the bow `place` (the share of the string between the bow and the bridge,
    /// `0.03..=0.5`). A string that was silent jumps to the pitch; a sounding one moves its lines
    /// linearly over `steps` samples.
    pub fn set_pitch(&mut self, hz: f32, tone: &StringTone, place: f32, steps: u32) {
        let key = [
            hz.to_bits(),
            tone.decay_s.to_bits(),
            tone.brightness.to_bits(),
            tone.stiffness.to_bits(),
            place.to_bits(),
        ];
        if self.primed && key == self.last {
            return;
        }
        self.last = key;
        let sr = self.sample_rate;
        let hz = if hz.is_finite() { f64::from(hz) } else { 220.0 };
        let f0 = hz.clamp(MIN_HZ, MAX_HZ_SHARE * sr);
        let cycles = f0 / sr;
        let period = sr / f0;

        let bright = f64::from(finite_or(tone.brightness, 0.5)).clamp(0.0, 1.0);
        let cutoff = (f0 * exp2_det_f64(2.0 + 6.0 * bright)).min(0.45 * sr);
        let pole = exp2_det_f64(-std::f64::consts::TAU * cutoff / sr * std::f64::consts::LOG2_E);
        let lp_delay = lowpass_delay(pole, cycles);

        let stiff = f64::from(finite_or(tone.stiffness, 0.0)).clamp(0.0, 1.0);
        let mut coef = -MAX_DISPERSION * stiff;
        let mut stages = if coef < -1e-3 { STAGES } else { 0 };
        let mut ap_delay = 0.0;
        while stages > 0 {
            ap_delay = allpass_delay(coef, cycles) * stages as f64;
            if period - lp_delay - ap_delay >= 8.0 {
                break;
            }
            coef *= 0.5;
            if coef > -1e-3 {
                stages = 0;
                ap_delay = 0.0;
            }
        }
        let total = (period - lp_delay - ap_delay).max(8.0);
        let place = f64::from(finite_or(place, 0.15)).clamp(0.03, 0.5);
        let bridge = (total * place).max(2.0);
        let neck = (total - bridge).max(2.0);

        let decay = f64::from(finite_or(tone.decay_s, 1.0)).clamp(0.005, 60.0);
        let at_f0 = exp2_det_f64(-THREE_LOG2_10 / (decay * f0));
        let gain = (at_f0 / lowpass_gain(pole, cycles)).min(LOOP_GAIN_MAX);

        self.lp_pole = pole as f32;
        self.lp_in = (1.0 - pole) as f32;
        self.gain = gain as f32;
        self.ap_coef = coef as f32;
        if self.stages == 0 && stages > 0 {
            self.ap = [0.0; STAGES];
        }
        self.stages = stages;
        let max = (self.neck.max_delay() - 2) as f32;
        self.t_neck = (neck as f32).min(max);
        self.t_bridge = (bridge as f32).min(max);
        if !self.primed || steps == 0 {
            self.d_neck = self.t_neck;
            self.d_bridge = self.t_bridge;
            self.remaining = 0;
        } else {
            self.remaining = steps;
            self.s_neck = (self.t_neck - self.d_neck) / steps as f32;
            self.s_bridge = (self.t_bridge - self.d_bridge) / steps as f32;
        }
        self.primed = true;
    }

    /// One sample with the bow at `speed` and the friction `slope`. Returns the wave that arrives
    /// at the bridge (a sawtooth for a string that is bowed well).
    #[inline]
    pub fn tick(&mut self, speed: f32, slope: f32) -> f32 {
        if self.remaining > 0 {
            self.d_neck += self.s_neck;
            self.d_bridge += self.s_bridge;
            self.remaining -= 1;
            if self.remaining == 0 {
                self.d_neck = self.t_neck;
                self.d_bridge = self.t_bridge;
            }
        }
        // The wave that comes back from the nut, and the one from the bridge (dispersed and
        // lowered by the loss of the string).
        let from_nut = -self.neck.read(self.d_neck);
        let raw = self.bridge.read(self.d_bridge);
        let mut y = raw;
        let a = self.ap_coef;
        for s in &mut self.ap[..self.stages] {
            let out = a * y + *s;
            *s = flush_denormal(y - a * out);
            y = out;
        }
        self.lp = flush_denormal(self.lp_in * y + self.lp_pole * self.lp);
        let from_bridge = -self.gain * self.lp;
        let velocity = from_nut + from_bridge;
        // The bow takes up half the difference to its speed into each of the two waves.
        let delta = speed - velocity;
        let take = 0.5 * delta * bow_friction(delta, slope);
        let to_nut = (from_bridge + take).clamp(-LOOP_LIMIT, LOOP_LIMIT);
        let to_bridge = (from_nut + take).clamp(-LOOP_LIMIT, LOOP_LIMIT);
        // The sound is the force on the bridge: the wave that is on its way there.
        let out = raw;
        if !out.is_finite() || !to_nut.is_finite() || !to_bridge.is_finite() {
            self.reset();
            return 0.0;
        }
        self.neck.write(to_nut);
        self.bridge.write(to_bridge);
        out
    }
}

/// The kind of bore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoreKind {
    /// Closed at one end with a reed: half a period round the loop, sign turned.
    Reed,
    /// Open at both ends with a jet: a whole period, the jet delay in the loop.
    Flute,
}

/// How the bore is driven in a sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BoreDrive {
    /// Breath: `pressure` (`0..=1`, with its noise already in it), the stiffness of the reed or
    /// the jet (`0..=1`) and a noise for the jet.
    Blown {
        /// Breath pressure.
        pressure: f32,
        /// Stiffness of the reed, or the gain share of the jet.
        stiffness: f32,
        /// Noise added into the jet.
        noise: f32,
    },
    /// Anything else, added into the loop.
    Linear(f32),
    /// A bow: speed and the slope of the friction.
    Bowed {
        /// Speed of the bow.
        speed: f32,
        /// Slope of the friction curve (1 to 5).
        slope: f32,
    },
}

/// The jet delay as a share of the period.
const JET_SHARE: f64 = 0.3;

/// The part of a tube that is not the line: the jet delay, and the shape of the loop. The line is
/// a [`PluckString`] that the voice owns and passes in.
#[derive(Debug, Clone)]
pub struct Bore {
    kind: BoreKind,
    jet: Vec<f32>,
    mask: usize,
    write: usize,
    delay: usize,
}

impl Bore {
    /// A bore for `sample_rate` (allocates the jet delay, non-RT).
    pub fn new(sample_rate: f32) -> Self {
        let sr = f64::from(sample_rate.max(8_000.0));
        let size = ((sr / 20.0 * JET_SHARE).ceil() as usize + 8).next_power_of_two();
        Self {
            kind: BoreKind::Reed,
            jet: vec![0.0; size],
            mask: size - 1,
            write: 0,
            delay: 0,
        }
    }

    /// Silences the bore.
    pub fn reset(&mut self) {
        self.jet.fill(0.0);
        self.write = 0;
    }

    /// The kind of the bore as last started.
    pub fn kind(&self) -> BoreKind {
        self.kind
    }

    /// Starts a note of `kind` at `hz` (the jet delay is fixed for the note) and tunes `line`.
    pub fn start(
        &mut self,
        kind: BoreKind,
        sample_rate: f32,
        line: &mut PluckString,
        hz: f32,
        tone: &StringTone,
    ) {
        self.kind = kind;
        self.delay = match kind {
            BoreKind::Reed => 0,
            BoreKind::Flute => {
                let period = f64::from(sample_rate.max(8_000.0)) / f64::from(hz.max(20.0));
                ((JET_SHARE * period).round() as usize).clamp(1, self.mask - 2)
            }
        };
        self.tune(line, hz, tone, 0);
    }

    /// Tunes `line` to `hz` for the loop of the bore (the delay of a note stays what it was when
    /// it started).
    pub fn tune(&self, line: &mut PluckString, hz: f32, tone: &StringTone, steps: u32) {
        let shape = match self.kind {
            BoreKind::Reed => LoopShape {
                share: 0.5,
                extra: 0.0,
            },
            BoreKind::Flute => LoopShape {
                share: 1.0,
                extra: self.delay as f32,
            },
        };
        line.set_pitch_shaped(hz, tone, steps, shape);
    }

    /// One sample: the loop of `line` with `drive`. Returns the value written into the loop.
    #[inline]
    pub fn tick(&mut self, line: &mut PluckString, drive: BoreDrive) -> f32 {
        let kind = self.kind;
        let (mask, delay) = (self.mask, self.delay);
        let (jet, write) = (&mut self.jet, &mut self.write);
        let v = line.tick_with(|base| {
            let v = match kind {
                BoreKind::Reed => match drive {
                    BoreDrive::Blown {
                        pressure,
                        stiffness,
                        ..
                    } => {
                        // The reed: the pressure difference across it opens or shuts it.
                        let diff = -base - pressure;
                        let slope = 0.1 + 0.4 * stiffness.clamp(0.0, 1.0);
                        let open = (0.7 - slope * diff).clamp(-1.0, 1.0);
                        pressure + diff * open
                    }
                    BoreDrive::Linear(e) => -base + e,
                    BoreDrive::Bowed { speed, slope } => -base + bow_injection(-base, speed, slope),
                },
                BoreKind::Flute => {
                    let (into, blown) = match drive {
                        BoreDrive::Blown {
                            pressure,
                            stiffness,
                            noise,
                        } => {
                            let gain = 0.3 + (1.4 + 0.8 * stiffness.clamp(0.0, 1.0)) * pressure;
                            (gain * base + noise, true)
                        }
                        _ => (base, false),
                    };
                    jet[*write & mask] = into;
                    let j = jet[write.wrapping_sub(delay) & mask];
                    *write = (*write + 1) & mask;
                    let w = if blown {
                        let c = j.clamp(-1.0, 1.0);
                        c - c * c * c
                    } else {
                        j
                    };
                    match drive {
                        BoreDrive::Linear(e) => w + e,
                        BoreDrive::Bowed { speed, slope } => w + bow_injection(w, speed, slope),
                        BoreDrive::Blown { .. } => w,
                    }
                }
            };
            flush_denormal(v.clamp(-LOOP_LIMIT, LOOP_LIMIT))
        });
        if !v.is_finite() {
            self.reset();
        }
        v
    }
}
