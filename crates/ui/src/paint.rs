//! Procedural vector painting of panels, widgets, jacks and cables. Everything is
//! drawn from [`Theme`] tokens; there are no bitmaps.

use crate::autolayout::{
    self, EAR, JACK_DY, PLATE_X, PanelSpec, PlacedControl, PlacedSocket, Section,
};
use crate::canvas::{Align, Canvas, CanvasExt, Geom, TextRun, pt};
use crate::skin::{Ears, SkinId};
use crate::theme::{Theme, fnv1a, mix};
use crate::widget::{current_value, format_value};
use atomik_core::{ParamDescriptor, Taper};
use atomik_device_sdk::{ControlKind, DeviceDescriptor, RACK_WIDTH, SocketKind};
use atomik_model::RackDevice;
use std::f64::consts::PI;
use vello::kurbo::{
    Affine, Arc, BezPath, Cap, Circle, CubicBez, Line, Point, Rect, RoundedRect, Shape, Stroke,
    Vec2,
};
use vello::peniko::{Brush, Color, Gradient};

/// Start angle of the knob sweep (radians, y down: lower left).
pub const KNOB_START: f64 = 0.75 * PI;
/// Knob sweep (270°).
pub const KNOB_SWEEP: f64 = 1.5 * PI;
/// Knob cap radius.
pub const KNOB_R: f64 = 11.5;
/// Knob value-ring radius.
pub const KNOB_RING_R: f64 = 15.5;
/// Knob centre offset from the top of its cell.
pub const KNOB_DY: f64 = 21.0;
/// Jack nut radius.
pub const JACK_R: f64 = 10.0;

/// Which face of the rack is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Controls.
    Front,
    /// Sockets.
    Back,
}

pub(crate) fn solid(c: Color) -> Brush {
    Brush::Solid(c)
}

pub(crate) fn with_alpha(c: Color, a: f32) -> Color {
    c.with_alpha(a)
}

pub(crate) fn vgrad(y0: f64, y1: f64, top: Color, bottom: Color) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(0.0, y0), pt(0.0, y1)).with_stops([top, bottom]))
}

pub(crate) fn arc_path(center: Point, r: f64, start: f64, sweep: f64) -> BezPath {
    Arc::new(center, (r, r), start, sweep, 0.0)
        .path_elements(0.1)
        .collect()
}

pub(crate) fn round_stroke(width: f64) -> Stroke {
    Stroke::new(width).with_caps(Cap::Round)
}

/// Cuts a label to roughly fit `width` at `size` (no text measurement: platform-independent).
/// The label is looked up in the language first, so it is the translation that is cut; use
/// [`fit_label_raw`] for the words of the user.
pub fn fit_label(text: &str, width: f64, size: f32) -> String {
    fit_label_raw(&crate::i18n::tr(text), width, size)
}

/// [`fit_label`] for text that is shown as it is (a name the user typed).
pub fn fit_label_raw(text: &str, width: f64, size: f32) -> String {
    let max = ((width / (f64::from(size) * 0.56)).floor() as usize).max(1);
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut s: String = text.chars().take(max.saturating_sub(1)).collect();
        s.push('.');
        s
    }
}

/// The advance of `text` at `size` and `weight`, measured by the canvas (logical pixels). Unlike
/// [`estimate_width`] this follows the glyphs actually drawn, so CJK, Cyrillic and wide Latin
/// text neither clips nor truncates early. A canvas without a text engine falls back to its own
/// estimate.
pub fn measure<C: Canvas + ?Sized>(c: &mut C, text: &str, size: f32, weight: u16) -> f64 {
    c.text_width(&TextRun::new(text, pt(0.0, 0.0), size, Color::BLACK).weight(weight))
}

/// [`measure`] for text that is shown as it is (a document, a name the user typed): it is never
/// looked up in the language.
pub fn measure_raw<C: Canvas + ?Sized>(c: &mut C, text: &str, size: f32, weight: u16) -> f64 {
    c.text_width(&TextRun::verbatim(text, pt(0.0, 0.0), size, Color::BLACK).weight(weight))
}

/// Cuts `text` to fit `width` at `size`, measured on the canvas: the longest prefix that fits
/// with a closing `.` (like [`fit_label`]); the text itself when it fits. At least one character
/// is kept.
pub fn fit_label_in<C: Canvas + ?Sized>(c: &mut C, text: &str, width: f64, size: f32) -> String {
    fit_label_weight(c, text, width, size, 400)
}

/// [`fit_label_in`] for text that is shown as it is (a name the user typed).
pub fn fit_label_in_raw<C: Canvas + ?Sized>(
    c: &mut C,
    text: &str,
    width: f64,
    size: f32,
) -> String {
    fit_label_weight_raw(c, text, width, size, 400)
}

/// [`fit_label_in`] for text drawn at `weight`.
pub fn fit_label_weight<C: Canvas + ?Sized>(
    c: &mut C,
    text: &str,
    width: f64,
    size: f32,
    weight: u16,
) -> String {
    fit_label_weight_raw(c, &crate::i18n::tr(text), width, size, weight)
}

/// [`fit_label_weight`] for text that is shown as it is (a name the user typed).
pub fn fit_label_weight_raw<C: Canvas + ?Sized>(
    c: &mut C,
    text: &str,
    width: f64,
    size: f32,
    weight: u16,
) -> String {
    if text.is_empty() || measure(c, text, size, weight) <= width {
        return text.to_string();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).skip(1).collect();
    // The longest cut (in characters kept) whose text plus the closing `.` fits.
    let (mut lo, mut hi) = (0usize, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cut = format!("{}.", &text[..ends[mid - 1]]);
        if measure(c, &cut, size, weight) <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let keep = lo.max(1);
    let end = ends.get(keep - 1).copied().unwrap_or(text.len());
    format!("{}.", &text[..end])
}

/// Fits `text` to `width` by shrinking it first: the largest size from `size` down to `min_size`
/// (in half steps) at which it fits whole, else the cut of [`fit_label_weight_raw`] at `min_size`.
/// Returns the text to draw and its size. For a short readout (a choice name on a display) that
/// is better cut than a smaller one.
pub fn fit_label_shrink<C: Canvas + ?Sized>(
    c: &mut C,
    text: &str,
    width: f64,
    size: f32,
    min_size: f32,
    weight: u16,
) -> (String, f32) {
    let mut at = size;
    while at > min_size {
        if measure(c, text, at, weight) <= width {
            return (text.to_string(), at);
        }
        at -= 0.5;
    }
    (
        fit_label_weight_raw(c, text, width, min_size, weight),
        min_size,
    )
}

/// The end of `text` that fits `room` at `size` and `weight` (the text of a field that scrolls
/// to its caret), measured on the canvas.
pub fn tail_fit<'a, C: Canvas + ?Sized>(
    c: &mut C,
    text: &'a str,
    room: f64,
    size: f32,
    weight: u16,
) -> &'a str {
    let mut shown = text;
    while !shown.is_empty() && measure(c, shown, size, weight) > room {
        let mut chars = shown.chars();
        chars.next();
        shown = chars.as_str();
    }
    shown
}

/// Wraps `text` into at most `lines` lines that fit `width` at `size` (the same width estimate as
/// [`fit_label_raw`]), breaking at spaces. Text that still does not fit ends its last line with
/// an ellipsis after a whole word, never in the middle of one (a single word longer than a line is
/// cut). The text is looked up in the language first, as [`fit_label`] does.
pub fn wrap_words(text: &str, width: f64, size: f32, lines: usize) -> Vec<String> {
    let text = crate::i18n::tr(text);
    let max = ((width / (f64::from(size) * 0.56)).floor() as usize).max(1);
    let mut out: Vec<String> = Vec::new();
    let mut words = text.split_whitespace().peekable();
    while out.len() < lines && words.peek().is_some() {
        let last = out.len() + 1 == lines;
        let mut line = String::new();
        while let Some(word) = words.peek() {
            let extra = usize::from(!line.is_empty());
            let used = line.chars().count() + extra + word.chars().count();
            if used > max {
                break;
            }
            if extra == 1 {
                line.push(' ');
            }
            line.push_str(word);
            words.next();
        }
        if line.is_empty()
            && let Some(word) = words.next()
        {
            // One word wider than the line: cut it.
            line = fit_label_raw(word, width, size);
        }
        if last && words.peek().is_some() {
            // The rest does not fit: end on a whole word with an ellipsis.
            while line.chars().count() + 1 > max && line.contains(' ') {
                line.truncate(line.rfind(' ').unwrap_or(0));
            }
            let room = max.saturating_sub(1);
            if line.chars().count() > room {
                line = line.chars().take(room).collect();
            }
            line.push('\u{2026}');
        }
        out.push(line);
    }
    out
}

/// Splits a name into at most two lines that fit `width` (word boundaries first).
pub fn wrap_name(text: &str, width: f64, size: f32) -> Vec<String> {
    let fits = |t: &str| fit_label_raw(t, width, size) == t;
    if fits(text) {
        return vec![text.to_string()];
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    for split in (1..words.len()).rev() {
        let first = words[..split].join(" ");
        if fits(&first) {
            return vec![first, fit_label_raw(&words[split..].join(" "), width, size)];
        }
    }
    vec![fit_label_raw(text, width, size)]
}

/// Size of the sample name on a loaded drum pad.
pub const PAD_NAME_SIZE: f32 = 11.0;
/// Font size of the pad number in a pad's corner.
const PAD_NUMBER_SIZE: f32 = 9.0;

/// Splits a file name into at most two lines that fit `width`: after the last space, `_`, `-`
/// or `.` that leaves the first line at least half full, else in the middle of a word.
/// The second line ends in a `.` when it is cut.
pub fn wrap_pad_name(text: &str, width: f64, size: f32) -> Vec<String> {
    let max = ((width / (f64::from(size) * 0.56)).floor() as usize).max(1);
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return vec![text.to_string()];
    }
    let breaks = |c: char| matches!(c, ' ' | '_' | '-' | '.');
    // The first line holds `at` characters: up to and including a separator, or a hard cut.
    let at = (1..=max.min(chars.len() - 1))
        .rev()
        .find(|&n| n * 2 >= max && breaks(chars[n - 1]))
        .unwrap_or(max);
    let first: String = chars[..at].iter().collect();
    let rest: String = chars[at..].iter().collect();
    let first = first.trim_end().to_string();
    vec![first, fit_label_raw(rest.trim_start(), width, size)]
}

/// Moves a hairline coordinate (logical pixels) to the middle of a physical pixel at `scale`, so
/// a one-pixel line covers one pixel row instead of straddling two (a blurred, doubled line at
/// 125 to 175 percent). At a scale of 1 this is `v.round() + 0.5`.
pub fn snap_hairline(v: f64, scale: f64) -> f64 {
    let scale = scale.max(0.1);
    ((v * scale).round() + 0.5) / scale
}

/// Estimated advance of a run (for tooltip boxes only).
pub fn estimate_width(text: &str, size: f32) -> f64 {
    text.chars().count() as f64 * f64::from(size) * 0.58
}

// ------------------------------------------------------------------ rack furniture

/// The window background.
pub fn background<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, rect: Rect) {
    c.fill(
        &rect.into(),
        &vgrad(
            rect.y0,
            rect.y1,
            mix(theme.background, Color::WHITE, 0.02),
            theme.background,
        ),
    );
}

/// The rack rails beside the devices, from `y0` to `y1` (rack coordinates).
pub fn rails<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, y0: f64, y1: f64) {
    let w = f64::from(RACK_WIDTH);
    for (x0, x1) in [(-12.0, EAR - 2.0), (w - EAR + 2.0, w + 12.0)] {
        c.fill_with(
            RoundedRect::new(x0, y0, x1, y1, 2.0),
            Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops([
                mix(theme.rail, Color::WHITE, 0.08),
                theme.rail,
                mix(theme.rail, Color::BLACK, 0.3),
            ])),
        );
        let cx = (x0 + x1) / 2.0;
        let unit = f64::from(atomik_device_sdk::RACK_UNIT);
        let mut y = y0 + unit / 6.0;
        while y < y1 {
            c.fill_with(
                RoundedRect::new(cx - 3.0, y - 2.2, cx + 3.0, y + 2.2, 1.2),
                theme.rail_hole,
            );
            y += unit / 3.0;
        }
    }
}

