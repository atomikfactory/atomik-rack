//! The creation chain in the app core: the model commands do the
//! work in one undo step; the app tells them which tracks an earlier auto-route armed
//! (the model cannot know, the project format has no such flag), selects what was created so the
//! live keyboard plays the new instrument, and names what happened in a status message.

use super::clipboard_ops::WorkflowPre;
use super::*;
use atomik_model::{SongCommand, WorkflowCommand, insert_chain};

/// The instrument a Chord Wheel made on its own gets.
/// The most players a stack is followed through.
const MAX_STACK: usize = 64;

const WHEEL_INSTRUMENT: &str = "atomik.poly-synth";

impl<S: EngineSink> AppCore<S> {
    /// Fills in what only the app knows before a creation command runs: the tracks to disarm.
    pub(super) fn prepare_creation(&self, command: Command) -> Command {
        let with_armed = |mut options: atomik_model::CreateOptions| {
            for k in &self.auto_armed {
                if !options.disarm.contains(k) {
                    options.disarm.push(k.clone());
                }
            }
            options
        };
        match command {
            Command::Workflow(WorkflowCommand::CreateInstrument {
                index,
                source,
                key,
                options,
            }) => Command::Workflow(WorkflowCommand::CreateInstrument {
                index,
                source,
                key,
                options: with_armed(options),
            }),
            Command::Workflow(WorkflowCommand::CreateInstrumentAt {
                slot,
                source,
                key,
                options,
            }) => Command::Workflow(WorkflowCommand::CreateInstrumentAt {
                slot,
                source,
                key,
                options: with_armed(options),
            }),
            Command::Workflow(WorkflowCommand::AutoRoute { devices, options }) => {
                Command::Workflow(WorkflowCommand::AutoRoute {
                    devices,
                    options: with_armed(options),
                })
            }
            // With only the master strip selected in the console, an effect goes on the master's
            // inserts; the model reads the master as a selected device as a send.
            Command::Workflow(WorkflowCommand::CreateEffect {
                source,
                target: atomik_model::CreateTarget::Selected(k),
                key,
                options,
            }) if self.only_master_strip_selected(&k) => {
                Command::Workflow(WorkflowCommand::CreateEffect {
                    source,
                    target: atomik_model::CreateTarget::MasterInserts,
                    key,
                    options,
                })
            }
            other => other,
        }
    }

    /// A Chord Wheel made with nothing that plays chords selected (nothing, an effect, or a bass
    /// or drum instrument: a monophonic line or a kit would be hijacked by the progression) gets
    /// an instrument of its own, a Poly Synth with its channel and armed track, made first; the
    /// wheel is then created above it. Returns whether the instrument was made, so the wheel
    /// joins its undo step.
    pub(super) fn give_wheel_an_instrument(
        &mut self,
        command: &mut Command,
    ) -> Result<bool, ModelError> {
        let Command::Workflow(WorkflowCommand::CreatePlayer {
            type_id,
            target,
            options,
        }) = command
        else {
            return Ok(false);
        };
        if type_id != super::chord_wheel_ops::CHORD_WHEEL || !options.route {
            return Ok(false);
        }
        if let atomik_model::CreateTarget::Selected(selected) = &*target
            && self.selection_plays_chords(selected)
        {
            return Ok(false);
        }
        let before: std::collections::BTreeSet<DeviceKey> = self
            .document
            .doc()
            .devices
            .iter()
            .map(|d| d.key.clone())
            .collect();
        self.apply_command_as(
            Command::Workflow(WorkflowCommand::CreateInstrument {
                index: usize::MAX,
                source: atomik_model::CreateSource::Type(WHEEL_INSTRUMENT.to_owned()),
                key: None,
                options: atomik_model::CreateOptions::default(),
            }),
            EditMode::NORMAL,
        )?;
        let made = self
            .document
            .doc()
            .devices
            .iter()
            .find(|d| d.type_id == WHEEL_INSTRUMENT && !before.contains(&d.key))
            .map(|d| d.key.clone());
        if let Some(made) = made {
            *target = atomik_model::CreateTarget::Selected(made);
        }
        Ok(true)
    }

    /// True when the stack `selected` belongs to ends in an instrument that can play chords.
    fn selection_plays_chords(&self, selected: &DeviceKey) -> bool {
        let doc = self.document.doc();
        let mut at = selected.clone();
        for _ in 0..MAX_STACK {
            let Some(device) = doc.device(&at) else {
                return false;
            };
            let Some(desc) = self.registry.descriptor(&device.type_id) else {
                return false;
            };
            if desc.kind == atomik_device_sdk::DeviceKind::Instrument {
                return !matches!(
                    device.type_id.as_str(),
                    "atomik.mono-bass" | "atomik.drum-machine"
                );
            }
            if !atomik_model::is_note_player(desc) {
                return false;
            }
            let next = doc
                .cables
                .iter()
                .find(|c| c.from.device == at && c.from.socket == "notes_out")
                .map(|c| c.to.device.clone());
            match next {
                Some(n) => at = n,
                None => return false,
            }
        }
        false
    }

