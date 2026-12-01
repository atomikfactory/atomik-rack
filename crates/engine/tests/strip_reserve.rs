//! Memory a device asks for later (`Device::reserver`, `Device::install_spare`): a channel strip
//! starts with latency lines of 100 ms and gets longer ones, made off the audio thread, before a
//! `latency.adjust` that needs them is applied. Every path that sets the param reaches the same
//! bits (the graph before compile, the offline job's params, an insert with params, a scripted
//! edit, an automation lane), the delay is exact, and the lines a strip gives up come back to the
//! handle and are freed by `collect_garbage`, never on the audio thread (every render runs under
//! `assert_no_alloc`).
atomik_testkit::install_alloc_guard!();

mod common;

use atomik_core::{PPQ, ParamId, Ticks};
use atomik_devices::channel;
use atomik_engine::{
    DeviceInstanceId, Graph, OfflineJob, SongAutomation, SongCurve, SongInput, SongPoint,
    SongTrack, compile_song, render_offline_scripted, try_render_offline_song,
};
use atomik_testkit::no_alloc::assert_no_alloc;
use common::hot::Rig;
use common::song::tempo;
use common::*;

/// The adjust under test: well beyond the 4 800 samples a strip starts with.
const DELAY: usize = 20_000;
/// Frames of noise fed in; the rest of the render is silence, so the delayed copy ends in it.
const SIGNAL: usize = 6_000;
const FRAMES: usize = DELAY + SIGNAL + 1_000;
const ID: DeviceInstanceId = DeviceInstanceId(1);

fn latency_param() -> ParamId {
    channel::factory()
        .descriptor
        .param_by_key("latency.adjust")
        .unwrap()
        .id
}

/// Two channels of deterministic noise for the first `SIGNAL` frames, then silence.
fn inputs() -> Vec<Vec<f32>> {
    let mut s = 0x2545_f491_u32;
    (0..2)
        .map(|_| {
            (0..FRAMES)
                .map(|n| {
                    s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    if n < SIGNAL {
                        (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
                    } else {
                        0.0
                    }
                })
                .collect()
        })
        .collect()
}

fn job<'a>(
    input: &'a [Vec<f32>],
    params: &'a [(DeviceInstanceId, ParamId, f32)],
    block: usize,
) -> OfflineJob<'a> {
    OfflineJob {
        frames: FRAMES,
        host_block: block,
        notes: &[],
        params,
        inputs: input,
    }
}

