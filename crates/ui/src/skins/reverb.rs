//! The skins of the Reverb: Hardware, Moonlit Lake and Temple.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::scatter;
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.reverb";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::MoonlitLake => Some(moonlit_lake()),
        SkinId::Temple => Some(temple()),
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

/// The name over a shadow of `ink`.
fn shadowed(c: &mut DisplayList, run: TextRun, ink: Color) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.0, 1.4);
    under.color = ink;
    c.text(&under);
    c.text(&run);
}

// ---- Hardware: the spring tank ----

const BRASS: Color = rgb(0xd4, 0xac, 0x5a);
const CREAM: Color = rgb(0xee, 0xe7, 0xcc);
const STEEL: Color = rgb(0xb8, 0xc4, 0xb8);

/// Dark green stamped steel, a spring tank under the name, a coiled spring down the right end,
/// ivory chicken-head knobs and brass-framed windows.
fn hardware() -> Look {
    let top = rgb(0x1a, 0x45, 0x32);
    let mut t = skin_base(
        top,
        rgb(0x0d, 0x29, 0x1d),
        CREAM,
        rgb(0xd2, 0xd8, 0xbc),
        rgb(0x0a, 0x1c, 0x14),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = BRASS.with_alpha(0.75);
    t.screw_light = rgb(0xf0, 0xda, 0x9c);
    t.screw_dark = rgb(0x76, 0x58, 0x22);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 40);
    t.knob_track = rgb(0x05, 0x12, 0x0c);
    t.lcd = rgb(0x06, 0x14, 0x0e);
    t.button = rgb(0x10, 0x26, 0x1b);
    t.led_off = rgb(0x50, 0x3c, 0x16);
    let mut style = PanelStyle {
        ears: Ears::Custom(tank_ear),
        surface: Surface::Custom(stamped_steel),
        picture: Some(spring_tank),
        lettering: Lettering::Custom {
            caption: BRASS,
            name: tank_name,
            section: coil_title,
        },
        knobs: Knobs::Custom(chicken_head),
        windows: Windows::Custom(brass_window),
        button: Some(brass_button),
        lcd_text: rgb(0xff, 0xda, 0x86),
        lcd_muted: rgb(0x8c, 0xc0, 0x9c),
        button_text: CREAM,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xe8, 0xc4, 0x6c);
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, BRASS, style)
}

fn tank_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x04, 0x0c, 0x08));
}

/// A title whose rule is a stretched spring.
fn coil_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.6;
    let mut p = BezPath::new();
    p.move_to(pt(s.rect.x0, y));
    let mut x = s.rect.x0 + 8.0;
    p.line_to(pt(x, y));
    let mut up = true;
    while x < s.rect.x1 - 10.0 {
        x += 2.0;
        p.line_to(pt(x, y + if up { -1.5 } else { 1.5 }));
        up = !up;
    }
    p.line_to(pt(x + 2.0, y));
    p.line_to(pt(s.rect.x1, y));
    c.stroke(&p.into(), &Stroke::new(0.8), &solid(BRASS));
}

/// The coil of a spring between `a` and `b` (a straight axis), `turns` turns of radius `r`.
fn coil(p: &mut BezPath, a: Point, b: Point, turns: u32, r: f64) {
    let along = (b - a) / f64::from(turns);
    let unit = along.normalize();
    let side = Vec2::new(-unit.y, unit.x) * r;
    let mut at = a;
    p.move_to(at);
    for _ in 0..turns {
        p.curve_to(
            at + side + along * 0.1,
            at + side + along * 0.9,
            at + along * 0.6,
        );
        p.curve_to(at - side + along * 0.5, at - side + along * 0.9, at + along);
        at += along;
    }
}

