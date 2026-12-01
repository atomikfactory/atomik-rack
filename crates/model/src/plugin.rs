//! Third-party plugin devices in the document.
//!
//! A plugin device is an ordinary [`crate::RackDevice`] whose type id is `clap.<id>` or
//! `vst3.<hex>` and which carries a [`PluginDoc`]: which plugin it is, a compact snapshot of
//! its layout (so a device can be built, cabled and saved when the plugin is missing),
//! the plugin's opaque state blob, the panel pins and the per-instance switches. Its params
//! live in [`crate::RackDevice::params`] under the keys `p<plugin param id>` (plus the
//! host-owned `bypass`) and are stored **sparsely**: only keys set by `SetParam`.
//!
//! The model never loads a plugin and never depends on a plugin crate: the descriptor of an
//! installed plugin is registered by the app from the scan cache
//! ([`atomik_device_sdk::Registry::register_plugin`]); that of a missing plugin comes from the
//! saved layout ([`register_stand_ins`]).
//!
//! # What the format saves of the layout
//!
//! Saving writes only the layout rows the project **uses** (a stored value, an automation
//! lane of a track or of a note clip, a macro target, a pin or a learned MIDI control),
//! sorted by id, so a plugin with 2 000 params does not write 2 000 rows per instance. In
//! memory the layout may hold the full table (the app has it from the scan,
//! [`crate::PluginCommand::SyncLayout`]); [`crate::RackDoc::compacted`] is the document as a
//! save and reload gives it back. The used rows are also what a plugin must keep listing when
//! its own table leaves them out ([`crate::RackDoc::plugin_pinned_rows`]: the controller
//! stand-ins some plugins publish as params), so a saved lane never loses its row.
//!
//! # Dead keys
//!
//! A `p<id>` key that the descriptor does not have (a newer plugin version dropped the param)
//! is kept in `params`, in automation lanes and in macro targets, and saved back unchanged;
//! nothing treats it as an error at load. New edits cannot name a dead key.

use crate::{DeviceKey, ModelError, RackDevice, RackDoc, RackSlot};
use atomik_device_sdk::{
    AUX_OUT_KEYS, CV_IN_KEYS, Channels, MAX_AUX_OUTPUTS, PluginFormat, PluginKindHint,
    PluginLayout, PluginParamInfo, PluginRef, PluginStateBlob, descriptor_for, is_plugin_type_id,
};
use atomik_device_sdk::{DeviceDescriptor, Registry};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Largest plugin state blob, in bytes. A state above [`crate::INLINE_STATE_BYTES`] is a file of
/// the project's bundle (see [`crate::StateFileRef`]), so this bounds what one plugin may keep,
/// not the size of the project text.
pub const MAX_PLUGIN_STATE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Largest total of all plugin state blobs of a project, in bytes: four plugins at the cap. The
/// memory the computer has bounds it further (the app refuses a state its memory limit forbids).
pub const MAX_PROJECT_PLUGIN_STATE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Largest plugin state a place that holds text only keeps (a device patch, an ARA view state,
/// and a state read inline from a project): 16 MiB, the cap before format 48.
pub const MAX_INLINE_STATE_BYTES: u64 = 16 * 1024 * 1024;
/// Which size cap refused a plugin state (see [`RackDoc::state_refusal`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateRefusal {
    /// The size that is over the cap: the state's own bytes, or the total of all the project's
    /// plugin states with this one in place of the stored one.
    pub bytes: u64,
    /// The cap it is over, in bytes.
    pub limit: u64,
    /// The cap is the project's total, not the one device's.
    pub project: bool,
}

/// Most params one plugin device pins as panel knobs.
pub const MAX_PINNED_PARAMS: usize = 16;
/// Most param rows a layout holds (the SDK's `MAX_PLUGIN_PARAMS`).
pub const MAX_LAYOUT_PARAMS: usize = atomik_device_sdk::MAX_PLUGIN_PARAMS;
/// First merge id of a plugin editor gesture: `SetParam`s with the same merge
/// id on the same param are one undo step. Clear of the macro drags (7 x 2^40).
pub const PLUGIN_GESTURE_MERGE_BASE: u64 = 8 << 40;

