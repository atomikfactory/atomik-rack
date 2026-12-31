//! The skins of the Gain Tool: Hardware, Barometer and Chalk.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{
    KNOB_START, KNOB_SWEEP, arc_path, fader_travel, round_stroke, solid, vgrad, with_alpha,
};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::scatter;
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.gain-tool";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Barometer => Some(barometer()),
        SkinId::Chalk => Some(chalk()),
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

// ---- Hardware: bright aluminium, one red line ----

const RED: Color = rgb(0xc8, 0x10, 0x10);
const GRAPHITE: Color = rgb(0x14, 0x15, 0x17);
const ALU_DARK: Color = rgb(0x74, 0x78, 0x7e);

/// Plain bright brushed aluminium, turned knobs, and a single red line.
fn hardware() -> Look {
    let top = rgb(0xe4, 0xea, 0xf2);
    let mut t = skin_base(
        top,
        rgb(0xb6, 0xbc, 0xc4),
        GRAPHITE,
        rgb(0x26, 0x28, 0x2c),
        rgb(0xc8, 0xcb, 0xce),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = GRAPHITE.with_alpha(0.35);
    t.screw_light = rgb(0xfa, 0xfa, 0xfa);
    t.screw_dark = ALU_DARK;
    t.knob_track = rgb(0x54, 0x58, 0x5e);
    t.lcd = rgb(0x14, 0x15, 0x17);
    t.button = rgb(0xe6, 0xe8, 0xea);
    t.led_off = rgb(0x94, 0x8a, 0x8a);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(milled_ear),
        surface: Surface::Custom(red_line),
        picture: Some(vent_slots),
        lettering: Lettering::Custom {
            caption: rgb(0x30, 0x32, 0x36),
            name: plain_name,
            section: plain_title,
        },
        knobs: Knobs::Custom(turned_knob),
        fader: Some(alu_fader),
        windows: Windows::Custom(milled_window),
        button: Some(alu_key),
        lcd_text: rgb(0xff, 0x70, 0x60),
        lcd_muted: rgb(0xc4, 0xc8, 0xcc),
        button_text: GRAPHITE,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    Look::new(t, RED, style)
}

fn plain_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title with a short heavy stroke and a hairline, nothing more.
fn plain_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, GRAPHITE);
    let y = s.rect.y0 + 10.5;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        0.6,
        t.section_line,
    );
    c.fill_with(
        Rect::new(s.rect.x0, y - 1.4, s.rect.x0 + 14.0, y + 1.0),
        GRAPHITE,
    );
}

/// Fine brushing across the whole plate and the one red line along its foot.
fn red_line(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 1.0;
    let mut i = 0u32;
    while y < r.y1 {
        let split = r.x0 + r.width() * f64::from((i * 41 + 7) % 89) / 89.0;
        light.move_to(pt(r.x0, y));
        light.line_to(pt(split, y));
        dark.move_to(pt(split, y + 0.9));
        dark.line_to(pt(r.x1, y + 0.9));
        y += 2.2;
        i += 1;
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.32)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::BLACK, 0.05)),
    );
    let y = r.y1 - (r.height() * 0.1).min(8.0);
    c.fill_with(Rect::new(r.x0, y - 1.2, r.x1, y + 1.2), RED);
    c.stroke_with(
        Line::new(pt(r.x0, y + 2.0), pt(r.x1, y + 2.0)),
        0.8,
        with_alpha(Color::WHITE, 0.9),
    );
}

/// A few milled cooling slots, the only ornament.
fn vent_slots(c: &mut DisplayList, _: &Theme, area: Rect) {
    let mut slots = BezPath::new();
    let mut lips = BezPath::new();
    let mut y = area.y0 + 12.0;
    while y < area.y1 - 8.0 {
        slots.extend(
            RoundedRect::new(area.x0 + 6.0, y, area.x1 - 6.0, y + 4.6, 2.3).path_elements(0.1),
        );
        lips.move_to(pt(area.x0 + 8.0, y + 5.6));
        lips.line_to(pt(area.x1 - 8.0, y + 5.6));
        y += 11.0;
    }
    c.fill_with(slots, rgb(0x4a, 0x4e, 0x54));
    c.stroke(&lips.into(), &Stroke::new(1.0), &solid(Color::WHITE));
}

