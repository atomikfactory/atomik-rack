//! The skins of the Headphone Correction: Hardware, Anatomy and Snowfall.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::scatter;
use crate::theme::Theme;
use vello::kurbo::{
    Affine, BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2,
};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.headphone-correction";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Anatomy => Some(anatomy()),
        SkinId::Snowfall => Some(snowfall()),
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

/// A gradient across `x0..x1`.
fn across<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

// ---- Hardware: taupe fabric, tan leather and a silver ring ----

const ESPRESSO: Color = rgb(0x22, 0x16, 0x10);
const SILVER: Color = rgb(0xf6, 0xf4, 0xf0);
const SHADE: Color = rgb(0x7c, 0x6e, 0x64);
const TAN: Color = rgb(0xb4, 0x72, 0x3c);
const TAN_LIGHT: Color = rgb(0xd8, 0x9c, 0x60);
const TAN_DARK: Color = rgb(0x6c, 0x3c, 0x1c);
const THREAD: Color = rgb(0xf4, 0xdc, 0xb4);

/// Dove-taupe fabric with tan leather cushions: a padded ear cup with its driver mesh under the
/// name, silver rings on knobs and windows.
fn hardware() -> Look {
    let top = rgb(0xcc, 0xbc, 0xae);
    let mut t = skin_base(
        top,
        rgb(0xb6, 0xa4, 0x94),
        ESPRESSO,
        rgb(0x2e, 0x20, 0x18),
        TAN,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.warning = rgb(0x4c, 0x22, 0x00);
    t.section_line = TAN_DARK.with_alpha(0.8);
    t.screw_light = SILVER;
    t.screw_dark = SHADE;
    t.knob_track = rgb(0x8c, 0x7c, 0x70);
    t.lcd = rgb(0x26, 0x1c, 0x17);
    t.button = rgb(0xde, 0xd2, 0xc6);
    t.led_off = rgb(0x94, 0x80, 0x72);
    let mut style = PanelStyle {
        ears: Ears::Custom(cushion),
        surface: Surface::Custom(woven_cup),
        lettering: Lettering::Custom {
            caption: rgb(0x52, 0x20, 0x08),
            name: soft_name,
            section: stitched_title,
        },
        knobs: Knobs::Custom(ring_knob),
        windows: Windows::Custom(silver_window),
        button: Some(soft_key),
        lcd_text: rgb(0xff, 0xe4, 0xc4),
        lcd_muted: rgb(0xd0, 0xb4, 0x9c),
        button_text: ESPRESSO,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xff, 0xa8, 0x5c);
    Look::new(t, rgb(0x72, 0x2c, 0x0c), style)
}

fn soft_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.7, 1.0);
    under.color = SILVER;
    c.text(&under);
    c.text(&run);
}

/// A title over a seam of stitches in tan.
fn stitched_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.8;
    let mut stitches = BezPath::new();
    let mut x = s.rect.x0;
    while x < s.rect.x1 {
        stitches.move_to(pt(x, y));
        stitches.line_to(pt((x + 4.0).min(s.rect.x1), y));
        x += 6.5;
    }
    c.stroke(&stitches.into(), &round_stroke(1.3), &solid(TAN_DARK));
}

