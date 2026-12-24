//! The skin of a device's front panel ([`RackDevice::skin`]): a text id the UI draws with.
//!
//! A skin is looks, never sound. The model does not know which skins exist: it keeps the text as
//! written (empty is the standard panel), so a skin of a newer version survives an older one. A
//! patch does not store it, and applying, stepping or resetting a patch leaves it alone.

use crate::history::{Edit, Swap};
use crate::{DeviceKey, ModelError, RackDevice, RackDoc, rules};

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

/// Removes the skin of `device` and of every device inside it: what a saved patch or a library
/// item holds.
pub fn strip_skins(device: &mut RackDevice) {
    device.skin.clear();
    if let Some(inner) = device.inner.as_deref_mut() {
        inner.devices.iter_mut().for_each(strip_skins);
    }
}

/// Gives the devices of `new` (the devices about to replace the inside of a container) the skins
/// the devices of `old` with the same key and type have.
pub(crate) fn keep_skins(old: &[RackDevice], new: &mut [RackDevice]) {
    for device in new {
        let Some(was) = old
            .iter()
            .find(|d| d.key == device.key && d.type_id == device.type_id)
        else {
            continue;
        };
        device.skin.clone_from(&was.skin);
        if let (Some(was), Some(now)) = (was.inner.as_deref(), device.inner.as_deref_mut()) {
            keep_skins(&was.devices, &mut now.devices);
        }
    }
}
