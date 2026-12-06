//! The song summary: what the model sees of a song, in a compact line format.
//!
//! Built from the document and the conversation's [`AliasMap`], so every thing the model can
//! name has its alias on the line that describes it. Notes are never in the summary (the
//! `get_notes` tool reads them); a thing's name, when it has one the user typed, appears only as
//! a quoted, escaped, capped `name="..."` field ([`super::text`]). Never in it: the song info's
//! author, e-mail or address, file paths, a plugin's state.
//!
//! ```text
//! SONG tempo=92 meter=4/4 key="A minor" end=bar 65 rate=48000 rev=18342
//! SECTIONS s1 name="intro" 1-8 | s2 name="verse" 9-24
//! CHORDS 1 Am | 3 F | 5 C | 7 G
//! TRACKS
//! t1 name="Drums" inst=d3 atomik.drum-machine lanes=1 clips: c11 1+8 notes=96, c12 9+16 notes=210
//! RETURNS r1=d22 atomik.space-reverb
//! BUSES d21 name="Drums" in=[t1] out=master
//! SIDECHAINS d8<-t1
//! MIXER t1 ch=d4 fader=-3 pan=0 out=bus d21 | t2 ch=d7 fader=-6 pan=0 sends:[r1 -12] | master chain=[d20 atomik.eq]
//! ```
//!
//! `ch=` is the alias of a track's mixer channel strip (what a bus lists, what `get_device`
//! reads); `out=` appears only when a strip does not play into the master; `SIDECHAINS` lists the
//! effects whose key input is fed from a strip (`pre` for the tap before the fader).
//!
//! A clip reads `c11 1+8`: it starts at bar 1 (`9.3` for bar 9 beat 3) and covers 8 bars.
//!
//! **Budget.** The summary is about [`TOKEN_BUDGET`] tokens (bytes / 4) at most for any song:
//! a song whose full text is longer collapses each track to one line; a song whose collapsed
//! text is still longer lists the first tracks and says how many it left out (`song_summary` with
//! `tracks` reads the others).
//!
//! **Anonymise.** With [`SummaryOptions::anonymise`] tracks, devices, clips, lanes, sections
//! and markers are named `Track 3`, `Synth 2`, `Clip 5`; a section or marker that is a song part
//! (`verse`, `drop`) keeps its role.

use super::text::{quote, quote_long, role_word};
use atomik_core::PPQ;
use atomik_device_sdk::{DeviceKind, Registry};
use atomik_model::assist_alias::AliasMap;
use atomik_model::console::{FX_SLOTS, OutputDest, output_dest};
use atomik_model::{
    Clip, ClipContent, ClipId, DeviceKey, LaneKind, RackDevice, RackDoc, Track, insert_chain,
};
use std::fmt::Write as _;

/// The tokens a summary stays under (a token is estimated as 4 bytes).
pub const TOKEN_BUDGET: usize = 3_000;
/// The clips listed on a track before the rest is counted (`+9 more clips`), unless the detail
/// is full.
const CLIPS_PER_TRACK: usize = 12;
/// The sections, markers and chords listed before the rest is counted.
const LIST_CAP: usize = 48;

/// Ticks per sixteenth note: the unit of the `get_notes` grid.
pub const SIXTEENTH: i64 = PPQ / 4;

/// The tokens of a text, estimated as bytes / 4 (rounded up).
pub fn estimate_tokens(text: &str) -> usize {
    text.len().div_ceil(4)
}

/// How much of the song the summary lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Detail {
    /// Every track, collapsed to one line when the song is too long for the budget.
    #[default]
    Compact,
    /// Every track with every clip, whatever the length.
    Full,
}

/// What a summary is built with.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SummaryOptions {
    /// Name tracks, devices, clips, lanes, sections and markers `Track 3`, `Synth 2`...
    pub anonymise: bool,
    /// How much to list.
    pub detail: Detail,
    /// Only these tracks (in full), the others counted.
    pub tracks: Option<Vec<DeviceKey>>,
}

impl SummaryOptions {
    /// A key for the cache: two options with the same key give the same text.
    fn key(&self) -> String {
        format!("{}|{:?}|{:?}", self.anonymise, self.detail, self.tracks)
    }
}

