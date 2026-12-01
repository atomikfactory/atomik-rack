//! Pure geometry of an overview strip: a whole span of time in miniature with a rectangle that
//! marks the part a view shows.
//!
//! The strip maps `0..total` ticks onto `x0..x1`. The rectangle is dragged to scroll, its two
//! edges are dragged to zoom (the opposite edge stays where it is) and a press outside it jumps
//! the view there. The arrangement and the note editor share this, each with its own view and
//! paint.
//!
//! Everything here is deterministic `f64` arithmetic with no time source.

use crate::timeline::{MAX_PX_PER_TICK, MIN_PX_PER_TICK};

/// Width in pixels of the zone at each edge of the rectangle that resizes it.
pub const EDGE_GRAB: f64 = 5.0;
/// The narrowest the rectangle is drawn and dragged to, in pixels.
pub const MIN_RECT_PX: f64 = 6.0;

/// What a press on the strip took hold of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OverviewGrab {
    /// The body of the rectangle: scrolls; `offset` is how many ticks the press was right of the
    /// rectangle's left edge.
    Move {
        /// Ticks between the rectangle's start and the press.
        offset: f64,
    },
    /// The left edge: zooms with the right edge fixed at `right` (a tick).
    Left {
        /// The tick that stays at the right edge of the view.
        right: f64,
    },
    /// The right edge: zooms with the left edge fixed at `left` (a tick).
    Right {
        /// The tick that stays at the left edge of the view.
        left: f64,
    },
}

/// A view's change after a drag step: where it scrolls to and, for an edge drag, its zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverviewView {
    /// The tick at the view's left edge.
    pub scroll: f64,
    /// The new zoom (pixels per tick), `None` when the drag only scrolls.
    pub px_per_tick: Option<f64>,
}

/// The mapping between ticks and the strip's pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverviewMap {
    /// Left edge of the strip (tick 0).
    pub x0: f64,
    /// Right edge of the strip (tick `total`).
    pub x1: f64,
    /// The span the strip shows, in ticks (positive).
    pub total: f64,
}

impl OverviewMap {
    /// A map of `0..total` ticks over `x0..x1` (a `total` below 1 counts as 1, an `x1` left of
    /// `x0` as `x0`).
    pub fn new(x0: f64, x1: f64, total: f64) -> Self {
        Self {
            x0,
            x1: x1.max(x0),
            total: if total.is_finite() {
                total.max(1.0)
            } else {
                1.0
            },
        }
    }

    /// Pixels per tick of the strip.
    pub fn scale(&self) -> f64 {
        (self.x1 - self.x0) / self.total
    }

    /// Logical x of a tick (a tick outside the span lands outside the strip).
    pub fn tick_to_x(&self, tick: f64) -> f64 {
        self.x0 + tick * self.scale()
    }

    /// The tick at a logical x.
    pub fn x_to_tick(&self, x: f64) -> f64 {
        let s = self.scale();
        if s <= 0.0 { 0.0 } else { (x - self.x0) / s }
    }

    /// The rectangle of a view that starts at tick `scroll` and shows `visible` ticks, as
    /// `(x0, x1)` clipped to the strip and at least [`MIN_RECT_PX`] wide.
    pub fn view_span(&self, scroll: f64, visible: f64) -> (f64, f64) {
        let w = (self.x1 - self.x0).max(0.0);
        let width = (visible * self.scale()).clamp(MIN_RECT_PX.min(w), w);
        let a = self
            .tick_to_x(scroll)
            .clamp(self.x0, (self.x1 - width).max(self.x0));
        (a, a + width)
    }

    /// What a press at `x` takes hold of for the view `scroll`/`visible`: an edge, the body, or
    /// `None` outside the rectangle (a click there jumps).
    pub fn grab_at(&self, x: f64, scroll: f64, visible: f64) -> Option<OverviewGrab> {
        let (a, b) = self.view_span(scroll, visible);
        if x < a - 1.0 || x > b + 1.0 {
            return None;
        }
        let edge = EDGE_GRAB.min((b - a) / 3.0);
        if x <= a + edge {
            return Some(OverviewGrab::Left {
                right: scroll + visible,
            });
        }
        if x >= b - edge {
            return Some(OverviewGrab::Right { left: scroll });
        }
        Some(OverviewGrab::Move {
            offset: self.x_to_tick(x) - self.x_to_tick(a),
        })
    }

