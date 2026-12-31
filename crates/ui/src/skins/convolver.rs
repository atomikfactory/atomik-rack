//! The skins of the Convolution Reverb: Hardware, Blueprint and Cavern.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::{contour, scatter};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.convolver";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Blueprint => Some(blueprint()),
        SkinId::Cavern => Some(cavern()),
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

/// A dot of radius `r` at each of `points`, as one path.
fn dots(points: impl IntoIterator<Item = Point>, r: f64) -> BezPath {
    let mut p = BezPath::new();
    for at in points {
        p.extend(Circle::new(at, r).path_elements(0.2));
    }
    p
}

// ---- Hardware: the architect's instrument ----

const SEPIA: Color = rgb(0x4a, 0x36, 0x1e);
const RED_INK: Color = rgb(0x84, 0x24, 0x0c);
const BRASS: Color = rgb(0xb8, 0x90, 0x48);
const IVORY: Color = rgb(0xf6, 0xef, 0xda);

/// Ivory with fine engraving: graduated rules along the edges, a protractor and dividers at the
/// right, brass-collared knobs.
fn hardware() -> Look {
    let top = rgb(0xf4, 0xec, 0xd6);
    let mut t = skin_base(
        top,
        rgb(0xe4, 0xd8, 0xbc),
        rgb(0x24, 0x18, 0x0c),
        rgb(0x3e, 0x2e, 0x1a),
        rgb(0xc8, 0xa8, 0x66),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = SEPIA.with_alpha(0.75);
    t.screw_light = rgb(0xf8, 0xe4, 0xac);
    t.screw_dark = rgb(0x7c, 0x5c, 0x26);
    t.knob_track = rgb(0x8c, 0x74, 0x48);
    t.lcd = rgb(0xfc, 0xf8, 0xea);
    t.button = IVORY;
    t.led_off = rgb(0xb0, 0x9c, 0x78);
    let mut style = PanelStyle {
        ears: Ears::Custom(brass_rule),
        surface: Surface::Custom(engraving),
        lettering: Lettering::Custom {
            caption: RED_INK,
            name: engraved_name,
            section: dimension_title,
        },
        knobs: Knobs::Custom(vernier_knob),
        windows: Windows::Custom(double_rule),
        button: Some(ivory_key),
        lcd_text: RED_INK,
        lcd_muted: rgb(0x5c, 0x48, 0x2c),
        button_text: rgb(0x2c, 0x1c, 0x0c),
        ..crate::skin::gear_style()
    };
    style.display.series = [
        rgb(0x1c, 0x44, 0x74),
        rgb(0x8c, 0x2a, 0x0a),
        rgb(0x1c, 0x5c, 0x1c),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x0c, 0x3c),
        rgb(0x5c, 0x46, 0x00),
    ];
    style.display.rule = SEPIA.with_alpha(0.45);
    // A blue ink of its own for the values, red ink for the lettering.
    Look::new(t, rgb(0x14, 0x3c, 0x74), style)
}

fn engraved_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut lip = run.clone();
    lip.pos += Vec2::new(0.8, 1.0);
    lip.color = Color::WHITE;
    c.text(&lip);
    c.text(&run);
}

/// A title over a hairline with a tick at each end, like a dimension.
fn dimension_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.4;
    let mut p = BezPath::new();
    p.move_to(pt(s.rect.x0, y));
    p.line_to(pt(s.rect.x1, y));
    for x in [s.rect.x0, s.rect.x1] {
        p.move_to(pt(x - 2.0, y + 2.0));
        p.line_to(pt(x + 2.0, y - 2.0));
    }
    c.stroke(&p.into(), &Stroke::new(0.6), &solid(SEPIA));
}

