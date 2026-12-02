//! MIDI recording: live notes captured on the MIDI thread with their
//! engine frame, converted to song ticks on the UI thread, and written as note clips.
//!
//! # Design
//!
//! - **Capture.** The MIDI forwarder keeps routing every note live as before. While recording
//!   is armed, each note it sends to an *armed* device is also offered to the [`RecordTap`]:
//!   `(device, event, engine frame E)` goes into a preallocated list behind a short mutex
//!   shared only by the MIDI thread and the UI thread (never the audio thread). The
//!   MIDI thread never allocates there: a full list drops the event and counts it.
//! - **Conversion.** Every UI frame the core drains the tap and converts `E` to a song tick
//!   with [`atomik_engine::SongSnapshot::position_at`] and the latest published
//!   [`TransportState`] (exact in song frames, including loop wraps). Events that arrive
//!   before the engine reports `playing` wait for the first playing state.
//! - **Pre-count.** A take that starts with a count-in ([`Take::counting_in`]) records nothing
//!   until the song starts: the engine reports `playing` false while it counts, and the events
//!   that fall before the song's first frame (the engine frame the count state announces) are
//!   dropped, so the origin and the clip start at the position the count-in held.
//! - **Loop wraps: one clip per pass, stacked as takes.** Each loop pass (`loop_count` since
//!   the take began) is its own *lap*. A note still held when the loop wraps is closed at the
//!   loop end of its lap; its later note-off is ignored. On stop, every lap with notes becomes
//!   one clip, in lap order. The app puts a track's clips on its note lane as one take group
//!   (`SongCommand::NewTakeGroup`, one undo step) when there are several, so the passes are
//!   stacked takes and the last one plays until the user picks or comps another; a single clip
//!   (no loop, or the loop never wrapped) is a plain `AddClip` as before. In the **Layer** record
//!   mode the laps become one merged clip instead and the take goes into the clip under it
//!   (see [`crate::record_over`]).
//! - **Clip range.** A lap covers the recorded time (lap 0: from the take's start to the loop
//!   end or the stop; later laps: from the loop start), widened to its notes, rounded out to
//!   whole bars. Notes are relative to the clip start, sorted by `(tick, key)`, without
//!   duplicates, with lengths of at least one tick.
//! - **Controller data.** Pitch bend, channel and polyphonic aftertouch and every CC that reaches
//!   an armed device are recorded as controller lanes of the lap's clip (`Clip::controllers`),
//!   one lane per kind, on the same laps and rounded-out range as the notes; a lap with
//!   controller events and no notes still makes a clip (unless the take is told to write such
//!   laps to the track's own lanes, see below). A recorded value holds until the next
//!   one, so the points are `Step`; a burst of events closer than `PPQ / 128` ticks (3.9 ms at
//!   120 BPM) keeps its last value at the burst's first tick, and a point that repeats the value
//!   before it is dropped. Input quantize does not touch them.
//! - **Controllers without a note clip.** With [`Take::controllers_to_tracks`] a lap that has
//!   controller events and no notes makes no clip: [`Take::finish_all`] returns it as a
//!   [`ControllerPass`], the lanes in song ticks with the time the lap covers, and the app lays
//!   it over the track's own controller lanes (`Track::controllers`), replacing what the lanes
//!   held in that time.
//! - **Per-note expression (MPE).** A note's pitch (semitones), pressure and slide events that reach
//!   an armed device while the note is held are kept with the note and written to the clip as its
//!   per-note expression (see [`atomik_model::note_expression`]): a burst closer than about 5 ms
//!   keeps its last value, a point that repeats the value before it is dropped, and a note keeps at
//!   most 1024 points per curve. Input quantize moves the note and its curves together; a loop
//!   pass that wraps a held note ends its expression with the note.
//! - **Input quantize** ([`InputQuantize`]): note starts snap to the nearest 1/8 or 1/16
//!   before the clip is made; lengths are kept.
//! - Notes still held at stop are closed at the stop position.

use atomik_core::{ExprKind, MeterTable, NoteKind, PPQ};
use atomik_engine::{DeviceInstanceId, ScheduledNote, SongPosition, TransportState};
use atomik_model::automation_rec::{Segment, lane_points};
use atomik_model::controller::canonical;
use atomik_model::note_expression::record_curve;
use atomik_model::{
    AutomationPoint, Clip, ClipContent, ClipId, ControllerKind, ControllerLane, Curve, DeviceKey,
    ExpressionKind, MAX_PARAM_LANES, MidiData, Note, NoteExpression, ParamLane,
};
use atomik_ui::quantize_panel::GRIDS;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// Most captured events waiting for the UI thread; more are dropped (and counted).
pub const TAP_CAPACITY: usize = 4096;

