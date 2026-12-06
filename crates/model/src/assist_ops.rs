//! The assistant's op vocabulary: the only way the AI co-producer changes a song.
//!
//! An [`AssistOp`] is one small, serialisable edit written in the words of the song summary:
//! things are named by **alias** (`t3` a track, `d12` a device, `c41` a clip, `s2` a section,
//! `t3.l2` the second lane of a track; see [`crate::assist_alias`]) or by a `$ref` that an
//! earlier op of the same proposal created. Positions are bars (1-based) and quarter-note
//! beats; keys are MIDI numbers or note names (middle C is `C4`).
//!
//! Ops compile to ordinary [`crate::Command`]s ([`crate::assist_compile`]), with the validation
//! of a user edit; `Command` itself stays a Rust type and never becomes a wire format.
//!
//! The wire form is one JSON object per op, `{"v": 1, "op": "add_clip", ...}`. `v` is the
//! version of this vocabulary (missing reads as 1; a higher one is refused); unknown ops and
//! unknown fields are errors, so a typo reaches the model as a message, never as a silent
//! default.
//!
//! Three ops are **reserved**: `connect`, `disconnect` and `apply_fix` parse (their arguments
//! are kept as written) and compile to the error "not available yet".
//!
//! `run_command` runs one command of the application's command registry on the things the op
//! names, but only one on the allow-list of [`crate::assist_commands`].
//!
//! `remove_device`, `delete_clip`, `write_notes` with `mode: replace` and a library patch loaded
//! onto a device that is already in the song (its sound is replaced) are **destructive**
//! ([`AssistOp::is_destructive`]): the proposal card lists them first and marks them.

use crate::assist_commands::CommandArgs;
use serde::{Deserialize, Serialize};

/// The version of the op vocabulary this build writes and reads.
pub const ASSIST_OP_VERSION: u32 = 1;

/// How notes or chords are written into a place that may already hold some.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteMode {
    /// What is there goes; only the new ones remain.
    Replace,
    /// What is there stays; the new ones are added (chords fill only the gaps).
    Merge,
}

/// A MIDI key written as a number (`45`) or a note name (`"A1"`, `"C#3"`, `"Bb2"`; middle C is
/// `C4`, key 60).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KeySpec {
    /// A MIDI key number, `0..=127`.
    Midi(u8),
    /// A note name.
    Name(String),
}

impl KeySpec {
    /// The MIDI key, or why the text is not one.
    ///
    /// # Errors
    /// A message for a number above 127 and for a name that is not `<letter><#|b>?<octave>`.
    pub fn key(&self) -> Result<u8, String> {
        match self {
            KeySpec::Midi(k) if *k <= 127 => Ok(*k),
            KeySpec::Midi(k) => Err(format!("key {k} is above 127")),
            KeySpec::Name(name) => parse_key_name(name),
        }
    }
}

/// Reads a note name such as `A1`, `C#3`, `Bb-1` (middle C is `C4`).
fn parse_key_name(text: &str) -> Result<u8, String> {
    let bad = || format!("`{text}` is not a note name (like A1 or C#3) or a key number");
    let mut chars = text.trim().chars();
    let base: i32 = match chars.next().map(|c| c.to_ascii_uppercase()) {
        Some('C') => 0,
        Some('D') => 2,
        Some('E') => 4,
        Some('F') => 5,
        Some('G') => 7,
        Some('A') => 9,
        Some('B') => 11,
        _ => return Err(bad()),
    };
    let rest = chars.as_str();
    let (shift, rest) = match rest.chars().next() {
        Some('#') => (1, &rest[1..]),
        Some('b') => (-1, &rest[1..]),
        _ => (0, rest),
    };
    let octave: i32 = rest.parse().map_err(|_| bad())?;
    let key = (octave + 1) * 12 + base + shift;
    u8::try_from(key)
        .ok()
        .filter(|k| *k <= 127)
        .ok_or_else(|| format!("`{text}` is outside the keyboard (C-1 to G9)"))
}

fn default_velocity() -> u8 {
    100
}

