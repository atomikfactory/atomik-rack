//! The skins of the Stereo Tool: Hardware, Butterfly and Mirror Ball.

use super::eq::{across, on, polygon, shadowed, title, value_arc};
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
pub(crate) const TYPE: &str = "atomik.stereo-tool";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Butterfly => Some(butterfly()),
        SkinId::MirrorBall => Some(mirror_ball()),
        _ => None,
    }
}

/// The line the panel is mirrored about: the middle of the crossover knob.
const MIRROR: f64 = 369.0;

// ---- Hardware: two mirrored halves, silver and graphite ----

const GRAPHITE: Color = rgb(0x30, 0x34, 0x3a);

/// Two halves of one machine about the crossover: the low band on darker satin, the high on
/// bright silver, graphite ends and knobs split down the middle.
fn hardware() -> Look {
    let top = rgb(0xd6, 0xd9, 0xdd);
    let mut t = skin_base(
        top,
        rgb(0xbc, 0xc0, 0xc6),
        rgb(0x10, 0x12, 0x16),
        rgb(0x22, 0x26, 0x2c),
        GRAPHITE,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = GRAPHITE.with_alpha(0.8);
    t.lcd = rgb(0x1a, 0x1d, 0x22);
    t.button = rgb(0x34, 0x38, 0x3e);
    t.knob_track = rgb(0x4a, 0x4f, 0x56);
    let mut style = PanelStyle {
        ears: Ears::Custom(split_ear),
        surface: Surface::Custom(mirrored_halves),
        picture: Some(twin_horns),
        knobs: Knobs::Custom(split_knob),
        windows: Windows::Custom(twin_frame),
        lcd_text: rgb(0xf0, 0xf4, 0xf8),
        lcd_muted: rgb(0xa8, 0xb0, 0xba),
        button_text: rgb(0xf4, 0xf6, 0xf8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xf0, 0xf4, 0xf8);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x1c, 0x54, 0x8c), style)
}

fn mirrored_halves(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mid = MIRROR;
    // The graphite tint of the left half.
    c.fill_with(Rect::new(r.x0, r.y0, mid, r.y1), with_alpha(GRAPHITE, 0.13));
    // Turned-metal arcs that mirror each other about the seam.
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    let mut reach = 24.0;
    while reach < 380.0 {
        for side in [-1.0, 1.0] {
            let x = mid + side * reach;
            let p = if (reach as u32) % 14 < 7 {
                &mut light
            } else {
                &mut dark
            };
            p.move_to(pt(x, r.y0));
            p.quad_to(pt(x + side * 22.0, r.y0 + r.height() / 2.0), pt(x, r.y1));
        }
        reach += 7.0;
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.3)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(GRAPHITE, 0.09)),
    );
    // The seam: broken where the crossover knob and its readout sit.
    for (a, b) in [(r.y0, r.y0 + 6.0), (r.y0 + 196.0, r.y1)] {
        c.stroke_with(
            Line::new(pt(mid, a), pt(mid, b)),
            1.4,
            with_alpha(GRAPHITE, 0.7),
        );
        c.stroke_with(
            Line::new(pt(mid + 1.4, a), pt(mid + 1.4, b)),
            1.0,
            with_alpha(Color::WHITE, 0.8),
        );
    }
}

/// A graphite end with a silver inlay: the two ends are mirror images.
fn split_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let (inner, way) = if left { (r.x1, -1.0) } else { (r.x0, 1.0) };
    let inlay = polygon(&[
        pt(inner, r.y0 + r.height() * 0.2),
        pt(inner + way * 7.0, r.y0 + r.height() * 0.32),
        pt(inner + way * 7.0, r.y0 + r.height() * 0.68),
        pt(inner, r.y0 + r.height() * 0.8),
    ]);
    c.fill_with(
        inlay,
        across(r.x0, r.x1, [rgb(0xf0, 0xf2, 0xf4), rgb(0x8c, 0x92, 0x9a)]),
    );
    c.stroke_with(
        Line::new(pt(inner + way * 0.6, r.y0), pt(inner + way * 0.6, r.y1)),
        1.2,
        rgb(0xe8, 0xea, 0xee),
    );
}

