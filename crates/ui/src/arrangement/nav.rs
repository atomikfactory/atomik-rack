//! Navigation chrome of the [`ArrangementView`]: the song overview strip and the vertical
//! scrollbar with its zoom buttons.
//!
//! * **Overview strip.** A strip under the ruler (hidden until the host shows it with
//!   [`ArrangementView::set_song_overview`]) that draws the whole song in miniature: a block per
//!   clip on a row per lane, the loop and its locators, the song End, the markers and the
//!   playhead. A rectangle marks what the timeline shows. Dragging the rectangle scrolls, dragging
//!   its edges zooms (the other edge stays), and a press outside it centres the view there and
//!   goes on scrolling while the button is held. The maths is [`crate::overview`]'s.
//! * **Vertical scrollbar.** A thin bar along the right edge of the lanes, with a minus and a plus
//!   button under it that zoom the rows (the vertical zoom, [`ArrangementView::track_zoom`]).
//!
//! Both are view state: nothing here touches the document.

use super::{ArrangementView, Drag, Hit};
use crate::canvas::{Align, Canvas, CanvasExt, pt};
use crate::event::PointerButton;
use crate::overview::{OverviewGrab, OverviewMap};
use crate::seq_paint as sp;
use crate::theme::mix;
use atomik_model::RackDoc;
use vello::kurbo::{Line, Point, Rect};
use vello::peniko::Color;

/// Height of the overview strip when it is shown.
pub const OVERVIEW_HEIGHT: f64 = 36.0;
/// Width of the vertical scrollbar and of its zoom buttons.
pub const VSCROLL_WIDTH: f64 = 12.0;
/// Side of a zoom button.
const ZOOM_BUTTON: f64 = 12.0;
/// Room left inside the strip at each end.
const STRIP_PAD: f64 = 3.0;
/// The tallest a lane row of the overview is drawn.
const MAX_ROW_PX: f64 = 4.0;

fn rgb_of([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}

/// The navigation state of the view.
#[derive(Debug, Default)]
pub(super) struct NavUi {
    /// The overview strip is shown.
    pub overview: bool,
}

/// What a vertical scrollbar press took hold of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct VGrab {
    /// The y offset of the press inside the thumb.
    pub grab: f64,
}

impl ArrangementView {
    // ------------------------------------------------------------------ host API

    /// Whether the song overview strip is shown under the ruler.
    pub fn song_overview_visible(&self) -> bool {
        self.nav.overview
    }

    /// Shows or hides the song overview strip.
    pub fn set_song_overview(&mut self, on: bool) {
        if on != self.nav.overview {
            self.nav.overview = on;
            self.clamp_scroll();
            self.repaint = true;
        }
    }

    /// The strip's rectangle (empty when it is hidden).
    pub fn overview_rect(&self) -> Rect {
        Rect::new(
            self.axis.x0,
            self.ruler_bottom(),
            self.bounds.x1.max(self.axis.x0),
            self.overview_bottom(),
        )
    }

    /// The rectangle in the strip that marks what the timeline shows.
    pub fn overview_view_rect(&self) -> Rect {
        let r = self.overview_rect();
        let (a, b) = self
            .overview_map(self.hscroll_total())
            .view_span(self.axis.scroll, self.view_ticks());
        Rect::new(a, r.y0, b, r.y1)
    }

    /// The vertical scrollbar's track (right edge of the lanes, above the zoom buttons).
    pub fn vscroll_rect(&self) -> Rect {
        let tl = self.timeline_rect();
        let bottom = (self.hscroll_rect().y0 - 2.0 * ZOOM_BUTTON).max(tl.y0);
        Rect::new((tl.x1 - VSCROLL_WIDTH).max(tl.x0), tl.y0, tl.x1, bottom)
    }

