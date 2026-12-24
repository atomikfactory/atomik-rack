//! Save to Library: the selected devices become a patch or a container item, a selected note
//! clip a clip item, written into the library folder (see [`atomik_library::LibrarySection`]).
//!
//! * The item text comes from the model (`save_device_item`, `save_clip_file`): the same
//!   selection always gives the same bytes. Saving is not an edit: the document and the undo
//!   history stay as they are.
//! * The file is written with the atomic text save under a free name
//!   ([`atomik_library::unique_name`]); the library and section folders are made on the first
//!   save (the browser never makes them). The name is the device's (the first one's, plus
//!   `+N` for the N others) or `<track> bar <bar>` for a clip, with the characters a file name
//!   cannot hold replaced by `_`.
//! * Audio the devices use is copied into the item's sibling bundle `<stem>/Audio/<hash>.wav`
//!   (the layout `atomik_render::bundle::existing_bundle_root` reads) by the library worker.
//!   The item is written first; the message that it is saved waits for the copy, which says
//!   so when audio is missing from the project.
//! * Afterwards the panel (when it shows) lists the section and selects the new row;
//!   otherwise the status line says `Saved 'X' to the library`. Errors go to the status line.
//!
//! # Load
//!
//! [`AppCore::load_library_item`] puts an item into the document where [`LoadTarget`] says,
//! as one undo step, and never edits the item file.
//!
//! * A **device row** (`atomik-device:<type>`) is added as the rack's browser adds it: the
//!   creation chain for an instrument or an effect at the top level, a plain add otherwise.
//! * A **patch** or **container** is pasted (`WorkflowCommand::PasteDevices`, or
//!   `PasteDevicesAt` for a rack slot): fresh keys, the cables between the devices kept. A
//!   `.atomikcontainer` that holds anything but one container is refused. At the top level
//!   each instrument that plays notes arrives with an empty song track, armed like a created
//!   one (`DeviceSnapshot::add_instrument_tracks`, `arm_track_device`), in the same undo step;
//!   inside a container, for an effect, and for Replace the load makes no track.
//! * Its **audio**: the pool entries are registered (no undo step), then a worker copies the
//!   `<hash>.wav` files the session bundle lacks from the item's sibling bundle into it and
//!   loads them for the engine, like an opened project's audio. A file the item does not have
//!   stays reported missing and can be relinked; the devices load anyway.
//! * A **clip** is pasted on a note lane: the selected note track and lane at the snapped
//!   playhead, or the lane of a track target.
//! * A **project** is not loaded here: the shell asks about unsaved changes and opens it
//!   ([`AppCore::take_open_request`]).
//! * A **MIDI file** (not an item; listed beside the audio) is imported as File > Import MIDI
//!   does ([`AppCore::import_midi`]).
//!
//! # Rename
//!
//! `BrowseAction::RenameItem` renames an item file inside the library folder (never the
//! folder itself, never anything outside it, `..` included), keeping its extension. The new
//! name must be a valid file name stem (the characters [`stem_of`] replaces are refused, not
//! replaced) and free: a file, or a folder such as an item's audio bundle, of that name
//! blocks it, except for the item itself (a change of case). The sibling bundle folder
//! `<stem>/` is renamed with the file; if that fails the file goes back. The favourite flag and
//! tags move to the new path in `library.json`, and the panel lists the place again and selects
//! the row and selects it. A refusal goes to the status line.
//!
//! # Delete
//!
//! `BrowseAction::DeleteItem` (the browser asked and the user confirmed, naming the item)
//! removes a patch, container or clip item file from the library folder. There is no system
//! trash helper, so the file is removed for good, and only what belongs to the item goes:
//!
//! * built-in devices (their rows are not files), anything outside the library folder (`..`
//!   included), the factory folder, projects and every other kind of file are refused;
//! * the item's own audio, `<stem>/Audio/<hash>.wav` of its sibling bundle for each asset the
//!   item lists, is removed unless another item or project of the same stem (they share the
//!   bundle) still lists that asset, or cannot be read to tell: that audio is kept and the
//!   message says so. A bundle folder that is a link is never entered, and the folders go only
//!   once empty (never a recursive delete);
//! * the favourite flag, tags, author, categories and list places move out of `library.json`,
//!   a running preview stops, and the panel lists the place again.
//!
//! A refusal or a failure goes to the status line.

use super::audition::span_chunks;
use super::*;
use crate::browser_workers::{CopyAssets, CopyReport};
use atomik_audio_file::save_text_atomic;
use atomik_device_sdk::DeviceKind;
use atomik_library::{
    CLIP_EXT, CONTAINER_EXT, FileKind, LibrarySection, PATCH_EXT, classify, device_type_of,
    unique_name,
};
use atomik_model::{
    ClipEntry, ClipFile, ClipSnapshot, ContainerCommand, CreateSource, DeviceSnapshot, ItemKind,
    LaneKind, RackSlot, WorkflowCommand, load_clip_file, load_device_item, replace_reason,
    save_clip_file, save_device_item,
};
use atomik_ui::Modifiers;
use std::collections::{BTreeMap, BTreeSet};

