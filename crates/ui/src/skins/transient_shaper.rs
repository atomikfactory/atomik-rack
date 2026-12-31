//! The skins of the Transient Shaper: Hardware, Comic and Flint.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.transient-shaper";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Comic => Some(comic()),
        SkinId::Flint => Some(flint()),
        _ => None,
    }
}

/// Red hammered paint.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x8a, 0x1a, 0x12),
        rgb(0x60, 0x0e, 0x0a),
        rgb(0xff, 0xf0, 0xe0),
        false,
    )
}

/// A burst and halftone dots in four flat inks.
fn comic() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xf8, 0xe0, 0x48),
        rgb(0xf0, 0xc8, 0x30),
        rgb(0x8c, 0x0c, 0x30),
        false,
    )
}

/// Dark stone and struck sparks.
fn flint() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x34, 0x30, 0x2e),
        rgb(0x1c, 0x1a, 0x1a),
        rgb(0xff, 0xa0, 0x30),
        false,
    )
}
