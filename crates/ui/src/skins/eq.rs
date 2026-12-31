//! The skins of the EQ: Hardware, Synthwave and Botanical.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.eq";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Botanical => Some(botanical()),
        _ => None,
    }
}

/// The point at `r` from `center` at the angle of the knob position `n`.
pub(super) fn on(center: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The value arc of a knob at radius `r`, from the middle when `bipolar`; `None` at rest.
pub(super) fn value_arc(center: Point, r: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    (b - a > 1e-4).then(|| arc_path(center, r, KNOB_START + a * KNOB_SWEEP, (b - a) * KNOB_SWEEP))
}

/// A section title at the place the shared lettering writes it.
pub(super) fn title(c: &mut DisplayList, t: &Theme, s: &Section, ink: Color) {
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

/// The name over a shadow of `ink`, offset by `by`.
pub(super) fn shadowed(c: &mut DisplayList, run: TextRun, ink: Color, by: Vec2) {
    let mut under = run.clone();
    under.pos += by;
    under.color = ink;
    c.text(&under);
    c.text(&run);
}

/// A horizontal gradient from `x0` to `x1`.
pub(super) fn across<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

/// A closed polygon through `points`.
pub(super) fn polygon(points: &[Point]) -> BezPath {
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

// ---- Hardware: a blue-grey console ----

/// The colours of the knob caps, one for each band column, red to magenta.
const CAPS: [Color; 7] = [
    rgb(0xd8, 0x55, 0x44),
    rgb(0xe2, 0xc2, 0x3c),
    rgb(0x52, 0xb4, 0x58),
    rgb(0x32, 0xac, 0xa0),
    rgb(0x46, 0x86, 0xd0),
    rgb(0x8a, 0x6c, 0xcc),
    rgb(0xc8, 0x5c, 0xae),
];
/// Where the band columns stand, and how far apart.
const FIRST_COLUMN: f64 = 146.0;
const COLUMN: f64 = 76.8;

/// A blue-grey console with coloured knob caps, a wiring loom down the name column and channel
/// strips scribed behind the bands.
fn hardware() -> Look {
    let top = rgb(0x4a, 0x60, 0x72);
    let mut t = skin_base(
        top,
        rgb(0x30, 0x42, 0x52),
        rgb(0xf6, 0xf8, 0xfa),
        rgb(0xe0, 0xe8, 0xee),
        rgb(0x1a, 0x22, 0x2a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = rgb(0xf6, 0xf8, 0xfa).with_alpha(0.55);
    t.warning = rgb(0xff, 0xdc, 0x8c);
    t.lcd = rgb(0x0a, 0x12, 0x1a);
    t.button = rgb(0x1c, 0x27, 0x32);
    t.knob_track = rgb(0x12, 0x1a, 0x22);
    let mut style = PanelStyle {
        ears: Ears::Custom(console_ear),
        surface: Surface::Custom(channel_strips),
        picture: Some(wiring_loom),
        knobs: Knobs::Custom(capped_knob),
        windows: Windows::Custom(recess),
        button: Some(square_key),
        lcd_text: rgb(0xd8, 0xf0, 0xff),
        lcd_muted: rgb(0x8e, 0xb4, 0xcc),
        button_text: rgb(0xf4, 0xf8, 0xfa),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xf8, 0xfa, 0xff);
    style.display.series[1] = rgb(0x6c, 0xd8, 0xf0);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0xf0, 0xf4, 0xf8), style)
}

fn channel_strips(c: &mut DisplayList, _: &Theme, r: Rect) {
    // A shade for every other strip and a scribed line between them, under the knobs.
    let top = r.y0 + 228.0;
    for i in 0..7u32 {
        let x = FIRST_COLUMN - COLUMN / 2.0 + f64::from(i) * COLUMN;
        if i.is_multiple_of(2) {
            c.fill_with(
                Rect::new(x, top, x + COLUMN, r.y1),
                with_alpha(Color::BLACK, 0.09),
            );
        }
        c.stroke_with(
            Line::new(pt(x, top), pt(x, r.y1 - 6.0)),
            1.0,
            with_alpha(Color::BLACK, 0.35),
        );
        c.stroke_with(
            Line::new(pt(x + 1.0, top), pt(x + 1.0, r.y1 - 6.0)),
            1.0,
            with_alpha(Color::WHITE, 0.1),
        );
    }
    // The colour of each strip as a stripe at its foot.
    for (i, ink) in CAPS.into_iter().enumerate() {
        let x = FIRST_COLUMN - 26.0 + i as f64 * COLUMN;
        c.fill_with(Rect::new(x, r.y1 - 6.0, x + 52.0, r.y1 - 2.5), ink);
    }
}

fn console_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [rgb(0x56, 0x64, 0x72), t.ear, rgb(0x0e, 0x14, 0x1a)],
        ),
    );
    // Slots for the rack screws.
    let mut slots = BezPath::new();
    let cx = r.center().x;
    let mut y = r.y0 + 64.0;
    while y < r.y1 - 60.0 {
        slots.move_to(pt(cx, y));
        slots.line_to(pt(cx, y + 26.0));
        y += 76.0;
    }
    c.stroke(
        &slots.into(),
        &round_stroke(3.4),
        &solid(with_alpha(Color::BLACK, 0.55)),
    );
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.0,
        with_alpha(Color::WHITE, 0.28),
    );
}

