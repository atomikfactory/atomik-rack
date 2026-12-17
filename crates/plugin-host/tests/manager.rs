//! (manager half): the main-thread owner of the plugin
//! instances over the `NullBackend`: instantiation, restart hand-shake, reaper, state, engine
//! restarts that keep the instances, and the messages of the plugins.
// Justification: exact copies of known samples.
#![allow(clippy::float_cmp)]

atomik_testkit::install_alloc_guard!();

mod support;

use atomik_core::{BATCH, NoteEvent, NoteKind};
use atomik_device_sdk::{Device, PluginFormat, PluginRef, PluginStateBlob, RunMode};
use atomik_plugin_host::{
    HostMessenger, InstantiateRequest, LogLevel, ManagerError, ManagerEvent, NullBackend,
    NullBehavior, NullPlugin, NullStats, ParamPhase, PluginHandle, PluginManager, PluginMessage,
    PluginProvider, RESTART_BURST, RESTART_QUIET_POLLS, mark_main_thread,
};
use atomik_testkit::harness::DeviceHarness;
use std::path::PathBuf;
use std::sync::Arc;
use support::*;

fn plugin(id: &str) -> NullPlugin {
    NullPlugin {
        path: PathBuf::from(format!("{id}.clap")),
        plugin: PluginRef {
            format: PluginFormat::Clap,
            id: id.to_string(),
        },
        layout: fx_layout(),
        behavior: NullBehavior::Gain(0.5),
        latency: 17,
    }
}

fn request(id: &str) -> InstantiateRequest {
    InstantiateRequest {
        plugin: PluginRef {
            format: PluginFormat::Clap,
            id: id.to_string(),
        },
        state: None,
        sample_rate: SR,
        mode: RunMode::Realtime,
        pinned: false,
        powered: true,
    }
}

fn manager() -> (PluginManager, Arc<NullStats>) {
    mark_main_thread();
    let backend = NullBackend::new()
        .with_plugin(plugin("null.fx"))
        .with_plugin(plugin("null.fx2"));
    let stats = backend.stats();
    let mut m = PluginManager::new();
    m.add_backend(Box::new(backend));
    (m, stats)
}

fn run(h: &mut DeviceHarness, n: usize) {
    for _ in 0..n {
        h.process();
    }
}

fn harness_of(handle: PluginHandle) -> (DeviceHarness, atomik_plugin_host::InstanceId) {
    let id = handle.id;
    (DeviceHarness::new(Box::new(handle.device), SR), id)
}

#[test]
fn a_backend_that_cannot_start_in_the_background_creates_the_instance_when_first_polled() {
    let (mut m, stats) = manager();
    let a = m.begin_create(&request("null.fx")).unwrap();
    let b = m.begin_create(&request("null.fx2")).unwrap();
    assert_eq!(stats.created(), 0, "begin created nothing");
    // The ids follow the order the creations are polled in, not the order they began.
    let second = m
        .poll_create(b)
        .expect("created at the first poll")
        .unwrap();
    let first = m
        .poll_create(a)
        .expect("created at the first poll")
        .unwrap();
    assert!(second.id < first.id);
    assert_eq!((stats.created(), stats.activated()), (2, 2));
    assert_eq!(m.instance_count(), 2);
    assert!(
        m.poll_create(a).is_none(),
        "a ticket is spent by its answer"
    );
}

#[test]
fn a_creation_that_is_cancelled_or_fails_leaves_no_instance() {
    let (mut m, _stats) = manager();
    let gone = m.begin_create(&request("null.fx")).unwrap();
    m.cancel_create(gone);
    assert!(m.poll_create(gone).is_none());
    let unknown = m.begin_create(&request("no.such.plugin")).unwrap();
    assert!(m.poll_create(unknown).expect("answered").is_err());
    assert_eq!(m.instance_count(), 0);
}

// ----- instantiate -------------------------------------------------------------------------------

#[test]
fn instantiating_gives_a_device_a_layout_and_a_live_slot() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    assert_eq!(handle.layout, fx_layout());
    assert_eq!(
        handle.descriptor.sockets.len(),
        6 + 8,
        "in, sidechain and out sockets of an effect, and the eight CV inputs"
    );
    assert_eq!((stats.created(), stats.activated()), (1, 1));
    assert_eq!(m.instance_count(), 1);
    assert_eq!(
        m.slot(handle.id).unwrap().latency(),
        17,
        "the reported latency"
    );
    assert!(handle.restore_error.is_none());
    let id = handle.id;
    let (mut h, _) = harness_of(handle);
    *h.input_mut("in_l") = [1.0; BATCH];
    h.process();
    assert_eq!(
        h.output("out_l")[0],
        0.5,
        "the plugin runs behind the device"
    );
    assert!(m.contains(id));
}

#[test]
fn each_instance_gets_its_own_id() {
    let (mut m, _) = manager();
    let a = m.instantiate(&request("null.fx")).unwrap();
    let b = m.instantiate(&request("null.fx")).unwrap();
    assert_ne!(a.id, b.id);
    assert_eq!(m.instance_count(), 2);
}

#[test]
fn a_format_without_a_backend_and_an_unknown_plugin_are_errors() {
    let (mut m, stats) = manager();
    let mut vst = request("null.fx");
    vst.plugin.format = PluginFormat::Vst3;
    let err = m.instantiate(&vst).map(|_| ()).unwrap_err();
    assert!(
        matches!(err, ManagerError::NoBackend(PluginFormat::Vst3)),
        "{err:?}"
    );
    let err = m.instantiate(&request("no.such")).map(|_| ()).unwrap_err();
    assert!(matches!(err, ManagerError::Backend(_)), "{err:?}");
    assert_eq!(stats.created(), 0);
    assert_eq!(m.instance_count(), 0);
}

