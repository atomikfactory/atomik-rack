//! The skins of the Mastering: Hardware, Observatory and Onyx.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.mastering";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Observatory => Some(observatory()),
        SkinId::Onyx => Some(onyx()),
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

/// A closed polygon through `points`.
fn polygon(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    for (i, at) in points.iter().enumerate() {
        if i == 0 {
            p.move_to(*at);
        } else {
            p.line_to(*at);
        }
    }
    p.close_path();
    p
}

/// A section title written where the shared lettering writes it.
fn title(c: &mut DisplayList, t: &Theme, s: &Section, x: f64, ink: Color) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(x, s.rect.y0 + 7.5),
            t.section_size + 0.5,
            ink,
        )
        .weight(700)
        .spacing(0.8)
        .fit(s.rect.x1 - x),
    );
}

/// The name over a shadow of `ink`.
fn shadowed(c: &mut DisplayList, run: TextRun, ink: Color, offset: Vec2) {
    let mut under = run.clone();
    under.pos += offset;
    under.color = ink;
    c.text(&under);
    c.text(&run);
}

/// A horizontal gradient from `x0` to `x1`.
fn across<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

/// A diamond of radius `r` at `at`.
fn diamond(at: Point, r: f64) -> BezPath {
    polygon(&[
        at + Vec2::new(-r, 0.0),
        at + Vec2::new(0.0, -r),
        at + Vec2::new(r, 0.0),
        at + Vec2::new(0.0, r),
    ])
}

// ---- Hardware: champagne gold ----

const ENGRAVE: Color = rgb(0x2a, 0x1e, 0x06);
const GOLD_LIGHT: Color = rgb(0xfc, 0xf0, 0xcc);
const GOLD_SHADE: Color = rgb(0x8c, 0x72, 0x3c);

/// A mastering console in champagne gold: fine brushing, engraved rosettes and rules, machined
/// knobs.
fn hardware() -> Look {
    let top = rgb(0xea, 0xd8, 0xac);
    let mut t = skin_base(
        top,
        rgb(0xcc, 0xb4, 0x80),
        ENGRAVE,
        rgb(0x32, 0x26, 0x0c),
        GOLD_SHADE,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = GOLD_SHADE;
    t.screw_light = GOLD_LIGHT;
    t.screw_dark = rgb(0x6c, 0x54, 0x24);
    t.knob_top = rgb(0xfa, 0xec, 0xc4);
    t.knob_bottom = rgb(0xa8, 0x8c, 0x52);
    t.knob_pointer = ENGRAVE;
    t.lcd = rgb(0x16, 0x12, 0x08);
    t.button = rgb(0x3c, 0x30, 0x16);
    t.led_off = rgb(0x74, 0x60, 0x34);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(machined_gold),
        surface: Surface::Custom(engraved_face),
        picture: Some(rosettes),
        lettering: Lettering::Custom {
            caption: ENGRAVE,
            name: deep_cut_name,
            section: deep_cut_title,
        },
        knobs: Knobs::Custom(machined_knob),
        windows: Windows::Custom(recess),
        button: Some(bronze_key),
        lcd_text: rgb(0xff, 0xdc, 0x8c),
        lcd_muted: rgb(0xc8, 0xb0, 0x80),
        button_text: rgb(0xfc, 0xf0, 0xd0),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, rgb(0x6c, 0x48, 0x00), style)
}

/// Adds an engraved line: the dark cut and the light lip under it.
fn cut(dark: &mut BezPath, light: &mut BezPath, a: Point, b: Point) {
    dark.move_to(a);
    dark.line_to(b);
    let lip = if (a.x - b.x).abs() < 0.1 {
        Vec2::new(1.1, 0.0)
    } else {
        Vec2::new(0.0, 1.1)
    };
    light.move_to(a + lip);
    light.line_to(b + lip);
}

fn draw_cuts(c: &mut DisplayList, dark: BezPath, light: BezPath) {
    c.stroke(
        &dark.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(GOLD_SHADE, 0.85)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(GOLD_LIGHT, 0.95)),
    );
}

/// Fine lengthwise brushing and a double engraved border.
fn engraved_face(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 1.0;
    let mut i = 0u32;
    while y < r.y1 {
        let split = r.x0 + r.width() * f64::from((i * 37 + 11) % 97) / 97.0;
        light.move_to(pt(r.x0, y));
        light.line_to(pt(split, y));
        dark.move_to(pt(split, y));
        dark.line_to(pt(r.x1, y));
        y += 2.2;
        i += 1;
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::WHITE, 0.22)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(GOLD_SHADE, 0.1)),
    );
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    for inset in [1.4, 3.4] {
        let b = r.inset(-inset);
        cut(&mut dark, &mut light, pt(b.x0, b.y0), pt(b.x1, b.y0));
        cut(&mut dark, &mut light, pt(b.x0, b.y1), pt(b.x1, b.y1));
        cut(&mut dark, &mut light, pt(b.x1, b.y0), pt(b.x1, b.y1));
    }
    draw_cuts(c, dark, light);
}