/// A milled aluminium flange with chamfers.
fn milled_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [
                rgb(0xf4, 0xf5, 0xf6),
                rgb(0xb4, 0xb8, 0xbd),
                rgb(0xe0, 0xe2, 0xe4),
            ],
        ),
    );
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.2, ALU_DARK);
}

/// A solid turned knob with a knurled edge and one red pointer.
fn turned_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let k = f64::from(i) / 10.0;
        ticks.move_to(on(at, 16.6, k));
        ticks.line_to(on(at, if i % 5 == 0 { 19.6 } else { 18.4 }, k));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.8), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(1.8), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 3.0), 13.6),
        with_alpha(Color::BLACK, 0.28),
    );
    c.fill_with(
        Circle::new(at, 13.6),
        vgrad(
            at.y - 13.6,
            at.y + 13.6,
            rgb(0xfa, 0xfb, 0xfc),
            rgb(0x80, 0x85, 0x8c),
        ),
    );
    let mut knurl = BezPath::new();
    for i in 0..36u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 36.0;
        let d = Vec2::new(a.cos(), a.sin());
        knurl.move_to(at + d * 11.2);
        knurl.line_to(at + d * 13.4);
    }
    c.stroke(
        &knurl.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::BLACK, 0.35)),
    );
    // The spun face: light in two wedges.
    c.fill_with(
        Circle::new(at, 10.4),
        Brush::Gradient(
            Gradient::new_sweep(at, 0.0, std::f32::consts::TAU).with_stops([
                rgb(0xf6, 0xf7, 0xf8),
                rgb(0xae, 0xb2, 0xb8),
                rgb(0xf0, 0xf1, 0xf3),
                rgb(0xae, 0xb2, 0xb8),
                rgb(0xf6, 0xf7, 0xf8),
            ]),
        ),
    );
    c.stroke_with(Circle::new(at, 10.4), 0.7, with_alpha(Color::BLACK, 0.3));
    c.stroke(
        &Line::new(on(at, 4.0, n), on(at, 13.0, n)).into(),
        &round_stroke(2.4),
        &solid(RED),
    );
}

/// An aluminium cap with a red line across it.
fn alu_fader(c: &mut DisplayList, t: &Theme, r: Rect, n: f64, accent: Color) {
    let (x, top, bottom) = fader_travel(r);
    c.fill_with(
        RoundedRect::new(x - 2.4, top - 2.0, x + 2.4, bottom + 2.0, 2.4),
        t.knob_track,
    );
    let y = bottom - (bottom - top) * n;
    c.stroke(
        &Line::new(pt(x, bottom), pt(x, y)).into(),
        &round_stroke(2.0),
        &solid(accent),
    );
    let cap = Rect::new(x - 11.0, y - 6.0, x + 11.0, y + 6.0);
    c.fill_with(
        RoundedRect::from_rect(cap + Vec2::new(2.0, 1.0), 2.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        RoundedRect::from_rect(cap, 2.0),
        vgrad(cap.y0, cap.y1, rgb(0xfa, 0xfb, 0xfc), rgb(0x8c, 0x90, 0x98)),
    );
    c.stroke_with(RoundedRect::from_rect(cap, 2.0), 0.8, ALU_DARK);
    c.stroke_with(
        Line::new(pt(cap.x0 + 1.0, y), pt(cap.x1 - 1.0, y)),
        2.2,
        RED,
    );
}

/// A window let into the plate: a fine dark edge and a light lip below.
fn milled_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.4), 3.0),
        1.4,
        vgrad(r.y0, r.y1, rgb(0x50, 0x54, 0x5a), Color::WHITE),
    );
}

/// A flat aluminium key.
fn alu_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r, 2.0),
        vgrad(r.y0, r.y1, mix(t.button, Color::WHITE, 0.6), t.button),
    );
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 0.9, ALU_DARK);
}

// ---- Barometer ----

