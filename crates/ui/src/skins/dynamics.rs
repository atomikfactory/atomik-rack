//! The skins of the Dynamics: Hardware, Vault and Wrought Iron.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.dynamics";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Vault => Some(vault()),
        SkinId::WroughtIron => Some(wrought_iron()),
        _ => None,
    }
}

/// Olive and black halves.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x45, 0x4a, 0x20),
        rgb(0x12, 0x14, 0x0a),
        rgb(0xf0, 0xe6, 0x90),
        false,
    )
}

/// A round door with bolts, in steel and brass.
fn vault() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xb4, 0xb9, 0xbf),
        rgb(0xa8, 0xac, 0xb2),
        rgb(0x2c, 0x1c, 0x00),
        false,
    )
}

/// Iron scrolls on a dusk green.
fn wrought_iron() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x1e, 0x3a, 0x34),
        rgb(0x10, 0x22, 0x1e),
        rgb(0xe8, 0xb4, 0x8c),
        false,
    )
}
