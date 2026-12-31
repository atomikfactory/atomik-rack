//! The skins of the Envelope Filter: Hardware, Funk and Tree Frog.

use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.env-filter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Funk => Some(funk()),
        SkinId::TreeFrog => Some(tree_frog()),
        _ => None,
    }
}

/// The point at `r` from `center` at the normalized knob position `n`.
fn on(center: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The value arc of a knob at `radius`.
fn value_arc(center: Point, radius: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    (b - a > 1e-3).then(|| {
        arc_path(
            center,
            radius,
            KNOB_START + a * KNOB_SWEEP,
            (b - a) * KNOB_SWEEP,
        )
    })
}

/// A four-pointed glint.
fn glint(path: &mut BezPath, at: Point, arm: f64) {
    let thin = arm * 0.18;
    path.move_to(at + Vec2::new(0.0, -arm));
    path.quad_to(at + Vec2::new(thin, -thin), at + Vec2::new(arm, 0.0));
    path.quad_to(at + Vec2::new(thin, thin), at + Vec2::new(0.0, arm));
    path.quad_to(at + Vec2::new(-thin, thin), at + Vec2::new(-arm, 0.0));
    path.quad_to(at + Vec2::new(-thin, -thin), at + Vec2::new(0.0, -arm));
    path.close_path();
}

/// The stops of polished chrome, top to bottom.
fn chrome(y0: f64, y1: f64) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(0.0, y0), pt(0.0, y1)).with_stops([
        rgb(0xff, 0xff, 0xff),
        rgb(0xb4, 0xb8, 0xc4),
        rgb(0x5c, 0x60, 0x70),
        rgb(0xc8, 0xcc, 0xd8),
    ]))
}

// Hardware: purple sparkle paint and chrome.

/// The light in the flakes of the paint.
const FLAKE: Color = rgb(0xf0, 0xc8, 0xff);

/// Purple sparkle paint with chrome.
fn hardware() -> Look {
    let top = rgb(0x52, 0x1e, 0x84);
    let mut t = skin_base(
        top,
        rgb(0x30, 0x0c, 0x52),
        rgb(0xff, 0xff, 0xff),
        rgb(0xf0, 0xe2, 0xff),
        rgb(0x20, 0x08, 0x38),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.name_size = 14.0;
    t.lcd = rgb(0x18, 0x06, 0x28);
    t.button = rgb(0x24, 0x0c, 0x3a);
    t.led_off = rgb(0x5c, 0x34, 0x74);
    let style = PanelStyle {
        ears: Ears::Custom(chrome_ear),
        surface: Surface::Custom(sparkle),
        knobs: Knobs::Custom(chrome_knob),
        windows: Windows::Custom(chrome_frame),
        button: Some(chrome_button),
        lcd_text: rgb(0xf6, 0xc4, 0xff),
        lcd_muted: rgb(0xc4, 0x98, 0xe0),
        button_text: rgb(0xff, 0xff, 0xff),
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0xf0, 0xa0, 0xff), style)
}

/// Metal flake in the lacquer, a few big glints where the light catches it.
fn sparkle(c: &mut DisplayList, _: &Theme, r: Rect) {
    let n = (r.area() / 75.0) as u32;
    let mut flakes = [BezPath::new(), BezPath::new(), BezPath::new()];
    for (i, at) in crate::skin_paint::scatter(r, n, 61).into_iter().enumerate() {
        let p = &mut flakes[i % 3];
        p.move_to(at);
        p.line_to(at + Vec2::new(0.1, 0.0));
    }
    for (path, (color, alpha, width)) in flakes.into_iter().zip([
        (FLAKE, 0.34, 1.0),
        (Color::WHITE, 0.2, 1.4),
        (Color::BLACK, 0.3, 1.8),
    ]) {
        c.stroke(
            &path.into(),
            &round_stroke(width),
            &solid(with_alpha(color, alpha)),
        );
    }
    let mut glints = BezPath::new();
    let h = r.height();
    let x = r.x1;
    for (dx, fy, arm) in [
        (21.0, 0.34, 15.0_f64),
        (8.0, 0.74, 8.0),
        (35.0, 0.80, 5.0),
        (33.0, 0.12, 4.0),
        (254.0, 0.07, 4.0),
        (486.0, 0.08, 3.6),
    ] {
        glint(&mut glints, pt(x - dx, h * fy), arm.min(h * 0.4));
    }
    c.fill_with(glints, rgb(0xff, 0xf4, 0xff));
}

