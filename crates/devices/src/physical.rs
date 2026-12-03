//! `atomik.physical`: Physical Model, an instrument made of a resonator that a key tunes and an
//! exciter that sets it going. The resonators are a string (a digital waveguide), a bar (a bank of
//! modes) and a tube (a waveguide with a reed or a jet); the exciters are a pluck, a strike, a
//! bow, a breath and the device's own audio input. Every pair makes a sound, and the pairs that
//! are real instruments (a plucked string, a struck bar, a bowed string, a blown reed, a flute)
//! are the ones that have a model of their own behind them.
//!
//! # Signal flow
//!
//! ```text
//! exciter (pluck / strike burst, bow friction, breath, audio input)
//!   -> resonator (string loop / bar modes / tube loop, 1 per key) -> pan -> level and expression
//!   -> DC block -> body -> output gain -> soft limit
//! ```
//!
//! * **Voices.** Up to `voices` (16). A key takes a free voice; with none free the quietest
//!   released voice (else the oldest) is stolen and fades out over 2 ms before the new note
//!   starts. A key struck again while its voice still sounds excites the same resonator again.
//!   The sustain pedal (CC 64), volume (CC 7), expression (CC 11), pitch bend and its range
//!   (`bend.range`, RPN 0) work as on the other instruments, and the project's master tune shifts
//!   every key. The model and the exciter are read when a note starts; the rest follow the params.
//! * **String.** A loop with the loss and the stiffness of [`atomik_dsp::pluck::PluckString`]
//!   (`res.decay`, `res.brightness`, `string.stiffness`), tuned to the exact delay of both filters.
//! * **Bar.** Twelve modes ([`atomik_dsp::physical::Bar`]) at the ratios of `bar.tuning`, each
//!   decaying at `res.decay` plus a loss that grows with its frequency and that `bar.material`
//!   sets (wood to metal); `exc.position` is where the bar is struck. The modes are in `f64`.
//! * **Tube.** The string's loop closed as a tube ([`atomik_dsp::physical::Bore`]): `pipe.type`
//!   Reed is closed at one end (half a period round the loop, odd partials), Flute is open at
//!   both ends with a jet in the loop. Tuning compensates the loss and the jet.
//! * **Exciters.** *Pluck*: a shaped noise burst (`exc.hardness` is its cutoff, `exc.position`
//!   where it lands on a string or a tube). *Strike*: a half-sine pulse of the contact time of a
//!   mallet (`exc.hardness`: from 7 ms soft to 0.3 ms hard, shorter for a harder blow) with the
//!   same impulse whatever the hardness. *Bow*: stick-slip friction between the bow and the
//!   resonator, `bow.speed` and `bow.pressure` (a light bow squeaks, a heavy one grinds). *Breath*:
//!   on a tube, the reed or the jet driven by `breath.pressure` (with `breath.noise` and
//!   `breath.stiffness`); on a string or a bar, a band of noise that the resonator rings with.
//!   *Input*: the audio on `in_l` and `in_r` (a mono input on `in_l` alone feeds both) drives the
//!   resonator of every key held, at `input.level`. A bow, a breath and the input rise over
//!   `exc.attack` while a key is held and fall over `res.release` after it.
//! * **Release.** A key-off damps the resonator as a finger or a damper would: the fall of 60 dB
//!   takes at most `res.release`.
//! * **Body.** `body` chooses an instrument body ([`atomik_dsp::pluck::body::BODY_NAMES`]) and
//!   `body.mix` how much of its filtering is heard.
//! * **Output.** `out.width` spreads the keys (low left, high right); `out.gain` is in dB.
//!
//! # Per-note expression
//!
//! A note's tuning (semitones) adds to the pitch beside the bend and glides over 6 ms (within the
//! first 64 samples of a note it applies at once); its slide moves the strike position; the
//! pressure of the key (`PolyPressure`, `ChannelPressure`, the note's pressure) adds
//! `press.amount` of itself to the bow pressure and the breath pressure, so a swell is a
//! crescendo of a bow or a breath.
//!
//! Everything is deterministic (the noise is a function of the device seed, the key and a note
//! counter), allocation-free in `process`, and finite for any parameters, notes and input. A
//! device whose voices are all free and whose body has rung out is quiescent: the engine leaves it
//! uncalled while its inputs are silent.

use crate::controller_state::{
    ControllerState, DEFAULT_BEND_RANGE, Effect, KeyExpression, MAX_BEND_RANGE,
};
use crate::poly_synth::soft_limit;
use crate::tool_support::{choice, count, expo, finite, linear};
use atomik_core::{BATCH, NoteEvent, NoteKind, ParamDescriptor, ParamId, Unit};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, Direction, PrepareInfo, ProcessContext,
    SocketDescriptor, SocketId, SocketKind,
};
use atomik_dsp::physical::{
    BAR_TUNING_NAMES, Bar, BarTone, Bore, BoreDrive, BoreKind, BowedString, Breath, LOOP_LIMIT,
    Mallet, StrikeParams, bow_injection,
};
use atomik_dsp::pluck::body::{BODY_NAMES, Body};
use atomik_dsp::pluck::{Pick, PickParams, PluckString, StringTone};
use atomik_dsp::rng::hash64;
use atomik_dsp::{STEAL_FADE_MS, Smoother, exp2_det, flush_denormal, log2_det, sin_cycles};

/// Voices (keys that can sound at once).
pub const MAX_VOICES: usize = 16;