const BRASS: Color = rgb(0xdc, 0xb4, 0x64);
const BRASS_LIGHT: Color = rgb(0xfa, 0xe4, 0xa4);
const BRASS_DARK: Color = rgb(0x7c, 0x58, 0x1e);
const IVORY: Color = rgb(0xf4, 0xea, 0xd0);
const SEPIA: Color = rgb(0x3c, 0x22, 0x10);

/// Polished mahogany with brass: a weather glass under the name, a carved rosette at the right.
fn barometer() -> Look {
    let top = rgb(0x5e, 0x22, 0x16);
    let mut t = skin_base(
        top,
        rgb(0x34, 0x10, 0x0a),
        rgb(0xfa, 0xee, 0xd4),
        rgb(0xec, 0xd4, 0xac),
        rgb(0x2a, 0x0c, 0x06),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = BRASS.with_alpha(0.85);
    t.screw_light = BRASS_LIGHT;
    t.screw_dark = BRASS_DARK;
    t.bevel_light = Color::from_rgba8(255, 220, 180, 50);
    t.knob_track = rgb(0x16, 0x07, 0x03);
    t.lcd = rgb(0x18, 0x0b, 0x06);
    t.button = rgb(0x2c, 0x10, 0x08);
    t.led_off = rgb(0x6c, 0x44, 0x18);
    let mut style = PanelStyle {
        ears: Ears::Custom(moulding_ear),
        surface: Surface::Custom(mahogany),
        picture: Some(weather_glass),
        lettering: Lettering::Custom {
            caption: BRASS_LIGHT,
            name: brass_name,
            section: scroll_title,
        },
        knobs: Knobs::Custom(brass_knob),
        fader: Some(brass_fader),
        windows: Windows::Custom(brass_window),
        button: Some(brass_key),
        lcd_text: rgb(0xff, 0xd8, 0x80),
        lcd_muted: rgb(0xd0, 0xa8, 0x74),
        button_text: rgb(0xfa, 0xe8, 0xc0),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    Look::new(t, BRASS, style)
}

fn brass_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.0, 1.4);
    under.color = rgb(0x12, 0x04, 0x00);
    c.text(&under);
    c.text(&run);
}

/// A title over a brass inlay that ends in a small curl at each side.
fn scroll_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.5;
    let (a, b) = (s.rect.x0 + 3.0, s.rect.x1 - 3.0);
    let mut p = BezPath::new();
    p.move_to(pt(a, y));
    p.line_to(pt(b, y));
    p.extend(Circle::new(pt(a - 1.4, y), 1.6).path_elements(0.1));
    p.extend(Circle::new(pt(b + 1.4, y), 1.6).path_elements(0.1));
    c.stroke(&p.into(), &Stroke::new(0.9), &solid(BRASS));
}

