//! Freeze and bounce in place in the app core.
//!
//! # Freeze
//!
//! **Freeze Track** renders the selected tracks (or the tracks of the selected clips) through
//! their instrument and their whole insert chain; **Freeze Track up to Selected Device** stops at
//! the rack's selected device (the instrument, or one of the insert effects of the track), so the
//! effects after it stay live. The render covers the span of the track's clips, plus a tail that is
//! kept while it is audible (**Freeze with Tail**, on by default, at most
//! [`FREEZE_TAIL_SECONDS`]). It runs on a worker thread ([`crate::freeze_worker`]) through the
//! offline bounce path, one track at a time (the others wait in a queue), with progress in the
//! status line and **Cancel Freeze**; the song keeps playing meanwhile. When it is done the audio
//! is registered in the project's pool (the project bundle, or the session's scratch bundle before
//! the first save) and one `FreezeTrack` step freezes the track: the instrument and the frozen
//! effects leave the engine, a player plays the render, and all of it happens **live** (see
//! [`AppCore::sync_frozen_in`]): no engine restart, no stop of playback, no reopening of the audio
//! stream.
//!
//! A render that was asked for is thrown away if the track, its chain, the tempo or the meter
//! changed while it ran (the audio would not match the track any more); the message says so.
//!
//! **Latency.** A chain whose devices report latency delays its output. The render of a frozen
//! track keeps that delay in front of the audio (the file is the signal at the end of the frozen
//! part of the chain, from the start of the span) and the frozen track's player reports the same
//! delay to the engine, so the delay compensation aligns the other tracks to it as it did to the
//! live chain: freezing or unfreezing a track changes nothing in the timing of the mix, whether
//! the whole track is frozen or only up to a device with latent effects left live after it. The
//! other renders (bounce in place, loops, joins) are cut to the audio proper, which is what a
//! track with no latency of its own plays.
//!
//! **The tempo while frozen.** Tempo and meter edits are allowed. A render is tied to the tempo
//! it was made at ([`atomik_model::Frozen::is_stale`]): once the tempo changes inside it, the
//! frozen track plays nothing (the safest choice: out-of-step audio is never heard, and playing
//! the track live would need an unfreeze and an engine restart) and the app queues a
//! **Re-render Frozen Track** for it by itself, on the same worker and queue, with progress in
//! the status line and a note that the track is silent until it is ready. A tempo or meter drag
//! waits for its end; a tempo edit that leaves the span as it was (after the render's end) queues
//! nothing; a further edit while a render runs stops it and starts another. Undo and redo of a
//! tempo edit queue what they leave stale, and so does opening a project saved while a render
//! was pending. The old render stays the track's, and in the pool, until the new one swaps in.
//! The swap is the usual `RefreezeTrack` step, but while the tempo edit is still the last step
//! of the history (no other edit since) it is folded into that step, so one Undo brings back
//! the old tempo and the old render together and one Redo the new tempo and the new render; after
//! other edits the swap is a step of its own. A meter edit alone does not change what a render
//! holds as far as the engine can tell, so it queues nothing; Re-render Frozen Track does it by
//! hand.
//!
//! **Plugins** render on the worker with the sandbox of the app when it is on, and otherwise with
//! instances of their own in the app process ([`crate::freeze_worker`]), so a freeze is never
//! refused for the plugins' sake.
//!
//! **Sends** are not baked: a freeze renders the instrument and the inserts (and the strip only
//! with **Freeze with Strip**), and the sends and the returns stay live, fed by the frozen audio.
//!
//! **Unfreeze Track** brings the original back (one undo step per track); **Unfreeze Track and
//! Keep Audio** also leaves the render as a clip on a new audio track. The rendered file goes at
//! the next save unless a clip or the undo history still uses it.
//!
//! **Re-render Frozen Track** (`sequencer.refreeze_track`) renders a
//! frozen track again, through the same part of its chain, without unfreezing it first: the track
//! stays frozen, plays the old render until the new one is done, and one `RefreezeTrack` step
//! swaps them. It is for what the render depends on outside the track (a source that keys the
//! chain, the tail setting, a plugin that was updated). The worker renders a copy of the document
//! in which the track is unfrozen, so its devices run for the render.
//!
//! # Bounce in place
//!
//! **Bounce in Place** renders the selected clips (note clips of any note lane, or audio clips; the
//! clips of a muted lane still render) of each track through its instrument and its whole chain
//! into **one clip on a new audio track** that starts where the first of them does; the
//! originals stay (**Bounce in Place and Mute Originals** mutes them in the same step). It is the additive twin of a freeze: nothing is
//! frozen, nothing leaves the engine, and the sends and the rest of the channel strip apply to
//! the new track like to any.
//!
//! **Bounce Range in Place** (`sequencer.bounce_range`) renders a
//! time range instead of whole clips: the range selected on a lane of a track, or else the range
//! between the locators on each selected track. Everything the track plays in the range goes
//! through its chain into one clip on a new audio track that starts at the beginning of the range;
//! a clip that crosses an edge of the range contributes the part inside. The originals stay.
//!
//! **Bounce Clips to New Track (Dry)** does the same through no insert effect: the render is the
//! instrument's own output (an audio clip's gain, fades and warp included), before the effects
//! and the channel strip, so the new track holds the clip's sound alone.
//!
//! # Convert Loop to One Clip (audio)
//!
//! A looped audio clip has no content to unroll, so `sequencer.convert_loop` with `single` renders
//! it: each looped audio clip among the selected ones is bounced as the track plays it (its gain,
//! fades, envelope and warp, the repetitions one after the other, before the insert effects and
//! the strip), on the same worker and queue as a freeze, and the clip becomes one plain clip of
//! that render in one `RenderLoop` step. The clip keeps its id, place, name and colour. Looped
//! note and automation clips among the selected ones convert at once, as before.
//!
//! # Join Clips of different files or with gaps (audio)
//!
//! Join on audio clips of one lane that play more than one file, or that leave a gap between
//! them (the gap is silence, which no clip of the file can play), renders them (the same dry render
//! as the loop conversion: each clip's gain, fades, envelope and warp, the crossfades between
//! them, before the insert effects and the strip) on the freeze worker and queue, and the first
//! clip becomes one plain clip of that render, spanning from the first clip's start to the last
//! clip's end with silence in the gaps, in one `RenderJoin` step. The other clips go. Clips of one
//! file that touch still join as they are, without a render. A muted clip and a frozen track
//! refuse with a message.
//!
//! The commands are in the Track menu, the track header menu and (bounce) the clip menu, and in
//! the registry as `sequencer.freeze_track`, `sequencer.freeze_track_to_device`,
//! `sequencer.freeze_tail`, `sequencer.freeze_cancel`, `sequencer.unfreeze_track`,
//! `sequencer.unfreeze_track_keep`, `sequencer.bounce_in_place`,
//! `sequencer.bounce_in_place_mute`, `sequencer.bounce_range`, `sequencer.refreeze_track` and
//! `sequencer.bounce_clip_dry`.

use super::*;
use crate::commands::FreezeMenu;
use crate::freeze_worker::{self, Done, PluginEnv, Post, Work};
use atomik_model::{
    AssetMeta, AudioClipContent, Cable, ClipContent, Frozen, LoopConvert, MeterEvent, TempoEvent,
    Track, WorkflowCommand, clips_span, strip_blocker, track_chain,
};
use atomik_render::freeze::FreezeRequest;
use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// The longest tail a freeze keeps past the end of the clips, in seconds.
pub const FREEZE_TAIL_SECONDS: f64 = 10.0;

