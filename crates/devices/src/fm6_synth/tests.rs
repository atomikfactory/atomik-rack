//! Tests of the six-operator FM synth: the descriptor, frequencies, the routings, the
//! four-stage envelopes, scaling, voices, the mono modes, the controller messages, idle skipping
//! and bounds.

use super::*;
use crate::test_support::{
    IdleRun, SR, assert_bend_range, assert_keys, assert_sustain_pedal,
    assert_volume_and_expression, harness, off, on, skip_matches_process, sweep_params_min_max,
};
use atomik_core::NoteEvent;
use atomik_testkit::harness::DeviceHarness;
use atomik_testkit::no_alloc::assert_no_alloc;
use atomik_testkit::signal::{dominant_frequency, magnitude_spectrum, peak, rms};

const OUT: [&str; 2] = ["out_l", "out_r"];

fn synth() -> DeviceHarness {
    harness(Box::new(Fm6Synth::new()))
}

fn seconds(s: f64) -> usize {
    (s * SR / BATCH as f64).ceil() as usize
}

/// A neutral patch: the algorithm, the operators at `levels` and `coarse` ratios, flat
/// envelopes (level 1 held, a 0.5 ms attack, a 100 ms release), no velocity, scaling,
/// feedback, LFO, pitch envelope or wheel, master level 0 dB.
fn patch(h: &mut DeviceHarness, algorithm: usize, levels: [f32; 6], coarse: [f32; 6]) {
    h.set_param("algorithm", algorithm as f32);
    h.set_param("feedback", 0.0);
    h.set_param("index", 1.0);
    h.set_param("wheel.to_index", 0.0);
    h.set_param("master.level", 0.0);
    for n in 0..OPERATORS {
        let k = |f: &str| format!("op{}.{f}", n + 1);
        h.set_param(&k("fixed"), 0.0);
        h.set_param(&k("coarse"), coarse[n]);
        h.set_param(&k("fine"), 0.0);
        h.set_param(&k("detune"), 0.0);
        h.set_param(&k("level"), levels[n]);
        h.set_param(&k("velocity"), 0.0);
        h.set_param(&k("key_scale"), 0.0);
        h.set_param(&k("rate_scale"), 0.0);
        for (i, l) in [1.0, 1.0, 1.0, 0.0].into_iter().enumerate() {
            h.set_param(&k(&format!("l{}", i + 1)), l);
        }
        for (i, t) in [0.5, 1.0, 1.0, 100.0].into_iter().enumerate() {
            h.set_param(&k(&format!("t{}", i + 1)), t);
        }
    }
}

/// One operator alone: a sine at the key, at full level.
fn pure(h: &mut DeviceHarness) {
    patch(h, 0, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0], [1.0; 6]);
}

fn freq_of(setup: impl Fn(&mut DeviceHarness), key: u8) -> f64 {
    let mut h = synth();
    pure(&mut h);
    setup(&mut h);
    h.push_note("notes_in", on(0, key, 1.0));
    let o = h.render(seconds(1.0), &OUT);
    dominant_frequency(&o[0][4_800..4_800 + 32_768], SR)
}

fn brightness(x: &[f32]) -> f32 {
    let d: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
    rms(&d)
}

// -------------------------------------------------------------------------------- descriptor

#[test]
fn descriptor_validates_and_ids_are_the_indices() {
    assert_eq!(DESCRIPTOR.validate(), Ok(()));
    assert_eq!(DESCRIPTOR.type_id, "atomik.fm6-synth");
    assert_eq!(DESCRIPTOR.kind, DeviceKind::Instrument);
    assert_eq!(PARAMS.len(), 3 + OPERATORS * OP_FIELDS + 18 + OPERATORS);
    for (i, p) in DESCRIPTOR.params.iter().enumerate() {
        assert_eq!(p.id.0 as usize, i, "{}", p.key);
    }
    let sockets: Vec<&str> = DESCRIPTOR.sockets.iter().map(|s| s.key).collect();
    assert_eq!(
        sockets,
        [
            "notes_in",
            "pitch_cv_in",
            "index_cv_in",
            "level_cv_in",
            "pan_cv_in",
            "out_l",
            "out_r",
            "lfo_cv_out"
        ]
    );
    let keys: Vec<&str> = DESCRIPTOR.params.iter().map(|p| p.key).collect();
    assert_eq!(
        &keys[..5],
        &["algorithm", "feedback", "index", "op1.fixed", "op1.coarse"]
    );
    assert_eq!(keys[op_param_id(5, F_TIME_1 + 3) as usize], "op6.t4");
    assert_eq!(keys[P_BEND_RANGE as usize], "bend.range");
    assert_eq!(keys[keys.len() - 1], "op6.on");
    assert_keys(&DESCRIPTOR, &keys, &sockets);
}