#[test]
fn the_pinned_and_powered_settings_reach_the_slot() {
    let (mut m, _) = manager();
    let mut r = request("null.fx");
    r.pinned = true;
    r.powered = false;
    let handle = m.instantiate(&r).unwrap();
    assert!(handle.device.pinned_to_audio_thread());
    assert!(!m.slot(handle.id).unwrap().powered());
}

#[test]
fn the_provider_trait_is_the_manager() {
    fn make(p: &mut dyn PluginProvider) -> PluginHandle {
        p.instantiate(&request("null.fx")).unwrap()
    }
    let (mut m, _) = manager();
    let handle = make(&mut m);
    assert!(m.contains(handle.id));
}

// ----- state -----------------------------------------------------------------------------------------

#[test]
fn a_saved_state_is_restored_before_the_device_is_built_and_captured_back() {
    let (mut m, _) = manager();
    let mut r = request("null.fx");
    r.state = Some(PluginStateBlob(vec![1, 2, 3, 4]));
    let handle = m.instantiate(&r).unwrap();
    assert!(handle.restore_error.is_none());
    assert_eq!(
        m.capture_state(handle.id).unwrap(),
        PluginStateBlob(vec![1, 2, 3, 4])
    );
    m.restore_state(handle.id, &PluginStateBlob(vec![9]))
        .unwrap();
    let all = m.capture_all();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].0, handle.id);
    assert_eq!(all[0].1.as_ref().unwrap(), &PluginStateBlob(vec![9]));
}

#[test]
fn the_state_of_an_unknown_instance_is_an_error() {
    let (mut m, _) = manager();
    let err = m
        .capture_state(atomik_plugin_host::InstanceId(99))
        .unwrap_err();
    assert!(matches!(err, ManagerError::UnknownInstance(_)), "{err:?}");
}

#[test]
fn param_text_comes_from_the_plugin() {
    let (mut m, _) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    assert_eq!(m.param_text(handle.id, 1, 0.5).as_deref(), Some("0.5"));
    assert_eq!(
        m.param_text(atomik_plugin_host::InstanceId(99), 1, 0.5),
        None
    );
}

// ----- restart ---------------------------------------------------------------------------------------

#[test]
fn a_restart_hands_the_processor_back_reactivates_it_and_the_device_resumes() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let (mut h, id) = harness_of(handle);
    *h.input_mut("in_l") = [1.0; BATCH];
    run(&mut h, 2);
    m.restart(id).unwrap();
    // The device answers at its next batch; until then nothing has happened.
    assert!(m.poll().is_empty());
    h.process(); // hands the processor back, outputs dry
    assert_eq!(h.output("out_l")[0], 1.0, "dry while restarting");
    let events = m.poll();
    assert_eq!(events, vec![ManagerEvent::Restarted(id)]);
    assert_eq!((stats.activated(), stats.deactivated()), (2, 1));
    run(&mut h, 2);
    assert_eq!(h.output("out_l")[0], 0.5, "the plugin is back");
    assert_eq!(stats.created(), 1, "the instance was not recreated");
}

#[test]
fn a_slow_deactivation_is_polled_without_waiting_and_the_restart_ends_when_it_is_done() {
    let (mut m, stats) = manager();
    stats.set_deactivate_delay(5);
    let (mut h, id) = harness_of(m.instantiate(&request("null.fx")).unwrap());
    *h.input_mut("in_l") = [1.0; BATCH];
    run(&mut h, 2);
    m.restart(id).unwrap();
    h.process(); // hands the processor back
    // The plugin is busy deactivating: each poll returns at once, with nothing to report yet,
    // and the plugin is not activated again until it is done.
    for _ in 0..3 {
        assert!(m.poll().is_empty());
        assert_eq!(stats.activated(), 1, "not activated while deactivating");
    }
    let mut events = Vec::new();
    for _ in 0..4 {
        events.extend(m.poll());
    }
    assert_eq!(events, vec![ManagerEvent::Restarted(id)]);
    assert_eq!((stats.activated(), stats.deactivated()), (2, 1));
    run(&mut h, 2);
    assert_eq!(h.output("out_l")[0], 0.5, "the plugin is back");
}

#[test]
fn a_layout_growth_followed_by_a_restart_reports_the_layout_and_the_device_keeps_playing() {
    let (mut m, stats) = manager();
    stats.set_deactivate_delay(2);
    let (mut h, id) = harness_of(m.instantiate(&request("null.fx")).unwrap());
    *h.input_mut("in_l") = [1.0; BATCH];
    run(&mut h, 2);
    let mut grown = fx_layout();
    grown.sidechain = true;
    grown.aux_out = 2;
    stats.change_layout(grown.clone());
    m.restart(id).unwrap();
    let mut events = Vec::new();
    for _ in 0..8 {
        h.process();
        events.extend(m.poll());
    }
    assert!(events.contains(&ManagerEvent::Restarted(id)), "{events:?}");
    assert!(
        events.iter().any(|e| matches!(
            e,
            ManagerEvent::LayoutChanged { instance, layout } if *instance == id && *layout == grown
        )),
        "{events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, ManagerEvent::Failed { .. })),
        "{events:?}"
    );
    assert_eq!(m.layout(id).unwrap(), &grown);
    run(&mut h, 2);
    assert_eq!(
        h.output("out_l")[0],
        0.5,
        "the plugin plays after the growth"
    );
}

