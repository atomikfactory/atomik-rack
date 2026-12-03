//! Physical Model bounced through the real build path (an inline patch: a poly synth plays a drone
//! that is cabled to the physical model's audio input, the physical model plays a chord and a bass
//! note on one resonator and exciter pair).
//!
//! * it sounds, stays finite and bounded, in stereo;
//! * it is bit-identical at every host block size, under the allocation guard, so the control
//!   step, the voices' noise and the bow do not depend on how the host cuts the render;
//! * the same patch bounced twice is identical;
//! * the input exciter plays the cabled input (without the cable it is silent);
//! * every pair of resonator and exciter bounces finite and within the output bound, and the
//!   bowed and blown pairs hold their note.
atomik_testkit::install_alloc_guard!();

use atomik_engine::{OfflineJob, render_offline_with};
use atomik_render::build::build;
use atomik_render::patch::Patch;
use atomik_testkit::no_alloc::assert_no_alloc;

const FRAMES: usize = 3 * 48_000;

/// A drone on the synth feeds the physical model's inputs (when `cabled`); the model plays a
/// chord and a bass note with `model` and `exciter`, and `extra` more params.
fn patch_text(cabled: bool, model: u32, exciter: u32, extra: &str) -> String {
    let cables = if cabled {
        r#"{ "from": "src:out_l", "to": "pm:in_l" }, { "from": "src:out_r", "to": "pm:in_r" },"#
    } else {
        ""
    };
    format!(
        r#"{{
  "format": "atomik-patch", "version": 1, "sample_rate": 48000, "tempo_bpm": 120, "seed": 7,
  "length_beats": 6, "output_channels": 2,
  "devices": [
    {{ "id": "src", "type": "atomik.poly-synth", "params": {{ "master.level": -6 }} }},
    {{ "id": "pm", "type": "atomik.physical", "params": {{
        "model": {model}, "exciter": {exciter}, "res.release": 400, "exc.attack": 30,
        "body": 1, "body.mix": 0.5
        {extra} }} }}
  ],
  "cables": [
    {cables}
    {{ "from": "pm:out_l", "to": "interface:out_1" }}, {{ "from": "pm:out_r", "to": "interface:out_2" }}
  ],
  "notes": [
    {{ "device": "src", "socket": "notes_in", "at_beats": 0, "length_beats": 6, "key": 57, "velocity": 0.8 }},
    {{ "device": "pm", "socket": "notes_in", "at_beats": 1, "length_beats": 2, "key": 48, "velocity": 0.8 }},
    {{ "device": "pm", "socket": "notes_in", "at_beats": 1.5, "length_beats": 2, "key": 64, "velocity": 0.6 }},
    {{ "device": "pm", "socket": "notes_in", "at_beats": 1.5, "length_beats": 2, "key": 67, "velocity": 0.9 }},
    {{ "device": "pm", "socket": "notes_in", "at_beats": 4, "length_beats": 1, "key": 36, "velocity": 1.0 }}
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
    let (l, r) = channels(&bounce(&patch_text(true, 0, 0, ""), 64));
    assert!(l.iter().chain(&r).all(|s| s.is_finite() && s.abs() <= 4.0));
    assert!(rms(&l) > 0.01 && rms(&r) > 0.01, "{} {}", rms(&l), rms(&r));
    assert_ne!(l, r, "the keys are spread across the channels");
}

#[test]
fn the_patch_is_bit_identical_for_every_host_block() {
    // A plucked string, a bowed bar, a blown reed and a struck tube, so that every kind of
    // resonator and of exciter that keeps state between samples is cut at the host blocks.
    for (model, exciter) in [(0, 0), (1, 2), (2, 3), (2, 1), (0, 4)] {
        let text = patch_text(true, model, exciter, "");
        let reference = bounce(&text, 1);
        for block in [7, 63, 64, 65, 100, 512, 4096] {
            assert!(
                bounce(&text, block) == reference,
                "model {model} exciter {exciter}: host block {block} differs from host block 1"
            );
        }
    }
}

#[test]
fn the_same_patch_twice_is_identical() {
    let text = patch_text(true, 2, 3, "");
    assert!(bounce(&text, 64) == bounce(&text, 64));
}

#[test]
fn the_input_exciter_plays_the_cabled_input() {
    for model in 0..3 {
        let (cabled, _) = channels(&bounce(&patch_text(true, model, 4, ""), 64));
        let (bare, _) = channels(&bounce(&patch_text(false, model, 4, ""), 64));
        assert!(rms(&cabled) > 0.005, "model {model}: {}", rms(&cabled));
        assert!(rms(&bare) < 1e-6, "model {model}: {}", rms(&bare));
    }
}

#[test]
fn every_pair_of_resonator_and_exciter_bounces_finite_and_bounded() {
    for model in 0..3 {
        for exciter in 0..5 {
            let (l, r) = channels(&bounce(&patch_text(true, model, exciter, ""), 64));
            assert!(
                l.iter().chain(&r).all(|s| s.is_finite() && s.abs() <= 4.0),
                "model {model} exciter {exciter}"
            );
            assert!(rms(&l) > 0.003, "model {model} exciter {exciter}: silent");
        }
    }
}

#[test]
fn a_bow_and_a_breath_hold_their_note_while_it_is_held() {
    // The chord is held from beat 1.5 to 3.5 (frames 36,000 to 84,000 at 120 BPM): the level in
    // the middle of it is about the level at the start of the hold.
    for (model, exciter) in [(0, 2), (2, 3), (2, 2)] {
        let (l, _) = channels(&bounce(&patch_text(false, model, exciter, ""), 64));
        let early = rms(&l[40_000..52_000]);
        let late = rms(&l[66_000..78_000]);
        assert!(early > 0.01, "model {model} exciter {exciter}: {early}");
        assert!(
            late > 0.5 * early,
            "model {model} exciter {exciter}: {late} against {early}"
        );
    }
}
