//! Flattening of clips into song-time events (what the app turns into the engine `SongInput`).
//!
//! Rules (all integer tick maths, deterministic):
//! - **Audible spans.** On a lane, unmuted clips are ordered by `(start, id)`; a later
//!   clip hides every earlier one where they overlap. A clip is audible on its span
//!   `[start, start + length)` minus the spans of all later unmuted clips. Muted clips neither
//!   play nor hide anything. Audible spans of one lane never overlap.
//! - **Note lanes.** A track's note lanes flatten one by one with the rules below (clips of
//!   different lanes never hide each other) and a muted lane contributes nothing. The notes of
//!   the lanes merge, sorted by `(tick, key)` with the earlier lane first at an equal tick and
//!   key; the controller points of a kind merge by tick, the later lane winning at an equal tick.
//! - **Content mapping.** At song tick `t` a clip shows content position
//!   `u = offset + (t - start)`; with `loop_length = Some(n)` the content window `[0, n)`
//!   repeats, so the position is `u mod n` and each repetition is a separate piece.
//! - **Notes.** A note plays when its content tick falls inside a piece of an audible span; it
//!   is cut at the end of that piece (the clip end, the loop repetition end, or where a later
//!   clip takes over). Notes outside the loop window or before the offset never play.
//! - **Tails.** With [`Song::tails`] on ([`flatten_notes_with`]) a note is not cut at the end of
//!   its piece: only its start is held to the audible span, and it plays for its own length
//!   (the engine releases it at a loop wrap and at stop). Everything else above is unchanged.
//! - **Swing.** A note clip with a [`StepGrid`](super::StepGrid) swings
//!   its notes before anything else: with `s` the step length in ticks, a note whose content
//!   tick `t` (`Note::tick`, counted from the content start, so the clip offset and the loop
//!   do not move the steps) has `t mod 2s` in `[s, 2s)` starts `(swing * s + 100) / 200` ticks
//!   later (integer division); its length is unchanged and notes in even steps do not move.
//!   Every loop pass swings alike. The existing note rule then applies to the *swung* start:
//!   a note belongs to a piece when its unswung content tick is inside the piece's content
//!   window (so a note before the offset never plays), and it plays only if its swung start
//!   is still inside the window (a note the delay pushes past the clip end, the loop end or
//!   the start of a later clip is dropped, like any note that starts outside the piece); it
//!   is cut at the piece end as before.
//! - **Live groove.** After all of the above, a track's [`Track::groove`] moves each flattened
//!   note by the offset of the slot of the song-grid position nearest to it and scales its
//!   velocity, both by the track's strength ([`flatten_track_notes`]); lengths stay. A note lane
//!   with a groove of its own ([`Lane::groove`]) plays that instead of the track's for all its
//!   clips, and a clip with a groove of its own ([`Clip::groove`]) plays that instead of both:
//!   the most specific groove plays, they never add up.
//! - **Automation.** Each piece emits a point at its start carrying the content value there
//!   (interpolated if between points, the first value before the first point), then every
//!   content point inside the piece. A ramp still running at the end of a piece gets a closing
//!   point on the piece's last tick with the interpolated value, so the flattened curve equals
//!   the content at every integer tick of every audible span. The last point of a piece is
//!   always `Step`: between pieces and clips the value holds. In a looped clip the content
//!   value inside the window is computed from all points, so a ramp towards a point at or after
//!   the loop end is honoured up to the loop end.
//! - **Static value.** A lane with a [`Lane::static_value`] gives it wherever no piece plays: a
//!   Step point at tick 0 when the first piece starts later, one at the end of each piece that is
//!   not followed at once by the next, and the lone point `(0, value, Step)` when no clip has a
//!   point at all. The engine holds the last point, so it needs no part in this. A muted lane
//!   flattens to nothing.
//! - **Controllers.** [`flatten_controllers`] treats each controller lane of a note clip like an
//!   automation lane (same pieces, offsets, loops and hiding), with one difference: a lane says
//!   nothing before its first point, so a piece emits a point at its start only when the lane
//!   already has a value there (an earlier point, or a ramp running through it); a point inside
//!   the piece is emitted at its own tick. Lanes of the same kind in several clips of the lane
//!   join into one list per kind. Between pieces the value holds. The track's own controller
//!   lanes ([`Track::controllers`], song ticks, no pieces) join the lists by tick, winning an
//!   equal tick.
//! - **Note expression.** [`flatten_expression`] finds the notes the same way as the notes and gives
//!   the curves of each note that has some (the clip's `midi` data) in song ticks, after the note's
//!   swing and live groove.
//! - **Program changes and SysEx.** [`flatten_midi_data`] windows each clip's `midi` data like a
//!   controller lane (same pieces, offsets, loops and hiding): the program in force at the start
//!   of a piece is repeated there, the messages inside the piece keep their place. Only a MIDI
//!   file export reads it.
//! - **Audio.** See [`flatten_audio`]: the same audible spans, converted from ticks to
//!   frames with the tempo map, one [`AudioRegion`] per span. The lanes of an audio track play
//!   together ([`Track::played_audio_lanes`]), each as a lane of its own ([`flatten_audio_lane`]).

