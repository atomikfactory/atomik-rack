//! The skins of the Space Reverb: Hardware, Galaxy and Moon Base.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.space-reverb";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Galaxy => Some(galaxy()),
        SkinId::MoonBase => Some(moon_base()),
        _ => None,
    }
}

/// A white spacecraft panel with orange tags.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xec, 0xee, 0xf0),
        rgb(0xd2, 0xd5, 0xd9),
        rgb(0x94, 0x36, 0x00),
        false,
    )
}

/// A tilted spiral of stars on indigo.
fn galaxy() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x1a, 0x10, 0x54),
        rgb(0x08, 0x06, 0x2a),
        rgb(0xc8, 0xb4, 0xff),
        false,
    )
}

/// Grey dust and domes under a black sky.
fn moon_base() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x08, 0x08, 0x0a),
        rgb(0x34, 0x34, 0x3a),
        rgb(0x8c, 0xe0, 0xff),
        false,
    )
}
