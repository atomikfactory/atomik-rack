//! A switched-off interface channel: an input reads silence and an output sends silence, whatever
//! the device sends and the rack cables; the others pass as before, for any host block size. The
//! switches only change how the host channels are copied, so the render does not allocate.
atomik_testkit::install_alloc_guard!();

mod common;

use atomik_core::ChannelsOff;
use atomik_engine::{Graph, new_engine};
use common::*;

fn ramp(n: usize, scale: f32) -> Vec<f32> {
    (0..n).map(|i| (i as f32 + 1.0) * scale).collect()
}

/// Two inputs crossed to two outputs, with `off` set on the config.
fn crossed(off: ChannelsOff, block: usize) -> (Vec<Vec<f32>>, Vec<Vec<f32>>, usize) {
    let mut c = cfg(2, 2);
    c.channels_off = off;
    let mut g = Graph::new(&c);
    g.connect(iface(&g, "in_1"), iface(&g, "out_2")).unwrap();
    g.connect(iface(&g, "in_2"), iface(&g, "out_1")).unwrap();
    let (mut engine, mut handle) = new_engine(c);
    handle.submit_plan(g.compile().unwrap()).unwrap();
    let input = vec![ramp(1000, 1e-3), ramp(1000, -1e-3)];
    let out = render_blocks(&mut engine, &input, 2, 1000, block);
    let latency = engine.latency_frames() as usize;
    (input, out, latency)
}

#[test]
fn nothing_off_passes_every_channel() {
    let (input, out, latency) = crossed(ChannelsOff::NONE, 100);
    assert_close(&out[1][latency..], &input[0][..1000 - latency], 0.0);
    assert_close(&out[0][latency..], &input[1][..1000 - latency], 0.0);
}

#[test]
fn a_switched_off_input_reads_silence_for_any_block_size() {
    for block in [1, 63, 64, 65, 333, 1000] {
        let off = ChannelsOff {
            inputs: 0b01,
            outputs: 0,
        };
        let (input, out, latency) = crossed(off, block);
        // Input 1 feeds output 2: silent. Input 2 feeds output 1: untouched.
        assert!(out[1].iter().all(|s| s.to_bits() == 0), "block {block}");
        assert_close(&out[0][latency..], &input[1][..1000 - latency], 0.0);
    }
}

#[test]
fn a_switched_off_output_sends_silence_for_any_block_size() {
    for block in [1, 63, 64, 65, 333, 1000] {
        let off = ChannelsOff {
            inputs: 0,
            outputs: 0b01,
        };
        let (input, out, latency) = crossed(off, block);
        // Output 1 is off: silent. Output 2 still carries input 1.
        assert!(out[0].iter().all(|s| s.to_bits() == 0), "block {block}");
        assert_close(&out[1][latency..], &input[0][..1000 - latency], 0.0);
    }
}

#[test]
fn an_off_channel_beyond_the_channel_count_changes_nothing() {
    let off = ChannelsOff {
        inputs: 1 << 40,
        outputs: 1 << 63,
    };
    let (input, out, latency) = crossed(off, 64);
    assert_close(&out[1][latency..], &input[0][..1000 - latency], 0.0);
    assert_close(&out[0][latency..], &input[1][..1000 - latency], 0.0);
}

#[test]
fn one_input_cabled_to_two_outputs_stays_on_the_output_that_is_on() {
    let mut c = cfg(2, 2);
    c.channels_off = ChannelsOff {
        inputs: 0,
        outputs: 0b10,
    };
    let mut g = Graph::new(&c);
    g.connect(iface(&g, "in_1"), iface(&g, "out_1")).unwrap();
    g.connect(iface(&g, "in_1"), iface(&g, "out_2")).unwrap();
    let (mut engine, mut handle) = new_engine(c);
    handle.submit_plan(g.compile().unwrap()).unwrap();
    let input = vec![vec![0.5; 512], vec![0.0; 512]];
    let out = render_blocks(&mut engine, &input, 2, 512, 128);
    assert!(out[0][256..].iter().all(|s| (*s - 0.5).abs() < 1e-6));
    assert!(out[1].iter().all(|s| s.to_bits() == 0));
}