pub(crate) fn screw<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, center: Point, seed: u64) {
    c.fill_with(
        Circle::new(center + Vec2::new(0.0, 0.8), 5.0),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(
        Circle::new(center, 4.6),
        Brush::Gradient(
            Gradient::new_linear(center - Vec2::new(3.0, 4.0), center + Vec2::new(3.0, 4.0))
                .with_stops([theme.screw_light, theme.screw_dark]),
        ),
    );
    // A hex socket, rotated per screw so the rack does not look stamped.
    let angle = (seed % 60) as f64 * PI / 180.0;
    let mut hex = BezPath::new();
    for i in 0..6 {
        let a = angle + f64::from(i) * PI / 3.0;
        let p = center + Vec2::new(a.cos(), a.sin()) * 2.1;
        if i == 0 {
            hex.move_to(p);
        } else {
            hex.line_to(p);
        }
    }
    hex.close_path();
    c.fill_with(hex, mix(theme.screw_dark, Color::BLACK, 0.55));
}

fn ears<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, h: f64, seed: u64) {
    let w = f64::from(RACK_WIDTH);
    for (i, (x0, x1)) in [(0.0, EAR), (w - EAR, w)].into_iter().enumerate() {
        if theme.skin.is_some_and(|s| s.ears == Ears::Wood) {
            crate::skin_paint::wood_end(c, x0, x1, h, i == 0);
        } else if let Some(Ears::Custom(ear)) = theme.skin.map(|s| s.ears) {
            let r = Rect::new(x0, 0.0, x1, h);
            crate::skin_paint::hook(c, |l| ear(l, theme, r, i == 0));
        } else {
            c.fill_with(
                Rect::new(x0, 0.0, x1, h),
                Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(
                    if i == 0 {
                        [mix(theme.ear, Color::WHITE, 0.07), theme.ear]
                    } else {
                        [theme.ear, mix(theme.ear, Color::BLACK, 0.2)]
                    },
                )),
            );
        }
        if let Some(Ears::Neon(color)) = theme.skin.map(|s| s.ears) {
            crate::skin_paint::neon_edge(c, x0, x1, h, i == 0, color);
        }
        let unit = f64::from(atomik_device_sdk::RACK_UNIT);
        let n = ((h / unit).round() as usize).max(1);
        for k in 0..n {
            let y = if h < unit {
                h / 2.0
            } else {
                unit * k as f64 + unit / 2.0
            };
            screw(
                c,
                theme,
                pt((x0 + x1) / 2.0, y),
                seed.wrapping_add((k * 7 + i) as u64),
            );
        }
    }
}

fn body<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, h: f64, side: Side, accent: Color) {
    let w = f64::from(RACK_WIDTH);
    let (top, bottom) = match side {
        Side::Front => (theme.panel_top, theme.panel_bottom),
        Side::Back => (theme.back_top, theme.back_bottom),
    };
    let r = Rect::new(EAR, 0.0, w - EAR, h);
    c.fill_with(r, vgrad(0.0, h, top, bottom));
    if let Some(style) = theme.skin {
        crate::skin_paint::body(c, theme, style, r);
        return;
    }
    // A faint accent wash from the left, so each device has its own tint.
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(EAR, 0.0), pt(EAR + 260.0, 0.0))
                .with_stops([with_alpha(accent, 0.07), with_alpha(accent, 0.0)]),
        ),
    );
    if side == Side::Back {
        // Ventilation slots: a quiet texture that tells the back from the front at a glance.
        let mut x = w - EAR - 30.0;
        let y0 = 8.0;
        let y1 = (h - 8.0).min(y0 + 60.0);
        for _ in 0..3 {
            c.fill_with(
                RoundedRect::new(x, y0, x + 4.0, y1, 2.0),
                with_alpha(Color::BLACK, 0.35),
            );
            x -= 9.0;
        }
    }
    c.stroke_with(
        Line::new(pt(EAR, 0.5), pt(w - EAR, 0.5)),
        1.0,
        theme.bevel_light,
    );
    c.stroke_with(
        Line::new(pt(EAR, h - 0.5), pt(w - EAR, h - 0.5)),
        1.0,
        theme.bevel_dark,
    );
    c.stroke_with(
        Line::new(pt(EAR + 0.5, 0.0), pt(EAR + 0.5, h)),
        1.0,
        theme.bevel_dark,
    );
}

/// Everything needed to record one panel.
#[derive(Debug, Clone, Copy)]
pub struct PanelInfo<'a> {
    /// Display name.
    pub name: &'a str,
    /// The name being typed in place on the plate (a field with a caret replaces the name).
    pub editing_name: Option<&'a crate::text_field::TextField>,
    /// A tonal balance panel: the name of a target being typed in place of its TARGET button.
    pub tonal_edit: Option<&'a crate::text_field::TextField>,
    /// Small caption under the name (descriptor name, upper case).
    pub caption: &'a str,
    /// Device accent.
    pub accent: Color,
    /// Descriptor (None for unknown types).
    pub desc: Option<&'a DeviceDescriptor>,
    /// Document device (None for the interface).
    pub device: Option<&'a RackDevice>,
    /// Panel geometry.
    pub spec: &'a PanelSpec,
    /// Face.
    pub side: Side,
    /// The skin of the front panel; `None` for the standard panel.
    pub skin: Option<SkinId>,
    /// Folded strip.
    pub folded: bool,
    /// Panel height.
    pub height: f64,
    /// The patch browser applies patches to this device: the patch name is drawn in orange.
    pub patch_browse: bool,
    /// Seed for small per-device variations (screw angles).
    pub seed: u64,
    /// Drum panel: the selected pad (1..=16).
    pub pad: u8,
    /// Drum panel: the short name of each of the 16 pads (empty for a pad without zones).
    pub pad_names: &'a [String],
    /// Drum panel: the selected pad's outputs are already cabled (the "TO CH" button is dim).
    pub pad_cabled: bool,
    /// Slicer panel: the sensitivity of its Slice button, percent.
    pub sensitivity: u8,
    /// Effect panels: the display meter values ([`crate::fx::update_display`]); empty without
    /// a feed.
    pub fx_meters: &'a [f32],
    /// Spectrum and phase meter panels: what the app fed from the device's scope tap (empty
    /// without a feed).
    pub analyser: &'a crate::analyser::AnalyserData,
    /// Compressor panel: the name of the device cabled to its sidechain input, if any.
    pub sc_source: Option<&'a str>,
    /// Headphone Correction panel: the curves of the device's data (none without data).
    pub headphone: Option<&'a crate::headphone_panel::HpGraph>,
    /// Character panel: whether the Transform and the Dry/Wet CV inputs have a cable.
    pub fx_cv: [bool; 2],
    /// Character panel: the animation phase of the screen, in cycles (it advances while the
    /// published meter values move, see `RackView::set_device_meter_values`).
    pub fx_phase: f32,
    /// Dynamic EQ panel: the resonance finder's markers and state.
    pub resonance: &'a crate::resonance_marks::ResonanceView,
    /// Player panels: the edited pattern, the published meter values and the name
    /// being edited.
    pub player: crate::seq_panel::PlayerInfo<'a>,
    /// Container panels: the macro name being edited and the channel state.
    pub container: crate::container_panel::ContainerInfo<'a>,
    /// Plugin panels: the instance status and meters.
    pub plugin: crate::plugin_panel::PluginInfo<'a>,
    /// Params driven by a macro of an enclosing container (device inside a container): the
    /// param key and the macro index (0-based). Their controls draw locked with a macro tag.
    pub driven: &'a [(String, u8)],
    /// Params with an automation lane (the param keys): their controls carry the automation
    /// mark.
    pub automated: &'a [String],
    /// Audio I/O panel: socket lamp states, displayed levels and clip flags.
    pub io: crate::io_panel::IoInfo<'a>,
    /// Master panel: the effect on each return and the key-in state.
    pub master: crate::master_panel::MasterInfo<'a>,
    /// Mix channel panel (a channel or an output bus): the insert bypass state, the fold state
    /// of the insert area, the output display and the meter.
    pub mix: crate::mix_panel::MixInfo<'a>,
    /// Key & Chord panel: the FROM CLIP button is enabled (the open clip has a scale).
    pub from_clip: bool,
    /// The scales saved in the song (id, name), for the name tag of a CV Quantizer.
    pub song_scales: &'a [(u8, String)],
    /// The song key at the playhead, short (`Am`), for the SONG tag of a following device.
    pub song_key: Option<&'a str>,
    /// The chord of the lane at the playhead (`Am7`), for the SONG tag of a following device.
    pub song_chord: Option<&'a str>,
    /// Granular panel: the published values, the sample and its peaks.
    pub grain: crate::granular_panel::GrainInfo<'a>,
    /// A sampling runs into this device: its SAMPLE button reads STOP.
    pub sampling: bool,
    /// The preview of this note player runs: its play button on the name strip is lit.
    pub previewing: bool,
    /// A console strip panel (a channel, a bus or the master): `Some(locked)` draws the lock button
    /// in the name strip and, while locked, dims the controls.
    pub lock: Option<bool>,
    /// The loudness match of this effect is on and applies this gain, in dB (drawn above the
    /// BYPASS switch).
    pub match_db: Option<f32>,
    /// The live A/B settings slot while the device holds two: the chip on the plate shows it.
    pub ab: Option<crate::action::AbSide>,
}

/// A match gain as the strip shows it: rounded to 0.1 dB (and never `-0.0`).
pub fn match_reading(db: f32) -> f32 {
    let r = (db * 10.0).round() / 10.0;
    if r == 0.0 { 0.0 } else { r }
}

/// The text the strip shows for a loudness match gain.
pub fn match_text(db: f32) -> String {
    format!("MATCH {db:+.1} dB")
}

/// Fold button centre in panel coordinates.
pub fn fold_button_center(height: f64, folded: bool) -> Point {
    if folded {
        pt(PLATE_X.0 + 9.0, height / 2.0)
    } else {
        pt(PLATE_X.0 + 10.0, height - 13.0)
    }
}

/// Name plate rectangle in panel coordinates.
pub fn plate_rect(height: f64, folded: bool) -> Rect {
    if folded {
        Rect::new(PLATE_X.0, 4.0, PLATE_X.1 + 160.0, height - 4.0)
    } else {
        Rect::new(PLATE_X.0, 6.0, PLATE_X.1, height - 6.0)
    }
}

/// The name on a plate, in panel coordinates: where a double-click types a new name. Unfolded it
/// is the two lines at the top of the plate; folded, the stretch between the fold button and
/// the type label. `has_bypass` is whether the strip has the BYPASS switch (it ends the plate
/// folded).
pub fn name_rect(height: f64, folded: bool, has_bypass: bool) -> Rect {
    name_rect_for(height, folded, has_bypass, false)
}

/// [`name_rect`] for a strip that may also carry the play button of a note player
/// (`has_preview`, see [`preview_button_rect`]): folded, the name ends before it.
pub fn name_rect_for(height: f64, folded: bool, has_bypass: bool, has_preview: bool) -> Rect {
    let r = plate_rect(height, folded);
    if folded {
        let x = fold_button_center(height, true).x + 12.0;
        let caption_x = folded_caption_x(height, has_bypass, has_preview);
        Rect::new(x, r.y0, (caption_x - 70.0).max(x + 60.0), r.y1)
    } else {
        Rect::new(r.x0 + 2.0, r.y0 + 4.0, r.x1 - 2.0, r.y0 + 36.0)
    }
}

/// Where the type label of a folded strip ends: left of the switches the strip has.
fn folded_caption_x(height: f64, has_bypass: bool, has_preview: bool) -> f64 {
    if has_bypass && has_preview {
        preview_button_rect(height, true).x0 - 8.0
    } else if has_bypass {
        bypass_button_rect(height, true).x0 - 8.0
    } else {
        plate_rect(height, true).x1 - 8.0
    }
}

/// The field of a name being typed: the shared field (text, selection and caret) in `rect`.
fn name_field<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    rect: Rect,
    field: &crate::text_field::TextField,
    accent: Color,
    size: f32,
) {
    c.fill_with(RoundedRect::from_rect(rect, 3.0), theme.lcd);
    // A skin's printed accent is too dark to type in on a black window.
    let accent = theme.lcd_ink(accent);
    c.stroke_with(RoundedRect::from_rect(rect.inset(-0.5), 3.5), 1.0, accent);
    crate::seq_panel::paint_name_field(c, rect, field, size, accent);
}

/// The BYPASS switch of an effect's name strip, in panel coordinates: under the name and the
/// type label, above the fold chevron and the status LED row. Folded, it ends the plate.
pub fn bypass_button_rect(height: f64, folded: bool) -> Rect {
    let plate = plate_rect(height, folded);
    if folded {
        let cy = plate.center().y;
        Rect::new(plate.x1 - 64.0, cy - 8.0, plate.x1 - 8.0, cy + 8.0)
    } else {
        let y1 = height - 24.0;
        Rect::new(plate.x0 + 6.0, y1 - 13.0, plate.x1 - 6.0, y1)
    }
}

/// Width of the play button beside the BYPASS switch of a note player.
const PREVIEW_W: f64 = 17.0;

/// The play (preview) button of a note player's name strip, in panel coordinates: the same place
/// on every player. Unfolded it takes the left of the row of the BYPASS switch (which gets
/// narrower, see [`player_bypass_rect`]); folded it sits just before the switch.
pub fn preview_button_rect(height: f64, folded: bool) -> Rect {
    let b = bypass_button_rect(height, folded);
    if folded {
        Rect::new(b.x0 - 2.0 - PREVIEW_W, b.y0, b.x0 - 2.0, b.y1)
    } else {
        Rect::new(b.x0, b.y0, b.x0 + PREVIEW_W, b.y1)
    }
}

/// The BYPASS switch of a note player's name strip: [`bypass_button_rect`] less the room the
/// play button takes on an unfolded strip.
pub fn player_bypass_rect(height: f64, folded: bool) -> Rect {
    let b = bypass_button_rect(height, folded);
    if folded {
        b
    } else {
        Rect::new(b.x0 + PREVIEW_W + 2.0, b.y0, b.x1, b.y1)
    }
}

/// The A/B chip of an unfolded name plate, in panel coordinates: the top right corner of the
/// plate, over the end of the first line of the name. It only exists while the device holds two
/// settings slots (see [`has_ab_chip`]), so a plate that is not comparing looks as it always did.
pub fn ab_chip_rect(height: f64) -> Rect {
    let r = plate_rect(height, false);
    Rect::new(r.x1 - 22.0, r.y0 + 5.0, r.x1 - 5.0, r.y0 + 17.0)
}

