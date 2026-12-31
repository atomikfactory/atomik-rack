//! The skins of the Reverb: Hardware, Moonlit Lake and Temple.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.reverb";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::MoonlitLake => Some(moonlit_lake()),
        SkinId::Temple => Some(temple()),
        _ => None,
    }
}

/// A dark green spring tank with its coiled spring.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x11, 0x30, 0x24),
        rgb(0x07, 0x1a, 0x12),
        rgb(0xc8, 0xe8, 0x9c),
        false,
    )
}

/// A moon path on still water.
fn moonlit_lake() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x10, 0x24, 0x4a),
        rgb(0x04, 0x0c, 0x1c),
        rgb(0xdc, 0xe8, 0xff),
        false,
    )
}

/// Rows of columns in warm sandstone.
fn temple() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xe0, 0xbe, 0x91),
        rgb(0xcb, 0xa6, 0x78),
        rgb(0x5a, 0x1c, 0x08),
        false,
    )
}
