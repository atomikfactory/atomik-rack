//! The ARA commands: attaching a plugin's edit to audio clips, taking it off, making it unique,
//! and the three syncs the app sends as the plugin and the renders change.
//!
//! Three commands are undo steps (one each, whatever the number of clips):
//!
//! - [`AraCommand::Attach`] creates the edits the clips need, one per distinct source asset
//!   (clips of one asset share it, see below), the plugin's session when the song has none, and
//!   points the clips at them.
//! - [`AraCommand::Detach`] takes the edit off the clips: *keeping the sound* turns each clip
//!   into a plain clip on the render it plays; discarding it makes the clip play its own asset
//!   again. An edit that no clip points at any more goes with the command that dropped its last
//!   reference (any command: a deleted clip or track, a replaced clip), and the plugin's session
//!   goes with its last edit; undo brings them back with what they held.
//! - [`AraCommand::MakeUnique`] gives the clips an edit of their own, cloned from the one they
//!   share (clips that share an edit and are all selected keep sharing the clone).
//!
//! The other three are data syncs and **not** undo steps, like the plugin state syncs:
//! [`AraCommand::SyncArchive`] (the plugin's archive and the editor's view state),
//! [`AraCommand::SyncRender`] (the saved render of an edit) and [`AraCommand::Touch`] (the
//! plugin changed the signal: the generation goes up and the render is out of date).
//!
//! Inside one song, a split, a duplicate and a copy and paste keep the clip's edit (two clips,
//! one set of edits). A clip pasted into another song, saved to the library or into a template
//! keeps its sound and loses the edit: it becomes a plain clip on the render it was playing (see
//! [`localise`]).
//!
//! Attaching is refused for a clip that is not audio, one that has pitch edits (an ARA edit and
//! the built-in vocal pitch edits do not combine), one on a frozen track, one whose audio is not
//! at the project's rate and one that another ARA plugin already edits.

use crate::ara::{
    AraBlob, AraDoc, AraEdit, AraEditId, AraRender, AraSessionDoc, AraSessionInfo, MAX_ARA_EDITS,
    MAX_ARA_SESSIONS, MAX_ARA_TEXT,
};
use crate::history::Edit;
use crate::song::{AudioClipContent, Clip, ClipContent, ClipId};
use crate::{DeviceKey, ModelError, RackDoc};
use atomik_device_sdk::{PluginRef, PluginStateBlob};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// An edit of the song's ARA data (see the module docs).
#[derive(Debug, Clone, PartialEq)]
pub enum AraCommand {
    /// Undoable. Creates the edits the clips need (one per distinct asset) and points the clips
    /// at them. `info` is what the plugin's factory says about itself.
    Attach {
        /// The audio clips to edit.
        clips: Vec<ClipId>,
        /// The ARA plugin.
        plugin: PluginRef,
        /// The factory's identity, kept with the song's session of that plugin.
        info: AraSessionInfo,
    },
    /// Undoable. Takes the edit off the clips: `keep_sound` makes each a plain clip on the render
    /// it plays, otherwise it plays its own asset again.
    Detach {
        /// The clips.
        clips: Vec<ClipId>,
        /// Keep what the clips play now.
        keep_sound: bool,
    },
    /// Undoable. Gives the clips an edit cloned from the one they share with other clips.
    MakeUnique {
        /// The clips.
        clips: Vec<ClipId>,
    },
    /// Not an undo step. Sets the archive and the editor's view state of a plugin's session.
    SyncArchive {
        /// The plugin whose session it is (it must have one).
        plugin: PluginRef,
        /// The plugin's archive of the document, in the bundle.
        archive: Option<AraBlob>,
        /// The state of the editor instance.
        view_state: Option<Arc<PluginStateBlob>>,
    },
    /// Not an undo step. Sets (or clears) the saved render of an edit.
    SyncRender {
        /// The edit.
        edit: AraEditId,
        /// Its render: the asset must be in the pool.
        render: Option<AraRender>,
    },
    /// Not an undo step. The plugin changed the signal of an edit: its generation goes up.
    Touch {
        /// The edit.
        edit: AraEditId,
    },
}

/// The label of the undo step of a command.
pub(crate) fn label(c: &AraCommand) -> &'static str {
    match c {
        AraCommand::Attach { .. } => "Edit with ARA Plugin",
        AraCommand::Detach { .. } => "Remove ARA Edit",
        AraCommand::MakeUnique { .. } => "Make ARA Edit Unique",
        AraCommand::SyncArchive { .. }
        | AraCommand::SyncRender { .. }
        | AraCommand::Touch { .. } => "Change ARA Edit",
    }
}

