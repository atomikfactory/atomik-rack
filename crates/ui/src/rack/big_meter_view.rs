//! The Big Meter overlay of the rack view: where it sits, the peaks it is fed, its clock and its
//! buttons. The state and the maths are in [`crate::big_meter`].

use super::RackView;
use crate::action::UiAction;
use crate::big_meter::{self, BigHit, BigMeter, HEIGHT, HoldMode, MeterMode, SCALE, WIDTH};
use crate::canvas::Canvas;
use crate::event::PointerButton;
use crate::interface::MAX_OUTPUTS;
use crate::tooltip::Help;
use vello::kurbo::{Point, Rect};

/// Space between the overlay and the edge of the rack area.
const MARGIN: f64 = 12.0;

impl RackView {
    /// Shows or hides the Big Meter (hidden by default).
    pub fn set_big_meter_visible(&mut self, visible: bool) {
        if self.big.visible != visible {
            self.big.visible = visible;
            self.repaint = true;
        }
    }

    /// Moves the Big Meter into a window of its own (`true`) or back over the rack.
    pub fn set_big_meter_detached(&mut self, detached: bool) {
        if self.big.detached != detached {
            self.big.detached = detached;
            self.repaint = true;
        }
    }

    /// Whether the Big Meter shows in its own window.
    pub fn big_meter_detached(&self) -> bool {
        self.big.detached
    }

    /// The size the meter is drawn at (the overlay, and the content of its window).
    pub fn big_meter_size() -> vello::kurbo::Size {
        vello::kurbo::Size::new(WIDTH * SCALE, HEIGHT * SCALE)
    }

    /// The Big Meter window has changes to paint: the meter moved, or a button changed it. Kept
    /// apart from [`Self::needs_repaint`] so a detached meter does not repaint the rack.
    pub fn big_meter_window_needs_repaint(&self) -> bool {
        self.big_window_dirty
    }

    /// The Big Meter window was painted.
    pub fn big_meter_window_painted(&mut self) {
        self.big_window_dirty = false;
    }

    /// Marks what changed on the meter: the window while detached, else the rack.
    fn big_meter_changed(&mut self) {
        if self.big.detached {
            self.big_window_dirty = true;
        } else {
            self.repaint = true;
        }
    }

    /// Paints the meter with its top left at `origin` (the Big Meter window).
    pub fn paint_big_meter_at(&self, c: &mut dyn Canvas, origin: Point) {
        let (i, o) = self.big_channels();
        let pairs = big_meter::pairs(i, o);
        let label = pairs.get(self.big_pair_index()).map(|p| p.label.as_str());
        big_meter::paint(c, &self.theme, &self.big, origin, label);
    }

    /// The tooltip of what is under `pos` (view coordinates) on the overlay over the rack.
    pub(super) fn big_meter_help_at(&self, pos: Point) -> Option<Help> {
        let origin = self.big_meter_rect()?.origin();
        self.big.help_at(origin, pos)
    }

    /// The tooltip of what is under `pos` on the meter drawn at `origin` (the Big Meter window).
    pub fn big_meter_help_at_origin(&self, origin: Point, pos: Point) -> Option<Help> {
        self.big.help_at(origin, pos)
    }

    /// Whether the Big Meter is switched on.
    pub fn big_meter_visible(&self) -> bool {
        self.big.visible
    }

    /// Sets the Big Meter's ballistics, hold marker and VU reference (restoring what was saved).
    pub fn set_big_meter_options(&mut self, mode: MeterMode, hold: HoldMode, vu_reference_db: f32) {
        self.big.set_options(mode, hold, vu_reference_db);
        self.repaint = true;
    }

    /// The Big Meter's state.
    pub fn big_meter(&self) -> &BigMeter {
        &self.big
    }

    /// The channel counts the pairs are made from: host inputs and outputs, as the panel caps them.
    fn big_channels(&self) -> (usize, usize) {
        (
            usize::from(self.input_channels).min(MAX_OUTPUTS),
            usize::from(self.output_channels).min(MAX_OUTPUTS),
        )
    }

    /// The overlay, view coordinates: at the top right of the rack area, left of the navigator.
    /// `None` while it is off or the area is too narrow for it.
    pub fn big_meter_rect(&self) -> Option<Rect> {
        if !self.big.visible || self.big.detached {
            return None;
        }
        let right = self.navigator_rect().map_or(self.size.width, |r| r.x0);
        let (w, h) = (WIDTH * SCALE, HEIGHT * SCALE);
        let x0 = right - MARGIN - w;
        (x0 >= self.browser_edge() + MARGIN).then(|| {
            Rect::new(
                x0,
                self.bar_height() + MARGIN,
                x0 + w,
                self.bar_height() + MARGIN + h,
            )
        })
    }

