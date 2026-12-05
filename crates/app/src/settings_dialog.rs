//! Audio ▸ Settings…: a modal drawn through the [`Canvas`].
//!
//! Choice: a minimal modal of the app's own rather than native per-setting menus. It works the
//! same on every platform (the in-window menu bar cannot nest submenus), shows every setting
//! at once, and its logic is plain data, unit-tested headlessly. Each section is a list of
//! radio options; nothing changes until **Apply** (Enter), and **Cancel** (Esc) discards the
//! draft. Applied settings are saved to the settings file.
//!
//! # Tabs
//!
//! With [`SettingsDialog::with_preferences`] the dialog gets a tab strip in its title row:
//! **Audio** (everything above, unchanged), **Keyboard** ([`crate::keyboard_tab`]),
//! **Workflow** ([`crate::workflow_tab`]) and **Surfaces** (the control surface: its driver and
//! the MIDI input and output ports it talks through, the same radio sections as the Audio tab). The Keyboard and Workflow drafts are applied and
//! cancelled together with the audio draft: the shell reads [`SettingsDialog::preferences`]
//! when [`DialogOutcome::Apply`] arrives and saves `keymap.json` and `workflow.json`. Without
//! preferences the dialog is the audio-only dialog it always was.

use crate::assistant_prefs::AssistantPrefs;
use crate::assistant_tab::{AssistantAction, AssistantEnv, AssistantTab};
use crate::backup_tab::{BackupLayout, BackupTab};
use crate::camera_tab::{CameraLayout, CameraTab};
use crate::controller_profile::ProfileOptions;
use crate::interface_tab::{InterfaceLayout, InterfaceTab, UiPrefs};
use crate::keyboard_tab::{FOOTER, KeyboardLayout, KeyboardTab, PAD, TITLE, TabOutcome};
use crate::keymap_store::WorkflowPrefs;
use crate::menubar::text_width;
use crate::session::AudioBackend;
use crate::settings::{
    AudioSettings, BUFFER_CHOICES, CLOCK_OFFSET_CHOICES, ClockLock, HostChoice, LINGER_CHOICES,
    MASTER_TUNE_CHOICES, MAX_BUFFER, MAX_SURFACES, MIN_BUFFER, MidiInputRole, PRE_COUNT_CHOICES,
    RECORD_OFFSET_CHOICES, SurfaceSettings, WORKER_CHOICES,
};
use crate::themes_tab::{ThemeAction, ThemeRow, ThemesLayout, ThemesTab};
use crate::video_tab::{VideoLayout, VideoTab};
use crate::workflow_tab::{WorkflowLayout, WorkflowTab};
use atomik_audio_io::HostInfo;
use atomik_ui::keymap::{KeymapEditor, UserKeymap};
use atomik_ui::kurbo::{Circle, Point, Rect, RoundedRect, Size, Vec2};
use atomik_ui::peniko::Color;
use atomik_ui::{
    Align, Canvas, CanvasExt, FieldColors, Key, PointerButton, TextField, TextRun, Theme, UiEvent,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The audio hosts, devices and MIDI ports the dialog offers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceLists {
    /// Available hosts and their devices.
    pub hosts: Vec<HostInfo>,
    /// MIDI input ports.
    pub midi_ports: Vec<String>,
    /// MIDI output ports (the control surface's motors, LEDs and displays).
    pub midi_outputs: Vec<String>,
    /// Listing problems to show.
    pub errors: Vec<String>,
    /// What the running stream opened for input (shown as a note), e.g.
    /// `Input: 2 channels open (Example USB ASIO)`.
    pub input_note: Option<String>,
    /// What the running stream reports: its buffer and latency, whether it still delivers audio,
    /// and the warning that input and output are different devices (their clocks drift).
    pub stream_notes: Vec<String>,
}

impl DeviceLists {
    /// Lists what `backend` offers (errors are kept for display).
    pub fn query<B: AudioBackend>(backend: &B) -> Self {
        let mut errors = Vec::new();
        let hosts = backend.list_audio().unwrap_or_else(|e| {
            errors.push(format!("audio devices: {e}"));
            Vec::new()
        });
        let midi_ports = backend.list_midi().unwrap_or_else(|e| {
            errors.push(format!("MIDI ports: {e}"));
            Vec::new()
        });
        let midi_outputs = backend.list_midi_out().unwrap_or_else(|e| {
            errors.push(format!("MIDI output ports: {e}"));
            Vec::new()
        });
        Self {
            hosts,
            midi_ports,
            midi_outputs,
            errors,
            input_note: None,
            stream_notes: Vec::new(),
        }
    }
}

impl DeviceLists {
    /// `previous` with the MIDI ports listed again; the audio hosts and devices are kept as they
    /// were (listing them asks every driver, which the open dialog does not do on its own).
    pub fn query_midi<B: AudioBackend>(backend: &B, previous: &Self) -> Self {
        let mut errors: Vec<String> = previous
            .errors
            .iter()
            .filter(|e| e.starts_with("audio devices:"))
            .cloned()
            .collect();
        let midi_ports = backend.list_midi().unwrap_or_else(|e| {
            errors.push(format!("MIDI ports: {e}"));
            Vec::new()
        });
        let midi_outputs = backend.list_midi_out().unwrap_or_else(|e| {
            errors.push(format!("MIDI output ports: {e}"));
            Vec::new()
        });
        Self {
            hosts: previous.hosts.clone(),
            midi_ports,
            midi_outputs,
            errors,
            input_note: None,
            stream_notes: Vec::new(),
        }
    }
}

/// One option of a section.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    /// Audio host.
    Host(HostChoice),
    /// Output device (`None` = host default).
    Device(Option<String>),
    /// Input device (`None` = the device named like the output, else the host default).
    Input(Option<String>),
    /// The user part of the recording compensation, in frames.
    RecordOffset(i32),
    /// Bars of pre-count before a recording (0 = off).
    PreCount(u8),
    /// The master tune of the project, in cents around A = 440 Hz.
    Tune(f32),
    /// Buffer size.
    Buffer(u32),
    /// The field beside the buffer chips: a click starts typing a size (digits, Enter keeps it,
    /// Escape drops it), clamped to [`MIN_BUFFER`]..=[`MAX_BUFFER`].
    BufferField,
    /// The worker count follows the machine ([`atomik_audio_io::auto_workers`]).
    WorkersAuto,
    /// A MIDI input port: a click switches it on or off (every enabled port is open).
    MidiInput(String),
    /// What an enabled MIDI input is for: a click switches it between playing notes (a keyboard)
    /// and feeding the mappings only.
    MidiMappingOnly(String),
    /// The MPE mode of an enabled keyboard input: a click steps through off and the zones.
    MidiMpe(String),
    /// The timing offset of an enabled keyboard input: a click steps through the offsets.
    MidiOffset(String),
    /// The machine control device number of an input for mappings only: a click steps through
    /// every device and the numbers 0 to 7.
    MidiMmc(String),
    /// Adds a routing row for an enabled keyboard input (the next channel with no row, playing
    /// the first device that can).
    MidiRouteAdd(String),
    /// The channel of the routing row at this index: a click steps through any channel and 1
    /// to 16.
    MidiRouteChannel(usize),
    /// The device of the routing row at this index: a click steps through the rack's devices.
    MidiRouteDevice(usize),
    /// Removes the routing row at this index.
    MidiRouteRemove(usize),
    /// Makes the surface at this index the one the Surfaces tab edits.
    SurfaceSelect(usize),
    /// Adds a surface (an empty one, edited next).
    SurfaceAdd,
    /// Removes the surface the tab edits.
    SurfaceRemove,
    /// Switches the surface the tab edits on or off.
    SurfaceUse(bool),
    /// The control surface driver (`None` = none yet).
    SurfaceDriver(Option<String>),
    /// The control surface's input port (`None` = none).
    SurfaceInput(Option<String>),
    /// The control surface's output port (`None` = none).
    SurfaceOutput(Option<String>),
    /// The UDP port an OSC surface listens on (`None` = the default).
    OscPort(Option<u16>),
    /// The port an OSC surface answers on (`None` = the port the client sent from).
    OscReplyPort(Option<u16>),
    /// An OSC surface listens on every network interface (`false` = this computer only).
    OscLan(bool),
    /// The output port a MIDI Out device uses while it has none of its own (`None` = none).
    MidiOutPort(Option<String>),
    /// Worker threads.
    Workers(u16),
    /// Worker linger spins.
    Linger(u64),
    /// What to do when the audio device is lost: `true` switches to the host's default devices
    /// on its own, `false` only says so and offers Audio > Restart Audio.
    LossReset(bool),
    /// MIDI clock out on or off.
    ClockOut(bool),
    /// An output port the clock is sent to: a click switches it on or off.
    ClockPort(String),
    /// The offset of every clock output port, in milliseconds.
    ClockOffset(i32),
    /// Whether the clock keeps running while the transport is stopped.
    ClockWhileStopped(bool),
    /// Whether Song Position Pointer is sent.
    ClockPosition(bool),
    /// Whether a locate while playing sends Stop, the position and Continue.
    ClockRestart(bool),
    /// The input port the clock is followed from (`None` = none).
    ClockInPort(Option<String>),
    /// Whether the transport follows the clock in.
    ClockFollow(bool),
    /// Whether only the tempo of the clock in is followed.
    ClockTempoOnly(bool),
    /// How tightly the song is held to the clock in.
    ClockLock(ClockLock),
    /// Lists the audio hosts, devices and MIDI ports again (an action, not a setting).
    Rescan,
    /// Opens the controller set-up wizard (an action, not a setting).
    SetUpController,
    /// Writes the profile of the surface being edited to a file to share.
    ExportController,
    /// Reads a shared controller profile from a file.
    ImportController,
    /// The "pick up values" switch of the controller profile being edited.
    ProfilePickup(bool),
    /// The "keep the knob page per device" switch of the controller profile being edited.
    ProfileKeepPage(bool),
}

/// The text of an input's timing offset: `0 ms`, `+5 ms`, `-12 ms`.
fn offset_label(ms: i32) -> String {
    if ms == 0 {
        "0 ms".to_string()
    } else {
        format!("{ms:+} ms")
    }
}

/// The text of an input's machine control device number: `MMC all devices`, `MMC device 3`.
fn mmc_label(device: u8) -> String {
    if device == crate::settings::MMC_ALL {
        "MMC all devices".to_string()
    } else {
        format!("MMC device {device}")
    }
}

/// The text of a master tune chip: `0`, `+5`, `-12.5`.
fn tune_label(cents: f32) -> String {
    if cents.abs() < 1e-4 {
        "0".to_string()
    } else {
        format!("{cents:+}")
    }
}

/// A titled group of options.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Title.
    pub title: &'static str,
    /// (label, choice) in display order.
    pub options: Vec<(String, Choice)>,
    /// Short options laid out side by side; otherwise one per line.
    pub chips: bool,
}

/// A tab of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Audio and MIDI devices (the original dialog).
    Audio,
    /// Keyboard shortcuts.
    Keyboard,
    /// Workflow preferences.
    Workflow,
    /// Theme, zoom and how the controls feel.
    Interface,
    /// The control surface.
    Surfaces,
    /// MIDI clock in and out.
    Sync,
    /// Where the user's FFmpeg is, and the answer to the update check question.
    Video,
    /// The folder every saved project is also copied into.
    Backup,
    /// The webcam controller.
    Camera,
    /// The themes: use one, make your own.
    Themes,
    /// The assistant: providers, keys, consent, cost and the send log.
    Assistant,
}