fn bad(message: impl Into<String>) -> ModelError {
    ModelError::BadAra(message.into())
}

/// What an undo step changed in the ARA data: the edits and sessions it touched, each with the
/// value before and after. Undoing swaps the two sides; neither touches what the step did not,
/// so a sync that came in between survives.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct AraChange {
    /// `(id, before, after)`.
    pub(crate) edits: Vec<(AraEditId, Option<AraEdit>, Option<AraEdit>)>,
    /// `(plugin, before, after)`.
    pub(crate) sessions: Vec<(PluginRef, Option<AraSessionDoc>, Option<AraSessionDoc>)>,
    /// The id counter after the step. It only ever goes up, so an id is never used twice.
    pub(crate) next_edit: u64,
}

impl AraChange {
    /// The change that undoes this one.
    pub(crate) fn inverse(self) -> Self {
        Self {
            edits: self.edits.into_iter().map(|(i, a, b)| (i, b, a)).collect(),
            sessions: self
                .sessions
                .into_iter()
                .map(|(p, a, b)| (p, b, a))
                .collect(),
            next_edit: self.next_edit,
        }
    }

    /// Sets the `after` side in `ara`.
    pub(crate) fn perform(&self, ara: &mut AraDoc) {
        for (id, _, after) in &self.edits {
            match after {
                Some(e) => {
                    ara.edits.insert(*id, e.clone());
                }
                None => {
                    ara.edits.remove(id);
                }
            }
        }
        for (plugin, _, after) in &self.sessions {
            ara.sessions.retain(|s| &s.plugin != plugin);
            if let Some(s) = after {
                ara.sessions.push(s.clone());
            }
        }
        ara.sessions.sort_by(|a, b| a.plugin.cmp(&b.plugin));
        ara.next_edit = ara.next_edit.max(self.next_edit);
    }

    /// The memory the change holds, for the undo history's budget.
    pub(crate) fn approx_bytes(&self) -> usize {
        let edit = |e: &Option<AraEdit>| {
            e.as_ref().map_or(0, |e| {
                std::mem::size_of::<AraEdit>()
                    + e.asset.len()
                    + e.name.as_ref().map_or(0, String::len)
            })
        };
        let session = |s: &Option<AraSessionDoc>| {
            s.as_ref().map_or(0, |s| {
                std::mem::size_of::<AraSessionDoc>()
                    + s.info.name.len()
                    + s.info.vendor.len()
                    + s.info.version.len()
                    + s.info.url.len()
                    + s.info.archive_id.len()
                    + s.view_state.as_ref().map_or(0, |v| v.0.len())
            })
        };
        self.edits
            .iter()
            .map(|(_, a, b)| edit(a) + edit(b))
            .sum::<usize>()
            + self
                .sessions
                .iter()
                .map(|(_, a, b)| session(a) + session(b))
                .sum::<usize>()
    }
}

fn check_text(what: &str, text: &str) -> Result<(), ModelError> {
    if text.len() > MAX_ARA_TEXT {
        return Err(bad(format!(
            "{what} is {} bytes, at most {MAX_ARA_TEXT} are allowed",
            text.len()
        )));
    }
    if text.chars().any(char::is_control) {
        return Err(bad(format!("{what} holds a control character")));
    }
    Ok(())
}

/// The ARA fields of a clip, with its track and lane.
struct Found<'d> {
    device: &'d DeviceKey,
    lane: usize,
    clip: &'d Clip,
    audio: &'d AudioClipContent,
}

fn find(doc: &RackDoc, id: ClipId) -> Result<Found<'_>, ModelError> {
    let (track, lane, clip) = doc
        .song
        .clip(id)
        .ok_or_else(|| ModelError::UnknownKey(format!("clip {}", id.0)))?;
    let ClipContent::Audio(audio) = &clip.content else {
        return Err(bad(format!(
            "clip {} is not an audio clip: only audio clips can be edited with an ARA plugin",
            id.0
        )));
    };
    Ok(Found {
        device: &track.device,
        lane,
        clip,
        audio,
    })
}