/// What the document keeps about one plugin device.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginDoc {
    /// The plugin's format.
    pub format: PluginFormat,
    /// The plugin's own id (the CLAP id string, or the 32 lowercase hex digits of the VST3 class
    /// id). `format` and `id` give the device's type id.
    pub id: String,
    /// Where the plugin was when the project was saved. Shown, never used to load anything.
    pub path_hint: Option<String>,
    /// The layout snapshot: name, vendor, version, ports and params. Saved compactly (see the
    /// module docs of `plugin.rs`).
    pub layout: PluginLayout,
    /// The plugin's opaque state, or `None` while it has none. Shared, so cloning a document
    /// (every command plans on a copy) does not copy megabytes.
    pub state: Option<Arc<PluginStateBlob>>,
    /// Up to [`MAX_PINNED_PARAMS`] param ids shown as knobs on the device panel, in order.
    pub pinned: Vec<u32>,
    /// The device runs on the audio callback thread.
    pub run_on_audio_thread: bool,
    /// The panel's power switch: off behaves like bypass with processing stopped.
    pub powered: bool,
}

impl PluginDoc {
    /// A new plugin doc: no state, no pins, powered, not pinned to the audio thread.
    pub fn new(plugin: &PluginRef, layout: PluginLayout, path_hint: Option<String>) -> Self {
        Self {
            format: plugin.format,
            id: plugin.id.clone(),
            path_hint,
            layout,
            state: None,
            pinned: Vec::new(),
            run_on_audio_thread: false,
            powered: true,
        }
    }

    /// The (format, id) pair.
    pub fn plugin_ref(&self) -> PluginRef {
        PluginRef {
            format: self.format,
            id: self.id.clone(),
        }
    }

    /// The registry type id, `clap.<id>` or `vst3.<id>`.
    pub fn type_id(&self) -> String {
        self.plugin_ref().type_id()
    }

    /// The plugin's name (from the layout snapshot).
    pub fn name(&self) -> &str {
        &self.layout.name
    }

    /// The plugin's vendor.
    pub fn vendor(&self) -> &str {
        &self.layout.vendor
    }

    /// The plugin's version string.
    pub fn version(&self) -> &str {
        &self.layout.version
    }
}