/// Thick machined gold with turned grooves.
fn machined_gold(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [GOLD_SHADE, GOLD_LIGHT, rgb(0xc4, 0xa8, 0x6c), GOLD_SHADE],
        ),
    );
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    for dx in [3.0, 12.0] {
        cut(
            &mut dark,
            &mut light,
            pt(r.x0 + dx, r.y0),
            pt(r.x0 + dx, r.y1),
        );
    }
    draw_cuts(c, dark, light);
    let inner = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(inner, r.y0), pt(inner, r.y1)),
        1.0,
        with_alpha(ENGRAVE, 0.7),
    );
}

/// A rose-engine rosette: a circle whose radius ripples, drawn several times turned a little.
fn rose(path: &mut BezPath, center: Point, radius: f64, depth: f64, lobes: f64, turns: u32) {
    const STEPS: u32 = 120;
    for turn in 0..turns {
        let phase = f64::from(turn) * std::f64::consts::TAU / f64::from(turns) / lobes;
        for i in 0..=STEPS {
            let a = std::f64::consts::TAU * f64::from(i) / f64::from(STEPS);
            let rad = radius + depth * (lobes * (a + phase)).cos();
            let p = center + Vec2::new(a.cos(), a.sin()) * rad;
            if i == 0 {
                path.move_to(p);
            } else {
                path.line_to(p);
            }
        }
    }
}

/// Engine-turned rosettes, one large over two small, joined by engraved rules.
fn rosettes(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let cx = area.center().x;
    let big = pt(cx, area.y0 + h * 0.36);
    let radius = (w * 0.5).min(h * 0.26);
    c.fill_with(Circle::new(big, radius + 1.0), with_alpha(GOLD_LIGHT, 0.6));
    let mut fine = BezPath::new();
    rose(&mut fine, big, radius * 0.82, radius * 0.14, 12.0, 4);
    rose(&mut fine, big, radius * 0.5, radius * 0.16, 8.0, 4);
    let small = (h * 0.09).min(w * 0.24);
    for dy in [0.085, 0.79] {
        rose(
            &mut fine,
            pt(cx, area.y0 + h * dy),
            small * 0.72,
            small * 0.24,
            9.0,
            3,
        );
    }
    c.stroke(
        &fine.into(),
        &Stroke::new(0.65),
        &solid(ENGRAVE.with_alpha(0.75)),
    );
    let mut rings = BezPath::new();
    for r in [radius, radius * 0.25, radius * 0.17] {
        rings.extend(arc_path(big, r, 0.0, std::f64::consts::TAU));
    }
    c.stroke(&rings.into(), &Stroke::new(1.2), &solid(ENGRAVE));
    c.fill_with(diamond(big, radius * 0.11), ENGRAVE);
    // Reeding between them and below.
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    for i in -4..=4i32 {
        let x = cx + f64::from(i) * 7.0;
        let short = f64::from(i.abs()) * 3.0;
        cut(
            &mut dark,
            &mut light,
            pt(x, area.y0 + h * 0.64 + short),
            pt(x, area.y0 + h * 0.71 - short * 0.4),
        );
        cut(
            &mut dark,
            &mut light,
            pt(x, area.y0 + h * 0.90),
            pt(x, area.y1 - short),
        );
    }
    draw_cuts(c, dark, light);
}

fn deep_cut_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, GOLD_LIGHT, Vec2::new(1.0, 1.2));
}

/// An engraved heading over a double cut.
fn deep_cut_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, s.rect.x0, ENGRAVE);
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    for dy in [9.6, 12.2] {
        cut(
            &mut dark,
            &mut light,
            pt(s.rect.x0, s.rect.y0 + dy),
            pt(s.rect.x1, s.rect.y0 + dy),
        );
    }
    draw_cuts(c, dark, light);
}

