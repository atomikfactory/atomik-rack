//! `atomik.fm6-synth` ("Six-Op FM"): a six-operator FM synthesizer with multi-stage envelopes.
//! An original design from the textbook of phase-modulation synthesis (Chowning, 1973), built on
//! the same plan as [`crate::fm_synth`] with two more operators and a richer envelope.
//!
//! # Signal flow
//!
//! ```text
//! per voice:   op6 -> op5 -> ... -> op1   (the routing, see ALGORITHMS: operator n is only
//!              each operator = sine . 4-stage envelope . level    modulated by operators above n)
//!              carriers summed . 1/sqrt(carriers) . tremolo . key pan
//! all voices:  sum . master level (5 ms smoothing) . soft limiter . controller gain -> out L/R
//! ```
//!
//! * **Operators.** Six operators, `op1.*` to `op6.*`. Operator `n` is a sine whose phase is moved
//!   by the outputs of the operators the algorithm routes into it. An operator that modulates
//!   another is a *modulator*, one that reaches the output a *carrier*; its `level` is the volume
//!   of a carrier and the modulation depth of a modulator (full level is
//!   [`fm::MAX_INDEX_RAD`] = 8 radians at an index of 1). The phase accumulators are `f64` and
//!   wrap. An operator whose level or envelope is exactly zero at a sample is not evaluated (its
//!   phase still advances).
//! * **Frequency.** In ratio mode an operator runs at the played pitch times `coarse + fine`
//!   (coarse step 0 is the ratio 0.5), plus `detune` in cents; in fixed mode (`fixed` on) at
//!   `10^((coarse + fine) / 8)` Hz whatever the key ([`fm::op_frequency`]).
//! * **Envelope.** Each operator has a four-stage envelope: four levels `l1..l4` and four times
//!   `t1..t4`. A note starts at level 4, rises to level 1 in time 1, moves to level 2 in time 2
//!   and to level 3 in time 3, and waits there while the key is held; the release moves to
//!   level 4 in time 4, and the voice ends when its carriers get there. A time is how long a
//!   stage takes to cover the whole level range (a smaller move takes proportionally less), and
//!   the gain is the level squared, so equal steps of the level sound like even steps of loudness.
//!   Setting level 4 to 0 gives the familiar attack, decay, sustain and release; levels 1 to 3
//!   shape a swell, a dip and a second rise. A key struck again continues from the level the
//!   envelope has reached.
//! * **Keyboard and velocity.** `velocity` is how much the key velocity scales the operator's
//!   level (0 none, 1 from silence up to full): on a modulator, a brighter tone for a harder hit.
//!   `key_scale` lowers the level on one side of the middle C (key 60): positive above, negative
//!   below, by 0.4 dB per semitone at full scale. `rate_scale` speeds the envelope up on the keys
//!   above middle C and slows it down below, up to a factor of two per octave at full scale.
//! * **Algorithms.** `algorithm` picks one of twelve routings ([`ALGORITHMS`]); the carriers are
//!   summed with the gain `1/sqrt(carriers)`. `feedback` feeds the average of the last two
//!   outputs of operator 6 back into its own phase, up to [`fm::MAX_FEEDBACK_RAD`] radians.
//! * **Modulation index.** `index` scales every modulator at once; the mod wheel (CC 1,
//!   `wheel.to_index`), the LFO (`lfo.to_index`) and the index CV (`cv.index_amount`) add to it.
//!   The total is clamped to `0..=3`.
//! * **Per-note expression:** a note's tuning adds its semitones to that voice's pitch, its slide
//!   adds up to [`EXPR_SLIDE_INDEX`] to the modulation index and its pressure raises that voice's
//!   gain by up to 6 dB.
//! * **Aliasing.** Every control step (16 samples) each modulator's depth is scaled so that its
//!   highest partial stays under 0.4 of the sample rate, and ramped to it: a bright patch plays
//!   duller on a high key instead of aliasing, continuously in the pitch. Operator frequencies
//!   are held under 0.45 of the sample rate.
//! * **Pitch.** `pitch.env_amount` semitones decay to nothing with `pitch.env_decay` ms after each
//!   note start; the LFO moves the pitch by `lfo.to_pitch` semitones; pitch bend moves it by up to
//!   `bend.range` semitones. The fixed-frequency operators ignore all of them.
//! * **LFO.** One global LFO (`lfo.*`: wave, rate; targets pitch, amplitude and index), written to
//!   `lfo_cv_out` every sample.
//! * **Play.** `play.mode`: `poly` (up to `voices`, default 8, at most 16: a note that finds no
//!   free voice steals the oldest, which fades out over 2 ms), `mono` (one voice; every key
//!   retriggers the envelopes and returns to the key still held when one is released) and
//!   `legato` (as mono, but a key played while another is held changes the pitch only).
//!   `play.glide` is the time in ms a pitch takes to cover most of the way to the new key in the
//!   mono modes.
//! * **Sounds.** The device has one sound, the init patch (its defaults): a two-operator stack.
//! * **Realtime.** Nothing allocates, locks or blocks in `process`, `reset` and `set_param`.
//!   Deterministic: no randomness but the LFO's sample and hold, seeded by the patch seed. Every
//!   output is bounded by 4 (the poly synth's soft limiter).

use atomik_core::{BATCH, NoteKind, ParamDescriptor, ParamId, Taper, Unit};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, Direction, PrepareInfo, ProcessContext,
    SocketDescriptor, SocketId, SocketKind,
};
use atomik_dsp::fm::{self, MAX_FEEDBACK_RAD, MAX_INDEX_RAD};
use atomik_dsp::{
    Lfo, LfoShape, Smoother, balance_gains, exp2_det, flush_denormal, note_to_hz, sin_cycles,
};

use crate::controller_state::{
    ControllerState, DEFAULT_BEND_RANGE, Effect, KeyExpression, MAX_BEND_RANGE,
};
use crate::cv_in::{clean, db_gain};
use crate::poly_synth::soft_limit;

/// Number of operators.
pub const OPERATORS: usize = 6;
/// Number of algorithms.
pub const ALGORITHM_COUNT: usize = 12;
/// Number of preallocated voices.
pub const MAX_VOICES: usize = 16;
/// The params of one operator (`op1.*`).
pub const OP_FIELDS: usize = 16;
/// Stages of an envelope.
pub const STAGES: usize = 4;
/// The operator the feedback loop is on (operator 6, index 5) in every routing.
pub const FEEDBACK_OP: usize = OPERATORS - 1;

/// One operator routing: which operators modulate which, and which reach the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Algorithm {
    /// Name shown in the algorithm selector (operators counted from 1; `>` is "modulates").
    pub name: &'static str,
    /// For each operator, the bit mask of the operators that modulate it. Only operators of a
    /// higher index modulate an operator, so the operators evaluate from the last to the first.
    pub mods: [u8; OPERATORS],
    /// Bit mask of the carriers.
    pub carriers: u8,
}

impl Algorithm {
    /// Whether operator `op` reaches the output.
    pub fn is_carrier(&self, op: usize) -> bool {
        self.carriers >> op & 1 == 1
    }

    /// How many operators reach the output.
    pub fn carrier_count(&self) -> usize {
        self.carriers.count_ones() as usize
    }

    /// The gain of the carrier sum: `1/sqrt(carriers)`.
    pub fn carrier_gain(&self) -> f32 {
        1.0 / (self.carrier_count() as f32).sqrt()
    }
}

const fn bit(op: usize) -> u8 {
    1 << op
}