/// Whether a plate shows the A/B chip: the device compares two slots and its plate is unfolded.
pub fn has_ab_chip(
    device: Option<&RackDevice>,
    folded: bool,
    ab: Option<crate::action::AbSide>,
) -> bool {
    ab.is_some() && has_patch_strip(device, folded)
}

/// The lock button of a console strip's name strip, in panel coordinates: a small square where the
/// BYPASS switch of an effect sits.
pub fn lock_button_rect(height: f64) -> Rect {
    let b = bypass_button_rect(height, false);
    Rect::new(b.x0, b.y0, b.x0 + 22.0, b.y1)
}

/// A padlock: the shackle closed and the body filled while locked, the shackle open and the lines
/// faint while not.
pub fn padlock<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, r: Rect, locked: bool) {
    let col = if locked {
        theme.highlight
    } else {
        theme.text_muted.with_alpha(0.7)
    };
    let body = Rect::new(r.x0 + 1.0, r.y0 + 5.5, r.x1 - 1.0, r.y1 - 0.5);
    let (l, rt) = (body.x0 + 2.0, body.x1 - 2.0);
    let top = r.y0 + 0.5;
    c.stroke_with(Line::new(pt(l, body.y0), pt(l, top + 1.5)), 1.2, col);
    c.stroke_with(Line::new(pt(l, top + 1.5), pt(rt, top + 1.5)), 1.2, col);
    if locked {
        c.stroke_with(Line::new(pt(rt, top + 1.5), pt(rt, body.y0)), 1.2, col);
        c.fill_with(RoundedRect::from_rect(body, 1.5), col);
    } else {
        c.stroke_with(Line::new(pt(rt, top + 1.5), pt(rt, top + 3.0)), 1.2, col);
        c.stroke_with(RoundedRect::from_rect(body, 1.5), 1.0, col);
    }
}

/// The TUNER switch of an audio track's name plate, in panel coordinates: where the BYPASS
/// switch of a one-unit effect sits, whatever the height of the panel, so it does not move when
/// the tuner opens or closes the panel.
pub fn tuner_button_rect() -> Rect {
    bypass_button_rect(f64::from(atomik_device_sdk::RACK_UNIT), false)
}

/// The parts of the patch strip on the foot of an unfolded name plate, in panel coordinates:
/// previous patch, the patch name (a click browses), next patch and save.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatchStrip {
    /// The previous-patch arrow.
    pub prev: Rect,
    /// The patch name field.
    pub name: Rect,
    /// The next-patch arrow.
    pub next: Rect,
    /// The save button.
    pub save: Rect,
}

/// The patch strip of a plate `height` tall: a row beside the fold chevron, under everything
/// else on the plate (the BYPASS and TUNER switches end 24 px above the panel bottom).
pub fn patch_strip(height: f64) -> PatchStrip {
    let cy = height - 13.0;
    let (y0, y1) = (cy - 6.0, cy + 6.0);
    let x = PLATE_X.0;
    PatchStrip {
        // The arrows are narrow so that the name has room for a whole short patch name.
        prev: Rect::new(x + 20.0, y0, x + 27.0, y1),
        name: Rect::new(x + 28.0, y0, x + 61.0, y1),
        next: Rect::new(x + 62.0, y0, x + 69.0, y1),
        save: Rect::new(x + 70.0, y0, x + 79.0, y1),
    }
}

/// Whether a plate has the patch strip: it belongs to a device of the document whose type takes
/// patches (not the audio interface, not a console device) and shows while the device is not
/// folded.
pub fn has_patch_strip(device: Option<&RackDevice>, folded: bool) -> bool {
    !folded
        && device.is_some_and(|d| {
            !atomik_model::console::is_console_type(&d.type_id)
                && d.type_id != atomik_model::SPLIT_TYPE
        })
}

fn patch_strip_paint<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, info: &PanelInfo<'_>) {
    let strip = patch_strip(info.height);
    for (rect, forward) in [(strip.prev, false), (strip.next, true)] {
        let m = rect.center();
        let dx = if forward { 1.5 } else { -1.5 };
        let mut p = BezPath::new();
        p.move_to(pt(m.x - dx, m.y - 3.5));
        p.line_to(pt(m.x + dx, m.y));
        p.line_to(pt(m.x - dx, m.y + 3.5));
        c.stroke(&p.into(), &round_stroke(1.4), &solid(theme.text_muted));
    }
    c.fill_with(RoundedRect::from_rect(strip.name, 2.0), theme.lcd);
    if info.patch_browse {
        c.stroke_with(
            RoundedRect::from_rect(strip.name, 2.0),
            1.2,
            crate::theme::PATCH_TARGET,
        );
    }
    let named = info.device.is_some_and(|d| !d.patch_name.is_empty());
    // A drum machine with no patch says where its kits are; the others show a dash.
    let none = if info
        .device
        .is_some_and(|d| d.type_id == crate::step_editor::DRUM_MACHINE_TYPE)
    {
        "Kits\u{2026}"
    } else {
        "-"
    };
    let label = info
        .device
        .filter(|d| !d.patch_name.is_empty())
        .map_or(none, |d| d.patch_name.as_str());
    let shown = fit_label_weight(c, label, strip.name.width() - 4.0, 6.0, 600);
    c.text(
        &TextRun::new(
            shown,
            pt(strip.name.x0 + 3.0, strip.name.center().y + 2.2),
            6.0,
            if info.patch_browse {
                crate::theme::PATCH_TARGET
            } else if named {
                theme.lcd_ink(info.accent)
            } else {
                theme.lcd_dim()
            },
        )
        .weight(600),
    );
    // Save: a small disk.
    let m = strip.save.center();
    let body = Rect::new(m.x - 4.0, m.y - 4.0, m.x + 4.0, m.y + 4.0);
    c.stroke_with(RoundedRect::from_rect(body, 1.0), 1.0, theme.text_muted);
    c.fill_with(
        Rect::new(m.x - 2.5, m.y - 4.0, m.x + 2.5, m.y - 1.0),
        theme.text_muted,
    );
    c.fill_with(
        Rect::new(m.x - 2.5, m.y + 1.0, m.x + 2.5, m.y + 4.0),
        with_alpha(theme.text_muted, 0.6),
    );
}

/// Whether the panel of `info` is an audio track's, whose name plate has the TUNER switch.
fn tuner_plate(info: &PanelInfo<'_>) -> bool {
    info.device.is_some()
        && info
            .desc
            .is_some_and(|d| d.type_id == atomik_model::song::AUDIO_TRACK_TYPE)
}

/// Whether the panel of `info` has the strip BYPASS switch (a device of the document, not
/// the interface, of an effect type with a `bypass` param).
fn strip_bypass(info: &PanelInfo<'_>) -> bool {
    info.device.is_some() && info.desc.is_some_and(autolayout::has_strip_bypass)
}

/// Whether the panel of `info` is that of a note player with the play button on its strip.
fn preview_strip(info: &PanelInfo<'_>) -> bool {
    strip_bypass(info)
        && info
            .desc
            .is_some_and(|d| crate::browser::is_player(d.type_id))
}

/// The play button: a triangle, or a square in the accent colour while the preview runs.
fn preview_button<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    r: Rect,
    previewing: bool,
    accent: Color,
) {
    crate::plugin_panel::led_button(c, theme, r, "", None, true, accent);
    let m = r.center();
    let mut icon = BezPath::new();
    if previewing {
        c.fill_with(Circle::new(m, 6.5), accent.with_alpha(0.25));
        icon.move_to(pt(m.x - 2.8, m.y - 2.8));
        icon.line_to(pt(m.x + 2.8, m.y - 2.8));
        icon.line_to(pt(m.x + 2.8, m.y + 2.8));
        icon.line_to(pt(m.x - 2.8, m.y + 2.8));
        icon.close_path();
        c.fill_with(icon, mix(accent, Color::WHITE, 0.25));
    } else {
        icon.move_to(pt(m.x - 2.4, m.y - 3.4));
        icon.line_to(pt(m.x + 3.2, m.y));
        icon.line_to(pt(m.x - 2.4, m.y + 3.4));
        icon.close_path();
        c.fill_with(icon, theme.text_muted);
    }
}

/// Whether the effect of `info` is bypassed (its `bypass` param is on).
pub(crate) fn bypassed(info: &PanelInfo<'_>) -> bool {
    strip_bypass(info)
        && info
            .device
            .and_then(|d| d.params.get(autolayout::BYPASS_KEY))
            .is_some_and(|v| *v >= 0.5)
}

fn chevron<C: Canvas + ?Sized>(c: &mut C, center: Point, open: bool, color: Color) {
    let mut p = BezPath::new();
    if open {
        p.move_to(center + Vec2::new(-3.5, -1.5));
        p.line_to(center + Vec2::new(0.0, 2.0));
        p.line_to(center + Vec2::new(3.5, -1.5));
    } else {
        p.move_to(center + Vec2::new(-1.5, -3.5));
        p.line_to(center + Vec2::new(2.0, 0.0));
        p.line_to(center + Vec2::new(-1.5, 3.5));
    }
    c.stroke(&p.into(), &round_stroke(1.6), &solid(color));
}

fn plate<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, info: &PanelInfo<'_>) {
    let r = plate_rect(info.height, info.folded);
    if theme.skin.is_none() {
        c.fill_with(RoundedRect::from_rect(r, 3.0), theme.plate);
        c.stroke_with(
            RoundedRect::from_rect(r.inset(-0.5), 3.5),
            1.0,
            with_alpha(theme.ink, 0.06),
        );
    }
    // Accent bar.
    if let Some(style) = theme.skin {
        if info.folded {
            c.fill_with(
                RoundedRect::new(r.x0 - 3.5, r.y0 + 4.0, r.x0 - 0.5, r.y1 - 4.0, 1.5),
                style.bar,
            );
        }
    } else if info.folded {
        c.fill_with(
            RoundedRect::new(r.x0, r.y0, r.x0 + 3.0, r.y1, 1.5),
            info.accent,
        );
    } else {
        c.fill_with(
            RoundedRect::new(r.x0, r.y0, r.x1, r.y0 + 3.0, 1.5),
            info.accent,
        );
    }
    let fold = fold_button_center(info.height, info.folded);
    if info.device.is_some() {
        let (face, mark) = theme.skin.map_or(
            (mix(theme.plate, Color::WHITE, 0.07), theme.text_muted),
            |s| (theme.button, s.button_text),
        );
        c.fill_with(Circle::new(fold, 7.0), face);
        chevron(c, fold, !info.folded, mark);
    }
    let has_bypass = strip_bypass(info);
    let has_preview = preview_strip(info);
    if has_preview {
        preview_button(
            c,
            theme,
            preview_button_rect(info.height, info.folded),
            info.previewing,
            info.accent,
        );
    }
    if has_bypass {
        let b = if has_preview {
            player_bypass_rect(info.height, info.folded)
        } else {
            bypass_button_rect(info.height, info.folded)
        };
        crate::plugin_panel::led_button(
            c,
            theme,
            b,
            "BYPASS",
            Some(bypassed(info)),
            true,
            info.accent,
        );
    }
    if let (Some(db), true, false, Side::Front) =
        (info.match_db, has_bypass, info.folded, info.side)
    {
        let b = bypass_button_rect(info.height, false);
        c.text(
            &TextRun::new(
                match_text(db),
                pt(b.x0 + 1.0, b.y0 - 4.0),
                9.0,
                theme.skin.map_or(info.accent, |_| theme.text),
            )
            .weight(700),
        );
    }
    // The A/B chip, while the device compares two settings slots (front only): the live slot's
    // letter, lit when it is B.
    if let (Some(side), true, Side::Front) = (
        info.ab,
        has_ab_chip(info.device, info.folded, info.ab),
        info.side,
    ) {
        let r = ab_chip_rect(info.height);
        crate::plugin_panel::led_button(c, theme, r, side.letter(), None, true, info.accent);
        if side == crate::action::AbSide::B {
            c.fill_with(RoundedRect::from_rect(r, 3.0), info.accent.with_alpha(0.35));
        }
    }
    // The TUNER switch of an audio track (front only: the back is for the sockets).
    // The lock button of a console strip (front only), where the BYPASS switch of an effect sits.
    if let (Some(locked), false, Side::Front) = (info.lock, info.folded, info.side) {
        let r = lock_button_rect(info.height);
        crate::plugin_panel::led_button(c, theme, r, "", None, true, info.accent);
        padlock(
            c,
            theme,
            Rect::from_center_size(r.center(), (11.0, 12.0)),
            locked,
        );
    }
    let tuner = tuner_plate(info) && !info.folded && info.side == Side::Front;
    if tuner {
        crate::plugin_panel::led_button(
            c,
            theme,
            tuner_button_rect(),
            "TUNER",
            Some(info.analyser.tuner_on),
            true,
            info.accent,
        );
    }
    if info.folded {
        let x = fold.x + 14.0;
        let caption_x = folded_caption_x(info.height, has_bypass, has_preview);
        if let Some(edit) = info.editing_name {
            let field = name_rect_for(info.height, true, has_bypass, has_preview);
            let field = Rect::new(field.x0, field.y0 + 4.0, field.x1, field.y1 - 4.0);
            name_field(c, theme, field, edit, info.accent, theme.name_size - 2.0);
        } else {
            let run = TextRun::new(
                info.name,
                pt(x, r.center().y + 4.0),
                theme.name_size - 1.0,
                theme.text,
            )
            .weight(700);
            // The bold name of a skin is wider on some systems: it keeps clear of the switches.
            let run = match theme.skin {
                Some(_) => run.fit(caption_x - x),
                None => run,
            };
            crate::skin_paint::name(c, theme, run);
        }
        // A player's strip is a play button shorter: the type label gives way to a long name
        // (it is left out when less than a few letters of it would show).
        let caption = if has_preview && info.editing_name.is_none() {
            let name = TextRun::new(info.name, pt(x, 0.0), theme.name_size - 1.0, theme.text);
            let room = caption_x - (x + c.text_width(&name.weight(700)) + 10.0);
            (room >= 28.0).then(|| fit_label(info.caption, room, 7.0))
        } else {
            Some(fit_label(info.caption, caption_x - x - 70.0, 7.0))
        };
        if let Some(caption) = caption {
            c.text(
                &TextRun::new(
                    caption,
                    pt(caption_x, r.center().y + 3.0),
                    7.0,
                    theme.caption_ink(),
                )
                .align(Align::End)
                .spacing(0.8),
            );
        }
        return;
    }
    if let Some(edit) = info.editing_name {
        let field = name_rect_for(info.height, false, has_bypass, has_preview);
        let field = Rect::new(field.x0, field.y0, field.x1, field.y0 + 18.0);
        name_field(c, theme, field, edit, info.accent, 9.0);
        plate_foot(c, theme, info, r);
        return;
    }
    // One unit tall, the BYPASS switch is right under the name: a skin prints no higher than
    // the standard name and leaves out its bar.
    let crowded = has_bypass && info.height < 2.0 * f64::from(atomik_device_sdk::RACK_UNIT);
    let width = r.width() - 10.0;
    let mut size = theme.name_size;
    let mut lines = wrap_name(info.name, width, size);
    if (has_bypass && info.height < 2.0 * f64::from(atomik_device_sdk::RACK_UNIT))
        || tuner_plate(info)
    {
        // One unit tall (or an audio track, whose switch stays at the one-unit place): the
        // switch leaves room for a single line of name, set smaller (down to 8) until the whole
        // name fits.
        let chars = info.name.chars().count().max(1) as f64;
        size = ((width / (chars * 0.56) * 0.99) as f32).clamp(8.0, theme.name_size);
        lines = vec![crate::paint::fit_label_raw(info.name, width, size)];
    } else if theme.skin.is_some() {
        // A skin's larger name is set smaller rather than cut.
        let cut =
            |lines: &[String]| !info.name.ends_with('.') && lines.iter().any(|l| l.ends_with('.'));
        while size > 10.0 && cut(&lines) {
            size -= 0.5;
            lines = wrap_name(info.name, width, size);
        }
    }
    let mut y = r.y0
        + if theme.skin.is_some() && !crowded {
            22.0
        } else {
            19.0
        };
    for line in &lines {
        let run = TextRun::new(line.as_str(), pt(r.x0 + 6.0, y), size, theme.text).weight(700);
        crate::skin_paint::name(c, theme, run);
        y += f64::from(size) + 1.0;
    }
    c.text(
        &TextRun::new(
            fit_label(info.caption, r.width() - 10.0, 6.5),
            pt(r.x0 + 6.0, y - 3.0),
            6.5,
            theme.caption_ink(),
        )
        .weight(600)
        .spacing(0.9),
    );
    if let Some(style) = theme.skin.filter(|_| !crowded) {
        c.fill_with(
            Rect::new(r.x0 + 6.0, y + 3.0, r.x0 + 36.0, y + 7.0),
            style.bar,
        );
    }
    if info.side == Side::Front && has_patch_strip(info.device, info.folded) {
        patch_strip_paint(c, theme, info);
    }
    plate_foot(c, theme, info, r);
}