/// The summary of the last revision, kept until the song or the options change.
#[derive(Debug, Default)]
pub struct SummaryCache {
    entry: Option<(u64, String, String)>,
}

impl SummaryCache {
    /// The summary of `rack` at `revision`: the cached text when the revision and the options
    /// are the ones of the last call, else a fresh one (and it is kept).
    pub fn get(
        &mut self,
        rack: &RackDoc,
        registry: &Registry,
        aliases: &AliasMap,
        revision: u64,
        opts: &SummaryOptions,
    ) -> &str {
        if !self.is_fresh(revision, opts) {
            let text = build(rack, registry, aliases, revision, opts);
            self.entry = Some((revision, opts.key(), text));
        }
        self.entry.as_ref().map_or("", |(_, _, t)| t.as_str())
    }

    /// Forgets the kept summary.
    pub fn clear(&mut self) {
        self.entry = None;
    }

    /// Whether a call for these arguments would be answered from the cache.
    pub fn is_fresh(&self, revision: u64, opts: &SummaryOptions) -> bool {
        matches!(&self.entry, Some((r, k, _)) if *r == revision && *k == opts.key())
    }
}

/// What the user has selected and where they are, for the `selection` tool and the summary's
/// last line. Plain data, read from the views by the app core.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectionInfo {
    /// The pane that has the keyboard (`piano roll`), when the shell says.
    pub focused: Option<String>,
    /// Selected tracks.
    pub tracks: Vec<DeviceKey>,
    /// Selected clips.
    pub clips: Vec<ClipId>,
    /// Selected devices of the rack.
    pub devices: Vec<DeviceKey>,
    /// The id of the control under the pointer in Help Mode (what `control_help` takes).
    pub help_control: Option<String>,
}

/// How things are named for the model: the user's own names (quoted), or `Track 3`.
#[derive(Debug, Clone, Copy)]
pub struct Namer<'a> {
    /// The conversation's aliases.
    pub aliases: &'a AliasMap,
    /// Whether names are replaced.
    pub anonymise: bool,
}

/// The digits of an alias (`t12` -> `12`).
fn number(alias: &str) -> &str {
    alias.trim_start_matches(|c: char| c.is_ascii_alphabetic())
}

impl Namer<'_> {
    /// The track's name as a quoted field.
    pub fn track(&self, rack: &RackDoc, device: &DeviceKey) -> String {
        if self.anonymise {
            let n = self.aliases.track_alias(device).unwrap_or_default();
            return quote(&format!("Track {}", number(&n)));
        }
        quote(rack.device(device).map_or("", |d| d.name.as_str()))
    }

    /// The device's name as a quoted field.
    pub fn device(&self, rack: &RackDoc, registry: &Registry, device: &DeviceKey) -> String {
        let Some(d) = rack.device(device) else {
            return quote("");
        };
        if self.anonymise {
            let n = self.aliases.device_alias(device).unwrap_or_default();
            let word = match registry.descriptor(&d.type_id).map(|x| x.kind) {
                Some(DeviceKind::Instrument) => "Synth",
                Some(DeviceKind::Effect) => "Effect",
                _ => "Device",
            };
            return quote(&format!("{word} {}", number(&n)));
        }
        quote(&d.name)
    }

    /// A clip's name as a quoted field, when it has one.
    pub fn clip(&self, clip: &Clip) -> Option<String> {
        let name = clip.name.as_deref()?;
        Some(if self.anonymise {
            let n = self.aliases.clip_alias(clip.id).unwrap_or_default();
            quote(&format!("Clip {}", number(&n)))
        } else {
            quote(name)
        })
    }

    /// A lane's name as a quoted field (lane `index`, 0-based).
    pub fn lane(&self, index: usize, name: &str) -> String {
        if self.anonymise {
            quote(&format!("Lane {}", index + 1))
        } else {
            quote(name)
        }
    }

    /// A section's or marker's name: its own words, or, anonymised, just the role when it is one,
    /// else `Section 2`.
    pub fn part(&self, what: &str, alias: &str, name: &str) -> String {
        if !self.anonymise {
            return quote(name);
        }
        match role_word(name) {
            Some(role) => quote(role),
            None => quote(&format!("{what} {}", number(alias))),
        }
    }

    /// How a device is described by its type: the built-in type id, or `plugin("name")`.
    pub fn kind_of(&self, registry: &Registry, d: &RackDevice) -> String {
        if registry.is_plugin(&d.type_id) || d.plugin.is_some() {
            if self.anonymise {
                return "plugin".to_owned();
            }
            let name = registry
                .descriptor(&d.type_id)
                .map_or(d.name.as_str(), |x| x.name);
            return format!("plugin({})", quote_long(name));
        }
        d.type_id.clone()
    }
}

