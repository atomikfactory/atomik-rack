//! The inline assistant: the one-line prompt box and the compact result card that appear where
//! the user clicked on the song.
//!
//! * [`InlineBoxView`] is a small box at the click: the target as a chip ("clip c4", "bars 9-16 on
//!   Bass"), one line of text (the same field the rest of the app uses), a Send button. Enter
//!   sends, Esc closes, a click outside closes. It owns only the text being typed.
//! * [`InlineCardView`] is the compact card of an inline request: what was asked and about what,
//!   the answer as it streams (with its manual links), the proposal's title and summary with
//!   Preview / Accept / Reject, and "Open in pane". It owns nothing of the conversation: the app
//!   hands it an [`InlineCardModel`] each time something changed. Its card buttons are the pane's
//!   own ([`AssistantAction`]), so both answer through the same app code; dismissing it only
//!   closes this card (the pane keeps the conversation).
//!
//! Both are drawn in the logical units of the window they float over, at a point the app gives
//! them, and kept inside the window. Text widths are estimated from the character count (like the
//! pane), so a recorded display list is the same on every machine.

use crate::assistant_panel::{
    ADVANCE, AssistantAction, BUTTON_H, Builder, Card, Fill, LINE_H, Notice, Op, PAD, Region,
    SMALL, SourceLink, TEXT_SIZE, Tone, card_layout, clip_chars, fill_color, notice_text, paint_op,
    tone_color, wrap,
};
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::event::{Key, PointerButton, UiEvent};
use crate::seq_paint::SeqTheme;
use crate::text_field::{FieldColors, TextField};
use crate::theme::Theme;
use crate::tooltip::Help;
use vello::kurbo::{Point, Rect, RoundedRect, Size};

/// The width of the prompt box in logical pixels.
pub const BOX_WIDTH: f64 = 380.0;
/// The width of the compact card in logical pixels.
pub const CARD_WIDTH: f64 = 320.0;
/// The longest line the box takes, in characters (a message of the pane takes more; one line is
/// for a short ask).
pub const BOX_LIMIT: usize = 500;
/// How many lines of an answer the compact card shows (the pane keeps all of it).
pub const CARD_ANSWER_LINES: usize = 9;

const MARGIN: f64 = 8.0;
const BOX_H: f64 = 86.0;
const FIELD_H: f64 = 26.0;
const SEND_W: f64 = 54.0;

// ---------------------------------------------------------------------- the prompt box

/// What the prompt box did with an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineBoxOutcome {
    /// Nothing for the app (text edited, a caret moved, a click inside).
    Pending,
    /// The user sent this line (trimmed, not empty): the app starts the request and closes the box.
    Send(String),
    /// The user closed the box (Esc, or a click outside it).
    Close,
}

/// The one-line prompt box at a click.
#[derive(Debug, Clone)]
pub struct InlineBoxView {
    st: SeqTheme,
    field: TextField,
    chip: String,
    at: Point,
    window: Size,
    dragging: bool,
    hover: Option<Point>,
}

impl InlineBoxView {
    /// A box for the target `chip` (already in the language), opened at `at` in a window of size
    /// `window` (logical pixels).
    pub fn new(theme: Theme, chip: &str, at: Point, window: Size) -> Self {
        Self {
            st: SeqTheme::from_theme(&theme),
            field: TextField::new("", BOX_LIMIT, false),
            chip: chip.to_owned(),
            at,
            window,
            dragging: false,
            hover: None,
        }
    }

    /// Switches to `theme`.
    pub fn set_theme(&mut self, theme: Theme) {
        self.st = SeqTheme::from_theme(&theme);
    }

    /// Tells the box the size of its window (it stays inside).
    pub fn set_window(&mut self, window: Size) {
        self.window = window;
    }

    /// The target chip's text.
    pub fn chip(&self) -> &str {
        &self.chip
    }

    /// The text typed so far.
    pub fn text(&self) -> &str {
        self.field.text()
    }

    /// Puts `text` in the line (caret at the end).
    pub fn set_text(&mut self, text: &str) {
        self.field.set_text(text);
    }

