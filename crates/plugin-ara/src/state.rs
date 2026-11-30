//! The state the host interface tables share with the plug-in's threads: the sources and the
//! readers open on them, the queue of events, the archive being written.
//!
//! The plug-in calls the host tables from several threads: its readers from threads of its own
//! (one thread per reader at a time), its model update calls on the model thread inside
//! `notifyModelUpdates`, its transport requests from any thread but a render thread. Everything
//! here is therefore `Sync`: the maps sit behind short locks that are never held across a read,
//! and each reader has a lock of its own, so two readers never wait for each other. None of this
//! runs on an audio thread.

use crate::access::{SourceOpener, SourceRead};
use crate::events::{AnalysisState, AraEvent};
use crate::graph::{ContextSpec, ModificationId, RegionId, SourceId, SourceSpec};
use atomik_ara_api::{
    ARAContentBarSignature, ARAContentTempoEntry, ARAContentType, kARAContentTypeBarSignatures,
    kARAContentTypeTempoEntries,
};
use std::collections::BTreeMap;
use std::ffi::CString;
use std::ffi::c_void;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;

/// The most events queued between two polls; more are counted and dropped.
pub(crate) const MAX_EVENTS: usize = 4096;
/// The most frames one read of the plug-in may ask for.
pub(crate) const MAX_READ_FRAMES: i64 = 1 << 28;
/// The most bytes an archive may hold.
pub(crate) const MAX_ARCHIVE_BYTES: usize = 256 << 20;
/// Frames converted at a time when a reader wants 64-bit samples.
const WIDE_CHUNK: usize = 8192;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An audio source as the plug-in's threads see it.
pub(crate) struct SourceEntry {
    pub id: SourceId,
    /// The properties the opener and the readers are given; updated by the model thread.
    pub spec: Mutex<SourceSpec>,
    /// Sample access: readers may be opened while it is on.
    pub access: AtomicBool,
    /// Reads that failed since the last report.
    pub errors: AtomicU32,
}

struct ReaderInner {
    read: Box<dyn SourceRead>,
    /// One buffer per channel, for the conversion to 64-bit samples.
    scratch: Vec<Vec<f32>>,
}

/// A reader the plug-in opened on a source.
pub(crate) struct ReaderEntry {
    pub source: Arc<SourceEntry>,
    pub wide: bool,
    frames: u64,
    pub channels: usize,
    inner: Mutex<ReaderInner>,
}

impl ReaderEntry {
    /// Reads `out[0].len()` frames from `position` as 32-bit samples; what lies outside the
    /// file is silence.
    pub fn read_f32(&self, position: i64, out: &mut [&mut [f32]]) -> io::Result<()> {
        if out.len() != self.channels {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the wrong number of channels",
            ));
        }
        let mut inner = lock(&self.inner);
        read_span(&mut *inner.read, self.frames, position, out)
    }

    /// As [`ReaderEntry::read_f32`] for 64-bit samples.
    pub fn read_f64(&self, position: i64, out: &mut [&mut [f64]]) -> io::Result<()> {
        if out.len() != self.channels {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the wrong number of channels",
            ));
        }
        let count = out.first().map_or(0, |c| c.len());
        let mut inner = lock(&self.inner);
        let ReaderInner { read, scratch } = &mut *inner;
        if scratch.len() != self.channels {
            *scratch = vec![vec![0.0; WIDE_CHUNK]; self.channels];
        }
        let mut done = 0;
        while done < count {
            let n = (count - done).min(WIDE_CHUNK);
            let at = position.saturating_add(done as i64);
            {
                let mut chunk: Vec<&mut [f32]> = scratch.iter_mut().map(|c| &mut c[..n]).collect();
                read_span(&mut **read, self.frames, at, &mut chunk)?;
            }
            for (dst, src) in out.iter_mut().zip(scratch.iter()) {
                for (d, s) in dst[done..done + n].iter_mut().zip(&src[..n]) {
                    *d = f64::from(*s);
                }
            }
            done += n;
        }
        Ok(())
    }
}

