//! Compiling the assistant's ops to commands ([`compile_ops`]).
//!
//! The compiler turns a list of [`AssistOp`]s into the [`Command`]s a user's own edits would
//! have been, with the validation of those edits: every command is applied, in order, to a
//! scratch [`Document`] the caller hands in (a copy of the song, never the live one), so an op
//! sees what the ops before it made, and a command the model refuses stops the compile with a
//! message that names the op. Applying the returned commands to a document in the state the
//! scratch started in gives the state the scratch ended in; that is what a preview and an
//! accept do.
//!
//! Things are named by alias ([`AliasMap`]) or by a `$ref` an earlier op made; the `$refs` of a
//! compile live in a [`RefTable`] the caller keeps between the items of a proposal.
//!
//! Notes come inline or from a draft the proposal store holds ([`DraftNotes`]). A library item
//! (`load_library_item`) is read, parsed and checked by the caller ([`LibraryItems`]): the
//! compiler never opens a file.
//!
//! Compiling never touches the network, a file or a clock, and is deterministic: the same ops
//! on the same song give the same commands.

use crate::assist_alias::AliasMap;
use crate::assist_commands::{self, CommandArgs};
use crate::assist_ops::{
    ApplyFix, AssistOp, ChordSpec, FixOptions, KeySpec, LibraryLoad, NoteSpec, NotesSource,
    SendSpec, ToolSpec, WriteMode,
};
use crate::chord_symbol::parse_chord;
use crate::harmony::{ChordEvent, Key};
use crate::song::{MAX_CLIP_NAME_CHARS, MAX_LANE_NAME_CHARS, MAX_MARKER_NAME, clip_name_ok};
use crate::theory::ScaleKind;
use crate::{
    CONTAINER_TYPE, Cable, Clip, ClipContent, ClipEntry, ClipId, ClipSnapshot, Command,
    ConsoleCommand, CreateOptions, CreateSource, DeviceKey, DeviceSnapshot, Document, InsertEffect,
    LaneKind, MAX_PATCH_NAME_CHARS, Marker, MetaChange, ModelError, Note, NoteList, NoteTool,
    RackDoc, RangeMarker, SongCommand, WorkflowCommand, console, console_insert, rules,
};
use atomik_core::PPQ;
use atomik_device_sdk::{DeviceKind, Registry};
use std::collections::{BTreeMap, BTreeSet};

/// The most bars a clip or a position may name: far past any song, so a typo is an error.
const MAX_BAR: u32 = 9_999;
/// The longest clip an op writes, in bars.
const MAX_CLIP_BARS: u32 = 1_024;
/// The prefix of the names the assistant gives to what it makes.
pub const AI_PREFIX: &str = "AI: ";
/// The longest device name an op sets, in characters.
const MAX_DEVICE_NAME: usize = 48;

/// What a `$ref` stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefTarget {
    /// A device (a track's instrument too: the track and its device share the key).
    Device(DeviceKey),
    /// A lane: the track and the lane index.
    Lane(DeviceKey, usize),
    /// A clip or a take.
    Clip(ClipId),
}

/// The `$refs` ops have made so far, by name (with the `$`).
pub type RefTable = BTreeMap<String, RefTarget>;

/// Where the notes of a draft come from (the proposal store implements it).
pub trait DraftNotes {
    /// The notes of draft `id` (`"draft:g3"`), if there is one.
    fn draft(&self, id: &str) -> Option<&[NoteSpec]>;
}

/// No drafts: every `draft:` id is unknown.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoDrafts;

impl DraftNotes for NoDrafts {
    fn draft(&self, _id: &str) -> Option<&[NoteSpec]> {
        None
    }
}

impl DraftNotes for BTreeMap<String, Vec<NoteSpec>> {
    fn draft(&self, id: &str) -> Option<&[NoteSpec]> {
        self.get(id).map(Vec::as_slice)
    }
}

/// What a library item holds, read and checked by whoever owns the library.
#[derive(Debug, Clone)]
pub enum LibraryContent {
    /// A device patch: the snapshot holds exactly one device.
    Patch {
        /// The item's name (the file name without its extension).
        name: String,
        /// The device and its sound.
        snapshot: Box<DeviceSnapshot>,
    },
    /// A note clip, with its start at 0.
    Clip {
        /// The item's name.
        name: String,
        /// The clip.
        clip: Box<Clip>,
    },
}

/// The library items a compile may use, by the id `library_items` gave (`lib3`).
pub trait LibraryItems {
    /// What item `id` holds now.
    ///
    /// # Errors
    /// A sentence for the model: the id is not one of this conversation's, the item moved or
    /// was deleted, cannot be read, or is something the assistant does not place.
    fn content(&self, id: &str) -> Result<LibraryContent, String>;
}

/// No library: every item id is unknown.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoLibrary;

impl LibraryItems for NoLibrary {
    fn content(&self, id: &str) -> Result<LibraryContent, String> {
        Err(format!(
            "`{id}` is not a library item (there is no library)"
        ))
    }
}

/// A fix an analysis finding offers, built by the same code its button uses.
#[derive(Debug, Clone, PartialEq)]
pub struct FixPlan {
    /// The commands, in order: the first starts the undo step and the others join it. Applied to
    /// the song the fix was built on, they give what the button gives.
    pub commands: Vec<Command>,
    /// What the fix does, in a sentence (the button's status line).
    pub message: String,
    /// Whether the fix removes something of the user's (none of the current fixes does: they add
    /// a device or change a parameter).
    pub destructive: bool,
}

/// The findings of the analyses of a conversation (Check Mix, the Masking Map, the kick and bass
/// check), by the id the analysis tools gave them (`f3`). The proposal store of the app
/// implements it; the compiler never runs an analysis.
pub trait FindingSource {
    /// Builds the fix of finding `id` on `doc`, the song the ops see now (the proposal's copy).
    ///
    /// # Errors
    /// A sentence for the model: the id is not a finding of this conversation, the finding has
    /// no fix, or the song changed so the fix no longer applies (a device it names is gone, a
    /// chain is full).
    fn fix(
        &self,
        id: &str,
        doc: &RackDoc,
        registry: &Registry,
        options: FixOptions,
    ) -> Result<FixPlan, String>;
}

/// No findings: every id is unknown.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoFindings;

impl FindingSource for NoFindings {
    fn fix(
        &self,
        id: &str,
        _doc: &RackDoc,
        _registry: &Registry,
        _options: FixOptions,
    ) -> Result<FixPlan, String> {
        Err(format!(
            "`{id}` is not a finding (no analysis has run in this conversation)"
        ))
    }
}

/// What a compile reads besides the ops and the scratch document.
pub struct CompileEnv<'a> {
    /// The devices the ops may use.
    pub registry: &'a Registry,
    /// The conversation's aliases.
    pub aliases: &'a AliasMap,
    /// The drafts `draft:` ids name.
    pub drafts: &'a dyn DraftNotes,
    /// The library items `load_library_item` names.
    pub library: &'a dyn LibraryItems,
    /// The findings `apply_fix` names.
    pub findings: &'a dyn FindingSource,
}

/// What a compile touched, for the views to mark: keys and clip ids of the song (things the ops
/// created have no alias yet; the `$ref` table names them).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Touches {
    /// Tracks (instrument keys) the ops changed or made.
    pub tracks: BTreeSet<DeviceKey>,
    /// Devices the ops changed, made or removed.
    pub devices: BTreeSet<DeviceKey>,
    /// Clips the ops changed or made.
    pub clips: BTreeSet<ClipId>,
}

/// The result of a successful compile.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Compiled {
    /// The commands, in the order to apply them (a batch is one step).
    pub commands: Vec<Command>,
    /// What they touch.
    pub touches: Touches,
    /// Whether any op is destructive.
    pub destructive: bool,
    /// How many notes the ops write.
    pub notes: usize,
}

/// An op the model refused, or that cannot be compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    /// The position of the op in the list, from 0.
    pub index: usize,
    /// The op's name.
    pub op: &'static str,
    /// What is wrong, in a sentence the model can act on.
    pub message: String,
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "op {} ({}): {}", self.index + 1, self.op, self.message)
    }
}

impl std::error::Error for CompileError {}