use super::{
    AudioClipContent, AutomationPoint, Clip, ClipContent, ClipId, Curve, FadeCurve, Lane, LaneKind,
    Song, Track, TrackGroove,
};
use crate::DeviceKey;
use crate::ara::AraDoc;
use crate::controller::{ControllerKind, value_at as lane_value_at};
use crate::warp::{WarpJob, warp_job};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The audible spans `(clip, start, end)` of a lane's clips, sorted by start (rules in
/// the module docs). The UI can draw the hidden parts of a clip from it.
pub fn audible_spans(lane: &Lane) -> Vec<(ClipId, i64, i64)> {
    let mut clips: Vec<&Clip> = lane.clips.iter().filter(|c| !c.muted).collect();
    clips.sort_by_key(|c| (c.start, c.id));
    let mut out = Vec::new();
    for (i, c) in clips.iter().enumerate() {
        let mut spans = vec![(c.start, c.end())];
        for later in &clips[i + 1..] {
            if later.start >= c.end() {
                break;
            }
            let (ls, le) = (later.start, later.end());
            spans = spans
                .into_iter()
                .flat_map(|(a, b)| {
                    [(a, b.min(ls)), (a.max(le), b)]
                        .into_iter()
                        .filter(|(x, y)| x < y)
                })
                .collect();
        }
        out.extend(spans.into_iter().map(|(a, b)| (c.id, a, b)));
    }
    out.sort_by_key(|&(id, a, _)| (a, id));
    out
}

/// The pieces `(song start, song end, content start)` of clip `c` over the song span `[a, b)`:
/// one piece without a loop, one per loop repetition with one.
fn pieces(c: &Clip, a: i64, b: i64) -> Vec<(i64, i64, i64)> {
    match c.loop_length {
        None => vec![(a, b, c.offset + (a - c.start))],
        Some(n) => {
            let mut out = Vec::new();
            let mut s = a;
            while s < b {
                let cs = (c.offset + (s - c.start)).rem_euclid(n);
                let e = (s + n - cs).min(b);
                out.push((s, e, cs));
                s = e;
            }
            out
        }
    }
}

/// Each audible piece of a lane: `(clip, song start, song end, content start)` in song order.
pub fn audible_pieces(lane: &Lane) -> Vec<(&Clip, i64, i64, i64)> {
    let by_id: BTreeMap<ClipId, &Clip> = lane.clips.iter().map(|c| (c.id, c)).collect();
    audible_spans(lane)
        .into_iter()
        .flat_map(|(id, a, b)| {
            let c = by_id[&id];
            pieces(c, a, b)
                .into_iter()
                .map(move |(s, e, cs)| (c, s, e, cs))
        })
        .collect()
}

/// The notes a track's played note lanes play, as `(song tick, length, key, velocity)` sorted
/// by `(tick, key)` (rules in the module docs). The lanes' notes merge; at an equal tick and key
/// the earlier lane comes first. Track mute and solo are not applied here; see
/// [`effective_tracks`].
pub fn flatten_notes(track: &Track) -> Vec<(i64, i64, u8, f32)> {
    flatten_notes_with(track, false)
}

/// [`flatten_notes`] with the tails switch of [`Song::tails`]: with `tails` a note keeps its own
/// length (only its start must fall in an audible piece, so the note rings out past the clip
/// end, the loop end or the start of a later clip); without it the note is cut at the end of
/// its piece.
pub fn flatten_notes_with(track: &Track, tails: bool) -> Vec<(i64, i64, u8, f32)> {
    flatten_notes_of(track, tails, |_, _| true)
}

/// [`flatten_notes_with`] for the clips `keep` accepts only (it is given the lane and the clip). Which clips hide which is decided
/// first, over all of them, so a note a later clip hides stays hidden whatever `keep` says.
fn flatten_notes_of(
    track: &Track,
    tails: bool,
    keep: impl Fn(&Lane, &Clip) -> bool,
) -> Vec<(i64, i64, u8, f32)> {
    let mut out = Vec::new();
    for lane in track.played_note_lanes() {
        for (clip, s, e, cs) in audible_pieces(lane) {
            let ClipContent::Notes(notes) = &clip.content else {
                continue;
            };
            if !keep(lane, clip) {
                continue;
            }
            let ce = cs + (e - s);
            let from = notes.partition_point(|n| n.tick < cs);
            for n in notes[from..].iter().take_while(|n| n.tick < ce) {
                let tick = clip.grid.map_or(n.tick, |g| g.swung(n.tick));
                if n.muted || tick >= ce {
                    continue; // muted, or swung out of the piece
                }
                let t = s + (tick - cs);
                let length = if tails { n.length } else { n.length.min(e - t) };
                out.push((t, length, n.key, n.velocity));
            }
        }
    }
    // Stable: equal `(tick, key)` keep the lane order.
    out.sort_by_key(|&(t, _, k, _)| (t, k));
    out
}

/// What the engine plays on a track: [`flatten_notes_with`] with the song's tails switch and then
/// the track's live groove ([`Track::groove`], applied by [`crate::groove::groove_notes`]; a
/// groove that names nothing plays nothing different). The stored notes are not touched, so this
/// is the one flattening the engine, the offline render and the MIDI export all use.
pub fn flatten_track_notes(song: &Song, track: &Track) -> Vec<(i64, i64, u8, f32)> {
    let live = |g: &TrackGroove| Some((song.groove(&g.name)?, g.strength));
    // The groove a clip names itself, else its lane's: the most specific wins, the track's is
    // the fallback of the clips that name none.
    fn own_of<'a>(lane: &'a Lane, clip: &'a Clip) -> Option<&'a TrackGroove> {
        clip.groove.as_deref().or(lane.groove.as_ref())
    }
    let own: Vec<&TrackGroove> = track
        .played_note_lanes()
        .flat_map(|l| l.clips.iter().filter_map(move |c| own_of(l, c)))
        .collect();
    let apply = |notes, groove: Option<&TrackGroove>| match groove.and_then(live) {
        Some((groove, strength)) => crate::groove::groove_notes(notes, &groove, strength),
        None => notes,
    };
    if own.is_empty() {
        return apply(flatten_notes_with(track, song.tails), track.groove.as_ref());
    }
    // Clips with a groove of their own (or on a lane with one) play it instead of the track's;
    // the rest play the track's.
    let mut out = apply(
        flatten_notes_of(track, song.tails, |l, c| own_of(l, c).is_none()),
        track.groove.as_ref(),
    );
    let mut seen: Vec<&TrackGroove> = Vec::new();
    for g in own {
        if seen.contains(&g) {
            continue;
        }
        seen.push(g);
        let notes = flatten_notes_of(track, song.tails, |l, c| own_of(l, c) == Some(g));
        out.extend(apply(notes, Some(g)));
    }
    // Stable: equal `(tick, key)` keep the order of the groups above.
    out.sort_by_key(|&(t, _, k, _)| (t, k));
    out
}

