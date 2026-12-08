//! The Assistant pane on the app core: the proposal cards and what their buttons do.
//!
//! The pane itself is a view ([`atomik_ui::AssistantView`]); the conversation lives in the shell's
//! agent. What belongs to the song is here: a card is built from the proposal store
//! ([`AppCore::assist_card`]), the checkboxes of a card are kept per proposal, and the card's
//! buttons call the lifecycle of `app_core_assist.rs` (preview, accept, reject, reopen) and select
//! or show what a proposal touches. The buttons that start or stop a request, clear the
//! conversation or open the settings are not the song's: they are queued for the shell
//! ([`AppCore::take_assistant_requests`]).
//!
//! Preview and Accept are refused while recording; the card says why and the buttons are off.

use super::*;
use crate::assist::{ProposalEntry, Status, closure, uncheck};
use atomik_ui::{AssistantAction, AssistantView, Card, CardItem, CardState, TouchChip, TouchKind};

impl<S: EngineSink> AppCore<S> {
    /// The Assistant pane.
    pub fn assistant_view(&self) -> &AssistantView {
        &self.assistant_view
    }

    /// The Assistant pane, to hand it a model and a size.
    pub fn assistant_view_mut(&mut self) -> &mut AssistantView {
        &mut self.assistant_view
    }

    /// What the pane asked of the shell since the last call: send, stop, clear, open the
    /// settings, remove a chip, ask again, continue.
    pub fn take_assistant_requests(&mut self) -> Vec<AssistantAction> {
        std::mem::take(&mut self.assist_requests)
    }

    /// A button of the compact card of an inline request: the very action of the same button of
    /// the pane's card, answered by the same code.
    pub fn assistant_card_action(&mut self, action: AssistantAction) {
        self.handle_assistant_action(action);
    }

    /// The items of proposal `id` that are checked: those the user left checked among the ones
    /// not in the song yet (all of them until the user unchecks one).
    pub fn assist_checked_items(&self, id: &str) -> Vec<String> {
        let Some(entry) = self.assist.proposal(id) else {
            return Vec::new();
        };
        let kept = self.assist_checked.get(id);
        entry
            .proposal
            .items
            .iter()
            .filter(|i| !entry.applied.contains(&i.id))
            .filter(|i| kept.is_none_or(|k| k.contains(&i.id)))
            .map(|i| i.id.clone())
            .collect()
    }

    /// The card of proposal `id`; a proposal that is not in this run (it came from a saved
    /// conversation) is a card that says so, with `title`.
    pub fn assist_card(&self, id: &str, title: &str) -> Card {
        let Some(entry) = self.assist.proposal(id) else {
            return Card {
                id: id.to_owned(),
                title: title.to_owned(),
                summary: String::new(),
                items: Vec::new(),
                diff: Vec::new(),
                measured: Vec::new(),
                touches: Vec::new(),
                rebased: false,
                state: CardState::Gone,
                blocked: None,
            };
        };
        let checked = self.assist_checked_items(id);
        let mut items: Vec<CardItem> = entry
            .proposal
            .items
            .iter()
            .map(|i| CardItem {
                id: i.id.clone(),
                title: i.title.clone(),
                destructive: i.is_destructive(),
                checked: checked.contains(&i.id),
                applied: entry.applied.contains(&i.id),
            })
            .collect();
        // The ones that take something away come first (the order of the rest is kept).
        items.sort_by_key(|i| !i.destructive);
        let state = match &entry.status {
            Status::Open if self.assist.previewing() == Some(id) => CardState::Previewing,
            Status::Open => CardState::Open,
            Status::Accepted => CardState::Accepted,
            Status::Rejected => CardState::Rejected,
            Status::Stale(why) => CardState::Stale(why.clone()),
        };
        Card {
            id: id.to_owned(),
            title: entry.proposal.title.clone(),
            summary: entry.proposal.summary.clone(),
            items,
            diff: entry.diff.clone(),
            measured: entry
                .measured
                .as_ref()
                .map(crate::assist::Deltas::card_lines)
                .unwrap_or_default(),
            touches: self.assist_touch_chips(entry),
            rebased: entry.note.is_some(),
            state,
            blocked: self.is_recording().then(|| {
                atomik_ui::i18n::t("Recording is on: stop it to preview or accept a proposal")
                    .to_owned()
            }),
        }
    }

    fn assist_touch_chips(&self, entry: &ProposalEntry) -> Vec<TouchChip> {
        let rack = self.document.doc();
        let t = &entry.proposal.touches;
        let named = |alias: &str, key: Option<&DeviceKey>| -> String {
            key.and_then(|k| rack.device(k))
                .map(|d| d.name.clone())
                .filter(|n| !n.trim().is_empty())
                .map_or_else(|| alias.to_owned(), |n| format!("{n} ({alias})"))
        };
        let mut out = Vec::new();
        // Only what is in the song now gets a chip: what the proposal makes has no alias yet (a
        // beat of new tracks and clips would otherwise list a dozen names that select nothing).
        for alias in t
            .tracks
            .iter()
            .filter(|a| !a.starts_with('$') && self.assist.aliases.track(a).is_ok())
        {
            out.push(TouchChip {
                kind: TouchKind::Track,
                key: alias.clone(),
                label: named(alias, self.assist.aliases.track(alias).ok()),
            });
        }
        for alias in t
            .devices
            .iter()
            .filter(|a| !a.starts_with('$') && self.assist.aliases.device(a).is_ok())
        {
            out.push(TouchChip {
                kind: TouchKind::Device,
                key: alias.clone(),
                label: named(alias, self.assist.aliases.device(alias).ok()),
            });
        }
        for alias in t
            .clips
            .iter()
            .filter(|a| !a.starts_with('$') && self.assist.aliases.clip(a).is_ok())
        {
            out.push(TouchChip {
                kind: TouchKind::Clip,
                key: alias.clone(),
                label: alias.clone(),
            });
        }
        out
    }

