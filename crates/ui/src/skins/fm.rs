//! The skins of the FM Synth: Hardware, Synthwave and Arcade.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{
    KNOB_START, KNOB_SWEEP, arc_path, fader_travel, round_stroke, solid, vgrad, with_alpha,
};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, rgb, skin_base,
};
use crate::skin_paint::scatter;
use crate::theme::{Theme, mix};
use vello::kurbo::{
    Affine, BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2,
};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.fm-synth";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Arcade => Some(arcade()),
        _ => None,
    }
}

/// The point at `r` from `center` at the angle of the knob position `n`.
fn on(center: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The lit span of a knob: from the bottom of its range, or from the middle when `bipolar`.
fn span(n: f64, bipolar: bool) -> (f64, f64) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    (from.min(n), from.max(n))
}

/// The value arc of a knob at radius `r`; `None` at rest.
fn value_arc(center: Point, r: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let (a, b) = span(n, bipolar);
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

/// A horizontal gradient across `r`.
fn across<const N: usize>(r: Rect, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops(stops))
}

// ---- Hardware ----

/// The teal the panel is printed in.
const TEAL: Color = rgb(0x4f, 0xd8, 0xc4);
/// Cream type.
const CREAM: Color = rgb(0xf0, 0xe8, 0xd6);

/// A brown panel with teal printing, membrane keys, a yellow-green character screen and the
/// algorithm charts printed down the side.
fn hardware() -> Look {
    let top = rgb(0x45, 0x2f, 0x23);
    let mut t = skin_base(
        top,
        rgb(0x30, 0x20, 0x18),
        CREAM,
        rgb(0xde, 0xd2, 0xbc),
        rgb(0x1d, 0x15, 0x11),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = TEAL.with_alpha(0.8);
    t.knob_top = rgb(0x30, 0x2a, 0x26);
    t.knob_bottom = rgb(0x0e, 0x0b, 0x0a);
    t.knob_track = rgb(0x14, 0x0d, 0x0a);
    t.lcd = rgb(0xae, 0xc8, 0x8c);
    t.button = rgb(0x1f, 0x5e, 0x55);
    t.led_off = rgb(0x0c, 0x2c, 0x28);
    let mut style = PanelStyle {
        ears: Ears::Metal,
        surface: Surface::Custom(pinstripes),
        picture: Some(algorithm_charts),
        lettering: Lettering::Custom {
            caption: TEAL,
            name: plain_name,
            section: teal_title,
        },
        knobs: Knobs::Custom(dotted_knob),
        button: Some(membrane),
        windows: Windows::Custom(screen_surround),
        lcd_text: rgb(0x10, 0x26, 0x0e),
        lcd_muted: rgb(0x2a, 0x42, 0x20),
        button_text: rgb(0xf4, 0xff, 0xfb),
        ..crate::skin::gear_style()
    };
    style.display.series = [
        rgb(0x72, 0x1c, 0x10),
        rgb(0x0c, 0x3e, 0x62),
        rgb(0x2c, 0x42, 0x00),
        rgb(0x54, 0x18, 0x60),
        rgb(0x72, 0x1c, 0x10),
        rgb(0x0c, 0x3e, 0x62),
    ];
    style.display.rule = rgb(0x2a, 0x42, 0x20).with_alpha(0.45);
    Look::new(t, TEAL, style)
}

/// The name printed flat.
fn plain_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// Two fine teal stripes along the top and the foot.
fn pinstripes(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut p = BezPath::new();
    for y in [r.y0 + 2.5, r.y1 - 4.5] {
        p.move_to(pt(r.x0, y));
        p.line_to(pt(r.x1, y));
    }
    c.stroke(&p.into(), &Stroke::new(1.4), &solid(with_alpha(TEAL, 0.65)));
}

/// A teal title over a printed rule with a solid tab at its start.
fn teal_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, TEAL);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        0.8,
        with_alpha(TEAL, 0.75),
    );
    c.fill_with(
        Rect::new(s.rect.x0, y - 0.4, s.rect.x0 + 14.0, y + 2.2),
        TEAL,
    );
}

/// A dark recess around the backlit screen.
fn screen_surround(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(1.4), 4.0),
        2.6,
        rgb(0x14, 0x0e, 0x0b),
    );
    c.stroke_with(
        Line::new(pt(r.x0, r.y1 + 3.0), pt(r.x1, r.y1 + 3.0)),
        1.0,
        with_alpha(CREAM, 0.3),
    );
    c.stroke_with(
        Line::new(pt(r.x0 + 2.0, r.y0 + 1.0), pt(r.x1 - 2.0, r.y0 + 1.0)),
        1.6,
        with_alpha(Color::BLACK, 0.3),
    );
}

/// A flat membrane key: a printed frame round a slightly raised pad.
fn membrane(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r.inflate(1.5, 1.5), 3.0),
        rgb(0x1a, 0x12, 0x0e),
    );
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.2), 1.4),
        0.8,
        with_alpha(TEAL, 0.8),
    );
}

