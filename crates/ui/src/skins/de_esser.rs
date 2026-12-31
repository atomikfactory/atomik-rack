//! The skins of the De-Esser: Hardware, Silk and Serpent.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.de-esser";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Silk => Some(silk()),
        SkinId::Serpent => Some(serpent()),
        _ => None,
    }
}

/// Pearl white with lilac print.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xf0, 0xee, 0xf8),
        rgb(0xdc, 0xd8, 0xec),
        rgb(0x52, 0x30, 0x8c),
        false,
    )
}

/// Folds of champagne satin.
fn silk() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xec, 0xd8, 0xae),
        rgb(0xd6, 0xbc, 0x8c),
        rgb(0x60, 0x24, 0x0c),
        false,
    )
}

/// Emerald scales and a gold eye.
fn serpent() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x06, 0x44, 0x2c),
        rgb(0x02, 0x24, 0x18),
        rgb(0xf4, 0xd0, 0x38),
        false,
    )
}
