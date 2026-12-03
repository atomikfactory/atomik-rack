//! The preset list of a plugin window's strip: a small pop-up under the preset name with a search
//! box and the list of the plugin's presets (CLAP presets, preset files, the program lists of a
//! VST3 plugin).
//!
//! ```text
//! +-------------------------------+
//! | Search presets                |
//! | Factory  ·  Warm Pad          |
//! | Factory  ·  Glass Bells       |
//! | ...                           |
//! +-------------------------------+
//! ```
//!
//! The pop-up is drawn into a small window of its own (the strip is a window of its own too), so
//! it works in its own logical units from `(0, 0)`: [`PluginPresetPopup::size`] is the size the
//! window needs. Typing narrows the list (every word typed must be in the group or the name of a
//! preset, case ignored); Up and Down, PageUp and PageDown, Home and End move the highlighted
//! row, Enter loads it, and Esc, a click outside or the window losing the focus closes the pop-up
//! (the host closes it on those last two: [`PluginPresetPopup::handle`] sees only what happens
//! in the pop-up). A click on a row loads that preset ([`UiAction::LoadPluginPreset`], one undo
//! step like the other ways to load one).
//!
//! The pop-up owns nothing: the app opens it with the list ([`PluginPresetPopup::open`]) and acts
//! on the [`PresetPopupOutcome`] a [`PluginPresetPopup::handle`] returns.

use crate::action::UiAction;
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::event::{Key, PointerButton, UiEvent};
use crate::paint::fit_label_raw;
use crate::plugin_data::PresetItem;
use crate::seq_paint::{self as sp, SeqTheme};
use crate::theme::Theme;
use atomik_model::DeviceKey;
use vello::kurbo::{Affine, Point, Rect, RoundedRect, Size};

/// The width of the pop-up (logical pixels).
pub const POPUP_W: f64 = 320.0;
/// The height of a row of the list.
pub const POPUP_ROW_H: f64 = 20.0;
/// Rows the list shows before it scrolls.
pub const POPUP_ROWS: usize = 14;
const SEARCH_H: f64 = 28.0;
const PAD: f64 = 4.0;
const FONT: f32 = 10.5;

/// What the pop-up asks the host to do after an event.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PresetPopupOutcome {
    /// The actions for the app (loading the chosen preset).
    pub actions: Vec<UiAction>,
    /// The pop-up is done: the host closes its window.
    pub close: bool,
}

/// The preset pop-up. See the module documentation.
#[derive(Debug)]
pub struct PluginPresetPopup {
    st: SeqTheme,
    scale: f64,
    device: Option<DeviceKey>,
    list: Vec<PresetItem>,
    current: Option<String>,
    query: String,
    /// The indexes of `list` that match the query, in list order.
    matches: Vec<usize>,
    /// The highlighted row, an index of `matches`.
    selected: usize,
    /// The first row of `matches` in view.
    first: usize,
    /// Rows of the window (fixed while the pop-up is open, so the window keeps its size).
    rows: usize,
    repaint: bool,
}

