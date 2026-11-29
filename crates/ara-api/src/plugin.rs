//! The interfaces the plug-in implements and the host calls: the document controller, the
//! factory, the renderers, the editor view and the per-instance extension.

use crate::base::*;
use crate::host::*;
use crate::model::*;
use crate::{ara_fn, implemented_struct_size};

ara_struct! {
    /// Selects what to restore from an archive and maps the ids it holds to the ids now in use
    /// (added in 2.0 final).
    ARARestoreObjectsFilter {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Restore the plug-in's document-wide data too.
        documentData: ARABool,
        /// Number of audio sources listed.
        audioSourceIDsCount: ARASize,
        /// The ids of those sources in the archive.
        audioSourceArchiveIDs: *const ARAPersistentID,
        /// The ids of the same sources in the document now.
        audioSourceCurrentIDs: *const ARAPersistentID,
        /// Number of audio modifications listed.
        audioModificationIDsCount: ARASize,
        /// The ids of those modifications in the archive.
        audioModificationArchiveIDs: *const ARAPersistentID,
        /// The ids of the same modifications in the document now.
        audioModificationCurrentIDs: *const ARAPersistentID,
    }
}
/// Smallest valid size of [`ARARestoreObjectsFilter`].
pub const kARARestoreObjectsFilterMinSize: usize =
    implemented_struct_size!(ARARestoreObjectsFilter, audioModificationCurrentIDs);

ara_struct! {
    /// Selects what to store into an archive (added in 2.0 final).
    ARAStoreObjectsFilter {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Store the plug-in's document-wide data too.
        documentData: ARABool,
        /// Number of audio sources listed.
        audioSourceRefsCount: ARASize,
        /// The sources to store.
        audioSourceRefs: *const ARAAudioSourceRef,
        /// Number of audio modifications listed.
        audioModificationRefsCount: ARASize,
        /// The modifications to store.
        audioModificationRefs: *const ARAAudioModificationRef,
    }
}
/// Smallest valid size of [`ARAStoreObjectsFilter`].
pub const kARAStoreObjectsFilterMinSize: usize =
    implemented_struct_size!(ARAStoreObjectsFilter, audioModificationRefs);

ara_struct! {
    /// One analysis algorithm a plug-in offers (added in 2.0 final).
    ARAProcessingAlgorithmProperties {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Identifier that stays the same across versions.
        persistentID: ARAPersistentID,
        /// Name to show.
        name: ARAUtf8String,
    }
}
/// Smallest valid size of [`ARAProcessingAlgorithmProperties`].
pub const kARAProcessingAlgorithmPropertiesMinSize: usize =
    implemented_struct_size!(ARAProcessingAlgorithmProperties, name);

