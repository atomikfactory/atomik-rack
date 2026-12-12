//! `AppCore` console sync: solo silence, compensation, meters, latency
//! epochs and PDC readouts, with the recording sink and the full device registry (automatic
//! channels on).

use super::*;
use crate::sink::{RecordingSink, SinkCall};
use atomik_engine::MeterReading;
use atomik_model::console::{SOLO_SILENCE_PARAM, VCA_DB_PARAM, VCA_MUTE_PARAM, VCA_SOLO_PARAM};
use atomik_model::{Cable, Command, ConsoleCommand, DeviceKey};

const SYNTH: &str = "atomik.poly-synth";

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_string())
}

fn add_synth(c: &mut AppCore<RecordingSink>, k: &str) {
    c.apply_command(Command::AddDevice {
        index: usize::MAX,
        type_id: SYNTH.into(),
        key: Some(key(k)),
    })
    .expect("instrument added");
}

/// Two synths `a` and `b`, each with its automatic channel, and the master.
fn two_channels() -> AppCore<RecordingSink> {
    let mut c = AppCore::new(RecordingSink::new());
    add_synth(&mut c, "a");
    add_synth(&mut c, "b");
    c.sink_mut().take();
    c
}

fn channel_of(c: &AppCore<RecordingSink>, source: &str) -> DeviceKey {
    c.doc()
        .console
        .channel_of(&key(source))
        .expect("automatic channel")
        .channel
        .clone()
}

fn master(c: &AppCore<RecordingSink>) -> DeviceKey {
    c.doc().console.master.clone().expect("master")
}

fn pid(c: &AppCore<RecordingSink>, type_id: &str, param: &str) -> ParamId {
    c.registry()
        .get(type_id)
        .unwrap()
        .descriptor
        .param_by_key(param)
        .unwrap()
        .id
}

fn endpoint_of(c: &AppCore<RecordingSink>, device: &str, socket: &str) -> Endpoint {
    let socket = SocketRef {
        device: key(device),
        socket: socket.to_string(),
    };
    c.endpoint(c.topology(), &socket).unwrap()
}

fn endpoint(c: &AppCore<RecordingSink>, device: &DeviceKey, socket: &str) -> Endpoint {
    let id = c.device_id(device).unwrap();
    Endpoint {
        device: id,
        socket: c
            .topology()
            .descriptor(id)
            .unwrap()
            .socket_by_key(socket)
            .unwrap()
            .id,
    }
}

fn silence_calls(c: &AppCore<RecordingSink>, calls: &[SinkCall]) -> Vec<(DeviceInstanceId, f32)> {
    let p = pid(c, CHANNEL_TYPE, SOLO_SILENCE_PARAM);
    calls
        .iter()
        .filter_map(|call| match call {
            SinkCall::Param { id, param, plain } if *param == p => Some((*id, *plain)),
            _ => None,
        })
        .collect()
}

fn set_param(c: &mut AppCore<RecordingSink>, device: &DeviceKey, param: &str, value: f32) {
    c.apply_command(Command::SetParam {
        key: device.clone(),
        param: param.into(),
        value,
        merge: None,
    })
    .expect("param set");
}

#[test]
fn every_routing_meters_the_channel_and_master_outputs() {
    let c = two_channels();
    // The Audio I/O sockets are metered too: the host inputs at the
    // interface and, for the outputs, the sources of the cables that end there (the master's
    // `main`, already metered for the strip). Nothing else is.
    let interface = |c: &AppCore<RecordingSink>| -> Vec<Endpoint> {
        (1..=c.doc().input_channels)
            .map(|k| endpoint_of(c, "interface", &format!("in_{k}")))
            .collect()
    };
    let meters: Vec<Endpoint> = c
        .topology()
        .meters()
        .filter(|e| !interface(&c).contains(e))
        .collect();
    let mut want = Vec::new();
    for ch in [channel_of(&c, "a"), channel_of(&c, "b")] {
        for s in ["out_l", "out_r", "gr_cv_out"] {
            want.push(endpoint(&c, &ch, s));
        }
    }
    for s in ["main_l", "main_r", "gr_cv_out"] {
        want.push(endpoint(&c, &master(&c), s));
    }
    want.sort();
    assert_eq!(meters, want);
}

#[test]
fn soloing_a_channel_silences_the_others_through_the_engine_only() {
    let mut c = two_channels();
    let (a, b) = (channel_of(&c, "a"), channel_of(&c, "b"));
    set_param(&mut c, &a, "solo", 1.0);
    let calls = c.sink_mut().take();
    let (ia, ib) = (c.device_id(&a).unwrap(), c.device_id(&b).unwrap());
    assert_eq!(silence_calls(&c, &calls), vec![(ia, 0.0), (ib, 1.0)]);
    // Never stored in the document (not saved, not undoable).
    assert!(
        c.doc()
            .devices
            .iter()
            .all(|d| !d.params.contains_key(SOLO_SILENCE_PARAM))
    );
    // Undo un-solos: everybody plays again.
    assert!(c.undo());
    let calls = c.sink_mut().take();
    assert_eq!(silence_calls(&c, &calls), vec![(ia, 0.0), (ib, 0.0)]);
}

#[test]
fn a_rebuilt_engine_gets_the_solo_silence_after_the_routing() {
    let mut c = two_channels();
    let a = channel_of(&c, "a");
    set_param(&mut c, &a, "solo", 1.0);
    c.sink_mut().take();
    c.rebuild_engine();
    let calls = c.sink_mut().take();
    let b = c.device_id(&channel_of(&c, "b")).unwrap();
    let routing = calls
        .iter()
        .position(|x| matches!(x, SinkCall::Routing(_)))
        .unwrap();
    let silence = calls
        .iter()
        .position(|x| matches!(x, SinkCall::Param { id, plain, .. } if *id == b && *plain > 0.5))
        .expect("b silenced after the rebuild");
    assert!(routing < silence, "{calls:?}");
}

#[test]
fn compensation_off_recompiles_the_routing_without_compensation() {
    let mut c = two_channels();
    assert!(c.topology().compensation());
    c.apply_command(Command::Console(ConsoleCommand::SetCompensation(false)))
        .unwrap();
    let calls = c.sink_mut().take();
    assert!(
        calls.iter().any(|x| matches!(x, SinkCall::Routing(_))),
        "{calls:?}"
    );
    assert!(!c.topology().compensation());
    assert!(!c.sink().pdc.as_ref().unwrap().active);
    // A solo change alone does not recompile.
    let a = channel_of(&c, "a");
    set_param(&mut c, &a, "solo", 1.0);
    let calls = c.sink_mut().take();
    assert!(
        !calls.iter().any(|x| matches!(x, SinkCall::Routing(_))),
        "{calls:?}"
    );
}

