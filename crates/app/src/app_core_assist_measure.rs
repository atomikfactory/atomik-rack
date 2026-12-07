//! `measure_proposal` on the app core: renders the song before and after a proposal, on a worker,
//! and keeps the numbers (see [`crate::assist::measure`]).
//!
//! [`AppCore::assist_start_measure`] compiles the proposal's items on a copy of the song (the
//! song as the proposals see it, never the live document), picks the strips the items touch and
//! starts the worker ([`crate::measure_worker`]) on the two copies. The interface thread never
//! renders. When the worker is done [`AppCore::poll_background`] applies the result: the numbers
//! go on the proposal ([`crate::assist::ProposalEntry::measured`], which the card shows) and the
//! text for the model waits under the ticket the start returned
//! ([`AppCore::assist_measure_result`]). Nothing here changes the document.

use super::*;
use crate::assist::measure::{
    Deltas, MAX_SECONDS, MAX_STRIPS, MeasureQuery, StripId, Subject, deltas,
};
use crate::assist::{ProposalItem, clean, closure};
use crate::measure_worker::{self, Outcome, Work};
use atomik_model::{RackDoc, StemKind, StemSource, insert_owner, stem_sources};
use atomik_render::export::ExportSpan;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

/// The measurements that may run at once (each renders two copies of the song).
const MAX_RUNNING: usize = 2;

/// The strips of `doc` the compiled `touches` reach: the channel of a touched track, a touched
/// device that is a strip, and the strip a touched device sits on.
fn touched_strips(
    doc: &RackDoc,
    registry: &atomik_device_sdk::Registry,
    touches: &atomik_model::assist_compile::Touches,
) -> BTreeSet<DeviceKey> {
    let strips: Vec<StemSource> = stem_sources(doc, registry);
    let mut out = BTreeSet::new();
    for track in &touches.tracks {
        if let Some(c) = doc.console.channel_of(track) {
            out.insert(c.channel.clone());
        }
    }
    for device in &touches.devices {
        if strips.iter().any(|s| &s.key == device) {
            out.insert(device.clone());
        } else if let Some(owner) = insert_owner(doc, registry, device) {
            out.insert(owner);
        }
    }
    out
}

