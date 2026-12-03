//! Audio recording, input monitoring and the play-after-prime rule in the app core.
//! The pure rules are in [`crate::audio_record`], the writer
//! thread in [`crate::audio_writer`]; this is the glue that follows the transport.
//!
//! # Recording flow
//!
//! * **Start** (`ToggleRecord`, [`AppCore::start_recording`]): each armed audio track's input
//!   comes from its cables ([`track_input`]); a track without input cables records nothing and
//!   the message says so (the take still runs for the others, and with no recordable track
//!   nothing starts). One engine record tap covers the union of the needed channels (4 s of
//!   audio), and a writer thread drains it into per-track files in the bundle's `Audio/`
//!   (the session scratch bundle until the project is saved).
//! * **Resampling** (the track's `rec_source` param, [`atomik_model::RecSource`]): a track whose
//!   source is a console strip records that strip's stereo output instead of the inputs: the
//!   engine tap copies the strip's `out_l`/`out_r` (the master's `main_l`/`main_r`) at the end of
//!   every batch, sample-exact, through the track's own gain and clip-safe strip like an input.
//!   The take is placed with the *path's* latency as its compensation (the strip's readout from
//!   the delay compensation report) instead of the hardware round trip, so a clip lands where
//!   the strip's audio plays on the timeline; a delay the strip adds without reporting it (a
//!   positive `latency.adjust`) is part of what is heard, so it is part of the clip. A track
//!   cannot record a strip it feeds ([`atomik_model::source_refusal`]): it records nothing and
//!   the message says why. The header meters of such a track show the strip's output.
//! * **Input gain and clip-safe** ([`crate::audio_record`]): each armed track's `rec_gain` and
//!   `rec_clip_safe` params go to the tap's strip of that track when the take starts and every
//!   UI frame after ([`AppCore::feed_take_inputs`]), so the file holds the gained (and, with
//!   clip-safe, limited) signal and a change is heard in the take from the next batch on.
//! * **Input meter** ([`AppCore::feed_rec_input`]): every frame the transport bar gets the
//!   post-gain peak of each armed track's input (the host input's peak, which the Audio I/O
//!   meters already read, times the track's gain; the peak of a scaled signal is the scaled
//!   peak) and the track it shows: the selected track when it is armed, else the first armed
//!   audio track. It works while armed and not recording, so the level can be set before a take.
//! * **Track header meters** (`feed_track_meters`, called at the end of [`AppCore::feed_rec_input`]):
//!   each audio track's header in the arrangement shows the same input level, per channel, while
//!   the track is armed, and otherwise the playback level: the output of the track's console
//!   channel (`out_l` / `out_r`, after the fader, the mute and the solo), which is what you hear
//!   from the track before it joins the master. The console's meters are read once per frame
//!   (a read resets the peak): by [`AppCore::update_console_meters`] while the console shows, else
//!   by the header feed, and both use that one reading. The clip lamp of an armed track is shared
//!   with the transport bar: a click on either clears both. A project with no audio track reads
//!   nothing.
//! * **While recording** every UI frame notes the first and the latest *playing* transport
//!   state (as MIDI recording does), which anchor the engine-frame to song-position conversion.
//! * **Stop or locate** ([`AppCore::finish_take`]): the writer is told where the take ends and
//!   how to convert frames ([`crate::audio_writer::FinishInfo`]): the take ends
//!   `END_SLACK_FRAMES` (2048) plus the compensation after the last state seen, so the
//!   performer's last notes (which arrive a round trip late) are kept; the audio after the
//!   transport stopped is placed by extrapolating the last state. The tap keeps running until
//!   the writer has delivered its result, then it is stopped.
//! * **Result** ([`Msg::Recorded`]): per lap and track one asset (stored by the writer) is
//!   registered (`RegisterAsset`, not an undo step). A track with one lap gets one
//!   `AddAudioClip`; a track with several laps (a loop recording) gets **one `NewTakeGroup`**,
//!   the laps stacked as takes with the last lap playing (pick or comp them in the arrangement),
//!   exactly like MIDI laps. Laps that land on clips already on the lane never hide them or get
//!   hidden: they join the take group whose compiled clips they overlap (`AddTake`) or make a
//!   group with the overlapped plain clips (`GroupAsTakes`). Each is one undo step per track. Undo removes the clip or the
//!   group; the asset stays in the pool until a save prunes it (the
//!   orphan rule). A clip starts on the first tick at or after its audio ([`place_lap`]) with a
//!   sub-tick `source_offset`, so every sample plays on its exact song frame.
//! * **Problems** (`overflow_frames`, gaps) are reported as a message; the take still lands,
//!   aligned (gaps are silence).
//! * An engine restart ([`AppCore::rebuild_engine`]) cancels a running take without a clip.
//!
//! # Monitoring
//!
//! `internal.monitor_live` of every audio track device is 1 while the track is armed and the
//! transport is stopped or recording, and 0 otherwise, so an armed track is silent in plain
//! playback ([`AppCore::push_monitor_live`]); the device decides with its `monitor` choice.
//! It goes through the engine only (like `internal.solo_silence`): never a model command, so it
//! is not stored or undoable. It is sent on arm and transport changes, after every engine restart
//! (load, audio restart) and when a device is (re)inserted; only changes are sent.
//!
//! # Playing streamed audio
//!
//! The engine only prefetches streamed audio while it renders, so Play waits (a few UI frames)
//! until [`EngineSink::stream_primed`] says every streamed track has its read-ahead, but never
//! longer than `PRIME_WAIT_FRAMES` frames.

