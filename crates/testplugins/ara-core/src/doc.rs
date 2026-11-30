//! The document of the test plug-in: the model graph the host builds through the document
//! controller, the analysis threads, the queue of edits made by the editor instance, and the
//! snapshot a test reads.
//!
//! Host references are kept as addresses (`usize`) so the state is `Send` without ceremony; they
//! are turned back into the interface's reference types where the plug-in calls the host.

use crate::check::report;
use crate::host::HostSide;
use crate::instance::InstanceCore;
use crate::model::{Edit, preserves_signal};
use atomik_ara_api::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

/// Which behaviour a factory of the test plug-in library has: the normal plug-in, the older
/// archive format, or one of the misbehaving variants the host must survive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    /// The plug-in as it should be.
    Normal = 0,
    /// Writes the older archive format and knows no older one.
    Legacy = 1,
    /// Aborts the process inside `restoreObjectsFromArchive`.
    CrashInRestore = 2,
    /// Aborts the process on its analysis (reader) thread.
    CrashOnReader = 3,
    /// Never returns from `endEditing`.
    HangInEndEditing = 4,
    /// Reports API generation 1.0 only.
    OldGenerationOnly = 5,
    /// Returns a short table for its document controller interface.
    ShortTable = 6,
}

impl Flavor {
    /// Every flavor, in index order.
    pub const ALL: [Flavor; 7] = [
        Flavor::Normal,
        Flavor::Legacy,
        Flavor::CrashInRestore,
        Flavor::CrashOnReader,
        Flavor::HangInEndEditing,
        Flavor::OldGenerationOnly,
        Flavor::ShortTable,
    ];

    /// The flavor of an index of [`Flavor::ALL`].
    pub fn from_index(i: u8) -> Self {
        Self::ALL
            .get(usize::from(i))
            .copied()
            .unwrap_or(Flavor::Normal)
    }

    /// The plug-in's name: the name of its audio class and the factory's `plugInName`.
    pub const fn name(self) -> &'static str {
        match self {
            Flavor::Normal => "Atomik Test ARA",
            Flavor::Legacy => "Atomik Test ARA Legacy",
            Flavor::CrashInRestore => "Atomik Test ARA Crash In Restore",
            Flavor::CrashOnReader => "Atomik Test ARA Crash On Reader",
            Flavor::HangInEndEditing => "Atomik Test ARA Hang In Edit",
            Flavor::OldGenerationOnly => "Atomik Test ARA Old Generation",
            Flavor::ShortTable => "Atomik Test ARA Short Table",
        }
    }

    /// The archive version the flavor writes.
    pub const fn archive_version(self) -> u32 {
        match self {
            Flavor::Legacy => 1,
            _ => 2,
        }
    }
}

/// What a test sets to make the analysis slow: milliseconds slept between chunks.
static ANALYSIS_DELAY_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Sets the pause between the chunks of the analysis of a source (test hook; 0 is full speed).
pub fn set_analysis_delay_ms(ms: u32) {
    ANALYSIS_DELAY_MS.store(ms, Ordering::SeqCst);
}

/// Frames the analysis reads per chunk.
const CHUNK: usize = 4096;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// ----- the objects ----------------------------------------------------------------------------------

pub(crate) struct Context {
    pub host: usize,
    pub name: String,
    pub order: i32,
    pub tempo: Vec<(f64, f64)>,
    pub bars: Vec<(i32, i32, f64)>,
}

pub(crate) struct Sequence {
    pub name: String,
    pub order: i32,
    pub context: usize,
}

pub(crate) struct Source {
    pub host: usize,
    pub id: String,
    pub name: String,
    pub frames: i64,
    pub rate: f64,
    pub channels: i32,
    pub merits64: bool,
    /// Sample access, shared with the prefetch threads (they check it before they read).
    pub access: Arc<AtomicBool>,
    pub deactivated: bool,
    pub analysis: Option<Analysis>,
    pub analyzed: bool,
}

pub(crate) struct Modification {
    pub host: usize,
    pub source: usize,
    pub id: String,
    pub name: String,
    pub edits: Vec<Edit>,
    pub deactivated: bool,
}

pub(crate) struct Region {
    pub host: usize,
    pub modification: usize,
    pub sequence: usize,
    pub name: String,
    pub flags: i32,
    pub mod_start: f64,
    pub mod_duration: f64,
    pub play_start: f64,
    pub play_duration: f64,
}

