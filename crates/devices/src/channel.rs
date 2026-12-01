//! `atomik.channel`: one console channel strip.
//!
//! ## Signal flow
//! `in` → input gain/phase → HP/LP filters → dynamics (gate, then compressor)
//! → 4-band EQ → insert send/return → latency adjust → parallel compressor → width → fader → pan
//! → `out`.
//! * `route.dyn_post_eq` swaps dynamics and EQ.
//! * `route.insert_pre` moves the insert point to just after the filters (before dynamics/EQ).
//! * `route.filters_to_sc` takes the HP/LP filters out of the audio path and puts them in the
//!   dynamics side-chain instead.
//! * Mono input: if only one of `in_l`/`in_r` is connected, it feeds both sides (as the line
//!   mixer does).
//!
//! ## Processing stages
//! * Stage 0 (`in_*`, `key_in` → `insert_send_*`): latency-free input → gain/phase → filters
//!   → dynamics/EQ (unless `route.insert_pre`).
//! * Stage 1 (`insert_return_*` → `send*`, `out_*`, `gr_cv_out`): insert return (pass-through
//!   when unconnected or bypassed) → latency adjust → dynamics/EQ (with `route.insert_pre`, using
//!   the `key_in` copy taken in stage 0) → parallel compressor → width → fader → pan.
//! * The signal between the stages lives in preallocated buffers. [`Device::process`] runs
//!   both stages in order (single-call hosts and tests).
//!
//! ## Design choices
//! * **First batch:** after `prepare`/`reset` the first stage 0 snaps every smoother to its
//!   target, so params set before playback start apply from sample 0 (no ramp from defaults).
//! * **Gains** (input, phase, fader, pan, width, mute, sends, section on/off and insert
//!   return switching) are smoothed with [`SMOOTH_MS`] linear ramps: no zipper noise, no clicks.
//!   Section on/off switches crossfade between the dry and processed signal. Routing switches
//!   (`route.*`) and EQ shape switches (`eq.*.bell`) re-route at once.
//! * **Input gain:** −24..+24 dB. **Phase** flips the sign through a smoothed ramp.
//! * **Filters:** 18 dB/oct third-order Butterworth ([`atomik_dsp::PassFilter`]).
//! * **Dynamics** ([`atomik_dsp::Compressor`], [`atomik_dsp::Gate`]): one stereo-linked
//!   side-chain feeds both. The side-chain is `key_in` (mono, used on both sides) when `key.on`
//!   is set *and* `key_in` is connected; otherwise it is the signal entering the dynamics.
//!   Cabling `key_in` in the rack sets `key.on` in the same undo step (the model does it,
//!   not this device); removing the cable leaves the switch as it is.
//!   Compressor attack is [`COMP_ATTACK_MS`] ([`COMP_FAST_ATTACK_MS`] with `comp.fast`), soft
//!   knee [`atomik_dsp::KNEE_DB`] dB, `comp.peak` selects peak instead of the default RMS
//!   detector. Gate attack is [`GATE_ATTACK_MS`] ([`GATE_FAST_ATTACK_MS`] with `gate.fast`).
//!   `gate.range` is the attenuation in dB when closed (the expander's floor).
//! * **Auto make-up** (`comp.auto_makeup`, off by default): while the compressor is on, its
//!   output is raised by the reduction a full-scale steady signal gets, `-threshold · (1 −
//!   1/ratio)` dB (15 dB at the default −20 dB and 4:1), capped at 24 dB, so the compressed
//!   strip peaks about where the uncompressed one did. The gain follows the threshold and
//!   ratio knobs through the 5 ms smoother and acts on the audio only: `gr_cv_out` and the
//!   meters still read the reduction alone. Off, the strip is bit-identical to before.
//! * **Compressor look-ahead** (`comp.lookahead`, 0..[`LOOKAHEAD_MAX_MS`] ms, default 0): the
//!   dynamics section (gate and compressor) delays the audio it processes by that many samples
//!   while the gains are still computed from the signal as it arrives, so the compressor
//!   (and the gate) acts before a peak reaches the output. The delay is real and **reported**
//!   ([`Device::latency_frames`]), so the engine lines the other channels up with this one. It
//!   is applied whenever the look-ahead is above 0, with the section on, off or bypassed, so
//!   the strip does not shift in time when the compressor is switched. Changing the amount
//!   re-reads the line from a different point (a click, like `latency.adjust`). At 0 the strip
//!   is bit-identical to one without the parameter. The detector (`comp.peak`) is the peak
//!   or RMS choice.
//! * **Polarity:** `input.phase` inverts both sides; `input.phase_r` inverts the right side on
//!   top of it, so `input.phase` with `input.phase_r` inverts the left side alone and
//!   `input.phase_r` alone the right side alone. Each side has a 5 ms ramp of its own.
//! * **Section bypass** (`dyn.bypass`, `eq.bypass`): the dynamics (gate and compressor) or the
//!   EQ is taken out of the signal with the same 5 ms crossfade as its on switch, without
//!   losing its settings or its `on` state. The look-ahead delay stays, so the strip keeps its
//!   time alignment. The console's bypass-all switch sets them with the insert effects'
//!   bypass.
//! * **EQ:** RBJ biquads with smoothed parameters. HF and LF are shelves (Q 1/√2, cookbook slope
//!   S = 1) or, with `*.bell`, bells with a fixed Q of [`OUTER_BELL_Q`]. HMF and LMF are bells.
//! * **E mode** (`eq.e_mode`, off by default): every band that is a bell (HMF, LMF, and HF or
//!   LF with their bell switch) gets a proportional Q: the stored Q is multiplied by `1 +
//!   |gain| / 18`, so a small boost or cut stays broad and a large one is focused (the Q
//!   doubles at ±18 dB). Shelves, the frequencies and the gains are unchanged, and a bell at
//!   0 dB is flat either way. The drawn curve ([`atomik_dsp::strip_eq::StripCurve`]) follows
//!   it. Off, the EQ is bit-identical to before.
//! * **Inserts:** `insert_send_*` always carry the signal at the insert point. When either
//!   `insert_return_*` socket is connected (and `insert.bypass` is off) the return replaces the
//!   signal; a single connected return side feeds both sides.
//! * **Width** (mid/side, 0 = mono, 1 = unchanged), then the **fader** (cubic taper,
//!   [`atomik_dsp::fader_gain`]: the param is the 0..1 *position*, unity at 0.75, +7.5 dB at 1),
//!   then the **pan** (constant power, −3.01 dB at centre, `L·cos θ`, `R·sin θ`, as the line
//!   mixer). Pan acts on the main output only.
//! * **Sends** tap the widened signal before the fader (`send{k}.pre`) or after it (default),
//!   before the pan (sends keep the stereo image). `send{k}.level` is in dB with a
//!   [`Taper::Decibel`] taper over −60..+6 dB (the minimum is −∞ / off); a send only sounds when
//!   `send{k}.on`.
//! * **CV inputs** (stage 1; each is the batch mean of the CV, clamped to −1..+1, times its
//!   `*_cv_trim` (−1..+1, default +1), applied through the same 5 ms smoothers; unconnected, the
//!   strip is bit-identical to before):
//!   `fader_cv_in` adds `trim · cv · 24` dB to the fader gain; `pan_cv_in` adds `trim · cv` to
//!   the pan position (clamped to −1..+1); `send{k}_level_cv_in` adds `trim · cv · 66` dB (the
//!   span of the send range) to `send{k}.level`, clamped to −60..+6 dB (−60 is off). A send
//!   whose `send{k}.on` is off stays silent.
//! * **Mute / solo:** `mute` (ignored while `solo` is on, per the §8 contract) and
//!   `internal.solo_silence` silence the main output *and every send, pre-fader included*. The
//!   insert send and the gain-reduction CV are unaffected. `solo` has no other DSP effect.
//! * **VCA feed** (`internal.vca_db`, `internal.vca_mute`, `internal.vca_solo`, set by the app
//!   from the console's VCA groups, never stored): the offset in dB is a multiplier on the fader
//!   gain ([`atomik_dsp::fader_gain_vca`], −60 dB and below is off, exactly 0 dB is the plain
//!   fader, bit for bit) through the same 5 ms smoother; the VCA's mute and solo count as the
//!   strip's own, so solo still beats mute. With the three at their defaults the strip is
//!   bit-identical to one outside any VCA.
//! * **Parallel output** (`parallel_out_l/r`, stage 1): the widened signal before the fader and the
//!   pan, with the mute (and the solo silence) applied, for a parallel channel of the console to
//!   process on its own and play next to the strip. Nothing is written while it is not cabled.
//! * **Follow input** (`follow_in`, a control input): the gain of the bus the strip plays into (see
//!   [`atomik.bus`](crate::bus)). When cabled, the post-fader part of every send is multiplied by
//!   it, sample by sample; the pre-fader part and the main output are untouched. Not cabled, the
//!   strip is bit-identical to one without the input.
//! * **Parallel compressor** (`pcomp.*`, stage 1, after the inserts, the dynamics and the EQ, before
//!   the width, the fader, the pan and the sends): a second [`atomik_dsp::Compressor`] (the one of
//!   the dynamics section, with its own threshold, ratio, attack and release, an RMS detector and
//!   the soft knee) followed by `pcomp.makeup` dB, blended with the dry signal: `out = dry ·
//!   (1 − mix) + compressed · makeup · mix`, so `pcomp.mix` 1 is the compressor alone. It listens
//!   to the signal it processes, or to `key_in` while `pcomp.key` is set and `key_in` is connected
//!   (the key is not delayed by the inserts), and has **no lookahead**, so it adds no latency:
//!   the dry and the compressed signal are sample aligned and the strip reports nothing for it.
//!   The blend is on when `pcomp.on` is set and `pcomp.mix` is above 0; both go through the 5 ms
//!   smoother, so there is no click, and a section that is off (the default) and settled costs
//!   nothing and leaves the signal untouched bit for bit. The compressor starts from a cleared
//!   state whenever the section switches on. `gr_cv_out` and the meters are those of the dynamics
//!   section only. With `pcomp.pre` the compressed copy is taken at the insert send (the signal
//!   the insert chain receives) instead of after the inserts, and blended with the signal after
//!   them: the copy does not pass through the chain, so it is sample aligned with the dry signal
//!   only while the inserts add no latency and `latency.adjust` is 0.
//! * **`latency.adjust`** is a *relative* trim of −[`MAX_LATENCY_ADJUST`]..=
//!   +[`MAX_LATENCY_ADJUST`] samples, default 0:
//!   * **positive `N`:** the channel really delays its signal by `N` samples (at the start of
//!     stage 1, so `out_*` and the sends carry it, the insert send and `gr_cv_out` do not) and
//!     does **not** report it, so it lands `N` samples *later* than the other channels. The
//!     lines start at 100 ms; a longer adjust gets longer ones from the control side before the
//!     adjust is applied ([`Device::reserver`], [`Device::install_spare`]; a longer line starts
//!     silent), and a strip that never received them clamps the delay to the line it has;
//!   * **negative `N`:** no delay; [`Device::latency_frames`] reports `|N|` (phantom latency),
//!     so the engine's PDC delays every other channel instead and this one lands `|N|` samples
//!     *earlier*. The engine clips automatic + adjust at 0.
//! * **`insert.bypass`** replaces the insert return by the insert send (a 5 ms crossfade) and is
//!   **not delay compensated**: a return that comes through a latent effect plays `N` frames
//!   later than the send, and the engine compensates the other channels for it, so bypassing here
//!   lands the strip `N` frames early. The console does not use it for that reason: its bypass
//!   buttons set the `bypass` of the effects in the chain (`atomik_model::inserts_bypassed`), which
//!   keep their own latency.
//! * **`gr_cv_out`:** `1 − g`, where `g` is the combined linear gain of gate × compressor
//!   (0 = no reduction, 0.5 ≈ 6 dB, → 1 when fully closed).
//! * **Analyser tap** (`internal.tap_live`, set by the app while a window shows the strip, never
//!   stored): with the switch on, stage 1 pushes the signal after the EQ, the inserts and the
//!   parallel compressor and before the width, the fader and the pan into a [`ScopeTap`] (a
//!   lock-free ring the UI analyses), so the spectrum is what the strip hears before its level.
//!   The tap is created in `prepare` without a ring: the app makes the ring ([`ScopeTap::reserve`],
//!   or [`ScopeTap::set_live`]) before it turns the switch on, so a strip nobody looks at holds no
//!   ring and the strip never allocates it. With the switch off nothing is written and the strip
//!   is bit-identical to one without a tap.
//! * **Output tap** (the tap's live flag, [`ScopeTap::set_live`], set by the app while a meter
//!   panel shows the strip): with `internal.tap_live` off and the flag on, stage 1 pushes the
//!   strip's output (after the width, the fader, the mute and the pan) into the same ring. The
//!   flag is one relaxed load per batch; with it off nothing is written and the strip is
//!   bit-identical to one without a tap. The pre-fader point of `internal.tap_live` wins when
//!   both are on. A panel can ask for the pre-fader point too ([`ScopeTap::set_pre`]): with the
//!   live flag on and the pre flag on, the same push after the EQ, the inserts and the parallel
//!   compressor is made and the output push is skipped.
//!
//! ## Idle skip
//! A strip that has gone silent is not called ([`Device::quiescent`]): the engine skips each
//! stage whose inputs are silent while the strip is at rest, and [`Device::idle_advance_stage`]
//! does what a silent stage would have done to the state. Each stage rests on its own rule, and
//! a strip that cannot prove a rule cheaply simply never rests while it is broken, so a skipped
//! batch is the processed batch bit for bit:
//! * **Input and fader stage:** the input gains are settled and positive (a negative gain turns
//!   silence into `-0.0`), no CV is cabled and live, the look-ahead is off (its lines are not
//!   watched), and the latency line has taken a ring of silent samples (counted once a batch).
//! * **Filters, EQ, compressor:** each is off and skipped, or on, settled and holding a zero
//!   history ([`atomik_dsp::PassFilter::is_at_rest`], [`atomik_dsp::SmoothedBiquad::is_at_rest`]).
//!   The compressors may still be letting their release stage fall: that is advanced by
//!   [`atomik_dsp::Compressor::skip_silent`], as long as the reduction is already zero. A gate
//!   that is on never rests (it closes on silence and shows it on `gr_cv_out`).
//! * **Parallel compressor, insert, width, fader, mute, pan and sends:** the section is off or
//!   settled, every smoother is settled and non-negative (the hard right pan is a hair below
//!   zero), so the sends, the outputs and the gain reduction are `+0.0`, exactly what the engine
//!   leaves in a skipped stage's outputs.
//! * **Hand-overs:** a skipped first stage zeroes the signal, the key copy and the gain reduction
//!   it hands to the second (which may still run, with a return that sounds); the analyser tap
//!   takes its silent block where the second stage would have pushed it.
//! * **Bus:** the follow input (the gain of the bus above) only scales the sends, so the engine
//!   leaves it out of the silence test ([`Device::idle_ignored_inputs`]); the follow stage runs
//!   every batch while `follow_out` is cabled ([`Device::idle_stage_runs`]).

