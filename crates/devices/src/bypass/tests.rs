//! Tests of the shared bypass wrapper, run against every built-in effect.

use super::*;
use crate::test_support::SR;
use atomik_core::{ParamDescriptor, ParamId};
use atomik_device_sdk::{
    DeviceDescriptor, DeviceKind, Direction, Registry, SocketDescriptor, SocketKind,
};
use atomik_dsp::Rng;
use atomik_testkit::harness::DeviceHarness;
use atomik_testkit::no_alloc::assert_no_alloc;

const FADE_FRAMES: usize = 240;

fn registry() -> Registry {
    let mut r = Registry::new();
    crate::register_all(&mut r).unwrap();
    r
}

fn effect_ids() -> Vec<&'static str> {
    let r = registry();
    let ids: Vec<_> = r
        .type_ids()
        .filter(|t| r.descriptor(t).unwrap().kind == DeviceKind::Effect)
        .collect();
    assert_eq!(ids.len(), 38, "{ids:?}");
    ids
}

fn wrapped(type_id: &str) -> DeviceHarness {
    DeviceHarness::new(registry().create(type_id).unwrap(), SR)
}

fn raw(type_id: &str) -> DeviceHarness {
    use crate::stereo_delay;
    use crate::{
        auto_filter, bass_amp, character, clipper, compressor, convolver, crusher, de_esser,
        distortion, duck, dynamic_eq, dynamics, echo, ensemble, env_filter, eq, gain_tool, gate,
        gated_filter, guitar_amp, headphone_correction, loudness_meter, mastering, modulation,
        phase_meter, pitch_correction, pitch_shifter, reverb, rotary_speaker, saturation,
        space_reverb, spectrum, stereo_tool, tonal_balance, transient_shaper, tuner, vocoder,
    };
    let d: Box<dyn Device> = match type_id {
        "atomik.reverb" => Box::new(reverb::Reverb::new()),
        "atomik.compressor" => Box::new(compressor::Compressor::new()),
        "atomik.eq" => Box::new(eq::Equalizer::new()),
        "atomik.distortion" => Box::new(distortion::Distortion::new()),
        "atomik.guitar-amp" => Box::new(guitar_amp::GuitarAmp::new()),
        "atomik.modulation" => Box::new(modulation::Modulation::new()),
        "atomik.mastering" => Box::new(mastering::Mastering::new()),
        "atomik.character" => Box::new(character::Character::new()),
        "atomik.stereo-delay" => Box::new(stereo_delay::StereoDelay::new()),
        "atomik.spectrum" => Box::new(spectrum::Spectrum::new()),
        "atomik.tonal-balance" => Box::new(tonal_balance::TonalBalance::new()),
        "atomik.phase-meter" => Box::new(phase_meter::PhaseMeter::new()),
        "atomik.gain-tool" => Box::new(gain_tool::GainTool::new()),
        "atomik.stereo-tool" => Box::new(stereo_tool::StereoTool::new()),
        "atomik.gate" => Box::new(gate::Gate::new()),
        "atomik.dynamics" => Box::new(dynamics::Dynamics::new()),
        "atomik.duck" => Box::new(duck::Duck::new()),
        "atomik.env-filter" => Box::new(env_filter::EnvFilter::new()),
        "atomik.echo" => Box::new(echo::Echo::new()),
        "atomik.vocoder" => Box::new(vocoder::Vocoder::new()),
        "atomik.convolver" => Box::new(convolver::ConvolutionReverb::new()),
        "atomik.space-reverb" => Box::new(space_reverb::SpaceReverb::new()),
        "atomik.auto-filter" => Box::new(auto_filter::AutoFilter::new()),
        "atomik.pitch-correction" => Box::new(pitch_correction::PitchCorrection::new()),
        "atomik.pitch-shifter" => Box::new(pitch_shifter::PitchShifter::new()),
        "atomik.tuner" => Box::new(tuner::Tuner::new()),
        "atomik.de-esser" => Box::new(de_esser::DeEsser::new()),
        "atomik.dynamic-eq" => Box::new(dynamic_eq::DynamicEq::new()),
        "atomik.transient-shaper" => Box::new(transient_shaper::TransientShaper::new()),
        "atomik.rotary-speaker" => Box::new(rotary_speaker::RotarySpeaker::new()),
        "atomik.clipper" => Box::new(clipper::Clipper::new()),
        "atomik.saturation" => Box::new(saturation::Saturation::new()),
        "atomik.bass-amp" => Box::new(bass_amp::BassAmp::new()),
        "atomik.gated-filter" => Box::new(gated_filter::GatedFilter::new()),
        "atomik.crusher" => Box::new(crusher::Crusher::new()),
        "atomik.ensemble" => Box::new(ensemble::Ensemble::new()),
        "atomik.loudness-meter" => Box::new(loudness_meter::LoudnessMeterDevice::new()),
        "atomik.headphone-correction" => Box::new(headphone_correction::HeadphoneCorrection::new()),
        other => panic!("{other}"),
    };
    DeviceHarness::new(d, SR)
}

