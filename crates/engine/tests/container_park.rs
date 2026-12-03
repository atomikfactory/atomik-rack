//! A bypassed container parks: the engine stops running the devices of its park group once the
//! split's bypass has been fully on for ten seconds, and runs them again, cleared, when the bypass
//! goes off, with the split fading from the dry signal to the inside over 5 ms.
//!
//! The graph is hand-built like the expansion's: a constant source feeds the split's dry input
//! and an inside made of a counting device and an inverter; the inside feeds the split's wet input
//! and the split feeds the output.

mod common;

use atomik_core::{BATCH, ParamId};
use atomik_device_sdk::{DeviceDescriptor, SocketId};
use atomik_devices::note_split;
use atomik_engine::{
    DeviceInstanceId, Endpoint, Graph, HotEdit, OfflineJob, TimedEdit, Topology, new_engine,
    render_offline_scripted,
};
use atomik_testkit::fakes::{
    CALL_LOG, CONSTANT_SOURCE, CallCounts, CallLog, ConstantSource, PASSTHROUGH, Passthrough,
};
use atomik_testkit::no_alloc::assert_no_alloc;
use common::{cfg, ep};
use std::sync::Arc;

atomik_testkit::install_alloc_guard!();

const SR: usize = 48_000;
/// The offline render runs one batch more than it returns (the output latency of the interface).
const EXTRA: u64 = 1;
const BYPASS: ParamId = ParamId(note_split::BYPASS_ID);

fn id(k: u32) -> DeviceInstanceId {
    DeviceInstanceId(k)
}

fn sock(d: &'static DeviceDescriptor, device: DeviceInstanceId, key: &str) -> Endpoint {
    ep(device, d.socket_by_key(key).expect("socket").id)
}

/// The batches in ten seconds, as the split counts them.
fn park_batches() -> u64 {
    (SR as u64 * 10).div_ceil(BATCH as u64)
}

/// 1 source (0.5), 2 split, 3 call log, 4 inverter (gain -1); the park group is `(2, [3, 4])`.
fn topology(group: bool) -> Topology {
    let c = cfg(0, 1);
    let mut t = Topology::new(&c);
    t.add_node(id(1), &CONSTANT_SOURCE).unwrap();
    t.add_node(id(2), &note_split::DESCRIPTOR).unwrap();
    t.add_node(id(3), &CALL_LOG).unwrap();
    t.add_node(id(4), &PASSTHROUGH).unwrap();
    let split = &note_split::DESCRIPTOR;
    t.connect(
        ep(id(1), ConstantSource::AUDIO_OUT),
        sock(split, id(2), "dry_l"),
    )
    .unwrap();
    t.connect(
        ep(id(1), ConstantSource::AUDIO_OUT),
        ep(id(3), CallLog::AUDIO_IN),
    )
    .unwrap();
    t.connect(
        ep(id(3), CallLog::AUDIO_OUT),
        ep(id(4), Passthrough::AUDIO_IN),
    )
    .unwrap();
    t.connect(
        ep(id(4), Passthrough::AUDIO_OUT),
        sock(split, id(2), "wet_l"),
    )
    .unwrap();
    t.connect(
        sock(split, id(2), "out_l"),
        ep(Graph::INTERFACE, SocketId(0)),
    )
    .unwrap();
    if group {
        t.set_park_group(id(2), vec![id(3), id(4)]);
    }
    t
}

/// The first host block boundary (512 frames) at or after `seconds`: a param edit applies at one.
fn at(seconds: f64) -> u64 {
    ((seconds * SR as f64) / 512.0).ceil() as u64 * 512
}

