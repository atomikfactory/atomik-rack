//! The skins of the Duck: Hardware, Synthwave and Tide.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.duck";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Tide => Some(tide()),
        _ => None,
    }
}

/// Navy with white signal arrows.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0a, 0x1a, 0x44),
        rgb(0x05, 0x0e, 0x28),
        rgb(0xdc, 0xe6, 0xff),
        false,
    )
}

/// A pulse of concentric rings.
fn synthwave() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x12, 0x08, 0x2c),
        rgb(0x30, 0x0a, 0x5a),
        rgb(0x54, 0xff, 0xc0),
        false,
    )
}

/// Pale sand and lines of foam.
fn tide() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xea, 0xdc, 0xbc),
        rgb(0xd8, 0xc6, 0x9c),
        rgb(0x0c, 0x46, 0x50),
        false,
    )
}