/// The wires of the seven bands, laced together down the column and plugged into a strip at
/// the foot.
fn wiring_loom(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let cx = area.center().x;
    let y = |f: f64| area.y0 + h * f;
    // The duct plate behind.
    c.fill_with(
        RoundedRect::new(area.x0 + 4.0, y(0.02), area.x1 - 4.0, y(0.98), 6.0),
        with_alpha(Color::BLACK, 0.2),
    );
    // Terminal blocks at the head and the foot.
    for (top, bottom) in [(y(0.03), y(0.075)), (y(0.9), y(0.965))] {
        let block = Rect::new(area.x0 + 8.0, top, area.x1 - 8.0, bottom);
        c.fill_with(
            RoundedRect::from_rect(block, 2.0),
            vgrad(top, bottom, rgb(0x2a, 0x32, 0x3a), rgb(0x0c, 0x10, 0x14)),
        );
        for i in 0..7u32 {
            let x = block.x0 + 6.0 + f64::from(i) * (block.width() - 12.0) / 6.0;
            c.fill_with(
                Circle::new(pt(x, block.center().y), 2.6),
                rgb(0xc8, 0xcc, 0xd0),
            );
            c.stroke_with(
                Line::new(
                    pt(x - 1.6, block.center().y + 1.6),
                    pt(x + 1.6, block.center().y - 1.6),
                ),
                0.9,
                rgb(0x40, 0x44, 0x48),
            );
        }
    }
    let spread = |i: usize, wide: f64| cx + (i as f64 - 3.0) * wide;
    let (head, gathered, lower, foot) = (y(0.075), y(0.24), y(0.72), y(0.9));
    for (i, ink) in CAPS.into_iter().enumerate() {
        let top = spread(i, (w - 28.0) / 6.0);
        let tight = spread(i, 4.6);
        let mut wire = BezPath::new();
        wire.move_to(pt(top, head));
        wire.curve_to(
            pt(top, head + h * 0.08),
            pt(tight, gathered - h * 0.08),
            pt(tight, gathered),
        );
        // The bundle takes a twist in the middle.
        let other = spread(6 - i, 4.6);
        wire.line_to(pt(tight, y(0.42)));
        wire.curve_to(pt(tight, y(0.48)), pt(other, y(0.48)), pt(other, y(0.54)));
        wire.line_to(pt(other, lower));
        wire.curve_to(
            pt(other, lower + h * 0.09),
            pt(spread(6 - i, (w - 28.0) / 6.0), foot - h * 0.09),
            pt(spread(6 - i, (w - 28.0) / 6.0), foot),
        );
        c.stroke(
            &wire.clone().into(),
            &round_stroke(4.6),
            &solid(with_alpha(Color::BLACK, 0.45)),
        );
        c.stroke(&wire.clone().into(), &round_stroke(3.0), &solid(ink));
        c.stroke(
            &wire.into(),
            &round_stroke(0.7),
            &solid(with_alpha(Color::WHITE, 0.45)),
        );
    }
    // Lacing ties.
    for f in [0.27, 0.35, 0.62, 0.7] {
        let tie = Rect::new(cx - 17.0, y(f) - 3.0, cx + 17.0, y(f) + 3.0);
        c.fill_with(
            RoundedRect::from_rect(tie, 3.0),
            vgrad(tie.y0, tie.y1, rgb(0xf4, 0xf0, 0xe0), rgb(0x9c, 0x98, 0x88)),
        );
        c.fill_with(
            Circle::new(pt(tie.x1 - 3.0, y(f)), 1.4),
            rgb(0x40, 0x3c, 0x30),
        );
    }
}

