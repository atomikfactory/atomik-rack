//! The assistant's analysis worker: runs the analysis one of its tools asked for on a copy of the
//! song, on a thread of its own, and sends the answer back on a channel.
//!
//! It runs the code the program's own tools run, nothing parallel to it: the mix check
//! ([`crate::mixcheck_worker`]), the masking map ([`crate::masking_worker`]), the kick and bass
//! check ([`crate::kick_bass`]), the energy map ([`crate::energy_worker`]), the resonance finder
//! of the dynamic EQ, the chord detection of the audio clips, and the offline renderer of a
//! bounce for the meters and the bounce report. Like them it owns what it needs (a copy of the
//! document, its own device registry), never touches the song, the undo history or the audio
//! thread, and stops when its flag is set. The plugins are built as for a freeze; a plugin the
//! machine cannot render sounds as its stand-in.
//!
//! Every analysis is a pure function of the document it was given, so the same song gives the
//! same answer on every run.

use crate::assist::analysis::{
    Answer, ChordsReading, MAX_LISTEN_S, Output, ResonanceReading, Span, Spec, StripAnalysis,
};
use crate::assist::meters::{bounce_reading, meter_reading};
use crate::freeze_worker::{PluginEnv, plugin_host};
use atomik_device_sdk::{Registry, RunMode};
use atomik_model::RackDoc;
use atomik_render::export::ExportSpan;
use atomik_render::plugin_pass::RenderControl;
use atomik_render::plugins::MissingPlugins;
use atomik_render::project::{PluginBounce, ProjectOptions};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// What the chord reading of the audio clips does: it is built on the interface thread (it needs
/// the clips' decoded audio) and runs here.
pub(crate) type ChordsJob =
    Box<dyn FnOnce(&AtomicBool) -> Result<Option<ChordsReading>, String> + Send>;

/// One analysis.
pub(crate) struct Work {
    /// The song as the model read it.
    pub doc: RackDoc,
    /// The folder the project's audio lives in.
    pub bundle_root: Option<PathBuf>,
    /// The plugin machinery.
    pub plugins: PluginEnv,
    /// What to run.
    pub spec: Spec,
    /// The chord reading, for [`Spec::Chords`].
    pub chords: Option<ChordsJob>,
}

fn range(span: &Span) -> ExportSpan {
    ExportSpan::Range(span.start, span.end)
}

