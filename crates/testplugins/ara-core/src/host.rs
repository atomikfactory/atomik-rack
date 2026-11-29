//! The host's side as the plug-in sees it: copies of the function pointers of the five
//! controller tables the host gave `createDocumentControllerWithDocument`, and helpers that call
//! them (reading samples, reading and writing archives, reading musical context content).

use crate::check::report;
use atomik_ara_api::*;
use std::ffi::{CStr, c_char, c_void};

/// The host's function pointers and references, copied by value out of its tables. Every member
/// that the host's table does not reach (its `structSize` is short) or leaves null is `None`.
#[derive(Clone, Copy)]
pub(crate) struct HostSide {
    audio_ref: ARAAudioAccessControllerHostRef,
    create_reader: ara_fn!((ARAAudioAccessControllerHostRef, ARAAudioSourceHostRef, ARABool) -> ARAAudioReaderHostRef),
    read_samples: ara_fn!((ARAAudioAccessControllerHostRef, ARAAudioReaderHostRef, ARASamplePosition, ARASampleCount, *const *mut c_void) -> ARABool),
    destroy_reader: ara_fn!((ARAAudioAccessControllerHostRef, ARAAudioReaderHostRef)),
    archive_ref: ARAArchivingControllerHostRef,
    archive_size: ara_fn!((ARAArchivingControllerHostRef, ARAArchiveReaderHostRef) -> ARASize),
    archive_read: ara_fn!((ARAArchivingControllerHostRef, ARAArchiveReaderHostRef, ARASize, ARASize, *mut ARAByte) -> ARABool),
    archive_write: ara_fn!((ARAArchivingControllerHostRef, ARAArchiveWriterHostRef, ARASize, ARASize, *const ARAByte) -> ARABool),
    archive_progress: ara_fn!((ARAArchivingControllerHostRef, f32)),
    unarchive_progress: ara_fn!((ARAArchivingControllerHostRef, f32)),
    archive_id: ara_fn!((ARAArchivingControllerHostRef, ARAArchiveReaderHostRef) -> ARAPersistentID),
    content_ref: ARAContentAccessControllerHostRef,
    context_available: ara_fn!((ARAContentAccessControllerHostRef, ARAMusicalContextHostRef, ARAContentType) -> ARABool),
    context_reader: ara_fn!((ARAContentAccessControllerHostRef, ARAMusicalContextHostRef, ARAContentType, *const ARAContentTimeRange) -> ARAContentReaderHostRef),
    reader_count: ara_fn!((ARAContentAccessControllerHostRef, ARAContentReaderHostRef) -> ARAInt32),
    reader_event: ara_fn!((ARAContentAccessControllerHostRef, ARAContentReaderHostRef, ARAInt32) -> *const c_void),
    reader_destroy: ara_fn!((ARAContentAccessControllerHostRef, ARAContentReaderHostRef)),
    update_ref: ARAModelUpdateControllerHostRef,
    source_progress: ara_fn!((
        ARAModelUpdateControllerHostRef,
        ARAAudioSourceHostRef,
        ARAAnalysisProgressState,
        f32
    )),
    source_changed: ara_fn!((
        ARAModelUpdateControllerHostRef,
        ARAAudioSourceHostRef,
        *const ARAContentTimeRange,
        ARAContentUpdateFlags
    )),
    modification_changed: ara_fn!((
        ARAModelUpdateControllerHostRef,
        ARAAudioModificationHostRef,
        *const ARAContentTimeRange,
        ARAContentUpdateFlags
    )),
    region_changed: ara_fn!((
        ARAModelUpdateControllerHostRef,
        ARAPlaybackRegionHostRef,
        *const ARAContentTimeRange,
        ARAContentUpdateFlags
    )),
    document_changed: ara_fn!((ARAModelUpdateControllerHostRef)),
    playback_ref: ARAPlaybackControllerHostRef,
    request_start: ara_fn!((ARAPlaybackControllerHostRef)),
    request_stop: ara_fn!((ARAPlaybackControllerHostRef)),
}

// SAFETY: the host's references and function pointers are plain values the host promised to keep
// valid and to allow from the threads the interface names; the plug-in only copies them.
unsafe impl Send for HostSide {}
// SAFETY: as above; the struct is read-only after its creation.
unsafe impl Sync for HostSide {}

