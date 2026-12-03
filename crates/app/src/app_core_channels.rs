//! Bounce Channels to Tracks in the app core: the selected mixer strips rendered to audio, each
//! onto a new audio track.
//!
//! **Mixer > Bounce Channels to Tracks** (`mixer.bounce_channels`) takes the channels and buses
//! selected in the mixer and renders each one over the whole song (plus the tail while the freeze
//! tail is on) into a clip on a **new audio track**, right after the strip's own track (a bus has
//! none: its track goes to the end). Three commands pick the signal that is taken:
//!
//! * `mixer.bounce_channels`: the strip as it sounds, after its fader and pan (and, for a bus,
//!   after its fader);
//! * `mixer.bounce_channels_pre_fader`: everything the strip does except the fader and the pan:
//!   its inserts, dynamics, EQ, parallel compressor and width are applied (channels only);
//! * `mixer.bounce_channels_dry`: the strip's source before the strip, with no insert, fader,
//!   pan or send (channels whose source is a track only).
//!
//! The render is the one of the stems export ([`atomik_render::stems`]): one deterministic pass
//! of the engine that plays the song, a tap on each strip, every strip delayed to where the
//! master has it. The bytes of a bounced strip are therefore those of the same stem, at every
//! block size and with the plugin sandbox on or off. It runs on its own worker thread
//! ([`crate::channels_worker`]) with progress in the status line and **Cancel Freeze** to stop
//! it; the song keeps playing meanwhile. A strip that makes no sound is left out and said so. All
//! the new tracks are one undo step. Each new clip carries +3.01 dB of clip gain, which cancels the
//! constant-power centre pan of its new channel, so a new track plays at the level of its stem.
//! With **Mute Originals** on (`mixer.bounce_channels_mute`, on by default, kept for the session
//! like the freeze tail) the bounced strips are muted in that same step, so the song sounds the
//! same right after and one undo brings the originals back; a strip that was muted already is
//! left alone. A render that is asked for is thrown away if the tempo or the meter changed while
//! it ran (the clips would not fit the song any more).

use super::*;
use atomik_render::export::ExportSpan;
use atomik_render::stems::{StemRequest, StemStrip};

/// The clip gain of a bounced track: the new track's own channel pans it at the centre with a
/// constant-power law (-3.01 dB per side), so the clip is raised by the same amount and the new
/// track plays at the level of the stem it holds (20 log10 of the square root of two).
const CENTRE_PAN_COMPENSATION_DB: f32 = 3.0103;

/// A bounce of mixer channels that runs.
pub(super) struct ChannelsRun {
    pub(super) job: u64,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) progress: Arc<AtomicU32>,
    count: usize,
    strip: StemStrip,
    /// Mute the bounced strips with the new tracks (the choice made when the bounce started).
    mute_originals: bool,
    /// The tempo and the meter the render was made at.
    print: (Vec<TempoEvent>, Vec<MeterEvent>),
}

/// How a bounce says its signal in a track name and a message.
fn label(strip: StemStrip) -> &'static str {
    match strip {
        StemStrip::Full => "bounce",
        StemStrip::PreFader => "bounce before fader",
        StemStrip::Dry => "dry bounce",
    }
}

/// Where in the strip the signal is not available, in a message.
fn missing_phrase(strip: StemStrip) -> &'static str {
    match strip {
        StemStrip::Full => "as it sounds",
        StemStrip::PreFader => "before its fader (only a channel has that signal)",
        StemStrip::Dry => "before its inserts (only a channel with a source has that signal)",
    }
}

impl<S: EngineSink> AppCore<S> {
    /// The status-bar text of a running channel bounce: "Bouncing 3 channels 37%".
    pub(super) fn channels_progress(&self) -> Option<String> {
        let run = self.audio.freeze.channels.as_ref()?;
        let fraction = f32::from_bits(run.progress.load(Ordering::Relaxed));
        let percent = (fraction.clamp(0.0, 1.0) * 100.0).round() as u32;
        Some(format!(
            "Bouncing {} channel{} {percent}%",
            run.count,
            if run.count == 1 { "" } else { "s" }
        ))
    }

    /// Whether Bounce Channels to Tracks works now: strips are selected in the mixer and no
    /// render runs.
    pub fn can_bounce_channels(&self) -> bool {
        !self.freeze_busy() && !self.console.selected_strips().is_empty()
    }

    /// Whether Bounce Channels to Tracks mutes the bounced strips (the item is checked).
    pub fn bounce_mutes_originals(&self) -> bool {
        self.audio.freeze.mute_channels
    }

    /// Switches **Mute Originals** of Bounce Channels to Tracks (see the module docs).
    pub fn toggle_bounce_mutes_originals(&mut self) {
        self.audio.freeze.mute_channels = !self.audio.freeze.mute_channels;
    }

