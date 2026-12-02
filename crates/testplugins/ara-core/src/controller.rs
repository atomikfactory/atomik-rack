//! The document controller of the test plug-in: the function table the host calls, one
//! function per member in header order, with the strict checks of the interface's rules.

use crate::archive::{self, ARCHIVE_ID_V1, ARCHIVE_ID_V2, Archive, ArchivedModification};
use crate::check::report;
use crate::doc::{
    Context, Doc, DocSnapshot, Flavor, Modification, Reader, Region, Sequence, Source, State, lock,
};
use crate::host::{HostSide, cstr};
use atomik_ara_api::*;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Every live document controller by the address that is its reference.
static DOCS: Mutex<BTreeMap<usize, Arc<Doc>>> = Mutex::new(BTreeMap::new());

pub(crate) fn doc_by_ref(r: ARADocumentControllerRef) -> Option<Arc<Doc>> {
    lock(&DOCS).get(&(r.0 as usize)).cloned()
}

/// A copy of the plug-in's view of the document behind a controller reference (a test hook:
/// `None` for a reference that is not a live document controller).
pub fn snapshot(controller: ARADocumentControllerRef) -> Option<DocSnapshot> {
    doc_by_ref(controller).map(|d| d.snapshot())
}

/// Number of document controllers alive.
pub fn live_documents() -> usize {
    lock(&DOCS).len()
}

/// The document of a reference for a call; reports a reference that is not one. A call from the
/// wrong thread is reported when `thread` is set.
fn lookup(r: ARADocumentControllerRef, call: &str, thread: bool) -> Option<Arc<Doc>> {
    let Some(doc) = doc_by_ref(r) else {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: not a reference of a live document controller"),
        );
        return None;
    };
    if thread {
        doc.check_thread(call);
    }
    Some(doc)
}

// ----- reading what the host hands over ------------------------------------------------------------------

/// Reads the name member of a struct whose `structSize` reaches it.
fn name_at(p: *const c_void, reach: bool, read: impl FnOnce() -> ARAUtf8String) -> String {
    let _ = p;
    if reach {
        cstr(read()).unwrap_or_default()
    } else {
        String::new()
    }
}

struct SourceProps {
    name: String,
    id: String,
    frames: i64,
    rate: f64,
    channels: i32,
    merits64: bool,
}

fn read_source(p: *const ARAAudioSourceProperties, call: &str) -> Option<SourceProps> {
    if p.is_null() {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: null properties"),
        );
        return None;
    }
    // SAFETY: a non-null properties pointer is the host's struct, valid for reads of its size.
    let size = unsafe { read_member!(p, ARAAudioSourceProperties, structSize) };
    if size < kARAAudioSourcePropertiesMinSize {
        report(
            kARAAssertInvalidArgument,
            format!(
                "{call}: audio source properties are {size} bytes, the interface needs {kARAAudioSourcePropertiesMinSize}"
            ),
        );
        return None;
    }
    // SAFETY: the struct reaches `merits64BitSamples` (checked), and its strings are valid for the call.
    let (name, id, frames, rate, channels, merits) = unsafe {
        (
            cstr(read_member!(p, ARAAudioSourceProperties, name)).unwrap_or_default(),
            cstr(read_member!(p, ARAAudioSourceProperties, persistentID)),
            read_member!(p, ARAAudioSourceProperties, sampleCount),
            read_member!(p, ARAAudioSourceProperties, sampleRate),
            read_member!(p, ARAAudioSourceProperties, channelCount),
            read_member!(p, ARAAudioSourceProperties, merits64BitSamples),
        )
    };
    let Some(id) = id.filter(|i| !i.is_empty()) else {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: a source needs a persistent id"),
        );
        return None;
    };
    if frames < 0 || rate <= 0.0 || channels < 1 {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: source of {frames} frames, {rate} Hz, {channels} channels"),
        );
        return None;
    }
    Some(SourceProps {
        name,
        id,
        frames,
        rate,
        channels,
        merits64: merits != kARAFalse,
    })
}

struct ModProps {
    name: String,
    id: String,
}

fn read_modification(p: *const ARAAudioModificationProperties, call: &str) -> Option<ModProps> {
    if p.is_null() {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: null properties"),
        );
        return None;
    }
    // SAFETY: a non-null properties pointer is the host's struct, valid for reads of its size.
    let size = unsafe { read_member!(p, ARAAudioModificationProperties, structSize) };
    if size < kARAAudioModificationPropertiesMinSize {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: modification properties are shorter than their first version"),
        );
        return None;
    }
    // SAFETY: the struct reaches `persistentID` (checked); its strings are valid for the call.
    let (name, id) = unsafe {
        (
            cstr(read_member!(p, ARAAudioModificationProperties, name)).unwrap_or_default(),
            cstr(read_member!(
                p,
                ARAAudioModificationProperties,
                persistentID
            )),
        )
    };
    let Some(id) = id.filter(|i| !i.is_empty()) else {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: a modification needs a persistent id"),
        );
        return None;
    };
    Some(ModProps { name, id })
}

struct RegionProps {
    flags: i32,
    mod_start: f64,
    mod_duration: f64,
    play_start: f64,
    play_duration: f64,
    sequence: usize,
    name: String,
}

fn read_region(p: *const ARAPlaybackRegionProperties, call: &str) -> Option<RegionProps> {
    if p.is_null() {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: null properties"),
        );
        return None;
    }
    // SAFETY: a non-null properties pointer is the host's struct, valid for reads of its size.
    let size = unsafe { read_member!(p, ARAPlaybackRegionProperties, structSize) };
    if size < kARAPlaybackRegionPropertiesMinSize {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: region properties are shorter than their first version"),
        );
        return None;
    }
    // SAFETY: the struct reaches `musicalContextRef` (checked), and each later member is only
    // read when `structSize` reaches it.
    let (flags, ms, md, ps, pd, sequence, name) = unsafe {
        (
            read_member!(p, ARAPlaybackRegionProperties, transformationFlags),
            read_member!(p, ARAPlaybackRegionProperties, startInModificationTime),
            read_member!(p, ARAPlaybackRegionProperties, durationInModificationTime),
            read_member!(p, ARAPlaybackRegionProperties, startInPlaybackTime),
            read_member!(p, ARAPlaybackRegionProperties, durationInPlaybackTime),
            if implements_field!(size, ARAPlaybackRegionProperties, regionSequenceRef) {
                read_member!(p, ARAPlaybackRegionProperties, regionSequenceRef).0 as usize
            } else {
                0
            },
            if implements_field!(size, ARAPlaybackRegionProperties, name) {
                cstr(read_member!(p, ARAPlaybackRegionProperties, name)).unwrap_or_default()
            } else {
                String::new()
            },
        )
    };
    if flags != kARAPlaybackTransformationNoChanges {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: transformation flags {flags} are not in the factory's supported set"),
        );
        return None;
    }
    if !(md >= 0.0 && pd >= 0.0 && ms.is_finite() && ps.is_finite()) || (md - pd).abs() > 1e-9 {
        report(
            kARAAssertInvalidArgument,
            format!(
                "{call}: durations {md} and {pd} must be equal and not negative when time-stretch is off"
            ),
        );
        return None;
    }
    Some(RegionProps {
        flags,
        mod_start: ms,
        mod_duration: md,
        play_start: ps,
        play_duration: pd,
        sequence,
        name,
    })
}

