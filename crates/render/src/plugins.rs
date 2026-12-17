//! Third-party plugins in a bounce, and the glue the app shares.
//!
//! [`PluginHost`] is the one object that turns the scan cache into usable device types and
//! plugin instances: it owns the [`PluginManager`] (with the CLAP and VST3 backends), the
//! [`PluginCatalog`] built from the cache and the user's settings, and registers every usable
//! plugin in a [`Registry`]. The bounce ([`crate::project::render_doc_with`]) and the app use the
//! same type, so both build plugin devices through the same provider.
//!
//! Nothing here loads a plugin file until an instance is created: the catalog is built from the
//! cache alone.
//!
//! **Determinism.** A bounce gives a plugin the same inputs for any host block size and
//! worker count; the output is bit-identical only for plugins that are deterministic functions of
//! those inputs (the in-repo test plugins are). [`determinism_note`] is the line the CLI prints.

use atomik_device_sdk::{PluginFormat, PluginParamInfo, PluginRef, Registry, RunMode};
use atomik_plugin_ara::{
    AraError, AraOpenConfig, AraOpener, AraOpening, LocalAraOpener, SourceOpener,
};
use atomik_plugin_clap::ClapBackend;
use atomik_plugin_host::{
    AraFactoryHandle, BackendError, CachedFile, FileStamp, HostHandle, InstantiateOptions,
    LoadStatus, ManagerEvent, PendingInstance, PluginBackend, PluginCache, PluginCatalog,
    PluginInstance, PluginManager, PluginSettings, ProcessChoice, ProcessMode, RegisterReport,
    SCANNER_VERSION, ScannedPlugin, mark_main_thread,
};
use atomik_plugin_sandbox::{HostCommand, SandboxBackend, SandboxConfig};
use atomik_plugin_vst3::Vst3Backend;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

mod facade;

/// What a bounce does with a plugin the machine does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MissingPlugins {
    /// The bounce fails with an error that names the plugin (the default).
    #[default]
    Error,
    /// The device is built from the project's saved layout: silent for an instrument, the dry
    /// input for an effect.
    StandIn,
}

/// A backend shared between the manager (which instantiates) and the host (which tells it where
/// the files are, from the cache, without loading them).
struct Shared<B>(Arc<B>);

impl<B: PluginBackend> PluginBackend for Shared<B> {
    fn format(&self) -> PluginFormat {
        self.0.format()
    }

    fn isolates_crashes(&self) -> bool {
        self.0.isolates_crashes()
    }

    fn scan_file(&self, path: &Path) -> Result<Vec<ScannedPlugin>, BackendError> {
        self.0.scan_file(path)
    }

    fn instantiate(
        &self,
        plugin: &PluginRef,
        host: HostHandle,
    ) -> Result<Box<dyn PluginInstance>, BackendError> {
        self.0.instantiate(plugin, host)
    }

    fn instantiate_with(
        &self,
        plugin: &PluginRef,
        host: HostHandle,
        options: InstantiateOptions,
    ) -> Result<Box<dyn PluginInstance>, BackendError> {
        self.0.instantiate_with(plugin, host, options)
    }

    fn open_ara_factory(&self, plugin: &PluginRef) -> Result<AraFactoryHandle, BackendError> {
        self.0.open_ara_factory(plugin)
    }

    fn begin_instantiate_with(
        &self,
        plugin: &PluginRef,
        host: HostHandle,
        options: InstantiateOptions,
    ) -> Result<Option<Box<dyn PendingInstance>>, BackendError> {
        self.0.begin_instantiate_with(plugin, host, options)
    }
}

/// The plugin format of a file, from its extension (`.vst3` files and bundles are VST3, anything
/// else is CLAP).
pub fn format_of_file(path: &Path) -> PluginFormat {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("vst3"))
    {
        PluginFormat::Vst3
    } else {
        PluginFormat::Clap
    }
}

/// The file name of the sandbox child program on this OS.
pub fn host_program_name() -> &'static str {
    if cfg!(windows) {
        "atomik-plugin-host.exe"
    } else {
        "atomik-plugin-host"
    }
}

/// The sandbox child program beside the executable `exe`, when it is there.
pub fn locate_host_program(exe: &Path) -> Option<PathBuf> {
    let path = exe.parent()?.join(host_program_name());
    path.is_file().then_some(path)
}