/// One captured live note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordedNote {
    /// Engine device that received it.
    pub device: DeviceInstanceId,
    /// `On` or `Off` (an `AllOff` is not recorded).
    pub kind: NoteKind,
    /// Engine frame it was scheduled at (the `ScheduledNote::frame` timeline).
    pub frame: u64,
}

/// Input quantize applied to recorded note starts: a grid in ticks, or none.
///
/// Saved as the grid's name from the quantize panel (`1/8`, `1/16 triplet`, ...) or `off`; the
/// older `off`, `1/8` and `1/16` values load unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputQuantize {
    /// The grid in ticks, `None` when off.
    pub grid_ticks: Option<i64>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum QuantizeRepr {
    Name(String),
    Ticks(i64),
}

impl Serialize for InputQuantize {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.grid_ticks {
            None => s.serialize_str("off"),
            Some(t) => match GRIDS.iter().find(|g| g.1 == t) {
                Some(g) => s.serialize_str(g.0),
                None => s.serialize_i64(t),
            },
        }
    }
}

impl<'de> Deserialize<'de> for InputQuantize {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match QuantizeRepr::deserialize(d)? {
            QuantizeRepr::Ticks(t) if t > 0 => Ok(Self::on(t)),
            QuantizeRepr::Ticks(_) => Ok(Self::OFF),
            QuantizeRepr::Name(n) => {
                let n = n.trim().to_ascii_lowercase();
                if n == "off" {
                    return Ok(Self::OFF);
                }
                GRIDS
                    .iter()
                    .find(|g| g.0 == n)
                    .map(|g| Self::on(g.1))
                    .ok_or_else(|| serde::de::Error::custom(format!("unknown quantize `{n}`")))
            }
        }
    }
}

impl InputQuantize {
    /// Notes keep their played position.
    pub const OFF: Self = Self { grid_ticks: None };
    /// Starts snap to 1/8 notes.
    pub const EIGHTH: Self = Self::on(PPQ / 2);
    /// Starts snap to 1/16 notes.
    pub const SIXTEENTH: Self = Self::on(PPQ / 4);

    /// Starts snap to a grid of `ticks` (off when not positive).
    pub const fn on(ticks: i64) -> Self {
        Self {
            grid_ticks: if ticks > 0 { Some(ticks) } else { None },
        }
    }

    /// The grid in ticks, `None` when off.
    pub fn grid(self) -> Option<i64> {
        self.grid_ticks
    }

    /// Display label.
    pub fn label(self) -> &'static str {
        match self.grid_ticks {
            None => "Off",
            Some(t) => GRIDS.iter().find(|g| g.1 == t).map_or("Custom", |g| g.0),
        }
    }
}

#[derive(Debug, Default)]
struct TapInner {
    armed: Vec<DeviceInstanceId>,
    events: Vec<RecordedNote>,
}

/// The capture point between the MIDI thread and the UI thread (module docs).
#[derive(Debug)]
pub struct RecordTap {
    inner: Mutex<TapInner>,
    dropped: AtomicU64,
}

impl Default for RecordTap {
    fn default() -> Self {
        Self::new()
    }
}

impl RecordTap {
    /// A disarmed tap with room for [`TAP_CAPACITY`] events.
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(TapInner {
                armed: Vec::new(),
                events: Vec::with_capacity(TAP_CAPACITY),
            }),
            dropped: AtomicU64::new(0),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, TapInner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Arms the tap for `devices` (UI thread); an empty list disarms it and discards what
    /// was not drained.
    pub fn set_armed(&self, devices: &[DeviceInstanceId]) {
        let mut inner = self.lock();
        inner.armed.clear();
        inner.armed.extend_from_slice(devices);
        if devices.is_empty() {
            inner.events.clear();
        }
    }