#[test]
fn a_latency_epoch_change_refills_latencies_and_resubmits_the_routing() {
    let mut c = two_channels();
    c.frame();
    assert!(
        !c.sink_mut()
            .take()
            .iter()
            .any(|x| matches!(x, SinkCall::Routing(_))),
        "no change, no routing"
    );
    let a = c.device_id(&channel_of(&c, "a")).unwrap();
    c.sink_mut().latencies.insert(a, 480);
    c.sink_mut().epoch += 1;
    c.frame();
    let calls = c.sink_mut().take();
    assert_eq!(
        calls
            .iter()
            .filter(|x| matches!(x, SinkCall::Routing(_)))
            .count(),
        1,
        "{calls:?}"
    );
    assert_eq!(c.topology().latency(a), Some(480));
    c.frame();
    assert!(
        !c.sink_mut()
            .take()
            .iter()
            .any(|x| matches!(x, SinkCall::Routing(_))),
        "the epoch was seen: no second routing"
    );
}

#[test]
fn latency_readouts_are_each_channels_output_latency() {
    let mut c = two_channels();
    let (ka, kb) = (channel_of(&c, "a"), channel_of(&c, "b"));
    let a = c.device_id(&ka).unwrap();
    c.sink_mut().latencies.insert(a, 480);
    c.sink_mut().epoch += 1;
    c.frame();
    assert_eq!(c.latency_readouts(), &[(ka, 480), (kb, 0)][..]);
    assert!(!c.pdc_limit_exceeded());
    assert_eq!(c.pdc_alert(), None);
    // The whole mix is at least as late as its slowest strip: the console shows that total.
    assert!(
        c.console().total_latency() >= 480,
        "{}",
        c.console().total_latency()
    );
}

#[test]
fn a_delay_over_ten_seconds_disables_compensation_with_an_alert() {
    let mut c = two_channels();
    let a = c.device_id(&channel_of(&c, "a")).unwrap();
    c.sink_mut().latencies.insert(a, 10 * 48_000 + 1);
    c.sink_mut().epoch += 1;
    c.frame();
    assert!(c.pdc_limit_exceeded());
    let alert = c.pdc_alert().expect("alert");
    assert!(alert.contains("10 s"), "{alert}");
    c.sink_mut().latencies.insert(a, 0);
    c.sink_mut().epoch += 1;
    c.frame();
    assert_eq!(c.pdc_alert(), None);
}

#[test]
fn a_cable_that_arrives_early_gets_a_warning_dot_and_the_dot_goes_when_aligned() {
    let mut c = two_channels();
    c.apply_command(Command::AddDevice {
        index: usize::MAX,
        type_id: "atomik.compressor".into(),
        key: Some(key("comp")),
    })
    .unwrap();
    let cable = |from: &str, out: &str, to: &str, input: &str| Cable {
        from: SocketRef {
            device: key(from),
            socket: out.into(),
        },
        to: SocketRef {
            device: key(to),
            socket: input.into(),
        },
    };
    let early = cable("a", "out_l", "comp", "in_l");
    let key_cable = cable("b", "out_l", "comp", "sc_in_l");
    c.apply_command(Command::Connect(early.clone())).unwrap();
    c.apply_command(Command::Connect(key_cable.clone()))
        .unwrap();
    // The key comes from a latent source: the main cable reaches the compressor 480 frames early.
    let b = c.device_id(&key("b")).unwrap();
    c.sink_mut().latencies.insert(b, 480);
    c.sink_mut().epoch += 1;
    c.frame();
    assert!(!c.doc().console.align_returns);
    assert_eq!(c.view().early_cable(&early).map(|e| e.0), Some(480));
    assert_eq!(
        c.view().early_cable(&key_cable),
        None,
        "the slowest cable is on time"
    );
    // Switched on, every cable lands with the slowest one: no dot.
    c.apply_command(Command::Console(ConsoleCommand::SetAlignReturns(true)))
        .unwrap();
    c.frame();
    assert_eq!(c.view().early_cable(&early), None);
}

#[test]
fn meters_read_peak_rms_and_gain_reduction_per_strip() {
    let mut c = two_channels();
    let ka = channel_of(&c, "a");
    let m = master(&c);
    let reading = |peak, rms| MeterReading { peak, rms };
    let (l, r, gr) = (
        endpoint(&c, &ka, "out_l"),
        endpoint(&c, &ka, "out_r"),
        endpoint(&c, &ka, "gr_cv_out"),
    );
    let ml = endpoint(&c, &m, "main_l");
    let sink = c.sink_mut();
    sink.meters.insert(l, reading(0.5, 0.25));
    sink.meters.insert(r, reading(0.4, 0.2));
    sink.meters.insert(gr, reading(0.75, 0.5));
    sink.meters.insert(ml, reading(0.9, 0.3));
    let got = c.console_meter_readings();
    let find = |k: &DeviceKey| got.iter().find(|(key, _)| key == k).unwrap().1;
    let a = find(&ka);
    assert_eq!(
        (a.out_peak_l, a.out_peak_r, a.out_rms_l, a.out_rms_r),
        (0.5, 0.4, 0.25, 0.2)
    );
    // gr_cv_out = 1 − gain; its peak is the deepest reduction since the last frame.
    assert!((a.gr - 0.25).abs() < 1e-6, "{a:?}");
    let b = find(&channel_of(&c, "b"));
    assert_eq!(b, atomik_ui::ChannelMeters::SILENT, "nothing published yet");
    let mm = find(&m);
    assert_eq!((mm.out_peak_l, mm.gr), (0.9, 1.0));
    assert_eq!(got.len(), 3, "two channels and the master");
    // Feeding the console view advances its ballistics.
    c.update_console_meters(0.0);
    c.update_console_meters(0.1);
    assert!(c.console().meter(&ka).is_some());
}

#[test]
fn the_console_pane_routes_events_and_paints() {
    let mut c = two_channels();
    c.console_mut()
        .set_bounds(atomik_ui::kurbo::Rect::new(0.0, 300.0, 1200.0, 800.0));
    let mut list = atomik_ui::DisplayList::new();
    c.paint_pane(Pane::Console, &mut list);
    assert_eq!(c.console().strip_keys().len(), 2);
    let actions = c.handle_pane_event(
        Pane::Console,
        &UiEvent::Key {
            key: atomik_ui::Key::F(5),
            modifiers: atomik_ui::Modifiers::NONE,
            pressed: true,
        },
    );
    assert!(actions.contains(&UiAction::ToggleConsole), "{actions:?}");
}

#[test]
fn device_meter_values_are_read_by_key_through_the_sink() {
    let mut c = two_channels();
    let mut out = [0.0f32; 4];
    assert_eq!(c.device_meter_values(&key("a"), &mut out), None);
    let id = c.device_id(&key("a")).unwrap();
    c.sink_mut()
        .device_values
        .insert(id, (vec![0.5, 0.25, 0.125], 7));
    assert_eq!(c.device_meter_values(&key("a"), &mut out), Some((3, 7)));
    assert_eq!(out, [0.5, 0.25, 0.125, 0.0]);
    let mut two = [0.0f32; 2];
    assert_eq!(c.device_meter_values(&key("a"), &mut two), Some((2, 7)));
    assert_eq!(c.device_meter_values(&key("nope"), &mut out), None);
    assert_eq!(c.device_meter_values(&key("b"), &mut out), None);
}