    /// Where the box sits: at the click, moved in when it would leave the window.
    pub fn rect(&self) -> Rect {
        let w = BOX_WIDTH.min((self.window.width - 2.0 * MARGIN).max(120.0));
        let x = self.at.x.min(self.window.width - w - MARGIN).max(MARGIN);
        let y = self
            .at
            .y
            .min(self.window.height - BOX_H - MARGIN)
            .max(MARGIN);
        Rect::new(x, y, x + w, y + BOX_H)
    }

    fn chip_rect(&self) -> Rect {
        let r = self.rect();
        let w = (self.chip.chars().count() as f64 * f64::from(SMALL) * ADVANCE + 16.0)
            .min(r.width() - 20.0);
        Rect::new(r.x0 + 10.0, r.y0 + 8.0, r.x0 + 10.0 + w, r.y0 + 26.0)
    }

    fn field_rect(&self) -> Rect {
        let r = self.rect();
        Rect::new(
            r.x0 + 10.0,
            r.y0 + 32.0,
            r.x1 - 10.0 - SEND_W - 6.0,
            r.y0 + 32.0 + FIELD_H,
        )
    }

    fn send_rect(&self) -> Rect {
        let r = self.rect();
        Rect::new(
            r.x1 - 10.0 - SEND_W,
            r.y0 + 32.0,
            r.x1 - 10.0,
            r.y0 + 32.0 + FIELD_H,
        )
    }

    /// Whether the line has something to send.
    fn can_send(&self) -> bool {
        !self.field.text().trim().is_empty()
    }

    fn send(&self) -> InlineBoxOutcome {
        let text = self.field.text().trim().to_owned();
        if text.is_empty() {
            InlineBoxOutcome::Pending
        } else {
            InlineBoxOutcome::Send(text)
        }
    }

    /// Whether the box wants input-method events (it always has the keys while it is open).
    pub fn is_text_owner(&self) -> bool {
        true
    }

    /// Handles an event; the box takes them all while it is open.
    pub fn handle(&mut self, event: &UiEvent) -> InlineBoxOutcome {
        match event {
            UiEvent::Key {
                key,
                modifiers,
                pressed: true,
            } => match key {
                Key::Escape => InlineBoxOutcome::Close,
                Key::Enter | Key::Numpad(crate::event::NumpadKey::Enter) => self.send(),
                other => {
                    self.field.handle_key(other, *modifiers);
                    InlineBoxOutcome::Pending
                }
            },
            UiEvent::Ime(e) => {
                self.field.handle_ime(e);
                InlineBoxOutcome::Pending
            }
            UiEvent::PointerMove { pos, .. } => {
                self.hover = Some(*pos);
                if self.dragging {
                    self.field.drag(*pos);
                }
                InlineBoxOutcome::Pending
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } if !self.rect().contains(*pos) => InlineBoxOutcome::Close,
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } if self.send_rect().contains(*pos) => self.send(),
            UiEvent::PointerDown { .. } | UiEvent::PointerUp { .. } => {
                let mut dragging = self.dragging;
                self.field.pointer_event(&mut dragging, event);
                self.dragging = dragging;
                InlineBoxOutcome::Pending
            }
            _ => InlineBoxOutcome::Pending,
        }
    }

    /// The hover help of the box's controls.
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        if self.send_rect().contains(pos) {
            return Some(
                Help::new(self.send_rect(), "Sends this line to the assistant")
                    .id("assistant.inline.send"),
            );
        }
        if self.field_rect().contains(pos) {
            return Some(
                Help::new(
                    self.field_rect(),
                    "Type what you want to ask about this; Enter sends, Esc closes",
                )
                .id("assistant.inline.box"),
            );
        }
        None
    }

    /// Paints the box (logical units).
    pub fn paint(&self, c: &mut dyn Canvas) {
        let t = &self.st.base;
        let r = self.rect();
        let panel = RoundedRect::from_rect(r, 8.0);
        c.fill_with(panel, t.browser_bg);
        c.stroke_with(panel, 1.0, t.section_line);
        let chip = self.chip_rect();
        c.fill_with(
            RoundedRect::from_rect(chip, 8.0),
            fill_color(&self.st, Fill::Chip),
        );
        c.text(&TextRun::verbatim(
            clip_chars(
                &self.chip,
                ((chip.width() - 12.0) / (f64::from(SMALL) * ADVANCE)).max(4.0) as usize,
            ),
            pt(chip.x0 + 8.0, chip.y0 + 12.5),
            SMALL,
            t.text,
        ));
        let field = self.field_rect();
        c.fill_with(RoundedRect::from_rect(field, 3.0), t.lcd);
        if self.field.is_empty() {
            c.text(&TextRun::new(
                "Ask the assistant about this...",
                pt(field.x0 + 8.0, field.y0 + 17.0),
                TEXT_SIZE + 1.0,
                t.text_muted,
            ));
        }
        self.field.paint(
            c,
            field,
            TEXT_SIZE + 1.0,
            LINE_H + 2.0,
            FieldColors::of(t),
            true,
        );
        let send = self.send_rect();
        let on = self.can_send();
        c.fill_with(
            RoundedRect::from_rect(send, 3.0),
            fill_color(&self.st, if on { Fill::Button } else { Fill::ButtonOff }),
        );
        c.text(
            &TextRun::new(
                "Send",
                pt(send.center().x, send.y0 + 17.0),
                SMALL + 1.0,
                if on { t.text } else { t.text_muted },
            )
            .align(Align::Center),
        );
        c.text(&TextRun::new(
            "Enter sends, Esc closes",
            pt(r.x0 + 12.0, r.y1 - 9.0),
            SMALL,
            t.text_muted,
        ));
    }
}