use crate::bus::S_FOLLOW_OUT;
use crate::cv_in::batch_mean;
use atomik_core::{
    BATCH, ParamDescriptor, ParamId, Taper, Unit, VCA_MAX_DB, VCA_MIN_DB, db_to_gain,
};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, Direction, PrepareInfo, ProcessContext,
    Reserver, ScopeTap, SocketDescriptor, SocketId, SocketKind, Spare,
};
use atomik_dsp::strip_eq::e_mode_q;
use atomik_dsp::{
    BiquadShape, Compressor, DelayLine, Detector, Gate, PassFilter, PassKind, SmoothedBiquad,
    Smoother, fader_gain_vca, pan_constant_power, stereo_width,
};
use std::sync::Arc;

/// Number of effect sends.
pub const SENDS: usize = 8;
/// Longest `latency.adjust` delay in samples (10 s at 48 kHz).
pub const MAX_LATENCY_ADJUST: u32 = 480_000;
/// Delay in samples a strip's `latency.adjust` lines hold from the start (100 ms at 48 kHz);
/// a longer adjust needs lines made by the control side ([`LatencyReserver`]).
const LATENCY_LINE_START: usize = 4_800;

/// The two latency lines a [`LatencyReserver`] made, on their way to a strip.
struct LatencyLines {
    left: DelayLine,
    right: DelayLine,
}

/// Makes the latency lines a strip needs for a `latency.adjust` longer than it holds (control
/// side, see [`atomik_device_sdk::Reserver`]).
struct LatencyReserver {
    /// Longest delay the strip holds, or the last pair asked for, in samples.
    granted: usize,
}

impl Reserver for LatencyReserver {
    fn for_param(&mut self, id: ParamId, plain: f32) -> Option<Spare> {
        if id.0 as usize != P_LATENCY || !plain.is_finite() {
            return None;
        }
        let want = plain.round().clamp(0.0, MAX_LATENCY_ADJUST as f32) as usize;
        if want <= self.granted {
            return None;
        }
        self.granted = want;
        Some(Spare::new(LatencyLines {
            left: DelayLine::new(want),
            right: DelayLine::new(want),
        }))
    }
}

/// Ramp time of every smoothed gain.
pub const SMOOTH_MS: f32 = 5.0;
/// Longest `comp.lookahead` in milliseconds.
pub const LOOKAHEAD_MAX_MS: f32 = 10.0;
/// Compressor attack time constant.
pub const COMP_ATTACK_MS: f32 = 10.0;
/// Compressor attack time constant with `comp.fast`.
pub const COMP_FAST_ATTACK_MS: f32 = 0.5;
/// Gate opening time constant.
pub const GATE_ATTACK_MS: f32 = 1.0;
/// Gate opening time constant with `gate.fast`.
pub const GATE_FAST_ATTACK_MS: f32 = 0.05;
/// Q of the HF/LF bands in bell mode.
pub const OUTER_BELL_Q: f32 = 0.7;
/// Q of the HF/LF bands in shelf mode (cookbook slope S = 1).
pub const SHELF_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

// Const builder mirroring every `ParamDescriptor` field (const fns cannot take a struct
// update with defaults), so it needs one argument per field.
#[allow(clippy::too_many_arguments)]
const fn param(
    id: u32,
    key: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
    taper: Taper,
    unit: Unit,
) -> ParamDescriptor {
    ParamDescriptor {
        id: ParamId(id),
        key,
        name,
        min,
        max,
        default,
        taper,
        unit,
        discrete: false,
    }
}

const fn toggle(id: u32, key: &'static str, name: &'static str, default: f32) -> ParamDescriptor {
    ParamDescriptor {
        id: ParamId(id),
        key,
        name,
        min: 0.0,
        max: 1.0,
        default,
        taper: Taper::Linear,
        unit: Unit::Toggle,
        discrete: true,
    }
}

const fn db(
    id: u32,
    key: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
    d: f32,
) -> ParamDescriptor {
    param(id, key, name, min, max, d, Taper::Linear, Unit::Db)
}

const fn hz(
    id: u32,
    key: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
    d: f32,
) -> ParamDescriptor {
    param(id, key, name, min, max, d, Taper::Exponential, Unit::Hz)
}

const fn ms(
    id: u32,
    key: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
    d: f32,
) -> ParamDescriptor {
    param(id, key, name, min, max, d, Taper::Exponential, Unit::Ms)
}

const fn q(id: u32, key: &'static str, name: &'static str) -> ParamDescriptor {
    param(id, key, name, 0.3, 8.0, 1.0, Taper::Exponential, Unit::None)
}

/// A send level: dB, decibel taper over −60 (= off) .. +6, default 0 dB.
pub(crate) const fn send_level(id: u32, key: &'static str, name: &'static str) -> ParamDescriptor {
    param(id, key, name, -60.0, 6.0, 0.0, Taper::Decibel, Unit::Db)
}

/// The fader position param (0..1 linear position, cubic gain taper, unity at 0.75).
pub(crate) const fn fader(id: u32) -> ParamDescriptor {
    param(
        id,
        "fader",
        "Fader",
        0.0,
        1.0,
        atomik_dsp::FADER_UNITY_POS,
        Taper::Linear,
        Unit::None,
    )
}

/// Pan, −1 (hard left) .. +1 (hard right).
pub(crate) const fn pan(id: u32, key: &'static str, name: &'static str) -> ParamDescriptor {
    param(id, key, name, -1.0, 1.0, 0.0, Taper::Linear, Unit::None)
}

macro_rules! send_params {
    ($k:literal, $base:expr) => {
        [
            toggle(
                $base,
                concat!("send", $k, ".on"),
                concat!("Send ", $k, " on"),
                0.0,
            ),
            send_level(
                $base + 1,
                concat!("send", $k, ".level"),
                concat!("Send ", $k, " level"),
            ),
            toggle(
                $base + 2,
                concat!("send", $k, ".pre"),
                concat!("Send ", $k, " pre"),
                0.0,
            ),
        ]
    };
}

