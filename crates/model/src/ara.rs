//! ARA edits: the plugin's own edit of an audio clip, kept per clip (see [`AraDoc`]).
//!
//! An audio clip can point at an *ARA edit* ([`AudioClipContent::ara`]). The edit says which
//! plugin owns it, which asset it was made from and, once the plugin's output has been rendered,
//! which pool asset holds that render ([`AraRender`]). The render is in *source time*: frame `n`
//! of the render is frame `render.start + n` of the edit's asset, so moving, looping, reversing
//! or warping a clip never changes it, and everything the clip does with its audio applies after
//! the render, exactly as it applies to a file.
//!
//! Several clips may point at one edit (a split, a duplicate and a copy inside one song share
//! it); a clip pasted into another song keeps its sound and loses the edit (see
//! [`crate::ara_cmd`]).
//!
//! The document keeps one [`AraSessionDoc`] per plugin: the plugin's identity, its archive (a
//! file of the bundle, named by its content) and the view state of its editor. The model names no
//! plugin crate: the archive is opaque bytes held outside the project file.
//!
//! # The playing source
//!
//! What a clip *plays* is not always the asset it names. [`AraDoc::playing_source`] is the one
//! rule: the saved render of the clip's edit when it covers every source frame the clip reads,
//! else the clip's own asset. Every reader of an audio clip's asset for *sound* goes through it
//! (the flattening the engine plays, the warp jobs, the audition span, the analysers); readers
//! that mean the source itself (the plugin's view of the song, relinking, the asset list) keep
//! reading [`AudioClipContent::asset`]. The app's live store of renders that are newer than the
//! saved one overrides this rule on top of it; a bounce uses the rule alone.

use crate::song::{AudioClipContent, Clip, Song};
use crate::warp::warp_job;
use atomik_device_sdk::{PluginRef, PluginStateBlob};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Most ARA edits one project holds.
pub const MAX_ARA_EDITS: usize = 4096;
/// Most plugins one project keeps an ARA session for.
pub const MAX_ARA_SESSIONS: usize = 16;
/// Largest archive a session may name, in bytes.
pub const MAX_ARA_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;
/// Longest text of an ARA edit's name or of a session's identity fields, in bytes.
pub const MAX_ARA_TEXT: usize = 256;

/// Identity of an ARA edit, unique in a document and never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AraEditId(pub u64);

/// A file of the bundle's `Ara/` folder: the plugin's archive, named by the SHA-256 of its bytes
/// like an audio asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AraBlob {
    /// 64 lowercase hex digits.
    pub hash: String,
    /// The file's size in bytes.
    pub bytes: u64,
}

/// The saved render of an ARA edit: a pool asset holding source frames `start .. start + frames`
/// of the edit's asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AraRender {
    /// The pool asset that holds the render.
    pub asset: String,
    /// The first source frame the render holds.
    pub start: u64,
    /// How many source frames it holds.
    pub frames: u64,
    /// The generation of the edit the render was made at (see [`AraEdit::generation`]).
    pub generation: u64,
}

/// One ARA edit: what a plugin did to an asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AraEdit {
    /// The plugin that owns the edit.
    pub plugin: PluginRef,
    /// The source asset (the clips' own asset).
    pub asset: String,
    /// The source's persistent number inside its session: the plugin's name for the asset, which
    /// survives a relink.
    pub source: u64,
    /// The edit's own name, if the user gave one.
    pub name: Option<String>,
    /// A counter raised each time the plugin reports that the edit changed the signal. A render
    /// carries the generation it was made at; equal generations mean up to date.
    pub generation: u64,
    /// The saved render, if the plugin changed the signal and the render has been made.
    pub render: Option<AraRender>,
}

impl AraEdit {
    /// Whether the saved render is older than the edit (or missing while the edit changed
    /// something, which shows as `gen > 0`).
    pub fn render_out_of_date(&self) -> bool {
        match &self.render {
            Some(r) => r.generation != self.generation,
            None => false,
        }
    }
}

/// The identity of an ARA plugin as the factory reports it, kept with the session so a project
/// whose plugin is missing can still say what it needs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AraSessionInfo {
    /// The plugin's name.
    pub name: String,
    /// The vendor.
    pub vendor: String,
    /// The version text.
    pub version: String,
    /// The information URL, empty when the factory gave none.
    pub url: String,
    /// The factory's document archive id (what a compatible plugin is found by).
    pub archive_id: String,
}

/// The document of one plugin in this song.
#[derive(Debug, Clone, PartialEq)]
pub struct AraSessionDoc {
    /// The plugin, resolved against the plugin scan like a device.
    pub plugin: PluginRef,
    /// What the factory said about itself.
    pub info: AraSessionInfo,
    /// The plugin's archive of the whole document, `None` until the first capture.
    pub archive: Option<AraBlob>,
    /// The state of the editor instance (its view settings), `None` until captured.
    pub view_state: Option<Arc<PluginStateBlob>>,
}

/// All the ARA data of a project. Empty by default and for every project that never used ARA.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AraDoc {
    /// One session per plugin, sorted by plugin.
    pub sessions: Vec<AraSessionDoc>,
    /// The edits by id.
    pub edits: BTreeMap<AraEditId, AraEdit>,
    /// The id the next edit gets: above every id in use and every id ever used by an undo step.
    pub next_edit: u64,
}