/// Samples between control updates (pitch, loop and pan of a voice); aligned to the sample count of
/// the device, so the output does not depend on how the host cuts the render.
const STEP: u32 = 16;
/// Time a change of tuning takes, milliseconds.
const GLIDE_MS: f32 = 6.0;
/// A note this young takes its tuning expression at once.
const IMMEDIATE: u32 = 64;
/// A released voice below this level is free.
const IDLE: f32 = 1e-5;
/// Seconds the output gain takes to follow a change.
const GAIN_SMOOTH_MS: f32 = 10.0;
/// Pole of the DC blockers, as a corner in Hz.
const DC_HZ: f32 = 8.0;
/// Seconds the body is allowed to ring after the last voice before the device rests.
const TAIL_S: f32 = 0.6;
/// The time constant of the level follower that frees a voice, seconds.
const ENV_S: f32 = 0.06;

const P_VOICES: u32 = 0;
const P_MODEL: u32 = 1;
const P_EXCITER: u32 = 2;
const P_DECAY: u32 = 3;
const P_BRIGHT: u32 = 4;
const P_RELEASE: u32 = 5;
const P_POSITION: u32 = 6;
const P_HARDNESS: u32 = 7;
const P_ATTACK: u32 = 8;
const P_VEL: u32 = 9;
const P_PRESS: u32 = 10;
const P_STIFF: u32 = 11;
const P_TUNING: u32 = 12;
const P_MATERIAL: u32 = 13;
const P_TUBE: u32 = 14;
const P_BREATH: u32 = 15;
const P_BREATH_NOISE: u32 = 16;
const P_REED: u32 = 17;
const P_BOW_PRESSURE: u32 = 18;
const P_BOW_SPEED: u32 = 19;
const P_INPUT: u32 = 20;
const P_BODY: u32 = 21;
const P_BODY_MIX: u32 = 22;
const P_OUT: u32 = 23;
const P_WIDTH: u32 = 24;
const P_BEND: u32 = 25;

/// The `model` choices.
const MODELS: &[&str] = &["String", "Struck bar", "Pipe"];
/// The `exciter` choices.
const EXCITERS: &[&str] = &["Pluck", "Strike", "Bow", "Breath", "Input"];
/// The `pipe.type` choices.
const TUBES: &[&str] = &["Reed", "Flute"];
const BODIES: Unit = Unit::Choice(&BODY_NAMES);
const TUNINGS: Unit = Unit::Choice(&BAR_TUNING_NAMES);

static PARAMS: [ParamDescriptor; 26] = [
    count(P_VOICES, "voices", "Voices", 1.0, MAX_VOICES as f32, 8.0),
    choice(P_MODEL, "model", "Resonator", MODELS, 0.0),
    choice(P_EXCITER, "exciter", "Exciter", EXCITERS, 0.0),
    expo(
        P_DECAY,
        "res.decay",
        "Decay",
        50.0,
        20_000.0,
        2_500.0,
        Unit::Ms,
    ),
    linear(
        P_BRIGHT,
        "res.brightness",
        "Brightness",
        0.0,
        1.0,
        0.55,
        Unit::Percent,
    ),
    expo(
        P_RELEASE,
        "res.release",
        "Release",
        20.0,
        20_000.0,
        600.0,
        Unit::Ms,
    ),
    linear(
        P_POSITION,
        "exc.position",
        "Position",
        0.0,
        1.0,
        0.3,
        Unit::Percent,
    ),
    linear(
        P_HARDNESS,
        "exc.hardness",
        "Hardness",
        0.0,
        1.0,
        0.5,
        Unit::Percent,
    ),
    expo(
        P_ATTACK,
        "exc.attack",
        "Attack",
        5.0,
        2_000.0,
        60.0,
        Unit::Ms,
    ),
    linear(P_VEL, "vel.sens", "Velocity", 0.0, 1.0, 0.7, Unit::Percent),
    linear(
        P_PRESS,
        "press.amount",
        "Pressure",
        0.0,
        1.0,
        0.5,
        Unit::Percent,
    ),
    linear(
        P_STIFF,
        "string.stiffness",
        "Stiffness",
        0.0,
        1.0,
        0.2,
        Unit::Percent,
    ),
    ParamDescriptor {
        id: ParamId(P_TUNING),
        key: "bar.tuning",
        name: "Bar tuning",
        min: 0.0,
        max: (BAR_TUNING_NAMES.len() - 1) as f32,
        default: 1.0,
        taper: atomik_core::Taper::Linear,
        unit: TUNINGS,
        discrete: true,
    },
    linear(
        P_MATERIAL,
        "bar.material",
        "Bar material",
        0.0,
        1.0,
        0.6,
        Unit::Percent,
    ),
    choice(P_TUBE, "pipe.type", "Pipe type", TUBES, 0.0),
    linear(
        P_BREATH,
        "breath.pressure",
        "Breath pressure",
        0.0,
        1.0,
        0.65,
        Unit::Percent,
    ),
    linear(
        P_BREATH_NOISE,
        "breath.noise",
        "Breath noise",
        0.0,
        1.0,
        0.2,
        Unit::Percent,
    ),
    linear(
        P_REED,
        "breath.stiffness",
        "Reed / jet",
        0.0,
        1.0,
        0.5,
        Unit::Percent,
    ),
    linear(
        P_BOW_PRESSURE,
        "bow.pressure",
        "Bow pressure",
        0.0,
        1.0,
        0.5,
        Unit::Percent,
    ),
    linear(
        P_BOW_SPEED,
        "bow.speed",
        "Bow speed",
        0.0,
        1.0,
        0.5,
        Unit::Percent,
    ),
    linear(
        P_INPUT,
        "input.level",
        "Input level",
        -60.0,
        12.0,
        0.0,
        Unit::Db,
    ),
    ParamDescriptor {
        id: ParamId(P_BODY),
        key: "body",
        name: "Body",
        min: 0.0,
        max: (BODY_NAMES.len() - 1) as f32,
        default: 0.0,
        taper: atomik_core::Taper::Linear,
        unit: BODIES,
        discrete: true,
    },
    linear(
        P_BODY_MIX,
        "body.mix",
        "Body mix",
        0.0,
        1.0,
        0.6,
        Unit::Percent,
    ),
    linear(P_OUT, "out.gain", "Output gain", -24.0, 12.0, 0.0, Unit::Db),
    linear(
        P_WIDTH,
        "out.width",
        "Stereo width",
        0.0,
        1.0,
        0.4,
        Unit::Percent,
    ),
    linear(
        P_BEND,
        "bend.range",
        "Bend range",
        0.0,
        MAX_BEND_RANGE,
        DEFAULT_BEND_RANGE,
        Unit::Semitones,
    ),
];