/// Graduations along both long edges and an engraved protractor with dividers at the right.
fn engraving(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut marks = BezPath::new();
    let mut x = r.x0 + 6.0;
    let mut i = 0u32;
    while x < r.x1 - 4.0 {
        let long = if i.is_multiple_of(10) {
            4.2
        } else if i.is_multiple_of(5) {
            3.0
        } else {
            1.8
        };
        marks.move_to(pt(x, r.y1 - 1.0));
        marks.line_to(pt(x, r.y1 - 1.0 - long));
        x += 3.6;
        i += 1;
    }
    c.stroke(
        &marks.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(SEPIA, 0.6)),
    );
    if r.height() < 40.0 {
        return;
    }
    let at = pt(r.x1 - 92.0, r.y1 - 9.0);
    let big = (r.height() - 15.0).max(10.0);
    let half = std::f64::consts::PI;
    let mut curves = BezPath::new();
    for k in [1.0, 0.86, 0.6, 0.18] {
        curves.extend(arc_path(at, big * k, half, half).path_elements(0.1));
    }
    let mut spokes = BezPath::new();
    for i in 0..=36u32 {
        let a = half + f64::from(i) * half / 36.0;
        let d = Vec2::new(a.cos(), a.sin());
        let inner = if i % 6 == 0 { 0.2 } else { 0.9 };
        spokes.move_to(at + d * big * inner);
        spokes.line_to(at + d * big);
    }
    spokes.move_to(at - Vec2::new(big + 8.0, 0.0));
    spokes.line_to(at + Vec2::new(big + 8.0, 0.0));
    c.stroke(
        &curves.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(SEPIA, 0.7)),
    );
    c.stroke(
        &spokes.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(SEPIA, 0.55)),
    );
    // The dividers.
    let hinge = pt(r.x1 - 24.0, r.y0 + 9.0);
    let mut legs = BezPath::new();
    for dx in [-12.0, 10.0] {
        legs.move_to(hinge);
        legs.line_to(pt(hinge.x + dx, r.y1 - 10.0));
    }
    legs.move_to(hinge);
    legs.line_to(hinge - Vec2::new(0.0, 6.0));
    c.stroke(&legs.into(), &round_stroke(2.0), &solid(BRASS));
    c.stroke(
        &arc_path(hinge, r.height() * 0.45, 1.25, 0.66).into(),
        &Stroke::new(0.9),
        &solid(BRASS),
    );
    c.fill_with(Circle::new(hinge, 3.2), BRASS);
    c.stroke_with(Circle::new(hinge, 3.2), 0.8, SEPIA);
}

/// A brass scale down the ear.
fn brass_rule(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let (edge, out) = if left {
        (r.x1 - 0.5, -1.0)
    } else {
        (r.x0 + 0.5, 1.0)
    };
    let mut marks = BezPath::new();
    let mut y = r.y0 + 3.0;
    let mut i = 0u32;
    while y < r.y1 {
        marks.move_to(pt(edge, y));
        marks.line_to(pt(
            edge + out * if i.is_multiple_of(5) { 6.0 } else { 3.0 },
            y,
        ));
        y += 3.0;
        i += 1;
    }
    marks.move_to(pt(edge, r.y0));
    marks.line_to(pt(edge, r.y1));
    c.stroke(&marks.into(), &Stroke::new(0.8), &solid(SEPIA));
}

/// An ivory face in a brass collar, finely graduated, with a needle of a pointer.
fn vernier_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut marks = BezPath::new();
    for i in 0..=30u32 {
        let k = f64::from(i) / 30.0;
        marks.move_to(on(at, 16.6, k));
        marks.line_to(on(at, if i % 5 == 0 { 19.8 } else { 18.4 }, k));
    }
    c.stroke(&marks.into(), &Stroke::new(0.6), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.2, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 2.4), 13.4),
        with_alpha(SEPIA, 0.3),
    );
    c.fill_with(
        Circle::new(at, 13.4),
        vgrad(
            at.y - 13.4,
            at.y + 13.4,
            rgb(0xf4, 0xdc, 0x9c),
            rgb(0x86, 0x62, 0x28),
        ),
    );
    c.fill_with(Circle::new(at, 10.6), IVORY);
    c.stroke_with(Circle::new(at, 10.6), 0.6, SEPIA);
    c.stroke_with(Circle::new(at, 7.4), 0.5, with_alpha(SEPIA, 0.45));
    c.stroke(
        &Line::new(on(at, -4.0, n), on(at, 12.0, n)).into(),
        &round_stroke(1.6),
        &solid(rgb(0x14, 0x0e, 0x06)),
    );
    c.fill_with(Circle::new(at, 2.2), BRASS);
}

