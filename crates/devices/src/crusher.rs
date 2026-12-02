//! `atomik.crusher`: a four-stage effect for hard, moving sounds: **squash**, **distort**,
//! **filter** and **follow**. A squashing compressor, one of five distortions, a resonant
//! multimode filter, and an envelope follower and an LFO that move the filter's cutoff. Two CV
//! inputs and two CV outputs let it be patched like the other effects.
//!
//! # Signal flow (per channel; the squash detector and the followers are stereo-linked)
//!
//! ```text
//! x -> input gain -+-> squash -> distortion -> 20 Hz high-pass -> filter -+-> mix -> output gain
//!                  |                                                        |
//!                  +--------------------- dry ------------------------------+
//!                  +-> envelope follower -+
//!                                         +-> cutoff = base * 2^(4 follow * env + 3 lfo.depth * lfo + 4 trim * cv)
//!                  LFO ------------------+
//! ```
//!
//! * **Squash** (0..1) is a feed-forward compressor with one detector on the louder channel
//!   (attack 1 ms, release 120 ms). The ratio rises from 1:1 to 20:1, the threshold falls from
//!   -4 dB to -40 dB, and half of the reduction at a 0 dB peak is made up. At 0 the stage is
//!   skipped.
//! * **Distortion** picks the curve; `drive` (0..1, plus `drive_cv_in` times its trim) is how hard:
//!   *Overdrive* (a soft odd clip), *Fold* (a triangle folder that wraps back above the
//!   ceiling), *Crush* (bit depth 16 down to 3 and a sample rate divided by up to 16), *Rectify*
//!   (blends from the signal to its absolute value, an octave up) and *Fuzz* (a hard asymmetric
//!   clip). The curves run at the host rate with first-order antiderivative anti-aliasing where
//!   they have one; Crush aliases on purpose. Up to 36 dB of drive. A change of type crossfades
//!   over 64 samples. A 20 Hz high-pass after the stage takes out the offset the asymmetric
//!   curves make.
//! * **Filter** is a 12 dB/oct state-variable filter: lowpass, bandpass, highpass or notch. `resonance`
//!   0..1 runs from no peak to a Q of 20 and never self-oscillates; the bandpass has unity gain at its
//!   centre. The cutoff is the knob, moved in octaves by the follower (`follow_amount` -1..+1,
//!   four octaves, the follower reads the input after the input gain with `follow_attack` and
//!   `follow_release`), by the LFO (`lfo_depth` 0..1, three octaves, `lfo_rate` 0.05..20 Hz, sine,
//!   triangle, saw or square) and by `cutoff_cv_in` (the batch mean, four octaves times
//!   `cutoff_cv_trim`). The cutoff is worked out every sample.
//! * **CV out.** `env_cv_out` is the follower's level limited to 0..1, `lfo_cv_out` the LFO,
//!   -1..+1, one value per sample.
//! * `mix` blends the input (after the input gain) with the processed signal; `output` is
//!   -24..+12 dB. Gains, squash, drive and mix are smoothed per batch (10 ms). Deterministic maths;
//!   non-finite input samples count as 0; no latency; allocation-free after construction.
//! * The LFO runs free, so the device is never skipped as idle.

use crate::bypass::{Bypassable, bypass_param};
use crate::cv_in::{batch_mean, clean};
use crate::tool_support::{
    audio_in, audio_out, choice, cv_in, cv_out, expo, finite, linear, time_coef, trim,
};
use atomik_core::{BATCH, ParamDescriptor, ParamId, Unit};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, PrepareInfo, ProcessContext,
    SocketDescriptor, SocketId,
};
use atomik_dsp::{
    Biquad, BiquadCoeffs, BiquadShape, Bitcrush, BlockSmoother, Lfo, LfoShape, Shaper, ShaperKind,
    Svf, exp2_det, exp2_det_f64, log2_det,
};

const P_INPUT: u32 = 0;
const P_SQUASH: u32 = 1;
const P_DISTORTION: u32 = 2;
const P_DRIVE: u32 = 3;
const P_FILTER_TYPE: u32 = 4;
const P_CUTOFF: u32 = 5;
const P_RESONANCE: u32 = 6;
const P_FOLLOW_AMOUNT: u32 = 7;
const P_FOLLOW_ATTACK: u32 = 8;
const P_FOLLOW_RELEASE: u32 = 9;
const P_LFO_DEPTH: u32 = 10;
const P_LFO_RATE: u32 = 11;
const P_LFO_SHAPE: u32 = 12;
const P_CUTOFF_TRIM: u32 = 13;
const P_DRIVE_TRIM: u32 = 14;
const P_MIX: u32 = 15;
const P_OUTPUT: u32 = 16;

