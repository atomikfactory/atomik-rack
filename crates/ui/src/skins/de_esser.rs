//! The skins of the De-esser: Hardware, Silk and Serpent.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, gear_style, gear_tokens,
    light_tokens, rgb, skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.de-esser";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Silk => Some(silk()),
        SkinId::Serpent => Some(serpent()),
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

/// A horizontal gradient from `x0` to `x1`.
fn across<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

/// The name over an offset print of `ink`.
fn shadowed(c: &mut DisplayList, run: TextRun, ink: Color) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.9, 1.2);
    under.color = ink;
    // A long name set small on one unit reads better without it.
    if run.size >= 12.0 {
        c.text(&under);
    }
    c.text(&run);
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

// ---- Hardware ----

/// Lilac printing.
const LILAC: Color = rgb(0x7a, 0x58, 0xb8);
/// Deep plum lettering.
const PLUM: Color = rgb(0x26, 0x10, 0x40);

/// Pearl white printed in lilac, a perforated microphone mesh at the end and pearl knobs.
fn hardware() -> Look {
    let top = rgb(0xf8, 0xf6, 0xfc);
    let mut t = skin_base(
        top,
        rgb(0xde, 0xd8, 0xee),
        PLUM,
        rgb(0x34, 0x1e, 0x54),
        rgb(0xa8, 0x94, 0xcc),
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_dark = rgb(0x6c, 0x58, 0x94);
    t.lcd = rgb(0x24, 0x14, 0x3c);
    t.button = rgb(0x46, 0x30, 0x6c);
    t.led_off = rgb(0x8c, 0x74, 0xb4);
    let style = PanelStyle {
        ears: Ears::Custom(lilac_ear),
        surface: Surface::Custom(pearl),
        knobs: Knobs::Custom(pearl_knob),
        lettering: Lettering::Custom {
            caption: rgb(0x5a, 0x34, 0x98),
            name: pearl_name,
            section: lilac_title,
        },
        button: Some(lilac_key),
        lcd_text: rgb(0xe8, 0xd4, 0xff),
        lcd_muted: rgb(0xb8, 0x9c, 0xe0),
        button_text: rgb(0xfa, 0xf6, 0xff),
        ..gear_style()
    };
    Look::new(t, rgb(0x5c, 0x2c, 0xa4), style)
}

fn pearl_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xc4, 0xb0, 0xec));
}

fn lilac_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, PLUM);
    let y = s.rect.y0 + 9.6;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.8, LILAC);
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 2.6), pt(s.rect.x1, y + 2.6)),
        0.6,
        LILAC,
    );
}

/// Anodised lilac.
fn lilac_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [
                rgb(0x9c, 0x84, 0xc8),
                rgb(0xd8, 0xc8, 0xf4),
                rgb(0x84, 0x6c, 0xb0),
            ],
        ),
    );
}

/// A sheen of pearl, a bundle of lilac pinstripes and a round mesh of perforations at the end.
fn pearl(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    c.push_clip(&r.into());
    for (x, wide, ink) in [
        (150.0, 130.0, rgb(0xff, 0xc4, 0xe4)),
        (420.0, 160.0, rgb(0xc4, 0xe0, 0xff)),
    ] {
        c.fill_with(
            Rect::new(x, r.y0, x + wide, h),
            across(
                x,
                x + wide,
                [
                    with_alpha(ink, 0.0),
                    with_alpha(ink, 0.2),
                    with_alpha(ink, 0.0),
                ],
            ),
        );
    }
    let mut lines = BezPath::new();
    for i in 0..5u32 {
        let x = 640.0 + 5.0 * f64::from(i);
        lines.move_to(pt(x, -2.0));
        lines.curve_to(
            pt(x + 34.0, h * 0.3),
            pt(x - 26.0, h * 0.7),
            pt(x + 8.0, h + 2.0),
        );
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(1.3),
        &solid(with_alpha(LILAC, 0.75)),
    );
    // The mesh: holes in a disc, smaller towards its rim.
    let at = pt(708.0, h / 2.0);
    let big = (h * 0.42).min(31.0);
    c.fill_with(Circle::new(at, big + 4.0), with_alpha(Color::WHITE, 0.8));
    c.stroke_with(Circle::new(at, big + 4.0), 1.6, LILAC);
    let step = big / 4.4;
    let mut holes = BezPath::new();
    for row in -5..=5 {
        for col in -5..=5 {
            let shift = if (row & 1) == 0 { 0.0 } else { 0.5 };
            let p = Vec2::new((f64::from(col) + shift) * step, f64::from(row) * step * 0.9);
            let d = p.hypot() / big;
            if d < 0.95 {
                holes.extend(Circle::new(at + p, step * 0.36 * (1.0 - 0.4 * d)).path_elements(0.2));
            }
        }
    }
    c.fill_with(holes, rgb(0x46, 0x2c, 0x74));
    c.pop_clip();
}

