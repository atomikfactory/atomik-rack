//! The render store: what the ARA edits sound like now, in memory.
//!
//! A render is audio in *source time* (see `atomik_model::ara`): frame `n` of an edit's buffer is
//! frame `start + n` of the edit's asset. The store keeps one [`EditBuffer`] per edit. A buffer
//! is filled from the saved render when the project loads (it shares the saved render's
//! allocation, so it costs nothing) and patched as renders finish ([`RenderStore::patch`]; the
//! render workers of `app_core_ara_jobs.rs` produce the patches).
//!
//! # What a buffer knows
//!
//! * the **generation** it was last patched at, and the **valid** ranges: the source frames made
//!   at that generation. A patch of a newer generation starts the valid ranges again from its own
//!   range, a patch of an older one is dropped. The scheduler asks what is not valid.
//! * the **held** ranges: source frames that hold sound of any generation. Sound that is nearly
//!   right plays rather than the unedited file; only the first held range, the one at the start of
//!   the buffer, is given to the song (see [`RenderStore::live`]).
//! * whether it is **dirty**: different from the saved render. Only a dirty buffer is given to
//!   the song; a clean one plays through the model's rule, as the saved render it is a copy of.
//!
//! # What a clip sounds like to the app
//!
//! [`AppCore::sound_of`] is the one place the readers of a clip's sound (normalise, strip silence,
//! the analysers, the audio editor, the audition) ask: the clip's playing source, in the order the
//! song itself follows: the live buffer where the store has one, else the saved render, else the
//! clip's own asset. The audio comes back **in source time** (frame `n` is frame `n` of the clip's
//! own asset, so every position a reader works with or finds stays valid), together with a key
//! that names what was read, for the caches of the readers: a new render is a new key.
//!
//! # The audio side
//!
//! A buffer handed to the engine is an immutable `Arc<[Vec<f32>]>`. A patch never writes into it:
//! it copies the buffer once, on the thread that applies the patch (never the audio thread),
//! writes the patch into the copy and swaps the new one in. The engine goes on reading the old one
//! until the song is submitted again, and drops its handle off the audio thread like any asset.
//! Nothing here runs on the audio path.
//!
//! # The memory budget
//!
//! The store may hold at most the session's audio budget ([`AppCore::audio_budget`]: a share of
//! the machine's memory reading, the same one the import limits follow; no limit where the
//! system does not tell). Buffers that share a saved render's allocation are not counted: the
//! asset cache already holds them. Over the budget, [`RenderStore::enforce`] lets go of clean
//! buffers first, least recently used first: they are read from the saved render again. A dirty
//! buffer cannot be let go of before it is saved: the store names the ones to write early (the
//! flush writes them, `app_core_ara_flush.rs`).

use super::AppCore;
use crate::sink::EngineSink;
use atomik_engine::{SongAsset, StreamSource};
use atomik_model::{AraEditId, AraRender, AudioClipContent, Clip, ClipId};
use atomik_plugin_ara::{Patch, RenderError};
use atomik_render::ara_live::{AraLive, LiveRender};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

/// Adds `r` to the sorted, disjoint, non-touching ranges `set`.
fn add_range(set: &mut Vec<Range<u64>>, r: Range<u64>) {
    if r.start >= r.end {
        return;
    }
    let mut merged = r;
    set.retain(|x| {
        let touches = x.start <= merged.end && merged.start <= x.end;
        if touches {
            merged = merged.start.min(x.start)..merged.end.max(x.end);
        }
        !touches
    });
    let at = set.partition_point(|x| x.start < merged.start);
    set.insert(at, merged);
}

/// What became of a patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PatchOutcome {
    /// The buffer changed: the song has to be submitted again.
    Applied,
    /// The patch is older than the edit (or than the buffer): it was dropped.
    Stale,
}

