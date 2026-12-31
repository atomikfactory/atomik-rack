//! The skins of the Crusher: Hardware, Glitch and Mosaic.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.crusher";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Glitch => Some(glitch()),
        SkinId::Mosaic => Some(mosaic()),
        _ => None,
    }
}

/// Galvanised steel and rivets.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xb8, 0xbf, 0xc0),
        rgb(0xa5, 0xab, 0xae),
        rgb(0x0c, 0x1c, 0x24),
        false,
    )
}

/// Shifted colour bars on black.
fn glitch() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x06, 0x06, 0x08),
        rgb(0x0e, 0x0a, 0x16),
        rgb(0x30, 0xff, 0xe0),
        false,
    )
}

/// Small terracotta and blue tiles.
fn mosaic() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x73, 0x34, 0x1e),
        rgb(0x51, 0x22, 0x15),
        rgb(0xd8, 0xf4, 0xff),
        false,
    )
}
