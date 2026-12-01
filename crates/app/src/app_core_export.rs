//! Exporting the song or the loop as an audio file in the app core.
//!
//! **File > Export Song as Audio File** renders from the start to the song End and keeps the
//! tail that is still audible; **Export Loop as Audio File** renders exactly the range between
//! the locators and **Export Selection as Audio File** the time range selected on the lanes of the
//! arrangement, exactly and with no tail (see [`atomik_render::export`] for the rules). The render
//! runs on a worker thread
//! ([`crate::export_worker`]) through the offline bounce path, on a copy of the document taken
//! when it starts, so the live engine is not touched: the song keeps playing, and editing goes on
//! (an edit after the start is not in the file). One export runs at a time.
//!
//! **Export Stems as Audio Files** ([`ExportScope::Stems`]) is the same export with one file per
//! strip of the console ([`atomik_render::stems`]): the path is the folder the files go into, and
//! the panel's values say the container, depth, dither, rate, tail, whether the channels are
//! taken before their strips and whether only the range between the locators (the same range as
//! Export Loop) or the time selection is exported, with no tail.
//!
//! A finished export says how loud it is: the toast (and the log) carry the integrated loudness,
//! the true peak and the loudness range of the audio that was written
//! ([`atomik_render::loudness`]); for stems the toast has the master's and the log every file's.
//!
//! **MP3, AAC and Opus** ([`ExportFile::Mp3`] and the like) are the same export with one more step:
//! the render is written to a temporary WAV file at the song's rate (or the rate chosen, brought to
//! one the format holds), and the FFmpeg the user installed encodes it on the export worker, with
//! progress and cancel ([`atomik_video::encode_audio`]). The song's title and author go into the
//! file's tags as arguments, never through a shell. Cancel or a failure removes the temporary
//! file and leaves no result file. The loudness in the toast is that of the audio that went into
//! the encoder; the encoder can raise the true peak a little, so leave headroom (docs/README.md).
//! Without FFmpeg the three formats are refused ([`AppCore::export_encoder`] says how to set it
//! up). **Stems** can be MP3, AAC or Opus too: each stem goes to a temporary WAV file as its pass
//! of the render ends and FFmpeg encodes it to the stem's file in the folder (the same bitrate
//! choices as the song; the tags are the stem's name as the title, the song's title as the album
//! and its author as the artist), with one progress bar and one cancel across all the stems, and
//! no file left behind when it is cancelled or fails.
//!
//! **A loudness for stems.** The panel's loudness choices (a target, a custom target or a guide,
//! with its true-peak ceiling) also apply to stems ([`stems_level_for`]): by default one gain
//! for every stem, worked out from the loudness of the mix they add up to (the master's stem),
//! so that they still sum to the mix; or each stem brought to the target on its own
//! ([`atomik_render::stems::StemsLevel`]). The toast says what was done, the log what each stem
//! was and became.
//!
//! **Film with Mix** (File > Export > Film with Mix, [`AppCore::start_film_export`], in
//! `app_core_film.rs`) is the same export once more: the mix of the part of the song the film
//! covers goes through the same temporary WAV file and FFmpeg puts it together with the picture of
//! the song's film (copied or re-encoded), with the same worker, progress, cancel and cleanup.
//!
//! The shell asks for the file, then for the options (its panel), then calls
//! [`AppCore::start_audio_export`]; progress and **Cancel** are [`AppCore::audio_export_progress`]
//! and [`AppCore::cancel_audio_export`]. A cancelled or failed export leaves no file (the worker
//! writes under a temporary name and renames it). Opening or creating a project cancels the
//! export that runs.

use super::*;
use crate::export_worker::{self, Done, Target, Work};
use crate::freeze_worker::PluginEnv;
use atomik_render::export::{
    BitDepth, DEFAULT_TAIL_SECONDS, ExportContainer, ExportFormat, ExportReport, ExportRequest,
    ExportSpan, span_frames,
};
use atomik_render::normalise::{Finish, Loudness};
use atomik_render::stems::{StemStrip, StemsLevel};
use atomik_ui::export_panel::rate_label;
use atomik_ui::{
    ALSO_MP3_KBPS, EncoderState, ExportDepth, ExportDither, ExportFile, ExportLoudness,
    ExportQuality, ExportScope, ExportValues,
};
use atomik_video::{FfmpegStatus, LossyCodec, LossyQuality, Tags};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[path = "app_core_film.rs"]
pub(crate) mod film;
use film::FilmRun;

