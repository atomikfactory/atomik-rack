//! ARA ender jobs in the app core: the scheduler's plan carried out.
//!
//! Every frame, for each Ready session, [`AppCore::ara_jobs`]
//!
//! 1. takes the result of the job that ran ([`ara_worker`](crate::ara_worker)): a patch goes to
//!    [`AppCore::ara_apply_patch`] (the clips play it from the next batch on), a failure is
//!    logged and the edit is not tried again until it changes;
//! 2. tells the scheduler ([`crate::ara_sched`]) what each edit of the plugin needs: the source
//!    frames its clips read inside what the plugin's own graph holds, and the frames whose render
//!    is valid at the edit's generation;
//! 3. carries out the plan: a cancelled job's worker is told to stop, and a job to start waits
//!    for the render instance and its region, then runs on a worker thread.
//!
//! # The render instance
//!
//! A session has at most one render instance: a detached instance of the plugin, bound to the
//! session's document with the playback-renderer role alone, made when the first job needs it (a
//! plugin in its own process starts without holding a frame up). It holds exactly one region,
//! the clip the job renders, and is active (offline mode) between jobs: a job for the same clip
//! needs nothing, a job for another clip deactivates it, sets the new region and activates it
//! again. While a job runs, the worker thread owns the processor; it comes back with the result.
//!
//! The instance is parked (deactivated, no region) before the plugin's graph changes (a clip was
//! moved, removed or trimmed, a source was replaced): the plugin must not lose a region that a
//! renderer still holds. The job that was running is cancelled and the scheduler plans it again.
//! The instance ends with the session (its document cannot close before it), and the job that
//! a crash interrupted is planned again after RELOAD because the scheduler starts from nothing.
//!
//! # What a clip shows
//!
//! [`AppCore::ara_calculating`] is the set of edits that have a job running or waiting for the
//! quiet time; the clips of those edits show the CALC chip (`calculating_clips`) and play what
//! they played before until the patch lands.

use super::graph::SongTempo;
use super::*;
use crate::ara_sched::{ClipSpan, EditView, Job, Scheduler, Trigger};
use crate::ara_worker::{self, Worker, WorkerJob};
use atomik_device_sdk::RunMode;
use atomik_model::ClipContent;
use atomik_model::ara::clip_source_span;
use atomik_plugin_ara::{ModificationId, RegionId, RenderError};
use atomik_plugin_host::{
    AraBinding, AraRoles, DetachedProcessor, DetachedTicket, InstanceId, InstantiateOptions,
    InstantiateRequest,
};
use std::time::Instant;

/// How long a worker is given to stop when its instance has to go.
pub(super) const STOP_WAIT: Duration = Duration::from_secs(5);
/// How long a destroyed instance is waited for before its document closes.
const LEAVE_WAIT: Duration = Duration::from_secs(5);
/// The same when the plugin's process is gone: nothing answers, the manager reaps what it can.
pub(super) const LEAVE_WAIT_LOST: Duration = Duration::from_millis(500);

/// The render instance of a session.
#[derive(Default)]
pub(super) enum Slot {
    /// None yet.
    #[default]
    None,
    /// The plugin is starting.
    Creating(DetachedTicket),
    /// Made.
    Ready(Inst),
    /// It could not be made (why): no job is run until the session starts again.
    Failed(String),
}

/// A made render instance.
pub(super) struct Inst {
    id: InstanceId,
    /// The audio half while no worker holds it; `None` while inactive.
    processor: Option<DetachedProcessor>,
    /// The clip whose region the instance renders.
    region: Option<ClipId>,
}

/// A job on a worker thread.
pub(super) struct Run {
    pub(super) job: Job,
    worker: Worker,
}

/// What a session's render jobs hold.
#[derive(Default)]
pub(super) struct Jobs {
    pub(super) sched: Scheduler,
    /// The plugin's reports since the last step.
    pub(super) triggers: Vec<Trigger>,
    slot: Slot,
    /// A job the scheduler started that waits for the instance.
    pub(super) waiting: Option<Job>,
    pub(super) run: Option<Run>,
    /// The asset each edit's buffer was made from.
    sources: BTreeMap<AraEditId, String>,
}

