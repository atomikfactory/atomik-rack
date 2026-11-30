//! The render helper: what an ARA plug-in's playback renderer makes of a stretch of one source.
//!
//! [`render_patch`] drives a [`PluginProcessor`] (the audio half of an instance bound to the
//! document as a playback renderer, activated for offline processing, holding exactly one region)
//! over the song frames that region plays a range of source frames at, and returns the audio in
//! source time: frame `n` of the patch is the plug-in's output for source frame `range.start + n`.
//! The plug-in is driven like a host drives it live, 64 frames at a time, with the transport
//! playing, the exact song frame, and the tempo, position in quarter notes and time signature the
//! song has there ([`TempoLookup`]); a playback renderer outputs silence otherwise.
//!
//! A patch is a piece of a bigger buffer: [`Patch::apply`] copies it into the buffer of its edit
//! and touches nothing outside its range, so an edit that changed only a part of a source needs a
//! patch of that part.
//!
//! **Thread.** This runs on a worker thread, never on the audio thread: it allocates (the patch)
//! and it calls the plug-in, which may take as long as it likes. **Determinism.** The same plug-in
//! state and the same job give the same bits: nothing here reads a clock, and the batches start at
//! song frames fixed by the job.

use crate::context::TempoLookup;
use crate::graph::BarPoint;
use atomik_core::{BATCH, Batch};
use atomik_plugin_host::{EventList, PluginIo, PluginProcessor, PluginTransport, ProcessStatus};
use std::fmt;
use std::ops::Range;

/// The most frames one patch may hold; a longer range is refused before anything is allocated.
pub const MAX_PATCH_FRAMES: u64 = 1 << 31;

/// What to render.
#[derive(Clone)]
pub struct RenderJob<'a> {
    /// The song frame at which the region plays source frame [`RenderJob::source_offset`].
    pub song_start: u64,
    /// The source frame the region plays at [`RenderJob::song_start`]: its start in the
    /// modification. Source frame `n` plays at song frame `song_start + n - source_offset`.
    pub source_offset: u64,
    /// The source frames to render.
    pub range: Range<u64>,
    /// The channels of the source: 1 or 2. A mono source whose rendered left and right are the
    /// same samples gives a one-channel patch; otherwise the patch has both.
    pub channels: usize,
    /// The sample rate of the song and of the source, in hertz.
    pub rate: u32,
    /// The song's tempo map, for the transport the plug-in sees.
    pub tempo: &'a dyn TempoLookup,
}

/// A piece of rendered audio in source time.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    /// The source frame of the first sample.
    pub start: u64,
    /// One vector of samples per channel, all of the same length.
    pub channels: Vec<Vec<f32>>,
}

impl Patch {
    /// How many frames the patch holds.
    pub fn frames(&self) -> u64 {
        self.channels.first().map_or(0, |c| c.len() as u64)
    }

    /// The source frame after the last one.
    pub fn end(&self) -> u64 {
        self.start + self.frames()
    }

    /// Copies the patch into `dest`, a buffer whose first sample is source frame `dest_start`.
    /// Only the frames of the patch are written; everything else in `dest` stays as it was.
    ///
    /// # Errors
    /// The buffer has another number of channels, or the patch does not lie inside it. Nothing is
    /// written then.
    pub fn apply(&self, dest_start: u64, dest: &mut [Vec<f32>]) -> Result<(), RenderError> {
        if dest.len() != self.channels.len() {
            return Err(RenderError::Invalid(format!(
                "a patch of {} channels into a buffer of {}",
                self.channels.len(),
                dest.len()
            )));
        }
        let inside = self.start >= dest_start
            && dest
                .iter()
                .all(|d| self.end() - dest_start <= d.len() as u64);
        if !inside {
            return Err(RenderError::Invalid(
                "the patch does not lie inside the buffer".to_string(),
            ));
        }
        let from = (self.start - dest_start) as usize;
        for (d, p) in dest.iter_mut().zip(&self.channels) {
            d[from..from + p.len()].copy_from_slice(p);
        }
        Ok(())
    }
}

