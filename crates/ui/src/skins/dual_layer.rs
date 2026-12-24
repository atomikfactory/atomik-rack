//! The skins of the Dual Layer: Hardware, Duotone and Strata.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.dual-layer";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Duotone => Some(duotone()),
        SkinId::Strata => Some(strata()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0xc9, 0xc2, 0xb4),
        rgb(0xb6, 0xae, 0x9f),
        rgb(0x5a, 0x2d, 0x0c),
    )
}

// PLACEHOLDER
fn duotone() -> Look {
    placeholder(
        rgb(0xf2, 0xed, 0xe2),
        rgb(0xdd, 0xd5, 0xc4),
        rgb(0x1f, 0x3f, 0x8f),
    )
}

// PLACEHOLDER
fn strata() -> Look {
    placeholder(
        rgb(0x6b, 0x3a, 0x24),
        rgb(0x33, 0x23, 0x1e),
        rgb(0xf0, 0xb3, 0x5a),
    )
}
