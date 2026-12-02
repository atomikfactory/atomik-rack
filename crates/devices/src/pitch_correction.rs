//! `atomik.pitch-correction`: real-time pitch correction of a monophonic voice or instrument.
//! It follows the pitch of the input, finds the note of a scale (or a played note) that is
//! nearest, and moves the sound there, keeping its formants.
//!
//! # Signal flow
//!
//! ```text
//! in -> pitch tracker (a period every 5 ms) ----.
//!   |                                            v
//!   '--> PSOLA grains, one per period -- ratio = target / sung --> out     (mix with the dry input)
//!                                         ^
//!   scale: own, song key, song chord, named song scale; held notes narrow it to those notes
//! ```
//!
//! The engine is [`atomik_dsp::psola_rt::RtPsola`] (pitch tracker, epoch marks, grains); this
//! file decides the ratio of each grain.
//!
//! * **Target.** The sung pitch is a fractional key (A4 = `ref`). The target is the key of the
//!   scale nearest to it, with a hysteresis of 0.2 semitone so a pitch on the border between two
//!   notes does not chatter. `scale` and `root` give the device's own scale; `scale.source`
//!   chooses another: `song` the song key at the playhead, `chord` the tones of the song's chord
//!   at the playhead (the key when no chord holds), `named` the song scale with the id
//!   `scale.id`. A source that holds nothing falls back to the device's own scale.
//! * **Notes.** Notes on `notes_in` narrow the scale to the pitch classes held: one held note is
//!   the target, whatever octave it is played in (the voice goes to the nearest octave of it); a
//!   chord offers its tones. With no note held the scale applies again. The notes act at the
//!   frame of the input they arrive on, so a played line follows a sung line.
//! * **Humanize.** The sung deviation from the target is split into a slow part (the note's own
//!   centre, followed over about 150 ms) and a fast part (vibrato, scoops, attacks). The output
//!   keeps `humanize` of the fast part: 0 flattens the pitch onto the target, 1 only moves the
//!   note's centre onto it and leaves the vibrato alone.
//! * **Amount** scales the whole correction (0 passes the pitch unchanged, 1 corrects fully).
//! * **Retune** is the time (1 ms to 1 s) the correction takes to follow its target: fast is
//!   the hard, instant tuning, slow lets the pitch glide into the note.
//! * **Formant** 1 keeps the spectral envelope where it was while the pitch moves (the grains
//!   are not resampled), 0 lets it follow the pitch like a transposed recording.
//! * **Range** names the pitches looked for: `low` 70 to 700 Hz, `mid` 110 to 1000 Hz, `high`
//!   200 to 1600 Hz. A lower range needs longer periods to be seen, so it has a larger latency
//!   (the engine's [`latency_for`](atomik_dsp::psola_rt::latency_for), reported to the song's
//!   delay compensation; the device is `variable_latency`).
//! * **Mix** blends the dry input (delayed to line up) with the corrected sound.
//! * Sound that is not voiced (breath, consonants, silence) passes unchanged, with the same
//!   delay. Stereo input is analysed as its mono sum and both channels take the same grains.
//! * Deterministic maths (only `+ - * /`, `sqrt` and the crate's `exp2`, `log2` and cosine);
//!   non-finite input samples count as 0; everything is allocated in `prepare`; the audio
//!   thread neither allocates nor locks.

use crate::bypass::{Bypassable, bypass_param};
use crate::cv_quantizer::{ROOTS, SCALES, nearest_key, nearest_key_sticky};
use crate::tool_support::{audio_in, audio_out, choice, count, expo, finite, linear, sock};
use atomik_core::theory::{Scale, ScaleKind};
use atomik_core::{BATCH, NoteKind, ParamDescriptor, ParamId, Unit};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, Direction, PrepareInfo, ProcessContext,
    SocketDescriptor, SocketId, SocketKind,
};
use atomik_dsp::psola_rt::{Retarget, RtPsola};
use atomik_dsp::{exp2_det, log2_det};

const P_SCALE: u32 = 0;
const P_ROOT: u32 = 1;
const P_SOURCE: u32 = 2;
const P_SCALE_ID: u32 = 3;
const P_RETUNE: u32 = 4;
const P_AMOUNT: u32 = 5;
const P_HUMANIZE: u32 = 6;
const P_FORMANT: u32 = 7;
const P_RANGE: u32 = 8;
const P_MIX: u32 = 9;
const P_REF: u32 = 10;

