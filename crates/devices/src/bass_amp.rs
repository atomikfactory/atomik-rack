//! `atomik.bass-amp`: a bass amplifier voicing. A pre-gain, a compressor stage, a character
//! stage with a drive, a three-band tone control with a sweepable mid, a cabinet that can be
//! switched out, a blend between the clean direct signal and the amp, and an output level.
//!
//! # Signal flow (per channel; the two channels are processed independently, the compressor
//! detector is linked)
//!
//! ```text
//! x -> pre-gain -+-> DI -----------------------------------------------+
//!                |                                                     |
//!                +-> compressor -> character (drive) -> 30 Hz high-pass -> tone -> cabinet -> AMP
//! out = (DI * (1 - blend) + AMP * blend) * output
//! ```
//!
//! * **Pre-gain** (-12..+24 dB) scales the input; the DI path is the pre-gained signal and
//!   nothing else (no compression, no colour, no tone), so a blend of 0 is a clean direct box.
//! * **Compression** (0..1): a feed-forward compressor, ratio 4:1, with a detector on the louder
//!   of the two channels (attack 8 ms, release 150 ms). The threshold falls from -6 dB to
//!   -36 dB as the amount rises and a make-up of up to +8 dB follows it. At 0 the stage is
//!   skipped (gain exactly 1).
//! * **Character** picks the curve: Clean (a gentle odd soft clip, 0..12 dB of drive), Tube (an
//!   asymmetric soft curve with even harmonics, 0..30 dB) and Fuzz (a hard asymmetric clip,
//!   6..36 dB). The curves run with first-order antiderivative anti-aliasing at the host rate (no
//!   oversampling, no latency); `drive` 0..1 sets how far into the range. A change of character
//!   crossfades. A 30 Hz high-pass after the curve takes out the offset an asymmetric curve makes.
//! * **Tone.** Three biquad sections in series: a low shelf at 100 Hz (`bass`), a bell
//!   (`mid`, with its centre `mid_freq` 200 Hz to 2.5 kHz, Q 1) and a high shelf at 3.5 kHz
//!   (`treble`), each -12..+12 dB. All three at 0 dB leave the signal as it is (bit for bit).
//! * **Cabinet.** A 40 Hz high-pass and a 4.2 kHz low-pass (two poles each) shape the amp like a
//!   bass cabinet; `cabinet` off passes the amp as it is. The switch crossfades over 10 ms.
//! * **Blend** 0 is the DI, 1 the amp. **Output** -24..+12 dB.
//! * Gains, the character and tone settings and the blend are smoothed per batch (10 ms). Filter
//!   frequencies are set once per batch. Deterministic maths (`exp2_det`, `log2_det`, the
//!   deterministic filter coefficients); non-finite input samples count as 0; allocation-free
//!   after construction.
//! * Idle: when the filters, the curve and the detector have all run down to exactly zero and
//!   every smoother sits on its target, a silent batch writes `+0.0` and changes nothing, and the
//!   device says it is quiescent.

use crate::bypass::{Bypassable, bypass_param};
use crate::tool_support::{audio_in, audio_out, choice, expo, finite, linear, toggle};
use atomik_core::{BATCH, ParamDescriptor, ParamId, Unit};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, PrepareInfo, ProcessContext,
    SocketDescriptor, SocketId,
};
use atomik_dsp::{
    Biquad, BiquadCoeffs, BiquadShape, BlockSmoother, Shaper, ShaperKind, exp2_det, log2_det,
};

const P_PRE: u32 = 0;
const P_CHARACTER: u32 = 1;
const P_DRIVE: u32 = 2;
const P_BASS: u32 = 3;
const P_MID: u32 = 4;
const P_MID_FREQ: u32 = 5;
const P_TREBLE: u32 = 6;
const P_COMP: u32 = 7;
const P_CABINET: u32 = 8;
const P_BLEND: u32 = 9;
const P_OUTPUT: u32 = 10;

/// The `character` choices.
const CHARACTERS: &[&str] = &["Clean", "Tube", "Fuzz"];