    /// Offers a note the forwarder just sent (MIDI thread): kept when its device is armed.
    /// Never allocates.
    pub fn offer(&self, note: &ScheduledNote) {
        if matches!(note.kind, NoteKind::AllOff) {
            return;
        }
        let mut inner = self.lock();
        if !inner.armed.contains(&note.device) {
            return;
        }
        if inner.events.len() < inner.events.capacity() {
            inner.events.push(RecordedNote {
                device: note.device,
                kind: note.kind,
                frame: note.frame,
            });
        } else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Moves the captured events into `out` (UI thread).
    pub fn drain(&self, out: &mut Vec<RecordedNote>) {
        // `append` leaves the list empty with its capacity (the MIDI thread never allocates).
        out.append(&mut self.lock().events);
    }

    /// Events dropped because the list was full.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

/// Events closer than this to the previous kept controller point (in ticks) are folded into it.
const CTL_COALESCE: i64 = PPQ / 128;

/// The controller events of one lap, by kind, as `(tick, value)` in arrival order.
type CtlTake = BTreeMap<ControllerKind, Vec<(i64, f32)>>;

/// The note event of a note-tap message (see `atomik_engine::EngineHandle::tap_notes`): a note on
/// (`0x90`) or a note off (`0x80`); anything else is `None`.
pub fn note_of_midi(bytes: &[u8]) -> Option<NoteKind> {
    match *bytes {
        [0x90, key, velocity] if velocity > 0 => Some(NoteKind::On {
            key,
            velocity: f32::from(velocity) / 127.0,
        }),
        [0x80, key, _] | [0x90, key, 0] => Some(NoteKind::Off { key }),
        _ => None,
    }
}

/// The step points of recorded controller events `raw` (arrival order, song ticks), relative to
/// the clip `start` (the module docs: a burst keeps its last value, repeats are dropped).
fn record_points(raw: &[(i64, f32)], start: i64) -> Vec<AutomationPoint> {
    let mut sorted = raw.to_vec();
    sorted.sort_by_key(|p| p.0); // stable: equal ticks keep their order
    let mut kept: Vec<(i64, f32)> = Vec::new();
    for (tick, value) in sorted {
        match kept.last_mut() {
            Some(last) if tick - last.0 < CTL_COALESCE => last.1 = value,
            _ => kept.push((tick, value)),
        }
    }
    kept.dedup_by(|b, a| b.1.to_bits() == a.1.to_bits());
    kept.into_iter()
        .map(|(tick, value)| AutomationPoint {
            tick: tick - start,
            value,
            curve: Curve::Step,
        })
        .collect()
}

/// The per-note expression events of one note being recorded, as `(ticks after the note start,
/// value)` in arrival order: tuning in semitones, pressure and slide `0..=1`.
#[derive(Debug, Clone, Default, PartialEq)]
struct NoteCurves {
    pitch: Vec<(i64, f32)>,
    pressure: Vec<(i64, f32)>,
    timbre: Vec<(i64, f32)>,
}

impl NoteCurves {
    fn push(&mut self, kind: ExprKind, after: i64, value: f32) {
        match kind {
            ExprKind::Tuning => self.pitch.push((after, value)),
            ExprKind::Pressure => self.pressure.push((after, value)),
            ExprKind::Slide => self.timbre.push((after, value)),
            // Volume and pan are not recorded.
            ExprKind::Volume | ExprKind::Pan => {}
        }
    }
}

/// A note being recorded or finished, in song ticks.
#[derive(Debug, Clone, PartialEq)]
struct TakeNote {
    tick: i64,
    length: i64,
    key: u8,
    velocity: f32,
    /// What the note's channel did while it sounded (MPE).
    expr: NoteCurves,
}

/// A note of a running take, for display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewNote {
    /// Song tick the note starts at.
    pub tick: i64,
    /// Length in ticks (a held note: up to the playhead).
    pub length: i64,
    /// Key.
    pub key: u8,
}

/// A running take as shown while recording: where it started and the notes so far.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TakePreview {
    /// Song tick the take started at, once the transport reported playing.
    pub start: Option<i64>,
    /// The captured notes, in time order.
    pub notes: Vec<PreviewNote>,
}

/// What a device parameter did during one lap of a take: the stretches written (song ticks, see
/// [`Segment`]). [`Take::finish_all`] writes it as a parameter lane of the lap's clip.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamPass {
    /// The lap (0 for the first pass, one more after each loop wrap).
    pub lap: u64,
    /// The device whose parameter moved.
    pub device: DeviceKey,
    /// The parameter's key.
    pub param: String,
    /// The stretches written, in order.
    pub segments: Vec<Segment>,
    /// The thinning tolerance in value units.
    pub tolerance: f32,
}