/// Why a render did not give a patch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// The plug-in failed, was lost, or would not start.
    Plugin(String),
    /// The plug-in did not take a block: its output there would have been a hole, so the render
    /// stops. The song frame is the start of the block.
    NotTaken {
        /// The song frame of the block.
        frame: i64,
        /// What the plug-in answered.
        status: String,
    },
    /// The caller stopped the render through its progress function.
    Cancelled,
    /// The job is not one that can be rendered (an empty channel list, a range that ends before
    /// it starts, a zero rate, a patch that does not fit a buffer).
    Invalid(String),
    /// The range is longer than [`MAX_PATCH_FRAMES`] or the patch cannot be allocated.
    TooLarge,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::Plugin(t) => write!(f, "the ARA plug-in failed while rendering: {t}"),
            RenderError::NotTaken { frame, status } => write!(
                f,
                "the ARA plug-in did not take the block at song frame {frame} ({status})"
            ),
            RenderError::Cancelled => write!(f, "the render was cancelled"),
            RenderError::Invalid(t) => write!(f, "the render cannot be done: {t}"),
            RenderError::TooLarge => write!(f, "the render is too large"),
        }
    }
}

impl std::error::Error for RenderError {}

/// The time signature in force at a position, as a pair of bytes.
fn meter_at(bars: &[BarPoint], quarter: f64) -> (u8, u8) {
    let b = bars
        .iter()
        .rev()
        .find(|b| b.quarter <= quarter + 1e-9)
        .or_else(|| bars.first());
    b.map_or((4, 4), |b| {
        (
            u8::try_from(b.numerator).unwrap_or(u8::MAX),
            u8::try_from(b.denominator).unwrap_or(u8::MAX),
        )
    })
}

/// Renders `job` on `processor`.
///
/// The processor is the audio half of an instance bound as a playback renderer, activated for
/// offline processing, whose renderer holds the one region that plays `job.source_offset` at
/// `job.song_start`. It is started here and stopped before this returns, however it returns.
/// The first block begins one block before the range when the song allows it and its output is
/// discarded (a plug-in may need a block after a jump to settle); the blocks then follow each
/// other from there, and the last is the one that holds the range's last frame.
///
/// `progress(done, total)` is called after every block with the frames of the range done and the
/// frames of the range; it returns false to stop, which gives [`RenderError::Cancelled`].
///
/// Frames of the range that fall before the first song frame are silence: the plug-in renders
/// nothing there.
///
/// # Errors
/// [`RenderError`]: a job that cannot be rendered, a plug-in that fails or does not take a block,
/// a caller that cancels.
pub fn render_patch(
    processor: &mut dyn PluginProcessor,
    job: &RenderJob<'_>,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<Patch, RenderError> {
    if job.range.end < job.range.start {
        return Err(RenderError::Invalid(
            "the range ends before it starts".into(),
        ));
    }
    if !(1..=2).contains(&job.channels) {
        return Err(RenderError::Invalid(format!(
            "{} channels (a source has one or two)",
            job.channels
        )));
    }
    if job.rate == 0 {
        return Err(RenderError::Invalid("the rate is zero".into()));
    }
    let count = job.range.end - job.range.start;
    if count > MAX_PATCH_FRAMES {
        return Err(RenderError::TooLarge);
    }
    let len = count as usize;
    let mut left = Vec::new();
    let mut right = Vec::new();
    for v in [&mut left, &mut right] {
        v.try_reserve_exact(len)
            .map_err(|_| RenderError::TooLarge)?;
        v.resize(len, 0.0f32);
    }
    // The song frames of the first and the one-past-the-last frame of the range.
    let song_of = |source: u64| {
        i128::from(job.song_start) + i128::from(source) - i128::from(job.source_offset)
    };
    let (first, end) = (song_of(job.range.start), song_of(job.range.end));
    let convert = |v: i128| {
        i64::try_from(v).map_err(|_| RenderError::Invalid("a song frame out of range".into()))
    };
    let (first, end) = (convert(first)?, convert(end)?);
    if len > 0 && end > 0 {
        if !processor.start_processing() {
            return Err(RenderError::Plugin(
                "the plug-in would not start processing".to_string(),
            ));
        }
        let run = run_blocks(
            processor,
            job,
            (first, end),
            (&mut left, &mut right),
            progress,
        );
        processor.stop_processing();
        run?;
    }
    let channels = if job.channels == 1
        && left
            .iter()
            .zip(&right)
            .all(|(l, r)| l.to_bits() == r.to_bits())
    {
        vec![left]
    } else {
        vec![left, right]
    };
    Ok(Patch {
        start: job.range.start,
        channels,
    })
}