/// The buffer of one edit.
struct EditBuffer {
    /// The source frame of the first sample.
    start: u64,
    /// The samples in source time, one `Vec` per channel (immutable once shared).
    data: Arc<[Vec<f32>]>,
    /// The generation of the newest patch.
    generation: u64,
    /// Changes so far; the song's pool key of the buffer carries it.
    revision: u64,
    /// Source frames made at [`EditBuffer::generation`].
    valid: Vec<Range<u64>>,
    /// Source frames that hold sound of any generation.
    held: Vec<Range<u64>>,
    /// Different from the saved render.
    dirty: bool,
    /// Shares the allocation of a loaded asset (not counted).
    shared: bool,
    /// The store's use counter at the last patch or read: the eviction order.
    used: u64,
}

impl EditBuffer {
    fn frames(&self) -> u64 {
        self.data.first().map_or(0, Vec::len) as u64
    }

    fn bytes(&self) -> u64 {
        if self.shared {
            0
        } else {
            self.frames() * self.data.len() as u64 * 4
        }
    }
}

/// What the views draw for an edit: the buffer's revision, its start source frame, the frames from
/// there up to the first gap, and its shared samples.
pub(super) type WaveView = (u64, u64, u64, Arc<[Vec<f32>]>);

/// What [`RenderStore::enforce`] did and what it could not do.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Eviction {
    /// Buffers that were let go of (clean ones).
    pub evicted: Vec<AraEditId>,
    /// Dirty buffers that would have to be written out to get under the budget, oldest first.
    pub to_save: Vec<AraEditId>,
}

/// The render store (see the module docs).
#[derive(Default)]
pub(super) struct RenderStore {
    buffers: BTreeMap<AraEditId, EditBuffer>,
    tick: u64,
}

impl RenderStore {
    /// Whether no edit has a buffer.
    pub fn is_empty(&self) -> bool {
        self.buffers.is_empty()
    }

    /// Lets go of every buffer (a new project).
    pub fn clear(&mut self) {
        self.buffers.clear();
    }

    /// Whether `edit` has a buffer.
    #[cfg(test)]
    pub fn has(&self, edit: AraEditId) -> bool {
        self.buffers.contains_key(&edit)
    }

    /// Lets go of the buffers whose edit `keep` does not name.
    pub fn retain(&mut self, keep: impl Fn(AraEditId) -> bool) {
        self.buffers.retain(|id, _| keep(*id));
    }

    /// Fills the buffer of `edit` from its saved render, sharing the allocation of `asset`, when
    /// the edit has no buffer yet. The render is valid when it was made at `edit_generation`.
    /// Only a loaded memory asset can be adopted. True when a buffer was made.
    pub fn adopt_saved(
        &mut self,
        edit: AraEditId,
        edit_generation: u64,
        render: &AraRender,
        asset: &SongAsset,
    ) -> bool {
        let SongAsset::Memory { data, frames, .. } = asset else {
            return false;
        };
        if self.buffers.contains_key(&edit) || *frames == 0 {
            return false;
        }
        let range = render.start..render.start.saturating_add(*frames);
        let mut valid = Vec::new();
        if render.generation == edit_generation {
            add_range(&mut valid, range.clone());
        }
        let mut held = Vec::new();
        add_range(&mut held, range);
        self.tick += 1;
        self.buffers.insert(
            edit,
            EditBuffer {
                start: render.start,
                data: Arc::clone(data),
                generation: render.generation,
                revision: 0,
                valid,
                held,
                dirty: false,
                shared: true,
                used: self.tick,
            },
        );
        true
    }