/// Reads a member of a possibly unaligned table by value when the table reaches it.
macro_rules! member {
    ($ptr:expr, $size:expr, $t:ty, $field:ident) => {
        if implements_field!($size, $t, $field) {
            // SAFETY: the pointer is the host's table, valid for reads of `structSize` bytes, and
            // `structSize` reaches this member.
            unsafe { read_member!($ptr, $t, $field) }
        } else {
            None
        }
    };
}

impl HostSide {
    /// Copies the host's tables. Reports (and returns `None`) when a table the plug-in cannot
    /// do without is missing or shorter than the first version of the interface.
    pub(crate) fn from_instance(
        instance: *const ARADocumentControllerHostInstance,
    ) -> Option<Self> {
        if instance.is_null() {
            report(kARAAssertInvalidArgument, "host instance is null");
            return None;
        }
        // SAFETY: a non-null host instance is valid for reads of its `structSize`.
        let size = unsafe { read_member!(instance, ARADocumentControllerHostInstance, structSize) };
        if size < kARADocumentControllerHostInstanceMinSize {
            report(
                kARAAssertInvalidArgument,
                format!(
                    "host instance is {size} bytes, the interface needs {kARADocumentControllerHostInstanceMinSize}"
                ),
            );
            return None;
        }
        /// A member of the host instance, read by value: the struct reaches its last member
        /// (checked above), so every member is there.
        macro_rules! at {
            ($field:ident) => {
                // SAFETY: the instance is the host's struct, valid for reads of its `structSize`,
                // which reaches every member (checked above).
                unsafe { read_member!(instance, ARADocumentControllerHostInstance, $field) }
            };
        }
        let audio_ref = at!(audioAccessControllerHostRef);
        let audio = at!(audioAccessControllerInterface);
        let archive_ref = at!(archivingControllerHostRef);
        let archive = at!(archivingControllerInterface);
        let content_ref = at!(contentAccessControllerHostRef);
        let content = at!(contentAccessControllerInterface);
        let update_ref = at!(modelUpdateControllerHostRef);
        let update = at!(modelUpdateControllerInterface);
        let playback_ref = at!(playbackControllerHostRef);
        let playback = at!(playbackControllerInterface);
        let mut h = Self {
            audio_ref,
            create_reader: None,
            read_samples: None,
            destroy_reader: None,
            archive_ref,
            archive_size: None,
            archive_read: None,
            archive_write: None,
            archive_progress: None,
            unarchive_progress: None,
            archive_id: None,
            content_ref,
            context_available: None,
            context_reader: None,
            reader_count: None,
            reader_event: None,
            reader_destroy: None,
            update_ref,
            source_progress: None,
            source_changed: None,
            modification_changed: None,
            region_changed: None,
            document_changed: None,
            playback_ref,
            request_start: None,
            request_stop: None,
        };
        if audio.is_null() || archive.is_null() {
            report(
                kARAAssertInvalidArgument,
                "host gave no audio access or archiving interface",
            );
            return None;
        }
        // SAFETY: a non-null interface pointer is the host's table, valid for reads of its size.
        let size = unsafe { read_member!(audio, ARAAudioAccessControllerInterface, structSize) };
        if size < kARAAudioAccessControllerInterfaceMinSize {
            report(
                kARAAssertInvalidArgument,
                "audio access interface is shorter than its first version",
            );
            return None;
        }
        h.create_reader = member!(
            audio,
            size,
            ARAAudioAccessControllerInterface,
            createAudioReaderForSource
        );
        h.read_samples = member!(
            audio,
            size,
            ARAAudioAccessControllerInterface,
            readAudioSamples
        );
        h.destroy_reader = member!(
            audio,
            size,
            ARAAudioAccessControllerInterface,
            destroyAudioReader
        );
        // SAFETY: as above, for the archiving interface.
        let size = unsafe { read_member!(archive, ARAArchivingControllerInterface, structSize) };
        if size < kARAArchivingControllerInterfaceMinSize {
            report(
                kARAAssertInvalidArgument,
                "archiving interface is shorter than its first version",
            );
            return None;
        }
        h.archive_size = member!(
            archive,
            size,
            ARAArchivingControllerInterface,
            getArchiveSize
        );
        h.archive_read = member!(
            archive,
            size,
            ARAArchivingControllerInterface,
            readBytesFromArchive
        );
        h.archive_write = member!(
            archive,
            size,
            ARAArchivingControllerInterface,
            writeBytesToArchive
        );
        h.archive_progress = member!(
            archive,
            size,
            ARAArchivingControllerInterface,
            notifyDocumentArchivingProgress
        );
        h.unarchive_progress = member!(
            archive,
            size,
            ARAArchivingControllerInterface,
            notifyDocumentUnarchivingProgress
        );
        h.archive_id = member!(
            archive,
            size,
            ARAArchivingControllerInterface,
            getDocumentArchiveID
        );
        if !content.is_null() {
            // SAFETY: as above, for the optional content access interface.
            let size =
                unsafe { read_member!(content, ARAContentAccessControllerInterface, structSize) };
            if size >= kARAContentAccessControllerInterfaceMinSize {
                h.context_available = member!(
                    content,
                    size,
                    ARAContentAccessControllerInterface,
                    isMusicalContextContentAvailable
                );
                h.context_reader = member!(
                    content,
                    size,
                    ARAContentAccessControllerInterface,
                    createMusicalContextContentReader
                );
                h.reader_count = member!(
                    content,
                    size,
                    ARAContentAccessControllerInterface,
                    getContentReaderEventCount
                );
                h.reader_event = member!(
                    content,
                    size,
                    ARAContentAccessControllerInterface,
                    getContentReaderDataForEvent
                );
                h.reader_destroy = member!(
                    content,
                    size,
                    ARAContentAccessControllerInterface,
                    destroyContentReader
                );
            }
        }
        if !update.is_null() {
            // SAFETY: as above, for the optional model update interface.
            let size =
                unsafe { read_member!(update, ARAModelUpdateControllerInterface, structSize) };
            if size >= kARAModelUpdateControllerInterfaceMinSize {
                h.source_progress = member!(
                    update,
                    size,
                    ARAModelUpdateControllerInterface,
                    notifyAudioSourceAnalysisProgress
                );
                h.source_changed = member!(
                    update,
                    size,
                    ARAModelUpdateControllerInterface,
                    notifyAudioSourceContentChanged
                );
                h.modification_changed = member!(
                    update,
                    size,
                    ARAModelUpdateControllerInterface,
                    notifyAudioModificationContentChanged
                );
                h.region_changed = member!(
                    update,
                    size,
                    ARAModelUpdateControllerInterface,
                    notifyPlaybackRegionContentChanged
                );
                h.document_changed = member!(
                    update,
                    size,
                    ARAModelUpdateControllerInterface,
                    notifyDocumentDataChanged
                );
            }
        }
        if !playback.is_null() {
            // SAFETY: as above, for the optional playback controller interface.
            let size =
                unsafe { read_member!(playback, ARAPlaybackControllerInterface, structSize) };
            if size >= kARAPlaybackControllerInterfaceMinSize {
                h.request_start = member!(
                    playback,
                    size,
                    ARAPlaybackControllerInterface,
                    requestStartPlayback
                );
                h.request_stop = member!(
                    playback,
                    size,
                    ARAPlaybackControllerInterface,
                    requestStopPlayback
                );
            }
        }
        Some(h)
    }

