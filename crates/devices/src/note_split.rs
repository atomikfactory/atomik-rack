//! `atomik.note-split`: routes the notes of one input to up to eight outputs by key and velocity
//! range. Internal: the model's expansion creates one per container.
//!
//! The split is also the container's **bypass mix**. The expansion cables what feeds the
//! container's `in_l`/`in_r` to `dry_l`/`dry_r` and what its inside sends to its output to
//! `wet_l`/`wet_r`; `out_l`/`out_r` feed whatever the container's outputs feed. The `bypass` param
//! (a 0/1 toggle) crossfades between the two over the same 5 ms per-sample ramp and the same
//! `wet * (1 - m) + dry * m` as an effect's bypass: at rest the output is the wet input
//! bit-for-bit (bypass off) or the dry input bit-for-bit (bypass on). The inside keeps running
//! under the fade and for ten seconds of full bypass, so a toggle in that time is seamless; then the
//! split answers [`Device::parked`] and the engine stops running the inside (see the engine's park
//! groups), resets it, and runs it again, cold, when the bypass goes off. The count is in batches, so
//! live and offline agree. With Align Returns on the engine's delay compensation lines the dry signal
//! up with the inside's latency. The first batch after `prepare` or `reset` snaps to the current
//! target instead of fading.

use crate::bypass::{fade_step_for, mix};
use atomik_core::{BATCH, NoteEvent, NoteKind, ParamDescriptor, ParamId, Taper, Unit};
use atomik_device_sdk::{
    Device, DeviceDescriptor, DeviceFactory, DeviceKind, Direction, PrepareInfo, ProcessContext,
    SocketDescriptor, SocketId, SocketKind,
};

/// Type id of the split device.
pub const TYPE_ID: &str = "atomik.note-split";

/// Number of output slots.
pub const SLOTS: usize = 8;
/// Params per slot.
pub const PARAMS_PER_SLOT: usize = 6;
/// Pass flags per slot (`pass_bend`, `pass_cc`, `pass_pressure`), appended after the slot params:
/// slot `k` (0-based) has them at ids `SLOTS * PARAMS_PER_SLOT + 3 * k`. Each defaults to on.
pub const PASS_PER_SLOT: usize = 3;