/// A black collet knob with a coloured cap: the colour of the band column it stands in.
fn capped_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let column = ((at.x - FIRST_COLUMN) / COLUMN).round();
    let cap = if (0.0..7.0).contains(&column) {
        CAPS[column as usize]
    } else {
        rgb(0xc8, 0xd0, 0xd8)
    };
    let mut ticks = BezPath::new();
    for i in 0..=8u32 {
        let f = f64::from(i) / 8.0;
        ticks.move_to(on(at, 16.8, f));
        ticks.line_to(on(at, if i.is_multiple_of(4) { 19.6 } else { 18.6 }, f));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.2, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.6), 13.4),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(at, 13.2),
        vgrad(
            at.y - 13.2,
            at.y + 13.2,
            rgb(0x3c, 0x40, 0x46),
            rgb(0x0c, 0x0e, 0x12),
        ),
    );
    c.fill_with(
        Circle::new(at, 9.6),
        vgrad(
            at.y - 9.6,
            at.y + 9.6,
            mix(cap, Color::WHITE, 0.3),
            mix(cap, Color::BLACK, 0.3),
        ),
    );
    c.stroke_with(Circle::new(at, 9.6), 0.8, with_alpha(Color::BLACK, 0.5));
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 13.0, n)).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// A square illuminated key in a black surround.
fn square_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 1.5), rgb(0x08, 0x0c, 0x10));
    c.fill_with(
        RoundedRect::from_rect(r.inset(-1.2), 1.0),
        vgrad(r.y0, r.y1, mix(t.button, Color::WHITE, 0.08), t.button),
    );
}

/// A window milled into the desk: a dark lip above, a lit one below.
fn recess(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.8), 2.0),
        2.0,
        vgrad(r.y0, r.y1, rgb(0x08, 0x0c, 0x10), rgb(0xa8, 0xbc, 0xcc)),
    );
}

// ---- Synthwave: equaliser mountains ----

/// The neon of the ridges, far to near.
const VIOLET: Color = rgb(0x9c, 0x6c, 0xff);
const MAGENTA: Color = rgb(0xff, 0x48, 0xc0);
const AQUA: Color = rgb(0x3c, 0xf0, 0xd8);

/// A violet night with mountain ridges shaped like the peaks of an equaliser.
fn synthwave() -> Look {
    let top = rgb(0x0c, 0x0a, 0x30);
    let mut t = skin_base(
        top,
        rgb(0x2c, 0x0e, 0x46),
        rgb(0xf4, 0xf2, 0xff),
        rgb(0xcc, 0xc8, 0xf4),
        rgb(0x08, 0x06, 0x1c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xc0, 0xbc, 0xe8);
    t.screw_dark = rgb(0x44, 0x3c, 0x74);
    t.knob_top = rgb(0x2a, 0x20, 0x58);
    t.knob_bottom = rgb(0x0a, 0x06, 0x1e);
    t.knob_track = rgb(0x08, 0x05, 0x18);
    t.lcd = rgb(0x05, 0x04, 0x14);
    t.button = rgb(0x10, 0x0a, 0x28);
    t.led_off = rgb(0x3a, 0x22, 0x58);
    t.section_line = VIOLET.with_alpha(0.8);
    t.name_size = 18.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(ridge_ear),
        surface: Surface::Custom(night_sky),
        picture: Some(mountains),
        lettering: Lettering::Neon {
            title: AQUA,
            shadow: VIOLET,
        },
        knobs: Knobs::Custom(tube_knob),
        windows: Windows::Custom(tube_window),
        button: Some(tube_key),
        lcd_text: AQUA,
        lcd_muted: rgb(0xa0, 0x98, 0xe0),
        button_text: rgb(0xec, 0xfc, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = AQUA;
    style.display.series[1] = MAGENTA;
    style.display.series[2] = rgb(0xb8, 0x98, 0xff);
    style.display.rule = VIOLET.with_alpha(0.55);
    Look::new(t, MAGENTA, style)
}

/// Stars, and a range of ridges far off along the foot of the panel.
fn night_sky(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut stars = BezPath::new();
    for at in crate::skin_paint::scatter(r, 120, 41) {
        stars.move_to(at);
        stars.line_to(at + Vec2::new(0.4, 0.0));
    }
    c.stroke(
        &stars.into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::WHITE, 0.3)),
    );
    let mut far = BezPath::new();
    let mut x = 100.0;
    far.move_to(pt(x, r.y1 - 4.0));
    for (dx, up) in [
        (60.0, 12.0),
        (40.0, 5.0),
        (90.0, 24.0),
        (70.0, 6.0),
        (80.0, 16.0),
        (60.0, 3.0),
        (110.0, 20.0),
        (90.0, 4.0),
        (60.0, 12.0),
    ] {
        far.quad_to(
            pt(x + dx * 0.5, r.y1 - 4.0 - up * 1.4),
            pt(x + dx, r.y1 - 4.0),
        );
        x += dx;
    }
    c.stroke(
        &far.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(MAGENTA, 0.45)),
    );
}

