//! The interfaces the host implements and the plug-in calls.

use crate::base::*;
use crate::model::*;
use crate::{ara_fn, implemented_struct_size};
use core::ffi::c_void;

ara_struct! {
    /// How the plug-in reads the samples of the host's audio sources. Every function is required.
    ARAAudioAccessControllerInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Opens a reader on a source; the flag asks for 64-bit float samples.
        createAudioReaderForSource: ara_fn!((ARAAudioAccessControllerHostRef, ARAAudioSourceHostRef, ARABool) -> ARAAudioReaderHostRef),
        /// Reads `count` frames from a position into one buffer per channel; false on failure.
        readAudioSamples: ara_fn!((ARAAudioAccessControllerHostRef, ARAAudioReaderHostRef, ARASamplePosition, ARASampleCount, *const *mut c_void) -> ARABool),
        /// Closes a reader.
        destroyAudioReader: ara_fn!((ARAAudioAccessControllerHostRef, ARAAudioReaderHostRef)),
    }
}
/// Smallest valid size of [`ARAAudioAccessControllerInterface`].
pub const kARAAudioAccessControllerInterfaceMinSize: usize =
    implemented_struct_size!(ARAAudioAccessControllerInterface, destroyAudioReader);

ara_struct! {
    /// How the plug-in reads and writes the archive bytes the host keeps for it.
    ARAArchivingControllerInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// The number of bytes of an archive being read.
        getArchiveSize: ara_fn!((ARAArchivingControllerHostRef, ARAArchiveReaderHostRef) -> ARASize),
        /// Reads `length` bytes from `position`; false on failure.
        readBytesFromArchive: ara_fn!((ARAArchivingControllerHostRef, ARAArchiveReaderHostRef, ARASize, ARASize, *mut ARAByte) -> ARABool),
        /// Writes `length` bytes at `position`; false on failure.
        writeBytesToArchive: ara_fn!((ARAArchivingControllerHostRef, ARAArchiveWriterHostRef, ARASize, ARASize, *const ARAByte) -> ARABool),
        /// Progress of storing, from 0 to 1.
        notifyDocumentArchivingProgress: ara_fn!((ARAArchivingControllerHostRef, f32)),
        /// Progress of restoring, from 0 to 1.
        notifyDocumentUnarchivingProgress: ara_fn!((ARAArchivingControllerHostRef, f32)),
        /// The archive id stored with an archive being read (added in 2.0 final).
        getDocumentArchiveID: ara_fn!((ARAArchivingControllerHostRef, ARAArchiveReaderHostRef) -> ARAPersistentID),
    }
}
/// Smallest valid size of [`ARAArchivingControllerInterface`].
pub const kARAArchivingControllerInterfaceMinSize: usize = implemented_struct_size!(
    ARAArchivingControllerInterface,
    notifyDocumentUnarchivingProgress
);

ara_struct! {
    /// How the plug-in reads content (tempo, bars, ...) the host has. The interface as a whole is
    /// optional for a host.
    ARAContentAccessControllerInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Whether a musical context has content of a type.
        isMusicalContextContentAvailable: ara_fn!((ARAContentAccessControllerHostRef, ARAMusicalContextHostRef, ARAContentType) -> ARABool),
        /// The grade of that content.
        getMusicalContextContentGrade: ara_fn!((ARAContentAccessControllerHostRef, ARAMusicalContextHostRef, ARAContentType) -> ARAContentGrade),
        /// Opens a reader on that content over a time range (or all of it when null).
        createMusicalContextContentReader: ara_fn!((ARAContentAccessControllerHostRef, ARAMusicalContextHostRef, ARAContentType, *const ARAContentTimeRange) -> ARAContentReaderHostRef),
        /// Whether an audio source has content of a type.
        isAudioSourceContentAvailable: ara_fn!((ARAContentAccessControllerHostRef, ARAAudioSourceHostRef, ARAContentType) -> ARABool),
        /// The grade of that content.
        getAudioSourceContentGrade: ara_fn!((ARAContentAccessControllerHostRef, ARAAudioSourceHostRef, ARAContentType) -> ARAContentGrade),
        /// Opens a reader on that content.
        createAudioSourceContentReader: ara_fn!((ARAContentAccessControllerHostRef, ARAAudioSourceHostRef, ARAContentType, *const ARAContentTimeRange) -> ARAContentReaderHostRef),
        /// The number of events a reader has.
        getContentReaderEventCount: ara_fn!((ARAContentAccessControllerHostRef, ARAContentReaderHostRef) -> ARAInt32),
        /// One event of a reader, valid until the next call on the reader.
        getContentReaderDataForEvent: ara_fn!((ARAContentAccessControllerHostRef, ARAContentReaderHostRef, ARAInt32) -> *const c_void),
        /// Closes a reader.
        destroyContentReader: ara_fn!((ARAContentAccessControllerHostRef, ARAContentReaderHostRef)),
    }
}
/// Smallest valid size of [`ARAContentAccessControllerInterface`].
pub const kARAContentAccessControllerInterfaceMinSize: usize =
    implemented_struct_size!(ARAContentAccessControllerInterface, destroyContentReader);

