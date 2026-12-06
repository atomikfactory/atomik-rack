//! Audio import helpers: which files are audio, how long a clip for an
//! asset is, and the background workers that decode, store and load assets off the UI thread.
//!
//! The worker side is deliberately message-passing only: a worker owns a clone of the project
//! [`Bundle`], does the slow work (decode, resample, write the asset and its peaks, read them
//! back into RAM) and sends `Msg`s over one channel; [`crate::AppCore`] drains the channel
//! on the UI thread (every frame, and in tests through `wait_background`) and applies the
//! results to the document. A `DoneGuard` sends the completion message even if a worker
//! panics, so a counter of running workers can never get stuck.

use crate::audio_writer::TakeResult;
use crate::stream_source::{Candidate, StreamRule, decoded_bytes, open_stream_asset, plan};
use atomik_audio_file::{AssetInfo, Bundle, FileMeta, ImportLimits, PeakPyramid};
use atomik_device_sdk::SampleBuffer;
use atomik_engine::SongAsset;
use atomik_model::Song;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;

/// File extensions the import dialog offers (decoded by `atomik-audio-file`).
pub const AUDIO_EXTENSIONS: [&str; 7] = ["wav", "aif", "aiff", "flac", "mp3", "ogg", "m4a"];

/// True if `path` has one of the [`AUDIO_EXTENSIONS`] (any case).
pub fn is_audio_path(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        AUDIO_EXTENSIONS
            .iter()
            .any(|known| e.eq_ignore_ascii_case(known))
    })
}

/// The length in ticks of a clip that plays `frames` frames starting at `start_tick`: the
/// smallest whole number of ticks whose span, through the song's tempo map
/// ([`Song::frame_at`]), is at least `frames` (audio is not stretched). At least 1, at
/// most [`atomik_model::song::MAX_TICK`].
pub fn ticks_for_frames(song: &Song, start_tick: i64, frames: u64, sample_rate: u32) -> i64 {
    atomik_model::ticks_for_frames(song, start_tick, frames, sample_rate)
}

/// A decoded asset ready for the engine and the view.
pub(crate) struct Loaded {
    /// Asset id.
    pub hash: String,
    /// What the model stores (set by imports; `None` for assets loaded on open).
    pub info: Option<AssetInfo>,
    /// How the engine plays it: all samples in RAM, or streamed from the bundle's file above
    /// the streaming threshold ([`crate::stream_source`]).
    pub asset: SongAsset,
    /// The waveform peaks.
    pub peaks: Arc<PeakPyramid>,
    /// What the source file says about its tempo (set by imports; empty otherwise).
    pub meta: FileMeta,
}

/// The peaks a worker builds for one revision of an ARA edit's render buffer.
pub(crate) struct AraPeaks {
    pub edit: atomik_model::AraEditId,
    pub revision: u64,
    /// The source frame the buffer starts at.
    pub base: u64,
    /// The frames the peaks cover.
    pub frames: u64,
    /// The buffer's samples, shared with the render store.
    pub data: Arc<[Vec<f32>]>,
    /// The peaks, filled in by the worker.
    pub peaks: Option<Arc<PeakPyramid>>,
}

