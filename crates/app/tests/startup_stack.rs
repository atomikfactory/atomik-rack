//! The start of the app (the app state and the shell, built the way `platform::run` builds them)
//! fits in 1 MiB of stack. The Windows build gives the main thread 8 MiB (see `build.rs`); a
//! start that needed more than its old 1 MiB overflowed it there and nowhere else, because test
//! threads and the other systems have more. 1 MiB is the budget, not the stack of the program:
//! growth shows up here and not as a crash at launch. Big values (arrays of patterns, whole
//! views) are built on the heap, not by value on the start path.

use atomik_app::AppCore;
use atomik_app::session::{LiveSession, NullBackend};
use atomik_app::settings::AudioSettings;
use atomik_app::shell::{Shell, ShellOptions};

/// The stack the Windows main thread had before the build raised it to 8 MiB.
const BUDGET: usize = 1 << 20;

/// Builds the core (with `players` stress player chains when set) and the shell on a thread
/// with exactly [`BUDGET`] bytes of stack.
fn start_on_a_small_stack(players: bool) {
    let started = std::thread::Builder::new()
        .name("startup-stack".into())
        .stack_size(BUDGET)
        .spawn(move || {
            let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
            let mut core = AppCore::with_doc(session, atomik_model::new_project_doc(), None);
            if players {
                atomik_app::stress::add_stress_players(&mut core).expect("the player chains");
            }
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

#[test]
fn the_start_fits_in_one_mebibyte_of_stack() {
    start_on_a_small_stack(false);
}

#[test]
fn a_start_with_players_fits_in_one_mebibyte_of_stack() {
    start_on_a_small_stack(true);
}