/// Renders `seconds` with the bypass switched at the given frames (frame, value); the bypass is
/// the first entry's value from the start when its frame is 0. Returns the output and the counts
/// of the call log.
fn run(
    seconds: usize,
    switches: &[(u64, f32)],
    block: usize,
    group: bool,
) -> (Vec<f32>, Arc<CallCounts>) {
    let c = cfg(0, 1);
    let (mut engine, mut handle) = new_engine(c);
    handle
        .insert_device(id(1), ConstantSource::boxed(0.5), &[])
        .unwrap();
    handle
        .insert_device(id(2), (note_split::factory().create)(), &[])
        .unwrap();
    let (log, counts) = CallLog::boxed();
    handle.insert_device(id(3), log, &[]).unwrap();
    handle
        .insert_device(id(4), Passthrough::boxed(-1.0), &[])
        .unwrap();
    let mut timed = vec![TimedEdit {
        frame: 0,
        edit: HotEdit::Routing(topology(group).compile().unwrap()),
    }];
    let mut params = Vec::new();
    for (frame, value) in switches {
        let frame = *frame;
        if frame == 0 {
            params.push((id(2), BYPASS, *value));
        } else {
            timed.push(TimedEdit {
                frame,
                edit: HotEdit::Param {
                    device: id(2),
                    param: BYPASS,
                    plain: *value,
                },
            });
        }
    }
    let job = OfflineJob {
        frames: seconds * SR,
        host_block: block,
        notes: &[],
        params: &params,
        inputs: &[],
    };
    let out = render_offline_scripted(&mut engine, &mut handle, &job, timed, |f| {
        assert_no_alloc(f);
    });
    (out.into_iter().next().unwrap(), counts)
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

#[test]
fn a_bypassed_inside_stops_running_after_ten_seconds() {
    let (out, counts) = run(12, &[(0, 1.0)], 512, true);
    assert_eq!(
        counts.process(),
        park_batches(),
        "it ran until the park time, then not at all"
    );
    assert_eq!(counts.reset(), 1, "it was reset once when it was parked");
    assert!(
        out.iter().all(|s| s.to_bits() == 0.5f32.to_bits()),
        "the split keeps passing the dry signal, parked or not"
    );
}

#[test]
fn without_a_park_group_the_inside_keeps_running() {
    let (_, counts) = run(12, &[(0, 1.0)], 512, false);
    assert_eq!(counts.process(), (12 * SR / BATCH) as u64 + EXTRA);
}

#[test]
fn a_toggle_before_the_park_time_keeps_the_inside_running() {
    // On at 0, off at 4 s, on at 6 s, off at 14 s: every stretch of bypass is under ten seconds.
    let (out, counts) = run(
        16,
        &[(0, 1.0), (at(4.0), 0.0), (at(6.0), 1.0), (at(14.0), 0.0)],
        512,
        true,
    );
    assert_eq!(counts.process(), (16 * SR / BATCH) as u64 + EXTRA);
    assert_eq!(counts.reset(), 0);
    // Wet is the inverted source, dry the source: the A/B is seamless (no step above one ramp step).
    let step = 1.0 / 240.0 * 1.01;
    assert!(out.windows(2).all(|w| (w[1] - w[0]).abs() <= step));
    assert_eq!(out[SR / 2].to_bits(), 0.5f32.to_bits());
    assert_eq!(out[5 * SR].to_bits(), (-0.5f32).to_bits());
}

#[test]
fn un_bypassing_a_parked_inside_restarts_it_cleared_and_fades_in() {
    let switch = at(11.0);
    let (out, counts) = run(13, &[(0, 1.0), (switch, 0.0)], 512, true);
    let after = (13 * SR as u64 - switch) / BATCH as u64;
    assert_eq!(counts.process(), park_batches() + after + EXTRA);
    assert_eq!(counts.reset(), 1);
    let at = usize::try_from(switch).unwrap();
    // Dry until the switch, then a linear fade over 5 ms to the inverted inside, no bigger step
    // than the effect bypass's ramp (the signal moves by 1.0 in 240 frames).
    assert!(out[..at].iter().all(|s| s.to_bits() == 0.5f32.to_bits()));
    let step = 1.0 / 240.0 * 1.01;
    assert!(
        out[at - 1..at + 1000]
            .windows(2)
            .all(|w| (w[1] - w[0]).abs() <= step)
    );
    assert_eq!(out[at + 480].to_bits(), (-0.5f32).to_bits());
    assert_eq!(out[13 * SR - 1].to_bits(), (-0.5f32).to_bits());
}

#[test]
fn the_park_is_the_same_for_every_block_size() {
    let reference = run(12, &[(0, 1.0)], 64, true);
    for block in [333, 1024] {
        let other = run(12, &[(0, 1.0)], block, true);
        assert_eq!(bits(&other.0), bits(&reference.0), "block {block}");
        assert_eq!(other.1.process(), reference.1.process(), "block {block}");
        assert_eq!(other.1.reset(), reference.1.reset(), "block {block}");
    }
}
