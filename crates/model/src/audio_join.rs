//! Joining audio clips and moving the crossfade between two of them.
//!
//! * [`join_audio`] turns consecutive pieces of one recording on one lane back into a single
//!   clip. It is the inverse of a split: the pieces must touch (or overlap), play the same file
//!   without a jump, and agree on gain, warp and mute, so the joined clip sounds exactly as the
//!   pieces did. Warp markers are kept: the joined clip carries the markers of every piece (with
//!   one at the join), and the join is refused when the result would not play what a piece
//!   did. Anything else is refused with a message that names the clips and the file.
//! * [`render_join`] puts a render of a run of clips (of any files, with or without gaps between
//!   them, the app renders it) in their place as one clip; the gaps are silence.
//! * [`move_crossfade`] drags the overlap of two audio clips along the timeline: the later clip
//!   starts later (or earlier) and the earlier one ends later (or earlier) by the same number of
//!   ticks, so the overlap keeps its length and the sound outside it does not change.
//! * [`resize_crossfade`] changes the length of the overlap: the later clip stays, the earlier
//!   one ends later (a longer crossfade) or earlier (a shorter one).

use crate::audio_edit::{extend_envelope_start, join_envelopes, slice_envelope};
use crate::history::Edit;
use crate::song::{AudioClipContent, Clip, ClipContent, crossfades};
use crate::song_cmd::{
    audio_span_frames, bad, check_audio, check_audio_span, check_geometry, find_clip, range,
};
use crate::warp::{MAX_WARP_MARKERS, WarpMarker, WarpSettings, source_at_tick};
use crate::{ClipId, DeviceKey, ModelError, RackDoc};

type Found<'d> = (DeviceKey, usize, &'d Clip);

fn replace(device: &DeviceKey, lane: usize, old: &Clip, new: Clip) -> Edit {
    Edit::Clip {
        device: device.clone(),
        lane,
        old: Some(old.clone()),
        new: Some(new),
    }
}

fn audio_of(c: &Clip) -> Result<&AudioClipContent, ModelError> {
    match &c.content {
        ClipContent::Audio(a) => Ok(a),
        _ => Err(bad(format!("clip {} is not an audio clip", c.id.0))),
    }
}

/// The display name of the file an asset id stands for.
fn file_name(doc: &RackDoc, asset: &str) -> String {
    doc.assets
        .get(asset)
        .map_or_else(|| "an unknown file".to_owned(), |m| m.original_name.clone())
}

/// The warp settings without the markers (the markers are merged, not compared).
fn plain_warp(w: &WarpSettings) -> WarpSettings {
    WarpSettings {
        markers: Vec::new(),
        ..w.clone()
    }
}

fn markers_differ(a: ClipId, b: ClipId) -> ModelError {
    bad(format!(
        "clips {} and {} have warp markers that do not meet: joining would change what plays",
        a.0, b.0
    ))
}

/// Whether the time maps of clip `a` (its content `a.1` as it stands, starting at `a.0.start`)
/// and clip `b` agree with a clip that starts like `a` and has `markers`, everywhere they play:
/// the source frame is within a frame and a half at every marker, start and end of the three.
fn maps_agree(
    song: &crate::Song,
    rate: u32,
    a: (&Clip, &AudioClipContent),
    b: (&Clip, &AudioClipContent),
    markers: &[WarpMarker],
) -> bool {
    if !a.1.warp.enabled {
        return true;
    }
    let mut joined = a.1.clone();
    joined.warp.markers = markers.to_vec();
    let mut ticks = vec![a.0.start, a.0.end(), b.0.start, b.0.end()];
    ticks.extend(a.1.warp.markers.iter().map(|m| a.0.start + m.tick));
    ticks.extend(b.1.warp.markers.iter().map(|m| b.0.start + m.tick));
    ticks.extend(markers.iter().map(|m| a.0.start + m.tick));
    let at = |c: &Clip, content: &AudioClipContent, t: i64| {
        source_at_tick(song, rate, c.start, content, t)
    };
    ticks.iter().all(|&t| {
        let mine = at(a.0, &joined, t);
        let first = !(a.0.start..=a.0.end()).contains(&t) || (at(a.0, a.1, t) - mine).abs() <= 1.5;
        let second = !(b.0.start..=b.0.end()).contains(&t) || (at(b.0, b.1, t) - mine).abs() <= 1.5;
        first && second
    })
}

