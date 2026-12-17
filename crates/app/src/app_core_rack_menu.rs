//! What the rack's Create and Replace Device menus and the drop of a device row on a track
//! header ask of the app core: the device types a menu lists, creating a device of a chosen
//! type as the browser does, and replacing a device in place by one of the same family.

use super::*;
use crate::context_menus::DeviceMenus;
use atomik_model::{CreateSource, RackSlot, TrackPlace, replace_reason};
use atomik_ui::arrangement::HeaderDrop;
use atomik_ui::browser::{device_groups, is_offered};
use std::collections::BTreeSet;

impl<S: EngineSink> AppCore<S> {
    /// The device types the rack menus list: every type that can be created at the top of the
    /// rack, and the types the selected device could be replaced by (those the model accepts
    /// for it; none when several devices or none are selected).
    pub fn device_menus(&self) -> DeviceMenus {
        let create = device_groups(&self.registry, |_| true);
        let replace = match self.replace_target() {
            Some(target) => {
                let current = self.doc().device(&target).map(|d| d.type_id.clone());
                device_groups(&self.registry, |d| {
                    current.as_deref() != Some(d.type_id)
                        && is_offered(d, false, 0)
                        && replace_reason(
                            self.doc(),
                            &self.registry,
                            &target,
                            &CreateSource::Type(d.type_id.to_string()),
                        )
                        .is_none()
                })
            }
            None => Vec::new(),
        };
        DeviceMenus { create, replace }
    }

    /// The device the Replace Device menu works on: the primary one of a rack selection of
    /// exactly one device.
    fn replace_target(&self) -> Option<DeviceKey> {
        if self.view.selection_len() != 1 {
            return None;
        }
        self.view.primary()
    }

    /// Creates a device of the built-in type `type_id` as picking its row in the device browser
    /// does (an instrument gets its track and channel, an effect goes after the selected
    /// device, a player into its stack). From a right click on the empty rack it goes to the
    /// place that was clicked, in that column, as a paste does, and past the last column into
    /// a new column (a player still joins the stack of the selection). A refusal is the
    /// message.
    pub fn create_device_of_type(&mut self, type_id: &str) {
        let Some(desc) = self.registry.descriptor(type_id) else {
            self.report(format!("There is no device type '{type_id}'"));
            return;
        };
        let slot = self
            .view
            .take_create_slot()
            .filter(|_| !atomik_ui::browser::is_player(type_id));
        let action = match slot {
            Some(slot) => {
                self.view
                    .add_device_slot_action_for(desc, slot, atomik_ui::Modifiers::NONE)
            }
            None => self.view.add_device_action_for(
                desc,
                self.document.doc(),
                atomik_ui::Modifiers::NONE,
            ),
        };
        self.handle_action(action);
    }

    /// Replaces the selected device by a device of the built-in type `type_id`: its track,
    /// channel, cables and place stay, and so do the values of the params both have. One undo
    /// step; the model's refusal is the message.
    pub fn replace_selected_device(&mut self, type_id: &str) {
        let Some(target) = self.replace_target() else {
            self.report("Select one device to replace");
            return;
        };
        self.replace_device_with(target, CreateSource::Type(type_id.to_string()));
    }

    /// Replaces `target` by a device of `source` as one undo step. The model's refusal is
    /// reported by the command, as for every edit.
    pub fn replace_device_with(&mut self, target: DeviceKey, source: CreateSource) {
        let _ = self.apply_command(Command::Workflow(WorkflowCommand::ReplaceDevice {
            target,
            source,
        }));
    }

    /// A row of the device browser dragged over the arrangement at window point `pos`: the
    /// device of the track header under it, outlined, when `source` may replace it, or the
    /// place between two tracks where an instrument would get a new track, with its line.
    /// `None` for `pos` or `source` clears the indicator.
    pub fn header_replace_hover(
        &mut self,
        pos: Option<Point>,
        source: Option<&CreateSource>,
    ) -> Option<HeaderDrop> {
        self.arrangement
            .replace_hover(pos, source, self.document.doc(), &self.registry)
    }

    /// Creates the instrument `source`, routed, with a new song track at `place` of the track
    /// list (a device dropped between two track headers), as one undo step. The model's refusal
    /// is reported by the command, as for every edit.
    pub fn create_instrument_track(&mut self, source: CreateSource, place: TrackPlace) {
        let before = self.track_keys();
        let created = self.apply_command(Command::Workflow(WorkflowCommand::CreateInstrumentAt {
            slot: self.new_track_slot(place),
            source,
            key: None,
            options: atomik_model::CreateOptions::default(),
        }));
        if created.is_ok() {
            self.place_new_tracks(&before, place);
        }
    }

    /// The devices that have a song track now.
    pub(super) fn track_keys(&self) -> BTreeSet<DeviceKey> {
        self.doc()
            .song
            .tracks
            .iter()
            .map(|t| t.device.clone())
            .collect()
    }

    /// The rack slot of the instrument of a new track at `place`: right after the device (and
    /// its console channel) of the track before the place, before the device of the first
    /// track at the top of the list, else at the end of the first column.
    pub(super) fn new_track_slot(&self, place: TrackPlace) -> RackSlot {
        let doc = self.doc();
        let end = RackSlot {
            column: 0,
            index: usize::MAX,
        };
        let tracks = &doc.song.tracks;
        if let Some(prev) = place.to_index.checked_sub(1).and_then(|i| tracks.get(i)) {
            let Some(mut slot) = doc.slot_of(&prev.device) else {
                return end;
            };
            if let Some(channel) = doc.console.channel_of(&prev.device)
                && let Some(after) = doc.slot_of(&channel.channel)
                && after.column == slot.column
            {
                slot.index = slot.index.max(after.index);
            }
            slot.index += 1;
            return slot;
        }
        tracks
            .first()
            .and_then(|t| doc.slot_of(&t.device))
            .unwrap_or(end)
    }

    /// Moves the song tracks made since `before` (the keys [`Self::track_keys`] gave) to
    /// `place`, in the undo step of what made them. Nothing when none was made or they are
    /// there already.
    pub(super) fn place_new_tracks(&mut self, before: &BTreeSet<DeviceKey>, place: TrackPlace) {
        let made: Vec<DeviceKey> = self
            .doc()
            .song
            .tracks
            .iter()
            .filter(|t| !before.contains(&t.device))
            .map(|t| t.device.clone())
            .collect();
        if made.is_empty() || !self.doc().song.moves_tracks(&made, place) {
            return;
        }
        // A rejection is already reported to the view.
        let _ = self.apply_command_as(
            Command::Song(atomik_model::SongCommand::MoveTracks {
                devices: made,
                place,
            }),
            EditMode::JOIN,
        );
    }
}
