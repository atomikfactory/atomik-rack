//! The analysis tools: `check_mix`, `masking`, `meters`, `kick_bass`, `energy_map`, `resonances`,
//! `chords_from_audio` and `bounce_report`. Numbers only: the model never hears the song.
//!
//! Each tool is the program's own analysis on a worker, over a copy of the song (see
//! `assist_analysis_worker.rs`), and counts against the request's analyses (8). It reads the
//! song as the proposals see it, never a preview, changes nothing, and writes no file. A range is
//! `{from_bar, to_bar}` (bars count from 1, `to_bar` is included); a range longer than
//! [`MAX_BARS`](crate::assist::analysis::MAX_BARS) bars is cut and the result says so. A song
//! with third-party plugins is analysed with their stand-ins and the result says that too.
//!
//! # Result format
//!
//! One line per fact, `KEY name=value` pairs, aliases only (a name the user typed reaches the
//! model only as a quoted `name=` field, and only where a section's name is the point):
//!
//! ```text
//! MIXCHECK range=bars 1-8 strips=3 findings=2
//! FINDING f1 kind=mono strip=t2 lost=4.2dB fix=available(make mono) why="..."
//! MASK f2 t2<-t1 band=100 Hz zone=63 Hz-125 Hz score=0.71 at bars 5-8
//! ```
//!
//! `fN` is the finding's id for the conversation (see `assist/findings.rs`): the `apply_fix` op
//! names it. `fix=available(...)` says what the existing fix button would do.

use super::{AssistHost, Call, Plan, Tool};
use crate::assist::analysis::{
    ChordsReading, MAX_ROWS, Output, ResonanceReading, Span, Spec, bar_of, resolve_span,
    span_ending_at,
};
use crate::assist::findings::FindingKind;
use crate::assist::meters::{BounceReading, MeterReading};
use crate::assist::text::quote;
use crate::kick_bass::{Analysis as KickBassAnalysis, Fix as KickBassFix, Setup, needs_fix};
use crate::masking_worker::MaskAnalysis;
use crate::mixcheck_worker::CheckAnalysis;
use atomik_dsp::masking::{BANDS, BandMap, band_label};
use atomik_dsp::spectrum::BAND_LABELS;
use atomik_dsp::tonal::REGION_NAMES;
use atomik_model::assist_alias::AliasMap;
use atomik_model::energy_map::EnergyMap;
use atomik_model::{DeviceKey, RackDoc};
use atomik_render::mixcheck::{Fix as MixFix, Kind as MixKind};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// The most pairs `masking` returns when `top` is not given.
const DEFAULT_TOP: usize = 8;
/// The most pairs `masking` returns.
const MAX_TOP: usize = 24;
/// The most resonances a result lists.
const MAX_RESONANCES: usize = 12;
/// The most plugin names the stand-in note lists.
const NOTE_PLUGINS: usize = 4;

pub(super) fn range_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "from_bar": {"type": "integer", "minimum": 1, "description": "first bar, 1-based"},
            "to_bar": {"type": "integer", "minimum": 1, "description": "last bar, included"}
        },
        "required": ["from_bar", "to_bar"],
        "additionalProperties": false,
        "description": "the bars to analyse; the whole song when missing; at most 64 bars (a longer range is cut and the result says so)"
    })
}

pub(super) fn alias_schema(prefix: &str, what: &str) -> Value {
    json!({
        "type": "string",
        "pattern": format!("^{prefix}[1-9][0-9]*$"),
        "description": what
    })
}