    /// A card for every proposal of the store in the order they were drafted, as a fingerprint
    /// of what the cards show (the shell rebuilds the pane's model when it changes).
    pub fn assist_cards_stamp(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |n: u64| {
            h ^= n;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        mix(u64::from(self.is_recording()));
        mix(self.assist.proposals().len() as u64);
        for e in self.assist.proposals() {
            mix(e.proposal.id.len() as u64);
            mix(match &e.status {
                Status::Open => 1,
                Status::Accepted => 2,
                Status::Rejected => 3,
                Status::Stale(w) => 4 + w.len() as u64,
            });
            mix(e.applied.len() as u64);
            mix(e.diff.len() as u64);
            mix(u64::from(e.note.is_some()));
            mix(e
                .measured
                .as_ref()
                .map_or(0, |m| 1 + m.masking.len() as u64));
            mix(u64::from(
                self.assist.previewing() == Some(e.proposal.id.as_str()),
            ));
            mix(self.assist_checked_items(&e.proposal.id).len() as u64);
            mix(e.proposal.items.len() as u64);
        }
        h
    }

    /// A button of the pane.
    pub(super) fn handle_assistant_action(&mut self, action: AssistantAction) {
        match action {
            AssistantAction::Preview(id) => {
                let items = self.assist_checked_items(&id);
                if let Err(e) = self.assist_preview(&id, Some(&items)) {
                    self.reject(e.to_string());
                }
            }
            AssistantAction::EndPreview(id) => {
                if self.assist.previewing() == Some(id.as_str()) {
                    self.end_assist_preview();
                }
            }
            AssistantAction::Accept(id) => {
                let items = self.assist_checked_items(&id);
                match self.assist_accept(&id, Some(&items)) {
                    Ok(_) => {
                        self.assist_checked.remove(&id);
                    }
                    Err(e) => self.reject(e.to_string()),
                }
            }
            AssistantAction::Reject(id) => {
                if let Err(e) = self.assist_reject(&id) {
                    self.reject(e.to_string());
                }
            }
            AssistantAction::Reopen(id) => {
                if let Err(e) = self.assist_reopen(&id) {
                    self.reject(e.to_string());
                }
            }
            AssistantAction::ToggleItem { proposal, item } => {
                self.toggle_assist_item(&proposal, &item)
            }
            AssistantAction::Locate { kind, key } => self.locate_assist(kind, &key),
            other @ (AssistantAction::Send(_)
            | AssistantAction::Stop
            | AssistantAction::Clear
            | AssistantAction::Close
            | AssistantAction::OpenSettings
            | AssistantAction::RemoveChip(_)
            | AssistantAction::AskAgain(_)
            | AssistantAction::OpenManual(_)
            | AssistantAction::ToggleAudio
            | AssistantAction::ConfirmAudio
            | AssistantAction::CancelAudio
            | AssistantAction::Continue) => self.assist_requests.push(other),
            // The pane copies and fills its own box: nothing reaches the app.
            AssistantAction::CopyText(_) | AssistantAction::EditMessage(_) => {}
        }
    }

    /// Checks or unchecks an item: unchecking takes what depends on it too, checking brings
    /// what it needs. A preview that is open follows.
    fn toggle_assist_item(&mut self, id: &str, item: &str) {
        let Some(entry) = self.assist.proposal(id) else {
            return;
        };
        let items = entry.proposal.items.clone();
        let now = self.assist_checked_items(id);
        let next = if now.iter().any(|i| i == item) {
            uncheck(&items, &now, item)
        } else {
            let mut want = now;
            want.push(item.to_owned());
            closure(&items, &want).unwrap_or(want)
        };
        self.assist_checked.insert(id.to_owned(), next.clone());
        if self.assist.previewing() == Some(id) {
            if next.is_empty() {
                self.end_assist_preview();
            } else if let Err(e) = self.assist_preview(id, Some(&next)) {
                self.reject(e.to_string());
            }
        }
    }

    /// Selects what a touches chip names.
    fn locate_assist(&mut self, kind: TouchKind, alias: &str) {
        match kind {
            TouchKind::Track => {
                if let Ok(key) = self.assist.aliases.track(alias).cloned() {
                    self.arrangement.set_selected_track(Some(key.clone()));
                    self.view.set_selected(Some(key));
                }
            }
            TouchKind::Device => {
                if let Ok(key) = self.assist.aliases.device(alias).cloned() {
                    self.view.set_selected(Some(key));
                }
            }
            TouchKind::Clip => {
                if let Ok(id) = self.assist.aliases.clip(alias) {
                    self.arrangement.set_selected_clips(&[id]);
                }
            }
        }
    }
}