/// A pan with two long springs stretched between brass hooks.
fn spring_tank(c: &mut DisplayList, _: &Theme, area: Rect) {
    let pan = Rect::new(area.x0 + 1.0, area.y0 + 2.0, area.x1 - 1.0, area.y1 - 2.0);
    c.fill_with(
        RoundedRect::from_rect(pan, 5.0),
        vgrad(pan.y0, pan.y1, rgb(0x6e, 0x7a, 0x72), rgb(0x32, 0x3c, 0x36)),
    );
    let well = pan.inset(-4.0);
    c.fill_with(RoundedRect::from_rect(well, 3.0), rgb(0x07, 0x0e, 0x0a));
    let mut coils = BezPath::new();
    let mut hooks = BezPath::new();
    let mut plates = BezPath::new();
    for k in 0..3u32 {
        let y = well.y0 + well.height() * (f64::from(k) + 0.5) / 3.0;
        coil(
            &mut coils,
            pt(well.x0 + 9.0, y),
            pt(well.x1 - 9.0, y),
            11,
            7.0,
        );
        for (x0, x1) in [
            (well.x0 + 3.0, well.x0 + 9.0),
            (well.x1 - 9.0, well.x1 - 3.0),
        ] {
            hooks.move_to(pt(x0, y));
            hooks.line_to(pt(x1, y));
        }
        for x in [well.x0 + 0.5, well.x1 - 5.5] {
            plates.extend(Rect::new(x, y - 4.0, x + 5.0, y + 4.0).path_elements(0.1));
        }
    }
    c.fill_with(plates, rgb(0x14, 0x1c, 0x16));
    c.stroke(&hooks.into(), &round_stroke(1.6), &solid(BRASS));
    c.stroke(
        &coils.clone().into(),
        &Stroke::new(2.0),
        &solid(rgb(0x50, 0x5a, 0x54)),
    );
    c.stroke(
        &coils.into(),
        &Stroke::new(0.9),
        &solid(rgb(0xea, 0xf0, 0xe6)),
    );
}

/// Stamped ribs in the steel, and a long spring hung down the empty right end.
fn stamped_steel(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 2.0;
    while y < r.y1 {
        dark.move_to(pt(r.x0, y));
        dark.line_to(pt(r.x1, y));
        light.move_to(pt(r.x0, y + 1.0));
        light.line_to(pt(r.x1, y + 1.0));
        y += 9.0;
    }
    c.stroke(
        &dark.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.2)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::WHITE, 0.04)),
    );
    let x = r.x1 - 34.0;
    let (top, foot) = (r.y0 + 8.0, r.y1 - 8.0);
    if foot - top < 30.0 {
        // Folded: the spring lies on its side.
        let y = r.center().y;
        let mut spring = BezPath::new();
        coil(
            &mut spring,
            pt(r.x1 - 170.0, y),
            pt(r.x1 - 24.0, y),
            20,
            11.0,
        );
        c.stroke(
            &spring.into(),
            &Stroke::new(1.4),
            &solid(with_alpha(STEEL, 0.9)),
        );
        return;
    }
    c.fill_with(
        RoundedRect::new(x - 17.0, top, x + 17.0, foot, 8.0),
        with_alpha(Color::BLACK, 0.34),
    );
    let mut spring = BezPath::new();
    coil(&mut spring, pt(x, top + 10.0), pt(x, foot - 10.0), 18, 14.0);
    c.stroke(
        &spring.clone().into(),
        &Stroke::new(3.0),
        &solid(rgb(0x56, 0x64, 0x5a)),
    );
    c.stroke(
        &spring.into(),
        &Stroke::new(1.2),
        &solid(with_alpha(STEEL, 0.9)),
    );
    for y in [top + 6.0, foot - 6.0] {
        c.stroke_with(Circle::new(pt(x, y), 3.4), 1.8, BRASS);
    }
}

/// A folded steel flange with cooling slots.
fn tank_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let mut slots = BezPath::new();
    let mut y = r.y0 + 40.0;
    while y < r.y1 - 40.0 {
        slots.extend(RoundedRect::new(r.x0 + 5.0, y, r.x1 - 5.0, y + 3.0, 1.5).path_elements(0.1));
        y += 8.0;
    }
    c.fill_with(slots, rgb(0x03, 0x08, 0x05));
    let x = if left { r.x1 - 1.0 } else { r.x0 + 1.0 };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.6, BRASS);
}

