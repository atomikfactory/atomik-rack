//! A fake ARA host for the tests of `ara-core`: the five host tables over in-memory sources, and
//! a thin typed wrapper over the plug-in's function tables, so a test reads like a host's code.
//!
//! The plug-in keeps process-wide state (its init count, its record of violations, the assert
//! function address), so every test takes [`serial`] first.

#![allow(dead_code)]

use atomik_ara_api::*;
use atomik_test_ara_core::{AraInstance, Flavor, factory};
use std::cell::UnsafeCell;
use std::collections::BTreeMap;
use std::ffi::{CString, c_void};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

static SERIAL: Mutex<()> = Mutex::new(());

/// Takes the lock that serialises the tests of this binary and clears the plug-in's record.
pub fn serial() -> MutexGuard<'static, ()> {
    let guard = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    atomik_test_ara_core::take_violations();
    ASSERTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    guard
}

// ----- the assert function --------------------------------------------------------------------------

/// What the plug-in reported through the host's assert function: `(category, diagnosis)`.
pub static ASSERTS: Mutex<Vec<(i32, String)>> = Mutex::new(Vec::new());

// SAFETY: the function the host registers; the plug-in calls it with a null-terminated diagnosis.
unsafe extern "C" fn assert_fn(
    category: ARAAssertCategory,
    _arg: *const c_void,
    diagnosis: *const std::ffi::c_char,
) {
    // SAFETY: the diagnosis is a null-terminated string valid for the call.
    let text = unsafe { std::ffi::CStr::from_ptr(diagnosis) }
        .to_string_lossy()
        .into_owned();
    ASSERTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((category, text));
}

/// The address the interface wants: a pointer to a function pointer that stays valid.
struct Slot(UnsafeCell<Option<ARAAssertFunction>>);
// SAFETY: the slot is written once, here, and only read after.
unsafe impl Sync for Slot {}

static SLOT: Slot = Slot(UnsafeCell::new(Some(assert_fn)));

pub fn assert_slot() -> *mut Option<ARAAssertFunction> {
    SLOT.0.get()
}

// ----- the host ------------------------------------------------------------------------------------------

pub struct FakeSource {
    pub data: Vec<Vec<f32>>,
    pub rate: f64,
}

/// What the fake host remembers of the plug-in's calls.
#[derive(Default)]
pub struct FakeHost {
    pub sources: Mutex<BTreeMap<usize, FakeSource>>,
    readers: Mutex<BTreeMap<usize, (usize, bool)>>,
    next_reader: AtomicUsize,
    pub wide_readers: AtomicUsize,
    pub narrow_readers: AtomicUsize,
    pub archive: Mutex<Vec<u8>>,
    pub archive_id: Mutex<Option<CString>>,
    pub updates: Mutex<Vec<String>>,
    pub tempo: Mutex<Vec<ARAContentTempoEntry>>,
    pub bars: Mutex<Vec<ARAContentBarSignature>>,
    pub content_readers: Mutex<BTreeMap<usize, u8>>,
    pub requests: Mutex<Vec<&'static str>>,
    pub in_notify: AtomicBool,
    pub notify_outside: AtomicUsize,
    pub reads: AtomicUsize,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeHost {
    pub fn new() -> Box<Self> {
        Box::default()
    }

    pub fn add_source(&self, key: usize, data: Vec<Vec<f32>>, rate: f64) {
        lock(&self.sources).insert(key, FakeSource { data, rate });
    }

    pub fn open_readers(&self) -> usize {
        lock(&self.readers).len()
    }

    pub fn log(&self) -> Vec<String> {
        lock(&self.updates).clone()
    }

    fn me(r: *mut c_void) -> &'static FakeHost {
        // SAFETY: every host reference of this fake is the address of a boxed `FakeHost` that the
        // test keeps alive until its session ends.
        unsafe { &*(r as *const FakeHost) }
    }