/// One recording pass over the armed tracks (module docs).
#[derive(Debug, Clone)]
pub struct Take {
    /// Parameter moves to write into the clips as parameter lanes.
    param_passes: Vec<ParamPass>,
    tracks: BTreeMap<DeviceInstanceId, DeviceKey>,
    /// The note lanes each armed track records to, ascending (picked in the arrangement when
    /// the take began): every pass is written to each of them.
    lanes: BTreeMap<DeviceKey, Vec<usize>>,
    loop_range: Option<(i64, i64)>,
    /// The song's meter map: a clip is rounded out to its bar lines.
    meter: MeterTable,
    /// `(tick, loop_count)` of the first playing state.
    origin: Option<(i64, u64)>,
    held: BTreeMap<(DeviceInstanceId, u8), (u64, i64, f32)>,
    /// The expression events of each held note.
    held_expr: BTreeMap<(DeviceInstanceId, u8), NoteCurves>,
    notes: BTreeMap<(DeviceInstanceId, u64), Vec<TakeNote>>,
    /// Controller events by device and lap.
    controllers: BTreeMap<(DeviceInstanceId, u64), CtlTake>,
    /// Events waiting for a playing transport state.
    pending: Vec<RecordedNote>,
    /// The take starts with a count-in: events before the song starts are dropped.
    count_in: bool,
    /// A lap of controller events without notes is a [`ControllerPass`], not a clip.
    controllers_to_tracks: bool,
    /// The engine frame the song starts at, once a count state announced it.
    song_start: u64,
}

impl Take {
    /// A take on `tracks` (engine id, device key and the note lane it records to), with the song
    /// loop range when the loop is enabled, and the song's meter map (the bar lines a clip is
    /// rounded to).
    pub fn new(
        tracks: impl IntoIterator<Item = (DeviceInstanceId, DeviceKey, usize)>,
        loop_range: Option<(i64, i64)>,
        meter: MeterTable,
    ) -> Self {
        let tracks: Vec<_> = tracks.into_iter().collect();
        Self {
            param_passes: Vec::new(),
            lanes: tracks
                .iter()
                .map(|(_, k, l)| (k.clone(), vec![*l]))
                .collect(),
            tracks: tracks.into_iter().map(|(id, k, _)| (id, k)).collect(),
            loop_range: loop_range.filter(|(s, e)| s < e),
            meter,
            origin: None,
            held: BTreeMap::new(),
            held_expr: BTreeMap::new(),
            notes: BTreeMap::new(),
            controllers: BTreeMap::new(),
            pending: Vec::new(),
            count_in: false,
            controllers_to_tracks: false,
            song_start: 0,
        }
    }

    /// Marks the take as starting with a count-in (the pre-count): nothing played before the
    /// song starts is recorded.
    #[must_use]
    pub fn counting_in(mut self, on: bool) -> Self {
        self.count_in = on;
        self
    }

    /// Makes a lap of controller events and no notes a [`ControllerPass`] for the track's own
    /// lanes instead of a clip with only controllers (see the module docs).
    #[must_use]
    pub fn controllers_to_tracks(mut self, on: bool) -> Self {
        self.controllers_to_tracks = on;
        self
    }

    /// Records `device`'s notes to every lane of `lanes` (sorted, without repeats; an empty
    /// list changes nothing) instead of the one lane it was given.
    #[must_use]
    pub fn to_lanes(mut self, device: &DeviceKey, lanes: &[usize]) -> Self {
        let mut lanes = lanes.to_vec();
        lanes.sort_unstable();
        lanes.dedup();
        if !lanes.is_empty()
            && let Some(slot) = self.lanes.get_mut(device)
        {
            *slot = lanes;
        }
        self
    }

    /// Hands the take the parameter moves of its laps: [`Self::finish_all`] writes each as a
    /// parameter lane of its lap's clip (the first clip of the lap; a lap without notes makes a
    /// clip with no notes on the first armed track).
    #[must_use]
    pub fn with_param_passes(mut self, passes: Vec<ParamPass>) -> Self {
        self.param_passes = passes;
        self
    }

    /// The note lanes each armed track records to.
    pub fn lanes(&self) -> &BTreeMap<DeviceKey, Vec<usize>> {
        &self.lanes
    }