/// The size of the labels in the tab sidebar.
const TAB_FONT: f32 = 13.0;
/// Width of the tab sidebar on the left of the dialog.
pub const SIDEBAR: f64 = 168.0;
/// Height of one tab row of the sidebar.
const SIDEBAR_ROW: f64 = 30.0;
/// The widest the dialog grows (sidebar included).
const MAX_WIDTH: f64 = 920.0;
/// The least height of the dialog when the window has room.
const MIN_HEIGHT: f64 = 600.0;

impl Tab {
    /// Every tab, in strip order.
    pub const ALL: [Tab; 11] = [
        Tab::Audio,
        Tab::Keyboard,
        Tab::Workflow,
        Tab::Interface,
        Tab::Surfaces,
        Tab::Sync,
        Tab::Video,
        Tab::Backup,
        Tab::Camera,
        Tab::Themes,
        Tab::Assistant,
    ];

    /// The tab label.
    pub fn label(self) -> &'static str {
        match self {
            Tab::Audio => "Audio",
            Tab::Keyboard => "Keyboard",
            Tab::Workflow => "Workflow",
            Tab::Interface => "Interface",
            Tab::Surfaces => "Controllers",
            Tab::Sync => "Sync",
            Tab::Video => "Video",
            Tab::Backup => "Backup",
            Tab::Camera => "Camera",
            Tab::Themes => "Themes",
            Tab::Assistant => "Assistant",
        }
    }

    /// The heading shown above the tab.
    pub fn title(self) -> &'static str {
        match self {
            Tab::Audio => "Audio settings",
            Tab::Keyboard => "Keyboard shortcuts",
            Tab::Workflow => "Workflow",
            Tab::Interface => "User interface",
            Tab::Surfaces => "Controllers",
            Tab::Sync => "MIDI clock",
            Tab::Video => "Video & updates",
            Tab::Backup => "Backups",
            Tab::Camera => "Camera",
            Tab::Themes => "Themes",
            Tab::Assistant => "Assistant",
        }
    }
}

/// The name of the theme `id` when it is one of the list but not a Dark / Light choice.
fn custom_name(rows: &[ThemeRow], id: &str) -> Option<String> {
    if id.is_empty() {
        return None;
    }
    rows.iter().find(|r| r.id == id).map(|r| r.name.clone())
}

/// The drafts of the Keyboard, Workflow and Interface tabs.
#[derive(Debug, Clone)]
struct Prefs {
    keyboard: KeyboardTab,
    workflow: WorkflowTab,
    interface: InterfaceTab,
    video: VideoTab,
    backup: BackupTab,
    camera: CameraTab,
    themes: ThemesTab,
    assistant: AssistantTab,
    /// The theme in use when it is not a Dark / Light / System choice (see
    /// [`WorkflowPrefs::theme_id`]).
    theme_id: String,
    /// Whether the system is set to a dark theme (the System choice follows it).
    system_dark: bool,
}

/// Where everything is, for the current view size and scroll (logical units).
#[derive(Debug, Clone, PartialEq)]
pub struct DialogLayout {
    /// The dialog panel.
    pub panel: Rect,
    /// The scrolling area (options are clipped to it).
    pub content: Rect,
    /// Section titles.
    pub headers: Vec<(Rect, &'static str)>,
    /// Options: rectangle, label, choice.
    pub options: Vec<(Rect, String, Choice)>,
    /// Footer notes (target rule, listing errors).
    pub notes: Vec<(Point, String)>,
    /// Apply button.
    pub apply: Rect,
    /// Cancel button.
    pub cancel: Rect,
    /// The tab strip (empty for the audio-only dialog).
    pub tabs: Vec<(Rect, Tab)>,
    /// Height of all sections (for scrolling).
    pub content_height: f64,
}

/// The dialog result after an event.
#[derive(Debug, Clone, PartialEq)]
// An outcome is made once per click of the dialog, never on a hot path: boxing the settings would
// only cost an indirection at every site that matches `Apply`.
#[allow(clippy::large_enum_variant)]
pub enum DialogOutcome {
    /// Still open.
    Open,
    /// Apply these settings (sanitized) and close.
    Apply(AudioSettings),
    /// Close without changes.
    Cancel,
    /// The Keyboard tab asks for a file to export the keymap to (the dialog stays open).
    ExportKeymap,
    /// The Keyboard tab asks for a file to import a keymap from (the dialog stays open).
    ImportKeymap,
    /// The Workflow tab asks for a folder to be the library (the dialog stays open).
    PickLibraryFolder,
    /// The Workflow tab asks for a folder for the session scratch bundle (the dialog stays open).
    PickScratchFolder,
    /// The Video tab asks for the folder holding FFmpeg (the dialog stays open).
    PickFfmpegFolder,
    /// The Backup tab asks for the backup folder (the dialog stays open).
    PickBackupFolder,
    /// The Assistant tab asks for something that cannot wait for Apply (the dialog stays open).
    Assistant(AssistantAction),
    /// The Camera tab asks for the list of cameras (the dialog stays open).
    ListCameras,
    /// The Camera tab asks for the downloaded hand models to be deleted (the dialog stays open).
    DeleteCameraModels,
    /// The Camera tab asks for a twist calibration: the settings are applied as with
    /// [`DialogOutcome::Apply`], the dialog closes and the calibration starts.
    CalibrateCamera(AudioSettings),
    /// The Audio tab's Rescan chip asks for the hosts, devices and ports to be listed again (the
    /// dialog stays open).
    Rescan,
    /// The Controllers tab asks for the set-up wizard (the dialog stays open).
    SetUpController,
    /// The Controllers tab asks for a file to export the controller profile to.
    ExportController,
    /// The Controllers tab asks for a controller profile file to import.
    ImportController,
    /// The Themes tab asks for something (use, duplicate, rename, delete, edit, import, export,
    /// open the folder); the dialog stays open.
    Theme(ThemeAction),
}

/// The settings modal.
#[derive(Debug, Clone)]
pub struct SettingsDialog {
    draft: AudioSettings,
    lists: DeviceLists,
    scroll: f64,
    hover: Option<Point>,
    tab: Tab,
    prefs: Option<Prefs>,
    /// The digits typed into the buffer field, while it has the focus.
    buffer_edit: Option<TextField>,
    /// The surface the Surfaces tab edits (an index into the draft's list).
    surface_sel: usize,
    /// The switches of the controller profiles, by profile name, as the dialog edits them.
    profiles: BTreeMap<String, ProfileOptions>,
    /// The same as they were saved when the dialog opened.
    profiles_saved: BTreeMap<String, ProfileOptions>,
    /// The rack devices a MIDI route can name.
    route_devices: Vec<String>,
}

impl SettingsDialog {
    /// A dialog editing a copy of `current`.
    pub fn new(current: AudioSettings, lists: DeviceLists) -> Self {
        Self {
            draft: current,
            lists,
            scroll: 0.0,
            hover: None,
            tab: Tab::Audio,
            prefs: None,
            buffer_edit: None,
            surface_sel: 0,
            profiles: BTreeMap::new(),
            profiles_saved: BTreeMap::new(),
            route_devices: Vec::new(),
        }
    }

    /// Gives the dialog the switches of the saved controller profiles (by slug) so the Controllers
    /// tab can show and change them.
    pub fn set_profile_options(&mut self, profiles: BTreeMap<String, ProfileOptions>) {
        self.profiles_saved = profiles.clone();
        self.profiles = profiles;
    }

    /// The profiles whose switches the dialog changed: slug and the new switches.
    pub fn profile_changes(&self) -> Vec<(String, ProfileOptions)> {
        self.profiles
            .iter()
            .filter(|(slug, now)| self.profiles_saved.get(*slug) != Some(*now))
            .map(|(slug, now)| (slug.clone(), *now))
            .collect()
    }

    fn edited_options_mut(&mut self) -> Option<&mut ProfileOptions> {
        let slug = self.edited_profile()?;
        self.profiles.get_mut(&slug)
    }

    /// The switches of the profile the tab edits, when it runs one the dialog knows.
    fn edited_options(&self) -> Option<ProfileOptions> {
        self.edited_profile()
            .and_then(|slug| self.profiles.get(&slug).copied())
    }

    /// The surface the Surfaces tab edits (an empty one while there is none).
    fn surface(&self) -> SurfaceSettings {
        self.draft
            .surfaces
            .get(self.surface_sel)
            .cloned()
            .unwrap_or_default()
    }

    /// The surface the Surfaces tab edits, added first when the list is empty.
    fn surface_mut(&mut self) -> &mut SurfaceSettings {
        if self.draft.surfaces.is_empty() {
            self.draft
                .surfaces
                .push(SurfaceSettings::named("Surface 1"));
        }
        self.surface_sel = self.surface_sel.min(self.draft.surfaces.len() - 1);
        &mut self.draft.surfaces[self.surface_sel]
    }

    /// Tells the dialog which rack devices a MIDI route can name (the ones with a notes input).
    pub fn set_route_devices(&mut self, devices: Vec<String>) {
        self.route_devices = devices;
    }

    /// The size being typed in the buffer field.
    #[cfg(test)]
    fn buffer_text(&self) -> Option<&str> {
        self.buffer_edit.as_ref().map(|f| f.text())
    }

    /// Ends the typing in the buffer field: a size typed so far becomes the draft's (clamped).
    fn commit_buffer_edit(&mut self) {
        if let Some(field) = self.buffer_edit.take()
            && let Ok(frames) = field.text().parse::<u32>()
        {
            self.draft.buffer_frames = frames.clamp(MIN_BUFFER, MAX_BUFFER);
        }
    }

    /// Keys while the buffer field has the focus; every press is consumed.
    fn buffer_key(&mut self, key: &Key, modifiers: atomik_ui::Modifiers) {
        let Some(field) = &mut self.buffer_edit else {
            return;
        };
        match key {
            Key::Enter => self.commit_buffer_edit(),
            Key::Escape => self.buffer_edit = None,
            _ => {
                field.handle_key(key, modifiers);
            }
        }
    }

    /// Adds the Keyboard and Workflow tabs, editing copies of `keymap` and `workflow`.
    pub fn with_preferences(mut self, keymap: KeymapEditor, workflow: WorkflowPrefs) -> Self {
        self.prefs = Some(Prefs {
            keyboard: KeyboardTab::new(keymap),
            interface: InterfaceTab::new(UiPrefs::of(&workflow)),
            video: VideoTab::new(workflow.ffmpeg_folder.clone(), String::new())
                .with_update_answer(workflow.update_check)
                .with_language(workflow.language),
            backup: BackupTab::new(
                workflow.backup_folder.clone(),
                workflow.backup_keep,
                workflow.backup_audio,
            ),
            camera: CameraTab::new(
                workflow.camera.clone(),
                crate::vision_link::ModelState::Missing,
            ),
            themes: ThemesTab::new(Vec::new(), String::new()),
            assistant: AssistantTab::new(AssistantPrefs::default(), AssistantEnv::default()),
            theme_id: workflow.theme_id.clone(),
            system_dark: true,
            workflow: WorkflowTab::new(workflow),
        });
        self
    }

    /// Names what Auto picked on this machine in the Interface tab's Performance row.
    pub fn set_auto_level(&mut self, auto: crate::performance::Level) {
        if let Some(p) = &mut self.prefs {
            p.interface.set_auto_level(auto);
        }
    }

    /// Fills the Themes tab: the list, which of them is in use, and whether the system is set to
    /// a dark theme (the System choice follows it).
    pub fn with_themes(mut self, rows: Vec<ThemeRow>, system_dark: bool) -> Self {
        if let Some(p) = &mut self.prefs {
            p.system_dark = system_dark;
            let active =
                crate::themes::active_id(&p.theme_id, p.interface.prefs().theme, system_dark);
            p.interface.set_custom(custom_name(&rows, &p.theme_id));
            p.themes = ThemesTab::new(rows, active);
        }
        self
    }