/// Compiles `ops` against `scratch` (see the module documentation): the commands are applied to
/// it as they are made, so it ends in the state the ops describe. `refs` carries the `$refs`
/// of earlier compiles in and the new ones out.
///
/// # Errors
/// The first op that cannot be compiled, with a message; `scratch` is then partly changed and
/// must be thrown away.
pub fn compile_ops(
    scratch: &mut Document,
    env: &CompileEnv<'_>,
    ops: &[AssistOp],
    refs: &mut RefTable,
) -> Result<Compiled, CompileError> {
    let mut cx = Cx {
        doc: scratch,
        env,
        refs,
        out: Compiled::default(),
        made: BTreeSet::new(),
        drums: Vec::new(),
    };
    for (index, op) in ops.iter().enumerate() {
        cx.op(op).map_err(|message| CompileError {
            index,
            op: op.name(),
            message,
        })?;
        // A disconnect says for itself whether it cut a cable the song had.
        if !matches!(op, AssistOp::Disconnect { .. }) {
            cx.out.destructive |= op.is_destructive();
        }
    }
    cx.give_starter_kits().map_err(|message| CompileError {
        index: ops.len().saturating_sub(1),
        op: "create_instrument",
        message,
    })?;
    Ok(cx.out)
}

struct Cx<'a, 'e> {
    doc: &'a mut Document,
    env: &'a CompileEnv<'e>,
    refs: &'a mut RefTable,
    out: Compiled,
    /// The cables the ops of this compile made (a `disconnect` of one is not destructive).
    made: BTreeSet<Cable>,
    /// The Drum machines a `create_instrument` op made, for the starter kit.
    drums: Vec<DeviceKey>,
}

type R<T> = Result<T, String>;

fn model(e: ModelError) -> String {
    e.to_string()
}

fn finite(what: &str, v: f64) -> R<f64> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("{what} must be a number"))
    }
}

fn clean_name(what: &str, name: &str, max: usize) -> R<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("the {what} name is empty"));
    }
    if name.chars().any(char::is_control) {
        return Err(format!("the {what} name has control characters"));
    }
    if name.chars().count() > max {
        return Err(format!("the {what} name is longer than {max} characters"));
    }
    Ok(name.to_owned())
}