/// `log2(10) / 20`: `10^(x/20) = 2^(x * LOG2_10_20)`.
const LOG2_10_20: f32 = 0.166_096_4;
/// `20 * log10(2)`.
const DB_PER_OCTAVE: f32 = 6.020_6;
/// Drive range in dB per character: (at drive 0, at drive 1).
const DRIVE_DB: [(f32, f32); 3] = [(0.0, 12.0), (0.0, 30.0), (6.0, 36.0)];
/// Compressor ratio, attack and release.
const RATIO: f32 = 4.0;
const ATTACK_MS: f32 = 8.0;
const RELEASE_MS: f32 = 150.0;
const SMOOTH_MS: f32 = 10.0;

static PARAMS: [ParamDescriptor; 12] = [
    linear(P_PRE, "pre_gain", "Pre-gain", -12.0, 24.0, 0.0, Unit::Db),
    choice(P_CHARACTER, "character", "Character", CHARACTERS, 1.0),
    linear(P_DRIVE, "drive", "Drive", 0.0, 1.0, 0.3, Unit::Percent),
    linear(P_BASS, "bass", "Bass", -12.0, 12.0, 0.0, Unit::Db),
    linear(P_MID, "mid", "Mid", -12.0, 12.0, 0.0, Unit::Db),
    expo(
        P_MID_FREQ,
        "mid_freq",
        "Mid frequency",
        200.0,
        2_500.0,
        650.0,
        Unit::Hz,
    ),
    linear(P_TREBLE, "treble", "Treble", -12.0, 12.0, 0.0, Unit::Db),
    linear(
        P_COMP,
        "compression",
        "Compression",
        0.0,
        1.0,
        0.3,
        Unit::Percent,
    ),
    toggle(P_CABINET, "cabinet", "Cabinet", 1.0),
    linear(
        P_BLEND,
        "blend",
        "DI / amp blend",
        0.0,
        1.0,
        1.0,
        Unit::Percent,
    ),
    linear(P_OUTPUT, "output", "Output", -24.0, 12.0, 0.0, Unit::Db),
    bypass_param(11),
];

const IN_L: SocketId = SocketId(0);
const IN_R: SocketId = SocketId(1);
const OUT_L: SocketId = SocketId(2);
const OUT_R: SocketId = SocketId(3);

static SOCKETS: [SocketDescriptor; 4] = [
    audio_in(0, "in_l", "In L"),
    audio_in(1, "in_r", "In R"),
    audio_out(2, "out_l", "Out L"),
    audio_out(3, "out_r", "Out R"),
];

/// Static description of the bass amp.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    stages: &[],
    type_id: "atomik.bass-amp",
    name: "Bass Amp",
    kind: DeviceKind::Effect,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// Factory registering [`BassAmp`].
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: crate::bypass::matched(&DESCRIPTOR),
        create: || Box::new(Bypassable::new(BassAmp::new())),
    }
}

#[inline]
fn lin(db: f32) -> f32 {
    exp2_det(db * LOG2_10_20)
}

fn kind_of(character: u8) -> ShaperKind {
    match character {
        0 => ShaperKind::SoftClip,
        1 => ShaperKind::Asymmetric,
        _ => ShaperKind::HardAsymmetric,
    }
}

/// The filters and the curve of one channel.
#[derive(Debug, Clone)]
struct Lane {
    shaper: Shaper,
    dc: Biquad,
    tone: [Biquad; 3],
    cab_hp: Biquad,
    cab_lp: Biquad,
    fixed: [BiquadCoeffs; 3],
}

impl Lane {
    fn new(sample_rate: f32) -> Self {
        let mut shaper = Shaper::new(sample_rate);
        shaper.set_adaa(true);
        let mut l = Self {
            shaper,
            dc: Biquad::default(),
            tone: [Biquad::default(); 3],
            cab_hp: Biquad::default(),
            cab_lp: Biquad::default(),
            fixed: [BiquadCoeffs::IDENTITY; 3],
        };
        l.tune(sample_rate);
        l
    }

