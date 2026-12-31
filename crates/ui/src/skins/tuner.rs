//! The skins of the Tuner: Hardware, Strobe and Luthier.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.tuner";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Strobe => Some(strobe()),
        SkinId::Luthier => Some(luthier()),
        _ => None,
    }
}

/// Black and chrome.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0a, 0x0b, 0x0d),
        rgb(0x1c, 0x1e, 0x22),
        rgb(0xe4, 0xe8, 0xee),
        false,
    )
}

/// Turning stripes, black and white, in amber.
fn strobe() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x1a, 0x1a, 0x1a),
        rgb(0x06, 0x06, 0x06),
        rgb(0xff, 0xb0, 0x00),
        false,
    )
}

/// A workbench with shavings and spruce.
fn luthier() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xdc, 0xbc, 0x8c),
        rgb(0xca, 0xa8, 0x72),
        rgb(0x40, 0x20, 0x0c),
        false,
    )
}
