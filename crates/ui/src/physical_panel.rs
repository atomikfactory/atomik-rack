//! The Physical Model rack panel: the generated layout with the params gathered by what they
//! shape (INSTRUMENT, RESONATOR, EXCITER, then the section of the chosen resonator and exciter: STRING,
//! BAR, PIPE, BREATH, BOW, INPUT, and last BODY, OUTPUT, PLAY) instead of by key prefix.
//!
//! The device has nothing to display (no waveform, no strip), so the panel is the generic one with
//! its own sections, in the order a sound is made: which resonator and which exciter, how the
//! resonator rings and how it is set going, the settings that are only for one resonator or one
//! exciter, the body it sounds through, the output and the playing response. The controls are
//! labelled by the generic rule (the param name for a param with no key group, the last key
//! segment for the others), which reads well in these sections.

use crate::autolayout::{self, PanelSpec};
use atomik_device_sdk::DeviceDescriptor;

/// Type id of the Physical Model device.
pub const PHYSICAL_TYPE: &str = "atomik.physical";

/// The sections in layout order.
const SECTION_ORDER: [&str; 12] = [
    "instrument",
    "resonator",
    "exciter",
    "string",
    "bar",
    "pipe",
    "breath",
    "bow",
    "input",
    "body",
    "output",
    "play",
];

/// The section of a param key.
fn section_prefix(key: &str) -> &str {
    match key {
        "voices" | "model" | "exciter" => "instrument",
        "res.decay" | "res.brightness" | "res.release" => "resonator",
        "exc.position" | "exc.hardness" | "exc.attack" => "exciter",
        "body" | "body.mix" => "body",
        "out.gain" | "out.width" => "output",
        "vel.sens" | "press.amount" | "bend.range" => "play",
        _ => autolayout::group_prefix(key),
    }
}

/// The panel of `atomik.physical`: the generated layout in twelve sections; the back is the
/// generic socket layout.
pub fn physical_layout(desc: &DeviceDescriptor) -> PanelSpec {
    autolayout::auto_layout_with_sections(desc, section_prefix, &SECTION_ORDER)
}