/// Where a library item loads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadTarget {
    /// Where a double click or Enter puts it: devices after the selected one in the rack view's
    /// scope (else at the end), a clip on the selected note track and lane at the snapped
    /// playhead.
    Default,
    /// A rack slot (a drop on the rack): `container` is the path key of the container the rack
    /// view showed, `None` at the top level (a column and an index, the column after the last
    /// makes a new one); inside a container only `slot.index` counts.
    Rack {
        /// The container the drop was in.
        container: Option<DeviceKey>,
        /// Where it goes.
        slot: RackSlot,
    },
    /// A device of the rack (a drop on its patch strip): a patch item of one device of the same
    /// type replaces the device's sound in place, as one undo step. Any other item is refused
    /// with a message.
    Device(DeviceKey),
    /// A device of the rack, or the device of a track (a drop on a device panel or on a track
    /// header): a device row or a one-device patch replaces it in place, as Replace Device
    /// does, as one undo step. A patch of the device's own type changes its sound instead.
    Replace(DeviceKey),
    /// A new song track at a place of the track list (a drop between two track headers): a
    /// device row or a patch of an instrument is created at the top level of the rack with its
    /// track, which goes there, as one undo step.
    NewTrack(atomik_model::TrackPlace),
    /// A note lane of a track at a song tick (a drop on the arrangement).
    Track {
        /// The track's instrument device.
        device: DeviceKey,
        /// The note lane.
        lane: usize,
        /// Where the clip starts.
        tick: i64,
    },
}

/// The longest audio clip saved to the library, in seconds.
const AUDIO_CLIP_MAX_SECONDS: u64 = 120;

/// The most characters of a file name stem.
const MAX_STEM: usize = 80;

/// `name` as a file name stem: characters a file name cannot hold become `_`, the ends lose
/// spaces and dots, and an empty result is `fallback`.
fn stem_of(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(MAX_STEM)
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c == ' ' || c == '.');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

impl<S: EngineSink> AppCore<S> {
    /// Saves the selected rack devices to the library: a single container goes to
    /// **Containers**, anything else to **Patches**. The document and the undo history do not
    /// change. A refusal or a write error goes to the status line.
    pub fn save_selection_to_library(&mut self) {
        if let Err(message) = self.save_devices() {
            self.report(message);
        }
    }

    /// Saves the selected note clip to the library's **Clips** section, named after its track
    /// and bar, with the song's tempo and meter at the clip's start. The document does not
    /// change. A refusal or a write error goes to the status line.
    pub fn save_clip_to_library(&mut self) {
        if let Err(message) = self.save_clip() {
            self.report(message);
        }
    }

    /// Loads the library item `path` (a patch, a container, a clip, a device row or a project)
    /// as [`LoadTarget`] says. A refusal or a read error goes to the status line and changes
    /// nothing. See the module docs.
    pub fn load_library_item(&mut self, path: &Path, target: LoadTarget) {
        if let Err(message) = self.load_item(path, target)
            && !message.is_empty()
        {
            self.report(message);
        }
    }

    /// Asks the shell to open the project, patch or container `path` as a project (after the
    /// unsaved-changes question). Other paths are ignored.
    pub(super) fn open_library_project(&mut self, path: &Path) {
        if matches!(
            classify(path, false),
            Some(FileKind::Project | FileKind::Patch | FileKind::Container)
        ) {
            self.request_open(path.to_path_buf());
        }
    }

    fn load_item(&mut self, path: &Path, target: LoadTarget) -> Result<(), String> {
        // A master chain patch replaces the master's effects, wherever it was dropped: only a
        // drop on another device is refused (it has no master to put the chain on).
        if let Some(text) = self.master_chain_text_of(path) {
            return match &target {
                LoadTarget::Device(d) | LoadTarget::Replace(d)
                    if self.doc().console.master.as_ref() != Some(d) =>
                {
                    Err(format!(
                        "'{}' is a master chain: drop it on the master section",
                        file_name(path)
                    ))
                }
                _ => self.apply_master_chain_text(path, &text),
            };
        }
        if let LoadTarget::Device(device) = &target {
            return match classify(path, false) {
                Some(FileKind::Patch) => self.apply_patch_file(path, device),
                _ => Err(format!("'{}' is not a device patch", file_name(path))),
            };
        }
        if let LoadTarget::Replace(device) = &target {
            return self.replace_with_item(path, device);
        }
        if let LoadTarget::NewTrack(place) = target {
            return self.load_new_track(path, place);
        }
        if let Some(type_id) = device_type_of(path) {
            return self.load_device_row(type_id, target);
        }
        // A drum kit loaded while a drum machine is selected fills that machine (one undo step)
        // instead of adding a second one.
        if matches!(target, LoadTarget::Default)
            && let Some(device) = self.selected_drum_machine_for_kit(path)
        {
            return self.apply_patch_file(path, &device);
        }
        match classify(path, false) {
            Some(kind @ (FileKind::Patch | FileKind::Container)) => {
                self.load_devices(path, kind, target)
            }
            Some(FileKind::Clip) => self.load_clip(path, target),
            Some(FileKind::Project) => {
                self.request_open(path.to_path_buf());
                Ok(())
            }
            // A MIDI file imports as File > Import MIDI does (errors reach the status line
            // there).
            Some(FileKind::Midi) => {
                self.import_midi(path, false);
                Ok(())
            }
            // A tab or score file imports as File > Import Tab or Score File does.
            Some(FileKind::Tab) => {
                self.import_tab(path, false);
                Ok(())
            }
            _ => Err(format!("'{}' is not a library item", file_name(path))),
        }
    }

