//! `atomik.graintable` ("Graintable"): a sample-based instrument with two sound engines per voice.
//! An original design: every voice runs two **engine slots** (A and B), each one a grain player, a
//! wavetable oscillator, a spectral-frame player or a pitch-synchronous grain player, and a `mix`
//! control crossfades between them. The three that read a **source** read the loaded sample or the
//! device's own audio input (which a FREEZE button holds). The blocks that are not the voice
//! (windows, grain pool, clock, anti-aliased read, built-in source) are in [`atomik_dsp::grain`],
//! the tables in [`atomik_dsp::wavetable`], the spectral frames in [`atomik_dsp::spectral_grain`]
//! and the period finder in [`atomik_dsp::psync`].
//!
//! # Signal flow
//!
//! ```text
//! per voice:   slot A: engine --pan--\
//!              slot B: engine --pan--- mix (A <-> B) . filter . amp envelope . velocity
//!              voices summed . master level . soft limiter
//! ```
//!
//! * **Engines** (`slot_a.engine`, `slot_b.engine`). `off` is silent. `grain` plays the source as a cloud of
//!   short grains. `wavetable` plays one of the twelve factory tables of the wavetable synth
//!   (`slot_a.table`) as a band-limited oscillator at the key's pitch, the frame position being
//!   `slot_a.position`. `spectral` plays frames of the short-time spectrum of the source, with a
//!   frequency shift (`spectral.shift`) and a blur (`spectral.blur`). `pitch sync` starts one
//!   grain of two periods per period of the pitch asked for, centred on a pitch mark of the
//!   source, so the pitch of the source is kept while the position scans.
//! * **Sources** (`slot_a.source`, `slot_b.source`). `sample` is the loaded sample. `live` is the device's
//!   audio input: it is always written into a ring that holds the last [`LIVE_MAX_MS`] ms plus
//!   room for a grain (the ring is allocated by `prepare`), `live.length` of it is the window the
//!   engines read, and `live.freeze` stops the writing so the window stays what it was at that
//!   moment. Every slot reads its own `position`, `transpose` and `pan`; the grain settings are
//!   shared.
//! * **Sample.** The device plays the sample map the app installs with `swap_samples`, exactly as
//!   the grain sampler does (the pool, the browser, a drop on the panel, relink): the first
//!   zone that matches the note (key and velocity range, in list order) gives the audio and the
//!   window `start..end` the grains read from; the zone's root key, transpose, tune, gain and
//!   pan apply. **Without a map** the device plays the built-in source of the grain sampler (a
//!   sung vowel pad), so a new device sounds at once; with a map that has no zone for a note,
//!   the grain engine is silent for that note (the other engines still sound).
//! * **Grains** (`grain.*`, `pos.*`). Each lane has a clock that starts `grain.density` grains
//!   per second (up to `grain.timing` of randomness in the intervals). A grain lasts `grain.size`
//!   ms, shaped by `grain.window`. Its start in the window is the slot's `position` plus the scan
//!   (`grain.scan`, window lengths per second, 0 freezes) plus a random spray
//!   (`grain.spray`, the width as a fraction of the window); a grain that fits the window is kept
//!   inside it. In the live window `position` 0 is the oldest sound and 1 the newest. A fraction
//!   `grain.reverse` of the grains read backwards and `grain.spread` pans each grain at random.
//!   A voice holds at most `grain.limit` grains per lane; the grain closest to its end makes
//!   room for a new one. The level is scaled by `1/sqrt(overlap)` so density and size change the
//!   texture, not the loudness much.
//! * **Pitch.** A grain reads `2^(semitones/12)` source frames per output frame: `pitch.key_track`
//!   of the distance between the key and the zone's root key (the live window's root is middle
//!   C), the slot's `transpose`, `pitch.fine`, a random offset of up to `pitch.random` cents per
//!   grain, the pitch bend, the per-note tuning, the pitch CV and the modulation matrix. The
//!   wavetable engine always follows the key.
//! * **Filter, envelopes, LFOs.** One stereo 12 dB state-variable filter per voice (off by
//!   default), an amp ADSR and a mod ADSR per voice, two LFOs shared by the voices.
//! * **Modulation matrix.** Eight slots, each a source (amp envelope, mod envelope, LFO 1,
//!   LFO 2, velocity, key, mod wheel, pressure) to a target (position A, position B, grain size,
//!   density, pitch, cutoff, level, mix, spray) with an amount and an optional `via` source
//!   ([`MOD_TABLES`]). Without a slot the matrix costs nothing.
//! * **Per-note expression.** A note's tuning adds its semitones to that voice's pitch, its
//!   slide adds to both slots' positions and its pressure raises the gain by up to 6 dB.
//! * **Cap and stealing.** Up to `voices` (default 8, at most 16) notes sound; a note that finds
//!   no free voice steals the oldest, which fades out over 2 ms.
//! * **Switching.** A change of engine or table under a sounding voice fades the lane out in
//!   2 ms, switches and fades it in.
//! * **Realtime.** Nothing allocates, locks or blocks in `process`, `reset`, `set_param` and
//!   `swap_samples`: every voice owns its grain pools, the windows are built at construction and
//!   the live ring is allocated by `prepare`. The panel's live view reads the peaks of the input
//!   (one bin per [`LIVE_BIN_MS`]) from the device's scope tap, which is written only while the
//!   interface says it is live and the device observed, and never while the input is frozen.
//!   Deterministic: each note seeds its random streams
//!   from the patch seed and its start number. Output is bounded by 4. A device with no sounding
//!   voice is skipped by the engine; it keeps writing the ring (silence) while it is skipped.

use std::sync::Arc;

use atomik_core::{BATCH, NoteKind, ParamDescriptor, ParamId, Taper, Unit, db_to_gain};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, Direction, MOD_SLOT_PARAMS, ModBus,
    ModSource, ModTables, ModTarget, PrepareInfo, ProcessContext, SampleBuffer, SampleMap,
    SampleMapRef, ScopeTap, SocketDescriptor, SocketId, SocketKind, Zone, join_params,
    mod_slot_params, velocity_to_7bit,
};
use atomik_dsp::grain::{
    GrainClock, GrainParams, GrainPool, GrainSource, MAX_GRAINS, MAX_STEP, Window, WindowBank,
    fit_start, fold01,
};
use atomik_dsp::psync::{mark_near, period_at};
use atomik_dsp::rng::{Rng, hash64};
use atomik_dsp::spectral_grain::{SpectralLane, SpectralParams, SpectralTables, frame_len};
use atomik_dsp::wavetable::{TABLE_COUNT, TABLE_NAMES, WavetableBank, factory_bank, level_for};
use atomik_dsp::{
    Adsr, FilterMode, Lfo, LfoShape, Smoother, Svf, balance_gains, exp2_det, flush_denormal,
    note_to_hz, pan_gains_mono,
};

use crate::controller_state::{
    ControllerState, DEFAULT_BEND_RANGE, Effect, KeyExpression, MAX_BEND_RANGE,
};
use crate::cv_in::clean;
use crate::granular::{builtin_buffer, builtin_zone, source_of};
use crate::poly_synth::{derive_seed, soft_limit};

/// Number of preallocated voices (the highest value of `voices`).
pub const MAX_VOICES: usize = 16;
/// The longest window of the live input a grain can read, in ms.
pub const LIVE_MAX_MS: f32 = 4_000.0;
/// What the live ring holds beyond that window, in ms: the longest grain and some room.
const LIVE_MARGIN_MS: f32 = 2_100.0;
/// How much sound, in ms, one bin of the panel's live view covers (see [`PeakFeed`]).
pub const LIVE_BIN_MS: f32 = 8.0;
/// The most bins the live view reads: the longest window of the live input, one bin more.
pub const LIVE_BINS: usize = (LIVE_MAX_MS / LIVE_BIN_MS) as usize + 1;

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

const ENGINES: Unit = Unit::Choice(&["off", "grain", "wavetable", "spectral", "pitch sync"]);
const SOURCES: Unit = Unit::Choice(&["sample", "live"]);
const PSYNC_RANGES: Unit = Unit::Choice(&["low", "medium", "high"]);
const TABLES: Unit = Unit::Choice(&TABLE_NAMES);
const WINDOWS: Unit = Unit::Choice(&["Hann", "Tukey", "Percussive"]);
const FILTER_MODES: Unit = Unit::Choice(&["LP12", "BP12", "HP12"]);
const LFO_WAVES: Unit = Unit::Choice(&["sine", "triangle", "saw", "square", "sample&hold"]);
const ENV_MS: (f32, f32) = (0.5, 10_000.0);

const P_VOICES: u32 = 0;
const P_MASTER: u32 = 1;
const P_MIX: u32 = 2;
const P_A_ENGINE: u32 = 3;
const P_A_POSITION: u32 = 4;
const P_A_TABLE: u32 = 5;
const P_A_TRANSPOSE: u32 = 6;
const P_A_PAN: u32 = 7;
const P_B_ENGINE: u32 = 8;
const P_B_POSITION: u32 = 9;
const P_B_TABLE: u32 = 10;
const P_B_TRANSPOSE: u32 = 11;
const P_B_PAN: u32 = 12;
const P_DENSITY: u32 = 13;
const P_SIZE: u32 = 14;
const P_WINDOW: u32 = 15;
const P_TIMING: u32 = 16;
const P_REVERSE: u32 = 17;
const P_SPREAD: u32 = 18;
const P_LIMIT: u32 = 19;
const P_SPRAY: u32 = 20;
const P_SCAN: u32 = 21;
const P_LIVE_LENGTH: u32 = 22;
const P_FREEZE: u32 = 23;
const P_KEY_TRACK: u32 = 24;
const P_FINE: u32 = 25;
const P_RANDOM: u32 = 26;
const P_FILTER_ON: u32 = 27;
const P_FILTER_MODE: u32 = 28;
const P_CUTOFF: u32 = 29;
const P_RESONANCE: u32 = 30;
const P_FILTER_KEY: u32 = 31;
const P_FILTER_ENV: u32 = 32;
const P_AMP_A: u32 = 33;
const P_AMP_D: u32 = 34;
const P_AMP_S: u32 = 35;
const P_AMP_R: u32 = 36;
const P_VEL_AMP: u32 = 37;
const P_MOD_A: u32 = 38;
const P_MOD_D: u32 = 39;
const P_MOD_S: u32 = 40;
const P_MOD_R: u32 = 41;
const P_LFO1_WAVE: u32 = 42;
const P_LFO1_RATE: u32 = 43;
const P_LFO2_WAVE: u32 = 44;
const P_LFO2_RATE: u32 = 45;
const P_CV_PITCH: u32 = 46;
const P_CV_POSITION: u32 = 47;
const P_CV_CUTOFF: u32 = 48;
const P_CV_LEVEL: u32 = 49;
const P_BEND_RANGE: u32 = 50;
const P_WHEEL_SPRAY: u32 = 51;
const P_A_SOURCE: u32 = 52;
const P_B_SOURCE: u32 = 53;
const P_SPEC_BLUR: u32 = 54;
const P_SPEC_SHIFT: u32 = 55;
const P_PSYNC_RANGE: u32 = 56;
/// Params before the modulation slot block.
const SYNTH_PARAM_COUNT: usize = 57;
/// The first param of the modulation slot block ([`MOD_TABLES`]).
const P_MOD_FIRST: u32 = SYNTH_PARAM_COUNT as u32;
const PARAM_COUNT: usize = SYNTH_PARAM_COUNT + MOD_SLOT_PARAMS;

