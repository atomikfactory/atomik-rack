//! A/B compare on every device: two complete settings of one device, and a switch between them.
//!
//! * **The slots live in the session only.** A device that is being compared has a live slot
//!   (`A` or `B`, the sound the device holds, which is what a save writes exactly as before) and
//!   the stored settings of the other one, kept in the app core beside the document: never in the
//!   project, never saved, dropped when the device is deleted or replaced (its key is gone or
//!   its type changed) and when a song is opened or started new.
//! * **What a slot holds** is what a device patch holds ([`DeviceSnapshot`]): every param, the
//!   zones, step patterns, curves, drum patterns and modulation slots of a built-in device and
//!   the captured state of a plugin. Not its skin. Switching applies the stored settings the way a patch is
//!   applied ([`WorkflowCommand::ApplyPatch`]), so it is ONE undo step, and the live sound is
//!   stored in the other slot at the same time.
//! * **The first switch** starts the comparison: B begins as a copy of A, so nothing changes
//!   yet (no undo step) and the live slot becomes B. Copy A to B / Copy B to A
//!   ([`AppCore::device_ab_copy`]) puts the live settings into the other slot without touching
//!   the device.
//! * **Undo and redo** go back across a switch like across any edit; the slot that is live and
//!   the stored one follow (`AbSlot::toggles` and `AbSlot::redos` remember which history steps
//!   are switches), so the letter shown stays the one the sound is.
//! * **A plugin** is read first: its state is captured from the live instance before the switch
//!   (the document may be a little behind it). A plugin that cannot hand its state over (too
//!   large, not answering, a restore that failed) refuses with a message and nothing changes.
//!
//! The commands are `device.ab_toggle` (Compare A/B) and `device.ab_copy` (Copy A/B), on the
//! selected device; the plugin window strip and the name plate of a built-in device that is
//! being compared have a toggle ([`atomik_ui::UiAction::DeviceAb`]). This is not the blind
//! listening test (`rack.blind_ab`, see `blind_ab.rs`), nor the mixer's snapshot compare.

use super::*;
use atomik_model::{DeviceSnapshot, SPLIT_TYPE, WorkflowCommand, console::is_console_type};
use atomik_ui::{AbRequest, AbSide};

/// The two settings of one device.
#[derive(Debug, Clone)]
struct AbSlot {
    /// The device's type when the slots were made: a replaced device drops them.
    type_id: String,
    /// The slot the device holds now.
    live: AbSide,
    /// The stored settings of the other slot.
    other: DeviceSnapshot,
    /// The undo depths (steps on the undo stack) that are switches, oldest first.
    toggles: Vec<usize>,
    /// The depths a redo would make that are switches.
    redos: Vec<usize>,
}

/// The A/B slots of the session (see the module docs).
#[derive(Debug, Default)]
pub(super) struct AbState {
    slots: BTreeMap<DeviceKey, AbSlot>,
    /// The devices the rack view shows a chip for.
    shown: BTreeSet<DeviceKey>,
}

/// A slot holds settings, not looks: two that differ in a skin alone are the same.
fn without_skins(mut snapshot: DeviceSnapshot) -> DeviceSnapshot {
    snapshot
        .devices
        .iter_mut()
        .for_each(atomik_model::strip_skins);
    snapshot
}

/// A switch that an undo or redo is about to cross: the device, the settings it holds now and
/// the depth of the step.
pub(super) type AbCrossing = (DeviceKey, DeviceSnapshot, usize);

impl<S: EngineSink> AppCore<S> {
    /// The live A/B slot of `device`, `None` while it is not being compared.
    pub fn ab_side(&self, device: &DeviceKey) -> Option<AbSide> {
        self.ab.slots.get(device).map(|s| s.live)
    }

    /// Whether `device` holds a second settings slot.
    pub fn is_comparing(&self, device: &DeviceKey) -> bool {
        self.ab.slots.contains_key(device)
    }

    /// What an A/B control of a view asks for (see [`atomik_ui::UiAction::DeviceAb`]).
    pub(super) fn ab_request(&mut self, device: &DeviceKey, request: AbRequest) {
        match request {
            AbRequest::Toggle => self.device_ab_toggle(device),
            AbRequest::Copy => self.device_ab_copy(device),
        };
    }