impl Run {
    /// Frames of the range the worker has done.
    pub(super) fn progress(&self) -> u64 {
        self.worker
            .progress
            .load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Jobs {
    /// Forgets what belonged to the plugin's process (see [`AppCore::ara_release_render`]).
    pub(super) fn forget(&mut self) {
        self.sched.reset();
        self.triggers.clear();
        self.waiting = None;
        self.run = None;
        self.slot = Slot::None;
    }

    /// Whether the session has a job running or waiting.
    pub(super) fn active(&self) -> bool {
        self.run.is_some() || self.waiting.is_some()
    }
}

/// A wall-clock stamp for the bound of a wait; nothing here is audio.
#[allow(
    clippy::disallowed_methods,
    reason = "a wall-clock bound on a wait for a worker thread; nothing here is audio"
)]
pub(super) fn now_wall() -> Instant {
    Instant::now()
}

/// Waits (bounded) for a worker to stop and takes what it handed back.
fn stop(worker: &mut Worker) -> Option<crate::ara_worker::Finished> {
    worker
        .cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let started = now_wall();
    while !worker.finished() && started.elapsed() < STOP_WAIT {
        std::thread::sleep(Duration::from_millis(1));
    }
    let done = worker.poll();
    worker.detach();
    done
}

impl<S: EngineSink> AppCore<S> {
    /// The edits that have a render job running or waiting (what the CALC chip shows for).
    pub fn ara_calculating(&self) -> BTreeSet<AraEditId> {
        self.ara.calc.values().flatten().copied().collect()
    }