/// What workers tell the UI thread.
pub(crate) enum Msg {
    /// One file of an import batch finished (or failed).
    Imported {
        generation: u64,
        batch: u64,
        path: PathBuf,
        result: Result<Loaded, String>,
    },
    /// An import worker has finished all its files.
    BatchDone { generation: u64 },
    /// One asset of an open project was loaded (or failed).
    Loaded {
        generation: u64,
        hash: String,
        result: Result<Loaded, String>,
    },
    /// A load worker has finished.
    LoadDone,
    /// A project archive was written or unpacked (or failed or was stopped): see
    /// [`crate::archive_worker`]. The project it belongs to does not matter, so there is no
    /// generation.
    Archived {
        job: u64,
        result: Box<Result<crate::archive_worker::Done, atomik_audio_file::ArchiveError>>,
    },
    /// FFmpeg was looked for, or a film was prepared (or it failed or was stopped): see
    /// [`crate::video_worker`]. The project it belongs to does not matter, so there is no
    /// generation.
    Video {
        job: u64,
        done: Box<crate::video_worker::Done>,
    },
    /// A film was probed, before its proxy is built (Import Video, Relink Video): see
    /// [`crate::video_worker`].
    VideoProbed {
        job: u64,
        probe: Box<atomik_video::ProbeInfo>,
    },
    /// An instrument file (SFZ, SoundFont) was read, its samples stored and its regions made
    /// into zones (or it failed): see [`crate::instrument_import`].
    Instrument {
        generation: u64,
        device: atomik_model::DeviceKey,
        path: PathBuf,
        result: Box<Result<crate::instrument_import::ImportedInstrument, String>>,
    },
    /// A song file of another DAW was read for the import dialog (or it failed): see
    /// [`crate::project_import`].
    ProjectPlanned {
        generation: u64,
        path: PathBuf,
        result: Box<Result<crate::project_import::ProjectPlan, String>>,
    },
    /// A song file of another DAW was read, its recordings stored and its arrangement mapped
    /// (or it failed): see [`crate::project_import`].
    Project {
        generation: u64,
        path: PathBuf,
        result: Box<Result<crate::project_import::ImportedProject, String>>,
    },
    /// An asset was loaded fully into RAM for a sampler, or failed.
    Sampled {
        generation: u64,
        hash: String,
        result: Result<Arc<SampleBuffer>, String>,
    },
    /// Transient detection of a loop slicer's loop finished: the markers or the
    /// failure, with the job that asked.
    Sliced {
        generation: u64,
        job: SliceJob,
        result: Result<Vec<u64>, String>,
    },
    /// A folder scan for missing audio finished: the files found, see
    /// [`crate::audio_relink`].
    Scanned {
        generation: u64,
        root: PathBuf,
        found: Vec<(String, PathBuf)>,
        truncated: bool,
    },
    /// The audio of a project was resampled for a rate conversion: `(old asset id, its copy)` in
    /// the order asked, or the first failure.
    Converted {
        generation: u64,
        rate: u32,
        result: Result<Vec<(String, Loaded)>, String>,
    },
    /// The audio a paste brings from a song at another rate was resampled: `(asset id in the
    /// snapshot, its copy)` in the order asked, or the first failure. See
    /// [`crate::AppCore`]'s paste at another rate.
    PasteConverted {
        generation: u64,
        job: u64,
        result: Result<Vec<(String, Loaded)>, String>,
    },
    /// A warp buffer was rendered (`None`: the job was cancelled): see [`crate::AppCore`]'s
    /// warp cache.
    Warped {
        generation: u64,
        key: u64,
        result: Option<SongAsset>,
    },
    /// The peaks of an ARA edit's render buffer were built (`peaks` is `None` when the samples
    /// were not audio): see [`crate::AppCore`]'s ARA waveforms.
    AraPeaks {
        generation: u64,
        built: Box<AraPeaks>,
    },
    /// A freeze or bounce render finished, stored in the bundle (`Ok(None)`: it was cancelled), or
    /// failed: see [`crate::freeze_worker`].
    Frozen {
        generation: u64,
        job: u64,
        result: Box<Result<Option<crate::freeze_worker::Done>, String>>,
    },
    /// A bounce of mixer channels finished, each strip stored in the bundle (`Ok(None)`: it was
    /// cancelled), or failed: see [`crate::channels_worker`].
    Bounced {
        generation: u64,
        job: u64,
        result: Box<Result<Option<crate::channels_worker::Done>, String>>,
    },
    /// An audio export finished and wrote its file (`Ok(None)`: it was cancelled, nothing was
    /// written), or failed: see [`crate::export_worker`].
    Exported {
        generation: u64,
        job: u64,
        result: Box<Result<Option<crate::export_worker::Done>, String>>,
    },
    /// The masking analysis finished (`Ok(None)`: it was cancelled), or failed: see
    /// [`crate::masking_worker`].
    Masked {
        generation: u64,
        job: u64,
        result: Box<Result<Option<crate::masking_worker::MaskAnalysis>, String>>,
    },
    /// The energy measurement finished (`Ok(None)`: it was cancelled), or failed: see
    /// [`crate::energy_worker`].
    Energy {
        generation: u64,
        job: u64,
        result: Box<Result<Option<atomik_model::energy_map::EnergyMap>, String>>,
    },
    /// A stem separation finished (`Ok(None)`: it was cancelled), or failed: see
    /// [`crate::stems_worker`].
    Stems {
        generation: u64,
        job: u64,
        result: Box<Result<Option<crate::stems_worker::Done>, String>>,
    },
    /// The master measurement of the Delivery panel finished (`Ok(None)`: it was cancelled), or
    /// failed: see [`crate::delivery_worker`].
    Delivery {
        generation: u64,
        job: u64,
        result: Box<Result<Option<atomik_render::loudness::LoudnessReport>, String>>,
    },
    /// The bass reading finished (`Ok(None)`: it was cancelled), or failed: see
    /// [`crate::bass_read_worker`].
    BassRead {
        generation: u64,
        job: u64,
        result: Box<Result<Option<atomik_dsp::bass_read::Reading>, String>>,
    },
    /// A Sound Analyst job finished (`Ok(None)`: it was cancelled), or failed: see
    /// [`crate::sound_worker`].
    Sound {
        generation: u64,
        job: u64,
        result: Box<Result<Option<crate::sound_worker::Outcome>, String>>,
    },
    /// The mix check finished (`Ok(None)`: it was cancelled), or failed: see
    /// [`crate::mixcheck_worker`].
    Checked {
        generation: u64,
        job: u64,
        result: Box<Result<Option<crate::mixcheck_worker::CheckAnalysis>, String>>,
    },
    /// The notes of an audio clip were extracted (or it failed): see the Audio to Notes
    /// section of [`crate::AppCore`].
    Noted {
        generation: u64,
        job: u64,
        result: Result<NotesFound, String>,
    },
    /// The transients of the clip open in the audio clip editor were detected (or it failed):
    /// see the transients section of [`crate::AppCore`]'s audio clip editor.
    Onsets {
        generation: u64,
        job: u64,
        result: Result<Vec<u64>, String>,
    },
    /// The notes of the clip open in the audio clip editor's Vocal mode were found (`None`: the
    /// analysis was stopped), or it failed: see the Vocal section of the audio clip editor.
    Vocal {
        generation: u64,
        job: u64,
        result: Result<Option<VocalFound>, String>,
    },
    /// The audio of one Detect Chords or Detect Key from Audio request was analysed (`None`: it
    /// was stopped), or it failed: see the chords section of [`crate::AppCore`].
    Chords {
        generation: u64,
        job: u64,
        result: Result<Option<ChordsHeard>, String>,
    },
    /// An offline edit of a sample made a new asset (or failed): see the sample edit section of
    /// [`crate::AppCore`].
    Edited {
        generation: u64,
        job: u64,
        result: Result<Box<Loaded>, String>,
    },
    /// An audio take was written and stored (or failed): see [`crate::audio_writer`].
    Recorded {
        generation: u64,
        result: Result<TakeResult, String>,
    },
}