/// Deterministic noise input per channel.
struct Noise(Rng, Rng);

impl Noise {
    fn new() -> Self {
        Self(Rng::new(11), Rng::new(12))
    }
}

/// One batch step: feeds noise, processes, returns (in, out) per channel.
fn step(h: &mut DeviceHarness, n: &mut Noise, amp: f32) -> ([Batch; 2], [Batch; 2]) {
    let mut x = [[0.0f32; BATCH]; 2];
    let [l, r] = &mut x;
    for (l, r) in l.iter_mut().zip(r.iter_mut()) {
        *l = n.0.next_bipolar() * amp;
        *r = n.1.next_bipolar() * amp;
    }
    *h.input_mut("in_l") = x[0];
    *h.input_mut("in_r") = x[1];
    h.process();
    (x, [*h.output("out_l"), *h.output("out_r")])
}

type Pair = [Vec<f32>; 2];

fn run(h: &mut DeviceHarness, batches: usize, amp: f32) -> (Pair, Pair) {
    let mut n = Noise::new();
    let (mut i, mut o): (Pair, Pair) = ([vec![], vec![]], [vec![], vec![]]);
    for _ in 0..batches {
        let (x, y) = step(h, &mut n, amp);
        for c in 0..2 {
            i[c].extend_from_slice(&x[c]);
            o[c].extend_from_slice(&y[c]);
        }
    }
    (i, o)
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

#[test]
fn bypass_off_is_bit_identical_to_the_bare_effect() {
    for id in effect_ids() {
        let (mut a, mut b) = (wrapped(id), raw(id));
        for h in [&mut a, &mut b] {
            if id == "atomik.compressor" {
                h.set_param("lookahead", 5.0);
                h.set_param("threshold", -30.0);
            }
            if id == "atomik.reverb" {
                h.set_param("mix", 0.5);
            }
        }
        let (_, oa) = run(&mut a, 60, 0.5);
        let (_, ob) = run(&mut b, 60, 0.5);
        for c in 0..2 {
            assert_eq!(bits(&oa[c]), bits(&ob[c]), "{id} ch {c}");
        }
    }
}

#[test]
fn bypassed_output_is_the_input_delayed_by_the_latency_bit_for_bit() {
    for id in effect_ids() {
        let mut h = wrapped(id);
        if id == "atomik.compressor" {
            h.set_param("lookahead", 5.0);
        }
        h.set_param("bypass", 1.0);
        let (i, o) = run(&mut h, 80, 0.5);
        let lat = h.device().latency_frames() as usize;
        if matches!(
            id,
            "atomik.compressor" | "atomik.mastering" | "atomik.character" | "atomik.guitar-amp"
        ) {
            assert!(lat > 0, "{id} should be latent");
        }
        for c in 0..2 {
            for n in 0..i[c].len() {
                let want = if n >= lat { i[c][n - lat] } else { 0.0 };
                assert_eq!(o[c][n].to_bits(), want.to_bits(), "{id} ch {c} n {n}");
            }
        }
    }
}

#[test]
fn cv_outputs_and_meters_come_from_the_effect_while_bypassed() {
    let mut a = wrapped("atomik.compressor");
    let mut b = raw("atomik.compressor");
    for h in [&mut a, &mut b] {
        h.set_param("threshold", -40.0);
        h.set_param("ratio", 8.0);
    }
    a.set_param("bypass", 1.0);
    let mut n = Noise::new();
    let mut m = Noise::new();
    let mut max_gr = 0.0f32;
    for _ in 0..40 {
        step(&mut a, &mut n, 0.8);
        step(&mut b, &mut m, 0.8);
        assert_eq!(bits(a.output("gr_cv_out")), bits(b.output("gr_cv_out")));
        max_gr = a
            .output("gr_cv_out")
            .iter()
            .fold(max_gr, |p, x| p.max(x.abs()));
    }
    assert!(max_gr > 0.0, "the compressor must be working underneath");
    let (mut ma, mut mb) = ([0.0f32; 8], [0.0f32; 8]);
    assert!(a.device().has_meter_values());
    assert_eq!(
        a.device().meter_values(&mut ma),
        b.device().meter_values(&mut mb)
    );
    assert_eq!(ma, mb);
}

// ----- crossfade, against a trivial inner effect -----

static FX_PARAMS: [ParamDescriptor; 1] = [bypass_param(0)];
const fn sock(id: u16, key: &'static str, dir: Direction) -> SocketDescriptor {
    SocketDescriptor {
        id: SocketId(id),
        key,
        name: key,
        kind: SocketKind::Audio,
        direction: dir,
    }
}
static FX_SOCKETS: [SocketDescriptor; 4] = [
    sock(0, "in_l", Direction::Input),
    sock(1, "in_r", Direction::Input),
    sock(2, "out_l", Direction::Output),
    sock(3, "out_r", Direction::Output),
];
static FX: DeviceDescriptor = DeviceDescriptor {
    type_id: "test.invert",
    name: "Invert",
    kind: DeviceKind::Effect,
    version: 1,
    params: &FX_PARAMS,
    sockets: &FX_SOCKETS,
    stages: &[],
};

/// Writes the inverted input.
struct Invert;

impl Device for Invert {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &FX
    }
    fn prepare(&mut self, _: &PrepareInfo) {}
    fn reset(&mut self) {}
    fn set_param(&mut self, _: ParamId, _: f32) {
        panic!("the bypass param must not reach the effect");
    }
    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        for (i, o) in [(0, 2), (1, 3)] {
            let x = *ctx.input(SocketId(i));
            for (d, s) in ctx.output(SocketId(o)).iter_mut().zip(x) {
                *d = -s;
            }
        }
    }
}

