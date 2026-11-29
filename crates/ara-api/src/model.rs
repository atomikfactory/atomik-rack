//! The model graph objects and the content a side can read from them.
//!
//! Members marked "added in" came with that API generation: a struct received from the other
//! side may end before them, and `structSize` says where.

use crate::base::*;
use crate::implemented_struct_size;

ara_struct! {
    /// The properties of the document.
    ARADocumentProperties {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// The document's name.
        name: ARAUtf8String,
    }
}
/// Smallest valid size of [`ARADocumentProperties`].
pub const kARADocumentPropertiesMinSize: usize =
    implemented_struct_size!(ARADocumentProperties, name);

ara_struct! {
    /// The properties of a musical context: the tempo and meter timeline of a song.
    ARAMusicalContextProperties {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Name (added in 2.0 draft).
        name: ARAUtf8String,
        /// Position among the contexts (added in 2.0 draft).
        orderIndex: ARAInt32,
        /// Colour or null (added in 2.0 draft).
        color: *const ARAColor,
    }
}
/// Smallest valid size of [`ARAMusicalContextProperties`] (the size member alone).
pub const kARAMusicalContextPropertiesMinSize: usize =
    implemented_struct_size!(ARAMusicalContextProperties, structSize);

ara_struct! {
    /// The properties of a region sequence: a track-like ordered group of playback regions
    /// (the type itself is from 2.0 draft).
    ARARegionSequenceProperties {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Name.
        name: ARAUtf8String,
        /// Position among the sequences.
        orderIndex: ARAInt32,
        /// The musical context the sequence follows.
        musicalContextRef: ARAMusicalContextRef,
        /// Colour or null (added in 2.0 draft after the first members).
        color: *const ARAColor,
    }
}
/// Smallest valid size of [`ARARegionSequenceProperties`].
pub const kARARegionSequencePropertiesMinSize: usize =
    implemented_struct_size!(ARARegionSequenceProperties, musicalContextRef);

ara_struct! {
    /// The properties of an audio source: one audio file as the plug-in may read it.
    ARAAudioSourceProperties {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Name.
        name: ARAUtf8String,
        /// Identifier that stays the same across saves; unique among the document's sources.
        persistentID: ARAPersistentID,
        /// Length in sample frames.
        sampleCount: ARASampleCount,
        /// Sample rate.
        sampleRate: ARASampleRate,
        /// Number of channels.
        channelCount: ARAChannelCount,
        /// The host offers reads as 64-bit floats and they are worth asking for.
        merits64BitSamples: ARABool,
        /// What `channelArrangement` points at (added in 2.0 final).
        channelArrangementDataType: ARAChannelArrangementDataType,
        /// The channel arrangement in the form the type says, or null (added in 2.0 final).
        channelArrangement: *const core::ffi::c_void,
    }
}
/// Smallest valid size of [`ARAAudioSourceProperties`].
pub const kARAAudioSourcePropertiesMinSize: usize =
    implemented_struct_size!(ARAAudioSourceProperties, merits64BitSamples);

ara_struct! {
    /// The properties of an audio modification: the plug-in's edit state of one source.
    ARAAudioModificationProperties {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// Name.
        name: ARAUtf8String,
        /// Identifier that stays the same across saves; unique among the document's modifications.
        persistentID: ARAPersistentID,
    }
}
/// Smallest valid size of [`ARAAudioModificationProperties`].
pub const kARAAudioModificationPropertiesMinSize: usize =
    implemented_struct_size!(ARAAudioModificationProperties, persistentID);

/// What a playback region may do to the audio beyond placing it, as bit flags.
pub type ARAPlaybackTransformationFlags = ARAInt32;
/// Nothing: the region plays the modification at its original speed.
pub const kARAPlaybackTransformationNoChanges: ARAPlaybackTransformationFlags = 0;
/// The region may be stretched in time.
pub const kARAPlaybackTransformationTimestretch: ARAPlaybackTransformationFlags = 1 << 0;
/// The stretch follows the tempo of the musical context.
pub const kARAPlaybackTransformationTimestretchReflectingTempo: ARAPlaybackTransformationFlags =
    1 << 1;
/// The plug-in fades the tail by its content (added in 2.0 draft).
pub const kARAPlaybackTransformationContentBasedFadeAtTail: ARAPlaybackTransformationFlags = 1 << 2;
/// The plug-in fades the head by its content (added in 2.0 draft).
pub const kARAPlaybackTransformationContentBasedFadeAtHead: ARAPlaybackTransformationFlags = 1 << 3;
/// Both content based fades.
pub const kARAPlaybackTransformationContentBasedFades: ARAPlaybackTransformationFlags =
    kARAPlaybackTransformationContentBasedFadeAtHead
        | kARAPlaybackTransformationContentBasedFadeAtTail;

