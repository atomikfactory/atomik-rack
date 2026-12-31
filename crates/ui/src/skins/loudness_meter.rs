//! The skins of the Loudness Meter: Hardware, Lighthouse and Test Card.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.loudness-meter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Lighthouse => Some(lighthouse()),
        SkinId::TestCard => Some(test_card()),
        _ => None,
    }
}

/// Broadcast grey with green and red marks.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x43, 0x46, 0x49),
        rgb(0x32, 0x34, 0x37),
        rgb(0x9c, 0xff, 0xb0),
        false,
    )
}

/// A beam over a night sea.
fn lighthouse() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0a, 0x20, 0x38),
        rgb(0x04, 0x10, 0x1e),
        rgb(0xff, 0xf0, 0x9c),
        false,
    )
}

/// Colour blocks and circles of our own design.
fn test_card() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x30, 0x30, 0x3a),
        rgb(0x1c, 0x1c, 0x24),
        rgb(0x40, 0xe8, 0xff),
        false,
    )
}