/// A pearl dome in a lilac collar.
fn pearl_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.2, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.4),
        &solid(with_alpha(LILAC, 0.28)),
    );
    if let Some(arc) = value_arc(at, 17.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 3.0), 13.8),
        with_alpha(rgb(0x50, 0x34, 0x80), 0.4),
    );
    c.fill_with(
        Circle::new(at, 13.8),
        vgrad(
            at.y - 13.8,
            at.y + 13.8,
            rgb(0xc8, 0xb4, 0xf0),
            rgb(0x64, 0x48, 0x9c),
        ),
    );
    c.fill_with(
        Circle::new(at, 11.0),
        across(
            at.x - 11.0,
            at.x + 11.0,
            [
                rgb(0xff, 0xf0, 0xf8),
                rgb(0xff, 0xff, 0xff),
                rgb(0xd4, 0xe4, 0xfc),
            ],
        ),
    );
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 10.4, n)).into(),
        &round_stroke(2.6),
        &solid(PLUM),
    );
}

fn lilac_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r + Vec2::new(0.0, 1.6), 6.0), LILAC);
    c.fill_with(RoundedRect::from_rect(r, 6.0), t.button);
}

// ---- Silk ----

/// The dark brown printed on satin.
const COCOA: Color = rgb(0x2c, 0x18, 0x06);
/// Deep gold.
const GOLD: Color = rgb(0x8c, 0x64, 0x1c);

/// Folds of champagne satin, gathered at the end, with satin-covered buttons for knobs.
fn silk() -> Look {
    let top = rgb(0xf2, 0xe0, 0xbc);
    let mut t = skin_base(
        top,
        rgb(0xdc, 0xc0, 0x90),
        COCOA,
        rgb(0x34, 0x1e, 0x08),
        rgb(0xa8, 0x88, 0x54),
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xff, 0xf0, 0xc8);
    t.screw_dark = rgb(0x8c, 0x68, 0x28);
    t.lcd = rgb(0x2c, 0x1a, 0x0a);
    t.button = rgb(0x4c, 0x30, 0x10);
    t.led_off = rgb(0x9c, 0x74, 0x3c);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(cord_ear),
        surface: Surface::Custom(satin),
        knobs: Knobs::Custom(satin_button),
        lettering: Lettering::Custom {
            caption: rgb(0x5c, 0x3c, 0x08),
            name: satin_name,
            section: thread_title,
        },
        button: Some(gold_edged_key),
        windows: Windows::Custom(gold_window),
        lcd_text: rgb(0xff, 0xe4, 0xac),
        lcd_muted: rgb(0xc8, 0xac, 0x78),
        button_text: rgb(0xfc, 0xf0, 0xd4),
        ..gear_style()
    };
    Look::new(t, rgb(0x74, 0x4c, 0x08), style)
}

fn satin_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xff, 0xf8, 0xe4));
}

/// A title over a twisted gold thread.
fn thread_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, COCOA);
    let y = s.rect.y0 + 10.6;
    let mut twist = BezPath::new();
    let mut x = s.rect.x0;
    while x + 5.0 <= s.rect.x1 {
        twist.move_to(pt(x, y + 1.4));
        twist.line_to(pt(x + 5.0, y - 1.4));
        x += 4.0;
    }
    c.stroke(&twist.into(), &round_stroke(1.6), &solid(GOLD));
}

/// A twisted gold cord.
fn cord_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [
                rgb(0x8c, 0x68, 0x28),
                rgb(0xf8, 0xe0, 0x9c),
                rgb(0x74, 0x50, 0x14),
            ],
        ),
    );
    let mut twist = BezPath::new();
    let mut y = r.y0 - 8.0;
    while y < r.y1 {
        twist.move_to(pt(r.x0, y + 10.0));
        twist.quad_to(pt(r.center().x, y + 8.0), pt(r.x1, y));
        y += 8.0;
    }
    c.stroke(
        &twist.into(),
        &Stroke::new(2.4),
        &solid(with_alpha(rgb(0x54, 0x34, 0x04), 0.55)),
    );
}