/// An ivory chicken-head knob on a black skirt: its beak is the pointer.
fn chicken_head(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut dots = BezPath::new();
    for i in 0..=8u32 {
        let p = on(at, 18.4, f64::from(i) / 8.0);
        dots.extend(Circle::new(p, 0.9).path_elements(0.2));
    }
    c.fill_with(dots, t.text_muted);
    if let Some(arc) = value_arc(at, 15.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.4), 12.6),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 12.6),
        vgrad(
            at.y - 12.6,
            at.y + 12.6,
            rgb(0x34, 0x34, 0x30),
            rgb(0x0a, 0x0a, 0x08),
        ),
    );
    let a = KNOB_START + n * KNOB_SWEEP;
    let d = Vec2::new(a.cos(), a.sin());
    let s = Vec2::new(-d.y, d.x);
    let mut head = BezPath::new();
    head.move_to(at + d * 14.0);
    head.curve_to(
        at + d * 5.0 + s * 3.4,
        at + d * 2.0 + s * 8.0,
        at - d * 5.0 + s * 6.4,
    );
    head.curve_to(
        at - d * 11.0 + s * 3.0,
        at - d * 11.0 - s * 3.0,
        at - d * 5.0 - s * 6.4,
    );
    head.curve_to(
        at + d * 2.0 - s * 8.0,
        at + d * 5.0 - s * 3.4,
        at + d * 14.0,
    );
    head.close_path();
    c.fill_with(
        head.clone(),
        vgrad(
            at.y - 11.0,
            at.y + 11.0,
            rgb(0xfa, 0xf4, 0xdc),
            rgb(0xc4, 0xb8, 0x90),
        ),
    );
    c.stroke_with(head, 0.7, rgb(0x2a, 0x24, 0x14));
    c.stroke(
        &Line::new(at + d * 1.0, at + d * 11.5).into(),
        &round_stroke(1.5),
        &solid(rgb(0x6a, 0x1c, 0x10)),
    );
}

/// A brass frame with a screw at each corner.
fn brass_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.8), 3.0),
        2.2,
        vgrad(r.y0, r.y1, rgb(0xf2, 0xd8, 0x90), rgb(0x80, 0x60, 0x26)),
    );
    let mut screws = BezPath::new();
    for p in [
        pt(r.x0, r.y0),
        pt(r.x1, r.y0),
        pt(r.x0, r.y1),
        pt(r.x1, r.y1),
    ] {
        screws.extend(Circle::new(p, 1.7).path_elements(0.2));
    }
    c.fill_with(screws, rgb(0xfa, 0xe8, 0xb0));
}

/// A green steel key in a brass rim.
fn brass_button(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r, 2.5),
        vgrad(r.y0, r.y1, mix(t.button, Color::WHITE, 0.08), t.button),
    );
    c.stroke_with(RoundedRect::from_rect(r, 2.5), 1.1, BRASS);
}

// ---- Moonlit Lake ----

const MOON: Color = rgb(0xf4, 0xf0, 0xd8);
const RIPPLE: Color = rgb(0x8c, 0xb4, 0xf0);

/// A night over still water: a moon and its path under the name, reed ears, pearl moon knobs.
fn moonlit_lake() -> Look {
    let top = rgb(0x16, 0x2c, 0x5a);
    let mut t = skin_base(
        top,
        rgb(0x05, 0x0d, 0x20),
        rgb(0xe8, 0xf0, 0xff),
        rgb(0xb8, 0xcc, 0xee),
        rgb(0x04, 0x0a, 0x18),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = RIPPLE.with_alpha(0.6);
    t.screw_light = rgb(0xd8, 0xe4, 0xf4);
    t.screw_dark = rgb(0x34, 0x46, 0x6c);
    t.bevel_light = Color::from_rgba8(200, 220, 255, 40);
    t.knob_track = rgb(0x02, 0x07, 0x16);
    t.lcd = rgb(0x03, 0x09, 0x1a);
    t.button = rgb(0x10, 0x20, 0x44);
    t.led_off = rgb(0x2a, 0x3c, 0x68);
    let mut style = PanelStyle {
        ears: Ears::Custom(reed_ear),
        surface: Surface::Custom(still_water),
        picture: Some(moon_path),
        lettering: Lettering::Custom {
            caption: RIPPLE,
            name: lake_name,
            section: ripple_title,
        },
        knobs: Knobs::Custom(moon_knob),
        windows: Windows::Custom(lake_window),
        button: Some(pebble),
        lcd_text: MOON,
        lcd_muted: RIPPLE,
        button_text: rgb(0xec, 0xf2, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xa8, 0xc8, 0xff);
    style.display.rule = RIPPLE.with_alpha(0.35);
    Look::new(t, rgb(0x9c, 0xc4, 0xff), style)
}

fn lake_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x04, 0x0a, 0x1a));
}