// Param ids (index in `PARAMS`).
const P_INPUT_GAIN: usize = 0;
const P_INPUT_PHASE: usize = 1;
const P_HPF_ON: usize = 2;
const P_HPF_FREQ: usize = 3;
const P_LPF_ON: usize = 4;
const P_LPF_FREQ: usize = 5;
const P_COMP_ON: usize = 6;
const P_COMP_THRESHOLD: usize = 7;
const P_COMP_RATIO: usize = 8;
const P_COMP_RELEASE: usize = 9;
const P_COMP_PEAK: usize = 10;
const P_COMP_FAST: usize = 11;
const P_GATE_ON: usize = 12;
const P_GATE_THRESHOLD: usize = 13;
const P_GATE_RANGE: usize = 14;
const P_GATE_HOLD: usize = 15;
const P_GATE_RELEASE: usize = 16;
const P_GATE_FAST: usize = 17;
const P_GATE_EXPANDER: usize = 18;
const P_KEY_ON: usize = 19;
const P_FILTERS_TO_SC: usize = 20;
const P_EQ_ON: usize = 21;
/// First EQ band param (`eq.hf.gain`); bands are HF, HMF, LMF, LF with 3 params each.
const P_EQ_FIRST: usize = 22;
const P_DYN_POST_EQ: usize = 34;
const P_INSERT_PRE: usize = 35;
const P_INSERT_BYPASS: usize = 36;
/// First send param (`send1.on`); 3 params per send.
const P_SEND_FIRST: usize = 37;
const P_PAN: usize = P_SEND_FIRST + 3 * SENDS;
const P_WIDTH: usize = P_PAN + 1;
const P_FADER: usize = P_PAN + 2;
const P_MUTE: usize = P_PAN + 3;
const P_SOLO: usize = P_PAN + 4;
const P_LATENCY: usize = P_PAN + 5;
const P_SOLO_SILENCE: usize = P_PAN + 6;
/// CV trims (appended after the contract params so every existing id is unchanged).
const P_FADER_TRIM: usize = P_SOLO_SILENCE + 1;
const P_PAN_TRIM: usize = P_SOLO_SILENCE + 2;
/// First send-level CV trim (`send1.level_cv_trim`); one per send.
const P_SEND_TRIM_FIRST: usize = P_SOLO_SILENCE + 3;
/// The VCA feed (`internal.*`: set by the app from the console's VCA groups, never stored):
/// the offset in dB added to the fader, and the linked mute and solo flags.
const P_VCA_DB: usize = P_SEND_TRIM_FIRST + SENDS;
const P_VCA_MUTE: usize = P_VCA_DB + 1;
const P_VCA_SOLO: usize = P_VCA_DB + 2;
/// The parallel compressor, appended last so every existing id is unchanged.
const P_PCOMP_ON: usize = P_VCA_DB + 3;
const P_PCOMP_THRESHOLD: usize = P_PCOMP_ON + 1;
const P_PCOMP_RATIO: usize = P_PCOMP_ON + 2;
const P_PCOMP_ATTACK: usize = P_PCOMP_ON + 3;
const P_PCOMP_RELEASE: usize = P_PCOMP_ON + 4;
const P_PCOMP_MAKEUP: usize = P_PCOMP_ON + 5;
const P_PCOMP_MIX: usize = P_PCOMP_ON + 6;
/// The analyser tap switch (`internal.tap_live`: set by the app while a window shows the strip,
/// never stored): appended last so every existing id is unchanged.
const P_TAP_LIVE: usize = P_PCOMP_ON + 7;
/// Strip upgrades appended after the tap switch so every existing id is unchanged: the
/// compressor look-ahead, the parallel compressor's detector, the right side's polarity and the
/// bypass of the dynamics and the EQ sections.
const P_COMP_LOOKAHEAD: usize = P_TAP_LIVE + 1;
const P_PCOMP_PEAK: usize = P_TAP_LIVE + 2;
const P_PHASE_R: usize = P_TAP_LIVE + 3;
const P_DYN_BYPASS: usize = P_TAP_LIVE + 4;
const P_EQ_BYPASS: usize = P_TAP_LIVE + 5;
/// The parallel compressor's key switch (it listens to `key_in`) and its tap choice (the signal
/// at the insert send instead of the one after the inserts).
const P_PCOMP_KEY: usize = P_TAP_LIVE + 6;
const P_PCOMP_PRE: usize = P_TAP_LIVE + 7;
/// The compressor's automatic make-up gain and the EQ's E mode (proportional Q on the bells),
/// appended after the parallel compressor's tap choice.
const P_COMP_AUTO_MAKEUP: usize = P_TAP_LIVE + 8;
const P_EQ_E_MODE: usize = P_TAP_LIVE + 9;
const PARAM_COUNT: usize = P_TAP_LIVE + 10;

/// Full-scale swing of `fader_cv_in` in dB.
pub(crate) const FADER_CV_DB: f32 = 24.0;
/// Full-scale swing of a send-level CV in dB (the −60..+6 dB range).
const SEND_CV_DB: f32 = 66.0;

/// A bipolar CV amount, −1..+1, default +1.
pub(crate) const fn cv_trim(id: usize, key: &'static str, name: &'static str) -> ParamDescriptor {
    param(
        id as u32,
        key,
        name,
        -1.0,
        1.0,
        1.0,
        Taper::Linear,
        Unit::Percent,
    )
}

macro_rules! send_trims {
    ($($k:literal),*) => {
        [$(cv_trim(
            P_SEND_TRIM_FIRST + $k - 1,
            concat!("send", $k, ".level_cv_trim"),
            concat!("Send ", $k, " level CV trim"),
        )),*]
    };
}

pub(crate) static PARAMS: [ParamDescriptor; PARAM_COUNT] = {
    let head = [
        db(0, "input.gain", "Input gain", -24.0, 24.0, 0.0),
        toggle(1, "input.phase", "Phase invert", 0.0),
        toggle(2, "hpf.on", "HPF on", 0.0),
        hz(3, "hpf.freq", "HPF frequency", 20.0, 2_000.0, 80.0),
        toggle(4, "lpf.on", "LPF on", 0.0),
        hz(5, "lpf.freq", "LPF frequency", 1_000.0, 20_000.0, 12_000.0),
        toggle(6, "comp.on", "Compressor on", 0.0),
        db(7, "comp.threshold", "Comp threshold", -60.0, 0.0, -20.0),
        param(
            8,
            "comp.ratio",
            "Comp ratio",
            1.0,
            20.0,
            4.0,
            Taper::Exponential,
            Unit::None,
        ),
        ms(9, "comp.release", "Comp release", 50.0, 2_000.0, 200.0),
        toggle(10, "comp.peak", "Comp peak", 0.0),
        toggle(11, "comp.fast", "Comp fast attack", 0.0),
        toggle(12, "gate.on", "Gate on", 0.0),
        db(13, "gate.threshold", "Gate threshold", -80.0, 0.0, -50.0),
        db(14, "gate.range", "Gate range", 0.0, 80.0, 40.0),
        param(
            15,
            "gate.hold",
            "Gate hold",
            0.0,
            500.0,
            10.0,
            Taper::Linear,
            Unit::Ms,
        ),
        ms(16, "gate.release", "Gate release", 10.0, 4_000.0, 100.0),
        toggle(17, "gate.fast", "Gate fast attack", 0.0),
        toggle(18, "gate.expander", "Expander", 0.0),
        toggle(19, "key.on", "Key", 0.0),
        toggle(20, "route.filters_to_sc", "Filters to side-chain", 0.0),
        toggle(21, "eq.on", "EQ on", 0.0),
        db(22, "eq.hf.gain", "HF gain", -18.0, 18.0, 0.0),
        hz(23, "eq.hf.freq", "HF frequency", 1_500.0, 16_000.0, 8_000.0),
        toggle(24, "eq.hf.bell", "HF bell", 0.0),
        db(25, "eq.hmf.gain", "HMF gain", -18.0, 18.0, 0.0),
        hz(26, "eq.hmf.freq", "HMF frequency", 500.0, 8_000.0, 2_500.0),
        q(27, "eq.hmf.q", "HMF Q"),
        db(28, "eq.lmf.gain", "LMF gain", -18.0, 18.0, 0.0),
        hz(29, "eq.lmf.freq", "LMF frequency", 80.0, 2_000.0, 500.0),
        q(30, "eq.lmf.q", "LMF Q"),
        db(31, "eq.lf.gain", "LF gain", -18.0, 18.0, 0.0),
        hz(32, "eq.lf.freq", "LF frequency", 30.0, 500.0, 100.0),
        toggle(33, "eq.lf.bell", "LF bell", 0.0),
        toggle(34, "route.dyn_post_eq", "Dynamics after EQ", 0.0),
        toggle(35, "route.insert_pre", "Inserts before dynamics/EQ", 0.0),
        toggle(36, "insert.bypass", "Insert bypass", 0.0),
    ];
    let sends = [
        send_params!("1", 37),
        send_params!("2", 40),
        send_params!("3", 43),
        send_params!("4", 46),
        send_params!("5", 49),
        send_params!("6", 52),
        send_params!("7", 55),
        send_params!("8", 58),
    ];
    let tail = [
        pan(P_PAN as u32, "pan", "Pan"),
        param(
            P_WIDTH as u32,
            "width",
            "Width",
            0.0,
            1.0,
            1.0,
            Taper::Linear,
            Unit::Percent,
        ),
        fader(P_FADER as u32),
        toggle(P_MUTE as u32, "mute", "Mute", 0.0),
        toggle(P_SOLO as u32, "solo", "Solo", 0.0),
        ParamDescriptor {
            discrete: true,
            ..param(
                P_LATENCY as u32,
                "latency.adjust",
                "Latency adjust (samples)",
                -(MAX_LATENCY_ADJUST as f32),
                MAX_LATENCY_ADJUST as f32,
                0.0,
                Taper::Linear,
                Unit::None,
            )
        },
        toggle(
            P_SOLO_SILENCE as u32,
            "internal.solo_silence",
            "Solo silence",
            0.0,
        ),
    ];
    let cv = send_trims!(1, 2, 3, 4, 5, 6, 7, 8);
    let mut out = [tail[0]; PARAM_COUNT];
    let mut i = 0;
    while i < P_SEND_FIRST {
        out[i] = head[i];
        i += 1;
    }
    while i < P_PAN {
        out[i] = sends[(i - P_SEND_FIRST) / 3][(i - P_SEND_FIRST) % 3];
        i += 1;
    }
    while i <= P_SOLO_SILENCE {
        out[i] = tail[i - P_PAN];
        i += 1;
    }
    out[P_FADER_TRIM] = cv_trim(P_FADER_TRIM, "fader_cv_trim", "Fader CV trim");
    out[P_PAN_TRIM] = cv_trim(P_PAN_TRIM, "pan_cv_trim", "Pan CV trim");
    out[P_VCA_DB] = db(
        P_VCA_DB as u32,
        "internal.vca_db",
        "VCA offset",
        VCA_MIN_DB,
        VCA_MAX_DB,
        0.0,
    );
    out[P_VCA_MUTE] = toggle(P_VCA_MUTE as u32, "internal.vca_mute", "VCA mute", 0.0);
    out[P_VCA_SOLO] = toggle(P_VCA_SOLO as u32, "internal.vca_solo", "VCA solo", 0.0);
    out[P_PCOMP_ON] = toggle(P_PCOMP_ON as u32, "pcomp.on", "Parallel comp on", 0.0);
    out[P_PCOMP_THRESHOLD] = db(
        P_PCOMP_THRESHOLD as u32,
        "pcomp.threshold",
        "Parallel comp threshold",
        -60.0,
        0.0,
        -30.0,
    );
    out[P_PCOMP_RATIO] = param(
        P_PCOMP_RATIO as u32,
        "pcomp.ratio",
        "Parallel comp ratio",
        1.0,
        20.0,
        8.0,
        Taper::Exponential,
        Unit::None,
    );
    out[P_PCOMP_ATTACK] = ms(
        P_PCOMP_ATTACK as u32,
        "pcomp.attack",
        "Parallel comp attack",
        0.1,
        100.0,
        10.0,
    );
    out[P_PCOMP_RELEASE] = ms(
        P_PCOMP_RELEASE as u32,
        "pcomp.release",
        "Parallel comp release",
        20.0,
        2_000.0,
        150.0,
    );
    out[P_PCOMP_MAKEUP] = db(
        P_PCOMP_MAKEUP as u32,
        "pcomp.makeup",
        "Parallel comp makeup",
        0.0,
        24.0,
        6.0,
    );
    out[P_PCOMP_MIX] = param(
        P_PCOMP_MIX as u32,
        "pcomp.mix",
        "Parallel comp mix",
        0.0,
        1.0,
        0.5,
        Taper::Linear,
        Unit::Percent,
    );
    out[P_TAP_LIVE] = toggle(P_TAP_LIVE as u32, "internal.tap_live", "Analyser tap", 0.0);
    out[P_COMP_LOOKAHEAD] = param(
        P_COMP_LOOKAHEAD as u32,
        "comp.lookahead",
        "Comp look-ahead",
        0.0,
        LOOKAHEAD_MAX_MS,
        0.0,
        Taper::Linear,
        Unit::Ms,
    );
    out[P_PCOMP_PEAK] = toggle(P_PCOMP_PEAK as u32, "pcomp.peak", "Parallel comp peak", 0.0);
    out[P_PHASE_R] = toggle(P_PHASE_R as u32, "input.phase_r", "Phase invert R", 0.0);
    out[P_DYN_BYPASS] = toggle(P_DYN_BYPASS as u32, "dyn.bypass", "Dynamics bypass", 0.0);
    out[P_EQ_BYPASS] = toggle(P_EQ_BYPASS as u32, "eq.bypass", "EQ bypass", 0.0);
    out[P_PCOMP_KEY] = toggle(P_PCOMP_KEY as u32, "pcomp.key", "Parallel comp key", 0.0);
    out[P_PCOMP_PRE] = toggle(
        P_PCOMP_PRE as u32,
        "pcomp.pre",
        "Parallel comp pre-insert",
        0.0,
    );
    out[P_COMP_AUTO_MAKEUP] = toggle(
        P_COMP_AUTO_MAKEUP as u32,
        "comp.auto_makeup",
        "Comp auto make-up",
        0.0,
    );
    out[P_EQ_E_MODE] = toggle(P_EQ_E_MODE as u32, "eq.e_mode", "EQ E mode", 0.0);
    let mut k = 0;
    while k < SENDS {
        out[P_SEND_TRIM_FIRST + k] = cv[k];
        k += 1;
    }
    out
};