/// A low black cap with a cream line, inside a scale of printed teal dots.
fn dotted_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut dots = BezPath::new();
    for i in 0..=10u32 {
        let r = if i % 5 == 0 { 1.4 } else { 0.8 };
        let p = on(at, 18.0, f64::from(i) / 10.0);
        dots.extend(Circle::new(p, r).path_elements(0.1));
    }
    c.fill_with(dots, TEAL);
    if let Some(arc) = value_arc(at, 14.8, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.6), 13.0),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 12.8),
        vgrad(at.y - 12.8, at.y + 12.8, t.knob_top, t.knob_bottom),
    );
    c.fill_with(
        Circle::new(at, 9.4),
        vgrad(
            at.y - 9.4,
            at.y + 9.4,
            rgb(0x0f, 0x0c, 0x0b),
            rgb(0x3a, 0x33, 0x2e),
        ),
    );
    c.stroke_with(Circle::new(at, 12.8), 0.8, with_alpha(CREAM, 0.28));
    c.stroke(
        &Line::new(on(at, 3.5, n), on(at, 11.6, n)).into(),
        &round_stroke(2.4),
        &solid(CREAM),
    );
}

/// An algorithm of four operators: where each box stands (column, row) and who modulates whom.
type Chart = (&'static [(f64, f64)], &'static [(usize, usize)], usize);

/// The charts printed on the panel; the last number is how many of the first boxes are heard.
const CHARTS: [Chart; 6] = [
    (
        &[(1.5, 3.0), (1.5, 2.0), (1.5, 1.0), (1.5, 0.0)],
        &[(1, 0), (2, 1), (3, 2)],
        1,
    ),
    (
        &[(1.5, 2.0), (1.5, 1.0), (0.5, 0.0), (2.5, 0.0)],
        &[(1, 0), (2, 1), (3, 1)],
        1,
    ),
    (
        &[(1.5, 2.0), (0.5, 1.0), (2.5, 1.0), (2.5, 0.0)],
        &[(1, 0), (2, 0), (3, 2)],
        1,
    ),
    (
        &[(0.5, 1.5), (2.5, 1.5), (0.5, 0.5), (2.5, 0.5)],
        &[(2, 0), (3, 1)],
        2,
    ),
    (
        &[(0.0, 1.5), (1.5, 1.5), (3.0, 1.5), (1.5, 0.5)],
        &[(3, 0), (3, 1), (3, 2)],
        3,
    ),
    (&[(0.0, 1.0), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0)], &[], 4),
];

/// A column of algorithm charts in teal print: filled boxes are heard, open ones modulate.
fn algorithm_charts(c: &mut DisplayList, _: &Theme, area: Rect) {
    let count = ((area.height() / 74.0) as usize).clamp(1, CHARTS.len());
    let cell = area.height() / count as f64;
    let (mut wires, mut open, mut heard, mut rules) = (
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
    );
    for (i, (boxes, links, carriers)) in CHARTS.iter().take(count).enumerate() {
        let top = area.y0 + cell * i as f64;
        let pitch = ((cell - 14.0) / 4.0).min(19.0);
        let rows = boxes.iter().fold(0.0_f64, |m, b| m.max(b.1));
        let y0 = top + (cell - pitch * (rows + 1.0)) / 2.0;
        let x0 = area.center().x - 30.0;
        let place = |n: usize| {
            let (col, row) = boxes[n];
            pt(x0 + 9.0 + col * 14.0, y0 + pitch * row + pitch / 2.0)
        };
        for &(from, to) in *links {
            wires.move_to(place(from));
            wires.line_to(place(to));
        }
        for n in 0..boxes.len() {
            let r = Rect::from_center_size(place(n), (11.0, (pitch * 0.62).min(11.0)));
            let into = if n < *carriers { &mut heard } else { &mut open };
            into.extend(r.path_elements(0.1));
        }
        if i > 0 {
            rules.move_to(pt(area.x0 + 14.0, top));
            rules.line_to(pt(area.x1 - 14.0, top));
        }
    }
    c.stroke(&wires.into(), &Stroke::new(1.0), &solid(TEAL));
    c.fill_with(open.clone(), rgb(0x35, 0x24, 0x1b));
    c.stroke(&open.into(), &Stroke::new(1.2), &solid(TEAL));
    c.fill_with(heard, TEAL);
    c.stroke(
        &rules.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(CREAM, 0.3)),
    );
}

// ---- Synthwave ----

/// The warm neon.
const AMBER: Color = rgb(0xff, 0xb2, 0x3d);
/// The other neon.
const ORCHID: Color = rgb(0xe8, 0x4f, 0xd8);