/// A title over a line that breaks up into ripples.
fn ripple_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.5;
    let mut p = BezPath::new();
    let mut x = s.rect.x0;
    let mut dash = (s.rect.width() * 0.45).max(8.0);
    while x < s.rect.x1 {
        p.move_to(pt(x, y));
        p.line_to(pt((x + dash).min(s.rect.x1), y));
        x += dash + 3.0;
        dash = (dash * 0.55).max(2.0);
    }
    c.stroke(
        &p.into(),
        &round_stroke(1.2),
        &solid(with_alpha(RIPPLE, 0.85)),
    );
}

/// The moon over a far shore and its broken path on the water.
fn moon_path(c: &mut DisplayList, _: &Theme, area: Rect) {
    let horizon = area.y0 + area.height() * 0.46;
    let cx = area.center().x + 6.0;
    c.fill_with(
        RoundedRect::new(area.x0, area.y0, area.x1, area.y1, 4.0),
        vgrad(
            area.y0,
            area.y1,
            rgb(0x0a, 0x14, 0x34),
            rgb(0x0c, 0x1e, 0x42),
        ),
    );
    let moon = pt(cx, area.y0 + (horizon - area.y0) * 0.5);
    c.fill_with(Circle::new(moon, 17.0), with_alpha(MOON, 0.1));
    c.fill_with(Circle::new(moon, 11.0), MOON);
    let mut seas = BezPath::new();
    for (dx, dy, r) in [(-3.5, -2.0, 2.6), (2.5, 3.5, 2.0), (3.0, -4.0, 1.3)] {
        seas.extend(Circle::new(moon + Vec2::new(dx, dy), r).path_elements(0.1));
    }
    c.fill_with(seas, rgb(0xd2, 0xd0, 0xc0));
    let mut stars = BezPath::new();
    for p in scatter(Rect::new(area.x0, area.y0, area.x1, horizon - 14.0), 14, 41) {
        if (p - moon).hypot() > 15.0 {
            stars.extend(Circle::new(p, 0.7).path_elements(0.2));
        }
    }
    c.fill_with(stars, rgb(0xd8, 0xe4, 0xff));
    // The far shore with its firs.
    let mut shore = BezPath::new();
    shore.move_to(pt(area.x0, horizon));
    let mut x = area.x0;
    for h in [5.0, 9.0, 4.0, 11.0, 7.0, 3.0, 2.0, 2.0, 2.5, 6.0, 10.0, 5.0] {
        shore.line_to(pt(x + 3.3, horizon - h));
        x += area.width() / 12.0;
        shore.line_to(pt(x, horizon - 1.5));
    }
    shore.line_to(pt(area.x1, horizon));
    shore.close_path();
    c.fill_with(shore, rgb(0x02, 0x06, 0x12));
    // The path: broken bars, wider as they come nearer.
    let mut path = BezPath::new();
    let mut y = horizon + 3.0;
    let mut i = 0u32;
    while y < area.y1 - 1.0 {
        let k = (y - horizon) / (area.y1 - horizon);
        let half = 4.0 + 17.0 * k;
        let shift = f64::from((i * 7) % 5) - 2.0;
        path.move_to(pt(cx + shift * (1.0 + 2.0 * k) - half * 0.7, y));
        path.line_to(pt(cx + shift * (1.0 + 2.0 * k) + half * 0.6, y));
        if i % 2 == 1 {
            path.move_to(pt(cx - half - 4.0, y + 1.5));
            path.line_to(pt(cx - half + 1.0, y + 1.5));
        }
        y += 3.0 + 2.5 * k;
        i += 1;
    }
    c.stroke(
        &path.into(),
        &round_stroke(1.4),
        &solid(with_alpha(MOON, 0.85)),
    );
}