    /// The list of the Themes tab again (after an action), with a message about it; the row
    /// `select` is the one the buttons work on.
    pub fn set_themes(&mut self, rows: Vec<ThemeRow>, select: Option<&str>, message: String) {
        if let Some(p) = &mut self.prefs {
            let active =
                crate::themes::active_id(&p.theme_id, p.interface.prefs().theme, p.system_dark);
            p.interface.set_custom(custom_name(&rows, &p.theme_id));
            p.themes.set_rows(rows, active, select);
            p.themes.set_message(message);
        }
    }

    /// Makes the theme `id` the one in use in the drafts: `dark` and `light` are the Dark and
    /// Light choices, any other id is kept as the theme id (the shell has applied it already).
    pub fn use_theme(&mut self, id: &str) {
        let Some(p) = &mut self.prefs else { return };
        let mut prefs = p.interface.prefs();
        match id {
            "dark" | "light" => {
                prefs.theme = if id == "dark" {
                    atomik_ui::ThemeChoice::Dark
                } else {
                    atomik_ui::ThemeChoice::Light
                };
                p.theme_id.clear();
            }
            _ => p.theme_id = id.to_string(),
        }
        p.interface.set_prefs(prefs);
        p.interface
            .set_custom(custom_name(p.themes.rows(), &p.theme_id));
        p.themes.set_active(id.to_string());
    }

    /// The theme in use is not a custom one any more (it was deleted): Dark, Light or System.
    pub fn forget_custom_theme(&mut self) {
        let Some(p) = &mut self.prefs else { return };
        p.theme_id.clear();
        p.interface.set_custom(None);
        p.themes.set_active(crate::themes::active_id(
            "",
            p.interface.prefs().theme,
            p.system_dark,
        ));
    }

    /// The Themes tab layout, while that tab shows.
    pub fn themes_layout(&self, view: Size) -> Option<ThemesLayout> {
        if self.tab != Tab::Themes {
            return None;
        }
        self.prefs
            .as_ref()
            .map(|p| p.themes.layout(self.panel(view)))
    }

    /// The Themes tab, when the dialog has one.
    pub fn themes_tab(&self) -> Option<&ThemesTab> {
        self.prefs.as_ref().map(|p| &p.themes)
    }

    /// The ports and devices as last listed.
    pub fn lists(&self) -> &DeviceLists {
        &self.lists
    }

    /// Replaces the device lists (the shell lists the MIDI ports again while the dialog is open,
    /// so a controller plugged in or removed shows without reopening it, and everything again on
    /// Rescan). The notes about the
    /// running stream are kept when `lists` has none; the draft and the scroll stay as they are.
    pub fn set_lists(&mut self, mut lists: DeviceLists) {
        if lists.input_note.is_none() {
            lists.input_note = self.lists.input_note.take();
        }
        if lists.stream_notes.is_empty() {
            lists.stream_notes = std::mem::take(&mut self.lists.stream_notes);
        }
        self.lists = lists;
    }

    /// The tab that shows.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// Shows `tab` (the dialog keeps its drafts); the preference tabs need a dialog that has
    /// preferences.
    pub fn show_tab(&mut self, tab: Tab) {
        if self.prefs.is_some() || matches!(tab, Tab::Audio | Tab::Surfaces | Tab::Sync) {
            self.tab = tab;
        }
    }

    /// The Keyboard tab, when the dialog has preferences.
    pub fn keyboard(&self) -> Option<&KeyboardTab> {
        self.prefs.as_ref().map(|p| &p.keyboard)
    }

    /// The Keyboard tab layout, while that tab shows.
    pub fn keyboard_layout(&self, view: Size) -> Option<KeyboardLayout> {
        if self.tab != Tab::Keyboard {
            return None;
        }
        self.keyboard().map(|k| k.layout(self.panel(view)))
    }

    /// The Workflow tab layout, while that tab shows.
    pub fn workflow_layout(&self, view: Size) -> Option<WorkflowLayout> {
        if self.tab != Tab::Workflow {
            return None;
        }
        self.prefs
            .as_ref()
            .map(|p| p.workflow.layout(self.panel(view)))
    }

    /// The Interface tab layout, while that tab shows.
    pub fn interface_layout(&self, view: Size) -> Option<InterfaceLayout> {
        if self.tab != Tab::Interface {
            return None;
        }
        self.prefs
            .as_ref()
            .map(|p| p.interface.layout(self.panel(view)))
    }

    /// The Video tab layout, while that tab shows.
    pub fn video_layout(&self, view: Size) -> Option<VideoLayout> {
        if self.tab != Tab::Video {
            return None;
        }
        self.prefs
            .as_ref()
            .map(|p| p.video.layout(self.panel(view)))
    }

    /// The Backup tab layout, while that tab shows.
    pub fn backup_layout(&self, view: Size) -> Option<BackupLayout> {
        if self.tab != Tab::Backup {
            return None;
        }
        self.prefs
            .as_ref()
            .map(|p| p.backup.layout(self.panel(view)))
    }

    /// The Camera tab layout, while that tab shows.
    pub fn camera_layout(&self, view: Size) -> Option<CameraLayout> {
        if self.tab != Tab::Camera {
            return None;
        }
        self.prefs
            .as_ref()
            .map(|p| p.camera.layout(self.panel(view)))
    }

    /// Where the parts of the Camera tab's gesture commands page are, while it is open.
    pub fn camera_page_layout(&self, view: Size) -> Option<crate::camera_gestures_tab::PageLayout> {
        if self.tab != Tab::Camera {
            return None;
        }
        self.prefs
            .as_ref()
            .and_then(|p| p.camera.page_layout(self.panel(view)))
    }

    /// Shows the state of the hand models in the Camera tab.
    pub fn set_camera_models(&mut self, models: crate::vision_link::ModelState) {
        if let Some(p) = &mut self.prefs {
            p.camera.set_models(models);
        }
    }

    /// Hands the Camera tab the open project's own camera settings (`None`: it has none).
    pub fn set_camera_project(&mut self, camera: Option<&atomik_model::CameraOverride>) {
        if let Some(p) = &mut self.prefs {
            p.camera.set_project(camera);
        }
    }

    /// The project's own camera settings as edited in the Camera tab (`None`: the project uses
    /// the settings'; also `None` for the audio-only dialog).
    pub fn camera_project(&self) -> Option<atomik_model::CameraOverride> {
        self.prefs
            .as_ref()
            .and_then(|p| p.camera.project_override())
    }

    /// Whether the Camera tab can say what the project keeps (the dialog has preferences).
    pub fn has_camera_tab(&self) -> bool {
        self.prefs.is_some()
    }

    /// Shows the cameras the system listed in the Camera tab.
    pub fn set_camera_list(&mut self, cameras: Vec<crate::vision_link::CameraEntry>) {
        if let Some(p) = &mut self.prefs {
            p.camera.set_cameras(cameras);
        }
    }

    /// Gives the Assistant tab the preferences to edit and what the shell knows around them.
    pub fn with_assistant(mut self, prefs: AssistantPrefs, env: AssistantEnv) -> Self {
        if let Some(p) = &mut self.prefs {
            p.assistant = AssistantTab::new(prefs, env);
        }
        self
    }

    /// The assistant preferences as edited (`None` for the audio-only dialog).
    pub fn assistant_prefs(&self) -> Option<AssistantPrefs> {
        self.prefs.as_ref().map(|p| p.assistant.prefs().clone())
    }

    /// The Assistant tab, when the dialog has one.
    pub fn assistant_tab(&self) -> Option<&AssistantTab> {
        self.prefs.as_ref().map(|p| &p.assistant)
    }

    /// The Assistant tab, to hand it what the shell found out.
    pub fn assistant_tab_mut(&mut self) -> Option<&mut AssistantTab> {
        self.prefs.as_mut().map(|p| &mut p.assistant)
    }

    /// Replaces the backup folder draft of the Backup tab (a picked folder; `None`: no backups).
    pub fn set_backup_folder(&mut self, folder: Option<PathBuf>) {
        if let Some(p) = &mut self.prefs {
            p.backup.set_folder(folder);
        }
    }

    /// Replaces the FFmpeg folder draft of the Video tab (a picked folder; `None`: search the
    /// system path).
    pub fn set_ffmpeg_folder(&mut self, folder: Option<PathBuf>) {
        if let Some(p) = &mut self.prefs {
            p.video.set_folder(folder);
        }
    }

    /// Replaces the line the Video tab shows about FFmpeg (what the last check found).
    pub fn set_video_status(&mut self, status: String) {
        if let Some(p) = &mut self.prefs {
            p.video.set_status(status);
        }
    }

    /// The keymap diff and the workflow preferences as edited (`None` for the audio-only
    /// dialog): what the shell saves when the dialog is applied.
    pub fn preferences(&self) -> Option<(UserKeymap, WorkflowPrefs)> {
        self.prefs.as_ref().map(|p| {
            let mut workflow = p.workflow.prefs().clone();
            p.interface.prefs().apply_to(&mut workflow);
            workflow.ffmpeg_folder = p.video.folder().cloned();
            workflow.update_check = p.video.update_answer();
            workflow.language = p.video.language();
            workflow.backup_folder = p.backup.folder().cloned();
            workflow.backup_keep = p.backup.keep();
            workflow.backup_audio = p.backup.audio();
            workflow.camera = p.camera.prefs().clone();
            workflow.theme_id = p.theme_id.clone();
            (p.keyboard.editor().user().clone(), workflow)
        })
    }

    /// Types `text` into the Keyboard tab search field.
    pub fn keyboard_search(&mut self, text: &str) {
        if let Some(p) = &mut self.prefs {
            p.keyboard.set_search(text);
        }
    }

    /// Replaces the library folder draft of the Workflow tab (a picked folder; `None`: the
    /// default).
    pub fn set_library_folder(&mut self, folder: Option<PathBuf>) {
        if let Some(p) = &mut self.prefs {
            p.workflow.set_library_folder(folder);
        }
    }

    /// Replaces the scratch folder draft of the Workflow tab (a picked folder; `None`: the
    /// temporary folder).
    pub fn set_scratch_folder(&mut self, folder: Option<PathBuf>) {
        if let Some(p) = &mut self.prefs {
            p.workflow.set_scratch_folder(folder);
        }
    }

    /// Replaces the keymap draft (an imported file).
    pub fn replace_user(&mut self, user: UserKeymap) {
        if let Some(p) = &mut self.prefs {
            p.keyboard.replace_user(user);
        }
    }

    /// Whether the dialog needs every key as pressed (a chord or a role is being learned): the
    /// shell then passes numpad keys through as keys, not as the characters they type.
    pub fn capturing_keys(&self) -> bool {
        self.tab == Tab::Keyboard && self.keyboard().is_some_and(KeyboardTab::is_capturing)
    }

    /// The whole dialog: the tab sidebar and the panel of the tab. One size for every tab, so
    /// switching tabs never moves it: as wide as [`MAX_WIDTH`] allows, as tall as the tallest
    /// tab that does not scroll (at least [`MIN_HEIGHT`]), and never larger than the window.
    pub fn frame(&self, view: Size) -> Rect {
        let width = (view.width - 32.0).clamp(SIDEBAR + 240.0, MAX_WIDTH);
        let inner = width - SIDEBAR - 2.0 * PAD;
        let tallest = Tab::ALL
            .into_iter()
            .filter(|t| *t != Tab::Keyboard)
            .map(|t| match t {
                Tab::Audio | Tab::Surfaces | Tab::Sync => {
                    let notes = self.notes_of(t).len() as f64 * NOTE_LINE + 6.0;
                    TITLE + self.place(t, inner).2 + notes + FOOTER
                }
                _ => self.natural_panel(t, view).height(),
            })
            .fold(MIN_HEIGHT, f64::max);
        let height = tallest.min((view.height - 32.0).max(240.0));
        let x0 = ((view.width - width) / 2.0).max(0.0);
        let y0 = ((view.height - height) / 2.0).max(0.0);
        Rect::new(x0, y0, x0 + width, y0 + height)
    }