/// Fills `out` with the frames of a file of `frames` frames from `position` (which may be
/// negative); the part outside the file is silence and the opener reads only inside it.
fn read_span(
    read: &mut dyn SourceRead,
    frames: u64,
    position: i64,
    out: &mut [&mut [f32]],
) -> io::Result<()> {
    let count = out.first().map_or(0, |c| c.len());
    if out.iter().any(|c| c.len() != count) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "buffers of different lengths",
        ));
    }
    for channel in out.iter_mut() {
        channel.fill(0.0);
    }
    let position = i128::from(position);
    let lo = position.max(0);
    let hi = (position + count as i128).min(i128::from(frames));
    if hi <= lo {
        return Ok(());
    }
    // Both ends are inside `0..=frames` and `position..position + count`.
    let offset = (lo - position) as usize;
    let len = (hi - lo) as usize;
    let mut inside: Vec<&mut [f32]> = out
        .iter_mut()
        .map(|c| &mut c[offset..offset + len])
        .collect();
    read.read(lo as u64, &mut inside)
}

/// An archive the plug-in is reading while it restores: the bytes the host holds, and the id the
/// archive was stored under (the plug-in asks for it as a C string that stays valid until the
/// archive reader is gone).
pub(crate) struct ArchiveRead {
    pub bytes: Vec<u8>,
    pub id: CString,
}

/// The musical context the plug-in reads: the entries and signatures as the interface has them,
/// made once when the context is set, with the reference the plug-in knows the context by.
struct ContextSlot {
    token: usize,
    spec: ContextSpec,
    tempo: Arc<Vec<ARAContentTempoEntry>>,
    bars: Arc<Vec<ARAContentBarSignature>>,
}

/// A content reader the plug-in opened on the musical context: the events of one kind, as the
/// interface lays them out. Its pointers stay valid until the reader is destroyed.
pub(crate) enum ContentReader {
    Tempo(Arc<Vec<ARAContentTempoEntry>>),
    Bars(Arc<Vec<ARAContentBarSignature>>),
}

impl ContentReader {
    pub fn len(&self) -> usize {
        match self {
            ContentReader::Tempo(v) => v.len(),
            ContentReader::Bars(v) => v.len(),
        }
    }

    /// The event at `index`, or null past the end.
    pub fn event(&self, index: usize) -> *const c_void {
        match self {
            ContentReader::Tempo(v) => v.get(index).map(|e| std::ptr::from_ref(e).cast()),
            ContentReader::Bars(v) => v.get(index).map(|e| std::ptr::from_ref(e).cast()),
        }
        .unwrap_or(std::ptr::null())
    }
}

/// The bytes of an archive being written.
pub(crate) struct ArchiveBuffer {
    pub data: Vec<u8>,
}

impl ArchiveBuffer {
    /// Writes `bytes` at `position`, growing the archive (zeros fill a gap); false when the
    /// archive would pass its bound.
    pub fn write(&mut self, position: usize, bytes: &[u8]) -> bool {
        let Some(end) = position.checked_add(bytes.len()) else {
            return false;
        };
        if end > MAX_ARCHIVE_BYTES {
            return false;
        }
        if self.data.len() < end {
            self.data.resize(end, 0);
        }
        self.data[position..end].copy_from_slice(bytes);
        true
    }
}

#[derive(Default)]
struct Events {
    items: Vec<AraEvent>,
    dropped: u32,
}

/// Which objects the host references the plug-in sends back stand for.
#[derive(Default)]
pub(crate) struct Ids {
    pub modifications: BTreeMap<usize, ModificationId>,
    pub regions: BTreeMap<usize, RegionId>,
}