/// The bottom of an unfolded plate: REAR on the back view, the status LED on the front.
fn plate_foot<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, info: &PanelInfo<'_>, r: Rect) {
    if info.side == Side::Back {
        c.text(
            &TextRun::new("REAR", pt(r.x1 - 6.0, r.y1 - 9.0), 6.5, theme.text_muted)
                .align(Align::End)
                .spacing(1.2),
        );
    } else {
        // Status LED.
        // With the patch strip on the foot of the plate the LED moves to the top corner.
        let (led, glow) = if has_patch_strip(info.device, info.folded) {
            (pt(r.x1 - 8.0, r.y0 + 8.0), 4.0)
        } else {
            (
                pt(
                    r.x1 - 9.0,
                    r.y1 - 9.0 + if info.device.is_none() { 0.0 } else { 2.0 },
                ),
                5.0,
            )
        };
        let lamp = theme.skin.map_or(info.accent, |s| s.bar);
        c.fill_with(Circle::new(led, glow), with_alpha(lamp, 0.22));
        c.fill_with(Circle::new(led, 2.4), lamp);
    }
}

/// A small padlock centred on `center`: the mark of the locked Master Section.
pub fn lock_icon<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, center: Point) {
    let color = theme.text_muted;
    let body = Rect::new(
        center.x - 4.5,
        center.y - 1.0,
        center.x + 4.5,
        center.y + 5.0,
    );
    c.fill_with(RoundedRect::from_rect(body, 1.2), color);
    let mut shackle = BezPath::new();
    shackle.move_to(pt(center.x - 2.6, center.y - 1.0));
    shackle.line_to(pt(center.x - 2.6, center.y - 3.0));
    shackle.curve_to(
        pt(center.x - 2.6, center.y - 6.2),
        pt(center.x + 2.6, center.y - 6.2),
        pt(center.x + 2.6, center.y - 3.0),
    );
    shackle.line_to(pt(center.x + 2.6, center.y - 1.0));
    c.stroke(&shackle.into(), &round_stroke(1.3), &solid(color));
    c.fill_with(Circle::new(pt(center.x, center.y + 2.0), 0.9), theme.plate);
}

/// The share of the audio time above which a CPU figure turns the warning colour.
pub const CPU_WARN_PERCENT: f32 = 25.0;

/// A CPU load as the plates and strips show it: one decimal below 10 % ("3.2%"), whole percent
/// above.
pub fn cpu_text(percent: f32) -> String {
    let p = percent.max(0.0);
    if p < 9.95 {
        format!("{p:.1}%")
    } else {
        format!("{}%", p.round() as i64)
    }
}

/// The colour of a CPU figure: muted while it is small, the normal text colour from 10 %, the
/// warning colour above [`CPU_WARN_PERCENT`].
pub fn cpu_color(theme: &Theme, percent: f32) -> Color {
    if percent > CPU_WARN_PERCENT {
        theme.warning
    } else if percent >= 10.0 {
        theme.text
    } else {
        theme.text_muted
    }
}

/// The CPU load of a device on its name plate (see [`cpu_text`] and [`cpu_color`]). Unfolded it
/// sits at the bottom right of the plate, beside the fold button; a folded strip shows it past
/// the plate, after the room the output display of a channel takes.
pub fn cpu_readout<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    plate: Rect,
    folded: bool,
    percent: f32,
) {
    let color = cpu_color(theme, percent);
    let text = cpu_text(percent);
    if folded {
        c.text(&TextRun::new(
            text,
            pt(plate.x1 + 320.0, plate.center().y + 3.0),
            8.0,
            color,
        ));
    } else {
        c.text(
            &TextRun::new(text, pt(plate.x1 - 6.0, plate.y1 - 7.0), 8.0, color)
                .align(crate::Align::End),
        );
    }
}

/// The chip of the mixer group a device is in, on its plate: the group's name on a tag in its
/// colour (the neutral tag for a group without one). Unfolded it sits above the output display;
/// a folded strip shows it in the empty panel after the CPU readout.
pub fn group_chip<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    plate: Rect,
    folded: bool,
    name: &str,
    color: Option<[u8; 3]>,
) {
    let size = 6.5;
    let fill = color.map_or(theme.text_muted, |[r, g, b]| Color::from_rgb8(r, g, b));
    let (x, y, room) = if folded {
        (plate.x1 + 352.0, plate.center().y - 6.0, 120.0)
    } else {
        (plate.x0 + 6.0, plate.y1 - 44.0, plate.width() - 12.0)
    };
    let text = crate::paint::fit_label_raw(name, (room - 10.0).max(8.0), size);
    let w = (estimate_width(&text, size) + 10.0).min(room);
    let tag = Rect::new(x, y, x + w, y + 12.0);
    c.fill_with(RoundedRect::from_rect(tag, 3.0), fill);
    c.text(&TextRun::new(text, pt(x + 5.0, y + 8.5), size, theme.on_accent).weight(700));
}

/// The output display of a channel or the master on its name plate: the
/// label in the normal text colour, the warning colour when the output was cabled by hand somewhere odd and
/// the muted colour for "Output: none". A folded strip shows it to the right of its plate.
pub fn output_display<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    plate: Rect,
    folded: bool,
    text: &str,
    warn: bool,
) {
    let color = if warn {
        theme.warning
    } else if text == "Output: none" {
        theme.text_muted
    } else {
        theme.text
    };
    if folded {
        // A folded strip is slim and its plate is full: the label goes in the empty panel to
        // the right of the plate.
        let size = 8.0;
        c.text(&TextRun::new(
            fit_label(text, 300.0, size),
            pt(plate.x1 + 12.0, plate.center().y + 3.0),
            size,
            color,
        ));
    } else {
        let size = 6.0;
        c.text(&TextRun::new(
            fit_label(text, plate.width() - 8.0, size),
            pt(plate.x0 + 6.0, plate.y1 - 24.0),
            size,
            color,
        ));
    }
}

fn section_title<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, s: &Section) {
    if theme.skin.is_some() {
        crate::skin_paint::section_title(c, theme, s);
        return;
    }
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            theme.section_size,
            theme.text_muted,
        )
        .weight(600)
        .spacing(1.0),
    );
    let lx = s.rect.x0 + estimate_width(&s.label, theme.section_size) + 6.0;
    if lx < s.rect.x1 {
        c.stroke_with(
            Line::new(pt(lx, s.rect.y0 + 4.5), pt(s.rect.x1, s.rect.y0 + 4.5)),
            1.0,
            theme.section_line,
        );
    }
}

/// Records one device panel.
pub fn record_panel<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, info: &PanelInfo<'_>) {
    // A skinned front panel has its own theme; the back is always the user's.
    let skinned = info
        .skin
        .filter(|_| info.side == Side::Front)
        .and_then(|skin| {
            let type_id = info.desc?.type_id;
            crate::skin::panel_theme(skin, type_id, info.device.and_then(|d| d.color))
        });
    match &skinned {
        Some((theme, accent)) => record_panel_body(
            c,
            theme,
            &PanelInfo {
                accent: *accent,
                ..*info
            },
        ),
        None => record_panel_body(c, theme, info),
    }
    let theme = skinned.as_ref().map_or(theme, |(t, _)| t);
    // A locked strip is drawn dimmed: still readable, and it does not react.
    if info.lock == Some(true) && !info.folded {
        let plate = plate_rect(info.height, false);
        c.fill_with(
            Rect::new(plate.x1, 0.0, 4000.0, info.height),
            theme.dim.with_alpha(0.3),
        );
    }
}