/// A strip between the host inputs and outputs, as a graph with `adjust` set before compile.
fn graph_with(adjust: Option<f32>) -> Graph {
    let mut g = Graph::new(&cfg(2, 2));
    let id = g.add_device((channel::factory().create)());
    assert_eq!(id, ID);
    if let Some(v) = adjust {
        g.set_param(id, latency_param(), v).unwrap();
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

/// The strip put in by a scripted edit, with `params`, wired the same way.
fn rig_with(params: &[(&str, f32)]) -> Rig {
    let mut rig = Rig::new(&cfg(2, 2));
    let id = rig.insert(0, 1, channel::factory(), params);
    rig.connect((Graph::INTERFACE, "in_1"), (id, "in_l"));
    rig.connect((Graph::INTERFACE, "in_2"), (id, "in_r"));
    rig.wire_outputs(id, "out_1", "out_2");
    rig.route(0);
    rig
}

fn render_plan(
    g: Graph,
    params: &[(DeviceInstanceId, ParamId, f32)],
    block: usize,
) -> Vec<Vec<f32>> {
    let input = inputs();
    let (mut e, mut h) = engine_with(cfg(2, 2), 0, None);
    h.submit_plan(g.compile().unwrap()).unwrap();
    render_offline_scripted(&mut e, &mut h, &job(&input, params, block), vec![], |f| {
        assert_no_alloc(f)
    })
}

fn render_rig(rig: Rig, block: usize) -> Vec<Vec<f32>> {
    let input = inputs();
    let (mut e, mut h) = engine_with(cfg(2, 2), 0, None);
    render_offline_scripted(&mut e, &mut h, &job(&input, &[], block), rig.edits, |f| {
        assert_no_alloc(f)
    })
}

/// `out[n + DELAY]` is `reference[n]` bit for bit, and what comes before is silence.
fn assert_delayed(out: &[Vec<f32>], reference: &[Vec<f32>]) {
    for (o, r) in out.iter().zip(reference) {
        assert!(
            o[..DELAY].iter().all(|v| *v == 0.0),
            "silent before the delay"
        );
        let same = (0..FRAMES - DELAY).all(|n| o[n + DELAY].to_bits() == r[n].to_bits());
        assert!(
            same,
            "the strip's output, delayed by exactly {DELAY} samples"
        );
        assert!(
            r[..SIGNAL].iter().any(|v| v.abs() > 0.01),
            "the reference sounds"
        );
    }
}

#[test]
fn a_long_adjust_set_before_compile_delays_exactly_and_equals_every_other_path() {
    let reference = render_plan(graph_with(None), &[], 64);
    let graph = render_plan(graph_with(Some(DELAY as f32)), &[], 64);
    assert_delayed(&graph, &reference);
    // The offline job's params go through the handle before the first batch.
    let job_params = render_plan(graph_with(None), &[(ID, latency_param(), DELAY as f32)], 64);
    assert_eq!(bits(&job_params), bits(&graph), "job params");
    // An insert with the value among its initial params.
    let inserted = render_rig(rig_with(&[("latency.adjust", DELAY as f32)]), 64);
    assert_eq!(bits(&inserted), bits(&graph), "insert");
    // A scripted edit at the first batch.
    let mut rig = rig_with(&[]);
    rig.param(0, ID, "latency.adjust", DELAY as f32);
    let scripted = render_rig(rig, 64);
    assert_eq!(bits(&scripted), bits(&graph), "scripted edit");
    // The host block size changes nothing.
    let other_block = render_plan(graph_with(Some(DELAY as f32)), &[], 333);
    assert_eq!(bits(&other_block), bits(&graph), "block size");
}

#[test]
fn an_adjust_raised_while_playing_gets_its_line_first_and_starts_silent() {
    const AT: usize = 3_008;
    let reference = render_plan(graph_with(None), &[], 64);
    let mut rig = rig_with(&[]);
    rig.param(AT as u64, ID, "latency.adjust", DELAY as f32);
    let out = render_rig(rig, 64);
    for (o, r) in out.iter().zip(&reference) {
        // Until the edit the strip is untouched.
        assert_eq!(bits(&[o[..AT].to_vec()]), bits(&[r[..AT].to_vec()]));
        // The line that grew starts silent: nothing comes out until a sample written after the
        // edit has gone round, then the input from the edit on, delayed.
        assert!(o[AT..AT + DELAY].iter().all(|v| *v == 0.0));
        let same = (AT..FRAMES - DELAY).all(|n| o[n + DELAY].to_bits() == r[n].to_bits());
        assert!(same, "the input after the edit, delayed by exactly {DELAY}");
    }
}

#[test]
fn an_automation_lane_beyond_the_start_reserve_gets_its_line_ahead_of_the_song() {
    let input = inputs();
    let reference = render_plan(graph_with(None), &[], 64);
    let (mut e, mut h) = engine_with(cfg(2, 2), 0, None);
    h.submit_plan(graph_with(None).compile().unwrap()).unwrap();
    let point = |tick: i64, value: f32| SongPoint {
        tick: Ticks(tick),
        value,
        curve: SongCurve::Step,
    };
    let song = SongInput {
        harmony: Default::default(),
        tracks: vec![SongTrack {
            device: ID,
            notes_socket: atomik_device_sdk::SocketId(0),
            notes: Vec::new(),
            automation: vec![SongAutomation {
                param: latency_param(),
                points: vec![point(0, 0.0), point(PPQ / 16, DELAY as f32)],
            }],
            chase: true,
            controllers: Vec::new(),
            expression: Vec::new(),
        }],
        tempo: tempo(&[(0, 120.0)]),
        meter: vec![atomik_core::MeterEvent::new(1, 4, 4)],
        audio: Vec::new(),
        assets: Vec::new(),
    };
    let song = compile_song(&song).unwrap();
    // The lane raises the adjust a little after the start, while the noise still plays.
    let at = song.song_frame(Ticks(PPQ / 16), 48_000.0) as usize;
    assert!(at > 0 && at < SIGNAL, "{at}");
    let out = try_render_offline_song(&mut e, &mut h, &job(&input, &[], 64), song, vec![], |f| {
        assert_no_alloc(f)
    })
    .unwrap();
    for (o, r) in out.iter().zip(&reference) {
        let first = (at / 64 + 1) * 64;
        let same = (first..FRAMES - DELAY).all(|n| o[n + DELAY].to_bits() == r[n].to_bits());
        assert!(
            same,
            "the input after the lane's value is applied, delayed by {DELAY}"
        );
        assert!(
            o[first + DELAY..first + DELAY + 100]
                .iter()
                .any(|v| *v != 0.0)
        );
    }
}

/// The first frame in `out` that sounds.
fn onset(out: &[f32]) -> Option<usize> {
    out.iter().position(|v| v.abs() > 1e-3)
}

#[test]
fn the_larger_line_arrives_without_allocation_and_the_old_one_is_freed_off_the_audio_thread() {
    let (mut e, mut h) = engine_with(cfg(2, 2), 0, None);
    h.submit_plan(graph_with(None).compile().unwrap()).unwrap();
    let silence = vec![vec![0.0f32; 64]; 2];
    render_block(&mut e, &silence, 2, 64);
    assert_eq!(h.collect_garbage(), 0);
    let room = h.control_room();
    h.set_param(ID, latency_param(), DELAY as f32).unwrap();
    // The memory and the change travel together through the control queue, in order.
    assert_eq!(room - h.control_room(), 2);
    render_block(&mut e, &silence, 2, 64);
    // The two lines the strip gave up come back as one item, dropped here.
    assert_eq!(h.collect_garbage(), 1);
    // An impulse after the hand-off comes out DELAY samples later.
    let mut impulse = silence.clone();
    impulse[0][0] = 1.0;
    impulse[1][0] = 1.0;
    let mut first = onset(&render_block(&mut e, &impulse, 2, 64)[0]);
    let mut seen = 0;
    while first.is_none() && seen < DELAY + 256 {
        seen += 64;
        first = onset(&render_block(&mut e, &silence, 2, 64)[0]).map(|i| i + seen);
    }
    // (The engine itself holds the host signal for its own latency, which a live render does not
    // compensate.)
    assert_eq!(first, Some(DELAY + e.latency_frames() as usize));
    // The same value again, or a shorter one, asks for nothing.
    let room = h.control_room();
    h.set_param(ID, latency_param(), DELAY as f32).unwrap();
    h.set_param(ID, latency_param(), 100.0).unwrap();
    assert_eq!(room, h.control_room());
    render_block(&mut e, &silence, 2, 64);
    assert_eq!(h.collect_garbage(), 0);
}

#[test]
fn a_negative_adjust_and_a_short_one_ask_for_nothing() {
    let (mut e, mut h) = engine_with(cfg(2, 2), 0, None);
    h.submit_plan(graph_with(None).compile().unwrap()).unwrap();
    let room = h.control_room();
    for v in [-480_000.0, -1.0, 0.0, 4_800.0, f32::NAN] {
        h.set_param(ID, latency_param(), v).unwrap();
    }
    assert_eq!(room, h.control_room());
    let silence = vec![vec![0.0f32; 64]; 2];
    render_block(&mut e, &silence, 2, 64);
    assert_eq!(h.collect_garbage(), 0);
}
