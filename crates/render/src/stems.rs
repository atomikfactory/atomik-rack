//! Stems: the strips of the console rendered to audio of their own, in one deterministic pass.
//!
//! A stem is the output of one strip of the console over the same range an export keeps
//! ([`crate::export`]): a channel, an output bus, an FX return or the master
//! ([`atomik_model::stem_sources`]). The render is the project bounce ([`crate::project`]) with
//! one **tap** per strip on the flat rack: the strip's output sockets are cabled to two more
//! interface outputs each, exactly as a freeze taps a track ([`crate::freeze`]). A tap is one more
//! cable from an output and changes no sample of the song, and the engine renders the same
//! blocks whatever the taps are, so a stem is bit for bit the same audio in every pass, at every
//! host block size and with any number of engine workers.
//!
//! * **Strip.** [`StemStrip::Full`] takes each strip as it sounds (fader, pan, inserts and
//!   output applied; a muted or soloed-out strip is silent, as in the mix); [`StemStrip::Dry`]
//!   takes the channels' source before the strip, with no fader, pan, insert or send, and leaves
//!   the buses, returns and master out (they have no dry signal).
//! * **Alignment.** A strip's output comes out of the engine before the delay compensation the
//!   master applies, so a strip that is early compared with the slowest path to the outputs
//!   (a look-ahead device, a plugin, a channel's latency adjust) is delayed here by the
//!   difference. Every stem then has its audio where the master has it, and they all line up with
//!   each other and with the bounce of the song. The latencies are those the engine published
//!   when the render ended, summed along the cables like its own compensation does; with
//!   delay compensation off nothing is shifted.
//! * **Length.** All the stems have the length of the song export: the range, plus the tail of
//!   the document's own outputs while it is audible ([`crate::export::render_export`]).
//! * **Memory.** At most [`TAPS_PER_PASS`] strips are rendered per pass of the song, and each
//!   stem is handed on as soon as its pass ends, so a long song with many strips costs
//!   passes, not memory.
//!
//! Where the song has no send effect and the strips are routed to the master directly, the
//! full stems of the channels add up to the master within the rounding of the summation (the
//! engine sums the master's inputs in one order, this sums them in another).

use crate::export::{
    ExportFormat, ExportRender, ExportReport, ExportSpan, TAIL_FLOOR, loop_tag, span_frames,
    span_ticks, write_export,
};
use crate::loudness::{LoudnessReport, measure};
use crate::normalise::{
    CommonGain, Finish, Loudness, NormaliseReport, apply_gain, finish_render, shifted,
};
use crate::plugin_pass::RenderControl;
use crate::project::{Core, Extra, PluginBounce, ProjectOptions, render_core};
use crate::{RenderError, Warning};
use atomik_audio_file::AudioData;
use atomik_device_sdk::Registry;
use atomik_model::{
    DeviceKey, ExpandedRack, INTERFACE_KEY, RackDoc, StemKind, StemSource, stem_file_names,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use crate::export::DEFAULT_TAIL_SECONDS;

/// The most strips one pass of the song reads (each is two more channels of the render).
pub const TAPS_PER_PASS: usize = 4;

/// Which signal of a channel is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StemStrip {
    /// The strip's output: everything the strip does is applied.
    #[default]
    Full,
    /// The source's output before the strip (channels only).
    Dry,
    /// The strip's output before its fader and pan: the inserts, dynamics, EQ, parallel
    /// compressor and width applied (channels only).
    PreFader,
}

impl StemStrip {
    /// The sockets of `source` this choice reads (`None`: the strip has no such signal).
    pub fn tap(self, source: &StemSource) -> Option<[atomik_model::SocketRef; 2]> {
        match self {
            Self::Full => Some(source.tap.clone()),
            Self::Dry => source.dry.clone(),
            Self::PreFader => source.pre_fader.clone(),
        }
    }
}

/// What to render.
#[derive(Debug, Clone, PartialEq)]
pub struct StemRequest {
    /// The range: the song with its tail, or the loop.
    pub span: ExportSpan,
    /// Seconds of tail to keep past the End while the outputs are audible (a song only).
    pub tail_seconds: f64,
    /// Which signal of the channels.
    pub strip: StemStrip,
    /// The strips to take, in the order they come out ([`atomik_model::stem_sources`]).
    pub sources: Vec<StemSource>,
}

