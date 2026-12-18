//! The device browser side panel: registered device types with search-as-you-type.

use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::plugin_data::{FailedFileInfo, PluginEntryInfo, PluginEntryStatus, badge_with_ara};
use crate::search_field::SearchField;
use crate::text_field::FieldColors;
use crate::theme::Theme;
use atomik_device_sdk::{
    DeviceDescriptor, DeviceKind, EffectKind, PluginClass, PluginKindHint, Registry,
};
use atomik_library::{FileKind, FileRow, ItemInfo};
use vello::kurbo::{Circle, Line, Point, Rect, RoundedRect};

/// Width of the browser panel in logical units.
pub const BROWSER_WIDTH: f64 = 220.0;
const SEARCH: Rect = Rect::new(12.0, 36.0, 208.0, 62.0);
const ROWS_Y: f64 = 74.0;
const ROW_H: f64 = 36.0;

/// Type ids of the note players (step sequencer, arpeggiator): the browser lists them together
/// at the end as the "Players" group. Mirrors `atomik_devices::PLAYER_TYPE_IDS` (the UI does not
/// depend on the devices crate; a test pins the two lists together).
pub const PLAYER_TYPE_IDS: [&str; 9] = [
    "atomik.arpeggiator",
    "atomik.chord-wheel",
    "atomik.cv-sequencer",
    "atomik.drum-generator",
    "atomik.key-chord",
    "atomik.note-delay",
    "atomik.note-filter",
    "atomik.note-repeater",
    "atomik.step-sequencer",
];

/// Type ids of the modulators (CV sources): the browser lists them together as the "Modulators"
/// group, after the other devices and before the players. Mirrors
/// `atomik_devices::MODULATOR_TYPE_IDS` (a test pins the two lists together).
pub const MODULATOR_TYPE_IDS: [&str; 1] = ["atomik.mod-source"];

/// Whether `type_id` is a modulator (see [`MODULATOR_TYPE_IDS`]).
pub fn is_modulator(type_id: &str) -> bool {
    MODULATOR_TYPE_IDS.contains(&type_id)
}

/// Type ids of the control-voltage utilities: devices that work on control signals, not on sound.
/// The browser lists them after the sound devices, next to the modulators, and labels them CV
/// (they used to sit between Crusher and Delay among the effects).
pub const CV_UTILITY_TYPE_IDS: [&str; 2] = ["atomik.cv-math", "atomik.cv-quantizer"];

/// Whether `type_id` is a control-voltage utility (see [`CV_UTILITY_TYPE_IDS`]).
pub fn is_cv_utility(type_id: &str) -> bool {
    CV_UTILITY_TYPE_IDS.contains(&type_id)
}

/// Type ids of the internal devices (created by the container expansion, never offered by the
/// browser or an add menu). Mirrors `atomik_devices::INTERNAL_TYPE_IDS` (a test pins the two).
pub const INTERNAL_TYPE_IDS: [&str; 1] = ["atomik.note-split"];

/// Whether `type_id` is internal (see [`INTERNAL_TYPE_IDS`]).
pub fn is_internal(type_id: &str) -> bool {
    INTERNAL_TYPE_IDS.contains(&type_id)
}

/// Type id of the container device (the "Containers" group of the browser).
pub const CONTAINER_TYPE: &str = atomik_model::CONTAINER_TYPE;

/// The hint the browser shows where no container can be added (the nesting limit).
pub const NESTING_HINT: &str = "Containers nest 3 levels deep at most";

/// Whether `type_id` is a note player (listed under "Players").
pub fn is_player(type_id: &str) -> bool {
    PLAYER_TYPE_IDS.contains(&type_id)
}

/// What the browser was opened to create: the list shows only that kind,
/// Enter creates the highlighted device and Esc cancels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateKind {
    /// An instrument (Create Instrument).
    Instrument,
    /// An effect or utility (Create Effect).
    Effect,
    /// A note player (Create Player): it is cabled into the stack of the selected device.
    Player,
}

impl CreateKind {
    /// The panel title in create mode.
    pub fn title(self) -> &'static str {
        match self {
            CreateKind::Instrument => "CREATE INSTRUMENT",
            CreateKind::Effect => "CREATE EFFECT",
            CreateKind::Player => "CREATE PLAYER",
        }
    }

    /// Whether a device type is offered for this kind.
    pub fn accepts(self, desc: &DeviceDescriptor) -> bool {
        match self {
            CreateKind::Instrument => desc.kind == DeviceKind::Instrument,
            CreateKind::Effect => matches!(desc.kind, DeviceKind::Effect | DeviceKind::Utility),
            CreateKind::Player => is_player(desc.type_id),
        }
    }

    /// Whether a plugin of this hint is offered for this kind.
    pub fn accepts_plugin(self, hint: PluginKindHint) -> bool {
        match self {
            CreateKind::Instrument => hint == PluginKindHint::Instrument,
            CreateKind::Effect => hint == PluginKindHint::Effect,
            CreateKind::Player => false,
        }
    }
}

/// The send entry of the effect create browser: with the Master Section
/// selected, a created effect goes to the first free send/return slot, which the entry names;
/// with all eight slots used it is greyed and the effect is only added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendEntry {
    /// The effect will be routed to this slot (0-based; shown as `slot + 1`).
    Slot(usize),
    /// All eight slots are in use: the entry is greyed.
    Full,
}

impl SendEntry {
    /// The entry text.
    pub fn text(self) -> String {
        match self {
            SendEntry::Slot(k) => format!("Routed to send/return {}", k + 1),
            SendEntry::Full => atomik_model::SEND_SLOTS_FULL.to_string(),
        }
    }
}

/// Browser state.
#[derive(Debug, Clone, Default)]
pub struct Browser {
    /// Create mode: only this kind is listed (`None`: the normal browser).
    pub create: Option<CreateKind>,
    /// In create mode, the browser stays open after a device was created (the Workflow
    /// setting "Create keeps the browser open").
    pub keep_open: bool,
    /// The browser was opened by a "+" handle: the row chosen is inserted at that place.
    pub insert: bool,
    /// Shown.
    pub visible: bool,
    /// The search field (text, caret, selection); [`Browser::query`] reads the text.
    pub search: SearchField,
    /// The search field has keyboard focus.
    pub focused: bool,
    /// Highlighted row.
    pub highlighted: usize,
    /// Row under the pointer.
    pub hover: Option<usize>,
    /// Scroll offset of the list.
    pub scroll: f64,
    /// List the console device types (`atomik.channel`, `atomik.master`) too. Off by default:
    /// console devices are created by the console, not from the browser.
    pub show_console: bool,
    /// How many containers deep the rack view is (0 at the top level). Inside a container the
    /// browser offers only the device types a container may hold: no console devices, and no
    /// container once [`atomik_model::MAX_CONTAINER_DEPTH`] is reached.
    pub scope_depth: usize,
    /// The installed plugins: the "Plugins" group lists the usable ones.
    pub plugins: Vec<PluginEntryInfo>,
    /// The plugin files that failed to scan, listed greyed at the end of the group.
    pub plugin_failed: Vec<FailedFileInfo>,
    /// The chips of the plugin tag cloud that are switched on (view state, never saved): a
    /// plugin is listed only when it matches every one of them.
    pub chips_on: Vec<ChipKey>,
    /// The type ids of the devices (built-in or plugin) the user hid from the palette.
    pub hidden: std::collections::BTreeSet<String>,
    /// Hidden devices are listed anyway.
    pub show_hidden: bool,
    /// The type ids of the built-in devices the user starred: they lead their group of the list.
    pub favourites: std::collections::BTreeSet<String>,
}

