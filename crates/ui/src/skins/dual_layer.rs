//! The skins of the Dual Layer: Hardware, Duotone and Strata.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::{clipped, contour, scatter};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.dual-layer";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Duotone => Some(duotone()),
        SkinId::Strata => Some(strata()),
        _ => None,
    }
}

/// The point at `r` from `center` at the normalized knob position `n`.
fn on_sweep(center: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The arc of a knob's value at `r`, from the bottom of its range (its middle when bipolar).
fn value_arc(center: Point, r: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    (b - a > 1e-4).then(|| arc_path(center, r, KNOB_START + a * KNOB_SWEEP, (b - a) * KNOB_SWEEP))
}

/// The ticks at the two ends and the middle of a knob's travel.
fn end_ticks(center: Point, inner: f64, outer: f64) -> BezPath {
    let mut ticks = BezPath::new();
    for k in [0.0, 0.5, 1.0] {
        ticks.move_to(on_sweep(center, inner, k));
        ticks.line_to(on_sweep(center, outer, k));
    }
    ticks
}

// Hardware: one instrument in two metals, silver for layer A and brass for layer B.

/// How far down the panel layer B starts.
const SPLIT: f64 = 0.534;
/// The enamel that marks layer A.
const LAYER_A: Color = rgb(0x1c, 0x4e, 0x8a);
/// The enamel that marks layer B.
const LAYER_B: Color = rgb(0x8c, 0x2c, 0x12);

fn hardware() -> Look {
    let top = rgb(0xd5, 0xd9, 0xdd);
    let mut t = skin_base(
        top,
        rgb(0xc4, 0xaa, 0x72),
        rgb(0x12, 0x10, 0x0e),
        rgb(0x26, 0x20, 0x18),
        rgb(0x3a, 0x3d, 0x42),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    let style = PanelStyle {
        surface: Surface::Custom(two_metals),
        picture: Some(layer_brackets),
        knobs: Knobs::Custom(bar_knob),
        ..crate::skin::gear_style()
    };
    Look::new(t, LAYER_A, style)
}

/// Brushed silver above, brushed brass below, a black gap with two screws between them.
fn two_metals(c: &mut DisplayList, _: &Theme, r: Rect) {
    let split = r.y0 + r.height() * SPLIT;
    c.fill_with(
        Rect::new(r.x0, r.y0, r.x1, split),
        vgrad(r.y0, split, rgb(0xdc, 0xe0, 0xe4), rgb(0xb4, 0xba, 0xc0)),
    );
    c.fill_with(
        Rect::new(r.x0, split, r.x1, r.y1),
        vgrad(split, r.y1, rgb(0xdc, 0xc4, 0x8a), rgb(0xbc, 0xa0, 0x68)),
    );
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 1.5;
    let mut i = 0u32;
    while y < r.y1 {
        let cut = r.x0 + r.width() * f64::from((i * 37 + 11) % 97) / 97.0;
        light.move_to(pt(r.x0, y));
        light.line_to(pt(cut, y));
        let path = if i.is_multiple_of(3) {
            &mut dark
        } else {
            &mut light
        };
        path.move_to(pt(cut, y + 1.1));
        path.line_to(pt(r.x1, y + 1.1));
        y += 3.0;
        i += 1;
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.24)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::BLACK, 0.07)),
    );
    if r.height() > 120.0 {
        let gap = Line::new(pt(r.x0, split), pt(r.x1, split));
        c.stroke_with(gap, 2.0, rgb(0x1c, 0x1a, 0x18));
        // The colour of each layer along its edge of the gap.
        c.fill_with(Rect::new(r.x0, split - 2.6, r.x1, split - 1.0), LAYER_A);
        c.fill_with(Rect::new(r.x0, split + 1.0, r.x1, split + 2.6), LAYER_B);
    } else {
        c.fill_with(Rect::new(r.x0, r.y0, r.x1, r.y0 + 2.0), LAYER_A);
        c.fill_with(Rect::new(r.x0, r.y1 - 2.0, r.x1, r.y1), LAYER_B);
    }
}

