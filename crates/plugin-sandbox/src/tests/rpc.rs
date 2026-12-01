//! RPC: replies are routed by id, errors keep their kind, and a call that matters that is not
//! answered in time kills the child.

use super::*;
use crate::clock::now;
use crate::fake::{Action, FAKE_PID, FakeOptions, fake_layout, start_with, test_timeouts};
use atomik_device_sdk::PluginStateBlob;
use atomik_plugin_host::{EditorKind, NativeParent, PluginInstance};
use atomik_plugin_ipc::{FromChild, PROTOCOL_VERSION, ToChild, WireErrorKind, WireParent};
use std::sync::atomic::Ordering;

#[test]
fn the_hello_exchange_and_instantiate_give_the_layout_and_the_facts() {
    let r = rig(FakeOptions::default());
    assert_eq!(r.instance.layout().name, "Fake Gain");
    assert_eq!(r.instance.layout().params.len(), 1);
    assert!(r.instance.has_gui());
    assert_eq!(r.instance.latency_frames(), 7);
    assert_eq!(r.instance.native_handle(), FAKE_PID as usize);
    assert_eq!(r.instance.editor_kind(), EditorKind::External);
    assert!(!r.instance.is_lost());
    assert_eq!(r.live.load(Ordering::SeqCst), 1);
    let requests = r.fake.ctl.requests();
    assert!(
        matches!(
            requests[0],
            ToChild::Hello {
                protocol: PROTOCOL_VERSION
            }
        ),
        "{requests:?}"
    );
    assert!(matches!(requests[1], ToChild::Instantiate { .. }));
}

#[test]
fn a_child_that_speaks_another_protocol_is_refused_with_a_clear_error() {
    let started = start(FakeOptions {
        protocol: 99,
        ..FakeOptions::default()
    });
    let err = started.instance.map(|_| ()).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("protocol 99"), "{text}");
    assert!(started.fake.ctl.was_killed());
}

#[test]
fn replies_are_routed_to_the_call_that_asked_by_their_id() {
    let mut r = rig(FakeOptions::default());
    assert_eq!(
        r.instance.param_text(1, 0.25).as_deref(),
        Some("0.25 units")
    );
    assert_eq!(r.instance.default_pins(), vec![1, 2]);
    assert!(!r.instance.take_layout_changed());
    let blob = r.instance.capture_state().unwrap();
    assert_eq!(blob, PluginStateBlob(b"fake state".to_vec()));
    r.instance
        .restore_state(&PluginStateBlob(vec![1, 2, 3]))
        .unwrap();
    assert_eq!(r.fake.ctl.restored(), vec![vec![1, 2, 3]]);
    r.instance.close_gui();
    assert!(
        r.fake
            .ctl
            .requests()
            .iter()
            .any(|q| matches!(q, ToChild::CloseGui { .. }))
    );
}

#[test]
fn a_reply_with_another_id_is_ignored() {
    let mut r = rig(FakeOptions::default().script(|req, _| match req {
        ToChild::ParamText { id, .. } => Some(Action::Reply(vec![
            (
                FromChild::Text {
                    id: id + 100,
                    text: Some("stale".to_string()),
                },
                None,
            ),
            (
                FromChild::Text {
                    id: *id,
                    text: Some("right".to_string()),
                },
                None,
            ),
        ])),
        _ => None,
    }));
    assert_eq!(r.instance.param_text(1, 0.5).as_deref(), Some("right"));
}

#[test]
fn an_error_reply_keeps_its_kind_and_text() {
    let mut r = rig(FakeOptions::default().script(|req, _| match req {
        ToChild::CaptureState { id } => Some(Action::Reply(vec![(
            FromChild::Err {
                id: *id,
                kind: WireErrorKind::Unsupported,
                text: "no state".to_string(),
            },
            None,
        )])),
        ToChild::RestoreState { id } => Some(Action::Reply(vec![(
            FromChild::Err {
                id: *id,
                kind: WireErrorKind::Failed,
                text: "bad blob".to_string(),
            },
            None,
        )])),
        _ => None,
    }));
    assert_eq!(
        r.instance.capture_state().unwrap_err(),
        BackendError::Unsupported("no state".to_string())
    );
    assert_eq!(
        r.instance
            .restore_state(&PluginStateBlob(vec![0]))
            .unwrap_err(),
        BackendError::Failed("bad blob".to_string())
    );
    // An error reply is not a lost child.
    assert!(!r.instance.is_lost());
    assert_eq!(r.instance.param_text(1, 0.5).as_deref(), Some("0.50 units"));
}