/// The export that runs.
struct Running {
    job: u64,
    scope: ExportScope,
    file: String,
    values: ExportValues,
    /// The film export that runs (`values` and `scope` mean nothing then).
    film: Option<FilmRun>,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
}

/// The export state of an open project.
#[derive(Default)]
pub(super) struct ExportState {
    running: Option<Running>,
    next_job: u64,
    /// How many exports finished since the project was opened (the guided first song reads it).
    finished: u32,
}

impl ExportState {
    /// Stops the running export (the project changed).
    pub(super) fn reset(&mut self) {
        if let Some(r) = self.running.take() {
            r.cancel.store(true, Ordering::Relaxed);
        }
        self.finished = 0;
    }

    /// How many exports finished since the project was opened.
    pub(super) fn finished(&self) -> u32 {
        self.finished
    }
}

/// The range the panel's choices mean; `selection` is the time selection in ticks, when there is
/// one (a selection that does not exist is an empty range, which the render refuses).
pub(super) fn span_of(
    scope: ExportScope,
    values: &ExportValues,
    selection: Option<(i64, i64)>,
) -> ExportSpan {
    let range = || {
        let (start, end) = selection.unwrap_or((0, 0));
        ExportSpan::Range(start, end)
    };
    match scope {
        ExportScope::Song => ExportSpan::Song,
        ExportScope::Selection => range(),
        ExportScope::Stems if values.selection => range(),
        ExportScope::Stems if values.locators => ExportSpan::Loop,
        ExportScope::Stems => ExportSpan::Song,
        ExportScope::Loop => ExportSpan::Loop,
    }
}

/// The compressed format the panel's values ask for, if any.
pub fn lossy_codec(file: ExportFile) -> Option<LossyCodec> {
    match file {
        ExportFile::Mp3 => Some(LossyCodec::Mp3),
        ExportFile::Aac => Some(LossyCodec::Aac),
        ExportFile::Opus => Some(LossyCodec::Opus),
        ExportFile::Wav | ExportFile::Aiff | ExportFile::Flac => None,
    }
}

/// The quality the panel's values ask for, for the compressed format chosen.
pub fn lossy_quality(values: &ExportValues) -> Option<LossyQuality> {
    Some(match values.quality()? {
        ExportQuality::Cbr(kbps) => LossyQuality::Cbr(u32::from(kbps)),
        ExportQuality::Vbr(q) => LossyQuality::Vbr(q),
    })
}

/// The file the export of `scope` writes when the dialog picked `path`: the name the dialog gave
/// it, with the extension of the container the panel chose (stems go to a folder of that name).
pub fn export_file(scope: ExportScope, path: &Path, values: &ExportValues) -> PathBuf {
    match scope {
        ExportScope::Stems => path.to_path_buf(),
        _ => path.with_extension(file_extension(values)),
    }
}

/// What is done to the render before it is written, for the panel's mix-down and loudness
/// choices; `ceiling` is the true-peak ceiling of a target in tenths of a dBTP.
pub fn finish_for(mono: bool, loudness: ExportLoudness, ceiling: i16) -> Finish {
    let ceiling_dbtp = f32::from(ceiling) / 10.0;
    Finish {
        mono,
        loudness: match (loudness, loudness.target_lufs()) {
            (ExportLoudness::Off, _) => Loudness::Off,
            (_, Some(lufs)) => Loudness::Target { lufs, ceiling_dbtp },
            (ExportLoudness::Guide(lufs), None) => Loudness::Guide {
                lufs: f32::from(lufs),
            },
            // A target always has its LUFS.
            (_, None) => Loudness::Off,
        },
    }
}

/// What is done to the level of the stems, for the panel's loudness and stem gain choices.
pub fn stems_level_for(values: &ExportValues) -> StemsLevel {
    StemsLevel {
        loudness: finish_for(false, values.loudness, values.ceiling).loudness,
        together: values.stems_together,
    }
}

