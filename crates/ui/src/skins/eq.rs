//! The skins of the EQ: Hardware, Synthwave and Botanical.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.eq";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Botanical => Some(botanical()),
        _ => None,
    }
}

/// A blue-grey console with coloured knob caps.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x38, 0x49, 0x58),
        rgb(0x27, 0x34, 0x41),
        rgb(0xff, 0xf4, 0xd0),
        false,
    )
}

/// Equaliser mountains.
fn synthwave() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x14, 0x0c, 0x40),
        rgb(0x46, 0x10, 0x4a),
        rgb(0x5a, 0xd8, 0xff),
        false,
    )
}

/// Pressed leaves on cream paper.
fn botanical() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xf2, 0xec, 0xd6),
        rgb(0xe2, 0xdc, 0xbc),
        rgb(0x1c, 0x4a, 0x18),
        true,
    )
}