/// The twelve routings.
pub const ALGORITHMS: [Algorithm; ALGORITHM_COUNT] = [
    Algorithm {
        name: "6>5>4>3>2>1",
        mods: [bit(1), bit(2), bit(3), bit(4), bit(5), 0],
        carriers: bit(0),
    },
    Algorithm {
        name: "3>2>1 + 6>5>4",
        mods: [bit(1), bit(2), 0, bit(4), bit(5), 0],
        carriers: bit(0) | bit(3),
    },
    Algorithm {
        name: "2>1 + 4>3 + 6>5",
        mods: [bit(1), 0, bit(3), 0, bit(5), 0],
        carriers: bit(0) | bit(2) | bit(4),
    },
    Algorithm {
        name: "six carriers",
        mods: [0; OPERATORS],
        carriers: 0b11_1111,
    },
    Algorithm {
        name: "6>1+2+3+4+5",
        mods: [bit(5), bit(5), bit(5), bit(5), bit(5), 0],
        carriers: 0b01_1111,
    },
    Algorithm {
        name: "6>5>4>1+2+3",
        mods: [bit(3), bit(3), bit(3), bit(4), bit(5), 0],
        carriers: bit(0) | bit(1) | bit(2),
    },
    Algorithm {
        name: "2+3+4>1, 5>2, 6>3",
        mods: [bit(1) | bit(2) | bit(3), bit(4), bit(5), 0, 0, 0],
        carriers: bit(0),
    },
    Algorithm {
        name: "3>1+2, 4+5+6>3",
        mods: [bit(2), bit(2), bit(3) | bit(4) | bit(5), 0, 0, 0],
        carriers: bit(0) | bit(1),
    },
    Algorithm {
        name: "2>1 + 6>5>4>3",
        mods: [bit(1), 0, bit(3), bit(4), bit(5), 0],
        carriers: bit(0) | bit(2),
    },
    Algorithm {
        name: "4+5+6>3>2>1",
        mods: [bit(1), bit(2), bit(3) | bit(4) | bit(5), 0, 0, 0],
        carriers: bit(0),
    },
    Algorithm {
        name: "3+4>1 + 5+6>2",
        mods: [bit(2) | bit(3), bit(4) | bit(5), 0, 0, 0, 0],
        carriers: bit(0) | bit(1),
    },
    Algorithm {
        name: "5>1+2, 6>3+4",
        mods: [bit(4), bit(4), bit(5), bit(5), 0, 0],
        carriers: bit(0) | bit(1) | bit(2) | bit(3),
    },
];

/// The algorithm names, in order.
pub const ALGORITHM_NAMES: [&str; ALGORITHM_COUNT] = {
    let mut names = [""; ALGORITHM_COUNT];
    let mut i = 0;
    while i < ALGORITHM_COUNT {
        names[i] = ALGORITHMS[i].name;
        i += 1;
    }
    names
};

/// The algorithm of choice `index` (the last one for an index out of range).
pub fn algorithm(index: usize) -> &'static Algorithm {
    &ALGORITHMS[index.min(ALGORITHM_COUNT - 1)]
}

const fn param(
    id: u32,
    key: &'static str,
    name: &'static str,
    range: (f32, f32, f32),
    taper: Taper,
    unit: Unit,
    discrete: bool,
) -> ParamDescriptor {
    ParamDescriptor {
        id: ParamId(id),
        key,
        name,
        min: range.0,
        max: range.1,
        default: range.2,
        taper,
        unit,
        discrete,
    }
}

use Taper::{Decibel as Db, Exponential as Exp, Linear as Lin};

const ALGORITHM_UNIT: Unit = Unit::Choice(&ALGORITHM_NAMES);
const LFO_WAVES: Unit = Unit::Choice(&["sine", "triangle", "saw", "square", "sample&hold"]);
const PLAY_MODES: Unit = Unit::Choice(&["poly", "mono", "legato"]);
/// Range of an envelope time in ms.
const TIME_MS: (f32, f32) = (0.5, 10_000.0);

// The global params come first, then the six operators, then the rest.
const P_ALGORITHM: u32 = 0;
const P_FEEDBACK: u32 = 1;
const P_INDEX: u32 = 2;
const OP_BASE: u32 = 3;
const P_PITCH_ENV: u32 = OP_BASE + (OPERATORS * OP_FIELDS) as u32;
const P_PITCH_DECAY: u32 = P_PITCH_ENV + 1;
const P_LFO_WAVE: u32 = P_PITCH_ENV + 2;
const P_LFO_RATE: u32 = P_PITCH_ENV + 3;
const P_LFO_PITCH: u32 = P_PITCH_ENV + 4;
const P_LFO_AMP: u32 = P_PITCH_ENV + 5;
const P_LFO_INDEX: u32 = P_PITCH_ENV + 6;
const P_WHEEL_INDEX: u32 = P_PITCH_ENV + 7;
const P_MODE: u32 = P_PITCH_ENV + 8;
const P_GLIDE: u32 = P_PITCH_ENV + 9;
const P_VOICES: u32 = P_PITCH_ENV + 10;
const P_SPREAD: u32 = P_PITCH_ENV + 11;
const P_MASTER: u32 = P_PITCH_ENV + 12;
const P_CV_PITCH: u32 = P_PITCH_ENV + 13;
const P_CV_INDEX: u32 = P_PITCH_ENV + 14;
const P_CV_LEVEL: u32 = P_PITCH_ENV + 15;
const P_CV_PAN: u32 = P_PITCH_ENV + 16;
const P_BEND_RANGE: u32 = P_PITCH_ENV + 17;
/// The six on/off switches of the operators (`op1.on` ...), after the others so that the ids of
/// the older params keep their places.
const P_OP_ON: u32 = P_BEND_RANGE + 1;
const PARAM_COUNT: usize = P_OP_ON as usize + OPERATORS;

/// The fields of an operator, in param order.
const F_FIXED: usize = 0;
const F_COARSE: usize = 1;
const F_FINE: usize = 2;
const F_DETUNE: usize = 3;
const F_LEVEL: usize = 4;
const F_VELOCITY: usize = 5;
const F_KEY_SCALE: usize = 6;
const F_RATE_SCALE: usize = 7;
/// The four envelope levels, then the four envelope times.
const F_LEVEL_1: usize = 8;
const F_TIME_1: usize = 12;

/// The keys of an operator's params: `$p` is `"op1"` and so on.
macro_rules! op_keys {
    ($p:literal) => {
        [
            concat!($p, ".fixed"),
            concat!($p, ".coarse"),
            concat!($p, ".fine"),
            concat!($p, ".detune"),
            concat!($p, ".level"),
            concat!($p, ".velocity"),
            concat!($p, ".key_scale"),
            concat!($p, ".rate_scale"),
            concat!($p, ".l1"),
            concat!($p, ".l2"),
            concat!($p, ".l3"),
            concat!($p, ".l4"),
            concat!($p, ".t1"),
            concat!($p, ".t2"),
            concat!($p, ".t3"),
            concat!($p, ".t4"),
        ]
    };
}

/// The names of an operator's params: `$n` is `"Op 1"` and so on.
macro_rules! op_names {
    ($n:literal) => {
        [
            concat!($n, " fixed frequency"),
            concat!($n, " coarse"),
            concat!($n, " fine"),
            concat!($n, " detune"),
            concat!($n, " level"),
            concat!($n, " velocity"),
            concat!($n, " key scaling"),
            concat!($n, " rate scaling"),
            concat!($n, " env level 1"),
            concat!($n, " env level 2"),
            concat!($n, " env level 3"),
            concat!($n, " env level 4"),
            concat!($n, " env time 1"),
            concat!($n, " env time 2"),
            concat!($n, " env time 3"),
            concat!($n, " env time 4"),
        ]
    };
}

const OP_ON_KEYS: [&str; OPERATORS] = ["op1.on", "op2.on", "op3.on", "op4.on", "op5.on", "op6.on"];
const OP_ON_NAMES: [&str; OPERATORS] = [
    "Op 1 on", "Op 2 on", "Op 3 on", "Op 4 on", "Op 5 on", "Op 6 on",
];

const OP_KEYS: [[&str; OP_FIELDS]; OPERATORS] = [
    op_keys!("op1"),
    op_keys!("op2"),
    op_keys!("op3"),
    op_keys!("op4"),
    op_keys!("op5"),
    op_keys!("op6"),
];
const OP_NAMES: [[&str; OP_FIELDS]; OPERATORS] = [
    op_names!("Op 1"),
    op_names!("Op 2"),
    op_names!("Op 3"),
    op_names!("Op 4"),
    op_names!("Op 5"),
    op_names!("Op 6"),
];

