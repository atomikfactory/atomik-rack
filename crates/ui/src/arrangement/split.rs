//! The split of the [`ArrangementView`]: two views of the same song at once, one above the other,
//! with a draggable divider between them.
//!
//! * **One document, one selection.** The view is still one value: the song, the selection, the
//!   tool, the snap, the playhead and every edit exist once, so a clip selected in one pane is
//!   selected in the other and an edit made in either is one step of the one undo history.
//! * **What each pane owns.** Its rectangle, its time axis (the horizontal scroll and zoom), its
//!   vertical scroll, the drag and the context menu in progress, what the pointer is over, its
//!   recorded layers and its follow pause. These live in a [`PaneLocal`]. The pane that is
//!   *active* has its [`PaneLocal`] unpacked into the view's own fields, so every handler of the
//!   view works on it unchanged; the other pane's sits in [`SplitUi`] and is swapped in to be
//!   painted or when the pointer goes over it.
//! * **Which pane is active.** The one the pointer is over (a pointer move, a press, the wheel, a
//!   file or clip carried over it), unless it is busy with a drag or a menu, which keep their pane
//!   until they end. Keys and commands go to the active pane.
//! * **The chrome.** The marker list and the inspector, when shown, belong to the top pane.
//!
//! Everything here is view state: nothing touches the document. The host saves
//! [`ArrangementView::split_visible`] and [`ArrangementView::split_fraction`].

use super::{ArrangementView, Drag, Hit, Menu, paint_cache::PaintCache};
use crate::canvas::{Canvas, CanvasExt, pt};
use crate::cursor::CursorHint;
use crate::event::{PointerButton, UiEvent};
use crate::seq_paint as sp;
use crate::theme::mix;
use crate::timeline::TimeAxis;
use vello::kurbo::{Affine, Line, Point, Rect};

/// Height of the divider between the two panes.
pub const DIVIDER_HEIGHT: f64 = 6.0;
/// The smallest share of the height the top pane takes.
pub const MIN_SPLIT_FRACTION: f64 = 0.15;
/// The largest share of the height the top pane takes.
pub const MAX_SPLIT_FRACTION: f64 = 0.85;
/// Where the divider starts: halfway.
pub const DEFAULT_SPLIT_FRACTION: f64 = 0.5;
/// The shortest a pane is drawn, in pixels, when the area is tall enough for two.
const MIN_PANE_PX: f64 = 72.0;

/// One of the two panes of a split arrangement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitPane {
    /// The upper pane (it also holds the marker list and the inspector).
    Top,
    /// The lower pane.
    Bottom,
}

impl SplitPane {
    fn other(self) -> Self {
        match self {
            SplitPane::Top => SplitPane::Bottom,
            SplitPane::Bottom => SplitPane::Top,
        }
    }
}

/// What one pane owns (see the module docs).
#[derive(Debug)]
pub(super) struct PaneLocal {
    pub outer: Rect,
    pub bounds: Rect,
    pub axis: TimeAxis,
    pub scroll_y: f64,
    pub drag: Drag,
    pub hover: Option<Hit>,
    pub menu: Option<Menu>,
    pub pc: PaintCache,
    /// `(follow paused, zoomed to selection)`: [`crate::ViewportState::pane_state`].
    pub vp: (bool, bool),
}

/// The state of a split view.
#[derive(Debug)]
pub(super) struct SplitUi {
    /// The whole area the host gave the view.
    pub whole: Rect,
    /// The pane that is not unpacked into the view's fields.
    pub other: PaneLocal,
    /// Which pane is unpacked into the view's fields.
    pub active: SplitPane,
    /// The divider is being dragged.
    pub divider_drag: bool,
    /// The pointer is over the divider.
    pub divider_hover: bool,
}