    pub fn instance(&self) -> ARADocumentControllerHostInstance {
        let me = (self as *const FakeHost).cast_mut().cast::<c_void>();
        ARADocumentControllerHostInstance {
            structSize: size_of::<ARADocumentControllerHostInstance>(),
            audioAccessControllerHostRef: ARAAudioAccessControllerHostRef(me),
            audioAccessControllerInterface: &AUDIO,
            archivingControllerHostRef: ARAArchivingControllerHostRef(me),
            archivingControllerInterface: &ARCHIVING,
            contentAccessControllerHostRef: ARAContentAccessControllerHostRef(me),
            contentAccessControllerInterface: &CONTENT,
            modelUpdateControllerHostRef: ARAModelUpdateControllerHostRef(me),
            modelUpdateControllerInterface: &UPDATE,
            playbackControllerHostRef: ARAPlaybackControllerHostRef(me),
            playbackControllerInterface: &PLAYBACK,
        }
    }
}

/// Defines a function of a host table.
macro_rules! host_fn {
    (fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? $body:block) => {
        // SAFETY: a C entry point the plug-in calls with the arguments the interface fixes.
        unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? $body
    };
}

host_fn! {
    fn open_reader(c: ARAAudioAccessControllerHostRef, source: ARAAudioSourceHostRef, wide: ARABool) -> ARAAudioReaderHostRef {
        let h = FakeHost::me(c.0);
        if !lock(&h.sources).contains_key(&(source.0 as usize)) {
            return ARAAudioReaderHostRef::NULL;
        }
        let id = h.next_reader.fetch_add(1, Ordering::SeqCst) + 1;
        let wide = wide != kARAFalse;
        lock(&h.readers).insert(id, (source.0 as usize, wide));
        if wide { h.wide_readers.fetch_add(1, Ordering::SeqCst) } else { h.narrow_readers.fetch_add(1, Ordering::SeqCst) };
        ARAAudioReaderHostRef(id as *mut c_void)
    }
}

host_fn! {
    fn read_samples(c: ARAAudioAccessControllerHostRef, reader: ARAAudioReaderHostRef, position: ARASamplePosition, count: ARASampleCount, buffers: *const *mut c_void) -> ARABool {
        let h = FakeHost::me(c.0);
        let Some(&(source, wide)) = lock(&h.readers).get(&(reader.0 as usize)) else {
            return kARAFalse;
        };
        h.reads.fetch_add(1, Ordering::SeqCst);
        let sources = lock(&h.sources);
        let Some(s) = sources.get(&source) else {
            return kARAFalse;
        };
        for (ch, data) in s.data.iter().enumerate() {
            // SAFETY: the plug-in passes one buffer of `count` samples per channel.
            let buffer = unsafe { *buffers.add(ch) };
            for i in 0..count {
                let at = position + i;
                let v = usize::try_from(at).ok().and_then(|a| data.get(a)).copied().unwrap_or(0.0);
                // SAFETY: `i < count`, inside the plug-in's buffer; the sample type is the one the
                // reader was opened for.
                unsafe {
                    if wide {
                        buffer.cast::<f64>().add(i as usize).write_unaligned(f64::from(v));
                    } else {
                        buffer.cast::<f32>().add(i as usize).write_unaligned(v);
                    }
                }
            }
        }
        kARATrue
    }
}

host_fn! {
    fn close_reader(c: ARAAudioAccessControllerHostRef, reader: ARAAudioReaderHostRef) {
        lock(&FakeHost::me(c.0).readers).remove(&(reader.0 as usize));
    }
}

static AUDIO: ARAAudioAccessControllerInterface = ARAAudioAccessControllerInterface {
    structSize: size_of::<ARAAudioAccessControllerInterface>(),
    createAudioReaderForSource: Some(open_reader),
    readAudioSamples: Some(read_samples),
    destroyAudioReader: Some(close_reader),
};

host_fn! {
    fn archive_size(c: ARAArchivingControllerHostRef, _r: ARAArchiveReaderHostRef) -> ARASize {
        lock(&FakeHost::me(c.0).archive).len()
    }
}

host_fn! {
    fn archive_read(c: ARAArchivingControllerHostRef, _r: ARAArchiveReaderHostRef, position: ARASize, length: ARASize, buffer: *mut ARAByte) -> ARABool {
        let a = lock(&FakeHost::me(c.0).archive);
        let Some(src) = a.get(position..position + length) else {
            return kARAFalse;
        };
        // SAFETY: the plug-in passes a buffer of `length` bytes.
        unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), buffer, length) };
        kARATrue
    }
}

