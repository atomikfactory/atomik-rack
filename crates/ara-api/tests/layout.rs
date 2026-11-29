//! Layout of every struct of the interface, pinned as data.
//!
//! The tables below were measured once, from the interface's C declarations compiled for x86-64
//! (the one-byte packing) and derived for 64-bit ARM (natural alignment, the same member sizes).
//! They are typed in here: nothing in the repository reads or builds the C sources. A test that
//! fails on a platform means the Rust translation (or, for the ARM table, the derivation) is
//! wrong, and the table says by how much.
//!
//! Each row is `(member, offset, size, generation)`; the generation text is empty for a member of
//! the first version, `+gen` for a member a later generation added and `deprecated gen` for one
//! that stays in the struct and is no longer used.

#![allow(non_upper_case_globals, non_snake_case, dead_code)]

use atomik_ara_api::*;
use core::mem::{offset_of, size_of};

/// One struct of a table.
struct StructRow {
    name: &'static str,
    size: usize,
    members: &'static [(&'static str, usize, usize, &'static str)],
}

/// `(constant name, value)` of the MinSize constants.
type MinSizes = &'static [(&'static str, usize)];

/// One struct as the compiler sees it: size and `(member, offset, size)`.
struct Seen {
    name: &'static str,
    size: usize,
    members: Vec<(&'static str, usize, usize)>,
}

macro_rules! observe {
    ($t:ident { $($m:ident),* $(,)? }) => {
        Seen {
            name: stringify!($t),
            size: size_of::<$t>(),
            members: vec![ $( (stringify!($m), offset_of!($t, $m), size_of_member(|s: &$t| s.$m)) ),* ],
        }
    };
}

/// Every struct of the crate, with its members in header order.
fn observed() -> Vec<Seen> {
    vec![
        observe!(ARAColor { r, g, b }),
        observe!(ARADocumentProperties { structSize, name }),
        observe!(ARAMusicalContextProperties {
            structSize,
            name,
            orderIndex,
            color
        }),
        observe!(ARARegionSequenceProperties {
            structSize,
            name,
            orderIndex,
            musicalContextRef,
            color
        }),
        observe!(ARAAudioSourceProperties {
            structSize,
            name,
            persistentID,
            sampleCount,
            sampleRate,
            channelCount,
            merits64BitSamples,
            channelArrangementDataType,
            channelArrangement
        }),
        observe!(ARAAudioModificationProperties {
            structSize,
            name,
            persistentID
        }),
        observe!(ARAPlaybackRegionProperties {
            structSize,
            transformationFlags,
            startInModificationTime,
            durationInModificationTime,
            startInPlaybackTime,
            durationInPlaybackTime,
            musicalContextRef,
            regionSequenceRef,
            name,
            color
        }),
        observe!(ARAContentTimeRange { start, duration }),
        observe!(ARAContentTempoEntry {
            timePosition,
            quarterPosition
        }),
        observe!(ARAContentBarSignature {
            numerator,
            denominator,
            position
        }),
        observe!(ARAContentNote {
            frequency,
            pitchNumber,
            volume,
            startPosition,
            attackDuration,
            noteDuration,
            signalDuration
        }),
        observe!(ARAContentTuning {
            concertPitchFrequency,
            root,
            tunings,
            name
        }),
        observe!(ARAContentKeySignature {
            root,
            intervals,
            name,
            position
        }),
        observe!(ARAContentChord {
            root,
            bass,
            intervals,
            name,
            position
        }),
        observe!(ARAAudioAccessControllerInterface {
            structSize,
            createAudioReaderForSource,
            readAudioSamples,
            destroyAudioReader
        }),
        observe!(ARAArchivingControllerInterface {
            structSize,
            getArchiveSize,
            readBytesFromArchive,
            writeBytesToArchive,
            notifyDocumentArchivingProgress,
            notifyDocumentUnarchivingProgress,
            getDocumentArchiveID
        }),
        observe!(ARAContentAccessControllerInterface {
            structSize,
            isMusicalContextContentAvailable,
            getMusicalContextContentGrade,
            createMusicalContextContentReader,
            isAudioSourceContentAvailable,
            getAudioSourceContentGrade,
            createAudioSourceContentReader,
            getContentReaderEventCount,
            getContentReaderDataForEvent,
            destroyContentReader
        }),
        observe!(ARAModelUpdateControllerInterface {
            structSize,
            notifyAudioSourceAnalysisProgress,
            notifyAudioSourceContentChanged,
            notifyAudioModificationContentChanged,
            notifyPlaybackRegionContentChanged,
            notifyDocumentDataChanged
        }),
        observe!(ARAPlaybackControllerInterface {
            structSize,
            requestStartPlayback,
            requestStopPlayback,
            requestSetPlaybackPosition,
            requestSetCycleRange,
            requestEnableCycle
        }),
        observe!(ARADocumentControllerHostInstance {
            structSize,
            audioAccessControllerHostRef,
            audioAccessControllerInterface,
            archivingControllerHostRef,
            archivingControllerInterface,
            contentAccessControllerHostRef,
            contentAccessControllerInterface,
            modelUpdateControllerHostRef,
            modelUpdateControllerInterface,
            playbackControllerHostRef,
            playbackControllerInterface
        }),
        observe!(ARARestoreObjectsFilter {
            structSize,
            documentData,
            audioSourceIDsCount,
            audioSourceArchiveIDs,
            audioSourceCurrentIDs,
            audioModificationIDsCount,
            audioModificationArchiveIDs,
            audioModificationCurrentIDs
        }),
        observe!(ARAStoreObjectsFilter {
            structSize,
            documentData,
            audioSourceRefsCount,
            audioSourceRefs,
            audioModificationRefsCount,
            audioModificationRefs
        }),
        observe!(ARAProcessingAlgorithmProperties {
            structSize,
            persistentID,
            name
        }),
        observe!(ARADocumentControllerInterface {
            structSize,
            destroyDocumentController,
            getFactory,
            beginEditing,
            endEditing,
            notifyModelUpdates,
            beginRestoringDocumentFromArchive,
            endRestoringDocumentFromArchive,
            storeDocumentToArchive,
            updateDocumentProperties,
            createMusicalContext,
            updateMusicalContextProperties,
            updateMusicalContextContent,
            destroyMusicalContext,
            createAudioSource,
            updateAudioSourceProperties,
            updateAudioSourceContent,
            enableAudioSourceSamplesAccess,
            deactivateAudioSourceForUndoHistory,
            destroyAudioSource,
            createAudioModification,
            cloneAudioModification,
            updateAudioModificationProperties,
            deactivateAudioModificationForUndoHistory,
            destroyAudioModification,
            createPlaybackRegion,
            updatePlaybackRegionProperties,
            destroyPlaybackRegion,
            isAudioSourceContentAvailable,
            isAudioSourceContentAnalysisIncomplete,
            requestAudioSourceContentAnalysis,
            getAudioSourceContentGrade,
            createAudioSourceContentReader,
            isAudioModificationContentAvailable,
            getAudioModificationContentGrade,
            createAudioModificationContentReader,
            isPlaybackRegionContentAvailable,
            getPlaybackRegionContentGrade,
            createPlaybackRegionContentReader,
            getContentReaderEventCount,
            getContentReaderDataForEvent,
            destroyContentReader,
            createRegionSequence,
            updateRegionSequenceProperties,
            destroyRegionSequence,
            getPlaybackRegionHeadAndTailTime,
            restoreObjectsFromArchive,
            storeObjectsToArchive,
            getProcessingAlgorithmsCount,
            getProcessingAlgorithmProperties,
            getProcessingAlgorithmForAudioSource,
            requestProcessingAlgorithmForAudioSource,
            isLicensedForCapabilities,
            storeAudioSourceToAudioFileChunk,
            isAudioModificationPreservingAudioSourceSignal
        }),
        observe!(ARADocumentControllerInstance {
            structSize,
            documentControllerRef,
            documentControllerInterface
        }),
        observe!(ARAInterfaceConfiguration {
            structSize,
            desiredApiGeneration,
            assertFunctionAddress
        }),
        observe!(ARAFactory {
            structSize,
            lowestSupportedApiGeneration,
            highestSupportedApiGeneration,
            factoryID,
            initializeARAWithConfiguration,
            uninitializeARA,
            plugInName,
            manufacturerName,
            informationURL,
            version,
            createDocumentControllerWithDocument,
            documentArchiveID,
            compatibleDocumentArchiveIDsCount,
            compatibleDocumentArchiveIDs,
            analyzeableContentTypesCount,
            analyzeableContentTypes,
            supportedPlaybackTransformationFlags,
            supportsStoringAudioFileChunks
        }),
        observe!(ARAPlaybackRendererInterface {
            structSize,
            addPlaybackRegion,
            removePlaybackRegion
        }),
        observe!(ARAEditorRendererInterface {
            structSize,
            addPlaybackRegion,
            removePlaybackRegion,
            addRegionSequence,
            removeRegionSequence
        }),
        observe!(ARAViewSelection {
            structSize,
            playbackRegionRefsCount,
            playbackRegionRefs,
            regionSequenceRefsCount,
            regionSequenceRefs,
            timeRange
        }),
        observe!(ARAEditorViewInterface {
            structSize,
            notifySelection,
            notifyHideRegionSequences
        }),
        observe!(ARAPlugInExtensionInterface {
            structSize,
            setPlaybackRegion,
            removePlaybackRegion
        }),
        observe!(ARAPlugInExtensionInstance {
            structSize,
            plugInExtensionRef,
            plugInExtensionInterface,
            playbackRendererRef,
            playbackRendererInterface,
            editorRendererRef,
            editorRendererInterface,
            editorViewRef,
            editorViewInterface
        }),
    ]
}

// ----- the tables -----------------------------------------------------------------------------------

/// X64 x86-64 with one-byte packing
const X64: &[StructRow] = &[
    StructRow {
        name: "ARAColor",
        size: 12,
        members: &[("r", 0, 4, ""), ("g", 4, 4, ""), ("b", 8, 4, "")],
    },
    StructRow {
        name: "ARADocumentProperties",
        size: 16,
        members: &[("structSize", 0, 8, ""), ("name", 8, 8, "")],
    },
    StructRow {
        name: "ARAMusicalContextProperties",
        size: 28,
        members: &[
            ("structSize", 0, 8, ""),
            ("name", 8, 8, "+2_0_Draft"),
            ("orderIndex", 16, 4, "+2_0_Draft"),
            ("color", 20, 8, "+2_0_Draft"),
        ],
    },
    StructRow {
        name: "ARARegionSequenceProperties",
        size: 36,
        members: &[
            ("structSize", 0, 8, ""),
            ("name", 8, 8, ""),
            ("orderIndex", 16, 4, ""),
            ("musicalContextRef", 20, 8, ""),
            ("color", 28, 8, "+2_0_Draft"),
        ],
    },
    StructRow {
        name: "ARAAudioSourceProperties",
        size: 60,
        members: &[
            ("structSize", 0, 8, ""),
            ("name", 8, 8, ""),
            ("persistentID", 16, 8, ""),
            ("sampleCount", 24, 8, ""),
            ("sampleRate", 32, 8, ""),
            ("channelCount", 40, 4, ""),
            ("merits64BitSamples", 44, 4, ""),
            ("channelArrangementDataType", 48, 4, "+2_0_Final"),
            ("channelArrangement", 52, 8, "+2_0_Final"),
        ],
    },
    StructRow {
        name: "ARAAudioModificationProperties",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("name", 8, 8, ""),
            ("persistentID", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAPlaybackRegionProperties",
        size: 76,
        members: &[
            ("structSize", 0, 8, ""),
            ("transformationFlags", 8, 4, ""),
            ("startInModificationTime", 12, 8, ""),
            ("durationInModificationTime", 20, 8, ""),
            ("startInPlaybackTime", 28, 8, ""),
            ("durationInPlaybackTime", 36, 8, ""),
            ("musicalContextRef", 44, 8, "deprecated 2_0_Draft"),
            ("regionSequenceRef", 52, 8, "+2_0_Draft"),
            ("name", 60, 8, "+2_0_Draft"),
            ("color", 68, 8, "+2_0_Draft"),
        ],
    },
    StructRow {
        name: "ARAContentTimeRange",
        size: 16,
        members: &[("start", 0, 8, ""), ("duration", 8, 8, "")],
    },
    StructRow {
        name: "ARAContentTempoEntry",
        size: 16,
        members: &[("timePosition", 0, 8, ""), ("quarterPosition", 8, 8, "")],
    },
    StructRow {
        name: "ARAContentBarSignature",
        size: 16,
        members: &[
            ("numerator", 0, 4, ""),
            ("denominator", 4, 4, ""),
            ("position", 8, 8, ""),
        ],
    },
    StructRow {
        name: "ARAContentNote",
        size: 44,
        members: &[
            ("frequency", 0, 4, ""),
            ("pitchNumber", 4, 4, ""),
            ("volume", 8, 4, ""),
            ("startPosition", 12, 8, ""),
            ("attackDuration", 20, 8, ""),
            ("noteDuration", 28, 8, ""),
            ("signalDuration", 36, 8, ""),
        ],
    },
    StructRow {
        name: "ARAContentTuning",
        size: 64,
        members: &[
            ("concertPitchFrequency", 0, 4, ""),
            ("root", 4, 4, ""),
            ("tunings", 8, 48, ""),
            ("name", 56, 8, ""),
        ],
    },
    StructRow {
        name: "ARAContentKeySignature",
        size: 32,
        members: &[
            ("root", 0, 4, ""),
            ("intervals", 4, 12, ""),
            ("name", 16, 8, ""),
            ("position", 24, 8, ""),
        ],
    },
    StructRow {
        name: "ARAContentChord",
        size: 36,
        members: &[
            ("root", 0, 4, ""),
            ("bass", 4, 4, ""),
            ("intervals", 8, 12, ""),
            ("name", 20, 8, ""),
            ("position", 28, 8, ""),
        ],
    },
    StructRow {
        name: "ARAAudioAccessControllerInterface",
        size: 32,
        members: &[
            ("structSize", 0, 8, ""),
            ("createAudioReaderForSource", 8, 8, ""),
            ("readAudioSamples", 16, 8, ""),
            ("destroyAudioReader", 24, 8, ""),
        ],
    },
    StructRow {
        name: "ARAArchivingControllerInterface",
        size: 56,
        members: &[
            ("structSize", 0, 8, ""),
            ("getArchiveSize", 8, 8, ""),
            ("readBytesFromArchive", 16, 8, ""),
            ("writeBytesToArchive", 24, 8, ""),
            ("notifyDocumentArchivingProgress", 32, 8, ""),
            ("notifyDocumentUnarchivingProgress", 40, 8, ""),
            ("getDocumentArchiveID", 48, 8, "+2_0_Final"),
        ],
    },
    StructRow {
        name: "ARAContentAccessControllerInterface",
        size: 80,
        members: &[
            ("structSize", 0, 8, ""),
            ("isMusicalContextContentAvailable", 8, 8, ""),
            ("getMusicalContextContentGrade", 16, 8, ""),
            ("createMusicalContextContentReader", 24, 8, ""),
            ("isAudioSourceContentAvailable", 32, 8, ""),
            ("getAudioSourceContentGrade", 40, 8, ""),
            ("createAudioSourceContentReader", 48, 8, ""),
            ("getContentReaderEventCount", 56, 8, ""),
            ("getContentReaderDataForEvent", 64, 8, ""),
            ("destroyContentReader", 72, 8, ""),
        ],
    },
    StructRow {
        name: "ARAModelUpdateControllerInterface",
        size: 48,
        members: &[
            ("structSize", 0, 8, ""),
            ("notifyAudioSourceAnalysisProgress", 8, 8, ""),
            ("notifyAudioSourceContentChanged", 16, 8, ""),
            ("notifyAudioModificationContentChanged", 24, 8, ""),
            ("notifyPlaybackRegionContentChanged", 32, 8, "+2_0_Draft"),
            ("notifyDocumentDataChanged", 40, 8, "+2_3_Final"),
        ],
    },
    StructRow {
        name: "ARAPlaybackControllerInterface",
        size: 48,
        members: &[
            ("structSize", 0, 8, ""),
            ("requestStartPlayback", 8, 8, ""),
            ("requestStopPlayback", 16, 8, ""),
            ("requestSetPlaybackPosition", 24, 8, ""),
            ("requestSetCycleRange", 32, 8, ""),
            ("requestEnableCycle", 40, 8, ""),
        ],
    },
    StructRow {
        name: "ARADocumentControllerHostInstance",
        size: 88,
        members: &[
            ("structSize", 0, 8, ""),
            ("audioAccessControllerHostRef", 8, 8, ""),
            ("audioAccessControllerInterface", 16, 8, ""),
            ("archivingControllerHostRef", 24, 8, ""),
            ("archivingControllerInterface", 32, 8, ""),
            ("contentAccessControllerHostRef", 40, 8, ""),
            ("contentAccessControllerInterface", 48, 8, ""),
            ("modelUpdateControllerHostRef", 56, 8, ""),
            ("modelUpdateControllerInterface", 64, 8, ""),
            ("playbackControllerHostRef", 72, 8, ""),
            ("playbackControllerInterface", 80, 8, ""),
        ],
    },
    StructRow {
        name: "ARARestoreObjectsFilter",
        size: 60,
        members: &[
            ("structSize", 0, 8, ""),
            ("documentData", 8, 4, ""),
            ("audioSourceIDsCount", 12, 8, ""),
            ("audioSourceArchiveIDs", 20, 8, ""),
            ("audioSourceCurrentIDs", 28, 8, ""),
            ("audioModificationIDsCount", 36, 8, ""),
            ("audioModificationArchiveIDs", 44, 8, ""),
            ("audioModificationCurrentIDs", 52, 8, ""),
        ],
    },
    StructRow {
        name: "ARAStoreObjectsFilter",
        size: 44,
        members: &[
            ("structSize", 0, 8, ""),
            ("documentData", 8, 4, ""),
            ("audioSourceRefsCount", 12, 8, ""),
            ("audioSourceRefs", 20, 8, ""),
            ("audioModificationRefsCount", 28, 8, ""),
            ("audioModificationRefs", 36, 8, ""),
        ],
    },
    StructRow {
        name: "ARAProcessingAlgorithmProperties",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("persistentID", 8, 8, ""),
            ("name", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARADocumentControllerInterface",
        size: 440,
        members: &[
            ("structSize", 0, 8, ""),
            ("destroyDocumentController", 8, 8, ""),
            ("getFactory", 16, 8, ""),
            ("beginEditing", 24, 8, ""),
            ("endEditing", 32, 8, ""),
            ("notifyModelUpdates", 40, 8, ""),
            (
                "beginRestoringDocumentFromArchive",
                48,
                8,
                "deprecated 2_0_Final",
            ),
            (
                "endRestoringDocumentFromArchive",
                56,
                8,
                "deprecated 2_0_Final",
            ),
            ("storeDocumentToArchive", 64, 8, "deprecated 2_0_Final"),
            ("updateDocumentProperties", 72, 8, ""),
            ("createMusicalContext", 80, 8, ""),
            ("updateMusicalContextProperties", 88, 8, ""),
            ("updateMusicalContextContent", 96, 8, ""),
            ("destroyMusicalContext", 104, 8, ""),
            ("createAudioSource", 112, 8, ""),
            ("updateAudioSourceProperties", 120, 8, ""),
            ("updateAudioSourceContent", 128, 8, ""),
            ("enableAudioSourceSamplesAccess", 136, 8, ""),
            ("deactivateAudioSourceForUndoHistory", 144, 8, ""),
            ("destroyAudioSource", 152, 8, ""),
            ("createAudioModification", 160, 8, ""),
            ("cloneAudioModification", 168, 8, ""),
            ("updateAudioModificationProperties", 176, 8, ""),
            ("deactivateAudioModificationForUndoHistory", 184, 8, ""),
            ("destroyAudioModification", 192, 8, ""),
            ("createPlaybackRegion", 200, 8, ""),
            ("updatePlaybackRegionProperties", 208, 8, ""),
            ("destroyPlaybackRegion", 216, 8, ""),
            ("isAudioSourceContentAvailable", 224, 8, ""),
            ("isAudioSourceContentAnalysisIncomplete", 232, 8, ""),
            ("requestAudioSourceContentAnalysis", 240, 8, ""),
            ("getAudioSourceContentGrade", 248, 8, ""),
            ("createAudioSourceContentReader", 256, 8, ""),
            ("isAudioModificationContentAvailable", 264, 8, ""),
            ("getAudioModificationContentGrade", 272, 8, ""),
            ("createAudioModificationContentReader", 280, 8, ""),
            ("isPlaybackRegionContentAvailable", 288, 8, ""),
            ("getPlaybackRegionContentGrade", 296, 8, ""),
            ("createPlaybackRegionContentReader", 304, 8, ""),
            ("getContentReaderEventCount", 312, 8, ""),
            ("getContentReaderDataForEvent", 320, 8, ""),
            ("destroyContentReader", 328, 8, ""),
            ("createRegionSequence", 336, 8, "+2_0_Draft"),
            ("updateRegionSequenceProperties", 344, 8, "+2_0_Draft"),
            ("destroyRegionSequence", 352, 8, "+2_0_Draft"),
            ("getPlaybackRegionHeadAndTailTime", 360, 8, "+2_0_Draft"),
            ("restoreObjectsFromArchive", 368, 8, "+2_0_Final"),
            ("storeObjectsToArchive", 376, 8, "+2_0_Final"),
            ("getProcessingAlgorithmsCount", 384, 8, "+2_0_Final"),
            ("getProcessingAlgorithmProperties", 392, 8, "+2_0_Final"),
            ("getProcessingAlgorithmForAudioSource", 400, 8, "+2_0_Final"),
            (
                "requestProcessingAlgorithmForAudioSource",
                408,
                8,
                "+2_0_Final",
            ),
            ("isLicensedForCapabilities", 416, 8, "+2_0_Final"),
            ("storeAudioSourceToAudioFileChunk", 424, 8, "+2_0_Final"),
            (
                "isAudioModificationPreservingAudioSourceSignal",
                432,
                8,
                "+2_0_Final",
            ),
        ],
    },
    StructRow {
        name: "ARADocumentControllerInstance",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("documentControllerRef", 8, 8, ""),
            ("documentControllerInterface", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAInterfaceConfiguration",
        size: 20,
        members: &[
            ("structSize", 0, 8, ""),
            ("desiredApiGeneration", 8, 4, ""),
            ("assertFunctionAddress", 12, 8, ""),
        ],
    },
    StructRow {
        name: "ARAFactory",
        size: 128,
        members: &[
            ("structSize", 0, 8, ""),
            ("lowestSupportedApiGeneration", 8, 4, ""),
            ("highestSupportedApiGeneration", 12, 4, ""),
            ("factoryID", 16, 8, ""),
            ("initializeARAWithConfiguration", 24, 8, ""),
            ("uninitializeARA", 32, 8, ""),
            ("plugInName", 40, 8, ""),
            ("manufacturerName", 48, 8, ""),
            ("informationURL", 56, 8, ""),
            ("version", 64, 8, ""),
            ("createDocumentControllerWithDocument", 72, 8, ""),
            ("documentArchiveID", 80, 8, ""),
            ("compatibleDocumentArchiveIDsCount", 88, 8, ""),
            ("compatibleDocumentArchiveIDs", 96, 8, ""),
            ("analyzeableContentTypesCount", 104, 8, ""),
            ("analyzeableContentTypes", 112, 8, ""),
            ("supportedPlaybackTransformationFlags", 120, 4, ""),
            ("supportsStoringAudioFileChunks", 124, 4, "+2_0_Final"),
        ],
    },
    StructRow {
        name: "ARAPlaybackRendererInterface",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("addPlaybackRegion", 8, 8, ""),
            ("removePlaybackRegion", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAEditorRendererInterface",
        size: 40,
        members: &[
            ("structSize", 0, 8, ""),
            ("addPlaybackRegion", 8, 8, ""),
            ("removePlaybackRegion", 16, 8, ""),
            ("addRegionSequence", 24, 8, ""),
            ("removeRegionSequence", 32, 8, ""),
        ],
    },
    StructRow {
        name: "ARAViewSelection",
        size: 48,
        members: &[
            ("structSize", 0, 8, ""),
            ("playbackRegionRefsCount", 8, 8, ""),
            ("playbackRegionRefs", 16, 8, ""),
            ("regionSequenceRefsCount", 24, 8, ""),
            ("regionSequenceRefs", 32, 8, ""),
            ("timeRange", 40, 8, ""),
        ],
    },
    StructRow {
        name: "ARAEditorViewInterface",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("notifySelection", 8, 8, ""),
            ("notifyHideRegionSequences", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAPlugInExtensionInterface",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("setPlaybackRegion", 8, 8, ""),
            ("removePlaybackRegion", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAPlugInExtensionInstance",
        size: 72,
        members: &[
            ("structSize", 0, 8, ""),
            ("plugInExtensionRef", 8, 8, "deprecated 2_0_Draft"),
            ("plugInExtensionInterface", 16, 8, "deprecated 2_0_Draft"),
            ("playbackRendererRef", 24, 8, ""),
            ("playbackRendererInterface", 32, 8, ""),
            ("editorRendererRef", 40, 8, ""),
            ("editorRendererInterface", 48, 8, ""),
            ("editorViewRef", 56, 8, ""),
            ("editorViewInterface", 64, 8, ""),
        ],
    },
];

/// ARM64 natural alignment
const ARM64: &[StructRow] = &[
    StructRow {
        name: "ARAColor",
        size: 12,
        members: &[("r", 0, 4, ""), ("g", 4, 4, ""), ("b", 8, 4, "")],
    },
    StructRow {
        name: "ARADocumentProperties",
        size: 16,
        members: &[("structSize", 0, 8, ""), ("name", 8, 8, "")],
    },
    StructRow {
        name: "ARAMusicalContextProperties",
        size: 32,
        members: &[
            ("structSize", 0, 8, ""),
            ("name", 8, 8, "+2_0_Draft"),
            ("orderIndex", 16, 4, "+2_0_Draft"),
            ("color", 24, 8, "+2_0_Draft"),
        ],
    },
    StructRow {
        name: "ARARegionSequenceProperties",
        size: 40,
        members: &[
            ("structSize", 0, 8, ""),
            ("name", 8, 8, ""),
            ("orderIndex", 16, 4, ""),
            ("musicalContextRef", 24, 8, ""),
            ("color", 32, 8, "+2_0_Draft"),
        ],
    },
    StructRow {
        name: "ARAAudioSourceProperties",
        size: 64,
        members: &[
            ("structSize", 0, 8, ""),
            ("name", 8, 8, ""),
            ("persistentID", 16, 8, ""),
            ("sampleCount", 24, 8, ""),
            ("sampleRate", 32, 8, ""),
            ("channelCount", 40, 4, ""),
            ("merits64BitSamples", 44, 4, ""),
            ("channelArrangementDataType", 48, 4, "+2_0_Final"),
            ("channelArrangement", 56, 8, "+2_0_Final"),
        ],
    },
    StructRow {
        name: "ARAAudioModificationProperties",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("name", 8, 8, ""),
            ("persistentID", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAPlaybackRegionProperties",
        size: 80,
        members: &[
            ("structSize", 0, 8, ""),
            ("transformationFlags", 8, 4, ""),
            ("startInModificationTime", 16, 8, ""),
            ("durationInModificationTime", 24, 8, ""),
            ("startInPlaybackTime", 32, 8, ""),
            ("durationInPlaybackTime", 40, 8, ""),
            ("musicalContextRef", 48, 8, "deprecated 2_0_Draft"),
            ("regionSequenceRef", 56, 8, "+2_0_Draft"),
            ("name", 64, 8, "+2_0_Draft"),
            ("color", 72, 8, "+2_0_Draft"),
        ],
    },
    StructRow {
        name: "ARAContentTimeRange",
        size: 16,
        members: &[("start", 0, 8, ""), ("duration", 8, 8, "")],
    },
    StructRow {
        name: "ARAContentTempoEntry",
        size: 16,
        members: &[("timePosition", 0, 8, ""), ("quarterPosition", 8, 8, "")],
    },
    StructRow {
        name: "ARAContentBarSignature",
        size: 16,
        members: &[
            ("numerator", 0, 4, ""),
            ("denominator", 4, 4, ""),
            ("position", 8, 8, ""),
        ],
    },
    StructRow {
        name: "ARAContentNote",
        size: 48,
        members: &[
            ("frequency", 0, 4, ""),
            ("pitchNumber", 4, 4, ""),
            ("volume", 8, 4, ""),
            ("startPosition", 16, 8, ""),
            ("attackDuration", 24, 8, ""),
            ("noteDuration", 32, 8, ""),
            ("signalDuration", 40, 8, ""),
        ],
    },
    StructRow {
        name: "ARAContentTuning",
        size: 64,
        members: &[
            ("concertPitchFrequency", 0, 4, ""),
            ("root", 4, 4, ""),
            ("tunings", 8, 48, ""),
            ("name", 56, 8, ""),
        ],
    },
    StructRow {
        name: "ARAContentKeySignature",
        size: 32,
        members: &[
            ("root", 0, 4, ""),
            ("intervals", 4, 12, ""),
            ("name", 16, 8, ""),
            ("position", 24, 8, ""),
        ],
    },
    StructRow {
        name: "ARAContentChord",
        size: 40,
        members: &[
            ("root", 0, 4, ""),
            ("bass", 4, 4, ""),
            ("intervals", 8, 12, ""),
            ("name", 24, 8, ""),
            ("position", 32, 8, ""),
        ],
    },
    StructRow {
        name: "ARAAudioAccessControllerInterface",
        size: 32,
        members: &[
            ("structSize", 0, 8, ""),
            ("createAudioReaderForSource", 8, 8, ""),
            ("readAudioSamples", 16, 8, ""),
            ("destroyAudioReader", 24, 8, ""),
        ],
    },
    StructRow {
        name: "ARAArchivingControllerInterface",
        size: 56,
        members: &[
            ("structSize", 0, 8, ""),
            ("getArchiveSize", 8, 8, ""),
            ("readBytesFromArchive", 16, 8, ""),
            ("writeBytesToArchive", 24, 8, ""),
            ("notifyDocumentArchivingProgress", 32, 8, ""),
            ("notifyDocumentUnarchivingProgress", 40, 8, ""),
            ("getDocumentArchiveID", 48, 8, "+2_0_Final"),
        ],
    },
    StructRow {
        name: "ARAContentAccessControllerInterface",
        size: 80,
        members: &[
            ("structSize", 0, 8, ""),
            ("isMusicalContextContentAvailable", 8, 8, ""),
            ("getMusicalContextContentGrade", 16, 8, ""),
            ("createMusicalContextContentReader", 24, 8, ""),
            ("isAudioSourceContentAvailable", 32, 8, ""),
            ("getAudioSourceContentGrade", 40, 8, ""),
            ("createAudioSourceContentReader", 48, 8, ""),
            ("getContentReaderEventCount", 56, 8, ""),
            ("getContentReaderDataForEvent", 64, 8, ""),
            ("destroyContentReader", 72, 8, ""),
        ],
    },
    StructRow {
        name: "ARAModelUpdateControllerInterface",
        size: 48,
        members: &[
            ("structSize", 0, 8, ""),
            ("notifyAudioSourceAnalysisProgress", 8, 8, ""),
            ("notifyAudioSourceContentChanged", 16, 8, ""),
            ("notifyAudioModificationContentChanged", 24, 8, ""),
            ("notifyPlaybackRegionContentChanged", 32, 8, "+2_0_Draft"),
            ("notifyDocumentDataChanged", 40, 8, "+2_3_Final"),
        ],
    },
    StructRow {
        name: "ARAPlaybackControllerInterface",
        size: 48,
        members: &[
            ("structSize", 0, 8, ""),
            ("requestStartPlayback", 8, 8, ""),
            ("requestStopPlayback", 16, 8, ""),
            ("requestSetPlaybackPosition", 24, 8, ""),
            ("requestSetCycleRange", 32, 8, ""),
            ("requestEnableCycle", 40, 8, ""),
        ],
    },
    StructRow {
        name: "ARADocumentControllerHostInstance",
        size: 88,
        members: &[
            ("structSize", 0, 8, ""),
            ("audioAccessControllerHostRef", 8, 8, ""),
            ("audioAccessControllerInterface", 16, 8, ""),
            ("archivingControllerHostRef", 24, 8, ""),
            ("archivingControllerInterface", 32, 8, ""),
            ("contentAccessControllerHostRef", 40, 8, ""),
            ("contentAccessControllerInterface", 48, 8, ""),
            ("modelUpdateControllerHostRef", 56, 8, ""),
            ("modelUpdateControllerInterface", 64, 8, ""),
            ("playbackControllerHostRef", 72, 8, ""),
            ("playbackControllerInterface", 80, 8, ""),
        ],
    },
    StructRow {
        name: "ARARestoreObjectsFilter",
        size: 64,
        members: &[
            ("structSize", 0, 8, ""),
            ("documentData", 8, 4, ""),
            ("audioSourceIDsCount", 16, 8, ""),
            ("audioSourceArchiveIDs", 24, 8, ""),
            ("audioSourceCurrentIDs", 32, 8, ""),
            ("audioModificationIDsCount", 40, 8, ""),
            ("audioModificationArchiveIDs", 48, 8, ""),
            ("audioModificationCurrentIDs", 56, 8, ""),
        ],
    },
    StructRow {
        name: "ARAStoreObjectsFilter",
        size: 48,
        members: &[
            ("structSize", 0, 8, ""),
            ("documentData", 8, 4, ""),
            ("audioSourceRefsCount", 16, 8, ""),
            ("audioSourceRefs", 24, 8, ""),
            ("audioModificationRefsCount", 32, 8, ""),
            ("audioModificationRefs", 40, 8, ""),
        ],
    },
    StructRow {
        name: "ARAProcessingAlgorithmProperties",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("persistentID", 8, 8, ""),
            ("name", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARADocumentControllerInterface",
        size: 440,
        members: &[
            ("structSize", 0, 8, ""),
            ("destroyDocumentController", 8, 8, ""),
            ("getFactory", 16, 8, ""),
            ("beginEditing", 24, 8, ""),
            ("endEditing", 32, 8, ""),
            ("notifyModelUpdates", 40, 8, ""),
            (
                "beginRestoringDocumentFromArchive",
                48,
                8,
                "deprecated 2_0_Final",
            ),
            (
                "endRestoringDocumentFromArchive",
                56,
                8,
                "deprecated 2_0_Final",
            ),
            ("storeDocumentToArchive", 64, 8, "deprecated 2_0_Final"),
            ("updateDocumentProperties", 72, 8, ""),
            ("createMusicalContext", 80, 8, ""),
            ("updateMusicalContextProperties", 88, 8, ""),
            ("updateMusicalContextContent", 96, 8, ""),
            ("destroyMusicalContext", 104, 8, ""),
            ("createAudioSource", 112, 8, ""),
            ("updateAudioSourceProperties", 120, 8, ""),
            ("updateAudioSourceContent", 128, 8, ""),
            ("enableAudioSourceSamplesAccess", 136, 8, ""),
            ("deactivateAudioSourceForUndoHistory", 144, 8, ""),
            ("destroyAudioSource", 152, 8, ""),
            ("createAudioModification", 160, 8, ""),
            ("cloneAudioModification", 168, 8, ""),
            ("updateAudioModificationProperties", 176, 8, ""),
            ("deactivateAudioModificationForUndoHistory", 184, 8, ""),
            ("destroyAudioModification", 192, 8, ""),
            ("createPlaybackRegion", 200, 8, ""),
            ("updatePlaybackRegionProperties", 208, 8, ""),
            ("destroyPlaybackRegion", 216, 8, ""),
            ("isAudioSourceContentAvailable", 224, 8, ""),
            ("isAudioSourceContentAnalysisIncomplete", 232, 8, ""),
            ("requestAudioSourceContentAnalysis", 240, 8, ""),
            ("getAudioSourceContentGrade", 248, 8, ""),
            ("createAudioSourceContentReader", 256, 8, ""),
            ("isAudioModificationContentAvailable", 264, 8, ""),
            ("getAudioModificationContentGrade", 272, 8, ""),
            ("createAudioModificationContentReader", 280, 8, ""),
            ("isPlaybackRegionContentAvailable", 288, 8, ""),
            ("getPlaybackRegionContentGrade", 296, 8, ""),
            ("createPlaybackRegionContentReader", 304, 8, ""),
            ("getContentReaderEventCount", 312, 8, ""),
            ("getContentReaderDataForEvent", 320, 8, ""),
            ("destroyContentReader", 328, 8, ""),
            ("createRegionSequence", 336, 8, "+2_0_Draft"),
            ("updateRegionSequenceProperties", 344, 8, "+2_0_Draft"),
            ("destroyRegionSequence", 352, 8, "+2_0_Draft"),
            ("getPlaybackRegionHeadAndTailTime", 360, 8, "+2_0_Draft"),
            ("restoreObjectsFromArchive", 368, 8, "+2_0_Final"),
            ("storeObjectsToArchive", 376, 8, "+2_0_Final"),
            ("getProcessingAlgorithmsCount", 384, 8, "+2_0_Final"),
            ("getProcessingAlgorithmProperties", 392, 8, "+2_0_Final"),
            ("getProcessingAlgorithmForAudioSource", 400, 8, "+2_0_Final"),
            (
                "requestProcessingAlgorithmForAudioSource",
                408,
                8,
                "+2_0_Final",
            ),
            ("isLicensedForCapabilities", 416, 8, "+2_0_Final"),
            ("storeAudioSourceToAudioFileChunk", 424, 8, "+2_0_Final"),
            (
                "isAudioModificationPreservingAudioSourceSignal",
                432,
                8,
                "+2_0_Final",
            ),
        ],
    },
    StructRow {
        name: "ARADocumentControllerInstance",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("documentControllerRef", 8, 8, ""),
            ("documentControllerInterface", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAInterfaceConfiguration",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("desiredApiGeneration", 8, 4, ""),
            ("assertFunctionAddress", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAFactory",
        size: 128,
        members: &[
            ("structSize", 0, 8, ""),
            ("lowestSupportedApiGeneration", 8, 4, ""),
            ("highestSupportedApiGeneration", 12, 4, ""),
            ("factoryID", 16, 8, ""),
            ("initializeARAWithConfiguration", 24, 8, ""),
            ("uninitializeARA", 32, 8, ""),
            ("plugInName", 40, 8, ""),
            ("manufacturerName", 48, 8, ""),
            ("informationURL", 56, 8, ""),
            ("version", 64, 8, ""),
            ("createDocumentControllerWithDocument", 72, 8, ""),
            ("documentArchiveID", 80, 8, ""),
            ("compatibleDocumentArchiveIDsCount", 88, 8, ""),
            ("compatibleDocumentArchiveIDs", 96, 8, ""),
            ("analyzeableContentTypesCount", 104, 8, ""),
            ("analyzeableContentTypes", 112, 8, ""),
            ("supportedPlaybackTransformationFlags", 120, 4, ""),
            ("supportsStoringAudioFileChunks", 124, 4, "+2_0_Final"),
        ],
    },
    StructRow {
        name: "ARAPlaybackRendererInterface",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("addPlaybackRegion", 8, 8, ""),
            ("removePlaybackRegion", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAEditorRendererInterface",
        size: 40,
        members: &[
            ("structSize", 0, 8, ""),
            ("addPlaybackRegion", 8, 8, ""),
            ("removePlaybackRegion", 16, 8, ""),
            ("addRegionSequence", 24, 8, ""),
            ("removeRegionSequence", 32, 8, ""),
        ],
    },
    StructRow {
        name: "ARAViewSelection",
        size: 48,
        members: &[
            ("structSize", 0, 8, ""),
            ("playbackRegionRefsCount", 8, 8, ""),
            ("playbackRegionRefs", 16, 8, ""),
            ("regionSequenceRefsCount", 24, 8, ""),
            ("regionSequenceRefs", 32, 8, ""),
            ("timeRange", 40, 8, ""),
        ],
    },
    StructRow {
        name: "ARAEditorViewInterface",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("notifySelection", 8, 8, ""),
            ("notifyHideRegionSequences", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAPlugInExtensionInterface",
        size: 24,
        members: &[
            ("structSize", 0, 8, ""),
            ("setPlaybackRegion", 8, 8, ""),
            ("removePlaybackRegion", 16, 8, ""),
        ],
    },
    StructRow {
        name: "ARAPlugInExtensionInstance",
        size: 72,
        members: &[
            ("structSize", 0, 8, ""),
            ("plugInExtensionRef", 8, 8, "deprecated 2_0_Draft"),
            ("plugInExtensionInterface", 16, 8, "deprecated 2_0_Draft"),
            ("playbackRendererRef", 24, 8, ""),
            ("playbackRendererInterface", 32, 8, ""),
            ("editorRendererRef", 40, 8, ""),
            ("editorRendererInterface", 48, 8, ""),
            ("editorViewRef", 56, 8, ""),
            ("editorViewInterface", 64, 8, ""),
        ],
    },
];

const X64_MIN_SIZES: &[(&str, usize)] = &[
    ("kARADocumentPropertiesMinSize", 16),
    ("kARAMusicalContextPropertiesMinSize", 8),
    ("kARARegionSequencePropertiesMinSize", 28),
    ("kARAAudioSourcePropertiesMinSize", 48),
    ("kARAAudioModificationPropertiesMinSize", 24),
    ("kARAPlaybackRegionPropertiesMinSize", 52),
    ("kARAAudioAccessControllerInterfaceMinSize", 32),
    ("kARAArchivingControllerInterfaceMinSize", 48),
    ("kARAContentAccessControllerInterfaceMinSize", 80),
    ("kARAModelUpdateControllerInterfaceMinSize", 32),
    ("kARAPlaybackControllerInterfaceMinSize", 48),
    ("kARADocumentControllerHostInstanceMinSize", 88),
    ("kARARestoreObjectsFilterMinSize", 60),
    ("kARAStoreObjectsFilterMinSize", 44),
    ("kARAProcessingAlgorithmPropertiesMinSize", 24),
    ("kARADocumentControllerInterfaceMinSize", 336),
    ("kARADocumentControllerInstanceMinSize", 24),
    ("kARAInterfaceConfigurationMinSize", 20),
    ("kARAFactoryMinSize", 124),
    ("kARAPlaybackRendererInterfaceMinSize", 24),
    ("kARAEditorRendererInterfaceMinSize", 40),
    ("kARAViewSelectionMinSize", 48),
    ("kARAEditorViewInterfaceMinSize", 24),
    ("kARAPlugInExtensionInterfaceMinSize", 24),
    ("kARAPlugInExtensionInstanceMinSize", 24),
];
const ARM64_MIN_SIZES: &[(&str, usize)] = &[
    ("kARADocumentPropertiesMinSize", 16),
    ("kARAMusicalContextPropertiesMinSize", 8),
    ("kARARegionSequencePropertiesMinSize", 32),
    ("kARAAudioSourcePropertiesMinSize", 48),
    ("kARAAudioModificationPropertiesMinSize", 24),
    ("kARAPlaybackRegionPropertiesMinSize", 56),
    ("kARAAudioAccessControllerInterfaceMinSize", 32),
    ("kARAArchivingControllerInterfaceMinSize", 48),
    ("kARAContentAccessControllerInterfaceMinSize", 80),
    ("kARAModelUpdateControllerInterfaceMinSize", 32),
    ("kARAPlaybackControllerInterfaceMinSize", 48),
    ("kARADocumentControllerHostInstanceMinSize", 88),
    ("kARARestoreObjectsFilterMinSize", 64),
    ("kARAStoreObjectsFilterMinSize", 48),
    ("kARAProcessingAlgorithmPropertiesMinSize", 24),
    ("kARADocumentControllerInterfaceMinSize", 336),
    ("kARADocumentControllerInstanceMinSize", 24),
    ("kARAInterfaceConfigurationMinSize", 24),
    ("kARAFactoryMinSize", 124),
    ("kARAPlaybackRendererInterfaceMinSize", 24),
    ("kARAEditorRendererInterfaceMinSize", 40),
    ("kARAViewSelectionMinSize", 48),
    ("kARAEditorViewInterfaceMinSize", 24),
    ("kARAPlugInExtensionInterfaceMinSize", 24),
    ("kARAPlugInExtensionInstanceMinSize", 24),
];
const MIN_SIZE_MEMBERS: &[(&str, &str, &str)] = &[
    (
        "kARADocumentPropertiesMinSize",
        "ARADocumentProperties",
        "name",
    ),
    (
        "kARAMusicalContextPropertiesMinSize",
        "ARAMusicalContextProperties",
        "structSize",
    ),
    (
        "kARARegionSequencePropertiesMinSize",
        "ARARegionSequenceProperties",
        "musicalContextRef",
    ),
    (
        "kARAAudioSourcePropertiesMinSize",
        "ARAAudioSourceProperties",
        "merits64BitSamples",
    ),
    (
        "kARAAudioModificationPropertiesMinSize",
        "ARAAudioModificationProperties",
        "persistentID",
    ),
    (
        "kARAPlaybackRegionPropertiesMinSize",
        "ARAPlaybackRegionProperties",
        "musicalContextRef",
    ),
    (
        "kARAAudioAccessControllerInterfaceMinSize",
        "ARAAudioAccessControllerInterface",
        "destroyAudioReader",
    ),
    (
        "kARAArchivingControllerInterfaceMinSize",
        "ARAArchivingControllerInterface",
        "notifyDocumentUnarchivingProgress",
    ),
    (
        "kARAContentAccessControllerInterfaceMinSize",
        "ARAContentAccessControllerInterface",
        "destroyContentReader",
    ),
    (
        "kARAModelUpdateControllerInterfaceMinSize",
        "ARAModelUpdateControllerInterface",
        "notifyAudioModificationContentChanged",
    ),
    (
        "kARAPlaybackControllerInterfaceMinSize",
        "ARAPlaybackControllerInterface",
        "requestEnableCycle",
    ),
    (
        "kARADocumentControllerHostInstanceMinSize",
        "ARADocumentControllerHostInstance",
        "playbackControllerInterface",
    ),
    (
        "kARARestoreObjectsFilterMinSize",
        "ARARestoreObjectsFilter",
        "audioModificationCurrentIDs",
    ),
    (
        "kARAStoreObjectsFilterMinSize",
        "ARAStoreObjectsFilter",
        "audioModificationRefs",
    ),
    (
        "kARAProcessingAlgorithmPropertiesMinSize",
        "ARAProcessingAlgorithmProperties",
        "name",
    ),
    (
        "kARADocumentControllerInterfaceMinSize",
        "ARADocumentControllerInterface",
        "destroyContentReader",
    ),
    (
        "kARADocumentControllerInstanceMinSize",
        "ARADocumentControllerInstance",
        "documentControllerInterface",
    ),
    (
        "kARAInterfaceConfigurationMinSize",
        "ARAInterfaceConfiguration",
        "assertFunctionAddress",
    ),
    (
        "kARAFactoryMinSize",
        "ARAFactory",
        "supportedPlaybackTransformationFlags",
    ),
    (
        "kARAPlaybackRendererInterfaceMinSize",
        "ARAPlaybackRendererInterface",
        "removePlaybackRegion",
    ),
    (
        "kARAEditorRendererInterfaceMinSize",
        "ARAEditorRendererInterface",
        "removeRegionSequence",
    ),
    ("kARAViewSelectionMinSize", "ARAViewSelection", "timeRange"),
    (
        "kARAEditorViewInterfaceMinSize",
        "ARAEditorViewInterface",
        "notifyHideRegionSequences",
    ),
    (
        "kARAPlugInExtensionInterfaceMinSize",
        "ARAPlugInExtensionInterface",
        "removePlaybackRegion",
    ),
    (
        "kARAPlugInExtensionInstanceMinSize",
        "ARAPlugInExtensionInstance",
        "plugInExtensionInterface",
    ),
];
fn rust_min_sizes() -> Vec<(&'static str, usize)> {
    vec![
        (
            "kARADocumentPropertiesMinSize",
            kARADocumentPropertiesMinSize,
        ),
        (
            "kARAMusicalContextPropertiesMinSize",
            kARAMusicalContextPropertiesMinSize,
        ),
        (
            "kARARegionSequencePropertiesMinSize",
            kARARegionSequencePropertiesMinSize,
        ),
        (
            "kARAAudioSourcePropertiesMinSize",
            kARAAudioSourcePropertiesMinSize,
        ),
        (
            "kARAAudioModificationPropertiesMinSize",
            kARAAudioModificationPropertiesMinSize,
        ),
        (
            "kARAPlaybackRegionPropertiesMinSize",
            kARAPlaybackRegionPropertiesMinSize,
        ),
        (
            "kARAAudioAccessControllerInterfaceMinSize",
            kARAAudioAccessControllerInterfaceMinSize,
        ),
        (
            "kARAArchivingControllerInterfaceMinSize",
            kARAArchivingControllerInterfaceMinSize,
        ),
        (
            "kARAContentAccessControllerInterfaceMinSize",
            kARAContentAccessControllerInterfaceMinSize,
        ),
        (
            "kARAModelUpdateControllerInterfaceMinSize",
            kARAModelUpdateControllerInterfaceMinSize,
        ),
        (
            "kARAPlaybackControllerInterfaceMinSize",
            kARAPlaybackControllerInterfaceMinSize,
        ),
        (
            "kARADocumentControllerHostInstanceMinSize",
            kARADocumentControllerHostInstanceMinSize,
        ),
        (
            "kARARestoreObjectsFilterMinSize",
            kARARestoreObjectsFilterMinSize,
        ),
        (
            "kARAStoreObjectsFilterMinSize",
            kARAStoreObjectsFilterMinSize,
        ),
        (
            "kARAProcessingAlgorithmPropertiesMinSize",
            kARAProcessingAlgorithmPropertiesMinSize,
        ),
        (
            "kARADocumentControllerInterfaceMinSize",
            kARADocumentControllerInterfaceMinSize,
        ),
        (
            "kARADocumentControllerInstanceMinSize",
            kARADocumentControllerInstanceMinSize,
        ),
        (
            "kARAInterfaceConfigurationMinSize",
            kARAInterfaceConfigurationMinSize,
        ),
        ("kARAFactoryMinSize", kARAFactoryMinSize),
        (
            "kARAPlaybackRendererInterfaceMinSize",
            kARAPlaybackRendererInterfaceMinSize,
        ),
        (
            "kARAEditorRendererInterfaceMinSize",
            kARAEditorRendererInterfaceMinSize,
        ),
        ("kARAViewSelectionMinSize", kARAViewSelectionMinSize),
        (
            "kARAEditorViewInterfaceMinSize",
            kARAEditorViewInterfaceMinSize,
        ),
        (
            "kARAPlugInExtensionInterfaceMinSize",
            kARAPlugInExtensionInterfaceMinSize,
        ),
        (
            "kARAPlugInExtensionInstanceMinSize",
            kARAPlugInExtensionInstanceMinSize,
        ),
    ]
}

/// The table that applies to this build, or none on a target the tables do not cover (32-bit).
fn expected() -> Option<(&'static [StructRow], MinSizes)> {
    #[cfg(all(target_arch = "x86_64", target_pointer_width = "64"))]
    return Some((X64, X64_MIN_SIZES));
    #[cfg(all(target_arch = "aarch64", target_pointer_width = "64"))]
    return Some((ARM64, ARM64_MIN_SIZES));
    #[allow(unreachable_code)]
    None
}

// ----- the enumerations: the Rust value next to the value of the interface -----------------------

/// `(name, the Rust constant, the value of the interface)`.
fn enum_values() -> Vec<(&'static str, i64, i64)> {
    macro_rules! e {
        ($($n:ident = $v:expr),* $(,)?) => { vec![ $( (stringify!($n), i64::from($n), $v) ),* ] };
    }
    e! {
        kARATrue = 1,
        kARAFalse = 0,
        kARAChannelArrangementUndefined = 0,
        kARAChannelArrangementVST3SpeakerArrangement = 1,
        kARAChannelArrangementCoreAudioChannelLayout = 2,
        kARAChannelArrangementAAXStemFormat = 3,
        kARAChannelArrangementCLAPChannelMap = 4,
        kARAChannelArrangementCLAPAmbisonicInfo = 5,
        kARAAPIGeneration_1_0_Draft = 1,
        kARAAPIGeneration_1_0_Final = 2,
        kARAAPIGeneration_2_0_Draft = 3,
        kARAAPIGeneration_2_0_Final = 4,
        kARAAPIGeneration_2_X_Draft = 5,
        kARAAPIGeneration_2_3_Final = 6,
        kARAAssertUnspecified = 0,
        kARAAssertInvalidArgument = -1,
        kARAAssertInvalidState = -2,
        kARAAssertInvalidThread = -3,
        kARAPlaybackTransformationNoChanges = 0,
        kARAPlaybackTransformationTimestretch = 1,
        kARAPlaybackTransformationTimestretchReflectingTempo = 2,
        kARAPlaybackTransformationContentBasedFadeAtTail = 4,
        kARAPlaybackTransformationContentBasedFadeAtHead = 8,
        kARAPlaybackTransformationContentBasedFades = 12,
        kARAContentUpdateEverythingChanged = 0,
        kARAContentUpdateSignalScopeRemainsUnchanged = 1,
        kARAContentUpdateNoteScopeRemainsUnchanged = 2,
        kARAContentUpdateTimingScopeRemainsUnchanged = 4,
        kARAContentUpdateTuningScopeRemainsUnchanged = 8,
        kARAContentUpdateHarmonicScopeRemainsUnchanged = 16,
        kARAContentTypeNotes = 10,
        kARAContentTypeTempoEntries = 20,
        kARAContentTypeBarSignatures = 21,
        kARAContentTypeStaticTuning = 31,
        kARAContentTypeKeySignatures = 42,
        kARAContentTypeSheetChords = 45,
        kARAContentGradeInitial = 0,
        kARAContentGradeDetected = 1,
        kARAContentGradeAdjusted = 2,
        kARAContentGradeApproved = 3,
        kARAAnalysisProgressStarted = 0,
        kARAAnalysisProgressUpdated = 1,
        kARAAnalysisProgressCompleted = 2,
        kARAPlaybackRendererRole = 1,
        kARAEditorRendererRole = 2,
        kARAEditorViewRole = 4,
        kARAKeySignatureIntervalUnused = 0x00,
        kARAKeySignatureIntervalUsed = 0xFF,
        kARAChordDiatonicDegree1 = 0x01,
        kARAChordDiatonicDegree2 = 0x02,
        kARAChordDiatonicDegree3 = 0x03,
        kARAChordDiatonicDegree4 = 0x04,
        kARAChordDiatonicDegree5 = 0x05,
        kARAChordDiatonicDegree6 = 0x06,
        kARAChordDiatonicDegree7 = 0x07,
        kARAChordDiatonicDegree9 = 0x09,
        kARAChordDiatonicDegree11 = 0x0B,
        kARAChordDiatonicDegree13 = 0x0D,
        kARAChordIntervalUsed = 0xFF,
        kARAChordIntervalUnused = 0x00,
    }
}

#[test]
fn every_enumeration_value_is_the_one_of_the_interface() {
    for (name, ours, theirs) in enum_values() {
        assert_eq!(ours, theirs, "{name}");
    }
    assert_eq!(kARAInvalidPitchNumber, i32::MIN);
    assert_eq!(kARAInvalidFrequency.to_bits(), 0.0f32.to_bits());
    assert_eq!(
        kARADefaultConcertPitchFrequency.to_bits(),
        440.0f32.to_bits()
    );
}

// ----- the layout --------------------------------------------------------------------------------

#[test]
fn every_struct_has_the_size_and_member_offsets_of_the_table() {
    let Some((table, _)) = expected() else {
        return;
    };
    let seen = observed();
    assert_eq!(
        seen.len(),
        table.len(),
        "the table has {} structs, the crate {}",
        table.len(),
        seen.len()
    );
    for (s, row) in seen.iter().zip(table) {
        assert_eq!(s.name, row.name, "struct order");
        assert_eq!(s.size, row.size, "{}: size", row.name);
        assert_eq!(
            s.members.len(),
            row.members.len(),
            "{}: member count",
            row.name
        );
        for (got, want) in s.members.iter().zip(row.members) {
            assert_eq!(got.0, want.0, "{}: member order", row.name);
            assert_eq!(got.1, want.1, "{}.{}: offset", row.name, want.0);
            assert_eq!(got.2, want.2, "{}.{}: size", row.name, want.0);
        }
    }
}

#[test]
fn the_min_size_constants_have_the_values_of_the_table() {
    let Some((_, mins)) = expected() else {
        return;
    };
    assert_eq!(rust_min_sizes(), mins);
}

#[test]
fn a_min_size_is_the_end_of_its_last_member_and_addenda_lie_beyond_it() {
    // The tables themselves: for each struct with a MinSize its named last member ends exactly at
    // it and every member a later generation added starts at or after it. Checked on
    // both tables, on every host.
    for (rows, mins) in [(X64, X64_MIN_SIZES), (ARM64, ARM64_MIN_SIZES)] {
        for (cname, struct_name, last) in MIN_SIZE_MEMBERS {
            let min = mins.iter().find(|m| m.0 == *cname).expect("in table").1;
            let row = rows
                .iter()
                .find(|r| r.name == *struct_name)
                .expect("struct");
            let member = row.members.iter().find(|m| m.0 == *last).expect("member");
            assert_eq!(member.1 + member.2, min, "{cname}");
            for m in row.members.iter().filter(|m| m.3.starts_with('+')) {
                assert!(
                    m.1 >= min,
                    "{struct_name}.{} (added later) starts before the min size",
                    m.0
                );
            }
        }
    }
}

#[test]
fn implemented_struct_size_is_the_offset_past_the_named_member() {
    // The macro against the tables, for every MinSize struct, through the crate's own types.
    macro_rules! check {
        ($(($t:ident, $m:ident)),* $(,)?) => {
            $({
                let n = implemented_struct_size!($t, $m);
                assert_eq!(n, offset_of!($t, $m) + size_of_member(|s: &$t| s.$m));
                // A struct that ends at its last first-version member is smaller than the full one
                // when addenda follow, and is never taken for implementing them.
                assert!(n <= size_of::<$t>());
            })*
        };
    }
    check!(
        (ARAFactory, supportedPlaybackTransformationFlags),
        (ARAFactory, supportsStoringAudioFileChunks),
        (ARADocumentControllerInterface, destroyContentReader),
        (ARADocumentControllerInterface, storeObjectsToArchive),
        (
            ARADocumentControllerInterface,
            isAudioModificationPreservingAudioSourceSignal
        ),
        (ARAPlugInExtensionInstance, editorViewInterface),
        (ARAModelUpdateControllerInterface, notifyDocumentDataChanged),
    );
    // The last member of a struct with no addenda ends at its size.
    assert_eq!(
        implemented_struct_size!(ARAEditorViewInterface, notifyHideRegionSequences),
        size_of::<ARAEditorViewInterface>()
    );
    assert_eq!(
        implemented_struct_size!(ARAFactory, supportsStoringAudioFileChunks),
        size_of::<ARAFactory>()
    );
    assert_eq!(
        kARAFactoryMinSize,
        implemented_struct_size!(ARAFactory, supportedPlaybackTransformationFlags)
    );
}

#[test]
fn implements_field_tests_the_offset_against_the_size_the_sender_gave() {
    let full = size_of::<ARAFactory>();
    assert!(implements_field!(
        full,
        ARAFactory,
        supportsStoringAudioFileChunks
    ));
    // A factory of the first version ends before the member that 2.0 final added.
    assert!(!implements_field!(
        kARAFactoryMinSize,
        ARAFactory,
        supportsStoringAudioFileChunks
    ));
    assert!(implements_field!(
        kARAFactoryMinSize,
        ARAFactory,
        supportedPlaybackTransformationFlags
    ));
    // The first member that is not there is the one at the size.
    assert!(!implements_field(10, 10));
    assert!(implements_field(11, 10));
}

#[test]
fn read_member_reads_an_unaligned_struct_by_value() {
    // A struct placed at an odd address, as a plug-in on x86 may hand one over.
    let mut bytes = vec![0u8; size_of::<ARAColor>() + 1];
    let colour = ARAColor {
        r: 0.25,
        g: 0.5,
        b: 0.75,
    };
    // SAFETY: the copy stays inside the buffer, which has one byte of room past the struct.
    unsafe {
        core::ptr::copy_nonoverlapping(
            (&colour as *const ARAColor).cast::<u8>(),
            bytes.as_mut_ptr().add(1),
            size_of::<ARAColor>(),
        );
        let p = bytes.as_ptr().add(1);
        assert_eq!(read_member!(p, ARAColor, g).to_bits(), 0.5f32.to_bits());
        assert_eq!(read_member!(p, ARAColor, b).to_bits(), 0.75f32.to_bits());
    }
}

// ----- the ARM table is natural alignment --------------------------------------------------------

/// Alignment of a member of the interface under natural alignment: its size for scalars and
/// pointers, and the element size for the three arrays.
fn natural_align(struct_name: &str, member: &str, size: usize) -> usize {
    match (struct_name, member) {
        ("ARAContentTuning", "tunings") => 4,
        ("ARAContentKeySignature", "intervals") | ("ARAContentChord", "intervals") => 1,
        _ => size,
    }
}

#[test]
fn the_arm_table_is_the_x86_64_table_laid_out_with_natural_alignment() {
    // The ARM numbers were derived, not measured on ARM hardware. Recompute them from the member
    // sizes of the x86-64 table with the natural alignment rule: the two must agree, on any host.
    for (x, a) in X64.iter().zip(ARM64) {
        assert_eq!(x.name, a.name);
        let mut offset = 0usize;
        let mut struct_align = 1usize;
        for (xm, am) in x.members.iter().zip(a.members) {
            assert_eq!(
                (xm.0, xm.2, xm.3),
                (am.0, am.2, am.3),
                "{}: members differ in more than offset",
                x.name
            );
            let align = natural_align(x.name, xm.0, xm.2);
            struct_align = struct_align.max(align);
            offset = offset.next_multiple_of(align);
            assert_eq!(am.1, offset, "{}.{}: ARM offset", x.name, xm.0);
            offset += xm.2;
        }
        assert_eq!(
            a.size,
            offset.next_multiple_of(struct_align),
            "{}: ARM size",
            x.name
        );
    }
}

#[test]
fn the_x86_64_table_has_no_padding() {
    for row in X64 {
        let mut offset = 0;
        for m in row.members {
            assert_eq!(m.1, offset, "{}.{}", row.name, m.0);
            offset += m.2;
        }
        assert_eq!(row.size, offset, "{}", row.name);
    }
}

#[test]
fn the_tables_agree_on_which_structs_differ() {
    // Nine structs have a different size on the two families; every function table and instance
    // struct is the same.
    let differing: Vec<&str> = X64
        .iter()
        .zip(ARM64)
        .filter(|(x, a)| x.size != a.size)
        .map(|(x, _)| x.name)
        .collect();
    assert_eq!(
        differing,
        [
            "ARAMusicalContextProperties",
            "ARARegionSequenceProperties",
            "ARAAudioSourceProperties",
            "ARAPlaybackRegionProperties",
            "ARAContentNote",
            "ARAContentChord",
            "ARARestoreObjectsFilter",
            "ARAStoreObjectsFilter",
            "ARAInterfaceConfiguration",
        ]
    );
    assert_eq!(X64.len(), 33);
    assert_eq!(X64.iter().map(|r| r.members.len()).sum::<usize>(), 232);
    assert_eq!(X64_MIN_SIZES.len(), 25);
}
