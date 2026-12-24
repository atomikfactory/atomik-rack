//! Validation of song commands and their translation into reversible edits.

use crate::WriteMode;
use crate::audio_edit::{slice_envelope, split_envelope};
use crate::console_cmd::{Planner, add_channel, console_available, is_instrument};
use crate::controller::{canonical, check_lanes};
use crate::history::{Edit, Swap};
use crate::param_lane::{canonical_params, check_param_shape, check_param_targets};
use crate::song::{
    AUDIO_GAIN_DB_MAX, AUDIO_GAIN_DB_MIN, AUDIO_TRACK_TYPE, AudioClipContent, BEAT_UNITS, Clip,
    ClipContent, ClipId, FadeCurve, GainPoint, Lane, LaneKind, MAX_AUDIO_FRAMES, MAX_BEATS_PER_BAR,
    MAX_CLIP_NAME_CHARS, MAX_GAIN_POINTS, MAX_LANE_NAME_CHARS, MAX_LOOP_REPEATS, MAX_MARKER_NAME,
    MAX_NOTE_LANES, MAX_TICK, Marker, MetaChange, MeterEvent, PATTERN_OFFSET_MAX, RangeMarker,
    SongCommand, TempoEvent, Track,
};
use crate::steps::PATTERN_PARAM;
use crate::{
    Cable, DeviceKey, INTERFACE_KEY, ModelError, RackDevice, RackDoc, SocketRef, TEMPO_MAX,
    TEMPO_MIN, rules,
};
use atomik_core::compile_meter;
use atomik_device_sdk::{DeviceDescriptor, Direction, Registry, SocketKind};
use std::collections::BTreeMap;

/// Notes a clip needs before a content change is stored as a sparse edit instead of the whole
/// clip twice over.
const SPARSE_MIN_NOTES: usize = 2048;

/// The edit that gives clip `c` (on `lane` of `device`) the `content`. A note clip whose list
/// keeps its length and changes in at most an eighth of its positions (a transpose, a velocity
/// or length change of a selection, a nudge that reorders nothing) becomes an [`Edit::Notes`]
/// holding only the changed notes, so an inspector step on a very large clip keeps a few notes
/// in the undo history, not the whole list; anything else replaces the clip.
fn content_edit(device: DeviceKey, lane: usize, c: &Clip, content: ClipContent) -> Edit {
    if let (ClipContent::Notes(old), ClipContent::Notes(new)) = (&c.content, &content)
        && old.len() >= SPARSE_MIN_NOTES
        && old.len() == new.len()
    {
        let limit = old.len() / 8;
        let mut was = Vec::new();
        let mut now = Vec::new();
        for (i, (a, b)) in old.iter().zip(new.iter()).enumerate() {
            if a != b {
                if was.len() >= limit {
                    was.clear();
                    break;
                }
                was.push((i, *a));
                now.push((i, *b));
            }
        }
        if !was.is_empty() {
            return Edit::Notes {
                device,
                lane,
                clip: c.id,
                old: was,
                new: now,
            };
        }
    }
    Edit::Clip {
        device,
        lane,
        old: Some(c.clone()),
        new: Some(Clip {
            content,
            ..c.clone()
        }),
    }
}

pub(crate) fn bad(message: impl Into<String>) -> ModelError {
    ModelError::BadSong(message.into())
}

pub(crate) fn range(message: impl Into<String>) -> ModelError {
    ModelError::OutOfRange(message.into())
}

/// True if the device type has a Notes input (a track can play it).
pub(crate) fn has_notes_input(desc: &DeviceDescriptor) -> bool {
    desc.sockets
        .iter()
        .any(|s| s.kind == SocketKind::Notes && s.direction == Direction::Input)
}

/// True if the device type is the audio track player (a track on it has an audio lane).
pub(crate) fn is_audio_track_type(desc: &DeviceDescriptor) -> bool {
    desc.type_id == AUDIO_TRACK_TYPE
}

/// The descriptor of device `key`, which must exist.
pub(crate) fn device_descriptor(
    doc: &RackDoc,
    registry: &Registry,
    key: &DeviceKey,
) -> Result<&'static DeviceDescriptor, ModelError> {
    rules::descriptor(registry, &rules::device(doc, key)?.type_id)
}

/// A new, empty track for `device`: just the note lane.
pub(crate) fn new_track(device: DeviceKey) -> Track {
    Track {
        device,
        muted: false,
        solo: false,
        armed: false,
        chase: true,
        notes_to: None,
        direct_record: false,
        lane_split: None,
        controllers: Vec::new(),
        groove: None,
        frozen: None,
        lanes: vec![Lane::notes()],
    }
}

/// A new, empty note track for `device`, entering at the top of the player chain that already
/// feeds the device (its own device when none does).
pub(crate) fn new_note_track(doc: &RackDoc, registry: &Registry, device: DeviceKey) -> Track {
    Track {
        notes_to: crate::workflow_create::stack_top(doc, registry, &device),
        direct_record: false,
        lane_split: None,
        ..new_track(device)
    }
}

/// A new, empty audio track for `device`: just the audio lane.
pub(crate) fn new_audio_track(device: DeviceKey) -> Track {
    Track {
        device,
        muted: false,
        solo: false,
        armed: false,
        chase: true,
        notes_to: None,
        direct_record: false,
        lane_split: None,
        controllers: Vec::new(),
        groove: None,
        frozen: None,
        lanes: vec![Lane::audio()],
    }
}

/// A new track for `device` (one without a Notes input: a channel strip, an effect) that holds
/// the automation lane `lane` and nothing else: no note lane, not armed, not soloed.
pub(crate) fn new_automation_track(device: DeviceKey, lane: Lane) -> Track {
    Track {
        device,
        muted: false,
        solo: false,
        armed: false,
        chase: true,
        notes_to: None,
        direct_record: false,
        lane_split: None,
        controllers: Vec::new(),
        groove: None,
        frozen: None,
        lanes: vec![lane],
    }
}

/// Lane `lane` of `track`, which must be a note lane.
pub(crate) fn note_lane_of(track: &Track, lane: usize) -> Result<&Lane, ModelError> {
    let device = &track.device;
    let l = track
        .lanes
        .get(lane)
        .ok_or_else(|| bad(format!("{device} has no lane {lane}")))?;
    if !l.kind.is_notes() {
        return Err(bad(format!("lane {lane} of {device} is not a note lane")));
    }
    Ok(l)
}

/// Lane `lane` of `track`, which must be a note lane or a lane of an audio track (a stack lane).
pub(crate) fn stack_lane_of(track: &Track, lane: usize) -> Result<&Lane, ModelError> {
    let device = &track.device;
    let l = track
        .lanes
        .get(lane)
        .ok_or_else(|| bad(format!("{device} has no lane {lane}")))?;
    if !track.is_stack_lane(lane) {
        return Err(bad(format!(
            "lane {lane} of {device} is not a note or audio lane"
        )));
    }
    Ok(l)
}