/// The per-note expression of one flattened note: the note's song tick (as
/// [`flatten_track_notes`] gives it, swing and live groove included) and key, and each curve as
/// `(song tick, value)` points in time order (pitch in semitones, pressure and timbre `0..=1`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlatExpression {
    /// Song tick of the note's start.
    pub tick: i64,
    /// Key of the note.
    pub key: u8,
    /// Pitch offset points, semitones.
    pub pitch: Vec<(i64, f32)>,
    /// Pressure points.
    pub pressure: Vec<(i64, f32)>,
    /// Timbre (slide) points.
    pub timbre: Vec<(i64, f32)>,
}

/// The expression of the notes a track's played note lanes play (the notes of
/// [`flatten_track_notes`]): for each played note with curves in its clip's
/// [`crate::MidiData`], the curves moved to song ticks. A note is found like the notes
/// themselves (the same audible pieces, offsets, loops, swing and mutes), so a note a later clip
/// hides, a muted note and a note outside the loop window carry no expression either; the start
/// tick follows the live groove that applies to the note's clip. The entries come in lane and clip
/// order, not sorted. Empty when no clip carries any.
pub fn flatten_expression(song: &Song, track: &Track) -> Vec<FlatExpression> {
    let mut out = Vec::new();
    for lane in track.played_note_lanes() {
        for (clip, s, e, cs) in audible_pieces(lane) {
            let ClipContent::Notes(notes) = &clip.content else {
                continue;
            };
            if clip.midi.expression.is_empty() {
                continue;
            }
            let groove = clip
                .groove
                .as_deref()
                .or(lane.groove.as_ref())
                .or(track.groove.as_ref())
                .and_then(|g| Some((song.groove(&g.name)?, g.strength)));
            let ce = cs + (e - s);
            let from = notes.partition_point(|n| n.tick < cs);
            for n in notes[from..].iter().take_while(|n| n.tick < ce) {
                let swung = clip.grid.map_or(n.tick, |g| g.swung(n.tick));
                if n.muted || swung >= ce {
                    continue;
                }
                let Some(x) = clip.midi.expression_of(n.tick, n.key) else {
                    continue;
                };
                let mut tick = s + (swung - cs);
                if let Some((groove, strength)) = &groove {
                    let moved = crate::groove::groove_notes(
                        vec![(tick, n.length, n.key, n.velocity)],
                        groove,
                        *strength,
                    );
                    tick = moved.first().map_or(tick, |m| m.0);
                }
                let at = |c: &[crate::ExpressionPoint]| {
                    c.iter().map(|p| (tick + p.tick, p.value)).collect()
                };
                out.push(FlatExpression {
                    tick,
                    key: n.key,
                    pitch: at(&x.pitch),
                    pressure: at(&x.pressure),
                    timbre: at(&x.timbre),
                });
            }
        }
    }
    out
}

/// The content value at content position `c` and the shape of the curve leaving it.
/// `points` is non-empty and sorted by tick.
fn value_at(points: &[AutomationPoint], c: i64) -> (f32, Curve) {
    let i = points.partition_point(|p| p.tick <= c);
    if i == 0 {
        return (points[0].value, Curve::Step);
    }
    let p = points[i - 1];
    match points.get(i) {
        Some(n) if p.curve.ramps() => {
            let frac = (c - p.tick) as f64 / (n.tick - p.tick) as f64;
            (
                p.curve.blend(f64::from(p.value), f64::from(n.value), frac) as f32,
                p.curve,
            )
        }
        _ => (p.value, Curve::Step),
    }
}

/// The most straight ramps a cut bent segment is replayed as.
const BEND_CHAIN: i64 = 128;

/// The points one piece of an automation clip emits: the piece spans the song ticks `[s, e)` and
/// shows the content from `cs` (rules in the module docs). Never empty for non-empty `points`.
pub(crate) fn automation_piece(
    points: &[AutomationPoint],
    (s, e): (i64, i64),
    cs: i64,
) -> Vec<(i64, f32, Curve)> {
    let ce = cs + (e - s);
    let (v, curve) = value_at(points, cs);
    let mut out = vec![(s, v, curve)];
    let from = points.partition_point(|p| p.tick <= cs);
    for p in points[from..].iter().take_while(|p| p.tick < ce) {
        out.push((s + (p.tick - cs), p.value, value_at(points, p.tick).1));
    }
    let last = out.len() - 1;
    if out[last].2.ramps() {
        if out[last].0 < e - 1 {
            out.push((e - 1, value_at(points, ce - 1).0, Curve::Step));
        } else {
            out[last].2 = Curve::Step;
        }
    }
    if out.iter().any(|p| matches!(p.2, Curve::Bend(_))) {
        out = chain_cut_bends(points, out, s, cs);
    }
    out
}

