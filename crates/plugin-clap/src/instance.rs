//! `ClapInstance`: the main-thread half of one CLAP plugin.
//! Every method here is `[main-thread]`; each starts with `assert_main_thread`.

use crate::ara;
use crate::hub::{AudioHandle, ClapHost, Hub, MainHandle, SharedHandle, now};
use crate::layout::{self, AudioPlan, DescInfo, NotePlan, Read};
use crate::presets::{self, Catalog};
use crate::processor::ClapProcessor;
use atomik_device_sdk::{LayoutChange, PluginLayout, PluginStateBlob, RunMode};
use atomik_plugin_host::{
    ActivateConfig, AraBinding, AraRegionRef, AraRoles, AraSelection, AraSequenceRef, BackendError,
    NativeParent, PluginInstance as HostInstance, PluginMessage, PluginProcessor, PresetInfo,
    assert_main_thread,
};
use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui, Window};
use clack_extensions::latency::PluginLatency;
use clack_extensions::params::PluginParams;
use clack_extensions::remote_controls::{PluginRemoteControls, RemoteControlsPageBuffer};
use clack_extensions::render::{PluginRender, RenderMode};
use clack_extensions::state::PluginState;
use clack_extensions::tail::PluginTail;
use clack_extensions::timer::{PluginTimer, TimerId};
use clack_host::prelude::*;
use std::ffi::{CStr, c_void};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// The most a plugin may write when it saves its state: the largest state the rest of the
/// system can carry (the state cap of the plugin protocol and of the project, 2 GiB). A plugin
/// that writes more gets a
/// write error instead of memory growing without limit inside its callback.
pub(crate) const MAX_STATE_BYTES: usize = 2 << 30;

/// A byte sink that refuses to hold more than its cap ([`MAX_STATE_BYTES`] in use).
struct CappedWriter {
    bytes: Vec<u8>,
    cap: usize,
}

impl CappedWriter {
    fn new(cap: usize) -> Self {
        Self {
            bytes: Vec::new(),
            cap,
        }
    }
}

impl std::io::Write for CappedWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.bytes.len().checked_add(buf.len()) {
            Some(end) if end <= self.cap => {
                self.bytes.try_reserve(buf.len()).map_err(|_| {
                    std::io::Error::new(std::io::ErrorKind::OutOfMemory, "out of memory")
                })?;
                self.bytes.extend_from_slice(buf);
                Ok(buf.len())
            }
            _ => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the state is too large",
            )),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The `PluginInstance` of a CLAP plugin.
pub(crate) struct ClapInstance {
    /// The ARA binding of the plugin, when it was created bound to a document. Declared before the
    /// plugin so that it is let go of before the plugin is destroyed: the extension instance
    /// belongs to the plugin and is never used after that.
    ara: Option<ara::Bound>,
    plugin: PluginInstance<ClapHost>,
    hub: Arc<Hub>,
    desc: DescInfo,
    layout: PluginLayout,
    audio: AudioPlan,
    notes: NotePlan,
    latency: u32,
    /// The latency the running activation was made with (`latency` follows a restored state at
    /// once; the device only follows a restart): what a latency request is compared with.
    activated_latency: u32,
    layout_changed: bool,
    /// Between a successful activation and the deactivation: what the plugin asks for then is
    /// compared with what it reported (see [`ClapInstance::answer_asks`]).
    active: bool,
    params_truncated: bool,
    gui_open: bool,
    rendering: Option<RunMode>,
    entry: PluginEntry,
    host_info: HostInfo,
    plugin_id: String,
    catalog: Option<Catalog>,
}

fn failed(what: &str, e: impl std::fmt::Display) -> BackendError {
    BackendError::Failed(format!("{what}: {e}"))
}

