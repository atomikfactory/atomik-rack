//! The plugin host core: everything about hosting third-party plugins that does not
//! depend on a plugin format.
//!
//! * [`PluginDevice`] is the rack device of every plugin: 64-frame blocks, note and param
//!   translation, transport, the bypass crossfade, sleep and skip rules, the FAILED state and
//!   the panic boundary, the restart hand-shake and the reaper.
//! * [`PluginBackend`], [`PluginInstance`] and [`PluginProcessor`] are the seam a format
//!   implements; [`NullBackend`] implements it for tests.
//! * [`PluginManager`] owns the instances on the main thread: it creates and activates them,
//!   restarts them through the hand-shake, tears them down through the reaper queue and keeps
//!   them alive across engine restarts; [`PluginProvider`] is how the app and the render tool
//!   ask it for devices.
//! * The slot types ([`PluginSlot`], [`plugin_channel`], [`HostMessenger`], [`ReaperQueue`])
//!   carry the wait-free hand-shake between the engine and the main thread.
//! * `threads` and `fpenv` answer the plugin thread-check and set flush-to-zero.
//!
//! The crate depends on `atomik-core` and `atomik-device-sdk` only. `unsafe` is denied
//! workspace-wide; the single exception is `fpenv` (see `tests/unsafe_policy.rs`).

mod ara;
mod backend;
mod cache;
mod catalog;
mod child;
mod device;
mod fpenv;
mod journal;
pub mod layout;
mod manager;
#[cfg(windows)]
mod ole;
pub mod paths;
mod procgroup;
mod scan;
mod settings;
mod slot;
mod soft;
mod standin;
pub mod testing;
mod threads;
mod wire;

pub use ara::{
    AraBinding, AraDocumentId, AraFactoryHandle, AraInfo, AraRegionRef, AraRoles, AraSelection,
    AraSequenceRef, InstantiateOptions, ara_controller, forget_ara_controller,
    register_ara_controller,
};
pub use backend::{
    ActivateConfig, BackendError, EditorKind, EventList, HostHandle, NULL_PRESETS, NativeParent,
    NullBackend, NullBehavior, NullPlugin, NullStats, PendingInstance, PluginBackend, PluginEvent,
    PluginEventKind, PluginInstance, PluginIo, PluginProcessor, PluginTransport, PresetInfo,
    PresetLister, ProcessStatus, ScannedPlugin, SleepRule, TailLength,
};
pub use cache::{
    BlacklistEntry, CACHE_VERSION, CachedFile, FileStamp, LoadStatus, PluginCache, SCANNER_VERSION,
    now_secs,
};
pub use catalog::{FailedFile, PluginCatalog, PluginEntry, PluginStatus, RegisterReport};
pub use child::{
    ChildScanner, MAX_CLASS_RESTARTS, MAX_SCAN_OUTPUT, SKIP_FLAG, STDERR_REASON_BYTES,
    ScannerCommand,
};
pub use device::{METER_VALUES, PluginDevice, bad_run_limit};
pub use fpenv::{FLUSH_SUPPORTED, FtzGuard, denormals_flushed};
pub use journal::{CrashJournal, InUsePlugin, RecoveryDir, blacklist_in_use};
pub use manager::{
    CaptureLanded, CreateTicket, CreateTiming, DetachedHandle, DetachedProcessor, DetachedTicket,
    HUNG, InstantiateRequest, LOST, ManagerError, ManagerEvent, NOT_RESPONDING, PluginHandle,
    PluginManager, PluginProvider, RESTART_BURST, RESTART_QUIET_POLLS, StallRecord,
};
pub use procgroup::{SCAN_NICE, ScanGroup, scan_creation_flags, suppress_error_dialogs};
pub use scan::{
    ALL_FORMATS, FailureKind, MAX_PARALLEL_SCANS, NO_TIME_LIMIT, RescanMode, SERIAL_SCAN_CORES,
    ScanEnv, ScanError, ScanEvent, ScanFailure, ScanJob, ScanProgress, ScanReport, ScanRequest,
    ScanResult, ScanRunner, is_timeout_reason, parallel_scans, rescan, rescan_file, timeout_reason,
};
pub use settings::{
    DEFAULT_TIMEOUT_SECS, EditorHome, MAX_TIMEOUT_SECS, MIN_TIMEOUT_SECS, PluginSettings,
    ProcessChoice, ProcessMode,
};
pub use slot::{
    CHANGE_RESERVE, DeviceEnd, DeviceState, HostMessenger, InstanceId, LogLevel, MESSAGE_CAPACITY,
    ManagerEnd, ParamPhase, PluginMessage, PluginSlot, QUEUE_HARD_CAP, QUEUE_SOFT_CAP, ReapItem,
    ReaperQueue, STALL_THRESHOLD, StallOutcome, plugin_channel, warm, warmed,
};
pub use soft::{SOFT_FRAME_BUDGET, SoftAnswer, SoftBudget};
pub use standin::{PluginStandIn, stand_in};
pub use threads::{
    AudioThreadGuard, assert_main_thread, is_audio_thread, is_main_thread, mark_main_thread,
};
