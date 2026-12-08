//! `WorkflowCommand::ImportProject`: the arrangement of another DAW's song (instrument tracks
//! with their note clips, audio tracks with their audio clips, the tempo and meter maps and the
//! loop) as **one undo step**, planned on a scratch copy of the document (a rejected import
//! changes nothing).
//!
//! The song file is read and mapped outside the model (the app turns a file into a
//! [`ProjectImport`] and registers the audio it holds as assets first). Each instrument track is
//! made as `ImportMidi` makes its tracks (a new instrument with its console channel and an
//! unarmed track, named after the source track); each audio track as `AddAudioTrack` makes it.
//! Clips are validated like `AddClip` and `AddAudioClip`. A tempo or meter map replaces the
//! song's; the loop range is set and left as it was switched (on or off). When a clip reaches
//! past the song end, the end moves out to the next bar line after it.

use crate::DeviceKey;
use crate::console_cmd::Planner;
use crate::history::Edit;
use crate::midi_import::push_instrument_track;
use crate::song::{AUDIO_TRACK_TYPE, Clip, FadeCurve, MeterEvent, SongCommand, TempoEvent};
use crate::song_cmd::{check_meter_map, check_tempo_map};
use crate::{Command, CreateSource, Document, ModelError, PluginCommand, RackDoc, rules};
use atomik_device_sdk::{PluginStateBlob, Registry};

/// An audio clip of an imported audio track.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectAudioClip {
    /// Song tick of the clip start.
    pub start: i64,
    /// Length in ticks (> 0).
    pub length: i64,
    /// Asset id (registered before the import, see `Command::RegisterAsset`).
    pub asset: String,
    /// First asset frame played.
    pub source_offset: u64,
    /// Clip gain in dB.
    pub gain_db: f32,
}

/// What one imported track holds.
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectTrackContent {
    /// A new instrument with note clips on its first note lane (each clip's id is ignored and
    /// allocated).
    Notes {
        /// The instrument: a built-in type with a Notes input, or a plugin instrument.
        source: CreateSource,
        /// A plugin instrument's saved state, set in the same undo step (`None` keeps the
        /// plugin's own default).
        state: Option<PluginStateBlob>,
        /// Note clips.
        clips: Vec<Clip>,
    },
    /// A new audio track with audio clips.
    Audio {
        /// Audio clips.
        clips: Vec<ProjectAudioClip>,
    },
}

/// One track to create.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectTrack {
    /// The new device's name (a blank name keeps the device's own).
    pub name: String,
    /// What it holds.
    pub content: ProjectTrackContent,
}

/// What `WorkflowCommand::ImportProject` adds to the song.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProjectImport {
    /// The tracks, in display order.
    pub tracks: Vec<ProjectTrack>,
    /// A tempo map to replace the song's (first event at tick 0).
    pub tempo: Option<Vec<TempoEvent>>,
    /// A meter map to replace the song's (first event at bar 1).
    pub meter: Option<Vec<MeterEvent>>,
    /// The loop range `[start, end)` to set (`start < end`).
    pub loop_range: Option<(i64, i64)>,
}

/// Plans the import (module docs).
pub(crate) fn plan(
    doc: &RackDoc,
    registry: &Registry,
    import: ProjectImport,
) -> Result<Edit, ModelError> {
    if import.tracks.is_empty()
        && import.tempo.is_none()
        && import.meter.is_none()
        && import.loop_range.is_none()
    {
        return Err(ModelError::BadSong(
            "the project import has nothing in it".into(),
        ));
    }
    let mut p = Planner::new(doc, registry);
    // The maps first: they are what the clips were placed against.
    if let Some(map) = import.tempo {
        check_tempo_map(&map).map_err(ModelError::OutOfRange)?;
        p.push(Edit::TempoMap {
            old: p.doc().song.tempo.clone(),
            new: map,
        });
    }
    if let Some(map) = import.meter {
        check_meter_map(&map).map_err(ModelError::OutOfRange)?;
        p.push(Edit::MeterMap {
            old: p.doc().song.meter.clone(),
            new: map,
        });
    }
    for t in import.tracks {
        match t.content {
            ProjectTrackContent::Notes {
                source,
                state,
                clips,
            } => {
                let key = push_instrument_track(&mut p, registry, &source, None, &t.name)?;
                if let Some(state) = state {
                    let set = Command::Plugin(PluginCommand::SetState {
                        device: key.clone(),
                        state,
                        merge: None,
                    });
                    p.push(Document::plan(p.doc(), set, registry)?.0);
                }
                for clip in clips {
                    let add = Command::Song(SongCommand::AddClip {
                        device: key.clone(),
                        lane: 0,
                        clip,
                    });
                    p.push(Document::plan(p.doc(), add, registry)?.0);
                }
            }
            ProjectTrackContent::Audio { clips } => {
                let key: DeviceKey = rules::generate_key(p.doc(), AUDIO_TRACK_TYPE);
                let name = t.name.trim();
                let add = Command::Song(SongCommand::AddAudioTrack {
                    name: (!name.is_empty()).then(|| name.to_owned()),
                });
                p.push(Document::plan(p.doc(), add, registry)?.0);
                for c in clips {
                    let add = Command::Song(SongCommand::AddAudioClip {
                        device: key.clone(),
                        start: c.start,
                        length: c.length,
                        asset: c.asset,
                        source_offset: c.source_offset,
                        gain_db: c.gain_db,
                        fade_in: 0,
                        fade_out: 0,
                        fade_curve: FadeCurve::Linear,
                    });
                    p.push(Document::plan(p.doc(), add, registry)?.0);
                }
            }
        }
    }
    if let Some(range) = import.loop_range {
        let enabled = p.doc().song.loop_enabled;
        let set = Command::Song(SongCommand::SetLoop { range, enabled });
        p.push(Document::plan(p.doc(), set, registry)?.0);
    }
    Ok(p.finish())
}