    /// Writes `patch`, made at `patch_generation`, into the buffer of `edit` (made if there is
    /// none). `edit_generation` is the edit's own: a patch older than that, or than the buffer, is
    /// dropped.
    ///
    /// # Errors
    /// The patch has another channel count than the buffer, or cannot be written into it; the
    /// buffer is as it was.
    pub fn patch(
        &mut self,
        edit: AraEditId,
        edit_generation: u64,
        patch_generation: u64,
        patch: &Patch,
    ) -> Result<PatchOutcome, RenderError> {
        let own = self.buffers.get(&edit).map_or(0, |b| b.generation);
        if patch_generation < edit_generation || patch_generation < own {
            return Ok(PatchOutcome::Stale);
        }
        if patch.channels.is_empty() || patch.frames() == 0 {
            return Err(RenderError::Invalid("an empty patch".to_string()));
        }
        let (start, end) = match self.buffers.get(&edit) {
            Some(b) => (
                b.start.min(patch.start),
                (b.start + b.frames()).max(patch.end()),
            ),
            None => (patch.start, patch.end()),
        };
        let frames = usize::try_from(end - start).map_err(|_| RenderError::TooLarge)?;
        let channels = patch.channels.len();
        if let Some(b) = self.buffers.get(&edit)
            && b.data.len() != channels
        {
            return Err(RenderError::Invalid(format!(
                "a patch of {channels} channels into a buffer of {}",
                b.data.len()
            )));
        }
        // One copy per patch, off the audio thread: the engine may be reading the old buffer.
        let mut data: Vec<Vec<f32>> = Vec::with_capacity(channels);
        for c in 0..channels {
            let mut v = Vec::new();
            v.try_reserve_exact(frames)
                .map_err(|_| RenderError::TooLarge)?;
            v.resize(frames, 0.0);
            if let Some(b) = self.buffers.get(&edit) {
                let at = (b.start - start) as usize;
                v[at..at + b.data[c].len()].copy_from_slice(&b.data[c]);
            }
            data.push(v);
        }
        patch.apply(start, &mut data)?;
        self.tick += 1;
        let tick = self.tick;
        let range = patch.start..patch.end();
        let b = self.buffers.entry(edit).or_insert_with(|| EditBuffer {
            start,
            data: Arc::from(Vec::new()),
            generation: patch_generation,
            revision: 0,
            valid: Vec::new(),
            held: Vec::new(),
            dirty: true,
            shared: false,
            used: tick,
        });
        b.start = start;
        b.data = data.into();
        if patch_generation > b.generation {
            b.generation = patch_generation;
            b.valid.clear();
        }
        add_range(&mut b.valid, range.clone());
        add_range(&mut b.held, range);
        b.revision += 1;
        b.dirty = true;
        b.shared = false;
        b.used = tick;
        Ok(PatchOutcome::Applied)
    }

    /// The valid ranges of `edit`'s buffer: what the scheduler does not need to render.
    pub fn valid(&self, edit: AraEditId) -> &[Range<u64>] {
        self.buffers.get(&edit).map_or(&[], |b| b.valid.as_slice())
    }

    /// The generation of `edit`'s buffer, if it has one.
    pub fn generation(&self, edit: AraEditId) -> Option<u64> {
        self.buffers.get(&edit).map(|b| b.generation)
    }

    /// Whether `edit`'s buffer differs from the saved render.
    #[cfg(test)]
    pub fn is_dirty(&self, edit: AraEditId) -> bool {
        self.buffers.get(&edit).is_some_and(|b| b.dirty)
    }

    /// The dirty buffers: what a save has to write.
    pub fn dirty(&self) -> Vec<AraEditId> {
        self.buffers
            .iter()
            .filter(|(_, b)| b.dirty)
            .map(|(id, _)| *id)
            .collect()
    }

    /// The samples of `edit`'s buffer, to write them out, with the source frame of the first one
    /// and the generation.
    pub fn snapshot(&self, edit: AraEditId) -> Option<(u64, u64, SongAsset)> {
        self.buffers.get(&edit).map(|b| {
            (
                b.start,
                b.generation,
                SongAsset::memory(Arc::clone(&b.data)),
            )
        })
    }

    /// Lets go of the buffer of `edit` (it was made from other audio).
    pub fn forget(&mut self, edit: AraEditId) {
        self.buffers.remove(&edit);
    }

