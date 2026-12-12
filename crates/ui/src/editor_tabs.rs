//! The editor tabs: one row at the top of the lower pane that switches between the editors the
//! pane can show.
//!
//! ```text
//! [Piano Roll] [Steps] [Tab] [Chords] [Trainer] [Sample] [Slices] [Audio]
//! ```
//!
//! The row shows while one of those editors fills the lower pane. The open editor is lit; a
//! click on another tab opens that editor (the host runs the editor's own command, so the tab
//! opens it on the same clip or device the menu entry does). A tab whose editor cannot open for
//! the current selection is greyed, and its tooltip says what to select or add. The view keeps
//! no state of the song: the host pushes the [`EditorTabItem`]s and handles the answer of
//! [`EditorTabsView::press`].

use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::seq_paint::{self as sp, SeqTheme};
use crate::theme::{Theme, mix};
use crate::tooltip::Help;
use vello::kurbo::{Affine, Point, Rect, RoundedRect};

/// Height of the row (logical pixels). The editor below it is this much shorter.
pub const EDITOR_TABS_HEIGHT: f64 = 24.0;

/// An editor of the lower pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorTab {
    /// The piano roll.
    PianoRoll,
    /// The drum machine's step editor.
    Steps,
    /// The tab (guitar staff) editor.
    Tab,
    /// The chord sheet.
    Chords,
    /// The chord trainer.
    Trainer,
    /// The sampler's sample editor.
    Sample,
    /// The loop slicer's slice editor.
    Slices,
    /// The audio clip editor.
    Audio,
}

impl EditorTab {
    /// Every tab, in the order the row shows them.
    pub const ALL: [EditorTab; 8] = [
        EditorTab::PianoRoll,
        EditorTab::Steps,
        EditorTab::Tab,
        EditorTab::Chords,
        EditorTab::Trainer,
        EditorTab::Sample,
        EditorTab::Slices,
        EditorTab::Audio,
    ];

    /// The label of the tab.
    pub fn label(self) -> &'static str {
        match self {
            EditorTab::PianoRoll => "Piano Roll",
            EditorTab::Steps => "Steps",
            EditorTab::Tab => "Tab",
            EditorTab::Chords => "Chords",
            EditorTab::Trainer => "Trainer",
            EditorTab::Sample => "Sampler",
            EditorTab::Slices => "Slices",
            EditorTab::Audio => "Audio",
        }
    }

    /// What the tab does, for its tooltip.
    pub fn help_text(self) -> &'static str {
        match self {
            EditorTab::PianoRoll => "Show the piano roll",
            EditorTab::Steps => "Show the step editor",
            EditorTab::Tab => "Show the tab editor",
            EditorTab::Chords => "Show the chord sheet",
            EditorTab::Trainer => "Show the chord trainer",
            EditorTab::Sample => "Show the sample editor",
            EditorTab::Slices => "Show the slice editor",
            EditorTab::Audio => "Show the audio clip editor",
        }
    }

    /// Why the tab is greyed (what to select or add to open the editor).
    pub fn reason(self) -> &'static str {
        match self {
            EditorTab::PianoRoll => "Add or select a note clip to open the piano roll",
            EditorTab::Steps => "Add a drum machine to open the step editor",
            EditorTab::Tab => "Add or select a note clip to open the tab editor",
            // These two open for any song: they are never greyed.
            EditorTab::Chords | EditorTab::Trainer => self.help_text(),
            EditorTab::Sample => "Add a sampler to open the sample editor",
            EditorTab::Slices => "Add a loop slicer to open the slice editor",
            EditorTab::Audio => "Select an audio clip to open the audio clip editor",
        }
    }

    /// The stable help id of the tab.
    pub fn help_id(self) -> &'static str {
        match self {
            EditorTab::PianoRoll => "editor.tab.piano_roll",
            EditorTab::Steps => "editor.tab.steps",
            EditorTab::Tab => "editor.tab.tab",
            EditorTab::Chords => "editor.tab.chords",
            EditorTab::Trainer => "editor.tab.trainer",
            EditorTab::Sample => "editor.tab.sample",
            EditorTab::Slices => "editor.tab.slices",
            EditorTab::Audio => "editor.tab.audio",
        }
    }

    /// The width of the tab (logical pixels): the label and its padding.
    fn width(self) -> f64 {
        self.label().chars().count() as f64 * 6.4 + 22.0
    }
}