host_fn! {
    fn archive_write(c: ARAArchivingControllerHostRef, _w: ARAArchiveWriterHostRef, position: ARASize, length: ARASize, buffer: *const ARAByte) -> ARABool {
        let mut a = lock(&FakeHost::me(c.0).archive);
        if a.len() < position + length {
            a.resize(position + length, 0);
        }
        // SAFETY: the plug-in passes `length` readable bytes.
        let src = unsafe { std::slice::from_raw_parts(buffer, length) };
        a[position..position + length].copy_from_slice(src);
        kARATrue
    }
}

host_fn! {
    fn archive_progress(c: ARAArchivingControllerHostRef, value: f32) {
        lock(&FakeHost::me(c.0).updates).push(format!("archiving:{value:.2}"));
    }
}

host_fn! {
    fn unarchive_progress(c: ARAArchivingControllerHostRef, value: f32) {
        lock(&FakeHost::me(c.0).updates).push(format!("unarchiving:{value:.2}"));
    }
}

host_fn! {
    fn archive_id_of(c: ARAArchivingControllerHostRef, _r: ARAArchiveReaderHostRef) -> ARAPersistentID {
        lock(&FakeHost::me(c.0).archive_id).as_ref().map_or(std::ptr::null(), |s| s.as_ptr())
    }
}

static ARCHIVING: ARAArchivingControllerInterface = ARAArchivingControllerInterface {
    structSize: size_of::<ARAArchivingControllerInterface>(),
    getArchiveSize: Some(archive_size),
    readBytesFromArchive: Some(archive_read),
    writeBytesToArchive: Some(archive_write),
    notifyDocumentArchivingProgress: Some(archive_progress),
    notifyDocumentUnarchivingProgress: Some(unarchive_progress),
    getDocumentArchiveID: Some(archive_id_of),
};

host_fn! {
    fn context_available(c: ARAContentAccessControllerHostRef, _m: ARAMusicalContextHostRef, kind: ARAContentType) -> ARABool {
        let h = FakeHost::me(c.0);
        let yes = (kind == kARAContentTypeTempoEntries && !lock(&h.tempo).is_empty())
            || (kind == kARAContentTypeBarSignatures && !lock(&h.bars).is_empty());
        if yes { kARATrue } else { kARAFalse }
    }
}

host_fn! {
    fn context_grade(_c: ARAContentAccessControllerHostRef, _m: ARAMusicalContextHostRef, _kind: ARAContentType) -> ARAContentGrade {
        kARAContentGradeApproved
    }
}

host_fn! {
    fn context_reader(c: ARAContentAccessControllerHostRef, _m: ARAMusicalContextHostRef, kind: ARAContentType, _range: *const ARAContentTimeRange) -> ARAContentReaderHostRef {
        let h = FakeHost::me(c.0);
        let mut readers = lock(&h.content_readers);
        let id = readers.len() + 1;
        readers.insert(id, u8::from(kind == kARAContentTypeBarSignatures));
        ARAContentReaderHostRef(id as *mut c_void)
    }
}

host_fn! {
    fn source_available(_c: ARAContentAccessControllerHostRef, _s: ARAAudioSourceHostRef, _kind: ARAContentType) -> ARABool {
        kARAFalse
    }
}

host_fn! {
    fn source_grade(_c: ARAContentAccessControllerHostRef, _s: ARAAudioSourceHostRef, _kind: ARAContentType) -> ARAContentGrade {
        kARAContentGradeInitial
    }
}

host_fn! {
    fn source_reader(_c: ARAContentAccessControllerHostRef, _s: ARAAudioSourceHostRef, _kind: ARAContentType, _range: *const ARAContentTimeRange) -> ARAContentReaderHostRef {
        ARAContentReaderHostRef::NULL
    }
}

host_fn! {
    fn reader_count(c: ARAContentAccessControllerHostRef, r: ARAContentReaderHostRef) -> ARAInt32 {
        let h = FakeHost::me(c.0);
        let kind = lock(&h.content_readers).get(&(r.0 as usize)).copied().unwrap_or(0);
        i32::try_from(if kind == 1 { lock(&h.bars).len() } else { lock(&h.tempo).len() }).unwrap_or(0)
    }
}

