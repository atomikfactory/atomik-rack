//! Large plugin states kept as files of the project bundle (project format 48).
//!
//! A plugin's state is opaque bytes. A small one is written inside the project text as base64
//! (see [`crate::plugin_io`]); one above [`INLINE_STATE_BYTES`] is a **state file** instead: a file
//! of the bundle's `PluginState/` folder named by the SHA-256 of its bytes, like an audio asset
//! or an ARA archive, and the plugin object says which one with `"state_file": {"hash": "<64
//! hex>", "bytes": 12345678}`. The text stays small however large the state is, and two saves of
//! an unchanged state write nothing.
//!
//! The document always holds the bytes (shared, [`crate::PluginDoc::state`]): the model never
//! touches a disk. Reading and writing go through the thread that calls:
//!
//! - [`load_project_with_state_files`] reads a project with a [`StateFiles`] source: the
//!   closure that gives the bytes of a file (the app's reads the bundle), and a ceiling for what
//!   all the states of the project may hold at once. A file the source does not have is a load
//!   warning and the plugin starts with no state; a file that is not what its name says is a load
//!   error. [`crate::load_project`], which has no source, refuses a project that names a state
//!   file.
//! - [`save_project_collecting`] writes a project and returns the files its text names, with
//!   the shared bytes of each, so the caller stores them next to the text. [`crate::save_project`]
//!   writes the same text and drops the list.
//!
//! The hash of a state is computed once per state: [`state_hash`] remembers the last few it
//! gave, keyed by the shared allocation, so saving a project again (or an autosave) does not read
//! a 500 MiB state through the hash again.

use crate::patch::{JsonPath, object, string, uint};
use crate::plugin::{MAX_PLUGIN_STATE_BYTES, MAX_PROJECT_PLUGIN_STATE_BYTES};
use crate::{ModelError, RackDoc, is_valid_asset_hash};
use atomik_device_sdk::{PluginStateBlob, Registry};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

/// The folder of the bundle that holds the state files.
pub const STATE_FILE_DIR: &str = "PluginState";
/// The largest state the project text holds inline; a bigger one is a state file (1 MiB: base64
/// makes it 1.4 MiB of text, which a project still opens and saves in a blink, while a state of
/// tens of megabytes would make every save and every autosave rewrite and re-parse it).
pub const INLINE_STATE_BYTES: u64 = 1024 * 1024;
/// Most hashes [`state_hash`] remembers.
const MEMO_LIMIT: usize = 32;

/// A state file a project names: what the plugin object's `"state_file"` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateFileRef {
    /// 64 lowercase hex digits: the SHA-256 of the file's bytes, and its name.
    pub hash: String,
    /// The file's size in bytes.
    pub bytes: u64,
}

/// A state file a saved project names, with the bytes to store under that name.
#[derive(Debug, Clone)]
pub struct StateFile {
    /// What the project text says about the file.
    pub name: StateFileRef,
    /// The state itself, shared with the document.
    pub blob: Arc<PluginStateBlob>,
}

/// Why a [`StateFiles`] source gave no bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateFileError {
    /// The file is not in the bundle. The project still opens: the plugin has no state, and the
    /// load says so.
    Missing,
    /// The file is there and cannot be used (unreadable, or its bytes are not what its name
    /// says). The project does not open.
    Bad(String),
}

/// What a file read of a [`StateFiles`] source answers.
pub type StateFileRead = Result<Vec<u8>, StateFileError>;

/// Where the bytes of a state file come from while a project loads.
pub struct StateFiles {
    /// Gives the bytes of a file. They must hash to the file's name (the source checks, as it has
    /// to read them anyway); the loader checks the length.
    pub read: Box<dyn FnMut(&StateFileRef) -> StateFileRead>,
    /// The most the states of the project may hold in memory together, in bytes. A project that
    /// needs more is refused before any file is read.
    pub memory_limit: u64,
}

struct LoadCtx {
    files: StateFiles,
    total: u64,
    warnings: Vec<String>,
}

thread_local! {
    static LOADING: RefCell<Option<LoadCtx>> = const { RefCell::new(None) };
    static SAVING: RefCell<Option<Vec<StateFile>>> = const { RefCell::new(None) };
}

/// Puts the load context back to none when a load ends, a panic included.
struct LoadScope;

