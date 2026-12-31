//! The skins of the Compressor: Hardware, Hydraulic and Origami.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.compressor";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Hydraulic => Some(hydraulic()),
        SkinId::Origami => Some(origami()),
        _ => None,
    }
}

/// Pale blue-silver with large black knobs.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xc8, 0xd8, 0xe4),
        rgb(0xab, 0xbf, 0xce),
        rgb(0x10, 0x24, 0x3c),
        false,
    )
}

/// An oil-dark press with pistons and warning red.
fn hydraulic() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x24, 0x1c, 0x14),
        rgb(0x12, 0x0e, 0x0a),
        rgb(0xff, 0x5c, 0x48),
        false,
    )
}

/// Folded planes in indigo and white.
fn origami() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x26, 0x2a, 0x74),
        rgb(0x14, 0x16, 0x4a),
        rgb(0xf0, 0xf0, 0xff),
        true,
    )
}