/// A brass-bezelled weather dial with sun, cloud and rain in place of figures, and a finial.
fn weather_glass(c: &mut DisplayList, _: &Theme, area: Rect) {
    let at = pt(area.center().x, area.center().y + 3.0);
    let r = (area.width() / 2.0 - 3.0).min(area.height() / 2.0 - 4.0);
    c.fill_with(Circle::new(at + Vec2::new(0.0, -r - 1.0), 3.4), BRASS);
    c.fill_with(
        Circle::new(at + Vec2::new(1.5, 2.5), r),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, r),
        vgrad(at.y - r, at.y + r, BRASS_LIGHT, BRASS_DARK),
    );
    c.stroke_with(
        Circle::new(at, r - 3.4),
        1.6,
        vgrad(at.y - r, at.y + r, BRASS_DARK, BRASS_LIGHT),
    );
    let face = r - 5.4;
    c.fill_with(Circle::new(at, face), IVORY);
    let mut ticks = BezPath::new();
    for i in 0..48u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 48.0;
        let d = Vec2::new(a.cos(), a.sin());
        ticks.move_to(at + d * (face - if i % 4 == 0 { 4.6 } else { 2.6 }));
        ticks.line_to(at + d * (face - 1.0));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.6), &solid(SEPIA));
    // Sun on the right, cloud on top, rain on the left.
    let sun = at + Vec2::new(face * 0.5, 2.0);
    let mut rays = BezPath::new();
    for i in 0..8u32 {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_4;
        let d = Vec2::new(a.cos(), a.sin());
        rays.move_to(sun + d * 3.8);
        rays.line_to(sun + d * 6.0);
    }
    c.stroke(
        &rays.into(),
        &Stroke::new(0.9),
        &solid(rgb(0x9c, 0x50, 0x0c)),
    );
    c.fill_with(Circle::new(sun, 2.8), rgb(0xd0, 0x80, 0x18));
    let mut cloud = BezPath::new();
    for (dx, dy, rr) in [(-4.0, 1.0, 3.4), (0.5, -1.2, 4.4), (5.0, 1.4, 3.0)] {
        cloud.extend(Circle::new(at + Vec2::new(dx, dy - face * 0.45), rr).path_elements(0.1));
    }
    c.fill_with(cloud, rgb(0x70, 0x66, 0x5c));
    let rain = at + Vec2::new(-face * 0.52, 0.0);
    let mut drops = BezPath::new();
    for (dx, dy) in [(-3.0, -3.0), (2.0, -1.0), (-2.0, 4.0), (3.0, 6.0)] {
        drops.move_to(rain + Vec2::new(dx, dy));
        drops.line_to(rain + Vec2::new(dx - 1.6, dy + 4.0));
    }
    c.stroke(
        &drops.into(),
        &round_stroke(1.2),
        &solid(rgb(0x28, 0x4c, 0x78)),
    );
    // The hand, with a curled tail.
    let a: f64 = 1.95;
    let d = Vec2::new(a.cos(), a.sin());
    c.stroke(
        &Line::new(at - d * (face - 6.0), at + d * (face * 0.45)).into(),
        &round_stroke(1.3),
        &solid(SEPIA),
    );
    c.stroke_with(Circle::new(at + d * (face * 0.45 + 2.0), 2.2), 1.0, SEPIA);
    c.fill_with(Circle::new(at, 2.6), BRASS_DARK);
}

/// Long wavy grain, and a rosette carved and inlaid with brass at the right.
fn mahogany(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut dark, mut red) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 3.0;
    let mut i = 0u32;
    while y < r.y1 {
        let path = if i.is_multiple_of(3) {
            &mut red
        } else {
            &mut dark
        };
        path.move_to(pt(r.x0, y));
        let mut x = r.x0;
        let mut up = i.is_multiple_of(2);
        while x < r.x1 {
            let lift = if up { -3.0 } else { 3.0 };
            path.quad_to(pt(x + 45.0, y + lift), pt(x + 90.0, y));
            up = !up;
            x += 90.0;
        }
        y += 4.0 + f64::from((i * 5) % 4);
        i += 1;
    }
    c.push_clip(&r.into());
    c.stroke(
        &dark.into(),
        &Stroke::new(1.2),
        &solid(with_alpha(Color::BLACK, 0.2)),
    );
    c.stroke(
        &red.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(rgb(0xd0, 0x60, 0x30), 0.14)),
    );
    c.pop_clip();
    c.stroke_with(
        Rect::new(r.x0 + 4.0, r.y0 + 3.0, r.x1 - 4.0, r.y1 - 4.0),
        0.8,
        with_alpha(BRASS, 0.3),
    );
    if r.height() < 90.0 {
        return;
    }
    let at = pt(r.x1 - 62.0, r.y1 - 76.0);
    c.fill_with(Circle::new(at, 50.0), with_alpha(Color::BLACK, 0.25));
    let mut petals = BezPath::new();
    for i in 0..16u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 16.0;
        let long = if i % 2 == 0 { 40.0 } else { 27.0 };
        let d = Vec2::new(a.cos(), a.sin());
        let s = Vec2::new(-d.y, d.x) * 7.0;
        petals.move_to(at + d * 8.0);
        petals.quad_to(at + d * (long * 0.7) + s, at + d * long);
        petals.quad_to(at + d * (long * 0.7) - s, at + d * 8.0);
    }
    c.stroke(
        &petals.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(BRASS, 0.75)),
    );
    for (rr, w) in [(8.0, 1.6), (45.0, 1.2), (50.0, 0.7)] {
        c.stroke_with(Circle::new(at, rr), w, with_alpha(BRASS, 0.8));
    }
}

