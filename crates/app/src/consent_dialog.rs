//! The question asked before the assistant sends anything to a provider: once for each provider,
//! and again when the address of a provider moves to another host.
//!
//! The box says who gets the requests and where, which model, what is sent by default, what is
//! never sent, that the provider's own terms and retention apply, where the key is kept and how
//! the cost is shown. **Yes** is kept per provider and host in `assistant.json`; **No** leaves
//! the assistant off. A click outside the box and Esc answer No; Enter answers nothing, so the
//! agreement is always a click on Yes.

use crate::assistant_prefs::ProviderEntry;
use crate::video_tab::wrap;
use atomik_ui::kurbo::{Point, Rect, RoundedRect, Size};
use atomik_ui::peniko::Color;
use atomik_ui::{Align, Canvas, CanvasExt, Help, Key, PointerButton, TextRun, Theme, UiEvent};

const WIDTH: f64 = 600.0;
const PAD: f64 = 24.0;
const LINE: f64 = 17.0;
const BUTTON: (f64, f64) = (140.0, 30.0);
/// The characters of a line of the body at the size it is drawn.
const WRAP: usize = 88;

/// What the dialog was opened for, and so what a Yes goes on to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentThen {
    /// Test the connection of this provider.
    Test(ProviderEntry),
    /// Nothing more: the first use of the provider (the request path asks again).
    Nothing,
    /// Let MCP clients work on the open song (the live endpoint, [`crate::live_mcp`]).
    McpClients,
}

/// What the box asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentOutcome {
    /// The box stays open.
    Open,
    /// The user agreed.
    Yes,
    /// The user did not.
    No,
}

/// The question about one provider.
#[derive(Debug, Clone)]
pub struct ConsentDialog {
    /// The provider asked about; `None` for the MCP clients question.
    entry: Option<ProviderEntry>,
    key_where: String,
    then: ConsentThen,
    hover: Option<Point>,
}

impl ConsentDialog {
    /// The question about `entry`; `key_where` says where its key is kept.
    pub fn new(entry: ProviderEntry, key_where: &str, then: ConsentThen) -> Self {
        Self {
            entry: Some(entry),
            key_where: key_where.to_owned(),
            then,
            hover: None,
        }
    }

    /// The question about MCP clients: may a program the user connects (Claude Code) read the
    /// open song and draft proposals?
    pub fn mcp_clients() -> Self {
        Self {
            entry: None,
            key_where: String::new(),
            then: ConsentThen::McpClients,
            hover: None,
        }
    }

    /// The provider asked about (`None` for the MCP clients question).
    pub fn entry(&self) -> Option<&ProviderEntry> {
        self.entry.as_ref()
    }