/// One engraved emblem per layer, level with its controls: a dial with one lamp and a saw for A,
/// with two lamps and a triangle for B, and a bracket down the part of the panel each rules.
fn layer_brackets(c: &mut DisplayList, t: &Theme, area: Rect) {
    // The area ends 54 above the foot of the panel: find the split of the two metals in it.
    let split = (area.y1 + 54.0) * SPLIT;
    let halves = [
        (area.y0 + 4.0, split - 14.0, LAYER_A, 1usize),
        (split + 14.0, area.y1 - 4.0, LAYER_B, 2),
    ];
    for (y0, y1, color, lamps) in halves {
        if y1 - y0 < 20.0 {
            continue;
        }
        let x = area.x0 + 8.0;
        let mut bracket = BezPath::new();
        bracket.move_to(pt(x + 9.0, y0));
        bracket.line_to(pt(x, y0));
        bracket.line_to(pt(x, y1));
        bracket.line_to(pt(x + 9.0, y1));
        c.stroke(&bracket.into(), &Stroke::new(3.0), &solid(color));
        let radius = 24.0_f64.min((y1 - y0) * 0.3);
        let mid = pt(area.x0 + 45.0, (y0 + y1) * 0.5);
        // The lamps: one for the first layer, two for the second.
        let lamp_y = mid.y - radius - 22.0;
        if lamp_y > y0 + 6.0 {
            for i in 0..lamps {
                let at = pt(mid.x + (i as f64 - (lamps - 1) as f64 * 0.5) * 17.0, lamp_y);
                c.fill_with(Circle::new(at, 7.0), rgb(0x2c, 0x2e, 0x32));
                c.fill_with(
                    Circle::new(at, 5.2),
                    vgrad(
                        at.y - 5.2,
                        at.y + 5.2,
                        mix(color, Color::WHITE, 0.45),
                        color,
                    ),
                );
                c.fill_with(
                    Circle::new(at - Vec2::new(1.6, 1.8), 1.4),
                    with_alpha(Color::WHITE, 0.85),
                );
            }
        }
        // The dial engraved in the metal: a dark line with light under it.
        c.stroke_with(
            Circle::new(mid + Vec2::new(0.0, 1.0), radius),
            1.4,
            with_alpha(Color::WHITE, 0.75),
        );
        c.stroke_with(Circle::new(mid, radius), 1.4, with_alpha(t.text, 0.7));
        let mut marks = BezPath::new();
        for i in 0..24u32 {
            let a = f64::from(i) * std::f64::consts::PI / 12.0;
            let d = Vec2::new(a.cos(), a.sin());
            marks.move_to(mid + d * (radius + 3.0));
            marks.line_to(mid + d * (radius + if i % 6 == 0 { 9.0 } else { 6.0 }));
        }
        c.stroke(&marks.into(), &Stroke::new(0.9), &solid(t.text_muted));
        let k = radius / 24.0;
        let at = |x: f64, y: f64| mid + Vec2::new(x, y) * k;
        let mut wave = BezPath::new();
        if lamps == 1 {
            wave.move_to(at(-16.0, 9.0));
            wave.line_to(at(0.0, -10.0));
            wave.line_to(at(0.0, 9.0));
            wave.line_to(at(16.0, -10.0));
            wave.line_to(at(16.0, 0.0));
        } else {
            wave.move_to(at(-17.0, 0.0));
            wave.line_to(at(-9.0, -11.0));
            wave.line_to(at(8.0, 11.0));
            wave.line_to(at(17.0, 0.0));
        }
        c.stroke(&wave.into(), &round_stroke(2.6), &solid(color));
        // Ventilation slots at the foot of the half.
        let mut slots = BezPath::new();
        let mut y = y1 - 14.0;
        for _ in 0..6 {
            if y < mid.y + radius + 20.0 {
                break;
            }
            slots.move_to(pt(mid.x - 17.0, y));
            slots.line_to(pt(mid.x + 17.0, y));
            y -= 9.0;
        }
        c.stroke(
            &slots.into(),
            &round_stroke(3.0),
            &solid(with_alpha(t.text, 0.75)),
        );
    }
}

