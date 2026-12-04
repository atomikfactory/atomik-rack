//! The computer keyboard as a MIDI input: how a mapping names a key or a key chord.
//!
//! A key press enters the same input path as hardware: it is a note on (and its release a note
//! off) on a reserved port, so a key is learned and mapped like a pad and the project format is
//! unchanged. A mapping that names a key has [`KEYS_PORT`] as its source port, the **key** as its
//! note number (an index into [`KEY_NAMES`]) and the **held modifiers** as its channel (the sum
//! of [`MOD_SHIFT`], [`MOD_CTRL`], [`MOD_ALT`] and [`MOD_META`], 0 to 15). Nothing else hears the
//! keys: a mapping on any port, or on a real port, never sees them, and a pad that sends the
//! same note never drives a key mapping.
//!
//! A key that is a shortcut of the program is never a learned key: the shortcut runs, and Learn
//! says so. A learned key acts only while no text field has the keyboard.

use crate::midi_map::{MidiSource, SourceKind};

/// The input name a key mapping saves as its source port. It is a reserved name (no real MIDI
/// port has it), shown to the user as "Computer keys".
pub const KEYS_PORT: &str = "atomik:keys";

/// Shift held (bit 0 of the channel).
pub const MOD_SHIFT: u8 = 1;
/// Control held (bit 1).
pub const MOD_CTRL: u8 = 2;
/// Alt or Option held (bit 2).
pub const MOD_ALT: u8 = 4;
/// Meta, Command or the Windows key held (bit 3).
pub const MOD_META: u8 = 8;

/// The keys a mapping can name, by the text the lists show. The position is the note number.
pub const KEY_NAMES: &[&str] = &[
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "Space",
    "Enter",
    "Tab",
    "Backspace",
    "Delete",
    "Insert",
    "Home",
    "End",
    "Page Up",
    "Page Down",
    "Up",
    "Down",
    "Left",
    "Right",
    ",",
    ".",
    "/",
    ";",
    "'",
    "[",
    "]",
    "\\",
    "-",
    "=",
    "`",
    "Numpad 0",
    "Numpad 1",
    "Numpad 2",
    "Numpad 3",
    "Numpad 4",
    "Numpad 5",
    "Numpad 6",
    "Numpad 7",
    "Numpad 8",
    "Numpad 9",
    "Numpad +",
    "Numpad -",
    "Numpad *",
    "Numpad /",
    "Numpad .",
    "Numpad Enter",
    "F13",
    "F14",
    "F15",
    "F16",
    "F17",
    "F18",
    "F19",
    "F20",
    "F21",
    "F22",
    "F23",
    "F24",
];

/// The note number of the key called `name` (as in [`KEY_NAMES`], letters in either case).
pub fn key_index(name: &str) -> Option<u8> {
    KEY_NAMES
        .iter()
        .position(|k| k.eq_ignore_ascii_case(name))
        .map(|i| i as u8)
}

/// The name of the key with note number `index`.
pub fn key_name(index: u8) -> Option<&'static str> {
    KEY_NAMES.get(usize::from(index)).copied()
}

/// The text of a chord: `Ctrl+Shift+F5`, `Space`.
pub fn chord_label(mods: u8, key: u8) -> String {
    let mut out = String::new();
    for (bit, name) in [
        (MOD_CTRL, "Ctrl"),
        (MOD_ALT, "Alt"),
        (MOD_SHIFT, "Shift"),
        (MOD_META, "Meta"),
    ] {
        if mods & bit != 0 {
            out.push_str(name);
            out.push('+');
        }
    }
    out.push_str(key_name(key).unwrap_or("?"));
    out
}

/// The held modifiers as text for a list cell: `Ctrl+Shift`, or `None`.
pub fn modifiers_label(mods: u8) -> String {
    let label = chord_label(mods, 0);
    match label.strip_suffix("+A") {
        Some(m) => m.to_owned(),
        None => "None".to_owned(),
    }
}

impl MidiSource {
    /// A source for the key with note number `key` held with the modifiers `mods` (a sum of the
    /// `MOD_` bits).
    pub fn computer_key(mods: u8, key: u8) -> Self {
        Self {
            port: Some(KEYS_PORT.to_owned()),
            channel: Some(mods & 0x0F),
            kind: SourceKind::Note(key),
            surface: None,
        }
    }

    /// True when the source listens to the computer keys.
    pub fn is_key(&self) -> bool {
        self.port.as_deref() == Some(KEYS_PORT)
    }

    /// The modifiers and the key of a source that names one key chord, for lists. `None` for a
    /// source that is not a key, and for one that was edited to something keys never send (any
    /// modifiers, another kind of message).
    pub fn key_chord(&self) -> Option<(u8, u8)> {
        if !self.is_key() || self.surface.is_some() {
            return None;
        }
        match (self.channel, self.kind) {
            (Some(mods), SourceKind::Note(key)) if mods < 16 && key_name(key).is_some() => {
                Some((mods, key))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_names_are_unique_and_fit_a_note_number() {
        assert!(KEY_NAMES.len() <= 128);
        for (i, name) in KEY_NAMES.iter().enumerate() {
            assert_eq!(key_index(name), Some(i as u8), "{name}");
        }
        assert_eq!(key_index("a"), Some(0));
        assert_eq!(key_index("nope"), None);
    }

    #[test]
    fn a_key_source_names_its_chord() {
        let f5 = key_index("F5").unwrap();
        let s = MidiSource::computer_key(MOD_CTRL | MOD_SHIFT, f5);
        assert!(s.is_key());
        assert_eq!(s.key_chord(), Some((MOD_CTRL | MOD_SHIFT, f5)));
        assert_eq!(chord_label(MOD_CTRL | MOD_SHIFT, f5), "Ctrl+Shift+F5");
        assert_eq!(modifiers_label(MOD_CTRL | MOD_SHIFT), "Ctrl+Shift");
        assert_eq!(modifiers_label(0), "None");
        // A pad that sends the same note is no key.
        let pad = MidiSource::any_port(Some(0), SourceKind::Note(f5));
        assert!(!pad.is_key() && pad.key_chord().is_none());
    }
}
