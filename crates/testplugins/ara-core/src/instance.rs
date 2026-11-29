//! An instance of the test plug-in bound to a document: the playback renderer, the editor
//! renderer and the editor view, the prefetch thread that reads sources through ARA audio
//! readers, and the audio the instance renders.
//!
//! The VST3 wrapper (`vst3-ara`) calls [`AraInstance`] from its `IComponent` and
//! `IAudioProcessor` methods; the host calls the interface tables below through the references
//! [`AraInstance::bind`] hands back.

use crate::check::report;
use crate::doc::{Command, Doc, lock};
use crate::host::HostSide;
use crate::model::{Edit, UNITY_Q15, apply_sample, frames_of};
use atomik_ara_api::*;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::thread::JoinHandle;

/// Parameter ids of the test plug-in (the editor's controls).
pub mod params {
    /// First source frame of the edit the trigger makes (stepped).
    pub const SEL_START: u32 = 1;
    /// One past the last source frame of the edit (stepped).
    pub const SEL_END: u32 = 2;
    /// Gain of the edit in thousandths: 1 000 is unity (stepped).
    pub const GAIN: u32 = 3;
    /// The edit inverts the signal (stepped, 0 or 1).
    pub const FLIP: u32 = 4;
    /// A rising value adds the edit to the modifications of the host's selection (0 or 1).
    pub const APPLY: u32 = 5;
    /// A rising value adds the edit to every modification (0 or 1).
    pub const APPLY_ALL: u32 = 6;
    /// Largest frame number a selection param takes.
    pub const MAX_FRAME: f64 = 2_000_000_000.0;
}

/// What the host says about the transport at a block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Transport {
    /// The transport is playing.
    pub playing: bool,
    /// The position of the first frame of the block, in frames (`projectTimeSamples`).
    pub time: i64,
}

// ----- the prefetch thread ----------------------------------------------------------------------------

struct ReadJob {
    key: usize,
    host_source: usize,
    wide: bool,
    access: Arc<AtomicBool>,
    channels: usize,
    position: i64,
    frames: usize,
    reply: Sender<Option<Vec<Vec<f32>>>>,
}

enum Request {
    Read(ReadJob),
    Release(usize, Sender<()>),
    Stop,
}

