//! The browser index's worker: keeps [`atomik_library::BrowserIndex`] up to date on its own
//! thread and serves the **All Locations** list.
//!
//! The index is shared with the detail worker (which keeps the waveform pictures in it) behind
//! one mutex ([`SharedIndex`]); the UI thread never takes it. A job that lists the index
//! streams its rows in batches ([`BrowseMsg::Walked`]) and then, when asked, walks the followed
//! locations again: one directory at a time, looking at the cancel epoch between directories,
//! merging each location with [`BrowserIndex::apply_listing`], reading the headers of the
//! files that are new or changed, and saving the file (atomically) when anything changed.
//! A location that cannot be reached (an unplugged drive) is not walked and keeps its files.
//!
//! The file is app data (`browser-index.json`, version 1) beside the library file. Nothing in
//! it is a project: deleting it only means the next walk starts from nothing.

use crate::browser_workers::{BrowseMsg, WALK_BATCH, WALK_CAP};
use atomik_audio_file::{probe_file, read_file_meta};
use atomik_library::{BrowserIndex, FileKind, Found, MAX_ENTRIES, classify};
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// Deepest folder level a walk follows.
const MAX_DEPTH: usize = 32;
/// Files whose headers are read between two looks at the cancel epoch.
const PROBE_SLICE: usize = 64;
/// How long the thread waits for a job before it saves pictures the detail worker added.
const SAVE_AFTER: Duration = Duration::from_secs(2);

/// A request for the `atomik-index` thread.
#[derive(Debug)]
pub(crate) struct IndexJob {
    /// The listing this answers (rows of an older listing are dropped).
    pub(crate) generation: u64,
    /// The locations to follow: the index forgets files outside them.
    pub(crate) roots: Vec<PathBuf>,
    /// Whether to list the index rows to the view.
    pub(crate) list: bool,
    /// Whether to walk the locations again.
    pub(crate) rescan: bool,
    /// The scan epoch the job was made in: a newer epoch cancels the walk.
    pub(crate) epoch: u64,
}

/// The index and what the threads share about it.
pub(crate) struct SharedIndex {
    index: Mutex<BrowserIndex>,
    /// The index changed since it was last saved.
    dirty: AtomicBool,
    /// A walk stops when this is no longer the epoch it started in.
    epoch: AtomicU64,
}

impl SharedIndex {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            index: Mutex::new(BrowserIndex::new()),
            dirty: AtomicBool::new(false),
            epoch: AtomicU64::new(0),
        })
    }

    /// The index, unless a thread panicked while holding it.
    pub(crate) fn lock(&self) -> Option<MutexGuard<'_, BrowserIndex>> {
        self.index.lock().ok()
    }

    /// Marks the index as changed (it is saved soon).
    pub(crate) fn touch(&self) {
        self.dirty.store(true, Ordering::Release);
    }

    /// Starts a new scan epoch: the walk in progress stops.
    pub(crate) fn next_epoch(&self) -> u64 {
        self.epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Stops every walk for good (the browser is going away).
    pub(crate) fn cancel_all(&self) {
        self.epoch.store(u64::MAX, Ordering::Release);
    }

    fn cancelled(&self, epoch: u64) -> bool {
        self.epoch.load(Ordering::Acquire) != epoch
    }
}

/// The modification time of a file in whole seconds since the epoch (0 when unknown).
pub(crate) fn mtime_secs(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// The size and modification time of `path` as the index keeps them.
pub(crate) fn stat_of(path: &Path) -> (u64, u64) {
    std::fs::metadata(path).map_or((0, 0), |m| (m.len(), mtime_secs(&m)))
}

/// What a walk found and whether it ran to the end.
#[derive(Debug, Default)]
pub(crate) struct Walked {
    pub(crate) files: Vec<Found>,
    /// False when it was cancelled or cut at the index's size limit.
    pub(crate) complete: bool,
}

/// Every row-worthy file below `root` (audio, MIDI, tab and library items; no dot names, no
/// folders), at any depth up to [`MAX_DEPTH`]. `cancelled` is asked before each directory.
pub(crate) fn walk_files(root: &Path, cancelled: &dyn Fn() -> bool) -> Walked {
    let mut out = Walked::default();
    let mut dirs: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = dirs.pop() {
        if cancelled() {
            return out;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if file_type.is_dir() {
                if depth < MAX_DEPTH {
                    dirs.push((path, depth + 1));
                }
                continue;
            }
            let Some(kind) = classify(&path, false).filter(|k| *k != FileKind::Folder) else {
                continue;
            };
            if out.files.len() >= MAX_ENTRIES {
                return out;
            }
            let (size, mtime) = entry
                .metadata()
                .map_or((0, 0), |m| (m.len(), mtime_secs(&m)));
            out.files.push(Found {
                path,
                kind,
                size,
                mtime,
            });
        }
    }
    out.complete = true;
    out
}

/// Loads the saved index into `shared` (a missing or damaged file leaves it empty; a damaged
/// one is moved aside as `.bad`, a newer one is left alone and nothing is saved over it).
/// Returns whether saving is allowed.
fn load(path: &Path, shared: &SharedIndex) -> bool {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
    };
    match BrowserIndex::from_json(&text) {
        Ok(index) => {
            if let Some(mut held) = shared.lock() {
                *held = index;
            }
            true
        }
        Err(atomik_library::IndexError::NewerVersion(_)) => false,
        Err(atomik_library::IndexError::Corrupt(_)) => {
            let mut bad = path.as_os_str().to_owned();
            bad.push(".bad");
            let _ = std::fs::remove_file(&bad);
            let _ = std::fs::rename(path, PathBuf::from(bad));
            true
        }
    }
}