/// One note of a clip: where it starts and how long it lasts in quarter-note beats from the
/// start of the clip, its key and its velocity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoteSpec {
    /// Start, in quarter-note beats from the start of the clip (`0` is the clip's first beat).
    pub start: f64,
    /// Length in quarter-note beats (above 0).
    pub len: f64,
    /// The key.
    pub key: KeySpec,
    /// Velocity `1..=127` (100 when missing).
    #[serde(default = "default_velocity")]
    pub vel: u8,
}

/// Where the notes of a clip come from: written out, or a draft a generator left in the
/// proposal store (`"draft:g3"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum NotesSource {
    /// The id of a draft held by the proposal store.
    Draft(String),
    /// The notes themselves.
    Inline(Vec<NoteSpec>),
}

/// One chord of a `write_chords` op.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChordSpec {
    /// The bar it starts in (1-based).
    pub bar: u32,
    /// The beat of that bar it starts on (1-based, 1 when missing).
    #[serde(default = "one_u32")]
    pub beat: u32,
    /// Its length in beats; missing runs it to the next chord of the list, or to the end of
    /// its bar for the last one.
    #[serde(default)]
    pub beats: Option<f64>,
    /// The symbol: `Am7`, `F#m7b5`, `C/G`.
    pub symbol: String,
}

fn one_u32() -> u32 {
    1
}

fn one_f64() -> f64 {
    1.0
}

fn half() -> u8 {
    50
}

/// A send of a channel: which return slot, and how loud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendSpec {
    /// The send slot, `1..=8`.
    pub slot: u8,
    /// The level in dB, `-60` (off) to `+6`.
    pub level_db: f64,
}

/// A note tool of the clip editors, by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case", deny_unknown_fields)]
pub enum ToolSpec {
    /// Every note gets this velocity (`1..=127`).
    SetVelocity {
        /// The velocity.
        vel: u8,
    },
    /// Every velocity is multiplied by this factor (`0..=4`).
    ScaleVelocity {
        /// The factor.
        factor: f64,
    },
    /// A line of velocity from the first note to the last; a missing end keeps that note's own.
    RampVelocity {
        /// Velocity of the first note.
        #[serde(default)]
        start: Option<u8>,
        /// Velocity of the last note.
        #[serde(default)]
        end: Option<u8>,
    },
    /// A random offset of up to `amount` (`0..=1` of the range) either way.
    RandomizeVelocity {
        /// The widest offset.
        amount: f64,
        /// The same seed gives the same notes.
        #[serde(default)]
        seed: u32,
    },
    /// Each note, with probability `chance`, takes the key of another note of the clip.
    AlterNotes {
        /// The probability of a note changing (`0..=1`).
        chance: f64,
        /// The same seed gives the same notes.
        #[serde(default)]
        seed: u32,
    },
    /// Each note moves by a random number of semitones within `range`.
    RandomizePitch {
        /// The widest move in semitones.
        range: u8,
        /// The same seed gives the same notes.
        #[serde(default)]
        seed: u32,
    },
    /// Every note gets this key.
    SetPitch {
        /// The key.
        key: KeySpec,
    },
    /// Every note moves by these semitones.
    Transpose {
        /// Semitones, negative moves down.
        semitones: i8,
    },
    /// Each note runs on to the start of the next one, plus `overlap_beats`.
    Legato {
        /// Beats past the next start (negative leaves a gap).
        #[serde(default)]
        overlap_beats: f64,
    },
    /// Note lengths move towards a grid of lengths.
    QuantizeLength {
        /// The grid in quarter-note beats (`0.25` is a sixteenth).
        grid_beats: f64,
        /// How far each length moves, `0..=1` (1 when missing).
        #[serde(default = "one_f64")]
        strength: f64,
    },
    /// Note starts move towards a grid, with optional swing and humanize.
    Quantize {
        /// The grid in quarter-note beats (`0.25` is a sixteenth).
        grid_beats: f64,
        /// How far each start moves, `0..=1` (1 when missing).
        #[serde(default = "one_f64")]
        strength: f64,
        /// Swing in percent, `50` (straight) to `75`.
        #[serde(default = "half")]
        swing: u8,
        /// Random timing, `0..=1`.
        #[serde(default)]
        humanize_time: f64,
        /// Random velocity, `0..=1`.
        #[serde(default)]
        humanize_velocity: f64,
        /// The same seed gives the same take of the humanize.
        #[serde(default)]
        seed: u32,
    },
}