/// Everything the host tables need, shared by the document controller and the plug-in's calls.
pub(crate) struct HostState {
    /// The thread the document was made on: the plug-in's model thread.
    pub model_thread: ThreadId,
    /// True while `notifyModelUpdates` runs: the only time the plug-in may report changes.
    pub notifying: AtomicBool,
    opener: Arc<dyn SourceOpener>,
    next_token: AtomicUsize,
    sources: Mutex<BTreeMap<usize, Arc<SourceEntry>>>,
    readers: Mutex<BTreeMap<usize, Arc<ReaderEntry>>>,
    ids: Mutex<Ids>,
    events: Mutex<Events>,
    /// The archive being restored, and the reference the plug-in reads it by.
    archive_in: Mutex<Option<(usize, Arc<ArchiveRead>)>>,
    /// The sample rate of the document, for the times of the tempo entries.
    rate: AtomicU32,
    /// The song's tempo and meter, kept for the content readers of the host.
    context: Mutex<Option<ContextSlot>>,
    content_readers: Mutex<BTreeMap<usize, Arc<ContentReader>>>,
}

impl HostState {
    pub fn new(opener: Arc<dyn SourceOpener>) -> Self {
        Self {
            model_thread: std::thread::current().id(),
            notifying: AtomicBool::new(false),
            opener,
            next_token: AtomicUsize::new(1),
            sources: Mutex::new(BTreeMap::new()),
            readers: Mutex::new(BTreeMap::new()),
            ids: Mutex::new(Ids::default()),
            events: Mutex::new(Events::default()),
            archive_in: Mutex::new(None),
            rate: AtomicU32::new(0),
            context: Mutex::new(None),
            content_readers: Mutex::new(BTreeMap::new()),
        }
    }

    /// A new host reference value: never zero, never reused.
    pub fn token(&self) -> usize {
        self.next_token.fetch_add(1, Ordering::Relaxed)
    }

    // ----- sources and readers ------------------------------------------------------------------

    pub fn add_source(&self, id: SourceId, spec: SourceSpec) -> (usize, Arc<SourceEntry>) {
        let token = self.token();
        let entry = Arc::new(SourceEntry {
            id,
            spec: Mutex::new(spec),
            access: AtomicBool::new(false),
            errors: AtomicU32::new(0),
        });
        lock(&self.sources).insert(token, Arc::clone(&entry));
        (token, entry)
    }

    pub fn remove_source(&self, token: usize) {
        lock(&self.sources).remove(&token);
    }

    fn source(&self, token: usize) -> Option<Arc<SourceEntry>> {
        lock(&self.sources).get(&token).cloned()
    }

    /// Opens a reader on the source behind a host reference; the text says why it cannot.
    pub fn create_reader(&self, source: usize, wide: bool) -> Result<usize, String> {
        let entry = self
            .source(source)
            .ok_or("a reader was asked for a source the document does not hold")?;
        if !entry.access.load(Ordering::Acquire) {
            return Err("a reader was asked for while sample access is off".to_string());
        }
        let spec = lock(&entry.spec).clone();
        let read = self.opener.open(&spec).map_err(|e| {
            entry.errors.fetch_add(1, Ordering::Relaxed);
            format!("the audio of source {} cannot be opened: {e}", spec.name)
        })?;
        let token = self.token();
        lock(&self.readers).insert(
            token,
            Arc::new(ReaderEntry {
                source: Arc::clone(&entry),
                wide,
                frames: spec.frames,
                channels: usize::from(spec.channels),
                inner: Mutex::new(ReaderInner {
                    read,
                    scratch: Vec::new(),
                }),
            }),
        );
        Ok(token)
    }

    pub fn reader(&self, token: usize) -> Option<Arc<ReaderEntry>> {
        lock(&self.readers).get(&token).cloned()
    }

    pub fn destroy_reader(&self, token: usize) -> bool {
        lock(&self.readers).remove(&token).is_some()
    }

    /// Readers the plug-in holds open.
    pub fn open_readers(&self) -> usize {
        lock(&self.readers).len()
    }

    // ----- objects the plug-in names by host reference ------------------------------------------

    pub fn add_modification(&self, id: ModificationId) -> usize {
        let token = self.token();
        lock(&self.ids).modifications.insert(token, id);
        token
    }

    pub fn remove_modification(&self, token: usize) {
        lock(&self.ids).modifications.remove(&token);
    }

    pub fn add_region(&self, id: RegionId) -> usize {
        let token = self.token();
        lock(&self.ids).regions.insert(token, id);
        token
    }

    pub fn remove_region(&self, token: usize) {
        lock(&self.ids).regions.remove(&token);
    }