/// One rendered stem.
#[derive(Debug, Clone, PartialEq)]
pub struct Stem {
    /// The strip.
    pub source: StemSource,
    /// Its place in the request (the order of the files).
    pub index: usize,
    /// The audio at the project's rate: two channels, as long as the export.
    pub audio: AudioData,
    /// Frames of delay the alignment added (0 when the strip is as late as the master).
    pub delay_frames: u64,
}

/// What a render of stems produced besides the stems.
#[derive(Debug, Clone, PartialEq)]
pub struct StemsRendered {
    /// Frames of the range itself.
    pub span_frames: u64,
    /// Frames of the tail that were kept.
    pub tail_frames: u64,
    /// What the render reported.
    pub warnings: Vec<Warning>,
}

/// The latency in frames at the output of every device of `rack`: the longest path to it, each
/// device adding its own latency (`own`) to the latest of its inputs. A loop is cut where it
/// closes.
pub fn path_latencies(
    rack: &ExpandedRack,
    own: &BTreeMap<DeviceKey, u32>,
) -> BTreeMap<DeviceKey, u64> {
    let mut sources: BTreeMap<&DeviceKey, Vec<&DeviceKey>> = BTreeMap::new();
    for c in &rack.cables {
        if c.from.device.0 != INTERFACE_KEY && c.to.device.0 != INTERFACE_KEY {
            sources
                .entry(&c.to.device)
                .or_default()
                .push(&c.from.device);
        }
    }
    let mut done: BTreeMap<DeviceKey, u64> = BTreeMap::new();
    for d in &rack.devices {
        // An explicit stack: a rack can be a long chain.
        let mut stack: Vec<(&DeviceKey, bool)> = vec![(&d.key, false)];
        let mut open: Vec<&DeviceKey> = Vec::new();
        while let Some((key, ready)) = stack.pop() {
            if ready {
                open.retain(|k| *k != key);
                let input = sources
                    .get(key)
                    .into_iter()
                    .flatten()
                    .map(|s| done.get(*s).copied().unwrap_or(0))
                    .max()
                    .unwrap_or(0);
                done.insert(
                    key.clone(),
                    input + u64::from(own.get(key).copied().unwrap_or(0)),
                );
                continue;
            }
            if done.contains_key(key) || open.contains(&key) {
                continue;
            }
            open.push(key);
            stack.push((key, true));
            for s in sources.get(key).into_iter().flatten() {
                stack.push((s, false));
            }
        }
    }
    done
}