/// Two engraved hairlines.
fn double_rule(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r.inset(-0.2), 1.0, SEPIA);
    c.stroke_with(r.inset(2.4), 0.5, with_alpha(SEPIA, 0.7));
}

/// An ivory key with a hairline rim.
fn ivory_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.2), 1.5),
        with_alpha(SEPIA, 0.4),
    );
    c.fill_with(RoundedRect::from_rect(r, 1.5), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 1.5), 0.8, SEPIA);
}

// ---- Blueprint ----

const PRINT: Color = rgb(0xf0, 0xf8, 0xff);
const PRINT_DIM: Color = rgb(0xb4, 0xd4, 0xf4);
const PRUSSIAN: Color = rgb(0x0a, 0x30, 0x66);

/// Drafting blue ruled in white: the plan of a hall at the right, knobs and keys as drawings.
fn blueprint() -> Look {
    let top = rgb(0x12, 0x50, 0x96);
    let mut t = skin_base(
        top,
        rgb(0x0c, 0x3c, 0x78),
        PRINT,
        rgb(0xdc, 0xec, 0xfc),
        rgb(0x08, 0x2c, 0x5c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = PRINT.with_alpha(0.75);
    t.warning = rgb(0xff, 0xdc, 0x90);
    t.screw_light = rgb(0xdc, 0xe8, 0xf8);
    t.screw_dark = rgb(0x34, 0x5c, 0x94);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 34);
    t.knob_track = rgb(0x06, 0x22, 0x4a);
    t.lcd = PRUSSIAN;
    t.button = PRUSSIAN;
    t.led_off = rgb(0x3c, 0x64, 0x9c);
    let mut style = PanelStyle {
        ears: Ears::Custom(print_margin),
        surface: Surface::Custom(floor_plan),
        lettering: Lettering::Custom {
            caption: PRINT_DIM,
            name: print_name,
            section: arrow_title,
        },
        knobs: Knobs::Custom(drawn_knob),
        windows: Windows::Custom(crop_marks),
        button: Some(drawn_key),
        lcd_text: PRINT,
        lcd_muted: PRINT_DIM,
        button_text: PRINT,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = PRINT;
    style.display.rule = PRINT_DIM.with_alpha(0.45);
    Look::new(t, rgb(0xff, 0xf0, 0xb0), style)
}

fn print_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title over a dimension line with arrowheads.
fn arrow_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, PRINT);
    let y = s.rect.y0 + 11.0;
    let (a, b) = (s.rect.x0, s.rect.x1);
    let mut line = BezPath::new();
    line.move_to(pt(a, y));
    line.line_to(pt(b, y));
    for x in [a, b] {
        line.move_to(pt(x, y - 3.4));
        line.line_to(pt(x, y + 2.0));
    }
    c.stroke(&line.into(), &Stroke::new(0.6), &solid(PRINT_DIM));
    let mut heads = BezPath::new();
    for (tip, back) in [(a, 5.0), (b, -5.0)] {
        heads.move_to(pt(tip, y));
        heads.line_to(pt(tip + back, y - 1.8));
        heads.line_to(pt(tip + back, y + 1.8));
        heads.close_path();
    }
    c.fill_with(heads, PRINT);
}

