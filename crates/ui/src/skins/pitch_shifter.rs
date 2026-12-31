//! The skins of the Pitch Shifter: Hardware, Staircase and Balloon.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.pitch-shifter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Staircase => Some(staircase()),
        SkinId::Balloon => Some(balloon()),
        _ => None,
    }
}

/// Cobalt with white up and down arrows.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x10, 0x36, 0x8c),
        rgb(0x08, 0x1e, 0x58),
        rgb(0xf2, 0xf6, 0xff),
        false,
    )
}

/// Isometric steps in three flat tones.
fn staircase() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xd8, 0xc4, 0xa8),
        rgb(0xc2, 0xaa, 0x8c),
        rgb(0x14, 0x3c, 0x66),
        false,
    )
}

/// Hot-air balloons in a pale morning sky.
fn balloon() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xcf, 0xe4, 0xf4),
        rgb(0xf2, 0xd8, 0xc8),
        rgb(0x8c, 0x20, 0x38),
        false,
    )
}