impl Drop for LoadScope {
    fn drop(&mut self) {
        LOADING.with(|c| c.borrow_mut().take());
    }
}

/// The same for the list a save collects.
struct SaveScope;

impl Drop for SaveScope {
    fn drop(&mut self) {
        SAVING.with(|c| c.borrow_mut().take());
    }
}

/// Lowercase SHA-256 hex of `bytes`.
pub fn bytes_hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(b & 15), 16).unwrap_or('0'));
    }
    out
}

type Memo = Vec<(Weak<PluginStateBlob>, String)>;

fn memo() -> MutexGuard<'static, Memo> {
    static MEMO: Mutex<Memo> = Mutex::new(Vec::new());
    MEMO.lock().unwrap_or_else(PoisonError::into_inner)
}

fn remember(blob: &Arc<PluginStateBlob>, hash: &str) {
    let weak = Arc::downgrade(blob);
    let mut m = memo();
    m.retain(|(w, _)| w.strong_count() > 0);
    if m.iter().any(|(w, _)| Weak::ptr_eq(w, &weak)) {
        return;
    }
    if m.len() >= MEMO_LIMIT {
        m.remove(0);
    }
    m.push((weak, hash.to_owned()));
}

/// The SHA-256 hex of the state's bytes: its state file's name. Computed once per shared state.
pub fn state_hash(blob: &Arc<PluginStateBlob>) -> String {
    let weak = Arc::downgrade(blob);
    let known = memo()
        .iter()
        .find(|(w, _)| Weak::ptr_eq(w, &weak))
        .map(|(_, h)| h.clone());
    if let Some(hash) = known {
        return hash;
    }
    // Hashed outside the lock: it takes long, and another save may ask meanwhile.
    let hash = bytes_hash(&blob.0);
    remember(blob, &hash);
    hash
}

/// Whether a state of this size is stored as a file.
pub fn is_file_sized(bytes: u64) -> bool {
    bytes > INLINE_STATE_BYTES
}

/// Writes a plugin's state: inline when it is small (returns `None`), else the state file it is
/// (returns its name, and notes it for [`save_project_collecting`]).
pub(crate) fn file_for(blob: &Arc<PluginStateBlob>) -> Option<StateFileRef> {
    let bytes = blob.0.len() as u64;
    if !is_file_sized(bytes) {
        return None;
    }
    let name = StateFileRef {
        hash: state_hash(blob),
        bytes,
    };
    SAVING.with(|c| {
        if let Some(list) = c.borrow_mut().as_mut()
            && !list.iter().any(|f| f.name == name)
        {
            list.push(StateFile {
                name: name.clone(),
                blob: Arc::clone(blob),
            });
        }
    });
    Some(name)
}

/// Reads a plugin object's `"state_file"`.
pub(crate) fn read_ref(v: &Value, path: &JsonPath) -> Result<StateFileRef, ModelError> {
    let o = object(v, path, &["hash", "bytes"], &["hash", "bytes"])?;
    let hash_path = path.field("hash");
    let hash = string(&o["hash"], &hash_path)?;
    if !is_valid_asset_hash(hash) {
        return Err(hash_path.error(format!(
            "{hash:?} is not a valid state file name (64 lowercase hex digits)"
        )));
    }
    let bytes_path = path.field("bytes");
    let bytes = uint(&o["bytes"], &bytes_path, MAX_PLUGIN_STATE_BYTES)?;
    if bytes == 0 {
        return Err(bytes_path.error("a state file holds at least one byte"));
    }
    Ok(StateFileRef {
        hash: hash.to_owned(),
        bytes,
    })
}

