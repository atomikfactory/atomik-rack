//! The ARA render scheduler: which stretches of which edits to render now.
//!
//! [`Scheduler::step`] is a pure function of what it is given and of what it remembers from the
//! steps before: the edits (the generation, the source frames the clips read, the frames whose
//! render is already valid), the plug-in's reports since the last step, and the time. It returns
//! the jobs to start and the jobs to cancel. It reads no clock and touches no plug-in, so the
//! tests move the time by hand; the app core feeds it once per frame and runs what it returns
//! (`app_core_ara_jobs.rs`).
//!
//! # The rules
//!
//! * **Only what is read and not valid.** The need of an edit is the union of the source spans
//!   its clips read, minus the valid ranges of its buffer. Trimming a clip outward adds the
//!   missing part to the need and nothing else; moving, looping, reversing or warping a clip
//!   changes no source span, so nothing is rendered. An edit whose generation is 0 has not
//!   changed the sound and is never rendered.
//! * **Coalescing.** A job starts when the edit has been quiet for [`COALESCE_SECS`]: every
//!   report of the plug-in, every new generation and every new part of the need restarts the
//!   wait. A drag in the plug-in's window fires many reports and starts one job after it.
//! * **Cancelling.** A running job is cancelled when its edit is gone, when its generation is
//!   older than the edit's, or when a report arrives over its range. What the edit needs is then
//!   planned again, from the whole of it.
//! * **Order.** Stretches of the clip under the playhead go first. A job is one stretch of one
//!   clip, widened to whole 64-frame blocks inside the clip's span.
//! * **Slots.** At most `slots` jobs run at once (one per session: the session has one render
//!   instance).
//! * **Failure.** A job that failed is not tried again until the edit's generation changes or
//!   the plug-in reports again, so a plug-in that cannot render does not loop.

use atomik_core::BATCH;
use atomik_model::{AraEditId, ClipId};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// How long an edit is quiet before its job starts, in seconds.
pub const COALESCE_SECS: f64 = 0.15;

/// The frames of one block.
const BLOCK: u64 = BATCH as u64;

/// What one clip of an edit reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipSpan {
    /// The clip (the plug-in's region of it renders the job).
    pub clip: ClipId,
    /// The source frames it reads and the plug-in's region covers.
    pub span: Range<u64>,
}

/// What the scheduler is told of one edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditView {
    /// The edit.
    pub edit: AraEditId,
    /// Its generation.
    pub generation: u64,
    /// The clips that read it.
    pub clips: Vec<ClipSpan>,
    /// The source frames whose render is valid at the generation.
    pub valid: Vec<Range<u64>>,
    /// The source frame under the playhead, when it is inside one of the clips.
    pub focus: Option<u64>,
}

/// A report of the plug-in: the edit's sound changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Trigger {
    /// The edit.
    pub edit: AraEditId,
    /// The source frames it changed; `None` is all of them.
    pub range: Option<Range<u64>>,
    /// When it came, in seconds.
    pub at: f64,
}

/// One render to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// Names the job in [`Plan::cancel`] and [`Scheduler::finished`].
    pub id: u64,
    /// The edit.
    pub edit: AraEditId,
    /// The clip whose region renders it.
    pub clip: ClipId,
    /// The generation it renders: its patch carries it.
    pub generation: u64,
    /// The source frames, whole blocks inside the clip's span.
    pub range: Range<u64>,
}

/// What a step decided.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Jobs to start.
    pub start: Vec<Job>,
    /// Ids of running jobs to cancel.
    pub cancel: Vec<u64>,
    /// The edits that are being calculated or are waiting to be (what a clip shows CALC for).
    pub busy: BTreeSet<AraEditId>,
}

/// What the scheduler remembers of one edit.
#[derive(Debug, Default)]
struct Seen {
    generation: u64,
    /// When the edit last got something new to render.
    last_event: f64,
    /// Everything of the need the scheduler has seen at this generation: a part that is not here
    /// is new and restarts the wait.
    known: Vec<Range<u64>>,
}

/// The scheduler (see the module docs).
#[derive(Debug, Default)]
pub struct Scheduler {
    next: u64,
    running: Vec<Job>,
    seen: BTreeMap<AraEditId, Seen>,
    /// The generation at which an edit's last job failed.
    failed: BTreeMap<AraEditId, u64>,
}

impl Scheduler {
    /// The jobs the scheduler counts as running.
    pub fn running(&self) -> &[Job] {
        &self.running
    }

    /// The job `id` is over, whatever became of it: its slot is free.
    pub fn finished(&mut self, id: u64) {
        self.running.retain(|j| j.id != id);
    }

    /// The job `id` failed: its edit is not rendered again until it changes.
    pub fn failed(&mut self, id: u64) {
        if let Some(job) = self.running.iter().find(|j| j.id == id) {
            self.failed.insert(job.edit, job.generation);
        }
        self.finished(id);
    }

    /// Forgets everything (the plug-in's side was lost: the jobs are gone with it).
    pub fn reset(&mut self) {
        self.running.clear();
        self.seen.clear();
        self.failed.clear();
    }