/// A turned mahogany moulding with a brass strip.
fn moulding_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [t.ear, rgb(0x8c, 0x38, 0x22), t.ear, rgb(0x5c, 0x1e, 0x12)],
        ),
    );
    let x = if left { r.x1 - 2.0 } else { r.x0 + 2.0 };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.8, BRASS);
}

/// A fluted brass knob with a mahogany boss and a pointed brass hand.
fn brass_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=12u32 {
        let k = f64::from(i) / 12.0;
        ticks.move_to(on(at, 16.8, k));
        ticks.line_to(on(at, if i % 3 == 0 { 19.8 } else { 18.4 }, k));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.8), &solid(BRASS));
    if let Some(arc) = value_arc(at, 15.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.6), 13.4),
        with_alpha(Color::BLACK, 0.45),
    );
    let mut lobes = BezPath::new();
    for i in 0..10u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 10.0;
        let p = at + Vec2::new(a.cos(), a.sin()) * 10.4;
        lobes.extend(Circle::new(p, 3.2).path_elements(0.1));
    }
    lobes.extend(Circle::new(at, 10.6).path_elements(0.1));
    c.fill_with(
        lobes,
        vgrad(at.y - 13.6, at.y + 13.6, BRASS_LIGHT, BRASS_DARK),
    );
    c.fill_with(
        Circle::new(at, 9.0),
        vgrad(
            at.y - 9.0,
            at.y + 9.0,
            rgb(0x86, 0x32, 0x1e),
            rgb(0x30, 0x0c, 0x06),
        ),
    );
    let a = KNOB_START + n * KNOB_SWEEP;
    let d = Vec2::new(a.cos(), a.sin());
    let s = Vec2::new(-d.y, d.x);
    let mut hand = BezPath::new();
    hand.move_to(at + d * 12.6);
    hand.line_to(at + s * 2.6);
    hand.line_to(at - s * 2.6);
    hand.close_path();
    c.fill_with(hand.clone(), t.text);
    c.stroke_with(hand, 0.6, SEPIA);
    c.fill_with(Circle::new(at, 2.8), BRASS_LIGHT);
}

/// A brass slide with a turned knob for a grip.
fn brass_fader(c: &mut DisplayList, t: &Theme, r: Rect, n: f64, accent: Color) {
    let (x, top, bottom) = fader_travel(r);
    c.fill_with(
        RoundedRect::new(x - 4.0, top - 3.0, x + 4.0, bottom + 3.0, 4.0),
        t.knob_track,
    );
    c.stroke_with(
        RoundedRect::new(x - 4.0, top - 3.0, x + 4.0, bottom + 3.0, 4.0),
        1.0,
        BRASS_DARK,
    );
    let y = bottom - (bottom - top) * n;
    c.stroke(
        &Line::new(pt(x, bottom), pt(x, y)).into(),
        &round_stroke(2.4),
        &solid(accent),
    );
    let cap = Rect::new(x - 11.0, y - 6.0, x + 11.0, y + 6.0);
    c.fill_with(
        RoundedRect::from_rect(cap + Vec2::new(2.0, 1.0), 6.0),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        RoundedRect::from_rect(cap, 6.0),
        vgrad(cap.y0, cap.y1, BRASS_LIGHT, BRASS_DARK),
    );
    c.stroke_with(
        Line::new(pt(cap.x0 + 3.0, y), pt(cap.x1 - 3.0, y)),
        1.8,
        SEPIA,
    );
}

/// A brass bezel with a bead inside it.
fn brass_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    let round = (r.height() / 2.0).min(9.0);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.4), round),
        2.4,
        vgrad(r.y0, r.y1, BRASS_LIGHT, BRASS_DARK),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.4), round + 2.0),
        0.7,
        with_alpha(BRASS, 0.6),
    );
}

/// A dark wood key in a brass rim.
fn brass_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 5.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r, 5.0),
        1.4,
        vgrad(r.y0, r.y1, BRASS_LIGHT, BRASS_DARK),
    );
}

// ---- Chalk ----