/// The analysis tools.
pub fn tools() -> Vec<Tool> {
    vec![
        Tool::analysis(
            "check_mix",
            "Runs Check Mix on a copy of the song and returns its findings as numbers: per strip the feed level of a non-linear device, the loudest peaks of the master and who drives them, low end lost in mono, the low mids of the master, the bass root and weak fundamentals. A line is `FINDING f3 kind=mono strip=t2 lost=4.2dB fix=available(make mono) why=\"...\"`: f3 is the finding's id, which a proposal's apply_fix op names; `fix=available(...)` says what the program's fix button would do. At most 8 analyses a request.",
            "Checked the mix",
            json!({
                "type": "object",
                "properties": {"range": range_schema()},
                "additionalProperties": false
            }),
            plan_check_mix,
            report_check_mix,
        ),
        Tool::analysis(
            "masking",
            "Runs the Masking Map on a copy of the song: which tracks cover each other, in which band and when. A line is `MASK f5 t2<-t1 band=100 Hz zone=63 Hz-125 Hz score=0.71 at bars 5-8`: the track after `<-` covers the one before it; score is 0 to 1 (the share of the analysed time the cover happens); f5 is the pair's finding id for apply_fix. Strongest pairs first.",
            "Looked for masking",
            json!({
                "type": "object",
                "properties": {
                    "range": range_schema(),
                    "top": {"type": "integer", "minimum": 1, "maximum": 24, "description": "how many pairs to list (8 when missing)"}
                },
                "additionalProperties": false
            }),
            plan_masking,
            report_masking,
        ),
        Tool::analysis(
            "meters",
            "Reads the meters of the master over a range of bars, or of what feeds one device: loudness (momentary and short-term at the end of the range, integrated, range LRA), true and sample peak, PLR, PSR and DR, phase correlation, width and balance, the 31 third-octave bands (dB relative to the mix's own level) and the tonal balance against the Balanced target. Give `range`, or `at_bar` for the 4 bars that end with that bar. `device` reads the audio that feeds that device instead of the master.",
            "Read the meters",
            json!({
                "type": "object",
                "properties": {
                    "range": range_schema(),
                    "at_bar": {"type": "integer", "minimum": 1, "description": "read at the end of this bar, over the 4 bars up to and including it (not with range)"},
                    "device": alias_schema("d", "read what feeds this device (a device or mixer strip alias) instead of the master")
                },
                "additionalProperties": false
            }),
            plan_meters,
            report_meters,
        ),
        Tool::analysis(
            "kick_bass",
            "Runs the kick and bass check on a copy of the song: whether the kick and the bass cancel or build up in the sub range, their pitches, and the fixes that were tried by rendering again (each with the gain it gives). The kick and bass tracks are guessed from their names unless you name them. A fix line carries a finding id for apply_fix.",
            "Checked kick and bass",
            json!({
                "type": "object",
                "properties": {
                    "kick": alias_schema("t", "the kick track"),
                    "bass": alias_schema("t", "the bass track")
                },
                "additionalProperties": false
            }),
            plan_kick_bass,
            report_kick_bass,
        ),
        Tool::analysis(
            "energy_map",
            "The energy of every section of the song (0 to 1, from loudness, brightness, width and how many tracks play) and where the shape works against itself (a build stronger than its drop, a drop that is not the top, two flat sections in a row). One line per section.",
            "Measured the energy",
            json!({"type": "object", "properties": {}, "additionalProperties": false}),
            plan_energy,
            report_energy,
        ),
        Tool::analysis(
            "resonances",
            "Finds resonances in the audio that feeds a device or a track's mixer strip: peaks more than 6 dB over the spectrum's trend, with frequency, Q and prominence. Listens to at most 30 seconds from the start of the range. Give `device` or `track`.",
            "Looked for resonances",
            json!({
                "type": "object",
                "properties": {
                    "device": alias_schema("d", "the device (alias)"),
                    "track": alias_schema("t", "the track whose mixer strip to listen to"),
                    "range": range_schema()
                },
                "additionalProperties": false
            }),
            plan_resonances,
            report_resonances,
        ),
        Tool::analysis(
            "chords_from_audio",
            "Reads the key and the chords (one per bar) from the audio clips of the song: one clip, or every audio clip that plays in the range. Reads audio, not notes (for notes use get_notes or theory). Each chord line has its confidence.",
            "Listened for chords",
            json!({
                "type": "object",
                "properties": {
                    "clip": alias_schema("c", "one audio clip (alias)"),
                    "range": range_schema()
                },
                "additionalProperties": false
            }),
            plan_chords,
            report_chords,
        ),
        Tool::analysis(
            "bounce_report",
            "The numbers of a bounce of the master over a range, without writing a file: length, peak, RMS, clipped samples, DC offset, silences, integrated loudness, loudness range, true peak, and the decision-zone attributes (punch, brightness tilt, low end share, width, correlation).",
            "Measured a bounce",
            json!({
                "type": "object",
                "properties": {"range": range_schema()},
                "additionalProperties": false
            }),
            plan_bounce,
            report_bounce,
        ),
    ]
}

// ---------------------------------------------------------------------- arguments

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RangeArg {
    pub(super) from_bar: u32,
    pub(super) to_bar: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RangeOnly {
    #[serde(default)]
    range: Option<RangeArg>,
}

pub(super) fn parse<T: for<'de> Deserialize<'de>>(args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|e| format!("invalid arguments: {e}"))
}

pub(super) fn span_of(host: &mut dyn AssistHost, range: Option<RangeArg>) -> Result<Span, String> {
    let (rack, _) = host.base();
    resolve_span(&rack, range.map(|r| (r.from_bar, r.to_bar)))
}

pub(super) fn plan(spec: Spec, args: &Value) -> Result<Plan, String> {
    Ok(Plan {
        spec,
        args: args.clone(),
    })
}