pub(crate) const fn socket(
    id: u16,
    key: &'static str,
    name: &'static str,
    kind: SocketKind,
    direction: Direction,
) -> SocketDescriptor {
    SocketDescriptor {
        id: SocketId(id),
        key,
        name,
        kind,
        direction,
    }
}

const fn audio_in(id: u16, key: &'static str, name: &'static str) -> SocketDescriptor {
    socket(id, key, name, SocketKind::Audio, Direction::Input)
}

const fn audio_out(id: u16, key: &'static str, name: &'static str) -> SocketDescriptor {
    socket(id, key, name, SocketKind::Audio, Direction::Output)
}

macro_rules! send_sockets {
    ($k:literal, $base:expr) => {
        [
            audio_out($base, concat!("send", $k, "_l"), concat!("Send ", $k, " L")),
            audio_out(
                $base + 1,
                concat!("send", $k, "_r"),
                concat!("Send ", $k, " R"),
            ),
        ]
    };
}

pub(crate) const S_IN_L: u16 = 0;
pub(crate) const S_IN_R: u16 = 1;
const S_KEY: u16 = 2;
const S_INSERT_SEND_L: u16 = 3;
const S_INSERT_SEND_R: u16 = 4;
const S_INSERT_RETURN_L: u16 = 5;
const S_INSERT_RETURN_R: u16 = 6;
const S_SEND_FIRST: u16 = 7;
const S_OUT_L: u16 = S_SEND_FIRST + 2 * SENDS as u16;
const S_OUT_R: u16 = S_OUT_L + 1;
const S_GR: u16 = S_OUT_L + 2;
const S_FADER_CV: u16 = S_GR + 1;
const S_PAN_CV: u16 = S_GR + 2;
/// First send-level CV input (`send1_level_cv_in`); one per send.
const S_SEND_CV_FIRST: u16 = S_GR + 3;
/// `parallel_out_l/r`: the signal after the width, before the fader and the pan (and after the
/// mute), for the parallel channels of the console.
const S_PARALLEL_L: u16 = S_SEND_CV_FIRST + SENDS as u16;
const S_PARALLEL_R: u16 = S_PARALLEL_L + 1;
/// `follow_in` (a control input): the gain of the bus this strip plays into, which scales the
/// post-fader sends (see the module docs). On the bus it is also the gain of the bus above.
pub(crate) const S_FOLLOW_IN: u16 = S_PARALLEL_R + 1;
pub(crate) const SOCKET_COUNT: usize = S_FOLLOW_IN as usize + 1;

const fn cv_in(id: u16, key: &'static str, name: &'static str) -> SocketDescriptor {
    socket(id, key, name, SocketKind::Cv, Direction::Input)
}

macro_rules! send_cv_sockets {
    ($($k:literal),*) => {
        [$(cv_in(
            S_SEND_CV_FIRST + $k - 1,
            concat!("send", $k, "_level_cv_in"),
            concat!("Send ", $k, " level CV"),
        )),*]
    };
}

pub(crate) static SOCKETS: [SocketDescriptor; SOCKET_COUNT] = {
    let head = [
        audio_in(S_IN_L, "in_l", "In L"),
        audio_in(S_IN_R, "in_r", "In R"),
        audio_in(S_KEY, "key_in", "Key in"),
        audio_out(S_INSERT_SEND_L, "insert_send_l", "Insert send L"),
        audio_out(S_INSERT_SEND_R, "insert_send_r", "Insert send R"),
        audio_in(S_INSERT_RETURN_L, "insert_return_l", "Insert return L"),
        audio_in(S_INSERT_RETURN_R, "insert_return_r", "Insert return R"),
    ];
    let sends = [
        send_sockets!("1", 7),
        send_sockets!("2", 9),
        send_sockets!("3", 11),
        send_sockets!("4", 13),
        send_sockets!("5", 15),
        send_sockets!("6", 17),
        send_sockets!("7", 19),
        send_sockets!("8", 21),
    ];
    let tail = [
        audio_out(S_OUT_L, "out_l", "Out L"),
        audio_out(S_OUT_R, "out_r", "Out R"),
        socket(
            S_GR,
            "gr_cv_out",
            "Gain reduction CV",
            SocketKind::Cv,
            Direction::Output,
        ),
    ];
    let cv = send_cv_sockets!(1, 2, 3, 4, 5, 6, 7, 8);
    let mut out = [tail[0]; SOCKET_COUNT];
    let mut i = 0;
    while i < S_SEND_FIRST as usize {
        out[i] = head[i];
        i += 1;
    }
    while i < S_OUT_L as usize {
        let k = i - S_SEND_FIRST as usize;
        out[i] = sends[k / 2][k % 2];
        i += 1;
    }
    while i <= S_GR as usize {
        out[i] = tail[i - S_OUT_L as usize];
        i += 1;
    }
    out[S_FADER_CV as usize] = cv_in(S_FADER_CV, "fader_cv_in", "Fader CV");
    out[S_PAN_CV as usize] = cv_in(S_PAN_CV, "pan_cv_in", "Pan CV");
    out[S_PARALLEL_L as usize] = audio_out(S_PARALLEL_L, "parallel_out_l", "Parallel out L");
    out[S_PARALLEL_R as usize] = audio_out(S_PARALLEL_R, "parallel_out_r", "Parallel out R");
    out[S_FOLLOW_IN as usize] = cv_in(S_FOLLOW_IN, "follow_in", "Follow in");
    let mut k = 0;
    while k < SENDS {
        out[S_SEND_CV_FIRST as usize + k] = cv[k];
        k += 1;
    }
    out
};

/// Processing stage of each socket: stage 0 ends at the insert send, stage 1 starts
/// at the insert return.
pub(crate) static STAGES: [u8; SOCKET_COUNT] = {
    let mut st = [1u8; SOCKET_COUNT];
    st[S_IN_L as usize] = 0;
    st[S_IN_R as usize] = 0;
    st[S_KEY as usize] = 0;
    st[S_INSERT_SEND_L as usize] = 0;
    st[S_INSERT_SEND_R as usize] = 0;
    st
};

/// Static description of the channel strip.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    stages: &STAGES,
    type_id: "atomik.channel",
    name: "Console Channel",
    kind: DeviceKind::Mixer,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// Factory registering [`Channel`].
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: &DESCRIPTOR,
        create: || Box::new(Channel::new()),
    }
}

/// One stereo block.
type Block = [f32; BATCH];

/// What a switchable section does this block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Fully off: skip.
    Skip,
    /// Running.
    Active,
    /// Just switched on: clear the section's state, then run.
    Fresh,
}

/// The on/off crossfade of a processing section (dry ↔ processed, [`SMOOTH_MS`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Section {
    mix: Smoother,
    active: bool,
}

impl Section {
    pub(crate) fn new(sample_rate: f32) -> Self {
        Self {
            mix: Smoother::new(0.0, SMOOTH_MS, sample_rate),
            active: false,
        }
    }

