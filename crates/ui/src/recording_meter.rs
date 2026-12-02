//! The Recording Meter window: large input meters for the tracks that are armed.
//!
//! The view paints what the app core hands it ([`RecMeterInput`], once per frame with a monotonic
//! time): for every armed audio track its name, a left and a right bar as wide as the window
//! allows (one bar for a mono input), the held peak in dB and a clip lamp. It reads no audio and
//! has no clock of its own.
//!
//! * **Ballistics.** The console's ([`crate::console_meter::Ballistic`]): instant attack, a
//!   release of [`PEAK_FALL_DB_PER_S`] and a hold tick, on the same dB scale as the meters of the
//!   track headers. The input is the one the recording takes: after the track's input gain.
//! * **Clip lamp.** Lights when a peak reaches 0 dBFS and stays lit until the row is clicked;
//!   the click also clears the hold tick. A click is reported ([`RecordingMeterView::take_clears`])
//!   so the app can clear the latch of the same track in the track header.
//! * **Repaints.** The view asks for a repaint only when what it draws changes (levels to a
//!   quarter of a dB, the readout, the lamps), so a quiet window costs no frame.

use crate::action::UiAction;
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::console_meter::{
    Ballistic, METER_FLOOR_DB, PEAK_FALL_DB_PER_S, amp_to_meter_db, meter_norm,
};
use crate::event::{PointerButton, UiEvent};
use crate::seq_paint::SeqTheme;
use crate::theme::Theme;
use crate::tooltip::Help;
use atomik_model::DeviceKey;
use vello::kurbo::{Affine, Point, Rect, RoundedRect};

/// The size the window opens with when no geometry was saved.
pub const DEFAULT_SIZE: (f64, f64) = (460.0, 220.0);

/// Height of the row of one armed track.
const ROW_H: f64 = 76.0;
/// Space around the rows.
const PAD: f64 = 12.0;
/// Width of the clip lamp.
const LAMP_W: f64 = 16.0;
/// The largest frame step the ballistics take at once (a stalled app does not make them jump).
const MAX_DT: f64 = 0.25;
/// Ticks of the scale, dBFS.
const TICKS: [f32; 7] = [-48.0, -36.0, -24.0, -12.0, -6.0, -3.0, 0.0];

/// One armed track's input for this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct RecMeterInput {
    /// The audio track's device.
    pub device: DeviceKey,
    /// The track's name.
    pub name: String,
    /// The peaks since the last frame, left and right (linear amplitude), after the input gain.
    pub peaks: [f32; 2],
    /// Two bars (the input is stereo); else one, from the left peak.
    pub stereo: bool,
}

/// What a row reads, for tests and the app.
#[derive(Debug, Clone, PartialEq)]
pub struct RecMeterRow {
    /// The track.
    pub device: DeviceKey,
    /// Two bars.
    pub stereo: bool,
    /// The bars, dBFS (the floor when silent).
    pub level_db: [f32; 2],
    /// The held peak, dBFS.
    pub hold_db: f32,
    /// The clip lamp is lit.
    pub latched: bool,
    /// The readout text of the held peak.
    pub readout: String,
}

#[derive(Debug, Clone)]
struct Row {
    device: DeviceKey,
    name: String,
    stereo: bool,
    bars: [Ballistic; 2],
    latched: bool,
}

impl Row {
    fn hold_db(&self) -> f32 {
        if self.stereo {
            self.bars[0].hold_db.max(self.bars[1].hold_db)
        } else {
            self.bars[0].hold_db
        }
    }

    fn info(&self) -> RecMeterRow {
        RecMeterRow {
            device: self.device.clone(),
            stereo: self.stereo,
            level_db: [self.bars[0].level_db, self.bars[1].level_db],
            hold_db: self.hold_db(),
            latched: self.latched,
            readout: readout(self.hold_db()),
        }
    }

