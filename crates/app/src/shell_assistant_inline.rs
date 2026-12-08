//! The inline assistant in the shell: the "Ask Assistant" rows of the context menus, the prompt box
//! at the click, the compact card where the result appears, and the keyboard command.
//!
//! A context menu resolves what it was opened on ([`crate::assist::InlineTarget`]) when it opens
//! and keeps it with the point of the click ([`InlineMenu`]); the row that runs gives it back. A
//! preset starts the request at once, "Custom..." opens the prompt box. Both go through
//! [`Shell::assistant_inline`], the one path of every request (consent, provider, gate, limits,
//! send log), so an inline ask is the same request as a message of the pane.
//!
//! The compact card ([`InlineCard`]) follows one request: it reads the conversation the agent
//! keeps (the answer as it streams, the proposal the request drafted), so the pane and the card
//! always show the same thing. Its Preview / Accept / Reject are the pane's own actions, answered
//! by the app core; dismissing the card closes the card only. The anchor of the click is kept in
//! points of the window the click was in (the rack's in rack points, as the context menu gives
//! them) and turned into a window point here.

use super::*;
use crate::assist::agent::Entry;
use crate::assist::{AnchorView, InlineAnchor, InlineAsk, InlineTarget};
use crate::commands::AskAssistant;
use atomik_ui::context_menu::Spec;
use atomik_ui::tooltip::Help;
use atomik_ui::{
    InlineBoxOutcome, InlineBoxView, InlineCardAction, InlineCardModel, InlineCardView,
};

/// What the Ask Assistant rows of an open context menu ask about.
#[derive(Debug, Clone)]
pub(super) struct InlineMenu {
    target: InlineTarget,
    anchor: InlineAnchor,
}

/// The prompt box, with what it asks about.
pub(super) struct InlineBox {
    view: InlineBoxView,
    target: InlineTarget,
    anchor: InlineAnchor,
    window: WindowKind,
}

/// The compact card of the last inline request.
pub(super) struct InlineCard {
    view: InlineCardView,
    request: String,
    /// Where the request's user line is in the conversation.
    base: usize,
    title: String,
    target: String,
    window: WindowKind,
    /// What the card showed last (the model is rebuilt only when this changes).
    stamp: u64,
}

/// The longest ask (a typed line) the card shows as its title, in characters.
const TITLE_CHARS: usize = 60;

/// The view a pane's click belongs to.
fn anchor_view(pane: Pane) -> AnchorView {
    match pane {
        Pane::Rack => AnchorView::Rack,
        Pane::PianoRoll | Pane::TabEditor => AnchorView::PianoRoll,
        Pane::Console => AnchorView::Mixer,
        _ => AnchorView::Arrangement,
    }
}

/// The pane an anchor's view is.
fn anchor_pane(view: AnchorView) -> Pane {
    match view {
        AnchorView::Arrangement => Pane::Arrangement,
        AnchorView::PianoRoll => Pane::PianoRoll,
        AnchorView::Rack => Pane::Rack,
        AnchorView::Mixer => Pane::Console,
    }
}

impl<B: AudioBackend> Shell<B> {
    /// The anchor of a click at the window point `at` of `pane` (the rack counts from its own
    /// corner, as the context menu is asked for).
    fn inline_anchor(&self, pane: Pane, at: Point) -> InlineAnchor {
        let o = if pane == Pane::Rack {
            self.pane_rect(Pane::Rack)
                .map_or(Point::ORIGIN, |(_, r)| r.origin())
        } else {
            Point::ORIGIN
        };
        InlineAnchor {
            view: anchor_view(pane),
            x: (at.x - o.x) as f32,
            y: (at.y - o.y) as f32,
        }
    }

    /// The window and the point in it an anchor stands for.
    fn inline_anchor_point(&self, anchor: &InlineAnchor) -> (WindowKind, Point) {
        let pane = anchor_pane(anchor.view);
        let at = Point::new(f64::from(anchor.x), f64::from(anchor.y));
        let at = if pane == Pane::Rack {
            self.rack_window_point(at)
        } else {
            at
        };
        (self.window_of(pane), at)
    }