fn constant(h: &mut DeviceHarness, batches: usize, v: f32) -> Vec<f32> {
    let mut out = vec![];
    for _ in 0..batches {
        *h.input_mut("in_l") = [v; BATCH];
        *h.input_mut("in_r") = [v; BATCH];
        h.process();
        out.extend_from_slice(h.output("out_l"));
    }
    out
}

#[test]
fn switching_ramps_linearly_over_five_ms_and_snaps_exactly() {
    let mut h = DeviceHarness::new(Box::new(Bypassable::new(Invert)), SR);
    let pre = constant(&mut h, 4, 1.0);
    assert!(pre.iter().all(|s| s.to_bits() == (-1.0f32).to_bits()));
    h.set_param("bypass", 1.0);
    let y = constant(&mut h, 8, 1.0);
    // Sample i has m = (i + 1) / 240: wet -1 -> dry +1.
    let step = 2.0 / FADE_FRAMES as f32;
    for (i, s) in y.iter().enumerate().take(FADE_FRAMES - 1) {
        let want = -1.0 + step * (i + 1) as f32;
        assert!((s - want).abs() < 1e-4, "i {i}: {s} vs {want}");
    }
    let done = y
        .iter()
        .position(|s| s.to_bits() == 1.0f32.to_bits())
        .unwrap();
    assert!(
        (FADE_FRAMES - 1..=FADE_FRAMES).contains(&done),
        "done at {done}"
    );
    assert!(y[done..].iter().all(|s| s.to_bits() == 1.0f32.to_bits()));
    assert!(y.windows(2).all(|w| (w[1] - w[0]).abs() <= step * 1.01));
    assert!(y.windows(2).all(|w| w[1] >= w[0]));
    // And back.
    h.set_param("bypass", 0.0);
    let z = constant(&mut h, 8, 1.0);
    assert!(z.windows(2).all(|w| (w[1] - w[0]).abs() <= step * 1.01));
    let done = z
        .iter()
        .position(|s| s.to_bits() == (-1.0f32).to_bits())
        .unwrap();
    assert!((FADE_FRAMES - 1..=FADE_FRAMES).contains(&done));
    assert!(z[done..].iter().all(|s| s.to_bits() == (-1.0f32).to_bits()));
}

#[test]
fn a_device_loaded_bypassed_starts_bypassed_without_a_fade() {
    let mut h = DeviceHarness::new(Box::new(Bypassable::new(Invert)), SR);
    h.set_param("bypass", 1.0);
    assert!(
        constant(&mut h, 1, 1.0)
            .iter()
            .all(|s| s.to_bits() == 1.0f32.to_bits())
    );
    h.device_mut().reset();
    assert!(
        constant(&mut h, 1, 1.0)
            .iter()
            .all(|s| s.to_bits() == 1.0f32.to_bits())
    );
}

#[test]
fn the_effect_keeps_running_while_bypassed() {
    let mut a = wrapped("atomik.reverb");
    let mut b = wrapped("atomik.reverb");
    for h in [&mut a, &mut b] {
        h.set_param("mix", 1.0);
        h.set_param("decay", 3.0);
    }
    let mut na = Noise::new();
    let mut nb = Noise::new();
    // A burst, then silence; `a` is bypassed through the middle of the tail.
    for k in 0..10 {
        let amp = if k < 3 { 0.7 } else { 0.0 };
        step(&mut a, &mut na, amp);
        step(&mut b, &mut nb, amp);
    }
    a.set_param("bypass", 1.0);
    for _ in 0..60 {
        let (_, ya) = step(&mut a, &mut na, 0.0);
        assert!(ya[0].iter().all(|s| *s == 0.0), "dry of silence");
        step(&mut b, &mut nb, 0.0);
    }
    a.set_param("bypass", 0.0);
    // Skip the fade, then the tails must match the never-bypassed reference bit for bit.
    for _ in 0..4 {
        step(&mut a, &mut na, 0.0);
        step(&mut b, &mut nb, 0.0);
    }
    let mut energy = 0.0f32;
    for _ in 0..40 {
        let (_, ya) = step(&mut a, &mut na, 0.0);
        let (_, yb) = step(&mut b, &mut nb, 0.0);
        assert_eq!(bits(&ya[0]), bits(&yb[0]));
        assert_eq!(bits(&ya[1]), bits(&yb[1]));
        energy += ya[0].iter().map(|s| s * s).sum::<f32>();
    }
    assert!(energy > 1e-6, "the tail is still there: {energy}");
}