    /// The selected drum machine, when `path` is a patch of one drum machine (a kit): the device
    /// a double click on the kit fills.
    fn selected_drum_machine_for_kit(&self, path: &Path) -> Option<DeviceKey> {
        if classify(path, false) != Some(FileKind::Patch) || !self.view.scope().is_empty() {
            return None;
        }
        let selected = self.view.primary()?;
        let target = self.doc().resolve(&selected)?;
        if target.type_id != super::drums::DRUM_MACHINE {
            return None;
        }
        let text = atomik_model::read_document_text(path).ok()?;
        let snapshot = load_device_item(&text, &self.registry).ok()?;
        (snapshot.single_device()?.type_id == target.type_id).then_some(selected)
    }

    /// Replaces `device` by the device row or the one-device patch `path` (see
    /// [`LoadTarget::Replace`]). The model's refusal is the message; a patch whose sound cannot
    /// be loaded after the swap puts the old device back.
    fn replace_with_item(&mut self, path: &Path, device: &DeviceKey) -> Result<(), String> {
        let name = file_name(path);
        let patch = classify(path, false) == Some(FileKind::Patch);
        let type_id = match device_type_of(path) {
            Some(type_id) => type_id.to_string(),
            None if patch => {
                let text = atomik_model::read_document_text(path)
                    .map_err(|e| format!("'{name}' cannot be read: {e}"))?;
                let snapshot = load_device_item(&text, &self.registry)
                    .map_err(|e| format!("'{name}' cannot be loaded: {e}"))?;
                snapshot
                    .single_device()
                    .map(|d| d.type_id.clone())
                    .ok_or_else(|| {
                        format!(
                            "'{name}' holds {} devices: a device patch holds exactly one",
                            snapshot.devices.len()
                        )
                    })?
            }
            None => {
                return Err(format!(
                    "'{name}' cannot replace a device: drop a device or a device patch"
                ));
            }
        };
        let current = self
            .doc()
            .resolve(device)
            .ok_or_else(|| format!("The device '{device}' is gone"))?
            .type_id
            .clone();
        if patch && current == type_id {
            return self.apply_patch_file(path, device);
        }
        let source = CreateSource::Type(type_id);
        if let Some(why) = replace_reason(self.doc(), &self.registry, device, &source) {
            return Err(why);
        }
        self.apply_workflow(WorkflowCommand::ReplaceDevice {
            target: device.clone(),
            source,
        })?;
        if !patch {
            return Ok(());
        }
        // The patch's sound joins the replacement's undo step.
        let applied = self.apply_patch_with(path, device, EditMode::JOIN);
        if applied.is_err() {
            self.undo();
        }
        applied
    }

    /// Creates the instrument of the device row or the patch `path` with a new song track at
    /// `place` (see [`LoadTarget::NewTrack`]).
    fn load_new_track(
        &mut self,
        path: &Path,
        place: atomik_model::TrackPlace,
    ) -> Result<(), String> {
        if let Some(type_id) = device_type_of(path) {
            self.create_instrument_track(CreateSource::Type(type_id.to_string()), place);
            return Ok(());
        }
        if classify(path, false) != Some(FileKind::Patch) {
            return Err(format!(
                "'{}' cannot make a track: drop an instrument or an instrument patch",
                file_name(path)
            ));
        }
        let before = self.track_keys();
        let slot = self.new_track_slot(place);
        self.load_devices(
            path,
            FileKind::Patch,
            LoadTarget::Rack {
                container: None,
                slot,
            },
        )?;
        self.place_new_tracks(&before, place);
        Ok(())
    }