ara_struct! {
    /// The function table of a plug-in's document controller, in header order. The host needs it
    /// to reach `storeObjectsToArchive` (this host's own rule); a member past
    /// [`kARADocumentControllerInterfaceMinSize`] may be missing and is tested with
    /// `structSize` and for null.
    ARADocumentControllerInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Destroys the controller.
        destroyDocumentController: ara_fn!((ARADocumentControllerRef)),
        /// The factory the controller came from.
        getFactory: ara_fn!((ARADocumentControllerRef) -> *const ARAFactory),
        /// Begins an edit cycle: graph changes are only valid until `endEditing`.
        beginEditing: ara_fn!((ARADocumentControllerRef)),
        /// Ends the edit cycle.
        endEditing: ara_fn!((ARADocumentControllerRef)),
        /// Lets the plug-in report what changed, through the host's model update controller.
        notifyModelUpdates: ara_fn!((ARADocumentControllerRef)),
        /// Starts restoring the whole document (deprecated in 2.0 final).
        beginRestoringDocumentFromArchive: ara_fn!((ARADocumentControllerRef, ARAArchiveReaderHostRef) -> ARABool),
        /// Finishes restoring the whole document (deprecated in 2.0 final).
        endRestoringDocumentFromArchive: ara_fn!((ARADocumentControllerRef, ARAArchiveReaderHostRef) -> ARABool),
        /// Stores the whole document (deprecated in 2.0 final).
        storeDocumentToArchive: ara_fn!((ARADocumentControllerRef, ARAArchiveWriterHostRef) -> ARABool),
        /// Updates the document's properties.
        updateDocumentProperties: ara_fn!((ARADocumentControllerRef, *const ARADocumentProperties)),
        /// Creates a musical context.
        createMusicalContext: ara_fn!((ARADocumentControllerRef, ARAMusicalContextHostRef, *const ARAMusicalContextProperties) -> ARAMusicalContextRef),
        /// Updates a musical context's properties.
        updateMusicalContextProperties: ara_fn!((ARADocumentControllerRef, ARAMusicalContextRef, *const ARAMusicalContextProperties)),
        /// The content of a musical context changed in a range.
        updateMusicalContextContent: ara_fn!((ARADocumentControllerRef, ARAMusicalContextRef, *const ARAContentTimeRange, ARAContentUpdateFlags)),
        /// Destroys a musical context.
        destroyMusicalContext: ara_fn!((ARADocumentControllerRef, ARAMusicalContextRef)),
        /// Creates an audio source.
        createAudioSource: ara_fn!((ARADocumentControllerRef, ARAAudioSourceHostRef, *const ARAAudioSourceProperties) -> ARAAudioSourceRef),
        /// Updates an audio source's properties.
        updateAudioSourceProperties: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, *const ARAAudioSourceProperties)),
        /// The samples of a source changed in a range.
        updateAudioSourceContent: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, *const ARAContentTimeRange, ARAContentUpdateFlags)),
        /// Turns the plug-in's reading of a source's samples on or off (not an edit).
        enableAudioSourceSamplesAccess: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARABool)),
        /// Marks a source as living on only in the undo history, or brings it back.
        deactivateAudioSourceForUndoHistory: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARABool)),
        /// Destroys an audio source.
        destroyAudioSource: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef)),
        /// Creates an audio modification of a source.
        createAudioModification: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARAAudioModificationHostRef, *const ARAAudioModificationProperties) -> ARAAudioModificationRef),
        /// Creates a modification as a copy of another.
        cloneAudioModification: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, ARAAudioModificationHostRef, *const ARAAudioModificationProperties) -> ARAAudioModificationRef),
        /// Updates an audio modification's properties.
        updateAudioModificationProperties: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, *const ARAAudioModificationProperties)),
        /// Marks a modification as living on only in the undo history, or brings it back.
        deactivateAudioModificationForUndoHistory: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, ARABool)),
        /// Destroys an audio modification.
        destroyAudioModification: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef)),
        /// Creates a playback region of a modification.
        createPlaybackRegion: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, ARAPlaybackRegionHostRef, *const ARAPlaybackRegionProperties) -> ARAPlaybackRegionRef),
        /// Updates a playback region's properties.
        updatePlaybackRegionProperties: ara_fn!((ARADocumentControllerRef, ARAPlaybackRegionRef, *const ARAPlaybackRegionProperties)),
        /// Destroys a playback region.
        destroyPlaybackRegion: ara_fn!((ARADocumentControllerRef, ARAPlaybackRegionRef)),
        /// Whether content of a type exists for a source.
        isAudioSourceContentAvailable: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARAContentType) -> ARABool),
        /// Whether the analysis of a source for a type is unfinished.
        isAudioSourceContentAnalysisIncomplete: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARAContentType) -> ARABool),
        /// Asks for the analysis of a source for the listed types.
        requestAudioSourceContentAnalysis: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARASize, *const ARAContentType)),
        /// The grade of a source's content of a type.
        getAudioSourceContentGrade: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARAContentType) -> ARAContentGrade),
        /// Opens a reader on a source's content.
        createAudioSourceContentReader: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARAContentType, *const ARAContentTimeRange) -> ARAContentReaderRef),
        /// Whether content of a type exists for a modification.
        isAudioModificationContentAvailable: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, ARAContentType) -> ARABool),
        /// The grade of a modification's content of a type.
        getAudioModificationContentGrade: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, ARAContentType) -> ARAContentGrade),
        /// Opens a reader on a modification's content.
        createAudioModificationContentReader: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, ARAContentType, *const ARAContentTimeRange) -> ARAContentReaderRef),
        /// Whether content of a type exists for a region.
        isPlaybackRegionContentAvailable: ara_fn!((ARADocumentControllerRef, ARAPlaybackRegionRef, ARAContentType) -> ARABool),
        /// The grade of a region's content of a type.
        getPlaybackRegionContentGrade: ara_fn!((ARADocumentControllerRef, ARAPlaybackRegionRef, ARAContentType) -> ARAContentGrade),
        /// Opens a reader on a region's content.
        createPlaybackRegionContentReader: ara_fn!((ARADocumentControllerRef, ARAPlaybackRegionRef, ARAContentType, *const ARAContentTimeRange) -> ARAContentReaderRef),
        /// The number of events a reader has.
        getContentReaderEventCount: ara_fn!((ARADocumentControllerRef, ARAContentReaderRef) -> ARAInt32),
        /// One event of a reader, valid until the next call on the reader.
        getContentReaderDataForEvent: ara_fn!((ARADocumentControllerRef, ARAContentReaderRef, ARAInt32) -> *const core::ffi::c_void),
        /// Closes a reader.
        destroyContentReader: ara_fn!((ARADocumentControllerRef, ARAContentReaderRef)),
        /// Creates a region sequence (added in 2.0 draft).
        createRegionSequence: ara_fn!((ARADocumentControllerRef, ARARegionSequenceHostRef, *const ARARegionSequenceProperties) -> ARARegionSequenceRef),
        /// Updates a region sequence's properties (added in 2.0 draft).
        updateRegionSequenceProperties: ara_fn!((ARADocumentControllerRef, ARARegionSequenceRef, *const ARARegionSequenceProperties)),
        /// Destroys a region sequence (added in 2.0 draft).
        destroyRegionSequence: ara_fn!((ARADocumentControllerRef, ARARegionSequenceRef)),
        /// The head and tail time of a region: sound the plug-in adds before and after it (added
        /// in 2.0 draft; may be called from a render thread).
        getPlaybackRegionHeadAndTailTime: ara_fn!((ARADocumentControllerRef, ARAPlaybackRegionRef, *mut ARATimeDuration, *mut ARATimeDuration)),
        /// Restores objects from an archive inside an edit cycle (added in 2.0 final).
        restoreObjectsFromArchive: ara_fn!((ARADocumentControllerRef, ARAArchiveReaderHostRef, *const ARARestoreObjectsFilter) -> ARABool),
        /// Stores objects into an archive outside an edit cycle (added in 2.0 final).
        storeObjectsToArchive: ara_fn!((ARADocumentControllerRef, ARAArchiveWriterHostRef, *const ARAStoreObjectsFilter) -> ARABool),
        /// The number of analysis algorithms (added in 2.0 final).
        getProcessingAlgorithmsCount: ara_fn!((ARADocumentControllerRef) -> ARAInt32),
        /// The properties of one algorithm (added in 2.0 final).
        getProcessingAlgorithmProperties: ara_fn!((ARADocumentControllerRef, ARAInt32) -> *const ARAProcessingAlgorithmProperties),
        /// The algorithm in use for a source (added in 2.0 final).
        getProcessingAlgorithmForAudioSource: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef) -> ARAInt32),
        /// Asks for another algorithm for a source (added in 2.0 final).
        requestProcessingAlgorithmForAudioSource: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARAInt32)),
        /// Whether the plug-in is licensed for what the host intends (added in 2.0 final).
        isLicensedForCapabilities: ara_fn!((ARADocumentControllerRef, ARABool, ARASize, *const ARAContentType, ARAPlaybackTransformationFlags) -> ARABool),
        /// Stores a source's analysis as an audio file chunk (added in 2.0 final).
        storeAudioSourceToAudioFileChunk: ara_fn!((ARADocumentControllerRef, ARAArchiveWriterHostRef, ARAAudioSourceRef, *mut ARAPersistentID, *mut ARABool) -> ARABool),
        /// Whether a modification leaves its source's signal as it is (added in 2.0 final).
        isAudioModificationPreservingAudioSourceSignal: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef) -> ARABool),
    }
}
/// Smallest valid size of [`ARADocumentControllerInterface`]: the whole of version 1.
pub const kARADocumentControllerInterfaceMinSize: usize =
    implemented_struct_size!(ARADocumentControllerInterface, destroyContentReader);