/// What a notes worker found in the audio of a clip.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NotesFound {
    /// The notes, in frames from the start of the analysed audio.
    pub notes: Vec<atomik_model::FoundNote>,
}

/// What a transient-detection worker was asked for: carried through the
/// worker and back, so the UI thread knows what to apply the markers to.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SliceJob {
    /// The loop slicer.
    pub device: atomik_model::DeviceKey,
    /// The loop asset.
    pub asset: String,
    /// Frames of the loop asset.
    pub frames: u64,
    /// The session sample rate.
    pub rate: u32,
    /// Sensitivity in percent (0..=100).
    pub sensitivity: u8,
    /// `Some(beats)` for a fresh loop (set `loop.beats`, replace the zones); `None` for a
    /// re-slice of the current loop (keep the per-slice fields).
    pub load_beats: Option<u32>,
}

/// Where a detection worker gets the loop's samples from.
pub(crate) enum LoopSource {
    /// The RAM buffer the sampler cache holds.
    Buffer(Arc<SampleBuffer>),
    /// A streamed asset: the worker reads the whole file itself.
    File(Bundle, String),
}

/// Starts a worker that detects the transients of `source` and sends [`Msg::Sliced`].
pub(crate) fn spawn_onsets(
    tx: Sender<Msg>,
    generation: u64,
    job: SliceJob,
    source: LoopSource,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-onsets".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let result = (|| {
                let buffer = match source {
                    LoopSource::Buffer(b) => b,
                    LoopSource::File(bundle, hash) => load_sample_buffer(&bundle, &hash)?,
                };
                let channels: Vec<&[f32]> = buffer.data.iter().map(Vec::as_slice).collect();
                Ok(atomik_dsp::onset::detect_onsets(
                    &channels,
                    job.rate,
                    f32::from(job.sensitivity.min(100)) / 100.0,
                ))
            })();
            let _ = tx.send(Msg::Sliced {
                generation,
                job,
                result,
            });
        })
        .map(|_| ())
}

/// The notes a Vocal mode analysis found, in asset frames.
pub(crate) type VocalFound = Vec<atomik_dsp::stretch::psola::VocalNote>;

/// The harmony analysis of each clip of a Detect Chords or Detect Key from Audio request, in the
/// order of the request.
pub(crate) type ChordsHeard = Vec<atomik_dsp::harmony::Analysis>;

/// Starts a worker that runs `work` (the harmony analysis of the clips of one request) and sends
/// [`Msg::Chords`]; a panic sends a failure instead, so the request can never stay open.
pub(crate) fn spawn_chords(
    tx: Sender<Msg>,
    generation: u64,
    job: u64,
    work: Box<dyn FnOnce() -> Result<Option<ChordsHeard>, String> + Send>,
) -> std::io::Result<()> {
    struct Sent {
        tx: Sender<Msg>,
        generation: u64,
        job: u64,
        sent: bool,
    }
    impl Sent {
        fn send(&mut self, result: Result<Option<ChordsHeard>, String>) {
            self.sent = true;
            let _ = self.tx.send(Msg::Chords {
                generation: self.generation,
                job: self.job,
                result,
            });
        }
    }
    impl Drop for Sent {
        fn drop(&mut self) {
            if !self.sent {
                self.send(Err("the analysis stopped unexpectedly".to_owned()));
            }
        }
    }
    std::thread::Builder::new()
        .name("atomik-chords".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let mut sent = Sent {
                tx,
                generation,
                job,
                sent: false,
            };
            let result = work();
            sent.send(result);
        })
        .map(|_| ())
}