/// A bent segment survives flattening only when the piece holds all of it, from its own point to
/// the next one. A segment the piece starts inside or ends inside (a cut clip, a loop end) is
/// replayed as a chain of at most [`BEND_CHAIN`] straight ramps that follow the curve, since a
/// part of a power curve is not a power curve.
fn chain_cut_bends(
    points: &[AutomationPoint],
    out: Vec<(i64, f32, Curve)>,
    s: i64,
    cs: i64,
) -> Vec<(i64, f32, Curve)> {
    let mut fixed = Vec::with_capacity(out.len());
    for (i, &(t, v, curve)) in out.iter().enumerate() {
        let Curve::Bend(_) = curve else {
            fixed.push((t, v, curve));
            continue;
        };
        let c = cs + (t - s);
        let k = points.partition_point(|p| p.tick <= c);
        let whole = points[k - 1].tick == c
            && match (points.get(k), out.get(i + 1)) {
                (Some(n), Some(&(t2, ..))) => cs + (t2 - s) == n.tick,
                _ => false,
            };
        if whole {
            fixed.push((t, v, curve));
            continue;
        }
        let end = out.get(i + 1).map_or(t + 1, |p| p.0);
        let step = ((end - t) + BEND_CHAIN - 1) / BEND_CHAIN;
        let mut at = t;
        while at < end {
            fixed.push((at, value_at(points, cs + (at - s)).0, Curve::Linear));
            at += step.max(1);
        }
    }
    fixed
}

/// The points one piece of a controller lane emits (see [`automation_piece`] for the arguments;
/// empty when the lane says nothing over the piece).
pub(crate) fn controller_piece(
    points: &[AutomationPoint],
    (s, e): (i64, i64),
    cs: i64,
) -> Vec<(i64, f32, Curve)> {
    let ce = cs + (e - s);
    let mut out = Vec::new();
    if let Some((v, curve)) = lane_value_at(points, cs) {
        out.push((s, v, curve));
    }
    let from = points.partition_point(|p| p.tick <= cs);
    for p in points[from..].iter().take_while(|p| p.tick < ce) {
        out.push((s + (p.tick - cs), p.value, p.curve));
    }
    let Some(&(last_tick, last_value, last_curve)) = out.last() else {
        return out;
    };
    if last_curve == Curve::Linear {
        // A ramp still running at the end of the piece: close it on the last tick.
        let at_end = lane_value_at(points, ce - 1).map_or(last_value, |(v, _)| v);
        if last_tick < e - 1 {
            out.push((e - 1, at_end, Curve::Step));
        } else if let Some(last) = out.last_mut() {
            last.2 = Curve::Step;
        }
    }
    out
}

/// The automation of lane `lane` of a track as `(song tick, value, curve)` with strictly
/// increasing ticks (rules in the module docs). Empty for the note lane or a bad index.
pub fn flatten_automation(track: &Track, lane: usize) -> Vec<(i64, f32, Curve)> {
    let Some(lane) = track
        .lanes
        .get(lane)
        .filter(|l| matches!(l.kind, LaneKind::Automation(_)) && !l.muted)
    else {
        return Vec::new();
    };
    let mut out: Vec<(i64, f32, Curve)> = Vec::new();
    // The end of the last piece, where the static value takes over unless a piece follows.
    let mut open_end: Option<i64> = None;
    for (clip, s, e, cs) in audible_pieces(lane) {
        let ClipContent::Automation(points) = &clip.content else {
            continue;
        };
        if points.is_empty() {
            continue;
        }
        if let (Some(v), Some(end)) = (lane.static_value, open_end.take())
            && end < s
        {
            out.push((end, v, Curve::Step));
        }
        out.extend(automation_piece(points, (s, e), cs));
        open_end = Some(e);
    }
    if let Some(v) = lane.static_value {
        match open_end {
            // No clip plays: the static value holds the whole song.
            None => out.push((0, v, Curve::Step)),
            Some(end) => {
                out.push((end, v, Curve::Step));
                // Before the first piece.
                if out.first().is_some_and(|p| p.0 > 0) {
                    out.insert(0, (0, v, Curve::Step));
                }
            }
        }
    }
    out
}

/// The step offset a pattern lane's clips ask for, as a lane of the device's `step.offset` param:
/// `(song tick, offset, Step)` with strictly increasing ticks, empty when no audible clip of lane
/// `lane` has a [`Clip::pattern_offset`] (so a project without offsets plays as it always did).
///
/// The offset of a clip holds over its audible pieces and is `0` where no clip plays. The engine
/// applies a lane once per batch, at the batch's first tick, so every change is put `lead` ticks
/// before the tick it is for (a batch's worth of ticks, see `atomik_render`): the batch that holds
/// the first step of a clip already has the clip's offset. A change never moves before the
/// previous one or tick 0. Two clips that follow each other with the same offset make no change
/// between them.
pub fn flatten_pattern_offsets(track: &Track, lane: usize, lead: i64) -> Vec<(i64, f32, Curve)> {
    let Some(lane) = track.lanes.get(lane).filter(|l| {
        !l.muted && matches!(&l.kind, LaneKind::Automation(p) if p == crate::steps::PATTERN_PARAM)
    }) else {
        return Vec::new();
    };
    // `(tick, offset)`: from `tick` on the offset is `offset`.
    let mut changes: Vec<(i64, u8)> = Vec::new();
    let (mut now, mut end) = (0u8, 0i64);
    let mut push = |tick: i64, offset: u8, now: &mut u8| {
        if *now != offset {
            changes.push((tick, offset));
            *now = offset;
        }
    };
    for (clip, s, e, _) in audible_pieces(lane) {
        if !matches!(clip.content, ClipContent::Automation(ref p) if !p.is_empty()) {
            continue;
        }
        if s > end {
            push(end, 0, &mut now);
        }
        push(s, clip.pattern_offset, &mut now);
        end = e;
    }
    push(end, 0, &mut now);
    if changes.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(i64, f32, Curve)> = Vec::with_capacity(changes.len() + 1);
    let lead = lead.max(0);
    for (tick, offset) in changes {
        let floor = out.last().map_or(0, |p| p.0 + 1);
        let at = (tick - lead).max(floor);
        if out.is_empty() && at > 0 {
            out.push((0, 0.0, Curve::Step));
        }
        out.push((at, f32::from(offset), Curve::Step));
    }
    out
}