    /// The panel of the tab that shows: the dialog right of the sidebar (the audio-only dialog
    /// has no sidebar and is as tall as its sections).
    pub fn panel(&self, view: Size) -> Rect {
        if self.prefs.is_none() {
            return self.layout(view).panel;
        }
        let f = self.frame(view);
        Rect::new(f.x0 + SIDEBAR, f.y0, f.x1, f.y1)
    }

    /// The panel `tab` would have on its own (its content's height, before the dialog took one
    /// size for every tab).
    fn natural_panel(&self, tab: Tab, view: Size) -> Rect {
        match tab {
            // Measured from their sections by `frame`.
            Tab::Audio | Tab::Surfaces | Tab::Sync | Tab::Assistant => {
                Rect::new(0.0, 0.0, 0.0, MIN_HEIGHT)
            }
            Tab::Keyboard => {
                let width = (view.width - 32.0).clamp(320.0, 780.0);
                let height = (view.height - 48.0).clamp(300.0, (view.height - 32.0).max(300.0));
                let x0 = ((view.width - width) / 2.0).max(0.0);
                let y0 = ((view.height - height) / 2.0).max(0.0);
                Rect::new(x0, y0, x0 + width, y0 + height)
            }
            Tab::Workflow => {
                let width = (view.width - 32.0).clamp(240.0, 640.0);
                let height =
                    (TITLE + crate::workflow_tab::CONTENT_HEIGHT + FOOTER).min(view.height - 32.0);
                let x0 = ((view.width - width) / 2.0).max(0.0);
                let y0 = ((view.height - height) / 2.0).max(0.0);
                Rect::new(x0, y0, x0 + width, y0 + height)
            }
            Tab::Interface => {
                let width = (view.width - 32.0).clamp(240.0, 640.0);
                let height = (TITLE + 9.0 * 50.0 + 60.0 + FOOTER).min(view.height - 32.0);
                let x0 = ((view.width - width) / 2.0).max(0.0);
                let y0 = ((view.height - height) / 2.0).max(0.0);
                Rect::new(x0, y0, x0 + width, y0 + height)
            }
            Tab::Video => {
                let width = (view.width - 32.0).clamp(240.0, 640.0);
                let content = self
                    .prefs
                    .as_ref()
                    .map_or(0.0, |p| p.video.content_height());
                let height = (TITLE + content + 24.0 + FOOTER).min(view.height - 32.0);
                let x0 = ((view.width - width) / 2.0).max(0.0);
                let y0 = ((view.height - height) / 2.0).max(0.0);
                Rect::new(x0, y0, x0 + width, y0 + height)
            }
            Tab::Backup => {
                let width = (view.width - 32.0).clamp(240.0, 640.0);
                let content = self
                    .prefs
                    .as_ref()
                    .map_or(0.0, |p| p.backup.content_height());
                let height = (TITLE + content + 24.0 + FOOTER).min(view.height - 32.0);
                let x0 = ((view.width - width) / 2.0).max(0.0);
                let y0 = ((view.height - height) / 2.0).max(0.0);
                Rect::new(x0, y0, x0 + width, y0 + height)
            }
            Tab::Camera => {
                let width = (view.width - 32.0).clamp(240.0, 640.0);
                let content = self
                    .prefs
                    .as_ref()
                    .map_or(0.0, |p| p.camera.content_height());
                let height = (TITLE + content + 24.0 + FOOTER).min(view.height - 32.0);
                let x0 = ((view.width - width) / 2.0).max(0.0);
                let y0 = ((view.height - height) / 2.0).max(0.0);
                Rect::new(x0, y0, x0 + width, y0 + height)
            }
            Tab::Themes => {
                let width = (view.width - 32.0).clamp(240.0, 640.0);
                let content = self
                    .prefs
                    .as_ref()
                    .map_or(0.0, |p| p.themes.content_height());
                let height = (TITLE + content + 24.0 + FOOTER).min(view.height - 32.0);
                let x0 = ((view.width - width) / 2.0).max(0.0);
                let y0 = ((view.height - height) / 2.0).max(0.0);
                Rect::new(x0, y0, x0 + width, y0 + height)
            }
        }
    }

    /// The Apply and Cancel buttons of the tab that shows.
    pub fn buttons(&self, view: Size) -> (Rect, Rect) {
        let panel = self.panel(view);
        let by = panel.y1 - FOOTER + 12.0;
        let apply = Rect::new(panel.x1 - PAD - 96.0, by, panel.x1 - PAD, by + 28.0);
        let cancel = Rect::new(apply.x0 - 8.0 - 96.0, by, apply.x0 - 8.0, by + 28.0);
        (apply, cancel)
    }

    /// The tab strip of the tab that shows (it sits in the title row of that tab panel).
    pub fn tab_strip(&self, view: Size) -> Vec<(Rect, Tab)> {
        self.tab_rects(self.panel(view))
    }

    fn tab_rects(&self, panel: Rect) -> Vec<(Rect, Tab)> {
        if self.prefs.is_none() {
            return Vec::new();
        }
        // A column of rows in the sidebar, under its heading.
        let x0 = panel.x0 - SIDEBAR + 10.0;
        let x1 = panel.x0 - 10.0;
        Tab::ALL
            .into_iter()
            .enumerate()
            .map(|(i, tab)| {
                let y = panel.y0 + TITLE + i as f64 * (SIDEBAR_ROW + 2.0);
                (Rect::new(x0, y, x1, y + SIDEBAR_ROW), tab)
            })
            .collect()
    }

    /// The edited settings.
    pub fn draft(&self) -> &AudioSettings {
        &self.draft
    }

    /// The sections: host, output device, buffer, MIDI input, workers, linger. Saved values
    /// that are no longer available are still listed (marked) so they stay selectable.
    pub fn sections(&self) -> Vec<Section> {
        self.sections_of(self.tab)
    }

    /// [`Self::sections`] of `tab` (the audio sections for every tab but Sync and Controllers).
    fn sections_of(&self, tab: Tab) -> Vec<Section> {
        if tab == Tab::Sync {
            return self.sync_sections();
        }
        if tab == Tab::Surfaces {
            return self.surface_sections();
        }
        let d = &self.draft;
        let mut hosts: Vec<HostChoice> = Vec::new();
        for h in &self.lists.hosts {
            let c = HostChoice::from_kind(h.kind);
            if !hosts.contains(&c) {
                hosts.push(c);
            }
        }
        let mut host_options: Vec<(String, Choice)> = hosts
            .iter()
            .map(|h| (h.label().to_string(), Choice::Host(*h)))
            .collect();
        if !hosts.contains(&d.host) {
            host_options.push((
                format!("{} (not available)", d.host.label()),
                Choice::Host(d.host),
            ));
        }
        // The lists are read when the dialog opens, not while it stays open: a device plugged
        // in later shows after this.
        host_options.push(("Rescan".to_string(), Choice::Rescan));
        let names = self.output_devices(d.host);
        let mut devices = vec![("Host default".to_string(), Choice::Device(None))];
        devices.extend(
            names
                .iter()
                .map(|n| (n.clone(), Choice::Device(Some(n.clone())))),
        );
        if let Some(saved) = d.output_device.as_ref().filter(|n| !names.contains(n)) {
            devices.push((
                format!("{saved} (not found)"),
                Choice::Device(Some(saved.clone())),
            ));
        }
        let inputs = self.input_devices(d.host);
        let mut input_options =
            vec![("Same as the output device".to_string(), Choice::Input(None))];
        input_options.extend(
            inputs
                .iter()
                .map(|n| (n.clone(), Choice::Input(Some(n.clone())))),
        );
        if let Some(saved) = d.input_device.as_ref().filter(|n| !inputs.contains(n)) {
            input_options.push((
                format!("{saved} (not found)"),
                Choice::Input(Some(saved.clone())),
            ));
        }
        // Every port listed is a switch: all the enabled ones are open at once. A saved port
        // that is not plugged in is still listed (marked) so it can be switched off.
        let mut midi: Vec<(String, Choice)> = self
            .lists
            .midi_ports
            .iter()
            .map(|p| (p.clone(), Choice::MidiInput(p.clone())))
            .collect();
        midi.extend(
            d.midi_inputs
                .iter()
                .filter(|i| !self.lists.midi_ports.contains(&i.name))
                .map(|i| {
                    (
                        format!("{} (not found)", i.name),
                        Choice::MidiInput(i.name.clone()),
                    )
                }),
        );
        let mapping_only: Vec<(String, Choice)> = d
            .enabled_midi_inputs()
            .map(|i| (i.name.clone(), Choice::MidiMappingOnly(i.name.clone())))
            .collect();
        let mpe_inputs: Vec<(String, Choice)> = d
            .enabled_midi_inputs()
            .filter(|i| i.role == MidiInputRole::Keyboard)
            .map(|i| {
                (
                    format!("{}: MPE {}", i.name, i.mpe.label()),
                    Choice::MidiMpe(i.name.clone()),
                )
            })
            .collect();
        let offset_inputs: Vec<(String, Choice)> = d
            .enabled_midi_inputs()
            .filter(|i| i.role == MidiInputRole::Keyboard)
            .map(|i| {
                (
                    format!("{}: {}", i.name, offset_label(i.offset_ms)),
                    Choice::MidiOffset(i.name.clone()),
                )
            })
            .collect();
        let with_current = |values: &[u64], current: u64| {
            let mut v = values.to_vec();
            if !v.contains(&current) {
                v.push(current);
            }
            v
        };
        let buffers = with_current(&BUFFER_CHOICES.map(u64::from), u64::from(d.buffer_frames));
        let workers = if d.workers_auto {
            WORKER_CHOICES.map(u64::from).to_vec()
        } else {
            with_current(&WORKER_CHOICES.map(u64::from), u64::from(d.workers))
        };
        let lingers = with_current(&LINGER_CHOICES, d.worker_linger_spins);
        let mut offsets = RECORD_OFFSET_CHOICES.to_vec();
        if !offsets.contains(&d.record_offset_frames) {
            offsets.push(d.record_offset_frames);
            offsets.sort_unstable();
        }
        // The project's own tune is offered too when it is none of the steps (a typed value in
        // a file, or one a mapping set).
        let mut tunes: Vec<f32> = MASTER_TUNE_CHOICES.to_vec();
        if !tunes.iter().any(|c| (c - d.master_tune_cents).abs() < 1e-4) {
            tunes.push(d.master_tune_cents);
            tunes.sort_by(f32::total_cmp);
        }
        let mut sections = vec![
            Section {
                title: "Audio host",
                options: host_options,
                chips: true,
            },
            Section {
                title: "Output device",
                options: devices,
                chips: false,
            },
            Section {
                title: "Input device",
                options: input_options,
                chips: false,
            },
            Section {
                title: "Buffer size (frames)",
                options: buffers
                    .iter()
                    .map(|b| (b.to_string(), Choice::Buffer(*b as u32)))
                    .chain(std::iter::once((
                        match &self.buffer_edit {
                            Some(_) => "size".to_string(),
                            None => "Type a size".to_string(),
                        },
                        Choice::BufferField,
                    )))
                    .collect(),
                chips: true,
            },
            Section {
                title: "MIDI inputs",
                options: midi,
                chips: false,
            },
            Section {
                title: "Worker threads",
                options: std::iter::once(("Auto".to_string(), Choice::WorkersAuto))
                    .chain(
                        workers
                            .iter()
                            .map(|w| (w.to_string(), Choice::Workers(*w as u16))),
                    )
                    .collect(),
                chips: true,
            },
            Section {
                title: "Worker linger (spins)",
                options: lingers
                    .iter()
                    .map(|l| {
                        let label = if *l == 0 {
                            "Engine default".to_string()
                        } else {
                            l.to_string()
                        };
                        (label, Choice::Linger(*l))
                    })
                    .collect(),
                chips: true,
            },
            Section {
                title: "Record offset (frames)",
                options: offsets
                    .iter()
                    .map(|o| (o.to_string(), Choice::RecordOffset(*o)))
                    .collect(),
                chips: true,
            },
            Section {
                title: "Pre-count (bars)",
                options: PRE_COUNT_CHOICES
                    .iter()
                    .map(|b| {
                        let label = if *b == 0 {
                            "Off".to_string()
                        } else {
                            b.to_string()
                        };
                        (label, Choice::PreCount(*b))
                    })
                    .collect(),
                chips: true,
            },
            Section {
                title: "Master tune (cents, A = 440 Hz; this project)",
                options: tunes
                    .iter()
                    .map(|c| (tune_label(*c), Choice::Tune(*c)))
                    .collect(),
                chips: true,
            },
            Section {
                title: "If the audio device is lost",
                options: vec![
                    ("Offer a restart".to_string(), Choice::LossReset(false)),
                    (
                        "Switch to the default devices".to_string(),
                        Choice::LossReset(true),
                    ),
                ],
                chips: true,
            },
        ];
        if !mapping_only.is_empty() {
            sections.insert(
                5,
                Section {
                    title: "MIDI inputs for mappings only",
                    options: mapping_only,
                    chips: false,
                },
            );
        }
        if !mpe_inputs.is_empty() {
            // After the lists of inputs (and the mapping-only one when it is there).
            let at = if sections[5].title == "MIDI inputs for mappings only" {
                6
            } else {
                5
            };
            sections.insert(
                at,
                Section {
                    title: "MIDI inputs with MPE (click to change the zone)",
                    options: mpe_inputs,
                    chips: false,
                },
            );
        }
        if !offset_inputs.is_empty() {
            // Right after the MPE list when it is there, else after the lists of inputs.
            let at = sections
                .iter()
                .position(|s| s.title == "MIDI inputs with MPE (click to change the zone)")
                .map_or_else(
                    || {
                        if sections[5].title == "MIDI inputs for mappings only" {
                            6
                        } else {
                            5
                        }
                    },
                    |i| i + 1,
                );
            sections.insert(
                at,
                Section {
                    title: "MIDI input timing offsets (click to change)",
                    options: offset_inputs,
                    chips: false,
                },
            );
        }
        let mmc_inputs: Vec<(String, Choice)> = d
            .enabled_midi_inputs()
            .filter(|i| i.role == MidiInputRole::Mapping)
            .map(|i| {
                (
                    format!("{}: {}", i.name, mmc_label(i.mmc_device)),
                    Choice::MidiMmc(i.name.clone()),
                )
            })
            .collect();
        if !mmc_inputs.is_empty() {
            sections.push(Section {
                title: "MIDI inputs for mappings only: machine control device (click to change)",
                options: mmc_inputs,
                chips: false,
            });
        }
        let mut routing: Vec<(String, Choice)> = Vec::new();
        for (i, route) in d.midi_routes.iter().enumerate() {
            let at = format!("{}, {}", route.port, route.channel_label());
            routing.push((
                format!("{at}: plays {}", route.device),
                Choice::MidiRouteDevice(i),
            ));
            routing.push((
                format!("{at}: change the channel"),
                Choice::MidiRouteChannel(i),
            ));
            routing.push((
                format!("{at}: remove this route"),
                Choice::MidiRouteRemove(i),
            ));
        }
        if d.midi_routes.len() < crate::settings::MAX_MIDI_ROUTES {
            routing.extend(
                d.enabled_midi_inputs()
                    .filter(|i| i.role == MidiInputRole::Keyboard)
                    .map(|i| {
                        (
                            format!("Add a route for {}", i.name),
                            Choice::MidiRouteAdd(i.name.clone()),
                        )
                    }),
            );
        }
        if !routing.is_empty() {
            sections.push(Section {
                title: "MIDI routing: the notes of a channel play a device (click to change)",
                options: routing,
                chips: false,
            });
        }
        sections
    }

