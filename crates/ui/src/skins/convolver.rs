//! The skins of the Convolver: Hardware, Blueprint and Cavern.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.convolver";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Blueprint => Some(blueprint()),
        SkinId::Cavern => Some(cavern()),
        _ => None,
    }
}

/// An ivory instrument of an architect, finely engraved.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xf2, 0xea, 0xd2),
        rgb(0xdf, 0xd4, 0xb4),
        rgb(0x3c, 0x34, 0x28),
        false,
    )
}

/// Drafting blue with the white plan of a hall.
fn blueprint() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0d, 0x47, 0x89),
        rgb(0x08, 0x33, 0x62),
        rgb(0xff, 0xff, 0xff),
        false,
    )
}

/// Stalactites in lantern light.
fn cavern() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x2a, 0x1c, 0x14),
        rgb(0x0e, 0x08, 0x06),
        rgb(0xff, 0xb8, 0x4a),
        false,
    )
}