/// The peaks of a range: place, width and height of each.
type Bells = [(f64, f64, f64); 3];

/// The height of a ridge at `x` (0..1): bell-shaped peaks, as an equaliser boosts them.
fn ridge(x: f64, bells: &[(f64, f64, f64)]) -> f64 {
    bells
        .iter()
        .map(|(at, wide, tall)| tall * (-((x - at) / wide).powi(2)).exp())
        .sum()
}

/// A crescent moon over three neon ridges and their reflection in a still lake.
fn mountains(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    // Stars.
    let mut stars = BezPath::new();
    let sky = Rect::new(area.x0, area.y0, area.x1, area.y0 + h * 0.3);
    for (i, at) in crate::skin_paint::scatter(sky, 14, 5)
        .into_iter()
        .enumerate()
    {
        let arm = if i.is_multiple_of(4) { 2.6 } else { 0.9 };
        stars.move_to(at - Vec2::new(arm, 0.0));
        stars.line_to(at + Vec2::new(arm, 0.0));
        stars.move_to(at - Vec2::new(0.0, arm));
        stars.line_to(at + Vec2::new(0.0, arm));
    }
    c.stroke(
        &stars.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.8)),
    );
    // The crescent moon.
    let moon = pt(area.x0 + w * 0.6, area.y0 + h * 0.13);
    let big = (w * 0.24).min(h * 0.11);
    for (k, alpha) in [(1.9, 0.07), (1.45, 0.1)] {
        c.fill_with(Circle::new(moon, big * k), with_alpha(VIOLET, alpha));
    }
    let mut crescent = BezPath::new();
    crescent.move_to(moon + Vec2::new(0.0, -big));
    crescent.curve_to(
        moon + Vec2::new(-big * 1.33, -big),
        moon + Vec2::new(-big * 1.33, big),
        moon + Vec2::new(0.0, big),
    );
    crescent.curve_to(
        moon + Vec2::new(-big * 0.55, big * 0.6),
        moon + Vec2::new(-big * 0.55, -big * 0.6),
        moon + Vec2::new(0.0, -big),
    );
    c.fill_with(
        crescent,
        vgrad(
            moon.y - big,
            moon.y + big,
            Color::WHITE,
            rgb(0xd8, 0xb8, 0xff),
        ),
    );

    let shore = area.y0 + h * 0.66;
    let ranges: [(Color, f64, Bells); 3] = [
        (
            VIOLET,
            0.43,
            [(0.22, 0.13, 0.95), (0.72, 0.18, 0.7), (1.0, 0.1, 0.4)],
        ),
        (
            MAGENTA,
            0.31,
            [(0.0, 0.16, 0.6), (0.62, 0.1, 1.0), (0.4, 0.2, 0.25)],
        ),
        (
            AQUA,
            0.17,
            [(0.28, 0.09, 1.0), (0.85, 0.12, 0.85), (0.55, 0.2, 0.15)],
        ),
    ];
    const STEPS: u32 = 40;
    let water = area.y1 - shore;
    for (ink, tall, bells) in ranges {
        let height = |f: f64| ridge(f, &bells) * h * tall;
        let at = |i: u32| {
            let f = f64::from(i) / f64::from(STEPS);
            (area.x0 + f * w, height(f))
        };
        let mut crest = BezPath::new();
        for i in 0..=STEPS {
            let (x, up) = at(i);
            let p = pt(x, shore - up);
            if i == 0 {
                crest.move_to(p);
            } else {
                crest.line_to(p);
            }
        }
        let mut body = crest.clone();
        body.line_to(pt(area.x1, shore));
        body.line_to(pt(area.x0, shore));
        body.close_path();
        c.fill_with(
            body,
            vgrad(
                shore - h * tall,
                shore,
                mix(ink, rgb(0x14, 0x08, 0x34), 0.55),
                rgb(0x10, 0x08, 0x2c),
            ),
        );
        // Contour lines down the face of the range.
        let mut lines = BezPath::new();
        for k in [0.66, 0.36] {
            for i in 0..=STEPS {
                let (x, up) = at(i);
                let p = pt(x, shore - up * k);
                if i == 0 {
                    lines.move_to(p);
                } else {
                    lines.line_to(p);
                }
            }
        }
        c.stroke(
            &lines.into(),
            &Stroke::new(0.6),
            &solid(with_alpha(ink, 0.4)),
        );
        c.stroke(
            &crest.clone().into(),
            &round_stroke(3.6),
            &solid(with_alpha(ink, 0.3)),
        );
        c.stroke(&crest.into(), &round_stroke(1.3), &solid(ink));
        // The reflection, broken by the water.
        let mut mirror = BezPath::new();
        for i in 0..=STEPS {
            let (x, up) = at(i);
            let p = pt(x, shore + 2.0 + (up * 0.42).min(water - 4.0));
            if i == 0 {
                mirror.move_to(p);
            } else {
                mirror.line_to(p);
            }
        }
        c.stroke(
            &mirror.into(),
            &Stroke::new(1.0),
            &solid(with_alpha(ink, 0.3)),
        );
    }
    let mut ripples = BezPath::new();
    let mut y = shore + 5.0;
    let mut step = 5.0;
    let mut i = 0u32;
    while y < area.y1 - 2.0 {
        let x = area.x0 + f64::from(i * 29 % 31) * w / 62.0;
        ripples.move_to(pt(x, y));
        ripples.line_to(pt(x + w * 0.4, y));
        step *= 1.12;
        y += step;
        i += 1;
    }
    c.stroke(
        &ripples.into(),
        &round_stroke(1.4),
        &solid(with_alpha(AQUA, 0.45)),
    );
    c.stroke_with(
        Line::new(pt(area.x0, shore), pt(area.x1, shore)),
        1.2,
        mix(MAGENTA, Color::WHITE, 0.5),
    );
}