#[test]
fn every_effect_descriptor_ends_with_the_host_style_bypass_param() {
    let r = registry();
    for id in effect_ids() {
        let d = r.descriptor(id).unwrap();
        // Trailing `internal.` params (display switches the app sets) and `hidden.` ones (data
        // of a panel's editor) may follow it.
        // The EQ, the gain tool, the stereo tool and the spectrum are the exceptions: they gained
        // params after they shipped, and their param ids stay as they were (saved projects key
        // params by key, not by id), so the new ones follow `bypass` instead of renumbering it.
        let at = if matches!(
            id,
            "atomik.eq" | "atomik.gain-tool" | "atomik.stereo-tool" | "atomik.spectrum"
        ) {
            d.params.iter().position(|q| q.key == "bypass").unwrap()
        } else {
            d.params
                .iter()
                .rposition(|q| !q.key.starts_with("internal.") && !q.key.starts_with("hidden."))
                .unwrap()
        };
        let p = &d.params[at];
        assert_eq!(p.key, "bypass", "{id}");
        assert_eq!(p.name, "Bypass");
        assert_eq!(p.id.0 as usize, at, "{id}");
        assert_eq!((p.min, p.max, p.default), (0.0, 1.0, 0.0));
        assert_eq!(p.unit, atomik_core::Unit::Toggle);
        assert!(p.discrete);
        assert_eq!(p.taper, atomik_core::Taper::Linear);
        assert_eq!(d.params.iter().filter(|q| q.key == "bypass").count(), 1);
        assert_eq!(d.validate(), Ok(()));
        for k in ["in_l", "in_r", "out_l", "out_r"] {
            assert!(d.socket_by_key(k).is_some(), "{id} {k}");
        }
        for k in ["in_l", "in_r", "out_l", "out_r"] {
            assert_eq!(d.stage_of(d.socket_by_key(k).unwrap().id), 0, "{id} {k}");
        }
        // The factory builds the wrapper: bypass takes effect.
        let mut h = wrapped(id);
        h.set_param("bypass", 1.0);
        let (i, o) = run(&mut h, 40, 0.5);
        let lat = h.device().latency_frames() as usize;
        let at = 100 + lat;
        assert_eq!(o[0][at].to_bits(), i[0][at - lat].to_bits(), "{id}");
    }
}

#[test]
fn toggling_bypass_and_processing_never_allocate() {
    for id in effect_ids() {
        let mut h = wrapped(id);
        let mut n = Noise::new();
        for k in 0..40 {
            assert_no_alloc(|| h.set_param("bypass", (k / 5 % 2) as f32));
            step(&mut h, &mut n, 0.5);
        }
        assert_no_alloc(|| h.device_mut().reset());
        step(&mut h, &mut n, 0.5);
    }
}

#[test]
fn a_latency_class_change_while_bypassed_realigns_the_dry() {
    let mut h = wrapped("atomik.character");
    h.set_param("bypass", 1.0);
    let mut n = Noise::new();
    for _ in 0..20 {
        step(&mut h, &mut n, 0.5);
    }
    let short = h.device().latency_frames();
    h.set_param("preset", 8.0);
    let (mut i, mut o) = (vec![], vec![]);
    for _ in 0..300 {
        let (x, y) = step(&mut h, &mut n, 0.5);
        i.extend_from_slice(&x[0]);
        o.extend_from_slice(&y[0]);
    }
    let long = h.device().latency_frames() as usize;
    assert!(long > short as usize + 1000, "{short} -> {long}");
    let from = o.len() - 40 * BATCH;
    for k in from..o.len() {
        assert_eq!(o[k].to_bits(), i[k - long].to_bits(), "k {k}");
    }
}

#[test]
fn the_ring_covers_the_largest_latency_at_every_rate() {
    for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let mut h = DeviceHarness::new(registry().create("atomik.character").unwrap(), sr);
        h.set_param("preset", 8.0);
        h.process();
        let lat = h.device().latency_frames() as usize;
        let need = (sr * RING_SECONDS) as usize;
        assert!(lat * 4 < need.max(MIN_RING), "{sr}: {lat}");
    }
}