/// An ear of bright chrome with a purple line.
fn chrome_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let across = Brush::Gradient(
        Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
            rgb(0x5a, 0x5c, 0x6c),
            rgb(0xf4, 0xf4, 0xfa),
            rgb(0x8c, 0x90, 0xa0),
            rgb(0xd8, 0xda, 0xe4),
            rgb(0x4c, 0x4e, 0x5c),
        ]),
    );
    c.fill_with(r, across);
    let x = if left { r.x1 - 1.0 } else { r.x0 + 1.0 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        2.0,
        rgb(0x2c, 0x0a, 0x48),
    );
}

/// A domed chrome knob on a dark collar, a black line for the pointer.
fn chrome_knob(
    c: &mut DisplayList,
    _: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(2.4),
        &solid(with_alpha(Color::BLACK, 0.45)),
    );
    if let Some(arc) = value_arc(center, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.8), 13.2),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(center, 13.2),
        chrome(center.y - 13.2, center.y + 13.2),
    );
    c.fill_with(
        Circle::new(center, 9.4),
        Brush::Gradient(
            Gradient::new_linear(
                pt(center.x - 8.0, center.y - 8.0),
                pt(center.x + 8.0, center.y + 8.0),
            )
            .with_stops([
                rgb(0x9a, 0x9e, 0xac),
                rgb(0xff, 0xff, 0xff),
                rgb(0x8a, 0x8e, 0x9e),
            ]),
        ),
    );
    c.stroke(
        &Line::new(on(center, 2.0, n), on(center, 12.0, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x1c, 0x08, 0x2c)),
    );
}

/// A window behind a chrome strip.
fn chrome_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.2), 4.0),
        2.0,
        chrome(r.y0, r.y1),
    );
}

/// A dark purple key in a chrome ring.
fn chrome_button(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.5), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.2), 3.5),
        1.4,
        chrome(r.y0, r.y1),
    );
}

// Funk: the curved stripes of the seventies in brown, orange and cream.

/// The stripes from the outer one to the inner one.
const STRIPES: [Color; 4] = [
    rgb(0xf6, 0xe4, 0xbc),
    rgb(0xf4, 0xb4, 0x2c),
    rgb(0xe8, 0x70, 0x1c),
    rgb(0xb4, 0x34, 0x18),
];

fn funk() -> Look {
    let top = rgb(0x4e, 0x28, 0x12);
    let mut t = skin_base(
        top,
        rgb(0x34, 0x18, 0x0a),
        rgb(0xfc, 0xee, 0xcc),
        rgb(0xf4, 0xdc, 0xb0),
        rgb(0x26, 0x10, 0x06),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xf6, 0xe4, 0xbc);
    t.screw_dark = rgb(0x8c, 0x58, 0x28);
    t.lcd = rgb(0x22, 0x0e, 0x04);
    t.button = rgb(0x26, 0x10, 0x04);
    t.led_off = rgb(0x70, 0x40, 0x18);
    t.name_size = 14.0;
    let style = PanelStyle {
        ears: Ears::Custom(striped_ear),
        surface: Surface::Custom(groovy_stripes),
        lettering: Lettering::Custom {
            caption: rgb(0xf4, 0xb4, 0x2c),
            name: groovy_name,
            section: groovy_title,
        },
        knobs: Knobs::Custom(cream_dome),
        windows: Windows::Custom(pill_frame),
        button: Some(pill_button),
        lcd_text: rgb(0xff, 0xc0, 0x50),
        lcd_muted: rgb(0xd0, 0x98, 0x60),
        button_text: rgb(0xfc, 0xee, 0xcc),
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0xff, 0x9c, 0x30), style)
}

