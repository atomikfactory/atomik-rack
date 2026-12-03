//! Tests of the graintable: the engines (grain, wavetable, live input and its freeze), the mix,
//! pitch, the modulation matrix, per-note expression, voices and stealing, the sample map, the
//! filter, determinism, the allocation guard and the idle skip.

use super::*;
use crate::test_support::{
    IdleRun, SR, assert_bend_range, assert_sustain_pedal, assert_volume_and_expression,
    demo_sample_map, harness, off, on, run_signal, sine, skip_matches_process,
    sweep_params_min_max,
};
use atomik_core::NoteEvent;
use atomik_testkit::harness::DeviceHarness;
use atomik_testkit::no_alloc::assert_no_alloc;
use atomik_testkit::signal::{dominant_frequency, max_step, peak, rms};

const OUT: [&str; 2] = ["out_l", "out_r"];
const INS: [&str; 2] = ["in_l", "in_r"];

fn batches(secs: f64) -> usize {
    (secs * SR / BATCH as f64).ceil() as usize
}

fn synth() -> DeviceHarness {
    harness(Box::new(Graintable::new()))
}

fn set(h: &mut DeviceHarness, params: &[(&str, f32)]) {
    for (k, v) in params {
        h.set_param(k, *v);
    }
}

/// Slot A is a wavetable on the first table, slot B is off, fast envelopes.
fn wavetable_only() -> DeviceHarness {
    let mut h = synth();
    set(
        &mut h,
        &[
            ("slot_a.engine", 2.0),
            ("slot_b.engine", 0.0),
            ("mix", 0.0),
            ("slot_a.position", 0.0),
            ("env.amp.attack", 1.0),
            ("env.amp.release", 5.0),
            ("velocity.amp", 0.0),
        ],
    );
    h
}

/// Slot A plays the live input, slot B is off; regular grains of 60 ms in the middle of a
/// 400 ms window, no spray, no pan spread.
fn live_only() -> DeviceHarness {
    let mut h = synth();
    set(
        &mut h,
        &[
            ("slot_a.engine", 1.0),
            ("slot_a.source", 1.0),
            ("slot_b.engine", 0.0),
            ("slot_a.position", 0.5),
            ("grain.timing", 0.0),
            ("grain.spray", 0.0),
            ("grain.spread", 0.0),
            ("grain.size", 60.0),
            ("grain.density", 40.0),
            ("live.length", 400.0),
            ("env.amp.attack", 1.0),
            ("env.amp.release", 5.0),
            ("velocity.amp", 0.0),
        ],
    );
    h
}

fn render(h: &mut DeviceHarness, secs: f64) -> Vec<f32> {
    h.render(batches(secs), &OUT).remove(0)
}

fn bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|v| v.to_bits()).collect()
}

fn brightness(x: &[f32]) -> f32 {
    let d: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
    rms(&d)
}

#[test]
fn the_descriptor_is_valid_and_the_matrix_is_declared() {
    assert_eq!(DESCRIPTOR.validate(), Ok(()));
    assert_eq!(DESCRIPTOR.params.len(), PARAM_COUNT);
    assert_eq!(MOD_TABLES.validate(&DESCRIPTOR), Ok(()));
    let mut r = atomik_device_sdk::Registry::new();
    crate::register_all(&mut r).unwrap();
    assert!(r.takes_samples("atomik.graintable"));
    assert!(r.mod_tables("atomik.graintable").is_some());
}

#[test]
fn a_new_device_sounds_in_stereo_and_stays_bounded() {
    let mut h = synth();
    h.push_note("notes_in", on(0, 60, 1.0));
    let out = h.render(batches(1.0), &OUT);
    assert!(
        out[0]
            .iter()
            .chain(&out[1])
            .all(|x| x.is_finite() && x.abs() <= 4.0)
    );
    assert!(rms(&out[0]) > 0.01 && rms(&out[1]) > 0.01);
    assert_ne!(out[0], out[1], "the grain spread makes the channels differ");
}

#[test]
fn the_wavetable_engine_follows_the_key() {
    for (key, hz) in [(69u8, 440.0), (57, 220.0), (81, 880.0)] {
        let mut h = wavetable_only();
        h.push_note("notes_in", on(0, key, 1.0));
        let o = render(&mut h, 0.5);
        let f = dominant_frequency(&o[4_800..], SR);
        assert!((f - hz).abs() < hz * 0.01, "key {key}: {f} Hz");
    }
    // The slot's transpose adds to it.
    let mut h = wavetable_only();
    h.set_param("slot_a.transpose", 12.0);
    h.push_note("notes_in", on(0, 57, 1.0));
    let o = render(&mut h, 0.5);
    assert!((dominant_frequency(&o[4_800..], SR) - 440.0).abs() < 4.0);
}

