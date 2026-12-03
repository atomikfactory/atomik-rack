//! [`Bypassable`]: the one-click bypass shared by every built-in effect.
//!
//! Every `DeviceKind::Effect` built-in appends the host-style `bypass` param (key `"bypass"`,
//! a 0/1 toggle, default 0, built by [`bypass_param`]) as the last entry of its param table and
//! registers `Bypassable::new(effect)` in its factory. The wrapper owns the effect and forwards
//! every [`Device`] method to it; only `set_param` of the bypass id and the main stereo outputs
//! are its own.
//!
//! * **Dry path.** The main inputs (`in_l`, `in_r`) are written into a ring every sample and read
//!   back `latency_frames()` samples late, so a bypassed latent effect stays time-aligned with
//!   the plugin-delay compensation that was computed for it. The latency is read after each
//!   batch's `process` (the value the engine will see); a device that changes its latency at run
//!   time moves the dry tap at that batch boundary. The ring holds 100 ms at the prepared sample
//!   rate (rounded up to a power of two), far above any built-in latency; a larger latency is
//!   clamped to the ring.
//! * **The effect runs, then stops.** While the bypass fades in and for the first two seconds
//!   after it is fully engaged `process` runs the inner effect, so its state and tail continue
//!   and its other outputs (CV outs, meters) are untouched; only `out_l`/`out_r` are replaced by
//!   the blend. After that the effect is reset once and skipped: its audio and CV outputs read
//!   zero, its meters read the reset state, and only the delayed dry signal is written, so a
//!   bypassed effect costs almost nothing. Switching the bypass off runs the effect again from
//!   the reset state (the first 5 ms fade from the dry signal to a cold effect; a tail that
//!   was still ringing after the two seconds is gone). The rule counts batches only, so live
//!   playback and offline renders stop at the same frame. A bypass that is on when the project
//!   loads stops two seconds after it starts.
//! * **Crossfade.** A per-sample linear ramp of 5 ms (`1 / round(sr * 0.005)` per sample, the
//!   same as plugin devices) between wet and the delayed dry: `wet * (1 - m) + dry * m`. At
//!   `m == 0` the wet output is left bit-for-bit as the effect wrote it, at `m == 1` it is the
//!   delayed input bit-for-bit.
//! * **Initial state.** The first batch after `prepare` or `reset` snaps to the current target
//!   instead of fading, so a project that loads bypassed starts bypassed.
//! * **Loudness match.** The wrapper adds one hidden param after the effect's own, `internal.match`
//!   (a 0/1 toggle, default 0, see [`matched`]; like every `internal.` param it is set by the app
//!   and never stored, so no project or bounce has it on). While it is on the K-weighted short-term loudness
//!   of the input and of what the effect produced are measured and a slowly smoothed gain is
//!   applied to the produced signal so both read the same (see [`matching`]). Off, the wrapper
//!   is bit-identical to one without the switch. The applied gain is published after the
//!   effect's own meter values (see [`match_gain_of`]).
//! * **Quiescent.** The wrapper forwards [`Device::quiescent`] and [`Device::idle_advance`] only in the two states
//!   that do nothing but record the dry input: the effect running at the wet end (bypass off, no crossfade, loudness
//!   match off) with a quiescent effect, or the effect stopped behind a settled bypass; in both the dry ring must
//!   hold only `+0.0`, which the wrapper counts as it writes. A crossfade, a bypass counting down to its stop and the
//!   loudness match are not quiescent. A stopped effect does not get `idle_advance` (it is not running).
//! * Deterministic and allocation-free outside `prepare`.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use atomik_core::{BATCH, Batch, ParamDescriptor, ParamId, Taper, Unit};
use atomik_device_sdk::{
    Device, DeviceDescriptor, PlayerDataRef, PrepareInfo, ProcessContext, RunMode, SampleMapRef,
    SocketId, SocketKind,
};

/// Length of the bypass crossfade in seconds.
const FADE_SECONDS: f64 = 0.005;
/// Dry ring length in seconds (rounded up to a power of two frames).
const RING_SECONDS: f64 = 0.1;
/// How long the bypass is fully engaged before the effect stops, in seconds.
const STOP_SECONDS: f64 = 2.0;
/// Smallest ring in frames.
const MIN_RING: usize = 8192;