/// A content reader the plug-in handed out (it has no events: the analysis finds no notes).
pub(crate) struct Reader;

/// The analysis of one source: a thread that reads the whole source in chunks.
pub(crate) struct Analysis {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// What the editor view was told is selected, as keys of the document's own objects.
#[derive(Default, Clone)]
pub(crate) struct Selection {
    pub regions: Vec<usize>,
    pub sequences: Vec<usize>,
    pub range: Option<(f64, f64)>,
}

/// The mutable model of a document.
#[derive(Default)]
pub(crate) struct State {
    pub editing: bool,
    pub restoring: bool,
    pub notifying: bool,
    pub name: String,
    pub contexts: BTreeMap<usize, Box<Context>>,
    pub sequences: BTreeMap<usize, Box<Sequence>>,
    pub sources: BTreeMap<usize, Box<Source>>,
    pub modifications: BTreeMap<usize, Box<Modification>>,
    pub regions: BTreeMap<usize, Box<Region>>,
    pub readers: BTreeMap<usize, Box<Reader>>,
    pub selection: Selection,
    /// Modifications changed by edits since the last `notifyModelUpdates`.
    pub changed: Vec<usize>,
}

/// A request an instance makes of the document: the editor instance's trigger.
pub(crate) enum Command {
    /// Add an edit to the modifications of the host's selection, or of every modification.
    Apply { edit: Edit, everything: bool },
}

/// A progress notice of an analysis thread, delivered inside `notifyModelUpdates`.
pub(crate) struct Progress {
    pub source: usize,
    pub state: ARAAnalysisProgressState,
    pub value: f32,
}

/// A number that names the calling thread, from the plug-in's own counter.
///
/// The standard library's current-thread handle is not used on the host's threads: the first
/// use on a thread makes the library's copy of the standard library register a clean-up for that
/// thread's exit with the operating system, and on Linux nothing removes it when the library is
/// unloaded, so a host thread that outlives the library crashes when it ends. A `Cell` of a plain
/// integer with a constant initialiser needs no clean-up at all.
pub(crate) fn thread_number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    thread_local! {
        static NUMBER: Cell<u64> = const { Cell::new(0) };
    }
    NUMBER.with(|n| {
        if n.get() == 0 {
            n.set(NEXT.fetch_add(1, Ordering::Relaxed));
        }
        n.get()
    })
}

/// The document controller's own object.
pub(crate) struct Doc {
    pub flavor: Flavor,
    pub host: HostSide,
    pub generation: i32,
    pub thread: u64,
    pub state: Mutex<State>,
    pub destroyed: AtomicBool,
    pub instances: Mutex<Vec<Weak<InstanceCore>>>,
    pub commands: Mutex<Vec<Command>>,
    pub progress: Arc<Mutex<Vec<Progress>>>,
    pub block: Mutex<Option<SendBlock>>,
    pub key: AtomicUsize,
}

/// The `ARADocumentControllerInstance` the factory hands back, kept alive by its document.
#[allow(dead_code)]
pub(crate) struct SendBlock(pub Box<ARADocumentControllerInstance>);
// SAFETY: the block holds a reference and a pointer to a static table; it is only read.
unsafe impl Send for SendBlock {}

impl Doc {
    pub(crate) fn new(flavor: Flavor, host: HostSide, generation: i32, name: String) -> Self {
        Self {
            flavor,
            host,
            generation,
            thread: thread_number(),
            state: Mutex::new(State {
                name,
                ..State::default()
            }),
            destroyed: AtomicBool::new(false),
            instances: Mutex::new(Vec::new()),
            commands: Mutex::new(Vec::new()),
            progress: Arc::new(Mutex::new(Vec::new())),
            block: Mutex::new(None),
            key: AtomicUsize::new(0),
        }
    }

    /// Reports a call from a thread other than the one the document was created on.
    pub(crate) fn check_thread(&self, call: &str) {
        if thread_number() != self.thread {
            report(
                kARAAssertInvalidThread,
                format!("{call} called from a thread other than the document's"),
            );
        }
    }

    /// Reports a call that needs an edit cycle and is made outside one.
    pub(crate) fn need_editing(&self, st: &State, call: &str) -> bool {
        if !st.editing {
            report(
                kARAAssertInvalidState,
                format!("{call} outside an edit cycle"),
            );
            return false;
        }
        true
    }

    pub(crate) fn live_instances(&self) -> Vec<Arc<InstanceCore>> {
        let mut list = lock(&self.instances);
        list.retain(|w| w.strong_count() > 0);
        list.iter().filter_map(Weak::upgrade).collect()
    }