/// How far a freeze goes along a track's chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreezeThrough {
    /// The instrument and every effect of the insert chain.
    Track,
    /// Up to the rack's selected device: the instrument, or one of the insert effects.
    SelectedDevice,
}

/// Where **Bounce Clip to ...** puts the render.
#[derive(Debug, Clone, PartialEq)]
enum ClipDest {
    /// A sample of a sampler: the one given, or a new one.
    Sampler(Option<DeviceKey>),
    /// A WAV file.
    File(std::path::PathBuf),
}

/// What a render stands for.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// Freeze the track through its first `effects` insert effects.
    Freeze,
    /// Add the render as a new audio track; mute these clips (the originals) with it. `dry`: the
    /// render is the instrument's own output, before the insert effects and the strip.
    Bounce { mute: Vec<ClipId>, dry: bool },
    /// Replace the looped audio clip by one clip of the render (dry, the clip alone).
    Loop { clip: ClipId },
    /// Replace these audio clips of different files by one clip of the render (dry, the clips
    /// alone).
    Join { clips: Vec<ClipId> },
    /// Flatten Comp: the render of the comp of this take group (dry) replaces the group.
    FlattenComp { group: u32 },
    /// Render the frozen track again through the same effects and swap the render in.
    Refreeze,
    /// Build a rumble layer from the render (a kick) and put it on a new track after the kick's
    /// (see [`rumble`]). `only_key` keeps only the notes on that key in the render (the kick pad
    /// of a drum machine); `hits` are the frames of the hits (`None`: found in the audio).
    Rumble {
        params: atomik_dsp::rumble::RumbleParams,
        options: atomik_model::rumble::RumbleTrackOptions,
        hits: Option<Vec<u64>>,
        only_key: Option<u8>,
    },
    /// Print the reverse reverb swell of the render (dry) on a new track so that it ends at the
    /// tick `anchor` (see [`rumble`]).
    ReverseReverb { seconds: f32, anchor: i64 },
    /// Print a riser: the reverse reverb swell of the render (the first hit of a section, dry),
    /// `seconds` long, on a new track that ends at the boundary `anchor` (see [`transition`]).
    Riser { seconds: f32, anchor: i64, bars: u8 },
    /// Print an impact: the render (the first hit of a section, dry) saturated, with a reverb of
    /// `decay` seconds, on a new track that starts at the boundary `at` (see [`transition`]).
    Impact { decay: f32, at: i64 },
    /// **Bounce Clip to Sampler**: the render becomes a sample of a sampler, the existing one
    /// (`Some`) or a new one.
    ClipSample { sampler: Option<DeviceKey> },
    /// **Bounce Clip to WAV File**: the render is written to a file on disk (by the worker).
    ClipFile { path: std::path::PathBuf },
}

/// A render waiting for its turn.
#[derive(Debug, Clone, PartialEq)]
struct Job {
    id: u64,
    kind: Kind,
    request: FreezeRequest,
    /// The track's display name.
    name: String,
}

/// What a render depends on, to tell whether the document still matches it when it is done.
type Print = (
    Track,
    Vec<TempoEvent>,
    Vec<MeterEvent>,
    Vec<atomik_model::RackDevice>,
    Vec<Cable>,
);

/// The render that is running.
struct Running {
    job: Job,
    print: Print,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
}

/// The freeze state of an open project.
pub(super) struct FreezeState {
    running: Option<Running>,
    queue: VecDeque<Job>,
    tail: bool,
    /// **Freeze with Strip**: the render is taken at the output of the channel.
    strip: bool,
    next_job: u64,
    /// The jobs the app queued by itself for a tempo change (see the module docs).
    auto: BTreeSet<u64>,
    /// The document revision just after the edit the automatic renders follow, while no other
    /// edit has been made since: a render that finishes then swaps in inside that edit's undo
    /// step. `None`: the swaps are steps of their own.
    fold: Option<u64>,
    /// A tempo drag is going on: the renders wait for its end.
    dragging: bool,
    /// Bounce Channels to Tracks mutes the bounced strips (the choice is kept for the session).
    mute_channels: bool,
    /// The bounce of mixer channels that runs (see the module docs of [`channels`]).
    channels: Option<channels::ChannelsRun>,
}

impl Default for FreezeState {
    fn default() -> Self {
        Self {
            running: None,
            queue: VecDeque::new(),
            tail: true,
            strip: false,
            mute_channels: true,
            next_job: 1,
            auto: BTreeSet::new(),
            fold: None,
            dragging: false,
            channels: None,
        }
    }
}

impl FreezeState {
    /// Stops the running render and forgets the queue (the project changed).
    pub(super) fn reset(&mut self) {
        if let Some(r) = self.running.take() {
            r.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(c) = self.channels.take() {
            c.cancel.store(true, Ordering::Relaxed);
        }
        self.queue.clear();
        self.auto.clear();
        self.fold = None;
        self.dragging = false;
    }
}

/// What the render of `device` depends on in `doc`: the track, the tempo map and meter, and the
/// instrument, the channel and the insert effects with the cables that touch them.
fn print_of(doc: &RackDoc, registry: &Registry, device: &DeviceKey) -> Option<Print> {
    let track = doc.song.track(device)?.clone();
    let chain = track_chain(doc, registry, device).ok()?;
    let keys: Vec<&DeviceKey> = std::iter::once(device)
        .chain(std::iter::once(&chain.channel))
        .chain(&chain.effects)
        .collect();
    Some((
        track,
        doc.song.tempo.clone(),
        doc.song.meter.clone(),
        keys.iter().filter_map(|k| doc.device(k).cloned()).collect(),
        doc.cables
            .iter()
            .filter(|c| keys.contains(&&c.from.device) || keys.contains(&&c.to.device))
            .cloned()
            .collect(),
    ))
}

/// Takes the notes that are not on `key` out of the clips of the track `device` in `doc` (a copy
/// the worker renders): the track then plays the pad on that key alone.
fn keep_only_key(doc: &mut RackDoc, device: &DeviceKey, key: u8) {
    let Some(track) = doc
        .song_mut()
        .tracks
        .iter_mut()
        .find(|t| &t.device == device)
    else {
        return;
    };
    for clip in track.lanes.iter_mut().flat_map(|l| &mut l.clips) {
        if let ClipContent::Notes(notes) = &mut clip.content {
            notes.retain(|n| n.key == key);
        }
    }
}

/// A track and the span `[start, end)` in ticks a range bounce renders on it.
type RangeJob = (DeviceKey, (i64, i64));

/// Whether `track` plays a note or audio clip somewhere in `[start, end)`.
fn plays_in(track: &Track, (start, end): (i64, i64)) -> bool {
    track.lanes.iter().flat_map(|l| &l.clips).any(|c| {
        !matches!(c.content, ClipContent::Automation(_)) && c.start < end && c.end() > start
    })
}

impl<S: EngineSink> AppCore<S> {
    // ------------------------------------------------------------------ queries

    /// True while a render runs or waits.
    pub fn freeze_busy(&self) -> bool {
        self.audio.freeze.running.is_some()
            || !self.audio.freeze.queue.is_empty()
            || self.audio.freeze.channels.is_some()
    }

    // ------------------------------------------------------------------ live engine swap