ara_struct! {
    /// The properties of a playback region: a span of a modification placed on the timeline.
    ARAPlaybackRegionProperties {
        /// Size of the struct as the sender knows it.
        structSize: ARASize,
        /// The transformations allowed (a subset of the factory's supported ones).
        transformationFlags: ARAPlaybackTransformationFlags,
        /// Where the region starts in the modification, in seconds.
        startInModificationTime: ARATimePosition,
        /// Length in the modification, in seconds.
        durationInModificationTime: ARATimeDuration,
        /// Where the region starts on the timeline, in seconds.
        startInPlaybackTime: ARATimePosition,
        /// Length on the timeline, in seconds.
        durationInPlaybackTime: ARATimeDuration,
        /// The context of the region; deprecated in 2.0 draft and ignored from there on.
        musicalContextRef: ARAMusicalContextRef,
        /// The sequence the region belongs to (added in 2.0 draft).
        regionSequenceRef: ARARegionSequenceRef,
        /// Name (added in 2.0 draft).
        name: ARAUtf8String,
        /// Colour or null (added in 2.0 draft).
        color: *const ARAColor,
    }
}
/// Smallest valid size of [`ARAPlaybackRegionProperties`].
pub const kARAPlaybackRegionPropertiesMinSize: usize =
    implemented_struct_size!(ARAPlaybackRegionProperties, musicalContextRef);

/// What of a change did not happen, as bit flags; zero means everything may have changed.
pub type ARAContentUpdateFlags = ARAInt32;
/// Everything may have changed.
pub const kARAContentUpdateEverythingChanged: ARAContentUpdateFlags = 0;
/// The audio signal is unchanged.
pub const kARAContentUpdateSignalScopeRemainsUnchanged: ARAContentUpdateFlags = 1 << 0;
/// The notes are unchanged.
pub const kARAContentUpdateNoteScopeRemainsUnchanged: ARAContentUpdateFlags = 1 << 1;
/// The timing (tempo, bars) is unchanged.
pub const kARAContentUpdateTimingScopeRemainsUnchanged: ARAContentUpdateFlags = 1 << 2;
/// The tuning is unchanged (added in 2.0 final).
pub const kARAContentUpdateTuningScopeRemainsUnchanged: ARAContentUpdateFlags = 1 << 3;
/// The harmony is unchanged (added in 2.0 final).
pub const kARAContentUpdateHarmonicScopeRemainsUnchanged: ARAContentUpdateFlags = 1 << 4;

/// A kind of content a reader can deliver.
pub type ARAContentType = ARAInt32;
/// Notes.
pub const kARAContentTypeNotes: ARAContentType = 10;
/// Tempo entries (time to quarter position).
pub const kARAContentTypeTempoEntries: ARAContentType = 20;
/// Bar signatures.
pub const kARAContentTypeBarSignatures: ARAContentType = 21;
/// The static tuning (added in 2.0 final).
pub const kARAContentTypeStaticTuning: ARAContentType = 31;
/// Key signatures (added in 2.0 final).
pub const kARAContentTypeKeySignatures: ARAContentType = 42;
/// Chords as written on a sheet (added in 2.0 final).
pub const kARAContentTypeSheetChords: ARAContentType = 45;

ara_struct! {
    /// A span of time to read content from.
    ARAContentTimeRange {
        /// Start in seconds.
        start: ARATimePosition,
        /// Length in seconds.
        duration: ARATimeDuration,
    }
}

/// How far a piece of content can be trusted.
pub type ARAContentGrade = ARAInt32;
/// Preliminary: nobody looked at it.
pub const kARAContentGradeInitial: ARAContentGrade = 0;
/// Found by analysis.
pub const kARAContentGradeDetected: ARAContentGrade = 1;
/// Corrected by the user.
pub const kARAContentGradeAdjusted: ARAContentGrade = 2;
/// Confirmed by the user.
pub const kARAContentGradeApproved: ARAContentGrade = 3;

ara_struct! {
    /// One point of a tempo map: the quarter position at a time.
    ARAContentTempoEntry {
        /// Time in seconds.
        timePosition: ARATimePosition,
        /// Position in quarter notes.
        quarterPosition: ARAQuarterPosition,
    }
}

ara_struct! {
    /// A time signature from a quarter position on.
    ARAContentBarSignature {
        /// Beats per bar.
        numerator: ARAInt32,
        /// Note value of a beat.
        denominator: ARAInt32,
        /// Where it starts, in quarter notes.
        position: ARAQuarterPosition,
    }
}