/// The blocks of one render: from one block before `first` (or the song's start) to the block
/// holding the last frame before `end`, the range's output copied into the patch.
fn run_blocks(
    processor: &mut dyn PluginProcessor,
    job: &RenderJob<'_>,
    (first, end): (i64, i64),
    (left, right): (&mut [f32], &mut [f32]),
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<(), RenderError> {
    let block = BATCH as i64;
    let total = left.len() as u64;
    let rate = f64::from(job.rate);
    let bars = job.tempo.bars();
    let silent_in: [Batch; 2] = [[0.0; BATCH]; 2];
    let mut out: [Batch; 2] = [[0.0; BATCH]; 2];
    let mut events_out = EventList::with_capacity(16);
    let mut frame = (first - block).max(0);
    let mut steady = 0u64;
    while frame < end {
        out.iter_mut().for_each(|c| c.fill(0.0));
        events_out.clear();
        let quarter = job.tempo.quarter_at(frame as f64);
        let bpm = job.tempo.bpm_at(frame as f64);
        let transport = PluginTransport {
            playing: true,
            tempo_bpm: if bpm.is_finite() && bpm > 0.0 {
                bpm
            } else {
                120.0
            },
            song_pos_beats: quarter,
            song_pos_seconds: frame as f64 / rate,
            song_pos_frames: frame,
            steady_frames: steady,
            time_signature: meter_at(&bars, quarter),
            sample_rate: rate,
            ..PluginTransport::default()
        };
        let mut io = PluginIo {
            frames: BATCH,
            main_in: &silent_in,
            main_in_silent: true,
            sidechain: &[],
            sidechain_silent: true,
            main_out: &mut out,
            aux_out: &mut [],
            events_in: &[],
            events_out: &mut events_out,
            transport,
            dropped: 0,
        };
        match processor.process(&mut io) {
            ProcessStatus::Continue
            | ProcessStatus::ContinueIfNotQuiet
            | ProcessStatus::Tail
            | ProcessStatus::Sleep => {}
            ProcessStatus::Error | ProcessStatus::Lost | ProcessStatus::StartFailed => {
                return Err(RenderError::Plugin(format!(
                    "the block at song frame {frame} was answered with an error"
                )));
            }
            status @ (ProcessStatus::Refused | ProcessStatus::Late) => {
                return Err(RenderError::NotTaken {
                    frame,
                    status: format!("{status:?}"),
                });
            }
        }
        // The part of this block inside the range goes into the patch.
        let (lo, hi) = (first.max(frame), end.min(frame + block));
        if lo < hi {
            let (from, to) = ((lo - frame) as usize, (hi - frame) as usize);
            let at = (lo - first) as usize;
            left[at..at + (to - from)].copy_from_slice(&out[0][from..to]);
            right[at..at + (to - from)].copy_from_slice(&out[1][from..to]);
        }
        steady += BATCH as u64;
        frame += block;
        let done = ((frame - first).max(0) as u64).min(total);
        if !progress(done, total) {
            return Err(RenderError::Cancelled);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_plugin_host::SleepRule;

    /// A tempo map at one tempo (4 quarter notes a second), with two time signatures.
    struct Steady;

    impl TempoLookup for Steady {
        fn quarter_at(&self, frame: f64) -> f64 {
            frame / 12_000.0
        }
        fn frame_at(&self, quarter: f64) -> f64 {
            quarter * 12_000.0
        }
        fn bpm_at(&self, _frame: f64) -> f64 {
            240.0
        }
        fn knots(&self) -> Vec<f64> {
            Vec::new()
        }
        fn bars(&self) -> Vec<BarPoint> {
            vec![
                BarPoint {
                    quarter: 0.0,
                    numerator: 4,
                    denominator: 4,
                },
                BarPoint {
                    quarter: 8.0,
                    numerator: 3,
                    denominator: 4,
                },
            ]
        }
    }

    /// A processor whose output is its own song position: left is the song frame, right is its
    /// negative. It keeps what it was called with.
    #[derive(Default)]
    struct Echo {
        started: u32,
        stopped: u32,
        seen: Vec<PluginTransport>,
        /// Answer this status at the call with this index.
        answer: Option<(usize, ProcessStatus)>,
        refuse_start: bool,
        same_channels: bool,
    }

    impl PluginProcessor for Echo {
        fn start_processing(&mut self) -> bool {
            self.started += 1;
            !self.refuse_start
        }
        fn stop_processing(&mut self) {
            self.stopped += 1;
        }
        fn reset(&mut self) {}
        fn process(&mut self, io: &mut PluginIo<'_>) -> ProcessStatus {
            assert_eq!(io.frames, BATCH);
            assert!(io.main_in_silent && io.main_in.len() == 2 && io.main_out.len() == 2);
            assert!(io.events_in.is_empty() && io.sidechain_silent);
            assert!(
                io.main_out.iter().all(|c| c.iter().all(|s| *s == 0.0)),
                "the output arrives zeroed"
            );
            let call = self.seen.len();
            self.seen.push(io.transport);
            if let Some((at, status)) = self.answer
                && at == call
            {
                return status;
            }
            let base = io.transport.song_pos_frames;
            for i in 0..BATCH {
                let v = (base + i as i64) as f32;
                io.main_out[0][i] = v;
                io.main_out[1][i] = if self.same_channels { v } else { -v };
            }
            ProcessStatus::Continue
        }
        fn sleep_rule(&self) -> SleepRule {
            SleepRule::ZeroTail
        }
    }

    fn job(
        song_start: u64,
        source_offset: u64,
        range: Range<u64>,
        channels: usize,
    ) -> RenderJob<'static> {
        RenderJob {
            song_start,
            source_offset,
            range,
            channels,
            rate: 48_000,
            tempo: &Steady,
        }
    }

    fn render(p: &mut Echo, j: &RenderJob<'_>) -> Result<Patch, RenderError> {
        render_patch(p, j, &mut |_, _| true)
    }

    #[test]
    fn source_frames_map_to_song_frames_and_the_blocks_run_from_one_block_before_the_range() {
        let mut p = Echo::default();
        // The region plays source frame 300 at song frame 1000; the range starts 10 frames in.
        let patch = render(&mut p, &job(1000, 300, 310..500, 2)).unwrap();
        assert_eq!((patch.start, patch.frames()), (310, 190));
        for k in 0..190 {
            assert_eq!(patch.channels[0][k], (1010 + k) as f32, "left {k}");
            assert_eq!(patch.channels[1][k], -((1010 + k) as f32), "right {k}");
        }
        // One block before the range (song frame 946), then block after block to the one that
        // holds frame 1199.
        let frames: Vec<i64> = p.seen.iter().map(|t| t.song_pos_frames).collect();
        assert_eq!(frames, [946, 1010, 1074, 1138]);
        assert_eq!((p.started, p.stopped), (1, 1));
        for (n, t) in p.seen.iter().enumerate() {
            assert!(t.playing);
            assert_eq!(t.steady_frames, n as u64 * 64);
            assert_eq!(t.sample_rate.to_bits(), 48_000f64.to_bits());
            assert_eq!(
                t.song_pos_seconds.to_bits(),
                (t.song_pos_frames as f64 / 48_000.0).to_bits()
            );
        }
    }

    #[test]
    fn a_render_from_the_first_song_frame_has_no_block_before_it() {
        let mut p = Echo::default();
        let patch = render(&mut p, &job(0, 0, 0..130, 2)).unwrap();
        assert_eq!(p.seen[0].song_pos_frames, 0);
        assert_eq!(p.seen.len(), 3);
        assert_eq!(patch.channels[0][129], 129.0);
        // An odd start, in the middle of a block of the grid the render makes.
        let mut p = Echo::default();
        let patch = render(&mut p, &job(1, 0, 0..70, 2)).unwrap();
        assert_eq!(p.seen[0].song_pos_frames, 0);
        assert_eq!(patch.channels[0][0], 1.0);
        assert_eq!(patch.channels[0][69], 70.0);
    }

    #[test]
    fn the_transport_carries_the_tempo_the_position_and_the_meter_of_the_song() {
        let mut p = Echo::default();
        // Quarter 8 is song frame 96 000: the signature changes there.
        render(&mut p, &job(95_936, 0, 0..256, 2)).unwrap();
        let t0 = p.seen[0];
        assert_eq!(t0.tempo_bpm.to_bits(), 240.0f64.to_bits());
        assert_eq!(
            t0.song_pos_beats.to_bits(),
            (95_872.0f64 / 12_000.0).to_bits()
        );
        assert_eq!(t0.time_signature, (4, 4));
        assert_eq!(p.seen.last().unwrap().time_signature, (3, 4));
    }

    #[test]
    fn a_mono_source_keeps_one_channel_only_when_both_are_the_same() {
        let mut p = Echo {
            same_channels: true,
            ..Echo::default()
        };
        let patch = render(&mut p, &job(0, 0, 0..64, 1)).unwrap();
        assert_eq!(patch.channels.len(), 1);
        let mut p = Echo::default();
        let patch = render(&mut p, &job(0, 0, 0..64, 1)).unwrap();
        assert_eq!(patch.channels.len(), 2, "different channels are both kept");
        let mut p = Echo {
            same_channels: true,
            ..Echo::default()
        };
        assert_eq!(
            render(&mut p, &job(0, 0, 0..64, 2)).unwrap().channels.len(),
            2
        );
    }

    #[test]
    fn frames_before_the_start_of_the_song_and_an_empty_range_cost_no_block() {
        let mut p = Echo::default();
        // The range begins 20 frames before the region's start, which is the song's first frame.
        let patch = render(&mut p, &job(0, 20, 0..40, 2)).unwrap();
        assert_eq!(patch.channels[0][..20], [0.0; 20]);
        assert_eq!(patch.channels[0][20], 0.0);
        assert_eq!(patch.channels[0][21], 1.0);
        assert_eq!(patch.channels[0][39], 19.0);
        let mut p = Echo::default();
        let patch = render(&mut p, &job(100, 0, 50..50, 2)).unwrap();
        assert_eq!(patch.frames(), 0);
        assert_eq!((p.started, p.stopped, p.seen.len()), (0, 0, 0));
        // Entirely before the song: silence, and the plug-in is not called.
        let patch = render(&mut p, &job(0, 1_000, 0..64, 2)).unwrap();
        assert!(patch.channels.iter().flatten().all(|s| *s == 0.0));
        assert_eq!(p.seen.len(), 0);
    }

    #[test]
    fn a_block_the_plugin_does_not_take_stops_the_render_and_the_plugin_is_stopped() {
        for (status, taken) in [
            (ProcessStatus::Refused, false),
            (ProcessStatus::Late, false),
            (ProcessStatus::Error, true),
            (ProcessStatus::Lost, true),
        ] {
            let mut p = Echo {
                answer: Some((2, status)),
                ..Echo::default()
            };
            let e = render(&mut p, &job(0, 0, 0..1_000, 2)).unwrap_err();
            match e {
                RenderError::NotTaken { frame, .. } => {
                    assert!(!taken);
                    assert_eq!(frame, 128);
                }
                RenderError::Plugin(_) => assert!(taken),
                other => panic!("{other}"),
            }
            assert_eq!((p.started, p.stopped), (1, 1), "stopped on the way out");
            assert_eq!(p.seen.len(), 3, "no block after the refused one");
        }
        let mut p = Echo {
            refuse_start: true,
            ..Echo::default()
        };
        assert!(matches!(
            render(&mut p, &job(0, 0, 0..64, 2)),
            Err(RenderError::Plugin(_))
        ));
        assert_eq!(p.seen.len(), 0);
    }

    #[test]
    fn progress_counts_the_range_and_false_cancels() {
        let mut p = Echo::default();
        let mut seen = Vec::new();
        render_patch(&mut p, &job(500, 500, 500..700, 2), &mut |done, total| {
            seen.push((done, total));
            true
        })
        .unwrap();
        assert_eq!(seen.last(), Some(&(200, 200)));
        assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0 && w[0].1 == 200));
        let mut p = Echo::default();
        let e =
            render_patch(&mut p, &job(0, 0, 0..1_000, 2), &mut |done, _| done < 100).unwrap_err();
        assert_eq!(e, RenderError::Cancelled);
        assert_eq!((p.started, p.stopped), (1, 1));
    }

    #[test]
    fn jobs_that_cannot_be_rendered_are_refused_before_the_plugin_is_called() {
        let mut p = Echo::default();
        #[allow(clippy::reversed_empty_ranges)]
        let backwards = job(0, 0, 10..5, 2);
        for j in [
            backwards,
            job(0, 0, 0..10, 0),
            job(0, 0, 0..10, 3),
            RenderJob {
                rate: 0,
                ..job(0, 0, 0..10, 2)
            },
        ] {
            assert!(matches!(render(&mut p, &j), Err(RenderError::Invalid(_))));
        }
        assert!(matches!(
            render(&mut p, &job(0, 0, 0..MAX_PATCH_FRAMES + 1, 2)),
            Err(RenderError::TooLarge)
        ));
        assert_eq!(p.started, 0);
    }

    #[test]
    fn a_patch_is_copied_into_its_buffer_and_touches_nothing_outside_its_range() {
        let patch = Patch {
            start: 120,
            channels: vec![vec![1.0; 10], vec![2.0; 10]],
        };
        let mut buffer = vec![vec![9.0f32; 100], vec![9.0f32; 100]];
        patch.apply(100, &mut buffer).unwrap();
        for (c, value) in [(0, 1.0f32), (1, 2.0f32)] {
            for (i, s) in buffer[c].iter().enumerate() {
                let want = if (20..30).contains(&i) { value } else { 9.0 };
                assert_eq!(s.to_bits(), want.to_bits(), "channel {c} frame {i}");
            }
        }
        // A patch that does not lie inside, or has another channel count, writes nothing.
        let mut other = vec![vec![9.0f32; 100], vec![9.0f32; 100]];
        assert!(patch.apply(125, &mut other).is_err());
        assert!(patch.apply(0, &mut other).is_err());
        assert!(patch.apply(100, &mut other[..1]).is_err());
        assert!(
            other
                .iter()
                .flatten()
                .all(|s| s.to_bits() == 9.0f32.to_bits())
        );
    }
}
