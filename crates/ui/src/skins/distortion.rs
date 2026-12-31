//! The skins of the Distortion: Hardware, Volcano and Punk.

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
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.distortion";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Volcano => Some(volcano()),
        SkinId::Punk => Some(punk()),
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

// ---- Hardware: orange hammered paint ----

/// The black of the folded steel.
const STEEL_BLACK: Color = rgb(0x17, 0x14, 0x13);
/// The cream of the silk screen.
const CREAM: Color = rgb(0xff, 0xf0, 0xd4);

/// A stomp box in orange hammered paint: black steel ends, black beak knobs, a printed bolt.
fn hardware() -> Look {
    let top = rgb(0xf4, 0x92, 0x3a);
    let mut t = skin_base(
        top,
        rgb(0xe2, 0x78, 0x24),
        rgb(0x14, 0x08, 0x02),
        rgb(0x1f, 0x0d, 0x03),
        STEEL_BLACK,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    // Deeper still: the orange is darker than a light panel.
    t.warning = rgb(0x30, 0x10, 0x00);
    t.cable_cv = rgb(0x04, 0x22, 0x44);
    t.section_line = STEEL_BLACK.with_alpha(0.8);
    t.knob_top = rgb(0x3c, 0x38, 0x36);
    t.knob_bottom = rgb(0x0c, 0x0a, 0x09);
    t.lcd = rgb(0x14, 0x0e, 0x0a);
    t.button = STEEL_BLACK;
    t.led_off = rgb(0x6a, 0x22, 0x10);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(folded_steel),
        surface: Surface::Custom(hammered),
        picture: Some(bolt),
        lettering: Lettering::Custom {
            caption: rgb(0x14, 0x08, 0x02),
            name: stamped_name,
            section: black_bar,
        },
        knobs: Knobs::Custom(beak_knob),
        windows: Windows::Custom(screwed_frame),
        button: Some(chrome_switch),
        lcd_text: rgb(0xff, 0xa8, 0x48),
        lcd_muted: rgb(0xd8, 0x98, 0x68),
        button_text: CREAM,
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0x14, 0x0a, 0x06), style)
}

/// The dimples of hammered paint: a shadow and a glint for each.
fn hammered(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    let n = (r.area() / 120.0) as u32;
    for (i, at) in crate::skin_paint::scatter(r, n, 31).into_iter().enumerate() {
        let size = 1.2 + f64::from((i as u32 * 7) % 5) * 0.35;
        dark.extend(arc_path(at, size, -0.3, 3.6));
        light.extend(arc_path(at, size, 3.4, 2.4));
    }
    c.stroke(
        &dark.into(),
        &round_stroke(1.1),
        &solid(with_alpha(rgb(0x60, 0x20, 0x00), 0.15)),
    );
    c.stroke(
        &light.into(),
        &round_stroke(1.1),
        &solid(with_alpha(Color::WHITE, 0.17)),
    );
}

/// The folded black sides of the box, with vent slots.
fn folded_steel(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, STEEL_BLACK);
    let lip = if left { r.x1 - 1.5 } else { r.x0 + 1.5 };
    c.stroke_with(
        Line::new(pt(lip, r.y0), pt(lip, r.y1)),
        2.0,
        with_alpha(Color::WHITE, 0.28),
    );
    let mut slots = BezPath::new();
    let mut y = r.y0 + 34.0;
    while y < r.y1 - 32.0 {
        slots.move_to(pt(r.x0 + 5.0, y + 2.0));
        slots.line_to(pt(r.x1 - 5.0, y - 2.0));
        y += 9.0;
    }
    c.stroke(
        &slots.into(),
        &round_stroke(2.6),
        &solid(rgb(0x50, 0x3c, 0x32)),
    );
}