#[test]
fn the_algorithms_only_route_downwards_and_have_a_carrier() {
    for (n, a) in ALGORITHMS.iter().enumerate() {
        assert_ne!(a.carriers, 0, "{n}");
        for (op, mask) in a.mods.iter().enumerate() {
            // Only operators of a higher index modulate an operator.
            assert_eq!(mask & ((1u8 << (op + 1)) - 1), 0, "algorithm {n} op {op}");
        }
        for op in 0..OPERATORS {
            let modulates = a.mods.iter().any(|m| m >> op & 1 == 1);
            assert!(
                modulates || a.is_carrier(op),
                "algorithm {n}: op {} is dead",
                op + 1
            );
        }
    }
    assert_eq!(algorithm(0).carrier_count(), 1);
    assert_eq!(algorithm(3).carrier_count(), 6);
    assert_eq!(algorithm(99).name, ALGORITHMS[ALGORITHM_COUNT - 1].name);
}

#[test]
fn the_init_patch_sounds_and_stays_bounded() {
    let mut h = synth();
    h.push_note("notes_in", on(0, 60, 0.8));
    let o = h.render(seconds(1.0), &OUT);
    assert!(rms(&o[0]) > 0.02, "{}", rms(&o[0]));
    assert!(peak(&o[0]) < 4.0);
    // No spread: both channels are the same signal.
    assert_eq!(o[0], o[1]);
}

// ------------------------------------------------------------------------------- frequencies

#[test]
fn key_69_is_440_hz_and_the_ratio_steps_are_exact() {
    assert!((freq_of(|_| {}, 69) - 440.0).abs() < 0.5);
    assert!((freq_of(|_| {}, 57) - 220.0).abs() < 0.5);
    assert!((freq_of(|h| h.set_param("op1.coarse", 0.0), 69) - 220.0).abs() < 0.5);
    assert!((freq_of(|h| h.set_param("op1.coarse", 3.0), 57) - 660.0).abs() < 0.5);
    let f = |h: &mut DeviceHarness| {
        h.set_param("op1.coarse", 3.0);
        h.set_param("op1.fine", 0.5);
    };
    assert!((freq_of(f, 57) - 770.0).abs() < 1.0);
}

#[test]
fn a_fixed_operator_ignores_the_key() {
    let fixed = |h: &mut DeviceHarness| {
        h.set_param("op1.fixed", 1.0);
        h.set_param("op1.coarse", 24.0);
    };
    // 10^(24/8) = 1000 Hz at any key.
    for key in [36u8, 69, 96] {
        let f = freq_of(fixed, key);
        assert!((f - 1_000.0).abs() < 1.5, "key {key}: {f}");
    }
}

#[test]
fn detune_is_in_cents() {
    let base = freq_of(|_| {}, 69);
    let up = freq_of(|h| h.set_param("op1.detune", 50.0), 69);
    assert!((up / base - 2f64.powf(50.0 / 1_200.0)).abs() < 1e-3, "{up}");
}

// --------------------------------------------------------------------------------- routings

/// The spectrum of one second of key 57 (220 Hz) from 32768 samples.
fn spectrum_of(setup: impl Fn(&mut DeviceHarness)) -> Vec<f64> {
    let mut h = synth();
    setup(&mut h);
    h.push_note("notes_in", on(0, 57, 1.0));
    let o = h.render(seconds(1.0), &OUT);
    magnitude_spectrum(&o[0][4_800..4_800 + 32_768])
}

fn bin_of(hz: f64) -> usize {
    (hz * 32_768.0 / SR).round() as usize
}

fn energy_near(spec: &[f64], hz: f64) -> f64 {
    let b = bin_of(hz);
    spec[b - 2..=b + 2].iter().cloned().fold(0.0, f64::max)
}

