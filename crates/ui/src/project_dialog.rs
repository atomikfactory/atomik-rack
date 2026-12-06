//! The **Import Song from Another DAW** dialog: the tracks of the song that was read, each with a
//! box to bring it in and, for a track that plays notes, the Atomik instrument it gets (the
//! closest one is proposed; the arrows step through the others). A box for the song's tempo,
//! meter and loop, a note on what is not imported, and the buttons **Import** and **Cancel**.
//!
//! It is a pure view drawn by the app: the host hands it a [`ProjectDialogState`] and acts on the
//! [`UiAction::ProjectDialog`] choices it returns. Scrolling the list is the view's own business.

use crate::action::UiAction;
use crate::canvas::{Align, Canvas, CanvasExt, TextRun};
use crate::event::{Key, PointerButton, UiEvent};
use crate::i18n::{tf, tr};
use crate::theme::Theme;
use crate::tooltip::Help;
use vello::kurbo::{Affine, Point, Rect, RoundedRect};

/// One track of the song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectDialogTrack {
    /// The track's name.
    pub name: String,
    /// What it plays in the song (its device's type).
    pub source: String,
    /// Its clips.
    pub clips: usize,
    /// An audio track (it plays its recordings); otherwise it plays notes.
    pub audio: bool,
    /// It is brought in.
    pub include: bool,
    /// The name of the Atomik instrument it gets (empty for an audio track).
    pub instrument: String,
}

/// What the dialog shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectDialogState {
    /// The file's name.
    pub file: String,
    /// The tracks, top to bottom.
    pub tracks: Vec<ProjectDialogTrack>,
    /// The song's tempo, meter and loop replace this song's.
    pub song_settings: bool,
    /// What is not imported, one short line each.
    pub left_out: Vec<String>,
}

/// A box or button of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectDialogChoice {
    /// Bring a track in, or leave it out.
    ToggleTrack(usize),
    /// The instrument before this one for a track.
    PrevInstrument(usize),
    /// The instrument after this one for a track.
    NextInstrument(usize),
    /// Take the song's tempo, meter and loop, or not.
    ToggleSongSettings,
    /// Import.
    Import,
    /// Close the dialog.
    Cancel,
}

const DIALOG_W: f64 = 680.0;
const ROW_H: f64 = 24.0;
const VISIBLE: usize = 14;
const BOX: f64 = 14.0;
const PAD: f64 = 8.0;
const BUTTON_W: f64 = 96.0;
const BUTTON_H: f64 = 28.0;
const HEAD: f64 = 84.0;
const ARROW_W: f64 = 20.0;
const NAME_X: f64 = 44.0;
const SOURCE_X: f64 = 250.0;
const INSTRUMENT_X: f64 = 440.0;
const WRAP: usize = 96;

/// The dialog. See the module documentation.
#[derive(Debug)]
pub struct ProjectDialogView {
    scale: f64,
    size: (f64, f64),
    state: ProjectDialogState,
    scroll: usize,
    hover: Option<Point>,
    repaint: bool,
}