static SYNTH_PARAMS: [ParamDescriptor; SYNTH_PARAM_COUNT] = [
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
        P_MASTER,
        "master.level",
        "Master level",
        (-60.0, 6.0, -6.0),
        Db,
        Unit::Db,
        false,
    ),
    param(
        P_MIX,
        "mix",
        "Mix A / B",
        (0.0, 1.0, 0.0),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_A_ENGINE,
        "slot_a.engine",
        "Engine A",
        (0.0, 4.0, 1.0),
        Lin,
        ENGINES,
        true,
    ),
    param(
        P_A_POSITION,
        "slot_a.position",
        "Position A",
        (0.0, 1.0, 0.2),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_A_TABLE,
        "slot_a.table",
        "Table A",
        (0.0, (TABLE_COUNT - 1) as f32, 0.0),
        Lin,
        TABLES,
        true,
    ),
    param(
        P_A_TRANSPOSE,
        "slot_a.transpose",
        "Transpose A",
        (-24.0, 24.0, 0.0),
        Lin,
        Unit::Semitones,
        true,
    ),
    param(
        P_A_PAN,
        "slot_a.pan",
        "Pan A",
        (-1.0, 1.0, 0.0),
        Lin,
        Unit::None,
        false,
    ),
    param(
        P_B_ENGINE,
        "slot_b.engine",
        "Engine B",
        (0.0, 4.0, 2.0),
        Lin,
        ENGINES,
        true,
    ),
    param(
        P_B_POSITION,
        "slot_b.position",
        "Position B",
        (0.0, 1.0, 0.0),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_B_TABLE,
        "slot_b.table",
        "Table B",
        (0.0, (TABLE_COUNT - 1) as f32, 0.0),
        Lin,
        TABLES,
        true,
    ),
    param(
        P_B_TRANSPOSE,
        "slot_b.transpose",
        "Transpose B",
        (-24.0, 24.0, 0.0),
        Lin,
        Unit::Semitones,
        true,
    ),
    param(
        P_B_PAN,
        "slot_b.pan",
        "Pan B",
        (-1.0, 1.0, 0.0),
        Lin,
        Unit::None,
        false,
    ),
    param(
        P_DENSITY,
        "grain.density",
        "Grain density",
        (1.0, 200.0, 24.0),
        Exp,
        Unit::Hz,
        false,
    ),
    param(
        P_SIZE,
        "grain.size",
        "Grain size",
        (5.0, 500.0, 90.0),
        Exp,
        Unit::Ms,
        false,
    ),
    param(
        P_WINDOW,
        "grain.window",
        "Grain window",
        (0.0, 2.0, 0.0),
        Lin,
        WINDOWS,
        true,
    ),
    param(
        P_TIMING,
        "grain.timing",
        "Grain timing",
        (0.0, 1.0, 0.3),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_REVERSE,
        "grain.reverse",
        "Grain reverse",
        (0.0, 1.0, 0.0),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_SPREAD,
        "grain.spread",
        "Grain spread",
        (0.0, 1.0, 0.5),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_LIMIT,
        "grain.limit",
        "Grain limit",
        (1.0, MAX_GRAINS as f32, 32.0),
        Lin,
        Unit::None,
        true,
    ),
    param(
        P_SPRAY,
        "grain.spray",
        "Spray",
        (0.0, 1.0, 0.08),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_SCAN,
        "grain.scan",
        "Scan speed",
        (-4.0, 4.0, 0.0),
        Lin,
        Unit::None,
        false,
    ),
    param(
        P_LIVE_LENGTH,
        "live.length",
        "Live length",
        (100.0, LIVE_MAX_MS, 1_000.0),
        Exp,
        Unit::Ms,
        false,
    ),
    param(
        P_FREEZE,
        "live.freeze",
        "Freeze",
        (0.0, 1.0, 0.0),
        Lin,
        Unit::Toggle,
        true,
    ),
    param(
        P_KEY_TRACK,
        "pitch.key_track",
        "Key tracking",
        (0.0, 1.0, 1.0),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_FINE,
        "pitch.fine",
        "Fine tune",
        (-100.0, 100.0, 0.0),
        Lin,
        Unit::Cents,
        false,
    ),
    param(
        P_RANDOM,
        "pitch.random",
        "Pitch random",
        (0.0, 1_200.0, 0.0),
        Lin,
        Unit::Cents,
        false,
    ),
    param(
        P_FILTER_ON,
        "filter.enabled",
        "Filter on",
        (0.0, 1.0, 0.0),
        Lin,
        Unit::Toggle,
        true,
    ),
    param(
        P_FILTER_MODE,
        "filter.mode",
        "Filter mode",
        (0.0, 2.0, 0.0),
        Lin,
        FILTER_MODES,
        true,
    ),
    param(
        P_CUTOFF,
        "filter.cutoff",
        "Cutoff",
        (20.0, 20_000.0, 8_000.0),
        Exp,
        Unit::Hz,
        false,
    ),
    param(
        P_RESONANCE,
        "filter.resonance",
        "Resonance",
        (0.0, 1.0, 0.2),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_FILTER_KEY,
        "filter.key_track",
        "Key tracking",
        (0.0, 1.0, 0.0),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_FILTER_ENV,
        "filter.env_amount",
        "Filter env amount",
        (-1.0, 1.0, 0.0),
        Lin,
        Unit::None,
        false,
    ),
    param(
        P_AMP_A,
        "env.amp.attack",
        "Amp attack",
        (ENV_MS.0, ENV_MS.1, 30.0),
        Exp,
        Unit::Ms,
        false,
    ),
    param(
        P_AMP_D,
        "env.amp.decay",
        "Amp decay",
        (ENV_MS.0, ENV_MS.1, 400.0),
        Exp,
        Unit::Ms,
        false,
    ),
    param(
        P_AMP_S,
        "env.amp.sustain",
        "Amp sustain",
        (0.0, 1.0, 1.0),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_AMP_R,
        "env.amp.release",
        "Amp release",
        (ENV_MS.0, ENV_MS.1, 400.0),
        Exp,
        Unit::Ms,
        false,
    ),
    param(
        P_VEL_AMP,
        "velocity.amp",
        "Velocity to amp",
        (0.0, 1.0, 0.5),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_MOD_A,
        "env.mod.attack",
        "Mod attack",
        (ENV_MS.0, ENV_MS.1, 5.0),
        Exp,
        Unit::Ms,
        false,
    ),
    param(
        P_MOD_D,
        "env.mod.decay",
        "Mod decay",
        (ENV_MS.0, ENV_MS.1, 600.0),
        Exp,
        Unit::Ms,
        false,
    ),
    param(
        P_MOD_S,
        "env.mod.sustain",
        "Mod sustain",
        (0.0, 1.0, 0.0),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_MOD_R,
        "env.mod.release",
        "Mod release",
        (ENV_MS.0, ENV_MS.1, 300.0),
        Exp,
        Unit::Ms,
        false,
    ),
    param(
        P_LFO1_WAVE,
        "lfo1.wave",
        "LFO 1 wave",
        (0.0, 4.0, 0.0),
        Lin,
        LFO_WAVES,
        true,
    ),
    param(
        P_LFO1_RATE,
        "lfo1.rate",
        "LFO 1 rate",
        (0.05, 30.0, 0.5),
        Exp,
        Unit::Hz,
        false,
    ),
    param(
        P_LFO2_WAVE,
        "lfo2.wave",
        "LFO 2 wave",
        (0.0, 4.0, 1.0),
        Lin,
        LFO_WAVES,
        true,
    ),
    param(
        P_LFO2_RATE,
        "lfo2.rate",
        "LFO 2 rate",
        (0.05, 30.0, 3.0),
        Exp,
        Unit::Hz,
        false,
    ),
    param(
        P_CV_PITCH,
        "cv.pitch_amount",
        "Pitch CV amount",
        (0.0, 24.0, 12.0),
        Lin,
        Unit::Semitones,
        false,
    ),
    param(
        P_CV_POSITION,
        "cv.position_amount",
        "Position CV amount",
        (0.0, 1.0, 0.5),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_CV_CUTOFF,
        "cv.cutoff_amount",
        "Cutoff CV amount",
        (0.0, 4.0, 2.0),
        Lin,
        Unit::Octaves,
        false,
    ),
    param(
        P_CV_LEVEL,
        "cv.level_amount",
        "Level CV amount",
        (0.0, 1.0, 1.0),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_BEND_RANGE,
        "bend.range",
        "Bend range",
        (0.0, MAX_BEND_RANGE, DEFAULT_BEND_RANGE),
        Lin,
        Unit::Semitones,
        true,
    ),
    param(
        P_WHEEL_SPRAY,
        "wheel.spray",
        "Wheel to spray",
        (0.0, 1.0, 0.5),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_A_SOURCE,
        "slot_a.source",
        "Source A",
        (0.0, 1.0, 0.0),
        Lin,
        SOURCES,
        true,
    ),
    param(
        P_B_SOURCE,
        "slot_b.source",
        "Source B",
        (0.0, 1.0, 0.0),
        Lin,
        SOURCES,
        true,
    ),
    param(
        P_SPEC_BLUR,
        "spectral.blur",
        "Spectral blur",
        (0.0, 1.0, 0.0),
        Lin,
        Unit::Percent,
        false,
    ),
    param(
        P_SPEC_SHIFT,
        "spectral.shift",
        "Spectral shift",
        (-2_000.0, 2_000.0, 0.0),
        Lin,
        Unit::Hz,
        false,
    ),
    param(
        P_PSYNC_RANGE,
        "psync.range",
        "Pitch range",
        (0.0, 2.0, 1.0),
        Lin,
        PSYNC_RANGES,
        true,
    ),
];

/// The params of the device: its own, then the modulation slot block.
static PARAMS: [ParamDescriptor; PARAM_COUNT] = join_params::<
    SYNTH_PARAM_COUNT,
    MOD_SLOT_PARAMS,
    PARAM_COUNT,
