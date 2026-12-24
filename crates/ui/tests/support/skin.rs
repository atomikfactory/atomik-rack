//! The fifteen instruments that have skins, with realistic content, keyed by the short name
//! the pictures and the tests use.

use super::audio::pyramid;
use super::drum::{KICK, drum_doc_with, pad_zone};
use super::sampler::{FR_A, S_A, layered_zones, sampler_doc};
use super::slicer::{LOOP, LOOP_FRAMES, MARKERS, sliced_zones, slicer_doc};
use super::*;
use atomik_model::{RackDoc, ZoneDoc};
use atomik_ui::RackView;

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

/// What the app feeds a view besides the document: the peaks of the samples and the live input
/// of the Graintable.
pub fn feed(v: &mut RackView) {
    v.set_sample_peaks(S_A, pyramid(FR_A, 2));
    v.set_sample_peaks(LOOP, pyramid(LOOP_FRAMES, 2));
}