/// The markers of run `a` after clip `b`, which starts `shift` ticks later, joined onto it: those
/// of `a` before the join, one at the join (where the file continues), then those of `b`. Empty
/// when neither has any. Refused when the result would not play what the two clips played.
fn joined_markers(
    song: &crate::Song,
    rate: u32,
    a: (&Clip, &AudioClipContent),
    b: (&Clip, &AudioClipContent),
    shift: i64,
) -> Result<Vec<WarpMarker>, ModelError> {
    if a.1.warp.markers.is_empty() && b.1.warp.markers.is_empty() {
        return Ok(Vec::new());
    }
    let from = i128::from(b.1.source_offset) - i128::from(a.1.source_offset);
    let from = u64::try_from(from).map_err(|_| markers_differ(a.0.id, b.0.id))?;
    let mut out: Vec<WarpMarker> = Vec::new();
    let mut push = |m: WarpMarker| {
        if out
            .last()
            .is_none_or(|p| p.tick < m.tick && p.source < m.source)
        {
            out.push(m);
        }
    };
    for m in a.1.warp.markers.iter().filter(|m| m.tick < shift) {
        push(*m);
    }
    if a.1.warp.enabled {
        push(WarpMarker {
            tick: shift,
            source: from,
        });
    }
    for m in &b.1.warp.markers {
        push(WarpMarker {
            tick: m.tick + shift,
            source: m.source.saturating_add(from),
        });
    }
    if out.len() > MAX_WARP_MARKERS {
        return Err(bad("the joined clip would have too many warp markers"));
    }
    if !maps_agree(song, rate, a, b, &out) {
        return Err(markers_differ(a.0.id, b.0.id));
    }
    Ok(out)
}