/// A thread of its own that reads sources through ARA audio readers (one reader per source, used
/// by this thread only) and answers the audio thread's requests.
struct Prefetch {
    tx: Mutex<Sender<Request>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Prefetch {
    fn start(host: HostSide) -> Self {
        let (tx, rx) = channel::<Request>();
        let thread = std::thread::Builder::new()
            .name("ara-prefetch".into())
            .spawn(move || {
                // plug-in source key -> (host reader address, wide)
                let mut readers: BTreeMap<usize, (usize, bool)> = BTreeMap::new();
                while let Ok(request) = rx.recv() {
                    match request {
                        Request::Stop => break,
                        Request::Release(key, ack) => {
                            if let Some((r, _)) = readers.remove(&key) {
                                host.close_reader(ARAAudioReaderHostRef(r as *mut c_void));
                            }
                            let _ = ack.send(());
                        }
                        Request::Read(job) => {
                            let answer = Self::read(&host, &mut readers, &job);
                            let _ = job.reply.send(answer);
                        }
                    }
                }
                for (_, (r, _)) in readers {
                    host.close_reader(ARAAudioReaderHostRef(r as *mut c_void));
                }
            })
            .ok();
        Self {
            tx: Mutex::new(tx),
            thread: Mutex::new(thread),
        }
    }

    fn read(
        host: &HostSide,
        readers: &mut BTreeMap<usize, (usize, bool)>,
        job: &ReadJob,
    ) -> Option<Vec<Vec<f32>>> {
        // Sample access may have been turned off since the audio thread asked: no reader then.
        if !job.access.load(Ordering::SeqCst) {
            return None;
        }
        let (reader, wide) = match readers.get(&job.key) {
            Some(&(r, w)) => (r, w),
            None => {
                let r = host.open_reader(
                    ARAAudioSourceHostRef(job.host_source as *mut c_void),
                    job.wide,
                )?;
                readers.insert(job.key, (r.0 as usize, job.wide));
                (r.0 as usize, job.wide)
            }
        };
        let mut buffers: Vec<Vec<f32>> = (0..job.channels)
            .map(|_| vec![0.0f32; job.frames])
            .collect();
        if host.read(
            ARAAudioReaderHostRef(reader as *mut c_void),
            wide,
            job.position,
            &mut buffers,
        ) {
            Some(buffers)
        } else {
            None
        }
    }

    fn ask(
        &self,
        job: ReadJob,
        answer: &std::sync::mpsc::Receiver<Option<Vec<Vec<f32>>>>,
    ) -> Option<Vec<Vec<f32>>> {
        lock(&self.tx).send(Request::Read(job)).ok()?;
        answer.recv().ok().flatten()
    }

    fn release(&self, key: usize) {
        let (ack, wait) = channel();
        if lock(&self.tx).send(Request::Release(key, ack)).is_ok() {
            let _ = wait.recv();
        }
    }
}

impl Drop for Prefetch {
    fn drop(&mut self) {
        let _ = lock(&self.tx).send(Request::Stop);
        if let Some(t) = lock(&self.thread).take() {
            let _ = t.join();
        }
    }
}

// ----- the instance --------------------------------------------------------------------------------------

/// The regions an instance holds, as keys of the document's regions and sequences.
#[derive(Default)]
struct Held {
    playback: Vec<usize>,
    editor_regions: Vec<usize>,
    editor_sequences: Vec<usize>,
}

/// The part of an instance the document and the interface tables reach.
pub(crate) struct InstanceCore {
    doc: Arc<Doc>,
    known: i32,
    assigned: i32,
    held: Mutex<Held>,
    active: AtomicBool,
    rate: AtomicU64,
    playing: AtomicBool,
    tick_left: AtomicUsize,
    tick_phase: AtomicU64,
    prefetch: Option<Prefetch>,
    reported_after_destroy: AtomicBool,
}

/// Every live instance by the address that is its renderer and view reference.
static INSTANCES: Mutex<BTreeMap<usize, Weak<InstanceCore>>> = Mutex::new(BTreeMap::new());

fn instance_of(address: usize, call: &str) -> Option<Arc<InstanceCore>> {
    let found = lock(&INSTANCES).get(&address).and_then(Weak::upgrade);
    if found.is_none() {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: not a reference of a live instance"),
        );
    }
    found
}

impl InstanceCore {
    fn has_role(&self, role: ARAPlugInInstanceRoleFlags) -> bool {
        self.assigned & role != 0
    }

    /// A region was destroyed: a renderer that still holds it lets go of it (the host need not
    /// remove it first).
    pub(crate) fn forget_region(&self, key: usize) {
        let mut held = lock(&self.held);
        held.playback.retain(|k| *k != key);
        held.editor_regions.retain(|k| *k != key);
    }

    /// A region sequence was destroyed.
    pub(crate) fn forget_sequence(&self, key: usize) {
        lock(&self.held).editor_sequences.retain(|k| *k != key);
    }

    /// Gives up the reader of a source (the host is turning the access to it off).
    pub(crate) fn release_source(&self, key: usize) {
        if let Some(p) = &self.prefetch {
            p.release(key);
        }
    }

    /// An edit was made: an editor renderer previews it when the transport is stopped.
    pub(crate) fn start_preview(&self) {
        if self.has_role(kARAEditorRendererRole) && !self.playing.load(Ordering::SeqCst) {
            let rate = f64::from_bits(self.rate.load(Ordering::SeqCst));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            self.tick_left
                .store((rate / 100.0).round().max(1.0) as usize, Ordering::SeqCst);
            self.tick_phase.store(0, Ordering::SeqCst);
        }
    }

