//! `Vst3Backend`: loads `.vst3` modules, scans them and creates instances.
//!
//! The backend keeps an index from class id to the file that holds it. `scan_file` fills it;
//! the app can also fill it from the scan cache with [`Vst3Backend::register_plugin_file`]
//! without loading anything (opening a project loads no plugin code). Modules are loaded
//! once per path and stay loaded while the backend lives.

use crate::ara;
use crate::host::Hub;
use crate::ids::{class_id_hex, tuid_of_hex};
use crate::instance::Vst3Instance;
use crate::layout::{self, ClassInfo};
use crate::module::Module;
use atomik_core::BATCH;
use atomik_device_sdk::{
    PluginCategory, PluginFormat, PluginKindHint, PluginLayout, PluginRef, RunMode,
};
use atomik_plugin_host::{
    ActivateConfig, AraFactoryHandle, BackendError, HostHandle, InstantiateOptions,
    PendingInstance, PluginBackend, PluginInstance as HostInstance, ScanEvent, ScannedPlugin,
    assert_main_thread, plugin_channel,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// What keeps an ARA factory valid: the main factory object, then the module that holds the
/// plugin's code (dropped in that order).
struct Keeper {
    #[allow(dead_code)]
    // Justification: held only so that its drop runs before the module's.
    main: ara::MainObject,
    #[allow(dead_code)]
    // Justification: held only to keep the library loaded.
    module: Arc<Module>,
}

/// The VST3 backend.
#[derive(Default)]
pub struct Vst3Backend {
    index: Mutex<BTreeMap<String, PathBuf>>,
    modules: Mutex<BTreeMap<PathBuf, Arc<Module>>>,
    preset_roots: Option<Vec<PathBuf>>,
}

impl std::fmt::Debug for Vst3Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vst3Backend")
            .field("plugins", &self.index.lock().map(|i| i.len()).unwrap_or(0))
            .finish()
    }
}

impl Vst3Backend {
    /// A backend that knows no plugin files yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Looks for `.vstpreset` files in `roots` (each one holding the files directly or in
    /// folders) instead of the platform's preset folders and `ATOMIK_VST3_PRESET_DIRS`.
    #[must_use]
    pub fn with_preset_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.preset_roots = Some(roots);
        self
    }

    /// Records that the plugin with class id `id` (32 hex digits) lives in `path`, without
    /// loading the file (the scan cache's way in).
    pub fn register_plugin_file(&self, id: &str, path: &Path) {
        self.index
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_ascii_lowercase(), path.to_path_buf());
    }

    fn load(&self, path: &Path) -> Result<Arc<Module>, BackendError> {
        let mut modules = self.modules.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(m) = modules.get(path) {
            return Ok(Arc::clone(m));
        }
        let module = Module::load(path)?;
        modules.insert(path.to_path_buf(), Arc::clone(&module));
        Ok(module)
    }

    /// What is known of a class without creating it: its name and the plugin it would be, marked
    /// as not scanned until the scan of the class answers.
    fn announced(class: &ClassInfo) -> ScannedPlugin {
        let layout = PluginLayout {
            name: class.name.clone(),
            vendor: class.vendor.clone(),
            version: class.version.clone(),
            kind_hint: PluginKindHint::Effect,
            main_in: None,
            main_out: None,
            sidechain: false,
            notes_in: false,
            notes_out: false,
            aux_out: 0,
            params: Vec::new(),
        };
        ScannedPlugin {
            plugin: PluginRef {
                format: PluginFormat::Vst3,
                id: class_id_hex(&class.cid),
            },
            category: PluginCategory::from_vst3_sub_categories(
                layout.kind_hint,
                &class.sub_categories,
            ),
            layout,
            unsupported: Some("not scanned".to_string()),
            params_truncated: false,
            ara: None,
            ara_note: None,
        }
    }

    fn classes_of(module: &Arc<Module>, path: &Path) -> Result<Vec<ClassInfo>, BackendError> {
        let factory = module.factory().ok_or_else(|| {
            BackendError::NotAPlugin(format!("{}: no plugin factory", path.display()))
        })?;
        Ok(layout::audio_classes(factory))
    }
}

impl PluginBackend for Vst3Backend {
    fn format(&self) -> PluginFormat {
        PluginFormat::Vst3
    }

    fn scan_file(&self, path: &Path) -> Result<Vec<ScannedPlugin>, BackendError> {
        let mut found = Vec::new();
        self.scan_file_each(path, &[], &mut |event| {
            if let ScanEvent::Class(p) = event {
                found.push(p);
            }
        })?;
        Ok(found)
    }