fn record_panel_body<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, info: &PanelInfo<'_>) {
    ears(c, theme, info.height, info.seed);
    body(c, theme, info.height, info.side, info.accent);
    plate(c, theme, info);
    if info.folded {
        return;
    }
    let Some(desc) = info.desc else {
        c.text(&TextRun::new(
            "Unknown device type",
            pt(autolayout::CONTENT_X.0, info.height / 2.0 + 4.0),
            10.0,
            theme.text_muted,
        ));
        return;
    };
    match info.side {
        Side::Front => {
            let is_master =
                info.device.is_some() && desc.type_id == crate::master_panel::MASTER_TYPE;
            for s in &info.spec.front_sections {
                section_title(c, theme, s);
            }
            let mix_panel = info.device.is_some() && crate::mix_panel::has_mix_top(desc.type_id);
            for pc in &info.spec.front {
                if info.spec.on_back(pc) {
                    continue;
                }
                let p = &desc.params[info.spec.param_index(desc, pc, info.pad)];
                let value = info.device.map_or(p.default, |d| current_value(d, p));
                if desc.type_id == crate::organ_panel::ORGAN_TYPE
                    && crate::organ_panel::is_drawbar_key(p.key)
                {
                    let n = crate::organ_panel::drawbar_index(p.key);
                    let label = crate::organ_panel::organ_label(p.key).unwrap_or(p.name);
                    crate::organ_panel::paint_drawbar(c, theme, pc.rect, n, p, value, label);
                    continue;
                }
                if mix_panel && pc.kind == ControlKind::Fader {
                    // The mix channel's fader is its own horizontal track (drawn with the panel).
                    continue;
                }
                if info.spec.fx.is_some_and(|f| f.stereo.is_some())
                    && crate::stereo_panel::custom_painted(p.key)
                {
                    // The stereo tool paints its big knobs and its solo buttons with its panel.
                    continue;
                }
                if info.spec.fx.is_some_and(|f| f.gain.is_some())
                    && (pc.kind == ControlKind::Fader
                        || crate::gain_panel::hidden(desc, info.device, pc.param))
                {
                    // The gain tool draws its fader with its panel, and its BLEND knob only
                    // while the mode blends.
                    continue;
                }
                if info.spec.fx.is_some_and(|f| f.saturation.is_some())
                    && crate::saturation_panel::own_painted(
                        desc,
                        info.spec.param_index(desc, pc, info.pad),
                    )
                {
                    // The saturation panel draws its big knob and its type switch with the panel.
                    continue;
                }
                if info.spec.fx.is_some_and(|f| f.loudness.is_some())
                    && crate::loudness_panel::custom_painted(p.key)
                {
                    // The loudness meter's history graph is the control of its span choice.
                    continue;
                }
                if info.spec.fx.is_some_and(|f| f.headphone.is_some())
                    && crate::headphone_panel::own_painted(
                        desc,
                        info.spec.param_index(desc, pc, info.pad),
                    )
                {
                    // The headphone panel draws its SIMULATE lamp in the warning colour.
                    continue;
                }
                if info.spec.fx.is_some_and(|f| f.eq.is_some()) {
                    // The EQ paints its choice cells itself (the graph, the shape sketches).
                    if pc.kind != ControlKind::Choice {
                        let label = crate::eq_panel::label(p.key)
                            .map_or_else(|| crate::fx_layout::fx_label(p), str::to_string);
                        control_labelled(c, theme, pc, p, value, info.accent, &label);
                    }
                } else if info.spec.fx.is_some() {
                    let label = crate::fx_layout::fx_label(p);
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else if info.spec.plugin.is_some() {
                    // Plugin panel: the knob is labelled with the plugin's own param name.
                    control_labelled(c, theme, pc, p, value, info.accent, p.name);
                } else if info.spec.container.is_some() {
                    // The macro name sits in its own target below the knob (container panel).
                    control_labelled(c, theme, pc, p, value, info.accent, "");
                } else if info.spec.modsrc.is_some() {
                    let label = crate::modsrc_panel::modsrc_label(p.key)
                        .unwrap_or_else(|| autolayout::control_label(p));
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else if info.spec.wavetable.is_some() {
                    let label = crate::wavetable_panel::wavetable_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string);
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else if info.spec.fm6.is_some() {
                    let label = crate::fm6_panel::fm6_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string);
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else if info.spec.graintable.is_some() {
                    let label = crate::graintable_panel::graintable_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string);
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else if info.spec.fm.is_some() {
                    let label = crate::fm_panel::fm_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string);
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else if desc.type_id == crate::organ_panel::ORGAN_TYPE {
                    let label = crate::organ_panel::organ_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string);
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else if info.spec.granular.is_some() {
                    let label = crate::granular_panel::granular_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string);
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else if info.spec.chord_wheel.is_some() {
                    let label = crate::chord_wheel_panel::wheel_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string);
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else if info.spec.seq.is_some()
                    || info.spec.arp.is_some()
                    || info.spec.drum_gen.is_some()
                {
                    let label = crate::seq_panel::player_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string);
                    control_labelled(c, theme, pc, p, value, info.accent, &label);
                } else {
                    control(c, theme, pc, p, value, info.accent);
                }
            }
            if info.device.is_some() && crate::mix_panel::has_mix_top(desc.type_id) {
                let device = info.device;
                let value = |key: &str| {
                    desc.param_by_key(key)
                        .map_or(0.0, |p| device.map_or(p.default, |d| current_value(d, p)))
                };
                crate::mix_panel::paint_front(c, theme, desc, &value, &info.mix, info.accent);
                if is_master {
                    crate::master_panel::paint_front(
                        c,
                        theme,
                        desc,
                        &value,
                        &info.master,
                        info.accent,
                    );
                }
            }
            if info.device.is_none() {
                interface_front(c, theme, desc, info);
            }
            if let (Some(strip), Some(device)) = (info.spec.samples, info.device) {
                let granular = info.spec.granular.is_some().then_some(&info.grain);
                sample_strip(
                    c,
                    theme,
                    strip,
                    device,
                    info.sampling,
                    info.accent,
                    granular,
                );
            }
            if let Some(drum) = info.spec.drum {
                drum_panel(c, theme, drum, info);
            }
            if let (Some(slicer), Some(device)) = (info.spec.slicer, info.device) {
                slicer_panel(c, theme, slicer, device, info);
            }
            if let (Some(fx), Some(_)) = (info.spec.fx, info.device) {
                crate::fx_paint::fx_visual(c, theme, fx, info);
            }
            if let (Some(seq), Some(device)) = (info.spec.seq, info.device) {
                let pattern = desc
                    .param_by_key("pattern")
                    .map_or(1.0, |p| current_value(device, p));
                crate::seq_panel::paint_panel(
                    c,
                    theme,
                    &seq,
                    device,
                    pattern,
                    &info.player,
                    info.accent,
                );
            }
            if let (Some(panel), Some(device)) = (info.spec.drum_gen, info.device) {
                let pattern = desc
                    .param_by_key("pattern")
                    .map_or(1.0, |p| current_value(device, p));
                crate::drum_gen_panel::paint_panel(
                    c,
                    theme,
                    &panel,
                    device,
                    pattern,
                    &info.player,
                    info.accent,
                );
            }
            if let (Some(panel), Some(device)) = (info.spec.container, info.device) {
                crate::container_panel::paint_panel(
                    c,
                    theme,
                    &panel,
                    device,
                    &info.container,
                    info.accent,
                );
            }
            if let (Some(panel), Some(device)) = (info.spec.plugin, info.device) {
                crate::plugin_panel::paint_panel(
                    c,
                    theme,
                    &panel,
                    device,
                    &info.plugin,
                    info.accent,
                );
            }
            if !info.automated.is_empty() {
                automated_marks(c, theme, desc, info, false);
            }
            if !info.driven.is_empty() {
                driven_tags(c, theme, desc, info, false);
            }
            if bypassed(info) {
                // A bypassed effect: the body is veiled (still usable), the strip stays lit.
                c.fill_with(
                    bypass_veil(info.height),
                    with_alpha(theme.panel_bottom, 0.6),
                );
            }
            if let (Some(panel), Some(device)) = (info.spec.modsrc, info.device) {
                crate::modsrc_panel::paint_panel(
                    c,
                    theme,
                    &panel,
                    device,
                    desc,
                    &info.player,
                    info.accent,
                );
            }
            if let (Some(panel), Some(device)) = (info.spec.wavetable, info.device) {
                crate::wavetable_panel::paint_panel(
                    c,
                    theme,
                    &panel,
                    device,
                    desc,
                    info.accent,
                    info.grain.meters,
                );
            }
            if let (Some(panel), Some(device)) = (info.spec.fm, info.device) {
                crate::fm_panel::paint_panel(c, theme, &panel, device, desc, info.accent);
            }
            if let (Some(panel), Some(device)) = (info.spec.fm6, info.device) {
                crate::fm6_panel::paint_panel(c, theme, &panel, device, desc, info.accent);
            }
            if let (Some(panel), Some(device)) = (info.spec.graintable, info.device) {
                crate::graintable_panel::paint_panel(
                    c,
                    theme,
                    &panel,
                    device,
                    desc,
                    info.accent,
                    &info.grain,
                );
            }
            if let (Some(panel), Some(device)) = (info.spec.granular, info.device) {
                crate::granular_panel::paint_panel(
                    c,
                    theme,
                    &panel,
                    device,
                    desc,
                    info.accent,
                    &info.grain,
                );
            }
            if let (Some(strip), Some(device)) = (info.spec.scale_strip, info.device) {
                let source = crate::scale_strip::source_of(device, desc);
                let text = crate::scale_strip::tag_text(source, info.song_scales);
                let named = source != crate::scale_strip::Source::Own;
                crate::scale_strip::paint_panel(c, theme, &strip, &text, named, info.accent);
            }
            if let (Some(panel), Some(device)) = (info.spec.key_chord, info.device) {
                let song = crate::key_chord_panel::follows_song(device, desc).map(|chord| {
                    if chord {
                        info.song_chord
                    } else {
                        info.song_key
                    }
                });
                crate::key_chord_panel::paint_panel(
                    c,
                    theme,
                    &panel,
                    info.from_clip,
                    song,
                    info.accent,
                );
            }
            if let (Some(panel), Some(device)) = (info.spec.chord_wheel, info.device) {
                crate::chord_wheel_panel::paint_panel(
                    c,
                    theme,
                    &panel,
                    device,
                    desc,
                    &info.player,
                    info.accent,
                );
                if crate::chord_wheel_panel::follows_song(device, desc) {
                    crate::key_chord_panel::paint_song_tag(
                        c,
                        theme,
                        panel.song_tag,
                        info.song_key,
                        info.accent,
                    );
                }
            }
            if let (Some(arp), Some(device)) = (info.spec.arp, info.device) {
                crate::arp_panel::paint_panel(
                    c,
                    theme,
                    &arp,
                    device,
                    desc,
                    &info.player,
                    info.accent,
                );
                if crate::arp_panel::follows_song(device, desc) {
                    crate::key_chord_panel::paint_song_tag(
                        c,
                        theme,
                        arp.song_tag,
                        info.song_chord,
                        info.accent,
                    );
                }
            }
        }
        Side::Back => {
            for s in &info.spec.back_sections {
                section_title(c, theme, s);
            }
            for ps in &info.spec.back {
                let s = &desc.sockets[ps.socket];
                let master_label = (info.device.is_some()
                    && desc.type_id == crate::master_panel::MASTER_TYPE)
                    .then(|| crate::master_panel::socket_label(s.key))
                    .flatten();
                let name = if info.spec.modsrc.is_some() {
                    crate::modsrc_panel::modsrc_socket_label(s.key).unwrap_or(s.name)
                } else if let Some(label) = &master_label {
                    label.as_str()
                } else if info.spec.fx.is_some_and(|f| f.eq.is_some()) {
                    crate::eq_panel::socket_label(s.key).unwrap_or(s.name)
                } else if info.spec.fx.is_some_and(|f| f.stereo.is_some()) {
                    crate::stereo_panel::socket_label(s.key).unwrap_or(s.name)
                } else if info.spec.fx.is_some_and(|f| f.saturation.is_some()) {
                    crate::saturation_panel::socket_label(s.key).unwrap_or(s.name)
                } else if info.spec.fx.is_some_and(|f| f.loudness.is_some()) {
                    crate::loudness_panel::socket_label(s.key).unwrap_or(s.name)
                } else if info.device.is_some() && crate::mix_panel::is_mix_type(desc.type_id) {
                    crate::mix_panel::socket_label(s.key).unwrap_or(s.name)
                } else {
                    s.name
                };
                jack(c, theme, ps, name, s.kind);
                if desc.type_id == crate::interface::INTERFACE_TYPE_ID
                    && info.io.states.get(ps.socket)
                        == Some(&crate::io_panel::IoSocketState::Disabled)
                {
                    jack_off(c, theme, ps);
                }
                if s.direction == atomik_device_sdk::Direction::SummingInput {
                    summing_ring(c, theme, ps.center(), s.kind);
                }
            }
            // Controls placed on the back face (the Character CV trims).
            for pc in info.spec.front.iter().filter(|pc| info.spec.on_back(pc)) {
                let p = &desc.params[pc.param];
                let value = info.device.map_or(p.default, |d| current_value(d, p));
                let label = if info.spec.drum.is_some() {
                    "Trim".to_string()
                } else if info.spec.graintable.is_some() {
                    crate::graintable_panel::graintable_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string)
                } else if info.spec.fm6.is_some() {
                    crate::fm6_panel::fm6_label(p.key)
                        .map_or_else(|| autolayout::control_label(p), str::to_string)
                } else if info.spec.fx.is_some_and(|f| f.eq.is_some()) {
                    crate::eq_panel::label(p.key)
                        .map_or_else(|| crate::fx_layout::fx_label(p), str::to_string)
                } else {
                    crate::fx_layout::fx_label(p)
                };
                control_labelled(c, theme, pc, p, value, info.accent, &label);
            }
            if let Some(fx) = info.spec.fx.filter(|f| f.eq.is_some()) {
                crate::eq_panel::paint_back(c, theme, &fx, info);
            }
            if !info.automated.is_empty() {
                automated_marks(c, theme, desc, info, true);
            }
            if !info.driven.is_empty() {
                driven_tags(c, theme, desc, info, true);
            }
        }
    }
}

/// The veil over the body of a bypassed effect (panel coordinates): everything right of the
/// name strip.
pub fn bypass_veil(height: f64) -> Rect {
    Rect::new(
        PLATE_X.1 + 2.0,
        1.0,
        f64::from(RACK_WIDTH) - EAR,
        height - 1.0,
    )
}

/// The mark of an automated control: a thin cyan ring around it and a small dot at its top-left
/// corner (a lane plays the param, and the control follows the lane while the song plays or is
/// positioned). Cyan is the CV colour: the lane is a control signal over time.
pub(crate) fn automation_mark<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, r: Rect) {
    let color = theme.cable_cv;
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.0), 5.0),
        1.0,
        with_alpha(color, 0.75),
    );
    c.fill_with(Circle::new(pt(r.x0 - 1.0, r.y0 - 1.0), 2.2), color);
}

/// Marks the controls whose param has an automation lane (see [`automation_mark`]).
fn automated_marks<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    desc: &DeviceDescriptor,
    info: &PanelInfo<'_>,
    back: bool,
) {
    for pc in info
        .spec
        .front
        .iter()
        .filter(|pc| info.spec.on_back(pc) == back)
    {
        let p = &desc.params[info.spec.param_index(desc, pc, info.pad)];
        if info.automated.iter().any(|k| k == p.key) {
            automation_mark(c, theme, pc.rect);
        }
    }
}

