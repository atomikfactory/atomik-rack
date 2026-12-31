//! The skins of the Transient Shaper: Hardware, Comic and Flint.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, gear_style, gear_tokens,
    light_tokens, rgb, skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.transient-shaper";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Comic => Some(comic()),
        SkinId::Flint => Some(flint()),
        _ => None,
    }
}

/// The point at `r` from `center` at the angle of the knob position `n`.
fn on(center: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The value arc of a knob at radius `r`, from the middle when `bipolar`; `None` at rest.
fn value_arc(center: Point, r: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    (b - a > 1e-4).then(|| arc_path(center, r, KNOB_START + a * KNOB_SWEEP, (b - a) * KNOB_SWEEP))
}

/// A horizontal gradient from `x0` to `x1`.
fn across<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

/// The name over an offset print of `ink`.
fn shadowed(c: &mut DisplayList, run: TextRun, ink: Color) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.9, 1.2);
    under.color = ink;
    // A long name set small on one unit reads better without it.
    if run.size >= 12.0 {
        c.text(&under);
    }
    c.text(&run);
}

/// The title of a section at the place the shared lettering writes it.
fn title(c: &mut DisplayList, t: &Theme, s: &Section, ink: Color) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            t.section_size + 0.5,
            ink,
        )
        .weight(700)
        .spacing(0.8),
    );
}

/// A closed polygon through `points`.
fn polygon(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(points[0]);
    for at in &points[1..] {
        p.line_to(*at);
    }
    p.close_path();
    p
}

// ---- Hardware ----

/// Warm white printing.
const BONE: Color = rgb(0xff, 0xf2, 0xe0);

/// Red hammered paint with big turned-aluminium knobs and a black end plate.
fn hardware() -> Look {
    let top = rgb(0xa0, 0x20, 0x16);
    let mut t = skin_base(
        top,
        rgb(0x74, 0x10, 0x0a),
        BONE,
        rgb(0xfc, 0xe4, 0xd4),
        rgb(0x16, 0x0c, 0x0a),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.warning = rgb(0xff, 0xdc, 0x80);
    t.lcd = rgb(0x18, 0x06, 0x04);
    t.button = rgb(0x1c, 0x10, 0x0e);
    t.led_off = rgb(0x7a, 0x3c, 0x30);
    t.name_size = 15.0;
    let style = PanelStyle {
        ears: Ears::Custom(black_ear),
        surface: Surface::Custom(hammered),
        knobs: Knobs::Custom(aluminium_knob),
        lettering: Lettering::Custom {
            caption: BONE,
            name: stamped_name,
            section: stamped_title,
        },
        button: Some(black_stud),
        lcd_text: rgb(0xff, 0xc8, 0x8c),
        lcd_muted: rgb(0xd8, 0x98, 0x80),
        button_text: BONE,
        ..gear_style()
    };
    Look::new(t, rgb(0xff, 0xf0, 0xd8), style)
}

fn stamped_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x2c, 0x04, 0x02));
}

fn stamped_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, BONE);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.6, BONE);
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 1.6), pt(s.rect.x1, y + 1.6)),
        1.0,
        with_alpha(Color::BLACK, 0.5),
    );
}

fn black_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    c.fill_with(
        Rect::new(r.x0 + 1.0, r.y0, r.x0 + 2.6, r.y1),
        with_alpha(Color::WHITE, 0.16),
    );
}

/// The dimples of hammer paint, and a black end plate with a hammer striking an anvil.
fn hammered(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut lit, mut dim) = (BezPath::new(), BezPath::new());
    for (i, at) in crate::skin_paint::scatter(r, (r.area() / 190.0) as u32, 61)
        .into_iter()
        .enumerate()
    {
        let size = 2.0 + (i % 4) as f64 * 0.8;
        dim.move_to(at + Vec2::new(-size, 0.0));
        dim.quad_to(at + Vec2::new(0.0, -size * 1.4), at + Vec2::new(size, 0.0));
        lit.move_to(at + Vec2::new(-size, 1.4));
        lit.quad_to(at + Vec2::new(0.0, size * 1.4), at + Vec2::new(size, 1.4));
    }
    c.stroke(
        &dim.into(),
        &Stroke::new(1.3),
        &solid(with_alpha(Color::BLACK, 0.2)),
    );
    c.stroke(
        &lit.into(),
        &Stroke::new(1.1),
        &solid(with_alpha(rgb(0xff, 0xb4, 0x9c), 0.2)),
    );
    let h = r.height();
    c.push_clip(&r.into());
    let lean = h * 0.35;
    c.fill_with(
        polygon(&[
            pt(628.0 + lean, 0.0),
            pt(r.x1, 0.0),
            pt(r.x1, h),
            pt(628.0, h),
        ]),
        rgb(0x16, 0x0c, 0x0a),
    );
    hammer_and_anvil(c, h);
    c.stroke(
        &Line::new(pt(622.0 + lean, 0.0), pt(622.0, h)).into(),
        &Stroke::new(3.0),
        &solid(BONE),
    );
    c.pop_clip();
}