    fn scan_file_each(
        &self,
        path: &Path,
        skip: &[String],
        emit: &mut dyn FnMut(ScanEvent),
    ) -> Result<(), BackendError> {
        assert_main_thread("scanning a VST3 file");
        let module = self.load(path)?;
        let classes = Self::classes_of(&module, path)?;
        if classes.is_empty() {
            return Err(BackendError::NotAPlugin(format!(
                "{}: the file holds no audio plugin",
                path.display()
            )));
        }
        let wanted = |class: &ClassInfo| {
            let id = class_id_hex(&class.cid);
            !skip.iter().any(|s| s.eq_ignore_ascii_case(&id))
        };
        let classes: Vec<ClassInfo> = classes.into_iter().filter(wanted).collect();
        // The ARA main factory classes of the file: read only for the classes that are scanned.
        let ara_classes = module.factory().map(ara::ara_classes).unwrap_or_default();
        emit(ScanEvent::Classes(
            classes.iter().map(Self::announced).collect(),
        ));
        for class in classes {
            let plugin = PluginRef {
                format: PluginFormat::Vst3,
                id: class_id_hex(&class.cid),
            };
            // The scan creates the plugin on a throw-away channel and drops it again.
            let (_device_end, manager) = plugin_channel(atomik_plugin_host::InstanceId(0));
            let hub = Hub::new(manager.messenger());
            let mut layout_info = Self::announced(&class).layout;
            let (unsupported, truncated) = match Vst3Instance::create(&module, &class, hub, None) {
                Ok(mut instance) => {
                    let (layout, truncated) = instance.read();
                    layout_info = layout;
                    // The plugin must also activate at the session block size.
                    let cfg = ActivateConfig {
                        sample_rate: 48_000.0,
                        frames: BATCH as u32,
                        mode: RunMode::Offline,
                    };
                    match HostInstance::activate(&mut instance, &cfg) {
                        Ok(processor) => {
                            HostInstance::deactivate(&mut instance, processor);
                            (None, truncated)
                        }
                        Err(e) => (Some(e.to_string()), truncated),
                    }
                }
                Err(BackendError::Unsupported(reason)) => (Some(reason), false),
                Err(e) => (Some(e.to_string()), false),
            };
            self.register_plugin_file(&plugin.id, path);
            let category = PluginCategory::from_vst3_sub_categories(
                layout_info.kind_hint,
                &class.sub_categories,
            );
            // The plugin's ARA side: its static description only. A class that misbehaves leaves
            // the plugin listed as a plain one, with the reason for the scan log.
            let (ara, ara_note) = module.factory().map_or((None, None), |f| {
                ara::scan_class(f, &ara_classes, &class.name)
            });
            emit(ScanEvent::Class(ScannedPlugin {
                plugin,
                layout: layout_info,
                category,
                unsupported,
                params_truncated: truncated,
                ara,
                ara_note,
            }));
        }
        Ok(())
    }

    fn instantiate(
        &self,
        plugin: &PluginRef,
        host: HostHandle,
    ) -> Result<Box<dyn HostInstance>, BackendError> {
        self.instantiate_with(plugin, host, InstantiateOptions::default())
    }

    fn instantiate_with(
        &self,
        plugin: &PluginRef,
        host: HostHandle,
        options: InstantiateOptions,
    ) -> Result<Box<dyn HostInstance>, BackendError> {
        assert_main_thread("creating a VST3 plugin");
        let id = plugin.id.to_ascii_lowercase();
        let path = self
            .index
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned()
            .ok_or_else(|| BackendError::UnknownPlugin(plugin.id.clone()))?;
        let want =
            tuid_of_hex(&id).ok_or_else(|| BackendError::UnknownPlugin(plugin.id.clone()))?;
        let module = self.load(&path)?;
        let class = Self::classes_of(&module, &path)?
            .into_iter()
            .find(|c| c.cid == want)
            .ok_or_else(|| BackendError::UnknownPlugin(plugin.id.clone()))?;
        let hub = Hub::new(host.messenger().clone());
        let mut instance = Vst3Instance::create(&module, &class, hub, options.ara.as_ref())?;
        instance.preset_roots.clone_from(&self.preset_roots);
        Ok(Box::new(instance))
    }

    fn begin_instantiate_with(
        &self,
        _plugin: &PluginRef,
        _host: HostHandle,
        _options: InstantiateOptions,
    ) -> Result<Option<Box<dyn PendingInstance>>, BackendError> {
        // A plugin in this process is created with `instantiate_with`, as with `instantiate`.
        Ok(None)
    }

    fn open_ara_factory(&self, plugin: &PluginRef) -> Result<AraFactoryHandle, BackendError> {
        assert_main_thread("opening the ARA factory of a VST3 plugin");
        let id = plugin.id.to_ascii_lowercase();
        let path = self
            .index
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned()
            .ok_or_else(|| BackendError::UnknownPlugin(plugin.id.clone()))?;
        let want =
            tuid_of_hex(&id).ok_or_else(|| BackendError::UnknownPlugin(plugin.id.clone()))?;
        let module = self.load(&path)?;
        let class = Self::classes_of(&module, &path)?
            .into_iter()
            .find(|c| c.cid == want)
            .ok_or_else(|| BackendError::UnknownPlugin(plugin.id.clone()))?;
        let factory = module.factory().ok_or_else(|| {
            BackendError::NotAPlugin(format!("{}: no plugin factory", path.display()))
        })?;
        let (main, info) = ara::open_factory(factory, &class.name).map_err(BackendError::Failed)?;
        let address = main.factory();
        // `address` is the plugin's `ARAFactory`, static data of its library; the keeper holds the
        // main factory object and then the module (field order is drop order), so the library
        // stays loaded for as long as the handle lives.
        Ok(AraFactoryHandle::new(
            address,
            info,
            Box::new(Keeper { main, module }),
        ))
    }
}