    /// The scroll that centres a view of `visible` ticks on the press at `x`, kept inside the
    /// span.
    pub fn jump(&self, x: f64, visible: f64) -> f64 {
        self.clamp_scroll(self.x_to_tick(x) - visible / 2.0, visible)
    }

    /// `scroll` kept so the view stays inside `0..total` (a view wider than the span sits at 0).
    pub fn clamp_scroll(&self, scroll: f64, visible: f64) -> f64 {
        scroll.min(self.total - visible).max(0.0)
    }

    /// The view after the pointer moved to `x` with `grab` held. `view_px` is the width of the
    /// view in pixels (what an edge drag keeps when it zooms), `visible` its width in ticks.
    pub fn drag(&self, grab: OverviewGrab, x: f64, visible: f64, view_px: f64) -> OverviewView {
        match grab {
            OverviewGrab::Move { offset } => OverviewView {
                scroll: self.clamp_scroll(self.x_to_tick(x) - offset, visible),
                px_per_tick: None,
            },
            OverviewGrab::Left { right } => {
                let left = self.x_to_tick(x).clamp(0.0, right);
                self.edge(left, right, view_px, true)
            }
            OverviewGrab::Right { left } => {
                let right = self.x_to_tick(x).clamp(left, self.total);
                self.edge(left, right, view_px, false)
            }
        }
    }