fn clip_edit(found: &Found<'_>, audio: AudioClipContent) -> Edit {
    let mut clip = found.clip.clone();
    clip.content = ClipContent::Audio(audio);
    Edit::Clip {
        device: found.device.clone(),
        lane: found.lane,
        old: Some(found.clip.clone()),
        new: Some(clip),
    }
}

fn distinct(clips: &[ClipId]) -> Result<(), ModelError> {
    let mut seen = BTreeSet::new();
    for c in clips {
        if !seen.insert(*c) {
            return Err(bad(format!("clip {} is listed twice", c.0)));
        }
    }
    if clips.is_empty() {
        return Err(bad("no clips are selected"));
    }
    Ok(())
}

/// Plans one of the three undoable ARA commands; the data syncs are not planned (see [`sync`]).
pub(crate) fn plan(doc: &RackDoc, command: AraCommand) -> Result<Edit, ModelError> {
    match command {
        AraCommand::Attach {
            clips,
            plugin,
            info,
        } => attach(doc, &clips, &plugin, info),
        AraCommand::Detach { clips, keep_sound } => detach(doc, &clips, keep_sound),
        AraCommand::MakeUnique { clips } => make_unique(doc, &clips),
        AraCommand::SyncArchive { .. }
        | AraCommand::SyncRender { .. }
        | AraCommand::Touch { .. } => {
            unreachable!("the ARA data syncs are handled before planning")
        }
    }
}

fn attach(
    doc: &RackDoc,
    clips: &[ClipId],
    plugin: &PluginRef,
    info: AraSessionInfo,
) -> Result<Edit, ModelError> {
    distinct(clips)?;
    for (what, text) in [
        ("the plugin name", &info.name),
        ("the vendor", &info.vendor),
        ("the version", &info.version),
        ("the information address", &info.url),
        ("the archive id", &info.archive_id),
    ] {
        check_text(what, text)?;
    }
    let mut change = AraChange {
        next_edit: doc.ara.next_edit,
        ..AraChange::default()
    };
    let mut ara = doc.ara.clone();
    let mut edits: Vec<Edit> = Vec::new();
    // The edit of each asset made by this command (clips of one asset share it).
    let mut made: BTreeMap<&str, AraEditId> = BTreeMap::new();
    let mut touched_session = false;
    for id in clips {
        let f = find(doc, *id)?;
        if let Some(existing) = f.audio.ara {
            let owner = doc.ara.edits.get(&existing).map(|e| &e.plugin);
            if owner == Some(plugin) {
                // Already edited with this plugin: nothing to do for this clip.
                continue;
            }
            return Err(bad(format!(
                "clip {} is already edited with another ARA plugin",
                id.0
            )));
        }
        if !f.audio.pitch_edits.is_empty() {
            return Err(bad(format!(
                "clip {} has pitch edits: remove them before editing it with an ARA plugin",
                id.0
            )));
        }
        let meta = doc
            .assets
            .get(&f.audio.asset)
            .ok_or_else(|| ModelError::MissingAsset(f.audio.asset.clone()))?;
        if meta.sample_rate != doc.sample_rate {
            return Err(bad(format!(
                "the audio of clip {} is at {} Hz and the project is at {} Hz: convert the sample rate first",
                id.0, meta.sample_rate, doc.sample_rate
            )));
        }
        let edit_id = match made.get(f.audio.asset.as_str()) {
            Some(edit) => *edit,
            None => {
                if ara.edits.len() >= MAX_ARA_EDITS {
                    return Err(bad(format!(
                        "a project holds at most {MAX_ARA_EDITS} ARA edits"
                    )));
                }
                let edit = AraEditId(ara.next_edit);
                ara.next_edit = ara
                    .next_edit
                    .checked_add(1)
                    .ok_or_else(|| bad("ARA edit ids are exhausted"))?;
                // The source keeps one number per asset in this plugin's session.
                let source = ara
                    .edits
                    .values()
                    .find(|e| &e.plugin == plugin && e.asset == f.audio.asset)
                    .map_or(edit.0, |e| e.source);
                let new = AraEdit {
                    plugin: plugin.clone(),
                    asset: f.audio.asset.clone(),
                    source,
                    name: None,
                    generation: 0,
                    render: None,
                };
                ara.edits.insert(edit, new.clone());
                change.edits.push((edit, None, Some(new)));
                made.insert(f.audio.asset.as_str(), edit);
                edit
            }
        };
        let mut audio = f.audio.clone();
        audio.ara = Some(edit_id);
        edits.push(clip_edit(&f, audio));
        touched_session = true;
    }
    if !touched_session {
        return Err(bad("the clips are already edited with this plugin"));
    }
    // The plugin's session: created with the first edit, its identity refreshed otherwise.
    let before = doc.ara.session(plugin).cloned();
    if before.is_none() && doc.ara.sessions.len() >= MAX_ARA_SESSIONS {
        return Err(bad(format!(
            "a project keeps at most {MAX_ARA_SESSIONS} ARA plugins"
        )));
    }
    let after = AraSessionDoc {
        plugin: plugin.clone(),
        info,
        archive: before.as_ref().and_then(|s| s.archive.clone()),
        view_state: before.as_ref().and_then(|s| s.view_state.clone()),
    };
    if before.as_ref() != Some(&after) {
        change.sessions.push((plugin.clone(), before, Some(after)));
    }
    change.next_edit = ara.next_edit;
    let mut all = vec![Edit::Ara(Box::new(change))];
    all.extend(edits);
    Ok(Edit::Compound(all))
}