/// Amber and orchid on a deep violet night, chrome knobs and a chrome sphere in its orbits.
fn synthwave() -> Look {
    let top = rgb(0x17, 0x0b, 0x36);
    let mut t = skin_base(
        top,
        rgb(0x3b, 0x0c, 0x3c),
        rgb(0xfd, 0xf4, 0xff),
        rgb(0xe0, 0xc8, 0xf0),
        rgb(0x0c, 0x06, 0x1a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xd8, 0xc8, 0xe8);
    t.screw_dark = rgb(0x50, 0x3a, 0x66);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 46);
    t.knob_track = rgb(0x0c, 0x05, 0x1a);
    t.lcd = rgb(0x0b, 0x04, 0x16);
    t.button = rgb(0x1c, 0x0c, 0x34);
    t.led_off = rgb(0x52, 0x22, 0x44);
    t.name_size = 18.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(chrome_tube),
        surface: Surface::Custom(light_rays),
        picture: Some(orbit_sphere),
        lettering: Lettering::Custom {
            caption: AMBER,
            name: chrome_name,
            section: diamond_title,
        },
        knobs: Knobs::Custom(chrome_knob),
        button: Some(chrome_key),
        windows: Windows::Custom(chrome_window),
        lcd_text: rgb(0xff, 0xc2, 0x62),
        lcd_muted: rgb(0xc0, 0x8c, 0xd8),
        button_text: rgb(0xff, 0xf0, 0xdc),
        ..crate::skin::gear_style()
    };
    style.display.series = [
        AMBER,
        rgb(0xff, 0x72, 0xc8),
        rgb(0xb8, 0x9c, 0xff),
        rgb(0x72, 0xd8, 0xff),
        rgb(0xff, 0x86, 0x6a),
        rgb(0xf4, 0xe6, 0x80),
    ];
    style.display.rule = ORCHID.with_alpha(0.45);
    Look::new(t, AMBER, style)
}

/// A rail of polished chrome.
fn chrome_tube(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, rgb(0x0e, 0x07, 0x20));
    let tube = r.inset((-3.0, 0.0));
    c.fill_with(
        tube,
        across(
            tube,
            [
                rgb(0x2a, 0x14, 0x48),
                rgb(0xf4, 0xe8, 0xff),
                rgb(0x8a, 0x58, 0xb0),
                rgb(0x1c, 0x0c, 0x30),
                rgb(0xd8, 0x8a, 0x40),
                rgb(0x40, 0x1c, 0x38),
            ],
        ),
    );
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.0, AMBER);
}

/// A few very faint rays rising from below the panel.
fn light_rays(c: &mut DisplayList, _: &Theme, r: Rect) {
    let from = pt(r.center().x, r.y1 + 60.0);
    let mut rays = BezPath::new();
    let reach = r.width().hypot(r.height());
    for i in 0..9u32 {
        let a = std::f64::consts::PI * (1.08 + 0.1 * f64::from(i));
        rays.move_to(from);
        rays.line_to(from + Vec2::new(a.cos(), a.sin()) * reach);
        rays.line_to(from + Vec2::new((a + 0.035).cos(), (a + 0.035).sin()) * reach);
        rays.close_path();
    }
    c.push_clip(&r.into());
    c.fill_with(rays, with_alpha(ORCHID, 0.045));
    c.pop_clip();
}

/// The name in white over an amber and an orchid echo.
fn chrome_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    for (offset, ink) in [(2.4, ORCHID), (1.2, AMBER)] {
        let mut under = run.clone();
        under.pos += Vec2::new(offset * 0.5, offset);
        under.color = ink;
        c.text(&under);
    }
    c.text(&run);
}

/// An amber title over a rule that fades from amber to orchid, with a diamond at its end.
fn diamond_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, AMBER);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1 - 6.0, y)),
        1.2,
        across(s.rect, [AMBER, with_alpha(ORCHID, 0.7)]),
    );
    let mut d = BezPath::new();
    d.move_to(pt(s.rect.x1 - 6.0, y));
    d.line_to(pt(s.rect.x1 - 3.0, y - 3.0));
    d.line_to(pt(s.rect.x1, y));
    d.line_to(pt(s.rect.x1 - 3.0, y + 3.0));
    d.close_path();
    c.fill_with(d, ORCHID);
}

/// A chrome dome that mirrors the sky above and the ground below, inside an amber arc.
fn chrome_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(1.6),
        &solid(with_alpha(ORCHID, 0.3)),
    );
    if let Some(arc) = value_arc(at, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.8), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.0, 2.6), 12.8),
        with_alpha(Color::BLACK, 0.45),
    );
    let r = 12.6;
    c.fill_with(
        Circle::new(at, r),
        Gradient::new_linear(pt(0.0, at.y - r), pt(0.0, at.y + r)).with_stops([
            (0.0, rgb(0xff, 0xfc, 0xff)),
            (0.48, rgb(0xa8, 0x90, 0xd0)),
            (0.52, rgb(0x32, 0x12, 0x44)),
            (0.8, rgb(0xc8, 0x60, 0x70)),
            (1.0, rgb(0xff, 0xd0, 0x80)),
        ]),
    );
    c.stroke_with(Circle::new(at, r), 0.9, rgb(0x1a, 0x08, 0x2a));
    // A dark line edged in white reads over both halves of the mirror.
    let mark = Line::new(on(at, 3.0, n), on(at, 11.0, n));
    c.stroke(&mark.into(), &round_stroke(3.6), &solid(Color::WHITE));
    c.stroke(
        &mark.into(),
        &round_stroke(1.8),
        &solid(rgb(0x1a, 0x08, 0x2a)),
    );
}

/// A dark key in a thin chrome frame.
fn chrome_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.2, rgb(0xb0, 0x8c, 0xd8));
}