    // ----- sample access and analysis --------------------------------------------------------------

    /// Turns the plug-in's sample access to a source on or off: not an edit, synchronous. Turning
    /// it off stops the analysis and has every instance give up its readers of the source before
    /// the call returns.
    pub(crate) fn set_access(&self, key: usize, on: bool) {
        let instances = self.live_instances();
        let mut st = lock(&self.state);
        let analysis_cancel;
        let analysis_thread;
        let progress = Arc::clone(&self.progress);
        let host = self.host;
        let flavor = self.flavor;
        {
            let Some(src) = st.sources.get_mut(&key) else {
                return;
            };
            if on {
                src.access.store(true, Ordering::SeqCst);
                if src.analysis.is_none() && !src.analyzed {
                    let cancel = Arc::new(AtomicBool::new(false));
                    let (host_src, wide, frames, channels) =
                        (src.host, src.merits64, src.frames, src.channels);
                    let c2 = Arc::clone(&cancel);
                    let thread = std::thread::Builder::new()
                        .name("ara-analysis".into())
                        .spawn(move || {
                            analyse(
                                host, host_src, wide, frames, channels, flavor, &c2, &progress, key,
                            );
                        })
                        .ok();
                    src.analysis = Some(Analysis { cancel, thread });
                }
                return;
            }
            src.access.store(false, Ordering::SeqCst);
            analysis_cancel = src.analysis.as_ref().map(|a| Arc::clone(&a.cancel));
            analysis_thread = src.analysis.as_mut().and_then(|a| a.thread.take());
            src.analysis = None;
            // The analysis starts again from nothing next time.
            src.analyzed = false;
        }
        drop(st);
        if let Some(c) = analysis_cancel {
            c.store(true, Ordering::SeqCst);
        }
        if let Some(t) = analysis_thread {
            let _ = t.join();
        }
        for i in instances {
            i.release_source(key);
        }
    }

    /// Stops every analysis (the document is being destroyed).
    pub(crate) fn stop_analyses(&self) {
        let keys: Vec<usize> = lock(&self.state).sources.keys().copied().collect();
        for k in keys {
            self.set_access(k, false);
        }
    }

    /// Takes the progress notices the analysis threads left and marks finished analyses.
    pub(crate) fn drain_progress(&self) -> Vec<Progress> {
        let notes = std::mem::take(&mut *lock(&self.progress));
        let mut st = lock(&self.state);
        for n in &notes {
            if n.state == kARAAnalysisProgressCompleted
                && let Some(s) = st.sources.get_mut(&n.source)
            {
                s.analyzed = true;
                let finished = s.analysis.as_mut().and_then(|a| a.thread.take());
                s.analysis = None;
                if let Some(t) = finished {
                    drop(st);
                    let _ = t.join();
                    st = lock(&self.state);
                }
            }
        }
        notes
    }

    // ----- the editor instance's edits -------------------------------------------------------------

    /// Applies the queued commands of the editor instance and returns the keys of the
    /// modifications they changed. Called inside `notifyModelUpdates`.
    pub(crate) fn apply_commands(&self) -> bool {
        let commands = std::mem::take(&mut *lock(&self.commands));
        if commands.is_empty() {
            return false;
        }
        let mut st = lock(&self.state);
        let mut any = false;
        for c in commands {
            let Command::Apply { edit, everything } = c;
            let targets: Vec<usize> = if everything {
                st.modifications
                    .iter()
                    .filter(|(_, m)| !m.deactivated)
                    .map(|(k, _)| *k)
                    .collect()
            } else {
                let mut keys = Vec::new();
                let sel = st.selection.clone();
                for r in &sel.regions {
                    if let Some(region) = st.regions.get(r) {
                        keys.push(region.modification);
                    }
                }
                for s in &sel.sequences {
                    for region in st.regions.values().filter(|r| r.sequence == *s) {
                        keys.push(region.modification);
                    }
                }
                keys.sort_unstable();
                keys.dedup();
                keys
            };
            for k in targets {
                if let Some(m) = st.modifications.get_mut(&k) {
                    m.edits.push(edit);
                    st.changed.push(k);
                    any = true;
                }
            }
        }
        any
    }