/// A number without a trailing `.0`, at most `places` decimals.
pub fn num(x: f64, places: usize) -> String {
    let s = format!("{x:.places$}");
    if s.contains('.') {
        let t = s.trim_end_matches('0').trim_end_matches('.');
        if t == "-0" {
            "0".to_owned()
        } else {
            t.to_owned()
        }
    } else {
        s
    }
}

/// The fader param (a position `0..1`, unity at 0.75, a cubic taper) as dB.
pub fn fader_db(pos: f32) -> Option<f64> {
    (pos > 0.0).then(|| 60.0 * (f64::from(pos) / 0.75).log10())
}

/// The value of a param of a device: what the document holds, else the default.
pub fn param_value(
    rack: &RackDoc,
    registry: &Registry,
    key: &DeviceKey,
    name: &str,
) -> Option<f32> {
    let d = rack.device(key)?;
    d.params.get(name).copied().or_else(|| {
        registry
            .descriptor(&d.type_id)?
            .params
            .iter()
            .find(|p| p.key == name)
            .map(|p| p.default)
    })
}

/// A position in the song as `bar` or `bar.beat` (the beat when it is not the first).
fn position(rack: &RackDoc, tick: i64) -> String {
    let table = rack.song.meter_table();
    let (bar, beat, rest) = table.map().bbt(tick);
    if beat == 1 && rest == 0 {
        bar.to_string()
    } else {
        format!("{bar}.{beat}")
    }
}

/// `a+n` for a clip placed at `start` for `length` ticks.
fn span(rack: &RackDoc, start: i64, length: i64) -> String {
    let table = rack.song.meter_table();
    let map = table.map();
    let first = map.bar_at(start);
    let last = map.bar_at((start + length - 1).max(start));
    format!("{}+{}", position(rack, start), last - first + 1)
}

fn clip_entry(
    rack: &RackDoc,
    namer: &Namer<'_>,
    clip: &Clip,
    tag: Option<&str>,
    lane: Option<&str>,
) -> String {
    let mut s = namer
        .aliases
        .clip_alias(clip.id)
        .unwrap_or_else(|| "c?".to_owned());
    if let Some(l) = lane {
        s.push('@');
        s.push_str(l);
    }
    if let Some(t) = tag {
        s.push(' ');
        s.push_str(t);
    }
    let _ = write!(s, " {}", span(rack, clip.start, clip.length));
    match &clip.content {
        ClipContent::Notes(n) => {
            let _ = write!(s, " notes={}", n.len());
        }
        ClipContent::Audio(_) => s.push_str(" audio"),
        ClipContent::Automation(_) => s.push_str(" auto"),
    }
    if let Some(name) = namer.clip(clip) {
        let _ = write!(s, " name={name}");
    }
    if clip.muted {
        s.push_str(" muted");
    }
    s
}