/// A `load_library_item` op: one item of the user's library (named by the id `library_items`
/// gave) put into the song the way the browser puts it when the user double-clicks or drags it.
///
/// * A **patch** (one built-in device's sound): with `device` it replaces that device's sound; on
///   its own it makes a new device of the patch's type, loaded with the sound: an instrument
///   with its track, or, for an effect, on the insert chain `track`, `after` or `master` say
///   (the same places as `add_device`).
/// * A **note clip**: `lane` and `start_bar` say where it goes.
///
/// Fields that do not go with the kind of item are refused with a message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryLoad {
    /// The item's id (`lib3`), from `library_items`.
    pub item: String,
    /// Patch: the device whose sound it replaces (an alias, or a `$ref` of this proposal).
    #[serde(default)]
    pub device: Option<String>,
    /// Patch of a new effect: the track whose insert chain it joins (at the end).
    #[serde(default)]
    pub track: Option<String>,
    /// Patch of a new effect: the device it follows in its chain.
    #[serde(default)]
    pub after: Option<String>,
    /// Patch of a new effect: put it on the master's insert chain.
    #[serde(default)]
    pub master: bool,
    /// Clip: the note lane it goes on (`t3.l1`, or a `$ref` of an `add_note_lane`).
    #[serde(default)]
    pub lane: Option<String>,
    /// Clip: the bar it starts at (1-based).
    #[serde(default)]
    pub start_bar: Option<u32>,
    /// A new device's or a clip's name (the item's own name when missing).
    #[serde(default)]
    pub name: Option<String>,
    /// Names the new device or clip for later ops.
    #[serde(default, rename = "ref")]
    pub reference: Option<String>,
}

