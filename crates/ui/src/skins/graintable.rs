//! The skins of the Graintable: Hardware, Ink and Storm.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.graintable";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Ink => Some(ink()),
        SkinId::Storm => Some(storm()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0x17, 0x50, 0x5c),
        rgb(0x0c, 0x32, 0x3c),
        rgb(0xf1, 0xe6, 0xc8),
    )
}

// PLACEHOLDER
fn ink() -> Look {
    placeholder(
        rgb(0xf4, 0xf3, 0xee),
        rgb(0xe0, 0xde, 0xd6),
        rgb(0x10, 0x10, 0x2a),
    )
}

// PLACEHOLDER
fn storm() -> Look {
    placeholder(
        rgb(0x35, 0x40, 0x4c),
        rgb(0x1b, 0x22, 0x2c),
        rgb(0xc8, 0xe4, 0xff),
    )
}