#[test]
fn a_changed_layout_replaces_the_layout_and_reports_true() {
    let mut changed = fake_layout();
    changed.name = "Fake Gain 2".to_string();
    let mut r = rig(FakeOptions::default().script(move |req, _| match req {
        ToChild::TakeLayoutChanged { id } => Some(Action::Reply(vec![(
            FromChild::LayoutChanged {
                id: *id,
                layout: Some(changed.clone()),
            },
            None,
        )])),
        _ => None,
    }));
    assert!(r.instance.take_layout_changed());
    assert_eq!(r.instance.layout().name, "Fake Gain 2");
}

#[test]
fn activate_reports_the_new_latency_and_a_second_activate_needs_a_deactivate() {
    let mut r = rig(FakeOptions::default());
    let p = r
        .instance
        .activate(&cfg(48_000.0, RunMode::Realtime))
        .unwrap();
    assert_eq!(r.instance.latency_frames(), 9);
    let err = r
        .instance
        .activate(&cfg(48_000.0, RunMode::Realtime))
        .map(|_| ())
        .unwrap_err();
    assert!(err.to_string().contains("already active"), "{err}");
    r.instance.deactivate(p);
    assert!(
        r.fake
            .ctl
            .requests()
            .iter()
            .any(|q| matches!(q, ToChild::Deactivate { .. }))
    );
    let again = r
        .instance
        .activate(&cfg(44_100.0, RunMode::Offline))
        .unwrap();
    let activations: Vec<_> = r
        .fake
        .ctl
        .requests()
        .into_iter()
        .filter_map(|q| match q {
            ToChild::Activate {
                sample_rate,
                frames,
                offline,
                ..
            } => Some((sample_rate.to_bits(), frames, offline)),
            _ => None,
        })
        .collect();
    assert_eq!(
        activations,
        vec![
            (48_000.0f64.to_bits(), 64, false),
            (44_100.0f64.to_bits(), 64, true)
        ]
    );
    drop(again);
}

#[test]
fn non_finite_numbers_are_never_sent() {
    let mut r = rig(FakeOptions::default());
    assert_eq!(r.instance.param_text(1, f64::NAN), None);
    for rate in [f64::NAN, 0.0, f64::INFINITY] {
        let err = r
            .instance
            .activate(&cfg(rate, RunMode::Realtime))
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(err, BackendError::Failed(_)));
    }
    let sent = r.fake.ctl.requests();
    assert_eq!(sent.len(), 2, "only Hello and Instantiate: {sent:?}");
    assert!(!r.instance.is_lost());
}

#[test]
fn the_external_editor_opens_with_its_owner_and_the_embedded_one_is_unsupported() {
    let mut r = rig(FakeOptions::default());
    r.instance
        .open_external_gui(Some(NativeParent::Win32(7)))
        .unwrap();
    let opened = r
        .fake
        .ctl
        .requests()
        .into_iter()
        .find_map(|q| match q {
            ToChild::OpenGui { owner, scale, .. } => Some((owner, scale.to_bits())),
            _ => None,
        })
        .expect("OpenGui");
    assert_eq!(opened, (Some(WireParent::Win32(7)), 1.0f64.to_bits()));
    let err = r
        .instance
        .open_gui(NativeParent::Win32(1), 1.0)
        .unwrap_err();
    assert!(matches!(err, BackendError::Unsupported(_)));
}

