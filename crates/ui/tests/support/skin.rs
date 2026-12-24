//! The three instruments that have a skin, with realistic content.

use super::drum::{KICK, drum_doc_with, pad_zone};
use super::*;
use atomik_model::RackDoc;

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

pub fn bass() -> (&'static str, RackDoc) {
    let mut doc = reference_doc();
    let mut d = device("bass", "atomik.mono-bass", "Mono Bass");
    d.params.insert("filter.cutoff".into(), 900.0);
    d.patch_name = "Rubber Sub".into();
    doc.devices = vec![d];
    doc.cables.clear();
    ("bass", doc)
}

pub fn organ() -> (&'static str, RackDoc) {
    let mut doc = reference_doc();
    let mut d = device("organ", "atomik.organ", "Organ");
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
        d.params.insert(k.into(), v);
    }
    doc.devices = vec![d];
    doc.cables.clear();
    ("organ", doc)
}

pub fn drums() -> (&'static str, RackDoc) {
    let mut doc = single(drum_doc_with(None), "drums");
    let d = &mut doc.devices[0];
    d.zones = (1..=16u8)
        .map(|pad| {
            let asset = if pad == 1 {
                KICK.to_string()
            } else {
                format!("{pad:064x}")
            };
            pad_zone(&asset, pad, (1, 127))
        })
        .collect();
    let meta = doc.assets[KICK].clone();
    for pad in 1..=16u8 {
        let asset = if pad == 1 {
            KICK.to_string()
        } else {
            format!("{pad:064x}")
        };
        let mut m = meta.clone();
        m.original_name = format!("{}.wav", NAMES[usize::from(pad - 1)]);
        doc.assets.insert(asset, m);
    }
    ("drums", doc)
}