/// A machined knob: concentric tool marks, an engraved dot, a ring of dots for its scale.
fn machined_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut scale = BezPath::new();
    for i in 0..=12u32 {
        let p = on(at, 18.0, f64::from(i) / 12.0);
        scale.move_to(p);
        scale.line_to(p + Vec2::new(0.1, 0.0));
    }
    c.stroke(&scale.into(), &round_stroke(1.6), &solid(t.text));
    if let Some(arc) = value_arc(at, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 3.0), 13.6),
        with_alpha(ENGRAVE, 0.3),
    );
    c.fill_with(
        Circle::new(at, 13.6),
        vgrad(at.y - 13.6, at.y + 13.6, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(at, 13.0), 1.0, GOLD_SHADE);
    c.fill_with(
        Circle::new(at, 10.6),
        Brush::Gradient(
            Gradient::new_linear(at - Vec2::new(8.0, 8.0), at + Vec2::new(8.0, 8.0)).with_stops([
                t.knob_bottom,
                t.knob_top,
                t.knob_bottom,
            ]),
        ),
    );
    let mut marks = BezPath::new();
    for r in [3.4, 6.2, 9.0] {
        marks.extend(arc_path(at, r, 0.0, std::f64::consts::TAU));
    }
    c.stroke(
        &marks.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(GOLD_SHADE, 0.75)),
    );
    c.stroke(
        &Line::new(on(at, 7.0, n), on(at, 11.0, n)).into(),
        &round_stroke(3.2),
        &solid(t.knob_pointer),
    );
}

/// A window milled into the plate: a chamfer dark above and bright below.
fn recess(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.6), 4.0),
        2.4,
        vgrad(r.y0, r.y1, rgb(0x6c, 0x54, 0x24), GOLD_LIGHT),
    );
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.2), 3.0), 0.8, ENGRAVE);
}

fn bronze_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r.inset(1.8), 3.0),
        vgrad(r.y0, r.y1, rgb(0x70, 0x58, 0x28), GOLD_LIGHT),
    );
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
}

// ---- Observatory ----

const BRASS: Color = rgb(0xe4, 0xb8, 0x58);
const BRASS_LIGHT: Color = rgb(0xff, 0xe8, 0xac);
const BRASS_DARK: Color = rgb(0x74, 0x54, 0x1c);
const STAR: Color = rgb(0xf4, 0xf6, 0xff);
const NIGHT: Color = rgb(0x06, 0x0c, 0x26);

/// A night sky over a brass-fitted observatory.
fn observatory() -> Look {
    let top = rgb(0x0a, 0x14, 0x38);
    let mut t = skin_base(
        top,
        rgb(0x16, 0x26, 0x54),
        rgb(0xf8, 0xf0, 0xd8),
        rgb(0xd4, 0xdc, 0xf4),
        NIGHT,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = BRASS.with_alpha(0.7);
    t.screw_light = BRASS_LIGHT;
    t.screw_dark = BRASS_DARK;
    t.knob_top = rgb(0x20, 0x30, 0x64);
    t.knob_bottom = rgb(0x06, 0x0a, 0x1e);
    t.knob_pointer = BRASS_LIGHT;
    t.lcd = rgb(0x03, 0x06, 0x16);
    t.button = rgb(0x0a, 0x10, 0x2c);
    t.led_off = rgb(0x4c, 0x3c, 0x20);
    t.name_size = 15.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(brass_limb),
        surface: Surface::Custom(star_chart),
        picture: Some(dome),
        lettering: Lettering::Custom {
            caption: BRASS,
            name: brass_name,
            section: chart_title,
        },
        knobs: Knobs::Custom(astrolabe),
        windows: Windows::Custom(brass_frame),
        button: Some(brass_key),
        lcd_text: BRASS_LIGHT,
        lcd_muted: rgb(0x8c, 0xa4, 0xe4),
        button_text: rgb(0xf8, 0xec, 0xc8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = BRASS;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, BRASS, style)
}

/// The great circles of a star chart and its stars.
fn star_chart(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.push_clip(&r.into());
    let pole = pt(r.x0 + r.width() * 0.72, r.y1 + 120.0);
    let mut circles = BezPath::new();
    for radius in [170.0, 250.0, 330.0, 420.0] {
        circles.extend(arc_path(pole, radius, 3.3, 2.8));
    }
    for i in 0..9u32 {
        let a = 3.5 + 0.3 * f64::from(i);
        let d = Vec2::new(a.cos(), a.sin());
        circles.move_to(pole + d * 150.0);
        circles.line_to(pole + d * 560.0);
    }
    c.stroke(
        &circles.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(BRASS, 0.15)),
    );
    let (mut faint, mut bright) = (BezPath::new(), BezPath::new());
    for (i, at) in crate::skin_paint::scatter(r, (r.area() / 1500.0) as u32, 83)
        .into_iter()
        .enumerate()
    {
        let p = if i.is_multiple_of(6) {
            &mut bright
        } else {
            &mut faint
        };
        p.move_to(at);
        p.line_to(at + Vec2::new(0.1, 0.0));
    }
    c.stroke(
        &faint.into(),
        &round_stroke(1.0),
        &solid(with_alpha(STAR, 0.3)),
    );
    c.stroke(
        &bright.into(),
        &round_stroke(2.0),
        &solid(with_alpha(STAR, 0.45)),
    );
    c.pop_clip();
}