/// One track line (for a track with several lanes, each clip says its lane).
fn track_line(
    rack: &RackDoc,
    registry: &Registry,
    namer: &Namer<'_>,
    track: &Track,
    collapsed: bool,
    clip_cap: usize,
) -> String {
    let aliases = namer.aliases;
    let alias = aliases
        .track_alias(&track.device)
        .unwrap_or_else(|| "t?".to_owned());
    let mut s = format!("{alias} name={}", namer.track(rack, &track.device));
    if let Some(d) = rack.device(&track.device) {
        let dalias = aliases
            .device_alias(&d.key)
            .unwrap_or_else(|| "d?".to_owned());
        let _ = write!(s, " inst={dalias} {}", namer.kind_of(registry, d));
    }
    let fx: Vec<String> = rack
        .console
        .channel_of(&track.device)
        .map(|c| insert_chain(rack, registry, &c.channel))
        .unwrap_or_default()
        .iter()
        .filter_map(|k| {
            let d = rack.device(k)?;
            let a = aliases.device_alias(k)?;
            Some(format!("{a} {}", namer.kind_of(registry, d)))
        })
        .collect();
    if !fx.is_empty() {
        let _ = write!(s, " fx=[{}]", fx.join(", "));
    }
    if track.muted {
        s.push_str(" muted");
    }
    if track.solo {
        s.push_str(" solo");
    }
    if track.frozen.is_some() {
        s.push_str(" frozen");
    }
    let note_lanes: Vec<usize> = track
        .lanes
        .iter()
        .enumerate()
        .filter(|(_, l)| !matches!(l.kind, LaneKind::Automation(_)))
        .map(|(i, _)| i)
        .collect();
    let auto = track.lanes.len() - note_lanes.len();
    let _ = write!(s, " lanes={}", note_lanes.len());
    if auto > 0 {
        let _ = write!(s, " automation={auto}");
    }
    let multi = note_lanes.len() > 1;
    let mut entries: Vec<String> = Vec::new();
    let (mut clips, mut notes) = (0usize, 0usize);
    for &i in &note_lanes {
        let lane = &track.lanes[i];
        let tag = multi.then(|| format!("l{}", i + 1));
        for clip in &lane.clips {
            clips += 1;
            if let ClipContent::Notes(n) = &clip.content {
                notes += n.len();
            }
            if !collapsed {
                entries.push(clip_entry(rack, namer, clip, None, tag.as_deref()));
            }
        }
        for group in &lane.take_groups {
            for take in &group.takes {
                clips += 1;
                if !collapsed {
                    entries.push(clip_entry(rack, namer, take, Some("take"), tag.as_deref()));
                }
            }
        }
        if let Some(name) = &lane.name
            && !collapsed
            && multi
        {
            entries.push(format!(
                "lane {} name={}",
                AliasMap::lane_alias(&alias, i),
                namer.lane(i, name)
            ));
        }
    }
    if collapsed {
        let _ = write!(s, " clips={clips} notes={notes}");
    } else if !entries.is_empty() {
        s.push_str(" clips: ");
        let shown = entries.len().min(clip_cap);
        s.push_str(&entries[..shown].join(", "));
        if entries.len() > shown {
            let _ = write!(s, ", +{} more clips", entries.len() - shown);
        }
    }
    s
}

/// The mixer entry of one track: fader, pan, mute, solo, the sends that are on.
fn mixer_entry(rack: &RackDoc, registry: &Registry, aliases: &AliasMap, track: &Track) -> String {
    let mut s = aliases
        .track_alias(&track.device)
        .unwrap_or_else(|| "t?".to_owned());
    let Some(channel) = rack
        .console
        .channel_of(&track.device)
        .map(|c| c.channel.clone())
    else {
        s.push_str(" no channel");
        return s;
    };
    if let Some(ch) = aliases.device_alias(&channel) {
        let _ = write!(s, " ch={ch}");
    }
    let p = |name: &str| param_value(rack, registry, &channel, name);
    match p("fader").map(fader_db) {
        Some(Some(db)) => {
            let _ = write!(s, " fader={}", num(db, 1));
        }
        Some(None) => s.push_str(" fader=-inf"),
        None => {}
    }
    if let Some(pan) = p("pan") {
        let _ = write!(s, " pan={}", num(f64::from(pan), 2));
    }
    if p("mute").is_some_and(|v| v > 0.5) {
        s.push_str(" mute");
    }
    if p("solo").is_some_and(|v| v > 0.5) {
        s.push_str(" solo");
    }
    let sends: Vec<String> = (1..=FX_SLOTS)
        .filter(|k| p(&format!("send{k}.on")).is_some_and(|v| v > 0.5))
        .map(|k| {
            let level = p(&format!("send{k}.level")).unwrap_or(0.0);
            format!("r{k} {}", num(f64::from(level), 1))
        })
        .collect();
    if !sends.is_empty() {
        let _ = write!(s, " sends:[{}]", sends.join(", "));
    }
    // The master is where every strip plays unless it says otherwise.
    if let Some(out) = output_text(rack, aliases, &channel) {
        let _ = write!(s, " out={out}");
    }
    s
}