/// A lightning bolt printed on the paint, with a cream keyline and the sparks round it.
fn bolt(c: &mut DisplayList, _: &Theme, area: Rect) {
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let mid = area.center();
    let at = |x: f64, y: f64| mid + Vec2::new(x, y) * k;
    let shape = polygon(&[
        at(2.0, -36.0),
        at(-18.0, 4.0),
        at(-3.0, 3.0),
        at(-12.0, 36.0),
        at(20.0, -9.0),
        at(3.0, -8.0),
        at(15.0, -36.0),
    ]);
    c.fill_with(Circle::new(mid, 34.0 * k), with_alpha(CREAM, 0.28));
    c.stroke_with(Circle::new(mid, 34.0 * k), 2.2 * k, STEEL_BLACK);
    c.stroke(
        &shape.clone().into(),
        &Stroke::new(6.0 * k),
        &solid(STEEL_BLACK),
    );
    c.stroke(&shape.clone().into(), &Stroke::new(3.0 * k), &solid(CREAM));
    c.fill_with(shape, STEEL_BLACK);
    let mut sparks = BezPath::new();
    for (x0, y0, x1, y1) in [
        (-37.0, -14.0, -30.0, -12.0),
        (-34.0, -28.0, -28.0, -23.0),
        (37.0, 12.0, 30.0, 10.0),
        (33.0, 27.0, 27.0, 22.0),
    ] {
        sparks.move_to(at(x0, y0));
        sparks.line_to(at(x1, y1));
    }
    c.stroke(&sparks.into(), &round_stroke(2.4 * k), &solid(STEEL_BLACK));
}

fn stamped_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, with_alpha(CREAM, 0.85), Vec2::new(0.9, 1.1));
}

/// A title silk-screened in cream on a black bar.
fn black_bar(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = Rect::new(s.rect.x0 - 3.0, s.rect.y0 - 1.5, s.rect.x1, s.rect.y0 + 9.8);
    c.fill_with(RoundedRect::from_rect(r, 2.0), STEEL_BLACK);
    title(c, t, s, s.rect.x0, CREAM);
}

/// A black bakelite beak knob over a printed dial.
fn beak_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=6u32 {
        let k = f64::from(i) / 6.0;
        ticks.move_to(on(at, 16.6, k));
        ticks.line_to(on(at, 19.4, k));
    }
    c.stroke(&ticks.into(), &Stroke::new(1.0), &solid(t.text));
    if let Some(arc) = value_arc(at, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 2.6), 12.0),
        with_alpha(Color::BLACK, 0.3),
    );
    // The beak runs out of the round body towards the value.
    let a = KNOB_START + n * KNOB_SWEEP;
    let dir = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-dir.y, dir.x);
    let beak = polygon(&[
        at + side * 8.5,
        at + dir * 15.8 + side * 1.6,
        at + dir * 15.8 - side * 1.6,
        at - side * 8.5,
    ]);
    c.fill_with(Circle::new(at, 11.0), t.knob_bottom);
    c.fill_with(beak, t.knob_bottom);
    c.fill_with(
        Circle::new(at, 8.0),
        vgrad(at.y - 8.0, at.y + 8.0, t.knob_top, t.knob_bottom),
    );
    c.stroke(
        &Line::new(at + dir * 3.0, at + dir * 14.4).into(),
        &round_stroke(1.8),
        &solid(CREAM),
    );
}

/// A black steel surround held by four screws.
fn screwed_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(1.0), 4.0), 3.0, STEEL_BLACK);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.8), 5.0),
        0.9,
        with_alpha(CREAM, 0.9),
    );
    if r.height() > 40.0 {
        let mut screws = BezPath::new();
        for x in [r.x0 - 0.8, r.x1 + 0.8] {
            for y in [r.y0 - 0.8, r.y1 + 0.8] {
                screws.move_to(pt(x, y));
                screws.line_to(pt(x + 0.1, y));
            }
        }
        c.stroke(
            &screws.into(),
            &round_stroke(3.6),
            &solid(rgb(0xc8, 0xc4, 0xc0)),
        );
    }
}