/// The init patch: a two-operator stack, operator 2 modulating operator 1.
const INIT_LEVEL: [f32; OPERATORS] = [0.8, 0.3, 0.0, 0.0, 0.0, 0.0];
const INIT_COARSE: [f32; OPERATORS] = [1.0, 2.0, 1.0, 1.0, 1.0, 1.0];
const INIT_VELOCITY: [f32; OPERATORS] = [0.4, 0.6, 0.0, 0.0, 0.0, 0.0];
/// The init envelope: a quick rise, a slide down to a held level, a release to silence.
const INIT_ENV_LEVEL: [f32; STAGES] = [1.0, 0.85, 0.7, 0.0];
const INIT_ENV_TIME: [f32; STAGES] = [3.0, 350.0, 600.0, 300.0];

/// The descriptor of field `f` of operator `op`.
const fn op_param(op: usize, f: usize) -> ParamDescriptor {
    let id = OP_BASE + (op * OP_FIELDS + f) as u32;
    let (key, name) = (OP_KEYS[op][f], OP_NAMES[op][f]);
    match f {
        F_FIXED => param(id, key, name, (0.0, 1.0, 0.0), Lin, Unit::Toggle, true),
        F_COARSE => param(
            id,
            key,
            name,
            (0.0, (fm::COARSE_STEPS - 1) as f32, INIT_COARSE[op]),
            Lin,
            Unit::None,
            true,
        ),
        F_FINE => param(id, key, name, (0.0, 0.99, 0.0), Lin, Unit::None, false),
        F_DETUNE => param(id, key, name, (-50.0, 50.0, 0.0), Lin, Unit::Cents, false),
        F_LEVEL => param(
            id,
            key,
            name,
            (0.0, 1.0, INIT_LEVEL[op]),
            Lin,
            Unit::Percent,
            false,
        ),
        F_VELOCITY => param(
            id,
            key,
            name,
            (0.0, 1.0, INIT_VELOCITY[op]),
            Lin,
            Unit::Percent,
            false,
        ),
        F_KEY_SCALE => param(id, key, name, (-1.0, 1.0, 0.0), Lin, Unit::None, false),
        F_RATE_SCALE => param(id, key, name, (0.0, 1.0, 0.0), Lin, Unit::Percent, false),
        F_LEVEL_1..F_TIME_1 => param(
            id,
            key,
            name,
            (0.0, 1.0, INIT_ENV_LEVEL[f - F_LEVEL_1]),
            Lin,
            Unit::Percent,
            false,
        ),
        _ => param(
            id,
            key,
            name,
            (TIME_MS.0, TIME_MS.1, INIT_ENV_TIME[f - F_TIME_1]),
            Exp,
            Unit::Ms,
            false,
        ),
    }
}

const fn build_params() -> [ParamDescriptor; PARAM_COUNT] {
    let mut out = [param(0, "", "", (0.0, 1.0, 0.0), Lin, Unit::None, false); PARAM_COUNT];
    out[0] = param(
        P_ALGORITHM,
        "algorithm",
        "Algorithm",
        (0.0, (ALGORITHM_COUNT - 1) as f32, 0.0),
        Lin,
        ALGORITHM_UNIT,
        true,
    );
    out[1] = param(
        P_FEEDBACK,
        "feedback",
        "Feedback",
        (0.0, 1.0, 0.0),
        Lin,
        Unit::Percent,
        false,
    );
    out[2] = param(
        P_INDEX,
        "index",
        "Modulation index",
        (0.0, 2.0, 1.0),
        Lin,
        Unit::None,
        false,
    );
    let mut op = 0;
    while op < OPERATORS {
        let mut f = 0;
        while f < OP_FIELDS {
            out[OP_BASE as usize + op * OP_FIELDS + f] = op_param(op, f);
            f += 1;
        }
        op += 1;
    }
    let rest = [
        param(
            P_PITCH_ENV,
            "pitch.env_amount",
            "Pitch envelope",
            (-48.0, 48.0, 0.0),
            Lin,
            Unit::Semitones,
            false,
        ),
        param(
            P_PITCH_DECAY,
            "pitch.env_decay",
            "Pitch envelope decay",
            (1.0, 5_000.0, 80.0),
            Exp,
            Unit::Ms,
            false,
        ),
        param(
            P_LFO_WAVE,
            "lfo.wave",
            "LFO wave",
            (0.0, 4.0, 0.0),
            Lin,
            LFO_WAVES,
            true,
        ),
        param(
            P_LFO_RATE,
            "lfo.rate",
            "LFO rate",
            (0.05, 30.0, 5.0),
            Exp,
            Unit::Hz,
            false,
        ),
        param(
            P_LFO_PITCH,
            "lfo.to_pitch",
            "LFO to pitch",
            (0.0, 12.0, 0.0),
            Lin,
            Unit::Semitones,
            false,
        ),
        param(
            P_LFO_AMP,
            "lfo.to_amp",
            "LFO to amplitude",
            (0.0, 1.0, 0.0),
            Lin,
            Unit::Percent,
            false,
        ),
        param(
            P_LFO_INDEX,
            "lfo.to_index",
            "LFO to index",
            (0.0, 1.0, 0.0),
            Lin,
            Unit::None,
            false,
        ),
        param(
            P_WHEEL_INDEX,
            "wheel.to_index",
            "Mod wheel to index",
            (0.0, 2.0, 0.5),
            Lin,
            Unit::None,
            false,
        ),
        param(
            P_MODE,
            "play.mode",
            "Play mode",
            (0.0, 2.0, 0.0),
            Lin,
            PLAY_MODES,
            true,
        ),
        param(
            P_GLIDE,
            "play.glide",
            "Glide",
            (0.0, 2_000.0, 0.0),
            Lin,
            Unit::Ms,
            false,
        ),
        param(
            P_VOICES,
            "voices",
            "Voices",
            (1.0, MAX_VOICES as f32, 8.0),
            Lin,
            Unit::None,
            true,
        ),
        param(
            P_SPREAD,
            "spread",
            "Stereo spread",
            (0.0, 1.0, 0.0),
            Lin,
            Unit::Percent,
            false,
        ),
        param(
            P_MASTER,
            "master.level",
            "Master level",
            (-60.0, 6.0, -6.0),
            Db,
            Unit::Db,
            false,
        ),
        param(
            P_CV_PITCH,
            "pitch_cv_trim",
            "Pitch CV trim",
            (-1.0, 1.0, 1.0),
            Lin,
            Unit::None,
            false,
        ),
        param(
            P_CV_INDEX,
            "cv.index_amount",
            "CV to index",
            (-2.0, 2.0, 1.0),
            Lin,
            Unit::None,
            false,
        ),
        param(
            P_CV_LEVEL,
            "master.level_cv_trim",
            "Level CV trim",
            (-1.0, 1.0, 1.0),
            Lin,
            Unit::None,
            false,
        ),
        param(
            P_CV_PAN,
            "pan_cv_trim",
            "Pan CV trim",
            (-1.0, 1.0, 1.0),
            Lin,
            Unit::None,
            false,
        ),
        param(
            P_BEND_RANGE,
            "bend.range",
            "Bend range",
            (0.0, MAX_BEND_RANGE, DEFAULT_BEND_RANGE),
            Lin,
            Unit::Semitones,
            false,
        ),
    ];
    let mut i = 0;
    while i < rest.len() {
        out[P_PITCH_ENV as usize + i] = rest[i];
        i += 1;
    }
    let mut op = 0;
    while op < OPERATORS {
        out[P_OP_ON as usize + op] = param(
            P_OP_ON + op as u32,
            OP_ON_KEYS[op],
            OP_ON_NAMES[op],
            (0.0, 1.0, 1.0),
            Lin,
            Unit::Toggle,
            true,
        );
        op += 1;
    }
    out
}

static PARAMS: [ParamDescriptor; PARAM_COUNT] = build_params();

