//! `atomik.gated-filter`: a three-band filter whose bands are gated. The input is split into a
//! low, a mid and a high band; each band has its own envelope follower and gate, driven by the
//! band itself or by the same band of a sidechain signal, and its own mix between the open and
//! the gated sound.
//!
//! # Signal flow (per channel; the gates are stereo-linked)
//!
//! ```text
//! x -> split at crossover.low and crossover.high -> low, mid, high
//! per band: det = |band| (louder channel)  or  |same band of the sidechain|
//!           level = peak follower of det (instant attack, 30 ms release)
//!           gate  = opens when level >= threshold, closes 3 dB below it
//!           gain  = one pole towards 1 (open, `attack`) or towards the range floor (closed, `release`)
//!           band' = band * (1 - mix * (1 - gain))
//! out = (low' + mid' + high') * output
//! ```
//!
//! * **Split.** Two 24 dB/oct Linkwitz-Riley crossovers. The low band also runs through the
//!   upper crossover (both of its bands added), so the three bands add up to a flat magnitude
//!   (an all-pass): with every `mix` at 0 the device is a phase-shifted copy of the input at the
//!   same level, not the input bit for bit. The upper corner is kept at least a quarter of an
//!   octave above the lower one.
//! * **Detector.** A band with `source` Input follows the louder of the two channels of that band.
//!   With `source` Sidechain it follows the mono sum of `sc_l` and `sc_r` split at the same
//!   corners; when no sidechain cable is connected it follows the input instead. The follower
//!   falls over 30 ms (63 %) and rises at once; below -180 dBFS it counts as empty.
//! * **Gate.** `threshold` -60..0 dB with a 3 dB hysteresis. A closed gate lowers the band by
//!   `range` dB (0..60, so 0 never gates); `attack` (0.1..200 ms) is how fast the gain opens and
//!   `release` (5..2000 ms) how fast it closes, one-pole time constants.
//! * **Mix** (per band, 0..1) blends the ungated band with the gated one. It is smoothed per
//!   batch (10 ms), like `output` (-24..+12 dB) and the two crossover corners.
//! * **CV out.** `low_env_out`, `mid_env_out` and `high_env_out` carry each band's follower level,
//!   limited to 0..1, one value per sample.
//! * Deterministic maths (`exp2_det`, `log2_det`, deterministic filter coefficients); non-finite
//!   input samples count as 0; no latency; allocation-free after construction.
//! * Idle: when the crossovers have run down to zero, the followers are empty, every gate is
//!   closed with its gain sitting on its floor and the smoothers are on their targets, a silent
//!   batch writes `+0.0` and changes nothing, and the device says it is quiescent.

use crate::bypass::{Bypassable, bypass_param};
use crate::tool_support::{audio_in, audio_out, choice, cv_out, expo, finite, linear, time_coef};
use atomik_core::{BATCH, ParamDescriptor, ParamId, Unit};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, PrepareInfo, ProcessContext,
    SocketDescriptor, SocketId,
};
use atomik_dsp::{BlockSmoother, Crossover, exp2_det, log2_det};

const P_XOVER_LOW: u32 = 0;
const P_XOVER_HIGH: u32 = 1;
/// First param of band `b`: `BAND0 + BAND_PARAMS * b`, then threshold, range, attack, release,
/// source, mix.
const BAND0: u32 = 2;
const BAND_PARAMS: u32 = 6;
const O_THRESHOLD: u32 = 0;
const O_RANGE: u32 = 1;
const O_ATTACK: u32 = 2;
const O_RELEASE: u32 = 3;
const O_SOURCE: u32 = 4;
const O_MIX: u32 = 5;
const P_OUTPUT: u32 = 20;

/// The `source` choices.
const SOURCES: &[&str] = &["Input", "Sidechain"];

const LOG2_10_20: f32 = 0.166_096_4;
const DB_PER_OCTAVE: f32 = 6.020_6;
const HYSTERESIS_DB: f32 = 3.0;
const FOLLOWER_RELEASE_MS: f32 = 30.0;
const SMOOTH_MS: f32 = 10.0;