/// `scale.source` values.
const SOURCE_DEVICE: u8 = 0;
const SOURCE_SONG: u8 = 1;
const SOURCE_CHORD: u8 = 2;
const SOURCE_NAMED: u8 = 3;

/// The pitch ranges: `(lowest, highest)` Hz of `low`, `mid`, `high`.
pub const RANGES: [(f32, f32); 3] = [(70.0, 700.0), (110.0, 1_000.0), (200.0, 1_600.0)];

/// How far past the middle between two notes the pitch must go to change the target, semitones.
const HYSTERESIS: f32 = 0.2;
/// Time constant of the note's centre, seconds.
const CENTRE_TAU: f32 = 0.15;
/// The scale changes the device remembers (for the delay between the input and the grains).
const MASKS: usize = 64;

static PARAMS: [ParamDescriptor; 12] = [
    choice(P_SCALE, "scale", "Scale", &SCALES, 0.0),
    choice(P_ROOT, "root", "Root", &ROOTS, 0.0),
    choice(
        P_SOURCE,
        "scale.source",
        "Scale source",
        &["device", "song", "chord", "named"],
        0.0,
    ),
    count(P_SCALE_ID, "scale.id", "Song scale", 0.0, 255.0, 0.0),
    expo(
        P_RETUNE,
        "retune",
        "Retune speed",
        1.0,
        1_000.0,
        40.0,
        Unit::Ms,
    ),
    linear(P_AMOUNT, "amount", "Amount", 0.0, 1.0, 1.0, Unit::Percent),
    linear(
        P_HUMANIZE,
        "humanize",
        "Humanize",
        0.0,
        1.0,
        0.3,
        Unit::Percent,
    ),
    linear(
        P_FORMANT,
        "formant",
        "Formant",
        0.0,
        1.0,
        1.0,
        Unit::Percent,
    ),
    choice(P_RANGE, "range", "Range", &["low", "mid", "high"], 1.0),
    linear(P_MIX, "mix", "Mix", 0.0, 1.0, 1.0, Unit::Percent),
    linear(P_REF, "ref", "Reference A4", 415.0, 466.0, 440.0, Unit::Hz),
    bypass_param(11),
];

const IN_L: SocketId = SocketId(0);
const IN_R: SocketId = SocketId(1);
const NOTES: SocketId = SocketId(2);
const OUT_L: SocketId = SocketId(3);
const OUT_R: SocketId = SocketId(4);

static SOCKETS: [SocketDescriptor; 5] = [
    audio_in(0, "in_l", "In L"),
    audio_in(1, "in_r", "In R"),
    sock(
        2,
        "notes_in",
        "Notes in",
        SocketKind::Notes,
        Direction::Input,
    ),
    audio_out(3, "out_l", "Out L"),
    audio_out(4, "out_r", "Out R"),
];

/// Static description of the pitch correction.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    stages: &[],
    type_id: "atomik.pitch-correction",
    name: "Pitch Correction",
    kind: DeviceKind::Effect,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// Factory registering [`PitchCorrection`].
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: crate::bypass::matched(&DESCRIPTOR),
        create: || Box::new(Bypassable::new(PitchCorrection::new())),
    }
}

/// The latency in frames of `range` (an index into [`RANGES`]) at `sample_rate`.
pub fn latency_samples(range: usize, sample_rate: f32) -> usize {
    atomik_dsp::psola_rt::latency_for(sample_rate, RANGES[range.min(RANGES.len() - 1)].0)
}

/// `exp(-x)` for `x >= 0`.
#[inline]
fn decay(x: f32) -> f32 {
    exp2_det(-x * std::f32::consts::LOG2_E)
}

/// Decides the ratio of each grain: the scale, the notes, humanize, amount and retune.
#[derive(Debug, Clone)]
struct Corrector {
    ref_hz: f32,
    retune_s: f32,
    amount: f32,
    humanize: f32,
    /// The scales that held, with the input frame each began at.
    masks: [(i64, u16); MASKS],
    mask_n: u64,
    target: Option<i32>,
    /// The slow part of the sung deviation from the target, semitones.
    centre: f32,
    /// The correction in effect, semitones.
    applied: f32,
    fresh: bool,
}