impl ClapInstance {
    /// Creates (and initialises) the plugin `id` of `entry`; with a `binding` the plugin is bound
    /// to that ARA document right after it initialised, before anything else is asked of it.
    pub fn create(
        entry: &PluginEntry,
        info: &HostInfo,
        id: &CStr,
        desc: DescInfo,
        hub: Arc<Hub>,
        binding: Option<&AraBinding>,
    ) -> Result<Self, BackendError> {
        assert_main_thread("creating a CLAP plugin");
        let shared_hub = Arc::clone(&hub);
        let main_hub = Arc::clone(&hub);
        let mut plugin = PluginInstance::<ClapHost>::new(
            move |_| SharedHandle { hub: shared_hub },
            move |_| MainHandle { hub: main_hub },
            entry,
            id,
            info,
        )
        .map_err(|e| failed("the plugin could not be created", e))?;
        // The ARA binding comes before the port and parameter tables, the state and every other
        // call: a failure drops the plugin, which destroys it.
        let bound = binding
            .map(|b| ara::bind(plugin.raw_instance(), b))
            .transpose()?;
        let Read {
            layout,
            audio,
            notes,
            params_truncated,
        } = layout::read(&mut plugin, &desc).map_err(BackendError::Unsupported)?;
        Ok(Self {
            ara: bound,
            plugin,
            hub,
            desc,
            layout,
            audio,
            notes,
            latency: 0,
            activated_latency: 0,
            layout_changed: false,
            active: false,
            params_truncated,
            gui_open: false,
            rendering: None,
            entry: entry.clone(),
            host_info: info.clone(),
            plugin_id: id.to_string_lossy().into_owned(),
            catalog: None,
        })
    }

    /// The scan facts of this instance.
    pub fn read(&self) -> (PluginLayout, bool) {
        (self.layout.clone(), self.params_truncated)
    }

    /// Reads the layout again; says how it differs from the one held before.
    fn refresh_layout(&mut self) -> LayoutChange {
        let Ok(read) = layout::read(&mut self.plugin, &self.desc) else {
            return LayoutChange::Same;
        };
        let change = read.layout.change_from(&self.layout);
        if change != LayoutChange::Same {
            self.layout_changed = true;
        }
        self.layout = read.layout;
        self.params_truncated = read.params_truncated;
        self.audio = read.audio;
        self.notes = read.notes;
        change
    }

    /// The latency the plugin reports now, without changing what the instance reports.
    fn live_latency(&mut self) -> u32 {
        let handle = self.plugin.plugin_handle();
        handle
            .get_extension::<PluginLatency>()
            .map_or(0, |ext| ext.get(&handle))
    }

    /// Answers what the plugin asked of the host since the last poll. Only a request that
    /// changes something reaches the manager: a latency that is the one reported, a table that
    /// reads the same and a table whose titles alone changed need no restart (the titles go to
    /// the app as they are). Nothing is asked of a plugin that is not active: its next
    /// activation reads everything again.
    fn answer_asks(&mut self) {
        let restart = self.hub.restart.swap(false, Ordering::AcqRel);
        let latency = self.hub.latency.swap(false, Ordering::AcqRel);
        let rescan = self.hub.rescan.swap(false, Ordering::AcqRel);
        let mut post = Vec::new();
        if rescan {
            let pending = self.layout_changed;
            let change = self.refresh_layout();
            if self.active {
                match change {
                    LayoutChange::Same => {}
                    LayoutChange::Titles => {
                        self.layout_changed = pending;
                        post.push(PluginMessage::ParamTitles(Box::new(self.layout.clone())));
                    }
                    LayoutChange::Structure => post.push(PluginMessage::RescanParams),
                }
            }
        }
        if latency && self.active && self.live_latency() != self.activated_latency {
            post.push(PluginMessage::LatencyChanged);
        }
        if restart && self.active {
            post.push(PluginMessage::RequestRestart);
        }
        for message in post {
            self.hub.messenger.post(message);
        }
    }

    fn set_render_mode(&mut self, mode: RunMode) {
        if self.rendering == Some(mode) {
            return;
        }
        let handle = self.plugin.plugin_handle();
        if let Some(render) = handle.get_extension::<PluginRender>() {
            let m = match mode {
                RunMode::Realtime => RenderMode::Realtime,
                RunMode::Offline => RenderMode::Offline,
            };
            let _ = render.set(&handle, m);
        }
        self.rendering = Some(mode);
    }

    fn read_latency(&mut self) {
        let handle = self.plugin.plugin_handle();
        self.latency = handle
            .get_extension::<PluginLatency>()
            .map_or(0, |ext| ext.get(&handle));
    }
}

impl HostInstance for ClapInstance {
    fn layout(&self) -> &PluginLayout {
        &self.layout
    }

