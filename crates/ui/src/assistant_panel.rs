//! The Assistant pane: the conversation with the assistant, its proposal cards and the composer.
//!
//! The pane owns no conversation. The app hands it an [`AssistantModel`] (plain data: the lines
//! of the conversation, the cards' states, the context chips, the status) and the pane lays it
//! out, paints it and turns clicks and keys into [`AssistantAction`]s for the app
//! ([`crate::UiAction::Assistant`]). It owns only what the user is doing right now: the text in
//! the composer, the scroll position, the hover.
//!
//! * **Message list**: what the user wrote, what the assistant wrote (streamed text grows in
//!   place), a quiet line for the tools it used ("Read the song . Drafted a proposal"), the cost
//!   of each request and how a request ended (stopped, a limit, the key refused, offline...).
//!   A reply is plain text; a web address in it is just text, never a link that opens.
//! * **Proposal cards**: title and summary, the items with checkboxes (the ones that take
//!   something away first and in red), what changes, what it touches (click to select or
//!   locate), Preview / Accept / Reject, the "the song changed" note, and for a stale card why,
//!   with "Ask again".
//! * **Composer**: a few lines of text, the context chips (removable), Send, and Stop while a
//!   request runs. Enter sends, Shift+Enter breaks the line, Esc stops a running request.
//!
//! Layout is computed once per model, width and scroll-independent, into a list of drawing
//! operations and hit regions in content coordinates; painting and hit-testing share it.
//! Widths of text are estimated from the character count, so a recorded display list is the same
//! on every machine.

use crate::action::UiAction;
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::event::{Key, PointerButton, UiEvent};
use crate::i18n::{t, tf};
use crate::seq_paint::SeqTheme;
use crate::text_field::{FieldColors, TextField};
use crate::theme::Theme;
use crate::tooltip::Help;
use std::cell::{Cell, RefCell};
use vello::kurbo::{Affine, Point, Rect, RoundedRect};
use vello::peniko::Color;

/// The width of the docked pane in logical pixels.
pub const ASSISTANT_PANEL_WIDTH: f64 = 340.0;
/// The longest message the composer takes, in characters.
pub const COMPOSER_LIMIT: usize = 4_000;

const HEADER_H: f64 = 26.0;
pub(crate) const PAD: f64 = 8.0;
const COMPOSER_LINES: f64 = 3.0;
pub(crate) const LINE_H: f64 = 15.0;
pub(crate) const BUTTON_H: f64 = 22.0;
const SCROLL_STEP: f64 = 36.0;
/// The height of the line above the composer that says what the audio will be.
const CONFIRM_H: f64 = 22.0;
pub(crate) const TEXT_SIZE: f32 = 11.0;
pub(crate) const SMALL: f32 = 9.5;
/// The average advance of a character, as a fraction of the font size, for wrapping.
pub(crate) const ADVANCE: f64 = 0.56;

/// What the pane tells the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum AssistantAction {
    /// Send this message.
    Send(String),
    /// Stop the running request.
    Stop,
    /// Clear the conversation.
    Clear,
    /// Close the pane (or its window, when it is detached).
    Close,
    /// Open Settings > Assistant.
    OpenSettings,
    /// Remove the context chip at this position.
    RemoveChip(usize),
    /// Preview the checked items of a proposal.
    Preview(String),
    /// End the preview of a proposal.
    EndPreview(String),
    /// Accept the checked items of a proposal.
    Accept(String),
    /// Reject a proposal.
    Reject(String),
    /// Open a rejected proposal again.
    Reopen(String),
    /// Check or uncheck an item of a proposal.
    ToggleItem {
        /// The proposal.
        proposal: String,
        /// The item.
        item: String,
    },
    /// Send the failure of a stale proposal and a fresh summary to the assistant.
    AskAgain(String),
    /// Select or show what a proposal touches.
    Locate {
        /// What kind of thing.
        kind: TouchKind,
        /// Its alias (`t3`, `d12`, `c41`).
        key: String,
    },
    /// Ask the assistant to go on (an answer that ran into its length limit).
    Continue,
    /// Open the built-in manual at this section (a citation of an answer; the anchor of the
    /// heading).
    OpenManual(String),
    /// Switch "Include audio" on or off for the next message.
    ToggleAudio,
    /// Send the message with the audio the line above the composer describes.
    ConfirmAudio,
    /// Drop the prepared audio: the message goes back to the composer.
    CancelAudio,
    /// Copy the text of a message to the clipboard (the pane does it).
    CopyText(String),
    /// Put the text of a message in the composer, to change and send again (the pane does it).
    EditMessage(String),
}

/// What a touches chip stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchKind {
    /// A track.
    Track,
    /// A device.
    Device,
    /// A clip.
    Clip,
}

/// One checkable item of a card.
#[derive(Debug, Clone, PartialEq)]
pub struct CardItem {
    /// The item id (`i1`).
    pub id: String,
    /// Its title (the model's words).
    pub title: String,
    /// It takes something away: shown first and in red.
    pub destructive: bool,
    /// It is checked.
    pub checked: bool,
    /// It is in the song already.
    pub applied: bool,
}

/// One touches chip of a card.
#[derive(Debug, Clone, PartialEq)]
pub struct TouchChip {
    /// What kind of thing.
    pub kind: TouchKind,
    /// The alias.
    pub key: String,
    /// What the chip says (the thing's name).
    pub label: String,
}

/// Where a card stands.
#[derive(Debug, Clone, PartialEq)]
pub enum CardState {
    /// Waiting for the user.
    Open,
    /// The song shows it as a trial.
    Previewing,
    /// In the song.
    Accepted,
    /// Closed by the user; it can be opened again.
    Rejected,
    /// It no longer applies; the text says why.
    Stale(String),
    /// The proposal is not in this run any more (it came from the saved conversation).
    Gone,
}

/// A proposal card.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// The proposal (`p3`).
    pub id: String,
    /// The title.
    pub title: String,
    /// The summary (one or two sentences).
    pub summary: String,
    /// The items, destructive ones first.
    pub items: Vec<CardItem>,
    /// What changes, as `doc_compare` lines.
    pub diff: Vec<String>,
    /// The numbers the assistant measured before and after (the first line says the bars), already
    /// in the language of the interface; empty when it did not measure.
    pub measured: Vec<String>,
    /// What it touches.
    pub touches: Vec<TouchChip>,
    /// "The song changed since this was proposed; it still applies."
    pub rebased: bool,
    /// Where it stands.
    pub state: CardState,
    /// Why Preview and Accept do nothing now (recording).
    pub blocked: Option<String>,
}

/// What a request's end says.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// The user stopped it.
    Stopped,
    /// A limit was reached (what).
    Limit(String),
    /// The provider refused the key.
    Auth,
    /// Too many requests (retry-after seconds).
    RateLimit(Option<u64>),
    /// No connection.
    Offline,
    /// The model declined.
    Refusal,
    /// The answer ran into its length limit.
    MaxTokens,
    /// The provider is busy or failing.
    Overloaded,
    /// Anything else.
    Failed(String),
}

/// A section of the manual an answer cites, shown as a link under the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLink {
    /// What the link says (`Manual: Help Mode`, already in the language).
    pub label: String,
    /// The anchor of the heading it opens.
    pub section: String,
}