    /// The fixed corners.
    fn tune(&mut self, sample_rate: f32) {
        let sr = f64::from(sample_rate);
        let q = std::f64::consts::FRAC_1_SQRT_2;
        self.fixed = [
            BiquadCoeffs::design_det(BiquadShape::Highpass, 30.0, q, 0.0, sr),
            BiquadCoeffs::design_det(BiquadShape::Highpass, 40.0, q, 0.0, sr),
            BiquadCoeffs::design_det(BiquadShape::Lowpass, 4_200.0, q, 0.0, sr),
        ];
    }

    fn reset(&mut self) {
        self.shaper.reset();
        for f in &mut self.tone {
            f.reset();
        }
        for f in [&mut self.dc, &mut self.cab_hp, &mut self.cab_lp] {
            f.reset();
        }
    }

    fn is_clear(&self) -> bool {
        self.shaper.is_clear()
            && self.dc.is_clear()
            && self.tone.iter().all(Biquad::is_clear)
            && self.cab_hp.is_clear()
            && self.cab_lp.is_clear()
    }
}

/// The bass amp device.
#[derive(Debug, Clone)]
pub struct BassAmp {
    sample_rate: f32,
    pre_db: f32,
    character: u8,
    drive: f32,
    bass_db: f32,
    mid_db: f32,
    mid_freq: f32,
    treble_db: f32,
    comp: f32,
    cabinet: bool,
    blend: f32,
    output_db: f32,
    fresh: bool,
    pre: BlockSmoother,
    drive_sm: BlockSmoother,
    comp_sm: BlockSmoother,
    gains: [BlockSmoother; 3],
    mid_freq_sm: BlockSmoother,
    cab_sm: BlockSmoother,
    blend_sm: BlockSmoother,
    out_sm: BlockSmoother,
    attack: f32,
    release: f32,
    env: f32,
    tone_key: [Option<(u32, u64)>; 3],
    tone_coeffs: [BiquadCoeffs; 3],
    lanes: [Lane; 2],
    rest: bool,
}

impl Default for BassAmp {
    fn default() -> Self {
        Self::new()
    }
}

impl BassAmp {
    /// A bass amp with default params at 48 kHz (`prepare` sets the real rate).
    pub fn new() -> Self {
        let mut a = Self {
            sample_rate: 48_000.0,
            pre_db: 0.0,
            character: 1,
            drive: 0.3,
            bass_db: 0.0,
            mid_db: 0.0,
            mid_freq: 650.0,
            treble_db: 0.0,
            comp: 0.3,
            cabinet: true,
            blend: 1.0,
            output_db: 0.0,
            fresh: true,
            pre: BlockSmoother::new(1.0),
            drive_sm: BlockSmoother::new(0.0),
            comp_sm: BlockSmoother::new(0.0),
            gains: [BlockSmoother::new(1.0); 3],
            mid_freq_sm: BlockSmoother::new(650.0),
            cab_sm: BlockSmoother::new(1.0),
            blend_sm: BlockSmoother::new(1.0),
            out_sm: BlockSmoother::new(1.0),
            attack: 0.0,
            release: 0.0,
            env: 0.0,
            tone_key: [None; 3],
            tone_coeffs: [BiquadCoeffs::IDENTITY; 3],
            lanes: [Lane::new(48_000.0), Lane::new(48_000.0)],
            rest: false,
        };
        a.set_times();
        a
    }

    fn set_times(&mut self) {
        let sr = self.sample_rate;
        for s in [
            &mut self.pre,
            &mut self.drive_sm,
            &mut self.comp_sm,
            &mut self.mid_freq_sm,
            &mut self.cab_sm,
            &mut self.blend_sm,
            &mut self.out_sm,
        ] {
            s.set_time(SMOOTH_MS, sr, BATCH);
        }
        for s in &mut self.gains {
            s.set_time(SMOOTH_MS, sr, BATCH);
        }
        self.attack = crate::tool_support::time_coef(ATTACK_MS, sr) as f32;
        self.release = crate::tool_support::time_coef(RELEASE_MS, sr) as f32;
    }