#[test]
fn a_new_sample_rate_restarts_every_instance_at_that_rate() {
    let (mut m, stats) = manager();
    let (mut h1, id1) = harness_of(m.instantiate(&request("null.fx")).unwrap());
    let (mut h2, id2) = harness_of(m.instantiate(&request("null.fx2")).unwrap());
    m.set_sample_rate(44_100.0);
    run(&mut h1, 2);
    run(&mut h2, 2);
    let mut events = m.poll();
    events.sort_by_key(|e| match e {
        ManagerEvent::Restarted(i) => i.0,
        _ => u64::MAX,
    });
    assert_eq!(
        events,
        vec![ManagerEvent::Restarted(id1), ManagerEvent::Restarted(id2)]
    );
    assert_eq!(stats.last_sample_rate(), 44_100.0);
    assert_eq!(stats.created(), 2);
}

#[test]
fn a_restart_request_from_the_plugin_or_the_device_restarts_it() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let messenger: HostMessenger = m.slot(handle.id).unwrap().messenger();
    let (mut h, id) = harness_of(handle);
    h.process();
    messenger.post(PluginMessage::RequestRestart);
    assert!(m.poll().is_empty(), "the restart begins");
    run(&mut h, 2);
    assert_eq!(m.poll(), vec![ManagerEvent::Restarted(id)]);
    assert_eq!(stats.activated(), 2);
}

#[test]
fn a_latency_change_is_published_after_the_restart() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let messenger = m.slot(handle.id).unwrap().messenger();
    let (mut h, id) = harness_of(handle);
    h.process();
    stats.set_latency(250);
    messenger.post(PluginMessage::LatencyChanged);
    m.poll();
    run(&mut h, 2);
    let events = m.poll();
    assert!(events.contains(&ManagerEvent::Restarted(id)), "{events:?}");
    assert!(
        events.contains(&ManagerEvent::LatencyChanged {
            instance: id,
            frames: 250
        }),
        "{events:?}"
    );
    assert_eq!(m.slot(id).unwrap().latency(), 250);
}

#[test]
fn reload_restarts_a_failed_device() {
    let (mut m, _) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let (mut h, id) = harness_of(handle);
    h.process();
    m.reload(id).unwrap();
    run(&mut h, 2);
    assert_eq!(m.poll(), vec![ManagerEvent::Restarted(id)]);
}

#[test]
fn a_restart_that_cannot_reactivate_is_reported() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let (mut h, id) = harness_of(handle);
    h.process();
    stats.fail_next_activation();
    m.restart(id).unwrap();
    run(&mut h, 2);
    let events = m.poll();
    assert!(
        matches!(events.as_slice(), [ManagerEvent::RestartFailed { instance, .. }] if *instance == id),
        "{events:?}"
    );
    // The device keeps outputting dry while it has no processor.
    *h.input_mut("in_l") = [0.25; BATCH];
    run(&mut h, 2);
    assert_eq!(h.output("out_l")[0], 0.25);
}

// ----- the reaper -------------------------------------------------------------------------------------

#[test]
fn a_dropped_device_is_deactivated_and_destroyed_on_the_next_poll() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    let (mut h, _) = harness_of(handle);
    h.process();
    drop(h);
    assert_eq!(stats.destroyed(), 0, "dropping the device destroys nothing");
    let events = m.poll();
    assert_eq!(events, vec![ManagerEvent::Destroyed(id)]);
    assert_eq!((stats.deactivated(), stats.destroyed()), (1, 1));
    assert_eq!(m.instance_count(), 0);
}

#[test]
fn a_device_dropped_while_restarting_is_still_torn_down() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    let (mut h, _) = harness_of(handle);
    h.process();
    m.restart(id).unwrap();
    h.process(); // the processor is now with the manager's ring
    drop(h);
    let events = m.poll();
    assert!(events.contains(&ManagerEvent::Destroyed(id)), "{events:?}");
    assert_eq!(stats.destroyed(), 1);
    assert_eq!(stats.activated(), stats.deactivated());
}

// The guard is a `debug_assert!` (`threads::assert_main_thread`): release builds do not check.
#[cfg(debug_assertions)]
#[test]
fn every_manager_entry_point_refuses_to_run_off_the_main_thread() {
    // A thread that never called `mark_main_thread`: the guard trips (debug builds).
    let result = std::thread::spawn(|| {
        let mut m = PluginManager::new();
        m.poll();
    })
    .join();
    assert!(
        result.is_err(),
        "poll must refuse to run off the main thread"
    );
}

// ----- engine restarts keep the instances -------------------------------------------------------------

#[test]
fn a_retained_instance_survives_its_device_and_is_reattached_without_recreation() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    let (mut h, _) = harness_of(handle);
    h.process();
    m.retain(id, true);
    drop(h); // the engine is torn down
    assert!(m.poll().is_empty(), "retained: no Destroyed event");
    assert_eq!(stats.deactivated(), 1);
    assert_eq!(stats.destroyed(), 0);
    assert!(m.contains(id));
    let again = m.reattach(id, 44_100.0).unwrap();
    assert_eq!(again.id, id);
    assert_eq!(stats.created(), 1, "the instance counter is unchanged");
    assert_eq!(stats.activated(), 2);
    assert_eq!(stats.last_sample_rate(), 44_100.0);
    let (mut h, _) = harness_of(again);
    *h.input_mut("in_l") = [1.0; BATCH];
    h.process();
    assert_eq!(h.output("out_l")[0], 0.5);
}

#[test]
fn reattaching_a_live_instance_or_an_unknown_one_is_an_error() {
    let (mut m, _) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let err = m.reattach(handle.id, SR).map(|_| ()).unwrap_err();
    assert!(matches!(err, ManagerError::NotParked(_)), "{err:?}");
    let err = m
        .reattach(atomik_plugin_host::InstanceId(77), SR)
        .map(|_| ())
        .unwrap_err();
    assert!(matches!(err, ManagerError::UnknownInstance(_)), "{err:?}");
}