/// Where a strip plays when that is not the master: `bus d21`, `io 2` (an Audio I/O pair) or
/// `custom` (cabled by hand).
fn output_text(rack: &RackDoc, aliases: &AliasMap, strip: &DeviceKey) -> Option<String> {
    match output_dest(rack, strip) {
        OutputDest::Master => None,
        OutputDest::Bus(b) => Some(format!("bus {}", aliases.device_alias(&b)?)),
        OutputDest::AudioIo(n) => Some(format!("io {n}")),
        OutputDest::Direct(_) | OutputDest::Mixed => Some("custom".to_owned()),
        OutputDest::None => Some("none".to_owned()),
    }
}

/// The output buses: `d21 name="Drums" in=[t1, t2] out=master`. `in` lists the strips that play
/// into the bus (a track by its alias, a bus or an unsourced channel by its device alias).
fn buses_line(rack: &RackDoc, registry: &Registry, namer: &Namer<'_>) -> Option<String> {
    let console = &rack.console;
    let strip_name = |strip: &DeviceKey| -> Option<String> {
        let source = console
            .channel_index(strip)
            .and_then(|i| console.channels[i].source.as_ref());
        match source.and_then(|s| namer.aliases.track_alias(s)) {
            Some(t) => Some(t),
            None => namer.aliases.device_alias(strip),
        }
    };
    let rows: Vec<String> = console
        .buses
        .iter()
        .take(LIST_CAP)
        .filter_map(|b| {
            let alias = namer.aliases.device_alias(&b.bus)?;
            let feeders: Vec<String> = console
                .channels
                .iter()
                .map(|c| &c.channel)
                .chain(console.buses.iter().map(|x| &x.bus))
                .filter(|k| matches!(output_dest(rack, k), OutputDest::Bus(t) if t == b.bus))
                .filter_map(strip_name)
                .collect();
            let mut row = format!("{alias} name={}", namer.device(rack, registry, &b.bus));
            if !feeders.is_empty() {
                let _ = write!(row, " in=[{}]", feeders.join(", "));
            }
            let _ = write!(
                row,
                " out={}",
                output_text(rack, namer.aliases, &b.bus).unwrap_or_else(|| "master".to_owned())
            );
            Some(row)
        })
        .collect();
    (!rows.is_empty()).then(|| format!("BUSES {}", rows.join(" | ")))
}

/// The effects keyed from another strip: `d8<-t1` (`d8<-t1 pre` for the tap before the fader).
fn sidechains_line(rack: &RackDoc, namer: &Namer<'_>) -> Option<String> {
    let console = &rack.console;
    let mut rows: Vec<String> = Vec::new();
    for cable in rack.cables.iter().filter(|c| c.to.socket == "sc_in_l") {
        let strip = &cable.from.device;
        let Some(effect) = namer.aliases.device_alias(&cable.to.device) else {
            continue;
        };
        let name = console
            .channel_index(strip)
            .and_then(|i| console.channels[i].source.as_ref())
            .and_then(|s| namer.aliases.track_alias(s))
            .or_else(|| namer.aliases.device_alias(strip));
        let Some(name) = name else { continue };
        let pre = if cable.from.socket.starts_with("parallel_out") {
            " pre"
        } else {
            ""
        };
        rows.push(format!("{effect}<-{name}{pre}"));
        if rows.len() >= LIST_CAP {
            break;
        }
    }
    (!rows.is_empty()).then(|| format!("SIDECHAINS {}", rows.join(" | ")))
}

fn master_entry(rack: &RackDoc, registry: &Registry, namer: &Namer<'_>) -> Option<String> {
    let master = rack.console.master.as_ref()?;
    let chain: Vec<String> = insert_chain(rack, registry, master)
        .iter()
        .filter_map(|k| {
            let d = rack.device(k)?;
            Some(format!(
                "{} {}",
                namer.aliases.device_alias(k)?,
                namer.kind_of(registry, d)
            ))
        })
        .collect();
    (!chain.is_empty()).then(|| format!("master chain=[{}]", chain.join(", ")))
}