/// Builds the offline rig of `doc` (registry with the stand-ins, plugin host) and runs `f` on it.
fn with_rig<R>(
    doc: &RackDoc,
    plugins: PluginEnv,
    f: impl FnOnce(&Registry, &ProjectOptions, &mut PluginBounce<'_>) -> Result<R, String>,
) -> Result<R, String> {
    let mut registry = atomik_render::default_registry();
    let mut host = plugin_host(doc, plugins, &mut registry)?;
    atomik_model::register_stand_ins(doc, &mut registry).map_err(|e| e.to_string())?;
    let options = ProjectOptions {
        host_block: std::num::NonZeroUsize::new(512).unwrap_or(std::num::NonZeroUsize::MIN),
        workers: 0,
        loop_count: None,
    };
    let mut bounce = PluginBounce {
        host: host.as_mut(),
        mode: RunMode::Offline,
        missing: MissingPlugins::StandIn,
    };
    f(&registry, &options, &mut bounce)
}

/// The frames `[from, to)` of a span of ticks.
fn frames_of(doc: &RackDoc, span: &Span) -> (u64, u64) {
    let rate = doc.sample_rate;
    (
        doc.song.frame_at(span.start, rate),
        doc.song.frame_at(span.end, rate),
    )
}

fn stopped() -> String {
    "the analysis was stopped".to_owned()
}

/// Runs `work`; `Ok(None)`: the flag stopped it.
fn run(work: Work, cancel: &AtomicBool) -> Result<Option<Output>, String> {
    let Work {
        doc,
        bundle_root,
        plugins,
        spec,
        chords,
    } = work;
    let control = RenderControl {
        cancel: Some(cancel),
        progress: None,
    };
    match spec {
        Spec::CheckMix(span) => crate::mixcheck_worker::run(
            crate::mixcheck_worker::Work {
                doc,
                span: range(&span),
                bundle_root,
                plugins,
            },
            control,
        )
        .map(|o| o.map(Output::Check)),
        Spec::Masking(span) => crate::masking_worker::run(
            crate::masking_worker::Work {
                doc,
                span: range(&span),
                bundle_root,
                plugins,
            },
            control,
        )
        .map(|o| o.map(Output::Masking)),
        Spec::Energy => crate::energy_worker::run(
            crate::energy_worker::Work {
                doc,
                bundle_root,
                plugins,
            },
            control,
        )
        .map(|o| o.map(Output::Energy)),
        Spec::KickBass(setup) => {
            let registry = crate::kick_bass::registry_for(&doc)?;
            let none = |_: f32| {};
            crate::kick_bass::analyse(
                &doc,
                &registry,
                bundle_root.as_deref(),
                &setup,
                (cancel, &none),
            )
            .map(|o| o.map(Output::KickBass))
        }
        Spec::Meters { span, device } => with_rig(&doc, plugins, |registry, options, bounce| {
            let rate = doc.sample_rate;
            let (left, right) = match &device {
                None => {
                    let Some(audio) = atomik_render::energy::render_master_span(
                        &doc,
                        registry,
                        (options, bundle_root.as_deref()),
                        bounce,
                        range(&span),
                        control,
                    )
                    .map_err(|e| e.to_string())?
                    else {
                        return Ok(None);
                    };
                    let left = audio.channels.first().cloned().unwrap_or_default();
                    let right = audio
                        .channels
                        .get(1)
                        .cloned()
                        .unwrap_or_else(|| left.clone());
                    (left, right)
                }
                Some(device) => {
                    let Some(input) = atomik_render::device_input::render_device_input(
                        &doc,
                        registry,
                        (options, bundle_root.as_deref()),
                        bounce,
                        device,
                        frames_of(&doc, &span),
                        control,
                    )
                    .map_err(|e| e.to_string())?
                    else {
                        return Ok(None);
                    };
                    (input.left, input.right)
                }
            };
            Ok(Some(Output::Meters(meter_reading(&left, &right, rate))))
        }),
        Spec::Bounce(span) => with_rig(&doc, plugins, |registry, options, bounce| {
            let Some(audio) = atomik_render::energy::render_master_span(
                &doc,
                registry,
                (options, bundle_root.as_deref()),
                bounce,
                range(&span),
                control,
            )
            .map_err(|e| e.to_string())?
            else {
                return Ok(None);
            };
            Ok(Some(Output::Bounce(bounce_reading(
                &audio.channels,
                audio.sample_rate,
            ))))
        }),
        Spec::StripStats { span, .. } => with_rig(&doc, plugins, |registry, options, bounce| {
            let plan = atomik_render::mixcheck::plan(&doc, registry)
                .map_err(|e| e.to_string())?
                .without_probes();
            let (from_frame, _) = atomik_render::export::span_frames(&doc, range(&span))
                .map_err(|e| e.to_string())?;
            let Some(report) = atomik_render::strip_stats::render_strips(
                &doc,
                registry,
                (options, bundle_root.as_deref()),
                bounce,
                (&plan, range(&span)),
                control,
            )
            .map_err(|e| e.to_string())?
            else {
                return Ok(None);
            };
            Ok(Some(Output::Strips(StripAnalysis {
                from_frame,
                rate: doc.sample_rate,
                report,
            })))
        }),
        Spec::Resonances { device, span } => {
            let rate = doc.sample_rate;
            let (from, to) = frames_of(&doc, &span);
            let limit = from + (MAX_LISTEN_S * f64::from(rate)).round() as u64;
            let to = to.min(limit);
            if to <= from {
                return Err("there is nothing in that range to listen to".to_owned());
            }
            let found = crate::app_core::resonance_finder::search(
                &doc,
                &device,
                (from, to),
                bundle_root.as_deref(),
                &plugins,
                cancel,
            );
            match found {
                Ok(found) => Ok(Some(Output::Resonances(ResonanceReading {
                    found,
                    seconds: (to - from) as f64 / f64::from(rate.max(1)),
                }))),
                Err(_) if cancel.load(Ordering::Relaxed) => Ok(None),
                Err(e) => Err(e),
            }
        }
        Spec::Chords { .. } => {
            let job = chords.ok_or("no audio to read the chords from")?;
            job(cancel).map(|o| o.map(Output::Chords))
        }
        // The app core starts `measure_proposal` on the measure worker, never here.
        Spec::Measure(_) => Err("a measurement runs on the measure worker".to_owned()),
    }
}

/// The threads the analyses ran on (tests check that none is the caller's).
#[cfg(test)]
static THREADS: std::sync::Mutex<Vec<std::thread::ThreadId>> = std::sync::Mutex::new(Vec::new());

/// The ids of the threads the analyses have run on.
#[cfg(test)]
pub(crate) fn worker_threads() -> Vec<std::thread::ThreadId> {
    THREADS.lock().map(|t| t.clone()).unwrap_or_default()
}

/// Starts a thread that runs `work`. The answer arrives on the returned channel (a panic in a
/// device is an error answer, never a silent thread); setting the flag stops the run early.
///
/// # Errors
/// The thread could not start.
pub(crate) fn spawn(work: Work) -> std::io::Result<(Receiver<Answer>, Arc<AtomicBool>)> {
    let (send, answers) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    std::thread::Builder::new()
        .name("atomik-assist-analysis".into())
        .spawn(move || {
            #[cfg(test)]
            if let Ok(mut threads) = THREADS.lock() {
                threads.push(std::thread::current().id());
            }
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(work, &flag)))
                    .unwrap_or_else(|_| {
                        Err("a device failed while the song was analysed".to_owned())
                    });
            let answer = match result {
                Ok(Some(output)) => Ok(output),
                Ok(None) => Err(stopped()),
                Err(e) => Err(e),
            };
            let _ = send.send(answer);
        })?;
    Ok((answers, cancel))
}