/// A leather pad of half sizes `rx`, `ry` round `at`, stitched, with a silver ring and the mesh
/// over the driver inside it.
fn ear_cup(c: &mut DisplayList, at: Point, rx: f64, ry: f64) {
    let oval = |k: f64| Ellipse::new(at, (rx * k, ry * k), 0.0);
    c.fill_with(
        Ellipse::new(at + Vec2::new(1.4, 2.4), (rx, ry), 0.0),
        with_alpha(ESPRESSO, 0.3),
    );
    c.fill_with(oval(1.0), vgrad(at.y - ry, at.y + ry, TAN_LIGHT, TAN_DARK));
    c.stroke_with(oval(1.0), 0.9, TAN_DARK);
    // The stitching round the pad.
    let mut stitches = BezPath::new();
    for i in 0..28u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 28.0;
        let p = |a: f64| at + Vec2::new(a.cos() * rx * 0.86, a.sin() * ry * 0.86);
        stitches.move_to(p(a));
        stitches.line_to(p(a + 0.11));
    }
    c.stroke(&stitches.into(), &round_stroke(0.9), &solid(THREAD));
    c.stroke_with(oval(0.66), 2.4, vgrad(at.y - ry, at.y + ry, SILVER, SHADE));
    c.fill_with(oval(0.58), rgb(0x2a, 0x1e, 0x18));
    let mut mesh = BezPath::new();
    let step = (rx * 0.12).max(1.6);
    let mut row = 0u32;
    let mut y = at.y - ry * 0.52;
    while y < at.y + ry * 0.52 {
        let mut x = at.x - rx * 0.52 + if row.is_multiple_of(2) { 0.0 } else { step };
        while x < at.x + rx * 0.52 {
            let (dx, dy) = ((x - at.x) / (rx * 0.52), (y - at.y) / (ry * 0.52));
            if dx * dx + dy * dy < 1.0 {
                mesh.extend(Circle::new(pt(x, y), step * 0.32).path_elements(0.3));
            }
            x += step * 2.0;
        }
        y += step;
        row += 1;
    }
    c.fill_with(mesh, rgb(0xa8, 0x90, 0x7c));
}

/// The arm and fork that hold a cup, from the top at `head`.
fn yoke(c: &mut DisplayList, head: Point, at: Point, rx: f64) {
    let mut fork = BezPath::new();
    fork.move_to(at + Vec2::new(-rx - 3.0, 0.0));
    fork.curve_to(
        pt(at.x - rx - 4.0, head.y),
        pt(at.x + rx + 4.0, head.y),
        at + Vec2::new(rx + 3.0, 0.0),
    );
    c.stroke(&fork.clone().into(), &round_stroke(3.6), &solid(SHADE));
    c.stroke(&fork.into(), &round_stroke(1.4), &solid(SILVER));
    let mut pivots = BezPath::new();
    for side in [-1.0, 1.0] {
        pivots.extend(Circle::new(at + Vec2::new(side * (rx + 2.0), 0.0), 2.4).path_elements(0.2));
    }
    c.fill_with(pivots, SHADE);
}

/// A woven fabric, and an ear cup in its yoke under the name (a pair on a folded strip).
fn woven_cup(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut warp, mut weft) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 1.0;
    let mut row = 0u32;
    while y < r.y1 {
        let mut x = r.x0 + if row.is_multiple_of(2) { 0.0 } else { 3.0 };
        while x < r.x1 {
            weft.move_to(pt(x, y));
            weft.line_to(pt(x + 2.6, y));
            warp.move_to(pt(x + 4.4, y - 1.2));
            warp.line_to(pt(x + 4.4, y + 1.4));
            x += 6.0;
        }
        y += 3.4;
        row += 1;
    }
    c.stroke(
        &weft.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(SILVER, 0.3)),
    );
    c.stroke(
        &warp.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(TAN_DARK, 0.13)),
    );
    if r.height() < 90.0 {
        // Folded: the headphones whole, small, at the right.
        let mid = pt(r.x1 - 60.0, r.center().y);
        let mut band = BezPath::new();
        band.move_to(mid + Vec2::new(-18.0, 2.0));
        band.curve_to(
            mid + Vec2::new(-18.0, -18.0),
            mid + Vec2::new(18.0, -18.0),
            mid + Vec2::new(18.0, 2.0),
        );
        c.stroke(&band.into(), &round_stroke(2.6), &solid(SHADE));
        for side in [-18.0, 18.0] {
            ear_cup(c, mid + Vec2::new(side, 4.0), 7.0, 10.0);
        }
        return;
    }
    let at = pt(r.x0 + 44.0, r.y0 + 89.0);
    yoke(c, pt(at.x, r.y0 + 56.0), at, 20.0);
    ear_cup(c, at, 20.0, 23.0);
}