/// A dark ear with a neon ridge line running down it.
fn ridge_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let cx = r.center().x;
    let mut zig = BezPath::new();
    let mut y = r.y0;
    let mut k = 0u32;
    zig.move_to(pt(cx, y));
    while y < r.y1 {
        y += 26.0;
        let lean = [-5.0, 2.0, 6.0, -2.0][k as usize % 4];
        zig.line_to(pt(cx + if left { lean } else { -lean }, y));
        k += 1;
    }
    let ink = if left { MAGENTA } else { AQUA };
    c.stroke(
        &zig.clone().into(),
        &round_stroke(4.0),
        &solid(with_alpha(ink, 0.22)),
    );
    c.stroke(&zig.into(), &Stroke::new(1.0), &solid(ink));
}

/// A dark disc with a neon tube bent round it up to the value.
fn tube_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(3.0),
        &solid(with_alpha(VIOLET, 0.28)),
    );
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        let arc: crate::canvas::Geom = arc.into();
        c.stroke(&arc, &round_stroke(6.0), &solid(with_alpha(accent, 0.28)));
        c.stroke(&arc, &round_stroke(3.0), &solid(accent));
        c.stroke(&arc, &round_stroke(0.9), &solid(Color::WHITE));
    }
    c.fill_with(
        Circle::new(at, 12.4),
        vgrad(at.y - 12.4, at.y + 12.4, t.knob_top, t.knob_bottom),
    );
    // The knob's face is a peak.
    let peak = polygon(&[
        at + Vec2::new(-8.0, 5.0),
        at + Vec2::new(-2.0, -3.0),
        at + Vec2::new(1.0, 1.0),
        at + Vec2::new(4.0, -1.5),
        at + Vec2::new(8.0, 5.0),
    ]);
    c.stroke_with(peak, 0.8, with_alpha(AQUA, 0.4));
    c.stroke_with(Circle::new(at, 12.4), 1.2, VIOLET);
    c.stroke(
        &Line::new(on(at, 4.0, n), on(at, 11.0, n)).into(),
        &round_stroke(2.6),
        &solid(AQUA),
    );
}