/// One kind's flattened controller points: `(song tick, value, curve)`.
pub type FlatController = (ControllerKind, Vec<(i64, f32, Curve)>);

/// The controller data a track plays: for each controller kind in use (sorted by kind)
/// the points `(song tick, value, curve)` with strictly increasing ticks (rules in the module
/// docs). The controller lanes of the track's played note lanes ([`flatten_clip_controllers`])
/// and the track's own ([`Track::controllers`]) merge by tick; at an equal tick the later note
/// lane wins over an earlier one and the track's own point over any. Empty without controller
/// lanes. Track mute and solo are not applied here.
pub fn flatten_controllers(track: &Track) -> Vec<FlatController> {
    let clips = flatten_clip_controllers(track);
    if track.controllers.is_empty() {
        return clips;
    }
    let mut by_kind: BTreeMap<ControllerKind, Vec<(i64, f32, Curve)>> = clips.into_iter().collect();
    for lane in &track.controllers {
        let points = by_kind.entry(lane.kind).or_default();
        // The points of the clips and the track's own join by tick; at an equal tick the track's
        // own point wins.
        points.retain(|p| lane.points.binary_search_by_key(&p.0, |q| q.tick).is_err());
        points.extend(lane.points.iter().map(|p| (p.tick, p.value, p.curve)));
        points.sort_by_key(|p| p.0);
    }
    by_kind.retain(|_, v| !v.is_empty());
    by_kind.into_iter().collect()
}

/// [`flatten_controllers`] for the controller lanes of the track's note clips alone: what the
/// clips play, without the track's own lanes ([`Track::controllers`]).
pub fn flatten_clip_controllers(track: &Track) -> Vec<FlatController> {
    let mut by_kind: BTreeMap<ControllerKind, Vec<(i64, f32, Curve)>> = BTreeMap::new();
    let mut lanes = track.played_note_lanes();
    let first = lanes.next().map(lane_controllers).unwrap_or_default();
    // One lane is the common case and needs no merge.
    let rest: Vec<_> = lanes.map(lane_controllers).collect();
    if rest.is_empty() {
        by_kind = first;
    } else {
        for map in std::iter::once(first).chain(rest) {
            for (kind, points) in map {
                by_kind.entry(kind).or_default().extend(points);
            }
        }
        for points in by_kind.values_mut() {
            // Stable by tick, so of two points at one tick the later lane's comes last: keep it.
            points.sort_by_key(|p| p.0);
            let mut merged: Vec<(i64, f32, Curve)> = Vec::with_capacity(points.len());
            for p in points.drain(..) {
                match merged.last_mut() {
                    Some(last) if last.0 == p.0 => *last = p,
                    _ => merged.push(p),
                }
            }
            *points = merged;
        }
    }
    by_kind.retain(|_, v| !v.is_empty());
    by_kind.into_iter().collect()
}

/// The controller points of one note lane, per kind.
fn lane_controllers(lane: &Lane) -> BTreeMap<ControllerKind, Vec<(i64, f32, Curve)>> {
    let mut by_kind: BTreeMap<ControllerKind, Vec<(i64, f32, Curve)>> = BTreeMap::new();
    for (clip, s, e, cs) in audible_pieces(lane) {
        for ctl in &clip.controllers {
            by_kind
                .entry(ctl.kind)
                .or_default()
                .extend(controller_piece(&ctl.points, (s, e), cs));
        }
    }
    by_kind
}

/// What [`flatten_midi_data`] gathers: program changes (at song ticks, bank select included) with
/// strictly increasing ticks and SysEx messages `(song tick, data bytes)` sorted by tick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlatMidiData {
    /// Program changes.
    pub programs: Vec<crate::midi_data::ProgramChange>,
    /// SysEx messages (the bytes between `F0` and `F7`).
    pub sysex: Vec<(i64, Vec<u8>)>,
}

/// The program changes and SysEx messages a track's played note lanes carry (rules in the
/// module docs). The lanes merge by tick, the later lane winning a program change at an equal
/// tick. Empty when no clip carries any. Track mute and solo are not applied here.
pub fn flatten_midi_data(track: &Track) -> FlatMidiData {
    let mut all = crate::midi_data::MidiData::default();
    for lane in track.played_note_lanes() {
        for (clip, s, e, cs) in audible_pieces(lane) {
            if clip.midi.has_messages() {
                all.append(clip.midi.window(cs, cs + (e - s), s));
            }
        }
    }
    FlatMidiData {
        programs: all.programs,
        sysex: all.sysex.into_iter().map(|s| (s.tick, s.data)).collect(),
    }
}

/// One parameter's flattened clip-lane points: `(device, param, [(song tick, value, curve)])`.
pub type FlatParam = (DeviceKey, String, Vec<FlatPoint>);

/// One flattened point: `(song tick, value, curve)`.
pub type FlatPoint = (i64, f32, Curve);

