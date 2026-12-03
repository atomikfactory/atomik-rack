//! The overview strip of the piano roll: the open clip in miniature under the toolbar, with a
//! frame around the part the grid shows (see [`crate::clip_strip`]).
//!
//! It shows a bar for every note of the clip across the clip's span (a looped clip's loop), the
//! playhead where it is in the clip, and the frame. Dragging the frame scrolls the grid, dragging
//! its edges zooms the time axis (the opposite edge stays) and a press outside it centres the
//! view there. It is hidden in the track mode, which has no grid and no clip of its own.
//!
//! The strip is view state: nothing here touches the document.

use super::{Drag, Hit, PianoRollView};
use crate::canvas::{Canvas, CanvasExt, pt};
use crate::clip_strip::ClipStrip;
use crate::seq_paint as sp;
use vello::kurbo::{Line, Point, Rect};

impl PianoRollView {
    /// Whether the overview strip is shown under the toolbar.
    pub fn overview_visible(&self) -> bool {
        self.strip.on
    }

    /// Shows or hides the overview strip.
    pub fn set_overview(&mut self, on: bool) {
        if on != self.strip.on {
            self.strip.on = on;
            self.clamp_scroll();
            self.repaint = true;
        }
    }

    /// The strip's rectangle (empty while it is hidden, in the track mode, or with no clip).
    pub fn overview_rect(&self) -> Rect {
        if !self.strip_shown() {
            return Rect::ZERO;
        }
        let b = self.bounds;
        let y0 = b.y0 + super::HEADER_HEIGHT;
        Rect::new(
            self.axis.x0,
            y0,
            b.x1.max(self.axis.x0),
            y0 + self.strip.height(),
        )
    }

    /// The frame in the strip that marks what the grid shows.
    pub fn overview_view_rect(&self) -> Rect {
        let (scroll, visible) = self.strip_view();
        ClipStrip::frame(self.overview_rect(), self.strip_length(), scroll, visible)
    }

    /// The height the strip takes in the layout.
    pub(super) fn strip_h(&self) -> f64 {
        if self.strip_shown() {
            self.strip.height()
        } else {
            0.0
        }
    }

    fn strip_shown(&self) -> bool {
        self.strip.on && self.track.is_none() && self.clip.is_some()
    }

    /// The span the strip maps, in ticks: the clip's played content.
    fn strip_length(&self) -> f64 {
        let (a, b) = self.region();
        (b - a).max(1) as f64
    }

    /// `(scroll, visible ticks)` of the grid, the scroll counted from the start of the span.
    fn strip_view(&self) -> (f64, f64) {
        let (a, _) = self.region();
        let g = self.grid_rect();
        let visible = (g.width() / self.axis.px_per_tick).max(1.0);
        (self.axis.scroll - a as f64, visible)
    }

    /// What is under `pos` among the strip's controls.
    pub(super) fn strip_hit(&self, pos: Point) -> Option<Hit> {
        (self.strip_shown() && self.overview_rect().contains(pos)).then_some(Hit::Strip)
    }

    /// A press on the strip.
    pub(super) fn strip_down(&mut self, pos: Point) {
        let (scroll, visible) = self.strip_view();
        let view_px = self.grid_rect().width().max(1.0);
        let v = self.strip.press(
            self.overview_rect(),
            self.strip_length(),
            pos.x,
            scroll,
            visible,
            view_px,
        );
        self.drag = Drag::Strip;
        self.apply_strip_view(v);
    }

    /// The pointer moved with the press held.
    pub(super) fn strip_move(&mut self, pos: Point) {
        let (_, visible) = self.strip_view();
        let view_px = self.grid_rect().width().max(1.0);
        if let Some(v) = self.strip.drag(
            self.overview_rect(),
            self.strip_length(),
            pos.x,
            visible,
            view_px,
        ) {
            self.apply_strip_view(v);
        }
    }

    fn apply_strip_view(&mut self, v: crate::overview::OverviewView) {
        let (a, _) = self.region();
        if let Some(ppt) = v.px_per_tick {
            self.axis.px_per_tick = ppt;
            self.vp.set_zoomed_to_selection(false);
        }
        self.axis.scroll = a as f64 + v.scroll;
        self.vp.manual_scroll();
        self.repaint = true;
    }

    /// Whether the held strip drag moves the frame (the closed hand) or an edge of it.
    pub(super) fn strip_moves(&self) -> bool {
        self.strip.moving()
    }

    /// The strip: the notes, the playhead and the frame.
    pub(super) fn paint_strip(&self, c: &mut dyn Canvas) {
        if !self.strip_shown() {
            return;
        }
        let st = &self.st;
        let r = self.overview_rect();
        let header = Rect::new(self.bounds.x0, r.y0, r.x0, r.y1);
        sp::rect(c, header, st.header);
        sp::label(
            c,
            "OVERVIEW",
            header.x0 + 12.0,
            header.y0 + 9.0,
            8.0,
            st.base.text_muted,
            crate::canvas::Align::Start,
        );
        c.push_clip(&r.into());
        ClipStrip::paint_base(c, st, r);
        let length = self.strip_length();
        let map = ClipStrip::map(r, length);
        let (a, _) = self.region();
        let notes = self.notes();
        let (lo, hi) = notes
            .iter()
            .fold((127u8, 0u8), |(lo, hi), n| (lo.min(n.key), hi.max(n.key)));
        let area = Rect::new(r.x0, r.y0 + 3.0, r.x1, r.y1 - 3.0);
        let span = f64::from(hi.saturating_sub(lo)).max(1.0);
        let row_h = (area.height() / (span + 1.0)).clamp(1.0, 3.0);
        let col = self.accent;
        for n in notes {
            let x0 = map.tick_to_x((n.tick - a) as f64);
            let x1 = map.tick_to_x((n.tick + n.length - a) as f64);
            if x1 < r.x0 || x0 > r.x1 {
                continue;
            }
            let f = f64::from(n.key - lo) / span;
            let y = area.y1 - row_h - f * (area.height() - row_h).max(0.0);
            sp::rect(
                c,
                Rect::new(x0, y, x1.max(x0 + 1.0), y + row_h),
                col.with_alpha(0.85),
            );
        }
        if let Some(t) = self.playhead_content() {
            let x = map.tick_to_x((t - a) as f64);
            if x >= r.x0 && x <= r.x1 {
                c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.0, st.playhead);
            }
        }
        let active = matches!(self.drag, Drag::Strip) || self.hover == Hit::Strip;
        ClipStrip::paint_frame(c, st, r, self.overview_view_rect(), active);
        c.pop_clip();
    }
}