/// A plugin edit (wrapped in `Command::Plugin`). Every command is one undo step except
/// [`PluginCommand::SyncState`] and [`PluginCommand::SyncLayout`], which are not undo steps (like
/// `RegisterAsset`): they report data the plugin owns, so undoing other edits never rolls a
/// patch back. Neither returns a sync op, leaves the redo history alone and ends no drag-merge
/// group. A patch or preset change is one undo step through [`PluginCommand::SetState`].
#[derive(Debug, Clone, PartialEq)]
pub enum PluginCommand {
    /// Add a plugin device at rack `index` (clamped), at the top level or inside `container` (a
    /// path key). The plugin's type must be registered ([`atomik_device_sdk::Registry::register_plugin`]
    /// from the scan cache) and `layout` must be its layout. The device is named after the
    /// plugin and keyed after its name; an instrument also gets its console channel, in the same
    /// undo step; inside a container `auto_split` adds a full-range note split.
    Add {
        /// Rack position (clamped).
        index: usize,
        /// The container (path key) to add into, or `None` for the top level.
        container: Option<DeviceKey>,
        /// The plugin.
        plugin: PluginRef,
        /// Its layout, as the scan reports it.
        layout: PluginLayout,
        /// Where the plugin was found (kept in the project as a hint).
        path_hint: Option<String>,
        /// Explicit (local) key, or `None` to generate one.
        key: Option<DeviceKey>,
        /// Also add a full-range split to an instrument inside a container.
        auto_split: bool,
    },
    /// [`PluginCommand::Add`] at a rack column slot at the top level (see
    /// [`crate::Command::AddDeviceAt`] for how the slot resolves): the plugin lands at
    /// `slot.index` of `slot.column`, and `slot.column == columns` appends a new column in the
    /// same undo step. For a plugin that is neither an instrument nor an effect (those go
    /// through the creation commands); an instrument still gets its console channel.
    AddAt {
        /// Where the plugin goes.
        slot: RackSlot,
        /// The plugin.
        plugin: PluginRef,
        /// Its layout, as the scan reports it.
        layout: PluginLayout,
        /// Where the plugin was found (kept in the project as a hint).
        path_hint: Option<String>,
        /// Explicit (local) key, or `None` to generate one.
        key: Option<DeviceKey>,
    },
    /// Replace the plugin's state blob as one undo step (a preset loaded, a patch changed in the
    /// plugin's own window): undo and redo hand the blob back to the live instance. Commands
    /// that carry the same `merge` id and follow each other fold into one step; the limits of
    /// [`PluginCommand::SyncState`] apply.
    SetState {
        /// The plugin device (path key allowed).
        device: DeviceKey,
        /// The new state.
        state: PluginStateBlob,
        /// Gesture id: consecutive commands with the same id are one undo step.
        merge: Option<u64>,
    },
    /// Store the plugin's state blob (not an undo step; refused above 2 GiB per blob or 8 GiB
    /// per project). The app sends it after every capture.
    SyncState {
        /// The plugin device (path key allowed).
        device: DeviceKey,
        /// The state.
        state: PluginStateBlob,
    },
    /// Replace the device's layout snapshot with the real plugin's (not an undo step): the app
    /// sends it when the instance is created, so the document holds the full param table and a
    /// newer version's vendor and version strings. Pins and params are left as they are.
    SyncLayout {
        /// The plugin device (path key allowed).
        device: DeviceKey,
        /// The layout.
        layout: PluginLayout,
    },
    /// Set the panel pins (at most 16 distinct ids of the layout, in order).
    SetPinned {
        /// The plugin device.
        device: DeviceKey,
        /// The pinned param ids.
        pinned: Vec<u32>,
    },
    /// Switch RUN ON AUDIO THREAD.
    SetRunMode {
        /// The plugin device.
        device: DeviceKey,
        /// The new setting.
        run_on_audio_thread: bool,
    },
    /// Switch the panel's power.
    SetPower {
        /// The plugin device.
        device: DeviceKey,
        /// The new setting.
        powered: bool,
    },
    /// Re-point a (stand-in) plugin device at another registered plugin, keeping its state,
    /// cables, params, automation, macros and console channel. Refused when the kinds differ,
    /// when a cabled socket is missing in the new plugin, or when an automated or macro-mapped
    /// param is (the error names it). Pins the new layout lacks are dropped (undo brings them
    /// back); stored values of missing params stay as dead keys.
    Relink {
        /// The plugin device.
        device: DeviceKey,
        /// The new plugin.
        plugin: PluginRef,
        /// Its layout.
        layout: PluginLayout,
        /// The new path hint.
        path_hint: Option<String>,
    },
}

// ------------------------------------------------------------------------------ param keys

/// The plugin param id of a key `p<decimal>` in its canonical form (no leading zeros, fits 32
/// bits), or `None` for `bypass` and anything else.
pub(crate) fn param_id_of_key(key: &str) -> Option<u32> {
    let digits = key.strip_prefix('p')?;
    let id: u32 = digits.parse().ok()?;
    (digits == id.to_string()).then_some(id)
}

/// True for a `p<id>` key of a plugin device that the descriptor does not have: kept, never an
/// error at load.
pub(crate) fn is_dead_plugin_param(desc: &DeviceDescriptor, param: &str) -> bool {
    is_plugin_type_id(desc.type_id)
        && param_id_of_key(param).is_some()
        && desc.param_by_key(param).is_none()
}

// ------------------------------------------------------------------------------ layouts

/// What is wrong with a layout: the row (index into `params`) when it is about one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LayoutFault {
    pub(crate) row: Option<usize>,
    pub(crate) message: String,
}

fn fault(message: impl Into<String>) -> LayoutFault {
    LayoutFault {
        row: None,
        message: message.into(),
    }
}