// ----- the entry points -------------------------------------------------------------------------------------

/// Defines a function of the controller table: it finds the document of its first argument and
/// checks the thread (or not), and answers `default` for a reference that is not a document.
macro_rules! doc_fn {
    ($name:ident, $call:literal, $thread:expr, ($($arg:ident: $ty:ty),*), |$d:ident| $body:block) => {
        entry! {
            fn $name(r: ARADocumentControllerRef $(, $arg: $ty)*) {
                let Some($d) = lookup(r, $call, $thread) else { return };
                $body
            }
        }
    };
    ($name:ident, $call:literal, $thread:expr, ($($arg:ident: $ty:ty),*) -> $ret:ty = $default:expr, |$d:ident| $body:block) => {
        entry! {
            fn $name(r: ARADocumentControllerRef $(, $arg: $ty)*) -> $ret {
                let Some($d) = lookup(r, $call, $thread) else { return $default };
                $body
            }
        }
    };
}

doc_fn!(
    destroy_controller,
    "destroyDocumentController",
    true,
    (),
    |d| {
        {
            let st = lock(&d.state);
            if st.editing {
                report(
                    kARAAssertInvalidState,
                    "destroyDocumentController inside an edit cycle",
                );
            }
        }
        d.stop_analyses();
        d.destroyed.store(true, Ordering::SeqCst);
        lock(&DOCS).remove(&d.key.load(Ordering::SeqCst));
    }
);

doc_fn!(get_factory, "getFactory", true, () -> *const ARAFactory = std::ptr::null(), |d| {
    crate::factory::factory_for(d.flavor)
});

doc_fn!(begin_editing, "beginEditing", true, (), |d| {
    let mut st = lock(&d.state);
    if st.editing {
        report(kARAAssertInvalidState, "beginEditing inside an edit cycle");
    }
    st.editing = true;
});

doc_fn!(end_editing, "endEditing", true, (), |d| {
    if d.flavor == Flavor::HangInEndEditing {
        // The variant that never returns: the host must notice and carry on without it.
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    let mut st = lock(&d.state);
    if !st.editing {
        report(kARAAssertInvalidState, "endEditing without beginEditing");
    }
    st.editing = false;
});

doc_fn!(notify_model_updates, "notifyModelUpdates", true, (), |d| {
    {
        let mut st = lock(&d.state);
        if st.editing {
            report(
                kARAAssertInvalidState,
                "notifyModelUpdates inside an edit cycle",
            );
            return;
        }
        st.notifying = true;
    }
    d.apply_commands();
    for note in d.drain_progress() {
        let host = lock(&d.state).sources.get(&note.source).map(|s| s.host);
        if let Some(host) = host {
            d.host.analysis_progress(
                ARAAudioSourceHostRef(host as *mut c_void),
                note.state,
                note.value,
            );
        }
    }
    d.report_changes();
    lock(&d.state).notifying = false;
});

/// The three whole-document archive functions of the first generation: not used by a host that
/// speaks 2.0 final or later, and so a misuse here.
macro_rules! deprecated_archive_fn {
    ($name:ident, $call:literal, $arg:ty) => {
        doc_fn!($name, $call, true, (_a: $arg) -> ARABool = kARAFalse, |_d| {
            report(kARAAssertInvalidState, concat!($call, " is deprecated since API generation 2.0 final"));
            kARAFalse
        });
    };
}
deprecated_archive_fn!(
    begin_restoring_document,
    "beginRestoringDocumentFromArchive",
    ARAArchiveReaderHostRef
);
deprecated_archive_fn!(
    end_restoring_document,
    "endRestoringDocumentFromArchive",
    ARAArchiveReaderHostRef
);
deprecated_archive_fn!(
    store_document,
    "storeDocumentToArchive",
    ARAArchiveWriterHostRef
);

doc_fn!(update_document_properties, "updateDocumentProperties", true, (p: *const ARADocumentProperties), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "updateDocumentProperties") {
        return;
    }
    if p.is_null() {
        report(kARAAssertInvalidArgument, "updateDocumentProperties: null properties");
        return;
    }
    // SAFETY: a non-null properties pointer is the host's struct, valid for reads of its size.
    let size = unsafe { read_member!(p, ARADocumentProperties, structSize) };
    if size < kARADocumentPropertiesMinSize {
        report(kARAAssertInvalidArgument, "updateDocumentProperties: properties shorter than their first version");
        return;
    }
    // SAFETY: the struct reaches `name` (checked); the string is valid for the call.
    st.name = cstr(unsafe { read_member!(p, ARADocumentProperties, name) }).unwrap_or_default();
});

fn read_context_props(p: *const ARAMusicalContextProperties, call: &str) -> Option<(String, i32)> {
    if p.is_null() {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: null properties"),
        );
        return None;
    }
    // SAFETY: a non-null properties pointer is the host's struct, valid for reads of its size.
    let size = unsafe { read_member!(p, ARAMusicalContextProperties, structSize) };
    if size < kARAMusicalContextPropertiesMinSize {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: properties shorter than their first version"),
        );
        return None;
    }
    // SAFETY: each member is read only when `structSize` reaches it; the string is valid for the call.
    unsafe {
        let name = name_at(
            p.cast(),
            implements_field!(size, ARAMusicalContextProperties, name),
            || read_member!(p, ARAMusicalContextProperties, name),
        );
        let order = if implements_field!(size, ARAMusicalContextProperties, orderIndex) {
            read_member!(p, ARAMusicalContextProperties, orderIndex)
        } else {
            0
        };
        Some((name, order))
    }
}

/// Reads the tempo and meter of a musical context from the host, when it offers them.
fn read_context_content(host: &HostSide, c: &mut Context) {
    let hr = ARAMusicalContextHostRef(c.host as *mut c_void);
    c.tempo = host.tempo_entries(hr).unwrap_or_default();
    c.bars = host.bar_signatures(hr).unwrap_or_default();
}

doc_fn!(create_musical_context, "createMusicalContext", true, (h: ARAMusicalContextHostRef, p: *const ARAMusicalContextProperties) -> ARAMusicalContextRef = ARAMusicalContextRef::NULL, |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "createMusicalContext") {
        return ARAMusicalContextRef::NULL;
    }
    let Some((name, order)) = read_context_props(p, "createMusicalContext") else {
        return ARAMusicalContextRef::NULL;
    };
    let mut c = Box::new(Context { host: h.0 as usize, name, order, tempo: Vec::new(), bars: Vec::new() });
    read_context_content(&d.host, &mut c);
    let key = &*c as *const Context as usize;
    st.contexts.insert(key, c);
    ARAMusicalContextRef(key as *mut c_void)
});

doc_fn!(update_musical_context_properties, "updateMusicalContextProperties", true, (c: ARAMusicalContextRef, p: *const ARAMusicalContextProperties), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "updateMusicalContextProperties") {
        return;
    }
    let Some((name, order)) = read_context_props(p, "updateMusicalContextProperties") else { return };
    match st.contexts.get_mut(&(c.0 as usize)) {
        Some(ctx) => {
            ctx.name = name;
            ctx.order = order;
        }
        None => report(kARAAssertInvalidArgument, "updateMusicalContextProperties: not a musical context of the document"),
    }
});

