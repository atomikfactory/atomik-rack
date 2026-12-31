//! The skins of the Distortion: Hardware, Volcano and Punk.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.distortion";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Volcano => Some(volcano()),
        SkinId::Punk => Some(punk()),
        _ => None,
    }
}

/// Orange hammered paint.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xef, 0xa6, 0x6c),
        rgb(0xe6, 0x9a, 0x5f),
        rgb(0x20, 0x0c, 0x00),
        false,
    )
}

/// A black slope with molten streams.
fn volcano() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x14, 0x0a, 0x08),
        rgb(0x2c, 0x0c, 0x04),
        rgb(0xff, 0x78, 0x20),
        false,
    )
}

/// Torn paper and pins, black and hot pink.
fn punk() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0e, 0x0e, 0x10),
        rgb(0x18, 0x10, 0x1a),
        rgb(0xff, 0x3c, 0xac),
        false,
    )
}
