//! The skins of the Saturation: Hardware, Ember and Watercolour.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.saturation";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Ember => Some(ember()),
        SkinId::Watercolour => Some(watercolour()),
        _ => None,
    }
}

/// Polished copper.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xe2, 0xae, 0x91),
        rgb(0xd1, 0x9e, 0x82),
        rgb(0x2c, 0x0e, 0x00),
        false,
    )
}

/// Glowing coals.
fn ember() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x38, 0x0e, 0x06),
        rgb(0x1c, 0x06, 0x02),
        rgb(0xff, 0xa4, 0x48),
        false,
    )
}

/// Wet washes on white paper.
fn watercolour() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xfa, 0xf8, 0xf2),
        rgb(0xe8, 0xee, 0xf2),
        rgb(0x1c, 0x5a, 0x8c),
        true,
    )
}
