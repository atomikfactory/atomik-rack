//! The skins of the Organ: Hardware, Cathedral and Jazz Club.

use crate::skin::{Ears, Look, PanelStyle, SkinId, Surface, light_tokens, rgb, skin_base};

/// The device type.
pub(crate) const TYPE: &str = "atomik.organ";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Cathedral => Some(cathedral()),
        SkinId::JazzClub => Some(jazz_club()),
        _ => None,
    }
}

/// Cream lacquer with wood ends.
fn hardware() -> Look {
    let top = rgb(0xf0, 0xe5, 0xc9);
    let accent = rgb(0x8c, 0x1f, 0x1a);
    let mut t = skin_base(
        top,
        rgb(0xdc, 0xcb, 0xa4),
        rgb(0x2b, 0x1a, 0x10),
        rgb(0x45, 0x30, 0x1f),
        rgb(0x6d, 0x35, 0x17),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    let style = PanelStyle {
        ears: Ears::Wood,
        surface: Surface::Lacquer,
        ..crate::skin::gear_style()
    };
    Look::new(t, accent, style)
}

// PLACEHOLDER
fn cathedral() -> Look {
    crate::skin::placeholder(
        rgb(0x3a, 0x38, 0x40),
        rgb(0x1b, 0x1a, 0x22),
        rgb(0x7f, 0xb4, 0xff),
    )
}

// PLACEHOLDER
fn jazz_club() -> Look {
    crate::skin::placeholder(
        rgb(0x5c, 0x12, 0x2a),
        rgb(0x2a, 0x06, 0x12),
        rgb(0xf0, 0xc0, 0x60),
    )
}