/// A black key in a chrome collar.
fn chrome_switch(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.6), 5.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        RoundedRect::from_rect(r, 5.0),
        vgrad(r.y0, r.y1, rgb(0xf4, 0xf4, 0xf2), rgb(0x78, 0x74, 0x72)),
    );
    c.fill_with(RoundedRect::from_rect(r.inset(-1.8), 3.5), t.button);
}

// ---- Volcano ----

/// Molten rock: the hottest, the running and the cooling.
const LAVA_HOT: Color = rgb(0xff, 0xd8, 0x4a);
const LAVA: Color = rgb(0xff, 0x6a, 0x10);
const LAVA_DEEP: Color = rgb(0xc0, 0x1c, 0x04);

/// Black basalt with molten streams, the mountain itself under the name.
fn volcano() -> Look {
    let top = rgb(0x1e, 0x14, 0x14);
    let mut t = skin_base(
        top,
        rgb(0x0a, 0x06, 0x07),
        rgb(0xff, 0xf0, 0xe0),
        rgb(0xec, 0xd0, 0xc0),
        rgb(0x0c, 0x08, 0x08),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = LAVA.with_alpha(0.8);
    t.screw_light = rgb(0xa0, 0x8c, 0x84);
    t.screw_dark = rgb(0x30, 0x24, 0x22);
    t.bevel_light = Color::from_rgba8(255, 160, 100, 46);
    t.knob_top = rgb(0x4a, 0x3c, 0x3a);
    t.knob_bottom = rgb(0x16, 0x10, 0x10);
    t.lcd = rgb(0x10, 0x04, 0x02);
    t.button = rgb(0x24, 0x12, 0x0e);
    t.led_off = rgb(0x5a, 0x1c, 0x0c);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(columns),
        surface: Surface::Custom(fissures),
        picture: Some(eruption),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0x9c, 0x4c),
            name: molten_name,
            section: dripping,
        },
        knobs: Knobs::Custom(lava_knob),
        windows: Windows::Custom(rock_rim),
        button: Some(basalt_slab),
        lcd_text: LAVA_HOT,
        lcd_muted: rgb(0xe8, 0x8c, 0x60),
        button_text: rgb(0xff, 0xe4, 0xc4),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xff, 0x8c, 0x2c);
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, LAVA, style)
}

/// Cracks through the cooled crust, and a river of lava along the foot.
fn fissures(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut cracks = BezPath::new();
    for (i, at) in crate::skin_paint::scatter(r, (r.area() / 4200.0) as u32, 5)
        .into_iter()
        .enumerate()
    {
        let s = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
        cracks.move_to(at);
        cracks.line_to(at + Vec2::new(11.0, 5.0 * s));
        cracks.line_to(at + Vec2::new(17.0, 17.0 * s));
        cracks.line_to(at + Vec2::new(30.0, 19.0 * s));
    }
    c.stroke(
        &cracks.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(LAVA, 0.14)),
    );
    let mut river = BezPath::new();
    let mut x = r.x0 + 96.0;
    river.move_to(pt(x, r.y1 - 3.0));
    let mut up = true;
    while x < r.x1 {
        let lift = if up { 7.0 } else { 0.0 };
        river.quad_to(pt(x + 20.0, r.y1 - 3.0 - lift), pt(x + 40.0, r.y1 - 3.0));
        x += 40.0;
        up = !up;
    }
    let river: crate::canvas::Geom = river.into();
    c.stroke(
        &river,
        &Stroke::new(9.0),
        &solid(with_alpha(LAVA_DEEP, 0.3)),
    );
    c.stroke(&river, &Stroke::new(3.0), &solid(with_alpha(LAVA, 0.75)));
    c.stroke(&river, &Stroke::new(0.9), &solid(LAVA_HOT));
}