/// The rectangles of the top pane, the divider and the bottom pane for `fraction` of `whole`.
fn pane_rects(whole: Rect, fraction: f64) -> (Rect, Rect, Rect) {
    let avail = (whole.height() - DIVIDER_HEIGHT).max(0.0);
    let mut top = (avail * clamp_fraction(fraction)).round();
    if avail >= 2.0 * MIN_PANE_PX {
        top = top.clamp(MIN_PANE_PX, avail - MIN_PANE_PX);
    }
    let y1 = (whole.y0 + top).min(whole.y1);
    let y2 = (y1 + DIVIDER_HEIGHT).min(whole.y1);
    (
        Rect::new(whole.x0, whole.y0, whole.x1, y1),
        Rect::new(whole.x0, y1, whole.x1, y2),
        Rect::new(whole.x0, y2, whole.x1, whole.y1),
    )
}

/// `fraction` kept within [`MIN_SPLIT_FRACTION`]`..=`[`MAX_SPLIT_FRACTION`] (the default for
/// anything that is not a number).
pub fn clamp_fraction(fraction: f64) -> f64 {
    if fraction.is_finite() {
        fraction.clamp(MIN_SPLIT_FRACTION, MAX_SPLIT_FRACTION)
    } else {
        DEFAULT_SPLIT_FRACTION
    }
}

/// The position a pointer event carries, if it carries one.
fn event_pos(event: &UiEvent) -> Option<Point> {
    match event {
        UiEvent::PointerMove { pos, .. }
        | UiEvent::PointerDown { pos, .. }
        | UiEvent::Wheel { pos, .. }
        | UiEvent::FileHover { pos, .. }
        | UiEvent::FileDrop { pos, .. } => Some(*pos),
        _ => None,
    }
}

impl ArrangementView {
    // ------------------------------------------------------------------ host API

    /// Whether the view shows two panes.
    pub fn split_visible(&self) -> bool {
        self.split.is_some()
    }

    /// Shows two views of the song (the second starts where the first is) or goes back to one
    /// (the active pane stays, with its scroll and zoom).
    pub fn set_split(&mut self, on: bool) {
        if on == self.split.is_some() {
            return;
        }
        if on {
            let other = PaneLocal {
                outer: self.outer,
                bounds: self.bounds,
                axis: self.axis,
                scroll_y: self.scroll_y,
                drag: Drag::None,
                hover: None,
                menu: None,
                pc: PaintCache::for_slot(1),
                vp: self.vp.pane_state(),
            };
            self.split = Some(Box::new(SplitUi {
                whole: self.outer,
                other,
                active: SplitPane::Top,
                divider_drag: false,
                divider_hover: false,
            }));
        } else if let Some(s) = self.split.take() {
            self.outer = s.whole;
        }
        self.apply_bounds();
        self.clamp_scroll();
        self.repaint = true;
    }

    /// The top pane's share of the height (what the host saves).
    pub fn split_fraction(&self) -> f64 {
        self.split_fraction
    }

    /// Moves the divider: the top pane takes `fraction` of the height (kept in range).
    pub fn set_split_fraction(&mut self, fraction: f64) {
        let f = clamp_fraction(fraction);
        if (f - self.split_fraction).abs() > f64::EPSILON {
            self.split_fraction = f;
            self.apply_bounds();
            self.repaint = true;
        }
    }

    /// The pane that takes the keys and the commands ([`SplitPane::Top`] without a split).
    pub fn active_pane(&self) -> SplitPane {
        self.split.as_ref().map_or(SplitPane::Top, |s| s.active)
    }

    /// The rectangle of `pane` (the whole view's without a split, for the top pane).
    pub fn pane_rect(&self, pane: SplitPane) -> Rect {
        match &self.split {
            None => self.outer,
            Some(s) => {
                let (top, _, bottom) = pane_rects(s.whole, self.split_fraction);
                match pane {
                    SplitPane::Top => top,
                    SplitPane::Bottom => bottom,
                }
            }
        }
    }

    /// The divider's rectangle, when the view is split.
    pub fn divider_rect(&self) -> Option<Rect> {
        self.split
            .as_ref()
            .map(|s| pane_rects(s.whole, self.split_fraction).1)
    }

    /// The pane under `pos`, when the view is split (the divider belongs to none).
    pub fn pane_at(&self, pos: Point) -> Option<SplitPane> {
        self.split.as_ref()?;
        [SplitPane::Top, SplitPane::Bottom]
            .into_iter()
            .find(|p| self.pane_rect(*p).contains(pos))
    }

