//! Live MIDI input with a retargetable destination, from any number of ports at once.
//!
//! `atomik_midi_io::open_input` binds one fixed `(device, socket)` target and consumes the
//! engine's single [`LiveNoteSender`], so it cannot follow the selected device. This module is
//! the app-side workaround (contract gap reported): it reuses midi-io's pure [`parse`] and
//! [`event_frame`] and connects midir itself. Each note is routed through a [`NoteRouter`] to
//! the target currently published in the shared [`NoteTarget`] cell, so one sender serves
//! every device.
//!
//! # Several ports
//!
//! The engine has one live queue with one producer, so every open port (and the audition and
//! Piano Keys paths) pushes through one [`LiveFeed`] behind a short mutex: the MIDI threads and
//! the UI thread take it, the audio thread never does (it only consumes the queue). Each port
//! has its own parser, running status and [`NoteRouter`], so a note-off follows its note-on
//! whatever the target did in between. The feed keeps the queue ordered across ports (a note is
//! never stamped before one already queued) and never stamps a note more than two buffers past
//! the host frame, so a stamp from a stale clock cannot hold back the notes behind it (the
//! engine only looks at the head of the queue).

use crate::midi_control::ControlHub;
use crate::record::RecordTap;
use crate::target::{NoteRouter, NoteTarget, Target, port_key};
use atomik_core::{MpeZones, NoteKind};
use atomik_engine::{EngineError, FrameClock, LiveNoteSender, ScheduledNote};
use atomik_midi_io::mpe::{Events, MpeInput};
use atomik_midi_io::{
    MMC_ALL_DEVICES, MidiError, RunningStatus, event_frame, parse, parse_message, parse_mmc_for,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

/// How many buffers past the host frame a live note may be stamped.
const MAX_AHEAD_BUFFERS: u64 = 2;

/// The engine's live note producer, shared by every MIDI input and the audition path: it orders
/// and bounds the frames of what it queues.
#[derive(Debug)]
pub struct LiveFeed {
    sender: LiveNoteSender,
    /// The frame of the last note queued: the next one is not stamped before it.
    last_frame: u64,
}

impl LiveFeed {
    /// A feed over the engine's live producer.
    pub fn new(sender: LiveNoteSender) -> Self {
        Self {
            sender,
            last_frame: 0,
        }
    }

    /// The frame a note stamped `frame` is queued at: never before the last queued note, never
    /// after `ceiling` (when there is one; the ceiling wins, a note is never held back).
    pub fn admit(&mut self, frame: u64, ceiling: Option<u64>) -> u64 {
        let frame = frame.max(self.last_frame);
        let frame = ceiling.map_or(frame, |c| frame.min(c));
        self.last_frame = frame;
        frame
    }

    /// Queues `note` at its admitted frame.
    ///
    /// # Errors
    /// [`EngineError::QueueFull`] when the live queue is full.
    pub fn push(
        &mut self,
        mut note: ScheduledNote,
        ceiling: Option<u64>,
    ) -> Result<(), EngineError> {
        note.frame = self.admit(note.frame, ceiling);
        self.sender.push(note)
    }
}

/// Everything a MIDI input needs to feed the engine. Cloning it shares the feed and the cells:
/// each open port holds a clone.
#[derive(Debug, Clone)]
pub struct MidiLink {
    /// The engine's live note producer, shared by every port.
    pub feed: Arc<Mutex<LiveFeed>>,
    /// The audio callback's frame clock.
    pub clock: Arc<FrameClock>,
    /// The current notes target.
    pub target: Arc<NoteTarget>,
    /// Engine sample rate in Hz.
    pub sample_rate: f64,
    /// Scheduling latency in frames (one host buffer); updated when the host reports it.
    pub latency: Arc<AtomicU64>,
    /// Recording capture: every note sent is offered to it.
    pub tap: Arc<RecordTap>,
    /// The control path: every parsed message goes to its inbox for the mappings, and its
    /// consume list decides which messages never reach the notes.
    pub hub: Arc<ControlHub>,
    /// The port's notes play the target (a keyboard). Off: the port feeds the mappings only.
    pub plays_notes: bool,
    /// The port plays MPE (one note per channel) with these zones until the controller sends
    /// others; `None` reads the port as ordinary MIDI.
    pub mpe: Option<MpeZones>,
    /// Milliseconds every event of the port is placed later on the timeline (negative: earlier).
    pub offset_ms: i32,
    /// The machine control device number the port answers to (`7F`: every device).
    pub mmc_device: u8,
    /// The name the port is known by in the routing table (the name in the settings); empty
    /// reads the port's own name.
    pub route_name: Arc<str>,
}

impl MidiLink {
    /// A link over the engine's live producer.
    pub fn new(
        sender: LiveNoteSender,
        clock: Arc<FrameClock>,
        target: Arc<NoteTarget>,
        sample_rate: f64,
        latency: Arc<AtomicU64>,
        tap: Arc<RecordTap>,
        hub: Arc<ControlHub>,
    ) -> Self {
        Self {
            feed: Arc::new(Mutex::new(LiveFeed::new(sender))),
            clock,
            target,
            sample_rate,
            latency,
            tap,
            hub,
            plays_notes: true,
            mpe: None,
            offset_ms: 0,
            mmc_device: MMC_ALL_DEVICES,
            route_name: Arc::from(""),
        }
    }

    /// This link for a port that answers to machine control device number `device` (`7F`: every
    /// device).
    pub fn with_mmc_device(&self, device: u8) -> Self {
        Self {
            mmc_device: device.min(MMC_ALL_DEVICES),
            ..self.clone()
        }
    }

    /// This link for a port the routing table knows as `name`.
    pub fn with_route_name(&self, name: &str) -> Self {
        Self {
            route_name: Arc::from(name),
            ..self.clone()
        }
    }

    /// This link for a port whose events are placed `offset_ms` milliseconds later (negative:
    /// earlier).
    pub fn with_offset_ms(&self, offset_ms: i32) -> Self {
        Self {
            offset_ms,
            ..self.clone()
        }
    }

    /// This link for a port that plays notes or only feeds the mappings.
    pub fn with_plays_notes(&self, plays_notes: bool) -> Self {
        Self {
            plays_notes,
            ..self.clone()
        }
    }

    /// This link for a port that plays MPE with `zones` (`None`: ordinary MIDI).
    pub fn with_mpe(&self, zones: Option<MpeZones>) -> Self {
        Self {
            mpe: zones,
            ..self.clone()
        }
    }

    /// Queues `note` through the shared feed, stamped no later than two buffers past the host
    /// frame now.
    ///
    /// # Errors
    /// [`EngineError::QueueFull`] when the live queue is full.
    pub fn push(&self, note: ScheduledNote) -> Result<(), EngineError> {
        // A note for the library preview that has the keyboard goes to its worker, not the engine.
        if (note.device, note.socket) == crate::preview_notes::PREVIEW_TARGET {
            return if self.target.preview().push(note.kind) {
                Ok(())
            } else {
                Err(EngineError::QueueFull)
            };
        }
        let ceiling = self.ceiling(timing::now());
        let mut feed = self.feed.lock().unwrap_or_else(PoisonError::into_inner);
        feed.push(note, ceiling)
    }

    /// The latest frame a note may be stamped for at `now`: the host frame plus two buffers.
    /// `None` before the clock published.
    fn ceiling(&self, now: Instant) -> Option<u64> {
        let (frame, at) = self.clock.read()?;
        let latency = self.latency.load(Ordering::Relaxed);
        let elapsed = now.saturating_duration_since(at).as_secs_f64() * self.sample_rate;
        Some(
            frame
                .saturating_add(elapsed as u64)
                .saturating_add(latency.saturating_mul(MAX_AHEAD_BUFFERS)),
        )
    }

    /// Sends one note to `target` as if it arrived now (audition): timestamped like
    /// live MIDI (frame clock plus one buffer of latency), on the same live queue.
    ///
    /// # Errors
    /// [`EngineError::QueueFull`] when the live queue is full.
    pub fn send_now(&self, target: Target, kind: NoteKind) -> Result<(), EngineError> {
        let note = self.note_now(target, kind);
        self.push(note)
    }

    /// [`Self::send_now`] for played input (the Piano Keys): the note is also offered to the
    /// recording tap, as a note from the MIDI input is, so a take captures it.
    ///
    /// # Errors
    /// [`EngineError::QueueFull`] when the live queue is full.
    pub fn play_now(&self, target: Target, kind: NoteKind) -> Result<(), EngineError> {
        let note = self.note_now(target, kind);
        self.push(note)?;
        self.tap.offer(&note);
        Ok(())
    }

    fn note_now(&self, target: Target, kind: NoteKind) -> ScheduledNote {
        let latency = self.latency.load(Ordering::Relaxed);
        let frame = self.clock.read().map_or(0, |(frame, at)| {
            event_frame(frame, at, timing::now(), self.sample_rate, latency)
        });
        ScheduledNote {
            frame,
            device: target.0,
            socket: target.1,
            kind,
        }
    }
}

/// Turns raw MIDI messages into scheduled notes for the current target (no I/O; runs on the
/// MIDI thread and never allocates).
#[derive(Debug, Clone)]
pub struct NoteForwarder {
    state: RunningStatus,
    router: NoteRouter,
    last_frame: u64,
    /// The MPE reader of the port, when it plays MPE (it has its own running status).
    mpe: Option<MpeInput>,
    /// Milliseconds the port's events are placed later (negative: earlier).
    offset_ms: i32,
    /// The key of the port in the routing table; 0 when it has no rows to look up.
    route_key: u64,
    /// One router per MIDI channel, for the channels the routing table gives a device of their
    /// own (a note-off follows its note-on on that channel). Empty without a routing key.
    channel_routers: Vec<NoteRouter>,
}

impl Default for NoteForwarder {
    fn default() -> Self {
        Self::new()
    }
}

impl NoteForwarder {
    /// A forwarder with no running status and no held notes.
    pub fn new() -> Self {
        Self {
            state: RunningStatus::default(),
            router: NoteRouter::new(),
            last_frame: 0,
            mpe: None,
            offset_ms: 0,
            route_key: 0,
            channel_routers: Vec::new(),
        }
    }

    /// This forwarder looking the port up in the routing table of the target cell under `name`:
    /// a channel with a row plays that row's device (what the keyboard follows does not matter),
    /// the others play the shared target.
    #[must_use]
    pub fn with_route_name(mut self, name: &str) -> Self {
        self.route_key = port_key(name);
        self.channel_routers = vec![NoteRouter::new(); 16];
        self
    }

    /// This forwarder with every event placed `offset_ms` milliseconds later (negative: earlier).
    #[must_use]
    pub fn with_offset_ms(mut self, offset_ms: i32) -> Self {
        self.offset_ms = offset_ms;
        self
    }

    /// A forwarder that reads the port as MPE with `zones` (`None`: ordinary MIDI).
    pub fn with_mpe(zones: Option<MpeZones>) -> Self {
        Self {
            mpe: zones.map(MpeInput::new),
            ..Self::new()
        }
    }

    /// The MPE zones in force on the port (the ones it was opened with, or the last the controller
    /// announced); `None` when the port is read as ordinary MIDI.
    pub fn mpe_zones(&self) -> Option<MpeZones> {
        self.mpe.as_ref().map(MpeInput::zones)
    }

    /// Handles one message received at `at`: parses it, timestamps it jitter-free from
    /// `clock` (frame 0 before the first publish; never decreasing), routes it and calls
    /// `emit` for each note to queue.
    #[allow(clippy::too_many_arguments)]
    pub fn forward(
        &mut self,
        bytes: &[u8],
        at: Instant,
        clock: Option<(u64, Instant)>,
        sample_rate: f64,
        latency_frames: u64,
        target: &NoteTarget,
        emit: impl FnMut(ScheduledNote),
    ) {
        self.forward_with(
            bytes,
            at,
            clock,
            sample_rate,
            latency_frames,
            target,
            false,
            emit,
        );
    }

    /// [`Self::forward`] for a message a mapping may have consumed: a consumed message is
    /// parsed (so running status stays right) and timestamped but not routed, so it plays no
    /// note.
    #[allow(clippy::too_many_arguments)]
    pub fn forward_with(
        &mut self,
        bytes: &[u8],
        at: Instant,
        clock: Option<(u64, Instant)>,
        sample_rate: f64,
        latency_frames: u64,
        target: &NoteTarget,
        consumed: bool,
        mut emit: impl FnMut(ScheduledNote),
    ) {
        let events = match self.mpe.as_mut() {
            Some(mpe) => mpe.feed(bytes),
            None => match parse(bytes, &mut self.state) {
                Some(kind) => Events::one(kind),
                None => return,
            },
        };
        if events.is_empty() {
            return;
        }
        // The channel of the message, for the routing table (an MPE port plays one note per
        // channel: it has no use for it).
        let channel = if self.mpe.is_some() {
            None
        } else {
            self.state.channel()
        };
        let offset_ms = self.offset_ms;
        let mapped = clock.map_or(0, |(frame, clock_at)| {
            let frame = event_frame(frame, clock_at, at, sample_rate, latency_frames);
            shift_frame(frame, offset_ms, sample_rate)
        });
        // The live queue expects non-decreasing frames.
        self.last_frame = self.last_frame.max(mapped);
        let frame = self.last_frame;
        if consumed {
            return;
        }
        let routes = target.routes();
        let routed = if self.route_key == 0 {
            None
        } else {
            routes.lookup(self.route_key, channel)
        };
        // A channel with a row of its own has its own router, so the same key on two channels
        // plays two devices; everything else shares the port's router.
        let own = channel.filter(|c| {
            routed.is_some()
                && usize::from(*c) < self.channel_routers.len()
                && routes.has_channel_row(self.route_key, *c)
        });
        let current = routed.or_else(|| target.get());
        for &kind in events.as_slice() {
            // A release finds the channel router that holds its note, even when the row went
            // away while the key was down.
            let own = own.or_else(|| {
                let c = channel?;
                match kind {
                    NoteKind::Off { key }
                        if self.channel_routers.get(usize::from(c))?.holds(key) =>
                    {
                        Some(c)
                    }
                    _ => None,
                }
            });
            let router = match own {
                Some(c) => &mut self.channel_routers[usize::from(c)],
                None => &mut self.router,
            };
            router.route(kind, current, |(device, socket), kind| {
                emit(ScheduledNote {
                    frame,
                    device,
                    socket,
                    kind,
                });
            });
        }
    }
}

/// `frame` moved by `offset_ms` milliseconds (later when positive), at least frame 0.
pub fn shift_frame(frame: u64, offset_ms: i32, sample_rate: f64) -> u64 {
    if offset_ms == 0 {
        return frame;
    }
    let by = (f64::from(offset_ms.unsigned_abs()) * sample_rate / 1000.0).round() as u64;
    if offset_ms > 0 {
        frame.saturating_add(by)
    } else {
        frame.saturating_sub(by)
    }
}

/// What one MIDI input does with a message: the state of one port, owned by its callback. A port
/// has its own parsers (running status) and its own [`NoteRouter`].
pub struct PortInput {
    forwarder: NoteForwarder,
    /// The parser of the control path (its own running status).
    control_state: RunningStatus,
    /// The port's name, shared with every message sent to the hub.
    port: Arc<str>,
    link: MidiLink,
    dropped: Arc<AtomicU64>,
}

impl PortInput {
    /// The input of port `port` feeding the engine through `link`.
    pub fn new(port: &str, link: MidiLink) -> Self {
        let route_name = if link.route_name.is_empty() {
            port
        } else {
            &link.route_name
        };
        Self {
            forwarder: NoteForwarder::with_mpe(link.mpe)
                .with_offset_ms(link.offset_ms)
                .with_route_name(route_name),
            control_state: RunningStatus::default(),
            port: Arc::from(port),
            link,
            dropped: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Notes dropped because the live queue was full.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Handles one message from the port: the mappings see it, a message a mapping consumes (or
    /// any message while learning, or any message of a mapping-only port) plays no note, the
    /// rest is routed to the target and queued.
    pub fn on_message(&mut self, bytes: &[u8]) {
        let at = timing::now();
        let link = &self.link;
        let dropped = &self.dropped;
        let latency = link.latency.load(Ordering::Relaxed);
        let clock = link.clock.read();
        // A mapping-role port also carries machine control (SysEx): play, stop, record and
        // locate for the transport, handled by the UI thread.
        if !link.plays_notes && bytes.first() == Some(&0xF0) {
            if let Some(command) = parse_mmc_for(bytes, link.mmc_device) {
                link.hub.push_mmc(command);
            }
            return;
        }
        // The control path first: the mappings see every message, and a message a mapping
        // consumes (or any message while learning) plays no note.
        let consumed = parse_message(bytes, &mut self.control_state).is_some_and(|m| {
            link.hub.push(&self.port, m);
            link.hub.consumes(&self.port, &m)
        }) || !link.plays_notes;
        self.forwarder.forward_with(
            bytes,
            at,
            clock,
            link.sample_rate,
            latency,
            &link.target,
            consumed,
            |note| {
                if link.push(note).is_err() {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
                // Recording: kept only for armed devices; never allocates.
                link.tap.offer(&note);
            },
        );
    }
}

/// An open MIDI input port feeding the engine.
pub struct MidiConnection {
    connection: midir::MidiInputConnection<PortInput>,
    port: String,
    dropped: Arc<AtomicU64>,
}

impl std::fmt::Debug for MidiConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MidiConnection")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl MidiConnection {
    /// Opens input port `name` (exact name or unique case-insensitive substring), feeding the
    /// engine through `link` (shared with every other open port).
    pub fn open(name: &str, link: MidiLink) -> Result<Self, MidiError> {
        let mut input =
            midir::MidiInput::new("atomik-rack").map_err(|e| MidiError::Backend(e.to_string()))?;
        // SysEx, clock and active sensing are out of scope, except the SysEx of machine control
        // on a port the user set to the mapping role.
        input.ignore(if link.plays_notes {
            midir::Ignore::All
        } else {
            midir::Ignore::TimeAndActiveSense
        });
        let ports = input.ports();
        let names: Vec<String> = ports
            .iter()
            .map(|p| input.port_name(p).unwrap_or_default())
            .collect();
        let index = match_port(&names, name)?;
        let state = PortInput::new(&names[index], link);
        let dropped = Arc::clone(&state.dropped);
        let connection = input
            .connect(
                &ports[index],
                "atomik-rack-input",
                |_stamp, bytes, state: &mut PortInput| state.on_message(bytes),
                state,
            )
            .map_err(|e| MidiError::Backend(e.to_string()))?;
        Ok(Self {
            connection,
            port: names[index].clone(),
            dropped,
        })
    }

    /// The connected port's full name.
    pub fn port_name(&self) -> &str {
        &self.port
    }

    /// Notes dropped because the live queue was full.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Closes the port.
    pub fn close(self) {
        drop(self.connection.close());
    }
}

/// Exact name first, then a unique case-insensitive substring (as `atomik-midi-io`).
pub fn match_port(names: &[String], query: &str) -> Result<usize, MidiError> {
    if let Some(i) = names.iter().position(|n| n == query) {
        return Ok(i);
    }
    let needle = query.to_lowercase();
    let hits: Vec<usize> = names
        .iter()
        .enumerate()
        .filter(|(_, n)| !needle.is_empty() && n.to_lowercase().contains(&needle))
        .map(|(i, _)| i)
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(MidiError::PortNotFound(format!(
            "no input matches \"{query}\" (available: {names:?})"
        ))),
        many => Err(MidiError::PortNotFound(format!(
            "\"{query}\" is ambiguous: {:?}",
            many.iter().map(|&i| &names[i]).collect::<Vec<_>>()
        ))),
    }
}

mod timing {
    use std::time::Instant;

    /// Wall-clock read for live MIDI event timing only.
    #[allow(clippy::disallowed_methods)] // Justification: live input timing, as in
    // atomik-midi-io. The instant only places a live, inherently non-deterministic event on
    // the timeline; it never feeds DSP.
    pub(super) fn now() -> Instant {
        Instant::now()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_core::NoteKind;
    use atomik_device_sdk::SocketId;
    use atomik_engine::DeviceInstanceId;
    use std::time::Duration;

    fn run(
        f: &mut NoteForwarder,
        bytes: &[u8],
        at: Instant,
        clock: Option<(u64, Instant)>,
        target: &NoteTarget,
    ) -> Vec<ScheduledNote> {
        let mut out = Vec::new();
        f.forward(bytes, at, clock, 48_000.0, 256, target, |n| out.push(n));
        out
    }

    fn target(id: u32) -> NoteTarget {
        let t = NoteTarget::new();
        t.set(Some((DeviceInstanceId(id), SocketId(9))));
        t
    }

    #[test]
    fn a_note_on_is_scheduled_one_latency_after_the_clock() {
        let base = timing::now();
        let mut f = NoteForwarder::new();
        let at = base + Duration::from_millis(10);
        let out = run(&mut f, &[0x90, 60, 127], at, Some((1000, base)), &target(3));
        assert_eq!(
            out,
            vec![ScheduledNote {
                frame: 1000 + 480 + 256,
                device: DeviceInstanceId(3),
                socket: SocketId(9),
                kind: NoteKind::On {
                    key: 60,
                    velocity: 1.0,
                },
            }]
        );
    }

    #[test]
    fn an_mpe_port_routes_each_notes_expression_to_the_device_holding_the_note() {
        use atomik_core::{ExprKind, ZoneSide};
        let base = timing::now();
        let mut f = NoteForwarder::with_mpe(Some(MpeZones::one(ZoneSide::Lower, 4)));
        let t = NoteTarget::new();
        t.set(Some((DeviceInstanceId(3), SocketId(9))));
        // Two notes on two member channels: the first note-on goes to device 3.
        let on1 = run(&mut f, &[0x91, 60, 100], base, Some((0, base)), &t);
        assert_eq!(on1.len(), 1);
        // The target moves; the second note plays on device 4.
        t.set(Some((DeviceInstanceId(4), SocketId(9))));
        run(&mut f, &[0x92, 64, 100], base, Some((0, base)), &t);
        // A bend on channel 2 is key 60's tuning and follows the device that holds key 60; the
        // frames are the clock's, all alike.
        let bend = run(&mut f, &[0xE1, 0x00, 0x60], base, Some((0, base)), &t);
        assert_eq!(
            bend,
            vec![ScheduledNote {
                frame: 256,
                device: DeviceInstanceId(3),
                socket: SocketId(9),
                kind: NoteKind::NoteExpr {
                    key: 60,
                    kind: ExprKind::Tuning,
                    value: 24.0,
                },
            }]
        );
        let press = run(&mut f, &[0xD2, 127], base, Some((0, base)), &t);
        assert_eq!(press[0].device, DeviceInstanceId(4));
        assert_eq!(
            press[0].kind,
            NoteKind::NoteExpr {
                key: 64,
                kind: ExprKind::Pressure,
                value: 1.0,
            }
        );
        assert_eq!(f.mpe_zones(), Some(MpeZones::one(ZoneSide::Lower, 4)));
    }

    #[test]
    fn a_port_that_is_not_mpe_ignores_the_channel() {
        let base = timing::now();
        let mut f = NoteForwarder::new();
        let t = target(3);
        run(&mut f, &[0x91, 60, 100], base, Some((0, base)), &t);
        let bend = run(&mut f, &[0xE1, 0x00, 0x60], base, Some((0, base)), &t);
        assert_eq!(bend[0].kind, NoteKind::PitchBend { value: 0.5 });
        assert_eq!(f.mpe_zones(), None);
    }

    #[test]
    fn before_the_first_clock_publish_notes_land_at_frame_0() {
        let mut f = NoteForwarder::new();
        let out = run(&mut f, &[0x90, 60, 64], timing::now(), None, &target(1));
        assert_eq!(out[0].frame, 0);
    }

    #[test]
    fn frames_never_decrease() {
        let base = timing::now();
        let mut f = NoteForwarder::new();
        let t = target(1);
        let first = run(&mut f, &[0x90, 60, 64], base, Some((10_000, base)), &t);
        let earlier = run(&mut f, &[0x80, 60, 0], base, Some((5_000, base)), &t);
        assert!(earlier[0].frame >= first[0].frame);
    }

    #[test]
    fn non_note_messages_and_missing_targets_emit_nothing() {
        let mut f = NoteForwarder::new();
        let now = timing::now();
        // Program change and system messages are not notes, and nothing goes nowhere.
        assert!(run(&mut f, &[0xC0, 5], now, None, &target(1)).is_empty());
        assert!(run(&mut f, &[0xF0, 0x7E, 0xF7], now, None, &target(1)).is_empty());
        assert!(run(&mut f, &[0x90, 60, 64], now, None, &NoteTarget::new()).is_empty());
        assert!(run(&mut f, &[0xE0, 0, 64], now, None, &NoteTarget::new()).is_empty());
        assert!(run(&mut f, &[0xB0, 1, 64], now, None, &NoteTarget::new()).is_empty());
    }

    /// Pitch bend, mod wheel, sustain and the pressures reach the focused or
    /// armed instrument; a key's pressure follows the device that holds the key.
    #[test]
    fn channel_messages_follow_the_current_target_and_key_pressure_follows_the_held_key() {
        let mut f = NoteForwarder::new();
        let now = timing::now();
        let t = target(1);
        let kinds = |out: Vec<ScheduledNote>| -> Vec<(u32, NoteKind)> {
            out.iter().map(|n| (n.device.0, n.kind)).collect()
        };
        assert_eq!(
            kinds(run(&mut f, &[0xE0, 0, 96], now, None, &t)),
            [(1, NoteKind::PitchBend { value: 0.5 })]
        );
        assert_eq!(
            kinds(run(&mut f, &[0xB0, 1, 127], now, None, &t)),
            [(
                1,
                NoteKind::Cc {
                    controller: 1,
                    value: 1.0
                }
            )]
        );
        assert_eq!(
            kinds(run(&mut f, &[0xB0, 64, 127], now, None, &t)),
            [(
                1,
                NoteKind::Cc {
                    controller: 64,
                    value: 1.0
                }
            )]
        );
        assert_eq!(
            kinds(run(&mut f, &[0xD0, 127], now, None, &t)),
            [(1, NoteKind::ChannelPressure { value: 1.0 })]
        );
        // A note is held on device 1; the selection moves to device 2.
        run(&mut f, &[0x90, 60, 64], now, None, &t);
        t.set(Some((DeviceInstanceId(2), SocketId(9))));
        assert_eq!(
            kinds(run(&mut f, &[0xE0, 0, 64], now, None, &t)),
            [(2, NoteKind::PitchBend { value: 0.0 })],
            "channel messages go to the new target"
        );
        assert_eq!(
            kinds(run(&mut f, &[0xA0, 60, 127], now, None, &t)),
            [(
                1,
                NoteKind::PolyPressure {
                    key: 60,
                    value: 1.0
                }
            )],
            "key pressure goes where the note started"
        );
        assert_eq!(
            kinds(run(&mut f, &[0xA0, 61, 127], now, None, &t)),
            [(
                2,
                NoteKind::PolyPressure {
                    key: 61,
                    value: 1.0
                }
            )],
            "a key nobody holds goes to the current target"
        );
    }

    #[test]
    fn a_retarget_moves_new_notes_but_releases_held_ones_where_they_started() {
        let mut f = NoteForwarder::new();
        let now = timing::now();
        let t = target(1);
        run(&mut f, &[0x90, 60, 64], now, None, &t);
        t.set(Some((DeviceInstanceId(2), SocketId(9))));
        let on = run(&mut f, &[0x90, 62, 64], now, None, &t);
        assert_eq!(on[0].device, DeviceInstanceId(2));
        let off = run(&mut f, &[0x80, 60, 0], now, None, &t);
        assert_eq!(off[0].device, DeviceInstanceId(1));
    }

    #[test]
    fn running_status_is_kept_across_messages() {
        let mut f = NoteForwarder::new();
        let now = timing::now();
        let t = target(1);
        run(&mut f, &[0x90, 60, 64], now, None, &t);
        let out = run(&mut f, &[62, 64], now, None, &t);
        assert!(matches!(out[0].kind, NoteKind::On { key: 62, .. }));
    }

    #[test]
    fn ports_match_exactly_then_by_unique_substring() {
        let names = vec![
            "Example Keyboard".to_string(),
            "Example Keyboard MIDI 2".to_string(),
        ];
        assert_eq!(match_port(&names, "Example Keyboard").unwrap(), 0);
        assert_eq!(match_port(&names, "midi 2").unwrap(), 1);
        assert!(matches!(
            match_port(&names, "keyboard"),
            Err(MidiError::PortNotFound(_))
        ));
        assert!(matches!(
            match_port(&names, "x"),
            Err(MidiError::PortNotFound(_))
        ));
        assert!(matches!(
            match_port(&names, ""),
            Err(MidiError::PortNotFound(_))
        ));
    }

    fn link_with_tap() -> (MidiLink, Arc<RecordTap>, Arc<NoteTarget>) {
        let cfg = atomik_engine::EngineConfig {
            sample_rate: atomik_core::SampleRate::new(48_000.0).unwrap(),
            tempo: atomik_core::Tempo::new(120.0).unwrap(),
            input_channels: 0,
            output_channels: 2,
            seed: 0,
            channels_off: Default::default(),
        };
        let (_engine, mut handle) = atomik_engine::new_engine(cfg);
        let tap = Arc::new(RecordTap::new());
        let target = Arc::new(target(3));
        let link = MidiLink::new(
            handle.live_notes().unwrap(),
            Arc::new(FrameClock::new()),
            Arc::clone(&target),
            48_000.0,
            Arc::new(AtomicU64::new(256)),
            Arc::clone(&tap),
            Arc::new(ControlHub::new()),
        );
        (link, tap, target)
    }

    #[test]
    fn notes_for_the_library_preview_go_to_its_queue_and_the_off_follows_the_on() {
        use crate::preview_notes::PREVIEW_TARGET;
        let (link, tap, target) = link_with_tap();
        let mut input = PortInput::new("Example", link.clone());
        tap.set_armed(&[DeviceInstanceId(3)]);
        target.set(Some(PREVIEW_TARGET));
        input.on_message(&[0x90, 60, 100]);
        // The target moves back to the track while the key is held: the off goes where the on went.
        target.set(Some((DeviceInstanceId(3), SocketId(9))));
        input.on_message(&[0x80, 60, 0]);
        input.on_message(&[0x90, 62, 100]);
        let preview = target.preview();
        assert!(matches!(preview.pop(), Some(NoteKind::On { key: 60, .. })));
        assert!(matches!(preview.pop(), Some(NoteKind::Off { key: 60 })));
        assert!(preview.pop().is_none(), "the next note went to the track");
        let mut recorded = Vec::new();
        tap.drain(&mut recorded);
        assert_eq!(
            recorded.len(),
            1,
            "the preview is never recorded: {recorded:?}"
        );
        assert_eq!(recorded[0].device, DeviceInstanceId(3));
    }

    #[test]
    fn notes_to_armed_devices_are_offered_to_the_recording_tap() {
        let (link, tap, target) = link_with_tap();
        let mut fwd = PortInput::new("Example", link.clone());
        tap.set_armed(&[DeviceInstanceId(3)]);
        fwd.on_message(&[0x90, 60, 100]);
        fwd.on_message(&[0x80, 60, 0]);
        target.set(Some((DeviceInstanceId(4), SocketId(9))));
        fwd.on_message(&[0x90, 62, 100]);
        let mut out = Vec::new();
        tap.drain(&mut out);
        assert_eq!(out.len(), 2, "only the armed device: {out:?}");
        assert!(matches!(out[0].kind, NoteKind::On { key: 60, .. }));
        assert!(matches!(out[1].kind, NoteKind::Off { key: 60 }));
        assert_eq!(out[0].device, DeviceInstanceId(3));
        // Audition goes through the same live queue.
        assert!(
            link.send_now((DeviceInstanceId(3), SocketId(9)), NoteKind::Off { key: 1 })
                .is_ok()
        );
    }

    /// Played input (the Piano Keys) is offered to the recording tap as a MIDI note is: the same
    /// armed-device filter, the same events.
    #[test]
    fn played_notes_reach_the_recording_tap_like_midi_notes() {
        let (link, tap, _target) = link_with_tap();
        tap.set_armed(&[DeviceInstanceId(3)]);
        let on = NoteKind::On {
            key: 64,
            velocity: 0.5,
        };
        link.play_now((DeviceInstanceId(3), SocketId(0)), on)
            .unwrap();
        link.play_now(
            (DeviceInstanceId(3), SocketId(0)),
            NoteKind::Off { key: 64 },
        )
        .unwrap();
        link.play_now((DeviceInstanceId(4), SocketId(0)), on)
            .unwrap();
        link.send_now((DeviceInstanceId(3), SocketId(0)), on)
            .unwrap();
        let mut out = Vec::new();
        tap.drain(&mut out);
        assert_eq!(
            out.len(),
            2,
            "armed device only, audition not recorded: {out:?}"
        );
        assert_eq!(out[0].kind, on);
        assert!(matches!(out[1].kind, NoteKind::Off { key: 64 }));
        assert!(out[0].frame <= out[1].frame);
    }

    /// A message a mapping listens to is consumed (it plays no note, but the mappings still see
    /// it), every other message plays, running status survives a consumed message, and learning
    /// consumes everything.
    #[test]
    fn a_mapped_message_is_consumed_and_the_rest_plays() {
        use atomik_model::{MidiSource, SourceKind};
        let (link, tap, _target) = link_with_tap();
        let hub = Arc::clone(&link.hub);
        hub.set_consumed(vec![MidiSource::any_port(Some(0), SourceKind::Note(36))]);
        let mut fwd = PortInput::new("Pad", link);
        tap.set_armed(&[DeviceInstanceId(3)]);
        fwd.on_message(&[0x90, 36, 100]);
        fwd.on_message(&[0x80, 36, 0]);
        // Running status after a consumed message: the second note (37) is not mapped.
        fwd.on_message(&[0x90, 36, 100]);
        fwd.on_message(&[37, 90]);
        fwd.on_message(&[0x90, 60, 100]);
        let mut out = Vec::new();
        tap.drain(&mut out);
        let keys: Vec<u8> = out
            .iter()
            .filter_map(|n| match n.kind {
                NoteKind::On { key, .. } => Some(key),
                _ => None,
            })
            .collect();
        assert_eq!(keys, [37, 60], "only the unmapped keys play: {out:?}");
        // The mappings saw all of them, mapped or not.
        let mut seen = Vec::new();
        hub.drain(&mut seen);
        assert_eq!(seen.len(), 5);
        assert_eq!(&*seen[0].port, "Pad");
        // While learning nothing plays.
        out.clear();
        hub.set_learning(true);
        fwd.on_message(&[0x90, 61, 100]);
        tap.drain(&mut out);
        assert!(out.is_empty(), "{out:?}");
        hub.set_learning(false);
        fwd.on_message(&[0x90, 62, 100]);
        out.clear();
        tap.drain(&mut out);
        assert_eq!(out.len(), 1);
    }

    /// Two ports feed one target through one link: both keyboards play the same device.
    #[test]
    fn two_ports_play_the_same_target() {
        let (link, tap, _target) = link_with_tap();
        tap.set_armed(&[DeviceInstanceId(3)]);
        let mut keys = PortInput::new("Keys", link.clone());
        let mut pads = PortInput::new("Pads", link);
        keys.on_message(&[0x90, 60, 100]);
        pads.on_message(&[0x99, 36, 90]);
        keys.on_message(&[0x80, 60, 0]);
        pads.on_message(&[0x89, 36, 0]);
        let mut out = Vec::new();
        tap.drain(&mut out);
        let kinds: Vec<NoteKind> = out.iter().map(|n| n.kind).collect();
        assert_eq!(kinds.len(), 4, "{out:?}");
        assert!(matches!(kinds[0], NoteKind::On { key: 60, .. }));
        assert!(matches!(kinds[1], NoteKind::On { key: 36, .. }));
        assert!(matches!(kinds[2], NoteKind::Off { key: 60 }));
        assert!(matches!(kinds[3], NoteKind::Off { key: 36 }));
        assert!(out.iter().all(|n| n.device == DeviceInstanceId(3)));
        assert!(
            out.windows(2).all(|w| w[0].frame <= w[1].frame),
            "frames never decrease across ports: {out:?}"
        );
    }

    /// A note-off goes where its note-on went, whichever port sends it and wherever the target
    /// has moved since.
    #[test]
    fn note_offs_follow_their_note_ons_across_ports() {
        let (link, tap, target) = link_with_tap();
        tap.set_armed(&[DeviceInstanceId(3), DeviceInstanceId(4)]);
        let mut keys = PortInput::new("Keys", link.clone());
        let mut pads = PortInput::new("Pads", link);
        keys.on_message(&[0x90, 60, 100]);
        target.set(Some((DeviceInstanceId(4), SocketId(9))));
        pads.on_message(&[0x90, 62, 100]);
        // The target moves again; each port releases on the device its own note-on played.
        target.set(Some((DeviceInstanceId(5), SocketId(9))));
        keys.on_message(&[0x80, 60, 0]);
        pads.on_message(&[0x80, 62, 0]);
        let mut out = Vec::new();
        tap.drain(&mut out);
        let seen: Vec<(u32, NoteKind)> = out.iter().map(|n| (n.device.0, n.kind)).collect();
        assert_eq!(seen.len(), 4, "{seen:?}");
        assert_eq!((seen[2].0, seen[3].0), (3, 4), "{seen:?}");
        assert!(matches!(seen[2].1, NoteKind::Off { key: 60 }));
        assert!(matches!(seen[3].1, NoteKind::Off { key: 62 }));
    }

    /// Machine control is read from a mapping-role port only; a keyboard port ignores SysEx.
    #[test]
    fn machine_control_comes_from_a_mapping_port_only() {
        let (link, tap, _target) = link_with_tap();
        tap.set_armed(&[DeviceInstanceId(3)]);
        let hub = Arc::clone(&link.hub);
        let mut pads = PortInput::new("Pads", link.with_plays_notes(false));
        let mut keys = PortInput::new("Keys", link);
        let play = [0xF0, 0x7F, 0x7F, 0x06, 0x02, 0xF7];
        keys.on_message(&play);
        let mut got = Vec::new();
        hub.drain_mmc(&mut got);
        assert!(
            got.is_empty(),
            "a keyboard port does not take machine control"
        );
        pads.on_message(&play);
        pads.on_message(&[0xF0, 0x7E, 0x7F, 0x09, 0x01, 0xF7]);
        pads.on_message(&[0xF0, 0x7F, 0x7F, 0x06, 0x01, 0xF7]);
        hub.drain_mmc(&mut got);
        assert_eq!(got, [atomik_midi_io::Mmc::Play, atomik_midi_io::Mmc::Stop]);
        // Nothing of it reached the notes or the mappings.
        let mut out = Vec::new();
        tap.drain(&mut out);
        assert!(out.is_empty(), "{out:?}");
        let mut seen = Vec::new();
        hub.drain(&mut seen);
        assert!(seen.is_empty(), "{seen:?}");
    }

    /// A port set to an MMC device number takes the commands for it and for every device.
    #[test]
    fn machine_control_honours_the_device_number_of_the_port() {
        let (link, _tap, _target) = link_with_tap();
        let hub = Arc::clone(&link.hub);
        let mut three = PortInput::new("Three", link.with_plays_notes(false).with_mmc_device(3));
        let mut all = PortInput::new("All", link.with_plays_notes(false));
        let to = |device: u8, command: u8| [0xF0, 0x7F, device, 0x06, command, 0xF7];
        three.on_message(&to(4, 0x02));
        let mut got = Vec::new();
        hub.drain_mmc(&mut got);
        assert!(got.is_empty(), "another device's command is left out");
        three.on_message(&to(3, 0x02));
        three.on_message(&to(0x7F, 0x01));
        all.on_message(&to(9, 0x09));
        hub.drain_mmc(&mut got);
        assert_eq!(
            got,
            [
                atomik_midi_io::Mmc::Play,
                atomik_midi_io::Mmc::Stop,
                atomik_midi_io::Mmc::Pause
            ]
        );
    }

    /// Two controllers play two devices at once from the routing table, with nothing armed: a
    /// channel with a row plays its device (the same key on two channels is two notes), the rest
    /// plays the shared target, and a note-off follows its note-on.
    #[test]
    fn the_routing_table_sends_two_inputs_to_two_devices() {
        let (link, tap, target) = link_with_tap();
        tap.set_armed(&[
            DeviceInstanceId(3),
            DeviceInstanceId(4),
            DeviceInstanceId(5),
        ]);
        target.set(Some((DeviceInstanceId(3), SocketId(9))));
        let key_a = crate::target::port_key("Keys A");
        let key_b = crate::target::port_key("Keys B");
        target.routes().set(&[
            (key_a, None, (DeviceInstanceId(4), SocketId(9))),
            (key_b, Some(1), (DeviceInstanceId(5), SocketId(9))),
            (key_b, Some(2), (DeviceInstanceId(4), SocketId(9))),
        ]);
        let mut a = PortInput::new("Keys A", link.clone());
        let mut b = PortInput::new("Keys B", link);
        a.on_message(&[0x90, 60, 100]);
        // Keys B: channel 2 and channel 3 (rows), channel 1 (none: the shared target).
        b.on_message(&[0x91, 60, 100]);
        b.on_message(&[0x92, 60, 100]);
        b.on_message(&[0x90, 61, 100]);
        // The rows go away: the release still goes where its note went.
        target.routes().set(&[]);
        b.on_message(&[0x81, 60, 0]);
        let mut out = Vec::new();
        tap.drain(&mut out);
        let seen: Vec<(u32, NoteKind)> = out.iter().map(|n| (n.device.0, n.kind)).collect();
        assert_eq!(seen.len(), 5, "{seen:?}");
        assert_eq!(seen[0].0, 4, "Keys A plays device 4 on any channel");
        assert_eq!(seen[1].0, 5, "Keys B channel 2 plays device 5");
        assert_eq!(seen[2].0, 4, "Keys B channel 3 plays device 4");
        assert_eq!(
            seen[3].0, 3,
            "a channel with no row plays the shared target"
        );
        assert!(matches!(seen[4].1, NoteKind::Off { key: 60 }));
        assert_eq!(seen[4].0, 5, "the release follows its note");
    }

    /// A port that only feeds the mappings plays nothing, but the mappings still see it and
    /// its running status stays right.
    #[test]
    fn a_mapping_only_port_feeds_the_mappings_and_plays_nothing() {
        let (link, tap, _target) = link_with_tap();
        tap.set_armed(&[DeviceInstanceId(3)]);
        let hub = Arc::clone(&link.hub);
        let mut pads = PortInput::new("Pads", link.with_plays_notes(false));
        let mut keys = PortInput::new("Keys", link);
        pads.on_message(&[0x90, 36, 100]);
        pads.on_message(&[37, 100]);
        keys.on_message(&[0x90, 60, 100]);
        let mut out = Vec::new();
        tap.drain(&mut out);
        assert_eq!(out.len(), 1, "only the keyboard plays: {out:?}");
        let mut seen = Vec::new();
        hub.drain(&mut seen);
        assert_eq!(seen.len(), 3);
        assert_eq!(&*seen[0].port, "Pads");
        assert_eq!(&*seen[2].port, "Keys");
    }

    /// The feed never stamps a note before one already queued, and never past the ceiling, so
    /// a stamp far in the future cannot hold back the notes behind it.
    #[test]
    fn a_note_stamped_far_ahead_is_pulled_in_and_cannot_block_the_head() {
        let cfg = atomik_engine::EngineConfig {
            sample_rate: atomik_core::SampleRate::new(48_000.0).unwrap(),
            tempo: atomik_core::Tempo::new(120.0).unwrap(),
            input_channels: 0,
            output_channels: 2,
            seed: 0,
            channels_off: Default::default(),
        };
        let (_engine, mut handle) = atomik_engine::new_engine(cfg);
        let mut feed = LiveFeed::new(handle.live_notes().unwrap());
        // Ordered across sources: a late stamp from another port is moved up behind the queue.
        assert_eq!(feed.admit(1_000, Some(5_000)), 1_000);
        assert_eq!(feed.admit(900, Some(5_000)), 1_000);
        // Far in the future: bounded by the ceiling (the host frame plus two buffers).
        assert_eq!(feed.admit(10_000_000, Some(1_512)), 1_512);
        assert_eq!(feed.admit(1_300, Some(1_600)), 1_512);
        // Without a ceiling (the clock has not published) the order is still kept.
        assert_eq!(feed.admit(1_000, None), 1_512);
        let note = ScheduledNote {
            frame: 99_999_999,
            device: DeviceInstanceId(1),
            socket: SocketId(0),
            kind: NoteKind::AllOff,
        };
        feed.push(note, Some(2_000)).unwrap();
        assert_eq!(feed.last_frame, 2_000);
    }

    /// Two sources with interleaved (and out of order) stamps leave the feed sorted whatever the
    /// host frame, and a far-future stamp never holds back the ones after it.
    #[test]
    fn interleaved_sources_leave_the_feed_sorted_at_any_host_frame() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let (_engine, mut handle) = atomik_engine::new_engine(atomik_engine::EngineConfig {
            sample_rate: atomik_core::SampleRate::new(48_000.0).unwrap(),
            tempo: atomik_core::Tempo::new(120.0).unwrap(),
            input_channels: 0,
            output_channels: 2,
            seed: 0,
            channels_off: Default::default(),
        });
        let mut feed = LiveFeed::new(handle.live_notes().unwrap());
        for host in [0u64, 1, 63, 64, 4_096, 1_000_003] {
            let ceiling = host + 2 * 256;
            let mut last_seen = 0;
            for i in 0..400u64 {
                let base = host + (i / 2) * 7;
                let stamp = match (i % 2, next() % 20) {
                    (_, 0) => host + 480_000, // ten seconds ahead
                    (0, _) => base,
                    _ => base.saturating_sub(next() % 40), // the other source lags
                };
                let frame = feed.admit(stamp, Some(ceiling));
                assert!(frame >= last_seen, "host {host}: sorted");
                assert!(frame <= ceiling, "host {host}: bounded by the ceiling");
                last_seen = frame;
            }
        }
    }

    /// The link's ceiling is the host frame plus the time since it was published plus two
    /// buffers.
    #[test]
    fn the_ceiling_is_the_host_frame_plus_two_buffers() {
        let (link, _tap, _target) = link_with_tap();
        assert_eq!(link.ceiling(timing::now()), None, "no clock published yet");
        let at = timing::now();
        link.clock.publish(10_000, at);
        assert_eq!(link.ceiling(at), Some(10_000 + 2 * 256));
        let later = at + Duration::from_millis(100);
        assert_eq!(link.ceiling(later), Some(10_000 + 4_800 + 2 * 256));
        // A note pushed through the link is pulled in as well.
        let note = ScheduledNote {
            frame: u64::MAX / 2,
            device: DeviceInstanceId(3),
            socket: SocketId(9),
            kind: NoteKind::AllOff,
        };
        link.push(note).unwrap();
        let queued = link.feed.lock().unwrap().last_frame;
        assert!(queued < 10_000 + 2 * 256 + 48_000 * 60, "{queued}");
    }

    /// A port's offset moves every event it forwards by that many milliseconds, later when
    /// positive, earlier when negative, and never before frame 0.
    #[test]
    fn a_port_offset_moves_its_events_by_that_many_milliseconds() {
        let base = timing::now();
        let at = base + Duration::from_millis(10);
        let frame_of = |ms: i32| {
            let mut f = NoteForwarder::new().with_offset_ms(ms);
            run(&mut f, &[0x90, 60, 100], at, Some((1000, base)), &target(3))[0].frame
        };
        let plain = frame_of(0);
        assert_eq!(plain, 1000 + 480 + 256);
        assert_eq!(frame_of(5), plain + 240);
        assert_eq!(frame_of(-5), plain - 240);
        // A big negative offset stops at frame 0 instead of wrapping.
        assert_eq!(frame_of(-200), 0);
    }

    #[test]
    fn shifting_a_frame_rounds_to_the_nearest_frame_and_saturates() {
        assert_eq!(shift_frame(100, 0, 44_100.0), 100);
        assert_eq!(shift_frame(100, 1, 44_100.0), 100 + 44);
        assert_eq!(shift_frame(100, -1, 44_100.0), 56);
        assert_eq!(shift_frame(10, -1, 44_100.0), 0);
        assert_eq!(shift_frame(u64::MAX, 100, 48_000.0), u64::MAX);
    }

    /// Two ports open at once, one with an offset: what each records is placed by its own offset
    /// (the take reads the frames the tap holds).
    #[test]
    fn each_port_records_with_its_own_offset() {
        let (link, tap, _target) = link_with_tap();
        link.clock.publish(1_000_000, timing::now());
        tap.set_armed(&[DeviceInstanceId(3)]);
        let mut plain = PortInput::new("Plain", link.clone());
        let mut late = PortInput::new("Late", link.with_offset_ms(100));
        let mut early = PortInput::new("Early", link.with_offset_ms(-100));
        plain.on_message(&[0x90, 60, 100]);
        late.on_message(&[0x90, 61, 100]);
        early.on_message(&[0x90, 62, 100]);
        let mut out = Vec::new();
        tap.drain(&mut out);
        let frame_of = |key: u8| {
            out.iter()
                .find(|n| matches!(n.kind, NoteKind::On { key: k, .. } if k == key))
                .map(|n| n.frame)
                .expect("a recorded note")
        };
        let (p, l, e) = (frame_of(60), frame_of(61), frame_of(62));
        // 100 ms is 4800 frames; the calls are a few frames apart at most.
        assert!((4_400..=5_200).contains(&(l - p)), "late {l} plain {p}");
        assert!((4_400..=5_200).contains(&(p - e)), "plain {p} early {e}");
    }
}