fn plan_check_mix(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<Plan, String> {
    let a: RangeOnly = parse(args)?;
    plan(Spec::CheckMix(span_of(host, a.range)?), args)
}

fn plan_masking(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<Plan, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct A {
        #[serde(default)]
        range: Option<RangeArg>,
        #[serde(default)]
        top: Option<usize>,
    }
    let a: A = parse(args)?;
    if a.top.is_some_and(|t| !(1..=MAX_TOP).contains(&t)) {
        return Err(format!("top must be 1 to {MAX_TOP}"));
    }
    plan(Spec::Masking(span_of(host, a.range)?), args)
}

fn plan_meters(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<Plan, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct A {
        #[serde(default)]
        range: Option<RangeArg>,
        #[serde(default)]
        at_bar: Option<u32>,
        #[serde(default)]
        device: Option<String>,
    }
    let a: A = parse(args)?;
    if a.range.is_some() && a.at_bar.is_some() {
        return Err("give `range` or `at_bar`, not both".to_owned());
    }
    let span = match a.at_bar {
        Some(bar) => {
            let (rack, _) = host.base();
            span_ending_at(&rack, bar)?
        }
        None => span_of(host, a.range)?,
    };
    let device = match a.device {
        Some(alias) => {
            host.sync_aliases();
            let key = host
                .aliases()
                .device(&alias)
                .map_err(|e| e.to_string())?
                .clone();
            let (rack, _) = host.base();
            if rack.device(&key).is_none() && rack.console.channel_index(&key).is_none() {
                return Err(format!("`{alias}` is no longer in the song"));
            }
            Some(key)
        }
        None => None,
    };
    plan(Spec::Meters { span, device }, args)
}

/// The tracks that have a mixer channel, with their names.
fn channel_tracks(rack: &RackDoc) -> Vec<(DeviceKey, String)> {
    rack.console
        .channels
        .iter()
        .filter_map(|c| c.source.as_ref())
        .filter(|s| rack.song.track(s).is_some())
        .map(|s| {
            let name = rack
                .device(s)
                .map_or_else(String::new, |d| d.name.to_lowercase());
            (s.clone(), name)
        })
        .collect()
}

fn plan_kick_bass(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<Plan, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct A {
        #[serde(default)]
        kick: Option<String>,
        #[serde(default)]
        bass: Option<String>,
    }
    let a: A = parse(args)?;
    host.sync_aliases();
    let named = |alias: &Option<String>| -> Result<Option<DeviceKey>, String> {
        alias
            .as_deref()
            .map(|al| host.aliases().track(al).cloned().map_err(|e| e.to_string()))
            .transpose()
    };
    let (kick, bass) = (named(&a.kick)?, named(&a.bass)?);
    let (rack, _) = host.base();
    let tracks = channel_tracks(&rack);
    for (alias, key) in [(&a.kick, &kick), (&a.bass, &bass)] {
        if let (Some(alias), Some(key)) = (alias, key)
            && !tracks.iter().any(|(t, _)| t == key)
        {
            return Err(format!("`{alias}` has no mixer channel to check"));
        }
    }
    let guess = |words: &[&str], not: Option<&DeviceKey>| {
        tracks
            .iter()
            .find(|(k, name)| Some(k) != not && words.iter().any(|w| name.contains(w)))
            .map(|(k, _)| k.clone())
    };
    let kick = kick.or_else(|| guess(&["kick", "bd"], bass.as_ref()));
    let bass = bass.or_else(|| guess(&["bass", "sub"], kick.as_ref()));
    let (Some(kick), Some(bass)) = (kick, bass) else {
        return Err("I could not tell which tracks are the kick and the bass from their names: name them with `kick` and `bass` (track aliases)".to_owned());
    };
    if kick == bass {
        return Err("the kick and the bass must be two tracks".to_owned());
    }
    plan(Spec::KickBass(Setup { kick, bass }), args)
}

fn plan_energy(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<Plan, String> {
    let (rack, _) = host.base();
    if rack.console.master.is_none() {
        return Err("the energy map measures the master: the song has none".to_owned());
    }
    if atomik_model::energy_map::sections(&rack.song).is_empty() {
        return Err("the song is empty: there is nothing to measure".to_owned());
    }
    plan(Spec::Energy, args)
}

fn plan_resonances(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<Plan, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct A {
        #[serde(default)]
        device: Option<String>,
        #[serde(default)]
        track: Option<String>,
        #[serde(default)]
        range: Option<RangeArg>,
    }
    let a: A = parse(args)?;
    host.sync_aliases();
    let device = match (&a.device, &a.track) {
        (Some(_), Some(_)) | (None, None) => {
            return Err("give exactly one of `device` and `track`".to_owned());
        }
        (Some(alias), None) => host
            .aliases()
            .device(alias)
            .map_err(|e| e.to_string())?
            .clone(),
        (None, Some(alias)) => {
            let track = host
                .aliases()
                .track(alias)
                .map_err(|e| e.to_string())?
                .clone();
            let (rack, _) = host.base();
            rack.console
                .channel_of(&track)
                .map(|c| c.channel.clone())
                .ok_or_else(|| format!("`{alias}` has no mixer channel"))?
        }
    };
    let span = span_of(host, a.range)?;
    plan(Spec::Resonances { device, span }, args)
}

fn plan_chords(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<Plan, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct A {
        #[serde(default)]
        clip: Option<String>,
        #[serde(default)]
        range: Option<RangeArg>,
    }
    let a: A = parse(args)?;
    host.sync_aliases();
    let clip = a
        .clip
        .as_deref()
        .map(|al| host.aliases().clip(al).map_err(|e| e.to_string()))
        .transpose()?;
    let span = span_of(host, a.range)?;
    plan(Spec::Chords { clip, span }, args)
}

fn plan_bounce(host: &mut dyn AssistHost, _: &Call<'_>, args: &Value) -> Result<Plan, String> {
    let a: RangeOnly = parse(args)?;
    plan(Spec::Bounce(span_of(host, a.range)?), args)
}

// ---------------------------------------------------------------------- reports

/// What the reports read of the song and the conversation, as copies (so findings can be stored
/// while the text is built).
pub(super) struct View {
    pub(super) rack: RackDoc,
    pub(super) aliases: AliasMap,
    pub(super) anonymise: bool,
}

pub(super) fn view(host: &mut dyn AssistHost) -> View {
    host.sync_aliases();
    let (rack, _) = host.base();
    let rack = rack.into_owned();
    View {
        rack,
        aliases: host.aliases().clone(),
        anonymise: host.anonymise(),
    }
}

impl View {
    /// How the model names a strip: the track's alias for a channel, `master`, else the device's.
    pub(super) fn strip(&self, key: &DeviceKey) -> String {
        let console = &self.rack.console;
        if console.master.as_ref() == Some(key) {
            return "master".to_owned();
        }
        if let Some(src) = console
            .channels
            .iter()
            .find(|c| c.channel == *key)
            .and_then(|c| c.source.as_ref())
            && let Some(a) = self.aliases.track_alias(src)
        {
            return a;
        }
        self.aliases
            .device_alias(key)
            .or_else(|| self.aliases.track_alias(key))
            .unwrap_or_else(|| "?".to_owned())
    }

    /// A track by its alias.
    fn track(&self, key: &DeviceKey) -> String {
        self.aliases
            .track_alias(key)
            .unwrap_or_else(|| "?".to_owned())
    }

    /// The bar that holds the absolute `frame` of the song.
    pub(super) fn bar_at_frame(&self, frame: u64) -> u32 {
        let clock = self.rack.song.frame_clock(self.rack.sample_rate);
        bar_of(&self.rack, clock.tick_at(frame).max(0))
    }

    pub(super) fn bar(&self, tick: i64) -> u32 {
        bar_of(&self.rack, tick)
    }

    /// `bars a-b` for ticks `[start, end)`.
    pub(super) fn bars(&self, start: i64, end: i64) -> String {
        let (a, b) = (self.bar(start), self.bar((end - 1).max(start)));
        if a == b {
            format!("bar {a}")
        } else {
            format!("bars {a}-{b}")
        }
    }

    /// The line that says third-party plugins were stand-ins, if the song has any.
    pub(super) fn stand_in_note(&self) -> Option<String> {
        let plugins = self.rack.plugin_devices();
        let names: Vec<String> = plugins.iter().map(|(_, d)| quote(&d.name)).collect();
        stand_in_text(&names)
    }
}

/// The stand-in line for plugins with these (quoted) names; `None` for no plugin.
fn stand_in_text(names: &[String]) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let mut shown: Vec<String> = names.iter().take(NOTE_PLUGINS).cloned().collect();
    if names.len() > NOTE_PLUGINS {
        shown.push(format!("{} more", names.len() - NOTE_PLUGINS));
    }
    Some(format!(
        "NOTE stand-ins: {} third-party plugin(s) ({}) are analysed as stand-ins where they cannot be rendered here (an instrument is silent, an effect passes its input through): the numbers can differ from what is heard",
        names.len(),
        shown.join(", ")
    ))
}

fn finish(mut text: String, v: &View) -> Result<String, String> {
    if let Some(note) = v.stand_in_note() {
        text.push_str(&note);
        text.push('\n');
    }
    Ok(text)
}

pub(super) fn wrong(tool: &str) -> String {
    format!("the analysis of `{tool}` gave an answer of another kind")
}

pub(super) fn opt(x: Option<f32>, digits: usize) -> String {
    x.map_or_else(|| "-".to_owned(), |v| format!("{v:.digits$}"))
}

fn mix_kind(kind: MixKind) -> &'static str {
    match kind {
        MixKind::BassRoot => "bass_root",
        MixKind::WeakFundamental => "weak_fundamental",
        MixKind::LowMid => "low_mid",
        MixKind::Level => "level",
        MixKind::Peaks => "peaks",
        MixKind::Mono => "mono",
    }
}

