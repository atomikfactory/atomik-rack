//! The skins of the Character: Hardware, Tube Glow and Marble.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.character";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::TubeGlow => Some(tube_glow()),
        SkinId::Marble => Some(marble()),
        _ => None,
    }
}

/// Burgundy enamel with ivory.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x5c, 0x10, 0x28),
        rgb(0x3a, 0x08, 0x18),
        rgb(0xf2, 0xe8, 0xd0),
        false,
    )
}

/// Valve outlines in warm amber on black.
fn tube_glow() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0c, 0x08, 0x06),
        rgb(0x1c, 0x0e, 0x06),
        rgb(0xff, 0xb0, 0x28),
        false,
    )
}

/// White stone with grey and gold veins.
fn marble() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xe8, 0xe6, 0xe2),
        rgb(0xd4, 0xd0, 0xca),
        rgb(0x6a, 0x4c, 0x00),
        false,
    )
}