// ---------------------------------------------------------------------- the compact card

/// What the compact card shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InlineCardModel {
    /// What was asked (a preset's name or the typed line), already in the language.
    pub title: String,
    /// What it was asked about (`clip c4`), already in the language.
    pub target: String,
    /// The request still runs.
    pub busy: bool,
    /// The answer as far as it has streamed (empty when the request drafts a proposal).
    pub answer: String,
    /// The sections of the manual the answer cites.
    pub sources: Vec<SourceLink>,
    /// The proposal the request drafted.
    pub card: Option<Card>,
    /// How the request ended, when there is something to say.
    pub notice: Option<Notice>,
}

/// What a click on the compact card asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum InlineCardAction {
    /// A button of the card or of the answer: the same actions the pane's card gives.
    Assistant(AssistantAction),
    /// Show the pane at this request.
    OpenInPane,
    /// Close this card; the pane keeps the conversation.
    Dismiss,
}

#[derive(Debug, Clone, PartialEq)]
struct Extra {
    rect: Rect,
    action: InlineCardAction,
    help: &'static str,
    id: &'static str,
}

#[derive(Debug, Clone, Default)]
struct CardLayout {
    height: f64,
    ops: Vec<Op>,
    regions: Vec<Region>,
    extras: Vec<Extra>,
}