    /// The audio of the playback renderer for `frames` frames from `time`: the regions it holds,
    /// each the edited signal of its source, summed. Silence outside the regions.
    fn render(&self, time: i64, frames: usize) -> [Vec<f32>; 2] {
        let mut out = [vec![0.0f32; frames], vec![0.0f32; frames]];
        if self.doc.destroyed.load(Ordering::SeqCst) {
            if !self.reported_after_destroy.swap(true, Ordering::SeqCst) {
                report(
                    kARAAssertInvalidState,
                    "an instance renders after its document controller was destroyed",
                );
            }
            return out;
        }
        let rate = f64::from_bits(self.rate.load(Ordering::SeqCst));
        struct Piece {
            key: usize,
            host_source: usize,
            wide: bool,
            access: Arc<AtomicBool>,
            channels: usize,
            edits: Vec<Edit>,
            /// First frame of the piece in the block.
            at: usize,
            /// First source frame of the piece, possibly negative.
            first: i64,
            len: usize,
            count: i64,
        }
        let mut pieces: Vec<Piece> = Vec::new();
        {
            let held = lock(&self.held);
            let st = lock(&self.doc.state);
            for rk in &held.playback {
                let Some(r) = st.regions.get(rk) else {
                    continue;
                };
                let Some(m) = st.modifications.get(&r.modification) else {
                    continue;
                };
                let Some(s) = st.sources.get(&m.source) else {
                    continue;
                };
                if m.deactivated || s.deactivated || !s.access.load(Ordering::SeqCst) {
                    continue;
                }
                // Sources are at the session rate; a source at another rate stays silent.
                if (s.rate - rate).abs() > f64::EPSILON {
                    continue;
                }
                let play_start = frames_of(r.play_start, rate);
                let play_end = frames_of(r.play_start + r.play_duration, rate);
                let mod_start = frames_of(r.mod_start, s.rate);
                let (a, b) = (play_start.max(time), play_end.min(time + frames as i64));
                if a >= b {
                    continue;
                }
                let first = mod_start + (a - play_start);
                let len = (b - a) as usize;
                // Only what lies inside the file is read: outside it the signal is silence.
                let (lo, hi) = (first.max(0), (first + len as i64).min(s.frames));
                if lo >= hi {
                    continue;
                }
                pieces.push(Piece {
                    key: m.source,
                    host_source: s.host,
                    wide: s.merits64,
                    access: Arc::clone(&s.access),
                    channels: usize::try_from(s.channels.max(1)).unwrap_or(1),
                    edits: m.edits.clone(),
                    at: (a - time) as usize + (lo - first) as usize,
                    first: lo,
                    len: (hi - lo) as usize,
                    count: s.frames,
                });
            }
        }
        let Some(prefetch) = &self.prefetch else {
            return out;
        };
        for p in pieces {
            let (reply, answer) = channel();
            let job = ReadJob {
                key: p.key,
                host_source: p.host_source,
                wide: p.wide,
                access: p.access,
                channels: p.channels,
                position: p.first,
                frames: p.len,
                reply,
            };
            let Some(data) = prefetch.ask(job, &answer) else {
                continue;
            };
            debug_assert!(p.first + p.len as i64 <= p.count);
            for (c, channel_out) in out.iter_mut().enumerate() {
                let src = &data[c.min(p.channels - 1)];
                for (i, &sample) in src.iter().enumerate() {
                    channel_out[p.at + i] +=
                        apply_sample(&p.edits, (p.first + i as i64) as u64, sample);
                }
            }
        }
        out
    }

