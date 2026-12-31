//! Device skins in the app core: the Skin submenu of a rack device and the skin a device the
//! user creates gets (the skin last chosen on a device of its type, else the "Skin for new
//! devices" setting). Loading a song, pasting, duplicating and undoing never change a skin.

use super::*;
use atomik_model::{ConsoleCommand, ContainerCommand, InsertEffect, RackDevice, WorkflowCommand};
use atomik_ui::skin::{SkinId, skins_for};
use std::collections::BTreeMap;

/// The argument of `rack.set_skin` for the standard panel.
pub(crate) const STANDARD_SKIN_ARG: &str = "standard";

/// Whether `command` makes devices the user asked for, which get the default skin. A paste, a
/// duplicate and Combine only copy or move devices, which keep the skin they have.
pub(super) fn creates_devices(command: &Command) -> bool {
    match command {
        Command::AddDevice { .. }
        | Command::AddDeviceAt { .. }
        | Command::Container(ContainerCommand::AddInner { .. })
        | Command::Workflow(
            WorkflowCommand::CreateInstrument { .. }
            | WorkflowCommand::CreateInstrumentAt { .. }
            | WorkflowCommand::CreateEffectAt { .. }
            | WorkflowCommand::ReplaceDevice { .. }
            | WorkflowCommand::ImportMidi(_)
            // These build a chain or a sound with effects of their own.
            | WorkflowCommand::SplitSub { .. }
            | WorkflowCommand::AddReverbSend { .. }
            | WorkflowCommand::DuckFrom { .. }
            | WorkflowCommand::GentlePump { .. }
            | WorkflowCommand::AddRumble { .. }
            | WorkflowCommand::AddTransition { .. },
        )
        // A new effect in an insert chain of a channel, a bus or the master.
        | Command::Console(
            ConsoleCommand::SetInsert {
                effect: Some(InsertEffect::New { .. }),
                ..
            }
            | ConsoleCommand::AddInsert {
                effect: InsertEffect::New { .. },
                ..
            },
        ) => true,
        Command::Batch(commands) => commands.iter().any(creates_devices),
        _ => false,
    }
}

/// The type of every device of `doc`, inside containers too, by path key.
pub(super) fn device_types(doc: &RackDoc) -> BTreeMap<DeviceKey, String> {
    fn walk(devices: &[RackDevice], prefix: &str, out: &mut BTreeMap<DeviceKey, String>) {
        for d in devices {
            let key = format!("{prefix}{}", d.key.0);
            if let Some(inner) = d.inner.as_deref() {
                walk(&inner.devices, &format!("{key}/"), out);
            }
            out.insert(DeviceKey(key), d.type_id.clone());
        }
    }
    let mut out = BTreeMap::new();
    walk(doc.scope_devices(None).unwrap_or_default(), "", &mut out);
    out
}

impl<S: EngineSink> AppCore<S> {
    /// Sets the skin new devices get (`None`: the standard panel).
    pub fn set_default_skin(&mut self, skin: Option<SkinId>) {
        self.default_skin = skin;
    }

    /// The skin new devices get.
    pub fn default_skin(&self) -> Option<SkinId> {
        self.default_skin
    }

    /// Sets the skins chosen per device type: a skin id, or [`STANDARD_SKIN_ARG`].
    pub fn set_type_skins(&mut self, skins: BTreeMap<String, String>) {
        self.type_skins = skins;
    }

    /// The skins chosen per device type, for the preferences to keep.
    pub fn type_skins(&self) -> &BTreeMap<String, String> {
        &self.type_skins
    }

    /// Whether any new device can get a skin.
    pub(super) fn skins_new_devices(&self) -> bool {
        self.default_skin.is_some() || !self.type_skins.is_empty()
    }

    /// The skin a new device of `type_id` gets: the one last chosen on that type, else the
    /// default skin when the type has it (`None`: the standard panel).
    fn new_skin_of(&self, type_id: &str) -> Option<SkinId> {
        let chosen = self.type_skins.get(type_id).map(String::as_str);
        if chosen == Some(STANDARD_SKIN_ARG) {
            return None;
        }
        chosen
            .and_then(|id| SkinId::resolve(id, type_id))
            .or(self.default_skin.filter(|s| s.fits(type_id)))
    }

    /// The type and the stored skin of the primary selected device, when its type has skins:
    /// what the Skin submenu shows.
    pub fn skin_menu(&self) -> Option<(String, String)> {
        let device = self.doc().resolve(&self.view.primary()?)?;
        skins_for(&device.type_id).next()?;
        Some((device.type_id.clone(), device.skin.clone()))
    }

    /// Set Skin: gives every selected device that can wear it the skin `arg` (a skin id, or
    /// [`STANDARD_SKIN_ARG`]), as one undo step, and remembers it for new devices of those types
    /// (undo does not forget it). Devices that cannot are left alone.
    pub fn set_skin_of_selection(&mut self, arg: &str) {
        let skin = SkinId::from_id(arg);
        if skin.is_none() && arg != STANDARD_SKIN_ARG {
            return self.report(format!("Unknown skin '{arg}'"));
        }
        let doc = self.doc();
        let mut types = Vec::new();
        let commands: Vec<Command> = self
            .view
            .selection()
            .into_iter()
            .filter_map(|key| {
                let device = doc.resolve(&key)?;
                let wanted = match skin {
                    Some(s) => s.fits(&device.type_id).then(|| s.id())?,
                    None => skins_for(&device.type_id).next().map(|_| "")?,
                };
                types.push(device.type_id.clone());
                (device.skin != wanted).then(|| Command::SetSkin {
                    key,
                    skin: wanted.to_owned(),
                })
            })
            .collect();
        // A rejection is already reported to the view.
        if !commands.is_empty() && self.apply_command(Command::Batch(commands)).is_err() {
            return;
        }
        for type_id in types {
            self.type_skins.insert(type_id, arg.to_owned());
        }
    }

    /// Gives the devices that were not in `before` (see [`device_types`]), or changed type, the
    /// skin new devices of their type get. It joins the undo step that made them.
    pub(super) fn skin_new_devices(
        &mut self,
        before: &BTreeMap<DeviceKey, String>,
        mode: EditMode,
    ) {
        let doc = self.doc();
        let commands: Vec<Command> = device_types(doc)
            .into_iter()
            .filter(|(key, type_id)| before.get(key) != Some(type_id))
            .filter(|(key, _)| doc.resolve(key).is_some_and(|d| d.skin.is_empty()))
            .filter_map(|(key, type_id)| {
                let skin = self.new_skin_of(&type_id)?.id().to_owned();
                Some(Command::SetSkin { key, skin })
            })
            .collect();
        if !commands.is_empty() {
            // A rejection is already reported to the view.
            let _ = self.apply_command_as(Command::Batch(commands), mode.following());
        }
    }
}
