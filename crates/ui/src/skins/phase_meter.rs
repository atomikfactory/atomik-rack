//! The skins of the Phase Meter: Hardware, Orbit and Compass.

use super::eq::{across, on, polygon, shadowed, title, value_arc};
use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{
    Affine, BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Stroke, Vec2,
};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.phase-meter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Orbit => Some(orbit()),
        SkinId::Compass => Some(compass()),
        _ => None,
    }
}

// ---- Hardware: an olive field oscilloscope ----

const STENCIL: Color = rgb(0xf0, 0xe8, 0xc0);
const TRACE: Color = rgb(0x9c, 0xff, 0x6c);
const DRAB: Color = rgb(0x1c, 0x1e, 0x10);

/// Olive drab crinkle paint, a green tube, black ribbed knobs and a probe on its lead.
fn hardware() -> Look {
    let top = rgb(0x55, 0x5a, 0x32);
    let mut t = skin_base(
        top,
        rgb(0x3a, 0x3e, 0x20),
        rgb(0xfa, 0xf6, 0xdc),
        rgb(0xec, 0xe8, 0xc8),
        DRAB,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.warning = rgb(0xff, 0xdc, 0x8c);
    t.section_line = STENCIL.with_alpha(0.55);
    t.lcd = rgb(0x05, 0x14, 0x08);
    t.button = rgb(0x1c, 0x1e, 0x12);
    t.knob_top = rgb(0x34, 0x36, 0x2c);
    t.knob_bottom = rgb(0x0a, 0x0b, 0x06);
    t.knob_track = rgb(0x1a, 0x1c, 0x0e);
    t.screw_light = rgb(0xc8, 0xc4, 0xa0);
    t.screw_dark = rgb(0x4c, 0x4a, 0x30);
    let mut style = PanelStyle {
        ears: Ears::Custom(field_handle),
        surface: Surface::Custom(crinkle),
        picture: Some(probe_lead),
        knobs: Knobs::Custom(ribbed_knob),
        windows: Windows::Custom(tube_mask),
        button: Some(field_key),
        lcd_text: rgb(0xc4, 0xff, 0xa4),
        lcd_muted: rgb(0x68, 0xb4, 0x60),
        button_text: STENCIL,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = TRACE;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0xff, 0xc4, 0x34), style)
}

fn crinkle(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    for (i, at) in crate::skin_paint::scatter(r, 900, 13)
        .into_iter()
        .enumerate()
    {
        let p = if i.is_multiple_of(2) {
            &mut light
        } else {
            &mut dark
        };
        p.move_to(at);
        p.line_to(at + Vec2::new(1.4, 0.8));
    }
    c.stroke(
        &light.into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::WHITE, 0.09)),
    );
    c.stroke(
        &dark.into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::BLACK, 0.2)),
    );
    // A hazard band in the empty foot, and the rivets of the case.
    let band = Rect::new(600.0, r.y1 - 26.0, 736.0, r.y1 - 12.0);
    c.push_clip(&band.into());
    c.fill_with(band, rgb(0xd8, 0xa8, 0x24));
    let mut stripes = BezPath::new();
    let mut x = band.x0 - 14.0;
    while x < band.x1 {
        stripes.move_to(pt(x, band.y1));
        stripes.line_to(pt(x + band.height(), band.y0));
        x += 16.0;
    }
    c.stroke(&stripes.into(), &Stroke::new(6.0), &solid(DRAB));
    c.pop_clip();
    for (fx, fy) in [
        (592.0, 162.0),
        (736.0, 162.0),
        (592.0, 190.0),
        (736.0, 190.0),
    ] {
        let p = pt(fx, r.y0 + fy);
        c.fill_with(Circle::new(p, 3.0), rgb(0x8c, 0x88, 0x5c));
        c.fill_with(Circle::new(p - Vec2::new(0.8, 0.8), 1.2), STENCIL);
    }
}

fn field_handle(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let cx = r.center().x;
    let grip = RoundedRect::new(cx - 5.0, r.y0 + 34.0, cx + 5.0, r.y1 - 34.0, 5.0);
    c.fill_with(
        grip,
        across(
            cx - 5.0,
            cx + 5.0,
            [
                rgb(0x74, 0x78, 0x48),
                rgb(0x4c, 0x50, 0x2c),
                rgb(0x2a, 0x2c, 0x16),
            ],
        ),
    );
    let mut ribs = BezPath::new();
    let mut y = r.y0 + 48.0;
    while y < r.y1 - 46.0 {
        ribs.move_to(pt(cx - 5.0, y));
        ribs.line_to(pt(cx + 5.0, y));
        y += 6.0;
    }
    c.stroke(
        &ribs.into(),
        &Stroke::new(2.0),
        &solid(with_alpha(Color::BLACK, 0.6)),
    );
}