    /// Adds the preview tick to a block: 1 kHz for ten milliseconds, once per edit.
    fn add_tick(&self, out: &mut [Vec<f32>; 2]) {
        let left = self.tick_left.load(Ordering::SeqCst);
        if left == 0 {
            return;
        }
        let rate = f64::from_bits(self.rate.load(Ordering::SeqCst));
        let phase = self.tick_phase.load(Ordering::SeqCst);
        let n = out[0].len().min(left);
        let [left_out, right_out] = out;
        for (i, (l, r)) in left_out
            .iter_mut()
            .zip(right_out.iter_mut())
            .take(n)
            .enumerate()
        {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let v = (0.25
                * (std::f64::consts::TAU * 1000.0 * (phase + i as u64) as f64 / rate).sin())
                as f32;
            *l += v;
            *r += v;
        }
        self.tick_phase.store(phase + n as u64, Ordering::SeqCst);
        self.tick_left.store(left - n, Ordering::SeqCst);
    }
}

// ----- the interface tables ------------------------------------------------------------------------------

fn region_exists(core: &InstanceCore, key: usize) -> bool {
    lock(&core.doc.state).regions.contains_key(&key)
}

fn sequence_exists(core: &InstanceCore, key: usize) -> bool {
    lock(&core.doc.state).sequences.contains_key(&key)
}

entry! {
    fn playback_add(renderer: ARAPlaybackRendererRef, region: ARAPlaybackRegionRef) {
        let Some(core) = instance_of(renderer.0 as usize, "addPlaybackRegion") else { return };
        core.doc.check_thread("addPlaybackRegion");
        if !core.has_role(kARAPlaybackRendererRole) {
            report(kARAAssertInvalidState, "addPlaybackRegion on an instance without the playback renderer role");
            return;
        }
        if core.active.load(Ordering::SeqCst) {
            report(kARAAssertInvalidState, "a playback renderer's regions change only while the instance is inactive");
        }
        let key = region.0 as usize;
        if !region_exists(&core, key) {
            report(kARAAssertInvalidArgument, "addPlaybackRegion: not a region of the document");
            return;
        }
        let mut held = lock(&core.held);
        if held.playback.contains(&key) {
            report(kARAAssertInvalidState, "addPlaybackRegion: the region is already held");
            return;
        }
        held.playback.push(key);
    }
}

entry! {
    fn playback_remove(renderer: ARAPlaybackRendererRef, region: ARAPlaybackRegionRef) {
        let Some(core) = instance_of(renderer.0 as usize, "removePlaybackRegion") else { return };
        core.doc.check_thread("removePlaybackRegion");
        if core.active.load(Ordering::SeqCst) {
            report(kARAAssertInvalidState, "a playback renderer's regions change only while the instance is inactive");
        }
        let key = region.0 as usize;
        let mut held = lock(&core.held);
        match held.playback.iter().position(|k| *k == key) {
            Some(i) => {
                held.playback.remove(i);
            }
            None => report(kARAAssertInvalidState, "removePlaybackRegion: the region is not held"),
        }
    }
}

entry! {
    fn editor_add_region(renderer: ARAEditorRendererRef, region: ARAPlaybackRegionRef) {
        let Some(core) = instance_of(renderer.0 as usize, "addPlaybackRegion (editor)") else { return };
        core.doc.check_thread("addPlaybackRegion (editor)");
        if !core.has_role(kARAEditorRendererRole) {
            report(kARAAssertInvalidState, "editor renderer call on an instance without the role");
            return;
        }
        let key = region.0 as usize;
        if !region_exists(&core, key) {
            report(kARAAssertInvalidArgument, "addPlaybackRegion (editor): not a region of the document");
            return;
        }
        let mut held = lock(&core.held);
        if !held.editor_sequences.is_empty() {
            report(kARAAssertInvalidState, "an editor renderer uses regions or region sequences, not both");
            return;
        }
        if held.editor_regions.contains(&key) {
            report(kARAAssertInvalidState, "addPlaybackRegion (editor): the region is already held");
            return;
        }
        held.editor_regions.push(key);
    }
}

