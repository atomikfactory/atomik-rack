//! `WorkflowCommand::ImportMidi`: new instrument tracks from a MIDI file, and optionally its
//! tempo map, meter map and markers, as **one undo step** planned on a scratch copy of the
//! document (a rejected import changes nothing).
//!
//! The file is parsed and converted outside the model (the app turns a file into
//! [`ImportedTrack`]s). Each imported track gets a new instrument of the given type, with its
//! console channel exactly as `CreateInstrument` makes it but without an armed track (the
//! track is added unarmed, so importing eight tracks does not arm eight), named after the
//! MIDI track when the name is not blank, and one clip on its note lane. The clip is validated
//! like `AddClip` (notes sorted, controller lanes canonical, ticks in range). Controller lanes
//! that belong to no clip (a channel of the file that has controllers and no notes) go to the
//! track's own lanes, as one `SetTrackControllers`; a track with nothing else gets no clip.
//!
//! A tempo or meter map replaces the song's; markers and ranges are **added** to the existing ones
//! (new ids). Chords replace the chords of the chord lane over the ticks they cover, and a key sets
//! the song key when the song has none; both are part of the same undo step. When a clip reaches past the song end, the end moves to the next bar line after it
//! (the song end only ever grows here).

use crate::DeviceKey;
use crate::console_cmd::Planner;
use crate::controller::ControllerLane;
use crate::harmony::{ChordEvent, Key};
use crate::history::{Edit, Swap};
use crate::song::{Clip, Marker, MeterEvent, RangeMarker, SongCommand, TempoEvent};
use crate::song_cmd::{check_markers, check_meter_map, check_ranges, check_tempo_map, new_track};
use crate::workflow_create::{CreateOptions, CreateSource, create_instrument};
use crate::{Command, DeviceSnapshot, Document, ModelError, RackDoc, rules};
use atomik_device_sdk::Registry;

/// One track to create from a MIDI file.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedTrack {
    /// The new device's name (a blank name keeps the instrument's own).
    pub name: String,
    /// The clip for the track's note lane (its id is ignored and allocated); `None` for a track
    /// that only has controller lanes.
    pub clip: Option<Clip>,
    /// The controller lanes the track holds outside its clips (see `Track::controllers`), in
    /// song ticks: a MIDI channel with controllers and no notes.
    pub controllers: Vec<ControllerLane>,
}

/// The sound of one imported track when it differs from the import's own instrument: another
/// instrument type, and/or a device patch loaded into the new device in the same undo step.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrackSound {
    /// The instrument type of this track; empty means [`MidiImport::instrument`].
    pub instrument: String,
    /// A device patch (a snapshot of exactly one device of the track's instrument type) the new
    /// device takes, params and all; `None` leaves the device as a new one.
    pub patch: Option<DeviceSnapshot>,
}

/// What `WorkflowCommand::ImportMidi` adds to the song.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MidiImport {
    /// The instrument type of every new track that has no [`TrackSound`] of its own (an
    /// instrument with a Notes input).
    pub instrument: String,
    /// Per-track sounds: entry `i` is for track `i`. Shorter than `tracks` (or empty, as a plain
    /// MIDI import has it) means the remaining tracks play `instrument`.
    pub sounds: Vec<TrackSound>,
    /// The tracks, in display order.
    pub tracks: Vec<ImportedTrack>,
    /// A tempo map to replace the song's (first event at tick 0).
    pub tempo: Option<Vec<TempoEvent>>,
    /// A meter map to replace the song's (first event at bar 1).
    pub meter: Option<Vec<MeterEvent>>,
    /// Markers to add, as `(tick, name)` (names trimmed, non-empty, at most 64 characters).
    pub markers: Vec<(i64, String)>,
    /// Ranges to add, as `(start, end, name)` (`start < end`; names as for markers).
    pub ranges: Vec<(i64, i64, String)>,
    /// Chords for the chord lane (sorted, not overlapping): they replace the lane's chords over
    /// the ticks from the first one's start to the last one's end.
    pub chords: Vec<ChordEvent>,
    /// The song key, used only when the song has none.
    pub key: Option<Key>,
}