fn create_bus(c: &mut AppCore<RecordingSink>, name: &str) -> DeviceKey {
    let bus = atomik_model::console::new_bus_key(c.doc());
    c.apply_command(Command::Console(ConsoleCommand::CreateBus {
        name: name.into(),
        dest: atomik_model::console::OutputDest::Master,
    }))
    .expect("bus created");
    bus
}

#[test]
fn buses_are_metered_like_channels() {
    let mut c = two_channels();
    let bus = create_bus(&mut c, "Drums");
    let reading = |peak, rms| MeterReading { peak, rms };
    let (l, r, gr) = (
        endpoint(&c, &bus, "out_l"),
        endpoint(&c, &bus, "out_r"),
        endpoint(&c, &bus, "gr_cv_out"),
    );
    let sink = c.sink_mut();
    sink.meters.insert(l, reading(0.5, 0.25));
    sink.meters.insert(r, reading(0.4, 0.2));
    sink.meters.insert(gr, reading(0.75, 0.5));
    let got = c.console_meter_readings();
    assert_eq!(got.len(), 4, "two channels, the bus and the master");
    let b = got.iter().find(|(k, _)| *k == bus).expect("bus reading").1;
    assert_eq!((b.out_peak_l, b.out_peak_r), (0.5, 0.4));
    assert!((b.gr - 0.25).abs() < 1e-6, "{b:?}");
    c.update_console_meters(0.0);
    c.update_console_meters(0.1);
    assert!(
        c.console().meter(&bus).is_some(),
        "the console view meters the bus"
    );
}

#[test]
fn a_bus_has_a_latency_readout_like_a_channel() {
    let mut c = two_channels();
    let bus = create_bus(&mut c, "Drums");
    assert!(
        c.latency_readouts().iter().any(|(k, _)| *k == bus),
        "{:?}",
        c.latency_readouts()
    );
}

fn dest_of(c: &AppCore<RecordingSink>, strip: &DeviceKey) -> atomik_model::console::OutputDest {
    atomik_model::console::output_dest(c.doc(), strip)
}

#[test]
fn the_selected_instruments_are_routed_to_a_new_bus_in_one_undo_step() {
    use atomik_model::console::OutputDest;
    let mut c = two_channels();
    let (ka, kb) = (channel_of(&c, "a"), channel_of(&c, "b"));
    c.view_mut()
        .set_selection(&[key("a"), key("b")], Some(&key("b")));
    let new_bus = atomik_model::console::new_bus_key(c.doc());
    assert!(c.route_selection_to_new_bus(false));
    assert_eq!(c.doc().console.buses.len(), 1);
    assert_eq!(c.doc().console.buses[0].bus, new_bus);
    assert_eq!(c.doc().console.buses[0].name, "Bus 1");
    assert_eq!(dest_of(&c, &ka), OutputDest::Bus(new_bus.clone()));
    assert_eq!(dest_of(&c, &kb), OutputDest::Bus(new_bus.clone()));
    assert_eq!(dest_of(&c, &new_bus), OutputDest::Master);
    assert_eq!(
        c.console().selected_strips(),
        std::slice::from_ref(&new_bus)
    );
    assert!(c.undo());
    assert!(c.doc().console.buses.is_empty(), "one undo step");
    assert_eq!(dest_of(&c, &ka), OutputDest::Master);
    // A second route makes the next default name.
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    assert!(c.route_selection_to_new_bus(false));
    assert!(c.route_selection_to_new_bus(false));
    let names: Vec<&str> = c
        .doc()
        .console
        .buses
        .iter()
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(names, ["Bus 1", "Bus 2"]);
}

#[test]
fn the_console_selection_is_routed_when_the_console_has_the_focus() {
    use atomik_model::console::OutputDest;
    let mut c = two_channels();
    let (ka, kb) = (channel_of(&c, "a"), channel_of(&c, "b"));
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    c.console_mut()
        .set_selected_strips(std::slice::from_ref(&kb));
    assert!(c.route_selection_to_new_bus(true));
    let bus = c.doc().console.buses[0].bus.clone();
    assert_eq!(dest_of(&c, &kb), OutputDest::Bus(bus));
    assert_eq!(
        dest_of(&c, &ka),
        OutputDest::Master,
        "the rack selection was not used"
    );
    // With nothing selected in the console, the rack selection is used.
    let mut c = two_channels();
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    assert!(c.route_selection_to_new_bus(true));
    assert!(matches!(
        dest_of(&c, &channel_of(&c, "a")),
        OutputDest::Bus(_)
    ));
}

#[test]
fn a_selected_bus_can_be_routed_to_a_new_bus_too() {
    use atomik_model::console::OutputDest;
    let mut c = two_channels();
    let first = create_bus(&mut c, "Drums");
    c.console_mut()
        .set_selected_strips(std::slice::from_ref(&first));
    assert!(c.route_selection_to_new_bus(true));
    let second = c.doc().console.buses[1].bus.clone();
    assert_eq!(dest_of(&c, &first), OutputDest::Bus(second));
}

#[test]
fn routing_without_a_selection_says_what_to_select() {
    let mut c = two_channels();
    c.view_mut().set_selection(&[], None);
    assert!(!c.route_selection_to_new_bus(false));
    assert!(c.doc().console.buses.is_empty());
    let msg = c.last_rejection().expect("a message");
    assert!(msg.contains("Select") && msg.contains("channel"), "{msg}");
}

#[test]
fn a_rejected_console_command_is_shown_in_the_console_too() {
    let mut c = two_channels();
    create_bus(&mut c, "Drums");
    let second = create_bus(&mut c, "Synths");
    assert!(
        c.apply_command(Command::Console(ConsoleCommand::RenameBus {
            bus: second,
            name: "drums".into(),
        }))
        .is_err()
    );
    let notice = c.console().notice().expect("a console notice").to_string();
    assert!(notice.contains("already called"), "{notice}");
}

// ---- VCA groups ----------------------------------------------------------------------------

fn vca_calls(
    c: &AppCore<RecordingSink>,
    calls: &[SinkCall],
    param: &str,
) -> Vec<(DeviceInstanceId, f32)> {
    let p = pid(c, CHANNEL_TYPE, param);
    calls
        .iter()
        .filter_map(|call| match call {
            SinkCall::Param { id, param, plain } if *param == p => Some((*id, *plain)),
            _ => None,
        })
        .collect()
}

fn vca(c: &mut AppCore<RecordingSink>, command: ConsoleCommand) {
    c.apply_command(Command::Console(command))
        .expect("VCA command applied");
}

fn create_vca(c: &mut AppCore<RecordingSink>, members: &[&DeviceKey]) {
    vca(
        c,
        ConsoleCommand::CreateVca {
            name: "Group".into(),
            members: members.iter().map(|k| (*k).clone()).collect(),
        },
    );
}