const NOTES_IN: SocketId = SocketId(0);
const IN_L: SocketId = SocketId(1);
const IN_R: SocketId = SocketId(2);
const OUT_L: SocketId = SocketId(3);
const OUT_R: SocketId = SocketId(4);

static SOCKETS: [SocketDescriptor; 5] = [
    SocketDescriptor {
        id: NOTES_IN,
        key: "notes_in",
        name: "Notes in",
        kind: SocketKind::Notes,
        direction: Direction::Input,
    },
    SocketDescriptor {
        id: IN_L,
        key: "in_l",
        name: "In L",
        kind: SocketKind::Audio,
        direction: Direction::Input,
    },
    SocketDescriptor {
        id: IN_R,
        key: "in_r",
        name: "In R",
        kind: SocketKind::Audio,
        direction: Direction::Input,
    },
    SocketDescriptor {
        id: OUT_L,
        key: "out_l",
        name: "Out L",
        kind: SocketKind::Audio,
        direction: Direction::Output,
    },
    SocketDescriptor {
        id: OUT_R,
        key: "out_r",
        name: "Out R",
        kind: SocketKind::Audio,
        direction: Direction::Output,
    },
];

/// Static description of Physical Model.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    stages: &[],
    type_id: "atomik.physical",
    name: "Physical Model",
    kind: DeviceKind::Instrument,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// Factory registering [`PhysicalModel`].
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: &DESCRIPTOR,
        create: || Box::new(PhysicalModel::new()),
    }
}

/// The resonator of a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Model {
    String,
    Bar,
    Tube,
}

/// What sets the resonator going.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exciter {
    Pluck,
    Strike,
    Bow,
    Breath,
    Input,
}

impl Exciter {
    /// Whether the exciter goes on while the key is held (the others are one burst).
    fn sustained(self) -> bool {
        matches!(self, Self::Bow | Self::Breath | Self::Input)
    }
}

/// The level of a model and exciter at the output (the exciters are scaled so that the pairs sound
/// about as loud as each other at full velocity).
fn output_level(model: Model, exciter: Exciter) -> f32 {
    match (model, exciter) {
        (Model::String, Exciter::Bow) => 0.6,
        (Model::String, Exciter::Breath) => 0.6,
        (Model::Bar, Exciter::Bow) => 1.5,
        (Model::Bar, Exciter::Input) => 3.0,
        (Model::Tube, Exciter::Bow) => 3.0,
        _ => 1.0,
    }
}

/// The params in the form the voices use.
#[derive(Debug, Clone, Copy)]
struct Shared {
    model: Model,
    exciter: Exciter,
    tube: BoreKind,
    decay_s: f32,
    brightness: f32,
    release_s: f32,
    position: f32,
    hardness: f32,
    /// Per-sample steps of the drive towards 1 and towards 0.
    attack_k: f32,
    release_k: f32,
    velocity: f32,
    press: f32,
    stiffness: f32,
    tuning: usize,
    material: f32,
    breath: f32,
    breath_noise: f32,
    reed: f32,
    bow_pressure: f32,
    bow_speed: f32,
    input_gain: f32,
    width: f32,
    /// Master tune in cents.
    tune: f32,
    sample_rate: f32,
}

/// One key: a resonator and the exciters that set it going.
struct Voice {
    string: PluckString,
    bowed: BowedString,
    bore: Bore,
    bar: Bar,
    pick: Pick,
    mallet: Mallet,
    noise: Breath,
    model: Model,
    exciter: Exciter,
    key: u8,
    velocity: f32,
    gate: bool,
    /// Rendering (the resonator is ticked).
    active: bool,
    /// A start is due before the next sample.
    starting: bool,
    /// The note that starts next, with its velocity.
    queued: Option<(u8, f32)>,
    /// Fading out before the queued note starts (a stolen voice).
    fading: bool,
    fade: f32,
    /// The resonator is cleared when the queued note starts (after a steal).
    clear: bool,
    order: u32,
    age: u32,
    env: f32,
    /// How far a bow, a breath or the input is driving, `0..=1`.
    drive: f32,
    glide: Smoother,
    /// The speed and friction slope of the bow, the breath pressure and the noise of the breath,
    /// as of the last control update.
    bow_speed: f32,
    bow_slope: f32,
    blow: f32,
    blow_noise: f32,
    blow_noise_level: f32,
    reed: f32,
    in_gain: f32,
    /// The level of the voice at the output.
    level: f32,
    /// What the bar returned last sample (the bow reads it).
    last: f32,
    /// DC blocker of the resonator's output.
    dc: (f32, f32),
    gain: [f32; 2],
}