/// One edit of the song, in the assistant's vocabulary (see the module documentation).
///
/// Fields named `reference` are written `ref` on the wire: the name an earlier op gives to what
/// it makes (`"$L1"`), which later ops of the same proposal can use in place of an alias.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    remote = "Self",
    tag = "op",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum AssistOp {
    /// A new instrument of a built-in type, with its channel and its track.
    CreateInstrument {
        /// The built-in instrument's type id (`atomik.poly-synth`).
        type_id: String,
        /// Its name (the type's name when missing).
        #[serde(default)]
        name: Option<String>,
        /// Names the new track and device for later ops.
        #[serde(default, rename = "ref")]
        reference: Option<String>,
    },
    /// A new built-in effect: on a track's insert chain (`track`), on the master (`master`),
    /// or in a chain right after another effect (`after`). Exactly one of the three.
    AddDevice {
        /// The built-in effect's type id (`atomik.eq`).
        type_id: String,
        /// The track whose insert chain it joins (at the end).
        #[serde(default)]
        track: Option<String>,
        /// The device it follows in its chain.
        #[serde(default)]
        after: Option<String>,
        /// Put it on the master's insert chain.
        #[serde(default)]
        master: bool,
        /// Its name (the type's name when missing).
        #[serde(default)]
        name: Option<String>,
        /// Names the new device for later ops.
        #[serde(default, rename = "ref")]
        reference: Option<String>,
    },
    /// Take a device out of the song. Destructive.
    RemoveDevice {
        /// The device.
        device: String,
    },
    /// Set a parameter of a device by its key or its name (built-in devices, and plugins that
    /// are already in the song).
    SetParam {
        /// The device.
        device: String,
        /// The parameter's key or name.
        param: String,
        /// The plain value (the unit the parameter shows: dB, Hz, 0..1, ...).
        value: f64,
    },
    /// Set the tempo, `20..=999` BPM.
    SetTempo {
        /// Beats per minute.
        bpm: f64,
    },
    /// Set the song key.
    SetKey {
        /// The root note (`A`, `F#`, `Bb`).
        root: String,
        /// The scale's id (`major`, `natural_minor`, `dorian`, ...).
        scale: String,
    },
    /// Write chords into the chord lane.
    WriteChords {
        /// The chords.
        chords: Vec<ChordSpec>,
        /// `replace` clears the lane over the span of the chords first; `merge` fills only gaps.
        mode: WriteMode,
    },
    /// A marker at the start of a bar.
    AddMarker {
        /// The bar (1-based).
        bar: u32,
        /// The name.
        name: String,
    },
    /// A named section covering bars `from_bar..=to_bar`.
    AddSection {
        /// The name (`verse`).
        name: String,
        /// The first bar (1-based).
        from_bar: u32,
        /// The last bar, included.
        to_bar: u32,
    },
    /// A new note lane on a track, named `AI: <name>` (the prefix is added when missing).
    AddNoteLane {
        /// The track.
        track: String,
        /// The lane's name, at most 28 characters after the prefix.
        name: String,
        /// Names the new lane for later ops.
        #[serde(default, rename = "ref")]
        reference: Option<String>,
    },
    /// A new note clip on a lane.
    AddClip {
        /// The lane (`t3.l1`, or a `$ref` of an `add_note_lane`).
        lane: String,
        /// The bar it starts at (1-based).
        start_bar: u32,
        /// Its length in bars.
        bars: u32,
        /// Its notes, from the start of the clip.
        notes: NotesSource,
        /// The clip's name.
        #[serde(default)]
        name: Option<String>,
        /// Names the new clip for later ops.
        #[serde(default, rename = "ref")]
        reference: Option<String>,
    },
    /// Write notes into a clip. `mode: replace` is destructive.
    WriteNotes {
        /// The clip.
        clip: String,
        /// The notes, from the start of the clip.
        notes: NotesSource,
        /// `replace` drops the clip's notes first; `merge` adds to them.
        mode: WriteMode,
    },
    /// Run a note tool over a clip.
    NoteTool {
        /// The clip.
        clip: String,
        /// The tool and its arguments.
        tool: ToolSpec,
    },
    /// Move a clip so it starts at a bar, keeping its length and lane.
    MoveClip {
        /// The clip.
        clip: String,
        /// The bar it moves to (1-based).
        start_bar: u32,
    },
    /// A copy of a clip on the same lane.
    DuplicateClip {
        /// The clip.
        clip: String,
        /// The bar the copy starts at (1-based).
        start_bar: u32,
        /// Names the copy for later ops.
        #[serde(default, rename = "ref")]
        reference: Option<String>,
    },
    /// Delete a clip. Destructive.
    DeleteClip {
        /// The clip.
        clip: String,
    },
    /// A variation of a clip as a take on top of it: the original stays under it and the user
    /// picks or comps.
    AddTake {
        /// The clip the take goes over.
        clip: String,
        /// The take's notes, from the start of the clip.
        notes: NotesSource,
        /// The take's name.
        #[serde(default)]
        name: Option<String>,
        /// Names the take's clip for later ops.
        #[serde(default, rename = "ref")]
        reference: Option<String>,
    },
    /// Mixer settings of a track's channel; fields left out stay as they are.
    SetMix {
        /// The track.
        track: String,
        /// The fader in dB.
        #[serde(default)]
        fader_db: Option<f64>,
        /// The pan, `-1` (left) to `1` (right).
        #[serde(default)]
        pan: Option<f64>,
        /// Mute the channel.
        #[serde(default)]
        mute: Option<bool>,
        /// Solo the channel.
        #[serde(default)]
        solo: Option<bool>,
        /// A send level.
        #[serde(default)]
        send: Option<SendSpec>,
    },
    /// Reserved: cable two sockets. Not available yet.
    Connect(serde_json::Value),
    /// Reserved: remove a cable. Not available yet.
    Disconnect(serde_json::Value),
    /// Load an item of the user's library: a patch onto a device or as a new device, a note clip
    /// onto a lane.
    LoadLibraryItem(LibraryLoad),
    /// Reserved: apply a finding's fix. Not available yet.
    ApplyFix(serde_json::Value),
    /// Run a command of the command registry (`sequencer.reverse_clips`) on the things named in
    /// `args`. Only the commands of [`crate::assist_commands::ALLOWED`] compile; each is an
    /// undoable edit of the song.
    RunCommand {
        /// The registry id.
        id: String,
        /// What it acts on and how.
        #[serde(default)]
        args: CommandArgs,
        /// Names the clip the command makes, for later ops: only `sequencer.split_at_playhead`
        /// on one clip makes one (the right half).
        #[serde(default, rename = "ref")]
        reference: Option<String>,
    },
}