const fn band_params(
    b: u32,
    keys: [&'static str; 6],
    names: [&'static str; 6],
) -> [ParamDescriptor; 6] {
    let id = BAND0 + BAND_PARAMS * b;
    [
        linear(id, keys[0], names[0], -60.0, 0.0, -30.0, Unit::Db),
        linear(id + 1, keys[1], names[1], 0.0, 60.0, 40.0, Unit::Db),
        expo(id + 2, keys[2], names[2], 0.1, 200.0, 2.0, Unit::Ms),
        expo(id + 3, keys[3], names[3], 5.0, 2_000.0, 120.0, Unit::Ms),
        choice(id + 4, keys[4], names[4], SOURCES, 0.0),
        linear(id + 5, keys[5], names[5], 0.0, 1.0, 1.0, Unit::Percent),
    ]
}

const LOW: [ParamDescriptor; 6] = band_params(
    0,
    [
        "low.threshold",
        "low.range",
        "low.attack",
        "low.release",
        "low.source",
        "low.mix",
    ],
    [
        "Low threshold",
        "Low range",
        "Low attack",
        "Low release",
        "Low source",
        "Low mix",
    ],
);
const MID: [ParamDescriptor; 6] = band_params(
    1,
    [
        "mid.threshold",
        "mid.range",
        "mid.attack",
        "mid.release",
        "mid.source",
        "mid.mix",
    ],
    [
        "Mid threshold",
        "Mid range",
        "Mid attack",
        "Mid release",
        "Mid source",
        "Mid mix",
    ],
);
const HIGH: [ParamDescriptor; 6] = band_params(
    2,
    [
        "high.threshold",
        "high.range",
        "high.attack",
        "high.release",
        "high.source",
        "high.mix",
    ],
    [
        "High threshold",
        "High range",
        "High attack",
        "High release",
        "High source",
        "High mix",
    ],
);

static PARAMS: [ParamDescriptor; 22] = [
    expo(
        P_XOVER_LOW,
        "crossover.low",
        "Low crossover",
        40.0,
        1_000.0,
        200.0,
        Unit::Hz,
    ),
    expo(
        P_XOVER_HIGH,
        "crossover.high",
        "High crossover",
        600.0,
        12_000.0,
        2_500.0,
        Unit::Hz,
    ),
    LOW[0],
    LOW[1],
    LOW[2],
    LOW[3],
    LOW[4],
    LOW[5],
    MID[0],
    MID[1],
    MID[2],
    MID[3],
    MID[4],
    MID[5],
    HIGH[0],
    HIGH[1],
    HIGH[2],
    HIGH[3],
    HIGH[4],
    HIGH[5],
    linear(P_OUTPUT, "output", "Output", -24.0, 12.0, 0.0, Unit::Db),
    bypass_param(21),
];

const IN_L: SocketId = SocketId(0);
const IN_R: SocketId = SocketId(1);
const SC_L: SocketId = SocketId(2);
const SC_R: SocketId = SocketId(3);
const OUT_L: SocketId = SocketId(4);
const OUT_R: SocketId = SocketId(5);
const ENV_OUT: [SocketId; 3] = [SocketId(6), SocketId(7), SocketId(8)];

static SOCKETS: [SocketDescriptor; 9] = [
    audio_in(0, "in_l", "In L"),
    audio_in(1, "in_r", "In R"),
    audio_in(2, "sc_l", "Sidechain L"),
    audio_in(3, "sc_r", "Sidechain R"),
    audio_out(4, "out_l", "Out L"),
    audio_out(5, "out_r", "Out R"),
    cv_out(6, "low_env_out", "Low envelope"),
    cv_out(7, "mid_env_out", "Mid envelope"),
    cv_out(8, "high_env_out", "High envelope"),
];

/// Static description of the gated filter.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    stages: &[],
    type_id: "atomik.gated-filter",
    name: "Gated Filter",
    kind: DeviceKind::Effect,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// Factory registering [`GatedFilter`].
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: crate::bypass::matched(&DESCRIPTOR),
        create: || Box::new(Bypassable::new(GatedFilter::new())),
    }
}

#[inline]
fn lin(db: f32) -> f32 {
    exp2_det(db * LOG2_10_20)
}

/// The settings of one band.
#[derive(Debug, Clone, Copy)]
struct BandSet {
    threshold: f32,
    range: f32,
    attack: f32,
    release: f32,
    sidechain: bool,
    mix: f32,
}

impl BandSet {
    const DEFAULT: Self = Self {
        threshold: -30.0,
        range: 40.0,
        attack: 2.0,
        release: 120.0,
        sidechain: false,
        mix: 1.0,
    };
}

/// The state of one band's gate.
#[derive(Debug, Clone, Copy)]
struct Gate {
    level: f32,
    open: bool,
    gain: f32,
}

impl Gate {
    fn new(floor: f32) -> Self {
        Self {
            level: 0.0,
            open: false,
            gain: floor,
        }
    }
}

/// A three-band split of one signal.
#[derive(Debug, Clone)]
struct Split {
    low_high: Crossover,
    mid_high: Crossover,
    low_mid_high: Crossover,
}

impl Split {
    fn new(sample_rate: f32) -> Self {
        Self {
            low_high: Crossover::new_det(sample_rate),
            mid_high: Crossover::new_det(sample_rate),
            low_mid_high: Crossover::new_det(sample_rate),
        }
    }