    /// The view that spans `left..right` ticks in `view_px` pixels, the zoom kept in range. The
    /// edge that did not move stays where it was: the right one when `fixed_right`.
    fn edge(&self, left: f64, right: f64, view_px: f64, fixed_right: bool) -> OverviewView {
        let min_ticks = MIN_RECT_PX / self.scale().max(f64::MIN_POSITIVE);
        let want = (right - left).max(min_ticks);
        let ppt = (view_px / want).clamp(MIN_PX_PER_TICK, MAX_PX_PER_TICK);
        let visible = view_px / ppt;
        let scroll = if fixed_right { right - visible } else { left };
        OverviewView {
            scroll: scroll.max(0.0),
            px_per_tick: Some(ppt),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn map() -> OverviewMap {
        // 1000 ticks over 100 px: 0.1 px per tick.
        OverviewMap::new(10.0, 110.0, 1000.0)
    }

    #[test]
    fn ticks_and_pixels_round_trip() {
        let m = map();
        assert!((m.tick_to_x(0.0) - 10.0).abs() < 1e-9);
        assert!((m.tick_to_x(1000.0) - 110.0).abs() < 1e-9);
        assert!((m.x_to_tick(60.0) - 500.0).abs() < 1e-9);
    }

    #[test]
    fn the_view_rectangle_marks_the_visible_ticks() {
        let m = map();
        let (a, b) = m.view_span(200.0, 300.0);
        assert!((a - 30.0).abs() < 1e-9 && (b - 60.0).abs() < 1e-9);
        // A view wider than the span fills the strip; a thin one keeps a grabbable width.
        assert_eq!(m.view_span(0.0, 5000.0), (10.0, 110.0));
        let (a, b) = m.view_span(500.0, 1.0);
        assert!((b - a - MIN_RECT_PX).abs() < 1e-9);
    }

    #[test]
    fn a_press_takes_an_edge_the_body_or_nothing() {
        let m = map();
        // The view is 200..500 ticks: pixels 30 to 60.
        assert!(matches!(
            m.grab_at(31.0, 200.0, 300.0),
            Some(OverviewGrab::Left { right }) if (right - 500.0).abs() < 1e-9
        ));
        assert!(matches!(
            m.grab_at(59.0, 200.0, 300.0),
            Some(OverviewGrab::Right { left }) if (left - 200.0).abs() < 1e-9
        ));
        assert!(matches!(
            m.grab_at(45.0, 200.0, 300.0),
            Some(OverviewGrab::Move { offset }) if (offset - 150.0).abs() < 1e-9
        ));
        assert_eq!(m.grab_at(80.0, 200.0, 300.0), None);
        assert_eq!(m.grab_at(12.0, 200.0, 300.0), None);
    }

    #[test]
    fn a_jump_centres_the_view_and_stays_in_the_span() {
        let m = map();
        assert!((m.jump(60.0, 200.0) - 400.0).abs() < 1e-9);
        assert_eq!(m.jump(10.0, 200.0), 0.0);
        assert!((m.jump(110.0, 200.0) - 800.0).abs() < 1e-9);
        assert_eq!(m.jump(60.0, 5000.0), 0.0);
    }

    #[test]
    fn dragging_the_body_scrolls_and_keeps_the_zoom() {
        let m = map();
        let v = m.drag(OverviewGrab::Move { offset: 150.0 }, 70.0, 300.0, 600.0);
        assert_eq!(v.px_per_tick, None);
        assert!((v.scroll - 450.0).abs() < 1e-9);
        let v = m.drag(OverviewGrab::Move { offset: 150.0 }, 500.0, 300.0, 600.0);
        assert!((v.scroll - 700.0).abs() < 1e-9, "stops at the end");
    }

    #[test]
    fn dragging_an_edge_zooms_with_the_other_edge_fixed() {
        let m = map();
        // 600 px show 300 ticks (2 px per tick). The right edge goes from 500 to 700 ticks:
        // 500 ticks in 600 px, the left edge stays at tick 200.
        let v = m.drag(OverviewGrab::Right { left: 200.0 }, 80.0, 300.0, 600.0);
        assert!((v.px_per_tick.unwrap() - 1.2).abs() < 1e-9);
        assert!((v.scroll - 200.0).abs() < 1e-9);
        // The left edge goes from 200 to 100: 400 ticks, the right edge stays at 500.
        let v = m.drag(OverviewGrab::Left { right: 500.0 }, 20.0, 300.0, 600.0);
        assert!((v.px_per_tick.unwrap() - 1.5).abs() < 1e-9);
        assert!((v.scroll - 100.0).abs() < 1e-9);
    }

    #[test]
    fn an_edge_cannot_cross_the_other_or_zoom_out_of_range() {
        let m = map();
        let v = m.drag(OverviewGrab::Right { left: 200.0 }, 12.0, 300.0, 600.0);
        let ppt = v.px_per_tick.unwrap();
        assert!((MIN_PX_PER_TICK..=MAX_PX_PER_TICK).contains(&ppt));
        assert!((v.scroll - 200.0).abs() < 1e-9);
    }

    proptest! {
        #[test]
        fn the_rectangle_stays_in_the_strip(
            total in 1.0f64..1e7,
            scroll in -1e6f64..2e7,
            visible in 0.0f64..1e8,
        ) {
            let m = OverviewMap::new(10.0, 410.0, total);
            let (a, b) = m.view_span(scroll, visible);
            prop_assert!(a >= m.x0 - 1e-6 && b <= m.x1 + 1e-6 && a <= b);
        }

        #[test]
        fn a_jump_and_a_drag_keep_the_view_inside_the_song(
            total in 1.0f64..1e7,
            visible in 1.0f64..1e7,
            x in -100.0f64..600.0,
            offset in 0.0f64..1e6,
        ) {
            let m = OverviewMap::new(10.0, 410.0, total);
            let j = m.jump(x, visible);
            prop_assert!(j >= 0.0 && (j + visible <= total + 1e-6 || j == 0.0));
            let v = m.drag(OverviewGrab::Move { offset }, x, visible, 800.0);
            prop_assert!(v.scroll >= 0.0 && (v.scroll + visible <= total + 1e-6 || v.scroll == 0.0));
        }

        #[test]
        fn an_edge_drag_keeps_the_zoom_in_range_and_the_fixed_edge(
            total in 100.0f64..1e7,
            left in 0.0f64..1.0,
            width in 0.01f64..1.0,
            x in -100.0f64..600.0,
            view_px in 50.0f64..4000.0,
        ) {
            let m = OverviewMap::new(10.0, 410.0, total);
            let (l, r) = (left * total * 0.9, left * total * 0.9 + width * total * 0.1);
            let right = m.drag(OverviewGrab::Right { left: l }, x, r - l, view_px);
            let ppt = right.px_per_tick.unwrap();
            prop_assert!((MIN_PX_PER_TICK..=MAX_PX_PER_TICK).contains(&ppt));
            prop_assert!((right.scroll - l).abs() < 1e-6, "the left edge stays");
            let lefty = m.drag(OverviewGrab::Left { right: r }, x, r - l, view_px);
            let ppt = lefty.px_per_tick.unwrap();
            prop_assert!((MIN_PX_PER_TICK..=MAX_PX_PER_TICK).contains(&ppt));
            prop_assert!(lefty.scroll >= 0.0);
            // Unless the scroll was held at the start, the right edge stays.
            if lefty.scroll > 0.0 {
                prop_assert!((lefty.scroll + view_px / ppt - r).abs() < 1e-6);
            }
        }
    }
}
