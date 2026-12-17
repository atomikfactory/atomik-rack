//! `project.xml` to a [`Song`]: the structure (tracks and their instrument), the transport and
//! the arrangement flattened to note and audio clips in ticks.
//!
//! The arrangement is a tree of timelines. Each clip puts its content on the timeline it sits in,
//! shifted by `playStart` and repeated by its loop, and its content may hold clips again (Bitwig's
//! audio clips do). The walker carries a [`Frame`], the map from a timeline's own time (beats or
//! seconds) to song ticks, and a window in ticks outside which nothing sounds (the clip's own
//! extent, cut again by the clips around it).

use super::xml::{El, Xml};
use super::{AudioRef, Files, Limits, Parsed, Report};
use crate::reason::{
    AudioClip, Device, Note, NoteClip, Point, Recording, Song, TempoChange, Track, seconds_at,
};
use crate::{Error, PPQ, Result};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Largest tick the reader produces (about a billion beats): times past it are clamped.
const MAX_TICK: i64 = 1 << 44;
/// The window of a clip that nothing cuts.
const OPEN: (i64, i64) = (0, MAX_TICK);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Beats,
    Seconds,
}

fn unit_of(s: &str) -> Option<Unit> {
    match s.trim() {
        "beats" => Some(Unit::Beats),
        "seconds" => Some(Unit::Seconds),
        _ => None,
    }
}

fn unit_attr(el: El<'_>, name: &str) -> Option<Unit> {
    el.attr(name).and_then(unit_of)
}

fn to_i64(x: f64) -> i64 {
    if x.is_finite() {
        x.round().clamp(-(MAX_TICK as f64), MAX_TICK as f64) as i64
    } else {
        0
    }
}

/// Seconds from tick 0 to `tick` (ticks before 0 count as 0).
fn secs(map: &[TempoChange], tick: i64) -> f64 {
    seconds_at(map, tick.max(0))
}

/// The tick at `s` seconds under `map` (before 0, at the first tempo).
fn secs_to_ticks(map: &[TempoChange], s: f64) -> i64 {
    if s.is_nan() || s <= 0.0 {
        let bpm = map.first().map_or(120.0, |c| c.bpm);
        return to_i64(s * bpm / 60.0 * PPQ as f64);
    }
    let mut hi = PPQ;
    while secs(map, hi) < s && hi < MAX_TICK {
        hi *= 2;
    }
    let mut lo = 0i64;
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if secs(map, mid) < s {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if s - secs(map, lo) <= secs(map, hi) - s {
        lo
    } else {
        hi
    }
}

/// The tempo at `tick` (a ramp counts as its starting tempo).
fn bpm_at(map: &[TempoChange], tick: i64) -> f64 {
    map.iter()
        .rev()
        .find(|c| c.tick <= tick)
        .or(map.first())
        .map_or(120.0, |c| c.bpm)
}

/// Ticks that `d` units last, starting at tick `base`.
fn span_ticks(map: &[TempoChange], unit: Unit, d: f64, base: i64) -> i64 {
    match unit {
        Unit::Beats => to_i64(d * PPQ as f64),
        Unit::Seconds => {
            (secs_to_ticks(map, secs(map, base) + d) - base).clamp(-MAX_TICK, MAX_TICK)
        }
    }
}

/// Units from tick `base` to `tick`.
fn span_local(map: &[TempoChange], unit: Unit, base: i64, tick: i64) -> f64 {
    match unit {
        Unit::Beats => (tick - base) as f64 / PPQ as f64,
        Unit::Seconds => secs(map, tick) - secs(map, base),
    }
}

/// A timeline's own time against the song: its time `t0` is at tick `base`.
#[derive(Debug, Clone, Copy)]
struct Frame {
    unit: Unit,
    t0: f64,
    base: i64,
}

impl Frame {
    fn tick_of(&self, map: &[TempoChange], t: f64) -> i64 {
        (self.base + span_ticks(map, self.unit, t - self.t0, self.base)).clamp(-MAX_TICK, MAX_TICK)
    }

    fn local_of(&self, map: &[TempoChange], tick: i64) -> f64 {
        self.t0 + span_local(map, self.unit, self.base, tick)
    }
}

/// A note in song ticks, before it is made relative to its clip.
struct AbsNote {
    tick: i64,
    length: i64,
    key: u8,
    velocity: u8,
}

/// What a top-level clip collects while its content is walked.
#[derive(Default)]
struct Acc {
    /// The clip's extent in ticks, set by the clip itself.
    window: Option<(i64, i64)>,
    /// A `Notes` timeline was met (the clip is a note clip even when it holds no notes).
    has_notes: bool,
    notes: Vec<AbsNote>,
}

/// An instrument device of a track.
struct Instrument {
    type_name: String,
    preset: Option<Vec<u8>>,
}

/// A track of the structure.
struct TrackInfo {
    name: String,
    master: bool,
    instrument: Option<Instrument>,
}

/// The clips of one track as they are found.
#[derive(Default)]
struct Built {
    note_clips: Vec<NoteClip>,
    audio_clips: Vec<AudioClip>,
    recordings: Vec<Recording>,
    automation: usize,
}

struct Walker<'a> {
    xml: &'a Xml,
    files: &'a mut dyn Files,
    limits: Limits,
    tempo: Rc<Vec<TempoChange>>,
    report: Report,
    tracks: Vec<TrackInfo>,
    track_ix: BTreeMap<&'a str, usize>,
    built: BTreeMap<usize, Built>,
    song: Song,
    audio: Vec<AudioRef>,
    blob_of: BTreeMap<(String, bool), Option<usize>>,
    clips_seen: usize,
    notes_total: usize,
    ids: Option<BTreeMap<&'a str, El<'a>>>,
}

