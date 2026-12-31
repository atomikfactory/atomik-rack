//! The skins of the Rotary Speaker: Hardware, Carousel and Cyclone.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.rotary-speaker";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Carousel => Some(carousel()),
        SkinId::Cyclone => Some(cyclone()),
        _ => None,
    }
}

/// A walnut cabinet with louvres.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x5c, 0x32, 0x18),
        rgb(0x3a, 0x1e, 0x0c),
        rgb(0xf8, 0xe6, 0xc0),
        false,
    )
}

/// Fairground stripes and bulbs in red and cream.
fn carousel() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x8c, 0x14, 0x20),
        rgb(0x5e, 0x0a, 0x14),
        rgb(0xff, 0xe9, 0xa8),
        false,
    )
}

/// A spiral cloud in slate and ice blue.
fn cyclone() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x3a, 0x47, 0x58),
        rgb(0x20, 0x29, 0x34),
        rgb(0xbf, 0xea, 0xff),
        false,
    )
}