    fn set_freqs(&mut self, low: f32, high: f32) {
        self.low_high.set_freq(low);
        self.mid_high.set_freq(high);
        self.low_mid_high.set_freq(high);
    }

    fn reset(&mut self) {
        self.low_high.reset();
        self.mid_high.reset();
        self.low_mid_high.reset();
    }

    fn is_clear(&self) -> bool {
        self.low_high.is_clear() && self.mid_high.is_clear() && self.low_mid_high.is_clear()
    }

    /// `[low, mid, high]`. The low band passes the upper crossover as well (both its outputs
    /// added), so the three add up to an all-pass.
    #[inline]
    fn process(&mut self, x: f32) -> [f32; 3] {
        let (low, rest) = self.low_high.process(x);
        let (mid, high) = self.mid_high.process(rest);
        let (a, b) = self.low_mid_high.process(low);
        [a + b, mid, high]
    }
}

/// The gated filter device.
#[derive(Debug, Clone)]
pub struct GatedFilter {
    sample_rate: f32,
    xover: [f32; 2],
    bands: [BandSet; 3],
    output_db: f32,
    fresh: bool,
    xover_sm: [BlockSmoother; 2],
    mix_sm: [BlockSmoother; 3],
    out_sm: BlockSmoother,
    follower_release: f32,
    split: [Split; 2],
    sc_split: Split,
    gates: [Gate; 3],
    rest: bool,
}

impl Default for GatedFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl GatedFilter {
    /// A gated filter with default params at 48 kHz (`prepare` sets the real rate).
    pub fn new() -> Self {
        let mut d = Self {
            sample_rate: 48_000.0,
            xover: [200.0, 2_500.0],
            bands: [BandSet::DEFAULT; 3],
            output_db: 0.0,
            fresh: true,
            xover_sm: [BlockSmoother::new(200.0), BlockSmoother::new(2_500.0)],
            mix_sm: [BlockSmoother::new(1.0); 3],
            out_sm: BlockSmoother::new(1.0),
            follower_release: 0.0,
            split: [Split::new(48_000.0), Split::new(48_000.0)],
            sc_split: Split::new(48_000.0),
            gates: [Gate::new(0.0); 3],
            rest: false,
        };
        d.set_times();
        d.reset();
        d
    }

    fn set_times(&mut self) {
        let sr = self.sample_rate;
        for s in self.xover_sm.iter_mut().chain(&mut self.mix_sm) {
            s.set_time(SMOOTH_MS, sr, BATCH);
        }
        self.out_sm.set_time(SMOOTH_MS, sr, BATCH);
        self.follower_release = time_coef(FOLLOWER_RELEASE_MS, sr) as f32;
    }

    /// The upper corner as it is used: at least a quarter of an octave above the lower one.
    fn corners(low: f32, high: f32) -> (f32, f32) {
        (low, high.max(low * 1.189_207_1))
    }
}

