//! The skins of the Auto Filter: Hardware, Synthwave and Rainforest.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.auto-filter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Rainforest => Some(rainforest()),
        _ => None,
    }
}

/// Moss-green steel with cream knobs.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x2c, 0x3a, 0x22),
        rgb(0x1a, 0x24, 0x14),
        rgb(0xe8, 0xdc, 0xb0),
        false,
    )
}

/// A neon filter curve sweeping over a night road.
fn synthwave() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x10, 0x14, 0x3a),
        rgb(0x3a, 0x10, 0x50),
        rgb(0x45, 0xe4, 0xf0),
        false,
    )
}

/// Layered wet leaves, deep greens and an orchid accent.
fn rainforest() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0c, 0x3b, 0x26),
        rgb(0x05, 0x20, 0x15),
        rgb(0xf0, 0x8a, 0xe0),
        false,
    )
}