/// A tan leather cushion, puffed and stitched down both sides.
fn cushion(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, across(r.x0, r.x1, [TAN_DARK, TAN_LIGHT, TAN, TAN_DARK]));
    let mut stitches = BezPath::new();
    for x in [r.x0 + 2.6, r.x1 - 2.6] {
        let mut y = r.y0 + 3.0;
        while y < r.y1 {
            stitches.move_to(pt(x, y));
            stitches.line_to(pt(x, y + 4.0));
            y += 8.0;
        }
    }
    c.stroke(&stitches.into(), &Stroke::new(0.9), &solid(THREAD));
}

/// A soft-touch taupe knob inside a broad silver ring, a single dot to point.
fn ring_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.2, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.4),
        &solid(rgb(0x8c, 0x7c, 0x70)),
    );
    if let Some(arc) = value_arc(at, 17.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.6, 3.0), 13.8),
        with_alpha(ESPRESSO, 0.28),
    );
    c.fill_with(
        Circle::new(at, 13.8),
        Brush::Gradient(
            Gradient::new_sweep(at, 0.0, std::f32::consts::TAU)
                .with_stops([SILVER, SHADE, SILVER, SHADE, SILVER]),
        ),
    );
    c.fill_with(
        Circle::new(at, 10.4),
        vgrad(
            at.y - 10.4,
            at.y + 10.4,
            rgb(0x86, 0x70, 0x60),
            rgb(0x46, 0x34, 0x28),
        ),
    );
    c.fill_with(Circle::new(on(at, 7.0, n), 2.4), Color::WHITE);
}

/// A polished ring round the glass.
fn silver_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    // Tall windows keep nearly square corners, clear of the figures of a graph.
    let round = if r.height() > 40.0 { 3.0 } else { 9.0 };
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.4), round),
        2.8,
        vgrad(r.y0, r.y1, SHADE, SILVER),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.6), round + 1.0),
        0.8,
        with_alpha(TAN_DARK, 0.7),
    );
}

/// A pale taupe pill in a silver rim.
fn soft_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = (r.height() / 2.0).min(10.0);
    c.fill_with(RoundedRect::from_rect(r, round), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r, round),
        1.6,
        vgrad(r.y0, r.y1, SILVER, SHADE),
    );
}

// ---- Anatomy ----

const SEPIA: Color = rgb(0x42, 0x28, 0x10);
const PARCHMENT: Color = rgb(0xec, 0xdc, 0xb6);
const RED_CHALK: Color = rgb(0x84, 0x26, 0x0e);

/// An old anatomical plate: sepia ink on parchment, an engraved ear under the name.
fn anatomy() -> Look {
    let top = rgb(0xee, 0xdf, 0xba);
    let mut t = skin_base(
        top,
        rgb(0xdc, 0xc6, 0x98),
        rgb(0x2c, 0x18, 0x06),
        rgb(0x46, 0x2c, 0x12),
        rgb(0x4a, 0x26, 0x14),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.warning = rgb(0x6c, 0x1c, 0x00);
    t.section_line = SEPIA.with_alpha(0.75);
    t.screw_light = rgb(0xf0, 0xd8, 0x94);
    t.screw_dark = rgb(0x7c, 0x58, 0x20);
    t.knob_track = rgb(0x8c, 0x70, 0x48);
    t.lcd = rgb(0xf7, 0xee, 0xd4);
    t.button = rgb(0x4a, 0x2e, 0x16);
    t.led_off = rgb(0x8c, 0x6c, 0x48);
    let mut style = PanelStyle {
        ears: Ears::Custom(leather_spine),
        surface: Surface::Custom(plate_of_the_ear),
        lettering: Lettering::Custom {
            caption: RED_CHALK,
            name: plate_name,
            section: flourish_title,
        },
        knobs: Knobs::Custom(engraved_knob),
        windows: Windows::Custom(plate_frame),
        button: Some(label_key),
        lcd_text: SEPIA,
        lcd_muted: rgb(0x60, 0x46, 0x26),
        button_text: PARCHMENT,
        ..crate::skin::gear_style()
    };
    style.display.series = [
        RED_CHALK,
        rgb(0x1c, 0x40, 0x68),
        rgb(0x30, 0x54, 0x1c),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x0c, 0x3c),
        rgb(0x5c, 0x46, 0x00),
    ];
    style.display.rule = SEPIA.with_alpha(0.4);
    Look::new(t, RED_CHALK, style)
}