/// One fold running from the top to the foot between two edges.
fn fold(x: f64, wide: f64, sway: f64, h: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(pt(x, 0.0));
    p.curve_to(
        pt(x + sway, h * 0.35),
        pt(x - sway, h * 0.65),
        pt(x + sway * 0.4, h),
    );
    p.line_to(pt(x + wide - sway * 0.2, h));
    p.curve_to(
        pt(x + wide - sway * 1.4, h * 0.65),
        pt(x + wide + sway * 0.6, h * 0.35),
        pt(x + wide * 0.5, 0.0),
    );
    p.close_path();
    p
}

/// Soft broad folds over the whole cloth and tight deep ones where it is gathered at the end.
fn satin(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    c.push_clip(&r.into());
    let (mut lit, mut dim) = (BezPath::new(), BezPath::new());
    let mut x = r.x0 - 20.0;
    while x < 620.0 {
        lit.extend(fold(x, 48.0, 34.0, h));
        dim.extend(fold(x + 54.0, 26.0, 34.0, h));
        x += 108.0;
    }
    c.fill_with(lit, with_alpha(Color::WHITE, 0.3));
    c.fill_with(dim, with_alpha(rgb(0x9c, 0x74, 0x34), 0.13));
    let (mut deep, mut shine, mut edge) = (BezPath::new(), BezPath::new(), BezPath::new());
    for i in 0..5u32 {
        let x = 636.0 + 24.0 * f64::from(i);
        let sway = 30.0 - 3.0 * f64::from(i);
        deep.extend(fold(x, 17.0, sway, h));
        shine.extend(fold(x + 12.0, 10.0, sway, h));
        edge.move_to(pt(x, 0.0));
        edge.curve_to(
            pt(x + sway, h * 0.35),
            pt(x - sway, h * 0.65),
            pt(x + sway * 0.4, h),
        );
    }
    c.fill_with(deep, with_alpha(rgb(0x8c, 0x60, 0x20), 0.62));
    c.fill_with(shine, with_alpha(rgb(0xff, 0xfb, 0xec), 0.95));
    c.stroke(
        &edge.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(rgb(0x6c, 0x46, 0x10), 0.55)),
    );
    c.pop_clip();
}

/// A button covered in satin, set in a gold ring.
fn satin_button(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.2), 14.2),
        with_alpha(rgb(0x5c, 0x3c, 0x0c), 0.4),
    );
    c.fill_with(
        Circle::new(at, 14.2),
        vgrad(
            at.y - 14.2,
            at.y + 14.2,
            rgb(0xfc, 0xe8, 0xac),
            rgb(0x84, 0x5c, 0x18),
        ),
    );
    c.fill_with(
        Circle::new(at, 11.6),
        vgrad(
            at.y - 11.6,
            at.y + 11.6,
            rgb(0xff, 0xf8, 0xe8),
            rgb(0xcc, 0xa8, 0x6c),
        ),
    );
    c.stroke(
        &arc_path(at, 7.4, 1.1 * std::f64::consts::PI, 1.4).into(),
        &round_stroke(3.0),
        &solid(with_alpha(Color::WHITE, 0.8)),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 11.0, n)).into(),
        &round_stroke(2.6),
        &solid(COCOA),
    );
}

fn gold_edged_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = (r.height() * 0.5).min(10.0);
    c.fill_with(RoundedRect::from_rect(r, round), t.button);
    c.stroke_with(RoundedRect::from_rect(r, round), 1.4, rgb(0xd8, 0xb0, 0x60));
}

fn gold_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r, 9.0),
        2.2,
        vgrad(r.y0, r.y1, rgb(0xfc, 0xe8, 0xac), rgb(0x84, 0x5c, 0x18)),
    );
}

// ---- Serpent ----

/// The gold of the eye.
const AMBER: Color = rgb(0xff, 0xcc, 0x3c);
/// The bright edge of a scale.
const JADE: Color = rgb(0x4c, 0xe0, 0x98);

/// Emerald scales, a coiled serpent's head with its gold eye at the end, and slit-eyed knobs.
fn serpent() -> Look {
    let top = rgb(0x0c, 0x42, 0x30);
    let mut t = skin_base(
        top,
        rgb(0x04, 0x22, 0x18),
        rgb(0xec, 0xff, 0xf2),
        rgb(0xcc, 0xee, 0xd8),
        rgb(0x03, 0x16, 0x0e),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.screw_light = rgb(0xfc, 0xe0, 0x8c);
    t.screw_dark = rgb(0x70, 0x50, 0x10);
    t.lcd = rgb(0x02, 0x12, 0x0a);
    t.button = rgb(0x04, 0x24, 0x18);
    t.led_off = rgb(0x1c, 0x5c, 0x40);
    t.on_accent = rgb(0x04, 0x20, 0x14);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(scale_ear),
        surface: Surface::Custom(scales),
        knobs: Knobs::Custom(eye_knob),
        lettering: Lettering::Custom {
            caption: AMBER,
            name: fang_name,
            section: serpent_title,
        },
        button: Some(scale_key),
        windows: Windows::Custom(jade_window),
        lcd_text: AMBER,
        lcd_muted: rgb(0x6c, 0xc8, 0x98),
        button_text: rgb(0xec, 0xff, 0xf2),
        ..gear_style()
    };
    Look::new(t, AMBER, style)
}

