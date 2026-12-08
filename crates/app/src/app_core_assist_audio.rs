//! Audio per request on the app core: what a request with "Include audio" switched on would send
//! ([`AppCore::assist_audio_plan`]) and the worker that renders it ([`AppCore::assist_audio_start`]).
//!
//! The range is the loop while the loop chip is on, else the time selected on the arrangement,
//! else the song from the bar the playhead is in; never more than
//! [`crate::assist::audio::MAX_SECONDS`] seconds. The strips are those selected in the mixer
//! while the selection chip is on, else the master. Nothing here changes the song, and nothing is
//! sent: the plan only says what would be.

use super::*;
use crate::assist::audio::{AttachKind, AudioPlan, MAX_SECONDS};
use crate::assist_audio_worker::{self, AudioJob, Work};
use crate::freeze_worker::PluginEnv;
use atomik_render::export::ExportSpan;

impl<S: EngineSink> AppCore<S> {
    /// What a request with audio would render now.
    ///
    /// `use_loop` says the loop chip is on, `use_selection` that the selection chip is.
    ///
    /// # Errors
    /// A sentence for the user: there is nothing to render in the range.
    pub fn assist_audio_plan(
        &self,
        kind: AttachKind,
        use_loop: bool,
        use_selection: bool,
    ) -> Result<AudioPlan, String> {
        let doc = self.doc();
        let song = &doc.song;
        let rate = doc.sample_rate;
        let table = atomik_core::MeterTable::new(&song.meter)
            .map_err(|_| "There is nothing to render in that range".to_owned())?;
        let map = table.map();
        let looped = use_loop && song.loop_enabled && song.loop_range.1 > song.loop_range.0;
        let (start, mut end) = if looped {
            song.loop_range
        } else if let Some(selected) = self.export_selection() {
            selected
        } else {
            let from = map.bar_start(map.bar_at(self.position()));
            let to = song.end_tick();
            if to > from { (from, to) } else { (0, to) }
        };
        let clock = song.frame_clock(rate);
        let first = clock.at(start);
        let limit = first + (MAX_SECONDS * f64::from(rate)) as u64;
        if clock.at(end) > limit {
            end = clock.tick_at(limit);
        }
        let last = clock.at(end);
        if last <= first {
            return Err("There is nothing to render in that range".to_owned());
        }
        let from_bar = map.bar_at(start);
        let to_bar = map.bar_at((end - 1).max(start)).max(from_bar);
        let (strips, strip_names) = if use_selection {
            let all = atomik_model::stem_sources(doc, &self.registry);
            let chosen: Vec<_> = self
                .console
                .selected_strips()
                .into_iter()
                .filter_map(|key| all.iter().find(|s| s.key == key))
                .collect();
            (
                chosen.iter().map(|s| s.key.clone()).collect(),
                chosen.iter().map(|s| s.name.clone()).collect(),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        Ok(AudioPlan {
            kind,
            span: ExportSpan::Range(start, end),
            from_bar,
            to_bar,
            seconds: (last - first) as f64 / f64::from(rate.max(1)),
            strips,
            strip_names,
        })
    }

    /// Starts the render of `plan` on a worker, on a copy of the song as it is now.
    ///
    /// # Errors
    /// The worker thread could not start.
    pub fn assist_audio_start(&self, plan: AudioPlan) -> Result<AudioJob, String> {
        assist_audio_worker::spawn(Work {
            doc: self.doc().clone(),
            plan,
            bundle_root: self.bundle_root().map(Path::to_path_buf),
            plugins: PluginEnv {
                cache: self.plugins.cache.clone(),
                settings: self.plugins.settings.clone(),
                isolation: self.plugins.freeze_isolation.clone(),
            },
        })
        .map_err(|e| format!("The audio render could not start: {e}"))
    }
}