fn plate_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title over a rule that ends in a small penned curl.
fn flourish_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.6;
    let mut p = BezPath::new();
    let end = s.rect.x1 - 7.0;
    p.move_to(pt(s.rect.x0, y));
    p.line_to(pt(end, y));
    p.curve_to(
        pt(end + 8.0, y),
        pt(end + 8.0, y - 6.0),
        pt(end + 3.0, y - 5.0),
    );
    p.curve_to(
        pt(end, y - 4.0),
        pt(end + 1.0, y - 1.0),
        pt(end + 4.0, y - 2.0),
    );
    c.stroke(&p.into(), &round_stroke(0.9), &solid(SEPIA));
}

/// Foxed paper and, under the name, the outer ear engraved with its folds, canal, hatching and
/// leader lines.
fn plate_of_the_ear(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut fox = BezPath::new();
    for (i, p) in scatter(r, (r.area() / 900.0) as u32, 67)
        .into_iter()
        .enumerate()
    {
        fox.extend(Circle::new(p, 0.5 + f64::from(i as u32 % 3) * 0.3).path_elements(0.3));
    }
    c.fill_with(fox, with_alpha(SEPIA, 0.16));
    if r.height() < 90.0 {
        return;
    }
    // Small, between the name and the bypass switch.
    let o = pt(r.x0 + 34.0, r.y0 + 86.0);
    let shrink =
        Affine::translate(o.to_vec2()) * Affine::scale(0.54) * Affine::translate(-o.to_vec2());
    c.push_transform(shrink);
    let at = |x: f64, y: f64| o + Vec2::new(x, y);
    let mut outer = BezPath::new();
    // The rim from the root, over the top, down the back to the lobe and up again.
    outer.move_to(at(-19.0, -12.0));
    outer.curve_to(at(-20.0, -42.0), at(2.0, -52.0), at(16.0, -46.0));
    outer.curve_to(at(34.0, -38.0), at(36.0, -14.0), at(28.0, 2.0));
    outer.curve_to(at(21.0, 16.0), at(16.0, 20.0), at(12.0, 34.0));
    outer.curve_to(at(8.0, 48.0), at(-12.0, 50.0), at(-14.0, 34.0));
    outer.curve_to(at(-15.0, 28.0), at(-13.0, 24.0), at(-16.0, 20.0));
    let mut folds = BezPath::new();
    folds.move_to(at(-19.0, -12.0));
    folds.curve_to(at(-12.0, -40.0), at(14.0, -48.0), at(24.0, -30.0));
    folds.curve_to(at(32.0, -12.0), at(22.0, 4.0), at(12.0, 14.0));
    // The inner ridge with its fork.
    folds.move_to(at(-9.0, -31.0));
    folds.curve_to(at(0.0, -22.0), at(16.0, -22.0), at(15.0, -7.0));
    folds.curve_to(at(14.0, 8.0), at(4.0, 10.0), at(1.0, 20.0));
    folds.move_to(at(6.0, -35.0));
    folds.quad_to(at(8.0, -26.0), at(12.0, -19.0));
    // The hollow and the flap before the canal.
    folds.move_to(at(-17.0, -14.0));
    folds.curve_to(at(-4.0, -18.0), at(8.0, -10.0), at(5.0, 2.0));
    folds.curve_to(at(3.0, 13.0), at(-6.0, 12.0), at(-9.0, 17.0));
    folds.move_to(at(-18.0, -2.0));
    folds.curve_to(at(-7.0, 0.0), at(-6.0, 9.0), at(-16.0, 15.0));
    c.stroke(&outer.into(), &round_stroke(1.7), &solid(SEPIA));
    c.stroke(&folds.into(), &round_stroke(1.0), &solid(SEPIA));
    c.fill_with(
        vello::kurbo::Ellipse::new(at(-7.0, 1.0), (3.6, 6.0), 0.3),
        SEPIA,
    );
    let mut hatch = BezPath::new();
    for i in 0..9u32 {
        let k = f64::from(i);
        // Shade in the bowl and behind the rim.
        hatch.move_to(at(-6.0 + k * 1.1, -13.0 + k * 1.6));
        hatch.line_to(at(1.0 + k * 0.5, -12.0 + k * 1.8));
        hatch.move_to(at(19.0 - k * 0.6, -33.0 + k * 4.0));
        hatch.line_to(at(26.0 - k * 0.3, -30.0 + k * 4.0));
    }
    c.stroke(
        &hatch.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(SEPIA, 0.7)),
    );
    // Leader lines out to their marks.
    let mut leaders = BezPath::new();
    for (from, to) in [
        (at(18.0, -40.0), at(42.0, -44.0)),
        (at(14.0, -2.0), at(46.0, 10.0)),
        (at(-2.0, 42.0), at(36.0, 46.0)),
    ] {
        leaders.move_to(from);
        leaders.line_to(to);
        leaders.extend(Circle::new(to, 2.0).path_elements(0.2));
    }
    c.stroke(
        &leaders.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(RED_CHALK, 0.85)),
    );
    c.pop_transform();
}

