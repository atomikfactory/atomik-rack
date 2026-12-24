//! The organ's rack panel: the drawbars of the upper manual, the lower manual and the pedal drawn
//! as real drawbars, the other controls in the generated sections to their right.
//!
//! ```text
//! DRAWBARS                                    PERC   KEY   SCANNER  ...
//! 16' 5 1/3' 8'  4' 2 2/3' 2' 1 3/5' 1 1/3' 1'
//!  8    8    8   0    0    0    0      0    0     <- the position, 0 to 8
//!  |    |    |   |    |    |    |      |    |
//! [#]  [#]  [#]  |    |    |    |      |    |     <- pulled down to raise the level
//! LOWER MANUAL (nine more)   PEDAL (16' and 8')
//! ```
//!
//! A drawbar is a vertical slider of nine positions, 0 (pushed in, at the top) to 8 (pulled all
//! the way down). The two sub footages (16' and 5 1/3') are brown, the octaves (8', 4', 2' and
//! 1') white and the three mutation footages (2 2/3', 1 3/5' and 1 1/3') black, as on the
//! instrument. They are placed as [`ControlKind::Fader`] cells, so they take the gestures of every
//! fader (drag, Shift for fine, double-click to reset, wheel, the MIDI, automation and macro
//! menu), except that a drag follows the pointer along the track and a pull down raises the value.
//! The nine drawbars of the lower manual (`lower.drawbar.*`) have the same footages and colours
//! in a second row, and the two drawbars of the pedal bass (`pedal.16`, `pedal.8`) sit beside
//! them; the split key, the pedal's top key and its level stay knobs in the sections to the
//! right.

use crate::autolayout::{
    self, CONTENT_X, MARGIN_BOTTOM, MARGIN_TOP, PanelSpec, SECTION_GAP, Section, TITLE_H,
};
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::theme::{Theme, mix};
use atomik_core::ParamDescriptor;
use atomik_device_sdk::{ControlKind, DeviceDescriptor};
use vello::kurbo::{Line, Rect, RoundedRect};
use vello::peniko::Color;

/// Type id of the organ (it has its own panel, [`organ_layout`]).
pub const ORGAN_TYPE: &str = "atomik.organ";
/// The key prefix of the drawbar params of the upper manual.
const DRAWBAR_PREFIX: &str = "drawbar.";
/// The key prefix of the drawbar params of the lower manual.
const LOWER_PREFIX: &str = "lower.drawbar.";
/// The keys of the two pedal drawbars (16' and 8').
const PEDAL_KEYS: [&str; 2] = ["pedal.16", "pedal.8"];
/// Width of one drawbar cell and the gap between two.
const BAR_W: f64 = 26.0;
const BAR_GAP: f64 = 3.0;
/// Number of drawbars of a manual.
const BARS: usize = 9;
/// Width of the drawbar block: nine cells and the gaps between them.
const BLOCK_W: f64 = BARS as f64 * BAR_W + (BARS as f64 - 1.0) * BAR_GAP;
/// The width of the pedal block: two drawbar cells and the gap between them.
const PEDAL_W: f64 = 2.0 * BAR_W + BAR_GAP;
/// The least height of the panel in rack units: two rows of drawbars need it.
const MIN_UNITS: u8 = 3;
/// The gap between the two rows of drawbars.
const ROW_GAP: f64 = 4.0;
/// Space above the track (the position number) and below it (the footage name).
const TOP_PAD: f64 = 14.0;
const BOTTOM_PAD: f64 = 14.0;

/// Which manual a drawbar belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Manual {
    /// The upper manual (`drawbar.*`).
    Upper,
    /// The lower manual (`lower.drawbar.*`).
    Lower,
    /// The pedal bass (`pedal.16`, `pedal.8`).
    Pedal,
}

/// The footage keys, in drawbar order (16' is 0), without the manual's prefix.
const FOOTAGES: [&str; BARS] = ["16", "5_1_3", "8", "4", "2_2_3", "2", "1_3_5", "1_1_3", "1"];

/// The manual and the footage index (16' is 0) of a drawbar key; `None` for any other key.
pub fn drawbar_of(key: &str) -> Option<(Manual, usize)> {
    let footage = |rest: &str| FOOTAGES.iter().position(|k| *k == rest);
    if let Some(rest) = key.strip_prefix(DRAWBAR_PREFIX) {
        return footage(rest).map(|n| (Manual::Upper, n));
    }
    if let Some(rest) = key.strip_prefix(LOWER_PREFIX) {
        return footage(rest).map(|n| (Manual::Lower, n));
    }
    // The pedal's 16' and 8' are the first and third footage.
    PEDAL_KEYS
        .iter()
        .position(|k| *k == key)
        .map(|i| (Manual::Pedal, i * 2))
}

