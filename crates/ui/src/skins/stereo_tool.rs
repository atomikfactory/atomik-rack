//! The skins of the Stereo Tool: Hardware, Butterfly and Mirror Ball.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.stereo-tool";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Butterfly => Some(butterfly()),
        SkinId::MirrorBall => Some(mirror_ball()),
        _ => None,
    }
}

/// Two mirrored halves, silver and graphite.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x3a, 0x3e, 0x44),
        rgb(0x22, 0x24, 0x2a),
        rgb(0xe8, 0xec, 0xf0),
        false,
    )
}

/// Symmetric wings.
fn butterfly() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x22, 0x10, 0x3c),
        rgb(0x10, 0x08, 0x1e),
        rgb(0x60, 0xd8, 0xff),
        false,
    )
}

/// Facets and spots of light.
fn mirror_ball() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x1a, 0x1c, 0x2c),
        rgb(0x0a, 0x0a, 0x14),
        rgb(0xf0, 0xa8, 0xf8),
        false,
    )
}
