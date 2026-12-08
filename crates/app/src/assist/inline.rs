//! Inline requests: what a click on the song asks the assistant, in a few fixed words.
//!
//! The user right-clicks a clip, a track, a device, a selection or an empty stretch of a track and
//! picks a preset ("Make a variation", "Fill this gap", ...) or types a line. This file holds what
//! is decided before the request starts, none of it drawn:
//!
//! * the **target** ([`InlineTarget`]) is resolved at the click to aliases and bars
//!   ([`ResolvedTarget`]); the model never gets a raw key, and a target that is gone by then is
//!   refused with a sentence;
//! * the **ask** ([`InlineAsk`]) is one of six presets ([`InlinePreset`]) or the user's own line;
//!   [`which_presets`] says which presets make sense for a target;
//! * the **request** ([`InlineRequest`]) is the short fixed template of the preset with the
//!   target in the summary's alias form, plus the context lines the turn carries;
//! * the **anchor** ([`InlineAnchor`]) is where the result card appears (the view of the click and
//!   the point in it). It is data: it rides with the request ([`InlineContext`]) and with every
//!   proposal the request drafts, and the pane mirrors the same cards.
//!
//! The meaning of each preset is told to the model in [`INLINE_RULES`], appended to the system
//! prompt as its own block.

use atomik_model::assist_alias::AliasMap;
use atomik_model::{ClipContent, ClipId, DeviceKey, RackDoc};

/// The most characters of a typed line (the same cap as a message of the pane).
pub const CUSTOM_CAP: usize = 2_000;

/// The six presets of the inline menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InlinePreset {
    /// A variation of the clip, as a take over the same range.
    MakeVariation,
    /// A part for an empty range that fits what is around it.
    FillGap,
    /// Timing only: quantize or humanize, no other change.
    Tighten,
    /// Tone moves down on the built-in devices of the track.
    Darker,
    /// Tone moves up on the built-in devices of the track.
    Brighter,
    /// An answer with citations from the manual; nothing is proposed.
    ExplainThis,
}

impl InlinePreset {
    /// Every preset, in the order of the menu.
    pub const ALL: [InlinePreset; 6] = [
        InlinePreset::MakeVariation,
        InlinePreset::FillGap,
        InlinePreset::Tighten,
        InlinePreset::Darker,
        InlinePreset::Brighter,
        InlinePreset::ExplainThis,
    ];

    /// The stable id (`make_variation`).
    pub fn id(self) -> &'static str {
        match self {
            InlinePreset::MakeVariation => "make_variation",
            InlinePreset::FillGap => "fill_gap",
            InlinePreset::Tighten => "tighten",
            InlinePreset::Darker => "darker",
            InlinePreset::Brighter => "brighter",
            InlinePreset::ExplainThis => "explain_this",
        }
    }

    /// The preset a stable id names.
    pub fn from_id(id: &str) -> Option<InlinePreset> {
        InlinePreset::ALL.into_iter().find(|p| p.id() == id)
    }

    /// The menu entry, in English (the interface translates it).
    pub fn label(self) -> &'static str {
        match self {
            InlinePreset::MakeVariation => "Make a variation",
            InlinePreset::FillGap => "Fill this gap",
            InlinePreset::Tighten => "Tighten",
            InlinePreset::Darker => "Darker",
            InlinePreset::Brighter => "Brighter",
            InlinePreset::ExplainThis => "Explain this",
        }
    }

    /// Whether the request may only read and explain (no proposal, no generator).
    pub fn explains_only(self) -> bool {
        self == InlinePreset::ExplainThis
    }
}

/// What the user asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineAsk {
    /// One of the presets.
    Preset(InlinePreset),
    /// The user's own line, with the same target.
    Custom(String),
}

/// What the click was on.
#[derive(Debug, Clone, PartialEq)]
pub enum InlineTarget {
    /// One clip.
    Clip(ClipId),
    /// A track (its lanes, devices and mix).
    Track(DeviceKey),
    /// A device of the rack.
    Device(DeviceKey),
    /// A selection of clips.
    Clips(Vec<ClipId>),
    /// The notes of a clip between two beats (quarter notes from the clip's start).
    Notes {
        /// The clip.
        clip: ClipId,
        /// The first beat.
        from_beat: f64,
        /// The end beat.
        to_beat: f64,
    },
    /// A range of bars on a track (`to_bar` included).
    Range {
        /// The track.
        track: DeviceKey,
        /// The first bar (from 1).
        from_bar: u32,
        /// The last bar.
        to_bar: u32,
    },
    /// The whole arrangement.
    Arrangement,
}