const NOTES_IN: SocketId = SocketId(0);
const PITCH_CV_IN: SocketId = SocketId(1);
const INDEX_CV_IN: SocketId = SocketId(2);
const LEVEL_CV_IN: SocketId = SocketId(3);
const PAN_CV_IN: SocketId = SocketId(4);
const OUT_L: SocketId = SocketId(5);
const OUT_R: SocketId = SocketId(6);
const LFO_CV_OUT: SocketId = SocketId(7);

const fn socket(
    id: SocketId,
    key: &'static str,
    name: &'static str,
    kind: SocketKind,
    direction: Direction,
) -> SocketDescriptor {
    SocketDescriptor {
        id,
        key,
        name,
        kind,
        direction,
    }
}

static SOCKETS: [SocketDescriptor; 8] = [
    socket(
        NOTES_IN,
        "notes_in",
        "Notes in",
        SocketKind::Notes,
        Direction::Input,
    ),
    socket(
        PITCH_CV_IN,
        "pitch_cv_in",
        "Pitch CV",
        SocketKind::Cv,
        Direction::Input,
    ),
    socket(
        INDEX_CV_IN,
        "index_cv_in",
        "Index CV",
        SocketKind::Cv,
        Direction::Input,
    ),
    socket(
        LEVEL_CV_IN,
        "level_cv_in",
        "Level CV",
        SocketKind::Cv,
        Direction::Input,
    ),
    socket(
        PAN_CV_IN,
        "pan_cv_in",
        "Pan CV",
        SocketKind::Cv,
        Direction::Input,
    ),
    socket(
        OUT_L,
        "out_l",
        "Out L",
        SocketKind::Audio,
        Direction::Output,
    ),
    socket(
        OUT_R,
        "out_r",
        "Out R",
        SocketKind::Audio,
        Direction::Output,
    ),
    socket(
        LFO_CV_OUT,
        "lfo_cv_out",
        "LFO CV",
        SocketKind::Cv,
        Direction::Output,
    ),
];

/// Static description of the six-operator FM synth.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    stages: &[],
    type_id: "atomik.fm6-synth",
    name: "Six-Op FM",
    kind: DeviceKind::Instrument,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// The id of field `field` of operator `op` (0-based) among the params.
pub const fn op_param_id(op: usize, field: usize) -> u32 {
    OP_BASE + (op * OP_FIELDS + field) as u32
}

/// Factory registering [`Fm6Synth`].
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: &DESCRIPTOR,
        create: || Box::new(Fm6Synth::new()),
    }
}

/// Samples between control-rate updates (pitch, indices, levels) of a voice.
const CONTROL_INTERVAL: u32 = 16;
/// Fixed range of the pitch CV in semitones (times `pitch_cv_trim`).
const CV_PITCH_RANGE: f32 = 24.0;
/// Fixed range of the level CV in dB (times `master.level_cv_trim`).
const CV_LEVEL_RANGE_DB: f32 = 24.0;
/// Per-voice output gain before the master stage.
const VOICE_GAIN: f32 = 0.5;
/// Master gain smoothing time.
const MASTER_SMOOTH_MS: f32 = 5.0;
/// The steal fade in ms.
const STEAL_FADE_MS: f32 = 2.0;
/// Highest operator frequency as a fraction of the sample rate.
const MAX_FREQ_RATIO: f32 = 0.45;
/// The highest partial the limiter allows, as a fraction of the sample rate.
const BANDWIDTH_RATIO: f32 = 0.4;
/// Key scaling in dB per semitone at full scale.
const KEY_SCALE_DB: f32 = 0.4;
/// The most the modulation index can be (the sum of `index` and its modulations).
const MAX_TOTAL_INDEX: f32 = 3.0;
/// Modulation index a note's full slide (per-note timbre) adds.
pub const EXPR_SLIDE_INDEX: f32 = 1.0;
/// How far the keys pan at full `spread`: middle C is centre, this many semitones away is the edge.
const PAN_SPAN: f32 = 36.0;
/// `-20 dB` per decade in a `2^x` exponent: `x = db * DB_TO_LOG2`.
const DB_TO_LOG2: f32 = std::f32::consts::LOG2_10 / 20.0;
/// One cycle in radians, to turn radians of phase deviation into cycles.
const RAD_TO_CYCLES: f32 = 1.0 / std::f32::consts::TAU;
/// The most the envelope speed changes with the key (a factor each way).
const RATE_SCALE_LIMIT: f32 = 16.0;

/// How the voices are played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlayMode {
    Poly,
    Mono,
    Legato,
}

/// Plain values of one operator.
#[derive(Debug, Clone, Copy)]
struct OpValues {
    /// The operator is switched on (an off operator has the level 0).
    on: bool,
    fixed: bool,
    coarse: f32,
    fine: f32,
    /// `2^(detune / 1200)`.
    detune: f32,
    level: f32,
    velocity: f32,
    key_scale: f32,
    rate_scale: f32,
    /// The four envelope levels.
    lv: [f32; STAGES],
    /// The level step per sample of each envelope stage (a whole range in the stage's time).
    inc: [f32; STAGES],
}

/// Shared (per-device) synthesis parameters, as plain values.
#[derive(Debug, Clone, Copy)]
struct Shared {
    sample_rate: f32,
    /// The highest partial the index limiter allows, in Hz.
    bandwidth: f32,
    /// Per-sample step of the steal fade.
    fade_step: f32,
    algorithm: &'static Algorithm,
    feedback: f32,
    index: f32,
    ops: [OpValues; OPERATORS],
    pitch_env: f32,
    /// Decay factor of the pitch envelope per control step.
    pitch_env_coef: f32,
    lfo_to_pitch: f32,
    lfo_to_amp: f32,
    lfo_to_index: f32,
    wheel_to_index: f32,
    mode: PlayMode,
    /// Share of the way to the new pitch covered per control step (1 is no glide).
    glide_coef: f32,
    spread: f32,
    /// Pitch bend in semitones.
    bend: f32,
    /// The master tune in cents for this batch.
    tune_cents: f32,
    /// Mod wheel (CC 1), `0..=1`.
    wheel: f32,
    cv_pitch_amount: f32,
    cv_index_amount: f32,
}

/// Control-rate modulation values read by a voice.
#[derive(Debug, Clone, Copy)]
struct Ctl {
    lfo: f32,
    pitch: f32,
    index: f32,
}

/// Per-sample modulation sources of one render segment.
struct Mods<'a> {
    lfo: &'a [f32],
    pitch: &'a [f32],
    index: &'a [f32],
}

/// A value that ramps linearly to its target over one control step.
#[derive(Debug, Clone, Copy)]
struct Ramp {
    v: f32,
    target: f32,
    step: f32,
}

impl Ramp {
    const fn new(v: f32) -> Self {
        Self {
            v,
            target: v,
            step: 0.0,
        }
    }

    /// Aims at `target`: from the previous target (no drift), or at once when `snap`.
    fn aim(&mut self, target: f32, snap: bool) {
        self.v = if snap { target } else { self.target };
        self.target = target;
        self.step = (target - self.v) / CONTROL_INTERVAL as f32;
    }

    #[inline]
    fn next(&mut self) -> f32 {
        let v = self.v;
        self.v += self.step;
        v
    }
}

/// Where an operator's envelope is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Not started: silent.
    Idle,
    /// Moving to level 1.
    First,
    /// Moving to level 2.
    Second,
    /// Moving to level 3, and holding it while the key is down.
    Third,
    /// Moving to level 4 after the key is let go.
    Release,
    /// Arrived at level 4 and holding it: the stage no longer keeps a voice alive.
    Done,
}

/// The four-stage envelope of one operator.
#[derive(Debug, Clone, Copy)]
struct Env {
    stage: Stage,
    /// The level `0..=1`; the gain is its square.
    l: f32,
}

impl Env {
    const fn new() -> Self {
        Self {
            stage: Stage::Idle,
            l: 0.0,
        }
    }