/// What a chip of the plugin tag cloud filters on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChipKey {
    /// The plugins of one category class (instrument, effect, note effect, analyser).
    Class(PluginClass),
    /// The effects of one kind (reverb, delay, ...).
    Effect(EffectKind),
    /// The plugins the user gave this tag (lower case: tags match whatever the case).
    Tag(String),
    /// Not a filter: switches every chip off.
    Clear,
}

/// One chip of the tag cloud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    /// What it filters on.
    pub key: ChipKey,
    /// The text on it.
    pub label: String,
    /// How many usable plugins match it (0 for the clear chip).
    pub count: usize,
    /// It is switched on.
    pub active: bool,
}

/// The most tag chips shown (the commonest first; a tag that is switched on is always shown).
pub const MAX_TAG_CHIPS: usize = 24;

const CHIP_H: f64 = 20.0;
const CHIP_GAP: f64 = 4.0;
const CHIP_PAD: f64 = 7.0;
const CHIP_TEXT: f32 = 8.5;
const CHIP_COUNT: f32 = 7.5;

/// One row of the browser list: the device types, then the plugin group.
#[derive(Debug, Clone, PartialEq)]
pub enum BrowserRow {
    /// A registered device type (selectable).
    Device(&'static DeviceDescriptor),
    /// A group heading (not selectable).
    Heading(String),
    /// An installed, usable plugin: an index into [`Browser::plugins`] (selectable).
    Plugin(usize),
    /// One line of the tag cloud's chips (see [`Browser::chips`], [`chip_lines`]; not
    /// selectable: a click toggles the chip under it).
    Chips(usize),
    /// A hint line (not selectable).
    Hint(String),
    /// A plugin or file that failed, greyed with its reason (not selectable).
    Failed {
        /// What failed.
        title: String,
        /// Why.
        reason: String,
    },
}

impl BrowserRow {
    /// Whether the row can be highlighted and added.
    pub fn selectable(&self) -> bool {
        matches!(self, Self::Device(_) | Self::Plugin(_))
    }
}

/// The heading of the plugin group.
pub const PLUGINS_HEADING: &str = "PLUGINS";

/// The heading of the starred plugins, the first group of the plugin section.
pub const FAVOURITES_HEADING: &str = "Favourites";

/// Case-insensitive match on the type id, the name or the kind.
fn matches(desc: &DeviceDescriptor, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty()
        || desc.type_id.to_lowercase().contains(&q)
        || desc.name.to_lowercase().contains(&q)
        || kind_label(desc).to_lowercase().contains(&q)
}

/// The group label of a row: the kind, `PLAYER` for the note players or `MODULATOR` for the CV
/// sources.
fn kind_label(desc: &DeviceDescriptor) -> &'static str {
    if is_modulator(desc.type_id) {
        return "MODULATOR";
    }
    if is_cv_utility(desc.type_id) {
        return "CV UTILITY";
    }
    if is_player(desc.type_id) {
        return "PLAYER";
    }
    if desc.type_id == CONTAINER_TYPE {
        return "CONTAINER";
    }
    match desc.kind {
        DeviceKind::Instrument => "INSTRUMENT",
        DeviceKind::Effect => "EFFECT",
        DeviceKind::Mixer => "MIXER",
        DeviceKind::Utility => "UTILITY",
        DeviceKind::Interface => "I/O",
        DeviceKind::Container => "CONTAINER",
    }
}

/// One family of the device types a menu lists: the heading and the (type id, name) of each type,
/// by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceGroup {
    /// The family: Instruments, Effects, Utilities, Modulators, Players or Containers.
    pub name: &'static str,
    /// The types of the family: type id and name.
    pub types: Vec<(&'static str, &'static str)>,
}

/// The device types the browser offers at the top of the rack (without the console) that
/// `accept` takes, grouped by family in the browser's order, each family by name; families with
/// no type are left out. The Create and Replace submenus list these.
pub fn device_groups(
    registry: &Registry,
    accept: impl Fn(&DeviceDescriptor) -> bool,
) -> Vec<DeviceGroup> {
    const FAMILIES: [&str; 6] = [
        "Instruments",
        "Effects",
        "Utilities",
        "Modulators",
        "Players",
        "Containers",
    ];
    let family = |d: &DeviceDescriptor| -> &'static str {
        if is_modulator(d.type_id) {
            "Modulators"
        } else if is_player(d.type_id) {
            "Players"
        } else if d.type_id == CONTAINER_TYPE {
            "Containers"
        } else {
            match d.kind {
                DeviceKind::Instrument => "Instruments",
                DeviceKind::Effect => "Effects",
                _ => "Utilities",
            }
        }
    };
    let rows = Browser::default().rows(registry);
    FAMILIES
        .into_iter()
        .filter_map(|name| {
            let mut types: Vec<(&'static str, &'static str)> = rows
                .iter()
                .filter(|d| family(d) == name && accept(d))
                .map(|d| (d.type_id, d.name))
                .collect();
            types.sort_by_key(|(_, n)| n.to_lowercase());
            (!types.is_empty()).then_some(DeviceGroup { name, types })
        })
        .collect()
}

/// The sort group of a row: devices, the modulators, the players, then the containers.
fn group_of(type_id: &str) -> u8 {
    if type_id == CONTAINER_TYPE {
        3
    } else if is_player(type_id) {
        2
    } else {
        u8::from(is_modulator(type_id) || is_cv_utility(type_id))
    }
}

/// Type id of the audio-track device (hidden from the browser).
pub const AUDIO_TRACK_TYPE: &str = "atomik.audio-track";

/// Whether a device type is offered for creation by hand: the filter of the device browser and
/// of the library's device rows. `show_console` is the console toggle and `scope_depth` how
/// deep inside containers the rack view is (0 at the top).
pub fn is_offered(desc: &DeviceDescriptor, show_console: bool, scope_depth: usize) -> bool {
    let console = desc.type_id == crate::console_layout::CHANNEL_TYPE
        || desc.type_id == crate::console_layout::MASTER_TYPE;
    // Console devices are never offered inside a container.
    (!console || (show_console && scope_depth == 0))
        // Audio tracks are created as tracks (AddAudioTrack), never dropped into the rack.
        && desc.type_id != AUDIO_TRACK_TYPE
        // Output buses are created by the console, never from the browser (even with the
        // console toggle on).
        && desc.type_id != crate::console_layout::BUS_TYPE
        // Internal devices are created by the container expansion, never by hand.
        && !is_internal(desc.type_id)
        // A container may not nest deeper than the limit.
        && (desc.type_id != CONTAINER_TYPE || scope_depth < atomik_model::MAX_CONTAINER_DEPTH)
}

/// The rows of the library's **Devices** section: every device the browser offers at the top
/// of the rack (without the console), in the browser's order, as virtual rows whose path is
/// [`atomik_library::device_uri`] (never a file) and whose category and detail are the kind
/// label (`INSTRUMENT`, `EFFECT`, `PLAYER`, ...).
pub fn device_rows(registry: &Registry) -> Vec<FileRow> {
    let browser = Browser::default();
    browser
        .rows(registry)
        .into_iter()
        .map(|d| FileRow {
            path: atomik_library::device_uri(d.type_id),
            name: d.name.to_string(),
            kind: FileKind::Device,
            size: 0,
            info: None,
            item: Some(ItemInfo {
                detail: kind_label(d).to_string(),
                category: kind_label(d).to_string(),
                ..Default::default()
            }),
            favorite: false,
            tags: Vec::new(),
            author: String::new(),
            categories: Vec::new(),
        })
        .collect()
}