/// The view the click was in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorView {
    /// The arrangement.
    Arrangement,
    /// The piano roll.
    PianoRoll,
    /// The rack.
    Rack,
    /// The mixer.
    Mixer,
}

/// Where the result card appears: the view of the click and the point in it, in points of that
/// view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InlineAnchor {
    /// The view.
    pub view: AnchorView,
    /// Across.
    pub x: f32,
    /// Down.
    pub y: f32,
}

/// The kind of thing a target is, once resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    /// A note clip.
    NoteClip,
    /// An audio clip.
    AudioClip,
    /// An automation clip.
    AutomationClip,
    /// A track.
    Track,
    /// A device.
    Device,
    /// A selection of several clips.
    Clips,
    /// Some notes of a clip.
    Notes,
    /// A range of bars on a track that holds nothing.
    EmptyRange,
    /// A range of bars on a track that holds clips.
    BusyRange,
    /// The whole arrangement.
    Arrangement,
}

/// A target as the model gets it: aliases and bars, never keys.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTarget {
    /// What it is.
    pub kind: TargetKind,
    /// The aliases it names (`c3`, `t1`, `d5`), in order.
    pub aliases: Vec<String>,
    /// The track it is on (`t1`), when there is one.
    pub track: Option<String>,
    /// The bars it covers (first and last, both included), when it has a place in time.
    pub bars: Option<(u32, u32)>,
    /// The target in words, with its aliases (`clip c3 (bars 1-4, track t1)`).
    pub text: String,
}

/// A request ready to start: the words of the turn, the context lines, what the request may do and
/// where its cards appear.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineRequest {
    /// What the user turn says: the preset's template with the target, or the typed line.
    pub text: String,
    /// The context lines of the turn (`INLINE ASK ...`, `INLINE TARGET ...`).
    pub context: Vec<String>,
    /// The ask.
    pub ask: InlineAsk,
    /// The target, resolved.
    pub target: ResolvedTarget,
    /// Where the card appears.
    pub anchor: InlineAnchor,
}

impl InlineRequest {
    /// Whether the request may only read and explain.
    pub fn explains_only(&self) -> bool {
        matches!(self.ask, InlineAsk::Preset(p) if p.explains_only())
    }
}

/// What the app keeps of an inline request: the ask, the target and the anchor. Every proposal the
/// request drafts carries a copy, and so does its answer in the pane.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineContext {
    /// The request (`r3`).
    pub request: String,
    /// The ask.
    pub ask: InlineAsk,
    /// The target, resolved at the click.
    pub target: ResolvedTarget,
    /// Where the card appears.
    pub anchor: InlineAnchor,
}

/// The tools an explaining request may use: the reads and the explain tools. Everything that
/// drafts, generates, measures or analyses is refused.
pub const EXPLAIN_TOOLS: [&str; 10] = [
    "song_summary",
    "get_notes",
    "get_device",
    "find_params",
    "device_types",
    "selection",
    "manual_search",
    "manual_section",
    "device_help",
    "control_help",
];

/// The clip `id` and its track, whether it plays in its lane or is a take.
fn find_clip(doc: &RackDoc, id: ClipId) -> Option<(&atomik_model::Track, &atomik_model::Clip)> {
    if let Some((track, _, clip)) = doc.song.clip(id) {
        return Some((track, clip));
    }
    let (track, _, group, index) = doc.song.take_clip(id)?;
    group.takes.get(index).map(|c| (track, c))
}

fn clip_kind(clip: &atomik_model::Clip) -> TargetKind {
    match clip.content {
        ClipContent::Notes(_) => TargetKind::NoteClip,
        ClipContent::Audio(_) => TargetKind::AudioClip,
        ClipContent::Automation(_) => TargetKind::AutomationClip,
    }
}

/// The first and last bar a span of ticks covers.
fn bars_of(doc: &RackDoc, start: i64, length: i64) -> (u32, u32) {
    let table = doc.song.meter_table();
    let map = table.map();
    (
        map.bar_at(start),
        map.bar_at((start + length - 1).max(start)),
    )
}

fn bars_text((a, b): (u32, u32)) -> String {
    if a == b {
        format!("bar {a}")
    } else {
        format!("bars {a}-{b}")
    }
}

/// Whether `track` holds no clip in the bars `from..=to` on any of its lanes.
fn range_is_empty(doc: &RackDoc, track: &DeviceKey, from: u32, to: u32) -> bool {
    let Some(t) = doc.song.tracks.iter().find(|t| &t.device == track) else {
        return false;
    };
    t.lanes.iter().all(|lane| {
        lane.clips.iter().all(|c| {
            let (first, last) = bars_of(doc, c.start, c.length);
            last < from || first > to
        })
    })
}