/// A small workshop hammer coming down on an anvil: turned aluminium, with a red handle.
fn hammer_and_anvil(c: &mut DisplayList, h: f64) {
    let k = h / 76.0;
    let p = |x: f64, y: f64| pt(x, y * k);
    let metal = |top: f64, foot: f64| {
        vgrad(
            top * k,
            foot * k,
            rgb(0xf8, 0xf8, 0xfa),
            rgb(0x74, 0x76, 0x7c),
        )
    };
    // The anvil: horn, face, waist and foot.
    let mut anvil = BezPath::new();
    anvil.move_to(p(644.0, 47.0));
    anvil.quad_to(p(652.0, 44.0), p(664.0, 44.0));
    anvil.line_to(p(726.0, 44.0));
    anvil.line_to(p(726.0, 52.0));
    anvil.line_to(p(712.0, 53.0));
    anvil.quad_to(p(704.0, 58.0), p(708.0, 64.0));
    anvil.line_to(p(722.0, 68.0));
    anvil.line_to(p(722.0, 73.0));
    anvil.line_to(p(668.0, 73.0));
    anvil.line_to(p(668.0, 68.0));
    anvil.line_to(p(682.0, 64.0));
    anvil.quad_to(p(686.0, 58.0), p(678.0, 53.0));
    anvil.quad_to(p(658.0, 53.0), p(644.0, 47.0));
    anvil.close_path();
    c.fill_with(anvil, metal(44.0, 73.0));
    c.stroke(
        &Line::new(p(664.0, 45.0), p(725.0, 45.0)).into(),
        &Stroke::new(1.2),
        &solid(Color::WHITE),
    );
    // The handle, up and to the right from the head.
    c.stroke(
        &Line::new(p(696.0, 27.0), p(734.0, 10.0)).into(),
        &round_stroke(6.4 * k),
        &solid(rgb(0xc8, 0x2c, 0x1c)),
    );
    c.stroke(
        &Line::new(p(708.0, 20.4), p(732.0, 9.6)).into(),
        &round_stroke(1.4 * k),
        &solid(rgb(0xff, 0x84, 0x68)),
    );
    // The head, its striking face just off the anvil.
    let head = polygon(&[
        p(693.0, 12.0),
        p(705.0, 17.5),
        p(693.5, 42.0),
        p(681.5, 36.5),
    ]);
    c.fill_with(head.clone(), metal(12.0, 42.0));
    c.stroke_with(head, 1.0, rgb(0x2a, 0x1c, 0x1a));
    let mut bands = BezPath::new();
    bands.move_to(p(690.6, 17.2));
    bands.line_to(p(702.6, 22.7));
    bands.move_to(p(683.9, 31.4));
    bands.line_to(p(695.9, 36.9));
    c.stroke(
        &bands.into(),
        &Stroke::new(1.2),
        &solid(rgb(0x4c, 0x4e, 0x54)),
    );
    // The marks of the blow.
    let mut blow = BezPath::new();
    for (from, to) in [
        ((677.0, 40.0), (668.0, 37.0)),
        ((678.0, 34.0), (672.0, 27.0)),
        ((697.0, 42.0), (706.0, 39.0)),
    ] {
        blow.move_to(p(from.0, from.1));
        blow.line_to(p(to.0, to.1));
    }
    c.stroke(&blow.into(), &round_stroke(2.0), &solid(BONE));
}

