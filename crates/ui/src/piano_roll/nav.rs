//! Navigation chrome of the piano roll: a vertical scrollbar along the right edge of the note
//! grid, with a minus and a plus button under it that zoom the key rows (the key zoom).
//!
//! The bar overlays the last pixels of the grid, as the arrangement's does; a press on it never
//! reaches a note. It is not drawn in the track mode (which has no grid).

use super::{Drag, Hit, KEY_ZOOM_STEP, PianoRollView};
use crate::canvas::{Canvas, CanvasExt, pt};
use crate::seq_paint as sp;
use crate::theme::mix;
use vello::kurbo::{Line, Point, Rect};

/// Width of the scrollbar and of its zoom buttons.
pub const VSCROLL_WIDTH: f64 = 12.0;
/// Side of a zoom button.
const ZOOM_BUTTON: f64 = 12.0;

impl PianoRollView {
    /// The scrollbar's track: the right edge of the grid, above the zoom buttons.
    pub fn vscroll_rect(&self) -> Rect {
        let g = self.grid_rect();
        let bottom = (g.y1 - 2.0 * ZOOM_BUTTON).max(g.y0);
        Rect::new((g.x1 - VSCROLL_WIDTH).max(g.x0), g.y0, g.x1, bottom)
    }

    /// The scrollbar's thumb.
    pub fn vscroll_thumb(&self) -> Rect {
        let tr = self.vscroll_rect();
        let content = (self.rows.len() as f64 * self.key_h).max(1.0);
        let view = self.grid_rect().height();
        let len = (tr.height() * (view / content).min(1.0))
            .max(24.0)
            .min(tr.height());
        let span = (content - view).max(0.0);
        let f = if span > 0.0 {
            (self.scroll_y / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let y = tr.y0 + (tr.height() - len) * f;
        Rect::new(tr.x0 + 2.0, y, tr.x1 - 2.0, y + len)
    }

    /// A zoom button under the scrollbar: `true` the plus (taller keys), `false` the minus.
    pub fn vzoom_button_rect(&self, plus: bool) -> Rect {
        let tr = self.vscroll_rect();
        let y0 = tr.y1 + if plus { 0.0 } else { ZOOM_BUTTON };
        Rect::new(tr.x0, y0, tr.x1, y0 + ZOOM_BUTTON)
    }

    /// What is under `pos` among the navigation controls (the grid's right edge).
    pub(super) fn nav_hit(&self, pos: Point) -> Option<Hit> {
        if self.track.is_some() || self.grid_rect().height() < 3.0 * ZOOM_BUTTON {
            return None;
        }
        let tr = self.vscroll_rect();
        let zone = Rect::new(tr.x0, tr.y0, tr.x1, self.vzoom_button_rect(false).y1);
        if !zone.contains(pos) {
            return None;
        }
        for plus in [true, false] {
            if self.vzoom_button_rect(plus).contains(pos) {
                return Some(Hit::VZoom(plus));
            }
        }
        Some(Hit::VScroll)
    }

    /// A press on the scrollbar or a zoom button (the primary button only acts).
    pub(super) fn nav_down(&mut self, pos: Point, hit: Hit) {
        match hit {
            Hit::VZoom(plus) => {
                let g = self.grid_rect();
                let step = if plus {
                    KEY_ZOOM_STEP
                } else {
                    1.0 / KEY_ZOOM_STEP
                };
                self.zoom_keys_to(self.key_h * step, (g.y0 + g.y1) / 2.0);
            }
            Hit::VScroll => {
                let thumb = self.vscroll_thumb();
                let grab = if thumb.contains(pos) {
                    pos.y - thumb.y0
                } else {
                    thumb.height() / 2.0
                };
                self.drag = Drag::VScroll { grab };
                self.vscroll_to(pos.y - grab);
            }
            _ => {}
        }
    }

    /// Scrolls the keys so the thumb's top edge is at `y`.
    pub(super) fn vscroll_to(&mut self, y: f64) {
        let tr = self.vscroll_rect();
        let span = (tr.height() - self.vscroll_thumb().height()).max(1.0);
        let f = ((y - tr.y0) / span).clamp(0.0, 1.0);
        let content = self.rows.len() as f64 * self.key_h;
        self.scroll_y = f * (content - self.grid_rect().height()).max(0.0);
        self.clamp_scroll();
        self.repaint = true;
    }

    /// The scrollbar and its zoom buttons.
    pub(super) fn paint_nav(&self, c: &mut dyn Canvas) {
        if self.track.is_some() || self.grid_rect().height() < 3.0 * ZOOM_BUTTON {
            return;
        }
        let st = &self.st;
        let tr = self.vscroll_rect();
        sp::rect(c, tr, mix(st.ruler, st.background, 0.5));
        let content = self.rows.len() as f64 * self.key_h;
        if content > self.grid_rect().height() + 0.5 {
            let active =
                matches!(self.drag, Drag::VScroll { .. }) || matches!(self.hover, Hit::VScroll);
            sp::rect(
                c,
                self.vscroll_thumb(),
                mix(st.separator, st.base.focus, if active { 0.9 } else { 0.55 }),
            );
        }
        for plus in [true, false] {
            let b = self.vzoom_button_rect(plus);
            let lit = self.hover == Hit::VZoom(plus);
            sp::rect(
                c,
                b,
                mix(st.ruler, st.base.focus, if lit { 0.35 } else { 0.0 }),
            );
            let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
            let col = st.base.text;
            c.stroke_with(Line::new(pt(cx - 3.0, cy), pt(cx + 3.0, cy)), 1.2, col);
            if plus {
                c.stroke_with(Line::new(pt(cx, cy - 3.0), pt(cx, cy + 3.0)), 1.2, col);
            }
        }
        sp::line(
            c,
            tr.x0 - 0.5,
            tr.y0,
            tr.x0 - 0.5,
            self.grid_rect().y1,
            st.separator,
        );
    }
}