impl Serialize for AssistOp {
    /// The op as a JSON object with its `v` first.
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let body = AssistOp::serialize(self, serde_json::value::Serializer)
            .map_err(serde::ser::Error::custom)?;
        let mut object = serde_json::Map::new();
        object.insert("v".to_owned(), ASSIST_OP_VERSION.into());
        if let serde_json::Value::Object(fields) = body {
            object.extend(fields);
        }
        serde_json::Value::Object(object).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AssistOp {
    /// Reads an op object; `v` is optional and must not be newer than this build's.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut value = serde_json::Value::deserialize(deserializer)?;
        if let Some(object) = value.as_object_mut()
            && let Some(version) = object.remove("v")
        {
            match version.as_u64() {
                Some(v) if v >= 1 && v <= u64::from(ASSIST_OP_VERSION) => {}
                _ => {
                    return Err(serde::de::Error::custom(format!(
                        "unsupported op version {version} (this app reads version {ASSIST_OP_VERSION})"
                    )));
                }
            }
        }
        AssistOp::deserialize(value).map_err(serde::de::Error::custom)
    }
}

impl AssistOp {
    /// The op's name on the wire (`add_clip`).
    pub fn name(&self) -> &'static str {
        match self {
            AssistOp::CreateInstrument { .. } => "create_instrument",
            AssistOp::AddDevice { .. } => "add_device",
            AssistOp::RemoveDevice { .. } => "remove_device",
            AssistOp::SetParam { .. } => "set_param",
            AssistOp::SetTempo { .. } => "set_tempo",
            AssistOp::SetKey { .. } => "set_key",
            AssistOp::WriteChords { .. } => "write_chords",
            AssistOp::AddMarker { .. } => "add_marker",
            AssistOp::AddSection { .. } => "add_section",
            AssistOp::AddNoteLane { .. } => "add_note_lane",
            AssistOp::AddClip { .. } => "add_clip",
            AssistOp::WriteNotes { .. } => "write_notes",
            AssistOp::NoteTool { .. } => "note_tool",
            AssistOp::MoveClip { .. } => "move_clip",
            AssistOp::DuplicateClip { .. } => "duplicate_clip",
            AssistOp::DeleteClip { .. } => "delete_clip",
            AssistOp::AddTake { .. } => "add_take",
            AssistOp::SetMix { .. } => "set_mix",
            AssistOp::Connect(_) => "connect",
            AssistOp::Disconnect(_) => "disconnect",
            AssistOp::LoadLibraryItem(_) => "load_library_item",
            AssistOp::ApplyFix(_) => "apply_fix",
            AssistOp::RunCommand { .. } => "run_command",
        }
    }

    /// Whether the op takes something of the user's away (a device, a clip, a clip's notes, a
    /// device's sound): the card and the item are marked destructive. A library patch loaded
    /// onto a `$ref` device is not: the device is this proposal's own.
    pub fn is_destructive(&self) -> bool {
        match self {
            AssistOp::LoadLibraryItem(l) => {
                l.device.as_deref().is_some_and(|d| !d.starts_with('$'))
            }
            _ => matches!(
                self,
                AssistOp::RemoveDevice { .. }
                    | AssistOp::DeleteClip { .. }
                    | AssistOp::WriteNotes {
                        mode: WriteMode::Replace,
                        ..
                    }
            ),
        }
    }

    /// Whether the op is one of the reserved ones that compile to "not available yet".
    pub fn is_reserved(&self) -> bool {
        matches!(
            self,
            AssistOp::Connect(_)
                | AssistOp::Disconnect(_)
                | AssistOp::ApplyFix(_)
        )
    }

    /// The name this op gives to what it makes, if it makes something nameable.
    pub fn reference(&self) -> Option<&str> {
        match self {
            AssistOp::CreateInstrument { reference, .. }
            | AssistOp::AddDevice { reference, .. }
            | AssistOp::AddNoteLane { reference, .. }
            | AssistOp::AddClip { reference, .. }
            | AssistOp::DuplicateClip { reference, .. }
            | AssistOp::RunCommand { reference, .. }
            | AssistOp::AddTake { reference, .. } => reference.as_deref(),
            AssistOp::LoadLibraryItem(l) => l.reference.as_deref(),
            _ => None,
        }
    }

    /// How many notes the op writes inline (drafts are counted by their holder).
    pub fn inline_notes(&self) -> usize {
        match self {
            AssistOp::AddClip {
                notes: NotesSource::Inline(n),
                ..
            }
            | AssistOp::WriteNotes {
                notes: NotesSource::Inline(n),
                ..
            }
            | AssistOp::AddTake {
                notes: NotesSource::Inline(n),
                ..
            } => n.len(),
            _ => 0,
        }
    }

    /// The draft the op takes its notes from, if it does.
    pub fn draft(&self) -> Option<&str> {
        match self {
            AssistOp::AddClip {
                notes: NotesSource::Draft(d),
                ..
            }
            | AssistOp::WriteNotes {
                notes: NotesSource::Draft(d),
                ..
            }
            | AssistOp::AddTake {
                notes: NotesSource::Draft(d),
                ..
            } => Some(d),
            _ => None,
        }
    }
}