/// Batches in the two seconds after which a fully bypassed effect stops, at the test rate.
const STOP_BATCHES: usize = (SR * 2.0 / BATCH as f64) as usize;

#[test]
fn a_bypassed_effect_stops_after_two_seconds_and_only_the_dry_remains() {
    let mut h = wrapped("atomik.compressor");
    h.set_param("threshold", -40.0);
    h.set_param("ratio", 10.0);
    h.set_param("bypass", 1.0);
    let mut n = Noise::new();
    let mut gr_seen = 0.0f32;
    for k in 0..STOP_BATCHES + 20 {
        let (i, o) = step(&mut h, &mut n, 0.8);
        // The output is the dry input all along, the stop changes nothing audible.
        assert_eq!(bits(&o[0]), bits(&i[0]), "batch {k}");
        assert_eq!(bits(&o[1]), bits(&i[1]), "batch {k}");
        let gr = h
            .output("gr_cv_out")
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        if k < STOP_BATCHES - 2 {
            gr_seen = gr_seen.max(gr);
        } else if k > STOP_BATCHES + 1 {
            assert_eq!(gr, 0.0, "the gain reduction CV is silent once stopped");
        }
    }
    assert!(gr_seen > 0.0, "the effect ran while the bypass settled");
    let mut m = [0.0f32; 8];
    let n = h.device().meter_values(&mut m);
    assert!(m[..n].iter().all(|v| *v == 0.0), "{m:?}");
}

#[test]
fn switching_a_stopped_effect_back_on_starts_it_from_the_reset_state() {
    for id in ["atomik.compressor", "atomik.reverb", "atomik.eq"] {
        let mut a = wrapped(id);
        let mut b = wrapped(id);
        a.set_param("bypass", 1.0);
        let mut na = Noise::new();
        for _ in 0..STOP_BATCHES + 10 {
            step(&mut a, &mut na, 0.6);
        }
        a.set_param("bypass", 0.0);
        // `b` is a fresh effect that sees the same input from here on.
        let mut feed = Noise::new();
        for _ in 0..(STOP_BATCHES + 10) * BATCH {
            feed.0.next_bipolar();
            feed.1.next_bipolar();
        }
        let mut fb = Noise(feed.0, feed.1);
        // Past the 5 ms fade the wet path is bit-identical to a fresh effect.
        for k in 0..40 {
            let (_, oa) = step(&mut a, &mut feed, 0.6);
            let (_, ob) = step(&mut b, &mut fb, 0.6);
            if k >= 8 {
                assert_eq!(bits(&oa[0]), bits(&ob[0]), "{id} batch {k}");
                assert_eq!(bits(&oa[1]), bits(&ob[1]), "{id} batch {k}");
            }
        }
    }
}

#[test]
fn stopping_and_restarting_every_effect_never_allocates_or_goes_wrong() {
    for id in effect_ids() {
        let mut h = wrapped(id);
        let mut n = Noise::new();
        h.set_param("bypass", 1.0);
        for _ in 0..STOP_BATCHES + 5 {
            let (_, o) = step(&mut h, &mut n, 0.5);
            assert!(o[0].iter().chain(&o[1]).all(|s| s.is_finite()), "{id}");
        }
        h.set_param("bypass", 0.0);
        for _ in 0..30 {
            let (_, o) = step(&mut h, &mut n, 0.5);
            assert!(o[0].iter().chain(&o[1]).all(|s| s.is_finite()), "{id}");
        }
    }
}

#[test]
fn a_malformed_descriptor_is_an_error_not_a_panic() {
    use crate::{channel::Channel, line_mixer::LineMixer, poly_synth::PolySynth};
    // No `bypass` param.
    assert!(matches!(
        Bypassable::try_new(PolySynth::new()),
        Err(BypassError::MissingParam { .. })
    ));
    // Has a bypass param but no `in_l` socket.
    assert!(matches!(
        Bypassable::try_new(LineMixer::new()),
        Err(BypassError::MissingParam { .. } | BypassError::MissingSocket { .. })
    ));
    // A multi-stage device is refused (or lacks the param first).
    assert!(Bypassable::try_new(Channel::new()).is_err());
    let msg = Bypassable::try_new(PolySynth::new())
        .err()
        .unwrap()
        .to_string();
    assert!(msg.contains("bypass"), "{msg}");
    // Every built-in effect wraps cleanly.
    let r = registry();
    for id in effect_ids() {
        assert!(r.create(id).is_some(), "{id}");
    }
}

// ----- loudness match -----