    /// Adds the Ask Assistant rows at the top of the menu `specs` opened on `target` at the window point
    /// `at`: a submenu of the presets that fit (and Custom...) when the assistant is ready, one
    /// item that leads to the settings while it is on but not set up, nothing while it is off or
    /// the menu has nothing to ask about. Returns what the rows ask about.
    pub(super) fn with_inline_menu(
        &mut self,
        pane: Pane,
        target: ContextTarget,
        at: Point,
        specs: &mut Vec<Spec>,
    ) -> Option<InlineMenu> {
        if !self.assistant_available() {
            return None;
        }
        let it = self.core.assist_inline_target(target)?;
        let presets = self.assistant_inline_presets(&it);
        if presets.is_empty() {
            return None;
        }
        let row = |arg: &'static str, label: &'static str| Spec::Item {
            command: "assist.ask",
            arg: Some(arg),
            label: Some(label),
            enabled: true,
            checked: None,
        };
        let entry = if self.assistant.ready() {
            let mut items: Vec<Spec> = presets.iter().map(|p| row(p.id(), p.label())).collect();
            items.push(Spec::Separator);
            items.push(row("custom", "Custom..."));
            Spec::submenu("Ask Assistant", items)
        } else {
            row("setup", "Ask Assistant...")
        };
        // First in the menu: the song's menus are long, and a row at the end would be below the
        // window.
        specs.splice(0..0, [entry, Spec::Separator]);
        Some(InlineMenu {
            target: it,
            anchor: self.inline_anchor(pane, at),
        })
    }

    /// What the user has selected as an ask, with where its box or card goes: the keyboard
    /// command's target.
    fn inline_selection(&mut self) -> Option<(InlineTarget, InlineAnchor)> {
        let focus = self.live_pane(self.focus);
        let pane = match focus {
            Pane::Rack | Pane::PianoRoll | Pane::Arrangement => focus,
            _ => Pane::Arrangement,
        };
        let target = self
            .core
            .assist_selection_target(pane == Pane::PianoRoll, pane == Pane::Rack)?;
        let at = self
            .pane_rect(pane)
            .map_or(Point::new(60.0, 80.0), |(_, r)| {
                Point::new(r.x0 + 48.0, r.y0 + 48.0)
            });
        Some((target, self.inline_anchor(pane, at)))
    }

    /// An entry of the "Ask Assistant" submenu of a context menu (or its argument typed in the
    /// command palette, which asks about the selection).
    pub(super) fn ask_assistant(&mut self, ask: AskAssistant) {
        if !self.assistant_available() {
            self.assistant_unavailable();
            return;
        }
        let menu = self.inline_menu.take();
        if ask == AskAssistant::Setup || !self.assistant.ready() {
            self.assistant_set_up();
            return;
        }
        let Some((target, anchor)) = menu
            .map(|m| (m.target, m.anchor))
            .or_else(|| self.inline_selection())
        else {
            self.notify(atomik_ui::i18n::t(
                "Select a clip, a track, a device or some notes to ask about first",
            ));
            return;
        };
        match ask {
            AskAssistant::Preset(p) => {
                self.start_inline(target, InlineAsk::Preset(p), anchor);
            }
            AskAssistant::Custom => self.open_inline_box(target, anchor),
            AskAssistant::Setup => {}
        }
    }

    /// Edit > Ask Assistant about the Selection: the prompt box for what the focused pane has
    /// selected.
    pub(super) fn ask_assistant_selection(&mut self) {
        if !self.assistant_available() {
            self.assistant_unavailable();
            return;
        }
        if !self.assistant.ready() {
            self.assistant_set_up();
            return;
        }
        match self.inline_selection() {
            Some((target, anchor)) => self.open_inline_box(target, anchor),
            None => self.notify(atomik_ui::i18n::t(
                "Select a clip, a track, a device or some notes to ask about first",
            )),
        }
    }

    /// The assistant is on but cannot send yet: the consent question when a provider is chosen,
    /// else Settings > Assistant.
    fn assistant_set_up(&mut self) {
        if !self.assistant_may_send() && self.consent_dialog().is_none() {
            self.open_settings(Some(crate::settings_dialog::Tab::Assistant));
        }
    }