/// Renders the stems of `request` from `doc` (see the module docs) and hands each one to
/// `on_stem` as its pass ends, in the order of the request. `bundle_root` is the folder the
/// project's audio lives in, as for a bounce. A stopped render returns `None`.
///
/// # Errors
/// The request is empty or out of range, the bounce of the document fails, or `on_stem` does.
pub fn render_stems(
    doc: &RackDoc,
    registry: &Registry,
    (options, bundle_root): (&ProjectOptions, Option<&Path>),
    plugins: &mut PluginBounce<'_>,
    request: &StemRequest,
    (control, on_stem): (
        RenderControl<'_>,
        &mut dyn FnMut(Stem) -> Result<(), RenderError>,
    ),
) -> Result<Option<StemsRendered>, RenderError> {
    let fail = |m: String| RenderError::Project(m);
    if !(0.0..=crate::freeze::MAX_TAIL_SECONDS).contains(&request.tail_seconds) {
        return Err(fail(format!(
            "the tail must be between 0 and {} seconds",
            crate::freeze::MAX_TAIL_SECONDS
        )));
    }
    let flat = doc.expand(registry);
    // The strips the request can take, with the sockets each is read at. A strip that is a
    // container (a send effect, an insert) has no flat device: it is read where its own output
    // is fed from inside.
    let taken: Vec<(usize, &StemSource, [atomik_model::SocketRef; 2])> = request
        .sources
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let tap = request.strip.tap(s)?;
            Some((i, s, through_exit(&flat, tap)))
        })
        .collect();
    if taken.is_empty() {
        return Err(fail(match request.strip {
            StemStrip::Full => "there is no strip to export".to_owned(),
            StemStrip::Dry => "there is no channel with a source to export dry".to_owned(),
            StemStrip::PreFader => "there is no channel to export before its fader".to_owned(),
        }));
    }
    let (from, to) = span_frames(doc, request.span)?;
    let tail = match request.span {
        ExportSpan::Song => (request.tail_seconds * f64::from(doc.sample_rate)).round() as u64,
        ExportSpan::Loop | ExportSpan::Range(..) => 0,
    };
    let frames = usize::try_from(to + tail).map_err(|e| fail(e.to_string()))?;
    let (from_f, to_f) = (from as usize, to as usize);
    let probes: Vec<DeviceKey> = flat.devices.iter().map(|d| d.key.clone()).collect();
    let passes: Vec<&[(usize, &StemSource, [atomik_model::SocketRef; 2])]> =
        taken.chunks(TAPS_PER_PASS).collect();
    let base = usize::from(doc.output_channels);
    let mut delays: Option<BTreeMap<DeviceKey, u64>> = None;
    let mut summary: Option<StemsRendered> = None;
    for (n, pass) in passes.iter().enumerate() {
        let scaled = |p: f32| {
            if let Some(report) = control.progress {
                report((n as f32 + p.clamp(0.0, 1.0)) / passes.len() as f32);
            }
        };
        let extra = Extra {
            taps: pass.iter().map(|(_, _, tap)| tap.clone()).collect(),
            frames: Some(frames),
            stop_at: None,
            // The latencies are the same in every pass: read them once.
            probes: if delays.is_none() {
                probes.clone()
            } else {
                Vec::new()
            },
            meter_probes: Vec::new(),
            note_taps: Vec::new(),
            ara_live: crate::ara_live::AraLive::new(),
            control: RenderControl {
                cancel: control.cancel,
                progress: control.progress.map(|_| &scaled as &(dyn Fn(f32) + Sync)),
            },
        };
        let Some(Core {
            rendered,
            latencies,
            ..
        }) = render_core(doc, registry, (options, bundle_root), plugins, &extra)?
        else {
            return Ok(None);
        };
        let delay_of = delays.get_or_insert_with(|| {
            let own: BTreeMap<DeviceKey, u32> = probes.iter().cloned().zip(latencies).collect();
            alignment_delays(doc, &flat, &own, &taken)
        });
        // The outputs of the document decide how much of the tail is audible, as in an export.
        let keep = match request.span {
            ExportSpan::Loop | ExportSpan::Range(..) => to_f,
            ExportSpan::Song => {
                let len = rendered.channels.first().map_or(0, Vec::len);
                let outputs = &rendered.channels[..base.min(rendered.channels.len())];
                let audible = (0..len)
                    .rev()
                    .find(|&i| outputs.iter().any(|c| c[i].abs() > TAIL_FLOOR))
                    .map_or(0, |i| i + 1);
                audible.clamp(to_f, frames)
            }
        };
        let span = to - from;
        summary.get_or_insert_with(|| StemsRendered {
            span_frames: span,
            tail_frames: (keep - to_f) as u64,
            warnings: rendered.warnings.clone(),
        });
        for (k, (index, source, tap)) in pass.iter().enumerate() {
            let delay = delay_of.get(&tap[0].device).copied().unwrap_or(0);
            let d = usize::try_from(delay).unwrap_or(usize::MAX);
            let shifted = |c: &[f32]| -> Vec<f32> {
                (from_f..keep)
                    .map(|i| {
                        i.checked_sub(d)
                            .and_then(|j| c.get(j).copied())
                            .unwrap_or(0.0)
                    })
                    .collect()
            };
            let channels = vec![
                shifted(&rendered.channels[base + 2 * k]),
                shifted(&rendered.channels[base + 2 * k + 1]),
            ];
            let audio =
                AudioData::new(doc.sample_rate, channels).map_err(|e| fail(e.to_string()))?;
            on_stem(Stem {
                source: (*source).clone(),
                index: *index,
                audio,
                delay_frames: delay,
            })?;
        }
        if control.cancelled() {
            return Ok(None);
        }
    }
    Ok(summary)
}