    /// The Sync tab: MIDI clock out (ports, offset, while stopped, position) and in (port,
    /// follow). A saved port that is not plugged in is still listed (marked) so it stays
    /// selectable.
    fn sync_sections(&self) -> Vec<Section> {
        let y = &self.draft.sync;
        let switch = |on: fn(bool) -> Choice| {
            vec![("Off".to_string(), on(false)), ("On".to_string(), on(true))]
        };
        let mut out_ports: Vec<(String, Choice)> = self
            .lists
            .midi_outputs
            .iter()
            .map(|p| (p.clone(), Choice::ClockPort(p.clone())))
            .collect();
        out_ports.extend(
            y.out_ports
                .iter()
                .filter(|p| !self.lists.midi_outputs.contains(&p.name))
                .map(|p| {
                    (
                        format!("{} (not found)", p.name),
                        Choice::ClockPort(p.name.clone()),
                    )
                }),
        );
        let mut offsets = CLOCK_OFFSET_CHOICES.to_vec();
        for port in &y.out_ports {
            if !offsets.contains(&port.offset_ms) {
                offsets.push(port.offset_ms);
            }
        }
        offsets.sort_unstable();
        let offsets = offsets
            .into_iter()
            .map(|ms| {
                (
                    format!("{ms:+} ms").replace("+0", "0"),
                    Choice::ClockOffset(ms),
                )
            })
            .collect();
        let mut in_ports = vec![("None".to_string(), Choice::ClockInPort(None))];
        in_ports.extend(
            self.lists
                .midi_ports
                .iter()
                .map(|p| (p.clone(), Choice::ClockInPort(Some(p.clone())))),
        );
        if let Some(saved) = y
            .clock_in_port
            .as_ref()
            .filter(|p| !self.lists.midi_ports.contains(p))
        {
            in_ports.push((
                format!("{saved} (not found)"),
                Choice::ClockInPort(Some(saved.clone())),
            ));
        }
        vec![
            Section {
                title: "MIDI clock out",
                options: switch(Choice::ClockOut),
                chips: true,
            },
            Section {
                title: "Clock out ports",
                options: out_ports,
                chips: false,
            },
            Section {
                title: "Offset of every clock out port",
                options: offsets,
                chips: true,
            },
            Section {
                title: "While the transport is stopped",
                options: vec![
                    ("Stop sending".to_string(), Choice::ClockWhileStopped(false)),
                    ("Keep sending".to_string(), Choice::ClockWhileStopped(true)),
                ],
                chips: true,
            },
            Section {
                title: "Song position",
                options: vec![
                    ("Send position".to_string(), Choice::ClockPosition(true)),
                    ("Do not send it".to_string(), Choice::ClockPosition(false)),
                ],
                chips: true,
            },
            Section {
                title: "A locate while playing",
                options: vec![
                    (
                        "Stop, position, continue".to_string(),
                        Choice::ClockRestart(true),
                    ),
                    ("Position only".to_string(), Choice::ClockRestart(false)),
                ],
                chips: true,
            },
            Section {
                title: "MIDI clock in port",
                options: in_ports,
                chips: false,
            },
            Section {
                title: "Follow the clock in",
                options: switch(Choice::ClockFollow),
                chips: true,
            },
            Section {
                title: "Follow the tempo only",
                options: switch(Choice::ClockTempoOnly),
                chips: true,
            },
            Section {
                title: "Clock lock",
                options: ClockLock::ALL
                    .into_iter()
                    .map(|l| (l.label().to_string(), Choice::ClockLock(l)))
                    .collect(),
                chips: true,
            },
        ]
    }

    /// The Surfaces tab: the driver and the two ports. A saved port that is not plugged in is
    /// still listed (marked) so it stays selectable.
    fn surface_sections(&self) -> Vec<Section> {
        let s = &self.surface();
        let known = |id: &str| {
            atomik_midi_io::surface::DRIVERS
                .iter()
                .any(|(d, _)| *d == id)
        };
        let mut drivers = vec![("None".to_string(), Choice::SurfaceDriver(None))];
        drivers.extend(atomik_midi_io::surface::DRIVERS.iter().map(|(id, label)| {
            (
                (*label).to_string(),
                Choice::SurfaceDriver(Some((*id).to_string())),
            )
        }));
        if let Some(saved) = s.driver.as_ref().filter(|d| !known(d)) {
            let label = match crate::controller_profile::slug_of_driver(saved) {
                Some(slug) => format!("Controller profile ({slug})"),
                None => format!("{saved} (unknown driver)"),
            };
            drivers.push((label, Choice::SurfaceDriver(Some(saved.clone()))));
        }
        let ports =
            |names: &[String], saved: &Option<String>, make: fn(Option<String>) -> Choice| {
                let mut v = vec![("None".to_string(), make(None))];
                v.extend(names.iter().map(|p| (p.clone(), make(Some(p.clone())))));
                if let Some(saved) = saved.as_ref().filter(|p| !names.contains(p)) {
                    v.push((format!("{saved} (not found)"), make(Some(saved.clone()))));
                }
                v
            };
        let mut sections = vec![Section {
            title: "Control surface",
            options: drivers,
            chips: true,
        }];
        if s.is_osc() {
            // An OSC surface has a network port instead of the two MIDI ports.
            let port = |p: u16| (p.to_string(), Choice::OscPort(Some(p)));
            let mut ports = vec![(
                format!("{} (default)", crate::surface::OSC_DEFAULT_PORT),
                Choice::OscPort(None),
            )];
            ports.extend([8000, 9001, 9002, 7000, 7001].map(port));
            let reply = |p: u16| (p.to_string(), Choice::OscReplyPort(Some(p)));
            let mut replies = vec![(
                "The port the client sent from".to_string(),
                Choice::OscReplyPort(None),
            )];
            replies.extend([8000, 9000, 9001, 7001, 9002].map(reply));
            sections.push(Section {
                title: "OSC port (this computer listens here)",
                options: ports,
                chips: true,
            });
            sections.push(Section {
                title: "OSC answers go to port",
                options: replies,
                chips: true,
            });
            sections.push(Section {
                title: "OSC reachable from",
                options: vec![
                    ("This computer only".to_string(), Choice::OscLan(false)),
                    ("The local network".to_string(), Choice::OscLan(true)),
                ],
                chips: true,
            });
        } else {
            sections.push(Section {
                title: "Surface MIDI input",
                options: ports(&self.lists.midi_ports, &s.input, Choice::SurfaceInput),
                chips: false,
            });
            sections.push(Section {
                title: "Surface MIDI output",
                options: ports(&self.lists.midi_outputs, &s.output, Choice::SurfaceOutput),
                chips: false,
            });
        }
        sections.extend([
            Section {
                title: "MIDI Out device port",
                options: ports(
                    &self.lists.midi_outputs,
                    &self.draft.midi_out_port,
                    Choice::MidiOutPort,
                ),
                chips: false,
            },
            Section {
                title: "Surfaces",
                options: self.surface_list_options(),
                chips: true,
            },
            Section {
                title: "Controller profiles",
                options: self.controller_options(),
                chips: true,
            },
        ]);
        if self.edited_options().is_some() {
            sections.push(Section {
                title: "Pick up values (a knob or fader waits until it reaches the value)",
                options: vec![
                    ("Off".to_string(), Choice::ProfilePickup(false)),
                    ("On".to_string(), Choice::ProfilePickup(true)),
                ],
                chips: true,
            });
            sections.push(Section {
                title: "Keep the knob page for each device",
                options: vec![
                    ("Off".to_string(), Choice::ProfileKeepPage(false)),
                    ("On".to_string(), Choice::ProfileKeepPage(true)),
                ],
                chips: true,
            });
        }
        sections
    }

