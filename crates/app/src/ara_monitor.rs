//! The ARA editor's monitor thread: it runs the editor instance while its window is open.
//!
//! The editor instance is not in the rack and not in the engine, but a plugin's editor expects
//! an audio thread: its playhead follows the song, and the sound it makes by itself (a note being
//! dragged, a scrub, the tick of an edit) comes out of its audio output. This thread calls the
//! instance's processor 64 frames at a time at the pace of the sound card (by the wall clock; the
//! engine's own pace is not reachable from here) with silence as input and the transport the
//! engine last published, and sends what comes out to the **preview voice**.
//!
//! * **Transport.** The app publishes the transport each frame ([`Monitor::publish`]); between
//!   two publications the thread moves the song position on by 64 frames a block while the song
//!   plays, so the plugin's playhead is smooth.
//! * **The voice is shared** with the file browser and the audio editor's speaker, and the
//!   newest user wins. The thread does not hold the voice while it is quiet: when it makes
//!   sound (and the song is stopped: a song that plays is heard through the clips' renders, and
//!   the plugin's preview of the same audio would double it), it keeps its sound in a
//!   small buffer, the app starts a preview stream and hands the feed over ([`Monitor::attach`]),
//!   and the buffer goes first. After two seconds of silence the thread ends the stream and the
//!   voice is free. A stream that the engine let go of (another preview started) is dropped and
//!   the thread asks for the voice again when it makes sound.
//! * **Never in a bounce.** The thread exists only while the editor's window is open, in the
//!   live app. A bounce, an export and `atomik-render` never start one, and the preview voice
//!   never reaches an offline render.
//! * **Ending.** [`Monitor::stop`] asks the thread to end and hands the processor back, so that
//!   the app can deactivate the instance on its main thread (a plugin is told on the thread it
//!   was made on). A panic inside the plugin ends the thread and is reported as its failure.
//!
//! Nothing here runs on the audio thread: the blocks, the buffer and the locks are the monitor's
//! own, and the voice's ring is fed without waiting (frames that do not fit are dropped and
//! counted).

use atomik_core::BATCH;
use atomik_engine::PreviewFeed;
use atomik_plugin_ara::{BarPoint, TempoLookup};
use atomik_plugin_host::{
    DetachedProcessor, EventList, PluginEvent, PluginIo, PluginProcessor, PluginTransport,
    ProcessStatus,
};
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A block is quiet when its loudest sample is below this (about -80 dB).
const QUIET_PEAK: f32 = 1e-4;
/// How long the output must stay quiet before the thread lets the voice go, in seconds.
const QUIET_SECONDS: f64 = 2.0;
/// The most the thread keeps of its own sound while the voice is not its own, in seconds.
const HELD_SECONDS: f64 = 3.0;
/// The most blocks one pass of the thread makes: a thread that fell behind (a plugin that took
/// long, a machine that was busy) skips ahead instead of racing to catch up.
const MAX_BURST: usize = 32;
/// How long the thread rests between two passes.
const REST: Duration = Duration::from_millis(2);

/// The tempo map the thread reads positions from.
pub(crate) type Tempo = Arc<dyn TempoLookup + Send + Sync>;

/// What the app tells the thread about the song.
#[derive(Clone)]
pub(crate) struct Published {
    /// The song plays.
    pub playing: bool,
    /// The song frame at the time of this publication.
    pub song_frame: i64,
    /// The loop is on, its start and its end in quarter notes.
    pub loop_range: Option<(f64, f64)>,
    /// The song's tempo and meter.
    pub tempo: Tempo,
    /// The song's sample rate.
    pub rate: u32,
}

/// What the app and the thread share.
struct Shared {
    stop: AtomicBool,
    /// The latest publication and its number.
    published: Mutex<(u64, Published)>,
    /// Events for the processor, one list for each block.
    events: Mutex<VecDeque<Vec<PluginEvent>>>,
    /// The feed of the preview stream the app started for the thread.
    feed: Mutex<Option<PreviewFeed>>,
    /// The thread makes sound the voice should carry.
    sounding: AtomicBool,
    /// Blocks processed.
    blocks: AtomicU64,
    /// Frames of sound that did not fit the voice's ring.
    dropped: AtomicU64,
    /// Why the thread ended by itself.
    failure: Mutex<Option<String>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The running monitor of one editor instance.
pub(crate) struct Monitor {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
    done: Receiver<DetachedProcessor>,
}

/// A wall-clock stamp: the thread's pace is the sound card's, nothing here is the audio path.
#[allow(
    clippy::disallowed_methods,
    reason = "the pace of a thread that stands in for a sound card in the editor; not audio"
)]
fn now_wall() -> Instant {
    Instant::now()
}