impl Device for GatedFilter {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &DESCRIPTOR
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        self.sample_rate = info.sample_rate.hz() as f32;
        self.split = [Split::new(self.sample_rate), Split::new(self.sample_rate)];
        self.sc_split = Split::new(self.sample_rate);
        self.set_times();
        self.reset();
    }

    fn reset(&mut self) {
        self.fresh = true;
        self.rest = false;
        for s in &mut self.split {
            s.reset();
        }
        self.sc_split.reset();
        for (g, b) in self.gates.iter_mut().zip(&self.bands) {
            *g = Gate::new(lin(-b.range));
        }
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        let v = finite(plain);
        match id.0 {
            P_XOVER_LOW => self.xover[0] = v.clamp(40.0, 1_000.0),
            P_XOVER_HIGH => self.xover[1] = v.clamp(600.0, 12_000.0),
            P_OUTPUT => self.output_db = v.clamp(-24.0, 12.0),
            p if (BAND0..P_OUTPUT).contains(&p) => {
                let b = &mut self.bands[((p - BAND0) / BAND_PARAMS) as usize];
                match (p - BAND0) % BAND_PARAMS {
                    O_THRESHOLD => b.threshold = v.clamp(-60.0, 0.0),
                    O_RANGE => b.range = v.clamp(0.0, 60.0),
                    O_ATTACK => b.attack = v.clamp(0.1, 200.0),
                    O_RELEASE => b.release = v.clamp(5.0, 2_000.0),
                    O_SOURCE => b.sidechain = v >= 0.5,
                    O_MIX => b.mix = v.clamp(0.0, 1.0),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        let inputs = [*ctx.input(IN_L), *ctx.input(IN_R)];
        let sc = [*ctx.input(SC_L), *ctx.input(SC_R)];
        let sc_on = ctx.is_connected(SC_L) || ctx.is_connected(SC_R);
        // A sidechain that was cabled and is not any more runs down on silence.
        let sc_run = sc_on || !self.sc_split.is_clear();
        if self.fresh {
            self.xover_sm[0].set_immediate(self.xover[0]);
            self.xover_sm[1].set_immediate(self.xover[1]);
            for (s, b) in self.mix_sm.iter_mut().zip(&self.bands) {
                s.set_immediate(b.mix);
            }
            self.out_sm.set_immediate(lin(self.output_db));
            for (g, b) in self.gates.iter_mut().zip(&self.bands) {
                *g = Gate::new(lin(-b.range));
            }
            self.fresh = false;
        }
        self.xover_sm[0].advance(self.xover[0], BATCH);
        self.xover_sm[1].advance(self.xover[1], BATCH);
        let (low, high) = Self::corners(self.xover_sm[0].value(), self.xover_sm[1].value());
        for s in &mut self.split {
            s.set_freqs(low, high);
        }
        self.sc_split.set_freqs(low, high);
        let mix = [
            self.mix_sm[0].advance(self.bands[0].mix, BATCH),
            self.mix_sm[1].advance(self.bands[1].mix, BATCH),
            self.mix_sm[2].advance(self.bands[2].mix, BATCH),
        ];
        let out_target = lin(self.output_db);
        let out = self.out_sm.advance(out_target, BATCH);

        let floors = [
            lin(-self.bands[0].range),
            lin(-self.bands[1].range),
            lin(-self.bands[2].range),
        ];
        let attack = self
            .bands
            .map(|b| time_coef(b.attack, self.sample_rate) as f32);
        let release = self
            .bands
            .map(|b| time_coef(b.release, self.sample_rate) as f32);

        let mut outs = [[0.0f32; BATCH]; 2];
        let mut env = [[0.0f32; BATCH]; 3];
        for n in 0..BATCH {
            let xl = finite(inputs[0][n]);
            let xr = finite(inputs[1][n]);
            let bl = self.split[0].process(xl);
            let br = self.split[1].process(xr);
            let sb = if sc_run {
                self.sc_split.process(if sc_on {
                    0.5 * (finite(sc[0][n]) + finite(sc[1][n]))
                } else {
                    0.0
                })
            } else {
                [0.0; 3]
            };
            let (mut sum_l, mut sum_r) = (0.0f32, 0.0f32);
            for b in 0..3 {
                let set = &self.bands[b];
                let det = if set.sidechain && sc_on {
                    sb[b].abs()
                } else {
                    bl[b].abs().max(br[b].abs())
                };
                let g = &mut self.gates[b];
                if det > g.level {
                    g.level = det;
                } else {
                    let e = g.level - self.follower_release * g.level;
                    // Below -180 dBFS the follower counts as empty.
                    g.level = if e < 1.0e-9 { 0.0 } else { e };
                }
                let level_db = DB_PER_OCTAVE * log2_det(g.level);
                if level_db >= set.threshold {
                    g.open = true;
                } else if level_db < set.threshold - HYSTERESIS_DB {
                    g.open = false;
                }
                let target = if g.open { 1.0 } else { floors[b] };
                let coef = if target > g.gain {
                    attack[b]
                } else {
                    release[b]
                };
                let next = g.gain + coef * (target - g.gain);
                // When a step is lost to rounding the gain has arrived (the error is below
                // what a float can hold of this size).
                g.gain = if next.to_bits() == g.gain.to_bits() {
                    target
                } else {
                    next
                };
                let scale = 1.0 - mix[b].at(n) * (1.0 - g.gain);
                sum_l += bl[b] * scale;
                sum_r += br[b] * scale;
                env[b][n] = g.level.min(1.0);
            }
            let o = out.at(n);
            outs[0][n] = sum_l * o;
            outs[1][n] = sum_r * o;
        }
        *ctx.output(OUT_L) = outs[0];
        *ctx.output(OUT_R) = outs[1];
        for (s, e) in ENV_OUT.iter().zip(env) {
            *ctx.output(*s) = e;
        }

        self.rest = self.split.iter().all(Split::is_clear)
            && self.sc_split.is_clear()
            && self
                .gates
                .iter()
                .zip(&floors)
                .all(|(g, f)| g.level == 0.0 && !g.open && g.gain.to_bits() == f.to_bits())
            && self.xover_sm[0].value().to_bits() == self.xover[0].to_bits()
            && self.xover_sm[1].value().to_bits() == self.xover[1].to_bits()
            && self
                .mix_sm
                .iter()
                .zip(&self.bands)
                .all(|(s, b)| s.value().to_bits() == b.mix.to_bits())
            && self.out_sm.value().to_bits() == out_target.to_bits();
    }

    fn quiescent(&self) -> bool {
        self.rest
    }
}

#[cfg(test)]
mod tests;