    pub(crate) fn set_on(&mut self, on: bool) {
        self.mix.set_target(if on { 1.0 } else { 0.0 });
    }

    pub(crate) fn set_time(&mut self, sample_rate: f32) {
        self.mix.set_time(SMOOTH_MS, sample_rate);
    }

    pub(crate) fn snap(&mut self) {
        let t = self.mix.target();
        self.mix.set_immediate(t);
        self.active = t > 0.0;
    }

    /// Decides what to do this block.
    pub(crate) fn begin(&mut self) -> Step {
        let on = self.mix.target() > 0.0;
        if on && !self.active {
            self.active = true;
            return Step::Fresh;
        }
        if self.active && !on && self.mix.is_settled() {
            self.active = false;
        }
        if self.active {
            Step::Active
        } else {
            Step::Skip
        }
    }

    /// Next crossfade value (0 = dry, 1 = processed).
    #[inline]
    pub(crate) fn next(&mut self) -> f32 {
        self.mix.next_value()
    }

    /// The state a silent block leaves alone: `Some(false)` while the section is off and
    /// skipped, `Some(true)` while it is on and its crossfade has arrived; `None` while it is
    /// changing (a ramp, or a switch that [`Section::begin`] has not acted on yet).
    pub(crate) fn steady(&self) -> Option<bool> {
        match (self.active, self.mix.target() > 0.0) {
            (false, false) => Some(false),
            (true, true) if self.mix.is_settled() => Some(true),
            _ => None,
        }
    }
}

/// Runs a stereo filter section in place with its on/off crossfade.
fn run_filter(f: &mut PassFilter, sec: &mut Section, l: &mut Block, r: &mut Block) {
    match sec.begin() {
        Step::Skip => return,
        Step::Fresh => f.reset(),
        Step::Active => {}
    }
    for (a, b) in l.iter_mut().zip(r.iter_mut()) {
        let m = sec.next();
        let (fa, fb) = f.process(*a, *b);
        *a += (fa - *a) * m;
        *b += (fb - *b) * m;
    }
}

/// Samples the look-ahead lines hold at `sample_rate`.
fn look_line_len(sample_rate: f32) -> usize {
    (LOOKAHEAD_MAX_MS * 0.001 * sample_rate).ceil() as usize + 1
}

/// Smoother at `v` with the strip's ramp time.
pub(crate) fn smoother(v: f32, sample_rate: f32) -> Smoother {
    Smoother::new(v, SMOOTH_MS, sample_rate)
}

/// Jumps a smoother to its target.
pub(crate) fn snap(s: &mut Smoother) {
    let t = s.target();
    s.set_immediate(t);
}

/// True when a smoother rests at exactly zero.
pub(crate) fn is_silent(s: &Smoother) -> bool {
    s.is_settled() && s.value() == 0.0
}

/// Linear gain of a `send{k}.level`-style dB param (−60 dB = off).
pub(crate) fn send_gain(db: f32) -> f32 {
    PARAMS[P_SEND_FIRST + 1].db_param_gain(db)
}

/// The channel strip device.
#[derive(Debug, Clone)]
pub struct Channel {
    /// The descriptor this strip reports: the channel's, or the output bus's (same DSP and
    /// params, a summing stereo input in place of `in_l`/`in_r`).
    descriptor: &'static DeviceDescriptor,
    /// Stages ahead of the channel's two: 0 for a channel, 1 for the bus (its follow gain).
    lead: u8,
    values: [f32; PARAM_COUNT],
    sample_rate: f32,
    /// Real delay from a positive `latency.adjust` (not reported).
    latency: u32,
    /// Reported-only latency from a negative `latency.adjust` (no delay).
    phantom_latency: u32,
    delay_l: DelayLine,
    delay_r: DelayLine,
    input: Smoother,
    /// The input gain of the right side (the polarity of the right side can differ).
    input_r: Smoother,
    /// Compressor look-ahead: the delay of the dynamics section in samples, and its lines.
    look: u32,
    look_l: DelayLine,
    look_r: DelayLine,
    hpf: PassFilter,
    lpf: PassFilter,
    hpf_on: Section,
    lpf_on: Section,
    comp: Compressor,
    /// The compressor's make-up gain: 1 unless `comp.auto_makeup` is on, then the gain that
    /// brings a full-scale signal back to full scale (from the threshold and the ratio).
    comp_makeup: Smoother,
    gate: Gate,
    comp_on: Section,
    gate_on: Section,
    eq: [SmoothedBiquad; 4],
    eq_on: Section,
    /// The parallel compressor, its blend (`pcomp.mix` while on, else 0) and its makeup gain.
    pcomp: Compressor,
    pcomp_mix: Smoother,
    pcomp_makeup: Smoother,
    /// The blend is running (it is skipped while off and settled).
    pcomp_active: bool,
    insert: Smoother,
    width: Smoother,
    fader: Smoother,
    pan_l: Smoother,
    pan_r: Smoother,
    audible: Smoother,
    send_pre: [Smoother; SENDS],
    send_post: [Smoother; SENDS],
    /// CV targets are currently overriding the smoothers: fader, pan, sends 1..8.
    cv_live: [bool; 2 + SENDS],
    /// Stage-0 → stage-1 hand-over: the signal at the insert point.
    mid: (Block, Block),
    /// Copy of `key_in` from stage 0 (stage 1 runs the dynamics with `route.insert_pre`).
    key: Block,
    key_active: bool,
    /// The parallel compressor listens to the `key_in` copy (`pcomp.key` and `key_in` cabled).
    pcomp_key_active: bool,
    /// Insert routing latched in stage 0 for stage 1.
    insert_pre: bool,
    /// Dynamics gain-reduction CV, written in stage 1.
    gr: Block,
    /// Set by `prepare`/`reset`: the next stage 0 snaps every smoother to its target, so params
    /// set before the first batch apply at once instead of ramping from the defaults.
    fresh: bool,
    /// Like `fresh`, for the insert crossfade: its target (return connected or not) is only
    /// known in stage 1, so the first insert return after `prepare`/`reset` snaps it there.
    fresh_insert: bool,
    /// The analyser ring (allocated in `prepare`): written with the signal after the EQ and
    /// before the fader while `internal.tap_live` is on.
    tap: Option<Arc<ScopeTap>>,
    /// How many zero samples have been written to the latency lines in a row (every sample of
    /// the signal that went in was bitwise `+0.0`), counted a batch at a time and saturating;
    /// `usize::MAX` for lines that were just cleared. The ring holds only zeros once this
    /// reaches its length.
    delay_quiet: usize,
    /// The bus's `follow_out` was cabled the last time its follow stage ran: that stage then
    /// publishes the bus gain every batch, also while the rest of the strip is skipped.
    follow_live: bool,
}

impl Default for Channel {
    fn default() -> Self {
        Self::new()
    }
}

impl Channel {
    /// A channel with default params (call `prepare` before processing). Allocates the
    /// latency-adjust delay lines.
    pub fn new() -> Self {
        Self::with_descriptor(&DESCRIPTOR)
    }

    /// A strip reporting `descriptor`, which must share this module's param table, stages
    /// and socket ids (the output bus does: sockets 0 and 1 are its summing input).
    pub(crate) fn with_descriptor(descriptor: &'static DeviceDescriptor) -> Self {
        let sr = 48_000.0;
        let mut values = [0.0; PARAM_COUNT];
        for (v, p) in values.iter_mut().zip(PARAMS.iter()) {
            *v = p.default;
        }
        let sm = smoother(0.0, sr);
        let band = |shape| SmoothedBiquad::new(shape, 1_000.0, 1.0, 0.0, sr);
        let mut c = Self {
            descriptor,
            lead: descriptor.stage_count().saturating_sub(2),
            values,
            sample_rate: sr,
            latency: 0,
            phantom_latency: 0,
            delay_l: DelayLine::new(LATENCY_LINE_START),
            delay_r: DelayLine::new(LATENCY_LINE_START),
            input: sm,
            input_r: sm,
            look: 0,
            look_l: DelayLine::new(look_line_len(sr)),
            look_r: DelayLine::new(look_line_len(sr)),
            hpf: PassFilter::new(PassKind::Highpass, 80.0, sr),
            lpf: PassFilter::new(PassKind::Lowpass, 12_000.0, sr),
            hpf_on: Section::new(sr),
            lpf_on: Section::new(sr),
            comp: Compressor::new(sr),
            comp_makeup: smoother(1.0, sr),
            gate: Gate::new(sr),
            comp_on: Section::new(sr),
            gate_on: Section::new(sr),
            eq: [
                band(BiquadShape::HighShelf),
                band(BiquadShape::Peaking),
                band(BiquadShape::Peaking),
                band(BiquadShape::LowShelf),
            ],
            eq_on: Section::new(sr),
            pcomp: Compressor::new(sr),
            pcomp_mix: sm,
            pcomp_makeup: sm,
            pcomp_active: false,
            insert: sm,
            width: sm,
            fader: sm,
            pan_l: sm,
            pan_r: sm,
            audible: sm,
            send_pre: [sm; SENDS],
            send_post: [sm; SENDS],
            cv_live: [false; 2 + SENDS],
            mid: ([0.0; BATCH], [0.0; BATCH]),
            key: [0.0; BATCH],
            key_active: false,
            pcomp_key_active: false,
            insert_pre: false,
            gr: [0.0; BATCH],
            fresh: true,
            fresh_insert: true,
            tap: None,
            follow_live: false,
            delay_quiet: usize::MAX,
        };
        for i in 0..PARAM_COUNT {
            c.apply(i);
        }
        c.reset();
        c
    }

    fn on(&self, i: usize) -> bool {
        self.values[i] >= 0.5
    }

    /// Sets the compressor's make-up target: 1 (none) unless `comp.auto_makeup` is on, then the
    /// gain reduction a full-scale steady signal gets, `-threshold · (1 − 1/ratio)` dB, capped at
    /// 24 dB, so the compressed strip peaks where the uncompressed one did.
    fn apply_comp_makeup(&mut self) {
        let db = if self.on(P_COMP_AUTO_MAKEUP) {
            let ratio = self.values[P_COMP_RATIO].max(1.0);
            (-self.values[P_COMP_THRESHOLD] * (1.0 - 1.0 / ratio)).clamp(0.0, 24.0)
        } else {
            0.0
        };
        self.comp_makeup.set_target(db_to_gain(db));
    }

