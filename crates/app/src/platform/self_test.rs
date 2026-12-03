//! The hidden `atomik --self-test-start` run: the state the app builds before its window opens
//! (the settings, the app core and the shell, the way [`super::run`] builds them), on the real
//! main thread of the real program, with no window, no event loop and no audio. It exists so
//! that CI runs the start of the shipped binary: a start that needs more stack than the main
//! thread has, or that panics, fails here and not on the first launch of a user.

use crate::app_core::AppCore;
use crate::session::{LiveSession, NullBackend};
use crate::settings;
use crate::shell::{Shell, ShellOptions};
use crate::ui_state::{library_path, ui_state_path};

/// The line a successful run prints.
pub const START_OK: &str = "start ok";

/// The stack of the main thread of the Windows build before it was raised to 8 MiB. The start
/// is also built once on a thread of this size, so that growth is caught in the optimised
/// program too (a test thread builds with another profile and other inlining).
const OLD_MAIN_STACK: usize = 1 << 20;

/// Builds the start state with every file in a temporary folder (removed afterwards), first on
/// this thread (the real main thread) and then on a thread with [`OLD_MAIN_STACK`], and drops
/// it again.
pub fn self_test_start() -> Result<(), String> {
    let folder = std::env::temp_dir().join(format!("atomik-self-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let result = build(&folder).and_then(|()| {
        let small = folder.clone();
        std::thread::Builder::new()
            .name("self-test-small-stack".into())
            .stack_size(OLD_MAIN_STACK)
            .spawn(move || build(&small))
            .map_err(|e| format!("start thread: {e}"))?
            .join()
            .map_err(|_| "the start did not fit in 1 MiB of stack".to_string())?
    });
    let _ = std::fs::remove_dir_all(&folder);
    result
}

fn build(folder: &std::path::Path) -> Result<(), String> {
    let settings_path = folder.join("settings.json");
    let (saved, error) = settings::load(&settings_path);
    if let Some(e) = error {
        return Err(format!("settings: {e}"));
    }
    // No audio: the null backend opens no device.
    let session = LiveSession::new(NullBackend, saved, false);
    let core = AppCore::with_doc(session, atomik_model::new_project_doc(), None);
    let mut shell = Shell::new(
        core,
        ShellOptions {
            os: None,
            profile: None,
            in_window_menu: !cfg!(target_os = "macos"),
            ui_state_path: Some(ui_state_path(&settings_path)),
            library_path: Some(library_path(&settings_path)),
            library_root: None,
            settings_path: Some(settings_path),
        },
    );
    shell.apply_language_globally();
    shell.start_without_project_with(false);
    drop(shell);
    Ok(())
}