#[test]
fn the_mix_crossfades_between_the_slots() {
    let measure = |mix: f32| {
        let mut h = synth();
        set(
            &mut h,
            &[
                ("slot_a.engine", 2.0),
                ("slot_b.engine", 2.0),
                ("slot_b.transpose", 12.0),
                ("slot_a.position", 0.0),
                ("slot_b.position", 0.0),
                ("env.amp.attack", 1.0),
                ("mix", mix),
            ],
        );
        h.push_note("notes_in", on(0, 57, 1.0));
        let o = render(&mut h, 0.5);
        (dominant_frequency(&o[4_800..], SR), rms(&o[4_800..]))
    };
    let (fa, ra) = measure(0.0);
    let (fb, rb) = measure(1.0);
    assert!((fa - 220.0).abs() < 3.0, "{fa}");
    assert!((fb - 440.0).abs() < 5.0, "{fb}");
    // Each end is one slot at full level.
    assert!(ra > 0.05 && rb > 0.05);
    // The middle has both: more than either alone.
    let (_, rm) = measure(0.5);
    assert!(rm > 1.2 * ra.max(rb), "{rm} against {ra} and {rb}");
    // A slot that is off is silent when the mix leans on it.
    let mut h = wavetable_only();
    h.set_param("mix", 1.0);
    h.push_note("notes_in", on(0, 60, 1.0));
    assert!(peak(&render(&mut h, 0.2)) < 1e-6);
}

#[test]
fn both_engines_off_is_silence() {
    let mut h = synth();
    set(&mut h, &[("slot_a.engine", 0.0), ("slot_b.engine", 0.0)]);
    h.push_note("notes_in", on(0, 60, 1.0));
    assert!(peak(&render(&mut h, 0.2)) < 1e-9);
}

#[test]
fn the_grain_engine_plays_the_sample_at_its_root_and_transposed() {
    let freq = |transpose: f32| {
        let mut h = synth();
        h.load_samples(Some(demo_sample_map()));
        set(
            &mut h,
            &[
                ("slot_b.engine", 0.0),
                ("slot_a.position", 0.5),
                ("slot_a.transpose", transpose),
                ("grain.timing", 0.0),
                ("grain.spray", 0.0),
                ("grain.size", 60.0),
                ("grain.density", 40.0),
                ("env.amp.attack", 1.0),
            ],
        );
        h.push_note("notes_in", on(0, 64, 1.0));
        let o = render(&mut h, 0.6);
        dominant_frequency(&o[9_600..], SR)
    };
    // The first zone is a sine of 37 frames, rooted at key 64.
    let base = freq(0.0);
    assert!((base - SR / 37.0).abs() < 25.0, "{base}");
    let up = freq(12.0);
    assert!((up - 2.0 * SR / 37.0).abs() < 50.0, "{up}");
}

#[test]
fn the_grain_position_picks_the_part_of_the_sample() {
    // The built-in pad changes over its three seconds: two positions sound different.
    let at = |position: f32| {
        let mut h = synth();
        set(
            &mut h,
            &[
                ("slot_b.engine", 0.0),
                ("slot_a.position", position),
                ("grain.spray", 0.0),
                ("grain.timing", 0.0),
                ("env.amp.attack", 1.0),
            ],
        );
        h.push_note("notes_in", on(0, 60, 1.0));
        render(&mut h, 0.5)
    };
    let (a, b) = (at(0.05), at(0.9));
    assert!(rms(&a) > 0.005 && rms(&b) > 0.005);
    assert_ne!(bits(&a), bits(&b));
}

#[test]
fn grain_density_and_size_change_the_texture_not_the_loudness_much() {
    let level = |density: f32, size: f32| {
        let mut h = synth();
        set(
            &mut h,
            &[
                ("slot_b.engine", 0.0),
                ("grain.density", density),
                ("grain.size", size),
                ("env.amp.attack", 1.0),
            ],
        );
        h.push_note("notes_in", on(0, 60, 1.0));
        rms(&render(&mut h, 1.0)[24_000..])
    };
    let (sparse, dense) = (level(10.0, 90.0), level(120.0, 90.0));
    assert!(sparse > 0.003 && dense > 0.003);
    assert!(
        dense / sparse < 4.0 && sparse / dense < 4.0,
        "{sparse} {dense}"
    );
    assert!(level(30.0, 400.0) > 0.003);
}

#[test]
fn a_note_without_a_zone_plays_no_grains_but_the_wavetable_still_sounds() {
    let mut h = synth();
    h.load_samples(Some(demo_sample_map()));
    set(&mut h, &[("slot_b.engine", 0.0), ("env.amp.attack", 1.0)]);
    // Key 90 is outside every zone (60..=68).
    h.push_note("notes_in", on(0, 90, 1.0));
    assert!(peak(&render(&mut h, 0.3)) < 1e-9);
    set(&mut h, &[("slot_a.engine", 2.0)]);
    h.push_note("notes_in", on(0, 91, 1.0));
    assert!(rms(&render(&mut h, 0.3)) > 0.01);
}