const fn sock(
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

static SOCKETS: [SocketDescriptor; 15] = [
    sock(
        0,
        "notes_in",
        "Notes in",
        SocketKind::Notes,
        Direction::Input,
    ),
    sock(1, "out_1", "Out 1", SocketKind::Notes, Direction::Output),
    sock(2, "out_2", "Out 2", SocketKind::Notes, Direction::Output),
    sock(3, "out_3", "Out 3", SocketKind::Notes, Direction::Output),
    sock(4, "out_4", "Out 4", SocketKind::Notes, Direction::Output),
    sock(5, "out_5", "Out 5", SocketKind::Notes, Direction::Output),
    sock(6, "out_6", "Out 6", SocketKind::Notes, Direction::Output),
    sock(7, "out_7", "Out 7", SocketKind::Notes, Direction::Output),
    sock(8, "out_8", "Out 8", SocketKind::Notes, Direction::Output),
    sock(9, "dry_l", "Dry L", SocketKind::Audio, Direction::Input),
    sock(10, "dry_r", "Dry R", SocketKind::Audio, Direction::Input),
    sock(11, "wet_l", "Wet L", SocketKind::Audio, Direction::Input),
    sock(12, "wet_r", "Wet R", SocketKind::Audio, Direction::Input),
    sock(13, "out_l", "Out L", SocketKind::Audio, Direction::Output),
    sock(14, "out_r", "Out R", SocketKind::Audio, Direction::Output),
];

const fn param(
    id: u32,
    key: &'static str,
    name: &'static str,
    range: (f32, f32, f32),
    unit: Unit,
) -> ParamDescriptor {
    ParamDescriptor {
        id: ParamId(id),
        key,
        name,
        min: range.0,
        max: range.1,
        default: range.2,
        taper: Taper::Linear,
        unit,
        discrete: true,
    }
}

macro_rules! slot_params {
    ($(($n:literal, $b:literal)),* $(,)?) => {
        [$(
            param($b, concat!("s", $n, ".on"), concat!("Slot ", $n, " on"), (0.0, 1.0, 0.0), Unit::Toggle),
            param($b + 1, concat!("s", $n, ".key_lo"), concat!("Slot ", $n, " low key"), (0.0, 127.0, 0.0), Unit::None),
            param($b + 2, concat!("s", $n, ".key_hi"), concat!("Slot ", $n, " high key"), (0.0, 127.0, 127.0), Unit::None),
            param($b + 3, concat!("s", $n, ".vel_lo"), concat!("Slot ", $n, " low velocity"), (1.0, 127.0, 1.0), Unit::None),
            param($b + 4, concat!("s", $n, ".vel_hi"), concat!("Slot ", $n, " high velocity"), (1.0, 127.0, 127.0), Unit::None),
            param($b + 5, concat!("s", $n, ".transpose"), concat!("Slot ", $n, " transpose"), (-48.0, 48.0, 0.0), Unit::Semitones),
        )*]
    };
}

macro_rules! pass_params {
    ($(($n:literal, $b:literal)),* $(,)?) => {
        [$(
            param($b, concat!("s", $n, ".pass_bend"), concat!("Slot ", $n, " pass bend"), (0.0, 1.0, 1.0), Unit::Toggle),
            param($b + 1, concat!("s", $n, ".pass_cc"), concat!("Slot ", $n, " pass CC"), (0.0, 1.0, 1.0), Unit::Toggle),
            param($b + 2, concat!("s", $n, ".pass_pressure"), concat!("Slot ", $n, " pass pressure"), (0.0, 1.0, 1.0), Unit::Toggle),
        )*]
    };
}

const SLOT_PARAMS: [ParamDescriptor; SLOTS * PARAMS_PER_SLOT] = slot_params!(
    (1, 0),
    (2, 6),
    (3, 12),
    (4, 18),
    (5, 24),
    (6, 30),
    (7, 36),
    (8, 42),
);

const PASS_PARAMS: [ParamDescriptor; SLOTS * PASS_PER_SLOT] = pass_params!(
    (1, 48),
    (2, 51),
    (3, 54),
    (4, 57),
    (5, 60),
    (6, 63),
    (7, 66),
    (8, 69),
);

/// Id of the `bypass` param: after the slot params and the pass flags.
pub const BYPASS_ID: u32 = (SLOTS * (PARAMS_PER_SLOT + PASS_PER_SLOT)) as u32;

static PARAMS: [ParamDescriptor; SLOTS * (PARAMS_PER_SLOT + PASS_PER_SLOT) + 1] = {
    let mut all = [SLOT_PARAMS[0]; SLOTS * (PARAMS_PER_SLOT + PASS_PER_SLOT) + 1];
    all[SLOTS * (PARAMS_PER_SLOT + PASS_PER_SLOT)] =
        param(BYPASS_ID, "bypass", "Bypass", (0.0, 1.0, 0.0), Unit::Toggle);
    let mut i = 0;
    while i < SLOT_PARAMS.len() {
        all[i] = SLOT_PARAMS[i];
        i += 1;
    }
    let mut j = 0;
    while j < PASS_PARAMS.len() {
        all[SLOT_PARAMS.len() + j] = PASS_PARAMS[j];
        j += 1;
    }
    all
};

/// Static description of the split device.
pub static DESCRIPTOR: DeviceDescriptor = DeviceDescriptor {
    // The notes run first (stage 0: they feed the inside), then the bypass mix (stage 1: it reads
    // what the inside made), so the loop split -> inside -> split is no cycle.
    stages: &[0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1],
    type_id: TYPE_ID,
    name: "Note split",
    kind: DeviceKind::Utility,
    version: 1,
    params: &PARAMS,
    sockets: &SOCKETS,
};

/// Factory registering [`NoteSplit`].
pub fn factory() -> DeviceFactory {
    DeviceFactory {
        descriptor: &DESCRIPTOR,
        create: || Box::new(NoteSplit::new()),
    }
}

/// "No route" marker of the route table.
const NO_ROUTE: u8 = 0xFF;
/// Keys per slot table.
const KEYS: usize = 128;
const NOTES_IN: SocketId = SocketId(0);
const DRY: [SocketId; 2] = [SocketId(9), SocketId(10)];
const WET: [SocketId; 2] = [SocketId(11), SocketId(12)];
const OUT: [SocketId; 2] = [SocketId(13), SocketId(14)];

/// One output slot: its zone and the per-key route table (output key sent with the On, or
/// [`NO_ROUTE`]). The zone only affects new Ons; an Off always uses the stored route.
#[derive(Clone)]
struct Slot {
    on: bool,
    key_lo: u8,
    key_hi: u8,
    vel_lo: u8,
    vel_hi: u8,
    transpose: i16,
    pass_bend: bool,
    pass_cc: bool,
    pass_pressure: bool,
    route: [u8; KEYS],
    /// Per output key, the input key that currently owns the open note there (or [`NO_ROUTE`]):
    /// two input keys that transpose onto one output key never leave two open Ons.
    owner: [u8; KEYS],
    /// Offset of the last event written to this slot's output in this batch.
    last_offset: u16,
}

impl Slot {
    const fn new() -> Self {
        Self {
            on: false,
            key_lo: 0,
            key_hi: 127,
            vel_lo: 1,
            vel_hi: 127,
            transpose: 0,
            pass_bend: true,
            pass_cc: true,
            pass_pressure: true,
            route: [NO_ROUTE; KEYS],
            owner: [NO_ROUTE; KEYS],
            last_offset: 0,
        }
    }

    fn clear(&mut self) {
        self.route = [NO_ROUTE; KEYS];
        self.owner = [NO_ROUTE; KEYS];
    }

    /// Closes the note that input key `key` opened, if it still owns its output key.
    fn close(&mut self, ctx: &mut ProcessContext<'_>, out: SocketId, offset: u16, key: u8) {
        let routed = self.route[usize::from(key)];
        if routed == NO_ROUTE {
            return;
        }
        self.route[usize::from(key)] = NO_ROUTE;
        if self.owner[usize::from(routed)] == key {
            self.owner[usize::from(routed)] = NO_ROUTE;
            self.emit(ctx, out, offset, NoteKind::Off { key: routed });
        }
    }

    fn holds(&self) -> bool {
        self.owner.iter().any(|r| *r != NO_ROUTE)
    }

    fn accepts(&self, key: u8, velocity: u8) -> bool {
        self.on
            && (self.key_lo..=self.key_hi).contains(&key)
            && (self.vel_lo..=self.vel_hi).contains(&velocity)
    }

    /// Writes an event at `offset` (never earlier than the previous one); false if the buffer is
    /// full.
    fn emit(
        &mut self,
        ctx: &mut ProcessContext<'_>,
        out: SocketId,
        offset: u16,
        kind: NoteKind,
    ) -> bool {
        let offset = offset.max(self.last_offset);
        if ctx.notes_out(out).push(NoteEvent { offset, kind }).is_err() {
            return false;
        }
        self.last_offset = offset;
        true
    }
}

/// The split device.
pub struct NoteSplit {
    slots: [Slot; SLOTS],
    /// Send an `AllOff` on every output at the start of the next batch (after a `reset` that left
    /// notes open).
    flush_all_off: bool,
    /// The bypass param.
    bypassed: bool,
    /// 0 = wet (the inside), 1 = dry (what feeds the container).
    mix: f32,
    fade_step: f32,
    /// First batch after `prepare` or `reset`: snap to the target instead of fading.
    snap: bool,
    /// Batches the bypass has been fully engaged for (after its fade).
    settled: u32,
    /// Batches of full bypass after which the inside is parked (`0` until `prepare`).
    park_after: u32,
    /// The bypass has been fully on for the park time (see [`Device::parked`]).
    parked: bool,
}

/// How long the bypass is fully engaged before the inside is parked, in seconds (the time a
/// bypassed plugin effect parks after). Counted in batches, so live and offline agree.
const PARK_AFTER_SECONDS: f64 = 10.0;

impl NoteSplit {
    /// A split with every slot off.
    pub fn new() -> Self {
        Self {
            slots: [const { Slot::new() }; SLOTS],
            flush_all_off: false,
            bypassed: false,
            mix: 0.0,
            fade_step: fade_step_for(48_000.0),
            snap: true,
            settled: 0,
            park_after: 0,
            parked: false,
        }
    }

    fn target(&self) -> f32 {
        if self.bypassed { 1.0 } else { 0.0 }
    }

    /// The bypass mix of one batch (see the module docs).
    fn blend(&mut self, ctx: &mut ProcessContext<'_>) {
        let target = self.target();
        if self.snap {
            self.mix = target;
            self.snap = false;
        }
        let start = self.mix;
        let mut end = start;
        for ch in 0..2 {
            let (wet, dry) = (*ctx.input(WET[ch]), *ctx.input(DRY[ch]));
            let mut m = start;
            let out = ctx.output(OUT[ch]);
            for i in 0..BATCH {
                if m < target {
                    m = (m + self.fade_step).min(target);
                } else if m > target {
                    m = (m - self.fade_step).max(target);
                }
                out[i] = mix(wet[i], dry[i], m);
            }
            end = m;
        }
        self.mix = end;
        if self.bypassed && self.mix >= 1.0 {
            self.settled = self.settled.saturating_add(1);
            if self.settled >= self.park_after {
                self.parked = true;
            }
        } else {
            self.settled = 0;
            self.parked = false;
        }
    }
}

impl Default for NoteSplit {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for NoteSplit {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &DESCRIPTOR
    }

    fn prepare(&mut self, info: &PrepareInfo) {
        self.reset();
        self.flush_all_off = false;
        self.fade_step = fade_step_for(info.sample_rate.hz());
        let frames = (info.sample_rate.hz() * PARK_AFTER_SECONDS).ceil() as u64;
        self.park_after = (frames / BATCH as u64).clamp(1, u64::from(u32::MAX)) as u32;
    }

    /// The inside is parked once the bypass has been on, after its fade, for the park time; a
    /// switch off lets it go at once (the batch after the param arrives).
    fn parked(&self) -> bool {
        self.parked && self.bypassed
    }

    /// Silent inputs give silent outputs once the crossfade has settled and no `AllOff` waits.
    fn quiescent(&self) -> bool {
        // Counting down to the park is not quiescent: each batch moves the counter.
        let settled = if self.bypassed {
            self.mix >= 1.0 && self.parked
        } else {
            self.mix <= 0.0
        };
        !self.snap && !self.flush_all_off && settled
    }

    fn reset(&mut self) {
        self.snap = true;
        self.settled = 0;
        self.parked = false;
        if self.slots.iter().any(Slot::holds) {
            self.flush_all_off = true;
        }
        for s in &mut self.slots {
            s.clear();
        }
    }

    fn set_param(&mut self, id: ParamId, plain: f32) {
        if id.0 == BYPASS_ID {
            if plain.is_finite() {
                self.bypassed = plain >= 0.5;
            }
            return;
        }
        let id = id.0 as usize;
        let pass_base = SLOTS * PARAMS_PER_SLOT;
        if id >= pass_base {
            let rel = id - pass_base;
            if let Some(slot) = self.slots.get_mut(rel / PASS_PER_SLOT) {
                let on = plain >= 0.5;
                match rel % PASS_PER_SLOT {
                    0 => slot.pass_bend = on,
                    1 => slot.pass_cc = on,
                    _ => slot.pass_pressure = on,
                }
            }
            return;
        }
        let Some(slot) = self.slots.get_mut(id / PARAMS_PER_SLOT) else {
            return;
        };
        let v = plain.round();
        match id % PARAMS_PER_SLOT {
            0 => slot.on = plain >= 0.5,
            1 => slot.key_lo = v.clamp(0.0, 127.0) as u8,
            2 => slot.key_hi = v.clamp(0.0, 127.0) as u8,
            3 => slot.vel_lo = v.clamp(1.0, 127.0) as u8,
            4 => slot.vel_hi = v.clamp(1.0, 127.0) as u8,
            _ => slot.transpose = v.clamp(-48.0, 48.0) as i16,
        }
    }

    /// Both halves (what a harness without stages runs); the engine runs the stages.
    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        self.blend(ctx);
        self.route_notes(ctx);
    }

    fn process_stage(&mut self, stage: u8, ctx: &mut ProcessContext<'_>) {
        if stage == 0 {
            self.route_notes(ctx);
        } else {
            self.blend(ctx);
        }
    }
}