impl Corrector {
    fn new() -> Self {
        Self {
            ref_hz: 440.0,
            retune_s: 0.04,
            amount: 1.0,
            humanize: 0.3,
            masks: [(0, 0); MASKS],
            mask_n: 0,
            target: None,
            centre: 0.0,
            applied: 0.0,
            fresh: true,
        }
    }

    fn reset(&mut self) {
        self.mask_n = 0;
        self.target = None;
        self.centre = 0.0;
        self.applied = 0.0;
        self.fresh = true;
    }

    /// Notes that the scale is `mask` from input frame `at` on.
    fn record(&mut self, at: i64, mask: u16) {
        if self.mask_n > 0 && self.masks[(self.mask_n - 1) as usize % MASKS].1 == mask {
            return;
        }
        self.masks[self.mask_n as usize % MASKS] = (at, mask);
        self.mask_n += 1;
    }

    /// The scale at input frame `at`.
    fn mask_at(&self, at: i64) -> u16 {
        if self.mask_n == 0 {
            return 0;
        }
        let oldest = self.mask_n.saturating_sub(MASKS as u64);
        let mut i = self.mask_n - 1;
        while i > oldest && self.masks[i as usize % MASKS].0 > at {
            i -= 1;
        }
        self.masks[i as usize % MASKS].1
    }
}

impl Retarget for Corrector {
    fn ratio(&mut self, at: i64, f0_hz: f32, dt: f32) -> f32 {
        let key = 69.0 + 12.0 * log2_det(f0_hz / self.ref_hz);
        let mask = self.mask_at(at);
        let target = match self.target {
            Some(cur) => nearest_key_sticky(mask, key, cur, HYSTERESIS),
            None => nearest_key(mask, key),
        };
        let dev = key - target as f32;
        if self.target == Some(target) {
            self.centre += (dev - self.centre) * (1.0 - decay(dt / CENTRE_TAU));
        } else {
            self.centre = dev;
        }
        self.target = Some(target);
        let h = self.humanize;
        let desired = self.amount * (-(1.0 - h) * dev - h * self.centre);
        if self.fresh {
            self.applied = desired;
            self.fresh = false;
        } else {
            self.applied += (desired - self.applied) * (1.0 - decay(dt / self.retune_s));
        }
        exp2_det(self.applied / 12.0).clamp(0.5, 2.0)
    }

    fn voice_off(&mut self) {
        self.target = None;
        self.fresh = true;
    }
}

/// The pitch correction device.
#[derive(Debug, Clone)]
pub struct PitchCorrection {
    sample_rate: f32,
    scale: u8,
    root: u8,
    source: u8,
    scale_id: u8,
    range: usize,
    formant: f32,
    mix: f32,
    own_mask: u16,
    /// Keys held on `notes_in`, and how many are held per pitch class.
    down: [bool; 128],
    held: [u8; 12],
    engine: RtPsola,
    corrector: Corrector,
}

impl Default for PitchCorrection {
    fn default() -> Self {
        Self::new()
    }
}

impl PitchCorrection {
    /// A pitch correction with default params at 48 kHz (`prepare` sets the real rate).
    pub fn new() -> Self {
        let mut d = Self {
            sample_rate: 48_000.0,
            scale: 0,
            root: 0,
            source: SOURCE_DEVICE,
            scale_id: 0,
            range: 1,
            formant: 1.0,
            mix: 1.0,
            own_mask: 0,
            down: [false; 128],
            held: [0; 12],
            engine: Self::engine_for(48_000.0, 1),
            corrector: Corrector::new(),
        };
        d.derive();
        d
    }

    fn engine_for(sample_rate: f32, range: usize) -> RtPsola {
        let (low, high) = RANGES[range];
        RtPsola::new(sample_rate, low, high)
    }

    fn derive(&mut self) {
        self.own_mask = Scale::new(self.root, ScaleKind::ALL[usize::from(self.scale)]).pitch_mask();
    }

    /// The pitch classes of the keys held, as a 12-bit mask.
    fn held_mask(&self) -> u16 {
        self.held
            .iter()
            .enumerate()
            .fold(0, |m, (pc, n)| if *n > 0 { m | 1 << pc } else { m })
    }