    /// Opens the prompt box at the anchor.
    fn open_inline_box(&mut self, target: InlineTarget, anchor: InlineAnchor) {
        let chip = self.core.assist_inline_chip(&target);
        let (window, at) = self.inline_anchor_point(&anchor);
        let size = self.window_size(window).unwrap_or_else(|| self.size());
        let theme = self.core.view().theme().clone();
        self.inline_box = Some(InlineBox {
            view: InlineBoxView::new(theme, &chip, at, size),
            target,
            anchor,
            window,
        });
        self.repaint = true;
    }

    /// Starts the request of an ask and opens its compact card. False when nothing started (the
    /// reason is a notification, or the consent question shows).
    fn start_inline(&mut self, target: InlineTarget, ask: InlineAsk, anchor: InlineAnchor) -> bool {
        let title = match &ask {
            InlineAsk::Preset(p) => atomik_ui::i18n::t(p.label()).to_owned(),
            InlineAsk::Custom(text) => {
                let mut t: String = text.chars().take(TITLE_CHARS).collect();
                if text.chars().count() > TITLE_CHARS {
                    t.push('\u{2026}');
                }
                t
            }
        };
        let chip = self.core.assist_inline_chip(&target);
        let base = self.agent.chat().entries.len();
        let Some(request) = self.assistant_inline(&target, ask, anchor) else {
            return false;
        };
        let (window, at) = self.inline_anchor_point(&anchor);
        let size = self.window_size(window).unwrap_or_else(|| self.size());
        let theme = self.core.view().theme().clone();
        let mut card = InlineCard {
            view: InlineCardView::new(theme, InlineCardModel::default(), at, size),
            request,
            base,
            title,
            target: chip,
            window,
            stamp: 0,
        };
        let model = self.inline_card_model(&card);
        card.view.set_model(model);
        self.inline_card = Some(card);
        self.repaint = true;
        true
    }

    /// What the compact card shows now: the request's part of the conversation.
    fn inline_card_model(&self, card: &InlineCard) -> InlineCardModel {
        let entries = &self.agent.chat().entries;
        let mut answer = String::new();
        let mut proposal = None;
        let mut notice = None;
        let mut seen_user = false;
        for entry in entries.iter().skip(card.base) {
            match entry {
                Entry::User(_) if seen_user => break,
                Entry::User(_) => seen_user = true,
                Entry::Assistant(text) => {
                    if !answer.is_empty() {
                        answer.push('\n');
                    }
                    answer.push_str(text);
                }
                Entry::Card {
                    proposal: id,
                    title,
                } if proposal.is_none() => {
                    proposal = Some(self.core.assist_card(id, title));
                }
                Entry::End(kind) => notice = Some(assistant_run_impl::notice_of(kind)),
                _ => {}
            }
        }
        let cited = crate::assist::teach::resolve_citations(&answer);
        InlineCardModel {
            title: card.title.clone(),
            target: card.target.clone(),
            busy: self.agent.busy(),
            answer: cited.body,
            sources: cited
                .links
                .into_iter()
                .map(|l| atomik_ui::SourceLink {
                    label: l.label,
                    section: l.section,
                })
                .collect(),
            card: proposal,
            notice,
        }
    }