/// The shared `bypass` param descriptor, with `id` the index it is appended at.
pub(crate) const fn bypass_param(id: u32) -> ParamDescriptor {
    ParamDescriptor {
        id: ParamId(id),
        key: "bypass",
        name: "Bypass",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: Taper::Linear,
        unit: Unit::Toggle,
        discrete: true,
    }
}

pub use matching::{MATCH_KEY, MAX_GAIN_DB};
use matching::{METER_TAG, Matcher};

/// The descriptor a [`Bypassable`] built on `inner` reports: `inner` plus the hidden
/// `internal.match` toggle as the last param. Built once per device type and kept for the life
/// of the program (a few dozen small tables); every effect factory registers this one.
pub(crate) fn matched(inner: &'static DeviceDescriptor) -> &'static DeviceDescriptor {
    static CACHE: OnceLock<Mutex<BTreeMap<&'static str, &'static DeviceDescriptor>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    cache.entry(inner.type_id).or_insert_with(|| {
        let mut params = inner.params.to_vec();
        params.push(ParamDescriptor {
            id: ParamId(params.len() as u32),
            key: MATCH_KEY,
            name: "Match loudness",
            min: 0.0,
            max: 1.0,
            default: 0.0,
            taper: Taper::Linear,
            unit: Unit::Toggle,
            discrete: true,
        });
        Box::leak(Box::new(DeviceDescriptor {
            params: Box::leak(params.into_boxed_slice()),
            ..*inner
        }))
    })
}

/// The loudness match gain in dB that a wrapped effect published at the end of `values` (its
/// meter values), and how many values come before it. `None` while the match is off (nothing
/// was appended).
pub fn match_gain_of(values: &[f32]) -> Option<(f32, usize)> {
    match values {
        [.., gain, tag] if *tag == METER_TAG => Some((*gain, values.len() - 2)),
        _ => None,
    }
}

/// The per-sample step of the 5 ms crossfade (the container bypass uses it too).
pub(crate) fn fade_step_for(sample_rate: f64) -> f32 {
    let frames = (sample_rate * FADE_SECONDS).round().max(1.0);
    (1.0 / frames) as f32
}

/// `wet * (1 - m) + dry * m`, the wet signal untouched at `m == 0` and the dry one at `m == 1`.
pub(crate) fn mix(wet: f32, dry: f32, m: f32) -> f32 {
    if m <= 0.0 {
        wet
    } else if m >= 1.0 {
        dry
    } else {
        wet * (1.0 - m) + dry * m
    }
}

/// Why a device cannot be wrapped in a [`Bypassable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BypassError {
    /// The descriptor has no `bypass` param.
    MissingParam {
        /// The device type.
        type_id: &'static str,
    },
    /// The descriptor lacks one of the main stereo sockets.
    MissingSocket {
        /// The device type.
        type_id: &'static str,
        /// The socket key that is missing.
        key: &'static str,
    },
    /// The device has more than one stage.
    MultiStage {
        /// The device type.
        type_id: &'static str,
    },
}

impl std::fmt::Display for BypassError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingParam { type_id } => write!(f, "{type_id}: no `bypass` param"),
            Self::MissingSocket { type_id, key } => write!(f, "{type_id}: no `{key}` socket"),
            Self::MultiStage { type_id } => write!(f, "{type_id}: multi-stage device"),
        }
    }
}

impl std::error::Error for BypassError {}

/// An effect with a bypass (see the module docs).
pub struct Bypassable<D: Device> {
    inner: D,
    /// The inner descriptor plus the `internal.match` param.
    desc: &'static DeviceDescriptor,
    bypass_id: ParamId,
    match_id: ParamId,
    matching: bool,
    matcher: Matcher,
    in_l: SocketId,
    in_r: SocketId,
    out_l: SocketId,
    out_r: SocketId,
    bypassed: bool,
    /// 0 = wet, 1 = dry.
    mix: f32,
    fade_step: f32,
    /// First batch after prepare/reset: snap to the target instead of fading.
    snap: bool,
    ring: [Vec<f32>; 2],
    mask: usize,
    write: usize,
    /// Every output but the main pair (audio and CV), silenced when the effect stops.
    side_outs: Vec<SocketId>,
    /// Batches the bypass has been fully engaged for.
    settled: u32,
    /// Batches of full bypass after which the effect stops (`0` until `prepare`).
    stop_after: u32,
    /// The effect is stopped (and was reset): `process` skips it.
    stopped: bool,
    /// Frames of `+0.0` input written to the dry ring in a row (saturating): the ring holds only
    /// zeros once this reaches its length, which a quiescent wrapper needs (see
    /// `Device::quiescent`).
    quiet: usize,
    /// The effect ran its first stage in this batch (a later stage of a multi-stage effect runs only
    /// then; a stopped effect has no stage to run).
    inner_ran: bool,
}