    /// Sets the shape and the Q of EQ band `b` (HF, HMF, LMF, LF) from its params. An outer
    /// band is a shelf (Q [`SHELF_Q`]) or, with its bell switch, a bell (Q [`OUTER_BELL_Q`]); a
    /// middle band is a bell with its `q` param. In E mode every bell's Q follows its gain
    /// ([`atomik_dsp::strip_eq::e_mode_q`]); off, the Q is the stored one, bit for bit.
    fn refresh_band(&mut self, b: usize) {
        let base = P_EQ_FIRST + 3 * b;
        let outer = b == 0 || b == 3;
        let bell = !outer || self.values[base + 2] >= 0.5;
        let q = if !outer {
            self.values[base + 2]
        } else if bell {
            OUTER_BELL_Q
        } else {
            SHELF_Q
        };
        let q = if bell && self.on(P_EQ_E_MODE) {
            e_mode_q(f64::from(q), f64::from(self.values[base])) as f32
        } else {
            q
        };
        let band = &mut self.eq[b];
        if outer {
            let shelf = if b == 0 {
                BiquadShape::HighShelf
            } else {
                BiquadShape::LowShelf
            };
            band.set_shape(if bell { BiquadShape::Peaking } else { shelf });
        }
        band.set_q(q);
    }

    /// Pushes param `i` into the DSP state (RT-safe).
    fn apply(&mut self, i: usize) {
        let v = self.values[i];
        match i {
            P_INPUT_GAIN | P_INPUT_PHASE | P_PHASE_R => {
                let sign = if self.on(P_INPUT_PHASE) { -1.0 } else { 1.0 };
                let sign_r = if self.on(P_PHASE_R) { -sign } else { sign };
                let gain = db_to_gain(self.values[P_INPUT_GAIN]);
                self.input.set_target(sign * gain);
                self.input_r.set_target(sign_r * gain);
            }
            P_HPF_ON => self.hpf_on.set_on(self.on(i)),
            P_HPF_FREQ => self.hpf.set_freq(v),
            P_LPF_ON => self.lpf_on.set_on(self.on(i)),
            P_LPF_FREQ => self.lpf.set_freq(v),
            P_COMP_ON | P_DYN_BYPASS => {
                self.comp_on
                    .set_on(self.on(P_COMP_ON) && !self.on(P_DYN_BYPASS));
                self.gate_on
                    .set_on(self.on(P_GATE_ON) && !self.on(P_DYN_BYPASS));
            }
            P_COMP_LOOKAHEAD => {
                let frames = (v.clamp(0.0, LOOKAHEAD_MAX_MS) * 0.001 * self.sample_rate).round();
                self.look = (frames as u32).min(self.look_l.max_delay() as u32);
            }
            P_COMP_THRESHOLD => {
                self.comp.set_threshold_db(v);
                self.apply_comp_makeup();
            }
            P_COMP_RATIO => {
                self.comp.set_ratio(v);
                self.apply_comp_makeup();
            }
            P_COMP_AUTO_MAKEUP => self.apply_comp_makeup(),
            P_COMP_RELEASE => self.comp.set_release_ms(v),
            P_COMP_PEAK => self.comp.set_detector(if self.on(i) {
                Detector::Peak
            } else {
                Detector::Rms
            }),
            P_COMP_FAST => self.comp.set_attack_ms(if self.on(i) {
                COMP_FAST_ATTACK_MS
            } else {
                COMP_ATTACK_MS
            }),
            P_GATE_ON => self.gate_on.set_on(self.on(i) && !self.on(P_DYN_BYPASS)),
            P_GATE_THRESHOLD => self.gate.set_threshold_db(v),
            P_GATE_RANGE => self.gate.set_range_db(v),
            P_GATE_HOLD => self.gate.set_hold_ms(v),
            P_GATE_RELEASE => self.gate.set_release_ms(v),
            P_GATE_FAST => self.gate.set_attack_ms(if self.on(i) {
                GATE_FAST_ATTACK_MS
            } else {
                GATE_ATTACK_MS
            }),
            P_GATE_EXPANDER => self.gate.set_expander(self.on(i)),
            P_EQ_ON | P_EQ_BYPASS => self.eq_on.set_on(self.on(P_EQ_ON) && !self.on(P_EQ_BYPASS)),
            P_PCOMP_PEAK => self.pcomp.set_detector(if self.on(i) {
                Detector::Peak
            } else {
                Detector::Rms
            }),
            P_PCOMP_ON | P_PCOMP_MIX => self.pcomp_mix.set_target(if self.on(P_PCOMP_ON) {
                self.values[P_PCOMP_MIX].clamp(0.0, 1.0)
            } else {
                0.0
            }),
            P_PCOMP_THRESHOLD => self.pcomp.set_threshold_db(v),
            P_PCOMP_RATIO => self.pcomp.set_ratio(v),
            P_PCOMP_ATTACK => self.pcomp.set_attack_ms(v),
            P_PCOMP_RELEASE => self.pcomp.set_release_ms(v),
            P_PCOMP_MAKEUP => self.pcomp_makeup.set_target(db_to_gain(v)),
            _ if (P_EQ_FIRST..P_EQ_FIRST + 12).contains(&i) => {
                let b = (i - P_EQ_FIRST) / 3;
                match (i - P_EQ_FIRST) % 3 {
                    0 => self.eq[b].set_gain_db(v),
                    1 => self.eq[b].set_freq(v),
                    _ => {}
                }
                self.refresh_band(b);
            }
            P_EQ_E_MODE => (0..4).for_each(|b| self.refresh_band(b)),
            _ if (P_SEND_FIRST..P_PAN).contains(&i) => {
                self.set_send_target((i - P_SEND_FIRST) / 3, 0.0);
            }
            P_PAN => {
                let (l, r) = pan_constant_power(v);
                self.pan_l.set_target(l);
                self.pan_r.set_target(r);
            }
            P_WIDTH => self.width.set_target(v),
            P_FADER | P_VCA_DB => self
                .fader
                .set_target(fader_gain_vca(self.values[P_FADER], self.values[P_VCA_DB])),
            P_MUTE | P_SOLO | P_SOLO_SILENCE | P_VCA_MUTE | P_VCA_SOLO => {
                // A VCA's solo counts as the strip's own, and its mute likewise; solo still
                // beats mute, as it does for the strip's own flags.
                let soloed = self.on(P_SOLO) || self.on(P_VCA_SOLO);
                let muted = (self.on(P_MUTE) || self.on(P_VCA_MUTE)) && !soloed;
                let silent = muted || self.on(P_SOLO_SILENCE);
                self.audible.set_target(if silent { 0.0 } else { 1.0 });
            }
            P_LATENCY => {
                let n = v
                    .round()
                    .clamp(-(MAX_LATENCY_ADJUST as f32), MAX_LATENCY_ADJUST as f32);
                // Positive: a real delay, not reported. Negative: no delay, reported as
                // phantom latency so the engine's PDC delays every other channel instead.
                self.latency = n.max(0.0) as u32;
                // The lines are as long as the memory the reserver made (see `install_spare`);
                // a delay beyond them is clamped to their length until a longer pair arrives.
                self.phantom_latency = (-n).max(0.0) as u32;
            }
            // Routing switches, key and insert bypass are read in `process`.
            _ => {}
        }
    }

    /// Sets the pre/post targets of send `k` from its params, with `cv_db` added to the level.
    fn set_send_target(&mut self, k: usize, cv_db: f32) {
        let base = P_SEND_FIRST + 3 * k;
        let g = if self.on(base) {
            send_gain(self.values[base + 1] + cv_db)
        } else {
            0.0
        };
        let pre = self.on(base + 2);
        self.send_pre[k].set_target(if pre { g } else { 0.0 });
        self.send_post[k].set_target(if pre { 0.0 } else { g });
    }

    /// Applies the CV inputs (once per batch, stage 1) on top of the knob values. A CV that
    /// is not connected leaves the knob targets alone (restored once when it is unplugged).
    fn apply_cv(&mut self, ctx: &ProcessContext<'_>) {
        let cv_of = |s: u16| {
            ctx.is_connected(SocketId(s))
                .then(|| batch_mean(ctx.input(SocketId(s))))
        };
        match cv_of(S_FADER_CV) {
            Some(cv) => {
                let db = self.values[P_FADER_TRIM] * cv * FADER_CV_DB;
                let g =
                    fader_gain_vca(self.values[P_FADER], self.values[P_VCA_DB]) * db_to_gain(db);
                self.fader.set_target(g);
                self.cv_live[0] = true;
            }
            None if self.cv_live[0] => {
                self.cv_live[0] = false;
                self.apply(P_FADER);
            }
            None => {}
        }
        match cv_of(S_PAN_CV) {
            Some(cv) => {
                let p = self.values[P_PAN] + self.values[P_PAN_TRIM] * cv;
                let (l, r) = pan_constant_power(p);
                self.pan_l.set_target(l);
                self.pan_r.set_target(r);
                self.cv_live[1] = true;
            }
            None if self.cv_live[1] => {
                self.cv_live[1] = false;
                self.apply(P_PAN);
            }
            None => {}
        }
        for k in 0..SENDS {
            match cv_of(S_SEND_CV_FIRST + k as u16) {
                Some(cv) => {
                    let db = self.values[P_SEND_TRIM_FIRST + k] * cv * SEND_CV_DB;
                    self.set_send_target(k, db);
                    self.cv_live[2 + k] = true;
                }
                None if self.cv_live[2 + k] => {
                    self.cv_live[2 + k] = false;
                    self.apply(P_SEND_FIRST + 3 * k);
                }
                None => {}
            }
        }
    }

    fn smoothers_mut(&mut self) -> impl Iterator<Item = &mut Smoother> {
        [
            &mut self.input,
            &mut self.input_r,
            &mut self.comp_makeup,
            &mut self.pcomp_mix,
            &mut self.pcomp_makeup,
            &mut self.insert,
            &mut self.width,
            &mut self.fader,
            &mut self.pan_l,
            &mut self.pan_r,
            &mut self.audible,
        ]
        .into_iter()
        .chain(self.send_pre.iter_mut())
        .chain(self.send_post.iter_mut())
    }

    fn sections_mut(&mut self) -> [&mut Section; 5] {
        [
            &mut self.hpf_on,
            &mut self.lpf_on,
            &mut self.comp_on,
            &mut self.gate_on,
            &mut self.eq_on,
        ]
    }

    /// Filters (audio path or side-chain, the same instances).
    fn filters(&mut self, l: &mut Block, r: &mut Block) {
        run_filter(&mut self.hpf, &mut self.hpf_on, l, r);
        run_filter(&mut self.lpf, &mut self.lpf_on, l, r);
    }