/// The device-parameter lanes a track's played note lanes play: for each `(device, param)` in
/// use (sorted) the points `(song tick, value, curve)` with strictly increasing ticks (rules in
/// the module docs). Each lane flattens like an automation lane ([`flatten_automation`]: a piece
/// starts with the value it has there, a ramp cut by the piece end is closed, the last point of a
/// piece holds), so the value holds between clips. The points of several note lanes merge by
/// tick, the later lane winning at an equal tick. Empty without parameter lanes. Track mute and
/// solo are not applied here, and neither is the override by a track's own automation lane of the
/// same param (the render does that).
pub fn flatten_param_lanes(track: &Track) -> Vec<FlatParam> {
    let mut by_param: BTreeMap<(DeviceKey, String), Vec<FlatPoint>> = BTreeMap::new();
    for lane in track.played_note_lanes() {
        for (clip, s, e, cs) in audible_pieces(lane) {
            for p in &clip.param_lanes {
                if p.points.is_empty() {
                    continue;
                }
                by_param
                    .entry((p.device.clone(), p.param.clone()))
                    .or_default()
                    .extend(automation_piece(&p.points, (s, e), cs));
            }
        }
    }
    by_param
        .into_iter()
        .map(|((device, param), mut points)| {
            // Stable by tick, so of two points at one tick the later one comes last: keep it.
            points.sort_by_key(|p| p.0);
            let mut merged: Vec<(i64, f32, Curve)> = Vec::with_capacity(points.len());
            for p in points {
                match merged.last_mut() {
                    Some(last) if last.0 == p.0 => *last = p,
                    _ => merged.push(p),
                }
            }
            (device, param, merged)
        })
        .collect()
}

/// The tracks that play: unmuted tracks, and if any track is soloed, only the soloed ones
/// among them, and the automation tracks (a solo is about what is heard from notes and audio:
/// it never stops the fader or effect automation, only a mute does). A mute or solo on a folder
/// counts for each track in it ([`Song::played_flags`]). Display order is kept.
pub fn effective_tracks(song: &Song) -> Vec<&Track> {
    let flags = song.played_flags();
    let any_solo = flags.iter().any(|f| f.1);
    song.tracks
        .iter()
        .zip(flags)
        .filter(|(t, (muted, solo))| !muted && (!any_solo || *solo || t.is_automation_only()))
        .map(|(t, _)| t)
        .collect()
}

/// One stretch of audio the track player plays, in song frames. Regions of one track are
/// sorted by `(song_start_frame, end)`; they overlap only where a crossfade mixes two clips
/// (see [`flatten_audio`]), never more than two at a time.
///
/// The player starts reading `asset` at frame `source_offset` at song frame `song_start_frame` and
/// plays `frames` frames, cut earlier where the asset ends (the model does not know the
/// asset's length here). A `reverse` region reads downwards from `source_offset`: region frame
/// `i` plays asset frame `source_offset - i`; frames at or past the asset's end are silent.
///
/// **Fades are measured within the original clip, not reset at overlap cut points.** A clip
/// that a later clip covers in part is flattened into several regions; each region carries the
/// whole clip's fade lengths plus where it sits in the clip (`clip_pos`, `clip_frames`), so the
/// fade-in plays only over the clip's first `fade_in` frames and the fade-out only over its
/// last `fade_out` frames. A cut inside a clip makes no fade of its own (the cut is a hard
/// edge; the covering clip supplies its own fade-in, or a crossfade).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioRegion {
    /// Asset id.
    pub asset: String,
    /// Song frame where the region starts (`Song::frame_at` of its tick).
    pub song_start_frame: u64,
    /// Asset frame read at the first region frame (the highest one, with `reverse`).
    pub source_offset: u64,
    /// Region length in frames (at least 1).
    pub frames: u64,
    /// Linear gain from the clip's `gain_db`.
    pub gain: f32,
    /// Fade-in length in frames of the original clip (at most `clip_frames`).
    pub fade_in: u64,
    /// Fade-out length in frames of the original clip (at most `clip_frames`).
    pub fade_out: u64,
    /// Shape of the fade-in.
    pub fade_curve: FadeCurve,
    /// Shape of the fade-out (the clip's `out_curve`).
    pub fade_out_curve: FadeCurve,
    /// Frames from the original clip's start to the region's start (0 for an uncut clip).
    pub clip_pos: u64,
    /// Length in frames of the original clip (`frame_at(end) - frame_at(start)`).
    pub clip_frames: u64,
    /// Plays the asset backwards.
    pub reverse: bool,
    /// The clip's gain envelope as `(frame from the clip start, linear gain)` pairs.
    pub envelope: Vec<(u64, f32)>,
    /// Frames of the crossfade-in at the region's start (0 for none): the region is the first
    /// of a clip that crossfades with the clip before it.
    pub x_in: u64,
    /// Frames of the crossfade-out: the region is the tail of an earlier clip that a later
    /// clip crossfades over, and `x_out == frames`. 0 for none.
    pub x_out: u64,
    /// Shape of the crossfade (the later clip's `xfade`).
    pub x_curve: FadeCurve,
    /// For a warped clip: the render that replaces the asset. The player then reads that
    /// buffer (the clip's whole span, so frame `clip_pos + i` for region frame `i`) instead of
    /// the asset; `asset` and `source_offset` are what the clip plays without it (the same
    /// frames in real time) while the buffer is not ready.
    pub warp: Option<Arc<WarpJob>>,
}

impl AudioRegion {
    /// The fade gain (in `0.0..=1.0`, without the clip gain) at region frame `i`.
    ///
    /// With `n = clip_pos + i` the frame within the original clip: the fade-in gives
    /// `curve(n / fade_in)` for `n < fade_in`, the fade-out gives
    /// `curve((clip_frames - n) / fade_out)` for `n >= clip_frames - fade_out`, and both
    /// multiply (they overlap only when `fade_in + fade_out > clip_frames`); each fade has its
    /// own `curve`. A curve is [`FadeCurve::eval`]. This is the reference definition; the engine evaluates the same
    /// curves with platform-independent arithmetic.
    pub fn fade_gain(&self, i: u64) -> f32 {
        fade_gain_of(
            self.clip_pos + i,
            self.clip_frames,
            (self.fade_in, self.fade_out),
            (self.fade_curve, self.fade_out_curve),
        )
    }

