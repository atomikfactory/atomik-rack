//! The skins of the Gated Filter: Hardware, Synthwave and Film Noir.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.gated-filter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::FilmNoir => Some(film_noir()),
        _ => None,
    }
}

/// Black steel with a printed row of step lamps.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x17, 0x18, 0x1a),
        rgb(0x0a, 0x0b, 0x0c),
        rgb(0xff, 0x6a, 0x4d),
        false,
    )
}

/// A lit staircase.
fn synthwave() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x18, 0x0a, 0x34),
        rgb(0x2a, 0x0a, 0x44),
        rgb(0xff, 0x5a, 0xb0),
        false,
    )
}

/// Slats of blind light on dark grey, in pale ink.
fn film_noir() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x3a, 0x3c, 0x40),
        rgb(0x22, 0x24, 0x28),
        rgb(0xf0, 0xec, 0xd8),
        false,
    )
}