/// Resolves `target` against the song and the conversation's aliases (which must be in step with
/// the song).
///
/// # Errors
/// A sentence: the thing is gone, has no alias, or the range is wrong.
pub fn resolve(
    doc: &RackDoc,
    aliases: &AliasMap,
    target: &InlineTarget,
) -> Result<ResolvedTarget, String> {
    let gone = |what: &str| format!("{what} is no longer in the song");
    match target {
        InlineTarget::Clip(id) => {
            let (track, clip) = find_clip(doc, *id).ok_or_else(|| gone("the clip"))?;
            let alias = aliases.clip_alias(*id).ok_or_else(|| gone("the clip"))?;
            let track_alias = aliases.track_alias(&track.device);
            let bars = bars_of(doc, clip.start, clip.length);
            let on = track_alias
                .as_deref()
                .map_or(String::new(), |t| format!(", track {t}"));
            Ok(ResolvedTarget {
                kind: clip_kind(clip),
                text: format!("clip {alias} ({}{on})", bars_text(bars)),
                aliases: vec![alias],
                track: track_alias,
                bars: Some(bars),
            })
        }
        InlineTarget::Track(key) => {
            let alias = aliases.track_alias(key).ok_or_else(|| gone("the track"))?;
            Ok(ResolvedTarget {
                kind: TargetKind::Track,
                text: format!("track {alias}"),
                track: Some(alias.clone()),
                aliases: vec![alias],
                bars: None,
            })
        }
        InlineTarget::Device(key) => {
            let alias = aliases
                .device_alias(key)
                .ok_or_else(|| gone("the device"))?;
            let track = doc
                .song
                .tracks
                .iter()
                .find(|t| &t.device == key)
                .and_then(|t| aliases.track_alias(&t.device));
            let text = match &track {
                Some(t) => format!("device {alias} (the instrument of track {t})"),
                None => format!("device {alias}"),
            };
            Ok(ResolvedTarget {
                kind: TargetKind::Device,
                text,
                aliases: vec![alias],
                track,
                bars: None,
            })
        }
        InlineTarget::Clips(ids) => {
            if ids.is_empty() {
                return Err("no clip is selected".to_owned());
            }
            let mut names = Vec::new();
            let mut first = u32::MAX;
            let mut last = 0;
            let mut track: Option<Option<String>> = None;
            for id in ids {
                let (t, clip) = find_clip(doc, *id).ok_or_else(|| gone("a selected clip"))?;
                names.push(
                    aliases
                        .clip_alias(*id)
                        .ok_or_else(|| gone("a selected clip"))?,
                );
                let (a, b) = bars_of(doc, clip.start, clip.length);
                first = first.min(a);
                last = last.max(b);
                let alias = aliases.track_alias(&t.device);
                track = match track {
                    None => Some(alias),
                    Some(same) if same == alias => Some(same),
                    Some(_) => Some(None),
                };
            }
            let bars = (first, last);
            Ok(ResolvedTarget {
                kind: TargetKind::Clips,
                text: format!("clips {} ({})", names.join(" "), bars_text(bars)),
                aliases: names,
                track: track.flatten(),
                bars: Some(bars),
            })
        }
        InlineTarget::Notes {
            clip,
            from_beat,
            to_beat,
        } => {
            let (track, c) = find_clip(doc, *clip).ok_or_else(|| gone("the clip"))?;
            if !matches!(c.content, ClipContent::Notes(_)) {
                return Err("the clip holds no notes".to_owned());
            }
            if !(from_beat.is_finite() && to_beat.is_finite() && from_beat < to_beat) {
                return Err("the range of the notes is empty".to_owned());
            }
            let alias = aliases.clip_alias(*clip).ok_or_else(|| gone("the clip"))?;
            let bars = bars_of(doc, c.start, c.length);
            Ok(ResolvedTarget {
                kind: TargetKind::Notes,
                text: format!(
                    "the notes of clip {alias} from beat {from_beat} to beat {to_beat} (beats count from the clip's start; {})",
                    bars_text(bars)
                ),
                aliases: vec![alias],
                track: aliases.track_alias(&track.device),
                bars: Some(bars),
            })
        }
        InlineTarget::Range {
            track,
            from_bar,
            to_bar,
        } => {
            let alias = aliases
                .track_alias(track)
                .ok_or_else(|| gone("the track"))?;
            if *from_bar == 0 || to_bar < from_bar {
                return Err("the range of bars is wrong (bars count from 1)".to_owned());
            }
            let empty = range_is_empty(doc, track, *from_bar, *to_bar);
            let bars = (*from_bar, *to_bar);
            Ok(ResolvedTarget {
                kind: if empty {
                    TargetKind::EmptyRange
                } else {
                    TargetKind::BusyRange
                },
                text: format!(
                    "{} of track {alias} ({})",
                    bars_text(bars),
                    if empty { "empty" } else { "holds clips" }
                ),
                aliases: vec![alias.clone()],
                track: Some(alias),
                bars: Some(bars),
            })
        }
        InlineTarget::Arrangement => {
            let last = doc
                .song
                .meter_table()
                .map()
                .bar_at(doc.song.end_tick())
                .max(1);
            Ok(ResolvedTarget {
                kind: TargetKind::Arrangement,
                text: format!("the whole arrangement (bars 1-{last})"),
                aliases: Vec::new(),
                track: None,
                bars: Some((1, last)),
            })
        }
    }
}