/// Locks the controls whose param a macro drives: a dim veil and a small `M<n>` tag.
fn driven_tags<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    desc: &DeviceDescriptor,
    info: &PanelInfo<'_>,
    back: bool,
) {
    for pc in info
        .spec
        .front
        .iter()
        .filter(|pc| info.spec.on_back(pc) == back)
    {
        let p = &desc.params[info.spec.param_index(desc, pc, info.pad)];
        let Some((_, m)) = info.driven.iter().find(|(k, _)| k == p.key) else {
            continue;
        };
        let r = pc.rect;
        c.fill_with(
            RoundedRect::from_rect(r, 4.0),
            with_alpha(theme.panel_bottom, 0.55),
        );
        let tag = Rect::new(r.x1 - 20.0, r.y0 - 1.0, r.x1 + 3.0, r.y0 + 9.0);
        c.fill_with(RoundedRect::from_rect(tag, 3.0), info.accent);
        c.text(
            &TextRun::new(
                format!("M{}", u16::from(*m) + 1),
                pt(tag.center().x, tag.center().y + 3.0),
                7.5,
                theme.plate,
            )
            .align(Align::Center)
            .weight(700),
        );
    }
}

/// The two halves of a panel's button row: EDIT on the left, SAMPLE on the right.
pub fn button_halves(b: Rect) -> (Rect, Rect) {
    let mid = (b.x0 + b.x1) / 2.0;
    (
        Rect::new(b.x0, b.y0, mid - 1.0, b.y1),
        Rect::new(mid + 1.0, b.y0, b.x1, b.y1),
    )
}

/// The SAMPLE button beside EDIT: it reads STOP while a sampling runs into the device.
fn sample_button<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, b: Rect, on: bool) {
    edit_button(c, theme, b, if on { "STOP" } else { "SAMPLE" }, true);
}

/// The Edit button of a sample strip (panel coordinates).
pub fn sample_edit_button(strip: Rect) -> Rect {
    Rect::new(strip.x0, strip.y1 - 22.0, strip.x1, strip.y1 - 2.0)
}

/// The sample strip of a sampler panel: a title, an LCD with the zone and sample counts and the
/// Edit button. The whole panel is also the drop target (highlighted by the rack view). A
/// granular sampler's strip (`granular`) names its one sample and its length instead, or the
/// built-in source.
fn sample_strip<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    strip: Rect,
    device: &RackDevice,
    sampling: bool,
    accent: Color,
    granular: Option<&crate::granular_panel::GrainInfo<'_>>,
) {
    let title = Section {
        label: if granular.is_some() {
            "SAMPLE"
        } else {
            "SAMPLES"
        }
        .to_string(),
        rect: Rect::new(strip.x0, strip.y0, strip.x1, strip.y0 + 11.0),
    };
    section_title(c, theme, &title);
    let lcd = Rect::new(strip.x0, strip.y0 + 14.0, strip.x1, strip.y0 + 54.0);
    c.fill_with(RoundedRect::from_rect(lcd, 3.0), theme.lcd);
    c.stroke_with(
        RoundedRect::from_rect(lcd.inset(-0.5), 3.5),
        1.0,
        with_alpha(theme.ink, 0.07),
    );
    crate::skin_paint::frame(c, theme, lcd);
    let n = device.zones.len();
    let samples = device
        .zones
        .iter()
        .map(|z| z.asset.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let (l1, l2) = if let Some(g) = granular {
        crate::granular_panel::strip_lines(g.sample.filter(|_| n > 0))
    } else if n == 0 {
        ("No samples".to_string(), "drop files here".to_string())
    } else {
        (
            format!("{n} {}", if n == 1 { "zone" } else { "zones" }),
            format!(
                "{samples} {}",
                if samples == 1 { "sample" } else { "samples" }
            ),
        )
    };
    let l1_color = if n == 0 && granular.is_none() {
        theme.lcd_dim()
    } else {
        theme.data(0, accent)
    };
    c.text(&TextRun::new(l1, pt(lcd.x0 + 8.0, lcd.y0 + 16.0), 10.5, l1_color).weight(700));
    c.text(&TextRun::new(
        l2,
        pt(lcd.x0 + 8.0, lcd.y0 + 31.0),
        8.5,
        theme.lcd_dim(),
    ));
    let (edit, sample) = button_halves(sample_edit_button(strip));
    edit_button(c, theme, edit, "EDIT", true);
    sample_button(c, theme, sample, sampling);
}

/// A panel button (EDIT of the sample strip and the drum panel, TO CH of the drum panel);
/// drawn dim when disabled.
pub(crate) fn edit_button<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    b: Rect,
    label: &str,
    enabled: bool,
) {
    button_sized(c, theme, b, label, enabled, theme.label_size + 1.0, 1.0);
}

/// The face of a push button or of a toggle, under its lettering or its lamp.
pub(crate) fn button_face<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, b: Rect) {
    if let Some(face) = theme.skin.and_then(|s| s.button) {
        crate::skin_paint::hook(c, |l| face(l, theme, b));
        return;
    }
    c.fill_with(
        RoundedRect::from_rect(b + Vec2::new(0.0, 1.0), 3.0),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(
        RoundedRect::from_rect(b, 3.0),
        vgrad(
            b.y0,
            b.y1,
            mix(theme.button, Color::WHITE, 0.08),
            theme.button,
        ),
    );
}

/// [`edit_button`] with its own text size and letter spacing (narrow buttons).
pub(crate) fn button_sized<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    b: Rect,
    label: &str,
    enabled: bool,
    size: f32,
    spacing: f32,
) {
    let dim = if enabled { 1.0 } else { 0.4 };
    button_face(c, theme, b);
    c.text(
        &TextRun::new(
            label,
            pt(b.center().x, b.center().y + 3.5),
            size,
            with_alpha(theme.skin.map_or(theme.text, |s| s.button_text), dim),
        )
        .align(Align::Center)
        .weight(700)
        // The wider printed face leaves no room for the letter spacing.
        .spacing(if theme.skin.is_some() { 0.0 } else { spacing }),
    );
}

/// The drum panel's extras: the 4x4 pad grid (selected pad highlighted, empty pads dimmed),
/// the readout of the selected pad and the Edit button.
fn drum_panel<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    drum: autolayout::DrumPanel,
    info: &PanelInfo<'_>,
) {
    section_title(
        c,
        theme,
        &Section {
            label: format!("PAD {}", info.pad),
            rect: drum.pad_title,
        },
    );
    for pad in 1..=16u8 {
        let r = autolayout::drum_pad_rect(drum.pads, pad);
        let name = info
            .pad_names
            .get(usize::from(pad - 1))
            .map_or("", String::as_str);
        let loaded = !name.is_empty();
        let selected = pad == info.pad;
        let face = match (selected, loaded) {
            (true, true) => mix(theme.button, info.accent, 0.6),
            (true, false) => mix(theme.lcd, info.accent, 0.2),
            (false, true) => mix(theme.button, info.accent, 0.42),
            (false, false) => with_alpha(theme.lcd, 0.8),
        };
        // A pad the engine just played is lit, fading out (the app feeds the hits).
        let lit = info
            .fx_meters
            .get(usize::from(pad - 1))
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        if theme.skin.is_some() {
            crate::skin_paint::drum_pad(c, theme, r, pad, name, selected, lit);
            continue;
        }
        let face = mix(face, theme.highlight, 0.75 * lit);
        let rr = RoundedRect::from_rect(r, 4.0);
        c.fill_with(rr, face);
        c.stroke_with(
            RoundedRect::from_rect(r.inset(-0.5), 4.5),
            if selected || lit > 0.05 { 2.0 } else { 1.0 },
            if lit > 0.05 {
                mix(theme.bevel_dark, theme.highlight, lit)
            } else if selected {
                info.accent
            } else {
                theme.bevel_dark
            },
        );
        let dim = if loaded { 1.0 } else { 0.45 };
        c.text(
            &TextRun::new(
                pad.to_string(),
                pt(r.x0 + 5.0, r.y0 + 11.0),
                PAD_NUMBER_SIZE,
                if loaded { theme.text } else { theme.text_muted }.with_alpha(dim * 0.8),
            )
            .weight(700),
        );
        if loaded {
            // The sample's file name, on up to two lines, centred in the lit pad.
            let lines = wrap_pad_name(name, r.width() - 8.0, PAD_NAME_SIZE);
            let first = r.center().y + 4.0 - (lines.len() as f64 - 1.0) * 7.0;
            for (n, line) in lines.into_iter().enumerate() {
                c.text(
                    &TextRun::new(
                        line,
                        pt(r.center().x, first + n as f64 * 14.0),
                        PAD_NAME_SIZE,
                        theme.text,
                    )
                    .align(Align::Center)
                    .weight(600),
                );
            }
        } else {
            c.text(
                &TextRun::new(
                    "empty",
                    pt(r.center().x, r.center().y + 4.0),
                    9.0,
                    theme.text_muted.with_alpha(0.4),
                )
                .align(Align::Center),
            );
        }
    }
    let lcd = drum.info;
    c.fill_with(RoundedRect::from_rect(lcd, 3.0), theme.lcd);
    c.stroke_with(
        RoundedRect::from_rect(lcd.inset(-0.5), 3.5),
        1.0,
        with_alpha(theme.ink, 0.07),
    );
    if theme
        .skin
        .is_some_and(|s| matches!(s.windows, crate::skin::Windows::Custom(_)))
    {
        crate::skin_paint::frame(c, theme, lcd);
    }
    let key = atomik_model::pad_key(info.pad);
    c.text(
        &TextRun::new(
            format!("PAD {}  ·  {}", info.pad, crate::zone_edit::note_name(key)),
            pt(lcd.x0 + 8.0, lcd.y0 + 18.0),
            11.0,
            theme.lcd_ink(info.accent),
        )
        .weight(700),
    );
    let name = info
        .pad_names
        .get(usize::from(info.pad - 1))
        .filter(|n| !n.is_empty());
    c.text(&TextRun::new(
        name.map_or_else(
            || "empty: drop a sample here".to_string(),
            |n| fit_label(n, lcd.width() - 16.0, 10.0),
        ),
        pt(lcd.x0 + 8.0, lcd.y0 + 36.0),
        10.0,
        theme.lcd_dim(),
    ));
    let (edit, sample) = button_halves(drum.edit);
    edit_button(c, theme, edit, "EDIT", true);
    sample_button(c, theme, sample, info.sampling);
    edit_button(c, theme, drum.to_channel, "TO CH", !info.pad_cabled);
}

/// The loop slicer panel's extras: the overview strip (slice count and boundaries), the
/// sensitivity knob and the SLICE, TO TRACK and EDIT buttons (the first two are dim without a
/// loop).
fn slicer_panel<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    panel: autolayout::SlicerPanel,
    device: &RackDevice,
    info: &PanelInfo<'_>,
) {
    let keys =
        atomik_model::SLICE_KEY_BASE..atomik_model::SLICE_KEY_BASE + atomik_model::MAX_SLICES as u8;
    let mut slices: Vec<&atomik_model::ZoneDoc> = device
        .zones
        .iter()
        .filter(|z| z.key_lo == z.key_hi && keys.contains(&z.key_lo))
        .collect();
    slices.sort_by_key(|z| z.key_lo);
    let lcd = panel.strip;
    c.fill_with(RoundedRect::from_rect(lcd, 3.0), theme.lcd);
    c.stroke_with(
        RoundedRect::from_rect(lcd.inset(-0.5), 3.5),
        1.0,
        with_alpha(theme.ink, 0.07),
    );
    crate::skin_paint::frame(c, theme, lcd);
    let data = theme.data(0, info.accent);
    let total = slices.iter().map(|z| z.end).max().unwrap_or(0);
    if slices.is_empty() || total == 0 {
        c.text(
            &TextRun::new(
                "No loop",
                pt(lcd.x0 + 8.0, lcd.y0 + 16.0),
                10.5,
                theme.lcd_dim(),
            )
            .weight(700),
        );
        c.text(&TextRun::new(
            "drop a loop here",
            pt(lcd.x0 + 8.0, lcd.y0 + 31.0),
            8.5,
            theme.lcd_dim(),
        ));
    } else {
        let n = slices.len();
        c.text(
            &TextRun::new(
                format!("{n} {}", if n == 1 { "slice" } else { "slices" }),
                pt(lcd.x0 + 8.0, lcd.y0 + 16.0),
                10.5,
                data,
            )
            .weight(700),
        );
        let bar = Rect::new(lcd.x0 + 8.0, lcd.y0 + 24.0, lcd.x1 - 8.0, lcd.y1 - 6.0);
        c.fill_with(bar, mix(theme.lcd, data, 0.12));
        let x_of = |f: u64| bar.x0 + f as f64 / total as f64 * bar.width();
        for z in &slices {
            if z.reverse {
                c.fill_with(
                    Rect::new(x_of(z.start), bar.y0, x_of(z.end), bar.y1),
                    with_alpha(data, 0.35),
                );
            }
            let x = x_of(z.start).round() + 0.5;
            c.stroke_with(Line::new(pt(x, bar.y0), pt(x, bar.y1)), 1.0, data);
        }
    }
    let n = f64::from(info.sensitivity) / 100.0;
    knob(
        c,
        theme,
        autolayout::slicer_sens_knob(panel.sens),
        n,
        false,
        info.accent,
    );
    c.text(
        &TextRun::new(
            format!("SENS {}%", info.sensitivity),
            pt(panel.sens.center().x, panel.sens.y0 + 52.0),
            theme.label_size,
            theme.text_muted,
        )
        .align(Align::Center)
        .weight(600),
    );
    let loaded = !slices.is_empty();
    edit_button(c, theme, panel.slice, "SLICE", loaded);
    edit_button(c, theme, panel.to_track, "TO TRACK", loaded);
    let (edit, sample) = button_halves(panel.edit);
    edit_button(c, theme, edit, "EDIT", true);
    sample_button(c, theme, sample, info.sampling);
}

