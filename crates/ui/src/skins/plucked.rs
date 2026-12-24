//! The skins of the Plucked Strings: Hardware, Sunburst and Fiesta.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.plucked";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Sunburst => Some(sunburst()),
        SkinId::Fiesta => Some(fiesta()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0xe3, 0xc6, 0x91),
        rgb(0xcf, 0xae, 0x74),
        rgb(0x4a, 0x1e, 0x0a),
    )
}

// PLACEHOLDER
fn sunburst() -> Look {
    placeholder(
        rgb(0x6c, 0x38, 0x08),
        rgb(0x18, 0x0a, 0x04),
        rgb(0xff, 0xc2, 0x4a),
    )
}

// PLACEHOLDER
fn fiesta() -> Look {
    placeholder(
        rgb(0x7a, 0x0f, 0x14),
        rgb(0x18, 0x05, 0x06),
        rgb(0xff, 0xd9, 0xd0),
    )
}