/// Whether the values ask for an MP3 next to the file: only a lossless file of the mix has one.
pub fn wants_extra_mp3(scope: ExportScope, values: &ExportValues) -> bool {
    values.also_mp3 && scope != ExportScope::Stems && !values.file.is_lossy()
}

/// The extra MP3 an export of `scope` to the file `file` writes with these `values`, if any.
pub fn extra_file(scope: ExportScope, file: &Path, values: &ExportValues) -> Option<PathBuf> {
    wants_extra_mp3(scope, values).then(|| file.with_extension(LossyCodec::Mp3.extension()))
}

/// The file extension of the format chosen, without the dot.
pub fn file_extension(values: &ExportValues) -> &'static str {
    lossy_codec(values.file).map_or_else(
        || export_format(values).container.extension(),
        LossyCodec::extension,
    )
}

/// The render format the panel's values mean: the dither is for 16-bit files only. A compressed
/// file renders to a float WAV file first (the encoder is the only step that loses anything); its
/// rate is the one asked for (else the project's `project_rate`), brought to one the format holds.
pub fn export_format_at(values: &ExportValues, project_rate: u32) -> ExportFormat {
    let Some(codec) = lossy_codec(values.file) else {
        return export_format(values);
    };
    ExportFormat {
        container: ExportContainer::Wav,
        bit_depth: BitDepth::Float32,
        dither: atomik_dsp::DitherMode::None,
        sample_rate: Some(codec.output_rate(values.rate.unwrap_or(project_rate))),
    }
}

/// The render format the panel's values mean: the dither is for 16-bit files only. A compressed
/// format is described by [`export_format_at`]; here it reads as the WAV file it renders to.
pub fn export_format(values: &ExportValues) -> ExportFormat {
    let bit_depth = match values.depth {
        ExportDepth::Pcm16 => BitDepth::Pcm16,
        ExportDepth::Pcm24 => BitDepth::Pcm24,
        ExportDepth::Float32 => BitDepth::Float32,
    };
    let dither = if bit_depth == BitDepth::Pcm16 {
        match values.dither {
            ExportDither::Off => atomik_dsp::DitherMode::None,
            ExportDither::Tpdf => atomik_dsp::DitherMode::Tpdf,
            ExportDither::Shaped => atomik_dsp::DitherMode::Shaped,
        }
    } else {
        atomik_dsp::DitherMode::None
    };
    ExportFormat {
        container: match values.file {
            ExportFile::Wav => ExportContainer::Wav,
            ExportFile::Aiff => ExportContainer::Aiff,
            ExportFile::Flac => ExportContainer::Flac,
            ExportFile::Mp3 | ExportFile::Aac | ExportFile::Opus => ExportContainer::Wav,
        },
        bit_depth,
        dither,
        sample_rate: values.rate,
    }
}

/// The render request the panel's values mean: a loop and a selection have no tail.
pub fn export_request(
    scope: ExportScope,
    values: &ExportValues,
    selection: Option<(i64, i64)>,
) -> ExportRequest {
    let span = span_of(scope, values, selection);
    ExportRequest {
        span,
        tail_seconds: if span == ExportSpan::Song && values.tail {
            DEFAULT_TAIL_SECONDS
        } else {
            0.0
        },
    }
}

/// `1:05.3` for 65.3 seconds.
fn clock(seconds: f64) -> String {
    let minutes = (seconds / 60.0).floor();
    format!("{}:{:04.1}", minutes as u64, seconds - minutes * 60.0)
}

/// `24-bit`, or `MP3 192 kbps` for a compressed file.
fn depth_label(values: &ExportValues) -> String {
    if let (Some(codec), Some(quality)) = (lossy_codec(values.file), values.quality()) {
        return match quality {
            ExportQuality::Cbr(kbps) => format!("{} {kbps} kbps", codec.name()),
            ExportQuality::Vbr(q) => format!("{} VBR V{q}", codec.name()),
        };
    }
    match values.depth {
        ExportDepth::Pcm16 => "16-bit",
        ExportDepth::Pcm24 => "24-bit",
        ExportDepth::Float32 => "32-bit float",
    }
    .to_owned()
}