fn report_check_mix(host: &mut dyn AssistHost, plan: &Plan, out: Output) -> Result<String, String> {
    let (
        Output::Check(CheckAnalysis {
            from_frame,
            rate,
            strips,
            findings,
        }),
        Spec::CheckMix(span),
    ) = (out, &plan.spec)
    else {
        return Err(wrong("check_mix"));
    };
    let revision = view_revision(host);
    let mut ids = Vec::new();
    for f in &findings {
        let id = host
            .findings()
            .add(revision, FindingKind::MixCheck { finding: f.clone() });
        ids.push(id);
    }
    let v = view(host);
    let mut text = format!(
        "MIXCHECK range={} strips={strips} findings={}\n",
        span.label(),
        findings.len()
    );
    if findings.is_empty() {
        text.push_str("NO FINDINGS: nothing to report in this range\n");
    }
    for (f, id) in findings.iter().zip(&ids) {
        let strip = f
            .channel
            .as_ref()
            .map_or_else(|| "-".to_owned(), |c| v.strip(c));
        let number = match f.kind {
            MixKind::BassRoot => format!("root={:.1}Hz", f.value),
            MixKind::WeakFundamental => format!("fundamental_gap={:.1}dB", f.value),
            MixKind::LowMid => format!("share={:.0}%", f.value),
            MixKind::Level => format!("feed={:.1}dBFS", f.value),
            MixKind::Peaks => format!("peak={:.1}dBFS", f.value),
            MixKind::Mono => format!("lost={:.1}dB", f.value),
        };
        let mut line = format!(
            "FINDING {id} kind={} strip={strip} {number}",
            mix_kind(f.kind)
        );
        if let Some(at) = f.at {
            let frame = from_frame + (at * f64::from(rate.max(1))).round() as u64;
            let _ = write!(
                line,
                " at=bar {} ({:.1}s)",
                v.bar_at_frame(frame),
                frame as f64 / f64::from(rate.max(1))
            );
        }
        match &f.fix {
            Some(MixFix::Trim { device, db, .. }) => {
                let d = v
                    .aliases
                    .device_alias(device)
                    .unwrap_or_else(|| "?".to_owned());
                let _ = write!(line, " fix=available(trim {db:+.1} dB before {d})");
            }
            Some(MixFix::CutLowMids { hz, .. }) => {
                let _ = write!(line, " fix=available(cut {hz:.0} Hz)");
            }
            Some(MixFix::MonoLow { .. }) => line.push_str(" fix=available(make mono)"),
            None if f.kind == MixKind::Peaks => {
                line.push_str(" fix=available(clipper on the master)");
            }
            None => line.push_str(" fix=none"),
        }
        if let Some(tool) = f.tool.filter(|t| t.available()) {
            let _ = write!(
                line,
                " see={}",
                tool.label().to_lowercase().replace(' ', "_")
            );
        }
        let _ = writeln!(line, " why={}", quote(f.why));
        text.push_str(&line);
    }
    finish(text, &v)
}

