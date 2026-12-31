//! The skins of the Vocoder: Hardware, Synthwave and Tin Robot.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.vocoder";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::TinRobot => Some(tin_robot()),
        _ => None,
    }
}

/// Graphite with a printed band row, in mint.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x32, 0x36, 0x3a),
        rgb(0x1e, 0x21, 0x24),
        rgb(0x7c, 0xf0, 0xb8),
        false,
    )
}

/// A spectrum of bars in the shape of a mouth.
fn synthwave() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x1c, 0x08, 0x30),
        rgb(0x40, 0x08, 0x3c),
        rgb(0xff, 0x7a, 0xd0),
        false,
    )
}

/// Painted tin-toy plates and rivets, red and sky blue.
fn tin_robot() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x8c, 0xcd, 0xec),
        rgb(0x72, 0xb4, 0xd8),
        rgb(0x7a, 0x0c, 0x0c),
        false,
    )
}
