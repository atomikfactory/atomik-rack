//! The skins of the Tonal Balance: Hardware, Tree Rings and Spice Market.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.tonal-balance";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::TreeRings => Some(tree_rings()),
        SkinId::SpiceMarket => Some(spice_market()),
        _ => None,
    }
}

/// Cream with a printed scale.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xf4, 0xee, 0xdc),
        rgb(0xe4, 0xdc, 0xc2),
        rgb(0x8c, 0x2a, 0x10),
        false,
    )
}

/// Cut wood in warm browns.
fn tree_rings() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x66, 0x3f, 0x22),
        rgb(0x42, 0x27, 0x15),
        rgb(0xff, 0xea, 0xc4),
        false,
    )
}

/// Heaps of ground colour.
fn spice_market() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x64, 0x1c, 0x0c),
        rgb(0x3c, 0x10, 0x06),
        rgb(0xff, 0xc8, 0x38),
        false,
    )
}