use super::*;
use crate::audio_import::{Loaded, ticks_for_frames};
use crate::audio_record::{
    TAP_SECONDS, TrackInput, input_peak, input_peaks, input_settings, place_lap, plan_tap,
    track_input,
};
use crate::audio_writer::{Ctl, FinishInfo, TakeResult, WriterConfig, WriterTrack, spawn_watched};
use atomik_engine::TapControls;
use atomik_model::console::MASTER_TYPE;
use atomik_model::song::AUDIO_TRACK_TYPE;
use atomik_model::{
    AssetMeta, AudioClipContent, Clip, ClipContent, ClipId, RecSource, rec_source, source_refusal,
};
use atomik_ui::{ChannelMeters, MeterSource, RecInput, TrackLevel};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

/// Frames after the last transport state seen that a finished take still records (on top of the
/// compensation), for the delay between the UI's reading and the engine's stop.
const END_SLACK_FRAMES: u64 = 2_048;

/// UI frames Play waits for the streamer's read-ahead at most (about 2 s).
pub(super) const PRIME_WAIT_FRAMES: u32 = 120;

/// A running audio take.
pub(super) struct AudioRecording {
    ctl: Sender<Ctl>,
    /// The tap's strips: input gain and clip-safe of each recorded track.
    controls: Arc<TapControls>,
    /// The track of each strip.
    strips: Vec<DeviceKey>,
    /// The writer thread.
    writer: std::thread::JoinHandle<()>,
    /// Set by the writer when writing failed and it has ended ([`AppCore::stop_failed_audio_take`]).
    failed: Arc<AtomicBool>,
    /// Song frame the transport started from, when recording started from a stopped transport.
    start_song_frame: Option<u64>,
    /// The transport's loop count when recording started.
    start_loop_count: u64,
    /// The first playing transport state seen.
    origin: Option<TransportState>,
    /// The latest playing transport state seen.
    last: Option<TransportState>,
}

/// A lap of a finished take placed on the tick grid: start tick, length in ticks, asset id and
/// source offset.
type PlacedLap = (i64, i64, String, u64);

impl<S: EngineSink> AppCore<S> {
    /// The armed audio tracks, in song order.
    pub(super) fn armed_audio_tracks(&self) -> Vec<DeviceKey> {
        let doc = self.doc();
        doc.song
            .tracks
            .iter()
            .filter(|t| t.armed && doc.is_audio_track(&t.device, &self.registry))
            .map(|t| t.device.clone())
            .collect()
    }

    /// The input of an audio track that records the console strip `source` names: the strip's
    /// stereo output in the engine and the latency of its path. `Err` is the reason the track
    /// cannot record it (module docs).
    pub(super) fn strip_input(
        &self,
        track: &DeviceKey,
        source: RecSource,
    ) -> Result<TrackInput, String> {
        if let Some(reason) = source_refusal(self.doc(), track, source) {
            return Err(reason);
        }
        let strip = source
            .strip(&self.doc().console)
            .ok_or_else(|| "its record source is not in the mixer".to_owned())?;
        let device = self
            .doc()
            .device(&strip)
            .ok_or_else(|| "its record source is not in the mixer".to_owned())?;
        let master = device.type_id == MASTER_TYPE;
        let (l, r) = if master {
            ("main_l", "main_r")
        } else {
            ("out_l", "out_r")
        };
        let descriptor = self
            .registry
            .get(&device.type_id)
            .map(|f| f.descriptor)
            .ok_or_else(|| "its record source has no device type".to_owned())?;
        let (Some(left), Some(right)) = (descriptor.socket_by_key(l), descriptor.socket_by_key(r))
        else {
            return Err("its record source has no stereo output".to_owned());
        };
        let id = *self
            .ids
            .get(&strip)
            .ok_or_else(|| "its record source is not in the engine yet".to_owned())?;
        let latency = if master {
            self.output_latency
        } else {
            self.readouts
                .iter()
                .find(|(k, _)| *k == strip)
                .map_or(0, |(_, l)| *l)
        };
        Ok(TrackInput::Source {
            device: id,
            left: left.id,
            right: right.id,
            latency,
        })
    }

