//! The interface tables the host gives the plug-in: audio access, archiving, content access (the
//! musical context's tempo entries and bar signatures), model updates and playback requests.
//!
//! Every entry is an `extern "C"` function the plug-in calls with the host reference it was given,
//! which is the address of the document's shared state. An entry never lets a panic unwind into
//! the plug-in: a panic becomes the function's failure value and a note in the event queue. Model
//! update calls check that they come from the model thread inside `notifyModelUpdates`, the one
//! place and thread the interface allows them; anything else is ignored with a note.

use crate::events::{AnalysisState, AraEvent, PlaybackRequest};
use crate::state::{ArchiveBuffer, HostState, MAX_READ_FRAMES};
use atomik_ara_api::*;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The text of a panic payload.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "a panic".to_string()
    }
}

/// Runs a table entry on the state behind a host reference, catching a panic.
fn guarded<R>(
    host_ref: *mut c_void,
    fallback: R,
    what: &str,
    f: impl FnOnce(&HostState) -> R,
) -> R {
    // SAFETY: the reference is the address of the `HostState` the document controller owns and
    // keeps alive until the plug-in's document controller is destroyed, after which the plug-in
    // makes no call; a null reference is refused.
    let Some(state) = (unsafe { host_ref.cast::<HostState>().as_ref() }) else {
        return fallback;
    };
    match catch_unwind(AssertUnwindSafe(|| f(state))) {
        Ok(r) => r,
        Err(payload) => {
            state.log(format!("{what}: {}", panic_text(&*payload)));
            fallback
        }
    }
}

fn boolean(b: bool) -> ARABool {
    if b { kARATrue } else { kARAFalse }
}

// ----- audio access ---------------------------------------------------------------------------------

// SAFETY: the host function the plug-in calls to open a reader; the references are the ones the
// host gave the plug-in.
unsafe extern "C" fn create_audio_reader(
    controller: ARAAudioAccessControllerHostRef,
    source: ARAAudioSourceHostRef,
    wide: ARABool,
) -> ARAAudioReaderHostRef {
    guarded(
        controller.0,
        ARAAudioReaderHostRef::NULL,
        "createAudioReaderForSource",
        |st| match st.create_reader(source.0 as usize, wide != kARAFalse) {
            Ok(token) => ARAAudioReaderHostRef(token as *mut c_void),
            Err(text) => {
                st.log(text);
                ARAAudioReaderHostRef::NULL
            }
        },
    )
}