    /// The title of the box.
    pub fn title(&self) -> &'static str {
        if self.entry.is_some() {
            "Send to this provider?"
        } else {
            "Let MCP clients work on the song?"
        }
    }

    fn mcp_paragraphs() -> Vec<(String, String)> {
        [
            (
                "Who",
                "A program on this computer that you connect yourself, such as Claude Code, through the atomik-mcp-bridge program. It connects to this program on this computer only (127.0.0.1) with a secret that changes each time Atomik Rack starts.",
            ),
            (
                "What it can do",
                "Read the song with the assistant's tools (a summary, notes, devices, the library, the manual, the analyses) and draft proposals. It cannot change the song: you preview, accept or reject each proposal in the Assistant pane.",
            ),
            (
                "Where it goes",
                "The program sends what it reads to its own AI provider, under that provider's terms and data retention. Anonymise names applies to it too.",
            ),
            (
                "Turning it off",
                "Settings > Assistant, MCP clients. Off closes the connection at once.",
            ),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .collect()
    }

    /// What a Yes goes on to do.
    pub fn then(&self) -> &ConsentThen {
        &self.then
    }

    /// The paragraphs of the box, in English (the screen translates them): a heading and then
    /// `(title, text)` pairs.
    pub fn paragraphs(&self) -> Vec<(String, String)> {
        let Some(e) = &self.entry else {
            return Self::mcp_paragraphs();
        };
        let host = e.host();
        let local = e.is_local();
        let mut out = Vec::new();
        out.push(("Provider".to_owned(), format!("{} at {host}", e.name)));
        out.push((
            "Model".to_owned(),
            if e.model.is_empty() {
                "No model is chosen yet".to_owned()
            } else {
                e.model.clone()
            },
        ));
        out.push((
            "Sent by default".to_owned(),
            "Your messages, a text summary of your song, the notes of the clips the assistant asks for, and numbers from its analyses.".to_owned(),
        ));
        out.push((
            "Never sent by default".to_owned(),
            "Audio, file paths, plug-in states, the author, e-mail and web address of the song, and anything about this computer.".to_owned(),
        ));
        out.push((
            "Their terms".to_owned(),
            if local {
                "This server runs on this computer: what you send stays here, and its own terms apply."
                    .to_owned()
            } else {
                "The provider's own terms and data retention apply to what you send.".to_owned()
            },
        ));
        out.push(("Your key".to_owned(), self.key_where.clone()));
        out.push((
            "Cost".to_owned(),
            "Each request shows what it cost, and Settings > Assistant shows this run's and this month's totals. Nothing is ever stopped because of cost.".to_owned(),
        ));
        out.push((
            "Log".to_owned(),
            "Every request is listed in Help > Assistant Send Log, with the key hidden.".to_owned(),
        ));
        out
    }

    fn lines(&self) -> Vec<(bool, String)> {
        let mut lines = Vec::new();
        for (title, text) in self.paragraphs() {
            lines.push((true, atomik_ui::i18n::tr(&title).into_owned()));
            for l in wrap(&atomik_ui::i18n::tr(&text), WRAP) {
                lines.push((false, l));
            }
        }
        lines
    }

    /// The box in a window of `view` (logical units).
    pub fn rect(&self, view: Size) -> Rect {
        let w = (view.width - 32.0).clamp(240.0, WIDTH);
        let body = self.lines().len() as f64 * LINE + 8.0 * LINE;
        let h = (PAD + 40.0 + body + BUTTON.1 + PAD).min(view.height - 32.0);
        let x0 = ((view.width - w) / 2.0).max(0.0);
        let y0 = ((view.height - h) / 2.0).max(0.0);
        Rect::new(x0, y0, x0 + w, y0 + h)
    }

    /// The Yes button.
    pub fn yes_button(&self, view: Size) -> Rect {
        let r = self.rect(view);
        Rect::new(
            r.x1 - PAD - BUTTON.0,
            r.y1 - PAD - BUTTON.1 + 8.0,
            r.x1 - PAD,
            r.y1 - PAD + 8.0,
        )
    }

    /// The No button.
    pub fn no_button(&self, view: Size) -> Rect {
        let y = self.yes_button(view);
        Rect::new(y.x0 - 10.0 - BUTTON.0, y.y0, y.x0 - 10.0, y.y1)
    }

    /// Handles an event of the window of size `view`. The box is modal: it takes every event.
    pub fn handle(&mut self, event: &UiEvent, view: Size) -> ConsentOutcome {
        match event {
            UiEvent::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } => return ConsentOutcome::No,
            UiEvent::PointerMove { pos, .. } => self.hover = Some(*pos),
            UiEvent::PointerLeave => self.hover = None,
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } => {
                if self.yes_button(view).contains(*pos) {
                    return ConsentOutcome::Yes;
                }
                if self.no_button(view).contains(*pos) || !self.rect(view).contains(*pos) {
                    return ConsentOutcome::No;
                }
            }
            _ => {}
        }
        ConsentOutcome::Open
    }

    /// What the button under `pos` does.
    pub fn help_at(&self, view: Size, pos: Point) -> Option<Help> {
        let yes = self.yes_button(view);
        let no = self.no_button(view);
        if yes.contains(pos) {
            Some(Help::new(
                yes,
                if self.entry.is_some() {
                    "Agree: the assistant may send to this provider at this address"
                } else {
                    "Agree: MCP clients you connect may read the song and draft proposals"
                },
            ))
        } else if no.contains(pos) {
            Some(Help::new(
                no,
                if self.entry.is_some() {
                    "Do not agree: the assistant stays off and nothing is sent"
                } else {
                    "Do not agree: no MCP client can connect"
                },
            ))
        } else {
            None
        }
    }

    /// Paints the dimmed backdrop and the box (logical units).
    pub fn paint(&self, canvas: &mut dyn Canvas, theme: &Theme, view: Size) {
        canvas.fill_with(
            Rect::from_origin_size(Point::ZERO, view),
            Color::from_rgba8(0, 0, 0, 140),
        );
        let r = self.rect(view);
        let panel = RoundedRect::from_rect(r, 10.0);
        canvas.fill_with(panel, theme.browser_bg);
        canvas.stroke_with(panel, 1.0, theme.section_line);
        canvas.text(
            &TextRun::new(
                self.title(),
                Point::new(r.x0 + PAD, r.y0 + PAD + 14.0),
                17.0,
                theme.text,
            )
            .weight(700),
        );
        let mut y = r.y0 + PAD + 40.0;
        for (title, line) in self.lines() {
            if title {
                y += 6.0;
                canvas.text(
                    &TextRun::verbatim(line, Point::new(r.x0 + PAD, y + 12.0), 12.5, theme.text)
                        .weight(600),
                );
            } else {
                canvas.text(&TextRun::verbatim(
                    line,
                    Point::new(r.x0 + PAD, y + 12.0),
                    12.0,
                    theme.text_muted,
                ));
            }
            y += LINE;
        }
        for (b, label, strong) in [
            (self.no_button(view), "No", false),
            (self.yes_button(view), "Yes, I agree", true),
        ] {
            let lit = self.hover.is_some_and(|p| b.contains(p));
            canvas.fill_with(
                RoundedRect::from_rect(b, 6.0),
                if lit || strong {
                    theme.selection
                } else {
                    theme.browser_row
                },
            );
            canvas.text(
                &TextRun::new(
                    label,
                    Point::new(b.center().x, b.y0 + 19.5),
                    12.5,
                    theme.text,
                )
                .weight(if strong { 700 } else { 400 })
                .align(Align::Center),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_ai::ProviderKind;
    use atomik_ui::Modifiers;

    fn dialog(kind: ProviderKind) -> ConsentDialog {
        let mut e = ProviderEntry::from_preset(kind);
        if kind == ProviderKind::Anthropic {
            e.model = "claude-opus-5-5".into();
        }
        ConsentDialog::new(e.clone(), atomik_ai::NOTE_SYSTEM, ConsentThen::Test(e))
    }

    fn view() -> Size {
        Size::new(1200.0, 800.0)
    }

    fn click(d: &mut ConsentDialog, at: Point) -> ConsentOutcome {
        d.handle(
            &UiEvent::PointerDown {
                pos: at,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
                clicks: 1,
            },
            view(),
        )
    }

    fn text(d: &ConsentDialog) -> String {
        d.paragraphs()
            .into_iter()
            .map(|(t, b)| format!("{t}: {b}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_box_says_what_the_design_promises() {
        let t = text(&dialog(ProviderKind::Anthropic));
        for want in [
            "Anthropic (Claude) at api.anthropic.com",
            "claude-opus-5-5",
            "Sent by default: Your messages, a text summary of your song",
            "Never sent by default: Audio, file paths, plug-in states",
            "own terms and data retention apply",
            "Your key: Keys are kept in the system's own key store.",
            "Cost: Each request shows what it cost",
            "Help > Assistant Send Log",
        ] {
            assert!(t.contains(want), "{want}\n{t}");
        }
    }

    #[test]
    fn a_local_server_says_it_stays_on_this_computer() {
        let t = text(&dialog(ProviderKind::Ollama));
        assert!(t.contains("at localhost"), "{t}");
        assert!(t.contains("No model is chosen yet"));
        assert!(t.contains("runs on this computer"));
    }

    #[test]
    fn yes_and_no_are_clicks_and_enter_answers_nothing() {
        let mut d = dialog(ProviderKind::Anthropic);
        let enter = UiEvent::Key {
            key: Key::Enter,
            modifiers: Modifiers::NONE,
            pressed: true,
        };
        assert_eq!(d.handle(&enter, view()), ConsentOutcome::Open);
        let inside = d.rect(view()).center();
        assert_eq!(click(&mut d, inside), ConsentOutcome::Open);
        let yes = d.yes_button(view()).center();
        assert_eq!(click(&mut d, yes), ConsentOutcome::Yes);
        let no = d.no_button(view()).center();
        assert_eq!(click(&mut d, no), ConsentOutcome::No);
        assert_eq!(click(&mut d, Point::new(2.0, 2.0)), ConsentOutcome::No);
        let esc = UiEvent::Key {
            key: Key::Escape,
            modifiers: Modifiers::NONE,
            pressed: true,
        };
        assert_eq!(d.handle(&esc, view()), ConsentOutcome::No);
    }

    #[test]
    fn the_box_in_french_has_every_text() {
        let boxes = [
            dialog(ProviderKind::Anthropic),
            dialog(ProviderKind::Ollama),
            ConsentDialog::mcp_clients(),
        ];
        for d in boxes {
            let (_, misses) = atomik_ui::i18n::with_misses(|| {
                atomik_ui::i18n::with_language(atomik_ui::Lang::French, || {
                    let mut list = atomik_ui::DisplayList::new();
                    d.paint(&mut list, &atomik_ui::Theme::dark(), view());
                })
            });
            let missing: Vec<_> = misses
                .iter()
                .filter(|m| !atomik_ui::i18n::is_part_of_an_entry(atomik_ui::Lang::French, m))
                .filter(|m| {
                    !(m.contains("claude")
                        || m.contains("localhost")
                        || m.contains("anthropic")
                        || m.contains("Ollama"))
                })
                .collect();
            assert!(missing.is_empty(), "no French entry: {missing:#?}");
        }
    }

    #[test]
    fn the_buttons_have_tooltips() {
        let d = dialog(ProviderKind::Anthropic);
        let yes = d.help_at(view(), d.yes_button(view()).center()).unwrap();
        assert!(yes.text.starts_with("Agree"));
        let no = d.help_at(view(), d.no_button(view()).center()).unwrap();
        assert!(no.text.contains("stays off"));
        assert!(d.help_at(view(), Point::new(1.0, 1.0)).is_none());
    }

    #[test]
    fn the_buttons_are_inside_the_box_and_apart() {
        let d = dialog(ProviderKind::Anthropic);
        let r = d.rect(view());
        let (yes, no) = (d.yes_button(view()), d.no_button(view()));
        assert!(no.x1 < yes.x0);
        assert!(yes.x1 <= r.x1 && yes.y1 <= r.y1 + 8.0 && no.x0 >= r.x0);
    }
}