    /// Starts the audio part of a take for the armed audio `tracks` (module docs). False when
    /// nothing records (the reason is reported).
    pub(super) fn start_audio_recording(&mut self, tracks: &[DeviceKey]) -> bool {
        // The engine has one tap: listening lets go of it for the take.
        self.listen_yield_tap();
        if self.sampling_device().is_some() {
            self.reject("Stop sampling before recording".to_owned());
            return false;
        }
        let mut planned = Vec::new();
        let mut names = Vec::new();
        let mut missing = Vec::new();
        let mut refused = Vec::new();
        for key in tracks {
            let name = self
                .doc()
                .device(key)
                .map_or_else(|| key.0.clone(), |d| d.name.clone());
            let source = rec_source(self.doc(), key, &self.registry);
            if source.is_strip() {
                match self.strip_input(key, source) {
                    Ok(input) => {
                        planned.push((key.clone(), input));
                        names.push(name);
                    }
                    Err(reason) => refused.push(format!("{name}: {reason}")),
                }
                continue;
            }
            match track_input(self.doc(), key) {
                Some(input) => {
                    planned.push((key.clone(), input));
                    names.push(name);
                }
                None => missing.push(name),
            }
        }
        for reason in refused {
            self.reject(format!("audio track {reason}: it records nothing"));
        }
        if !missing.is_empty() {
            self.reject(format!(
                "no input on armed audio track {}: it records nothing (cable the Audio I/O inputs to its in_l / in_r)",
                missing.join(", ")
            ));
        }
        if planned.is_empty() {
            return false;
        }
        let bundle = match self.import_bundle() {
            Ok(b) => b,
            Err(e) => {
                self.reject(format!("audio recording: {e}"));
                return false;
            }
        };
        let rate = self.doc().sample_rate;
        let plan = plan_tap(&planned);
        self.warn_if_space_is_low(&bundle, rate, &plan);
        let capacity = TAP_SECONDS * rate as usize;
        let strips: Vec<DeviceKey> = plan.tracks.iter().map(|t| t.device.clone()).collect();
        let controls = Arc::new(TapControls::new(strips.len()));
        self.set_strip_controls(&controls, &strips);
        let Some(tap) =
            self.sink
                .start_audio_record(&plan.channels, capacity, Arc::clone(&controls))
        else {
            self.reject(
                "audio recording needs a running audio engine (audio is off or its stream did not open)"
                    .to_owned(),
            );
            return false;
        };
        let take = self.audio.next_take;
        self.audio.next_take += 1;
        if let Some(layer) = self.audio.next_layer.take() {
            self.audio.take_layers.insert(take, layer);
        }
        let tracks = plan
            .tracks
            .iter()
            .zip(names)
            .enumerate()
            .map(|(n, (planned, name))| WriterTrack {
                planned: planned.clone(),
                name,
                path: bundle
                    .audio_dir()
                    .join(format!("rec-{}-{take}-{n}.wav", std::process::id())),
            })
            .collect();
        let config = WriterConfig {
            tracks,
            bundle,
            sample_rate: rate,
            stream: self.stream_rule(),
            generation: self.audio.generation,
            take,
        };
        let (ctl, writer, failed) =
            match spawn_watched(tap, config, self.audio.tx.clone(), self.audio.writer_faults) {
                Ok(w) => w,
                Err(e) => {
                    self.sink.stop_audio_record();
                    self.reject(format!("audio recording: cannot start the writer: {e}"));
                    return false;
                }
            };
        self.audio.rec_pending += 1;
        let state = self.sink.transport_state();
        let start_song_frame =
            (!self.playing).then(|| self.doc().song.frame_at(self.position, rate));
        self.audio.recording = Some(AudioRecording {
            ctl,
            controls,
            strips,
            writer,
            failed,
            start_song_frame,
            start_loop_count: state.loop_count,
            origin: None,
            last: None,
        });
        true
    }

    /// Copies the input gain and clip-safe params of `strips` into `controls`.
    fn set_strip_controls(&self, controls: &TapControls, strips: &[DeviceKey]) {
        for (strip, key) in strips.iter().enumerate() {
            let s = input_settings(self.doc(), key, &self.registry);
            controls.set(strip, s.gain(), s.clip_safe);
        }
    }