fn view_revision(host: &mut dyn AssistHost) -> u64 {
    host.base().1
}

/// `lo-hi` of the clash zone of a pair, as band labels.
fn zone_label(zone: &[bool; BANDS]) -> String {
    let first = zone.iter().position(|z| *z);
    let last = zone.iter().rposition(|z| *z);
    match (first, last) {
        (Some(a), Some(b)) if a != b => format!("{}-{}", band_label(a), band_label(b)),
        (Some(a), _) => band_label(a),
        _ => "-".to_owned(),
    }
}

fn report_masking(host: &mut dyn AssistHost, plan: &Plan, out: Output) -> Result<String, String> {
    let (Output::Masking(found), Spec::Masking(span)) = (out, &plan.spec) else {
        return Err(wrong("masking"));
    };
    let MaskAnalysis {
        from_frame,
        tracks,
        pairs,
        ..
    } = found;
    let top = plan
        .args
        .get("top")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_TOP, |t| t as usize)
        .min(MAX_TOP);
    let shown: Vec<_> = pairs.into_iter().take(top).collect();
    let revision = view_revision(host);
    let mut ids = Vec::new();
    for p in &shown {
        let id = host.findings().add(
            revision,
            FindingKind::Masking {
                pair: Box::new(p.clone()),
                masker: tracks[p.masker].clone(),
                masked: tracks[p.masked].clone(),
                band: p.worst,
            },
        );
        ids.push(id);
    }
    let v = view(host);
    let mut text = format!(
        "MASKING range={} tracks={} pairs={}\n",
        span.label(),
        tracks.len(),
        shown.len()
    );
    if shown.is_empty() {
        text.push_str("NO PAIRS: no track covers another in this range\n");
    }
    for (p, id) in shown.iter().zip(&ids) {
        let mut bars: Vec<String> = Vec::new();
        for &(a, b) in p.ranges.iter().take(4) {
            let tick = |block: usize| {
                let frame = from_frame + BandMap::block_start(block);
                v.rack
                    .song
                    .frame_clock(v.rack.sample_rate)
                    .tick_at(frame)
                    .max(0)
            };
            bars.push(
                v.bars(tick(a), tick(b).max(tick(a) + 1))
                    .replace("bars ", "")
                    .replace("bar ", ""),
            );
        }
        let _ = writeln!(
            text,
            "MASK {id} {}<-{} band={} zone={} score={:.2} at bars {}",
            v.strip(&tracks[p.masked].channel),
            v.strip(&tracks[p.masker].channel),
            band_label(p.worst),
            zone_label(&p.zone()),
            p.score / 100.0,
            if bars.is_empty() {
                "-".to_owned()
            } else {
                bars.join(",")
            }
        );
    }
    finish(text, &v)
}