    /// Adds the installed plugin `type_id` (a plugin row of the Devices section) where a device
    /// row of the same target would go.
    fn load_plugin_row(&mut self, type_id: &str, target: LoadTarget) -> Result<(), String> {
        let none = Modifiers::NONE;
        let top = self.view.scope().is_empty();
        let action = match target {
            LoadTarget::Rack {
                container: Some(container),
                slot,
            } => self
                .view
                .add_plugin_inside_for(type_id, &container, slot.index),
            LoadTarget::Rack {
                container: None,
                slot,
            } if top => self.view.add_plugin_slot_action_for(type_id, slot, none),
            _ => match self.view.scope_path() {
                Some(container) => self.view.add_plugin_inside_for(
                    type_id,
                    &container,
                    self.rack_add_index(Some(&container)),
                ),
                None => self.view.add_plugin_action_for(type_id, self.doc(), none),
            },
        }
        .ok_or_else(|| format!("Unknown device type '{type_id}'"))?;
        self.handle_action(action);
        Ok(())
    }

    fn load_device_row(&mut self, type_id: &str, target: LoadTarget) -> Result<(), String> {
        if is_plugin_type_id(type_id) {
            return self.load_plugin_row(type_id, target);
        }
        let desc = self
            .registry
            .descriptor(type_id)
            .ok_or_else(|| format!("Unknown device type '{type_id}'"))?;
        let none = Modifiers::NONE;
        let top = self.view.scope().is_empty();
        let action = match target {
            LoadTarget::Rack {
                container: Some(container),
                slot,
            } => add_inner(&container, slot.index, desc),
            LoadTarget::Rack {
                container: None,
                slot,
            } if top => self.view.add_device_slot_action_for(desc, slot, none),
            LoadTarget::Rack {
                container: None,
                slot,
            } => UiAction::Command(Command::AddDeviceAt {
                slot,
                type_id: type_id.to_string(),
                key: None,
            }),
            _ => match self.view.scope_path() {
                Some(container) => {
                    add_inner(&container, self.rack_add_index(Some(&container)), desc)
                }
                None => self.view.add_device_action_for(desc, self.doc(), none),
            },
        };
        self.handle_action(action);
        Ok(())
    }

    fn load_devices(
        &mut self,
        path: &Path,
        kind: FileKind,
        target: LoadTarget,
    ) -> Result<(), String> {
        let name = file_name(path);
        let text = atomik_model::read_document_text(path)
            .map_err(|e| format!("'{name}' cannot be read: {e}"))?;
        let snapshot = load_device_item(&text, &self.registry)
            .map_err(|e| format!("'{name}' cannot be loaded: {e}"))?;
        if kind == FileKind::Container && ItemKind::of(&snapshot) != ItemKind::Container {
            return Err(format!("'{name}' is not a container"));
        }
        // The plugins of the item that are not installed get stand-ins built from its layouts.
        let mut holder = empty_doc();
        holder.devices.clone_from(&snapshot.devices);
        register_stand_ins(&holder, &mut self.registry)
            .map_err(|e| format!("'{name}' cannot be loaded: {e}"))?;
        let assets = snapshot.assets.clone();
        // At the top level an instrument arrives with its song track, as a created one does;
        // inside a container (a slot or the open container) it stays a plain device.
        let top_level = match &target {
            LoadTarget::Rack { container, .. } => container.is_none(),
            _ => self.view.scope_path().is_none(),
        };
        let mut snapshot = snapshot;
        let with_tracks = if top_level {
            snapshot.add_instrument_tracks(&self.registry)
        } else {
            Vec::new()
        };
        let tracks_before: BTreeSet<DeviceKey> = self
            .doc()
            .song
            .tracks
            .iter()
            .map(|t| t.device.clone())
            .collect();
        // A loaded item is a new device (it stores no skin), not a paste.
        let devices_before = super::skin_ops::device_types(self.doc());
        match target {
            LoadTarget::Rack {
                container: None,
                slot,
            } => self.apply_workflow(WorkflowCommand::PasteDevicesAt {
                snapshot,
                container: None,
                slot,
                route: self.view.auto_route(),
            }),
            LoadTarget::Rack {
                container: Some(container),
                slot,
            } => self.apply_workflow(WorkflowCommand::PasteDevices {
                snapshot,
                container: Some(container),
                at: slot.index,
                route: false,
            }),
            _ => self.paste_devices(snapshot, Pane::Rack),
        }?;
        if !with_tracks.is_empty() {
            self.arm_loaded_track(&tracks_before);
        }
        self.skin_new_devices(&devices_before, EditMode::NORMAL);
        self.adopt_assets(&path.with_extension(""), &assets);
        Ok(())
    }

    /// Arms the last song track the load made and disarms the ones an earlier auto-arm armed
    /// (what creating an instrument does; Manual Rec leaves arming alone), in the load's own
    /// undo step.
    fn arm_loaded_track(&mut self, before: &BTreeSet<DeviceKey>) {
        let made = self
            .doc()
            .song
            .tracks
            .iter()
            .rev()
            .find(|t| !before.contains(&t.device))
            .map(|t| t.device.clone());
        if let Some(device) = made {
            self.arm_track_device_as(&device, EditMode::JOIN);
        }
    }