doc_fn!(update_musical_context_content, "updateMusicalContextContent", true, (c: ARAMusicalContextRef, _range: *const ARAContentTimeRange, _flags: ARAContentUpdateFlags), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "updateMusicalContextContent") {
        return;
    }
    match st.contexts.get_mut(&(c.0 as usize)) {
        Some(ctx) => read_context_content(&d.host, ctx),
        None => report(kARAAssertInvalidArgument, "updateMusicalContextContent: not a musical context of the document"),
    }
});

doc_fn!(destroy_musical_context, "destroyMusicalContext", true, (c: ARAMusicalContextRef), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "destroyMusicalContext") {
        return;
    }
    let key = c.0 as usize;
    if st.sequences.values().any(|s| s.context == key) {
        report(kARAAssertInvalidState, "destroyMusicalContext: a region sequence still refers to it");
        return;
    }
    if st.contexts.remove(&key).is_none() {
        report(kARAAssertInvalidArgument, "destroyMusicalContext: not a musical context of the document");
    }
});

doc_fn!(create_audio_source, "createAudioSource", true, (h: ARAAudioSourceHostRef, p: *const ARAAudioSourceProperties) -> ARAAudioSourceRef = ARAAudioSourceRef::NULL, |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "createAudioSource") {
        return ARAAudioSourceRef::NULL;
    }
    let Some(props) = read_source(p, "createAudioSource") else {
        return ARAAudioSourceRef::NULL;
    };
    if st.sources.values().any(|s| s.id == props.id) {
        report(kARAAssertInvalidArgument, format!("createAudioSource: persistent id {} is already in use", props.id));
        return ARAAudioSourceRef::NULL;
    }
    let s = Box::new(Source {
        host: h.0 as usize,
        id: props.id,
        name: props.name,
        frames: props.frames,
        rate: props.rate,
        channels: props.channels,
        merits64: props.merits64,
        access: Arc::new(AtomicBool::new(false)),
        deactivated: false,
        analysis: None,
        analyzed: false,
    });
    let key = &*s as *const Source as usize;
    st.sources.insert(key, s);
    ARAAudioSourceRef(key as *mut c_void)
});

doc_fn!(update_audio_source_properties, "updateAudioSourceProperties", true, (s: ARAAudioSourceRef, p: *const ARAAudioSourceProperties), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "updateAudioSourceProperties") {
        return;
    }
    let Some(props) = read_source(p, "updateAudioSourceProperties") else { return };
    let Some(src) = st.sources.get_mut(&(s.0 as usize)) else {
        report(kARAAssertInvalidArgument, "updateAudioSourceProperties: not an audio source of the document");
        return;
    };
    if src.deactivated {
        report(kARAAssertInvalidState, "updateAudioSourceProperties on a deactivated source");
        return;
    }
    if props.id != src.id {
        report(kARAAssertInvalidArgument, "updateAudioSourceProperties: the persistent id changed");
    }
    let format_changed = props.frames != src.frames || (props.rate - src.rate).abs() > f64::EPSILON || props.channels != src.channels;
    if format_changed && src.access.load(Ordering::SeqCst) {
        report(kARAAssertInvalidState, "the sample count, rate and channel count of a source change only while sample access is off");
    }
    src.name = props.name;
    src.frames = props.frames;
    src.rate = props.rate;
    src.channels = props.channels;
    src.merits64 = props.merits64;
    if format_changed {
        src.analyzed = false;
    }
});

doc_fn!(update_audio_source_content, "updateAudioSourceContent", true, (s: ARAAudioSourceRef, _range: *const ARAContentTimeRange, _flags: ARAContentUpdateFlags), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "updateAudioSourceContent") {
        return;
    }
    match st.sources.get_mut(&(s.0 as usize)) {
        // The samples changed: what was analysed is stale.
        Some(src) => src.analyzed = false,
        None => report(kARAAssertInvalidArgument, "updateAudioSourceContent: not an audio source of the document"),
    }
});

doc_fn!(enable_samples_access, "enableAudioSourceSamplesAccess", true, (s: ARAAudioSourceRef, enable: ARABool), |d| {
    let key = s.0 as usize;
    {
        let st = lock(&d.state);
        if st.editing {
            report(kARAAssertInvalidState, "enableAudioSourceSamplesAccess inside an edit cycle");
        }
        match st.sources.get(&key) {
            None => {
                report(kARAAssertInvalidArgument, "enableAudioSourceSamplesAccess: not an audio source of the document");
                return;
            }
            Some(src) if src.deactivated => {
                report(kARAAssertInvalidState, "enableAudioSourceSamplesAccess on a deactivated source");
                return;
            }
            Some(_) => {}
        }
    }
    d.set_access(key, enable != kARAFalse);
});

doc_fn!(deactivate_audio_source, "deactivateAudioSourceForUndoHistory", true, (s: ARAAudioSourceRef, deactivate: ARABool), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "deactivateAudioSourceForUndoHistory") {
        return;
    }
    let key = s.0 as usize;
    if !st.sources.contains_key(&key) {
        report(kARAAssertInvalidArgument, "deactivateAudioSourceForUndoHistory: not an audio source of the document");
        return;
    }
    let deactivate = deactivate != kARAFalse;
    if deactivate && st.modifications.values().any(|m| m.source == key && !m.deactivated) {
        report(kARAAssertInvalidState, "a source is deactivated after its modifications");
        return;
    }
    if deactivate && st.sources.get(&key).is_some_and(|s| s.access.load(Ordering::SeqCst)) {
        report(kARAAssertInvalidState, "a source is deactivated with its sample access still on");
        return;
    }
    if let Some(src) = st.sources.get_mut(&key) {
        src.deactivated = deactivate;
    }
});

doc_fn!(destroy_audio_source, "destroyAudioSource", true, (s: ARAAudioSourceRef), |d| {
    let key = s.0 as usize;
    {
        let st = lock(&d.state);
        if !d.need_editing(&st, "destroyAudioSource") {
            return;
        }
        if st.modifications.values().any(|m| m.source == key) {
            report(kARAAssertInvalidState, "destroyAudioSource: a modification of the source is still alive");
            return;
        }
        if !st.sources.contains_key(&key) {
            report(kARAAssertInvalidArgument, "destroyAudioSource: not an audio source of the document");
            return;
        }
    }
    // A source destroyed with its access on stops being read first.
    d.set_access(key, false);
    lock(&d.state).sources.remove(&key);
});

doc_fn!(create_audio_modification, "createAudioModification", true, (s: ARAAudioSourceRef, h: ARAAudioModificationHostRef, p: *const ARAAudioModificationProperties) -> ARAAudioModificationRef = ARAAudioModificationRef::NULL, |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "createAudioModification") {
        return ARAAudioModificationRef::NULL;
    }
    let Some(props) = read_modification(p, "createAudioModification") else {
        return ARAAudioModificationRef::NULL;
    };
    let skey = s.0 as usize;
    match st.sources.get(&skey) {
        None => {
            report(kARAAssertInvalidArgument, "createAudioModification: not an audio source of the document");
            return ARAAudioModificationRef::NULL;
        }
        Some(src) if src.deactivated => {
            report(kARAAssertInvalidState, "createAudioModification on a deactivated source");
            return ARAAudioModificationRef::NULL;
        }
        Some(_) => {}
    }
    if st.modifications.values().any(|m| m.id == props.id) {
        report(kARAAssertInvalidArgument, format!("createAudioModification: persistent id {} is already in use", props.id));
        return ARAAudioModificationRef::NULL;
    }
    let m = Box::new(Modification { host: h.0 as usize, source: skey, id: props.id, name: props.name, edits: Vec::new(), deactivated: false });
    let key = &*m as *const Modification as usize;
    st.modifications.insert(key, m);
    ARAAudioModificationRef(key as *mut c_void)
});