    /// Renders the strips selected in the mixer to new audio tracks (see the module docs).
    pub fn bounce_channels(&mut self, strip: StemStrip) {
        if self.audio.freeze.channels.is_some() {
            return self.reject("Channels are already being bounced: cancel that first".to_owned());
        }
        let selected = self.console.selected_strips();
        if selected.is_empty() {
            return self.reject("Select the mixer channels to bounce".to_owned());
        }
        let all = atomik_model::stem_sources(self.doc(), &self.registry);
        let mut sources = Vec::new();
        let mut skipped = Vec::new();
        for key in &selected {
            match all.iter().find(|s| &s.key == key) {
                Some(s) if strip.tap(s).is_some() => sources.push(s.clone()),
                Some(s) => skipped.push(format!(
                    "{} cannot be bounced {}",
                    s.name,
                    missing_phrase(strip)
                )),
                None => {}
            }
        }
        if sources.is_empty() {
            return self.reject(if skipped.is_empty() {
                "Select the mixer channels to bounce".to_owned()
            } else {
                skipped.join(" \u{b7} ")
            });
        }
        let names: Vec<String> = sources
            .iter()
            .map(|s| {
                format!(
                    "{} ({}).wav",
                    atomik_model::safe_file_name(&s.name),
                    label(strip)
                )
            })
            .collect();
        let bundle = match self.import_bundle() {
            Ok(b) => b,
            Err(e) => return self.reject(e),
        };
        let doc = self.doc().clone();
        let print = (doc.song.tempo.clone(), doc.song.meter.clone());
        let count = sources.len();
        let work = crate::channels_worker::Work {
            doc,
            request: StemRequest {
                span: ExportSpan::Song,
                tail_seconds: self.tail_seconds(),
                strip,
                sources,
            },
            bundle,
            rule: self.stream_rule(),
            names,
            plugins: PluginEnv {
                cache: self.plugins.cache.clone(),
                settings: self.plugins.settings.clone(),
                isolation: self.plugins.freeze_isolation.clone(),
            },
        };
        let job = self.next_freeze_job();
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let started = crate::channels_worker::spawn(
            self.audio.tx.clone(),
            (self.audio.generation, job),
            (work, self.ara_live()),
            (Arc::clone(&cancel), Arc::clone(&progress)),
        );
        match started {
            Ok(()) => {
                self.audio.pending += 1;
                self.audio.freeze.channels = Some(ChannelsRun {
                    job,
                    cancel,
                    progress,
                    count,
                    strip,
                    mute_originals: self.audio.freeze.mute_channels,
                    print,
                });
                if !skipped.is_empty() {
                    self.reject(skipped.join(" \u{b7} "));
                }
            }
            Err(e) => self.reject(format!("cannot start the render: {e}")),
        }
    }

    /// The worker answered (or failed, or was stopped).
    pub(in super::super) fn apply_bounced(
        &mut self,
        job: u64,
        result: Result<Option<crate::channels_worker::Done>, String>,
    ) {
        let Some(run) = self.audio.freeze.channels.take_if(|r| r.job == job) else {
            return;
        };
        match result {
            Err(e) => self.reject(format!("Bounce of channels failed: {e}")),
            Ok(None) => self.reject("Bounce of channels cancelled".to_owned()),
            Ok(Some(done)) => self.finish_channels(&run, done),
        }
        self.start_next_job();
    }

    /// Registers the renders and adds their tracks, all in one undo step.
    fn finish_channels(&mut self, run: &ChannelsRun, done: crate::channels_worker::Done) {
        let doc = self.doc();
        if (&doc.song.tempo, &doc.song.meter) != (&run.print.0, &run.print.1) {
            return self.reject(
                "The tempo or the meter changed while the channels were rendered: nothing was \
                 added, bounce them again"
                    .to_owned(),
            );
        }
        let mut silent = Vec::new();
        let mut added = 0usize;
        let mut bounced = Vec::new();
        for item in done.items {
            let Some(loaded) = item.loaded else {
                silent.push(item.source.name.clone());
                continue;
            };
            let Some(info) = loaded.info.clone() else {
                return self.reject("the render has no file".to_owned());
            };
            self.insert_loaded(&loaded);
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
            // The new track goes after the strip's own track, when the strip plays one.
            let after = self
                .doc()
                .console
                .channels
                .iter()
                .find(|c| c.channel == item.source.key)
                .and_then(|c| c.source.clone())
                .filter(|d| self.doc().song.track(d).is_some());
            self.join_next = added > 0;
            let applied = self.apply_command(Command::Song(SongCommand::AddRenderedTrack {
                name: Some(format!("{} ({})", item.source.name, label(run.strip))),
                after,
                start: 0,
                length: item.length,
                audio: {
                    let mut audio = AudioClipContent::new(info.hash, 0);
                    audio.gain_db = CENTRE_PAN_COMPENSATION_DB;
                    audio
                },
                mute: Vec::new(),
            }));
            self.join_next = false;
            if applied.is_err() {
                return;
            }
            bounced.push(item.source.key.clone());
            added += 1;
        }
        // The originals go quiet in the same undo step, so the song sounds the same.
        let mut muted = 0usize;
        if run.mute_originals {
            for key in &bounced {
                let Some(r) = self.resolve_param(key, "mute") else {
                    continue;
                };
                if self.target_value(&r).is_some_and(|v| v >= 0.5) {
                    continue;
                }
                self.join_next = true;
                self.set_resolved(&r, 1.0, None);
                self.join_next = false;
                muted += 1;
            }
        }
        if added > 0 {
            if let Some(id) = self.document.last_clip_id() {
                self.arrangement.set_selected_clips(&[id]);
            }
            let tail = (done.tail_frames > 0).then(|| {
                format!(
                    " with {:.1} s of tail",
                    done.tail_frames as f64 / f64::from(self.doc().sample_rate)
                )
            });
            self.reject(format!(
                "Bounced {added} channel{} to new tracks{}{}",
                if added == 1 { "" } else { "s" },
                tail.unwrap_or_default(),
                if muted > 0 { ", originals muted" } else { "" }
            ));
        }
        if !silent.is_empty() {
            self.reject(format!("Nothing to bounce, silent: {}", silent.join(", ")));
        }
        for warning in done.warnings {
            self.reject(warning);
        }
    }
}
