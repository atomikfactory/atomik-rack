//! The audio-per-request worker: renders the range of a request offline and builds what is sent
//! ([`crate::assist::audio`]).
//!
//! Like the mix check worker it owns a copy of the document and its own device registry, takes the
//! plugins as for a freeze (a plugin that is not installed plays as its stand-in, which the line
//! that says what will go does not hide), and renders in the deterministic stem passes on one thread,
//! so the song keeps playing meanwhile. It talks to the interface thread through one channel and two
//! shared atomics (cancel, progress). The result is a pure function of the document and the plan:
//! the same song gives the same bytes, with the plugin sandbox on or off.

use crate::assist::audio::{
    AttachKind, Attachment, AudioPlan, MAX_SECONDS, add_mono, spectrogram_png, wav_16k_mono,
};
use crate::freeze_worker::{PluginEnv, plugin_host};
use atomik_device_sdk::RunMode;
use atomik_model::{RackDoc, StemKind, StemSource, register_stand_ins, stem_sources};
use atomik_render::plugin_pass::RenderControl;
use atomik_render::plugins::MissingPlugins;
use atomik_render::project::{PluginBounce, ProjectOptions};
use atomik_render::stems::{StemRequest, StemStrip, render_stems};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

/// What the worker answers: the attachment, `None` when it was stopped, or why it failed.
pub type Outcome = Result<Option<Attachment>, String>;

/// One render.
pub(crate) struct Work {
    /// The document as it was when the user asked.
    pub doc: RackDoc,
    /// What to render.
    pub plan: AudioPlan,
    /// The folder the project's audio lives in.
    pub bundle_root: Option<PathBuf>,
    /// The plugin machinery.
    pub plugins: PluginEnv,
}

/// The strips of `plan` among the strips of the console: the master when the plan names none.
fn sources_of(plan: &AudioPlan, all: &[StemSource]) -> Result<Vec<StemSource>, String> {
    if plan.strips.is_empty() {
        let master = all
            .iter()
            .find(|s| s.kind == StemKind::Master)
            .ok_or_else(|| "the song has no master".to_owned())?;
        return Ok(vec![master.clone()]);
    }
    let found: Vec<StemSource> = all
        .iter()
        .filter(|s| {
            matches!(s.kind, StemKind::Channel | StemKind::Bus) && plan.strips.contains(&s.key)
        })
        .cloned()
        .collect();
    if found.is_empty() {
        Err("the chosen strips are no longer in the song".to_owned())
    } else {
        Ok(found)
    }
}

/// Renders and builds the attachment of `work`. `None`: the control stopped it.
pub(crate) fn run(work: Work, control: RenderControl<'_>) -> Outcome {
    let Work {
        doc,
        plan,
        bundle_root,
        plugins,
    } = work;
    let mut registry = atomik_render::default_registry();
    let mut host = plugin_host(&doc, plugins, &mut registry)?;
    register_stand_ins(&doc, &mut registry).map_err(|e| e.to_string())?;
    let options = ProjectOptions {
        host_block: std::num::NonZeroUsize::new(512).unwrap_or(std::num::NonZeroUsize::MIN),
        workers: 0,
        loop_count: None,
    };
    let mut bounce = PluginBounce {
        host: host.as_mut(),
        mode: RunMode::Offline,
        missing: MissingPlugins::Error,
    };
    let all = stem_sources(&doc, &registry);
    let request = StemRequest {
        span: plan.span,
        tail_seconds: 0.0,
        strip: StemStrip::Full,
        sources: sources_of(&plan, &all)?,
    };
    let mut sum: Vec<f32> = Vec::new();
    let mut take = |stem: atomik_render::stems::Stem| {
        add_mono(&mut sum, &stem.audio);
        Ok(())
    };
    let done = render_stems(
        &doc,
        &registry,
        (&options, bundle_root.as_deref()),
        &mut bounce,
        &request,
        (control, &mut take),
    )
    .map_err(|e| e.to_string())?;
    if done.is_none() {
        return Ok(None);
    }
    let rate = doc.sample_rate;
    sum.truncate((MAX_SECONDS * f64::from(rate)) as usize);
    let bytes = match plan.kind {
        AttachKind::Audio => wav_16k_mono(&sum, rate)?,
        AttachKind::Spectrogram => spectrogram_png(&sum, rate)?,
    };
    Ok(Some(Attachment {
        kind: plan.kind,
        bytes,
        seconds: sum.len() as f64 / f64::from(rate.max(1)),
        bars: plan.bars(),
        strips: plan.strip_text(),
    }))
}

/// The handle of a running render.
pub struct AudioJob {
    rx: Receiver<Outcome>,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
}

impl std::fmt::Debug for AudioJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioJob").finish_non_exhaustive()
    }
}

impl AudioJob {
    /// The answer, when it has come. `Some(Err)` also when the worker vanished.
    pub fn try_result(&self) -> Option<Outcome> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Some(Err("the audio render stopped unexpectedly".to_owned()))
            }
        }
    }

    /// Waits for the answer (a test waits on the worker itself, not on a clock: a worker that dies
    /// closes the channel and the wait ends).
    pub fn wait(&self) -> Outcome {
        self.rx
            .recv()
            .unwrap_or_else(|_| Err("the audio render stopped unexpectedly".to_owned()))
    }

    /// How far the render is, `0.0..=1.0`.
    pub fn progress(&self) -> f32 {
        f32::from_bits(self.progress.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    /// Stops the render.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for AudioJob {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Sends the answer even if the thread panics.
struct Guard {
    tx: Sender<Outcome>,
    sent: bool,
}

impl Guard {
    fn send(&mut self, result: Outcome) {
        self.sent = true;
        let _ = self.tx.send(result);
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if !self.sent {
            self.send(Err(
                "a device failed while the audio was rendered".to_owned()
            ));
        }
    }
}

/// Starts a worker thread for `work`.
///
/// # Errors
/// The thread could not start.
pub(crate) fn spawn(work: Work) -> std::io::Result<AudioJob> {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(AtomicU32::new(0.0f32.to_bits()));
    let (c, p) = (Arc::clone(&cancel), Arc::clone(&progress));
    std::thread::Builder::new()
        .name("atomik-assist-audio".into())
        .spawn(move || {
            let mut guard = Guard { tx, sent: false };
            let report = |x: f32| p.store(x.to_bits(), Ordering::Relaxed);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run(
                    work,
                    RenderControl {
                        cancel: Some(&c),
                        progress: Some(&report),
                    },
                )
            }))
            .unwrap_or_else(|_| Err("a device failed while the audio was rendered".to_owned()));
            guard.send(result);
        })?;
    Ok(AudioJob {
        rx,
        cancel,
        progress,
    })
}