/// Four bands running along the foot of the panel and curving up at its right end.
fn groovy_stripes(c: &mut DisplayList, _: &Theme, r: Rect) {
    let folded = r.height() < 60.0;
    let h = r.height();
    let from = if folded { r.x1 - 450.0 } else { r.x0 + 92.0 };
    for (i, color) in STRIPES.into_iter().enumerate() {
        let i = i as f64;
        let mut p = BezPath::new();
        if folded {
            let y = h * 0.14 + i * h * 0.21;
            p.move_to(pt(from + i * 26.0, h + 6.0));
            p.curve_to(
                pt(from + i * 26.0 + 30.0, y),
                pt(from + i * 26.0 + 40.0, y),
                pt(from + i * 26.0 + 100.0, y),
            );
            p.line_to(pt(r.x1, y));
            c.stroke(&p.into(), &Stroke::new(h * 0.17), &solid(color));
            continue;
        }
        // Thin along the foot, under the captions, swelling as it climbs the free end.
        let foot = h - 1.2 - (3.0 - i) * 1.9;
        let (upper, lower) = (foot - 0.95, foot + 0.95);
        let left = r.x1 - 50.0 + i * 12.0;
        let right = left + 11.0;
        p.move_to(pt(from, upper));
        p.line_to(pt(left - 9.0, upper));
        p.curve_to(
            pt(left - 2.0, upper),
            pt(left, upper - 4.0),
            pt(left, h * 0.55),
        );
        p.curve_to(
            pt(left, h * 0.25),
            pt(left + 7.0, 8.0),
            pt(left + 22.0, -8.0),
        );
        p.line_to(pt(right + 22.0, -8.0));
        p.curve_to(
            pt(right + 7.0, 8.0),
            pt(right, h * 0.25),
            pt(right, h * 0.55),
        );
        p.curve_to(
            pt(right, h * 0.8),
            pt(right - 6.0, lower),
            pt(right - 18.0, lower),
        );
        p.line_to(pt(from, lower));
        p.close_path();
        c.fill_with(p, color);
    }
}

/// A brown ear with the four stripes across its middle.
fn striped_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, rgb(0x2a, 0x12, 0x06));
    let w = r.width() / 4.0;
    for (i, color) in STRIPES.into_iter().enumerate() {
        let x = r.x0 + w * i as f64;
        c.fill_with(Rect::new(x, r.y0, x + w * 0.55, r.y1), color);
    }
}

/// A fat name over a red shadow.
fn groovy_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.3, 1.1);
    under.color = STRIPES[3];
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A title in cream over two stripes.
fn groovy_title(c: &mut DisplayList, t: &Theme, s: &crate::autolayout::Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(1.4),
    );
    for (dy, color) in [(9.2, STRIPES[1]), (11.0, STRIPES[2])] {
        c.stroke_with(
            Line::new(pt(r.x0, r.y0 + dy), pt(r.x1, r.y0 + dy)),
            1.3,
            color,
        );
    }
}

/// A cream dome with an orange ring and a brown pointer.
fn cream_dome(c: &mut DisplayList, _: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(center, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(3.6),
        &solid(rgb(0x20, 0x0c, 0x02)),
    );
    if let Some(arc) = value_arc(center, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(3.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.2, 2.6), 12.4),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(center, 12.4),
        vgrad(
            center.y - 12.4,
            center.y + 12.4,
            rgb(0xff, 0xf4, 0xd8),
            rgb(0xd8, 0xb8, 0x80),
        ),
    );
    c.stroke_with(Circle::new(center, 8.0), 1.8, STRIPES[2]);
    c.stroke(
        &Line::new(center, on(center, 11.2, n)).into(),
        &round_stroke(2.8),
        &solid(rgb(0x3c, 0x1a, 0x08)),
    );
    c.fill_with(Circle::new(center, 3.0), rgb(0x3c, 0x1a, 0x08));
}

/// A window in a rounded cream surround.
fn pill_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.2), 7.0), 1.8, STRIPES[0]);
}

/// A brown key with an orange rim.
fn pill_button(c: &mut DisplayList, t: &Theme, r: Rect) {
    let shape = RoundedRect::from_rect(r, r.height() / 2.0);
    c.fill_with(shape, t.button);
    c.stroke_with(shape, 1.3, STRIPES[2]);
}