    /// Compare A/B on the primary selected device.
    pub fn ab_toggle_selected(&mut self) -> bool {
        match self.view.primary() {
            Some(device) => self.device_ab_toggle(&device),
            None => {
                self.report("Select a device first");
                false
            }
        }
    }

    /// Copy A to B (or B to A) on the primary selected device.
    pub fn ab_copy_selected(&mut self) -> bool {
        match self.view.primary() {
            Some(device) => self.device_ab_copy(&device),
            None => {
                self.report("Select a device first");
                false
            }
        }
    }

    /// The settings `device` holds now. A plugin is captured from the live instance first (the
    /// document may be behind it); one that cannot hand its state over is refused.
    fn ab_capture(&mut self, device: &DeviceKey) -> Result<DeviceSnapshot, String> {
        let name = self.device_label(device);
        let Some(d) = self.doc().resolve(device) else {
            return Err("Select a device first".to_string());
        };
        if is_console_type(&d.type_id) || d.type_id == SPLIT_TYPE {
            return Err(tf_name(
                "{name}: A/B compare is not available for this device",
                &name,
            ));
        }
        let inside = format!("{}/", device.0);
        let live: Vec<DeviceKey> = self
            .plugins
            .slots
            .instances()
            .map(|(k, _)| k)
            .filter(|k| *k == device || k.0.starts_with(&inside))
            .cloned()
            .collect();
        for key in live {
            // A state over a cap or one the plugin cannot hand over is never stored: the
            // capture says so (and clears the marker once a state fits again).
            if !self.capture_instance(&key) {
                return Err(tf_name(
                    "{name}: the plugin's settings could not be read, so A/B did not switch",
                    &self.device_label(&key),
                ));
            }
        }
        DeviceSnapshot::capture(self.doc(), std::slice::from_ref(device), false)
            .map(without_skins)
            .map_err(|e| e.to_string())
    }

    /// Compare A/B: switches `device` to its other settings, as one undo step. The first switch
    /// starts the comparison (B is a copy of A). False, with a message, when nothing changed.
    pub fn device_ab_toggle(&mut self, device: &DeviceKey) -> bool {
        let live = match self.ab_capture(device) {
            Ok(live) => live,
            Err(message) => {
                self.report(message);
                return false;
            }
        };
        self.ab_prune();
        let name = self.device_label(device);
        let Some(slot) = self.ab.slots.get(device) else {
            let Some(type_id) = self.doc().resolve(device).map(|d| d.type_id.clone()) else {
                return false;
            };
            self.ab.slots.insert(
                device.clone(),
                AbSlot {
                    type_id,
                    live: AbSide::B,
                    other: live,
                    toggles: Vec::new(),
                    redos: Vec::new(),
                },
            );
            self.ab_sync_view();
            self.report(tf_name(
                "{name}: settings B are live, a copy of settings A",
                &name,
            ));
            return true;
        };
        let (side, other) = (slot.live, slot.other.clone());
        let differs = live != other;
        if differs {
            let applied = self.apply_workflow(WorkflowCommand::ApplyPatch {
                device: device.clone(),
                snapshot: other,
            });
            if let Err(message) = applied {
                // An empty message says the command was rejected and already reported.
                if !message.is_empty() {
                    self.report(message);
                }
                return false;
            }
        }
        let depth = self.document.undo_depth();
        if let Some(slot) = self.ab.slots.get_mut(device) {
            slot.live = side.other();
            slot.other = live;
            slot.redos.clear();
            if differs {
                slot.toggles.push(depth);
            }
        }
        self.ab_sync_view();
        self.report(atomik_ui::i18n::tf(
            "{name}: settings {side} are live",
            &[("name", &name), ("side", side.other().letter())],
        ));
        true
    }