/// A silver and a graphite horn back to back, sending their waves left and right.
fn twin_horns(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let cy = area.center().y;
    let h = area.height() * 0.42;
    for (side, fill, rim) in [
        (-1.0, GRAPHITE, rgb(0x0c, 0x0e, 0x12)),
        (1.0, rgb(0xf4, 0xf6, 0xf8), rgb(0x6c, 0x72, 0x7a)),
    ] {
        let p = |x: f64, y: f64| pt(cx + side * x, cy + y);
        let horn = polygon(&[
            p(0.0, -7.0),
            p(17.0, -h * 0.82),
            p(17.0, h * 0.82),
            p(0.0, 7.0),
        ]);
        c.fill_with(horn.clone(), fill);
        c.stroke_with(horn, 1.2, rim);
        let mut waves = BezPath::new();
        for k in 0..3u32 {
            let x = 23.0 + f64::from(k) * 6.0;
            let tall = h * (0.5 + 0.18 * f64::from(k));
            waves.move_to(p(x, -tall));
            waves.quad_to(p(x + 7.0, 0.0), p(x, tall));
        }
        c.stroke(&waves.into(), &round_stroke(1.8), &solid(GRAPHITE));
    }
    c.stroke_with(
        Line::new(pt(cx, area.y0 + 2.0), pt(cx, area.y1 - 2.0)),
        1.2,
        GRAPHITE,
    );
}

/// A knob half graphite and half silver, the two halves mirrored.
fn split_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let f = f64::from(i) / 10.0;
        ticks.move_to(on(at, 17.0, f));
        ticks.line_to(on(at, if i.is_multiple_of(5) { 19.8 } else { 18.6 }, f));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.2, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.6), 13.2),
        with_alpha(Color::BLACK, 0.3),
    );
    let half = |from: f64| {
        let mut p = arc_path(at, 13.0, from, std::f64::consts::PI);
        p.close_path();
        p
    };
    c.fill_with(
        half(std::f64::consts::FRAC_PI_2),
        vgrad(
            at.y - 13.0,
            at.y + 13.0,
            rgb(0x60, 0x66, 0x6e),
            rgb(0x1a, 0x1c, 0x20),
        ),
    );
    c.fill_with(
        half(-std::f64::consts::FRAC_PI_2),
        vgrad(
            at.y - 13.0,
            at.y + 13.0,
            rgb(0xff, 0xff, 0xff),
            rgb(0x94, 0x9a, 0xa2),
        ),
    );
    c.stroke_with(Circle::new(at, 13.0), 1.0, GRAPHITE);
    c.stroke_with(Circle::new(at, 8.0), 0.8, with_alpha(Color::BLACK, 0.3));
    // A pointer that reads on both halves.
    let line = Line::new(on(at, 2.0, n), on(at, 12.0, n));
    c.stroke(&line.into(), &round_stroke(4.0), &solid(Color::WHITE));
    c.stroke(
        &line.into(),
        &round_stroke(2.0),
        &solid(rgb(0x0c, 0x0e, 0x12)),
    );
}

fn twin_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.4, GRAPHITE);
    c.stroke_with(
        Line::new(pt(r.x0 + 2.0, r.y1 + 1.8), pt(r.x1 - 2.0, r.y1 + 1.8)),
        1.0,
        with_alpha(Color::WHITE, 0.85),
    );
}

// ---- Butterfly: symmetric wings ----

const MORPHO: Color = rgb(0x3c, 0xb4, 0xf8);
const AMBER: Color = rgb(0xff, 0xa8, 0x28);
const WING_DARK: Color = rgb(0x0a, 0x10, 0x30);