    /// What is drawn, quantised: a change too small to see does not repaint.
    fn fold(&self, mut h: u64) -> u64 {
        let mut put = |v: i64| h = (h ^ v as u64).wrapping_mul(0x0000_0100_0000_01b3);
        put(i64::from(self.stereo));
        for b in &self.bars {
            put((b.level_db * 4.0).round() as i64);
            put((b.hold_db * 4.0).round() as i64);
        }
        put((self.hold_db() * 10.0).round() as i64);
        put(i64::from(self.latched));
        for byte in self.device.0.bytes() {
            put(i64::from(byte));
        }
        h
    }
}

/// The readout of a held peak.
fn readout(db: f32) -> String {
    if db <= METER_FLOOR_DB + 0.05 {
        return "-inf".to_owned();
    }
    let tenths = (f64::from(db) * 10.0).round() / 10.0;
    if tenths == 0.0 {
        "0.0".to_owned()
    } else if tenths > 0.0 {
        format!("+{tenths:.1}")
    } else {
        format!("{tenths:.1}")
    }
}

/// The Recording Meter view (see the module docs).
#[derive(Debug, Clone)]
pub struct RecordingMeterView {
    st: SeqTheme,
    bounds: Rect,
    scale: f64,
    rows: Vec<Row>,
    last_time: Option<f64>,
    hover: Option<usize>,
    cleared: Vec<DeviceKey>,
    folded: u64,
    repaint: bool,
}

impl RecordingMeterView {
    /// A view with no armed track.
    pub fn new(theme: Theme) -> Self {
        Self {
            st: SeqTheme::from_theme(&theme),
            bounds: Rect::new(0.0, 0.0, DEFAULT_SIZE.0, DEFAULT_SIZE.1),
            scale: 1.0,
            rows: Vec::new(),
            last_time: None,
            hover: None,
            cleared: Vec::new(),
            folded: 0,
            repaint: true,
        }
    }

    // ------------------------------------------------------------------ host API

    /// Switches to `theme`.
    pub fn set_theme(&mut self, theme: Theme) {
        self.st = SeqTheme::from_theme(&theme);
        self.repaint = true;
    }

    /// Where the view is, in window logical pixels.
    pub fn set_bounds(&mut self, bounds: Rect) {
        if bounds != self.bounds {
            self.bounds = bounds;
            self.repaint = true;
        }
    }