/// Reads `xml` into a song, with `files` for what is around it.
pub(crate) fn parse(xml: &[u8], files: &mut dyn Files, limits: &Limits) -> Result<Parsed> {
    let doc = Xml::parse(xml, limits.elements, limits.depth)?;
    let root = doc.root();
    if root.name() != "Project" {
        return Err(Error::Unsupported(
            "project.xml is not a DAWproject (no Project element)".into(),
        ));
    }
    let application = root
        .child("Application")
        .map(|a| {
            format!(
                "{} {}",
                a.attr("name").unwrap_or_default(),
                a.attr("version").unwrap_or_default()
            )
            .trim()
            .to_owned()
        })
        .unwrap_or_default();
    let mut w = Walker {
        xml: &doc,
        files,
        limits: *limits,
        tempo: Rc::new(Vec::new()),
        report: Report::default(),
        tracks: Vec::new(),
        track_ix: BTreeMap::new(),
        built: BTreeMap::new(),
        song: Song {
            version: application.clone(),
            tempo_bpm: 120.0,
            signature: (4, 4),
            ..Song::default()
        },
        audio: Vec::new(),
        blob_of: BTreeMap::new(),
        clips_seen: 0,
        notes_total: 0,
        ids: None,
    };
    w.transport(root);
    if let Some(s) = root.child("Structure") {
        w.structure(s, 0);
    }
    if let Some(a) = root.child("Arrangement") {
        w.automation(a);
        w.song.tempo_bpm = w.song.tempo_bpm.clamp(1.0, 999.0);
        w.tempo = Rc::new(w.song.tempo_map(1.0, 999.0));
        if let Some(lanes) = a.child("Lanes") {
            let frame = Frame {
                unit: Unit::Beats,
                t0: 0.0,
                base: 0,
            };
            w.lanes(lanes, frame, None, 0);
        }
        if let Some(m) = a.child("Markers") {
            w.report.markers += m.children().count();
        }
    }
    if let Some(s) = root.child("Scenes") {
        w.report.scenes += s.children().count();
    }
    w.finish(application)
}

impl<'a> Walker<'a> {
    // ---- transport and automation ------------------------------------------------------

    fn transport(&mut self, root: El<'a>) {
        let Some(t) = root.child("Transport") else {
            return;
        };
        if let Some(bpm) = t.child("Tempo").and_then(|e| e.num("value")) {
            self.song.tempo_bpm = bpm;
        }
        if let Some(ts) = t.child("TimeSignature")
            && let (Some(n), Some(d)) = (ts.num("numerator"), ts.num("denominator"))
        {
            match meter(n, d) {
                Some(m) => self.song.signature = m,
                None => {
                    self.report
                        .odd
                        .insert(format!("the time signature {n}/{d}"));
                }
            }
        }
    }