/// The brass limb of an instrument, divided in degrees.
fn brass_limb(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(r.x0, r.x1, [BRASS_DARK, BRASS_LIGHT, BRASS, BRASS_DARK]),
    );
    let inner = if left { r.x1 } else { r.x0 };
    let way = if left { -1.0 } else { 1.0 };
    let mut marks = BezPath::new();
    let mut y = r.y0 + 4.0;
    let mut i = 0u32;
    while y < r.y1 {
        let long = if i.is_multiple_of(5) { 7.0 } else { 3.5 };
        marks.move_to(pt(inner, y));
        marks.line_to(pt(inner + way * long, y));
        y += 4.0;
        i += 1;
    }
    c.stroke(
        &marks.into(),
        &Stroke::new(0.8),
        &solid(rgb(0x2c, 0x1c, 0x04)),
    );
}

/// The dome on its drum with the slit open and the telescope looking out, under a crescent
/// moon, a constellation and a planet on its orbit.
fn dome(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |x: f64, y: f64| pt(area.x0 + x * w, area.y0 + y * h);
    let k = (w / 80.0).min(h / 230.0);
    // A crescent: a disc bitten by the colour of the sky.
    let moon = at(0.74, 0.09);
    c.fill_with(Circle::new(moon, 13.0 * k), with_alpha(BRASS_LIGHT, 0.14));
    c.fill_with(Circle::new(moon, 9.0 * k), BRASS_LIGHT);
    c.fill_with(
        Circle::new(moon + Vec2::new(-4.6, -2.6) * k, 8.2 * k),
        rgb(0x0c, 0x18, 0x40),
    );
    // A constellation.
    let stars = [
        at(0.10, 0.07),
        at(0.27, 0.13),
        at(0.21, 0.23),
        at(0.44, 0.27),
        at(0.56, 0.20),
    ];
    let mut lines = BezPath::new();
    lines.move_to(stars[0]);
    for s in &stars[1..] {
        lines.line_to(*s);
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(STAR, 0.45)),
    );
    let mut points = BezPath::new();
    for (i, s) in stars.into_iter().enumerate() {
        points.extend(diamond(s, if i.is_multiple_of(2) { 3.4 } else { 2.2 } * k));
    }
    c.fill_with(points, STAR);
    // The telescope, out of the slit.
    let pivot = at(0.5, 0.62);
    let dir = Vec2::new(0.56, -0.83);
    let side = Vec2::new(-dir.y, dir.x);
    let tube = |from: f64, to: f64, half: f64| {
        polygon(&[
            pivot + dir * from * k + side * half * k,
            pivot + dir * to * k + side * half * k,
            pivot + dir * to * k - side * half * k,
            pivot + dir * from * k - side * half * k,
        ])
    };
    // The dome.
    let base = at(0.0, 0.70).y;
    let radius = w * 0.48;
    let middle = pt(area.center().x, base);
    let mut cap = arc_path(middle, radius, std::f64::consts::PI, std::f64::consts::PI);
    cap.close_path();
    c.fill_with(
        cap.clone(),
        across(
            middle.x - radius,
            middle.x + radius,
            [
                rgb(0x50, 0x60, 0x90),
                rgb(0xd8, 0xe0, 0xf4),
                rgb(0x58, 0x68, 0x98),
                rgb(0x1c, 0x28, 0x54),
            ],
        ),
    );
    let mut ribs = BezPath::new();
    for squeeze in [0.72, 0.36] {
        for side_of in [-1.0, 1.0] {
            ribs.move_to(pt(middle.x, base - radius));
            ribs.quad_to(
                pt(
                    middle.x + side_of * radius * squeeze * 1.25,
                    base - radius * 0.8,
                ),
                pt(middle.x + side_of * radius * squeeze, base),
            );
        }
    }
    c.stroke(
        &ribs.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(NIGHT, 0.55)),
    );
    let slit = polygon(&[
        pt(middle.x - 3.0 * k, base - radius * 0.42),
        pt(middle.x + 8.0 * k, base - radius + 1.0),
        pt(middle.x + 23.0 * k, base - radius * 0.86),
        pt(middle.x + 9.0 * k, base - radius * 0.32),
    ]);
    c.fill_with(slit.clone(), NIGHT);
    c.stroke(&slit.into(), &Stroke::new(1.2), &solid(BRASS));
    c.fill_with(tube(-6.0, 30.0, 6.0), BRASS);
    c.fill_with(tube(30.0, 48.0, 8.0), BRASS_LIGHT);
    c.fill_with(tube(20.0, 25.0, 7.2), BRASS_DARK);
    c.fill_with(tube(48.0, 51.0, 9.0), BRASS_DARK);
    // The ring it turns on and the drum below, in dressed stone.
    let drum = Rect::from_points(at(0.05, 0.70), at(0.95, 0.84));
    c.fill_with(
        drum,
        across(
            drum.x0,
            drum.x1,
            [
                rgb(0x60, 0x66, 0x84),
                rgb(0xa8, 0xac, 0xc4),
                rgb(0x34, 0x38, 0x58),
            ],
        ),
    );
    let mut stones = BezPath::new();
    for (row, y) in [0.735, 0.775, 0.815].into_iter().enumerate() {
        stones.move_to(at(0.05, y));
        stones.line_to(at(0.95, y));
        for i in 0..5 {
            let x = 0.12 + f64::from(i) * 0.18 + if row.is_multiple_of(2) { 0.0 } else { 0.09 };
            stones.move_to(at(x, y - 0.035));
            stones.line_to(at(x, y));
        }
    }
    c.stroke(
        &stones.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(NIGHT, 0.6)),
    );
    c.fill_with(Rect::from_points(at(0.0, 0.69), at(1.0, 0.712)), BRASS);
    let mut door = arc_path(
        at(0.5, 0.79),
        7.0 * k,
        std::f64::consts::PI,
        std::f64::consts::PI,
    );
    door.line_to(at(0.5, 0.84) + Vec2::new(7.0 * k, 0.0));
    door.line_to(at(0.5, 0.84) - Vec2::new(7.0 * k, 0.0));
    door.close_path();
    c.fill_with(door, BRASS_LIGHT);
    // An orrery below: orbits and a planet.
    let sun = at(0.5, 0.93);
    let mut orbits = BezPath::new();
    for (rx, ry) in [(0.22, 8.0), (0.36, 13.0), (0.49, 17.0)] {
        let ring = vello::kurbo::Ellipse::new(sun, (w * rx, ry * k), 0.0);
        orbits.extend(vello::kurbo::Shape::path_elements(&ring, 0.1));
    }
    c.stroke(
        &orbits.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(BRASS, 0.7)),
    );
    c.fill_with(Circle::new(sun, 5.0 * k), BRASS_LIGHT);
    c.fill_with(
        Circle::new(sun + Vec2::new(-w * 0.34, 4.0 * k), 3.0 * k),
        STAR,
    );
    c.fill_with(
        Circle::new(sun + Vec2::new(w * 0.22, -1.0), 2.2 * k),
        rgb(0xe8, 0x80, 0x58),
    );
}