/// Squared paper and the plan of a concert hall drawn at the right.
fn floor_plan(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut fine, mut bold) = (BezPath::new(), BezPath::new());
    let mut x = r.x0;
    let mut i = 0u32;
    while x < r.x1 {
        let p = if i.is_multiple_of(5) {
            &mut bold
        } else {
            &mut fine
        };
        p.move_to(pt(x, r.y0));
        p.line_to(pt(x, r.y1));
        x += 10.0;
        i += 1;
    }
    let mut y = r.y0 + 8.0;
    while y < r.y1 {
        fine.move_to(pt(r.x0, y));
        fine.line_to(pt(r.x1, y));
        y += 10.0;
    }
    c.stroke(
        &fine.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(PRINT, 0.08)),
    );
    c.stroke(
        &bold.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(PRINT, 0.14)),
    );
    if r.height() < 40.0 {
        return;
    }
    let (x0, x1) = (r.x1 - 164.0, r.x1 - 16.0);
    let (y0, y1) = (r.y0 + 6.0, r.y1 - 12.0);
    let mid = (y0 + y1) / 2.0;
    c.fill_with(
        Rect::new(x0 - 8.0, y0 - 4.0, x1 + 10.0, y1 + 10.0),
        with_alpha(PRUSSIAN, 0.55),
    );
    // Walls: a stage end on the left, a round back on the right.
    let mut walls = BezPath::new();
    for (grow, apse) in [(0.0, 0.0), (3.0, 3.0)] {
        walls.move_to(pt(x0 - grow, y0 - grow));
        walls.line_to(pt(x1 - 26.0, y0 - grow));
        walls.curve_to(
            pt(x1 + 8.0 + apse, y0 - grow),
            pt(x1 + 8.0 + apse, y1 + grow),
            pt(x1 - 26.0, y1 + grow),
        );
        walls.line_to(pt(x0 - grow, y1 + grow));
        walls.close_path();
    }
    walls.move_to(pt(x0 + 24.0, y0));
    walls.quad_to(pt(x0 + 40.0, mid), pt(x0 + 24.0, y1));
    c.stroke(&walls.into(), &Stroke::new(0.9), &solid(PRINT));
    let mut seats = BezPath::new();
    let focus = pt(x0 + 14.0, mid);
    for k in 0..6u32 {
        let rr = 42.0 + f64::from(k) * 15.0;
        let span = (((y1 - y0) / 2.0 - 6.0) / rr).min(0.95).asin();
        seats.extend(arc_path(focus, rr, -span, span - 0.07).path_elements(0.1));
        seats.extend(arc_path(focus, rr, 0.07, span - 0.07).path_elements(0.1));
    }
    c.stroke(
        &seats.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(PRINT, 0.55)),
    );
    // Sound leaving the stage, and the overall length.
    let mut rays = BezPath::new();
    for (tx, ty) in [(x1 - 50.0, y0), (x1 - 80.0, y1)] {
        rays.move_to(focus);
        rays.line_to(pt(tx, ty));
        rays.line_to(pt(x1 - 6.0, mid));
    }
    rays.move_to(pt(x0, y1 + 7.0));
    rays.line_to(pt(x1, y1 + 7.0));
    for x in [x0, x1] {
        rays.move_to(pt(x, y1 + 4.0));
        rays.line_to(pt(x, y1 + 10.0));
    }
    c.stroke(
        &rays.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(rgb(0xff, 0xf0, 0xb0), 0.8)),
    );
    c.stroke_with(Circle::new(focus, 3.4), 1.0, rgb(0xff, 0xf0, 0xb0));
}

/// The margin of the sheet with its registration marks.
fn print_margin(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let x = if left { r.x1 - 2.0 } else { r.x0 + 2.0 };
    let mut p = BezPath::new();
    p.move_to(pt(x, r.y0));
    p.line_to(pt(x, r.y1));
    let mid = pt(r.center().x, r.center().y);
    p.extend(Circle::new(mid, 4.0).path_elements(0.1));
    p.move_to(mid - Vec2::new(6.0, 0.0));
    p.line_to(mid + Vec2::new(6.0, 0.0));
    p.move_to(mid - Vec2::new(0.0, 6.0));
    p.line_to(mid + Vec2::new(0.0, 6.0));
    c.stroke(&p.into(), &Stroke::new(0.8), &solid(PRINT_DIM));
}