/// Adds to `p` a new instrument from `source` (a built-in type or a plugin) with its console
/// channel and an unarmed song track, as `CreateInstrument` makes it but without arming; with
/// `patch` the device takes it, and a `name` that is not blank renames it. Returns the new
/// device's key.
pub(crate) fn push_instrument_track(
    p: &mut Planner<'_>,
    registry: &Registry,
    source: &CreateSource,
    patch: Option<&DeviceSnapshot>,
    name: &str,
) -> Result<DeviceKey, ModelError> {
    let options = CreateOptions {
        route: true,
        skip_track: true,
        disarm: Vec::new(),
    };
    let key: DeviceKey = match source {
        CreateSource::Type(instrument) => rules::generate_key(p.doc(), instrument),
        CreateSource::Plugin { layout, .. } => rules::generate_key_with_base_in(
            &p.doc().devices,
            &crate::plugin::key_base_of_name(&layout.name),
        ),
    };
    let source = source.clone();
    let index = p.doc().devices.len();
    let add = create_instrument(
        p.doc(),
        registry,
        index,
        &source,
        Some(key.clone()),
        &options,
    )?;
    p.push(add);
    if let Some(patch) = patch {
        let apply = crate::device_patch::plan_apply(p.doc(), registry, &key, patch)?;
        p.push(apply);
    }
    let name = name.trim();
    if !name.is_empty() {
        let old = rules::resolve(p.doc(), &key)?.name.clone();
        p.push(Edit::Swap(Swap::Name {
            key: key.clone(),
            old,
            new: name.to_owned(),
        }));
    }
    let index = p.doc().song.tracks.len();
    p.push(Edit::Track {
        index,
        old: None,
        new: Some(new_track(key.clone())),
    });
    Ok(key)
}

/// Plans the import (module docs).
pub(crate) fn plan(
    doc: &RackDoc,
    registry: &Registry,
    import: MidiImport,
) -> Result<Edit, ModelError> {
    if import.tracks.is_empty()
        && import.tempo.is_none()
        && import.meter.is_none()
        && import.markers.is_empty()
        && import.ranges.is_empty()
        && import.chords.is_empty()
        && import.key.is_none()
    {
        return Err(ModelError::BadSong(
            "the MIDI import has nothing in it".into(),
        ));
    }
    let mut p = Planner::new(doc, registry);
    if import.sounds.len() > import.tracks.len() {
        return Err(ModelError::BadSong(
            "the MIDI import has more track sounds than tracks".into(),
        ));
    }
    let mut sounds = import.sounds.into_iter();
    for t in import.tracks {
        let sound = sounds.next().unwrap_or_default();
        let instrument = if sound.instrument.is_empty() {
            import.instrument.clone()
        } else {
            sound.instrument
        };
        let key = push_instrument_track(
            &mut p,
            registry,
            &CreateSource::Type(instrument),
            sound.patch.as_ref(),
            &t.name,
        )?;
        if let Some(clip) = t.clip {
            let add_clip = Command::Song(SongCommand::AddClip {
                device: key.clone(),
                lane: 0,
                clip,
            });
            p.push(Document::plan(p.doc(), add_clip, registry)?.0);
        }
        if !t.controllers.is_empty() {
            let own = Command::Song(SongCommand::SetTrackControllers {
                device: key,
                lanes: t.controllers,
                merge: None,
            });
            p.push(Document::plan(p.doc(), own, registry)?.0);
        }
    }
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
    if !import.markers.is_empty() {
        let old = p.doc().song.markers.clone();
        let first = p.doc().song.next_marker_id();
        let mut new = old.clone();
        new.extend(
            import
                .markers
                .into_iter()
                .zip(first..)
                .map(|((tick, name), id)| Marker {
                    id,
                    tick,
                    name,
                    color: None,
                }),
        );
        p.push(Edit::Markers {
            old,
            new: check_markers(new)?,
        });
    }
    if !import.ranges.is_empty() {
        let old = p.doc().song.ranges.clone();
        let first = p.doc().song.next_range_id();
        let mut new = old.clone();
        new.extend(
            import
                .ranges
                .into_iter()
                .zip(first..)
                .map(|((start, end, name), id)| RangeMarker {
                    id,
                    start,
                    end,
                    name,
                    color: None,
                }),
        );
        p.push(Edit::Ranges {
            old,
            new: check_ranges(new)?,
        });
    }
    let key = import.key.filter(|_| p.doc().song.harmony.key.is_none());
    if !import.chords.is_empty() || key.is_some() {
        let old = p.doc().song.harmony.clone();
        let mut new = old.clone();
        if let Some(k) = key {
            new = new.with_key(Some(k)).map_err(ModelError::OutOfRange)?;
        }
        if let (Some(first), Some(last)) = (import.chords.first(), import.chords.last()) {
            new = new
                .with_chords_in_range((first.tick, last.end()), &import.chords, false)
                .map_err(ModelError::OutOfRange)?;
        }
        new.check().map_err(ModelError::OutOfRange)?;
        p.push(Edit::Harmony {
            old: Box::new(old),
            new: Box::new(new),
        });
    }
    // The song End follows the clips: applying the step moves it out to the next bar line.
    Ok(p.finish())
}