/// Faint ripples across the whole body and a soft ring of rings on the water at the right.
fn still_water(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut ripples = BezPath::new();
    for (i, p) in scatter(r, (r.area() / 1500.0) as u32, 5)
        .into_iter()
        .enumerate()
    {
        let w = 5.0 + f64::from(i as u32 % 4) * 4.0;
        ripples.move_to(p);
        ripples.line_to(p + Vec2::new(w, 0.0));
    }
    c.stroke(
        &ripples.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(RIPPLE, 0.12)),
    );
    // Drops have touched the water at the far right.
    let mut rings = BezPath::new();
    let at = pt(r.x1 - 40.0, r.y0 + r.height() * 0.66);
    for k in 1..=6u32 {
        let k = f64::from(k);
        rings.extend(Ellipse::new(at, (k * 6.4, k * 2.3), 0.0).path_elements(0.2));
    }
    let small = pt(r.x1 - 62.0, r.y0 + r.height() * 0.24);
    for k in 1..=3u32 {
        let k = f64::from(k);
        rings.extend(Ellipse::new(small, (k * 6.0, k * 1.9), 0.0).path_elements(0.2));
    }
    c.push_clip(&r.into());
    c.stroke(
        &rings.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(RIPPLE, 0.36)),
    );
    c.pop_clip();
}

/// A night bank with reeds and cat-tails standing in it.
fn reed_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let (mut stems, mut heads) = (BezPath::new(), BezPath::new());
    for (i, (fx, tall)) in [(3.0, 0.45), (7.5, 0.72), (12.0, 0.3)]
        .into_iter()
        .enumerate()
    {
        let x = if left { r.x0 + fx } else { r.x1 - fx };
        let top = r.y1 - r.height() * tall;
        stems.move_to(pt(x, r.y1));
        stems.quad_to(pt(x - 1.0, (top + r.y1) / 2.0), pt(x + 1.5, top));
        if i < 2 {
            heads.extend(
                RoundedRect::new(x - 0.6, top + 2.0, x + 3.2, top + 14.0, 1.9).path_elements(0.1),
            );
        }
    }
    c.stroke(
        &stems.into(),
        &round_stroke(1.1),
        &solid(rgb(0x4c, 0x74, 0x8c)),
    );
    c.fill_with(heads, rgb(0x5c, 0x54, 0x58));
}

/// A pearl moon lit from one side, its lit ring the value.
fn moon_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.8, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.8),
        &solid(with_alpha(RIPPLE, 0.45)),
    );
    if let Some(arc) = value_arc(at, 16.8, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.0, 2.6), 13.0),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 13.0),
        Gradient::new_radial(at + Vec2::new(-4.0, -5.0), 20.0)
            .with_stops([rgb(0xfc, 0xfa, 0xee), rgb(0x8c, 0xa0, 0xc8)]),
    );
    let mut craters = BezPath::new();
    for (dx, dy, r) in [
        (-5.0, 3.0, 2.6),
        (4.0, -5.5, 1.9),
        (5.0, 5.0, 1.6),
        (-2.0, -6.0, 1.0),
    ] {
        craters.extend(Circle::new(at + Vec2::new(dx, dy), r).path_elements(0.1));
    }
    c.fill_with(craters, with_alpha(rgb(0x40, 0x50, 0x78), 0.22));
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 11.6, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x08, 0x12, 0x30)),
    );
}

/// A pale line with a softer second one round it, like a ring on water.
fn lake_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r, 7.0),
        1.1,
        with_alpha(RIPPLE, 0.85),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.4), 9.0),
        0.8,
        with_alpha(RIPPLE, 0.3),
    );
}