/// A note lane name: trimmed; blank or `None` is no name.
fn checked_lane_name(name: Option<String>) -> Result<Option<String>, ModelError> {
    let Some(name) = name else { return Ok(None) };
    let name = name.trim();
    if name.chars().count() > MAX_LANE_NAME_CHARS {
        return Err(range(format!(
            "a lane name has at most {MAX_LANE_NAME_CHARS} characters"
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(bad("a lane name cannot contain control characters"));
    }
    Ok((!name.is_empty()).then(|| name.to_owned()))
}

pub(crate) fn track_index(doc: &RackDoc, device: &DeviceKey) -> Result<usize, ModelError> {
    doc.song
        .tracks
        .iter()
        .position(|t| &t.device == device)
        .ok_or_else(|| bad(format!("{device} has no track")))
}

/// `0 <= x <= MAX_TICK`.
pub(crate) fn tick_ok(x: i64) -> bool {
    (0..=MAX_TICK).contains(&x)
}

/// `0 < x <= MAX_TICK`.
pub(crate) fn length_ok(x: i64) -> bool {
    (1..=MAX_TICK).contains(&x)
}

/// Checks clip geometry: ticks in range, positive lengths, bounded loop repetitions.
pub(crate) fn check_geometry(
    start: i64,
    length: i64,
    offset: i64,
    loop_length: Option<i64>,
) -> Result<(), String> {
    if !tick_ok(start) {
        return Err(format!("clip start {start} is outside 0..={MAX_TICK}"));
    }
    if !length_ok(length) {
        return Err(format!(
            "clip length {length} must be greater than 0 and at most {MAX_TICK}"
        ));
    }
    if !tick_ok(offset) {
        return Err(format!("clip offset {offset} is outside 0..={MAX_TICK}"));
    }
    if let Some(n) = loop_length {
        if !length_ok(n) {
            return Err(format!(
                "loop length {n} must be greater than 0 and at most {MAX_TICK}"
            ));
        }
        if length > n * MAX_LOOP_REPEATS {
            return Err(format!(
                "clip length {length} holds more than {MAX_LOOP_REPEATS} repetitions of its loop ({n})"
            ));
        }
    }
    Ok(())
}

/// Checks one note; `Err` names what is wrong.
pub(crate) fn check_note(tick: i64, length: i64, key: u8, velocity: f32) -> Result<(), String> {
    if !tick_ok(tick) {
        return Err(format!("note tick {tick} is outside 0..={MAX_TICK}"));
    }
    if !length_ok(length) {
        return Err(format!(
            "note length {length} must be greater than 0 and at most {MAX_TICK}"
        ));
    }
    if key > 127 {
        return Err(format!("note key {key} is outside 0..=127"));
    }
    if !(velocity > 0.0 && velocity <= 1.0) {
        return Err(format!("note velocity {velocity} is outside (0, 1]"));
    }
    Ok(())
}

/// Validates content against the lane kind; automation values are clamped by the param's
/// descriptor. Returns the normalized content.
pub(crate) fn check_content(
    doc: &RackDoc,
    content: ClipContent,
    kind: &LaneKind,
    desc: &DeviceDescriptor,
) -> Result<ClipContent, ModelError> {
    match (content, kind) {
        (ClipContent::Audio(a), LaneKind::Audio) => {
            check_audio(doc, &a)?;
            Ok(ClipContent::Audio(a))
        }
        (ClipContent::Notes(notes), LaneKind::Notes) => {
            for (i, n) in notes.iter().enumerate() {
                check_note(n.tick, n.length, n.key, n.velocity).map_err(range)?;
                if i > 0 && (notes[i - 1].tick, notes[i - 1].key) >= (n.tick, n.key) {
                    return Err(bad(format!(
                        "notes must be sorted by (tick, key) without duplicates (note {i})"
                    )));
                }
            }
            Ok(ClipContent::Notes(notes))
        }
        (ClipContent::Automation(mut points), LaneKind::Automation(param)) => {
            // A dead plugin param has no descriptor: its values are kept as they are.
            let p = crate::console_vca::lane_param(desc, param);
            if p.is_none() && !crate::plugin::is_dead_plugin_param(desc, param) {
                return Err(ModelError::UnknownKey(param.clone()));
            }
            for i in 0..points.len() {
                let pt = &mut points[i];
                if !tick_ok(pt.tick) {
                    return Err(range(format!(
                        "point tick {} is outside 0..={MAX_TICK}",
                        pt.tick
                    )));
                }
                if pt.value.is_nan() {
                    return Err(range(format!("point {i} value is NaN")));
                }
                if let Some(p) = p {
                    pt.value = p.clamp(pt.value);
                }
                if i > 0 && points[i - 1].tick >= points[i].tick {
                    return Err(bad(format!(
                        "points must be sorted by tick without duplicates (point {i})"
                    )));
                }
            }
            Ok(ClipContent::Automation(points))
        }
        (ClipContent::Audio(_), LaneKind::Notes) => Err(bad("audio content on the note lane")),
        (ClipContent::Audio(_), LaneKind::Automation(p)) => {
            Err(bad(format!("audio content on the {p} lane")))
        }
        (_, LaneKind::Audio) => Err(bad("note or automation content on the audio lane")),
        (_, LaneKind::Notes) => Err(bad("automation content on the note lane")),
        (_, LaneKind::Automation(p)) => Err(bad(format!("note content on the {p} lane"))),
    }
}

/// Checks audio clip content against the pool: the asset exists, the source offset is inside
/// it, the gain is finite and in range, the fades are bounded.
pub(crate) fn check_audio(doc: &RackDoc, a: &AudioClipContent) -> Result<(), ModelError> {
    if let Some(id) = a.ara {
        let edit = doc.ara.edits.get(&id).ok_or_else(|| {
            ModelError::BadAra(format!(
                "the clip names ARA edit {} that does not exist",
                id.0
            ))
        })?;
        if edit.asset != a.asset {
            return Err(ModelError::BadAra(format!(
                "the clip plays {} but ARA edit {} was made from {}",
                a.asset, id.0, edit.asset
            )));
        }
        if !a.pitch_edits.is_empty() {
            return Err(ModelError::BadAra(
                "a clip edited with an ARA plugin takes no pitch edits".into(),
            ));
        }
    }
    let meta = doc
        .assets
        .get(&a.asset)
        .ok_or_else(|| ModelError::MissingAsset(a.asset.clone()))?;
    if a.source_offset > meta.frames {
        return Err(range(format!(
            "source offset {} is beyond the asset's {} frames",
            a.source_offset, meta.frames
        )));
    }
    if !(AUDIO_GAIN_DB_MIN..=AUDIO_GAIN_DB_MAX).contains(&a.gain_db) {
        return Err(range(format!(
            "gain {} dB is outside {AUDIO_GAIN_DB_MIN}..={AUDIO_GAIN_DB_MAX}",
            a.gain_db
        )));
    }
    for (name, frames) in [("fade in", a.fade_in), ("fade out", a.fade_out)] {
        if frames > MAX_AUDIO_FRAMES {
            return Err(range(format!(
                "{name} of {frames} frames is above {MAX_AUDIO_FRAMES}"
            )));
        }
    }
    a.warp.validate().map_err(range)?;
    crate::validate_pitch_edits(&a.pitch_edits, meta.frames, meta.sample_rate).map_err(range)?;
    check_envelope(&a.envelope)
}

/// The frames a fade or an envelope point of an audio clip may span: the clip's length (the
/// first repetition's, for a looped clip) at the song's tempo. The stored fade lengths and
/// envelope frames are a request: flattening clamps them to the span of each played piece.
pub(crate) fn audio_span_frames(
    doc: &RackDoc,
    start: i64,
    length: i64,
    loop_length: Option<i64>,
) -> u64 {
    let span = loop_length.map_or(length, |l| l.min(length));
    let clock = doc.song.frame_clock(doc.sample_rate);
    clock.at(start.saturating_add(span)) - clock.at(start)
}

/// Checks the fades and envelope points of audio content against the `span` of its clip in
/// frames (see [`audio_span_frames`]).
pub(crate) fn check_audio_span(a: &AudioClipContent, span: u64) -> Result<(), ModelError> {
    for (name, frames) in [("fade in", a.fade_in), ("fade out", a.fade_out)] {
        if frames > span {
            return Err(range(format!(
                "{name} of {frames} frames is longer than the clip's {span} frames"
            )));
        }
    }
    if let Some((i, p)) = a.envelope.iter().enumerate().find(|(_, p)| p.frame > span) {
        return Err(range(format!(
            "envelope point {i} at frame {} is past the clip's {span} frames",
            p.frame
        )));
    }
    Ok(())
}

/// Clamps the fades and envelope of audio content to the `span` of its clip in frames; returns
/// whether anything changed. The envelope keeps its shape inside the span.
pub(crate) fn clamp_audio_span(a: &mut AudioClipContent, span: u64) -> bool {
    let mut changed = false;
    for f in [&mut a.fade_in, &mut a.fade_out] {
        if *f > span {
            *f = span;
            changed = true;
        }
    }
    if a.envelope.iter().any(|p| p.frame > span) {
        a.envelope = slice_envelope(&a.envelope, 0, span);
        changed = true;
    }
    changed
}

/// Checks a gain envelope: at most [`MAX_GAIN_POINTS`] points, strictly increasing frames
/// within [`MAX_AUDIO_FRAMES`], finite gains in range.
pub(crate) fn check_envelope(points: &[GainPoint]) -> Result<(), ModelError> {
    if points.len() > MAX_GAIN_POINTS {
        return Err(range(format!(
            "{} envelope points is above the {MAX_GAIN_POINTS} allowed",
            points.len()
        )));
    }
    for (i, p) in points.iter().enumerate() {
        if p.frame > MAX_AUDIO_FRAMES {
            return Err(range(format!(
                "envelope point {i} at frame {} is above {MAX_AUDIO_FRAMES}",
                p.frame
            )));
        }
        if !(AUDIO_GAIN_DB_MIN..=AUDIO_GAIN_DB_MAX).contains(&p.gain_db) {
            return Err(range(format!(
                "envelope point {i} gain {} dB is outside {AUDIO_GAIN_DB_MIN}..={AUDIO_GAIN_DB_MAX}",
                p.gain_db
            )));
        }
        if i > 0 && points[i - 1].frame >= p.frame {
            return Err(range(format!(
                "envelope point {i} is not after point {}",
                i - 1
            )));
        }
    }
    Ok(())
}

/// Audio clips keep their position in ticks only: no content offset (its source offset is in its
/// content). A loop is allowed, but a reversed clip cannot loop.
pub(crate) fn check_audio_shape(
    offset: i64,
    loop_length: Option<i64>,
    reverse: bool,
) -> Result<(), ModelError> {
    if offset != 0 {
        return Err(range(
            "an audio clip has no content offset (its source offset is in its content)",
        ));
    }
    if reverse && loop_length.is_some() {
        return Err(range("a reversed audio clip cannot loop"));
    }
    Ok(())
}

/// The audio lane of `device`'s track.
pub(crate) fn audio_lane(doc: &RackDoc, device: &DeviceKey) -> Result<usize, ModelError> {
    doc.song.tracks[track_index(doc, device)?]
        .audio_lane()
        .ok_or_else(|| bad(format!("{device} is not an audio track")))
}

/// Plans `AddAudioTrack` (see the command docs).
///
/// The track goes to the end of the list, or right after the track of `after`.
pub(crate) fn add_audio_track(
    doc: &RackDoc,
    registry: &Registry,
    name: Option<String>,
    after: Option<&DeviceKey>,
) -> Result<Edit, ModelError> {
    let desc = rules::descriptor(registry, AUDIO_TRACK_TYPE)?;
    if name.as_ref().is_some_and(|n| n.trim().is_empty()) {
        return Err(bad("an audio track name cannot be blank"));
    }
    let key = rules::generate_key(doc, AUDIO_TRACK_TYPE);
    let insert = Edit::Insert {
        index: doc.devices.len(),
        device: RackDevice {
            key: key.clone(),
            type_id: AUDIO_TRACK_TYPE.to_owned(),
            name: name.unwrap_or_else(|| rules::unique_name(doc, desc.name)),
            params: BTreeMap::new(),
            folded: false,
            color: None,
            zones: Vec::new(),
            steps: None,
            curves: None,
            drums: None,
            inner: None,
            plugin: None,
            column: 0,
            patch_name: String::new(),
            skin: String::new(),
            midi_out: None,
            headphone: None,
            mods: Vec::new(),
        },
        cables: Vec::new(),
    };
    let mut p = Planner::new(doc, registry);
    p.push(insert.clone());
    if is_instrument(registry, AUDIO_TRACK_TYPE) && console_available(registry) {
        // As `AddDevice` does: a channel that cannot be wired leaves the plain device.
        let mut with_channel = Planner::new(doc, registry);
        with_channel.push(insert);
        if add_channel(&mut with_channel, &key).is_ok() {
            p = with_channel;
        }
    }
    let index = match after {
        Some(source) => track_index(doc, source)? + 1,
        None => p.doc().song.tracks.len(),
    };
    p.push(Edit::Track {
        index,
        old: None,
        new: Some(new_audio_track(key.clone())),
    });
    let inputs = p.doc().input_channels;
    for (input, socket) in [(1u16, "in_l"), (2, "in_r")] {
        if inputs == 0 {
            break;
        }
        p.connect(Cable {
            from: SocketRef {
                device: DeviceKey(INTERFACE_KEY.to_owned()),
                socket: format!("in_{}", input.min(inputs)),
            },
            to: SocketRef {
                device: key.clone(),
                socket: socket.to_owned(),
            },
        })?;
    }
    Ok(p.finish())
}

/// Checks a tempo map: non-empty, first at tick 0, strictly increasing ticks, tempos in range.
pub(crate) fn check_tempo_map(map: &[TempoEvent]) -> Result<(), String> {
    let first = map
        .first()
        .ok_or("the tempo map needs at least one event")?;
    if first.tick != 0 {
        return Err(format!("the first tempo event is at {}, not 0", first.tick));
    }
    for (i, e) in map.iter().enumerate() {
        if !tick_ok(e.tick) || (i > 0 && map[i - 1].tick >= e.tick) {
            return Err(format!(
                "tempo event {i}: ticks must increase strictly within 0..={MAX_TICK}"
            ));
        }
        if !(TEMPO_MIN..=TEMPO_MAX).contains(&e.bpm) {
            return Err(format!(
                "tempo event {i}: {} BPM is outside {TEMPO_MIN}..={TEMPO_MAX}",
                e.bpm
            ));
        }
        if e.ramp && i + 1 == map.len() {
            return Err(format!(
                "tempo event {i}: the last event cannot ramp (there is no next event)"
            ));
        }
    }
    Ok(())
}

/// Checks a meter map: first at bar 1, bars strictly increasing, signatures supported.
pub(crate) fn check_meter_map(map: &[MeterEvent]) -> Result<(), String> {
    let segments = compile_meter(map).map_err(|e| e.to_string())?;
    if segments.last().is_some_and(|s| s.tick > MAX_TICK) {
        return Err(format!(
            "meter changes must lie within 0..={MAX_TICK} ticks"
        ));
    }
    Ok(())
}

/// True for a marker name the model accepts: trimmed, non-empty, at most
/// [`MAX_MARKER_NAME`] characters.
pub(crate) fn name_ok(name: &str) -> bool {
    name == name.trim() && !name.is_empty() && name.chars().count() <= MAX_MARKER_NAME
}

fn check_name(what: &str, i: usize, name: &str) -> Result<(), ModelError> {
    if name_ok(name) {
        Ok(())
    } else {
        Err(bad(format!(
            "{what} {i}: the name must be trimmed, non-empty and at most {MAX_MARKER_NAME} characters"
        )))
    }
}

fn check_ids(what: &str, ids: impl Iterator<Item = u32>) -> Result<(), ModelError> {
    let mut seen = std::collections::BTreeSet::new();
    for (i, id) in ids.enumerate() {
        if !seen.insert(id) {
            return Err(bad(format!("{what} {i}: id {id} is used twice")));
        }
    }
    Ok(())
}

/// Validates a marker list and returns it sorted by `(tick, id)`.
pub(crate) fn check_markers(mut markers: Vec<Marker>) -> Result<Vec<Marker>, ModelError> {
    for (i, m) in markers.iter().enumerate() {
        if !tick_ok(m.tick) {
            return Err(range(format!(
                "marker {i}: tick {} is outside 0..={MAX_TICK}",
                m.tick
            )));
        }
        check_name("marker", i, &m.name)?;
    }
    check_ids("marker", markers.iter().map(|m| m.id))?;
    markers.sort_by_key(|m| (m.tick, m.id));
    Ok(markers)
}

/// Validates track heights (each within the limits) and drops the entries of devices that
/// have no track in `song`.
pub(crate) fn check_track_heights(
    song: &crate::song::Song,
    heights: std::collections::BTreeMap<DeviceKey, u16>,
) -> Result<std::collections::BTreeMap<DeviceKey, u16>, ModelError> {
    use crate::song::{MAX_TRACK_HEIGHT, MIN_TRACK_HEIGHT};
    for (key, h) in &heights {
        if !(MIN_TRACK_HEIGHT..=MAX_TRACK_HEIGHT).contains(h) {
            return Err(range(format!(
                "track {:?}: height {h} is outside {MIN_TRACK_HEIGHT}..={MAX_TRACK_HEIGHT}",
                key.0
            )));
        }
    }
    Ok(heights
        .into_iter()
        .filter(|(key, _)| song.tracks.iter().any(|t| &t.device == key))
        .collect())
}

/// Validates a range list and returns it sorted by `(start, id)`.
pub(crate) fn check_ranges(mut ranges: Vec<RangeMarker>) -> Result<Vec<RangeMarker>, ModelError> {
    for (i, r) in ranges.iter().enumerate() {
        if !tick_ok(r.start) {
            return Err(range(format!(
                "range {i}: start {} is outside 0..={MAX_TICK}",
                r.start
            )));
        }
        if !tick_ok(r.end) || r.end <= r.start {
            return Err(range(format!(
                "range {i}: end {} must be above the start ({}) and within {MAX_TICK}",
                r.end, r.start
            )));
        }
        check_name("range", i, &r.name)?;
    }
    check_ids("range", ranges.iter().map(|r| r.id))?;
    ranges.sort_by_key(|r| (r.start, r.id));
    Ok(ranges)
}

/// Checks a time signature.
pub(crate) fn check_meter(beats_per_bar: u8, beat_unit: u8) -> Result<(), String> {
    if !(1..=MAX_BEATS_PER_BAR).contains(&beats_per_bar) {
        return Err(format!(
            "{beats_per_bar} beats per bar is outside 1..={MAX_BEATS_PER_BAR}"
        ));
    }
    if !BEAT_UNITS.contains(&beat_unit) {
        return Err(format!("beat unit {beat_unit} must be 2, 4, 8 or 16"));
    }
    Ok(())
}

/// Checks a loop range `[start, end)`.
pub(crate) fn check_loop(start: i64, end: i64) -> Result<(), String> {
    if !(tick_ok(start) && tick_ok(end) && start < end) {
        return Err(format!(
            "loop [{start}, {end}) needs 0 <= start < end <= {MAX_TICK}"
        ));
    }
    Ok(())
}

/// Checks the song end.
pub(crate) fn check_end(end: i64) -> Result<(), String> {
    if !length_ok(end) {
        return Err(format!(
            "song end {end} must be greater than 0 and at most {MAX_TICK}"
        ));
    }
    Ok(())
}

/// The clip `id` with its track's device and lane index.
/// Whether lane `lane` of `device`'s track is a pattern lane (the automation lane of the `pattern`
/// param).
pub(crate) fn is_pattern_lane(doc: &RackDoc, device: &DeviceKey, lane: usize) -> bool {
    doc.song
        .track(device)
        .and_then(|t| t.lanes.get(lane))
        .is_some_and(|l| matches!(&l.kind, LaneKind::Automation(p) if p == PATTERN_PARAM))
}

pub(crate) fn find_clip(
    doc: &RackDoc,
    id: ClipId,
) -> Result<(DeviceKey, usize, &Clip), ModelError> {
    doc.song
        .clip(id)
        .map(|(t, lane, c)| (t.device.clone(), lane, c))
        .ok_or_else(|| ModelError::UnknownKey(format!("clip {}", id.0)))
}

/// Validates a clip about to be added to lane `lane` of `device`'s track (the checks of
/// `AddClip`) and returns it normalised: canonical controllers, no chromatic scale, checked
/// content. Its id is not looked at.
pub(crate) fn check_new_clip(
    doc: &RackDoc,
    registry: &Registry,
    device: &DeviceKey,
    lane: usize,
    clip: Clip,
) -> Result<Clip, ModelError> {
    let desc = device_descriptor(doc, registry, device)?;
    let t = &doc.song.tracks[track_index(doc, device)?];
    let kind = &t
        .lanes
        .get(lane)
        .ok_or_else(|| bad(format!("{device} has no lane {lane}")))?
        .kind;
    check_geometry(clip.start, clip.length, clip.offset, clip.loop_length).map_err(range)?;
    if let Some(g) = &clip.grid {
        if !kind.is_notes() {
            return Err(bad("only a note clip can have a step grid"));
        }
        g.validate().map_err(range)?;
    }
    if clip.scale.is_some() && !kind.is_notes() {
        return Err(bad("only a note clip can have a scale"));
    }
    if clip.pattern_offset > PATTERN_OFFSET_MAX {
        return Err(range(format!(
            "pattern offset {} is outside 0..={PATTERN_OFFSET_MAX}",
            clip.pattern_offset
        )));
    }
    if clip.pattern_offset != 0 && !matches!(&kind, LaneKind::Automation(p) if p == PATTERN_PARAM) {
        return Err(bad(
            "only a clip of a pattern lane can have a pattern offset",
        ));
    }
    if !clip.follow_song_key && !kind.is_notes() {
        return Err(bad("only a note clip can opt out of the song key"));
    }
    if !clip.controllers.is_empty() && !kind.is_notes() {
        return Err(bad("only a note clip can have controller lanes"));
    }
    if !clip.param_lanes.is_empty() && !kind.is_notes() {
        return Err(bad("only a note clip can have parameter lanes"));
    }
    if !clip.midi.is_empty() && !kind.is_notes() {
        return Err(bad(
            "only a note clip can carry program changes and SysEx messages",
        ));
    }
    let controllers = canonical(clip.controllers.clone());
    check_lanes(&controllers, MAX_TICK).map_err(range)?;
    let midi = (*clip.midi).clone().canonical();
    midi.check(MAX_TICK).map_err(range)?;
    // Targets are not checked here: a clip pasted from another project keeps lanes whose device
    // is missing, and they play nothing (see the module docs of `param_lane`).
    let param_lanes = canonical_params(clip.param_lanes.clone());
    check_param_shape(&param_lanes, MAX_TICK).map_err(range)?;
    if let ClipContent::Audio(a) = &clip.content
        && kind.is_audio()
    {
        check_audio_shape(clip.offset, clip.loop_length, a.reverse)?;
    }
    let content = check_content(doc, clip.content, kind, desc)?;
    let scale = clip.scale.filter(|s| !s.is_chromatic());
    Ok(Clip {
        content,
        scale,
        controllers,
        param_lanes,
        midi: std::sync::Arc::new(midi),
        groove: None,
        follow_song_key: true,
        ..clip
    })
}

/// The two halves of clip `c` cut at song tick `at` (strictly inside it): the left keeps the
/// clip's id and the right carries the same id for the caller to replace. Both keep the content
/// alignment (see `SplitClip`).
pub(crate) fn split_pair(doc: &RackDoc, c: &Clip, at: i64) -> Result<(Clip, Clip), ModelError> {
    let song = &doc.song;
    if !(c.start < at && at < c.end()) {
        return Err(range(format!(
            "split point {at} is not strictly inside clip {} [{}, {})",
            c.id.0,
            c.start,
            c.end()
        )));
    }
    let shift = c.offset + (at - c.start);
    let mut right = Clip {
        start: at,
        length: c.end() - at,
        offset: c.loop_length.map_or(shift, |n| shift.rem_euclid(n)),
        ..c.clone()
    };
    let mut left = Clip {
        length: at - c.start,
        ..c.clone()
    };
    if let (ClipContent::Audio(_), Some(n)) = (&c.content, c.loop_length) {
        // Every pass of a looped audio clip restarts at the same source frame and carries its
        // own fades and envelope, so a cut on a pass boundary leaves two looped clips that play
        // what the one did; a cut inside a pass has no such clip.
        if (at - c.start).rem_euclid(n) != 0 {
            return Err(range(format!(
                "a looped audio clip splits only where a repetition starts (every {n} ticks from the clip start): convert the loop to separate clips first"
            )));
        }
        right.offset = 0;
    } else if let ClipContent::Audio(a) = &c.content {
        // The right half starts the frames between the two ticks later in the asset
        // (tempo map and document sample rate), at most at the asset end. No fade is
        // invented at the cut: the left half keeps the fade in, the right the fade out.
        let clock = song.frame_clock(doc.sample_rate);
        let delta = clock.at(at) - clock.at(c.start);
        let asset_frames = doc.assets.get(&a.asset).map_or(u64::MAX, |m| m.frames);
        let mut r = a.clone();
        r.fade_in = 0;
        let left_frames = delta;
        if a.reverse {
            // Backwards, the left half plays the upper part of the span.
            let right_frames = clock.at(c.end()) - clock.at(at);
            if let ClipContent::Audio(l) = &mut left.content {
                l.source_offset = a
                    .source_offset
                    .saturating_add(right_frames)
                    .min(asset_frames);
            }
        } else {
            let (offset, markers) =
                a.piece_from(song, doc.sample_rate, c.start, at, delta, asset_frames);
            r.source_offset = offset;
            r.warp.markers = markers;
        }
        let (right_envelope, left_envelope) = split_envelope(&a.envelope, left_frames);
        r.envelope = right_envelope;
        // The pitch edits stay with the piece that plays their first frame, trimmed to it.
        let min = doc
            .assets
            .get(&a.asset)
            .map_or(1, |m| crate::min_edit_frames(m.sample_rate));
        let left_offset = match &left.content {
            ClipContent::Audio(l) => l.source_offset,
            _ => a.source_offset,
        };
        let cut = if a.reverse {
            left_offset
        } else {
            r.source_offset
        };
        let (below, from) = crate::pitch_edit::split_pitch_edits(&a.pitch_edits, cut, min);
        let (left_edits, right_edits) = if a.reverse {
            (from, below)
        } else {
            (below, from)
        };
        r.pitch_edits = right_edits;
        right.content = ClipContent::Audio(r);
        right.offset = 0;
        if let ClipContent::Audio(l) = &mut left.content {
            l.fade_out = 0;
            l.envelope = left_envelope;
            l.pitch_edits = left_edits;
        }
    }
    check_geometry(right.start, right.length, right.offset, right.loop_length).map_err(range)?;
    Ok((left, right))
}

/// An insertion of `clip` under a freshly allocated id, plus the id bump.
pub(crate) fn insert_new(
    doc: &RackDoc,
    device: DeviceKey,
    lane: usize,
    mut clip: Clip,
) -> Result<(Edit, ClipId), ModelError> {
    let id = doc.song.next_clip_id;
    let next = id
        .checked_add(1)
        .ok_or_else(|| bad("clip ids are exhausted"))?;
    clip.id = ClipId(id);
    Ok((
        Edit::Compound(vec![
            Edit::Clip {
                device,
                lane,
                old: None,
                new: Some(clip),
            },
            Edit::NextClipId { old: id, new: next },
        ]),
        ClipId(id),
    ))
}

/// Plans `StripSilence` (see the command docs).
fn strip_silence_edit(
    doc: &RackDoc,
    id: ClipId,
    pieces: &[(u64, u64)],
    fade: u64,
) -> Result<(Edit, Option<ClipId>), ModelError> {
    let song = &doc.song;
    let (device, lane, c) = find_clip(doc, id)?;
    let ClipContent::Audio(a) = &c.content else {
        return Err(bad(format!("clip {} is not an audio clip", id.0)));
    };
    if c.loop_length.is_some() {
        return Err(bad(format!(
            "clip {} loops: convert the loop to separate clips before stripping silence",
            id.0
        )));
    }
    let sr = doc.sample_rate;
    let clock = song.frame_clock(sr);
    let clip_start = clock.at(c.start);
    let clip_frames = clock.at(c.end()) - clip_start;
    if pieces.is_empty() {
        return Err(bad("strip silence needs at least one piece to keep"));
    }
    let mut prev_end = 0u64;
    for &(s, e) in pieces {
        if !(s < e && e <= clip_frames && s >= prev_end) {
            return Err(range(format!(
                "piece [{s}, {e}) is not ascending, disjoint and inside the clip's {clip_frames} frames"
            )));
        }
        prev_end = e;
    }
    if fade > clip_frames {
        return Err(range(format!(
            "fade of {fade} frames is longer than the clip's {clip_frames} frames"
        )));
    }
    let table = song.tempo_table();
    let map = table.map();
    let tick_of = |frame: u64| map.tick((clip_start + frame) as f64, f64::from(sr)).round() as i64;
    let asset_frames = doc.assets.get(&a.asset).map_or(u64::MAX, |m| m.frames);
    // Snap each piece to ticks, keeping them inside the clip and apart.
    let mut cuts: Vec<(i64, i64)> = Vec::new();
    for (k, &(s, e)) in pieces.iter().enumerate() {
        let first = k == 0 && s == 0;
        let last = k + 1 == pieces.len() && e == clip_frames;
        let start = if first {
            c.start
        } else {
            tick_of(s).max(cuts.last().map_or(c.start, |p| p.1))
        };
        let end = if last {
            c.end()
        } else {
            tick_of(e).min(c.end())
        };
        if end > start {
            cuts.push((start, end));
        }
    }
    if cuts.is_empty() {
        return Err(bad("every piece is shorter than a tick"));
    }
    let next = song.next_clip_id;
    let mut edits = Vec::new();
    let mut last_id = None;
    for (k, &(start, end)) in cuts.iter().enumerate() {
        let from = clock.at(start) - clip_start;
        let to = clock.at(end) - clip_start;
        let mut content = a.clone();
        if a.reverse {
            content.source_offset = (a.source_offset + (clip_frames - to)).min(asset_frames);
        } else {
            let (offset, markers) = a.piece_from(song, sr, c.start, start, from, asset_frames);
            content.source_offset = offset;
            content.warp.markers = markers;
        }
        content.envelope = slice_envelope(&a.envelope, from, to);
        if from != 0 {
            content.fade_in = fade.min(to - from);
        }
        if to != clip_frames {
            content.fade_out = fade.min(to - from);
        }
        content.fade_in = content.fade_in.min(to - from);
        content.fade_out = content.fade_out.min(to - from);
        let piece = Clip {
            start,
            length: end - start,
            content: ClipContent::Audio(content),
            ..c.clone()
        };
        if k == 0 {
            edits.push(Edit::Clip {
                device: device.clone(),
                lane,
                old: Some(c.clone()),
                new: Some(piece),
            });
        } else {
            let new_id = ClipId(next + (k as u64 - 1));
            last_id = Some(new_id);
            edits.push(Edit::Clip {
                device: device.clone(),
                lane,
                old: None,
                new: Some(Clip {
                    id: new_id,
                    ..piece
                }),
            });
        }
    }
    if cuts.len() > 1 {
        let added = cuts.len() as u64 - 1;
        edits.push(Edit::NextClipId {
            old: next,
            new: next
                .checked_add(added)
                .ok_or_else(|| bad("clip ids are exhausted"))?,
        });
    }
    Ok((Edit::Compound(edits), last_id))
}

/// The edit that removes the automation lane of `param` from `device`'s track (with its fold and
/// write mode, and the track itself when it held that lane alone).
pub(crate) fn remove_lane_edit(
    doc: &RackDoc,
    device: DeviceKey,
    param: String,
) -> Result<Edit, ModelError> {
    let song = &doc.song;
    let ti = track_index(doc, &device)?;
    let t = &song.tracks[ti];
    let Some(lane) = t
        .lanes
        .iter()
        .position(|l| matches!(&l.kind, LaneKind::Automation(p) if *p == param))
    else {
        return Err(bad(format!("{device} has no automation lane for {param}")));
    };
    let key = (device.clone(), param.clone());
    let mut parts = Vec::new();
    if song.org.folded_lanes.contains(&key) {
        let mut org = song.normalised_org();
        org.folded_lanes.remove(&key);
        parts.push(crate::organise_cmd::org_edit(song, org));
    }
    if let Some(mode) = song.lane_write.get(&key) {
        parts.push(Edit::LaneWrite {
            device: device.clone(),
            param,
            old: Some(*mode),
            new: None,
        });
    }
    // A track that holds automation lanes alone has no reason to stay without one.
    parts.push(if t.lanes.len() == 1 {
        Edit::Track {
            index: ti,
            old: Some(t.clone()),
            new: None,
        }
    } else {
        Edit::Lane {
            index: lane,
            old: Some(t.lanes[lane].clone()),
            device,
            new: None,
        }
    });
    Ok(if parts.len() == 1 {
        parts.remove(0)
    } else {
        Edit::Compound(parts)
    })
}

/// Validates a song command against `doc` and turns it into an edit, with the clip id it
/// allocates (if any).
pub(crate) fn plan(
    doc: &RackDoc,
    registry: &Registry,
    command: SongCommand,
) -> Result<(Edit, Option<ClipId>), ModelError> {
    // A clip editor open on a launcher slot sends the commands of a plain clip: they edit the slot.
    if let Some(id) = crate::launcher::slot_target(doc, &command) {
        let edit = crate::launcher::plan_slot_edit(doc, id, |scratch| {
            plan(scratch, registry, command).map(|(edit, _)| edit)
        })?;
        return Ok((edit, None));
    }
    // A clip editor open on a take sends the commands of a plain clip: they edit the take.
    if let Some(id) = crate::takes_cmd::take_target(doc, &command) {
        let edit = crate::takes_cmd::plan_take_edit(doc, registry, id, |scratch, registry| {
            plan(scratch, registry, command).map(|(edit, _)| edit)
        })?;
        return Ok((edit, None));
    }
    let song = &doc.song;
    let edit = match command {
        SongCommand::AddTrack { device } => {
            let desc = device_descriptor(doc, registry, &device)?;
            let audio = is_audio_track_type(desc);
            if !audio && !has_notes_input(desc) {
                return Err(bad(format!("{device} has no Notes input")));
            }
            if song.track(&device).is_some() {
                return Err(bad(format!("{device} already has a track")));
            }
            Edit::Track {
                index: song.tracks.len(),
                old: None,
                new: Some(if audio {
                    new_audio_track(device)
                } else {
                    new_note_track(doc, registry, device)
                }),
            }
        }
        SongCommand::RemoveTrack { device } => {
            let index = track_index(doc, &device)?;
            Edit::Track {
                index,
                old: Some(song.tracks[index].clone()),
                new: None,
            }
        }
        SongCommand::SetTrackFlags {
            device,
            muted,
            solo,
            armed,
        } => {
            let t = &song.tracks[track_index(doc, &device)?];
            if t.is_automation_only() && (solo || armed) {
                return Err(bad(format!(
                    "{device} is an automation track: it can be muted, but not soloed or armed"
                )));
            }
            Edit::TrackFlags {
                device,
                old: [t.muted, t.solo, t.armed],
                new: [muted, solo, armed],
            }
        }
        SongCommand::SetTrackChase { device, chase } => {
            let t = &song.tracks[track_index(doc, &device)?];
            Edit::Swap(Swap::TrackChase {
                device,
                old: t.chase,
                new: chase,
            })
        }
        SongCommand::SetDirectRecord { device, on } => {
            let t = &song.tracks[track_index(doc, &device)?];
            if t.is_audio() || t.is_automation_only() {
                return Err(bad(format!("{device} has no note lane to record into")));
            }
            Edit::Swap(Swap::TrackDirectRecord {
                device,
                old: t.direct_record,
                new: on,
            })
        }
        SongCommand::SetTrackGroove { device, groove } => {
            let t = &song.tracks[track_index(doc, &device)?];
            if t.is_audio() || t.is_automation_only() {
                return Err(bad(format!("{device} plays no notes for a groove to move")));
            }
            if let Some(g) = &groove {
                if song.groove(&g.name).is_none() {
                    return Err(ModelError::UnknownKey(format!("groove {}", g.name)));
                }
                if g.strength > crate::groove::GROOVE_STRENGTH_MAX {
                    return Err(range(format!(
                        "groove strength {} is outside 0..={}",
                        g.strength,
                        crate::groove::GROOVE_STRENGTH_MAX
                    )));
                }
            }
            Edit::Swap(Swap::TrackGroove {
                device,
                old: t.groove.clone(),
                new: groove,
            })
        }
        SongCommand::SetTrackControllers { device, lanes, .. } => {
            let t = &song.tracks[track_index(doc, &device)?];
            let controllers = canonical(lanes);
            if (t.is_audio() || t.is_automation_only()) && !controllers.is_empty() {
                return Err(bad(format!(
                    "{device} plays no notes, so it has no controller lanes"
                )));
            }
            check_lanes(&controllers, MAX_TICK).map_err(range)?;
            Edit::Swap(Swap::TrackControllers {
                device,
                old: t.controllers.clone(),
                new: controllers,
            })
        }
        SongCommand::AddNoteLane { device, name } => {
            let t = &song.tracks[track_index(doc, &device)?];
            if t.is_automation_only() {
                return Err(bad(format!(
                    "{device} is an automation track, so it has no note lanes"
                )));
            }
            let count = t.stack_lane_count();
            if count >= MAX_NOTE_LANES {
                return Err(range(format!(
                    "a track has at most {MAX_NOTE_LANES} note lanes"
                )));
            }
            let mut lane = if t.is_audio() {
                Lane::audio()
            } else {
                Lane::notes()
            };
            lane.name = checked_lane_name(name)?;
            Edit::Lane {
                index: count,
                device,
                old: None,
                new: Some(lane),
            }
        }
        SongCommand::RemoveNoteLane { device, lane } => {
            let t = &song.tracks[track_index(doc, &device)?];
            stack_lane_of(t, lane)?;
            if t.stack_lane_count() == 1 {
                return Err(bad("a track needs at least one note lane"));
            }
            Edit::Lane {
                index: lane,
                old: Some(t.lanes[lane].clone()),
                device,
                new: None,
            }
        }
        SongCommand::RenameLane { device, lane, name } => {
            let t = &song.tracks[track_index(doc, &device)?];
            let l = stack_lane_of(t, lane)?;
            Edit::LaneMeta {
                old: (l.name.clone(), l.muted),
                new: (checked_lane_name(name)?, l.muted),
                device,
                lane,
            }
        }
        SongCommand::SetLaneMuted {
            device,
            lane,
            muted,
        } => {
            let t = &song.tracks[track_index(doc, &device)?];
            let l = t.lanes.get(lane).ok_or_else(|| {
                bad(format!(
                    "lane {lane} of {device} is not a note, audio or automation lane"
                ))
            })?;
            if l.muted == muted {
                return Err(bad(format!(
                    "lane {lane} of {device} is already {}",
                    if muted { "muted" } else { "unmuted" }
                )));
            }
            Edit::LaneMeta {
                old: (l.name.clone(), l.muted),
                new: (l.name.clone(), muted),
                device,
                lane,
            }
        }
        SongCommand::SetLaneSolo { device, lane, solo } => {
            let t = &song.tracks[track_index(doc, &device)?];
            if stack_lane_of(t, lane)?.solo == solo {
                return Err(bad(format!(
                    "lane {lane} of {device} is already {}",
                    if solo { "soloed" } else { "not soloed" }
                )));
            }
            Edit::Swap(Swap::LaneSolo {
                device,
                lane,
                old: !solo,
                new: solo,
            })
        }
        SongCommand::SetLaneColor {
            device,
            lane,
            color,
        } => {
            let t = &song.tracks[track_index(doc, &device)?];
            let old = stack_lane_of(t, lane)?.color;
            if old == color {
                return Err(bad(format!(
                    "lane {lane} of {device} already has that colour"
                )));
            }
            Edit::Swap(Swap::LaneColor {
                device,
                lane,
                old,
                new: color,
            })
        }
        SongCommand::SetLaneSplit { device, split } => {
            let t = &song.tracks[track_index(doc, &device)?];
            if t.is_audio() || t.is_automation_only() {
                return Err(bad(format!("{device} plays no notes for a split to share")));
            }
            if let Some(s) = &split
                && !(1..=127).contains(&s.point)
            {
                return Err(range(format!(
                    "the split point {} is outside 1..=127",
                    s.point
                )));
            }
            if t.lane_split == split {
                return Err(bad(format!("{device} already has that split rule")));
            }
            Edit::Swap(Swap::TrackLaneSplit {
                device,
                old: t.lane_split,
                new: split,
            })
        }
        SongCommand::SetLaneGroove {
            device,
            lane,
            groove,
        } => {
            let t = &song.tracks[track_index(doc, &device)?];
            let old = note_lane_of(t, lane)?.groove.clone();
            if let Some(g) = &groove {
                if song.groove(&g.name).is_none() {
                    return Err(ModelError::UnknownKey(format!("groove {}", g.name)));
                }
                if g.strength > crate::groove::GROOVE_STRENGTH_MAX {
                    return Err(range(format!(
                        "groove strength {} is outside 0..={}",
                        g.strength,
                        crate::groove::GROOVE_STRENGTH_MAX
                    )));
                }
            }
            if old == groove {
                return Err(bad(format!(
                    "lane {lane} of {device} already has that groove"
                )));
            }
            Edit::Swap(Swap::LaneGroove {
                device,
                lane,
                old,
                new: groove,
            })
        }
        SongCommand::RemoveAutomationLane { device, param } => {
            remove_lane_edit(doc, device, param)?
        }
        SongCommand::SetLaneStatic {
            device,
            param,
            value,
            merge: _,
        } => {
            let t = &song.tracks[track_index(doc, &device)?];
            let Some(lane) = t
                .lanes
                .iter()
                .position(|l| matches!(&l.kind, LaneKind::Automation(p) if *p == param))
            else {
                return Err(bad(format!("{device} has no automation lane for {param}")));
            };
            let desc = device_descriptor(doc, registry, &device)?;
            if param == crate::SNAPSHOT_LANE_KEY && desc.type_id == crate::console::MASTER_TYPE {
                return Err(bad("the snapshot lane has no static value"));
            }
            let value = match value {
                Some(v) if v.is_nan() => return Err(range("the static value is NaN")),
                // A dead plugin param has no descriptor: its value is kept as it is.
                Some(v) => {
                    Some(crate::console_vca::lane_param(desc, &param).map_or(v, |p| p.clamp(v)))
                }
                None => None,
            };
            let old = t.lanes[lane].static_value;
            if old == value {
                return Err(bad(format!(
                    "the {param} lane of {device} already has that static value"
                )));
            }
            Edit::LaneStatic {
                device,
                lane,
                old,
                new: value,
            }
        }
        SongCommand::SetLaneWriteMode {
            device,
            param,
            mode,
        } => {
            let t = &song.tracks[track_index(doc, &device)?];
            if t.automation_lane(&param).is_none() {
                return Err(bad(format!("{device} has no automation lane for {param}")));
            }
            let key = (device.clone(), param.clone());
            Edit::LaneWrite {
                old: song.lane_write.get(&key).copied(),
                new: (mode != WriteMode::default()).then_some(mode),
                device,
                param,
            }
        }
        SongCommand::NewTakeGroup { .. }
        | SongCommand::GroupAsTakes { .. }
        | SongCommand::AddTake { .. }
        | SongCommand::PickTake { .. }
        | SongCommand::SetCompSegment { .. }
        | SongCommand::SetLinkedComp { .. }
        | SongCommand::LinkTakeGroups { .. }
        | SongCommand::UnlinkTakeGroup { .. }
        | SongCommand::DeleteTake { .. }
        | SongCommand::DuplicateTake { .. }
        | SongCommand::MoveTake { .. }
        | SongCommand::DeleteUnusedTakes { .. }
        | SongCommand::SetCompXfade { .. }
        | SongCommand::SetCompSilence { .. }
        | SongCommand::SetTake { .. }
        | SongCommand::SetTakeLoop { .. }
        | SongCommand::SetCompRange { .. }
        | SongCommand::FlattenComp { .. }
        | SongCommand::FlattenTakes { .. } => crate::takes_cmd::plan(doc, registry, command)?,
        SongCommand::GroupTracks { .. }
        | SongCommand::Ungroup { .. }
        | SongCommand::RenameGroup { .. }
        | SongCommand::SetGroupCollapsed { .. }
        | SongCommand::SetGroupColor { .. }
        | SongCommand::MoveTrack { .. }
        | SongCommand::MoveTracks { .. }
        | SongCommand::MoveGroup { .. }
        | SongCommand::MoveGroupTo { .. }
        | SongCommand::SetGroupFlags { .. }
        | SongCommand::SetTrackColor { .. }
        | SongCommand::SetTrackComment { .. }
        | SongCommand::SetLaneFolded { .. }
        | SongCommand::SetTakesOpen { .. } => crate::organise_cmd::plan(doc, command)?,
        SongCommand::ApplyQuantize { .. }
        | SongCommand::QuantizeNotes { .. }
        | SongCommand::SetGroove(_)
        | SongCommand::RenameGroove { .. }
        | SongCommand::DeleteGroove { .. }
        | SongCommand::SetClipGroove { .. }
        | SongCommand::ExtractGroove { .. } => crate::groove_cmd::plan(doc, command)?,
        SongCommand::ApplyNoteTool { .. } => crate::note_tools::plan(doc, command)?,
        SongCommand::MoveNoteLane {
            device,
            lane,
            to_device,
            to_index,
            copy,
        } => crate::lane_cmd::move_note_lane(doc, &device, lane, (&to_device, to_index), copy)?,
        SongCommand::MergeNoteLanes { devices } => {
            crate::lane_cmd::merge_note_lanes(doc, &devices)?
        }
        SongCommand::AddAutomationLane { device, param } => {
            let desc = device_descriptor(doc, registry, &device)?;
            if crate::console_vca::lane_param(desc, &param).is_none()
                || crate::console::is_hidden_param(&param)
            {
                return Err(ModelError::UnknownKey(param));
            }
            if let Some((id, _)) = crate::console_vca::vca_lane_parts(&param)
                && doc.console.vca(id).is_none()
            {
                return Err(bad(format!("there is no VCA group {id}")));
            }
            if let Some((id, _)) = crate::console_vca::vca_lane_parts(&param)
                && doc.console.vca_nested(id)
            {
                return Err(bad(format!(
                    "the VCA group {id} is inside a group or has groups inside it, so it has no lane"
                )));
            }
            if is_audio_track_type(desc) {
                return Err(bad(format!(
                    "{device} is an audio track: its one lane holds audio, not automation"
                )));
            }
            let lane = Lane::automation(param.clone());
            match song.track(&device) {
                Some(t) if t.automation_lane(&param).is_some() => {
                    return Err(bad(format!("{device} already has a {param} lane")));
                }
                Some(t) => Edit::Lane {
                    index: t.lanes.len(),
                    device,
                    old: None,
                    new: Some(lane),
                },
                None => {
                    // A device with a Notes input gets a note track; any other device (a
                    // channel strip, an effect) a track that holds automation lanes alone.
                    let track = if has_notes_input(desc) {
                        let mut t = new_note_track(doc, registry, device);
                        t.lanes.push(lane);
                        t
                    } else {
                        new_automation_track(device, lane)
                    };
                    Edit::Track {
                        index: song.tracks.len(),
                        old: None,
                        new: Some(track),
                    }
                }
            }
        }
        SongCommand::AddClip { device, lane, clip } => {
            let clip = check_new_clip(doc, registry, &device, lane, clip)?;
            let (edit, id) = insert_new(doc, device, lane, clip)?;
            return Ok((edit, Some(id)));
        }
        SongCommand::RemoveClip { id } => {
            let (device, lane, c) = find_clip(doc, id)?;
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: None,
            }
        }
        SongCommand::SetClipGeometry {
            id,
            start,
            length,
            offset,
            loop_length,
            muted,
            ..
        } => {
            let (device, lane, c) = find_clip(doc, id)?;
            check_geometry(start, length, offset, loop_length).map_err(range)?;
            if let ClipContent::Audio(a) = &c.content {
                check_audio_shape(offset, loop_length, a.reverse)?;
            }
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip {
                    start,
                    length,
                    offset,
                    loop_length,
                    muted,
                    ..c.clone()
                }),
            }
        }
        SongCommand::SetClipContent { id, content, .. } => {
            let (device, lane, c) = find_clip(doc, id)?;
            let desc = device_descriptor(doc, registry, &device)?;
            let kind = &song.tracks[track_index(doc, &device)?].lanes[lane].kind;
            let content = check_content(doc, content, kind, desc)?;
            if let ClipContent::Audio(a) = &content {
                check_audio_shape(c.offset, c.loop_length, a.reverse)?;
            }
            content_edit(device, lane, c, content)
        }
        SongCommand::SetClipGrid { clip, grid, .. } => {
            let (device, lane, c) = find_clip(doc, clip)?;
            if !c.content.is_notes() {
                return Err(bad(format!(
                    "clip {} is not a note clip, so it has no step grid",
                    clip.0
                )));
            }
            if let Some(g) = &grid {
                g.validate().map_err(range)?;
            }
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip { grid, ..c.clone() }),
            }
        }
        SongCommand::SetClipControllers { clip, lanes, .. } => {
            let (device, lane, c) = find_clip(doc, clip)?;
            if !c.content.is_notes() && !lanes.is_empty() {
                return Err(bad(format!(
                    "clip {} is not a note clip, so it has no controller lanes",
                    clip.0
                )));
            }
            let controllers = canonical(lanes);
            check_lanes(&controllers, MAX_TICK).map_err(range)?;
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip {
                    controllers,
                    ..c.clone()
                }),
            }
        }
        SongCommand::SetClipMidi { clip, midi, .. } => {
            let (device, lane, c) = find_clip(doc, clip)?;
            if !c.content.is_notes() && !midi.is_empty() {
                return Err(bad(format!(
                    "clip {} is not a note clip, so it carries no program changes or SysEx",
                    clip.0
                )));
            }
            let midi = midi.clone().canonical();
            midi.check(MAX_TICK).map_err(range)?;
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip {
                    midi: std::sync::Arc::new(midi),
                    ..c.clone()
                }),
            }
        }
        SongCommand::SetClipParamLanes { clip, lanes, .. } => {
            let (device, lane, c) = find_clip(doc, clip)?;
            if !c.content.is_notes() && !lanes.is_empty() {
                return Err(bad(format!(
                    "clip {} is not a note clip, so it has no parameter lanes",
                    clip.0
                )));
            }
            let param_lanes = check_param_targets(doc, registry, lanes)?;
            check_param_shape(&param_lanes, MAX_TICK).map_err(range)?;
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip {
                    param_lanes,
                    ..c.clone()
                }),
            }
        }
        SongCommand::SetClipScale { clip, scale } => {
            let (device, lane, c) = find_clip(doc, clip)?;
            if !c.content.is_notes() {
                return Err(bad(format!(
                    "clip {} is not a note clip, so it has no scale",
                    clip.0
                )));
            }
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip {
                    scale: scale.filter(|s| !s.is_chromatic()),
                    ..c.clone()
                }),
            }
        }
        SongCommand::SetClipFollowKey { clip, follow } => {
            let (device, lane, c) = find_clip(doc, clip)?;
            if !c.content.is_notes() {
                return Err(bad(format!(
                    "clip {} is not a note clip, so it has no song key to follow",
                    clip.0
                )));
            }
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip {
                    follow_song_key: follow,
                    ..c.clone()
                }),
            }
        }
        SongCommand::SetClipMeta { ids, name, color } => {
            let name = match name {
                MetaChange::Set(text) => {
                    let text = text.trim();
                    if text.chars().count() > MAX_CLIP_NAME_CHARS {
                        return Err(range(format!(
                            "a clip name has at most {MAX_CLIP_NAME_CHARS} characters"
                        )));
                    }
                    if text.chars().any(char::is_control) {
                        return Err(bad("a clip name cannot contain control characters"));
                    }
                    // A blank name is no name.
                    if text.is_empty() {
                        MetaChange::Clear
                    } else {
                        MetaChange::Set(text.to_owned())
                    }
                }
                other => other,
            };
            let wanted: std::collections::BTreeSet<ClipId> = ids.iter().copied().collect();
            if wanted.is_empty() {
                return Err(bad("no clips are selected"));
            }
            let mut edits = Vec::new();
            for id in &wanted {
                let (device, lane, c) = find_clip(doc, *id)?;
                let (new_name, new_color) = (name.apply(&c.name), color.apply(&c.color));
                if new_name != c.name || new_color != c.color {
                    edits.push(Edit::Clip {
                        device,
                        lane,
                        old: Some(c.clone()),
                        new: Some(Clip {
                            name: new_name,
                            color: new_color,
                            ..c.clone()
                        }),
                    });
                }
            }
            if edits.is_empty() {
                return Err(bad("the clips already have that name and colour"));
            }
            Edit::Compound(edits)
        }
        SongCommand::SetClipPatternOffset { ids, offset } => {
            if offset > PATTERN_OFFSET_MAX {
                return Err(range(format!(
                    "pattern offset {offset} is outside 0..={PATTERN_OFFSET_MAX}"
                )));
            }
            let wanted: std::collections::BTreeSet<ClipId> = ids.iter().copied().collect();
            if wanted.is_empty() {
                return Err(bad("no clips are selected"));
            }
            let mut edits = Vec::new();
            for id in &wanted {
                let (device, lane, c) = find_clip(doc, *id)?;
                if !is_pattern_lane(doc, &device, lane) {
                    return Err(bad(format!(
                        "clip {} is not on a pattern lane, so it has no pattern offset",
                        id.0
                    )));
                }
                if c.pattern_offset != offset {
                    edits.push(Edit::Clip {
                        device,
                        lane,
                        old: Some(c.clone()),
                        new: Some(Clip {
                            pattern_offset: offset,
                            ..c.clone()
                        }),
                    });
                }
            }
            if edits.is_empty() {
                return Err(bad("the clips already have that pattern offset"));
            }
            Edit::Compound(edits)
        }
        SongCommand::SplitClip { id, at } => {
            let (device, lane, c) = find_clip(doc, id)?;
            let (left, right) = split_pair(doc, c, at)?;
            let (insert, new_id) = insert_new(doc, device.clone(), lane, right)?;
            let edit = Edit::Compound(vec![
                Edit::Clip {
                    device,
                    lane,
                    old: Some(c.clone()),
                    new: Some(left),
                },
                insert,
            ]);
            return Ok((edit, Some(new_id)));
        }
        SongCommand::DuplicateClip { id, start } => {
            let (device, lane, c) = find_clip(doc, id)?;
            check_geometry(start, c.length, c.offset, c.loop_length).map_err(range)?;
            let (edit, new_id) = insert_new(doc, device, lane, Clip { start, ..c.clone() })?;
            return Ok((edit, Some(new_id)));
        }
        SongCommand::AddAudioTrack { name } => add_audio_track(doc, registry, name, None)?,
        SongCommand::AddAudioClip {
            device,
            start,
            length,
            asset,
            source_offset,
            gain_db,
            fade_in,
            fade_out,
            fade_curve,
        } => {
            device_descriptor(doc, registry, &device)?;
            let lane = audio_lane(doc, &device)?;
            check_geometry(start, length, 0, None).map_err(range)?;
            let content = AudioClipContent {
                ara: None,
                asset,
                source_offset,
                gain_db,
                fade_in,
                fade_out,
                fade_curve,
                fade_out_curve: None,
                reverse: false,
                envelope: Vec::new(),
                xfade: Some(FadeCurve::EqualPower),
                warp: crate::warp::WarpSettings::default(),
                pitch_edits: Vec::new(),
            };
            check_audio(doc, &content)?;
            check_audio_span(&content, audio_span_frames(doc, start, length, None))?;
            let clip = Clip {
                id: ClipId(0),
                start,
                length,
                offset: 0,
                loop_length: None,
                muted: false,
                grid: None,
                scale: None,
                param_lanes: Vec::new(),
                midi: Default::default(),
                groove: None,
                follow_song_key: true,
                pattern_offset: 0,
                controllers: Vec::new(),
                name: None,
                color: None,
                content: ClipContent::Audio(content),
            };
            let (edit, id) = insert_new(doc, device, lane, clip)?;
            return Ok((edit, Some(id)));
        }
        SongCommand::FreezeTrack { device, frozen } => {
            crate::freeze::plan_freeze(doc, registry, &device, frozen)?
        }
        SongCommand::RefreezeTrack { device, frozen } => {
            crate::freeze::plan_refreeze(doc, registry, &device, frozen)?
        }
        SongCommand::UnfreezeTrack { device, keep_audio } => {
            let unfreeze = crate::freeze::plan_unfreeze(doc, &device)?;
            if !keep_audio {
                unfreeze
            } else {
                let Edit::Frozen { old: Some(f), .. } = &unfreeze else {
                    return Err(bad(format!("{device} is not frozen")));
                };
                let name = format!("{} (frozen)", rules::device(doc, &device)?.name);
                let (add, id) = crate::freeze::plan_rendered_track(
                    doc,
                    registry,
                    Some(name),
                    Some(&device),
                    f.aligned(doc),
                    &[],
                )?;
                return Ok((Edit::Compound(vec![unfreeze, add]), Some(id)));
            }
        }
        SongCommand::AddRenderedTrack {
            name,
            after,
            start,
            length,
            audio,
            mute,
        } => {
            let (edit, id) = crate::freeze::plan_rendered_track(
                doc,
                registry,
                name,
                after.as_ref(),
                (start, length, audio),
                &mute,
            )?;
            return Ok((edit, Some(id)));
        }
        SongCommand::AddStemTracks {
            clip,
            stems,
            mute_original,
        } => {
            let (edit, ids) =
                crate::freeze::plan_stem_tracks(doc, registry, clip, &stems, mute_original)?;
            return Ok((edit, ids.last().copied()));
        }
        SongCommand::SetAudioClip {
            id,
            start,
            length,
            muted,
            content,
            ..
        } => {
            let (device, lane, c) = find_clip(doc, id)?;
            if !c.content.is_audio() {
                return Err(bad(format!("clip {} is not an audio clip", id.0)));
            }
            check_geometry(start, length, 0, c.loop_length).map_err(range)?;
            check_audio_shape(0, c.loop_length, content.reverse)?;
            check_audio(doc, &content)?;
            check_audio_span(
                &content,
                audio_span_frames(doc, start, length, c.loop_length),
            )?;
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip {
                    start,
                    length,
                    muted,
                    content: ClipContent::Audio(content),
                    ..c.clone()
                }),
            }
        }
        SongCommand::SetWarpMarkers { id, markers, .. } => {
            let (device, lane, c) = find_clip(doc, id)?;
            let ClipContent::Audio(a) = &c.content else {
                return Err(bad(format!("clip {} is not an audio clip", id.0)));
            };
            if a.warp.markers == markers {
                return Err(bad("the clip already has those warp markers"));
            }
            if markers.last().is_some_and(|m| m.tick > c.length) {
                return Err(range("a warp marker lies past the end of the clip"));
            }
            let mut content = a.clone();
            content.warp.markers = markers;
            check_audio(doc, &content)?;
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip {
                    content: ClipContent::Audio(content),
                    ..c.clone()
                }),
            }
        }
        SongCommand::SetPitchEdits { id, edits, .. } => {
            let (device, lane, c) = find_clip(doc, id)?;
            let ClipContent::Audio(a) = &c.content else {
                return Err(bad(format!("clip {} is not an audio clip", id.0)));
            };
            if a.pitch_edits == edits {
                return Err(bad("the clip already has those pitch edits"));
            }
            let mut content = a.clone();
            content.pitch_edits = edits;
            if content.ara.is_some() && !content.pitch_edits.is_empty() {
                return Err(ModelError::BadAra(format!(
                    "clip {} is edited with an ARA plugin: remove the ARA edit before editing its pitch",
                    id.0
                )));
            }
            check_audio(doc, &content)?;
            Edit::Clip {
                device,
                lane,
                old: Some(c.clone()),
                new: Some(Clip {
                    content: ClipContent::Audio(content),
                    ..c.clone()
                }),
            }
        }
        SongCommand::StripSilence { id, pieces, fade } => {
            return strip_silence_edit(doc, id, &pieces, fade);
        }
        SongCommand::SetTempoMap(map) | SongCommand::DragTempoMap { map, .. } => {
            check_tempo_map(&map).map_err(range)?;
            Edit::TempoMap {
                old: song.tempo.clone(),
                new: map,
            }
        }
        SongCommand::SetMeter {
            beats_per_bar,
            beat_unit,
        } => {
            check_meter(beats_per_bar, beat_unit).map_err(range)?;
            let mut new = song.meter.clone();
            if let Some(first) = new.first_mut() {
                (first.num, first.den) = (beats_per_bar, beat_unit);
            }
            Edit::MeterMap {
                old: song.meter.clone(),
                new,
            }
        }
        SongCommand::SetMeterMap(map) | SongCommand::DragMeterMap { map, .. } => {
            check_meter_map(&map).map_err(range)?;
            Edit::MeterMap {
                old: song.meter.clone(),
                new: map,
            }
        }
        SongCommand::SetHarmony(harmony) | SongCommand::DragHarmony { harmony, .. } => {
            harmony.check().map_err(range)?;
            Edit::Harmony {
                old: Box::new(song.harmony.clone()),
                new: Box::new(harmony),
            }
        }
        SongCommand::SetSheets(sheets) => {
            crate::chord_sheets::check_sheets(&sheets).map_err(range)?;
            Edit::Sheets {
                old: song.sheets.clone(),
                new: sheets,
            }
        }
        SongCommand::SetMarkers(markers) | SongCommand::DragMarkers { markers, .. } => {
            let markers = check_markers(markers)?;
            Edit::Markers {
                old: song.markers.clone(),
                new: markers,
            }
        }
        SongCommand::SetRanges(ranges) | SongCommand::DragRanges { ranges, .. } => {
            let ranges = check_ranges(ranges)?;
            Edit::Ranges {
                old: song.ranges.clone(),
                new: ranges,
            }
        }
        SongCommand::SetTrackHeights(heights) | SongCommand::DragTrackHeights { heights, .. } => {
            let heights = check_track_heights(song, heights)?;
            Edit::TrackHeights {
                old: song.track_heights.clone(),
                new: heights,
            }
        }
        SongCommand::Launcher(command) => return crate::launcher::plan(doc, registry, command),
        SongCommand::SetLoop { range: r, enabled } => {
            check_loop(r.0, r.1).map_err(range)?;
            Edit::Loop {
                old: (song.loop_range, song.loop_enabled),
                new: (r, enabled),
            }
        }
        SongCommand::SetSongEnd(end) => {
            check_end(end).map_err(range)?;
            Edit::SongEnd {
                old: song.end,
                new: end,
            }
        }
    };
    Ok((edit, None))
}
