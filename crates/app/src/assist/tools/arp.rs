//! `gen_arp`: the app's arpeggiator played offline over chords, as a draft.
//!
//! The tool does not carry a second arpeggiator. It builds a **scratch document** (one built-in
//! instrument with an Arpeggiator player above it, the song's registry), sets the arpeggiator's
//! own parameters from the arguments, puts the source in it and renders the notes the instrument
//! receives with [`atomik_render::players::render_player_notes`]: the path Send Players to
//! Track takes. The song is never touched. The source is
//!
//! * the **chord lane** over a bar range (the arpeggiator's `song chord` source, no key held),
//! * **chord symbols** (written to the scratch chord lane the same way), or
//! * a **clip's notes** (held keys: the arpeggiator arpeggiates what the clip holds at each step).
//!
//! The result is a draft like the other generators'; only `propose` places it.

use super::generate::{keep_draft, parse};
use super::grid;
use super::{AssistHost, Call, Tool, ToolKind};
use atomik_core::PPQ;
use atomik_model::assist_ops::{KeySpec, NoteSpec};
use atomik_model::harmony::{ChordEvent, Harmony};
use atomik_model::song::ClipId;
use atomik_model::{
    Clip, ClipContent, Command, CreateOptions, CreateSource, CreateTarget, DeviceKey, Document,
    Note, SongCommand, WorkflowCommand, new_project_doc, parse_chord,
};
use atomik_render::project::ProjectOptions;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// The most bars of one arpeggio draft.
pub const MAX_ARP_BARS: u32 = 16;
/// The most chord symbols one call takes.
pub const MAX_ARP_CHORDS: usize = 32;

const SYNTH: &str = "atomik.poly-synth";
const ARP: &str = "atomik.arpeggiator";
const ORDERS: [&str; 6] = ["up", "down", "up-down", "random", "as-played", "chord"];
const RATES: [&str; 7] = ["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32", "1/32T"];
const SOURCES: [&str; 3] = ["chord_lane", "chords", "clip"];
const STEP_CHARS: &str = ".x-A";