host_fn! {
    fn reader_event(c: ARAContentAccessControllerHostRef, r: ARAContentReaderHostRef, index: ARAInt32) -> *const c_void {
        let h = FakeHost::me(c.0);
        let kind = lock(&h.content_readers).get(&(r.0 as usize)).copied().unwrap_or(0);
        let i = usize::try_from(index).unwrap_or(0);
        // The vectors are not changed while a reader is open, so the element's address stays valid.
        if kind == 1 {
            lock(&h.bars).get(i).map_or(std::ptr::null(), |e| std::ptr::from_ref(e).cast())
        } else {
            lock(&h.tempo).get(i).map_or(std::ptr::null(), |e| std::ptr::from_ref(e).cast())
        }
    }
}

host_fn! {
    fn reader_destroy(c: ARAContentAccessControllerHostRef, r: ARAContentReaderHostRef) {
        lock(&FakeHost::me(c.0).content_readers).remove(&(r.0 as usize));
    }
}

static CONTENT: ARAContentAccessControllerInterface = ARAContentAccessControllerInterface {
    structSize: size_of::<ARAContentAccessControllerInterface>(),
    isMusicalContextContentAvailable: Some(context_available),
    getMusicalContextContentGrade: Some(context_grade),
    createMusicalContextContentReader: Some(context_reader),
    isAudioSourceContentAvailable: Some(source_available),
    getAudioSourceContentGrade: Some(source_grade),
    createAudioSourceContentReader: Some(source_reader),
    getContentReaderEventCount: Some(reader_count),
    getContentReaderDataForEvent: Some(reader_event),
    destroyContentReader: Some(reader_destroy),
};

/// Records a model update, and that it came while the host was inside `notifyModelUpdates`.
fn note(c: ARAModelUpdateControllerHostRef, text: String) {
    let h = FakeHost::me(c.0);
    if !h.in_notify.load(Ordering::SeqCst) {
        h.notify_outside.fetch_add(1, Ordering::SeqCst);
    }
    lock(&h.updates).push(text);
}

fn range_text(r: *const ARAContentTimeRange) -> String {
    if r.is_null() {
        "all".into()
    } else {
        // SAFETY: a non-null range is the plug-in's struct, valid for the call.
        let (s, d) = unsafe {
            (
                read_member!(r, ARAContentTimeRange, start),
                read_member!(r, ARAContentTimeRange, duration),
            )
        };
        format!("{s:.6}+{d:.6}")
    }
}

host_fn! {
    fn analysis_progress(c: ARAModelUpdateControllerHostRef, s: ARAAudioSourceHostRef, state: ARAAnalysisProgressState, value: f32) {
        note(c, format!("analysis:{}:{state}:{value:.2}", s.0 as usize));
    }
}

host_fn! {
    fn source_changed(c: ARAModelUpdateControllerHostRef, s: ARAAudioSourceHostRef, range: *const ARAContentTimeRange, flags: ARAContentUpdateFlags) {
        note(c, format!("source:{}:{}:{flags}", s.0 as usize, range_text(range)));
    }
}

host_fn! {
    fn modification_changed(c: ARAModelUpdateControllerHostRef, m: ARAAudioModificationHostRef, range: *const ARAContentTimeRange, flags: ARAContentUpdateFlags) {
        note(c, format!("modification:{}:{}:{flags}", m.0 as usize, range_text(range)));
    }
}

host_fn! {
    fn region_changed(c: ARAModelUpdateControllerHostRef, r: ARAPlaybackRegionHostRef, range: *const ARAContentTimeRange, flags: ARAContentUpdateFlags) {
        note(c, format!("region:{}:{}:{flags}", r.0 as usize, range_text(range)));
    }
}

host_fn! {
    fn document_changed(c: ARAModelUpdateControllerHostRef) {
        note(c, "document".into());
    }
}

static UPDATE: ARAModelUpdateControllerInterface = ARAModelUpdateControllerInterface {
    structSize: size_of::<ARAModelUpdateControllerInterface>(),
    notifyAudioSourceAnalysisProgress: Some(analysis_progress),
    notifyAudioSourceContentChanged: Some(source_changed),
    notifyAudioModificationContentChanged: Some(modification_changed),
    notifyPlaybackRegionContentChanged: Some(region_changed),
    notifyDocumentDataChanged: Some(document_changed),
};

host_fn! {
    fn request_start(c: ARAPlaybackControllerHostRef) {
        lock(&FakeHost::me(c.0).requests).push("start");
    }
}

