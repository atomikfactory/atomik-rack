//! The skins of the Grain Sampler: Hardware, Dunes and Nebula.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.granular";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Dunes => Some(dunes()),
        SkinId::Nebula => Some(nebula()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0xcd, 0xb8, 0x94),
        rgb(0xc2, 0xac, 0x86),
        rgb(0x4a, 0x26, 0x06),
    )
}

// PLACEHOLDER
fn dunes() -> Look {
    placeholder(
        rgb(0x6e, 0x3a, 0x2c),
        rgb(0x2c, 0x18, 0x30),
        rgb(0xff, 0xb4, 0x6a),
    )
}

// PLACEHOLDER
fn nebula() -> Look {
    placeholder(
        rgb(0x1c, 0x0c, 0x28),
        rgb(0x06, 0x04, 0x0c),
        rgb(0xff, 0x7a, 0xb8),
    )
}