pub(super) fn tool() -> Tool {
    Tool::new(
        "gen_arp",
        concat!(
            "Generate an arpeggio by playing the app's Arpeggiator over chords, offline: what you get is what the device would play. Returns a draft of notes and a short description. The arguments are the arpeggiator's own parameters: order = Mode (up, down, up-down, random, as-played, chord), rate = Rate (1/4 ... 1/32T), octaves = Octaves (1-4), gate = Gate in percent of a step (5-100, 100 is legato), swing = Swing (0-75), seed = Random seed (0-999, only the random order uses it), steps = the 16-step Pattern (see below). ",
            "source says what is arpeggiated: chord_lane (the chord lane from from_bar for bars bars: every chord of the lane there; if a proposal of this request writes chords with write_chords and has not had them accepted yet, those are used and the result says \"the chords drafted in p1\", else the song's own chord lane; or use chords), chords (the chord symbols in chords, each beats_per_chord beats, 4 when missing, played in turn from the start of the draft), or clip (the notes of the clip named in clip: the keys it holds at each step are arpeggiated). Chords play from register (0 low ... 3 high, 1 when missing; C2, C3, C4, C5 as the device's Chord octave). ",
            "steps is a string of up to 16 characters, repeated to 16 steps: x a step, . a rest, - a tie (lengthens the note before it), A an accent (full velocity); with steps missing every step plays. Written for 4/4 bars. ",
            "The draft is as long as bars; its notes are quarter-note beats from the start of the clip. It changes nothing: place it with add_clip { lane, start_bar, bars, notes: \"draft:g1\" } on a NEW note lane (add_note_lane named like \"AI: arp\"), or as a take with add_take { clip, notes } over a clip. ",
            "With the chord orders every note is a tone of the chord that plays at its time."
        ),
        "Generated an arpeggio",
        ToolKind::Read,
        json!({
            "type": "object",
            "properties": {
                "source": {"type": "string", "enum": SOURCES, "description": "what is arpeggiated (chord_lane when missing)"},
                "from_bar": {"type": "integer", "minimum": 1, "maximum": 9999, "description": "chord_lane: the first bar of the song to read (1 when missing)"},
                "bars": {"type": "integer", "minimum": 1, "maximum": MAX_ARP_BARS, "description": "how many bars the draft covers (chord_lane 4, chords and clip: the length of the source, when missing)"},
                "chords": {"type": "array", "minItems": 1, "maxItems": MAX_ARP_CHORDS, "items": {"type": "string", "maxLength": 12}, "description": "source chords: chord symbols like Am, F, C/E, G7"},
                "beats_per_chord": {"type": "integer", "minimum": 1, "maximum": 16, "description": "chords: the length of each chord in beats (4 when missing)"},
                "clip": {"type": "string", "pattern": "^c[1-9][0-9]*$", "description": "source clip: a note clip, by alias (c3)"},
                "register": {"type": "integer", "minimum": 0, "maximum": 3, "description": "where chords sit: 0 C2, 1 C3, 2 C4, 3 C5 (1 when missing)"},
                "order": {"type": "string", "enum": ORDERS, "description": "the arpeggiator's Mode (up when missing)"},
                "rate": {"type": "string", "enum": RATES, "description": "the step length, as the Rate (1/16 when missing)"},
                "octaves": {"type": "integer", "minimum": 1, "maximum": 4, "description": "how many octaves the figure climbs (1 when missing)"},
                "gate": {"type": "number", "minimum": 5, "maximum": 100, "description": "note length in percent of a step (80 when missing)"},
                "swing": {"type": "integer", "minimum": 0, "maximum": 75, "description": "swing in percent of a step; 0 is straight (the default)"},
                "steps": {"type": "string", "minLength": 1, "maxLength": 16, "description": "the Pattern: x on, . rest, - tie, A accent"},
                "seed": {"type": "integer", "minimum": 0, "maximum": 999, "description": "the arpeggiator's Random seed; another seed another random figure (0 when missing)"}
            },
            "additionalProperties": false
        }),
        gen_arp,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArpArgs {
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    from_bar: Option<u32>,
    #[serde(default)]
    bars: Option<u32>,
    #[serde(default)]
    chords: Option<Vec<String>>,
    #[serde(default)]
    beats_per_chord: Option<u32>,
    #[serde(default)]
    clip: Option<String>,
    #[serde(default)]
    register: Option<u8>,
    #[serde(default)]
    order: Option<String>,
    #[serde(default)]
    rate: Option<String>,
    #[serde(default)]
    octaves: Option<u32>,
    #[serde(default)]
    gate: Option<f64>,
    #[serde(default)]
    swing: Option<u32>,
    #[serde(default)]
    steps: Option<String>,
    #[serde(default)]
    seed: Option<u32>,
}

/// The arpeggiator's settings (its own parameters).
#[derive(Debug, Clone, PartialEq)]
pub struct ArpSettings {
    /// `mode`, an index of [`ORDERS`].
    pub order: usize,
    /// `rate`, an index of [`RATES`].
    pub rate: usize,
    /// `octaves`, 1 to 4.
    pub octaves: u32,
    /// `gate`, 5 to 100.
    pub gate: f32,
    /// `swing`, 0 to 75.
    pub swing: u32,
    /// `step.1` to `step.16` (0 rest, 1 on, 2 tie, 3 accent), when the pattern is on.
    pub steps: Option<[u8; 16]>,
    /// `random.seed`, 0 to 999.
    pub seed: u32,
    /// `chord.octave`, 0 to 3.
    pub register: u32,
}

impl Default for ArpSettings {
    fn default() -> Self {
        Self {
            order: 0,
            rate: 3,
            octaves: 1,
            gate: 80.0,
            swing: 0,
            steps: None,
            seed: 0,
            register: 1,
        }
    }
}

/// What the arpeggiator plays over.
#[derive(Debug, Clone, PartialEq)]
pub enum ArpSource {
    /// Chords at ticks from the start of the draft (the song's chord lane, or symbols).
    Chords(Vec<ChordEvent>),
    /// Notes held by a clip: ticks from the start of the draft.
    Notes(Vec<Note>),
}

/// One note of the rendered arpeggio, ticks from the start of the draft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArpNote {
    /// Start tick.
    pub tick: i64,
    /// Length in ticks.
    pub length: i64,
    /// MIDI key.
    pub key: u8,
    /// Velocity `1..=127`.
    pub velocity: u8,
}

fn clip_of(notes: Vec<Note>, length: i64) -> Clip {
    Clip {
        id: ClipId(0),
        start: 0,
        length,
        offset: 0,
        loop_length: None,
        muted: false,
        name: None,
        color: None,
        grid: None,
        scale: None,
        param_lanes: Vec::new(),
        midi: Default::default(),
        groove: None,
        follow_song_key: true,
        pattern_offset: 0,
        controllers: Vec::new(),
        content: ClipContent::Notes(notes.into()),
    }
}

/// Plays the arpeggiator with `settings` over `source` for `bars` 4/4 bars, on a scratch document
/// built with `registry`, and returns the notes it sent, sorted by start then key, cut at the end
/// of the draft. Deterministic: the same arguments give the same notes.
///
/// # Errors
/// A sentence: the scratch document could not be built or rendered.
pub fn render_arp(
    registry: &atomik_device_sdk::Registry,
    settings: &ArpSettings,
    source: &ArpSource,
    bars: u32,
) -> Result<Vec<ArpNote>, String> {
    let end = i64::from(bars) * 4 * PPQ;
    let mut d = Document::new(new_project_doc());
    let track = DeviceKey("arp-synth".to_owned());
    apply(
        &mut d,
        registry,
        Command::Workflow(WorkflowCommand::CreateInstrument {
            index: usize::MAX,
            source: CreateSource::Type(SYNTH.into()),
            key: Some(track.clone()),
            options: CreateOptions::default(),
        }),
    )?;
    apply(
        &mut d,
        registry,
        Command::Workflow(WorkflowCommand::CreatePlayer {
            type_id: ARP.into(),
            target: CreateTarget::Selected(track.clone()),
            options: CreateOptions::default(),
        }),
    )?;
    let arp = d
        .doc()
        .devices
        .iter()
        .find(|x| x.type_id == ARP)
        .map(|x| x.key.clone())
        .ok_or_else(|| "the arpeggiator was not created".to_owned())?;
    let set = |d: &mut Document, param: &str, value: f32| {
        apply(
            d,
            registry,
            Command::SetParam {
                key: arp.clone(),
                param: param.to_owned(),
                value,
                merge: None,
            },
        )
    };
    set(&mut d, "mode", settings.order as f32)?;
    set(&mut d, "rate", settings.rate as f32)?;
    set(&mut d, "octaves", settings.octaves as f32)?;
    set(&mut d, "gate", settings.gate)?;
    set(&mut d, "swing", settings.swing as f32)?;
    set(&mut d, "random.seed", settings.seed as f32)?;
    if let Some(steps) = settings.steps {
        set(&mut d, "pattern.on", 1.0)?;
        for (i, s) in steps.iter().enumerate() {
            set(&mut d, &format!("step.{}", i + 1), f32::from(*s))?;
        }
    }
    match source {
        ArpSource::Chords(chords) => {
            set(&mut d, "source", 1.0)?;
            set(&mut d, "gate.keys", 0.0)?;
            set(&mut d, "chord.octave", settings.register as f32)?;
            let harmony = Harmony::default().with_chords_in_range((0, end), chords, false)?;
            apply(
                &mut d,
                registry,
                Command::Song(SongCommand::SetHarmony(harmony)),
            )?;
        }
        ArpSource::Notes(notes) => {
            apply(
                &mut d,
                registry,
                Command::Song(SongCommand::AddClip {
                    device: track.clone(),
                    lane: 0,
                    clip: clip_of(notes.clone(), end),
                }),
            )?;
        }
    }
    // Ticks do not depend on the tempo: the fastest one keeps the offline render short.
    let _ = apply(&mut d, registry, Command::SetTempo(300.0));
    apply(
        &mut d,
        registry,
        Command::Song(SongCommand::SetSongEnd(end)),
    )?;
    let rack = d.doc().clone();
    let played = atomik_render::players::render_player_notes(
        &rack,
        registry,
        &ProjectOptions::default(),
        None,
        &track,
    )
    .map_err(|e| format!("the arpeggio could not be played (render: {e})"))?;
    Ok(played
        .iter()
        .filter(|n| n.tick < end)
        .map(|n| ArpNote {
            tick: n.tick,
            length: n.length.min(end - n.tick).max(1),
            key: n.key,
            velocity: (n.velocity * 127.0).round().clamp(1.0, 127.0) as u8,
        })
        .collect())
}

fn apply(
    d: &mut Document,
    registry: &atomik_device_sdk::Registry,
    c: Command,
) -> Result<(), String> {
    d.apply(c, registry)
        .map(|_| ())
        .map_err(|e| format!("the arpeggio could not be played (scratch song: {e})"))
}

fn parse_steps(text: &str) -> Result<[u8; 16], String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() || chars.len() > 16 {
        return Err("`steps` is 1 to 16 characters".to_owned());
    }
    let mut out = [0u8; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = match chars[i % chars.len()] {
            '.' => 0,
            'x' | 'X' => 1,
            '-' => 2,
            'A' | 'a' => 3,
            other => {
                return Err(format!(
                    "`steps`: `{other}` is not one of {}",
                    STEP_CHARS
                        .chars()
                        .map(String::from)
                        .collect::<Vec<_>>()
                        .join(" ")
                ));
            }
        };
    }
    Ok(out)
}