/// Reads a list of ops from JSON (an array of op objects).
///
/// # Errors
/// A message naming the op's position and what is wrong with it.
pub fn parse_ops(value: &serde_json::Value) -> Result<Vec<AssistOp>, String> {
    let list = value
        .as_array()
        .ok_or_else(|| "ops must be a list".to_owned())?;
    list.iter()
        .enumerate()
        .map(|(i, v)| {
            serde_json::from_value::<AssistOp>(v.clone()).map_err(|e| format!("op {}: {e}", i + 1))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn op(v: serde_json::Value) -> Result<AssistOp, String> {
        serde_json::from_value::<AssistOp>(v).map_err(|e| e.to_string())
    }

    #[test]
    fn ops_round_trip_with_their_version() {
        let o = op(json!({"op": "add_note_lane", "track": "t2", "name": "AI: bass", "ref": "$L1"}))
            .unwrap();
        let text = serde_json::to_value(&o).unwrap();
        assert_eq!(text["v"], 1);
        assert_eq!(text["op"], "add_note_lane");
        assert_eq!(text["ref"], "$L1");
        assert_eq!(op(text).unwrap(), o);
    }

    #[test]
    fn a_missing_version_reads_as_one_and_a_newer_one_is_refused() {
        assert!(op(json!({"op": "set_tempo", "bpm": 92})).is_ok());
        assert!(op(json!({"v": 1, "op": "set_tempo", "bpm": 92})).is_ok());
        let e = op(json!({"v": 2, "op": "set_tempo", "bpm": 92})).unwrap_err();
        assert!(e.contains("unsupported op version"), "{e}");
        assert!(op(json!({"v": 0, "op": "set_tempo", "bpm": 92})).is_err());
    }

    #[test]
    fn unknown_ops_and_unknown_fields_are_errors() {
        assert!(op(json!({"op": "explode"})).is_err());
        let e = op(json!({"op": "set_tempo", "bpm": 92, "swing": 3})).unwrap_err();
        assert!(e.contains("swing"), "{e}");
        assert!(op(json!({"op": "set_tempo"})).is_err());
    }

    #[test]
    fn reserved_ops_parse_and_say_so() {
        for name in ["connect", "disconnect", "apply_fix"] {
            let o = op(json!({"op": name, "anything": [1, 2]})).unwrap();
            assert!(o.is_reserved());
            assert_eq!(o.name(), name);
        }
    }

    #[test]
    fn a_library_load_has_typed_fields_and_closes_the_door_on_typos() {
        let o = op(json!({
            "op": "load_library_item", "item": "lib3", "device": "$I", "ref": "$P"
        }))
        .unwrap();
        assert_eq!(o.name(), "load_library_item");
        assert!(!o.is_reserved());
        assert_eq!(o.reference(), Some("$P"));
        let text = serde_json::to_value(&o).unwrap();
        assert_eq!(text["v"], 1);
        assert_eq!(text["item"], "lib3");
        assert_eq!(op(text).unwrap(), o);
        assert!(op(json!({"op": "load_library_item"})).is_err());
        let e = op(json!({"op": "load_library_item", "item": "lib1", "file": "x"})).unwrap_err();
        assert!(e.contains("file"), "{e}");
    }

    #[test]
    fn a_patch_replacing_a_song_device_is_destructive_one_for_a_ref_is_not() {
        let d = |v| op(v).unwrap().is_destructive();
        assert!(d(
            json!({"op": "load_library_item", "item": "lib1", "device": "d3"})
        ));
        assert!(!d(
            json!({"op": "load_library_item", "item": "lib1", "device": "$new"})
        ));
        assert!(!d(
            json!({"op": "load_library_item", "item": "lib1", "lane": "t1.l1", "start_bar": 1})
        ));
    }

    #[test]
    fn run_command_has_an_id_and_typed_arguments() {
        let o = op(
            json!({"op": "run_command", "id": "sequencer.join", "args": {"clips": ["c1", "c2"]}}),
        )
        .unwrap();
        assert!(!o.is_reserved() && !o.is_destructive());
        assert_eq!(o.name(), "run_command");
        let text = serde_json::to_value(&o).unwrap();
        assert_eq!(text["args"], json!({"clips": ["c1", "c2"]}));
        assert_eq!(op(text).unwrap(), o);
        // The arguments are optional on the wire; unknown ones and a missing id are errors.
        assert!(op(json!({"op": "run_command", "id": "sequencer.join"})).is_ok());
        assert!(op(json!({"op": "run_command", "id": "x", "args": {"path": "a.wav"}})).is_err());
        assert!(op(json!({"op": "run_command", "args": {}})).is_err());
        assert!(op(json!({"op": "run_command", "name": "save"})).is_err());
    }

    #[test]
    fn destructive_ops_are_the_three_that_take_things_away() {
        let destructive = |v| op(v).unwrap().is_destructive();
        assert!(destructive(json!({"op": "remove_device", "device": "d1"})));
        assert!(destructive(json!({"op": "delete_clip", "clip": "c1"})));
        assert!(destructive(
            json!({"op": "write_notes", "clip": "c1", "notes": [], "mode": "replace"})
        ));
        assert!(!destructive(
            json!({"op": "write_notes", "clip": "c1", "notes": [], "mode": "merge"})
        ));
        assert!(!destructive(json!({"op": "set_tempo", "bpm": 100})));
    }

    #[test]
    fn notes_come_inline_or_from_a_draft() {
        let inline = op(json!({
            "op": "add_clip", "lane": "t1.l1", "start_bar": 1, "bars": 2,
            "notes": [{"start": 0, "len": 1, "key": "A1"}, {"start": 1.5, "len": 0.5, "key": 45, "vel": 90}]
        }))
        .unwrap();
        assert_eq!(inline.inline_notes(), 2);
        let draft = op(json!({
            "op": "add_clip", "lane": "t1.l1", "start_bar": 1, "bars": 2, "notes": "draft:g3"
        }))
        .unwrap();
        assert_eq!(draft.draft(), Some("draft:g3"));
    }

    #[test]
    fn keys_read_as_numbers_and_names() {
        let key = |text: &str| KeySpec::Name(text.to_owned()).key();
        assert_eq!(key("C4"), Ok(60));
        assert_eq!(key("A1"), Ok(33));
        assert_eq!(key("C#3"), Ok(49));
        assert_eq!(key("Bb2"), Ok(46));
        assert_eq!(key("C-1"), Ok(0));
        assert_eq!(key("G9"), Ok(127));
        assert!(key("G#9").is_err());
        assert!(key("H2").is_err());
        assert!(key("A").is_err());
        assert_eq!(KeySpec::Midi(127).key(), Ok(127));
        assert!(KeySpec::Midi(128).key().is_err());
    }

    #[test]
    fn a_list_names_the_op_that_is_wrong() {
        let e = parse_ops(&json!([{"op": "set_tempo", "bpm": 90}, {"op": "nope"}])).unwrap_err();
        assert!(e.starts_with("op 2:"), "{e}");
        assert!(parse_ops(&json!({"op": "set_tempo"})).is_err());
    }
}