fn valid_ref(name: &str) -> bool {
    name.strip_prefix('$').is_some_and(|rest| {
        !rest.is_empty()
            && rest.len() <= 16
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

/// A library item's name as the name of a patch's sound: trimmed, without control characters, at
/// most [`MAX_PATCH_NAME_CHARS`] characters.
fn patch_label(item: &str) -> Option<String> {
    let cleaned: String = item
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_PATCH_NAME_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

impl Cx<'_, '_> {
    fn rack(&self) -> &RackDoc {
        self.doc.doc()
    }

    fn registry(&self) -> &Registry {
        self.env.registry
    }

    /// Applies one command to the scratch only (the caller keeps it for the output).
    fn scratch(&mut self, command: &Command) -> R<()> {
        self.doc
            .apply(command.clone(), self.env.registry)
            .map(drop)
            .map_err(model)
    }

    /// Applies one command to the scratch and keeps it for the output.
    fn apply(&mut self, command: Command) -> R<()> {
        self.doc
            .apply(command.clone(), self.env.registry)
            .map_err(model)?;
        self.out.commands.push(command);
        Ok(())
    }

    /// Applies several commands to the scratch in order and keeps them for the output (one
    /// after the other: applied as a trial they make one undo step anyway).
    fn apply_all(&mut self, commands: Vec<Command>) -> R<()> {
        for c in commands {
            self.apply(c)?;
        }
        Ok(())
    }

    /// A `$ref` an op wants to define must be well formed and not taken yet.
    fn check_ref(&self, name: Option<&str>) -> R<()> {
        let Some(name) = name else {
            return Ok(());
        };
        if !valid_ref(name) {
            return Err(format!(
                "`{name}` is not a valid ref (a `$` and up to 16 letters, digits or `_`)"
            ));
        }
        if self.refs.contains_key(name) {
            return Err(format!("the ref `{name}` is used twice"));
        }
        Ok(())
    }

    fn define(&mut self, name: Option<&str>, target: RefTarget) -> R<()> {
        self.check_ref(name)?;
        if let Some(name) = name {
            self.refs.insert(name.to_owned(), target);
        }
        Ok(())
    }

    // ---------------------------------------------------------------- naming things

    fn ref_target(&self, text: &str) -> R<&RefTarget> {
        self.refs.get(text).ok_or_else(|| {
            format!(
                "`{text}` is not made by an earlier op of this proposal (or an item it depends on)"
            )
        })
    }

    /// A track: `t3` or a `$ref` of an instrument.
    fn track(&self, text: &str) -> R<DeviceKey> {
        let key = if text.starts_with('$') {
            match self.ref_target(text)? {
                RefTarget::Device(k) => k.clone(),
                _ => return Err(format!("`{text}` is not a track")),
            }
        } else {
            self.env
                .aliases
                .track(text)
                .map_err(|e| e.to_string())?
                .clone()
        };
        if self.rack().song.track(&key).is_none() {
            return Err(format!("`{text}` has no track in the song now"));
        }
        Ok(key)
    }

    /// A device: `d12`, a track alias (its instrument) or a `$ref`.
    fn device(&self, text: &str) -> R<DeviceKey> {
        let key = if text.starts_with('$') {
            match self.ref_target(text)? {
                RefTarget::Device(k) => k.clone(),
                _ => return Err(format!("`{text}` is not a device")),
            }
        } else if text.starts_with('t') {
            self.env
                .aliases
                .track(text)
                .map_err(|e| e.to_string())?
                .clone()
        } else {
            self.env
                .aliases
                .device(text)
                .map_err(|e| e.to_string())?
                .clone()
        };
        if self.rack().device(&key).is_none() {
            return Err(format!("`{text}` is not in the song now"));
        }
        Ok(key)
    }

    /// A clip or a take: `c41` or a `$ref`.
    fn clip(&self, text: &str) -> R<ClipId> {
        let id = if text.starts_with('$') {
            match self.ref_target(text)? {
                RefTarget::Clip(id) => *id,
                _ => return Err(format!("`{text}` is not a clip")),
            }
        } else {
            self.env.aliases.clip(text).map_err(|e| e.to_string())?
        };
        if self.rack().song.clip_or_take(id).is_none() {
            return Err(format!("`{text}` is not in the song now"));
        }
        Ok(id)
    }

    /// A lane: `t3.l1` or a `$ref` of an `add_note_lane`; it must exist and play notes. A
    /// track (`t3`, or the `$ref` of an instrument) stands for its first note lane.
    fn note_lane(&self, text: &str) -> R<(DeviceKey, usize)> {
        let (key, index) = if text.starts_with('$') {
            match self.ref_target(text)? {
                RefTarget::Lane(k, i) => (k.clone(), *i),
                RefTarget::Device(k) if self.rack().song.track(k).is_some() => {
                    (k.clone(), self.first_note_lane(k, text)?)
                }
                _ => return Err(format!("`{text}` is not a lane")),
            }
        } else if let Ok(k) = self.env.aliases.track(text) {
            (k.clone(), self.first_note_lane(k, text)?)
        } else {
            let (k, i) = self.env.aliases.lane(text).map_err(|e| {
                format!(
                    "{e}: name a lane `t3.l1` (from the song summary), a track `t3` (its first                      note lane), or the `$ref` an earlier op of this proposal gave                      (`create_instrument` with \"ref\": \"$drums\", then \"lane\": \"$drums\")"
                )
            })?;
            (k.clone(), i)
        };
        let track = self
            .rack()
            .song
            .track(&key)
            .ok_or_else(|| format!("`{text}` has no track in the song now"))?;
        let lane = track.lanes.get(index).ok_or_else(|| {
            format!(
                "`{text}`: the track has {} lane{}",
                track.lanes.len(),
                if track.lanes.len() == 1 { "" } else { "s" }
            )
        })?;
        if !lane.kind.is_notes() {
            return Err(format!("`{text}` is not a note lane"));
        }
        Ok((key, index))
    }

    /// The index of the first note lane of `key`'s track (`text` names it in an error).
    fn first_note_lane(&self, key: &DeviceKey, text: &str) -> R<usize> {
        let track = self
            .rack()
            .song
            .track(key)
            .ok_or_else(|| format!("`{text}` has no track in the song now"))?;
        track
            .lanes
            .iter()
            .position(|l| l.kind.is_notes())
            .ok_or_else(|| format!("`{text}` has no note lane: add one with `add_note_lane`"))
    }

    // ---------------------------------------------------------------- time and notes

    fn bar_start(&self, bar: u32) -> R<i64> {
        if bar == 0 || bar > MAX_BAR {
            return Err(format!(
                "bar {bar} is outside 1..={MAX_BAR} (bars count from 1)"
            ));
        }
        Ok(self.rack().song.meter_table().map().bar_start(bar))
    }

    /// The notes of a source, as specs.
    fn note_specs(&self, source: &NotesSource) -> R<Vec<NoteSpec>> {
        match source {
            NotesSource::Inline(notes) => Ok(notes.clone()),
            NotesSource::Draft(id) => self
                .env
                .drafts
                .draft(id)
                .map(<[NoteSpec]>::to_vec)
                .ok_or_else(|| {
                    format!("`{id}` is not a draft of this conversation: call a generator first (`gen_drums`, `gen_bassline`, `gen_chords`, `gen_arp`, `gen_melody`) and use the draft id it returns, or give the notes as a list")
                }),
        }
    }

    /// Notes as model notes inside a clip whose content runs `offset..offset + length` ticks.
    fn notes(&self, source: &NotesSource, offset: i64, length: i64) -> R<Vec<Note>> {
        let specs = self.note_specs(source)?;
        let mut notes = Vec::with_capacity(specs.len());
        for (i, s) in specs.iter().enumerate() {
            let at = |m: &str| format!("note {}: {m}", i + 1);
            let start = finite("start", s.start).map_err(|m| at(&m))?;
            let len = finite("len", s.len).map_err(|m| at(&m))?;
            if start < 0.0 {
                return Err(at("start is before the clip (beats count from 0)"));
            }
            if len <= 0.0 {
                return Err(at("len must be above 0"));
            }
            if !(1..=127).contains(&s.vel) {
                return Err(at("vel must be 1..=127"));
            }
            let key = s.key.key().map_err(|m| at(&m))?;
            let tick = (start * PPQ as f64).round() as i64;
            if tick >= length {
                return Err(at("starts after the end of the clip"));
            }
            let end = ((start + len) * PPQ as f64).round() as i64;
            let end = end.min(length);
            notes.push(Note::new(
                offset + tick,
                (end - tick).max(1),
                key,
                f32::from(s.vel) / 127.0,
            ));
        }
        notes.sort_by_key(|n| (n.tick, n.key));
        Ok(notes)
    }

    fn note_clip(start: i64, length: i64, notes: Vec<Note>, name: Option<String>) -> Clip {
        Clip {
            id: ClipId(0),
            start,
            length,
            offset: 0,
            loop_length: None,
            muted: false,
            name,
            color: None,
            grid: None,
            scale: None,
            follow_song_key: true,
            pattern_offset: 0,
            controllers: Vec::new(),
            param_lanes: Vec::new(),
            midi: Default::default(),
            groove: None,
            content: ClipContent::Notes(NoteList::from(notes)),
        }
    }

    fn touch_track(&mut self, key: &DeviceKey) {
        self.out.touches.tracks.insert(key.clone());
    }

    fn touch_clip(&mut self, id: ClipId) {
        self.out.touches.clips.insert(id);
    }

    // ---------------------------------------------------------------- the ops

    fn op(&mut self, op: &AssistOp) -> R<()> {
        self.out.notes += op.inline_notes();
        if let Some(id) = op.draft() {
            self.out.notes += self.env.drafts.draft(id).map_or(0, <[NoteSpec]>::len);
        }
        match op {
            AssistOp::CreateInstrument {
                type_id,
                name,
                reference,
            } => {
                let key = self.create_instrument(type_id, name.as_deref(), reference.as_deref())?;
                if type_id == crate::rumble::DRUM_MACHINE_TYPE {
                    self.drums.push(key);
                }
                Ok(())
            }
            AssistOp::AddDevice {
                type_id,
                track,
                after,
                master,
                name,
                reference,
            } => self
                .add_device(
                    type_id,
                    track.as_deref(),
                    after.as_deref(),
                    *master,
                    name.as_deref(),
                    reference.as_deref(),
                )
                .map(drop),
            AssistOp::RemoveDevice { device } => self.remove_device(device),
            AssistOp::SetParam {
                device,
                param,
                value,
            } => self.set_param(device, param, *value),
            AssistOp::SetTempo { bpm } => {
                let bpm = finite("bpm", *bpm)?;
                self.apply(Command::SetTempo(bpm))
            }
            AssistOp::SetSongEnd { bar } => {
                let end = self.bar_start(bar.saturating_add(1))?;
                self.apply(Command::Song(SongCommand::SetSongEnd(end)))
            }
            AssistOp::SetKey { root, scale } => self.set_key(root, scale),
            AssistOp::WriteChords { chords, mode } => self.write_chords(chords, *mode),
            AssistOp::AddMarker { bar, name } => self.add_marker(*bar, name),
            AssistOp::AddSection {
                name,
                from_bar,
                to_bar,
            } => self.add_section(name, *from_bar, *to_bar),
            AssistOp::AddNoteLane {
                track,
                name,
                reference,
            } => self.add_note_lane(track, name, reference.as_deref()),
            AssistOp::AddClip {
                lane,
                start_bar,
                bars,
                notes,
                name,
                reference,
            } => self.add_clip(
                lane,
                *start_bar,
                *bars,
                notes,
                name.as_deref(),
                reference.as_deref(),
            ),
            AssistOp::WriteNotes { clip, notes, mode } => self.write_notes(clip, notes, *mode),
            AssistOp::NoteTool { clip, tool } => self.note_tool(clip, tool),
            AssistOp::MoveClip { clip, start_bar } => self.move_clip(clip, *start_bar),
            AssistOp::DuplicateClip {
                clip,
                start_bar,
                reference,
            } => self.duplicate_clip(clip, *start_bar, reference.as_deref()),
            AssistOp::DeleteClip { clip } => self.delete_clip(clip),
            AssistOp::AddTake {
                clip,
                notes,
                name,
                reference,
            } => self.add_take(clip, notes, name.as_deref(), reference.as_deref()),
            AssistOp::SetMix {
                track,
                fader_db,
                pan,
                mute,
                solo,
                send,
            } => self.set_mix(track, *fader_db, *pan, *mute, *solo, send.as_ref()),
            AssistOp::LoadLibraryItem(load) => self.load_library_item(load),
            AssistOp::RunCommand {
                id,
                args,
                reference,
            } => self.run_command(id, args, reference.as_deref()),
            AssistOp::Connect { from, to } => self.connect(from, to),
            AssistOp::Disconnect { to, from } => self.disconnect(to, from.as_ref()),
            AssistOp::CreateBus {
                name,
                tracks,
                reference,
            } => self.create_bus(name, tracks, reference.as_deref()),
            AssistOp::RouteToBus { strip, bus } => self.route_to_bus(strip, bus),
            AssistOp::AddReturn {
                type_id,
                name,
                reference,
            } => self.add_return(type_id, name.as_deref(), reference.as_deref()),
            AssistOp::Sidechain {
                effect,
                source,
                pre_fader,
            } => self.sidechain(effect, source, *pre_fader),
            AssistOp::CopyRange {
                from_bar,
                to_bar,
                at_bar,
                tracks,
            } => self.copy_range(*from_bar, *to_bar, *at_bar, tracks),
            AssistOp::MoveRange {
                from_bar,
                to_bar,
                at_bar,
                tracks,
            } => self.move_range(*from_bar, *to_bar, *at_bar, tracks),
            AssistOp::InsertBars { at_bar, count } => self.insert_bars(*at_bar, *count),
            AssistOp::DeleteBars { from_bar, to_bar } => self.delete_bars(*from_bar, *to_bar),
            AssistOp::DuplicateSection {
                section,
                at_bar,
                name,
                tracks,
            } => self.duplicate_section(section, *at_bar, name.as_deref(), tracks),
            AssistOp::ApplyFix(fix) => self.apply_fix(fix),
        }
    }

    /// The descriptor of a built-in type of one of `kinds`.
    fn built_in(&self, type_id: &str, kinds: &[DeviceKind], what: &str) -> R<()> {
        let reg = self.registry();
        let desc = reg
            .descriptor(type_id)
            .ok_or_else(|| format!("`{type_id}` is not a device type"))?;
        if reg.is_plugin(type_id) {
            return Err(format!(
                "`{type_id}` is a plugin: the assistant adds built-in devices only"
            ));
        }
        if console::is_console_type(type_id) || !kinds.contains(&desc.kind) {
            return Err(format!("`{type_id}` is not {what}"));
        }
        Ok(())
    }

    fn create_instrument(
        &mut self,
        type_id: &str,
        name: Option<&str>,
        reference: Option<&str>,
    ) -> R<DeviceKey> {
        self.built_in(type_id, &[DeviceKind::Instrument], "a built-in instrument")?;
        let name = name
            .map(|n| clean_name("device", n, MAX_DEVICE_NAME))
            .transpose()?;
        self.check_ref(reference)?;
        let key = rules::generate_key(self.rack(), type_id);
        let mut commands = vec![Command::Workflow(WorkflowCommand::CreateInstrument {
            index: usize::MAX,
            source: CreateSource::Type(type_id.to_owned()),
            key: Some(key.clone()),
            options: CreateOptions {
                route: true,
                skip_track: false,
                disarm: Vec::new(),
            },
        })];
        self.scratch(&commands[0])?;
        // The assistant never arms a track: that decides where the live keyboard plays.
        let armed = self
            .rack()
            .song
            .track(&key)
            .filter(|t| t.armed)
            .map(|t| (t.muted, t.solo));
        if let Some((muted, solo)) = armed {
            let disarm = Command::Song(SongCommand::SetTrackFlags {
                device: key.clone(),
                muted,
                solo,
                armed: false,
            });
            self.scratch(&disarm)?;
            commands.push(disarm);
        }
        if let Some(n) = name {
            let rename = Command::Rename {
                key: key.clone(),
                name: n,
            };
            self.scratch(&rename)?;
            commands.push(rename);
        }
        self.out.commands.extend(commands);
        self.define(reference, RefTarget::Device(key.clone()))?;
        self.out.touches.devices.insert(key.clone());
        if self.rack().song.track(&key).is_some() {
            self.touch_track(&key);
        }
        Ok(key)
    }

    /// A Drum machine this proposal made plays the starter kit, as when the user creates one,
    /// unless the proposal gave it pads of its own (a module on a pad or a sample): those win.
    /// The kit commands follow the ops, so they are in the same step and the preview shows them.
    fn give_starter_kits(&mut self) -> R<()> {
        for key in std::mem::take(&mut self.drums) {
            let Some(dev) = self.rack().device(&key) else {
                continue;
            };
            if !dev.zones.is_empty() || dev.params.keys().any(|k| k.ends_with(".module")) {
                continue;
            }
            let batch = crate::drum_starter::starter_kit_params()
                .into_iter()
                .map(|(param, value)| Command::SetParam {
                    key: key.clone(),
                    param,
                    value,
                    merge: None,
                })
                .collect();
            self.apply(Command::Batch(batch))?;
        }
        Ok(())
    }

    fn add_device(
        &mut self,
        type_id: &str,
        track: Option<&str>,
        after: Option<&str>,
        master: bool,
        name: Option<&str>,
        reference: Option<&str>,
    ) -> R<DeviceKey> {
        self.built_in(
            type_id,
            &[DeviceKind::Effect, DeviceKind::Utility],
            "a built-in effect",
        )?;
        if usize::from(track.is_some()) + usize::from(after.is_some()) + usize::from(master) != 1 {
            return Err("name exactly one place: `track`, `after` or `master`".to_owned());
        }
        let name = name
            .map(|n| clean_name("device", n, MAX_DEVICE_NAME))
            .transpose()?;
        self.check_ref(reference)?;
        let (strip, slot) = if let Some(t) = track {
            let key = self.track(t)?;
            let channel = self
                .rack()
                .console
                .channel_of(&key)
                .map(|c| c.channel.clone())
                .ok_or_else(|| format!("`{t}` has no mixer channel to put an effect on"))?;
            let n = console_insert::insert_chain(self.rack(), self.registry(), &channel).len();
            self.touch_track(&key);
            (channel, n)
        } else if master {
            let strip = self
                .rack()
                .console
                .master
                .clone()
                .ok_or_else(|| "the song has no master section yet".to_owned())?;
            let n = console_insert::insert_chain(self.rack(), self.registry(), &strip).len();
            (strip, n)
        } else {
            let text = after.unwrap_or_default();
            let key = self.device(text)?;
            let strip = console_insert::insert_owner(self.rack(), self.registry(), &key)
                .ok_or_else(|| format!("`{text}` is not on an insert chain"))?;
            let at = console_insert::insert_chain(self.rack(), self.registry(), &strip)
                .iter()
                .position(|k| *k == key)
                .map_or(0, |p| p + 1);
            (strip, at)
        };
        let before: BTreeSet<DeviceKey> =
            self.rack().devices.iter().map(|d| d.key.clone()).collect();
        let mut commands = vec![Command::Console(ConsoleCommand::AddInsert {
            channel: strip.clone(),
            slot,
            effect: InsertEffect::New {
                type_id: type_id.to_owned(),
            },
        })];
        // The new device's key is known only once it exists; the rename waits for it.
        self.scratch(&commands[0])?;
        let key = self
            .rack()
            .devices
            .iter()
            .map(|d| &d.key)
            .find(|k| !before.contains(*k))
            .cloned()
            .ok_or_else(|| "the effect was not added".to_owned())?;
        if !console_insert::insert_chain(self.rack(), self.registry(), &strip).contains(&key) {
            return Err("the effect could not be put on the insert chain".to_owned());
        }
        if let Some(n) = name {
            let rename = Command::Rename {
                key: key.clone(),
                name: n,
            };
            self.scratch(&rename)?;
            commands.push(rename);
        }
        self.out.commands.extend(commands);
        self.define(reference, RefTarget::Device(key.clone()))?;
        self.out.touches.devices.insert(key.clone());
        self.out.touches.devices.insert(strip);
        Ok(key)
    }

    fn remove_device(&mut self, device: &str) -> R<()> {
        let key = self.device(device)?;
        let type_id = &self
            .rack()
            .device(&key)
            .map(|d| d.type_id.clone())
            .unwrap_or_default();
        if console::is_console_type(type_id) {
            return Err(format!(
                "`{device}` is a mixer strip: remove the track's instrument instead"
            ));
        }
        let was_track = self.rack().song.track(&key).is_some();
        self.apply(Command::RemoveDevice { key: key.clone() })?;
        self.out.touches.devices.insert(key.clone());
        if was_track {
            self.touch_track(&key);
        }
        Ok(())
    }

    fn set_param(&mut self, device: &str, param: &str, value: f64) -> R<()> {
        let key = self.device(device)?;
        let value = finite("value", value)?;
        let dev = self
            .rack()
            .device(&key)
            .ok_or_else(|| format!("`{device}` is not in the song now"))?;
        let desc = self
            .registry()
            .descriptor(&dev.type_id)
            .ok_or_else(|| format!("`{device}` has no parameters the app knows"))?;
        let want = param.trim();
        let visible = || {
            desc.params
                .iter()
                .filter(|p| !console::is_hidden_param(p.key))
        };
        let found = match visible().find(|p| p.key == want) {
            Some(p) => p,
            None => {
                let named: Vec<_> = visible()
                    .filter(|p| p.name.eq_ignore_ascii_case(want))
                    .collect();
                match named.as_slice() {
                    [one] => *one,
                    [] => {
                        return Err(format!(
                            "`{device}` has no parameter `{param}` (use the key or the exact name; `find_params` lists them)"
                        ));
                    }
                    several => {
                        let keys: Vec<&str> = several.iter().map(|p| p.key).collect();
                        return Err(format!(
                            "`{param}` names several parameters of `{device}`: use one of the keys {}",
                            keys.join(", ")
                        ));
                    }
                }
            }
        };
        let (min, max) = (f64::from(found.min), f64::from(found.max));
        if value < min - 1e-6 || value > max + 1e-6 {
            return Err(format!(
                "{value} is outside {min}..{max} for `{}` ({})",
                found.name, found.key
            ));
        }
        self.apply(Command::SetParam {
            key: key.clone(),
            param: found.key.to_owned(),
            value: value as f32,
            merge: None,
        })?;
        self.out.touches.devices.insert(key);
        Ok(())
    }

    fn set_key(&mut self, root: &str, scale: &str) -> R<()> {
        let pc = pitch_class(root).ok_or_else(|| {
            format!("`{root}` is not a note name (A, F#, Bb): the key's root goes here, the scale in `scale`")
        })?;
        let kind = ScaleKind::ALL
            .into_iter()
            .filter(|k| *k != ScaleKind::Chromatic)
            .find(|k| k.id() == scale.trim())
            .ok_or_else(|| {
                let ids: Vec<&str> = ScaleKind::ALL
                    .into_iter()
                    .filter(|k| *k != ScaleKind::Chromatic)
                    .map(ScaleKind::id)
                    .collect();
                format!("`{scale}` is not a scale id; use one of {}", ids.join(", "))
            })?;
        let harmony = self
            .rack()
            .song
            .harmony
            .with_key(Some(Key::new(pc, kind)))?;
        self.apply(Command::Song(SongCommand::SetHarmony(harmony)))
    }

    fn write_chords(&mut self, chords: &[ChordSpec], mode: WriteMode) -> R<()> {
        if chords.is_empty() {
            return Err("there are no chords to write".to_owned());
        }
        let table = self.rack().song.meter_table();
        let meter = table.map();
        // (tick, spec index) sorted by time, so a missing length can run to the next chord.
        let mut starts: Vec<(i64, usize)> = Vec::with_capacity(chords.len());
        for (i, c) in chords.iter().enumerate() {
            let at = |m: String| format!("chord {}: {m}", i + 1);
            if c.bar == 0 || c.bar > MAX_BAR {
                return Err(at(format!("bar {} is outside 1..={MAX_BAR}", c.bar)));
            }
            let (num, _) = meter.meter_at(meter.bar_start(c.bar));
            if c.beat == 0 || c.beat > u32::from(num) {
                return Err(at(format!(
                    "beat {} is outside 1..={num} (bar {} has {num} beats)",
                    c.beat, c.bar
                )));
            }
            starts.push((meter.from_bbt((c.bar, c.beat, 0)), i));
        }
        starts.sort_unstable();
        if starts.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err("two chords start at the same place".to_owned());
        }
        let mut found = Vec::with_capacity(chords.len());
        for (n, &(tick, i)) in starts.iter().enumerate() {
            let c = &chords[i];
            let at = |m: String| format!("chord {}: {m}", i + 1);
            let sym = parse_chord(&c.symbol).map_err(|e| at(format!("`{}`: {e}", c.symbol)))?;
            let length = match c.beats {
                Some(beats) => {
                    let beats = finite("beats", beats).map_err(at)?;
                    if beats <= 0.0 {
                        return Err(at("beats must be above 0".to_owned()));
                    }
                    (beats * meter.beat_ticks_at(tick) as f64).round() as i64
                }
                None => {
                    starts
                        .get(n + 1)
                        .map_or_else(|| meter.next_bar_line(tick), |s| s.0)
                        - tick
                }
            };
            if length <= 0 {
                return Err(at("is too short".to_owned()));
            }
            let mut event = ChordEvent::new(tick, length, sym.root, sym.quality);
            event.bass = sym.bass;
            found.push(event);
        }
        for w in found.windows(2) {
            if w[0].end() > w[1].tick {
                return Err(format!(
                    "the chord at bar {} runs into the next one; shorten its `beats`",
                    meter.bar_at(w[0].tick)
                ));
            }
        }
        let from = found.first().map_or(0, |c| c.tick);
        let to = found.last().map_or(0, ChordEvent::end);
        let harmony = self.rack().song.harmony.with_chords_in_range(
            (from, to),
            &found,
            mode == WriteMode::Merge,
        )?;
        self.apply(Command::Song(SongCommand::SetHarmony(harmony)))
    }

    fn add_marker(&mut self, bar: u32, name: &str) -> R<()> {
        let tick = self.bar_start(bar)?;
        let name = clean_name("marker", name, MAX_MARKER_NAME)?;
        let song = &self.rack().song;
        let mut markers = song.markers.clone();
        markers.push(Marker {
            id: song.next_marker_id(),
            tick,
            name,
            color: None,
        });
        markers.sort_by_key(|m| (m.tick, m.id));
        self.apply(Command::Song(SongCommand::SetMarkers(markers)))
    }

    fn add_section(&mut self, name: &str, from_bar: u32, to_bar: u32) -> R<()> {
        if to_bar < from_bar {
            return Err(format!(
                "the section ends at bar {to_bar}, before it starts at bar {from_bar}"
            ));
        }
        let start = self.bar_start(from_bar)?;
        let end = self.bar_start(to_bar.saturating_add(1).min(MAX_BAR + 1))?;
        let name = clean_name("section", name, MAX_MARKER_NAME)?;
        let song = &self.rack().song;
        let mut ranges = song.ranges.clone();
        ranges.push(RangeMarker {
            id: song.next_range_id(),
            start,
            end,
            name,
            color: None,
        });
        ranges.sort_by_key(|r| (r.start, r.id));
        self.apply(Command::Song(SongCommand::SetRanges(ranges)))
    }

    fn add_note_lane(&mut self, track: &str, name: &str, reference: Option<&str>) -> R<()> {
        let key = self.track(track)?;
        self.check_ref(reference)?;
        let text = name.trim();
        let text = text.strip_prefix("AI:").map_or(text, str::trim_start);
        let full = clean_name("lane", &format!("{AI_PREFIX}{text}"), MAX_LANE_NAME_CHARS)?;
        if text.is_empty() {
            return Err("the lane needs a name after `AI:`".to_owned());
        }
        let before = self
            .rack()
            .song
            .track(&key)
            .map_or(0, |t| t.lanes.iter().filter(|l| l.kind.is_notes()).count());
        self.apply(Command::Song(SongCommand::AddNoteLane {
            device: key.clone(),
            name: Some(full.clone()),
        }))?;
        let lanes = &self
            .rack()
            .song
            .track(&key)
            .ok_or_else(|| "the track is gone".to_owned())?
            .lanes;
        let index = if lanes
            .get(before)
            .is_some_and(|l| l.name.as_deref() == Some(&full))
        {
            before
        } else {
            lanes
                .iter()
                .rposition(|l| l.name.as_deref() == Some(&full))
                .ok_or_else(|| "the lane was not added".to_owned())?
        };
        self.define(reference, RefTarget::Lane(key.clone(), index))?;
        self.touch_track(&key);
        Ok(())
    }

    fn clip_span(&self, start_bar: u32, bars: u32) -> R<(i64, i64)> {
        if bars == 0 || bars > MAX_CLIP_BARS {
            return Err(format!("`bars` must be 1..={MAX_CLIP_BARS}"));
        }
        let start = self.bar_start(start_bar)?;
        let end = self.bar_start(start_bar.saturating_add(bars).min(MAX_BAR + 1))?;
        Ok((start, end - start))
    }

    fn add_clip(
        &mut self,
        lane: &str,
        start_bar: u32,
        bars: u32,
        notes: &NotesSource,
        name: Option<&str>,
        reference: Option<&str>,
    ) -> R<()> {
        let (key, index) = self.note_lane(lane)?;
        self.check_ref(reference)?;
        let (start, length) = self.clip_span(start_bar, bars)?;
        let notes = self.notes(notes, 0, length)?;
        let name = name
            .map(|n| clean_name("clip", n, MAX_CLIP_NAME_CHARS))
            .transpose()?;
        if let Some(n) = &name
            && !clip_name_ok(n)
        {
            return Err("the clip name is not allowed".to_owned());
        }
        self.apply(Command::Song(SongCommand::AddClip {
            device: key.clone(),
            lane: index,
            clip: Self::note_clip(start, length, notes, name),
        }))?;
        let id = self
            .doc
            .last_clip_id()
            .ok_or_else(|| "the clip was not added".to_owned())?;
        self.define(reference, RefTarget::Clip(id))?;
        self.touch_clip(id);
        self.touch_track(&key);
        Ok(())
    }

    // ---------------------------------------------------------------- the library

    /// `apply_fix`: the fix of a finding, built by the same code as its button on the song as the
    /// earlier ops left it, and applied like any other commands (so a fix the song no longer
    /// takes is a sentence for the model, and the card of a proposal that waited is stale).
    fn apply_fix(&mut self, fix: &ApplyFix) -> R<()> {
        let options = fix.options.unwrap_or_default();
        let plan =
            self.env
                .findings
                .fix(&fix.finding, self.doc.doc(), self.env.registry, options)?;
        if plan.commands.is_empty() {
            return Err(format!("nothing to apply: {}", plan.message));
        }
        for command in plan.commands {
            let mut devices = BTreeSet::new();
            command_devices(&command, &mut devices);
            self.apply(command).map_err(|e| {
                format!(
                    "the fix of `{}` no longer applies to the song ({e}): run the analysis again",
                    fix.finding
                )
            })?;
            self.out.touches.devices.extend(devices);
        }
        self.out.destructive |= plan.destructive;
        Ok(())
    }

    /// `load_library_item`: what the browser does with the item when the user double-clicks it
    /// or drops it where the op says (see [`LibraryLoad`]).
    fn load_library_item(&mut self, a: &LibraryLoad) -> R<()> {
        let content = self.env.library.content(a.item.trim())?;
        match content {
            LibraryContent::Patch { name, snapshot } => self.load_patch(a, &name, *snapshot),
            LibraryContent::Clip { name, clip } => self.load_clip_item(a, &name, *clip),
        }
    }

    fn load_patch(&mut self, a: &LibraryLoad, item: &str, mut snapshot: DeviceSnapshot) -> R<()> {
        if a.lane.is_some() || a.start_bar.is_some() {
            return Err(
                "`lane` and `start_bar` are for clips: a patch goes onto a `device`, or makes a new device"
                    .to_owned(),
            );
        }
        let type_id = match snapshot.single_device() {
            Some(d) => d.type_id.clone(),
            None => {
                return Err(
                    "this item holds several devices: the assistant loads patches of one device; tell the user to load it from the library"
                        .to_owned(),
                );
            }
        };
        if type_id == CONTAINER_TYPE {
            return Err(
                "this item is a container: the assistant does not load containers; tell the user to load it from the library"
                    .to_owned(),
            );
        }
        if self.registry().is_plugin(&type_id) || self.registry().descriptor(&type_id).is_none() {
            return Err(format!(
                "this patch is for a plugin or a device this app does not have ({type_id}): the assistant loads patches of built-in devices only"
            ));
        }
        if let Some(h) = snapshot
            .required_assets()
            .into_iter()
            .find(|h| !self.rack().assets.contains_key(h))
        {
            return Err(format!(
                "this patch uses audio files that are not in the song (asset {h}): the assistant cannot place audio; tell the user to load it from the library"
            ));
        }
        if snapshot.devices[0].patch_name.is_empty()
            && let Some(label) = patch_label(item)
        {
            snapshot.devices[0].patch_name = label;
        }
        let key = if let Some(text) = a.device.as_deref() {
            if a.track.is_some()
                || a.after.is_some()
                || a.master
                || a.name.is_some()
                || a.reference.is_some()
            {
                return Err(
                    "`device` replaces the sound of a device in place: `track`, `after`, `master`, `name` and `ref` are for a new device"
                        .to_owned(),
                );
            }
            self.device(text)?
        } else {
            let kind = self
                .registry()
                .descriptor(&type_id)
                .map(|d| d.kind)
                .ok_or_else(|| format!("`{type_id}` is not a device type"))?;
            if kind == DeviceKind::Instrument {
                if a.track.is_some() || a.after.is_some() || a.master {
                    return Err(
                        "an instrument patch makes its own track: leave out `track`, `after` and `master`"
                            .to_owned(),
                    );
                }
                self.create_instrument(&type_id, a.name.as_deref(), a.reference.as_deref())?
            } else {
                self.add_device(
                    &type_id,
                    a.track.as_deref(),
                    a.after.as_deref(),
                    a.master,
                    a.name.as_deref(),
                    a.reference.as_deref(),
                )?
            }
        };
        self.apply(Command::Workflow(WorkflowCommand::ApplyPatch {
            device: key.clone(),
            snapshot,
        }))?;
        self.out.touches.devices.insert(key.clone());
        if self.rack().song.track(&key).is_some() {
            self.touch_track(&key);
        }
        Ok(())
    }

    fn load_clip_item(&mut self, a: &LibraryLoad, item: &str, mut clip: Clip) -> R<()> {
        if a.device.is_some() || a.track.is_some() || a.after.is_some() || a.master {
            return Err(
                "a clip goes on a note `lane` at a `start_bar`: `device`, `track`, `after` and `master` are for patches"
                    .to_owned(),
            );
        }
        let (Some(lane), Some(bar)) = (a.lane.as_deref(), a.start_bar) else {
            return Err("a clip needs `lane` (a note lane) and `start_bar`".to_owned());
        };
        let (key, index) = self.note_lane(lane)?;
        self.check_ref(a.reference.as_deref())?;
        let at = self.bar_start(bar)?;
        let ClipContent::Notes(list) = &clip.content else {
            return Err("this item is not a note clip".to_owned());
        };
        let count = list.len();
        let name = match a.name.as_deref() {
            Some(n) => {
                let n = clean_name("clip", n, MAX_CLIP_NAME_CHARS)?;
                if !clip_name_ok(&n) {
                    return Err("the clip name is not allowed".to_owned());
                }
                Some(n)
            }
            None => clip
                .name
                .clone()
                .or_else(|| Some(item.chars().take(MAX_CLIP_NAME_CHARS).collect::<String>()))
                .filter(|n| clip_name_ok(n)),
        };
        clip.name = name;
        clip.id = ClipId(0);
        clip.start = 0;
        let length = clip.length;
        let clips = ClipSnapshot {
            entries: vec![ClipEntry {
                plain: Default::default(),
                device: key.clone(),
                lane: LaneKind::Notes,
                note_lane: index,
                clip,
            }],
            origin: 0,
            span: length,
            assets: BTreeMap::new(),
        };
        self.apply(Command::Workflow(WorkflowCommand::PasteClips {
            track: Some(key.clone()),
            lane: Some(index),
            at_tick: at,
            clips,
        }))?;
        let id = self
            .doc
            .last_clip_id()
            .ok_or_else(|| "the clip was not added".to_owned())?;
        self.define(a.reference.as_deref(), RefTarget::Clip(id))?;
        self.touch_clip(id);
        self.touch_track(&key);
        self.out.notes += count;
        Ok(())
    }

    /// The track and the clip of an id that holds notes.
    fn note_clip_of(&self, id: ClipId, text: &str) -> R<(DeviceKey, Clip)> {
        let (track, clip) = self
            .rack()
            .song
            .clip_or_take(id)
            .ok_or_else(|| format!("`{text}` is not in the song now"))?;
        if !matches!(clip.content, ClipContent::Notes(_)) {
            return Err(format!("`{text}` is not a note clip"));
        }
        Ok((track.device.clone(), clip.clone()))
    }

    fn write_notes(&mut self, clip: &str, source: &NotesSource, mode: WriteMode) -> R<()> {
        let id = self.clip(clip)?;
        let (track, existing) = self.note_clip_of(id, clip)?;
        let new = self.notes(source, existing.offset, existing.length)?;
        let mut all = match (&existing.content, mode) {
            (ClipContent::Notes(old), WriteMode::Merge) => old.to_vec(),
            _ => Vec::new(),
        };
        all.extend(new);
        all.sort_by_key(|n| (n.tick, n.key));
        self.apply(Command::Song(SongCommand::SetClipContent {
            id,
            content: ClipContent::Notes(NoteList::from(all)),
            merge: None,
        }))?;
        self.touch_clip(id);
        self.touch_track(&track);
        Ok(())
    }

    fn note_tool(&mut self, clip: &str, tool: &ToolSpec) -> R<()> {
        let id = self.clip(clip)?;
        let (track, _) = self.note_clip_of(id, clip)?;
        let vel = |v: u8| -> R<f32> {
            if (1..=127).contains(&v) {
                Ok(f32::from(v) / 127.0)
            } else {
                Err("velocity must be 1..=127".to_owned())
            }
        };
        let ticks = |what: &str, beats: f64| -> R<i64> {
            Ok((finite(what, beats)? * PPQ as f64).round() as i64)
        };
        let unit = |what: &str, v: f64| -> R<f32> { Ok(finite(what, v)? as f32) };
        let command = match tool {
            ToolSpec::Quantize {
                grid_beats,
                strength,
                swing,
                humanize_time,
                humanize_velocity,
                seed,
            } => {
                let params = crate::groove::QuantizeParams {
                    grid: ticks("grid_beats", *grid_beats)?,
                    strength: unit("strength", *strength)?,
                    swing: *swing,
                    humanize_time: unit("humanize_time", *humanize_time)?,
                    humanize_velocity: unit("humanize_velocity", *humanize_velocity)?,
                    seed: *seed,
                    ..Default::default()
                };
                params.validate()?;
                SongCommand::ApplyQuantize {
                    clips: vec![id],
                    quantize: params,
                }
            }
            other => {
                let tool = match other {
                    ToolSpec::SetVelocity { vel: v } => NoteTool::SetVelocity(vel(*v)?),
                    ToolSpec::ScaleVelocity { factor } => {
                        NoteTool::ScaleVelocity(unit("factor", *factor)?)
                    }
                    ToolSpec::RampVelocity { start, end } => NoteTool::RampVelocity {
                        start: start.map(vel).transpose()?,
                        end: end.map(vel).transpose()?,
                    },
                    ToolSpec::RandomizeVelocity { amount, seed } => NoteTool::RandomizeVelocity {
                        amount: unit("amount", *amount)?,
                        seed: *seed,
                    },
                    ToolSpec::AlterNotes { chance, seed } => NoteTool::AlterNotes {
                        chance: unit("chance", *chance)?,
                        seed: *seed,
                    },
                    ToolSpec::RandomizePitch { range, seed } => NoteTool::RandomizePitch {
                        range: *range,
                        seed: *seed,
                    },
                    ToolSpec::SetPitch { key } => NoteTool::SetPitch(key.key()?),
                    ToolSpec::Transpose { semitones } => NoteTool::Transpose(*semitones),
                    ToolSpec::Legato { overlap_beats } => NoteTool::Legato {
                        overlap: ticks("overlap_beats", *overlap_beats)?,
                    },
                    ToolSpec::QuantizeLength {
                        grid_beats,
                        strength,
                    } => NoteTool::QuantizeLength {
                        grid: ticks("grid_beats", *grid_beats)?,
                        strength: unit("strength", *strength)?,
                    },
                    ToolSpec::Quantize { .. } => unreachable!("handled above"),
                };
                tool.validate()?;
                SongCommand::ApplyNoteTool {
                    clips: vec![id],
                    selection: None,
                    tool,
                }
            }
        };
        self.apply(Command::Song(command))?;
        self.touch_clip(id);
        self.touch_track(&track);
        Ok(())
    }

    /// A clip that sits on a lane (not a take), with its track and lane.
    fn lane_clip(&self, id: ClipId, text: &str) -> R<(DeviceKey, usize, Clip)> {
        let (track, lane, clip) = self.rack().song.clip(id).ok_or_else(|| {
            format!("`{text}` is a take or a launcher clip, not a clip of a lane")
        })?;
        Ok((track.device.clone(), lane, clip.clone()))
    }

    fn move_clip(&mut self, clip: &str, start_bar: u32) -> R<()> {
        let id = self.clip(clip)?;
        let (track, _, c) = self.lane_clip(id, clip)?;
        let start = self.bar_start(start_bar)?;
        self.apply(Command::Song(SongCommand::SetClipGeometry {
            id,
            start,
            length: c.length,
            offset: c.offset,
            loop_length: c.loop_length,
            muted: c.muted,
            merge: None,
        }))?;
        self.touch_clip(id);
        self.touch_track(&track);
        Ok(())
    }

    fn duplicate_clip(&mut self, clip: &str, start_bar: u32, reference: Option<&str>) -> R<()> {
        let id = self.clip(clip)?;
        let (track, _, _) = self.lane_clip(id, clip)?;
        self.check_ref(reference)?;
        let start = self.bar_start(start_bar)?;
        self.apply(Command::Song(SongCommand::DuplicateClip { id, start }))?;
        let copy = self
            .doc
            .last_clip_id()
            .ok_or_else(|| "the copy was not made".to_owned())?;
        self.define(reference, RefTarget::Clip(copy))?;
        self.touch_clip(copy);
        self.touch_track(&track);
        Ok(())
    }

    fn delete_clip(&mut self, clip: &str) -> R<()> {
        let id = self.clip(clip)?;
        let (track, _, _) = self.lane_clip(id, clip)?;
        self.apply(Command::Song(SongCommand::RemoveClip { id }))?;
        self.touch_clip(id);
        self.touch_track(&track);
        Ok(())
    }

    fn add_take(
        &mut self,
        clip: &str,
        source: &NotesSource,
        name: Option<&str>,
        reference: Option<&str>,
    ) -> R<()> {
        let id = self.clip(clip)?;
        let (track, existing) = self.note_clip_of(id, clip)?;
        self.check_ref(reference)?;
        let name = name
            .map(|n| clean_name("clip", n, MAX_CLIP_NAME_CHARS))
            .transpose()?;
        let notes = self.notes(source, 0, existing.length)?;
        let take = Self::note_clip(existing.start, existing.length, notes, name);
        let song = &self.rack().song;
        // A clip that is already a comp clip, or a take, belongs to a group; a plain one
        // becomes the first take of a new group.
        let group = song
            .take_groups()
            .find(|(_, _, g)| g.clips.contains(&id) || g.takes.iter().any(|t| t.id == id))
            .map(|(_, _, g)| g.id);
        let command = match group {
            Some(group) => SongCommand::AddTake { group, clip: take },
            None => {
                let (device, lane, _) = self.lane_clip(id, clip)?;
                SongCommand::GroupAsTakes {
                    device,
                    lane,
                    clips: vec![id],
                    extra: vec![take],
                }
            }
        };
        let grouped = group.is_some();
        self.apply(Command::Song(command))?;
        let song = &self.rack().song;
        let group = if grouped {
            group
        } else {
            song.take_groups().map(|(_, _, g)| g.id).max()
        };
        let new = group
            .and_then(|g| song.take_group(g))
            .and_then(|(_, _, g)| g.takes.last().map(|t| t.id))
            .ok_or_else(|| "the take was not added".to_owned())?;
        self.define(reference, RefTarget::Clip(new))?;
        self.touch_clip(id);
        self.touch_clip(new);
        self.touch_track(&track);
        Ok(())
    }

    fn set_mix(
        &mut self,
        track: &str,
        fader_db: Option<f64>,
        pan: Option<f64>,
        mute: Option<bool>,
        solo: Option<bool>,
        send: Option<&SendSpec>,
    ) -> R<()> {
        let key = self.track(track)?;
        if fader_db.is_none() && pan.is_none() && mute.is_none() && solo.is_none() && send.is_none()
        {
            return Err(
                "set_mix changes nothing: give a fader, pan, mute, solo or send".to_owned(),
            );
        }
        let channel = self
            .rack()
            .console
            .channel_of(&key)
            .map(|c| c.channel.clone())
            .ok_or_else(|| format!("`{track}` has no mixer channel"))?;
        let param = |name: &str, value: f64| Command::SetParam {
            key: channel.clone(),
            param: name.to_owned(),
            value: value as f32,
            merge: None,
        };
        let mut commands = Vec::new();
        if let Some(db) = fader_db {
            let db = finite("fader_db", db)?;
            if db > 7.5 {
                return Err("the fader goes up to +7.5 dB".to_owned());
            }
            // The fader param is a position 0..1 on a cubic taper: unity (0 dB) at 0.75.
            let pos = (0.75 * 10f64.powf(db / 60.0)).clamp(0.0, 1.0);
            commands.push(param("fader", pos));
        }
        if let Some(p) = pan {
            let p = finite("pan", p)?;
            if !(-1.0..=1.0).contains(&p) {
                return Err("pan is -1 (left) to 1 (right)".to_owned());
            }
            commands.push(param("pan", p));
        }
        if let Some(m) = mute {
            commands.push(param("mute", f64::from(u8::from(m))));
        }
        if let Some(s) = solo {
            commands.push(param("solo", f64::from(u8::from(s))));
        }
        let mut returned = None;
        if let Some(s) = send {
            let slot = self.send_slot(s)?;
            let level = finite("level_db", s.level_db)?;
            if !(-60.0..=6.0).contains(&level) {
                return Err("a send level is -60 (off) to +6 dB".to_owned());
            }
            commands.push(param(&format!("send{slot}.level"), level));
            commands.push(param(
                &format!("send{slot}.on"),
                f64::from(u8::from(level > -60.0)),
            ));
            returned = self
                .rack()
                .console
                .returns
                .get(usize::from(slot) - 1)
                .cloned()
                .flatten();
        }
        self.apply_all(commands)?;
        self.touch_track(&key);
        self.out.touches.devices.insert(channel);
        if let Some(r) = returned {
            self.out.touches.devices.insert(r);
        }
        Ok(())
    }
}

/// The most clips (or tracks) one `run_command` names.
const MAX_COMMAND_THINGS: usize = 200;

impl Cx<'_, '_> {
    /// The clips a command's `clips` argument names, once each (at least one).
    fn clip_args(&self, args: &CommandArgs) -> R<Vec<ClipId>> {
        if args.clips.len() > MAX_COMMAND_THINGS {
            return Err(format!("at most {MAX_COMMAND_THINGS} clips in one command"));
        }
        let mut ids = Vec::new();
        for text in &args.clips {
            let id = self.clip(text)?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            return Err("name at least one clip".to_owned());
        }
        Ok(ids)
    }

    /// The tracks a command's `tracks` argument names, once each (at least one).
    fn track_args(&self, args: &CommandArgs) -> R<Vec<DeviceKey>> {
        if args.tracks.len() > MAX_COMMAND_THINGS {
            return Err(format!(
                "at most {MAX_COMMAND_THINGS} tracks in one command"
            ));
        }
        let mut keys = Vec::new();
        for text in &args.tracks {
            let key = self.track(text)?;
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        if keys.is_empty() {
            return Err("name at least one track".to_owned());
        }
        Ok(keys)
    }

    /// The tracks that hold these clips, once each.
    fn tracks_of(&self, ids: &[ClipId]) -> Vec<DeviceKey> {
        let mut keys = Vec::new();
        for id in ids {
            if let Some((track, _)) = self.rack().song.clip_or_take(*id)
                && !keys.contains(&track.device)
            {
                keys.push(track.device.clone());
            }
        }
        keys
    }

    /// Applies a command on clips and marks the tracks they were on and the clips that are
    /// still in the song.
    fn on_clips(&mut self, ids: &[ClipId], command: Command) -> R<()> {
        let tracks = self.tracks_of(ids);
        self.apply(command)?;
        for t in &tracks {
            self.touch_track(t);
        }
        for id in ids {
            if self.rack().song.clip_or_take(*id).is_some() {
                self.touch_clip(*id);
            }
        }
        Ok(())
    }

    /// The colour of a palette argument: `special` (`track` or `none`) is no colour.
    fn palette_arg(color: &str, special: &str) -> R<Option<[u8; 3]>> {
        if color == special {
            return Ok(None);
        }
        assist_commands::palette(color).map(Some).ok_or_else(|| {
            let names: Vec<&str> = assist_commands::PALETTE.iter().map(|(n, _)| *n).collect();
            format!(
                "`{color}` is not a colour here (use {} or {special})",
                names.join(", ")
            )
        })
    }

    /// `run_command`: one command of the allow-list on the things its arguments name.
    fn run_command(&mut self, id: &str, args: &CommandArgs, reference: Option<&str>) -> R<()> {
        let Some(command) = assist_commands::find(id) else {
            return Err(assist_commands::refusal(id));
        };
        args.check(command)?;
        self.check_ref(reference)?;
        if reference.is_some() && (id != "sequencer.split_at_playhead" || args.clips.len() != 1) {
            return Err(
                "`ref` names the right half of one clip: only `sequencer.split_at_playhead` on a single clip makes a clip"
                    .to_owned(),
            );
        }
        match id {
            "sequencer.reverse_clips" => {
                let ids = self.clip_args(args)?;
                let graphical = match args.mode.as_deref() {
                    Some("bars") => true,
                    Some("starts") => false,
                    other => {
                        return Err(format!(
                            "mode is `bars` or `starts`, not `{}`",
                            other.unwrap_or("")
                        ));
                    }
                };
                let command = Command::Workflow(WorkflowCommand::ReverseClips {
                    ids: ids.clone(),
                    graphical,
                });
                self.on_clips(&ids, command)
            }
            "sequencer.join" => {
                let ids = self.clip_args(args)?;
                if ids.len() < 2 {
                    return Err("join needs two or more clips".to_owned());
                }
                let command = Command::Workflow(WorkflowCommand::JoinClips { ids: ids.clone() });
                self.on_clips(&ids, command)
            }
            "sequencer.toggle_mute" => {
                let ids = self.clip_args(args)?;
                let muted = args.muted.unwrap_or_default();
                let command = Command::Workflow(WorkflowCommand::SetClipsMuted {
                    ids: ids.clone(),
                    muted,
                });
                self.on_clips(&ids, command)
            }
            "sequencer.split_at_playhead" => {
                let ids = self.clip_args(args)?;
                let at = self.bar_start(args.bar.unwrap_or_default())?;
                let command = Command::Workflow(WorkflowCommand::SplitClips {
                    ids: ids.clone(),
                    at,
                });
                self.on_clips(&ids, command)?;
                if reference.is_some() {
                    let right = self
                        .doc
                        .last_clip_id()
                        .ok_or_else(|| "the clip was not split".to_owned())?;
                    self.define(reference, RefTarget::Clip(right))?;
                    self.touch_clip(right);
                }
                Ok(())
            }
            "sequencer.extend_to_next_clip" | "sequencer.extend_to_previous_clip" => {
                let ids = self.clip_args(args)?;
                let command = Command::Workflow(WorkflowCommand::ExtendClips {
                    ids: ids.clone(),
                    next: id.ends_with("next_clip"),
                });
                self.on_clips(&ids, command)
            }
            "sequencer.clip_color" => {
                let ids = self.clip_args(args)?;
                let color = match Self::palette_arg(args.color.as_deref().unwrap_or(""), "track")? {
                    Some(rgb) => MetaChange::Set(rgb),
                    None => MetaChange::Clear,
                };
                let command = Command::Song(SongCommand::SetClipMeta {
                    ids: ids.clone(),
                    name: MetaChange::Keep,
                    color,
                });
                self.on_clips(&ids, command)
            }
            "sequencer.track_color" => {
                let keys = self.track_args(args)?;
                let color = Self::palette_arg(args.color.as_deref().unwrap_or(""), "none")?;
                for key in keys {
                    self.apply(Command::Song(SongCommand::SetTrackColor {
                        device: key.clone(),
                        color,
                    }))?;
                    self.touch_track(&key);
                }
                Ok(())
            }
            "sequencer.lane_color" => {
                let text = args.lane.as_deref().unwrap_or("");
                let (device, lane) = self.note_lane(text)?;
                let color = Self::palette_arg(args.color.as_deref().unwrap_or(""), "track")?;
                self.apply(Command::Song(SongCommand::SetLaneColor {
                    device: device.clone(),
                    lane,
                    color,
                }))?;
                self.touch_track(&device);
                Ok(())
            }
            "sequencer.toggle_lane_mute" => {
                let text = args.lane.as_deref().unwrap_or("");
                let (device, lane) = self.note_lane(text)?;
                self.apply(Command::Song(SongCommand::SetLaneMuted {
                    device: device.clone(),
                    lane,
                    muted: args.muted.unwrap_or_default(),
                }))?;
                self.touch_track(&device);
                Ok(())
            }
            "sequencer.track_tool" => self.track_tool(args),
            other => Err(format!(
                "`{other}` is on the allow-list but has no compiler (this is a bug in the app)"
            )),
        }
    }

    /// `sequencer.track_tool`: a note tool over every note clip of the tracks.
    fn track_tool(&mut self, args: &CommandArgs) -> R<()> {
        let keys = self.track_args(args)?;
        let tool = args.tool.as_deref().unwrap_or("");
        let mut ids = Vec::new();
        for key in &keys {
            if let Some(track) = self.rack().song.track(key) {
                for lane in track.lanes.iter().filter(|l| l.kind == LaneKind::Notes) {
                    ids.extend(
                        lane.clips
                            .iter()
                            .filter(|c| matches!(c.content, ClipContent::Notes(_)))
                            .map(|c| c.id),
                    );
                }
            }
        }
        if ids.is_empty() {
            return Err("those tracks have no note clips".to_owned());
        }
        let command = if tool == "quantize" {
            let grid = args
                .grid_beats
                .ok_or_else(|| "quantize needs `grid_beats` (0.25 is a sixteenth)".to_owned())?;
            let params = crate::groove::QuantizeParams {
                grid: (finite("grid_beats", grid)? * PPQ as f64).round() as i64,
                ..Default::default()
            };
            params.validate()?;
            SongCommand::ApplyQuantize {
                clips: ids.clone(),
                quantize: params,
            }
        } else {
            if args.grid_beats.is_some() {
                return Err("`grid_beats` goes with the tool `quantize` only".to_owned());
            }
            SongCommand::ApplyNoteTool {
                clips: ids.clone(),
                selection: None,
                tool: track_tool_of(tool)?,
            }
        };
        self.on_clips(&ids, Command::Song(command))
    }
}

/// The note tool of a `sequencer.track_tool` argument (the arguments of
/// [`assist_commands::TRACK_TOOLS`]).
fn track_tool_of(text: &str) -> R<NoteTool> {
    if !assist_commands::TRACK_TOOLS.contains(&text) {
        return Err(format!(
            "`{text}` is not a track tool (use quantize or one of {})",
            assist_commands::TRACK_TOOLS.join(", ")
        ));
    }
    let (kind, value) = text.split_once(':').unwrap_or((text, ""));
    let number = value.parse::<i32>().unwrap_or(0);
    let sixteenth = PPQ / 4;
    Ok(match kind {
        "transpose" => NoteTool::Transpose(i8::try_from(number).unwrap_or(0)),
        "legato" => NoteTool::Legato {
            overlap: match value {
                "overlap" => sixteenth / 4,
                "gap" => -sixteenth / 4,
                _ => 0,
            },
        },
        "velocity_set" => NoteTool::SetVelocity((number as f32 / 127.0).max(1.0 / 127.0)),
        _ => NoteTool::ScaleVelocity(number as f32 / 100.0),
    })
}

/// The pitch class of a note name without an octave (`A`, `F#`, `Bb`).
fn pitch_class(text: &str) -> Option<u8> {
    let key = KeySpec::Name(format!("{}4", text.trim())).key().ok()?;
    Some(key % 12)
}

#[path = "assist_compile_routing.rs"]
mod routing;

#[path = "assist_compile_arrange.rs"]
mod arrange;

/// The devices a fix's command changes, for the card's marks: a parameter's device, an insert
/// chain's strip, a cable's two ends.
fn command_devices(command: &Command, into: &mut BTreeSet<DeviceKey>) {
    match command {
        Command::SetParam { key, .. } => {
            into.insert(key.clone());
        }
        Command::Console(
            ConsoleCommand::SetInsert { channel, .. } | ConsoleCommand::MoveInsert { channel, .. },
        ) => {
            into.insert(channel.clone());
        }
        Command::Connect(cable) => {
            into.insert(cable.from.device.clone());
            into.insert(cable.to.device.clone());
        }
        Command::Disconnect { to } => {
            into.insert(to.device.clone());
        }
        Command::Batch(inner) => inner.iter().for_each(|c| command_devices(c, into)),
        _ => {}
    }
}

#[cfg(test)]
#[path = "assist_compile_tests.rs"]
pub(crate) mod tests;