    /// Where the view is.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The display scale factor (the view paints in logical units).
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.max(0.1);
        self.repaint = true;
    }

    /// Whether the view has something to paint.
    pub fn needs_repaint(&self) -> bool {
        self.repaint
    }

    /// The armed tracks' inputs for this frame, at the monotonic time `now_seconds` (any clock;
    /// the first call only sets the origin). A track not listed loses its row, and its latch.
    pub fn feed(&mut self, inputs: &[RecMeterInput], now_seconds: f64) {
        let dt = self
            .last_time
            .map_or(0.0, |t| (now_seconds - t).clamp(0.0, MAX_DT)) as f32;
        self.last_time = Some(now_seconds);
        let mut rows = Vec::with_capacity(inputs.len());
        for input in inputs {
            let mut row = self
                .rows
                .iter()
                .find(|r| r.device == input.device)
                .cloned()
                .unwrap_or_else(|| Row {
                    device: input.device.clone(),
                    name: String::new(),
                    stereo: input.stereo,
                    bars: [Ballistic::new(); 2],
                    latched: false,
                });
            row.name.clone_from(&input.name);
            row.stereo = input.stereo;
            for (i, bar) in row.bars.iter_mut().enumerate() {
                let peak = if i == 0 || input.stereo {
                    input.peaks[i]
                } else {
                    0.0
                };
                bar.step(amp_to_meter_db(peak), dt, PEAK_FALL_DB_PER_S);
            }
            let peak = if input.stereo {
                input.peaks[0].max(input.peaks[1])
            } else {
                input.peaks[0]
            };
            row.latched |= peak >= 1.0;
            rows.push(row);
        }
        self.rows = rows;
        self.hover = self.hover.filter(|i| *i < self.rows.len());
        let folded = self
            .rows
            .iter()
            .fold(self.rows.len() as u64, |h, r| r.fold(h));
        if folded != self.folded {
            self.folded = folded;
            self.repaint = true;
        }
    }

    /// What every row reads now, top to bottom.
    pub fn rows(&self) -> Vec<RecMeterRow> {
        self.rows.iter().map(Row::info).collect()
    }

    /// The tracks whose rows were clicked since the last call (the latch and the hold were
    /// cleared); the app clears the latch of the same track in its header.
    pub fn take_clears(&mut self) -> Vec<DeviceKey> {
        std::mem::take(&mut self.cleared)
    }

    /// Clears the latch of `device`'s row (its meter in the track header was clicked); nothing
    /// is reported back.
    pub fn clear_latch(&mut self, device: &DeviceKey) {
        if let Some(row) = self.rows.iter_mut().find(|r| &r.device == device)
            && row.latched
        {
            row.latched = false;
            self.repaint = true;
        }
    }

    // ------------------------------------------------------------------ layout

    /// The rectangle of row `i`.
    pub fn row_rect(&self, i: usize) -> Rect {
        let b = self.bounds;
        let y = b.y0 + PAD + i as f64 * ROW_H;
        Rect::new(b.x0 + PAD, y, b.x1 - PAD, y + ROW_H - 6.0)
    }

    /// The bars of row `i`: left over right (one for a mono input), then the clip lamp.
    fn row_parts(&self, i: usize) -> (Vec<Rect>, Rect) {
        let r = self.row_rect(i);
        let stereo = self.rows.get(i).is_none_or(|row| row.stereo);
        let lamp = Rect::new(r.x1 - LAMP_W, r.y0 + 22.0, r.x1, r.y1 - 6.0);
        let x1 = lamp.x0 - 8.0;
        let bars = if stereo {
            vec![
                Rect::new(r.x0, r.y0 + 22.0, x1, r.y0 + 22.0 + 17.0),
                Rect::new(r.x0, r.y0 + 22.0 + 20.0, x1, r.y0 + 22.0 + 37.0),
            ]
        } else {
            vec![Rect::new(r.x0, r.y0 + 22.0, x1, r.y0 + 22.0 + 37.0)]
        };
        (bars, lamp)
    }

    /// Centre of the clip lamp of row `i`.
    pub fn lamp_center(&self, i: usize) -> Option<Point> {
        (i < self.rows.len()).then(|| self.row_parts(i).1.center())
    }

    /// Centre of the first bar of row `i`.
    pub fn bar_center(&self, i: usize) -> Option<Point> {
        (i < self.rows.len()).then(|| self.row_parts(i).0[0].center())
    }

    fn row_at(&self, pos: Point) -> Option<usize> {
        (0..self.rows.len()).find(|i| self.row_rect(*i).contains(pos))
    }

    /// The tooltip of what is under `pos`.
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        let i = self.row_at(pos)?;
        let (_, lamp) = self.row_parts(i);
        Some(if lamp.contains(pos) {
            Help::new(
                lamp,
                "Clip lamp: lit when the input reached 0 dBFS; click to clear it and the held peak",
            )
            .id("modal.recording_meter.lamp")
        } else {
            Help::new(
                self.row_rect(i),
                "The input of this armed track, after its input gain: click to clear the clip lamp and the held peak",
            )
            .id("modal.recording_meter.row")
        })
    }

    // ------------------------------------------------------------------ input

    /// Handles an event in the window's logical coordinates.
    pub fn handle(&mut self, event: &UiEvent) -> Vec<UiAction> {
        match event {
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } => {
                if let Some(i) = self.row_at(*pos) {
                    let row = &mut self.rows[i];
                    row.latched = false;
                    for bar in &mut row.bars {
                        bar.hold_db = bar.level_db;
                    }
                    self.cleared.push(row.device.clone());
                    self.folded = 0;
                    self.repaint = true;
                }
            }
            UiEvent::PointerMove { pos, .. } => {
                let hover = self.row_at(*pos);
                if hover != self.hover {
                    self.hover = hover;
                    self.repaint = true;
                }
            }
            UiEvent::PointerLeave => {
                if self.hover.take().is_some() {
                    self.repaint = true;
                }
            }
            UiEvent::Resize(size) => {
                self.set_bounds(Rect::new(0.0, 0.0, size.width, size.height));
            }
            UiEvent::ScaleChanged(s) => self.set_scale(*s),
            _ => {}
        }
        Vec::new()
    }

    // ------------------------------------------------------------------ paint

    /// Paints the view.
    pub fn paint(&mut self, c: &mut dyn Canvas) {
        c.push_transform(Affine::scale(self.scale));
        self.paint_logical(c);
        c.pop_transform();
        self.repaint = false;
    }

    fn paint_logical(&self, c: &mut dyn Canvas) {
        let st = &self.st;
        let t = &st.base;
        let b = self.bounds;
        c.fill_with(b, st.header);
        if self.rows.is_empty() {
            c.text(
                &TextRun::new(
                    "No track is armed",
                    pt(b.center().x, b.center().y - 4.0),
                    11.0,
                    t.text_muted,
                )
                .align(Align::Center),
            );
            c.text(
                &TextRun::new(
                    "Arm an audio track to see its input here",
                    pt(b.center().x, b.center().y + 12.0),
                    9.0,
                    t.text_muted,
                )
                .align(Align::Center),
            );
            return;
        }
        for (i, row) in self.rows.iter().enumerate() {
            let r = self.row_rect(i);
            if self.hover == Some(i) {
                c.fill_with(RoundedRect::from_rect(r.inset(4.0), 4.0), st.header_track);
            }
            c.text(
                &TextRun::verbatim(
                    crate::paint::fit_label_raw(&row.name, r.width() - 80.0, 11.5),
                    pt(r.x0, r.y0 + 14.0),
                    11.5,
                    t.text,
                )
                .weight(600),
            );
            c.text(
                &TextRun::new(
                    format!("{} dB", readout(row.hold_db())),
                    pt(r.x1, r.y0 + 14.0),
                    11.0,
                    t.text_muted,
                )
                .align(Align::End),
            );
            let (bars, lamp) = self.row_parts(i);
            for (bar, ballistic) in bars.iter().zip(&row.bars) {
                self.paint_bar(c, *bar, ballistic);
            }
            // The scale under the bars.
            let scale = bars[0].x0..=bars[0].x1;
            let (x0, x1) = (*scale.start(), *scale.end());
            let base = bars.last().map_or(r.y1, |b| b.y1) + 8.0;
            for db in TICKS {
                let x = x0 + (x1 - x0) * meter_norm(db);
                c.text(
                    &TextRun::new(format!("{db:.0}"), pt(x, base), 7.5, t.text_muted)
                        .align(Align::Center),
                );
            }
            c.fill_with(
                RoundedRect::from_rect(lamp, 3.0),
                if row.latched { st.record } else { t.bevel_dark },
            );
        }
    }

    fn paint_bar(&self, c: &mut dyn Canvas, bar: Rect, ballistic: &Ballistic) {
        let st = &self.st;
        let t = &st.base;
        c.fill_with(
            RoundedRect::from_rect(bar, 2.0),
            t.bevel_dark.with_alpha(0.55),
        );
        let x_of = |db: f32| bar.x0 + bar.width() * meter_norm(db);
        for (lo, hi, color) in [
            (METER_FLOOR_DB, -9.0, st.solo),
            (-9.0, -0.5, st.mute),
            (-0.5, 6.0, st.record),
        ] {
            let top = ballistic.level_db.min(hi);
            if top > lo {
                c.fill_with(Rect::new(x_of(lo), bar.y0, x_of(top), bar.y1), color);
            }
        }
        if ballistic.hold_db > METER_FLOOR_DB {
            let x = x_of(ballistic.hold_db.min(6.0));
            c.fill_with(Rect::new(x - 1.0, bar.y0, x + 1.0, bar.y1), t.text);
        }
    }
}