fn hz_label(hz: f32) -> String {
    if hz >= 1_000.0 {
        format!("{}k", hz / 1_000.0)
    } else {
        format!("{hz}")
    }
}

fn report_meters(host: &mut dyn AssistHost, plan: &Plan, out: Output) -> Result<String, String> {
    let (Output::Meters(m), Spec::Meters { span, device }) = (out, &plan.spec) else {
        return Err(wrong("meters"));
    };
    let v = view(host);
    let source = match device {
        Some(d) => format!("input of {}", v.strip(d)),
        None => "master".to_owned(),
    };
    Ok(finish_meters(&v, &m, &span.label(), &source))
}

fn finish_meters(v: &View, m: &MeterReading, range: &str, source: &str) -> String {
    let mut text = format!(
        "METERS range={range} source={source} seconds={:.1}\n",
        m.seconds
    );
    let _ = writeln!(
        text,
        "LOUD M={} S={} I={} LUFS LRA={} LU TP={} dBTP SP={} dBFS PLR={} PSR={} DR={} dB",
        opt(m.momentary, 1),
        opt(m.short_term, 1),
        opt(m.integrated, 1),
        opt(m.range_lu, 1),
        opt(m.true_peak, 1),
        opt(m.sample_peak, 1),
        opt(m.plr, 1),
        opt(m.psr, 1),
        opt(m.dr, 1)
    );
    let _ = writeln!(
        text,
        "STEREO corr={:.2} width={:.2} balance={:+.2}",
        m.correlation, m.width, m.balance
    );
    match &m.bands {
        Some(bands) => {
            let cells: Vec<String> = BAND_LABELS
                .iter()
                .zip(bands)
                .map(|(hz, db)| format!("{}:{db:+.0}", hz_label(*hz)))
                .collect();
            let _ = writeln!(
                text,
                "BANDS (dB, relative to the mix's own level) {}",
                cells.join(" ")
            );
        }
        None => text.push_str("BANDS none (silence, or under a third of a second of audio)\n"),
    }
    if let Some(t) = &m.tonal {
        let cells: Vec<String> = REGION_NAMES
            .iter()
            .zip(&t.deviation)
            .map(|(n, d)| format!("{n}={d:+.1}"))
            .collect();
        let out_of: Vec<&str> = REGION_NAMES
            .iter()
            .zip(&t.in_range)
            .filter(|(_, ok)| !**ok)
            .map(|(n, _)| *n)
            .collect();
        let _ = writeln!(
            text,
            "TONAL target={} {} (dB against the target) out_of_range={}",
            t.target,
            cells.join(" "),
            if out_of.is_empty() {
                "none".to_owned()
            } else {
                out_of.join(",")
            }
        );
    }
    if let Some(note) = v.stand_in_note() {
        text.push_str(&note);
        text.push('\n');
    }
    text
}

