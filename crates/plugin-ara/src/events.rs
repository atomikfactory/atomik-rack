//! What the plug-in tells the host: analysis progress, changes of content, requests for the
//! transport and notes of the host core itself.
//!
//! The plug-in reports changes only from inside `notifyModelUpdates` (on the model thread) and
//! asks for the transport from any of its own threads. The host core queues both; the owner of
//! the document takes them with [`crate::DocumentController::poll`].

use crate::graph::{ModificationId, RegionId, SourceId};
use serde::{Deserialize, Serialize};

/// How far the analysis of a source is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AnalysisState {
    /// The analysis began.
    Started,
    /// The analysis is under way; the value is its progress from 0 to 1.
    Updated(f32),
    /// The analysis is done.
    Completed,
}

/// What the plug-in asks the host to do with its transport. The host may ignore a request.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PlaybackRequest {
    /// Start playing.
    Start,
    /// Stop playing.
    Stop,
    /// Move to a position, in seconds of the song.
    SetPosition(f64),
    /// Set the cycle range: start and length, in seconds of the song.
    SetCycle {
        /// Where the cycle starts.
        start: f64,
        /// How long it is.
        duration: f64,
    },
    /// Turn the cycle on or off.
    EnableCycle(bool),
}

/// Something that happened in the plug-in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AraEvent {
    /// The analysis of a source made progress.
    AnalysisProgress {
        /// The source.
        source: SourceId,
        /// How far it is.
        state: AnalysisState,
    },
    /// The samples of a source changed. The range is `(start, duration)` in seconds of the
    /// source, or none for all of it. The flags say what did not change (the interface's content
    /// update flags; zero means everything may have).
    SourceContentChanged {
        /// The source.
        source: SourceId,
        /// The range, in seconds.
        range: Option<(f64, f64)>,
        /// What did not change.
        flags: i32,
    },
    /// The content of a modification changed; the range is in modification time.
    ModificationChanged {
        /// The modification.
        modification: ModificationId,
        /// The range, in seconds.
        range: Option<(f64, f64)>,
        /// What did not change.
        flags: i32,
    },
    /// The content of a region changed; the range is in playback time.
    RegionChanged {
        /// The region.
        region: RegionId,
        /// The range, in seconds.
        range: Option<(f64, f64)>,
        /// What did not change.
        flags: i32,
    },
    /// The plug-in's private document data changed (API generation 2.3 and later).
    DocumentDataChanged,
    /// The plug-in asks for the transport.
    Playback(PlaybackRequest),
    /// Progress of storing the document, from 0 to 1.
    ArchiveProgress(f32),
    /// Reads of a source failed since the last report.
    ReadErrors {
        /// The source.
        source: SourceId,
        /// How many reads failed.
        count: u32,
    },
    /// A note of the host core: a call the plug-in should not have made, a panic caught at the
    /// boundary, an event dropped because the queue was full.
    Log(String),
}