const CHALK: Color = rgb(0xf2, 0xf4, 0xec);
const YELLOW: Color = rgb(0xff, 0xe8, 0x80);
const ROSE: Color = rgb(0xff, 0xac, 0xbc);
const BLUE: Color = rgb(0xac, 0xd8, 0xff);

/// A slate board in a wooden frame, everything drawn on it in chalk.
fn chalk() -> Look {
    let top = rgb(0x2a, 0x3a, 0x32);
    let mut t = skin_base(
        top,
        rgb(0x17, 0x24, 0x1e),
        CHALK,
        rgb(0xd4, 0xdc, 0xd0),
        rgb(0x6c, 0x44, 0x22),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = CHALK.with_alpha(0.7);
    t.screw_light = rgb(0xd8, 0xb4, 0x84);
    t.screw_dark = rgb(0x4c, 0x2c, 0x14);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 20);
    t.knob_top = rgb(0x22, 0x30, 0x2a);
    t.knob_bottom = rgb(0x18, 0x24, 0x1e);
    t.knob_track = rgb(0x0e, 0x17, 0x13);
    t.lcd = rgb(0x0f, 0x1a, 0x15);
    t.button = rgb(0x1c, 0x2a, 0x23);
    t.led_off = rgb(0x56, 0x60, 0x58);
    let mut style = PanelStyle {
        ears: Ears::Wood,
        surface: Surface::Custom(slate),
        picture: Some(chalk_speaker),
        lettering: Lettering::Custom {
            caption: YELLOW,
            name: chalk_name,
            section: underline_title,
        },
        knobs: Knobs::Custom(chalk_knob),
        fader: Some(chalk_stick),
        windows: Windows::Custom(chalk_frame),
        button: Some(chalk_box),
        lcd_text: YELLOW,
        lcd_muted: rgb(0xc0, 0xcc, 0xc0),
        button_text: CHALK,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = YELLOW;
    Look::new(t, ROSE, style)
}

/// The name written twice, a hair apart, as chalk catches the grain.
fn chalk_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut ghost = run.clone();
    ghost.pos += Vec2::new(-0.9, -0.7);
    ghost.color = rgb(0x84, 0x94, 0x88);
    c.text(&ghost);
    c.text(&run);
}

/// A rough chalk stroke from `a` to `b`, bowed by `bow`.
fn stroke_of(p: &mut BezPath, a: Point, b: Point, bow: f64) {
    let d = b - a;
    let side = Vec2::new(-d.y, d.x).normalize() * bow;
    p.move_to(a);
    p.curve_to(a + d * 0.33 + side, a + d * 0.66 - side * 0.4, b);
}

/// A title underlined twice by hand.
fn underline_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, CHALK);
    let y = s.rect.y0 + 10.4;
    let mut p = BezPath::new();
    stroke_of(&mut p, pt(s.rect.x0, y), pt(s.rect.x1, y - 0.8), 1.1);
    let short = (s.rect.width() * 0.5).min(60.0);
    stroke_of(
        &mut p,
        pt(s.rect.x0 + 3.0, y + 2.4),
        pt(s.rect.x0 + short, y + 2.0),
        0.6,
    );
    c.stroke(
        &p.into(),
        &round_stroke(1.0),
        &solid(with_alpha(CHALK, 0.8)),
    );
}

/// A loudspeaker and its sound, chalked, with an arrow going up.
fn chalk_speaker(c: &mut DisplayList, _: &Theme, area: Rect) {
    let y = area.center().y + 6.0;
    let x = area.x0 + 8.0;
    let mut body = BezPath::new();
    body.move_to(pt(x, y - 8.0));
    body.line_to(pt(x + 11.0, y - 9.0));
    body.line_to(pt(x + 27.0, y - 22.0));
    body.line_to(pt(x + 28.0, y + 21.0));
    body.line_to(pt(x + 11.0, y + 8.0));
    body.line_to(pt(x + 1.0, y + 9.0));
    body.close_path();
    stroke_of(&mut body, pt(x + 11.0, y - 9.0), pt(x + 11.0, y + 8.0), 0.8);
    c.stroke(&body.into(), &round_stroke(1.7), &solid(CHALK));
    let mut waves = BezPath::new();
    for r in [8.0, 16.0, 24.0] {
        waves.extend(arc_path(pt(x + 30.0, y), r, -0.85, 1.7).path_elements(0.1));
    }
    c.stroke(&waves.into(), &round_stroke(1.5), &solid(BLUE));
    let mut arrow = BezPath::new();
    stroke_of(
        &mut arrow,
        pt(x + 2.0, area.y0 + 26.0),
        pt(x + 24.0, area.y0 + 5.0),
        2.0,
    );
    arrow.move_to(pt(x + 14.0, area.y0 + 5.0));
    arrow.line_to(pt(x + 24.5, area.y0 + 4.5));
    arrow.line_to(pt(x + 23.0, area.y0 + 15.0));
    c.stroke(&arrow.into(), &round_stroke(1.9), &solid(YELLOW));
}