fn interface_front<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    desc: &DeviceDescriptor,
    info: &PanelInfo<'_>,
) {
    if desc.type_id == crate::interface::INTERFACE_TYPE_ID {
        crate::io_panel::paint_front(c, theme, desc, &info.io);
        crate::io_panel::paint_focus(c, theme, info.height, info.io.focus, info.accent);
        return;
    }
    let y = info.height / 2.0;
    let x0 = autolayout::CONTENT_X.0;
    c.text(
        &TextRun::new(
            "OUTPUTS",
            pt(x0, y - 12.0),
            theme.section_size,
            theme.text_muted,
        )
        .weight(600)
        .spacing(1.0),
    );
    for (i, s) in desc.sockets.iter().enumerate() {
        let cx = x0 + 10.0 + i as f64 * 34.0;
        c.fill_with(
            RoundedRect::new(cx - 9.0, y - 4.0, cx + 9.0, y + 8.0, 2.0),
            theme.lcd,
        );
        c.fill_with(Circle::new(pt(cx, y + 2.0), 2.4), info.accent);
        c.text(
            &TextRun::new(
                s.name.trim_start_matches("Output "),
                pt(cx, y + 22.0),
                theme.label_size,
                theme.text_muted,
            )
            .align(Align::Center),
        );
    }
}

/// Normalized position and whether the param is bipolar (arc from the centre).
fn norm_of(p: &ParamDescriptor, value: f32) -> (f64, bool) {
    let bipolar = p.min < 0.0 && p.max > 0.0 && matches!(p.taper, Taper::Linear);
    (f64::from(p.to_normalized(value)), bipolar)
}

/// Draws one control in its cell.
pub fn control<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    pc: &PlacedControl,
    p: &ParamDescriptor,
    value: f32,
    accent: Color,
) {
    control_labelled(
        c,
        theme,
        pc,
        p,
        value,
        accent,
        &autolayout::control_label(p),
    );
}

/// A control's label, centred at `at` under a cell of `width`. The printed lettering of a skin is
/// bold, and how wide bold runs differs per platform font, so it is fitted to its cell (and never
/// touches its neighbour's label). The standard panel's label is drawn as it is.
pub(crate) fn label_run(theme: &Theme, label: String, at: Point, width: f64) -> TextRun {
    let run = TextRun::new(label, at, theme.label_size, theme.text_muted)
        .weight(theme.label_weight())
        .align(Align::Center);
    if theme.skin.is_some() {
        run.fit(width + LABEL_OVERHANG)
    } else {
        run
    }
}

/// How much wider than its cell a skinned label may be drawn: less than the gap between two cells, so
/// neighbours keep apart.
const LABEL_OVERHANG: f64 = autolayout::COL_GAP - 1.0;

/// Like [`control`] with an explicit label text.
pub fn control_labelled<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    pc: &PlacedControl,
    p: &ParamDescriptor,
    value: f32,
    accent: Color,
    text: &str,
) {
    let r = pc.rect;
    let cx = r.center().x;
    let label = fit_label(text, r.width() + 6.0, theme.label_size);
    match pc.kind {
        ControlKind::Knob => {
            let (n, bipolar) = norm_of(p, value);
            knob(c, theme, pt(cx, r.y0 + KNOB_DY), n, bipolar, accent);
            c.text(&label_run(theme, label, pt(cx, r.y0 + 52.0), r.width()));
        }
        ControlKind::Fader => {
            let (n, _) = norm_of(p, value);
            fader(c, theme, r, n, accent);
            c.text(&label_run(theme, label, pt(cx, r.y1 - 4.0), r.width()));
        }
        ControlKind::Toggle => {
            let on = value >= (p.min + p.max) / 2.0;
            let b = Rect::new(cx - 15.0, r.y0 + 2.0, cx + 15.0, r.y0 + 15.0);
            // A lamp on the black button must be bright whatever the printed accent.
            let accent = theme.lcd_ink(accent);
            button_face(c, theme, b);
            let led = pt(cx, b.center().y);
            if on {
                c.fill_with(Circle::new(led, 6.0), with_alpha(accent, 0.25));
                c.fill_with(Circle::new(led, 2.6), mix(accent, Color::WHITE, 0.25));
            } else {
                c.fill_with(Circle::new(led, 2.6), theme.led_off);
            }
            c.text(&label_run(theme, label, pt(cx, r.y0 + 25.0), r.width()));
        }
        ControlKind::Choice | ControlKind::Display => {
            // A cell wider than the usual 62 widens the display (the guitar amp's setup names).
            let half = (r.width() / 2.0 - 3.0).max(28.0);
            let lcd = Rect::new(cx - half, r.y0 + 3.0, cx + half, r.y0 + 19.0);
            c.fill_with(RoundedRect::from_rect(lcd, 3.0), theme.lcd);
            c.stroke_with(
                RoundedRect::from_rect(lcd.inset(-0.5), 3.5),
                1.0,
                with_alpha(theme.ink, 0.07),
            );
            if let Some(style) = theme.skin {
                crate::skin_paint::window(c, theme, style, lcd);
            }
            let (text, text_size) = fit_label_shrink(
                c,
                &crate::i18n::tr(&format_value(p, value)),
                lcd.width() - 14.0,
                8.5,
                6.5,
                600,
            );
            c.text(
                &TextRun::new(
                    text,
                    pt(cx, lcd.y0 + 11.5),
                    text_size,
                    theme.lcd_ink(mix(accent, Color::WHITE, 0.3)),
                )
                .weight(600)
                .align(Align::Center),
            );
            if pc.kind == ControlKind::Choice && crate::master_panel::is_pick_list(p) {
                // A long choice opens a list: one caret instead of the two arrows.
                let (x, y) = (lcd.x1 - 7.0, lcd.center().y);
                let mut t = BezPath::new();
                t.move_to(pt(x - 2.8, y - 1.6));
                t.line_to(pt(x + 2.8, y - 1.6));
                t.line_to(pt(x, y + 2.0));
                t.close_path();
                c.fill_with(t, theme.lcd_dim());
            } else if pc.kind == ControlKind::Choice {
                for (x, dir) in [(lcd.x0 + 5.0, -1.0), (lcd.x1 - 5.0, 1.0)] {
                    let mut t = BezPath::new();
                    let y = lcd.center().y;
                    t.move_to(pt(x + 1.6 * dir, y));
                    t.line_to(pt(x - 1.6 * dir, y - 2.6));
                    t.line_to(pt(x - 1.6 * dir, y + 2.6));
                    t.close_path();
                    c.fill_with(t, theme.lcd_dim());
                }
            }
            c.text(&label_run(theme, label, pt(cx, r.y0 + 31.0), r.width()));
        }
    }
}

/// A knob at `center` showing normalized value `n`.
pub fn knob<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    if theme.skin.is_some() {
        crate::skin_paint::knob(c, theme, center, n, bipolar, accent);
        return;
    }
    c.stroke(
        &arc_path(center, KNOB_RING_R, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.6),
        &solid(theme.knob_track),
    );
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    if b - a > 1e-4 {
        c.stroke(
            &arc_path(
                center,
                KNOB_RING_R,
                KNOB_START + a * KNOB_SWEEP,
                (b - a) * KNOB_SWEEP,
            )
            .into(),
            &round_stroke(2.6),
            &solid(accent),
        );
    }
    c.fill_with(
        Circle::new(center + Vec2::new(0.0, 2.0), KNOB_R + 0.5),
        with_alpha(Color::BLACK, 0.55),
    );
    c.fill_with(
        Circle::new(center, KNOB_R),
        vgrad(
            center.y - KNOB_R,
            center.y + KNOB_R,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    c.fill_with(
        Circle::new(center, KNOB_R - 2.4),
        vgrad(
            center.y - KNOB_R,
            center.y + KNOB_R,
            mix(theme.knob_bottom, theme.knob_top, 0.35),
            mix(theme.knob_top, Color::WHITE, 0.04),
        ),
    );
    c.stroke_with(
        Circle::new(center, KNOB_R - 0.5),
        1.0,
        with_alpha(theme.ink, 0.07),
    );
    let angle = KNOB_START + n * KNOB_SWEEP;
    let dir = Vec2::new(angle.cos(), angle.sin());
    c.stroke(
        &Line::new(center + dir * 3.0, center + dir * (KNOB_R - 2.0)).into(),
        &round_stroke(2.0),
        &solid(theme.knob_pointer),
    );
}

/// Fader slot geometry for a cell: (x, top, bottom) of the travel.
pub fn fader_travel(r: Rect) -> (f64, f64, f64) {
    (r.center().x, r.y0 + 7.0, r.y1 - 19.0)
}

fn fader<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, r: Rect, n: f64, accent: Color) {
    let (x, top, bottom) = fader_travel(r);
    if theme.skin.is_some() {
        crate::skin_paint::fader(c, theme, r, n, accent);
        return;
    }
    let steps = 8;
    for i in 0..=steps {
        let y = top + (bottom - top) * f64::from(i) / f64::from(steps);
        let w = if i % 4 == 0 { 5.0 } else { 3.0 };
        c.stroke_with(
            Line::new(pt(x - 9.0 - w, y), pt(x - 9.0, y)),
            1.0,
            with_alpha(theme.text_muted, 0.5),
        );
    }
    c.fill_with(
        RoundedRect::new(x - 2.5, top - 2.0, x + 2.5, bottom + 2.0, 2.5),
        theme.knob_track,
    );
    let y = bottom - (bottom - top) * n;
    c.stroke(
        &Line::new(pt(x, bottom), pt(x, y)).into(),
        &round_stroke(2.0),
        &solid(accent),
    );
    let cap = Rect::new(x - 10.0, y - 5.5, x + 10.0, y + 5.5);
    c.fill_with(
        RoundedRect::from_rect(cap + Vec2::new(0.0, 1.5), 2.0),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(
        RoundedRect::from_rect(cap, 2.0),
        vgrad(cap.y0, cap.y1, theme.knob_top, theme.knob_bottom),
    );
    c.stroke_with(
        Line::new(pt(cap.x0 + 3.0, y), pt(cap.x1 - 3.0, y)),
        1.2,
        theme.knob_pointer,
    );
}

/// Ring colour of a jack.
pub fn kind_color(theme: &Theme, kind: SocketKind) -> Color {
    theme.cable_color(kind)
}

/// Draws a jack in its cell.
pub fn jack<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    ps: &PlacedSocket,
    name: &str,
    kind: SocketKind,
) {
    let center = ps.center();
    let mut nut = BezPath::new();
    for i in 0..6 {
        let a = f64::from(i) * PI / 3.0 + PI / 6.0;
        let p = center + Vec2::new(a.cos(), a.sin()) * JACK_R;
        if i == 0 {
            nut.move_to(p);
        } else {
            nut.line_to(p);
        }
    }
    nut.close_path();
    c.fill_with(
        Circle::new(center + Vec2::new(0.0, 1.5), JACK_R),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(
        nut,
        Brush::Gradient(
            Gradient::new_linear(center - Vec2::new(6.0, 9.0), center + Vec2::new(6.0, 9.0))
                .with_stops([theme.jack_light, theme.jack_dark]),
        ),
    );
    c.stroke_with(Circle::new(center, 6.6), 2.2, kind_color(theme, kind));
    c.fill_with(Circle::new(center, 4.4), theme.jack_hole);
    c.stroke(
        &arc_path(center, 3.2, 1.1 * PI, 0.5 * PI).into(),
        &Stroke::new(0.8),
        &solid(with_alpha(theme.ink, 0.18)),
    );
    let label = fit_label(name, ps.rect.width() + 4.0, 7.5);
    c.text(
        &TextRun::new(
            label,
            pt(center.x, ps.rect.y0 + JACK_DY + 22.0),
            7.5,
            theme.text_muted,
        )
        .align(Align::Center),
    );
}

/// The mark of an interface jack whose channel the project switched off: the jack dimmed and the
/// word "off" on it. A cable can still be plugged in; its signal is not sent.
pub fn jack_off<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, ps: &PlacedSocket) {
    let center = ps.center();
    c.fill_with(
        Circle::new(center, JACK_R + 1.0),
        with_alpha(theme.jack_hole, 0.72),
    );
    c.text(
        &TextRun::new(
            crate::i18n::tr("off"),
            pt(center.x, center.y + 2.5),
            7.0,
            theme.text_muted,
        )
        .align(Align::Center)
        .weight(700),
    );
}

/// The extra ring that marks a summing (bus) input: a dashed circle outside the nut, in the
/// socket kind's colour, so it reads as "accepts many cables".
pub fn summing_ring<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, center: Point, kind: SocketKind) {
    let dashes = 12;
    let step = 2.0 * PI / f64::from(dashes);
    for i in 0..dashes {
        c.stroke(
            &arc_path(center, JACK_R + 3.0, f64::from(i) * step, step * 0.55).into(),
            &round_stroke(1.4),
            &solid(with_alpha(kind_color(theme, kind), 0.85)),
        );
    }
}