/// A knob as a draughtsman draws it: circles, centre lines and a hatched sector for the value.
fn drawn_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.6),
        &solid(PRINT_DIM),
    );
    if let Some(arc) = value_arc(at, 17.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.0), &solid(accent));
    }
    c.fill_with(Circle::new(at, 13.0), t.lcd);
    c.stroke_with(Circle::new(at, 13.0), 1.4, PRINT);
    c.stroke_with(Circle::new(at, 9.6), 0.6, PRINT_DIM);
    let mut axes = BezPath::new();
    for d in [Vec2::new(15.6, 0.0), Vec2::new(0.0, 15.6)] {
        axes.move_to(at - d);
        axes.line_to(at + d);
    }
    c.stroke(
        &axes.into(),
        &Stroke::new(0.4),
        &solid(with_alpha(PRINT_DIM, 0.6)),
    );
    c.stroke(
        &Line::new(at, on(at, 13.0, n)).into(),
        &Stroke::new(2.2),
        &solid(PRINT),
    );
    c.fill_with(Circle::new(at, 2.0), PRINT);
}

/// A white line with crop marks running out of the corners.
fn crop_marks(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut p = BezPath::new();
    for (x, dx) in [(r.x0, -1.0), (r.x1, 1.0)] {
        for (y, dy) in [(r.y0, -1.0), (r.y1, 1.0)] {
            p.move_to(pt(x, y));
            p.line_to(pt(x + dx * 3.6, y));
            p.move_to(pt(x, y));
            p.line_to(pt(x, y + dy * 3.6));
        }
    }
    c.stroke(&p.into(), &Stroke::new(0.7), &solid(PRINT));
    c.stroke_with(r, 1.0, PRINT);
}

/// A key drawn as a double-lined box.
fn drawn_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r, t.button);
    c.stroke_with(r, 1.1, PRINT);
    c.stroke_with(r.inset(-2.0), 0.4, PRINT_DIM);
}

// ---- Cavern ----

const AMBER: Color = rgb(0xff, 0xb8, 0x50);
const FLAME: Color = rgb(0xff, 0xe8, 0xa8);
const ROCK: Color = rgb(0x5c, 0x44, 0x34);

/// A cave by lantern light: stalactites and a lantern at the right, knobs of rough stone.
fn cavern() -> Look {
    let top = rgb(0x30, 0x22, 0x1a);
    let mut t = skin_base(
        top,
        rgb(0x16, 0x0e, 0x0a),
        rgb(0xf8, 0xea, 0xd4),
        rgb(0xdc, 0xc0, 0x9c),
        rgb(0x0e, 0x08, 0x05),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = ROCK;
    t.screw_light = rgb(0xc8, 0xa8, 0x84);
    t.screw_dark = rgb(0x46, 0x30, 0x20);
    t.bevel_light = Color::from_rgba8(255, 200, 140, 30);
    t.knob_top = rgb(0x8c, 0x74, 0x60);
    t.knob_bottom = rgb(0x32, 0x24, 0x1a);
    t.knob_track = rgb(0x08, 0x05, 0x03);
    t.lcd = rgb(0x0c, 0x07, 0x04);
    t.button = rgb(0x44, 0x32, 0x26);
    t.led_off = rgb(0x6c, 0x44, 0x1c);
    let mut style = PanelStyle {
        ears: Ears::Custom(rock_wall),
        surface: Surface::Custom(dripstone),
        lettering: Lettering::Custom {
            caption: AMBER,
            name: cave_name,
            section: drip_title,
        },
        knobs: Knobs::Custom(stone_knob),
        windows: Windows::Custom(rock_window),
        button: Some(slab),
        lcd_text: AMBER,
        lcd_muted: rgb(0xc8, 0xa0, 0x78),
        button_text: rgb(0xfc, 0xee, 0xd8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = AMBER;
    Look::new(t, AMBER, style)
}

fn cave_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.2, 1.4);
    under.color = rgb(0x06, 0x02, 0x00);
    c.text(&under);
    c.text(&run);
}

/// A title over a ledge with small drips hanging from it.
fn drip_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 9.6;
    let mut p = BezPath::new();
    p.move_to(pt(s.rect.x0, y));
    p.line_to(pt(s.rect.x1, y));
    let mut x = s.rect.x1 - 4.0;
    let mut i = 0u32;
    while x > s.rect.x0 + 4.0 && i < 9 {
        let long = [4.6, 2.4, 3.4][(i % 3) as usize];
        p.line_to(pt(x + 2.2, y));
        p.line_to(pt(x, y + long));
        p.line_to(pt(x - 2.2, y));
        x -= [8.0, 13.0, 6.0][(i % 3) as usize];
        i += 1;
    }
    p.line_to(pt(s.rect.x0, y));
    p.close_path();
    c.fill_with(p.clone(), AMBER);
    c.stroke_with(p, 0.7, ROCK);
}