/// Basalt columns with the glow showing between them.
fn columns(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, vgrad(r.y0, r.y1, rgb(0x2a, 0x10, 0x0a), LAVA_DEEP));
    let w = r.width() / 2.0;
    let mut stones = BezPath::new();
    let mut caps = BezPath::new();
    for i in 0..2u32 {
        let x = r.x0 + f64::from(i) * w;
        let mut y = r.y0 - if (i == 0) == left { 8.0 } else { 26.0 };
        while y < r.y1 {
            stones.extend(polygon(&[
                pt(x + 0.8, y + 4.0),
                pt(x + w / 2.0, y + 1.0),
                pt(x + w - 0.8, y + 4.0),
                pt(x + w - 0.8, y + 34.0),
                pt(x + w / 2.0, y + 37.0),
                pt(x + 0.8, y + 34.0),
            ]));
            caps.move_to(pt(x + 1.5, y + 4.5));
            caps.line_to(pt(x + w / 2.0, y + 7.0));
            caps.line_to(pt(x + w - 1.5, y + 4.5));
            y += 38.0;
        }
    }
    c.fill_with(stones, rgb(0x1c, 0x16, 0x17));
    c.stroke(
        &caps.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(Color::WHITE, 0.2)),
    );
}

/// The cone, its crater alight, streams down the flanks and a plume of ash and embers.
fn eruption(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |x: f64, y: f64| pt(area.x0 + x * w, area.y0 + y * h);
    let mouth = at(0.5, 0.5);
    for (radius, alpha) in [(0.46, 0.08), (0.3, 0.14), (0.17, 0.22)] {
        c.fill_with(Circle::new(mouth, radius * w), with_alpha(LAVA, alpha));
    }
    let mut ash = BezPath::new();
    for (x, y, rad) in [
        (0.46, 0.33, 0.07),
        (0.55, 0.23, 0.1),
        (0.40, 0.16, 0.11),
        (0.60, 0.11, 0.12),
    ] {
        ash.extend(crate::skin_paint::contour(
            at(x, y),
            rad * w,
            0.18,
            (x * 900.0) as u64,
        ));
    }
    c.fill_with(ash, rgb(0x4c, 0x36, 0x34));
    let mut spray = BezPath::new();
    let mut embers = BezPath::new();
    for (x, y) in [
        (0.2, 0.22),
        (0.3, 0.36),
        (0.74, 0.26),
        (0.84, 0.42),
        (0.68, 0.38),
    ] {
        spray.move_to(at(0.5, 0.5));
        spray.quad_to(at((0.5 + x) / 2.0, y - 0.14), at(x, y));
        embers.move_to(at(x, y));
        embers.line_to(at(x, y + 0.012));
    }
    c.stroke(
        &spray.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(LAVA, 0.8)),
    );
    c.stroke(&embers.into(), &round_stroke(3.2), &solid(LAVA_HOT));
    let cone = polygon(&[
        at(0.0, 1.0),
        at(0.2, 0.76),
        at(0.39, 0.5),
        at(0.61, 0.5),
        at(0.78, 0.72),
        at(1.0, 0.94),
        at(1.0, 1.0),
    ]);
    c.fill_with(
        cone.clone(),
        vgrad(
            at(0.0, 0.5).y,
            area.y1,
            rgb(0x52, 0x36, 0x32),
            rgb(0x20, 0x14, 0x14),
        ),
    );
    c.stroke(
        &cone.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(LAVA, 0.55)),
    );
    let mut flows = BezPath::new();
    flows.move_to(at(0.45, 0.5));
    flows.curve_to(at(0.43, 0.64), at(0.3, 0.7), at(0.3, 0.84));
    flows.quad_to(at(0.3, 0.93), at(0.2, 1.0));
    flows.move_to(at(0.55, 0.5));
    flows.curve_to(at(0.6, 0.63), at(0.5, 0.74), at(0.62, 0.86));
    flows.quad_to(at(0.68, 0.93), at(0.66, 1.0));
    flows.move_to(at(0.5, 0.5));
    flows.line_to(at(0.47, 0.68));
    let flows: crate::canvas::Geom = flows.into();
    c.stroke(&flows, &round_stroke(5.0), &solid(LAVA));
    c.stroke(&flows, &round_stroke(1.8), &solid(LAVA_HOT));
    c.stroke_with(Line::new(at(0.4, 0.5), at(0.6, 0.5)), 3.0, LAVA_HOT);
}