fn fang_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x8c, 0x68, 0x0c));
}

/// A title over a sinuous line.
fn serpent_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, AMBER);
    let y = s.rect.y0 + 11.0;
    let mut wave = BezPath::new();
    wave.move_to(pt(s.rect.x0, y));
    let mut x = s.rect.x0;
    let mut up = true;
    while x < s.rect.x1 {
        let next = (x + 14.0).min(s.rect.x1);
        wave.quad_to(
            pt((x + next) / 2.0, y + if up { -2.6 } else { 2.6 }),
            pt(next, y),
        );
        x = next;
        up = !up;
    }
    c.stroke(&wave.into(), &round_stroke(1.4), &solid(JADE));
}

/// The lower edge of a scale of half-width `w` hanging from `at`.
fn scale(p: &mut BezPath, at: Point, w: f64) {
    p.move_to(at + Vec2::new(-w, 0.0));
    p.curve_to(
        at + Vec2::new(-w, w * 0.9),
        at + Vec2::new(-w * 0.35, w * 1.25),
        at + Vec2::new(0.0, w * 1.35),
    );
    p.curve_to(
        at + Vec2::new(w * 0.35, w * 1.25),
        at + Vec2::new(w, w * 0.9),
        at + Vec2::new(w, 0.0),
    );
}

/// A column of large scales.
fn scale_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut p = BezPath::new();
    let mut y = r.y0;
    while y < r.y1 {
        scale(&mut p, pt(r.center().x, y), 8.0);
        y += 9.0;
    }
    c.stroke(&p.into(), &Stroke::new(1.3), &solid(with_alpha(JADE, 0.55)));
}

/// Rows of faint scales over the body and the serpent's neck and head at the end.
fn scales(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    c.push_clip(&r.into());
    let mut p = BezPath::new();
    let mut y = r.y0 - 6.0;
    let mut row = 0u32;
    while y < r.y1 {
        let mut x = r.x0 + if row.is_multiple_of(2) { 0.0 } else { 8.0 };
        while x < r.x1 + 8.0 {
            scale(&mut p, pt(x, y), 8.0);
            x += 16.0;
        }
        y += 9.0;
        row += 1;
    }
    c.stroke(&p.into(), &Stroke::new(0.9), &solid(with_alpha(JADE, 0.11)));
    // The neck comes up from the foot and bends to a head looking left.
    let k = h / 76.0;
    let y = |v: f64| v * k;
    let mut neck = BezPath::new();
    neck.move_to(pt(752.0, h + 10.0));
    neck.curve_to(pt(760.0, y(20.0)), pt(720.0, y(6.0)), pt(690.0, y(28.0)));
    let neck: crate::canvas::Geom = neck.into();
    c.stroke(
        &neck,
        &Stroke::new(30.0 * k.min(1.2)),
        &solid(rgb(0x6c, 0xf0, 0xac)),
    );
    c.stroke(
        &neck,
        &Stroke::new(27.0 * k.min(1.2)),
        &solid(rgb(0x10, 0x84, 0x56)),
    );
    c.stroke(
        &neck,
        &Stroke::new(16.0 * k.min(1.2)).with_dashes(0.0, [1.4, 5.0]),
        &solid(rgb(0x04, 0x34, 0x22)),
    );
    let mut head = BezPath::new();
    head.move_to(pt(712.0, y(14.0)));
    head.curve_to(pt(690.0, y(12.0)), pt(668.0, y(22.0)), pt(648.0, y(36.0)));
    head.curve_to(pt(652.0, y(44.0)), pt(670.0, y(46.0)), pt(684.0, y(47.0)));
    head.curve_to(pt(696.0, y(52.0)), pt(712.0, y(46.0)), pt(716.0, y(34.0)));
    head.close_path();
    c.fill_with(
        head.clone(),
        vgrad(
            y(14.0),
            y(50.0),
            rgb(0x38, 0xc4, 0x80),
            rgb(0x08, 0x54, 0x38),
        ),
    );
    c.stroke_with(head, 1.0, rgb(0x02, 0x18, 0x0e));
    let mut face = BezPath::new();
    face.move_to(pt(650.0, y(38.0)));
    face.quad_to(pt(674.0, y(42.0)), pt(698.0, y(40.0)));
    // The forked tongue.
    c.stroke(
        &face.into(),
        &Stroke::new(1.2),
        &solid(rgb(0x02, 0x18, 0x0e)),
    );
    let mut tongue = BezPath::new();
    tongue.move_to(pt(650.0, y(39.0)));
    tongue.quad_to(pt(644.0, y(45.0)), pt(639.0, y(44.0)));
    tongue.move_to(pt(639.0, y(44.0)));
    tongue.line_to(pt(634.0, y(40.0)));
    tongue.move_to(pt(639.0, y(44.0)));
    tongue.line_to(pt(635.0, y(49.0)));
    c.stroke(
        &tongue.into(),
        &round_stroke(1.5),
        &solid(rgb(0xf0, 0x50, 0x5c)),
    );
    // The plates of the head, its brow and its nostril.
    let mut plates = BezPath::new();
    for (x, v) in [
        (696.0, 19.0),
        (708.0, 24.0),
        (701.0, 32.0),
        (711.0, 37.0),
        (698.0, 45.0),
    ] {
        scale(&mut plates, pt(x, y(v)), 4.0 * k.min(1.2));
    }
    plates.move_to(pt(670.0, y(25.0)));
    plates.quad_to(pt(684.0, y(17.0)), pt(697.0, y(27.0)));
    c.stroke(
        &plates.into(),
        &Stroke::new(1.1),
        &solid(rgb(0x02, 0x2c, 0x1a)),
    );
    c.fill_with(Circle::new(pt(656.0, y(35.0)), 1.3), rgb(0x02, 0x18, 0x0e));
    let eye = pt(684.0, y(28.0));
    c.fill_with(Circle::new(eye, 6.4 * k.min(1.3)), AMBER);
    c.fill_with(
        vello::kurbo::Ellipse::new(eye, (1.4 * k.min(1.3), 5.2 * k.min(1.3)), 0.0),
        rgb(0x0a, 0x0a, 0x02),
    );
    c.fill_with(
        Circle::new(eye + Vec2::new(-2.0, -2.2) * k.min(1.3), 1.2),
        Color::WHITE,
    );
    c.pop_clip();
}

