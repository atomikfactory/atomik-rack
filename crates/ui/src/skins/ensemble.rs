//! The skins of the Ensemble: Hardware, Opal and Murmuration.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.ensemble";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Opal => Some(opal()),
        SkinId::Murmuration => Some(murmuration()),
        _ => None,
    }
}

/// Walnut lacquer with gold print.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x4c, 0x2c, 0x18),
        rgb(0x2a, 0x16, 0x0a),
        rgb(0xf0, 0xc8, 0x60),
        false,
    )
}

/// Milky iridescent bands.
fn opal() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xe4, 0xea, 0xe8),
        rgb(0xcf, 0xd8, 0xda),
        rgb(0x6a, 0x2a, 0x80),
        false,
    )
}

/// A flock of birds at dusk.
fn murmuration() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x39, 0x30, 0x4e),
        rgb(0x5a, 0x2e, 0x34),
        rgb(0xff, 0xc8, 0x96),
        false,
    )
}