/// What the loudness did to the stems, as the end of the toast of a finished export of stems:
/// `; mix was -18.2 LUFS, -3.1 dBTP; every stem turned up 4.2 dB` when they were taken together,
/// `; each stem brought to -14 LUFS` when each had its own gain, and a warning for the stems
/// whose peaks pass full scale.
fn stems_levelled(report: &atomik_render::stems::StemsReport) -> String {
    let mut out = match &report.common {
        Some(common) => format!("; mix {}", common.summary()),
        None => report
            .normalise
            .iter()
            .flatten()
            .find_map(|n| n.target_lufs.map(|t| (t, n.guide)))
            .map_or_else(String::new, |(target, guide)| {
                if guide {
                    format!(
                        "; each stem measured against the {target:.0} LUFS guide, nothing changed"
                    )
                } else {
                    format!("; each stem brought to {target:.1} LUFS")
                }
            }),
    };
    let clipped = report
        .normalise
        .iter()
        .flatten()
        .filter(|n| n.clipped)
        .count();
    if clipped > 0 {
        out.push_str(&format!(
            "; WARNING: {clipped} stem{} pass{} full scale",
            if clipped == 1 { "" } else { "s" },
            if clipped == 1 { "es" } else { "" }
        ));
    }
    out
}

/// The toast of a finished export of stems: "Exported 5 stems to Bounced song: 24-bit, 48 kHz,
/// 1:05.3; Master -14.2 LUFS, -0.8 dBTP".
fn describe_stems(
    report: &atomik_render::stems::StemsReport,
    values: &ExportValues,
    project_rate: u32,
) -> String {
    let folder = report
        .folder
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let n = report.files.len();
    let seconds = report.frames as f64 / f64::from(report.sample_rate);
    let tail = if report.tail_frames > 0 {
        format!(
            ", with {:.1} s of tail",
            report.tail_frames as f64 / f64::from(project_rate)
        )
    } else {
        String::new()
    };
    let warnings = match report.warnings.len() {
        0 => String::new(),
        n => format!(" ({n} warning{})", if n == 1 { "" } else { "s" }),
    };
    // The master's loudness when there is one.
    let loud = report
        .files
        .iter()
        .zip(&report.loudness)
        .find(|((_, s), _)| s.kind == atomik_model::StemKind::Master)
        .map_or_else(String::new, |((_, s), l)| {
            format!("; {} {}", s.name, l.summary())
        });
    format!(
        "Exported {n} stem{} to {folder}: {}, {}, {}{tail}{warnings}{loud}{}",
        if n == 1 { "" } else { "s" },
        depth_label(values),
        rate_label(report.sample_rate),
        clock(seconds),
        stems_levelled(report)
    )
}

/// The toast of a finished export: "Exported song.wav: 24-bit, 48 kHz, 1:05.3; -14.2 LUFS,
/// -0.8 dBTP, range 6.3 LU".
fn describe(report: &ExportReport, values: &ExportValues, project_rate: u32) -> String {
    let file = report
        .path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let depth = depth_label(values);
    let seconds = report.frames as f64 / f64::from(report.sample_rate);
    let tail = if report.tail_frames > 0 {
        format!(
            ", with {:.1} s of tail",
            report.tail_frames as f64 / f64::from(project_rate)
        )
    } else {
        String::new()
    };
    let warnings = match report.warnings.len() {
        0 => String::new(),
        n => format!(" ({n} warning{})", if n == 1 { "" } else { "s" }),
    };
    let also = if values.also_mp3 && !values.file.is_lossy() {
        let name = report
            .path
            .with_extension(LossyCodec::Mp3.extension())
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        format!(", and {name} (MP3 {ALSO_MP3_KBPS} kbps)")
    } else {
        String::new()
    };
    format!(
        "Exported {file}{also}: {depth}, {}, {}{tail}{warnings}; {}{}",
        rate_label(report.sample_rate),
        clock(seconds),
        report.loudness.summary(),
        normalised(report),
    )
}

/// What finishing the render did, as the end of the toast: `; was -18.2 LUFS, -3.1 dBTP; turned
/// up 4.2 dB`.
pub(crate) fn normalised(report: &ExportReport) -> String {
    report
        .normalise
        .as_ref()
        .map_or_else(String::new, |n| format!("; {}", n.summary()))
}