/// A smooth dark pebble with moonlight on its upper edge.
fn pebble(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = r.height() / 2.0;
    c.fill_with(RoundedRect::from_rect(r, round), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r, round),
        1.0,
        vgrad(r.y0, r.y1, rgb(0xc8, 0xdc, 0xff), rgb(0x1c, 0x30, 0x5c)),
    );
}

// ---- Temple ----

const UMBER: Color = rgb(0x38, 0x1c, 0x0a);
const TERRACOTTA: Color = rgb(0x9c, 0x38, 0x10);
const STONE_LIGHT: Color = rgb(0xf8, 0xe6, 0xc0);
const STONE_SHADE: Color = rgb(0x9c, 0x74, 0x48);

/// Warm sandstone: a colonnade under the name, fluted column ears, column-drum knobs and a
/// meander under every title.
fn temple() -> Look {
    let top = rgb(0xea, 0xcc, 0x9e);
    let mut t = skin_base(
        top,
        rgb(0xd6, 0xb2, 0x80),
        UMBER,
        rgb(0x44, 0x24, 0x10),
        rgb(0xb8, 0x90, 0x60),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.warning = rgb(0x50, 0x2a, 0x00);
    t.section_line = TERRACOTTA.with_alpha(0.8);
    t.screw_light = rgb(0xf4, 0xe0, 0xb8);
    t.screw_dark = rgb(0x8c, 0x66, 0x3c);
    t.bevel_light = Color::from_rgba8(255, 244, 214, 170);
    t.knob_track = rgb(0x8c, 0x6a, 0x44);
    t.lcd = rgb(0x24, 0x15, 0x0b);
    t.button = rgb(0x42, 0x27, 0x14);
    t.led_off = rgb(0x6c, 0x38, 0x1c);
    let mut style = PanelStyle {
        ears: Ears::Custom(column_ear),
        surface: Surface::Custom(sandstone),
        picture: Some(colonnade),
        lettering: Lettering::Custom {
            caption: rgb(0x70, 0x26, 0x06),
            name: temple_name,
            section: meander_title,
        },
        knobs: Knobs::Custom(drum_knob),
        windows: Windows::Custom(niche),
        button: Some(stone_block),
        lcd_text: rgb(0xff, 0xd8, 0x90),
        lcd_muted: rgb(0xd4, 0xa4, 0x70),
        button_text: rgb(0xfa, 0xe8, 0xc4),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xf0, 0xa8, 0x50);
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, TERRACOTTA, style)
}

fn temple_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xfa, 0xec, 0xcc));
}

/// A carved title over a running meander.
fn meander_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let (y0, y1) = (s.rect.y0 + 9.4, s.rect.y0 + 13.0);
    let mut p = BezPath::new();
    let mut x = s.rect.x0;
    p.move_to(pt(x, y1));
    while x + 8.0 <= s.rect.x1 {
        p.line_to(pt(x, y0));
        p.line_to(pt(x + 6.0, y0));
        p.line_to(pt(x + 6.0, y1 - 1.6));
        p.line_to(pt(x + 3.0, y1 - 1.6));
        p.move_to(pt(x, y1));
        p.line_to(pt(x + 8.0, y1));
        x += 8.0;
    }
    c.stroke(
        &p.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(TERRACOTTA, 0.9)),
    );
}