fn molten_name(c: &mut DisplayList, _: &Theme, mut run: TextRun) {
    run.color = rgb(0xff, 0xe0, 0x90);
    shadowed(c, run, LAVA_DEEP, Vec2::new(0.0, 1.0));
}

/// A title over a molten rule that drips.
fn dripping(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, s.rect.x0, rgb(0xff, 0xac, 0x48));
    let y = s.rect.y0 + 10.0;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.4, LAVA);
    let mut drips = BezPath::new();
    let mut x = s.rect.x0 + 7.0;
    let mut i = 0u32;
    while x < s.rect.x1 - 3.0 {
        drips.move_to(pt(x, y));
        drips.line_to(pt(x, y + 1.0 + f64::from((i * 5) % 3)));
        x += 17.0;
        i += 1;
    }
    c.stroke(&drips.into(), &round_stroke(2.2), &solid(LAVA));
}

/// A lump of rock ringed by a molten channel.
fn lava_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.0, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(4.0),
        &solid(rgb(0x4c, 0x22, 0x18)),
    );
    if let Some(arc) = value_arc(at, 16.0, n, bipolar) {
        let arc: crate::canvas::Geom = arc.into();
        c.stroke(&arc, &round_stroke(6.4), &solid(with_alpha(accent, 0.4)));
        c.stroke(&arc, &round_stroke(3.4), &solid(accent));
        c.stroke(&arc, &round_stroke(1.0), &solid(LAVA_HOT));
    }
    let rock = crate::skin_paint::contour(at, 11.8, 0.09, 41);
    c.fill_with(
        rock.clone(),
        vgrad(at.y - 12.0, at.y + 12.0, t.knob_top, t.knob_bottom),
    );
    c.stroke(
        &rock.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(LAVA, 0.6)),
    );
    let mut veins = BezPath::new();
    veins.move_to(at + Vec2::new(-8.0, 3.0));
    veins.line_to(at + Vec2::new(-2.0, 1.0));
    veins.line_to(at + Vec2::new(1.0, 6.0));
    veins.line_to(at + Vec2::new(7.0, 6.0));
    c.stroke(
        &veins.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(LAVA, 0.55)),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 10.6, n)).into(),
        &round_stroke(2.6),
        &solid(rgb(0xff, 0xec, 0xb0)),
    );
}

/// A rugged rim of rock with heat along its inner edge.
fn rock_rim(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut p = BezPath::new();
    let step = 14.0;
    p.move_to(pt(r.x0 - 1.0, r.y0 - 1.0));
    let mut x = r.x0 + step / 2.0;
    let mut i = 0u32;
    while x < r.x1 {
        p.line_to(pt(x, r.y0 - 0.2 - f64::from((i * 7) % 3)));
        x += step;
        i += 1;
    }
    p.line_to(pt(r.x1 + 1.0, r.y0 - 1.0));
    p.line_to(pt(r.x1 + 1.5, r.y1 + 1.0));
    let mut x = r.x1 - step / 2.0;
    while x > r.x0 {
        p.line_to(pt(x, r.y1 + 0.2 + f64::from((i * 5) % 3)));
        x -= step;
        i += 1;
    }
    p.line_to(pt(r.x0 - 1.0, r.y1 + 1.0));
    p.close_path();
    c.stroke(&p.into(), &Stroke::new(2.4), &solid(rgb(0x6a, 0x4c, 0x44)));
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.8), 2.0), 1.2, LAVA);
}