impl<S: EngineSink> AppCore<S> {
    // ------------------------------------------------------------------ queries

    /// True while an export renders.
    pub fn audio_export_busy(&self) -> bool {
        self.audio.export.running.is_some()
    }

    /// Whether `scope` can be exported now: no export runs and its range is not empty.
    pub fn can_export_audio(&self, scope: ExportScope) -> bool {
        self.export_audio_refusal(scope).is_none()
    }

    /// Why `scope` cannot be exported, for the message of the menu item.
    pub fn export_audio_refusal(&self, scope: ExportScope) -> Option<String> {
        if self.audio_export_busy() {
            return Some("An export is running: wait for it, or cancel it".to_owned());
        }
        if scope == ExportScope::Stems && self.doc().console.channels.is_empty() {
            return Some("There are no mixer strips to export as stems".to_owned());
        }
        if scope == ExportScope::Selection && self.export_selection().is_none() {
            return Some("Select a time range on a lane to export it".to_owned());
        }
        let span = span_of(scope, &ExportValues::default(), self.export_selection());
        span_frames(self.doc(), span).err().map(|e| e.to_string())
    }

    /// The time selection an export can take: the range selected on the lanes of the
    /// arrangement, as `(start, end)` ticks, when it is not empty.
    pub fn export_selection(&self) -> Option<(i64, i64)> {
        self.arrangement
            .lane_ranges()
            .map(|(_, start, end)| (start, end))
            .filter(|(start, end)| start < end)
    }

    /// Whether FFmpeg, which encodes MP3, AAC and Opus, can be used: found, being looked for, or
    /// missing with the line that says how to set it up (the export panel greys the three formats
    /// then).
    pub fn export_encoder(&self) -> EncoderState {
        match self.video_status() {
            FfmpegStatus::Found(_) => EncoderState::Ready,
            FfmpegStatus::Unchecked => EncoderState::Checking,
            FfmpegStatus::Missing { .. } => EncoderState::Missing(
                "MP3, AAC and Opus need FFmpeg: set its folder in Settings > Video or put it on your PATH."
                    .to_owned(),
            ),
            FfmpegStatus::TooOld { .. } => EncoderState::Missing(format!(
                "MP3, AAC and Opus need FFmpeg {} or later: update it, or set a folder in Settings > Video.",
                atomik_video::MIN_MAJOR
            )),
            FfmpegStatus::Broken { .. } => EncoderState::Missing(
                "The FFmpeg that was found does not run: set a working folder in Settings > Video."
                    .to_owned(),
            ),
        }
    }

    /// The file an export of `scope` to `path` writes with these `values` (see [`export_file`]).
    pub fn export_file_for(
        &self,
        scope: ExportScope,
        path: &Path,
        values: &ExportValues,
    ) -> PathBuf {
        export_file(scope, path, values)
    }

    /// The sample rate of the project in Hz (the rate of an export that does not convert).
    pub fn project_sample_rate(&self) -> u32 {
        self.doc().sample_rate
    }