/// A pitch as a MIDI-style note number.
pub type ARAPitchNumber = ARAInt32;
/// The pitch number of a note with no pitch.
pub const kARAInvalidPitchNumber: ARAPitchNumber = i32::MIN;
/// The frequency of a note with no pitch.
pub const kARAInvalidFrequency: f32 = 0.0;
/// The concert pitch to assume when none is given.
pub const kARADefaultConcertPitchFrequency: f32 = 440.0;

ara_struct! {
    /// A detected note.
    ARAContentNote {
        /// Frequency in hertz.
        frequency: f32,
        /// Note number.
        pitchNumber: ARAPitchNumber,
        /// Loudness from 0 to 1.
        volume: f32,
        /// Start in seconds.
        startPosition: ARATimePosition,
        /// Length of the attack in seconds.
        attackDuration: ARATimeDuration,
        /// Length of the note in seconds.
        noteDuration: ARATimeDuration,
        /// Length of the sounding signal in seconds.
        signalDuration: ARATimeDuration,
    }
}

/// An index on the circle of fifths (added in 2.0 final).
pub type ARACircleOfFifthsIndex = ARAInt32;

ara_struct! {
    /// A tuning: twelve offsets in cents from equal temperament (added in 2.0 final).
    ARAContentTuning {
        /// Concert pitch in hertz.
        concertPitchFrequency: f32,
        /// The root of the tuning.
        root: ARACircleOfFifthsIndex,
        /// Offsets in cents, one per semitone from the root.
        tunings: [f32; 12],
        /// Name or null.
        name: ARAUtf8String,
    }
}

/// Whether an interval belongs to a key signature (added in 2.0 final).
pub type ARAKeySignatureIntervalUsage = ARAByte;
/// The interval is not part of the key.
pub const kARAKeySignatureIntervalUnused: ARAKeySignatureIntervalUsage = 0x00;
/// The interval is part of the key.
pub const kARAKeySignatureIntervalUsed: ARAKeySignatureIntervalUsage = 0xFF;

ara_struct! {
    /// A key signature from a position on (added in 2.0 final).
    ARAContentKeySignature {
        /// The root.
        root: ARACircleOfFifthsIndex,
        /// Which of the twelve intervals the key uses.
        intervals: [ARAKeySignatureIntervalUsage; 12],
        /// Name or null.
        name: ARAUtf8String,
        /// Where it starts, in quarter notes.
        position: ARAQuarterPosition,
    }
}

/// Whether and how an interval belongs to a chord (added in 2.0 final).
pub type ARAChordIntervalUsage = ARAByte;
/// Diatonic degree 1.
pub const kARAChordDiatonicDegree1: ARAChordIntervalUsage = 0x01;
/// Diatonic degree 2.
pub const kARAChordDiatonicDegree2: ARAChordIntervalUsage = 0x02;
/// Diatonic degree 3.
pub const kARAChordDiatonicDegree3: ARAChordIntervalUsage = 0x03;
/// Diatonic degree 4.
pub const kARAChordDiatonicDegree4: ARAChordIntervalUsage = 0x04;
/// Diatonic degree 5.
pub const kARAChordDiatonicDegree5: ARAChordIntervalUsage = 0x05;
/// Diatonic degree 6.
pub const kARAChordDiatonicDegree6: ARAChordIntervalUsage = 0x06;
/// Diatonic degree 7.
pub const kARAChordDiatonicDegree7: ARAChordIntervalUsage = 0x07;
/// Diatonic degree 9.
pub const kARAChordDiatonicDegree9: ARAChordIntervalUsage = 0x09;
/// Diatonic degree 11.
pub const kARAChordDiatonicDegree11: ARAChordIntervalUsage = 0x0B;
/// Diatonic degree 13.
pub const kARAChordDiatonicDegree13: ARAChordIntervalUsage = 0x0D;
/// The interval is used and has no degree.
pub const kARAChordIntervalUsed: ARAChordIntervalUsage = 0xFF;
/// The interval is not used.
pub const kARAChordIntervalUnused: ARAChordIntervalUsage = 0x00;

ara_struct! {
    /// A chord of a sheet from a position on (added in 2.0 final).
    ARAContentChord {
        /// The root.
        root: ARACircleOfFifthsIndex,
        /// The bass note.
        bass: ARACircleOfFifthsIndex,
        /// Which of the twelve intervals the chord uses.
        intervals: [ARAChordIntervalUsage; 12],
        /// Name or null.
        name: ARAUtf8String,
        /// Where it starts, in quarter notes.
        position: ARAQuarterPosition,
    }
}