entry! {
    fn editor_remove_region(renderer: ARAEditorRendererRef, region: ARAPlaybackRegionRef) {
        let Some(core) = instance_of(renderer.0 as usize, "removePlaybackRegion (editor)") else { return };
        core.doc.check_thread("removePlaybackRegion (editor)");
        let key = region.0 as usize;
        let mut held = lock(&core.held);
        match held.editor_regions.iter().position(|k| *k == key) {
            Some(i) => {
                held.editor_regions.remove(i);
            }
            None => report(kARAAssertInvalidState, "removePlaybackRegion (editor): the region is not held"),
        }
    }
}

entry! {
    fn editor_add_sequence(renderer: ARAEditorRendererRef, sequence: ARARegionSequenceRef) {
        let Some(core) = instance_of(renderer.0 as usize, "addRegionSequence") else { return };
        core.doc.check_thread("addRegionSequence");
        if !core.has_role(kARAEditorRendererRole) {
            report(kARAAssertInvalidState, "editor renderer call on an instance without the role");
            return;
        }
        let key = sequence.0 as usize;
        if !sequence_exists(&core, key) {
            report(kARAAssertInvalidArgument, "addRegionSequence: not a sequence of the document");
            return;
        }
        let mut held = lock(&core.held);
        if !held.editor_regions.is_empty() {
            report(kARAAssertInvalidState, "an editor renderer uses regions or region sequences, not both");
            return;
        }
        if held.editor_sequences.contains(&key) {
            report(kARAAssertInvalidState, "addRegionSequence: the sequence is already held");
            return;
        }
        held.editor_sequences.push(key);
    }
}

entry! {
    fn editor_remove_sequence(renderer: ARAEditorRendererRef, sequence: ARARegionSequenceRef) {
        let Some(core) = instance_of(renderer.0 as usize, "removeRegionSequence") else { return };
        core.doc.check_thread("removeRegionSequence");
        let key = sequence.0 as usize;
        let mut held = lock(&core.held);
        match held.editor_sequences.iter().position(|k| *k == key) {
            Some(i) => {
                held.editor_sequences.remove(i);
            }
            None => report(kARAAssertInvalidState, "removeRegionSequence: the sequence is not held"),
        }
    }
}

/// The selection struct of the host, read by value.
/// The regions, the sequences and the time range of a selection.
type SelectionKeys = (Vec<usize>, Vec<usize>, Option<(f64, f64)>);

fn read_selection(p: *const ARAViewSelection) -> Option<SelectionKeys> {
    if p.is_null() {
        report(kARAAssertInvalidArgument, "notifySelection: null selection");
        return None;
    }
    // SAFETY: a non-null selection is the host's struct, valid for the call.
    let size = unsafe { read_member!(p, ARAViewSelection, structSize) };
    if size < kARAViewSelectionMinSize {
        report(
            kARAAssertInvalidArgument,
            "notifySelection: the selection is shorter than its first version",
        );
        return None;
    }
    // SAFETY: the struct reaches its last member (checked), and the two arrays hold the counts
    // the struct says, valid for the call.
    unsafe {
        let n_regions = read_member!(p, ARAViewSelection, playbackRegionRefsCount);
        let regions_ptr = read_member!(p, ARAViewSelection, playbackRegionRefs);
        let n_sequences = read_member!(p, ARAViewSelection, regionSequenceRefsCount);
        let sequences_ptr = read_member!(p, ARAViewSelection, regionSequenceRefs);
        let range_ptr = read_member!(p, ARAViewSelection, timeRange);
        let regions = (0..n_regions)
            .map(|i| std::ptr::read_unaligned(regions_ptr.add(i)).0 as usize)
            .collect();
        let sequences = (0..n_sequences)
            .map(|i| std::ptr::read_unaligned(sequences_ptr.add(i)).0 as usize)
            .collect();
        let range = if range_ptr.is_null() {
            None
        } else {
            Some((
                read_member!(range_ptr, ARAContentTimeRange, start),
                read_member!(range_ptr, ARAContentTimeRange, duration),
            ))
        };
        Some((regions, sequences, range))
    }
}