/// A big solid aluminium knob, turned, with a black pointer line.
fn aluminium_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=6u32 {
        let f = f64::from(i) / 6.0;
        ticks.move_to(on(at, 17.6, f));
        ticks.line_to(on(at, 19.6, f));
    }
    c.stroke(&ticks.into(), &Stroke::new(1.3), &solid(BONE));
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.6, 3.4), 14.6),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 14.6),
        vgrad(
            at.y - 14.6,
            at.y + 14.6,
            rgb(0xf8, 0xf8, 0xfa),
            rgb(0x6c, 0x6e, 0x74),
        ),
    );
    c.fill_with(
        Circle::new(at, 11.6),
        across(
            at.x - 11.6,
            at.x + 11.6,
            [
                rgb(0x9c, 0x9e, 0xa4),
                rgb(0xf0, 0xf0, 0xf4),
                rgb(0x8c, 0x8e, 0x94),
            ],
        ),
    );
    for radius in [8.0, 4.6] {
        c.stroke_with(Circle::new(at, radius), 0.6, with_alpha(Color::BLACK, 0.2));
    }
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 14.0, n)).into(),
        &round_stroke(2.8),
        &solid(rgb(0x14, 0x08, 0x06)),
    );
}

fn black_stud(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r.inset(1.4), 4.0),
        rgb(0xc8, 0xc8, 0xcc),
    );
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
}

// ---- Comic ----

/// Four flat inks.
const INK: Color = rgb(0x0a, 0x08, 0x10);
const YELLOW: Color = rgb(0xff, 0xda, 0x24);
const RED: Color = rgb(0xe8, 0x1c, 0x2c);
const BLUE: Color = rgb(0x14, 0x3c, 0xb8);

/// A comic page: yellow paper with halftone dots, a bursting star with speed lines, knobs with
/// heavy outlines.
fn comic() -> Look {
    let mut t = skin_base(
        YELLOW,
        rgb(0xfc, 0xcc, 0x14),
        INK,
        rgb(0x14, 0x10, 0x18),
        BLUE,
    );
    t.plate = YELLOW;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = Color::WHITE;
    t.screw_dark = INK;
    t.lcd = rgb(0x0c, 0x14, 0x40);
    t.button = BLUE;
    t.led_off = rgb(0x0a, 0x20, 0x68);
    t.name_size = 17.0;
    let style = PanelStyle {
        ears: Ears::Custom(dotted_ear),
        surface: Surface::Custom(halftone),
        knobs: Knobs::Custom(ink_knob),
        lettering: Lettering::Custom {
            caption: INK,
            name: pop_name,
            section: panel_title,
        },
        button: Some(comic_key),
        windows: Windows::Outline(INK),
        lcd_text: YELLOW,
        lcd_muted: rgb(0x9c, 0xb4, 0xf8),
        button_text: Color::WHITE,
        ..gear_style()
    };
    Look::new(t, rgb(0xb4, 0x0c, 0x1c), style)
}

fn pop_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.4, 1.4);
    under.color = Color::WHITE;
    if run.size >= 12.0 {
        c.text(&under);
    }
    c.text(&run);
}

/// A title over a heavy brush stroke that thins out.
fn panel_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, INK);
    let y = s.rect.y0 + 10.0;
    c.fill_with(
        polygon(&[
            pt(s.rect.x0, y - 1.2),
            pt(s.rect.x1, y - 0.2),
            pt(s.rect.x0, y + 2.8),
        ]),
        INK,
    );
}

/// Blue with white dots.
fn dotted_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, BLUE);
    let mut dots = BezPath::new();
    let mut y = r.y0 + 4.0;
    let mut i = 0u32;
    while y < r.y1 {
        let x = r.x0 + if i.is_multiple_of(2) { 4.0 } else { 11.0 };
        dots.extend(Circle::new(pt(x, y), 2.0).path_elements(0.2));
        y += 6.0;
        i += 1;
    }
    c.fill_with(dots, with_alpha(Color::WHITE, 0.55));
    let x = if left { r.x1 - 1.2 } else { r.x0 + 1.2 };
    c.stroke_with(Line::new(pt(x, 0.0), pt(x, r.y1)), 2.4, INK);
}