    /// The first half of a freeze, an unfreeze or a re-render applied live: the engine gets the
    /// devices the expansion has and it lacks (the player of a frozen track, the instrument and
    /// the effects of an unfrozen one, in the order the expansion lists them) and the new routing,
    /// which no longer names the devices a frozen track leaves, and the players that stay get
    /// their new delay. The devices that leave are removed by [`Self::sync_frozen_out`], after the
    /// song that plays the render was submitted: removal is the engine's own hot path (the device
    /// is dropped off the audio thread) and it refuses a device the routing still names.
    ///
    /// Nothing stops: the stream, the transport and the other tracks run on. All the messages
    /// wait in the engine's one ordered queue and apply at the same block boundary, so the frozen
    /// track switches from its live chain to its render between two blocks. The tail of the live
    /// chain (a reverb or delay still ringing) is cut, as when a device is removed while the song
    /// plays; there is no crossfade.
    pub(super) fn sync_frozen_in(
        &mut self,
        expanded: &ExpandedRack,
        inserted: &mut Vec<DeviceKey>,
    ) {
        let mut added = false;
        for device in expanded.devices.iter().filter(|d| !d.frozen) {
            if self.ids.contains_key(&device.key) {
                self.update_freeze_player(device);
                continue;
            }
            self.fx_meter_seq.remove(&device.key);
            self.audio.monitor_sent.remove(&device.key);
            self.vca_sent.remove(&device.key);
            self.insert_flat(device);
            inserted.push(device.key.clone());
            added = true;
        }
        self.submit_routing_with(expanded);
        if added {
            // A strip that came back (a freeze with the strip baked in, undone) starts from the
            // default feeds.
            self.push_solo_silence();
            self.push_vca_feeds();
        }
    }

    /// The second half (see [`Self::sync_frozen_in`]): removes the engine devices the expansion
    /// no longer builds (the frozen instrument and effects, the player of an unfrozen track).
    pub(super) fn sync_frozen_out(&mut self, expanded: &ExpandedRack) {
        let gone: Vec<DeviceKey> = self
            .ids
            .keys()
            .filter(|k| !expanded.devices.iter().any(|d| !d.frozen && d.key == **k))
            .cloned()
            .collect();
        for key in gone {
            self.remove_flat(&key);
            self.vca_sent.remove(&key);
        }
    }

    /// Gives a frozen track's player that is already in the engine the delay of its (new) render.
    fn update_freeze_player(&mut self, device: &atomik_model::ExpandedDevice) {
        if !device
            .key
            .0
            .ends_with(&format!("/{}", atomik_model::FREEZE_SUFFIX))
        {
            return;
        }
        let (Some(id), Some(latency)) = (
            self.ids.get(&device.key).copied(),
            device.params.get("internal.latency").copied(),
        ) else {
            return;
        };
        let Some(pid) = self
            .registry
            .get(&device.type_id)
            .and_then(|f| f.descriptor.param_by_key("internal.latency"))
            .map(|p| p.id)
        else {
            return;
        };
        let result = self.sink.set_param(id, pid, latency);
        self.engine_result(result);
    }

    /// The status-bar text of a running render: "Freezing Lead 37%" (and how many wait).
    pub fn freeze_progress(&self) -> Option<String> {
        if let Some(text) = self.channels_progress() {
            return Some(text);
        }
        let running = self.audio.freeze.running.as_ref()?;
        let fraction = f32::from_bits(running.progress.load(Ordering::Relaxed));
        let percent = (fraction.clamp(0.0, 1.0) * 100.0).round() as u32;
        let verb = match running.job.kind {
            Kind::Freeze => "Freezing",
            Kind::Bounce { .. } => "Bouncing",
            Kind::Loop { .. } | Kind::Join { .. } | Kind::FlattenComp { .. } => "Rendering",
            Kind::Refreeze => "Re-rendering",
            Kind::Rumble { .. } => "Building a rumble from",
            Kind::ReverseReverb { .. } => "Printing a reverse reverb of",
            Kind::Riser { .. } => "Printing a riser from",
            Kind::Impact { .. } => "Printing an impact from",
            Kind::ClipSample { .. } => "Rendering a sample from",
            Kind::ClipFile { .. } => "Saving a file from",
        };
        let waiting = self.audio.freeze.queue.len();
        let more = if waiting > 0 {
            format!(" (+{waiting} waiting)")
        } else {
            String::new()
        };
        Some(format!("{verb} {} {percent}%{more}", running.job.name))
    }

    /// Whether a freeze keeps the tail of the chain (reverb and delay decay).
    pub fn freeze_tail(&self) -> bool {
        self.audio.freeze.tail
    }

    /// Switches the tail of the next freezes and bounces.
    pub fn toggle_freeze_tail(&mut self) {
        self.audio.freeze.tail = !self.audio.freeze.tail;
    }

    /// Whether Freeze Track bakes the channel strip into the render.
    pub fn freeze_strip(&self) -> bool {
        self.audio.freeze.strip
    }

    /// Switches **Freeze with Strip** (see the module docs).
    pub fn toggle_freeze_strip(&mut self) {
        self.audio.freeze.strip = !self.audio.freeze.strip;
    }

    /// What the menus need to know about the selection and the render.
    pub fn freeze_menu(&self) -> FreezeMenu {
        let doc = self.doc();
        let busy = self.freeze_busy();
        let tracks = self.arrangement.command_tracks();
        let freezable = |d: &DeviceKey| {
            doc.song.track(d).is_some_and(|t| {
                t.frozen.is_none()
                    && !t.is_automation_only()
                    && clips_span(t).is_some()
                    && track_chain(doc, &self.registry, d).is_ok()
            })
        };
        let bounceable = self.arrangement.selected_clips().iter().any(|id| {
            doc.song.clip(*id).is_some_and(|(t, _, c)| {
                t.frozen.is_none()
                    && !matches!(c.content, ClipContent::Automation(_))
                    && track_chain(doc, &self.registry, &t.device).is_ok()
            })
        });
        let (players, direct_record, players_folded, players_bypassed) = self.players_menu();
        let ranges = self.range_candidates().0;
        FreezeMenu {
            players,
            direct_record,
            players_folded,
            players_bypassed,
            wheel: self.chord_wheel_selected().is_some(),
            can_freeze: !busy && tracks.iter().any(freezable),
            can_unfreeze: tracks
                .iter()
                .any(|d| doc.song.track(d).is_some_and(|t| t.frozen.is_some())),
            can_bounce: !busy && bounceable,
            can_bounce_channels: self.can_bounce_channels(),
            can_bounce_range: !busy && !ranges.is_empty(),
            can_refreeze: !busy
                && tracks
                    .iter()
                    .any(|d| doc.song.track(d).is_some_and(|t| t.frozen.is_some())),
            busy,
            tail: self.audio.freeze.tail,
            strip: self.audio.freeze.strip,
            mute_channels: self.audio.freeze.mute_channels,
        }
    }

    // ------------------------------------------------------------------ commands

    /// Freezes the selected tracks (see the module docs).
    pub fn freeze_tracks(&mut self, through: FreezeThrough) {
        let tracks = self.arrangement.command_tracks();
        if tracks.is_empty() {
            return self.reject("Select a track to freeze".to_owned());
        }
        let mut jobs = Vec::new();
        let mut skipped = Vec::new();
        for device in &tracks {
            match self.plan_freeze(device, through) {
                Ok(job) => jobs.push(job),
                Err(why) => skipped.push(why),
            }
        }
        if jobs.is_empty() {
            return self.reject(skipped.join(" \u{b7} "));
        }
        self.audio.freeze.queue.extend(jobs);
        self.start_next_job();
        if !skipped.is_empty() {
            self.reject(skipped.join(" \u{b7} "));
        }
    }