/// A dark velvet night with a blue butterfly.
fn butterfly() -> Look {
    let top = rgb(0x24, 0x14, 0x14);
    let mut t = skin_base(
        top,
        rgb(0x12, 0x0a, 0x10),
        rgb(0xfc, 0xf4, 0xe8),
        rgb(0xe8, 0xd4, 0xc0),
        rgb(0x0e, 0x06, 0x0a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = MORPHO.with_alpha(0.8);
    t.screw_light = rgb(0xf0, 0xc8, 0x80);
    t.screw_dark = rgb(0x70, 0x48, 0x18);
    t.lcd = rgb(0x06, 0x0c, 0x24);
    t.button = rgb(0x14, 0x14, 0x34);
    t.knob_track = rgb(0x06, 0x06, 0x14);
    t.led_off = rgb(0x4c, 0x34, 0x20);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(wing_ear),
        surface: Surface::Custom(wing_shadows),
        picture: Some(morpho),
        lettering: Lettering::Custom {
            caption: MORPHO,
            name: wing_name,
            section: antenna_title,
        },
        knobs: Knobs::Custom(eyespot_knob),
        windows: Windows::Custom(wing_window),
        button: Some(wing_key),
        lcd_text: rgb(0x9c, 0xe0, 0xff),
        lcd_muted: rgb(0x84, 0x9c, 0xe0),
        button_text: rgb(0xfc, 0xf4, 0xe8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, MORPHO, style)
}

/// One butterfly about `at`, `k` wide on each side: fore and hind wing, mirrored.
fn wings(at: Point, k: f64) -> (BezPath, BezPath) {
    let (mut fore, mut hind) = (BezPath::new(), BezPath::new());
    for side in [-1.0, 1.0] {
        let p = |x: f64, y: f64| at + Vec2::new(side * x, y) * k;
        fore.move_to(p(0.06, -0.12));
        fore.curve_to(p(0.3, -0.8), p(0.82, -1.0), p(1.0, -0.82));
        fore.curve_to(p(1.02, -0.42), p(0.84, -0.04), p(0.56, 0.02));
        fore.quad_to(p(0.26, 0.04), p(0.06, 0.02));
        fore.close_path();
        hind.move_to(p(0.06, 0.04));
        hind.curve_to(p(0.44, -0.02), p(0.82, 0.18), p(0.74, 0.46));
        hind.curve_to(p(0.66, 0.8), p(0.34, 0.86), p(0.2, 0.62));
        hind.quad_to(p(0.08, 0.36), p(0.06, 0.04));
        hind.close_path();
    }
    (fore, hind)
}

fn wing_shadows(c: &mut DisplayList, _: &Theme, r: Rect) {
    // Great wings barely seen, symmetric about the crossover.
    let (fore, hind) = wings(pt(MIRROR, r.y0 + 130.0), 300.0);
    for p in [fore, hind] {
        c.fill_with(p.clone(), with_alpha(MORPHO, 0.035));
        c.stroke_with(p, 1.0, with_alpha(AMBER, 0.14));
    }
}

fn morpho(c: &mut DisplayList, _: &Theme, area: Rect) {
    let k = (area.width() * 0.49).min(area.height() * 0.6);
    let at = pt(area.center().x, area.center().y + k * 0.08);
    let (fore, hind) = wings(at, k);
    c.fill_with(
        fore.clone(),
        vgrad(at.y - k, at.y, rgb(0x8c, 0xf0, 0xff), rgb(0x10, 0x58, 0xc8)),
    );
    c.fill_with(
        hind.clone(),
        vgrad(
            at.y,
            at.y + k * 0.8,
            rgb(0x24, 0x80, 0xe8),
            rgb(0x34, 0x1c, 0x8c),
        ),
    );
    let mut veins = BezPath::new();
    let mut rim_dots = BezPath::new();
    for side in [-1.0, 1.0] {
        let p = |x: f64, y: f64| at + Vec2::new(side * x, y) * k;
        for (x, y) in [(0.86, -0.82), (0.88, -0.45), (0.66, -0.12)] {
            veins.move_to(p(0.07, -0.08));
            veins.quad_to(p(x * 0.5, y * 0.7), p(x, y));
        }
        for (x, y) in [(0.64, 0.3), (0.46, 0.64), (0.22, 0.52)] {
            veins.move_to(p(0.07, 0.08));
            veins.quad_to(p(x * 0.6, y * 0.5), p(x, y));
        }
        for (x, y) in [
            (0.93, -0.83),
            (0.93, -0.64),
            (0.88, -0.43),
            (0.64, 0.5),
            (0.5, 0.68),
        ] {
            rim_dots.move_to(p(x, y));
            rim_dots.line_to(p(x + 0.004, y));
        }
    }
    c.stroke(
        &veins.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(WING_DARK, 0.75)),
    );
    for p in [fore, hind] {
        c.stroke_with(p, 2.4, WING_DARK);
    }
    c.stroke(&rim_dots.into(), &round_stroke(2.4), &solid(AMBER));
    // Body and antennae.
    let p = |x: f64, y: f64| at + Vec2::new(x, y) * k;
    c.fill_with(
        RoundedRect::new(at.x - 2.6, at.y - k * 0.24, at.x + 2.6, at.y + k * 0.5, 2.6),
        rgb(0xe8, 0xb8, 0x6c),
    );
    c.fill_with(Circle::new(p(0.0, -0.3), 3.4), rgb(0xe8, 0xb8, 0x6c));
    let mut feelers = BezPath::new();
    for side in [-1.0, 1.0] {
        feelers.move_to(p(0.0, -0.32));
        feelers.quad_to(p(side * 0.08, -0.62), p(side * 0.3, -0.84));
    }
    c.stroke(&feelers.into(), &round_stroke(1.0), &solid(AMBER));
    for side in [-1.0, 1.0] {
        c.fill_with(Circle::new(p(side * 0.3, -0.84), 2.0), AMBER);
    }
}

/// Wing scales down the ends.
fn wing_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let mut scales = [BezPath::new(), BezPath::new()];
    let mut y = r.y0 + 4.0;
    let mut row = 0u32;
    while y < r.y1 {
        let x0 = r.x0 + if row.is_multiple_of(2) { 0.0 } else { -4.0 };
        let mut x = x0;
        while x < r.x1 {
            let p = &mut scales[usize::from((row / 3).is_multiple_of(2))];
            p.move_to(pt(x.max(r.x0), y));
            p.quad_to(pt(x + 4.0, y + 8.0), pt((x + 8.0).min(r.x1), y));
            x += 8.0;
        }
        y += 6.0;
        row += 1;
    }
    let [a, b] = scales;
    c.stroke(
        &a.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(MORPHO, 0.7)),
    );
    c.stroke(&b.into(), &Stroke::new(1.0), &solid(with_alpha(AMBER, 0.5)));
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.0,
        with_alpha(AMBER, 0.6),
    );
}

