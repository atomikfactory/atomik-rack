//! Plain data the app feeds to the plugin views.
//!
//! `atomik-ui` depends on neither the plugin host nor a backend: the app converts its
//! `PluginCatalog`, `PluginSettings`, `ScanProgress` and manager state into these structs and
//! hands them to [`crate::RackView`], [`crate::PluginSettingsView`], [`crate::PluginParamsView`]
//! and [`crate::PluginBannerView`]. Everything here is cloneable and comparable so a view can
//! tell whether anything changed.

use atomik_device_sdk::{PluginCategory, PluginFormat, PluginKindHint, PluginLayout, PluginRef};

/// The help line of the parameter pane: what undo covers.
pub const PARAMS_HELP: &str = "Undo covers parameter edits, one gesture each. A patch or preset change made inside the plugin's own window is not undoable.";

/// Index of the state in a plugin device's meter values (0 running, 1 sleeping, 2 stopped, 3
/// failed, 4 restarting, 5 crashed).
pub const METER_STATE: usize = 2;
/// Index of the reported latency (frames) in a plugin device's meter values.
pub const METER_LATENCY: usize = 3;
/// Index of the dropped-event count in a plugin device's meter values.
pub const METER_DROPPED: usize = 4;

/// Meter state value of a failed plugin device.
pub const STATE_FAILED: f32 = 3.0;
/// Meter state value of a plugin device whose process is gone (sandbox).
pub const STATE_CRASHED: f32 = 5.0;

/// The short badge of a format.
pub fn format_badge(format: PluginFormat) -> &'static str {
    match format {
        PluginFormat::Clap => "CLAP",
        PluginFormat::Vst3 => "VST3",
    }
}

/// The badge of a format with the ARA mark after it for a plugin that has an ARA side
/// (`VST3 ARA`): what the plugin lists show where they show a format.
pub fn badge_with_ara(format: PluginFormat, ara: bool) -> String {
    if ara {
        format!("{} ARA", format_badge(format))
    } else {
        format_badge(format).to_owned()
    }
}

/// Whether a plugin can be used (mirror of the host's `PluginStatus`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginEntryStatus {
    /// Usable.
    Ok,
    /// Listed but cannot be hosted (the reason).
    Unsupported(String),
    /// The user disabled it.
    Disabled,
    /// Found but unusable (the reason).
    Failed(String),
    /// The plugin's process ended on its own while it was in use (the reason); RETRY clears it.
    Crashed(String),
    /// It crashed or failed to load three times in a row and is hidden until TRY AGAIN; a
    /// project that uses it does not load it until the user says so. The reason (the last
    /// failure; empty when it is not known).
    Quarantined(String),
}

impl PluginEntryStatus {
    /// The status word of the settings list.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Ok => "ENABLED",
            Self::Unsupported(_) => "UNSUPPORTED",
            Self::Disabled => "DISABLED",
            Self::Failed(_) => "COULD NOT LOAD",
            Self::Crashed(_) => "CRASHED",
            Self::Quarantined(_) => "QUARANTINED",
        }
    }

    /// The reason, for the states that have one.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Unsupported(r) | Self::Failed(r) | Self::Crashed(r) => Some(r),
            Self::Quarantined(r) if !r.is_empty() => Some(r),
            _ => None,
        }
    }
}

/// What the user marked on a plugin: a star and tags (the plugin manager sets them, the browser
/// reads them).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginMarks {
    /// The plugin has a star: it is listed first.
    pub favourite: bool,
    /// The user's tags, in the order they were added.
    pub tags: Vec<String>,
}

impl PluginMarks {
    /// Whether one of the tags starts with `prefix` (ignoring case).
    pub fn has_tag_with(&self, prefix: &str) -> bool {
        let p = prefix.trim().to_lowercase();
        !p.is_empty() && self.tags.iter().any(|t| t.to_lowercase().starts_with(&p))
    }
}

