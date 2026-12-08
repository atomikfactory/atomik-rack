//! Inline requests on the app core: what a click on the song asks the assistant.
//!
//! [`AppCore::assist_inline`] resolves the target at the click (to aliases and bars, never raw keys)
//! and builds the request: the preset's fixed words with the target, the context lines and the
//! anchor ([`crate::assist::inline`]). The agent loop is the shell's, so the request is started
//! by [`AssistAgent::start`](crate::assist::agent::AssistAgent::start) with that value inside its
//! [`StartRequest`](crate::assist::agent::StartRequest): the same gate, consent, limits and send
//! log as a message of the pane. Once the request has an id the core remembers its ask, target
//! and anchor ([`AppCore::assist_inline_begin`]); every proposal the request drafts carries them
//! ([`ProposalEntry::inline`](crate::assist::ProposalEntry)), and the answer is found by the
//! request ([`AppCore::assist_inline_context`]).

use super::*;
use crate::assist::inline::{self, InlineAnchor, InlineAsk, InlineContext, InlineRequest};
use crate::assist::tools::AssistHost;
use crate::assist::{InlinePreset, InlineTarget};
use atomik_ui::ContextTarget;

impl<S: EngineSink> AppCore<S> {
    /// The presets that make sense for `target` (empty when it is no longer in the song).
    pub fn assist_inline_presets(&mut self, target: &InlineTarget) -> Vec<InlinePreset> {
        AssistHost::sync_aliases(self);
        inline::which_presets(self.document.doc(), &self.assist.aliases, target)
    }

    /// The request of an inline ask: resolves `target` now and builds the words of the turn.
    /// Nothing is sent and nothing starts; the song does not change.
    ///
    /// # Errors
    /// A sentence: the target is gone, the preset does not fit it, or a typed line is empty.
    pub fn assist_inline(
        &mut self,
        target: &InlineTarget,
        ask: InlineAsk,
        anchor: InlineAnchor,
    ) -> Result<InlineRequest, String> {
        AssistHost::sync_aliases(self);
        inline::build(
            self.document.doc(),
            &self.assist.aliases,
            target,
            ask,
            anchor,
        )
    }

    /// Records the ask, target and anchor of the request `request` that just began (and marks
    /// it read-only when it only explains).
    pub fn assist_inline_begin(&mut self, request: &str, inline: &InlineRequest) {
        self.assist.inline.insert(
            request.to_owned(),
            InlineContext {
                request: request.to_owned(),
                ask: inline.ask.clone(),
                target: inline.target.clone(),
                anchor: inline.anchor,
            },
        );
        if let Some(run) = self.assist.run.as_mut()
            && run.id == request
        {
            run.explain_only = inline.explains_only();
        }
    }

    /// The inline context of request `request` (`None` for a request of the pane).
    pub fn assist_inline_context(&self, request: &str) -> Option<&InlineContext> {
        self.assist.inline.get(request)
    }

    /// Where the card of proposal `id` appears: the anchor of the inline request that drafted it.
    pub fn assist_proposal_anchor(&self, id: &str) -> Option<InlineAnchor> {
        self.assist
            .proposal(id)
            .and_then(|e| e.inline.as_ref())
            .map(|c| c.anchor)
    }

    /// What a right-click on `target` (a kind of context menu) asks about, from what the views
    /// have selected: the clip or clips, the track, the device, the notes, or the empty stretch of
    /// a lane. `None` when the menu has no such thing (or nothing is selected).
    pub fn assist_inline_target(&mut self, target: ContextTarget) -> Option<InlineTarget> {
        match target {
            ContextTarget::Clip => {
                let ids = self.arrangement.selected_clips();
                match ids.as_slice() {
                    [] => None,
                    [one] => Some(InlineTarget::Clip(*one)),
                    _ => Some(InlineTarget::Clips(ids)),
                }
            }
            ContextTarget::TrackHeader => self
                .arrangement
                .selected_track()
                .cloned()
                .or_else(|| self.arrangement.selected_tracks().into_iter().next())
                .map(InlineTarget::Track),
            ContextTarget::Device => self.view.selected_path().map(InlineTarget::Device),
            ContextTarget::Notes => self.assist_notes_target(),
            ContextTarget::Lane => self.assist_lane_target(),
            _ => None,
        }
    }

    /// The target of the keyboard command "Ask Assistant about the selection": the notes of the
    /// piano roll when it has the keys, the device of the rack when that has them, else what the
    /// arrangement has selected (a clip, a time range, a track).
    pub fn assist_selection_target(
        &mut self,
        piano_roll: bool,
        rack: bool,
    ) -> Option<InlineTarget> {
        if piano_roll && let Some(t) = self.assist_inline_target(ContextTarget::Notes) {
            return Some(t);
        }
        if rack && let Some(t) = self.assist_inline_target(ContextTarget::Device) {
            return Some(t);
        }
        if let Some(t) = self.assist_inline_target(ContextTarget::Clip) {
            return Some(t);
        }
        if let Some((device, _, start, end)) = self.arrangement.lane_range() {
            return self.assist_range_target(&device, start, end - 1);
        }
        self.assist_inline_target(ContextTarget::TrackHeader)
    }

