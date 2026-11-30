//! The render flush: writing what the store holds into the project.
//!
//! The render store keeps edits' sound in memory (`app_core_ara_render.rs`); the project holds it
//! as ordinary pool assets, so that it opens, plays and bounces without the plugin. A buffer is
//! written
//!
//! * **at a save, an archive, a share, a template and a version** ([`AppCore::ara_flush_for_save`]):
//!   first the renders the song needs are waited for, bounded (a job that makes no progress for
//!   [`JOB_WAIT`] is given up, and the whole wait can be skipped through
//!   [`AppCore::ara_skip_render_wait`], which the notice of the interface stage holds); then every
//!   dirty buffer is written. What did not finish is saved as it is, marked out of date by its
//!   generation, and listed once in the notice ([`ara_unfinished_notice`]); it renders again by
//!   itself when the project is opened and the plugin is there.
//! * **early**, when the store is over its budget and the buffers it could let go of are dirty
//!   ([`AppCore::ara_write_early`], once per frame).
//!
//! A buffer is written the way a recording is (hash, WAV file, peaks), registered, and bound to
//! its edit by [`AraCommand::SyncRender`]. The saved render holds the buffer's first held range:
//! frames from the buffer's start up to the first gap, so that no silent hole is saved as sound.
//! The previous render of the edit is an orphan from then on and goes with the next prune; a buffer
//! that is clean (as saved) writes nothing, so a second save without changes writes no file.

use super::*;
use atomik_audio_file::AudioData;
use atomik_model::AssetMeta;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// The longest a render job is waited for without any progress, wall clock.
const JOB_WAIT: Duration = Duration::from_secs(30);

/// The notice after a save when renders were still running (`names`: the edits, once each).
pub(crate) fn ara_unfinished_notice(names: &[String]) -> String {
    match names {
        [one] => format!(
            "The ARA edit {one} was still rendering: it was saved as out of date and renders again when the project opens."
        ),
        many => format!(
            "The ARA edits {} were still rendering: they were saved as out of date and render again when the project opens.",
            many.join(", ")
        ),
    }
}

/// A wall-clock stamp for the bound of a wait; nothing here is audio.
#[allow(
    clippy::disallowed_methods,
    reason = "a wall-clock bound on a wait for render jobs; nothing here is audio"
)]
fn stamp() -> Instant {
    Instant::now()
}

impl<S: EngineSink> AppCore<S> {
    /// The switch that ends a save's wait for renders: whoever holds it (the notice of the
    /// interface, another thread) sets it and the wait stops at its next step.
    pub fn ara_skip_render_wait(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.ara.skip)
    }

    /// Waits for the renders the song needs (bounded), writes every dirty buffer into the
    /// project and returns the names of the edits whose render did not finish. See the module
    /// docs.
    pub(super) fn ara_flush_for_save(&mut self) -> Vec<String> {
        if self.ara.sessions.is_empty() && self.ara.store.is_empty() {
            return Vec::new();
        }
        self.ara.skip.store(false, Ordering::Relaxed);
        self.ara.flushing = true;
        let (mut last, mut moved) = (self.ara_render_stamp(), stamp());
        loop {
            self.ara_drive_all();
            self.plugins_poll_events();
            if self.ara.calc.values().all(BTreeSet::is_empty)
                || self.ara.skip.load(Ordering::Relaxed)
            {
                break;
            }
            let now = self.ara_render_stamp();
            if now != last {
                (last, moved) = (now, stamp());
            } else if moved.elapsed() >= JOB_WAIT {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.ara.flushing = false;
        let unfinished = self.ara_unfinished();
        for edit in self.ara.store.dirty() {
            self.ara_write_render(edit);
        }
        unfinished
    }

    /// What the wait watches for progress: the frames done by the running jobs and what the store
    /// holds.
    fn ara_render_stamp(&self) -> (u64, u64, usize) {
        let done: u64 = self
            .ara
            .sessions
            .values()
            .filter_map(|s| s.jobs.run.as_ref().map(|r| r.progress()))
            .sum();
        let jobs = self
            .ara
            .sessions
            .values()
            .filter(|s| s.jobs.active())
            .count();
        (done, self.ara.store.revisions(), jobs)
    }

    /// The edits (named for the notice) whose render the plugin's session could still make and
    /// has not: their buffer does not hold what their clips read.
    fn ara_unfinished(&self) -> Vec<String> {
        let mut names = Vec::new();
        for (plugin, s) in &self.ara.sessions {
            if s.state != AraSessionState::Ready || s.doc.is_none() {
                continue;
            }
            for view in self.ara_views(plugin, s) {
                if view.generation > 0 && crate::ara_sched::pending(&view) {
                    let name = self
                        .doc()
                        .ara
                        .edits
                        .get(&view.edit)
                        .and_then(|e| e.name.clone())
                        .unwrap_or_else(|| format!("Edit {}", view.edit.0));
                    names.push(format!("{} ({name})", self.ara_name(plugin)));
                }
            }
        }
        names
    }

    /// Writes the buffers the store could not keep within its budget (once per frame).
    pub(super) fn ara_write_early(&mut self) {
        for edit in std::mem::take(&mut self.ara.early) {
            self.ara_write_render(edit);
        }
    }

    /// Writes the buffer of `edit` into the project as its saved render. False when there is
    /// nothing to write or it could not be written (the reason is logged).
    fn ara_write_render(&mut self, edit: AraEditId) -> bool {
        if !self.doc().ara.edits.contains_key(&edit) {
            return false;
        }
        let Some((start, generation, channels)) = self.ara.store.save_part(edit) else {
            return false;
        };
        let rate = self.doc().sample_rate;
        let written = AudioData::new(rate, channels)
            .map_err(|e| e.to_string())
            .and_then(|data| {
                let mut bundle = self.import_bundle()?;
                bundle
                    .add_recording(&data, "ARA render")
                    .map_err(|e| e.to_string())
            });
        let info = match written {
            Ok(info) => info,
            Err(e) => {
                self.plugins.log(format!("ARA: cannot write a render: {e}"));
                return false;
            }
        };
        let registered = self.apply_command(Command::RegisterAsset {
            hash: info.hash.clone(),
            meta: AssetMeta {
                channels: info.channels,
                sample_rate: info.sample_rate,
                frames: info.frames,
                original_name: info.original_name.clone(),
            },
        });
        if let Err(e) = registered {
            self.plugins
                .log(format!("ARA: cannot register a render: {e}"));
            return false;
        }
        let synced = self.ara_data_sync(AraCommand::SyncRender {
            edit,
            render: Some(atomik_model::ara::AraRender {
                asset: info.hash,
                start,
                frames: info.frames,
                generation,
            }),
        });
        if synced {
            self.ara_render_saved(edit);
        }
        synced
    }
}