>(SYNTH_PARAMS, mod_slot_params(P_MOD_FIRST));

const fn mod_source(id: u16, key: &'static str, name: &'static str, bipolar: bool) -> ModSource {
    ModSource {
        id,
        key,
        name,
        bipolar,
    }
}

const fn mod_target(id: u16, key: &'static str, name: &'static str, param: u32) -> ModTarget {
    ModTarget {
        id,
        key,
        name,
        param: ParamId(param),
    }
}

/// Modulation sources, in id order (ids are stored in projects: append only).
pub static MOD_SOURCES: [ModSource; 8] = [
    mod_source(0, "amp_env", "Amp envelope", false),
    mod_source(1, "mod_env", "Mod envelope", false),
    mod_source(2, "lfo1", "LFO 1", true),
    mod_source(3, "lfo2", "LFO 2", true),
    mod_source(4, "velocity", "Velocity", false),
    mod_source(5, "key", "Key (C4 is 0)", true),
    mod_source(6, "mod_wheel", "Mod wheel", false),
    mod_source(7, "pressure", "Pressure", false),
];
const SRC_AMP_ENV: usize = 0;
const SRC_MOD_ENV: usize = 1;
const SRC_LFO1: usize = 2;
const SRC_LFO2: usize = 3;
const SRC_VELOCITY: usize = 4;
const SRC_KEY: usize = 5;
const SRC_MOD_WHEEL: usize = 6;
const SRC_PRESSURE: usize = 7;

/// Modulation targets, in id order.
pub static MOD_TARGETS: [ModTarget; 9] = [
    mod_target(0, "position_a", "Position A", P_A_POSITION),
    mod_target(1, "position_b", "Position B", P_B_POSITION),
    mod_target(2, "size", "Grain size", P_SIZE),
    mod_target(3, "density", "Grain density", P_DENSITY),
    mod_target(4, "pitch", "Pitch", P_FINE),
    mod_target(5, "cutoff", "Cutoff", P_CUTOFF),
    mod_target(6, "level", "Level", P_MASTER),
    mod_target(7, "mix", "Mix A / B", P_MIX),
    mod_target(8, "spray", "Spray", P_SPRAY),
];
const T_POSITION_A: u16 = 0;
const T_POSITION_B: u16 = 1;
const T_SIZE: u16 = 2;
const T_DENSITY: u16 = 3;
const T_PITCH: u16 = 4;
const T_CUTOFF: u16 = 5;
const T_LEVEL: u16 = 6;
const T_MIX: u16 = 7;
const T_SPRAY: u16 = 8;

/// Octaves of grain size or density a full slot adds.
const MOD_SIZE_OCTAVES: f32 = 2.0;
/// Semitones of pitch a full slot adds.
const MOD_PITCH_SEMITONES: f32 = 24.0;
/// Octaves of cutoff a full slot adds.
const MOD_CUTOFF_OCTAVES: f32 = 6.0;

/// The graintable's modulation matrix.
pub static MOD_TABLES: ModTables = ModTables {
    sources: &MOD_SOURCES,
    targets: &MOD_TARGETS,
    first_param: P_MOD_FIRST,
};

pub(crate) const NOTES_IN: SocketId = SocketId(0);
pub(crate) const IN_L: SocketId = SocketId(1);
pub(crate) const IN_R: SocketId = SocketId(2);
pub(crate) const PITCH_CV_IN: SocketId = SocketId(3);
pub(crate) const POSITION_CV_IN: SocketId = SocketId(4);
pub(crate) const CUTOFF_CV_IN: SocketId = SocketId(5);
pub(crate) const LEVEL_CV_IN: SocketId = SocketId(6);
pub(crate) const OUT_L: SocketId = SocketId(7);
pub(crate) const OUT_R: SocketId = SocketId(8);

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

static SOCKETS: [SocketDescriptor; 9] = [
    socket(
        NOTES_IN,
        "notes_in",
        "Notes in",
        SocketKind::Notes,
        Direction::Input,
    ),
    socket(IN_L, "in_l", "In L", SocketKind::Audio, Direction::Input),
    socket(IN_R, "in_r", "In R", SocketKind::Audio, Direction::Input),
    socket(
        PITCH_CV_IN,
        "pitch_cv_in",
        "Pitch CV",
        SocketKind::Cv,
        Direction::Input,
    ),
    socket(
        POSITION_CV_IN,
        "position_cv_in",
        "Position CV",
        SocketKind::Cv,
        Direction::Input,
    ),
    socket(
        CUTOFF_CV_IN,
        "cutoff_cv_in",
        "Cutoff CV",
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
];

/// Static description of the graintable.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    stages: &[],
    type_id: "atomik.graintable",
    name: "Graintable",
    kind: DeviceKind::Instrument,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// Factory registering [`Graintable`] (register it with `register_with_samples`, then give it its
/// matrix with `attach_mods` and [`MOD_TABLES`]).
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: &DESCRIPTOR,
        create: || Box::new(Graintable::new()),
    }
}

/// Samples between control-rate updates of a voice.
const CONTROL_INTERVAL: u32 = 16;
/// Fixed range of the level CV in dB (times `cv.level_amount`).
const CV_LEVEL_RANGE_DB: f32 = 24.0;
/// Master gain smoothing time.
const MASTER_SMOOTH_MS: f32 = 5.0;
/// Fade-out of a voice whose map is draining.
const DRAIN_FADE_MS: f32 = 5.0;
/// Fade of a lane that changes engine or table, each way.
const SWITCH_FADE_MS: f32 = 2.0;
/// The shortest and longest grain after modulation, in ms.
const MIN_SIZE_MS: f32 = 1.0;
const MAX_SIZE_MS: f32 = 2_000.0;
/// The lowest and highest grain density after modulation, in grains per second.
const MIN_DENSITY: f32 = 0.25;
const MAX_DENSITY: f32 = 400.0;
/// The slowest grain read (a step of 1/32 is five octaves down).
const MIN_STEP: f64 = 1.0 / 32.0;
/// The power of a Hann window, the reference of the overlap scaling.
const HANN_POWER: f32 = 0.375;
/// Highest filter cutoff as a fraction of the sample rate.
const MAX_CUTOFF_RATIO: f32 = 0.45;
/// The level of the wavetable engine (the tables peak at 1).
const WAVETABLE_LEVEL: f32 = 0.5;
/// How fast the pressure gain follows its target, per control step.
const EXPR_GAIN_FOLLOW: f32 = 0.2;
/// The period a pitch-synchronous lane assumes for a sound with none (a 100 Hz voice), in seconds.
const DEFAULT_PERIOD_S: f64 = 0.01;
/// A period found is reused while the position stays within this many seconds of where it was found.
const PERIOD_REUSE_S: f64 = 0.004;
/// The root key of the live window.
const LIVE_ROOT: f32 = 60.0;
/// The grains of the live window start at least this many frames from its ends.
const LIVE_MIN_FRAMES: usize = 64;

/// What a slot plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Engine {
    Off,
    Grain,
    Wavetable,
    Spectral,
    PitchSync,
}

impl Engine {
    fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Grain,
            2 => Self::Wavetable,
            3 => Self::Spectral,
            4 => Self::PitchSync,
            _ => Self::Off,
        }
    }
}

/// Where the grain, spectral and pitch-synchronous engines read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Sample,
    Live,
}

impl Source {
    fn from_index(i: usize) -> Self {
        if i == 1 { Self::Live } else { Self::Sample }
    }
}

/// The settings of one engine slot.
#[derive(Debug, Clone, Copy)]
struct SlotSettings {
    engine: Engine,
    source: Source,
    position: f32,
    table: u8,
    transpose: f32,
    pan: f32,
}

/// Shared (per-device) parameters, as plain values.
#[derive(Debug, Clone, Copy)]
struct Shared {
    sample_rate: f32,
    mix: f32,
    slots: [SlotSettings; 2],
    density: f32,
    size_ms: f32,
    window: Window,
    timing: f32,
    reverse: f32,
    spread: f32,
    limit: usize,
    spray: f32,
    scan: f32,
    live_ms: f32,
    key_track: f32,
    fine: f32,
    random_cents: f32,
    /// The master tune in cents for this batch (`TimeInfo::tune_cents`).
    master_cents: f32,
    velocity_amount: f32,
    filter_on: bool,
    filter_mode: FilterMode,
    cutoff: f32,
    k: f32,
    filter_key: f32,
    filter_env: f32,
    cv_pitch: f32,
    cv_position: f32,
    cv_cutoff: f32,
    cv_level_db: f32,
    /// Pitch bend in semitones.
    bend: f32,
    /// Mod wheel (CC 1), `0..=1`.
    wheel: f32,
    /// How far the wheel opens the spray.
    wheel_spray: f32,
    /// The slots of the modulation matrix.
    mods: ModBus,
    /// The share of a lane's level a switch fade moves per sample.
    switch_step: f32,
    /// The spectral engine's blur and frequency shift (Hz).
    spec_blur: f32,
    spec_shift_hz: f32,
    /// The pitch range the pitch-synchronous engine searches, in Hz.
    psync_low: f32,
    psync_high: f32,
}

impl Shared {
    fn new() -> Self {
        let slot = |engine| SlotSettings {
            engine,
            source: Source::Sample,
            position: 0.0,
            table: 0,
            transpose: 0.0,
            pan: 0.0,
        };
        Self {
            sample_rate: 48_000.0,
            mix: 0.0,
            slots: [slot(Engine::Grain), slot(Engine::Wavetable)],
            density: 24.0,
            size_ms: 90.0,
            window: Window::Hann,
            timing: 0.3,
            reverse: 0.0,
            spread: 0.5,
            limit: 32,
            spray: 0.08,
            scan: 0.0,
            live_ms: 1_000.0,
            key_track: 1.0,
            fine: 0.0,
            random_cents: 0.0,
            master_cents: 0.0,
            velocity_amount: 0.5,
            filter_on: false,
            filter_mode: FilterMode::Lowpass,
            cutoff: 8_000.0,
            k: 1.0,
            filter_key: 0.0,
            filter_env: 0.0,
            cv_pitch: 12.0,
            cv_position: 0.5,
            cv_cutoff: 2.0,
            cv_level_db: CV_LEVEL_RANGE_DB,
            bend: 0.0,
            wheel: 0.0,
            wheel_spray: 0.5,
            mods: ModBus::new(P_MOD_FIRST),
            switch_step: 1.0 / (SWITCH_FADE_MS * 48.0),
            spec_blur: 0.0,
            spec_shift_hz: 0.0,
            psync_low: 80.0,
            psync_high: 500.0,
        }
    }
}