/// A kettle on the boil, whistling, its middle at `at`.
fn kettle(c: &mut DisplayList, at: Point) {
    let p = |x: f64, y: f64| at + Vec2::new(x, y);
    // Belly, lid with its knob, arched handle and spout.
    let mut pot = BezPath::new();
    pot.move_to(p(-30.0, 30.0));
    pot.curve_to(p(-42.0, 8.0), p(-30.0, -18.0), p(0.0, -19.0));
    pot.curve_to(p(30.0, -18.0), p(42.0, 8.0), p(30.0, 30.0));
    pot.close_path();
    pot.move_to(p(-15.0, -17.5));
    pot.quad_to(p(0.0, -29.0), p(15.0, -17.5));
    pot.extend(Circle::new(p(0.0, -27.0), 3.6).path_elements(0.1));
    pot.move_to(p(-28.0, -6.0));
    pot.curve_to(p(-34.0, -48.0), p(34.0, -48.0), p(28.0, -6.0));
    pot.move_to(p(-33.0, 3.0));
    pot.quad_to(p(-46.0, -2.0), p(-55.0, -20.0));
    pot.line_to(p(-47.0, -24.0));
    pot.quad_to(p(-42.0, -10.0), p(-29.0, -9.0));
    c.stroke(&pot.into(), &round_stroke(1.8), &solid(CHALK));
    // Flames under it.
    let mut fire = BezPath::new();
    for x in [-20.0, 0.0, 20.0] {
        fire.move_to(p(x - 6.0, 43.0));
        fire.quad_to(p(x - 6.0, 36.0), p(x + 1.0, 33.0));
        fire.quad_to(p(x - 1.0, 39.0), p(x + 6.0, 43.0));
    }
    c.stroke(&fire.into(), &round_stroke(1.5), &solid(ROSE));
    // The steam and the two notes it whistles.
    let mut steam = BezPath::new();
    for (dx, dy) in [(0.0, 0.0), (-9.0, 9.0)] {
        steam.move_to(p(-55.0 + dx, -28.0 + dy));
        steam.curve_to(
            p(-66.0 + dx, -32.0 + dy),
            p(-54.0 + dx, -42.0 + dy),
            p(-68.0 + dx, -48.0 + dy),
        );
    }
    c.stroke(&steam.into(), &round_stroke(1.5), &solid(BLUE));
    let mut heads = BezPath::new();
    let mut stems = BezPath::new();
    for (x, y) in [(-92.0, -30.0), (-108.0, -8.0)] {
        heads.extend(Ellipse::new(p(x, y), (4.6, 3.4), -0.4).path_elements(0.1));
        stems.move_to(p(x + 4.0, y - 1.0));
        stems.line_to(p(x + 4.0, y - 17.0));
        stems.quad_to(p(x + 12.0, y - 13.0), p(x + 10.0, y - 6.0));
    }
    c.fill_with(heads, YELLOW);
    c.stroke(&stems.into(), &round_stroke(1.4), &solid(YELLOW));
}