#[test]
fn a_group_level_reaches_only_its_members_through_the_engine_only() {
    let mut c = two_channels();
    let (a, b) = (channel_of(&c, "a"), channel_of(&c, "b"));
    create_vca(&mut c, &[&a]);
    let calls = c.sink_mut().take();
    assert!(
        vca_calls(&c, &calls, VCA_DB_PARAM).is_empty(),
        "a group at 0 dB sends nothing: {calls:?}"
    );
    vca(
        &mut c,
        ConsoleCommand::SetVcaLevel {
            vca: 1,
            db: -6.0,
            merge: None,
        },
    );
    let calls = c.sink_mut().take();
    let ia = c.device_id(&a).unwrap();
    assert_eq!(vca_calls(&c, &calls, VCA_DB_PARAM), vec![(ia, -6.0)]);
    // Never stored in the document.
    assert!(
        c.doc()
            .devices
            .iter()
            .all(|d| { d.params.keys().all(|k| !k.starts_with("internal.")) })
    );
    // A drag is one param per move, the other strip is left alone.
    for db in [-7.0, -8.0] {
        vca(
            &mut c,
            ConsoleCommand::SetVcaLevel {
                vca: 1,
                db,
                merge: Some(1),
            },
        );
    }
    let calls = c.sink_mut().take();
    assert_eq!(
        vca_calls(&c, &calls, VCA_DB_PARAM),
        vec![(ia, -7.0), (ia, -8.0)]
    );
    // Undo puts the strip back to the start of the drag, and a removal from the group resets it.
    assert!(c.undo());
    let calls = c.sink_mut().take();
    assert_eq!(vca_calls(&c, &calls, VCA_DB_PARAM), vec![(ia, -6.0)]);
    vca(
        &mut c,
        ConsoleCommand::AssignToVca {
            vca: None,
            strips: vec![a.clone()],
        },
    );
    let calls = c.sink_mut().take();
    assert_eq!(vca_calls(&c, &calls, VCA_DB_PARAM), vec![(ia, 0.0)]);
    assert!(vca_calls(&c, &calls, VCA_MUTE_PARAM).is_empty());
    let _ = b;
}

#[test]
fn a_group_mute_and_solo_reach_the_members_and_the_solo_silences_the_others() {
    let mut c = two_channels();
    let (a, b) = (channel_of(&c, "a"), channel_of(&c, "b"));
    create_vca(&mut c, &[&a]);
    c.sink_mut().take();
    let (ia, ib) = (c.device_id(&a).unwrap(), c.device_id(&b).unwrap());
    vca(&mut c, ConsoleCommand::SetVcaMute { vca: 1, on: true });
    let calls = c.sink_mut().take();
    assert_eq!(vca_calls(&c, &calls, VCA_MUTE_PARAM), vec![(ia, 1.0)]);
    vca(&mut c, ConsoleCommand::SetVcaSolo { vca: 1, on: true });
    let calls = c.sink_mut().take();
    assert_eq!(vca_calls(&c, &calls, VCA_SOLO_PARAM), vec![(ia, 1.0)]);
    assert_eq!(silence_calls(&c, &calls), vec![(ia, 0.0), (ib, 1.0)]);
    // Clearing the solos clears the group's solo too.
    vca(&mut c, ConsoleCommand::ClearSolos);
    let calls = c.sink_mut().take();
    assert_eq!(vca_calls(&c, &calls, VCA_SOLO_PARAM), vec![(ia, 0.0)]);
    assert_eq!(silence_calls(&c, &calls), vec![(ia, 0.0), (ib, 0.0)]);
}

#[test]
fn a_rebuilt_engine_and_a_restored_strip_get_the_feed_again() {
    let mut c = two_channels();
    let a = channel_of(&c, "a");
    create_vca(&mut c, &[&a]);
    vca(
        &mut c,
        ConsoleCommand::SetVcaLevel {
            vca: 1,
            db: -3.0,
            merge: None,
        },
    );
    c.sink_mut().take();
    c.rebuild_engine();
    let calls = c.sink_mut().take();
    let ia = c.device_id(&a).unwrap();
    assert_eq!(vca_calls(&c, &calls, VCA_DB_PARAM), vec![(ia, -3.0)]);
    // Removing the instrument removes its channel and its membership; undo brings the
    // strip back as a new engine device that must get the offset again.
    c.apply_command(Command::Workflow(
        atomik_model::WorkflowCommand::RemoveDevices {
            keys: vec![key("a")],
        },
    ))
    .unwrap();
    assert!(c.doc().console.vca(1).unwrap().members.is_empty());
    c.sink_mut().take();
    assert!(c.undo());
    let calls = c.sink_mut().take();
    let ia = c.device_id(&a).unwrap();
    assert_eq!(vca_calls(&c, &calls, VCA_DB_PARAM), vec![(ia, -3.0)]);
}

#[test]
fn create_vca_from_selection_uses_the_focused_selection_in_one_undo_step() {
    let mut c = two_channels();
    let (ka, kb) = (channel_of(&c, "a"), channel_of(&c, "b"));
    // The console's selection wins when the console has the focus.
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    c.console_mut()
        .set_selected_strips(std::slice::from_ref(&kb));
    assert!(c.create_vca_from_selection(Pane::Console));
    let g = c.doc().console.vca(1).expect("a group");
    assert_eq!(
        (g.name.as_str(), g.members.clone()),
        ("VCA 1", vec![kb.clone()])
    );
    assert!(c.undo());
    assert!(c.doc().console.vcas.is_empty(), "one undo step");
    // From the rack, an instrument stands for its channel, and strips leave their groups.
    c.view_mut()
        .set_selection(&[key("a"), key("b")], Some(&key("a")));
    assert!(c.create_vca_from_selection(Pane::Rack));
    assert_eq!(c.doc().console.vca(1).unwrap().members, vec![ka, kb]);
    assert_eq!(c.doc().console.default_vca_name(), "VCA 2");
}

#[test]
fn the_vca_commands_say_what_to_select_and_what_is_missing() {
    let mut c = two_channels();
    c.view_mut().set_selection(&[], None);
    assert!(!c.create_vca_from_selection(Pane::Rack));
    assert!(c.last_rejection().unwrap().contains("Select"));
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    assert!(!c.add_selection_to_vca(Pane::Rack, None));
    assert!(c.last_rejection().unwrap().contains("no VCA group"));
    assert!(
        !c.remove_selection_from_vca(Pane::Rack),
        "a strip in no group changes nothing"
    );
    assert!(!c.delete_vca(Pane::Rack, None));
    assert!(c.last_rejection().unwrap().contains("Select a channel"));
    assert!(!c.vca_menu(Pane::Rack).can_add && c.vca_menu(Pane::Rack).can_create);
    assert!(!c.vca_menu(Pane::Rack).can_delete);
}