/// Spikes of rock from the edge `y`, each `(x, half width, length)`; a negative length hangs
/// upwards (a stalagmite).
fn spikes(p: &mut BezPath, y: f64, list: &[(f64, f64, f64)]) {
    for &(x, w, long) in list {
        p.move_to(pt(x - w, y));
        p.quad_to(pt(x - w * 0.3, y + long * 0.3), pt(x, y + long));
        p.quad_to(pt(x + w * 0.25, y + long * 0.35), pt(x + w, y));
        p.close_path();
    }
}

/// A rough ceiling across the panel and, at the right, long stalactites round a lantern.
fn dripstone(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut speck = BezPath::new();
    for p in scatter(r, (r.area() / 500.0) as u32, 29) {
        speck.move_to(p);
        speck.line_to(p + Vec2::new(1.3, 0.6));
    }
    c.stroke(
        &speck.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(ROCK, 0.45)),
    );
    let mut ceiling = BezPath::new();
    let mut x = r.x0;
    ceiling.move_to(pt(x, r.y0));
    let mut i = 0u32;
    while x < r.x1 {
        let step = 9.0 + f64::from((i * 7) % 11);
        ceiling.line_to(pt(x + step * 0.5, r.y0 + 1.0 + f64::from((i * 5) % 4)));
        ceiling.line_to(pt(x + step, r.y0 + 0.8));
        x += step;
        i += 1;
    }
    ceiling.line_to(pt(x, r.y0));
    ceiling.close_path();
    c.fill_with(ceiling, ROCK);
    if r.height() < 40.0 {
        return;
    }
    let lamp = pt(r.x1 - 84.0, r.y1 - 30.0);
    c.push_clip(&r.into());
    c.fill_with(
        Circle::new(lamp, 80.0),
        Gradient::new_radial(lamp, 80.0)
            .with_stops([with_alpha(AMBER, 0.55), with_alpha(AMBER, 0.0)]),
    );
    let h = r.height();
    let at = |d: f64| r.x1 - d;
    let mut rock = BezPath::new();
    spikes(
        &mut rock,
        r.y0,
        &[
            (at(176.0), 8.0, h * 0.28),
            (at(158.0), 13.0, h * 0.55),
            (at(134.0), 6.0, h * 0.3),
            (at(116.0), 10.0, h * 0.42),
            (at(52.0), 9.0, h * 0.4),
            (at(34.0), 16.0, h * 0.68),
            (at(10.0), 12.0, h * 0.38),
        ],
    );
    spikes(
        &mut rock,
        r.y1,
        &[
            (at(150.0), 14.0, -h * 0.26),
            (at(128.0), 9.0, -h * 0.42),
            (at(30.0), 12.0, -h * 0.3),
            (at(12.0), 18.0, -h * 0.5),
        ],
    );
    c.fill_with(
        rock.clone(),
        vgrad(r.y0, r.y1, rgb(0x6c, 0x50, 0x3c), rgb(0x46, 0x30, 0x20)),
    );
    c.stroke_with(rock, 0.7, with_alpha(AMBER, 0.45));
    // The lantern on its hook.
    let mut iron = BezPath::new();
    iron.move_to(pt(lamp.x, r.y0));
    iron.line_to(pt(lamp.x, lamp.y - 17.0));
    iron.extend(
        arc_path(
            lamp - Vec2::new(0.0, 12.0),
            6.0,
            std::f64::consts::PI,
            std::f64::consts::PI,
        )
        .path_elements(0.1),
    );
    c.stroke(
        &iron.into(),
        &Stroke::new(1.0),
        &solid(rgb(0x9c, 0x80, 0x60)),
    );
    let glass = Rect::new(lamp.x - 8.0, lamp.y - 9.0, lamp.x + 8.0, lamp.y + 11.0);
    c.fill_with(RoundedRect::from_rect(glass, 4.0), with_alpha(FLAME, 0.9));
    let mut flame = BezPath::new();
    flame.move_to(lamp + Vec2::new(0.0, -5.0));
    flame.quad_to(lamp + Vec2::new(6.0, 4.0), lamp + Vec2::new(0.0, 8.0));
    flame.quad_to(lamp + Vec2::new(-6.0, 4.0), lamp + Vec2::new(0.0, -5.0));
    c.fill_with(flame, rgb(0xff, 0x84, 0x14));
    let mut bars = BezPath::new();
    bars.extend(
        Rect::new(glass.x0 - 2.0, glass.y0 - 4.0, glass.x1 + 2.0, glass.y0).path_elements(0.1),
    );
    bars.extend(
        Rect::new(glass.x0 - 2.0, glass.y1, glass.x1 + 2.0, glass.y1 + 4.0).path_elements(0.1),
    );
    for x in [glass.x0, glass.x1 - 1.4] {
        bars.extend(Rect::new(x, glass.y0, x + 1.4, glass.y1).path_elements(0.1));
    }
    c.fill_with(bars, rgb(0x1a, 0x10, 0x08));
    c.pop_clip();
}

