//! The fifteen instruments and the thirty-eight effects that have skins, with realistic
//! content and live values, keyed by the short name the pictures and the tests use.

use super::audio::pyramid;
use super::drum::{KICK, drum_doc_with, pad_zone};
use super::fx::{fx_doc, loudness_data, raw_meters, scope_data, spectrum_data, tonal_data};
use super::sampler::{FR_A, S_A, layered_zones, sampler_doc};
use super::slicer::{LOOP, LOOP_FRAMES, MARKERS, sliced_zones, slicer_doc};
use super::*;
use atomik_model::{RackDoc, ZoneDoc};
use atomik_ui::RackView;
use atomik_ui::analyser::AnalyserData;
use atomik_ui::fx::FxKind;
use atomik_ui::resonance_marks::ResonanceMark;

const NAMES: [&str; 16] = [
    "kick_deep",
    "snare_tight",
    "clap_room",
    "rim_click",
    "hat_closed",
    "hat_open",
    "tom_low",
    "tom_high",
    "ride_bell",
    "crash_dark",
    "shaker",
    "conga",
    "perc_wood",
    "perc_metal",
    "vox_chop",
    "fx_riser",
];

pub fn single(mut doc: RackDoc, id: &str) -> RackDoc {
    doc.devices.retain(|d| d.key.0 == id);
    doc.cables.clear();
    doc
}

/// `doc` reduced to its device `from`, renamed to `key`.
fn renamed(doc: RackDoc, from: &str, key: &str) -> RackDoc {
    let mut doc = single(doc, from);
    doc.devices[0].key = super::key(key);
    doc
}

/// One device with the params and the patch name given.
fn plain(
    id: &'static str,
    type_id: &str,
    name: &str,
    patch: &str,
    params: &[(&str, f32)],
) -> (&'static str, RackDoc) {
    let mut doc = reference_doc();
    let mut d = device(id, type_id, name);
    for (k, v) in params {
        d.params.insert((*k).into(), *v);
    }
    d.patch_name = patch.into();
    doc.devices = vec![d];
    doc.cables.clear();
    (id, doc)
}

pub fn bass() -> (&'static str, RackDoc) {
    plain(
        "bass",
        "atomik.mono-bass",
        "Mono Bass",
        "Rubber Sub",
        &[("filter.cutoff", 900.0)],
    )
}

pub fn organ() -> (&'static str, RackDoc) {
    let (id, mut doc) = plain("organ", "atomik.organ", "Organ", "", &[]);
    for (k, v) in [
        ("drawbar.16", 8.0),
        ("drawbar.5_1_3", 8.0),
        ("drawbar.8", 8.0),
        ("drawbar.4", 3.0),
        ("drawbar.2", 2.0),
        ("drawbar.1", 6.0),
        ("lower.drawbar.8", 7.0),
        ("lower.drawbar.2_2_3", 4.0),
        ("pedal.16", 6.0),
    ] {
        doc.devices[0].params.insert(k.into(), v);
    }
    (id, doc)
}

pub fn drums() -> (&'static str, RackDoc) {
    let mut doc = single(drum_doc_with(None), "drums");
    let d = &mut doc.devices[0];
    d.zones = (1..=16u8)
        .map(|pad| pad_zone(&drum_asset(pad), pad, (1, 127)))
        .collect();
    let meta = doc.assets[KICK].clone();
    for pad in 1..=16u8 {
        let mut m = meta.clone();
        m.original_name = format!("{}.wav", NAMES[usize::from(pad - 1)]);
        doc.assets.insert(drum_asset(pad), m);
    }
    ("drums", doc)
}

fn drum_asset(pad: u8) -> String {
    if pad == 1 {
        KICK.to_string()
    } else {
        format!("{pad:064x}")
    }
}

fn poly() -> (&'static str, RackDoc) {
    plain(
        "poly",
        "atomik.poly-synth",
        "Poly Synth",
        "Warm Strings",
        &[("filter.cutoff", 2400.0), ("osc2.wave", 1.0)],
    )
}

fn dual() -> (&'static str, RackDoc) {
    plain("dual", "atomik.dual-layer", "Dual Layer", "Glass Pad", &[])
}

fn semi() -> (&'static str, RackDoc) {
    plain(
        "semi",
        "atomik.semi-modular",
        "Semi-Modular",
        "Patch Bay",
        &[],
    )
}

fn wavetable() -> (&'static str, RackDoc) {
    plain(
        "wavetable",
        "atomik.wavetable-synth",
        "Wavetable Synth",
        "Moving Air",
        &[
            ("osc1.table", 2.0),
            ("osc1.position", 0.35),
            ("osc2.table", 4.0),
            ("osc2.position", 0.7),
        ],
    )
}

fn fm() -> (&'static str, RackDoc) {
    plain(
        "fm",
        "atomik.fm-synth",
        "FM Synth",
        "Tine Keys",
        &[
            ("algorithm", 4.0),
            ("op2.level", 0.7),
            ("op3.level", 0.4),
            ("op4.level", 0.0),
        ],
    )
}