#[test]
fn add_remove_and_delete_follow_the_selection_and_the_named_group() {
    let mut c = two_channels();
    let (ka, kb) = (channel_of(&c, "a"), channel_of(&c, "b"));
    create_vca(&mut c, &[&ka]);
    vca(
        &mut c,
        ConsoleCommand::CreateVca {
            name: "Other".into(),
            members: Vec::new(),
        },
    );
    c.view_mut().set_selection(&[key("b")], Some(&key("b")));
    let menu = c.vca_menu(Pane::Rack);
    assert!(menu.can_create && menu.can_add && menu.can_delete && !menu.can_remove);
    // No id: the last group; a named group: that one.
    assert!(c.add_selection_to_vca(Pane::Rack, None));
    assert_eq!(c.doc().console.vca(2).unwrap().members, vec![kb.clone()]);
    assert!(c.add_selection_to_vca(Pane::Rack, Some(1)));
    assert_eq!(
        c.doc().console.vca(1).unwrap().members,
        vec![ka.clone(), kb.clone()]
    );
    assert!(c.vca_menu(Pane::Rack).can_remove);
    assert!(c.remove_selection_from_vca(Pane::Rack));
    assert!(c.doc().console.vca_of(&kb).is_none());
    // Delete takes the groups of the selection, or the named one.
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    assert!(c.delete_vca(Pane::Rack, None));
    assert!(c.doc().console.vca(1).is_none() && c.doc().console.vca(2).is_some());
    assert!(c.delete_vca(Pane::Rack, Some(2)));
    assert!(c.doc().console.vcas.is_empty());
    assert!(!c.delete_vca(Pane::Rack, Some(2)), "gone");
}

#[test]
fn the_arrangement_selection_is_used_through_its_tracks_channels() {
    let mut c = two_channels();
    for k in ["a", "b"] {
        c.apply_command(Command::Song(atomik_model::SongCommand::AddTrack {
            device: key(k),
        }))
        .unwrap();
    }
    c.arrangement_mut().set_selected_track(Some(key("b")));
    assert!(c.create_vca_from_selection(Pane::Arrangement));
    assert_eq!(
        c.doc().console.vca(1).unwrap().members,
        vec![channel_of(&c, "b")]
    );
}

// ------------------------------------------------------------------ channel strip upgrades

fn phase_of(c: &AppCore<RecordingSink>, strip: &DeviceKey) -> f32 {
    c.doc()
        .device(strip)
        .and_then(|d| d.params.get("input.phase").copied())
        .unwrap_or(0.0)
}

#[test]
fn toggle_polarity_flips_the_selected_strips_in_one_undo_step() {
    let mut c = two_channels();
    let (ka, kb) = (channel_of(&c, "a"), channel_of(&c, "b"));
    c.view_mut()
        .set_selection(&[key("a"), key("b")], Some(&key("a")));
    assert!(c.strip_menu(Pane::Rack).can_polarity);
    assert!(c.toggle_polarity(Pane::Rack));
    assert_eq!((phase_of(&c, &ka), phase_of(&c, &kb)), (1.0, 1.0));
    assert!(c.undo());
    assert_eq!(
        (phase_of(&c, &ka), phase_of(&c, &kb)),
        (0.0, 0.0),
        "both strips in one step"
    );
    assert!(c.redo());
    // All inverted: back to normal. Mixed: all become inverted.
    assert!(c.toggle_polarity(Pane::Rack));
    assert_eq!((phase_of(&c, &ka), phase_of(&c, &kb)), (0.0, 0.0));
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    assert!(c.toggle_polarity(Pane::Rack));
    c.view_mut()
        .set_selection(&[key("a"), key("b")], Some(&key("a")));
    assert!(c.toggle_polarity(Pane::Rack));
    assert_eq!((phase_of(&c, &ka), phase_of(&c, &kb)), (1.0, 1.0));
}

#[test]
fn toggle_polarity_reaches_the_engine_and_says_what_to_select() {
    let mut c = two_channels();
    c.view_mut().set_selection(&[], None);
    assert!(!c.strip_menu(Pane::Rack).can_polarity);
    assert!(!c.toggle_polarity(Pane::Rack));
    assert!(c.last_rejection().unwrap().contains("Select"));
    let ka = channel_of(&c, "a");
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    c.sink_mut().take();
    assert!(c.toggle_polarity(Pane::Rack));
    let calls = c.sink_mut().take();
    let id = c.device_id(&ka).unwrap();
    assert_eq!(vca_calls(&c, &calls, "input.phase"), vec![(id, 1.0)]);
}

/// `a`'s channel with two reverbs as inserts.
fn with_two_inserts() -> (AppCore<RecordingSink>, DeviceKey) {
    let mut c = two_channels();
    for k in ["fx1", "fx2"] {
        c.apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: "atomik.reverb".into(),
            key: Some(key(k)),
        })
        .unwrap();
    }
    let ka = channel_of(&c, "a");
    for (slot, k) in ["fx1", "fx2"].into_iter().enumerate() {
        c.apply_command(Command::Console(ConsoleCommand::SetInsert {
            channel: ka.clone(),
            slot,
            effect: Some(atomik_model::InsertEffect::Existing(key(k))),
        }))
        .unwrap();
    }
    (c, ka)
}

fn bypass_of(c: &AppCore<RecordingSink>, effect: &str) -> f32 {
    c.doc()
        .device(&key(effect))
        .and_then(|d| d.params.get("bypass").copied())
        .unwrap_or(0.0)
}

#[test]
fn bypass_all_inserts_bypasses_every_effect_and_restores_them_in_one_undo_step() {
    let (mut c, _) = with_two_inserts();
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    assert!(c.strip_menu(Pane::Rack).can_bypass);
    assert!(c.bypass_all_inserts(Pane::Rack));
    assert_eq!((bypass_of(&c, "fx1"), bypass_of(&c, "fx2")), (1.0, 1.0));
    assert!(c.undo());
    assert_eq!(
        (bypass_of(&c, "fx1"), bypass_of(&c, "fx2")),
        (0.0, 0.0),
        "one undo step"
    );
    assert!(c.redo());
    // With one playing again, the command bypasses the rest; with all bypassed it restores.
    c.apply_command(Command::SetParam {
        key: key("fx1"),
        param: "bypass".into(),
        value: 0.0,
        merge: None,
    })
    .unwrap();
    assert!(c.bypass_all_inserts(Pane::Rack));
    assert_eq!((bypass_of(&c, "fx1"), bypass_of(&c, "fx2")), (1.0, 1.0));
    assert!(c.bypass_all_inserts(Pane::Rack));
    assert_eq!((bypass_of(&c, "fx1"), bypass_of(&c, "fx2")), (0.0, 0.0));
}

#[test]
fn bypass_all_inserts_needs_a_strip_with_inserts() {
    let (mut c, _) = with_two_inserts();
    c.view_mut().set_selection(&[], None);
    assert!(!c.bypass_all_inserts(Pane::Rack));
    assert!(c.last_rejection().unwrap().contains("Select"));
    // `b` has no insert effects.
    c.view_mut().set_selection(&[key("b")], Some(&key("b")));
    assert!(!c.strip_menu(Pane::Rack).can_bypass);
    assert!(!c.bypass_all_inserts(Pane::Rack));
    assert!(c.last_rejection().unwrap().contains("no insert effects"));
    // With both selected only the chain of `a` is touched.
    c.view_mut()
        .set_selection(&[key("a"), key("b")], Some(&key("a")));
    assert!(c.bypass_all_inserts(Pane::Rack));
    assert_eq!(bypass_of(&c, "fx1"), 1.0);
}

