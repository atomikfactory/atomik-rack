//! A device patched into the echo's feedback loop (`loop_send_*` to the device, the device to
//! `loop_return_*`) builds as a legal patch, bounces the same bits at every host block size with
//! the allocation guard on, and changes the sound; an echo with nothing cabled to its jacks
//! bounces what it did before.
atomik_testkit::install_alloc_guard!();

use atomik_engine::{OfflineJob, render_offline_with};
use atomik_render::build::{BuildOptions, build_with};
use atomik_render::default_registry;
use atomik_render::patch::Patch;
use atomik_testkit::no_alloc::assert_no_alloc;

/// A short synth phrase through an echo of 200 ms (`feedback` 0.6), optionally with a gain tool
/// (-6 dB) or a low-pass in the loop.
fn patch(in_loop: Option<&str>) -> String {
    let synth = r#"{"id": "s", "type": "atomik.poly-synth",
        "params": {"osc1.wave": 1, "osc.mix": 0.0, "voices": 1, "filter.cutoff": 12000,
                   "env.amp.attack": 2, "env.amp.decay": 100, "env.amp.sustain": 0.0,
                   "env.amp.release": 20}}"#;
    let echo = r#"{"id": "e", "type": "atomik.echo",
        "params": {"time.mode": 0, "time.ms": 200, "feedback": 0.6, "mix": 0.5}}"#;
    let mut devices = vec![synth.to_owned(), echo.to_owned()];
    let mut cables = vec![
        r#"{"from": "s:out_l", "to": "e:in_l"}"#.to_owned(),
        r#"{"from": "s:out_r", "to": "e:in_r"}"#.to_owned(),
        r#"{"from": "e:out_l", "to": "interface:out_1"}"#.to_owned(),
        r#"{"from": "e:out_r", "to": "interface:out_2"}"#.to_owned(),
    ];
    if let Some(device) = in_loop {
        devices.push(device.to_owned());
        for side in ["l", "r"] {
            cables.push(format!(
                r#"{{"from": "e:loop_send_{side}", "to": "x:in_{side}"}}"#
            ));
            cables.push(format!(
                r#"{{"from": "x:out_{side}", "to": "e:loop_return_{side}"}}"#
            ));
        }
    }
    format!(
        r#"{{"format": "atomik-patch", "version": 1, "sample_rate": 48000, "tempo_bpm": 120,
            "seed": 3, "length_beats": 8, "output_channels": 2,
            "devices": [{}], "cables": [{}],
            "notes": [{{"device": "s", "socket": "notes_in", "at_beats": 0, "length_beats": 0.5,
                        "key": 57, "velocity": 0.9}}]}}"#,
        devices.join(","),
        cables.join(",")
    )
}

fn render(json: &str, host_block: usize) -> Vec<Vec<f32>> {
    let patch = Patch::from_json(json).unwrap_or_else(|e| panic!("{e}\n{json}"));
    let built = build_with(&patch, &default_registry(), &BuildOptions::default()).unwrap();
    let job = OfflineJob {
        frames: built.frames,
        host_block,
        notes: &built.notes,
        params: &[],
        inputs: &[],
    };
    render_offline_with(built.plan, built.config, &job, |r| assert_no_alloc(r))
}

const GAIN: &str = r#"{"id": "x", "type": "atomik.gain-tool", "params": {"gain": -6}}"#;
const FILTER: &str = r#"{"id": "x", "type": "atomik.auto-filter",
    "params": {"cutoff": 700, "depth": 0.0, "rate": 1, "resonance": 0.1}}"#;

fn same_bits(a: &[Vec<f32>], b: &[Vec<f32>]) -> bool {
    a.iter().zip(b).all(|(p, q)| {
        p.len() == q.len() && p.iter().zip(q).all(|(x, y)| x.to_bits() == y.to_bits())
    })
}

#[test]
fn a_device_in_the_loop_is_a_legal_patch_and_changes_the_repeats() {
    let plain = render(&patch(None), 64);
    for device in [GAIN, FILTER] {
        let looped = render(&patch(Some(device)), 64);
        assert!(looped.iter().flatten().all(|x| x.is_finite()));
        // The first repeat is the same (the loop is not in it yet); later ones are not.
        let first = 9_600 + 4_000; // 200 ms is 9600 frames
        let early = plain[0][..first]
            .iter()
            .zip(&looped[0][..first])
            .all(|(a, b)| (a - b).abs() < 1e-6);
        let at = plain[0][..first]
            .iter()
            .zip(&looped[0][..first])
            .position(|(a, b)| (a - b).abs() >= 1e-6);
        assert!(
            early,
            "no touch of the loop before the second repeat: first difference at {at:?}"
        );
        let late = plain[0][first + 2_000..]
            .iter()
            .zip(&looped[0][first + 2_000..])
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(late > 1e-3, "the device is in the loop ({late})");
    }
}

#[test]
fn the_loop_bounces_the_same_bits_at_every_host_block_size() {
    for device in [GAIN, FILTER] {
        let json = patch(Some(device));
        let a = render(&json, 64);
        for block in [333, 1024] {
            assert!(same_bits(&a, &render(&json, block)), "block {block}");
        }
    }
}