fn wing_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x10, 0x60, 0xb0), Vec2::new(1.3, 1.4));
}

/// A title over a rule that curls into an antenna at its end.
fn antenna_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.0;
    let mut p = BezPath::new();
    p.move_to(pt(s.rect.x0, y));
    p.line_to(pt(s.rect.x1 - 12.0, y));
    p.quad_to(pt(s.rect.x1 - 4.0, y), pt(s.rect.x1 - 3.0, y - 5.0));
    c.stroke(&p.into(), &round_stroke(1.2), &solid(MORPHO));
    c.fill_with(Circle::new(pt(s.rect.x1 - 3.0, y - 5.5), 2.0), AMBER);
}

/// The eyespot of a wing: rings of colour round the value.
fn eyespot_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(3.0),
        &solid(with_alpha(Color::WHITE, 0.16)),
    );
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(3.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 2.4), 13.2),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(Circle::new(at, 13.0), AMBER);
    c.fill_with(Circle::new(at, 11.0), WING_DARK);
    c.fill_with(
        Circle::new(at, 8.0),
        vgrad(
            at.y - 8.0,
            at.y + 8.0,
            rgb(0x58, 0xc8, 0xff),
            rgb(0x14, 0x3c, 0xa0),
        ),
    );
    c.fill_with(Circle::new(at, 3.6), WING_DARK);
    c.fill_with(Circle::new(at + Vec2::new(-2.4, -3.2), 1.6), Color::WHITE);
    let line = Line::new(on(at, 4.0, n), on(at, 12.4, n));
    c.stroke(&line.into(), &round_stroke(3.6), &solid(WING_DARK));
    c.stroke(&line.into(), &round_stroke(2.2), &solid(Color::WHITE));
    let _ = t;
}