#[test]
fn bypass_all_inserts_also_covers_the_dynamics_and_the_eq_of_the_strip() {
    let (mut c, ka) = with_two_inserts();
    let on = |c: &AppCore<RecordingSink>, p: &str| {
        c.doc()
            .device(&ka)
            .and_then(|d| d.params.get(p).copied())
            .unwrap_or(0.0)
    };
    for p in ["comp.on", "eq.on"] {
        c.apply_command(Command::SetParam {
            key: ka.clone(),
            param: p.into(),
            value: 1.0,
            merge: None,
        })
        .unwrap();
    }
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    assert!(c.bypass_all_inserts(Pane::Rack));
    assert_eq!((bypass_of(&c, "fx1"), bypass_of(&c, "fx2")), (1.0, 1.0));
    assert_eq!((on(&c, "dyn.bypass"), on(&c, "eq.bypass")), (1.0, 1.0));
    assert_eq!(on(&c, "comp.on"), 1.0, "the section keeps its own switch");
    assert!(c.undo());
    assert_eq!(
        (
            on(&c, "dyn.bypass"),
            on(&c, "eq.bypass"),
            bypass_of(&c, "fx1")
        ),
        (0.0, 0.0, 0.0),
        "one undo step for the effects and the sections"
    );
    // A strip with sections in use and no insert effects can be bypassed too.
    c.view_mut().set_selection(&[key("b")], Some(&key("b")));
    assert!(!c.strip_menu(Pane::Rack).can_bypass);
    let kb = channel_of(&c, "b");
    c.apply_command(Command::SetParam {
        key: kb.clone(),
        param: "gate.on".into(),
        value: 1.0,
        merge: None,
    })
    .unwrap();
    assert!(c.strip_menu(Pane::Rack).can_bypass);
    assert!(c.bypass_all_inserts(Pane::Rack));
    assert_eq!(
        c.doc()
            .device(&kb)
            .and_then(|d| d.params.get("dyn.bypass").copied()),
        Some(1.0)
    );
}

// ------------------------------------------------------------------ channel settings

fn fader_of(c: &AppCore<RecordingSink>, strip: &DeviceKey) -> Option<f32> {
    c.doc()
        .device(strip)
        .and_then(|d| d.params.get("fader").copied())
}

#[test]
fn copied_channel_settings_paste_onto_every_selected_strip_in_one_undo_step() {
    let (mut c, ka) = with_two_inserts();
    let kb = channel_of(&c, "b");
    c.apply_command(Command::SetParam {
        key: ka.clone(),
        param: "fader".into(),
        value: 0.5,
        merge: None,
    })
    .unwrap();
    // Nothing copied yet: the menu item is off and the command says why.
    c.view_mut().set_selection(&[key("b")], Some(&key("b")));
    assert!(!c.strip_menu(Pane::Rack).can_paste_settings);
    assert!(!c.paste_strip_settings(Pane::Rack));
    assert!(c.last_rejection().unwrap().contains("Copy"));
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    assert!(c.copy_strip_settings(Pane::Rack, crate::commands::SettingsSection::All));
    c.view_mut().set_selection(&[key("b")], Some(&key("b")));
    assert!(c.strip_menu(Pane::Rack).can_paste_settings);
    let depth = c.document().undo_depth();
    assert!(c.paste_strip_settings(Pane::Rack));
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert_eq!(fader_of(&c, &kb), fader_of(&c, &ka));
    assert_eq!(
        atomik_model::insert_chain(c.doc(), c.registry(), &kb).len(),
        2
    );
    assert!(c.undo());
    assert_eq!(fader_of(&c, &kb), None);
    assert!(atomik_model::insert_chain(c.doc(), c.registry(), &kb).is_empty());
}

#[test]
fn reset_and_clear_inserts_work_on_every_selected_strip_as_one_undo_step() {
    let (mut c, ka) = with_two_inserts();
    let kb = channel_of(&c, "b");
    for strip in [&ka, &kb] {
        c.apply_command(Command::SetParam {
            key: strip.clone(),
            param: "fader".into(),
            value: 0.5,
            merge: None,
        })
        .unwrap();
    }
    c.view_mut()
        .set_selection(&[key("a"), key("b")], Some(&key("a")));
    assert!(c.strip_menu(Pane::Rack).can_clear_inserts);
    let depth = c.document().undo_depth();
    assert!(c.clear_inserts(Pane::Rack));
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert!(atomik_model::insert_chain(c.doc(), c.registry(), &ka).is_empty());
    assert_eq!(fader_of(&c, &ka), Some(0.5), "only the inserts went");
    assert!(c.undo());
    assert_eq!(
        atomik_model::insert_chain(c.doc(), c.registry(), &ka).len(),
        2
    );
    let routed = atomik_model::output_dest(c.doc(), &ka);
    let depth = c.document().undo_depth();
    assert!(c.reset_strips(Pane::Rack));
    assert_eq!(c.document().undo_depth(), depth + 1, "two strips, one step");
    assert_eq!((fader_of(&c, &ka), fader_of(&c, &kb)), (None, None));
    assert_eq!(atomik_model::output_dest(c.doc(), &ka), routed);
    assert!(c.undo());
    assert_eq!(
        (fader_of(&c, &ka), fader_of(&c, &kb)),
        (Some(0.5), Some(0.5))
    );
}

// ---------------------------------------------------------------- the meters in the track headers

/// An audio track with its automatic channel, and the channel's `out_l` / `out_r` endpoints.
fn audio_with_channel() -> (AppCore<RecordingSink>, DeviceKey, Endpoint, Endpoint) {
    let mut c = AppCore::new(RecordingSink::new());
    c.apply_command(Command::Song(atomik_model::SongCommand::AddAudioTrack {
        name: Some("Mic".to_owned()),
    }))
    .unwrap();
    let track = c.doc().song.tracks.last().unwrap().device.clone();
    c.sink_mut().take();
    let channel = c
        .doc()
        .console
        .channel_of(&track)
        .expect("an audio track gets its channel")
        .channel
        .clone();
    let (l, r) = (
        endpoint(&c, &channel, "out_l"),
        endpoint(&c, &channel, "out_r"),
    );
    (c, track, l, r)
}

fn reading(peak: f32) -> MeterReading {
    MeterReading { peak, rms: peak }
}

#[test]
fn an_audio_track_header_shows_the_level_of_its_channel_after_the_fader() {
    let (mut c, track, l, r) = audio_with_channel();
    c.sink_mut().meters.insert(l, reading(0.5));
    c.sink_mut().meters.insert(r, reading(0.25));
    // The console is not on screen (nobody calls update_console_meters): the headers read anyway.
    c.feed_rec_input(0.0);
    let m = c.arrangement().track_meter(&track).unwrap();
    assert_eq!(m.source, atomik_ui::MeterSource::Playback);
    assert!(m.stereo);
    assert!((m.level_db[0] + 6.02).abs() < 0.01 && (m.level_db[1] + 12.04).abs() < 0.01);
    assert_eq!(m.readout, "-6.0");
    // A channel that clips latches the header's lamp.
    c.sink_mut().meters.insert(l, reading(1.5));
    c.feed_rec_input(0.1);
    assert!(c.arrangement().track_meter(&track).unwrap().latched);
}