    /// Whether the envelope is still moving (or holding for a key).
    fn running(&self) -> bool {
        !matches!(self.stage, Stage::Idle | Stage::Done)
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    /// Starts the first stage, from level 4 when `fresh` or from where it stands.
    fn gate_on(&mut self, fresh: bool, level4: f32) {
        if fresh {
            self.l = level4;
        }
        self.stage = Stage::First;
    }

    fn gate_off(&mut self) {
        if matches!(self.stage, Stage::First | Stage::Second | Stage::Third) {
            self.stage = Stage::Release;
        }
    }

    /// One sample: the gain. `mult` speeds the stages up (key rate scaling).
    #[inline]
    fn next(&mut self, lv: &[f32; STAGES], inc: &[f32; STAGES], mult: f32) -> f32 {
        let (target, rate, after) = match self.stage {
            Stage::Idle => return 0.0,
            Stage::Done => return self.l * self.l,
            Stage::First => (lv[0], inc[0], Stage::Second),
            Stage::Second => (lv[1], inc[1], Stage::Third),
            Stage::Third => (lv[2], inc[2], Stage::Third),
            Stage::Release => (lv[3], inc[3], Stage::Done),
        };
        let step = rate * mult;
        let reached = if self.l < target {
            let next = self.l + step;
            let done = next >= target;
            self.l = if done { target } else { next };
            done
        } else if self.l > target {
            let next = self.l - step;
            let done = next <= target;
            self.l = if done { target } else { next };
            done
        } else {
            true
        };
        if reached {
            self.stage = after;
        }
        self.l * self.l
    }
}

/// One preallocated voice.
#[derive(Debug, Clone)]
struct Voice {
    key: u8,
    order: u64,
    pending: Option<(u8, f32)>,
    velocity: f32,
    /// The pitch in semitones (a MIDI key) now, and the one it glides to.
    pitch: f32,
    target: f32,
    /// The pitch envelope's current offset in semitones.
    pitch_env: f32,
    /// The key is held (the envelopes were gated on and not yet released).
    gated: bool,
    /// The steal fade runs: the voice no longer counts as playing its key.
    fading: bool,
    /// The steal fade's gain.
    fade: f32,
    phase: [f64; OPERATORS],
    step: [f64; OPERATORS],
    /// The last two outputs of the feedback operator.
    fb: [f32; 2],
    env: [Env; OPERATORS],
    /// How much faster than written each operator's envelope runs for this key.
    rate_mult: [f32; OPERATORS],
    level: [Ramp; OPERATORS],
    /// The phase deviation in cycles per unit of each operator's output, when it modulates.
    mscale: [Ramp; OPERATORS],
    fbscale: Ramp,
    trem: Ramp,
    pan: (f32, f32),
    countdown: u32,
    snap: bool,
    /// The per-note expression of the voice's key, set per render segment.
    expr: KeyExpression,
}

impl Voice {
    fn new() -> Self {
        Self {
            key: 0,
            order: 0,
            pending: None,
            velocity: 0.0,
            pitch: 0.0,
            target: 0.0,
            pitch_env: 0.0,
            gated: false,
            fading: false,
            fade: 1.0,
            phase: [0.0; OPERATORS],
            step: [0.0; OPERATORS],
            fb: [0.0; 2],
            env: [Env::new(); OPERATORS],
            rate_mult: [1.0; OPERATORS],
            level: [Ramp::new(0.0); OPERATORS],
            mscale: [Ramp::new(0.0); OPERATORS],
            fbscale: Ramp::new(0.0),
            trem: Ramp::new(1.0),
            pan: (1.0, 1.0),
            countdown: 0,
            snap: true,
            expr: KeyExpression::default(),
        }
    }

    /// Whether the voice still sounds: a carrier's envelope is running, or the steal fade is.
    fn is_active(&self, alg: &Algorithm) -> bool {
        if self.fading {
            return self.fade > 0.0;
        }
        (0..OPERATORS).any(|op| alg.is_carrier(op) && self.env[op].running())
    }

    /// The key this voice is playing (or will play after its steal fade), if any.
    fn sounding_key(&self, alg: &Algorithm) -> Option<u8> {
        if let Some((k, _)) = self.pending {
            Some(k)
        } else if self.is_active(alg) && !self.fading {
            Some(self.key)
        } else {
            None
        }
    }

    /// The envelope speed of each operator for `key`.
    fn set_rate_mult(&mut self, key: f32, p: &Shared) {
        for (m, o) in self.rate_mult.iter_mut().zip(&p.ops) {
            *m = if o.rate_scale == 0.0 {
                1.0
            } else {
                exp2_det((key - 60.0) * (1.0 / 12.0) * o.rate_scale)
                    .clamp(1.0 / RATE_SCALE_LIMIT, RATE_SCALE_LIMIT)
            };
        }
    }

    /// Starts a note from silence (fresh phases and envelopes). `from` is the pitch to glide
    /// from, when there is one.
    fn start(&mut self, key: u8, velocity: f32, from: Option<f32>, p: &Shared) {
        self.key = key;
        self.pending = None;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.target = f32::from(key);
        self.pitch = from.unwrap_or(self.target);
        self.pitch_env = p.pitch_env;
        self.phase = std::array::from_fn(|op| ((op + 3) as f64 * 0.381_966_011_250_105_1).fract());
        self.fb = [0.0; 2];
        self.fade = 1.0;
        self.fading = false;
        self.set_rate_mult(f32::from(key), p);
        for (e, o) in self.env.iter_mut().zip(&p.ops) {
            e.gate_on(true, o.lv[3]);
        }
        self.gated = true;
        self.countdown = 0;
        self.snap = true;
    }

    /// Same-key retrigger: the envelopes restart from their current levels.
    fn retrigger(&mut self, key: u8, velocity: f32, p: &Shared) {
        self.key = key;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.target = f32::from(key);
        self.pitch_env = p.pitch_env;
        self.set_rate_mult(f32::from(key), p);
        for (e, o) in self.env.iter_mut().zip(&p.ops) {
            e.gate_on(false, o.lv[3]);
        }
        self.gated = true;
        self.fading = false;
        self.fade = 1.0;
    }

    fn release(&mut self) {
        self.pending = None;
        self.gated = false;
        for e in &mut self.env {
            e.gate_off();
        }
    }

    /// The steal fade: the voice falls to nothing over 2 ms.
    fn steal(&mut self) {
        self.gated = false;
        // A voice that is not sounding has nothing to fade (and stays free).
        if !self.fading && self.env.iter().any(Env::running) {
            self.fading = true;
            self.fade = 1.0;
        }
    }

    /// The fade has run out: the voice is silent and free.
    fn finish_fade(&mut self) {
        self.fading = false;
        self.fade = 1.0;
        self.gated = false;
        self.env.iter_mut().for_each(Env::reset);
        self.fb = [0.0; 2];
    }

    /// The gain of a key's level scaling.
    fn key_scale_gain(scale: f32, key: f32) -> f32 {
        if scale == 0.0 && key.is_finite() {
            return 1.0;
        }
        let d = key - 60.0;
        let steps = if scale >= 0.0 {
            d.max(0.0)
        } else {
            (-d).max(0.0)
        };
        exp2_det(-scale.abs() * KEY_SCALE_DB * steps * DB_TO_LOG2)
    }