#[test]
fn a_modulator_makes_sidebands_and_a_stack_goes_through_the_chain() {
    let ratios = [1.0, 3.0, 1.0, 1.0, 1.0, 1.0];
    // Algorithm 0: op2 (ratio 3) modulates op1: sidebands at 220 + 660 and 220 - 440 (folded).
    let spec = spectrum_of(|h| patch(h, 0, [1.0, 0.5, 0.0, 0.0, 0.0, 0.0], ratios));
    assert!(energy_near(&spec, 880.0) > 0.05 * energy_near(&spec, 220.0));
    // The same operators with no routing between them are two plain tones.
    let plain = spectrum_of(|h| patch(h, 3, [1.0, 0.5, 0.0, 0.0, 0.0, 0.0], ratios));
    assert!(energy_near(&plain, 880.0) < 0.001 * energy_near(&plain, 220.0));
    assert!(energy_near(&plain, 660.0) > 0.2 * energy_near(&plain, 220.0));
    // Operator 6 reaches operator 1 only through the chain: operator 5 at level 0 passes nothing.
    let chain = spectrum_of(|h| {
        patch(
            h,
            0,
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0, 1.0, 1.0, 2.0],
        )
    });
    assert!(energy_near(&chain, 440.0) < 0.001 * energy_near(&chain, 220.0));
}

#[test]
fn every_algorithm_sounds_and_the_carrier_sum_stays_bounded() {
    for a in 0..ALGORITHM_COUNT {
        let mut h = synth();
        patch(&mut h, a, [0.8; 6], [1.0, 2.0, 3.0, 1.0, 2.0, 1.0]);
        h.set_param("feedback", 1.0);
        h.push_note("notes_in", on(0, 48, 1.0));
        h.push_note("notes_in", on(0, 55, 1.0));
        let o = h.render(seconds(0.5), &OUT);
        assert!(o[0].iter().all(|s| s.is_finite() && s.abs() < 4.0), "{a}");
        assert!(rms(&o[0]) > 0.01, "algorithm {a}");
    }
}

#[test]
fn feedback_adds_harmonics_to_operator_six() {
    let render = |feedback: f32| {
        let mut h = synth();
        patch(&mut h, 3, [0.0, 0.0, 0.0, 0.0, 0.0, 1.0], [1.0; 6]);
        h.set_param("feedback", feedback);
        h.push_note("notes_in", on(0, 57, 1.0));
        h.render(seconds(0.5), &OUT).remove(0)
    };
    let (plain, fb) = (render(0.0), render(0.8));
    assert!(brightness(&fb[4_800..]) > 1.5 * brightness(&plain[4_800..]));
}

#[test]
fn an_operator_switched_off_is_silent_and_switching_it_on_again_restores_it() {
    let render = |off_op: Option<usize>| {
        let mut h = synth();
        patch(
            &mut h,
            0,
            [1.0, 0.8, 0.0, 0.0, 0.0, 0.0],
            [1.0, 2.0, 1.0, 1.0, 1.0, 1.0],
        );
        if let Some(op) = off_op {
            h.set_param(&format!("op{}.on", op + 1), 0.0);
        }
        h.push_note("notes_in", on(0, 57, 1.0));
        h.render(seconds(0.3), &OUT).remove(0)
    };
    let (plain, carrier_off, modulator_off) = (render(None), render(Some(0)), render(Some(1)));
    assert!(rms(&plain) > 0.01);
    assert!(rms(&carrier_off) < 1e-6, "the carrier is off");
    // Without its modulator the carrier is a plain sine: duller than the modulated tone.
    assert!(brightness(&modulator_off[4_800..]) < brightness(&plain[4_800..]));
    // The switches default to on, so a patch that never sets them sounds as before.
    assert!(
        DESCRIPTOR.params[P_OP_ON as usize..]
            .iter()
            .all(|p| p.default.to_bits() == 1.0f32.to_bits())
    );
}

#[test]
fn the_index_scales_the_modulation_and_zero_removes_it() {
    let bright = |index: f32| {
        let mut h = synth();
        patch(
            &mut h,
            0,
            [1.0, 0.8, 0.0, 0.0, 0.0, 0.0],
            [1.0, 2.0, 1.0, 1.0, 1.0, 1.0],
        );
        h.set_param("index", index);
        h.push_note("notes_in", on(0, 57, 1.0));
        let o = h.render(seconds(0.4), &OUT).remove(0);
        brightness(&o[4_800..])
    };
    assert!(bright(1.5) > bright(0.5));
    assert!(bright(0.5) > bright(0.0));
}