impl Monitor {
    /// Starts the thread on `processor` (activated, not started yet) with the song as `first`
    /// says it is.
    ///
    /// # Errors
    /// The thread could not be started; the processor goes with the closure.
    pub(crate) fn spawn(
        mut processor: DetachedProcessor,
        first: Published,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            published: Mutex::new((1, first)),
            events: Mutex::new(VecDeque::new()),
            feed: Mutex::new(None),
            sounding: AtomicBool::new(false),
            blocks: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            failure: Mutex::new(None),
        });
        let (send, done) = channel();
        let mine = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("atomik-ara-monitor".into())
            .spawn(move || {
                let run = catch_unwind(AssertUnwindSafe(|| run(&mut processor, &mine)));
                if run.is_err() {
                    *lock(&mine.failure) =
                        Some("the monitor thread panicked inside the plug-in".to_string());
                }
                let _ = send.send(processor);
            })?;
        Ok(Self {
            shared,
            handle: Some(handle),
            done,
        })
    }

    /// Tells the thread where the song is now.
    pub(crate) fn publish(&self, now: Published) {
        let mut p = lock(&self.shared.published);
        p.0 += 1;
        p.1 = now;
    }

    /// Queues the events of one block (a plugin's own parameter changes made by the app).
    pub(crate) fn send_events(&self, block: Vec<PluginEvent>) {
        lock(&self.shared.events).push_back(block);
    }

    /// Lists of events queued and not taken yet.
    pub(crate) fn pending_events(&self) -> usize {
        lock(&self.shared.events).len()
    }

    /// Hands the thread the feed of a preview stream the app started: its held sound goes first.
    pub(crate) fn attach(&self, feed: PreviewFeed) {
        *lock(&self.shared.feed) = Some(feed);
    }

    /// Takes the feed back (the voice was let go of), dropping it.
    pub(crate) fn detach(&self) {
        lock(&self.shared.feed).take();
    }

    /// Whether the thread makes sound the voice should carry.
    pub(crate) fn sounding(&self) -> bool {
        self.shared.sounding.load(Ordering::Acquire)
    }

    /// Blocks processed so far.
    pub(crate) fn blocks(&self) -> u64 {
        self.shared.blocks.load(Ordering::Relaxed)
    }

    /// Frames of sound the voice's ring could not take.
    pub(crate) fn dropped(&self) -> u64 {
        self.shared.dropped.load(Ordering::Relaxed)
    }

    /// Whether the thread is over (it ended by itself, or was asked to).
    pub(crate) fn finished(&self) -> bool {
        self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Why the thread ended by itself, when it did.
    pub(crate) fn failure(&self) -> Option<String> {
        lock(&self.shared.failure).clone()
    }

    /// Asks the thread to end.
    pub(crate) fn ask_stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
    }

    /// The processor, once the thread is over; `None` before, or when it was taken.
    pub(crate) fn take_processor(&mut self) -> Option<DetachedProcessor> {
        let processor = self.done.try_recv().ok()?;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        Some(processor)
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        // A thread that is not over keeps to its end on its own: the processor goes with it.
    }
}

/// The meter at a song position.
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