/// Checks that a descriptor can be built from `layout` for `plugin` (the SDK's rules, without
/// building or interning one): a valid plugin id, at most 2 048 params with distinct ids and
/// valid ranges, at least one socket.
pub(crate) fn validate_layout(
    plugin: &PluginRef,
    layout: &PluginLayout,
) -> Result<(), LayoutFault> {
    let id_ok = match plugin.format {
        PluginFormat::Clap => {
            !plugin.id.is_empty()
                && plugin.id.len() <= 256
                && plugin
                    .id
                    .chars()
                    .all(|c| !c.is_whitespace() && !c.is_control())
        }
        PluginFormat::Vst3 => {
            plugin.id.len() == 32
                && plugin
                    .id
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        }
    };
    if !id_ok {
        return Err(fault(format!("{:?} is not a valid plugin id", plugin.id)));
    }
    if usize::from(layout.aux_out) > MAX_AUX_OUTPUTS {
        return Err(fault(format!(
            "a layout holds at most {MAX_AUX_OUTPUTS} aux output pairs, found {}",
            layout.aux_out
        )));
    }
    if layout.params.len() > MAX_LAYOUT_PARAMS {
        return Err(fault(format!(
            "a layout holds at most {MAX_LAYOUT_PARAMS} params, found {}",
            layout.params.len()
        )));
    }
    let mut seen = BTreeSet::new();
    for (i, p) in layout.params.iter().enumerate() {
        let row = |message: String| LayoutFault {
            row: Some(i),
            message,
        };
        if !seen.insert(p.id) {
            return Err(row(format!("duplicate param id {}", p.id)));
        }
        if !(p.min.is_finite() && p.max.is_finite() && p.default.is_finite()) {
            return Err(row(format!(
                "param {} has a value that is not finite",
                p.id
            )));
        }
        match plugin.format {
            PluginFormat::Clap if p.min > p.max => {
                return Err(row(format!(
                    "param {} has an empty range: min {} is above max {}",
                    p.id, p.min, p.max
                )));
            }
            PluginFormat::Vst3 if p.stepped && p.steps == 0 => {
                return Err(row(format!("stepped param {} needs steps above 0", p.id)));
            }
            _ => {}
        }
    }
    let has_port = layout.main_in.is_some()
        || layout.main_out.is_some()
        || layout.sidechain
        || layout.notes_in
        || layout.notes_out;
    if !has_port {
        return Err(fault(
            "a plugin needs at least one audio or notes port (socket)",
        ));
    }
    Ok(())
}

/// The socket keys a layout gives its device, in the SDK's order.
pub(crate) fn socket_keys(layout: &PluginLayout) -> Vec<&'static str> {
    let mut keys = Vec::new();
    if layout.main_in.is_some() {
        keys.extend(["in_l", "in_r"]);
    }
    if layout.sidechain {
        keys.extend(["sc_in_l", "sc_in_r"]);
    }
    if layout.notes_in {
        keys.push("notes_in");
    }
    if layout.main_out.is_some() {
        keys.extend(["out_l", "out_r"]);
    }
    if layout.notes_out {
        keys.push("notes_out");
    }
    keys.extend(CV_IN_KEYS);
    for pair in AUX_OUT_KEYS.iter().take(usize::from(layout.aux_out)) {
        keys.extend(pair);
    }
    keys
}

/// Checks that the registered descriptor of the plugin has exactly the sockets `layout` implies.
pub(crate) fn check_matches_registered(
    desc: &DeviceDescriptor,
    layout: &PluginLayout,
) -> Result<(), ModelError> {
    let have: Vec<&str> = desc.sockets.iter().map(|s| s.key).collect();
    if have != socket_keys(layout) {
        return Err(ModelError::BadPlugin(format!(
            "the layout of {} does not match the registered plugin (sockets {:?} against {:?})",
            desc.type_id,
            socket_keys(layout),
            have
        )));
    }
    Ok(())
}

