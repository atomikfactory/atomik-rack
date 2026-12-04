//! Atomik Rack app shell.
//!
//! The crate is split into a window-free, unit-tested core and a thin platform layer:
//!
//! - [`AppCore`] owns the [`atomik_model::Document`], the device [`atomik_device_sdk::Registry`],
//!   the [`atomik_ui::RackView`], the device key ↔ engine id map and the engine
//!   [`atomik_engine::Topology`]. It applies UI actions and file actions and translates every
//!   [`atomik_model::SyncOp`] into calls on an [`EngineSink`].
//! - [`EngineSink`] is implemented by the live session and by [`sink::RecordingSink`] in tests.

pub mod about_box;
pub mod app_core;
pub mod app_icon;
pub mod ara_monitor;
pub mod ara_sched;
pub mod ara_worker;
pub mod archive_worker;
pub mod assist;
pub mod audio_import;
pub mod audio_record;
pub mod audio_relink;
pub mod audio_setup;
pub mod audio_setup_view;
pub mod audio_writer;
pub mod backup_tab;
pub mod bass_read_worker;
pub mod blind_ab;
pub mod browser_index;
pub mod browser_workers;
pub mod camera_gestures;
pub mod camera_gestures_tab;
pub mod camera_midi;
pub mod camera_tab;
pub(crate) mod channels_worker;
pub mod cli;
pub mod clicks;
pub mod clipboard;
pub mod clipboard_os;
pub mod commands;
pub mod context_menus;
pub mod controller_detect;
pub mod controller_driver;
pub mod controller_profile;
pub mod controller_wizard;
pub mod controller_wizard_view;
pub mod cpu_gauge;
pub mod cpu_hint;
pub mod crash;
pub mod cursor_art;
pub mod delivery_worker;
pub mod device_info;
pub mod diagnostics;
pub mod drag_cursor;
pub mod energy_worker;
pub mod export_prefs;
pub mod export_presets;
pub mod export_worker;
pub mod factory;
pub mod factory_knobs;
pub(crate) mod fault_restart;
pub mod focus_follows;
pub mod freeze_worker;
pub mod guide;
pub mod help;
pub mod import_warp;
pub(crate) mod instrument_import;
pub mod interface_tab;
pub mod keyboard_tab;
pub mod keymap_store;
pub mod kick_bass;
pub mod library_store;
pub mod logging;
pub mod manual;
pub mod masking_worker;
pub mod master_keyboard;
pub mod memory_limits;
pub mod performance;
pub use atomik_ui::menu_layout;
pub mod card_picture;
pub mod language_tab;
pub mod listen;
pub mod menubar;
pub mod midi;
pub mod midi_control;
pub mod midi_file;
pub mod mixcheck_worker;
#[cfg(test)]
pub(crate) mod offline_sink;
pub mod palette;
pub mod platform;
pub mod plugin_cache_writer;
pub mod plugin_setup;
#[cfg(test)]
pub(crate) mod plugin_test_support;
pub mod plugins_user;
pub mod practice;
pub mod preview_notes;
pub mod recent;
pub mod record;
pub mod record_over;
pub mod record_space;
pub mod recovery;
pub mod session;
pub mod settings;
pub mod settings_dialog;
pub mod shell;
pub mod sink;
pub mod sound_worker;
pub mod spectrum_reference;
pub mod stage_timer;
pub mod start_screen;
pub mod startup;
pub mod status;
pub mod stems_link;
pub mod stems_ml_link;
pub(crate) mod stems_worker;
pub mod stream_source;
pub mod stress;
pub mod surface;
pub mod tab_file;
pub mod tap_tempo;
pub mod target;
#[cfg(test)]
pub(crate) mod test_backend;
pub mod text_clipboard;
pub mod themes;
pub mod themes_tab;
pub mod tonal_targets;
pub mod trainer_click;
pub mod transition_choice;
pub mod translate;
pub mod ui_activity;
pub mod ui_guard;
pub mod ui_stall;
pub mod ui_state;
pub mod update_check;
pub mod update_notice;
pub mod updates_tab;
pub mod video_tab;
pub mod video_worker;
pub mod vision_link;
pub mod windows;
pub mod workflow_tab;
pub mod workspace;

pub use crate::app_core::{AppCore, AppError};
pub use crate::sink::EngineSink;
