//! The measure worker: renders a copy of the song before and after a proposal on its own thread
//! and reads the numbers of both ([`atomik_render::measure`]); see
//! [`crate::AppCore::assist_start_measure`].
//!
//! Like the assistant's other analyses (`assist_analysis_worker.rs`) it owns what it needs (two
//! copies of the document, its own device registry), sends its one answer on a channel of its
//! own that the agent polls once a frame ([`crate::assist::AnalysisRuns`]), and a shared flag
//! stops it. The plugins of a third-party kind are not loaded: both renders use the stand-ins the
//! project's saved layouts describe, so the numbers do not depend on what is installed, and the
//! answer says how many there were. The renders are one thread, no engine workers: the live
//! engine has the cores.

use crate::assist::analysis::{Answer, Measured, Output};
use crate::assist::measure::Subject;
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
use std::sync::mpsc::{Receiver, channel};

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
    /// What it is about (it comes back with the numbers).
    pub subject: Subject,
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
fn run(work: Work, cancel: &AtomicBool) -> Result<Option<Measured>, String> {
    let control = RenderControl {
        cancel: Some(cancel),
        progress: None,
    };
    let Some(before) = read(&work.before, &work, control)? else {
        return Ok(None);
    };
    let Some(after) = read(&work.after, &work, control)? else {
        return Ok(None);
    };
    Ok(Some(Measured {
        subject: work.subject,
        before,
        after,
    }))
}

/// Starts a worker thread that measures `work` and sends its one answer on the returned channel;
/// setting the returned flag stops it early. A panic is an answer too.
pub(crate) fn spawn(work: Work) -> std::io::Result<(Receiver<Answer>, Arc<AtomicBool>)> {
    let (send, answers) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    std::thread::Builder::new()
        .name("atomik-measure".into())
        .spawn(move || {
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(work, &flag)))
                    .unwrap_or_else(|_| {
                        Err("a device failed while the song was measured".to_owned())
                    });
            let answer: Answer = match result {
                Ok(Some(found)) => Ok(Output::Measured(Box::new(found))),
                Ok(None) => Err("the measurement was stopped".to_owned()),
                Err(e) => Err(format!("the measurement failed: {e}")),
            };
            let _ = send.send(answer);
        })?;
    Ok((answers, cancel))
}