    /// The armed devices.
    pub fn devices(&self) -> Vec<DeviceInstanceId> {
        self.tracks.keys().copied().collect()
    }

    /// Where the take started (tick, loop count), once the engine reported playing.
    pub fn origin(&self) -> Option<(i64, u64)> {
        self.origin
    }

    /// Feeds events and the latest transport state. `position` converts an engine frame to
    /// a song position under `state` (the app passes `SongSnapshot::position_at`). Events
    /// wait while the state is not playing.
    pub fn feed(
        &mut self,
        events: &[RecordedNote],
        state: &TransportState,
        position: impl Fn(&TransportState, u64) -> SongPosition,
    ) {
        self.pending.extend_from_slice(events);
        if self.count_in {
            if state.pre_roll_frames > 0 {
                self.song_start = state.engine_frame + state.pre_roll_frames;
            }
            let start = self.song_start;
            self.pending.retain(|e| e.frame >= start);
        }
        if !state.playing {
            return;
        }
        if self.origin.is_none() {
            self.origin = Some((state.tick, state.loop_count));
        }
        let pending = std::mem::take(&mut self.pending);
        for ev in pending {
            let pos = position(state, ev.frame);
            self.event(ev.device, ev.kind, pos);
        }
    }

    /// Drops every note and controller point captured so far (and the notes still held), so the
    /// take goes on with what is played from now on. The take keeps running and its start
    /// stays; events still waiting for the transport are dropped too.
    pub fn discard_notes(&mut self) {
        self.held.clear();
        self.held_expr.clear();
        self.notes.clear();
        self.controllers.clear();
        self.pending.clear();
    }

    /// What the take shows while it runs: its start and the notes captured so far, held ones
    /// ending at `now` (song ticks). Not a clip: nothing here is saved or undoable.
    pub fn preview(&self, now: i64) -> TakePreview {
        TakePreview {
            start: self.origin.map(|o| o.0),
            notes: self.preview_notes(None, now),
        }
    }

    /// The preview of each armed track: its device, a note lane it records to and the notes
    /// captured on it so far (one entry per lane when a track records to several).
    pub fn track_previews(&self, now: i64) -> Vec<(DeviceKey, usize, Vec<PreviewNote>)> {
        let mut out = Vec::new();
        for (id, key) in &self.tracks {
            let notes = self.preview_notes(Some(*id), now);
            let lanes = self.lanes.get(key).map_or(&[0][..], Vec::as_slice);
            for &lane in lanes {
                out.push((key.clone(), lane, notes.clone()));
            }
        }
        out
    }

    fn preview_notes(&self, only: Option<DeviceInstanceId>, now: i64) -> Vec<PreviewNote> {
        let wanted = |d: DeviceInstanceId| only.is_none_or(|o| o == d);
        let mut notes: Vec<PreviewNote> = self
            .notes
            .iter()
            .filter(|((d, _), _)| wanted(*d))
            .flat_map(|(_, v)| v)
            .map(|n| PreviewNote {
                tick: n.tick,
                length: n.length,
                key: n.key,
            })
            .collect();
        notes.extend(self.held.iter().filter(|((d, _), _)| wanted(*d)).map(
            |((_, key), &(_, tick, _))| PreviewNote {
                tick,
                length: (now - tick).max(1),
                key: *key,
            },
        ));
        notes.sort_by_key(|n| (n.tick, n.key));
        notes
    }

    fn lap(&self, loop_count: u64) -> u64 {
        loop_count.saturating_sub(self.origin.map_or(0, |o| o.1))
    }

    /// Closes a held note started in `lap` at song tick `end` (or at the loop end of its
    /// lap when the transport has wrapped since).
    fn close(&mut self, device: DeviceInstanceId, key: u8, now_lap: u64, end: i64) {
        let Some((lap, tick, velocity)) = self.held.remove(&(device, key)) else {
            return;
        };
        let end = match (lap < now_lap, self.loop_range) {
            (true, Some((_, le))) => le,
            _ => end,
        };
        let expr = self.held_expr.remove(&(device, key)).unwrap_or_default();
        self.notes.entry((device, lap)).or_default().push(TakeNote {
            tick,
            length: (end - tick).max(1),
            key,
            velocity,
            expr,
        });
    }