    fn load_clip(&mut self, path: &Path, target: LoadTarget) -> Result<(), String> {
        let (track, lane, at_tick) = match target {
            LoadTarget::Track { device, lane, tick } => (device, lane, tick),
            _ => {
                let song = &self.doc().song;
                let (track, lane) = self
                    .arrangement
                    .selected_lane()
                    .filter(|(t, l)| song.track(t).is_some_and(|t| t.is_note_lane(*l)))
                    .ok_or_else(|| "Select an instrument track to load a clip".to_string())?;
                (track.clone(), lane, self.snapped_playhead())
            }
        };
        let name = file_name(path);
        let text = atomik_model::read_document_text(path)
            .map_err(|e| format!("'{name}' cannot be read: {e}"))?;
        let file = load_clip_file(&text).map_err(|e| format!("'{name}' cannot be loaded: {e}"))?;
        let span = file.clip.length;
        let clips = ClipSnapshot {
            entries: vec![ClipEntry {
                plain: Default::default(),
                device: track.clone(),
                lane: LaneKind::Notes,
                note_lane: lane,
                clip: file.clip,
            }],
            origin: 0,
            span,
            assets: BTreeMap::new(),
        };
        self.apply_workflow(WorkflowCommand::PasteClips {
            track: Some(track),
            lane: Some(lane),
            at_tick,
            clips,
        })
    }

    /// Renames the library item `path` to the stem `to` (see the module docs). A refusal or a
    /// failure goes to the status line.
    pub(super) fn rename_library_item(&mut self, path: &Path, to: &str) {
        match self.rename_item(path, to) {
            Ok(new) => {
                self.library_moved(path, &new);
                self.show_renamed(new.clone());
                self.inform(format!(
                    "Renamed '{}' to '{}'",
                    stem_name(path),
                    stem_name(&new)
                ));
            }
            Err(message) => self.report(message),
        }
    }

    /// Deletes the library item `path` (see the module docs). The result goes to the status
    /// line.
    pub(super) fn delete_library_item(&mut self, path: &Path) {
        match self.delete_item(path) {
            Ok(message) => {
                self.stop_preview();
                self.library_deleted(path);
                self.report(message);
            }
            Err(message) => self.report(message),
        }
    }