/// Where plugin instances run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginIsolation {
    /// In this process, through the CLAP and VST3 backends.
    InProcess,
    /// Each instance in its own child process, started with this command.
    Sandbox {
        /// How to start a child.
        command: HostCommand,
        /// The host is a bounce (`atomik-render`), not the live app: every batch waits for the
        /// child, whatever mode the plugin is told.
        bounce: bool,
    },
}

impl PluginIsolation {
    /// True when instances run in child processes.
    pub fn is_sandboxed(&self) -> bool {
        matches!(self, Self::Sandbox { .. })
    }
}

/// The sandbox configuration of a host: the default timeouts, and whether it is a bounce.
pub fn sandbox_config(command: HostCommand, bounce: bool) -> SandboxConfig {
    SandboxConfig {
        bounce,
        ..SandboxConfig::new(command)
    }
}

/// Decides where plugins run: in child processes started with `command` when `sandbox` is on
/// (the setting or `--plugin-sandbox`), else in this process. `bounce` is true for
/// `atomik-render` and false for the live app.
pub fn isolation(sandbox: bool, command: HostCommand, bounce: bool) -> PluginIsolation {
    if sandbox {
        PluginIsolation::Sandbox { command, bounce }
    } else {
        PluginIsolation::InProcess
    }
}

/// The sandbox backend of one format as the opener of its ARA documents (the host keeps its
/// openers apart from the backends, one per format).
struct SandboxAra(Arc<SandboxBackend>);

impl AraOpener for SandboxAra {
    fn begin_open(
        &self,
        plugin: &PluginRef,
        config: &AraOpenConfig,
        files: Arc<dyn SourceOpener>,
    ) -> Result<AraOpening, AraError> {
        self.0.begin_open(plugin, config, files)
    }
}

/// The backends of one host: never a mix of in-process and sandboxed.
enum Backends {
    InProcess {
        clap: Arc<ClapBackend>,
        vst3: Arc<Vst3Backend>,
    },
    Sandbox {
        clap: Arc<SandboxBackend>,
        vst3: Arc<SandboxBackend>,
    },
    /// Backends the caller made (tests of the code around the host); no file is registered.
    /// `sandboxed` is what the caller says of where they run.
    Custom { sandboxed: bool },
}

impl Backends {
    /// Where the plugin file `path` of `format` holds `plugin`, told to the backend of that
    /// format (nothing is opened).
    fn register(&self, plugin: &PluginRef, path: &Path) {
        match (self, plugin.format) {
            (Self::InProcess { clap, .. }, PluginFormat::Clap) => {
                clap.register_plugin_file(&plugin.id, path);
            }
            (Self::InProcess { vst3, .. }, PluginFormat::Vst3) => {
                vst3.register_plugin_file(&plugin.id, path);
            }
            (Self::Sandbox { clap, .. }, PluginFormat::Clap) => {
                clap.register_plugin_file(path, std::slice::from_ref(plugin));
            }
            (Self::Sandbox { vst3, .. }, PluginFormat::Vst3) => {
                vst3.register_plugin_file(path, std::slice::from_ref(plugin));
            }
            (Self::Custom { .. }, _) => {}
        }
    }
}

/// The plugin manager, the catalog and the registry glue.
///
/// The thread that creates a host is the plugin **main thread** (it is marked): create it
/// on the thread that will also poll it and create the instances.
pub struct PluginHost {
    manager: PluginManager,
    backends: Backends,
    catalog: PluginCatalog,
    /// The params a project uses that the scanned tables leave out (see
    /// [`PluginHost::set_pinned_params`]).
    pins: BTreeMap<PluginRef, Vec<PluginParamInfo>>,
    /// Who opens the ARA document of a plugin of each format (see [`PluginHost::begin_open_ara`]).
    ara: BTreeMap<PluginFormat, Rc<dyn AraOpener>>,
}

impl std::fmt::Debug for PluginHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginHost")
            .field("sandboxed", &self.is_sandboxed())
            .field("plugins", &self.catalog.entries().len())
            .field("instances", &self.manager.instance_count())
            .finish()
    }
}

impl Default for PluginHost {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginHost {
    /// A host with the in-process CLAP and VST3 backends and an empty catalog. The calling
    /// thread becomes the plugin main thread.
    pub fn new() -> Self {
        Self::with_isolation(PluginIsolation::InProcess)
    }