/// One line of the conversation.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// What the user wrote.
    User(String),
    /// What the assistant wrote.
    Assistant(String),
    /// The sections of the manual the answer above cites, as links that open the manual there.
    Sources(Vec<SourceLink>),
    /// The tools used (already in the language).
    Activity(Vec<String>),
    /// A proposal card.
    Card(Card),
    /// What a request cost.
    Cost {
        /// Input tokens.
        input: u64,
        /// Output tokens.
        output: u64,
        /// Dollars, when priced.
        cost: Option<f64>,
        /// The provider is this computer.
        local: bool,
    },
    /// How a request ended.
    End(Notice),
}

/// Whether the assistant can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneStatus {
    /// On, with a provider and the user's agreement.
    Ready,
    /// On, but no provider is set up (or not agreed to yet).
    NotSetUp,
}

/// The line that says what the audio of a message will be, and whether Send may go ahead.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioConfirm {
    /// What will go (already in the language): "Audio of the master, bars 25-40, 3.1 MB", or
    /// that it is being prepared, or why it failed.
    pub line: String,
    /// The audio is ready: Send sends the message with it.
    pub ready: bool,
}

/// The "Include audio" control of the composer. It is off for every new message and the app puts it
/// back off after each send: it is never sticky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AudioControl {
    /// Switched on for the next message.
    pub on: bool,
    /// Why it cannot be switched on (the provider takes neither audio nor pictures), already in
    /// the language; `None` when it can.
    pub disabled: Option<String>,
    /// While the audio is prepared or waits for the user's Send.
    pub confirm: Option<AudioConfirm>,
}

/// Everything the pane shows.
#[derive(Debug, Clone, PartialEq)]
pub struct AssistantModel {
    /// The conversation.
    pub lines: Vec<Line>,
    /// Whether the assistant can be used.
    pub status: PaneStatus,
    /// A request is running.
    pub busy: bool,
    /// The context chips (already in the language), removable.
    pub chips: Vec<String>,
    /// This run's cost and this month's, already formatted; empty when nothing was spent.
    pub totals: String,
    /// While no provider is set up: the composer searches the manual instead of asking the
    /// assistant, and the hits are shown below the notice.
    pub manual_search: bool,
    /// The "Include audio" control.
    pub audio: AudioControl,
}

impl Default for AssistantModel {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            status: PaneStatus::NotSetUp,
            busy: false,
            chips: Vec::new(),
            totals: String::new(),
            manual_search: false,
            audio: AudioControl::default(),
        }
    }
}

/// A dollar amount as the pane shows it.
pub fn money(usd: f64) -> String {
    if usd <= 0.0 {
        "$0".to_owned()
    } else if usd < 0.01 {
        "<$0.01".to_owned()
    } else if usd < 1.0 {
        format!("${usd:.3}")
    } else {
        format!("${usd:.2}")
    }
}

/// A token count as the pane shows it (`950`, `1.2k`, `15k`).
pub fn tokens(n: u64) -> String {
    if n < 1_000 {
        n.to_string()
    } else if n < 10_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        format!("{}k", n / 1_000)
    }
}