/// Dust and wiped smears, and a kettle chalked at the right.
fn slate(c: &mut DisplayList, _: &Theme, r: Rect) {
    for (fx, fy, w, h, turn) in [
        (0.3, 0.4, 130.0, 26.0, -0.25),
        (0.62, 0.7, 100.0, 20.0, -0.3),
        (0.86, 0.25, 70.0, 22.0, -0.2),
    ] {
        let at = pt(r.x0 + r.width() * fx, r.y0 + r.height() * fy);
        c.fill_with(
            Ellipse::new(at, (w, h), turn),
            with_alpha(Color::WHITE, 0.016),
        );
    }
    let mut dust = BezPath::new();
    for p in scatter(r, (r.area() / 700.0) as u32, 31) {
        dust.move_to(p);
        dust.line_to(p + Vec2::new(1.1, 0.4));
    }
    c.stroke(
        &dust.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(CHALK, 0.18)),
    );
    if r.height() < 90.0 {
        return;
    }
    kettle(c, pt(r.x1 - 76.0, r.y1 - 44.0));
}

/// A circle drawn by hand (it does not quite close on itself), a chalk tick for a pointer.
fn chalk_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut marks = BezPath::new();
    for i in 0..=4u32 {
        let k = f64::from(i) / 4.0;
        marks.move_to(on(at, 16.4, k));
        marks.line_to(on(at, 19.6, k));
    }
    c.stroke(&marks.into(), &round_stroke(1.2), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(Circle::new(at, 12.6), t.knob_bottom);
    let mut ring = arc_path(at + Vec2::new(0.3, -0.2), 12.8, -1.2, 6.6);
    ring.extend(arc_path(at + Vec2::new(-0.5, 0.5), 11.8, 1.4, 5.2).path_elements(0.1));
    c.stroke(&ring.into(), &round_stroke(1.3), &solid(CHALK));
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 10.6, n)).into(),
        &round_stroke(3.0),
        &solid(YELLOW),
    );
}

/// A stick of yellow chalk sliding along a ruled line.
fn chalk_stick(c: &mut DisplayList, t: &Theme, r: Rect, n: f64, accent: Color) {
    let (x, top, bottom) = fader_travel(r);
    let mut ruled = BezPath::new();
    stroke_of(
        &mut ruled,
        pt(x - 2.6, top - 2.0),
        pt(x - 2.6, bottom + 2.0),
        0.7,
    );
    stroke_of(
        &mut ruled,
        pt(x + 2.6, top - 2.0),
        pt(x + 2.6, bottom + 2.0),
        -0.7,
    );
    c.stroke(&ruled.into(), &round_stroke(1.0), &solid(t.text_muted));
    let y = bottom - (bottom - top) * n;
    c.stroke(
        &Line::new(pt(x, bottom), pt(x, y)).into(),
        &round_stroke(2.6),
        &solid(accent),
    );
    let stick = Rect::new(x - 11.0, y - 4.6, x + 11.0, y + 4.6);
    c.fill_with(RoundedRect::from_rect(stick, 3.0), YELLOW);
    c.fill_with(
        Rect::new(x - 11.0, y + 1.2, x + 11.0, y + 4.6),
        with_alpha(rgb(0x8c, 0x70, 0x20), 0.45),
    );
    c.stroke_with(
        Line::new(pt(x - 9.0, y - 1.0), pt(x + 9.0, y - 1.0)),
        1.2,
        t.knob_bottom,
    );
}

/// A box drawn twice by a quick hand.
fn chalk_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    let o = r.inset(1.0);
    let mut p = BezPath::new();
    stroke_of(
        &mut p,
        pt(o.x0 - 2.0, o.y0),
        pt(o.x1 + 1.0, o.y0 - 0.6),
        0.9,
    );
    stroke_of(
        &mut p,
        pt(o.x1, o.y0 - 2.0),
        pt(o.x1 + 0.6, o.y1 + 1.0),
        0.8,
    );
    stroke_of(
        &mut p,
        pt(o.x1 + 2.0, o.y1),
        pt(o.x0 - 1.0, o.y1 + 0.6),
        0.9,
    );
    stroke_of(
        &mut p,
        pt(o.x0, o.y1 + 2.0),
        pt(o.x0 - 0.6, o.y0 - 1.0),
        0.8,
    );
    c.stroke(&p.into(), &round_stroke(1.2), &solid(CHALK));
}

/// A button chalked as a box.
fn chalk_box(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    chalk_frame(c, t, r);
}