/// A window with a neon tube round it.
fn tube_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r, 3.0),
        3.0,
        with_alpha(MAGENTA, 0.28),
    );
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.0, MAGENTA);
}

fn tube_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.0, AQUA);
}

// ---- Botanical: pressed leaves ----

/// The ink of the herbarium, and the greens of the leaves.
const SAP: Color = rgb(0x1c, 0x44, 0x1a);
const SAGE: Color = rgb(0x6c, 0x8c, 0x4c);
const OLIVE: Color = rgb(0x8c, 0x84, 0x34);
const RUSSET: Color = rgb(0xa8, 0x5c, 0x2c);

/// Pressed leaves on cream paper, in ink.
fn botanical() -> Look {
    let top = rgb(0xf6, 0xf0, 0xda);
    let mut t = skin_base(
        top,
        rgb(0xea, 0xe2, 0xc4),
        rgb(0x16, 0x2c, 0x12),
        rgb(0x2a, 0x38, 0x1e),
        rgb(0x3c, 0x56, 0x34),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = SAGE;
    t.lcd = rgb(0xfc, 0xf9, 0xec);
    t.button = rgb(0x2c, 0x42, 0x24);
    t.knob_track = rgb(0x52, 0x4c, 0x30);
    t.led_off = rgb(0x7a, 0x5c, 0x34);
    t.screw_light = rgb(0xe8, 0xd8, 0xa0);
    t.screw_dark = rgb(0x7c, 0x68, 0x30);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(cloth_spine),
        surface: Surface::Custom(herbarium),
        picture: Some(pressed_fern),
        lettering: Lettering::Custom {
            caption: SAP,
            name: ink_name,
            section: stem_title,
        },
        knobs: Knobs::Custom(seed_knob),
        windows: Windows::Custom(photo_corners),
        button: Some(leaf_key),
        lcd_text: rgb(0x14, 0x2c, 0x10),
        lcd_muted: rgb(0x4c, 0x5a, 0x34),
        button_text: rgb(0xf8, 0xf2, 0xda),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = SAP;
    style.display.series[1] = rgb(0x8c, 0x3c, 0x14);
    style.display.series[2] = rgb(0x2c, 0x50, 0x70);
    style.display.series[3] = rgb(0x6c, 0x2c, 0x5c);
    style.display.series[4] = rgb(0x84, 0x24, 0x24);
    style.display.series[5] = rgb(0x58, 0x48, 0x08);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x46, 0x6c, 0x2c), style)
}

/// A leaf from its stalk end to its tip, `fat` wide on each side, with its midrib.
fn leaf(c: &mut DisplayList, from: Point, to: Point, fat: f64, ink: Color) {
    let along = to - from;
    let side = Vec2::new(-along.y, along.x) / along.hypot().max(1e-6) * fat;
    let mut p = BezPath::new();
    p.move_to(from);
    p.curve_to(
        from + along * 0.25 + side * 1.3,
        from + along * 0.7 + side,
        to,
    );
    p.curve_to(
        from + along * 0.7 - side,
        from + along * 0.25 - side * 1.3,
        from,
    );
    c.fill_with(p, ink);
    c.stroke(
        &Line::new(from, from + along * 0.85).into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::BLACK, 0.35)),
    );
}

/// Faint ghosts of leaves pressed into the paper around the controls.
fn herbarium(c: &mut DisplayList, _: &Theme, r: Rect) {
    let ghost = with_alpha(SAGE, 0.13);
    for (fx, fy, dx, dy, fat) in [
        (0.985, 0.62, -34.0, -52.0, 13.0),
        (0.99, 0.66, -44.0, 8.0, 11.0),
        (0.97, 0.97, -30.0, -60.0, 14.0),
        (0.15, 0.995, 52.0, -20.0, 9.0),
        (0.90, 0.995, 40.0, -30.0, 10.0),
    ] {
        let from = pt(r.x0 + r.width() * fx, r.y0 + r.height() * fy);
        leaf(c, from, from + Vec2::new(dx, dy), fat, ghost);
    }
    let mut fibres = BezPath::new();
    for (i, at) in crate::skin_paint::scatter(r, 300, 77)
        .into_iter()
        .enumerate()
    {
        let a = f64::from(i as u32 % 17) / 5.0;
        fibres.move_to(at);
        fibres.line_to(at + Vec2::new(a.cos(), a.sin()) * 3.0);
    }
    c.stroke(
        &fibres.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(RUSSET, 0.18)),
    );
}