impl ProjectDialogView {
    /// A dialog showing `state` in a window of `size` logical pixels.
    pub fn new(size: (f64, f64), state: ProjectDialogState) -> Self {
        Self {
            scale: 1.0,
            size,
            state,
            scroll: 0,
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
    pub fn set_state(&mut self, state: ProjectDialogState) {
        if state != self.state {
            self.state = state;
            self.scroll = self.scroll.min(self.max_scroll());
            self.repaint = true;
        }
    }

    /// What the dialog shows.
    pub fn state(&self) -> &ProjectDialogState {
        &self.state
    }

    /// True when something changed since the last [`Self::paint`].
    pub fn needs_repaint(&self) -> bool {
        self.repaint
    }

    /// The first track row shown.
    pub fn scroll(&self) -> usize {
        self.scroll
    }

    fn max_scroll(&self) -> usize {
        self.state.tracks.len().saturating_sub(VISIBLE)
    }

    fn rows_shown(&self) -> usize {
        self.state.tracks.len().clamp(1, VISIBLE)
    }

    fn note_lines(&self) -> Vec<String> {
        if self.state.left_out.is_empty() {
            return Vec::new();
        }
        let text = tf(
            "Not imported: {list}",
            &[("list", &self.state.left_out.join("; "))],
        );
        let mut lines = wrap(&text, WRAP);
        lines.truncate(4);
        lines
    }

    fn height(&self) -> f64 {
        HEAD + self.rows_shown() as f64 * ROW_H
            + 10.0
            + ROW_H
            + 10.0
            + self.note_lines().len() as f64 * 16.0
            + 14.0
            + BUTTON_H
            + PAD * 2.0
    }

    /// The card, centred in the window.
    pub fn card(&self) -> Rect {
        let h = self.height();
        let x0 = ((self.size.0 - DIALOG_W) / 2.0).max(0.0);
        let y0 = ((self.size.1 - h) / 2.0).max(0.0);
        Rect::new(x0, y0, x0 + DIALOG_W, y0 + h)
    }

    /// The rows of the tracks shown: the track's index and its row.
    pub fn rows(&self) -> Vec<(usize, Rect)> {
        let card = self.card();
        (self.scroll..self.state.tracks.len())
            .take(VISIBLE)
            .enumerate()
            .map(|(n, i)| {
                let y = card.y0 + HEAD + n as f64 * ROW_H;
                (i, Rect::new(card.x0 + 18.0, y, card.x1 - 18.0, y + ROW_H))
            })
            .collect()
    }

    /// The boxes and arrows, with what each does.
    pub fn boxes(&self) -> Vec<(ProjectDialogChoice, Rect)> {
        let card = self.card();
        let mut out = Vec::new();
        for (i, r) in self.rows() {
            out.push((
                ProjectDialogChoice::ToggleTrack(i),
                Rect::new(r.x0, r.y0, card.x0 + INSTRUMENT_X - 8.0, r.y1),
            ));
            if !self.state.tracks[i].audio {
                let x = card.x0 + INSTRUMENT_X;
                out.push((
                    ProjectDialogChoice::PrevInstrument(i),
                    Rect::new(x, r.y0 + 2.0, x + ARROW_W, r.y1 - 2.0),
                ));
                out.push((
                    ProjectDialogChoice::NextInstrument(i),
                    Rect::new(r.x1 - ARROW_W, r.y0 + 2.0, r.x1, r.y1 - 2.0),
                ));
            }
        }
        let y = card.y0 + HEAD + self.rows_shown() as f64 * ROW_H + 10.0;
        out.push((
            ProjectDialogChoice::ToggleSongSettings,
            Rect::new(card.x0 + 18.0, y, card.x1 - 18.0, y + ROW_H),
        ));
        out
    }

    /// The buttons, right to left from the corner of the card.
    pub fn choices(&self) -> Vec<(ProjectDialogChoice, Rect)> {
        let card = self.card();
        let y = card.y1 - PAD * 2.0 - BUTTON_H;
        let mut x1 = card.x1 - 2.0 * PAD;
        [ProjectDialogChoice::Import, ProjectDialogChoice::Cancel]
            .into_iter()
            .map(|choice| {
                let r = Rect::new(x1 - BUTTON_W, y, x1, y + BUTTON_H);
                x1 -= BUTTON_W + PAD;
                (choice, r)
            })
            .collect()
    }

    fn label(choice: ProjectDialogChoice) -> String {
        match choice {
            ProjectDialogChoice::Import => tr("Import").into_owned(),
            ProjectDialogChoice::Cancel => tr("Cancel").into_owned(),
            ProjectDialogChoice::ToggleSongSettings => {
                tr("Use the song's tempo, meter and loop").into_owned()
            }
            ProjectDialogChoice::PrevInstrument(_) => "\u{2039}".into(),
            ProjectDialogChoice::NextInstrument(_) => "\u{203a}".into(),
            ProjectDialogChoice::ToggleTrack(_) => String::new(),
        }
    }

    fn scroll_by(&mut self, rows: isize) {
        let next = (self.scroll as isize + rows).clamp(0, self.max_scroll() as isize) as usize;
        if next != self.scroll {
            self.scroll = next;
            self.repaint = true;
        }
    }

    /// Handles one event. The dialog is modal: it takes every event while it shows.
    pub fn handle(&mut self, event: &UiEvent) -> Vec<UiAction> {
        let mut out = Vec::new();
        let ask = |choice| UiAction::ProjectDialog(choice);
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
            UiEvent::Wheel { delta, .. } => {
                let rows = if delta.y > 0.0 { -3 } else { 3 };
                self.scroll_by(rows);
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } => {
                // The arrows first: they sit inside nothing else, but are small.
                let mut hits = self.boxes();
                hits.sort_by_key(|(c, _)| {
                    !matches!(
                        c,
                        ProjectDialogChoice::PrevInstrument(_)
                            | ProjectDialogChoice::NextInstrument(_)
                    )
                });
                if let Some((choice, _)) = self
                    .choices()
                    .into_iter()
                    .chain(hits)
                    .find(|(_, r)| r.contains(*pos))
                {
                    out.push(ask(choice));
                }
            }
            UiEvent::Key {
                key, pressed: true, ..
            } => match key {
                Key::Escape => out.push(ask(ProjectDialogChoice::Cancel)),
                Key::Enter => out.push(ask(ProjectDialogChoice::Import)),
                Key::Down => self.scroll_by(1),
                Key::Up => self.scroll_by(-1),
                Key::PageDown => self.scroll_by(VISIBLE as isize),
                Key::PageUp => self.scroll_by(-(VISIBLE as isize)),
                _ => {}
            },
            _ => {}
        }
        out
    }

    fn check(c: &mut dyn Canvas, t: &Theme, r: Rect, on: bool) -> Rect {
        let bx = Rect::new(
            r.x0 + 6.0,
            r.y0 + (ROW_H - BOX) / 2.0,
            r.x0 + 6.0 + BOX,
            r.y0 + (ROW_H + BOX) / 2.0,
        );
        c.stroke_with(RoundedRect::from_rect(bx, 3.0), 1.0, t.section_line);
        if on {
            c.fill_with(RoundedRect::from_rect(bx.inset(-3.0), 2.0), t.focus);
        }
        bx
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
        c.text(
            &TextRun::verbatim(
                tr("Import Song").into_owned(),
                Point::new(card.x0 + 18.0, card.y0 + 30.0),
                15.0,
                t.text,
            )
            .weight(600),
        );
        let count = self.state.tracks.iter().filter(|t| t.include).count();
        c.text(&TextRun::verbatim(
            tf(
                "{file}: {count} of {total} tracks",
                &[
                    ("file", &self.state.file),
                    ("count", &count.to_string()),
                    ("total", &self.state.tracks.len().to_string()),
                ],
            ),
            Point::new(card.x0 + 18.0, card.y0 + 52.0),
            11.5,
            t.text_muted,
        ));
        let head_y = card.y0 + HEAD - 8.0;
        for (x, text) in [
            (NAME_X, tr("Track")),
            (SOURCE_X, tr("In the song")),
            (INSTRUMENT_X, tr("Plays in Atomik")),
        ] {
            c.text(&TextRun::verbatim(
                text.into_owned(),
                Point::new(card.x0 + x, head_y),
                10.5,
                t.text_muted,
            ));
        }
        for (i, r) in self.rows() {
            let track = &self.state.tracks[i];
            if self.hover.is_some_and(|p| r.contains(p)) {
                c.fill_with(RoundedRect::from_rect(r, 4.0), t.browser_row);
            }
            Self::check(c, t, r, track.include);
            let text = if track.include { t.text } else { t.text_muted };
            c.text(&TextRun::verbatim(
                clip_text(&track.name, 28),
                Point::new(card.x0 + NAME_X, r.y0 + 16.5),
                12.0,
                text,
            ));
            c.text(&TextRun::verbatim(
                clip_text(&track.source, 26),
                Point::new(card.x0 + SOURCE_X, r.y0 + 16.5),
                11.0,
                t.text_muted,
            ));
            let x = card.x0 + INSTRUMENT_X;
            if track.audio {
                c.text(&TextRun::verbatim(
                    tf(
                        "Audio track ({count} clips)",
                        &[("count", &track.clips.to_string())],
                    ),
                    Point::new(x + ARROW_W, r.y0 + 16.5),
                    11.5,
                    text,
                ));
            } else {
                for (choice, a) in self.boxes() {
                    let mine = matches!(choice,
                        ProjectDialogChoice::PrevInstrument(j) | ProjectDialogChoice::NextInstrument(j) if j == i);
                    if !mine {
                        continue;
                    }
                    let lit = self.hover.is_some_and(|p| a.contains(p));
                    c.fill_with(
                        RoundedRect::from_rect(a, 4.0),
                        if lit { t.selection } else { t.browser_row },
                    );
                    c.text(
                        &TextRun::verbatim(
                            Self::label(choice),
                            Point::new(a.center().x, a.y0 + 15.0),
                            13.0,
                            t.text,
                        )
                        .align(Align::Center),
                    );
                }
                c.text(
                    &TextRun::verbatim(
                        track.instrument.clone(),
                        Point::new((x + ARROW_W + r.x1 - ARROW_W) / 2.0, r.y0 + 16.5),
                        11.5,
                        text,
                    )
                    .align(Align::Center),
                );
            }
        }
        if self.max_scroll() > 0 {
            let first = self.scroll + 1;
            let last = (self.scroll + VISIBLE).min(self.state.tracks.len());
            c.text(
                &TextRun::verbatim(
                    tf(
                        "{first}-{last} of {total} (scroll for more)",
                        &[
                            ("first", &first.to_string()),
                            ("last", &last.to_string()),
                            ("total", &self.state.tracks.len().to_string()),
                        ],
                    ),
                    Point::new(card.x1 - 18.0, card.y0 + 52.0),
                    10.5,
                    t.text_muted,
                )
                .align(Align::End),
            );
        }
        if let Some((choice, r)) = self
            .boxes()
            .into_iter()
            .find(|(c, _)| *c == ProjectDialogChoice::ToggleSongSettings)
        {
            if self.hover.is_some_and(|p| r.contains(p)) {
                c.fill_with(RoundedRect::from_rect(r, 4.0), t.browser_row);
            }
            let bx = Self::check(c, t, r, self.state.song_settings);
            c.text(&TextRun::verbatim(
                Self::label(choice),
                Point::new(bx.x1 + 10.0, r.y0 + 16.5),
                12.0,
                t.text,
            ));
            for (n, line) in self.note_lines().iter().enumerate() {
                c.text(&TextRun::verbatim(
                    line.clone(),
                    Point::new(card.x0 + 18.0, r.y1 + 22.0 + n as f64 * 16.0),
                    11.0,
                    t.text_muted,
                ));
            }
        }
        for (choice, r) in self.choices() {
            let lit = self.hover.is_some_and(|p| r.contains(p));
            c.fill_with(
                RoundedRect::from_rect(r, 6.0),
                if lit { t.selection } else { t.browser_row },
            );
            c.text(
                &TextRun::verbatim(
                    Self::label(choice),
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

    /// The tooltip of a button, box or arrow.
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        let (choice, r) = self
            .choices()
            .into_iter()
            .chain(self.boxes())
            .find(|(_, r)| r.contains(pos))?;
        let (text, id) = match choice {
            ProjectDialogChoice::Import => (
                "Add the checked tracks to this song in one undo step",
                "modal.project.import",
            ),
            ProjectDialogChoice::Cancel => ("Import nothing", "modal.project.cancel"),
            ProjectDialogChoice::ToggleTrack(_) => (
                "Bring this track in, or leave it out",
                "modal.project.track",
            ),
            ProjectDialogChoice::PrevInstrument(_) | ProjectDialogChoice::NextInstrument(_) => (
                "Choose the Atomik instrument that plays this track's notes",
                "modal.project.instrument",
            ),
            ProjectDialogChoice::ToggleSongSettings => (
                "Replace this song's tempo, meter and loop with the imported song's",
                "modal.project.song",
            ),
        };
        Some(Help::new(r, text).id(id))
    }
}

/// `text` cut to `max` characters, with an ellipsis when it was longer.
fn clip_text(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut s: String = text.chars().take(max.saturating_sub(1)).collect();
        s.push('\u{2026}');
        s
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Modifiers;
    use vello::kurbo::Vec2;

    fn state(n: usize) -> ProjectDialogState {
        ProjectDialogState {
            file: "song.reason".into(),
            tracks: (0..n)
                .map(|i| ProjectDialogTrack {
                    name: format!("Track {i}"),
                    source: "SubTractor Analog Synth".into(),
                    clips: 2,
                    audio: i % 3 == 2,
                    include: true,
                    instrument: if i % 3 == 2 {
                        String::new()
                    } else {
                        "Poly Synth".into()
                    },
                })
                .collect(),
            song_settings: true,
            left_out: vec!["mixer settings".into()],
        }
    }

    fn click(v: &mut ProjectDialogView, at: Point) -> Vec<UiAction> {
        v.handle(&UiEvent::PointerDown {
            pos: at,
            button: PointerButton::Primary,
            modifiers: Modifiers::default(),
            clicks: 1,
        })
    }

    #[test]
    fn rows_boxes_and_arrows_say_what_they_do() {
        let mut v = ProjectDialogView::new((1200.0, 900.0), state(3));
        let boxes = v.boxes();
        let (_, arrow) = boxes
            .iter()
            .find(|(c, _)| *c == ProjectDialogChoice::NextInstrument(1))
            .unwrap();
        assert_eq!(
            click(&mut v, arrow.center()),
            vec![UiAction::ProjectDialog(
                ProjectDialogChoice::NextInstrument(1)
            )]
        );
        // An audio track has no instrument arrows.
        assert!(
            !boxes
                .iter()
                .any(|(c, _)| *c == ProjectDialogChoice::NextInstrument(2))
        );
        let (_, row) = boxes
            .iter()
            .find(|(c, _)| *c == ProjectDialogChoice::ToggleTrack(0))
            .unwrap();
        assert_eq!(
            click(&mut v, row.center()),
            vec![UiAction::ProjectDialog(ProjectDialogChoice::ToggleTrack(0))]
        );
        let (_, import) = v.choices()[0];
        assert_eq!(
            click(&mut v, import.center()),
            vec![UiAction::ProjectDialog(ProjectDialogChoice::Import)]
        );
    }

    #[test]
    fn a_long_list_scrolls_and_the_keys_answer() {
        let mut v = ProjectDialogView::new((1200.0, 900.0), state(30));
        assert_eq!(v.rows().len(), VISIBLE);
        v.handle(&UiEvent::Wheel {
            delta: Vec2::new(0.0, -1.0),
            pos: v.card().center(),
            modifiers: Modifiers::default(),
        });
        assert_eq!(v.scroll(), 3);
        assert_eq!(v.rows()[0].0, 3);
        for _ in 0..20 {
            v.handle(&UiEvent::Wheel {
                delta: Vec2::new(0.0, -1.0),
                pos: v.card().center(),
                modifiers: Modifiers::default(),
            });
        }
        assert_eq!(v.scroll(), 30 - VISIBLE);
        let esc = v.handle(&UiEvent::Key {
            key: Key::Escape,
            pressed: true,
            modifiers: Modifiers::default(),
        });
        assert_eq!(
            esc,
            vec![UiAction::ProjectDialog(ProjectDialogChoice::Cancel)]
        );
    }
}