    /// The chips of the controller profiles: set one up, share the one being edited, read one.
    fn controller_options(&self) -> Vec<(String, Choice)> {
        let mut v = vec![("Set Up Controller...".to_string(), Choice::SetUpController)];
        if self.edited_profile().is_some() {
            v.push(("Export Profile...".to_string(), Choice::ExportController));
        }
        v.push(("Import Profile...".to_string(), Choice::ImportController));
        v
    }

    /// The slug of the controller profile the surface being edited runs, if it runs one.
    pub fn edited_profile(&self) -> Option<String> {
        self.surface()
            .driver
            .as_deref()
            .and_then(crate::controller_profile::slug_of_driver)
            .map(str::to_owned)
    }

    /// Adds a surface (or replaces the one of the same name) to the draft and edits it next: how a
    /// controller that was just set up appears in the tab. Nothing is applied until Apply.
    pub fn adopt_surface(&mut self, surface: SurfaceSettings) {
        match self
            .draft
            .surfaces
            .iter()
            .position(|s| s.name == surface.name)
        {
            Some(i) => {
                self.draft.surfaces[i] = surface;
                self.surface_sel = i;
            }
            None if self.draft.surfaces.len() < MAX_SURFACES => {
                self.draft.surfaces.push(surface);
                self.surface_sel = self.draft.surfaces.len() - 1;
            }
            None => {}
        }
        self.tab = Tab::Surfaces;
    }

    /// The chips of the surface list: one per surface (the one being edited is checked), then
    /// what can be done to it.
    fn surface_list_options(&self) -> Vec<(String, Choice)> {
        let mut v: Vec<(String, Choice)> = self
            .draft
            .surfaces
            .iter()
            .enumerate()
            .map(|(i, s)| (s.name.clone(), Choice::SurfaceSelect(i)))
            .collect();
        if self.draft.surfaces.len() < MAX_SURFACES {
            v.push(("Add".to_string(), Choice::SurfaceAdd));
        }
        if !self.draft.surfaces.is_empty() {
            v.push(("In use".to_string(), Choice::SurfaceUse(true)));
            v.push(("Off".to_string(), Choice::SurfaceUse(false)));
            v.push(("Remove".to_string(), Choice::SurfaceRemove));
        }
        v
    }

    /// Adds an empty surface named `Surface n` and edits it next.
    fn add_surface(&mut self) {
        if self.draft.surfaces.len() >= MAX_SURFACES {
            return;
        }
        let mut n = self.draft.surfaces.len() + 1;
        while self
            .draft
            .surfaces
            .iter()
            .any(|s| s.name == format!("Surface {n}"))
        {
            n += 1;
        }
        self.draft
            .surfaces
            .push(SurfaceSettings::named(format!("Surface {n}")));
        self.surface_sel = self.draft.surfaces.len() - 1;
    }

    /// Removes the surface being edited.
    fn remove_surface(&mut self) {
        if self.surface_sel < self.draft.surfaces.len() {
            self.draft.surfaces.remove(self.surface_sel);
        }
        self.surface_sel = self
            .surface_sel
            .min(self.draft.surfaces.len().saturating_sub(1));
    }

    fn output_devices(&self, host: HostChoice) -> Vec<String> {
        self.lists
            .hosts
            .iter()
            .filter(|h| HostChoice::from_kind(h.kind) == host)
            .flat_map(|h| h.devices.iter())
            .filter(|dev| dev.max_outputs > 0)
            .map(|dev| dev.name.clone())
            .collect()
    }

    fn input_devices(&self, host: HostChoice) -> Vec<String> {
        self.lists
            .hosts
            .iter()
            .filter(|h| HostChoice::from_kind(h.kind) == host)
            .flat_map(|h| h.devices.iter())
            .filter(|dev| dev.max_inputs > 0)
            .map(|dev| dev.name.clone())
            .collect()
    }

    /// Whether `choice` is the draft's current value.
    pub fn is_selected(&self, choice: &Choice) -> bool {
        let d = &self.draft;
        match choice {
            Choice::Host(h) => d.host == *h,
            Choice::Device(n) => d.output_device == *n,
            Choice::Input(n) => d.input_device == *n,
            Choice::RecordOffset(o) => d.record_offset_frames == *o,
            Choice::PreCount(b) => d.pre_count_bars == *b,
            Choice::Tune(c) => (d.master_tune_cents - *c).abs() < 1e-4,
            Choice::Buffer(b) => d.buffer_frames == *b && self.buffer_edit.is_none(),
            Choice::BufferField => self.buffer_edit.is_some(),
            Choice::WorkersAuto => d.workers_auto,
            Choice::MidiInput(p) => d.enabled_midi_inputs().any(|i| i.name == *p),
            Choice::MidiMappingOnly(p) => d
                .midi_inputs
                .iter()
                .any(|i| i.name == *p && i.role == MidiInputRole::Mapping),
            Choice::MidiMpe(p) => d.midi_inputs.iter().any(|i| i.name == *p && i.mpe.enabled),
            Choice::MidiOffset(p) => d
                .midi_inputs
                .iter()
                .any(|i| i.name == *p && i.offset_ms != 0),
            Choice::MidiMmc(p) => d
                .midi_inputs
                .iter()
                .any(|i| i.name == *p && i.mmc_device != crate::settings::MMC_ALL),
            Choice::MidiRouteAdd(_)
            | Choice::MidiRouteChannel(_)
            | Choice::MidiRouteDevice(_)
            | Choice::MidiRouteRemove(_) => false,
            Choice::SurfaceSelect(i) => self.surface_sel == *i,
            Choice::SurfaceAdd
            | Choice::SurfaceRemove
            | Choice::Rescan
            | Choice::SetUpController
            | Choice::ExportController
            | Choice::ImportController => false,
            Choice::ProfilePickup(on) => self.edited_options().is_some_and(|o| o.pickup == *on),
            Choice::ProfileKeepPage(on) => {
                self.edited_options().is_some_and(|o| o.keep_page == *on)
            }
            Choice::SurfaceUse(on) => self.surface().enabled == *on,
            Choice::SurfaceDriver(n) => self.surface().driver == *n,
            Choice::SurfaceInput(n) => self.surface().input == *n,
            Choice::SurfaceOutput(n) => self.surface().output == *n,
            Choice::OscPort(n) => self.surface().osc_port == *n,
            Choice::OscReplyPort(n) => self.surface().osc_reply_port == *n,
            Choice::OscLan(on) => self.surface().osc_lan == *on,
            Choice::MidiOutPort(n) => d.midi_out_port == *n,
            Choice::Workers(w) => !d.workers_auto && d.workers == *w,
            Choice::Linger(l) => d.worker_linger_spins == *l,
            Choice::LossReset(r) => d.device_loss.reset_to_default == *r,
            Choice::ClockOut(on) => d.sync.clock_out == *on,
            Choice::ClockPort(p) => d.sync.out_ports.iter().any(|o| o.name == *p),
            Choice::ClockOffset(ms) if d.sync.out_ports.is_empty() => *ms == 0,
            Choice::ClockOffset(ms) => d.sync.out_ports.iter().all(|o| o.offset_ms == *ms),
            Choice::ClockWhileStopped(on) => d.sync.send_while_stopped == *on,
            Choice::ClockPosition(on) => d.sync.send_position == *on,
            Choice::ClockRestart(on) => d.sync.restart_on_locate == *on,
            Choice::ClockInPort(n) => d.sync.clock_in_port == *n,
            Choice::ClockFollow(on) => d.sync.follow_clock == *on,
            Choice::ClockTempoOnly(on) => d.sync.follow_tempo_only == *on,
            Choice::ClockLock(l) => d.sync.clock_lock == *l,
        }
    }

    /// Makes `choice` the draft value (what a click on its option does): the audio setup panel
    /// edits its own copy of the audio settings through the same rules.
    pub fn pick(&mut self, choice: Choice) {
        self.choose(choice);
    }

    fn choose(&mut self, choice: Choice) {
        match choice {
            Choice::Host(h) => {
                let names = self.output_devices(h);
                let inputs = self.input_devices(h);
                let d = &mut self.draft;
                d.host = h;
                if d.output_device.as_ref().is_some_and(|n| !names.contains(n)) {
                    d.output_device = None;
                }
                if d.input_device.as_ref().is_some_and(|n| !inputs.contains(n)) {
                    d.input_device = None;
                }
            }
            Choice::Device(n) => self.draft.output_device = n,
            Choice::Input(n) => self.draft.input_device = n,
            Choice::RecordOffset(o) => self.draft.record_offset_frames = o,
            Choice::PreCount(b) => self.draft.pre_count_bars = b,
            Choice::Tune(c) => self.draft.master_tune_cents = c,
            Choice::Buffer(b) => {
                self.buffer_edit = None;
                self.draft.buffer_frames = b;
            }
            Choice::BufferField if self.buffer_edit.is_some() => self.commit_buffer_edit(),
            Choice::BufferField => {
                self.buffer_edit =
                    Some(TextField::new("", 4, false).with_filter(|c| c.is_ascii_digit()));
            }
            Choice::WorkersAuto => self.draft.workers_auto = true,
            Choice::MidiInput(p) => {
                let on = self.draft.enabled_midi_inputs().any(|i| i.name == p);
                self.draft.set_midi_input_enabled(&p, !on);
            }
            Choice::MidiMappingOnly(p) => {
                let role = match self.is_selected(&Choice::MidiMappingOnly(p.clone())) {
                    true => MidiInputRole::Keyboard,
                    false => MidiInputRole::Mapping,
                };
                self.draft.set_midi_input_role(&p, role);
            }
            Choice::MidiMpe(p) => self.draft.cycle_midi_input_mpe(&p),
            Choice::MidiOffset(p) => self.draft.cycle_midi_input_offset(&p),
            Choice::MidiMmc(p) => self.draft.cycle_midi_input_mmc(&p),
            Choice::MidiRouteAdd(port) => self.add_route(&port),
            Choice::MidiRouteChannel(i) => {
                if let Some(route) = self.draft.midi_routes.get_mut(i) {
                    route.channel = route.next_channel();
                }
            }
            Choice::MidiRouteDevice(i) => self.cycle_route_device(i),
            Choice::MidiRouteRemove(i) => {
                if i < self.draft.midi_routes.len() {
                    self.draft.midi_routes.remove(i);
                }
            }
            Choice::Rescan
            | Choice::SetUpController
            | Choice::ExportController
            | Choice::ImportController => {}
            Choice::ProfilePickup(on) => {
                if let Some(o) = self.edited_options_mut() {
                    o.pickup = on;
                }
            }
            Choice::ProfileKeepPage(on) => {
                if let Some(o) = self.edited_options_mut() {
                    o.keep_page = on;
                }
            }
            Choice::SurfaceSelect(i) => self.surface_sel = i,
            Choice::SurfaceAdd => self.add_surface(),
            Choice::SurfaceRemove => self.remove_surface(),
            Choice::SurfaceUse(on) => self.surface_mut().enabled = on,
            Choice::SurfaceDriver(n) => self.surface_mut().driver = n,
            Choice::SurfaceInput(n) => self.surface_mut().input = n,
            Choice::SurfaceOutput(n) => self.surface_mut().output = n,
            Choice::OscPort(n) => self.surface_mut().osc_port = n,
            Choice::OscReplyPort(n) => self.surface_mut().osc_reply_port = n,
            Choice::OscLan(on) => self.surface_mut().osc_lan = on,
            Choice::MidiOutPort(n) => self.draft.midi_out_port = n,
            Choice::Workers(w) => {
                self.draft.workers = w;
                self.draft.workers_auto = false;
            }
            Choice::Linger(l) => self.draft.worker_linger_spins = l,
            Choice::LossReset(r) => self.draft.device_loss.reset_to_default = r,
            Choice::ClockOut(on) => self.draft.sync.clock_out = on,
            Choice::ClockPort(p) => {
                let on = self.draft.sync.out_ports.iter().any(|o| o.name == p);
                self.draft.sync.set_out_port(&p, !on);
            }
            Choice::ClockOffset(ms) => {
                for port in &mut self.draft.sync.out_ports {
                    port.offset_ms = ms;
                }
            }
            Choice::ClockWhileStopped(on) => self.draft.sync.send_while_stopped = on,
            Choice::ClockPosition(on) => self.draft.sync.send_position = on,
            Choice::ClockRestart(on) => self.draft.sync.restart_on_locate = on,
            Choice::ClockInPort(n) => self.draft.sync.clock_in_port = n,
            Choice::ClockFollow(on) => self.draft.sync.follow_clock = on,
            Choice::ClockTempoOnly(on) => self.draft.sync.follow_tempo_only = on,
            Choice::ClockLock(l) => self.draft.sync.clock_lock = l,
        }
    }