#[test]
fn a_parked_instance_can_be_removed_for_good() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    m.retain(id, true);
    drop(handle.device);
    m.poll();
    m.remove(id).unwrap();
    assert_eq!(stats.destroyed(), 1);
    assert!(!m.contains(id));
}

// ----- messages --------------------------------------------------------------------------------------------

#[test]
fn plugin_messages_become_manager_events_tagged_with_the_instance() {
    let (mut m, _) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    let messenger = m.slot(id).unwrap().messenger();
    for msg in [
        PluginMessage::ParamEdit {
            id: 3,
            value: 0.25,
            phase: ParamPhase::Change,
        },
        PluginMessage::StateDirty,
        PluginMessage::GuiResize { w: 400, h: 300 },
        PluginMessage::GuiFrame {
            x: 10,
            y: 20,
            w: 416,
            h: 339,
        },
        PluginMessage::GuiClosed,
        PluginMessage::GuiRequestShow,
        PluginMessage::GuiRequestHide,
        PluginMessage::Log {
            level: LogLevel::Warning,
            text: "hello".to_string(),
        },
        PluginMessage::Failed { reason: "boom" },
    ] {
        assert!(messenger.post(msg));
    }
    let events = m.poll();
    assert_eq!(
        events,
        vec![
            // A flag comes out before the messages that carry data.
            ManagerEvent::StateDirty(id),
            ManagerEvent::ParamEdit {
                instance: id,
                param: 3,
                value: 0.25,
                phase: ParamPhase::Change
            },
            ManagerEvent::GuiResize {
                instance: id,
                w: 400,
                h: 300
            },
            ManagerEvent::GuiFrame {
                instance: id,
                x: 10,
                y: 20,
                w: 416,
                h: 339
            },
            ManagerEvent::GuiClosed(id),
            ManagerEvent::GuiRequestShow(id),
            ManagerEvent::GuiRequestHide(id),
            ManagerEvent::Log {
                instance: id,
                level: LogLevel::Warning,
                text: "hello".to_string()
            },
            ManagerEvent::Failed {
                instance: id,
                reason: "boom".to_string()
            },
        ]
    );
    assert!(m.poll().is_empty(), "drained");
}

#[test]
fn notes_still_reach_a_managed_device() {
    // A smoke test over the whole stack: a managed synth device plays a note.
    mark_main_thread();
    let mut p = plugin("null.synth");
    p.layout = synth_layout();
    p.behavior = NullBehavior::Gain(1.0);
    let backend = NullBackend::new().with_plugin(p);
    let mut m = PluginManager::new();
    m.add_backend(Box::new(backend));
    let handle = m.instantiate(&request("null.synth")).unwrap();
    let (mut h, _) = harness_of(handle);
    h.push_note(
        "notes_in",
        NoteEvent {
            offset: 0,
            kind: NoteKind::On {
                key: 60,
                velocity: 1.0,
            },
        },
    );
    h.process();
}

// ----- sandboxed (lost) instances ------------------------------------------------------------------

#[test]
fn a_process_exit_message_becomes_a_crashed_event_with_its_reason() {
    let (mut m, _) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    let messenger = m.slot(id).unwrap().messenger();
    messenger.post(PluginMessage::ProcessExited {
        reason: "exited with code 3".to_string(),
    });
    assert_eq!(
        m.poll(),
        vec![ManagerEvent::Crashed {
            instance: id,
            reason: "exited with code 3".to_string()
        }]
    );
}

#[test]
fn restarting_or_reloading_a_lost_instance_is_an_error_and_nothing_happens() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let (mut h, id) = harness_of(handle);
    h.process();
    assert!(!m.is_lost(id));
    stats.set_lost(true);
    assert!(m.is_lost(id));
    for result in [m.restart(id), m.reload(id)] {
        let err = result.unwrap_err();
        assert!(
            matches!(&err, ManagerError::Backend(e) if e.to_string() == atomik_plugin_host::LOST),
            "{err:?}"
        );
    }
    run(&mut h, 3);
    assert!(m.poll().is_empty(), "no restart began");
    assert_eq!(stats.activated(), 1);
    assert!(!m.slot(id).unwrap().stop_requested());
}

#[test]
fn a_lost_instance_is_not_restarted_by_a_latency_change_or_a_new_sample_rate() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let messenger = m.slot(handle.id).unwrap().messenger();
    let (mut h, id) = harness_of(handle);
    h.process();
    stats.set_lost(true);
    messenger.post(PluginMessage::LatencyChanged);
    messenger.post(PluginMessage::RequestRestart);
    m.poll();
    m.set_sample_rate(44_100.0);
    run(&mut h, 3);
    m.poll();
    assert_eq!(stats.activated(), 1, "never re-activated");
    assert!(!m.slot(id).unwrap().stop_requested());
}

#[test]
fn the_editor_kind_and_the_external_editor_route_to_the_instance() {
    use atomik_plugin_host::{EditorKind, NativeParent};
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    assert_eq!(m.editor_kind(id), Some(EditorKind::Embedded));
    assert!(m.open_external_editor(id, None).is_err());
    stats.set_external_editor(true);
    assert_eq!(m.editor_kind(id), Some(EditorKind::External));
    m.open_external_editor(id, Some(NativeParent::Win32(7)))
        .unwrap();
    assert_eq!(stats.external_opens(), 1);
    assert_eq!(m.editor_kind(atomik_plugin_host::InstanceId(999)), None);
}