    pub fn modification_of(&self, token: usize) -> Option<ModificationId> {
        lock(&self.ids).modifications.get(&token).copied()
    }

    pub fn region_of(&self, token: usize) -> Option<RegionId> {
        lock(&self.ids).regions.get(&token).copied()
    }

    pub fn source_of(&self, token: usize) -> Option<SourceId> {
        self.source(token).map(|s| s.id)
    }

    /// The rate of the document: seconds of a tempo entry are frames over it.
    pub fn set_rate(&self, rate: u32) {
        self.rate.store(rate, Ordering::Relaxed);
    }

    /// Sets the song's tempo and meter, known to the plug-in by `token`, or none. The entries
    /// and signatures the content readers hand out are made here, once.
    pub fn set_context(&self, context: Option<(ContextSpec, usize)>) {
        let slot = context.map(|(spec, token)| {
            let rate = f64::from(self.rate.load(Ordering::Relaxed).max(1));
            let tempo = spec
                .tempo
                .iter()
                .map(|p| ARAContentTempoEntry {
                    timePosition: p.frame as f64 / rate,
                    quarterPosition: p.quarter,
                })
                .collect();
            let bars = spec
                .bars
                .iter()
                .map(|b| ARAContentBarSignature {
                    numerator: i32::try_from(b.numerator).unwrap_or(i32::MAX),
                    denominator: i32::try_from(b.denominator).unwrap_or(i32::MAX),
                    position: b.quarter,
                })
                .collect();
            ContextSlot {
                token,
                spec,
                tempo: Arc::new(tempo),
                bars: Arc::new(bars),
            }
        });
        *lock(&self.context) = slot;
    }

    /// The song's tempo and meter as the plug-in was last told.
    #[allow(dead_code)]
    // Justification: kept for the tests and the callers that compare with what the plug-in read.
    pub fn context(&self) -> Option<ContextSpec> {
        lock(&self.context).as_ref().map(|c| c.spec.clone())
    }

    // ----- content the host offers ------------------------------------------------------------

    /// True when the reference is the musical context and the host has content of that type: the
    /// tempo entries and the bar signatures.
    pub fn context_content_available(&self, context: usize, kind: ARAContentType) -> bool {
        (kind == kARAContentTypeTempoEntries || kind == kARAContentTypeBarSignatures)
            && lock(&self.context)
                .as_ref()
                .is_some_and(|c| c.token == context)
    }

    /// Opens a reader on the content of the musical context, over all of it (a range is answered
    /// with the whole map, which contains it).
    pub fn create_content_reader(&self, context: usize, kind: ARAContentType) -> Option<usize> {
        let reader = {
            let slot = lock(&self.context);
            let c = slot.as_ref().filter(|c| c.token == context)?;
            if kind == kARAContentTypeTempoEntries {
                ContentReader::Tempo(Arc::clone(&c.tempo))
            } else if kind == kARAContentTypeBarSignatures {
                ContentReader::Bars(Arc::clone(&c.bars))
            } else {
                return None;
            }
        };
        let token = self.token();
        lock(&self.content_readers).insert(token, Arc::new(reader));
        Some(token)
    }

    pub fn content_reader(&self, token: usize) -> Option<Arc<ContentReader>> {
        lock(&self.content_readers).get(&token).cloned()
    }

    pub fn destroy_content_reader(&self, token: usize) -> bool {
        lock(&self.content_readers).remove(&token).is_some()
    }

    // ----- the archive being restored -----------------------------------------------------

    /// Makes `bytes`, stored under `id`, readable by the plug-in; returns the reference it reads
    /// them by. One archive at a time: the restore that made it ends it.
    pub fn begin_archive_read(&self, bytes: Vec<u8>, id: &str) -> Result<usize, String> {
        let id = CString::new(id).map_err(|_| "the archive id has a NUL in it".to_string())?;
        let mut slot = lock(&self.archive_in);
        if slot.is_some() {
            return Err("an archive is already being read".to_string());
        }
        let token = self.token();
        *slot = Some((token, Arc::new(ArchiveRead { bytes, id })));
        Ok(token)
    }