/// A screen in a chrome frame with an amber inner line.
fn chrome_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.4), 3.5),
        1.6,
        Brush::Gradient(
            Gradient::new_linear(pt(0.0, r.y0), pt(0.0, r.y1)).with_stops([
                rgb(0xf4, 0xe8, 0xff),
                rgb(0x6a, 0x40, 0x90),
                rgb(0xff, 0xc0, 0x70),
            ]),
        ),
    );
}

/// The half of the ring at `mid` behind the sphere (`front` false) or before it.
fn orbit(mid: Point, radii: Vec2, tilt: f64, front: bool) -> BezPath {
    let mut p = BezPath::new();
    let turn = Affine::rotate_about(tilt, mid);
    let from = if front { 0.0 } else { std::f64::consts::PI };
    for i in 0..=32u32 {
        let a = from + std::f64::consts::PI * f64::from(i) / 32.0;
        let at = turn * (mid + Vec2::new(radii.x * a.cos(), radii.y * a.sin()));
        if i == 0 {
            p.move_to(at);
        } else {
            p.line_to(at);
        }
    }
    p
}

/// A chrome sphere with two orbit rings crossed around it, floating over its reflection.
fn orbit_sphere(c: &mut DisplayList, _: &Theme, area: Rect) {
    let mut stars = BezPath::new();
    for (i, at) in scatter(area, (area.height() / 14.0) as u32, 17)
        .into_iter()
        .enumerate()
    {
        let arm = if i % 9 == 0 { 2.6 } else { 0.5 };
        stars.move_to(at - Vec2::new(arm, 0.0));
        stars.line_to(at + Vec2::new(arm, 0.0));
        if arm > 1.0 {
            stars.move_to(at - Vec2::new(0.0, arm));
            stars.line_to(at + Vec2::new(0.0, arm));
        }
    }
    c.stroke(
        &stars.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(Color::WHITE, 0.6)),
    );

    let r = (area.width() * 0.4).min(area.height() * 0.3);
    let mid = pt(area.center().x, area.y0 + area.height() * 0.42);
    // The beam the sphere hangs in.
    c.fill_with(
        Rect::new(mid.x - 1.0, area.y0, mid.x + 1.0, mid.y - r),
        vgrad(
            area.y0,
            mid.y - r,
            with_alpha(AMBER, 0.0),
            with_alpha(AMBER, 0.8),
        ),
    );
    for (k, a) in [(1.55, 0.08), (1.25, 0.12)] {
        c.fill_with(Circle::new(mid, r * k), with_alpha(ORCHID, a));
    }
    let rings = [
        (Vec2::new(r * 1.45, r * 0.42), -0.5, AMBER),
        (Vec2::new(r * 1.45, r * 0.36), 0.62, ORCHID),
    ];
    for (radii, tilt, ink) in rings {
        c.stroke(
            &orbit(mid, radii, tilt, false).into(),
            &Stroke::new(1.6),
            &solid(with_alpha(ink, 0.6)),
        );
    }
    c.fill_with(
        Circle::new(mid, r),
        Gradient::new_linear(pt(0.0, mid.y - r), pt(0.0, mid.y + r)).with_stops([
            (0.0, rgb(0x2a, 0x0e, 0x58)),
            (0.22, rgb(0x8a, 0x4c, 0xc8)),
            (0.47, rgb(0xff, 0xd8, 0xf4)),
            (0.5, rgb(0xff, 0xff, 0xff)),
            (0.53, rgb(0x1c, 0x06, 0x24)),
            (0.72, rgb(0x8e, 0x22, 0x50)),
            (0.92, rgb(0xff, 0xa8, 0x3c)),
            (1.0, rgb(0xff, 0xe4, 0xa0)),
        ]),
    );
    // The floor mirrored in the lower half.
    let mut mirror = BezPath::new();
    for i in -3..=3 {
        let x = f64::from(i);
        mirror.move_to(mid + Vec2::new(x * r * 0.08, r * 0.06));
        mirror.line_to(mid + Vec2::new(x * r * 0.34, r * 0.98));
    }
    c.push_clip(&Circle::new(mid, r).into());
    c.stroke(
        &mirror.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(ORCHID, 0.55)),
    );
    c.pop_clip();
    c.stroke_with(Circle::new(mid, r), 1.0, with_alpha(Color::WHITE, 0.45));
    c.fill_with(
        Ellipse::new(
            mid + Vec2::new(-r * 0.36, -r * 0.5),
            (r * 0.24, r * 0.13),
            -0.6,
        ),
        with_alpha(Color::WHITE, 0.9),
    );
    for (radii, tilt, ink) in rings {
        let front = orbit(mid, radii, tilt, true);
        c.stroke(
            &front.clone().into(),
            &Stroke::new(4.0),
            &solid(with_alpha(ink, 0.25)),
        );
        c.stroke(&front.into(), &Stroke::new(1.6), &solid(ink));
    }
    let moon =
        Affine::rotate_about(-0.5, mid) * (mid + Vec2::new(r * 1.45 * 0.64, r * 0.42 * 0.77));
    c.fill_with(Circle::new(moon, 3.4), Color::WHITE);

    // Its reflection, broken into stripes that thin out.
    let floor = mid.y + r * 1.8;
    if area.y1 - floor > 160.0 {
        // The ground: lines that part as they come near, and meet far behind the sphere.
        let near = floor + (area.y1 - floor) * 0.42;
        let mut grid = BezPath::new();
        let (mut y, mut step) = (near, 7.0);
        while y < area.y1 {
            grid.move_to(pt(area.x0, y));
            grid.line_to(pt(area.x1, y));
            y += step;
            step *= 1.3;
        }
        for i in -4..=4 {
            let x = f64::from(i);
            grid.move_to(pt(mid.x + x * 9.0, near));
            grid.line_to(pt(mid.x + x * 34.0, area.y1));
        }
        c.stroke(
            &grid.into(),
            &Stroke::new(0.8),
            &vgrad(
                near,
                area.y1,
                with_alpha(ORCHID, 0.2),
                with_alpha(ORCHID, 0.75),
            ),
        );
        c.stroke_with(Line::new(pt(area.x0, near), pt(area.x1, near)), 1.0, AMBER);
    }
    if area.y1 - floor > 30.0 {
        c.stroke_with(
            Line::new(pt(area.x0, floor), pt(area.x1, floor)),
            1.0,
            across(
                area,
                [with_alpha(AMBER, 0.0), AMBER, with_alpha(AMBER, 0.0)],
            ),
        );
        let depth = (area.y1 - floor).min(r * 2.6) * 0.42;
        let mut y = floor + 5.0;
        let mut i = 0u32;
        while y < floor + depth {
            let f = (y - floor) / depth;
            let half = r * (1.0 - 0.55 * f) * (0.8 + 0.2 * f64::from(i % 3) / 2.0);
            c.stroke(
                &Line::new(pt(mid.x - half, y), pt(mid.x + half, y)).into(),
                &round_stroke(2.6 * (1.0 - f) + 0.6),
                &solid(with_alpha(
                    mix(AMBER, ORCHID, f as f32),
                    0.75 - 0.6 * f as f32,
                )),
            );
            y += 6.5;
            i += 1;
        }
    }
}