/// Plans the join of audio clips `clips` (at least two, one lane, sorted by start).
pub(crate) fn join_audio(
    doc: &RackDoc,
    clips: &[Found<'_>],
) -> Result<(Edit, Option<ClipId>), ModelError> {
    let song = &doc.song;
    let rate = doc.sample_rate;
    let clock = song.frame_clock(rate);
    let (device, lane, first) = (&clips[0].0, clips[0].1, clips[0].2);
    for (_, _, c) in clips {
        let a = audio_of(c)?;
        if c.loop_length.is_some() {
            return Err(bad(format!(
                "clip {} loops: convert the loop to separate clips before joining",
                c.id.0
            )));
        }
        if a.reverse {
            return Err(bad(format!(
                "clip {} plays backwards: a reversed clip cannot be joined",
                c.id.0
            )));
        }
        if c.muted != first.muted {
            return Err(bad("mute or unmute the clips alike before joining them"));
        }
    }
    let mut run = first.clone();
    let mut acc = audio_of(first)?.clone();
    let mut end = first.end();
    for (_, _, next) in &clips[1..] {
        let b = audio_of(next)?;
        if b.asset != acc.asset {
            return Err(bad(format!(
                "clips {} and {} play different files ('{}' and '{}'): only pieces of one file join \
                 as they are; clips of different files join by rendering them",
                run.id.0,
                next.id.0,
                file_name(doc, &acc.asset),
                file_name(doc, &b.asset)
            )));
        }
        if b.ara != acc.ara {
            return Err(bad(format!(
                "clips {} and {} have different ARA edits: only pieces of one edit join",
                run.id.0, next.id.0
            )));
        }
        if next.start > end {
            return Err(bad(format!(
                "clip {} does not touch the clip before it: pieces join as they are only when they touch;                  clips with a gap between them join by rendering them, with silence in the gap",
                next.id.0
            )));
        }
        if b.gain_db.to_bits() != acc.gain_db.to_bits()
            || plain_warp(&b.warp) != plain_warp(&acc.warp)
        {
            return Err(bad(format!(
                "clips {} and {} differ in gain or warp: give them the same settings first",
                run.id.0, next.id.0
            )));
        }
        let asset_frames = doc.assets.get(&acc.asset).map_or(u64::MAX, |m| m.frames);
        let delta = clock.at(next.start).saturating_sub(clock.at(run.start));
        let delta_ticks = next.start - run.start;
        let (expected, _) = acc.piece_from(song, rate, run.start, next.start, delta, asset_frames);
        if expected.abs_diff(b.source_offset) > 1 {
            return Err(bad(format!(
                "clip {} does not continue clip {} in '{}': joining would change what plays",
                next.id.0,
                run.id.0,
                file_name(doc, &acc.asset)
            )));
        }
        if b.fade_in > 0 {
            return Err(bad(format!(
                "clip {} fades in at the join: set its fade in to 0 first",
                next.id.0
            )));
        }
        if next.end() > end {
            if acc.fade_out > 0 {
                return Err(bad(format!(
                    "clip {} fades out at the join: set its fade out to 0 first",
                    run.id.0
                )));
            }
            acc.envelope = join_envelopes(&acc.envelope, &b.envelope, delta)
                .ok_or_else(|| bad("the joined gain envelope would have too many points"))?;
            acc.fade_out = b.fade_out;
            acc.warp.markers = joined_markers(song, rate, (&run, &acc), (next, b), delta_ticks)?;
            acc.pitch_edits = crate::pitch_edit::join_pitch_edits(&acc.pitch_edits, &b.pitch_edits);
            end = next.end();
            run.length = end - run.start;
        } else {
            if b.fade_out > 0 {
                return Err(bad(format!(
                    "clip {} fades out inside the joined clip: set its fade out to 0 first",
                    next.id.0
                )));
            }
            // Inside the run: it must already play what this clip plays.
            if !maps_agree(song, rate, (&run, &acc), (next, b), &acc.warp.markers) {
                return Err(markers_differ(run.id, next.id));
            }
            acc.pitch_edits = crate::pitch_edit::join_pitch_edits(&acc.pitch_edits, &b.pitch_edits);
        }
    }
    let joined = Clip {
        length: end - first.start,
        offset: 0,
        content: ClipContent::Audio(acc),
        ..first.clone()
    };
    check_geometry(joined.start, joined.length, 0, None).map_err(range)?;
    let mut edits: Vec<Edit> = clips[1..]
        .iter()
        .map(|(d, l, c)| Edit::Clip {
            device: d.clone(),
            lane: *l,
            old: Some((*c).clone()),
            new: None,
        })
        .collect();
    edits.push(replace(device, lane, first, joined));
    Ok((Edit::Compound(edits), Some(first.id)))
}

/// What a join of audio clips that cannot stay as they are renders: the track, the span of the
/// clips in ticks and the clips in song order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinRender {
    /// The track's device.
    pub device: DeviceKey,
    /// The lane the clips are on.
    pub lane: usize,
    /// `[start, end)` in ticks: from the first clip's start to the latest end. The gaps between
    /// the clips are silence in the render.
    pub span: (i64, i64),
    /// The clips, by start.
    pub ids: Vec<ClipId>,
}

/// Whether joining the clips `ids` is a render: audio clips of one lane that play more than one
/// file, or that leave a gap between them (a gap is silence, which no clip of the file can play).
/// `None` when it is not (pieces of one file that touch, other kinds of clips, different lanes,
/// unknown clips: [`WorkflowCommand::JoinClips`](crate::WorkflowCommand::JoinClips) says what is
/// wrong). Otherwise what to render, or why the clips cannot be joined that way: a muted clip.
pub fn join_render(doc: &RackDoc, ids: &[ClipId]) -> Option<Result<JoinRender, ModelError>> {
    let mut clips: Vec<Found<'_>> = Vec::new();
    for id in ids {
        if clips.iter().any(|(_, _, c)| c.id == *id) {
            continue;
        }
        clips.push(find_clip(doc, *id).ok()?);
    }
    if clips.len() < 2
        || clips
            .iter()
            .any(|(d, l, _)| *d != clips[0].0 || *l != clips[0].1)
    {
        return None;
    }
    let mut files = std::collections::BTreeSet::new();
    for (_, _, c) in &clips {
        files.insert(&audio_of(c).ok()?.asset);
    }
    clips.sort_by_key(|(_, _, c)| (c.start, c.id));
    let (device, lane) = (clips[0].0.clone(), clips[0].1);
    let start = clips[0].2.start;
    let mut end = clips[0].2.end();
    let mut gap = false;
    for (_, _, c) in &clips {
        gap |= c.start > end;
        end = end.max(c.end());
    }
    if files.len() < 2 && !gap {
        return None;
    }
    if let Some((_, _, c)) = clips.iter().find(|(_, _, c)| c.muted) {
        return Some(Err(bad(format!(
            "clip {} is muted: unmute the clips before joining them",
            c.id.0
        ))));
    }
    Some(Ok(JoinRender {
        device,
        lane,
        span: (start, end),
        ids: clips.iter().map(|(_, _, c)| c.id).collect(),
    }))
}