    fn event(&mut self, device: DeviceInstanceId, kind: NoteKind, pos: SongPosition) {
        if !self.tracks.contains_key(&device) {
            return;
        }
        let lap = self.lap(pos.loop_count);
        let tick = pos.tick.0.max(0);
        match kind {
            NoteKind::On { key, velocity } => {
                self.close(device, key, lap, tick);
                let velocity = if velocity > 0.0 {
                    velocity.min(1.0)
                } else {
                    1.0
                };
                self.held.insert((device, key), (lap, tick, velocity));
            }
            NoteKind::Off { key } => self.close(device, key, lap, tick),
            NoteKind::AllOff => {
                let keys: Vec<u8> = self
                    .held
                    .keys()
                    .filter(|(d, _)| *d == device)
                    .map(|(_, k)| *k)
                    .collect();
                for key in keys {
                    self.close(device, key, lap, tick);
                }
            }
            // A note's expression joins the note it belongs to (the note held on that key in this
            // lap); one for a key that is not held, or that began in an earlier lap, is dropped.
            NoteKind::NoteExpr { key, kind, value } => {
                if let Some(&(held_lap, start, _)) = self.held.get(&(device, key))
                    && held_lap == lap
                {
                    self.held_expr.entry((device, key)).or_default().push(
                        kind,
                        (tick - start).max(0),
                        value,
                    );
                }
            }
            // Pitch bend, aftertouch and CC become controller points.
            other => {
                if let Some((kind, value)) = ControllerKind::from_note(other) {
                    self.controllers
                        .entry((device, lap))
                        .or_default()
                        .entry(kind)
                        .or_default()
                        .push((tick, kind.clamp(value)));
                }
            }
        }
    }

    /// Ends the take at `stop` (the transport position when recording stopped): closes held
    /// notes there and returns one clip per (device, lap) with notes, in device then lap
    /// order, ready for `SongCommand::AddClip` on the track's lane ([`Self::lanes`]).
    pub fn finish(self, stop: SongPosition, quantize: InputQuantize) -> Vec<(DeviceKey, Clip)> {
        self.finish_all(stop, quantize).clips
    }

