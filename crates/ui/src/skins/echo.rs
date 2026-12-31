//! The skins of the Echo: Hardware, Synthwave and Alpine.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.echo";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Alpine => Some(alpine()),
        _ => None,
    }
}

/// Black crackle with a printed tape path in green.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x1a, 0x1e, 0x1a),
        rgb(0x0c, 0x10, 0x0c),
        rgb(0x6e, 0xe0, 0x7a),
        false,
    )
}

/// Receding neon frames.
fn synthwave() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x08, 0x06, 0x2a),
        rgb(0x2c, 0x08, 0x50),
        rgb(0x6c, 0xf0, 0xd8),
        false,
    )
}

/// Mountain ridges fading into mist.
fn alpine() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xbc, 0xd0, 0xdc),
        rgb(0xe0, 0xe8, 0xee),
        rgb(0x12, 0x3c, 0x5c),
        false,
    )
}
