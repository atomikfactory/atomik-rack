//! The skins of the Drum Machine: Hardware, Synthwave and Street.

use crate::skin::{Ears, Look, PanelStyle, SkinId, Surface, rgb, skin_base};

/// The device type.
pub(crate) const TYPE: &str = "atomik.drum-machine";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Street => Some(street()),
        _ => None,
    }
}

/// Dark grey with an orange band.
fn hardware() -> Look {
    let bottom = rgb(0x30, 0x33, 0x35);
    let accent = rgb(0xff, 0x8c, 0x42);
    let mut t = skin_base(
        rgb(0x42, 0x45, 0x47),
        bottom,
        rgb(0xf6, 0xf1, 0xe6),
        rgb(0xdc, 0xd6, 0xca),
        rgb(0x2a, 0x2c, 0x2e),
    );
    t.plate = bottom;
    crate::skin::gear_tokens(&mut t);
    let style = PanelStyle {
        ears: Ears::Metal,
        surface: Surface::Band(rgb(0xff, 0x7d, 0x2e)),
        ..crate::skin::gear_style()
    };
    Look::new(t, accent, style)
}

// PLACEHOLDER
fn synthwave() -> Look {
    crate::skin::placeholder(
        rgb(0x1c, 0x0f, 0x33),
        rgb(0x0a, 0x06, 0x18),
        rgb(0x3d, 0xff, 0xc8),
    )
}

// PLACEHOLDER
fn street() -> Look {
    crate::skin::placeholder(
        rgb(0xb4, 0xb0, 0xa8),
        rgb(0xb0, 0xac, 0xa4),
        rgb(0x5a, 0x10, 0x48),
    )
}
