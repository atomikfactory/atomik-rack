//! The skins of the Gain Tool: Hardware, Barometer and Chalk.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.gain-tool";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Barometer => Some(barometer()),
        SkinId::Chalk => Some(chalk()),
        _ => None,
    }
}

/// Plain bright aluminium with one red line.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xe0, 0xe2, 0xe4),
        rgb(0xc6, 0xc9, 0xcc),
        rgb(0x9c, 0x0c, 0x0c),
        false,
    )
}

/// Mahogany and a brass dial.
fn barometer() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x5a, 0x1c, 0x14),
        rgb(0x34, 0x0c, 0x08),
        rgb(0xe8, 0xc4, 0x74),
        false,
    )
}

/// A blackboard with chalk lettering.
fn chalk() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x24, 0x34, 0x2c),
        rgb(0x16, 0x23, 0x1d),
        rgb(0xff, 0xf2, 0xb0),
        false,
    )
}
