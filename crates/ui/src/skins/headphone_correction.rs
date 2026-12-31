//! The skins of the Headphone Correction: Hardware, Anatomy and Snowfall.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.headphone-correction";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Anatomy => Some(anatomy()),
        SkinId::Snowfall => Some(snowfall()),
        _ => None,
    }
}

/// Soft grey with a silver ring.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xc2, 0xc2, 0xc6),
        rgb(0xac, 0xac, 0xb2),
        rgb(0x26, 0x26, 0x6a),
        false,
    )
}

/// A sepia engraving of an ear.
fn anatomy() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xe2, 0xcc, 0xa4),
        rgb(0xcd, 0xb2, 0x86),
        rgb(0x52, 0x26, 0x0c),
        false,
    )
}

/// Quiet blue-white with slow flakes.
fn snowfall() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xdc, 0xec, 0xfa),
        rgb(0xc0, 0xd8, 0xee),
        rgb(0x1c, 0x4a, 0x80),
        false,
    )
}
