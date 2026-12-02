//! The six-operator FM synth bounced through the real build path (an inline patch: a bell-like
//! stack with a multi-stage envelope, a chord and a bass note).
//!
//! * it sounds, stays finite and bounded, in stereo (the keys are spread);
//! * it is bit-identical at every host block size, under the allocation guard, so the control
//!   step and the envelopes do not depend on how the host cuts the render;
//! * the same patch bounced twice is identical;
//! * the multi-stage envelope changes the sound (a swell against a plain attack);
//! * every algorithm bounces finite and within the output bound.
atomik_testkit::install_alloc_guard!();

use atomik_engine::{OfflineJob, render_offline_with};
use atomik_render::build::build;
use atomik_render::patch::Patch;
use atomik_testkit::no_alloc::assert_no_alloc;

const FRAMES: usize = 3 * 48_000;

/// A chord and a low note on a three-stack routing with feedback, rate scaling and a swell.
fn patch_text(extra: &str) -> String {
    format!(
        r#"{{
  "format": "atomik-patch", "version": 1, "sample_rate": 48000, "tempo_bpm": 120, "seed": 7,
  "length_beats": 6, "output_channels": 2,
  "devices": [
    {{ "id": "fm", "type": "atomik.fm6-synth", "params": {{
        "algorithm": 1, "feedback": 0.3, "spread": 0.6,
        "op1.level": 0.8, "op2.level": 0.5, "op2.coarse": 3, "op3.level": 0.4, "op3.coarse": 2,
        "op4.level": 0.7, "op5.level": 0.4, "op5.coarse": 4, "op6.level": 0.3, "op6.coarse": 1,
        "op2.rate_scale": 0.5, "op5.velocity": 0.8, "op4.key_scale": 0.4,
        "op1.t2": 900, "op1.l2": 0.6, "op1.l3": 0.4, "op3.l1": 0.3, "op3.t1": 400
        {extra} }} }}
  ],
  "cables": [
    {{ "from": "fm:out_l", "to": "interface:out_1" }}, {{ "from": "fm:out_r", "to": "interface:out_2" }}
  ],
  "notes": [
    {{ "device": "fm", "socket": "notes_in", "at_beats": 0, "length_beats": 2, "key": 48, "velocity": 0.8 }},
    {{ "device": "fm", "socket": "notes_in", "at_beats": 0.5, "length_beats": 2, "key": 64, "velocity": 0.6 }},
    {{ "device": "fm", "socket": "notes_in", "at_beats": 0.5, "length_beats": 2, "key": 67, "velocity": 0.9 }},
    {{ "device": "fm", "socket": "notes_in", "at_beats": 3, "length_beats": 1, "key": 84, "velocity": 1.0 }}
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
    let (l, r) = channels(&bounce(&patch_text(""), 64));
    assert!(l.iter().chain(&r).all(|s| s.is_finite() && s.abs() < 4.0));
    assert!(rms(&l) > 0.02 && rms(&r) > 0.02, "{} {}", rms(&l), rms(&r));
    assert_ne!(l, r, "the key spread makes the channels differ");
}

#[test]
fn the_patch_is_bit_identical_for_every_host_block() {
    let text = patch_text("");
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
    let text = patch_text("");
    assert!(bounce(&text, 64) == bounce(&text, 64));
}

#[test]
fn the_multi_stage_envelope_changes_the_sound() {
    let plain = bounce(&patch_text(""), 64);
    let swell = bounce(&patch_text(r#", "op1.l1": 0.3, "op1.t1": 600"#), 64);
    assert_ne!(plain, swell);
    // Operator 1 alone never rises past 0.3 in the first 100 ms, so the chord is softer there.
    let (a, _) = channels(&plain);
    let (b, _) = channels(&swell);
    assert!(rms(&b[..4_800]) < rms(&a[..4_800]));
}

#[test]
fn every_algorithm_bounces_finite_and_bounded() {
    for algorithm in 0..12 {
        let text = patch_text(&format!(r#", "algorithm": {algorithm}, "feedback": 1"#));
        let (l, r) = channels(&bounce(&text, 64));
        assert!(
            l.iter().chain(&r).all(|s| s.is_finite() && s.abs() < 4.0),
            "algorithm {algorithm}"
        );
        assert!(rms(&l) > 0.005, "algorithm {algorithm}");
    }
}
