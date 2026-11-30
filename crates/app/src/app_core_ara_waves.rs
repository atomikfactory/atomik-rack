//! The waveform of an ARA clip: what it plays, not what its file holds.
//!
//! The clip's header and body are drawn from the peaks of the file. A clip of an ARA edit plays
//! the edit's render, so its waveform has to follow it, while the render is being made too. The
//! views are handed, per clip, a [`PlayedWave`]: the key the peaks of the played sound are
//! stored under, where the sound starts in the clip's own source (`base`) and how many frames
//! it holds. Their painters shift the source frame of every pixel column by the base.
//!
//! * A render the store holds (live, or loaded from the project) gets a key of its own made
//!   from the edit and the buffer's revision, with a peak pyramid built from the frames up to
//!   the first gap and the buffer's samples shared as they are (no copy) for the deep zoom. The
//!   pyramid is built on a worker thread (`audio_import::spawn_ara_peaks`), never in a frame:
//!   the clip keeps drawing the peaks it had until the new ones arrive. A buffer that changes
//!   while a render runs is built again at most every [`REBUILD_SECS`] and never twice at once;
//!   the last state is always built once nothing is calculating. The peaks of a revision
//!   nobody draws any more are dropped.
//! * Without a buffer, a saved render the project holds is drawn from its own asset's peaks when
//!   the app has them.
//! * A clip with neither draws its own file.

use super::*;
use crate::audio_import::{AraPeaks, spawn_ara_peaks};
use atomik_model::ClipContent;
use atomik_ui::wave_paint::PlayedWave;

/// The shortest time between two builds of the peaks of a buffer that is still changing.
const REBUILD_SECS: f64 = 0.5;

/// What the views were given for an edit's buffer.
pub(super) struct Shown {
    revision: u64,
    key: String,
    base: u64,
    frames: u64,
    /// The frame clock when the peaks were asked for.
    at: f64,
}

/// The build of one edit's peaks that is running on a worker.
pub(super) struct Building {
    /// The frame clock when it started.
    at: f64,
}

impl<S: EngineSink> AppCore<S> {
    /// Gives the arrangement and the audio editor what the clips of ARA edits play (see the
    /// module docs). Cheap when nothing changed.
    pub(crate) fn show_ara_waves(&mut self) {
        if self.doc().ara.edits.is_empty() && self.ara.shown.is_empty() {
            return;
        }
        let calculating = self.ara_calculating();
        let edits: Vec<AraEditId> = self.doc().ara.edits.keys().copied().collect();
        for edit in &edits {
            self.show_buffer(*edit, calculating.contains(edit));
        }
        // What an edit that is gone, or whose buffer was let go of, had shown is dropped.
        let gone: Vec<AraEditId> = self
            .ara
            .shown
            .keys()
            .filter(|e| !edits.contains(e) || self.ara.store.wave(**e).is_none())
            .copied()
            .collect();
        for edit in gone {
            if let Some(old) = self.ara.shown.remove(&edit) {
                self.forget_wave(&old.key);
            }
        }
        let mut played = BTreeMap::new();
        let doc = self.doc();
        for track in &doc.song.tracks {
            for clip in track.lanes.iter().flat_map(|l| l.clips.iter()) {
                let ClipContent::Audio(a) = &clip.content else {
                    continue;
                };
                let Some(edit) = a.ara else { continue };
                let wave = match self.ara.shown.get(&edit) {
                    Some(s) => Some(PlayedWave {
                        key: s.key.clone(),
                        base: s.base,
                        frames: s.frames,
                    }),
                    None => {
                        let source = doc.playing_source(clip, a);
                        source.is_render().then(|| PlayedWave {
                            key: source.asset.to_string(),
                            base: source.base,
                            frames: doc.assets.get(source.asset).map_or(0, |meta| meta.frames),
                        })
                    }
                };
                if let Some(wave) = wave {
                    played.insert(clip.id, wave);
                }
            }
        }
        let open = self
            .audio_editor
            .clip()
            .and_then(|id| played.get(&id).cloned());
        self.audio_editor.set_played(open);
        self.arrangement.set_played(played);
    }

    /// Asks a worker for the peaks of `edit`'s buffer when it changed (throttled while the edit
    /// is being calculated, one build per edit at a time); [`AppCore::apply_ara_peaks`] hands
    /// them to the views.
    fn show_buffer(&mut self, edit: AraEditId, calculating: bool) {
        let Some((revision, start, frames, data)) = self.ara.store.wave(edit) else {
            return;
        };
        let now = self.ara.clock;
        let current = self.ara.shown.get(&edit);
        if current.is_some_and(|s| s.revision == revision) || self.ara.building.contains_key(&edit)
        {
            return;
        }
        if calculating && current.is_some_and(|s| now - s.at < REBUILD_SECS) {
            return;
        }
        let rate = self.doc().sample_rate;
        let built = AraPeaks {
            edit,
            revision,
            base: start,
            frames,
            data,
            peaks: None,
        };
        match spawn_ara_peaks(self.audio.tx.clone(), self.audio.generation, rate, built) {
            Ok(()) => {
                self.audio.pending += 1;
                self.ara.building.insert(edit, Building { at: now });
            }
            Err(e) => self.reject(format!("ARA waveform: cannot start the builder: {e}")),
        }
    }

    /// A worker's peaks of a document that was closed meanwhile: its build is over.
    pub(crate) fn ara_peaks_dropped(&mut self, edit: AraEditId) {
        self.ara.building.remove(&edit);
    }

    /// A worker built the peaks of a revision: the views get them when the edit is still there
    /// and the revision is newer than what they show.
    pub(crate) fn apply_ara_peaks(&mut self, built: AraPeaks) {
        let AraPeaks {
            edit,
            revision,
            base,
            frames,
            data,
            peaks,
        } = built;
        let started = self
            .ara
            .building
            .remove(&edit)
            .map_or(self.ara.clock, |b| b.at);
        let kept = self.doc().ara.edits.contains_key(&edit)
            && self.ara.store.wave(edit).is_some()
            && self
                .ara
                .shown
                .get(&edit)
                .is_none_or(|s| s.revision < revision);
        let Some(peaks) = peaks.filter(|_| kept) else {
            return;
        };
        let key = format!("ara:{}:{revision}", edit.0);
        self.arrangement.set_samples(&key, Arc::clone(&data));
        self.arrangement.set_peaks(&key, Arc::clone(&peaks));
        self.audio_editor.set_samples(&key, data);
        self.audio_editor.set_peaks(&key, peaks);
        let shown = Shown {
            revision,
            key,
            base,
            frames,
            at: started,
        };
        if let Some(old) = self.ara.shown.insert(edit, shown) {
            self.forget_wave(&old.key);
        }
    }

    /// Lets the views go of the peaks and samples of a revision that is no longer drawn.
    fn forget_wave(&mut self, key: &str) {
        self.arrangement.clear_peaks(key);
        self.audio_editor.clear_peaks(key);
    }

    /// The key the views hold the played sound of `edit` under (tests).
    #[doc(hidden)]
    pub fn ara_wave_key(&self, edit: AraEditId) -> Option<String> {
        self.ara.shown.get(&edit).map(|s| s.key.clone())
    }
}