#[test]
fn the_console_and_the_headers_share_one_read_of_a_frame() {
    let (mut c, track, l, r) = audio_with_channel();
    c.sink_mut().spend_meters_on_read = true;
    c.sink_mut().meters.insert(l, reading(0.5));
    c.sink_mut().meters.insert(r, reading(0.5));
    // A read resets the peak: the console reads first, and the headers use that very reading.
    c.update_console_meters(0.0);
    c.feed_rec_input(0.0);
    let m = c.arrangement().track_meter(&track).unwrap();
    assert!((m.level_db[0] + 6.02).abs() < 0.01, "{m:?}");
    let channel = c.doc().console.channel_of(&track).unwrap().channel.clone();
    assert!((c.console().meter(&channel).unwrap().peak[0].level_db + 6.02).abs() < 0.5);
    // The next frame, with the console off screen, reads again by itself.
    c.sink().spent_meters.lock().unwrap().clear();
    c.sink_mut().meters.insert(l, reading(0.25));
    c.sink_mut().meters.insert(r, reading(0.25));
    c.feed_rec_input(0.1);
    let m = c.arrangement().track_meter(&track).unwrap();
    assert!(m.hold_db > -6.5, "the hold keeps the louder frame: {m:?}");
    assert!(
        m.level_db[0] < -6.5 && m.level_db[0] > -9.0,
        "the bar has started to fall: {m:?}"
    );
}

#[test]
fn a_project_without_audio_tracks_reads_no_console_meter_for_the_headers() {
    let mut c = two_channels();
    c.sink_mut().spend_meters_on_read = true;
    let a = channel_of(&c, "a");
    let e = endpoint(&c, &a, "out_l");
    c.sink_mut().meters.insert(e, reading(0.5));
    c.feed_rec_input(0.0);
    assert!(
        c.sink().spent_meters.lock().unwrap().is_empty(),
        "nothing to show: nothing read"
    );
}

#[test]
fn route_vca_plays_the_group_into_a_new_bus_and_stop_routing_ends_it() {
    use atomik_model::{OutputDest, output_dest};
    let mut c = two_channels();
    let (ka, kb) = (channel_of(&c, "a"), channel_of(&c, "b"));
    // Nothing to route yet.
    assert!(!c.route_vca(Pane::Rack, None));
    assert!(c.last_rejection().unwrap().contains("Select a channel"));
    assert!(!c.vca_menu(Pane::Rack).can_route);
    create_vca(&mut c, &[&ka]);
    assert!(c.vca_menu(Pane::Rack).can_route);
    assert!(!c.vca_menu(Pane::Rack).can_unroute);
    assert!(!c.unroute_vca(Pane::Rack, Some(1)), "not routed yet");
    // A named group goes to a bus named after it, in one undo step.
    assert!(c.route_vca(Pane::Rack, Some(1)));
    let group = c.doc().console.vca(1).unwrap().clone();
    let bus = group.bus.clone().unwrap();
    assert_eq!(c.doc().console.bus_by_name(&group.name).unwrap().bus, bus);
    assert_eq!(
        output_dest(c.doc(), &ka),
        OutputDest::Bus(bus.clone()),
        "the member plays into the bus"
    );
    assert_eq!(output_dest(c.doc(), &kb), OutputDest::Master);
    assert!(c.vca_menu(Pane::Rack).can_unroute);
    // A strip that joins the group follows it.
    c.view_mut().set_selection(&[key("b")], Some(&key("b")));
    assert!(c.add_selection_to_vca(Pane::Rack, Some(1)));
    assert_eq!(output_dest(c.doc(), &kb), OutputDest::Bus(bus.clone()));
    // The selection names the group when none is given.
    assert!(c.unroute_vca(Pane::Rack, None));
    assert!(c.doc().console.vca(1).unwrap().bus.is_none());
    assert_eq!(output_dest(c.doc(), &ka), OutputDest::Master);
    assert_eq!(output_dest(c.doc(), &kb), OutputDest::Master);
    // One undo step brings the route back, another takes the group's bus away.
    assert!(c.undo());
    assert_eq!(output_dest(c.doc(), &ka), OutputDest::Bus(bus));
    // Routing again when the bus name is taken uses the next free name.
    assert!(c.unroute_vca(Pane::Rack, Some(1)));
    assert!(c.route_vca(Pane::Rack, Some(1)));
    assert_eq!(c.doc().console.buses.len(), 2);
}

#[test]
fn nest_vca_puts_the_selected_strips_groups_inside_a_group_and_unnest_takes_them_out() {
    let mut c = two_channels();
    let (ka, kb) = (channel_of(&c, "a"), channel_of(&c, "b"));
    // No group yet, then one: nothing to nest in.
    assert!(!c.nest_vca(Pane::Rack, None));
    assert!(c.last_rejection().unwrap().contains("no VCA group"));
    create_vca(&mut c, &[&ka]);
    vca(
        &mut c,
        ConsoleCommand::CreateVca {
            name: "Other".into(),
            members: vec![kb.clone()],
        },
    );
    assert!(c.vca_menu(Pane::Rack).can_nest);
    assert!(!c.vca_menu(Pane::Rack).can_unnest);
    assert!(!c.unnest_vca(Pane::Rack, Some(2)), "not inside a group");
    // The group of the selected strip goes inside the named group, in one undo step.
    c.view_mut().set_selection(&[key("a")], Some(&key("a")));
    assert!(c.nest_vca(Pane::Rack, Some(2)));
    assert_eq!(c.doc().console.vca(1).unwrap().parent, Some(2));
    assert!(c.vca_menu(Pane::Rack).can_unnest);
    // The group the strip is in cannot go inside itself: nothing is left to nest.
    assert!(!c.nest_vca(Pane::Rack, Some(1)));
    assert!(c.undo());
    assert_eq!(c.doc().console.vca(1).unwrap().parent, None);
    assert!(c.redo());
    // The selection names the group when none is given.
    assert!(c.unnest_vca(Pane::Rack, None));
    assert_eq!(c.doc().console.vca(1).unwrap().parent, None);
    // The last group is the one a missing argument names.
    assert!(c.nest_vca(Pane::Rack, None));
    assert_eq!(c.doc().console.vca(1).unwrap().parent, Some(2));
}

