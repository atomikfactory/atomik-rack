//! The ARA render worker: one thread that runs one render job.
//!
//! A job is [`atomik_plugin_ara::render_patch`] on the audio half of a render instance (a
//! detached instance bound to the session's document as a playback renderer, activated for
//! offline processing). It runs on a thread of its own, never on the UI or the audio thread:
//! the plug-in may take as long as it likes, and the UI goes on meanwhile. The thread
//!
//! * reports its progress (frames of the range done) through a counter the app reads,
//! * stops at the next block when the cancel flag is set (the render ends with
//!   [`RenderError::Cancelled`]),
//! * gives the processor back with the result, whatever the result is, so that the app can park
//!   the instance or end it on the main thread (a plug-in must be destroyed there), and
//! * always sends [`Msg::LoadDone`] last, so the app's background count (which a headless test
//!   waits on) knows the thread is over.
//!
//! A panic inside the plug-in's code is caught and becomes a failed render.

use crate::audio_import::{DoneGuard, Msg};
use atomik_plugin_ara::{Patch, RenderError, RenderJob, TempoLookup, render_patch};
use atomik_plugin_host::DetachedProcessor;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// What the thread needs to render one stretch (see [`atomik_plugin_ara::RenderJob`]).
pub(crate) struct WorkerJob {
    /// The song frame at which the region plays [`WorkerJob::source_offset`].
    pub song_start: u64,
    /// The source frame the region plays at [`WorkerJob::song_start`].
    pub source_offset: u64,
    /// The source frames to render.
    pub range: Range<u64>,
    /// The channels of the source.
    pub channels: usize,
    /// The sample rate of the song and the source.
    pub rate: u32,
    /// The song's tempo map.
    pub tempo: Box<dyn TempoLookup + Send>,
}

/// What a worker hands back.
pub(crate) struct Finished {
    /// The audio half of the render instance.
    pub processor: DetachedProcessor,
    /// The rendered stretch, or why there is none.
    pub result: Result<Patch, RenderError>,
}

/// A running worker.
pub(crate) struct Worker {
    /// Set to stop the render at the next block.
    pub cancel: Arc<AtomicBool>,
    /// Frames of the range done so far.
    pub progress: Arc<AtomicU64>,
    done: Receiver<Finished>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    /// What the worker handed back, if it has finished.
    pub fn poll(&mut self) -> Option<Finished> {
        self.done.try_recv().ok()
    }

    /// Whether the thread is over (its result may still be waiting to be taken).
    pub fn finished(&self) -> bool {
        self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Lets the thread go (it is over or abandoned). A thread that is not over keeps running to
    /// its end on its own; its result is dropped with the channel.
    pub fn detach(&mut self) {
        if let Some(h) = self.handle.take()
            && h.is_finished()
        {
            let _ = h.join();
        }
    }
}

/// Starts a worker that renders `job` on `processor`. `tx` is the app's message channel, for the
/// closing [`Msg::LoadDone`].
///
/// # Errors
/// The thread could not be started; the processor is dropped with the closure then.
pub(crate) fn spawn(
    tx: Sender<Msg>,
    mut processor: DetachedProcessor,
    job: WorkerJob,
) -> std::io::Result<Worker> {
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(AtomicU64::new(0));
    let (send, done) = channel();
    let (stop, seen) = (Arc::clone(&cancel), Arc::clone(&progress));
    let handle = std::thread::Builder::new()
        .name("atomik-ara-render".into())
        .spawn(move || {
            let _done = DoneGuard(tx, Some(Msg::LoadDone));
            let mut report = |done: u64, _total: u64| {
                seen.store(done, Ordering::Relaxed);
                !stop.load(Ordering::Relaxed)
            };
            let run = catch_unwind(AssertUnwindSafe(|| {
                let spec = RenderJob {
                    song_start: job.song_start,
                    source_offset: job.source_offset,
                    range: job.range.clone(),
                    channels: job.channels,
                    rate: job.rate,
                    tempo: job.tempo.as_ref(),
                };
                render_patch(&mut processor, &spec, &mut report)
            }));
            let result = run.unwrap_or_else(|_| {
                Err(RenderError::Plugin(
                    "the render thread panicked inside the plug-in".to_string(),
                ))
            });
            let _ = send.send(Finished { processor, result });
        })?;
    Ok(Worker {
        cancel,
        progress,
        done,
        handle: Some(handle),
    })
}
