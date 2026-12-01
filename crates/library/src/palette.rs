//! The device palette's own organisation: which devices the user hid.
//!
//! A device's favourite flag, tags and categories are marks like any file's and live in the
//! [`crate::LibraryDb`] (the Devices section and the Favourites and Tags places list devices
//! by their [`crate::device_uri`]). What the library has no word for is *hiding* a device from
//! the palette: the built-in devices a user never wants to see, and plugins they keep
//! installed but do not want offered. [`DevicePalette`] keeps those ids (a built-in's type id,
//! a plugin's stable id) and is saved as its own small JSON file (version 1) in the app data
//! folder, so a hidden device stays hidden across projects and sessions. Hiding never removes
//! a device from a project that already uses it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The version written to the palette file.
pub const PALETTE_VERSION: u32 = 1;
/// The most devices that can be hidden.
pub const MAX_HIDDEN: usize = 4_096;

/// Why a palette file could not be read.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PaletteError {
    /// Not valid JSON or not the expected shape.
    #[error("the device palette file is damaged: {0}")]
    Corrupt(String),
    /// Written by a newer version of the app.
    #[error("the device palette file has version {0}, newer than this app supports")]
    NewerVersion(u32),
}

#[derive(Serialize, Deserialize)]
struct Disk {
    version: u32,
    #[serde(default)]
    hidden: BTreeSet<String>,
}

/// The devices hidden from the palette.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DevicePalette {
    hidden: BTreeSet<String>,
}

impl DevicePalette {
    /// A palette that hides nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads the saved palette.
    ///
    /// # Errors
    /// The text is not a palette file, or is of a newer version.
    pub fn from_json(text: &str) -> Result<Self, PaletteError> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|e| PaletteError::Corrupt(e.to_string()))?;
        let version = value
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| PaletteError::Corrupt("no version".into()))?;
        if version > u64::from(PALETTE_VERSION) {
            return Err(PaletteError::NewerVersion(
                u32::try_from(version).unwrap_or(u32::MAX),
            ));
        }
        let disk: Disk =
            serde_json::from_value(value).map_err(|e| PaletteError::Corrupt(e.to_string()))?;
        Ok(Self {
            hidden: disk
                .hidden
                .into_iter()
                .filter(|id| valid_id(id))
                .take(MAX_HIDDEN)
                .collect(),
        })
    }

    /// The palette as JSON text.
    ///
    /// # Errors
    /// The text could not be made; nothing should be written then.
    pub fn to_json(&self) -> Result<String, PaletteError> {
        serde_json::to_string_pretty(&Disk {
            version: PALETTE_VERSION,
            hidden: self.hidden.clone(),
        })
        .map_err(|e| PaletteError::Corrupt(e.to_string()))
    }

    /// Whether the device `id` is hidden.
    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.contains(id)
    }

    /// The hidden ids, in order.
    pub fn hidden(&self) -> &BTreeSet<String> {
        &self.hidden
    }

    /// How many devices are hidden.
    pub fn hidden_count(&self) -> usize {
        self.hidden.len()
    }

    /// Hides (`true`) or shows (`false`) the device `id`. False when nothing changed (it was
    /// so already, or the id is not one a device can have, or the list is full).
    pub fn set_hidden(&mut self, id: &str, hidden: bool) -> bool {
        if hidden {
            valid_id(id) && self.hidden.len() < MAX_HIDDEN && self.hidden.insert(id.to_owned())
        } else {
            self.hidden.remove(id)
        }
    }

    /// Shows every device again. False when none was hidden.
    pub fn show_all(&mut self) -> bool {
        let any = !self.hidden.is_empty();
        self.hidden.clear();
        any
    }

    /// Whether a device is offered: not hidden, or `show_hidden` is on.
    pub fn offered(&self, id: &str, show_hidden: bool) -> bool {
        show_hidden || !self.is_hidden(id)
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_and_showing_a_device() {
        let mut p = DevicePalette::new();
        assert!(p.set_hidden("atomik.eq", true));
        assert!(!p.set_hidden("atomik.eq", true), "already hidden");
        assert!(p.is_hidden("atomik.eq") && p.hidden_count() == 1);
        assert!(!p.offered("atomik.eq", false));
        assert!(p.offered("atomik.eq", true), "show hidden lists it");
        assert!(p.offered("atomik.gain", false));
        assert!(p.set_hidden("atomik.eq", false));
        assert!(!p.set_hidden("atomik.eq", false));
        assert!(p.offered("atomik.eq", false));
    }

    #[test]
    fn show_all_clears_the_list() {
        let mut p = DevicePalette::new();
        assert!(!p.show_all());
        p.set_hidden("a", true);
        p.set_hidden("b", true);
        assert!(p.show_all() && p.hidden_count() == 0);
    }

    #[test]
    fn bad_ids_are_refused_and_the_list_is_bounded() {
        let mut p = DevicePalette::new();
        assert!(!p.set_hidden("", true));
        assert!(!p.set_hidden("a\nb", true));
        for i in 0..MAX_HIDDEN + 5 {
            p.set_hidden(&format!("d{i}"), true);
        }
        assert_eq!(p.hidden_count(), MAX_HIDDEN);
    }

    #[test]
    fn the_palette_round_trips_through_json() {
        let mut p = DevicePalette::new();
        p.set_hidden("vst3:abc", true);
        p.set_hidden("atomik.eq", true);
        let text = p.to_json().unwrap();
        assert!(text.contains("\"version\": 1"));
        assert_eq!(DevicePalette::from_json(&text).unwrap(), p);
        assert_eq!(text, p.to_json().unwrap());
    }

    #[test]
    fn damaged_and_newer_files_are_told_apart() {
        assert!(matches!(
            DevicePalette::from_json("nope"),
            Err(PaletteError::Corrupt(_))
        ));
        assert!(matches!(
            DevicePalette::from_json("{}"),
            Err(PaletteError::Corrupt(_))
        ));
        assert_eq!(
            DevicePalette::from_json(r#"{"version": 2}"#),
            Err(PaletteError::NewerVersion(2))
        );
        let p =
            DevicePalette::from_json(r#"{"version": 1, "hidden": ["x", "", "a\u0001"]}"#).unwrap();
        assert_eq!(p.hidden_count(), 1, "bad ids are dropped on load");
    }
}