fn brass_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, BRASS_DARK, Vec2::new(0.9, 1.3));
}

/// A heading over a brass rule ending in a star.
fn chart_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, s.rect.x0, BRASS_LIGHT);
    let y = s.rect.y0 + 10.5;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1 - 7.0, y)),
        0.9,
        BRASS,
    );
    let at = pt(s.rect.x1 - 4.0, y);
    let mut star = diamond(at, 2.0);
    star.move_to(at + Vec2::new(-4.0, 0.0));
    star.line_to(at + Vec2::new(4.0, 0.0));
    star.move_to(at + Vec2::new(0.0, -4.0));
    star.line_to(at + Vec2::new(0.0, 4.0));
    c.fill_with(star.clone(), BRASS_LIGHT);
    c.stroke(&star.into(), &Stroke::new(0.8), &solid(BRASS_LIGHT));
}

/// A graduated brass ring round a blue face, with a rule across it for a pointer.
fn astrolabe(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    if let Some(arc) = value_arc(at, 18.0, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.8), 14.6),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 14.6),
        vgrad(at.y - 14.6, at.y + 14.6, BRASS_LIGHT, BRASS_DARK),
    );
    let mut degrees = BezPath::new();
    for i in 0..36u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 36.0;
        let d = Vec2::new(a.cos(), a.sin());
        degrees.move_to(at + d * if i.is_multiple_of(3) { 10.8 } else { 12.2 });
        degrees.line_to(at + d * 14.0);
    }
    c.stroke(
        &degrees.into(),
        &Stroke::new(0.6),
        &solid(rgb(0x2c, 0x1c, 0x04)),
    );
    c.fill_with(
        Circle::new(at, 10.6),
        vgrad(at.y - 10.6, at.y + 10.6, t.knob_top, t.knob_bottom),
    );
    // The rule: from a short tail to a pointed tip over the value.
    let a = KNOB_START + n * KNOB_SWEEP;
    let dir = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-dir.y, dir.x);
    c.fill_with(
        polygon(&[
            at + dir * 14.2,
            at + side * 2.4,
            at - dir * 7.0,
            at - side * 2.4,
        ]),
        t.knob_pointer,
    );
    c.fill_with(Circle::new(at, 2.2), BRASS_DARK);
}