/// A probe with its coiled lead, hanging from a socket.
fn probe_lead(c: &mut DisplayList, _: &Theme, area: Rect) {
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let o = pt(area.center().x - 40.0 * k, area.y0);
    let p = |x: f64, y: f64| o + Vec2::new(x, y) * k;
    let mut lead = BezPath::new();
    lead.move_to(p(12.0, 4.0));
    lead.curve_to(p(2.0, 24.0), p(2.0, 46.0), p(14.0, 56.0));
    // The coil.
    let mut x = 14.0;
    for _ in 0..5 {
        lead.curve_to(p(x + 14.0, 76.0), p(x + 14.0, 38.0), p(x + 6.0, 54.0));
        lead.curve_to(p(x + 2.0, 66.0), p(x + 6.0, 70.0), p(x + 9.0, 60.0));
        x += 9.0;
    }
    lead.quad_to(p(68.0, 56.0), p(58.0, 34.0));
    c.stroke(
        &lead.clone().into(),
        &round_stroke(4.4 * k),
        &solid(Color::BLACK),
    );
    c.stroke(
        &lead.into(),
        &round_stroke(1.2 * k),
        &solid(with_alpha(STENCIL, 0.45)),
    );
    // The probe, pointing up.
    let body = polygon(&[p(53.0, 36.0), p(48.0, 16.0), p(56.0, 13.0), p(63.0, 33.0)]);
    c.fill_with(body.clone(), rgb(0xd8, 0x54, 0x24));
    c.stroke_with(body, 1.0, DRAB);
    c.stroke(
        &Line::new(p(50.0, 20.0), p(58.0, 17.0)).into(),
        &Stroke::new(2.0),
        &solid(DRAB),
    );
    c.stroke(
        &Line::new(p(52.0, 14.0), p(48.0, 2.0)).into(),
        &round_stroke(2.2 * k),
        &solid(rgb(0xd0, 0xd4, 0xd8)),
    );
    // The plug at the other end.
    c.fill_with(
        RoundedRect::from_rect(Rect::from_points(p(6.0, 0.0), p(20.0, 8.0)), 2.0),
        rgb(0xb8, 0xbc, 0xa0),
    );
    c.fill_with(Circle::new(p(13.0, 4.0), 2.0 * k), DRAB);
}

fn ribbed_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let f = f64::from(i) / 10.0;
        ticks.move_to(on(at, 17.0, f));
        ticks.line_to(on(at, if i.is_multiple_of(5) { 20.0 } else { 18.8 }, f));
    }
    c.stroke(&ticks.into(), &Stroke::new(1.0), &solid(STENCIL));
    if let Some(arc) = value_arc(at, 15.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.8), 13.6),
        with_alpha(Color::BLACK, 0.4),
    );
    let mut ribs = BezPath::new();
    for i in 0..14u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 14.0;
        let d = Vec2::new(a.cos(), a.sin());
        ribs.move_to(at + d * 9.0);
        ribs.line_to(at + d * 12.0);
    }
    c.fill_with(Circle::new(at, 11.6), t.knob_bottom);
    c.stroke(&ribs.into(), &round_stroke(3.6), &solid(t.knob_top));
    c.fill_with(
        Circle::new(at, 8.4),
        vgrad(at.y - 8.4, at.y + 8.4, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(at, 8.4), 0.8, with_alpha(STENCIL, 0.3));
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 12.6, n)).into(),
        &round_stroke(2.4),
        &solid(STENCIL),
    );
}

/// The black rubber mask round a tube, with a screw at each corner.
fn tube_mask(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inflate(0.6, 0.6), 6.0), 3.2, DRAB);
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(2.6, 2.6), 8.0),
        0.9,
        with_alpha(STENCIL, 0.45),
    );
}

fn field_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 1.2, rgb(0xa8, 0xa4, 0x78));
}

// ---- Orbit ----

const CORONA: Color = rgb(0xff, 0x9c, 0x5c);
const ICE_PLANET: Color = rgb(0x74, 0xd0, 0xf0);
const LAVENDER: Color = rgb(0xb0, 0x9c, 0xff);