#[test]
fn a_bright_patch_on_a_high_key_has_its_depth_pulled_in() {
    // The same patch an octave of keys apart: the limiter takes the index in on the high key,
    // so the high key is a lot duller than its modulation alone would make it.
    let dullness = |key: u8| {
        let mut h = synth();
        patch(
            &mut h,
            0,
            [1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            [1.0, 9.0, 1.0, 1.0, 1.0, 1.0],
        );
        h.set_param("index", 2.0);
        h.push_note("notes_in", on(0, key, 1.0));
        let o = h.render(seconds(0.4), &OUT).remove(0);
        assert!(o.iter().all(|s| s.is_finite() && s.abs() < 4.0));
        // Brightness per fundamental: the first difference grows with the frequency, so it
        // is divided by the pitch.
        let hz = 440.0 * 2f32.powf((f32::from(key) - 69.0) / 12.0);
        brightness(&o[4_800..]) / rms(&o[4_800..]) / hz
    };
    assert!(dullness(100) < 0.5 * dullness(48));
}

// ------------------------------------------------------------------------------- envelopes

/// RMS of the 20 ms around `t` seconds.
fn level_at(x: &[f32], t: f64) -> f32 {
    let at = (t * SR) as usize;
    rms(&x[at - 480..at + 480])
}

#[test]
fn the_four_stages_run_level_one_two_three_and_release_to_level_four() {
    // To 1 in 20 ms, to level 2 in half of a 200 ms stage, to level 3 in 15 ms, release to 0.
    let run = |l2: f32, l3: f32| {
        let mut h = synth();
        pure(&mut h);
        for (k, v) in [
            ("op1.l1", 1.0),
            ("op1.l2", l2),
            ("op1.l3", l3),
            ("op1.l4", 0.0),
            ("op1.t1", 20.0),
            ("op1.t2", 200.0),
            ("op1.t3", 50.0),
            ("op1.t4", 200.0),
        ] {
            h.set_param(k, v);
        }
        h.push_note("notes_in", on(0, 57, 1.0));
        let held = h.render(seconds(1.2), &OUT).remove(0);
        (h, held)
    };
    let (_, flat) = run(1.0, 1.0);
    let top = level_at(&flat, 0.6);
    let (mut h, held) = run(0.5, 0.5);
    let low = level_at(&held, 0.4);
    assert!(
        (low / top - 0.25).abs() < 0.04,
        "level 2 is 0.5 squared: {}",
        low / top
    );
    // Between the two the level falls steadily.
    let mid = level_at(&held, 0.075);
    assert!(mid < top && mid > low, "{top} {mid} {low}");
    // Level 3 is where the key holds it.
    let (_, held3) = run(0.5, 0.8);
    let sustain = level_at(&held3, 1.1);
    assert!(
        (sustain / top - 0.64).abs() < 0.04,
        "level 3 is 0.8 squared: {}",
        sustain / top
    );
    // The release goes to level 4 = 0 and the voice ends.
    h.push_note("notes_in", off(0, 57));
    let tail = h.render(seconds(0.5), &OUT).remove(0);
    assert!(rms(&tail[tail.len() - 480..]) < 1e-6);
}

#[test]
fn a_nonzero_level_four_is_where_a_note_starts() {
    let mut h = synth();
    pure(&mut h);
    h.set_param("op1.l4", 0.5);
    h.set_param("op1.t1", 1_000.0);
    h.push_note("notes_in", on(0, 57, 1.0));
    let o = h.render(2, &OUT).remove(0);
    // Straight away at 0.5 squared of the gain, not at zero.
    assert!(rms(&o[BATCH / 2..]) > 0.05, "{}", rms(&o[BATCH / 2..]));
}

#[test]
fn rate_scaling_speeds_the_envelope_up_on_high_keys() {
    let attack_level = |scale: f32, key: u8| {
        let mut h = synth();
        pure(&mut h);
        h.set_param("op1.rate_scale", scale);
        h.set_param("op1.t1", 200.0);
        h.push_note("notes_in", on(0, key, 1.0));
        let o = h.render(seconds(0.1), &OUT).remove(0);
        rms(&o[2_400..2_880])
    };
    assert!(attack_level(1.0, 84) > 1.5 * attack_level(1.0, 60));
    let (a, b) = (attack_level(0.0, 84), attack_level(0.0, 60));
    assert!((a / b - 1.0).abs() < 0.05, "{a} {b}");
}

#[test]
fn velocity_and_key_scaling_change_the_level() {
    let level = |setup: &dyn Fn(&mut DeviceHarness), key: u8, vel: f32| {
        let mut h = synth();
        pure(&mut h);
        setup(&mut h);
        h.push_note("notes_in", on(0, key, vel));
        let o = h.render(seconds(0.2), &OUT).remove(0);
        rms(&o[4_800..])
    };
    let sens = |h: &mut DeviceHarness| h.set_param("op1.velocity", 1.0);
    assert!(level(&sens, 57, 1.0) > 3.0 * level(&sens, 57, 0.25));
    let none = |_: &mut DeviceHarness| {};
    assert!((level(&none, 57, 1.0) / level(&none, 57, 0.25) - 1.0).abs() < 1e-3);
    // Positive key scaling lowers the keys above middle C by 0.4 dB per semitone.
    let scale = |h: &mut DeviceHarness| h.set_param("op1.key_scale", 1.0);
    let drop = level(&none, 84, 1.0) / level(&scale, 84, 1.0);
    let db = 20.0 * drop.log10();
    assert!((db - 0.4 * 24.0).abs() < 0.5, "{db}");
    assert!((level(&none, 48, 1.0) / level(&scale, 48, 1.0) - 1.0).abs() < 1e-3);
}

// --------------------------------------------------------------------------------- voices

#[test]
fn a_note_with_every_voice_busy_steals_the_oldest_and_keeps_the_count() {
    let mut s = Fm6Synth::new();
    s.set_param(ParamId(P_VOICES), 3.0);
    for key in [60u8, 62, 64] {
        s.handle(NoteKind::On { key, velocity: 1.0 });
    }
    assert_eq!(s.active_voices(), 3);
    s.handle(NoteKind::On {
        key: 67,
        velocity: 1.0,
    });
    assert_eq!(s.active_voices(), 3);
    let alg = s.shared.algorithm;
    let keys: Vec<Option<u8>> = s.voices[..3].iter().map(|v| v.sounding_key(alg)).collect();
    assert!(keys.contains(&Some(67)), "{keys:?}");
    assert!(!keys.contains(&Some(60)), "the oldest was stolen: {keys:?}");
}

#[test]
fn the_same_key_retriggers_its_voice() {
    let mut s = Fm6Synth::new();
    s.handle(NoteKind::On {
        key: 60,
        velocity: 1.0,
    });
    s.handle(NoteKind::On {
        key: 60,
        velocity: 1.0,
    });
    assert_eq!(s.active_voices(), 1);
    s.handle(NoteKind::On {
        key: 62,
        velocity: 1.0,
    });
    assert_eq!(s.active_voices(), 2);
}

#[test]
fn stealing_fades_over_two_milliseconds_without_a_click() {
    let mut h = synth();
    pure(&mut h);
    h.set_param("voices", 1.0);
    h.push_note("notes_in", on(0, 57, 1.0));
    h.render(seconds(0.1), &OUT);
    h.push_note("notes_in", on(8, 64, 1.0));
    let o = h.render(seconds(0.1), &OUT).remove(0);
    let step = o
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(step < 0.2, "{step}");
}

#[test]
fn all_off_releases_every_voice() {
    let mut h = synth();
    pure(&mut h);
    h.push_note("notes_in", on(0, 57, 1.0));
    h.push_note("notes_in", on(0, 64, 1.0));
    h.render(seconds(0.1), &OUT);
    h.push_note(
        "notes_in",
        NoteEvent {
            offset: 0,
            kind: NoteKind::AllOff,
        },
    );
    let o = h.render(seconds(0.6), &OUT).remove(0);
    assert!(rms(&o[o.len() - 480..]) < 1e-6);
}

#[test]
fn mono_returns_to_the_held_key_and_legato_keeps_the_envelope() {
    let mut s = Fm6Synth::new();
    s.set_param(ParamId(P_MODE), 1.0);
    s.handle(NoteKind::On {
        key: 60,
        velocity: 1.0,
    });
    s.handle(NoteKind::On {
        key: 64,
        velocity: 1.0,
    });
    assert_eq!(s.voices[0].key, 64);
    assert_eq!(s.active_voices(), 1);
    s.handle(NoteKind::Off { key: 64 });
    assert_eq!(s.voices[0].key, 60, "back to the key still held");
    s.handle(NoteKind::Off { key: 60 });
    assert!(!s.voices[0].gated);
    // Legato: a second key under a held one changes the pitch only.
    let mut l = Fm6Synth::new();
    l.set_param(ParamId(P_MODE), 2.0);
    l.handle(NoteKind::On {
        key: 60,
        velocity: 1.0,
    });
    l.voices[0].env[0].l = 0.4;
    l.handle(NoteKind::On {
        key: 67,
        velocity: 1.0,
    });
    assert_eq!(l.voices[0].env[0].l, 0.4);
    assert_eq!(l.voices[0].target, 67.0);
}

#[test]
fn glide_slides_the_pitch_in_the_mono_modes() {
    let mut h = synth();
    pure(&mut h);
    h.set_param("play.mode", 1.0);
    h.set_param("play.glide", 300.0);
    h.push_note("notes_in", on(0, 57, 1.0));
    h.render(seconds(0.3), &OUT);
    h.push_note("notes_in", on(0, 69, 1.0));
    let o = h.render(seconds(0.12), &OUT).remove(0);
    let early = dominant_frequency(&o[..4_096], SR);
    assert!(early > 225.0 && early < 430.0, "mid-glide at {early}");
}

// -------------------------------------------------------------------------- controllers, CVs

fn performance_synth() -> DeviceHarness {
    let mut h = synth();
    pure(&mut h);
    h.set_param("op1.t4", 5.0);
    h
}

#[test]
fn sustain_pedal_holds_the_release_until_pedal_up() {
    assert_sustain_pedal(performance_synth, &OUT, 57);
}

#[test]
fn volume_and_expression_scale_the_output() {
    assert_volume_and_expression(performance_synth, &OUT, 57);
}

#[test]
fn bend_range_param_and_rpn_zero() {
    assert_bend_range(performance_synth, &OUT, 57);
}

#[test]
fn the_pitch_cv_transposes() {
    let mut h = synth();
    pure(&mut h);
    h.set_connected("pitch_cv_in", true);
    *h.input_mut("pitch_cv_in") = [0.5; BATCH];
    h.push_note("notes_in", on(0, 57, 1.0));
    let o = h.render(seconds(1.0), &OUT).remove(0);
    // 0.5 of the 24 semitone range: an octave.
    assert!((dominant_frequency(&o[4_800..4_800 + 32_768], SR) - 440.0).abs() < 1.0);
}

#[test]
fn the_mod_wheel_opens_the_index() {
    let bright = |wheel: bool| {
        let mut h = synth();
        patch(
            &mut h,
            0,
            [1.0, 0.6, 0.0, 0.0, 0.0, 0.0],
            [1.0, 2.0, 1.0, 1.0, 1.0, 1.0],
        );
        h.set_param("wheel.to_index", 1.5);
        if wheel {
            h.push_note(
                "notes_in",
                NoteEvent {
                    offset: 0,
                    kind: NoteKind::Cc {
                        controller: 1,
                        value: 1.0,
                    },
                },
            );
        }
        h.push_note("notes_in", on(0, 57, 1.0));
        let o = h.render(seconds(0.3), &OUT).remove(0);
        brightness(&o[4_800..])
    };
    assert!(bright(true) > 1.3 * bright(false));
}

#[test]
fn the_pitch_envelope_decays_to_the_key() {
    let mut h = synth();
    pure(&mut h);
    h.set_param("pitch.env_amount", 12.0);
    h.set_param("pitch.env_decay", 50.0);
    h.push_note("notes_in", on(0, 57, 1.0));
    let o = h.render(seconds(1.0), &OUT).remove(0);
    let early = dominant_frequency(&o[..2_048], SR);
    assert!(early > 300.0, "{early}");
    assert!((dominant_frequency(&o[16_384..32_768], SR) - 220.0).abs() < 3.0);
}

#[test]
fn an_idle_batch_without_a_cable_on_the_lfo_output_skips_the_lfo_bit_for_bit() {
    use crate::shortcuts::lfo_check::{Case, assert_same};
    assert_same(
        &synth,
        &Case {
            notes: "notes_in",
            outs: &OUT,
            lfo_out: Some("lfo_cv_out"),
            amount: ("lfo.to_pitch", 7.0),
            setup: &[("op1.t4", 5.0), ("op2.t4", 5.0)],
        },
    );
}

// ------------------------------------------------------------------- realtime, bounds, idle

#[test]
fn params_and_notes_never_allocate_and_every_output_stays_finite() {
    let mut h = synth();
    h.push_note("notes_in", on(0, 57, 1.0));
    assert_no_alloc(|| h.process());
    sweep_params_min_max(&mut h, &DESCRIPTOR);
}

#[test]
fn the_same_notes_twice_give_the_same_bits() {
    let run = || {
        let mut h = synth();
        h.set_param("feedback", 0.5);
        h.set_param("lfo.to_index", 0.5);
        h.push_note("notes_in", on(0, 60, 0.7));
        h.push_note("notes_in", on(20, 67, 0.9));
        let o = h.render(seconds(0.5), &OUT);
        o.iter()
            .flat_map(|c| c.iter().map(|s| s.to_bits()))
            .collect::<Vec<_>>()
    };
    assert_eq!(run(), run());
}

#[test]
fn a_silent_operator_changes_no_bit() {
    // The skip of an operator whose level or envelope is zero equals the full computation.
    let scenario = |full: bool| {
        let go = || {
            let mut h = synth();
            patch(
                &mut h,
                6,
                [0.8, 0.5, 0.0, 0.4, 0.0, 0.7],
                [1.0, 2.0, 3.0, 1.0, 2.0, 1.0],
            );
            h.set_param("feedback", 0.4);
            h.set_param("op2.t1", 50.0);
            h.push_note("notes_in", on(0, 55, 0.8));
            let mut bits: Vec<u32> = Vec::new();
            for n in 0..200 {
                if n == 120 {
                    h.push_note("notes_in", off(0, 55));
                }
                h.process();
                bits.extend(h.output("out_l").iter().map(|s| s.to_bits()));
            }
            bits
        };
        if full {
            crate::shortcuts::with_full(go)
        } else {
            go()
        }
    };
    let skipped = scenario(false);
    assert!(crate::shortcuts::taken(crate::shortcuts::Shortcut::Operator) > 0);
    let full = scenario(true);
    assert_eq!(
        crate::shortcuts::taken(crate::shortcuts::Shortcut::Operator),
        0
    );
    assert!(skipped == full);
}

fn rest_scenario(n: usize, h: &mut DeviceHarness) -> bool {
    let mut touched = true;
    match n {
        0 => {
            for (k, v) in [("op1.t4", 40.0), ("op2.t4", 40.0), ("lfo.wave", 4.0)] {
                h.set_param(k, v);
            }
        }
        4 => {
            h.push_note("notes_in", on(10, 60, 0.9));
            h.push_note("notes_in", on(30, 64, 0.7));
        }
        50 => {
            h.push_note("notes_in", off(0, 60));
            h.push_note("notes_in", off(7, 64));
        }
        700 => h.set_param("master.level", -3.0),
        800 => h.push_note("notes_in", on(0, 62, 1.0)),
        860 => h.push_note("notes_in", off(0, 62)),
        _ => touched = false,
    }
    touched
}

#[test]
fn it_rests_only_when_no_voice_is_active_and_skipping_changes_no_bit() {
    let mut h = synth();
    assert!(!h.device().quiescent(), "nothing has run");
    h.process();
    assert!(
        h.device().quiescent(),
        "the first batch snaps the master gain"
    );
    h.push_note("notes_in", on(0, 60, 1.0));
    for _ in 0..20 {
        h.process();
        assert!(!h.device().quiescent());
    }
    for cabled in [false, true] {
        let make = || {
            let mut h = synth();
            h.set_connected("level_cv_in", cabled);
            h.set_connected("pan_cv_in", cabled);
            h
        };
        let skipped = skip_matches_process(
            &make,
            &IdleRun {
                ins: &[],
                outs: &OUT,
                batches: 1_200,
                sound: &|_| false,
                edit: &|n, h| rest_scenario(n, h),
            },
        );
        assert!(skipped > 600, "{skipped} batches skipped");
    }
}
