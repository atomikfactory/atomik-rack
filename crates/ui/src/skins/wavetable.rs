//! The skins of the Wavetable Synth: Hardware, Synthwave and Contour.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.wavetable-synth";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Contour => Some(contour()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0xd3, 0xd6, 0xd8),
        rgb(0xbc, 0xc0, 0xc4),
        rgb(0x17, 0x47, 0xa0),
    )
}

// PLACEHOLDER
fn synthwave() -> Look {
    placeholder(
        rgb(0x12, 0x18, 0x3e),
        rgb(0x2a, 0x0c, 0x48),
        rgb(0x4c, 0xe0, 0xff),
    )
}

// PLACEHOLDER
fn contour() -> Look {
    placeholder(
        rgb(0xec, 0xe7, 0xd3),
        rgb(0xd6, 0xd0, 0xb6),
        rgb(0x1d, 0x4d, 0x34),
    )
}