    /// Control-rate update: pitch, operator frequencies, levels, indices and feedback.
    fn control(&mut self, c: Ctl, p: &Shared) {
        let snap = self.snap;
        self.pitch += (self.target - self.pitch) * p.glide_coef;
        self.pitch_env *= p.pitch_env_coef;
        let semis = self.pitch
            + p.bend
            + self.expr.pitch
            + self.pitch_env
            + c.lfo * p.lfo_to_pitch
            + p.cv_pitch_amount * clean(c.pitch);
        let max_hz = MAX_FREQ_RATIO * p.sample_rate;
        let key_hz = note_to_hz(semis, p.tune_cents).min(max_hz);
        let mut freq = [0.0f32; OPERATORS];
        let mut level = [0.0f32; OPERATORS];
        for (op, v) in p.ops.iter().enumerate() {
            let hz = fm::op_frequency(v.fixed, v.coarse, v.fine, key_hz) * v.detune;
            freq[op] = hz.min(max_hz);
            self.step[op] = f64::from(freq[op] / p.sample_rate);
            let vel = 1.0 - v.velocity * (1.0 - self.velocity);
            level[op] = if v.on {
                v.level * vel * Self::key_scale_gain(v.key_scale, self.target)
            } else {
                0.0
            };
            self.level[op].aim(level[op], snap);
        }
        // The total modulation index, then what the bandwidth allows of it.
        let index = (p.index
            + p.wheel * p.wheel_to_index
            + c.lfo * p.lfo_to_index
            + c.index
            + self.expr.slide * EXPR_SLIDE_INDEX)
            .clamp(0.0, MAX_TOTAL_INDEX);
        let alg = p.algorithm;
        for op in 0..OPERATORS {
            // The highest partial a modulator brings: its depth plus one times its own
            // frequency, above the highest carrier-side frequency it modulates.
            let mut scale = 1.0f32;
            let depth = level[op] * index * MAX_INDEX_RAD;
            if depth > 0.0 && freq[op] > 0.0 {
                let mut target_hz = 0.0f32;
                for (t, f) in freq.iter().enumerate() {
                    if alg.mods[t] >> op & 1 == 1 {
                        target_hz = target_hz.max(*f);
                    }
                }
                if target_hz > 0.0 {
                    let room = (p.bandwidth - target_hz) / freq[op] - 1.0;
                    scale = (room / depth).clamp(0.0, 1.0);
                }
            }
            self.mscale[op].aim(scale * index * MAX_INDEX_RAD * RAD_TO_CYCLES, snap);
        }
        // Feedback: the harmonics it brings must stay under the bandwidth too.
        let fb_rad = p.feedback * MAX_FEEDBACK_RAD;
        let fb_scale = if fb_rad > 0.0 && freq[FEEDBACK_OP] > 0.0 {
            let harmonics = p.bandwidth / freq[FEEDBACK_OP];
            let allowed = MAX_FEEDBACK_RAD * ((harmonics - 2.0) / 40.0).clamp(0.0, 1.0);
            (allowed / fb_rad).min(1.0)
        } else {
            1.0
        };
        self.fbscale.aim(fb_scale * fb_rad * RAD_TO_CYCLES, snap);
        self.trem.aim(
            (1.0 - p.lfo_to_amp * 0.5 * (1.0 - c.lfo.clamp(-1.0, 1.0)))
                * (1.0 + self.expr.pressure),
            snap,
        );
        let key_pan = p.spread * ((self.target - 60.0) / PAN_SPAN).clamp(-1.0, 1.0);
        self.pan = balance_gains(key_pan);
        self.snap = false;
    }

    /// One sample of the six operators through the algorithm: the mono carrier sum.
    #[inline]
    fn operators(&mut self, p: &Shared) -> f32 {
        let alg = p.algorithm;
        let fb_scale = self.fbscale.next();
        let mut out = [0.0f32; OPERATORS];
        let mut sum = 0.0f32;
        for op in (0..OPERATORS).rev() {
            let level = self.level[op].next();
            let mscale = self.mscale[op].next();
            let o = &p.ops[op];
            let env = self.env[op].next(&o.lv, &o.inc, self.rate_mult[op]);
            let mut modulation = 0.0f32;
            let mask = alg.mods[op];
            if mask != 0 {
                for (j, yj) in out.iter().enumerate().skip(op + 1) {
                    if mask >> j & 1 == 1 {
                        modulation += yj;
                    }
                }
            }
            if op == FEEDBACK_OP {
                // The average of the last two outputs: the damped feedback path.
                modulation += 0.5 * (self.fb[0] + self.fb[1]) * fb_scale;
            }
            // A silent operator is not evaluated. Its output is +0.0 where the product was a zero
            // of either sign; every sum it joins starts at +0.0 (so never holds -0.0) and the
            // feedback memory flushes it to +0.0, so no later bit can tell. `out` holds the
            // operator's output scaled by its modulation depth when it modulates.
            let y = if crate::shortcuts::enabled() && (level == 0.0 || env == 0.0) {
                crate::shortcuts::took(crate::shortcuts::Shortcut::Operator);
                0.0
            } else {
                sin_cycles(self.phase[op] + f64::from(modulation)) as f32 * level * env
            };
            if op == FEEDBACK_OP {
                self.fb[1] = self.fb[0];
                self.fb[0] = flush_denormal(y);
            }
            out[op] = y * mscale;
            let ph = self.phase[op] + self.step[op];
            self.phase[op] = ph - ph.floor();
            if alg.is_carrier(op) {
                sum += y;
            }
        }
        sum * alg.carrier_gain()
    }

    /// Adds this voice into `left` and `right`. The modulation slices are aligned with them.
    fn render(&mut self, left: &mut [f32], right: &mut [f32], m: &Mods<'_>, p: &Shared) {
        for (n, (lo, ro)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            if self.countdown == 0 {
                let c = Ctl {
                    lfo: m.lfo[n],
                    pitch: m.pitch[n],
                    index: p.cv_index_amount * clean(m.index[n]),
                };
                self.control(c, p);
                self.countdown = CONTROL_INTERVAL;
            }
            self.countdown -= 1;
            let mut out = self.operators(p) * self.trem.next() * VOICE_GAIN;
            if self.fading {
                out *= self.fade;
                self.fade -= p.fade_step;
                if self.fade <= 0.0 {
                    self.finish_fade();
                }
            }
            *lo += out * self.pan.0;
            *ro += out * self.pan.1;
            if !self.is_active(p.algorithm) {
                match self.pending.take() {
                    Some((key, velocity)) => self.start(key, velocity, None, p),
                    None => return,
                }
            }
        }
    }
}

/// A held key, for the mono modes.
#[derive(Debug, Clone, Copy)]
struct Held {
    key: u8,
    velocity: f32,
}

/// The six-operator FM synth device.
#[derive(Debug)]
pub struct Fm6Synth {
    values: [f32; PARAM_COUNT],
    shared: Shared,
    voices: [Voice; MAX_VOICES],
    voice_limit: usize,
    next_order: u64,
    /// The keys held in the mono modes, oldest first (at most one per key).
    held: [Held; MAX_VOICES],
    held_len: usize,
    /// The pitch the mono voice last sounded at, to glide from.
    last_pitch: Option<f32>,
    lfo: Lfo,
    base_rate: f32,
    master: Smoother,
    cv_level_db: f32,
    cv_pan_amount: f32,
    /// Sustain, volume, expression, pressure and the bend range.
    ctl: ControllerState,
    /// Set by `prepare`/`reset`: the next `process` snaps the master gain to its target.
    fresh: bool,
    /// Whether the device said at the end of its last batch that it is quiescent (see `at_rest`);
    /// cleared by everything that changes the state outside `process`.
    rest: bool,
}

impl Default for Fm6Synth {
    fn default() -> Self {
        Self::new()
    }
}

impl Fm6Synth {
    /// A synth with default params (call `prepare` before processing).
    pub fn new() -> Self {
        let op = OpValues {
            on: true,
            fixed: false,
            coarse: 1.0,
            fine: 0.0,
            detune: 1.0,
            level: 0.0,
            velocity: 0.0,
            key_scale: 0.0,
            rate_scale: 0.0,
            lv: INIT_ENV_LEVEL,
            inc: [0.01; STAGES],
        };
        let mut s = Self {
            values: PARAMS.map(|p| p.default),
            shared: Shared {
                sample_rate: 48_000.0,
                bandwidth: BANDWIDTH_RATIO * 48_000.0,
                fade_step: 1.0 / (STEAL_FADE_MS * 0.001 * 48_000.0),
                algorithm: algorithm(0),
                feedback: 0.0,
                index: 1.0,
                ops: [op; OPERATORS],
                pitch_env: 0.0,
                pitch_env_coef: 0.0,
                lfo_to_pitch: 0.0,
                lfo_to_amp: 0.0,
                lfo_to_index: 0.0,
                wheel_to_index: 0.5,
                mode: PlayMode::Poly,
                glide_coef: 1.0,
                spread: 0.0,
                bend: 0.0,
                tune_cents: 0.0,
                wheel: 0.0,
                cv_pitch_amount: CV_PITCH_RANGE,
                cv_index_amount: 1.0,
            },
            voices: std::array::from_fn(|_| Voice::new()),
            voice_limit: MAX_VOICES,
            next_order: 0,
            held: [Held {
                key: 0,
                velocity: 0.0,
            }; MAX_VOICES],
            held_len: 0,
            last_pitch: None,
            lfo: Lfo::new(crate::poly_synth::derive_seed(0, 0)),
            base_rate: 48_000.0,
            master: Smoother::new(0.0, MASTER_SMOOTH_MS, 48_000.0),
            cv_level_db: CV_LEVEL_RANGE_DB,
            cv_pan_amount: 1.0,
            ctl: ControllerState::new(),
            fresh: true,
            rest: false,
        };
        s.apply_all();
        let m = s.master.target();
        s.master.set_immediate(m);
        s
    }