host_fn! {
    fn request_stop(c: ARAPlaybackControllerHostRef) {
        lock(&FakeHost::me(c.0).requests).push("stop");
    }
}

host_fn! {
    fn request_position(c: ARAPlaybackControllerHostRef, _t: ARATimePosition) {
        lock(&FakeHost::me(c.0).requests).push("position");
    }
}

host_fn! {
    fn request_cycle_range(c: ARAPlaybackControllerHostRef, _s: ARATimePosition, _d: ARATimeDuration) {
        lock(&FakeHost::me(c.0).requests).push("cycle range");
    }
}

host_fn! {
    fn request_cycle(c: ARAPlaybackControllerHostRef, _on: ARABool) {
        lock(&FakeHost::me(c.0).requests).push("cycle");
    }
}

static PLAYBACK: ARAPlaybackControllerInterface = ARAPlaybackControllerInterface {
    structSize: size_of::<ARAPlaybackControllerInterface>(),
    requestStartPlayback: Some(request_start),
    requestStopPlayback: Some(request_stop),
    requestSetPlaybackPosition: Some(request_position),
    requestSetCycleRange: Some(request_cycle_range),
    requestEnableCycle: Some(request_cycle),
};

// ----- a session: the factory, initialised, and one document controller -----------------------------------

/// Calls a member of the plug-in's document controller table.
macro_rules! ctl {
    ($s:expr, $member:ident ( $($arg:expr),* )) => {{
        // SAFETY: the table is the plug-in's static one; the member is present in the full table.
        let f = unsafe { read_member!($s.iface, ARADocumentControllerInterface, $member) }.expect("table member");
        // SAFETY: the plug-in's function with the controller reference it gave.
        unsafe { f($s.r $(, $arg)*) }
    }};
}
pub(crate) use ctl;

/// A document controller of the plug-in driven through its tables.
pub struct Session {
    pub host: Box<FakeHost>,
    pub flavor: Flavor,
    pub r: ARADocumentControllerRef,
    pub iface: *const ARADocumentControllerInterface,
    pub initialised: bool,
}

pub fn config(generation: i32) -> ARAInterfaceConfiguration {
    ARAInterfaceConfiguration {
        structSize: size_of::<ARAInterfaceConfiguration>(),
        desiredApiGeneration: generation,
        assertFunctionAddress: assert_slot(),
    }
}

/// Initialises the factory of a flavor once, for the generation asked.
pub fn initialise(flavor: Flavor, generation: i32) {
    let f = factory(flavor);
    let c = config(generation);
    // SAFETY: the factory is static data of the plug-in; the configuration lives for the call.
    unsafe {
        let init = read_member!(f, ARAFactory, initializeARAWithConfiguration).expect("init");
        init(&c);
    }
}

pub fn uninitialise(flavor: Flavor) {
    let f = factory(flavor);
    // SAFETY: the factory is static data of the plug-in.
    unsafe {
        let un = read_member!(f, ARAFactory, uninitializeARA).expect("uninit");
        un();
    }
}

impl Session {
    /// Initialises ARA at the newest generation and creates a document controller.
    pub fn open(flavor: Flavor, name: &str) -> Self {
        Self::open_at(flavor, name, kARAAPIGeneration_2_3_Final)
    }

    pub fn open_at(flavor: Flavor, name: &str, generation: i32) -> Self {
        initialise(flavor, generation);
        let host = FakeHost::new();
        let f = factory(flavor);
        let hi = host.instance();
        let cname = CString::new(name).unwrap();
        let props = ARADocumentProperties {
            structSize: size_of::<ARADocumentProperties>(),
            name: cname.as_ptr(),
        };
        // SAFETY: the factory is static data; the host instance and properties live for the call.
        let block = unsafe {
            let create =
                read_member!(f, ARAFactory, createDocumentControllerWithDocument).expect("create");
            create(&hi, &props)
        };
        assert!(!block.is_null(), "the plug-in refused the document");
        // SAFETY: the block is the plug-in's, valid until the controller is destroyed.
        let (r, iface) = unsafe {
            (
                read_member!(block, ARADocumentControllerInstance, documentControllerRef),
                read_member!(
                    block,
                    ARADocumentControllerInstance,
                    documentControllerInterface
                ),
            )
        };
        Self {
            host,
            flavor,
            r,
            iface,
            initialised: true,
        }
    }