/// A slab of basalt, warm along its foot.
fn basalt_slab(c: &mut DisplayList, t: &Theme, r: Rect) {
    let k = 3.5;
    let slab = polygon(&[
        pt(r.x0 + k, r.y0),
        pt(r.x1 - k, r.y0),
        pt(r.x1, r.y0 + k),
        pt(r.x1 - 1.0, r.y1 - k),
        pt(r.x1 - k, r.y1),
        pt(r.x0 + k, r.y1),
        pt(r.x0, r.y1 - k),
        pt(r.x0 + 1.0, r.y0 + k),
    ]);
    c.fill_with(slab.clone(), t.button);
    c.stroke(
        &slab.into(),
        &Stroke::new(1.0),
        &solid(rgb(0x8a, 0x66, 0x5c)),
    );
    c.stroke_with(
        Line::new(pt(r.x0 + 5.0, r.y1 - 0.6), pt(r.x1 - 5.0, r.y1 - 0.6)),
        1.8,
        LAVA,
    );
}

// ---- Punk ----

const PINK: Color = rgb(0xff, 0x3c, 0xac);
const INK_BLACK: Color = rgb(0x0c, 0x0b, 0x0d);
const TORN: Color = rgb(0xf2, 0xee, 0xe6);

/// A photocopied gig poster: black, torn white paper, hot pink tape, pins and studs.
fn punk() -> Look {
    let top = rgb(0x17, 0x15, 0x19);
    let mut t = skin_base(
        top,
        rgb(0x0c, 0x0b, 0x0e),
        rgb(0xfa, 0xf6, 0xf0),
        rgb(0xee, 0xe6, 0xea),
        INK_BLACK,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = PINK;
    t.screw_light = rgb(0xf0, 0xf0, 0xf4);
    t.screw_dark = rgb(0x50, 0x50, 0x58);
    t.lcd = rgb(0x06, 0x05, 0x08);
    t.button = INK_BLACK;
    t.led_off = rgb(0x5a, 0x18, 0x40);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(studded_leather),
        surface: Surface::Custom(paste_up),
        picture: Some(poster),
        lettering: Lettering::Custom {
            caption: PINK,
            name: ransom_name,
            section: pink_tape,
        },
        knobs: Knobs::Custom(badge_knob),
        windows: Windows::Custom(torn_window),
        button: Some(taped_key),
        lcd_text: rgb(0xff, 0x80, 0xc8),
        lcd_muted: rgb(0xd0, 0xc4, 0xcc),
        button_text: TORN,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xff, 0x52, 0xb4);
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, PINK, style)
}

/// Photocopy grime, two torn strips of paper pasted along the edges and a pink spray.
fn paste_up(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut dots = BezPath::new();
    for at in crate::skin_paint::scatter(r, (r.area() / 500.0) as u32, 13) {
        dots.move_to(at);
        dots.line_to(at + Vec2::new(0.5, 0.0));
    }
    c.stroke(
        &dots.into(),
        &round_stroke(1.2),
        &solid(with_alpha(TORN, 0.16)),
    );
    for (y, way, seed) in [(r.y0, 1.0, 3u32), (r.y1, -1.0, 11)] {
        let mut p = BezPath::new();
        p.move_to(pt(r.x0, y));
        let mut x = r.x0;
        let mut i = seed;
        while x < r.x1 {
            p.line_to(pt(x, y + way * (1.2 + f64::from((i * 13) % 7) * 0.45)));
            x += 9.0;
            i += 1;
        }
        p.line_to(pt(r.x1, y));
        p.close_path();
        c.fill_with(p, TORN);
    }
    let mut spray = BezPath::new();
    let patch = Rect::new(r.x1 - 90.0, r.y1 - 50.0, r.x1, r.y1 - 6.0);
    for at in crate::skin_paint::scatter(patch, 160, 29) {
        spray.move_to(at);
        spray.line_to(at + Vec2::new(0.6, 0.0));
    }
    c.stroke(
        &spray.into(),
        &round_stroke(1.6),
        &solid(with_alpha(PINK, 0.3)),
    );
}