// Tree Frog: lime skin, black bands and red-orange toes.

/// The black of the bands.
const BAND: Color = rgb(0x0a, 0x12, 0x06);
/// The toes.
const TOE: Color = rgb(0xff, 0x5a, 0x14);

fn tree_frog() -> Look {
    let top = rgb(0xbc, 0xe8, 0x3c);
    let mut t = skin_base(
        top,
        rgb(0x98, 0xcc, 0x24),
        rgb(0x08, 0x10, 0x02),
        rgb(0x12, 0x1e, 0x04),
        BAND,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xd8, 0xf8, 0x70);
    t.screw_dark = rgb(0x3c, 0x58, 0x0c);
    t.knob_top = rgb(0x30, 0x40, 0x18);
    t.knob_bottom = BAND;
    t.lcd = BAND;
    t.button = BAND;
    t.led_off = rgb(0x44, 0x5c, 0x18);
    t.name_size = 14.0;
    let style = PanelStyle {
        ears: Ears::Custom(banded_ear),
        surface: Surface::Custom(frog_skin),
        lettering: Lettering::Custom {
            caption: rgb(0x12, 0x1e, 0x04),
            name: frog_name,
            section: frog_title,
        },
        knobs: Knobs::Custom(toad_eye),
        windows: Windows::Custom(band_frame),
        button: Some(wet_black),
        lcd_text: rgb(0xc8, 0xf4, 0x4c),
        lcd_muted: rgb(0x98, 0xc4, 0x48),
        button_text: rgb(0xe8, 0xff, 0xb0),
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0x98, 0x20, 0x00), style)
}

/// Dimpled skin, black bands wrapping the free end and a foot with three round toes.
fn frog_skin(c: &mut DisplayList, _: &Theme, r: Rect) {
    let folded = r.height() < 60.0;
    let h = r.height();
    let x = r.x1;
    let mut pores = BezPath::new();
    let mut lights = BezPath::new();
    for (i, at) in crate::skin_paint::scatter(r, (r.area() / 320.0) as u32, 71)
        .into_iter()
        .enumerate()
    {
        let size = 0.8 + f64::from(i as u32 % 4) * 0.45;
        pores.extend(Circle::new(at, size).path_elements(0.2));
        lights.move_to(at + Vec2::new(-size * 0.6, size));
        lights.line_to(at + Vec2::new(size * 0.6, size));
    }
    c.fill_with(pores, with_alpha(rgb(0x2c, 0x60, 0x00), 0.16));
    c.stroke(
        &lights.into(),
        &round_stroke(0.7),
        &solid(with_alpha(Color::WHITE, 0.3)),
    );
    // Two bands, ragged as a frog's, at the free end (more of them on a folded panel).
    let mut bands = BezPath::new();
    let at: &[(f64, f64)] = if folded {
        &[(30.0, 24.0), (96.0, 16.0), (150.0, 9.0), (420.0, 8.0)]
    } else {
        &[(2.0, 22.0)]
    };
    for &(dx, wide) in at {
        let x0 = x - dx - wide;
        bands.move_to(pt(x0 + 12.0, 0.0));
        bands.curve_to(
            pt(x0 - 6.0, h * 0.3),
            pt(x0 + 12.0, h * 0.62),
            pt(x0 - 4.0, h),
        );
        bands.line_to(pt(x0 + wide, h));
        bands.curve_to(
            pt(x0 + wide + 14.0, h * 0.66),
            pt(x0 + wide - 6.0, h * 0.34),
            pt(x0 + wide + 12.0, 0.0),
        );
        bands.close_path();
    }
    let bands: crate::canvas::Geom = bands.into();
    c.stroke(&bands, &Stroke::new(5.0), &solid(rgb(0xff, 0x8c, 0x1c)));
    c.fill(&bands, &solid(BAND));
    if folded {
        return;
    }
    // A webbed hand holding on to the edge: four toes with round pads.
    let palm = pt(x + 2.0, h * 0.54);
    let tips = [(27.0, -27.0), (38.0, -10.0), (37.0, 9.0), (25.0, 25.0)]
        .map(|(dx, dy)| pt(x - dx, h * 0.54 + dy));
    let mut web = BezPath::new();
    web.move_to(palm);
    web.line_to(tips[0].lerp(palm, 0.3));
    for pair in tips.windows(2) {
        let hollow = pair[0].midpoint(pair[1]).lerp(palm, 0.45);
        web.quad_to(hollow, pair[1].lerp(palm, 0.3));
    }
    web.close_path();
    let mut toes = BezPath::new();
    let mut pads = BezPath::new();
    let mut shine = BezPath::new();
    for tip in tips {
        toes.move_to(palm);
        toes.line_to(tip);
        pads.extend(Circle::new(tip, 5.4).path_elements(0.1));
        shine.extend(Circle::new(tip - Vec2::new(1.6, 1.8), 1.4).path_elements(0.1));
    }
    let toes: crate::canvas::Geom = toes.into();
    c.stroke(&toes, &round_stroke(7.4), &solid(BAND));
    c.stroke(&pads.clone().into(), &Stroke::new(2.4), &solid(BAND));
    c.fill_with(web, rgb(0xd8, 0x3c, 0x08));
    c.stroke(&toes, &round_stroke(4.8), &solid(TOE));
    c.fill_with(pads, TOE);
    c.fill_with(Circle::new(palm, 11.0), TOE);
    c.fill_with(shine, rgb(0xff, 0xd8, 0xa8));
}