entry! {
    fn view_select(view: ARAEditorViewRef, selection: *const ARAViewSelection) {
        let Some(core) = instance_of(view.0 as usize, "notifySelection") else { return };
        core.doc.check_thread("notifySelection");
        if !core.has_role(kARAEditorViewRole) {
            report(kARAAssertInvalidState, "notifySelection on an instance without the editor view role");
            return;
        }
        let Some((regions, sequences, range)) = read_selection(selection) else { return };
        let mut st = lock(&core.doc.state);
        for r in &regions {
            if !st.regions.contains_key(r) {
                report(kARAAssertInvalidArgument, "notifySelection: a selected region is not of the document");
                return;
            }
        }
        for s in &sequences {
            if !st.sequences.contains_key(s) {
                report(kARAAssertInvalidArgument, "notifySelection: a selected sequence is not of the document");
                return;
            }
        }
        st.selection.regions = regions;
        st.selection.sequences = sequences;
        st.selection.range = range;
    }
}

entry! {
    fn view_hide(view: ARAEditorViewRef, count: ARASize, sequences: *const ARARegionSequenceRef) {
        let Some(core) = instance_of(view.0 as usize, "notifyHideRegionSequences") else { return };
        core.doc.check_thread("notifyHideRegionSequences");
        if count > 0 && sequences.is_null() {
            report(kARAAssertInvalidArgument, "notifyHideRegionSequences: null list");
        }
    }
}

static PLAYBACK_TABLE: ARAPlaybackRendererInterface = ARAPlaybackRendererInterface {
    structSize: implemented_struct_size!(ARAPlaybackRendererInterface, removePlaybackRegion),
    addPlaybackRegion: Some(playback_add),
    removePlaybackRegion: Some(playback_remove),
};

static EDITOR_TABLE: ARAEditorRendererInterface = ARAEditorRendererInterface {
    structSize: implemented_struct_size!(ARAEditorRendererInterface, removeRegionSequence),
    addPlaybackRegion: Some(editor_add_region),
    removePlaybackRegion: Some(editor_remove_region),
    addRegionSequence: Some(editor_add_sequence),
    removeRegionSequence: Some(editor_remove_sequence),
};

static VIEW_TABLE: ARAEditorViewInterface = ARAEditorViewInterface {
    structSize: implemented_struct_size!(ARAEditorViewInterface, notifyHideRegionSequences),
    notifySelection: Some(view_select),
    notifyHideRegionSequences: Some(view_hide),
};

// ----- the object the wrapper holds ---------------------------------------------------------------------

/// The ARA side of one plug-in instance: unbound until the host binds it to a document.
pub struct AraInstance {
    core: Option<Arc<InstanceCore>>,
    block: Option<Box<ARAPlugInExtensionInstance>>,
    active: bool,
    rate: f64,
    activated_once: bool,
    state_loaded: bool,
    values: [f64; 7],
    last_apply: [bool; 2],
}

// SAFETY: the instance holds raw pointers inside its extension block (to static tables and the
// instance's own address); they are read-only and valid for the instance's life.
unsafe impl Send for AraInstance {}

impl Default for AraInstance {
    fn default() -> Self {
        Self::new()
    }
}

impl AraInstance {
    /// An instance not bound to any document: a plain effect that passes its input through.
    pub fn new() -> Self {
        let mut values = [0.0; 7];
        values[params::GAIN as usize] = 1000.0;
        values[params::SEL_END as usize] = 0.0;
        Self {
            core: None,
            block: None,
            active: false,
            rate: 48_000.0,
            activated_once: false,
            state_loaded: false,
            values,
            last_apply: [false; 2],
        }
    }

    /// `IComponent::setActive`.
    pub fn set_active(&mut self, on: bool) {
        self.active = on;
        if on {
            self.activated_once = true;
        }
        if let Some(c) = &self.core {
            c.active.store(on, Ordering::SeqCst);
        }
    }