/// The presets that make sense for a resolved target. Explain is always there.
pub fn presets_for(kind: TargetKind) -> Vec<InlinePreset> {
    use InlinePreset::*;
    use TargetKind::*;
    match kind {
        NoteClip | Clips => vec![MakeVariation, Tighten, Darker, Brighter, ExplainThis],
        Notes => vec![MakeVariation, Tighten, ExplainThis],
        AudioClip => vec![Tighten, Darker, Brighter, ExplainThis],
        AutomationClip => vec![ExplainThis],
        Track | Device | Arrangement => vec![Darker, Brighter, ExplainThis],
        EmptyRange => vec![FillGap, ExplainThis],
        BusyRange => vec![ExplainThis],
    }
}

/// The presets that make sense for `target` in this song (`FillGap` only on a range with no
/// clip, `Tighten` only on clips of notes or audio, Explain everywhere). Empty when the target
/// cannot be resolved.
pub fn which_presets(
    doc: &RackDoc,
    aliases: &AliasMap,
    target: &InlineTarget,
) -> Vec<InlinePreset> {
    let Ok(resolved) = resolve(doc, aliases, target) else {
        return Vec::new();
    };
    // A selection of clips offers what every member takes.
    if let InlineTarget::Clips(ids) = target {
        let mut common: Option<Vec<InlinePreset>> = None;
        for id in ids {
            let Some((_, clip)) = find_clip(doc, *id) else {
                return Vec::new();
            };
            let own = presets_for(clip_kind(clip));
            common = Some(match common {
                None => own,
                Some(c) => c.into_iter().filter(|p| own.contains(p)).collect(),
            });
        }
        return common.unwrap_or_default();
    }
    presets_for(resolved.kind)
}

/// The words of a preset's turn, with `target` in alias form.
pub fn template(preset: InlinePreset, target: &ResolvedTarget) -> String {
    let t = &target.text;
    match preset {
        InlinePreset::MakeVariation => format!(
            "Make a variation of {t}. Land it as a take over the same range (add_take), so the original stays in the take group and the variation plays."
        ),
        InlinePreset::FillGap => format!(
            "Fill {t} with a part that fits what is around it: this track's style, the song's key and chords. Use the generators and place the result inside that range only."
        ),
        InlinePreset::Tighten => format!(
            "Tighten the timing of {t}: quantize or humanize with note_tool, or use the clip's groove. Do not change which notes play."
        ),
        InlinePreset::Darker => format!(
            "Make {t} sound darker: move the tone down with the built-in devices on that track (an EQ tilt or high shelf cut, a lower filter cutoff, a little saturation). Propose it as set_param or add_device, then measure_proposal."
        ),
        InlinePreset::Brighter => format!(
            "Make {t} sound brighter: move the tone up with the built-in devices on that track (an EQ tilt or high shelf boost, a higher filter cutoff, a little saturation). Propose it as set_param or add_device, then measure_proposal."
        ),
        InlinePreset::ExplainThis => format!(
            "Explain {t}: what it is and what it does, from the manual and the help, citing the sections. Answer only: do not propose anything."
        ),
    }
}