// ---------------------------------------------------------------------- layout

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Text,
    Muted,
    Red,
    Warn,
    Add,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fill {
    Bubble,
    Card,
    Button,
    ButtonOff,
    Chip,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Op {
    Rect(Rect, Fill),
    Frame(Rect, Tone),
    Text {
        x: f64,
        y: f64,
        size: f32,
        bold: bool,
        tone: Tone,
        text: String,
        verbatim: bool,
        align: Align,
    },
    Check(Rect, bool, Tone),
    /// A one pixel line from `x0` to `x1` at `y`.
    Line(f64, f64, f64, Tone),
}

impl Op {
    /// The vertical extent in content coordinates.
    fn span(&self) -> (f64, f64) {
        match self {
            Op::Rect(r, _) | Op::Frame(r, _) | Op::Check(r, _, _) => (r.y0, r.y1),
            Op::Text { y, size, .. } => (*y - f64::from(*size), *y + 4.0),
            Op::Line(_, _, y, _) => (*y, *y + 1.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Region {
    pub(crate) rect: Rect,
    pub(crate) action: AssistantAction,
    pub(crate) help: &'static str,
    pub(crate) id: &'static str,
}

#[derive(Debug, Default, Clone)]
struct Layout {
    height: f64,
    ops: Vec<Op>,
    regions: Vec<Region>,
}

/// Breaks `text` into lines of at most `width` pixels at `size` (estimated widths). Existing
/// line breaks stay; a word longer than a line is cut.
pub(crate) fn wrap(text: &str, width: f64, size: f32) -> Vec<String> {
    let per = (f64::from(size) * ADVANCE).max(1.0);
    let max = ((width / per).floor() as usize).max(4);
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let mut line = String::new();
        let mut len = 0usize;
        for word in raw.split_whitespace() {
            let mut word: Vec<char> = word.chars().collect();
            while word.len() > max {
                if len > 0 {
                    out.push(std::mem::take(&mut line));
                    len = 0;
                }
                out.push(word.drain(..max).collect());
            }
            let wl = word.len();
            if wl == 0 {
                continue;
            }
            if len > 0 && len + 1 + wl > max {
                out.push(std::mem::take(&mut line));
                len = 0;
            }
            if len > 0 {
                line.push(' ');
                len += 1;
            }
            line.extend(word);
            len += wl;
        }
        out.push(line);
    }
    out
}

pub(crate) struct Builder {
    pub(crate) width: f64,
    pub(crate) y: f64,
    pub(crate) ops: Vec<Op>,
    pub(crate) regions: Vec<Region>,
}

impl Builder {
    pub(crate) fn new(width: f64) -> Self {
        Self {
            width,
            y: PAD,
            ops: Vec::new(),
            regions: Vec::new(),
        }
    }

    /// Wrapped text starting at `x`, one line per `LINE_H`; moves `y` down.
    pub(crate) fn text(
        &mut self,
        x: f64,
        room: f64,
        text: &str,
        size: f32,
        tone: Tone,
        verbatim: bool,
    ) {
        for line in wrap(text, room, size) {
            self.ops.push(Op::Text {
                x,
                y: self.y + LINE_H - 4.0,
                size,
                bold: false,
                tone,
                text: line,
                verbatim,
                align: Align::Start,
            });
            self.y += LINE_H;
        }
    }

    fn button(
        &mut self,
        rect: Rect,
        label: &str,
        enabled: bool,
        action: AssistantAction,
        help: &'static str,
        id: &'static str,
    ) {
        self.ops.push(Op::Rect(
            rect,
            if enabled {
                Fill::Button
            } else {
                Fill::ButtonOff
            },
        ));
        self.ops.push(Op::Text {
            x: rect.center().x,
            y: rect.y0 + 15.0,
            size: SMALL + 0.5,
            bold: false,
            tone: if enabled { Tone::Text } else { Tone::Muted },
            text: label.to_owned(),
            verbatim: false,
            align: Align::Center,
        });
        if enabled {
            self.regions.push(Region {
                rect,
                action,
                help,
                id,
            });
        }
    }

    /// A link to a section of the manual: its label underlined, one row, a click opens it.
    pub(crate) fn link(&mut self, room: f64, link: &SourceLink) {
        let per = f64::from(TEXT_SIZE) * ADVANCE;
        let max = ((room / per).floor() as usize).max(8);
        let mut label: String = link.label.chars().take(max).collect();
        if link.label.chars().count() > max {
            label.pop();
            label.push('\u{2026}');
        }
        let w = (label.chars().count() as f64 * per).min(room);
        let rect = Rect::new(PAD, self.y, PAD + w, self.y + LINE_H);
        self.ops.push(Op::Text {
            x: PAD,
            y: self.y + LINE_H - 4.0,
            size: TEXT_SIZE,
            bold: false,
            tone: Tone::Link,
            text: label,
            verbatim: true,
            align: Align::Start,
        });
        self.ops
            .push(Op::Line(PAD, PAD + w, self.y + LINE_H - 2.0, Tone::Link));
        self.regions.push(Region {
            rect,
            action: AssistantAction::OpenManual(link.section.clone()),
            help: "Opens this section of the built-in manual",
            id: "assistant.source",
        });
        self.y += LINE_H;
    }

    /// A row of small links at the right edge, under a message; moves `y` down one small row.
    pub(crate) fn message_links(
        &mut self,
        items: &[(&'static str, AssistantAction, &'static str, &'static str)],
    ) {
        let per = f64::from(SMALL) * ADVANCE;
        let h = LINE_H - 2.0;
        let mut x = self.width - PAD;
        for (label, action, help, id) in items.iter().rev() {
            let shown = t(label);
            let w = shown.chars().count() as f64 * per + 4.0;
            let rect = Rect::new(x - w, self.y, x, self.y + h);
            self.ops.push(Op::Text {
                x: rect.x0 + 2.0,
                y: self.y + h - 4.0,
                size: SMALL,
                bold: false,
                tone: Tone::Muted,
                text: (*label).to_owned(),
                verbatim: false,
                align: Align::Start,
            });
            self.regions.push(Region {
                rect,
                action: action.clone(),
                help,
                id,
            });
            x -= w + 8.0;
        }
        self.y += h;
    }

    /// A row of buttons from the left; returns nothing, moves `y` down one button row.
    pub(crate) fn buttons(
        &mut self,
        x0: f64,
        items: Vec<(String, bool, AssistantAction, &'static str, &'static str)>,
    ) {
        let mut x = x0;
        for (label, enabled, action, help, id) in items {
            let w = (label.chars().count() as f64 * f64::from(SMALL) * ADVANCE + 18.0).max(52.0);
            self.button(
                Rect::new(x, self.y, x + w, self.y + BUTTON_H),
                &label,
                enabled,
                action,
                help,
                id,
            );
            x += w + 6.0;
        }
        self.y += BUTTON_H + 4.0;
    }
}

pub(crate) fn notice_text(n: &Notice) -> (String, bool) {
    match n {
        Notice::Stopped => (t("Stopped.").to_owned(), false),
        Notice::Limit(what) => (
            tf(
                "Stopped at the limit of {what}. Ask again to go on.",
                &[("what", what)],
            ),
            false,
        ),
        Notice::Auth => (
            t("The provider refused the key: check the key in Settings > Assistant.").to_owned(),
            true,
        ),
        Notice::RateLimit(Some(s)) => (
            tf(
                "Too many requests. Try again in {n} seconds.",
                &[("n", &s.to_string())],
            ),
            true,
        ),
        Notice::RateLimit(None) => (
            t("Too many requests. Try again in a moment.").to_owned(),
            true,
        ),
        Notice::Offline => (
            t("No connection to the provider: check your network or the address.").to_owned(),
            true,
        ),
        Notice::Refusal => (t("The model declined to answer.").to_owned(), true),
        Notice::MaxTokens => (
            t("The answer was cut short at its length limit. Continue?").to_owned(),
            false,
        ),
        Notice::Overloaded => (
            t("The provider is busy or failing. Try again in a moment.").to_owned(),
            true,
        ),
        Notice::Failed(why) => (tf("The request failed: {why}", &[("why", why)]), true),
    }
}

fn layout(model: &AssistantModel, width: f64) -> Layout {
    let mut b = Builder::new(width);
    let room = width - 2.0 * PAD;
    for line in &model.lines {
        match line {
            Line::User(text) => {
                let lines = wrap(text, room - 2.0 * PAD, TEXT_SIZE);
                let h = lines.len() as f64 * LINE_H + PAD;
                b.ops.push(Op::Rect(
                    Rect::new(PAD, b.y, width - PAD, b.y + h),
                    Fill::Bubble,
                ));
                let y = b.y;
                b.y += PAD / 2.0;
                for l in lines {
                    b.ops.push(Op::Text {
                        x: PAD * 1.5,
                        y: b.y + LINE_H - 4.0,
                        size: TEXT_SIZE,
                        bold: false,
                        tone: Tone::Text,
                        text: l,
                        verbatim: true,
                        align: Align::Start,
                    });
                    b.y += LINE_H;
                }
                b.y = y + h + 2.0;
                let mut items = vec![
                    (
                        "Copy",
                        AssistantAction::CopyText(text.clone()),
                        "Copies this message",
                        "assistant.copy",
                    ),
                    (
                        "Edit",
                        AssistantAction::EditMessage(text.clone()),
                        "Puts this message in the box below, to change and send again",
                        "assistant.edit",
                    ),
                ];
                if !model.busy && model.status == PaneStatus::Ready {
                    items.push((
                        "Send again",
                        AssistantAction::Send(text.clone()),
                        "Sends this message again",
                        "assistant.resend",
                    ));
                }
                b.message_links(&items);
                b.y += 4.0;
            }
            Line::Assistant(text) => {
                b.text(PAD, room, text, TEXT_SIZE, Tone::Text, true);
                b.y += 2.0;
                b.message_links(&[(
                    "Copy",
                    AssistantAction::CopyText(text.clone()),
                    "Copies this answer",
                    "assistant.copy",
                )]);
                b.y += 4.0;
            }
            Line::Sources(links) => {
                for link in links {
                    b.link(room, link);
                }
                b.y += 4.0;
            }
            Line::Activity(labels) => {
                b.text(
                    PAD,
                    room,
                    &labels.join(" \u{b7} "),
                    SMALL,
                    Tone::Muted,
                    true,
                );
                b.y += 4.0;
            }
            Line::Cost {
                input,
                output,
                cost,
                local,
            } => {
                let words = if *local {
                    tf(
                        "{input} tokens in, {output} out \u{b7} this computer",
                        &[("input", &tokens(*input)), ("output", &tokens(*output))],
                    )
                } else if let Some(c) = cost {
                    tf(
                        "{input} tokens in, {output} out \u{b7} {cost}",
                        &[
                            ("input", &tokens(*input)),
                            ("output", &tokens(*output)),
                            ("cost", &money(*c)),
                        ],
                    )
                } else {
                    tf(
                        "{input} tokens in, {output} out",
                        &[("input", &tokens(*input)), ("output", &tokens(*output))],
                    )
                };
                b.text(PAD, room, &words, SMALL, Tone::Muted, true);
                b.y += 6.0;
            }
            Line::End(n) => {
                let (text, error) = notice_text(n);
                b.text(
                    PAD,
                    room,
                    &text,
                    TEXT_SIZE,
                    if error { Tone::Warn } else { Tone::Muted },
                    true,
                );
                if matches!(n, Notice::Auth) {
                    b.buttons(
                        PAD,
                        vec![(
                            t_owned("Open Settings"),
                            true,
                            AssistantAction::OpenSettings,
                            "Opens Settings > Assistant",
                            "assistant.settings",
                        )],
                    );
                }
                if matches!(n, Notice::MaxTokens) {
                    b.buttons(
                        PAD,
                        vec![(
                            t_owned("Continue"),
                            true,
                            AssistantAction::Continue,
                            "Asks the assistant to go on from where it stopped",
                            "assistant.continue",
                        )],
                    );
                }
                b.y += 4.0;
            }
            Line::Card(card) => card_layout(&mut b, card, false),
        }
    }
    b.y += PAD;
    Layout {
        height: b.y,
        ops: b.ops,
        regions: b.regions,
    }
}

pub(crate) fn card_layout(b: &mut Builder, c: &Card, compact: bool) {
    let x0 = PAD;
    let inner = x0 + PAD;
    let room = b.width - 4.0 * PAD;
    let top = b.y;
    let first_op = b.ops.len();
    b.y += PAD / 2.0;
    b.ops.push(Op::Text {
        x: inner,
        y: b.y + LINE_H - 4.0,
        size: TEXT_SIZE + 0.5,
        bold: true,
        tone: Tone::Text,
        text: c.title.clone(),
        verbatim: true,
        align: Align::Start,
    });
    b.y += LINE_H + 2.0;
    if !c.summary.is_empty() {
        b.text(inner, room, &c.summary, TEXT_SIZE, Tone::Muted, true);
        b.y += 2.0;
    }
    for item in c.items.iter().filter(|_| !compact) {
        let box_rect = Rect::new(inner, b.y + 2.0, inner + 11.0, b.y + 13.0);
        let tone = if item.destructive {
            Tone::Red
        } else {
            Tone::Text
        };
        b.ops
            .push(Op::Check(box_rect, item.checked || item.applied, tone));
        let lines = wrap(&item.title, room - 18.0, TEXT_SIZE);
        let h = lines.len() as f64 * LINE_H;
        let row = Rect::new(inner, b.y, b.width - 2.0 * PAD, b.y + h);
        for l in lines {
            b.ops.push(Op::Text {
                x: inner + 17.0,
                y: b.y + LINE_H - 4.0,
                size: TEXT_SIZE,
                bold: false,
                tone: if item.applied { Tone::Muted } else { tone },
                text: l,
                verbatim: true,
                align: Align::Start,
            });
            b.y += LINE_H;
        }
        if !item.applied && c.state != CardState::Gone {
            b.regions.push(Region {
                rect: row,
                action: AssistantAction::ToggleItem {
                    proposal: c.id.clone(),
                    item: item.id.clone(),
                },
                help: "Check or uncheck this part of the proposal",
                id: "assistant.card.item",
            });
        }
    }
    if !c.diff.is_empty() && !compact {
        b.y += 2.0;
        b.ops.push(Op::Text {
            x: inner,
            y: b.y + LINE_H - 4.0,
            size: SMALL,
            bold: true,
            tone: Tone::Muted,
            text: t_owned("What changes"),
            verbatim: true,
            align: Align::Start,
        });
        b.y += LINE_H;
        for d in c.diff.iter().take(40) {
            let tone = match d.trim_start().chars().next() {
                Some('+') => Tone::Add,
                Some('-') => Tone::Red,
                _ => Tone::Muted,
            };
            for (i, l) in wrap(d, room, SMALL).into_iter().enumerate() {
                b.ops.push(Op::Text {
                    x: inner + if i == 0 { 0.0 } else { 8.0 },
                    y: b.y + LINE_H - 4.0,
                    size: SMALL,
                    bold: false,
                    tone,
                    text: l,
                    verbatim: true,
                    align: Align::Start,
                });
                b.y += LINE_H - 2.0;
            }
        }
        if c.diff.len() > 40 {
            b.text(
                inner,
                room,
                &tf("and {n} more", &[("n", &(c.diff.len() - 40).to_string())]),
                SMALL,
                Tone::Muted,
                true,
            );
        }
    }
    if !c.measured.is_empty() && !compact {
        b.y += 2.0;
        b.ops.push(Op::Text {
            x: inner,
            y: b.y + LINE_H - 4.0,
            size: SMALL,
            bold: true,
            tone: Tone::Muted,
            text: t_owned("Measured"),
            verbatim: true,
            align: Align::Start,
        });
        b.y += LINE_H;
        for line in c.measured.iter().take(12) {
            for (i, l) in wrap(line, room, SMALL).into_iter().enumerate() {
                b.ops.push(Op::Text {
                    x: inner + if i == 0 { 0.0 } else { 8.0 },
                    y: b.y + LINE_H - 4.0,
                    size: SMALL,
                    bold: false,
                    tone: Tone::Muted,
                    text: l,
                    verbatim: true,
                    align: Align::Start,
                });
                b.y += LINE_H - 2.0;
            }
        }
    }
    if !c.touches.is_empty() && !compact {
        b.y += 4.0;
        let mut x = inner;
        for chip in c.touches.iter().take(12) {
            let w =
                (chip.label.chars().count() as f64 * f64::from(SMALL) * ADVANCE + 12.0).min(room);
            if x + w > b.width - 2.0 * PAD && x > inner {
                x = inner;
                b.y += 20.0;
            }
            let r = Rect::new(x, b.y, x + w, b.y + 17.0);
            b.ops.push(Op::Rect(r, Fill::Chip));
            b.ops.push(Op::Text {
                x: r.x0 + 6.0,
                y: r.y0 + 12.0,
                size: SMALL,
                bold: false,
                tone: Tone::Text,
                text: chip.label.clone(),
                verbatim: true,
                align: Align::Start,
            });
            b.regions.push(Region {
                rect: r,
                action: AssistantAction::Locate {
                    kind: chip.kind,
                    key: chip.key.clone(),
                },
                help: "Selects this in the song",
                id: "assistant.card.touch",
            });
            x += w + 4.0;
        }
        b.y += 21.0;
    }
    if c.rebased {
        b.text(
            inner,
            room,
            t("The song changed since this was proposed; it still applies."),
            SMALL,
            Tone::Muted,
            true,
        );
    }
    match &c.state {
        CardState::Stale(why) => {
            b.text(
                inner,
                room,
                &tf("This no longer applies: {why}", &[("why", why)]),
                SMALL,
                Tone::Warn,
                true,
            );
            b.buttons(
                inner,
                vec![(
                    t_owned("Ask again"),
                    true,
                    AssistantAction::AskAgain(c.id.clone()),
                    "Sends the failure and a fresh summary of the song to the assistant",
                    "assistant.card.ask_again",
                )],
            );
        }
        CardState::Gone => {
            b.text(
                inner,
                room,
                t("From an earlier session: ask again to get it back."),
                SMALL,
                Tone::Muted,
                true,
            );
        }
        CardState::Accepted => {
            b.text(inner, room, t("Accepted"), SMALL, Tone::Add, true);
        }
        CardState::Rejected => {
            b.buttons(
                inner,
                vec![(
                    t_owned("Open again"),
                    true,
                    AssistantAction::Reopen(c.id.clone()),
                    "Opens this proposal again",
                    "assistant.card.reopen",
                )],
            );
        }
        CardState::Open | CardState::Previewing => {
            let previewing = c.state == CardState::Previewing;
            let any = c.items.iter().any(|i| i.checked && !i.applied);
            let live = c.blocked.is_none() && any;
            let (label, action, help, id) = if previewing {
                (
                    t("End preview"),
                    AssistantAction::EndPreview(c.id.clone()),
                    "Puts the song back as it was",
                    "assistant.card.end_preview",
                )
            } else {
                (
                    t("Preview"),
                    AssistantAction::Preview(c.id.clone()),
                    "Tries the checked parts in the song without keeping them",
                    "assistant.card.preview",
                )
            };
            b.buttons(
                inner,
                vec![
                    (
                        label.to_owned(),
                        live || (previewing && c.blocked.is_none()),
                        action,
                        help,
                        id,
                    ),
                    (
                        t_owned("Accept"),
                        live,
                        AssistantAction::Accept(c.id.clone()),
                        "Puts the checked parts in the song as one undo step",
                        "assistant.card.accept",
                    ),
                    (
                        t_owned("Reject"),
                        true,
                        AssistantAction::Reject(c.id.clone()),
                        "Closes this proposal; it stays here and can be opened again",
                        "assistant.card.reject",
                    ),
                ],
            );
            if let Some(why) = &c.blocked {
                b.text(inner, room, why, SMALL, Tone::Warn, true);
            }
        }
    }
    let bottom = b.y + PAD / 2.0;
    // The compact card sits in a frame of its own.
    if !compact {
        let frame = Rect::new(x0, top, b.width - PAD, bottom);
        b.ops.insert(first_op, Op::Rect(frame, Fill::Card));
        b.ops.insert(first_op + 1, Op::Frame(frame, Tone::Muted));
    }
    b.y = bottom + 8.0;
}

// ---------------------------------------------------------------------- the view

/// The Assistant pane.
pub struct AssistantView {
    st: SeqTheme,
    bounds: Rect,
    scale: f64,
    model: AssistantModel,
    layout: RefCell<Option<(f64, Layout)>>,
    scroll: Cell<f64>,
    /// Keep the end of the conversation in view (until the user scrolls up).
    follow: Cell<bool>,
    composer: TextField,
    focused: bool,
    dragging: bool,
    hover: Option<usize>,
    repaint: Cell<bool>,
}

impl AssistantView {
    /// A pane with an empty conversation.
    pub fn new(theme: Theme) -> Self {
        Self {
            st: SeqTheme::from_theme(&theme),
            bounds: Rect::new(0.0, 0.0, ASSISTANT_PANEL_WIDTH, 600.0),
            scale: 1.0,
            model: AssistantModel::default(),
            layout: RefCell::new(None),
            scroll: Cell::new(0.0),
            follow: Cell::new(true),
            composer: TextField::new("", COMPOSER_LIMIT, true).wrapped(),
            focused: false,
            dragging: false,
            hover: None,
            repaint: Cell::new(true),
        }
    }

    /// Switches to `theme` (the next paint uses it).
    pub fn set_theme(&mut self, theme: Theme) {
        self.st = SeqTheme::from_theme(&theme);
        self.repaint.set(true);
    }

    /// Whether something the pane shows changed since the last paint.
    pub fn needs_repaint(&self) -> bool {
        self.repaint.get()
    }

    /// Where the pane is, in window logical pixels.
    pub fn set_bounds(&mut self, bounds: Rect) {
        if bounds != self.bounds {
            if (bounds.width() - self.bounds.width()).abs() > 0.5 {
                *self.layout.borrow_mut() = None;
            }
            self.bounds = bounds;
            self.repaint.set(true);
        }
    }

    /// Where the pane is.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Display scale factor (the pane paints in logical units).
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.max(0.1);
    }

    /// Whether the pane has the keyboard.
    pub fn set_focused(&mut self, focused: bool) {
        if self.focused != focused {
            self.focused = focused;
            self.repaint.set(true);
        }
    }

    /// The pane takes typed text while it has the keyboard and has a composer: ready to ask the
    /// assistant, or searching the manual while no provider is set up.
    pub fn is_text_owner(&self) -> bool {
        self.focused && self.has_composer()
    }

    /// Whether the composer is there (ready, or searching the manual).
    fn has_composer(&self) -> bool {
        self.model.status == PaneStatus::Ready
            || (self.model.status == PaneStatus::NotSetUp && self.model.manual_search)
    }

    /// The height of the notice above the conversation while no provider is set up and the pane
    /// still shows manual hits.
    fn banner_h(&self) -> f64 {
        if self.model.status == PaneStatus::NotSetUp && self.model.manual_search {
            64.0 + BUTTON_H + PAD
        } else {
            0.0
        }
    }

    /// The model shown.
    pub fn model(&self) -> &AssistantModel {
        &self.model
    }

    /// Shows a new model. The conversation scrolls to its end when it grew and the user has not
    /// scrolled away.
    pub fn set_model(&mut self, model: AssistantModel) {
        if model == self.model {
            return;
        }
        self.model = model;
        *self.layout.borrow_mut() = None;
        self.repaint.set(true);
    }

    /// Scrolls the conversation to its end and keeps it there as it grows.
    pub fn follow_end(&mut self) {
        self.follow.set(true);
        self.repaint.set(true);
    }

    /// The text in the composer.
    pub fn composer_text(&self) -> &str {
        self.composer.text()
    }

    /// Puts text in the composer (the caret at its end).
    pub fn set_composer_text(&mut self, text: &str) {
        self.composer.set_text(text);
        self.repaint.set(true);
    }

    // ------------------------------------------------------------ geometry

    fn footer_h(&self) -> f64 {
        if !self.has_composer() {
            return 0.0;
        }
        let chips = if self.model.chips.is_empty() {
            0.0
        } else {
            22.0
        };
        let confirm = if self.model.audio.confirm.is_some() {
            CONFIRM_H
        } else {
            0.0
        };
        confirm + chips + COMPOSER_LINES * LINE_H + 12.0 + BUTTON_H + 8.0
    }

    /// The conversation's area.
    fn list_rect(&self) -> Rect {
        let b = self.bounds;
        Rect::new(
            b.x0,
            b.y0 + HEADER_H + self.banner_h(),
            b.x1,
            (b.y1 - self.footer_h()).max(b.y0 + HEADER_H + self.banner_h() + 1.0),
        )
    }

    fn composer_rect(&self) -> Rect {
        let b = self.bounds;
        let bottom = b.y1 - BUTTON_H - 12.0;
        Rect::new(
            b.x0 + PAD,
            bottom - COMPOSER_LINES * LINE_H - 6.0,
            b.x1 - PAD,
            bottom,
        )
    }

    fn send_rect(&self) -> Rect {
        let b = self.bounds;
        Rect::new(
            b.x1 - PAD - 62.0,
            b.y1 - BUTTON_H - 6.0,
            b.x1 - PAD,
            b.y1 - 6.0,
        )
    }

    /// The "Include audio" toggle, left of Send.
    fn audio_rect(&self) -> Rect {
        let send = self.send_rect();
        let label = t("Include audio");
        let w = label.chars().count() as f64 * f64::from(SMALL) * ADVANCE + 22.0;
        Rect::new(send.x0 - 6.0 - w, send.y0, send.x0 - 6.0, send.y1)
    }

    /// The line above the composer: what the audio will be.
    fn confirm_rect(&self) -> Rect {
        let c = self.composer_rect();
        let chips = if self.model.chips.is_empty() {
            0.0
        } else {
            22.0
        };
        let y1 = c.y0 - 3.0 - chips;
        Rect::new(c.x0, y1 - 18.0, c.x1, y1)
    }

    /// Cancel, at the right end of the confirm line.
    fn cancel_audio_rect(&self) -> Rect {
        let r = self.confirm_rect();
        Rect::new(r.x1 - 54.0, r.y0, r.x1, r.y1)
    }

    fn chip_rects(&self) -> Vec<Rect> {
        let c = self.composer_rect();
        let mut x = c.x0;
        let y = c.y0 - 21.0;
        self.model
            .chips
            .iter()
            .map(|label| {
                let w = (label.chars().count() as f64 * f64::from(SMALL) * ADVANCE + 26.0)
                    .min(self.bounds.width() - 2.0 * PAD);
                let r = Rect::new(x, y, x + w, y + 17.0);
                x += w + 4.0;
                r
            })
            .collect()
    }

    fn with_layout<R>(&self, f: impl FnOnce(&Layout) -> R) -> R {
        let width = self.bounds.width();
        let mut cache = self.layout.borrow_mut();
        let fresh = matches!(&*cache, Some((w, _)) if (*w - width).abs() < 0.5);
        if !fresh {
            *cache = Some((width, layout(&self.model, width)));
        }
        match cache.as_ref() {
            Some((_, l)) => f(l),
            None => f(&Layout::default()),
        }
    }

    fn max_scroll(&self, content: f64) -> f64 {
        (content - self.list_rect().height()).max(0.0)
    }

    /// The scroll offset to paint at: pinned to the end while following.
    fn scroll_now(&self, content: f64) -> f64 {
        let max = self.max_scroll(content);
        let s = if self.follow.get() {
            max
        } else {
            self.scroll.get().clamp(0.0, max)
        };
        self.scroll.set(s);
        s
    }

    /// The region under a window point.
    fn region_at(&self, pos: Point) -> Option<usize> {
        let list = self.list_rect();
        if !list.contains(pos) {
            return None;
        }
        self.with_layout(|l| {
            let y = pos.y - list.y0 + self.scroll_now(l.height);
            let p = Point::new(pos.x - list.x0, y);
            l.regions.iter().position(|r| r.rect.contains(p))
        })
    }

    /// The action of the region under `pos`, for tests.
    pub fn action_at(&self, pos: Point) -> Option<AssistantAction> {
        let i = self.region_at(pos)?;
        self.with_layout(|l| l.regions.get(i).map(|r| r.action.clone()))
    }

    /// The window rectangle of the first region whose action satisfies `pick`, if it is in view.
    pub fn find_region(&self, pick: impl Fn(&AssistantAction) -> bool) -> Option<Rect> {
        let list = self.list_rect();
        self.with_layout(|l| {
            let s = self.scroll_now(l.height);
            l.regions.iter().find(|r| pick(&r.action)).and_then(|r| {
                let rect = shift(r.rect, list.x0, list.y0 - s);
                (rect.y0 >= list.y0 && rect.y1 <= list.y1).then_some(rect)
            })
        })
    }

    /// The window rectangle of the Send (or Stop) button.
    pub fn send_button(&self) -> Rect {
        self.send_rect()
    }

    /// The window rectangle of the Clear button in the header, left of the close button.
    pub fn clear_button(&self) -> Rect {
        let close = self.close_button();
        Rect::new(close.x0 - 6.0 - 44.0, close.y0, close.x0 - 6.0, close.y1)
    }

    /// The window rectangle of the close button at the right end of the header.
    pub fn close_button(&self) -> Rect {
        let b = self.bounds;
        Rect::new(
            b.x1 - PAD - 20.0,
            b.y0 + 4.0,
            b.x1 - PAD,
            b.y0 + HEADER_H - 4.0,
        )
    }

    // ------------------------------------------------------------ events

    /// The hover help of the controls.
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        if self.clear_button().contains(pos) {
            return Some(
                Help::new(self.clear_button(), "Clears this conversation").id("assistant.clear"),
            );
        }
        if self.close_button().contains(pos) {
            return Some(
                Help::new(
                    self.close_button(),
                    "Closes the assistant; the conversation stays",
                )
                .id("assistant.close"),
            );
        }
        if self.model.status == PaneStatus::Ready && self.audio_rect().contains(pos) {
            let text = match &self.model.audio.disabled {
                Some(reason) => reason.clone(),
                None => "Sends the audio of the range with your next message only".to_owned(),
            };
            return Some(Help::new(self.audio_rect(), text).id("assistant.audio"));
        }
        if self.has_composer() && self.send_rect().contains(pos) {
            return Some(if self.model.busy {
                Help::new(self.send_rect(), "Stops the request now").id("assistant.stop")
            } else {
                Help::new(self.send_rect(), "Sends your message to the assistant")
                    .id("assistant.send")
            });
        }
        let i = self.region_at(pos)?;
        let list = self.list_rect();
        self.with_layout(|l| {
            let r = l.regions.get(i)?;
            let s = self.scroll_now(l.height);
            let rect = shift(r.rect, list.x0, list.y0 - s);
            Some(Help::new(rect, r.help).id(r.id))
        })
    }

    fn send(&mut self, out: &mut Vec<UiAction>) {
        if let Some(confirm) = &self.model.audio.confirm {
            // The message is waiting for its audio: Send goes ahead once it is ready.
            if confirm.ready {
                out.push(UiAction::Assistant(AssistantAction::ConfirmAudio));
            }
            return;
        }
        let text = self.composer.text().trim().to_owned();
        if text.is_empty() || self.model.busy {
            return;
        }
        self.composer.set_text("");
        self.follow.set(true);
        out.push(UiAction::Assistant(AssistantAction::Send(text)));
        self.repaint.set(true);
    }

    /// Handles an event; the actions go to the app.
    pub fn handle(&mut self, event: &UiEvent) -> Vec<UiAction> {
        let mut out = Vec::new();
        let ready = self.has_composer();
        match event {
            UiEvent::PointerMove { pos, .. } => {
                let hover = self.region_at(*pos);
                if hover != self.hover {
                    self.hover = hover;
                    self.repaint.set(true);
                }
                if self.dragging {
                    self.composer.drag(*pos);
                    self.repaint.set(true);
                }
            }
            UiEvent::PointerLeave => {
                if self.hover.take().is_some() {
                    self.repaint.set(true);
                }
            }
            UiEvent::PointerUp {
                button: PointerButton::Primary,
                ..
            } => self.dragging = false,
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                modifiers,
                clicks,
            } => {
                if self.clear_button().contains(*pos) {
                    out.push(UiAction::Assistant(AssistantAction::Clear));
                } else if self.close_button().contains(*pos) {
                    out.push(UiAction::Assistant(AssistantAction::Close));
                } else if ready && self.send_rect().contains(*pos) {
                    if self.model.busy {
                        out.push(UiAction::Assistant(AssistantAction::Stop));
                    } else {
                        self.send(&mut out);
                    }
                } else if self.model.status == PaneStatus::Ready
                    && self.model.audio.confirm.is_some()
                    && self.cancel_audio_rect().contains(*pos)
                {
                    out.push(UiAction::Assistant(AssistantAction::CancelAudio));
                } else if self.model.status == PaneStatus::Ready
                    && !self.model.busy
                    && self.audio_rect().contains(*pos)
                {
                    out.push(UiAction::Assistant(AssistantAction::ToggleAudio));
                } else if ready
                    && let Some(i) = self.chip_rects().iter().position(|r| r.contains(*pos))
                {
                    out.push(UiAction::Assistant(AssistantAction::RemoveChip(i)));
                } else if ready && self.composer_rect().contains(*pos) {
                    self.composer.press(*pos, *clicks, modifiers.shift);
                    self.dragging = true;
                    self.repaint.set(true);
                } else if self.model.status == PaneStatus::NotSetUp
                    && self.open_settings_rect().contains(*pos)
                {
                    out.push(UiAction::Assistant(AssistantAction::OpenSettings));
                } else if let Some(i) = self.region_at(*pos) {
                    let action = self.with_layout(|l| l.regions.get(i).map(|r| r.action.clone()));
                    match action {
                        Some(AssistantAction::CopyText(text)) => crate::clipboard::write(&text),
                        Some(AssistantAction::EditMessage(text)) => {
                            self.composer.set_text(&text);
                            self.repaint.set(true);
                        }
                        Some(AssistantAction::Send(text)) => {
                            if !self.model.busy {
                                self.follow.set(true);
                                out.push(UiAction::Assistant(AssistantAction::Send(text)));
                            }
                        }
                        Some(a) => out.push(UiAction::Assistant(a)),
                        None => {}
                    }
                }
            }
            UiEvent::Wheel { delta, pos, .. } if self.list_rect().contains(*pos) => {
                let content = self.with_layout(|l| l.height);
                let max = self.max_scroll(content);
                let now = self.scroll_now(content);
                let next = (now - delta.y * SCROLL_STEP).clamp(0.0, max);
                self.scroll.set(next);
                self.follow.set(next >= max - 0.5);
                self.repaint.set(true);
            }
            UiEvent::Key {
                key,
                modifiers,
                pressed: true,
            } if ready => {
                if *key == Key::Escape && self.model.busy {
                    out.push(UiAction::Assistant(AssistantAction::Stop));
                } else if *key == Key::Escape && self.model.audio.confirm.is_some() {
                    out.push(UiAction::Assistant(AssistantAction::CancelAudio));
                } else if *key == Key::Enter && !modifiers.shift {
                    self.send(&mut out);
                } else if self.composer.handle_key(key, *modifiers).handled() {
                    self.repaint.set(true);
                }
            }
            UiEvent::Ime(ime) if ready && self.composer.handle_ime(ime) => {
                self.repaint.set(true);
            }
            _ => {}
        }
        out
    }

    fn open_settings_rect(&self) -> Rect {
        let b = self.bounds;
        Rect::new(
            b.x0 + PAD,
            b.y0 + HEADER_H + 64.0,
            b.x0 + PAD + 120.0,
            b.y0 + HEADER_H + 64.0 + BUTTON_H,
        )
    }

    // ------------------------------------------------------------ paint

    /// Draws the pane inside its bounds.
    pub fn paint(&self, c: &mut dyn Canvas) {
        self.repaint.set(false);
        c.push_transform(Affine::scale(self.scale));
        self.paint_logical(c);
        c.pop_transform();
    }

    fn fill(&self, fill: Fill) -> Color {
        fill_color(&self.st, fill)
    }

    fn paint_logical(&self, c: &mut dyn Canvas) {
        let t = &self.st.base;
        let b = self.bounds;
        c.fill_with(b, self.st.header);
        c.fill_with(Rect::new(b.x0, b.y0, b.x0 + 1.0, b.y1), self.st.separator);
        c.text(
            &TextRun::new("ASSISTANT", pt(b.x0 + PAD * 2.0, b.y0 + 17.0), 10.5, t.text).weight(700),
        );
        let clear = self.clear_button();
        c.fill_with(RoundedRect::from_rect(clear, 3.0), self.fill(Fill::Button));
        c.text(
            &TextRun::new(
                "Clear",
                pt(clear.center().x, clear.y0 + 13.0),
                SMALL,
                t.text_muted,
            )
            .align(Align::Center),
        );
        let close = self.close_button();
        c.fill_with(RoundedRect::from_rect(close, 3.0), self.fill(Fill::Button));
        c.text(
            &TextRun::verbatim(
                "\u{d7}",
                pt(close.center().x, close.y0 + 13.5),
                TEXT_SIZE + 1.0,
                t.text_muted,
            )
            .align(Align::Center),
        );
        if self.model.status == PaneStatus::NotSetUp {
            self.paint_not_set_up(c);
            if !self.model.manual_search {
                return;
            }
        }
        self.paint_list(c);
        self.paint_footer(c);
    }

    fn paint_not_set_up(&self, c: &mut dyn Canvas) {
        let t = &self.st.base;
        let b = self.bounds;
        let text = t_owned("Set up a provider in Settings > Assistant to start.");
        let mut y = b.y0 + HEADER_H + PAD;
        for line in wrap(&text, b.width() - 2.0 * PAD, TEXT_SIZE) {
            c.text(&TextRun::verbatim(
                line,
                pt(b.x0 + PAD, y + LINE_H - 4.0),
                TEXT_SIZE,
                t.text_muted,
            ));
            y += LINE_H;
        }
        let r = self.open_settings_rect();
        c.fill_with(RoundedRect::from_rect(r, 3.0), self.fill(Fill::Button));
        c.text(
            &TextRun::new(
                "Open Settings",
                pt(r.center().x, r.y0 + 15.0),
                SMALL + 0.5,
                t.text,
            )
            .align(Align::Center),
        );
    }

    fn paint_list(&self, c: &mut dyn Canvas) {
        let list = self.list_rect();
        self.with_layout(|l| {
            let scroll = self.scroll_now(l.height);
            c.push_clip(&list.into());
            c.push_transform(Affine::translate((list.x0, list.y0 - scroll)));
            let (top, bottom) = (scroll - LINE_H, scroll + list.height() + LINE_H);
            for op in &l.ops {
                // What is scrolled out of view is not drawn (a long conversation stays cheap).
                let (y0, y1) = op.span();
                if y1 >= top && y0 <= bottom {
                    self.paint_op(c, op);
                }
            }
            if let Some(h) = self.hover
                && let Some(r) = l.regions.get(h)
            {
                c.stroke_with(
                    RoundedRect::from_rect(r.rect.inset(1.0), 3.0),
                    1.0,
                    self.st.base.highlight.with_alpha(0.5),
                );
            }
            c.pop_transform();
            c.pop_clip();
            let max = self.max_scroll(l.height);
            if max > 0.0 {
                let frac = list.height() / l.height;
                let h = (list.height() * frac).max(16.0);
                let y = list.y0 + (list.height() - h) * (scroll / max);
                c.fill_with(
                    RoundedRect::new(list.x1 - 6.0, y, list.x1 - 3.0, y + h, 1.5),
                    self.st.base.text_muted.with_alpha(0.6),
                );
            }
        });
    }

    fn paint_op(&self, c: &mut dyn Canvas, op: &Op) {
        paint_op(&self.st, c, op);
    }

    fn paint_footer(&self, c: &mut dyn Canvas) {
        let t = &self.st.base;
        let b = self.bounds;
        let foot_top = self.list_rect().y1;
        c.fill_with(Rect::new(b.x0 + 1.0, foot_top, b.x1, b.y1), self.st.header);
        c.fill_with(
            Rect::new(b.x0 + 1.0, foot_top, b.x1, foot_top + 1.0),
            self.st.separator,
        );
        for (label, r) in self.model.chips.iter().zip(self.chip_rects()) {
            c.fill_with(RoundedRect::from_rect(r, 8.0), self.fill(Fill::Chip));
            c.text(&TextRun::verbatim(
                label.clone(),
                pt(r.x0 + 7.0, r.y0 + 12.0),
                SMALL,
                t.text,
            ));
            c.text(
                &TextRun::verbatim("\u{d7}", pt(r.x1 - 7.0, r.y0 + 12.0), SMALL, t.text_muted)
                    .align(Align::End),
            );
        }
        let comp = self.composer_rect();
        c.fill_with(RoundedRect::from_rect(comp, 3.0), t.lcd);
        let colors = FieldColors::of(t);
        if self.composer.is_empty() && !self.focused {
            c.text(&TextRun::new(
                if self.model.status == PaneStatus::Ready {
                    "Ask the assistant..."
                } else {
                    "Search the manual..."
                },
                pt(comp.x0 + 8.0, comp.y0 + 14.0),
                TEXT_SIZE,
                t.text_muted,
            ));
        } else {
            self.composer
                .paint(c, comp, TEXT_SIZE, LINE_H, colors, self.focused);
        }
        if let Some(confirm) = &self.model.audio.confirm {
            let r = self.confirm_rect();
            c.fill_with(RoundedRect::from_rect(r, 3.0), self.fill(Fill::Chip));
            let room = ((self.cancel_audio_rect().x0 - r.x0 - 10.0) / (f64::from(SMALL) * ADVANCE))
                .max(4.0) as usize;
            c.text(&TextRun::verbatim(
                clip_chars(&confirm.line, room),
                pt(r.x0 + 6.0, r.y0 + 12.5),
                SMALL,
                if confirm.ready { t.text } else { t.text_muted },
            ));
            c.text(
                &TextRun::new("Cancel", pt(r.x1 - 6.0, r.y0 + 12.5), SMALL, t.text_muted)
                    .align(Align::End),
            );
        }
        if self.model.status == PaneStatus::Ready {
            let r = self.audio_rect();
            let usable = self.model.audio.disabled.is_none() && !self.model.busy;
            let tone = if usable { t.text } else { t.text_muted };
            let boxr = Rect::new(
                r.x0 + 2.0,
                r.center().y - 5.0,
                r.x0 + 12.0,
                r.center().y + 5.0,
            );
            c.stroke_with(RoundedRect::from_rect(boxr, 2.0), 1.0, tone);
            if self.model.audio.on && usable {
                c.fill_with(RoundedRect::from_rect(boxr.inset(2.5), 1.0), tone);
            }
            c.text(&TextRun::new(
                "Include audio",
                pt(r.x0 + 18.0, r.center().y + 3.5),
                SMALL,
                tone,
            ));
        }
        let send = self.send_rect();
        let (label, enabled) = if self.model.busy {
            ("Stop", true)
        } else if let Some(confirm) = &self.model.audio.confirm {
            ("Send", confirm.ready)
        } else {
            (
                if self.model.status == PaneStatus::Ready {
                    "Send"
                } else {
                    "Search"
                },
                !self.composer.text().trim().is_empty(),
            )
        };
        c.fill_with(
            RoundedRect::from_rect(send, 3.0),
            self.fill(if enabled {
                Fill::Button
            } else {
                Fill::ButtonOff
            }),
        );
        c.text(
            &TextRun::new(
                label,
                pt(send.center().x, send.y0 + 15.0),
                SMALL + 0.5,
                if enabled { t.text } else { t.text_muted },
            )
            .align(Align::Center),
        );
        if !self.model.totals.is_empty() {
            c.text(&TextRun::verbatim(
                self.model.totals.clone(),
                pt(b.x0 + PAD, send.y0 + 15.0),
                SMALL,
                t.text_muted,
            ));
        }
    }
}

/// The colour of a tone of the pane's drawing operations.
pub(crate) fn tone_color(st: &SeqTheme, tone: Tone) -> Color {
    let t = &st.base;
    match tone {
        Tone::Text => t.text,
        Tone::Muted => t.text_muted,
        Tone::Red => st.record,
        Tone::Warn => t.warning,
        Tone::Add => t.meter_low,
        Tone::Link => t.highlight,
    }
}

/// The colour of a fill of the pane's drawing operations.
pub(crate) fn fill_color(st: &SeqTheme, fill: Fill) -> Color {
    let t = &st.base;
    match fill {
        Fill::Bubble => t.selection.with_alpha(0.22),
        Fill::Card => t.panel_bottom,
        Fill::Button => t.button,
        Fill::ButtonOff => t.button.with_alpha(0.4),
        Fill::Chip => t.browser_row,
    }
}

/// Draws one operation of a layout at the canvas origin.
pub(crate) fn paint_op(st: &SeqTheme, c: &mut dyn Canvas, op: &Op) {
    match op {
        Op::Rect(r, fill) => {
            c.fill_with(RoundedRect::from_rect(*r, 4.0), fill_color(st, *fill));
        }
        Op::Frame(r, tone) => {
            c.stroke_with(
                RoundedRect::from_rect(*r, 4.0),
                1.0,
                tone_color(st, *tone).with_alpha(0.35),
            );
        }
        Op::Text {
            x,
            y,
            size,
            bold,
            tone,
            text,
            verbatim,
            align,
        } => {
            let color = tone_color(st, *tone);
            let run = if *verbatim {
                TextRun::verbatim(text.clone(), pt(*x, *y), *size, color)
            } else {
                TextRun::new(text.clone(), pt(*x, *y), *size, color)
            };
            let run = run.align(*align);
            c.text(&if *bold { run.weight(700) } else { run });
        }
        Op::Line(x0, x1, y, tone) => {
            c.fill_with(Rect::new(*x0, *y, *x1, *y + 1.0), tone_color(st, *tone));
        }
        Op::Check(r, on, tone) => {
            let color = tone_color(st, *tone);
            c.stroke_with(RoundedRect::from_rect(*r, 2.0), 1.0, color);
            if *on {
                c.fill_with(RoundedRect::from_rect(r.inset(3.0), 1.0), color);
            }
        }
    }
}

/// `text` cut to `room` characters, with an ellipsis when it was longer.
pub(crate) fn clip_chars(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(room.saturating_sub(1)).collect();
    out.push('\u{2026}');
    out
}

fn shift(r: Rect, dx: f64, dy: f64) -> Rect {
    Rect::new(r.x0 + dx, r.y0 + dy, r.x1 + dx, r.y1 + dy)
}

pub(crate) fn t_owned(text: &str) -> String {
    t(text).to_owned()
}