#[test]
fn a_sixteen_mebibyte_state_round_trips() {
    let state: Vec<u8> = (0..16usize << 20).map(|i| (i % 251) as u8).collect();
    let stored = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
    let stored2 = Arc::clone(&stored);
    let mut r = rig(FakeOptions::default().script(move |req, blob| match req {
        ToChild::RestoreState { id } => {
            *stored2.lock().unwrap() = blob.unwrap_or_default().to_vec();
            Some(Action::Reply(vec![(FromChild::Ok { id: *id }, None)]))
        }
        ToChild::CaptureState { id } => Some(Action::Reply(vec![(
            FromChild::State { id: *id },
            Some(stored2.lock().unwrap().clone()),
        )])),
        _ => None,
    }));
    r.instance
        .restore_state(&PluginStateBlob(state.clone()))
        .unwrap();
    assert!(r.instance.capture_state().unwrap().0 == state);
}

// ----- timeouts ---------------------------------------------------------------------------------

#[test]
fn param_text_that_is_not_answered_waits_only_the_frame_allowance_and_does_not_kill_the_child() {
    let mut timeouts = test_timeouts();
    timeouts.text = Duration::from_secs(2);
    let started = start_with(
        FakeOptions::default()
            .script(|req, _| matches!(req, ToChild::ParamText { .. }).then_some(Action::Silent)),
        timeouts,
    );
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let budget = instance.budget();
    budget.begin_frame();
    assert_eq!(instance.param_text(1, 0.5), None);
    // What the link was asked to wait: once, and the allowance of the frame, not the 2 s timeout.
    assert_eq!(budget.waits(), 1);
    assert!(budget.asked() > Duration::ZERO);
    assert!(
        budget.asked() <= atomik_plugin_host::SOFT_FRAME_BUDGET,
        "{:?}",
        budget.asked()
    );
    assert!(!instance.is_lost());
    assert!(!started.fake.ctl.was_killed());
}

#[test]
fn activate_that_is_not_answered_fails_after_the_create_timeout_and_frees_the_caller() {
    let mut timeouts = test_timeouts();
    timeouts.create = Duration::from_millis(200);
    let started = start_with(
        FakeOptions::default()
            .script(|req, _| matches!(req, ToChild::Activate { .. }).then_some(Action::Silent)),
        timeouts,
    );
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let t = now();
    let err = instance
        .activate(&cfg(48_000.0, RunMode::Realtime))
        .map(|_| ())
        .unwrap_err();
    let took = now().saturating_duration_since(t);
    assert!(
        took >= Duration::from_millis(200) && took < Duration::from_secs(3),
        "{took:?}"
    );
    assert!(err.to_string().contains("Activate"), "{err}");
    assert!(started.fake.ctl.was_killed());
    assert!(instance.is_lost());
}

#[test]
fn opening_the_editor_waits_for_the_load_timeout_and_not_the_call_timeout() {
    let mut timeouts = test_timeouts();
    timeouts.load = Duration::from_millis(300);
    timeouts.call = Duration::from_secs(30);
    let started = start_with(
        FakeOptions::default()
            .script(|req, _| matches!(req, ToChild::OpenGui { .. }).then_some(Action::Silent)),
        timeouts,
    );
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let t = now();
    let err = instance.open_external_gui(None).unwrap_err();
    let took = now().saturating_duration_since(t);
    assert!(
        took >= Duration::from_millis(300) && took < Duration::from_secs(10),
        "{took:?}"
    );
    assert!(err.to_string().contains("OpenGui"), "{err}");
    assert!(instance.is_lost());
}

fn busy_deactivate(delay: Duration) -> FakeOptions {
    FakeOptions::default().script(move |req, _| {
        matches!(req, ToChild::Deactivate { id } if *id > 0).then(|| {
            let ToChild::Deactivate { id } = req else {
                unreachable!()
            };
            Action::Delayed(delay, vec![(FromChild::Ok { id: *id }, None)])
        })
    })
}