    /// Adds a routing row for `port`: the first channel it has no row for, playing the first
    /// device the rack offers (nothing is added when the rack offers none).
    fn add_route(&mut self, port: &str) {
        let Some(device) = self.route_devices.first().cloned() else {
            return;
        };
        let used = |c: u8| {
            self.draft
                .midi_routes
                .iter()
                .any(|r| r.port == port && r.channel == Some(c))
        };
        let channel = (1..=16).find(|c| !used(*c));
        if channel.is_none() || self.draft.midi_routes.len() >= crate::settings::MAX_MIDI_ROUTES {
            return;
        }
        self.draft.midi_routes.push(crate::settings::MidiRoute {
            port: port.to_owned(),
            channel,
            device,
        });
    }

    /// Steps the device of routing row `i` to the next device of the rack (the first when its
    /// own is not there).
    fn cycle_route_device(&mut self, i: usize) {
        let Some(route) = self.draft.midi_routes.get_mut(i) else {
            return;
        };
        let at = self
            .route_devices
            .iter()
            .position(|d| d.eq_ignore_ascii_case(&route.device));
        let next = match at {
            Some(a) => self.route_devices.get((a + 1) % self.route_devices.len()),
            None => self.route_devices.first(),
        };
        if let Some(next) = next {
            route.device.clone_from(next);
        }
    }

    fn notes(&self) -> Vec<String> {
        self.notes_of(self.tab)
    }

    /// [`Self::notes`] of `tab`.
    fn notes_of(&self, tab: Tab) -> Vec<String> {
        if tab == Tab::Sync {
            let mut notes = vec![
                "Clock out sends 24 clocks per quarter note, Start, Stop and Continue to every port switched on."
                    .to_string(),
                "A positive offset sends the clock later, a negative one earlier; it moves every port."
                    .to_string(),
                "Following a clock: its tempo, Start, Stop, Continue and position drive the transport."
                    .to_string(),
                "The transport buttons do nothing then, the audio clips are silent and a bounce is never affected."
                    .to_string(),
                "Tempo only is for a sender of clocks with no Start: the song plays from its own position."
                    .to_string(),
                "Clock lock: how tightly the song is held to the clock; loose suits a sender that wanders."
                    .to_string(),
            ];
            notes.extend(self.lists.errors.iter().cloned());
            return notes;
        }
        if tab == Tab::Surfaces {
            let mut notes = vec![
                "A surface shows the console: its faders, V-pots, keys and displays follow it."
                    .to_string(),
                "Pick the ports of the surface itself, not the port the keyboard plays through."
                    .to_string(),
                "Surfaces: pick one to edit it; each runs its own driver on its own ports."
                    .to_string(),
                "A generic controller has no fixed layout: map its controls with MIDI Learn."
                    .to_string(),
                "A MIDI Out device without a port of its own sends to the MIDI Out device port."
                    .to_string(),
            ];
            notes.extend(self.lists.errors.iter().cloned());
            return notes;
        }
        let mut notes = vec![
            "Live MIDI notes go to the selected device (else the first device with a notes input)."
                .to_string(),
            "Every switched-on MIDI input is open at once; the list refreshes as ports come and go."
                .to_string(),
        ];
        notes.extend(self.lists.input_note.iter().cloned());
        notes.extend(self.lists.stream_notes.iter().cloned());
        notes.push(format!(
            "Buffer: click Type a size for any value from {MIN_BUFFER} to {MAX_BUFFER} frames, then press Enter."
        ));
        if self.draft.workers_auto {
            notes.push(format!(
                "Auto starts {} render workers on this machine: one per physical core, leaving the audio thread its own.",
                atomik_audio_io::auto_workers_here()
            ));
        }
        notes.push(
            "Record offset: positive places recordings earlier (added to the measured latency)."
                .to_string(),
        );
        notes.push(
            "Pre-count: bars of click before a recording starts; nothing is recorded during them."
                .to_string(),
        );
        notes.push(
            "MIDI routing: a route plays the device it names whatever is armed or selected; a channel with no route plays the selected device."
                .to_string(),
        );
        notes.push(
            "Machine control: a command addressed to a device number other than the input's is ignored; 127 means every device."
                .to_string(),
        );
        notes.extend(self.lists.errors.iter().cloned());
        notes
    }

    /// The section headers and options of `tab` laid out `inner` wide from the top of the
    /// content (y 0), and the height they take.
    #[allow(clippy::type_complexity)]
    fn place(
        &self,
        tab: Tab,
        inner: f64,
    ) -> (Vec<(f64, &'static str)>, Vec<(Rect, String, Choice)>, f64) {
        let mut headers = Vec::new();
        let mut options = Vec::new();
        let mut y = 0.0;
        for (si, section) in self.sections_of(tab).into_iter().enumerate() {
            if si > 0 {
                y += SECTION_GAP;
            }
            headers.push((y, section.title));
            y += HEADER;
            let mut x = 0.0;
            for (oi, (label, choice)) in section.options.into_iter().enumerate() {
                if section.chips {
                    let w = (text_width(&label) + 24.0).min(inner);
                    if x > 0.0 && x + w > inner {
                        x = 0.0;
                        y += ROW + GAP;
                    }
                    options.push((Rect::new(x, y, x + w, y + ROW), label, choice));
                    x += w + GAP;
                } else {
                    if oi > 0 {
                        y += GAP;
                    }
                    options.push((Rect::new(0.0, y, inner, y + ROW), label, choice));
                    y += ROW;
                }
            }
            if section.chips {
                y += ROW;
            }
        }
        (headers, options, y)
    }

    /// Lays the dialog out in a view of `view` logical size.
    pub fn layout(&self, view: Size) -> DialogLayout {
        let notes = self.notes();
        let notes_h = notes.len() as f64 * NOTE_LINE + 6.0;
        let fixed = self.prefs.is_some().then(|| self.panel(view));
        let width = fixed.map_or_else(|| (view.width - 32.0).clamp(240.0, 640.0), |p| p.width());
        let inner = width - 2.0 * PAD;
        let (headers, options, y) = self.place(self.tab, inner);
        let content_height = y;
        let panel = fixed.unwrap_or_else(|| {
            let height = (TITLE + content_height + notes_h + FOOTER).min(view.height - 32.0);
            let x0 = ((view.width - width) / 2.0).max(0.0);
            let y0 = ((view.height - height) / 2.0).max(0.0);
            Rect::new(x0, y0, x0 + width, y0 + height)
        });
        let (x0, y0) = (panel.x0, panel.y0);
        let content = Rect::new(
            x0 + PAD,
            y0 + TITLE,
            x0 + PAD + inner,
            (panel.y1 - FOOTER - notes_h).max(y0 + TITLE),
        );
        let max_scroll = (content_height - content.height()).max(0.0);
        let scroll = self.scroll.clamp(0.0, max_scroll);
        let shift = |r: Rect| r + Vec2::new(content.x0, content.y0 - scroll);
        let by = panel.y1 - FOOTER + 12.0;
        let apply = Rect::new(panel.x1 - PAD - 96.0, by, panel.x1 - PAD, by + 28.0);
        let cancel = Rect::new(apply.x0 - 8.0 - 96.0, by, apply.x0 - 8.0, by + 28.0);
        DialogLayout {
            panel,
            content,
            headers: headers
                .into_iter()
                .map(|(y, t)| (shift(Rect::new(0.0, y, inner, y + HEADER)), t))
                .collect(),
            options: options
                .into_iter()
                .map(|(r, l, c)| (shift(r), l, c))
                .collect(),
            notes: notes
                .into_iter()
                .enumerate()
                .map(|(i, n)| {
                    (
                        Point::new(content.x0, content.y1 + 18.0 + i as f64 * NOTE_LINE),
                        n,
                    )
                })
                .collect(),
            apply,
            cancel,
            tabs: self.tab_rects(panel),
            content_height,
        }
    }

    /// Handles an event (logical window coordinates). The dialog is modal: every event is
    /// consumed.
    pub fn handle(&mut self, event: &UiEvent, view: Size) -> DialogOutcome {
        if self.prefs.is_some() {
            if let UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } = event
                && let Some((_, tab)) = self
                    .tab_rects(self.panel(view))
                    .into_iter()
                    .find(|(r, _)| r.contains(*pos))
                && !self.keyboard().is_some_and(KeyboardTab::has_conflict)
            {
                self.tab = tab;
                return DialogOutcome::Open;
            }
            if !matches!(self.tab, Tab::Audio | Tab::Surfaces | Tab::Sync) {
                return self.handle_preferences(event, view);
            }
        }
        if self.buffer_edit.is_some()
            && let UiEvent::Key {
                key,
                modifiers,
                pressed: true,
            } = event
        {
            self.buffer_key(key, *modifiers);
            return DialogOutcome::Open;
        }
        match event {
            UiEvent::Key {
                key, pressed: true, ..
            } => match key {
                Key::Escape => return DialogOutcome::Cancel,
                Key::Enter => return DialogOutcome::Apply(self.draft.clone().sanitized()),
                _ => {}
            },
            UiEvent::PointerMove { pos, .. } => self.hover = Some(*pos),
            UiEvent::PointerLeave => self.hover = None,
            UiEvent::Wheel { delta, .. } => {
                let l = self.layout(view);
                let max = (l.content_height - l.content.height()).max(0.0);
                self.scroll = (self.scroll - delta.y * SCROLL_STEP).clamp(0.0, max);
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                modifiers,
                clicks,
            } => {
                let l = self.layout(view);
                let hit = l
                    .options
                    .into_iter()
                    .find(|(r, ..)| r.contains(*pos))
                    .map(|(_, _, choice)| choice)
                    .filter(|_| l.content.contains(*pos));
                // A click on the field being typed in places the caret.
                if hit == Some(Choice::BufferField)
                    && let Some(field) = &mut self.buffer_edit
                {
                    field.press(*pos, *clicks, modifiers.shift);
                    return DialogOutcome::Open;
                }
                // A click anywhere but on the field ends the typing and keeps the size.
                if hit != Some(Choice::BufferField) {
                    self.commit_buffer_edit();
                }
                if l.apply.contains(*pos) {
                    return DialogOutcome::Apply(self.draft.clone().sanitized());
                }
                if l.cancel.contains(*pos) {
                    return DialogOutcome::Cancel;
                }
                match hit {
                    Some(Choice::Rescan) => return DialogOutcome::Rescan,
                    Some(Choice::SetUpController) => return DialogOutcome::SetUpController,
                    Some(Choice::ExportController) => return DialogOutcome::ExportController,
                    Some(Choice::ImportController) => return DialogOutcome::ImportController,
                    Some(choice) => self.choose(choice),
                    None => {}
                }
            }
            _ => {}
        }
        DialogOutcome::Open
    }