/// Short-term loudness of what `h` gets and gives over `batches` batches of noise, measured
/// over the last 3 s only (as LUFS) with the Mastering meter.
fn short_term_pair(h: &mut DeviceHarness, batches: usize, amp: f32) -> (f32, f32) {
    use crate::mastering::loudness::LoudnessMeter;
    let (mut mi, mut mo) = (LoudnessMeter::new(SR), LoudnessMeter::new(SR));
    let mut n = Noise::new();
    for _ in 0..batches {
        let (x, y) = step(h, &mut n, amp);
        mi.process(&x[0], &x[1]);
        mo.process(&y[0], &y[1]);
    }
    (mi.short_term(), mo.short_term())
}

#[test]
fn every_effect_ends_with_the_hidden_match_toggle() {
    let r = registry();
    for id in effect_ids() {
        let d = r.descriptor(id).unwrap();
        let p = d.params.last().unwrap();
        assert_eq!(p.key, MATCH_KEY, "{id}");
        assert_eq!(p.id.0 as usize, d.params.len() - 1, "{id}");
        assert_eq!((p.min, p.max, p.default), (0.0, 1.0, 0.0));
        assert_eq!(d.validate(), Ok(()), "{id}");
    }
}

#[test]
fn a_plus_six_db_stage_reads_like_its_input_with_match_on() {
    let mut h = wrapped("atomik.gain-tool");
    h.set_param("gain", 6.0);
    h.set_param(MATCH_KEY, 1.0);
    // 14 s: the windows are full and the gain has settled for a long time.
    let (i, o) = short_term_pair(&mut h, 14 * 48_000 / BATCH, 0.2);
    assert!((i - o).abs() < 0.5, "input {i} LUFS, output {o} LUFS");
    let mut m = [0.0f32; 16];
    let n = h.device().meter_values(&mut m);
    let (db, before) = match_gain_of(&m[..n]).expect("the gain is published");
    assert_eq!(
        before,
        crate::gain_tool::METER_COUNT,
        "after the tool's own meters"
    );
    assert!((db + 6.0).abs() < 0.5, "applied {db} dB");
}

#[test]
fn match_follows_a_change_of_the_effect_and_can_cut_as_well_as_boost() {
    let mut h = wrapped("atomik.gain-tool");
    h.set_param(MATCH_KEY, 1.0);
    h.set_param("gain", -12.0);
    let (i, o) = short_term_pair(&mut h, 14 * 48_000 / BATCH, 0.4);
    assert!((i - o).abs() < 0.5, "cut: input {i}, output {o}");
    h.set_param("gain", 9.0);
    let (i, o) = short_term_pair(&mut h, 14 * 48_000 / BATCH, 0.1);
    assert!((i - o).abs() < 0.5, "boost: input {i}, output {o}");
}

#[test]
fn match_is_silent_and_exact_until_it_is_switched_on_and_after_it_is_off_again() {
    let (mut a, mut b) = (wrapped("atomik.gain-tool"), raw("atomik.gain-tool"));
    for h in [&mut a, &mut b] {
        h.set_param("gain", 6.0);
    }
    let mut m = [0.0f32; 16];
    assert_eq!(
        a.device().meter_values(&mut m),
        crate::gain_tool::METER_COUNT,
        "only the tool's own meters"
    );
    // On for a while, then off: the gain walks back to exactly 1.
    a.set_param(MATCH_KEY, 1.0);
    let mut n = Noise::new();
    for _ in 0..4 * 48_000 / BATCH {
        step(&mut a, &mut n, 0.2);
    }
    a.set_param(MATCH_KEY, 0.0);
    for _ in 0..12 * 48_000 / BATCH {
        step(&mut a, &mut n, 0.2);
    }
    assert_eq!(
        a.device().meter_values(&mut m),
        crate::gain_tool::METER_COUNT,
        "back to its own meters"
    );
    let (mut na, mut nb) = (Noise::new(), Noise::new());
    for _ in 0..20 {
        let (_, oa) = step(&mut a, &mut na, 0.2);
        let (_, ob) = step(&mut b, &mut nb, 0.2);
        for c in 0..2 {
            assert_eq!(bits(&oa[c]), bits(&ob[c]), "ch {c}");
        }
    }
}

#[test]
fn match_holds_its_gain_over_silence_and_never_exceeds_the_limit() {
    let mut h = wrapped("atomik.gain-tool");
    h.set_param("gain", 24.0);
    h.set_param(MATCH_KEY, 1.0);
    short_term_pair(&mut h, 14 * 48_000 / BATCH, 0.001);
    let mut m = [0.0f32; 16];
    let n = h.device().meter_values(&mut m);
    let (db, _) = match_gain_of(&m[..n]).unwrap();
    assert!(
        (-MAX_GAIN_DB - 1e-3..=MAX_GAIN_DB + 1e-3).contains(&db),
        "{db}"
    );
    // Silence in: the gain stays where it was.
    let mut quiet = Noise::new();
    for _ in 0..200 {
        step(&mut h, &mut quiet, 0.0);
    }
    let n = h.device().meter_values(&mut m);
    let (held, _) = match_gain_of(&m[..n]).unwrap();
    assert!((held - db).abs() < 0.2, "{held} vs {db}");
}