#[test]
fn a_slow_deactivate_is_waited_for_like_an_activation_and_not_stopped_at_the_call_timeout() {
    let mut timeouts = test_timeouts();
    timeouts.call = Duration::from_millis(100);
    timeouts.create = Duration::from_secs(5);
    let started = start_with(busy_deactivate(Duration::from_millis(400)), timeouts);
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let processor = instance
        .activate(&cfg(48_000.0, RunMode::Realtime))
        .map_err(|e| e.to_string())
        .unwrap();
    instance.deactivate(processor);
    assert!(!instance.is_lost());
    assert!(!started.fake.ctl.was_killed());
}

#[test]
fn a_deactivate_that_never_answers_still_stops_the_child_at_the_create_timeout() {
    let mut timeouts = test_timeouts();
    timeouts.call = Duration::from_secs(30);
    timeouts.create = Duration::from_millis(150);
    let started = start_with(
        FakeOptions::default()
            .script(|req, _| matches!(req, ToChild::Deactivate { .. }).then_some(Action::Silent)),
        timeouts,
    );
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let processor = instance
        .activate(&cfg(48_000.0, RunMode::Realtime))
        .map_err(|e| e.to_string())
        .unwrap();
    let t = now();
    instance.deactivate(processor);
    let took = now().saturating_duration_since(t);
    assert!(
        took >= Duration::from_millis(150) && took < Duration::from_secs(3),
        "{took:?}"
    );
    assert!(instance.is_lost());
    assert!(started.fake.ctl.was_killed());
}

#[test]
fn a_begun_deactivate_returns_at_once_and_is_polled_to_the_end_without_killing_a_busy_child() {
    let mut timeouts = test_timeouts();
    timeouts.call = Duration::from_millis(100);
    timeouts.create = Duration::from_millis(100);
    timeouts.load = Duration::from_secs(5);
    let started = start_with(busy_deactivate(Duration::from_millis(500)), timeouts);
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let processor = instance
        .activate(&cfg(48_000.0, RunMode::Realtime))
        .map_err(|e| e.to_string())
        .unwrap();
    let t = now();
    assert!(!instance.begin_deactivate(processor), "not done yet");
    assert!(now().saturating_duration_since(t) < Duration::from_millis(100));
    // Well past the call and create timeouts: the child is busy, not hung.
    let mut polls = 0;
    while !instance.poll_deactivate() {
        polls += 1;
        std::thread::sleep(Duration::from_millis(5));
        assert!(polls < 2000, "never done");
    }
    assert!(polls > 10, "it did wait: {polls}");
    assert!(!instance.is_lost());
    assert!(!started.fake.ctl.was_killed());
    // The instance is usable again: it activates once more.
    instance
        .activate(&cfg(48_000.0, RunMode::Realtime))
        .map_err(|e| e.to_string())
        .unwrap();
}

#[test]
fn a_bounce_waits_for_a_deactivate_even_when_the_plugin_is_told_realtime() {
    let mut timeouts = test_timeouts();
    timeouts.bounce = true;
    timeouts.create = Duration::from_secs(5);
    let started = start_with(busy_deactivate(Duration::from_millis(200)), timeouts);
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let processor = instance
        .activate(&cfg(48_000.0, RunMode::Realtime))
        .map_err(|e| e.to_string())
        .unwrap();
    let t = now();
    assert!(
        instance.begin_deactivate(processor),
        "a bounce is done when the call returns"
    );
    assert!(now().saturating_duration_since(t) >= Duration::from_millis(150));
    assert!(!instance.is_lost());
}

#[test]
fn a_begun_deactivate_of_a_child_that_dies_ends_the_wait() {
    let started = start_with(
        FakeOptions::default().script(|req, _| {
            matches!(req, ToChild::Deactivate { .. })
                .then(|| Action::Exit("the plugin process exited with code 1 (0x1)".to_string()))
        }),
        test_timeouts(),
    );
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let processor = instance
        .activate(&cfg(48_000.0, RunMode::Realtime))
        .map_err(|e| e.to_string())
        .unwrap();
    assert!(!instance.begin_deactivate(processor));
    let mut polls = 0;
    while !instance.poll_deactivate() {
        polls += 1;
        std::thread::sleep(Duration::from_millis(5));
        assert!(polls < 1000, "never done");
    }
    assert!(instance.is_lost());
}

