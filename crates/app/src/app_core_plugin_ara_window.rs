//! The window of an ARA editor: the plugin devices' window machinery (own window of a sandboxed
//! plugin, its frame inside the app window, an embedded view in a window of the app) under a
//! key of the editor's own.
//!
//! The editor instance is not a device of the rack, so it is not in the maps that name a plugin
//! device's instance. What the window code needs from them is one lookup
//! ([`AppCore::window_instance`]), and what the manager says about the instance is routed here
//! first ([`AppCore::ara_editor_event`]): the same steps as for a device's editor, none of the
//! device's state (captures, reloads, quarantine) that the editor has no part in.

use super::*;

/// How the window of an editor stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowState {
    /// There is none.
    None,
    /// It was asked for and is not open yet.
    Opening,
    /// It is open.
    Open,
}

impl<S: EngineSink> AppCore<S> {
    /// The instance behind a window key: a plugin device's, or an ARA editor's.
    pub(super) fn window_instance(&self, device: &DeviceKey) -> Option<InstanceId> {
        self.plugins
            .instances
            .get(device)
            .copied()
            .or_else(|| self.ara.editor_instance_of(device))
    }

    /// How the window under `key` stands.
    pub(crate) fn ara_window_state(&self, key: &DeviceKey) -> WindowState {
        match self.plugins.windows.get(key) {
            None => WindowState::None,
            Some(EditorWindow::Open | EditorWindow::External) => WindowState::Open,
            Some(EditorWindow::Opening | EditorWindow::ExternalOpening) => WindowState::Opening,
        }
    }

    /// Asks for the window of the editor instance `id` under `key`. False when the plugin has
    /// no editor window.
    pub(crate) fn ara_show_window(
        &mut self,
        key: &DeviceKey,
        id: InstanceId,
        title: String,
    ) -> bool {
        if !self.plugins.host.manager_ref().has_gui(id) {
            return false;
        }
        if self.plugins.host.manager_ref().editor_kind(id) == Some(EditorKind::External) {
            if self.plugin_editor_docked(key)
                || (self.editor_placement(key) == EditorPlacement::Docked
                    && !self.plugins.windows.contains_key(key))
            {
                self.open_docked_editor(key);
            } else {
                self.open_external_editor(key, id);
            }
            return true;
        }
        if self.plugins.windows.contains_key(key) {
            self.plugins
                .window_requests
                .push(PluginWindowRequest::Show {
                    device: key.clone(),
                });
            return true;
        }
        let size = self.plugins.remembered.get(key).copied();
        self.plugins
            .windows
            .insert(key.clone(), EditorWindow::Opening);
        self.plugins
            .window_requests
            .push(PluginWindowRequest::Open {
                device: key.clone(),
                title,
                remembered: size,
                at: None,
            });
        true
    }

    /// Closes the window under `key` (the editor instance's window, if one is open).
    pub(crate) fn ara_close_window(&mut self, key: &DeviceKey) {
        self.close_plugin_gui_inner(key, true);
    }

    /// What the manager reports of an ARA editor's instance: true when the event is the
    /// editor's and has been dealt with.
    pub(super) fn ara_editor_event(&mut self, event: &ManagerEvent) -> bool {
        let instance = match event {
            ManagerEvent::ParamEdit { instance, .. }
            | ManagerEvent::Crashed { instance, .. }
            | ManagerEvent::GuiResize { instance, .. }
            | ManagerEvent::GuiFrame { instance, .. }
            | ManagerEvent::EditorFailed { instance, .. }
            | ManagerEvent::Log { instance, .. } => *instance,
            ManagerEvent::StateDirty(id)
            | ManagerEvent::EditorOpened(id)
            | ManagerEvent::GuiClosed(id)
            | ManagerEvent::GuiRequestShow(id)
            | ManagerEvent::GuiRequestHide(id) => *id,
            _ => return false,
        };
        let Some(key) = self.ara.editor_key_of(instance) else {
            return false;
        };
        match event {
            ManagerEvent::GuiResize { w, h, .. } => {
                if self.plugin_editor_docked(&key) {
                    self.plugin_dock_plugin_resized(&key, *w, *h);
                } else if self.plugins.windows.contains_key(&key) {
                    self.plugins
                        .window_requests
                        .push(PluginWindowRequest::Resize {
                            device: key,
                            w: *w,
                            h: *h,
                        });
                }
            }
            ManagerEvent::GuiFrame { x, y, w, h, .. } => {
                if self.plugins.windows.contains_key(&key) {
                    self.plugins.frames.insert(key, (*x, *y, *w, *h));
                }
            }
            ManagerEvent::EditorOpened(_) => match self.plugins.windows.get(&key) {
                Some(EditorWindow::ExternalOpening) => {
                    self.plugins
                        .windows
                        .insert(key.clone(), EditorWindow::External);
                    self.plugin_dock_opened(&key);
                    self.plugins.log(format!("[{key}] editor opened"));
                    log::info!("{}", editor_opened_line(&key.0, instance));
                }
                None => {
                    // The editor was closed while the plugin still opened it.
                    let _ = self.plugins.host.manager().close_editor(instance);
                }
                Some(_) => {}
            },
            ManagerEvent::EditorFailed { reason, .. } => {
                if self.plugins.windows.get(&key) == Some(&EditorWindow::ExternalOpening) {
                    self.plugins.windows.remove(&key);
                    self.plugin_dock_closed(&key);
                    self.plugins
                        .log(format!("[{key}] editor did not open: {reason}"));
                    log::info!("{}", editor_failed_line(&key.0, instance, reason));
                    self.reject(format!("cannot open the plugin editor: {reason}"));
                }
            }
            ManagerEvent::GuiClosed(_) => self.close_plugin_gui(&key),
            ManagerEvent::GuiRequestShow(_) => {
                if self.plugins.windows.contains_key(&key) {
                    self.plugins
                        .window_requests
                        .push(PluginWindowRequest::Show { device: key });
                }
            }
            ManagerEvent::GuiRequestHide(_) => {
                if self.plugins.windows.contains_key(&key) {
                    self.plugins
                        .window_requests
                        .push(PluginWindowRequest::Hide { device: key });
                }
            }
            ManagerEvent::Crashed { reason, .. } => {
                // The session's own poll sees the process end; the window says so if it is docked.
                self.plugins.log(format!("[{key}] process ended: {reason}"));
                self.plugin_dock_stopped(&key);
            }
            ManagerEvent::Log { level, text, .. } => {
                self.plugins.log(format!("[{key}] {level:?}: {text}"));
            }
            // The editor's own parameters are not the project's: nothing to record.
            ManagerEvent::ParamEdit { .. } | ManagerEvent::StateDirty(_) => {}
            _ => return false,
        }
        true
    }
}

impl<S: EngineSink> AppCore<S> {
    /// Whether ARA plugins may start, stop and move the transport (Settings > Plugins).
    pub fn ara_transport_enabled(&self) -> bool {
        self.plugins.settings.ara_transport
    }

    /// Sets whether ARA plugins may start, stop and move the transport; kept with the other
    /// plugin settings.
    pub fn set_ara_transport_enabled(&mut self, on: bool) {
        if self.plugins.settings.ara_transport != on {
            self.plugins.settings.ara_transport = on;
            self.plugins.settings_changed = true;
        }
    }
}