    /// A host whose backends follow `isolation` and an empty catalog: in process, or one
    /// sandbox backend per format (this process then never loads a plugin file). The calling
    /// thread becomes the plugin main thread.
    pub fn with_isolation(isolation: PluginIsolation) -> Self {
        mark_main_thread();
        let mut manager = PluginManager::new();
        let mut ara: BTreeMap<PluginFormat, Rc<dyn AraOpener>> = BTreeMap::new();
        let backends = match isolation {
            PluginIsolation::InProcess => {
                let clap = Arc::new(ClapBackend::new());
                let vst3 = Arc::new(Vst3Backend::new());
                manager.add_backend(Box::new(Shared(Arc::clone(&clap))));
                manager.add_backend(Box::new(Shared(Arc::clone(&vst3))));
                ara.insert(
                    PluginFormat::Clap,
                    Rc::new(LocalAraOpener::new(Rc::new(Shared(Arc::clone(&clap))))),
                );
                ara.insert(
                    PluginFormat::Vst3,
                    Rc::new(LocalAraOpener::new(Rc::new(Shared(Arc::clone(&vst3))))),
                );
                Backends::InProcess { clap, vst3 }
            }
            PluginIsolation::Sandbox { command, bounce } => {
                let config = sandbox_config(command, bounce);
                let clap = Arc::new(SandboxBackend::new(PluginFormat::Clap, config.clone()));
                let vst3 = Arc::new(SandboxBackend::new(PluginFormat::Vst3, config));
                manager.add_backend(Box::new(Shared(Arc::clone(&clap))));
                manager.add_backend(Box::new(Shared(Arc::clone(&vst3))));
                ara.insert(PluginFormat::Clap, Rc::new(SandboxAra(Arc::clone(&clap))));
                ara.insert(PluginFormat::Vst3, Rc::new(SandboxAra(Arc::clone(&vst3))));
                Backends::Sandbox { clap, vst3 }
            }
        };
        Self {
            manager,
            backends,
            catalog: PluginCatalog::default(),
            pins: BTreeMap::new(),
            ara,
        }
    }

    /// A host over the backends the caller made, reporting `isolation` as where they run. For
    /// tests of the code around the host (the plugin files of the catalog are not told to
    /// them). The calling thread becomes the plugin main thread.
    pub fn with_backends(
        isolation: PluginIsolation,
        backends: Vec<Box<dyn PluginBackend>>,
    ) -> Self {
        mark_main_thread();
        let mut manager = PluginManager::new();
        for backend in backends {
            manager.add_backend(backend);
        }
        Self {
            manager,
            backends: Backends::Custom {
                sandboxed: isolation.is_sandboxed(),
            },
            catalog: PluginCatalog::default(),
            pins: BTreeMap::new(),
            ara: BTreeMap::new(),
        }
    }

    /// True when a plugin that crashes ends a process of its own and not the app: the backend
    /// says so, and the app writes no crash journal for such a plugin.
    pub fn isolates_crashes(&self) -> bool {
        match &self.backends {
            Backends::InProcess { clap, .. } => clap.isolates_crashes(),
            Backends::Sandbox { clap, .. } => clap.isolates_crashes(),
            Backends::Custom { sandboxed } => *sandboxed,
        }
    }

    /// Starts opening the ARA document of `plugin` with the opener of its format: the document
    /// at once for a plugin in this process, an opening to poll for one in a child of its own
    /// (see [`AraOpening`]). `files` is how a plugin in this process reads the song's audio.
    ///
    /// # Errors
    /// No opener for the format (this host cannot run ARA plugins), or what the opener said.
    pub fn begin_open_ara(
        &self,
        plugin: &PluginRef,
        config: &AraOpenConfig,
        files: Arc<dyn SourceOpener>,
    ) -> Result<AraOpening, AraError> {
        match self.ara.get(&plugin.format) {
            Some(opener) => opener.begin_open(plugin, config, files),
            None => Err(AraError::Refused(
                "this host cannot run ARA plugins".to_string(),
            )),
        }
    }

    /// Sets who opens the ARA document of the plugins of `format`: the way a test hands in a
    /// fake adapter, or a host its own backend.
    pub fn set_ara_opener(&mut self, format: PluginFormat, opener: Rc<dyn AraOpener>) {
        self.ara.insert(format, opener);
    }

