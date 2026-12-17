//! What the app asks of a plugin instance, through the host.
//!
//! The host is the one place that knows how plugins run, so the calls the app makes over and over
//! (making an instance, asking for its state, opening its editor, ending it) are verbs of
//! [`PluginHost`] and no longer a reach into its manager. Each one is the manager's call of the
//! same name; the manager's own docs say what it does. Rarer calls still go through
//! [`PluginHost::manager`].

use super::PluginHost;
use atomik_device_sdk::{PluginLayout, PluginStateBlob};
use atomik_plugin_host::{
    CaptureLanded, CreateTicket, DetachedHandle, DetachedTicket, EditorKind, InstanceId,
    InstantiateRequest, ManagerError, PluginHandle, PluginSlot,
};

/// Defines host methods that hand the call to the manager unchanged.
macro_rules! through_the_manager {
    () => {};
    (
        $(#[$doc:meta])*
        $name:ident(&mut self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?;
        $($rest:tt)*
    ) => {
        impl PluginHost {
            $(#[$doc])*
            pub fn $name(&mut self $(, $arg: $ty)*) $(-> $ret)? {
                self.manager.$name($($arg),*)
            }
        }
        through_the_manager! { $($rest)* }
    };
    (
        $(#[$doc:meta])*
        $name:ident(&self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?;
        $($rest:tt)*
    ) => {
        impl PluginHost {
            $(#[$doc])*
            pub fn $name(&self $(, $arg: $ty)*) $(-> $ret)? {
                self.manager.$name($($arg),*)
            }
        }
        through_the_manager! { $($rest)* }
    };
}

// ----- making and ending instances --------------------------------------------------------------

through_the_manager! {
    /// Starts making an instance without waiting (see `PluginManager::begin_create`).
    begin_create(&mut self, request: &InstantiateRequest) -> Result<CreateTicket, ManagerError>;
    /// Moves a creation on without blocking (see `PluginManager::poll_create`).
    poll_create(&mut self, ticket: CreateTicket) -> Option<Result<PluginHandle, ManagerError>>;
    /// Gives up a creation that is not wanted any more (see `PluginManager::cancel_create`).
    cancel_create(&mut self, ticket: CreateTicket);
    /// Moves a creation of an instance with no device on (see
    /// `PluginManager::poll_create_detached`).
    poll_create_detached(&mut self, ticket: DetachedTicket) -> Option<Result<DetachedHandle, ManagerError>>;
    /// Gives up a detached creation (see `PluginManager::cancel_create_detached`).
    cancel_create_detached(&mut self, ticket: DetachedTicket);
    /// Ends a detached instance (see `PluginManager::destroy_detached`).
    destroy_detached(&mut self, id: InstanceId) -> Result<(), ManagerError>;
    /// Puts a parked instance into a new device (see `PluginManager::begin_reattach`).
    begin_reattach(&mut self, id: InstanceId, sample_rate: f64) -> Result<Option<PluginHandle>, ManagerError>;
    /// Ends an instance (see `PluginManager::remove`).
    remove(&mut self, id: InstanceId) -> Result<(), ManagerError>;
    /// Keeps or lets go of an instance whose device is gone (see `PluginManager::retain`).
    retain(&mut self, id: InstanceId, retain: bool);
    /// Where an instance is in its life (see `PluginManager::slot`).
    slot(&self, id: InstanceId) -> Option<PluginSlot>;
    /// The ids of the instances the manager holds (see `PluginManager::instance_ids`).
    instance_ids(&self) -> Vec<InstanceId>;
    /// How many instances the manager holds (see `PluginManager::instance_count`).
    instance_count(&self) -> usize;
    /// The layout of an instance (see `PluginManager::layout`).
    layout(&self, id: InstanceId) -> Option<&PluginLayout>;
}

// ----- state ---------------------------------------------------------------------------------------

through_the_manager! {
    /// Asks an instance for its state; collect it with [`PluginHost::collect_capture`] (see
    /// `PluginManager::ask_capture`).
    ask_capture(&mut self, id: InstanceId) -> Result<(), ManagerError>;
    /// The answer to [`PluginHost::ask_capture`], if it has come (see
    /// `PluginManager::collect_capture`).
    collect_capture(&mut self, id: InstanceId) -> Option<CaptureLanded>;
    /// Saves an instance's state and waits for it (see `PluginManager::capture_state`).
    capture_state(&mut self, id: InstanceId) -> Result<PluginStateBlob, ManagerError>;
    /// Sends the capture request to several instances at once (see
    /// `PluginManager::begin_capture`).
    begin_capture(&mut self, ids: &[InstanceId]);
    /// Restores a saved state into an instance (see `PluginManager::restore_state`).
    restore_state(&mut self, id: InstanceId, state: &PluginStateBlob) -> Result<(), ManagerError>;
    /// Asks an instance to load a preset; collect it with [`PluginHost::collect_preset_load`] (see
    /// `PluginManager::ask_preset_load`).
    ask_preset_load(&mut self, id: InstanceId, preset: &str) -> Result<(), ManagerError>;
    /// The outcome of [`PluginHost::ask_preset_load`], once (see
    /// `PluginManager::collect_preset_load`).
    collect_preset_load(&mut self, id: InstanceId) -> Option<Result<(), ManagerError>>;
}

// ----- the editor and the health of an instance ---------------------------------------------------------

through_the_manager! {
    /// Whether the plugin has an editor the host can embed (see `PluginManager::has_gui`).
    has_gui(&self, id: InstanceId) -> bool;
    /// How the editor is shown (see `PluginManager::editor_kind`).
    editor_kind(&self, id: InstanceId) -> Option<EditorKind>;
    /// Closes the editor and asks for the state in the background (see
    /// `PluginManager::close_editor`).
    close_editor(&mut self, id: InstanceId) -> Result<(), ManagerError>;
    /// Asks the editor for a size without waiting (see `PluginManager::request_resize_gui`).
    request_resize_gui(&mut self, id: InstanceId, w: u32, h: u32) -> Result<Option<(u32, u32)>, ManagerError>;
    /// An opaque id of the native instance, for the window code (see
    /// `PluginManager::native_handle`).
    native_handle(&self, id: InstanceId) -> Option<usize>;
    /// Whether the instance can no longer be used (see `PluginManager::is_lost`).
    is_lost(&self, id: InstanceId) -> bool;
}