/// The green cloth spine of the herbarium, stitched.
fn cloth_spine(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [rgb(0x4c, 0x68, 0x40), t.ear, rgb(0x26, 0x3a, 0x22)],
        ),
    );
    let mut weave = BezPath::new();
    let mut y = r.y0 + 2.0;
    while y < r.y1 {
        weave.move_to(pt(r.x0, y));
        weave.line_to(pt(r.x1, y));
        y += 3.0;
    }
    c.stroke(
        &weave.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(Color::BLACK, 0.18)),
    );
    let x = if left { r.x1 - 3.0 } else { r.x0 + 3.0 };
    let mut stitches = BezPath::new();
    let mut y = r.y0 + 5.0;
    while y < r.y1 - 6.0 {
        stitches.move_to(pt(x, y));
        stitches.line_to(pt(x, y + 6.0));
        y += 11.0;
    }
    c.stroke(
        &stitches.into(),
        &round_stroke(1.2),
        &solid(rgb(0xe8, 0xd8, 0xa0)),
    );
}

/// A tall pressed fern, two other specimens beside it, held by strips of paper tape, with a
/// blank label.
fn pressed_fern(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |fx: f64, fy: f64| pt(area.x0 + w * fx, area.y0 + h * fy);
    // The fern: a bending stem with leaflets in pairs, shorter towards the tip.
    let stem = |s: f64| {
        let y = 0.66 - 0.63 * s;
        at(0.42 + 0.16 * (s * 2.6).sin() - 0.04 * s, y)
    };
    for i in 1..13u32 {
        let s = f64::from(i) / 13.5;
        let from = stem(s);
        let long = w * 0.36 * (1.0 - s * 0.72);
        for side in [-1.0, 1.0] {
            let ink = if (i + u32::from(side > 0.0)).is_multiple_of(3) {
                OLIVE
            } else {
                SAGE
            };
            leaf(
                c,
                from,
                from + Vec2::new(side * long, -long * 0.45),
                long * 0.17,
                with_alpha(ink, 0.95),
            );
        }
    }
    leaf(c, stem(0.94), stem(1.04), 3.0, SAGE);
    let mut line = BezPath::new();
    line.move_to(at(0.5, 0.72));
    line.line_to(stem(0.0));
    for i in 1..=16u32 {
        line.line_to(stem(f64::from(i) / 16.0));
    }
    c.stroke(&line.into(), &round_stroke(1.6), &solid(SAP));
    // A broad russet leaf with veins.
    let (foot, tip) = (at(0.2, 0.86), at(0.62, 0.69));
    leaf(c, foot, tip, w * 0.19, RUSSET);
    let mut veins = BezPath::new();
    let along = tip - foot;
    let side = Vec2::new(-along.y, along.x) * 0.22;
    for k in [0.25, 0.42, 0.59, 0.74] {
        let p = foot + along * k;
        for s in [-1.0, 1.0] {
            veins.move_to(p);
            veins.line_to(p + along * 0.14 + side * (s * (1.0 - k * 0.6)));
        }
    }
    veins.move_to(foot - along * 0.12);
    veins.line_to(foot);
    c.stroke(
        &veins.into(),
        &Stroke::new(0.8),
        &solid(rgb(0x6c, 0x30, 0x10)),
    );
    // A sprig of small seed heads.
    let mut sprig = BezPath::new();
    let root = at(0.78, 0.9);
    let heads = [(0.66, 0.74), (0.84, 0.7), (0.92, 0.78), (0.74, 0.79)];
    for (fx, fy) in heads {
        sprig.move_to(root);
        sprig.quad_to(at(0.8, fy + 0.04), at(fx, fy));
    }
    c.stroke(&sprig.into(), &Stroke::new(0.9), &solid(SAP));
    for (fx, fy) in heads {
        let p = at(fx, fy);
        for k in 0..6u32 {
            let a = f64::from(k) * std::f64::consts::FRAC_PI_3;
            c.fill_with(
                Circle::new(p + Vec2::new(a.cos(), a.sin()) * 3.2, 1.9),
                OLIVE,
            );
        }
        c.fill_with(Circle::new(p, 1.8), RUSSET);
    }
    // The tape.
    for (fx, fy, lean) in [(0.46, 0.55, -0.35), (0.47, 0.23, 0.3), (0.28, 0.83, 0.7)] {
        let p = at(fx, fy);
        let along = Vec2::new(f64::cos(lean), f64::sin(lean)) * 11.0;
        let across = Vec2::new(-along.y, along.x) * 0.3;
        c.fill_with(
            polygon(&[
                p - along - across,
                p + along - across,
                p + along + across,
                p - along + across,
            ]),
            with_alpha(rgb(0xd8, 0xc0, 0x84), 0.8),
        );
    }
    // The collector's label.
    let label = Rect::new(
        area.x0 + w * 0.12,
        area.y1 - h * 0.075,
        area.x1 - w * 0.12,
        area.y1 - 2.0,
    );
    c.fill_with(label, rgb(0xfc, 0xf8, 0xe8));
    c.stroke_with(label, 0.9, SAP);
    let mut lines = BezPath::new();
    for (f, long) in [(0.32, 0.75), (0.56, 0.55), (0.8, 0.65)] {
        let y = label.y0 + label.height() * f;
        lines.move_to(pt(label.x0 + 5.0, y));
        lines.line_to(pt(label.x0 + label.width() * long, y));
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(SAP, 0.55)),
    );
}

