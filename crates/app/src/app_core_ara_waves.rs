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
//!   the first gap and the buffer's samples shared as they are (no copy) for the deep zoom. A
//!   buffer that changes while a render runs is built again at most every
//!   [`REBUILD_SECS`]; the last state is always built once nothing is calculating. The
//!   peaks of a revision nobody draws any more are dropped.
//! * Without a buffer, a saved render the project holds is drawn from its own asset's peaks when
//!   the app has them.
//! * A clip with neither draws its own file.

use super::*;
use atomik_audio_file::{AudioData, PeakPyramid};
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
    /// The frame clock when the peaks were built.
    at: f64,
}

impl<S: EngineSink> AppCore<S> {
    /// Gives the arrangement and the audio editor what the clips of ARA edits play (see the
    /// module docs). Cheap when nothing changed.
    pub(super) fn show_ara_waves(&mut self) {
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

    /// Builds the peaks of `edit`'s buffer for the views when it changed (throttled while the
    /// edit is being calculated).
    fn show_buffer(&mut self, edit: AraEditId, calculating: bool) {
        let Some((revision, start, frames, data)) = self.ara.store.wave(edit) else {
            return;
        };
        let now = self.ara.clock;
        let current = self.ara.shown.get(&edit);
        if current.is_some_and(|s| s.revision == revision) {
            return;
        }
        if calculating && current.is_some_and(|s| now - s.at < REBUILD_SECS) {
            return;
        }
        let rate = self.doc().sample_rate;
        let planar: Vec<Vec<f32>> = data
            .iter()
            .map(|c| c[..(frames as usize).min(c.len())].to_vec())
            .collect();
        let Some(peaks) = AudioData::new(rate, planar)
            .ok()
            .and_then(|d| PeakPyramid::build(&d).ok())
        else {
            return;
        };
        let key = format!("ara:{}:{revision}", edit.0);
        let peaks = Arc::new(peaks);
        self.arrangement.set_samples(&key, Arc::clone(&data));
        self.arrangement.set_peaks(&key, Arc::clone(&peaks));
        self.audio_editor.set_samples(&key, data);
        self.audio_editor.set_peaks(&key, peaks);
        let shown = Shown {
            revision,
            key,
            base: start,
            frames,
            at: now,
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