    fn apply_all(&mut self) {
        for i in 0..PARAM_COUNT {
            self.apply(i as u32, self.values[i]);
        }
    }

    /// Applies one stored plain value. RT-safe (no allocation).
    fn apply(&mut self, id: u32, v: f32) {
        let sr = self.shared.sample_rate;
        let choice = |v: f32| v.max(0.0) as usize;
        if (OP_BASE..P_PITCH_ENV).contains(&id) {
            let (op, field) = (
                (id - OP_BASE) as usize / OP_FIELDS,
                (id - OP_BASE) as usize % OP_FIELDS,
            );
            let o = &mut self.shared.ops[op];
            match field {
                F_FIXED => o.fixed = v >= 0.5,
                F_COARSE => o.coarse = v.round(),
                F_FINE => o.fine = v,
                F_DETUNE => o.detune = exp2_det(v / 1_200.0),
                F_LEVEL => o.level = v,
                F_VELOCITY => o.velocity = v,
                F_KEY_SCALE => o.key_scale = v,
                F_RATE_SCALE => o.rate_scale = v,
                F_LEVEL_1..F_TIME_1 => o.lv[field - F_LEVEL_1] = v.clamp(0.0, 1.0),
                _ => o.inc[field - F_TIME_1] = 1.0 / (v * 0.001 * sr).max(1.0),
            }
            return;
        }
        if (P_OP_ON..P_OP_ON + OPERATORS as u32).contains(&id) {
            self.shared.ops[(id - P_OP_ON) as usize].on = v >= 0.5;
            return;
        }
        match id {
            P_ALGORITHM => self.shared.algorithm = algorithm(choice(v)),
            P_FEEDBACK => self.shared.feedback = v,
            P_INDEX => self.shared.index = v,
            P_PITCH_ENV => self.shared.pitch_env = v,
            P_PITCH_DECAY => {
                let tau = (v * 0.001 * sr).max(1.0);
                self.shared.pitch_env_coef = (-(CONTROL_INTERVAL as f32) / tau).exp();
            }
            P_LFO_WAVE => self.lfo.set_shape(LfoShape::from_index(choice(v))),
            P_LFO_RATE => self.lfo.set_rate(v, self.base_rate),
            P_LFO_PITCH => self.shared.lfo_to_pitch = v,
            P_LFO_AMP => self.shared.lfo_to_amp = v,
            P_LFO_INDEX => self.shared.lfo_to_index = v,
            P_WHEEL_INDEX => self.shared.wheel_to_index = v,
            P_MODE => {
                let mode = match choice(v) {
                    0 => PlayMode::Poly,
                    1 => PlayMode::Mono,
                    _ => PlayMode::Legato,
                };
                // Only a real change resets the held stack: the same value again (automation
                // sends it every batch) must not drop the keys still held.
                if mode != self.shared.mode {
                    self.shared.mode = mode;
                    self.held_len = 0;
                    if mode != PlayMode::Poly {
                        for vc in &mut self.voices[1..] {
                            vc.release();
                        }
                    }
                }
            }
            P_GLIDE => {
                self.shared.glide_coef = if v <= 0.0 {
                    1.0
                } else {
                    let tau = (v * 0.001 * sr).max(1.0);
                    1.0 - (-(CONTROL_INTERVAL as f32) / tau).exp()
                };
            }
            P_SPREAD => self.shared.spread = v,
            P_CV_PITCH => self.shared.cv_pitch_amount = v * CV_PITCH_RANGE,
            P_CV_INDEX => self.shared.cv_index_amount = v,
            P_CV_LEVEL => self.cv_level_db = v * CV_LEVEL_RANGE_DB,
            P_CV_PAN => self.cv_pan_amount = v,
            P_BEND_RANGE => {
                self.ctl.set_bend_range(v);
                self.shared.bend = self.ctl.bend_semitones();
            }
            P_VOICES => {
                self.voice_limit = (v.round().max(1.0) as usize).min(MAX_VOICES);
                for vc in &mut self.voices[self.voice_limit..] {
                    vc.pending = None;
                    vc.steal();
                }
            }
            P_MASTER => self
                .master
                .set_target(PARAMS[P_MASTER as usize].db_param_gain(v)),
            _ => {}
        }
    }

    /// Sets the rate-dependent values from the sample rate.
    fn retime(&mut self) {
        let rate = self.base_rate;
        self.shared.sample_rate = rate;
        self.shared.bandwidth = BANDWIDTH_RATIO * rate;
        self.shared.fade_step = 1.0 / (STEAL_FADE_MS * 0.001 * rate).max(1.0);
        for op in 0..OPERATORS {
            for f in F_TIME_1..F_TIME_1 + STAGES {
                let id = op_param_id(op, f);
                self.apply(id, self.values[id as usize]);
            }
        }
        for id in [P_PITCH_DECAY, P_GLIDE] {
            self.apply(id, self.values[id as usize]);
        }
    }

    fn note_on(&mut self, key: u8, velocity: f32) {
        self.ctl.note_on(key);
        let p = self.shared;
        if p.mode != PlayMode::Poly {
            return self.mono_note_on(key, velocity);
        }
        let order = self.next_order;
        self.next_order += 1;
        let alg = p.algorithm;
        let voices = &mut self.voices[..self.voice_limit];
        // 1. Same key sounding (or pending after a steal): retrigger that voice.
        if let Some(v) = voices.iter_mut().find(|v| v.sounding_key(alg) == Some(key)) {
            v.order = order;
            if v.pending.is_some() {
                v.pending = Some((key, velocity));
            } else {
                v.retrigger(key, velocity, &p);
            }
            return;
        }
        // 2. A free voice.
        if let Some(v) = voices.iter_mut().find(|v| !v.is_active(alg)) {
            v.order = order;
            v.start(key, velocity, None, &p);
            return;
        }
        // 3. Steal the oldest started voice: 2 ms fade, then the new note.
        if let Some(v) = voices.iter_mut().min_by_key(|v| v.order) {
            v.order = order;
            v.pending = Some((key, velocity));
            v.steal();
        }
    }

    /// A key in the mono modes: the one voice plays it (the last key wins).
    fn mono_note_on(&mut self, key: u8, velocity: f32) {
        let p = self.shared;
        self.hold(key, velocity);
        let from = self.last_pitch;
        let v = &mut self.voices[0];
        if v.gated && p.mode == PlayMode::Legato {
            // A legato key under a held one: the pitch glides, the envelopes run on.
            v.key = key;
            v.target = f32::from(key);
            v.velocity = velocity.clamp(0.0, 1.0);
        } else if v.is_active(p.algorithm) && !v.fading {
            v.retrigger(key, velocity, &p);
        } else {
            v.start(key, velocity, from, &p);
        }
        self.last_pitch = Some(f32::from(key));
    }

    /// Puts `key` on top of the held keys of the mono modes.
    fn hold(&mut self, key: u8, velocity: f32) {
        self.unhold(key);
        if self.held_len < MAX_VOICES {
            self.held[self.held_len] = Held { key, velocity };
            self.held_len += 1;
        } else {
            self.held.copy_within(1.., 0);
            self.held[MAX_VOICES - 1] = Held { key, velocity };
        }
    }