/// A brass ring frame held by a screw at each corner.
fn brass_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.5), 5.0),
        2.2,
        vgrad(r.y0, r.y1, BRASS_LIGHT, BRASS_DARK),
    );
    c.stroke_with(RoundedRect::from_rect(r.inset(-1.8), 3.5), 0.7, BRASS);
    let mut screws = BezPath::new();
    for x in [r.x0, r.x1] {
        for y in [r.y0, r.y1] {
            screws.move_to(pt(x, y));
            screws.line_to(pt(x + 0.1, y));
        }
    }
    c.stroke(&screws.into(), &round_stroke(3.8), &solid(BRASS_LIGHT));
}

fn brass_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = r.height() / 2.0;
    c.fill_with(
        RoundedRect::from_rect(r.inset(1.8), round + 1.8),
        vgrad(r.y0, r.y1, BRASS_LIGHT, BRASS_DARK),
    );
    c.fill_with(RoundedRect::from_rect(r, round), t.button);
}

// ---- Onyx ----

const GOLD: Color = rgb(0xdc, 0xae, 0x48);
const GOLD_BRIGHT: Color = rgb(0xff, 0xe6, 0x9c);
const GOLD_DEEP: Color = rgb(0x6c, 0x4c, 0x10);
const ONYX: Color = rgb(0x06, 0x06, 0x08);

/// Polished black stone run through with gold.
fn onyx() -> Look {
    let top = rgb(0x0a, 0x0a, 0x0c);
    let mut t = skin_base(
        top,
        rgb(0x17, 0x14, 0x12),
        rgb(0xfa, 0xf2, 0xdc),
        rgb(0xe4, 0xd8, 0xbc),
        ONYX,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = GOLD.with_alpha(0.6);
    t.screw_light = GOLD_BRIGHT;
    t.screw_dark = GOLD_DEEP;
    t.bevel_light = Color::from_rgba8(255, 220, 140, 46);
    t.knob_top = rgb(0x46, 0x42, 0x44);
    t.knob_bottom = rgb(0x02, 0x02, 0x04);
    t.knob_pointer = GOLD_BRIGHT;
    t.lcd = rgb(0x02, 0x02, 0x03);
    t.button = rgb(0x0e, 0x0c, 0x0c);
    t.led_off = rgb(0x46, 0x36, 0x16);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(veined_ends),
        surface: Surface::Custom(gold_veins),
        picture: Some(obelisk),
        lettering: Lettering::Custom {
            caption: GOLD,
            name: gold_name,
            section: diamond_title,
        },
        knobs: Knobs::Custom(cabochon),
        windows: Windows::Custom(gold_hairlines),
        button: Some(chamfered_key),
        lcd_text: GOLD_BRIGHT,
        lcd_muted: rgb(0xb4, 0x9c, 0x70),
        button_text: rgb(0xf8, 0xec, 0xc8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = GOLD;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, GOLD, style)
}

/// Adds a jagged vein from `at` with the given step, and a branch off it.
fn vein(path: &mut BezPath, at: Point, step: Vec2, pieces: u32, seed: u64) {
    let shakes = crate::skin_paint::scatter(Rect::new(-9.0, -7.0, 9.0, 7.0), pieces, seed);
    let mut p = at;
    path.move_to(p);
    let mut fork = at;
    for (i, shake) in shakes.into_iter().enumerate() {
        p += step + shake.to_vec2();
        path.line_to(p);
        if i as u32 == pieces / 2 {
            fork = p;
        }
    }
    path.move_to(fork);
    path.line_to(fork + Vec2::new(step.y * 0.9, step.x * 0.3 + 5.0));
    path.line_to(fork + Vec2::new(step.y * 1.3 + 9.0, step.x * 0.5 + 16.0));
}

/// Gold running through the stone, with pale clouds in its depth.
fn gold_veins(c: &mut DisplayList, _: &Theme, r: Rect) {
    for (fx, fy, radius, seed) in [
        (0.28, 0.9, 70.0, 4u64),
        (0.66, 0.2, 90.0, 9),
        (0.95, 0.8, 60.0, 15),
    ] {
        let at = pt(r.x0 + r.width() * fx, r.y0 + r.height() * fy);
        c.fill_with(
            crate::skin_paint::contour(at, radius, 0.35, seed),
            with_alpha(rgb(0xb0, 0xa0, 0x90), 0.045),
        );
    }
    let mut veins = BezPath::new();
    let w = r.width();
    vein(
        &mut veins,
        pt(r.x0 + w * 0.16, r.y1),
        Vec2::new(17.0, -13.0),
        10,
        3,
    );
    vein(
        &mut veins,
        pt(r.x0 + w * 0.52, r.y0),
        Vec2::new(19.0, 16.0),
        12,
        7,
    );
    vein(
        &mut veins,
        pt(r.x1, r.y0 + r.height() * 0.24),
        Vec2::new(-13.0, 18.0),
        9,
        11,
    );
    vein(
        &mut veins,
        pt(r.x0 + w * 0.12, r.y0 + r.height() * 0.2),
        Vec2::new(10.0, -8.0),
        8,
        19,
    );
    let veins: crate::canvas::Geom = veins.into();
    c.stroke(&veins, &Stroke::new(4.0), &solid(with_alpha(GOLD, 0.07)));
    c.stroke(&veins, &Stroke::new(0.9), &solid(with_alpha(GOLD, 0.34)));
}

/// A polished end of the same stone, banded with gold.
fn veined_ends(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, across(r.x0, r.x1, [ONYX, rgb(0x34, 0x30, 0x30), ONYX]));
    let mut veins = BezPath::new();
    let x = if left { r.x0 } else { r.x1 };
    let way = if left { 1.0 } else { -1.0 };
    let mut y = r.y0 + 52.0;
    while y < r.y1 - 20.0 {
        veins.move_to(pt(x, y));
        veins.line_to(pt(x + way * 6.0, y - 12.0));
        veins.line_to(pt(x + way * 9.0, y - 16.0));
        veins.line_to(pt(x + way * 16.0, y - 34.0));
        y += 76.0;
    }
    c.stroke(&veins.into(), &Stroke::new(1.0), &solid(GOLD));
    let inner = if left { r.x1 - 1.5 } else { r.x0 + 1.5 };
    c.stroke_with(Line::new(pt(inner, r.y0), pt(inner, r.y1)), 1.2, GOLD);
}