impl Voice {
    fn new(sample_rate: f32) -> Self {
        Self {
            string: PluckString::new(sample_rate),
            bowed: BowedString::new(sample_rate),
            bore: Bore::new(sample_rate),
            bar: Bar::new(sample_rate),
            pick: Pick::new(sample_rate),
            mallet: Mallet::new(sample_rate),
            noise: Breath::new(sample_rate, 0),
            model: Model::String,
            exciter: Exciter::Pluck,
            key: 0,
            velocity: 0.0,
            gate: false,
            active: false,
            starting: false,
            queued: None,
            fading: false,
            fade: 1.0,
            clear: false,
            order: 0,
            age: 0,
            env: 0.0,
            drive: 0.0,
            glide: Smoother::new(0.0, GLIDE_MS, sample_rate / STEP as f32),
            bow_speed: 0.0,
            bow_slope: 5.0,
            blow: 0.0,
            blow_noise: 0.0,
            blow_noise_level: 0.0,
            reed: 0.5,
            in_gain: 0.0,
            level: 1.0,
            last: 0.0,
            dc: (0.0, 0.0),
            gain: [0.0; 2],
        }
    }

    fn reset(&mut self, sample_rate: f32) {
        self.clear_resonator();
        self.gate = false;
        self.active = false;
        self.starting = false;
        self.queued = None;
        self.fading = false;
        self.fade = 1.0;
        self.clear = false;
        self.order = 0;
        self.age = 0;
        self.env = 0.0;
        self.glide = Smoother::new(0.0, GLIDE_MS, sample_rate / STEP as f32);
    }

    fn clear_resonator(&mut self) {
        self.string.reset();
        self.bowed.reset();
        self.bore.reset();
        self.bar.reset();
        self.pick.reset();
        self.mallet.reset();
        self.drive = 0.0;
        self.last = 0.0;
        self.dc = (0.0, 0.0);
    }

    /// The key this voice answers to (the queued note's when one waits).
    fn current_key(&self) -> u8 {
        self.queued.map_or(self.key, |(k, _)| k)
    }

    fn taken(&self) -> bool {
        self.active || self.starting
    }

    /// The pitch of the note in Hz for a glide value `bend` (semitones).
    fn hz(&self, c: &Shared, glide: f32) -> f32 {
        let semitones = f32::from(self.key) + glide + c.tune * 0.01;
        440.0 * exp2_det((semitones - 69.0) * (1.0 / 12.0))
    }

    /// The loop settings of the resonator for the note as it is now.
    fn tone(&self, c: &Shared, hz: f32) -> (f32, f32) {
        // A higher key rings shorter (strings and bars), a tube's decay is its loss as set.
        let mut decay = if self.model == Model::Tube {
            c.decay_s
        } else {
            c.decay_s * exp2_det(-0.35 * log2_det(hz * (1.0 / 220.0)))
        };
        if !self.gate {
            // A damper on the resonator: the fall takes at most `release`.
            decay = decay.min(c.release_s.max(0.02));
        }
        (decay, c.brightness)
    }

    /// Updates pitch, loop, pressure and pan from the note's expression. `steps` is the glide of
    /// the delay in samples (0 jumps).
    fn control(
        &mut self,
        c: &Shared,
        expr: KeyExpression,
        pressure: f32,
        bend: f32,
        steps: u32,
        start: bool,
    ) {
        let target = expr.pitch + bend;
        if self.age < IMMEDIATE {
            self.glide.set_immediate(target);
        } else {
            self.glide.set_target(target);
        }
        let glide = self.glide.next_value();
        let hz = self.hz(c, glide);
        let (decay, brightness) = self.tone(c, hz);
        match self.model {
            Model::String => {
                let tone = StringTone {
                    decay_s: decay,
                    brightness,
                    stiffness: c.stiffness,
                };
                if self.exciter == Exciter::Bow {
                    // The bow sits near the bridge: `position` moves it from there to the middle.
                    let place = 0.04 + 0.3 * c.position;
                    self.bowed.set_pitch(hz, &tone, place, steps);
                } else {
                    self.string.set_pitch(hz, &tone, steps);
                }
            }
            Model::Tube => {
                let tone = StringTone {
                    decay_s: decay,
                    brightness,
                    stiffness: 0.0,
                };
                if start {
                    self.bore
                        .start(c.tube, c.sample_rate, &mut self.string, hz, &tone);
                } else {
                    self.bore.tune(&mut self.string, hz, &tone, steps);
                }
            }
            Model::Bar => {
                let tone = BarTone {
                    decay_s: decay,
                    material: c.material,
                    brightness,
                    position: (c.position + expr.slide).clamp(0.0, 1.0),
                    tuning: c.tuning,
                };
                self.bar.set(hz, &tone);
            }
        }

        // The pressure of the key adds to the pressure of the bow and of the breath.
        let swell = c.press * pressure;
        let gain = 1.0 - c.velocity + c.velocity * self.velocity;
        let bow = (c.bow_pressure + swell).clamp(0.0, 1.0);
        self.bow_slope = 5.0 - 4.0 * bow;
        self.bow_speed = (0.05 + 0.45 * c.bow_speed) * (0.3 + 0.7 * gain) * (0.5 + 0.5 * bow);
        self.blow = ((c.breath + swell) * (0.5 + 0.5 * gain)).clamp(0.0, 1.0);
        self.blow_noise = c.breath_noise;
        self.reed = c.reed;
        self.in_gain = c.input_gain * gain;
        // Breath on a string or a bar is a band of noise whose level follows the pressure.
        self.blow_noise_level = self.blow;

        // The pan: keys spread low to high.
        let centre = ((f32::from(self.key) - 60.0) * (1.0 / 30.0)).clamp(-1.0, 1.0) * c.width * 0.6;
        let theta = f64::from(centre + 1.0) * 0.125;
        self.gain[0] = sin_cycles(theta + 0.25) as f32;
        self.gain[1] = sin_cycles(theta) as f32;
    }