/// The key base for a device made from a plugin named `name`: lowercase letters and digits,
/// other runs become one `-`.
pub(crate) fn key_base_of_name(name: &str) -> String {
    let mut base = String::new();
    let mut dash = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if dash && !base.is_empty() {
                base.push('-');
            }
            dash = false;
            base.push(c.to_ascii_lowercase());
        } else {
            dash = true;
        }
    }
    if !base.starts_with(|c: char| c.is_ascii_lowercase()) {
        base.insert_str(0, if base.is_empty() { "plugin" } else { "p-" });
    }
    if base == crate::INTERFACE_KEY || base == crate::BOUNDARY_KEY {
        base.push_str("-device");
    }
    base
}

// ------------------------------------------------------------------------------ document

/// Every plugin device of `devices`, depth first in document order, with its path key.
pub(crate) fn walk_plugins<'d>(
    devices: &'d [RackDevice],
    prefix: &str,
    out: &mut Vec<(String, &'d RackDevice)>,
) {
    for d in devices {
        // A device that is neither a plugin nor a container needs no path (the walk runs every
        // frame of the app for a document without plugins).
        if d.plugin.is_none() && d.inner.is_none() {
            continue;
        }
        let path = format!("{prefix}{}", d.key.0);
        if d.plugin.is_some() {
            out.push((path.clone(), d));
        }
        if let Some(inner) = &d.inner {
            walk_plugins(&inner.devices, &format!("{path}/"), out);
        }
    }
}

impl RackDoc {
    /// Every plugin device (at any depth) as `(path key, device)`, in document order.
    pub fn plugin_devices(&self) -> Vec<(DeviceKey, &RackDevice)> {
        let mut out = Vec::new();
        walk_plugins(&self.devices, "", &mut out);
        out.into_iter().map(|(p, d)| (DeviceKey(p), d)).collect()
    }

    /// The param ids each plugin device (path key) uses: a stored value, an automation lane, a
    /// macro target or a pin. Saving writes exactly these layout rows (if the layout has them).
    pub(crate) fn plugin_param_usage(&self) -> BTreeMap<String, BTreeSet<u32>> {
        let mut used: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
        for (path, d) in {
            let mut v = Vec::new();
            walk_plugins(&self.devices, "", &mut v);
            v
        } {
            let ids = used.entry(path).or_default();
            ids.extend(d.params.keys().filter_map(|k| param_id_of_key(k)));
            if let Some(p) = &d.plugin {
                ids.extend(p.pinned.iter().copied());
            }
        }
        for t in &self.song.tracks {
            for lane in &t.lanes {
                if let crate::LaneKind::Automation(param) = &lane.kind
                    && let Some(id) = param_id_of_key(param)
                    && let Some(ids) = used.get_mut(&t.device.0)
                {
                    ids.insert(id);
                }
            }
        }
        fn macros(
            devices: &[RackDevice],
            prefix: &str,
            used: &mut BTreeMap<String, BTreeSet<u32>>,
        ) {
            for d in devices {
                let Some(inner) = &d.inner else { continue };
                let path = format!("{prefix}{}", d.key.0);
                for m in &inner.macros {
                    for t in &m.targets {
                        if let Some(id) = param_id_of_key(&t.param)
                            && let Some(ids) = used.get_mut(&format!("{path}/{}", t.device.0))
                        {
                            ids.insert(id);
                        }
                    }
                }
                macros(&inner.devices, &format!("{path}/"), used);
            }
        }
        macros(&self.devices, "", &mut used);
        // The params a macro bank drives.
        for a in &self.macros.assigns {
            if let Some(id) = param_id_of_key(&a.param)
                && let Some(ids) = used.get_mut(&a.device.0)
            {
                ids.insert(id);
            }
        }
        // The lanes of a note clip, which may drive any device.
        for t in &self.song.tracks {
            for lane in t.note_lanes() {
                for clip in &lane.clips {
                    for p in &clip.param_lanes {
                        if let Some(id) = param_id_of_key(&p.param)
                            && let Some(ids) = used.get_mut(&p.device.0)
                        {
                            ids.insert(id);
                        }
                    }
                }
            }
        }
        // The controls a MIDI mapping (a learned one) drives.
        for m in &self.midi_maps {
            if let crate::MidiTarget::Param { device, param } = &m.target
                && let Some(id) = param_id_of_key(param)
                && let Some(ids) = used.get_mut(&device.0)
            {
                ids.insert(id);
            }
        }
        used
    }