    /// Freezes the track on `device` through its whole chain, whatever is selected (the freeze
    /// hint of the CPU readout uses it). A refusal is the toast the other freezes give.
    pub fn freeze_track_of(&mut self, device: &DeviceKey) {
        match self.plan_freeze(device, FreezeThrough::Track) {
            Ok(job) => {
                self.audio.freeze.queue.push_back(job);
                self.start_next_job();
            }
            Err(why) => self.reject(why),
        }
    }

    /// Unfreezes the selected frozen tracks, one undo step each; with `keep_audio` the render
    /// also becomes a clip on a new audio track.
    pub fn unfreeze_tracks(&mut self, keep_audio: bool) {
        let frozen: Vec<DeviceKey> = self
            .arrangement
            .command_tracks()
            .into_iter()
            .filter(|d| self.doc().song.track(d).is_some_and(|t| t.frozen.is_some()))
            .collect();
        if frozen.is_empty() {
            return self.reject("Select a frozen track to unfreeze".to_owned());
        }
        for device in frozen {
            let _ = self.apply_command(Command::Song(SongCommand::UnfreezeTrack {
                device,
                keep_audio,
            }));
        }
    }

    /// Renders the selected clips of each track through the track's chain into a new audio track
    /// (see the module docs); with `mute_originals` the clips are muted in the same step.
    pub fn bounce_in_place(&mut self, mute_originals: bool) {
        self.bounce_selected(mute_originals, false, None);
    }

    /// Renders the selected clips of each track as the instrument plays them, before its insert
    /// effects and its channel strip, into a new audio track (**Bounce Clips to New Track
    /// (Dry)**): the clip's own sound, to be treated again or kept as audio. The originals stay.
    pub fn bounce_clips_dry(&mut self) {
        self.bounce_selected(false, true, None);
    }

    /// Renders the selected clips of the first selected track through the track's chain into a
    /// sample (**Bounce Clip to Sampler**): the selected sampler of the rack takes it as a new
    /// zone, and when none is selected a new sampler is added with the sample on its keyboard.
    /// One undo step.
    pub fn bounce_clips_to_sampler(&mut self) {
        let doc = self.doc();
        let sampler = self
            .view
            .selected()
            .filter(|k| {
                doc.resolve(k)
                    .is_some_and(|d| d.type_id == super::instrument::SAMPLER)
            })
            .cloned();
        self.bounce_selected(false, false, Some(ClipDest::Sampler(sampler)));
    }

    /// Renders the selected clips of the first selected track through the track's chain into a
    /// 32-bit float WAV file at `path` (**Bounce Clip to WAV File**), written on the render's
    /// worker.
    pub fn bounce_clips_to_file(&mut self, path: &std::path::Path) {
        self.bounce_selected(false, false, Some(ClipDest::File(path.to_path_buf())));
    }

    /// The file name (without extension) the Bounce Clip to WAV File dialog offers: the name of
    /// the first selected clip's track.
    pub fn bounce_clip_file_name(&self) -> String {
        self.arrangement
            .selected_clips()
            .first()
            .and_then(|id| self.doc().song.clip(*id))
            .map_or_else(
                || "Bounce".to_owned(),
                |(track, _, _)| atomik_model::safe_file_name(&self.track_name(&track.device)),
            )
    }

    fn bounce_selected(&mut self, mute_originals: bool, dry: bool, dest: Option<ClipDest>) {
        let selected = self.arrangement.selected_clips();
        if selected.is_empty() {
            return self.reject("Select the clips to bounce".to_owned());
        }
        let doc = self.doc();
        let mut per_track: Vec<(DeviceKey, Vec<ClipId>, i64, i64)> = Vec::new();
        let mut skipped = Vec::new();
        for id in selected {
            let Some((track, _, clip)) = doc.song.clip(id) else {
                continue;
            };
            let name = doc
                .device(&track.device)
                .map_or_else(|| track.device.0.clone(), |d| d.name.clone());
            if track.frozen.is_some() {
                skipped.push(format!("{name} is frozen: unfreeze it to bounce its clips"));
                continue;
            }
            if matches!(clip.content, ClipContent::Automation(_)) {
                skipped.push("Only note and audio clips can be bounced".to_owned());
                continue;
            }
            match per_track.iter_mut().find(|(d, ..)| *d == track.device) {
                Some((_, ids, start, end)) => {
                    ids.push(id);
                    *start = (*start).min(clip.start);
                    *end = (*end).max(clip.end());
                }
                None => per_track.push((track.device.clone(), vec![id], clip.start, clip.end())),
            }
        }
        skipped.sort();
        skipped.dedup();
        let mut jobs = Vec::new();
        let tail = self.tail_seconds();
        for (device, ids, start, end) in per_track {
            let name = self.track_name(&device);
            let chain = match track_chain(self.doc(), &self.registry, &device) {
                Ok(chain) => chain,
                Err(why) => {
                    skipped.push(why);
                    continue;
                }
            };
            let id = self.next_freeze_job();
            let kind = match &dest {
                Some(ClipDest::Sampler(sampler)) => Kind::ClipSample {
                    sampler: sampler.clone(),
                },
                Some(ClipDest::File(path)) => Kind::ClipFile { path: path.clone() },
                None => Kind::Bounce {
                    mute: if mute_originals {
                        ids.clone()
                    } else {
                        Vec::new()
                    },
                    dry,
                },
            };
            jobs.push(Job {
                id,
                kind,
                request: FreezeRequest {
                    device,
                    effects: if dry { 0 } else { chain.effects.len() },
                    strip: false,
                    clips: Some(ids),
                    span: (start, end),
                    tail_seconds: tail,
                },
                name,
            });
            // A sample or a file is one render: the first track's.
            if dest.is_some() {
                break;
            }
        }
        if jobs.is_empty() {
            return self.reject(skipped.join(" \u{b7} "));
        }
        self.audio.freeze.queue.extend(jobs);
        self.start_next_job();
        if !skipped.is_empty() {
            self.reject(skipped.join(" \u{b7} "));
        }
    }

    /// Renders the selected frozen tracks again and swaps the new render in (see the module
    /// docs).
    pub fn refreeze_tracks(&mut self) {
        let frozen: Vec<DeviceKey> = self
            .arrangement
            .command_tracks()
            .into_iter()
            .filter(|d| self.doc().song.track(d).is_some_and(|t| t.frozen.is_some()))
            .collect();
        if frozen.is_empty() {
            return self.reject("Select a frozen track to render again".to_owned());
        }
        let mut jobs = Vec::new();
        let mut skipped = Vec::new();
        for device in &frozen {
            match self.plan_refreeze(device) {
                Ok(job) => jobs.push(job),
                Err(why) => skipped.push(why),
            }
        }
        if jobs.is_empty() {
            return self.reject(skipped.join(" \u{b7} "));
        }
        self.audio.freeze.queue.extend(jobs);
        self.start_next_job();
        if !skipped.is_empty() {
            self.reject(skipped.join(" \u{b7} "));
        }
    }