    /// Tempo and time signature automation of the arrangement.
    fn automation(&mut self, arrangement: El<'a>) {
        if let Some(p) = arrangement.child("TempoAutomation") {
            let unit = unit_attr(p, "timeUnit").unwrap_or(Unit::Beats);
            if unit == Unit::Seconds {
                self.report
                    .odd
                    .insert("tempo automation in seconds (the first tempo is used)".into());
            } else {
                let mut clip = 0usize;
                let mut points = Vec::new();
                let mut last_hold = true;
                for (i, pt) in p.all("RealPoint").enumerate() {
                    let (Some(t), Some(v)) = (pt.num("time"), pt.num("value")) else {
                        continue;
                    };
                    if i > 0 && last_hold {
                        clip += 1;
                    }
                    last_hold = pt.attr("interpolation") == Some("hold");
                    points.push(Point {
                        tick: to_i64(t * PPQ as f64),
                        value: (v * 1000.0).round().clamp(1000.0, 999_000.0) as i32,
                        clip,
                    });
                    if points.len() >= 1 << 16 {
                        self.report.over_limit.insert("tempo changes");
                        break;
                    }
                }
                self.song.tempo = points;
            }
        }
        if let Some(p) = arrangement.child("TimeSignatureAutomation") {
            if unit_attr(p, "timeUnit") == Some(Unit::Seconds) {
                self.report
                    .odd
                    .insert("time signature automation in seconds".into());
            } else {
                let mut points = Vec::new();
                for pt in p.all("TimeSignaturePoint") {
                    let (Some(t), Some(n), Some(d)) =
                        (pt.num("time"), pt.num("numerator"), pt.num("denominator"))
                    else {
                        continue;
                    };
                    match meter(n, d) {
                        Some((n, d)) => points.push(Point {
                            tick: to_i64(t * PPQ as f64),
                            value: i32::from(d) << 8 | i32::from(n),
                            clip: 0,
                        }),
                        None => {
                            self.report
                                .odd
                                .insert(format!("the time signature {n}/{d}"));
                        }
                    }
                    if points.len() >= 1 << 16 {
                        self.report.over_limit.insert("time signature changes");
                        break;
                    }
                }
                self.song.meter = points;
            }
        }
    }

    // ---- structure ---------------------------------------------------------------------

    fn structure(&mut self, el: El<'a>, depth: usize) {
        for t in el.all("Track") {
            let index = self.tracks.len();
            if index >= self.limits.tracks.saturating_mul(2) {
                self.report.over_limit.insert("tracks");
                return;
            }
            let channel = t.child("Channel");
            let master = channel.and_then(|c| c.attr("role")) == Some("master");
            let name = t
                .attr("name")
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map_or_else(|| super::unnamed(index), str::to_owned);
            let instrument = channel.and_then(|c| self.devices(c));
            self.tracks.push(TrackInfo {
                name,
                master,
                instrument,
            });
            if let Some(id) = t.attr("id") {
                self.track_ix.entry(id).or_insert(index);
            }
            // A channel id names the track too (a `Lanes` may point at either).
            if let Some(id) = channel.and_then(|c| c.attr("id")) {
                self.track_ix.entry(id).or_insert(index);
            }
            if depth < self.limits.depth {
                self.structure(t, depth + 1);
            }
        }
    }

