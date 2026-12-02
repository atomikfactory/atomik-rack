//! The start of the app (the app state and the shell, built the way `platform::run` builds them)
//! fits in half of the main thread's stack. The Windows build gives the main thread 8 MiB (see
//! `build.rs`); a start that needed more than its old 1 MiB overflowed it there and nowhere else,
//! because test threads and the other systems have more. This keeps the start well inside the
//! budget on every system, so growth shows up here and not as a crash at launch.

use atomik_app::AppCore;
use atomik_app::session::{LiveSession, NullBackend};
use atomik_app::settings::AudioSettings;
use atomik_app::shell::{Shell, ShellOptions};

/// Half of the 8 MiB the Windows build gives the main thread.
const BUDGET: usize = 4 << 20;

#[test]
fn the_start_fits_in_half_of_the_main_thread_stack() {
    let started = std::thread::Builder::new()
        .name("startup-stack".into())
        .stack_size(BUDGET)
        .spawn(|| {
            let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
            let core = AppCore::with_doc(session, atomik_model::new_project_doc(), None);
            let shell = Shell::new(
                core,
                ShellOptions {
                    os: None,
                    profile: None,
                    in_window_menu: true,
                    settings_path: None,
                    ui_state_path: None,
                    library_path: None,
                    library_root: None,
                },
            );
            drop(shell);
        })
        .expect("spawn the start thread");
    started.join().expect("the start fits in the stack budget");
}