    /// Makes `pane` the one that takes the keys and the commands (a drag or a menu in progress in
    /// the other pane ends with its release, so this waits for them).
    pub fn focus_pane(&mut self, pane: SplitPane) {
        if self.split.is_some() && self.active_pane() != pane && self.pane_is_free() {
            self.switch_pane();
        }
    }

    /// Makes the pane under `pos` the active one; whether the pane changed. The host calls this
    /// before it asks for a drop place at `pos`.
    pub fn focus_pane_at(&mut self, pos: Point) -> bool {
        match self.pane_at(pos) {
            Some(p) if p != self.active_pane() && self.pane_is_free() => {
                self.switch_pane();
                true
            }
            _ => false,
        }
    }

    // ------------------------------------------------------------------ internals

    /// Whether the active pane has no drag and no menu that would keep it.
    fn pane_is_free(&self) -> bool {
        matches!(self.drag, Drag::None) && self.menu.is_none()
    }

    /// Whether the active pane is the lower one: the marker list and the inspector are not there.
    pub(super) fn chrome_hidden(&self) -> bool {
        self.split
            .as_ref()
            .is_some_and(|s| s.active == SplitPane::Bottom)
    }

    /// The inspector strip shows in the pane in the view's fields.
    pub(super) fn insp_on(&self) -> bool {
        self.insp.visible && !self.chrome_hidden()
    }

    /// The marker list shows in the pane in the view's fields.
    pub(super) fn list_on(&self) -> bool {
        self.mk.list && !self.chrome_hidden()
    }

    /// Swaps the pane unpacked into the view's fields with the other one (no flags raised).
    fn swap_local(&mut self) {
        let Some(s) = self.split.as_mut() else {
            return;
        };
        let o = &mut s.other;
        std::mem::swap(&mut self.outer, &mut o.outer);
        std::mem::swap(&mut self.bounds, &mut o.bounds);
        std::mem::swap(&mut self.axis, &mut o.axis);
        std::mem::swap(&mut self.scroll_y, &mut o.scroll_y);
        std::mem::swap(&mut self.drag, &mut o.drag);
        std::mem::swap(&mut self.hover, &mut o.hover);
        std::mem::swap(&mut self.menu, &mut o.menu);
        std::mem::swap(&mut self.pc, &mut o.pc);
        let mine = self.vp.pane_state();
        self.vp.set_pane_state(o.vp);
        o.vp = mine;
        s.active = s.active.other();
        // The song may have changed under the pane while it was out.
        self.clamp_scroll();
    }

    /// Hands the keys and the pointer to the other pane.
    fn switch_pane(&mut self) {
        self.hover = None;
        self.swap_local();
        self.repaint = true;
    }

    /// Sets the rectangles of the two panes from the whole one and the divider's place.
    pub(super) fn layout_split(&mut self) {
        let Some(s) = self.split.as_ref() else {
            return;
        };
        let (top, _, bottom) = pane_rects(s.whole, self.split_fraction);
        let (mine, theirs) = if s.active == SplitPane::Top {
            (top, bottom)
        } else {
            (bottom, top)
        };
        self.outer = mine;
        self.apply_bounds_one();
        self.swap_local();
        self.outer = theirs;
        self.apply_bounds_one();
        self.swap_local();
    }