    /// Takes `key` off the held keys.
    fn unhold(&mut self, key: u8) {
        if let Some(i) = self.held[..self.held_len].iter().position(|h| h.key == key) {
            self.held.copy_within(i + 1..self.held_len, i);
            self.held_len -= 1;
        }
    }

    /// A key released in the mono modes: back to the key still held, or release.
    fn mono_note_off(&mut self, key: u8) {
        let p = self.shared;
        self.unhold(key);
        let v = &mut self.voices[0];
        if v.key != key || !v.gated {
            return;
        }
        if self.held_len == 0 {
            v.release();
            return;
        }
        let back = self.held[self.held_len - 1];
        if p.mode == PlayMode::Legato {
            v.key = back.key;
            v.target = f32::from(back.key);
        } else {
            v.retrigger(back.key, back.velocity, &p);
        }
        self.last_pitch = Some(f32::from(back.key));
    }

    fn handle(&mut self, kind: NoteKind) {
        match kind {
            NoteKind::On { key, velocity } => self.note_on(key, velocity),
            NoteKind::Off { key } => {
                if self.ctl.note_off(key) {
                    self.release_key(key);
                }
            }
            NoteKind::AllOff => {
                self.ctl.all_off();
                self.held_len = 0;
                self.voices.iter_mut().for_each(Voice::release);
            }
            NoteKind::Cc {
                controller: 1,
                value,
            } => self.shared.wheel = value.clamp(0.0, 1.0),
            // Pedal, volume, expression, pressure, bend and its range.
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
                self.shared.bend = self.ctl.bend_semitones();
            }
        }
    }

    /// The key is let go (or its held-back release comes due): its voice releases, or in the
    /// mono modes the voice returns to the key still held.
    fn release_key(&mut self, key: u8) {
        if self.shared.mode == PlayMode::Poly {
            let alg = self.shared.algorithm;
            self.voices
                .iter_mut()
                .filter(|v| v.sounding_key(alg) == Some(key))
                .for_each(Voice::release);
        } else {
            self.mono_note_off(key);
        }
    }

    /// How many voices sound or wait to start (for tests and the panel).
    pub fn active_voices(&self) -> usize {
        let alg = self.shared.algorithm;
        self.voices
            .iter()
            .filter(|v| v.is_active(alg) || v.pending.is_some())
            .count()
    }

    /// The conditions of `quiescent` that read the state (see there). The cheap ones come first.
    fn at_rest(&self) -> bool {
        self.active_voices() == 0
            && self.master.is_settled()
            && self.master.value().is_sign_positive()
            && self.master.value().is_finite()
            && self.ctl.gain_settled()
    }
}

impl Device for Fm6Synth {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &DESCRIPTOR
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        let sr = info.sample_rate.hz() as f32;
        self.base_rate = sr;
        self.retime();
        self.master.set_time(MASTER_SMOOTH_MS, sr);
        self.ctl.set_sample_rate(sr);
        self.lfo = Lfo::new(crate::poly_synth::derive_seed(info.seed, 0));
        self.apply_all();
        self.reset();
    }

    fn reset(&mut self) {
        self.rest = false;
        for v in &mut self.voices {
            v.env.iter_mut().for_each(Env::reset);
            v.pending = None;
            v.gated = false;
            v.fading = false;
            v.fade = 1.0;
            v.fb = [0.0; 2];
        }
        self.next_order = 0;
        self.held_len = 0;
        self.last_pitch = None;
        self.ctl.reset();
        self.shared.bend = 0.0;
        self.shared.wheel = 0.0;
        self.lfo.reset();
        let m = self.master.target();
        self.master.set_immediate(m);
        self.fresh = true;
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        self.rest = false;
        let i = id.0 as usize;
        if i < PARAM_COUNT {
            self.values[i] = plain;
            self.apply(id.0, plain);
        }
    }

    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        if self.fresh {
            let m = self.master.target();
            self.master.set_immediate(m);
            self.fresh = false;
        }
        self.shared.tune_cents = ctx.time.tune_cents;
        let events = ctx.notes_in(NOTES_IN);
        let mut lfo = [0.0f32; BATCH];
        // Only a sounding voice, a note of this batch or a cable on the LFO output reads the LFO:
        // a batch with none of them moves it on without evaluating the shape.
        if crate::shortcuts::enabled()
            && !ctx.is_connected(LFO_CV_OUT)
            && events.is_empty()
            && !self
                .voices
                .iter()
                .any(|v| v.is_active(self.shared.algorithm))
        {
            crate::shortcuts::took(crate::shortcuts::Shortcut::Lfo);
            self.lfo.skip(BATCH);
        } else {
            for s in &mut lfo {
                *s = self.lfo.next_sample();
            }
        }
        let cv_pitch = *ctx.input(PITCH_CV_IN);
        let cv_index = *ctx.input(INDEX_CV_IN);
        let (mut left, mut right) = ([0.0f32; BATCH], [0.0f32; BATCH]);
        let mut ctl_gain = [1.0f32; BATCH];
        let mut next = 0;
        let mut start = 0;
        // Render in segments between note events so events are sample-accurate.
        while start < BATCH {
            while next < events.len() && (events[next].offset as usize).min(BATCH - 1) <= start {
                self.handle(events[next].kind);
                next += 1;
            }
            let end = events
                .get(next)
                .map_or(BATCH, |e| (e.offset as usize).clamp(start + 1, BATCH));
            let p = self.shared;
            let m = Mods {
                lfo: &lfo[start..end],
                pitch: &cv_pitch[start..end],
                index: &cv_index[start..end],
            };
            for v in self.voices.iter_mut().filter(|v| v.is_active(p.algorithm)) {
                v.expr = self.ctl.note_expr(v.key);
                v.render(&mut left[start..end], &mut right[start..end], &m, &p);
            }
            self.ctl.fill_gain(&mut ctl_gain[start..end]);
            start = end;
        }
        let level_on = ctx.is_connected(LEVEL_CV_IN);
        let cv_level = *ctx.input(LEVEL_CV_IN);
        for (n, &lv) in cv_level.iter().enumerate() {
            let mut g = self.master.next_value();
            if level_on {
                g *= db_gain(self.cv_level_db, lv);
            }
            left[n] = soft_limit(left[n] * g);
            right[n] = soft_limit(right[n] * g);
            left[n] *= ctl_gain[n];
            right[n] *= ctl_gain[n];
        }
        if ctx.is_connected(PAN_CV_IN) {
            // The stereo pair balanced by the pan CV (unity at the centre).
            let cv_pan = *ctx.input(PAN_CV_IN);
            for n in 0..BATCH {
                let (gl, gr) = balance_gains(self.cv_pan_amount * clean(cv_pan[n]));
                left[n] *= gl;
                right[n] *= gr;
            }
        }
        *ctx.output(OUT_L) = left;
        *ctx.output(OUT_R) = right;
        *ctx.output(LFO_CV_OUT) = lfo;
        self.rest = !ctx.is_connected(LFO_CV_OUT) && self.at_rest();
    }

    /// A source while a voice sounds, a cable carries the LFO or the CV makes sound from nothing;
    /// silent only by state otherwise. It rests when no voice is active or waiting to start (a
    /// releasing voice and a steal fade count as active), the LFO output is not cabled, and the
    /// master gain and the volume and expression gain sit on their targets with the master gain
    /// a plain positive number (so `+0.0` times it is `+0.0`; the level CV and the pan CV, when
    /// cabled, are silent and scale by exactly one or by a positive gain, and the soft limit and
    /// the controller gain map `+0.0` to `+0.0`). A silent batch then changes only the device
    /// LFO, which `idle_advance` moves on; the synth draws no random numbers. A param change and
    /// a reset clear it at once; a note, a controller message and a tuning change reach the
    /// device as a batch it runs, and the engine runs the batch of a new cabling.
    fn quiescent(&self) -> bool {
        self.rest
    }

    /// What a silent batch changes: the device LFO (it skips its shape, as `process` does when
    /// nothing reads it).
    fn idle_advance(&mut self, frames: usize) {
        self.lfo.skip(frames);
    }
}

#[cfg(test)]
mod tests;