/// A faceted obelisk of the stone on a stepped plinth, gold veins across it and a gold
/// cap catching the light.
fn obelisk(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |x: f64, y: f64| pt(area.x0 + x * w, area.y0 + y * h);
    // A sunburst behind the point.
    let apex = at(0.5, 0.11);
    let mut rays = BezPath::new();
    for i in 0..=12u32 {
        let a = std::f64::consts::PI * (0.92 + 0.097 * f64::from(i));
        let d = Vec2::new(a.cos(), a.sin());
        let long = if i.is_multiple_of(2) { 0.48 } else { 0.34 };
        rays.move_to(apex + Vec2::new(0.0, 14.0) + d * w * 0.2);
        rays.line_to(apex + Vec2::new(0.0, 14.0) + d * w * long);
    }
    c.stroke(
        &rays.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(GOLD, 0.8)),
    );
    // Two faces of the shaft: one in the light, one in shade.
    let lit = polygon(&[at(0.5, 0.11), at(0.5, 0.80), at(0.24, 0.80), at(0.34, 0.24)]);
    let shade = polygon(&[at(0.5, 0.11), at(0.66, 0.24), at(0.76, 0.80), at(0.5, 0.80)]);
    c.fill_with(
        lit.clone(),
        across(
            at(0.24, 0.0).x,
            at(0.5, 0.0).x,
            [rgb(0x2c, 0x28, 0x2a), rgb(0x6c, 0x64, 0x64)],
        ),
    );
    c.fill_with(
        shade.clone(),
        across(
            at(0.5, 0.0).x,
            at(0.76, 0.0).x,
            [rgb(0x24, 0x20, 0x22), rgb(0x0c, 0x0a, 0x0c)],
        ),
    );
    // Veins that flow aslant through both faces.
    let mut veins = BezPath::new();
    veins.move_to(at(0.27, 0.70));
    veins.curve_to(at(0.40, 0.66), at(0.36, 0.54), at(0.50, 0.50));
    veins.curve_to(at(0.58, 0.47), at(0.55, 0.38), at(0.67, 0.32));
    veins.move_to(at(0.42, 0.80));
    veins.curve_to(at(0.52, 0.72), at(0.62, 0.74), at(0.74, 0.66));
    let veins: crate::canvas::Geom = veins.into();
    c.stroke(&veins, &Stroke::new(3.4), &solid(with_alpha(GOLD, 0.25)));
    c.stroke(&veins, &Stroke::new(0.9), &solid(GOLD_BRIGHT));
    let mut fine = BezPath::new();
    fine.move_to(at(0.36, 0.61));
    fine.quad_to(at(0.30, 0.52), at(0.34, 0.45));
    fine.move_to(at(0.58, 0.45));
    fine.quad_to(at(0.66, 0.52), at(0.70, 0.55));
    c.stroke(&fine.into(), &Stroke::new(0.6), &solid(GOLD));
    // The gilded point.
    c.fill_with(
        polygon(&[at(0.5, 0.11), at(0.5, 0.24), at(0.34, 0.24)]),
        GOLD_BRIGHT,
    );
    c.fill_with(
        polygon(&[at(0.5, 0.11), at(0.66, 0.24), at(0.5, 0.24)]),
        GOLD_DEEP,
    );
    let mut edges = lit;
    edges.extend(shade);
    c.stroke(&edges.into(), &Stroke::new(0.9), &solid(GOLD));
    // The plinth.
    for (half, top, foot) in [(0.34, 0.80, 0.86), (0.42, 0.86, 0.92), (0.5, 0.92, 0.985)] {
        let step = Rect::from_points(at(0.5 - half, top), at(0.5 + half, foot));
        c.fill_with(step, vgrad(step.y0, step.y1, rgb(0x34, 0x2e, 0x2e), ONYX));
        c.stroke_with(
            Line::new(pt(step.x0, step.y0), pt(step.x1, step.y0)),
            1.4,
            GOLD,
        );
    }
    c.fill_with(diamond(at(0.5, 0.89), 4.0), GOLD_BRIGHT);
}