    /// True when `key` is the console master and the master strip is the console's selection.
    fn only_master_strip_selected(&self, key: &DeviceKey) -> bool {
        self.document.doc().console.master.as_ref() == Some(key) && self.console.master_selected()
    }

    /// After a creation command: remembers the tracks it armed, selects the new device (the
    /// instrument, not its channel) and reports what was made.
    pub(super) fn created(&mut self, command: &WorkflowCommand, pre: &WorkflowPre) {
        let doc = self.document.doc();
        let new_tracks: Vec<DeviceKey> = doc
            .song
            .tracks
            .iter()
            .filter(|t| t.armed && !pre.tracks.contains(&t.device))
            .map(|t| t.device.clone())
            .collect();
        if self.manual_rec && !new_tracks.is_empty() {
            // Manual Rec: the creation armed the new tracks; hand arming back to the user in
            // the same undo step.
            let batch = new_tracks
                .iter()
                .filter_map(|k| {
                    let t = self.document.doc().song.track(k)?;
                    Some(Command::Song(SongCommand::SetTrackFlags {
                        device: k.clone(),
                        muted: t.muted,
                        solo: t.solo,
                        armed: false,
                    }))
                })
                .collect();
            // A rejection is already reported to the view.
            let _ = self.apply_command_as(Command::Batch(batch), EditMode::JOIN);
        } else {
            for k in new_tracks {
                if !self.auto_armed.contains(&k) {
                    self.auto_armed.push(k);
                }
            }
        }
        if matches!(
            command,
            WorkflowCommand::CreateInstrument { .. } | WorkflowCommand::CreateInstrumentAt { .. }
        ) {
            self.give_starter_kit(&pre.scope_keys);
        }
        let doc = self.document.doc();
        if let WorkflowCommand::AutoRoute { devices, .. } = command {
            let n = devices.len();
            let message = format!("Auto-routed {n} device{}", if n == 1 { "" } else { "s" });
            self.after_view_change();
            self.inform(message);
            return;
        }
        // "Add the device only" is the plain add: no selection change, no message.
        let routed = match command {
            WorkflowCommand::CreateInstrument { options, .. }
            | WorkflowCommand::CreateInstrumentAt { options, .. }
            | WorkflowCommand::CreateEffect { options, .. }
            | WorkflowCommand::CreateEffectAt { options, .. }
            | WorkflowCommand::CreatePlayer { options, .. } => options.route,
            _ => true,
        };
        if !routed {
            return;
        }
        let new_device = doc
            .devices
            .iter()
            .filter(|d| !pre.scope_keys.contains(&d.key))
            .find(|d| !atomik_model::console::is_console_type(&d.type_id))
            .map(|d| (d.key.clone(), d.name.clone()));
        let Some((key, name)) = new_device else {
            return;
        };
        // All eight send/return slots used: the effect was added unrouted, which is a warning.
        let warning = pre.note.is_some();
        let message = match pre.note {
            Some(note) => Some(note.text().to_string()),
            None => self.created_message(command, &key, &name),
        };
        self.after_view_change();
        self.view
            .set_selection(std::slice::from_ref(&key), Some(&key));
        self.after_view_change();
        if let Some(m) = message {
            if warning {
                self.report(m);
            } else {
                self.inform(m);
            }
        }
    }