    /// The first instrument device of a channel; the other devices are counted for the report.
    fn devices(&mut self, channel: El<'a>) -> Option<Instrument> {
        let mut found: Option<Instrument> = None;
        for d in channel.child("Devices")?.children() {
            let kind = d.name();
            let name = d
                .attr("deviceName")
                .or_else(|| d.attr("name"))
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("device")
                .to_owned();
            let role = d.attr("deviceRole").unwrap_or("instrument");
            if role != "instrument" || found.is_some() {
                self.report.effects.insert(name);
                continue;
            }
            let id = d.attr("deviceID").unwrap_or_default();
            let state = d.child("State").and_then(|s| {
                let path = s.attr("path")?;
                self.files.state(path, s.flag("external").unwrap_or(false))
            });
            let has_state = d.child("State").is_some();
            let (type_name, preset) = match kind {
                "Vst3Plugin" => {
                    let class = class_id(id).unwrap_or_else(|| id.replace('.', "_"));
                    let preset = state.filter(|b| b.starts_with(b"VST3"));
                    if has_state && preset.is_none() {
                        self.report.state_lost.insert(name.clone());
                    }
                    (format!("vst3.{class}.{name}"), preset)
                }
                "ClapPlugin" | "Vst2Plugin" | "AuPlugin" => {
                    if has_state {
                        self.report.state_lost.insert(name.clone());
                    }
                    let prefix = match kind {
                        "ClapPlugin" => "clap",
                        "Vst2Plugin" => "vst",
                        _ => "au",
                    };
                    (format!("{prefix}.{}.{name}", id.replace('.', "_")), None)
                }
                _ => {
                    self.report.builtin.insert(name.clone());
                    (name, None)
                }
            };
            found = Some(Instrument { type_name, preset });
        }
        found
    }

    /// The structure index of the track `id` names (a track the structure lacks is made).
    fn track_for(&mut self, id: &'a str) -> usize {
        if let Some(&i) = self.track_ix.get(id) {
            return i;
        }
        let i = self.tracks.len();
        self.tracks.push(TrackInfo {
            name: super::unnamed(i),
            master: false,
            instrument: None,
        });
        self.track_ix.insert(id, i);
        i
    }

    // ---- the arrangement ---------------------------------------------------------------

    fn lanes(&mut self, el: El<'a>, frame: Frame, track: Option<usize>, depth: usize) {
        if depth > self.limits.depth {
            return;
        }
        let unit = unit_attr(el, "timeUnit").unwrap_or(frame.unit);
        let frame = if unit == frame.unit {
            frame
        } else {
            Frame {
                unit,
                t0: 0.0,
                base: 0,
            }
        };
        let track = el.attr("track").map(|id| self.track_for(id)).or(track);
        for ch in el.children() {
            match ch.name() {
                "Lanes" => self.lanes(ch, frame, track, depth + 1),
                "Clips" => {
                    if let Some(t) = track {
                        self.top_clips(ch, frame, t);
                    }
                }
                "Notes" | "Audio" | "Warps" => {
                    if let Some(t) = track {
                        // Content with no clip around it: one clip from the start.
                        let mut acc = Acc::default();
                        let mut end = 0i64;
                        self.content_of(ch, frame, OPEN, t, &mut acc, &mut end);
                        acc.window = Some((0, end.max(1)));
                        self.emit(acc, t);
                    }
                }
                "Points" => match track {
                    Some(t) => self.built.entry(t).or_default().automation += 1,
                    None => self.report.automation_lanes += 1,
                },
                "Markers" | "markers" => self.report.markers += ch.children().count(),
                "ClipSlot" => self.report.launcher_slots += 1,
                _ => {}
            }
        }
    }

    fn top_clips(&mut self, clips: El<'a>, frame: Frame, track: usize) {
        let unit = unit_attr(clips, "timeUnit").unwrap_or(frame.unit);
        let frame = Frame { unit, ..frame };
        for clip in clips.all("Clip") {
            let mut acc = Acc::default();
            self.clip(clip, frame, OPEN, track, &mut acc);
            self.emit(acc, track);
        }
    }

    /// Makes the note clip a top-level clip collected (audio clips were added as they came).
    fn emit(&mut self, acc: Acc, track: usize) {
        let (Some((ws, we)), true) = (acc.window, acc.has_notes) else {
            return;
        };
        let mut notes: Vec<Note> = acc
            .notes
            .iter()
            .map(|n| Note {
                tick: n.tick - ws,
                length: n.length.max(1),
                key: n.key,
                velocity: n.velocity,
            })
            .collect();
        notes.sort_by_key(|n| (n.tick, n.key));
        self.built
            .entry(track)
            .or_default()
            .note_clips
            .push(NoteClip {
                start: ws,
                length: (we - ws).max(1),
                notes,
            });
    }