fn detach(doc: &RackDoc, clips: &[ClipId], keep_sound: bool) -> Result<Edit, ModelError> {
    distinct(clips)?;
    let mut edits = Vec::new();
    for id in clips {
        let f = find(doc, *id)?;
        if f.audio.ara.is_none() {
            return Err(bad(format!("clip {} has no ARA edit", id.0)));
        }
        let mut audio = f.audio.clone();
        if keep_sound {
            let src = doc.playing_source(f.clip, f.audio);
            audio = src.played(f.audio).into_owned();
        }
        audio.ara = None;
        edits.push(clip_edit(&f, audio));
    }
    Ok(Edit::Compound(edits))
}

fn make_unique(doc: &RackDoc, clips: &[ClipId]) -> Result<Edit, ModelError> {
    distinct(clips)?;
    let wanted: BTreeSet<ClipId> = clips.iter().copied().collect();
    // The clips that point at each edit, in the whole song.
    let users = users_of(doc);
    let mut change = AraChange {
        next_edit: doc.ara.next_edit,
        ..AraChange::default()
    };
    let mut next = doc.ara.next_edit;
    let mut clones: BTreeMap<AraEditId, AraEditId> = BTreeMap::new();
    let mut edits = Vec::new();
    let mut count = doc.ara.edits.len();
    for id in clips {
        let f = find(doc, *id)?;
        let Some(old) = f.audio.ara else {
            return Err(bad(format!("clip {} has no ARA edit", id.0)));
        };
        let shared_with_others = users
            .get(&old)
            .is_some_and(|set| set.iter().any(|c| !wanted.contains(c)));
        if !shared_with_others {
            // Every clip of the edit is selected: they already have it to themselves.
            continue;
        }
        let new = match clones.get(&old) {
            Some(n) => *n,
            None => {
                if count >= MAX_ARA_EDITS {
                    return Err(bad(format!(
                        "a project holds at most {MAX_ARA_EDITS} ARA edits"
                    )));
                }
                let source = doc
                    .ara
                    .edits
                    .get(&old)
                    .ok_or_else(|| bad(format!("clip {} names a missing ARA edit", id.0)))?;
                let n = AraEditId(next);
                next = next
                    .checked_add(1)
                    .ok_or_else(|| bad("ARA edit ids are exhausted"))?;
                count += 1;
                change.edits.push((n, None, Some(source.clone())));
                clones.insert(old, n);
                n
            }
        };
        let mut audio = f.audio.clone();
        audio.ara = Some(new);
        edits.push(clip_edit(&f, audio));
    }
    if edits.is_empty() {
        return Err(bad("the clips' ARA edits are not shared with other clips"));
    }
    change.next_edit = next;
    let mut all = vec![Edit::Ara(Box::new(change))];
    all.extend(edits);
    Ok(Edit::Compound(all))
}

/// The clips that point at each edit: every audio clip of every lane, take group and launcher
/// slot.
fn users_of(doc: &RackDoc) -> BTreeMap<AraEditId, BTreeSet<ClipId>> {
    let mut out: BTreeMap<AraEditId, BTreeSet<ClipId>> = BTreeMap::new();
    for_each_audio_clip(doc, |c, a| {
        if let Some(e) = a.ara {
            out.entry(e).or_default().insert(c.id);
        }
    });
    out
}