    /// Hands the running take the tracks' current input settings (module docs); one wait-free
    /// store per strip.
    pub(super) fn feed_take_inputs(&self) {
        if let Some(rec) = &self.audio.recording {
            self.set_strip_controls(&rec.controls, &rec.strips);
        }
    }

    /// Feeds the transport bar's recording input (module docs): the focus track with its
    /// settings and the post-gain peaks of every armed audio track, at `now_seconds` (any
    /// monotonic clock). Call once per frame, after [`Self::feed_io_meters`].
    pub fn feed_rec_input(&mut self, now_seconds: f64) {
        let armed = self.armed_audio_tracks();
        let focus = self
            .arrangement
            .selected_track()
            .filter(|t| armed.contains(t))
            .or_else(|| armed.first())
            .cloned();
        let source = focus.map(|device| {
            let settings = input_settings(self.doc(), &device, &self.registry);
            RecInput {
                name: self
                    .doc()
                    .device(&device)
                    .map_or_else(|| device.0.clone(), |d| d.name.clone()),
                device,
                gain_db: settings.gain_db,
                clip_safe: settings.clip_safe,
            }
        });
        // A click on either meter of a track clears the lamp of the other, so they agree.
        for device in self.arrangement.take_meter_clears() {
            if device.1 == MeterSource::Input {
                self.transport_bar.clear_rec_latch(&device.0);
            }
        }
        for device in self.transport_bar.take_rec_clears() {
            self.arrangement
                .clear_meter_latch(&device, MeterSource::Input);
        }
        self.transport_bar.set_rec_input(source);
        self.feed_track_meters(&armed, now_seconds);
        // After the headers: the frame's console readings are in, and a track that records a
        // strip meters that strip.
        let host = self.host_input_peaks();
        let peaks: Vec<(DeviceKey, f32)> = armed
            .iter()
            .map(|key| {
                let settings = input_settings(self.doc(), key, &self.registry);
                let peak = match self.strip_peaks(key) {
                    Some([l, r]) => l.max(r) * settings.gain(),
                    None => track_input(self.doc(), key)
                        .map_or(0.0, |input| input_peak(host, input, settings)),
                };
                (key.clone(), peak)
            })
            .collect();
        self.transport_bar.feed_rec_peaks(&peaks, now_seconds);
    }

    /// This frame's output peaks of the strip an armed audio track records, left and right (not
    /// gained); `None` when the track records the inputs, or its strip has no reading.
    fn strip_peaks(&self, track: &DeviceKey) -> Option<[f32; 2]> {
        let source = rec_source(self.doc(), track, &self.registry);
        let strip = source.strip(&self.doc().console)?;
        let m = self.frame_reading(&strip)?;
        Some([m.out_peak_l, m.out_peak_r])
    }

    /// Feeds the meters in the arrangement's audio track headers (module docs): the input of an
    /// armed track, per channel, else the output of the track's console channel (post-fader),
    /// from the console readings of this frame. A project with no audio track reads nothing.
    fn feed_track_meters(&mut self, armed: &[DeviceKey], now_seconds: f64) {
        let tracks: Vec<DeviceKey> = self
            .doc()
            .song
            .tracks
            .iter()
            .filter(|t| self.doc().is_audio_track(&t.device, &self.registry))
            .map(|t| t.device.clone())
            .collect();
        if tracks.is_empty() {
            self.readings_fresh = false;
            self.arrangement.feed_track_levels(&[], now_seconds);
            self.feed_recording_meter(&[], now_seconds);
            return;
        }
        // The console reads the meters only while it shows (and then, first, this frame): else
        // read them here. A read resets the peak, so each frame is read once.
        if !std::mem::take(&mut self.readings_fresh) {
            let shared = std::mem::take(&mut self.io_meters.shared);
            let mut readings = std::mem::take(&mut self.frame_readings);
            self.console_readings_into(&shared, &mut readings);
            self.frame_readings = readings;
            self.io_meters.shared = shared;
        }
        let host = self.host_input_peaks();
        let levels: Vec<TrackLevel> = tracks
            .into_iter()
            .map(|device| {
                if armed.contains(&device) {
                    let settings = input_settings(self.doc(), &device, &self.registry);
                    if let Some([l, r]) = self.strip_peaks(&device) {
                        let g = settings.gain();
                        return TrackLevel {
                            device,
                            source: MeterSource::Input,
                            peaks: [l * g, r * g],
                            stereo: true,
                        };
                    }
                    let (peaks, stereo) = track_input(self.doc(), &device)
                        .map_or(([0.0; 2], true), |input| input_peaks(host, input, settings));
                    return TrackLevel {
                        device,
                        source: MeterSource::Input,
                        peaks,
                        stereo,
                    };
                }
                let reading = self
                    .doc()
                    .console
                    .channel_of(&device)
                    .and_then(|c| self.frame_reading(&c.channel))
                    .unwrap_or(ChannelMeters::SILENT);
                TrackLevel {
                    device,
                    source: MeterSource::Playback,
                    peaks: [reading.out_peak_l, reading.out_peak_r],
                    stereo: true,
                }
            })
            .collect();
        self.arrangement.feed_track_levels(&levels, now_seconds);
        self.feed_recording_meter(&levels, now_seconds);
    }