    /// The archive behind a reference, while it is being restored.
    pub fn archive_in(&self, token: usize) -> Option<Arc<ArchiveRead>> {
        match &*lock(&self.archive_in) {
            Some((t, a)) if *t == token => Some(Arc::clone(a)),
            _ => None,
        }
    }

    /// The restore is over: the plug-in may read the archive no more.
    pub fn end_archive_read(&self) {
        *lock(&self.archive_in) = None;
    }

    // ----- events -------------------------------------------------------------------------------

    /// Queues an event. A run of progress notes of one source is one note; a full queue drops.
    pub fn push(&self, event: AraEvent) {
        let mut q = lock(&self.events);
        if let AraEvent::AnalysisProgress {
            source,
            state: new_state @ AnalysisState::Updated(_),
        } = &event
            && let Some(AraEvent::AnalysisProgress {
                source: last,
                state: last_state @ AnalysisState::Updated(_),
            }) = q.items.last_mut()
            && last == source
        {
            *last_state = *new_state;
            return;
        }
        if q.items.len() >= MAX_EVENTS {
            q.dropped = q.dropped.saturating_add(1);
        } else {
            q.items.push(event);
        }
    }

    pub fn log(&self, text: impl Into<String>) {
        self.push(AraEvent::Log(text.into()));
    }

    /// Takes the queued events, the read failures counted per source, and a note when events
    /// were dropped.
    pub fn take_events(&self) -> Vec<AraEvent> {
        let mut events = {
            let mut q = lock(&self.events);
            let mut items = std::mem::take(&mut q.items);
            if q.dropped > 0 {
                items.push(AraEvent::Log(format!(
                    "{} events of the plug-in were dropped",
                    q.dropped
                )));
                q.dropped = 0;
            }
            items
        };
        let sources: Vec<Arc<SourceEntry>> = lock(&self.sources).values().cloned().collect();
        for s in sources {
            let count = s.errors.swap(0, Ordering::Relaxed);
            if count > 0 {
                events.push(AraEvent::ReadErrors {
                    source: s.id,
                    count,
                });
            }
        }
        events
    }