    fn eq_stage(&mut self, l: &mut Block, r: &mut Block) {
        match self.eq_on.begin() {
            Step::Skip => return,
            Step::Fresh => self.eq.iter_mut().for_each(SmoothedBiquad::reset),
            Step::Active => {}
        }
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let m = self.eq_on.next();
            let (mut x, mut y) = (*a, *b);
            for band in &mut self.eq {
                (x, y) = band.process(x, y);
            }
            *a += (x - *a) * m;
            *b += (y - *b) * m;
        }
    }

    fn dynamics_stage(
        &mut self,
        l: &mut Block,
        r: &mut Block,
        key: Option<&Block>,
        gr: &mut Block,
    ) {
        let gate = self.gate_on.begin();
        let comp = self.comp_on.begin();
        if gate == Step::Fresh {
            self.gate.reset();
        }
        if comp == Step::Fresh {
            self.comp.reset();
        }
        let idle = gate == Step::Skip && comp == Step::Skip;
        if idle && self.look == 0 {
            return;
        }
        let (mut sl, mut sr) = match key {
            Some(k) => (*k, *k),
            None => (*l, *r),
        };
        if !idle && self.on(P_FILTERS_TO_SC) {
            self.filters(&mut sl, &mut sr);
        }
        let look = self.look as f32;
        for n in 0..BATCH {
            // `g` acts on the audio, `red` is the reduction alone (the make-up is not one).
            let mut g = 1.0;
            let mut red = 1.0;
            if gate != Step::Skip {
                let m = self.gate_on.next();
                g *= 1.0 + (self.gate.process(sl[n], sr[n]) - 1.0) * m;
                red = g;
            }
            if comp != Step::Skip {
                let m = self.comp_on.next();
                let c = self.comp.process(sl[n], sr[n]);
                red *= 1.0 + (c - 1.0) * m;
                g *= 1.0 + (c * self.comp_makeup.next_value() - 1.0) * m;
            }
            if self.look > 0 {
                // The audio is late by the look-ahead, the gains were computed on its early copy.
                let (x, y) = (l[n], r[n]);
                l[n] = self.look_l.read(look);
                r[n] = self.look_r.read(look);
                self.look_l.write(x);
                self.look_r.write(y);
            }
            l[n] *= g;
            r[n] *= g;
            gr[n] = (1.0 - red).clamp(0.0, 1.0);
        }
    }

    /// The parallel compressor: blends the compressed signal into the dry one (see the module
    /// documentation). Nothing runs while it is off and settled.
    fn parallel_stage(&mut self, l: &mut Block, r: &mut Block) {
        // The compressed copy comes from the tap: the signal after the inserts (the default, `l`
        // and `r` themselves) or the one at the insert send (`pcomp.pre`).
        let (src_l, src_r) = if self.on(P_PCOMP_PRE) {
            self.mid
        } else {
            (*l, *r)
        };
        let key = self.pcomp_key_active.then_some(self.key);
        let on = self.pcomp_mix.target() > 0.0;
        if on && !self.pcomp_active {
            self.pcomp_active = true;
            self.pcomp.reset();
        }
        if self.pcomp_active && !on && self.pcomp_mix.is_settled() {
            self.pcomp_active = false;
        }
        if !self.pcomp_active {
            return;
        }
        for n in 0..BATCH {
            let m = self.pcomp_mix.next_value();
            let (dl, dr) = key.map_or((src_l[n], src_r[n]), |k| (k[n], k[n]));
            let g = self.pcomp.process(dl, dr) * self.pcomp_makeup.next_value();
            l[n] += (src_l[n] * g - l[n]) * m;
            r[n] += (src_r[n] * g - r[n]) * m;
        }
    }

    /// Insert return: crossfades the stage-0 signal into the return when one is connected.
    fn insert_return(&mut self, l: &mut Block, r: &mut Block, ret: Option<(&Block, &Block)>) {
        let use_return = ret.is_some() && !self.on(P_INSERT_BYPASS);
        self.insert.set_target(if use_return { 1.0 } else { 0.0 });
        if self.fresh_insert {
            snap(&mut self.insert);
            self.fresh_insert = false;
        }
        if is_silent(&self.insert) {
            return;
        }
        let zero = [0.0; BATCH];
        let (rl, rr) = ret.unwrap_or((&zero, &zero));
        for n in 0..BATCH {
            let m = self.insert.next_value();
            l[n] += (rl[n] - l[n]) * m;
            r[n] += (rr[n] - r[n]) * m;
        }
    }

    /// Dynamics and EQ in the order chosen by `route.dyn_post_eq`.
    fn dyn_and_eq(&mut self, l: &mut Block, r: &mut Block) {
        let key_block = self.key;
        let key = self.key_active.then_some(&key_block);
        let mut gr = [0.0f32; BATCH];
        if self.on(P_DYN_POST_EQ) {
            self.eq_stage(l, r);
            self.dynamics_stage(l, r, key, &mut gr);
        } else {
            self.dynamics_stage(l, r, key, &mut gr);
            self.eq_stage(l, r);
        }
        self.gr = gr;
    }

    /// Jumps every smoothed gain, crossfade and filter/EQ parameter to its target.
    fn snap_all(&mut self) {
        for s in self.smoothers_mut() {
            snap(s);
        }
        for s in self.sections_mut() {
            s.snap();
        }
        self.pcomp_active = self.pcomp_mix.target() > 0.0;
        self.hpf.snap();
        self.lpf.snap();
        for b in &mut self.eq {
            b.snap();
        }
    }

    /// Whether a silent batch would write only `+0.0` and leave the strip exactly as it is (the
    /// answer of [`Device::quiescent`]; the module docs list the rule stage by stage). The tests
    /// that fail while a signal flows come first, so a busy strip pays for one.
    fn at_rest(&self) -> bool {
        // A positive gain on silence gives `+0.0` (a negative one gives `-0.0`).
        let steady = |s: &Smoother| s.is_settled() && s.value().is_sign_positive();
        let section_rest = |s: &Section, filter: &PassFilter| match s.steady() {
            Some(on) => !on || filter.is_at_rest(),
            None => false,
        };
        self.delay_quiet >= self.delay_l.ring_len()
            && self.look == 0
            && !self.fresh
            && !self.fresh_insert
            && !self.cv_live.iter().any(|&live| live)
            && steady(&self.input)
            && steady(&self.input_r)
            && steady(&self.insert)
            && steady(&self.width)
            && steady(&self.fader)
            && steady(&self.pan_l)
            && steady(&self.pan_r)
            && steady(&self.audible)
            && self.send_pre.iter().all(steady)
            && self.send_post.iter().all(steady)
            && section_rest(&self.hpf_on, &self.hpf)
            && section_rest(&self.lpf_on, &self.lpf)
            // A gate that is on closes on silence and then reports it on `gr_cv_out`.
            && self.gate_on.steady() == Some(false)
            && match self.comp_on.steady() {
                Some(on) => !on || (self.comp.is_quiet() && self.comp_makeup.is_settled()),
                None => false,
            }
            && match self.eq_on.steady() {
                Some(on) => !on || self.eq.iter().all(SmoothedBiquad::is_at_rest),
                None => false,
            }
            && if self.pcomp_active {
                self.pcomp_mix.target() > 0.0
                    && self.pcomp_mix.is_settled()
                    && self.pcomp_makeup.is_settled()
                    && self.pcomp.is_quiet()
            } else {
                self.pcomp_mix.target() <= 0.0
            }
    }

    /// What a silent stage 0 does to the strip: it hands zeros to stage 1 (the insert point,
    /// the key copy and the dynamics' gain reduction) and, with the dynamics before the inserts,
    /// lets the compressor's release stage decay.
    fn idle_stage0(&mut self) {
        self.key = [0.0; BATCH];
        self.gr = [0.0; BATCH];
        self.mid = ([0.0; BATCH], [0.0; BATCH]);
        self.insert_pre = self.on(P_INSERT_PRE);
        if !self.insert_pre {
            self.idle_dynamics();
        }
    }

    /// The compressor of the dynamics section over a silent batch (it rests quiet, see
    /// [`Channel::at_rest`]): its release stage decays while the section is on.
    fn idle_dynamics(&mut self) {
        if self.comp_on.steady() == Some(true) {
            self.comp.skip_silent(BATCH);
        }
    }

    /// What a silent stage 1 does beyond the zeros the engine wrote to the outputs: the
    /// compressors' release stages decay (the dynamics section's too, with the inserts before
    /// it, and the parallel compressor's) and the analyser tap takes its silent block exactly
    /// where stage 1 would have pushed one.
    fn idle_stage1(&mut self) {
        if self.insert_pre {
            self.idle_dynamics();
        }
        if self.pcomp_active {
            self.pcomp.skip_silent(BATCH);
        }
        let Some(tap) = &self.tap else { return };
        let zero = [0.0f32; BATCH];
        // Stage 1 pushes once: before the fader when the switch is on or the panel asked for that
        // point, after the pan otherwise, and not at all unless one of the two is on.
        if self.on(P_TAP_LIVE) || tap.is_live() {
            tap.push(&zero, &zero);
        }
    }

    /// Stage 0: input → gain/phase → filters (→ dynamics/EQ unless `route.insert_pre`) →
    /// `insert_send_*`.
    fn stage0(&mut self, ctx: &mut ProcessContext<'_>) {
        if self.fresh {
            self.snap_all();
            self.fresh = false;
        }
        let (mut l, mut r, _) = stereo_in(ctx, S_IN_L, S_IN_R);
        self.key = finite(*ctx.input(SocketId(S_KEY)));
        self.key_active = self.on(P_KEY_ON) && ctx.is_connected(SocketId(S_KEY));
        self.pcomp_key_active = self.on(P_PCOMP_KEY) && ctx.is_connected(SocketId(S_KEY));
        self.gr = [0.0; BATCH];
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            *a *= self.input.next_value();
            *b *= self.input_r.next_value();
        }
        if !self.on(P_FILTERS_TO_SC) {
            self.filters(&mut l, &mut r);
        }
        self.insert_pre = self.on(P_INSERT_PRE);
        if !self.insert_pre {
            self.dyn_and_eq(&mut l, &mut r);
        }
        *ctx.output(SocketId(S_INSERT_SEND_L)) = l;
        *ctx.output(SocketId(S_INSERT_SEND_R)) = r;
        self.mid = (l, r);
    }

    /// The bus's stage 0: the gain it will apply to its signal in this batch (fader × mute, then
    /// the gain of the bus above), written to `follow_out` for the strips that play into it.
    /// The smoothers run ahead on copies, so the audio stages see the same values.
    fn follow_stage(&mut self, ctx: &mut ProcessContext<'_>) {
        self.follow_live = ctx.is_connected(SocketId(S_FOLLOW_OUT));
        if !self.follow_live {
            return;
        }
        if self.fresh {
            // The first audio stage snaps again (`fresh` stays set); the gain starts settled.
            self.snap_all();
        }
        let (mut fader, mut audible) = (self.fader, self.audible);
        let above = ctx
            .is_connected(SocketId(S_FOLLOW_IN))
            .then(|| *ctx.input(SocketId(S_FOLLOW_IN)));
        let mut gain = [0.0f32; BATCH];
        for (n, g) in gain.iter_mut().enumerate() {
            let own = fader.next_value() * audible.next_value();
            *g = above.as_ref().map_or(own, |a| own * a[n]);
        }
        *ctx.output(SocketId(S_FOLLOW_OUT)) = gain;
    }

    /// Stage 1: insert return → latency adjust (→ dynamics/EQ with `route.insert_pre`) →
    /// width → fader → pan → `out_*`, sends and `gr_cv_out`.
    fn stage1(&mut self, ctx: &mut ProcessContext<'_>) {
        self.apply_cv(ctx);
        let (mut l, mut r) = self.mid;
        let (ret_l, ret_r, ret_on) = stereo_in(ctx, S_INSERT_RETURN_L, S_INSERT_RETURN_R);
        self.insert_return(&mut l, &mut r, ret_on.then_some((&ret_l, &ret_r)));
        // Latency adjust (the lines always record, so changing the delay replays history).
        let d = self.latency as f32;
        // A sounding strip is told by its first sample (the rest is looked at only when it is zero).
        let written = match l[0].to_bits() | r[0].to_bits() {
            0 => bits_or(&l) | bits_or(&r),
            first => first,
        };
        self.delay_quiet = if written == 0 {
            self.delay_quiet.saturating_add(BATCH)
        } else {
            0
        };
        for n in 0..BATCH {
            let (x, y) = (l[n], r[n]);
            if self.latency > 0 {
                l[n] = self.delay_l.read(d);
                r[n] = self.delay_r.read(d);
            }
            self.delay_l.write(x);
            self.delay_r.write(y);
        }
        if self.insert_pre {
            self.dyn_and_eq(&mut l, &mut r);
        }
        self.parallel_stage(&mut l, &mut r);
        // The Spectrum EQ window's switch, or a meter panel that asked for the point before the
        // fader (the tap's live and pre flags: two relaxed loads, the second only while live).
        if let Some(tap) = &self.tap
            && (self.on(P_TAP_LIVE) || (tap.is_live() && tap.is_pre()))
        {
            tap.push(&l, &r);
        }
        *ctx.output(SocketId(S_GR)) = self.gr;

        // Width, fader, mute; then pan for the main output and the send taps.
        let mut fa = [0.0f32; BATCH]; // fader × audible
        let mut au = [0.0f32; BATCH]; // audible
        let mut out_l = [0.0f32; BATCH];
        let mut out_r = [0.0f32; BATCH];
        for n in 0..BATCH {
            let (a, b) = stereo_width(l[n], r[n], self.width.next_value());
            l[n] = a;
            r[n] = b;
            au[n] = self.audible.next_value();
            fa[n] = self.fader.next_value() * au[n];
            out_l[n] = a * fa[n] * self.pan_l.next_value();
            out_r[n] = b * fa[n] * self.pan_r.next_value();
        }
        if ctx.is_connected(SocketId(S_PARALLEL_L)) || ctx.is_connected(SocketId(S_PARALLEL_R)) {
            // The parallel copy: the widened signal before the fader and the pan, with the mute.
            let (mut pl, mut pr) = (l, r);
            for n in 0..BATCH {
                pl[n] *= au[n];
                pr[n] *= au[n];
            }
            *ctx.output(SocketId(S_PARALLEL_L)) = pl;
            *ctx.output(SocketId(S_PARALLEL_R)) = pr;
        }
        *ctx.output(SocketId(S_OUT_L)) = out_l;
        *ctx.output(SocketId(S_OUT_R)) = out_r;
        // A meter panel (the tap's live flag) looks at the strip's output, after the fader and
        // the pan; the Spectrum EQ window's pre-fader point wins while it is on.
        if let (false, Some(tap)) = (self.on(P_TAP_LIVE), &self.tap)
            && tap.is_live()
            && !tap.is_pre()
        {
            tap.push(&out_l, &out_r);
        }
        let follow = ctx
            .is_connected(SocketId(S_FOLLOW_IN))
            .then(|| *ctx.input(SocketId(S_FOLLOW_IN)));
        for k in 0..SENDS {
            let (pre, post) = (&mut self.send_pre[k], &mut self.send_post[k]);
            if is_silent(pre) && is_silent(post) {
                continue;
            }
            let mut sl = [0.0f32; BATCH];
            let mut sr = [0.0f32; BATCH];
            for n in 0..BATCH {
                let (pre_g, post_g) = (pre.next_value(), post.next_value());
                let post_g = post_g * fa[n];
                // The bus above scales the post-fader part (see the bus docs).
                let post_g = follow.as_ref().map_or(post_g, |f| post_g * f[n]);
                let g = pre_g * au[n] + post_g;
                sl[n] = l[n] * g;
                sr[n] = r[n] * g;
            }
            let base = S_SEND_FIRST + 2 * k as u16;
            *ctx.output(SocketId(base)) = sl;
            *ctx.output(SocketId(base + 1)) = sr;
        }
    }
}

