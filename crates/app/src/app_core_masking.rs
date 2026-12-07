//! The masking map in the app core: **Mixer > Masking Map** analyses the channels of the song for
//! tracks that cover each other, and one click turns a finding into a dynamic cut.
//!
//! # Analysis
//!
//! [`AppCore::start_masking`] renders every channel of the console as a stem on a worker thread
//! ([`crate::masking_worker`], through [`atomik_render::masking`]) over the whole song, or over the
//! time selection when there is one, and ranks the pairs of channels by how much the louder one
//! covers the other in a band at the same time ([`atomik_dsp::masking`] has the rules and the
//! score). The result, [`AppCore::masking`], never changes the song. [`AppCore::masking_progress`]
//! and [`AppCore::cancel_masking`] watch and stop it; opening or creating a project drops it.
//! [`AppCore::locate_masking`] puts the playhead where a time range of a pair starts.
//!
//! # De-masking
//!
//! [`AppCore::demask`] takes a pair of the result and a band and makes the covered track yield to
//! the covering one in that band, in **one undo step**:
//!
//! * a Dynamic EQ on the covered channel's insert chain is used when one has a free bell band and
//!   no key, or a key already cabled from the covering channel; otherwise a new one is added at
//!   the end of the chain;
//! * the key of the device is cabled from the covering channel's insert send (the signal before its
//!   fader, as a compressor's key is: see the sidechain helper of the rack) when it is not yet;
//! * a free bell band (2 to 4) is switched on at the centre of the band, listening to the key, with
//!   a cut of half the lead the covering track has there, at least 2 dB and at most 6 dB, that
//!   starts 6 dB under the covering track's average level in the band.
//!
//! The status line says what was done. A pair whose tracks are gone, a chain that is full or has
//! no free band, or a cable the model refuses is reported and leaves the song as it was.

use super::*;
use crate::fix_batch::{MaskSide, demask_fix_batch};
use crate::freeze_worker::PluginEnv;
use crate::masking_worker::{self, MaskAnalysis, Work};
use atomik_dsp::masking::{BandMap, PairScore, band_label};
use atomik_render::export::{ExportSpan, span_frames};
use atomik_ui::{MaskingData, MaskingPair};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// The analysis that runs.
struct Running {
    job: u64,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
}

/// The masking state of an open project.
#[derive(Default)]
pub(super) struct MaskingState {
    running: Option<Running>,
    next_job: u64,
    result: Option<MaskAnalysis>,
}

impl MaskingState {
    /// Stops the running analysis and forgets the result (the project changed).
    pub(super) fn reset(&mut self) {
        if let Some(r) = self.running.take() {
            r.cancel.store(true, Ordering::Relaxed);
        }
        self.result = None;
    }
}

pub use crate::fix_batch::DemaskReport;

impl<S: EngineSink> AppCore<S> {
    /// The range the analysis covers: the time selection when there is one, else the song.
    fn masking_span(&self) -> ExportSpan {
        match self.export_selection() {
            Some((start, end)) => ExportSpan::Range(start, end),
            None => ExportSpan::Song,
        }
    }