    /// The smoothing targets: pre, drive in dB, compression, tone gains, mid frequency, cabinet,
    /// blend, output.
    fn targets(&self) -> Targets {
        let (lo, hi) = DRIVE_DB[usize::from(self.character)];
        Targets {
            pre: lin(self.pre_db),
            drive_db: lo + (hi - lo) * self.drive,
            comp: self.comp,
            tone: [self.bass_db, self.mid_db, self.treble_db],
            mid_freq: self.mid_freq,
            cabinet: if self.cabinet { 1.0 } else { 0.0 },
            blend: self.blend,
            output: lin(self.output_db),
        }
    }
}

struct Targets {
    pre: f32,
    drive_db: f32,
    comp: f32,
    tone: [f32; 3],
    mid_freq: f32,
    cabinet: f32,
    blend: f32,
    output: f32,
}

impl Device for BassAmp {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &DESCRIPTOR
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        self.sample_rate = info.sample_rate.hz() as f32;
        self.lanes = [Lane::new(self.sample_rate), Lane::new(self.sample_rate)];
        self.set_times();
        self.reset();
    }

    fn reset(&mut self) {
        self.fresh = true;
        self.env = 0.0;
        self.rest = false;
        self.tone_key = [None; 3];
        for l in &mut self.lanes {
            l.reset();
        }
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        let v = finite(plain);
        match id.0 {
            P_PRE => self.pre_db = v.clamp(-12.0, 24.0),
            P_CHARACTER => self.character = v.round().clamp(0.0, 2.0) as u8,
            P_DRIVE => self.drive = v.clamp(0.0, 1.0),
            P_BASS => self.bass_db = v.clamp(-12.0, 12.0),
            P_MID => self.mid_db = v.clamp(-12.0, 12.0),
            P_MID_FREQ => self.mid_freq = v.clamp(200.0, 2_500.0),
            P_TREBLE => self.treble_db = v.clamp(-12.0, 12.0),
            P_COMP => self.comp = v.clamp(0.0, 1.0),
            P_CABINET => self.cabinet = v >= 0.5,
            P_BLEND => self.blend = v.clamp(0.0, 1.0),
            P_OUTPUT => self.output_db = v.clamp(-24.0, 12.0),
            _ => {}
        }
    }

    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        let inputs = [*ctx.input(IN_L), *ctx.input(IN_R)];
        let t = self.targets();
        if self.fresh {
            self.pre.set_immediate(t.pre);
            self.drive_sm.set_immediate(t.drive_db);
            self.comp_sm.set_immediate(t.comp);
            for (s, v) in self.gains.iter_mut().zip(t.tone) {
                s.set_immediate(v);
            }
            self.mid_freq_sm.set_immediate(t.mid_freq);
            self.cab_sm.set_immediate(t.cabinet);
            self.blend_sm.set_immediate(t.blend);
            self.out_sm.set_immediate(t.output);
            let kind = kind_of(self.character);
            for l in &mut self.lanes {
                l.shaper.set_kind(kind);
            }
            self.fresh = false;
        }
        let pre = self.pre.advance(t.pre, BATCH);
        self.drive_sm.advance(t.drive_db, BATCH);
        let comp = self.comp_sm.advance(t.comp, BATCH);
        for (s, v) in self.gains.iter_mut().zip(t.tone) {
            s.advance(v, BATCH);
        }
        self.mid_freq_sm.advance(t.mid_freq, BATCH);
        let cab = self.cab_sm.advance(t.cabinet, BATCH);
        let blend = self.blend_sm.advance(t.blend, BATCH);
        let out = self.out_sm.advance(t.output, BATCH);

        // Once per batch: the curve's drive and kind, the mid band's centre.
        let kind = kind_of(self.character);
        let sr = f64::from(self.sample_rate);
        let mid_hz = f64::from(self.mid_freq_sm.value());
        let shapes = [
            (BiquadShape::LowShelf, 100.0, 0.707),
            (BiquadShape::Peaking, mid_hz, 1.0),
            (BiquadShape::HighShelf, 3_500.0, 0.707),
        ];
        for (i, (shape, hz, q)) in shapes.into_iter().enumerate() {
            let db = self.gains[i].value();
            let key = (db.to_bits(), if i == 1 { mid_hz.to_bits() } else { 0 });
            if self.tone_key[i] != Some(key) {
                self.tone_key[i] = Some(key);
                self.tone_coeffs[i] = if db == 0.0 {
                    BiquadCoeffs::IDENTITY
                } else {
                    BiquadCoeffs::design_det(shape, hz, q, f64::from(db), sr)
                };
            }
        }
        for l in &mut self.lanes {
            l.shaper.set_kind(kind);
            l.shaper.set_drive_db(self.drive_sm.value());
        }

        // The pre-gained signal, the linked compressor gain.
        let mut x = [[0.0f32; BATCH]; 2];
        let mut gain = [1.0f32; BATCH];
        for n in 0..BATCH {
            let p = pre.at(n);
            x[0][n] = finite(inputs[0][n]) * p;
            x[1][n] = finite(inputs[1][n]) * p;
            let amount = comp.at(n);
            let det = x[0][n].abs().max(x[1][n].abs());
            let coef = if det > self.env {
                self.attack
            } else {
                self.release
            };
            let e = self.env + coef * (det - self.env);
            // Below -180 dBFS the detector counts as empty (it can then rest exactly at zero).
            self.env = if e < 1.0e-9 { 0.0 } else { e };
            if amount > 0.0 {
                let level_db = DB_PER_OCTAVE * log2_det(self.env);
                let over = level_db - (-6.0 - 30.0 * amount);
                if over > 0.0 {
                    let reduction = over * (1.0 - 1.0 / RATIO);
                    gain[n] = lin(amount * 8.0 - reduction);
                } else {
                    gain[n] = lin(amount * 8.0);
                }
            }
        }

        let mut outs = [[0.0f32; BATCH]; 2];
        for c in 0..2 {
            let lane = &mut self.lanes[c];
            for n in 0..BATCH {
                let di = x[c][n];
                let shaped = lane.shaper.process(di * gain[n]);
                let y = lane.dc.process(&lane.fixed[0], f64::from(shaped)) as f32;
                let mut toned = f64::from(y);
                for (f, k) in lane.tone.iter_mut().zip(&self.tone_coeffs) {
                    toned = f.process(k, toned);
                }
                let toned = toned as f32;
                let cabbed = lane.cab_lp.process(
                    &lane.fixed[2],
                    lane.cab_hp.process(&lane.fixed[1], f64::from(toned)),
                ) as f32;
                let cn = cab.at(n);
                let amp = toned + (cabbed - toned) * cn;
                let b = blend.at(n);
                outs[c][n] = (di + (amp - di) * b) * out.at(n);
            }
        }
        *ctx.output(OUT_L) = outs[0];
        *ctx.output(OUT_R) = outs[1];
        let g = &self.gains;
        self.rest = self.env == 0.0
            && self.lanes.iter().all(Lane::is_clear)
            && self.pre.value().to_bits() == t.pre.to_bits()
            && self.drive_sm.value().to_bits() == t.drive_db.to_bits()
            && self.comp_sm.value().to_bits() == t.comp.to_bits()
            && g.iter()
                .zip(t.tone)
                .all(|(s, v)| s.value().to_bits() == v.to_bits())
            && self.mid_freq_sm.value().to_bits() == t.mid_freq.to_bits()
            && self.cab_sm.value().to_bits() == t.cabinet.to_bits()
            && self.blend_sm.value().to_bits() == t.blend.to_bits()
            && self.out_sm.value().to_bits() == t.output.to_bits();
    }

    fn quiescent(&self) -> bool {
        self.rest
    }
}

#[cfg(test)]
mod tests;