// ---- Arcade ----

const YELLOW: Color = rgb(0xff, 0xe0, 0x3a);
const CHERRY: Color = rgb(0xff, 0x54, 0x70);
const SKY: Color = rgb(0x3a, 0xc8, 0xff);
const LIME: Color = rgb(0x62, 0xe8, 0x5c);

/// A black cabinet, four bright colours and everything built of square pixels.
fn arcade() -> Look {
    let top = rgb(0x17, 0x17, 0x1d);
    let mut t = skin_base(
        top,
        rgb(0x0a, 0x0a, 0x0e),
        rgb(0xff, 0xff, 0xff),
        rgb(0xd4, 0xd6, 0xe4),
        rgb(0x08, 0x08, 0x0c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = SKY.with_alpha(0.7);
    t.screw_light = rgb(0x9a, 0x9a, 0xa8);
    t.screw_dark = rgb(0x30, 0x30, 0x3a);
    t.knob_top = rgb(0x60, 0x64, 0x84);
    t.knob_bottom = rgb(0x36, 0x38, 0x52);
    t.knob_track = rgb(0x26, 0x28, 0x38);
    t.lcd = rgb(0x00, 0x00, 0x06);
    t.button = rgb(0x9c, 0x10, 0x34);
    t.led_off = rgb(0x50, 0x08, 0x1a);
    let mut style = PanelStyle {
        ears: Ears::Custom(side_art),
        surface: Surface::Custom(scanlines),
        picture: Some(pixel_stage),
        lettering: Lettering::Custom {
            caption: SKY,
            name: pixel_name,
            section: block_title,
        },
        knobs: Knobs::Custom(pixel_knob),
        fader: Some(pixel_fader),
        button: Some(arcade_key),
        windows: Windows::Custom(stepped_window),
        lcd_text: YELLOW,
        lcd_muted: rgb(0x9c, 0xc8, 0xe8),
        button_text: rgb(0xff, 0xff, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series = [CHERRY, SKY, LIME, YELLOW, CHERRY, SKY];
    style.display.rule = SKY.with_alpha(0.4);
    Look::new(t, YELLOW, style)
}

/// Cabinet side art: slanted bars in the four colours.
fn side_art(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut bars = [
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
    ];
    let mut y = r.y0 + r.height() * 0.55;
    for (i, bar) in (0..12).map(|i| (i, i % 4)) {
        let top = y + f64::from(i / 4) * 6.0;
        let path = &mut bars[bar as usize];
        path.move_to(pt(r.x0, top + 14.0));
        path.line_to(pt(r.x1, top));
        path.line_to(pt(r.x1, top + 7.0));
        path.line_to(pt(r.x0, top + 21.0));
        path.close_path();
        y += 9.0;
    }
    c.push_clip(&r.into());
    for (path, ink) in bars.into_iter().zip([CHERRY, YELLOW, LIME, SKY]) {
        c.fill_with(path, ink);
    }
    c.pop_clip();
}

/// The faint lines of a tube screen.
fn scanlines(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut p = BezPath::new();
    let mut y = r.y0 + 2.0;
    while y < r.y1 {
        p.move_to(pt(r.x0, y));
        p.line_to(pt(r.x1, y));
        y += 4.0;
    }
    c.stroke(
        &p.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::WHITE, 0.022)),
    );
}

/// The name in white over a hard cherry and sky shadow.
fn pixel_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    for (offset, ink) in [(2.0, SKY), (1.0, CHERRY)] {
        let mut under = run.clone();
        under.pos += Vec2::new(offset, offset);
        under.color = ink;
        c.text(&under);
    }
    c.text(&run);
}

/// A yellow title over a row of square dots, the first three in the other colours.
fn block_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, YELLOW);
    let y = s.rect.y0 + 9.0;
    let mut dots = BezPath::new();
    let mut x = s.rect.x0 + 24.0;
    while x + 3.0 <= s.rect.x1 {
        dots.extend(Rect::new(x, y, x + 3.0, y + 3.0).path_elements(0.1));
        x += 6.0;
    }
    c.fill_with(dots, with_alpha(SKY, 0.6));
    for (i, ink) in [CHERRY, LIME, SKY].into_iter().enumerate() {
        let x = s.rect.x0 + 8.0 * i as f64;
        c.fill_with(Rect::new(x, y, x + 6.0, y + 3.0), ink);
    }
}