/// Whether a param key is one of the drawbars (the nine of the upper manual, the nine of the
/// lower manual or the two of the pedal).
pub fn is_drawbar_key(key: &str) -> bool {
    drawbar_of(key).is_some()
}

/// The index of a drawbar key in footage order (16' is 0); 0 for any other key.
pub fn drawbar_index(key: &str) -> usize {
    drawbar_of(key).map_or(0, |(_, n)| n)
}

/// The colour of the drawbar `n` (0 is the 16'): brown for the sub footages, white for the
/// octaves, black for the mutations.
pub fn bar_color(n: usize) -> Color {
    match n {
        0 | 1 => Color::new([0.45, 0.27, 0.13, 1.0]),
        4 | 6 | 7 => Color::new([0.08, 0.08, 0.09, 1.0]),
        _ => Color::new([0.93, 0.92, 0.88, 1.0]),
    }
}

/// The section of a param key.
fn section_prefix(key: &str) -> &str {
    match key {
        "sound" => "sound",
        // The split key and the pedal's top key and level: knobs beside the drawbar blocks.
        "split.point" => "split_key",
        "pedal.point" | "pedal.level" => "pedal_bass",
        _ => autolayout::group_prefix(key),
    }
}

/// The short label of a control (the generated one for the others).
pub fn organ_label(key: &str) -> Option<&'static str> {
    Some(match key {
        "sound" => "Sound",
        "perc.mode" => "Mode",
        "perc.decay" => "Decay",
        "perc.level" => "Level",
        "tone.leak" => "Leakage",
        "tone.fold" => "Foldback",
        "wheel.target" => "Mod wheel",
        "split.point" => "Split key",
        "lower.drawbar.16" | "pedal.16" => "16'",
        "lower.drawbar.5_1_3" => "5 1/3'",
        "lower.drawbar.8" | "pedal.8" => "8'",
        "lower.drawbar.4" => "4'",
        "lower.drawbar.2_2_3" => "2 2/3'",
        "lower.drawbar.2" => "2'",
        "lower.drawbar.1_3_5" => "1 3/5'",
        "lower.drawbar.1_1_3" => "1 1/3'",
        "lower.drawbar.1" => "1'",
        "pedal.point" => "Top key",
        "pedal.level" => "Level",
        _ => return None,
    })
}

/// The tooltip of a control: one short line. `None` for a key without one.
pub fn organ_help(key: &str) -> Option<&'static str> {
    Some(match key {
        "pedal.16" | "pedal.8" => {
            "A footage of the pedal bass: pull down to raise it, 0 is off, 8 is full level. Double-click resets, Shift drags finely"
        }
        k if matches!(drawbar_of(k), Some((Manual::Lower, _))) => {
            "Lower manual drawbar: pull down to raise the level, 0 to 8 in steps of 3 dB. Double-click resets, Shift drags finely"
        }
        k if is_drawbar_key(k) => {
            "Drawbar: pull down to raise the level, 0 to 8 in steps of 3 dB. Double-click resets, Shift drags finely"
        }
        "split.point" => {
            "The lowest key of the upper manual: the keys below it play the lower drawbars. 0 turns the second manual off"
        }
        "pedal.point" => "The keys below this one play the pedal bass. 0 turns the pedal off",
        "pedal.level" => "The volume of the pedal bass, in dB",
        "tone.leak" => "Faint crosstalk of the tonewheels a semitone either side of each note",
        "tone.fold" => {
            "Folds the highest partials back an octave below the top tonewheel, and the 16' of low keys up"
        }
        "wheel.target" => {
            "What the mod wheel does: the scanner depth, or the rotary speed through the Wheel CV socket"
        }
        _ => return None,
    })
}

/// The vertical spans (top, bottom) of the two rows of drawbars of a panel of `height` units:
/// the upper manual on top, the lower manual and the pedal below it.
fn rows(height: f64) -> [(f64, f64); 2] {
    let area = height - MARGIN_TOP - MARGIN_BOTTOM;
    let row = (area - ROW_GAP) / 2.0;
    [
        (MARGIN_TOP, MARGIN_TOP + row),
        (MARGIN_TOP + row + ROW_GAP, height - MARGIN_BOTTOM),
    ]
}

/// The x of the pedal block: after the lower manual and a section gap.
fn pedal_x() -> f64 {
    CONTENT_X.0 + BLOCK_W + SECTION_GAP
}

/// The cell of drawbar `n` of `manual` for a panel of `height` units; `slot` is the place of a
/// pedal drawbar in its block.
fn bar_cell(manual: Manual, n: usize, height: f64, slot: usize) -> Rect {
    let [upper, lower] = rows(height);
    let step = BAR_W + BAR_GAP;
    let (row, x) = match manual {
        Manual::Upper => (upper, CONTENT_X.0 + n as f64 * step),
        Manual::Lower => (lower, CONTENT_X.0 + n as f64 * step),
        Manual::Pedal => (lower, pedal_x() + slot as f64 * step),
    };
    Rect::new(x, row.0 + TITLE_H + 2.0, x + BAR_W, row.1)
}