    /// The selected notes of the open clip as a range of beats, or the whole clip when no note is
    /// selected.
    fn assist_notes_target(&self) -> Option<InlineTarget> {
        let clip = self.piano_roll.clip()?;
        let notes = self.piano_roll.notes();
        let picked = self.piano_roll.selected_notes();
        let chosen: Vec<&atomik_model::Note> =
            picked.iter().filter_map(|i| notes.get(*i)).collect();
        if chosen.is_empty() {
            return Some(InlineTarget::Clip(clip));
        }
        let ppq = atomik_core::PPQ as f64;
        let from = chosen.iter().map(|n| n.tick).min()?;
        let to = chosen.iter().map(|n| n.tick + n.length).max()?;
        Some(InlineTarget::Notes {
            clip,
            from_beat: from as f64 / ppq,
            to_beat: to as f64 / ppq,
        })
    }

    /// The empty stretch a right-click on a lane asks about: the selected time range when the
    /// click is inside it, else the bars from the click to the next clip of the track (at most
    /// eight, four when nothing follows).
    fn assist_lane_target(&mut self) -> Option<InlineTarget> {
        let (device, tick) = self.arrangement.lane_click()?;
        if let Some((d, _, start, end)) = self.arrangement.lane_range()
            && d == device
            && (start..end).contains(&tick)
        {
            return self.assist_range_target(&device, start, end - 1);
        }
        let doc = self.document.doc();
        let table = doc.song.meter_table();
        let map = table.map();
        let from = map.bar_at(tick);
        let next = doc
            .song
            .tracks
            .iter()
            .find(|t| t.device == device)?
            .lanes
            .iter()
            .flat_map(|l| l.clips.iter())
            .map(|c| c.start)
            .filter(|s| *s > tick)
            .min();
        let to = match next {
            Some(start) => map.bar_at(start - 1).min(from + 7),
            None => from + 3,
        }
        .max(from);
        Some(InlineTarget::Range {
            track: device,
            from_bar: from,
            to_bar: to,
        })
    }

    /// The bars of the song ticks `first..=last` on a track as a range target.
    fn assist_range_target(
        &self,
        device: &DeviceKey,
        first: i64,
        last: i64,
    ) -> Option<InlineTarget> {
        let table = self.document.doc().song.meter_table();
        let map = table.map();
        Some(InlineTarget::Range {
            track: device.clone(),
            from_bar: map.bar_at(first.max(0)),
            to_bar: map.bar_at(last.max(first).max(0)),
        })
    }

    /// What the prompt box shows as the target chip, in the language of the interface ("clip c4",
    /// "bars 9-16 on Bass"): the aliases the model is given, and the names the user gave.
    pub fn assist_inline_chip(&mut self, target: &InlineTarget) -> String {
        use atomik_ui::i18n::{t, tf, tn};
        AssistHost::sync_aliases(self);
        let doc = self.document.doc();
        let aliases = &self.assist.aliases;
        let name_of = |key: &DeviceKey| -> String {
            doc.device(key)
                .map(|d| d.name.clone())
                .filter(|n| !n.trim().is_empty())
                .or_else(|| aliases.track_alias(key))
                .unwrap_or_default()
        };
        let beat = |b: f64| {
            format!("{:.2}", b + 1.0)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        };
        match target {
            InlineTarget::Clip(id) => tf(
                "clip {name}",
                &[("name", &aliases.clip_alias(*id).unwrap_or_default())],
            ),
            InlineTarget::Clips(ids) => tn(ids.len() as u64, "{n} clip", "{n} clips"),
            InlineTarget::Track(k) => tf("track {name}", &[("name", &name_of(k))]),
            InlineTarget::Device(k) => tf("device {name}", &[("name", &name_of(k))]),
            InlineTarget::Notes {
                clip,
                from_beat,
                to_beat,
            } => tf(
                "notes of {clip}, beats {from}-{to}",
                &[
                    ("clip", &aliases.clip_alias(*clip).unwrap_or_default()),
                    ("from", &beat(*from_beat)),
                    ("to", &beat(*to_beat)),
                ],
            ),
            InlineTarget::Range {
                track,
                from_bar,
                to_bar,
            } => tf(
                if from_bar == to_bar {
                    "bar {from} on {track}"
                } else {
                    "bars {from}-{to} on {track}"
                },
                &[
                    ("from", &from_bar.to_string()),
                    ("to", &to_bar.to_string()),
                    ("track", &name_of(track)),
                ],
            ),
            InlineTarget::Arrangement => t("the arrangement").to_owned(),
        }
    }
}