/// Builds the request of an inline ask: the words, the context lines and the anchor.
///
/// # Errors
/// A sentence: the target is gone, the preset does not fit it, or the typed line is empty.
pub fn build(
    doc: &RackDoc,
    aliases: &AliasMap,
    target: &InlineTarget,
    ask: InlineAsk,
    anchor: InlineAnchor,
) -> Result<InlineRequest, String> {
    let resolved = resolve(doc, aliases, target)?;
    let (text, label) = match &ask {
        InlineAsk::Preset(p) => {
            if !presets_for(resolved.kind).contains(p)
                || !which_presets(doc, aliases, target).contains(p)
            {
                return Err(format!("\"{}\" does not fit {}", p.label(), resolved.text));
            }
            (template(*p, &resolved), p.id().to_owned())
        }
        InlineAsk::Custom(line) => {
            let line: String = line.trim().chars().take(CUSTOM_CAP).collect();
            if line.is_empty() {
                return Err("There is nothing to send".to_owned());
            }
            (line, "custom".to_owned())
        }
    };
    let mut context = vec![format!("INLINE ASK {label}")];
    let mut line = format!("INLINE TARGET {}", resolved.text);
    if let Some(t) = &resolved.track
        && !resolved.text.contains(t.as_str())
    {
        line.push_str(&format!(" track {t}"));
    }
    context.push(line);
    Ok(InlineRequest {
        text,
        context,
        ask,
        target: resolved,
        anchor,
    })
}

/// The rules of the inline presets, for the system prompt (their own block).
pub const INLINE_RULES: &str = "Inline requests:
- A user turn that carries INLINE ASK and INLINE TARGET lines comes from a click on the song: the target is the thing the user pointed at, named by alias and bars. Work on that target and on nothing else; do not touch other tracks or bars unless the result needs it, and say so when it does.
- INLINE ASK make_variation: a variation of the clip as a TAKE over the same range. Make the notes with note_tool or a generator, then propose add_take with the clip's alias and the draft: the variation plays and the original stays in the take group under it. Never replace or delete the original.
- INLINE ASK fill_gap: a part for the empty range that fits what is around it: read the same track's clips and the neighbouring tracks, the song's key and chords, then use the generators (gen_drums, gen_bassline, gen_melody, gen_arp, gen_chords) and place the clip inside the range only, on the track's own style (a new \"AI: ...\" lane of that track).
- INLINE ASK tighten: timing only. Use note_tool (quantize, humanize) on the clip or set the clip's groove; the notes themselves (which pitches, how many, how long) stay as they are.
- INLINE ASK darker or brighter: a tone move on the built-in devices of the track the target is on: an EQ tilt or shelf, a filter cutoff, a little saturation, as set_param on devices already there or add_device of a built-in one. Keep the move small, then call measure_proposal on the bars of the target and report the measured change.
- INLINE ASK explain_this: use only the reading and explaining tools (song_summary, get_notes, get_device, find_params, device_types, selection, manual_search, manual_section, device_help, control_help). Answer in a few sentences and cite the manual sections as [Manual: <heading>]. Do not propose anything: drafting and generating are not available in this request.
- INLINE ASK custom: the user's own words, with the same target.
- The answer and the proposal appear next to the click and in the pane: keep the summary of a proposal to one or two sentences.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist::test_support::{add_clip, add_track, core};

    fn anchor() -> InlineAnchor {
        InlineAnchor {
            view: AnchorView::Arrangement,
            x: 120.0,
            y: 80.0,
        }
    }

    #[test]
    fn every_preset_has_a_distinct_id_and_label() {
        let mut ids: Vec<_> = InlinePreset::ALL.iter().map(|p| p.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 6);
        assert!(InlinePreset::ExplainThis.explains_only());
        assert!(!InlinePreset::Tighten.explains_only());
    }

    #[test]
    fn the_templates_name_the_target_by_alias() {
        let mut c = core();
        let t = add_track(&mut c, "Bass");
        add_clip(&mut c, &t, 1, 4, 8, Some("Riff"));
        crate::assist::tools::AssistHost::sync_aliases(&mut c);
        let id = c.doc().song.tracks[0].lanes[0].clips[0].id;
        let r = resolve(c.doc(), c.assist().aliases(), &InlineTarget::Clip(id)).unwrap();
        assert_eq!(r.text, "clip c1 (bars 1-4, track t1)");
        for p in InlinePreset::ALL {
            let text = template(p, &r);
            assert!(text.contains("clip c1 (bars 1-4, track t1)"), "{text}");
            assert!(!text.contains("Riff"), "names stay out of the template");
        }
    }

    #[test]
    fn a_custom_line_must_not_be_empty() {
        let mut c = core();
        let t = add_track(&mut c, "Bass");
        crate::assist::tools::AssistHost::sync_aliases(&mut c);
        let r = build(
            c.doc(),
            c.assist().aliases(),
            &InlineTarget::Track(t),
            InlineAsk::Custom("  ".into()),
            anchor(),
        );
        assert!(r.is_err());
    }
}
