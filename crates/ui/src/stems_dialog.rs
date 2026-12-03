//! The **Separate Stems** dialog: the method (the built-in split or the Spleeter model), which
//! stems to make, a note on what the method can and cannot do, the consent to download the model,
//! the separation's progress and a failure.
//!
//! It is a pure view drawn by the app: the host hands it a [`StemsDialogState`] and acts on the
//! [`UiAction::StemsDialog`] choices it returns. It never reads a file or touches the network, so
//! a test renders it from a plain state.
//!
//! * Options: the two methods (the built-in signal-processing split is the default and needs
//!   nothing; the Spleeter model needs a download of about 146 MB, asked for once), four check
//!   boxes (vocals, drums, bass, other), "Mute the original clip" and the buttons **Separate**
//!   and **Cancel**, under the note about the method.
//! * Consent: what the model is, where it comes from, how big it is, its licence as its authors
//!   state it and what is known about its training data; **Download** or **No** (which keeps the
//!   built-in split).
//! * Downloading: a bar with **Cancel**.
//! * Working: a bar with **Cancel**.
//! * Failed: a plain message with **Close**.

use crate::action::UiAction;
use crate::canvas::{Align, Canvas, CanvasExt, TextRun};
use crate::event::{Key, PointerButton, UiEvent};
use crate::i18n::{tf, tr};
use crate::theme::Theme;
use crate::tooltip::Help;
use vello::kurbo::{Affine, Point, Rect, RoundedRect};

/// How many stems there are (vocals, drums, bass, other).
pub const STEM_COUNT: usize = 4;

/// The names of the stems, in the order of the check boxes.
pub const STEM_LABELS: [&str; STEM_COUNT] = ["Vocals", "Drums", "Bass", "Other"];

/// How the stems are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StemsMethod {
    /// The built-in signal-processing split: fast, no download, some bleed between stems.
    #[default]
    Builtin,
    /// The Spleeter 4-stem model, downloaded once: better separation, slower.
    Spleeter,
}

impl StemsMethod {
    /// Both methods, in the order of the dialog.
    pub const ALL: [StemsMethod; 2] = [StemsMethod::Builtin, StemsMethod::Spleeter];

    /// The id kept in the settings.
    pub fn id(self) -> &'static str {
        match self {
            StemsMethod::Builtin => "builtin",
            StemsMethod::Spleeter => "spleeter",
        }
    }

    /// The method with this id.
    pub fn from_id(id: &str) -> Option<StemsMethod> {
        StemsMethod::ALL.into_iter().find(|m| m.id() == id)
    }
}

/// Whether the model file is on the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StemsModelState {
    /// Not downloaded.
    #[default]
    Missing,
    /// Downloaded and checked.
    Ready,
    /// There, but damaged: it has to be downloaded again.
    Corrupt,
}

/// What the separation is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StemsPhase {
    /// Reading the clip's file.
    Reading,
    /// Running the split.
    Separating,
    /// Writing the stems.
    Storing,
}

/// What the dialog says.
#[derive(Debug, Clone, PartialEq)]
pub enum StemsDialogState {
    /// The choices: which method, which stems, and whether the original is muted.
    Options {
        /// The name of the clip.
        clip: String,
        /// Which stems are made.
        stems: [bool; STEM_COUNT],
        /// Mute the original clip.
        mute_original: bool,
        /// The clip is mono: the built-in vocals are a band at a lower weight, and the dialog
        /// says so.
        mono: bool,
        /// How the stems are made.
        method: StemsMethod,
        /// Whether the Spleeter model is on the computer.
        model: StemsModelState,
    },
    /// The first use of the model: what is downloaded, from where, how big and under which
    /// licence, asked before anything is fetched.
    Consent {
        /// Where the file comes from (the project's name and its page).
        source: String,
        /// The bytes of the download.
        bytes: u64,
        /// The statements about the licence, quoted as the authors wrote them.
        licence: Vec<String>,
        /// The file is there but damaged: it is fetched again.
        again: bool,
    },
    /// The model is downloading.
    Downloading {
        /// Bytes received.
        received: u64,
        /// Bytes expected.
        total: u64,
    },
    /// The separation is running.
    Working {
        /// Which part of the work.
        phase: StemsPhase,
        /// How far the separation is, `0.0..=1.0`.
        progress: f32,
    },
    /// It did not finish.
    Failed {
        /// Why, in plain words.
        message: String,
    },
}