/// Red halftone dots growing towards the end, speed lines and the burst.
fn halftone(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    c.push_clip(&r.into());
    let mut dots = BezPath::new();
    let mut x = 420.0;
    let mut col = 0u32;
    while x < r.x1 {
        let size = ((x - 420.0) / 320.0 * 3.4).min(3.4);
        let mut y = r.y0 + if col.is_multiple_of(2) { 2.0 } else { 6.0 };
        while y < h && size > 0.5 {
            dots.extend(Circle::new(pt(x, y), size).path_elements(0.3));
            y += 8.0;
        }
        x += 7.0;
        col += 1;
    }
    c.fill_with(dots, with_alpha(RED, 0.5));
    let at = pt(682.0, h / 2.0);
    let k = h / 76.0;
    let mut speed = BezPath::new();
    for i in 0..22u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 22.0 + 0.1;
        let d = Vec2::new(a.cos(), a.sin() * 0.75);
        let from = if i.is_multiple_of(2) { 40.0 } else { 46.0 };
        speed.move_to(at + d * from * k);
        speed.line_to(at + d * 90.0 * k);
    }
    c.stroke(&speed.into(), &Stroke::new(1.6), &solid(INK));
    let star = |outer: f64, inner: f64, turn: f64| {
        let points: Vec<Point> = (0..24u32)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::PI / 12.0 + turn;
                let jag = 1.0 + 0.16 * f64::from((i / 2) % 3) - 0.14;
                let reach = if i.is_multiple_of(2) {
                    outer * jag
                } else {
                    inner
                };
                at + Vec2::new(a.cos() * 1.45, a.sin()) * reach * k
            })
            .collect();
        polygon(&points)
    };
    let outer = star(36.0, 23.0, 0.0);
    c.fill_with(outer.clone(), RED);
    c.stroke_with(outer, 2.2, INK);
    let inner = star(23.0, 14.0, 0.2);
    c.fill_with(inner.clone(), Color::WHITE);
    c.stroke_with(inner, 1.6, INK);
    // A bang: two upright strokes and their dots.
    for dx in [-7.0, 7.0] {
        let x = at.x + dx * k;
        c.fill_with(
            polygon(&[
                pt(x - 3.6 * k, at.y - 12.0 * k),
                pt(x + 4.4 * k, at.y - 13.0 * k),
                pt(x + 1.2 * k, at.y + 4.0 * k),
                pt(x - 1.4 * k, at.y + 4.0 * k),
            ]),
            BLUE,
        );
        c.fill_with(Circle::new(pt(x, at.y + 9.5 * k), 2.6 * k), BLUE);
    }
    c.pop_clip();
}

/// A white dial drawn with a heavy pen, the value filled in red.
fn ink_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    c.fill_with(Circle::new(at + Vec2::new(2.6, 2.8), 15.0), INK);
    c.fill_with(Circle::new(at, 15.0), Color::WHITE);
    if b - a > 1e-3 {
        let mut wedge = arc_path(at, 14.0, KNOB_START + a * KNOB_SWEEP, (b - a) * KNOB_SWEEP);
        wedge.line_to(at);
        wedge.close_path();
        c.fill_with(wedge, accent);
    }
    c.stroke_with(Circle::new(at, 15.0), 2.4, INK);
    c.fill_with(Circle::new(at, 7.6), Color::WHITE);
    c.stroke_with(Circle::new(at, 7.6), 1.8, INK);
    c.stroke(
        &Line::new(at, on(at, 14.0, n)).into(),
        &round_stroke(3.2),
        &solid(INK),
    );
}

fn comic_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r + Vec2::new(2.0, 2.0), INK);
    c.fill_with(r, t.button);
    c.stroke_with(r, 1.8, INK);
}

// ---- Flint ----

/// A struck spark.
const SPARK: Color = rgb(0xff, 0xa4, 0x34);

/// Dark knapped stone: two flints striking sparks at the end, knobs chipped from the same stone.
fn flint() -> Look {
    let top = rgb(0x42, 0x45, 0x4a);
    let mut t = skin_base(
        top,
        rgb(0x1e, 0x20, 0x24),
        rgb(0xf6, 0xf2, 0xea),
        rgb(0xe2, 0xde, 0xd6),
        rgb(0x12, 0x13, 0x16),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.screw_light = rgb(0xb4, 0xb4, 0xb0);
    t.screw_dark = rgb(0x3c, 0x3c, 0x3c);
    t.lcd = rgb(0x0e, 0x0e, 0x10);
    t.button = rgb(0x1a, 0x1b, 0x1f);
    t.led_off = rgb(0x6c, 0x40, 0x24);
    t.on_accent = rgb(0x1c, 0x10, 0x04);
    let style = PanelStyle {
        ears: Ears::Custom(rough_ear),
        surface: Surface::Custom(sparks),
        knobs: Knobs::Custom(chipped_knob),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xc0, 0x6c),
            name: ember_name,
            section: scored_title,
        },
        button: Some(stone_chip),
        lcd_text: rgb(0xff, 0xc0, 0x6c),
        lcd_muted: rgb(0xb4, 0xa4, 0x94),
        button_text: rgb(0xf6, 0xf2, 0xea),
        ..gear_style()
    };
    Look::new(t, SPARK, style)
}