doc_fn!(clone_audio_modification, "cloneAudioModification", true, (m: ARAAudioModificationRef, h: ARAAudioModificationHostRef, p: *const ARAAudioModificationProperties) -> ARAAudioModificationRef = ARAAudioModificationRef::NULL, |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "cloneAudioModification") {
        return ARAAudioModificationRef::NULL;
    }
    let Some(props) = read_modification(p, "cloneAudioModification") else {
        return ARAAudioModificationRef::NULL;
    };
    let Some(from) = st.modifications.get(&(m.0 as usize)) else {
        report(kARAAssertInvalidArgument, "cloneAudioModification: not an audio modification of the document");
        return ARAAudioModificationRef::NULL;
    };
    if from.deactivated {
        report(kARAAssertInvalidState, "cloneAudioModification of a deactivated modification");
        return ARAAudioModificationRef::NULL;
    }
    if st.modifications.values().any(|x| x.id == props.id) {
        report(kARAAssertInvalidArgument, format!("cloneAudioModification: persistent id {} is already in use", props.id));
        return ARAAudioModificationRef::NULL;
    }
    let (source, edits) = (from.source, from.edits.clone());
    let c = Box::new(Modification { host: h.0 as usize, source, id: props.id, name: props.name, edits, deactivated: false });
    let key = &*c as *const Modification as usize;
    st.modifications.insert(key, c);
    ARAAudioModificationRef(key as *mut c_void)
});

doc_fn!(update_audio_modification_properties, "updateAudioModificationProperties", true, (m: ARAAudioModificationRef, p: *const ARAAudioModificationProperties), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "updateAudioModificationProperties") {
        return;
    }
    let Some(props) = read_modification(p, "updateAudioModificationProperties") else { return };
    match st.modifications.get_mut(&(m.0 as usize)) {
        None => report(kARAAssertInvalidArgument, "updateAudioModificationProperties: not an audio modification of the document"),
        Some(x) if x.deactivated => report(kARAAssertInvalidState, "updateAudioModificationProperties on a deactivated modification"),
        Some(x) => {
            if props.id != x.id {
                report(kARAAssertInvalidArgument, "updateAudioModificationProperties: the persistent id changed");
            }
            x.name = props.name;
        }
    }
});

doc_fn!(deactivate_audio_modification, "deactivateAudioModificationForUndoHistory", true, (m: ARAAudioModificationRef, deactivate: ARABool), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "deactivateAudioModificationForUndoHistory") {
        return;
    }
    let key = m.0 as usize;
    let deactivate = deactivate != kARAFalse;
    let Some(source) = st.modifications.get(&key).map(|x| x.source) else {
        report(kARAAssertInvalidArgument, "deactivateAudioModificationForUndoHistory: not an audio modification of the document");
        return;
    };
    if !deactivate && st.sources.get(&source).is_some_and(|s| s.deactivated) {
        report(kARAAssertInvalidState, "a modification is reactivated after its source");
        return;
    }
    if deactivate && st.regions.values().any(|r| r.modification == key) {
        report(kARAAssertInvalidState, "a modification is deactivated while a region of it is alive");
        return;
    }
    if let Some(x) = st.modifications.get_mut(&key) {
        x.deactivated = deactivate;
    }
});

doc_fn!(destroy_audio_modification, "destroyAudioModification", true, (m: ARAAudioModificationRef), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "destroyAudioModification") {
        return;
    }
    let key = m.0 as usize;
    if st.regions.values().any(|r| r.modification == key) {
        report(kARAAssertInvalidState, "destroyAudioModification: a region of it is still alive");
        return;
    }
    if st.modifications.remove(&key).is_none() {
        report(kARAAssertInvalidArgument, "destroyAudioModification: not an audio modification of the document");
    }
});

/// Checks the sequence a region names, when it names one.
fn region_sequence_ok(st: &State, sequence: usize, call: &str) -> bool {
    if sequence != 0 && !st.sequences.contains_key(&sequence) {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: the region's sequence is not of the document"),
        );
        return false;
    }
    true
}

doc_fn!(create_playback_region, "createPlaybackRegion", true, (m: ARAAudioModificationRef, h: ARAPlaybackRegionHostRef, p: *const ARAPlaybackRegionProperties) -> ARAPlaybackRegionRef = ARAPlaybackRegionRef::NULL, |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "createPlaybackRegion") {
        return ARAPlaybackRegionRef::NULL;
    }
    let Some(props) = read_region(p, "createPlaybackRegion") else {
        return ARAPlaybackRegionRef::NULL;
    };
    let mkey = m.0 as usize;
    match st.modifications.get(&mkey) {
        None => {
            report(kARAAssertInvalidArgument, "createPlaybackRegion: not an audio modification of the document");
            return ARAPlaybackRegionRef::NULL;
        }
        Some(x) if x.deactivated => {
            report(kARAAssertInvalidState, "createPlaybackRegion on a deactivated modification");
            return ARAPlaybackRegionRef::NULL;
        }
        Some(_) => {}
    }
    if !region_sequence_ok(&st, props.sequence, "createPlaybackRegion") {
        return ARAPlaybackRegionRef::NULL;
    }
    let r = Box::new(Region {
        host: h.0 as usize,
        modification: mkey,
        sequence: props.sequence,
        name: props.name,
        flags: props.flags,
        mod_start: props.mod_start,
        mod_duration: props.mod_duration,
        play_start: props.play_start,
        play_duration: props.play_duration,
    });
    let key = &*r as *const Region as usize;
    st.regions.insert(key, r);
    ARAPlaybackRegionRef(key as *mut c_void)
});

doc_fn!(update_playback_region_properties, "updatePlaybackRegionProperties", true, (r: ARAPlaybackRegionRef, p: *const ARAPlaybackRegionProperties), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "updatePlaybackRegionProperties") {
        return;
    }
    let Some(props) = read_region(p, "updatePlaybackRegionProperties") else { return };
    if !region_sequence_ok(&st, props.sequence, "updatePlaybackRegionProperties") {
        return;
    }
    match st.regions.get_mut(&(r.0 as usize)) {
        None => report(kARAAssertInvalidArgument, "updatePlaybackRegionProperties: not a playback region of the document"),
        Some(x) => {
            x.sequence = props.sequence;
            x.name = props.name;
            x.flags = props.flags;
            x.mod_start = props.mod_start;
            x.mod_duration = props.mod_duration;
            x.play_start = props.play_start;
            x.play_duration = props.play_duration;
        }
    }
});

doc_fn!(destroy_playback_region, "destroyPlaybackRegion", true, (r: ARAPlaybackRegionRef), |d| {
    let key = r.0 as usize;
    {
        let mut st = lock(&d.state);
        if !d.need_editing(&st, "destroyPlaybackRegion") {
            return;
        }
        if st.regions.remove(&key).is_none() {
            report(kARAAssertInvalidArgument, "destroyPlaybackRegion: not a playback region of the document");
            return;
        }
        st.selection.regions.retain(|k| *k != key);
    }
    // Renderers that still hold it let go of it: the host need not remove it first.
    for i in d.live_instances() {
        i.forget_region(key);
    }
});