    /// What a save writes of `edit`'s buffer: the source frame of its first sample, the
    /// generation and the samples of its first held range (up to the first gap, so that no hole of
    /// silence is saved as sound).
    pub fn save_part(&self, edit: AraEditId) -> Option<(u64, u64, Vec<Vec<f32>>)> {
        let b = self.buffers.get(&edit)?;
        let keep = usize::try_from(b.held.first()?.end.checked_sub(b.start)?).ok()?;
        if keep == 0 {
            return None;
        }
        Some((
            b.start,
            b.generation,
            b.data
                .iter()
                .map(|c| c[..keep.min(c.len())].to_vec())
                .collect(),
        ))
    }

    /// The sum of the buffers' revisions: moves whenever a patch lands.
    pub fn revisions(&self) -> u64 {
        self.buffers.values().map(|b| b.revision).sum()
    }

    /// The buffer of `edit` was saved as the render [`RenderStore::save_part`] gave: it is clean,
    /// and the saved render plays through the model's rule from now on. What lay beyond the first
    /// gap was not saved and is let go of with its coverage.
    pub fn mark_saved(&mut self, edit: AraEditId) {
        let Some(b) = self.buffers.get_mut(&edit) else {
            return;
        };
        b.dirty = false;
        let Some(first) = b.held.first().cloned() else {
            return;
        };
        let keep = usize::try_from(first.end - b.start).unwrap_or(usize::MAX);
        if keep < b.frames() as usize {
            let data: Vec<Vec<f32>> = b.data.iter().map(|c| c[..keep].to_vec()).collect();
            b.data = data.into();
            b.held.truncate(1);
            b.valid.retain(|r| r.end <= first.end);
            b.revision += 1;
        }
    }

    /// Bytes the store holds (buffers that share a loaded asset are not counted).
    pub fn bytes(&self) -> u64 {
        self.buffers.values().map(EditBuffer::bytes).sum()
    }

    /// Brings the store under `budget` bytes (see the module docs): clean buffers go first, the
    /// least recently used first. `None` is no limit.
    pub fn enforce(&mut self, budget: Option<u64>) -> Eviction {
        let mut out = Eviction::default();
        let Some(budget) = budget else {
            return out;
        };
        let mut total = self.bytes();
        let mut by_age: Vec<(u64, AraEditId)> =
            self.buffers.iter().map(|(id, b)| (b.used, *id)).collect();
        by_age.sort_unstable();
        for (_, id) in &by_age {
            if total <= budget {
                return out;
            }
            let b = &self.buffers[id];
            if b.dirty || b.shared {
                continue;
            }
            total -= b.bytes();
            self.buffers.remove(id);
            out.evicted.push(*id);
        }
        for (_, id) in by_age {
            if total <= budget {
                break;
            }
            if let Some(b) = self.buffers.get(&id).filter(|b| b.dirty) {
                total -= b.bytes();
                out.to_save.push(id);
            }
        }
        out
    }

    /// What the views draw for `edit`: the buffer's revision, the source frame it starts at, the
    /// frames from there up to the first gap in what it holds, and its samples (shared, not
    /// copied). `None` without a buffer or while it holds nothing.
    pub fn wave(&self, edit: AraEditId) -> Option<WaveView> {
        let b = self.buffers.get(&edit)?;
        let first = b.held.first()?;
        let frames = first.end.checked_sub(b.start)?;
        (frames > 0).then(|| (b.revision, b.start, frames, Arc::clone(&b.data)))
    }

    /// The buffers the song plays: every dirty one, as far as its first held range reaches.
    pub fn live(&self) -> AraLive {
        let mut live = AraLive::new();
        for (id, b) in &self.buffers {
            let Some(first) = b.held.first().filter(|_| b.dirty) else {
                continue;
            };
            live.insert(
                *id,
                LiveRender {
                    start: b.start,
                    frames: first.end - b.start,
                    generation: b.generation,
                    revision: b.revision,
                    asset: SongAsset::memory(Arc::clone(&b.data)),
                },
            );
        }
        live
    }
}