fn ember_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x0a, 0x08, 0x06));
}

/// A title over a scratch in the stone.
fn scored_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, rgb(0xf6, 0xf2, 0xea));
    let y = s.rect.y0 + 10.0;
    c.fill_with(
        polygon(&[
            pt(s.rect.x0, y),
            pt(s.rect.x0 + 30.0, y - 1.4),
            pt(s.rect.x1, y + 0.2),
            pt(s.rect.x0 + 40.0, y + 2.0),
        ]),
        with_alpha(SPARK, 0.95),
    );
}

/// The broken edge of a slab.
fn rough_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let (a, b) = if left { (r.x0, r.x1) } else { (r.x1, r.x0) };
    let way = (b - a).signum();
    let mut chips = BezPath::new();
    let mut y = r.y0;
    let mut i = 0u32;
    while y < r.y1 {
        let deep = 8.0 + f64::from((i * 7) % 8);
        chips.extend(polygon(&[
            pt(a, y),
            pt(a + way * deep, y + 9.0),
            pt(a, y + 17.0),
        ]));
        y += 17.0;
        i += 1;
    }
    c.fill_with(chips, rgb(0x52, 0x56, 0x5c));
}

/// Shell-shaped fractures across the face, two flints at the end and the sparks between them.
fn sparks(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    c.push_clip(&r.into());
    // Facets knapped off the face.
    let (mut lit, mut dim) = (BezPath::new(), BezPath::new());
    let mut x = 40.0;
    while x < 540.0 {
        lit.extend(polygon(&[
            pt(x, 0.0),
            pt(x + 70.0, 0.0),
            pt(x + 24.0, h * 0.72),
        ]));
        dim.extend(polygon(&[
            pt(x + 60.0, h),
            pt(x + 150.0, h),
            pt(x + 112.0, h * 0.3),
        ]));
        x += 160.0;
    }
    c.fill_with(lit, with_alpha(Color::WHITE, 0.035));
    c.fill_with(dim, with_alpha(Color::BLACK, 0.12));
    let k = h / 76.0;
    let y = |v: f64| v * k;
    // Two knapped flints, one from below and one from above: a ragged outline, flake scars
    // lighter and darker than the core.
    let below = [
        (582.0, 73.0),
        (591.0, 60.0),
        (607.0, 50.0),
        (632.0, 43.0),
        (662.0, 40.0),
        (655.0, 53.0),
        (641.0, 65.0),
        (620.0, 75.0),
        (598.0, 78.0),
    ];
    let above = [
        (668.0, 37.0),
        (678.0, 23.0),
        (695.0, 11.0),
        (718.0, 3.0),
        (740.0, 7.0),
        (742.0, 22.0),
        (726.0, 33.0),
        (704.0, 39.0),
        (684.0, 40.0),
    ];
    for (stone, core) in [(below, (624.0, 61.0)), (above, (710.0, 22.0))] {
        let p: Vec<Point> = stone.iter().map(|&(x, v)| pt(x, y(v))).collect();
        let core = pt(core.0, y(core.1));
        let n = p.len();
        // An edge worked flake by flake: two small nicks to every stretch.
        let mut edge = BezPath::new();
        edge.move_to(p[0]);
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let half = a.midpoint(b);
            edge.quad_to(a.midpoint(half).lerp(core, 0.11), half);
            edge.quad_to(half.midpoint(b).lerp(core, 0.11), b);
        }
        edge.close_path();
        c.fill_with(edge.clone(), rgb(0x3a, 0x3d, 0x43));
        // Round shell-shaped scars running in from the edge, each with its ripples.
        let (mut pale, mut mid, mut ripples) = (BezPath::new(), BezPath::new(), BezPath::new());
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let scar = if i % 2 == 0 { &mut pale } else { &mut mid };
            scar.move_to(a);
            scar.line_to(a.midpoint(b));
            scar.line_to(b);
            scar.curve_to(b.lerp(core, 0.9), a.lerp(core, 0.9), a);
            scar.close_path();
            let f = 0.45;
            ripples.move_to(a.lerp(b, 0.14).lerp(core, f * 0.6));
            ripples.curve_to(
                a.lerp(core, f),
                b.lerp(core, f),
                b.lerp(a, 0.14).lerp(core, f * 0.6),
            );
        }
        c.fill_with(mid, rgb(0x5a, 0x5d, 0x64));
        c.fill_with(pale, rgb(0x88, 0x8a, 0x8c));
        c.stroke(
            &ripples.into(),
            &Stroke::new(0.7),
            &solid(with_alpha(rgb(0x10, 0x10, 0x14), 0.55)),
        );
        c.stroke_with(edge, 1.0, rgb(0xc0, 0xbc, 0xb4));
    }
    // The strike.
    let at = pt(664.0, y(40.0));
    c.fill_with(Circle::new(at, 20.0 * k), with_alpha(SPARK, 0.22));
    let (mut long, mut short) = (BezPath::new(), BezPath::new());
    for (i, a) in [0.15_f64, 0.6, 1.1, 1.75, 2.45, 2.95, 3.4, 3.85, 5.85]
        .into_iter()
        .enumerate()
    {
        let d = Vec2::new(a.cos(), a.sin());
        let reach = 26.0 + 9.0 * ((i * 5) % 4) as f64;
        long.move_to(at + d * 8.0 * k);
        long.quad_to(
            at + d * reach * 0.7 * k,
            at + (d * reach + Vec2::new(0.0, 6.0)) * k,
        );
        let tip = at + Vec2::new((a + 0.3).cos(), (a + 0.3).sin()) * (reach + 8.0) * k;
        short.move_to(tip);
        short.line_to(tip + Vec2::new(0.1, 0.0));
    }
    c.stroke(&long.into(), &round_stroke(1.5), &solid(SPARK));
    c.stroke(
        &short.into(),
        &round_stroke(2.6),
        &solid(rgb(0xff, 0xd8, 0x6c)),
    );
    c.fill_with(Circle::new(at, 4.6 * k), rgb(0xff, 0xf4, 0xc8));
    c.pop_clip();
}