fn index_of(
    list: &[&str],
    what: &str,
    value: Option<&str>,
    default: usize,
) -> Result<usize, String> {
    match value {
        None => Ok(default),
        Some(v) => list
            .iter()
            .position(|x| *x == v)
            .ok_or_else(|| format!("`{what}` must be one of {}", list.join(", "))),
    }
}

fn gen_arp(host: &mut dyn AssistHost, call: &Call<'_>, args: &Value) -> Result<String, String> {
    let a: ArpArgs = parse(args)?;
    let defaults = ArpSettings::default();
    let gate = a.gate.unwrap_or(f64::from(defaults.gate));
    if !(gate.is_finite() && (5.0..=100.0).contains(&gate)) {
        return Err("`gate` must be 5 to 100".to_owned());
    }
    let octaves = a.octaves.unwrap_or(1);
    let swing = a.swing.unwrap_or(0);
    let seed = a.seed.unwrap_or(0);
    let register = u32::from(a.register.unwrap_or(1));
    if !(1..=4).contains(&octaves) || swing > 75 || seed > 999 || register > 3 {
        return Err(
            "`octaves` is 1 to 4, `swing` 0 to 75, `seed` 0 to 999, `register` 0 to 3".to_owned(),
        );
    }
    let settings = ArpSettings {
        order: index_of(&ORDERS, "order", a.order.as_deref(), 0)?,
        rate: index_of(&RATES, "rate", a.rate.as_deref(), 3)?,
        octaves,
        gate: gate as f32,
        swing,
        steps: a.steps.as_deref().map(parse_steps).transpose()?,
        seed,
        register,
    };
    let source_name = a.source.as_deref().unwrap_or(SOURCES[0]);
    let want_bars = |what: &str| match a.bars {
        Some(b) if (1..=MAX_ARP_BARS).contains(&b) => Ok(Some(b)),
        Some(_) => Err(format!("`bars` must be 1 to {MAX_ARP_BARS}")),
        None => {
            let _ = what;
            Ok(None)
        }
    };
    let (source, bars, what) = match source_name {
        "chord_lane" => {
            let bars = want_bars("lane")?.unwrap_or(4);
            let from_bar = a.from_bar.unwrap_or(1).max(1);
            let drafted = host.drafted_harmony(call.request);
            let (rack, _) = host.base();
            let map = rack.song.meter_table();
            let map = map.map();
            let from = map.bar_start(from_bar);
            let to = map.bar_start(from_bar + bars);
            let lane = drafted.as_ref().map_or(&rack.song.harmony, |(_, h)| h);
            let found: Vec<ChordEvent> = lane
                .chords
                .iter()
                .filter(|c| c.end() > from && c.tick < to)
                .map(|c| {
                    let tick = c.tick.max(from);
                    ChordEvent {
                        tick: tick - from,
                        length: c.end().min(to) - tick,
                        ..*c
                    }
                })
                .collect();
            if found.is_empty() {
                return Err(format!(
                    "the chord lane has no chord in bars {from_bar} to {}: write chords first (write_chords) or give them in `chords`",
                    from_bar + bars - 1
                ));
            }
            let what = match &drafted {
                Some((id, _)) => format!(
                    "the chords drafted in {id}, bars {from_bar} to {}",
                    from_bar + bars - 1
                ),
                None => format!("chord lane, bars {from_bar} to {}", from_bar + bars - 1),
            };
            (ArpSource::Chords(found), bars, what)
        }
        "chords" => {
            let symbols = a
                .chords
                .as_deref()
                .filter(|c| !c.is_empty())
                .ok_or_else(|| "source `chords` needs the chord symbols in `chords`".to_owned())?;
            let beats = i64::from(a.beats_per_chord.unwrap_or(4).clamp(1, 16));
            let mut found = Vec::new();
            let mut at = 0;
            for (i, s) in symbols.iter().enumerate() {
                let sym = parse_chord(s).map_err(|e| format!("`chords` {}: `{s}`: {e}", i + 1))?;
                let mut ev = ChordEvent::new(at, beats * PPQ, sym.root, sym.quality);
                ev.bass = sym.bass;
                found.push(ev);
                at += beats * PPQ;
            }
            let total = (at / (4 * PPQ) + i64::from(at % (4 * PPQ) != 0)).max(1) as u32;
            let bars = want_bars("chords")?.unwrap_or(total.min(MAX_ARP_BARS));
            (
                ArpSource::Chords(found),
                bars,
                format!("chords {}", symbols.join(" ")),
            )
        }
        "clip" => {
            let alias = a
                .clip
                .as_deref()
                .ok_or_else(|| "source `clip` needs the clip alias in `clip`".to_owned())?;
            host.sync_aliases();
            let id = host.aliases().clip(alias).map_err(|e| e.to_string())?;
            let (rack, _) = host.base();
            let (_, _, clip) = grid::find_clip(&rack, id)
                .ok_or_else(|| format!("clip {alias} is not in the song"))?;
            let notes: Vec<Note> = grid::clip_notes(clip)
                .into_iter()
                .map(|(tick, n)| {
                    let mut n = *n;
                    n.tick = tick - clip.start;
                    n
                })
                .collect();
            if notes.is_empty() {
                return Err(format!("clip {alias} holds no notes to arpeggiate"));
            }
            let total =
                (clip.length / (4 * PPQ) + i64::from(clip.length % (4 * PPQ) != 0)).max(1) as u32;
            let bars = want_bars("clip")?.unwrap_or(total.min(MAX_ARP_BARS));
            (
                ArpSource::Notes(notes),
                bars,
                format!("the notes of clip {alias}"),
            )
        }
        _ => return Err(format!("`source` must be one of {}", SOURCES.join(", "))),
    };
    let played = render_arp(host.registry(), &settings, &source, bars)?;
    if played.is_empty() {
        return Err("the arpeggiator played no notes over that source".to_owned());
    }
    let notes: Vec<NoteSpec> = played
        .iter()
        .map(|n| NoteSpec {
            start: n.tick as f64 / PPQ as f64,
            len: n.length as f64 / PPQ as f64,
            key: KeySpec::Midi(n.key),
            vel: n.velocity,
        })
        .collect();
    let total = notes.len();
    let id = keep_draft(host, call, notes)?;
    let mut out = format!(
        "draft {id}: {total} notes over {bars} bar{} (4/4) from {what}; order {}, rate {}, octaves {}, gate {}, swing {}{}{}.\n",
        if bars == 1 { "" } else { "s" },
        ORDERS[settings.order],
        RATES[settings.rate],
        settings.octaves,
        settings.gate,
        settings.swing,
        match &a.steps {
            Some(s) => format!(", steps {s}"),
            None => String::new(),
        },
        if settings.order == 3 {
            format!(", seed {}", settings.seed)
        } else {
            String::new()
        },
    );
    let _ = writeln!(
        out,
        "Notes are quarter-note beats from the start of the clip; the draft is {bars} bar{} long, so a clip for it has bars: {bars}. It changes nothing until a proposal places it: add_clip with notes \"{id}\" on a new \"AI: arp\" lane, or add_take to vary an existing clip.\n",
        if bars == 1 { "" } else { "s" }
    );
    Ok(out)
}