    /// One clip on the timeline `tl`, cut to `win`, with its content placed through its play
    /// start and its loop.
    fn clip(&mut self, clip: El<'a>, tl: Frame, win: (i64, i64), track: usize, acc: &mut Acc) {
        if self.clips_seen >= self.limits.clips {
            self.report.over_limit.insert("clips");
            return;
        }
        self.clips_seen += 1;
        if clip.flag("enable") == Some(false) {
            self.report.disabled_clips += 1;
            return;
        }
        let Some(time) = clip.num("time") else {
            return;
        };
        let Some(duration) = clip.num("duration").filter(|d| *d > 0.0) else {
            self.report.clips_without_length += 1;
            return;
        };
        let map = Rc::clone(&self.tempo);
        let content = self.content_element(clip);
        let cu = unit_attr(clip, "contentTimeUnit")
            .or_else(|| content.and_then(|c| unit_attr(c, "timeUnit")))
            .unwrap_or(tl.unit);
        let cstart = tl.tick_of(&map, time);
        let cend = tl.tick_of(&map, time + duration);
        let (ws, we) = (cstart.max(win.0), cend.min(win.1));
        if we <= ws {
            return;
        }
        acc.window.get_or_insert((ws, we));
        if clip.num("fadeInTime").is_some_and(|f| f > 0.0)
            || clip.num("fadeOutTime").is_some_and(|f| f > 0.0)
        {
            self.report.fades += 1;
        }
        let Some(content) = content else {
            return;
        };
        let play_start = clip.num("playStart").unwrap_or(0.0);
        let dur_c = if cu == tl.unit {
            duration
        } else {
            span_local(&map, cu, cstart, cend)
        };
        let looped = match (clip.num("loopStart"), clip.num("loopEnd")) {
            (Some(a), Some(b)) if b > a + 1e-9 => Some((a, b)),
            _ => None,
        };
        let mut first_end = looped.map_or(play_start + dur_c, |(_, le)| le);
        if let Some(stop) = clip.num("playStop").filter(|s| *s > play_start) {
            first_end = first_end.min(stop);
        }
        if first_end <= play_start {
            return;
        }
        let (mut pos, mut from, mut to, mut pass) = (cstart, play_start, first_end, 0usize);
        loop {
            let len = span_ticks(&map, cu, to - from, pos).max(1);
            let pass_end = pos.saturating_add(len);
            let frame = Frame {
                unit: cu,
                t0: from,
                base: pos,
            };
            let w = (ws.max(pos), we.min(pass_end));
            if w.1 > w.0 {
                let mut end = 0;
                self.content_of(content, frame, w, track, acc, &mut end);
            }
            let Some((ls, le)) = looped else {
                break;
            };
            if pass_end >= we {
                break;
            }
            pass += 1;
            if pass > self.limits.loop_repeats {
                self.report.over_limit.insert("loop repeats");
                break;
            }
            (pos, from, to) = (pass_end, ls, le);
        }
    }