impl NoteSplit {
    /// Stage 0: the notes of every slot.
    fn route_notes(&mut self, ctx: &mut ProcessContext<'_>) {
        for s in &mut self.slots {
            s.last_offset = 0;
        }
        if self.flush_all_off {
            self.flush_all_off = false;
            for (k, s) in self.slots.iter_mut().enumerate() {
                s.emit(ctx, SocketId(1 + k as u16), 0, NoteKind::AllOff);
            }
        }
        let n = ctx.notes_in(NOTES_IN).len();
        for i in 0..n {
            let ev = ctx.notes_in(NOTES_IN)[i];
            for (k, s) in self.slots.iter_mut().enumerate() {
                let out = SocketId(1 + k as u16);
                match ev.kind {
                    NoteKind::On { key, velocity } => {
                        let key = key & 0x7F;
                        let ku = usize::from(key);
                        // A key that is still open on this slot is closed before it is replayed,
                        // so every output stays balanced.
                        s.close(ctx, out, ev.offset, key);
                        let v127 = (velocity * 127.0).round().clamp(1.0, 127.0) as u8;
                        if s.accepts(key, v127) {
                            let shifted = (i16::from(key) + s.transpose).clamp(0, 127) as u8;
                            let su = usize::from(shifted);
                            // Another input key already sounds on this output key: close it.
                            let other = s.owner[su];
                            if other != NO_ROUTE {
                                s.route[usize::from(other)] = NO_ROUTE;
                                s.owner[su] = NO_ROUTE;
                                s.emit(ctx, out, ev.offset, NoteKind::Off { key: shifted });
                            }
                            if s.emit(
                                ctx,
                                out,
                                ev.offset,
                                NoteKind::On {
                                    key: shifted,
                                    velocity,
                                },
                            ) {
                                s.route[ku] = shifted;
                                s.owner[su] = key;
                            }
                        }
                    }
                    NoteKind::Off { key } => s.close(ctx, out, ev.offset, key & 0x7F),
                    NoteKind::AllOff => {
                        s.clear();
                        s.emit(ctx, out, ev.offset, NoteKind::AllOff);
                    }
                    // Channel messages go to every enabled slot, whatever its
                    // zone (a pitch bend or a CC belongs to the whole channel), unless
                    // the slot has the pass flag of that kind off.
                    NoteKind::PitchBend { .. }
                    | NoteKind::Cc { .. }
                    | NoteKind::ChannelPressure { .. } => {
                        let passes = match ev.kind {
                            NoteKind::PitchBend { .. } => s.pass_bend,
                            NoteKind::Cc { .. } => s.pass_cc,
                            _ => s.pass_pressure,
                        };
                        if s.on && passes {
                            s.emit(ctx, out, ev.offset, ev.kind);
                        }
                    }
                    // Key messages follow the per-key route table: they reach only the slots that
                    // opened this key, with the output key of the transposed note.
                    NoteKind::PolyPressure { key, value } => {
                        let routed = s.route[usize::from(key & 0x7F)];
                        if routed != NO_ROUTE && s.pass_pressure {
                            s.emit(
                                ctx,
                                out,
                                ev.offset,
                                NoteKind::PolyPressure { key: routed, value },
                            );
                        }
                    }
                    NoteKind::NoteExpr { key, kind, value } => {
                        let routed = s.route[usize::from(key & 0x7F)];
                        if routed != NO_ROUTE {
                            s.emit(
                                ctx,
                                out,
                                ev.offset,
                                NoteKind::NoteExpr {
                                    key: routed,
                                    kind,
                                    value,
                                },
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