/// The panel of `atomik.organ`: the drawbar blocks at the left, the other controls packed to
/// their right; the back is the generic socket layout.
pub fn organ_layout(desc: &DeviceDescriptor) -> PanelSpec {
    let mut spec = autolayout::auto_layout_skipping(
        desc,
        BLOCK_W + SECTION_GAP + PEDAL_W,
        section_prefix,
        &[
            "sound",
            "perc",
            "key",
            "scanner",
            "tone",
            "wheel",
            "out",
            "split_key",
            "pedal_bass",
        ],
        is_drawbar_key,
    );
    spec.height_units = spec.height_units.max(MIN_UNITS);
    let height = spec.height();
    let [upper, lower] = rows(height);
    let x0 = CONTENT_X.0;
    let titled = |label: &str, x: f64, w: f64, row: (f64, f64)| Section {
        label: label.to_string(),
        rect: Rect::new(x, row.0, x + w, row.0 + TITLE_H),
    };
    spec.front_sections
        .insert(0, titled("DRAWBARS", x0, BLOCK_W, upper));
    spec.front_sections
        .insert(1, titled("LOWER MANUAL", x0, BLOCK_W, lower));
    spec.front_sections
        .insert(2, titled("PEDAL", pedal_x(), PEDAL_W, lower));
    let mut pedal_slot = 0;
    for (index, p) in desc.params.iter().enumerate() {
        let Some((manual, n)) = drawbar_of(p.key) else {
            continue;
        };
        let slot = if manual == Manual::Pedal {
            pedal_slot += 1;
            pedal_slot - 1
        } else {
            0
        };
        spec.front.push(autolayout::PlacedControl {
            param: index,
            kind: ControlKind::Fader,
            rect: bar_cell(manual, n, height, slot),
        });
    }
    spec
}

/// The track of a drawbar in its cell: the centre x and the y of position 0 and of position 8.
pub fn drawbar_travel(r: Rect) -> (f64, f64, f64) {
    (r.center().x, r.y0 + TOP_PAD, r.y1 - BOTTOM_PAD)
}

/// The position `0..=1` of a plain value of drawbar `p`.
fn position(p: &ParamDescriptor, value: f32) -> f64 {
    f64::from(p.to_normalized(value))
}

/// Draws drawbar `n` in its cell `r` with the value `value` of `p`: the position number above,
/// the slot with its marks, the bar pulled out to the handle and the footage name below.
pub fn paint_drawbar<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    r: Rect,
    n: usize,
    p: &ParamDescriptor,
    value: f32,
    label: &str,
) {
    let (x, top, bottom) = drawbar_travel(r);
    let pos = position(p, value);
    if theme.skin.is_some() {
        let number = value.round() as i32;
        crate::skin_paint::drawbar(c, theme, r, n, pos, number, label);
        return;
    }
    c.text(
        &TextRun::new(
            format!("{}", value.round() as i32),
            pt(x, r.y0 + 9.0),
            9.0,
            theme.text,
        )
        .align(Align::Center),
    );
    // The slot and the marks of the nine positions.
    c.fill_with(
        RoundedRect::new(x - 3.0, top - 2.0, x + 3.0, bottom + 2.0, 3.0),
        theme.knob_track,
    );
    for i in 0..=8 {
        let y = top + (bottom - top) * f64::from(i) / 8.0;
        let len = if i % 4 == 0 { 4.0 } else { 2.5 };
        c.stroke_with(
            Line::new(pt(x + 5.0, y), pt(x + 5.0 + len, y)),
            1.0,
            theme.text_muted.with_alpha(0.5),
        );
    }
    // The bar pulled out of the top down to the handle.
    let y = top + (bottom - top) * pos;
    let body = bar_color(n);
    let edge = mix(body, theme.text_muted, 0.45);
    if y > top {
        let shaft = Rect::new(x - 2.5, top, x + 2.5, y);
        c.fill_with(RoundedRect::from_rect(shaft, 1.0), body);
        c.stroke_with(RoundedRect::from_rect(shaft, 1.0), 0.6, edge);
    }
    let cap = Rect::new(x - 9.0, y - 5.0, x + 9.0, y + 5.0);
    c.fill_with(RoundedRect::from_rect(cap, 2.5), body);
    c.stroke_with(RoundedRect::from_rect(cap, 2.5), 1.0, edge);
    c.stroke_with(
        Line::new(pt(cap.x0 + 3.0, y), pt(cap.x1 - 3.0, y)),
        1.0,
        mix(body, Color::WHITE, 0.45),
    );
    c.text(&TextRun::new(label, pt(x, r.y1 - 3.0), 8.0, theme.text_muted).align(Align::Center));
}