    fn delete_item(&self, path: &Path) -> Result<String, String> {
        let name = file_name(path);
        if device_type_of(path).is_some() {
            return Err("Built-in devices cannot be deleted".into());
        }
        if self.in_factory(path) {
            return Err(format!("{name} is factory content and cannot be deleted"));
        }
        let root = self.library_folder()?;
        let inside = path != root
            && path.starts_with(&root)
            && !path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir));
        if !inside {
            return Err("Only items inside the library folder can be deleted".into());
        }
        let factory = path
            .strip_prefix(&root)
            .ok()
            .and_then(|rel| rel.components().next())
            .is_some_and(|c| c.as_os_str().eq_ignore_ascii_case("Factory"));
        if factory {
            return Err(format!("{name} is factory content and cannot be deleted"));
        }
        let kind = classify(path, false);
        if !matches!(
            kind,
            Some(FileKind::Patch | FileKind::Container | FileKind::Clip)
        ) {
            return Err(format!("{name} is not a patch, container or clip item"));
        }
        if !path.is_file() {
            return Err(format!("{name} is gone"));
        }
        // What the item uses, and what a same-named neighbour still uses.
        let (own, kept_for) = if kind == Some(FileKind::Clip) {
            (Vec::new(), None)
        } else {
            let own = item_hashes(path).map_err(|e| format!("{name} cannot be read: {e}"))?;
            let kept_for =
                shared_audio(path, &own).map_err(|e| format!("{name} cannot be deleted: {e}"))?;
            (own, kept_for)
        };
        std::fs::remove_file(path).map_err(|e| format!("{name} cannot be deleted: {e}"))?;
        let mut note = String::new();
        if !own.is_empty() {
            match &kept_for {
                Some((who, hashes)) => {
                    let free: Vec<String> = own
                        .iter()
                        .filter(|h| !hashes.contains(*h))
                        .cloned()
                        .collect();
                    remove_item_audio(&path.with_extension(""), &free);
                    note = format!(" (audio that {who} still uses was kept)");
                }
                None => remove_item_audio(&path.with_extension(""), &own),
            }
        }
        Ok(format!("Deleted {name}{note}"))
    }

    fn rename_item(&self, path: &Path, to: &str) -> Result<PathBuf, String> {
        if self.in_factory(path) {
            return Err(format!(
                "{} is factory content and cannot be renamed",
                file_name(path)
            ));
        }
        let root = self.library_folder()?;
        let inside = path != root
            && path.starts_with(&root)
            && !path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir));
        if !inside {
            return Err("Only items inside the library folder can be renamed".into());
        }
        let name = file_name(path);
        if !classify(path, false).is_some_and(|k| k.is_item() && k != FileKind::Device) {
            return Err(format!("'{name}' is not a library item"));
        }
        if !path.is_file() {
            return Err(format!("'{name}' is gone"));
        }
        let to = to.trim();
        if to.is_empty() {
            return Err("The name is empty".into());
        }
        if stem_of(to, "") != to {
            return Err(format!(
                "'{to}' contains characters a file name cannot hold"
            ));
        }
        let dir = path.parent().unwrap_or(&root);
        let mut new_name = to.to_string();
        if let Some(ext) = path.extension() {
            new_name.push('.');
            new_name.push_str(&ext.to_string_lossy());
        }
        let new = dir.join(new_name);
        // The item itself (and its audio folder) may differ in case only; anything else of
        // that name, a file or a folder, is taken.
        let bundle = path.with_extension("");
        let new_bundle = new.with_extension("");
        let file_taken = new.exists() && !same_name(&new, path);
        let folder_taken = new_bundle.exists() && !same_name(&new_bundle, &bundle);
        if file_taken || folder_taken {
            return Err(format!("'{to}' already exists in this folder"));
        }
        std::fs::rename(path, &new).map_err(|e| format!("'{name}' cannot be renamed: {e}"))?;
        if bundle.is_dir()
            && let Err(e) = std::fs::rename(&bundle, &new_bundle)
        {
            let _ = std::fs::rename(&new, path);
            return Err(format!(
                "The audio folder of '{name}' cannot be renamed: {e}"
            ));
        }
        Ok(new)
    }

    fn library_folder(&self) -> Result<PathBuf, String> {
        self.library_root().ok_or_else(|| {
            "There is no library folder: choose one in Settings > Workflow".to_string()
        })
    }

    fn save_devices(&mut self) -> Result<(), String> {
        let root = self.library_folder()?;
        let keys = self.view.selection();
        if keys.is_empty() {
            return Err("Nothing is selected to save to the library".into());
        }
        let doc = self.document.doc();
        let snapshot = DeviceSnapshot::capture(doc, &keys, false).map_err(|e| {
            if keys.iter().all(|k| {
                doc.device(k)
                    .is_some_and(|d| atomik_model::console::is_console_type(&d.type_id))
            }) {
                "The Master Section and the console devices cannot be saved to the library".into()
            } else {
                e.to_string()
            }
        })?;
        let kind = ItemKind::of(&snapshot);
        let (section, ext, fallback) = match kind {
            ItemKind::Container => (LibrarySection::Containers, CONTAINER_EXT, "Container"),
            _ => (LibrarySection::Patches, PATCH_EXT, "Patch"),
        };
        let first = snapshot.devices.first().map_or("", |d| d.name.as_str());
        let name = match snapshot.devices.len() {
            0 | 1 => stem_of(first, fallback),
            n => stem_of(&format!("{first}+{}", n - 1), fallback),
        };
        let text = save_device_item(&snapshot, doc);
        let hashes: Vec<String> = snapshot.assets.keys().cloned().collect();
        let (path, stem) = write_item(&root, section, &name, ext, &text)?;
        if hashes.is_empty() {
            self.library_saved(&stem, section, path, None);
            return Ok(());
        }
        let job = CopyAssets {
            name: stem.clone(),
            section,
            to_root: path.with_file_name(&stem),
            path,
            from: self.bundle_clone(),
            hashes,
        };
        self.copy_item_assets(job);
        Ok(())
    }

    fn save_clip(&mut self) -> Result<(), String> {
        let root = self.library_folder()?;
        let ids = self.arrangement.selected_clips();
        let [id] = ids.as_slice() else {
            return Err("Select exactly one note or audio clip to save to the library".into());
        };
        let doc = self.document.doc();
        let (track, _, clip) = doc
            .song
            .clip(*id)
            .ok_or_else(|| "The selected clip is gone".to_string())?;
        if clip.content.is_audio() {
            let id = *id;
            return self.save_audio_clip(&root, id);
        }
        if !clip.content.is_notes() {
            return Err("Only a note or an audio clip can be saved to the library".into());
        }
        let meters = doc.song.meter_table();
        let bar = meters.map().bar_at(clip.start);
        let meter = meters.map().meter_at(clip.start);
        let tempo_bpm = doc.song.tempo_table().map().bpm(clip.start as f64);
        let mut saved = clip.clone();
        saved.id = atomik_model::ClipId(0);
        saved.start = 0;
        let text = save_clip_file(&ClipFile {
            tempo_bpm,
            meter,
            clip: saved,
        })
        .map_err(|e| e.to_string())?;
        let track_name = doc
            .device(&track.device)
            .map_or_else(|| track.device.0.as_str(), |d| d.name.as_str());
        let name = stem_of(&format!("{track_name} bar {bar}"), "Clip");
        let (path, stem) = write_item(&root, LibrarySection::Clips, &name, CLIP_EXT, &text)?;
        self.library_saved(&stem, LibrarySection::Clips, path, None);
        Ok(())
    }

    /// Saves the audio clip `id` to the **Clips** section as an audio loop: a 32-bit float WAV
    /// file of the span the clip plays, unprocessed (the speaker's span, at the clip's gain, from
    /// the end down for a reversed clip), named after its track and bar. The library lists
    /// audio files in Clips already and the file browser previews them, so nothing about the
    /// library's formats changes. The document does not change.
    fn save_audio_clip(&mut self, root: &Path, id: ClipId) -> Result<(), String> {
        let doc = self.document.doc();
        let (track, _, clip) = doc
            .song
            .clip(id)
            .ok_or_else(|| "The selected clip is gone".to_string())?;
        let ClipContent::Audio(content) = &clip.content else {
            return Err("Only a note or an audio clip can be saved to the library".into());
        };
        let meta = doc
            .assets
            .get(&content.asset)
            .ok_or_else(|| "The audio file of the clip is missing".to_string())?;
        let rate = meta.sample_rate;
        let span = atomik_model::audition_span(
            &doc.song,
            rate,
            clip.start,
            content,
            clip.length,
            clip.start,
            meta.frames,
        )
        .ok_or_else(|| "The clip plays no audio".to_string())?;
        if span.end_frame - span.start_frame > u64::from(rate) * AUDIO_CLIP_MAX_SECONDS {
            return Err(format!(
                "The clip is longer than {AUDIO_CLIP_MAX_SECONDS} seconds: cut it to save it to the library"
            ));
        }
        let bar = doc.song.meter_table().map().bar_at(clip.start);
        let gain = 10f32.powf(content.gain_db.clamp(-120.0, 24.0) / 20.0);
        let track_name = doc
            .device(&track.device)
            .map_or_else(|| track.device.0.as_str(), |d| d.name.as_str());
        let name = stem_of(&format!("{track_name} bar {bar}"), "Clip");
        let (asset, _) = self
            .sound_of(clip, content)
            .ok_or_else(|| "The audio file of the clip is missing".to_string())?;
        let mut planes: Vec<Vec<f32>> = Vec::new();
        span_chunks(
            &asset,
            span.start_frame,
            span.end_frame,
            span.reverse,
            |chunk| {
                if planes.is_empty() {
                    planes = vec![Vec::new(); chunk.len()];
                }
                for (plane, part) in planes.iter_mut().zip(chunk) {
                    plane.extend(part.into_iter().map(|s| s * gain));
                }
                true
            },
        );
        let data = atomik_audio_file::AudioData::new(rate, planes)
            .map_err(|e| format!("The clip's audio cannot be read: {e}"))?;
        if data.frames() == 0 {
            return Err("The clip plays no audio".into());
        }
        let dir = root.join(LibrarySection::Clips.title());
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = unique_name(&dir, &name, "wav", &|p: &Path| p.exists());
        atomik_audio_file::write_wav_f32(&path, &data).map_err(|e| {
            let _ = std::fs::remove_file(&path);
            format!("{}: {e}", path.display())
        })?;
        let stem = path
            .file_stem()
            .map_or(name, |s| s.to_string_lossy().into_owned());
        self.library_saved(&stem, LibrarySection::Clips, path, None);
        Ok(())
    }

    /// An item is saved (its audio, if any, copied): show it, or say so.
    pub(super) fn library_saved(
        &mut self,
        name: &str,
        section: LibrarySection,
        path: PathBuf,
        warning: Option<String>,
    ) {
        let shown = self.show_saved(section, path);
        match warning {
            Some(warning) => self.report(warning),
            None if !shown => self.inform(format!("Saved '{name}' to the library")),
            None => {}
        }
    }

    /// The copy of an item's audio finished.
    pub(super) fn library_audio_copied(
        &mut self,
        name: &str,
        section: LibrarySection,
        path: PathBuf,
        report: &CopyReport,
    ) {
        let warning = if let Some(error) = &report.error {
            Some(format!(
                "Saved '{name}', but its audio was not copied: {error}"
            ))
        } else if report.missing > 0 {
            Some(format!(
                "Saved '{name}', but {} audio file(s) are missing from the project and were not copied",
                report.missing
            ))
        } else {
            None
        };
        self.library_saved(name, section, path, warning);
    }
}