    fn ara_roles(&self) -> Option<AraRoles> {
        self.ara.as_ref().map(ara::Bound::roles)
    }

    fn ara_set_playback_regions(&mut self, regions: &[AraRegionRef]) -> Result<(), BackendError> {
        assert_main_thread("setting the regions of an ARA playback renderer");
        if self.active {
            return Err(BackendError::Failed(
                "a playback renderer's regions change only while the instance is inactive"
                    .to_string(),
            ));
        }
        let bound = self.ara.as_mut().ok_or_else(|| {
            BackendError::Unsupported("the instance is not bound to an ARA document".to_string())
        })?;
        let raw: Vec<usize> = regions.iter().map(|r| r.0).collect();
        bound.set_playback_regions(&raw)
    }

    fn ara_set_editor_scope(&mut self, sequences: &[AraSequenceRef]) -> Result<(), BackendError> {
        assert_main_thread("setting the sequences of an ARA editor renderer");
        let bound = self.ara.as_mut().ok_or_else(|| {
            BackendError::Unsupported("the instance is not bound to an ARA document".to_string())
        })?;
        bound.set_editor_scope(sequences)
    }

    fn ara_select(&mut self, selection: &AraSelection) -> Result<(), BackendError> {
        assert_main_thread("telling an ARA editor view the selection");
        let bound = self.ara.as_mut().ok_or_else(|| {
            BackendError::Unsupported("the instance is not bound to an ARA document".to_string())
        })?;
        bound.select(selection)
    }

    fn activate(&mut self, cfg: &ActivateConfig) -> Result<Box<dyn PluginProcessor>, BackendError> {
        assert_main_thread("activating a CLAP plugin");
        // A structural rescan while inactive takes effect now.
        if self.hub.rescan.swap(false, Ordering::AcqRel) {
            self.refresh_layout();
        }
        self.set_render_mode(cfg.mode);
        let config = PluginAudioConfiguration {
            sample_rate: cfg.sample_rate,
            min_frames_count: cfg.frames,
            max_frames_count: cfg.frames,
        };
        let stopped = self
            .plugin
            .activate(|_, _| AudioHandle, config)
            .map_err(|e| failed("the plugin could not be activated", e))?;
        self.read_latency();
        self.activated_latency = self.latency;
        // What the plugin asked for while it was being activated is what this activation did: it
        // has read the latency just now, and a restart asked for inside the call would only repeat
        // the call.
        self.hub.latency.store(false, Ordering::Release);
        self.hub.restart.store(false, Ordering::Release);
        self.active = true;
        let tail_ext: Option<PluginTail> = self.plugin.plugin_handle().get_extension();
        Ok(Box::new(ClapProcessor::new(
            stopped.into(),
            Arc::clone(&self.hub),
            self.audio.clone(),
            self.notes,
            tail_ext,
        )))
    }

    fn deactivate(&mut self, mut processor: Box<dyn PluginProcessor>) {
        assert_main_thread("deactivating a CLAP plugin");
        processor.stop_processing();
        // Dropping the processor releases the last reference clack needs to deactivate.
        drop(processor);
        let _ = self.plugin.try_deactivate();
        self.active = false;
        // The plugin may have asked for a main-thread callback while deactivating (a table
        // change applied once inactive); run it now so the new layout is known at once.
        self.poll();
    }

    fn latency_frames(&self) -> u32 {
        self.latency
    }

    fn capture_state(&mut self) -> Result<PluginStateBlob, BackendError> {
        assert_main_thread("saving the state of a CLAP plugin");
        let handle = self.plugin.plugin_handle();
        let ext = handle
            .get_extension::<PluginState>()
            .ok_or_else(|| BackendError::Unsupported("the plugin has no state".to_string()))?;
        let mut out = CappedWriter::new(MAX_STATE_BYTES);
        ext.save(&handle, &mut out)
            .map_err(|e| failed("saving the state", e))?;
        Ok(PluginStateBlob(out.bytes))
    }

    fn restore_state(&mut self, state: &PluginStateBlob) -> Result<(), BackendError> {
        assert_main_thread("loading the state of a CLAP plugin");
        let handle = self.plugin.plugin_handle();
        let ext = handle
            .get_extension::<PluginState>()
            .ok_or_else(|| BackendError::Unsupported("the plugin has no state".to_string()))?;
        let mut reader: &[u8] = &state.0;
        ext.load(&handle, &mut reader)
            .map_err(|e| failed("loading the state", e))?;
        // A state can change the latency; it is read again at the next activation.
        if self.plugin.is_active() {
            self.read_latency();
        }
        Ok(())
    }