fn layout(m: &InlineCardModel) -> CardLayout {
    let mut b = Builder::new(CARD_WIDTH);
    let room = CARD_WIDTH - 2.0 * PAD;
    // The title, with the dismiss cross at the right.
    let title_room = ((room - 24.0) / (f64::from(TEXT_SIZE + 0.5) * ADVANCE)) as usize;
    b.ops.push(Op::Text {
        x: PAD,
        y: b.y + LINE_H - 3.0,
        size: TEXT_SIZE + 0.5,
        bold: true,
        tone: Tone::Text,
        text: clip_chars(&m.title, title_room.max(8)),
        verbatim: true,
        align: Align::Start,
    });
    let cross = Rect::new(CARD_WIDTH - PAD - 18.0, b.y, CARD_WIDTH - PAD, b.y + 18.0);
    b.ops.push(Op::Text {
        x: cross.center().x,
        y: cross.y0 + 13.0,
        size: TEXT_SIZE + 2.0,
        bold: false,
        tone: Tone::Muted,
        text: "\u{d7}".to_owned(),
        verbatim: true,
        align: Align::Center,
    });
    let mut extras = vec![Extra {
        rect: cross,
        action: InlineCardAction::Dismiss,
        help: "Closes this card; the conversation stays in the Assistant pane",
        id: "assistant.inline.dismiss",
    }];
    b.y += LINE_H + 1.0;
    if !m.target.is_empty() {
        b.text(PAD, room, &m.target, SMALL, Tone::Muted, true);
        b.y += 2.0;
    }
    if !m.answer.is_empty() {
        let lines = wrap(&m.answer, room, TEXT_SIZE);
        let skipped = lines.len().saturating_sub(CARD_ANSWER_LINES);
        if skipped > 0 {
            b.text(PAD, room, "\u{2026}", TEXT_SIZE, Tone::Muted, true);
        }
        for line in lines.into_iter().skip(skipped) {
            b.ops.push(Op::Text {
                x: PAD,
                y: b.y + LINE_H - 4.0,
                size: TEXT_SIZE,
                bold: false,
                tone: Tone::Text,
                text: line,
                verbatim: true,
                align: Align::Start,
            });
            b.y += LINE_H;
        }
        b.y += 2.0;
        for link in &m.sources {
            b.link(room, link);
        }
    } else if m.card.is_none() && m.busy {
        b.text(PAD, room, "Working...", TEXT_SIZE, Tone::Muted, false);
    }
    if let Some(card) = &m.card {
        b.y += 2.0;
        card_layout(&mut b, card, true);
    }
    if let Some(n) = &m.notice {
        let (text, error) = notice_text(n);
        b.text(
            PAD,
            room,
            &text,
            TEXT_SIZE,
            if error { Tone::Warn } else { Tone::Muted },
            true,
        );
    }
    // The foot: Stop while it runs, and Open in pane.
    b.y += 2.0;
    let mut x = PAD;
    if m.busy {
        let r = Rect::new(x, b.y, x + 52.0, b.y + BUTTON_H);
        b.ops.push(Op::Rect(r, Fill::Button));
        b.ops.push(Op::Text {
            x: r.center().x,
            y: r.y0 + 15.0,
            size: SMALL + 0.5,
            bold: false,
            tone: Tone::Text,
            text: "Stop".to_owned(),
            verbatim: false,
            align: Align::Center,
        });
        b.regions.push(Region {
            rect: r,
            action: AssistantAction::Stop,
            help: "Stops the request now",
            id: "assistant.stop",
        });
        x = r.x1 + 6.0;
    }
    let label = "Open in pane".to_owned();
    let w = (label.chars().count() as f64 * f64::from(SMALL) * ADVANCE + 18.0).max(52.0);
    let r = Rect::new(x, b.y, x + w, b.y + BUTTON_H);
    b.ops.push(Op::Rect(r, Fill::Button));
    b.ops.push(Op::Text {
        x: r.center().x,
        y: r.y0 + 15.0,
        size: SMALL + 0.5,
        bold: false,
        tone: Tone::Text,
        text: label,
        verbatim: false,
        align: Align::Center,
    });
    extras.push(Extra {
        rect: r,
        action: InlineCardAction::OpenInPane,
        help: "Shows this request in the Assistant pane",
        id: "assistant.inline.open",
    });
    b.y += BUTTON_H + PAD;
    CardLayout {
        height: b.y,
        ops: b.ops,
        regions: b.regions,
        extras,
    }
}

/// The compact card of an inline request.
#[derive(Debug, Clone)]
pub struct InlineCardView {
    st: SeqTheme,
    model: InlineCardModel,
    lay: CardLayout,
    at: Point,
    window: Size,
    /// The row under the pointer: a region (`Ok`) or an extra (`Err`).
    hover: Option<Result<usize, usize>>,
}

impl InlineCardView {
    /// A card opened at `at` in a window of size `window` (logical pixels).
    pub fn new(theme: Theme, model: InlineCardModel, at: Point, window: Size) -> Self {
        let lay = layout(&model);
        Self {
            st: SeqTheme::from_theme(&theme),
            model,
            lay,
            at,
            window,
            hover: None,
        }
    }

    /// Switches to `theme`.
    pub fn set_theme(&mut self, theme: Theme) {
        self.st = SeqTheme::from_theme(&theme);
    }

    /// Tells the card the size of its window (it stays inside).
    pub fn set_window(&mut self, window: Size) {
        self.window = window;
    }

    /// What the card shows.
    pub fn model(&self) -> &InlineCardModel {
        &self.model
    }

    /// Hands the card what it shows now; true when it changed.
    pub fn set_model(&mut self, model: InlineCardModel) -> bool {
        if self.model == model {
            return false;
        }
        self.lay = layout(&model);
        self.model = model;
        self.hover = None;
        true
    }