/// Starts a worker that runs `work` (the note analysis of one clip for Vocal mode) and sends
/// [`Msg::Vocal`]; a panic sends a failure instead, so the request can never stay open.
pub(crate) fn spawn_vocal(
    tx: Sender<Msg>,
    generation: u64,
    job: u64,
    work: Box<dyn FnOnce() -> Result<Option<VocalFound>, String> + Send>,
) -> std::io::Result<()> {
    struct Sent {
        tx: Sender<Msg>,
        generation: u64,
        job: u64,
        sent: bool,
    }
    impl Sent {
        fn send(&mut self, result: Result<Option<VocalFound>, String>) {
            self.sent = true;
            let _ = self.tx.send(Msg::Vocal {
                generation: self.generation,
                job: self.job,
                result,
            });
        }
    }
    impl Drop for Sent {
        fn drop(&mut self) {
            if !self.sent {
                self.send(Err("the analysis stopped unexpectedly".to_owned()));
            }
        }
    }
    std::thread::Builder::new()
        .name("atomik-vocal".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let mut sent = Sent {
                tx,
                generation,
                job,
                sent: false,
            };
            let result = work();
            sent.send(result);
        })
        .map(|_| ())
}

/// Starts a worker that runs `work` (the transient detection of one clip) and sends
/// [`Msg::Onsets`]; a panic sends a failure instead, so the request can never stay open.
pub(crate) fn spawn_clip_onsets(
    tx: Sender<Msg>,
    generation: u64,
    job: u64,
    work: Box<dyn FnOnce() -> Result<Vec<u64>, String> + Send>,
) -> std::io::Result<()> {
    struct Sent {
        tx: Sender<Msg>,
        generation: u64,
        job: u64,
        sent: bool,
    }
    impl Sent {
        fn send(&mut self, result: Result<Vec<u64>, String>) {
            self.sent = true;
            let _ = self.tx.send(Msg::Onsets {
                generation: self.generation,
                job: self.job,
                result,
            });
        }
    }
    impl Drop for Sent {
        fn drop(&mut self) {
            if !self.sent {
                self.send(Err("the detection stopped unexpectedly".to_owned()));
            }
        }
    }
    std::thread::Builder::new()
        .name("atomik-clip-onsets".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let mut sent = Sent {
                tx,
                generation,
                job,
                sent: false,
            };
            let result = work();
            sent.send(result);
        })
        .map(|_| ())
}

/// Starts a worker that renders the warp buffer of `job` from `asset` and sends
/// [`Msg::Warped`]; `cancel` stops it early (the result is then `None`).
pub(crate) fn spawn_warp(
    tx: Sender<Msg>,
    generation: u64,
    job: atomik_model::WarpJob,
    asset: SongAsset,
    cancel: Arc<std::sync::atomic::AtomicBool>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-warp".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let stop = || cancel.load(std::sync::atomic::Ordering::Relaxed);
            let result = atomik_render::warp::render_warp(&job, &asset, &stop);
            let _ = tx.send(Msg::Warped {
                generation,
                key: job.key(),
                result,
            });
        })
        .map(|_| ())
}

/// Starts a worker that builds the peak pyramid of the first `frames` frames of `built.data` (an
/// ARA edit's render buffer at `rate`) and sends [`Msg::AraPeaks`], also when it finds no audio
/// in it. The samples are only read; they stay shared with the render store.
pub(crate) fn spawn_ara_peaks(
    tx: Sender<Msg>,
    generation: u64,
    rate: u32,
    mut built: AraPeaks,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-ara-peaks".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let planar: Vec<Vec<f32>> = built
                .data
                .iter()
                .map(|c| c[..(built.frames as usize).min(c.len())].to_vec())
                .collect();
            built.peaks = atomik_audio_file::AudioData::new(rate, planar)
                .ok()
                .and_then(|d| PeakPyramid::build(&d).ok())
                .map(Arc::new);
            let _ = tx.send(Msg::AraPeaks {
                generation,
                built: Box::new(built),
            });
        })
        .map(|_| ())
}

/// Starts a worker that runs `work` (the analysis of one clip) and sends [`Msg::Noted`]; a panic
/// sends a failure instead, so the job can never stay running.
pub(crate) fn spawn_notes(
    tx: Sender<Msg>,
    generation: u64,
    job: u64,
    work: Box<dyn FnOnce() -> Result<NotesFound, String> + Send>,
) -> std::io::Result<()> {
    struct Sent {
        tx: Sender<Msg>,
        generation: u64,
        job: u64,
        sent: bool,
    }
    impl Sent {
        fn send(&mut self, result: Result<NotesFound, String>) {
            self.sent = true;
            let _ = self.tx.send(Msg::Noted {
                generation: self.generation,
                job: self.job,
                result,
            });
        }
    }
    impl Drop for Sent {
        fn drop(&mut self) {
            if !self.sent {
                self.send(Err("the analysis stopped unexpectedly".to_owned()));
            }
        }
    }
    std::thread::Builder::new()
        .name("atomik-notes".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let mut sent = Sent {
                tx,
                generation,
                job,
                sent: false,
            };
            let result = work();
            sent.send(result);
        })
        .map(|_| ())
}