const DISTORTIONS: &[&str] = &["Overdrive", "Fold", "Crush", "Rectify", "Fuzz"];
const FILTERS: &[&str] = &["Lowpass", "Bandpass", "Highpass", "Notch"];
const LFO_SHAPES: &[&str] = &["Sine", "Triangle", "Saw", "Square"];

const LOG2_10_20: f32 = 0.166_096_4;
const DB_PER_OCTAVE: f32 = 6.020_6;
const RATIO_MAX: f32 = 20.0;
const SQUASH_ATTACK_MS: f32 = 1.0;
const SQUASH_RELEASE_MS: f32 = 120.0;
const DRIVE_MAX_DB: f32 = 36.0;
const FOLLOW_OCTAVES: f32 = 4.0;
const LFO_OCTAVES: f32 = 3.0;
const CV_OCTAVES: f32 = 4.0;
const TYPE_FADE: u32 = 64;
const SMOOTH_MS: f32 = 10.0;

static PARAMS: [ParamDescriptor; 18] = [
    linear(P_INPUT, "input", "Input", -24.0, 24.0, 0.0, Unit::Db),
    linear(P_SQUASH, "squash", "Squash", 0.0, 1.0, 0.4, Unit::Percent),
    choice(P_DISTORTION, "distortion", "Distortion", DISTORTIONS, 0.0),
    linear(P_DRIVE, "drive", "Drive", 0.0, 1.0, 0.4, Unit::Percent),
    choice(P_FILTER_TYPE, "filter_type", "Filter type", FILTERS, 0.0),
    expo(
        P_CUTOFF,
        "cutoff",
        "Cutoff",
        20.0,
        20_000.0,
        2_000.0,
        Unit::Hz,
    ),
    linear(
        P_RESONANCE,
        "resonance",
        "Resonance",
        0.0,
        1.0,
        0.3,
        Unit::Percent,
    ),
    linear(
        P_FOLLOW_AMOUNT,
        "follow_amount",
        "Follow amount",
        -1.0,
        1.0,
        0.0,
        Unit::Percent,
    ),
    expo(
        P_FOLLOW_ATTACK,
        "follow_attack",
        "Follow attack",
        0.1,
        100.0,
        5.0,
        Unit::Ms,
    ),
    expo(
        P_FOLLOW_RELEASE,
        "follow_release",
        "Follow release",
        5.0,
        2_000.0,
        150.0,
        Unit::Ms,
    ),
    linear(
        P_LFO_DEPTH,
        "lfo_depth",
        "LFO depth",
        0.0,
        1.0,
        0.0,
        Unit::Percent,
    ),
    expo(
        P_LFO_RATE,
        "lfo_rate",
        "LFO rate",
        0.05,
        20.0,
        1.0,
        Unit::Hz,
    ),
    choice(P_LFO_SHAPE, "lfo_shape", "LFO shape", LFO_SHAPES, 0.0),
    trim(P_CUTOFF_TRIM, "cutoff_cv_trim", "Cutoff CV trim"),
    trim(P_DRIVE_TRIM, "drive_cv_trim", "Drive CV trim"),
    linear(P_MIX, "mix", "Mix", 0.0, 1.0, 1.0, Unit::Percent),
    linear(P_OUTPUT, "output", "Output", -24.0, 12.0, 0.0, Unit::Db),
    bypass_param(17),
];

const IN_L: SocketId = SocketId(0);
const IN_R: SocketId = SocketId(1);
const CUTOFF_CV: SocketId = SocketId(2);
const DRIVE_CV: SocketId = SocketId(3);
const OUT_L: SocketId = SocketId(4);
const OUT_R: SocketId = SocketId(5);
const ENV_OUT: SocketId = SocketId(6);
const LFO_OUT: SocketId = SocketId(7);

static SOCKETS: [SocketDescriptor; 8] = [
    audio_in(0, "in_l", "In L"),
    audio_in(1, "in_r", "In R"),
    cv_in(2, "cutoff_cv_in", "Cutoff CV"),
    cv_in(3, "drive_cv_in", "Drive CV"),
    audio_out(4, "out_l", "Out L"),
    audio_out(5, "out_r", "Out R"),
    cv_out(6, "env_cv_out", "Envelope CV"),
    cv_out(7, "lfo_cv_out", "LFO CV"),
];