    fn read_params(&mut self) -> Vec<(u32, f64)> {
        assert_main_thread("reading the params of a CLAP plugin");
        let handle = self.plugin.plugin_handle();
        let Some(ext) = handle.get_extension::<PluginParams>() else {
            return Vec::new();
        };
        self.layout
            .params
            .iter()
            .filter_map(|p| Some((p.id, ext.get_value(&handle, ClapId::from_raw(p.id)?)?)))
            .collect()
    }

    fn list_presets(&mut self) -> Vec<PresetInfo> {
        assert_main_thread("listing the presets of a CLAP plugin");
        let catalog = presets::discover(&self.entry, &self.host_info, &self.plugin_id);
        let list = catalog.list.clone();
        self.catalog = Some(catalog);
        list
    }

    fn load_preset(&mut self, id: &str) -> Result<(), BackendError> {
        assert_main_thread("loading a CLAP preset");
        if self.catalog.is_none() {
            self.catalog = Some(presets::discover(
                &self.entry,
                &self.host_info,
                &self.plugin_id,
            ));
        }
        let target = self
            .catalog
            .as_ref()
            .and_then(|c| c.target(id))
            .cloned()
            .ok_or_else(|| BackendError::Failed(format!("no preset `{id}`")))?;
        presets::load(&mut self.plugin, &target)?;
        // A preset can change the latency, as a state does.
        if self.plugin.is_active() {
            self.read_latency();
        }
        Ok(())
    }

    fn param_text(&mut self, id: u32, plain: f64) -> Option<String> {
        assert_main_thread("asking a CLAP plugin for a param text");
        let handle = self.plugin.plugin_handle();
        let ext = handle.get_extension::<PluginParams>()?;
        let mut buffer = [0u8; 256];
        let text = ext
            .value_to_text(&handle, ClapId::from_raw(id)?, plain, &mut buffer)
            .ok()?;
        Some(String::from_utf8_lossy(text).into_owned())
    }

    fn open_gui(&mut self, parent: NativeParent, scale: f64) -> Result<(u32, u32), BackendError> {
        assert_main_thread("opening a CLAP plugin editor");
        if self.gui_open {
            return Err(BackendError::Failed(
                "the editor is already open".to_string(),
            ));
        }
        let handle = self.plugin.plugin_handle();
        let ext = handle
            .get_extension::<PluginGui>()
            .ok_or_else(|| BackendError::Unsupported("the plugin has no editor".to_string()))?;
        let (api, window) = match parent {
            NativeParent::Win32(hwnd) => (GuiApiType::WIN32, hwnd as *mut c_void),
            NativeParent::Cocoa(view) => (GuiApiType::COCOA, view as *mut c_void),
            NativeParent::X11(id) => (GuiApiType::X11, id as usize as *mut c_void),
        };
        let config = GuiConfiguration {
            api_type: api,
            is_floating: false,
        };
        if !ext.is_api_supported(&handle, config) {
            return Err(BackendError::Unsupported(
                "the editor cannot be embedded in this window system".to_string(),
            ));
        }
        ext.create(&handle, config)
            .map_err(|e| failed("creating the editor", e))?;
        // Cocoa uses logical sizes and has no `set_scale` (CLAP gui.h).
        if api != GuiApiType::COCOA {
            let _ = ext.set_scale(&handle, scale);
        }
        let size = ext.get_size(&handle);
        // SAFETY: the window handle is the parent the caller created for this editor and keeps
        // alive until `close_gui` (the `open_gui` contract); the plugin only embeds into it.
        let parented = unsafe {
            let window = match parent {
                NativeParent::Win32(_) => Window::from_win32_hwnd(window),
                NativeParent::Cocoa(_) => Window::from_cocoa_nsview(window),
                NativeParent::X11(id) => Window::from_x11_handle(std::ffi::c_ulong::from(id)),
            };
            ext.set_parent(&handle, window)
        };
        if let Err(e) = parented.and_then(|()| ext.show(&handle)) {
            ext.destroy(&handle);
            return Err(failed("showing the editor", e));
        }
        self.gui_open = true;
        let size = size.unwrap_or(GuiSize {
            width: 640,
            height: 480,
        });
        Ok((size.width, size.height))
    }