// ----- content of the plug-in's model ------------------------------------------------------------------------

/// The content types the test plug-in analyses.
pub(crate) const ANALYZEABLE: [ARAContentType; 1] = [kARAContentTypeNotes];

doc_fn!(is_source_content_available, "isAudioSourceContentAvailable", true, (s: ARAAudioSourceRef, t: ARAContentType) -> ARABool = kARAFalse, |d| {
    let st = lock(&d.state);
    let available = st.sources.get(&(s.0 as usize)).is_some_and(|x| x.analyzed && ANALYZEABLE.contains(&t));
    if available { kARATrue } else { kARAFalse }
});

doc_fn!(is_source_analysis_incomplete, "isAudioSourceContentAnalysisIncomplete", true, (s: ARAAudioSourceRef, t: ARAContentType) -> ARABool = kARAFalse, |d| {
    let st = lock(&d.state);
    let incomplete = st.sources.get(&(s.0 as usize)).is_some_and(|x| !x.analyzed && x.access.load(Ordering::SeqCst) && ANALYZEABLE.contains(&t));
    if incomplete { kARATrue } else { kARAFalse }
});

doc_fn!(request_source_analysis, "requestAudioSourceContentAnalysis", true, (s: ARAAudioSourceRef, count: ARASize, types: *const ARAContentType), |d| {
    if count > 0 && types.is_null() {
        report(kARAAssertInvalidArgument, "requestAudioSourceContentAnalysis: null type list");
        return;
    }
    let key = s.0 as usize;
    let access = match lock(&d.state).sources.get(&key) {
        None => {
            report(kARAAssertInvalidArgument, "requestAudioSourceContentAnalysis: not an audio source of the document");
            return;
        }
        Some(x) => x.access.load(Ordering::SeqCst),
    };
    // The analysis runs while the plug-in may read the source: with access on, ask again.
    if access {
        d.set_access(key, true);
    }
});

doc_fn!(source_content_grade, "getAudioSourceContentGrade", true, (s: ARAAudioSourceRef, _t: ARAContentType) -> ARAContentGrade = kARAContentGradeInitial, |d| {
    if lock(&d.state).sources.get(&(s.0 as usize)).is_some_and(|x| x.analyzed) {
        kARAContentGradeDetected
    } else {
        kARAContentGradeInitial
    }
});

doc_fn!(create_source_reader, "createAudioSourceContentReader", true, (s: ARAAudioSourceRef, t: ARAContentType, _range: *const ARAContentTimeRange) -> ARAContentReaderRef = ARAContentReaderRef::NULL, |d| {
    let mut st = lock(&d.state);
    let available = st.sources.get(&(s.0 as usize)).is_some_and(|x| x.analyzed && ANALYZEABLE.contains(&t));
    if !available {
        return ARAContentReaderRef::NULL;
    }
    let reader = Box::new(Reader);
    let key = &*reader as *const Reader as usize;
    st.readers.insert(key, reader);
    ARAContentReaderRef(key as *mut c_void)
});

doc_fn!(is_modification_content_available, "isAudioModificationContentAvailable", true, (_m: ARAAudioModificationRef, _t: ARAContentType) -> ARABool = kARAFalse, |_d| { kARAFalse });
doc_fn!(modification_content_grade, "getAudioModificationContentGrade", true, (_m: ARAAudioModificationRef, _t: ARAContentType) -> ARAContentGrade = kARAContentGradeInitial, |_d| { kARAContentGradeInitial });
doc_fn!(create_modification_reader, "createAudioModificationContentReader", true, (_m: ARAAudioModificationRef, _t: ARAContentType, _range: *const ARAContentTimeRange) -> ARAContentReaderRef = ARAContentReaderRef::NULL, |_d| { ARAContentReaderRef::NULL });
doc_fn!(is_region_content_available, "isPlaybackRegionContentAvailable", true, (_region: ARAPlaybackRegionRef, _t: ARAContentType) -> ARABool = kARAFalse, |_d| { kARAFalse });
doc_fn!(region_content_grade, "getPlaybackRegionContentGrade", true, (_region: ARAPlaybackRegionRef, _t: ARAContentType) -> ARAContentGrade = kARAContentGradeInitial, |_d| { kARAContentGradeInitial });
doc_fn!(create_region_reader, "createPlaybackRegionContentReader", true, (_region: ARAPlaybackRegionRef, _t: ARAContentType, _range: *const ARAContentTimeRange) -> ARAContentReaderRef = ARAContentReaderRef::NULL, |_d| { ARAContentReaderRef::NULL });

doc_fn!(reader_event_count, "getContentReaderEventCount", true, (r: ARAContentReaderRef) -> ARAInt32 = 0, |d| {
    if !lock(&d.state).readers.contains_key(&(r.0 as usize)) {
        report(kARAAssertInvalidArgument, "getContentReaderEventCount: not a content reader of the document");
    }
    0
});

doc_fn!(reader_event_data, "getContentReaderDataForEvent", true, (r: ARAContentReaderRef, index: ARAInt32) -> *const c_void = std::ptr::null(), |d| {
    if !lock(&d.state).readers.contains_key(&(r.0 as usize)) {
        report(kARAAssertInvalidArgument, "getContentReaderDataForEvent: not a content reader of the document");
    } else {
        // The analysis of the test plug-in finds no notes: there is no event to give.
        report(kARAAssertInvalidArgument, format!("getContentReaderDataForEvent: event {index} of a reader with none"));
    }
    std::ptr::null()
});

doc_fn!(destroy_reader, "destroyContentReader", true, (r: ARAContentReaderRef), |d| {
    if lock(&d.state).readers.remove(&(r.0 as usize)).is_none() {
        report(kARAAssertInvalidArgument, "destroyContentReader: not a content reader of the document");
    }
});

// ----- region sequences, head and tail ------------------------------------------------------------------------

fn read_sequence(
    p: *const ARARegionSequenceProperties,
    call: &str,
) -> Option<(String, i32, usize)> {
    if p.is_null() {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: null properties"),
        );
        return None;
    }
    // SAFETY: a non-null properties pointer is the host's struct, valid for reads of its size.
    let size = unsafe { read_member!(p, ARARegionSequenceProperties, structSize) };
    if size < kARARegionSequencePropertiesMinSize {
        report(
            kARAAssertInvalidArgument,
            format!("{call}: properties shorter than their first version"),
        );
        return None;
    }
    // SAFETY: the struct reaches `musicalContextRef` (checked); the string is valid for the call.
    unsafe {
        Some((
            cstr(read_member!(p, ARARegionSequenceProperties, name)).unwrap_or_default(),
            read_member!(p, ARARegionSequenceProperties, orderIndex),
            read_member!(p, ARARegionSequenceProperties, musicalContextRef).0 as usize,
        ))
    }
}