    /// The timeline a clip plays: its first content element, or the one its `reference` names.
    fn content_element(&mut self, clip: El<'a>) -> Option<El<'a>> {
        const CONTENT: [&str; 4] = ["Notes", "Clips", "Audio", "Warps"];
        let own = clip.children().find(|c| CONTENT.contains(&c.name()));
        if own.is_some() {
            return own;
        }
        let id = clip.attr("reference")?;
        let ids = self.ids.get_or_insert_with(|| {
            let mut m = BTreeMap::new();
            for i in 0..self.xml.len() {
                let el = self.xml.element(i);
                if let Some(id) = el.attr("id") {
                    m.entry(id).or_insert(el);
                }
            }
            m
        });
        let target = *ids.get(id)?;
        if CONTENT.contains(&target.name()) {
            Some(target)
        } else {
            target.children().find(|c| CONTENT.contains(&c.name()))
        }
    }

    /// The content element `el` of a clip, on `frame` and cut to `w`.
    fn content_of(
        &mut self,
        el: El<'a>,
        frame: Frame,
        w: (i64, i64),
        track: usize,
        acc: &mut Acc,
        end: &mut i64,
    ) {
        match el.name() {
            "Notes" => self.notes(el, frame, w, acc, end),
            "Clips" => {
                let unit = unit_attr(el, "timeUnit").unwrap_or(frame.unit);
                let frame = Frame { unit, ..frame };
                for c in el.all("Clip") {
                    self.clip(c, frame, w, track, acc);
                }
            }
            "Audio" => self.audio_clip(el, None, frame, w, track, end),
            "Warps" => {
                if let Some(a) = el.child("Audio") {
                    self.audio_clip(a, Some(el), frame, w, track, end);
                }
            }
            _ => {}
        }
    }

    fn notes(&mut self, notes: El<'a>, f: Frame, w: (i64, i64), acc: &mut Acc, end: &mut i64) {
        acc.has_notes = true;
        let map = Rc::clone(&self.tempo);
        for n in notes.all("Note") {
            if acc.notes.len() >= self.limits.clip_notes || self.notes_total >= self.limits.notes {
                self.report.over_limit.insert("notes");
                break;
            }
            let (Some(t), Some(d), Some(k)) = (n.num("time"), n.num("duration"), n.num("key"))
            else {
                continue;
            };
            if !(0.0..=127.0).contains(&k) {
                continue;
            }
            let start = f.tick_of(&map, t);
            if start < w.0 || start >= w.1 {
                continue;
            }
            let stop = f.tick_of(&map, t + d.max(0.0)).min(w.1);
            *end = (*end).max(stop);
            let vel = n.num("vel").unwrap_or(0.78).clamp(0.0, 1.0);
            acc.notes.push(AbsNote {
                tick: start,
                length: (stop - start).max(1),
                key: k as u8,
                velocity: (vel * 127.0).round().clamp(1.0, 127.0) as u8,
            });
            self.notes_total += 1;
        }
    }

    /// An audio file played over `w`, optionally through warp points.
    fn audio_clip(
        &mut self,
        audio: El<'a>,
        warps: Option<El<'a>>,
        f: Frame,
        w: (i64, i64),
        track: usize,
        end: &mut i64,
    ) {
        let Some((blob, name)) = self.blob(audio) else {
            return;
        };
        let map = Rc::clone(&self.tempo);
        let local0 = f.local_of(&map, w.0);
        let local1 = f.local_of(&map, w.1);
        let to_secs = |t: f64, bpm: f64| match f.unit {
            Unit::Seconds => t,
            Unit::Beats => t * 60.0 / bpm,
        };
        let bpm = bpm_at(&map, f.base);
        let offset = match warps {
            None => to_secs(local0, bpm),
            Some(wp) => {
                let content_unit = unit_attr(wp, "contentTimeUnit").unwrap_or(Unit::Seconds);
                let mut pts: Vec<(f64, f64)> = wp
                    .all("Warp")
                    .take(1 << 16)
                    .filter_map(|p| Some((p.num("time")?, p.num("contentTime")?)))
                    .collect();
                pts.sort_by(|a, b| a.0.total_cmp(&b.0));
                let file_secs = |c: f64| match content_unit {
                    Unit::Seconds => c,
                    Unit::Beats => c * 60.0 / bpm,
                };
                match pts.as_slice() {
                    [] => to_secs(local0, bpm),
                    [(t, c)] => file_secs(*c) + to_secs(local0 - t, bpm),
                    _ => {
                        let (f0, f1) = (
                            file_secs(warp_at(&pts, local0)),
                            file_secs(warp_at(&pts, local1)),
                        );
                        let real = secs(&map, w.1) - secs(&map, w.0);
                        if real > 0.0 && ((f1 - f0) / real - 1.0).abs() > 0.01 {
                            self.report.stretched_audio += 1;
                        }
                        f0
                    }
                }
            }
        };
        let (mut start, mut off) = (w.0, offset);
        if off < 0.0 {
            // The file starts after the clip does.
            start = secs_to_ticks(&map, secs(&map, w.0) - off);
            off = 0.0;
        }
        if start >= w.1 {
            return;
        }
        *end = (*end).max(w.1);
        let acc = self.built.entry(track).or_default();
        let rec = match acc.recordings.iter().position(|r| r.blob == Some(blob)) {
            Some(i) => i,
            None => {
                acc.recordings.push(Recording {
                    name: name.clone(),
                    blob: Some(blob),
                });
                acc.recordings.len() - 1
            }
        };
        acc.audio_clips.push(AudioClip {
            start,
            length: w.1 - start,
            offset: 0,
            offset_micros: Some((off * 1e6).round().clamp(0.0, 9e15) as i64),
            recording: Some(rec),
            recording_name: name,
        });
    }

    /// The blob of the file `audio` names, made on first use; `None` when it cannot be found.
    fn blob(&mut self, audio: El<'a>) -> Option<(usize, String)> {
        let file = audio.child("File")?;
        let path = file.attr("path")?;
        let external = file.flag("external").unwrap_or(false);
        let name = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .rsplit_once('.')
            .map_or_else(|| path.to_owned(), |(stem, _)| stem.to_owned());
        let key = (path.to_owned(), external);
        if let Some(known) = self.blob_of.get(&key) {
            return known.map(|b| (b, name));
        }
        let Some(aref) = self.files.audio(path, external) else {
            self.report.missing_audio.insert(path.to_owned());
            self.blob_of.insert(key, None);
            return None;
        };
        let rate = audio.num("sampleRate").unwrap_or(0.0).clamp(0.0, 4e6) as u32;
        let channels = audio.num("channels").unwrap_or(2.0).clamp(1.0, 64.0) as u16;
        let frames =
            (audio.num("duration").unwrap_or(0.0).max(0.0) * f64::from(rate)).min(1e13) as u64;
        let index = self.song.blobs.len();
        self.song
            .blobs
            .push(super::blob(index, channels, rate, frames));
        self.audio.push(aref);
        self.blob_of.insert(key, Some(index));
        Some((index, name))
    }

    // ---- the result --------------------------------------------------------------------

    fn finish(mut self, application: String) -> Result<Parsed> {
        let mut next_id = 1u32;
        for (index, built) in std::mem::take(&mut self.built) {
            let Some(info) = self.tracks.get(index) else {
                continue;
            };
            if info.master {
                continue;
            }
            if self.song.tracks.len() >= self.limits.tracks {
                self.report.over_limit.insert("tracks");
                break;
            }
            let name = info.name.clone();
            let notes = !built.note_clips.is_empty();
            let audio = !built.audio_clips.is_empty();
            if notes {
                let (type_name, vst3_preset) = info.instrument.as_ref().map_or_else(
                    || ("Instrument".to_owned(), None),
                    |i| (i.type_name.clone(), i.preset.clone()),
                );
                self.song.devices.push(Device {
                    id: next_id,
                    parent: 0xFF,
                    name: name.clone(),
                    type_name,
                    vst3_preset,
                });
                self.song.tracks.push(Track {
                    device: next_id,
                    note_clips: built.note_clips,
                    automation_clips: built.automation,
                    ..Track::default()
                });
                next_id += 1;
            }
            if audio {
                self.song.devices.push(Device {
                    id: next_id,
                    parent: 0xFF,
                    name: name.clone(),
                    type_name: "Audio track".into(),
                    vst3_preset: None,
                });
                self.song.tracks.push(Track {
                    device: next_id,
                    audio_clips: built.audio_clips,
                    recordings: built.recordings,
                    automation_clips: if notes { 0 } else { built.automation },
                    ..Track::default()
                });
                next_id += 1;
            }
        }
        self.song.warnings = self.report.lines(&application);
        Ok(Parsed {
            song: self.song,
            audio: self.audio,
            application,
        })
    }
}

/// A time signature the model can hold: `numerator` 1 to 255 and a power of two up to 32.
fn meter(n: f64, d: f64) -> Option<(u8, u8)> {
    let (n, d) = (n as i64, d as i64);
    ((1..=255).contains(&n) && matches!(d, 1 | 2 | 4 | 8 | 16 | 32)).then_some((n as u8, d as u8))
}

/// A VST3 class id written as 32 hex digits, with or without braces and dashes.
fn class_id(id: &str) -> Option<String> {
    let hex: String = id
        .chars()
        .filter(|c| !matches!(c, '{' | '}' | '-' | ' '))
        .collect();
    (hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// The content time of the warp points `pts` (sorted by time, at least two) at time `t`:
/// linear between points, along the first or last segment outside them.
fn warp_at(pts: &[(f64, f64)], t: f64) -> f64 {
    let at = pts.partition_point(|p| p.0 <= t).clamp(1, pts.len() - 1);
    let ((t0, c0), (t1, c1)) = (pts[at - 1], pts[at]);
    if (t1 - t0).abs() < 1e-12 {
        return c0;
    }
    c0 + (c1 - c0) * (t - t0) / (t1 - t0)
}