    /// The pair shown, kept inside the interface's pairs: the one the user picked, else the one
    /// kept from the last session when this interface has it, else the main output (the first
    /// output pair), so the meter moves with what plays.
    pub fn big_pair_index(&self) -> usize {
        let (i, o) = self.big_channels();
        let n = i.div_ceil(2) + o.div_ceil(2);
        let saved = self
            .big
            .saved_pair
            .as_deref()
            .and_then(|key| big_meter::pair_index(i, o, key));
        let pair = if self.big.chosen || o == 0 {
            self.big.pair
        } else {
            saved.unwrap_or(i.div_ceil(2))
        };
        pair.min(n.saturating_sub(1))
    }

    /// The pair to keep for the next session (see [`big_meter::pair_key`]): the one the user
    /// picked; before they pick one, the one that was kept (it stays even while this interface
    /// has no such pair, so the old interface finds it again).
    pub fn big_pair_key(&self) -> Option<String> {
        if self.big.chosen {
            let (i, o) = self.big_channels();
            big_meter::pair_key(i, o, self.big_pair_index())
        } else {
            self.big.saved_pair.clone()
        }
    }

    /// Restores the pair kept from the last session (`None`: the first output pair).
    pub fn set_big_meter_pair(&mut self, key: Option<String>) {
        if self.big.saved_pair != key {
            self.big.saved_pair = key;
            self.big.chosen = false;
            self.repaint = true;
            self.big_window_dirty = true;
        }
    }

    /// Hands the per-socket peaks of this frame to the meter (called by `set_io_peaks`).
    pub(super) fn big_meter_feed(&mut self, peaks: &[f32]) {
        if !self.big.visible {
            return;
        }
        let (i, o) = self.big_channels();
        if let Some(sockets) = big_meter::pair_sockets(i, o, self.big_pair_index()) {
            self.big.feed(peaks, sockets);
        }
    }

    /// Moves the meter's ballistics on to `now` (seconds on any monotonic clock). Returns whether
    /// it changed what the rack shows (a repaint is then already requested; a detached meter
    /// marks its window instead, see [`Self::big_meter_window_needs_repaint`]).
    pub(super) fn big_meter_tick(&mut self, now_seconds: f64) -> bool {
        if !self.big.visible {
            self.big.pause();
            return false;
        }
        let changed = self.big.advance(now_seconds);
        if changed {
            self.big_meter_changed();
        }
        // A detached meter repaints its own window only: the rack saw no change.
        changed && !self.big.detached
    }

    /// A press on the overlay. Returns whether it was on it (it takes every button). The
    /// detach button asks the app for the Big Meter window.
    pub(super) fn big_meter_press(
        &mut self,
        pos: Point,
        button: PointerButton,
        out: &mut Vec<UiAction>,
    ) -> bool {
        let Some(rect) = self.big_meter_rect() else {
            return false;
        };
        self.big_meter_press_at(rect.origin(), pos, button, out)
    }

    /// A press on the meter drawn at `origin` (the rack overlay, or the Big Meter window at its
    /// top left). Returns whether it was on it.
    pub fn big_meter_press_at(
        &mut self,
        origin: Point,
        pos: Point,
        button: PointerButton,
        out: &mut Vec<UiAction>,
    ) -> bool {
        let Some(hit) = self.big.hit(origin, pos) else {
            return false;
        };
        if button != PointerButton::Primary {
            return true;
        }
        let (i, o) = self.big_channels();
        let pairs = i.div_ceil(2) + o.div_ceil(2);
        let at = self.big_pair_index();
        match hit {
            BigHit::Prev if pairs > 0 => self.big.select((at + pairs - 1) % pairs),
            BigHit::Next if pairs > 0 => self.big.select((at + 1) % pairs),
            BigHit::Mode(m) => self.big.mode = m,
            BigHit::Hold(h) => self.big.hold = h,
            BigHit::ReferenceDown => self.big.nudge_reference(-1.0),
            BigHit::ReferenceUp => self.big.nudge_reference(1.0),
            BigHit::Clip(ch) => self.big.reset_clip(Some(ch)),
            BigHit::Bar(ch) => self.big.reset_hold(Some(ch)),
            BigHit::Detach => out.push(UiAction::RunCommand {
                id: "view.detach_big_meter".into(),
                arg: None,
            }),
            BigHit::Close => out.push(UiAction::RunCommand {
                id: "view.toggle_big_meter".into(),
                arg: None,
            }),
            BigHit::Prev | BigHit::Next | BigHit::Body => {}
        }
        self.big_meter_changed();
        true
    }

    /// Paints the overlay (after the rack, before the tooltips).
    pub(super) fn paint_big_meter(&self, c: &mut dyn Canvas) {
        let Some(rect) = self.big_meter_rect() else {
            return;
        };
        self.paint_big_meter_at(c, rect.origin());
    }
}