    /// `IAudioProcessor::setupProcessing`: the render rate.
    pub fn setup(&mut self, rate: f64) {
        self.rate = rate;
        if let Some(c) = &self.core {
            c.rate.store(rate.to_bits(), Ordering::SeqCst);
        }
    }

    /// `IComponent::setState` was called.
    pub fn state_loaded(&mut self) {
        self.state_loaded = true;
    }

    /// Binds the instance to a document controller with roles (`bindToDocumentControllerWithRoles`).
    /// Returns the extension instance for the host, or null after reporting why not.
    pub fn bind(
        &mut self,
        controller: ARADocumentControllerRef,
        known: i32,
        assigned: i32,
    ) -> *const ARAPlugInExtensionInstance {
        let Some(doc) = crate::controller::doc_by_ref(controller) else {
            report(
                kARAAssertInvalidArgument,
                "bind: not a reference of a live document controller",
            );
            return std::ptr::null();
        };
        doc.check_thread("bindToDocumentController");
        if self.core.is_some() {
            report(
                kARAAssertInvalidState,
                "an instance is bound once in its life",
            );
            return std::ptr::null();
        }
        if self.activated_once || self.state_loaded || self.active {
            report(
                kARAAssertInvalidState,
                "an instance is bound before it is activated or given a state",
            );
        }
        let all = kARAPlaybackRendererRole | kARAEditorRendererRole | kARAEditorViewRole;
        if assigned == 0 || assigned & !known != 0 || (known | assigned) & !all != 0 {
            report(
                kARAAssertInvalidArgument,
                format!("bind: roles known {known} assigned {assigned} do not fit"),
            );
            return std::ptr::null();
        }
        let prefetch =
            (assigned & kARAPlaybackRendererRole != 0).then(|| Prefetch::start(doc.host));
        let core = Arc::new(InstanceCore {
            doc: Arc::clone(&doc),
            known,
            assigned,
            held: Mutex::new(Held::default()),
            active: AtomicBool::new(self.active),
            rate: AtomicU64::new(self.rate.to_bits()),
            playing: AtomicBool::new(false),
            tick_left: AtomicUsize::new(0),
            tick_phase: AtomicU64::new(0),
            prefetch,
            reported_after_destroy: AtomicBool::new(false),
        });
        let address = Arc::as_ptr(&core) as usize;
        lock(&INSTANCES).insert(address, Arc::downgrade(&core));
        lock(&doc.instances).push(Arc::downgrade(&core));
        let has = |role| assigned & role != 0;
        let block = Box::new(ARAPlugInExtensionInstance {
            structSize: implemented_struct_size!(ARAPlugInExtensionInstance, editorViewInterface),
            plugInExtensionRef: ARAPlugInExtensionRef::NULL,
            plugInExtensionInterface: std::ptr::null(),
            playbackRendererRef: if has(kARAPlaybackRendererRole) {
                ARAPlaybackRendererRef(address as *mut c_void)
            } else {
                ARAPlaybackRendererRef::NULL
            },
            playbackRendererInterface: if has(kARAPlaybackRendererRole) {
                &PLAYBACK_TABLE
            } else {
                std::ptr::null()
            },
            editorRendererRef: if has(kARAEditorRendererRole) {
                ARAEditorRendererRef(address as *mut c_void)
            } else {
                ARAEditorRendererRef::NULL
            },
            editorRendererInterface: if has(kARAEditorRendererRole) {
                &EDITOR_TABLE
            } else {
                std::ptr::null()
            },
            editorViewRef: if has(kARAEditorViewRole) {
                ARAEditorViewRef(address as *mut c_void)
            } else {
                ARAEditorViewRef::NULL
            },
            editorViewInterface: if has(kARAEditorViewRole) {
                &VIEW_TABLE
            } else {
                std::ptr::null()
            },
        });
        let pointer: *const ARAPlugInExtensionInstance = &*block;
        self.core = Some(core);
        self.block = Some(block);
        pointer
    }