/// The bitwise OR of every sample of a block: zero exactly when every sample is `+0.0`.
#[inline]
fn bits_or(block: &Block) -> u32 {
    block.iter().fold(0, |a, x| a | x.to_bits())
}

/// Reads a stereo input pair with the mono fallback (one connected side feeds both).
/// Returns `(l, r, any_connected)`.
pub(crate) fn stereo_in(ctx: &ProcessContext<'_>, l: u16, r: u16) -> (Block, Block, bool) {
    let (has_l, has_r) = (ctx.is_connected(SocketId(l)), ctx.is_connected(SocketId(r)));
    let a = if has_l || !has_r {
        finite(*ctx.input(SocketId(l)))
    } else {
        finite(*ctx.input(SocketId(r)))
    };
    let b = if has_l && has_r {
        finite(*ctx.input(SocketId(r)))
    } else {
        a
    };
    (a, b, has_l || has_r)
}

/// Replaces NaN and infinite samples with silence so one bad source cannot poison the mix.
/// Branch-free (a select per sample, no allocation); finite samples pass bit-for-bit.
#[inline]
pub(crate) fn finite<const N: usize>(mut block: [f32; N]) -> [f32; N] {
    for x in &mut block {
        *x = if x.is_finite() { *x } else { 0.0 };
    }
    block
}

impl Device for Channel {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        self.descriptor
    }

    fn reserver(&self) -> Option<Box<dyn Reserver>> {
        Some(Box::new(LatencyReserver {
            granted: self.delay_l.max_delay(),
        }))
    }

    fn install_spare(&mut self, mut spare: Spare) -> Option<Spare> {
        if let Some(lines) = spare.get_mut::<LatencyLines>()
            && lines.left.max_delay() > self.delay_l.max_delay()
        {
            // The pair swaps places with the strip's lines, so the box is reused and the old
            // lines go back to be dropped off the audio thread. A line that grows starts silent.
            std::mem::swap(&mut self.delay_l, &mut lines.left);
            std::mem::swap(&mut self.delay_r, &mut lines.right);
            self.delay_quiet = usize::MAX;
        }
        Some(spare)
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        let sr = info.sample_rate.hz() as f32;
        self.sample_rate = sr;
        if self.tap.is_none() {
            self.tap = Some(Arc::new(ScopeTap::on_demand()));
        }
        self.delay_l = DelayLine::new(LATENCY_LINE_START);
        self.delay_r = DelayLine::new(LATENCY_LINE_START);
        self.look_l = DelayLine::new(look_line_len(sr));
        self.look_r = DelayLine::new(look_line_len(sr));
        for s in self.smoothers_mut() {
            s.set_time(SMOOTH_MS, sr);
        }
        for s in self.sections_mut() {
            s.set_time(sr);
        }
        self.hpf.set_sample_rate(sr);
        self.lpf.set_sample_rate(sr);
        self.comp.set_sample_rate(sr);
        self.pcomp.set_sample_rate(sr);
        self.gate.set_sample_rate(sr);
        for b in &mut self.eq {
            b.set_sample_rate(sr);
        }
        for i in 0..PARAM_COUNT {
            self.apply(i);
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.snap_all();
        self.fresh = true;
        self.fresh_insert = true;
        self.hpf.reset();
        self.lpf.reset();
        self.comp.reset();
        self.pcomp.reset();
        self.gate.reset();
        for b in &mut self.eq {
            b.reset();
        }
        self.delay_l.clear();
        self.delay_r.clear();
        self.look_l.clear();
        self.look_r.clear();
        self.delay_quiet = usize::MAX;
        self.mid = ([0.0; BATCH], [0.0; BATCH]);
        self.gr = [0.0; BATCH];
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        let i = id.0 as usize;
        if i < PARAM_COUNT {
            self.values[i] = plain;
            self.apply(i);
        }
    }

    fn latency_frames(&self) -> u32 {
        self.phantom_latency + self.look
    }

    fn scope_tap(&self) -> Option<Arc<ScopeTap>> {
        self.tap.clone()
    }

    fn variable_latency(&self) -> bool {
        true
    }

    fn quiescent(&self) -> bool {
        self.at_rest()
    }

    fn idle_advance(&mut self, _frames: usize) {
        self.idle_stage0();
        self.idle_stage1();
    }

    fn idle_advance_stage(&mut self, stage: u8, _frames: usize) {
        match stage.checked_sub(self.lead) {
            Some(0) => self.idle_stage0(),
            Some(1) => self.idle_stage1(),
            _ => {}
        }
    }

    fn idle_ignored_inputs(&self) -> &'static [SocketId] {
        static IGNORED: [SocketId; 1] = [SocketId(S_FOLLOW_IN)];
        &IGNORED
    }

    fn idle_stage_runs(&self, stage: u8) -> bool {
        self.lead > 0 && stage == 0 && self.follow_live
    }

    /// Runs both stages (for hosts that do not split stages, e.g. the test harness).
    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        if self.lead > 0 {
            self.follow_stage(ctx);
        }
        self.stage0(ctx);
        self.stage1(ctx);
    }

    fn process_stage(&mut self, stage: u8, ctx: &mut ProcessContext<'_>) {
        if self.lead > 0 && stage == 0 {
            return self.follow_stage(ctx);
        }
        match stage - self.lead {
            0 => self.stage0(ctx),
            1 => self.stage1(ctx),
            _ => {}
        }
    }
}

#[cfg(test)]
mod idle_tests;
#[cfg(test)]
mod tests;