/// One tab as the host shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorTabItem {
    /// The editor.
    pub tab: EditorTab,
    /// It is the editor that shows now.
    pub open: bool,
    /// The editor can open for the current selection (always true for the open one).
    pub enabled: bool,
}

/// The row of editor tabs. See the module documentation.
#[derive(Debug)]
pub struct EditorTabsView {
    st: SeqTheme,
    bounds: Rect,
    scale: f64,
    items: Vec<EditorTabItem>,
    hover: Option<Point>,
    repaint: bool,
}

impl EditorTabsView {
    /// A row with no tabs.
    pub fn new(theme: Theme) -> Self {
        Self {
            st: SeqTheme::from_theme(&theme),
            bounds: Rect::new(0.0, 0.0, 0.0, EDITOR_TABS_HEIGHT),
            scale: 1.0,
            items: Vec::new(),
            hover: None,
            repaint: true,
        }
    }

    /// Switches to `theme` and repaints.
    pub fn set_theme(&mut self, theme: Theme) {
        self.st = SeqTheme::from_theme(&theme);
        self.repaint = true;
    }

    /// Sets the display scale factor.
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.max(0.1);
        self.repaint = true;
    }

    /// Places the row (logical pixels).
    pub fn set_bounds(&mut self, bounds: Rect) {
        if bounds != self.bounds {
            self.bounds = bounds;
            self.repaint = true;
        }
    }

    /// The row's rectangle.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The tabs to show.
    pub fn set_items(&mut self, items: Vec<EditorTabItem>) {
        if items != self.items {
            self.items = items;
            self.repaint = true;
        }
    }

    /// The tabs shown.
    pub fn items(&self) -> &[EditorTabItem] {
        &self.items
    }

    /// The pointer is at `pos` (`None`: it left).
    pub fn set_hover(&mut self, pos: Option<Point>) {
        if pos != self.hover {
            self.hover = pos;
            self.repaint = true;
        }
    }

    /// Whether something changed since the last paint.
    pub fn needs_repaint(&self) -> bool {
        self.repaint
    }

    /// The rectangle of every tab, left to right.
    pub fn tab_rects(&self) -> Vec<(Rect, EditorTabItem)> {
        let mut x = self.bounds.x0 + 6.0;
        let (y0, y1) = (self.bounds.y0 + 3.0, self.bounds.y1 - 3.0);
        let mut out = Vec::with_capacity(self.items.len());
        for item in &self.items {
            let w = item.tab.width();
            out.push((Rect::new(x, y0, x + w, y1), *item));
            x += w + 3.0;
        }
        out
    }

    /// The tab at `pos`.
    pub fn tab_at(&self, pos: Point) -> Option<EditorTabItem> {
        self.tab_rects()
            .into_iter()
            .find(|(r, _)| r.contains(pos))
            .map(|(_, item)| item)
    }

    /// A press at `pos`: the editor to open, when it is on an enabled tab that is not the open
    /// one.
    pub fn press(&self, pos: Point) -> Option<EditorTab> {
        self.tab_at(pos)
            .filter(|item| item.enabled && !item.open)
            .map(|item| item.tab)
    }

    /// The tooltip of the tab at `pos`: what the tab does, or why it is greyed.
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        let (rect, item) = self
            .tab_rects()
            .into_iter()
            .find(|(r, _)| r.contains(pos))?;
        let text = if item.enabled {
            item.tab.help_text()
        } else {
            item.tab.reason()
        };
        Some(Help::new(rect, text).id(item.tab.help_id()))
    }

    /// Paints the row.
    pub fn paint(&mut self, c: &mut dyn Canvas) {
        let st = &self.st;
        let t = &st.base;
        c.push_transform(Affine::scale(self.scale));
        c.push_clip(&self.bounds.into());
        sp::rect(c, self.bounds, st.header);
        sp::line(
            c,
            self.bounds.x0,
            self.bounds.y1 - 0.5,
            self.bounds.x1,
            self.bounds.y1 - 0.5,
            st.separator,
        );
        for (r, item) in self.tab_rects() {
            let hot = item.enabled && self.hover.is_some_and(|p| r.contains(p));
            let face = if item.open {
                mix(t.highlight, t.button, 0.25)
            } else if hot {
                mix(t.button, t.text, 0.12)
            } else {
                t.button
            };
            c.fill_with(RoundedRect::from_rect(r, 3.0), face);
            c.stroke_with(
                RoundedRect::from_rect(r.inset(-0.5), 3.5),
                1.0,
                t.bevel_dark,
            );
            let colour = if item.open {
                t.on_accent
            } else if item.enabled {
                t.text
            } else {
                t.text_muted
            };
            c.text(
                &TextRun::new(
                    item.tab.label(),
                    pt(r.center().x, r.center().y + 3.5),
                    9.5,
                    colour,
                )
                .align(Align::Center)
                .weight(700),
            );
        }
        c.pop_clip();
        c.pop_transform();
        self.repaint = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(open: EditorTab, disabled: &[EditorTab]) -> Vec<EditorTabItem> {
        EditorTab::ALL
            .iter()
            .map(|&tab| EditorTabItem {
                tab,
                open: tab == open,
                enabled: !disabled.contains(&tab),
            })
            .collect()
    }

    fn view(open: EditorTab, disabled: &[EditorTab]) -> EditorTabsView {
        let mut v = EditorTabsView::new(Theme::default());
        v.set_bounds(Rect::new(10.0, 100.0, 900.0, 100.0 + EDITOR_TABS_HEIGHT));
        v.set_items(items(open, disabled));
        v
    }

    #[test]
    fn the_tabs_sit_in_order_inside_the_row_without_overlap() {
        let v = view(EditorTab::PianoRoll, &[]);
        let rects = v.tab_rects();
        assert_eq!(rects.len(), EditorTab::ALL.len());
        for pair in rects.windows(2) {
            assert!(pair[0].0.x1 < pair[1].0.x0, "{pair:?}");
        }
        for (r, _) in &rects {
            assert!(v.bounds().contains(r.center()));
        }
    }

    #[test]
    fn a_press_opens_an_enabled_tab_that_is_not_open() {
        let v = view(EditorTab::PianoRoll, &[EditorTab::Sample]);
        let centre = |tab| {
            v.tab_rects()
                .into_iter()
                .find(|(_, i)| i.tab == tab)
                .map(|(r, _)| r.center())
                .expect("the tab is in the row")
        };
        assert_eq!(v.press(centre(EditorTab::Tab)), Some(EditorTab::Tab));
        assert_eq!(v.press(centre(EditorTab::PianoRoll)), None, "already open");
        assert_eq!(v.press(centre(EditorTab::Sample)), None, "greyed");
        assert_eq!(v.press(Point::new(5.0, 5.0)), None, "outside the row");
    }

    #[test]
    fn a_greyed_tab_says_why_and_an_enabled_one_says_what_it_does() {
        let v = view(EditorTab::PianoRoll, &[EditorTab::Audio]);
        let at = |tab| {
            let (r, _) = v
                .tab_rects()
                .into_iter()
                .find(|(_, i)| i.tab == tab)
                .expect("the tab is in the row");
            v.help_at(r.center())
        };
        let audio = at(EditorTab::Audio).map(|h| h.text.to_string());
        assert_eq!(
            audio.as_deref(),
            Some("Select an audio clip to open the audio clip editor")
        );
        let tab = at(EditorTab::Tab).map(|h| h.text.to_string());
        assert_eq!(tab.as_deref(), Some("Show the tab editor"));
        assert!(v.help_at(Point::new(5.0, 5.0)).is_none());
    }
}