/// A box or button of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StemsDialogChoice {
    /// Choose how the stems are made.
    SetMethod(StemsMethod),
    /// Switch a stem on or off.
    Toggle(usize),
    /// Switch "Mute the original clip".
    ToggleMute,
    /// Start.
    Separate,
    /// Download the model.
    Download,
    /// Do not download it: the built-in split is used.
    Decline,
    /// Close the dialog, or stop what runs.
    Cancel,
    /// Close the message.
    Close,
}

impl StemsDialogChoice {
    /// The button or box label, in the interface language.
    pub fn label(self) -> String {
        match self {
            StemsDialogChoice::Separate => tr("Separate").into_owned(),
            StemsDialogChoice::Cancel => tr("Cancel").into_owned(),
            StemsDialogChoice::Close => tr("Close").into_owned(),
            StemsDialogChoice::Download => tr("Download").into_owned(),
            StemsDialogChoice::Decline => tr("No, use the built-in split").into_owned(),
            StemsDialogChoice::Toggle(i) => tr(STEM_LABELS[i.min(STEM_COUNT - 1)]).into_owned(),
            StemsDialogChoice::ToggleMute => tr("Mute the original clip").into_owned(),
            StemsDialogChoice::SetMethod(StemsMethod::Builtin) => {
                tr("Built-in (fast)").into_owned()
            }
            StemsDialogChoice::SetMethod(StemsMethod::Spleeter) => {
                tr("Spleeter 4-stem (download, ~146 MB)").into_owned()
            }
        }
    }
}

const DIALOG_W: f64 = 520.0;
const OTHER_H: f64 = 190.0;
const BUTTON_W: f64 = 96.0;
const BUTTON_H: f64 = 28.0;
const PAD: f64 = 8.0;
const ROW_H: f64 = 24.0;
const BOX: f64 = 14.0;
/// The room the options take below their text: two methods, four stems, the mute box, the
/// gaps between them and the buttons.
const OPTIONS_BELOW: f64 = 2.0 * ROW_H + 10.0 + 4.0 * ROW_H + 10.0 + ROW_H + 18.0 + BUTTON_H + PAD;
/// The characters of a line of the card's text.
const WRAP: usize = 66;

/// The dialog. See the module documentation.
#[derive(Debug)]
pub struct StemsDialogView {
    scale: f64,
    size: (f64, f64),
    state: StemsDialogState,
    hover: Option<Point>,
    repaint: bool,
}

impl StemsDialogView {
    /// A dialog showing `state` in a window of `size` logical pixels.
    pub fn new(size: (f64, f64), state: StemsDialogState) -> Self {
        Self {
            scale: 1.0,
            size,
            state,
            hover: None,
            repaint: true,
        }
    }

    /// Asks for a repaint (the theme changed).
    pub fn invalidate(&mut self) {
        self.repaint = true;
    }