/// The rows of the plugins in the library's **Devices** section: every usable plugin (not
/// disabled, quarantined, failed or unsupported) as a virtual row whose path is
/// [`atomik_library::device_uri`] of its type id (`clap.<id>`, `vst3.<id>`: the id a rescan
/// keeps), so hiding, favourites, tags and lists treat it like a built-in device. The
/// favourite and tags of a row are the plugin's own marks.
pub fn plugin_device_rows(plugins: &[PluginEntryInfo]) -> Vec<FileRow> {
    plugins
        .iter()
        .filter(|e| e.status == PluginEntryStatus::Ok)
        .map(|e| {
            let what = match e.kind {
                PluginKindHint::Instrument => "INSTRUMENT PLUGIN",
                PluginKindHint::Effect => "EFFECT PLUGIN",
                PluginKindHint::NoteEffect => "NOTE EFFECT PLUGIN",
            };
            FileRow {
                path: atomik_library::device_uri(&e.type_id()),
                name: e.title(),
                kind: FileKind::Device,
                size: 0,
                info: None,
                item: Some(ItemInfo {
                    detail: what.to_string(),
                    category: what.to_string(),
                    ..Default::default()
                }),
                favorite: e.marks.favourite,
                tags: e.marks.tags.clone(),
                author: String::new(),
                categories: Vec::new(),
            }
        })
        .collect()
}

/// Whether a plugin has what a chip filters on.
fn chip_matches(key: &ChipKey, e: &PluginEntryInfo) -> bool {
    match key {
        ChipKey::Class(c) => e.category.class == *c,
        ChipKey::Effect(k) => e.category.effect == Some(*k),
        ChipKey::Tag(t) => e.marks.tags.iter().any(|x| x.trim().to_lowercase() == *t),
        ChipKey::Clear => true,
    }
}

/// The width of a chip.
fn chip_width(chip: &Chip) -> f64 {
    let count = if chip.count > 0 {
        crate::paint::estimate_width(&chip.count.to_string(), CHIP_COUNT) + 4.0
    } else {
        0.0
    };
    (crate::paint::estimate_width(&chip.label, CHIP_TEXT) + count + 2.0 * CHIP_PAD)
        .min(BROWSER_WIDTH - 28.0)
}

/// The chips of the tag cloud wrapped into lines: per line the chip index and its left and
/// right edge in view coordinates (each line is one list row, see [`BrowserRow::Chips`]).
pub fn chip_lines(chips: &[Chip]) -> Vec<Vec<(usize, f64, f64)>> {
    let (left, right) = (14.0, BROWSER_WIDTH - 14.0);
    let mut lines: Vec<Vec<(usize, f64, f64)>> = Vec::new();
    let mut x = left;
    for (i, chip) in chips.iter().enumerate() {
        let w = chip_width(chip);
        if lines.is_empty() || x + w > right {
            lines.push(Vec::new());
            x = left;
        }
        if let Some(line) = lines.last_mut() {
            line.push((i, x, x + w));
        }
        x += w + CHIP_GAP;
    }
    lines
}

impl Browser {
    /// Whether the device `id` is offered: not hidden from the palette, or hidden ones are shown.
    pub fn palette_offered(&self, id: &str) -> bool {
        self.show_hidden || !self.hidden.contains(id)
    }