    fn handle_preferences(&mut self, event: &UiEvent, view: Size) -> DialogOutcome {
        let panel = self.panel(view);
        let (apply, cancel) = self.buttons(view);
        let blocked = self.keyboard().is_some_and(KeyboardTab::has_conflict);
        if let UiEvent::PointerDown {
            pos,
            button: PointerButton::Primary,
            ..
        } = event
            && !blocked
        {
            if apply.contains(*pos) {
                return DialogOutcome::Apply(self.draft.clone().sanitized());
            }
            if cancel.contains(*pos) {
                return DialogOutcome::Cancel;
            }
        }
        let tab = self.tab;
        let Some(prefs) = &mut self.prefs else {
            return DialogOutcome::Open;
        };
        let out = match tab {
            Tab::Keyboard => prefs.keyboard.handle(event, panel),
            Tab::Workflow => prefs.workflow.handle(event, panel),
            Tab::Interface => {
                let before = prefs.interface.prefs().theme;
                let out = prefs.interface.handle(event, panel);
                // Stepping the theme row goes back to the Dark, Light and System choices.
                if prefs.interface.prefs().theme != before {
                    prefs.theme_id.clear();
                    prefs.interface.set_custom(None);
                    prefs.themes.set_active(crate::themes::active_id(
                        "",
                        prefs.interface.prefs().theme,
                        prefs.system_dark,
                    ));
                }
                out
            }
            Tab::Video => prefs.video.handle(event, panel),
            Tab::Backup => prefs.backup.handle(event, panel),
            Tab::Camera => prefs.camera.handle(event, panel),
            Tab::Themes => prefs.themes.handle(event, panel),
            Tab::Assistant => prefs.assistant.handle(event, panel),
            Tab::Audio | Tab::Surfaces | Tab::Sync => TabOutcome::Open,
        };
        match out {
            TabOutcome::Open => DialogOutcome::Open,
            TabOutcome::Apply => DialogOutcome::Apply(self.draft.clone().sanitized()),
            TabOutcome::Cancel => DialogOutcome::Cancel,
            TabOutcome::Export => DialogOutcome::ExportKeymap,
            TabOutcome::Import => DialogOutcome::ImportKeymap,
            TabOutcome::PickLibraryFolder => DialogOutcome::PickLibraryFolder,
            TabOutcome::PickScratchFolder => DialogOutcome::PickScratchFolder,
            TabOutcome::PickFfmpegFolder => DialogOutcome::PickFfmpegFolder,
            TabOutcome::PickBackupFolder => DialogOutcome::PickBackupFolder,
            TabOutcome::Assistant(action) => DialogOutcome::Assistant(action),
            TabOutcome::ListCameras => DialogOutcome::ListCameras,
            TabOutcome::DeleteCameraModels => DialogOutcome::DeleteCameraModels,
            TabOutcome::CalibrateCamera => {
                DialogOutcome::CalibrateCamera(self.draft.clone().sanitized())
            }
            TabOutcome::Theme(action) => {
                if let ThemeAction::Use(id) = &action {
                    self.use_theme(id);
                }
                DialogOutcome::Theme(action)
            }
        }
    }

    /// Paints the dimmed backdrop and the dialog (logical units).
    pub fn paint(&self, canvas: &mut dyn Canvas, theme: &Theme, view: Size) {
        let l = self.layout(view);
        let panel_rect = self.panel(view);
        canvas.fill_with(
            Rect::from_origin_size(Point::ZERO, view),
            Color::from_rgba8(0, 0, 0, 140),
        );
        let card = if self.prefs.is_some() {
            Rect::new(
                panel_rect.x0 - SIDEBAR,
                panel_rect.y0,
                panel_rect.x1,
                panel_rect.y1,
            )
        } else {
            panel_rect
        };
        let panel = RoundedRect::from_rect(card, 10.0);
        canvas.fill_with(panel, theme.browser_bg);
        if self.prefs.is_some() {
            // The sidebar: a darker column with the dialog's heading.
            let side = Rect::new(card.x0, card.y0, panel_rect.x0, card.y1);
            canvas.fill_with(
                RoundedRect::from_rect(side, (10.0, 0.0, 0.0, 10.0)),
                theme.background,
            );
            canvas.stroke_with(
                vello::kurbo::Line::new(
                    Point::new(panel_rect.x0 + 0.5, card.y0),
                    Point::new(panel_rect.x0 + 0.5, card.y1),
                ),
                1.0,
                theme.section_line,
            );
            canvas.text(
                &TextRun::new(
                    "Settings",
                    Point::new(card.x0 + 18.0, card.y0 + 28.0),
                    16.0,
                    theme.text,
                )
                .weight(600),
            );
        }
        canvas.stroke_with(panel, 1.0, theme.section_line);
        canvas.text(
            &TextRun::new(
                self.tab.title(),
                Point::new(panel_rect.x0 + PAD, panel_rect.y0 + 28.0),
                16.0,
                theme.text,
            )
            .weight(600),
        );
        for (r, tab) in self.tab_rects(panel_rect) {
            let shape = RoundedRect::from_rect(r, 5.0);
            if tab == self.tab {
                canvas.fill_with(shape, theme.selection);
            } else if self.hover.is_some_and(|p| r.contains(p)) {
                canvas.fill_with(shape, theme.browser_row);
            }
            canvas.text(&TextRun::new(
                tab.label(),
                Point::new(r.x0 + 12.0, r.y0 + 19.5),
                TAB_FONT,
                theme.text,
            ));
        }
        match (self.tab, &self.prefs) {
            (Tab::Keyboard, Some(p)) => {
                p.keyboard.paint(canvas, theme, panel_rect);
                self.paint_buttons(canvas, theme, panel_rect);
                return;
            }
            (Tab::Workflow, Some(p)) => {
                p.workflow.paint(canvas, theme, panel_rect);
                self.paint_buttons(canvas, theme, panel_rect);
                return;
            }
            (Tab::Interface, Some(p)) => {
                p.interface.paint(canvas, theme, panel_rect);
                self.paint_buttons(canvas, theme, panel_rect);
                return;
            }
            (Tab::Video, Some(p)) => {
                p.video.paint(canvas, theme, panel_rect);
                self.paint_buttons(canvas, theme, panel_rect);
                return;
            }
            (Tab::Backup, Some(p)) => {
                p.backup.paint(canvas, theme, panel_rect);
                self.paint_buttons(canvas, theme, panel_rect);
                return;
            }
            (Tab::Camera, Some(p)) => {
                p.camera.paint(canvas, theme, panel_rect);
                self.paint_buttons(canvas, theme, panel_rect);
                return;
            }
            (Tab::Themes, Some(p)) => {
                p.themes.paint(canvas, theme, panel_rect);
                self.paint_buttons(canvas, theme, panel_rect);
                return;
            }
            (Tab::Assistant, Some(p)) => {
                p.assistant.paint(canvas, theme, panel_rect);
                self.paint_buttons(canvas, theme, panel_rect);
                return;
            }
            _ => {}
        }
        canvas.push_clip(&l.content.into());
        for (r, title) in &l.headers {
            canvas.text(
                &TextRun::new(
                    *title,
                    Point::new(r.x0, r.y0 + 17.0),
                    12.0,
                    theme.text_muted,
                )
                .weight(600),
            );
        }
        for (r, label, choice) in &l.options {
            let selected = self.is_selected(choice);
            let hovered = self
                .hover
                .is_some_and(|p| r.contains(p) && l.content.contains(p));
            let chip = matches!(
                choice,
                Choice::Host(_)
                    | Choice::Buffer(_)
                    | Choice::BufferField
                    | Choice::WorkersAuto
                    | Choice::Workers(_)
                    | Choice::Linger(_)
                    | Choice::RecordOffset(_)
                    | Choice::PreCount(_)
                    | Choice::Tune(_)
            );
            let shape = RoundedRect::from_rect(*r, 5.0);
            if selected {
                canvas.fill_with(shape, theme.selection);
            } else if hovered {
                canvas.fill_with(shape, theme.browser_row);
            }
            if chip
                && *choice == Choice::BufferField
                && let Some(field) = &self.buffer_edit
            {
                canvas.stroke_with(shape, 1.0, theme.focus);
                let colors = FieldColors {
                    text: theme.text,
                    caret: theme.text,
                    selection: theme.focus.with_alpha(0.35),
                };
                field.paint(canvas, *r, 13.0, 22.0, colors, true);
            } else if chip {
                canvas.stroke_with(shape, 1.0, theme.section_line);
                canvas.text(
                    &TextRun::new(
                        label.clone(),
                        Point::new(r.center().x, r.y0 + 16.5),
                        13.0,
                        theme.text,
                    )
                    .align(Align::Center),
                );
            } else {
                let c = Point::new(r.x0 + 12.0, r.center().y);
                if matches!(
                    choice,
                    Choice::MidiInput(_)
                        | Choice::MidiMappingOnly(_)
                        | Choice::MidiMpe(_)
                        | Choice::MidiOffset(_)
                        | Choice::MidiMmc(_)
                ) {
                    // Several can be on at once: a square box, not a radio dot.
                    let b = Rect::new(c.x - 5.0, c.y - 5.0, c.x + 5.0, c.y + 5.0);
                    canvas.stroke_with(RoundedRect::from_rect(b, 1.5), 1.2, theme.text_muted);
                    if selected {
                        canvas.fill_with(b.inset(-2.5), theme.text);
                    }
                } else {
                    canvas.stroke_with(Circle::new(c, 5.0), 1.2, theme.text_muted);
                    if selected {
                        canvas.fill_with(Circle::new(c, 2.8), theme.text);
                    }
                }
                canvas.text(&TextRun::new(
                    label.clone(),
                    Point::new(r.x0 + 26.0, r.y0 + 16.5),
                    13.0,
                    theme.text,
                ));
            }
        }
        canvas.pop_clip();
        for (p, note) in &l.notes {
            canvas.text(&TextRun::new(note.clone(), *p, 11.5, theme.text_muted));
        }
        for (r, label, primary) in [(l.cancel, "Cancel", false), (l.apply, "Apply", true)] {
            Self::paint_button(canvas, theme, r, label, primary);
        }
    }

    fn paint_buttons(&self, canvas: &mut dyn Canvas, theme: &Theme, panel: Rect) {
        let by = panel.y1 - FOOTER + 12.0;
        let apply = Rect::new(panel.x1 - PAD - 96.0, by, panel.x1 - PAD, by + 28.0);
        let cancel = Rect::new(apply.x0 - 8.0 - 96.0, by, apply.x0 - 8.0, by + 28.0);
        for (r, label, primary) in [(cancel, "Cancel", false), (apply, "Apply", true)] {
            Self::paint_button(canvas, theme, r, label, primary);
        }
    }

    fn paint_button(canvas: &mut dyn Canvas, theme: &Theme, r: Rect, label: &str, primary: bool) {
        let shape = RoundedRect::from_rect(r, 6.0);
        canvas.fill_with(
            shape,
            if primary {
                theme.focus
            } else {
                theme.browser_row
            },
        );
        canvas.text(
            &TextRun::new(
                label,
                Point::new(r.center().x, r.y0 + 18.5),
                13.0,
                if primary {
                    theme.background
                } else {
                    theme.text
                },
            )
            .align(Align::Center)
            .weight(600),
        );
    }
}

const HEADER: f64 = 24.0;
const ROW: f64 = 24.0;
const GAP: f64 = 6.0;
const SECTION_GAP: f64 = 12.0;
const NOTE_LINE: f64 = 16.0;
const SCROLL_STEP: f64 = 40.0;

#[cfg(test)]
#[path = "settings_dialog_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "settings_tabs_tests.rs"]
mod tab_tests;