    pub fn begin(&self) {
        ctl!(self, beginEditing());
    }

    pub fn end(&self) {
        ctl!(self, endEditing());
    }

    /// One edit cycle around `f`.
    pub fn edit<R>(&self, f: impl FnOnce(&Self) -> R) -> R {
        self.begin();
        let r = f(self);
        self.end();
        r
    }

    pub fn notify(&self) {
        self.host.in_notify.store(true, Ordering::SeqCst);
        ctl!(self, notifyModelUpdates());
        self.host.in_notify.store(false, Ordering::SeqCst);
    }

    pub fn context(&self, host: usize, name: &str) -> ARAMusicalContextRef {
        let n = CString::new(name).unwrap();
        let p = ARAMusicalContextProperties {
            structSize: size_of::<ARAMusicalContextProperties>(),
            name: n.as_ptr(),
            orderIndex: 0,
            color: std::ptr::null(),
        };
        ctl!(
            self,
            createMusicalContext(ARAMusicalContextHostRef(host as *mut c_void), &p)
        )
    }

    pub fn sequence(
        &self,
        host: usize,
        name: &str,
        context: ARAMusicalContextRef,
    ) -> ARARegionSequenceRef {
        let n = CString::new(name).unwrap();
        let p = ARARegionSequenceProperties {
            structSize: size_of::<ARARegionSequenceProperties>(),
            name: n.as_ptr(),
            orderIndex: 0,
            musicalContextRef: context,
            color: std::ptr::null(),
        };
        ctl!(
            self,
            createRegionSequence(ARARegionSequenceHostRef(host as *mut c_void), &p)
        )
    }

    /// Adds a source to the fake host and creates it in the plug-in.
    pub fn source(
        &self,
        host: usize,
        id: &str,
        data: Vec<Vec<f32>>,
        rate: f64,
        wide: bool,
    ) -> ARAAudioSourceRef {
        let frames = data[0].len() as i64;
        let channels = data.len() as i32;
        self.host.add_source(host, data, rate);
        self.source_props(host, id, frames, rate, channels, wide)
    }

    pub fn source_props(
        &self,
        host: usize,
        id: &str,
        frames: i64,
        rate: f64,
        channels: i32,
        wide: bool,
    ) -> ARAAudioSourceRef {
        let (n, i) = (CString::new(id).unwrap(), CString::new(id).unwrap());
        let p = ARAAudioSourceProperties {
            structSize: size_of::<ARAAudioSourceProperties>(),
            name: n.as_ptr(),
            persistentID: i.as_ptr(),
            sampleCount: frames,
            sampleRate: rate,
            channelCount: channels,
            merits64BitSamples: if wide { kARATrue } else { kARAFalse },
            channelArrangementDataType: kARAChannelArrangementUndefined,
            channelArrangement: std::ptr::null(),
        };
        ctl!(
            self,
            createAudioSource(ARAAudioSourceHostRef(host as *mut c_void), &p)
        )
    }

    pub fn modification(
        &self,
        host: usize,
        id: &str,
        source: ARAAudioSourceRef,
    ) -> ARAAudioModificationRef {
        let (n, i) = (CString::new(id).unwrap(), CString::new(id).unwrap());
        let p = ARAAudioModificationProperties {
            structSize: size_of::<ARAAudioModificationProperties>(),
            name: n.as_ptr(),
            persistentID: i.as_ptr(),
        };
        ctl!(
            self,
            createAudioModification(source, ARAAudioModificationHostRef(host as *mut c_void), &p)
        )
    }

    pub fn clone_modification(
        &self,
        host: usize,
        id: &str,
        from: ARAAudioModificationRef,
    ) -> ARAAudioModificationRef {
        let (n, i) = (CString::new(id).unwrap(), CString::new(id).unwrap());
        let p = ARAAudioModificationProperties {
            structSize: size_of::<ARAAudioModificationProperties>(),
            name: n.as_ptr(),
            persistentID: i.as_ptr(),
        };
        ctl!(
            self,
            cloneAudioModification(from, ARAAudioModificationHostRef(host as *mut c_void), &p)
        )
    }

