//! The graintable bounced through the real build path (an inline patch: a poly synth plays a
//! drone that is cabled to the graintable's audio input, the graintable plays a live-input grain
//! slot against a wavetable slot, a chord and a bass note).
//!
//! * it sounds, stays finite and bounded, in stereo;
//! * it is bit-identical at every host block size, under the allocation guard, so the control
//!   step, the grain clocks and the live ring do not depend on how the host cuts the render;
//! * the same patch bounced twice is identical;
//! * the live slot plays the cabled input (without the cable it is silent) and the freeze holds
//!   the window of the moment it is set at;
//! * every pair of engines bounces finite and within the output bound.
atomik_testkit::install_alloc_guard!();

use atomik_engine::{OfflineJob, render_offline_with};
use atomik_render::build::build;
use atomik_render::patch::Patch;
use atomik_testkit::no_alloc::assert_no_alloc;

const FRAMES: usize = 3 * 48_000;

/// A drone on the synth feeds the graintable's inputs (when `cabled`); the graintable plays a
/// chord and a bass note, slot A live and slot B a wavetable unless `extra` says otherwise.
fn patch_text(cabled: bool, extra: &str) -> String {
    let cables = if cabled {
        r#"{ "from": "src:out_l", "to": "gt:in_l" }, { "from": "src:out_r", "to": "gt:in_r" },"#
    } else {
        ""
    };
    format!(
        r#"{{
  "format": "atomik-patch", "version": 1, "sample_rate": 48000, "tempo_bpm": 120, "seed": 7,
  "length_beats": 6, "output_channels": 2,
  "devices": [
    {{ "id": "src", "type": "atomik.poly-synth", "params": {{ "master.level": -6 }} }},
    {{ "id": "gt", "type": "atomik.graintable", "params": {{
        "slot_a.engine": 1, "slot_a.source": 1, "slot_b.engine": 2, "mix": 0.5, "slot_a.position": 0.6, "grain.size": 70,
        "grain.density": 30, "live.length": 600, "slot_b.table": 5, "slot_b.position": 0.4,
        "env.amp.attack": 20, "env.amp.release": 300
        {extra} }} }}
  ],
  "cables": [
    {cables}
    {{ "from": "gt:out_l", "to": "interface:out_1" }}, {{ "from": "gt:out_r", "to": "interface:out_2" }}
  ],
  "notes": [
    {{ "device": "src", "socket": "notes_in", "at_beats": 0, "length_beats": 6, "key": 57, "velocity": 0.8 }},
    {{ "device": "gt", "socket": "notes_in", "at_beats": 1, "length_beats": 2, "key": 48, "velocity": 0.8 }},
    {{ "device": "gt", "socket": "notes_in", "at_beats": 1.5, "length_beats": 2, "key": 64, "velocity": 0.6 }},
    {{ "device": "gt", "socket": "notes_in", "at_beats": 1.5, "length_beats": 2, "key": 67, "velocity": 0.9 }},
    {{ "device": "gt", "socket": "notes_in", "at_beats": 4, "length_beats": 1, "key": 36, "velocity": 1.0 }}
  ]
}}"#
    )
}

/// Renders the first `FRAMES` frames of `text` at `host_block`, under the guard.
fn bounce(text: &str, host_block: usize) -> Vec<Vec<u32>> {
    let patch = Patch::from_json(text).unwrap();
    let built = build(&patch, &atomik_render::default_registry()).unwrap();
    assert!(built.warnings.is_empty(), "{:?}", built.warnings);
    let job = OfflineJob {
        frames: FRAMES,
        host_block,
        notes: &built.notes,
        params: &[],
        inputs: &[],
    };
    render_offline_with(built.plan, built.config, &job, |f| assert_no_alloc(f))
        .iter()
        .map(|ch| ch.iter().map(|s| s.to_bits()).collect())
        .collect()
}

fn channels(out: &[Vec<u32>]) -> (Vec<f32>, Vec<f32>) {
    let f = |c: usize| -> Vec<f32> { out[c].iter().map(|b| f32::from_bits(*b)).collect() };
    (f(0), f(1))
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn the_patch_sounds_in_stereo_and_stays_bounded() {
    let (l, r) = channels(&bounce(&patch_text(true, ""), 64));
    assert!(l.iter().chain(&r).all(|s| s.is_finite() && s.abs() <= 4.0));
    assert!(rms(&l) > 0.01 && rms(&r) > 0.01, "{} {}", rms(&l), rms(&r));
    assert_ne!(l, r, "the grain spread makes the channels differ");
}

#[test]
fn the_patch_is_bit_identical_for_every_host_block() {
    let text = patch_text(true, "");
    let reference = bounce(&text, 1);
    for block in [7, 63, 64, 65, 100, 512, 4096] {
        assert!(
            bounce(&text, block) == reference,
            "host block {block} differs from host block 1"
        );
    }
}

#[test]
fn the_same_patch_twice_is_identical() {
    let text = patch_text(true, "");
    assert!(bounce(&text, 64) == bounce(&text, 64));
}

#[test]
fn the_live_slot_plays_the_cabled_input() {
    // Slot A alone: the live slot is the only sound.
    let only_live = r#", "mix": 0"#;
    let (cabled, _) = channels(&bounce(&patch_text(true, only_live), 64));
    let (bare, _) = channels(&bounce(&patch_text(false, only_live), 64));
    assert!(rms(&cabled) > 0.01, "{}", rms(&cabled));
    assert!(rms(&bare) < 1e-6, "{}", rms(&bare));
}

#[test]
fn the_freeze_holds_the_window() {
    // The synth's note ends at the sixth beat; a freeze set before the graintable's notes keeps
    // what the drone had written, so the frozen patch differs from the live one.
    let only_live = r#", "mix": 0"#;
    let live = bounce(&patch_text(true, only_live), 64);
    let frozen = bounce(
        &patch_text(true, &format!(r#"{only_live}, "live.freeze": 1"#)),
        64,
    );
    assert_ne!(live, frozen);
    // Frozen at the very start, the ring held nothing: silence from the live slot.
    let (l, _) = channels(&frozen);
    assert!(rms(&l) < 1e-6, "{}", rms(&l));
}

#[test]
fn every_pair_of_engines_bounces_finite_and_bounded() {
    for a in 0..5 {
        for b in 0..5 {
            let text = patch_text(
                true,
                &format!(r#", "slot_a.engine": {a}, "slot_b.engine": {b}"#),
            );
            let (l, r) = channels(&bounce(&text, 64));
            assert!(
                l.iter().chain(&r).all(|s| s.is_finite() && s.abs() <= 4.0),
                "engines {a} {b}"
            );
        }
    }
}
