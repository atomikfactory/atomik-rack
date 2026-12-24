//! The skins of the Six-Op FM: Hardware, Constellation and Cockpit.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.fm6-synth";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Constellation => Some(constellation()),
        SkinId::Cockpit => Some(cockpit()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0x3e, 0x46, 0x50),
        rgb(0x33, 0x3a, 0x42),
        rgb(0x9f, 0xd0, 0xff),
    )
}

// PLACEHOLDER
fn constellation() -> Look {
    placeholder(
        rgb(0x10, 0x1a, 0x3a),
        rgb(0x05, 0x08, 0x14),
        rgb(0xcf, 0xe0, 0xff),
    )
}

// PLACEHOLDER
fn cockpit() -> Look {
    placeholder(
        rgb(0x1c, 0x1d, 0x1d),
        rgb(0x10, 0x11, 0x11),
        rgb(0xff, 0xb0, 0x00),
    )
}