    /// Starts the analysis of the channels (see the module docs). One runs at a time.
    ///
    /// # Errors
    /// An analysis already runs, the song is empty or has fewer than two channels (the reason is
    /// also in the status line); nothing starts.
    pub fn start_masking(&mut self) -> Result<(), String> {
        let refusal = if self.audio.masking.running.is_some() {
            Some("The masking analysis is already running".to_owned())
        } else if self.doc().console.channels.len() < 2 {
            Some("The masking map compares channels: the song needs at least two".to_owned())
        } else {
            span_frames(self.doc(), self.masking_span())
                .err()
                .map(|e| e.to_string())
        };
        if let Some(why) = refusal {
            self.reject(why.clone());
            return Err(why);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let job = self.audio.masking.next_job;
        self.audio.masking.next_job += 1;
        let work = Work {
            doc: self.doc().clone(),
            span: self.masking_span(),
            bundle_root: self.bundle_root().map(Path::to_path_buf),
            plugins: PluginEnv {
                cache: self.plugins.cache.clone(),
                settings: self.plugins.settings.clone(),
                isolation: self.plugins.freeze_isolation.clone(),
            },
        };
        let started = masking_worker::spawn(
            self.audio.tx.clone(),
            (self.audio.generation, job),
            work,
            (Arc::clone(&cancel), Arc::clone(&progress)),
        );
        match started {
            Ok(()) => {
                self.audio.pending += 1;
                self.audio.masking.running = Some(Running {
                    job,
                    cancel,
                    progress,
                });
                Ok(())
            }
            Err(e) => {
                let why = format!("cannot start the analysis: {e}");
                self.reject(why.clone());
                Err(why)
            }
        }
    }

    /// Whether an analysis runs.
    pub fn masking_running(&self) -> bool {
        self.audio.masking.running.is_some()
    }

    /// How far the running analysis is, `0.0..=1.0`.
    pub fn masking_progress(&self) -> Option<f32> {
        let r = self.audio.masking.running.as_ref()?;
        Some(f32::from_bits(r.progress.load(Ordering::Relaxed)).clamp(0.0, 1.0))
    }

    /// Stops the running analysis.
    pub fn cancel_masking(&mut self) {
        if let Some(r) = &self.audio.masking.running {
            r.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The result of the last analysis of this project.
    pub fn masking(&self) -> Option<&MaskAnalysis> {
        self.audio.masking.result.as_ref()
    }

    /// An analysis finished (or failed, or was stopped).
    pub(super) fn apply_masked(&mut self, job: u64, result: Result<Option<MaskAnalysis>, String>) {
        if self
            .audio
            .masking
            .running
            .take_if(|r| r.job == job)
            .is_none()
        {
            return;
        }
        match result {
            Err(e) => self.reject(format!("Masking analysis failed: {e}")),
            Ok(None) => self.reject("Masking analysis cancelled".to_owned()),
            Ok(Some(found)) => {
                let message = match found.pairs.first() {
                    None => format!("No masking found between {} channels", found.tracks.len()),
                    Some(worst) => format!(
                        "Masking map: {} pair{} found; worst is {} over {} at {} ({:.0}%)",
                        found.pairs.len(),
                        if found.pairs.len() == 1 { "" } else { "s" },
                        found.tracks[worst.masker].name,
                        found.tracks[worst.masked].name,
                        band_label(worst.worst),
                        worst.score,
                    ),
                };
                self.audio.masking.result = Some(found);
                self.reject(message);
            }
        }
    }

    /// The result as the masking panel draws it: names, clash zones and the time ranges in seconds
    /// of the song.
    pub fn masking_data(&self) -> Option<MaskingData> {
        let found = self.audio.masking.result.as_ref()?;
        let rate = f64::from(found.rate.max(1));
        let origin = found.from_frame as f64 / rate;
        let at = |block: usize| origin + BandMap::block_start(block) as f64 / rate;
        let pairs = found
            .pairs
            .iter()
            .map(|p| MaskingPair {
                masker: found.tracks[p.masker].name.clone(),
                masked: found.tracks[p.masked].name.clone(),
                worst: p.worst,
                score: p.score,
                zone: p.zone(),
                masker_db: p.masker_db,
                masked_db: p.masked_db,
                ranges: p.ranges.iter().map(|&(a, b)| (at(a), at(b))).collect(),
            })
            .collect();
        Some(MaskingData {
            tracks: found.tracks.len(),
            pairs,
        })
    }

    /// Puts the playhead at the start of `range` (a half-open run of blocks of pair `pair`).
    pub fn locate_masking(&mut self, pair: usize, range: usize) {
        let Some(found) = self.audio.masking.result.as_ref() else {
            return;
        };
        let Some((from, _)) = found
            .pairs
            .get(pair)
            .and_then(|p| p.ranges.get(range))
            .copied()
        else {
            return;
        };
        let frame = found.from_frame + BandMap::block_start(from);
        let clock = self.doc().song.frame_clock(self.doc().sample_rate);
        let tick = clock.tick_at(frame).max(0);
        self.transport_action(TransportAction::Locate(tick));
    }

    /// Installs a result as if an analysis had found it (tests).
    #[cfg(test)]
    pub(super) fn set_masking_for_test(&mut self, found: MaskAnalysis) {
        self.audio.masking.result = Some(found);
    }

    // ------------------------------------------------------------------ de-masking

    /// Makes the covered track of pair `pair` of the analysis yield to the covering one in
    /// `band`, in one undo step (see the module docs). The commands are built by
    /// [`crate::fix_batch::demask_fix_batch`], the same ones the assistant's `apply_fix` makes.
    ///
    /// # Errors
    /// There is no such pair or band, a track of the pair is no longer a channel, the insert chain is
    /// full or the model refuses a step; the song is left as it was.
    pub fn demask(&mut self, pair: usize, band: usize) -> Result<DemaskReport, String> {
        let result = self.demask_inner(pair, band);
        if let Err(why) = &result {
            self.reject(why.clone());
        }
        result
    }

    fn demask_inner(&mut self, pair: usize, band: usize) -> Result<DemaskReport, String> {
        let found = self
            .audio
            .masking
            .result
            .as_ref()
            .ok_or("Run the masking analysis first")?;
        let p: PairScore = found
            .pairs
            .get(pair)
            .ok_or("There is no such pair")?
            .clone();
        let side = |t: &crate::masking_worker::MaskTrack| MaskSide {
            channel: t.channel.clone(),
            name: t.name.clone(),
        };
        let covered = side(&found.tracks[p.masked]);
        let covering = side(&found.tracks[p.masker]);
        let (built, report) =
            demask_fix_batch(self.doc(), &self.registry, (&covered, &covering), &p, band)?;
        self.apply_fix_commands(built.commands)
            .map_err(|e| format!("Cannot key {} from {}: {e}", covered.name, covering.name))?;
        self.reject(built.message);
        Ok(report)
    }
}
