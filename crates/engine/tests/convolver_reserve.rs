//! A convolution reverb is sized from its impulse response, not from the longest one it takes:
//! the convolvers for a longer impulse are made off the audio thread and handed over ahead of
//! the sample map (`Device::reserver`, `Device::install_spare`). However the impulse arrives
//! (set on the graph before compile, queued through the handle, or scripted), the output is the
//! same bits, and the convolvers the device gives up are freed by `collect_garbage`.
atomik_testkit::install_alloc_guard!();

mod common;

use atomik_device_sdk::{LoopMode, SampleBuffer, SampleMap, SampleMapRef, TriggerMode, Zone};
use atomik_devices::convolver;
use atomik_engine::{
    DeviceInstanceId, Graph, HotEdit, OfflineJob, TimedEdit, render_offline_scripted,
};
use atomik_testkit::no_alloc::assert_no_alloc;
use common::*;
use std::sync::Arc;

const ID: DeviceInstanceId = DeviceInstanceId(1);
const FRAMES: usize = 60_000;

fn noise(seed: u32, n: usize, amp: f32) -> Vec<f32> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * amp
        })
        .collect()
}

/// A mono impulse response of decaying noise, `frames` long, as the first zone of a map.
fn ir_map(frames: usize) -> SampleMapRef {
    let ir: Vec<f32> = noise(7, frames, 1.0)
        .iter()
        .enumerate()
        .map(|(i, v)| v * (-(i as f32) / (frames as f32 / 4.0)).exp())
        .collect();
    let buffer = Arc::new(SampleBuffer::new(vec![ir].into()).unwrap());
    let zone = Zone {
        buffer: 0,
        key_lo: 0,
        key_hi: 127,
        vel_lo: 1,
        vel_hi: 127,
        root_key: 60,
        transpose: 0,
        tune_cents: 0.0,
        gain_db: 0.0,
        pan: 0.0,
        start: 0,
        end: frames as u64,
        loop_mode: LoopMode::Off,
        loop_start: 0,
        loop_end: 0,
        crossfade: 0,
        trigger: TriggerMode::OneShot,
        reverse: false,
        ext: atomik_device_sdk::ZoneExt::NONE,
    };
    Arc::new(SampleMap::new(vec![buffer], vec![zone]).unwrap())
}

fn inputs() -> Vec<Vec<f32>> {
    vec![noise(1, FRAMES, 1.0), noise(2, FRAMES, 1.0)]
}

/// The reverb between the host inputs and outputs (mix 1: the wet signal alone).
fn graph_with(map: Option<SampleMapRef>) -> Graph {
    let mut g = Graph::new(&cfg(2, 2));
    let id = g.add_device((convolver::factory().create)());
    assert_eq!(id, ID);
    let mix = convolver::factory()
        .descriptor
        .param_by_key("mix")
        .unwrap()
        .id;
    g.set_param(id, mix, 1.0).unwrap();
    if map.is_some() {
        g.set_device_samples(id, map).unwrap();
    }
    let socket =
        |g: &Graph, key: &str| ep(id, g.descriptor(id).unwrap().socket_by_key(key).unwrap().id);
    for (from, to) in [("in_1", "in_l"), ("in_2", "in_r")] {
        let to = socket(&g, to);
        g.connect(iface(&g, from), to).unwrap();
    }
    for (from, to) in [("out_l", "out_1"), ("out_r", "out_2")] {
        let from = socket(&g, from);
        g.connect(from, iface(&g, to)).unwrap();
    }
    g
}

fn job(input: &[Vec<f32>], block: usize) -> OfflineJob<'_> {
    OfflineJob {
        frames: FRAMES,
        host_block: block,
        notes: &[],
        params: &[],
        inputs: input,
    }
}

fn render(g: Graph, edits: Vec<TimedEdit>, block: usize) -> Vec<Vec<f32>> {
    let input = inputs();
    let (mut e, mut h) = engine_with(cfg(2, 2), 0, None);
    h.submit_plan(g.compile().unwrap()).unwrap();
    render_offline_scripted(&mut e, &mut h, &job(&input, block), edits, |f| {
        assert_no_alloc(f)
    })
}

#[test]
fn every_way_of_loading_an_impulse_gives_the_same_bits() {
    // Short and long, and one beyond the 5 s the device takes (cut as before).
    for frames in [3_000, 48_000, 144_000, 6 * 48_000] {
        let map = ir_map(frames);
        let before_compile = render(graph_with(Some(map.clone())), vec![], 64);
        assert!(
            before_compile[0].iter().any(|v| v.abs() > 0.01),
            "{frames}: the reverb sounds"
        );
        let scripted = render(
            graph_with(None),
            vec![TimedEdit {
                frame: 0,
                edit: HotEdit::Samples {
                    device: ID,
                    map: Some(map.clone()),
                },
            }],
            64,
        );
        assert_eq!(bits(&scripted), bits(&before_compile), "{frames}: scripted");
        let other_block = render(graph_with(Some(map)), vec![], 333);
        assert_eq!(bits(&other_block), bits(&before_compile), "{frames}: block");
    }
}

#[test]
fn the_convolvers_arrive_without_allocation_and_the_old_ones_are_freed_here() {
    let (mut e, mut h) = engine_with(cfg(2, 2), 0, None);
    h.submit_plan(graph_with(None).compile().unwrap()).unwrap();
    let block = noise(3, 64, 1.0);
    let input = vec![block.clone(), block];
    render_block(&mut e, &input, 2, 64);
    assert_eq!(h.collect_garbage(), 0);
    let room = h.control_room();
    h.set_device_samples(ID, Some(ir_map(48_000))).unwrap();
    // The convolvers and the map, in order.
    assert_eq!(room - h.control_room(), 2);
    render_block(&mut e, &input, 2, 64);
    // The smaller pair the device gave up and nothing else (the map it replaced was none).
    assert_eq!(h.collect_garbage(), 1);
    // The same length again, or a shorter impulse, needs no new convolvers.
    let room = h.control_room();
    h.set_device_samples(ID, Some(ir_map(48_000))).unwrap();
    h.set_device_samples(ID, Some(ir_map(3_000))).unwrap();
    assert_eq!(room - h.control_room(), 2);
    for _ in 0..8 {
        render_block(&mut e, &input, 2, 64);
    }
    // The two maps that were replaced, nothing more.
    assert_eq!(h.collect_garbage(), 2);
}