fn gold_name(c: &mut DisplayList, _: &Theme, mut run: TextRun) {
    run.color = GOLD_BRIGHT;
    shadowed(c, run, GOLD_DEEP, Vec2::new(0.0, 1.4));
}

/// A gold heading over a hairline with a diamond in its middle.
fn diamond_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, s.rect.x0, GOLD);
    let y = s.rect.y0 + 10.5;
    let mid = (s.rect.x0 + s.rect.x1) / 2.0;
    let mut lines = BezPath::new();
    for (a, b) in [(s.rect.x0, mid - 6.0), (mid + 6.0, s.rect.x1)] {
        lines.move_to(pt(a, y));
        lines.line_to(pt(b, y));
    }
    c.stroke(&lines.into(), &Stroke::new(0.8), &solid(GOLD));
    c.fill_with(diamond(pt(mid, y), 3.0), GOLD_BRIGHT);
}

/// A polished dome of the black stone in a thin gold setting.
fn cabochon(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.8),
        &solid(with_alpha(GOLD, 0.4)),
    );
    if let Some(arc) = value_arc(at, 17.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 3.0), 13.6),
        with_alpha(Color::BLACK, 0.6),
    );
    c.fill_with(
        Circle::new(at, 13.6),
        vgrad(at.y - 13.6, at.y + 13.6, GOLD_BRIGHT, GOLD_DEEP),
    );
    c.fill_with(
        Circle::new(at, 12.0),
        Brush::Gradient(
            Gradient::new_radial(at - Vec2::new(4.0, 5.0), 17.0_f32)
                .with_stops([t.knob_top, t.knob_bottom]),
        ),
    );
    c.stroke(
        &arc_path(at, 9.4, std::f64::consts::PI * 1.08, 1.1).into(),
        &round_stroke(1.4),
        &solid(with_alpha(Color::WHITE, 0.4)),
    );
    c.stroke(
        &Line::new(on(at, 4.0, n), on(at, 10.6, n)).into(),
        &round_stroke(2.2),
        &solid(t.knob_pointer),
    );
    c.fill_with(diamond(on(at, 0.0, n), 2.4), GOLD);
}

/// Two hairlines of gold with a square of it at each corner.
fn gold_hairlines(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r.inset(0.4), 1.2, GOLD);
    c.stroke_with(r.inset(-2.2), 0.6, with_alpha(GOLD, 0.65));
    let mut corners = BezPath::new();
    for x in [r.x0, r.x1] {
        for y in [r.y0, r.y1] {
            corners.extend(diamond(pt(x, y), 2.8));
        }
    }
    c.fill_with(corners, GOLD_BRIGHT);
}

/// A black key with its corners cut and a gold edge.
fn chamfered_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let k = 4.0;
    let shape = polygon(&[
        pt(r.x0 + k, r.y0),
        pt(r.x1 - k, r.y0),
        pt(r.x1, r.y0 + k),
        pt(r.x1, r.y1 - k),
        pt(r.x1 - k, r.y1),
        pt(r.x0 + k, r.y1),
        pt(r.x0, r.y1 - k),
        pt(r.x0, r.y0 + k),
    ]);
    c.fill_with(shape.clone(), t.button);
    c.stroke(&shape.into(), &Stroke::new(1.0), &solid(GOLD));
}