/// A front of four fluted columns under a pediment, on three steps.
fn colonnade(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (x0, x1) = (area.x0 + 3.0, area.x1 - 3.0);
    let mid = (x0 + x1) / 2.0;
    let roof = area.y0 + 18.0;
    let steps = area.y1 - 11.0;
    // The shade inside the porch.
    c.fill_with(
        Rect::new(x0 + 3.0, roof, x1 - 3.0, steps),
        vgrad(roof, steps, rgb(0x58, 0x36, 0x1c), rgb(0x8c, 0x62, 0x3a)),
    );
    let mut gable = BezPath::new();
    gable.move_to(pt(x0 - 2.0, roof - 6.0));
    gable.line_to(pt(mid, area.y0 + 1.0));
    gable.line_to(pt(x1 + 2.0, roof - 6.0));
    gable.close_path();
    c.fill_with(gable.clone(), STONE_LIGHT);
    c.stroke_with(gable, 1.0, UMBER);
    c.stroke_with(Circle::new(pt(mid, roof - 9.5), 2.4), 1.0, TERRACOTTA);
    let beam = Rect::new(x0 - 1.0, roof - 6.0, x1 + 1.0, roof + 1.0);
    c.fill_with(beam, STONE_LIGHT);
    c.stroke_with(beam, 0.9, UMBER);
    let mut frieze = BezPath::new();
    let mut x = beam.x0 + 5.0;
    while x < beam.x1 - 3.0 {
        frieze.move_to(pt(x, roof - 4.0));
        frieze.line_to(pt(x, roof - 1.0));
        x += 6.0;
    }
    c.stroke(&frieze.into(), &Stroke::new(1.6), &solid(TERRACOTTA));
    let wide = (x1 - x0) / 4.0;
    let (mut shafts, mut flutes, mut caps) = (BezPath::new(), BezPath::new(), BezPath::new());
    for i in 0..4u32 {
        let cx = x0 + wide * (f64::from(i) + 0.5);
        shafts.move_to(pt(cx - 4.6, steps));
        shafts.line_to(pt(cx - 3.6, roof + 5.0));
        shafts.line_to(pt(cx + 3.6, roof + 5.0));
        shafts.line_to(pt(cx + 4.6, steps));
        shafts.close_path();
        for dx in [-1.8, 1.2] {
            flutes.move_to(pt(cx + dx, roof + 6.0));
            flutes.line_to(pt(cx + dx * 1.25, steps - 1.0));
        }
        caps.extend(Rect::new(cx - 6.4, roof + 1.5, cx + 6.4, roof + 3.6).path_elements(0.1));
        caps.extend(Rect::new(cx - 5.0, roof + 3.6, cx + 5.0, roof + 5.6).path_elements(0.1));
    }
    c.fill_with(
        shafts,
        vgrad(roof, steps, STONE_LIGHT, rgb(0xd8, 0xb4, 0x82)),
    );
    c.stroke(&flutes.into(), &Stroke::new(1.0), &solid(STONE_SHADE));
    c.fill_with(caps, STONE_LIGHT);
    for (i, ink) in [STONE_LIGHT, STONE_SHADE, STONE_LIGHT]
        .into_iter()
        .enumerate()
    {
        let k = i as f64;
        let y = steps + k * 3.6;
        c.fill_with(
            Rect::new(x0 - 1.0 - k * 1.6, y, x1 + 1.0 + k * 1.6, y + 3.6),
            ink,
        );
    }
}

/// Dressed blocks, grain, and two great columns standing at the empty right end.
fn sandstone(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut joints = BezPath::new();
    let course = 34.0;
    let mut y = r.y0 + 22.0;
    let mut row = 0u32;
    while y < r.y1 {
        joints.move_to(pt(r.x0, y));
        joints.line_to(pt(r.x1, y));
        let mut x = r.x0 + if row.is_multiple_of(2) { 40.0 } else { 88.0 };
        while x < r.x1 {
            joints.move_to(pt(x, y));
            joints.line_to(pt(x, (y + course).min(r.y1)));
            x += 96.0;
        }
        y += course;
        row += 1;
    }
    c.stroke(
        &joints.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(UMBER, 0.14)),
    );
    let mut grain = BezPath::new();
    for p in scatter(r, (r.area() / 500.0) as u32, 17) {
        grain.move_to(p);
        grain.line_to(p + Vec2::new(1.0, 0.0));
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(UMBER, 0.18)),
    );
    if r.height() < 90.0 {
        return;
    }
    let (mut body, mut flutes, mut caps) = (BezPath::new(), BezPath::new(), BezPath::new());
    for x in [r.x1 - 37.0, r.x1 - 12.0] {
        let (top, foot) = (r.y0 + 20.0, r.y1 - 12.0);
        body.extend(Rect::new(x - 8.0, top, x + 8.0, foot).path_elements(0.1));
        for dx in [-4.8, -1.6, 1.6, 4.8] {
            flutes.move_to(pt(x + dx, top + 2.0));
            flutes.line_to(pt(x + dx, foot - 2.0));
        }
        caps.extend(Rect::new(x - 11.0, top - 8.0, x + 11.0, top - 3.0).path_elements(0.1));
        caps.extend(Rect::new(x - 9.5, top - 3.0, x + 9.5, top).path_elements(0.1));
        caps.extend(Rect::new(x - 10.5, foot, x + 10.5, foot + 6.0).path_elements(0.1));
    }
    c.fill_with(body, with_alpha(STONE_LIGHT, 0.75));
    c.stroke(
        &flutes.into(),
        &Stroke::new(1.8),
        &solid(with_alpha(STONE_SHADE, 0.55)),
    );
    c.fill_with(caps, with_alpha(STONE_SHADE, 0.6));
}