    /// Turns the pane-switching and divider part of an event into its effect. Returns whether the
    /// event was the divider's (nothing else sees it).
    pub(super) fn split_route(&mut self, event: &UiEvent) -> bool {
        let Some(s) = self.split.as_ref() else {
            return false;
        };
        let (whole, was_hover, dragging) = (s.whole, s.divider_hover, s.divider_drag);
        let div = pane_rects(whole, self.split_fraction).1;
        if dragging {
            match event {
                UiEvent::PointerMove { pos, .. } => {
                    self.divider_to(pos.y);
                    return true;
                }
                UiEvent::PointerUp { .. } => {
                    if let Some(s) = self.split.as_mut() {
                        s.divider_drag = false;
                    }
                    self.repaint = true;
                    return true;
                }
                _ => {}
            }
        }
        match event {
            UiEvent::PointerMove { pos, .. } if self.pane_is_free() => {
                let over = div.contains(*pos);
                if over != was_hover {
                    if let Some(s) = self.split.as_mut() {
                        s.divider_hover = over;
                    }
                    self.repaint = true;
                }
                if over {
                    self.hover = None;
                    return true;
                }
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } if self.pane_is_free() && div.contains(*pos) => {
                if let Some(s) = self.split.as_mut() {
                    s.divider_drag = true;
                }
                self.hover = None;
                self.repaint = true;
                return true;
            }
            UiEvent::PointerLeave => {
                if was_hover && let Some(s) = self.split.as_mut() {
                    s.divider_hover = false;
                    self.repaint = true;
                }
            }
            _ => {}
        }
        if let Some(pos) = event_pos(event) {
            let typing = self.is_text_owner() && !matches!(event, UiEvent::PointerDown { .. });
            if !typing {
                // The pane under the pointer takes over; the press that did it goes to it.
                self.focus_pane_at(pos);
            }
        }
        false
    }

    /// The divider follows the pointer to `y`.
    fn divider_to(&mut self, y: f64) {
        let Some(s) = self.split.as_ref() else {
            return;
        };
        let avail = (s.whole.height() - DIVIDER_HEIGHT).max(1.0);
        let f = (y - s.whole.y0 - DIVIDER_HEIGHT / 2.0) / avail;
        self.set_split_fraction(f);
    }

    /// The cursor over the divider.
    pub(super) fn divider_cursor(&self) -> Option<CursorHint> {
        let s = self.split.as_ref()?;
        (s.divider_drag || s.divider_hover).then_some(CursorHint::ResizeVertical)
    }

    /// Moves the follow of the other pane to `tick`: what [`ArrangementView::set_playhead`]
    /// does for the active one. Returns whether it scrolled.
    pub(super) fn split_follow(&mut self, tick: i64) -> bool {
        let armed = self.vp.follow_armed();
        let Some(s) = self.split.as_mut() else {
            return false;
        };
        let o = &mut s.other;
        armed && !o.vp.0 && o.axis.page_to(tick, o.bounds.x1)
    }

    // ------------------------------------------------------------------ painting

    /// Paints the other pane, then the active one, then the divider. The cached layers of both
    /// are replayed when nothing they show changed.
    pub(super) fn paint_split(
        &mut self,
        canvas: &mut dyn Canvas,
        doc: &atomik_model::RackDoc,
        registry: &atomik_device_sdk::Registry,
    ) {
        let flags = (self.repaint, self.playhead_dirty, self.headers_dirty);
        let focused = std::mem::replace(&mut self.focused, false);
        self.swap_local();
        self.paint_pane(canvas, doc, registry);
        self.swap_local();
        self.focused = focused;
        (self.repaint, self.playhead_dirty, self.headers_dirty) = flags;
        self.paint_pane(canvas, doc, registry);
        self.paint_divider(canvas);
    }

    fn paint_divider(&self, c: &mut dyn Canvas) {
        let (Some(s), Some(r)) = (self.split.as_ref(), self.divider_rect()) else {
            return;
        };
        let st = &self.st;
        c.push_transform(Affine::scale(self.scale));
        let lit = s.divider_drag || s.divider_hover;
        sp::rect(
            c,
            r,
            mix(st.ruler, st.base.focus, if lit { 0.55 } else { 0.0 }),
        );
        sp::line(c, r.x0, r.y0 + 0.5, r.x1, r.y0 + 0.5, st.separator);
        sp::line(c, r.x0, r.y1 - 0.5, r.x1, r.y1 - 0.5, st.separator);
        // A grip in the middle: three short dashes.
        let (cx, cy) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
        for dx in [-12.0, 0.0, 12.0] {
            c.stroke_with(
                Line::new(pt(cx + dx - 3.0, cy), pt(cx + dx + 3.0, cy)),
                1.5,
                st.base.text_muted,
            );
        }
        c.pop_transform();
    }
}