/// Per-sample modulation sources of one render segment (aligned with the output slices).
struct Mods<'a> {
    lfo1: &'a [f32],
    lfo2: &'a [f32],
    pitch: &'a [f32],
    position: &'a [f32],
    cutoff: &'a [f32],
}

/// Which map a voice reads from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MapSlot {
    Current,
    Draining,
}

/// Where a voice's sample is: the built-in source, or a buffer of a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SrcRef {
    Builtin,
    Map(u32),
}

/// The zone chosen for a note, or the built-in source's whole-buffer zone.
#[derive(Debug, Clone, Copy)]
struct Selection {
    src: SrcRef,
    zone_idx: u32,
    zone: Zone,
}

/// The sample audio a render segment can read.
#[derive(Clone, Copy)]
struct Banks<'a> {
    current: Option<&'a SampleMap>,
    draining: Option<&'a SampleMap>,
    builtin: &'a SampleBuffer,
}

impl<'a> Banks<'a> {
    /// The zone a note plays: the first match of the current map, or the built-in source when
    /// there is no map (a map without a match plays no sample).
    fn select(&self, key: u8, vel7: u8) -> Option<Selection> {
        match self.current {
            None => Some(Selection {
                src: SrcRef::Builtin,
                zone_idx: 0,
                zone: builtin_zone(self.builtin.frames),
            }),
            Some(map) => map
                .zones()
                .iter()
                .enumerate()
                .find(|(_, z)| z.contains(key, vel7))
                .map(|(i, z)| Selection {
                    src: SrcRef::Map(z.buffer),
                    zone_idx: i as u32,
                    zone: *z,
                }),
        }
    }

    /// The planar audio of `src` in `slot`.
    fn data(&self, src: SrcRef, slot: MapSlot) -> Option<&'a [Vec<f32>]> {
        match src {
            SrcRef::Builtin => Some(&self.builtin.data),
            SrcRef::Map(b) => {
                let map = match slot {
                    MapSlot::Current => self.current,
                    MapSlot::Draining => self.draining,
                }?;
                map.buffers().get(b as usize).map(|buf| &buf.data[..])
            }
        }
    }
}

/// The ring the device's audio input is written into, and the window of it the live engine
/// reads. A stereo pair of planar buffers, `len` frames each; positions are frames in the ring.
#[derive(Debug, Clone)]
struct LiveRing {
    l: Vec<f32>,
    r: Vec<f32>,
    /// The next frame to write.
    head: usize,
    /// Frames written since the ring was cleared, at most the ring's length.
    filled: usize,
    frozen: bool,
}

impl LiveRing {
    fn new() -> Self {
        Self {
            l: Vec::new(),
            r: Vec::new(),
            head: 0,
            filled: 0,
            frozen: false,
        }
    }

    /// Makes the ring `frames` long (allocates: `prepare` only) and clears it.
    fn resize(&mut self, frames: usize) {
        if self.l.len() != frames {
            self.l = vec![0.0; frames];
            self.r = vec![0.0; frames];
        }
        self.clear();
    }

    /// Silences the ring and forgets what it held (the freeze state is a parameter and stays).
    fn clear(&mut self) {
        self.l.fill(0.0);
        self.r.fill(0.0);
        self.head = 0;
        self.filled = 0;
    }

    fn len(&self) -> usize {
        self.l.len()
    }

    /// Writes one batch of input (not-finite samples written as silence); nothing while frozen.
    fn push(&mut self, l: &[f32; BATCH], r: &[f32; BATCH]) {
        let n = self.l.len();
        if self.frozen || n == 0 {
            return;
        }
        let ok = |x: f32| if x.is_finite() { x } else { 0.0 };
        for i in 0..BATCH {
            self.l[self.head] = ok(l[i]);
            self.r[self.head] = ok(r[i]);
            self.head += 1;
            if self.head == n {
                self.head = 0;
            }
        }
        self.filled = (self.filled + BATCH).min(n);
    }

    /// Writes `frames` frames of silence; nothing while frozen (what a skipped batch does).
    fn push_silence(&mut self, frames: usize) {
        let n = self.l.len();
        if self.frozen || n == 0 {
            return;
        }
        for _ in 0..frames {
            self.l[self.head] = 0.0;
            self.r[self.head] = 0.0;
            self.head += 1;
            if self.head == n {
                self.head = 0;
            }
        }
        self.filled = (self.filled + frames).min(n);
    }

    /// The frames of the window grains read: `live_ms` of the newest sound, or what there is.
    fn capture(&self, live_ms: f32, sample_rate: f32) -> usize {
        let want = (live_ms * 0.001 * sample_rate) as usize;
        want.min(self.filled)
    }
}

/// The peaks of the live input the panel's position view draws: one bin per [`LIVE_BIN_MS`] of
/// the input, each the loudest sample of its stretch, pushed as one frame into a [`ScopeTap`]
/// the interface reads (`Device::scope_tap`). Display only, so it costs one relaxed load per batch
/// while nothing looks (the tap is not live, or the app says no panel shows the device), and it
/// allocates nothing: the tap's ring is made by the interface when it asks for it. It stops
/// while the input is frozen, like the live ring, so the view keeps what the engines read.
#[derive(Debug)]
struct PeakFeed {
    tap: Arc<ScopeTap>,
    /// Frames of a bin at the sample rate of `prepare`.
    bin: usize,
    /// Frames and loudest sample of the bin being filled.
    count: usize,
    peak: f32,
}

impl PeakFeed {
    fn new() -> Self {
        Self {
            tap: Arc::new(ScopeTap::on_demand()),
            bin: (48_000.0 * LIVE_BIN_MS * 0.001) as usize,
            count: 0,
            peak: 0.0,
        }
    }

    /// Sets the bin length for `sample_rate` and forgets the bin being filled.
    fn set_rate(&mut self, sample_rate: f32) {
        self.bin = ((sample_rate * LIVE_BIN_MS * 0.001).round() as usize).max(1);
        self.restart();
    }

    fn restart(&mut self) {
        self.count = 0;
        self.peak = 0.0;
    }

    /// Whether anything wants the bins: the tap is live and the device is observed.
    fn wanted(&self) -> bool {
        self.tap.is_live() && self.tap.is_observed()
    }

    /// Adds one frame of loudness `peak`.
    fn add(&mut self, peak: f32) {
        if peak.is_finite() {
            self.peak = self.peak.max(peak);
        }
        self.count += 1;
        if self.count >= self.bin {
            self.tap.push(&[self.peak], &[self.peak]);
            self.restart();
        }
    }

    /// One batch of input.
    fn push(&mut self, l: &[f32; BATCH], r: &[f32; BATCH], frozen: bool) {
        if frozen || !self.wanted() {
            return;
        }
        for (a, b) in l.iter().zip(r) {
            self.add(a.abs().max(b.abs()));
        }
    }

    /// `frames` frames of silence (what a skipped batch writes into the ring).
    fn push_silence(&mut self, frames: usize, frozen: bool) {
        if frozen || !self.wanted() {
            return;
        }
        for _ in 0..frames {
            self.add(0.0);
        }
    }
}

/// What a render segment hands every voice besides the audio.
struct Env<'a> {
    banks: Banks<'a>,
    windows: &'a WindowBank,
    ring: &'a LiveRing,
    tables: &'static WavetableBank,
    seed: u64,
}

/// A note waiting for its voice's steal fade to end.
#[derive(Debug, Clone, Copy)]
struct Pending {
    key: u8,
    velocity: f32,
}

/// The modulated values of a voice shared by its lanes, refreshed every [`CONTROL_INTERVAL`]
/// samples.
#[derive(Debug, Clone, Copy)]
struct VoiceCtl {
    /// Grains per sample.
    rate: f64,
    /// Grain length in samples.
    len: u32,
    spray: f32,
    /// The pitch every engine adds to the key: bend, tuning, fine tune, CV and the matrix.
    pitch: f32,
    /// The level of a grain after the overlap scaling.
    norm: f32,
    pos: [f32; 2],
}

/// The values of one lane at the control rate.
#[derive(Debug, Clone, Copy)]
struct LaneCtl {
    /// The grain pitch in semitones before its random offset.
    semis: f32,
    /// The position before the scan, `0..=1`.
    position: f32,
}

/// One engine slot of a voice.
#[derive(Debug, Clone)]
struct Lane {
    /// What the lane plays now: the engine, source and table of the slot when it last switched.
    engine: Engine,
    source: Source,
    table: u8,
    /// The switch fade, 1 while the lane plays what its slot says.
    fade: f32,
    pool: GrainPool,
    clock: GrainClock,
    rng: Rng,
    /// The scan, as a fraction of the window moved since the note began, and its step per sample.
    scan_phase: f64,
    scan_step: f64,
    /// The wavetable oscillator phase (cycles), its step per sample, its mip level and its frame
    /// position with the step that ramps it over a control interval.
    phase: f64,
    inc: f64,
    level: usize,
    pos: f32,
    pos_step: f32,
    ctl: LaneCtl,
    /// The spectral engine's stream of frames (allocated by `prepare`).
    spec: Option<SpectralLane>,
    /// The pitch-synchronous engine: the phase of its grain clock, the period it found, the
    /// source position (frames in the window) it found it at, and whether it found one.
    ps_phase: f64,
    ps_period: f32,
    ps_at: f64,
    ps_valid: bool,
}

impl Lane {
    fn new() -> Self {
        Self {
            engine: Engine::Off,
            source: Source::Sample,
            table: 0,
            fade: 1.0,
            pool: GrainPool::new(),
            clock: GrainClock::new(),
            rng: Rng::new(0),
            scan_phase: 0.0,
            scan_step: 0.0,
            phase: 0.0,
            inc: 0.0,
            level: 0,
            pos: 0.0,
            pos_step: 0.0,
            ctl: LaneCtl {
                semis: 0.0,
                position: 0.0,
            },
            spec: None,
            ps_phase: 0.0,
            ps_period: 0.0,
            ps_at: f64::NAN,
            ps_valid: false,
        }
    }

    /// What the lane plays and drops what it held (grains, frames, the period found).
    fn clear_state(&mut self) {
        self.pool.clear();
        self.clock.reset();
        self.phase = 0.0;
        self.ps_phase = 0.0;
        self.ps_valid = false;
        self.ps_at = f64::NAN;
        if let Some(spec) = &mut self.spec {
            spec.reset();
        }
    }