    // ----- samples ------------------------------------------------------------------------------

    /// Opens a reader on a source; `None` when the host refuses.
    pub(crate) fn open_reader(
        &self,
        source: ARAAudioSourceHostRef,
        wide: bool,
    ) -> Option<ARAAudioReaderHostRef> {
        let f = self.create_reader?;
        // SAFETY: the host's function with the references it gave; any thread may open a reader.
        let r = unsafe {
            f(
                self.audio_ref,
                source,
                if wide { kARATrue } else { kARAFalse },
            )
        };
        if r.is_null() { None } else { Some(r) }
    }

    /// Reads frames into planar float buffers, converting from 64 bit when the reader is wide.
    /// `false` when the host reports a failure.
    pub(crate) fn read(
        &self,
        reader: ARAAudioReaderHostRef,
        wide: bool,
        position: i64,
        out: &mut [Vec<f32>],
    ) -> bool {
        let Some(f) = self.read_samples else {
            return false;
        };
        let frames = out.first().map_or(0, Vec::len);
        if frames == 0 {
            return true;
        }
        let ok;
        if wide {
            let mut wide_buffers: Vec<Vec<f64>> =
                out.iter().map(|_| vec![0.0f64; frames]).collect();
            let pointers: Vec<*mut c_void> = wide_buffers
                .iter_mut()
                .map(|b| b.as_mut_ptr().cast())
                .collect();
            // SAFETY: one buffer of `frames` doubles per channel, alive for the call; the host
            // writes at most `frames` samples to each.
            ok = unsafe {
                f(
                    self.audio_ref,
                    reader,
                    position,
                    frames as i64,
                    pointers.as_ptr(),
                )
            } == kARATrue;
            for (o, w) in out.iter_mut().zip(&wide_buffers) {
                for (d, s) in o.iter_mut().zip(w) {
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        *d = *s as f32;
                    }
                }
            }
        } else {
            let pointers: Vec<*mut c_void> =
                out.iter_mut().map(|b| b.as_mut_ptr().cast()).collect();
            // SAFETY: one buffer of `frames` floats per channel, alive for the call.
            ok = unsafe {
                f(
                    self.audio_ref,
                    reader,
                    position,
                    frames as i64,
                    pointers.as_ptr(),
                )
            } == kARATrue;
        }
        ok
    }

    /// Closes a reader.
    pub(crate) fn close_reader(&self, reader: ARAAudioReaderHostRef) {
        if let Some(f) = self.destroy_reader {
            // SAFETY: the host's function, with a reader it gave and has not been given back.
            unsafe { f(self.audio_ref, reader) };
        }
    }

    // ----- archives -----------------------------------------------------------------------------

    /// The whole archive the host holds for a reader, or `None` when a read fails.
    pub(crate) fn read_archive(&self, reader: ARAArchiveReaderHostRef) -> Option<Vec<u8>> {
        let size = self.archive_size?;
        let read = self.archive_read?;
        // SAFETY: the host's functions, with the reader it gave for this call.
        let total = unsafe { size(self.archive_ref, reader) };
        let mut bytes = vec![0u8; total];
        let mut at = 0;
        while at < total {
            let n = (total - at).min(4096);
            // SAFETY: `bytes[at..at + n]` is inside the buffer.
            let ok = unsafe { read(self.archive_ref, reader, at, n, bytes.as_mut_ptr().add(at)) };
            if ok != kARATrue {
                return None;
            }
            at += n;
        }
        Some(bytes)
    }

    /// Writes bytes into the host's archive in pieces; `false` on a failed write.
    pub(crate) fn write_archive(&self, writer: ARAArchiveWriterHostRef, bytes: &[u8]) -> bool {
        let Some(write) = self.archive_write else {
            return false;
        };
        let mut at = 0;
        while at < bytes.len() {
            let n = (bytes.len() - at).min(4096);
            // SAFETY: the slice is inside `bytes`, which outlives the call.
            let ok = unsafe { write(self.archive_ref, writer, at, n, bytes[at..].as_ptr()) };
            if ok != kARATrue {
                return false;
            }
            at += n;
            self.progress(false, at as f32 / bytes.len() as f32);
        }
        true
    }

    /// Reports archiving (`restoring` false) or unarchiving progress.
    pub(crate) fn progress(&self, restoring: bool, value: f32) {
        let f = if restoring {
            self.unarchive_progress
        } else {
            self.archive_progress
        };
        if let Some(f) = f {
            // SAFETY: the host's function; the progress calls are allowed from the model thread.
            unsafe { f(self.archive_ref, value) };
        }
    }

    /// The archive id the host stored with an archive, when it offers it.
    pub(crate) fn archive_id_of(&self, reader: ARAArchiveReaderHostRef) -> Option<String> {
        let f = self.archive_id?;
        // SAFETY: the host's function; the id is a null-terminated string valid for the call.
        let p = unsafe { f(self.archive_ref, reader) };
        cstr(p)
    }

    // ----- musical context content ----------------------------------------------------------------

    /// Reads the tempo entries of a musical context: `(time, quarter position)`.
    pub(crate) fn tempo_entries(
        &self,
        context: ARAMusicalContextHostRef,
    ) -> Option<Vec<(f64, f64)>> {
        let mut out = Vec::new();
        self.read_events(context, kARAContentTypeTempoEntries, |p| {
            // SAFETY: the host returns a pointer to an `ARAContentTempoEntry` valid until the
            // next call on the reader.
            unsafe {
                out.push((
                    read_member!(p, ARAContentTempoEntry, timePosition),
                    read_member!(p, ARAContentTempoEntry, quarterPosition),
                ));
            }
        })?;
        Some(out)
    }

    /// Reads the bar signatures of a musical context: `(numerator, denominator, quarter position)`.
    pub(crate) fn bar_signatures(
        &self,
        context: ARAMusicalContextHostRef,
    ) -> Option<Vec<(i32, i32, f64)>> {
        let mut out = Vec::new();
        self.read_events(context, kARAContentTypeBarSignatures, |p| {
            // SAFETY: the host returns a pointer to an `ARAContentBarSignature` valid until the
            // next call on the reader.
            unsafe {
                out.push((
                    read_member!(p, ARAContentBarSignature, numerator),
                    read_member!(p, ARAContentBarSignature, denominator),
                    read_member!(p, ARAContentBarSignature, position),
                ));
            }
        })?;
        Some(out)
    }

    /// Opens a reader on a kind of content, hands each event to `each` and closes it. `None`
    /// when the host has no such content or no content access.
    fn read_events(
        &self,
        context: ARAMusicalContextHostRef,
        kind: ARAContentType,
        mut each: impl FnMut(*const c_void),
    ) -> Option<()> {
        let (available, create, count, event, destroy) = (
            self.context_available?,
            self.context_reader?,
            self.reader_count?,
            self.reader_event?,
            self.reader_destroy?,
        );
        // SAFETY: the host's content functions with the references it gave; a null range asks for
        // all content; the reader is closed before returning.
        unsafe {
            if available(self.content_ref, context, kind) != kARATrue {
                return None;
            }
            let reader = create(self.content_ref, context, kind, std::ptr::null());
            if reader.is_null() {
                return None;
            }
            for i in 0..count(self.content_ref, reader) {
                let p = event(self.content_ref, reader, i);
                if !p.is_null() {
                    each(p);
                }
            }
            destroy(self.content_ref, reader);
        }
        Some(())
    }

    // ----- model updates and transport -----------------------------------------------------------

    /// Reports the progress of an analysis (inside `notifyModelUpdates` only).
    pub(crate) fn analysis_progress(
        &self,
        source: ARAAudioSourceHostRef,
        state: ARAAnalysisProgressState,
        value: f32,
    ) {
        if let Some(f) = self.source_progress {
            // SAFETY: the host's function, called from inside `notifyModelUpdates`.
            unsafe { f(self.update_ref, source, state, value) };
        }
    }

    /// Reports a change of the content of a modification, in modification time.
    pub(crate) fn modification_content_changed(
        &self,
        m: ARAAudioModificationHostRef,
        range: Option<(f64, f64)>,
        flags: ARAContentUpdateFlags,
    ) {
        if let Some(f) = self.modification_changed {
            let r = range.map(|(start, duration)| ARAContentTimeRange { start, duration });
            // SAFETY: the host's function, from inside `notifyModelUpdates`; the range lives
            // for the call.
            unsafe {
                f(
                    self.update_ref,
                    m,
                    r.as_ref().map_or(std::ptr::null(), std::ptr::from_ref),
                    flags,
                )
            };
        }
    }

    /// Reports a change of the content of a playback region, in playback time.
    pub(crate) fn region_content_changed(
        &self,
        region: ARAPlaybackRegionHostRef,
        range: Option<(f64, f64)>,
        flags: ARAContentUpdateFlags,
    ) {
        if let Some(f) = self.region_changed {
            let r = range.map(|(start, duration)| ARAContentTimeRange { start, duration });
            // SAFETY: as for the modification.
            unsafe {
                f(
                    self.update_ref,
                    region,
                    r.as_ref().map_or(std::ptr::null(), std::ptr::from_ref),
                    flags,
                )
            };
        }
    }

    /// Reports a change of the private document data (an API 2.3 plug-in does).
    pub(crate) fn document_data_changed(&self) {
        if let Some(f) = self.document_changed {
            // SAFETY: the host's function, from inside `notifyModelUpdates`.
            unsafe { f(self.update_ref) };
        }
    }

    /// Asks the host to start playback.
    pub(crate) fn request_start(&self) {
        if let Some(f) = self.request_start {
            // SAFETY: the host's function; may be called from any thread but a render thread.
            unsafe { f(self.playback_ref) };
        }
    }

    /// Asks the host to stop playback.
    pub(crate) fn request_stop(&self) {
        if let Some(f) = self.request_stop {
            // SAFETY: as for the start request.
            unsafe { f(self.playback_ref) };
        }
    }
}

/// A null-terminated string as text; `None` for null.
pub(crate) fn cstr(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: the interface hands over null-terminated strings valid for the call.
    Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}
