//! The measure worker: renders a copy of the song before and after a proposal on its own thread
//! and reads the numbers of both ([`atomik_render::measure`]); see
//! [`crate::AppCore::assist_start_measure`].
//!
//! Like the masking worker it owns what it needs (two copies of the document, its own device
//! registry) and talks to the interface thread only through [`Msg::Measured`]; a shared flag
//! stops it. The plugins of a third-party kind are not loaded: both renders use the stand-ins the
//! project's saved layouts describe, so the numbers do not depend on what is installed, and the
//! answer says how many there were. The renders are one thread, no engine workers: the live
//! engine has the cores.

use crate::audio_import::Msg;
use atomik_device_sdk::RunMode;
use atomik_model::{DeviceKey, RackDoc};
use atomik_render::export::ExportSpan;
use atomik_render::measure::{MeasureRequest, Measurement, measure_song};
use atomik_render::plugin_pass::RenderControl;
use atomik_render::plugins::MissingPlugins;
use atomik_render::project::{PluginBounce, ProjectOptions};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;

/// One measurement.
pub(crate) struct Work {
    /// The song as it is.
    pub before: RackDoc,
    /// The song with the proposal's items applied.
    pub after: RackDoc,
    /// The range, in ticks of the song as it is.
    pub span: ExportSpan,
    /// The folder the project's audio lives in.
    pub bundle_root: Option<PathBuf>,
    /// The strips to read the band levels of.
    pub strips: Vec<DeviceKey>,
    /// The channels to take band maps of.
    pub masking: Vec<DeviceKey>,
}

/// What the worker found: the two readings of the same range.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// The song as it is.
    pub before: Measurement,
    /// The song with the items applied.
    pub after: Measurement,
}

fn read(
    doc: &RackDoc,
    work: &Work,
    control: RenderControl<'_>,
) -> Result<Option<Measurement>, String> {
    let mut registry = atomik_render::default_registry();
    atomik_model::register_stand_ins(doc, &mut registry).map_err(|e| e.to_string())?;
    let options = ProjectOptions {
        host_block: std::num::NonZeroUsize::new(512).unwrap_or(std::num::NonZeroUsize::MIN),
        workers: 0,
        loop_count: None,
    };
    let mut bounce = PluginBounce {
        host: None,
        mode: RunMode::Offline,
        missing: MissingPlugins::StandIn,
    };
    let request = MeasureRequest {
        span: work.span,
        strips: work.strips.clone(),
        masking: work.masking.clone(),
    };
    measure_song(
        doc,
        &registry,
        (&options, work.bundle_root.as_deref()),
        &mut bounce,
        &request,
        control,
    )
    .map_err(|e| e.to_string())
}

/// Reads both songs. `None`: the flag stopped it.
fn run(work: &Work, cancel: &AtomicBool) -> Result<Option<Outcome>, String> {
    let control = RenderControl {
        cancel: Some(cancel),
        progress: None,
    };
    let Some(before) = read(&work.before, work, control)? else {
        return Ok(None);
    };
    let Some(after) = read(&work.after, work, control)? else {
        return Ok(None);
    };
    Ok(Some(Outcome { before, after }))
}

/// Sends the result and the completion of the worker, even if the thread panics.
struct Guard {
    tx: Sender<Msg>,
    generation: u64,
    job: u64,
    sent: bool,
}

impl Guard {
    fn send(&mut self, result: Result<Option<Outcome>, String>) {
        self.sent = true;
        let _ = self.tx.send(Msg::Measured {
            generation: self.generation,
            job: self.job,
            result: Box::new(result),
        });
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if !self.sent {
            self.send(Err("the measurement stopped unexpectedly".to_owned()));
        }
        let _ = self.tx.send(Msg::LoadDone);
    }
}

/// Starts a worker thread that measures `work` and sends [`Msg::Measured`]; `cancel` stops it
/// early.
pub(crate) fn spawn(
    tx: Sender<Msg>,
    (generation, job): (u64, u64),
    work: Work,
    cancel: Arc<AtomicBool>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-measure".into())
        .spawn(move || {
            let mut guard = Guard {
                tx,
                generation,
                job,
                sent: false,
            };
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&work, &cancel)))
                    .unwrap_or_else(|_| {
                        Err("a device failed while the song was measured".to_owned())
                    });
            guard.send(result);
        })
        .map(|_| ())
}