/// A black moulded knob with a raised bar across it, on a chrome collar.
fn bar_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &end_ticks(at, 16.8, 19.6).into(),
        &Stroke::new(1.1),
        &solid(t.text),
    );
    if let Some(arc) = value_arc(at, 15.2, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.0), 13.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(at, 13.0),
        vgrad(
            at.y - 13.0,
            at.y + 13.0,
            rgb(0xfa, 0xfb, 0xfc),
            rgb(0x6c, 0x70, 0x76),
        ),
    );
    c.fill_with(
        Circle::new(at, 10.6),
        vgrad(at.y - 10.6, at.y + 10.6, t.knob_top, t.knob_bottom),
    );
    let bar = Line::new(on_sweep(at, -9.4, n), on_sweep(at, 11.4, n));
    c.stroke(
        &bar.into(),
        &round_stroke(6.6),
        &solid(rgb(0x52, 0x55, 0x5c)),
    );
    c.stroke(
        &Line::new(on_sweep(at, 1.0, n), on_sweep(at, 11.4, n)).into(),
        &round_stroke(2.4),
        &solid(t.knob_pointer),
    );
}

// Duotone: two inks printed on off-white paper, their overlap a third.

/// The off-white of the stock.
const PAPER: Color = rgb(0xf4, 0xef, 0xe3);
/// The first ink.
const CORAL: Color = rgb(0xf0, 0x60, 0x48);
/// The second ink.
const BLUE: Color = rgb(0x24, 0x44, 0xa4);
/// What the two make where they overlap.
const PLUM: Color = rgb(0x32, 0x16, 0x54);

fn duotone() -> Look {
    let mut t = skin_base(
        PAPER,
        rgb(0xec, 0xe4, 0xd4),
        rgb(0x18, 0x20, 0x54),
        rgb(0x2a, 0x2c, 0x52),
        BLUE,
    );
    t.plate = PAPER;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.ink = rgb(0x18, 0x20, 0x54);
    t.screw_light = rgb(0xff, 0xfb, 0xf0);
    t.screw_dark = rgb(0x8c, 0x84, 0x74);
    t.knob_track = rgb(0xd4, 0xcc, 0xbc);
    t.led_off = rgb(0x8a, 0x9c, 0xd0);
    t.lcd = rgb(0x18, 0x22, 0x5e);
    t.button = BLUE;
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(printed_edge),
        surface: Surface::Custom(sheets),
        picture: Some(overprint),
        lettering: Lettering::Custom {
            caption: rgb(0xa8, 0x2c, 0x18),
            name: misprint_name,
            section: two_ink_title,
        },
        knobs: Knobs::Custom(print_knob),
        windows: Windows::Custom(offset_frame),
        bar: CORAL,
        lcd_text: rgb(0xfb, 0xf6, 0xea),
        lcd_muted: rgb(0xff, 0xa8, 0x96),
        button_text: Color::WHITE,
        ..crate::skin::gear_style()
    };
    // The coral ink, a shade deeper where paper is written on it.
    Look::new(t, rgb(0xb8, 0x36, 0x20), style)
}

/// The ears are the two sheets: coral on the left, blue on the right.
fn printed_edge(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let (ink, over) = if left { (CORAL, BLUE) } else { (BLUE, CORAL) };
    c.fill_with(r, ink);
    // The other ink bleeds over the inner edge.
    let x = if left { r.x1 - 3.0 } else { r.x0 };
    c.fill_with(Rect::new(x, r.y0, x + 3.0, r.y1), with_alpha(over, 0.6));
}