    /// Starts the lane for a note: fresh grains and oscillator, playing what the slot says.
    fn start(&mut self, s: &SlotSettings, limit: usize, seed: u64) {
        self.engine = s.engine;
        self.source = s.source;
        self.table = s.table;
        self.fade = 1.0;
        self.clear_state();
        self.pool.set_limit(limit);
        self.rng = Rng::new(seed);
        self.scan_phase = 0.0;
        self.pos = s.position;
        self.pos_step = 0.0;
    }

    /// Steps the switch fade one sample: out while the slot asks for something else than the
    /// lane plays, then the lane switches and fades in.
    #[inline]
    fn advance_switch(&mut self, want: &SlotSettings, step: f32) {
        if want.engine != self.engine || want.table != self.table || want.source != self.source {
            self.fade -= step;
            if self.fade <= 0.0 {
                self.fade = 0.0;
                self.engine = want.engine;
                self.source = want.source;
                self.table = want.table;
                self.clear_state();
            }
        } else if self.fade < 1.0 {
            self.fade = (self.fade + step).min(1.0);
        }
    }
}

/// One preallocated voice: one note.
#[derive(Debug, Clone)]
struct Voice {
    key: u8,
    order: u64,
    slot: MapSlot,
    sel: Option<Selection>,
    stereo: bool,
    velocity: f32,
    vel_gain: f32,
    zone_gain: f32,
    /// The per-note expression of the key now.
    expr: KeyExpression,
    expr_gain: f32,
    pending: Option<Pending>,
    lanes: [Lane; 2],
    ctl: VoiceCtl,
    /// The A and B gains (mix and level) now, where the control step takes them and the step per
    /// sample; `gain_fresh` snaps them to the first values of a note.
    gain: [f32; 2],
    gain_target: [f32; 2],
    gain_step: [f32; 2],
    gain_fresh: bool,
    filters: [Svf; 2],
    filter_ready: bool,
    amp: Adsr,
    menv: Adsr,
    countdown: u32,
    g: f32,
    g_target: f32,
    g_step: f32,
    /// Samples left of the drain fade (0: not draining) and its length.
    fade_left: u32,
    fade_len: f32,
}

impl Voice {
    fn new() -> Self {
        Self {
            key: 0,
            order: 0,
            slot: MapSlot::Current,
            sel: None,
            stereo: false,
            velocity: 1.0,
            vel_gain: 1.0,
            zone_gain: 1.0,
            expr: KeyExpression::default(),
            expr_gain: 1.0,
            pending: None,
            lanes: [Lane::new(), Lane::new()],
            ctl: VoiceCtl {
                rate: 0.0,
                len: 1,
                spray: 0.0,
                pitch: 0.0,
                norm: 1.0,
                pos: [0.0; 2],
            },
            gain: [0.0; 2],
            gain_target: [0.0; 2],
            gain_step: [0.0; 2],
            gain_fresh: true,
            filters: [Svf::new(); 2],
            filter_ready: false,
            amp: Adsr::new(48_000.0),
            menv: Adsr::new(48_000.0),
            countdown: 0,
            g: 0.0,
            g_target: 0.0,
            g_step: 0.0,
            fade_left: 0,
            fade_len: 1.0,
        }
    }

    fn is_active(&self) -> bool {
        self.amp.is_active()
    }

    /// Stops the voice at once (no fade) and drops a pending note and its grains.
    fn kill(&mut self) {
        self.amp.reset();
        self.menv.reset();
        self.pending = None;
        self.fade_left = 0;
        for lane in &mut self.lanes {
            lane.pool.clear();
        }
    }

    /// Takes the zone of `sel` (its gain and window).
    fn take(&mut self, sel: Option<Selection>) {
        self.sel = sel;
        self.zone_gain = sel.map_or(1.0, |s| db_to_gain(s.zone.gain_db));
    }

    /// Starts a note from silence (fresh grains, filters and envelopes).
    fn start(&mut self, sel: Option<Selection>, key: u8, velocity: f32, p: &Shared, seed: u64) {
        self.take(sel);
        let velocity = if velocity.is_nan() {
            0.0
        } else {
            velocity.clamp(0.0, 1.0)
        };
        self.key = key;
        self.slot = MapSlot::Current;
        self.pending = None;
        self.velocity = velocity;
        self.vel_gain = 1.0 - p.velocity_amount * (1.0 - velocity);
        self.expr = KeyExpression::default();
        self.expr_gain = 1.0;
        for (i, lane) in self.lanes.iter_mut().enumerate() {
            let tag = 0x6772_6169 ^ ((i as u64 + 1) << 56);
            lane.start(&p.slots[i], p.limit, hash64(seed, self.order, tag));
        }
        for flt in &mut self.filters {
            flt.reset();
        }
        self.amp.reset();
        self.menv.reset();
        self.amp.gate_on();
        self.menv.gate_on();
        self.filter_ready = false;
        self.countdown = 0;
        self.fade_left = 0;
        self.gain_fresh = true;
    }

    /// Starts the 5 ms fade-out of a voice that keeps playing from a draining map.
    fn start_drain(&mut self, sample_rate: f32) {
        let n = (DRAIN_FADE_MS * 0.001 * sample_rate).round().max(1.0);
        self.slot = MapSlot::Draining;
        self.fade_len = n;
        self.fade_left = n as u32;
    }

    fn release(&mut self) {
        self.pending = None;
        self.amp.gate_off();
        self.menv.gate_off();
    }

    /// Starts the 2 ms steal fade; the new note starts when it ends.
    fn steal(&mut self, pending: Pending) {
        self.pending = Some(pending);
        self.amp.steal_fade();
    }

    /// The window of the sample zone, in frames of its buffer.
    fn window(&self) -> (u64, u64) {
        self.sel.map_or((0, 0), |s| (s.zone.start, s.zone.end))
    }

    /// Control-rate update: the shared values, then each lane's.
    fn control(&mut self, m: &Mods<'_>, n: usize, p: &Shared, env: &Env<'_>) {
        let (lfo1, lfo2) = (m.lfo1[n], m.lfo2[n]);
        let menv = self.menv.level();
        let key = f32::from(self.key);
        self.expr_gain += (1.0 + self.expr.pressure - self.expr_gain) * EXPR_GAIN_FOLLOW;
        let mut src = [0.0f32; 8];
        let active = p.mods.is_active();
        if active {
            src[SRC_AMP_ENV] = self.amp.level();
            src[SRC_MOD_ENV] = menv;
            src[SRC_LFO1] = lfo1;
            src[SRC_LFO2] = lfo2;
            src[SRC_VELOCITY] = self.velocity;
            src[SRC_KEY] = (key - 60.0) / 60.0;
            src[SRC_MOD_WHEEL] = p.wheel;
            src[SRC_PRESSURE] = self.expr.pressure;
        }
        let off = |t: u16| if active { p.mods.offset(t, &src) } else { 0.0 };
        let cv_position = clean(m.position[n]) * p.cv_position;
        let slide = self.expr.slide;
        let pos = [
            (p.slots[0].position + off(T_POSITION_A) + cv_position + slide).clamp(0.0, 1.0),
            (p.slots[1].position + off(T_POSITION_B) + cv_position + slide).clamp(0.0, 1.0),
        ];
        let size_ms =
            (p.size_ms * exp2_det(off(T_SIZE) * MOD_SIZE_OCTAVES)).clamp(MIN_SIZE_MS, MAX_SIZE_MS);
        let density = (p.density * exp2_det(off(T_DENSITY) * MOD_SIZE_OCTAVES))
            .clamp(MIN_DENSITY, MAX_DENSITY);
        let spray = (p.spray + off(T_SPRAY) + p.wheel * p.wheel_spray).clamp(0.0, 1.0);
        let pitch = p.bend
            + self.expr.pitch
            + p.fine * 0.01
            + off(T_PITCH) * MOD_PITCH_SEMITONES
            + clean(m.pitch[n]) * p.cv_pitch;
        let sr = p.sample_rate;
        let overlap = (density * size_ms * 0.001 * env.windows.mean_square(p.window) / HANN_POWER)
            .min(p.limit as f32);
        self.ctl = VoiceCtl {
            rate: f64::from(density) / f64::from(sr),
            len: ((size_ms * 0.001 * sr).round() as u32).max(1),
            spray,
            pitch,
            norm: 1.0 / overlap.max(1.0).sqrt(),
            pos,
        };
        // The mix and the level.
        let mix = (p.mix + off(T_MIX)).clamp(0.0, 1.0);
        let level = (1.0 + off(T_LEVEL)).max(0.0) * self.expr_gain;
        let target = [
            (2.0 * (1.0 - mix)).min(1.0) * level,
            (2.0 * mix).min(1.0) * level,
        ];
        if self.gain_fresh {
            self.gain = target;
            self.gain_fresh = false;
        } else {
            // Land exactly on the previous target, then ramp towards the new one.
            self.gain = self.gain_target;
        }
        self.gain_target = target;
        for ((step, gain), want) in self.gain_step.iter_mut().zip(self.gain).zip(target) {
            *step = (want - gain) / CONTROL_INTERVAL as f32;
        }
        let (start, end) = self.window();
        let frames = end.saturating_sub(start).max(1) as f64;
        let cap = env.ring.capture(p.live_ms, sr).max(1) as f64;
        let c = self.ctl;
        let sel = self.sel;
        for (i, lane) in self.lanes.iter_mut().enumerate() {
            let slot = &p.slots[i];
            match lane.engine {
                Engine::Grain | Engine::Spectral | Engine::PitchSync => {
                    let (root, extra) = match (lane.source, sel) {
                        (Source::Sample, Some(s)) => (
                            f32::from(s.zone.root_key),
                            f32::from(s.zone.transpose) + s.zone.tune_cents * 0.01,
                        ),
                        _ => (LIVE_ROOT, 0.0),
                    };
                    lane.ctl = LaneCtl {
                        semis: p.key_track * (key - root) + extra + slot.transpose + c.pitch,
                        position: c.pos[i],
                    };
                    let window = if lane.source == Source::Live {
                        cap
                    } else {
                        frames
                    };
                    lane.scan_step = f64::from(p.scan) / window;
                    lane.scan_phase = lane.scan_phase.rem_euclid(1.0);
                }
                Engine::Wavetable => {
                    let hz = note_to_hz(key + slot.transpose + c.pitch, p.master_cents)
                        .clamp(1.0, 0.45 * sr);
                    lane.inc = f64::from(hz) / f64::from(sr);
                    lane.level = level_for(hz, sr);
                    let target = c.pos[i];
                    lane.pos_step = (target - lane.pos) / CONTROL_INTERVAL as f32;
                    lane.ctl.position = target;
                }
                Engine::Off => {}
            }
        }
        self.filter_control(menv, off(T_CUTOFF), clean(m.cutoff[n]), p);
    }

