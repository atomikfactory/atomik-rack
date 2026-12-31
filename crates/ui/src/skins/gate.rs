//! The skins of the Gate: Hardware, Castle and Shoji.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.gate";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Castle => Some(castle()),
        SkinId::Shoji => Some(shoji()),
        _ => None,
    }
}

/// Charcoal with one red stripe.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x2a, 0x2a, 0x2c),
        rgb(0x1a, 0x1a, 0x1c),
        rgb(0xff, 0x62, 0x5e),
        false,
    )
}

/// A portcullis in a stone arch.
fn castle() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x4b, 0x47, 0x42),
        rgb(0x2c, 0x29, 0x26),
        rgb(0xff, 0xe0, 0xa0),
        false,
    )
}

/// A paper screen with a dark wooden lattice.
fn shoji() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xf0, 0xe8, 0xd8),
        rgb(0xe2, 0xd6, 0xc0),
        rgb(0x3a, 0x1c, 0x0c),
        false,
    )
}