/// A half column with its capital and base.
fn column_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    c.fill_with(
        Rect::new(r.x0 + 2.0, r.y0 + 8.0, r.x1 - 2.0, r.y1 - 8.0),
        STONE_LIGHT,
    );
    let mut flutes = BezPath::new();
    for dx in [5.0, 8.5, 12.0] {
        flutes.move_to(pt(r.x0 + dx, r.y0 + 9.0));
        flutes.line_to(pt(r.x0 + dx, r.y1 - 9.0));
    }
    c.stroke(&flutes.into(), &Stroke::new(1.4), &solid(STONE_SHADE));
    for y in [r.y0, r.y1 - 8.0] {
        c.fill_with(Rect::new(r.x0, y, r.x1, y + 8.0), rgb(0xe4, 0xc4, 0x94));
        c.stroke_with(
            Line::new(pt(r.x0, y + 4.0), pt(r.x1, y + 4.0)),
            1.0,
            STONE_SHADE,
        );
    }
}

/// A column drum seen from above: a fluted rim round a smooth face with an incised pointer.
fn drum_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(UMBER, 0.45)),
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 2.6), 13.6),
        with_alpha(UMBER, 0.35),
    );
    let mut drum = BezPath::new();
    let scallop = std::f64::consts::TAU / 16.0;
    for i in 0..16u32 {
        let a = f64::from(i) * scallop;
        let p = at + Vec2::new(a.cos(), a.sin()) * 14.0;
        let mid = a + scallop / 2.0;
        let q = at + Vec2::new(mid.cos(), mid.sin()) * 11.4;
        let b = a + scallop;
        let next = at + Vec2::new(b.cos(), b.sin()) * 14.0;
        if i == 0 {
            drum.move_to(p);
        }
        drum.quad_to(q, next);
    }
    drum.close_path();
    c.fill_with(
        drum.clone(),
        vgrad(at.y - 14.0, at.y + 14.0, STONE_LIGHT, STONE_SHADE),
    );
    c.stroke_with(drum, 0.9, UMBER);
    c.fill_with(
        Circle::new(at, 9.4),
        vgrad(
            at.y - 9.4,
            at.y + 9.4,
            rgb(0xe8, 0xca, 0x98),
            rgb(0xfa, 0xe8, 0xc0),
        ),
    );
    c.stroke_with(Circle::new(at, 9.4), 0.7, with_alpha(UMBER, 0.55));
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 10.6, n)).into(),
        &round_stroke(2.6),
        &solid(UMBER),
    );
}

/// A niche cut in the stone under a projecting lintel.
fn niche(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        Rect::from_points(r.origin(), pt(r.x1, r.y1)).inset(0.8),
        1.8,
        vgrad(r.y0, r.y1, STONE_SHADE, STONE_LIGHT),
    );
    let lintel = Rect::new(r.x0 - 3.0, r.y0 - 1.6, r.x1 + 3.0, r.y0 + 1.4);
    c.fill_with(lintel, STONE_LIGHT);
    c.stroke_with(lintel, 0.8, UMBER);
}

/// A block of dark stone with a chamfered light edge.
fn stone_block(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r, t.button);
    c.stroke_with(
        r.inset(-0.6),
        1.2,
        vgrad(r.y0, r.y1, STONE_LIGHT, STONE_SHADE),
    );
}