/// The fibres of the paper and the faint shadow of the two sheets across it.
fn sheets(c: &mut DisplayList, _: &Theme, r: Rect) {
    let w = r.width();
    let tilted = |x0: f64, y0: f64, x1: f64, y1: f64, lean: f64| {
        let mut p = BezPath::new();
        p.move_to(pt(r.x0 + x0 * w, r.y0 + y0 * r.height()));
        p.line_to(pt(r.x0 + x1 * w, r.y0 + (y0 + lean) * r.height()));
        p.line_to(pt(r.x0 + (x1 - lean) * w, r.y0 + y1 * r.height()));
        p.line_to(pt(r.x0 + (x0 - lean) * w, r.y0 + (y1 - lean) * r.height()));
        p.close_path();
        p
    };
    c.fill(
        &tilted(0.34, 0.03, 0.97, 0.6, 0.03).into(),
        &solid(with_alpha(CORAL, 0.09)),
    );
    c.fill(
        &tilted(0.16, 0.44, 0.74, 0.97, -0.025).into(),
        &solid(with_alpha(BLUE, 0.08)),
    );
    let mut fibres = BezPath::new();
    for (i, at) in scatter(r, (r.area() / 700.0) as u32, 29)
        .into_iter()
        .enumerate()
    {
        let a = f64::from((i as u32).wrapping_mul(47) % 31) / 10.0;
        fibres.move_to(at);
        fibres.line_to(at + Vec2::new(a.cos(), a.sin()) * 3.0);
    }
    c.stroke(
        &fibres.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(PLUM, 0.14)),
    );
}

/// Prints a coral shape and a blue one, and their overlap in the third colour.
fn pair(c: &mut DisplayList, coral: &BezPath, blue: &BezPath) {
    c.fill(&coral.clone().into(), &solid(CORAL));
    c.fill(&blue.clone().into(), &solid(BLUE));
    clipped(c, coral.clone(), |c| {
        c.fill(&blue.clone().into(), &solid(PLUM))
    });
}

/// A tall poster of overlapping shapes: discs, a half sun over stripes, two triangles, halftone.
fn overprint(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |x: f64, y: f64| pt(area.x0 + x * w, area.y0 + y * h);
    // A short panel gets the two discs alone, fitted to it.
    let unit = w.min(h * 1.4) / 80.0;
    let disc = |p: Point, r: f64| Circle::new(p, r * unit).to_path(0.1);
    let first = at(0.4, 0.0) + Vec2::new(0.0, (h * 0.09).max(26.0 * unit));
    pair(
        c,
        &disc(first, 26.0),
        &disc(first + Vec2::new(15.0, 24.0) * unit, 26.0),
    );
    if h < 240.0 {
        return;
    }
    // Halftone: coral dots growing downwards.
    let mut dots = BezPath::new();
    for row in 0..7u32 {
        for col in 0..6u32 {
            let p = at(0.14, 0.265)
                + Vec2::new(
                    f64::from(col) * 11.5 + f64::from(row % 2) * 5.7,
                    f64::from(row) * 10.0,
                );
            dots.extend(Circle::new(p, 1.0 + f64::from(row) * 0.5).path_elements(0.2));
        }
    }
    c.fill(&dots.into(), &solid(CORAL));
    let tri = |a: Point, b: Point, d: Point| {
        let mut p = BezPath::new();
        p.move_to(a);
        p.line_to(b);
        p.line_to(d);
        p.close_path();
        p
    };
    pair(
        c,
        &tri(at(0.08, 0.53), at(0.74, 0.53), at(0.41, 0.385)),
        &tri(at(0.26, 0.455), at(0.92, 0.455), at(0.59, 0.6)),
    );
    // Half a sun behind the other ink's stripes.
    let mut stripes = BezPath::new();
    for i in 0..6u32 {
        let y = area.y0 + h * 0.665 + f64::from(i) * 10.0;
        stripes.extend(Rect::new(area.x0 + 6.0, y, area.x1 - 6.0, y + 4.5).path_elements(0.1));
    }
    pair(c, &disc(at(0.5, 0.7), 29.0), &stripes);
    let square = |p: Point, r: f64| {
        tri(
            p + Vec2::new(0.0, -r * unit),
            p + Vec2::new(r * unit, 0.0),
            p + Vec2::new(-r * unit, 0.0),
        )
    };
    let mut diamond = square(at(0.4, 0.875), 27.0);
    diamond.extend({
        let mut lower = BezPath::new();
        let p = at(0.4, 0.875);
        lower.move_to(p + Vec2::new(27.0 * unit, 0.0));
        lower.line_to(p + Vec2::new(0.0, 27.0 * unit));
        lower.line_to(p + Vec2::new(-27.0 * unit, 0.0));
        lower.close_path();
        lower.elements().to_vec()
    });
    pair(
        c,
        &diamond,
        &disc(at(0.4, 0.875) + Vec2::new(12.0, 16.0) * unit, 21.0),
    );
    // Registration marks, as a printer leaves them.
    let mut marks = BezPath::new();
    for p in [at(0.82, 0.22), at(0.16, 0.965)] {
        marks.extend(Circle::new(p, 4.0).path_elements(0.1));
        marks.move_to(p - Vec2::new(7.0, 0.0));
        marks.line_to(p + Vec2::new(7.0, 0.0));
        marks.move_to(p - Vec2::new(0.0, 7.0));
        marks.line_to(p + Vec2::new(0.0, 7.0));
    }
    c.stroke(&marks.into(), &Stroke::new(0.8), &solid(PLUM));
}