    /// The scale in effect at frame `offset` of the batch.
    fn mask_now(&self, ctx: &ProcessContext<'_>, offset: u16) -> u16 {
        let held = self.held_mask();
        if held != 0 {
            return held;
        }
        let harmony = ctx.harmony();
        let song = || harmony.key_at(offset).map(|k| k.pitch_mask());
        let chosen = match self.source {
            SOURCE_SONG => song(),
            SOURCE_CHORD => harmony
                .chord_at(offset)
                .map(|c| c.pitch_mask())
                .or_else(song),
            SOURCE_NAMED => harmony.scale_mask(self.scale_id),
            _ => None,
        };
        chosen.filter(|m| *m != 0).unwrap_or(self.own_mask)
    }

    fn note(&mut self, kind: NoteKind) {
        match kind {
            NoteKind::On { key, .. } => {
                let key = usize::from(key.min(127));
                if !self.down[key] {
                    self.down[key] = true;
                    self.held[key % 12] += 1;
                }
            }
            NoteKind::Off { key } => {
                let key = usize::from(key.min(127));
                if self.down[key] {
                    self.down[key] = false;
                    self.held[key % 12] -= 1;
                }
            }
            NoteKind::AllOff => {
                self.down = [false; 128];
                self.held = [0; 12];
            }
            _ => {}
        }
    }
}

impl Device for PitchCorrection {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &DESCRIPTOR
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        self.sample_rate = info.sample_rate.hz() as f32;
        self.engine = Self::engine_for(self.sample_rate, self.range);
        self.engine.set_preserve(self.formant);
        self.engine.set_mix(self.mix);
        self.reset();
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.corrector.reset();
        self.down = [false; 128];
        self.held = [0; 12];
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        let v = finite(plain);
        match id.0 {
            P_SCALE => {
                self.scale = v.clamp(0.0, (SCALES.len() - 1) as f32).round() as u8;
                self.derive();
            }
            P_ROOT => {
                self.root = v.clamp(0.0, 11.0).round() as u8;
                self.derive();
            }
            P_SOURCE => self.source = v.clamp(0.0, 3.0).round() as u8,
            P_SCALE_ID => self.scale_id = v.clamp(0.0, 255.0).round() as u8,
            P_RETUNE => self.corrector.retune_s = v.clamp(1.0, 1_000.0) * 0.001,
            P_AMOUNT => self.corrector.amount = v.clamp(0.0, 1.0),
            P_HUMANIZE => self.corrector.humanize = v.clamp(0.0, 1.0),
            P_FORMANT => {
                self.formant = v.clamp(0.0, 1.0);
                self.engine.set_preserve(self.formant);
            }
            P_RANGE => {
                let r = (v.clamp(0.0, 2.0).round() as usize).min(RANGES.len() - 1);
                if r != self.range {
                    self.range = r;
                    let (low, high) = RANGES[r];
                    self.engine.set_range(low, high);
                    self.corrector.reset();
                }
            }
            P_MIX => {
                self.mix = v.clamp(0.0, 1.0);
                self.engine.set_mix(self.mix);
            }
            P_REF => self.corrector.ref_hz = v.clamp(415.0, 466.0),
            _ => {}
        }
    }

    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        let in_l = *ctx.input(IN_L);
        let in_r = *ctx.input(IN_R);
        // The scale from this batch on, by frame of the input it applies to.
        let t0 = self.engine.input_count();
        let events = ctx.notes_in(NOTES);
        let mut ev = 0;
        let mut off = 0u16;
        loop {
            while ev < events.len() && events[ev].offset <= off {
                let kind = events[ev].kind;
                self.note(kind);
                ev += 1;
            }
            let mask = self.mask_now(ctx, off);
            self.corrector.record(t0 + i64::from(off), mask);
            // The next change: a note, or a change of the song's key or chord.
            let next_event = events.get(ev).map(|e| e.offset);
            let next_mark = ctx
                .harmony()
                .marks()
                .iter()
                .map(|m| m.offset)
                .find(|o| *o > off);
            match (next_event, next_mark) {
                (Some(a), Some(b)) => off = a.min(b),
                (Some(a), None) => off = a,
                (None, Some(b)) => off = b,
                (None, None) => break,
            }
        }
        let mut out_l = [0.0f32; BATCH];
        let mut out_r = [0.0f32; BATCH];
        self.engine
            .process(&in_l, &in_r, &mut out_l, &mut out_r, &mut self.corrector);
        *ctx.output(OUT_L) = out_l;
        *ctx.output(OUT_R) = out_r;
    }

    fn latency_frames(&self) -> u32 {
        self.engine.latency() as u32
    }

    fn variable_latency(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests;