#[test]
fn the_block_file_is_unlinked_once_the_child_has_greeted_and_before_any_activate() {
    let before = crate::instance::UNLINKS.with(std::cell::Cell::get);
    let mut r = rig(FakeOptions::default());
    assert_eq!(
        crate::instance::UNLINKS.with(std::cell::Cell::get),
        before + 1
    );
    let requests = r.fake.ctl.requests();
    assert!(matches!(requests[0], ToChild::Hello { .. }), "{requests:?}");
    #[cfg(unix)]
    assert!(!crate::fake::LAST_BLOCK.with(|p| p.borrow().exists()));
    // The mapping stays valid: the exchange still works.
    let mut p = r.instance.activate(&cfg(100.0, RunMode::Realtime)).unwrap();
    let mut b = super::processor::Bufs::new();
    assert_eq!(
        atomik_plugin_host::PluginProcessor::process(&mut *p, &mut b.io()),
        atomik_plugin_host::ProcessStatus::Continue
    );
}

#[test]
fn presets_are_listed_and_loaded_through_the_child() {
    let mut r = rig(FakeOptions::default());
    let presets = r.instance.list_presets();
    assert_eq!(presets.len(), 2);
    assert_eq!(presets[0].name, "Init");
    assert_eq!(presets[0].group, "Factory");
    assert_eq!(presets[1].id, "b");
    r.instance.load_preset("b").unwrap();
    assert_eq!(r.fake.ctl.restored(), vec![b"preset:b".to_vec()]);
}

#[test]
fn param_values_are_read_through_the_child() {
    let mut r = rig(FakeOptions::default());
    assert_eq!(r.instance.read_params(), vec![(1, 0.5), (2, 2.0)]);
}

#[test]
fn a_preset_the_child_refuses_keeps_its_error() {
    let mut r = rig(FakeOptions::default().script(|req, _| match req {
        ToChild::LoadPreset { id, .. } => Some(Action::Reply(vec![(
            FromChild::Err {
                id: *id,
                kind: WireErrorKind::Failed,
                text: "no such preset".into(),
            },
            None,
        )])),
        _ => None,
    }));
    let e = r.instance.load_preset("zzz").unwrap_err();
    assert!(e.to_string().contains("no such preset"), "{e}");
    assert!(!r.instance.is_lost());
}

#[test]
fn a_capture_begun_ahead_is_collected_by_capture_state() {
    let mut r = rig(FakeOptions::default());
    r.instance.begin_capture_state();
    let blob = r.instance.capture_state().unwrap();
    assert_eq!(blob, PluginStateBlob(b"fake state".to_vec()));
    // One request went out, not two.
    let asked = r
        .fake
        .ctl
        .requests()
        .iter()
        .filter(|q| matches!(q, ToChild::CaptureState { .. }))
        .count();
    assert_eq!(asked, 1);
    // The next capture is an ordinary call again.
    assert!(r.instance.capture_state().is_ok());
}

#[test]
fn another_call_abandons_a_capture_begun_ahead() {
    let mut r = rig(FakeOptions::default());
    r.instance.begin_capture_state();
    assert_eq!(
        r.instance.param_text(1, 0.25).as_deref(),
        Some("0.25 units")
    );
    // The abandoned answer is dropped and the capture asks again.
    assert!(r.instance.capture_state().is_ok());
    assert!(!r.instance.is_lost());
}

#[test]
fn a_capture_begun_ahead_on_a_lost_child_fails_when_collected() {
    let mut r = rig(FakeOptions::default());
    r.fake
        .ctl
        .exit("the plugin process exited with code 9 (0x9)");
    eventually("the instance to be lost", || r.instance.is_lost());
    r.instance.begin_capture_state();
    assert!(r.instance.capture_state().is_err());
}