    /// The filter coefficient target.
    fn filter_control(&mut self, menv: f32, matrix: f32, cv_cutoff: f32, p: &Shared) {
        if !p.filter_on {
            self.filter_ready = false;
            self.g_step = 0.0;
            return;
        }
        let octaves = p.filter_env * 6.0 * menv
            + p.filter_key * (f32::from(self.key) - 60.0) / 12.0
            + matrix * MOD_CUTOFF_OCTAVES
            + p.cv_cutoff * cv_cutoff;
        let cutoff = (p.cutoff * exp2_det(octaves)).clamp(20.0, MAX_CUTOFF_RATIO * p.sample_rate);
        let g = Svf::cutoff_to_g(cutoff, p.sample_rate);
        let snap = !self.filter_ready;
        self.filter_ready = true;
        if snap {
            for flt in &mut self.filters {
                flt.reset();
            }
        }
        // Land exactly on the previous target (no drift), then ramp towards the new one.
        self.g = if snap { g } else { self.g_target };
        self.g_target = g;
        self.g_step = (g - self.g) / CONTROL_INTERVAL as f32;
        if snap || self.g_step == 0.0 {
            for flt in &mut self.filters {
                flt.set_coefficients(self.g, p.k);
            }
        }
    }

    /// The start of a grain or frame of lane `i` in a window, as a fraction of it: the position
    /// plus the scan plus a random spray, folded back into the window.
    fn centre_fraction(&mut self, i: usize) -> f64 {
        let spray_width = f64::from(self.ctl.spray);
        let lane = &mut self.lanes[i];
        let spray = f64::from(lane.rng.next_bipolar()) * 0.5 * spray_width;
        let x = f64::from(lane.ctl.position) + lane.scan_phase;
        let centre = if (0.0..=1.0).contains(&x) {
            x
        } else {
            x.rem_euclid(1.0)
        };
        fold01(centre + spray)
    }

    /// Starts one grain of lane `i` from the window `view`.
    fn spawn(&mut self, i: usize, view: &View<'_, '_>, level: f32, p: &Shared) {
        if view.window < 1.0 {
            return;
        }
        let c = self.ctl;
        let fraction = self.centre_fraction(i);
        let lane = &mut self.lanes[i];
        let random = lane.rng.next_bipolar() * p.random_cents;
        let reverse = lane.rng.next_f32() < p.reverse;
        let pan = (view.pan + p.spread * lane.rng.next_bipolar()).clamp(-1.0, 1.0);
        let ratio = f64::from(exp2_det(
            (lane.ctl.semis + random * 0.01 + p.master_cents * 0.01) / 12.0,
        ))
        .clamp(MIN_STEP, MAX_STEP);
        let start = fit_start(
            fraction * view.window,
            f64::from(c.len) * ratio,
            view.window,
            reverse,
        );
        let step = if reverse { -ratio } else { ratio };
        let (gl, gr) = if view.stereo {
            balance_gains(pan)
        } else {
            pan_gains_mono(pan)
        };
        lane.pool.spawn(GrainParams {
            pos: view.phys(start),
            step,
            len: c.len,
            window: p.window,
            gain: [gl * level, gr * level],
        });
    }

    /// Starts one pitch-synchronous grain of lane `i`: two periods long, centred on a pitch mark
    /// of the source near the lane's position and read at the source's own speed, so the formants
    /// stay; the pitch comes from how often grains start (`ratio` of the source's pitch).
    fn spawn_synchronous(&mut self, i: usize, view: &View<'_, '_>, ratio: f64, p: &Shared) {
        if view.window < 1.0 {
            return;
        }
        let sr = f64::from(p.sample_rate);
        let fraction = self.centre_fraction(i);
        let lane = &mut self.lanes[i];
        let mut centre = fraction * view.window;
        let period = lane.find_period(view, centre, p);
        // Keep the grain and the analysis inside the window.
        let margin = (1.5 * period).max(sr / f64::from(p.psync_low));
        centre = if view.window > 2.0 * margin {
            centre.clamp(margin, view.window - margin)
        } else {
            0.5 * view.window
        };
        let mark = mark_near(view.src, view.phys(centre), period as f32);
        let reverse = lane.rng.next_f32() < p.reverse;
        let pan = (view.pan + p.spread * lane.rng.next_bipolar()).clamp(-1.0, 1.0);
        let (gl, gr) = if view.stereo {
            balance_gains(pan)
        } else {
            pan_gains_mono(pan)
        };
        // A pitch above the source's overlaps the grains more: the level follows.
        let level = view.level / ratio.max(1.0) as f32;
        let len = (2.0 * period).round().max(8.0) as u32;
        let (pos, step) = if reverse {
            (mark + period, -1.0)
        } else {
            (mark - period, 1.0)
        };
        lane.pool.spawn(GrainParams {
            pos,
            step,
            len,
            window: p.window,
            gain: [gl * level, gr * level],
        });
    }

    /// Adds this voice into `out` (two slices of the segment's length, aligned with `m`).
    fn render(&mut self, env: &Env<'_>, out: [&mut [f32]; 2], m: &Mods<'_>, p: &Shared) {
        let [out_l, out_r] = out;
        let mut sample = self.sample_data(env);
        let ring_len = env.ring.len();
        let live = GrainSource::new(&env.ring.l, &env.ring.r, 0, ring_len as u64);
        for n in 0..out_l.len() {
            if self.countdown == 0 {
                self.control(m, n, p, env);
                self.countdown = CONTROL_INTERVAL;
            }
            self.countdown -= 1;
            if p.filter_on && self.g_step != 0.0 {
                self.g += self.g_step;
                for flt in &mut self.filters {
                    flt.set_coefficients(self.g, p.k);
                }
            }
            let (mut xl, mut xr) = (0.0f32, 0.0f32);
            for i in 0..2 {
                let gain = self.gain[i];
                self.gain[i] = gain + self.gain_step[i];
                let (l, r) = self.lane_sample(i, env, &sample, &live, p);
                xl += l * gain;
                xr += r * gain;
            }
            let (mut yl, mut yr) = (flush_denormal(xl), flush_denormal(xr));
            if p.filter_on {
                yl = self.filters[0].process_mode(yl, p.filter_mode);
                yr = self.filters[1].process_mode(yr, p.filter_mode);
                if !(yl.is_finite() && yr.is_finite()) {
                    self.filters.iter_mut().for_each(Svf::reset);
                    (yl, yr) = (0.0, 0.0);
                }
            }
            self.menv.next_sample();
            let amp = self.amp.next_sample();
            let fade = if self.fade_left > 0 {
                self.fade_left as f32 / self.fade_len
            } else {
                1.0
            };
            let g = amp * self.vel_gain * fade;
            out_l[n] += yl * g;
            out_r[n] += yr * g;
            if self.fade_left > 0 {
                self.fade_left -= 1;
                if self.fade_left == 0 {
                    self.amp.reset();
                }
            }
            if !self.amp.is_active() {
                let started = self.pending.take().map(|pe| {
                    let vel7 = velocity_to_7bit(pe.velocity);
                    (env.banks.select(pe.key, vel7), pe)
                });
                match started {
                    Some((sel, pe)) => {
                        self.start(sel, pe.key, pe.velocity, p, env.seed);
                        sample = self.sample_data(env);
                    }
                    None => {
                        self.kill();
                        return;
                    }
                }
            }
        }
    }

    /// The sample window of the voice's zone, if it has a zone and its audio is there.
    fn sample_data<'a>(&mut self, env: &Env<'a>) -> Option<GrainSource<'a>> {
        let sel = self.sel?;
        let data = env.banks.data(sel.src, self.slot)?;
        self.stereo = data.len() >= 2;
        Some(source_of(data, &sel.zone))
    }

    /// One output sample of lane `i`.
    #[inline]
    fn lane_sample(
        &mut self,
        i: usize,
        env: &Env<'_>,
        sample: &Option<GrainSource<'_>>,
        live: &GrainSource<'_>,
        p: &Shared,
    ) -> (f32, f32) {
        self.lanes[i].advance_switch(&p.slots[i], p.switch_step);
        let engine = self.lanes[i].engine;
        let fade = self.lanes[i].fade;
        let (l, r) = match engine {
            Engine::Off => return (0.0, 0.0),
            Engine::Wavetable => {
                let lane = &mut self.lanes[i];
                let table = env
                    .tables
                    .table(usize::from(lane.table).min(TABLE_COUNT - 1));
                lane.pos += lane.pos_step;
                let x =
                    flush_denormal(table.read(lane.level, lane.pos, lane.phase)) * WAVETABLE_LEVEL;
                lane.phase += lane.inc;
                lane.phase -= lane.phase.floor();
                let (gl, gr) = pan_gains_mono(p.slots[i].pan);
                (x * gl, x * gr)
            }
            Engine::Grain | Engine::Spectral | Engine::PitchSync => {
                let view = match self.lanes[i].source {
                    Source::Sample => sample.as_ref().map(|src| View {
                        src,
                        window: src.len() as f64,
                        origin: 0.0,
                        wrap: 0.0,
                        stereo: self.stereo,
                        pan: p.slots[i].pan + self.sel.map_or(0.0, |s| s.zone.pan),
                        level: self.zone_gain,
                    }),
                    Source::Live => {
                        let ring_len = env.ring.len();
                        let cap = env.ring.capture(p.live_ms, p.sample_rate);
                        (cap >= LIVE_MIN_FRAMES && ring_len > 0).then(|| View {
                            src: live,
                            window: cap as f64,
                            origin: env.ring.head as f64 - cap as f64,
                            wrap: ring_len as f64,
                            stereo: true,
                            pan: p.slots[i].pan,
                            level: 1.0,
                        })
                    }
                };
                let Some(view) = view else {
                    return (0.0, 0.0);
                };
                match engine {
                    Engine::Grain => self.grain_tick(i, &view, env, p),
                    Engine::PitchSync => self.synchronous_tick(i, &view, env, p),
                    _ => self.spectral_tick(i, &view, p),
                }
            }
        };
        (l * fade, r * fade)
    }

    /// Runs the clock and the pool of a grain lane one sample.
    #[inline]
    fn grain_tick(
        &mut self,
        i: usize,
        view: &View<'_, '_>,
        env: &Env<'_>,
        p: &Shared,
    ) -> (f32, f32) {
        let rate = self.ctl.rate;
        let level = self.ctl.norm * view.level;
        let lane = &mut self.lanes[i];
        lane.scan_phase += lane.scan_step;
        if lane.clock.tick(rate, p.timing, &mut lane.rng) {
            self.spawn(i, view, level, p);
        }
        let (x, y) = self.lanes[i].pool.process(env.windows, view.src);
        (flush_denormal(x), flush_denormal(y))
    }

    /// Runs a pitch-synchronous lane one sample: a grain starts once per period of the pitch
    /// asked for (the key's, from the source's own).
    #[inline]
    fn synchronous_tick(
        &mut self,
        i: usize,
        view: &View<'_, '_>,
        env: &Env<'_>,
        p: &Shared,
    ) -> (f32, f32) {
        let lane = &mut self.lanes[i];
        lane.scan_phase += lane.scan_step;
        let ratio = f64::from(exp2_det((lane.ctl.semis + p.master_cents * 0.01) / 12.0))
            .clamp(MIN_STEP, MAX_STEP);
        let period = if lane.ps_valid {
            f64::from(lane.ps_period)
        } else {
            f64::from(p.sample_rate) * DEFAULT_PERIOD_S
        };
        lane.ps_phase += ratio / period;
        if lane.ps_phase >= 1.0 {
            lane.ps_phase -= 1.0;
            self.spawn_synchronous(i, view, ratio, p);
        }
        let (x, y) = self.lanes[i].pool.process(env.windows, view.src);
        (flush_denormal(x), flush_denormal(y))
    }

    /// Runs a spectral lane one sample: a new frame every quarter of the frame, each from the
    /// lane's position.
    #[inline]
    fn spectral_tick(&mut self, i: usize, view: &View<'_, '_>, p: &Shared) -> (f32, f32) {
        let lane = &mut self.lanes[i];
        lane.scan_phase += lane.scan_step;
        let Some(frame) = lane.spec.as_ref().map(SpectralLane::frame) else {
            return (0.0, 0.0);
        };
        if lane.spec.as_ref().is_some_and(SpectralLane::needs_frame) && view.window >= 1.0 {
            let fraction = self.centre_fraction(i);
            let lane = &mut self.lanes[i];
            let ratio = f64::from(exp2_det((lane.ctl.semis + p.master_cents * 0.01) / 12.0))
                .clamp(MIN_STEP, MAX_STEP);
            let span = (frame + frame / 4) as f64 * ratio;
            let start = fit_start(
                fraction * view.window - 0.5 * span,
                span,
                view.window,
                false,
            );
            let bin_hz = p.sample_rate / frame as f32;
            let shift = (p.spec_shift_hz / bin_hz).round();
            let params = SpectralParams {
                step: ratio,
                blur: p.spec_blur,
                shift_bins: shift as i32,
            };
            if let Some(spec) = lane.spec.as_mut() {
                spec.synthesize(view.src, view.phys(start), &params);
            }
        }
        let Some(spec) = self.lanes[i].spec.as_mut() else {
            return (0.0, 0.0);
        };
        let x = flush_denormal(spec.next_sample()) * view.level;
        let (gl, gr) = pan_gains_mono(view.pan);
        (x * gl, x * gr)
    }
}

