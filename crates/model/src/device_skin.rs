//! The skin of a device's front panel ([`RackDevice::skin`]): a text id the UI draws with.
//!
//! A skin is looks, never sound. The model does not know which skins exist: it keeps the text as
//! written (empty is the standard panel), so a skin of a newer version survives an older one. A
//! patch does not store it, and applying, stepping or resetting a patch leaves it alone.

use crate::history::{Edit, Swap};
use crate::{DeviceKey, ModelError, RackDoc, rules};

/// Most characters of a skin id.
pub const MAX_SKIN_CHARS: usize = 32;

/// Checks a skin id as the project loader and [`crate::Command::SetSkin`] do: trimmed, 1 to
/// [`MAX_SKIN_CHARS`] characters, no control characters.
pub(crate) fn check_skin(skin: &str) -> Result<(), String> {
    if skin.is_empty()
        || skin.trim() != skin
        || skin.chars().count() > MAX_SKIN_CHARS
        || skin.chars().any(char::is_control)
    {
        return Err(format!(
            "a skin must be trimmed and 1 to {MAX_SKIN_CHARS} characters, without control characters"
        ));
    }
    Ok(())
}

/// Plans `SetSkin` (an empty `skin` is the standard panel).
pub(crate) fn plan_set(doc: &RackDoc, key: DeviceKey, skin: String) -> Result<Edit, ModelError> {
    let device = rules::resolve(doc, &key)?;
    if !skin.is_empty() {
        check_skin(&skin).map_err(ModelError::BadScope)?;
    }
    Ok(Edit::Swap(Swap::Skin {
        old: device.skin.clone(),
        new: skin,
        key,
    }))
}