impl AraDoc {
    /// Whether the project has no ARA data at all.
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty() && self.edits.is_empty() && self.next_edit == 0
    }

    /// Whether the project file has anything to say about ARA: a session or an edit. A counter
    /// that went up and came back down (an edit added and taken away) is not saved.
    pub fn has_data(&self) -> bool {
        !self.sessions.is_empty() || !self.edits.is_empty()
    }

    /// The session of `plugin`.
    pub fn session(&self, plugin: &PluginRef) -> Option<&AraSessionDoc> {
        self.sessions.iter().find(|s| &s.plugin == plugin)
    }

    /// The edit a clip points at.
    pub fn edit_of(&self, audio: &AudioClipContent) -> Option<&AraEdit> {
        audio.ara.and_then(|id| self.edits.get(&id))
    }

    /// How many edits have a render that is older than the edit.
    pub fn out_of_date_renders(&self) -> usize {
        self.edits
            .values()
            .filter(|e| e.render_out_of_date())
            .count()
    }

    /// How many edits changed the signal (their generation is above 0) and have no saved render.
    pub fn missing_renders(&self) -> usize {
        self.edits
            .values()
            .filter(|e| e.render.is_none() && e.generation > 0)
            .count()
    }

    /// The pool assets the ARA data refers to: every edit's source asset and saved render.
    pub fn assets(&self) -> impl Iterator<Item = &str> {
        self.edits.values().flat_map(|e| {
            std::iter::once(e.asset.as_str()).chain(e.render.as_ref().map(|r| r.asset.as_str()))
        })
    }

    /// The bundle files (`Ara/<hash>.ara`) the sessions refer to.
    pub fn blobs(&self) -> impl Iterator<Item = &AraBlob> {
        self.sessions.iter().filter_map(|s| s.archive.as_ref())
    }

    /// The asset and offset `audio` (the content of `clip`) plays: its edit's saved render when
    /// that covers every source frame the clip reads, else its own asset.
    pub fn playing_source<'a>(
        &'a self,
        song: &Song,
        sample_rate: u32,
        clip: &Clip,
        audio: &'a AudioClipContent,
    ) -> PlayingSource<'a> {
        let own = PlayingSource::own(&audio.asset);
        let Some(render) = self.edit_of(audio).and_then(|e| e.render.as_ref()) else {
            return own;
        };
        let (lo, hi) = clip_source_span(song, sample_rate, clip, audio);
        if render.start <= lo && hi <= render.start.saturating_add(render.frames) {
            PlayingSource {
                asset: &render.asset,
                base: render.start,
            }
        } else {
            own
        }
    }
}

/// The asset a clip plays and where its source frames sit in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayingSource<'a> {
    /// The pool asset to read: the clip's own, or the saved render of its ARA edit.
    pub asset: &'a str,
    /// Source frame 0 of the clip's own asset is frame `-base` of `asset`: a render holding
    /// source frames from `start` has `base == start`; an own asset has 0.
    pub base: u64,
}

impl<'a> PlayingSource<'a> {
    /// A clip that reads its own asset.
    pub fn own(asset: &'a str) -> Self {
        Self { asset, base: 0 }
    }

    /// Whether this is a render rather than the clip's own asset.
    pub fn is_render(&self) -> bool {
        self.base != 0
    }

    /// The frame of [`PlayingSource::asset`] that holds source frame `source_frame`.
    pub fn frame(&self, source_frame: u64) -> u64 {
        source_frame.saturating_sub(self.base)
    }

    /// `audio` as the player reads it: the asset and the source offset replaced by the playing
    /// source's. Borrowed as it is when nothing changes. The warp markers and the fades are
    /// relative to the offset, so they stay as they are.
    pub fn played(&self, audio: &'a AudioClipContent) -> Cow<'a, AudioClipContent> {
        if self.asset == audio.asset && self.base == 0 {
            return Cow::Borrowed(audio);
        }
        let mut played = audio.clone();
        played.asset = self.asset.to_owned();
        played.source_offset = self.frame(audio.source_offset);
        Cow::Owned(played)
    }
}

/// The source frames `audio` (the content of `clip`) reads, `(first, end)`: the clip's span in
/// real time at the project rate, or the frames its warp map reads. A looped clip reads the
/// span of its first repetition again and again. Margins that a stretcher reads around the span
/// are not counted.
pub fn clip_source_span(
    song: &Song,
    sample_rate: u32,
    clip: &Clip,
    audio: &AudioClipContent,
) -> (u64, u64) {
    let length = clip.loop_length.map_or(clip.length, |n| n.min(clip.length));
    if let Some(job) = warp_job(song, sample_rate, clip.start, length, audio) {
        let (lo, hi) = job
            .knots
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), k| {
                (l.min(k.1), h.max(k.1))
            });
        if lo.is_finite() && hi.is_finite() {
            return (lo.floor().max(0.0) as u64, hi.ceil().max(0.0) as u64);
        }
    }
    let table = song.tempo_table();
    let map = table.map();
    let sr = f64::from(sample_rate);
    let frames = map
        .song_frame(clip.start + length, sr)
        .saturating_sub(map.song_frame(clip.start, sr));
    (
        audio.source_offset,
        audio.source_offset.saturating_add(frames),
    )
}

impl crate::RackDoc {
    /// The asset and offset `audio` (the content of `clip`) plays: see
    /// [`AraDoc::playing_source`].
    pub fn playing_source<'a>(
        &'a self,
        clip: &Clip,
        audio: &'a AudioClipContent,
    ) -> PlayingSource<'a> {
        self.ara
            .playing_source(&self.song, self.sample_rate, clip, audio)
    }
}

impl crate::RackDoc {
    /// How many audio clips of the song point at an ARA edit.
    pub fn ara_clip_count(&self) -> usize {
        let mut n = 0;
        crate::ara_cmd::for_each_audio_clip(self, |_, a| n += usize::from(a.ara.is_some()));
        n
    }
}