// ------------------------------------------------------------------ overlays

/// How a cable is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableLook {
    /// Normal.
    Normal,
    /// Hovered.
    Hovered,
    /// Being dragged.
    Dragging,
}

/// Draws a cable with shadow, glossy highlight and plugs.
pub fn cable<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    curve: CubicBez,
    color: Color,
    look: CableLook,
    plug_end: bool,
) {
    let shadow = Affine::translate((3.0, 6.0));
    let shadow_curve = CubicBez::new(
        shadow * curve.p0,
        shadow * curve.p1,
        shadow * curve.p2,
        shadow * curve.p3,
    );
    let width = if look == CableLook::Hovered { 6.0 } else { 4.6 };
    c.stroke(
        &Geom::Cubic(shadow_curve),
        &round_stroke(width + 1.0),
        &solid(theme.cable_shadow),
    );
    if look == CableLook::Hovered {
        c.stroke(
            &Geom::Cubic(curve),
            &round_stroke(width + 7.0),
            &solid(with_alpha(theme.highlight, 0.25)),
        );
    }
    let body = if look == CableLook::Dragging {
        with_alpha(color, 0.85)
    } else {
        color
    };
    c.stroke(&Geom::Cubic(curve), &round_stroke(width), &solid(body));
    let gloss = Affine::translate((-0.9, -0.9));
    c.stroke(
        &Geom::Cubic(CubicBez::new(
            gloss * curve.p0,
            gloss * curve.p1,
            gloss * curve.p2,
            gloss * curve.p3,
        )),
        &round_stroke(1.2),
        &solid(with_alpha(mix(color, Color::WHITE, 0.6), 0.55)),
    );
    let ends: &[Point] = if plug_end {
        &[curve.p0, curve.p3]
    } else {
        &[curve.p0]
    };
    for &p in ends {
        c.fill_with(
            Circle::new(p, 6.2),
            mix(theme.jack_hole, Color::WHITE, 0.12),
        );
        c.stroke_with(Circle::new(p, 5.0), 2.0, color);
        c.fill_with(Circle::new(p, 2.2), mix(color, Color::WHITE, 0.3));
    }
}

/// Number of brightness steps of a CV activity indicator (0 = off).
pub const CV_ACTIVITY_STEPS: u8 = 8;

fn activity_level(step: u8) -> f32 {
    f32::from(step.min(CV_ACTIVITY_STEPS)) / f32::from(CV_ACTIVITY_STEPS)
}

/// A glow on a cable that carries CV signal: `step` is 1..=[`CV_ACTIVITY_STEPS`].
pub fn cable_activity<C: Canvas + ?Sized>(c: &mut C, curve: CubicBez, color: Color, step: u8) {
    let level = activity_level(step);
    c.stroke(
        &Geom::Cubic(curve),
        &round_stroke(3.0 + 5.0 * f64::from(level)),
        &solid(with_alpha(
            mix(color, Color::WHITE, 0.5),
            0.12 + 0.45 * level,
        )),
    );
}

/// A small lit disc behind a jack that carries CV signal: `step` is 1..=[`CV_ACTIVITY_STEPS`].
pub fn jack_activity<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    center: Point,
    kind: SocketKind,
    step: u8,
) {
    let level = activity_level(step);
    let color = mix(kind_color(theme, kind), Color::WHITE, 0.4);
    c.fill_with(
        Circle::new(center, JACK_R + 2.0 + 2.0 * f64::from(level)),
        with_alpha(color, 0.15 + 0.5 * level),
    );
}

/// The warning dot on a cable that arrives early: an amber disc with a dark exclamation mark at
/// the middle of the curve.
pub fn early_cable_dot<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, curve: CubicBez) {
    let at = vello::kurbo::ParamCurve::eval(&curve, 0.5);
    c.fill_with(Circle::new(at, 7.5), with_alpha(theme.cable_shadow, 0.8));
    c.fill_with(Circle::new(at, 5.5), theme.warning);
    c.fill_with(
        RoundedRect::new(at.x - 0.8, at.y - 3.2, at.x + 0.8, at.y + 0.6, 0.8),
        theme.cable_shadow,
    );
    c.fill_with(
        Circle::new(Point::new(at.x, at.y + 2.4), 0.9),
        theme.cable_shadow,
    );
}

/// Socket overlay ring states used while dragging or hovering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ring {
    /// Bright ring.
    Highlight,
    /// Strong ring (drop target / source).
    Strong,
    /// Dimmed.
    Dim,
}

/// Draws a ring or dimming disc over a jack.
pub fn socket_ring<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, center: Point, ring: Ring) {
    match ring {
        Ring::Highlight => {
            c.stroke_with(
                Circle::new(center, JACK_R + 3.0),
                1.6,
                with_alpha(theme.highlight, 0.8),
            );
        }
        Ring::Strong => {
            c.fill_with(
                Circle::new(center, JACK_R + 6.0),
                with_alpha(theme.highlight, 0.18),
            );
            c.stroke_with(Circle::new(center, JACK_R + 3.0), 2.4, theme.highlight);
        }
        Ring::Dim => {
            c.fill_with(Circle::new(center, JACK_R + 1.5), theme.dim);
        }
    }
}

/// A tooltip box with `text` near `at` (logical view coordinates).
pub fn tooltip<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, at: Point, text: &str) {
    let w = estimate_width(text, 10.0) + 14.0;
    let r = Rect::new(at.x + 14.0, at.y - 30.0, at.x + 14.0 + w, at.y - 10.0);
    c.fill_with(RoundedRect::from_rect(r, 4.0), theme.tooltip_bg);
    c.stroke_with(
        RoundedRect::from_rect(r, 4.0),
        1.0,
        with_alpha(theme.ink, 0.1),
    );
    c.text(&TextRun::new(text, pt(r.x0 + 7.0, r.y1 - 6.5), 10.0, theme.text).weight(600));
}

/// What a message the app shows (a toast, the toolbar notice of the mixer) says: news that went
/// well, or a refusal or a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoticeKind {
    /// Something happened ("Created Reverb on insert 1"): drawn in a neutral style.
    Info,
    /// Something was refused or failed: drawn in the error colours. The default, so a message
    /// that was never classified stays red.
    #[default]
    Error,
}

/// The colours of a notice: the fill and the text on it.
pub fn notice_colors(theme: &Theme, kind: NoticeKind) -> (Color, Color) {
    match kind {
        NoticeKind::Info => (theme.tooltip_bg, theme.text),
        NoticeKind::Error => (theme.error_bg, theme.on_error),
    }
}

/// A toast centred at the bottom of a `width` × `height` view: red for an error, neutral for
/// news. A message wider than the view is cut at its end (with a closing `.`), never at both
/// ends.
pub fn toast<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    width: f64,
    height: f64,
    text: &str,
    kind: NoticeKind,
) {
    let room = (width - 28.0 - 24.0).max(40.0);
    let text = fit_label_weight_raw(c, text, room, 11.0, 600);
    let w = measure_raw(c, &text, 11.0, 600) + 28.0;
    let r = Rect::new(
        (width - w) / 2.0,
        height - 52.0,
        (width + w) / 2.0,
        height - 22.0,
    );
    let (fill, ink) = notice_colors(theme, kind);
    c.fill_with(RoundedRect::from_rect(r, 6.0), fill);
    if kind == NoticeKind::Info {
        c.stroke_with(
            RoundedRect::from_rect(r, 6.0),
            1.0,
            with_alpha(theme.ink, 0.15),
        );
    }
    c.text(
        &TextRun::verbatim(&text, pt(r.center().x, r.y1 - 10.5), 11.0, ink)
            .weight(600)
            .align(Align::Center),
    );
}

/// Seed for per-device variation.
pub fn seed_of(key: &str) -> u64 {
    fnv1a(key.as_bytes())
}

/// Shape helper used by overlays.
pub fn outline<C: Canvas + ?Sized>(c: &mut C, rect: Rect, radius: f64, width: f64, color: Color) {
    c.stroke(
        &RoundedRect::from_rect(rect, radius).into(),
        &Stroke::new(width),
        &solid(color),
    );
}

/// Fills a rectangle.
pub fn fill_rect<C: Canvas + ?Sized>(c: &mut C, rect: Rect, color: Color) {
    c.fill(&rect.into(), &solid(color));
}

/// Bounding box helper.
pub fn bbox(shape: &impl Shape) -> Rect {
    shape.bounding_box()
}

#[cfg(test)]
mod hairline_tests {
    use super::snap_hairline;

    #[test]
    fn a_hairline_sits_in_the_middle_of_a_physical_pixel_at_fractional_scales() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for i in 0..400 {
                let v = f64::from(i) * 0.137;
                let phys = snap_hairline(v, scale) * scale;
                assert!(
                    (phys - phys.floor() - 0.5).abs() < 1e-9,
                    "{v} at {scale} lands at {phys}"
                );
                assert!(
                    (snap_hairline(v, scale) - v).abs() <= 1.0 / scale,
                    "{v} at {scale} moved too far"
                );
            }
        }
    }

    #[test]
    fn at_scale_one_it_is_round_plus_half() {
        assert_eq!(snap_hairline(10.4, 1.0), 10.5);
        assert_eq!(snap_hairline(10.6, 1.0), 11.5);
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;
    use crate::display_list::DisplayList;

    #[test]
    fn a_readout_shrinks_before_it_is_cut() {
        let mut c = DisplayList::new();
        // 17 characters measure 17 * size * 0.58 on the test canvas.
        let (text, size) = fit_label_shrink(&mut c, "four on the floor", 62.0, 8.5, 6.0, 600);
        assert_eq!(text, "four on the floor");
        assert!((6.0..8.5).contains(&size), "{size}");
        let (cut, size) = fit_label_shrink(&mut c, "four on the floor", 30.0, 8.5, 6.0, 600);
        assert_eq!(size, 6.0);
        assert!(cut.ends_with('.') && cut.len() < "four on the floor".len());
        let (same, size) = fit_label_shrink(&mut c, "Saw", 62.0, 8.5, 6.0, 600);
        assert_eq!((same.as_str(), size), ("Saw", 8.5));
    }

    #[test]
    fn a_description_wraps_at_words_and_never_ends_in_half_a_word() {
        // 8 px: 4.48 px a character, 100 px is 22 characters.
        let two = wrap_words("16 pads for drum kits and one-shot samples", 100.0, 8.0, 2);
        assert_eq!(two, ["16 pads for drum kits", "and one-shot samples"]);
        let cut = wrap_words("16 pads for drum kits and one-shot samples", 100.0, 8.0, 1);
        assert_eq!(cut, ["16 pads for drum kits\u{2026}"]);
        let tiny = wrap_words("A cloud of tiny grains played as a swarm", 60.0, 8.0, 2);
        assert_eq!(tiny.len(), 2);
        assert!(tiny[1].ends_with('\u{2026}'), "{tiny:?}");
        for line in &tiny {
            assert!(line.chars().count() <= 13, "{line}");
        }
        assert_eq!(wrap_words("Short", 100.0, 8.0, 2), ["Short"]);
        assert!(wrap_words("", 100.0, 8.0, 2).is_empty());
    }
}

#[cfg(test)]
mod toast_tests {
    use super::*;
    use crate::display_list::DisplayList;

    #[test]
    fn a_long_message_is_cut_at_its_end_and_stays_inside_the_view() {
        let theme = Theme::default();
        let long = "The patch folder does not exist yet: save a patch first, and then try loading one \
                    from it again, because there is nothing to browse in a folder that is not there";
        let mut list = DisplayList::new();
        toast(&mut list, &theme, 400.0, 300.0, long, NoticeKind::Error);
        let texts = list.texts();
        assert_eq!(texts.len(), 1);
        let shown = texts[0];
        assert!(shown.starts_with("The patch folder"), "{shown}");
        assert!(shown.ends_with('.') && shown.len() < long.len(), "{shown}");
        let w = estimate_width(shown, 11.0) + 28.0;
        assert!(w <= 400.0, "{w} wide in a view 400 wide");
    }

    #[test]
    fn news_is_drawn_neutral_and_an_error_red() {
        let theme = Theme::default();
        assert_eq!(
            notice_colors(&theme, NoticeKind::Error),
            (theme.error_bg, theme.on_error)
        );
        assert_eq!(
            notice_colors(&theme, NoticeKind::Info),
            (theme.tooltip_bg, theme.text)
        );
        assert_eq!(NoticeKind::default(), NoticeKind::Error);
    }
}

#[cfg(test)]
mod rename_field_tests {
    use super::*;
    use crate::display_list::{DisplayList, Op};
    use crate::skin::tests::{contrast, skinned_themes};
    use crate::text_field::TextField;

    #[test]
    fn a_name_is_typed_in_the_display_colour_of_a_skin() {
        for (id, theme, accent) in skinned_themes() {
            let mut list = DisplayList::new();
            let field = TextField::new("Lead", 32, false);
            let rect = Rect::new(20.0, 6.0, 100.0, 24.0);
            name_field(&mut list, &theme, rect, &field, accent, 9.0);
            let inks: Vec<Color> = list
                .ops()
                .iter()
                .filter_map(|op| match op {
                    Op::Text(t) => Some(t.color),
                    _ => None,
                })
                .collect();
            assert!(!inks.is_empty(), "{id}");
            for ink in inks {
                assert!(contrast(ink, theme.lcd) >= 4.5, "{id}");
            }
        }
    }
}
