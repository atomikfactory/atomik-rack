//! The skins of the Env Filter: Hardware, Funk and Tree Frog.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.env-filter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Funk => Some(funk()),
        SkinId::TreeFrog => Some(tree_frog()),
        _ => None,
    }
}

/// Purple sparkle paint and chrome.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x3a, 0x17, 0x60),
        rgb(0x20, 0x0c, 0x3a),
        rgb(0xd9, 0xd4, 0xf0),
        false,
    )
}

/// Curved stripes of the seventies, brown, orange and cream.
fn funk() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x4a, 0x24, 0x10),
        rgb(0x2c, 0x14, 0x08),
        rgb(0xff, 0x9a, 0x2e),
        false,
    )
}

/// Lime skin, black bands and a red-orange accent.
fn tree_frog() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xb6, 0xdc, 0x3c),
        rgb(0x9c, 0xc6, 0x2a),
        rgb(0x8a, 0x1c, 0x00),
        false,
    )
}