fn fix_text(fix: &KickBassFix, rate: u32) -> String {
    fix.label(rate)
}

fn report_kick_bass(host: &mut dyn AssistHost, plan: &Plan, out: Output) -> Result<String, String> {
    let (Output::KickBass(a), Spec::KickBass(setup)) = (out, &plan.spec) else {
        return Err(wrong("kick_bass"));
    };
    let KickBassAnalysis {
        base,
        trials,
        notes,
        headroom,
        ..
    } = a;
    let revision = view_revision(host);
    let rate = base.sample_rate;
    let mut ids = Vec::new();
    for t in &trials {
        ids.push(host.findings().add(
            revision,
            FindingKind::KickBass {
                setup: setup.clone(),
                fix: t.fix.clone(),
                gain_db: t.check.overall_db - base.overall_db,
                rate,
                helper: false,
            },
        ));
    }
    let helper_id = headroom.as_ref().map(|h| {
        host.findings().add(
            revision,
            FindingKind::KickBass {
                setup: setup.clone(),
                fix: h.trial.fix.clone(),
                gain_db: h.found.headroom_db,
                rate,
                helper: true,
            },
        )
    });
    let v = view(host);
    let mut text = format!(
        "KICKBASS kick={} bass={} hits={} cancel={} build={} overall={:+.1}dB worst={:+.1}dB kick_hz={} bass_hz={} semitones={} beating={}{}\n",
        v.track(&setup.kick),
        v.track(&setup.bass),
        base.hits.len(),
        base.cancelling(),
        base.building(),
        base.overall_db,
        base.worst_db,
        opt(base.kick_hz, 1),
        opt(base.bass_hz, 1),
        opt(base.semitones, 2),
        if base.beating { "yes" } else { "no" },
        base.beat_hz
            .map_or_else(String::new, |b| format!(" beat_hz={b:.1}")),
    );
    for (t, id) in trials.iter().zip(&ids) {
        let _ = writeln!(
            text,
            "FINDING {id} kind=kick_bass gain={:+.1}dB fix=available({})",
            t.check.overall_db - base.overall_db,
            fix_text(&t.fix, rate)
        );
    }
    if let (Some(h), Some(id)) = (&headroom, &helper_id) {
        let _ = writeln!(
            text,
            "FINDING {id} kind=bass_peaks headroom={:+.1}dB fix=available({})",
            h.found.headroom_db,
            fix_text(&h.trial.fix, rate)
        );
    }
    if trials.is_empty() {
        text.push_str(if needs_fix(&base) {
            "NO FIX: nothing that was tried gains 0.5 dB or more\n"
        } else {
            "OK: nothing cancels and the fundamentals do not beat\n"
        });
    }
    for n in &notes {
        let _ = writeln!(text, "NOTE {}", quote(n));
    }
    finish(text, &v)
}

fn report_energy(host: &mut dyn AssistHost, _: &Plan, out: Output) -> Result<String, String> {
    let Output::Energy(EnergyMap { sections, flags }) = out else {
        return Err(wrong("energy_map"));
    };
    let v = view(host);
    let mut text = format!("ENERGY sections={} flags={}\n", sections.len(), flags.len());
    for (i, s) in sections.iter().enumerate() {
        let name = if v.anonymise {
            format!("\"Section {}\"", i + 1)
        } else {
            quote(&s.section.name)
        };
        let _ = writeln!(
            text,
            "SECTION {} name={name} {} role={} energy={:.2} loud={:.1}dB bright={:.0}Hz width={:.2} tracks={}",
            i + 1,
            v.bars(s.section.start, s.section.end),
            s.section.role.label(),
            s.energy,
            s.measure.loudness_db,
            s.measure.brightness_hz,
            s.measure.width,
            s.measure.tracks
        );
    }
    for f in &flags {
        let (a, b) = f.sections();
        let word = match f {
            atomik_model::energy_map::Flag::BuildLouderThanDrop { .. } => "build_louder_than_drop",
            atomik_model::energy_map::Flag::DropNotTop { .. } => "drop_not_top",
            atomik_model::energy_map::Flag::FlatRun { .. } => "flat_run",
        };
        let _ = writeln!(text, "FLAG {word} sections={},{}", a + 1, b + 1);
    }
    finish(text, &v)
}

