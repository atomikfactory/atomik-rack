//! The skins of the Physical Model: Hardware, Crystal and Bronze.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.physical";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Crystal => Some(crystal()),
        SkinId::Bronze => Some(bronze()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0xda, 0xba, 0x78),
        rgb(0xc6, 0xa8, 0x66),
        rgb(0x2a, 0x16, 0x04),
    )
}

// PLACEHOLDER
fn crystal() -> Look {
    placeholder(
        rgb(0xe4, 0xf1, 0xf7),
        rgb(0xc4, 0xdb, 0xe8),
        rgb(0x0c, 0x3f, 0x66),
    )
}

// PLACEHOLDER
fn bronze() -> Look {
    placeholder(
        rgb(0x5a, 0x41, 0x28),
        rgb(0x24, 0x30, 0x2a),
        rgb(0x7f, 0xd8, 0xb4),
    )
}