/// Black leather with a row of silver pyramid studs.
fn studded_leather(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let cx = r.center().x;
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 36.0;
    while y < r.y1 - 30.0 {
        // The screws of the rack keep their places.
        if [r.y0 + 38.0, r.center().y, r.y1 - 38.0]
            .iter()
            .any(|screw| (screw - y).abs() < 11.0)
        {
            y += 17.0;
            continue;
        }
        let (n, e, s, w, m) = (
            pt(cx, y - 5.5),
            pt(cx + 5.5, y),
            pt(cx, y + 5.5),
            pt(cx - 5.5, y),
            pt(cx, y),
        );
        light.extend(polygon(&[n, e, m]));
        light.extend(polygon(&[w, n, m]));
        dark.extend(polygon(&[e, s, m]));
        dark.extend(polygon(&[s, w, m]));
        y += 17.0;
    }
    c.fill_with(light, rgb(0xd8, 0xd8, 0xe0));
    c.fill_with(dark, rgb(0x6c, 0x6c, 0x78));
}

/// A torn flyer with a jagged burst, a safety pin through it and two bits of tape.
fn poster(c: &mut DisplayList, _: &Theme, area: Rect) {
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let mid = area.center();
    let at = |x: f64, y: f64| mid + Vec2::new(x, y) * k;
    let sheet = polygon(&[
        at(-34.0, -33.0),
        at(-12.0, -36.0),
        at(8.0, -32.0),
        at(36.0, -35.0),
        at(33.0, -10.0),
        at(37.0, 12.0),
        at(32.0, 33.0),
        at(10.0, 29.0),
        at(-6.0, 36.0),
        at(-36.0, 31.0),
        at(-32.0, 8.0),
        at(-37.0, -12.0),
    ]);
    c.fill_with(sheet, TORN);
    let mut star = BezPath::new();
    for i in 0..18u32 {
        let a = f64::from(i) * std::f64::consts::PI / 9.0;
        let rad = if i.is_multiple_of(2) {
            24.0 + f64::from((i * 7) % 8)
        } else {
            11.0
        };
        let p = at(a.cos() * rad, a.sin() * rad);
        if i == 0 {
            star.move_to(p);
        } else {
            star.line_to(p);
        }
    }
    star.close_path();
    c.fill_with(star, PINK);
    // A speaker cone torn through the middle.
    c.fill_with(Circle::new(mid, 12.0 * k), INK_BLACK);
    c.stroke_with(Circle::new(mid, 8.0 * k), 1.4 * k, TORN);
    let mut tear = BezPath::new();
    tear.move_to(at(-14.0, 9.0));
    tear.line_to(at(-3.0, -2.0));
    tear.line_to(at(1.0, 4.0));
    tear.line_to(at(15.0, -12.0));
    c.stroke(&tear.into(), &Stroke::new(3.0 * k), &solid(PINK));
    let mut pin = BezPath::new();
    pin.move_to(at(-24.0, 25.0));
    pin.line_to(at(24.0, 19.0));
    pin.curve_to(at(33.0, 18.0), at(33.0, 27.0), at(24.0, 27.0));
    pin.line_to(at(-22.0, 28.0));
    pin.curve_to(at(-30.0, 30.0), at(-31.0, 20.0), at(-24.0, 25.0));
    pin.extend(arc_path(
        at(-27.0, 25.5),
        3.4 * k,
        0.0,
        std::f64::consts::TAU,
    ));
    c.stroke(&pin.into(), &round_stroke(1.8 * k), &solid(INK_BLACK));
    for (x, y, tilt) in [(-30.0, -32.0, -1.0), (31.0, -33.0, 1.0)] {
        let strip = polygon(&[
            at(x - 9.0, y - 3.0 * tilt - 3.0),
            at(x + 9.0, y + 3.0 * tilt - 3.0),
            at(x + 9.0, y + 3.0 * tilt + 4.0),
            at(x - 9.0, y - 3.0 * tilt + 4.0),
        ]);
        c.fill_with(strip, with_alpha(rgb(0xc8, 0xb8, 0x94), 0.85));
    }
}