    /// True when instances run in child processes.
    pub fn is_sandboxed(&self) -> bool {
        match &self.backends {
            Backends::InProcess { .. } => false,
            Backends::Sandbox { .. } => true,
            Backends::Custom { sandboxed } => *sandboxed,
        }
    }

    /// Tells the sandbox how instances created from now on share child processes: `mode` for
    /// every plugin and `choices` for the plugins that ask for something else. Nothing happens
    /// in process (there is no child), and running instances keep the child they have.
    pub fn set_process_grouping(
        &self,
        mode: ProcessMode,
        choices: &BTreeMap<PluginRef, ProcessChoice>,
    ) {
        if let Backends::Sandbox { clap, vst3 } = &self.backends {
            for backend in [clap, vst3] {
                let own: BTreeMap<PluginRef, ProcessChoice> = choices
                    .iter()
                    .filter(|(p, _)| p.format == backend.format())
                    .map(|(p, c)| (p.clone(), *c))
                    .collect();
                backend.set_grouping(mode, own);
            }
        }
    }

    /// The manager (create instances, capture state, open editors).
    pub fn manager(&mut self) -> &mut PluginManager {
        &mut self.manager
    }

    /// The manager, read only.
    pub fn manager_ref(&self) -> &PluginManager {
        &self.manager
    }

    /// The catalog of the installed plugins.
    pub fn catalog(&self) -> &PluginCatalog {
        &self.catalog
    }

    /// Replaces the catalog: removes the types of the old one from `registry`, builds the new one
    /// from `cache` and `settings` (empty while plugins are off) and registers every usable
    /// plugin. No plugin file is opened.
    pub fn set_catalog(
        &mut self,
        cache: &PluginCache,
        settings: &PluginSettings,
        registry: &mut Registry,
    ) -> RegisterReport {
        self.catalog.unregister_from(registry);
        let mut catalog = PluginCatalog::from_cache(cache, settings);
        let backends = &self.backends;
        let report = catalog.register_pinned_into(
            registry,
            &mut |plugin, path| {
                backends.register(plugin, path);
            },
            &self.pins,
        );
        self.catalog = catalog;
        report
    }

    /// Sets the params a project uses although the plugin's own table leaves them out, per
    /// plugin: the rows of the layout the document keeps for them. A plugin may not list the
    /// parameters it publishes only as stand-ins for MIDI controllers; one that a lane, a
    /// learned control, a macro or a stored value still names has to stay in the table, or the
    /// project would lose it. The descriptors [`Self::set_catalog`] registers from now on and
    /// every instance the manager makes list these rows after the plugin's own (see
    /// [`atomik_plugin_host::layout::merge_pinned`]), so the registry and the instances agree.
    /// Call it before `set_catalog`, or call `set_catalog` again after it.
    pub fn set_pinned_params(&mut self, pins: BTreeMap<PluginRef, Vec<PluginParamInfo>>) {
        // A plugin that had pins and has none now is cleared.
        for plugin in self.pins.keys().filter(|p| !pins.contains_key(*p)) {
            self.manager.set_pinned_params(plugin, Vec::new());
        }
        for (plugin, rows) in &pins {
            self.manager.set_pinned_params(plugin, rows.clone());
        }
        self.pins = pins;
    }

    /// The pinned params of the host (see [`Self::set_pinned_params`]).
    pub fn pinned_params(&self) -> &BTreeMap<PluginRef, Vec<PluginParamInfo>> {
        &self.pins
    }

    /// Whether `plugin` is installed and usable (listed `Ok` in the catalog).
    pub fn is_installed(&self, plugin: &PluginRef) -> bool {
        self.catalog
            .entry(plugin)
            .is_some_and(|e| e.status == atomik_plugin_host::PluginStatus::Ok)
    }

    /// The file that holds `plugin`, from the catalog.
    pub fn path_of(&self, plugin: &PluginRef) -> Option<PathBuf> {
        self.catalog.entry(plugin).map(|e| e.path.clone())
    }

    /// The per-frame main-thread work of the manager (reaping, callbacks, restarts).
    pub fn poll(&mut self) -> Vec<ManagerEvent> {
        self.manager.poll()
    }