    /// Where the card sits: at the anchor, moved in when it would leave the window.
    pub fn rect(&self) -> Rect {
        let h = self.lay.height;
        let x = self
            .at
            .x
            .min(self.window.width - CARD_WIDTH - MARGIN)
            .max(MARGIN);
        let y = self.at.y.min(self.window.height - h - MARGIN).max(MARGIN);
        Rect::new(x, y, x + CARD_WIDTH, y + h)
    }

    fn local(&self, pos: Point) -> Point {
        let o = self.rect().origin();
        Point::new(pos.x - o.x, pos.y - o.y)
    }

    fn row_at(&self, pos: Point) -> Option<Result<usize, usize>> {
        if !self.rect().contains(pos) {
            return None;
        }
        let p = self.local(pos);
        if let Some(i) = self.lay.extras.iter().position(|e| e.rect.contains(p)) {
            return Some(Err(i));
        }
        self.lay
            .regions
            .iter()
            .position(|r| r.rect.contains(p))
            .map(Ok)
    }

    /// The rectangle of the button that runs `pick`, in window coordinates (tests).
    pub fn find_button(&self, pick: impl Fn(&InlineCardAction) -> bool) -> Option<Rect> {
        let o = self.rect().origin().to_vec2();
        for e in &self.lay.extras {
            if pick(&e.action) {
                return Some(e.rect + o);
            }
        }
        for r in &self.lay.regions {
            if pick(&InlineCardAction::Assistant(r.action.clone())) {
                return Some(r.rect + o);
            }
        }
        None
    }

    /// The hover help of the card's controls.
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        let o = self.rect().origin().to_vec2();
        match self.row_at(pos)? {
            Err(i) => {
                let e = &self.lay.extras[i];
                Some(Help::new(e.rect + o, e.help).id(e.id))
            }
            Ok(i) => {
                let r = &self.lay.regions[i];
                Some(Help::new(r.rect + o, r.help).id(r.id))
            }
        }
    }

    /// Whether `pos` is on the card (the app lets every other pointer event through).
    pub fn contains(&self, pos: Point) -> bool {
        self.rect().contains(pos)
    }

    /// Handles a pointer event on the card. A press on a button gives its action; any event on
    /// the card is used up (`true` second value).
    pub fn handle(&mut self, event: &UiEvent) -> (Option<InlineCardAction>, bool) {
        match event {
            UiEvent::PointerMove { pos, .. } => {
                let now = self.row_at(*pos);
                let moved = now != self.hover;
                self.hover = now;
                (None, moved || self.contains(*pos))
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } => match self.row_at(*pos) {
                Some(Err(i)) => (Some(self.lay.extras[i].action.clone()), true),
                Some(Ok(i)) => (
                    Some(InlineCardAction::Assistant(
                        self.lay.regions[i].action.clone(),
                    )),
                    true,
                ),
                None => (None, self.contains(*pos)),
            },
            UiEvent::PointerDown { pos, .. }
            | UiEvent::PointerUp { pos, .. }
            | UiEvent::Wheel { pos, .. } => (None, self.contains(*pos)),
            _ => (None, false),
        }
    }

    /// Paints the card (logical units).
    pub fn paint(&self, c: &mut dyn Canvas) {
        let r = self.rect();
        let panel = RoundedRect::from_rect(r, 8.0);
        c.fill_with(panel, self.st.base.browser_bg);
        c.stroke_with(panel, 1.0, self.st.base.section_line);
        c.push_transform(vello::kurbo::Affine::translate(r.origin().to_vec2()));
        for op in &self.lay.ops {
            paint_op(&self.st, c, op);
        }
        let ring = |c: &mut dyn Canvas, rect: Rect| {
            c.stroke_with(
                RoundedRect::from_rect(rect.inset(1.0), 3.0),
                1.0,
                tone_color(&self.st, Tone::Link).with_alpha(0.5),
            );
        };
        match self.hover {
            Some(Err(i)) => ring(c, self.lay.extras[i].rect),
            Some(Ok(i)) => ring(c, self.lay.regions[i].rect),
            None => {}
        }
        c.pop_transform();
    }
}