/// The name in blue, the coral plate a little out of register.
fn misprint_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.8, 1.4);
    under.color = CORAL;
    c.text(&under);
    let mut over = run;
    over.color = t.text;
    c.text(&over);
}

/// A title over a coral rule and a blue one that cross.
fn two_ink_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(0.8),
    );
    let y = s.rect.y0 + 10.0;
    let end = s.rect.x1;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(end - 6.0, y)), 2.4, CORAL);
    c.stroke_with(
        Line::new(pt(s.rect.x0 + 6.0, y + 1.4), pt(end, y + 1.4)),
        1.2,
        BLUE,
    );
}

/// A flat blue disc over the coral plate that missed it.
fn print_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(t.text, 0.45)),
    );
    if let Some(arc) = value_arc(at, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.6), &solid(accent));
    }
    c.fill_with(Circle::new(at + Vec2::new(2.2, 2.0), 12.6), CORAL);
    c.fill_with(Circle::new(at, 12.6), BLUE);
    c.stroke(
        &Line::new(on_sweep(at, 0.0, n), on_sweep(at, 12.6, n)).into(),
        &Stroke::new(3.0),
        &solid(PAPER),
    );
}

/// The window's edge, with the coral plate showing beside it.
fn offset_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut edge = BezPath::new();
    edge.move_to(pt(r.x0 + 3.0, r.y1 + 1.4));
    edge.line_to(pt(r.x1 + 1.4, r.y1 + 1.4));
    edge.line_to(pt(r.x1 + 1.4, r.y0 + 3.0));
    c.stroke(&edge.into(), &Stroke::new(2.4), &solid(CORAL));
}

// Strata: a cut through the earth, with its core sample under the name.

/// The warm sand of the printing.
const SAND: Color = rgb(0xf2, 0xc4, 0x78);
/// The ochre bed.
const OCHRE: Color = rgb(0xd0, 0x92, 0x34);
/// The rust bed.
const RUST: Color = rgb(0xa4, 0x45, 0x22);
/// The slate bed.
const SLATE: Color = rgb(0x52, 0x66, 0x72);