doc_fn!(create_region_sequence, "createRegionSequence", true, (h: ARARegionSequenceHostRef, p: *const ARARegionSequenceProperties) -> ARARegionSequenceRef = ARARegionSequenceRef::NULL, |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "createRegionSequence") {
        return ARARegionSequenceRef::NULL;
    }
    let Some((name, order, context)) = read_sequence(p, "createRegionSequence") else {
        return ARARegionSequenceRef::NULL;
    };
    if !st.contexts.contains_key(&context) {
        report(kARAAssertInvalidArgument, "createRegionSequence: the musical context is not of the document");
        return ARARegionSequenceRef::NULL;
    }
    let _ = h;
    let s = Box::new(Sequence { name, order, context });
    let key = &*s as *const Sequence as usize;
    st.sequences.insert(key, s);
    ARARegionSequenceRef(key as *mut c_void)
});

doc_fn!(update_region_sequence_properties, "updateRegionSequenceProperties", true, (s: ARARegionSequenceRef, p: *const ARARegionSequenceProperties), |d| {
    let mut st = lock(&d.state);
    if !d.need_editing(&st, "updateRegionSequenceProperties") {
        return;
    }
    let Some((name, order, context)) = read_sequence(p, "updateRegionSequenceProperties") else { return };
    if !st.contexts.contains_key(&context) {
        report(kARAAssertInvalidArgument, "updateRegionSequenceProperties: the musical context is not of the document");
        return;
    }
    match st.sequences.get_mut(&(s.0 as usize)) {
        Some(x) => {
            x.name = name;
            x.order = order;
            x.context = context;
        }
        None => report(kARAAssertInvalidArgument, "updateRegionSequenceProperties: not a region sequence of the document"),
    }
});

doc_fn!(destroy_region_sequence, "destroyRegionSequence", true, (s: ARARegionSequenceRef), |d| {
    let key = s.0 as usize;
    {
        let mut st = lock(&d.state);
        if !d.need_editing(&st, "destroyRegionSequence") {
            return;
        }
        if st.regions.values().any(|r| r.sequence == key) {
            report(kARAAssertInvalidState, "destroyRegionSequence: a region of it is still alive");
            return;
        }
        if st.sequences.remove(&key).is_none() {
            report(kARAAssertInvalidArgument, "destroyRegionSequence: not a region sequence of the document");
            return;
        }
        st.selection.sequences.retain(|k| *k != key);
    }
    for i in d.live_instances() {
        i.forget_sequence(key);
    }
});

// The head and tail time of a region: none. Allowed from the model thread and from render
// threads, so the thread is not checked.
doc_fn!(head_and_tail_time, "getPlaybackRegionHeadAndTailTime", false, (r: ARAPlaybackRegionRef, head: *mut ARATimeDuration, tail: *mut ARATimeDuration), |d| {
    if head.is_null() || tail.is_null() {
        report(kARAAssertInvalidArgument, "getPlaybackRegionHeadAndTailTime: null out pointer");
        return;
    }
    if !lock(&d.state).regions.contains_key(&(r.0 as usize)) {
        report(kARAAssertInvalidArgument, "getPlaybackRegionHeadAndTailTime: not a playback region of the document");
    }
    // SAFETY: non-null out pointers of the host, valid for one write each, possibly unaligned.
    unsafe {
        std::ptr::write_unaligned(head, 0.0);
        std::ptr::write_unaligned(tail, 0.0);
    }
});

// ----- archives ----------------------------------------------------------------------------------------------------

/// The ids a restore accepts for a flavor: its own archive id and the older ones it can read.
fn accepted_archive_ids(flavor: Flavor) -> &'static [&'static str] {
    match flavor {
        Flavor::Legacy => &[ARCHIVE_ID_V1],
        _ => &[ARCHIVE_ID_V2, ARCHIVE_ID_V1],
    }
}

/// Reads the id lists of a restore filter into `(archive id, current id)` pairs.
/// Pairs of `(archive id, current id)`.
type IdPairs = Vec<(String, String)>;

fn read_restore_filter(p: *const ARARestoreObjectsFilter) -> Option<(IdPairs, IdPairs)> {
    // SAFETY: a non-null filter is the host's struct, valid for reads of its size.
    let size = unsafe { read_member!(p, ARARestoreObjectsFilter, structSize) };
    if size < kARARestoreObjectsFilterMinSize {
        report(
            kARAAssertInvalidArgument,
            "restoreObjectsFromArchive: filter shorter than its first version",
        );
        return None;
    }
    /// Pairs of two id arrays of `n` entries.
    fn pairs(
        n: usize,
        archive: *const ARAPersistentID,
        current: *const ARAPersistentID,
    ) -> Vec<(String, String)> {
        (0..n)
            .filter_map(|i| {
                // SAFETY: the host's arrays hold `n` valid persistent ids for the call.
                let (a, c) = unsafe {
                    (
                        std::ptr::read_unaligned(archive.add(i)),
                        std::ptr::read_unaligned(current.add(i)),
                    )
                };
                Some((cstr(a)?, cstr(c)?))
            })
            .collect()
    }
    // SAFETY: the struct reaches its last member (checked); the arrays are valid for the call.
    unsafe {
        let sources = pairs(
            read_member!(p, ARARestoreObjectsFilter, audioSourceIDsCount),
            read_member!(p, ARARestoreObjectsFilter, audioSourceArchiveIDs),
            read_member!(p, ARARestoreObjectsFilter, audioSourceCurrentIDs),
        );
        let mods = pairs(
            read_member!(p, ARARestoreObjectsFilter, audioModificationIDsCount),
            read_member!(p, ARARestoreObjectsFilter, audioModificationArchiveIDs),
            read_member!(p, ARARestoreObjectsFilter, audioModificationCurrentIDs),
        );
        Some((sources, mods))
    }
}

doc_fn!(restore_objects, "restoreObjectsFromArchive", true, (reader: ARAArchiveReaderHostRef, filter: *const ARARestoreObjectsFilter) -> ARABool = kARAFalse, |d| {
    if d.flavor == Flavor::CrashInRestore {
        // The variant that dies while restoring: the host must survive its process going.
        std::process::abort();
    }
    {
        let mut st = lock(&d.state);
        if !st.editing {
            report(kARAAssertInvalidState, "restoreObjectsFromArchive outside an edit cycle");
            return kARAFalse;
        }
        st.restoring = true;
    }
    let ok = restore_inner(&d, reader, filter);
    lock(&d.state).restoring = false;
    if ok { kARATrue } else { kARAFalse }
});

fn restore_inner(
    d: &Doc,
    reader: ARAArchiveReaderHostRef,
    filter: *const ARARestoreObjectsFilter,
) -> bool {
    d.host.progress(true, 0.0);
    if let Some(id) = d.host.archive_id_of(reader)
        && !accepted_archive_ids(d.flavor).contains(&id.as_str())
    {
        report(
            kARAAssertInvalidArgument,
            format!("restoreObjectsFromArchive: archive id {id} is not one this plug-in reads"),
        );
        return false;
    }
    let Some(bytes) = d.host.read_archive(reader) else {
        return false;
    };
    let Ok((archive, _version)) = archive::decode(&bytes) else {
        // A damaged archive fails the restore and leaves the document as it was.
        return false;
    };
    let (source_map, mod_map) = if filter.is_null() {
        (Vec::new(), Vec::new())
    } else {
        match read_restore_filter(filter) {
            Some(x) => x,
            None => return false,
        }
    };
    let mut st = lock(&d.state);
    let total = archive.modifications.len().max(1);
    for (n, am) in archive.modifications.iter().enumerate() {
        let target = if filter.is_null() {
            am.id.as_str()
        } else {
            match mod_map.iter().find(|(a, _)| *a == am.id) {
                Some((_, c)) => c.as_str(),
                None => continue,
            }
        };
        let _ = &source_map;
        if let Some(m) = st.modifications.values_mut().find(|m| m.id == target) {
            m.edits.clone_from(&am.edits);
        }
        #[allow(clippy::cast_precision_loss)]
        d.host.progress(true, (n + 1) as f32 / total as f32);
    }
    drop(st);
    d.host.progress(true, 1.0);
    true
}

