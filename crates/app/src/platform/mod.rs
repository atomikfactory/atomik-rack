//! The platform layer: winit window and events, vello/wgpu rendering, file dialogs (rfd) and,
//! on macOS, native menus (muda). Not unit-tested (window and GPU); everything it calls is.

mod app;
mod cursor;
mod dock_frames;
pub mod gpu;
pub mod gpu_recovery;
pub mod gpu_select;
mod learn_strips;
pub mod memory;
mod native_child;
#[cfg(target_os = "macos")]
mod native_menu;
mod plugin_windows;
mod preset_popup;
mod self_test;
mod window_logic;

pub use app::run;
pub use self_test::{START_OK, self_test_start};