/// A plugin may check its licence online or show its own dialogs before its editor opens:
/// the manager starts the opening, reports it when it is done, and holds a restart back
/// meanwhile (the plugin's main thread answers nothing until then).
#[test]
fn a_slow_external_editor_is_reported_when_open_and_holds_restarts_back() {
    let (mut m, stats) = manager();
    stats.set_external_editor(true);
    stats.set_external_editor_delay(3);
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let messenger = m.slot(handle.id).unwrap().messenger();
    let (mut h, id) = harness_of(handle);
    h.process();
    assert!(!m.begin_open_external_editor(id, None).unwrap(), "not yet");
    assert!(m.is_editor_opening(id));
    assert!(
        !m.begin_open_external_editor(id, None).unwrap(),
        "asking again changes nothing"
    );
    messenger.post(PluginMessage::RequestRestart);
    assert!(m.poll().is_empty());
    run(&mut h, 2);
    assert!(m.poll().is_empty(), "the restart waits for the editor");
    assert_eq!(stats.activated(), 1);
    assert_eq!(m.poll(), vec![ManagerEvent::EditorOpened(id)]);
    assert!(!m.is_editor_opening(id));
    assert_eq!(stats.external_opens(), 1);
    // The held restart goes on now.
    run(&mut h, 2);
    let events = m.poll();
    assert!(events.contains(&ManagerEvent::Restarted(id)), "{events:?}");
    assert_eq!(stats.activated(), 2);
}

/// Two instances of one plugin open their editors on their own: each is reported once, for
/// its own id, and the one that opens first does not report or release the other.
#[test]
fn two_instances_of_one_plugin_report_their_own_editor_opening() {
    let (mut m, stats) = manager();
    stats.set_external_editor(true);
    stats.set_external_editor_delay(3);
    let (ha, hb) = (
        m.instantiate(&request("null.fx")).unwrap(),
        m.instantiate(&request("null.fx")).unwrap(),
    );
    let (a, b) = (ha.id, hb.id);
    assert_ne!(a, b);
    assert!(!m.begin_open_external_editor(a, None).unwrap());
    assert!(m.is_editor_opening(a));
    assert!(!m.is_editor_opening(b), "B was not asked");
    m.poll();
    assert!(!m.begin_open_external_editor(b, None).unwrap());
    assert!(m.is_editor_opening(a) && m.is_editor_opening(b));
    let mut seen = Vec::new();
    for _ in 0..8 {
        seen.extend(m.poll());
    }
    assert_eq!(
        seen,
        vec![ManagerEvent::EditorOpened(a), ManagerEvent::EditorOpened(b)],
        "each id once, A first (it began first)"
    );
    assert!(!m.is_editor_opening(a) && !m.is_editor_opening(b));
    assert_eq!(stats.external_opens(), 2);
    // Closing A leaves B open and asks nothing more of either.
    m.close_gui(a).unwrap();
    assert_eq!(stats.external_closes(), 1);
    assert!(m.poll().is_empty());
    assert_eq!(stats.external_opens(), 2);
}

#[test]
fn presets_are_listed_and_loaded_through_the_manager() {
    let (mut m, stats) = manager();
    let id = m.instantiate(&request("null.fx")).unwrap().id;
    assert!(m.list_presets(id).is_empty(), "off by default");
    assert!(m.load_preset(id, "init").is_err());
    stats.set_presets(true);
    assert_eq!(m.list_presets(id).len(), 3);
    m.load_preset(id, "warm").unwrap();
    assert_eq!(m.capture_state(id).unwrap().0, b"preset:warm");
    assert!(m.load_preset(id, "nope").is_err());
}

#[test]
fn a_preset_moves_the_param_values_the_manager_reads_back() {
    let (mut m, stats) = manager();
    let id = m.instantiate(&request("null.fx")).unwrap().id;
    stats.set_presets(true);
    let before = m.read_params(id);
    m.load_preset(id, "warm").unwrap();
    let after = m.read_params(id);
    assert_eq!(before.len(), after.len());
    assert_ne!(before, after, "the preset changed the values");
    // Restoring a state that is no preset puts the defaults back.
    m.restore_state(id, &atomik_device_sdk::PluginStateBlob(b"x".to_vec()))
        .unwrap();
    assert_eq!(m.read_params(id), before);
    assert!(
        m.read_params(atomik_plugin_host::InstanceId(999))
            .is_empty()
    );
}

#[test]
fn the_presets_and_the_params_are_asked_for_without_waiting_and_come_through_the_soft_answers() {
    use atomik_plugin_host::SoftAnswer;
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    stats.set_presets(true);
    // A plugin that answers at once gives the list and the values at once.
    assert_eq!(m.request_presets(id).unwrap().map(|l| l.len()), Some(3));
    assert!(m.request_params(id).unwrap().is_some());
    // A busy one gives neither now, and each comes later as a cosmetic answer.
    stats.set_soft_busy(true);
    assert_eq!(m.request_presets(id).unwrap(), None);
    assert_eq!(m.request_params(id).unwrap(), None);
    m.poll();
    assert!(m.take_soft_answers().is_empty(), "still busy");
    stats.set_soft_busy(false);
    m.poll();
    let answers: Vec<SoftAnswer> = m.take_soft_answers().into_iter().map(|(_, a)| a).collect();
    assert!(
        matches!(&answers[..], [SoftAnswer::Presets(Some(p)), SoftAnswer::Params(Some(_))] if p.len() == 3),
        "{answers:?}"
    );
    assert!(
        m.request_presets(atomik_plugin_host::InstanceId(999))
            .is_err()
    );
}