/// Sends the failure of a recording writer thread that ended without a result (a panic), and
/// is disarmed by a result or a cancel.
pub(crate) struct RecDoneGuard {
    tx: Sender<Msg>,
    generation: u64,
    armed: bool,
}

impl RecDoneGuard {
    pub(crate) fn new(tx: Sender<Msg>, generation: u64) -> Self {
        Self {
            tx,
            generation,
            armed: true,
        }
    }

    /// Sends the take's result.
    pub(crate) fn send(&mut self, result: Result<TakeResult, String>) {
        self.armed = false;
        let _ = self.tx.send(Msg::Recorded {
            generation: self.generation,
            result,
        });
    }

    /// The take was cancelled: nothing to report.
    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for RecDoneGuard {
    fn drop(&mut self) {
        if self.armed {
            self.send(Err("the recording writer stopped unexpectedly".to_owned()));
        }
    }
}

/// Sends a message when dropped (the completion of a worker, panic or not).
pub(crate) struct DoneGuard(pub(crate) Sender<Msg>, pub(crate) Option<Msg>);

impl Drop for DoneGuard {
    fn drop(&mut self) {
        if let Some(msg) = self.1.take() {
            let _ = self.0.send(msg);
        }
    }
}

/// The file name of `path` for messages.
pub(crate) fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// The hashes of the assets decoded whole into memory by [`load_streamed_or_whole`], for tests
/// that check a streamed asset was never decoded.
#[cfg(test)]
pub(crate) static DECODED_WHOLE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Prepares an asset of `bundle` for the engine, with its peaks: fully loaded into memory, or
/// streamed from its file when `rule` says so (an asset above the threshold, or one the session
/// budget moves to the disk). A loaded asset counts in `rule`'s resident bytes.
pub(crate) fn load_asset(
    bundle: &Bundle,
    hash: &str,
    rule: &mut StreamRule,
) -> Result<Loaded, String> {
    load_asset_for(bundle, hash, rule, true)
}

/// [`load_asset`] for an asset that `may_stream` or not (a sampler's audio stays in RAM
/// whatever the budget).
pub(crate) fn load_asset_for(
    bundle: &Bundle,
    hash: &str,
    rule: &mut StreamRule,
    may_stream: bool,
) -> Result<Loaded, String> {
    let (frames, channels) = asset_shape(bundle, hash)?;
    let streamed = channels.is_some_and(|ch| rule.admit(frames, ch, may_stream));
    load_streamed_or_whole(bundle, hash, streamed)
}

/// The frames and the channel count (`None` when it does not fit 16 bits) of an asset of
/// `bundle`, from its file header.
fn asset_shape(bundle: &Bundle, hash: &str) -> Result<(u64, Option<u16>), String> {
    let reader = bundle.stream_reader(hash).map_err(|e| e.to_string())?;
    Ok((reader.frames(), u16::try_from(reader.channel_count()).ok()))
}

/// The asset `hash` as the engine plays it: streamed from its file, or decoded whole.
fn load_streamed_or_whole(bundle: &Bundle, hash: &str, streamed: bool) -> Result<Loaded, String> {
    let asset = if streamed {
        open_stream_asset(bundle, hash).map_err(|e| e.to_string())?
    } else {
        #[cfg(test)]
        DECODED_WHOLE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(hash.to_owned());
        let data = bundle.load(hash).map_err(|e| e.to_string())?;
        SongAsset::memory(Arc::from(data.channels))
    };
    let peaks = bundle.load_peaks(hash).map_err(|e| e.to_string())?;
    Ok(Loaded {
        hash: hash.to_owned(),
        info: None,
        asset,
        peaks: Arc::new(peaks),
        meta: FileMeta::default(),
    })
}

/// Decodes `path`, converts it to `rate`, stores it in `bundle` and loads it back.
pub(crate) fn import_file(
    bundle: &mut Bundle,
    path: &Path,
    (rate, limits): (u32, ImportLimits),
    rule: &mut StreamRule,
) -> Result<Loaded, String> {
    let (info, _) = bundle
        .import_limited(path, rate, limits)
        .map_err(|e| e.to_string())?;
    let mut loaded = load_asset(bundle, &info.hash, rule)?;
    loaded.meta = atomik_audio_file::read_file_meta(path);
    loaded.info = Some(info);
    Ok(loaded)
}

/// Starts a worker that imports `paths` one after another into `bundle`.
pub(crate) fn spawn_import(
    tx: Sender<Msg>,
    generation: u64,
    batch: u64,
    mut bundle: Bundle,
    (rate, limits): (u32, ImportLimits),
    mut rule: StreamRule,
    paths: Vec<PathBuf>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-import".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::BatchDone { generation }));
            for path in paths {
                let result = import_file(&mut bundle, &path, (rate, limits), &mut rule);
                let _ = tx.send(Msg::Imported {
                    generation,
                    batch,
                    path,
                    result,
                });
            }
        })
        .map(|_| ())
}