/// The stage of an analysis a progress notice reports.
pub type ARAAnalysisProgressState = ARAInt32;
/// The analysis began.
pub const kARAAnalysisProgressStarted: ARAAnalysisProgressState = 0;
/// The analysis is under way; the value is its progress.
pub const kARAAnalysisProgressUpdated: ARAAnalysisProgressState = 1;
/// The analysis is done.
pub const kARAAnalysisProgressCompleted: ARAAnalysisProgressState = 2;

ara_struct! {
    /// How the plug-in tells the host that its model changed. Optional for a host; the functions
    /// may only be called from inside the host's `notifyModelUpdates` call.
    ARAModelUpdateControllerInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Progress of the analysis of a source.
        notifyAudioSourceAnalysisProgress: ara_fn!((ARAModelUpdateControllerHostRef, ARAAudioSourceHostRef, ARAAnalysisProgressState, f32)),
        /// The content of a source changed in a range (null for all of it).
        notifyAudioSourceContentChanged: ara_fn!((ARAModelUpdateControllerHostRef, ARAAudioSourceHostRef, *const ARAContentTimeRange, ARAContentUpdateFlags)),
        /// The content of a modification changed in a range (null for all of it).
        notifyAudioModificationContentChanged: ara_fn!((ARAModelUpdateControllerHostRef, ARAAudioModificationHostRef, *const ARAContentTimeRange, ARAContentUpdateFlags)),
        /// The content of a region changed in a range of playback time (added in 2.0 draft).
        notifyPlaybackRegionContentChanged: ara_fn!((ARAModelUpdateControllerHostRef, ARAPlaybackRegionHostRef, *const ARAContentTimeRange, ARAContentUpdateFlags)),
        /// The plug-in's private document data changed (added in 2.3 final).
        notifyDocumentDataChanged: ara_fn!((ARAModelUpdateControllerHostRef)),
    }
}
/// Smallest valid size of [`ARAModelUpdateControllerInterface`].
pub const kARAModelUpdateControllerInterfaceMinSize: usize = implemented_struct_size!(
    ARAModelUpdateControllerInterface,
    notifyAudioModificationContentChanged
);

ara_struct! {
    /// How the plug-in asks the host to move the transport. Optional for a host, which may
    /// ignore or delay a request; never called from a render thread.
    ARAPlaybackControllerInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Start playing.
        requestStartPlayback: ara_fn!((ARAPlaybackControllerHostRef)),
        /// Stop playing.
        requestStopPlayback: ara_fn!((ARAPlaybackControllerHostRef)),
        /// Move to a position in seconds.
        requestSetPlaybackPosition: ara_fn!((ARAPlaybackControllerHostRef, ARATimePosition)),
        /// Set the cycle range.
        requestSetCycleRange: ara_fn!((ARAPlaybackControllerHostRef, ARATimePosition, ARATimeDuration)),
        /// Turn the cycle on or off.
        requestEnableCycle: ara_fn!((ARAPlaybackControllerHostRef, ARABool)),
    }
}
/// Smallest valid size of [`ARAPlaybackControllerInterface`].
pub const kARAPlaybackControllerInterfaceMinSize: usize =
    implemented_struct_size!(ARAPlaybackControllerInterface, requestEnableCycle);

ara_struct! {
    /// Everything the host gives the plug-in when it creates a document controller: five
    /// controllers, each as a host reference and an interface table.
    ARADocumentControllerHostInstance {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// The host's audio access controller.
        audioAccessControllerHostRef: ARAAudioAccessControllerHostRef,
        /// Its interface.
        audioAccessControllerInterface: *const ARAAudioAccessControllerInterface,
        /// The host's archiving controller.
        archivingControllerHostRef: ARAArchivingControllerHostRef,
        /// Its interface.
        archivingControllerInterface: *const ARAArchivingControllerInterface,
        /// The host's content access controller.
        contentAccessControllerHostRef: ARAContentAccessControllerHostRef,
        /// Its interface.
        contentAccessControllerInterface: *const ARAContentAccessControllerInterface,
        /// The host's model update controller.
        modelUpdateControllerHostRef: ARAModelUpdateControllerHostRef,
        /// Its interface.
        modelUpdateControllerInterface: *const ARAModelUpdateControllerInterface,
        /// The host's playback controller.
        playbackControllerHostRef: ARAPlaybackControllerHostRef,
        /// Its interface.
        playbackControllerInterface: *const ARAPlaybackControllerInterface,
    }
}
/// Smallest valid size of [`ARADocumentControllerHostInstance`].
pub const kARADocumentControllerHostInstanceMinSize: usize = implemented_struct_size!(
    ARADocumentControllerHostInstance,
    playbackControllerInterface
);