/// The side of a pixel of the knobs and the window corners.
const PX: f64 = 3.0;

/// A square of side `size` centred on `at`.
fn square(path: &mut BezPath, at: Point, size: f64) {
    path.extend(Rect::from_center_size(at, (size, size)).path_elements(0.1));
}

/// A disc of pixels with a ring of blocks that fill up as it turns.
fn pixel_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let (a, b) = span(n, bipolar);
    let (mut lit, mut off) = (BezPath::new(), BezPath::new());
    for i in 0..11u32 {
        let f = f64::from(i) / 10.0;
        let on_value = b - a > 1e-4 && f >= a - 0.04 && f <= b + 0.04;
        square(
            if on_value { &mut lit } else { &mut off },
            on(at, 17.2, f),
            3.4,
        );
    }
    c.fill_with(off, t.knob_top);
    c.fill_with(lit, accent);
    // Rows of a stepped circle: half widths in pixels from the top row down.
    let (mut disc, mut light) = (BezPath::new(), BezPath::new());
    for (row, half) in [2.0, 3.0, 4.0, 4.0, 4.0, 4.0, 3.0, 2.0]
        .into_iter()
        .enumerate()
    {
        let y = at.y + (row as f64 - 4.0) * PX;
        let r = Rect::new(at.x - half * PX, y, at.x + half * PX, y + PX);
        disc.extend(r.path_elements(0.1));
        if row < 2 {
            light.extend(r.path_elements(0.1));
        }
    }
    c.fill_with(disc, t.knob_bottom);
    c.fill_with(light, t.knob_top);
    let mut pointer = BezPath::new();
    for r in [3.4, 6.4, 9.4] {
        square(&mut pointer, on(at, r, n), 3.2);
    }
    c.fill_with(pointer, Color::WHITE);
}

/// A slot and a block cap.
fn pixel_fader(c: &mut DisplayList, t: &Theme, r: Rect, n: f64, accent: Color) {
    let (x, top, bottom) = fader_travel(r);
    c.fill_with(
        Rect::new(x - 3.0, top - 3.0, x + 3.0, bottom + 3.0),
        t.knob_track,
    );
    let y = bottom - (bottom - top) * n;
    let mut blocks = BezPath::new();
    let mut at = bottom;
    while at > y {
        square(&mut blocks, pt(x, at), 4.0);
        at -= 6.0;
    }
    c.fill_with(blocks, accent);
    c.fill_with(Rect::new(x - 10.0, y - 6.0, x + 10.0, y + 6.0), CHERRY);
    c.fill_with(Rect::new(x - 7.0, y - 1.5, x + 7.0, y + 1.5), Color::WHITE);
}

/// A chunky red key with a lit top edge and a dark foot.
fn arcade_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r.inflate(1.5, 0.0), Color::BLACK);
    c.fill_with(r.inflate(0.0, 1.5), Color::BLACK);
    c.fill_with(r, t.button);
    c.fill_with(Rect::new(r.x0, r.y0, r.x1, r.y0 + 2.0), CHERRY);
    c.fill_with(
        Rect::new(r.x0, r.y1 - 2.0, r.x1, r.y1),
        rgb(0x4a, 0x06, 0x18),
    );
}