/// A leather spine with raised bands and gilt lines.
fn leather_spine(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut gilt = BezPath::new();
    let mut y = r.y0 + 18.0;
    while y < r.y1 - 10.0 {
        c.fill_with(
            Rect::new(r.x0, y, r.x1, y + 8.0),
            vgrad(y, y + 8.0, rgb(0x7c, 0x44, 0x24), rgb(0x2a, 0x14, 0x08)),
        );
        for dy in [-2.0, 10.0] {
            gilt.move_to(pt(r.x0, y + dy));
            gilt.line_to(pt(r.x1, y + dy));
        }
        y += 40.0;
    }
    c.stroke(
        &gilt.into(),
        &Stroke::new(0.8),
        &solid(rgb(0xd8, 0xb4, 0x64)),
    );
}

/// A knob drawn by the engraver: rings of hatching and a penned pointer.
fn engraved_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut marks = BezPath::new();
    for i in 0..=20u32 {
        let k = f64::from(i) / 20.0;
        marks.move_to(on(at, 16.8, k));
        marks.line_to(on(at, if i % 5 == 0 { 20.0 } else { 18.4 }, k));
    }
    c.stroke(&marks.into(), &Stroke::new(0.6), &solid(SEPIA));
    if let Some(arc) = value_arc(at, 15.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.2), &solid(accent));
    }
    c.fill_with(Circle::new(at, 13.4), t.lcd);
    c.stroke_with(Circle::new(at, 13.4), 1.4, SEPIA);
    let mut rays = BezPath::new();
    for i in 0..48u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 48.0;
        let d = Vec2::new(a.cos(), a.sin());
        // Deeper shade toward the lower right.
        let shade = (1.0 + (a - std::f64::consts::FRAC_PI_4).cos()) / 2.0;
        rays.move_to(at + d * (12.8 - 1.4 - 3.4 * shade));
        rays.line_to(at + d * 12.8);
    }
    c.stroke(&rays.into(), &Stroke::new(0.6), &solid(SEPIA));
    c.stroke_with(Circle::new(at, 7.4), 0.5, with_alpha(SEPIA, 0.6));
    c.stroke(
        &Line::new(on(at, 0.0, n), on(at, 12.0, n)).into(),
        &round_stroke(3.6),
        &solid(t.lcd),
    );
    c.stroke(
        &Line::new(on(at, 0.0, n), on(at, 12.0, n)).into(),
        &round_stroke(2.0),
        &solid(SEPIA),
    );
    c.fill_with(Circle::new(at, 2.2), SEPIA);
}

/// The double frame of a figure with a mark in each corner.
fn plate_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r, 0.9, SEPIA);
    c.stroke_with(r.inset(2.4), 0.5, with_alpha(SEPIA, 0.75));
    let mut corners = BezPath::new();
    for p in [
        pt(r.x0, r.y0),
        pt(r.x1, r.y0),
        pt(r.x0, r.y1),
        pt(r.x1, r.y1),
    ] {
        corners.extend(Circle::new(p, 1.8).path_elements(0.2));
    }
    c.fill_with(corners, SEPIA);
}