/// The state the file `r` holds, through the source of the load in progress. `None` (with a
/// warning) when the source does not have the file.
pub(crate) fn resolve(
    r: &StateFileRef,
    path: &JsonPath,
) -> Result<Option<Arc<PluginStateBlob>>, ModelError> {
    LOADING.with(|c| {
        let mut slot = c.borrow_mut();
        let Some(ctx) = slot.as_mut() else {
            return Err(path.error(
                "the state is a file of the project's bundle folder, and the project was read \
                 without it (open it from its file)",
            ));
        };
        ctx.total = ctx.total.saturating_add(r.bytes);
        if ctx.total > MAX_PROJECT_PLUGIN_STATE_BYTES {
            return Err(path.error(format!(
                "the plugin states of the project total {} bytes; the limit is {}",
                ctx.total, MAX_PROJECT_PLUGIN_STATE_BYTES
            )));
        }
        if ctx.total > ctx.files.memory_limit {
            return Err(path.error(format!(
                "the plugin states of the project need {} bytes of memory; this computer can give {}",
                ctx.total, ctx.files.memory_limit
            )));
        }
        match (ctx.files.read)(r) {
            Ok(bytes) if bytes.len() as u64 == r.bytes => {
                let blob = Arc::new(PluginStateBlob(bytes));
                remember(&blob, &r.hash);
                Ok(Some(blob))
            }
            Ok(bytes) => Err(path.error(format!(
                "the state file {} holds {} bytes, the project says {}",
                r.hash,
                bytes.len(),
                r.bytes
            ))),
            Err(StateFileError::Missing) => {
                ctx.total -= r.bytes;
                ctx.warnings.push(format!(
                    "{path}: the state file {} is not in the project's folder; the plugin starts without its state",
                    r.hash
                ));
                Ok(None)
            }
            Err(StateFileError::Bad(why)) => Err(path.error(format!(
                "the state file {} cannot be used: {why}",
                r.hash
            ))),
        }
    })
}

/// [`crate::load_project_with_warnings`] with the state files of the project read through
/// `files` (see the module docs). The warnings of the files that are missing come after those of
/// the project.
///
/// # Errors
/// The project is malformed, or a state file it names cannot be used.
pub fn load_project_with_state_files(
    json: &str,
    registry: &Registry,
    files: StateFiles,
) -> Result<(RackDoc, Vec<String>), ModelError> {
    LOADING.with(|c| {
        *c.borrow_mut() = Some(LoadCtx {
            files,
            total: 0,
            warnings: Vec::new(),
        });
    });
    let _scope = LoadScope;
    let (doc, mut warnings) = crate::load_project_with_warnings(json, registry)?;
    let extra = LOADING.with(|c| {
        c.borrow_mut()
            .as_mut()
            .map(|ctx| std::mem::take(&mut ctx.warnings))
            .unwrap_or_default()
    });
    warnings.extend(extra);
    Ok((doc, warnings))
}

/// [`crate::save_project`] and the state files its text names, each once, in the order the text
/// first names them. The caller stores each file as `PluginState/<hash>` in the bundle (unless a
/// file of that name and size is there).
pub fn save_project_collecting(doc: &RackDoc) -> (String, Vec<StateFile>) {
    SAVING.with(|c| *c.borrow_mut() = Some(Vec::new()));
    let _scope = SaveScope;
    let text = crate::save_project(doc);
    let files = SAVING.with(|c| c.borrow_mut().take()).unwrap_or_default();
    (text, files)
}

/// [`crate::save_project_checked`] and the state files its text names (see
/// [`save_project_collecting`]).
///
/// # Errors
/// [`ModelError::Invalid`] listing the violations.
pub fn save_project_checked_collecting(
    doc: &RackDoc,
) -> Result<(String, Vec<StateFile>), ModelError> {
    SAVING.with(|c| *c.borrow_mut() = Some(Vec::new()));
    let _scope = SaveScope;
    let text = crate::save_project_checked(doc)?;
    let files = SAVING.with(|c| c.borrow_mut().take()).unwrap_or_default();
    Ok((text, files))
}

impl RackDoc {
    /// Whether any plugin state of the document is stored as a state file when it is saved.
    pub fn uses_state_files(&self) -> bool {
        self.plugin_devices().iter().any(|(_, d)| {
            d.plugin
                .as_ref()
                .and_then(|p| p.state.as_ref())
                .is_some_and(|s| is_file_sized(s.0.len() as u64))
        })
    }
}

/// [`crate::load_project_with_warnings`] for a reader that has no bundle (a tool that checks or
/// renders a project text): a state file the project names is not read, and the plugin has no
/// state. The warnings say which.
///
/// # Errors
/// The project is malformed.
pub fn load_project_without_state_files(
    json: &str,
    registry: &Registry,
) -> Result<(RackDoc, Vec<String>), ModelError> {
    load_project_with_state_files(
        json,
        registry,
        StateFiles {
            read: Box::new(|_| Err(StateFileError::Missing)),
            memory_limit: u64::MAX,
        },
    )
}
