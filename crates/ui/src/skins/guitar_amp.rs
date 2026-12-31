//! The skins of the Guitar Amp: Hardware, Stage and Desert Road.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.guitar-amp";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Stage => Some(stage()),
        SkinId::DesertRoad => Some(desert_road()),
        _ => None,
    }
}

/// Woven tweed with a brown grille and a leather handle.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xda, 0xb8, 0x75),
        rgb(0xc6, 0xa2, 0x5e),
        rgb(0x38, 0x18, 0x0a),
        false,
    )
}

/// Spotlights and haze, black and chrome.
fn stage() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x10, 0x10, 0x14),
        rgb(0x26, 0x24, 0x2e),
        rgb(0xe0, 0xe8, 0xf8),
        false,
    )
}

/// Rust, heat and a long road.
fn desert_road() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x7a, 0x34, 0x12),
        rgb(0x4a, 0x1c, 0x0a),
        rgb(0xff, 0xe0, 0xb0),
        false,
    )
}
