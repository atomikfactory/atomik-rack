//! The MIDI routing table in the app core: the rows of the settings (an input port, a channel,
//! the name of a rack device) become targets the MIDI input threads read, so several
//! controllers can play different devices at once without arming tracks.
//!
//! The rows live in the app settings (they name ports, which belong to the machine), and a
//! device is named, not numbered: the row follows the device of that name in whichever project
//! is open. A row whose name no device has is idle and the keyboard's target plays instead.

use super::*;
use crate::settings::MidiRoute;
use crate::target::{Target, port_key};

impl<S: EngineSink> AppCore<S> {
    /// Replaces the routing table with the rows of the settings.
    pub fn set_midi_routes(&mut self, routes: Vec<MidiRoute>) {
        self.midi_routes = routes;
        self.publish_midi_routes();
    }

    /// The rows of the routing table.
    pub fn midi_routes(&self) -> &[MidiRoute] {
        &self.midi_routes
    }

    /// The notes input of the device called `name` (case does not matter), when the rack has one.
    pub fn route_device_target(&self, name: &str) -> Option<Target> {
        let name = name.trim();
        let key = self
            .doc()
            .devices
            .iter()
            .find(|d| d.name.eq_ignore_ascii_case(name))?
            .key
            .clone();
        self.target_of(&key)
    }

    /// The names of the devices a route can name: the ones with a notes input, in rack order.
    pub fn routable_devices(&self) -> Vec<String> {
        self.doc()
            .devices
            .iter()
            .filter(|d| self.target_of(&d.key).is_some())
            .map(|d| d.name.clone())
            .collect()
    }

    /// Hands the rows, resolved to engine targets, to the MIDI input threads. Called whenever the
    /// rows or the rack change (a device renamed, added or removed).
    pub(super) fn publish_midi_routes(&self) {
        let rows: Vec<(u64, Option<u8>, Target)> = self
            .midi_routes
            .iter()
            .filter_map(|r| {
                let target = self.route_device_target(&r.device)?;
                Some((port_key(&r.port), r.channel.map(|c| c - 1), target))
            })
            .collect();
        self.target.routes().set(&rows);
    }
}

/// The note number a computer key is mapped under (see [`atomik_model::KEY_NAMES`]); `None` for
/// a key a mapping cannot name (Escape, the modifiers, dead keys).
pub fn key_note(key: &atomik_ui::Key) -> Option<u8> {
    use atomik_ui::{Key, NumpadKey};
    let name: String = match key {
        Key::Char(c) => c.to_ascii_uppercase().to_string(),
        Key::Digit(d) => d.to_string(),
        Key::Space => "Space".to_owned(),
        Key::Enter => "Enter".to_owned(),
        Key::Tab => "Tab".to_owned(),
        Key::Backspace => "Backspace".to_owned(),
        Key::Delete => "Delete".to_owned(),
        Key::Insert => "Insert".to_owned(),
        Key::Home => "Home".to_owned(),
        Key::End => "End".to_owned(),
        Key::PageUp => "Page Up".to_owned(),
        Key::PageDown => "Page Down".to_owned(),
        Key::Up => "Up".to_owned(),
        Key::Down => "Down".to_owned(),
        Key::Left => "Left".to_owned(),
        Key::Right => "Right".to_owned(),
        Key::F(n) => format!("F{n}"),
        Key::Numpad(NumpadKey::Digit(d)) => format!("Numpad {d}"),
        Key::Numpad(NumpadKey::Enter) => "Numpad Enter".to_owned(),
        Key::Numpad(NumpadKey::Add) => "Numpad +".to_owned(),
        Key::Numpad(NumpadKey::Subtract) => "Numpad -".to_owned(),
        Key::Numpad(NumpadKey::Multiply) => "Numpad *".to_owned(),
        Key::Numpad(NumpadKey::Divide) => "Numpad /".to_owned(),
        Key::Numpad(NumpadKey::Decimal) => "Numpad .".to_owned(),
        Key::Escape | Key::Other => return None,
    };
    atomik_model::key_index(&name)
}

/// The modifier bits of a key event (see [`atomik_model::MOD_SHIFT`]).
pub fn key_modifiers(m: atomik_ui::Modifiers) -> u8 {
    let bit = |held: bool, flag: u8| if held { flag } else { 0 };
    bit(m.shift, atomik_model::MOD_SHIFT)
        | bit(m.ctrl, atomik_model::MOD_CTRL)
        | bit(m.alt, atomik_model::MOD_ALT)
        | bit(m.meta, atomik_model::MOD_META)
}