#[test]
fn a_preset_load_the_plugin_takes_time_for_is_polled_and_a_refusal_ends_it_with_its_error() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    stats.set_presets(true);
    stats.set_preset_delay(3);
    m.ask_preset_load(id, "warm").unwrap();
    assert!(m.collect_preset_load(id).is_none(), "not loaded yet");
    assert!(m.collect_preset_load(id).is_none());
    assert!(matches!(m.collect_preset_load(id), Some(Ok(()))));
    assert!(m.collect_preset_load(id).is_none(), "collected once");
    assert_eq!(m.capture_state(id).unwrap().0, b"preset:warm");
    // A preset the plugin does not know ends with the error, after the delay as well.
    m.ask_preset_load(id, "nope").unwrap();
    let mut ended = None;
    for _ in 0..5 {
        ended = m.collect_preset_load(id);
        if ended.is_some() {
            break;
        }
    }
    assert!(matches!(ended, Some(Err(_))), "{ended:?}");
    // Without a delay the load is done when the call returns.
    stats.set_preset_delay(0);
    m.ask_preset_load(id, "init").unwrap();
    assert!(matches!(m.collect_preset_load(id), Some(Ok(()))));
}

#[test]
fn an_offline_instance_waits_for_a_preset_load_where_a_live_one_does_not() {
    let (mut m, stats) = manager();
    stats.set_presets(true);
    stats.set_preset_delay(3);
    let live = m.instantiate(&request("null.fx")).unwrap().id;
    let mut offline = request("null.fx2");
    offline.mode = RunMode::Offline;
    let offline = m.instantiate(&offline).unwrap().id;
    m.ask_preset_load(live, "warm").unwrap();
    m.ask_preset_load(offline, "warm").unwrap();
    assert!(m.collect_preset_load(live).is_none(), "live: still loading");
    assert!(
        matches!(m.collect_preset_load(offline), Some(Ok(()))),
        "offline: loaded when asked"
    );
    // A refusal is the error of the ask itself when the plugin waited.
    assert!(m.ask_preset_load(offline, "nope").is_err());
}

// ----- background capture ----------------------------------------------------------------------------

#[test]
fn an_offline_capture_waits_for_the_plugin_at_the_ask_where_a_live_one_does_not() {
    let (mut m, stats) = manager();
    stats.set_background_capture(true);
    stats.hold_captures(true);
    let live = m.instantiate(&request("null.fx")).unwrap().id;
    let mut offline = request("null.fx2");
    offline.mode = RunMode::Offline;
    let offline = m.instantiate(&offline).unwrap().id;
    m.ask_capture(live).unwrap();
    assert!(
        m.collect_capture(live).is_none(),
        "live: the plugin is busy"
    );
    assert_eq!(stats.sync_captures(), 0, "live: nothing was waited for");
    m.ask_capture(offline).unwrap();
    assert_eq!(stats.sync_captures(), 1, "offline: waited for at the ask");
    assert!(m.collect_capture(offline).is_some_and(|l| l.result.is_ok()));
}

#[test]
fn a_background_capture_is_requested_without_waiting_and_collected_when_it_lands() {
    let (mut m, stats) = manager();
    stats.set_background_capture(true);
    stats.hold_captures(true);
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    m.restore_state(id, &PluginStateBlob(vec![5])).unwrap();
    m.ask_capture(id).unwrap();
    assert!(m.capture_out(id));
    assert!(m.collect_capture(id).is_none(), "the plugin is busy");
    assert_eq!(stats.sync_captures(), 0, "nothing was waited for");
    stats.hold_captures(false);
    let landed = m.collect_capture(id).expect("it landed");
    assert_eq!(landed.result.unwrap(), PluginStateBlob(vec![5]));
    assert!(!landed.again && !landed.stale);
    assert!(!m.capture_out(id));
    assert!(m.collect_capture(id).is_none(), "collected once");
}

#[test]
fn a_request_while_one_is_out_sends_nothing_and_says_ask_again() {
    let (mut m, stats) = manager();
    stats.set_background_capture(true);
    stats.hold_captures(true);
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    m.ask_capture(id).unwrap();
    m.ask_capture(id).unwrap();
    m.ask_capture(id).unwrap();
    assert_eq!(stats.capture_requests(), 1);
    stats.hold_captures(false);
    let landed = m.collect_capture(id).expect("it landed");
    assert!(landed.again, "the state may have changed since the request");
    m.ask_capture(id).unwrap();
    assert_eq!(stats.capture_requests(), 2);
}

#[test]
fn a_state_restored_while_a_capture_is_out_makes_its_answer_stale() {
    let (mut m, stats) = manager();
    stats.set_background_capture(true);
    stats.hold_captures(true);
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    m.ask_capture(id).unwrap();
    m.restore_state(id, &PluginStateBlob(vec![7])).unwrap();
    stats.hold_captures(false);
    let landed = m.collect_capture(id).expect("it landed");
    assert!(landed.stale);
    // A request after the restore is current.
    m.ask_capture(id).unwrap();
    let landed = m.collect_capture(id).expect("it landed");
    assert!(!landed.stale);
    assert_eq!(landed.result.unwrap(), PluginStateBlob(vec![7]));
}

#[test]
fn a_synchronous_capture_takes_the_place_of_the_one_that_is_out() {
    let (mut m, stats) = manager();
    stats.set_background_capture(true);
    stats.hold_captures(true);
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    m.ask_capture(id).unwrap();
    assert_eq!(m.capture_state(id).unwrap(), PluginStateBlob(Vec::new()));
    assert!(!m.capture_out(id));
    assert!(m.collect_capture(id).is_none());
}

#[test]
fn a_plugin_in_this_process_answers_a_background_request_at_once() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    m.restore_state(id, &PluginStateBlob(vec![3])).unwrap();
    m.ask_capture(id).unwrap();
    let landed = m.collect_capture(id).expect("at once");
    assert_eq!(landed.result.unwrap(), PluginStateBlob(vec![3]));
    assert_eq!(stats.capture_requests(), 0, "no background request existed");
}

#[test]
fn an_instance_that_is_gone_answers_a_capture_poll_as_stale() {
    let (mut m, _) = manager();
    let landed = m
        .collect_capture(atomik_plugin_host::InstanceId(99))
        .expect("an answer");
    assert!(landed.stale && landed.result.is_err());
}

