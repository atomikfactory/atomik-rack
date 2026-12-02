//! Windows only: embeds the application icon in `atomik.exe`, so Explorer, the taskbar, the Start
//! menu and the installer show it, and a manifest asking for Common Controls version 6 in every
//! program of this package (the Save / Don't Save / Cancel box is a task dialog). On every
//! other platform this build script does nothing. It also gives the Windows program's main thread
//! the 8 MiB stack the other systems give theirs.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=windows/atomik.rc");
    println!("cargo:rerun-if-changed=../../assets/icon/atomik-rack.ico");
    println!("cargo:rerun-if-changed=windows/atomik.manifest");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets the manifest directory");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{dir}\\windows\\atomik.manifest");
        // The main thread runs the whole start (settings, the app state, the window) and the UI.
        // Windows gives it 1 MiB by default, macOS and Linux 8 MiB: a start that fits on the other
        // systems overflowed it. 8 MiB here too (reserved address space; only what is touched is
        // committed). `tests/startup_stack.rs` keeps the start well inside half of it.
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
    }
    #[cfg(windows)]
    embed_resource::compile_for("windows/atomik.rc", ["atomik"], embed_resource::NONE)
        .manifest_required()
        .expect("embed the application icon");
}