/// Starts a worker that reads the instrument file `path`, stores its samples in `bundle` at
/// `rate` and sends [`Msg::Instrument`].
pub(crate) fn spawn_instrument(
    tx: Sender<Msg>,
    generation: u64,
    mut bundle: Bundle,
    rate: u32,
    mut rule: StreamRule,
    device: atomik_model::DeviceKey,
    path: PathBuf,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-instrument".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let result =
                crate::instrument_import::load_instrument(&mut bundle, &path, rate, &mut rule);
            let _ = tx.send(Msg::Instrument {
                generation,
                device,
                path,
                result: Box::new(result),
            });
        })
        .map(|_| ())
}

/// Starts a worker that scans `root` for the files of `wanted` and sends [`Msg::Scanned`].
pub(crate) fn spawn_scan(
    tx: Sender<Msg>,
    generation: u64,
    root: PathBuf,
    wanted: Vec<crate::audio_relink::Wanted>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-relink-scan".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let result = crate::audio_relink::scan_folder(&root, &wanted);
            let _ = tx.send(Msg::Scanned {
                generation,
                root,
                found: result.found,
                truncated: result.truncated,
            });
        })
        .map(|_| ())
}

/// Starts a worker that loads the assets `hashes` of `bundle`. The worker decides for the whole
/// list before it loads any ([`decide_list`]), so an asset that will stream is never decoded;
/// `ram_only` names the assets a sampler uses, which stay in RAM.
pub(crate) fn spawn_load(
    tx: Sender<Msg>,
    generation: u64,
    bundle: Bundle,
    rule: StreamRule,
    (ram_only, hashes): (BTreeSet<String>, Vec<String>),
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-load".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let streams = decide_list(&bundle, &hashes, rule, &ram_only);
            for hash in hashes {
                let result = load_streamed_or_whole(&bundle, &hash, streams.contains(&hash));
                let _ = tx.send(Msg::Loaded {
                    generation,
                    hash,
                    result,
                });
            }
        })
        .map(|_| ())
}

/// The assets of `hashes` that stream under `rule` ([`crate::stream_source::plan`], from the
/// size in each file's header). When the budget moved some to the disk, one line in the log
/// says how many and what stays resident.
fn decide_list(
    bundle: &Bundle,
    hashes: &[String],
    rule: StreamRule,
    ram_only: &BTreeSet<String>,
) -> BTreeSet<String> {
    let items: Vec<Candidate<String>> = hashes
        .iter()
        .filter_map(|hash| {
            let (frames, channels) = asset_shape(bundle, hash).ok()?;
            Some(Candidate {
                key: hash.clone(),
                bytes: decoded_bytes(frames, channels?),
                may_stream: !ram_only.contains(hash),
            })
        })
        .collect();
    let streams = plan(&items, rule);
    if let Some(budget) = rule.budget {
        let by_threshold = plan(
            &items,
            StreamRule {
                budget: None,
                ..rule
            },
        );
        let moved = streams.len() - by_threshold.len();
        if moved > 0 {
            let resident: u64 = items
                .iter()
                .filter(|i| !streams.contains(&i.key))
                .map(|i| i.bytes)
                .sum::<u64>()
                .saturating_add(rule.resident);
            log::info!(
                "audio memory: {moved} of {} files stream from disk to keep {} of audio in memory \
                 (budget {})",
                items.len(),
                crate::memory_limits::size_text(resident),
                crate::memory_limits::size_text(budget),
            );
        }
    }
    streams
}

/// Starts a worker that copies the assets `hashes` the bundle lacks from the bundle folders
/// `sources` (another open song's) and loads them. A file no source has comes back as a load
/// error, which lists it as missing.
pub(crate) fn spawn_fetch(
    tx: Sender<Msg>,
    generation: u64,
    bundle: Bundle,
    sources: Vec<PathBuf>,
    mut rule: StreamRule,
    hashes: Vec<String>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-fetch".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            for hash in hashes {
                let wanted: std::collections::BTreeSet<String> = [hash.clone()].into();
                let result = match bundle.collect_from(&sources, &wanted) {
                    Ok(report) if report.missing.contains(&hash) => {
                        Err("the song it was copied from no longer has the file".to_owned())
                    }
                    Ok(_) => load_asset(&bundle, &hash, &mut rule),
                    Err(e) => Err(e.to_string()),
                };
                let _ = tx.send(Msg::Loaded {
                    generation,
                    hash,
                    result,
                });
            }
        })
        .map(|_| ())
}

