//! The skins of the Bass Amp: Hardware, Subway and Redwood.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.bass-amp";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Subway => Some(subway()),
        SkinId::Redwood => Some(redwood()),
        _ => None,
    }
}

/// Black grained cover with silver piping and a grille.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x12, 0x12, 0x12),
        rgb(0x1e, 0x1d, 0x1c),
        rgb(0xd0, 0xd4, 0xd8),
        false,
    )
}

/// White tiles and a deep blue band.
fn subway() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xee, 0xf2, 0xee),
        rgb(0xd8, 0xde, 0xd8),
        rgb(0x0a, 0x2a, 0x70),
        false,
    )
}

/// Bark and heartwood.
fn redwood() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x6a, 0x24, 0x16),
        rgb(0x42, 0x14, 0x0c),
        rgb(0xff, 0xc4, 0xa0),
        false,
    )
}
