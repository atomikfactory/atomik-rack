//! The assistant's analyses: what each tool asks of the workers, what comes back, and the runs
//! that are in flight.
//!
//! An analysis tool turns its arguments into a [`Spec`] (aliases already resolved, the range in
//! ticks and bars) on the interface thread, the app core starts a worker on a copy of the song
//! (`assist_analysis_worker.rs`: the same code the Check Mix, Masking Map, kick and bass check,
//! energy map, resonance finder, chord detection and the offline bounce run) and the answer
//! comes back as an [`Output`] that the tool turns into the compact numeric lines. Nothing here
//! changes the song and nothing runs on the interface thread but the formatting.

use crate::kick_bass::{Analysis as KickBassAnalysis, Setup};
use crate::masking_worker::MaskAnalysis;
use crate::mixcheck_worker::CheckAnalysis;
use atomik_dsp::resonance::Resonance;
use atomik_model::energy_map::EnergyMap;
use atomik_model::harmony::ChordEvent;
use atomik_model::{ClipId, DeviceKey, KeyGuess, RackDoc};
use atomik_render::strip_stats::StripReport;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use super::measure::{MeasureQuery, Subject};
use super::meters::{BounceReading, MeterReading};
use atomik_render::measure::Measurement;

/// The most bars one analysis covers: a longer range is cut and the result says so.
pub const MAX_BARS: u32 = 64;
/// The bars `meters` reads up to the bar `at_bar` names (so the short-term window is filled).
pub const AT_BAR_BARS: u32 = 4;
/// The most audio the resonance finder listens to, seconds.
pub const MAX_LISTEN_S: f64 = 30.0;

/// The most rows of a list in a result (pairs, resonances, chords).
pub const MAX_ROWS: usize = 24;

/// A range of bars, as the analyses read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// The first bar, 1-based.
    pub from_bar: u32,
    /// The last bar, included.
    pub to_bar: u32,
    /// The first tick.
    pub start: i64,
    /// The tick after the last bar.
    pub end: i64,
    /// What was changed about the range asked for (cut to the cap, cut to the song's end).
    pub note: Option<String>,
}

impl Span {
    /// `bars 9-16` (or `bar 9`), then the note when the range was changed.
    pub fn label(&self) -> String {
        let bars = if self.from_bar == self.to_bar {
            format!("bar {}", self.from_bar)
        } else {
            format!("bars {}-{}", self.from_bar, self.to_bar)
        };
        match &self.note {
            Some(n) => format!("{bars} ({n})"),
            None => bars,
        }
    }
}

/// The last bar that holds music: the bar of the song's end marker.
fn last_bar(doc: &RackDoc) -> Option<u32> {
    let end = doc.song.end_tick();
    if end <= 0 {
        return None;
    }
    let table = doc.song.meter_table();
    Some(table.map().bar_at(end - 1).max(1))
}

/// The range of bars `from..=to` of `doc`, or the song from bar 1 when none is given, cut to the
/// song's end and to [`MAX_BARS`].
///
/// # Errors
/// The song is empty, or the range lies after its end or is backwards.
pub fn resolve_span(doc: &RackDoc, range: Option<(u32, u32)>) -> Result<Span, String> {
    let last = last_bar(doc).ok_or(
        "the song is empty (it has no clips and no End marker): there is nothing to analyse",
    )?;
    let (from, mut to) = range.unwrap_or((1, last));
    if from == 0 || to < from {
        return Err(format!(
            "the range is from_bar {from} to_bar {to}: bars count from 1 and to_bar is included"
        ));
    }
    if from > last {
        return Err(format!(
            "bar {from} is after the end of the song (it ends in bar {last})"
        ));
    }
    let mut notes: Vec<String> = Vec::new();
    if to > last {
        to = last;
        notes.push(format!("the song ends in bar {last}"));
    }
    if to - from + 1 > MAX_BARS {
        to = from + MAX_BARS - 1;
        notes.push(format!(
            "cut: an analysis covers at most {MAX_BARS} bars, ask for the next bars separately"
        ));
    }
    let table = doc.song.meter_table();
    let map = table.map();
    Ok(Span {
        from_bar: from,
        to_bar: to,
        start: map.bar_start(from),
        end: map.bar_start(to + 1),
        note: (!notes.is_empty()).then(|| notes.join("; ")),
    })
}

/// The range of `AT_BAR_BARS` bars that ends with bar `bar` (what `meters` reads "at" a bar).
///
/// # Errors
/// As [`resolve_span`].
pub fn span_ending_at(doc: &RackDoc, bar: u32) -> Result<Span, String> {
    let from = bar.saturating_sub(AT_BAR_BARS - 1).max(1);
    resolve_span(doc, Some((from, bar.max(1))))
}

/// The bar (1-based) that holds `tick`.
pub fn bar_of(doc: &RackDoc, tick: i64) -> u32 {
    doc.song.meter_table().map().bar_at(tick)
}