/// Starts a worker that resamples the assets `assets` (`(id, display name)`) of `bundle` to
/// `rate`, stores the copies and loads them, then sends one [`Msg::Converted`].
pub(crate) fn spawn_convert(
    tx: Sender<Msg>,
    generation: u64,
    mut bundle: Bundle,
    rate: u32,
    mut rule: StreamRule,
    assets: Vec<(String, String)>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-rate".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let result = assets
                .into_iter()
                .map(|(hash, name)| {
                    let info = bundle
                        .convert_rate(&hash, rate, &name)
                        .map_err(|e| format!("{name}: {e}"))?;
                    let mut loaded = load_asset(&bundle, &info.hash, &mut rule)?;
                    loaded.info = Some(info);
                    Ok((hash, loaded))
                })
                .collect();
            let _ = tx.send(Msg::Converted {
                generation,
                rate,
                result,
            });
        })
        .map(|_| ())
}

/// Starts a worker for a paste from a song at another rate: it resamples each of `assets`
/// (`(id, display name)`) to `rate`, reading the original from `bundle` or else from the bundle
/// folders `sources` (the other song's, which are never written), stores the copies in `bundle`
/// and loads them, then sends one [`Msg::PasteConverted`].
#[allow(clippy::too_many_arguments, reason = "one job, every field is its own")]
pub(crate) fn spawn_convert_paste(
    tx: Sender<Msg>,
    generation: u64,
    job: u64,
    mut bundle: Bundle,
    sources: Vec<PathBuf>,
    rate: u32,
    mut rule: StreamRule,
    assets: Vec<(String, String)>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-paste-rate".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let result = assets
                .into_iter()
                .map(|(hash, name)| {
                    let info = bundle
                        .convert_rate_from(&sources, &hash, rate, &name)
                        .map_err(|e| format!("{name}: {e}"))?;
                    let mut loaded = load_asset(&bundle, &info.hash, &mut rule)?;
                    loaded.info = Some(info);
                    Ok((hash, loaded))
                })
                .collect();
            let _ = tx.send(Msg::PasteConverted {
                generation,
                job,
                result,
            });
        })
        .map(|_| ())
}

/// Brings the asset `hash` of a library item's bundle `from` into `to` (a file copy, unless
/// `to` has it already) and loads it.
fn adopt_asset(
    from: &Path,
    to: &Bundle,
    hash: &str,
    rule: &mut StreamRule,
) -> Result<Loaded, String> {
    if !to.exists(hash) {
        let source = Bundle::open(from)
            .map_err(|_| "the item has no audio folder".to_string())?
            .asset_path(hash);
        if !source.is_file() {
            return Err("the item does not hold this audio".to_string());
        }
        std::fs::create_dir_all(to.audio_dir()).map_err(|e| e.to_string())?;
        crate::browser_workers::copy_atomic(&source, &to.asset_path(hash))
            .map_err(|e| e.to_string())?;
    }
    load_asset(to, hash, rule)
}

/// Starts a worker that adopts the assets `hashes` of the item bundle `from` into `to`: it
/// copies the files `to` lacks, then loads them (a failure comes back as a failed load of that
/// asset, which the core lists as missing).
pub(crate) fn spawn_adopt(
    tx: Sender<Msg>,
    generation: u64,
    from: PathBuf,
    to: Bundle,
    mut rule: StreamRule,
    hashes: Vec<String>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-adopt".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            for hash in hashes {
                let result = adopt_asset(&from, &to, &hash, &mut rule);
                let _ = tx.send(Msg::Loaded {
                    generation,
                    hash,
                    result,
                });
            }
        })
        .map(|_| ())
}

/// The whole asset `hash` of `bundle` as a sampler buffer, always in RAM whatever its size.
pub(crate) fn load_sample_buffer(bundle: &Bundle, hash: &str) -> Result<Arc<SampleBuffer>, String> {
    let data = bundle.load(hash).map_err(|e| e.to_string())?;
    SampleBuffer::new(Arc::from(data.channels))
        .map(Arc::new)
        .map_err(|e| e.to_string())
}

/// Starts a worker that loads the assets `hashes` of `bundle` fully into RAM for samplers (a
/// streamed audio-track asset has no memory copy: sampler zones always play from RAM).
pub(crate) fn spawn_sample_load(
    tx: Sender<Msg>,
    generation: u64,
    bundle: Bundle,
    hashes: Vec<String>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-sample-load".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            for hash in hashes {
                let result = load_sample_buffer(&bundle, &hash);
                let _ = tx.send(Msg::Sampled {
                    generation,
                    hash,
                    result,
                });
            }
        })
        .map(|_| ())
}

/// Starts the worker `atomik-sample-edit`: reads asset `hash` of `bundle`, applies `edit` with
/// the pure functions of `atomik_audio_file::edit`, stores the result as a new asset named `name`
/// (hashed, with its peaks) and answers with [`Msg::Edited`]. The audio stays in RAM: samplers
/// play from RAM.
pub(crate) fn spawn_sample_edit(
    tx: Sender<Msg>,
    generation: u64,
    job: u64,
    mut bundle: Bundle,
    hash: String,
    edit: atomik_ui::SampleOp,
    name: String,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atomik-sample-edit".into())
        .spawn(move || {
            let _done = DoneGuard(tx.clone(), Some(Msg::LoadDone));
            let result = edit_asset(&mut bundle, &hash, edit, &name).map(Box::new);
            let _ = tx.send(Msg::Edited {
                generation,
                job,
                result,
            });
        })
        .map(|_| ())
}