impl PluginPresetPopup {
    /// A closed pop-up.
    pub fn new(theme: Theme) -> Self {
        Self {
            st: SeqTheme::from_theme(&theme),
            scale: 1.0,
            device: None,
            list: Vec::new(),
            current: None,
            query: String::new(),
            matches: Vec::new(),
            selected: 0,
            first: 0,
            rows: 1,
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

    /// Opens the pop-up on `list` (the plugin's presets), with `current` (the id of the preset
    /// loaded last) highlighted. An empty list opens nothing.
    pub fn open(&mut self, device: DeviceKey, list: Vec<PresetItem>, current: Option<String>) {
        if list.is_empty() {
            self.close();
            return;
        }
        self.rows = list.len().min(POPUP_ROWS);
        self.device = Some(device);
        self.list = list;
        self.current = current;
        self.query.clear();
        self.refilter();
        let at = self.current.as_deref().and_then(|c| {
            self.matches
                .iter()
                .position(|&i| self.list[i].id.as_str() == c)
        });
        self.selected = at.unwrap_or(0);
        self.first = self.selected.saturating_sub(self.rows / 2);
        self.keep_in_view();
        self.repaint = true;
    }

    /// Closes the pop-up and forgets the list.
    pub fn close(&mut self) {
        if self.device.take().is_some() {
            self.repaint = true;
        }
        self.list.clear();
        self.matches.clear();
        self.query.clear();
    }

    /// True while the pop-up is open.
    pub fn is_open(&self) -> bool {
        self.device.is_some()
    }

    /// The plugin device whose presets the pop-up lists.
    pub fn device(&self) -> Option<&DeviceKey> {
        self.device.as_ref()
    }

    /// The text typed in the search box.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The presets that match the query, in list order.
    pub fn visible(&self) -> Vec<&PresetItem> {
        self.matches.iter().map(|&i| &self.list[i]).collect()
    }

    /// The highlighted preset.
    pub fn highlighted(&self) -> Option<&PresetItem> {
        self.matches.get(self.selected).map(|&i| &self.list[i])
    }

    /// The size the window needs (logical pixels).
    pub fn size(&self) -> Size {
        Size::new(
            POPUP_W,
            SEARCH_H + 2.0 * PAD + self.rows as f64 * POPUP_ROW_H,
        )
    }

    fn bounds(&self) -> Rect {
        Rect::from_origin_size(Point::ORIGIN, self.size())
    }

    /// The search box.
    pub fn search_rect(&self) -> Rect {
        Rect::new(PAD, PAD, POPUP_W - PAD, PAD + SEARCH_H - 6.0)
    }

    /// Row `k` (0 is the first in view).
    pub fn row_rect(&self, k: usize) -> Rect {
        let y = SEARCH_H + PAD + k as f64 * POPUP_ROW_H;
        Rect::new(PAD, y, POPUP_W - PAD, y + POPUP_ROW_H)
    }

    fn rows_in_view(&self) -> std::ops::Range<usize> {
        self.first..(self.first + self.rows).min(self.matches.len())
    }

    /// The index (of the matches) of the row under `pos`.
    pub fn row_at(&self, pos: Point) -> Option<usize> {
        self.rows_in_view()
            .enumerate()
            .find(|(k, _)| self.row_rect(*k).contains(pos))
            .map(|(_, i)| i)
    }

    /// True when something changed since the last [`Self::paint`] (call [`Self::painted`]).
    pub fn needs_repaint(&self) -> bool {
        self.repaint
    }

    /// The host painted the pop-up.
    pub fn painted(&mut self) {
        self.repaint = false;
    }

    fn refilter(&mut self) {
        let terms: Vec<String> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        self.matches = self
            .list
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                let hay = format!("{} {}", p.group, p.name).to_lowercase();
                terms.iter().all(|t| hay.contains(t.as_str()))
            })
            .map(|(i, _)| i)
            .collect();
        self.selected = 0;
        self.first = 0;
    }

    fn keep_in_view(&mut self) {
        let last = self.matches.len().saturating_sub(self.rows);
        if self.selected < self.first {
            self.first = self.selected;
        } else if self.selected >= self.first + self.rows {
            self.first = self.selected + 1 - self.rows;
        }
        self.first = self.first.min(last);
    }

    fn select(&mut self, k: usize) {
        let k = k.min(self.matches.len().saturating_sub(1));
        if k != self.selected {
            self.selected = k;
            self.repaint = true;
        }
        self.keep_in_view();
    }

    fn choose(&mut self, out: &mut PresetPopupOutcome) {
        if let (Some(device), Some(p)) = (self.device.clone(), self.highlighted()) {
            out.actions.push(UiAction::LoadPluginPreset {
                device,
                preset: p.id.clone(),
            });
            out.close = true;
        }
    }

    fn typed(&mut self, text: &str) {
        let before = self.query.len();
        self.query.extend(text.chars().filter(|c| !c.is_control()));
        if self.query.len() != before {
            self.refilter();
            self.repaint = true;
        }
    }