    /// Tells the host what changed, from inside `notifyModelUpdates`: the modifications whose
    /// edits changed (in modification time), the regions that show them (in playback time) and,
    /// for an API 2.3 session, the private data.
    pub(crate) fn report_changes(&self) {
        let changed = {
            let mut st = lock(&self.state);
            let mut keys = std::mem::take(&mut st.changed);
            keys.sort_unstable();
            keys.dedup();
            keys
        };
        if changed.is_empty() {
            return;
        }
        // Only the signal changed: everything else of the content stays as it was.
        let flags = kARAContentUpdateNoteScopeRemainsUnchanged
            | kARAContentUpdateTimingScopeRemainsUnchanged
            | kARAContentUpdateTuningScopeRemainsUnchanged
            | kARAContentUpdateHarmonicScopeRemainsUnchanged;
        let mut notices: Vec<(usize, Option<(f64, f64)>)> = Vec::new();
        let mut region_notices: Vec<(usize, Option<(f64, f64)>)> = Vec::new();
        {
            let st = lock(&self.state);
            for k in &changed {
                let Some(m) = st.modifications.get(k) else {
                    continue;
                };
                // The whole modification: edits can be far apart and the plug-in may say so.
                notices.push((m.host, None));
                for r in st.regions.values().filter(|r| r.modification == *k) {
                    region_notices.push((r.host, Some((r.play_start, r.play_duration))));
                }
            }
        }
        for (host, range) in notices {
            self.host.modification_content_changed(
                ARAAudioModificationHostRef(host as *mut _),
                range,
                flags,
            );
        }
        for (host, range) in region_notices {
            self.host.region_content_changed(
                ARAPlaybackRegionHostRef(host as *mut _),
                range,
                flags,
            );
        }
        if self.generation >= kARAAPIGeneration_2_3_Final {
            self.host.document_data_changed();
        }
        // An edit made while the transport is stopped is previewed by the editor renderers.
        for i in self.live_instances() {
            i.start_preview();
        }
    }

    /// Whether a modification leaves its source's signal as it is.
    pub(crate) fn preserves(&self, key: usize) -> bool {
        lock(&self.state)
            .modifications
            .get(&key)
            .is_some_and(|m| preserves_signal(&m.edits))
    }

    // ----- snapshot ------------------------------------------------------------------------------------

    /// A copy of the plug-in's view of the document, for a test.
    pub(crate) fn snapshot(&self) -> DocSnapshot {
        let st = lock(&self.state);
        DocSnapshot {
            name: st.name.clone(),
            editing: st.editing,
            contexts: st
                .contexts
                .values()
                .map(|c| ContextSnapshot {
                    name: c.name.clone(),
                    order: c.order,
                    tempo: c.tempo.clone(),
                    bars: c.bars.clone(),
                })
                .collect(),
            sequences: st
                .sequences
                .values()
                .map(|s| (s.name.clone(), s.order))
                .collect(),
            sources: st
                .sources
                .values()
                .map(|s| SourceSnapshot {
                    id: s.id.clone(),
                    frames: s.frames,
                    rate: s.rate,
                    channels: s.channels,
                    access: s.access.load(Ordering::SeqCst),
                    analyzed: s.analyzed,
                    deactivated: s.deactivated,
                })
                .collect(),
            modifications: st
                .modifications
                .values()
                .map(|m| ModificationSnapshot {
                    id: m.id.clone(),
                    source: st
                        .sources
                        .get(&m.source)
                        .map(|s| s.id.clone())
                        .unwrap_or_default(),
                    edits: m.edits.clone(),
                    deactivated: m.deactivated,
                })
                .collect(),
            regions: st.regions.len(),
            selection_regions: st.selection.regions.len(),
            selection_sequences: st.selection.sequences.len(),
        }
    }
}

/// The plug-in's view of a musical context.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextSnapshot {
    /// Name.
    pub name: String,
    /// Position among the contexts.
    pub order: i32,
    /// The tempo entries it read from the host: `(time, quarter position)`.
    pub tempo: Vec<(f64, f64)>,
    /// The bar signatures it read from the host: `(numerator, denominator, quarter position)`.
    pub bars: Vec<(i32, i32, f64)>,
}

/// The plug-in's view of an audio source.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceSnapshot {
    /// Persistent id.
    pub id: String,
    /// Length in frames.
    pub frames: i64,
    /// Sample rate.
    pub rate: f64,
    /// Channels.
    pub channels: i32,
    /// Sample access is on.
    pub access: bool,
    /// The analysis of the source finished.
    pub analyzed: bool,
    /// Living on in the undo history only.
    pub deactivated: bool,
}

