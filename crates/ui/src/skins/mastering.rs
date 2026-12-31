//! The skins of the Mastering: Hardware, Observatory and Onyx.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.mastering";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Observatory => Some(observatory()),
        SkinId::Onyx => Some(onyx()),
        _ => None,
    }
}

/// Champagne gold with deep engraving.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xe4, 0xd0, 0xa0),
        rgb(0xcc, 0xb4, 0x7e),
        rgb(0x34, 0x26, 0x0a),
        false,
    )
}

/// A dome and brass on night blue.
fn observatory() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0c, 0x18, 0x40),
        rgb(0x06, 0x0c, 0x24),
        rgb(0xe4, 0xb8, 0x58),
        false,
    )
}

/// Black stone with gold veins.
fn onyx() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x08, 0x08, 0x0a),
        rgb(0x14, 0x12, 0x10),
        rgb(0xd8, 0xac, 0x48),
        false,
    )
}