pub(crate) fn for_each_audio_clip(doc: &RackDoc, mut f: impl FnMut(&Clip, &AudioClipContent)) {
    let mut visit = |c: &Clip| {
        if let ClipContent::Audio(a) = &c.content {
            f(c, a);
        }
    };
    for t in &doc.song.tracks {
        for l in &t.lanes {
            l.clips.iter().for_each(&mut visit);
            l.take_groups
                .iter()
                .flat_map(|g| &g.takes)
                .for_each(&mut visit);
        }
    }
    doc.song
        .launcher
        .clips()
        .for_each(|(_, _, s)| visit(&s.clip));
}

/// The edits some clip points at.
pub(crate) fn referenced_edits(doc: &RackDoc) -> BTreeSet<AraEditId> {
    let mut out = BTreeSet::new();
    for_each_audio_clip(doc, |_, a| {
        out.extend(a.ara);
    });
    out
}

/// The edit that drops the edits no clip points at any more, and the sessions that have none
/// left. `None` when there is nothing to drop. Runs after every command, so the command that took
/// away the last reference (a deleted clip, a removed track, a detach) is the one that removes
/// the edit, and its undo brings it back.
pub(crate) fn drop_unused(doc: &RackDoc) -> Option<Edit> {
    if doc.ara.edits.is_empty() {
        return None;
    }
    let used = referenced_edits(doc);
    let gone: Vec<AraEditId> = doc
        .ara
        .edits
        .keys()
        .filter(|id| !used.contains(id))
        .copied()
        .collect();
    if gone.is_empty() {
        return None;
    }
    let mut change = AraChange {
        next_edit: doc.ara.next_edit,
        ..AraChange::default()
    };
    for id in &gone {
        change
            .edits
            .push((*id, doc.ara.edits.get(id).cloned(), None));
    }
    for s in &doc.ara.sessions {
        let has_left = doc
            .ara
            .edits
            .iter()
            .any(|(id, e)| e.plugin == s.plugin && used.contains(id));
        if !has_left {
            change
                .sessions
                .push((s.plugin.clone(), Some(s.clone()), None));
        }
    }
    Some(Edit::Ara(Box::new(change)))
}

/// Performs a data sync on `doc` (see [`AraCommand::SyncArchive`], [`AraCommand::SyncRender`],
/// [`AraCommand::Touch`]); returns whether what the clips play changed.
pub(crate) fn sync(doc: &mut RackDoc, command: AraCommand) -> Result<bool, ModelError> {
    match command {
        AraCommand::SyncArchive {
            plugin,
            archive,
            view_state,
        } => {
            if let Some(a) = &archive
                && !crate::is_valid_asset_hash(&a.hash)
            {
                return Err(bad(format!("{:?} is not a valid archive id", a.hash)));
            }
            if let Some(v) = &view_state
                && v.0.len() as u64 > crate::MAX_INLINE_STATE_BYTES
            {
                return Err(bad("the editor's view state is too large"));
            }
            let session = doc
                .ara
                .sessions
                .iter_mut()
                .find(|s| s.plugin == plugin)
                .ok_or_else(|| bad("the song has no session of that ARA plugin"))?;
            session.archive = archive;
            session.view_state = view_state;
            Ok(false)
        }
        AraCommand::SyncRender { edit, render } => {
            if let Some(r) = &render {
                let source = doc
                    .ara
                    .edits
                    .get(&edit)
                    .ok_or_else(|| bad(format!("ARA edit {} does not exist", edit.0)))?;
                check_render(doc, &source.asset, r).map_err(bad)?;
            }
            let e = doc
                .ara
                .edits
                .get_mut(&edit)
                .ok_or_else(|| bad(format!("ARA edit {} does not exist", edit.0)))?;
            e.render = render;
            Ok(true)
        }
        AraCommand::Touch { edit } => {
            let e = doc
                .ara
                .edits
                .get_mut(&edit)
                .ok_or_else(|| bad(format!("ARA edit {} does not exist", edit.0)))?;
            e.generation = e.generation.saturating_add(1);
            Ok(false)
        }
        AraCommand::Attach { .. } | AraCommand::Detach { .. } | AraCommand::MakeUnique { .. } => {
            unreachable!("an undoable ARA command is planned")
        }
    }
}