/// A nodule of flint chipped into facets, a glowing nick for the value.
fn chipped_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    if let Some(arc) = value_arc(at, 17.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    let radii = [14.6, 13.2, 14.8, 13.0, 14.0, 14.8, 13.2, 14.4, 13.0];
    let rim: Vec<Point> = radii
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let a = i as f64 * std::f64::consts::TAU / 9.0 + 0.2;
            at + Vec2::new(a.cos(), a.sin()) * r
        })
        .collect();
    let drop: Vec<Point> = rim.iter().map(|p| *p + Vec2::new(1.4, 3.0)).collect();
    c.fill_with(polygon(&drop), with_alpha(Color::BLACK, 0.5));
    c.fill_with(
        polygon(&rim),
        vgrad(
            at.y - 14.0,
            at.y + 14.0,
            rgb(0x9c, 0x9e, 0x9c),
            rgb(0x1c, 0x1e, 0x22),
        ),
    );
    let inner = at + Vec2::new(-1.0, -1.0);
    let mut facets = BezPath::new();
    for i in [5usize, 6, 7] {
        facets.extend(polygon(&[inner, rim[i], rim[(i + 1) % 9]]));
    }
    c.fill_with(facets, with_alpha(Color::WHITE, 0.14));
    c.fill_with(Circle::new(at, 9.0), rgb(0x22, 0x24, 0x28));
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 12.6, n)).into(),
        &round_stroke(2.8),
        &solid(rgb(0xff, 0xd0, 0x8c)),
    );
}

fn stone_chip(c: &mut DisplayList, t: &Theme, r: Rect) {
    let dx = (r.width() * 0.07).min(5.0);
    let chip = polygon(&[
        pt(r.x0 + dx, r.y0),
        pt(r.x1 - dx * 0.4, r.y0 + 0.6),
        pt(r.x1, r.y1 - dx),
        pt(r.x1 - dx, r.y1),
        pt(r.x0 + dx * 0.5, r.y1 - 0.5),
        pt(r.x0, r.y0 + dx),
    ]);
    c.fill_with(chip.clone(), t.button);
    c.stroke_with(chip, 1.0, rgb(0x84, 0x86, 0x88));
}
