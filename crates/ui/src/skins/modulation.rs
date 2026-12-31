//! The skins of the Modulation: Hardware, Synthwave and Kaleidoscope.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.modulation";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Kaleidoscope => Some(kaleidoscope()),
        _ => None,
    }
}

/// Turquoise enamel with white print.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x06, 0x46, 0x4a),
        rgb(0x03, 0x2c, 0x30),
        rgb(0xf4, 0xff, 0xfc),
        false,
    )
}

/// A tunnel of sine ribbons.
fn synthwave() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0a, 0x10, 0x30),
        rgb(0x35, 0x12, 0x60),
        rgb(0xc8, 0x8a, 0xff),
        false,
    )
}

/// Mirrored facets in jewel colours.
fn kaleidoscope() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x14, 0x10, 0x52),
        rgb(0x3c, 0x08, 0x38),
        rgb(0xff, 0xd2, 0x3c),
        false,
    )
}
