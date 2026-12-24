//! The skins of the FM Synth: Hardware, Synthwave and Arcade.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.fm-synth";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Arcade => Some(arcade()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0x4a, 0x33, 0x26),
        rgb(0x2e, 0x1f, 0x18),
        rgb(0x58, 0xd6, 0xc4),
    )
}

// PLACEHOLDER
fn synthwave() -> Look {
    placeholder(
        rgb(0x1a, 0x0d, 0x3c),
        rgb(0x38, 0x0a, 0x3a),
        rgb(0xff, 0xb2, 0x3d),
    )
}

// PLACEHOLDER
fn arcade() -> Look {
    placeholder(
        rgb(0x17, 0x17, 0x1c),
        rgb(0x08, 0x08, 0x0a),
        rgb(0xff, 0xe0, 0x3a),
    )
}