    /// The vertical scrollbar's thumb.
    pub fn vscroll_thumb(&self) -> Rect {
        let tr = self.vscroll_rect();
        let (content, view) = (self.content_height.max(1.0), self.lanes_view());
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

    /// A zoom button under the scrollbar: `true` the plus (taller rows), `false` the minus.
    pub fn vzoom_button_rect(&self, plus: bool) -> Rect {
        let tr = self.vscroll_rect();
        let y0 = tr.y1 + if plus { 0.0 } else { ZOOM_BUTTON };
        Rect::new(tr.x0, y0, tr.x1, y0 + ZOOM_BUTTON)
    }

    // ------------------------------------------------------------------ geometry

    /// The bottom of the overview strip (the ruler's bottom when it is hidden).
    pub(super) fn overview_bottom(&self) -> f64 {
        self.ruler_bottom()
            + if self.nav.overview {
                OVERVIEW_HEIGHT
            } else {
                0.0
            }
    }

    /// How many ticks of the song the timeline shows.
    fn view_ticks(&self) -> f64 {
        self.axis
            .visible_ticks(self.bounds.x1.max(self.axis.x0))
            .max(1.0)
    }

    /// The height of the lanes' viewport.
    fn lanes_view(&self) -> f64 {
        (self.bounds.y1 - self.lanes_top()).max(0.0)
    }

    /// The strip's map of ticks to pixels over a span of `total` ticks.
    fn overview_map(&self, total: f64) -> OverviewMap {
        let r = self.overview_rect();
        OverviewMap::new(r.x0 + STRIP_PAD, r.x1 - STRIP_PAD, total)
    }

    /// Where the scrollbar and its buttons are: a press there never reaches a lane.
    pub(super) fn vscroll_zone(&self) -> Rect {
        let tr = self.vscroll_rect();
        let z = self.vzoom_button_rect(false);
        Rect::new(tr.x0, tr.y0, tr.x1, z.y1)
    }

    /// What is under `pos` among the navigation controls.
    pub(super) fn nav_hit(&self, pos: Point) -> Option<Hit> {
        if self.nav.overview && self.overview_rect().contains(pos) {
            return Some(Hit::Overview);
        }
        if !self.vscroll_zone().contains(pos) || self.lanes_view() <= 0.0 {
            return None;
        }
        for plus in [true, false] {
            if self.vzoom_button_rect(plus).contains(pos) {
                return Some(Hit::VZoom(plus));
            }
        }
        Some(Hit::VScroll)
    }

    // ------------------------------------------------------------------ pointer

    /// A press on the navigation controls. Returns whether it was one (the press is consumed
    /// whatever the button; only the primary button acts).
    pub(super) fn nav_down(&mut self, pos: Point, button: PointerButton, hit: &Hit) -> bool {
        match hit {
            Hit::Overview => {
                if button == PointerButton::Primary {
                    self.overview_down(pos);
                }
                true
            }
            Hit::VZoom(plus) => {
                if button == PointerButton::Primary {
                    self.vzoom_step(*plus);
                }
                true
            }
            Hit::VScroll => {
                if button == PointerButton::Primary {
                    let thumb = self.vscroll_thumb();
                    let grab = if thumb.contains(pos) {
                        pos.y - thumb.y0
                    } else {
                        thumb.height() / 2.0
                    };
                    self.drag = Drag::VScroll(VGrab { grab });
                    self.vscroll_to(pos.y - grab);
                }
                true
            }
            _ => false,
        }
    }

    /// One step of the vertical zoom button, about the middle of the lanes.
    fn vzoom_step(&mut self, plus: bool) {
        let step = super::heights::TRACK_ZOOM_STEP;
        let mid = self.lanes_top() + self.lanes_view() / 2.0;
        self.zoom_tracks_at(if plus { step } else { 1.0 / step }, mid);
    }

    /// Scrolls the lanes so the thumb's top edge is at `y`.
    fn vscroll_to(&mut self, y: f64) {
        let tr = self.vscroll_rect();
        let span = (tr.height() - self.vscroll_thumb().height()).max(1.0);
        let f = ((y - tr.y0) / span).clamp(0.0, 1.0);
        self.scroll_y = f * (self.content_height - self.lanes_view()).max(0.0);
        self.clamp_scroll();
    }

    /// The pointer moved with a navigation drag held. Returns whether one was running.
    pub(super) fn nav_move(&mut self, pos: Point) -> bool {
        match self.drag {
            Drag::VScroll(v) => {
                self.vscroll_to(pos.y - v.grab);
                true
            }
            Drag::Overview { grab, total } => {
                self.overview_drag(grab, total, pos);
                true
            }
            _ => false,
        }
    }

    fn overview_down(&mut self, pos: Point) {
        let total = self.hscroll_total();
        let map = self.overview_map(total);
        let visible = self.view_ticks();
        let grab = match map.grab_at(pos.x, self.axis.scroll, visible) {
            Some(g) => g,
            None => {
                // A press outside the rectangle centres the view there; the drag that goes on
                // holds the rectangle by its middle.
                self.axis.scroll = map.jump(pos.x, visible);
                OverviewGrab::Move {
                    offset: visible / 2.0,
                }
            }
        };
        self.vp.manual_scroll();
        self.drag = Drag::Overview { grab, total };
        self.overview_drag(grab, total, pos);
    }

    fn overview_drag(&mut self, grab: OverviewGrab, total: f64, pos: Point) {
        let map = self.overview_map(total);
        let view_px = (self.bounds.x1.max(self.axis.x0) - self.axis.x0).max(1.0);
        let v = map.drag(grab, pos.x, self.view_ticks(), view_px);
        if let Some(ppt) = v.px_per_tick {
            self.axis.px_per_tick = ppt;
            self.vp.set_zoomed_to_selection(false);
        }
        self.axis.scroll = v.scroll;
        self.vp.manual_scroll();
        self.repaint = true;
    }

    // ------------------------------------------------------------------ painting

    /// The overview strip and its header cell.
    pub(super) fn paint_overview(&self, c: &mut dyn Canvas, doc: &RackDoc) {
        if !self.nav.overview {
            return;
        }
        let st = &self.st;
        let t = &st.base;
        let r = self.overview_rect();
        let header = Rect::new(self.bounds.x0, r.y0, r.x0, r.y1);
        sp::rect(c, header, st.header_lane);
        sp::label(
            c,
            "OVERVIEW",
            header.x0 + 12.0,
            header.y0 + 11.0,
            8.0,
            t.text_muted,
            Align::Start,
        );
        c.push_clip(&r.into());
        sp::rect(c, r, mix(st.ruler, st.background, 0.45));
        let total = match self.drag {
            Drag::Overview { total, .. } => total,
            _ => self.hscroll_total(),
        };
        let map = self.overview_map(total);
        let (a, z) = self.shown_loop();
        let (on, tint) = (
            self.song.loop_enabled,
            if self.song.loop_enabled {
                st.loop_on
            } else {
                st.loop_off
            },
        );
        sp::rect(
            c,
            Rect::new(
                map.tick_to_x(a as f64).max(r.x0),
                r.y0,
                map.tick_to_x(z as f64).min(r.x1),
                r.y1,
            ),
            tint.with_alpha(if on { 0.22 } else { 0.1 }),
        );
        self.paint_overview_clips(c, doc, r, &map);
        let end = map.tick_to_x(self.shown_end() as f64);
        if end < r.x1 {
            sp::rect(c, Rect::new(end.max(r.x0), r.y0, r.x1, r.y1), st.end_shade);
            sp::line(c, end, r.y0, end, r.y1, st.end_mark.with_alpha(0.7));
        }
        for tick in [a, z] {
            let x = map.tick_to_x(tick as f64);
            sp::line(c, x, r.y0, x, r.y1, tint);
        }
        for m in &self.song.markers {
            let x = map.tick_to_x(m.tick as f64);
            let col = m.color.map_or(t.text_muted, rgb_of);
            c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y0 + 4.0)), 1.0, col);
        }
        let x = map.tick_to_x(self.playhead as f64);
        let col = if self.recording {
            st.record
        } else {
            st.playhead
        };
        sp::line(c, x, r.y0, x, r.y1, col);
        let (xa, xb) = map.view_span(self.axis.scroll, self.view_ticks());
        let view = Rect::new(xa, r.y0 + 0.5, xb, r.y1 - 0.5);
        let active = matches!(self.drag, Drag::Overview { .. })
            || self.hover.as_ref() == Some(&Hit::Overview);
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
        sp::line(c, r.x0, r.y1 - 0.5, r.x1, r.y1 - 0.5, st.separator);
        c.pop_clip();
    }

    /// The clip blocks: one row per lane that has clips, the rows sharing the strip's height.
    fn paint_overview_clips(&self, c: &mut dyn Canvas, doc: &RackDoc, r: Rect, map: &OverviewMap) {
        let lanes: Vec<(usize, usize)> = self
            .song
            .tracks
            .iter()
            .enumerate()
            .flat_map(|(ti, t)| {
                t.lanes
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| !l.clips.is_empty())
                    .map(move |(li, _)| (ti, li))
            })
            .collect();
        if lanes.is_empty() {
            return;
        }
        let area = Rect::new(r.x0, r.y0 + 3.0, r.x1, r.y1 - 3.0);
        let row_h = (area.height() / lanes.len() as f64).min(MAX_ROW_PX);
        for (n, (ti, li)) in lanes.into_iter().enumerate() {
            let t = &self.song.tracks[ti];
            let lane = &t.lanes[li];
            let base = lane
                .color
                .map_or_else(|| self.track_accent(doc, ti), rgb_of);
            let dim = t.muted || lane.muted;
            let y0 = area.y0 + n as f64 * row_h;
            let y1 = (y0 + row_h - if row_h > 2.5 { 1.0 } else { 0.0 }).max(y0 + 0.5);
            for clip in &lane.clips {
                let x0 = map.tick_to_x(clip.start as f64);
                let x1 = map.tick_to_x((clip.start + clip.length) as f64);
                if x1 < r.x0 || x0 > r.x1 {
                    continue;
                }
                let col = clip.color.map_or(base, rgb_of);
                let alpha = if dim || clip.muted { 0.35 } else { 0.9 };
                sp::rect(
                    c,
                    Rect::new(x0, y0, x1.max(x0 + 1.0), y1),
                    col.with_alpha(alpha),
                );
            }
        }
    }

    /// The vertical scrollbar and its zoom buttons.
    pub(super) fn paint_vscroll(&self, c: &mut dyn Canvas) {
        if self.lanes_view() <= 0.0 {
            return;
        }
        let st = &self.st;
        let tr = self.vscroll_rect();
        sp::rect(c, tr, mix(st.ruler, st.background, 0.5));
        let scrollable = self.content_height > self.lanes_view() + 0.5;
        if scrollable {
            let active =
                matches!(self.drag, Drag::VScroll(_)) || self.hover.as_ref() == Some(&Hit::VScroll);
            sp::rect(
                c,
                self.vscroll_thumb(),
                mix(st.separator, st.base.focus, if active { 0.9 } else { 0.55 }),
            );
        }
        for plus in [true, false] {
            let b = self.vzoom_button_rect(plus);
            let lit = self.hover.as_ref() == Some(&Hit::VZoom(plus));
            sp::rect(
                c,
                b,
                mix(st.ruler, st.base.focus, if lit { 0.35 } else { 0.0 }),
            );
            let col: Color = st.base.text;
            let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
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
            self.hscroll_rect().y0,
            st.separator,
        );
    }
}
