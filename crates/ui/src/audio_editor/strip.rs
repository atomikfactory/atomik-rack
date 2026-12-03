//! The overview strip of the audio clip editor: the whole clip in miniature under the toolbar,
//! with a frame around the part the waveform shows (see [`crate::clip_strip`]).
//!
//! It draws the clip's waveform across its length (the audio where it plays, so a stretched span
//! is wider) with the warp markers over it, and the frame. Dragging the frame scrolls the
//! waveform, dragging its edges zooms (the opposite edge stays) and a press outside it centres the
//! view there. It is not shown in Comp mode, whose axis spans the whole take group.
//!
//! The strip is view state: nothing here touches the document.

use super::{AudioEditorView, AudioMode, Drag, Hit, paint};
use crate::canvas::{Align, Canvas};
use crate::clip_strip::ClipStrip;
use crate::overview::OverviewView;
use crate::seq_paint as sp;
use vello::kurbo::{Point, Rect};

impl AudioEditorView {
    /// Whether the overview strip is shown under the toolbar.
    pub fn overview_visible(&self) -> bool {
        self.strip.on
    }

    /// Shows or hides the overview strip.
    pub fn set_overview(&mut self, on: bool) {
        if on != self.strip.on {
            self.strip.on = on;
            self.clamp_view();
            self.repaint = true;
        }
    }

    /// The strip's rectangle (empty while it is hidden, in Comp mode, or with no clip open).
    pub fn overview_rect(&self) -> Rect {
        self.layout().strip
    }

    /// The frame in the strip that marks what the waveform shows.
    pub fn overview_view_rect(&self) -> Rect {
        ClipStrip::frame(
            self.layout().strip,
            self.length().max(1) as f64,
            self.scroll,
            self.visible_ticks(),
        )
    }

    /// The height the strip takes in the layout.
    pub(super) fn strip_h(&self) -> f64 {
        if self.strip.on && self.present && self.mode != AudioMode::Comp {
            self.strip.height()
        } else {
            0.0
        }
    }

    /// How many ticks the waveform shows.
    fn visible_ticks(&self) -> f64 {
        (self.length().max(1) as f64 / self.zoom).max(1.0)
    }

    /// A press on the strip.
    pub(super) fn strip_down(&mut self, pos: Point) {
        let l = self.layout();
        let v = self.strip.press(
            l.strip,
            self.length().max(1) as f64,
            pos.x,
            self.scroll,
            self.visible_ticks(),
            l.wave.width().max(1.0),
        );
        self.drag = Drag::Strip;
        self.apply_strip_view(v);
    }

    /// The pointer moved with the press held.
    pub(super) fn strip_move(&mut self, pos: Point) {
        let l = self.layout();
        if let Some(v) = self.strip.drag(
            l.strip,
            self.length().max(1) as f64,
            pos.x,
            self.visible_ticks(),
            l.wave.width().max(1.0),
        ) {
            self.apply_strip_view(v);
        }
    }

    fn apply_strip_view(&mut self, v: OverviewView) {
        if let Some(ppt) = v.px_per_tick {
            self.zoom = ppt / self.fit();
        }
        self.clamp_view();
        self.scroll = v.scroll;
        self.clamp_view();
        self.repaint = true;
    }

    /// The strip: the waveform, the warp markers and the frame.
    pub(super) fn paint_strip(&self, c: &mut dyn Canvas) {
        let r = self.layout().strip;
        if r.height() <= 0.0 {
            return;
        }
        let st = &self.st;
        let length = self.length().max(1) as f64;
        let map = ClipStrip::map(r, length);
        let header = Rect::new(self.bounds.x0, r.y0, r.x0, r.y1);
        sp::rect(c, header, st.header);
        if header.width() > 60.0 {
            sp::label(
                c,
                "OVERVIEW",
                header.x0 + 12.0,
                header.y0 + 9.0,
                8.0,
                st.base.text_muted,
                Align::Start,
            );
        }
        c.push_clip(&r.into());
        ClipStrip::paint_base(c, st, r);
        let asset = self
            .info
            .as_ref()
            .map(|i| i.content.asset.as_str())
            .unwrap_or_default();
        let available = self.meta.is_some() && !self.missing.contains(asset);
        if available && let Some(peaks) = self.played_peaks().or_else(|| self.peaks.get(asset)) {
            paint::segments_in(self, c, peaks, asset, r, &|t| map.tick_to_x(t), 3.0);
        }
        if available {
            for m in self.framed.iter().skip(1).rev().skip(1) {
                let x = map.tick_to_x(m.tick as f64);
                sp::line(
                    c,
                    x,
                    r.y0 + 2.0,
                    x,
                    r.y1 - 2.0,
                    st.base.text_muted.with_alpha(0.7),
                );
            }
        }
        let active = matches!(self.drag, Drag::Strip) || self.hover == Hit::Strip;
        ClipStrip::paint_frame(c, st, r, self.overview_view_rect(), active);
        c.pop_clip();
    }
}