    /// One sample of the resonator and its exciter: the mono output of the voice.
    #[inline]
    fn resonate(&mut self, c: &Shared, input: f32) -> f32 {
        let exciter = self.exciter;
        let target = if self.gate { 1.0 } else { 0.0 };
        if exciter.sustained() {
            let k = if self.gate { c.attack_k } else { c.release_k };
            self.drive = flush_denormal(self.drive + (target - self.drive) * k);
        }
        let drive = self.drive;
        let burst = match exciter {
            Exciter::Pluck => self.pick.sample(),
            Exciter::Strike => self.mallet.sample(),
            _ => 0.0,
        };
        // What the sustained exciters add into a loop that does not feed back into them.
        let added = match exciter {
            Exciter::Breath => {
                let gain = if self.model == Model::Bar { 0.01 } else { 0.08 };
                self.noise.next_sample() * self.blow_noise_level * gain * drive
            }
            Exciter::Input => input * self.in_gain * drive,
            _ => burst,
        };
        match self.model {
            Model::String => {
                if exciter == Exciter::Bow {
                    self.bowed.tick(self.bow_speed * drive, self.bow_slope)
                } else {
                    self.string.tick_with(|base| {
                        flush_denormal((base + added).clamp(-LOOP_LIMIT, LOOP_LIMIT))
                    })
                }
            }
            Model::Bar => {
                let y = match exciter {
                    Exciter::Pluck | Exciter::Strike => self.bar.tick(burst),
                    Exciter::Bow => {
                        let inj = bow_injection(
                            self.bar.velocity(),
                            self.bow_speed * drive,
                            self.bow_slope,
                        );
                        self.bar.tick_driven(inj * BAR_BOW_GAIN)
                    }
                    _ => {
                        // A noise or a sound is scaled by how little of it the first mode takes in.
                        let boost = if exciter == Exciter::Breath {
                            self.bar.boost()
                        } else {
                            self.bar.boost().sqrt()
                        };
                        self.bar
                            .tick_driven((added * boost).clamp(-LOOP_LIMIT, LOOP_LIMIT))
                    }
                };
                self.last = y;
                y
            }
            Model::Tube => {
                let d = match exciter {
                    Exciter::Bow => BoreDrive::Bowed {
                        speed: self.bow_speed * drive,
                        slope: self.bow_slope,
                    },
                    Exciter::Breath => {
                        let p = self.blow * drive;
                        BoreDrive::Blown {
                            pressure: p * (1.0 + 0.3 * self.blow_noise * self.noise.next_sample()),
                            stiffness: self.reed,
                            // A little noise always, so that a jet with none still starts.
                            noise: (0.002 + 0.2 * self.blow_noise) * p * self.noise.next_sample(),
                        }
                    }
                    _ => BoreDrive::Linear(added),
                };
                let y = self.bore.tick(&mut self.string, d);
                // A tube sits on an offset (the breath): take it out of the voice.
                let out = y - self.dc.0 + self.dc.1 * c.dc_pole();
                self.dc = (y, flush_denormal(out));
                out
            }
        }
    }

    /// One sample: the stereo output of the voice.
    #[inline]
    fn tick(&mut self, c: &Shared, input: f32, fade_step: f32) -> (f32, f32) {
        let y = self.resonate(c, input) * self.level;
        let (l, r) = (y * self.gain[0], y * self.gain[1]);
        let env_k = c.env_k();
        self.env = (l.abs() + r.abs()).max(self.env * env_k);
        self.age = self.age.saturating_add(1);
        if self.fading {
            self.fade -= fade_step;
            if self.fade <= 0.0 {
                self.fade = 0.0;
                self.fading = false;
                self.clear = true;
            }
            let g = self.fade;
            return (l * g, r * g);
        }
        if !self.gate && self.env < IDLE && self.drive < 1e-4 {
            self.active = false;
        }
        (l, r)
    }
}

impl Shared {
    /// The pole of the DC blockers.
    #[inline]
    fn dc_pole(&self) -> f32 {
        1.0 - std::f32::consts::TAU * DC_HZ / self.sample_rate
    }

    /// The per-sample decay of the level follower.
    #[inline]
    fn env_k(&self) -> f32 {
        1.0 - 1.0 / (ENV_S * self.sample_rate)
    }
}

/// Physical Model.
pub struct PhysicalModel {
    sample_rate: f32,
    seed: u64,
    values: [f32; 26],
    shared: Shared,
    voices: Vec<Voice>,
    voice_limit: usize,
    ctl: ControllerState,
    body: Body,
    body_mix: f32,
    gain: Smoother,
    dc: [(f32, f32); 2],
    fade_step: f32,
    clock: u32,
    plucks: u32,
    counter: u32,
    fresh: bool,
    /// Samples since a voice last sounded (saturating), and how many make a rest.
    quiet: u32,
    tail: u32,
    /// Whether the device said at the end of its last batch that it is quiescent.
    rest: bool,
    #[cfg(test)]
    probe: Option<std::sync::Arc<tests::Probe>>,
}

impl Default for PhysicalModel {
    fn default() -> Self {
        Self::new()
    }
}

impl PhysicalModel {
    /// A Physical Model with the default params at 48 kHz (`prepare` sets the real rate and seed).
    pub fn new() -> Self {
        let sr = 48_000.0;
        let mut s = Self {
            sample_rate: sr,
            seed: 0,
            values: std::array::from_fn(|i| PARAMS[i].default),
            shared: Shared {
                model: Model::String,
                exciter: Exciter::Pluck,
                tube: BoreKind::Reed,
                decay_s: 1.0,
                brightness: 0.0,
                release_s: 1.0,
                position: 0.0,
                hardness: 0.0,
                attack_k: 0.0,
                release_k: 0.0,
                velocity: 0.0,
                press: 0.0,
                stiffness: 0.0,
                tuning: 0,
                material: 0.0,
                breath: 0.0,
                breath_noise: 0.0,
                reed: 0.0,
                bow_pressure: 0.0,
                bow_speed: 0.0,
                input_gain: 0.0,
                width: 0.0,
                tune: 0.0,
                sample_rate: sr,
            },
            voices: (0..MAX_VOICES).map(|_| Voice::new(sr)).collect(),
            voice_limit: 8,
            ctl: ControllerState::new(),
            body: Body::new(sr),
            body_mix: 0.0,
            gain: Smoother::new(1.0, GAIN_SMOOTH_MS, sr),
            dc: [(0.0, 0.0); 2],
            fade_step: 0.0,
            clock: 0,
            plucks: 0,
            counter: 0,
            fresh: true,
            quiet: 0,
            tail: 0,
            rest: false,
            #[cfg(test)]
            probe: None,
        };
        s.derive_rate();
        s.apply_all();
        s.reset();
        s
    }