#[test]
fn the_live_engine_plays_the_input_back_at_its_pitch() {
    for (key, hz) in [(60u8, 300.0), (72, 600.0)] {
        let mut h = live_only();
        h.push_note("notes_in", on(0, key, 1.0));
        let out = run_signal(&mut h, &INS, sine(300.0, 0.5), batches(1.0), &OUT);
        let f = dominant_frequency(&out[0][24_000..], SR);
        assert!((f - hz).abs() < hz * 0.02, "key {key}: {f} Hz");
    }
}

#[test]
fn the_live_engine_is_silent_without_input_and_a_mono_input_fills_both_sides() {
    let mut h = live_only();
    h.push_note("notes_in", on(0, 60, 1.0));
    assert!(peak(&render(&mut h, 0.5)) < 1e-9);
    // Only the left input is cabled: the right side hears it as well.
    let mut h = live_only();
    h.set_connected("in_l", true);
    h.push_note("notes_in", on(0, 60, 1.0));
    let out = run_signal(&mut h, &["in_l"], sine(300.0, 0.5), batches(0.6), &OUT);
    assert!(rms(&out[0][12_000..]) > 0.01);
    assert!(rms(&out[1][12_000..]) > 0.01);
}

#[test]
fn freeze_holds_what_the_live_window_held() {
    let run = |freeze: bool| {
        let mut h = live_only();
        // 50 grains a second of 6 cycles of 300 Hz each: the repeats of a frozen grain add up.
        h.set_param("grain.density", 50.0);
        h.push_note("notes_in", on(0, 60, 1.0));
        // Half a second of 300 Hz, then the freeze, then most of a second of 1000 Hz.
        run_signal(&mut h, &INS, sine(300.0, 0.5), batches(0.5), &OUT);
        h.set_param("live.freeze", if freeze { 1.0 } else { 0.0 });
        let out = run_signal(&mut h, &INS, sine(1_000.0, 0.5), batches(0.7), &OUT);
        dominant_frequency(&out[0][out[0].len() - 9_600..], SR)
    };
    let frozen = run(true);
    let live = run(false);
    assert!((frozen - 300.0).abs() < 6.0, "frozen: {frozen}");
    assert!((live - 1_000.0).abs() < 20.0, "live: {live}");
}

#[test]
fn a_frozen_window_keeps_sounding_when_the_input_stops() {
    let mut h = live_only();
    h.push_note("notes_in", on(0, 60, 1.0));
    run_signal(&mut h, &INS, sine(300.0, 0.5), batches(0.5), &OUT);
    h.set_param("live.freeze", 1.0);
    // Silence on the inputs for a second.
    for key in INS {
        *h.input_mut(key) = [0.0; BATCH];
    }
    let out = h.render(batches(1.0), &OUT);
    assert!(rms(&out[0][24_000..]) > 0.02);
    // Thawed, the window fills with the silence and the sound goes.
    h.set_param("live.freeze", 0.0);
    let out = h.render(batches(1.0), &OUT);
    assert!(rms(&out[0][out[0].len() - 4_800..]) < 1e-6);
}