impl<D: Device> Bypassable<D> {
    /// Wraps `inner`.
    ///
    /// # Panics
    /// If its descriptor is malformed (see [`Bypassable::try_new`]): the factories only wrap
    /// built-in effects whose static descriptors the registry tests check.
    pub fn new(inner: D) -> Self {
        match Self::try_new(inner) {
            Ok(wrapped) => wrapped,
            Err(e) => panic!("{e}"),
        }
    }

    /// Wraps `inner`, or says why its descriptor cannot be bypassed: it lacks the `bypass`
    /// param or one of the `in_l`, `in_r`, `out_l`, `out_r` sockets, or it is a multi-stage device
    /// whose main sockets are not all in its first stage.
    pub fn try_new(inner: D) -> Result<Self, BypassError> {
        let d = inner.descriptor();
        let desc = matched(d);
        let type_id = d.type_id;
        let socket = |key: &'static str| {
            d.socket_by_key(key)
                .map(|s| s.id)
                .ok_or(BypassError::MissingSocket { type_id, key })
        };
        let bypass_id = d
            .param_by_key("bypass")
            .ok_or(BypassError::MissingParam { type_id })?
            .id;
        // A multi-stage effect is wrapped when its main sockets all belong to the first stage: the
        // wrapper's dry ring and blend live there, and a later stage (the echo's loop return) is
        // run by the wrapper whenever the effect ran its first.
        let main_in_first_stage = ["in_l", "in_r", "out_l", "out_r"]
            .iter()
            .all(|k| d.socket_by_key(k).is_some_and(|s| d.stage_of(s.id) == 0));
        if !d.stages.is_empty() && !main_in_first_stage {
            return Err(BypassError::MultiStage { type_id });
        }
        let (in_l, in_r, out_l, out_r) = (
            socket("in_l")?,
            socket("in_r")?,
            socket("out_l")?,
            socket("out_r")?,
        );
        let side_outs: Vec<SocketId> = d
            .sockets
            .iter()
            .filter(|s| {
                !s.direction.is_input()
                    && s.kind != SocketKind::Notes
                    && s.id != out_l
                    && s.id != out_r
            })
            .map(|s| s.id)
            .collect();
        let match_id = desc
            .param_by_key(MATCH_KEY)
            .ok_or(BypassError::MissingParam { type_id })?
            .id;
        Ok(Self {
            inner,
            desc,
            bypass_id,
            match_id,
            matching: false,
            matcher: Matcher::new(48_000.0),
            in_l,
            in_r,
            out_l,
            out_r,
            bypassed: false,
            mix: 0.0,
            fade_step: fade_step_for(48_000.0),
            snap: true,
            ring: [Vec::new(), Vec::new()],
            mask: 0,
            write: 0,
            side_outs,
            settled: 0,
            stop_after: 0,
            stopped: false,
            quiet: 0,
            inner_ran: false,
        })
    }

    fn target(&self) -> f32 {
        if self.bypassed { 1.0 } else { 0.0 }
    }

    /// Records that a batch of `dry_in` went into the ring: the run of `+0.0` frames grows, a
    /// batch with any other value (`-0.0` included) restarts it. A batch that ends in zeros but
    /// starts with sound counts as sound, so the run never overstates what the ring holds.
    fn note_written(&mut self, dry_in: &[Batch; 2]) {
        let silent = dry_in.iter().all(|c| c.iter().all(|x| x.to_bits() == 0));
        self.quiet = if silent {
            self.quiet.saturating_add(BATCH)
        } else {
            0
        };
    }

    /// The dry ring is prepared and holds only `+0.0`.
    fn ring_silent(&self) -> bool {
        !self.ring[0].is_empty() && self.quiet >= self.ring[0].len()
    }

    /// Stops the effect: it is reset (so it starts clean when it is switched back on) and its
    /// side outputs go silent; from now on `process` only passes the delayed dry signal.
    fn stop(&mut self, ctx: &mut ProcessContext<'_>) {
        self.inner.reset();
        for id in &self.side_outs {
            *ctx.output(*id) = [0.0; BATCH];
        }
        self.stopped = true;
    }

    /// One batch of the stopped state: the dry input, `latency_frames()` late, on the main
    /// outputs (the ring keeps recording so the switch back on finds the same delay line).
    fn pass_dry(&mut self, ctx: &mut ProcessContext<'_>, dry_in: &[Batch; 2]) {
        if self.ring[0].is_empty() {
            return;
        }
        let latency = (self.inner.latency_frames() as usize).min(self.mask);
        let (mut left, mut right) = ([0.0; BATCH], [0.0; BATCH]);
        for i in 0..BATCH {
            let w = self.write;
            self.ring[0][w & self.mask] = dry_in[0][i];
            self.ring[1][w & self.mask] = dry_in[1][i];
            let r = w.wrapping_sub(latency) & self.mask;
            self.write = w.wrapping_add(1);
            left[i] = self.ring[0][r];
            right[i] = self.ring[1][r];
        }
        self.note_written(dry_in);
        *ctx.output(self.out_l) = left;
        *ctx.output(self.out_r) = right;
    }
}