fn returns_line(rack: &RackDoc, registry: &Registry, namer: &Namer<'_>) -> Option<String> {
    let rows: Vec<String> = rack
        .console
        .returns
        .iter()
        .enumerate()
        .filter_map(|(i, k)| {
            let k = k.as_ref()?;
            let d = rack.device(k)?;
            Some(format!(
                "r{}={} {}",
                i + 1,
                namer.aliases.device_alias(k)?,
                namer.kind_of(registry, d)
            ))
        })
        .collect();
    (!rows.is_empty()).then(|| format!("RETURNS {}", rows.join(" | ")))
}

fn head_lines(rack: &RackDoc, namer: &Namer<'_>, revision: u64, out: &mut Vec<String>) {
    let song = &*rack.song;
    let table = song.meter_table();
    let map = table.map();
    let (beats, unit) = song.meter();
    let mut s = format!("SONG tempo={} meter={beats}/{unit}", num(rack.tempo_bpm, 2));
    match song.harmony.key {
        Some(k) => {
            let _ = write!(s, " key=\"{}\"", k.name());
        }
        None => s.push_str(" key=none"),
    }
    let _ = write!(
        s,
        " end=bar {} rate={} rev={revision}",
        map.bar_at(song.end_tick()),
        rack.sample_rate
    );
    if song.tempo.len() > 1 {
        let _ = write!(s, " tempo_changes={}", song.tempo.len() - 1);
    }
    if song.meter.len() > 1 {
        let _ = write!(s, " meter_changes={}", song.meter.len() - 1);
    }
    if !song.harmony.changes.is_empty() {
        let _ = write!(s, " key_changes={}", song.harmony.changes.len());
    }
    if song.loop_enabled {
        let _ = write!(
            s,
            " loop=bars {}-{}",
            map.bar_at(song.loop_range.0),
            map.bar_at((song.loop_range.1 - 1).max(song.loop_range.0))
        );
    }
    out.push(s);
    if !song.ranges.is_empty() {
        let mut rows: Vec<String> = song
            .ranges
            .iter()
            .take(LIST_CAP)
            .filter_map(|r| {
                let alias = namer.aliases.section_alias(r.id)?;
                let first = map.bar_at(r.start);
                let last = map.bar_at((r.end - 1).max(r.start));
                Some(format!(
                    "{alias} name={} {first}-{last}",
                    namer.part("Section", &alias, &r.name)
                ))
            })
            .collect();
        if song.ranges.len() > LIST_CAP {
            rows.push(format!("+{} more", song.ranges.len() - LIST_CAP));
        }
        out.push(format!("SECTIONS {}", rows.join(" | ")));
    }
    if !song.markers.is_empty() {
        let mut rows: Vec<String> = song
            .markers
            .iter()
            .take(LIST_CAP)
            .filter_map(|m| {
                let alias = namer.aliases.marker_alias(m.id)?;
                Some(format!(
                    "{alias} name={} bar {}",
                    namer.part("Marker", &alias, &m.name),
                    position(rack, m.tick)
                ))
            })
            .collect();
        if song.markers.len() > LIST_CAP {
            rows.push(format!("+{} more", song.markers.len() - LIST_CAP));
        }
        out.push(format!("MARKERS {}", rows.join(" | ")));
    }
    if !song.harmony.chords.is_empty() {
        let mut rows: Vec<String> = song
            .harmony
            .chords
            .iter()
            .take(LIST_CAP)
            .map(|c| format!("{} {}", position(rack, c.tick), c.symbol()))
            .collect();
        if song.harmony.chords.len() > LIST_CAP {
            rows.push(format!("+{} more", song.harmony.chords.len() - LIST_CAP));
        }
        out.push(format!("CHORDS {}", rows.join(" | ")));
    }
}