    /// Renders the range of the selected lane, or else the range between the locators, of each
    /// selected track through its chain into a new audio track (see the module docs).
    pub fn bounce_range(&mut self) {
        let (spans, mut skipped) = self.range_candidates();
        if spans.is_empty() {
            return self.reject(skipped.join(" \u{b7} "));
        }
        let tail = self.tail_seconds();
        let mut jobs = Vec::new();
        for (device, span) in spans {
            let name = self.track_name(&device);
            let effects = match track_chain(self.doc(), &self.registry, &device) {
                Ok(chain) => chain.effects.len(),
                Err(why) => {
                    skipped.push(why);
                    continue;
                }
            };
            let id = self.next_freeze_job();
            jobs.push(Job {
                id,
                kind: Kind::Bounce {
                    mute: Vec::new(),
                    dry: false,
                },
                request: FreezeRequest {
                    device,
                    effects,
                    strip: false,
                    clips: None,
                    span,
                    tail_seconds: tail,
                },
                name,
            });
        }
        if jobs.is_empty() {
            return self.reject(skipped.join(" \u{b7} "));
        }
        self.audio.freeze.queue.extend(jobs);
        self.start_next_job();
        if !skipped.is_empty() {
            self.reject(skipped.join(" \u{b7} "));
        }
    }

    /// The tracks a range bounce renders with the span of each, and why the others are left out.
    /// The span is the range selected on a lane (the tracks of the lanes it covers) or the range
    /// between the locators on every selected track; a track qualifies when it is not frozen, has a
    /// chain and plays a note or audio clip inside the span.
    fn range_candidates(&self) -> (Vec<RangeJob>, Vec<String>) {
        let doc = self.doc();
        let wanted: Vec<RangeJob> = match self.arrangement.lane_ranges() {
            Some((lanes, start, end)) => {
                // Each track of the lanes the range covers renders once.
                let mut tracks: Vec<DeviceKey> = Vec::new();
                for (device, _) in lanes {
                    if !tracks.contains(&device) {
                        tracks.push(device);
                    }
                }
                tracks.into_iter().map(|d| (d, (start, end))).collect()
            }
            None => {
                let tracks = self.arrangement.command_tracks();
                let range = doc.song.loop_range;
                if tracks.is_empty() {
                    return (Vec::new(), vec!["Select a track to bounce".to_owned()]);
                }
                if range.0 >= range.1 {
                    let why = "The locators are at the same place: move them apart";
                    return (Vec::new(), vec![why.to_owned()]);
                }
                tracks.into_iter().map(|d| (d, range)).collect()
            }
        };
        let mut spans = Vec::new();
        let mut skipped = Vec::new();
        for (device, span) in wanted {
            let name = self.track_name(&device);
            let Some(track) = doc.song.track(&device) else {
                continue;
            };
            if track.frozen.is_some() {
                skipped.push(format!("{name} is frozen: unfreeze it to bounce"));
            } else if track.is_automation_only() {
                skipped.push("Only note and audio tracks can be bounced".to_owned());
            } else if let Err(why) = track_chain(doc, &self.registry, &device) {
                skipped.push(why);
            } else if !plays_in(track, span) {
                skipped.push(format!("{name} has nothing in the range"));
            } else {
                spans.push((device, span));
            }
        }
        skipped.sort();
        skipped.dedup();
        (spans, skipped)
    }

    /// Turns `ConvertLoop` to a single clip of looped audio clips into renders (see the module
    /// docs): returns the command to apply for what is left (the looped note and automation clips
    /// of the selection), or `None` when the renders were all there was.
    pub(super) fn render_audio_loops(&mut self, command: Command) -> Option<Command> {
        let Command::Workflow(WorkflowCommand::ConvertLoop {
            ids,
            mode: LoopConvert::Single,
        }) = &command
        else {
            return Some(command);
        };
        let doc = self.doc();
        let mut jobs = Vec::new();
        let mut skipped = Vec::new();
        let mut rest = Vec::new();
        let mut rest_loops = false;
        let mut seen = BTreeSet::new();
        for id in ids {
            if !seen.insert(*id) {
                continue;
            }
            let Some((track, _, clip)) = doc.song.clip(*id) else {
                rest.push(*id);
                continue;
            };
            if clip.loop_length.is_none() || !clip.content.is_audio() {
                rest_loops |= clip.loop_length.is_some();
                rest.push(*id);
                continue;
            }
            let name = doc
                .device(&track.device)
                .map_or_else(|| track.device.0.clone(), |d| d.name.clone());
            if track.frozen.is_some() {
                skipped.push(format!("{name} is frozen: unfreeze it to convert its loop"));
                continue;
            }
            jobs.push((track.device.clone(), *id, clip.start, clip.end(), name));
        }
        if jobs.is_empty() && skipped.is_empty() {
            return Some(command);
        }
        let jobs: Vec<Job> = jobs
            .into_iter()
            .map(|(device, clip, start, end, name)| Job {
                id: self.next_freeze_job(),
                kind: Kind::Loop { clip },
                request: FreezeRequest {
                    device,
                    effects: 0,
                    strip: false,
                    clips: Some(vec![clip]),
                    span: (start, end),
                    tail_seconds: 0.0,
                },
                name,
            })
            .collect();
        if !jobs.is_empty() {
            self.audio.freeze.queue.extend(jobs);
            self.start_next_job();
        }
        if !skipped.is_empty() {
            self.reject(skipped.join(" \u{b7} "));
        }
        rest_loops.then_some(Command::Workflow(WorkflowCommand::ConvertLoop {
            ids: rest,
            mode: LoopConvert::Single,
        }))
    }

    /// Turns `JoinClips` of audio clips of different files, or with a gap, into a render (see the module docs):
    /// returns the command when the model is to judge it (anything that is not such a join), and
    /// `None` when a render was queued or the clips cannot be joined that way (the message says
    /// why).
    pub(super) fn render_clip_joins(&mut self, command: Command) -> Option<Command> {
        let Command::Workflow(WorkflowCommand::JoinClips { ids }) = &command else {
            return Some(command);
        };
        let Some(plan) = atomik_model::join_render(self.doc(), ids) else {
            return Some(command);
        };
        let plan = match plan {
            Ok(plan) => plan,
            Err(e) => {
                self.reject(e.to_string());
                return None;
            }
        };
        let name = self.track_name(&plan.device);
        if self
            .doc()
            .song
            .track(&plan.device)
            .is_some_and(|t| t.frozen.is_some())
        {
            self.reject(format!("{name} is frozen: unfreeze it to join its clips"));
            return None;
        }
        let job = Job {
            id: self.next_freeze_job(),
            kind: Kind::Join {
                clips: plan.ids.clone(),
            },
            request: FreezeRequest {
                device: plan.device,
                effects: 0,
                strip: false,
                clips: Some(plan.ids),
                span: plan.span,
                tail_seconds: 0.0,
            },
            name,
        };
        self.audio.freeze.queue.push_back(job);
        self.start_next_job();
        None
    }

    /// `UiAction::FlattenComp`: renders the comp of take group `group` (its compiled clips, dry:
    /// each take's gain, fades and envelope, the crossfades at the cuts, before the insert
    /// effects and the strip) to one new audio file on the freeze worker and queue, then replaces
    /// the group by one clip of that file in one undo step (`SongCommand::FlattenComp`). A group
    /// of note takes, an empty comp and a frozen track refuse with a message.
    pub fn flatten_comp(&mut self, group: u32) {
        let doc = self.doc();
        let Some((track, _, g)) = doc.song.take_group(group) else {
            return self.reject("That take group is gone".to_owned());
        };
        let name = self.track_name(&track.device);
        if track.frozen.is_some() {
            return self.reject(format!("{name} is frozen: unfreeze it to flatten its comp"));
        }
        if !g.takes.iter().all(|t| t.content.is_audio()) {
            return self.reject("Only a comp of audio takes can be rendered to a file".to_owned());
        }
        let (Some(first), Some(last)) = (g.comp.first(), g.comp.last()) else {
            return self.reject("The comp plays nothing: there is nothing to render".to_owned());
        };
        let (span, clips, device) = (
            (first.start, last.end),
            g.clips.clone(),
            track.device.clone(),
        );
        let job = Job {
            id: self.next_freeze_job(),
            kind: Kind::FlattenComp { group },
            request: FreezeRequest {
                device,
                effects: 0,
                strip: false,
                clips: Some(clips),
                span,
                tail_seconds: 0.0,
            },
            name,
        };
        self.audio.freeze.queue.push_back(job);
        self.start_next_job();
    }