/// A brown leather label with a gilt keyline.
fn label_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.8), 1.0),
        0.7,
        rgb(0xd8, 0xb4, 0x64),
    );
}

// ---- Snowfall ----

const DUSK: Color = rgb(0x14, 0x26, 0x42);
const ICE: Color = rgb(0x6c, 0x9c, 0xc8);
const SNOW: Color = rgb(0xfd, 0xfe, 0xff);

/// A quiet blue-white afternoon: flakes falling, drifts at the foot, frost on the knobs.
fn snowfall() -> Look {
    let top = rgb(0xc6, 0xd9, 0xee);
    let mut t = skin_base(
        top,
        rgb(0xe4, 0xee, 0xf8),
        DUSK,
        rgb(0x22, 0x38, 0x58),
        rgb(0x30, 0x4c, 0x74),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.warning = rgb(0x66, 0x2c, 0x00);
    t.section_line = ICE.with_alpha(0.9);
    t.screw_light = SNOW;
    t.screw_dark = rgb(0x64, 0x84, 0xa8);
    t.knob_track = rgb(0x8c, 0xa8, 0xc8);
    t.lcd = rgb(0x18, 0x2c, 0x4c);
    t.button = rgb(0xf8, 0xfb, 0xff);
    t.led_off = rgb(0x8c, 0xa4, 0xc0);
    let mut style = PanelStyle {
        ears: Ears::Custom(icicles),
        surface: Surface::Custom(falling_snow),
        lettering: Lettering::Custom {
            caption: rgb(0x14, 0x40, 0x6c),
            name: snow_name,
            section: drift_title,
        },
        knobs: Knobs::Custom(frost_knob),
        windows: Windows::Custom(snowed_window),
        button: Some(snow_key),
        lcd_text: rgb(0xe4, 0xf4, 0xff),
        lcd_muted: rgb(0x9c, 0xbc, 0xe0),
        button_text: DUSK,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0x9c, 0xe4, 0xff);
    Look::new(t, rgb(0x1c, 0x58, 0x94), style)
}

fn snow_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.9, 1.2);
    under.color = SNOW;
    c.text(&under);
    c.text(&run);
}

/// The six arms of a flake of radius `r` at `at`, with their barbs.
fn flake(p: &mut BezPath, at: Point, r: f64) {
    for i in 0..6u32 {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_3;
        let d = Vec2::new(a.cos(), a.sin());
        p.move_to(at);
        p.line_to(at + d * r);
        for side in [-0.75f64, 0.75] {
            let (sin, cos) = (a + side).sin_cos();
            p.move_to(at + d * r * 0.55);
            p.line_to(at + d * r * 0.55 + Vec2::new(cos, sin) * r * 0.32);
        }
    }
}

/// A title over a line of settled snow ending in a flake.
fn drift_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 11.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1 - 9.0, y)),
        2.6,
        SNOW,
    );
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 1.6), pt(s.rect.x1 - 9.0, y + 1.6)),
        0.7,
        ICE,
    );
    let mut star = BezPath::new();
    flake(&mut star, pt(s.rect.x1 - 4.0, y), 3.8);
    c.stroke(&star.into(), &Stroke::new(0.7), &solid(DUSK));
}

