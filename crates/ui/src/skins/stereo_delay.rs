//! The skins of the Stereo Delay: Hardware, Synthwave and Ping Pong.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.stereo-delay";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::PingPong => Some(ping_pong()),
        _ => None,
    }
}

/// A sky-blue unit of two channels.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x9c, 0xd0, 0xee),
        rgb(0x7c, 0xb4, 0xd8),
        rgb(0x0c, 0x2c, 0x6a),
        false,
    )
}

/// Two suns, one on each side.
fn synthwave() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x24, 0x08, 0x3a),
        rgb(0x52, 0x14, 0x38),
        rgb(0xff, 0xb0, 0x3c),
        false,
    )
}

/// A green table, white lines and an orange ball.
fn ping_pong() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x08, 0x53, 0x2f),
        rgb(0x07, 0x39, 0x21),
        rgb(0xff, 0xc0, 0x8a),
        false,
    )
}