/// Begins an instance over a fake child and polls it to the end.
fn begun(
    options: FakeOptions,
) -> (
    Result<Box<dyn PluginInstance>, BackendError>,
    crate::fake::Fake,
) {
    use crate::fake::{fake_transport, make_ports};
    use crate::link::LiveGuard;
    use atomik_plugin_host::PendingInstance;
    let (_device, manager) = atomik_plugin_host::plugin_channel(atomik_plugin_host::InstanceId(1));
    let live = Arc::new(AtomicUsize::new(0));
    let (transport, port, fake) = fake_transport(options, make_ports());
    let mut pending = RemoteInstance::begin(
        transport,
        port,
        test_timeouts(),
        manager.messenger(),
        LiveGuard::new(&live),
        atomik_plugin_host::SoftBudget::default(),
    )
    .map_err(|e| e.to_string())
    .expect("the threads start");
    let mut done = None;
    eventually("the instance to start", || {
        done = pending.poll();
        done.is_some()
    });
    (done.expect("an answer"), fake)
}

#[test]
fn a_begun_instance_becomes_ready_without_the_caller_waiting() {
    let (result, fake) = begun(FakeOptions::default());
    let instance = result.map_err(|e| e.to_string()).expect("ready");
    assert_eq!(instance.layout().name, "Fake Gain");
    assert_eq!(instance.latency_frames(), 7);
    let requests = fake.ctl.requests();
    assert!(matches!(requests[0], ToChild::Hello { .. }), "{requests:?}");
    assert!(matches!(requests[1], ToChild::Instantiate { .. }));
}

#[test]
fn a_begun_instance_whose_child_speaks_another_protocol_fails_and_the_child_is_stopped() {
    let (result, fake) = begun(FakeOptions {
        protocol: 99,
        ..FakeOptions::default()
    });
    let err = result.map(|_| ()).unwrap_err().to_string();
    assert!(err.contains("protocol 99"), "{err}");
    assert!(fake.ctl.was_killed());
}

/// The stall records the plugin has posted so far: (call, outcome).
fn stalls(m: &ManagerEnd) -> Vec<(String, u64, atomik_plugin_host::StallOutcome)> {
    let mut out = Vec::new();
    while let Some(msg) = m.try_recv() {
        if let PluginMessage::Stall { call, ms, outcome } = msg {
            out.push((call, ms, outcome));
        }
    }
    out
}

fn slow_read_params(delay: Duration) -> FakeOptions {
    FakeOptions::default().script(move |req, _| match req {
        ToChild::ReadParams { id } => Some(Action::Delayed(
            delay,
            vec![(
                FromChild::ParamValues {
                    id: *id,
                    values: vec![(1, 0.5)],
                },
                None,
            )],
        )),
        _ => None,
    })
}

#[test]
fn a_call_answered_after_the_threshold_leaves_exactly_one_stall_record() {
    let mut r = rig_noting_stalls(slow_read_params(Duration::from_millis(150)));
    let _ = stalls(&r.manager);
    assert_eq!(r.instance.read_params(), vec![(1, 0.5)]);
    let got = stalls(&r.manager);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, "ReadParams");
    assert!(got[0].1 >= 100, "{got:?}");
    assert_eq!(got[0].2, atomik_plugin_host::StallOutcome::Answered);
}

#[test]
fn a_fast_call_leaves_no_stall_record() {
    // A threshold far above a call of the fake and far below a slow plugin: the calls are fast
    // whatever the machine, and the process start (the Hello) is not a call under test.
    let mut timeouts = test_timeouts();
    timeouts.stall = crate::fake::STALL_NEVER_FAST;
    let mut r = rig_with(FakeOptions::default(), timeouts);
    let _ = stalls(&r.manager);
    let _ = r.instance.read_params();
    let _ = r.instance.list_presets();
    assert!(stalls(&r.manager).is_empty());
}

#[test]
fn a_call_that_times_out_is_recorded_with_that_outcome() {
    let mut timeouts = test_timeouts();
    timeouts.stall = crate::fake::STALL_TEST;
    timeouts.create = Duration::from_millis(120);
    let started = start_with(
        FakeOptions::default()
            .script(|req, _| matches!(req, ToChild::ReadParams { .. }).then_some(Action::Silent)),
        timeouts,
    );
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let _ = stalls(&started.manager);
    assert!(instance.read_params().is_empty());
    let got = stalls(&started.manager);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, "ReadParams");
    assert_eq!(got[0].2, atomik_plugin_host::StallOutcome::TimedOut);
}

