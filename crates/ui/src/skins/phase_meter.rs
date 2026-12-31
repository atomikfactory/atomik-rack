//! The skins of the Phase Meter: Hardware, Orbit and Compass.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.phase-meter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Orbit => Some(orbit()),
        SkinId::Compass => Some(compass()),
        _ => None,
    }
}

/// An olive field oscilloscope.
fn hardware() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x49, 0x4c, 0x2b),
        rgb(0x32, 0x35, 0x1c),
        rgb(0xc8, 0xff, 0x90),
        false,
    )
}

/// Planets on crossed orbits.
fn orbit() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0x0e, 0x0e, 0x30),
        rgb(0x1e, 0x14, 0x44),
        rgb(0xff, 0x9c, 0x6c),
        false,
    )
}

/// A sea chart and a compass rose.
fn compass() -> Look {
    // PLACEHOLDER
    placeholder(
        rgb(0xd4, 0xdc, 0xc4),
        rgb(0xbe, 0xc8, 0xac),
        rgb(0x7a, 0x24, 0x10),
        false,
    )
}