    /// The layout rows the project uses, per plugin: what a plugin must still list although its
    /// own table leaves them out (the controller stand-ins a plugin may publish as parameters).
    /// A row is one a stored value, a lane (a track's or a note clip's), a macro target, a pin
    /// or a MIDI mapping names, taken from the layout snapshot of the device that uses it (the
    /// first device wins when two of the same plugin disagree). A param the snapshot has no row
    /// for (a dead key) is not in the result. Rows are in id order.
    pub fn plugin_pinned_rows(&self) -> BTreeMap<PluginRef, Vec<PluginParamInfo>> {
        let used = self.plugin_param_usage();
        let mut out: BTreeMap<PluginRef, BTreeMap<u32, PluginParamInfo>> = BTreeMap::new();
        for (path, d) in {
            let mut v = Vec::new();
            walk_plugins(&self.devices, "", &mut v);
            v
        } {
            let (Some(p), Some(ids)) = (&d.plugin, used.get(&path)) else {
                continue;
            };
            let rows = out.entry(p.plugin_ref()).or_default();
            for row in p.layout.params.iter().filter(|r| ids.contains(&r.id)) {
                rows.entry(row.id).or_insert_with(|| row.clone());
            }
        }
        out.into_iter()
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(plugin, rows)| (plugin, rows.into_values().collect()))
            .collect()
    }

    /// The document as a save and reload gives it back: every plugin layout keeps only the rows
    /// the project uses (see the module docs of `plugin.rs`). Idempotent.
    pub fn compacted(&self) -> RackDoc {
        let used = self.plugin_param_usage();
        let mut doc = self.clone();
        for (path, ids) in used {
            if let Some(p) = doc
                .resolve_mut(&DeviceKey(path))
                .and_then(|d| d.plugin.as_mut())
            {
                p.layout.params.retain(|row| ids.contains(&row.id));
                p.layout.params.sort_by_key(|row| row.id);
            }
        }
        doc
    }

    /// The cap that would refuse a state of `len` bytes for the plugin device at `device`, if any
    /// (the same rule `SyncState` and `SetState` apply): the per-plugin cap first, then the
    /// project's total.
    pub fn state_refusal(&self, device: &DeviceKey, len: u64) -> Option<StateRefusal> {
        if len > MAX_PLUGIN_STATE_BYTES {
            return Some(StateRefusal {
                bytes: len,
                limit: MAX_PLUGIN_STATE_BYTES,
                project: false,
            });
        }
        let total = self.plugin_state_bytes(Some(device)) + len;
        (total > MAX_PROJECT_PLUGIN_STATE_BYTES).then_some(StateRefusal {
            bytes: total,
            limit: MAX_PROJECT_PLUGIN_STATE_BYTES,
            project: true,
        })
    }

    /// Total state bytes of all plugin devices, skipping the one at `except` (path key): what the
    /// plugin states of the project hold now.
    pub fn plugin_state_total(&self, except: Option<&DeviceKey>) -> u64 {
        self.plugin_state_bytes(except)
    }
    /// Total state bytes of all plugin devices, skipping the one at `except` (path key).
    pub(crate) fn plugin_state_bytes(&self, except: Option<&DeviceKey>) -> u64 {
        let mut all = Vec::new();
        walk_plugins(&self.devices, "", &mut all);
        all.iter()
            .filter(|(p, _)| except.is_none_or(|k| k.0 != *p))
            .filter_map(|(_, d)| d.plugin.as_ref()?.state.as_ref())
            .map(|s| s.0.len() as u64)
            .sum()
    }
}