/// Static description of the crusher.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    stages: &[],
    type_id: "atomik.crusher",
    name: "Crusher",
    kind: DeviceKind::Effect,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// Factory registering [`Crusher`].
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: crate::bypass::matched(&DESCRIPTOR),
        create: || Box::new(Bypassable::new(Crusher::new())),
    }
}

#[inline]
fn lin(db: f32) -> f32 {
    exp2_det(db * LOG2_10_20)
}

/// What the distortion stage needs for a batch.
#[derive(Debug, Clone, Copy)]
struct DriveNow {
    /// 0..1.
    amount: f32,
}

/// One channel: the distortion engines, the offset filter and the filter.
#[derive(Debug, Clone)]
struct Lane {
    /// Overdrive, fold, fuzz.
    shapers: [Shaper; 3],
    crush: Bitcrush,
    dc: Biquad,
    svf: Svf,
}

impl Lane {
    fn new(sample_rate: f32) -> Self {
        let mut shapers = [
            Shaper::new(sample_rate),
            Shaper::new(sample_rate),
            Shaper::new(sample_rate),
        ];
        let kinds = [
            ShaperKind::SoftClip,
            ShaperKind::Fold,
            ShaperKind::HardAsymmetric,
        ];
        for (s, k) in shapers.iter_mut().zip(kinds) {
            s.set_kind(k);
            s.reset();
            s.set_adaa(k != ShaperKind::Fold);
        }
        Self {
            shapers,
            crush: Bitcrush::new(sample_rate),
            dc: Biquad::default(),
            svf: Svf::new(),
        }
    }

    fn reset(&mut self) {
        for s in &mut self.shapers {
            s.reset();
        }
        self.crush.reset();
        self.dc.reset();
        self.svf.reset();
    }

    /// One sample through distortion type `ty`.
    #[inline]
    fn distort(&mut self, ty: u8, x: f32, d: DriveNow) -> f32 {
        match ty {
            0 => self.shapers[0].process(x),
            1 => self.shapers[1].process(x),
            2 => self.crush.process(x),
            3 => x + d.amount * (x.abs() - x),
            _ => self.shapers[2].process(x),
        }
    }
}

/// The crusher device.
#[derive(Debug, Clone)]
pub struct Crusher {
    sample_rate: f32,
    seed: u64,
    input_db: f32,
    squash: f32,
    distortion: u8,
    drive: f32,
    filter_type: u8,
    cutoff: f32,
    resonance: f32,
    follow_amount: f32,
    follow_attack: f32,
    follow_release: f32,
    lfo_depth: f32,
    lfo_rate: f32,
    lfo_shape: u8,
    cutoff_trim: f32,
    drive_trim: f32,
    mix: f32,
    output_db: f32,
    fresh: bool,
    input_sm: BlockSmoother,
    squash_sm: BlockSmoother,
    drive_sm: BlockSmoother,
    mix_sm: BlockSmoother,
    out_sm: BlockSmoother,
    squash_attack: f32,
    squash_release: f32,
    squash_env: f32,
    follow_env: f32,
    previous: u8,
    fade: u32,
    lfo: Lfo,
    dc_coeffs: BiquadCoeffs,
    lanes: [Lane; 2],
}

impl Default for Crusher {
    fn default() -> Self {
        Self::new()
    }
}

impl Crusher {
    /// A crusher with default params at 48 kHz (`prepare` sets the real rate).
    pub fn new() -> Self {
        let mut c = Self {
            sample_rate: 48_000.0,
            seed: 0,
            input_db: 0.0,
            squash: 0.4,
            distortion: 0,
            drive: 0.4,
            filter_type: 0,
            cutoff: 2_000.0,
            resonance: 0.3,
            follow_amount: 0.0,
            follow_attack: 5.0,
            follow_release: 150.0,
            lfo_depth: 0.0,
            lfo_rate: 1.0,
            lfo_shape: 0,
            cutoff_trim: 1.0,
            drive_trim: 1.0,
            mix: 1.0,
            output_db: 0.0,
            fresh: true,
            input_sm: BlockSmoother::new(1.0),
            squash_sm: BlockSmoother::new(0.0),
            drive_sm: BlockSmoother::new(0.0),
            mix_sm: BlockSmoother::new(1.0),
            out_sm: BlockSmoother::new(1.0),
            squash_attack: 0.0,
            squash_release: 0.0,
            squash_env: 0.0,
            follow_env: 0.0,
            previous: 0,
            fade: 0,
            lfo: Lfo::new(0),
            dc_coeffs: BiquadCoeffs::IDENTITY,
            lanes: [Lane::new(48_000.0), Lane::new(48_000.0)],
        };
        c.set_rate(48_000.0);
        c
    }