/// The window a grain engine reads: the audio, how many frames the window has, and how its
/// positions map into the audio (the live window sits at `origin` in the ring and wraps at
/// `wrap`; a sample's window is the audio's own).
struct View<'a, 'b> {
    src: &'b GrainSource<'a>,
    window: f64,
    origin: f64,
    wrap: f64,
    stereo: bool,
    pan: f32,
    level: f32,
}

impl View<'_, '_> {
    /// The position in the audio of `pos` frames into the window.
    #[inline]
    fn phys(&self, pos: f64) -> f64 {
        if self.wrap > 0.0 {
            (self.origin + pos).rem_euclid(self.wrap)
        } else {
            pos
        }
    }
}

impl Lane {
    /// The period of the source near `centre` (frames into the window of `view`), analysed
    /// again only when the position has moved a few milliseconds since the last time; the
    /// default period when the sound has none.
    fn find_period(&mut self, view: &View<'_, '_>, centre: f64, p: &Shared) -> f64 {
        let sr = f64::from(p.sample_rate);
        let at = view.phys(centre);
        if self.ps_at.is_nan() || (at - self.ps_at).abs() > PERIOD_REUSE_S * sr {
            let found = period_at(view.src, at, p.sample_rate, p.psync_low, p.psync_high);
            self.ps_at = at;
            self.ps_valid = found.is_some();
            if let Some(period) = found {
                self.ps_period = period;
            }
        }
        if self.ps_valid {
            f64::from(self.ps_period)
        } else {
            sr * DEFAULT_PERIOD_S
        }
    }
}

/// The graintable device.
#[derive(Debug)]
pub struct Graintable {
    values: [f32; PARAM_COUNT],
    shared: Shared,
    voices: Vec<Voice>,
    voice_limit: usize,
    next_order: u64,
    lfo1: Lfo,
    lfo2: Lfo,
    master: Smoother,
    /// Sustain, volume, expression, pressure and the bend range.
    ctl: ControllerState,
    /// Set by `prepare`/`reset`: the next `process` snaps the master gain to its target.
    fresh: bool,
    seed: u64,
    windows: WindowBank,
    tables: &'static WavetableBank,
    builtin: Arc<SampleBuffer>,
    current: Option<SampleMapRef>,
    draining: Option<SampleMapRef>,
    ring: LiveRing,
    /// The peaks of the live input for the panel's position view.
    peaks: PeakFeed,
    /// Whether the device said at the end of its last batch that it is quiescent.
    rest: bool,
}

impl Default for Graintable {
    fn default() -> Self {
        Self::new()
    }
}

impl Graintable {
    /// A graintable with default params and no map (call `prepare` before processing).
    pub fn new() -> Self {
        let mut s = Self {
            values: PARAMS.map(|p| p.default),
            shared: Shared::new(),
            voices: vec![Voice::new(); MAX_VOICES],
            voice_limit: 8,
            next_order: 0,
            lfo1: Lfo::new(derive_seed(0, 0)),
            lfo2: Lfo::new(derive_seed(0, 1)),
            master: Smoother::new(0.0, MASTER_SMOOTH_MS, 48_000.0),
            ctl: ControllerState::new(),
            fresh: true,
            seed: 0,
            windows: WindowBank::new(),
            tables: factory_bank(),
            builtin: builtin_buffer(48_000.0),
            current: None,
            draining: None,
            ring: LiveRing::new(),
            peaks: PeakFeed::new(),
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
        let voices = &mut self.voices;
        let s = &mut self.shared;
        match id {
            P_VOICES => {
                self.voice_limit = (v.round().max(1.0) as usize).min(MAX_VOICES);
                for vc in &mut voices[self.voice_limit..] {
                    vc.pending = None;
                    vc.amp.steal_fade();
                }
            }
            P_MASTER => self
                .master
                .set_target(PARAMS[P_MASTER as usize].db_param_gain(v)),
            P_MIX => s.mix = v,
            P_A_ENGINE => s.slots[0].engine = Engine::from_index(choice(v)),
            P_A_POSITION => s.slots[0].position = v,
            P_A_TABLE => s.slots[0].table = choice(v).min(TABLE_COUNT - 1) as u8,
            P_A_TRANSPOSE => s.slots[0].transpose = v,
            P_A_PAN => s.slots[0].pan = v,
            P_B_ENGINE => s.slots[1].engine = Engine::from_index(choice(v)),
            P_B_POSITION => s.slots[1].position = v,
            P_B_TABLE => s.slots[1].table = choice(v).min(TABLE_COUNT - 1) as u8,
            P_B_TRANSPOSE => s.slots[1].transpose = v,
            P_B_PAN => s.slots[1].pan = v,
            P_DENSITY => s.density = v,
            P_SIZE => s.size_ms = v,
            P_WINDOW => s.window = Window::from_index(choice(v)),
            P_TIMING => s.timing = v,
            P_REVERSE => s.reverse = v,
            P_SPREAD => s.spread = v,
            P_LIMIT => {
                s.limit = (v.round().max(1.0) as usize).min(MAX_GRAINS);
                for vc in voices.iter_mut() {
                    for lane in &mut vc.lanes {
                        lane.pool.set_limit(s.limit);
                    }
                }
            }
            P_SPRAY => s.spray = v,
            P_SCAN => s.scan = v,
            P_LIVE_LENGTH => s.live_ms = v,
            P_FREEZE => self.ring.frozen = v >= 0.5,
            P_KEY_TRACK => s.key_track = v,
            P_FINE => s.fine = v,
            P_RANDOM => s.random_cents = v,
            P_FILTER_ON => s.filter_on = v >= 0.5,
            P_FILTER_MODE => s.filter_mode = FilterMode::from_index(choice(v)),
            P_CUTOFF => s.cutoff = v,
            P_RESONANCE => s.k = 1.0 / Svf::resonance_to_q(v),
            P_FILTER_KEY => s.filter_key = v,
            P_FILTER_ENV => s.filter_env = v,
            P_AMP_A => voices.iter_mut().for_each(|vc| vc.amp.set_attack_ms(v)),
            P_AMP_D => voices.iter_mut().for_each(|vc| vc.amp.set_decay_ms(v)),
            P_AMP_S => voices.iter_mut().for_each(|vc| vc.amp.set_sustain(v)),
            P_AMP_R => voices.iter_mut().for_each(|vc| vc.amp.set_release_ms(v)),
            P_VEL_AMP => s.velocity_amount = v,
            P_MOD_A => voices.iter_mut().for_each(|vc| vc.menv.set_attack_ms(v)),
            P_MOD_D => voices.iter_mut().for_each(|vc| vc.menv.set_decay_ms(v)),
            P_MOD_S => voices.iter_mut().for_each(|vc| vc.menv.set_sustain(v)),
            P_MOD_R => voices.iter_mut().for_each(|vc| vc.menv.set_release_ms(v)),
            P_LFO1_WAVE => self.lfo1.set_shape(LfoShape::from_index(choice(v))),
            P_LFO1_RATE => self.lfo1.set_rate(v, sr),
            P_LFO2_WAVE => self.lfo2.set_shape(LfoShape::from_index(choice(v))),
            P_LFO2_RATE => self.lfo2.set_rate(v, sr),
            P_CV_PITCH => s.cv_pitch = v,
            P_CV_POSITION => s.cv_position = v,
            P_CV_CUTOFF => s.cv_cutoff = v,
            P_CV_LEVEL => s.cv_level_db = v * CV_LEVEL_RANGE_DB,
            P_WHEEL_SPRAY => s.wheel_spray = v,
            P_A_SOURCE => s.slots[0].source = Source::from_index(choice(v)),
            P_B_SOURCE => s.slots[1].source = Source::from_index(choice(v)),
            P_SPEC_BLUR => s.spec_blur = v,
            P_SPEC_SHIFT => s.spec_shift_hz = v,
            P_PSYNC_RANGE => {
                (s.psync_low, s.psync_high) = match choice(v) {
                    0 => (50.0, 250.0),
                    1 => (80.0, 500.0),
                    _ => (150.0, 1_000.0),
                }
            }
            P_BEND_RANGE => {
                self.ctl.set_bend_range(v);
                self.shared.bend = self.ctl.bend_semitones();
            }
            P_MOD_FIRST.. => {
                self.shared.mods.set_param(id, v);
            }
        }
    }

    /// The zone a note plays, or `None` (no sample for the note).
    fn pick(&self, key: u8, velocity: f32) -> Option<Selection> {
        let banks = Banks {
            current: self.current.as_deref(),
            draining: None,
            builtin: &self.builtin,
        };
        banks.select(key, velocity_to_7bit(velocity))
    }

    /// Starts a voice for the note.
    fn note_on(&mut self, key: u8, velocity: f32) {
        self.ctl.note_on(key);
        let sel = self.pick(key, velocity);
        let p = self.shared;
        let order = self.next_order;
        self.next_order += 1;
        let voices = &mut self.voices[..self.voice_limit];
        // A free voice, else steal the oldest started voice (2 ms fade, then the note).
        if let Some(v) = voices.iter_mut().find(|v| !v.is_active()) {
            v.order = order;
            v.start(sel, key, velocity, &p, self.seed);
        } else if let Some(v) = voices.iter_mut().min_by_key(|v| v.order) {
            v.order = order;
            v.steal(Pending { key, velocity });
        }
    }

    fn note_off(&mut self, key: u8) {
        for v in self.voices.iter_mut().filter(|v| v.is_active()) {
            if v.pending.is_some_and(|pe| pe.key == key) {
                v.pending = None;
            } else if v.pending.is_none() && v.key == key {
                v.release();
            }
        }
    }

    fn handle(&mut self, kind: NoteKind) {
        match kind {
            NoteKind::On { key, velocity } => self.note_on(key, velocity),
            NoteKind::Off { key } => {
                if self.ctl.note_off(key) {
                    self.note_off(key);
                }
            }
            NoteKind::AllOff => {
                self.ctl.all_off();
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
                        self.note_off(key);
                    }
                }
                self.shared.bend = self.ctl.bend_semitones();
            }
        }
    }

    /// The conditions of `quiescent` that read the state (see there).
    fn at_rest(&self) -> bool {
        !self
            .voices
            .iter()
            .any(|v| v.is_active() || v.pending.is_some())
            && self.master.is_settled()
            && self.master.value().is_sign_positive()
            && self.master.value().is_finite()
            && self.ctl.gain_settled()
    }
}