/// Planets on crossed orbits in a deep blue sky.
fn orbit() -> Look {
    let top = rgb(0x10, 0x10, 0x36);
    let mut t = skin_base(
        top,
        rgb(0x22, 0x16, 0x48),
        rgb(0xf6, 0xf4, 0xff),
        rgb(0xd0, 0xcc, 0xf0),
        rgb(0x08, 0x08, 0x1c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = LAVENDER.with_alpha(0.55);
    t.screw_light = rgb(0xd0, 0xc8, 0xf0);
    t.screw_dark = rgb(0x48, 0x40, 0x78);
    t.lcd = rgb(0x06, 0x05, 0x18);
    t.button = rgb(0x18, 0x12, 0x3a);
    t.knob_top = rgb(0xff, 0xc0, 0x80);
    t.knob_bottom = rgb(0x8c, 0x30, 0x50);
    t.led_off = rgb(0x3c, 0x2c, 0x60);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(star_ear),
        surface: Surface::Custom(starfield),
        picture: Some(crossed_orbits),
        lettering: Lettering::Custom {
            caption: CORONA,
            name: planet_name,
            section: orbit_title,
        },
        knobs: Knobs::Custom(moon_knob),
        windows: Windows::Custom(ring_window),
        button: Some(capsule_key),
        lcd_text: rgb(0xff, 0xc8, 0xa0),
        lcd_muted: rgb(0x9c, 0x94, 0xd8),
        button_text: rgb(0xf6, 0xf4, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = CORONA;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, CORONA, style)
}

/// An ellipse tilted by `lean` about `center`.
fn tilted(
    c: &mut DisplayList,
    center: Point,
    radii: (f64, f64),
    lean: f64,
    width: f64,
    ink: Color,
) {
    c.stroke_with(Ellipse::new(center, radii, lean), width, ink);
}

fn starfield(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut stars = BezPath::new();
    for at in crate::skin_paint::scatter(r, 140, 29) {
        stars.move_to(at);
        stars.line_to(at + Vec2::new(0.3, 0.0));
    }
    c.stroke(
        &stars.into(),
        &round_stroke(1.3),
        &solid(with_alpha(Color::WHITE, 0.35)),
    );
    // A ringed giant rising in the empty corner.
    let at = pt(668.0, r.y0 + 196.0);
    tilted(c, at, (64.0, 14.0), -0.28, 2.0, with_alpha(LAVENDER, 0.7));
    c.fill_with(
        Circle::new(at, 30.0),
        vgrad(
            at.y - 30.0,
            at.y + 30.0,
            rgb(0xff, 0xa0, 0x6c),
            rgb(0x54, 0x20, 0x64),
        ),
    );
    let mut bands = BezPath::new();
    for dy in [-12.0, 2.0, 14.0] {
        bands.move_to(at + Vec2::new(-24.0, dy + 4.0));
        bands.quad_to(
            at + Vec2::new(0.0, dy + 1.0),
            at + Vec2::new(24.0, dy - 8.0),
        );
    }
    c.stroke(
        &bands.into(),
        &round_stroke(3.0),
        &solid(with_alpha(rgb(0xff, 0xd8, 0xb0), 0.4)),
    );
    // The front of the ring.
    c.push_transform(Affine::translate(at.to_vec2()) * Affine::rotate(-0.28));
    let mut front = BezPath::new();
    front.move_to(pt(-64.0, 0.0));
    front.curve_to(pt(-62.0, 19.0), pt(62.0, 19.0), pt(64.0, 0.0));
    c.stroke(&front.into(), &round_stroke(3.0), &solid(LAVENDER));
    c.pop_transform();
}

/// A sun with two planets on orbits that cross.
fn crossed_orbits(c: &mut DisplayList, _: &Theme, area: Rect) {
    let at = area.center();
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    for (lean, ink) in [(0.62, ICE_PLANET), (-0.62, LAVENDER)] {
        tilted(c, at, (39.0 * k, 16.0 * k), lean, 1.2, ink);
    }
    for (radius, alpha) in [(15.0, 0.16), (11.0, 0.28)] {
        c.fill_with(Circle::new(at, radius * k), with_alpha(CORONA, alpha));
    }
    c.fill_with(
        Circle::new(at, 8.0 * k),
        vgrad(
            at.y - 8.0,
            at.y + 8.0,
            rgb(0xff, 0xf0, 0xb0),
            rgb(0xff, 0x8c, 0x30),
        ),
    );
    let on_orbit = |lean: f64, a: f64| {
        let p = Vec2::new(39.0 * a.cos(), 16.0 * a.sin()) * k;
        at + Vec2::new(
            p.x * lean.cos() - p.y * lean.sin(),
            p.x * lean.sin() + p.y * lean.cos(),
        )
    };
    let big = on_orbit(0.62, 3.5);
    c.fill_with(
        Circle::new(big, 7.0 * k),
        vgrad(
            big.y - 7.0,
            big.y + 7.0,
            rgb(0xc0, 0xf4, 0xff),
            rgb(0x1c, 0x50, 0x90),
        ),
    );
    let other = on_orbit(-0.62, 0.35);
    c.fill_with(
        Circle::new(other, 5.4 * k),
        vgrad(
            other.y - 5.0,
            other.y + 5.0,
            rgb(0xf0, 0xb0, 0xe8),
            rgb(0x60, 0x28, 0x80),
        ),
    );
    c.fill_with(Circle::new(on_orbit(0.62, 0.7), 2.6 * k), Color::WHITE);
}

fn star_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let cx = r.center().x;
    let x = cx + if left { -2.0 } else { 2.0 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        0.8,
        with_alpha(LAVENDER, 0.6),
    );
    for (f, radius, ink) in [
        (0.3, 4.0, CORONA),
        (0.52, 2.4, ICE_PLANET),
        (0.72, 3.2, LAVENDER),
    ] {
        c.fill_with(Circle::new(pt(x, r.y0 + r.height() * f), radius), ink);
    }
}

fn planet_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x7c, 0x40, 0xa8), Vec2::new(1.4, 1.4));
}

