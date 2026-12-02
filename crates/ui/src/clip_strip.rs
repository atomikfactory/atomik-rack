//! The overview strip of the clip editors: the whole clip in miniature under the editor's
//! toolbar, with a frame around the part the editor shows.
//!
//! The note editor and the audio editor both run on the clip's own time (the notes' ticks, the
//! ticks from the clip start), so the strip maps the clip's span `0..length` onto its width. A
//! press on it moves what the editor shows: the frame is dragged to scroll, its edges are dragged
//! to zoom (the opposite edge stays) and a press outside it centres the view there. The maths is
//! [`crate::overview`]'s, the same as the arrangement's song overview.
//!
//! Each editor draws what the clip holds (the notes, the waveform) with [`ClipStrip::paint_base`],
//! its playhead and markers, and then the frame with [`ClipStrip::paint_frame`].

use crate::canvas::{Canvas, CanvasExt};
use crate::overview::{OverviewGrab, OverviewMap, OverviewView};
use crate::seq_paint::{self as sp, SeqTheme};
use crate::theme::mix;
use vello::kurbo::Rect;

/// Height of the strip when it is shown.
pub const STRIP_HEIGHT: f64 = 26.0;
/// Room left inside the strip at each end.
const PAD: f64 = 3.0;

/// The state of an editor's strip: whether it shows and what a drag holds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClipStrip {
    /// The strip is shown.
    pub on: bool,
    /// What the running drag took hold of.
    grab: Option<OverviewGrab>,
}

impl ClipStrip {
    /// The height the strip takes (0 while it is hidden).
    pub fn height(&self) -> f64 {
        if self.on { STRIP_HEIGHT } else { 0.0 }
    }

    /// The map of the clip's `0..length` ticks onto the strip.
    pub fn map(rect: Rect, length: f64) -> OverviewMap {
        OverviewMap::new(rect.x0 + PAD, rect.x1 - PAD, length)
    }

    /// The frame that marks the view starting `scroll` ticks into the clip and showing `visible`
    /// ticks (a rectangle of the strip's height).
    pub fn frame(rect: Rect, length: f64, scroll: f64, visible: f64) -> Rect {
        let (a, b) = Self::map(rect, length).view_span(scroll, visible);
        Rect::new(a, rect.y0, b, rect.y1)
    }

    /// Whether a drag is running.
    pub fn dragging(&self) -> bool {
        self.grab.is_some()
    }

    /// A press at `x`: takes the frame, or one of its edges, or (outside it) centres the view
    /// there. Returns the view the press asks for. `view_px` is the width of the editor's
    /// timeline in pixels.
    pub fn press(
        &mut self,
        rect: Rect,
        length: f64,
        x: f64,
        scroll: f64,
        visible: f64,
        view_px: f64,
    ) -> OverviewView {
        let map = Self::map(rect, length);
        let grab = map
            .grab_at(x, scroll, visible)
            .unwrap_or(OverviewGrab::Move {
                offset: visible / 2.0,
            });
        self.grab = Some(grab);
        map.drag(grab, x, visible, view_px)
    }

    /// The pointer moved to `x` with the press held: the view it asks for (`None` without a
    /// press).
    pub fn drag(
        &self,
        rect: Rect,
        length: f64,
        x: f64,
        visible: f64,
        view_px: f64,
    ) -> Option<OverviewView> {
        let grab = self.grab?;
        Some(Self::map(rect, length).drag(grab, x, visible, view_px))
    }

    /// The button went up.
    pub fn release(&mut self) {
        self.grab = None;
    }

    /// The cursor hint of the strip is the arrangement's: the closed hand while the frame moves,
    /// left-right arrows on an edge. Returns whether the held grab is the body.
    pub fn moving(&self) -> bool {
        matches!(self.grab, Some(OverviewGrab::Move { .. }))
    }

    /// The strip's background and its header-side line.
    pub fn paint_base(c: &mut dyn Canvas, st: &SeqTheme, rect: Rect) {
        sp::rect(c, rect, mix(st.ruler, st.background, 0.45));
    }

    /// The frame over the strip, lit while the pointer is on the strip or a drag runs, and the
    /// line that closes the strip.
    pub fn paint_frame(c: &mut dyn Canvas, st: &SeqTheme, rect: Rect, frame: Rect, active: bool) {
        let view = Rect::new(frame.x0, rect.y0 + 0.5, frame.x1, rect.y1 - 0.5);
        sp::rect(
            c,
            view,
            st.selection.with_alpha(if active { 0.26 } else { 0.16 }),
        );
        c.stroke_with(
            view,
            1.0,
            st.selection.with_alpha(if active { 1.0 } else { 0.7 }),
        );
        sp::line(
            c,
            rect.x0,
            rect.y1 - 0.5,
            rect.x1,
            rect.y1 - 0.5,
            st.separator,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::new(10.0, 50.0, 410.0, 50.0 + STRIP_HEIGHT)
    }

    #[test]
    fn a_hidden_strip_takes_no_height() {
        let mut s = ClipStrip::default();
        assert_eq!(s.height(), 0.0);
        s.on = true;
        assert_eq!(s.height(), STRIP_HEIGHT);
    }

    #[test]
    fn the_frame_marks_the_visible_part_of_the_clip() {
        let r = rect();
        // 1000 ticks over 394 px: a view of 250 ticks from tick 500 is a quarter wide.
        let f = ClipStrip::frame(r, 1000.0, 500.0, 250.0);
        assert!((f.width() - 98.5).abs() < 1e-6);
        assert!((f.x0 - (13.0 + 197.0)).abs() < 1e-6);
        assert_eq!((f.y0, f.y1), (r.y0, r.y1));
        let whole = ClipStrip::frame(r, 1000.0, 0.0, 5000.0);
        assert_eq!((whole.x0, whole.x1), (13.0, 407.0));
    }

    #[test]
    fn a_press_outside_the_frame_centres_the_view_and_a_drag_goes_on() {
        let r = rect();
        let mut s = ClipStrip::default();
        assert!(!s.dragging());
        let v = s.press(r, 1000.0, 13.0 + 394.0 * 0.8, 0.0, 200.0, 800.0);
        assert!(s.dragging() && s.moving());
        assert_eq!(v.px_per_tick, None);
        assert!((v.scroll - 700.0).abs() < 1e-6, "{}", v.scroll);
        let v = s.drag(r, 1000.0, 13.0 + 394.0 * 0.3, 200.0, 800.0).unwrap();
        assert!((v.scroll - 200.0).abs() < 1e-6);
        s.release();
        assert!(s.drag(r, 1000.0, 50.0, 200.0, 800.0).is_none());
    }

    #[test]
    fn dragging_an_edge_zooms_and_keeps_the_far_edge() {
        let r = rect();
        let mut s = ClipStrip::default();
        // The frame is ticks 200..400 (x from 91.8 to 170.6): grab its right edge.
        let edge = ClipStrip::frame(r, 1000.0, 200.0, 200.0).x1 - 1.0;
        let v = s.press(r, 1000.0, edge, 200.0, 200.0, 800.0);
        assert!(v.px_per_tick.is_some());
        assert!((v.scroll - 200.0).abs() < 1e-6, "the left edge stays");
        assert!(!s.moving());
    }
}
