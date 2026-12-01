//! The CLAP processor called directly through `PluginProcessor`, without a `PluginDevice`:
//! start, stop and reset, the tail, the sleep rule, the wake request, the output events, and
//! the events that do not fit.

atomik_testkit::install_alloc_guard!();

mod support;

use atomik_core::{BATCH, Batch};
use atomik_device_sdk::RunMode;
use atomik_plugin_host::{
    EventList, PluginEvent, PluginEventKind as K, PluginIo, PluginProcessor, PluginTransport,
    ProcessStatus, SleepRule, TailLength,
};
use atomik_testkit::no_alloc::{assert_no_alloc, held_heap_of};
use support::*;

const PKG: &str = "atomik-test-clap";

struct Bufs {
    main_in: [Batch; 2],
    sidechain: [Batch; 2],
    main_out: [Batch; 2],
    out_events: EventList,
}

impl Bufs {
    fn new() -> Self {
        Self {
            main_in: [[0.0; BATCH]; 2],
            sidechain: [[0.0; BATCH]; 2],
            main_out: [[0.0; BATCH]; 2],
            out_events: EventList::with_capacity(64),
        }
    }

    fn run(
        &mut self,
        p: &mut dyn PluginProcessor,
        events: &[PluginEvent],
        n_in: usize,
        sidechain: bool,
        n_out: usize,
    ) -> (ProcessStatus, u32) {
        self.out_events.clear();
        let mut io = PluginIo {
            frames: BATCH,
            main_in: &self.main_in[..n_in],
            main_in_silent: n_in == 0,
            sidechain: if sidechain { &self.sidechain[..] } else { &[] },
            sidechain_silent: true,
            main_out: &mut self.main_out[..n_out],
            aux_out: &mut [],
            events_in: events,
            events_out: &mut self.out_events,
            transport: PluginTransport::default(),
            dropped: 0,
        };
        let status = p.process(&mut io);
        (status, io.dropped)
    }
}

fn ev(offset: u16, kind: K) -> PluginEvent {
    PluginEvent { offset, kind }
}

#[test]
fn the_tail_follows_the_plugin_and_the_sleep_rule_is_the_plugins() {
    let (backend, _) = backend_for(PKG);
    let (mut inst, _manager) = bare(&backend, "atomik.test.gain");
    let mut p = inst.activate(&activate_config(RunMode::Realtime)).unwrap();
    assert_eq!(p.sleep_rule(), SleepRule::PluginDecides);
    assert!(p.start_processing());
    let mut b = Bufs::new();
    let (status, _) = b.run(&mut *p, &[], 2, true, 2);
    assert_eq!(status, ProcessStatus::Continue);
    assert_eq!(p.tail_samples(), TailLength::Finite(0));
    b.run(
        &mut *p,
        &[ev(0, K::Param { id: 3, value: 37.0 })],
        2,
        true,
        2,
    );
    assert_eq!(
        p.tail_samples(),
        TailLength::Finite(37),
        "the plugin's tail extension"
    );
    p.reset();
    p.stop_processing();
    // A processor that was stopped starts again.
    assert!(p.start_processing());
    inst.deactivate(p);
}

#[test]
fn a_wake_request_is_reported_once() {
    let lib = TestLib::open(PKG);
    let (backend, _) = backend_for(PKG);
    let (mut inst, _manager) = bare(&backend, "atomik.test.synth");
    let p = inst.activate(&activate_config(RunMode::Realtime)).unwrap();
    assert!(!p.wake_requested());
    lib.command(&*inst, command::REQUEST_PROCESS, 0, 0);
    assert!(p.wake_requested());
    assert!(!p.wake_requested(), "reported once");
    lib.command(&*inst, command::REQUEST_FLUSH, 0, 0);
    assert!(p.wake_requested(), "a flush request wakes it too");
    inst.deactivate(p);
}

#[test]
fn a_note_effects_output_events_come_back_with_their_offsets_and_overflow_is_dropped() {
    let (backend, _) = backend_for(PKG);
    let (mut inst, _manager) = bare(&backend, "atomik.test.noteshift");
    let mut p = inst.activate(&activate_config(RunMode::Realtime)).unwrap();
    assert!(p.start_processing());
    let mut b = Bufs::new();
    let events = [
        ev(
            2,
            K::NoteOn {
                key: 60,
                velocity: 0.5,
                note_id: 0,
            },
        ),
        ev(
            9,
            K::NoteOff {
                key: 60,
                note_id: 0,
            },
        ),
    ];
    let (_, dropped) = b.run(&mut *p, &events, 0, false, 0);
    assert_eq!(dropped, 0);
    let out: Vec<_> = b
        .out_events
        .as_slice()
        .iter()
        .map(|e| (e.offset, e.kind))
        .collect();
    assert_eq!(
        out,
        vec![
            (
                2,
                K::NoteOn {
                    key: 60,
                    velocity: 0.5,
                    note_id: 0
                }
            ),
            (
                9,
                K::NoteOff {
                    key: 60,
                    note_id: 0
                }
            ),
        ]
    );
    // More notes than the output list can hold: the extra ones are counted, never grown.
    let mut tiny = Bufs::new();
    tiny.out_events = EventList::with_capacity(2);
    let many: Vec<PluginEvent> = (0..10u8)
        .flat_map(|i| {
            [ev(
                u16::from(i),
                K::NoteOn {
                    key: 40 + i,
                    velocity: 0.5,
                    note_id: i32::from(i) + 1,
                },
            )]
        })
        .collect();
    tiny.run(&mut *p, &many, 0, false, 0);
    assert_eq!(tiny.out_events.len(), 2);
    assert!(tiny.out_events.dropped() > 0);
    inst.deactivate(p);
}