fn fm6() -> (&'static str, RackDoc) {
    plain(
        "fm6",
        "atomik.fm6-synth",
        "Six-Op FM",
        "Bell Choir",
        &[("algorithm", 4.0), ("op3.level", 0.6), ("op5.level", 0.3)],
    )
}

fn grain() -> (&'static str, RackDoc) {
    let mut doc = renamed(sampler_doc(layered_zones()), "sampler", "grain");
    let d = &mut doc.devices[0];
    d.type_id = "atomik.granular".into();
    d.name = "Grain Sampler".into();
    d.zones.truncate(1);
    d.params.insert("pos.position".into(), 0.35);
    d.params.insert("pos.spray".into(), 0.2);
    ("grain", doc)
}

fn graintable() -> (&'static str, RackDoc) {
    let mut doc = renamed(
        sampler_doc(vec![ZoneDoc::new(S_A, FR_A)]),
        "sampler",
        "graintable",
    );
    let d = &mut doc.devices[0];
    d.type_id = "atomik.graintable".into();
    d.name = "Graintable".into();
    // A grain slot on the sample and a wavetable slot, so both kinds of view are drawn.
    for (k, v) in [
        ("slot_a.engine", 1.0),
        ("slot_a.position", 0.4),
        ("slot_b.engine", 2.0),
        ("slot_b.position", 0.6),
        ("grain.spray", 0.2),
    ] {
        d.params.insert(k.into(), v);
    }
    ("graintable", doc)
}

fn plucked() -> (&'static str, RackDoc) {
    plain(
        "plucked",
        "atomik.plucked",
        "Plucked Strings",
        "Steel Course",
        &[],
    )
}

fn physical() -> (&'static str, RackDoc) {
    plain(
        "physical",
        "atomik.physical",
        "Physical Model",
        "Struck Bar",
        &[],
    )
}

fn sampler() -> (&'static str, RackDoc) {
    let mut doc = single(sampler_doc(layered_zones()), "sampler");
    doc.devices[0].patch_name = "Upright Keys".into();
    ("sampler", doc)
}

fn slicer() -> (&'static str, RackDoc) {
    let doc = single(slicer_doc(sliced_zones(&MARKERS)), "slicer");
    ("slicer", doc)
}

/// The short names, in the order of the line-up.
pub const INSTRUMENTS: [&str; 15] = [
    "poly",
    "bass",
    "dual",
    "semi",
    "wavetable",
    "fm",
    "fm6",
    "grain",
    "graintable",
    "organ",
    "plucked",
    "physical",
    "sampler",
    "drums",
    "slicer",
];

/// The instrument called `name`.
pub fn instrument(name: &str) -> (&'static str, RackDoc) {
    match name {
        "poly" => poly(),
        "bass" => bass(),
        "dual" => dual(),
        "semi" => semi(),
        "wavetable" => wavetable(),
        "fm" => fm(),
        "fm6" => fm6(),
        "grain" => grain(),
        "graintable" => graintable(),
        "organ" => organ(),
        "plucked" => plucked(),
        "physical" => physical(),
        "sampler" => sampler(),
        "drums" => drums(),
        "slicer" => slicer(),
        _ => panic!("no instrument '{name}'; one of {INSTRUMENTS:?}"),
    }
}

/// All fifteen.
pub fn instruments() -> Vec<(&'static str, RackDoc)> {
    INSTRUMENTS.into_iter().map(instrument).collect()
}

/// What the app feeds a view besides the document: the peaks of the samples, the live input
/// of the Graintable, and the meters and analyses of the effects. Feed before the view is
/// synced.
pub fn feed(v: &mut RackView) {
    v.set_sample_peaks(S_A, pyramid(FR_A, 2));
    v.set_sample_peaks(LOOP, pyramid(LOOP_FRAMES, 2));
    for (id, type_id, _) in EFFECTS {
        feed_effect(v, id, type_id);
    }
}