    fn derive_rate(&mut self) {
        let sr = self.sample_rate;
        self.shared.sample_rate = sr;
        self.fade_step = 1.0 / (STEAL_FADE_MS * 0.001 * sr).max(1.0);
        self.tail = (TAIL_S * sr) as u32;
        self.ctl.set_sample_rate(sr);
        self.gain.set_time(GAIN_SMOOTH_MS, sr);
    }

    fn apply_all(&mut self) {
        for i in 0..PARAMS.len() {
            self.apply(i as u32);
        }
    }

    /// The per-sample step of a one-pole follower that covers about 95 % of its way in `ms`.
    fn follower(&self, ms: f32) -> f32 {
        let tau = (ms * 0.001 * self.sample_rate / 3.0).max(1.0);
        1.0 - exp2_det(-std::f32::consts::LOG2_E / tau)
    }

    fn apply(&mut self, id: u32) {
        let v = finite(self.values[id as usize]);
        let p = &PARAMS[id as usize];
        let v = v.clamp(p.min, p.max);
        match id {
            P_VOICES => self.voice_limit = (v.round() as usize).clamp(1, MAX_VOICES),
            P_MODEL => {
                self.shared.model = match v.round() as u32 {
                    0 => Model::String,
                    1 => Model::Bar,
                    _ => Model::Tube,
                }
            }
            P_EXCITER => {
                self.shared.exciter = match v.round() as u32 {
                    0 => Exciter::Pluck,
                    1 => Exciter::Strike,
                    2 => Exciter::Bow,
                    3 => Exciter::Breath,
                    _ => Exciter::Input,
                }
            }
            P_DECAY => self.shared.decay_s = v * 0.001,
            P_BRIGHT => self.shared.brightness = v,
            P_RELEASE => {
                self.shared.release_s = v * 0.001;
                self.shared.release_k = self.follower(v);
            }
            P_POSITION => self.shared.position = v,
            P_HARDNESS => self.shared.hardness = v,
            P_ATTACK => self.shared.attack_k = self.follower(v),
            P_VEL => self.shared.velocity = v,
            P_PRESS => self.shared.press = v,
            P_STIFF => self.shared.stiffness = v,
            P_TUNING => self.shared.tuning = (v.round() as usize).min(BAR_TUNING_NAMES.len() - 1),
            P_MATERIAL => self.shared.material = v,
            P_TUBE => {
                self.shared.tube = if v.round() as u32 == 0 {
                    BoreKind::Reed
                } else {
                    BoreKind::Flute
                }
            }
            P_BREATH => self.shared.breath = v,
            P_BREATH_NOISE => self.shared.breath_noise = v,
            P_REED => self.shared.reed = v,
            P_BOW_PRESSURE => self.shared.bow_pressure = v,
            P_BOW_SPEED => self.shared.bow_speed = v,
            P_INPUT => self.shared.input_gain = exp2_det(v * 0.166_096_4),
            P_BODY => self.body.set_kind(v.round() as usize),
            P_BODY_MIX => self.body_mix = v,
            P_OUT => self.gain.set_target(exp2_det(v * 0.166_096_4)),
            P_WIDTH => self.shared.width = v,
            P_BEND => self.ctl.set_bend_range(v),
            _ => {}
        }
        // The two followers depend on the sample rate and are set again by `prepare`.
    }

    // ---- notes ----

    fn note_on(&mut self, key: u8, velocity: f32) {
        let key = key.min(127);
        self.ctl.note_on(key);
        let velocity = finite(velocity).clamp(0.0, 1.0);
        self.clock = self.clock.wrapping_add(1);
        let order = self.clock;
        let limit = self.voice_limit;
        // The same key still sounding (or waiting): excite that resonator again.
        let slot = self.voices[..limit]
            .iter()
            .position(|v| v.taken() && v.current_key() == key)
            .or_else(|| self.voices[..limit].iter().position(|v| !v.taken()));
        let slot = slot.unwrap_or_else(|| self.victim(limit));
        let steal = self.voices[slot].taken() && self.voices[slot].current_key() != key;
        let v = &mut self.voices[slot];
        v.queued = Some((key, velocity));
        v.order = order;
        v.starting = true;
        v.gate = true;
        // A voice that is sounding fades out first; one that has not begun can be taken at once.
        if steal && v.active {
            v.fading = true;
        }
    }

    /// The voice to steal among the first `limit`: a released one, the quietest, else the oldest.
    fn victim(&self, limit: usize) -> usize {
        let mut best = 0;
        for (i, v) in self.voices[..limit].iter().enumerate() {
            let b = &self.voices[best];
            let older = (v.order.wrapping_sub(b.order) as i32).cmp(&0);
            let order = v.gate.cmp(&b.gate).then_with(|| {
                if v.gate {
                    older
                } else {
                    v.env.total_cmp(&b.env).then(older)
                }
            });
            if order.is_lt() {
                best = i;
            }
        }
        best
    }