ara_struct! {
    /// A document controller as the factory returns it: its reference and its function table.
    ARADocumentControllerInstance {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// The controller.
        documentControllerRef: ARADocumentControllerRef,
        /// Its functions.
        documentControllerInterface: *const ARADocumentControllerInterface,
    }
}
/// Smallest valid size of [`ARADocumentControllerInstance`].
pub const kARADocumentControllerInstanceMinSize: usize =
    implemented_struct_size!(ARADocumentControllerInstance, documentControllerInterface);

ara_struct! {
    /// What the host gives `initializeARAWithConfiguration`.
    ARAInterfaceConfiguration {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// The generation the host will speak.
        desiredApiGeneration: ARAAPIGeneration,
        /// The address of the assert function pointer: a pointer to a function pointer, which
        /// the host keeps valid until `uninitializeARA` and which may hold null.
        assertFunctionAddress: *mut Option<ARAAssertFunction>,
    }
}
/// Smallest valid size of [`ARAInterfaceConfiguration`].
pub const kARAInterfaceConfigurationMinSize: usize =
    implemented_struct_size!(ARAInterfaceConfiguration, assertFunctionAddress);

ara_struct! {
    /// The static description of an ARA plug-in: what it supports and how to start it.
    ARAFactory {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// The lowest generation the plug-in speaks.
        lowestSupportedApiGeneration: ARAAPIGeneration,
        /// The highest generation the plug-in speaks.
        highestSupportedApiGeneration: ARAAPIGeneration,
        /// A unique, stable identifier for the plug-in.
        factoryID: ARAPersistentID,
        /// Initialises ARA in the plug-in for a configuration; counted, one call per user.
        initializeARAWithConfiguration: ara_fn!((*const ARAInterfaceConfiguration)),
        /// Undoes one initialisation.
        uninitializeARA: ara_fn!(()),
        /// The plug-in's name; equal to the name of its audio class.
        plugInName: ARAUtf8String,
        /// The maker's name.
        manufacturerName: ARAUtf8String,
        /// Where to read about the plug-in.
        informationURL: ARAUtf8String,
        /// The plug-in's version text.
        version: ARAUtf8String,
        /// Creates a document controller for a document.
        createDocumentControllerWithDocument: ara_fn!((*const ARADocumentControllerHostInstance, *const ARADocumentProperties) -> *const ARADocumentControllerInstance),
        /// The id the plug-in writes in its archives.
        documentArchiveID: ARAPersistentID,
        /// How many older archive ids the plug-in can still read.
        compatibleDocumentArchiveIDsCount: ARASize,
        /// Those ids.
        compatibleDocumentArchiveIDs: *const ARAPersistentID,
        /// How many content types the plug-in can analyse.
        analyzeableContentTypesCount: ARASize,
        /// Those types.
        analyzeableContentTypes: *const ARAContentType,
        /// The playback transformations the plug-in supports, as flags.
        supportedPlaybackTransformationFlags: ARAPlaybackTransformationFlags,
        /// Whether the plug-in can store audio file chunks (added in 2.0 final).
        supportsStoringAudioFileChunks: ARABool,
    }
}
/// Smallest valid size of [`ARAFactory`].
pub const kARAFactoryMinSize: usize =
    implemented_struct_size!(ARAFactory, supportedPlaybackTransformationFlags);