    /// "Created X with a mixer channel and a song track (armed)" or "Created X on insert 2 of
    /// Y"; `None` when nothing was routed (the plain add).
    fn created_message(
        &self,
        command: &WorkflowCommand,
        key: &DeviceKey,
        name: &str,
    ) -> Option<String> {
        let doc = self.document.doc();
        match command {
            WorkflowCommand::CreateInstrument { .. }
            | WorkflowCommand::CreateInstrumentAt { .. } => {
                let mut parts = Vec::new();
                if doc.console.channel_of(key).is_some() {
                    parts.push("a mixer channel");
                }
                if doc.song.track(key).is_some_and(|t| t.armed) {
                    parts.push("an armed song track");
                }
                if parts.is_empty() {
                    return None;
                }
                Some(format!("Created {name} with {}", parts.join(" and ")))
            }
            WorkflowCommand::CreatePlayer { .. } => {
                // The device its notes go on to: the head of the stack it was put on.
                let below = doc
                    .cables
                    .iter()
                    .find(|c| &c.from.device == key && c.from.socket == "notes_out")?
                    .to
                    .device
                    .clone();
                let below = doc.device(&below).map_or("the device", |d| &d.name);
                Some(format!("Created {name} above {below}"))
            }
            WorkflowCommand::CreateEffect { .. } | WorkflowCommand::CreateEffectAt { .. } => {
                // Created with the master selected: the first free send/return.
                if let Some(slot) = doc.console.return_slot(key) {
                    return Some(format!("Effect routed to send/return {}", slot + 1));
                }
                for ch in &doc.console.channels {
                    let chain = insert_chain(doc, &self.registry, &ch.channel);
                    if let Some(slot) = chain.iter().position(|k| k == key) {
                        // The channel is named after what feeds it ("Mono Bass"), the name the
                        // user chose, not the strip's own device ("Console Channel 3").
                        let channel = ch
                            .source
                            .as_ref()
                            .and_then(|s| doc.device(s))
                            .or_else(|| doc.device(&ch.channel))
                            .map_or("channel", |d| &d.name);
                        return Some(format!(
                            "Created {name} on insert {} of {channel}",
                            slot + 1
                        ));
                    }
                }
                let feeder = doc
                    .cables
                    .iter()
                    .find(|c| &c.to.device == key && c.to.socket == "in_l")
                    .map(|c| c.from.device.clone())?;
                let source = doc.device(&feeder).map_or("the device", |d| &d.name);
                Some(format!("Created {name} after {source}"))
            }
            _ => None,
        }
    }

    /// A new console selection arms the song track of its primary strip (the last one clicked)
    /// and disarms the tracks an earlier auto-arm armed, as creating an instrument does; the
    /// tracks the user armed stay. The track's device is selected in the rack, which is what
    /// the live keyboard plays while tracks are armed; the rack scrolls to show it. A strip without a track (a bus, an FX
    /// return, a channel with no song track) changes nothing. Unlike creation there is no
    /// enclosing step, so arming and disarming are one batched undo step of their own.
    pub(super) fn follow_console_selection(&mut self) {
        let selection = self.console.selected_strips();
        if selection == self.console_selection {
            return;
        }
        self.console_selection = selection;
        self.selection_changed = true;
        let doc = self.document.doc();
        let Some(device) = self
            .console
            .primary_strip()
            .and_then(|strip| doc.console.channel_index(&strip))
            .and_then(|i| doc.console.channels[i].source.clone())
            .filter(|source| doc.song.track(source).is_some())
        else {
            return;
        };
        self.arm_track_device(&device);
        self.reveal_in_rack(&device);
    }

    /// Scrolls the rack (the main window's and a detached one share the view) the least that
    /// shows `device`; nothing moves when it is already fully visible.
    fn reveal_in_rack(&mut self, device: &DeviceKey) {
        self.view.reveal_key(device);
    }

    /// A device newly selected in the rack that has a song track (an instrument, built-in or
    /// plugin) moves the live keyboard to it, as clicking its channel strip in the console does:
    /// its track is armed (and the tracks an earlier auto-arm armed are disarmed) through the
    /// same path. A device without a track, or one inside a container, changes nothing.
    pub(super) fn follow_rack_selection(&mut self) {
        let selected = self.view.selected().cloned();
        if selected == self.rack_selection {
            return;
        }
        self.rack_selection.clone_from(&selected);
        let Some(device) = selected else {
            return;
        };
        let doc = self.document.doc();
        if doc.song.track(&device).is_none() || doc.owner_device(&device) != device {
            return;
        }
        self.arm_track_device(&device);
    }

    /// A track header clicked (or stepped to) in the arrangement is a channel strip clicked in
    /// the console: the strip is selected there and the track armed and selected in the rack
    /// through the same path, and a plain click hands the keys to the rack.
    pub(super) fn follow_arrangement_track(&mut self, event: &UiEvent) {
        let Some(device) = self.arrangement.selected_track().cloned() else {
            self.arranged_track = None;
            return;
        };
        if self.arranged_track.as_ref() != Some(&device) {
            self.arranged_track = Some(device.clone());
            self.arrangement_track_changed = true;
            let channel = self
                .document
                .doc()
                .console
                .channel_of(&device)
                .map(|c| c.channel.clone());
            if let Some(channel) = channel {
                self.console.set_selected_strips(&[channel]);
                self.console_selection = self.console.selected_strips();
            }
            self.arm_track_device(&device);
            self.reveal_in_rack(&device);
        }
        if let UiEvent::PointerUp { modifiers, .. } = event {
            self.rack_focus_request |= std::mem::take(&mut self.arrangement_track_changed)
                && !modifiers.shift
                && !modifiers.command();
        }
    }