    /// The crossfade gain at region frame `i`: `curve(i / x_in)` while `i < x_in`,
    /// `curve((x_out - i) / x_out)` while `i < x_out`, else 1.
    pub fn xfade_gain(&self, i: u64) -> f32 {
        let mut g = 1.0f64;
        if i < self.x_in {
            g *= self.x_curve.eval(i as f64 / self.x_in as f64);
        }
        if i < self.x_out {
            g *= self
                .x_curve
                .eval((self.x_out - i) as f64 / self.x_out as f64);
        }
        g as f32
    }

    /// The whole gain at region frame `i`: clip gain times fade, times the envelope, times the
    /// crossfade (the last two only when the region has them).
    pub fn total_gain(&self, i: u64) -> f32 {
        let mut g = self.gain * self.fade_gain(i);
        if let Some(e) = super::envelope_gain(&self.envelope, self.clip_pos + i) {
            g *= e;
        }
        if self.x_in > 0 || self.x_out > 0 {
            g *= self.xfade_gain(i);
        }
        g
    }
}

/// The fade gain (in `0.0..=1.0`, without the clip gain) at frame `n` of a clip of `clip_frames`
/// frames with `fades` `(in, out)` in frames and their `curves` `(in, out)`: the rule of
/// [`AudioRegion::fade_gain`].
pub(crate) fn fade_gain_of(
    n: u64,
    clip_frames: u64,
    (fade_in, fade_out): (u64, u64),
    (curve_in, curve_out): (FadeCurve, FadeCurve),
) -> f32 {
    let mut g = 1.0f64;
    if n < fade_in {
        g *= curve_in.eval(n as f64 / fade_in as f64);
    }
    if n + fade_out >= clip_frames && fade_out > 0 {
        g *= curve_out.eval(clip_frames.saturating_sub(n) as f64 / fade_out as f64);
    }
    g as f32
}

/// A crossfade between two audio clips of a lane, in ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crossfade {
    /// The clip that fades in (the later one).
    pub later: ClipId,
    /// The clip that fades out (the earlier one).
    pub earlier: ClipId,
    /// First tick of the overlap (the later clip's start).
    pub start: i64,
    /// End tick of the overlap.
    pub end: i64,
    /// The later clip's crossfade shape.
    pub curve: FadeCurve,
}

/// The crossfades of an audio lane: the rule of [`flatten_audio`] on ticks. A clip with
/// `xfade: Some(curve)` whose first audible span begins at its own start, right after an
/// audible span of an earlier audio clip that continues past that start and ends inside the
/// later clip, crossfades over `[start, min(earlier end, end of the later clip's span))`.
pub fn crossfades(lane: &Lane) -> Vec<Crossfade> {
    let by_id: BTreeMap<ClipId, &Clip> = lane.clips.iter().map(|c| (c.id, c)).collect();
    let spans = audible_spans(lane);
    let mut out = Vec::new();
    for (k, &(id, a, b)) in spans.iter().enumerate() {
        let clip = by_id[&id];
        let ClipContent::Audio(audio) = &clip.content else {
            continue;
        };
        let (Some(curve), true, Some(&(pid, _, pend))) = (
            audio.xfade,
            a == clip.start,
            k.checked_sub(1).and_then(|p| spans.get(p)),
        ) else {
            continue;
        };
        let Some(prev) = by_id.get(&pid) else {
            continue;
        };
        // A looped clip crossfades only inside its first repetition, and never as the clip
        // that fades out (its tail would span several repetitions).
        if pend == a
            && prev.content.is_audio()
            && prev.loop_length.is_none()
            && prev.end() > a
            && prev.end() <= clip.end()
            && prev.end().min(b) > a
            && clip
                .loop_length
                .is_none_or(|n| prev.end().min(b) <= clip.start + n)
        {
            out.push(Crossfade {
                later: id,
                earlier: pid,
                start: a,
                end: prev.end().min(b),
                curve,
            });
        }
    }
    out
}

/// The audio regions an audio track plays, sorted by start frame (rules in the module docs).
///
/// - Only tracks that play: a track that [`effective_tracks`] leaves out (muted, or another
///   track is soloed) gives no regions, and neither does a track without an audio lane.
/// - The audible spans are the note lane's rules: muted clips neither play nor hide
///   others, a later clip (by `(start, id)`) hides the earlier ones where they overlap.
/// - Ticks become frames with the song's tempo map and `sample_rate` ([`Song::frame_at`]):
///   a span `[a, b)` is `[frame_at(a), frame_at(b))`; spans that round to no frame are
///   dropped. Neighbouring spans share their boundary frame, so no frame is lost or doubled.
/// - Audio does not stretch unless the clip is warped: the source offset advances one asset
///   frame per song frame from the clip start, so a region that starts `d` frames into its clip
///   reads from `source_offset + d`. A reversed clip of `n` frames plays the asset frames
///   `source_offset .. source_offset + n` backwards, so its region that starts `d` frames in
///   starts at `source_offset + n - 1 - d` and counts down. A warped clip (see [`crate::warp`])
///   carries a [`WarpJob`] on each region: the player reads the rendered buffer at frame
///   `clip_pos + i`, and the fields above are the real-time reading it falls back to.
/// - `gain` is `db_to_gain(gain_db)`; fades and the envelope are the original clip's (see
///   [`AudioRegion`]).
/// - **Crossfades.** A clip `B` with `xfade: Some(curve)` whose first audible span begins at
///   its own start, and which starts inside an earlier audible clip `P` that ends inside
///   `B` (`P.end <= B.end`), crossfades with it: over the overlap `[B.start, P.end)`, shortened
///   to where `B` stops being audible if a later clip covers `B` first, `B` fades in with
///   `curve` and `P` fades out with the mirrored curve, and both play (an extra region, the tail
///   of `P`, covers the overlap). With the equal-power curve the two gains square-sum to 1. A
///   clip that lies wholly inside an earlier one hides it with hard edges, as does a clip with
///   `xfade: None`. `P`'s and `B`'s own fades and gains apply on top of the crossfade.
///
/// - **Loops.** A looped audio clip (`loop_length: Some(n)`) plays as one clip per repetition:
///   repetition `k` covers `[start + k * n, min(start + (k + 1) * n, end))` and plays the
///   source from `source_offset` again, with its own fades, gain envelope and warp (all
///   measured from the repetition's start, as if it were a clip of its own), so a loop turned
///   into separate clips plays exactly the same. The loop is computed in ticks before the
///   frame conversion, so each repetition is the frames between its two boundary ticks. A
///   repetition is cut by a later clip like any span: it gives several regions. A looped clip
///   crossfades with the clip before it only when the whole overlap lies inside its first
///   repetition, and a looped clip never fades out under a later clip's crossfade (hard cut).
///
/// The regions of every played lane of the track, lane after lane (see
/// [`flatten_audio_lane`] for one lane, whose regions the engine mixes by themselves: the rules
/// above hold inside a lane, regions of different lanes overlap freely).
pub fn flatten_audio(
    track: &Track,
    song: &Song,
    sample_rate: u32,
    ara: &AraDoc,
) -> Vec<AudioRegion> {
    track
        .lanes
        .iter()
        .enumerate()
        .filter(|(i, _)| track.plays_audio_lane(*i))
        .flat_map(|(i, _)| flatten_audio_lane(track, i, song, sample_rate, ara))
        .collect()
}