    /// Handles one event (in the pop-up's logical coordinates) and says what the host does.
    pub fn handle(&mut self, event: &UiEvent) -> PresetPopupOutcome {
        let mut out = PresetPopupOutcome::default();
        if !self.is_open() {
            return out;
        }
        match event {
            UiEvent::ScaleChanged(s) => self.set_scale(*s),
            UiEvent::PointerMove { pos, .. } => {
                if let Some(i) = self.row_at(*pos) {
                    self.select(i);
                }
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } => {
                if let Some(i) = self.row_at(*pos) {
                    self.select(i);
                    self.choose(&mut out);
                } else if !self.bounds().contains(*pos) {
                    out.close = true;
                }
            }
            UiEvent::Wheel { delta, pos, .. } if self.bounds().contains(*pos) => {
                let last = self.matches.len().saturating_sub(self.rows);
                let first = if delta.y < 0.0 {
                    self.first + 3
                } else {
                    self.first.saturating_sub(3)
                };
                self.first = first.min(last);
                self.repaint = true;
            }
            UiEvent::Key {
                key,
                modifiers,
                pressed: true,
            } => match key {
                Key::Escape => out.close = true,
                Key::Enter | Key::Numpad(crate::event::NumpadKey::Enter) => self.choose(&mut out),
                Key::Down => self.select(self.selected + 1),
                Key::Up => self.select(self.selected.saturating_sub(1)),
                Key::PageDown => self.select(self.selected + self.rows),
                Key::PageUp => self.select(self.selected.saturating_sub(self.rows)),
                Key::Home => self.select(0),
                Key::End => self.select(usize::MAX),
                Key::Backspace => {
                    if self.query.pop().is_some() {
                        self.refilter();
                        self.repaint = true;
                    }
                }
                Key::Space => self.typed(" "),
                Key::Char(c) if !modifiers.ctrl && !modifiers.meta => {
                    let mut buf = [0u8; 4];
                    self.typed(c.encode_utf8(&mut buf));
                }
                _ => {}
            },
            UiEvent::Ime(crate::event::ImeEvent::Commit(text)) => self.typed(text),
            _ => {}
        }
        out
    }

    /// Paints the pop-up (scaled by the scale factor).
    pub fn paint(&self, c: &mut dyn Canvas) {
        let st = &self.st;
        let t = &st.base;
        let b = self.bounds();
        c.push_transform(Affine::scale(self.scale));
        c.push_clip(&b.into());
        c.fill_with(b, t.tooltip_bg);
        c.stroke_with(b.inset(-0.5), 1.0, t.ink.with_alpha(0.14));
        let search = self.search_rect();
        sp::lcd(c, st, search, Some(st.loop_on));
        let base = search.y0 + 15.0;
        if self.query.is_empty() {
            c.text(
                &TextRun::new(
                    crate::i18n::tr("Search presets").into_owned(),
                    pt(search.x0 + 8.0, base),
                    FONT,
                    t.text_muted,
                )
                .align(Align::Start),
            );
        } else {
            let shown = fit_label_raw(&format!("{}|", self.query), search.width() - 16.0, FONT);
            c.text(
                &TextRun::verbatim(shown, pt(search.x0 + 8.0, base), FONT, t.text)
                    .align(Align::Start),
            );
        }
        if self.matches.is_empty() {
            c.text(
                &TextRun::new(
                    crate::i18n::tr("No preset matches").into_owned(),
                    pt(PAD + 8.0, SEARCH_H + PAD + 14.0),
                    FONT,
                    t.text_muted,
                )
                .align(Align::Start),
            );
        }
        for (k, i) in self.rows_in_view().enumerate() {
            let r = self.row_rect(k);
            let p = &self.list[self.matches[i]];
            if i == self.selected {
                c.fill_with(RoundedRect::from_rect(r, 3.0), t.browser_row);
            }
            let label = if p.group.is_empty() {
                p.name.clone()
            } else {
                format!("{}  \u{b7}  {}", p.group, p.name)
            };
            let current = self.current.as_deref() == Some(p.id.as_str());
            c.text(
                &TextRun::verbatim(
                    fit_label_raw(&label, r.width() - 16.0, FONT),
                    pt(r.x0 + 8.0, r.y1 - 6.0),
                    FONT,
                    if current { st.loop_on } else { t.text },
                )
                .align(Align::Start),
            );
        }
        c.pop_clip();
        c.pop_transform();
    }
}