impl<S: EngineSink> AppCore<S> {
    /// Starts the offline before and after of proposal `query.proposal` over its range of bars on
    /// a worker, and returns the ticket the answer will be under
    /// ([`AppCore::assist_measure_result`]). The items are applied on a copy: the song, the
    /// proposal's state and the undo history do not change.
    ///
    /// # Errors
    /// A sentence for the model: no such proposal, it is in the song already, it no longer
    /// applies, the range is too long, or two measurements already run.
    pub fn assist_start_measure(&mut self, query: MeasureQuery) -> Result<u64, String> {
        let (base, _) = self.assist_base();
        self.assist.aliases.sync(base.doc());
        let id = &query.proposal;
        let entry = self
            .assist
            .proposal(id)
            .ok_or_else(|| format!("there is no proposal `{id}`"))?;
        if entry.status == crate::assist::Status::Accepted {
            return Err(format!(
                "`{id}` is in the song already: measure a proposal before the user accepts it"
            ));
        }
        let chosen = match &query.items {
            Some(c) => closure(&entry.proposal.items, c)?,
            None => entry.proposal.items.iter().map(|i| i.id.clone()).collect(),
        };
        let todo: Vec<String> = chosen
            .into_iter()
            .filter(|i| !entry.applied.contains(i))
            .collect();
        if todo.is_empty() {
            return Err(format!(
                "every chosen item of `{id}` is in the song already"
            ));
        }
        if self.assist.measure.running.len() >= MAX_RUNNING {
            return Err(
                "two measurements are still running: wait for their results before asking for another"
                    .to_owned(),
            );
        }
        let list: Vec<&ProposalItem> = entry
            .proposal
            .items
            .iter()
            .filter(|i| todo.contains(&i.id))
            .collect();
        let built = self
            .assist_compile(&base, &list, entry.refs.clone())
            .map_err(|e| {
                format!(
                    "`{id}` no longer applies to the song as it is ({e}): revise it or draft it again"
                )
            })?;
        let before = base.doc();
        let after = built.after.doc();
        // The range, in ticks of the song as it is.
        let table = before.song.meter_table();
        let map = table.map();
        let (start, end) = (
            map.bar_start(query.from_bar),
            map.bar_start(query.to_bar.saturating_add(1)),
        );
        let rate = before.sample_rate;
        let seconds = (before.song.frame_at(end, rate) as f64
            - before.song.frame_at(start, rate) as f64)
            / f64::from(rate.max(1));
        if seconds > MAX_SECONDS {
            let per_bar = seconds / f64::from(query.to_bar - query.from_bar + 1);
            return Err(format!(
                "bars {}-{} are {seconds:.0} seconds: measure at most {MAX_SECONDS:.0} seconds (about {} bars here)",
                query.from_bar,
                query.to_bar,
                (MAX_SECONDS / per_bar.max(0.001)).floor()
            ));
        }
        if seconds <= 0.0 {
            return Err("the range is empty".to_owned());
        }
        // The strips the items touch, in the console order of the song after them, then of the
        // song as it is (a strip the items remove).
        let touched = &built.compiled.touches;
        let mut keys = touched_strips(after, &self.registry, touched);
        keys.extend(touched_strips(before, &self.registry, touched));
        let mut sources: Vec<StemSource> = Vec::new();
        let mut labels: BTreeMap<DeviceKey, String> = BTreeMap::new();
        for doc in [after, before] {
            for s in stem_sources(doc, &self.registry) {
                labels
                    .entry(s.key.clone())
                    .or_insert_with(|| self.assist_strip_label(doc, &s));
                if keys.contains(&s.key) && !sources.iter().any(|o| o.key == s.key) {
                    sources.push(s);
                }
            }
        }
        let left_out = sources.len().saturating_sub(MAX_STRIPS);
        sources.truncate(MAX_STRIPS);
        let strips: Vec<StripId> = sources
            .iter()
            .map(|s| StripId {
                key: s.key.clone(),
                label: labels.get(&s.key).cloned().unwrap_or_default(),
                name: s.name.clone(),
            })
            .collect();
        let channels: Vec<DeviceKey> = sources
            .iter()
            .filter(|s| s.kind == StemKind::Channel)
            .map(|s| s.key.clone())
            .collect();
        let masking: Vec<DeviceKey> = if channels.is_empty() {
            Vec::new()
        } else {
            let mut all: Vec<DeviceKey> = Vec::new();
            for doc in [after, before] {
                for c in &doc.console.channels {
                    if !all.contains(&c.channel) {
                        all.push(c.channel.clone());
                    }
                }
            }
            all.truncate(atomik_dsp::masking::MAX_TRACKS);
            all
        };
        let subject = Subject {
            proposal: query.proposal.clone(),
            items: todo,
            from_bar: query.from_bar,
            to_bar: query.to_bar,
            strips: strips.clone(),
            strips_left_out: left_out,
            channels,
            labels,
            stand_ins: before.plugin_devices().len(),
        };
        let work = Work {
            before: before.clone(),
            after: after.clone(),
            span: ExportSpan::Range(start, end),
            bundle_root: self.bundle_root().map(Path::to_path_buf),
            strips: strips.iter().map(|s| s.key.clone()).collect(),
            masking,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let job = self.assist.measure.next;
        self.assist.measure.next += 1;
        measure_worker::spawn(
            self.audio.tx.clone(),
            (self.audio.generation, job),
            work,
            Arc::clone(&cancel),
        )
        .map_err(|e| format!("cannot start the measurement: {e}"))?;
        self.audio.pending += 1;
        self.assist
            .measure
            .running
            .insert(job, crate::assist::RunningMeasure { cancel, subject });
        Ok(job)
    }

    /// The name the model knows strip `s` of `doc` by: the alias of its track, else of its
    /// device, else its name.
    fn assist_strip_label(&self, doc: &RackDoc, s: &StemSource) -> String {
        let aliases = &self.assist.aliases;
        let alias = match s.kind {
            StemKind::Master => Some("master".to_owned()),
            StemKind::Channel => doc
                .console
                .channels
                .iter()
                .find(|c| c.channel == s.key)
                .and_then(|c| c.source.as_ref())
                .and_then(|src| aliases.track_alias(src))
                .or_else(|| aliases.device_alias(&s.key)),
            _ => aliases.device_alias(&s.key),
        };
        alias.unwrap_or_else(|| clean(&s.name, 24))
    }

    /// The answer of measurement `ticket`, once, when it is ready: the text for the model, or the
    /// sentence of the error. `None` while the worker is still at it (or the ticket is unknown or
    /// was taken).
    pub fn assist_measure_result(&mut self, ticket: u64) -> Option<Result<String, String>> {
        self.assist.measure.done.remove(&ticket)
    }

    /// Whether a measurement runs on a worker.
    pub fn assist_measuring(&self) -> bool {
        !self.assist.measure.running.is_empty()
    }

    /// Stops the measurements that run and forgets the answers that were not picked up (the
    /// request that asked for them is over).
    pub fn assist_cancel_measures(&mut self) {
        for (_, r) in std::mem::take(&mut self.assist.measure.running) {
            r.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.assist.measure.done.clear();
    }

    /// A measurement finished (or failed, or was stopped).
    pub(super) fn apply_measured(&mut self, job: u64, result: Result<Option<Outcome>, String>) {
        let Some(running) = self.assist.measure.running.remove(&job) else {
            // Stopped: its request is over.
            return;
        };
        let answer = match result {
            Err(e) => Err(format!("the measurement failed: {e}")),
            Ok(None) => Err("the measurement was stopped".to_owned()),
            Ok(Some(found)) => {
                let numbers: Deltas = deltas(&found.before, &found.after, &running.subject);
                let text = numbers.text();
                if let Some(e) = self.assist.proposal_mut(&running.subject.proposal) {
                    e.measured = Some(numbers);
                }
                Ok(text)
            }
        };
        self.assist.measure.done.insert(job, answer);
    }
}