    /// Copy A to B (or B to A, whichever is live): the live settings go into the other slot and
    /// the device is not touched. A device that is not being compared starts the comparison
    /// with live A. False, with a message, when nothing was copied.
    pub fn device_ab_copy(&mut self, device: &DeviceKey) -> bool {
        let live = match self.ab_capture(device) {
            Ok(live) => live,
            Err(message) => {
                self.report(message);
                return false;
            }
        };
        self.ab_prune();
        let name = self.device_label(device);
        let side = match self.ab.slots.get_mut(device) {
            Some(slot) => {
                slot.other = live;
                slot.live
            }
            None => {
                let Some(type_id) = self.doc().resolve(device).map(|d| d.type_id.clone()) else {
                    return false;
                };
                self.ab.slots.insert(
                    device.clone(),
                    AbSlot {
                        type_id,
                        live: AbSide::A,
                        other: live,
                        toggles: Vec::new(),
                        redos: Vec::new(),
                    },
                );
                AbSide::A
            }
        };
        self.ab_sync_view();
        let text = match side {
            AbSide::A => "{name}: settings A copied to settings B",
            AbSide::B => "{name}: settings B copied to settings A",
        };
        self.report(tf_name(text, &name));
        true
    }

    /// Drops the slots of the devices that are gone or of another type now (deleted, replaced,
    /// moved to another place). Called after every edit, undo and redo.
    pub(super) fn ab_prune(&mut self) {
        if self.ab.slots.is_empty() {
            return;
        }
        let doc = self.document.doc();
        let before = self.ab.slots.len();
        self.ab
            .slots
            .retain(|k, s| doc.resolve(k).is_some_and(|d| d.type_id == s.type_id));
        if self.ab.slots.len() != before {
            self.ab_sync_view();
        }
    }

    /// An edit of the user's takes the redo steps away: no switch can be redone any more.
    pub(super) fn ab_edit_made(&mut self) {
        for slot in self.ab.slots.values_mut() {
            slot.redos.clear();
        }
    }

    /// Forgets every slot (a song was opened or started new).
    pub(super) fn ab_reset(&mut self) {
        self.ab.slots.clear();
        self.ab_sync_view();
    }

    /// Tells the rack view which devices to draw a chip for.
    fn ab_sync_view(&mut self) {
        let gone: Vec<DeviceKey> = self
            .ab
            .shown
            .iter()
            .filter(|k| !self.ab.slots.contains_key(*k))
            .cloned()
            .collect();
        for key in gone {
            self.view.set_ab(&key, None);
            self.ab.shown.remove(&key);
        }
        for (key, slot) in &self.ab.slots {
            self.view.set_ab(key, Some(slot.live));
            self.ab.shown.insert(key.clone());
        }
    }

    /// Before an undo (`redo` false) or a redo: the switches it is about to cross, with what the
    /// devices hold now.
    pub(super) fn ab_before_step(&self, redo: bool) -> Vec<AbCrossing> {
        if self.ab.slots.is_empty() {
            return Vec::new();
        }
        let depth = self.document.undo_depth();
        let at = if redo { depth + 1 } else { depth };
        self.ab
            .slots
            .iter()
            .filter(|(_, s)| {
                if redo {
                    s.redos.contains(&at)
                } else {
                    s.toggles.contains(&at)
                }
            })
            .filter_map(|(k, _)| {
                let snapshot =
                    DeviceSnapshot::capture(self.document.doc(), std::slice::from_ref(k), false)
                        .map(without_skins)
                        .ok()?;
                Some((k.clone(), snapshot, at))
            })
            .collect()
    }

    /// After an undo or redo that went through: the slot that was live is the other one now and
    /// the stored settings are the ones the device held before the step.
    pub(super) fn ab_after_step(&mut self, crossed: Vec<AbCrossing>, redo: bool) {
        for (key, before, at) in crossed {
            let Some(slot) = self.ab.slots.get_mut(&key) else {
                continue;
            };
            slot.live = slot.live.other();
            slot.other = before;
            if redo {
                slot.redos.retain(|d| *d != at);
                slot.toggles.push(at);
            } else {
                slot.toggles.retain(|d| *d != at);
                slot.redos.push(at);
            }
        }
        self.ab_sync_view();
    }
}

/// `text` with `{name}` replaced by `name`, in the interface language.
fn tf_name(text: &str, name: &str) -> String {
    atomik_ui::i18n::tf(text, &[("name", name)])
}