    /// A region of `modification` from modification time `mod_start` seconds, `duration` long,
    /// placed at `play_start` seconds.
    pub fn region(
        &self,
        host: usize,
        modification: ARAAudioModificationRef,
        sequence: ARARegionSequenceRef,
        mod_start: f64,
        duration: f64,
        play_start: f64,
    ) -> ARAPlaybackRegionRef {
        let n = CString::new("region").unwrap();
        let p = region_props(n.as_ptr(), sequence, mod_start, duration, play_start);
        ctl!(
            self,
            createPlaybackRegion(
                modification,
                ARAPlaybackRegionHostRef(host as *mut c_void),
                &p
            )
        )
    }

    pub fn enable_access(&self, s: ARAAudioSourceRef, on: bool) {
        ctl!(
            self,
            enableAudioSourceSamplesAccess(s, if on { kARATrue } else { kARAFalse })
        );
    }

    pub fn preserving(&self, m: ARAAudioModificationRef) -> bool {
        ctl!(self, isAudioModificationPreservingAudioSourceSignal(m)) == kARATrue
    }

    /// Stores everything (no filter) and returns the archive bytes the host received.
    pub fn store(&self) -> Option<Vec<u8>> {
        self.host.archive.lock().unwrap().clear();
        let ok = ctl!(
            self,
            storeObjectsToArchive(
                ARAArchiveWriterHostRef(std::ptr::null_mut()),
                std::ptr::null()
            )
        ) == kARATrue;
        ok.then(|| self.host.archive.lock().unwrap().clone())
    }

    /// Restores (no filter) from bytes, inside the caller's edit cycle.
    pub fn restore(&self, bytes: Vec<u8>, archive_id: Option<&str>) -> bool {
        *self.host.archive.lock().unwrap() = bytes;
        *self.host.archive_id.lock().unwrap() = archive_id.map(|s| CString::new(s).unwrap());
        ctl!(
            self,
            restoreObjectsFromArchive(
                ARAArchiveReaderHostRef(std::ptr::null_mut()),
                std::ptr::null()
            )
        ) == kARATrue
    }

    pub fn destroy(mut self) {
        self.close();
    }

    fn close(&mut self) {
        if self.initialised {
            self.initialised = false;
            ctl!(self, destroyDocumentController());
            uninitialise(self.flavor);
        }
    }
}

impl Drop for Session {
    /// A test that ends without destroying its document leaves nothing behind for the next one.
    fn drop(&mut self) {
        self.close();
    }
}

pub fn region_props(
    name: *const std::ffi::c_char,
    sequence: ARARegionSequenceRef,
    mod_start: f64,
    duration: f64,
    play_start: f64,
) -> ARAPlaybackRegionProperties {
    ARAPlaybackRegionProperties {
        structSize: size_of::<ARAPlaybackRegionProperties>(),
        transformationFlags: kARAPlaybackTransformationNoChanges,
        startInModificationTime: mod_start,
        durationInModificationTime: duration,
        startInPlaybackTime: play_start,
        durationInPlaybackTime: duration,
        musicalContextRef: ARAMusicalContextRef::NULL,
        regionSequenceRef: sequence,
        name,
        color: std::ptr::null(),
    }
}

// ----- instances ------------------------------------------------------------------------------------------------

/// Binds a fresh instance with roles; the extension instance it returns is read by value.
pub struct Bound {
    pub instance: AraInstance,
    pub playback: Option<(ARAPlaybackRendererRef, *const ARAPlaybackRendererInterface)>,
    pub editor: Option<(ARAEditorRendererRef, *const ARAEditorRendererInterface)>,
    pub view: Option<(ARAEditorViewRef, *const ARAEditorViewInterface)>,
}

pub fn bind(s: &Session, known: i32, assigned: i32) -> Bound {
    let mut instance = AraInstance::new();
    let block = instance.bind(s.r, known, assigned);
    assert!(!block.is_null(), "the plug-in refused the binding");
    // SAFETY: the block is the plug-in's, valid until the instance is dropped.
    let (pr, pi, er, ei, vr, vi) = unsafe {
        (
            read_member!(block, ARAPlugInExtensionInstance, playbackRendererRef),
            read_member!(block, ARAPlugInExtensionInstance, playbackRendererInterface),
            read_member!(block, ARAPlugInExtensionInstance, editorRendererRef),
            read_member!(block, ARAPlugInExtensionInstance, editorRendererInterface),
            read_member!(block, ARAPlugInExtensionInstance, editorViewRef),
            read_member!(block, ARAPlugInExtensionInstance, editorViewInterface),
        )
    };
    Bound {
        instance,
        playback: (!pr.is_null()).then_some((pr, pi)),
        editor: (!er.is_null()).then_some((er, ei)),
        view: (!vr.is_null()).then_some((vr, vi)),
    }
}