    /// Tells the arrangement which track's header arrow is lit (the track the master keyboard
    /// plays) and whether the arrows can be clicked (Separated mode), and Manual Rec's state.
    pub(super) fn sync_master_keyboard_marker(&mut self) {
        let separated = self.master_keyboard == crate::master_keyboard::MasterKeyboard::Separated;
        let playing = self
            .notes_target_device()
            .map(|d| d.key.clone())
            .filter(|k| self.doc().song.track(k).is_some());
        self.arrangement.set_master_keyboard(playing, separated);
        self.arrangement.set_manual_rec(self.manual_rec);
    }

    /// Whether Manual Rec is on: selecting a track does not arm it.
    pub fn manual_rec(&self) -> bool {
        self.manual_rec
    }

    /// Switches Manual Rec. Turning it on forgets which tracks the app armed on its own, so
    /// later creations never disarm tracks the user armed by hand.
    pub fn set_manual_rec(&mut self, on: bool) {
        if self.manual_rec == on {
            return;
        }
        self.manual_rec = on;
        if on {
            self.auto_armed.clear();
        }
        self.after_view_change();
        self.inform(if on {
            "Manual Rec: selecting a track no longer arms it"
        } else {
            "Manual Rec off: selecting a track arms it"
        });
    }

    /// How the master keyboard picks its track.
    pub fn master_keyboard_mode(&self) -> crate::master_keyboard::MasterKeyboard {
        self.master_keyboard
    }

    /// Sets how the master keyboard picks its track (the Workflow preference).
    pub fn set_master_keyboard_mode(&mut self, mode: crate::master_keyboard::MasterKeyboard) {
        if self.master_keyboard != mode {
            self.master_keyboard = mode;
            self.after_view_change();
        }
    }

    /// The track the Separated master keyboard plays (`None`: it follows the selection).
    pub fn master_keyboard_track(&self) -> Option<&DeviceKey> {
        self.mki.as_ref()
    }

    /// Chooses the track the Separated master keyboard plays; `None` hands it back to the
    /// selection. A key with no song track is refused.
    pub fn set_master_keyboard_track(&mut self, track: Option<DeviceKey>) {
        if track
            .as_ref()
            .is_some_and(|k| self.doc().song.track(k).is_none())
        {
            return;
        }
        self.mki = track;
        self.after_view_change();
    }

    /// Arms the song track of `device` and disarms the tracks an earlier auto-arm armed, then
    /// selects the device in the rack (what the live keyboard plays). One batched undo step.
    pub(super) fn arm_track_device(&mut self, device: &DeviceKey) {
        self.arm_track_device_as(device, EditMode::NORMAL);
    }

    /// [`Self::arm_track_device`] under an [`EditMode`]: the arming joins the undo step before it
    /// under `EditMode::JOIN`.
    pub(super) fn arm_track_device_as(&mut self, device: &DeviceKey, mode: EditMode) {
        let device = device.clone();
        let doc = self.document.doc();
        // An automation track (a channel strip, an effect) is never armed: nothing to play live.
        // It is still selected in the rack, and the other tracks keep their arming.
        if doc
            .song
            .track(&device)
            .is_some_and(|t| t.is_automation_only())
        {
            self.view
                .set_selection(std::slice::from_ref(&device), Some(&device));
            self.after_view_change();
            return;
        }
        // Manual Rec: the track is selected but arming stays with the user.
        if self.manual_rec {
            self.view
                .set_selection(std::slice::from_ref(&device), Some(&device));
            self.after_view_change();
            return;
        }
        let flags = |device: &DeviceKey, armed: bool| {
            doc.song.track(device).map(|t| {
                Command::Song(SongCommand::SetTrackFlags {
                    device: device.clone(),
                    muted: t.muted,
                    solo: t.solo,
                    armed,
                })
            })
        };
        let mut batch: Vec<Command> = self
            .auto_armed
            .iter()
            .filter(|k| **k != device && doc.song.track(k).is_some_and(|t| t.armed))
            .filter_map(|k| flags(k, false))
            .collect();
        self.auto_armed.retain(|k| *k == device);
        if doc.song.track(&device).is_some_and(|t| !t.armed) {
            batch.extend(flags(&device, true));
            self.auto_armed.push(device.clone());
        }
        if !batch.is_empty() {
            // A rejection is already reported to the view.
            let _ = self.apply_command_as(Command::Batch(batch), mode);
        }
        self.view
            .set_selection(std::slice::from_ref(&device), Some(&device));
        self.after_view_change();
    }
}