fn ink_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xc8, 0xbc, 0x8c), Vec2::new(1.1, 1.1));
}

/// A title over a stem that ends in two leaves.
fn stem_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, SAP);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1 - 9.0, y)),
        0.9,
        SAGE,
    );
    let end = pt(s.rect.x1 - 9.0, y);
    leaf(c, end, end + Vec2::new(9.0, -4.0), 2.2, SAGE);
    leaf(
        c,
        end - Vec2::new(5.0, 0.0),
        end + Vec2::new(2.0, 3.0),
        1.5,
        OLIVE,
    );
}

/// A slice of a seed pod: a cream face in a ring of green ink, petals round it.
fn seed_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut dots = BezPath::new();
    for i in 0..=10u32 {
        let p = on(at, 18.0, f64::from(i) / 10.0);
        dots.move_to(p);
        dots.line_to(p + Vec2::new(0.1, 0.1));
    }
    c.stroke(&dots.into(), &round_stroke(1.7), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.0, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 2.2), 12.6),
        with_alpha(rgb(0x3c, 0x2c, 0x0c), 0.3),
    );
    c.fill_with(
        Circle::new(at, 12.4),
        vgrad(
            at.y - 12.4,
            at.y + 12.4,
            rgb(0x8c, 0x9c, 0x54),
            rgb(0x34, 0x4c, 0x1c),
        ),
    );
    c.fill_with(
        Circle::new(at, 9.4),
        vgrad(
            at.y - 9.4,
            at.y + 9.4,
            rgb(0xfc, 0xf4, 0xd4),
            rgb(0xd8, 0xc8, 0x8c),
        ),
    );
    let mut ribs = BezPath::new();
    for k in 0..8u32 {
        let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
        let d = Vec2::new(a.cos(), a.sin());
        ribs.move_to(at + d * 3.0);
        ribs.line_to(at + d * 7.6);
    }
    c.stroke(
        &ribs.into(),
        &round_stroke(0.8),
        &solid(with_alpha(OLIVE, 0.55)),
    );
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 11.4, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x1c, 0x22, 0x0c)),
    );
}

/// The double ink line of a mounted print, with a paper corner at each corner.
fn photo_corners(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r, 1.0, SAP);
    c.stroke_with(r.inflate(2.6, 2.6), 0.6, SAGE);
    let k = (r.height() * 0.3).min(9.0);
    for (corner, dx, dy) in [
        (pt(r.x0, r.y0), 1.0, 1.0),
        (pt(r.x1, r.y0), -1.0, 1.0),
        (pt(r.x0, r.y1), 1.0, -1.0),
        (pt(r.x1, r.y1), -1.0, -1.0),
    ] {
        let out = corner - Vec2::new(dx, dy) * 2.6;
        c.fill_with(
            polygon(&[
                out,
                out + Vec2::new(dx * k, 0.0),
                out + Vec2::new(0.0, dy * k),
            ]),
            rgb(0x8c, 0x74, 0x3c),
        );
    }
}

/// A dark green key shaped like a leaf: two round corners, two sharp.
fn leaf_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = (r.height() * 0.6).min(10.0);
    let shape = RoundedRect::from_rect(r, (round, 1.0, round, 1.0));
    c.fill(&shape.to_path(0.1).into(), &solid(t.button));
    c.stroke_with(shape.to_path(0.1), 0.8, SAGE);
}