/// A ragged wall of rock.
fn rock_wall(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let mut p = BezPath::new();
    let (wall, sign) = if left { (r.x0, 1.0) } else { (r.x1, -1.0) };
    p.move_to(pt(wall, r.y0));
    let mut y = r.y0;
    let mut i = 0u32;
    while y < r.y1 {
        p.line_to(pt(wall + sign * (9.0 + f64::from((i * 7) % 7)), y));
        y += 9.0 + f64::from((i * 5) % 6);
        i += 1;
    }
    p.line_to(pt(wall + sign * 11.0, r.y1));
    p.line_to(pt(wall, r.y1));
    p.close_path();
    c.fill_with(p, rgb(0x3e, 0x2c, 0x20));
}

/// A rough stone with a lantern-lit edge and a pale scratch for a pointer.
fn stone_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.fill_with(
        dots((0..=10u32).map(|i| on(at, 17.4, f64::from(i) / 10.0)), 1.0),
        ROCK,
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    let seed = (at.x.abs() as u64).wrapping_mul(7) + 3;
    c.fill_with(
        contour(at + Vec2::new(1.0, 2.6), 13.4, 0.08, seed),
        with_alpha(Color::BLACK, 0.5),
    );
    let stone = contour(at, 13.4, 0.08, seed);
    c.fill_with(
        stone.clone(),
        vgrad(at.y - 14.0, at.y + 14.0, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(stone, 0.9, mix(AMBER, t.knob_bottom, 0.4));
    c.fill_with(
        contour(at - Vec2::new(0.8, 1.2), 8.6, 0.09, seed + 40),
        with_alpha(Color::WHITE, 0.07),
    );
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 11.0, n)).into(),
        &round_stroke(2.6),
        &solid(FLAME),
    );
}

/// A ledge of rock round a window.
fn rock_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.8), 7.0), 2.4, ROCK);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.6), 5.0),
        0.8,
        with_alpha(AMBER, 0.6),
    );
}

/// A slab of stone.
fn slab(c: &mut DisplayList, t: &Theme, r: Rect) {
    let mut p = BezPath::new();
    p.move_to(pt(r.x0 + 2.0, r.y0));
    p.line_to(pt(r.x1 - 3.0, r.y0 + 0.5));
    p.line_to(pt(r.x1, r.y0 + 3.0));
    p.line_to(pt(r.x1 - 1.0, r.y1 - 1.5));
    p.line_to(pt(r.x0 + 3.0, r.y1));
    p.line_to(pt(r.x0, r.y1 - 3.0));
    p.close_path();
    c.fill_with(p.clone(), t.button);
    c.stroke_with(p, 0.9, mix(AMBER, t.button, 0.45));
}