/// `socket` as a flat socket: the output of a container is read at the inner socket that feeds it
/// ([`ExpandedRack::exits`]); any other socket stays.
fn through_exit(
    flat: &ExpandedRack,
    tap: [atomik_model::SocketRef; 2],
) -> [atomik_model::SocketRef; 2] {
    tap.map(|t| flat.exits.get(&t).cloned().unwrap_or(t))
}

/// The delay in frames to give the stem read at each strip's tap device so it lands where the
/// master has its audio: the latency of the slowest path to the document's outputs minus the
/// latency of the path to the tap. Empty (no delay) when delay compensation is off.
fn alignment_delays(
    doc: &RackDoc,
    flat: &ExpandedRack,
    own: &BTreeMap<DeviceKey, u32>,
    taken: &[(usize, &StemSource, [atomik_model::SocketRef; 2])],
) -> BTreeMap<DeviceKey, u64> {
    if !doc.console.compensation {
        return BTreeMap::new();
    }
    let latency = path_latencies(flat, own);
    let reference = flat
        .cables
        .iter()
        .filter(|c| c.to.device.0 == INTERFACE_KEY)
        .filter_map(|c| latency.get(&c.from.device))
        .max()
        .copied()
        .unwrap_or(0);
    taken
        .iter()
        .map(|(_, _, tap)| {
            let at = latency.get(&tap[0].device).copied().unwrap_or(0);
            (tap[0].device.clone(), reference.saturating_sub(at))
        })
        .collect()
}

/// A finished export of stems (the loudness of every file is measured like an export's).
#[derive(Debug, Clone, PartialEq)]
pub struct StemsReport {
    /// The folder the files were written to.
    pub folder: PathBuf,
    /// The files, in the order of the request, with the strip each holds.
    pub files: Vec<(PathBuf, StemSource)>,
    /// The loudness of each file's audio ([`crate::loudness`]), in the order of `files`.
    pub loudness: Vec<LoudnessReport>,
    /// What the level of each stem was and became, in the order of `files`, when a loudness was
    /// asked for ([`StemsLevel`]).
    pub normalise: Vec<Option<NormaliseReport>>,
    /// The one gain every stem got, when they were taken together ([`StemsLevel::together`]).
    pub common: Option<CommonGain>,
    /// Frames of each file at its sample rate.
    pub frames: u64,
    /// The sample rate of the files in Hz.
    pub sample_rate: u32,
    /// Frames of the range itself, at the project's rate.
    pub span_frames: u64,
    /// Frames of the tail that were kept, at the project's rate.
    pub tail_frames: u64,
    /// What the render reported.
    pub warnings: Vec<Warning>,
}

/// The name of the folder an export of stems goes into: `Bounced <song name>`.
pub fn stems_folder_name(song_name: &str) -> String {
    format!("Bounced {}", atomik_model::safe_file_name(song_name))
}

/// What is done to the level of the stems before they are written.
///
/// * **Together** (`together`): one gain for every stem, from the loudness of the mix they make
///   up ([`CommonGain`]): the master's stem when the export has one, else the sum of the stems.
///   The stems keep adding up to the mix, which is what a mixing delivery needs. With a master
///   the stems are rendered master first so the gain is known before the first file is written
///   and no stem is held in memory; without one the stems are rendered twice, once to measure
///   their sum and once to write them.
/// * **Each**: every stem is brought to the target on its own, as a song export is, with the
///   same look-ahead limiter under the ceiling ([`crate::normalise`]).
///
/// A guide measures and reports and changes nothing, either way.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StemsLevel {
    /// The loudness asked for; [`Loudness::Off`] writes the stems as they are rendered.
    pub loudness: Loudness,
    /// One gain for all the stems instead of one each.
    pub together: bool,
}

/// Where the files of an export of stems go.
#[derive(Debug, Clone, Copy)]
pub struct StemsOutput<'a> {
    /// The folder (created when it is missing).
    pub folder: &'a Path,
    /// The extension of the files, without the dot.
    pub extension: &'a str,
    /// What is done to the level.
    pub level: StemsLevel,
}

/// How a finished stem becomes a file: writes `render`, the audio of the strip `source`, to the
/// file `path` and says what was written, or `None` when the render was stopped meanwhile. The
/// writer is free to write through another file (an encoder reads a temporary one) but leaves
/// nothing behind when it fails or is stopped.
pub type StemWriter<'a> =
    dyn FnMut(&Path, &StemSource, &ExportRender) -> Result<Option<ExportReport>, RenderError> + 'a;