/// One installed plugin as the browser and the settings list show it (mirror of the host's
/// `PluginEntry`).
#[derive(Debug, Clone, PartialEq)]
pub struct PluginEntryInfo {
    /// Format and id.
    pub plugin: PluginRef,
    /// Display name.
    pub name: String,
    /// Vendor.
    pub vendor: String,
    /// Version text.
    pub version: String,
    /// Instrument, effect or note effect.
    pub kind: PluginKindHint,
    /// What the plugin declares it is (an analyser, a reverb, ...).
    pub category: PluginCategory,
    /// Usable or why not.
    pub status: PluginEntryStatus,
    /// The file that holds it (shown, never used by the UI).
    pub path: Option<String>,
    /// The scanned layout: what `PluginCommand::Add` and `Relink` carry. Shared with the
    /// catalog entry it comes from, so the rows of a large catalog hold no copy of the tables.
    pub layout: std::sync::Arc<PluginLayout>,
    /// The user's star and tags.
    pub marks: PluginMarks,
    /// The plugin has an ARA side: its clips can be edited from the audio clip menus.
    pub ara: bool,
}

impl PluginEntryInfo {
    /// The registry type id.
    pub fn type_id(&self) -> String {
        self.plugin.type_id()
    }

    /// The row text of the browser: `name (vendor)`.
    pub fn title(&self) -> String {
        if self.vendor.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.vendor)
        }
    }

    /// Case-insensitive match on name, vendor, format badge (`clap`, `vst3`), `ara` for a plugin
    /// with an ARA side, and tags; an empty
    /// query matches everything. A query that starts with `#` is a tag filter: it matches the
    /// plugins that have a tag starting with the rest.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if let Some(tag) = q.strip_prefix('#') {
            return self.marks.has_tag_with(tag);
        }
        q.is_empty()
            || self.name.to_lowercase().contains(&q)
            || self.vendor.to_lowercase().contains(&q)
            || format_badge(self.plugin.format).to_lowercase().contains(&q)
            || (self.ara && q == "ara")
            || self
                .marks
                .tags
                .iter()
                .any(|t| t.to_lowercase().contains(&q))
    }
}

/// A plugin file that failed to scan (the blacklist).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedFileInfo {
    /// The file.
    pub path: String,
    /// Why it was blacklisted.
    pub reason: String,
}

/// What the app knows about the live instance behind a plugin device (not in the document).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginDeviceStatus {
    /// The plugin has an editor window (OPEN GUI is shown only then).
    pub has_editor: bool,
    /// The plugin is not installed or not loadable: the device is a stand-in. The reason.
    pub missing: Option<String>,
    /// The instance failed (error status, non-finite output, failed restore). The reason.
    pub failed: Option<String>,
    /// The plugin's process ended (sandbox): the reason, the exit code or signal and the last
    /// lines it wrote. RELOAD creates a new instance.
    pub crashed: Option<String>,
    /// The plugin's process is alive but its main thread did not answer a call in time (sandbox):
    /// the name of the call. The app stopped waiting for it and asks it no more until it answers,
    /// its audio keeps running; RELOAD stops it and creates a new instance.
    pub not_responding: Option<String>,
    /// The plugin is quarantined, so the project did not load it: the reason (empty when it is
    /// not known). LOAD ANYWAY (the RELOAD button) loads it.
    pub quarantined: Option<String>,
    /// The instance is being created (SKIP stops it).
    pub loading: bool,
    /// The user skipped the creation: the device is a stand-in with its saved state, nothing
    /// crashed. RELOAD creates the plugin.
    pub skipped: bool,
    /// The instance waits for the audio engine (audio is off): the reason. The editor and the
    /// params work; the device makes no sound until audio runs.
    pub waiting: Option<String>,
    /// The plugin's state is over a size cap and cannot be stored: the size and the limit, in
    /// bytes. The plugin runs fine (this is not a state word); the project keeps the last state
    /// that fitted until a capture fits again.
    pub state_too_large: Option<(u64, u64)>,
}

