//! The Wavetable Synth's morph between two tables, bounced through the real build path (an inline
//! patch).
//!
//! * a patch that never heard of the morph (no morph or second-table params) and one that sets
//!   a second table at a morph of 0 bounce the same bits, so old patches sound as they did;
//! * a morph above 0 changes the sound, and the mod envelope and the LFO can sweep it;
//! * the morph is bit-identical at every host block size, under the allocation guard;
//! * the same patch twice is identical.
atomik_testkit::install_alloc_guard!();

use atomik_engine::{OfflineJob, render_offline_with};
use atomik_render::build::build;
use atomik_render::patch::Patch;
use atomik_testkit::no_alloc::assert_no_alloc;

const FRAMES: usize = 2 * 48_000;

/// A chord on two oscillators; `extra` adds params (the morph).
fn patch_text(extra: &str) -> String {
    format!(
        r#"{{
  "format": "atomik-patch", "version": 1, "sample_rate": 48000, "tempo_bpm": 120, "seed": 5,
  "length_beats": 4, "output_channels": 2,
  "devices": [
    {{ "id": "wt", "type": "atomik.wavetable-synth", "params": {{
        "osc1.table": 2, "osc1.position": 0.4, "osc2.table": 5, "osc2.position": 0.2,
        "unison.voices": 3, "filter.cutoff": 6000, "env.mod.to_pos1": 0.2
        {extra} }} }}
  ],
  "cables": [
    {{ "from": "wt:out_l", "to": "interface:out_1" }}, {{ "from": "wt:out_r", "to": "interface:out_2" }}
  ],
  "notes": [
    {{ "device": "wt", "socket": "notes_in", "at_beats": 0, "length_beats": 2, "key": 48, "velocity": 0.8 }},
    {{ "device": "wt", "socket": "notes_in", "at_beats": 0, "length_beats": 2, "key": 60, "velocity": 0.7 }},
    {{ "device": "wt", "socket": "notes_in", "at_beats": 1, "length_beats": 2, "key": 67, "velocity": 0.9 }}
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

#[test]
fn a_morph_of_zero_bounces_the_bits_of_a_patch_without_the_morph() {
    let plain = bounce(&patch_text(""), 64);
    let zero = bounce(
        &patch_text(
            r#", "osc1.table_b": 9, "osc1.morph": 0, "osc2.table_b": 3, "osc2.morph": 0, "table.frames": 0"#,
        ),
        64,
    );
    assert!(plain == zero, "a morph of 0 must not change a bit");
}

#[test]
fn a_morph_above_zero_changes_the_sound_and_the_envelope_and_lfo_sweep_it() {
    let plain = bounce(&patch_text(""), 64);
    let fixed = bounce(&patch_text(r#", "osc1.table_b": 9, "osc1.morph": 0.6"#), 64);
    assert_ne!(plain, fixed);
    let swept = bounce(
        &patch_text(
            r#", "osc1.table_b": 9, "env.mod.to_morph1": 0.8, "lfo.to_morph1": 0.3, "lfo.rate": 3"#,
        ),
        64,
    );
    assert_ne!(swept, plain);
    assert_ne!(swept, fixed);
    let finite = |out: &[Vec<u32>]| {
        out.iter()
            .flatten()
            .all(|b| f32::from_bits(*b).is_finite() && f32::from_bits(*b).abs() < 4.0)
    };
    assert!(finite(&fixed) && finite(&swept));
}

#[test]
fn the_morph_is_bit_identical_for_every_host_block() {
    let text = patch_text(
        r#", "osc1.table_b": 9, "osc1.morph": 0.5, "env.mod.to_morph1": 0.4, "lfo.to_morph2": 0.5, "osc2.table_b": 11, "osc2.morph": 0.3"#,
    );
    let reference = bounce(&text, 1);
    for block in [7, 63, 64, 65, 100, 512, 4096] {
        assert!(
            bounce(&text, block) == reference,
            "host block {block} differs from host block 1"
        );
    }
    assert!(bounce(&text, 64) == bounce(&text, 64));
}