/// Plans `RenderJoin`: the clips of [`join_render`] go and the first clip's id now spans them,
/// playing `audio`, the render of what they played.
pub(crate) fn render_join(
    doc: &RackDoc,
    ids: &[ClipId],
    audio: AudioClipContent,
) -> Result<(Edit, Option<ClipId>), ModelError> {
    let plan = join_render(doc, ids).unwrap_or_else(|| {
        Err(bad(
            "only audio clips of one lane that play different files or leave a gap join by rendering",
        ))
    })?;
    if audio.reverse || audio.warp.active() {
        return Err(bad("a rendered join is plain audio: no reverse, no warp"));
    }
    check_audio(doc, &audio)?;
    let (start, end) = plan.span;
    check_audio_span(&audio, audio_span_frames(doc, start, end - start, None))?;
    let found: Vec<Found<'_>> = plan
        .ids
        .iter()
        .map(|id| find_clip(doc, *id))
        .collect::<Result<_, _>>()?;
    let first = found[0].2;
    let audio = AudioClipContent {
        xfade: audio_of(first)?.xfade,
        ..audio
    };
    let joined = Clip {
        length: end - start,
        offset: 0,
        loop_length: None,
        content: ClipContent::Audio(audio),
        ..first.clone()
    };
    check_geometry(joined.start, joined.length, 0, None).map_err(range)?;
    let mut edits: Vec<Edit> = found[1..]
        .iter()
        .map(|(d, l, c)| Edit::Clip {
            device: d.clone(),
            lane: *l,
            old: Some((*c).clone()),
            new: None,
        })
        .collect();
    edits.push(replace(&plan.device, plan.lane, first, joined));
    Ok((Edit::Compound(edits), Some(first.id)))
}

/// Plans `MoveCrossfade`: the overlap that audio clip `later` makes with the clip before it
/// moves by `delta` ticks.
pub(crate) fn move_crossfade(
    doc: &RackDoc,
    later: ClipId,
    delta: i64,
) -> Result<(Edit, Option<ClipId>), ModelError> {
    if delta == 0 {
        return Err(bad("the crossfade does not move"));
    }
    let (device, lane, lc) = find_clip(doc, later)?;
    let song = &doc.song;
    let rate = doc.sample_rate;
    let zone = song
        .track(&device)
        .and_then(|t| t.lanes.get(lane))
        .and_then(|l| crossfades(l).into_iter().find(|z| z.later == later))
        .ok_or_else(|| {
            bad(format!(
                "clip {} does not crossfade with a clip before it",
                later.0
            ))
        })?;
    let (_, _, ec) = find_clip(doc, zone.earlier)?;
    let (la, ea) = (audio_of(lc)?, audio_of(ec)?);
    if la.reverse || ea.reverse {
        return Err(bad("the crossfade of a reversed clip cannot be moved"));
    }
    if lc.loop_length.is_some() || ec.loop_length.is_some() {
        return Err(bad("the crossfade of a looped clip cannot be moved"));
    }
    if zone.end != ec.end() {
        return Err(bad(
            "the clip before runs past the crossfade: only a crossfade where it ends can move",
        ));
    }
    let (new_start, new_end) = (lc.start + delta, zone.end + delta);
    if new_start <= ec.start || new_end >= lc.end() {
        return Err(range(
            "the crossfade cannot move that far: it has to stay inside both clips",
        ));
    }
    let clock = song.frame_clock(rate);
    let asset_frames = doc.assets.get(&la.asset).map_or(u64::MAX, |m| m.frames);
    // The later clip starts at the new tick and plays the same audio at every tick.
    let mut later_audio = la.clone();
    if delta > 0 {
        let plain = clock.at(new_start) - clock.at(lc.start);
        let (offset, markers) = la.piece_from(song, rate, lc.start, new_start, plain, asset_frames);
        later_audio.source_offset = offset;
        later_audio.warp.markers = markers;
        later_audio.envelope = slice_envelope(&la.envelope, plain, u64::MAX);
    } else {
        let plain = clock.at(lc.start) - clock.at(new_start);
        let no_audio = || bad("the clip has no audio before its start to crossfade over");
        if la.warp.enabled {
            let at = source_at_tick(song, rate, lc.start, la, new_start).round();
            if at < 0.0 {
                return Err(no_audio());
            }
            later_audio.source_offset = at as u64;
            later_audio.warp.markers =
                la.warp
                    .markers_after(delta, la.source_offset, later_audio.source_offset);
        } else {
            later_audio.source_offset = la.source_offset.checked_sub(plain).ok_or_else(no_audio)?;
        }
        later_audio.envelope = extend_envelope_start(&la.envelope, plain)
            .ok_or_else(|| bad("the gain envelope would have too many points"))?;
    }
    // The earlier clip must still have audio to play where it now reaches.
    if delta > 0 {
        let earlier_frames = doc.assets.get(&ea.asset).map_or(u64::MAX, |m| m.frames);
        let needed = source_at_tick(song, rate, ec.start, ea, new_end);
        if needed > earlier_frames as f64 + 1.0 {
            return Err(bad("the clip before has no audio left after its end"));
        }
    }
    let new_later = Clip {
        start: new_start,
        length: lc.end() - new_start,
        offset: 0,
        content: ClipContent::Audio(later_audio),
        ..lc.clone()
    };
    let new_earlier = Clip {
        length: new_end - ec.start,
        ..ec.clone()
    };
    for c in [&new_later, &new_earlier] {
        check_geometry(c.start, c.length, 0, None).map_err(range)?;
    }
    Ok((
        Edit::Compound(vec![
            replace(&device, lane, ec, new_earlier),
            replace(&device, lane, lc, new_later),
        ]),
        Some(later),
    ))
}