/// A serpent's eye: a gold iris that turns, its slit the pointer.
fn eye_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.2, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.2),
        &solid(with_alpha(JADE, 0.35)),
    );
    if let Some(arc) = value_arc(at, 17.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 3.0), 14.0),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 14.0),
        vgrad(
            at.y - 14.0,
            at.y + 14.0,
            rgb(0x2c, 0xac, 0x70),
            rgb(0x04, 0x30, 0x20),
        ),
    );
    c.fill_with(
        Circle::new(at, 10.4),
        vgrad(
            at.y - 10.4,
            at.y + 10.4,
            rgb(0xff, 0xe4, 0x6c),
            rgb(0xd0, 0x84, 0x0c),
        ),
    );
    // The slit, from the middle of the eye to its rim.
    let a = KNOB_START + n * KNOB_SWEEP;
    let along = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-along.y, along.x);
    let mut slit = BezPath::new();
    slit.move_to(at - along * 2.0);
    slit.quad_to(at + along * 4.0 + side * 4.2, at + along * 10.2);
    slit.quad_to(at + along * 4.0 - side * 4.2, at - along * 2.0);
    slit.close_path();
    c.fill_with(slit, rgb(0x0c, 0x08, 0x02));
    c.fill_with(
        Circle::new(at + Vec2::new(-4.0, -4.6), 1.6),
        with_alpha(Color::WHITE, 0.9),
    );
}

fn scale_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let mut p = BezPath::new();
    let cut = (r.height() * 0.45).min(9.0);
    p.move_to(pt(r.x0, r.y0));
    p.line_to(pt(r.x1, r.y0));
    p.line_to(pt(r.x1, r.y1 - cut));
    p.quad_to(pt(r.x1, r.y1), pt(r.center().x, r.y1));
    p.quad_to(pt(r.x0, r.y1), pt(r.x0, r.y1 - cut));
    p.close_path();
    c.fill_with(p, t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.4), 3.0),
        1.0,
        rgb(0xd8, 0xac, 0x38),
    );
}

fn jade_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 8.0), 2.0, rgb(0x2c, 0xac, 0x70));
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-2.0), 9.0),
        0.8,
        rgb(0xd8, 0xac, 0x38),
    );
}