/// Whether two paths name the same file in the same folder, ignoring case (the way a
/// case-insensitive file system sees them; on others only a case-only rename passes here).
fn same_name(a: &Path, b: &Path) -> bool {
    a.parent() == b.parent()
        && a.file_name().zip(b.file_name()).is_some_and(|(x, y)| {
            x.to_string_lossy().to_lowercase() == y.to_string_lossy().to_lowercase()
        })
}

/// The asset ids an item or project file lists (the keys of its `assets`).
fn item_hashes(path: &Path) -> Result<Vec<String>, String> {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > crate::browser_workers::ITEM_PROBE_MAX) {
        return Err("it is too large to read".into());
    }
    let text = atomik_model::read_document_text(path).map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(value
        .get("assets")
        .and_then(serde_json::Value::as_object)
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default())
}

/// The audio of `own` that another item or project of the same stem (the files that read the
/// bundle `path` writes beside itself) lists: that file's name and the shared asset ids. A
/// neighbour that cannot be read counts as using every asset. `Ok(None)` when nothing is
/// shared; an error when the folder cannot be listed, so nothing can be shown to be free.
fn shared_audio(path: &Path, own: &[String]) -> Result<Option<(String, BTreeSet<String>)>, String> {
    let unreadable = || "its folder cannot be read".to_owned();
    let stem = path
        .file_stem()
        .ok_or_else(unreadable)?
        .to_string_lossy()
        .to_lowercase();
    let entries =
        std::fs::read_dir(path.parent().ok_or_else(unreadable)?).map_err(|_| unreadable())?;
    let mut shared: BTreeSet<String> = BTreeSet::new();
    let mut who = String::new();
    for entry in entries.flatten() {
        let other = entry.path();
        let sibling = other != path
            && other.is_file()
            && other
                .file_stem()
                .is_some_and(|s| s.to_string_lossy().to_lowercase() == stem)
            && matches!(
                classify(&other, false),
                Some(FileKind::Patch | FileKind::Container | FileKind::Project)
            );
        if !sibling {
            continue;
        }
        match item_hashes(&other) {
            Ok(used) => {
                let both: Vec<&String> = own.iter().filter(|h| used.contains(*h)).collect();
                if both.is_empty() {
                    continue;
                }
                shared.extend(both.into_iter().cloned());
            }
            Err(_) => shared.extend(own.iter().cloned()),
        }
        if who.is_empty() {
            who = file_name(&other);
        }
    }
    Ok((!shared.is_empty()).then_some((who, shared)))
}

