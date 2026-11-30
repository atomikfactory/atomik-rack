//! Detached instances of the manager (instances that are in no device) over the `NullBackend`:
//! polled creation, the owner's processor, activation and deactivation, events, loss, leaving
//! through the same list as a device's instance, and the exit wait of the manager's drop.
// Justification: exact copies of known samples.
#![allow(clippy::float_cmp)]

mod support;

use atomik_core::{BATCH, Batch};
use atomik_device_sdk::{PluginFormat, PluginRef, RunMode};
use atomik_plugin_host::{
    AraBinding, AraDocumentId, AraRoles, AraSelection, DetachedHandle, EventList, InstanceId,
    InstantiateOptions, InstantiateRequest, LogLevel, ManagerError, ManagerEvent, NullBackend,
    NullBehavior, NullPlugin, NullStats, ParamPhase, PluginIo, PluginManager, PluginMessage,
    PluginProcessor, PluginTransport, ProcessStatus, mark_main_thread,
};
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

fn request(id: &str, mode: RunMode) -> InstantiateRequest {
    InstantiateRequest {
        plugin: PluginRef {
            format: PluginFormat::Clap,
            id: id.to_string(),
        },
        state: None,
        sample_rate: SR,
        mode,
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

fn detached(m: &mut PluginManager) -> DetachedHandle {
    m.instantiate_detached(
        &request("null.fx", RunMode::Offline),
        InstantiateOptions::default(),
    )
    .expect("a detached instance")
}

/// One block of constant input through a processor; the first output sample.
fn block(p: &mut dyn PluginProcessor, level: f32) -> f32 {
    let input: [Batch; 2] = [[level; BATCH]; 2];
    let mut out: [Batch; 2] = [[0.0; BATCH]; 2];
    let mut events_out = EventList::with_capacity(4);
    let mut io = PluginIo {
        frames: BATCH,
        main_in: &input,
        main_in_silent: false,
        sidechain: &[],
        sidechain_silent: true,
        main_out: &mut out,
        aux_out: &mut [],
        events_in: &[],
        events_out: &mut events_out,
        transport: PluginTransport::default(),
        dropped: 0,
    };
    assert!(matches!(
        p.process(&mut io),
        ProcessStatus::Continue | ProcessStatus::ContinueIfNotQuiet | ProcessStatus::Tail
    ));
    out[0][0]
}

#[test]
fn a_detached_instance_is_created_inactive_listed_and_driven_by_its_owner() {
    let (mut m, stats) = manager();
    let h = detached(&mut m);
    assert_eq!(stats.created(), 1);
    assert_eq!(stats.activated(), 0, "created inactive");
    assert!(m.contains(h.id) && m.is_detached(h.id));
    assert_eq!(m.instance_count(), 1);
    assert_eq!(h.layout, fx_layout());
    let mut p = m.activate_detached(h.id, RunMode::Offline).unwrap();
    assert_eq!(p.instance(), h.id);
    assert!(p.start_processing());
    assert_eq!(block(&mut p, 0.5), 0.25, "the plugin's own processor ran");
    p.stop_processing();
    assert!(
        matches!(
            m.activate_detached(h.id, RunMode::Offline),
            Err(ManagerError::InUse(_))
        ),
        "an active instance is not activated twice"
    );
    m.deactivate_detached(h.id, p).unwrap();
    assert_eq!(stats.deactivated(), 1);
    assert!(m.contains(h.id), "it stays and can be activated again");
    let mut again = m.activate_detached(h.id, RunMode::Offline).unwrap();
    assert!(again.start_processing());
    assert_eq!(block(&mut again, 1.0), 0.5);
    again.stop_processing();
    m.deactivate_detached(h.id, again).unwrap();
    assert_eq!(stats.activated(), 2);
}

#[test]
fn a_device_instance_is_not_a_detached_one_and_the_other_way_round() {
    let (mut m, _) = manager();
    let device = m
        .instantiate(&request("null.fx2", RunMode::Realtime))
        .unwrap();
    assert!(!m.is_detached(device.id));
    assert!(matches!(
        m.activate_detached(device.id, RunMode::Offline),
        Err(ManagerError::UnknownInstance(_))
    ));
    assert!(matches!(
        m.destroy_detached(device.id),
        Err(ManagerError::UnknownInstance(_))
    ));
    let h = detached(&mut m);
    assert!(
        matches!(m.remove(h.id), Err(ManagerError::InUse(_))),
        "a detached instance is not parked like a device's"
    );
    assert_eq!(m.instance_count(), 2);
}

#[test]
fn creation_is_polled_like_a_devices_and_can_be_abandoned() {
    let (mut m, stats) = manager();
    stats.set_background_create(Some(3));
    let ticket = m
        .begin_create_detached(
            &request("null.fx", RunMode::Offline),
            InstantiateOptions::default(),
        )
        .unwrap();
    let mut polls = 0;
    let h = loop {
        if let Some(done) = m.poll_create_detached(ticket) {
            break done.expect("the instance");
        }
        polls += 1;
        assert!(polls < 100, "the creation never finished");
        m.poll();
    };
    assert!(polls >= 1, "the plugin was starting in the background");
    assert!(m.is_detached(h.id) && m.contains(h.id));
    assert!(
        m.poll_create_detached(ticket).is_none(),
        "the answer spent the ticket"
    );

    // An abandoned creation ends what it started, across polls.
    stats.set_background_create(Some(50));
    stats.set_shutdown_delay(2);
    let before = stats.destroyed();
    let ticket = m
        .begin_create_detached(
            &request("null.fx2", RunMode::Offline),
            InstantiateOptions::default(),
        )
        .unwrap();
    m.cancel_create_detached(ticket);
    for _ in 0..20 {
        m.poll();
    }
    assert_eq!(m.leaving_count(), 0, "it ended");
    assert!(
        stats.destroyed() > before,
        "the abandoned plugin was destroyed"
    );
    assert!(m.poll_create_detached(ticket).is_none());
}

#[test]
fn a_binding_the_backend_refuses_lists_nothing() {
    let (mut m, stats) = manager();
    let options = InstantiateOptions {
        ara: Some(AraBinding {
            document: AraDocumentId(1),
            known: AraRoles::ALL,
            assigned: AraRoles::PLAYBACK,
        }),
    };
    let err = m
        .instantiate_detached(&request("null.fx", RunMode::Offline), options)
        .unwrap_err();
    assert!(matches!(err, ManagerError::Backend(_)), "{err:?}");
    assert_eq!(m.instance_count(), 0);
    assert_eq!(stats.created(), 0);
    assert!(
        m.begin_create_detached(&request("null.fx", RunMode::Offline), options)
            .is_err(),
        "a creation that is refused is refused at once"
    );
}

#[test]
fn the_events_of_a_detached_instance_come_out_of_the_polls_with_its_id() {
    let (mut m, _) = manager();
    let h = detached(&mut m);
    let messenger = m.slot(h.id).unwrap().messenger();
    messenger.post(PluginMessage::ParamEdit {
        id: 3,
        value: 0.5,
        phase: ParamPhase::Change,
    });
    messenger.post(PluginMessage::StateDirty);
    messenger.post(PluginMessage::ProcessExited {
        reason: "exited with code 3".to_string(),
    });
    let events = m.poll();
    assert!(events.contains(&ManagerEvent::ParamEdit {
        instance: h.id,
        param: 3,
        value: 0.5,
        phase: ParamPhase::Change,
    }));
    assert!(events.contains(&ManagerEvent::StateDirty(h.id)));
    assert!(events.contains(&ManagerEvent::Crashed {
        instance: h.id,
        reason: "exited with code 3".to_string()
    }));
}

#[test]
fn a_request_to_restart_is_reported_and_not_honoured_for_a_detached_instance() {
    let (mut m, stats) = manager();
    let h = detached(&mut m);
    let mut p = m.activate_detached(h.id, RunMode::Offline).unwrap();
    assert!(p.start_processing());
    let messenger = m.slot(h.id).unwrap().messenger();
    messenger.post(PluginMessage::LatencyChanged);
    messenger.post(PluginMessage::RequestRestart);
    let events = m.poll();
    assert!(
        events.iter().any(|e| matches!(
            e,
            ManagerEvent::Log { instance, level: LogLevel::Warning, .. } if *instance == h.id
        )),
        "{events:?}"
    );
    assert!(
        !m.slot(h.id).unwrap().stop_requested(),
        "no restart began: the owner holds the processor"
    );
    assert_eq!(block(&mut p, 0.5), 0.25, "and the processor went on");
    assert_eq!(stats.activated(), 1);
    p.stop_processing();
    m.deactivate_detached(h.id, p).unwrap();
}

#[test]
fn a_lost_detached_instance_is_reported_and_every_call_on_it_fails() {
    let (mut m, stats) = manager();
    let h = detached(&mut m);
    assert!(!m.is_lost(h.id));
    stats.set_lost(true);
    assert!(m.is_lost(h.id));
    assert!(m.activate_detached(h.id, RunMode::Offline).is_err());
    assert!(m.ara_set_playback_regions(h.id, &[]).is_err());
    assert!(m.ara_set_editor_scope(h.id, &[]).is_err());
    assert!(m.ara_select(h.id, &AraSelection::default()).is_err());
    // Its slot reports the end of its process like any other instance's.
    let messenger = m.slot(h.id).unwrap().messenger();
    messenger.post(PluginMessage::ProcessExited {
        reason: "gone".to_string(),
    });
    assert!(m.poll().contains(&ManagerEvent::Crashed {
        instance: h.id,
        reason: "gone".to_string()
    }));
}

#[test]
fn not_responding_is_reported_for_a_detached_instance_and_clears() {
    let (mut m, stats) = manager();
    let h = detached(&mut m);
    stats.set_not_responding(true);
    let events = m.poll();
    assert!(
        events.iter().any(
            |e| matches!(e, ManagerEvent::NotResponding { instance, .. } if *instance == h.id)
        ),
        "{events:?}"
    );
    stats.set_not_responding(false);
    assert!(m.poll().contains(&ManagerEvent::Responding(h.id)));
}

#[test]
fn dropping_the_processor_ends_the_instance_through_the_leaving_list() {
    let (mut m, stats) = manager();
    stats.set_shutdown_delay(4);
    let h = detached(&mut m);
    let p = m.activate_detached(h.id, RunMode::Offline).unwrap();
    drop(p);
    let events = m.poll();
    assert!(
        events.contains(&ManagerEvent::Destroyed(h.id)),
        "{events:?}"
    );
    assert!(!m.contains(h.id));
    assert_eq!(m.leaving_count(), 1, "the process is still ending");
    let mut polls = 0;
    while m.leaving_count() > 0 {
        polls += 1;
        assert!(polls < 100, "the instance never finished leaving");
        m.poll();
    }
    assert_eq!(stats.destroyed(), 1);
}

#[test]
fn an_inactive_detached_instance_is_destroyed_by_its_owner_and_an_active_one_is_not() {
    let (mut m, stats) = manager();
    stats.set_shutdown_delay(2);
    let h = detached(&mut m);
    let p = m.activate_detached(h.id, RunMode::Offline).unwrap();
    assert!(matches!(
        m.destroy_detached(h.id),
        Err(ManagerError::InUse(_))
    ));
    m.deactivate_detached(h.id, p).unwrap();
    m.destroy_detached(h.id).unwrap();
    assert!(!m.contains(h.id));
    assert!(m.poll().contains(&ManagerEvent::Destroyed(h.id)));
    while m.leaving_count() > 0 {
        m.poll();
    }
    assert_eq!(stats.destroyed(), 1);
    assert!(matches!(
        m.destroy_detached(h.id),
        Err(ManagerError::UnknownInstance(_))
    ));
}

#[test]
fn the_exit_wait_covers_detached_instances() {
    let (mut m, stats) = manager();
    stats.set_shutdown_delay(3);
    let a = detached(&mut m);
    let _inactive = a;
    let b = detached(&mut m);
    let p = m.activate_detached(b.id, RunMode::Offline).unwrap();
    // The manager goes with one instance inactive and one active: both are ended, and the
    // drop waits for them.
    drop(m);
    drop(p);
    assert_eq!(
        stats.destroyed(),
        2,
        "every detached instance was destroyed"
    );
    let _ = InstanceId(0);
}

#[test]
fn the_editor_calls_reach_the_instance_while_it_runs_and_an_unbound_one_refuses() {
    let (mut m, _stats) = manager();
    let h = detached(&mut m);
    let mut p = m.activate_detached(h.id, RunMode::Offline).unwrap();
    // An editor renderer's scope and an editor view's selection are not like a playback
    // renderer's regions: the active instance is asked, and a plugin that is not bound to an
    // ARA document answers that itself, not that the instance is in use.
    for result in [
        m.ara_set_editor_scope(h.id, &[]),
        m.ara_select(h.id, &AraSelection::default()),
    ] {
        match result {
            Err(ManagerError::Backend(e)) => {
                assert!(
                    e.to_string().contains("not bound to an ARA document"),
                    "{e}"
                )
            }
            other => panic!("expected the plugin's refusal, got {other:?}"),
        }
    }
    assert!(matches!(
        m.ara_set_playback_regions(h.id, &[]),
        Err(ManagerError::InUse(_))
    ));
    p.stop_processing();
    m.deactivate_detached(h.id, p).unwrap();
    // An unknown instance is refused as well.
    assert!(
        m.ara_select(InstanceId(u64::MAX), &AraSelection::default())
            .is_err()
    );
}