/// A frame whose corners open like small wings.
fn wing_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, (7.0, 2.0, 7.0, 2.0)), 1.3, MORPHO);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.2), (9.0, 3.0, 9.0, 3.0)),
        0.7,
        with_alpha(AMBER, 0.55),
    );
}

fn wing_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = (r.height() * 0.5).min(12.0);
    let shape = RoundedRect::from_rect(r, (round, 2.0, round, 2.0));
    c.fill_with(shape, t.button);
    c.stroke_with(shape, 1.0, MORPHO);
}

// ---- Mirror Ball ----

const PINK: Color = rgb(0xff, 0x7c, 0xd4);
const CYAN: Color = rgb(0x6c, 0xe8, 0xff);
const GOLD: Color = rgb(0xff, 0xd8, 0x6c);

/// A dance floor's dark, with the spots a mirror ball throws.
fn mirror_ball() -> Look {
    let top = rgb(0x22, 0x20, 0x34);
    let mut t = skin_base(
        top,
        rgb(0x12, 0x10, 0x1e),
        rgb(0xfa, 0xf8, 0xff),
        rgb(0xda, 0xd6, 0xee),
        rgb(0x0a, 0x0a, 0x12),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = rgb(0xc8, 0xcc, 0xe0).with_alpha(0.6);
    t.lcd = rgb(0x0a, 0x08, 0x14);
    t.button = rgb(0x1c, 0x1a, 0x2e);
    t.knob_track = rgb(0x08, 0x06, 0x10);
    t.led_off = rgb(0x42, 0x2c, 0x50);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(tile_ear),
        surface: Surface::Custom(light_spots),
        picture: Some(hanging_ball),
        lettering: Lettering::Custom {
            caption: CYAN,
            name: disco_name,
            section: tile_title,
        },
        knobs: Knobs::Custom(facet_knob),
        windows: Windows::Custom(tile_window),
        button: Some(chrome_key),
        lcd_text: rgb(0xf8, 0xd0, 0xff),
        lcd_muted: rgb(0xa4, 0xa0, 0xd8),
        button_text: rgb(0xfa, 0xf8, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, PINK, style)
}

/// Little tilted squares of coloured light scattered over the wall, in rows that curve.
fn light_spots(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut spots = [BezPath::new(), BezPath::new(), BezPath::new()];
    let area = Rect::new(104.0, r.y0, r.x1, r.y1);
    for (i, at) in crate::skin_paint::scatter(area, 90, 61)
        .into_iter()
        .enumerate()
    {
        let k = 2.0 + (i % 4) as f64;
        let lean = Vec2::new(k, k * 0.35);
        let up = Vec2::new(-k * 0.2, k * 0.8);
        let p = &mut spots[i % 3];
        p.move_to(at - lean - up);
        p.line_to(at + lean - up);
        p.line_to(at + lean + up);
        p.line_to(at - lean + up);
        p.close_path();
    }
    for (p, ink) in spots.into_iter().zip([PINK, CYAN, GOLD]) {
        c.fill_with(p, with_alpha(ink, 0.12));
    }
}

/// The ball on its chain, its facets catching the light.
fn hanging_ball(c: &mut DisplayList, _: &Theme, area: Rect) {
    let radius = (area.width() * 0.42).min(area.height() * 0.4);
    let at = pt(area.center().x, area.y1 - radius - 4.0);
    // Rays.
    for (a, ink) in [(2.5, PINK), (3.5, CYAN), (0.6, GOLD), (-0.3, PINK)] {
        let dir = |a: f64| at + Vec2::new(f64::cos(a), f64::sin(a)) * 70.0;
        c.fill_with(
            polygon(&[at, dir(a - 0.09), dir(a + 0.09)]),
            with_alpha(ink, 0.22),
        );
    }
    c.stroke_with(
        Line::new(pt(at.x, area.y0), pt(at.x, at.y - radius)),
        1.0,
        rgb(0xb8, 0xbc, 0xd0),
    );
    c.fill_with(
        Rect::new(
            at.x - 4.0,
            at.y - radius - 4.0,
            at.x + 4.0,
            at.y - radius + 1.0,
        ),
        rgb(0x8c, 0x90, 0xa4),
    );
    c.fill_with(Circle::new(at, radius), rgb(0x30, 0x30, 0x48));
    // Facets, row by row round the ball, gathered by shade.
    let shades = [
        rgb(0xf4, 0xf8, 0xff),
        rgb(0xb0, 0xb8, 0xd4),
        rgb(0x70, 0x74, 0x98),
        rgb(0xff, 0xa8, 0xe4),
        rgb(0x90, 0xe4, 0xff),
    ];
    let mut tiles: [BezPath; 5] = std::array::from_fn(|_| BezPath::new());
    const ROWS: u32 = 8;
    const COLS: u32 = 9;
    let lat = |i: u32| {
        -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * f64::from(i) / f64::from(ROWS)
    };
    let lon = |j: u32| {
        -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * f64::from(j) / f64::from(COLS)
    };
    let p = |i: u32, j: u32| {
        at + Vec2::new(lat(i).cos() * lon(j).sin(), lat(i).sin()) * (radius * 0.99)
    };
    for i in 0..ROWS {
        for j in 0..COLS {
            let pattern = (i * 7 + j * 5 + i * j) % 9;
            let near = (i as i32 - 2).abs() + (j as i32 - 3).abs();
            let shade = match (near, pattern) {
                (0..=1, _) => 0,
                (_, 0) => 3,
                (_, 4) => 4,
                (_, p) if p.is_multiple_of(2) && near < 5 => 1,
                _ => 2,
            };
            let quad = [p(i, j), p(i, j + 1), p(i + 1, j + 1), p(i + 1, j)];
            let mid = quad.iter().fold(Vec2::ZERO, |m, q| m + q.to_vec2()) / 4.0;
            let shrunk = quad.map(|q| mid.to_point() + (q.to_vec2() - mid) * 0.82);
            let tile = &mut tiles[shade];
            tile.move_to(shrunk[0]);
            tile.line_to(shrunk[1]);
            tile.line_to(shrunk[2]);
            tile.line_to(shrunk[3]);
            tile.close_path();
        }
    }
    for (tile, ink) in tiles.into_iter().zip(shades) {
        c.fill_with(tile, ink);
    }
    // Glints.
    let mut glints = BezPath::new();
    for (dx, dy, k) in [(-0.45, -0.4, 9.0), (0.55, 0.35, 6.0)] {
        let g = at + Vec2::new(dx, dy) * radius;
        glints.move_to(g - Vec2::new(k, 0.0));
        glints.line_to(g + Vec2::new(k, 0.0));
        glints.move_to(g - Vec2::new(0.0, k));
        glints.line_to(g + Vec2::new(0.0, k));
    }
    c.stroke(&glints.into(), &round_stroke(1.2), &solid(Color::WHITE));
}

/// A strip of mirror tiles.
fn tile_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let shades = [
        rgb(0x50, 0x52, 0x70),
        rgb(0x90, 0x96, 0xb4),
        rgb(0x2c, 0x2c, 0x44),
        rgb(0xd8, 0xdc, 0xf0),
        rgb(0xb0, 0x60, 0x98),
        rgb(0x50, 0x98, 0xb8),
    ];
    let mut tiles: [BezPath; 6] = std::array::from_fn(|_| BezPath::new());
    let mut y = r.y0 + 1.0;
    let mut i = 0usize;
    while y + 6.0 < r.y1 {
        for col in 0..2 {
            let x = r.x0 + 1.0 + f64::from(col) * 7.2;
            let p = &mut tiles[(i * 5 + col as usize * 3 + i / 4) % 6];
            p.move_to(pt(x, y));
            p.line_to(pt(x + 6.4, y));
            p.line_to(pt(x + 6.4, y + 6.4));
            p.line_to(pt(x, y + 6.4));
            p.close_path();
        }
        y += 7.4;
        i += 1;
    }
    for (p, ink) in tiles.into_iter().zip(shades) {
        c.fill_with(p, ink);
    }
}

