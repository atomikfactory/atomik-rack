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
//! `apply_fix` applies the fix of a finding an analysis tool listed (`f3`), with the same steps the
//! fix button of that finding takes.
//!
//! `run_command` runs one command of the application's command registry on the things the op
//! names, but only one on the allow-list of [`crate::assist_commands`].
//!
//! **Routing.** `connect` and `disconnect` cable two sockets by device alias and socket key (the
//! ports `get_device` lists); `create_bus`, `route_to_bus`, `add_return` and the `to` of a
//! `set_mix` send build the mixer's buses and sends; `sidechain` keys an effect from a track.
//!
//! **Arrangement.** `copy_range`, `move_range`, `duplicate_section`, `insert_bars` and
//! `delete_bars` edit whole bars of the arrangement with the app's own time edits and range
//! copy.
//!
//! **Library.** `load_library_item` places an item of the user's library (a patch of one
//! built-in device, or a note clip) by the id `library_items` gave.
//!
//! `remove_device`, `delete_clip`, `delete_bars`, `write_notes` with `mode: replace`,
//! `disconnect` and a library patch loaded onto a device already in the song are
//! **destructive** ([`AssistOp::is_destructive`]): the proposal card lists them first and marks
//! them. A `disconnect` is destructive unless the cable it removes was made by an earlier op of
//! the same proposal ([`any_destructive`] and the compiler decide that).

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

/// `apply_fix`: the fix of one finding of an analysis (Check Mix, the Masking Map, the kick and
/// bass check), by the id the analysis tools gave it (`f3`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyFix {
    /// The finding (`f3`).
    pub finding: String,
    /// What the fix may be told besides the finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<FixOptions>,
}

/// The options of an `apply_fix`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixOptions {
    /// A masking finding: the band to cut, as the number the masking tools list it under (the
    /// pair's worst band when missing). Other findings take no options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band: Option<u32>,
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

/// A send of a channel: which return, and how loud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendSpec {
    /// The send slot, `1..=8` (the `r<n>` of the summary's `RETURNS` line). Give this or `to`.
    #[serde(default)]
    pub slot: Option<u8>,
    /// The effect on the return the send goes to: its alias, or the `$ref` of an `add_return`.
    /// Give this or `slot`.
    #[serde(default)]
    pub to: Option<String>,
    /// The level in dB, `-60` (off) to `+6`.
    pub level_db: f64,
}