    /// Notes the transport states of a running audio take.
    pub(super) fn feed_audio_take(&mut self, state: &TransportState) {
        if !state.playing {
            return;
        }
        if let Some(rec) = &mut self.audio.recording {
            rec.origin.get_or_insert(*state);
            rec.last = Some(*state);
        }
    }

    /// Hands the running audio take to its writer to finish (module docs).
    pub(super) fn finish_audio_take(&mut self) {
        let Some(rec) = self.audio.recording.take() else {
            return;
        };
        if rec.failed.load(Ordering::Acquire) {
            // The writer ended on a write error and has reported it (one notice, with the files
            // it kept): there is nobody to finish, and its result is already on its way.
            self.audio.cancelled.retain(|w| !w.is_finished());
            self.audio.cancelled.push(rec.writer);
            self.stop_tap_when_idle();
            return;
        }
        let (Some(origin), Some(last), Some(timing)) = (rec.origin, rec.last, self.timing.clone())
        else {
            // The transport never played: nothing to place.
            let _ = rec.ctl.send(Ctl::Cancel);
            // Joined by `wait_background` (the writer deletes its partial file before exiting).
            self.audio.cancelled.retain(|w| !w.is_finished());
            self.audio.cancelled.push(rec.writer);
            self.audio.rec_pending = self.audio.rec_pending.saturating_sub(1);
            self.stop_tap_when_idle();
            return;
        };
        let rate = f64::from(self.doc().sample_rate);
        let compensation = self.sink.record_offset_frames();
        let valid_from = match rec.start_song_frame {
            Some(start)
                if origin.song_frame >= start && origin.loop_count == rec.start_loop_count =>
            {
                origin
                    .engine_frame
                    .saturating_sub(origin.song_frame - start)
            }
            Some(_) => origin.engine_frame,
            None => 0,
        };
        let end =
            last.engine_frame + END_SLACK_FRAMES + u64::try_from(compensation.max(0)).unwrap_or(0);
        let finish = FinishInfo {
            end_engine_frame: end,
            compensation,
            valid_from,
            position: Box::new(move |frame| timing.position_at(&last, frame, rate)),
        };
        if rec.ctl.send(Ctl::Finish(Box::new(finish))).is_err() {
            self.audio.rec_pending = self.audio.rec_pending.saturating_sub(1);
            self.reject("audio recording: the writer is gone, the take is lost".to_owned());
            self.stop_tap_when_idle();
        }
    }

    /// Ends the audio take of a writer that failed, as if the user had pressed stop: the
    /// writer's own notice says why and what was kept, the transport goes on. Called every UI
    /// frame; one atomic load while nothing is wrong.
    pub(super) fn stop_failed_audio_take(&mut self) {
        let failed = self
            .audio
            .recording
            .as_ref()
            .is_some_and(|rec| rec.failed.load(Ordering::Acquire));
        if failed && self.take.is_some() {
            let state = self.sink.transport_state();
            self.finish_take(&state);
            self.finish_launch_rec(state.tick);
        } else if failed {
            self.finish_audio_take();
        }
    }

    /// Warns (a notice, never a refusal) when the volume of the take's folder has less room than
    /// [`crate::record_space::FREE_SPACE_MINUTES`] of this take need.
    fn warn_if_space_is_low(
        &mut self,
        bundle: &atomik_audio_file::Bundle,
        rate: u32,
        plan: &crate::audio_record::TapPlan,
    ) {
        let channels: usize = plan.tracks.iter().map(|t| t.tap_index.len()).sum();
        let needed = crate::record_space::needed_bytes(rate, channels);
        let free = (self.audio.free_space)(&bundle.audio_dir());
        if let Some(notice) = crate::record_space::low_space_notice(free, needed) {
            self.reject(notice);
        }
    }