    /// A fingerprint of everything the compact card shows.
    fn inline_card_stamp(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |n: u64| {
            h ^= n;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        mix(self.agent.chat().revision());
        mix(self.core.assist_cards_stamp());
        mix(u64::from(self.agent.busy()));
        h
    }

    /// Per frame: keeps the compact card in step with the conversation, and drops the box and the
    /// card while the assistant is off.
    pub(super) fn drive_inline(&mut self) {
        if !self.assistant_available() {
            if self.inline_box.take().is_some() | self.inline_card.take().is_some() {
                self.repaint = true;
            }
            return;
        }
        let stamp = self.inline_card_stamp();
        let Some(card) = &self.inline_card else {
            return;
        };
        if card.stamp == stamp {
            return;
        }
        let model = self.inline_card_model(card);
        if let Some(card) = &mut self.inline_card {
            card.stamp = stamp;
            if card.view.set_model(model) {
                self.repaint = true;
            }
        }
    }

    /// The window of the prompt box or the compact card that is open in `window`: the box takes
    /// every event of its window.
    pub(super) fn inline_box_event(
        &mut self,
        window: WindowKind,
        event: &UiEvent,
    ) -> Vec<ShellRequest> {
        let Some(open) = &mut self.inline_box else {
            return Vec::new();
        };
        if open.window != window {
            // A press in another window closes the box and is not delivered.
            if matches!(event, UiEvent::PointerDown { .. }) {
                self.inline_box = None;
                self.repaint = true;
            }
            return Vec::new();
        }
        if let UiEvent::Key {
            key,
            modifiers,
            pressed: false,
        } = event
        {
            // A release must still reach the router, or its held-key state would go stale.
            let stack = self.context_stack();
            let _ = self.router.route(key, *modifiers, false, &stack);
            return Vec::new();
        }
        self.repaint = true;
        match open.view.handle(&text_form(event)) {
            InlineBoxOutcome::Pending => {}
            InlineBoxOutcome::Close => self.inline_box = None,
            InlineBoxOutcome::Send(text) => {
                if let Some(open) = self.inline_box.take() {
                    self.start_inline(open.target, InlineAsk::Custom(text), open.anchor);
                }
            }
        }
        Vec::new()
    }

    /// A pointer event over the compact card: its buttons answer, the rest of the card swallows
    /// the event. `None` for an event the card does not use (the panes get it).
    pub(super) fn inline_card_event(
        &mut self,
        window: WindowKind,
        event: &UiEvent,
    ) -> Option<Vec<ShellRequest>> {
        let card = self.inline_card.as_mut()?;
        if card.window != window || pointer_pos(event).is_none() {
            return None;
        }
        let (action, used) = card.view.handle(event);
        if used {
            self.repaint = true;
        }
        if let Some(action) = action {
            self.inline_card_action(action);
        }
        used.then(Vec::new)
    }

    /// A button of the compact card.
    pub(super) fn inline_card_action(&mut self, action: InlineCardAction) {
        match action {
            // The same actions the pane's card gives, answered by the same code: the app core
            // runs the song's own (preview, accept, reject) and queues the rest for the shell.
            InlineCardAction::Assistant(a) => self.core.assistant_card_action(a),
            InlineCardAction::OpenInPane => self.show_inline_in_pane(),
            InlineCardAction::Dismiss => self.inline_card = None,
        }
        self.assistant_stamp = 0;
        self.repaint = true;
    }

    /// "Open in pane": shows the Assistant pane at the end of the conversation, where the request
    /// is, and lets the compact card go.
    fn show_inline_in_pane(&mut self) {
        if !self.assistant_available() {
            return;
        }
        if !self.assistant_pane_shown() {
            self.ui.assistant_visible = true;
            self.layout_view();
            self.ui_changed();
        }
        self.core.assistant_view_mut().follow_end();
        self.set_focus(Pane::Assistant);
        self.inline_card = None;
    }

    /// The hover help of the box or the card at `pos` of `window`.
    pub(super) fn inline_help(&self, window: WindowKind, pos: Point) -> Option<Help> {
        if let Some(b) = &self.inline_box
            && b.window == window
        {
            return b.view.help_at(pos);
        }
        let card = self.inline_card.as_ref().filter(|c| c.window == window)?;
        card.view.help_at(pos)
    }

    /// Whether the compact card of the request `request` is open (tests).
    pub fn inline_card_request(&self) -> Option<&str> {
        self.inline_card.as_ref().map(|c| c.request.as_str())
    }

    /// The compact card, while it shows.
    pub fn inline_card_view(&self) -> Option<&InlineCardView> {
        self.inline_card.as_ref().map(|c| &c.view)
    }

    /// The prompt box, while it shows.
    pub fn inline_box_view(&self) -> Option<&InlineBoxView> {
        self.inline_box.as_ref().map(|b| &b.view)
    }

    /// What the prompt box and the card float over: painted in `window`, in its logical units.
    pub(super) fn paint_inline(&self, window: WindowKind, canvas: &mut dyn Canvas) {
        if let Some(c) = &self.inline_card
            && c.window == window
        {
            c.view.paint(canvas);
        }
        if let Some(b) = &self.inline_box
            && b.window == window
        {
            b.view.paint(canvas);
        }
    }
}