/// A title over a thin orbit with a planet on it.
fn orbit_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        0.8,
        with_alpha(LAVENDER, 0.8),
    );
    c.fill_with(Circle::new(pt(s.rect.x1 - 3.0, y), 2.8), CORONA);
}

/// A planet with a moon that travels its orbit to the value.
fn moon_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.9),
        &solid(with_alpha(LAVENDER, 0.7)),
    );
    if let Some(arc) = value_arc(at, 16.0, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(at, 11.6),
        vgrad(at.y - 11.6, at.y + 11.6, t.knob_top, t.knob_bottom),
    );
    let mut craters = BezPath::new();
    for (dx, dy) in [(-4.0, -3.0), (3.5, 2.0), (-2.0, 5.0)] {
        craters.move_to(at + Vec2::new(dx, dy));
        craters.line_to(at + Vec2::new(dx + 0.2, dy));
    }
    c.stroke(
        &craters.into(),
        &round_stroke(3.4),
        &solid(with_alpha(rgb(0x50, 0x14, 0x30), 0.35)),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 10.0, n)).into(),
        &round_stroke(2.2),
        &solid(Color::WHITE),
    );
    let moon = on(at, 16.0, n);
    c.fill_with(Circle::new(moon, 3.6), rgb(0xf4, 0xf0, 0xff));
    c.fill_with(
        Circle::new(moon + Vec2::new(1.0, 0.8), 1.4),
        rgb(0xb0, 0xa8, 0xd0),
    );
}

fn ring_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 10.0), 1.0, LAVENDER);
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(2.4, 2.4), 12.0),
        0.6,
        with_alpha(CORONA, 0.6),
    );
}

fn capsule_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let capsule = RoundedRect::from_rect(r, r.height() / 2.0);
    c.fill_with(capsule, t.button);
    c.stroke_with(capsule, 1.0, LAVENDER);
}

// ---- Compass ----

const CHART_INK: Color = rgb(0x14, 0x2c, 0x40);
const VERMILION: Color = rgb(0xa8, 0x2c, 0x14);
const SHALLOWS: Color = rgb(0x8c, 0xb8, 0xbc);
const LAND: Color = rgb(0xdc, 0xc0, 0x84);
const BRASS: Color = rgb(0xc8, 0x9c, 0x48);