/// What an analysis is asked to do (aliases and ranges resolved).
#[derive(Debug, Clone, PartialEq)]
pub enum Spec {
    /// The mix check over a range.
    CheckMix(Span),
    /// The masking map over a range.
    Masking(Span),
    /// The meters of the master (or of what feeds `device`) over a range.
    Meters {
        /// The range.
        span: Span,
        /// Read what feeds this device instead of the master.
        device: Option<DeviceKey>,
    },
    /// The kick and bass check of two tracks.
    KickBass(Setup),
    /// The energy map of the song's sections.
    Energy,
    /// The resonance finder on the audio that feeds a device (or a channel strip).
    Resonances {
        /// The device.
        device: DeviceKey,
        /// The range.
        span: Span,
    },
    /// Key and chords from audio clips.
    Chords {
        /// One audio clip, or every audio clip that plays in the range.
        clip: Option<ClipId>,
        /// The range (the whole song up to the cap when none).
        span: Span,
    },
    /// The numbers of a bounce of a range, with no file.
    Bounce(Span),
    /// The per-strip stats and the masking matrix over a range.
    StripStats {
        /// The range.
        span: Span,
        /// The channel strips of the tracks to report (all of them when empty).
        tracks: Vec<DeviceKey>,
        /// The most pairs of the matrix to list.
        top: usize,
    },
    /// The song before and after a proposal (`measure_proposal`): the app core compiles the
    /// proposal on a copy and renders both on a worker.
    Measure(MeasureQuery),
}

/// The per-strip stats of a range.
#[derive(Debug, Clone, PartialEq)]
pub struct StripAnalysis {
    /// The first frame of the range, as a song frame.
    pub from_frame: u64,
    /// The sample rate of the project.
    pub rate: u32,
    /// The strips, the master and the masking matrix.
    pub report: StripReport,
}

/// The chords read from audio.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordsReading {
    /// The chords with the confidence of each, in time order (song ticks).
    pub chords: Vec<(ChordEvent, f32)>,
    /// The key the audio points to.
    pub key: Option<KeyGuess>,
    /// How many audio clips were read.
    pub clips: usize,
}

/// The resonances found in a stretch of audio.
#[derive(Debug, Clone, PartialEq)]
pub struct ResonanceReading {
    /// The resonances, strongest first.
    pub found: Vec<Resonance>,
    /// How much audio was listened to, seconds (the stretch is cut to [`MAX_LISTEN_S`]).
    pub seconds: f64,
}

/// What an analysis found.
#[derive(Debug)]
pub enum Output {
    /// The mix check.
    Check(CheckAnalysis),
    /// The masking map.
    Masking(MaskAnalysis),
    /// The meters.
    Meters(MeterReading),
    /// The kick and bass check.
    KickBass(KickBassAnalysis),
    /// The energy map.
    Energy(EnergyMap),
    /// The resonances, strongest first.
    Resonances(ResonanceReading),
    /// Chords and key from audio.
    Chords(ChordsReading),
    /// The numbers of a bounce.
    Bounce(BounceReading),
    /// The per-strip stats and the masking matrix.
    Strips(StripAnalysis),
    /// The song before and after a proposal.
    Measured(Box<Measured>),
}

/// The two readings of `measure_proposal`, with what they are about.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// What was measured: the proposal, its items, the range and the strips.
    pub subject: Subject,
    /// The song as it is.
    pub before: Measurement,
    /// The song with the items applied.
    pub after: Measurement,
}

/// The answer of a worker.
pub type Answer = Result<Output, String>;

/// One run in flight.
#[derive(Debug)]
struct Run {
    answers: Receiver<Answer>,
    cancel: Arc<AtomicBool>,
    /// A `measure_proposal` render (at most [`MAX_MEASURING`] at once).
    measure: bool,
}

/// The `measure_proposal` renders that may run at once (each renders two copies of the song).
pub const MAX_MEASURING: usize = 2;

/// The analyses a conversation has started and not yet had answered.
#[derive(Debug, Default)]
pub struct AnalysisRuns {
    next: u64,
    runs: BTreeMap<u64, Run>,
}

impl AnalysisRuns {
    /// Keeps a run and returns its id.
    pub(crate) fn add(&mut self, answers: Receiver<Answer>, cancel: Arc<AtomicBool>) -> u64 {
        self.keep(answers, cancel, false)
    }

    /// Keeps a `measure_proposal` run and returns its id.
    pub(crate) fn add_measure(
        &mut self,
        answers: Receiver<Answer>,
        cancel: Arc<AtomicBool>,
    ) -> u64 {
        self.keep(answers, cancel, true)
    }

    fn keep(&mut self, answers: Receiver<Answer>, cancel: Arc<AtomicBool>, measure: bool) -> u64 {
        self.next += 1;
        self.runs.insert(
            self.next,
            Run {
                answers,
                cancel,
                measure,
            },
        );
        self.next
    }

    /// The answer of run `id` if it is there; `None` while it runs.
    pub(crate) fn poll(&mut self, id: u64) -> Option<Answer> {
        let run = self.runs.get(&id)?;
        let answer = match run.answers.try_recv() {
            Ok(a) => a,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("the analysis stopped unexpectedly".to_owned()),
        };
        self.runs.remove(&id);
        Some(answer)
    }

    /// Waits for the answer of run `id` (only where nothing else needs the thread: tests and
    /// the QA tools; the app polls).
    pub(crate) fn wait(&mut self, id: u64) -> Answer {
        let Some(run) = self.runs.remove(&id) else {
            return Err("there is no such analysis".to_owned());
        };
        run.answers
            .recv()
            .unwrap_or_else(|_| Err("the analysis stopped unexpectedly".to_owned()))
    }

    /// Tells every run to stop and forgets them (the request ended).
    pub(crate) fn cancel_all(&mut self) {
        for run in self.runs.values() {
            run.cancel.store(true, Ordering::Relaxed);
        }
        self.runs.clear();
    }

    /// How many runs are in flight.
    pub fn in_flight(&self) -> usize {
        self.runs.len()
    }

    /// How many `measure_proposal` runs are in flight.
    pub fn measuring(&self) -> usize {
        self.runs.values().filter(|r| r.measure).count()
    }
}