/// Adds the param rows of `from` that `into` lacks, keeping the rows sorted by id (a stand-in
/// descriptor is the union of the rows the instances of one plugin saved).
pub(crate) fn merge_rows(into: &mut PluginLayout, from: &PluginLayout) {
    for row in &from.params {
        if !into.params.iter().any(|r| r.id == row.id) {
            into.params.push(row.clone());
        }
    }
    into.params.sort_by_key(|r| r.id);
}

/// True when the saved layout implies sockets the registered descriptor of the same plugin lacks:
/// the project was saved after the plugin changed its buses and the scan has not seen it yet.
pub(crate) fn saved_has_more_sockets(
    desc: &DeviceDescriptor,
    plugin: &PluginRef,
    saved: &PluginLayout,
) -> bool {
    descriptor_for(plugin, saved).is_ok_and(|saved| {
        saved
            .sockets
            .iter()
            .any(|s| desc.socket_by_key(s.key).is_none())
    })
}

/// The type ids of the plugin devices of `doc` that `registry` does not know, from the saved
/// layouts, as `(type id, plugin, layout)`, sorted by type id. A known plugin whose saved layout
/// has sockets the registered one lacks counts too (its saved layout wins until the plugin
/// itself says what it has now).
fn missing_types(doc: &RackDoc, registry: &Registry) -> Vec<(String, PluginRef, PluginLayout)> {
    let mut found: BTreeMap<String, (PluginRef, PluginLayout)> = BTreeMap::new();
    for (_, d) in doc.plugin_devices() {
        let Some(p) = &d.plugin else { continue };
        let known = registry
            .descriptor(&d.type_id)
            .filter(|_| registry.get(&d.type_id).is_some());
        let stale =
            known.is_some_and(|desc| saved_has_more_sockets(desc, &p.plugin_ref(), &p.layout));
        if known.is_none() || stale {
            // Every instance saved only the rows it uses, so the type's stand-in descriptor is
            // the union of the rows of all its instances (the first instance's other fields win).
            found
                .entry(d.type_id.clone())
                .and_modify(|(_, layout)| merge_rows(layout, &p.layout))
                .or_insert_with(|| (p.plugin_ref(), p.layout.clone()));
        }
    }
    found.into_iter().map(|(t, (p, l))| (t, p, l)).collect()
}

/// Registers, for every plugin device of `doc` whose type `registry` does not know (not
/// installed, not scanned, disabled), a descriptor built from the saved layout, so the
/// document works with commands, expansion and the console while the plugin is missing. Returns
/// the registered type ids, sorted. Types the registry knows are left alone. A layout that cannot
/// be built is an error.
///
/// Call it after [`crate::load_project`] (and after a rescan changes the registry): loading
/// itself never changes the registry it is given.
pub fn register_stand_ins(
    doc: &RackDoc,
    registry: &mut Registry,
) -> Result<Vec<String>, ModelError> {
    let mut added = Vec::new();
    for (type_id, plugin, layout) in missing_types(doc, registry) {
        validate_layout(&plugin, &layout)
            .map_err(|f| ModelError::BadPlugin(format!("{type_id}: {}", f.message)))?;
        let desc = descriptor_for(&plugin, &layout)
            .map_err(|e| ModelError::BadPlugin(format!("{type_id}: {e}")))?;
        // A known type whose scan lacks sockets the project uses is replaced.
        let _ = registry.unregister_plugin(&type_id);
        registry
            .register_plugin(type_id.clone(), desc)
            .map_err(|e| ModelError::BadPlugin(format!("{type_id}: {e}")))?;
        added.push(type_id);
    }
    Ok(added)
}