/// How a scan walks the files (mirror of the host's `RescanMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginRescan {
    /// New and changed files.
    Incremental,
    /// Every file.
    Full,
    /// The blacklisted files, plus whatever an incremental scan finds.
    FailedOnly,
}

/// Progress of a running scan (`ScanProgress::snapshot`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanProgressInfo {
    /// Files done.
    pub done: usize,
    /// Files in the scan.
    pub total: usize,
}

/// A plugin row of the settings list.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsPluginRow {
    /// Format and id.
    pub plugin: PluginRef,
    /// Name.
    pub name: String,
    /// Vendor.
    pub vendor: String,
    /// Version.
    pub version: String,
    /// Usable or why not. A user-disabled plugin is `Disabled`.
    pub status: PluginEntryStatus,
}

/// Everything the Plugins section of the settings dialog shows.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginSettingsData {
    /// Third-party plugins are enabled.
    pub enabled: bool,
    /// The folders the user added.
    pub extra_paths: Vec<String>,
    /// Scan timeout per file, seconds.
    pub timeout_secs: u32,
    /// The found plugins.
    pub plugins: Vec<SettingsPluginRow>,
    /// The blacklist.
    pub failed: Vec<FailedFileInfo>,
    /// A scan is running, with its progress.
    pub scan: Option<ScanProgressInfo>,
    /// A scanner program can be run (false: the view says so, persistently, and SCAN does nothing).
    pub scanner_available: bool,
    /// The summary line of the last finished scan (shown while no scan runs).
    pub last_scan: Option<String>,
    /// The bounded plugin log, oldest first.
    pub log: Vec<String>,
    /// Plugins run in a separate process (a change applies after a restart of the app).
    pub sandbox: bool,
    /// Plugins run in a separate process right now (false: inside the app, whatever the switch
    /// says: the sandbox could not start).
    pub running_sandboxed: bool,
    /// How sandboxed plugins share child processes (applies to plugins loaded after a change).
    pub process: PluginProcessMode,
    /// Where sandboxed plugin editors open.
    pub editor_home: PluginEditorHome,
    /// Editors can be shown inside the app window here (Windows and X11, not macOS or Wayland).
    pub docking_available: bool,
    /// An ARA plugin may start, stop and move the transport.
    pub ara_transport: bool,
}

impl Default for PluginSettingsData {
    fn default() -> Self {
        Self {
            enabled: false,
            extra_paths: Vec::new(),
            timeout_secs: 30,
            plugins: Vec::new(),
            failed: Vec::new(),
            scan: None,
            scanner_available: true,
            last_scan: None,
            log: Vec::new(),
            sandbox: true,
            running_sandboxed: true,
            process: PluginProcessMode::default(),
            editor_home: PluginEditorHome::default(),
            docking_available: true,
            ara_transport: true,
        }
    }
}

/// Shortest and longest scan timeout the settings stepper offers.
pub const MIN_TIMEOUT_SECS: u32 = 5;
/// See [`MIN_TIMEOUT_SECS`].
pub const MAX_TIMEOUT_SECS: u32 = 300;

