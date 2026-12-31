//! The skins of the Spectrum: Hardware, Synthwave and Prism.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.spectrum";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Prism => Some(prism()),
        _ => None,
    }
}

/// A cream laboratory analyser.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xe8, 0xe0, 0xc4),
        rgb(0xd4, 0xca, 0xa8),
        rgb(0x6c, 0x2c, 0x00),
        true,
    )
}

/// A wall of falling bars.
fn synthwave() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x06, 0x0a, 0x2c),
        rgb(0x24, 0x08, 0x4c),
        rgb(0x8c, 0xff, 0x6a),
        false,
    )
}

/// A crystal block splitting light on black.
fn prism() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x05, 0x05, 0x06),
        rgb(0x10, 0x10, 0x18),
        rgb(0xc0, 0xe8, 0xff),
        false,
    )
}