/// Why `render` cannot be the render of an edit of `source`, if so: the render's asset is in the
/// pool at the source's rate, it holds at least the frames the render says, and the span lies
/// inside the source.
pub(crate) fn check_render(doc: &RackDoc, source: &str, render: &AraRender) -> Result<(), String> {
    let src = doc
        .assets
        .get(source)
        .ok_or_else(|| format!("the source asset {source} is not in the pool"))?;
    let meta = doc
        .assets
        .get(&render.asset)
        .ok_or_else(|| format!("the render asset {} is not in the pool", render.asset))?;
    if meta.sample_rate != src.sample_rate {
        return Err(format!(
            "the render is at {} Hz and its source at {} Hz",
            meta.sample_rate, src.sample_rate
        ));
    }
    if render.frames > meta.frames {
        return Err(format!(
            "the render says {} frames but its asset holds {}",
            render.frames, meta.frames
        ));
    }
    match render.start.checked_add(render.frames) {
        Some(end) if end <= src.frames => Ok(()),
        _ => Err(format!(
            "the render of {} frames from {} ends beyond its source's {} frames",
            render.frames, render.start, src.frames
        )),
    }
}

/// Makes `audio`, a clip that comes from another song (a paste, a library item, a template
/// import), valid in `doc`: when `doc` has the edit it names (the same song) the clip keeps it;
/// otherwise it becomes the plain clip `plain` says (the sound it played) or, without one, a plain
/// clip of its own asset.
pub(crate) fn localise(
    doc: &RackDoc,
    audio: &mut AudioClipContent,
    plain: Option<&AudioClipContent>,
) {
    let Some(id) = audio.ara else { return };
    let here = doc
        .ara
        .edits
        .get(&id)
        .is_some_and(|e| e.asset == audio.asset);
    if here {
        return;
    }
    match plain {
        Some(p) => *audio = p.clone(),
        None => audio.ara = None,
    }
    audio.ara = None;
}

/// Why the ARA data of `doc` breaks its rules, as `(path, message)` pairs (see
/// [`RackDoc::validate`]): sessions sorted and unique, every edit made by a plugin with a session
/// from an asset in the pool, with a render that fits, ids below the counter, one source number
/// per asset of a plugin; every clip names an edit of its own asset.
pub(crate) fn violations(doc: &RackDoc) -> Vec<(String, String)> {
    let ara = &doc.ara;
    let mut out = Vec::new();
    if ara.sessions.len() > MAX_ARA_SESSIONS {
        out.push((
            "ara.sessions".to_owned(),
            "too many plugin sessions".to_owned(),
        ));
    }
    if ara.sessions.windows(2).any(|w| w[0].plugin >= w[1].plugin) {
        out.push((
            "ara.sessions".to_owned(),
            "the sessions are not sorted by plugin, one each".to_owned(),
        ));
    }
    if ara.edits.len() > MAX_ARA_EDITS {
        out.push(("ara.edits".to_owned(), "too many edits".to_owned()));
    }
    let mut sources: BTreeMap<(&PluginRef, u64), &str> = BTreeMap::new();
    for (id, e) in &ara.edits {
        let at = format!("ara.edits[{}]", id.0);
        if id.0 >= ara.next_edit {
            out.push((at.clone(), "the id is not below next_edit".to_owned()));
        }
        if ara.session(&e.plugin).is_none() {
            out.push((at.clone(), "the plugin has no session".to_owned()));
        }
        if !doc.assets.contains_key(&e.asset) {
            out.push((at.clone(), format!("asset {} is not in the pool", e.asset)));
        }
        if let Some(prior) = sources.insert((&e.plugin, e.source), e.asset.as_str())
            && prior != e.asset
        {
            out.push((at.clone(), "the source number names two assets".to_owned()));
        }
        if let Some(r) = &e.render
            && let Err(m) = check_render(doc, &e.asset, r)
        {
            out.push((format!("{at}.render"), m));
        }
    }
    for_each_audio_clip(doc, |c, a| {
        let Some(id) = a.ara else { return };
        let at = format!("clip {}", c.id.0);
        match ara.edits.get(&id) {
            None => out.push((at, format!("names ARA edit {}, which does not exist", id.0))),
            Some(e) if e.asset != a.asset => out.push((
                at,
                format!(
                    "plays {} but ARA edit {} was made from {}",
                    a.asset, id.0, e.asset
                ),
            )),
            Some(_) if !a.pitch_edits.is_empty() => {
                out.push((at, "has an ARA edit and pitch edits".to_owned()));
            }
            Some(_) => {}
        }
    });
    out
}