    /// Matching descriptors in registry (type id) order, the players next as their
    /// own group, the containers last. Inside a container (see
    /// [`Self::scope_depth`]) the list is filtered to the types it may hold.
    pub fn rows(&self, registry: &Registry) -> Vec<&'static DeviceDescriptor> {
        let mut rows: Vec<&'static DeviceDescriptor> = registry
            .type_ids()
            .filter_map(|id| registry.get(id).map(|f| f.descriptor))
            .filter(|d| is_offered(d, self.show_console, self.scope_depth))
            .filter(|d| self.palette_offered(d.type_id))
            .filter(|d| self.create.is_none_or(|k| k.accepts(d)))
            .filter(|d| matches(d, self.query()))
            .filter(|_| self.chips_on.is_empty() || self.active_chips().is_empty())
            .collect();
        rows.sort_by_key(|d| (group_of(d.type_id), !self.favourites.contains(d.type_id)));
        rows
    }

    /// Every row of the list: the device rows of [`Self::rows`], then (when plugins are known) the
    /// **Plugins** group: a heading, the usable plugins by Instruments, Effects and Note effects
    /// (entries `name (vendor)`, filtered on name, vendor and format), a hint counting the unsupported
    /// plugins that are hidden, and the failed ones greyed with their reason. Disabled plugins
    /// are hidden.
    pub fn list(&self, registry: &Registry) -> Vec<BrowserRow> {
        let mut out: Vec<BrowserRow> = self
            .rows(registry)
            .into_iter()
            .map(BrowserRow::Device)
            .collect();
        let q = self.query().trim().to_lowercase();
        let chips = self.chips();
        let active = self.active_chips();
        let shown: Vec<(usize, &PluginEntryInfo)> = self
            .plugins
            .iter()
            .enumerate()
            .filter(|(_, e)| e.matches(&q))
            .filter(|(_, e)| self.palette_offered(&e.type_id()))
            .filter(|(_, e)| active.iter().all(|k| chip_matches(k, e)))
            .collect();
        let failed_entries: Vec<&PluginEntryInfo> = shown
            .iter()
            .filter(|(_, e)| matches!(e.status, PluginEntryStatus::Failed(_)))
            .map(|(_, e)| *e)
            .collect();
        let failed_files: Vec<&FailedFileInfo> = self
            .plugin_failed
            .iter()
            .filter(|f| q.is_empty() || f.path.to_lowercase().contains(&q))
            .collect();
        let unsupported = shown
            .iter()
            .filter(|(_, e)| matches!(e.status, PluginEntryStatus::Unsupported(_)))
            .count();
        // Create mode lists only what can be created: no hint, no failed entries.
        let create = self.create.is_some();
        let unsupported = if create { 0 } else { unsupported };
        let failed_entries: Vec<&PluginEntryInfo> =
            if create { Vec::new() } else { failed_entries };
        let failed_files: Vec<&FailedFileInfo> = if create { Vec::new() } else { failed_files };
        let usable = |kind: PluginKindHint, analysers: bool| {
            shown
                .iter()
                .filter(|(_, e)| {
                    e.status == PluginEntryStatus::Ok
                        && e.kind == kind
                        && (e.category.class == PluginClass::Analyser) == analysers
                })
                .map(|(i, _)| *i)
                .collect::<Vec<usize>>()
        };
        let offered = |hint: PluginKindHint| self.create.is_none_or(|k| k.accepts_plugin(hint));
        let mut groups = [
            ("Instruments", usable(PluginKindHint::Instrument, false)),
            ("Effects", usable(PluginKindHint::Effect, false)),
            ("Analysers", usable(PluginKindHint::Effect, true)),
            ("Note effects", usable(PluginKindHint::NoteEffect, false)),
        ]
        .map(|(name, idx)| {
            let hint = match name {
                "Instruments" => PluginKindHint::Instrument,
                "Effects" | "Analysers" => PluginKindHint::Effect,
                _ => PluginKindHint::NoteEffect,
            };
            (name, if offered(hint) { idx } else { Vec::new() })
        });
        // The starred plugins come first, in a group of their own and at the top of their kind.
        let starred = |i: &usize| self.plugins[*i].marks.favourite;
        let favourites: Vec<usize> = groups
            .iter()
            .flat_map(|(_, v)| v.iter().copied())
            .filter(starred)
            .collect();
        for (_, idx) in &mut groups {
            idx.sort_by_key(|i| !starred(i));
        }
        let any = groups.iter().any(|(_, v)| !v.is_empty())
            || !active.is_empty()
            || unsupported > 0
            || !failed_entries.is_empty()
            || !failed_files.is_empty();
        if !any {
            return out;
        }
        out.push(BrowserRow::Heading(PLUGINS_HEADING.into()));
        if !chips.is_empty() {
            out.extend((0..chip_lines(&chips).len()).map(BrowserRow::Chips));
        }
        if !active.is_empty() && groups.iter().all(|(_, v)| v.is_empty()) {
            out.push(BrowserRow::Hint("No plugin has all of these".into()));
        }
        if !favourites.is_empty() {
            out.push(BrowserRow::Heading(FAVOURITES_HEADING.into()));
            out.extend(favourites.into_iter().map(BrowserRow::Plugin));
        }
        for (name, idx) in groups {
            if idx.is_empty() {
                continue;
            }
            out.push(BrowserRow::Heading(name.into()));
            out.extend(idx.into_iter().map(BrowserRow::Plugin));
        }
        if unsupported > 0 {
            out.push(BrowserRow::Hint(format!(
                "{unsupported} unsupported plugin{} hidden",
                if unsupported == 1 { "" } else { "s" }
            )));
        }
        if !failed_entries.is_empty() || !failed_files.is_empty() {
            out.push(BrowserRow::Heading("Failed".into()));
            for e in failed_entries {
                out.push(BrowserRow::Failed {
                    title: e.title(),
                    reason: e.status.reason().unwrap_or_default().to_string(),
                });
            }
            for f in failed_files {
                out.push(BrowserRow::Failed {
                    title: f
                        .path
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or(&f.path)
                        .to_string(),
                    reason: f.reason.clone(),
                });
            }
        }
        out
    }

    /// The plugins the tag cloud counts: the usable ones that the create mode offers.
    fn cloud_pool(&self) -> impl Iterator<Item = &PluginEntryInfo> {
        self.plugins.iter().filter(|e| {
            e.status == PluginEntryStatus::Ok
                && self.create.is_none_or(|k| k.accepts_plugin(e.kind))
        })
    }

    /// The chips of the tag cloud: the category classes and the effect kinds that tell the
    /// usable plugins apart (a group of one value is left out), then the user's tags, the
    /// commonest first, and a clear chip while one is on. Empty when there is nothing to
    /// filter on.
    pub fn chips(&self) -> Vec<Chip> {
        let mut classes: std::collections::BTreeMap<PluginClass, usize> = Default::default();
        let mut kinds: std::collections::BTreeMap<EffectKind, usize> = Default::default();
        let mut tags: std::collections::BTreeMap<String, (String, usize)> = Default::default();
        for e in self.cloud_pool() {
            if e.category.class != PluginClass::Unknown {
                *classes.entry(e.category.class).or_default() += 1;
            }
            if let Some(k) = e.category.effect {
                *kinds.entry(k).or_default() += 1;
            }
            let mut seen: Vec<String> = Vec::new();
            for t in &e.marks.tags {
                let key = t.trim().to_lowercase();
                if key.is_empty() || seen.contains(&key) {
                    continue;
                }
                seen.push(key.clone());
                tags.entry(key)
                    .or_insert_with(|| (t.trim().to_owned(), 0))
                    .1 += 1;
            }
        }
        let on = |k: &ChipKey| self.chips_on.contains(k);
        let mut out: Vec<Chip> = Vec::new();
        if classes.len() >= 2 {
            out.extend(classes.into_iter().map(|(c, count)| {
                let key = ChipKey::Class(c);
                Chip {
                    active: on(&key),
                    key,
                    label: c.label().to_owned(),
                    count,
                }
            }));
        }
        if kinds.len() >= 2 {
            out.extend(kinds.into_iter().map(|(k, count)| {
                let key = ChipKey::Effect(k);
                Chip {
                    active: on(&key),
                    key,
                    label: k.label().to_owned(),
                    count,
                }
            }));
        }
        let mut tags: Vec<(String, String, usize)> =
            tags.into_iter().map(|(k, (l, n))| (k, l, n)).collect();
        tags.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        let mut shown = 0;
        out.extend(tags.into_iter().filter_map(|(key, label, count)| {
            let key = ChipKey::Tag(key);
            let active = on(&key);
            if !active && shown >= MAX_TAG_CHIPS {
                return None;
            }
            shown += 1;
            Some(Chip {
                key,
                label,
                count,
                active,
            })
        }));
        if out.iter().any(|c| c.active) {
            out.push(Chip {
                key: ChipKey::Clear,
                label: "CLEAR".to_owned(),
                count: 0,
                active: false,
            });
        }
        out
    }

    /// The switched-on chips that exist in the current tag cloud (a chip whose tag was removed
    /// in the meantime filters nothing).
    fn active_chips(&self) -> Vec<ChipKey> {
        if self.chips_on.is_empty() {
            return Vec::new();
        }
        self.chips()
            .into_iter()
            .filter(|c| c.active)
            .map(|c| c.key)
            .collect()
    }

    /// Switches a chip on or off; the clear chip switches every one off. The list starts over
    /// (see [`Self::query_changed`]).
    pub fn toggle_chip(&mut self, key: &ChipKey, registry: &Registry) {
        if *key == ChipKey::Clear {
            self.chips_on.clear();
        } else if let Some(i) = self.chips_on.iter().position(|k| k == key) {
            self.chips_on.remove(i);
        } else {
            self.chips_on.push(key.clone());
        }
        self.query_changed(registry);
    }

    /// The chip under `p` in list row `row`, which shows chip line `line`.
    pub fn chip_at(&self, row: usize, line: usize, p: Point) -> Option<ChipKey> {
        let chips = self.chips();
        let r = self.row_rect(row);
        let lines = chip_lines(&chips);
        lines.get(line)?.iter().find_map(|&(i, x0, x1)| {
            Rect::new(
                x0,
                r.center().y - CHIP_H / 2.0,
                x1,
                r.center().y + CHIP_H / 2.0,
            )
            .contains(p)
            .then(|| chips[i].key.clone())
        })
    }

    /// After an edit of the search text: the list starts over, so the highlight goes to the
    /// first match and the scroll to the top (a scroll kept from the full list would leave
    /// the few matches above the panel).
    pub fn query_changed(&mut self, registry: &Registry) {
        self.scroll = 0.0;
        self.highlighted = Self::first_selectable(&self.list(registry));
    }

    /// The first row that can be highlighted (0 when there is none).
    pub fn first_selectable(rows: &[BrowserRow]) -> usize {
        rows.iter().position(BrowserRow::selectable).unwrap_or(0)
    }

    /// The next selectable row after `from` (moving down), else `from`.
    pub fn next_selectable(rows: &[BrowserRow], from: usize) -> usize {
        (from + 1..rows.len())
            .find(|&i| rows[i].selectable())
            .unwrap_or(from)
    }

    /// The previous selectable row before `from` (moving up), else `from`.
    pub fn prev_selectable(rows: &[BrowserRow], from: usize) -> usize {
        (0..from)
            .rev()
            .find(|&i| rows[i].selectable())
            .unwrap_or(from)
    }

    /// True when the rack view is as deep as containers nest: no container can be added here.
    pub fn at_nesting_limit(&self) -> bool {
        self.scope_depth >= atomik_model::MAX_CONTAINER_DEPTH
    }

    /// The hint to show instead of the container rows at the nesting limit.
    pub fn hint(&self) -> Option<&'static str> {
        self.at_nesting_limit().then_some(NESTING_HINT)
    }

    /// Row rectangle (logical view coordinates).
    pub fn row_rect(&self, i: usize) -> Rect {
        let y = ROWS_Y + i as f64 * ROW_H - self.scroll;
        Rect::new(8.0, y, BROWSER_WIDTH - 8.0, y + ROW_H - 4.0)
    }

    /// The row under `p`.
    pub fn row_at(&self, p: Point, rows: usize) -> Option<usize> {
        (0..rows).find(|&i| self.row_rect(i).contains(p))
    }

    /// The search text.
    pub fn query(&self) -> &str {
        self.search.text()
    }

    /// Replaces the search text (the caret goes to the end). The list is not refreshed: call
    /// [`Browser::query_changed`] after.
    pub fn set_query(&mut self, text: &str) {
        self.search.set_text(text);
    }

    /// Empties the search text.
    pub fn clear_query(&mut self) {
        self.search.clear();
    }

    /// A press in the search field places the caret there.
    pub fn search_press(&mut self, p: Point, clicks: u8, extend: bool) {
        self.search.press(p, clicks, extend);
    }

    /// True when `p` is in the search field.
    pub fn in_search(p: Point) -> bool {
        SEARCH.contains(p)
    }

    /// Paints the panel at the left of a view of height `height`.
    pub fn paint(
        &self,
        c: &mut dyn Canvas,
        theme: &Theme,
        registry: &Registry,
        height: f64,
        send: Option<SendEntry>,
    ) {
        c.fill_with(Rect::new(0.0, 0.0, BROWSER_WIDTH, height), theme.browser_bg);
        c.stroke_with(
            Line::new(
                pt(BROWSER_WIDTH - 0.5, 0.0),
                pt(BROWSER_WIDTH - 0.5, height),
            ),
            1.0,
            theme.bevel_dark,
        );
        c.text(
            &TextRun::new(
                if self.insert {
                    "INSERT DEVICE"
                } else {
                    self.create.map_or("DEVICES", CreateKind::title)
                },
                pt(14.0, 24.0),
                9.0,
                theme.text_muted,
            )
            .weight(700)
            .spacing(1.4),
        );
        let field = RoundedRect::from_rect(SEARCH, 5.0);
        c.fill_with(field, theme.lcd);
        let border = if self.focused {
            theme.focus
        } else {
            theme.section_line
        };
        c.stroke_with(field, 1.0, border);
        if self.search.is_empty() {
            c.text(&TextRun::new(
                "Search",
                pt(SEARCH.x0 + 9.0, SEARCH.y0 + 17.0),
                11.0,
                theme.text_muted,
            ));
        }
        if !self.search.is_empty() || self.focused {
            let colors = FieldColors {
                text: theme.text,
                caret: theme.text,
                selection: theme.focus.with_alpha(0.35),
            };
            self.search
                .paint(c, SEARCH, 11.0, 18.0, colors, self.focused);
        }
        if let Some(hint) = self.hint() {
            c.text(&TextRun::new(hint, pt(14.0, 70.0), 8.0, theme.text_muted));
        }
        if let Some(entry) = send {
            // Greyed when every slot is used; otherwise in the normal text colour.
            let (dot, color) = match entry {
                SendEntry::Slot(_) => (theme.cable_audio, theme.text),
                SendEntry::Full => (
                    theme.text_muted.with_alpha(0.5),
                    theme.text_muted.with_alpha(0.7),
                ),
            };
            c.fill_with(Circle::new(pt(17.0, 67.5), 2.5), dot);
            c.text(&TextRun::new(
                crate::paint::fit_label(&entry.text(), BROWSER_WIDTH - 36.0, 8.0),
                pt(24.0, 70.0),
                8.0,
                color,
            ));
        }
        c.push_clip(&Rect::new(0.0, ROWS_Y - 2.0, BROWSER_WIDTH, height).into());
        let mut chips: Option<Vec<Chip>> = None;
        for (i, row) in self.list(registry).iter().enumerate() {
            let r = self.row_rect(i);
            if row.selectable() && (self.hover == Some(i) || self.highlighted == i) {
                c.fill_with(RoundedRect::from_rect(r, 5.0), theme.browser_row);
            }
            match row {
                BrowserRow::Device(d) => {
                    c.fill_with(
                        Circle::new(pt(r.x0 + 13.0, r.center().y), 5.0),
                        theme.accent_for_type(d.type_id),
                    );
                    c.text(
                        &TextRun::new(d.name, pt(r.x0 + 26.0, r.y0 + 11.0), 11.0, theme.text)
                            .weight(600),
                    );
                    // What the device does, in up to two lines that break between words; nothing
                    // for a device without one (never the type id: that is for developers).
                    if let Some(line) = crate::device_blurb::blurb(d.type_id) {
                        for (n, text) in crate::paint::wrap_words(line, r.width() - 34.0, 8.0, 2)
                            .into_iter()
                            .enumerate()
                        {
                            c.text(&TextRun::new(
                                text,
                                pt(r.x0 + 26.0, r.y0 + 20.5 + 9.0 * n as f64),
                                8.0,
                                theme.text_muted,
                            ));
                        }
                    }
                    c.text(
                        &TextRun::new(
                            kind_label(d),
                            pt(r.x1 - 8.0, r.y0 + 11.0),
                            7.0,
                            theme.text_muted,
                        )
                        .align(Align::End)
                        .spacing(0.8),
                    );
                }
                BrowserRow::Plugin(n) => {
                    let Some(e) = self.plugins.get(*n) else {
                        continue;
                    };
                    let accent = theme.accent_for_type(&e.type_id());
                    c.fill_with(Circle::new(pt(r.x0 + 13.0, r.center().y), 5.0), accent);
                    c.text(
                        &TextRun::new(
                            crate::paint::fit_label_raw(&e.title(), r.width() - 34.0, 11.0),
                            pt(r.x0 + 26.0, r.y0 + 14.0),
                            11.0,
                            theme.text,
                        )
                        .weight(600),
                    );
                    c.text(&TextRun::new(
                        crate::paint::fit_label(&e.plugin.id, r.width() - 70.0, 8.0),
                        pt(r.x0 + 26.0, r.y0 + 26.0),
                        8.0,
                        theme.text_muted,
                    ));
                    c.text(
                        &TextRun::new(
                            badge_with_ara(e.plugin.format, e.ara),
                            pt(r.x1 - 8.0, r.y0 + 26.0),
                            7.0,
                            accent,
                        )
                        .align(Align::End)
                        .weight(700)
                        .spacing(0.8),
                    );
                }
                BrowserRow::Chips(line) => {
                    let chips = chips.get_or_insert_with(|| self.chips());
                    for &(i, x0, x1) in chip_lines(chips).get(*line).into_iter().flatten() {
                        paint_chip(
                            c,
                            theme,
                            &chips[i],
                            Rect::new(
                                x0,
                                r.center().y - CHIP_H / 2.0,
                                x1,
                                r.center().y + CHIP_H / 2.0,
                            ),
                        );
                    }
                }
                BrowserRow::Heading(h) => {
                    c.text(
                        &TextRun::new(
                            h.clone(),
                            pt(r.x0 + 6.0, r.y0 + 20.0),
                            8.0,
                            theme.text_muted,
                        )
                        .weight(700)
                        .spacing(1.2),
                    );
                }
                BrowserRow::Hint(h) => {
                    c.text(&TextRun::new(
                        crate::paint::fit_label(h, r.width() - 12.0, 8.5),
                        pt(r.x0 + 6.0, r.y0 + 18.0),
                        8.5,
                        theme.text_muted,
                    ));
                }
                BrowserRow::Failed { title, reason } => {
                    let dim = theme.text_muted.with_alpha(0.7);
                    c.text(&TextRun::new(
                        crate::paint::fit_label_raw(title, r.width() - 14.0, 10.0),
                        pt(r.x0 + 6.0, r.y0 + 14.0),
                        10.0,
                        dim,
                    ));
                    c.text(&TextRun::new(
                        crate::paint::fit_label(reason, r.width() - 14.0, 8.0),
                        pt(r.x0 + 6.0, r.y0 + 26.0),
                        8.0,
                        dim,
                    ));
                }
            }
        }
        c.pop_clip();
    }
}