/// [`flatten_audio`] for lane `lane` of `track` alone, played or not (empty when it is not an
/// audio lane, or the track is silenced by another's solo).
pub fn flatten_audio_lane(
    track: &Track,
    lane: usize,
    song: &Song,
    sample_rate: u32,
    ara: &AraDoc,
) -> Vec<AudioRegion> {
    if !effective_tracks(song)
        .iter()
        .any(|t| t.device == track.device)
    {
        return Vec::new();
    }
    let Some(lane) = track.lanes.get(lane).filter(|l| l.kind.is_audio()) else {
        return Vec::new();
    };
    let by_id: BTreeMap<ClipId, &Clip> = lane.clips.iter().map(|c| (c.id, c)).collect();
    let table = song.tempo_table();
    let map = table.map();
    let sr = f64::from(sample_rate);
    let spans = audible_spans(lane);
    let mut out = Vec::new();
    // The region of `clip` over the song frames `[start, end)`, `start` at or after the start of
    // `pass`, the ticks `(start, end)` of the clip or of the repetition the region lies in.
    let region = |clip: &Clip, audio: &AudioClipContent, pass: (i64, i64), start: u64, end: u64| {
        // What the clip plays: its own asset, or the saved render of its ARA edit.
        let played = ara
            .playing_source(song, sample_rate, clip, audio)
            .played(audio);
        let clip_start = map.song_frame(pass.0, sr);
        let clip_frames = map.song_frame(pass.1, sr) - clip_start;
        let clip_pos = start - clip_start;
        let source_offset = if audio.reverse {
            played.source_offset + clip_frames.saturating_sub(1 + clip_pos)
        } else {
            played.source_offset + clip_pos
        };
        AudioRegion {
            asset: played.asset.clone(),
            song_start_frame: start,
            source_offset,
            frames: end - start,
            gain: atomik_core::db_to_gain(audio.gain_db),
            fade_in: audio.fade_in.min(clip_frames),
            fade_out: audio.fade_out.min(clip_frames),
            fade_curve: audio.fade_curve,
            fade_out_curve: audio.out_curve(),
            clip_pos,
            clip_frames,
            reverse: audio.reverse,
            envelope: audio.envelope_linear(),
            x_in: 0,
            x_out: 0,
            x_curve: FadeCurve::EqualPower,
            warp: warp_job(song, sample_rate, pass.0, pass.1 - pass.0, &played).map(Arc::new),
        }
    };
    let zones = crossfades(lane);
    for &(id, a, b) in &spans {
        let clip = by_id[&id];
        let ClipContent::Audio(audio) = &clip.content else {
            continue;
        };
        for (s, e, pass) in audio_passes(clip, a, b) {
            let (start, end) = (map.song_frame(s, sr), map.song_frame(e, sr));
            if end <= start {
                continue;
            }
            let mut here = region(clip, audio, pass, start, end);
            if let Some(x) = zones.iter().find(|x| x.later == id && x.start == s) {
                let prev = by_id[&x.earlier];
                if let ClipContent::Audio(prev_audio) = &prev.content {
                    let zone_end = map.song_frame(x.end, sr);
                    if zone_end > start {
                        let z = zone_end - start;
                        let mut tail =
                            region(prev, prev_audio, (prev.start, prev.end()), start, zone_end);
                        tail.x_out = z;
                        tail.x_curve = x.curve;
                        here.x_in = z;
                        here.x_curve = x.curve;
                        out.push(tail);
                    }
                }
            }
            out.push(here);
        }
    }
    out
}

/// The repetitions of audio clip `c` over its audible span `[a, b)`: `(song start, song end,
/// (repetition start, repetition end))` per piece, the repetition's ticks being the clip's own
/// start and end when the clip does not loop (one piece).
fn audio_passes(c: &Clip, a: i64, b: i64) -> Vec<(i64, i64, (i64, i64))> {
    let Some(n) = c.loop_length else {
        return vec![(a, b, (c.start, c.end()))];
    };
    let mut out = Vec::new();
    let mut s = a;
    while s < b {
        let pass_start = c.start + (s - c.start).div_euclid(n) * n;
        let pass_end = (pass_start + n).min(c.end());
        out.push((s, pass_end.min(b), (pass_start, pass_end)));
        s = pass_end;
    }
    out
}