    /// True when the caller is on the model thread inside `notifyModelUpdates`; otherwise a note
    /// says what the plug-in did wrong.
    pub fn in_model_update(&self, call: &str) -> bool {
        let thread_ok = std::thread::current().id() == self.model_thread;
        let inside = self.notifying.load(Ordering::Acquire);
        if thread_ok && inside {
            return true;
        }
        self.log(format!(
            "{call} was called {} and is ignored",
            if thread_ok {
                "outside notifyModelUpdates"
            } else {
                "from a thread other than the model thread"
            }
        ));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::MemoryOpener;
    use std::path::PathBuf;

    fn spec(frames: u64, channels: u16) -> SourceSpec {
        SourceSpec {
            persistent: "s".into(),
            name: "s".into(),
            path: PathBuf::from("a.wav"),
            frames,
            rate: 48_000,
            channels,
            dormant: false,
        }
    }

    fn ramp(frames: usize, channels: usize) -> Vec<Vec<f32>> {
        (0..channels)
            .map(|c| (0..frames).map(|i| (i * 10 + c) as f32).collect())
            .collect()
    }

    fn state_with(frames: usize, channels: usize) -> (HostState, usize, Arc<MemoryOpener>) {
        let opener = Arc::new(MemoryOpener::new());
        opener.insert("a.wav", ramp(frames, channels));
        let state = HostState::new(opener.clone());
        let (token, entry) = state.add_source(SourceId(1), spec(frames as u64, channels as u16));
        entry.access.store(true, Ordering::SeqCst);
        (state, token, opener)
    }

    #[test]
    fn reads_inside_across_and_outside_the_file_are_exact_with_silence_outside() {
        let (state, token, _) = state_with(100, 2);
        let reader = state
            .reader(state.create_reader(token, false).unwrap())
            .unwrap();
        let file = ramp(100, 2);
        for (position, count) in [
            (10i64, 20usize),
            (-5, 20),
            (90, 30),
            (-30, 200),
            (200, 10),
            (-50, 20),
        ] {
            let mut l = vec![9.0f32; count];
            let mut r = vec![9.0f32; count];
            reader
                .read_f32(position, &mut [&mut l[..], &mut r[..]])
                .unwrap();
            for i in 0..count {
                let at = position + i as i64;
                let want = |c: usize| {
                    if (0..100).contains(&at) {
                        file[c][at as usize]
                    } else {
                        0.0
                    }
                };
                assert_eq!(l[i], want(0), "left at {at}");
                assert_eq!(r[i], want(1), "right at {at}");
            }
        }
    }

    #[test]
    fn wide_reads_equal_the_narrow_ones_converted_across_chunk_boundaries() {
        let frames = 3 * WIDE_CHUNK + 17;
        let (state, token, _) = state_with(frames, 2);
        let narrow = state
            .reader(state.create_reader(token, false).unwrap())
            .unwrap();
        let wide = state
            .reader(state.create_reader(token, true).unwrap())
            .unwrap();
        let count = frames + 100;
        let position = -40;
        let mut n = [vec![0.0f32; count], vec![0.0f32; count]];
        let mut w = [vec![1.0f64; count], vec![1.0f64; count]];
        {
            let [a, b] = &mut n;
            narrow
                .read_f32(position, &mut [&mut a[..], &mut b[..]])
                .unwrap();
            let [c, d] = &mut w;
            wide.read_f64(position, &mut [&mut c[..], &mut d[..]])
                .unwrap();
        }
        for ch in 0..2 {
            for i in 0..count {
                assert_eq!(w[ch][i], f64::from(n[ch][i]), "channel {ch} frame {i}");
            }
        }
    }

    #[test]
    fn a_reader_needs_sample_access_and_a_source_the_document_holds() {
        let (state, token, opener) = state_with(10, 1);
        assert!(state.create_reader(token + 1000, false).is_err());
        state
            .source(token)
            .unwrap()
            .access
            .store(false, Ordering::SeqCst);
        assert!(
            state
                .create_reader(token, false)
                .unwrap_err()
                .contains("access is off")
        );
        assert_eq!(opener.opened(), 0);
        state
            .source(token)
            .unwrap()
            .access
            .store(true, Ordering::SeqCst);
        let r = state.create_reader(token, false).unwrap();
        assert_eq!(state.open_readers(), 1);
        assert!(state.destroy_reader(r));
        assert_eq!(state.open_readers(), 0);
        assert!(!state.destroy_reader(r));
    }

    #[test]
    fn a_file_that_cannot_be_opened_is_a_counted_read_error() {
        let (state, token, opener) = state_with(10, 1);
        opener.remove(std::path::Path::new("a.wav"));
        assert!(state.create_reader(token, false).is_err());
        let events = state.take_events();
        assert!(events.contains(&AraEvent::ReadErrors {
            source: SourceId(1),
            count: 1
        }));
    }

    #[test]
    fn progress_notes_of_one_source_collapse_and_a_full_queue_drops_with_a_note() {
        let state = HostState::new(Arc::new(MemoryOpener::new()));
        for i in 0..10 {
            state.push(AraEvent::AnalysisProgress {
                source: SourceId(1),
                state: AnalysisState::Updated(i as f32 / 10.0),
            });
        }
        assert_eq!(state.take_events().len(), 1);
        for _ in 0..MAX_EVENTS + 5 {
            state.push(AraEvent::DocumentDataChanged);
        }
        let events = state.take_events();
        assert_eq!(events.len(), MAX_EVENTS + 1);
        assert!(matches!(events.last(), Some(AraEvent::Log(t)) if t.contains("5 events")));
    }

    #[test]
    fn the_archive_grows_where_it_is_written_and_stops_at_its_bound() {
        let mut a = ArchiveBuffer { data: Vec::new() };
        assert!(a.write(0, b"ab"));
        assert!(a.write(4, b"cd"));
        assert_eq!(a.data, b"ab\0\0cd");
        assert!(!a.write(MAX_ARCHIVE_BYTES, b"x"));
        assert!(!a.write(usize::MAX, b"x"));
    }
}