/// The jobs an instance of the plug-in may be given, as bit flags.
pub type ARAPlugInInstanceRoleFlags = ARAInt32;
/// Renders the playback of the regions it is given.
pub const kARAPlaybackRendererRole: ARAPlugInInstanceRoleFlags = 1 << 0;
/// Renders previews (audition) while editing.
pub const kARAEditorRendererRole: ARAPlugInInstanceRoleFlags = 1 << 1;
/// Is the editor's view: shows the selection and the window.
pub const kARAEditorViewRole: ARAPlugInInstanceRoleFlags = 1 << 2;

ara_struct! {
    /// The functions of a playback renderer (added in 2.0 draft).
    ARAPlaybackRendererInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Adds a region to render; only while the instance is not active.
        addPlaybackRegion: ara_fn!((ARAPlaybackRendererRef, ARAPlaybackRegionRef)),
        /// Removes a region.
        removePlaybackRegion: ara_fn!((ARAPlaybackRendererRef, ARAPlaybackRegionRef)),
    }
}
/// Smallest valid size of [`ARAPlaybackRendererInterface`].
pub const kARAPlaybackRendererInterfaceMinSize: usize =
    implemented_struct_size!(ARAPlaybackRendererInterface, removePlaybackRegion);

ara_struct! {
    /// The functions of an editor renderer (added in 2.0 draft).
    ARAEditorRendererInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Adds a region to preview.
        addPlaybackRegion: ara_fn!((ARAEditorRendererRef, ARAPlaybackRegionRef)),
        /// Removes a region.
        removePlaybackRegion: ara_fn!((ARAEditorRendererRef, ARAPlaybackRegionRef)),
        /// Adds a region sequence to preview (a host uses regions or sequences, not both).
        addRegionSequence: ara_fn!((ARAEditorRendererRef, ARARegionSequenceRef)),
        /// Removes a region sequence.
        removeRegionSequence: ara_fn!((ARAEditorRendererRef, ARARegionSequenceRef)),
    }
}
/// Smallest valid size of [`ARAEditorRendererInterface`].
pub const kARAEditorRendererInterfaceMinSize: usize =
    implemented_struct_size!(ARAEditorRendererInterface, removeRegionSequence);