/// Reads the refs of a store filter, or `None` for a null one (everything).
fn read_store_filter(p: *const ARAStoreObjectsFilter) -> Option<(Vec<usize>, Vec<usize>)> {
    if p.is_null() {
        return None;
    }
    // SAFETY: a non-null filter is the host's struct, valid for reads of its size.
    let size = unsafe { read_member!(p, ARAStoreObjectsFilter, structSize) };
    if size < kARAStoreObjectsFilterMinSize {
        report(
            kARAAssertInvalidArgument,
            "storeObjectsToArchive: filter shorter than its first version",
        );
        return Some((Vec::new(), Vec::new()));
    }
    // SAFETY: the struct reaches its last member (checked); the arrays are valid for the call.
    unsafe {
        let (ns, ps, nm, pm) = (
            read_member!(p, ARAStoreObjectsFilter, audioSourceRefsCount),
            read_member!(p, ARAStoreObjectsFilter, audioSourceRefs),
            read_member!(p, ARAStoreObjectsFilter, audioModificationRefsCount),
            read_member!(p, ARAStoreObjectsFilter, audioModificationRefs),
        );
        Some((
            (0..ns)
                .map(|i| std::ptr::read_unaligned(ps.add(i)).0 as usize)
                .collect(),
            (0..nm)
                .map(|i| std::ptr::read_unaligned(pm.add(i)).0 as usize)
                .collect(),
        ))
    }
}

doc_fn!(store_objects, "storeObjectsToArchive", true, (writer: ARAArchiveWriterHostRef, filter: *const ARAStoreObjectsFilter) -> ARABool = kARAFalse, |d| {
    let archive = {
        let st = lock(&d.state);
        if st.editing {
            report(kARAAssertInvalidState, "storeObjectsToArchive inside an edit cycle");
            return kARAFalse;
        }
        let selection = read_store_filter(filter);
        let mut archive = Archive::default();
        for (k, s) in &st.sources {
            if s.deactivated {
                continue;
            }
            if selection.as_ref().is_none_or(|(sources, _)| sources.contains(k)) {
                archive.sources.push(s.id.clone());
            }
        }
        for (k, m) in &st.modifications {
            if m.deactivated {
                continue;
            }
            if selection.as_ref().is_none_or(|(_, mods)| mods.contains(k)) {
                let source = st.sources.get(&m.source).map(|s| s.id.clone()).unwrap_or_default();
                archive.modifications.push(ArchivedModification { id: m.id.clone(), source, edits: m.edits.clone() });
            }
        }
        if let Some((sources, mods)) = &selection {
            for k in sources {
                if !st.sources.contains_key(k) {
                    report(kARAAssertInvalidArgument, "storeObjectsToArchive: a listed source is not of the document");
                }
            }
            for k in mods {
                if !st.modifications.contains_key(k) {
                    report(kARAAssertInvalidArgument, "storeObjectsToArchive: a listed modification is not of the document");
                }
            }
        }
        archive
    };
    d.host.progress(false, 0.0);
    let bytes = archive::encode(&archive, d.flavor.archive_version());
    let ok = d.host.write_archive(writer, &bytes);
    d.host.progress(false, 1.0);
    if ok { kARATrue } else { kARAFalse }
});

// ----- processing algorithms, licence, chunks, preservation ---------------------------------------------------------

/// The one algorithm's properties: pointers to string literals, shared and never written.
struct SyncAlgorithm(ARAProcessingAlgorithmProperties);
// SAFETY: the struct holds pointers to immutable string literals.
unsafe impl Sync for SyncAlgorithm {}

static ALGORITHM: SyncAlgorithm = SyncAlgorithm(ARAProcessingAlgorithmProperties {
    structSize: implemented_struct_size!(ARAProcessingAlgorithmProperties, name),
    persistentID: c"atomik.test.ara.algorithm.0".as_ptr(),
    name: c"Whole file".as_ptr(),
});

doc_fn!(algorithms_count, "getProcessingAlgorithmsCount", true, () -> ARAInt32 = 0, |_d| { 1 });

doc_fn!(algorithm_properties, "getProcessingAlgorithmProperties", true, (index: ARAInt32) -> *const ARAProcessingAlgorithmProperties = std::ptr::null(), |_d| {
    if index == 0 {
        std::ptr::addr_of!(ALGORITHM.0)
    } else {
        report(kARAAssertInvalidArgument, format!("getProcessingAlgorithmProperties: index {index} of 1"));
        std::ptr::null()
    }
});

doc_fn!(algorithm_for_source, "getProcessingAlgorithmForAudioSource", true, (_s: ARAAudioSourceRef) -> ARAInt32 = 0, |_d| { 0 });

doc_fn!(request_algorithm, "requestProcessingAlgorithmForAudioSource", true, (_s: ARAAudioSourceRef, index: ARAInt32), |_d| {
    if index != 0 {
        report(kARAAssertInvalidArgument, format!("requestProcessingAlgorithmForAudioSource: index {index} of 1"));
    }
});

doc_fn!(is_licensed, "isLicensedForCapabilities", true, (_dialog: ARABool, _n: ARASize, _types: *const ARAContentType, _flags: ARAPlaybackTransformationFlags) -> ARABool = kARAFalse, |_d| { kARATrue });

doc_fn!(store_audio_file_chunk, "storeAudioSourceToAudioFileChunk", true, (_w: ARAArchiveWriterHostRef, _s: ARAAudioSourceRef, _id: *mut ARAPersistentID, _open: *mut ARABool) -> ARABool = kARAFalse, |_d| {
    report(kARAAssertInvalidState, "storeAudioSourceToAudioFileChunk: the factory does not support storing audio file chunks");
    kARAFalse
});

doc_fn!(preserves_signal, "isAudioModificationPreservingAudioSourceSignal", true, (m: ARAAudioModificationRef) -> ARABool = kARAFalse, |d| {
    let key = m.0 as usize;
    if !lock(&d.state).modifications.contains_key(&key) {
        report(kARAAssertInvalidArgument, "isAudioModificationPreservingAudioSourceSignal: not an audio modification of the document");
        return kARAFalse;
    }
    if d.preserves(key) { kARATrue } else { kARAFalse }
});

// ----- the table --------------------------------------------------------------------------------------------------------