fn strata() -> Look {
    let top = rgb(0x46, 0x2c, 0x1a);
    let mut t = skin_base(
        top,
        rgb(0x20, 0x29, 0x30),
        rgb(0xfb, 0xf0, 0xdc),
        rgb(0xe8, 0xd4, 0xb8),
        rgb(0x2a, 0x1c, 0x14),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xd8, 0xc0, 0x9a);
    t.screw_dark = rgb(0x5a, 0x44, 0x30);
    t.bevel_light = Color::from_rgba8(255, 230, 190, 40);
    t.led_off = rgb(0x5c, 0x3a, 0x20);
    t.lcd = rgb(0x17, 0x10, 0x0c);
    t.button = rgb(0x2a, 0x1c, 0x14);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(rock_edge),
        surface: Surface::Custom(beds),
        picture: Some(core_sample),
        knobs: Knobs::Custom(pebble_knob),
        windows: Windows::Outline(OCHRE),
        bar: OCHRE,
        lcd_text: SAND,
        lcd_muted: rgb(0xd8, 0x98, 0x70),
        button_text: rgb(0xfb, 0xf0, 0xdc),
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0xf0, 0xa8, 0x3c), style)
}

/// The layer whose top edge is at `y`, wavy, down to the foot of `r`.
fn bed(r: Rect, y: f64, wave: f64, phase: f64) -> BezPath {
    const STEPS: u32 = 16;
    let mut p = BezPath::new();
    p.move_to(pt(r.x0, r.y1));
    for i in 0..=STEPS {
        let f = f64::from(i) / f64::from(STEPS);
        let dy = wave * ((f * 7.0 + phase).sin() + 0.4 * (f * 19.0 + phase * 2.0).sin());
        p.line_to(pt(r.x0 + f * r.width(), y + dy));
    }
    p.line_to(pt(r.x1, r.y1));
    p.close_path();
    p
}

/// The beds behind the controls, all of them deep enough in shade for the sand printing.
fn beds(c: &mut DisplayList, _: &Theme, r: Rect) {
    let tones = [
        rgb(0x58, 0x3c, 0x18),
        rgb(0x4e, 0x22, 0x18),
        rgb(0x33, 0x3e, 0x48),
        rgb(0x52, 0x30, 0x18),
        rgb(0x3a, 0x1e, 0x18),
        rgb(0x24, 0x2e, 0x36),
    ];
    let step = (r.height() / 7.0).max(20.0);
    let mut y = r.y0 + step * 0.8;
    for (i, tone) in tones.into_iter().enumerate() {
        if y > r.y1 {
            break;
        }
        let path = bed(r, y, 7.0, i as f64 * 2.3);
        c.fill(&path.clone().into(), &solid(tone));
        c.stroke(
            &path.into(),
            &Stroke::new(0.9),
            &solid(with_alpha(SAND, 0.18)),
        );
        y += step;
    }
    let mut grit = BezPath::new();
    for at in scatter(r, (r.area() / 1400.0) as u32, 53) {
        grit.move_to(at);
        grit.line_to(at + Vec2::new(1.0, 0.3));
    }
    c.stroke(
        &grit.into(),
        &round_stroke(1.3),
        &solid(with_alpha(SAND, 0.14)),
    );
}