fn save(path: &Path, shared: &SharedIndex) {
    shared.dirty.store(false, Ordering::Release);
    let text = shared.lock().and_then(|index| index.to_json().ok());
    if let Some(text) = text {
        let _ = crate::keymap_store::write_atomic(path, &text);
    }
}

/// The thread: waits for jobs, saves what the detail worker added when it is quiet.
pub(crate) fn index_thread(
    rx: &Receiver<IndexJob>,
    tx: &Sender<BrowseMsg>,
    generation: &AtomicU64,
    shared: &SharedIndex,
    file: Option<PathBuf>,
) {
    let writable = file.as_deref().is_none_or(|p| load(p, shared));
    let file = file.filter(|_| writable);
    let mut backlog: VecDeque<IndexJob> = VecDeque::new();
    loop {
        let job = match backlog.pop_front() {
            Some(j) => j,
            None => match rx.recv_timeout(SAVE_AFTER) {
                Ok(j) => j,
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(p) = &file
                        && shared.dirty.load(Ordering::Acquire)
                    {
                        save(p, shared);
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            },
        };
        // Only the newest job is worth running; the older ones are stale.
        let mut job = job;
        while let Ok(newer) = rx.try_recv() {
            if tx.send(BrowseMsg::Done).is_err() {
                return;
            }
            job = newer;
        }
        let ran = catch_unwind(AssertUnwindSafe(|| {
            run(&job, tx, generation, shared, file.as_deref())
        }));
        if ran.unwrap_or(true) && tx.send(BrowseMsg::Done).is_err() {
            return;
        }
    }
    if let Some(p) = &file
        && shared.dirty.load(Ordering::Acquire)
    {
        save(p, shared);
    }
}

/// False when the answer channel is closed.
fn run(
    job: &IndexJob,
    tx: &Sender<BrowseMsg>,
    generation: &AtomicU64,
    shared: &SharedIndex,
    file: Option<&Path>,
) -> bool {
    let stale = || generation.load(Ordering::Acquire) != job.generation;
    if let Some(mut index) = shared.lock() {
        let same = index.roots().len() == job.roots.len()
            && index
                .roots()
                .iter()
                .zip(&job.roots)
                .all(|(r, p)| &r.path == p);
        if !same {
            index.set_roots(&job.roots);
            shared.touch();
        }
    }
    if job.list && !stream_rows(job, tx, &stale, shared) {
        return false;
    }
    if !job.rescan {
        return true;
    }
    let mut offline: Vec<PathBuf> = Vec::new();
    let mut changed = false;
    let mut truncated = false;
    for root in &job.roots {
        if shared.cancelled(job.epoch) {
            return true;
        }
        if !root.is_dir() {
            if let Some(mut index) = shared.lock() {
                index.mark_offline(root);
            }
            offline.push(root.clone());
            continue;
        }
        let walked = walk_files(root, &|| shared.cancelled(job.epoch));
        if !walked.complete && shared.cancelled(job.epoch) {
            return true;
        }
        let Some(diff) = shared
            .lock()
            .map(|mut index| index.apply_listing(root, &walked.files))
        else {
            return true;
        };
        truncated |= diff.truncated;
        if !diff.is_empty() {
            changed = true;
            shared.touch();
        }
        let to_probe: Vec<PathBuf> = diff.needs_probe().cloned().collect();
        for slice in to_probe.chunks(PROBE_SLICE) {
            if shared.cancelled(job.epoch) {
                return true;
            }
            let heads: Vec<_> = slice
                .iter()
                .map(|p| {
                    let audio = matches!(classify(p, false), Some(FileKind::Audio(_)));
                    let info = audio.then(|| probe_file(p).ok()).flatten();
                    let tempo = audio.then(|| read_file_meta(p).tempo_bpm).flatten();
                    (p, info, tempo)
                })
                .collect();
            if let Some(mut index) = shared.lock() {
                for (p, info, tempo) in heads {
                    index.set_meta(p, info, tempo);
                }
                shared.touch();
            }
        }
    }
    if let Some(p) = file
        && shared.dirty.load(Ordering::Acquire)
    {
        save(p, shared);
    }
    tx.send(BrowseMsg::IndexScanned {
        roots: job.roots.clone(),
        changed,
        offline,
        truncated,
    })
    .is_ok()
}

/// Sends the index rows in batches until done, capped or stale. False when the channel is
/// closed.
fn stream_rows(
    job: &IndexJob,
    tx: &Sender<BrowseMsg>,
    stale: &dyn Fn() -> bool,
    shared: &SharedIndex,
) -> bool {
    let mut sent = 0usize;
    while sent < WALK_CAP && !stale() {
        let rows = {
            let Some(index) = shared.lock() else {
                return true;
            };
            index.rows_page(sent, WALK_BATCH.min(WALK_CAP - sent))
        };
        if rows.is_empty() {
            break;
        }
        sent += rows.len();
        if tx
            .send(BrowseMsg::Walked {
                generation: job.generation,
                rows,
            })
            .is_err()
        {
            return false;
        }
    }
    true
}
