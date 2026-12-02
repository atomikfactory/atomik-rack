//! The channel bounce worker: renders the selected mixer strips through the stems render and
//! stores each one in the project's bundle (see [`crate::AppCore::bounce_channels`]).
//!
//! It is the freeze worker's twin for strips instead of tracks: the worker owns what it needs
//! (a copy of the document, a clone of the bundle, its own device registry and, for plugins,
//! the same host the freeze worker makes) and talks to the UI thread only through
//! [`Msg::Bounced`]; progress and cancel are two shared atomics. The render is
//! [`atomik_render::stems::render_stems`], so the audio of a strip is the stem of the same strip
//! bit for bit, with the plugin sandbox on or off.

use crate::audio_import::{Loaded, Msg, load_asset};
use crate::freeze_worker::{PluginEnv, plugin_host};
use crate::stream_source::StreamRule;
use atomik_audio_file::Bundle;
use atomik_device_sdk::RunMode;
use atomik_model::{RackDoc, StemSource};
use atomik_render::RenderError;
use atomik_render::plugin_pass::RenderControl;
use atomik_render::plugins::MissingPlugins;
use atomik_render::project::{PluginBounce, ProjectOptions};
use atomik_render::stems::{StemRequest, render_stems};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;

/// One render of strips.
pub(crate) struct Work {
    /// The document as it was when the render was asked for.
    pub doc: RackDoc,
    /// The strips and the signal taken from them.
    pub request: StemRequest,
    /// The project bundle (or the session scratch bundle): its audio is read and the renders are
    /// stored in it.
    pub bundle: Bundle,
    /// How a render is loaded (the usual rule: it may stream).
    pub rule: StreamRule,
    /// What each file is called in the pool, per strip of the request.
    pub names: Vec<String>,
    /// The plugin machinery.
    pub plugins: PluginEnv,
}

/// A strip's render, stored and loaded.
pub(crate) struct Item {
    /// The strip.
    pub source: StemSource,
    /// The stored asset, as an import gives it; `None` when the strip makes no sound over the
    /// whole render (its audio is not stored).
    pub loaded: Option<Loaded>,
    /// Length in ticks of the clip that plays it (from song tick 0).
    pub length: i64,
}

/// A finished render.
pub(crate) struct Done {
    /// The strips in the order of the request.
    pub items: Vec<Item>,
    /// Frames of the song's tail that were kept.
    pub tail_frames: u64,
    /// What the render reported.
    pub warnings: Vec<String>,
}

/// Renders `work`. `None`: the control stopped it.
fn render(work: Work, control: RenderControl<'_>) -> Result<Option<Done>, String> {
    let Work {
        doc,
        request,
        mut bundle,
        mut rule,
        names,
        plugins,
    } = work;
    let mut registry = atomik_render::default_registry();
    let mut host = plugin_host(&doc, plugins, &mut registry)?;
    atomik_model::register_stand_ins(&doc, &mut registry).map_err(|e| e.to_string())?;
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
    let root = bundle.root().to_path_buf();
    let mut items: Vec<Item> = Vec::new();
    let mut store = |stem: atomik_render::stems::Stem| -> Result<(), RenderError> {
        let failed = |e: &dyn std::fmt::Display| RenderError::Project(e.to_string());
        let frames = stem.audio.frames() as u64;
        let length = atomik_model::ticks_for_frames(&doc.song, 0, frames, stem.audio.sample_rate);
        let silent = stem
            .audio
            .channels
            .iter()
            .flatten()
            .all(|x| x.abs() < 1.0e-9);
        let name = names
            .get(stem.index)
            .cloned()
            .unwrap_or_else(|| "bounce.wav".to_owned());
        let mut loaded = None;
        if !silent {
            let info = bundle
                .add_recording(&stem.audio, &name)
                .map_err(|e| failed(&format!("cannot store the render: {e}")))?;
            let mut asset = load_asset(&bundle, &info.hash, &mut rule).map_err(|e| failed(&e))?;
            asset.info = Some(info);
            loaded = Some(asset);
        }
        items.push(Item {
            source: stem.source,
            loaded,
            length,
        });
        Ok(())
    };
    let rendered = render_stems(
        &doc,
        &registry,
        (&options, Some(root.as_path())),
        &mut bounce,
        &request,
        (control, &mut store),
    )
    .map_err(|e| e.to_string())?;
    let Some(rendered) = rendered else {
        return Ok(None);
    };
    Ok(Some(Done {
        items,
        tail_frames: rendered.tail_frames,
        warnings: rendered.warnings.iter().map(ToString::to_string).collect(),
    }))
}

/// Sends the result of a render, and the completion of the worker, even if the thread panics.
struct Guard {
    tx: Sender<Msg>,
    generation: u64,
    job: u64,
    sent: bool,
}

impl Guard {
    fn send(&mut self, result: Result<Option<Done>, String>) {
        self.sent = true;
        let _ = self.tx.send(Msg::Bounced {
            generation: self.generation,
            job: self.job,
            result: Box::new(result),
        });
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if !self.sent {
            self.send(Err("the render stopped unexpectedly".to_owned()));
        }
        let _ = self.tx.send(Msg::LoadDone);
    }
}

/// Starts a worker thread that renders `work` and sends [`Msg::Bounced`]; `cancel` stops it early
/// and `progress` receives the fraction done as `f32` bits.
pub(crate) fn spawn(
    tx: Sender<Msg>,
    (generation, job): (u64, u64),
    (work, live): (Work, atomik_render::ara_live::AraLive),
    (cancel, progress): (Arc<AtomicBool>, Arc<AtomicU32>),
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-bounce-channels".into())
        .spawn(move || {
            let mut guard = Guard {
                tx,
                generation,
                job,
                sent: false,
            };
            let report = |p: f32| progress.store(p.to_bits(), Ordering::Relaxed);
            // The render plays the ARA buffers the session plays, saved or not.
            let result = atomik_render::ara_live::with_live(live, || {
                render(
                    work,
                    RenderControl {
                        cancel: Some(&cancel),
                        progress: Some(&report),
                    },
                )
            });
            guard.send(result);
        })
        .map(|_| ())
}