/// Plans `ResizeCrossfade`: the overlap that audio clip `later` makes with the clip before it
/// grows by `delta` ticks (shrinks for a negative one). The later clip stays where it is and
/// the clip before ends `delta` ticks later, so only the earlier clip's tail changes length.
pub(crate) fn resize_crossfade(
    doc: &RackDoc,
    later: ClipId,
    delta: i64,
) -> Result<(Edit, Option<ClipId>), ModelError> {
    if delta == 0 {
        return Err(bad("the crossfade keeps its length"));
    }
    let (device, lane, lc) = find_clip(doc, later)?;
    let song = &doc.song;
    let zone = song
        .track(&device)
        .and_then(|t| t.lanes.get(lane))
        .and_then(|l| crossfades(l).into_iter().find(|z| z.later == later))
        .ok_or_else(|| {
            bad(format!(
                "clip {} does not crossfade with a clip before it",
                later.0
            ))
        })?;
    let (_, _, ec) = find_clip(doc, zone.earlier)?;
    let ea = audio_of(ec)?;
    audio_of(lc)?;
    if ea.reverse {
        return Err(bad("the crossfade of a reversed clip cannot be resized"));
    }
    if lc.loop_length.is_some() || ec.loop_length.is_some() {
        return Err(bad("the crossfade of a looped clip cannot be resized"));
    }
    if zone.end != ec.end() {
        return Err(bad(
            "the clip before runs past the crossfade: only a crossfade where it ends can be resized",
        ));
    }
    let new_end = zone.end + delta;
    if new_end <= lc.start || new_end >= lc.end() {
        return Err(range(
            "the crossfade cannot be that long or that short: it has to stay inside the later clip",
        ));
    }
    // A longer crossfade needs audio left in the earlier clip's file.
    if delta > 0 {
        let frames = doc.assets.get(&ea.asset).map_or(u64::MAX, |m| m.frames);
        let needed = source_at_tick(song, doc.sample_rate, ec.start, ea, new_end);
        if needed > frames as f64 + 1.0 {
            return Err(bad("the clip before has no audio left after its end"));
        }
    }
    let new_earlier = Clip {
        length: new_end - ec.start,
        ..ec.clone()
    };
    check_geometry(new_earlier.start, new_earlier.length, 0, None).map_err(range)?;
    Ok((
        Edit::Compound(vec![replace(&device, lane, ec, new_earlier)]),
        Some(later),
    ))
}