    /// The in-process CLAP backend, for the code that scans in this process (tests, the demo
    /// generator); `None` when the plugins run sandboxed.
    pub fn clap_backend(&self) -> Option<&ClapBackend> {
        match &self.backends {
            Backends::InProcess { clap, .. } => Some(clap),
            Backends::Sandbox { .. } | Backends::Custom { .. } => None,
        }
    }
}

/// The VST trademark notice shown wherever the app has an about or credits surface (the command
/// line help of `atomik` and `atomik-render`; the README carries it too). Atomik Rack uses no VST
/// logo, and the name VST3 only says which plugin format is hosted.
pub const VST_TRADEMARK_NOTICE: &str = "VST is a trademark of Steinberg Media Technologies GmbH, registered in Europe and other countries.";

/// The line the CLI prints after a bounce that used plugins.
pub fn determinism_note(count: usize) -> String {
    format!("plugins: {count} (determinism not guaranteed)")
}

/// The report line of a project with ARA edits: how many clips and edits it has and how many saved
/// renders are older than their edit or missing. A bounce plays the saved renders and never starts
/// the plugin, so this is the only place the state of the renders shows. `None` for a project
/// without ARA data.
pub fn ara_note(doc: &atomik_model::RackDoc) -> Option<String> {
    if !doc.ara.has_data() {
        return None;
    }
    let clips = doc.ara_clip_count();
    let edits = doc.ara.edits.len();
    let stale = doc.ara.out_of_date_renders();
    let missing = doc.ara.missing_renders();
    let s = |n: usize| if n == 1 { "" } else { "s" };
    Some(format!(
        "ARA: {clips} clip{} on {edits} edit{} (plays the saved renders; {stale} out of date, {missing} missing)",
        s(clips),
        s(edits)
    ))
}

/// The scan cache of the app's config directory (`plugins.json` next to the settings file), for
/// this OS and process environment; `None` when the needed environment variable is missing.
pub fn default_cache_path() -> Option<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = if cfg!(windows) {
        var("APPDATA").map(|d| d.join("Atomik Rack"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support/Atomik Rack"))
    } else {
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))
            .map(|d| d.join("atomik-rack"))
    };
    dir.map(|d| d.join("plugins.json"))
}

/// Reads the scan cache at `path` (or the default location); a missing or unusable cache is an
/// empty one, with the reason in the status.
pub fn load_cache(path: Option<&Path>) -> (PluginCache, LoadStatus) {
    match path.map(Path::to_path_buf).or_else(default_cache_path) {
        Some(p) => PluginCache::load(&p),
        None => (PluginCache::default(), LoadStatus::Missing),
    }
}

/// Scans `files` **in this process** (`.vst3` files and bundles with the VST3 backend, anything
/// else with the CLAP one) and returns the cache they would give.
///
/// This loads the files into the calling process, so it is only for files you trust and built
/// yourself: the in-repo test plugins, and the generator of the `plugin-demo` example. The app
/// scans out of process.
pub fn scan_in_process(files: &[PathBuf]) -> PluginCache {
    // Backends insist on the main thread; the calling thread is it for the scan.
    mark_main_thread();
    let clap = ClapBackend::new();
    let vst3 = Vst3Backend::new();
    let mut cache = PluginCache::default();
    for path in files {
        let format = format_of_file(path);
        let backend: &dyn PluginBackend = match format {
            PluginFormat::Clap => &clap,
            PluginFormat::Vst3 => &vst3,
        };
        let Ok(plugins) = backend.scan_file(path) else {
            continue;
        };
        let Some(stamp) = FileStamp::of(path) else {
            continue;
        };
        cache.insert_file(CachedFile {
            path: path.clone(),
            format,
            stamp,
            scanner_version: SCANNER_VERSION,
            scanned_secs: 0,
            plugins,
        });
    }
    cache
}

/// The settings a bounce uses: plugins are on (the user gave `--allow-plugins`), nothing is
/// disabled.
pub fn bounce_settings() -> PluginSettings {
    PluginSettings {
        enabled: true,
        ..PluginSettings::default()
    }
}