    /// The fraction done, `0.0..=1.0`, and a line saying what runs, while an export renders.
    pub fn audio_export_progress(&self) -> Option<(f32, String)> {
        let running = self.audio.export.running.as_ref()?;
        let fraction = f32::from_bits(running.progress.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        if running.film.is_some() {
            return Some((fraction, "Making the film".to_owned()));
        }
        let what = match running.scope {
            ExportScope::Song => "Rendering the song",
            ExportScope::Loop => "Rendering the loop",
            ExportScope::Selection => "Rendering the selection",
            ExportScope::Stems => "Rendering the stems",
        };
        Some((fraction, what.to_owned()))
    }

    // ------------------------------------------------------------------ commands

    /// Starts the export of `scope` to `path` with the panel's `values` (see the module docs).
    ///
    /// # Errors
    /// An export runs already, the range is empty, or the worker cannot start; the message is
    /// also shown as the toast.
    pub fn start_audio_export(
        &mut self,
        scope: ExportScope,
        path: PathBuf,
        values: ExportValues,
    ) -> Result<(), String> {
        let refusal = self.export_audio_refusal(scope).or_else(|| {
            if values.file == ExportFile::Flac && values.depth == ExportDepth::Float32 {
                return Some("FLAC holds 16-bit and 24-bit audio, not 32-bit float".to_owned());
            }
            if values.file.is_lossy() {
                if self.video_tool_and_folder().is_none() {
                    return Some(
                        "MP3, AAC and Opus need FFmpeg, which is not available here".to_owned(),
                    );
                }
                if let EncoderState::Missing(why) = self.export_encoder() {
                    return Some(why);
                }
            }
            if wants_extra_mp3(scope, &values) {
                if self.video_tool_and_folder().is_none() {
                    return Some(
                        "The extra MP3 needs FFmpeg, which is not available here".to_owned(),
                    );
                }
                if let EncoderState::Missing(why) = self.export_encoder() {
                    return Some(why);
                }
            }
            if scope == ExportScope::Stems && values.selection && self.export_selection().is_none()
            {
                return Some("Select a time range on a lane to export it".to_owned());
            }
            // Stems between the locators or the selection need a range of their own.
            let span = span_of(scope, &values, self.export_selection());
            span_frames(self.doc(), span).err().map(|e| e.to_string())
        });
        if let Some(why) = refusal {
            self.reject(why.clone());
            return Err(why);
        }
        // The file keeps the name the dialog gave it, with the extension of the container; the
        // stems go to a folder of that name.
        let path = export_file(scope, &path, &values);
        let file = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let job = self.audio.export.next_job;
        self.audio.export.next_job += 1;
        let work = self.export_work(scope, path, &values);
        let started = export_worker::spawn(
            self.audio.tx.clone(),
            (self.audio.generation, job),
            (work, self.ara_live()),
            (Arc::clone(&cancel), Arc::clone(&progress)),
        );
        match started {
            Ok(()) => {
                self.audio.pending += 1;
                self.audio.export.running = Some(Running {
                    job,
                    scope,
                    file,
                    values,
                    film: None,
                    cancel,
                    progress,
                });

                Ok(())
            }
            Err(e) => {
                let why = format!("cannot start the export: {e}");
                self.reject(why.clone());
                Err(why)
            }
        }
    }

    /// The question to ask before the export of `scope` to `path` starts, when the render may not
    /// fit in the memory that is free (see [`atomik_render::estimate`]): `None` when it fits, when
    /// the system does not say, and when this very question was asked just before (the second
    /// start goes on). The estimate is rough and the system can page, so it is a question, never a
    /// refusal.
    pub fn export_memory_question(
        &mut self,
        scope: ExportScope,
        path: &Path,
        values: &ExportValues,
    ) -> Option<String> {
        let request = export_request(scope, values, self.export_selection());
        let doc = self.doc();
        let needed = if scope == ExportScope::Stems {
            let strips = atomik_model::stem_sources(doc, &self.registry).len();
            let span = (request.span, request.tail_seconds);
            atomik_render::estimate::stems_bytes(doc, span, strips, &|_| false)
        } else {
            atomik_render::estimate::export_bytes(doc, &request, &|_| false)
        }
        .ok()?;
        let free = self.memory_ask(&format!("export:{scope:?}:{}", path.display()), needed)?;
        Some(format!(
            "This export needs about {} of memory and {} is free: press EXPORT again to go on, or cancel",
            crate::memory_limits::size_text(needed),
            crate::memory_limits::size_text(free)
        ))
    }

    /// The work of the export of `scope` to `path` (already named for its container) with
    /// `values`: a copy of the document and everything the worker needs.
    pub(super) fn export_work(
        &self,
        scope: ExportScope,
        path: PathBuf,
        values: &ExportValues,
    ) -> Work {
        let path_for_extra = path.clone();
        Work {
            doc: self.doc().clone(),
            request: export_request(scope, values, self.export_selection()),
            format: export_format_at(values, self.doc().sample_rate),
            target: match scope {
                ExportScope::Stems => Target::Stems {
                    folder: path,
                    strip: if values.dry {
                        StemStrip::Dry
                    } else {
                        StemStrip::Full
                    },
                    level: stems_level_for(values),
                },
                _ => Target::File(path),
            },
            bundle_root: self.bundle_root().map(Path::to_path_buf),
            plugins: PluginEnv {
                cache: self.plugins.cache.clone(),
                settings: self.plugins.settings.clone(),
                isolation: self.plugins.freeze_isolation.clone(),
            },
            lossy: self.lossy_job(values),
            film: None,
            finish: if scope == ExportScope::Stems {
                Finish::default()
            } else {
                finish_for(values.mono, values.loudness, values.ceiling)
            },
            also: extra_file(scope, &path_for_extra, values)
                .and_then(|extra| Some((self.mp3_job(values)?, extra))),
        }
    }

    /// The encoding step of a compressed export, with the song's title and author as tags.
    fn lossy_job(&self, values: &ExportValues) -> Option<export_worker::Lossy> {
        let codec = lossy_codec(values.file)?;
        let (tool, folder) = self.video_tool_and_folder()?;
        let info = &self.doc().info;
        Some(export_worker::Lossy {
            tool,
            folder,
            codec,
            quality: lossy_quality(values)?,
            tags: Tags {
                title: info.title.clone(),
                author: info.author.clone(),
                ..Tags::default()
            },
        })
    }

    /// The encoding step of the extra MP3 next to a lossless file.
    fn mp3_job(&self, _values: &ExportValues) -> Option<export_worker::Lossy> {
        let (tool, folder) = self.video_tool_and_folder()?;
        let info = &self.doc().info;
        Some(export_worker::Lossy {
            tool,
            folder,
            codec: LossyCodec::Mp3,
            quality: LossyQuality::Cbr(u32::from(ALSO_MP3_KBPS)),
            tags: Tags {
                title: info.title.clone(),
                author: info.author.clone(),
                ..Tags::default()
            },
        })
    }

    /// Stops the running export; nothing is written.
    pub fn cancel_audio_export(&mut self) {
        match &self.audio.export.running {
            Some(r) => r.cancel.store(true, Ordering::Relaxed),
            None => self.reject("No export is running".to_owned()),
        }
    }

    /// An export finished (or failed, or was stopped): says so.
    pub(super) fn apply_exported(&mut self, job: u64, result: Result<Option<Done>, String>) {
        let Some(running) = self.audio.export.running.take_if(|r| r.job == job) else {
            return;
        };
        match result {
            Err(e) => self.reject(format!("Export of {} failed: {e}", running.file)),
            Ok(None) => self.reject(format!("Export of {} cancelled", running.file)),
            Ok(Some(done)) => {
                self.audio.export.finished = self.audio.export.finished.saturating_add(1);
                let rate = self.doc().sample_rate;
                // The report says how the export sits against the project's delivery target.
                let target = self.doc().delivery.clone();
                let against = |l: &atomik_render::loudness::LoudnessReport| {
                    target.as_ref().map_or_else(String::new, |t| {
                        format!("; {}", t.compare(l.integrated_lufs, l.true_peak_dbtp))
                    })
                };
                let message = match done {
                    Done::Film(report, picture) => {
                        log::info!("exported {}: {}", running.file, report.loudness.summary());
                        film::describe_film(&report, picture, running.film.as_ref())
                            + &normalised(&report)
                            + &against(&report.loudness)
                    }
                    Done::File(report) => {
                        log::info!("exported {}: {}", running.file, report.loudness.summary());
                        describe(&report, &running.values, rate) + &against(&report.loudness)
                    }
                    Done::Stems(report) => {
                        for (((path, _), loudness), level) in report
                            .files
                            .iter()
                            .zip(&report.loudness)
                            .zip(&report.normalise)
                        {
                            let name = path
                                .file_name()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                            // With a loudness target the line says what the stem was before.
                            let was = level
                                .as_ref()
                                .map_or_else(String::new, |n| format!("; {}", n.summary()));
                            log::info!("exported stem {name}: {}{was}", loudness.summary());
                        }
                        let master = report
                            .files
                            .iter()
                            .zip(&report.loudness)
                            .find(|((_, s), _)| s.kind == atomik_model::StemKind::Master)
                            .map(|(_, l)| against(l))
                            .unwrap_or_default();
                        describe_stems(&report, &running.values, rate) + &master
                    }
                };
                self.reject(message);
            }
        }
    }
}
