//! The skins of the Semi-Modular: Hardware, Circuit and Laboratory.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.semi-modular";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Circuit => Some(circuit()),
        SkinId::Laboratory => Some(laboratory()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0xd8, 0xda, 0xdc),
        rgb(0xb9, 0xbd, 0xc1),
        rgb(0x1d, 0x3f, 0x66),
    )
}

// PLACEHOLDER
fn circuit() -> Look {
    placeholder(
        rgb(0x0f, 0x4a, 0x2c),
        rgb(0x07, 0x26, 0x1a),
        rgb(0xe2, 0xbc, 0x55),
    )
}

// PLACEHOLDER
fn laboratory() -> Look {
    placeholder(
        rgb(0xef, 0xe6, 0xcf),
        rgb(0xd9, 0xcc, 0xad),
        rgb(0x8a, 0x36, 0x00),
    )
}