/// A sea chart with its rhumb lines and a compass rose.
fn compass() -> Look {
    let top = rgb(0xe8, 0xe4, 0xcc);
    let mut t = skin_base(
        top,
        rgb(0xd2, 0xd8, 0xc4),
        CHART_INK,
        rgb(0x24, 0x3a, 0x4a),
        rgb(0x6c, 0x44, 0x20),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = CHART_INK.with_alpha(0.7);
    t.lcd = rgb(0x0c, 0x24, 0x34);
    t.button = rgb(0x1c, 0x34, 0x48);
    t.knob_track = rgb(0x3c, 0x4c, 0x54);
    t.screw_light = rgb(0xf0, 0xd8, 0x90);
    t.screw_dark = rgb(0x7c, 0x58, 0x20);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(brass_scale),
        surface: Surface::Custom(chart),
        picture: Some(rose),
        lettering: Lettering::Custom {
            caption: VERMILION,
            name: chart_name,
            section: chart_title,
        },
        knobs: Knobs::Custom(compass_knob),
        windows: Windows::Custom(chart_border),
        button: Some(brass_key),
        lcd_text: rgb(0xf4, 0xe8, 0xc0),
        lcd_muted: rgb(0x8c, 0xbc, 0xc4),
        button_text: rgb(0xf8, 0xf0, 0xd4),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xff, 0xd8, 0x80);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, VERMILION, style)
}

fn chart(c: &mut DisplayList, _: &Theme, r: Rect) {
    // Rhumb lines from a point of the chart.
    let from = pt(660.0, r.y0 + 190.0);
    let mut rhumbs = BezPath::new();
    for i in 0..16u32 {
        let a = f64::from(i) * std::f64::consts::PI / 8.0;
        rhumbs.move_to(from);
        rhumbs.line_to(from + Vec2::new(a.cos(), a.sin()) * 640.0);
    }
    c.stroke(
        &rhumbs.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(CHART_INK, 0.13)),
    );
    // A coast in the corner, with its shallows.
    let at = |x: f64, y: f64| pt(x, r.y0 + y);
    let mut coast = BezPath::new();
    coast.move_to(at(592.0, r.height()));
    coast.curve_to(at(616.0, 196.0), at(636.0, 212.0), at(660.0, 188.0));
    coast.curve_to(at(676.0, 172.0), at(690.0, 190.0), at(706.0, 172.0));
    coast.curve_to(at(718.0, 160.0), at(730.0, 166.0), at(744.0, 150.0));
    coast.line_to(at(744.0, r.height()));
    coast.close_path();
    c.stroke(
        &coast.clone().into(),
        &Stroke::new(16.0),
        &solid(with_alpha(SHALLOWS, 0.4)),
    );
    c.stroke(
        &coast.clone().into(),
        &Stroke::new(7.0),
        &solid(with_alpha(SHALLOWS, 0.6)),
    );
    c.fill_with(coast.clone(), LAND);
    c.stroke_with(coast, 1.1, CHART_INK);
    // Soundings.
    let mut dots = BezPath::new();
    for p in crate::skin_paint::scatter(Rect::new(560.0, r.y0 + 130.0, 640.0, r.y0 + 218.0), 16, 3)
    {
        dots.move_to(p);
        dots.line_to(p + Vec2::new(0.2, 0.0));
    }
    c.stroke(
        &dots.into(),
        &round_stroke(1.8),
        &solid(with_alpha(CHART_INK, 0.6)),
    );
}

/// A compass rose of sixteen points in its graduated ring.
fn rose(c: &mut DisplayList, _: &Theme, area: Rect) {
    let at = area.center();
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let radius = 37.0 * k;
    c.fill_with(Circle::new(at, radius), rgb(0xf8, 0xf2, 0xdc));
    c.stroke_with(Circle::new(at, radius), 1.0, CHART_INK);
    c.stroke_with(Circle::new(at, radius - 4.0 * k), 0.6, CHART_INK);
    let mut marks = BezPath::new();
    for i in 0..48u32 {
        let a = f64::from(i) * std::f64::consts::PI / 24.0;
        let d = Vec2::new(a.cos(), a.sin());
        marks.move_to(at + d * (radius - 4.0 * k));
        marks.line_to(at + d * radius);
    }
    c.stroke(&marks.into(), &Stroke::new(0.6), &solid(CHART_INK));
    // The star: minor points first, the cardinal ones over them.
    for (points, turn, long, fat) in [
        (8u32, std::f64::consts::FRAC_PI_8, 0.56, 0.1),
        (4, std::f64::consts::FRAC_PI_4, 0.72, 0.17),
        (4, 0.0, 1.0, 0.2),
    ] {
        for i in 0..points {
            let a = turn + f64::from(i) * std::f64::consts::TAU / f64::from(points)
                - std::f64::consts::FRAC_PI_2;
            let d = Vec2::new(a.cos(), a.sin());
            let side = Vec2::new(-d.y, d.x);
            let tip = at + d * (radius * long);
            let north = i == 0 && turn == 0.0;
            let dark = if north { VERMILION } else { CHART_INK };
            let pale = if north { rgb(0xe8, 0x74, 0x50) } else { BRASS };
            c.fill_with(polygon(&[at, at + (d + side) * (radius * fat), tip]), dark);
            c.fill_with(polygon(&[at, tip, at + (d - side) * (radius * fat)]), pale);
        }
    }
    c.fill_with(Circle::new(at, 3.0 * k), rgb(0xf8, 0xf2, 0xdc));
    c.fill_with(Circle::new(at, 1.4 * k), CHART_INK);
}