#[test]
fn a_stall_record_is_kept_out_of_the_event_stream_and_comes_from_take_stalls() {
    let (mut m, _) = manager();
    // The handle is kept: dropping it would destroy the instance and post its own event.
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    assert!(m.take_stalls().is_empty());
    let messenger = m.slot(id).unwrap().messenger();
    assert!(messenger.post(PluginMessage::Stall {
        call: "CaptureState".to_string(),
        ms: 70,
        outcome: atomik_plugin_host::StallOutcome::Answered,
    }));
    assert_eq!(m.poll(), vec![], "wall-time diagnostics are not events");
    let stalls = m.take_stalls();
    assert_eq!(stalls.len(), 1);
    assert_eq!(
        (stalls[0].instance, stalls[0].call.as_str(), stalls[0].ms),
        (id, "CaptureState", 70)
    );
    assert!(m.take_stalls().is_empty(), "taken once");
    // A caller that never drains them cannot make the list grow without bound.
    for ms in 0..100 {
        let _ = messenger.post(PluginMessage::Stall {
            call: "ReadParams".to_string(),
            ms,
            outcome: atomik_plugin_host::StallOutcome::TimedOut,
        });
        let _ = m.poll();
    }
    let kept = m.take_stalls();
    assert_eq!(kept.len(), 64);
    assert_eq!(kept.last().map(|s| s.ms), Some(99));
}

// ----- a plugin that is alive but does not answer ----------------------------------------------------

#[test]
fn a_plugin_that_does_not_answer_is_reported_once_when_it_starts_and_once_when_it_is_back() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    assert!(m.not_responding(id).is_none());
    assert!(m.poll().is_empty());
    stats.set_not_responding(true);
    assert_eq!(m.not_responding(id).as_deref(), Some("CaptureState"));
    let err = m.capture_state(id).unwrap_err();
    assert!(err.is_not_responding(), "{err}");
    assert!(
        !ManagerError::UnknownInstance(id).is_not_responding(),
        "only the busy error says so"
    );
    let events = m.poll();
    assert_eq!(
        events,
        vec![ManagerEvent::NotResponding {
            instance: id,
            call: "CaptureState".to_string()
        }]
    );
    assert!(m.poll().is_empty(), "reported once");
    stats.set_not_responding(false);
    assert!(m.not_responding(id).is_none());
    assert_eq!(m.poll(), vec![ManagerEvent::Responding(id)]);
    assert!(m.poll().is_empty());
    assert!(m.capture_state(id).is_ok(), "it works again");
    drop(handle);
}

#[test]
fn pinned_params_are_in_the_table_of_an_instance_made_after_they_were_set() {
    let (mut m, _stats) = manager();
    let plugin = request("null.fx").plugin;
    let row = param(777, "Pinned", 0.0, 1.0, 0.5, false);
    let plain = m.instantiate(&request("null.fx")).unwrap();
    assert!(plain.layout.params.iter().all(|p| p.id != 777));
    assert!(plain.descriptor.param_by_key("p777").is_none());

    m.set_pinned_params(&plugin, vec![row.clone()]);
    let pinned = m.instantiate(&request("null.fx")).unwrap();
    let ids: Vec<u32> = pinned.layout.params.iter().map(|p| p.id).collect();
    assert_eq!(
        ids,
        [1, 2, 3, 4, 777],
        "the plugin's own params, then the pin"
    );
    assert!(pinned.descriptor.param_by_key("p777").is_some());
    assert_eq!(m.layout(pinned.id).unwrap(), &pinned.layout);
    // The instance made before keeps the table it had; another plugin is not touched.
    assert!(
        m.layout(plain.id)
            .unwrap()
            .params
            .iter()
            .all(|p| p.id != 777)
    );
    let other = m.instantiate(&request("null.fx2")).unwrap();
    assert!(other.layout.params.iter().all(|p| p.id != 777));

    // Clearing the pins gives the plugin's own table again.
    m.set_pinned_params(&plugin, Vec::new());
    let cleared = m.instantiate(&request("null.fx")).unwrap();
    assert!(cleared.layout.params.iter().all(|p| p.id != 777));
}

/// What one restart request costs: post it, begin, hand the processor back, finish.
fn ask_and_restart(
    m: &mut PluginManager,
    h: &mut DeviceHarness,
    messenger: &HostMessenger,
) -> Vec<ManagerEvent> {
    messenger.post(PluginMessage::RequestRestart);
    let mut events = m.poll();
    run(h, 2);
    events.extend(m.poll());
    events
}

fn warnings(events: &[ManagerEvent]) -> usize {
    events
        .iter()
        .filter(|e| {
            matches!(
                e,
                ManagerEvent::Log {
                    level: LogLevel::Warning,
                    ..
                }
            )
        })
        .count()
}

/// A plugin that asks again and again is honoured for a burst of restarts, then ignored (and the
/// log says so once). The rule counts polls, never time: after enough polls without a request it
/// is honoured again.
#[test]
fn a_plugin_that_keeps_asking_for_restarts_is_ignored_after_a_burst() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let messenger = m.slot(handle.id).unwrap().messenger();
    let (mut h, id) = harness_of(handle);
    h.process();
    let mut events = Vec::new();
    for _ in 0..(RESTART_BURST + 6) {
        events.extend(ask_and_restart(&mut m, &mut h, &messenger));
    }
    assert_eq!(stats.activated(), 1 + RESTART_BURST as usize, "{events:?}");
    assert_eq!(warnings(&events), 1, "said once: {events:?}");
    // It keeps running in its last activation.
    h.process();
    assert!(!m.slot(id).unwrap().stop_requested());

    // A calm stretch ends the burst: the next request is honoured, and a new burst may warn.
    for _ in 0..RESTART_QUIET_POLLS {
        h.process();
        assert!(m.poll().is_empty());
    }
    let events = ask_and_restart(&mut m, &mut h, &messenger);
    assert!(events.contains(&ManagerEvent::Restarted(id)), "{events:?}");
    assert_eq!(stats.activated(), 2 + RESTART_BURST as usize);
}