/// Renders the stems of `request` and writes each to its own file in `folder` (created when it is
/// missing) in the container, depth, dither and rate of `format`: `01 Kick.wav`, `02 Bass.wav`,
/// and so on ([`atomik_model::stem_file_names`]). Every file is written under a temporary name
/// and renamed when it is complete, so one that fails or is stopped leaves nothing of its own;
/// a render that fails or is stopped part way removes the files it had written (a folder it
/// created too), leaving what was in the folder before.
///
/// # Errors
/// As [`render_stems`], or a file cannot be written.
pub fn export_stems(
    doc: &RackDoc,
    registry: &Registry,
    project: (&ProjectOptions, Option<&Path>),
    plugins: &mut PluginBounce<'_>,
    (request, format): (&StemRequest, &ExportFormat),
    (folder, control): (&Path, RenderControl<'_>),
) -> Result<Option<StemsReport>, RenderError> {
    let output = StemsOutput {
        folder,
        extension: format.container.extension(),
        level: StemsLevel::default(),
    };
    export_stems_with(
        (doc, registry),
        project,
        plugins,
        request,
        (&output, control),
        &mut |path, _, render| write_export(path, render, format).map(Some),
    )
}

/// [`export_stems`] with the level of the stems ([`StemsLevel`]) and a writer of its own
/// ([`StemWriter`]: the app's compressed stems go through one that encodes).
///
/// # Errors
/// As [`export_stems`].
pub fn export_stems_with(
    (doc, registry): (&RackDoc, &Registry),
    project: (&ProjectOptions, Option<&Path>),
    plugins: &mut PluginBounce<'_>,
    request: &StemRequest,
    (output, control): (&StemsOutput<'_>, RenderControl<'_>),
    write: &mut StemWriter<'_>,
) -> Result<Option<StemsReport>, RenderError> {
    let folder = output.folder;
    let loudness = output.level.loudness;
    let together = output.level.together && loudness != Loudness::Off;
    let created = !folder.exists();
    std::fs::create_dir_all(folder).map_err(|e| RenderError::Write {
        path: folder.to_path_buf(),
        source: hound::Error::from(e).into(),
    })?;
    let names = stem_file_names(&request.sources);
    let cleanup = |files: &[(PathBuf, StemSource)]| {
        for (path, _) in files {
            let _ = std::fs::remove_file(path);
        }
        if created {
            let _ = std::fs::remove_dir(folder);
        }
    };
    // Taken together, the gain comes from the master's stem, rendered first so that it is known
    // before the first file is written; without a master (or for dry stems, which have none)
    // from the sum of the stems, which a first pass measures.
    let master = request
        .sources
        .iter()
        .position(|s| s.kind == StemKind::Master)
        .filter(|_| request.strip == StemStrip::Full);
    let master_first = together && master.is_some();
    let order: Vec<usize> = match master.filter(|_| master_first) {
        Some(m) => std::iter::once(m)
            .chain((0..request.sources.len()).filter(|&i| i != m))
            .collect(),
        None => (0..request.sources.len()).collect(),
    };
    let ordered = StemRequest {
        sources: order.iter().map(|&i| request.sources[i].clone()).collect(),
        ..request.clone()
    };
    let measure_sum = together && !master_first;
    let mut common: Option<CommonGain> = None;
    if measure_sum {
        let mut sum: Vec<Vec<f32>> = Vec::new();
        let mut rate = doc.sample_rate;
        let first_half = |p: f32| {
            if let Some(report) = control.progress {
                report(p * 0.5);
            }
        };
        let measuring = RenderControl {
            cancel: control.cancel,
            progress: control
                .progress
                .map(|_| &first_half as &(dyn Fn(f32) + Sync)),
        };
        let measured = render_stems(
            doc,
            registry,
            project,
            plugins,
            request,
            (measuring, &mut |stem: Stem| {
                rate = stem.audio.sample_rate;
                if sum.is_empty() {
                    sum = stem.audio.channels;
                } else {
                    for (total, channel) in sum.iter_mut().zip(&stem.audio.channels) {
                        for (t, x) in total.iter_mut().zip(channel) {
                            *t += x;
                        }
                    }
                }
                Ok(())
            }),
        );
        match measured {
            Ok(Some(_)) if !control.cancelled() => {}
            Ok(_) => {
                cleanup(&[]);
                return Ok(None);
            }
            Err(e) => {
                cleanup(&[]);
                return Err(e);
            }
        }
        let mix = AudioData {
            sample_rate: rate,
            channels: sum,
        };
        common = CommonGain::of(measure(&mix), loudness);
    }
    let second_half = |p: f32| {
        if let Some(report) = control.progress {
            report(0.5 + p * 0.5);
        }
    };
    let writing = if measure_sum {
        RenderControl {
            cancel: control.cancel,
            progress: control
                .progress
                .map(|_| &second_half as &(dyn Fn(f32) + Sync)),
        }
    } else {
        control
    };
    let mut files: Vec<(PathBuf, StemSource)> = Vec::new();
    let mut reports: BTreeMap<PathBuf, (LoudnessReport, Option<NormaliseReport>)> = BTreeMap::new();
    let mut last: Option<(u64, u32)> = None;
    let mut write_stem = |stem: Stem| -> Result<(), RenderError> {
        let path = folder.join(format!("{}.{}", names[order[stem.index]], output.extension));
        let mut audio = stem.audio;
        let mut normalise = None;
        if together {
            let before = measure(&audio);
            if common.is_none() && stem.source.kind == StemKind::Master {
                common = CommonGain::of(before, loudness);
            }
            if let Some(c) = &common {
                apply_gain(&mut audio.channels, c.gain_db);
                normalise = Some(NormaliseReport {
                    before,
                    after: shifted(&before, c.gain_db),
                    gain_db: c.gain_db,
                    limited_db: None,
                    target_lufs: Some(c.target_lufs),
                    ceiling_dbtp: c.ceiling_dbtp,
                    guide: c.guide,
                    clipped: audio.channels.iter().flatten().any(|x| x.abs() >= 1.0),
                });
            }
        } else if loudness != Loudness::Off {
            let mut render = ExportRender {
                audio,
                span_frames: 0,
                tail_frames: 0,
                warnings: Vec::new(),
                tag: None,
            };
            let finish = Finish {
                mono: false,
                loudness,
            };
            normalise = finish_render(&mut render, &finish);
            audio = render.audio;
        }
        let render = ExportRender {
            audio,
            span_frames: 0,
            tail_frames: 0,
            warnings: Vec::new(),
            tag: {
                let (start, end) = span_ticks(doc, request.span);
                loop_tag(doc, start, end)
            },
        };
        let Some(report) = write(&path, &stem.source, &render)? else {
            return Ok(());
        };
        last = Some((report.frames, report.sample_rate));
        reports.insert(path.clone(), (report.loudness, normalise));
        files.push((path, stem.source));
        Ok(())
    };
    let rendered = render_stems(
        doc,
        registry,
        project,
        plugins,
        &ordered,
        (writing, &mut write_stem),
    );
    let rendered = match rendered {
        Ok(Some(r)) if !control.cancelled() => r,
        Ok(_) => {
            cleanup(&files);
            return Ok(None);
        }
        Err(e) => {
            cleanup(&files);
            return Err(e);
        }
    };
    let (frames, sample_rate) = last.unwrap_or((0, doc.sample_rate));
    // The files come in the order of the request, whatever order they were rendered in (and
    // the stems of a dry request skip the strips without a source).
    files.sort_by_key(|(_, s)| {
        request
            .sources
            .iter()
            .position(|o| o == s)
            .unwrap_or(usize::MAX)
    });
    let (loudness, normalise) = files
        .iter()
        .map(|(path, _)| reports.remove(path).unwrap_or_default())
        .unzip();
    Ok(Some(StemsReport {
        folder: folder.to_path_buf(),
        files,
        loudness,
        normalise,
        common,
        frames,
        sample_rate,
        span_frames: rendered.span_frames,
        tail_frames: rendered.tail_frames,
        warnings: rendered.warnings,
    }))
}

/// True for the strips a dry stem can be taken from.
pub fn has_dry(source: &StemSource) -> bool {
    source.kind == StemKind::Channel && source.dry.is_some()
}
