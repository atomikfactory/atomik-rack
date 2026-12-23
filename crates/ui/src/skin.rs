//! Optional skins of a device's front panel.
//!
//! A skin changes how a panel is drawn, never where its controls are: the layout, the hit areas,
//! the parameters and the sound are the same with and without it. Everything is drawn with vector
//! shapes, so a skin stays sharp at every zoom. A device names its skin by the text id of a
//! [`SkinId`]; an empty text is the standard panel.

/// A skin a device can wear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkinId {
    /// The instrument as a piece of gear of its own: painted metal, wood ends, skirted knobs and
    /// printed lettering.
    Hardware,
}

/// The device types that have the Hardware skin.
const HARDWARE_TYPES: [&str; 3] = ["atomik.mono-bass", "atomik.organ", "atomik.drum-machine"];

impl SkinId {
    /// Every skin, in menu order.
    pub const ALL: [SkinId; 1] = [SkinId::Hardware];

    /// The id a project or a setting stores.
    pub fn id(self) -> &'static str {
        match self {
            SkinId::Hardware => "hardware",
        }
    }

    /// The name a menu shows (English; translated where it is drawn).
    pub fn label(self) -> &'static str {
        match self {
            SkinId::Hardware => "Hardware",
        }
    }

    /// The skin of a stored id; `None` for the standard panel (empty) and for an id this version
    /// does not know, which draws as the standard panel and is kept in the song.
    pub fn from_id(id: &str) -> Option<SkinId> {
        SkinId::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Whether the device type has this skin.
    pub fn fits(self, type_id: &str) -> bool {
        match self {
            SkinId::Hardware => HARDWARE_TYPES.contains(&type_id),
        }
    }

    /// The skin a device of `type_id` draws with for a stored id.
    pub fn resolve(id: &str, type_id: &str) -> Option<SkinId> {
        SkinId::from_id(id).filter(|s| s.fits(type_id))
    }
}

/// The skins a device type can wear, in menu order (empty for a type with only the standard panel).
pub fn skins_for(type_id: &str) -> impl Iterator<Item = SkinId> + '_ {
    SkinId::ALL.into_iter().filter(move |s| s.fits(type_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_id_resolves_only_on_a_type_that_has_the_skin() {
        for s in SkinId::ALL {
            assert_eq!(SkinId::from_id(s.id()), Some(s));
        }
        let hw = Some(SkinId::Hardware);
        assert_eq!(SkinId::resolve("hardware", "atomik.organ"), hw);
        assert_eq!(SkinId::resolve("hardware", "atomik.reverb"), None);
        assert_eq!(SkinId::resolve("", "atomik.organ"), None);
        assert_eq!(SkinId::resolve("from-the-future", "atomik.organ"), None);
        assert_eq!(skins_for("atomik.reverb").count(), 0);
    }
}