    /// The per-frame job work of a session (see the module docs).
    pub(super) fn ara_jobs(&mut self, plugin: &PluginRef, s: &mut Session) {
        let ready = s.state == AraSessionState::Ready && s.doc.is_some() && s.resolved.is_some();
        if !ready {
            self.ara_set_calc(plugin, BTreeSet::new());
            return;
        }
        self.ara_poll_run(plugin, s);
        let views = self.ara_views(plugin, s);
        // A buffer made from another audio file (a relink, a rate conversion) is let go of.
        for view in &views {
            if let Some(asset) = self
                .doc()
                .ara
                .edits
                .get(&view.edit)
                .map(|e| e.asset.clone())
            {
                let before = s.jobs.sources.insert(view.edit, asset.clone());
                if before.is_some_and(|b| b != asset) {
                    self.ara.store.forget(view.edit);
                }
            }
        }
        let triggers = std::mem::take(&mut s.jobs.triggers);
        let plan = s
            .jobs
            .sched
            .step(self.ara.clock, self.ara.flushing, 1, &views, &triggers);
        for id in plan.cancel {
            if let Some(run) = s.jobs.run.as_ref().filter(|r| r.job.id == id) {
                run.worker
                    .cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if s.jobs.waiting.as_ref().is_some_and(|j| j.id == id) {
                s.jobs.waiting = None;
            }
        }
        if let Some(job) = plan.start.into_iter().next() {
            s.jobs.waiting = Some(job);
        }
        self.ara_advance(plugin, s);
        self.ara_set_calc(plugin, plan.busy);
    }

    /// Records which edits of `plugin` are calculating, and tells the arrangement on a change.
    fn ara_set_calc(&mut self, plugin: &PluginRef, busy: BTreeSet<AraEditId>) {
        let before = self.ara.calc.get(plugin);
        if busy.is_empty() && before.is_none() || before == Some(&busy) {
            return;
        }
        if busy.is_empty() {
            self.ara.calc.remove(plugin);
        } else {
            self.ara.calc.insert(plugin.clone(), busy);
        }
        self.show_warp_calc();
    }

    /// What each edit of `plugin` needs, as the scheduler reads it: only the clips the plugin's
    /// graph has a region for, and only the frames of the clip that region covers.
    pub(super) fn ara_views(&self, plugin: &PluginRef, s: &Session) -> Vec<EditView> {
        let Some(doc) = s.doc.as_ref() else {
            return Vec::new();
        };
        let graph = doc.graph();
        let d = self.doc();
        let rate = d.sample_rate;
        let mut views: BTreeMap<AraEditId, EditView> = d
            .ara
            .edits
            .iter()
            .filter(|(_, e)| &e.plugin == plugin)
            .map(|(id, e)| {
                (
                    *id,
                    EditView {
                        edit: *id,
                        generation: e.generation,
                        clips: Vec::new(),
                        valid: if e.generation > 0 {
                            self.ara_valid_ranges(*id)
                        } else {
                            Vec::new()
                        },
                        focus: None,
                    },
                )
            })
            .collect();
        if views.values().all(|v| v.generation == 0) {
            return views.into_values().collect();
        }
        let here = d.song.frame_clock(rate).at(self.position());
        for track in &d.song.tracks {
            for lane in &track.lanes {
                for clip in &lane.clips {
                    let ClipContent::Audio(audio) = &clip.content else {
                        continue;
                    };
                    let Some(id) = audio.ara else { continue };
                    let Some(view) = views.get_mut(&id) else {
                        continue;
                    };
                    let region = RegionId(clip.id.0);
                    let Some(spec) = graph.regions.get(&region) else {
                        continue;
                    };
                    if spec.modification != ModificationId(id.0)
                        || doc.region_handle(region).is_none()
                    {
                        continue;
                    }
                    let frames = d
                        .assets
                        .get(&d.ara.edits[&id].asset)
                        .map_or(0, |m| m.frames);
                    let (lo, hi) = clip_source_span(&d.song, rate, clip, audio);
                    let covered = spec.mod_start..spec.mod_start.saturating_add(spec.frames);
                    let span = lo.max(covered.start)..hi.min(covered.end).min(frames);
                    if span.start >= span.end {
                        continue;
                    }
                    if (spec.play_start..spec.play_start.saturating_add(spec.frames))
                        .contains(&here)
                    {
                        view.focus = Some(spec.mod_start + (here - spec.play_start));
                    }
                    view.clips.push(ClipSpan {
                        clip: clip.id,
                        span,
                    });
                }
            }
        }
        views.into_values().collect()
    }

    /// Takes the result of the running job, if it is in.
    fn ara_poll_run(&mut self, plugin: &PluginRef, s: &mut Session) {
        let Some(mut run) = s.jobs.run.take() else {
            return;
        };
        let Some(done) = run.worker.poll() else {
            s.jobs.run = Some(run);
            return;
        };
        run.worker.detach();
        let job = run.job;
        match &mut s.jobs.slot {
            Slot::Ready(inst) => inst.processor = Some(done.processor),
            // The instance was let go of meanwhile: the processor goes with it.
            _ => drop(done.processor),
        }
        match done.result {
            Ok(mut patch) => {
                s.jobs.sched.finished(job.id);
                let channels = self
                    .doc()
                    .ara
                    .edits
                    .get(&job.edit)
                    .and_then(|e| self.doc().assets.get(&e.asset))
                    .map_or(2, |m| usize::from(m.channels));
                // A mono source keeps the left channel of a stereo output.
                if channels == 1 && patch.channels.len() == 2 {
                    patch.channels.truncate(1);
                }
                self.ara_apply_patch(job.edit, job.generation, &patch);
            }
            Err(RenderError::Cancelled) => s.jobs.sched.finished(job.id),
            Err(e) => {
                s.jobs.sched.failed(job.id);
                self.plugins
                    .log(format!("ARA [{}] a render failed: {e}", plugin.id));
            }
        }
    }

    /// Starts the waiting job when the instance, its region and the worker can be had.
    fn ara_advance(&mut self, plugin: &PluginRef, s: &mut Session) {
        if s.jobs.run.is_some() {
            return;
        }
        let Some(job) = s.jobs.waiting.clone() else {
            return;
        };
        let give_up = |core: &mut Self, s: &mut Session, why: &str, retry: bool| {
            s.jobs.waiting = None;
            if retry {
                s.jobs.sched.finished(job.id);
            } else {
                s.jobs.sched.failed(job.id);
                core.plugins
                    .log(format!("ARA [{}] cannot render: {why}", plugin.id));
            }
        };
        // The instance.
        match std::mem::take(&mut s.jobs.slot) {
            Slot::None => {
                let (Some(resolved), Some(doc)) = (s.resolved.clone(), s.doc.as_ref()) else {
                    return give_up(self, s, "the plugin is not open", true);
                };
                let request = InstantiateRequest {
                    plugin: resolved,
                    state: None,
                    sample_rate: f64::from(self.doc().sample_rate),
                    mode: RunMode::Offline,
                    pinned: false,
                    powered: true,
                };
                let options = InstantiateOptions {
                    ara: Some(AraBinding {
                        document: doc.id(),
                        known: AraRoles::ALL,
                        assigned: AraRoles::PLAYBACK,
                    }),
                };
                match self
                    .plugins
                    .host
                    .manager()
                    .begin_create_detached(&request, options)
                {
                    Ok(ticket) => s.jobs.slot = Slot::Creating(ticket),
                    Err(e) => {
                        s.jobs.slot = Slot::Failed(e.to_string());
                        give_up(self, s, &e.to_string(), false);
                    }
                }
                return;
            }
            Slot::Creating(ticket) => {
                match self.plugins.host.manager().poll_create_detached(ticket) {
                    None => s.jobs.slot = Slot::Creating(ticket),
                    Some(Ok(handle)) => {
                        s.jobs.slot = Slot::Ready(Inst {
                            id: handle.id,
                            processor: None,
                            region: None,
                        });
                    }
                    Some(Err(e)) => {
                        s.jobs.slot = Slot::Failed(e.to_string());
                        give_up(self, s, &e.to_string(), false);
                    }
                }
                return;
            }
            Slot::Failed(why) => {
                s.jobs.slot = Slot::Failed(why.clone());
                return give_up(self, s, &why, false);
            }
            ready @ Slot::Ready(_) => s.jobs.slot = ready,
        }
        // The region.
        let region = RegionId(job.clip.0);
        let Some(handle) = s.doc.as_ref().and_then(|d| d.region_handle(region)) else {
            // The plugin's graph has not caught up with the song: the scheduler asks again.
            return give_up(self, s, "the clip has no region yet", true);
        };
        let Slot::Ready(inst) = &mut s.jobs.slot else {
            return;
        };
        if inst.processor.is_none() || inst.region != Some(job.clip) {
            let manager = self.plugins.host.manager();
            let prepared = (|| -> Result<(), String> {
                if let Some(p) = inst.processor.take() {
                    manager
                        .deactivate_detached(inst.id, p)
                        .map_err(|e| e.to_string())?;
                }
                inst.region = None;
                manager
                    .ara_set_playback_regions(inst.id, &[handle])
                    .map_err(|e| e.to_string())?;
                inst.region = Some(job.clip);
                inst.processor = Some(
                    manager
                        .activate_detached(inst.id, RunMode::Offline)
                        .map_err(|e| e.to_string())?,
                );
                Ok(())
            })();
            if let Err(why) = prepared {
                return give_up(self, s, &why, false);
            }
        }
        // The worker.
        let Some(spec) = s
            .doc
            .as_ref()
            .and_then(|d| d.graph().regions.get(&region).cloned())
        else {
            return give_up(self, s, "the clip has no region yet", true);
        };
        let d = self.doc();
        let channels = d
            .ara
            .edits
            .get(&job.edit)
            .and_then(|e| d.assets.get(&e.asset))
            .map_or(2, |m| usize::from(m.channels).clamp(1, 2));
        let work = WorkerJob {
            song_start: spec.play_start,
            source_offset: spec.mod_start,
            range: job.range.clone(),
            channels,
            rate: d.sample_rate,
            tempo: Box::new(SongTempo::of(d)),
        };
        let Slot::Ready(inst) = &mut s.jobs.slot else {
            return;
        };
        let Some(processor) = inst.processor.take() else {
            return;
        };
        match ara_worker::spawn(self.audio.tx.clone(), processor, work) {
            Ok(worker) => {
                self.audio.pending += 1;
                s.stats.renders += 1;
                s.stats.last_render = Some((job.range.start, job.range.end));
                s.jobs.waiting = None;
                s.jobs.run = Some(Run { job, worker });
            }
            Err(e) => {
                // The processor went with the closure and the instance with it.
                s.jobs.slot = Slot::None;
                give_up(self, s, &e.to_string(), false);
            }
        }
    }

    /// Whether the session's render instance holds a region or runs a job: it has to be parked
    /// before the plugin's graph changes.
    fn ara_render_busy(s: &Session) -> bool {
        s.jobs.run.is_some()
            || matches!(&s.jobs.slot, Slot::Ready(i) if i.region.is_some())
            || matches!(&s.jobs.slot, Slot::Creating(_))
    }

    /// Cancels the running job and takes the instance's regions away, so that the plugin may
    /// change its graph. The scheduler plans the cancelled job again.
    pub(super) fn ara_park_render(&mut self, s: &mut Session) {
        if let Some(mut run) = s.jobs.run.take() {
            let job = run.job.clone();
            if let Some(done) = stop(&mut run.worker)
                && let Slot::Ready(inst) = &mut s.jobs.slot
            {
                inst.processor = Some(done.processor);
            }
            s.jobs.sched.finished(job.id);
        }
        if let Some(job) = s.jobs.waiting.take() {
            s.jobs.sched.finished(job.id);
        }
        if let Slot::Ready(inst) = &mut s.jobs.slot {
            let manager = self.plugins.host.manager();
            if let Some(p) = inst.processor.take() {
                let _ = manager.deactivate_detached(inst.id, p);
            }
            if inst.region.take().is_some() {
                let _ = manager.ara_set_playback_regions(inst.id, &[]);
            }
        }
    }

    /// Whether [`AppCore::ara_park_render`] has anything to do.
    pub(super) fn ara_render_to_park(&self, s: &Session) -> bool {
        Self::ara_render_busy(s)
    }

    /// Ends the session's render side: the worker stops, the instance is destroyed and waited
    /// for (the document cannot close before it), and the scheduler forgets its jobs.
    pub(super) fn ara_release_render(&mut self, s: &mut Session) {
        let lost = s.doc.as_ref().is_some_and(|d| d.is_lost());
        // The editor goes first: its instance is bound to the same document.
        let editor_gone = self.ara_release_editor(s);
        let mut processor = None;
        if let Some(mut run) = s.jobs.run.take() {
            processor = stop(&mut run.worker).map(|d| d.processor);
        }
        let mut gone: Vec<InstanceId> = editor_gone.into_iter().collect();
        match std::mem::take(&mut s.jobs.slot) {
            Slot::Ready(inst) => {
                gone.push(inst.id);
                match inst.processor.or(processor.take()) {
                    Some(p) => drop(p),
                    None => {
                        let _ = self.plugins.host.manager().destroy_detached(inst.id);
                    }
                }
            }
            Slot::Creating(ticket) => self.plugins.host.manager().cancel_create_detached(ticket),
            Slot::None | Slot::Failed(_) => {}
        }
        drop(processor);
        if !gone.is_empty() {
            let started = now_wall();
            self.plugins_poll_events();
            while gone
                .iter()
                .any(|id| self.plugins.host.manager().is_detached(*id))
                && started.elapsed() < if lost { LEAVE_WAIT_LOST } else { LEAVE_WAIT }
            {
                std::thread::sleep(Duration::from_millis(1));
                self.plugins_poll_events();
            }
        }
        s.jobs.forget();
    }
}

#[cfg(test)]
impl<S: EngineSink> AppCore<S> {
    /// Makes every session's render instance fail to start, so that no job can run (a test of
    /// what a save does with renders that could not be made).
    #[doc(hidden)]
    pub fn ara_fail_render_instances(&mut self) {
        for s in self.ara.sessions.values_mut() {
            s.jobs.slot = Slot::Failed("a test made it fail".to_string());
        }
    }
}