/// Flakes near and far all over, drifts along the foot and two bare firs' worth of white at the
/// right.
fn falling_snow(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut near = BezPath::new();
    for (i, p) in scatter(r, (r.area() / 2600.0) as u32, 77)
        .into_iter()
        .enumerate()
    {
        flake(&mut near, p, 2.4 + f64::from(i as u32 % 3));
    }
    c.push_clip(&r.into());
    c.stroke(
        &near.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(SNOW, 0.95)),
    );
    let mut far = BezPath::new();
    for p in scatter(r, (r.area() / 700.0) as u32, 93) {
        far.extend(Circle::new(p, 1.0).path_elements(0.3));
    }
    c.fill_with(far, with_alpha(SNOW, 0.8));
    let mut drift = BezPath::new();
    let foot = r.y1 - 2.0;
    drift.move_to(pt(r.x0, r.y1));
    drift.line_to(pt(r.x0, foot - 4.0));
    drift.curve_to(
        pt(r.x0 + 90.0, foot - 11.0),
        pt(r.x0 + 180.0, foot + 2.0),
        pt(r.x0 + 300.0, foot - 3.0),
    );
    drift.curve_to(
        pt(r.x0 + 420.0, foot - 8.0),
        pt(r.x1 - 150.0, foot + 1.0),
        pt(r.x1 - 110.0, foot - 8.0),
    );
    drift.curve_to(
        pt(r.x1 - 60.0, foot - 24.0),
        pt(r.x1 - 20.0, foot - 14.0),
        pt(r.x1, foot - 20.0),
    );
    drift.line_to(pt(r.x1, r.y1));
    drift.close_path();
    c.fill_with(drift.clone(), SNOW);
    c.stroke_with(drift, 0.8, with_alpha(ICE, 0.7));
    if r.height() >= 90.0 {
        let mut big = BezPath::new();
        flake(&mut big, pt(r.x1 - 40.0, r.y1 - 40.0), 17.0);
        flake(&mut big, pt(r.x1 - 82.0, r.y1 - 26.0), 8.0);
        c.stroke(
            &big.into(),
            &round_stroke(1.3),
            &solid(with_alpha(ICE, 0.75)),
        );
    }
    c.pop_clip();
}

/// Ice hanging down the ears.
fn icicles(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut ice = BezPath::new();
    for (i, long) in [34.0, 58.0, 24.0, 44.0].into_iter().enumerate() {
        let x = r.x0 + 4.0 * i as f64;
        ice.move_to(pt(x, r.y0));
        ice.line_to(pt(x + 2.0, r.y0 + long));
        ice.line_to(pt(x + 4.0, r.y0));
        ice.close_path();
    }
    c.fill_with(ice, vgrad(r.y0, r.y0 + 58.0, SNOW, ICE));
    c.fill_with(Rect::new(r.x0, r.y1 - 10.0, r.x1, r.y1), SNOW);
}

/// A white frosted disc with a flake etched in it and a dusk-blue pointer.
fn frost_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.2, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.6),
        &solid(SNOW),
    );
    if let Some(arc) = value_arc(at, 17.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 2.8), 13.4),
        with_alpha(DUSK, 0.25),
    );
    c.fill_with(
        Circle::new(at, 13.4),
        vgrad(at.y - 13.4, at.y + 13.4, SNOW, rgb(0xb4, 0xcc, 0xe8)),
    );
    c.stroke_with(Circle::new(at, 13.4), 1.0, ICE);
    let mut etched = BezPath::new();
    flake(&mut etched, at, 9.4);
    c.stroke(
        &etched.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(ICE, 0.8)),
    );
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 11.4, n)).into(),
        &round_stroke(2.8),
        &solid(DUSK),
    );
}

/// A pane with snow banked on its sill.
fn snowed_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(0.4), 3.0), 2.4, SNOW);
    c.stroke_with(RoundedRect::from_rect(r.inset(2.0), 6.0), 0.6, ICE);
    // No bank on a graph: its figures sit in the corner.
    if r.height() > 40.0 {
        return;
    }
    let y = r.y1 + 0.6;
    let mut bank = BezPath::new();
    bank.move_to(pt(r.x0 - 2.0, y + 2.4));
    bank.quad_to(pt(r.x0 + 6.0, y - 4.0), pt(r.x0 + 18.0, y));
    bank.quad_to(pt(r.x0 + 30.0, y - 1.0), pt(r.x0 + 36.0, y + 2.4));
    bank.close_path();
    c.fill_with(bank, SNOW);
}

/// A soft white pill.
fn snow_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = (r.height() / 2.0).min(9.0);
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.8), round),
        with_alpha(ICE, 0.7),
    );
    c.fill_with(RoundedRect::from_rect(r, round), t.button);
    c.stroke_with(RoundedRect::from_rect(r, round), 0.8, ICE);
}
