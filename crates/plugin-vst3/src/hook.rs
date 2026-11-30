//! Test support: calls a function a test plugin library exports for its tests.
//!
//! The in-repo test plugins export small `extern "C"` functions that set a knob inside the
//! library (how slow an analysis is, say). A test that hosts such a plugin in its own process
//! cannot reach them without `unsafe`, which only this crate may hold, so the one call lives
//! here. The knob lives in the library's own statics, so the library stays loaded once the call
//! has been made: a test may set the knob before the backend loads the plugin, and the backend
//! then finds the library, and the knob, as the call left them.

use crate::module::module_binaries;
use atomik_plugin_host::paths::Os;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// The libraries a hook was called in, kept loaded for the rest of the process.
static KEPT: Mutex<Vec<libloading::Library>> = Mutex::new(Vec::new());

/// Calls `symbol`, an exported `extern "C" fn(u32)` of the plugin module at `path`, with `value`.
/// For tests of the host: nothing in the app calls it.
///
/// # Errors
/// The module cannot be opened or does not export `symbol`.
pub fn call_test_hook(path: &Path, symbol: &str, value: u32) -> Result<(), String> {
    let candidates = module_binaries(path, Os::current(), std::env::consts::ARCH);
    let binary = candidates
        .iter()
        .find(|c| c.is_file())
        .ok_or_else(|| format!("{}: no module binary", path.display()))?;
    let binary = std::path::absolute(binary).unwrap_or_else(|_| binary.clone());
    // SAFETY: the module is a test plugin of this repository; loading it runs its initialisation,
    // as the backend's own load does.
    let library = unsafe { libloading::Library::new(&binary) }.map_err(|e| e.to_string())?;
    let mut name = symbol.as_bytes().to_vec();
    name.push(0);
    let name = name.as_slice();
    {
        // SAFETY: the symbol is looked up by its documented name and called with its documented
        // signature, `extern "C" fn(u32)`, as the test plugin exports it.
        let hook: libloading::Symbol<unsafe extern "C" fn(u32)> =
            unsafe { library.get(name) }.map_err(|e| e.to_string())?;
        // SAFETY: see above.
        unsafe { hook(value) };
    }
    KEPT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(library);
    Ok(())
}