    /// Throws a running audio take away (engine restart).
    pub(super) fn cancel_audio_recording(&mut self) {
        if let Some(rec) = self.audio.recording.take() {
            let _ = rec.ctl.send(Ctl::Cancel);
            // Joined by `wait_background` (the writer deletes its partial file before exiting).
            self.audio.cancelled.push(rec.writer);
            self.audio.rec_pending = self.audio.rec_pending.saturating_sub(1);
        }
        self.audio.next_layer = None;
        self.audio.take_layers.clear();
        self.stop_tap_when_idle();
    }

    fn stop_tap_when_idle(&mut self) {
        if self.audio.recording.is_none() && self.audio.rec_pending == 0 {
            self.sink.stop_audio_record();
        }
    }

    /// Applies a finished take: one `RegisterAsset` per lap, then per track one `AddAudioClip`
    /// for a single lap (one undo step), or one `NewTakeGroup` when the loop made several laps
    /// (the laps are stacked takes, one undo step; module docs).
    pub(super) fn apply_recorded(&mut self, result: Result<TakeResult, String>) {
        match result {
            Err(e) => self.reject(format!("audio recording: {e}")),
            Ok(take) => {
                let layer = self.audio.take_layers.remove(&take.take);
                let mut placed: Vec<(DeviceKey, Vec<PlacedLap>)> = Vec::new();
                for lap in &take.laps {
                    let Some((start, length, source_offset)) = self.place_lap_clip(lap) else {
                        continue;
                    };
                    let entry = (start, length, lap.info.hash.clone(), source_offset);
                    match placed.iter_mut().find(|(d, _)| *d == lap.device) {
                        Some((_, laps)) => laps.push(entry),
                        None => placed.push((lap.device.clone(), vec![entry])),
                    }
                }
                for (device, laps) in placed {
                    self.add_lap_clips(device, laps, layer);
                }
                if take.overflow_frames > 0 || take.gap_frames > 0 {
                    self.reject(format!(
                        "audio recording dropped {} input frames (the disk could not keep up): the take is aligned and the gaps are silent",
                        take.overflow_frames.max(take.gap_frames)
                    ));
                }
            }
        }
        self.stop_tap_when_idle();
    }

    /// Registers the lap's asset and places it on the tick grid: `(start tick, length in ticks,
    /// source offset)`, or `None` (reported) when it cannot be placed.
    fn place_lap_clip(
        &mut self,
        lap: &crate::audio_writer::RecordedLap,
    ) -> Option<(i64, i64, u64)> {
        let loaded = Loaded {
            hash: lap.info.hash.clone(),
            info: Some(lap.info.clone()),
            asset: lap.asset.clone(),
            peaks: Arc::clone(&lap.peaks),
            meta: Default::default(),
        };
        self.insert_loaded(&loaded);
        let rate = self.doc().sample_rate;
        let register = Command::RegisterAsset {
            hash: lap.info.hash.clone(),
            meta: AssetMeta {
                channels: lap.info.channels,
                sample_rate: lap.info.sample_rate,
                frames: lap.info.frames,
                original_name: lap.info.original_name.clone(),
            },
        };
        self.apply_command(register).ok()?;
        if !self.doc().is_audio_track(&lap.device, &self.registry) {
            self.reject(format!("{} is not an audio track any more", lap.device));
            return None;
        }
        let song = &self.doc().song;
        let placement = place_lap(lap.song_frame, lap.info.frames, &|t| song.frame_at(t, rate))?;
        let length = ticks_for_frames(song, placement.start_tick, placement.frames, rate);
        Some((placement.start_tick, length, placement.source_offset))
    }