    /// One step. `eager` starts jobs without the quiet wait (a save is waiting for them).
    pub fn step(
        &mut self,
        now: f64,
        eager: bool,
        slots: usize,
        edits: &[EditView],
        triggers: &[Trigger],
    ) -> Plan {
        let mut plan = Plan::default();
        // What the plug-in reported: the wait starts again, and a failure is forgiven.
        for t in triggers {
            let seen = self.seen.entry(t.edit).or_default();
            seen.last_event = seen.last_event.max(t.at);
            self.failed.remove(&t.edit);
        }
        // Jobs that are no longer wanted.
        let live: BTreeMap<AraEditId, &EditView> = edits.iter().map(|e| (e.edit, e)).collect();
        let before = std::mem::take(&mut self.running);
        for job in before {
            let stale = live.get(&job.edit).is_none_or(|e| {
                job.generation < e.generation
                    || triggers
                        .iter()
                        .any(|t| t.edit == job.edit && over(&t.range, &job.range))
            });
            if stale {
                plan.cancel.push(job.id);
            } else {
                self.running.push(job);
            }
        }
        self.seen.retain(|edit, _| live.contains_key(edit));
        self.failed.retain(|edit, _| live.contains_key(edit));

        for view in edits {
            if view.generation == 0 {
                continue;
            }
            let seen = self.seen.entry(view.edit).or_default();
            if seen.generation != view.generation {
                seen.generation = view.generation;
                seen.last_event = seen.last_event.max(now);
                seen.known.clear();
            }
            let running: Vec<Range<u64>> = self
                .running
                .iter()
                .filter(|j| j.edit == view.edit && j.generation == view.generation)
                .map(|j| j.range.clone())
                .collect();
            let pieces = need(view, &running);
            let wanted: Vec<Range<u64>> = pieces.iter().map(|(_, r)| r.clone()).collect();
            // A part of the need nobody has seen restarts the wait.
            if !subtract(&wanted, &seen.known).is_empty() {
                seen.last_event = seen.last_event.max(now);
                for r in &wanted {
                    add(&mut seen.known, r.clone());
                }
            }
            let failed = self.failed.get(&view.edit) == Some(&view.generation);
            if !failed && (!pieces.is_empty() || !running.is_empty()) {
                plan.busy.insert(view.edit);
            }
            if failed || pieces.is_empty() {
                continue;
            }
            if !eager && now - seen.last_event < COALESCE_SECS {
                continue;
            }
            let mut pieces = pieces;
            pieces.sort_by_key(|(_, r)| (view.focus.is_none_or(|f| !r.contains(&f)), r.start));
            for (clip, range) in pieces {
                if self.running.len() >= slots {
                    break;
                }
                self.next += 1;
                let job = Job {
                    id: self.next,
                    edit: view.edit,
                    clip,
                    generation: view.generation,
                    range,
                };
                self.running.push(job.clone());
                plan.start.push(job);
            }
        }
        plan
    }
}

/// Whether `view` still needs something rendered: a clip reads frames the buffer does not hold
/// at the edit's generation. An edit that never changed the sound needs nothing.
pub fn pending(view: &EditView) -> bool {
    view.generation > 0 && !need(view, &[]).is_empty()
}

/// The stretches `view` still needs, one per clip and gap, widened to whole blocks inside the
/// clip's span, without what `running` already renders.
fn need(view: &EditView, running: &[Range<u64>]) -> Vec<(ClipId, Range<u64>)> {
    let mut out = Vec::new();
    let mut claimed: Vec<Range<u64>> = Vec::new();
    for clip in &view.clips {
        if clip.span.start >= clip.span.end {
            continue;
        }
        let mut gaps = vec![clip.span.clone()];
        gaps = subtract(&gaps, &view.valid);
        gaps = subtract(&gaps, &claimed);
        add(&mut claimed, clip.span.clone());
        gaps = subtract(&gaps, running);
        for g in gaps {
            let start = (g.start / BLOCK * BLOCK).max(clip.span.start);
            let end = (g.end.div_ceil(BLOCK) * BLOCK).min(clip.span.end);
            if start < end {
                out.push((clip.clip, start..end));
            }
        }
    }
    out
}

/// Whether a report's range (`None`: everything) touches `job`.
fn over(report: &Option<Range<u64>>, job: &Range<u64>) -> bool {
    report
        .as_ref()
        .is_none_or(|r| r.start < job.end && job.start < r.end)
}

/// Adds `r` to the sorted, disjoint, non-touching ranges `set`.
fn add(set: &mut Vec<Range<u64>>, r: Range<u64>) {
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

/// `from` without the frames of `cut`, in order.
fn subtract(from: &[Range<u64>], cut: &[Range<u64>]) -> Vec<Range<u64>> {
    let mut out: Vec<Range<u64>> = from.to_vec();
    for c in cut {
        let mut next = Vec::with_capacity(out.len() + 1);
        for r in out {
            if c.end <= r.start || r.end <= c.start {
                next.push(r);
                continue;
            }
            if r.start < c.start {
                next.push(r.start..c.start);
            }
            if c.end < r.end {
                next.push(c.end..r.end);
            }
        }
        out = next;
    }
    out
}

#[cfg(test)]
#[path = "ara_sched_tests.rs"]
mod tests;
