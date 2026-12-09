//! Live MCP: lets an MCP client the user connects (Claude Code, for one) work on the song open in
//! the running app, with the assistant's own tools.
//!
//! ```text
//! MCP client ──stdio──> atomik-mcp-bridge ──127.0.0.1:<port>, token──> this module ──> AppCore
//! ```
//!
//! - **The switch.** Settings > Assistant, "Let MCP clients work on the open song", off by
//!   default and asked for with the consent box. While it is off nothing listens.
//! - **The socket** ([`endpoint`]): 127.0.0.1 at a port the system picks, and a token made anew
//!   each run. Both are written to [`PORT_FILE`] next to `settings.json`, which only this user can
//!   read; the file goes when the switch goes off or the program ends. A client first sends one
//!   line, `{"token": "...", "client": "claude-code"}`; a wrong token, or a second client while one
//!   is connected, is answered `{"ok": false, "error": "..."}` and the socket closes. Then the
//!   lines are JSON-RPC 2.0 messages of MCP (`tools/list`, `tools/call`, `ping`, `initialize`).
//! - **The interface thread** ([`session`]): the socket threads only pass lines. Once a frame the
//!   shell hands them to [`session::McpSession`], which runs them inside the same frame budget as
//!   the assistant pane, through the same [`crate::assist::tools::ToolRegistry`] and
//!   [`crate::app_core::AppCore`] calls: the same checks, aliases, anonymised names, the result cut
//!   to the same size, text results. Analyses run on workers and are collected in later frames,
//!   so the interface never waits.
//! - **Nothing is applied by the client.** `propose` and `revise_proposal` only draft proposals:
//!   their cards appear in the Assistant pane, and the user previews, accepts or rejects them
//!   there. No tool of this endpoint accepts or applies anything.
//! - **Requests.** The client's calls are grouped into an assistant request through the request
//!   gate: one begins at the first call and ends after [`IDLE_MS`] without a call, when the client
//!   goes, or when its limits are used up (the next call then begins another, still at most six a
//!   minute). While it runs, the pane cannot send its own.

pub mod endpoint;
pub mod session;

pub use endpoint::{Endpoint, Event};
pub use session::{McpSession, Outcome};

use serde::{Deserialize, Serialize};
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The file that says where the endpoint is, next to `settings.json`.
pub const PORT_FILE: &str = "live-mcp.json";
/// The version of the wire between the bridge and the app.
pub const WIRE_VERSION: u32 = 1;
/// The longest line either side accepts.
pub const MAX_LINE_BYTES: usize = 4 << 20;
/// How long a new connection has to send its token.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// A request of the client ends after this long without a call, in milliseconds.
pub const IDLE_MS: u64 = 60_000;

/// The port file next to a settings file.
pub fn port_file(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name(PORT_FILE)
}

/// What [`PORT_FILE`] holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortFile {
    /// [`WIRE_VERSION`].
    pub version: u32,
    /// The port on 127.0.0.1.
    pub port: u16,
    /// The token a client gives first.
    pub token: String,
    /// The program's process.
    pub pid: u32,
    /// The program and its version (`Atomik Rack 0.5.0`).
    pub app: String,
}

impl PortFile {
    /// Writes the file so that only this user may read it.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // A file left by a run that crashed is replaced, never appended to.
        let _ = std::fs::remove_file(path);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        use std::io::Write;
        let mut file = options.open(path)?;
        file.write_all(text.as_bytes())?;
        file.flush()
    }
}

/// A token of 32 hexadecimal characters from the system's randomness: the standard library seeds
/// the keys of each [`std::collections::hash_map::RandomState`] from the operating system (and
/// the 128-bit SipHash key is what makes the outputs unpredictable); the process id, the address
/// of a local and the clock are mixed in as well.
pub fn new_token() -> String {
    let mut out = String::with_capacity(32);
    let local = 0u8;
    // The clock only adds variety; the secret is the hasher's key.
    #[allow(clippy::disallowed_methods)]
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    for round in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(round);
        h.write_u32(std::process::id());
        h.write_usize(std::ptr::addr_of!(local) as usize);
        h.write_u128(nanos);
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// The command a user runs to connect Claude Code, with the bridge next to the running program.
pub fn claude_command(bridge: &Path) -> String {
    format!("claude mcp add atomik-rack -- \"{}\"", bridge.display())
}

/// The bridge program next to this one (`atomik-mcp-bridge`, `.exe` on Windows).
pub fn bridge_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.with_file_name(format!("atomik-mcp-bridge{}", std::env::consts::EXE_SUFFIX)))
}

#[cfg(test)]
mod tests;