/// Builds the summary of `rack` (see the module documentation). `aliases` must have been synced
/// with `rack`.
pub fn build(
    rack: &RackDoc,
    registry: &Registry,
    aliases: &AliasMap,
    revision: u64,
    opts: &SummaryOptions,
) -> String {
    let namer = Namer {
        aliases,
        anonymise: opts.anonymise,
    };
    let mut head = Vec::new();
    head_lines(rack, &namer, revision, &mut head);
    let tracks: Vec<&Track> = rack
        .song
        .tracks
        .iter()
        .filter(|t| {
            opts.tracks
                .as_ref()
                .is_none_or(|only| only.contains(&t.device))
        })
        .collect();
    let hidden = rack.song.tracks.len() - tracks.len();

    let tail = |shown: &[&Track], hidden: usize| -> Vec<String> {
        let mut out = Vec::new();
        if let Some(r) = returns_line(rack, registry, &namer) {
            out.push(r);
        }
        out.extend(buses_line(rack, registry, &namer));
        out.extend(sidechains_line(rack, &namer));
        let mut mixer: Vec<String> = shown
            .iter()
            .map(|t| mixer_entry(rack, registry, aliases, t))
            .collect();
        if opts.tracks.is_none() {
            mixer.extend(master_entry(rack, registry, &namer));
        }
        if !mixer.is_empty() {
            out.push(format!("MIXER {}", mixer.join(" | ")));
        }
        if hidden > 0 {
            out.push(format!(
                "({hidden} more track{} not listed: song_summary with `tracks` reads them)",
                if hidden == 1 { "" } else { "s" }
            ));
        }
        out
    };
    let join = |lines: &[String], tail: &[String]| -> String {
        let mut text = head.join("\n");
        text.push_str("\nTRACKS\n");
        for l in lines {
            text.push_str(l);
            text.push('\n');
        }
        text.push_str(&tail.join("\n"));
        text.push('\n');
        text
    };
    let budget = TOKEN_BUDGET * 4;
    let cap = if opts.detail == Detail::Full {
        usize::MAX
    } else {
        CLIPS_PER_TRACK
    };
    let lines: Vec<String> = tracks
        .iter()
        .map(|t| track_line(rack, registry, &namer, t, false, cap))
        .collect();
    let full = join(&lines, &tail(&tracks, hidden));
    if opts.detail == Detail::Full || full.len() <= budget {
        return full;
    }
    // Too long: one line per track.
    let lines: Vec<String> = tracks
        .iter()
        .map(|t| track_line(rack, registry, &namer, t, true, 0))
        .collect();
    let text = join(&lines, &tail(&tracks, hidden));
    if text.len() <= budget {
        return text;
    }
    // Still too long: the first tracks that fit, the rest counted.
    let mut keep = tracks.len();
    loop {
        keep = keep * 9 / 10;
        let text = join(
            &lines[..keep],
            &tail(&tracks[..keep], hidden + tracks.len() - keep),
        );
        if text.len() <= budget || keep == 0 {
            return text;
        }
    }
}

/// The summary's last line: what the user has selected.
pub fn selection_line(aliases: &AliasMap, sel: &SelectionInfo) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut list = |label: &str, items: Vec<String>| {
        if !items.is_empty() {
            let shown: Vec<String> = items.iter().take(20).cloned().collect();
            let mut s = format!("{label} {}", shown.join(" "));
            if items.len() > shown.len() {
                let _ = write!(s, " +{}", items.len() - shown.len());
            }
            parts.push(s);
        }
    };
    list(
        "tracks",
        sel.tracks
            .iter()
            .filter_map(|k| aliases.track_alias(k))
            .collect(),
    );
    list(
        "clips",
        sel.clips
            .iter()
            .filter_map(|c| aliases.clip_alias(*c))
            .collect(),
    );
    list(
        "devices",
        sel.devices
            .iter()
            .filter_map(|k| aliases.device_alias(k))
            .collect(),
    );
    if let Some(f) = &sel.focused {
        parts.push(format!("focused={}", super::text::clean(f, 24)));
    }
    if let Some(id) = &sel.help_control {
        parts.push(format!("help_control={}", super::text::clean(id, 80)));
    }
    if parts.is_empty() {
        "SELECTION none".to_owned()
    } else {
        format!("SELECTION {}", parts.join(" | "))
    }
}