/// The effects in the order of the line-up: the short name, the device type and the params of
/// one that has no fixture of its own among the effect panels.
pub const EFFECTS: [(&str, &str, Params); 38] = [
    (
        "autofilter",
        "atomik.auto-filter",
        &[("cutoff", 900.0), ("resonance", 0.6)],
    ),
    ("envfilter", "atomik.env-filter", &[]),
    ("gatedfilter", "atomik.gated-filter", &[]),
    ("modulation", "atomik.modulation", &[]),
    ("ensemble", "atomik.ensemble", &[]),
    ("rotary", "atomik.rotary-speaker", &[]),
    ("vocoder", "atomik.vocoder", &[]),
    ("pitchshift", "atomik.pitch-shifter", &[("semitones", 7.0)]),
    ("reverb", "atomik.reverb", &[]),
    ("spacereverb", "atomik.space-reverb", &[]),
    ("convolver", "atomik.convolver", &[]),
    ("echo", "atomik.echo", &[]),
    (
        "delay",
        "atomik.stereo-delay",
        &[("feedback", 0.55), ("ping_pong", 1.0)],
    ),
    ("pitchcorrect", "atomik.pitch-correction", &[]),
    ("headphone", "atomik.headphone-correction", &[]),
    ("gaintool", "atomik.gain-tool", &[]),
    ("compressor", "atomik.compressor", &[]),
    ("dynamics", "atomik.dynamics", &[]),
    ("gate", "atomik.gate", &[]),
    ("duck", "atomik.duck", &[]),
    ("deesser", "atomik.de-esser", &[]),
    ("transient", "atomik.transient-shaper", &[]),
    ("clipper", "atomik.clipper", &[]),
    ("bassamp", "atomik.bass-amp", &[]),
    ("distortion", "atomik.distortion", &[]),
    ("saturation", "atomik.saturation", &[]),
    ("character", "atomik.character", &[]),
    ("crusher", "atomik.crusher", &[]),
    ("guitaramp", "atomik.guitar-amp", &[]),
    ("mastering", "atomik.mastering", &[]),
    ("eq", "atomik.eq", &[]),
    ("dyneq", "atomik.dynamic-eq", &[]),
    ("stereotool", "atomik.stereo-tool", &[]),
    ("spectrum", "atomik.spectrum", &[]),
    ("phase", "atomik.phase-meter", &[]),
    ("loudness", "atomik.loudness-meter", &[]),
    ("tonal", "atomik.tonal-balance", &[]),
    ("tuner", "atomik.tuner", &[]),
];

/// The params of an effect fixture.
type Params = &'static [(&'static str, f32)];

/// The panel kind of the effects that draw a visual of their own.
fn kind_of(type_id: &str) -> Option<FxKind> {
    FxKind::ALL.into_iter().find(|k| k.type_id() == type_id)
}

/// The effect called `name`.
fn effect(name: &str) -> Option<(&'static str, RackDoc)> {
    let (id, type_id, params) = EFFECTS.into_iter().find(|e| e.0 == name)?;
    let title = registry()
        .descriptor(type_id)
        .expect("registered effect")
        .name;
    let doc = match kind_of(type_id) {
        Some(kind) => {
            let mut doc = fx_doc(kind);
            doc.devices[0].key = super::key(id);
            doc.devices[0].name = title.into();
            if kind == FxKind::PhaseMeter {
                // A figure that stays clear of the scope's own lettering.
                doc.devices[0].params.insert("scope_gain".into(), 0.0);
            }
            doc
        }
        None => plain(id, type_id, title, "", params).1,
    };
    Some((id, doc))
}

/// The meters, the analysis and the marks of one effect.
fn feed_effect(v: &mut RackView, id: &str, type_id: &str) {
    let Some(kind) = kind_of(type_id) else { return };
    let key = super::key(id);
    v.set_device_meter_values(&key, &raw_meters(kind));
    let data = match kind {
        FxKind::Eq => spectrum_data(false),
        FxKind::Spectrum => spectrum_full(),
        FxKind::PhaseMeter => scope_data(),
        FxKind::LoudnessMeter => loudness_data(),
        FxKind::TonalBalance => tonal_data(),
        FxKind::Tuner => tuner_data(),
        _ => AnalyserData::default(),
    };
    v.set_analyser(&key, &data);
    if kind == FxKind::DynamicEq {
        let mark = |freq_hz, q| ResonanceMark {
            freq_hz,
            q,
            prominence_db: 6.0,
        };
        v.set_resonances(&key, &[mark(420.0, 4.0), mark(2600.0, 8.0)], false);
    }
}

/// A spectrum with its peaks, a reference curve and a second curve.
fn spectrum_full() -> AnalyserData {
    let mut data = spectrum_data(false);
    data.second = data.trace.iter().map(|v| v - 9.0).collect();
    data.reference = (0..31).map(|i| -24.0 - i as f32 * 1.2).collect();
    data
}

/// A note a little sharp of A.
fn tuner_data() -> AnalyserData {
    let hz = 443.3;
    AnalyserData {
        tuner: Some(atomik_dsp::tuner::Reading {
            hz,
            note: atomik_dsp::tuner::note_of(hz, 442.0),
            held: false,
        }),
        tuner_ref_hz: 442.0,
        ..AnalyserData::default()
    }
}

/// The short names of the effects, in the order of the line-up.
pub fn effects() -> Vec<(&'static str, RackDoc)> {
    EFFECTS.iter().filter_map(|e| effect(e.0)).collect()
}

/// Every device that has skins: the instruments, then the effects.
pub fn devices() -> Vec<(&'static str, RackDoc)> {
    let mut all = instruments();
    all.extend(effects());
    all
}

/// The devices `ATOMIK_SKIN_INSTRUMENT` keeps (a comma-separated list of short names; all of
/// them when it is not set).
pub fn chosen() -> Vec<(&'static str, RackDoc)> {
    let all = devices();
    let Ok(list) = std::env::var("ATOMIK_SKIN_INSTRUMENT") else {
        return all;
    };
    let names: Vec<_> = list.split(',').map(str::trim).collect();
    for name in &names {
        assert!(
            all.iter().any(|d| d.0 == *name),
            "no instrument or effect '{name}'"
        );
    }
    all.into_iter().filter(|d| names.contains(&d.0)).collect()
}
