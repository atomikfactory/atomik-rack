//! The skins of the Dynamic EQ: Hardware, Loom and Reef.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.dynamic-eq";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Loom => Some(loom()),
        SkinId::Reef => Some(reef()),
        _ => None,
    }
}

/// Gunmetal with one colour for each band.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x3c, 0x42, 0x48),
        rgb(0x27, 0x2b, 0x30),
        rgb(0x8c, 0xd8, 0xff),
        false,
    )
}

/// Woven threads.
fn loom() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xd6, 0xc8, 0xb8),
        rgb(0xc0, 0xb0, 0xa0),
        rgb(0x6c, 0x14, 0x46),
        false,
    )
}

/// Corals and small fish on teal.
fn reef() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x07, 0x50, 0x5c),
        rgb(0x03, 0x2e, 0x38),
        rgb(0xff, 0xa4, 0x8a),
        false,
    )
}