/// A drill core standing in the column: turf, ochre, rust with a fossil, slate with a seam of
/// crystals, lit from the left.
fn core_sample(c: &mut DisplayList, _: &Theme, area: Rect) {
    let core = Rect::new(
        area.x0 + 14.0,
        area.y0 + 16.0,
        area.x1 - 14.0,
        area.y1 - 10.0,
    );
    let h = core.height();
    let y = |f: f64| core.y0 + f * h;
    let cx = core.center().x;
    let shape = RoundedRect::from_rect(core, 9.0).to_path(0.1);
    c.fill_with(
        RoundedRect::from_rect(core + Vec2::new(4.0, 5.0), 9.0),
        with_alpha(Color::BLACK, 0.45),
    );
    clipped(c, shape, |c| {
        c.fill_with(core, rgb(0x6a, 0x46, 0x28));
        for (top, color, phase) in [
            (0.07, OCHRE, 0.4),
            (0.22, rgb(0xe4, 0xc0, 0x80), 2.0),
            (0.29, RUST, 4.0),
            (0.53, rgb(0x76, 0x2c, 0x1c), 1.1),
            (0.62, SLATE, 3.0),
            (0.8, rgb(0x34, 0x40, 0x4c), 5.2),
            (0.93, rgb(0x5a, 0x34, 0x22), 0.8),
        ] {
            let path = bed(core, y(top), (h * 0.008).min(5.0), phase);
            c.fill(&path.clone().into(), &solid(color));
            c.stroke(
                &path.into(),
                &Stroke::new(1.0),
                &solid(with_alpha(Color::BLACK, 0.4)),
            );
        }
        // Pebbles in the ochre.
        for (i, at) in scatter(Rect::new(core.x0, y(0.09), core.x1, y(0.2)), 9, 3)
            .into_iter()
            .enumerate()
        {
            let radius = 1.8 + f64::from((i % 3) as u32);
            c.fill(
                &contour(at, radius, 0.25, i as u64 * 71).into(),
                &solid(rgb(0x8a, 0x5c, 0x24)),
            );
        }
        // Cross-bedding in the slate and the rust.
        let mut lines = BezPath::new();
        for i in 0..6u32 {
            let yy = y(0.66) + f64::from(i) * h * 0.022;
            lines.move_to(pt(core.x0, yy + 5.0));
            lines.line_to(pt(core.x1, yy));
        }
        for i in 0..3u32 {
            let yy = y(0.33) + f64::from(i) * h * 0.02;
            lines.move_to(pt(core.x0, yy));
            lines.quad_to(pt(cx, yy + 6.0), pt(core.x1, yy + 1.0));
        }
        c.stroke(
            &lines.into(),
            &Stroke::new(0.8),
            &solid(with_alpha(Color::BLACK, 0.35)),
        );
        // A coiled shell turned to stone in the rust.
        let eye = pt(cx, y(0.455));
        let big = 19.0_f64.min(h * 0.055);
        c.fill_with(Circle::new(eye, big + 2.0), rgb(0x54, 0x1e, 0x10));
        let mut coil = BezPath::new();
        let mut ribs = BezPath::new();
        for i in 0..=72u32 {
            let a = f64::from(i) * std::f64::consts::PI / 12.0;
            let r = big * (f64::from(i) / 72.0).powf(1.3);
            let p = eye + Vec2::new(a.cos(), a.sin()) * r;
            if i == 0 {
                coil.move_to(p);
            } else {
                coil.line_to(p);
            }
            if i > 46 && i % 2 == 0 {
                ribs.move_to(p);
                ribs.line_to(eye + Vec2::new((a + 0.3).cos(), (a + 0.3).sin()) * r * 0.66);
            }
        }
        let shell = rgb(0xf6, 0xe2, 0xbc);
        c.stroke(&coil.into(), &round_stroke(2.0), &solid(shell));
        c.stroke(&ribs.into(), &Stroke::new(1.0), &solid(shell));
        // A seam of crystals across the slate.
        let mut gems = BezPath::new();
        for i in 0..6u32 {
            let x = core.x0 + 4.0 + f64::from(i) * (core.width() - 8.0) / 5.0;
            let base = y(0.865) - f64::from(i) * 2.0;
            let tall = 10.0 + f64::from((i * 5) % 9);
            gems.move_to(pt(x - 3.5, base));
            gems.line_to(pt(x - 3.5, base - tall));
            gems.line_to(pt(x, base - tall - 5.0));
            gems.line_to(pt(x + 3.5, base - tall));
            gems.line_to(pt(x + 3.5, base));
            gems.close_path();
        }
        let gems: crate::canvas::Geom = gems.into();
        c.fill(&gems, &solid(rgb(0xb4, 0xe0, 0xe4)));
        c.stroke(&gems, &Stroke::new(0.8), &solid(rgb(0x22, 0x50, 0x60)));
        // Round as a core is: lit on the left, in shadow on the right.
        c.fill_with(
            core,
            Brush::Gradient(
                Gradient::new_linear(pt(core.x0, 0.0), pt(core.x1, 0.0)).with_stops([
                    (0.0, with_alpha(Color::BLACK, 0.25)),
                    (0.25, with_alpha(Color::WHITE, 0.2)),
                    (0.6, with_alpha(Color::BLACK, 0.0)),
                    (1.0, with_alpha(Color::BLACK, 0.55)),
                ]),
            ),
        );
    });
    // Turf and roots at the head of the core.
    let mut grass = BezPath::new();
    let mut x = core.x0 + 3.0;
    let mut i = 0u32;
    while x < core.x1 - 2.0 {
        grass.move_to(pt(x, y(0.0) + 8.0));
        grass.quad_to(
            pt(x, y(0.0)),
            pt(
                x + f64::from(i % 3) * 3.0 - 3.0,
                y(0.0) - 6.0 - f64::from(i % 4),
            ),
        );
        x += 4.0;
        i += 1;
    }
    c.stroke(
        &grass.into(),
        &round_stroke(1.5),
        &solid(rgb(0x9a, 0xb0, 0x52)),
    );
    let mut roots = BezPath::new();
    for (dx, lean, deep) in [(-12.0, -7.0, 0.11), (1.0, 8.0, 0.16), (13.0, -3.0, 0.08)] {
        roots.move_to(pt(cx + dx, y(0.01)));
        roots.curve_to(
            pt(cx + dx + lean, y(deep * 0.4)),
            pt(cx + dx - lean, y(deep * 0.7)),
            pt(cx + dx + lean * 0.5, y(deep)),
        );
    }
    c.stroke(
        &roots.into(),
        &Stroke::new(1.0),
        &solid(rgb(0xf0, 0xd8, 0xa8)),
    );
}