/// Calls `f` on the plugin reference and layout of every plugin a command names: the plugin
/// adds, relinks and replacements, creations from a plugin, and the commands of a batch. The app
/// uses it to hand a command the freshest layout it knows before the command is planned.
pub fn map_plugin_layouts(
    command: &mut crate::Command,
    f: &mut dyn FnMut(&PluginRef, &mut PluginLayout),
) {
    use crate::{Command, WorkflowCommand};
    fn source(source: &mut crate::CreateSource, f: &mut dyn FnMut(&PluginRef, &mut PluginLayout)) {
        if let crate::CreateSource::Plugin { plugin, layout, .. } = source {
            f(plugin, layout);
        }
    }
    match command {
        Command::Plugin(
            PluginCommand::Add { plugin, layout, .. }
            | PluginCommand::AddAt { plugin, layout, .. }
            | PluginCommand::Relink { plugin, layout, .. },
        ) => f(plugin, layout),
        Command::Workflow(
            WorkflowCommand::CreateInstrument { source: s, .. }
            | WorkflowCommand::CreateInstrumentAt { source: s, .. }
            | WorkflowCommand::CreateEffect { source: s, .. }
            | WorkflowCommand::CreateEffectAt { source: s, .. }
            | WorkflowCommand::ReplaceDevice { source: s, .. },
        ) => source(s, f),
        Command::Batch(commands) => {
            for c in commands {
                map_plugin_layouts(c, f);
            }
        }
        _ => {}
    }
}

/// The cables of `doc`, at any depth, with an end on a device of type `type_id` whose socket
/// `desc` does not have: the cables that go when the plugin's layout changed and a port vanished.
/// Each is returned with the path key of its container (`None` at the top level).
pub fn cables_off_layout(
    doc: &RackDoc,
    type_id: &str,
    desc: &DeviceDescriptor,
) -> Vec<(Option<DeviceKey>, crate::Cable)> {
    fn scope(
        devices: &[RackDevice],
        cables: &[crate::Cable],
        container: Option<DeviceKey>,
        type_id: &str,
        desc: &DeviceDescriptor,
        out: &mut Vec<(Option<DeviceKey>, crate::Cable)>,
    ) {
        let gone = |end: &crate::SocketRef| {
            devices
                .iter()
                .any(|d| d.key == end.device && d.type_id == type_id)
                && desc.socket_by_key(&end.socket).is_none()
        };
        for c in cables {
            if gone(&c.from) || gone(&c.to) {
                out.push((container.clone(), c.clone()));
            }
        }
        for d in devices {
            if let Some(inner) = &d.inner {
                let path = match &container {
                    Some(c) => DeviceKey(format!("{}/{}", c.0, d.key.0)),
                    None => d.key.clone(),
                };
                scope(
                    &inner.devices,
                    &inner.cables,
                    Some(path),
                    type_id,
                    desc,
                    out,
                );
            }
        }
    }
    let mut out = Vec::new();
    scope(&doc.devices, &doc.cables, None, type_id, desc, &mut out);
    out
}

/// Removes the cables [`cables_off_layout`] lists; returns how many went.
pub(crate) fn drop_cables_off_layout(
    doc: &mut RackDoc,
    type_id: &str,
    desc: &DeviceDescriptor,
) -> usize {
    let off = cables_off_layout(doc, type_id, desc);
    for (container, cable) in &off {
        let cables = match container {
            None => Some(&mut doc.cables),
            Some(path) => doc.inner_mut(path).map(|i| &mut i.cables),
        };
        if let Some(cables) = cables {
            cables.retain(|c| c != cable);
        }
    }
    off.len()
}

/// The channel layout name used in the project text.
pub(crate) fn channels_name(c: Option<Channels>) -> Option<&'static str> {
    match c {
        None => None,
        Some(Channels::Mono) => Some("mono"),
        Some(Channels::Stereo) => Some("stereo"),
    }
}

/// The kind name used in the project text.
pub(crate) fn kind_name(k: PluginKindHint) -> &'static str {
    match k {
        PluginKindHint::Instrument => "instrument",
        PluginKindHint::Effect => "effect",
        PluginKindHint::NoteEffect => "note_effect",
    }
}

/// The device at path key `key` with its plugin doc, or the error a command reports.
pub(crate) fn plugin_device<'d>(
    doc: &'d RackDoc,
    key: &DeviceKey,
) -> Result<(&'d RackDevice, &'d PluginDoc), ModelError> {
    let d = crate::rules::resolve(doc, key)?;
    let p = d.plugin.as_deref().ok_or_else(|| {
        ModelError::BadPlugin(format!("{key} ({}) is not a plugin device", d.type_id))
    })?;
    Ok((d, p))
}