    /// Stops the running render and drops the ones that wait.
    pub fn cancel_freeze(&mut self) {
        let waiting = std::mem::take(&mut self.audio.freeze.queue);
        let channels = self.audio.freeze.channels.as_ref();
        if let Some(c) = channels {
            c.cancel.store(true, Ordering::Relaxed);
        }
        match &self.audio.freeze.running {
            Some(r) => r.cancel.store(true, Ordering::Relaxed),
            None if waiting.is_empty() && channels.is_none() => {
                self.reject("Nothing is being frozen".to_owned());
            }
            None => {}
        }
    }

    // ------------------------------------------------------------------ the queue

    fn tail_seconds(&self) -> f64 {
        if self.audio.freeze.tail {
            FREEZE_TAIL_SECONDS
        } else {
            0.0
        }
    }

    fn next_freeze_job(&mut self) -> u64 {
        let id = self.audio.freeze.next_job;
        self.audio.freeze.next_job += 1;
        id
    }

    fn track_name(&self, device: &DeviceKey) -> String {
        self.doc()
            .device(device)
            .map_or_else(|| device.0.clone(), |d| d.name.clone())
    }

    /// The job that renders the frozen track `device` again through the effects it froze.
    fn plan_refreeze(&mut self, device: &DeviceKey) -> Result<Job, String> {
        let name = self.track_name(device);
        let doc = self.doc();
        let track = doc
            .song
            .track(device)
            .ok_or_else(|| format!("{name} has no track"))?;
        let frozen = track
            .frozen
            .as_ref()
            .ok_or_else(|| format!("{name} is not frozen"))?;
        let (effects, strip) = (frozen.effects.len(), frozen.strip);
        track_chain(doc, &self.registry, device)?;
        let span = clips_span(track).ok_or_else(|| format!("{name} has no clips to render"))?;
        let request = FreezeRequest {
            device: device.clone(),
            effects,
            strip,
            clips: None,
            span,
            tail_seconds: self.tail_seconds(),
        };
        let id = self.next_freeze_job();
        Ok(Job {
            id,
            kind: Kind::Refreeze,
            request,
            name,
        })
    }

    /// The job that freezes `device` as far as `through` says, or why it cannot.
    fn plan_freeze(&mut self, device: &DeviceKey, through: FreezeThrough) -> Result<Job, String> {
        let name = self.track_name(device);
        let doc = self.doc();
        let track = doc
            .song
            .track(device)
            .ok_or_else(|| format!("{name} has no track"))?;
        if track.frozen.is_some() {
            return Err(format!("{name} is frozen already"));
        }
        if track.is_automation_only() {
            return Err(format!(
                "{name} is an automation track: there is nothing to freeze"
            ));
        }
        let chain = track_chain(doc, &self.registry, device)?;
        // The strip is baked in by a freeze of the whole track only.
        let strip = self.audio.freeze.strip && through == FreezeThrough::Track;
        if strip && let Some(why) = strip_blocker(doc, &self.registry, device) {
            return Err(why);
        }
        let effects = match through {
            FreezeThrough::Track => chain.effects.len(),
            FreezeThrough::SelectedDevice => match self.view.selected() {
                Some(key) if key == device => 0,
                Some(key) => chain
                    .effects
                    .iter()
                    .position(|e| e == key)
                    .map(|i| i + 1)
                    .ok_or_else(|| format!("{key} is not an insert effect of {name}"))?,
                None => {
                    return Err(
                        "Select the instrument or an insert effect of the track in the rack"
                            .to_owned(),
                    );
                }
            },
        };
        let span = clips_span(track).ok_or_else(|| format!("{name} has no clips to freeze"))?;
        let request = FreezeRequest {
            device: device.clone(),
            effects,
            strip,
            clips: None,
            span,
            tail_seconds: self.tail_seconds(),
        };
        let id = self.next_freeze_job();
        Ok(Job {
            id,
            kind: Kind::Freeze,
            request,
            name,
        })
    }

    /// Starts the next waiting render when none runs.
    fn start_next_job(&mut self) {
        if self.audio.freeze.running.is_some() {
            return;
        }
        while let Some(job) = self.audio.freeze.queue.pop_front() {
            let mut doc = self.doc().clone();
            let Some(print) = print_of(&doc, &self.registry, &job.request.device) else {
                self.reject(format!("{} cannot be frozen any more", job.name));
                continue;
            };
            if let Kind::Rumble {
                only_key: Some(key),
                ..
            } = &job.kind
            {
                keep_only_key(&mut doc, &job.request.device, *key);
            }
            if job.kind == Kind::Refreeze {
                // The worker renders the track as it plays when it is not frozen.
                let device = &job.request.device;
                if let Some(t) = doc
                    .song_mut()
                    .tracks
                    .iter_mut()
                    .find(|t| &t.device == device)
                {
                    t.frozen = None;
                }
            }
            // A render that may not fit in the memory that is free asks first: the same freeze
            // again goes on (the estimate is rough and the system can page).
            if let Ok(needed) =
                atomik_render::estimate::freeze_bytes(&doc, &job.request, &|_| false)
                && let Some(free) = self.memory_ask(&format!("freeze:{}", job.name), needed)
            {
                self.reject(format!(
                    "{} needs about {} of memory and {} is free: ask again to go on",
                    job.name,
                    crate::memory_limits::size_text(needed),
                    crate::memory_limits::size_text(free)
                ));
                continue;
            }
            let bundle = match self.import_bundle() {
                Ok(b) => b,
                Err(e) => {
                    self.reject(e);
                    continue;
                }
            };
            let cancel = Arc::new(AtomicBool::new(false));
            let progress = Arc::new(AtomicU32::new(0.0f32.to_bits()));
            let label = match job.kind {
                Kind::Freeze => "frozen",
                Kind::Bounce { .. } => "bounce",
                Kind::Loop { .. } => "loop",
                Kind::Join { .. } => "joined",
                Kind::FlattenComp { .. } => "comp",
                Kind::Refreeze => "frozen",
                Kind::Rumble { .. } => "rumble",
                Kind::ReverseReverb { .. } => "reverse reverb",
                Kind::Riser { .. } => "riser",
                Kind::Impact { .. } => "impact",
                Kind::ClipSample { .. } => "sample",
                Kind::ClipFile { .. } => "file",
            };
            let post = match &job.kind {
                Kind::Rumble { params, hits, .. } => Some(Post::Rumble {
                    hits: hits.clone(),
                    params: params.clone(),
                }),
                Kind::ReverseReverb { seconds, anchor }
                | Kind::Riser {
                    seconds, anchor, ..
                } => Some(Post::ReverseReverb {
                    seconds: *seconds,
                    anchor: *anchor,
                }),
                Kind::Impact { decay, .. } => Some(Post::Impact { decay: *decay }),
                Kind::ClipFile { path } => Some(Post::File { path: path.clone() }),
                _ => None,
            };
            let work = Work {
                doc,
                request: job.request.clone(),
                bundle,
                rule: self.stream_rule(),
                name: format!("{} ({label}).wav", job.name),
                plugins: PluginEnv {
                    cache: self.plugins.cache.clone(),
                    settings: self.plugins.settings.clone(),
                    isolation: self.plugins.freeze_isolation.clone(),
                },
                post,
                // A frozen track plays the chain's delay as part of the render.
                keep_latency: matches!(job.kind, Kind::Freeze | Kind::Refreeze),
            };
            let started = freeze_worker::spawn(
                self.audio.tx.clone(),
                (self.audio.generation, job.id),
                (work, self.ara_live()),
                (Arc::clone(&cancel), Arc::clone(&progress)),
            );
            match started {
                Ok(()) => {
                    self.audio.pending += 1;
                    self.audio.freeze.running = Some(Running {
                        job,
                        print,
                        cancel,
                        progress,
                    });
                    return;
                }
                Err(e) => self.reject(format!("cannot start the render: {e}")),
            }
        }
    }