/// The plug-in's view of an audio modification.
#[derive(Debug, Clone, PartialEq)]
pub struct ModificationSnapshot {
    /// Persistent id.
    pub id: String,
    /// Persistent id of its source.
    pub source: String,
    /// Its edits.
    pub edits: Vec<Edit>,
    /// Living on in the undo history only.
    pub deactivated: bool,
}

/// The plug-in's view of a document at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct DocSnapshot {
    /// The document's name.
    pub name: String,
    /// An edit cycle is open.
    pub editing: bool,
    /// Musical contexts.
    pub contexts: Vec<ContextSnapshot>,
    /// Region sequences: `(name, order)`.
    pub sequences: Vec<(String, i32)>,
    /// Audio sources.
    pub sources: Vec<SourceSnapshot>,
    /// Audio modifications.
    pub modifications: Vec<ModificationSnapshot>,
    /// Number of playback regions.
    pub regions: usize,
    /// Regions in the editor view's selection.
    pub selection_regions: usize,
    /// Sequences in the editor view's selection.
    pub selection_sequences: usize,
}

// ----- the analysis thread -------------------------------------------------------------------------------

/// Reads the whole source in chunks through an audio reader of its own, reports progress and
/// finishes. A cancelled analysis leaves quietly. The progress goes into the document's mailbox:
/// the host may only be told from inside `notifyModelUpdates`.
#[allow(clippy::too_many_arguments)]
fn analyse(
    host: HostSide,
    source_host: usize,
    wide: bool,
    frames: i64,
    channels: i32,
    flavor: Flavor,
    cancel: &AtomicBool,
    progress: &Mutex<Vec<Progress>>,
    key: usize,
) {
    let post = |state, value| {
        lock(progress).push(Progress {
            source: key,
            state,
            value,
        })
    };
    let Some(reader) = host.open_reader(ARAAudioSourceHostRef(source_host as *mut _), wide) else {
        return;
    };
    post(kARAAnalysisProgressStarted, 0.0);
    let channels = usize::try_from(channels.max(1)).unwrap_or(1);
    let mut position = 0i64;
    let mut buffers: Vec<Vec<f32>> = Vec::new();
    while position < frames && !cancel.load(Ordering::SeqCst) {
        if flavor == Flavor::CrashOnReader {
            // The variant that dies on a reader thread: the host must survive its process going.
            std::process::abort();
        }
        let n = usize::try_from((frames - position).min(CHUNK as i64)).unwrap_or(CHUNK);
        buffers.clear();
        buffers.extend((0..channels).map(|_| vec![0.0f32; n]));
        if !host.read(reader, wide, position, &mut buffers) {
            break;
        }
        position += n as i64;
        #[allow(clippy::cast_precision_loss)]
        post(
            kARAAnalysisProgressUpdated,
            position as f32 / frames.max(1) as f32,
        );
        pause();
    }
    host.close_reader(reader);
    if position >= frames && !cancel.load(Ordering::SeqCst) {
        post(kARAAnalysisProgressCompleted, 1.0);
    }
}

fn pause() {
    let ms = ANALYSIS_DELAY_MS.load(Ordering::SeqCst);
    if ms > 0 {
        std::thread::sleep(Duration::from_millis(u64::from(ms)));
    }
}

#[cfg(test)]
mod tests {
    use super::thread_number;

    #[test]
    fn a_thread_keeps_its_number_and_no_two_threads_share_one() {
        let mine = thread_number();
        assert_eq!(thread_number(), mine);
        let other = std::thread::spawn(thread_number).join().expect("joins");
        assert_ne!(other, mine);
        assert_ne!(mine, 0);
    }

    /// The plug-in libraries are unloaded while the host's threads live on: no source of the
    /// plug-in may ask for the current thread (see [`thread_number`]).
    #[test]
    fn the_plugin_never_asks_for_the_current_thread() {
        let needle = ["thread", "::", "current", "("].concat();
        for (name, text) in [
            ("controller.rs", include_str!("controller.rs")),
            ("doc.rs", include_str!("doc.rs")),
            ("factory.rs", include_str!("factory.rs")),
            ("host.rs", include_str!("host.rs")),
            ("instance.rs", include_str!("instance.rs")),
            ("archive.rs", include_str!("archive.rs")),
        ] {
            assert!(
                !text.contains(&needle),
                "{name} asks for the current thread"
            );
        }
    }
}
