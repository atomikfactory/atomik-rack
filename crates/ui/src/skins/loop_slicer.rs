//! The skins of the Loop Slicer: Hardware, Synthwave and Paper Cut.

use crate::skin::{Look, SkinId, placeholder, rgb};

/// The device type.
pub(crate) const TYPE: &str = "atomik.loop-slicer";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::PaperCut => Some(paper_cut()),
        _ => None,
    }
}

// PLACEHOLDER
fn hardware() -> Look {
    placeholder(
        rgb(0xec, 0xed, 0xed),
        rgb(0xd2, 0xd4, 0xd5),
        rgb(0xa3, 0x14, 0x0c),
    )
}

// PLACEHOLDER
fn synthwave() -> Look {
    placeholder(
        rgb(0x0f, 0x10, 0x36),
        rgb(0x2c, 0x0a, 0x34),
        rgb(0xff, 0x4d, 0x6d),
    )
}

// PLACEHOLDER
fn paper_cut() -> Look {
    placeholder(
        rgb(0x0e, 0x4f, 0x52),
        rgb(0x08, 0x32, 0x36),
        rgb(0xff, 0x9d, 0x85),
    )
}