fn disco_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut left = run.clone();
    left.pos.x -= 1.2;
    left.color = CYAN;
    c.text(&left);
    shadowed(c, run, PINK, Vec2::new(1.4, 1.0));
}

/// A title over a row of small tiles.
fn tile_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 8.4;
    let mut tiles = [BezPath::new(), BezPath::new(), BezPath::new()];
    let mut x = s.rect.x0;
    let mut i = 0usize;
    while x + 5.0 <= s.rect.x1 {
        let p = &mut tiles[i % 3];
        p.move_to(pt(x, y));
        p.line_to(pt(x + 4.2, y));
        p.line_to(pt(x + 4.2, y + 2.0));
        p.line_to(pt(x, y + 2.0));
        p.close_path();
        x += 6.0;
        i += 1;
    }
    for (p, ink) in tiles.into_iter().zip([PINK, rgb(0x90, 0x94, 0xb0), CYAN]) {
        c.fill_with(p, ink);
    }
}

/// A silver ball of facets in a ring of light.
fn facet_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut dots = BezPath::new();
    for i in 0..=10u32 {
        let p = on(at, 17.6, f64::from(i) / 10.0);
        dots.move_to(p);
        dots.line_to(p + Vec2::new(0.1, 0.1));
    }
    c.stroke(
        &dots.into(),
        &round_stroke(2.2),
        &solid(with_alpha(Color::WHITE, 0.45)),
    );
    if let Some(arc) = value_arc(at, 15.6, n, bipolar) {
        let arc: crate::canvas::Geom = arc.into();
        c.stroke(&arc, &round_stroke(5.0), &solid(with_alpha(accent, 0.3)));
        c.stroke(&arc, &round_stroke(2.2), &solid(accent));
    }
    let corner = |i: u32, r: f64| {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_4 + 0.39;
        at + Vec2::new(a.cos(), a.sin()) * r
    };
    let octagon = |r: f64| {
        let points: Vec<Point> = (0..8).map(|i| corner(i, r)).collect();
        polygon(&points)
    };
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 2.6), 13.0),
        with_alpha(Color::BLACK, 0.45),
    );
    for i in 0..8u32 {
        let shade = [0xe8, 0xb4, 0x80, 0x58, 0x74, 0xa0, 0xd0, 0xff][i as usize];
        c.fill_with(
            polygon(&[
                corner(i, 13.4),
                corner(i + 1, 13.4),
                corner(i + 1, 8.0),
                corner(i, 8.0),
            ]),
            rgb(shade - 8, shade - 4, shade),
        );
    }
    c.fill_with(
        octagon(8.0),
        vgrad(
            at.y - 8.0,
            at.y + 8.0,
            rgb(0xf4, 0xf6, 0xff),
            rgb(0x8c, 0x90, 0xb0),
        ),
    );
    c.stroke_with(octagon(13.4), 0.8, t.knob_track);
    c.stroke(
        &Line::new(on(at, 1.5, n), on(at, 12.0, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x14, 0x0c, 0x24)),
    );
}

fn tile_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        r.inflate(0.4, 0.4),
        1.6,
        across(r.x0, r.x1, [PINK, rgb(0xd8, 0xdc, 0xf0), CYAN]),
    );
}

fn chrome_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r, t.button);
    c.stroke_with(
        r.inset(-0.8),
        1.6,
        vgrad(r.y0, r.y1, rgb(0xe8, 0xec, 0xff), rgb(0x58, 0x58, 0x7c)),
    );
}