/// A frame of pixels with its corners stepped in.
fn stepped_window(c: &mut DisplayList, t: &Theme, r: Rect) {
    let o = r.inset(1.0);
    let s = 2.5;
    let mut p = BezPath::new();
    p.move_to(pt(o.x0 + 2.0 * s, o.y0));
    for (x, y) in [
        (o.x1 - 2.0 * s, o.y0),
        (o.x1 - 2.0 * s, o.y0 + s),
        (o.x1, o.y0 + s),
        (o.x1, o.y1 - s),
        (o.x1 - 2.0 * s, o.y1 - s),
        (o.x1 - 2.0 * s, o.y1),
        (o.x0 + 2.0 * s, o.y1),
        (o.x0 + 2.0 * s, o.y1 - s),
        (o.x0, o.y1 - s),
        (o.x0, o.y0 + s),
        (o.x0 + 2.0 * s, o.y0 + s),
    ] {
        p.line_to(pt(x, y));
    }
    p.close_path();
    // The corners outside the frame take the body's colour back.
    let mut corners = BezPath::new();
    for (x, y) in [
        (r.x0, r.y0),
        (r.x1 - s, r.y0),
        (r.x0, r.y1 - s),
        (r.x1 - s, r.y1 - s),
    ] {
        corners.extend(Rect::new(x, y, x + s, y + s).path_elements(0.1));
    }
    c.fill_with(corners, mix(t.panel_top, t.panel_bottom, 0.5));
    c.stroke(&p.into(), &Stroke::new(1.6), &solid(SKY));
}

/// Draws the rows of `art` in pixels of side `px` from `origin`: each letter is a colour of
/// `inks`, a dot is nothing.
fn sprite(c: &mut DisplayList, origin: Point, px: f64, art: &[&str], inks: &[(u8, Color)]) {
    for &(letter, ink) in inks {
        let mut p = BezPath::new();
        for (y, row) in art.iter().enumerate() {
            // Runs of one colour are one rectangle.
            let bytes = row.as_bytes();
            let mut x = 0;
            while x < bytes.len() {
                let start = x;
                while x < bytes.len() && bytes[x] == letter {
                    x += 1;
                }
                if x > start {
                    let at = origin + Vec2::new(start as f64 * px, y as f64 * px);
                    let size = ((x - start) as f64 * px, px);
                    p.extend(Rect::from_origin_size(at, size).path_elements(0.1));
                } else {
                    x += 1;
                }
            }
        }
        c.fill_with(p, ink);
    }
}

const HEART: [&str; 5] = [".##.##.", "#######", "#######", ".#####.", "...#..."];
const PLANET: [&str; 9] = [
    "....bbbb....",
    "...bbbbbb...",
    "..bwbbbbbb..",
    "yybbbbbbbbyy",
    "y.yyyyyyyy.y",
    ".yybbbbbbyy.",
    "..bbbbbbbb..",
    "...bbbbbb...",
    "....bbbb....",
];
const ROCKET: [&str; 14] = [
    "....rr....",
    "...rrrr...",
    "...wwww...",
    "..wwwwww..",
    "..wwbbww..",
    "..wbbbbw..",
    "..wwbbww..",
    "..wwwwww..",
    ".rwwwwwwr.",
    "rrwwwwwwrr",
    "rr.yyyy.rr",
    "....yy....",
    "...y..y...",
    "....yy....",
];
/// A round robot whose face is a screen showing a sound wave.
const ROBOT: [&str; 11] = [
    "...wwwww...",
    ".wwwwwwwww.",
    ".wkkkkkkkw.",
    "rwkkkbkkkwr",
    "rwkbkbkbkwr",
    "rwbbbbbbbwr",
    "rwkbkbkbkwr",
    ".wkkkbkkkw.",
    ".wwwwwwwww.",
    "..wwwwwww..",
    "..rr...rr..",
];
/// A cluster of crystals.
const CRYSTAL: [&str; 7] = [
    "...w...", "..wbb..", "..wbb.r", "r.wbbrr", "rrwbbrr", "rrwbbrr", "rrwbbrr",
];
/// A note in the air.
const NOTE: [&str; 7] = [
    "...yy.", "...yyy", "...y.y", "...y..", ".yyy..", "yyyy..", ".yy...",
];
/// Small sparks: a cross of five pixels at each place.
fn sparks(c: &mut DisplayList, at: &[Point], ink: Color) {
    let mut p = BezPath::new();
    for &o in at {
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            square(&mut p, o + Vec2::new(dx, dy) * 2.5, 2.5);
        }
    }
    c.fill_with(p, ink);
}

/// A ledge of the island from column `x0` to `x1`, its grass at `top`, rock down to `foot`:
/// speckled stone under an uneven lip of grass.
fn ledge(c: &mut DisplayList, x0: f64, x1: f64, top: f64, foot: f64, seed: u64) {
    let body = Rect::new(x0, top + 4.0, x1, foot);
    c.fill_with(body, rgb(0x46, 0x34, 0x66));
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    let count = (body.area() / 150.0) as u32;
    for (i, at) in scatter(body.inset(-3.0), count, seed)
        .into_iter()
        .enumerate()
    {
        let into = if i % 3 == 0 { &mut light } else { &mut dark };
        into.extend(Rect::new(at.x - 3.0, at.y, at.x + 3.0, at.y + 3.0).path_elements(0.1));
    }
    c.fill_with(dark, rgb(0x32, 0x22, 0x4e));
    c.fill_with(light, rgb(0x66, 0x50, 0x8c));
    let (mut grass, mut hang) = (BezPath::new(), BezPath::new());
    grass.extend(Rect::new(x0, top, x1, top + 4.0).path_elements(0.1));
    let mut x = x0;
    let mut i = seed;
    while x + 4.0 <= x1 {
        let drop = [4.0, 8.0, 4.0, 0.0, 8.0][(i % 5) as usize];
        hang.extend(Rect::new(x, top + 4.0, x + 4.0, top + 4.0 + drop).path_elements(0.1));
        x += 4.0;
        i += 1;
    }
    c.fill_with(hang, rgb(0x24, 0x8c, 0x4c));
    c.fill_with(grass, LIME);
}