    fn close_gui(&mut self) {
        assert_main_thread("closing a CLAP plugin editor");
        if !self.gui_open {
            return;
        }
        let handle = self.plugin.plugin_handle();
        if let Some(ext) = handle.get_extension::<PluginGui>() {
            let _ = ext.hide(&handle);
            ext.destroy(&handle);
        }
        self.gui_open = false;
    }

    fn resize_gui(&mut self, w: u32, h: u32) -> Result<(u32, u32), BackendError> {
        assert_main_thread("resizing a CLAP plugin editor");
        if !self.gui_open {
            return Err(BackendError::Failed("the editor is not open".to_string()));
        }
        let handle = self.plugin.plugin_handle();
        let ext = handle
            .get_extension::<PluginGui>()
            .ok_or_else(|| BackendError::Unsupported("the plugin has no editor".to_string()))?;
        if !ext.can_resize(&handle) {
            return Err(BackendError::Unsupported(
                "this plugin's editor cannot be resized".to_string(),
            ));
        }
        let wanted = GuiSize {
            width: w,
            height: h,
        };
        let size = ext.adjust_size(&handle, wanted).unwrap_or(wanted);
        ext.set_size(&handle, size)
            .map_err(|e| failed("resizing the editor", e))?;
        Ok((size.width, size.height))
    }

    fn has_gui(&self) -> bool {
        self.plugin_has_gui()
    }

    fn default_pins(&mut self) -> Vec<u32> {
        assert_main_thread("reading the remote controls of a CLAP plugin");
        let handle = self.plugin.plugin_handle();
        let Some(ext) = handle.get_extension::<PluginRemoteControls>() else {
            return Vec::new();
        };
        if ext.count(&handle) == 0 {
            return Vec::new();
        }
        let mut buffer = RemoteControlsPageBuffer::new();
        ext.get(&handle, 0, &mut buffer)
            .map(|page| page.param_ids.iter().flatten().map(|id| id.get()).collect())
            .unwrap_or_default()
    }

    fn take_layout_changed(&mut self) -> bool {
        std::mem::take(&mut self.layout_changed)
    }

    fn native_handle(&self) -> usize {
        std::ptr::from_ref(self.plugin.raw_instance()) as usize
    }

    fn poll(&mut self) {
        assert_main_thread("polling a CLAP plugin");
        if self.hub.callback.swap(false, Ordering::AcqRel) {
            self.plugin.call_on_main_thread_callback();
        }
        self.answer_asks();
        let due = self.hub.due_timers(now());
        if !due.is_empty() {
            let handle = self.plugin.plugin_handle();
            if let Some(timer) = handle.get_extension::<PluginTimer>() {
                for id in due {
                    timer.on_timer(&handle, TimerId(id));
                }
            }
        }
    }
}

impl ClapInstance {
    fn plugin_has_gui(&self) -> bool {
        self.plugin
            .plugin_shared_handle()
            .get_extension::<PluginGui>()
            .is_some()
    }
}

impl Drop for ClapInstance {
    fn drop(&mut self) {
        // The editor must be gone and the plugin deactivated before it is destroyed; clack
        // deactivates an instance that is still active when it is dropped.
        if self.gui_open && is_main() {
            self.close_gui();
        }
    }
}

fn is_main() -> bool {
    atomik_plugin_host::is_main_thread()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_state_writer_refuses_what_would_pass_the_cap_and_keeps_what_it_has() {
        let cap = 1 << 16;
        let mut w = CappedWriter::new(cap);
        assert_eq!(w.write(b"abc").unwrap(), 3);
        let big = vec![0u8; cap];
        assert!(w.write(&big).is_err(), "past the cap");
        assert_eq!(w.bytes, b"abc", "nothing was added by the refused write");
        let rest = vec![1u8; cap - 3];
        assert_eq!(w.write(&rest).unwrap(), rest.len(), "exactly to the cap");
        assert!(w.write(b"x").is_err(), "one byte more");
        assert_eq!(w.bytes.len(), cap);
    }
}