/// The `RunMode` for the CLI's `--plugin-mode` text.
pub fn parse_plugin_mode(text: &str) -> Option<RunMode> {
    match text {
        "offline" => Some(RunMode::Offline),
        "realtime" => Some(RunMode::Realtime),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plugin_mode_text_is_offline_or_realtime_and_nothing_else() {
        assert_eq!(parse_plugin_mode("offline"), Some(RunMode::Offline));
        assert_eq!(parse_plugin_mode("realtime"), Some(RunMode::Realtime));
        assert_eq!(parse_plugin_mode("Realtime"), None);
        assert_eq!(parse_plugin_mode(""), None);
    }

    #[test]
    fn the_trademark_notice_is_the_steinberg_wording() {
        assert_eq!(
            VST_TRADEMARK_NOTICE,
            "VST is a trademark of Steinberg Media Technologies GmbH, registered in Europe and other countries."
        );
    }

    #[test]
    fn the_report_line_names_the_count_and_the_limit() {
        assert_eq!(
            determinism_note(3),
            "plugins: 3 (determinism not guaranteed)"
        );
    }

    #[test]
    fn the_default_cache_is_plugins_json_in_the_app_config_folder() {
        // The environment of the test run decides whether there is one; when there is, it is the
        // `plugins.json` next to the settings file, in the folder named for the app.
        if let Some(path) = default_cache_path() {
            assert_eq!(path.file_name().unwrap(), "plugins.json");
            let folder = path
                .parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy();
            assert!(folder.to_lowercase().contains("atomik"), "{folder}");
        }
    }

    #[test]
    fn loading_a_cache_reports_missing_and_rebuilt_files_and_never_fails() {
        let dir = std::env::temp_dir().join(format!("atomik-render-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let absent = dir.join("absent.json");
        let (cache, status) = load_cache(Some(&absent));
        assert!(matches!(status, LoadStatus::Missing));
        assert_eq!(cache.files().count(), 0);
        let corrupt = dir.join("corrupt.json");
        std::fs::write(&corrupt, "{ not a cache").unwrap();
        let (cache, status) = load_cache(Some(&corrupt));
        assert!(matches!(status, LoadStatus::Rebuilt(_)), "{status:?}");
        assert_eq!(cache.files().count(), 0);
        let good = dir.join("good.json");
        PluginCache::default().save(&good).unwrap();
        assert!(matches!(load_cache(Some(&good)).1, LoadStatus::Loaded));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_in_process_scan_skips_files_that_are_not_plugins() {
        let dir = std::env::temp_dir().join(format!("atomik-render-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.clap");
        std::fs::write(&junk, b"not a library").unwrap();
        let cache = scan_in_process(&[junk, dir.join("gone.clap")]);
        assert_eq!(
            cache.files().count(),
            0,
            "nothing listed, nothing blacklisted"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_is_vst3_by_its_extension_and_clap_otherwise() {
        assert_eq!(format_of_file(Path::new("a/Gain.vst3")), PluginFormat::Vst3);
        assert_eq!(format_of_file(Path::new("a/GAIN.VST3")), PluginFormat::Vst3);
        assert_eq!(format_of_file(Path::new("a/gain.clap")), PluginFormat::Clap);
        assert_eq!(format_of_file(Path::new("a/gain")), PluginFormat::Clap);
    }

    #[test]
    fn an_in_process_scan_of_both_formats_registers_both_and_knows_both_files() {
        let clap = atomik_plugin_host::testing::clap_test_plugin("atomik-test-clap").unwrap();
        let vst3 = atomik_plugin_host::testing::vst3_test_plugin("atomik-test-vst3").unwrap();
        let cache = scan_in_process(&[clap.clone(), vst3.clone()]);
        let formats: Vec<PluginFormat> = cache.files().map(|f| f.format).collect();
        assert!(formats.contains(&PluginFormat::Clap) && formats.contains(&PluginFormat::Vst3));
        let mut registry = Registry::new();
        let mut host = PluginHost::new();
        let report = host.set_catalog(&cache, &bounce_settings(), &mut registry);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let types: Vec<String> = host
            .catalog()
            .entries()
            .iter()
            .map(|e| e.plugin.type_id())
            .collect();
        assert!(types.iter().any(|t| t.starts_with("clap.atomik.test.")));
        assert!(types.iter().any(|t| t.starts_with("vst3.")), "{types:?}");
        for e in host.catalog().entries() {
            assert!(registry.is_plugin(&e.plugin.type_id()));
            assert!(host.is_installed(&e.plugin), "{:?}", e.plugin);
            let expected = if e.plugin.format == PluginFormat::Vst3 {
                &vst3
            } else {
                &clap
            };
            assert_eq!(host.path_of(&e.plugin).as_ref(), Some(expected));
        }
    }

    #[test]
    fn a_host_made_only_from_a_cache_instantiates_the_plugins_of_both_formats() {
        // The scan ran in other backends; the host under test knows its files from the cache
        // alone, so `set_catalog` must hand each file to the backend of its own format.
        let clap = atomik_plugin_host::testing::clap_test_plugin("atomik-test-clap").unwrap();
        let vst3 = atomik_plugin_host::testing::vst3_test_plugin("atomik-test-vst3").unwrap();
        let cache = scan_in_process(&[clap, vst3]);
        mark_main_thread();
        let mut registry = Registry::new();
        let mut host = PluginHost::new();
        host.set_catalog(&cache, &bounce_settings(), &mut registry);
        for format in [PluginFormat::Clap, PluginFormat::Vst3] {
            let entry = host
                .catalog()
                .entries()
                .iter()
                .find(|e| e.plugin.format == format && e.name.contains("Gain"))
                .unwrap_or_else(|| panic!("a {format:?} gain effect is listed"))
                .plugin
                .clone();
            let request = atomik_plugin_host::InstantiateRequest {
                plugin: entry,
                state: None,
                sample_rate: 48_000.0,
                mode: RunMode::Offline,
                pinned: false,
                powered: true,
            };
            let handle = host
                .manager()
                .instantiate(&request)
                .unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert_eq!(handle.layout.name, "Atomik Test Gain");
        }
        assert_eq!(host.manager_ref().instance_count(), 2);
    }

    #[test]
    fn the_sandbox_switch_picks_the_child_command_or_the_in_process_backends() {
        let command = HostCommand::new("atomik-plugin-host");
        assert_eq!(
            isolation(false, command.clone(), true),
            PluginIsolation::InProcess
        );
        assert_eq!(
            isolation(true, command.clone(), true),
            PluginIsolation::Sandbox {
                command: command.clone(),
                bounce: true
            }
        );
        assert_eq!(
            isolation(true, command, false),
            PluginIsolation::Sandbox {
                command: HostCommand::new("atomik-plugin-host"),
                bounce: false
            }
        );
        assert!(!PluginIsolation::InProcess.is_sandboxed());
    }

    #[test]
    fn the_sandbox_config_marks_a_bounce_and_not_the_live_app() {
        let command = HostCommand::new("atomik-plugin-host");
        assert!(sandbox_config(command.clone(), true).bounce);
        assert!(!sandbox_config(command, false).bounce);
    }

    #[test]
    fn a_host_over_given_backends_uses_them_and_reports_the_given_isolation() {
        use atomik_plugin_host::{NullBackend, NullBehavior, NullPlugin};
        let plugin = PluginRef::from_type_id("clap.atomik.test.null").unwrap();
        let layout =
            scan_in_process(&[
                atomik_plugin_host::testing::clap_test_plugin("atomik-test-clap").unwrap(),
            ])
            .files()
            .flat_map(|f| f.plugins.iter())
            .next()
            .unwrap()
            .layout
            .clone();
        let backend = NullBackend::new().with_plugin(NullPlugin {
            path: PathBuf::from("null.clap"),
            plugin: plugin.clone(),
            layout,
            behavior: NullBehavior::Gain(0.5),
            latency: 0,
        });
        let stats = backend.stats();
        let mut host =
            PluginHost::with_backends(PluginIsolation::InProcess, vec![Box::new(backend)]);
        assert!(!host.is_sandboxed() && host.clap_backend().is_none());
        let request = atomik_plugin_host::InstantiateRequest {
            plugin,
            state: None,
            sample_rate: 48_000.0,
            mode: RunMode::Offline,
            pinned: false,
            powered: true,
        };
        host.manager().instantiate(&request).unwrap();
        assert_eq!(stats.created(), 1);
        let sandboxed = PluginHost::with_backends(
            PluginIsolation::Sandbox {
                command: HostCommand::new("x"),
                bounce: false,
            },
            Vec::new(),
        );
        assert!(sandboxed.is_sandboxed());
    }

    /// The test adapter of the ARA seam: its opening answers after one poll, with a refusal.
    struct FakeAraOpener;

    struct FakeOpening(bool);

    impl atomik_plugin_ara::PendingAraOpen for FakeOpening {
        fn poll(&mut self) -> Option<Result<Box<dyn atomik_plugin_ara::AraDocument>, AraError>> {
            let first = !self.0;
            self.0 = true;
            (!first).then(|| Err(AraError::Refused("the fake plugin says no".to_string())))
        }
    }

    impl AraOpener for FakeAraOpener {
        fn begin_open(
            &self,
            _plugin: &PluginRef,
            _config: &AraOpenConfig,
            _files: Arc<dyn SourceOpener>,
        ) -> Result<AraOpening, AraError> {
            Ok(AraOpening::Pending(Box::new(FakeOpening(false))))
        }
    }

    #[test]
    fn the_backend_answers_how_an_ara_document_opens_and_whether_a_crash_is_isolated() {
        let plugin = PluginRef::from_type_id("clap.atomik.test.null").unwrap();
        let config = AraOpenConfig {
            name: "song".to_string(),
            rate: 48_000,
            folders: Vec::new(),
        };
        let files = || Arc::new(atomik_plugin_ara::MemoryOpener::new());
        let mut host = PluginHost::with_backends(PluginIsolation::InProcess, Vec::new());
        assert!(!host.isolates_crashes());
        // No backend that opens ARA: refused, not a branch for the caller.
        let refused = host.begin_open_ara(&plugin, &config, files()).err();
        assert!(matches!(refused, Some(AraError::Refused(_))), "{refused:?}");
        // A fake adapter takes the format over, and its opening is polled, never waited for.
        host.set_ara_opener(plugin.format, Rc::new(FakeAraOpener));
        let Ok(AraOpening::Pending(mut opening)) = host.begin_open_ara(&plugin, &config, files())
        else {
            panic!("the fake opens in a process of its own");
        };
        assert!(opening.poll().is_none());
        assert!(matches!(opening.poll(), Some(Err(AraError::Refused(_)))));
        let sandboxed = PluginHost::with_backends(
            PluginIsolation::Sandbox {
                command: HostCommand::new("x"),
                bounce: false,
            },
            Vec::new(),
        );
        assert!(sandboxed.isolates_crashes());
    }

    #[test]
    fn the_child_program_is_found_beside_the_executable() {
        let dir = std::env::temp_dir().join(format!("atomik-render-host-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(if cfg!(windows) {
            "atomik-render.exe"
        } else {
            "atomik-render"
        });
        assert_eq!(locate_host_program(&exe), None);
        let program = dir.join(host_program_name());
        std::fs::write(&program, b"x").unwrap();
        assert_eq!(locate_host_program(&exe), Some(program));
        assert_eq!(
            host_program_name(),
            if cfg!(windows) {
                "atomik-plugin-host.exe"
            } else {
                "atomik-plugin-host"
            }
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_default_host_runs_plugins_in_process() {
        let host = PluginHost::new();
        assert!(!host.is_sandboxed());
        assert!(host.clap_backend().is_some() && !host.isolates_crashes());
        assert!(
            host.ara.contains_key(&PluginFormat::Clap)
                && host.ara.contains_key(&PluginFormat::Vst3)
        );
    }

    #[test]
    fn a_sandboxed_host_has_no_in_process_backend_and_a_catalog_that_registers_files() {
        let mut host = PluginHost::with_isolation(PluginIsolation::Sandbox {
            command: HostCommand::new("atomik-plugin-host"),
            bounce: false,
        });
        assert!(host.is_sandboxed());
        assert!(host.clap_backend().is_none() && host.isolates_crashes());
        assert!(
            host.ara.contains_key(&PluginFormat::Clap)
                && host.ara.contains_key(&PluginFormat::Vst3)
        );
        let clap = atomik_plugin_host::testing::clap_test_plugin("atomik-test-clap").unwrap();
        let vst3 = atomik_plugin_host::testing::vst3_test_plugin("atomik-test-vst3").unwrap();
        let cache = scan_in_process(&[clap, vst3]);
        let mut registry = Registry::new();
        let report = host.set_catalog(&cache, &bounce_settings(), &mut registry);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(host.catalog().entries().len() >= 2);
        for e in host.catalog().entries() {
            assert!(host.is_installed(&e.plugin));
        }
    }

    #[test]
    fn a_fresh_host_has_no_plugins_and_knows_no_file() {
        let host = PluginHost::default();
        assert_eq!(host.catalog().entries().len(), 0);
        assert_eq!(host.manager_ref().instance_count(), 0);
        let plugin = PluginRef::from_type_id("clap.atomik.test.synth").unwrap();
        assert!(!host.is_installed(&plugin));
        assert_eq!(host.path_of(&plugin), None);
    }
}