fn edit_asset(
    bundle: &mut Bundle,
    hash: &str,
    edit: atomik_ui::SampleOp,
    name: &str,
) -> Result<Loaded, String> {
    use atomik_audio_file::{FadeShape, crop, fade_in, fade_out, normalise, reverse};
    use atomik_ui::SampleOp;
    let data = bundle.load(hash).map_err(|e| e.to_string())?;
    let edited = match edit {
        SampleOp::Crop { from, to } => crop(&data, from, to),
        SampleOp::Normalise { from, to } => normalise(&data, from, to, 0.0),
        SampleOp::Reverse { from, to } => reverse(&data, from, to),
        SampleOp::FadeIn { from, to } => fade_in(&data, from, to, FadeShape::Linear),
        SampleOp::FadeOut { from, to } => fade_out(&data, from, to, FadeShape::Linear),
    }
    .map_err(|e| e.to_string())?;
    let info = bundle
        .add_recording(&edited, name)
        .map_err(|e| e.to_string())?;
    let peaks = Arc::new(bundle.load_peaks(&info.hash).map_err(|e| e.to_string())?);
    Ok(Loaded {
        hash: info.hash.clone(),
        info: Some(info),
        asset: SongAsset::memory(Arc::from(edited.channels)),
        peaks,
        meta: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_core::PPQ;
    use atomik_model::song::MAX_TICK;
    use atomik_model::{TempoEvent, empty_song};

    fn song_at(bpm: f64) -> Song {
        empty_song(bpm)
    }

    #[test]
    fn audio_extensions_are_recognised_in_any_case() {
        for name in [
            "a.wav", "a.WAV", "a.aif", "a.aiff", "a.flac", "a.Mp3", "a.ogg", "a.m4a", "a.M4A",
        ] {
            assert!(is_audio_path(Path::new(name)), "{name}");
        }
        for name in ["a.txt", "a", "a.atomik", "wav", ".wav.bak", "a.mp4"] {
            assert!(!is_audio_path(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn a_clip_is_as_long_as_its_asset_rounded_up_to_whole_ticks() {
        let song = song_at(120.0);
        // 120 BPM at 48 kHz: one tick is 1.5625 frames, so 100 000 frames are 64 000 ticks.
        assert_eq!(ticks_for_frames(&song, 0, 100_000, 48_000), 64_000);
        assert_eq!(ticks_for_frames(&song, 0, 100_001, 48_000), 64_001);
        assert_eq!(ticks_for_frames(&song, 0, 99_999, 48_000), 64_000);
        // One beat is 24 000 frames.
        assert_eq!(ticks_for_frames(&song, 0, 24_000, 48_000), PPQ);
        assert_eq!(ticks_for_frames(&song, 0, 1, 48_000), 1);
        assert_eq!(ticks_for_frames(&song, 0, 0, 48_000), 1, "never empty");
    }

    #[test]
    fn the_length_is_the_smallest_that_covers_the_asset() {
        let song = song_at(97.0);
        for frames in [1u64, 7, 480, 12_345, 48_000, 777_777] {
            for start in [0i64, 1_000, 3 * PPQ + 17] {
                let len = ticks_for_frames(&song, start, frames, 48_000);
                let span = |l: i64| song.frame_at(start + l, 48_000) - song.frame_at(start, 48_000);
                assert!(span(len) >= frames, "{frames} at {start}: {len}");
                assert!(
                    len == 1 || span(len - 1) < frames,
                    "{frames} at {start}: {len}"
                );
            }
        }
    }

    #[test]
    fn the_length_follows_the_tempo_map_across_a_tempo_change() {
        let mut song = song_at(120.0);
        song.tempo = vec![TempoEvent::step(0, 120.0), TempoEvent::step(4 * PPQ, 60.0)];
        // From beat 3: one beat at 120 BPM (24 000 frames), then 72 000 frames at 60 BPM
        // (1.5 beats), so 2 s of audio is 2.5 beats.
        assert_eq!(
            ticks_for_frames(&song, 3 * PPQ, 96_000, 48_000),
            5 * PPQ / 2
        );
        // Entirely inside the slow part: 2 s is 2 beats.
        assert_eq!(ticks_for_frames(&song, 5 * PPQ, 96_000, 48_000), 2 * PPQ);
    }

    #[test]
    fn a_huge_asset_is_capped_at_the_largest_tick() {
        let song = song_at(999.0);
        assert_eq!(ticks_for_frames(&song, 0, u64::MAX / 2, 48_000), MAX_TICK);
    }
}