/// The thread's body: the blocks, at the pace of the clock, until it is asked to end or the
/// plugin is gone.
fn run(processor: &mut DetachedProcessor, shared: &Shared) {
    if !processor.start_processing() {
        *lock(&shared.failure) = Some("the editor instance would not start processing".to_string());
        return;
    }
    let started = now_wall();
    let mut seen = 0u64;
    let mut current = lock(&shared.published).1.clone();
    // The song frame at the last publication and the blocks run since.
    let mut base = current.song_frame;
    let mut since = 0i64;
    let mut done_frames = 0u64;
    let mut steady = 0u64;
    let mut quiet_blocks = u64::MAX;
    let mut held: VecDeque<[Vec<f32>; 2]> = VecDeque::new();
    let mut held_frames = 0usize;
    let mut events_out = EventList::with_capacity(16);
    while !shared.stop.load(Ordering::Acquire) {
        {
            let p = lock(&shared.published);
            if p.0 != seen {
                seen = p.0;
                current = p.1.clone();
                base = current.song_frame;
                since = 0;
            }
        }
        let rate = f64::from(current.rate.max(1));
        let due = (started.elapsed().as_secs_f64() * rate) as u64;
        let mut blocks = 0;
        let mut pushed: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
        while done_frames + BATCH as u64 <= due && blocks < MAX_BURST {
            if shared.stop.load(Ordering::Acquire) {
                break;
            }
            let frame = if current.playing {
                base + since * BATCH as i64
            } else {
                base
            };
            let quarter = current.tempo.quarter_at(frame as f64);
            let bpm = current.tempo.bpm_at(frame as f64);
            let (loop_active, loop_start, loop_end) = match current.loop_range {
                Some((a, b)) => (true, a, b),
                None => (false, 0.0, 0.0),
            };
            let transport = PluginTransport {
                playing: current.playing,
                tempo_bpm: if bpm.is_finite() && bpm > 0.0 {
                    bpm
                } else {
                    120.0
                },
                song_pos_beats: quarter,
                song_pos_seconds: frame as f64 / rate,
                song_pos_frames: frame,
                steady_frames: steady,
                time_signature: meter_at(&current.tempo.bars(), quarter),
                loop_active,
                loop_start_beats: loop_start,
                loop_end_beats: loop_end,
                sample_rate: rate,
            };
            let events = lock(&shared.events).pop_front().unwrap_or_default();
            let silent = [[0.0f32; BATCH]; 2];
            let mut out = [[0.0f32; BATCH]; 2];
            events_out.clear();
            let mut io = PluginIo {
                frames: BATCH,
                main_in: &silent,
                main_in_silent: true,
                sidechain: &[],
                sidechain_silent: true,
                main_out: &mut out,
                aux_out: &mut [],
                events_in: &events,
                events_out: &mut events_out,
                transport,
                dropped: 0,
            };
            let status = processor.process(&mut io);
            match status {
                ProcessStatus::Error | ProcessStatus::Lost | ProcessStatus::StartFailed => {
                    *lock(&shared.failure) = Some(format!(
                        "the editor instance answered a block with {status:?}"
                    ));
                    processor.stop_processing();
                    return;
                }
                // A late or refused block is a block of silence for the voice.
                ProcessStatus::Refused | ProcessStatus::Late => out = [[0.0; BATCH]; 2],
                _ => {}
            }
            shared.blocks.fetch_add(1, Ordering::Relaxed);
            steady += BATCH as u64;
            since += 1;
            done_frames += BATCH as u64;
            blocks += 1;
            // What the voice carries: only while the song is stopped.
            if current.playing {
                held.clear();
                held_frames = 0;
                quiet_blocks = u64::MAX;
                continue;
            }
            let peak = out
                .iter()
                .flat_map(|c| c.iter())
                .fold(0.0f32, |m, s| m.max(s.abs()));
            if peak >= QUIET_PEAK {
                quiet_blocks = 0;
            } else {
                quiet_blocks = quiet_blocks.saturating_add(1);
            }
            let quiet_for = quiet_blocks as f64 * BATCH as f64 / rate;
            if quiet_for < QUIET_SECONDS {
                pushed[0].extend_from_slice(&out[0]);
                pushed[1].extend_from_slice(&out[1]);
            }
        }
        // A thread that fell far behind skips ahead.
        if due.saturating_sub(done_frames) > (MAX_BURST * BATCH) as u64 * 4 {
            done_frames = due;
        }
        if current.playing {
            // The song plays: the voice is let go of, and the plugin's preview is not carried.
            if let Some(mut f) = lock(&shared.feed).take() {
                f.finish();
            }
            held.clear();
            held_frames = 0;
            shared.sounding.store(false, Ordering::Release);
            std::thread::sleep(REST);
            continue;
        }
        let quiet_for = quiet_blocks as f64 * BATCH as f64 / rate;
        let mut feed = lock(&shared.feed);
        if feed.as_ref().is_some_and(PreviewFeed::is_abandoned) {
            // Another preview took the voice: this stream is over.
            *feed = None;
        }
        if let Some(f) = feed.as_mut() {
            // What was held while the voice was not ours goes first.
            for chunk in held.drain(..) {
                push_all(f, &chunk, &shared.dropped);
            }
            held_frames = 0;
            if !pushed[0].is_empty() {
                push_all(f, &pushed, &shared.dropped);
            }
            if quiet_for >= QUIET_SECONDS {
                // The voice is free again: it plays out what it has and ends.
                f.finish();
                *feed = None;
                shared.sounding.store(false, Ordering::Release);
            }
        } else {
            if !pushed[0].is_empty() {
                held_frames += pushed[0].len();
                held.push_back(pushed);
                let cap = (HELD_SECONDS * rate) as usize;
                while held_frames > cap && held.len() > 1 {
                    if let Some(old) = held.pop_front() {
                        held_frames -= old[0].len();
                    }
                }
            }
            if quiet_for >= QUIET_SECONDS {
                held.clear();
                held_frames = 0;
                shared.sounding.store(false, Ordering::Release);
            } else if quiet_blocks != u64::MAX {
                shared.sounding.store(true, Ordering::Release);
            }
        }
        drop(feed);
        std::thread::sleep(REST);
    }
    processor.stop_processing();
}

/// Pushes every frame of `planar` into the feed; what does not fit is dropped and counted.
fn push_all(feed: &mut PreviewFeed, planar: &[Vec<f32>; 2], dropped: &AtomicU64) {
    let total = planar[0].len();
    let mut at = 0;
    while at < total {
        let n = feed.push(planar, at);
        if n == 0 {
            dropped.fetch_add((total - at) as u64, Ordering::Relaxed);
            return;
        }
        at += n;
    }
}
