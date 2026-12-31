//! The skins of the Pitch Correction: Hardware, Sheet Music and Hummingbird.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.pitch-correction";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::SheetMusic => Some(sheet_music()),
        SkinId::Hummingbird => Some(hummingbird()),
        _ => None,
    }
}

/// White and rose gold.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xf8, 0xf4, 0xf2),
        rgb(0xea, 0xd8, 0xd4),
        rgb(0x8a, 0x3c, 0x34),
        false,
    )
}

/// Cream paper, staves and black ink.
fn sheet_music() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xf6, 0xee, 0xcf),
        rgb(0xec, 0xe0, 0xbc),
        rgb(0x14, 0x10, 0x0c),
        true,
    )
}

/// Emerald and ruby feathers.
fn hummingbird() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x04, 0x51, 0x40),
        rgb(0x02, 0x28, 0x25),
        rgb(0xff, 0xa0, 0xb6),
        false,
    )
}