    /// **Bounce Clip to Sampler**, the render is stored and registered: it becomes a zone of
    /// `sampler`, or of a new sampler added in the same undo step when there is none.
    fn finish_clip_sample(
        &mut self,
        sampler: Option<DeviceKey>,
        name: &str,
        (asset, original_name, frames): (&str, String, u64),
    ) {
        let files = [(asset.to_owned(), original_name, frames)];
        let is_sampler = |core: &Self, key: &DeviceKey| {
            core.doc()
                .resolve(key)
                .is_some_and(|d| d.type_id == super::instrument::SAMPLER)
        };
        let existing = sampler.filter(|k| is_sampler(self, k));
        let created = existing.is_none();
        let target = match existing {
            Some(key) => key,
            None => {
                let made =
                    self.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
                        index: usize::MAX,
                        source: atomik_model::CreateSource::Type(
                            super::instrument::SAMPLER.to_owned(),
                        ),
                        key: None,
                        options: atomik_model::CreateOptions::default(),
                    }));
                // The creation selects the instrument it made.
                let key = made
                    .ok()
                    .and_then(|_| self.view.selected().cloned())
                    .filter(|k| is_sampler(self, k));
                match key {
                    Some(key) => key,
                    None => return self.reject("The new sampler could not be added".to_owned()),
                }
            }
        };
        let Some(zones) = self
            .doc()
            .resolve(&target)
            .map(|d| super::drums::zones_after_import(d, &files, None, false).0)
        else {
            return;
        };
        let applied = self.apply_command_as(
            Command::SetZones {
                device: target.clone(),
                zones,
                merge: None,
            },
            EditMode::joined(created),
        );
        if applied.is_ok() {
            let sampler = self.track_name(&target);
            self.inform(format!(
                "Bounced {name} to a sample of {sampler}{}",
                if created { " (a new sampler)" } else { "" }
            ));
        }
    }

    /// A render finished (or failed, or was stopped): puts it in the document, then starts the
    /// next one.
    pub(super) fn apply_frozen(&mut self, job: u64, result: Result<Option<Done>, String>) {
        let Some(running) = self.audio.freeze.running.take_if(|r| r.job.id == job) else {
            return;
        };
        let Running { job, print, .. } = running;
        let auto = self.audio.freeze.auto.remove(&job.id);
        match result {
            Err(e) => self.reject(format!("{}: {e}", job.name)),
            // A render the app stopped itself (the tempo changed again) says nothing.
            Ok(None) if auto => {}
            Ok(None) => self.reject(format!("Freeze of {} cancelled", job.name)),
            Ok(Some(done)) => self.finish_render(job, &print, (done, auto)),
        }
        self.start_next_job();
        // What changed while this one ran may need another.
        self.auto_rerender(false);
    }

    // ------------------------------------------------------------------ tempo changes

    /// Queues a render for every frozen track whose render no longer fits the song's tempo
    /// ([`atomik_model::Frozen::is_stale`]), the way **Re-render Frozen Track** does, and says
    /// so. A stale track is silent until its new render is swapped in (see the module docs).
    /// `fold`: the edit that made them stale was the last step, so the swaps join its undo step.
    pub(super) fn auto_rerender(&mut self, fold: bool) {
        let doc = self.doc();
        if !doc.song.tracks.iter().any(|t| t.frozen.is_some()) {
            return;
        }
        let stale: Vec<DeviceKey> = doc
            .song
            .tracks
            .iter()
            .filter(|t| t.frozen.as_ref().is_some_and(|f| f.is_stale(doc)))
            .map(|t| t.device.clone())
            .collect();
        let mut jobs = Vec::new();
        for device in stale {
            let waits = self
                .audio
                .freeze
                .queue
                .iter()
                .any(|j| j.kind == Kind::Refreeze && j.request.device == device);
            if waits {
                continue;
            }
            if let Some(r) = &self.audio.freeze.running
                && r.job.kind == Kind::Refreeze
                && r.job.request.device == device
            {
                // Running for a tempo that is gone: stop it, the next round starts a new one.
                if print_of(self.doc(), &self.registry, &device).as_ref() != Some(&r.print) {
                    r.cancel.store(true, Ordering::Relaxed);
                }
                continue;
            }
            if let Ok(job) = self.plan_refreeze(&device) {
                jobs.push(job);
            }
        }
        if jobs.is_empty() {
            return;
        }
        let names: Vec<&str> = jobs.iter().map(|j| j.name.as_str()).collect();
        let note = format!(
            "{} {} rendered again for the new tempo, and silent until it is ready",
            names.join(", "),
            if names.len() == 1 {
                "is being"
            } else {
                "are being"
            },
        );
        self.audio.freeze.auto.extend(jobs.iter().map(|j| j.id));
        self.audio.freeze.fold = fold.then(|| self.document.revision());
        self.audio.freeze.queue.extend(jobs);
        self.start_next_job();
        self.reject(note);
    }

    /// Called after a command went through: a tempo or meter drag in progress (`dragging`) keeps
    /// the renders waiting for its end; any other edit queues what it made stale.
    pub(super) fn after_edit_for_frozen(&mut self, dragging: bool) {
        if dragging {
            self.audio.freeze.dragging = true;
        } else if !self.audio.freeze.dragging {
            self.auto_rerender(true);
        }
    }

    /// The end of a drag-merge group: a tempo drag that was going on queues its renders.
    pub(super) fn end_frozen_drag(&mut self) {
        if std::mem::take(&mut self.audio.freeze.dragging) {
            self.auto_rerender(true);
        }
    }

    /// Registers the render and applies the command that uses it.
    fn finish_render(&mut self, job: Job, print: &Print, (done, auto): (Done, bool)) {
        let device = job.request.device.clone();
        if print_of(self.doc(), &self.registry, &device).as_ref() != Some(print) {
            // An automatic render that the tempo has outrun is quietly replaced by the next.
            if auto {
                return;
            }
            return self.reject(format!(
                "{} changed while it was rendered: nothing was changed, render it again",
                job.name
            ));
        }
        // The swap of an automatic render joins the tempo edit's undo step while that edit is
        // still the last one; each swap that does keeps the next one able to.
        let fold = auto && self.audio.freeze.fold == Some(self.document.revision());
        if let Kind::ClipFile { path } = &job.kind {
            // The worker wrote the file.
            self.inform(format!("Saved {} to {}", job.name, path.display()));
            for warning in done.warnings {
                self.reject(warning);
            }
            return;
        }
        let Some(info) = done.loaded.info.clone() else {
            return self.reject("the render has no file".to_owned());
        };
        self.insert_loaded(&done.loaded);
        let registered = self.apply_command(Command::RegisterAsset {
            hash: info.hash.clone(),
            meta: AssetMeta {
                channels: info.channels,
                sample_rate: info.sample_rate,
                frames: info.frames,
                original_name: info.original_name.clone(),
            },
        });
        if registered.is_err() {
            return;
        }
        // The render of a frozen track keeps the chain's delay in front: the audio proper starts
        // at that offset (`Frozen::latency`); every other render is the audio proper.
        let audio = AudioClipContent::new(info.hash, done.latency);
        let tail = (done.tail_frames > 0).then(|| {
            format!(
                " with {:.1} s of tail",
                done.tail_frames as f64 / f64::from(self.doc().sample_rate)
            )
        });
        match job.kind {
            Kind::Freeze => {
                let effects = track_chain(self.doc(), &self.registry, &device)
                    .map(|c| c.effects[..job.request.effects.min(c.effects.len())].to_vec())
                    .unwrap_or_default();
                let applied = self.apply_command(Command::Song(SongCommand::FreezeTrack {
                    device,
                    frozen: Frozen {
                        start: done.start,
                        length: done.length,
                        audio,
                        effects,
                        strip: job.request.strip,
                    },
                }));
                if applied.is_ok() {
                    self.reject(format!("Froze {}{}", job.name, tail.unwrap_or_default()));
                }
            }
            Kind::Refreeze => {
                let effects = self
                    .doc()
                    .song
                    .track(&device)
                    .and_then(|t| t.frozen.as_ref())
                    .map(|f| f.effects.clone())
                    .unwrap_or_default();
                let applied = self.apply_command_as(
                    Command::Song(SongCommand::RefreezeTrack {
                        device,
                        frozen: Frozen {
                            start: done.start,
                            length: done.length,
                            audio,
                            effects,
                            strip: job.request.strip,
                        },
                    }),
                    EditMode::joined(fold),
                );
                if auto {
                    self.audio.freeze.fold =
                        (fold && applied.is_ok()).then(|| self.document.revision());
                }
                if applied.is_ok() {
                    self.inform(format!(
                        "Rendered {} again{}",
                        job.name,
                        tail.unwrap_or_default()
                    ));
                }
            }
            Kind::Loop { clip } => {
                let applied = self.apply_command(Command::Workflow(WorkflowCommand::RenderLoop {
                    id: clip,
                    audio,
                }));
                if applied.is_ok() {
                    self.reject(format!("Converted the loop of {} to one clip", job.name));
                }
            }
            Kind::FlattenComp { group } => {
                let applied =
                    self.apply_command(Command::Song(SongCommand::FlattenComp { group, audio }));
                if applied.is_ok() {
                    self.inform(format!("Rendered the comp of {} to one file", job.name));
                }
            }
            Kind::Join { clips } => {
                let count = clips.len();
                let applied = self.apply_command(Command::Workflow(WorkflowCommand::RenderJoin {
                    ids: clips,
                    audio,
                }));
                if applied.is_ok() {
                    self.reject(format!(
                        "Joined {count} clips of {} by rendering them",
                        job.name
                    ));
                }
            }
            Kind::Rumble {
                options, params, ..
            } => {
                let applied = self.apply_command(Command::Workflow(WorkflowCommand::AddRumble {
                    kick: device,
                    start: done.start,
                    length: done.length,
                    audio,
                    name: None,
                    options,
                }));
                if applied.is_ok() {
                    if let Some(id) = self.document.last_clip_id() {
                        self.arrangement.set_selected_clips(&[id]);
                    }
                    let how = match params.mode {
                        atomik_dsp::rumble::RumbleMode::TailRepeat => "tail repeat".to_owned(),
                        atomik_dsp::rumble::RumbleMode::Reverb => {
                            format!("reverb, decay {:.1} s", params.decay)
                        }
                    };
                    self.inform(format!(
                        "Rumble from {} ({how}) on a new track, ducked by the kick and low-passed",
                        job.name
                    ));
                }
            }
            Kind::ReverseReverb { seconds, .. } => {
                let applied = self.apply_command(Command::Song(SongCommand::AddRenderedTrack {
                    name: Some(format!("{} (reverse reverb)", job.name)),
                    after: Some(device),
                    start: done.start,
                    length: done.length,
                    audio,
                    mute: Vec::new(),
                }));
                if applied.is_ok() {
                    if let Some(id) = self.document.last_clip_id() {
                        self.arrangement.set_selected_clips(&[id]);
                    }
                    self.inform(format!(
                        "Printed a reverse reverb of {} ({seconds} s) on a new track,                          ending where the source starts",
                        job.name
                    ));
                }
            }
            Kind::Riser {
                seconds,
                anchor,
                bars,
            } => {
                let applied = self.apply_command(Command::Song(SongCommand::AddRenderedTrack {
                    name: Some(format!("{} (riser)", job.name)),
                    after: Some(device),
                    start: done.start,
                    length: done.length,
                    audio,
                    mute: Vec::new(),
                }));
                if applied.is_ok() {
                    if let Some(id) = self.document.last_clip_id() {
                        self.arrangement.set_selected_clips(&[id]);
                    }
                    self.transition_done(
                        anchor,
                        atomik_model::transition::TransitionKind::Riser,
                        &format!(
                            "Printed a riser from {} ({bars} {}, {seconds:.1} s) on a new track, \
                             rising into bar {}",
                            job.name,
                            if bars == 1 { "bar" } else { "bars" },
                            self.transition_bar(anchor),
                        ),
                    );
                }
            }
            Kind::Impact { decay, at } => {
                let applied = self.apply_command(Command::Song(SongCommand::AddRenderedTrack {
                    name: Some(format!("{} (impact)", job.name)),
                    after: Some(device),
                    start: done.start,
                    length: done.length,
                    audio,
                    mute: Vec::new(),
                }));
                if applied.is_ok() {
                    if let Some(id) = self.document.last_clip_id() {
                        self.arrangement.set_selected_clips(&[id]);
                    }
                    self.transition_done(
                        at,
                        atomik_model::transition::TransitionKind::Impact,
                        &format!(
                            "Printed an impact from {} (saturated, {decay:.0} s reverb) on a new \
                             track, landing on bar {}",
                            job.name,
                            self.transition_bar(at),
                        ),
                    );
                }
            }
            Kind::ClipFile { .. } => {}
            Kind::ClipSample { sampler } => {
                self.finish_clip_sample(
                    sampler,
                    &job.name,
                    (&audio.asset, info.original_name.clone(), info.frames),
                );
            }
            Kind::Bounce { mute, dry } => {
                let applied = self.apply_command(Command::Song(SongCommand::AddRenderedTrack {
                    name: Some(format!(
                        "{} ({})",
                        job.name,
                        if dry { "dry bounce" } else { "bounce" }
                    )),
                    after: Some(device),
                    start: done.start,
                    length: done.length,
                    audio,
                    mute,
                }));
                if applied.is_ok() {
                    if let Some(id) = self.document.last_clip_id() {
                        self.arrangement.set_selected_clips(&[id]);
                    }
                    self.inform(format!(
                        "Bounced {} to a new track{}",
                        job.name,
                        tail.unwrap_or_default()
                    ));
                }
            }
        }
        for warning in done.warnings {
            self.reject(warning);
        }
    }
}

#[path = "app_core_channels.rs"]
mod channels;

#[path = "app_core_rumble.rs"]
mod rumble;

#[path = "app_core_transition.rs"]
mod transition;