/// Requests spread out in time never reach the limit.
#[test]
fn restart_requests_with_calm_in_between_are_all_honoured() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let messenger = m.slot(handle.id).unwrap().messenger();
    let (mut h, _id) = harness_of(handle);
    h.process();
    let mut events = Vec::new();
    for _ in 0..(RESTART_BURST + 3) {
        events.extend(ask_and_restart(&mut m, &mut h, &messenger));
        for _ in 0..RESTART_QUIET_POLLS {
            h.process();
            events.extend(m.poll());
        }
    }
    assert_eq!(stats.activated(), 1 + RESTART_BURST as usize + 3);
    assert_eq!(warnings(&events), 0, "{events:?}");
}

#[test]
fn renamed_params_reach_the_app_without_a_restart() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let messenger = m.slot(handle.id).unwrap().messenger();
    let (mut h, id) = harness_of(handle);
    h.process();
    let mut renamed = m.layout(id).unwrap().clone();
    renamed.params[0].name = "Renamed".to_string();
    messenger.post(PluginMessage::ParamTitles(Box::new(renamed.clone())));
    let events = m.poll();
    assert_eq!(
        events,
        vec![ManagerEvent::ParamTitlesChanged {
            instance: id,
            layout: renamed.clone()
        }]
    );
    assert_eq!(m.layout(id), Some(&renamed));
    // The same titles again are nothing new.
    messenger.post(PluginMessage::ParamTitles(Box::new(renamed.clone())));
    assert!(m.poll().is_empty());
    run(&mut h, 2);
    assert_eq!(stats.activated(), 1);
}

/// The polls that go by while a restart is under way are not calm (the plugin cannot ask then): a
/// restart that takes longer than the quiet window does not end its own burst.
#[test]
fn a_slow_restart_does_not_end_the_burst_it_belongs_to() {
    let (mut m, stats) = manager();
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let messenger = m.slot(handle.id).unwrap().messenger();
    let (mut h, id) = harness_of(handle);
    h.process();
    stats.set_deactivate_delay(RESTART_QUIET_POLLS as usize + 50);
    let mut events = Vec::new();
    for round in 0..(RESTART_BURST + 3) {
        messenger.post(PluginMessage::RequestRestart);
        let honoured = round < RESTART_BURST;
        let mut done = false;
        // A honoured restart is waited for (far longer than the quiet window); a request that is
        // turned down is only polled a few times, which is calm for nobody.
        for _ in 0..(RESTART_QUIET_POLLS * 4) {
            h.process();
            let got = m.poll();
            done = got.contains(&ManagerEvent::Restarted(id));
            events.extend(got);
            if done || !honoured {
                break;
            }
        }
        assert_eq!(done, honoured, "round {round}: {events:?}");
        if !honoured {
            for _ in 0..3 {
                h.process();
                events.extend(m.poll());
            }
        }
    }
    assert_eq!(stats.activated(), 1 + RESTART_BURST as usize, "{events:?}");
    assert_eq!(warnings(&events), 1, "said once: {events:?}");
}

#[test]
fn a_poll_with_nothing_to_report_allocates_nothing_once_it_has_run() {
    let (mut m, _stats) = manager();
    let handles: Vec<_> = (0..8)
        .map(|i| {
            m.instantiate(&request(if i % 2 == 0 { "null.fx" } else { "null.fx2" }))
                .unwrap()
        })
        .collect();
    assert_eq!(m.instance_count(), 8);
    let _ = m.poll();
    // The list of ids the poll walks is kept: the second poll does not build it again (and
    // nothing else a poll does with the null backend allocates when it has nothing to report).
    let events = atomik_testkit::no_alloc::assert_no_alloc(|| m.poll());
    assert!(events.is_empty());
    drop(events);
    drop(handles);
}

#[test]
fn a_plugin_whose_layout_changed_while_it_activated_is_installed_with_the_layout_it_has() {
    let (mut m, stats) = manager();
    let mut grown = fx_layout();
    grown.sidechain = true;
    grown.aux_out = 2;
    // The plugin reports the change while it restores its state and activates.
    stats.change_layout(grown.clone());
    let handle = m.instantiate(&request("null.fx")).unwrap();
    let id = handle.id;
    assert_eq!(handle.layout, grown, "the handle");
    let want = atomik_device_sdk::descriptor_for(
        &PluginRef {
            format: PluginFormat::Clap,
            id: "null.fx".to_string(),
        },
        &grown,
    )
    .unwrap();
    assert!(
        std::ptr::eq(handle.descriptor, want),
        "the device is made from the descriptor of the new layout"
    );
    assert_eq!(m.layout(id).unwrap(), &grown, "the manager's list");
    let (mut h, _) = harness_of(handle);
    *h.input_mut("in_l") = [1.0; BATCH];
    run(&mut h, 2);
    assert_eq!(h.output("out_l")[0], 0.5, "the plugin plays");
    // A later restart does not report the change the device already carries.
    m.restart(id).unwrap();
    let mut events = Vec::new();
    for _ in 0..6 {
        h.process();
        events.extend(m.poll());
    }
    assert!(events.contains(&ManagerEvent::Restarted(id)), "{events:?}");
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, ManagerEvent::LayoutChanged { .. })),
        "{events:?}"
    );
}