/// One socket of one device: the device by alias (or `$ref`, or `interface` for the audio
/// interface) and the socket's key as `get_device` lists it (`out_l`, `sc_in_l`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortRef {
    /// The device: `d12`, a track alias (its instrument), a `$ref`, or `interface`.
    pub device: String,
    /// The socket's key.
    pub port: String,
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
    /// Set the song end to the end of bar `bar` (the song is `bar` bars long).
    SetSongEnd {
        /// The last bar of the song, counted from 1.
        bar: u32,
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
    /// Cable an output socket to an input socket, with the checks of patching by hand (the
    /// kinds must match, an input takes one cable, no loops).
    Connect {
        /// The output end.
        from: PortRef,
        /// The input end.
        to: PortRef,
    },
    /// Remove the cable plugged into an input socket. Destructive, unless an earlier op of the
    /// proposal made that cable.
    Disconnect {
        /// The input end.
        to: PortRef,
        /// The output end the cable is expected to come from (an error when it comes from
        /// elsewhere).
        #[serde(default)]
        from: Option<PortRef>,
    },
    /// A new output bus on the mixer, playing into the master; `tracks` (and buses) are routed
    /// to it.
    CreateBus {
        /// The bus name (at most 32 characters, unique).
        name: String,
        /// The tracks, or mixer strips, that play into it.
        #[serde(default)]
        tracks: Vec<String>,
        /// Names the new bus for later ops.
        #[serde(default, rename = "ref")]
        reference: Option<String>,
    },
    /// Play a track's channel (or a bus) into a bus, or back into the master.
    RouteToBus {
        /// The track, or the mixer strip (a channel or a bus).
        strip: String,
        /// The bus (its alias or `$ref`), or `master`.
        bus: String,
    },
    /// A new built-in effect on the first free send return (the effects a send feeds, like a
    /// reverb or a delay), for `set_mix` sends to use.
    AddReturn {
        /// The built-in effect's type id (`atomik.space-reverb`).
        type_id: String,
        /// Its name (the type's name when missing).
        #[serde(default)]
        name: Option<String>,
        /// Names the new effect for later ops.
        #[serde(default, rename = "ref")]
        reference: Option<String>,
    },
    /// Feed an effect's sidechain input from a track (its channel's output, or the tap before
    /// its fader), and switch the effect's sidechain on.
    Sidechain {
        /// The effect that has the sidechain input (a compressor, a gate, a ducker, ...).
        effect: String,
        /// The track (or a bus) whose signal is the key.
        source: String,
        /// Take the key before the source's fader and pan.
        #[serde(default)]
        pre_fader: bool,
    },
    /// Copy what plays in bars `from_bar..=to_bar` (the clips of the chosen tracks, cut to the
    /// range) to the bar `at_bar`, as copying a time selection and pasting it does. What is
    /// already there stays under the copy.
    CopyRange {
        /// The first bar of the range (1-based).
        from_bar: u32,
        /// The last bar of the range, included.
        to_bar: u32,
        /// The bar the copy starts at.
        at_bar: u32,
        /// The tracks to copy; missing or empty means every track.
        #[serde(default)]
        tracks: Vec<String>,
    },
    /// Move what plays in bars `from_bar..=to_bar` to the bar `at_bar`: the range is cut out of
    /// the clips of the chosen tracks (a clip that straddles an edge is split there) and the
    /// parts are put at the new place. The rest of the song does not move.
    MoveRange {
        /// The first bar of the range (1-based).
        from_bar: u32,
        /// The last bar of the range, included.
        to_bar: u32,
        /// The bar the range starts at afterwards.
        at_bar: u32,
        /// The tracks to move; missing or empty means every track.
        #[serde(default)]
        tracks: Vec<String>,
    },
    /// Open `count` empty bars at the start of bar `at_bar`: everything from there on (clips,
    /// markers, sections, tempo and meter changes, the loop and the song end) moves later, and
    /// a clip that straddles the point is split there. Always the whole arrangement.
    InsertBars {
        /// The bar the new bars open at (1-based).
        at_bar: u32,
        /// How many bars.
        count: u32,
    },
    /// Cut bars `from_bar..=to_bar` out of the whole arrangement and close the gap: what played
    /// in them is gone and everything after moves earlier. Destructive.
    DeleteBars {
        /// The first bar to cut (1-based).
        from_bar: u32,
        /// The last bar to cut, included.
        to_bar: u32,
    },
    /// Copy a section's clips and its chords after it (or to a bar) and mark the copy as a
    /// section of its own. The chords fill the gaps of the chord lane at the new place. Markers
    /// and tempo or meter changes inside the section are not copied (a range copy carries clips,
    /// automation clips included, only): write them with the other ops.
    DuplicateSection {
        /// The section (`s2`).
        section: String,
        /// The bar the copy starts at; missing puts it right after the section.
        #[serde(default)]
        at_bar: Option<u32>,
        /// The copy's section name (the section's own name followed by ` 2` when missing).
        #[serde(default)]
        name: Option<String>,
        /// The tracks to copy; missing or empty means every track.
        #[serde(default)]
        tracks: Vec<String>,
    },
    /// Load an item of the user's library: a patch onto a device or as a new device, a note clip
    /// onto a lane.
    LoadLibraryItem(LibraryLoad),
    /// Apply the fix of a finding an analysis listed, the way its button does.
    ApplyFix(ApplyFix),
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
            AssistOp::SetSongEnd { .. } => "set_song_end",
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
            AssistOp::Connect { .. } => "connect",
            AssistOp::Disconnect { .. } => "disconnect",
            AssistOp::CreateBus { .. } => "create_bus",
            AssistOp::RouteToBus { .. } => "route_to_bus",
            AssistOp::AddReturn { .. } => "add_return",
            AssistOp::Sidechain { .. } => "sidechain",
            AssistOp::CopyRange { .. } => "copy_range",
            AssistOp::MoveRange { .. } => "move_range",
            AssistOp::InsertBars { .. } => "insert_bars",
            AssistOp::DeleteBars { .. } => "delete_bars",
            AssistOp::DuplicateSection { .. } => "duplicate_section",
            AssistOp::LoadLibraryItem(_) => "load_library_item",
            AssistOp::ApplyFix(_) => "apply_fix",
            AssistOp::RunCommand { .. } => "run_command",
        }
    }

    /// Whether the op can take something of the user's away (a device, a clip, a clip's notes,
    /// whole bars, a cable, a device's sound): the card and the item are marked destructive. A
    /// `disconnect` is destructive unless it removes a cable an earlier op of the proposal made
    /// (see [`any_destructive`]); a library patch loaded onto a `$ref` device is not: the device
    /// is this proposal's own.
    pub fn is_destructive(&self) -> bool {
        match self {
            AssistOp::LoadLibraryItem(l) => {
                l.device.as_deref().is_some_and(|d| !d.starts_with('$'))
            }
            _ => matches!(
                self,
                AssistOp::RemoveDevice { .. }
                    | AssistOp::DeleteClip { .. }
                    | AssistOp::Disconnect { .. }
                    | AssistOp::DeleteBars { .. }
                    | AssistOp::WriteNotes {
                        mode: WriteMode::Replace,
                        ..
                    }
            ),
        }
    }

    /// The name this op gives to what it makes, if it makes something nameable.
    pub fn reference(&self) -> Option<&str> {
        match self {
            AssistOp::CreateInstrument { reference, .. }
            | AssistOp::AddDevice { reference, .. }
            | AssistOp::AddNoteLane { reference, .. }
            | AssistOp::CreateBus { reference, .. }
            | AssistOp::AddReturn { reference, .. }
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

/// Whether any op of `ops` (in order: one proposal item, or a whole proposal) can take something
/// of the user's away: the static [`AssistOp::is_destructive`], except that a `disconnect` of an
/// input an earlier `connect` or `sidechain` of the same list cabled is the proposal undoing its
/// own work, not the user's.
pub fn any_destructive(ops: &[AssistOp]) -> bool {
    let mut made: Vec<(&str, &str)> = Vec::new();
    for op in ops {
        match op {
            AssistOp::Connect { to, .. } => made.push((&to.device, &to.port)),
            AssistOp::Sidechain { effect, .. } => {
                made.push((effect, "sc_in_l"));
                made.push((effect, "sc_in_r"));
            }
            AssistOp::Disconnect { to, .. } => {
                if let Some(i) = made
                    .iter()
                    .position(|(d, p)| *d == to.device && *p == to.port)
                {
                    made.remove(i);
                } else {
                    return true;
                }
            }
            other if other.is_destructive() => return true,
            _ => {}
        }
    }
    false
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

/// One op as the model is told about it ([`describe`]): its wire name and its line,
/// `name{fields}` (a `?` marks an optional field) and, when it needs saying, what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpHelp {
    /// The op's name on the wire (`add_clip`).
    pub name: &'static str,
    /// What the model reads about it.
    pub line: &'static str,
}

const fn op(name: &'static str, line: &'static str) -> OpHelp {
    OpHelp { name, line }
}

/// How an op is written and named, before the ops.
const OPS_INTRO: &str = r#"Ops (each {"op": name, ...}; things by alias t3 d12 c41 s2 t3.l2, or a $ref an earlier op of the same proposal made with "ref"): "#;

/// The note format and the bar count, after the ops.
const OPS_NOTES: &str = r#"Notes are [{start,len,key,vel?}] with start and len in quarter-note beats from the start of the clip (0 is the clip's first beat) and key a MIDI number or a name with middle C = C4 (key 60). Bars count from 1."#;

/// Every op, in the order the model reads them, by group: a group's intro, then its lines
/// joined by `; ` and ended by `. `.
const OP_GROUPS: &[(&str, &[OpHelp])] = &[
    (
        r#""#,
        &[
            op(
                "create_instrument",
                r#"create_instrument{type_id,name?,ref?}"#,
            ),
            op(
                "add_device",
                r#"add_device{type_id,track|after|master,name?,ref?}"#,
            ),
            op("remove_device", r#"remove_device{device} (destructive)"#),
            op("set_param", r#"set_param{device,param,value}"#),
            op("set_tempo", r#"set_tempo{bpm}"#),
            op(
                "set_song_end",
                r#"set_song_end{bar} (the song ends with bar `bar`, so it is that many bars long)"#,
            ),
            op("set_key", r#"set_key{root,scale}"#),
            op(
                "write_chords",
                r#"write_chords{chords:[{bar,beat?,beats?,symbol}],mode:replace|merge}"#,
            ),
            op("add_marker", r#"add_marker{bar,name}"#),
            op("add_section", r#"add_section{name,from_bar,to_bar}"#),
            op("add_note_lane", r#"add_note_lane{track,name,ref?}"#),
            op(
                "add_clip",
                r#"add_clip{lane,start_bar,bars,notes,name?,ref?}"#,
            ),
            op(
                "write_notes",
                r#"write_notes{clip,notes,mode:replace|merge} (replace is destructive)"#,
            ),
            op(
                "note_tool",
                r#"note_tool{clip,tool:{tool:set_velocity|scale_velocity|ramp_velocity|randomize_velocity|alter_notes|randomize_pitch|set_pitch|transpose|legato|quantize_length|quantize,...}}"#,
            ),
            op("move_clip", r#"move_clip{clip,start_bar}"#),
            op("duplicate_clip", r#"duplicate_clip{clip,start_bar,ref?}"#),
            op("delete_clip", r#"delete_clip{clip} (destructive)"#),
            op("add_take", r#"add_take{clip,notes,name?,ref?}"#),
            op(
                "set_mix",
                r#"set_mix{track,fader_db?,pan?,mute?,solo?,send?:{slot|to,level_db}} (to: the alias or $ref of the effect on a send return)"#,
            ),
            op("run_command", r#"run_command{id,args} (see below)"#),
            op(
                "load_library_item",
                r#"load_library_item{item,device?|track?|after?|master?|lane?,start_bar?,name?,ref?} (an id from library_items: a patch with device replaces that device's sound and is destructive unless the device is a $ref of this proposal, a patch alone makes a new instrument with its track or, with track|after|master, a new effect; a note clip needs lane and start_bar)"#,
            ),
        ],
    ),
    (
        r#""#,
        &[
            op(
                "add_return",
                r#"add_return{type_id,name?,ref?} (a built-in effect on a free send return, for sends)"#,
            ),
            op("create_bus", r#"create_bus{name,tracks?,ref?}"#),
            op(
                "route_to_bus",
                r#"route_to_bus{strip,bus} (bus: an alias, a $ref or master)"#,
            ),
            op(
                "sidechain",
                r#"sidechain{effect,source,pre_fader?} (feeds the effect's sidechain input from a track and switches it on)"#,
            ),
            op(
                "apply_fix",
                r#"apply_fix{finding,options?:{band?}} (applies the fix of a finding an analysis listed, by its id `f3`, the way its fix button does: it adds a built-in device or sets parameters, never removes anything; options.band only for a masking finding)"#,
            ),
            op("connect", r#"connect{from:{device,port},to:{device,port}}"#),
            op(
                "disconnect",
                r#"disconnect{to:{device,port},from?} (destructive unless it removes a cable made earlier in the same proposal)"#,
            ),
        ],
    ),
    (
        r#"Arrangement, in bars (1-based, to_bar included; tracks? = aliases, missing means every track): "#,
        &[
            op(
                "copy_range",
                r#"copy_range{from_bar,to_bar,at_bar,tracks?} (copies the clips of the range, cut to it, to at_bar; the originals stay)"#,
            ),
            op(
                "move_range",
                r#"move_range{from_bar,to_bar,at_bar,tracks?} (cuts the range out and puts it at at_bar; the rest does not move)"#,
            ),
            op(
                "insert_bars",
                r#"insert_bars{at_bar,count} (opens empty bars, everything after moves later, on every track)"#,
            ),
            op(
                "delete_bars",
                r#"delete_bars{from_bar,to_bar} (destructive: cuts the bars out, everything after moves earlier)"#,
            ),
            op(
                "duplicate_section",
                r#"duplicate_section{section,at_bar?,name?,tracks?} (copies a section's clips and chords after it or to at_bar and marks the copy as a section; markers and tempo changes are not copied; copy_range and move_range carry clips only)"#,
            ),
        ],
    ),
];

/// Every op the model is told about, in [`describe`]'s order.
pub fn op_help() -> impl Iterator<Item = &'static OpHelp> {
    OP_GROUPS.iter().flat_map(|(_, ops)| ops.iter())
}

/// The op vocabulary as the model reads it in the `propose` tool: how ops are written, every op
/// with its fields, and the note format. Written from the table next to [`AssistOp`], whose
/// names a test holds to the ops there are, so the model is never told of an op that does not
/// exist or left without one that does.
pub fn describe() -> String {
    let mut out = String::from(OPS_INTRO);
    for (intro, ops) in OP_GROUPS {
        out.push_str(intro);
        let lines: Vec<&str> = ops.iter().map(|o| o.line).collect();
        out.push_str(&lines.join("; "));
        out.push_str(". ");
    }
    out.push_str(OPS_NOTES);
    out
}

/// An op's fields inside an `args` object, brought up next to `op` (a field already there
/// wins).
fn flatten_args(raw: serde_json::Value) -> serde_json::Value {
    let serde_json::Value::Object(mut map) = raw else {
        return raw;
    };
    if let Some(serde_json::Value::Object(args)) = map.remove("args") {
        for (k, v) in args {
            map.entry(k).or_insert(v);
        }
    }
    serde_json::Value::Object(map)
}

impl AssistOp {
    /// An op as a model writes it. Small models put an op's fields inside `args`
    /// (`{"op": "set_tempo", "args": {"bpm": 174}}`): when the op as written is refused and has
    /// an `args` object, the same op with `args` made flat is read instead (an op that really
    /// takes `args`, `run_command`, reads the first way). The error of the op as written is the
    /// one reported. Everything else reads ops strictly.
    ///
    /// # Errors
    /// The op does not read either way.
    pub fn from_model(raw: serde_json::Value) -> Result<Self, serde_json::Error> {
        match serde_json::from_value::<AssistOp>(raw.clone()) {
            Ok(op) => Ok(op),
            Err(e) if raw.get("args").is_some_and(serde_json::Value::is_object) => {
                serde_json::from_value(flatten_args(raw)).map_err(|_| e)
            }
            Err(e) => Err(e),
        }
    }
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
    fn apply_fix_is_typed_and_closes_the_door_on_typos() {
        let o = op(json!({"op": "apply_fix", "finding": "f3"})).unwrap();
        assert_eq!(o.name(), "apply_fix");
        assert!(!o.is_destructive());
        let with = op(json!({"op": "apply_fix", "finding": "f5", "options": {"band": 4}})).unwrap();
        assert_eq!(
            with,
            AssistOp::ApplyFix(ApplyFix {
                finding: "f5".to_owned(),
                options: Some(FixOptions { band: Some(4) }),
            })
        );
        let text = serde_json::to_value(&with).unwrap();
        assert_eq!(text["v"], 1);
        assert_eq!(op(text).unwrap(), with);
        assert!(op(json!({"op": "apply_fix"})).is_err());
        assert!(op(json!({"op": "apply_fix", "finding": "f3", "x": 1})).is_err());
        assert!(op(json!({"op": "apply_fix", "finding": "f3", "options": {"hz": 1}})).is_err());
    }
    #[test]
    fn a_library_load_has_typed_fields_and_closes_the_door_on_typos() {
        let o = op(json!({
            "op": "load_library_item", "item": "lib3", "device": "$I", "ref": "$P"
        }))
        .unwrap();
        assert_eq!(o.name(), "load_library_item");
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
        assert!(!o.is_destructive());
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
    fn destructive_ops_are_the_ones_that_take_things_away() {
        let destructive = |v| op(v).unwrap().is_destructive();
        assert!(destructive(json!({"op": "remove_device", "device": "d1"})));
        assert!(destructive(
            json!({"op": "disconnect", "to": {"device": "d1", "port": "in_l"}})
        ));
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
    fn routing_ops_parse_with_typed_fields_and_refuse_strays() {
        let c = op(json!({
            "op": "connect",
            "from": {"device": "d1", "port": "out_l"},
            "to": {"device": "interface", "port": "out_3"}
        }))
        .unwrap();
        assert_eq!(c.name(), "connect");
        assert!(!c.is_destructive());
        let missing_port = json!({"op": "connect", "from": {"device": "d1"},
            "to": {"device": "d2", "port": "in_l"}});
        assert!(op(missing_port).is_err());
        let stray = json!({"op": "connect", "from": {"device": "d1", "port": "out_l", "x": 1},
            "to": {"device": "d2", "port": "in_l"}});
        assert!(op(stray).is_err());
        let bus = op(json!({"op": "create_bus", "name": "Drums", "tracks": ["t1"], "ref": "$B"}))
            .unwrap();
        assert_eq!(bus.reference(), Some("$B"));
        assert!(op(json!({"op": "route_to_bus", "strip": "t1", "bus": "master"})).is_ok());
        let ret = op(json!({"op": "add_return", "type_id": "atomik.space-reverb", "ref": "$R"}));
        assert_eq!(ret.unwrap().reference(), Some("$R"));
        let key = json!({"op": "sidechain", "effect": "d4", "source": "t1", "pre_fader": true});
        assert!(op(key).is_ok());
        let by_ref = json!({"op": "set_mix", "track": "t1", "send": {"to": "$R", "level_db": -12}});
        assert!(op(by_ref).is_ok());
        // The older form with a slot still reads.
        let by_slot = json!({"op": "set_mix", "track": "t1", "send": {"slot": 1, "level_db": -12}});
        assert!(op(by_slot).is_ok());
    }

    #[test]
    fn a_disconnect_of_the_proposals_own_cable_is_not_destructive() {
        let ops = |v: serde_json::Value| parse_ops(&v).unwrap();
        let connect = json!({"op": "connect", "from": {"device": "d1", "port": "out_l"},
            "to": {"device": "d2", "port": "in_l"}});
        let cut = json!({"op": "disconnect", "to": {"device": "d2", "port": "in_l"}});
        assert!(any_destructive(&ops(json!([cut.clone()]))));
        assert!(!any_destructive(&ops(json!([
            connect.clone(),
            cut.clone()
        ]))));
        // Cut twice: the second cut is the user's again.
        assert!(any_destructive(&ops(json!([connect, cut.clone(), cut]))));
        assert!(!any_destructive(&ops(
            json!([{"op": "set_tempo", "bpm": 90}])
        )));
    }

    #[test]
    fn arrangement_ops_parse_with_typed_fields_and_only_delete_bars_is_destructive() {
        let copy = op(json!({"op": "copy_range", "from_bar": 5, "to_bar": 12, "at_bar": 1}));
        let copy = copy.unwrap();
        assert_eq!(copy.name(), "copy_range");
        assert!(!copy.is_destructive());
        let with_tracks = json!({"op": "move_range", "from_bar": 1, "to_bar": 4, "at_bar": 9,
            "tracks": ["t1", "t2"]});
        assert!(!op(with_tracks).unwrap().is_destructive());
        let insert = op(json!({"op": "insert_bars", "at_bar": 1, "count": 8})).unwrap();
        assert!(!insert.is_destructive());
        let delete = op(json!({"op": "delete_bars", "from_bar": 3, "to_bar": 4})).unwrap();
        assert!(delete.is_destructive());
        assert!(any_destructive(&[delete]));
        assert!(op(json!({"op": "duplicate_section", "section": "s1"})).is_ok());
        assert!(op(json!({"op": "copy_range", "from_bar": 1, "to_bar": 2})).is_err());
        assert!(op(json!({"op": "insert_bars", "at_bar": 1, "count": 2, "x": 1})).is_err());
    }

    #[test]
    fn a_list_names_the_op_that_is_wrong() {
        let e = parse_ops(&json!([{"op": "set_tempo", "bpm": 90}, {"op": "nope"}])).unwrap_err();
        assert!(e.starts_with("op 2:"), "{e}");
        assert!(parse_ops(&json!({"op": "set_tempo"})).is_err());
    }

    #[test]
    fn an_op_with_its_fields_inside_args_is_read_from_a_model() {
        let nested = serde_json::json!({"op": "set_tempo", "args": {"bpm": 174}});
        assert!(serde_json::from_value::<AssistOp>(nested.clone()).is_err());
        assert_eq!(
            AssistOp::from_model(nested).unwrap(),
            serde_json::from_value::<AssistOp>(serde_json::json!({"op": "set_tempo", "bpm": 174}))
                .unwrap()
        );
        // A field next to "op" wins over the same field inside args.
        let both = serde_json::json!({"op": "set_tempo", "bpm": 120, "args": {"bpm": 174}});
        assert_eq!(
            AssistOp::from_model(both).unwrap(),
            serde_json::from_value::<AssistOp>(serde_json::json!({"op": "set_tempo", "bpm": 120}))
                .unwrap()
        );
        // run_command really takes args: it reads as written.
        let cmd = serde_json::json!({"op": "run_command", "id": "sequencer.track_color", "args": {"tracks": ["t1"], "color": "red"}});
        assert_eq!(
            AssistOp::from_model(cmd.clone()).unwrap(),
            serde_json::from_value::<AssistOp>(cmd).unwrap()
        );
        // An op that reads neither way reports the error of the op as written.
        let bad = serde_json::json!({"op": "set_tempo", "args": {"tempo": 174}});
        let e = AssistOp::from_model(bad).unwrap_err().to_string();
        assert!(e.contains("args"), "{e}");
    }

    #[test]
    fn every_line_of_the_op_vocabulary_starts_with_its_op() {
        let mut seen = std::collections::BTreeSet::new();
        for help in op_help() {
            assert!(
                help.line.starts_with(&format!("{}{{", help.name)),
                "{}: {}",
                help.name,
                help.line
            );
            assert!(seen.insert(help.name), "{} twice", help.name);
            assert!(describe().contains(help.line));
        }
    }
}