/// Paints one chip of the tag cloud: a plate with the label and the count, lit while on.
fn paint_chip(c: &mut dyn Canvas, theme: &Theme, chip: &Chip, r: Rect) {
    let plate = RoundedRect::from_rect(r, r.height() / 2.0);
    if chip.active {
        c.fill_with(plate, theme.focus.with_alpha(0.35));
        c.stroke_with(plate, 1.0, theme.focus);
    } else {
        c.fill_with(plate, theme.lcd);
        c.stroke_with(plate, 1.0, theme.section_line);
    }
    let text = if chip.active || chip.key == ChipKey::Clear {
        theme.text
    } else {
        theme.text_muted
    };
    let count = if chip.count > 0 {
        crate::paint::estimate_width(&chip.count.to_string(), CHIP_COUNT) + 4.0
    } else {
        0.0
    };
    c.text(
        &TextRun::new(
            crate::paint::fit_label(&chip.label, r.width() - 2.0 * CHIP_PAD - count, CHIP_TEXT),
            pt(r.x0 + CHIP_PAD, r.center().y + f64::from(CHIP_TEXT) * 0.36),
            CHIP_TEXT,
            text,
        )
        .weight(600),
    );
    if chip.count > 0 {
        c.text(
            &TextRun::new(
                chip.count.to_string(),
                pt(r.x1 - CHIP_PAD, r.center().y + f64::from(CHIP_COUNT) * 0.36),
                CHIP_COUNT,
                theme.text_muted,
            )
            .align(Align::End),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> Registry {
        let mut r = Registry::new();
        atomik_devices::register_all(&mut r).expect("register");
        r
    }

    #[test]
    fn the_player_list_matches_the_devices_crate() {
        assert_eq!(PLAYER_TYPE_IDS, atomik_devices::PLAYER_TYPE_IDS);
        assert_eq!(INTERNAL_TYPE_IDS, atomik_devices::INTERNAL_TYPE_IDS);
        assert_eq!(MODULATOR_TYPE_IDS, atomik_devices::MODULATOR_TYPE_IDS);
        assert!(is_modulator("atomik.mod-source") && !is_modulator("atomik.modulation"));
        assert!(is_player("atomik.arpeggiator") && !is_player("atomik.poly-synth"));
    }

    #[test]
    fn players_are_listed_last_and_found_by_the_player_label() {
        let reg = registry();
        let mut browser = Browser::default();
        let ids = |b: &Browser| -> Vec<&str> { b.rows(&reg).iter().map(|d| d.type_id).collect() };
        let everything = ids(&browser);
        assert_eq!(everything.last(), Some(&CONTAINER_TYPE), "containers last");
        let all: Vec<&str> = everything
            .into_iter()
            .filter(|t| *t != CONTAINER_TYPE)
            .collect();
        let first = all.iter().position(|t| is_player(t)).expect("players");
        assert!(all[first..].iter().all(|t| is_player(t)), "{all:?}");
        assert_eq!(all.len() - first, PLAYER_TYPE_IDS.len());
        // Within each group the registry order is kept.
        assert!(all[first..].windows(2).all(|w| w[0] < w[1]));
        let before: Vec<&str> = all[..first]
            .iter()
            .copied()
            .filter(|t| !is_modulator(t) && !is_cv_utility(t))
            .collect();
        assert!(before.windows(2).all(|w| w[0] < w[1]));
        browser.set_query("player");
        assert_eq!(ids(&browser), PLAYER_TYPE_IDS.to_vec());
    }

    #[test]
    fn modulators_are_a_group_after_the_devices_and_before_the_players() {
        let reg = registry();
        let mut browser = Browser::default();
        let ids = |b: &Browser| -> Vec<&str> { b.rows(&reg).iter().map(|d| d.type_id).collect() };
        let all = ids(&browser);
        let m = all
            .iter()
            .position(|t| is_modulator(t))
            .expect("modulators");
        let p = all.iter().position(|t| is_player(t)).expect("players");
        assert!(all[..m].iter().all(|t| !is_modulator(t) && !is_player(t)));
        assert!(m < p, "modulators come before the players: {all:?}");
        assert_eq!(p - m, MODULATOR_TYPE_IDS.len());
        browser.set_query("modulator");
        assert_eq!(ids(&browser), MODULATOR_TYPE_IDS.to_vec());
        // The Create Effect browser lists them too (they are utilities), and the instrument
        // browser does not.
        browser.clear_query();
        browser.create = Some(CreateKind::Effect);
        assert!(ids(&browser).contains(&"atomik.mod-source"));
        browser.create = Some(CreateKind::Instrument);
        assert!(!ids(&browser).contains(&"atomik.mod-source"));
        assert_eq!(
            kind_label(reg.get("atomik.mod-source").unwrap().descriptor),
            "MODULATOR"
        );
        assert_eq!(
            kind_label(reg.get("atomik.modulation").unwrap().descriptor),
            "EFFECT"
        );
    }

    #[test]
    fn containers_are_a_group_and_the_internal_split_stays_hidden() {
        let reg = registry();
        let mut browser = Browser::default();
        let ids = |b: &Browser| -> Vec<&str> { b.rows(&reg).iter().map(|d| d.type_id).collect() };
        assert!(ids(&browser).contains(&CONTAINER_TYPE));
        assert!(!ids(&browser).contains(&"atomik.note-split"));
        browser.set_query("container");
        assert_eq!(ids(&browser), [CONTAINER_TYPE]);
        browser.set_query("atomik.note-split");
        assert!(ids(&browser).is_empty());
    }

    #[test]
    fn a_scope_offers_the_allowed_types_and_containers_while_the_depth_allows() {
        let reg = registry();
        let mut browser = Browser {
            show_console: true,
            ..Browser::default()
        };
        let ids = |b: &Browser| -> Vec<&str> { b.rows(&reg).iter().map(|d| d.type_id).collect() };
        assert!(ids(&browser).contains(&"atomik.channel"));
        for depth in 1..atomik_model::MAX_CONTAINER_DEPTH {
            browser.scope_depth = depth;
            let all = ids(&browser);
            assert!(all.contains(&CONTAINER_TYPE), "depth {depth}");
            assert!(!all.contains(&"atomik.channel") && !all.contains(&"atomik.master"));
            assert!(!all.contains(&AUDIO_TRACK_TYPE));
            assert_eq!(browser.hint(), None);
        }
        browser.scope_depth = atomik_model::MAX_CONTAINER_DEPTH;
        assert!(!ids(&browser).contains(&CONTAINER_TYPE));
        assert_eq!(browser.hint(), Some(NESTING_HINT));
        assert!(ids(&browser).contains(&"atomik.poly-synth"));
    }

    #[test]
    fn device_rows_are_the_browsers_top_level_devices_as_virtual_rows() {
        let reg = registry();
        let rows = device_rows(&reg);
        let browser = Browser::default();
        let expect: Vec<&DeviceDescriptor> = browser.rows(&reg);
        assert!(!rows.is_empty());
        assert_eq!(rows.len(), expect.len());
        for (row, d) in rows.iter().zip(expect) {
            assert_eq!(atomik_library::device_type_of(&row.path), Some(d.type_id));
            assert_eq!(row.name, d.name);
            assert_eq!(row.kind, FileKind::Device);
            assert_eq!((row.size, row.info, row.favorite), (0, None, false));
            let item = row.item.as_ref().expect("devices carry their info");
            assert_eq!(item.category, kind_label(d));
            assert_eq!(item.detail, item.category);
        }
    }

    #[test]
    fn device_rows_leave_out_what_the_browser_hides_and_keep_containers_and_players() {
        let reg = registry();
        let ids: Vec<String> = device_rows(&reg)
            .iter()
            .filter_map(|r| atomik_library::device_type_of(&r.path).map(str::to_string))
            .collect();
        for hidden in [
            AUDIO_TRACK_TYPE,
            "atomik.bus",
            "atomik.channel",
            "atomik.master",
            "atomik.note-split",
        ] {
            assert!(!ids.iter().any(|i| i == hidden), "{hidden}");
        }
        for shown in [CONTAINER_TYPE, "atomik.arpeggiator", "atomik.mod-source"] {
            assert!(ids.iter().any(|i| i == shown), "{shown}");
        }
        let kinds: Vec<String> = device_rows(&reg)
            .into_iter()
            .filter_map(|r| r.item.map(|i| i.category))
            .collect();
        assert!(kinds.iter().any(|k| k == "PLAYER") && kinds.iter().any(|k| k == "CONTAINER"));
    }

    #[test]
    fn is_offered_applies_the_browsers_filters_to_one_descriptor() {
        let reg = registry();
        let d = |id: &str| reg.get(id).unwrap().descriptor;
        assert!(is_offered(d("atomik.poly-synth"), false, 0));
        assert!(!is_offered(d("atomik.channel"), false, 0));
        assert!(is_offered(d("atomik.channel"), true, 0));
        assert!(!is_offered(d("atomik.channel"), true, 1));
        assert!(!is_offered(d(AUDIO_TRACK_TYPE), true, 0));
        assert!(is_offered(d(CONTAINER_TYPE), false, 0));
        assert!(!is_offered(
            d(CONTAINER_TYPE),
            false,
            atomik_model::MAX_CONTAINER_DEPTH
        ));
    }

    #[test]
    fn the_audio_track_device_is_hidden_from_the_browser() {
        let reg = registry();
        assert!(
            reg.get(AUDIO_TRACK_TYPE).is_some(),
            "the type is registered, so hiding it is a choice"
        );
        let mut browser = Browser::default();
        let listed =
            |b: &Browser| -> Vec<&str> { b.rows(&reg).iter().map(|d| d.type_id).collect() };
        assert!(!listed(&browser).contains(&AUDIO_TRACK_TYPE));
        // Neither a search for it nor the console toggle shows it.
        browser.set_query("audio");
        assert!(!listed(&browser).contains(&AUDIO_TRACK_TYPE));
        browser.set_query("atomik.audio-track");
        assert!(listed(&browser).is_empty());
        browser.clear_query();
        browser.show_console = true;
        assert!(!listed(&browser).contains(&AUDIO_TRACK_TYPE));
        assert!(!listed(&browser).is_empty());
    }

    #[test]
    fn the_output_bus_device_is_hidden_from_the_browser() {
        let reg = registry();
        assert!(
            reg.get("atomik.bus").is_some(),
            "registered, hidden by choice"
        );
        let mut browser = Browser::default();
        let listed =
            |b: &Browser| -> Vec<&str> { b.rows(&reg).iter().map(|d| d.type_id).collect() };
        assert!(!listed(&browser).contains(&"atomik.bus"));
        browser.show_console = true;
        assert!(listed(&browser).contains(&"atomik.channel"));
        assert!(!listed(&browser).contains(&"atomik.bus"));
        browser.set_query("bus");
        assert!(!listed(&browser).contains(&"atomik.bus"));
    }

    fn plugin(name: &str, vendor: &str, kind: PluginKindHint) -> PluginEntryInfo {
        use atomik_device_sdk::{PluginFormat, PluginLayout, PluginRef};
        PluginEntryInfo {
            plugin: PluginRef {
                format: PluginFormat::Vst3,
                id: name.to_lowercase().replace(' ', "-"),
            },
            name: name.into(),
            vendor: vendor.into(),
            version: "1".into(),
            kind,
            category: atomik_device_sdk::PluginCategory::from_kind(kind),
            status: PluginEntryStatus::Ok,
            path: None,
            layout: std::sync::Arc::new(PluginLayout {
                name: name.into(),
                vendor: vendor.into(),
                version: "1".into(),
                kind_hint: kind,
                main_in: None,
                main_out: None,
                sidechain: false,
                notes_in: false,
                notes_out: false,
                aux_out: 0,
                params: Vec::new(),
            }),
            marks: crate::plugin_data::PluginMarks::default(),
            ara: false,
        }
    }

    fn marked(mut e: PluginEntryInfo, favourite: bool, tags: &[&str]) -> PluginEntryInfo {
        e.marks.favourite = favourite;
        e.marks.tags = tags.iter().map(|t| (*t).to_owned()).collect();
        e
    }

    /// The plugin section as text: headings and plugin names, in order.
    fn section(b: &Browser, reg: &Registry) -> Vec<String> {
        b.list(reg)
            .into_iter()
            .skip_while(|r| !matches!(r, BrowserRow::Heading(h) if h == PLUGINS_HEADING))
            .filter_map(|r| match r {
                BrowserRow::Heading(h) => Some(format!("# {h}")),
                BrowserRow::Plugin(i) => Some(b.plugins[i].name.clone()),
                _ => None,
            })
            .collect()
    }

    fn starred_browser() -> Browser {
        Browser {
            plugins: vec![
                plugin("Example Bell", "Example Vendor", PluginKindHint::Instrument),
                marked(
                    plugin("Example Pad", "Example Vendor", PluginKindHint::Instrument),
                    true,
                    &["pads", "Warm"],
                ),
                plugin("Example Echo", "Example Vendor", PluginKindHint::Effect),
                marked(
                    plugin("Example Verb", "Example Vendor", PluginKindHint::Effect),
                    true,
                    &["warm"],
                ),
            ],
            ..Browser::default()
        }
    }

    #[test]
    fn every_device_the_browser_offers_has_a_line_and_the_rows_show_it_not_the_type_id() {
        let reg = registry();
        for d in Browser::default().rows(&reg) {
            assert!(
                crate::device_blurb::blurb(d.type_id).is_some(),
                "{} has no one-line description",
                d.type_id
            );
        }
        let mut canvas = crate::DisplayList::default();
        let browser = Browser::default();
        browser.paint(&mut canvas, &Theme::default(), &reg, 600.0, None);
        let texts = canvas.texts();
        assert!(
            !texts.iter().any(|t| t.starts_with("atomik.")),
            "a type id is drawn: {texts:?}"
        );
    }

    #[test]
    fn the_cv_utilities_sit_after_the_sound_devices_with_their_own_label() {
        let reg = registry();
        let create = Browser {
            create: Some(CreateKind::Effect),
            ..Browser::default()
        };
        let names: Vec<&str> = create.rows(&reg).iter().map(|d| d.name).collect();
        assert!(names.contains(&"CV Math") && names.contains(&"CV Quantizer"));
        let last_sound = create
            .rows(&reg)
            .iter()
            .rposition(|d| {
                !is_cv_utility(d.type_id) && !is_modulator(d.type_id) && !is_player(d.type_id)
            })
            .unwrap();
        let first_cv = create
            .rows(&reg)
            .iter()
            .position(|d| is_cv_utility(d.type_id))
            .unwrap();
        assert!(first_cv > last_sound, "{names:?}");
        let math = reg.get("atomik.cv-math").unwrap().descriptor;
        assert_eq!(kind_label(math), "CV UTILITY");
    }

    #[test]
    fn the_favourites_come_first_in_a_group_of_their_own_and_in_their_kind() {
        let reg = registry();
        let browser = starred_browser();
        assert_eq!(
            section(&browser, &reg),
            [
                "# PLUGINS",
                "# Favourites",
                "Example Pad",
                "Example Verb",
                "# Instruments",
                "Example Pad",
                "Example Bell",
                "# Effects",
                "Example Verb",
                "Example Echo",
            ]
        );
        // Without a star there is no such group.
        let plain = Browser {
            plugins: starred_browser()
                .plugins
                .into_iter()
                .map(|e| marked(e, false, &[]))
                .collect(),
            ..Browser::default()
        };
        assert!(!section(&plain, &reg).contains(&"# Favourites".to_owned()));
    }

    #[test]
    fn a_hash_in_the_search_filters_by_tag_and_plain_text_finds_tags_too() {
        let reg = registry();
        let mut browser = starred_browser();
        browser.set_query("#warm");
        let found = listed_plugins(&browser, &reg);
        assert!(found.contains(&"Example Pad".to_owned()));
        assert!(found.contains(&"Example Verb".to_owned()));
        assert!(!found.contains(&"Example Bell".to_owned()), "{found:?}");
        assert!(
            browser.rows(&reg).is_empty(),
            "a tag filter lists no device type"
        );
        browser.set_query("#pa");
        assert_eq!(
            listed_plugins(&browser, &reg)
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from(["Example Pad".to_owned()]),
            "a tag filter takes a prefix"
        );
        browser.set_query("#");
        assert!(
            listed_plugins(&browser, &reg).is_empty(),
            "no tag, no match"
        );
        browser.set_query("warm");
        assert!(listed_plugins(&browser, &reg).contains(&"Example Verb".to_owned()));
    }

    #[test]
    fn disabled_and_quarantined_plugins_are_not_listed_but_stay_in_the_catalog() {
        let reg = registry();
        let mut browser = starred_browser();
        browser.plugins[1].status = PluginEntryStatus::Disabled;
        browser.plugins[3].status = PluginEntryStatus::Quarantined(String::new());
        let found = listed_plugins(&browser, &reg);
        assert!(!found.contains(&"Example Pad".to_owned()), "{found:?}");
        assert!(!found.contains(&"Example Verb".to_owned()), "{found:?}");
        assert!(found.contains(&"Example Bell".to_owned()));
        assert!(
            !section(&browser, &reg).contains(&"# Favourites".to_owned()),
            "a hidden favourite does not make the group"
        );
        assert_eq!(browser.plugins.len(), 4, "the entries are still there");
    }

    #[test]
    fn a_starred_built_in_device_leads_its_group() {
        let reg = registry();
        let names = |b: &Browser| -> Vec<&'static str> {
            b.rows(&reg).into_iter().map(|d| d.type_id).collect()
        };
        let plain = Browser::default();
        let order = names(&plain);
        let last_plain = *order
            .iter()
            .rev()
            .find(|id| group_of(id) == 0)
            .expect("a plain device");
        let first_plain = order[0];
        assert_ne!(last_plain, first_plain);
        let starred = Browser {
            favourites: [last_plain.to_owned()].into(),
            ..Browser::default()
        };
        let after = names(&starred);
        assert_eq!(after[0], last_plain, "the starred device leads its group");
        assert_eq!(after.len(), order.len());
        let mut a = after.clone();
        let mut b = order.clone();
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b, "nothing is added or lost");
    }

    fn listed_plugins(b: &Browser, reg: &Registry) -> Vec<String> {
        b.list(reg)
            .into_iter()
            .filter_map(|r| match r {
                BrowserRow::Plugin(i) => Some(b.plugins[i].name.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_prefix_of_a_plugin_name_lists_it_whatever_the_case() {
        let reg = registry();
        let mut browser = Browser {
            plugins: vec![
                plugin("Serum 2", "Xfer Records", PluginKindHint::Instrument),
                plugin("Serum 2 FX", "Xfer Records", PluginKindHint::Effect),
                plugin("Surge XT", "Surge Synth Team", PluginKindHint::Instrument),
            ],
            ..Browser::default()
        };
        for q in ["ser", "SER", " Ser ", "serum", "rum 2"] {
            browser.set_query(q);
            let found = listed_plugins(&browser, &reg);
            assert!(found.contains(&"Serum 2".to_string()), "{q:?}: {found:?}");
            assert!(!found.contains(&"Surge XT".to_string()), "{q:?}: {found:?}");
        }
        // The effect create list offers the effect only, the instrument list the synth only.
        browser.set_query("ser");
        browser.create = Some(CreateKind::Instrument);
        assert_eq!(listed_plugins(&browser, &reg), ["Serum 2"]);
        browser.create = Some(CreateKind::Effect);
        assert_eq!(listed_plugins(&browser, &reg), ["Serum 2 FX"]);
    }

    #[test]
    fn editing_the_search_brings_the_matches_back_into_view() {
        let reg = registry();
        let mut browser = Browser {
            plugins: vec![plugin(
                "Serum 2",
                "Xfer Records",
                PluginKindHint::Instrument,
            )],
            scroll: 900.0,
            highlighted: 40,
            ..Browser::default()
        };
        browser.set_query("ser");
        browser.query_changed(&reg);
        assert_eq!(
            browser.scroll, 0.0,
            "a scroll kept from the full list hides the matches"
        );
        let rows = browser.list(&reg);
        assert!(matches!(rows.get(browser.highlighted), Some(r) if r.selectable()));
    }
}