#[test]
fn a_cosmetic_request_never_holds_the_main_thread_long_enough_to_be_a_stall() {
    let mut timeouts = test_timeouts();
    timeouts.stall = crate::fake::STALL_TEST;
    timeouts.text = Duration::from_millis(500);
    let started = start_with(
        FakeOptions::default().script(|req, _| {
            matches!(
                req,
                ToChild::ParamText { .. } | ToChild::ResizeGui { .. } | ToChild::DefaultPins { .. }
            )
            .then_some(Action::Silent)
        }),
        timeouts,
    );
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let budget = instance.budget();
    let _ = stalls(&started.manager);
    for n in 0..5 {
        budget.begin_frame();
        assert_eq!(instance.param_text(1, f64::from(n)), None);
        let _ = instance.request_resize_gui(300 + n, 200);
        let _ = instance.default_pins();
    }
    let got = stalls(&started.manager);
    assert!(
        got.iter().all(|(call, _, _)| !matches!(
            call.as_str(),
            "ParamText" | "ResizeGui" | "DefaultPins"
        )),
        "{got:?}"
    );
}

#[test]
fn closing_the_editor_is_one_bounded_wait_and_is_recorded() {
    let mut timeouts = test_timeouts();
    timeouts.stall = crate::fake::STALL_TEST;
    timeouts.text = Duration::from_millis(120);
    let started = start_with(
        FakeOptions::default()
            .script(|req, _| matches!(req, ToChild::CloseGui { .. }).then_some(Action::Silent)),
        timeouts,
    );
    let mut instance = started.instance.map_err(|e| e.to_string()).unwrap();
    let _ = stalls(&started.manager);
    instance.close_gui();
    let got = stalls(&started.manager);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, "CloseGui");
    assert_eq!(got[0].2, atomik_plugin_host::StallOutcome::TimedOut);
    let asked = started
        .fake
        .ctl
        .requests()
        .iter()
        .filter(|q| matches!(q, ToChild::CloseGui { .. }))
        .count();
    assert_eq!(asked, 1, "one request, one wait");
}

// ----- a state larger than one frame travels in chunks, both ways ----------------------------------

#[test]
fn a_state_one_byte_over_a_frame_is_captured_and_restored_in_chunks_and_the_link_goes_on() {
    use crate::fake::Control;
    let len = atomik_plugin_ipc::MAX_FRAME_BYTES + 1;
    let mut r = rig(FakeOptions::default());
    r.fake.ctl.set_state_bytes(len);
    let blob = r.instance.capture_state().unwrap();
    assert_eq!(blob.0.len(), len);
    assert!(
        blob.0 == Control::pattern(len),
        "the chunks came together as sent"
    );
    // And back: the fake puts the chunks together and sees the state whole, once.
    r.instance.restore_state(&blob).unwrap();
    let restored = r.fake.ctl.restored();
    assert_eq!(restored.len(), 1);
    assert!(restored[0] == blob.0, "the restore arrived whole");
    // The link is fine: a request after it is answered.
    assert_eq!(r.instance.default_pins(), vec![1, 2]);
    assert!(!r.instance.is_lost());
}

#[test]
fn a_state_of_exactly_one_frame_and_an_empty_one_travel_whole() {
    use crate::fake::Control;
    let mut r = rig(FakeOptions::default());
    r.fake
        .ctl
        .set_state_bytes(atomik_plugin_ipc::MAX_FRAME_BYTES);
    let blob = r.instance.capture_state().unwrap();
    assert_eq!(blob.0.len(), atomik_plugin_ipc::MAX_FRAME_BYTES);
    assert!(blob.0 == Control::pattern(blob.0.len()));
    r.instance
        .restore_state(&PluginStateBlob(Vec::new()))
        .unwrap();
    assert_eq!(r.fake.ctl.restored(), vec![Vec::<u8>::new()]);
}