#[test]
fn events_the_plugin_cannot_take_are_counted_in_the_dropped_figure() {
    // The synth accepts CLAP and MIDI; the midisynth only MIDI: an expression is dropped.
    let (backend, _) = backend_for("atomik-test-clap-variants");
    let (mut inst, _manager) = bare(&backend, "atomik.test.midisynth");
    let mut p = inst.activate(&activate_config(RunMode::Realtime)).unwrap();
    assert!(p.start_processing());
    let mut b = Bufs::new();
    let events = [
        ev(
            0,
            K::NoteOn {
                key: 60,
                velocity: 1.0,
                note_id: 0,
            },
        ),
        ev(
            1,
            K::NoteExpr {
                key: 60,
                note_id: 0,
                kind: atomik_core::ExprKind::Tuning,
                value: 1.0,
            },
        ),
        ev(2, K::PitchBend { value: 0.5 }),
    ];
    let (_, dropped) = b.run(&mut *p, &events, 0, false, 2);
    assert_eq!(dropped, 1);
    inst.deactivate(p);
}

#[test]
fn the_raw_midi_of_the_mpe_output_goes_to_a_plugin_that_takes_midi() {
    // A member channel message of the lower zone: a note on, then the pressure of that channel.
    let (backend, _) = backend_for("atomik-test-clap-variants");
    let (mut inst, _manager) = bare(&backend, "atomik.test.midisynth");
    let mut p = inst.activate(&activate_config(RunMode::Realtime)).unwrap();
    assert!(p.start_processing());
    let mut b = Bufs::new();
    let events = [
        ev(
            0,
            K::Midi {
                bytes: [0x91, 60, 100],
                len: 3,
            },
        ),
        ev(
            1,
            K::Midi {
                bytes: [0xD1, 64, 0],
                len: 2,
            },
        ),
    ];
    let (_, dropped) = b.run(&mut *p, &events, 0, false, 2);
    assert_eq!(dropped, 0, "a MIDI plugin takes them");
    inst.deactivate(p);
}

/// What the host's event buffer needs for its worst block: 6 656 events (a full note buffer, the
/// Offs of an all-notes-off and a parameter change for each parameter).
const WORST_BLOCK: usize = 4_096 + 2_048 + 512;

#[test]
fn activating_reserves_the_event_buffer_it_needs_and_not_sixteen_times_that() {
    let (backend, _) = backend_for(PKG);
    let (mut inst, _manager) = bare(&backend, "atomik.test.synth");
    let config = activate_config(RunMode::Realtime);
    // Everything the processor holds on this thread: the plugin and the buffers, the event
    // buffer being by far the largest (it was about 11 MiB before it was sized from its need).
    let (p, held) = held_heap_of(|| inst.activate(&config).unwrap());
    assert!(
        held < 2 * 1024 * 1024,
        "an activated CLAP processor holds {held} bytes"
    );
    inst.deactivate(p);
}

#[test]
fn a_block_of_the_most_events_the_buffer_holds_allocates_nothing() {
    let (backend, _) = backend_for(PKG);
    let (mut inst, _manager) = bare(&backend, "atomik.test.synth");
    let mut p = inst.activate(&activate_config(RunMode::Realtime)).unwrap();
    assert!(p.start_processing());
    let mut b = Bufs::new();
    // Parameter values are the largest event; the second block carries every other kind.
    let params: Vec<PluginEvent> = (0..WORST_BLOCK)
        .map(|i| ev((i % 8) as u16, K::Param { id: 1, value: 0.5 }))
        .collect();
    let mixed: Vec<PluginEvent> = (0..WORST_BLOCK)
        .map(|i| {
            let key = (i % 128) as u8;
            let kind = match i % 5 {
                0 => K::NoteOn {
                    key,
                    velocity: 0.5,
                    note_id: i as i32,
                },
                1 => K::NoteOff {
                    key,
                    note_id: i as i32,
                },
                2 => K::Cc {
                    controller: key,
                    value: 0.5,
                },
                3 => K::PitchBend { value: 0.25 },
                _ => K::Param { id: 2, value: 0.5 },
            };
            ev((i % 8) as u16, kind)
        })
        .collect();
    for events in [&params, &mixed, &params] {
        let (_, dropped) = assert_no_alloc(|| b.run(&mut *p, events, 0, false, 2));
        assert_eq!(dropped, 0);
    }
    inst.deactivate(p);
}