/// The function table. With `short` the table ends where the first version of the interface does:
/// every member after `destroyContentReader` is absent and `structSize` says so.
pub(crate) const fn table(short: bool) -> ARADocumentControllerInterface {
    macro_rules! later {
        ($f:expr) => {
            if short { None } else { Some($f) }
        };
    }
    ARADocumentControllerInterface {
        structSize: if short {
            kARADocumentControllerInterfaceMinSize
        } else {
            implemented_struct_size!(
                ARADocumentControllerInterface,
                isAudioModificationPreservingAudioSourceSignal
            )
        },
        destroyDocumentController: Some(destroy_controller),
        getFactory: Some(get_factory),
        beginEditing: Some(begin_editing),
        endEditing: Some(end_editing),
        notifyModelUpdates: Some(notify_model_updates),
        beginRestoringDocumentFromArchive: Some(begin_restoring_document),
        endRestoringDocumentFromArchive: Some(end_restoring_document),
        storeDocumentToArchive: Some(store_document),
        updateDocumentProperties: Some(update_document_properties),
        createMusicalContext: Some(create_musical_context),
        updateMusicalContextProperties: Some(update_musical_context_properties),
        updateMusicalContextContent: Some(update_musical_context_content),
        destroyMusicalContext: Some(destroy_musical_context),
        createAudioSource: Some(create_audio_source),
        updateAudioSourceProperties: Some(update_audio_source_properties),
        updateAudioSourceContent: Some(update_audio_source_content),
        enableAudioSourceSamplesAccess: Some(enable_samples_access),
        deactivateAudioSourceForUndoHistory: Some(deactivate_audio_source),
        destroyAudioSource: Some(destroy_audio_source),
        createAudioModification: Some(create_audio_modification),
        cloneAudioModification: Some(clone_audio_modification),
        updateAudioModificationProperties: Some(update_audio_modification_properties),
        deactivateAudioModificationForUndoHistory: Some(deactivate_audio_modification),
        destroyAudioModification: Some(destroy_audio_modification),
        createPlaybackRegion: Some(create_playback_region),
        updatePlaybackRegionProperties: Some(update_playback_region_properties),
        destroyPlaybackRegion: Some(destroy_playback_region),
        isAudioSourceContentAvailable: Some(is_source_content_available),
        isAudioSourceContentAnalysisIncomplete: Some(is_source_analysis_incomplete),
        requestAudioSourceContentAnalysis: Some(request_source_analysis),
        getAudioSourceContentGrade: Some(source_content_grade),
        createAudioSourceContentReader: Some(create_source_reader),
        isAudioModificationContentAvailable: Some(is_modification_content_available),
        getAudioModificationContentGrade: Some(modification_content_grade),
        createAudioModificationContentReader: Some(create_modification_reader),
        isPlaybackRegionContentAvailable: Some(is_region_content_available),
        getPlaybackRegionContentGrade: Some(region_content_grade),
        createPlaybackRegionContentReader: Some(create_region_reader),
        getContentReaderEventCount: Some(reader_event_count),
        getContentReaderDataForEvent: Some(reader_event_data),
        destroyContentReader: Some(destroy_reader),
        createRegionSequence: later!(create_region_sequence),
        updateRegionSequenceProperties: later!(update_region_sequence_properties),
        destroyRegionSequence: later!(destroy_region_sequence),
        getPlaybackRegionHeadAndTailTime: later!(head_and_tail_time),
        restoreObjectsFromArchive: later!(restore_objects),
        storeObjectsToArchive: later!(store_objects),
        getProcessingAlgorithmsCount: later!(algorithms_count),
        getProcessingAlgorithmProperties: later!(algorithm_properties),
        getProcessingAlgorithmForAudioSource: later!(algorithm_for_source),
        requestProcessingAlgorithmForAudioSource: later!(request_algorithm),
        isLicensedForCapabilities: later!(is_licensed),
        storeAudioSourceToAudioFileChunk: later!(store_audio_file_chunk),
        isAudioModificationPreservingAudioSourceSignal: later!(preserves_signal),
    }
}

/// The full table.
pub(crate) static FULL_TABLE: ARADocumentControllerInterface = table(false);
/// The short table of the variant whose interface ends early.
pub(crate) static SHORT_TABLE: ARADocumentControllerInterface = table(true);

/// Creates a document controller for a host: the factory's `createDocumentControllerWithDocument`.
pub(crate) fn create(
    flavor: Flavor,
    host: *const ARADocumentControllerHostInstance,
    properties: *const ARADocumentProperties,
    generation: i32,
) -> *const ARADocumentControllerInstance {
    let Some(side) = HostSide::from_instance(host) else {
        return std::ptr::null();
    };
    let name = if properties.is_null() {
        report(
            kARAAssertInvalidArgument,
            "createDocumentController: null document properties",
        );
        String::new()
    } else {
        // SAFETY: a non-null properties pointer is the host's struct, valid for reads of its size.
        let size = unsafe { read_member!(properties, ARADocumentProperties, structSize) };
        if size < kARADocumentPropertiesMinSize {
            report(
                kARAAssertInvalidArgument,
                "createDocumentController: properties shorter than their first version",
            );
            String::new()
        } else {
            // SAFETY: the struct reaches `name` (checked); the string is valid for the call.
            cstr(unsafe { read_member!(properties, ARADocumentProperties, name) })
                .unwrap_or_default()
        }
    };
    let doc = Arc::new(Doc::new(flavor, side, generation, name));
    let key = Arc::as_ptr(&doc) as usize;
    doc.key.store(key, Ordering::SeqCst);
    let table: *const ARADocumentControllerInterface = if flavor == Flavor::ShortTable {
        &SHORT_TABLE
    } else {
        &FULL_TABLE
    };
    let block = Box::new(ARADocumentControllerInstance {
        structSize: implemented_struct_size!(
            ARADocumentControllerInstance,
            documentControllerInterface
        ),
        documentControllerRef: ARADocumentControllerRef(key as *mut c_void),
        documentControllerInterface: table,
    });
    let pointer: *const ARADocumentControllerInstance = &*block;
    *lock(&doc.block) = Some(crate::doc::SendBlock(block));
    lock(&DOCS).insert(key, doc);
    pointer
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a member of the table is present (the struct is packed: it is read by value).
    macro_rules! has {
        ($t:expr, $member:ident) => {
            // SAFETY: the pointer is to a table that lives for the statement.
            unsafe {
                read_member!(
                    &$t as *const ARADocumentControllerInterface,
                    ARADocumentControllerInterface,
                    $member
                )
            }
            .is_some()
        };
    }

    /// The tables are made at run time too (the statics are made while compiling): the full one
    /// has every member, the short one ends where the first version of the interface does.
    #[test]
    fn the_short_table_ends_where_the_first_version_does_and_the_full_one_does_not() {
        let full = table(false);
        let short = table(true);
        // SAFETY: as above, for the sizes.
        let (full_size, short_size) = unsafe {
            (
                read_member!(
                    &full as *const ARADocumentControllerInterface,
                    ARADocumentControllerInterface,
                    structSize
                ),
                read_member!(
                    &short as *const ARADocumentControllerInterface,
                    ARADocumentControllerInterface,
                    structSize
                ),
            )
        };
        assert!(full_size > short_size);
        assert_eq!(short_size, kARADocumentControllerInterfaceMinSize);
        assert!(has!(full, destroyDocumentController) && has!(short, destroyDocumentController));
        assert!(has!(full, restoreObjectsFromArchive) && !has!(short, restoreObjectsFromArchive));
        assert!(has!(full, storeObjectsToArchive) && !has!(short, storeObjectsToArchive));
        assert!(has!(full, isLicensedForCapabilities) && !has!(short, isLicensedForCapabilities));
        assert!(has!(full, createRegionSequence) && !has!(short, createRegionSequence));
    }
}