    fn set_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        for s in [
            &mut self.input_sm,
            &mut self.squash_sm,
            &mut self.drive_sm,
            &mut self.mix_sm,
            &mut self.out_sm,
        ] {
            s.set_time(SMOOTH_MS, sample_rate, BATCH);
        }
        self.squash_attack = time_coef(SQUASH_ATTACK_MS, sample_rate) as f32;
        self.squash_release = time_coef(SQUASH_RELEASE_MS, sample_rate) as f32;
        self.dc_coeffs = BiquadCoeffs::design_det(
            BiquadShape::Highpass,
            20.0,
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
            f64::from(sample_rate),
        );
    }
}

impl Device for Crusher {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &DESCRIPTOR
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        self.seed = info.seed;
        self.lanes = [
            Lane::new(info.sample_rate.hz() as f32),
            Lane::new(info.sample_rate.hz() as f32),
        ];
        self.set_rate(info.sample_rate.hz() as f32);
        self.reset();
    }

    fn reset(&mut self) {
        self.fresh = true;
        self.squash_env = 0.0;
        self.follow_env = 0.0;
        self.fade = 0;
        self.lfo = Lfo::new(self.seed);
        for l in &mut self.lanes {
            l.reset();
        }
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        let v = finite(plain);
        match id.0 {
            P_INPUT => self.input_db = v.clamp(-24.0, 24.0),
            P_SQUASH => self.squash = v.clamp(0.0, 1.0),
            P_DISTORTION => {
                let ty = v.round().clamp(0.0, 4.0) as u8;
                if ty != self.distortion {
                    self.previous = self.distortion;
                    self.distortion = ty;
                    self.fade = TYPE_FADE;
                }
            }
            P_DRIVE => self.drive = v.clamp(0.0, 1.0),
            P_FILTER_TYPE => self.filter_type = v.round().clamp(0.0, 3.0) as u8,
            P_CUTOFF => self.cutoff = v.clamp(20.0, 20_000.0),
            P_RESONANCE => self.resonance = v.clamp(0.0, 1.0),
            P_FOLLOW_AMOUNT => self.follow_amount = v.clamp(-1.0, 1.0),
            P_FOLLOW_ATTACK => self.follow_attack = v.clamp(0.1, 100.0),
            P_FOLLOW_RELEASE => self.follow_release = v.clamp(5.0, 2_000.0),
            P_LFO_DEPTH => self.lfo_depth = v.clamp(0.0, 1.0),
            P_LFO_RATE => self.lfo_rate = v.clamp(0.05, 20.0),
            P_LFO_SHAPE => self.lfo_shape = v.round().clamp(0.0, 3.0) as u8,
            P_CUTOFF_TRIM => self.cutoff_trim = v.clamp(-1.0, 1.0),
            P_DRIVE_TRIM => self.drive_trim = v.clamp(-1.0, 1.0),
            P_MIX => self.mix = v.clamp(0.0, 1.0),
            P_OUTPUT => self.output_db = v.clamp(-24.0, 12.0),
            _ => {}
        }
    }

    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        let inputs = [*ctx.input(IN_L), *ctx.input(IN_R)];
        let cutoff_cv = clean(batch_mean(ctx.input(CUTOFF_CV)));
        let drive_cv = clean(batch_mean(ctx.input(DRIVE_CV)));
        let drive_target = (self.drive + self.drive_trim * drive_cv).clamp(0.0, 1.0);
        let input_target = lin(self.input_db);
        let out_target = lin(self.output_db);
        if self.fresh {
            self.input_sm.set_immediate(input_target);
            self.squash_sm.set_immediate(self.squash);
            self.drive_sm.set_immediate(drive_target);
            self.mix_sm.set_immediate(self.mix);
            self.out_sm.set_immediate(out_target);
            self.previous = self.distortion;
            self.fade = 0;
            self.fresh = false;
        }
        let input = self.input_sm.advance(input_target, BATCH);
        let squash = self.squash_sm.advance(self.squash, BATCH);
        self.drive_sm.advance(drive_target, BATCH);
        let mix = self.mix_sm.advance(self.mix, BATCH);
        let out = self.out_sm.advance(out_target, BATCH);

        // The drive of the batch, for every engine.
        let drive = self.drive_sm.value();
        let now = DriveNow { amount: drive };
        let sr = self.sample_rate;
        for l in &mut self.lanes {
            for s in &mut l.shapers {
                s.set_drive_db(drive * DRIVE_MAX_DB);
            }
            l.crush.set_bits(16.0 - 13.0 * drive);
            l.crush.set_rate_hz(sr / (1.0 + 15.0 * drive * drive));
        }

        self.lfo.set_rate(self.lfo_rate, sr);
        self.lfo
            .set_shape(LfoShape::from_index(usize::from(self.lfo_shape)));
        let follow_attack = time_coef(self.follow_attack, sr) as f32;
        let follow_release = time_coef(self.follow_release, sr) as f32;
        let k = Svf::resonance_to_k_det(self.resonance);
        let base_octaves = self.cutoff_trim * cutoff_cv * CV_OCTAVES;
        let base_hz = f64::from(self.cutoff);

        let mut outs = [[0.0f32; BATCH]; 2];
        let mut env_cv = [0.0f32; BATCH];
        let mut lfo_cv = [0.0f32; BATCH];
        for n in 0..BATCH {
            let g_in = input.at(n);
            let x = [finite(inputs[0][n]) * g_in, finite(inputs[1][n]) * g_in];

            // Followers: the envelope of the input and the LFO.
            let det = x[0].abs().max(x[1].abs());
            let coef = if det > self.follow_env {
                follow_attack
            } else {
                follow_release
            };
            let e = self.follow_env + coef * (det - self.follow_env);
            self.follow_env = if e < 1.0e-9 { 0.0 } else { e };
            let level = self.follow_env.min(1.0);
            let lfo = self.lfo.next_sample();
            env_cv[n] = level;
            lfo_cv[n] = lfo;

            // Squash: one gain for both channels.
            let amount = squash.at(n);
            let mut gain = 1.0f32;
            let sq_coef = if det > self.squash_env {
                self.squash_attack
            } else {
                self.squash_release
            };
            let e = self.squash_env + sq_coef * (det - self.squash_env);
            self.squash_env = if e < 1.0e-9 { 0.0 } else { e };
            if amount > 0.0 {
                let thr = -4.0 - 36.0 * amount;
                let ratio = 1.0 + (RATIO_MAX - 1.0) * amount;
                let level_db = DB_PER_OCTAVE * log2_det(self.squash_env);
                let over = (level_db - thr).max(0.0);
                let reduction = over * (1.0 - 1.0 / ratio);
                let makeup = 0.5 * (0.0 - thr).max(0.0) * (1.0 - 1.0 / ratio);
                gain = lin(makeup - reduction);
            }

            // The cutoff of this sample.
            let octaves = base_octaves
                + self.follow_amount * FOLLOW_OCTAVES * level
                + self.lfo_depth * LFO_OCTAVES * lfo;
            let hz = (base_hz * exp2_det_f64(f64::from(octaves))) as f32;
            let g = Svf::cutoff_to_g_det(hz, sr);

            let m = mix.at(n);
            let o = out.at(n);
            for c in 0..2 {
                let lane = &mut self.lanes[c];
                let s = x[c] * gain;
                let mut d = lane.distort(self.distortion, s, now);
                if self.fade > 0 {
                    let old = lane.distort(self.previous, s, now);
                    let w = 1.0 - self.fade as f32 / TYPE_FADE as f32;
                    d = old + (d - old) * w;
                }
                let blocked = lane.dc.process(&self.dc_coeffs, f64::from(d)) as f32;
                lane.svf.set_coefficients(g, k);
                let f = lane.svf.process(blocked);
                let filtered = match self.filter_type {
                    0 => f.lp,
                    1 => f.bp * k,
                    2 => f.hp,
                    _ => f.lp + f.hp,
                };
                outs[c][n] = (x[c] + (filtered - x[c]) * m) * o;
            }
            if self.fade > 0 {
                self.fade -= 1;
            }
        }
        *ctx.output(OUT_L) = outs[0];
        *ctx.output(OUT_R) = outs[1];
        *ctx.output(ENV_OUT) = env_cv;
        *ctx.output(LFO_OUT) = lfo_cv;
    }
}

#[cfg(test)]
mod tests;
