//! The skins of the Sampler: Hardware, Cassette and Vinyl.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.sampler";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Cassette => Some(cassette()),
        SkinId::Vinyl => Some(vinyl()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0xc8, 0xc5, 0xbb),
        rgb(0xab, 0xa8, 0x9d),
        rgb(0x1c, 0x3c, 0x5c),
    )
}

// PLACEHOLDER
fn cassette() -> Look {
    placeholder(
        rgb(0x2f, 0x2d, 0x2b),
        rgb(0x19, 0x18, 0x17),
        rgb(0xff, 0x9a, 0x4c),
    )
}

// PLACEHOLDER
fn vinyl() -> Look {
    placeholder(
        rgb(0x14, 0x14, 0x14),
        rgb(0x05, 0x05, 0x05),
        rgb(0xe8, 0x5a, 0x4a),
    )
}
