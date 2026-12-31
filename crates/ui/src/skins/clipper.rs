//! The skins of the Clipper: Hardware, Razor and Canyon.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.clipper";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Razor => Some(razor()),
        SkinId::Canyon => Some(canyon()),
        _ => None,
    }
}

/// Safety yellow with a black hazard edge.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xf6, 0xc4, 0x16),
        rgb(0xdc, 0xa8, 0x0a),
        rgb(0x14, 0x14, 0x14),
        false,
    )
}

/// Cold steel with one clean cut.
fn razor() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xb0, 0xbe, 0xc8),
        rgb(0x9e, 0xab, 0xb7),
        rgb(0x5c, 0x06, 0x10),
        false,
    )
}

/// Flat-topped mesas in orange and plum.
fn canyon() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x70, 0x2c, 0x4c),
        rgb(0x3c, 0x14, 0x30),
        rgb(0xff, 0xb0, 0x60),
        false,
    )
}