/// A black ear with lime spots.
fn banded_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, BAND);
    let mut spots = BezPath::new();
    for (i, at) in crate::skin_paint::scatter(r.inset(-2.0), (r.height() / 9.0) as u32, 3)
        .into_iter()
        .enumerate()
    {
        spots.extend(Circle::new(at, 1.0 + f64::from(i as u32 % 3)).path_elements(0.2));
    }
    c.fill_with(spots, rgb(0x8c, 0xc0, 0x1c));
}

/// The name in the black of the bands.
fn frog_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut over = run;
    over.color = t.text;
    c.text(&over);
}

/// A title over a black band with an orange edge.
fn frog_title(c: &mut DisplayList, t: &Theme, s: &crate::autolayout::Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(1.0),
    );
    let y = r.y0 + 10.0;
    let mut band = BezPath::new();
    band.move_to(pt(r.x0, y - 0.6));
    band.quad_to(pt(r.x0 + r.width() * 0.2, y - 1.8), pt(r.x1, y));
    band.quad_to(pt(r.x0 + r.width() * 0.2, y + 2.4), pt(r.x0, y + 1.6));
    band.close_path();
    c.fill_with(band, BAND);
}

/// A black eye-gloss knob: a red-orange arc around it and two wet glints.
fn toad_eye(c: &mut DisplayList, t: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(center, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(3.6),
        &solid(with_alpha(BAND, 0.3)),
    );
    if let Some(arc) = value_arc(center, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(3.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(0.8, 2.6), 12.6),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(center, 12.6),
        vgrad(center.y - 12.6, center.y + 12.6, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(center, 11.4), 1.2, rgb(0x8c, 0xc0, 0x1c));
    c.fill_with(
        Circle::new(center + Vec2::new(-4.6, -4.8), 2.4),
        with_alpha(Color::WHITE, 0.55),
    );
    c.stroke(
        &Line::new(on(center, 3.0, n), on(center, 10.0, n)).into(),
        &round_stroke(2.6),
        &solid(t.knob_pointer),
    );
}

/// A window edged in black, then orange.
fn band_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.8), 6.0),
        1.4,
        rgb(0xff, 0x7a, 0x14),
    );
    c.stroke_with(RoundedRect::from_rect(r.inset(0.5), 5.0), 1.4, BAND);
}

/// A black key with a wet shine along its top.
fn wet_black(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 4.0), t.button);
    c.stroke_with(
        Line::new(pt(r.x0 + 4.0, r.y0 + 1.6), pt(r.x1 - 4.0, r.y0 + 1.6)),
        1.0,
        with_alpha(Color::WHITE, 0.3),
    );
}