ara_struct! {
    /// What the host has selected, ordered by importance with the focused object first.
    ARAViewSelection {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Number of selected regions.
        playbackRegionRefsCount: ARASize,
        /// The selected regions.
        playbackRegionRefs: *const ARAPlaybackRegionRef,
        /// Number of selected sequences.
        regionSequenceRefsCount: ARASize,
        /// The selected sequences.
        regionSequenceRefs: *const ARARegionSequenceRef,
        /// A selected time range, or null for an object selection.
        timeRange: *const ARAContentTimeRange,
    }
}
/// Smallest valid size of [`ARAViewSelection`].
pub const kARAViewSelectionMinSize: usize = implemented_struct_size!(ARAViewSelection, timeRange);

ara_struct! {
    /// The functions of an editor view (added in 2.0 draft).
    ARAEditorViewInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Replaces the selection (an empty one is valid).
        notifySelection: ara_fn!((ARAEditorViewRef, *const ARAViewSelection)),
        /// Says which region sequences the host hides.
        notifyHideRegionSequences: ara_fn!((ARAEditorViewRef, ARASize, *const ARARegionSequenceRef)),
    }
}
/// Smallest valid size of [`ARAEditorViewInterface`].
pub const kARAEditorViewInterfaceMinSize: usize =
    implemented_struct_size!(ARAEditorViewInterface, notifyHideRegionSequences);

ara_struct! {
    /// The functions of the first generation's per-instance extension (deprecated in 2.0 draft).
    ARAPlugInExtensionInterface {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Sets the one region an instance plays.
        setPlaybackRegion: ara_fn!((ARAPlugInExtensionRef, ARAPlaybackRegionRef)),
        /// Removes it.
        removePlaybackRegion: ara_fn!((ARAPlugInExtensionRef, ARAPlaybackRegionRef)),
    }
}
/// Smallest valid size of [`ARAPlugInExtensionInterface`].
pub const kARAPlugInExtensionInterfaceMinSize: usize =
    implemented_struct_size!(ARAPlugInExtensionInterface, removePlaybackRegion);

ara_struct! {
    /// What binding an instance to a document controller returns: one reference and one table
    /// per role the instance was given. A role that was not given must be null.
    ARAPlugInExtensionInstance {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// First generation's extension (deprecated in 2.0 draft).
        plugInExtensionRef: ARAPlugInExtensionRef,
        /// Its functions (deprecated in 2.0 draft).
        plugInExtensionInterface: *const ARAPlugInExtensionInterface,
        /// The playback renderer.
        playbackRendererRef: ARAPlaybackRendererRef,
        /// Its functions.
        playbackRendererInterface: *const ARAPlaybackRendererInterface,
        /// The editor renderer.
        editorRendererRef: ARAEditorRendererRef,
        /// Its functions.
        editorRendererInterface: *const ARAEditorRendererInterface,
        /// The editor view.
        editorViewRef: ARAEditorViewRef,
        /// Its functions.
        editorViewInterface: *const ARAEditorViewInterface,
    }
}
/// Smallest valid size of [`ARAPlugInExtensionInstance`]: only the first generation's part.
pub const kARAPlugInExtensionInstanceMinSize: usize =
    implemented_struct_size!(ARAPlugInExtensionInstance, plugInExtensionInterface);
