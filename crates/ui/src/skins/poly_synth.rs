//! The skins of the Poly Synth: Hardware, Synthwave and Aurora.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.poly-synth";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Aurora => Some(aurora()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0x1f, 0x2a, 0x4a),
        rgb(0x11, 0x18, 0x30),
        rgb(0xe8, 0xdf, 0xc4),
    )
}

// PLACEHOLDER
fn synthwave() -> Look {
    placeholder(
        rgb(0x24, 0x10, 0x48),
        rgb(0x0d, 0x08, 0x26),
        rgb(0xff, 0x6a, 0xd0),
    )
}

// PLACEHOLDER
fn aurora() -> Look {
    placeholder(
        rgb(0x0f, 0x2e, 0x34),
        rgb(0x05, 0x0f, 0x18),
        rgb(0x5e, 0xe8, 0xa0),
    )
}