fn report_resonances(
    host: &mut dyn AssistHost,
    plan: &Plan,
    out: Output,
) -> Result<String, String> {
    let (
        Output::Resonances(ResonanceReading { mut found, seconds }),
        Spec::Resonances { device, span },
    ) = (out, &plan.spec)
    else {
        return Err(wrong("resonances"));
    };
    found.sort_by(|a, b| b.prominence_db.total_cmp(&a.prominence_db));
    let v = view(host);
    let mut text = format!(
        "RESONANCES source={} range={} listened={seconds:.1}s found={}\n",
        v.strip(device),
        span.label(),
        found.len()
    );
    if found.is_empty() {
        text.push_str("NONE: no peak stands more than 6 dB over the trend\n");
    }
    for r in found.iter().take(MAX_RESONANCES) {
        let _ = writeln!(
            text,
            "RES freq={:.0}Hz q={:.1} prominence={:.1}dB level={:.1} trend={:.1}",
            r.freq_hz, r.q, r.prominence_db, r.level_db, r.trend_db
        );
    }
    finish(text, &v)
}

fn report_chords(host: &mut dyn AssistHost, plan: &Plan, out: Output) -> Result<String, String> {
    let (Output::Chords(ChordsReading { chords, key, clips }), Spec::Chords { clip, span }) =
        (out, &plan.spec)
    else {
        return Err(wrong("chords_from_audio"));
    };
    let v = view(host);
    let source = clip
        .and_then(|c| v.aliases.clip_alias(c))
        .unwrap_or_else(|| format!("{clips} audio clip(s)"));
    let key_text = key.map_or_else(
        || "none".to_owned(),
        |k| format!("{} confidence={:.2}", quote(&k.key.name()), k.confidence),
    );
    let mut text = format!(
        "CHORDS source={source} range={} chords={} key={key_text}\n",
        span.label(),
        chords.len()
    );
    if chords.is_empty() {
        text.push_str("NONE: no chord could be heard\n");
    }
    for (c, conf) in chords.iter().take(MAX_ROWS * 2) {
        let _ = writeln!(
            text,
            "CHORD {} {} conf={:.2}",
            v.bars(c.tick, c.tick + c.length.max(1)),
            c.symbol(),
            conf
        );
    }
    if chords.len() > MAX_ROWS * 2 {
        let _ = writeln!(
            text,
            "[{} more chords: ask for a shorter range]",
            chords.len() - MAX_ROWS * 2
        );
    }
    finish(text, &v)
}

fn report_bounce(host: &mut dyn AssistHost, plan: &Plan, out: Output) -> Result<String, String> {
    let (Output::Bounce(b), Spec::Bounce(span)) = (out, &plan.spec) else {
        return Err(wrong("bounce_report"));
    };
    let v = view(host);
    Ok(bounce_text(&v, &b, &span.label()))
}

fn bounce_text(v: &View, b: &BounceReading, range: &str) -> String {
    let l = &b.levels;
    let crest = l.peak.zip(l.rms).map(|(p, r)| p - r);
    let mut text = format!(
        "BOUNCE range={range} seconds={:.2} rate={} channels={}\n",
        b.seconds, b.rate, b.channels
    );
    let _ = writeln!(
        text,
        "LEVELS peak={} dBFS rms={} dBFS crest={} dB clipped={} non_finite={} dc={:.4} silences={}",
        opt(l.peak, 1),
        opt(l.rms, 1),
        opt(crest, 1),
        l.clipped,
        l.non_finite,
        l.dc,
        l.silences
    );
    let _ = writeln!(
        text,
        "LOUD I={} LUFS LRA={} LU TP={} dBTP SP={} dBFS",
        opt(b.loudness.integrated_lufs, 1),
        opt(b.loudness.range_lu, 1),
        opt(b.loudness.true_peak_dbtp, 1),
        opt(b.loudness.sample_peak_dbfs, 1)
    );
    let z = &b.zone;
    let _ = writeln!(
        text,
        "ZONE punch={} dB tilt={} dB/oct lowend={}% width={} dB corr={}",
        opt(z.punch_db, 1),
        opt(z.tilt_db_per_octave, 1),
        opt(z.low_end_percent, 0),
        opt(z.width_db, 1),
        opt(z.correlation, 2)
    );
    text.push_str("NOTE no file was written\n");
    if let Some(note) = v.stand_in_note() {
        text.push_str(&note);
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn third_party_plugins_are_named_and_counted_in_the_stand_in_line() {
        assert!(stand_in_text(&[]).is_none());
        let one = stand_in_text(&["\"Fake Synth\"".to_owned()]).unwrap();
        assert!(
            one.starts_with("NOTE stand-ins: 1 third-party plugin(s) (\"Fake Synth\")"),
            "{one}"
        );
        let many: Vec<String> = (1..=6).map(|i| format!("\"P{i}\"")).collect();
        let six = stand_in_text(&many).unwrap();
        assert!(
            six.contains("6 third-party") && six.contains("2 more"),
            "{six}"
        );
    }
}