    /// Adds the placed laps of one track. On a lane with nothing under the take: a single lap is
    /// one `AddAudioClip`; several laps (a loop recording) become the stacked takes of one
    /// `NewTakeGroup`, later laps on top, so the last lap plays until the user picks or comps
    /// another. A take over existing clips never hides, or is hidden by, them: the laps join the
    /// take group whose comp clips they overlap (`AddTake`, one per lap), or the overlapped plain
    /// clips and the laps become a new group (`GroupAsTakes`); the new takes play over the overlap
    /// and the old clips everywhere else. Every case is one undo step.
    fn add_lap_clips(
        &mut self,
        device: DeviceKey,
        laps: Vec<PlacedLap>,
        layer: Option<AudioLayer>,
    ) {
        // The stretch type the track gives its new recordings (none: the clips stay as recorded).
        let stretch = self
            .doc()
            .param_value(&device, atomik_core::REC_STRETCH_PARAM, &self.registry)
            .and_then(atomik_model::rec_stretch_mode);
        let song = &self.doc().song;
        let content = |asset: String, source_offset: u64, start: i64| AudioClipContent {
            ara: None,
            asset,
            source_offset,
            gain_db: 0.0,
            fade_in: 0,
            fade_out: 0,
            fade_curve: atomik_model::FadeCurve::Linear,
            fade_out_curve: None,
            reverse: false,
            envelope: Vec::new(),
            xfade: None,
            warp: stretch.map_or_else(Default::default, |mode| {
                atomik_model::recorded_warp(mode, song.tempo_table().map().bpm(start as f64))
            }),
            pitch_edits: Vec::new(),
        };
        let clips: Vec<Clip> = laps
            .iter()
            .map(|(start, length, asset, source_offset)| Clip {
                id: ClipId(0),
                start: *start,
                length: *length,
                offset: 0,
                loop_length: None,
                muted: false,
                grid: None,
                scale: None,
                param_lanes: Vec::new(),
                midi: Default::default(),
                groove: None,
                follow_song_key: true,
                pattern_offset: 0,
                controllers: Vec::new(),
                name: None,
                color: None,
                content: ClipContent::Audio(content(asset.clone(), *source_offset, *start)),
            })
            .collect();
        let from = clips.iter().map(|c| c.start).min().unwrap_or(0);
        let to = clips.iter().map(Clip::end).max().unwrap_or(0);
        let lane = 0;
        // What the lane holds under the take: the take group whose comp clips overlap it, else
        // the plain clips that do.
        let (group, loose) = self
            .doc()
            .song
            .track(&device)
            .and_then(|t| t.lanes.get(lane))
            .map_or((None, Vec::new()), |l| {
                let overlapping: Vec<&Clip> = l
                    .clips
                    .iter()
                    .filter(|c| !c.muted && c.start < to && c.end() > from)
                    .collect();
                let group = l
                    .take_groups
                    .iter()
                    .find(|g| overlapping.iter().any(|c| g.clips.contains(&c.id)))
                    .map(|g| g.id);
                let loose = overlapping
                    .iter()
                    .filter(|c| !l.take_groups.iter().any(|g| g.clips.contains(&c.id)))
                    .map(|c| c.id)
                    .collect();
                (group, loose)
            });
        // A lone clip is added without warp settings; the track's record stretch is set on it
        // right after, in the same undo step.
        let lone = group.is_none() && loose.is_empty() && laps.len() == 1;
        let lone_warp = lone
            .then(|| {
                stretch.map(|mode| {
                    let (start, ..) = laps[0];
                    let bpm = self.doc().song.tempo_table().map().bpm(start as f64);
                    atomik_model::recorded_warp(mode, bpm)
                })
            })
            .flatten();
        // What played before the take, for Dub (the comp the group had, or the layering of the
        // plain clips that become its first takes).
        let before: Vec<atomik_model::takes::CompSegment> = if layer.is_none() {
            Vec::new()
        } else if let Some(group) = group {
            self.doc()
                .song
                .track(&device)
                .and_then(|t| t.lanes.get(lane))
                .and_then(|l| l.take_groups.iter().find(|g| g.id == group))
                .map(|g| g.comp.clone())
                .unwrap_or_default()
        } else {
            let mut old: Vec<Clip> = self
                .doc()
                .song
                .track(&device)
                .and_then(|t| t.lanes.get(lane))
                .map(|l| {
                    l.clips
                        .iter()
                        .filter(|c| loose.contains(&c.id))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            old.sort_by_key(|c| (c.start, c.id));
            atomik_model::takes::layered_comp(&old)
        };
        let layer_device = device.clone();
        let known_group = group;
        let commands: Vec<SongCommand> = if let Some(group) = group {
            clips
                .into_iter()
                .map(|clip| SongCommand::AddTake { group, clip })
                .collect()
        } else if !loose.is_empty() {
            vec![SongCommand::GroupAsTakes {
                device,
                lane,
                clips: loose,
                extra: clips,
            }]
        } else if let [(start, length, asset, source_offset)] = laps.as_slice() {
            vec![SongCommand::AddAudioClip {
                device,
                start: *start,
                length: *length,
                asset: asset.clone(),
                source_offset: *source_offset,
                gain_db: 0.0,
                fade_in: 0,
                fade_out: 0,
                fade_curve: atomik_model::FadeCurve::Linear,
            }]
        } else {
            vec![SongCommand::NewTakeGroup {
                device,
                lane,
                takes: clips,
            }]
        };
        for (i, command) in commands.into_iter().enumerate() {
            // The takes after the first fold into its undo step. A rejection is already reported.
            self.join_next = i > 0;
            let _ = self.apply_command(Command::Song(command));
            self.join_next = false;
        }
        if let Some(layer) = layer {
            self.apply_audio_layer(&layer_device, known_group, layer, &before);
        }
        if let Some(warp) = lone_warp {
            self.warp_last_clip(warp);
        }
        self.document.end_merge();
    }

    /// Dub and Alt on the pass just added to `device`'s audio lane, as part of its undo step. The
    /// pass is in `known_group` (the group it joined), else in the lane's newest take group. With nothing under the pass before (`before` is
    /// empty) there is nothing to keep or to silence and the takes stay as they were added. Dub
    /// puts the comp `before` back over the new takes, so the takes that played keep playing and
    /// the pass waits as a take to pick or comp; Alt picks the last take, so it plays alone over
    /// the group and the earlier takes stay as silent takes.
    fn apply_audio_layer(
        &mut self,
        device: &DeviceKey,
        known_group: Option<u32>,
        layer: AudioLayer,
        before: &[atomik_model::takes::CompSegment],
    ) {
        if before.is_empty() {
            return;
        }
        let Some((group, takes)) = self
            .doc()
            .song
            .track(device)
            .and_then(|t| t.lanes.first())
            .and_then(|l| match known_group {
                Some(id) => l.take_groups.iter().find(|g| g.id == id),
                None => l.take_groups.iter().max_by_key(|g| g.id),
            })
            .map(|g| (g.id, g.takes.len()))
        else {
            return;
        };
        let commands: Vec<SongCommand> = match layer {
            AudioLayer::Dub => before
                .iter()
                .map(|s| SongCommand::SetCompSegment {
                    group,
                    take: s.take,
                    start: s.start,
                    end: s.end,
                })
                .collect(),
            AudioLayer::Alt => vec![SongCommand::PickTake {
                group,
                take: takes.saturating_sub(1),
            }],
        };
        for command in commands {
            self.join_next = true;
            // A rejection is already reported.
            let _ = self.apply_command(Command::Song(command));
            self.join_next = false;
        }
    }

    /// Gives the clip just added the warp settings `warp`, as part of the undo step that added it.
    /// A failure leaves the clip as it was recorded.
    fn warp_last_clip(&mut self, warp: atomik_model::WarpSettings) {
        let Some(id) = self.document.last_clip_id() else {
            return;
        };
        let Some((_, _, clip)) = self.doc().song.clip(id) else {
            return;
        };
        let ClipContent::Audio(content) = &clip.content else {
            return;
        };
        let mut content = content.clone();
        content.warp = warp;
        let command = Command::Song(SongCommand::SetAudioClip {
            id,
            start: clip.start,
            length: clip.length,
            muted: clip.muted,
            content,
            merge: None,
        });
        self.join_next = true;
        let _ = self.apply_command(command);
        self.join_next = false;
    }

    /// Sends `internal.monitor_live` (1 while armed and the transport is stopped or recording) to
    /// the audio tracks whose value the engine does not have yet (module docs).
    pub(super) fn push_monitor_live(&mut self) {
        let Some(pid) = self
            .registry
            .get(AUDIO_TRACK_TYPE)
            .and_then(|f| f.descriptor.param_by_key(MONITOR_LIVE_PARAM))
            .map(|p| p.id)
        else {
            return;
        };
        // An armed track is heard live when stopped or recording, not in plain playback.
        let listening = self.take.is_some() || !self.playing;
        let want: Vec<(DeviceKey, bool)> = self
            .doc()
            .song
            .tracks
            .iter()
            .filter(|t| self.doc().is_audio_track(&t.device, &self.registry))
            .map(|t| (t.device.clone(), t.armed && listening))
            .collect();
        self.audio
            .monitor_sent
            .retain(|k, _| want.iter().any(|(w, _)| w == k));
        for (key, armed) in want {
            if self.audio.monitor_sent.get(&key) == Some(&armed) {
                continue;
            }
            let Some(id) = self.ids.get(&key).copied() else {
                continue;
            };
            let result = self.sink.set_param(id, pid, if armed { 1.0 } else { 0.0 });
            self.engine_result(result);
            self.audio.monitor_sent.insert(key, armed);
        }
    }

    /// Sends a Play that waited for the streamer's read-ahead (module docs).
    pub(super) fn drive_pending_play(&mut self) {
        let Some(waited) = self.pending_play else {
            return;
        };
        if self.sink.stream_primed() || waited >= PRIME_WAIT_FRAMES {
            self.pending_play = None;
            let command = super::play_command(self.pending_pre_roll.take());
            self.send_transport(command);
        } else {
            self.pending_play = Some(waited + 1);
        }
    }
}

/// The audio track's param the app sets (not stored): 1 while the track is armed.
const MONITOR_LIVE_PARAM: &str = "internal.monitor_live";