    /// [`Self::finish`] with the controller passes too: the laps that are controller events only
    /// when the take writes those to the tracks ([`Self::controllers_to_tracks`]).
    pub fn finish_all(mut self, stop: SongPosition, quantize: InputQuantize) -> Finished {
        let stop_lap = self.lap(stop.loop_count);
        let held: Vec<(DeviceInstanceId, u8)> = self.held.keys().copied().collect();
        for (device, key) in held {
            self.close(device, key, stop_lap, stop.tick.0.max(0));
        }
        let origin = self.origin.map_or(stop.tick.0, |o| o.0).max(0);
        let mut out = Vec::new();
        let mut passes = Vec::new();
        let mut note_laps = std::mem::take(&mut self.notes);
        let mut ctl_laps = std::mem::take(&mut self.controllers);
        let mut laps: BTreeSet<(DeviceInstanceId, u64)> =
            note_laps.keys().chain(ctl_laps.keys()).copied().collect();
        // The parameter moves of a lap go to its first clip; a lap with moves and no notes gets a
        // clip of its own on the first armed track.
        let param_passes = std::mem::take(&mut self.param_passes);
        let mut param_target: BTreeMap<u64, DeviceInstanceId> = BTreeMap::new();
        for pass in &param_passes {
            if param_target.contains_key(&pass.lap) {
                continue;
            }
            let target = laps
                .iter()
                .find(|(_, l)| *l == pass.lap)
                .map(|(d, _)| *d)
                .or_else(|| self.tracks.keys().next().copied());
            if let Some(target) = target {
                param_target.insert(pass.lap, target);
                laps.insert((target, pass.lap));
            }
        }
        for (device, lap) in laps {
            let here: Vec<&ParamPass> = param_passes
                .iter()
                .filter(|p| p.lap == lap && param_target.get(&lap) == Some(&device))
                .collect();
            let mut notes = note_laps.remove(&(device, lap)).unwrap_or_default();
            let ctl = ctl_laps.remove(&(device, lap)).unwrap_or_default();
            let Some(key) = self.tracks.get(&device).cloned() else {
                continue;
            };
            if let Some(grid) = quantize.grid() {
                for n in &mut notes {
                    n.tick = (n.tick + grid / 2).div_euclid(grid) * grid;
                }
            }
            notes.sort_by_key(|n| (n.tick, n.key));
            notes.dedup_by(|b, a| (a.tick, a.key) == (b.tick, b.key));
            // The recorded time of this lap.
            let (from, to) = match self.loop_range {
                Some((ls, le)) => {
                    let from = if lap == 0 { origin } else { ls };
                    let to = if lap < stop_lap { le } else { stop.tick.0 };
                    (from, to)
                }
                None => (origin, stop.tick.0),
            };
            if self.controllers_to_tracks && notes.is_empty() && !ctl.is_empty() && here.is_empty()
            {
                let ticks = || ctl.values().flatten().map(|p| p.0);
                let first = ticks().min().map_or(from, |t| t.min(from)).max(0);
                let last = ticks().max().map_or(to, |t| (t + 1).max(to));
                let lanes = canonical(
                    ctl.into_iter()
                        .map(|(kind, raw)| ControllerLane::new(kind, record_points(&raw, 0)))
                        .collect(),
                );
                passes.push((
                    key,
                    ControllerPass {
                        from: first,
                        to: last,
                        lanes,
                    },
                ));
                continue;
            }
            let ctl_ticks = ctl.values().flatten().map(|p| p.0);
            let first = notes
                .iter()
                .map(|n| n.tick)
                .chain(ctl_ticks.clone())
                .min()
                .unwrap_or(from);
            let last = notes
                .iter()
                .map(|n| n.tick + n.length)
                .chain(ctl_ticks.map(|t| t + 1))
                .max()
                .unwrap_or(to);
            let meter = self.meter.map();
            let floor_bar = |t: i64| meter.bar_start(meter.bar_at(t));
            let start = floor_bar(from.min(first).max(0));
            let end = to.max(last).max(start + 1);
            let end = if floor_bar(end) == end {
                end
            } else {
                meter.next_bar_line(end)
            };
            let content = notes
                .iter()
                .map(|n| Note::new(n.tick - start, n.length.max(1), n.key, n.velocity))
                .collect();
            let expression = notes
                .iter()
                .map(|n| {
                    let mut e = NoteExpression::new(n.tick - start, n.key);
                    e.pitch = record_curve(ExpressionKind::Pitch, &n.expr.pitch);
                    e.pressure = record_curve(ExpressionKind::Pressure, &n.expr.pressure);
                    e.timbre = record_curve(ExpressionKind::Timbre, &n.expr.timbre);
                    e
                })
                .collect();
            let controllers = canonical(
                ctl.into_iter()
                    .map(|(kind, raw)| ControllerLane::new(kind, record_points(&raw, start)))
                    .collect(),
            );
            let mut param_lanes = atomik_model::param_lane::canonical_params(
                here.iter()
                    .map(|p| {
                        ParamLane::new(
                            p.device.clone(),
                            p.param.clone(),
                            lane_points(&p.segments, start, p.tolerance),
                        )
                    })
                    .collect(),
            );
            param_lanes.truncate(MAX_PARAM_LANES);
            out.push((
                key,
                Clip {
                    id: ClipId(0),
                    start,
                    length: end - start,
                    offset: 0,
                    loop_length: None,
                    muted: false,
                    name: None,
                    color: None,
                    scale: None,
                    controllers,
                    param_lanes,
                    midi: std::sync::Arc::new(
                        MidiData {
                            expression,
                            ..Default::default()
                        }
                        .canonical(),
                    ),
                    groove: None,
                    follow_song_key: true,
                    pattern_offset: 0,
                    grid: None,
                    content: ClipContent::Notes(content),
                },
            ));
        }
        Finished { clips: out, passes }
    }
}

/// What [`Take::finish_all`] returns: the clips and the controller passes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Finished {
    /// One clip per (device, lap) with notes (and, unless the take writes them to the tracks,
    /// with controller events only), in device then lap order.
    pub clips: Vec<(DeviceKey, Clip)>,
    /// The laps of controller events and no notes, per device in lap order.
    pub passes: Vec<(DeviceKey, ControllerPass)>,
}

/// Controller events recorded without notes, for the track's own lanes: the lanes in song ticks
/// (`Step` points, a burst keeping its last value) and the song time the lap covered.
#[derive(Debug, Clone, PartialEq)]
pub struct ControllerPass {
    /// First song tick of the recorded time.
    pub from: i64,
    /// End of the recorded time (exclusive).
    pub to: i64,
    /// The recorded lanes, sorted by kind.
    pub lanes: Vec<ControllerLane>,
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