fn ransom_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, PINK, Vec2::new(1.1, 1.1));
}

/// A title in black on a torn strip of pink tape.
fn pink_tape(c: &mut DisplayList, t: &Theme, s: &Section) {
    let (x0, x1, y0, y1) = (
        s.rect.x0 - 3.0,
        s.rect.x1,
        s.rect.y0 - 1.5,
        s.rect.y0 + 10.5,
    );
    let tape = polygon(&[
        pt(x0, y0),
        pt(x1, y0),
        pt(x1 - 3.0, y0 + 3.0),
        pt(x1, y0 + 6.0),
        pt(x1 - 3.0, y0 + 9.0),
        pt(x1, y1),
        pt(x0, y1),
        pt(x0 + 2.0, y0 + 8.0),
        pt(x0, y0 + 4.0),
    ]);
    c.fill_with(tape, PINK);
    title(c, t, s, s.rect.x0, INK_BLACK);
}

/// A pin badge: white, ringed in thick ink, the value sprayed round it in pink.
fn badge_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut track = BezPath::new();
    for i in 0..=12u32 {
        let p = on(at, 16.8, f64::from(i) / 12.0);
        track.move_to(p);
        track.line_to(p + Vec2::new(0.2, 0.0));
    }
    c.stroke(
        &track.into(),
        &round_stroke(2.2),
        &solid(with_alpha(TORN, 0.45)),
    );
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(4.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.5, 2.5), 13.0),
        with_alpha(PINK, 0.35),
    );
    c.fill_with(Circle::new(at, 12.6), TORN);
    c.stroke_with(Circle::new(at, 11.2), 2.8, INK_BLACK);
    c.stroke(
        &Line::new(on(at, 0.0, n), on(at, 10.0, n)).into(),
        &round_stroke(3.6),
        &solid(INK_BLACK),
    );
    c.fill_with(Circle::new(at, 2.6), PINK);
}

/// A window torn out of white paper.
fn torn_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut p = BezPath::new();
    p.move_to(pt(r.x0 - 1.0, r.y0 - 1.0));
    let mut i = 0u32;
    let jag = |i: u32| f64::from((i * 11) % 5) * 0.5;
    let mut x = r.x0 + 8.0;
    while x < r.x1 {
        p.line_to(pt(x, r.y0 - 0.3 - jag(i)));
        x += 8.0;
        i += 1;
    }
    p.line_to(pt(r.x1 + 1.0, r.y0 - 1.0));
    p.line_to(pt(r.x1 + 1.0, r.y1 + 1.0));
    let mut x = r.x1 - 8.0;
    while x > r.x0 {
        p.line_to(pt(x, r.y1 + 0.3 + jag(i)));
        x -= 8.0;
        i += 1;
    }
    p.line_to(pt(r.x0 - 1.0, r.y1 + 1.0));
    p.close_path();
    c.stroke(&p.into(), &Stroke::new(1.8), &solid(TORN));
}

/// A key of black tape, off square, with a pink shadow.
fn taped_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r + Vec2::new(2.0, 2.0), PINK);
    let tape = polygon(&[
        pt(r.x0, r.y0 + 0.8),
        pt(r.x1, r.y0),
        pt(r.x1 - 0.8, r.y1),
        pt(r.x0 + 0.6, r.y1 - 0.8),
    ]);
    c.fill_with(tape.clone(), t.button);
    c.stroke(&tape.into(), &Stroke::new(1.1), &solid(TORN));
}