#[test]
fn match_never_allocates_and_the_meter_of_a_metered_effect_keeps_its_values() {
    let mut h = wrapped("atomik.compressor");
    let mut n = Noise::new();
    assert_no_alloc(|| h.set_param(MATCH_KEY, 1.0));
    for _ in 0..200 {
        step(&mut h, &mut n, 0.5);
    }
    let (mut with, mut without) = ([0.0f32; 16], [0.0f32; 16]);
    let k = h.device().meter_values(&mut with);
    let (db, before) = match_gain_of(&with[..k]).unwrap();
    assert!(db.is_finite());
    assert!(before > 0, "the compressor's own values come first");
    assert_no_alloc(|| h.set_param(MATCH_KEY, 0.0));
    // The compressor's own values are the same ones, in the same places.
    let mut b = raw("atomik.compressor");
    let mut nb = Noise::new();
    for _ in 0..200 {
        step(&mut b, &mut nb, 0.5);
    }
    let kb = b.device().meter_values(&mut without);
    assert_eq!(kb, before);
    assert!(without[..kb].iter().all(|v| v.is_finite()));
}

// ----- the idle skip: when the wrapper may be left uncalled -----

/// Multiplies its input by a phase it advances per sample (so skipping it wrongly is heard);
/// silent in, silent out. It says it is quiescent when told to.
struct Tail {
    phase: f32,
    rest: bool,
    advanced: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl Tail {
    fn step(&mut self) {
        self.phase += 0.003;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
    }
}

impl Device for Tail {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &FX
    }
    fn prepare(&mut self, _: &PrepareInfo) {}
    fn reset(&mut self) {
        self.phase = 0.0;
    }
    fn set_param(&mut self, _: ParamId, _: f32) {}
    fn process(&mut self, ctx: &mut ProcessContext<'_>) {
        for (i, o) in [(0, 2), (1, 3)] {
            let x = *ctx.input(SocketId(i));
            let mut p = self.phase;
            let out = ctx.output(SocketId(o));
            for (d, s) in out.iter_mut().zip(x) {
                p += 0.003;
                if p >= 1.0 {
                    p -= 1.0;
                }
                *d = if s.to_bits() == 0 { 0.0 } else { s * p };
            }
        }
        for _ in 0..BATCH {
            self.step();
        }
    }
    fn quiescent(&self) -> bool {
        self.rest
    }
    fn idle_advance(&mut self, frames: usize) {
        self.advanced
            .fetch_add(frames as u64, std::sync::atomic::Ordering::Relaxed);
        for _ in 0..frames {
            self.step();
        }
    }
}

fn tail_harness(rest: bool) -> (DeviceHarness, std::sync::Arc<std::sync::atomic::AtomicU64>) {
    let advanced = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let device = Bypassable::new(Tail {
        phase: 0.0,
        rest,
        advanced: std::sync::Arc::clone(&advanced),
    });
    (DeviceHarness::new(Box::new(device), SR), advanced)
}

/// The batches of zeros that fill the dry ring after a sound (8192 frames at 48 kHz).
const RING_BATCHES: usize = 8192 / BATCH;

fn feed(h: &mut DeviceHarness, v: f32) -> [Batch; 2] {
    *h.input_mut("in_l") = [v; BATCH];
    *h.input_mut("in_r") = [v; BATCH];
    h.process();
    [*h.output("out_l"), *h.output("out_r")]
}

#[test]
fn a_wrapper_is_quiescent_only_while_the_effect_is_and_the_dry_ring_holds_zeros() {
    let (mut h, _) = tail_harness(true);
    assert!(
        !h.device().quiescent(),
        "nothing has run: the first batch snaps"
    );
    feed(&mut h, 0.0);
    assert!(h.device().quiescent(), "a fresh ring is silent");
    feed(&mut h, 0.25);
    assert!(!h.device().quiescent(), "sound went into the ring");
    for k in 0..RING_BATCHES - 1 {
        feed(&mut h, 0.0);
        assert!(!h.device().quiescent(), "{k} silent batches are not a ring");
    }
    feed(&mut h, 0.0);
    assert!(h.device().quiescent(), "a whole ring of zeros");
    feed(&mut h, -0.0);
    assert!(!h.device().quiescent(), "a negative zero is not a zero");
    let (mut busy, _) = tail_harness(false);
    feed(&mut busy, 0.0);
    assert!(
        !busy.device().quiescent(),
        "the effect itself is not at rest"
    );
}