impl Device for Graintable {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &DESCRIPTOR
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        let sr = info.sample_rate.hz() as f32;
        self.seed = info.seed;
        self.shared.sample_rate = sr;
        self.shared.switch_step = 1.0 / (SWITCH_FADE_MS * 0.001 * sr).max(1.0);
        self.builtin = builtin_buffer(sr);
        if self.voices.len() < MAX_VOICES {
            self.voices.resize(MAX_VOICES, Voice::new());
        }
        for v in &mut self.voices {
            v.amp.set_sample_rate(sr);
            v.menv.set_sample_rate(sr);
        }
        self.master.set_time(MASTER_SMOOTH_MS, sr);
        self.ctl.set_sample_rate(sr);
        self.lfo1 = Lfo::new(derive_seed(info.seed, 0));
        self.lfo2 = Lfo::new(derive_seed(info.seed, 1));
        self.ring
            .resize(((LIVE_MAX_MS + LIVE_MARGIN_MS) * 0.001 * sr).ceil() as usize);
        self.peaks.set_rate(sr);
        // The spectral engine's frames: one stream per lane, made here (the audio path allocates nothing).
        let spectral = SpectralTables::new(frame_len(sr));
        for v in &mut self.voices {
            for lane in &mut v.lanes {
                lane.spec = Some(SpectralLane::new(&spectral));
            }
        }
        self.apply_all();
        self.reset();
    }

    fn reset(&mut self) {
        self.rest = false;
        for v in &mut self.voices {
            v.kill();
            for f in &mut v.filters {
                f.reset();
            }
            v.filter_ready = false;
        }
        self.next_order = 0;
        self.lfo1.reset();
        self.lfo2.reset();
        let m = self.master.target();
        self.master.set_immediate(m);
        self.fresh = true;
        self.ring.clear();
        self.peaks.restart();
        self.ctl.reset();
        self.shared.bend = 0.0;
        self.shared.wheel = 0.0;
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        self.rest = false;
        let i = id.0 as usize;
        if i < PARAM_COUNT {
            self.values[i] = plain;
            self.apply(id.0, plain);
        }
    }

    fn swap_samples(&mut self, map: Option<SampleMapRef>) -> Option<SampleMapRef> {
        self.rest = false;
        let sr = self.shared.sample_rate;
        // 1. Voices still draining from the draining map are cut, which frees that map.
        for v in &mut self.voices {
            if v.is_active() && v.slot == MapSlot::Draining {
                v.kill();
            }
        }
        let stale = self.draining.take();
        // 2. Voices on the old current map move to the new map or start draining.
        let old = self.current.take();
        let mut drains = false;
        if let Some(old_map) = old.as_deref() {
            for v in self.voices.iter_mut().filter(|v| v.is_active()) {
                let Some(sel) = v.sel else {
                    continue;
                };
                let SrcRef::Map(buffer) = sel.src else {
                    continue;
                };
                if v.slot != MapSlot::Current {
                    continue;
                }
                let target = map.as_deref().and_then(|new_map| {
                    let nz = new_map.zones().get(sel.zone_idx as usize)?;
                    let old_buf = old_map.buffers().get(buffer as usize)?;
                    Arc::ptr_eq(old_buf, new_map.buffer_of(nz)).then_some(Selection {
                        src: SrcRef::Map(nz.buffer),
                        zone_idx: sel.zone_idx,
                        zone: *nz,
                    })
                });
                match target {
                    Some(sel) => v.take(Some(sel)),
                    None => {
                        v.start_drain(sr);
                        drains = true;
                    }
                }
            }
        }
        self.current = map;
        // 3./4. Keep at most one extra map; hand back exactly one (or none).
        if drains || stale.is_some() {
            self.draining = old;
            stale
        } else {
            old
        }
    }

    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        if self.fresh {
            let m = self.master.target();
            self.master.set_immediate(m);
            self.fresh = false;
        }
        self.shared.master_cents = ctx.time.tune_cents;
        // The input goes into the ring first: a grain started in this batch may read all of it.
        let in_l = *ctx.input(IN_L);
        let in_r = if ctx.is_connected(IN_R) {
            *ctx.input(IN_R)
        } else {
            in_l
        };
        self.peaks.push(&in_l, &in_r, self.ring.frozen);
        self.ring.push(&in_l, &in_r);
        let events = ctx.notes_in(NOTES_IN);
        let mut lfo1 = [0.0f32; BATCH];
        let mut lfo2 = [0.0f32; BATCH];
        // Only a sounding voice or a note of this batch reads the LFOs: a batch with neither
        // moves them on without evaluating the shape.
        if crate::shortcuts::enabled()
            && events.is_empty()
            && !self.voices.iter().any(Voice::is_active)
        {
            crate::shortcuts::took(crate::shortcuts::Shortcut::Lfo);
            self.lfo1.skip(BATCH);
            self.lfo2.skip(BATCH);
        } else {
            for (a, b) in lfo1.iter_mut().zip(lfo2.iter_mut()) {
                *a = self.lfo1.next_sample();
                *b = self.lfo2.next_sample();
            }
        }
        let cv_pitch = *ctx.input(PITCH_CV_IN);
        let cv_position = *ctx.input(POSITION_CV_IN);
        let cv_cutoff = *ctx.input(CUTOFF_CV_IN);
        let mut mix = [[0.0f32; BATCH]; 2];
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
                lfo1: &lfo1[start..end],
                lfo2: &lfo2[start..end],
                pitch: &cv_pitch[start..end],
                position: &cv_position[start..end],
                cutoff: &cv_cutoff[start..end],
            };
            let Self {
                voices,
                current,
                draining,
                builtin,
                windows,
                tables,
                ring,
                seed,
                ctl,
                ..
            } = self;
            let env = Env {
                banks: Banks {
                    current: current.as_deref(),
                    draining: draining.as_deref(),
                    builtin,
                },
                windows,
                ring,
                tables,
                seed: *seed,
            };
            let [mix_l, mix_r] = &mut mix;
            for v in voices.iter_mut().filter(|v| v.is_active()) {
                v.expr = ctl.note_expr(v.key);
                v.render(
                    &env,
                    [&mut mix_l[start..end], &mut mix_r[start..end]],
                    &m,
                    &p,
                );
            }
            self.ctl.fill_gain(&mut ctl_gain[start..end]);
            start = end;
        }
        let level_on = ctx.is_connected(LEVEL_CV_IN);
        let cv_level = *ctx.input(LEVEL_CV_IN);
        let [mix_l, mix_r] = &mut mix;
        for (n, (l, r)) in mix_l.iter_mut().zip(mix_r.iter_mut()).enumerate() {
            let mut m = self.master.next_value();
            if level_on {
                m *= crate::cv_in::db_gain(self.shared.cv_level_db, cv_level[n]);
            }
            *l = soft_limit(*l * m);
            *r = soft_limit(*r * m);
            *l *= ctl_gain[n];
            *r *= ctl_gain[n];
        }
        *ctx.output(OUT_L) = mix[0];
        *ctx.output(OUT_R) = mix[1];
        self.rest = self.at_rest();
    }

    /// A graintable is a source while a voice sounds and silent only by state. It rests when no
    /// voice is active or waiting to start, the master gain and the volume and expression gain sit
    /// on their targets and the master gain is a plain positive number (so `+0.0` times it is
    /// `+0.0`; the level CV, when cabled, is silent and scales by exactly one, and the soft limit
    /// and the controller gain map `+0.0` to `+0.0`). A silent batch then moves the two LFOs and
    /// writes silence into the live ring (unless it is frozen), which `idle_advance` does, and
    /// changes nothing else: a note draws what it needs from its own seed. A param change, a reset
    /// and a swap of the map clear it at once; a note and a controller message reach the device as
    /// a batch it runs.
    fn quiescent(&self) -> bool {
        self.rest
    }

    fn idle_advance(&mut self, frames: usize) {
        self.lfo1.skip(frames);
        self.lfo2.skip(frames);
        self.peaks.push_silence(frames, self.ring.frozen);
        self.ring.push_silence(frames);
    }

    fn scope_tap(&self) -> Option<Arc<ScopeTap>> {
        Some(Arc::clone(&self.peaks.tap))
    }
}

#[cfg(test)]
mod tests;