impl<D: Device> Device for Bypassable<D> {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        self.desc
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        self.inner.prepare(info);
        let sr = info.sample_rate.hz();
        self.fade_step = fade_step_for(sr);
        self.matcher = Matcher::new(sr);
        let len = ((sr * RING_SECONDS).ceil() as usize)
            .max(MIN_RING)
            .next_power_of_two();
        self.ring = [vec![0.0; len], vec![0.0; len]];
        self.mask = len - 1;
        self.quiet = len;
        self.write = 0;
        self.snap = true;
        self.settled = 0;
        self.stopped = false;
        let frames = (sr * STOP_SECONDS).ceil() as u64;
        self.stop_after = (frames / BATCH as u64).clamp(1, u64::from(u32::MAX)) as u32;
    }

    fn reset(&mut self) {
        self.inner.reset();
        self.matcher.reset();
        for r in &mut self.ring {
            r.fill(0.0);
        }
        self.quiet = self.ring[0].len();
        self.write = 0;
        self.snap = true;
        self.settled = 0;
        self.stopped = false;
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        if id == self.bypass_id {
            if plain.is_finite() {
                self.bypassed = plain >= 0.5;
            }
        } else if id == self.match_id {
            if plain.is_finite() {
                let on = plain >= 0.5;
                if on && !self.matching {
                    self.matcher.restart();
                }
                self.matching = on;
            }
        } else {
            self.inner.set_param(id, plain);
        }
    }

    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        let dry_in: [Batch; 2] = [*ctx.input(self.in_l), *ctx.input(self.in_r)];
        let target = self.target();
        if self.stopped && target >= 1.0 {
            self.inner_ran = false;
            // Stopped: nothing of the effect is heard, so it costs nothing (module docs).
            self.pass_dry(ctx, &dry_in);
            return;
        }
        if self.stopped {
            // Switched back on: the effect starts again from the reset state.
            self.stopped = false;
            self.settled = 0;
        }
        self.inner_ran = true;
        self.inner.process(ctx);
        if self.snap {
            self.mix = target;
            self.snap = false;
        }
        if self.ring[0].is_empty() {
            return;
        }
        let latency = (self.inner.latency_frames() as usize).min(self.mask);
        let (mut left, mut right) = (*ctx.output(self.out_l), *ctx.output(self.out_r));
        if self.matching || !self.matcher.is_unity() {
            if self.matching {
                self.matcher.measure(&dry_in, &[left, right]);
            }
            let ramp = self.matcher.step(self.matching);
            Matcher::apply(ramp, &mut left, &mut right);
        }
        for i in 0..BATCH {
            let w = self.write;
            self.ring[0][w & self.mask] = dry_in[0][i];
            self.ring[1][w & self.mask] = dry_in[1][i];
            let r = w.wrapping_sub(latency) & self.mask;
            self.write = w.wrapping_add(1);
            if (target >= 1.0 && self.mix >= 1.0) || (target <= 0.0 && self.mix <= 0.0) {
                if self.mix >= 1.0 {
                    left[i] = self.ring[0][r];
                    right[i] = self.ring[1][r];
                }
                continue;
            }
            if self.mix < target {
                self.mix = (self.mix + self.fade_step).min(target);
            } else {
                self.mix = (self.mix - self.fade_step).max(target);
            }
            left[i] = mix(left[i], self.ring[0][r], self.mix);
            right[i] = mix(right[i], self.ring[1][r], self.mix);
        }
        self.note_written(&dry_in);
        *ctx.output(self.out_l) = left;
        *ctx.output(self.out_r) = right;
        if target >= 1.0 && self.mix >= 1.0 {
            self.settled = self.settled.saturating_add(1);
            if self.settled >= self.stop_after {
                self.stop(ctx);
            }
        } else {
            self.settled = 0;
        }
    }

    fn process_stage(&mut self, stage: u8, ctx: &mut ProcessContext<'_>) {
        if stage == 0 {
            self.process(ctx);
        } else if self.inner_ran {
            // A later stage of a multi-stage effect (the echo's loop return).
            self.inner.process_stage(stage, ctx);
        }
    }

    /// Quiescent in the two states that do nothing but record the dry input: the effect runs
    /// with the bypass off, settled at the wet end, the loudness match off and the dry ring
    /// holding only zeros (so a silent batch writes zeros over zeros) and the effect itself is
    /// quiescent; or the effect is stopped behind a settled bypass (the ring holds only zeros).
    /// A crossfade, the loudness match with its gain, the first batch after `prepare`/`reset`,
    /// and a bypass that is engaged but still counting down to the stop are not quiescent: each
    /// moves state a skipped batch would not.
    fn quiescent(&self) -> bool {
        if !self.stopped && !self.inner.quiescent() {
            return false;
        }
        if self.snap || self.matching || !self.ring_silent() || !self.matcher.is_unity() {
            return false;
        }
        if self.stopped {
            return self.target() >= 1.0;
        }
        self.target() <= 0.0 && self.mix <= 0.0
    }

    /// What a silent batch does to the wrapper: the dry ring write position moves on and the
    /// effect, while it runs, advances what it runs free (a stopped effect does not).
    fn idle_advance(&mut self, frames: usize) {
        self.write = self.write.wrapping_add(frames);
        self.quiet = self.quiet.saturating_add(frames);
        if !self.stopped {
            self.inner.idle_advance(frames);
        }
    }

    /// The wrapper's own state moves with stage 0; a stage of the effect does what it would do
    /// itself.
    fn idle_advance_stage(&mut self, stage: u8, frames: usize) {
        if stage == 0 {
            self.idle_advance(frames);
        } else if !self.stopped {
            self.inner.idle_advance_stage(stage, frames);
        }
    }

    fn swap_samples(&mut self, map: Option<SampleMapRef>) -> Option<SampleMapRef> {
        self.inner.swap_samples(map)
    }

    fn swap_player_data(&mut self, data: Option<PlayerDataRef>) -> Option<PlayerDataRef> {
        self.inner.swap_player_data(data)
    }

    fn reserver(&self) -> Option<Box<dyn atomik_device_sdk::Reserver>> {
        self.inner.reserver()
    }

    fn install_spare(
        &mut self,
        spare: atomik_device_sdk::Spare,
    ) -> Option<atomik_device_sdk::Spare> {
        self.inner.install_spare(spare)
    }

    fn has_meter_values(&self) -> bool {
        // The applied match gain rides along, so every effect publishes.
        true
    }

    fn meter_values(&self, out: &mut [f32]) -> usize {
        let n = if self.inner.has_meter_values() {
            self.inner.meter_values(out)
        } else {
            0
        };
        if (self.matching || !self.matcher.is_unity()) && n + 2 <= out.len() {
            out[n] = self.matcher.applied_db();
            out[n + 1] = METER_TAG;
            return n + 2;
        }
        n
    }

    fn scope_tap(&self) -> Option<std::sync::Arc<atomik_device_sdk::ScopeTap>> {
        self.inner.scope_tap()
    }

    fn midi_tap(&self) -> Option<std::sync::Arc<atomik_device_sdk::MidiTap>> {
        self.inner.midi_tap()
    }

    fn latency_frames(&self) -> u32 {
        self.inner.latency_frames()
    }

    fn variable_latency(&self) -> bool {
        true
    }

    fn pinned_to_audio_thread(&self) -> bool {
        self.inner.pinned_to_audio_thread()
    }

    fn set_run_mode(&mut self, mode: RunMode) {
        self.inner.set_run_mode(mode);
    }
}

mod matching;

#[cfg(test)]
mod tests;
