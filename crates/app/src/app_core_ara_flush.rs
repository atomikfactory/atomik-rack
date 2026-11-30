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

/// A save of the window that waits for renders: what it watches for progress.
pub(super) struct SaveWait {
    last: (u64, u64, usize),
    moved: Instant,
}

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
        // A save of the window waited already, frame by frame, and does not wait again.
        if !self.ara.waited {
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
        }
        let unfinished = self.ara_unfinished();
        for edit in self.ara.store.dirty() {
            self.ara_write_render(edit);
        }
        unfinished
    }

    /// A save of the window asks for the renders without waiting for them here: true when some
    /// are running or planned, in which case the jobs start without the quiet time and a notice
    /// with SAVE NOW is up. [`AppCore::ara_save_wait_over`] says when to go on.
    pub(crate) fn ara_begin_save_wait(&mut self) -> bool {
        if self.ara.calc.values().all(BTreeSet::is_empty) {
            return false;
        }
        self.ara.skip.store(false, Ordering::Relaxed);
        self.ara.flushing = true;
        self.ara.wait = Some(SaveWait {
            last: self.ara_render_stamp(),
            moved: stamp(),
        });
        self.ara_show_wait();
        // The jobs start now, without the quiet time.
        self.ara_drive_all();
        true
    }

    /// Whether a save that waits for renders can go on: nothing is calculating, the user chose
    /// SAVE NOW, or the running jobs made no progress for [`JOB_WAIT`]. Keeps the notice's
    /// numbers current while it waits.
    pub(crate) fn ara_save_wait_over(&mut self) -> bool {
        let Some(mut wait) = self.ara.wait.take() else {
            return true;
        };
        let busy = self.ara.calc.values().any(|s| !s.is_empty());
        let skipped = self.ara.skip.load(Ordering::Relaxed);
        let now = self.ara_render_stamp();
        if now != wait.last {
            (wait.last, wait.moved) = (now, stamp());
        }
        let over = !busy || skipped || wait.moved.elapsed() >= JOB_WAIT;
        if !over {
            self.ara.wait = Some(wait);
            self.ara_show_wait();
        }
        over
    }

    /// Ends the wait of a save of the window: the notice goes, the jobs go back to waiting for
    /// the quiet time. With `waited` the flush that follows does not wait again (see
    /// [`AppCore::ara_save_wait_used`]).
    pub(crate) fn ara_end_save_wait(&mut self, waited: bool) {
        self.ara.wait = None;
        self.ara.flushing = false;
        self.ara.waited = waited;
        self.ara_wait_banner(None);
    }

    /// The save that waited has started: the next flush waits for itself again.
    pub(crate) fn ara_save_wait_used(&mut self) {
        self.ara.waited = false;
    }

    /// Shows how far the renders a save waits for are.
    fn ara_show_wait(&mut self) {
        let edits = self.ara.calc.values().map(BTreeSet::len).sum();
        let (mut done, mut total) = (0u64, 0u64);
        for run in self
            .ara
            .sessions
            .values()
            .filter_map(|s| s.jobs.run.as_ref())
        {
            done += run.progress();
            total += run.job.range.end.saturating_sub(run.job.range.start);
        }
        let percent = (done.min(total) * 100).checked_div(total).unwrap_or(0) as u8;
        self.ara_wait_banner(Some(atomik_ui::BannerKind::RendersPending {
            edits,
            percent,
        }));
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