    /// Asks the host to start or stop playback through its playback controller (the plug-in
    /// asking for transport, which the host may ignore). Test hook.
    pub fn request_playback(&self, start: bool) {
        if let Some(c) = &self.core {
            if start {
                c.doc.host.request_start();
            } else {
                c.doc.host.request_stop();
            }
        }
    }

    /// The roles the host assigned, `(known, assigned)`, once bound.
    pub fn roles(&self) -> Option<(i32, i32)> {
        self.core.as_ref().map(|c| (c.known, c.assigned))
    }

    /// Sets a parameter (plain value). A rising `apply` or `apply_all` queues an edit made of the
    /// other parameters; the document applies it inside its next `notifyModelUpdates`.
    pub fn set_param(&mut self, id: u32, value: f64) {
        let Some(slot) = self.values.get_mut(id as usize) else {
            return;
        };
        *slot = value;
        let (which, everything) = match id {
            params::APPLY => (0, false),
            params::APPLY_ALL => (1, true),
            _ => return,
        };
        let high = value >= 0.5;
        let rising = high && !self.last_apply[which];
        self.last_apply[which] = high;
        if !rising {
            return;
        }
        let Some(core) = &self.core else {
            return;
        };
        if !core.has_role(kARAEditorViewRole) {
            return;
        }
        let v = &self.values;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let edit = Edit {
            start: v[params::SEL_START as usize].max(0.0) as u64,
            end: v[params::SEL_END as usize].max(0.0) as u64,
            gain_q15: ((v[params::GAIN as usize] / 1000.0) * f64::from(UNITY_Q15))
                .round()
                .max(0.0) as u32,
            flip: v[params::FLIP as usize] >= 0.5,
        };
        lock(&core.doc.commands).push(Command::Apply { edit, everything });
    }

    /// A parameter's plain value.
    pub fn param(&self, id: u32) -> f64 {
        self.values.get(id as usize).copied().unwrap_or(0.0)
    }

    /// Renders a block. An unbound instance passes its input through; a playback renderer
    /// replaces it with the rendered regions (silence when the transport is stopped); an editor
    /// renderer adds its preview.
    pub fn process(&mut self, input: [&[f32]; 2], output: [&mut [f32]; 2], transport: Transport) {
        let frames = output[0].len();
        let Some(core) = &self.core else {
            output[0].copy_from_slice(&input[0][..frames]);
            output[1].copy_from_slice(&input[1][..frames]);
            return;
        };
        core.playing.store(transport.playing, Ordering::SeqCst);
        let mut out = if core.has_role(kARAPlaybackRendererRole) {
            if transport.playing {
                core.render(transport.time, frames)
            } else {
                [vec![0.0f32; frames], vec![0.0f32; frames]]
            }
        } else {
            [input[0][..frames].to_vec(), input[1][..frames].to_vec()]
        };
        core.add_tick(&mut out);
        output[0].copy_from_slice(&out[0]);
        output[1].copy_from_slice(&out[1]);
    }

    /// The document this instance is bound to has asked to be told the instance's edits are in.
    /// Test hook: renders `frames` frames from `time` as if the transport played.
    pub fn render_now(&self, time: i64, frames: usize) -> [Vec<f32>; 2] {
        match &self.core {
            Some(c) => c.render(time, frames),
            None => [vec![0.0; frames], vec![0.0; frames]],
        }
    }
}

impl Drop for AraInstance {
    fn drop(&mut self) {
        if let Some(core) = self.core.take() {
            if !core.doc.destroyed.load(Ordering::SeqCst) {
                core.doc.check_thread("destruction of a bound instance");
            }
            lock(&INSTANCES).remove(&(Arc::as_ptr(&core) as usize));
        }
        self.block = None;
    }
}