/// A banded sandstone pebble with a groove cut to its rim.
fn pebble_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    const BODY: f64 = 13.0;
    c.stroke(
        &arc_path(at, 16.8, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.2),
        &solid(with_alpha(SAND, 0.3)),
    );
    if let Some(arc) = value_arc(at, 16.8, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    let stone = contour(at, BODY, 0.035, 9);
    c.fill_with(
        Circle::new(at + Vec2::new(1.6, 3.0), BODY),
        with_alpha(Color::BLACK, 0.5),
    );
    // Its own beds, running across it.
    c.fill(
        &stone.clone().into(),
        &Brush::Gradient(
            Gradient::new_linear(at - Vec2::new(5.0, BODY), at + Vec2::new(5.0, BODY)).with_stops(
                [
                    (0.0, rgb(0xf6, 0xde, 0xb0)),
                    (0.45, rgb(0xdc, 0xb4, 0x74)),
                    (0.46, rgb(0xb4, 0x74, 0x3c)),
                    (0.62, rgb(0xc8, 0x94, 0x58)),
                    (1.0, rgb(0x6c, 0x48, 0x30)),
                ],
            ),
        ),
    );
    c.stroke(
        &stone.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(t.knob_bottom, 0.8)),
    );
    c.stroke(
        &Line::new(on_sweep(at, 3.0, n), on_sweep(at, BODY - 0.5, n)).into(),
        &round_stroke(2.8),
        &solid(rgb(0x1c, 0x10, 0x08)),
    );
}

/// A rough edge of dark rock.
fn rock_edge(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, rgb(0x24, 0x18, 0x10));
    let inner = if left { r.x1 } else { r.x0 };
    let out: f64 = if left { -1.0 } else { 1.0 };
    let mut face = BezPath::new();
    face.move_to(pt(inner, r.y0));
    let mut y = r.y0;
    let mut i = 0u32;
    while y < r.y1 {
        y += 17.0;
        let bite = 2.0 + f64::from((i * 13) % 7);
        face.line_to(pt(inner + out * bite, y.min(r.y1)));
        i += 1;
    }
    face.line_to(pt(inner, r.y1));
    face.close_path();
    c.fill(&face.into(), &solid(rgb(0x66, 0x44, 0x2a)));
}