/// What the Plugins section of the settings dialog asks the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginSettingsAction {
    /// Switch plugins on or off.
    SetEnabled {
        /// The new setting.
        enabled: bool,
    },
    /// Show the folder dialog and add the folder to the search paths.
    AddFolderDialog,
    /// Remove a folder from the search paths.
    RemoveFolder(String),
    /// Start a scan.
    Scan(PluginRescan),
    /// Cancel the running scan.
    CancelScan,
    /// Set the scan timeout (seconds, 5 to 300).
    SetTimeout(u32),
    /// Run plugins in a separate process (applies after a restart of the app).
    SetSandbox(bool),
    /// Choose how sandboxed plugins share child processes (applies to plugins loaded after).
    SetProcessMode(PluginProcessMode),
    /// Choose where sandboxed plugin editors open (the choice is kept where the editors cannot
    /// be docked, and has no effect there).
    SetEditorHome(PluginEditorHome),
    /// Let ARA plugins control the transport, or not.
    SetAraTransport(bool),
    /// Disable or enable one plugin (type id).
    SetPluginDisabled {
        /// The type id (`clap.<id>`).
        type_id: String,
        /// The new setting.
        disabled: bool,
    },
    /// Take one failed file off the blacklist and scan it again.
    RetryFile(String),
    /// Scan one file that timed out again with no time limit (it stays on the blacklist unless it
    /// scans; CANCEL stops it).
    RetryFileNoLimit(String),
    /// Clear the CRASHED mark of one plugin (type id) so it is used again as any other.
    RetryPlugin(String),
}

/// How sandboxed plugins share child processes (mirror of the host's `ProcessMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginProcessMode {
    /// Every instance has a child of its own.
    #[default]
    PerPlugin,
    /// The instances of one plugin file share a child.
    PerFile,
    /// Every sandboxed instance shares one child.
    Shared,
}

impl PluginProcessMode {
    /// The next mode, wrapping around.
    pub fn next(self) -> Self {
        match self {
            Self::PerPlugin => Self::PerFile,
            Self::PerFile => Self::Shared,
            Self::Shared => Self::PerPlugin,
        }
    }
}

/// Where sandboxed plugin editors open (mirror of the host's `EditorHome`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginEditorHome {
    /// Every editor has a window of its own.
    #[default]
    OwnWindow,
    /// Editors sit inside the app window.
    InApp,
}

impl PluginEditorHome {
    /// The other choice.
    pub fn next(self) -> Self {
        match self {
            Self::OwnWindow => Self::InApp,
            Self::InApp => Self::OwnWindow,
        }
    }
}

/// What one plugin asks of the process setting (mirror of the host's `ProcessChoice`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginProcessChoice {
    /// Whatever the setting says.
    #[default]
    Default,
    /// A child of its own.
    Own,
    /// The shared child.
    Shared,
}

impl PluginProcessChoice {
    /// The next choice, wrapping around.
    pub fn next(self) -> Self {
        match self {
            Self::Default => Self::Own,
            Self::Own => Self::Shared,
            Self::Shared => Self::Default,
        }
    }
}

/// What the project banner asks the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginBannerAction {
    /// "This project uses N third-party plugins": LOAD (turns plugins on if they are off).
    Load,
    /// OPEN WITHOUT: keep the stand-ins.
    OpenWithout,
    /// After an unclean exit: DISABLE the plugins that were loaded (blacklist them).
    DisableCrashed,
    /// After an unclean exit: KEEP them.
    KeepCrashed,
    /// After an unclean exit: open the newest recovery snapshot.
    OpenRecovery,
    /// After an unclean exit: REPORT opens the problem form of the project in the browser, filled
    /// with the crash reason. The person submits it; nothing is sent by the program.
    ReportCrash,
    /// After a contained internal error: SAVE the project (the shell runs File > Save).
    SaveProject,
    /// After a contained internal error: DISMISS the notice.
    DismissError,
    /// While a save waits for ARA renders: SAVE NOW, with the renders as they are.
    SaveNow,
}

/// One preset of a plugin as the parameter pane lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetItem {
    /// The id the app loads it by.
    pub id: String,
    /// The name to show.
    pub name: String,
    /// The folder or program list it belongs to (empty for none).
    pub group: String,
}

/// True when the reason a file is on the blacklist says it ran out of time (a timeout, as
/// opposed to a crash or an error): only then is a scan with no time limit offered. Mirror of the
/// host's `is_timeout_reason`, pinned by a test.
pub fn is_timeout_reason(reason: &str) -> bool {
    reason.starts_with("did not finish within ")
}
