//! The start of the real `atomik` program, headless: `atomik --self-test-start` builds the
//! settings, the app core and the shell on the program's own main thread (no window, no audio),
//! prints `start ok` and exits 0. A start that overflows the real main thread (test threads have
//! more stack than it does) or panics shows up here as a failed exit, not as a crash at launch.

use std::process::Command;

const ATOMIK: &str = env!("CARGO_BIN_EXE_atomik");

#[test]
fn the_built_program_starts_headless() {
    let out = Command::new(ATOMIK)
        .arg("--self-test-start")
        .output()
        .expect("run the atomik program");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{:?}\n{stdout}\n{stderr}", out.status);
    assert_eq!(stdout.trim(), atomik_app::platform::START_OK, "{stderr}");
}

#[test]
fn the_flag_is_not_in_the_help() {
    let out = Command::new(ATOMIK)
        .arg("--help")
        .output()
        .expect("run the atomik program");
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(!help.contains("self-test"), "{help}");
}