/// Water running over a lip at `top` and falling to `foot`, with foam where it lands.
fn waterfall(c: &mut DisplayList, x: f64, top: f64, foot: f64) {
    c.fill_with(Rect::new(x, top, x + 9.0, foot), rgb(0x1c, 0x78, 0xc0));
    let (mut streaks, mut foam) = (BezPath::new(), BezPath::new());
    let mut y = top + 3.0;
    let mut i = 0u32;
    while y + 9.0 < foot {
        let dx = if i.is_multiple_of(2) { 1.5 } else { 4.5 };
        streaks.extend(Rect::new(x + dx, y, x + dx + 3.0, y + 9.0).path_elements(0.1));
        y += 14.0;
        i += 1;
    }
    for (dx, dy) in [
        (-4.0, -3.0),
        (0.0, -6.0),
        (4.5, -3.0),
        (9.0, -5.0),
        (12.0, -2.0),
    ] {
        foam.extend(Rect::new(x + dx, foot + dy, x + dx + 3.0, foot + dy + 3.0).path_elements(0.1));
    }
    c.fill_with(streaks, SKY);
    c.fill_with(foam, Color::WHITE);
}

/// A night on an island: lives and notes at the top, a planet and a rocket in the sky, and
/// ledges of grass and rock stepping down to the sea, their water falling from one to the next,
/// with crystals and a small round robot listening.
fn pixel_stage(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let x = |px: f64| area.x0 + px * (w / 80.0);
    let y = |f: f64| area.y0 + (f * h).round();
    let inks = [
        (b'r', CHERRY),
        (b'y', YELLOW),
        (b'b', SKY),
        (b'g', LIME),
        (b'w', Color::WHITE),
        (b'k', Color::BLACK),
    ];
    let mut stars = BezPath::new();
    for at in scatter(Rect::new(area.x0, y(0.04), area.x1, y(0.6)), 18, 31) {
        square(&mut stars, at, 2.0);
    }
    c.fill_with(stars, with_alpha(Color::WHITE, 0.55));
    for i in 0..3 {
        let at = pt(x(9.0) + f64::from(i) * 22.0, y(0.01));
        sprite(c, at, 2.6, &HEART, &[(b'#', CHERRY)]);
    }
    if h > 420.0 {
        sprite(c, pt(x(34.0), y(0.08)), 3.2, &PLANET, &inks);
        sprite(c, pt(x(10.0), y(0.21)), 3.4, &ROCKET, &inks);
        sprite(c, pt(x(52.0), y(0.32)), 3.0, &NOTE, &inks);
        sprite(c, pt(x(24.0), y(0.4)), 2.2, &NOTE, &inks);
    }
    sparks(c, &[pt(x(62.0), y(0.45)), pt(x(13.0), y(0.36))], YELLOW);
    // The island, the highest ledge first.
    let sea = y(0.91);
    ledge(c, x(0.0), x(26.0), y(0.53), sea + 6.0, 3);
    ledge(c, x(26.0), x(62.0), y(0.68), sea + 6.0, 11);
    ledge(c, x(62.0), x(80.0), y(0.8), sea + 6.0, 7);
    sprite(c, pt(x(3.0), y(0.53) - 20.0), 3.0, &CRYSTAL, &inks);
    sprite(c, pt(x(7.0), y(0.74)), 2.4, &CRYSTAL, &inks);
    sprite(c, pt(x(36.0), y(0.68) - 33.0), 3.0, &ROBOT, &inks);
    waterfall(c, x(26.0), y(0.53), y(0.68));
    waterfall(c, x(62.0), y(0.68), y(0.8));
    waterfall(c, x(69.0), y(0.8), sea);
    // The sea, its waves in square steps.
    let (mut crest, mut deep) = (BezPath::new(), BezPath::new());
    for i in 0..10 {
        let at = x(f64::from(i) * 8.0);
        let lift = if i % 3 == 0 { -3.0 } else { 0.0 };
        crest.extend(Rect::new(at, sea + lift, at + 8.0, sea + lift + 3.0).path_elements(0.1));
        deep.extend(Rect::new(at, sea + lift + 3.0, at + 8.0, area.y1).path_elements(0.1));
    }
    c.fill_with(deep, rgb(0x0e, 0x4c, 0x88));
    c.fill_with(crest, SKY);
    let mut bubbles = BezPath::new();
    let water = Rect::new(area.x0, sea + 7.0, area.x1, area.y1 - 3.0);
    for at in scatter(water, 9, 4) {
        square(&mut bubbles, at, 3.0);
    }
    c.fill_with(bubbles, with_alpha(SKY, 0.75));
}