/// Removes `<bundle>/Audio/<hash>.wav` (and a `.peaks` file) for each of `hashes`, then the
/// `Audio`, `.peaks` and bundle folders if they are empty. A folder that is a link, a name
/// that is not an asset id and any failure are left alone: nothing outside the item's own
/// files is touched.
fn remove_item_audio(bundle: &Path, hashes: &[String]) {
    let real_dir = |p: &Path| {
        std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
    };
    let audio = bundle.join("Audio");
    if !real_dir(bundle) || !real_dir(&audio) {
        return;
    }
    let peaks = audio.join(".peaks");
    for hash in hashes {
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let _ = std::fs::remove_file(audio.join(format!("{hash}.wav")));
        if real_dir(&peaks) {
            let _ = std::fs::remove_file(peaks.join(format!("{hash}.peaks")));
        }
    }
    // `remove_dir` only removes an empty folder.
    let _ = std::fs::remove_dir(&peaks);
    let _ = std::fs::remove_dir(&audio);
    let _ = std::fs::remove_dir(bundle);
}

/// The stem of `path` for a message.
fn stem_name(path: &Path) -> String {
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// The file name of `path` for a message.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// The action that adds the device `desc` inside `container` at `index`.
/// Whether a device row's id is a plugin's (`clap.<id>`, `vst3.<id>`).
pub(super) fn is_plugin_type_id(id: &str) -> bool {
    atomik_device_sdk::PluginRef::from_type_id(id).is_some()
}

fn add_inner(container: &DeviceKey, index: usize, desc: &DeviceDescriptor) -> UiAction {
    UiAction::Command(Command::Container(ContainerCommand::AddInner {
        container: container.clone(),
        index,
        type_id: desc.type_id.to_string(),
        key: None,
        auto_split: desc.kind == DeviceKind::Instrument,
    }))
}

/// Writes `text` as `<root>/<Section>/<stem>.<ext>` under the first free name (also free of a
/// folder of that stem, where the item's audio goes), making the folders on the way. Returns
/// the path and the stem actually used.
fn write_item(
    root: &Path,
    section: LibrarySection,
    stem: &str,
    ext: &str,
    text: &str,
) -> Result<(PathBuf, String), String> {
    let folder = section
        .folder_name()
        .ok_or_else(|| "This section holds no files".to_string())?;
    let dir = root.join(folder);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let taken = |p: &Path| p.exists() || p.with_extension("").exists();
    let path = unique_name(&dir, stem, ext, &taken);
    save_text_atomic(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    let used = path
        .file_stem()
        .map_or_else(|| stem.to_string(), |s| s.to_string_lossy().into_owned());
    Ok((path, used))
}