    fn release_key(&mut self, key: u8) {
        for v in self.voices.iter_mut().filter(|v| v.taken()) {
            if v.current_key() == key {
                v.gate = false;
            }
        }
    }

    fn handle(&mut self, kind: NoteKind) {
        match kind {
            NoteKind::On { key, velocity } => self.note_on(key, velocity),
            NoteKind::Off { key } => {
                let key = key.min(127);
                if self.ctl.note_off(key) {
                    self.release_key(key);
                }
            }
            NoteKind::AllOff => {
                self.ctl.all_off();
                for v in &mut self.voices {
                    v.gate = false;
                }
            }
            _ => {
                if self.ctl.handle(kind) == Effect::ReleaseHeld {
                    let mut keys = [0u8; 128];
                    let mut n = 0;
                    self.ctl.release_held(|key| {
                        keys[n] = key;
                        n += 1;
                    });
                    for &key in &keys[..n] {
                        self.release_key(key);
                    }
                }
            }
        }
    }

    /// The queued note of voice `i` starts: pitch, loop and the first burst.
    fn start_voice(&mut self, i: usize) {
        let shared = self.shared;
        let bend = self.ctl.bend_semitones();
        self.plucks = self.plucks.wrapping_add(1);
        let seed = hash64(
            self.seed,
            u64::from(self.plucks),
            u64::from(self.voices[i].queued.map_or(0, |(k, _)| k)),
        );
        let Some((key, velocity)) = self.voices[i].queued.take() else {
            self.voices[i].starting = false;
            return;
        };
        let expr = self.ctl.note_expr(key);
        let pressure = self.ctl.pressure(key);
        let v = &mut self.voices[i];
        let fresh = !v.active || v.clear;
        let retrigger_model = v.model == shared.model && !fresh;
        if fresh || !retrigger_model {
            v.clear_resonator();
        }
        v.clear = false;
        v.fading = false;
        v.fade = 1.0;
        v.starting = false;
        v.active = true;
        v.key = key;
        v.velocity = velocity;
        v.age = 0;
        v.model = shared.model;
        v.exciter = shared.exciter;
        v.level = output_level(shared.model, shared.exciter);
        v.glide.set_immediate(expr.pitch + bend);
        v.control(&shared, expr, pressure, bend, 0, true);
        v.noise.reseed(seed);
        // A bow, a breath and the input rise from nothing; a note struck again keeps its drive.
        if !v.exciter.sustained() {
            v.drive = 0.0;
        }
        let hz = v.hz(&shared, v.glide.value());
        let period = shared.sample_rate / hz.max(1.0);
        let strike = 1.0 - shared.velocity * (1.0 - velocity);
        let level = 1.0 - shared.velocity + shared.velocity * velocity;
        let position = (shared.position + expr.slide).clamp(0.0, 1.0);
        // The comb of the position is on strings and tubes; a bar has it in its modes.
        let comb = if shared.model == Model::Bar {
            0.0
        } else {
            0.03 + 0.47 * position
        };
        match shared.exciter {
            Exciter::Pluck => {
                let cutoff =
                    1_200.0 * exp2_det(3.6 * shared.hardness) * (0.45 + 0.55 * strike * strike);
                v.pick.start(
                    &PickParams {
                        period,
                        cutoff_hz: cutoff,
                        position: comb,
                        level: 0.2 * level * pluck_scale(shared.model, shared.sample_rate),
                    },
                    seed,
                );
            }
            Exciter::Strike => {
                // From 7 ms (soft) to 0.3 ms (hard), shorter for a harder blow.
                let contact =
                    0.000_3 * exp2_det(4.5 * (1.0 - shared.hardness)) * (1.0 - 0.4 * strike);
                v.mallet.start(&StrikeParams {
                    period,
                    contact_s: contact,
                    impulse: level * strike_scale(shared.model),
                    position: comb,
                });
            }
            _ => {}
        }
    }

    /// Renders the samples `range` of the batch into `left` and `right`, `input` being the mono
    /// audio that the Input exciter reads. `quiet` gets the rest counter after each sample.
    fn render(
        &mut self,
        left: &mut [f32; BATCH],
        right: &mut [f32; BATCH],
        input: &[f32; BATCH],
        quiet: &mut [u32; BATCH],
        range: (usize, usize),
    ) {
        let shared = self.shared;
        let bend = self.ctl.bend_semitones();
        for n in range.0..range.1 {
            let tick = self.counter & (STEP - 1) == 0;
            self.counter = self.counter.wrapping_add(1);
            let (mut l, mut r) = (0.0f32, 0.0f32);
            let mut sounding = false;
            for i in 0..MAX_VOICES {
                if self.voices[i].starting && !self.voices[i].fading {
                    self.start_voice(i);
                }
                if !self.voices[i].active {
                    sounding |= self.voices[i].starting;
                    continue;
                }
                sounding = true;
                if tick {
                    let key = self.voices[i].key;
                    let expr = self.ctl.note_expr(key);
                    let pressure = self.ctl.pressure(key);
                    self.voices[i].control(&shared, expr, pressure, bend, STEP, false);
                }
                let (a, b) = self.voices[i].tick(&shared, input[n], self.fade_step);
                l += a;
                r += b;
            }
            left[n] = l;
            right[n] = r;
            self.quiet = if sounding {
                0
            } else {
                self.quiet.saturating_add(1)
            };
            quiet[n] = self.quiet;
        }
    }

    /// The conditions of `quiescent` that read the state (see there).
    fn at_rest(&self) -> bool {
        self.quiet >= self.tail
            && !self.voices.iter().any(|v| v.taken())
            && self.gain.is_settled()
            && self.gain.value().is_sign_positive()
            && self.gain.value().is_finite()
            && self.ctl.gain_settled()
    }
}