/// An asset seen in source time: frame `n` of the view is frame `n - base` of the asset, and the
/// frames before `base` are silence. A clip's playing source is a render that starts at `base`;
/// the readers work in the frames of the clip's own asset.
struct SourceView {
    inner: SongAsset,
    base: u64,
}

impl StreamSource for SourceView {
    fn read(&self, start_frame: u64, out: &mut [Vec<f32>]) -> usize {
        let want = out.first().map_or(0, Vec::len);
        let mut done = 0;
        if start_frame < self.base {
            done = usize::try_from(self.base - start_frame).map_or(want, |n| n.min(want));
            for channel in out.iter_mut() {
                channel[..done].fill(0.0);
            }
        }
        if done >= want {
            return done;
        }
        let at = start_frame + done as u64 - self.base;
        let n = (want - done) as u64;
        match &self.inner {
            SongAsset::Memory { data, frames, .. } => {
                let hi = (*frames).min(at.saturating_add(n));
                if hi <= at {
                    return done;
                }
                let len = (hi - at) as usize;
                for (o, c) in out.iter_mut().zip(data.iter()) {
                    o[done..done + len].copy_from_slice(&c[at as usize..hi as usize]);
                }
                done + len
            }
            SongAsset::Stream { source, .. } => {
                let mut part: Vec<Vec<f32>> = out.iter().map(|_| vec![0.0; want - done]).collect();
                let got = source.read(at, &mut part).min(want - done);
                for (o, p) in out.iter_mut().zip(&part) {
                    o[done..done + got].copy_from_slice(&p[..got]);
                }
                done + got
            }
        }
    }
}

impl<S: EngineSink> AppCore<S> {
    /// The audio `audio` (the content of `clip`) plays, in source time, and the name of what was
    /// read (see the module docs). `None` when that audio is not loaded.
    pub(super) fn sound_of(
        &self,
        clip: &Clip,
        audio: &AudioClipContent,
    ) -> Option<(SongAsset, String)> {
        let own = || {
            self.audio
                .assets
                .get(&audio.asset)
                .map(|a| (a.clone(), audio.asset.clone()))
        };
        if audio.ara.is_none() {
            return own();
        }
        let live = self.ara_live();
        let doc = self.doc();
        let ara = live.overlay(&doc.ara);
        let source = ara.playing_source(&doc.song, doc.sample_rate, clip, audio);
        let found = self
            .audio
            .assets
            .get(source.asset)
            .or_else(|| live.asset(source.asset).map(|(_, a)| a));
        match found {
            Some(asset) if source.is_render() => Some((
                SongAsset::stream(
                    source.base.saturating_add(asset.frames()),
                    asset.channels(),
                    Arc::new(SourceView {
                        inner: asset.clone(),
                        base: source.base,
                    }),
                ),
                source.asset.to_owned(),
            )),
            Some(asset) => Some((asset.clone(), source.asset.to_owned())),
            // A render that is not loaded: the clip's own sound is the next best.
            None => own(),
        }
    }

    /// [`AppCore::sound_of`] for the clip `id` (a take of a comp included).
    pub(super) fn sound_of_clip(&self, id: ClipId) -> Option<(SongAsset, String)> {
        let (_, clip) = self.doc().song.clip_or_take(id)?;
        let atomik_model::ClipContent::Audio(a) = &clip.content else {
            return None;
        };
        self.sound_of(clip, a)
    }

    /// The buffers the song plays now (see [`RenderStore::live`]).
    pub fn ara_live(&self) -> AraLive {
        self.ara.store.live()
    }