#[test]
fn edit_on_an_insert_row_shows_the_effect_in_the_rack() {
    let mut c = two_channels();
    let channel = channel_of(&c, "a");
    c.apply_command(Command::Console(ConsoleCommand::SetInsert {
        channel: channel.clone(),
        slot: 0,
        effect: Some(atomik_model::InsertEffect::New {
            type_id: "atomik.reverb".into(),
        }),
    }))
    .expect("an insert");
    let fx = atomik_model::insert_chain(c.doc(), c.registry(), &channel)[0].clone();
    // The insert area is folded: the effect is not drawn.
    c.after_view_change();
    c.view_mut().set_inserts_shown(&channel, false);
    c.after_view_change();
    assert!(c.view().device_rect(&fx).is_none());
    c.handle_action(UiAction::EditInsert(fx.clone()));
    assert!(c.view().inserts_shown(&channel), "the area unfolds");
    assert_eq!(c.view().selected(), Some(&fx), "the effect is selected");
    assert!(c.view().device_rect(&fx).is_some(), "and drawn in the rack");
}

fn lock_strips(c: &mut AppCore<RecordingSink>, strips: &[&DeviceKey], locked: bool) {
    c.apply_command(Command::Console(ConsoleCommand::SetLocked {
        strips: strips.iter().map(|k| (*k).clone()).collect(),
        locked,
    }))
    .expect("lock");
}

#[test]
fn a_locked_strip_refuses_every_source_and_says_so_once() {
    let mut c = two_channels();
    let (a, b) = (channel_of(&c, "a"), channel_of(&c, "b"));
    lock_strips(&mut c, &[&a], true);
    c.sink_mut().take();
    let edit = |c: &mut AppCore<RecordingSink>, key: &DeviceKey, merge| {
        c.apply_command(Command::SetParam {
            key: key.clone(),
            param: "fader".into(),
            value: 0.2,
            merge,
        })
    };
    // A drag: many refused edits, one message, nothing sent to the engine.
    assert!(matches!(
        edit(&mut c, &a, Some(7)),
        Err(atomik_model::ModelError::Locked(_))
    ));
    let message = c.last_rejection().map(str::to_owned);
    assert!(
        message.as_deref().is_some_and(|m| m.ends_with("is locked")),
        "{message:?}"
    );
    c.rejection = None;
    assert!(edit(&mut c, &a, Some(7)).is_err());
    assert!(
        c.last_rejection().is_none(),
        "the same message is not shown again in a gesture"
    );
    assert!(
        !c.sink_mut()
            .take()
            .iter()
            .any(|x| matches!(x, SinkCall::Param { .. }))
    );
    // The end of the gesture lets the message come back; another strip is not affected.
    c.handle_action(UiAction::EndMerge);
    assert!(edit(&mut c, &a, None).is_err());
    assert!(c.last_rejection().is_some());
    edit(&mut c, &b, None).expect("an unlocked strip still takes edits");
    // Unlocking restores editing.
    lock_strips(&mut c, &[&a], false);
    edit(&mut c, &a, None).expect("unlocked");
}

#[test]
fn locking_the_selection_and_the_menu_command_toggle_in_one_step() {
    let mut c = two_channels();
    let (a, b) = (channel_of(&c, "a"), channel_of(&c, "b"));
    c.console_mut().set_selected_strips(&[a.clone(), b.clone()]);
    assert!(c.toggle_strip_lock(Pane::Console));
    assert_eq!(c.doc().console.locked.len(), 2);
    assert!(
        c.toggle_strip_lock(Pane::Console),
        "all locked: the command unlocks"
    );
    assert!(c.doc().console.locked.is_empty());
    assert!(c.undo());
    assert_eq!(c.doc().console.locked.len(), 2, "one undo step per toggle");
}

#[test]
fn reset_channel_on_a_selection_skips_the_locked_strip() {
    let mut c = two_channels();
    let (a, b) = (channel_of(&c, "a"), channel_of(&c, "b"));
    set_param(&mut c, &a, "fader", 0.3);
    set_param(&mut c, &b, "fader", 0.3);
    lock_strips(&mut c, &[&a], true);
    c.console_mut().set_selected_strips(&[a.clone(), b.clone()]);
    assert!(c.reset_strips(Pane::Console));
    let fader = |k: &DeviceKey| c.doc().device(k).unwrap().params.get("fader").copied();
    assert_eq!(fader(&a), Some(0.3), "the locked strip is kept");
    assert_ne!(fader(&b), Some(0.3), "the other one is reset");
    assert!(c.last_rejection().is_some_and(|m| m.ends_with("is locked")));
}

#[test]
fn automation_still_drives_a_locked_fader() {
    let mut c = two_channels();
    let a = channel_of(&c, "a");
    c.apply_command(Command::Song(SongCommand::AddAutomationLane {
        device: a.clone(),
        param: "fader".into(),
    }))
    .expect("a lane");
    lock_strips(&mut c, &[&a], true);
    // Writing the lane is not an edit of the strip, and playback shows the lane's value.
    c.apply_command(Command::Song(SongCommand::SetLaneStatic {
        device: a.clone(),
        param: "fader".into(),
        value: Some(0.25),
        merge: None,
    }))
    .expect("the lane is written on a locked strip");
    let shown = c.doc().automation_values_at(0.0);
    assert!(
        shown
            .get(&(a.clone(), "fader".to_owned()))
            .is_some_and(|v| (*v - 0.25).abs() < 1e-3),
        "{shown:?}"
    );
}

/// Moving a clip leaves the rack and the console as they are (a big song paid several
/// milliseconds per drag step to read 60 strips that had not changed); every other edit, and
/// the undo of the move, still syncs them.
#[test]
fn a_clip_move_does_not_sync_the_rack_and_the_console() {
    use atomik_model::{Clip, ClipContent, ClipId, Note, SongCommand};
    let mut c = two_channels();
    let a = key("a");
    c.apply_command(Command::Song(SongCommand::AddTrack { device: a.clone() }))
        .expect("track added");
    let clip = Clip {
        id: ClipId(0),
        start: 0,
        length: 1920,
        offset: 0,
        loop_length: None,
        muted: false,
        scale: None,
        param_lanes: Vec::new(),
        midi: Default::default(),
        groove: None,
        follow_song_key: true,
        pattern_offset: 0,
        controllers: Vec::new(),
        name: None,
        color: None,
        grid: None,
        content: ClipContent::Notes(vec![Note::new(0, 480, 60, 0.8)].into()),
    };
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: a.clone(),
        lane: 0,
        clip,
    }))
    .expect("clip added");
    let id = c.doc().song.tracks[0].lanes[0].clips[0].id;
    let before = c.device_view_syncs();
    c.apply_command(Command::Song(SongCommand::SetClipGeometry {
        id,
        start: 3840,
        length: 1920,
        offset: 0,
        loop_length: None,
        muted: false,
        merge: None,
    }))
    .expect("clip moved");
    assert_eq!(c.device_view_syncs(), before, "the move read the rack");
    assert_eq!(c.doc().song.tracks[0].lanes[0].clips[0].start, 3840);
    c.apply_command(Command::SetParam {
        key: a,
        param: "master.level".into(),
        value: -9.0,
        merge: None,
    })
    .expect("param set");
    assert_eq!(c.device_view_syncs(), before + 1, "a param edit must sync");
    c.undo();
    assert_eq!(c.device_view_syncs(), before + 2, "an undo must sync");
}