/// The gain of the bow on a bar: the friction is a loop through the modes, which have to give it
/// more than their own gain to keep going.
const BAR_BOW_GAIN: f32 = 80.0;

/// How hard the noise burst of a pluck drives each resonator.
fn pluck_scale(model: Model, sample_rate: f32) -> f32 {
    match model {
        Model::String => 1.0,
        // A bar adds up the burst sample by sample, and a burst of the same length in seconds with
        // the same spectrum has a sum that grows with the sample rate.
        Model::Bar => 0.2 * 48_000.0 / sample_rate,
        Model::Tube => 1.0,
    }
}

/// The impulse of a full-velocity strike on each resonator.
fn strike_scale(model: Model) -> f32 {
    match model {
        Model::String => 16.0,
        Model::Bar => 1.0,
        Model::Tube => 16.0,
    }
}

impl Device for PhysicalModel {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &DESCRIPTOR
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        self.sample_rate = info.sample_rate.hz() as f32;
        self.seed = info.seed;
        self.voices = (0..MAX_VOICES)
            .map(|_| Voice::new(self.sample_rate))
            .collect();
        self.body = Body::new(self.sample_rate);
        self.derive_rate();
        self.apply_all();
        self.reset();
    }

    fn reset(&mut self) {
        let sr = self.sample_rate;
        for v in &mut self.voices {
            v.reset(sr);
        }
        self.body.reset();
        self.dc = [(0.0, 0.0); 2];
        self.ctl.reset();
        self.clock = 0;
        self.plucks = 0;
        self.counter = 0;
        self.fresh = true;
        self.quiet = self.tail;
        self.rest = false;
        let g = self.gain.target();
        self.gain.set_immediate(g);
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        let i = id.0 as usize;
        if i < self.values.len() {
            self.values[i] = plain;
            self.apply(id.0);
            self.rest = false;
        }
    }

    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        if self.fresh {
            let g = self.gain.target();
            self.gain.set_immediate(g);
            self.fresh = false;
        }
        self.shared.tune = finite(ctx.time.tune_cents).clamp(-1_200.0, 1_200.0);
        // The audio the Input exciter reads: a mono input on `in_l` alone feeds both sides.
        let mut input = [0.0f32; BATCH];
        if self.shared.exciter == Exciter::Input
            || self
                .voices
                .iter()
                .any(|v| v.exciter == Exciter::Input && v.taken())
        {
            let both = ctx.is_connected(IN_R);
            let (a, b) = (*ctx.input(IN_L), *ctx.input(IN_R));
            for (n, x) in input.iter_mut().enumerate() {
                let v = if both { 0.5 * (a[n] + b[n]) } else { a[n] };
                *x = if v.is_finite() {
                    v.clamp(-4.0, 4.0)
                } else {
                    0.0
                };
            }
        }
        let events = ctx.notes_in(NOTES_IN);
        let (mut left, mut right) = ([0.0f32; BATCH], [0.0f32; BATCH]);
        let mut quiet = [0u32; BATCH];
        let mut gain = [1.0f32; BATCH];
        let mut next = 0;
        let mut start = 0;
        // Render in segments between note events so events are sample-accurate.
        while start < BATCH {
            while next < events.len() && (events[next].offset as usize).min(BATCH - 1) <= start {
                let NoteEvent { kind, .. } = events[next];
                self.handle(kind);
                next += 1;
            }
            let end = events
                .get(next)
                .map_or(BATCH, |e| (e.offset as usize).clamp(start + 1, BATCH));
            self.render(&mut left, &mut right, &input, &mut quiet, (start, end));
            self.ctl.fill_gain(&mut gain[start..end]);
            start = end;
        }
        let pole = 1.0 - std::f32::consts::TAU * DC_HZ / self.sample_rate;
        for n in 0..BATCH {
            let g = self.gain.next_value() * gain[n];
            if quiet[n] >= self.tail {
                // The last voice has gone and the body has had time to ring out: clear it, so that
                // from here the output is exactly silence (and a skipped batch is the same).
                if quiet[n] == self.tail {
                    self.body.reset();
                    self.dc = [(0.0, 0.0); 2];
                }
                left[n] = 0.0;
                right[n] = 0.0;
                continue;
            }
            // DC blocker: y = x - x1 + pole y1, per channel.
            let mut out = [left[n], right[n]];
            for (o, (x1, y1)) in out.iter_mut().zip(&mut self.dc) {
                let y = *o - *x1 + pole * *y1;
                *x1 = *o;
                *y1 = if y.abs() < 1e-20 { 0.0 } else { y };
                *o = y;
            }
            let (l, r) = self.body.process(out[0], out[1], self.body_mix);
            left[n] = soft_limit(finite(l) * g);
            right[n] = soft_limit(finite(r) * g);
        }
        *ctx.output(OUT_L) = left;
        *ctx.output(OUT_R) = right;
        self.rest = self.at_rest();
        #[cfg(test)]
        self.update_probe();
    }

    /// A voice is a source while it sounds and silent only by state. The device rests when no voice
    /// is taken or waiting to start, nothing has sounded for `TAIL_S` (the body and the DC blocker
    /// were cleared then, so the output is exactly zero), and the output gain and the volume and
    /// expression gain sit on their targets. A silent batch then changes nothing, so
    /// `idle_advance` does nothing. A param change, a reset, a note and a controller message reach
    /// the device as a batch it runs.
    fn quiescent(&self) -> bool {
        self.rest
    }
}

#[cfg(test)]
impl PhysicalModel {
    fn update_probe(&self) {
        use std::sync::atomic::Ordering;
        if let Some(probe) = &self.probe {
            for (slot, v) in probe.keys.iter().zip(&self.voices) {
                let k = if v.taken() {
                    u32::from(v.current_key()) + 1
                } else {
                    0
                };
                slot.store(k, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests;