impl Bound {
    pub fn add_region(&self, r: ARAPlaybackRegionRef) {
        let (rend, t) = self.playback.expect("playback role");
        // SAFETY: the plug-in's static table and the renderer reference it gave.
        unsafe {
            read_member!(t, ARAPlaybackRendererInterface, addPlaybackRegion).expect("add")(rend, r)
        };
    }

    pub fn remove_region(&self, r: ARAPlaybackRegionRef) {
        let (rend, t) = self.playback.expect("playback role");
        // SAFETY: as above.
        unsafe {
            read_member!(t, ARAPlaybackRendererInterface, removePlaybackRegion).expect("remove")(
                rend, r,
            )
        };
    }

    pub fn editor_add_region(&self, r: ARAPlaybackRegionRef) {
        let (rend, t) = self.editor.expect("editor role");
        // SAFETY: as above.
        unsafe {
            read_member!(t, ARAEditorRendererInterface, addPlaybackRegion).expect("add")(rend, r)
        };
    }

    pub fn editor_remove_region(&self, r: ARAPlaybackRegionRef) {
        let (rend, t) = self.editor.expect("editor role");
        // SAFETY: as above.
        unsafe {
            read_member!(t, ARAEditorRendererInterface, removePlaybackRegion).expect("remove")(
                rend, r,
            )
        };
    }

    pub fn editor_remove_sequence(&self, s: ARARegionSequenceRef) {
        let (rend, t) = self.editor.expect("editor role");
        // SAFETY: as above.
        unsafe {
            read_member!(t, ARAEditorRendererInterface, removeRegionSequence).expect("remove")(
                rend, s,
            )
        };
    }

    pub fn editor_add_sequence(&self, s: ARARegionSequenceRef) {
        let (rend, t) = self.editor.expect("editor role");
        // SAFETY: as above.
        unsafe {
            read_member!(t, ARAEditorRendererInterface, addRegionSequence).expect("add")(rend, s)
        };
    }

    /// Tells the editor view what is selected.
    pub fn select(&self, regions: &[ARAPlaybackRegionRef], sequences: &[ARARegionSequenceRef]) {
        let (view, t) = self.view.expect("view role");
        let sel = ARAViewSelection {
            structSize: size_of::<ARAViewSelection>(),
            playbackRegionRefsCount: regions.len(),
            playbackRegionRefs: regions.as_ptr(),
            regionSequenceRefsCount: sequences.len(),
            regionSequenceRefs: sequences.as_ptr(),
            timeRange: std::ptr::null(),
        };
        // SAFETY: as above; the selection and its arrays live for the call.
        unsafe {
            read_member!(t, ARAEditorViewInterface, notifySelection).expect("select")(view, &sel)
        };
    }

    /// Sets the parameters of an edit and pulses a trigger.
    pub fn edit(&mut self, start: u64, end: u64, gain_milli: u32, flip: bool, everything: bool) {
        use atomik_test_ara_core::instance::params;
        self.instance.set_param(params::SEL_START, start as f64);
        self.instance.set_param(params::SEL_END, end as f64);
        self.instance.set_param(params::GAIN, f64::from(gain_milli));
        self.instance
            .set_param(params::FLIP, if flip { 1.0 } else { 0.0 });
        let trigger = if everything {
            params::APPLY_ALL
        } else {
            params::APPLY
        };
        self.instance.set_param(trigger, 1.0);
        self.instance.set_param(trigger, 0.0);
    }
}

/// A deterministic test signal of `frames` frames: a different one per channel.
pub fn signal(frames: usize, channels: usize, seed: u32) -> Vec<Vec<f32>> {
    (0..channels)
        .map(|c| {
            (0..frames)
                .map(|n| {
                    let x = (n as u32)
                        .wrapping_mul(2_654_435_761)
                        .wrapping_add(seed)
                        .wrapping_add(c as u32 * 977);
                    (f32::from((x >> 16) as u16) / 32768.0) - 1.0
                })
                .collect()
        })
        .collect()
}