#[test]
fn a_crossfade_a_countdown_and_the_loudness_match_are_not_quiescent() {
    let (mut h, _) = tail_harness(true);
    feed(&mut h, 0.0);
    assert!(h.device().quiescent());
    h.set_param("bypass", 1.0);
    feed(&mut h, 0.0);
    assert!(!h.device().quiescent(), "fading to the dry");
    for _ in 0..STOP_BATCHES / 2 {
        feed(&mut h, 0.0);
    }
    assert!(
        !h.device().quiescent(),
        "engaged, still counting down to the stop"
    );
    for _ in 0..STOP_BATCHES {
        feed(&mut h, 0.0);
    }
    assert!(
        h.device().quiescent(),
        "stopped behind a settled bypass, ring silent"
    );
    h.set_param("bypass", 0.0);
    feed(&mut h, 0.0);
    assert!(!h.device().quiescent(), "back on: fading to the effect");
    let (mut m, _) = tail_harness(true);
    feed(&mut m, 0.0);
    m.set_param(MATCH_KEY, 1.0);
    feed(&mut m, 0.0);
    assert!(!m.device().quiescent(), "the loudness match measures");
}

/// Two wrappers hear the same sound, then the same silence; one is processed through it, the
/// other gets `idle_advance` for every silent batch (what the engine does), and both then hear
/// the same sound again. Every output sample of the two must be the same bits.
fn skipping_is_processing(bypass: bool) {
    let (mut run, _) = tail_harness(true);
    let (mut skip, advanced) = tail_harness(true);
    for h in [&mut run, &mut skip] {
        h.set_param("bypass", if bypass { 1.0 } else { 0.0 });
    }
    let mut noise = Noise::new();
    let mut compare = |run: &mut DeviceHarness, skip: &mut DeviceHarness, amp: f32| {
        let (_, a) = step(run, &mut noise, amp);
        // The second wrapper is fed the same values (the noise source is stateful).
        let (l, r) = (*run.input_mut("in_l"), *run.input_mut("in_r"));
        *skip.input_mut("in_l") = l;
        *skip.input_mut("in_r") = r;
        skip.process();
        let b = [*skip.output("out_l"), *skip.output("out_r")];
        assert_eq!(bits(&a[0]), bits(&b[0]));
        assert_eq!(bits(&a[1]), bits(&b[1]));
    };
    for _ in 0..20 {
        compare(&mut run, &mut skip, 0.5);
    }
    let silent = if bypass {
        STOP_BATCHES + 2 * RING_BATCHES
    } else {
        2 * RING_BATCHES
    };
    let mut skipped = 0u64;
    for _ in 0..silent {
        let quiet = skip.device().quiescent();
        *run.input_mut("in_l") = [0.0; BATCH];
        *run.input_mut("in_r") = [0.0; BATCH];
        run.process();
        if quiet {
            // What the engine does: the batch is not processed, the device only advances.
            assert!(run.output("out_l").iter().all(|s| s.to_bits() == 0));
            assert!(run.output("out_r").iter().all(|s| s.to_bits() == 0));
            skip.device_mut().idle_advance(BATCH);
            skipped += 1;
        } else {
            *skip.input_mut("in_l") = [0.0; BATCH];
            *skip.input_mut("in_r") = [0.0; BATCH];
            skip.process();
        }
    }
    assert!(skipped > 0, "the scenario skips (bypass {bypass})");
    assert!(
        bypass || advanced.load(std::sync::atomic::Ordering::Relaxed) > 0,
        "a running effect is advanced"
    );
    for _ in 0..20 {
        compare(&mut run, &mut skip, 0.7);
    }
}

#[test]
fn skipping_a_silent_wrapper_leaves_the_state_a_processed_batch_would() {
    skipping_is_processing(false);
}

#[test]
fn skipping_a_stopped_bypassed_wrapper_leaves_the_state_a_processed_batch_would() {
    skipping_is_processing(true);
}

/// Regression (proptest, `atomik.auto-filter` at 88.2 kHz, out_l 16.85): the loudness match
/// applies up to 24 dB to a quiet, peaky effect output, which came out at many times full scale.
/// The matched signal is soft-limited above +-4, bit for bit unchanged below.
#[test]
fn match_gain_cannot_push_the_output_past_the_soft_limit() {
    let gain = 10.0f32.powf(MAX_GAIN_DB / 20.0);
    let mut l = [0.0f32; BATCH];
    let mut r = [0.0f32; BATCH];
    for i in 0..BATCH {
        l[i] = if i % 2 == 0 { 1.0 } else { -1.0 };
        r[i] = 0.1;
    }
    Matcher::apply((gain, gain), &mut l, &mut r);
    for v in l {
        assert!(v.abs() < 8.0 && v.abs() > 4.0, "{v}");
    }
    for v in r {
        assert_eq!(v.to_bits(), (0.1 * gain).to_bits());
    }
}