// SAFETY: the host function the plug-in calls to read samples; `buffers` is one pointer per
// channel, each to room for `count` samples of the width the reader was opened for.
unsafe extern "C" fn read_audio_samples(
    controller: ARAAudioAccessControllerHostRef,
    reader: ARAAudioReaderHostRef,
    position: ARASamplePosition,
    count: ARASampleCount,
    buffers: *const *mut c_void,
) -> ARABool {
    guarded(controller.0, kARAFalse, "readAudioSamples", |st| {
        match st.reader(reader.0 as usize) {
            None => {
                st.log("readAudioSamples: not a reader of the document");
                kARAFalse
            }
            Some(entry) => {
                // A panic of the opener is a failed read, counted like any other.
                let ok = catch_unwind(AssertUnwindSafe(|| {
                    read_into(&entry, position, count, buffers)
                }))
                .unwrap_or_else(|payload| {
                    st.log(format!("readAudioSamples: {}", panic_text(&*payload)));
                    false
                });
                if !ok {
                    entry
                        .source
                        .errors
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                boolean(ok)
            }
        }
    })
}

/// Reads into the plug-in's buffers; false when the request or the audio is bad.
fn read_into(
    entry: &crate::state::ReaderEntry,
    position: i64,
    count: i64,
    buffers: *const *mut c_void,
) -> bool {
    if !(0..=MAX_READ_FRAMES).contains(&count) {
        return false;
    }
    if count == 0 {
        return true;
    }
    if buffers.is_null() {
        return false;
    }
    let n = count as usize;
    let width = if entry.wide {
        size_of::<f64>()
    } else {
        size_of::<f32>()
    };
    let pointers: Vec<*mut c_void> = (0..entry.channels)
        .map(|i| {
            // SAFETY: the plug-in passes one buffer pointer for each channel of the source; the
            // array may be unaligned, so it is read by value.
            unsafe { buffers.add(i).read_unaligned() }
        })
        .collect();
    // The buffers must be there, aligned for the sample type and apart from each other: one
    // mutable slice is made for each.
    let mut starts: Vec<usize> = pointers.iter().map(|p| *p as usize).collect();
    if starts.iter().any(|s| *s == 0 || s % width != 0) {
        return false;
    }
    starts.sort_unstable();
    if starts.windows(2).any(|w| w[1] - w[0] < n * width) {
        return false;
    }
    let result = if entry.wide {
        let mut out: Vec<&mut [f64]> = pointers
            .iter()
            // SAFETY: each pointer is the plug-in's buffer of `count` 64-bit samples, checked
            // above to be non-null, aligned and not overlapping another; the plug-in does not
            // touch them until this call returns.
            .map(|p| unsafe { std::slice::from_raw_parts_mut(p.cast::<f64>(), n) })
            .collect();
        entry.read_f64(position, &mut out)
    } else {
        let mut out: Vec<&mut [f32]> = pointers
            .iter()
            // SAFETY: as above, for 32-bit samples.
            .map(|p| unsafe { std::slice::from_raw_parts_mut(p.cast::<f32>(), n) })
            .collect();
        entry.read_f32(position, &mut out)
    };
    result.is_ok()
}

// SAFETY: the host function the plug-in calls to close a reader.
unsafe extern "C" fn destroy_audio_reader(
    controller: ARAAudioAccessControllerHostRef,
    reader: ARAAudioReaderHostRef,
) {
    guarded(controller.0, (), "destroyAudioReader", |st| {
        if !st.destroy_reader(reader.0 as usize) {
            st.log("destroyAudioReader: not a reader of the document");
        }
    });
}

/// The audio access table.
pub(crate) static AUDIO: ARAAudioAccessControllerInterface = ARAAudioAccessControllerInterface {
    structSize: kARAAudioAccessControllerInterfaceMinSize,
    createAudioReaderForSource: Some(create_audio_reader),
    readAudioSamples: Some(read_audio_samples),
    destroyAudioReader: Some(destroy_audio_reader),
};

// ----- archiving ---------------------------------------------------------------------------------------

// SAFETY: the host function the plug-in calls for the size of the archive it restores from; the
// reader reference is the one the restore passed, valid for the duration of that call.
unsafe extern "C" fn archive_size(
    controller: ARAArchivingControllerHostRef,
    reader: ARAArchiveReaderHostRef,
) -> ARASize {
    guarded(controller.0, 0, "getArchiveSize", |st| {
        match st.archive_in(reader.0 as usize) {
            Some(archive) => archive.bytes.len(),
            None => {
                st.log("getArchiveSize: not an archive being restored");
                0
            }
        }
    })
}

// SAFETY: the host function the plug-in calls to read archive bytes; `buffer` has room for
// `length` bytes. A request outside the archive fails and writes nothing.
unsafe extern "C" fn archive_read(
    controller: ARAArchivingControllerHostRef,
    reader: ARAArchiveReaderHostRef,
    position: ARASize,
    length: ARASize,
    buffer: *mut ARAByte,
) -> ARABool {
    guarded(controller.0, kARAFalse, "readBytesFromArchive", |st| {
        if std::thread::current().id() != st.model_thread {
            st.log("readBytesFromArchive was called from a thread other than the model thread");
            return kARAFalse;
        }
        let Some(archive) = st.archive_in(reader.0 as usize) else {
            st.log("readBytesFromArchive: not an archive being restored");
            return kARAFalse;
        };
        let Some(end) = position.checked_add(length) else {
            return kARAFalse;
        };
        let Some(from) = archive.bytes.get(position..end) else {
            return kARAFalse;
        };
        if length == 0 {
            return kARATrue;
        }
        if buffer.is_null() {
            return kARAFalse;
        }
        // SAFETY: the plug-in passes room for `length` bytes, and `from` is exactly that long.
        unsafe { std::ptr::copy_nonoverlapping(from.as_ptr(), buffer, length) };
        kARATrue
    })
}

// SAFETY: the host function the plug-in calls for the archive id stored with the archive it
// restores from; the string lives as long as the restore.
unsafe extern "C" fn archive_id(
    controller: ARAArchivingControllerHostRef,
    reader: ARAArchiveReaderHostRef,
) -> ARAPersistentID {
    guarded(
        controller.0,
        std::ptr::null(),
        "getDocumentArchiveID",
        |st| match st.archive_in(reader.0 as usize) {
            // The string belongs to the archive, which the state keeps until the restore ends.
            Some(archive) => archive.id.as_ptr(),
            None => {
                st.log("getDocumentArchiveID: not an archive being restored");
                std::ptr::null()
            }
        },
    )
}

// SAFETY: the host function the plug-in calls to write archive bytes; the writer reference is
// the one `store` passed for the duration of its call, and `buffer` holds `length` bytes.
unsafe extern "C" fn archive_write(
    controller: ARAArchivingControllerHostRef,
    writer: ARAArchiveWriterHostRef,
    position: ARASize,
    length: ARASize,
    buffer: *const ARAByte,
) -> ARABool {
    guarded(controller.0, kARAFalse, "writeBytesToArchive", |st| {
        if std::thread::current().id() != st.model_thread {
            st.log("writeBytesToArchive was called from a thread other than the model thread");
            return kARAFalse;
        }
        if writer.0.is_null() || (buffer.is_null() && length > 0) {
            return kARAFalse;
        }
        let bytes: &[u8] = if length == 0 {
            &[]
        } else {
            // SAFETY: the plug-in passes `length` readable bytes.
            unsafe { std::slice::from_raw_parts(buffer, length) }
        };
        // SAFETY: the writer reference is the address of the `ArchiveBuffer` that `store` keeps
        // on its stack for the duration of the plug-in's `storeObjectsToArchive` call, on this
        // thread, and nothing else touches it meanwhile.
        let archive = unsafe { &mut *writer.0.cast::<ArchiveBuffer>() };
        boolean(archive.write(position, bytes))
    })
}

// SAFETY: the host function the plug-in calls to report the progress of storing.
unsafe extern "C" fn archiving_progress(controller: ARAArchivingControllerHostRef, value: f32) {
    guarded(controller.0, (), "notifyDocumentArchivingProgress", |st| {
        st.push(AraEvent::ArchiveProgress(value));
    });
}

// SAFETY: the host function the plug-in calls to report the progress of restoring.
unsafe extern "C" fn unarchiving_progress(_controller: ARAArchivingControllerHostRef, _value: f32) {
}

/// The archiving table: the plug-in may write an archive while it stores and read one, with the
/// id it was stored under, while it restores. The id function belongs to API generation 2.0
/// final, which every host this core talks to speaks.
pub(crate) static ARCHIVING: ARAArchivingControllerInterface = ARAArchivingControllerInterface {
    structSize: implemented_struct_size!(ARAArchivingControllerInterface, getDocumentArchiveID),
    getArchiveSize: Some(archive_size),
    readBytesFromArchive: Some(archive_read),
    writeBytesToArchive: Some(archive_write),
    notifyDocumentArchivingProgress: Some(archiving_progress),
    notifyDocumentUnarchivingProgress: Some(unarchiving_progress),
    getDocumentArchiveID: Some(archive_id),
};

// ----- content access ----------------------------------------------------------------------------------

// SAFETY: the host function the plug-in calls to ask whether a musical context has content of a
// type; the references are the ones the host gave the plug-in.
unsafe extern "C" fn context_available(
    controller: ARAContentAccessControllerHostRef,
    context: ARAMusicalContextHostRef,
    kind: ARAContentType,
) -> ARABool {
    guarded(
        controller.0,
        kARAFalse,
        "isMusicalContextContentAvailable",
        |st| boolean(st.context_content_available(context.0 as usize, kind)),
    )
}

// SAFETY: the host function the plug-in calls for the grade of a musical context's content: the
// song's own tempo and meter are what the user has set, so the grade is the highest.
unsafe extern "C" fn context_grade(
    controller: ARAContentAccessControllerHostRef,
    context: ARAMusicalContextHostRef,
    kind: ARAContentType,
) -> ARAContentGrade {
    guarded(
        controller.0,
        kARAContentGradeInitial,
        "getMusicalContextContentGrade",
        |st| {
            if st.context_content_available(context.0 as usize, kind) {
                kARAContentGradeApproved
            } else {
                kARAContentGradeInitial
            }
        },
    )
}

// SAFETY: the host function the plug-in calls to open a content reader on a musical context. The
// range is ignored: a reader gives the whole map, which contains any range.
unsafe extern "C" fn create_context_reader(
    controller: ARAContentAccessControllerHostRef,
    context: ARAMusicalContextHostRef,
    kind: ARAContentType,
    _range: *const ARAContentTimeRange,
) -> ARAContentReaderHostRef {
    guarded(
        controller.0,
        ARAContentReaderHostRef::NULL,
        "createMusicalContextContentReader",
        |st| match st.create_content_reader(context.0 as usize, kind) {
            Some(token) => ARAContentReaderHostRef(token as *mut c_void),
            None => ARAContentReaderHostRef::NULL,
        },
    )
}

// SAFETY: the host function the plug-in calls to ask whether an audio source has content of a
// type; the host has no analysis of its own.
unsafe extern "C" fn source_available(
    _controller: ARAContentAccessControllerHostRef,
    _source: ARAAudioSourceHostRef,
    _kind: ARAContentType,
) -> ARABool {
    kARAFalse
}

// SAFETY: the host function the plug-in calls for the grade of an audio source's content.
unsafe extern "C" fn source_grade(
    _controller: ARAContentAccessControllerHostRef,
    _source: ARAAudioSourceHostRef,
    _kind: ARAContentType,
) -> ARAContentGrade {
    kARAContentGradeInitial
}

// SAFETY: the host function the plug-in calls to open a content reader on an audio source: there
// is none to read.
unsafe extern "C" fn create_source_reader(
    _controller: ARAContentAccessControllerHostRef,
    _source: ARAAudioSourceHostRef,
    _kind: ARAContentType,
    _range: *const ARAContentTimeRange,
) -> ARAContentReaderHostRef {
    ARAContentReaderHostRef::NULL
}

// SAFETY: the host function the plug-in calls for the number of events of a content reader.
unsafe extern "C" fn reader_event_count(
    controller: ARAContentAccessControllerHostRef,
    reader: ARAContentReaderHostRef,
) -> ARAInt32 {
    guarded(controller.0, 0, "getContentReaderEventCount", |st| {
        st.content_reader(reader.0 as usize)
            .map_or(0, |r| ARAInt32::try_from(r.len()).unwrap_or(ARAInt32::MAX))
    })
}

// SAFETY: the host function the plug-in calls for one event of a content reader; the pointer it
// gets stays valid until the reader is destroyed, which the interface allows.
unsafe extern "C" fn reader_event_data(
    controller: ARAContentAccessControllerHostRef,
    reader: ARAContentReaderHostRef,
    index: ARAInt32,
) -> *const c_void {
    guarded(
        controller.0,
        std::ptr::null(),
        "getContentReaderDataForEvent",
        |st| match (st.content_reader(reader.0 as usize), usize::try_from(index)) {
            (Some(r), Ok(i)) => r.event(i),
            _ => std::ptr::null(),
        },
    )
}

// SAFETY: the host function the plug-in calls to close a content reader.
unsafe extern "C" fn destroy_reader(
    controller: ARAContentAccessControllerHostRef,
    reader: ARAContentReaderHostRef,
) {
    guarded(controller.0, (), "destroyContentReader", |st| {
        if !st.destroy_content_reader(reader.0 as usize) {
            st.log("destroyContentReader: not a content reader of the document");
        }
    });
}

/// The content access table: the musical context's tempo entries and bar signatures. Nothing is
/// offered for audio sources.
pub(crate) static CONTENT: ARAContentAccessControllerInterface =
    ARAContentAccessControllerInterface {
        structSize: kARAContentAccessControllerInterfaceMinSize,
        isMusicalContextContentAvailable: Some(context_available),
        getMusicalContextContentGrade: Some(context_grade),
        createMusicalContextContentReader: Some(create_context_reader),
        isAudioSourceContentAvailable: Some(source_available),
        getAudioSourceContentGrade: Some(source_grade),
        createAudioSourceContentReader: Some(create_source_reader),
        getContentReaderEventCount: Some(reader_event_count),
        getContentReaderDataForEvent: Some(reader_event_data),
        destroyContentReader: Some(destroy_reader),
    };

// ----- model updates ---------------------------------------------------------------------------------

/// A range of the plug-in's content change, by value; none for a null pointer.
fn range_of(p: *const ARAContentTimeRange) -> Option<(f64, f64)> {
    if p.is_null() {
        return None;
    }
    // SAFETY: a non-null range is the plug-in's struct, valid for the call; it may be
    // unaligned, so its members are read by value.
    unsafe {
        Some((
            read_member!(p, ARAContentTimeRange, start),
            read_member!(p, ARAContentTimeRange, duration),
        ))
    }
}

// SAFETY: the host function the plug-in calls to report the progress of an analysis.
unsafe extern "C" fn analysis_progress(
    controller: ARAModelUpdateControllerHostRef,
    source: ARAAudioSourceHostRef,
    state: ARAAnalysisProgressState,
    value: f32,
) {
    guarded(
        controller.0,
        (),
        "notifyAudioSourceAnalysisProgress",
        |st| {
            if !st.in_model_update("notifyAudioSourceAnalysisProgress") {
                return;
            }
            let Some(id) = st.source_of(source.0 as usize) else {
                st.log("notifyAudioSourceAnalysisProgress: not a source of the document");
                return;
            };
            let state = match state {
                s if s == kARAAnalysisProgressStarted => AnalysisState::Started,
                s if s == kARAAnalysisProgressCompleted => AnalysisState::Completed,
                _ => AnalysisState::Updated(value.clamp(0.0, 1.0)),
            };
            st.push(AraEvent::AnalysisProgress { source: id, state });
        },
    );
}

// SAFETY: the host function the plug-in calls to report a change of the samples of a source.
unsafe extern "C" fn source_content_changed(
    controller: ARAModelUpdateControllerHostRef,
    source: ARAAudioSourceHostRef,
    range: *const ARAContentTimeRange,
    flags: ARAContentUpdateFlags,
) {
    guarded(controller.0, (), "notifyAudioSourceContentChanged", |st| {
        if !st.in_model_update("notifyAudioSourceContentChanged") {
            return;
        }
        match st.source_of(source.0 as usize) {
            Some(id) => st.push(AraEvent::SourceContentChanged {
                source: id,
                range: range_of(range),
                flags,
            }),
            None => st.log("notifyAudioSourceContentChanged: not a source of the document"),
        }
    });
}

// SAFETY: the host function the plug-in calls to report a change of a modification.
unsafe extern "C" fn modification_content_changed(
    controller: ARAModelUpdateControllerHostRef,
    modification: ARAAudioModificationHostRef,
    range: *const ARAContentTimeRange,
    flags: ARAContentUpdateFlags,
) {
    guarded(
        controller.0,
        (),
        "notifyAudioModificationContentChanged",
        |st| {
            if !st.in_model_update("notifyAudioModificationContentChanged") {
                return;
            }
            match st.modification_of(modification.0 as usize) {
                Some(id) => st.push(AraEvent::ModificationChanged {
                    modification: id,
                    range: range_of(range),
                    flags,
                }),
                None => {
                    st.log(
                        "notifyAudioModificationContentChanged: not a modification of the document",
                    );
                }
            }
        },
    );
}

// SAFETY: the host function the plug-in calls to report a change of a region.
unsafe extern "C" fn region_content_changed(
    controller: ARAModelUpdateControllerHostRef,
    region: ARAPlaybackRegionHostRef,
    range: *const ARAContentTimeRange,
    flags: ARAContentUpdateFlags,
) {
    guarded(
        controller.0,
        (),
        "notifyPlaybackRegionContentChanged",
        |st| {
            if !st.in_model_update("notifyPlaybackRegionContentChanged") {
                return;
            }
            match st.region_of(region.0 as usize) {
                Some(id) => st.push(AraEvent::RegionChanged {
                    region: id,
                    range: range_of(range),
                    flags,
                }),
                None => st.log("notifyPlaybackRegionContentChanged: not a region of the document"),
            }
        },
    );
}

// SAFETY: the host function the plug-in calls to report a change of its private document data.
unsafe extern "C" fn document_data_changed(controller: ARAModelUpdateControllerHostRef) {
    guarded(controller.0, (), "notifyDocumentDataChanged", |st| {
        if st.in_model_update("notifyDocumentDataChanged") {
            st.push(AraEvent::DocumentDataChanged);
        }
    });
}

/// The model update table.
pub(crate) static MODEL_UPDATE: ARAModelUpdateControllerInterface =
    ARAModelUpdateControllerInterface {
        structSize: implemented_struct_size!(
            ARAModelUpdateControllerInterface,
            notifyDocumentDataChanged
        ),
        notifyAudioSourceAnalysisProgress: Some(analysis_progress),
        notifyAudioSourceContentChanged: Some(source_content_changed),
        notifyAudioModificationContentChanged: Some(modification_content_changed),
        notifyPlaybackRegionContentChanged: Some(region_content_changed),
        notifyDocumentDataChanged: Some(document_data_changed),
    };

// ----- playback requests ---------------------------------------------------------------------------

/// Queues a transport request; the plug-in may make it from any thread but a render thread.
fn request(controller: ARAPlaybackControllerHostRef, what: &str, request: PlaybackRequest) {
    guarded(controller.0, (), what, |st| {
        st.push(AraEvent::Playback(request));
    });
}

// SAFETY: the host function the plug-in calls to ask for playback to start.
unsafe extern "C" fn request_start(controller: ARAPlaybackControllerHostRef) {
    request(controller, "requestStartPlayback", PlaybackRequest::Start);
}

// SAFETY: the host function the plug-in calls to ask for playback to stop.
unsafe extern "C" fn request_stop(controller: ARAPlaybackControllerHostRef) {
    request(controller, "requestStopPlayback", PlaybackRequest::Stop);
}

// SAFETY: the host function the plug-in calls to ask for a position.
unsafe extern "C" fn request_position(controller: ARAPlaybackControllerHostRef, seconds: f64) {
    request(
        controller,
        "requestSetPlaybackPosition",
        PlaybackRequest::SetPosition(seconds),
    );
}

// SAFETY: the host function the plug-in calls to ask for a cycle range.
unsafe extern "C" fn request_cycle_range(
    controller: ARAPlaybackControllerHostRef,
    start: f64,
    duration: f64,
) {
    request(
        controller,
        "requestSetCycleRange",
        PlaybackRequest::SetCycle { start, duration },
    );
}

// SAFETY: the host function the plug-in calls to turn the cycle on or off.
unsafe extern "C" fn request_cycle(controller: ARAPlaybackControllerHostRef, on: ARABool) {
    request(
        controller,
        "requestEnableCycle",
        PlaybackRequest::EnableCycle(on != kARAFalse),
    );
}

/// The playback controller table.
pub(crate) static PLAYBACK: ARAPlaybackControllerInterface = ARAPlaybackControllerInterface {
    structSize: kARAPlaybackControllerInterfaceMinSize,
    requestStartPlayback: Some(request_start),
    requestStopPlayback: Some(request_stop),
    requestSetPlaybackPosition: Some(request_position),
    requestSetCycleRange: Some(request_cycle_range),
    requestEnableCycle: Some(request_cycle),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{MemoryOpener, SourceOpener, SourceRead};
    use crate::graph::{SourceId, SourceSpec};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    /// A pointer a test is about to read through: a null one fails the test here.
    fn live<T>(p: *const T) -> *const T {
        std::ptr::NonNull::new(p.cast_mut())
            .expect("a live object, not null")
            .as_ptr()
            .cast_const()
    }

    fn spec() -> SourceSpec {
        SourceSpec {
            persistent: "s".into(),
            name: "s".into(),
            path: PathBuf::from("a.wav"),
            frames: 10,
            rate: 48_000,
            channels: 1,
            dormant: false,
        }
    }

    /// A state with one source whose access is on, and the host reference value of the plug-in.
    fn rig(opener: Arc<dyn SourceOpener>) -> (Arc<HostState>, usize) {
        let state = Arc::new(HostState::new(opener));
        let (token, entry) = state.add_source(SourceId(1), spec());
        entry.access.store(true, Ordering::SeqCst);
        (state, token)
    }

    fn host_ref(state: &Arc<HostState>) -> *mut c_void {
        Arc::as_ptr(state).cast_mut().cast()
    }

    #[test]
    fn a_model_update_from_another_thread_or_outside_notify_is_ignored_with_a_note() {
        let (state, token) = rig(Arc::new(MemoryOpener::new()));
        let h = host_ref(&state);
        let (c, s) = (
            ARAModelUpdateControllerHostRef(h),
            ARAAudioSourceHostRef(token as *mut c_void),
        );
        // Not inside notifyModelUpdates.
        // SAFETY: the host reference is the state's address, alive for the test.
        unsafe { source_content_changed(c, s, std::ptr::null(), 0) };
        assert!(
            matches!(state.take_events().as_slice(), [AraEvent::Log(t)] if t.contains("outside notifyModelUpdates"))
        );
        // Inside it, on the model thread: queued.
        state.notifying.store(true, Ordering::SeqCst);
        // SAFETY: as above.
        unsafe { source_content_changed(c, s, std::ptr::null(), 0) };
        assert!(matches!(
            state.take_events().as_slice(),
            [AraEvent::SourceContentChanged { range: None, .. }]
        ));
        // Inside it, from another thread: ignored.
        let addr = h as usize;
        std::thread::spawn(move || {
            // SAFETY: the state outlives the joined thread.
            unsafe {
                source_content_changed(
                    ARAModelUpdateControllerHostRef(addr as *mut c_void),
                    ARAAudioSourceHostRef(token as *mut c_void),
                    std::ptr::null(),
                    0,
                );
            }
        })
        .join()
        .unwrap();
        assert!(
            matches!(state.take_events().as_slice(), [AraEvent::Log(t)] if t.contains("other than the model thread"))
        );
    }

    #[test]
    fn a_transport_request_from_any_thread_is_queued() {
        let (state, _) = rig(Arc::new(MemoryOpener::new()));
        let addr = host_ref(&state) as usize;
        std::thread::spawn(move || {
            let c = ARAPlaybackControllerHostRef(addr as *mut c_void);
            // SAFETY: the state outlives the joined thread.
            unsafe {
                request_start(c);
                request_position(c, 1.5);
                request_cycle(c, kARATrue);
            }
        })
        .join()
        .unwrap();
        assert_eq!(
            state.take_events(),
            [
                AraEvent::Playback(PlaybackRequest::Start),
                AraEvent::Playback(PlaybackRequest::SetPosition(1.5)),
                AraEvent::Playback(PlaybackRequest::EnableCycle(true)),
            ]
        );
    }

    /// An opener whose reads panic.
    struct Panicking;
    struct PanickingRead;
    impl SourceOpener for Panicking {
        fn open(&self, _: &SourceSpec) -> std::io::Result<Box<dyn SourceRead>> {
            Ok(Box::new(PanickingRead))
        }
    }
    impl SourceRead for PanickingRead {
        fn read(&mut self, _: u64, _: &mut [&mut [f32]]) -> std::io::Result<()> {
            panic!("the opener broke");
        }
    }

    #[test]
    fn a_panic_in_a_read_is_a_failed_read_and_never_unwinds_into_the_plug_in() {
        let (state, token) = rig(Arc::new(Panicking));
        let h = host_ref(&state);
        let c = ARAAudioAccessControllerHostRef(h);
        // SAFETY: the host reference is the state's address, alive for the test.
        let reader = unsafe {
            create_audio_reader(c, ARAAudioSourceHostRef(token as *mut c_void), kARAFalse)
        };
        assert!(!reader.is_null());
        let mut buffer = [1.0f32; 4];
        let pointers = [buffer.as_mut_ptr().cast::<c_void>()];
        // SAFETY: one buffer of four samples for the one channel.
        let ok = unsafe { read_audio_samples(c, reader, 0, 4, pointers.as_ptr()) };
        assert_eq!(ok, kARAFalse);
        let events = state.take_events();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AraEvent::Log(t) if t.contains("opener broke")))
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AraEvent::ReadErrors { count: 1, .. }))
        );
    }

    #[test]
    fn the_archive_being_restored_is_read_by_size_range_and_id_until_the_restore_ends() {
        let (state, _) = rig(Arc::new(MemoryOpener::new()));
        let h = host_ref(&state);
        let c = ARAArchivingControllerHostRef(h);
        let bytes: Vec<u8> = (0..100u8).collect();
        let token = state.begin_archive_read(bytes.clone(), "kind.2").unwrap();
        assert!(
            state.begin_archive_read(vec![], "again").is_err(),
            "one archive at a time"
        );
        let reader = ARAArchiveReaderHostRef(token as *mut c_void);
        // SAFETY: the host reference is the state's address, alive for the test; the buffers hold
        // what each call says.
        unsafe {
            assert_eq!(archive_size(c, reader), 100);
            let mut out = [0u8; 10];
            assert_eq!(archive_read(c, reader, 90, 10, out.as_mut_ptr()), kARATrue);
            assert_eq!(out.to_vec(), bytes[90..].to_vec());
            assert_eq!(
                archive_read(c, reader, 0, 0, std::ptr::null_mut()),
                kARATrue
            );
            // Past the end, an overflowing range, a missing buffer: refused, nothing written.
            let mut keep = [7u8; 4];
            assert_eq!(archive_read(c, reader, 98, 4, keep.as_mut_ptr()), kARAFalse);
            assert_eq!(
                archive_read(c, reader, usize::MAX, 2, keep.as_mut_ptr()),
                kARAFalse
            );
            assert_eq!(
                archive_read(c, reader, 0, 4, std::ptr::null_mut()),
                kARAFalse
            );
            assert_eq!(keep, [7; 4]);
            let id = archive_id(c, reader);
            assert_eq!(std::ffi::CStr::from_ptr(id).to_str().unwrap(), "kind.2");
        }
        // From another thread a read is refused.
        let addr = h as usize;
        let reader_value = token;
        let refused = std::thread::spawn(move || {
            let mut out = [0u8; 4];
            // SAFETY: the state outlives the joined thread; the buffer holds four bytes.
            unsafe {
                archive_read(
                    ARAArchivingControllerHostRef(addr as *mut c_void),
                    ARAArchiveReaderHostRef(reader_value as *mut c_void),
                    0,
                    4,
                    out.as_mut_ptr(),
                )
            }
        })
        .join()
        .unwrap();
        assert_eq!(refused, kARAFalse);
        // Once the restore ends the reader is gone: size 0, reads and id refused, each noted.
        state.take_events();
        state.end_archive_read();
        // SAFETY: as above.
        unsafe {
            assert_eq!(archive_size(c, reader), 0);
            let mut out = [0u8; 4];
            assert_eq!(archive_read(c, reader, 0, 4, out.as_mut_ptr()), kARAFalse);
            assert!(archive_id(c, reader).is_null());
        }
        let notes = state
            .take_events()
            .into_iter()
            .filter(
                |e| matches!(e, AraEvent::Log(t) if t.contains("not an archive being restored")),
            )
            .count();
        assert_eq!(notes, 3);
    }

    #[test]
    fn the_musical_context_is_read_as_tempo_entries_and_bar_signatures_and_nothing_else_is_offered()
    {
        use crate::graph::{BarPoint, ContextSpec, TempoPoint};
        let (state, source) = rig(Arc::new(MemoryOpener::new()));
        state.set_rate(48_000);
        let c = ARAContentAccessControllerHostRef(host_ref(&state));
        let context = ARAMusicalContextHostRef(7 as *mut c_void);
        // SAFETY: the host reference is the state's address, alive for the test.
        unsafe {
            assert_eq!(
                context_available(c, context, kARAContentTypeTempoEntries),
                kARAFalse,
                "no context yet"
            );
            state.set_context(Some((
                ContextSpec {
                    name: "Song".into(),
                    tempo: vec![
                        TempoPoint {
                            frame: 0,
                            quarter: 0.0,
                        },
                        TempoPoint {
                            frame: 48_000,
                            quarter: 2.0,
                        },
                    ],
                    bars: vec![BarPoint {
                        quarter: 0.0,
                        numerator: 3,
                        denominator: 8,
                    }],
                },
                7,
            )));
            assert_eq!(
                context_available(c, context, kARAContentTypeTempoEntries),
                kARATrue
            );
            assert_eq!(
                context_available(c, context, kARAContentTypeBarSignatures),
                kARATrue
            );
            assert_eq!(
                context_available(c, context, kARAContentTypeNotes),
                kARAFalse
            );
            assert_eq!(
                context_available(
                    c,
                    ARAMusicalContextHostRef(8 as *mut c_void),
                    kARAContentTypeTempoEntries
                ),
                kARAFalse,
                "another context"
            );
            assert_eq!(
                context_grade(c, context, kARAContentTypeTempoEntries),
                kARAContentGradeApproved
            );
            let tempo =
                create_context_reader(c, context, kARAContentTypeTempoEntries, std::ptr::null());
            assert_eq!(reader_event_count(c, tempo), 2);
            let second = live(reader_event_data(c, tempo, 1)).cast::<ARAContentTempoEntry>();
            assert_eq!(
                read_member!(second, ARAContentTempoEntry, timePosition).to_bits(),
                1.0f64.to_bits()
            );
            assert_eq!(
                read_member!(second, ARAContentTempoEntry, quarterPosition).to_bits(),
                2.0f64.to_bits()
            );
            assert!(
                reader_event_data(c, tempo, 2).is_null()
                    && reader_event_data(c, tempo, -1).is_null()
            );
            let bars =
                create_context_reader(c, context, kARAContentTypeBarSignatures, std::ptr::null());
            assert_eq!(reader_event_count(c, bars), 1);
            let bar = live(reader_event_data(c, bars, 0)).cast::<ARAContentBarSignature>();
            assert_eq!(read_member!(bar, ARAContentBarSignature, numerator), 3);
            assert_eq!(read_member!(bar, ARAContentBarSignature, denominator), 8);
            assert!(
                create_context_reader(c, context, kARAContentTypeNotes, std::ptr::null()).is_null()
            );
            destroy_reader(c, tempo);
            assert_eq!(
                reader_event_count(c, tempo),
                0,
                "a destroyed reader holds nothing"
            );
            destroy_reader(c, bars);
            // The audio sources have no content.
            let s = ARAAudioSourceHostRef(source as *mut c_void);
            assert_eq!(source_available(c, s, kARAContentTypeNotes), kARAFalse);
            assert!(create_source_reader(c, s, kARAContentTypeNotes, std::ptr::null()).is_null());
        }
        state.set_context(None);
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                context_available(c, context, kARAContentTypeTempoEntries),
                kARAFalse
            );
        }
    }

    #[test]
    fn requests_that_cannot_be_served_fail_without_touching_the_buffers() {
        let opener = Arc::new(MemoryOpener::new());
        opener.insert("a.wav", vec![vec![0.5f32; 10]]);
        let (state, token) = rig(opener);
        let h = host_ref(&state);
        let c = ARAAudioAccessControllerHostRef(h);
        // SAFETY: the host reference is the state's address, alive for the test.
        let reader = unsafe {
            create_audio_reader(c, ARAAudioSourceHostRef(token as *mut c_void), kARAFalse)
        };
        let mut buffer = [7.0f32; 4];
        let pointers = [buffer.as_mut_ptr().cast::<c_void>()];
        // SAFETY: as above; the calls are refused before a buffer is touched.
        unsafe {
            assert_eq!(
                read_audio_samples(c, reader, 0, -1, pointers.as_ptr()),
                kARAFalse
            );
            assert_eq!(
                read_audio_samples(c, reader, 0, MAX_READ_FRAMES + 1, pointers.as_ptr()),
                kARAFalse
            );
            assert_eq!(
                read_audio_samples(c, reader, 0, 4, std::ptr::null()),
                kARAFalse
            );
            let none = [std::ptr::null_mut::<c_void>()];
            assert_eq!(
                read_audio_samples(c, reader, 0, 4, none.as_ptr()),
                kARAFalse
            );
            assert_eq!(
                read_audio_samples(
                    c,
                    ARAAudioReaderHostRef(99 as *mut c_void),
                    0,
                    4,
                    pointers.as_ptr()
                ),
                kARAFalse
            );
        }
        assert_eq!(buffer, [7.0; 4]);
        // A good read works and zero frames is fine.
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                read_audio_samples(c, reader, 0, 0, std::ptr::null()),
                kARATrue
            );
            assert_eq!(
                read_audio_samples(c, reader, 8, 4, pointers.as_ptr()),
                kARATrue
            );
        }
        assert_eq!(buffer, [0.5, 0.5, 0.0, 0.0]);
    }
}