/// A brass rule down each end.
fn brass_scale(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [rgb(0xe8, 0xc8, 0x78), BRASS, rgb(0x84, 0x60, 0x24)],
        ),
    );
    let inner = if left { r.x1 } else { r.x0 };
    let way = if left { -1.0 } else { 1.0 };
    let mut marks = BezPath::new();
    let mut y = r.y0 + 4.0;
    let mut i = 0u32;
    while y < r.y1 {
        let long = if i.is_multiple_of(5) { 6.0 } else { 3.5 };
        marks.move_to(pt(inner, y));
        marks.line_to(pt(inner + way * long, y));
        y += 5.0;
        i += 1;
    }
    c.stroke(
        &marks.into(),
        &Stroke::new(0.8),
        &solid(rgb(0x3c, 0x24, 0x08)),
    );
}

fn chart_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xb4, 0xb8, 0x9c), Vec2::new(1.1, 1.1));
}

/// A title over a graduated scale, in black and white steps as on a chart's edge.
fn chart_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, CHART_INK);
    let bar = Rect::new(s.rect.x0, s.rect.y0 + 8.8, s.rect.x1, s.rect.y0 + 10.6);
    let mut steps = BezPath::new();
    let mut x = bar.x0;
    while x < bar.x1 {
        let next = (x + 12.0).min(bar.x1);
        steps.move_to(pt(x, bar.center().y));
        steps.line_to(pt(next, bar.center().y));
        x += 24.0;
    }
    c.stroke(&steps.into(), &Stroke::new(1.8), &solid(CHART_INK));
    c.stroke_with(bar, 0.6, CHART_INK);
}

/// A brass compass: the needle points to the value.
fn compass_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 2.4), 17.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(at, 17.0),
        vgrad(
            at.y - 17.0,
            at.y + 17.0,
            rgb(0xf8, 0xdc, 0x90),
            rgb(0x8c, 0x64, 0x24),
        ),
    );
    c.fill_with(Circle::new(at, 13.4), rgb(0xf8, 0xf2, 0xdc));
    if let Some(arc) = value_arc(at, 15.2, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.0), &solid(accent));
    }
    let mut marks = BezPath::new();
    for i in 0..16u32 {
        let a = f64::from(i) * std::f64::consts::PI / 8.0;
        let d = Vec2::new(a.cos(), a.sin());
        marks.move_to(at + d * if i.is_multiple_of(4) { 9.4 } else { 11.4 });
        marks.line_to(at + d * 13.0);
    }
    c.stroke(&marks.into(), &Stroke::new(0.8), &solid(CHART_INK));
    let a = KNOB_START + n * KNOB_SWEEP;
    let d = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-d.y, d.x) * 3.4;
    c.fill_with(polygon(&[at + side, at + d * 12.6, at - side]), VERMILION);
    c.fill_with(
        polygon(&[at + side, at - d * 9.0, at - side]),
        mix(CHART_INK, t.knob_track, 0.5),
    );
    c.fill_with(Circle::new(at, 2.2), BRASS);
}

/// The graduated edge of a chart round a window.
fn chart_border(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r.inflate(0.8, 0.8), 1.8, CHART_INK);
    let out = r.inflate(0.8, 0.8);
    let mut steps = BezPath::new();
    let mut x = out.x0 + 8.0;
    while x < out.x1 - 8.0 {
        for y in [out.y0, out.y1] {
            steps.move_to(pt(x, y));
            steps.line_to(pt(x + 6.0, y));
        }
        x += 14.0;
    }
    c.stroke(
        &steps.into(),
        &Stroke::new(0.9),
        &solid(rgb(0xf8, 0xf2, 0xdc)),
    );
    c.stroke_with(r.inflate(2.2, 2.2), 0.6, CHART_INK);
}

fn brass_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.4, BRASS);
}