    /// Sets the display scale factor.
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.max(0.1);
        self.repaint = true;
    }

    /// The window size in logical pixels.
    pub fn set_size(&mut self, size: (f64, f64)) {
        if size != self.size {
            self.size = size;
            self.repaint = true;
        }
    }

    /// Shows `state`; a repaint only when it changed.
    pub fn set_state(&mut self, state: StemsDialogState) {
        if state != self.state {
            self.state = state;
            self.repaint = true;
        }
    }

    /// What the dialog shows.
    pub fn state(&self) -> &StemsDialogState {
        &self.state
    }

    /// True when something changed since the last [`Self::paint`].
    pub fn needs_repaint(&self) -> bool {
        self.repaint
    }

    fn height(&self) -> f64 {
        match self.state {
            StemsDialogState::Options { .. } => self.boxes_top() + OPTIONS_BELOW,
            StemsDialogState::Consent { .. } => self.boxes_top() + 10.0 + BUTTON_H + PAD * 2.0,
            _ => OTHER_H,
        }
    }

    /// The top of the first row below the lines of text.
    fn boxes_top(&self) -> f64 {
        let lines = self.lines().1.len() as f64;
        56.0 + 18.0 * (lines - 1.0) + 8.0
    }

    /// The card, centred in the window.
    pub fn card(&self) -> Rect {
        let h = self.height();
        let x0 = ((self.size.0 - DIALOG_W) / 2.0).max(0.0);
        let y0 = ((self.size.1 - h) / 2.0).max(0.0);
        Rect::new(x0, y0, x0 + DIALOG_W, y0 + h)
    }

    /// The boxes (with their text) of the options, top to bottom: the two methods, the four
    /// stems, then the mute box. Empty in the other states.
    pub fn boxes(&self) -> Vec<(StemsDialogChoice, Rect)> {
        if !matches!(self.state, StemsDialogState::Options { .. }) {
            return Vec::new();
        }
        let card = self.card();
        let top = self.boxes_top();
        let row = |y: f64| Rect::new(card.x0 + 18.0, y, card.x1 - 18.0, y + ROW_H);
        let mut out = Vec::new();
        for (i, method) in StemsMethod::ALL.into_iter().enumerate() {
            out.push((
                StemsDialogChoice::SetMethod(method),
                row(card.y0 + top + i as f64 * ROW_H),
            ));
        }
        let stems_top = card.y0 + top + 2.0 * ROW_H + 10.0;
        for i in 0..STEM_COUNT {
            out.push((
                StemsDialogChoice::Toggle(i),
                row(stems_top + i as f64 * ROW_H),
            ));
        }
        out.push((
            StemsDialogChoice::ToggleMute,
            row(stems_top + STEM_COUNT as f64 * ROW_H + 10.0),
        ));
        out
    }

    /// The buttons the state offers, right to left from the corner of the card.
    pub fn choices(&self) -> Vec<(StemsDialogChoice, Rect)> {
        let card = self.card();
        let list: Vec<StemsDialogChoice> = match &self.state {
            StemsDialogState::Options { .. } => {
                vec![StemsDialogChoice::Separate, StemsDialogChoice::Cancel]
            }
            StemsDialogState::Consent { .. } => {
                vec![StemsDialogChoice::Download, StemsDialogChoice::Decline]
            }
            StemsDialogState::Downloading { .. } | StemsDialogState::Working { .. } => {
                vec![StemsDialogChoice::Cancel]
            }
            StemsDialogState::Failed { .. } => vec![StemsDialogChoice::Close],
        };
        let y = card.y1 - PAD * 2.0 - BUTTON_H;
        let mut x1 = card.x1 - 2.0 * PAD;
        list.iter()
            .map(|choice| {
                // The button that declines is wider: its label is longer.
                let w = if *choice == StemsDialogChoice::Decline {
                    BUTTON_W + 140.0
                } else {
                    BUTTON_W
                };
                let r = Rect::new(x1 - w, y, x1, y + BUTTON_H);
                x1 -= w + PAD;
                (*choice, r)
            })
            .collect()
    }

    /// The title and the lines of text of the state, in the interface language.
    pub fn lines(&self) -> (String, Vec<String>) {
        match &self.state {
            StemsDialogState::Options {
                clip,
                mono,
                method,
                model,
                ..
            } => {
                let mut lines = vec![
                    tf("Clip: {name}", &[("name", clip)]),
                    tr("Each stem becomes a new track under the clip.").into_owned(),
                ];
                match method {
                    StemsMethod::Builtin => {
                        lines.push(
                            tr("Signal-processing split: expect some bleed between stems.")
                                .into_owned(),
                        );
                        if *mono {
                            lines.push(
                                tr("Mono clip: the vocals are the 200 Hz-5 kHz band, at a lower weight.")
                                    .into_owned(),
                            );
                        }
                    }
                    StemsMethod::Spleeter => {
                        for text in [
                            tr(
                                "Spleeter model: cleaner stems, but slower (a few seconds per minute of music).",
                            ),
                            tr(
                                "Nothing above about 11 kHz is separated: it stays in the Other stem.",
                            ),
                            tr("The result differs a little from one computer to another."),
                        ] {
                            lines.extend(wrap(&text, WRAP));
                        }
                        if *model != StemsModelState::Ready {
                            lines.extend(wrap(
                                &tr("The model is downloaded the first time you separate with it, after you agree."),
                                WRAP,
                            ));
                        }
                    }
                }
                (tr("Separate Stems").into_owned(), lines)
            }
            StemsDialogState::Consent {
                source,
                bytes,
                licence,
                again,
            } => {
                let mb = format!("{:.0}", *bytes as f64 / 1_000_000.0);
                let mut lines = Vec::new();
                if *again {
                    lines.extend(wrap(
                        &tr("The downloaded model is damaged: it has to be downloaded again."),
                        WRAP,
                    ));
                }
                lines.extend(wrap(
                    &tr("Spleeter 4-stem is a stem separation model made by Deezer Research."),
                    WRAP,
                ));
                lines.extend(wrap(
                    &tf(
                        "It is downloaded once, {size} MB, from {source}. It is kept in the app's data folder.",
                        &[("size", &mb), ("source", source)],
                    ),
                    WRAP,
                ));
                lines.extend(wrap(&tr("Nothing about you or your music is sent."), WRAP));
                lines.extend(wrap(&tr("Its licence, as its authors state it:"), WRAP));
                for statement in licence {
                    lines.extend(
                        wrap(&format!("\u{201c}{statement}\u{201d}"), WRAP - 4)
                            .into_iter()
                            .map(|l| format!("    {l}")),
                    );
                }
                lines.extend(wrap(
                    &tr("The models were trained on Deezer's internal data, whose terms are not published."),
                    WRAP,
                ));
                lines.extend(wrap(
                    &tr("It is fetched only if you choose Download. If you say No, the built-in split is used."),
                    WRAP,
                ));
                (tr("Download the Spleeter model?").into_owned(), lines)
            }
            StemsDialogState::Downloading { received, total } => {
                let percent = if *total == 0 {
                    0.0
                } else {
                    *received as f64 / *total as f64 * 100.0
                };
                (
                    tr("Downloading the Spleeter model").into_owned(),
                    vec![
                        tf(
                            "Downloading: {percent}% ({done} of {total} MB)",
                            &[
                                ("percent", &format!("{percent:.0}")),
                                ("done", &format!("{:.0}", *received as f64 / 1_000_000.0)),
                                ("total", &format!("{:.0}", *total as f64 / 1_000_000.0)),
                            ],
                        ),
                        tr("Cancel stops it and deletes what was fetched.").into_owned(),
                    ],
                )
            }
            StemsDialogState::Working { phase, progress } => (
                tr("Separating stems").into_owned(),
                vec![
                    match phase {
                        StemsPhase::Reading => tr("Reading the clip's audio").into_owned(),
                        StemsPhase::Separating => tf(
                            "Separating: {percent}%",
                            &[("percent", &format!("{:.0}", progress * 100.0))],
                        ),
                        StemsPhase::Storing => tr("Writing the stems").into_owned(),
                    },
                    tr("The song keeps playing while the stems are made.").into_owned(),
                ],
            ),
            StemsDialogState::Failed { message } => (
                tr("Stem separation did not finish").into_owned(),
                wrap(message, 62),
            ),
        }
    }

    /// Handles one event. The dialog is modal: it takes every event while it shows.
    pub fn handle(&mut self, event: &UiEvent) -> Vec<UiAction> {
        let mut out = Vec::new();
        let ask = |choice| UiAction::StemsDialog(choice);
        match event {
            UiEvent::ScaleChanged(s) => self.set_scale(*s),
            UiEvent::PointerMove { pos, .. } => {
                if self.hover != Some(*pos) {
                    self.hover = Some(*pos);
                    self.repaint = true;
                }
            }
            UiEvent::PointerLeave => {
                self.hover = None;
                self.repaint = true;
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } => {
                if let Some((choice, _)) = self
                    .choices()
                    .into_iter()
                    .chain(self.boxes())
                    .find(|(_, r)| r.contains(*pos))
                {
                    out.push(ask(choice));
                }
            }
            UiEvent::Key {
                key, pressed: true, ..
            } => {
                let first = self.choices().first().map(|(c, _)| *c);
                let last = self.choices().last().map(|(c, _)| *c);
                match key {
                    Key::Escape => out.extend(last.map(ask)),
                    Key::Enter => out.extend(first.map(ask)),
                    _ => {}
                }
            }
            _ => {}
        }
        out
    }

    /// Paints the dimmed window and the card.
    pub fn paint(&mut self, c: &mut dyn Canvas, t: &Theme) {
        c.push_transform(Affine::scale(self.scale));
        c.fill_with(
            Rect::new(0.0, 0.0, self.size.0, self.size.1),
            t.background.with_alpha(0.6),
        );
        let card = self.card();
        let shape = RoundedRect::from_rect(card, 10.0);
        c.fill_with(shape, t.browser_bg);
        c.stroke_with(shape, 1.0, t.section_line);
        let (title, lines) = self.lines();
        c.text(
            &TextRun::verbatim(
                title,
                Point::new(card.x0 + 18.0, card.y0 + 30.0),
                15.0,
                t.text,
            )
            .weight(600),
        );
        for (n, line) in lines.iter().enumerate() {
            c.text(&TextRun::verbatim(
                line.clone(),
                Point::new(card.x0 + 18.0, card.y0 + 56.0 + n as f64 * 18.0),
                11.5,
                if n == 0 { t.text } else { t.text_muted },
            ));
        }
        if let StemsDialogState::Options {
            stems,
            mute_original,
            method,
            ..
        } = &self.state
        {
            for (choice, r) in self.boxes() {
                let (on, round) = match choice {
                    StemsDialogChoice::Toggle(i) => (stems[i.min(STEM_COUNT - 1)], false),
                    StemsDialogChoice::SetMethod(m) => (m == *method, true),
                    _ => (*mute_original, false),
                };
                let lit = self.hover.is_some_and(|p| r.contains(p));
                if lit {
                    c.fill_with(RoundedRect::from_rect(r, 4.0), t.browser_row);
                }
                let bx = Rect::new(
                    r.x0 + 6.0,
                    r.y0 + (ROW_H - BOX) / 2.0,
                    r.x0 + 6.0 + BOX,
                    r.y0 + (ROW_H + BOX) / 2.0,
                );
                let (outer, inner) = if round {
                    (BOX / 2.0, (BOX - 6.0) / 2.0)
                } else {
                    (3.0, 2.0)
                };
                c.stroke_with(RoundedRect::from_rect(bx, outer), 1.0, t.section_line);
                if on {
                    c.fill_with(RoundedRect::from_rect(bx.inset(-3.0), inner), t.focus);
                }
                c.text(&TextRun::verbatim(
                    choice.label(),
                    Point::new(bx.x1 + 10.0, r.y0 + 16.5),
                    12.0,
                    t.text,
                ));
            }
        }
        let bar = match &self.state {
            StemsDialogState::Working { phase, progress } => Some(match phase {
                StemsPhase::Reading => 0.0,
                StemsPhase::Separating => f64::from(progress.clamp(0.0, 1.0)),
                StemsPhase::Storing => 1.0,
            }),
            StemsDialogState::Downloading { received, total } => Some(if *total == 0 {
                0.0
            } else {
                (*received as f64 / *total as f64).clamp(0.0, 1.0)
            }),
            _ => None,
        };
        if let Some(part) = bar {
            let r = Rect::new(
                card.x0 + 18.0,
                card.y0 + 100.0,
                card.x1 - 18.0,
                card.y0 + 110.0,
            );
            c.fill_with(RoundedRect::from_rect(r, 4.0), t.browser_row);
            c.fill_with(
                RoundedRect::from_rect(Rect::new(r.x0, r.y0, r.x0 + r.width() * part, r.y1), 4.0),
                t.focus,
            );
        }
        for (choice, r) in self.choices() {
            let lit = self.hover.is_some_and(|p| r.contains(p));
            c.fill_with(
                RoundedRect::from_rect(r, 6.0),
                if lit { t.selection } else { t.browser_row },
            );
            c.text(
                &TextRun::verbatim(
                    choice.label(),
                    Point::new(r.center().x, r.y0 + 18.0),
                    12.0,
                    t.text,
                )
                .align(Align::Center),
            );
        }
        c.pop_transform();
        self.repaint = false;
    }

    /// The tooltip of a button or box.
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        if let Some((choice, r)) = self.boxes().into_iter().find(|(_, r)| r.contains(pos)) {
            let (text, id) = match choice {
                StemsDialogChoice::ToggleMute => (
                    "Mute the clip that is separated, so only the stems play",
                    "modal.stems.mute",
                ),
                StemsDialogChoice::SetMethod(StemsMethod::Builtin) => (
                    "Fast split by signal processing: nothing to download, some bleed between stems",
                    "modal.stems.method.builtin",
                ),
                StemsDialogChoice::SetMethod(StemsMethod::Spleeter) => (
                    "Cleaner stems with the Spleeter model: about 146 MB to download once, and slower",
                    "modal.stems.method.spleeter",
                ),
                _ => ("Make this stem as a new track", "modal.stems.stem"),
            };
            return Some(Help::new(r, text).id(id));
        }
        let (choice, r) = self.choices().into_iter().find(|(_, r)| r.contains(pos))?;
        let (text, id) = match choice {
            StemsDialogChoice::Separate => (
                "Make a track for each stem that is checked",
                "modal.stems.separate",
            ),
            StemsDialogChoice::Cancel => {
                ("Close this, or stop what is running", "modal.stems.cancel")
            }
            StemsDialogChoice::Close => ("Close this message", "modal.stems.close"),
            StemsDialogChoice::Download => (
                "Download the Spleeter model now, then separate",
                "modal.stems.download",
            ),
            StemsDialogChoice::Decline => (
                "Download nothing and use the built-in split",
                "modal.stems.decline",
            ),
            StemsDialogChoice::Toggle(_)
            | StemsDialogChoice::ToggleMute
            | StemsDialogChoice::SetMethod(_) => return None,
        };
        Some(Help::new(r, text).id(id))
    }
}

/// `text` broken at spaces into lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}