#[test]
fn the_live_window_never_reads_past_what_was_written() {
    // A long reversed grain, high up, over a window that has barely filled, on loud noise:
    // nothing non-finite and nothing above the output bound.
    let mut h = live_only();
    set(
        &mut h,
        &[
            ("grain.size", 500.0),
            ("grain.reverse", 0.5),
            ("slot_a.position", 1.0),
        ],
    );
    h.push_note("notes_in", on(0, 84, 1.0));
    let noise = |n: usize| {
        let x = (n as u32)
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let x = (x ^ (x >> 15)).wrapping_mul(2_246_822_519);
        ((x >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 200.0
    };
    let out = run_signal(&mut h, &INS, noise, batches(1.0), &OUT);
    assert!(
        out[0]
            .iter()
            .chain(&out[1])
            .all(|x| x.is_finite() && x.abs() <= 4.0)
    );
}

#[test]
fn a_non_finite_input_is_written_as_silence() {
    let mut h = live_only();
    h.push_note("notes_in", on(0, 60, 1.0));
    let out = run_signal(
        &mut h,
        &INS,
        |n| if n % 7 == 0 { f32::NAN } else { f32::INFINITY },
        batches(0.5),
        &OUT,
    );
    assert!(out[0].iter().chain(&out[1]).all(|x| x.is_finite()));
}

#[test]
fn a_change_under_a_sounding_voice_fades_and_plays_the_new_setting() {
    let mut h = wavetable_only();
    h.push_note("notes_in", on(0, 57, 1.0));
    let before = render(&mut h, 0.3);
    assert!((dominant_frequency(&before[4_800..], SR) - 220.0).abs() < 3.0);
    h.set_param("slot_a.engine", 0.0);
    set(&mut h, &[("slot_b.engine", 2.0), ("mix", 1.0)]);
    let after = render(&mut h, 0.3);
    assert!((dominant_frequency(&after[4_800..], SR) - 220.0).abs() < 3.0);
    // A table change is a fade, not a click: the steepest step stays small between two tables
    // whose first frame is a sine and a triangle.
    let mut h = wavetable_only();
    h.set_param("slot_a.table", 2.0); // sine>saw, frame 0 is a sine
    h.push_note("notes_in", on(0, 45, 1.0));
    render(&mut h, 0.2);
    h.set_param("slot_a.table", 4.0); // triangle>saw, frame 0 is a triangle
    let out = render(&mut h, 0.2);
    assert!(max_step(&out) < 0.2, "{}", max_step(&out));
}

#[test]
fn the_matrix_moves_the_wavetable_position_with_the_velocity() {
    let run = |slot: bool| {
        let mut h = wavetable_only();
        h.set_param("slot_a.table", 2.0); // sine>saw
        if slot {
            h.set_param("internal.mod1_source", 5.0); // velocity
            h.set_param("internal.mod1_target", 1.0); // position A
            h.set_param("mod1_amount", 1.0);
        }
        h.push_note("notes_in", on(0, 45, 1.0));
        render(&mut h, 0.5)
    };
    let plain = run(false);
    let moved = run(true);
    assert!(
        brightness(&moved[9_600..]) > 2.0 * brightness(&plain[9_600..]),
        "the saw end of the table is brighter than the sine"
    );
}

#[test]
fn the_matrix_lfo_to_level_modulates_the_amplitude() {
    let mut h = wavetable_only();
    set(&mut h, &[("lfo1.rate", 4.0), ("lfo1.wave", 0.0)]);
    h.set_param("internal.mod1_source", 3.0); // lfo1
    h.set_param("internal.mod1_target", 7.0); // level
    h.set_param("mod1_amount", 1.0);
    h.push_note("notes_in", on(0, 57, 1.0));
    let o = render(&mut h, 1.0);
    let windows: Vec<f32> = o[4_800..].chunks(2_400).map(rms).collect();
    let (lo, hi) = windows
        .iter()
        .fold((f32::MAX, 0.0f32), |(l, h), &v| (l.min(v), h.max(v)));
    assert!(hi > 3.0 * lo, "{lo} {hi}");
}

#[test]
fn the_matrix_mix_target_blends_the_slots() {
    let mut h = synth();
    set(
        &mut h,
        &[
            ("slot_a.engine", 2.0),
            ("slot_b.engine", 2.0),
            ("slot_b.transpose", 12.0),
            ("slot_a.position", 0.0),
        ],
    );
    h.set_param("internal.mod1_source", 5.0); // velocity
    h.set_param("internal.mod1_target", 8.0); // mix
    h.set_param("mod1_amount", 1.0);
    h.push_note("notes_in", on(0, 57, 1.0));
    let o = render(&mut h, 0.5);
    // Velocity 1 pushes the mix to B alone: 440 Hz.
    assert!((dominant_frequency(&o[4_800..], SR) - 440.0).abs() < 5.0);
}

#[test]
fn a_notes_own_tuning_moves_its_pitch_only() {
    use atomik_core::ExprKind;
    let freq = |tuning: f32, key: u8| {
        let mut h = wavetable_only();
        h.push_note("notes_in", on(0, 57, 1.0));
        h.push_note(
            "notes_in",
            NoteEvent {
                offset: 1,
                kind: NoteKind::NoteExpr {
                    key,
                    kind: ExprKind::Tuning,
                    value: tuning,
                },
            },
        );
        let o = render(&mut h, 0.5);
        dominant_frequency(&o[4_800..], SR)
    };
    assert!((freq(12.0, 57) - 440.0).abs() < 5.0);
    assert!(
        (freq(12.0, 58) - 220.0).abs() < 3.0,
        "another key is not touched"
    );
}

#[test]
fn a_notes_pressure_raises_the_gain() {
    use atomik_core::ExprKind;
    let level = |pressure: f32| {
        let mut h = wavetable_only();
        h.push_note("notes_in", on(0, 57, 1.0));
        h.push_note(
            "notes_in",
            NoteEvent {
                offset: 1,
                kind: NoteKind::NoteExpr {
                    key: 57,
                    kind: ExprKind::Pressure,
                    value: pressure,
                },
            },
        );
        rms(&render(&mut h, 0.5)[9_600..])
    };
    assert!(level(1.0) > 1.8 * level(0.0));
}

#[test]
fn the_filter_darkens_the_sound() {
    let level = |filter: f32| {
        let mut h = wavetable_only();
        set(
            &mut h,
            &[("filter.enabled", filter), ("filter.cutoff", 300.0)],
        );
        h.push_note("notes_in", on(0, 45, 1.0));
        brightness(&render(&mut h, 0.5)[9_600..])
    };
    assert!(level(0.0) > 3.0 * level(1.0));
}

#[test]
fn a_voice_that_finds_none_free_steals_the_oldest() {
    let mut h = wavetable_only();
    h.set_param("voices", 1.0);
    h.push_note("notes_in", on(0, 57, 1.0));
    render(&mut h, 0.2);
    h.push_note("notes_in", on(0, 69, 1.0));
    let o = render(&mut h, 0.4);
    // The first note fades in 2 ms; the second is alone afterwards.
    let f = dominant_frequency(&o[4_800..], SR);
    assert!((f - 440.0).abs() < 5.0, "{f}");
    assert!(o.iter().all(|x| x.is_finite() && x.abs() <= 4.0));
}

#[test]
fn several_notes_sound_at_once() {
    let mut h = wavetable_only();
    for key in [57, 61, 64] {
        h.push_note("notes_in", on(0, key, 1.0));
    }
    let chord = rms(&render(&mut h, 0.5)[9_600..]);
    let mut h = wavetable_only();
    h.push_note("notes_in", on(0, 57, 1.0));
    let one = rms(&render(&mut h, 0.5)[9_600..]);
    assert!(chord > 1.4 * one, "{chord} {one}");
}

#[test]
fn a_released_note_goes_quiet() {
    let mut h = wavetable_only();
    h.push_note("notes_in", on(0, 57, 1.0));
    render(&mut h, 0.2);
    h.push_note("notes_in", off(0, 57));
    let o = render(&mut h, 0.3);
    assert!(peak(&o[o.len() - 2_400..]) < 1e-6);
}

#[test]
fn swapping_the_sample_map_under_a_note_is_safe_and_allocation_free() {
    let mut h = synth();
    h.load_samples(Some(demo_sample_map()));
    set(&mut h, &[("slot_b.engine", 0.0), ("env.amp.attack", 1.0)]);
    h.push_note("notes_in", on(0, 64, 1.0));
    render(&mut h, 0.2);
    // A new map: the voice's zone is gone with its buffer, so it drains in 5 ms.
    let map = demo_sample_map();
    let handed = assert_no_alloc(|| h.device_mut().swap_samples(Some(map)));
    drop(handed);
    let o = render(&mut h, 0.3);
    assert!(o.iter().all(|x| x.is_finite() && x.abs() <= 4.0));
    // No map at all: the built-in source again, a new note sounds.
    drop(assert_no_alloc(|| h.device_mut().swap_samples(None)));
    h.push_note("notes_in", on(0, 60, 1.0));
    assert!(rms(&render(&mut h, 0.3)) > 0.003);
}

#[test]
fn the_same_notes_give_the_same_bits_and_a_reset_restores_them() {
    let play = |h: &mut DeviceHarness| {
        h.push_note("notes_in", on(0, 60, 0.9));
        h.push_note("notes_in", on(40, 67, 0.7));
        render(h, 0.5)
    };
    let mut a = synth();
    a.set_param("mix", 0.4);
    let first = play(&mut a);
    let mut b = synth();
    b.set_param("mix", 0.4);
    assert_eq!(bits(&first), bits(&play(&mut b)));
    a.device_mut().reset();
    assert_eq!(bits(&first), bits(&play(&mut a)));
}

#[test]
fn the_sweep_of_every_param_stays_finite_and_allocation_free() {
    let mut h = synth();
    h.push_note("notes_in", on(0, 60, 1.0));
    sweep_params_min_max(&mut h, &DESCRIPTOR);
}

#[test]
fn any_engine_pair_is_bounded_with_loud_input() {
    for a in 0..5 {
        for b in 0..5 {
            let mut h = synth();
            set(
                &mut h,
                &[
                    ("slot_a.engine", a as f32),
                    ("slot_b.engine", b as f32),
                    ("slot_a.source", (b % 2) as f32),
                    ("slot_b.source", (a % 2) as f32),
                    ("mix", 0.5),
                    ("filter.enabled", 1.0),
                    ("filter.resonance", 1.0),
                    ("pitch.random", 1_200.0),
                    ("grain.reverse", 0.5),
                    ("grain.density", 200.0),
                    ("grain.size", 500.0),
                ],
            );
            for key in [24u8, 60, 108] {
                h.push_note("notes_in", on(0, key, 1.0));
            }
            let out = run_signal(&mut h, &INS, |n| ((n % 50) as f32 - 25.0) * 4.0, 400, &OUT);
            assert!(
                out[0]
                    .iter()
                    .chain(&out[1])
                    .all(|x| x.is_finite() && x.abs() <= 4.0),
                "engines {a} {b}"
            );
        }
    }
}

#[test]
fn the_instrument_contracts_hold() {
    let make = || {
        let mut h = wavetable_only();
        set(
            &mut h,
            &[
                ("env.amp.attack", 0.5),
                ("env.amp.release", 2.0),
                ("env.amp.sustain", 1.0),
            ],
        );
        h
    };
    assert_sustain_pedal(make, &OUT, 57);
    assert_volume_and_expression(make, &OUT, 57);
    assert_bend_range(make, &OUT, 57);
}

#[test]
fn the_param_path_and_reset_do_not_allocate() {
    let mut h = live_only();
    h.push_note("notes_in", on(0, 60, 1.0));
    render(&mut h, 0.1);
    assert_no_alloc(|| {
        h.device_mut().set_param(ParamId(P_FREEZE), 1.0);
        h.device_mut().set_param(ParamId(P_FREEZE), 0.0);
        h.device_mut().reset();
    });
}

fn idle_make(engine: f32) -> DeviceHarness {
    let mut h = synth();
    set(
        &mut h,
        &[
            ("slot_a.engine", engine),
            ("slot_a.source", 1.0),
            ("slot_b.engine", 2.0),
            ("env.amp.release", 20.0),
        ],
    );
    h
}

#[test]
fn a_skipped_stretch_leaves_the_device_as_processing_it_would() {
    let edit = |n: usize, h: &mut DeviceHarness| {
        if n == 30 {
            h.push_note("notes_in", on(5, 60, 1.0));
            true
        } else if n == 60 {
            h.push_note("notes_in", off(0, 60));
            true
        } else if n == 400 {
            h.set_param("live.freeze", 1.0);
            true
        } else if n == 700 {
            h.set_param("live.freeze", 0.0);
            h.push_note("notes_in", on(0, 64, 1.0));
            true
        } else {
            false
        }
    };
    for engine in [1.0, 3.0, 4.0] {
        let skipped = skip_matches_process(
            &|| idle_make(engine),
            &IdleRun {
                ins: &INS,
                outs: &OUT,
                batches: 900,
                sound: &|n| (10..25).contains(&n) || (300..320).contains(&n),
                edit: &edit,
            },
        );
        assert!(skipped > 100, "engine {engine}: {skipped}");
    }
}

#[test]
fn the_lfo_shortcut_changes_no_bit() {
    use crate::shortcuts::{Shortcut, taken, with_full};
    let run = || {
        let mut h = synth();
        set(
            &mut h,
            &[
                ("lfo1.rate", 7.3),
                ("lfo2.rate", 3_000.0),
                ("env.amp.release", 5.0),
            ],
        );
        h.set_param("internal.mod1_source", 3.0);
        h.set_param("internal.mod1_target", 1.0);
        h.set_param("mod1_amount", 0.5);
        let mut all = Vec::new();
        for n in 0..300 {
            if n == 20 {
                h.push_note("notes_in", on(36, 60, 0.8));
            }
            if n == 60 {
                h.push_note("notes_in", off(3, 60));
            }
            h.process();
            all.extend_from_slice(&bits(h.output("out_l")));
        }
        all
    };
    taken(Shortcut::Lfo);
    let shortcut = run();
    assert!(taken(Shortcut::Lfo) > 0);
    let full = with_full(run);
    assert_eq!(taken(Shortcut::Lfo), 0);
    assert_eq!(shortcut, full);
}

/// Slot A plays the live input with the engine `engine` (3 spectral, 4 pitch sync), slot B is off.
fn live_engine(engine: f32) -> DeviceHarness {
    let mut h = live_only();
    set(
        &mut h,
        &[("slot_a.engine", engine), ("grain.density", 50.0)],
    );
    h
}

/// A voiced tone: three harmonics of `hz`.
fn voiced(hz: f64) -> impl Fn(usize) -> f32 {
    move |n| {
        let p = std::f64::consts::TAU * hz * n as f64 / SR;
        (0.4 * p.sin() + 0.25 * (2.0 * p).sin() + 0.15 * (3.0 * p).sin()) as f32
    }
}

#[test]
fn the_spectral_engine_plays_the_spectrum_of_the_input_at_the_key_s_pitch() {
    for (key, hz) in [(60u8, 300.0), (72, 600.0), (48, 150.0)] {
        let mut h = live_engine(3.0);
        h.push_note("notes_in", on(0, key, 1.0));
        let out = run_signal(&mut h, &INS, sine(300.0, 0.5), batches(1.2), &OUT);
        let tail = &out[0][out[0].len() - 9_600..];
        assert!(rms(tail) > 0.05, "key {key}: {}", rms(tail));
        let f = dominant_frequency(tail, SR);
        assert!((f - hz).abs() < hz * 0.03, "key {key}: {f} Hz");
    }
}

#[test]
fn the_spectral_shift_adds_hertz_and_the_blur_spreads_the_sound() {
    let play = |shift: f32, blur: f32| {
        let mut h = live_engine(3.0);
        set(
            &mut h,
            &[("spectral.shift", shift), ("spectral.blur", blur)],
        );
        h.push_note("notes_in", on(0, 60, 1.0));
        let out = run_signal(&mut h, &INS, sine(300.0, 0.5), batches(1.2), &OUT);
        out[0][out[0].len() - 9_600..].to_vec()
    };
    // 750 Hz is sixteen bins of the 1024 point frame at 48 kHz.
    let shifted = play(750.0, 0.0);
    let f = dominant_frequency(&shifted, SR);
    assert!((f - 1_050.0).abs() < 25.0, "{f}");
    let sharp = play(0.0, 0.0);
    let blurred = play(0.0, 1.0);
    // The same tone is less pure with the blur: more of its energy off the peak.
    let off_peak = |x: &[f32]| {
        let spectrum = atomik_testkit::signal::magnitude_spectrum(x);
        let k = (300.0 / (SR / x.len() as f64)) as usize;
        let near: f64 = spectrum[k - 3..=k + 3].iter().map(|v| v * v).sum();
        let all: f64 = spectrum.iter().map(|v| v * v).sum();
        1.0 - near / all
    };
    assert!(off_peak(&blurred) > 3.0 * off_peak(&sharp));
}

#[test]
fn the_spectral_engine_plays_a_sample_and_the_built_in_source() {
    let mut h = synth();
    set(
        &mut h,
        &[
            ("slot_a.engine", 3.0),
            ("slot_b.engine", 0.0),
            ("slot_a.position", 0.3),
            ("env.amp.attack", 1.0),
        ],
    );
    h.push_note("notes_in", on(0, 60, 1.0));
    let o = render(&mut h, 1.0);
    assert!(rms(&o[24_000..]) > 0.01);
    assert!(o.iter().all(|x| x.is_finite() && x.abs() <= 4.0));
    // The demo sample map: the first zone is a sine of 37 frames.
    let mut h = synth();
    h.load_samples(Some(demo_sample_map()));
    set(
        &mut h,
        &[
            ("slot_a.engine", 3.0),
            ("slot_b.engine", 0.0),
            ("slot_a.position", 0.5),
            ("env.amp.attack", 1.0),
        ],
    );
    h.push_note("notes_in", on(0, 64, 1.0));
    let o = render(&mut h, 0.8);
    let f = dominant_frequency(&o[14_400..], SR);
    assert!((f - SR / 37.0).abs() < 40.0, "{f}");
}

#[test]
fn the_pitch_synchronous_engine_follows_the_key_from_the_source_s_pitch() {
    // 200 Hz at middle C; a fifth above plays at 200 x 2^(7/12), the octave at 400 and a minor third
    // below at 168 (an octave below the grains no longer overlap and the source's own partials show).
    for (key, hz) in [(60u8, 200.0), (67, 299.66), (72, 400.0), (57, 168.18)] {
        let mut h = live_engine(4.0);
        set(&mut h, &[("psync.range", 1.0)]);
        h.push_note("notes_in", on(0, key, 1.0));
        let out = run_signal(&mut h, &INS, voiced(200.0), batches(1.2), &OUT);
        let tail = &out[0][out[0].len() - 9_600..];
        assert!(rms(tail) > 0.05, "key {key}: {}", rms(tail));
        let f = dominant_frequency(tail, SR);
        assert!((f - hz).abs() < hz * 0.03, "key {key}: {f} Hz");
    }
}

#[test]
fn the_pitch_synchronous_engine_keeps_the_pitch_while_scanning() {
    let mut h = live_engine(4.0);
    set(&mut h, &[("grain.scan", 2.0), ("grain.spray", 0.3)]);
    h.push_note("notes_in", on(0, 60, 1.0));
    let out = run_signal(&mut h, &INS, voiced(200.0), batches(1.5), &OUT);
    for window in out[0][24_000..].chunks(9_600).take(3) {
        let f = dominant_frequency(window, SR);
        assert!((f - 200.0).abs() < 8.0, "{f} Hz");
    }
}

#[test]
fn the_pitch_synchronous_engine_is_quiet_for_silence_and_bounded_for_noise() {
    let mut h = live_engine(4.0);
    h.push_note("notes_in", on(0, 60, 1.0));
    assert!(peak(&render(&mut h, 0.5)) < 1e-6);
    let noise = |n: usize| {
        let x = (n as u32).wrapping_mul(2_654_435_761) ^ (n as u32 >> 5);
        (x >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    };
    let out = run_signal(&mut h, &INS, noise, batches(1.0), &OUT);
    assert!(out[0].iter().all(|x| x.is_finite() && x.abs() <= 4.0));
}

#[test]
fn the_spectral_and_synchronous_engines_are_deterministic() {
    for engine in [3.0, 4.0] {
        let run = || {
            let mut h = live_engine(engine);
            h.push_note("notes_in", on(0, 64, 0.8));
            let out = run_signal(&mut h, &INS, voiced(180.0), batches(0.6), &OUT);
            bits(&out[0])
        };
        assert_eq!(run(), run(), "engine {engine}");
    }
}

// ------------------------------------------------------------------ the panel's live peaks

/// The bins the device's tap holds, oldest first (at most `n`).
fn bins(h: &mut DeviceHarness, n: usize) -> Vec<f32> {
    let tap = h.device_mut().scope_tap().expect("a tap");
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    let (got, _) = tap.read_latest(&mut l, &mut r);
    l.truncate(got);
    l
}

#[test]
fn the_tap_is_written_only_while_the_interface_says_it_is_live() {
    let mut h = synth();
    let tap = h.device_mut().scope_tap().expect("a tap");
    assert!(!tap.has_ring(), "no ring until somebody asks");
    run_signal(&mut h, &INS, sine(300.0, 0.5), batches(0.2), &OUT);
    assert_eq!(tap.head(), 0, "a tap nobody looks at is not written");
    tap.set_live(true);
    run_signal(&mut h, &INS, sine(300.0, 0.5), batches(0.2), &OUT);
    // 0.2 s of 8 ms bins.
    let got = bins(&mut h, 64);
    assert!(
        (24..=26).contains(&got.len()),
        "{} bins for 0.2 s of input",
        got.len()
    );
    assert!(got.iter().all(|p| (*p - 0.5).abs() < 0.02), "{got:?}");
    // Not observed: nothing more is written.
    let head = tap.head();
    tap.set_observed(false);
    run_signal(&mut h, &INS, sine(300.0, 0.5), batches(0.1), &OUT);
    assert_eq!(tap.head(), head);
    tap.set_observed(true);
    run_signal(&mut h, &INS, sine(300.0, 0.5), batches(0.1), &OUT);
    assert!(tap.head() > head);
}

#[test]
fn the_bins_follow_the_loudness_and_stop_while_the_input_is_frozen() {
    let mut h = live_only();
    let tap = h.device_mut().scope_tap().expect("a tap");
    tap.set_live(true);
    run_signal(&mut h, &INS, |_| 0.25, batches(0.1), &OUT);
    run_signal(&mut h, &INS, |_| 0.75, batches(0.1), &OUT);
    let got = bins(&mut h, 64);
    let (quiet, loud) = (got[2], got[got.len() - 2]);
    assert!(
        (quiet - 0.25).abs() < 0.01 && (loud - 0.75).abs() < 0.01,
        "{got:?}"
    );
    h.set_param("live.freeze", 1.0);
    let head = tap.head();
    run_signal(&mut h, &INS, |_| 0.1, batches(0.2), &OUT);
    assert_eq!(tap.head(), head, "a frozen input writes no bins");
    h.set_param("live.freeze", 0.0);
    run_signal(&mut h, &INS, |_| 0.1, batches(0.2), &OUT);
    assert!(tap.head() > head);
}

#[test]
fn the_live_peaks_do_not_allocate_once_the_ring_is_made() {
    let mut h = live_only();
    h.device_mut().scope_tap().expect("a tap").set_live(true);
    // `process` runs under the allocation guard: a bin written per 8 ms must not allocate.
    run_signal(&mut h, &INS, sine(200.0, 0.5), batches(0.5), &OUT);
    assert!(!bins(&mut h, 8).is_empty());
    // Skipped stretches write bins too, from the idle path.
    assert_no_alloc(|| h.device_mut().idle_advance(4_800));
}

#[test]
fn the_peaks_leave_the_audio_untouched() {
    let run = |live: bool| {
        let mut h = live_only();
        h.device_mut().scope_tap().expect("a tap").set_live(live);
        h.push_note("notes_in", on(0, 60, 1.0));
        let out = run_signal(&mut h, &INS, sine(220.0, 0.5), batches(0.4), &OUT);
        bits(&out[0])
    };
    assert_eq!(run(false), run(true));
}