    /// Brings the store in line with the document: lets go of the buffers of edits that are gone
    /// (an edit the undo history holds keeps its buffer), fills the buffer of an edit from its
    /// saved render once that asset is loaded, and brings the store under its budget. Called by
    /// every [`AppCore::submit_song`], before the warps are synced.
    pub(super) fn sync_ara_renders(&mut self) {
        if self.ara.store.is_empty() && self.doc().ara.edits.is_empty() {
            return;
        }
        let held = self.document.ara_edits_in_history();
        let doc = self.document.doc();
        self.ara
            .store
            .retain(|id| doc.ara.edits.contains_key(&id) || held.contains_key(&id));
        for (id, edit) in &doc.ara.edits {
            if let Some(render) = &edit.render
                && let Some(asset) = self.audio.assets.get(&render.asset)
            {
                self.ara
                    .store
                    .adopt_saved(*id, edit.generation, render, asset);
            }
        }
        let budget = self.audio_budget();
        let eviction = self.ara.store.enforce(budget);
        self.ara.early.extend(eviction.to_save);
    }

    /// A render finished: writes `patch`, made at `generation`, into the buffer of `edit` and
    /// submits the song again so that the clips play it. False when the patch was dropped (an
    /// edit that is gone, an older generation) or could not be written.
    pub fn ara_apply_patch(&mut self, edit: AraEditId, generation: u64, patch: &Patch) -> bool {
        let Some(own) = self.doc().ara.edits.get(&edit).map(|e| e.generation) else {
            return false;
        };
        match self.ara.store.patch(edit, own, generation, patch) {
            Ok(PatchOutcome::Applied) => {
                let budget = self.audio_budget();
                let eviction = self.ara.store.enforce(budget);
                self.ara.early.extend(eviction.to_save);
                self.submit_song(false);
                true
            }
            Ok(PatchOutcome::Stale) => false,
            Err(e) => {
                self.reject(format!("ARA render: {e}"));
                false
            }
        }
    }

    // The seam of the render scheduler (`ara_sched.rs`, `app_core_ara_jobs.rs`) and the save flush
    // (`app_core_ara_flush.rs`).

    /// The source frames of `edit` whose buffer holds sound made at the edit's current
    /// generation: what the scheduler does not have to render again. An edit with no buffer
    /// (its saved render is not loaded, or too large to be) is valid where its saved render is,
    /// when that was made at the edit's generation.
    #[allow(clippy::single_range_in_vec_init)]
    pub fn ara_valid_ranges(&self, edit: AraEditId) -> Vec<Range<u64>> {
        let Some(own) = self.doc().ara.edits.get(&edit) else {
            return Vec::new();
        };
        match self.ara.store.generation(edit) {
            Some(buffer) if buffer == own.generation => self.ara.store.valid(edit).to_vec(),
            Some(_) => Vec::new(),
            None => own
                .render
                .as_ref()
                .filter(|r| r.generation == own.generation)
                .map(|r| vec![r.start..r.start.saturating_add(r.frames)])
                .unwrap_or_default(),
        }
    }

    /// The edits whose buffer is newer than the saved render: what a save has to write.
    pub fn ara_dirty_renders(&self) -> Vec<AraEditId> {
        self.ara.store.dirty()
    }

    /// The buffer of `edit` as a save writes it: the source frame of its first sample, the
    /// generation it was made at and the samples.
    pub fn ara_render_snapshot(&self, edit: AraEditId) -> Option<(u64, u64, SongAsset)> {
        self.ara.store.snapshot(edit)
    }

    /// The buffer of `edit` was saved as a render that holds exactly its frames (the document has
    /// the new [`AraRender`]): it plays through the model's rule from now on.
    pub fn ara_render_saved(&mut self, edit: AraEditId) {
        self.ara.store.mark_saved(edit);
        self.submit_song(false);
    }

    /// The memory the render store holds, in bytes (see the module docs for what is counted).
    pub fn ara_store_bytes(&self) -> u64 {
        self.ara.store.bytes()
    }
}

#[cfg(test)]
#[path = "app_core_ara_render_tests.rs"]
mod tests;
