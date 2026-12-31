//! The skins of the Clipper: Hardware, Razor and Canyon.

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
pub(crate) const TYPE: &str = "atomik.clipper";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Razor => Some(razor()),
        SkinId::Canyon => Some(canyon()),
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

/// A closed polygon through `points`.
fn polygon(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(points[0]);
    for at in &points[1..] {
        p.line_to(*at);
    }
    p.close_path();
    p
}

// ---- Hardware ----

/// Safety yellow.
const SAFETY: Color = rgb(0xf8, 0xc8, 0x14);
/// Hazard black.
const BLACK: Color = rgb(0x0e, 0x0d, 0x0a);

/// Diagonal black stripes over the yellow in `r`.
fn hazard(c: &mut DisplayList, r: Rect, pitch: f64) {
    c.push_clip(&r.into());
    let mut stripes = BezPath::new();
    let mut y = r.y0 - r.width() - pitch;
    while y < r.y1 {
        stripes.extend(polygon(&[
            pt(r.x0, y),
            pt(r.x1, y + r.width()),
            pt(r.x1, y + r.width() + pitch * 0.5),
            pt(r.x0, y + pitch * 0.5),
        ]));
        y += pitch;
    }
    c.fill_with(stripes, BLACK);
    c.pop_clip();
}

/// Safety yellow with hazard edges, heavy black knobs and a warning plate.
fn hardware() -> Look {
    let mut t = skin_base(
        SAFETY,
        rgb(0xe8, 0xb0, 0x08),
        BLACK,
        rgb(0x1a, 0x16, 0x08),
        SAFETY,
    );
    t.plate = SAFETY;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.lcd = rgb(0x12, 0x10, 0x08);
    t.button = BLACK;
    t.led_off = rgb(0x5c, 0x4a, 0x0c);
    let mut style = PanelStyle {
        ears: Ears::Custom(hazard_ear),
        surface: Surface::Custom(hazard_edge),
        picture: Some(warning_plate),
        knobs: Knobs::Custom(hazard_knob),
        lettering: Lettering::Custom {
            caption: BLACK,
            name: plain_name,
            section: barred_title,
        },
        button: Some(black_block),
        windows: Windows::Custom(heavy_window),
        lcd_text: rgb(0xff, 0xd4, 0x30),
        lcd_muted: rgb(0xc4, 0xac, 0x64),
        button_text: rgb(0xff, 0xf0, 0xb4),
        ..gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, BLACK, style)
}

fn plain_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

fn barred_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, BLACK);
    let y = s.rect.y0 + 10.6;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 2.0, BLACK);
}

fn hazard_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, SAFETY);
    hazard(c, r, 22.0);
}

/// A striped band down the end of the face.
fn hazard_edge(c: &mut DisplayList, _: &Theme, r: Rect) {
    hazard(c, Rect::new(r.x1 - 18.0, r.y0, r.x1, r.y1), 18.0);
    c.fill_with(Rect::new(r.x1 - 21.0, r.y0, r.x1 - 18.0, r.y1), BLACK);
}

/// A warning triangle: a wave with its head cut flat.
fn warning_plate(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let (top, foot) = (area.y0 + 4.0, area.y1 - 4.0);
    let half = (area.width() / 2.0 - 3.0).min((foot - top) * 0.62);
    let sign = polygon(&[pt(cx, top), pt(cx + half, foot), pt(cx - half, foot)]);
    c.stroke(&sign.clone().into(), &round_stroke(6.0), &solid(BLACK));
    c.fill_with(sign, rgb(0xff, 0xe4, 0x6c));
    let h = foot - top;
    let mid = foot - h * 0.24;
    let ceil = mid - h * 0.17;
    let mut wave = BezPath::new();
    wave.move_to(pt(cx - half * 0.58, mid));
    wave.line_to(pt(cx - half * 0.34, ceil));
    wave.line_to(pt(cx - half * 0.06, ceil));
    wave.line_to(pt(cx + half * 0.12, mid + h * 0.11));
    wave.line_to(pt(cx + half * 0.38, mid + h * 0.11));
    wave.line_to(pt(cx + half * 0.58, mid));
    c.stroke(&wave.into(), &round_stroke(3.0), &solid(BLACK));
    let mut cut = BezPath::new();
    cut.move_to(pt(cx - half * 0.5, ceil - 5.0));
    cut.line_to(pt(cx + half * 0.28, ceil - 5.0));
    c.stroke(
        &cut.into(),
        &Stroke::new(2.0).with_dashes(0.0, [4.0, 3.0]),
        &solid(rgb(0xa8, 0x14, 0x08)),
    );
}

/// A thick black grip with three lobes' worth of notches and a yellow mark.
fn hazard_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.2),
        &solid(with_alpha(BLACK, 0.4)),
    );
    if let Some(arc) = value_arc(at, 17.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.0), 14.4),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(at, 14.4),
        vgrad(at.y - 14.4, at.y + 14.4, rgb(0x3c, 0x38, 0x2c), BLACK),
    );
    let mut notches = BezPath::new();
    for i in 0..6u32 {
        let a = KNOB_START + n * KNOB_SWEEP + (f64::from(i) + 0.5) * std::f64::consts::FRAC_PI_3;
        notches
            .extend(Circle::new(at + Vec2::new(a.cos(), a.sin()) * 15.4, 2.9).path_elements(0.1));
    }
    c.fill_with(notches, rgb(0xec, 0xb8, 0x0e));
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 11.6, n)).into(),
        &round_stroke(3.4),
        &solid(rgb(0xff, 0xd4, 0x30)),
    );
}

fn black_block(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r, t.button);
    c.stroke_with(r.inset(-2.0), 0.8, rgb(0xf8, 0xc8, 0x14));
}

fn heavy_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r.inset(-0.6), 3.2, BLACK);
}

// ---- Razor ----

/// Gunmetal printing.
const GUN: Color = rgb(0x0c, 0x14, 0x1e);
/// The one red line along the cut.
const BLOOD: Color = rgb(0xa8, 0x0c, 0x1c);

/// Cold brushed steel split by one clean cut, a wave with its crest sliced off and knobs with a
/// flat side.
fn razor() -> Look {
    let top = rgb(0xd4, 0xdc, 0xe4);
    let mut t = skin_base(
        top,
        rgb(0x9a, 0xa8, 0xb6),
        GUN,
        rgb(0x16, 0x1e, 0x2a),
        rgb(0x3c, 0x48, 0x56),
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.warning = rgb(0x46, 0x22, 0x00);
    t.section_line = GUN.with_alpha(0.8);
    t.lcd = rgb(0x08, 0x10, 0x1a);
    t.button = rgb(0x1c, 0x28, 0x36);
    t.led_off = rgb(0x54, 0x68, 0x7c);
    let mut style = PanelStyle {
        ears: Ears::Custom(bevel_ear),
        surface: Surface::Custom(one_cut),
        picture: Some(sliced_wave),
        knobs: Knobs::Custom(flat_cut_knob),
        lettering: Lettering::Custom {
            caption: GUN,
            name: razor_name,
            section: hairline_title,
        },
        button: Some(blade_key),
        windows: Windows::Custom(double_line),
        lcd_text: rgb(0xa4, 0xdc, 0xff),
        lcd_muted: rgb(0x88, 0xa4, 0xbc),
        button_text: rgb(0xee, 0xf6, 0xff),
        ..gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, BLOOD, style)
}

fn razor_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, with_alpha(Color::WHITE, 0.9));
}

/// A title on a blade-thin line that tapers to a point.
fn hairline_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, GUN);
    let y = s.rect.y0 + 10.0;
    c.fill_with(
        polygon(&[
            pt(s.rect.x0, y - 0.8),
            pt(s.rect.x1, y - 0.8),
            pt(s.rect.x1 - 8.0, y + 2.0),
            pt(s.rect.x0, y + 2.0),
        ]),
        GUN,
    );
}

/// Ground steel with its bevel.
fn bevel_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [
                rgb(0x5c, 0x68, 0x76),
                rgb(0xe8, 0xf0, 0xf8),
                rgb(0x2c, 0x36, 0x44),
            ],
        ),
    );
}

/// Upright brushing and the cut: the steel below it has slid and catches the light.
fn one_cut(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let mut lines = BezPath::new();
    let mut x = r.x0 + 1.0;
    let mut i = 0u32;
    while x < r.x1 {
        let y = r.y0 + f64::from((i * 41 + 3) % 67) / 67.0 * h * 0.5;
        lines.move_to(pt(x, y));
        lines.line_to(pt(x, y + h * 0.6));
        x += 3.2;
        i += 1;
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.25)),
    );
    c.push_clip(&r.into());
    if h < 120.0 {
        c.stroke(
            &Line::new(pt(560.0, h), pt(r.x1, 0.0)).into(),
            &Stroke::new(2.0),
            &solid(GUN),
        );
        c.pop_clip();
        return;
    }
    let (a, b) = (pt(614.0, h + 4.0), pt(r.x1 + 4.0, 24.0));
    c.fill_with(
        polygon(&[a, b, pt(r.x1 + 4.0, h + 4.0)]),
        vgrad(24.0, h, rgb(0xf4, 0xf8, 0xfc), rgb(0x74, 0x84, 0x96)),
    );
    c.stroke(&Line::new(a, b).into(), &Stroke::new(4.0), &solid(GUN));
    c.stroke(
        &Line::new(a + Vec2::new(2.4, 2.4), b + Vec2::new(2.4, 2.4)).into(),
        &Stroke::new(1.4),
        &solid(Color::WHITE),
    );
    c.stroke(
        &Line::new(a + Vec2::new(-3.4, -3.4), b + Vec2::new(-3.4, -3.4)).into(),
        &Stroke::new(1.0),
        &solid(BLOOD),
    );
    c.pop_clip();
}

/// A tall wave whose crest has been sliced off and has drifted away.
fn sliced_wave(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (x0, x1) = (area.x0 + 4.0, area.x1 - 4.0);
    let w = x1 - x0;
    let cut = area.y0 + area.height() * 0.36;
    let foot = area.y1 - 6.0;
    let mut hump = BezPath::new();
    hump.move_to(pt(x0, foot));
    hump.curve_to(
        pt(x0 + w * 0.3, foot),
        pt(x0 + w * 0.3, area.y0 + 4.0),
        pt(x0 + w * 0.5, area.y0 + 4.0),
    );
    hump.curve_to(
        pt(x0 + w * 0.7, area.y0 + 4.0),
        pt(x0 + w * 0.7, foot),
        pt(x1, foot),
    );
    hump.close_path();
    c.push_clip(&Rect::new(area.x0, cut, area.x1, area.y1).into());
    c.fill_with(hump.clone(), vgrad(cut, foot, GUN, rgb(0x4c, 0x60, 0x76)));
    c.pop_clip();
    // The slice, lifted and shifted.
    c.push_transform(vello::kurbo::Affine::translate((5.0, -5.0)));
    c.push_clip(&Rect::new(x0, area.y0, x1, cut).into());
    c.fill_with(hump.clone(), rgb(0x34, 0x48, 0x5e));
    c.pop_clip();
    c.pop_transform();
    c.stroke(
        &Line::new(pt(area.x0, cut), pt(area.x1, cut)).into(),
        &Stroke::new(1.6),
        &solid(BLOOD),
    );
}

/// A polished steel button with one side cut flat: the flat shows the value.
fn flat_cut_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(GUN, 0.5)),
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    // A disc less the slice beyond a chord, the chord facing the value.
    let cut = |centre: Point| {
        let a = KNOB_START + n * KNOB_SWEEP;
        let mut p = arc_path(centre, 14.2, a + 0.72, std::f64::consts::TAU - 1.44);
        p.close_path();
        p
    };
    c.fill_with(
        cut(at + Vec2::new(1.4, 3.0)),
        with_alpha(Color::BLACK, 0.35),
    );
    let face = cut(at);
    c.fill_with(
        face.clone(),
        vgrad(
            at.y - 14.2,
            at.y + 14.2,
            rgb(0x5c, 0x6c, 0x7e),
            rgb(0x0c, 0x14, 0x1e),
        ),
    );
    c.stroke_with(face, 1.2, rgb(0xe8, 0xf4, 0xff));
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 10.4, n)).into(),
        &round_stroke(2.2),
        &solid(Color::WHITE),
    );
}

fn blade_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let cut = (r.height() * 0.5).min(10.0);
    c.fill_with(
        polygon(&[
            pt(r.x0, r.y0),
            pt(r.x1, r.y0),
            pt(r.x1 - cut, r.y1),
            pt(r.x0, r.y1),
        ]),
        t.button,
    );
    c.stroke_with(
        Line::new(pt(r.x1 + 2.0, r.y0), pt(r.x1 - cut + 2.0, r.y1)),
        1.2,
        GUN,
    );
}

fn double_line(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r, 1.4, GUN);
    c.stroke_with(r.inset(2.6), 0.6, GUN);
}

// ---- Canyon ----

/// Sunset orange.
const SUNSET: Color = rgb(0xff, 0x9c, 0x44);
/// Sand-pale lettering.
const DUNE: Color = rgb(0xff, 0xf0, 0xdc);

/// Flat-topped mesas under an orange sun on a plum evening; knobs banded like rock.
fn canyon() -> Look {
    let top = rgb(0x52, 0x1a, 0x46);
    let mut t = skin_base(
        top,
        rgb(0x34, 0x10, 0x34),
        DUNE,
        rgb(0xf4, 0xd4, 0xc4),
        rgb(0x20, 0x08, 0x1e),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.section_line = SUNSET.with_alpha(0.85);
    t.screw_light = rgb(0xf8, 0xc0, 0x94);
    t.screw_dark = rgb(0x74, 0x34, 0x34);
    t.lcd = rgb(0x1c, 0x06, 0x18);
    t.button = rgb(0x28, 0x0a, 0x24);
    t.led_off = rgb(0x84, 0x38, 0x30);
    t.on_accent = rgb(0x2c, 0x0c, 0x08);
    let mut style = PanelStyle {
        ears: Ears::Custom(strata_ear),
        surface: Surface::Custom(mesas),
        picture: Some(butte),
        knobs: Knobs::Custom(strata_knob),
        lettering: Lettering::Custom {
            caption: SUNSET,
            name: dusk_name,
            section: horizon_title,
        },
        button: Some(rock_key),
        windows: Windows::Custom(sunset_window),
        lcd_text: rgb(0xff, 0xb4, 0x6c),
        lcd_muted: rgb(0xd0, 0x90, 0xa8),
        button_text: DUNE,
        ..gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, SUNSET, style)
}

fn dusk_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xb4, 0x38, 0x14));
}

/// A title over a flat ridge line with a mesa at its end.
fn horizon_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, DUNE);
    let y = s.rect.y0 + 10.0;
    let x = s.rect.x1;
    let mut ridge = BezPath::new();
    ridge.move_to(pt(s.rect.x0, y));
    ridge.line_to(pt(x - 20.0, y));
    ridge.line_to(pt(x - 16.0, y - 5.0));
    ridge.line_to(pt(x - 7.0, y - 5.0));
    ridge.line_to(pt(x - 3.0, y));
    ridge.line_to(pt(x, y));
    c.stroke(&ridge.into(), &Stroke::new(1.5), &solid(SUNSET));
}

/// Layers of rock.
fn strata_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    let inks = [
        rgb(0x8c, 0x30, 0x20),
        rgb(0xc4, 0x60, 0x2c),
        rgb(0x54, 0x18, 0x2c),
        rgb(0xe0, 0x8c, 0x48),
        rgb(0x6c, 0x20, 0x34),
    ];
    let mut y = r.y0;
    let mut i = 0usize;
    while y < r.y1 {
        let tall = [15.0, 7.0, 21.0, 5.0, 12.0][i % 5];
        c.fill_with(Rect::new(r.x0, y, r.x1, (y + tall).min(r.y1)), inks[i % 5]);
        y += tall;
        i += 1;
    }
}

/// One flat-topped mesa on the ground line `foot`, from `x0` to `x1`.
fn mesa(p: &mut BezPath, x0: f64, x1: f64, top: f64, foot: f64) {
    let w = x1 - x0;
    let h = foot - top;
    p.move_to(pt(x0, foot));
    p.line_to(pt(x0 + w * 0.14, foot - h * 0.3));
    p.line_to(pt(x0 + w * 0.2, top + h * 0.05));
    p.line_to(pt(x0 + w * 0.26, top));
    p.line_to(pt(x0 + w * 0.74, top));
    p.line_to(pt(x0 + w * 0.8, top + h * 0.22));
    p.line_to(pt(x0 + w * 0.84, foot - h * 0.3));
    p.line_to(pt(x1, foot));
    p.close_path();
}

/// The ranges along the empty foot of the panel, and faint strata in the sky.
fn mesas(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let mut bands = BezPath::new();
    let mut y = r.y0 + 16.0;
    while y < r.y1 {
        bands.move_to(pt(r.x0, y));
        bands.curve_to(pt(240.0, y - 5.0), pt(480.0, y + 6.0), pt(r.x1, y - 2.0));
        y += 34.0;
    }
    c.stroke(
        &bands.into(),
        &Stroke::new(3.0),
        &solid(with_alpha(SUNSET, 0.06)),
    );
    if h < 150.0 {
        return;
    }
    let mut far = BezPath::new();
    mesa(&mut far, 604.0, 690.0, h - 62.0, h);
    mesa(&mut far, 682.0, 756.0, h - 82.0, h);
    c.push_clip(&r.into());
    c.fill_with(
        far,
        vgrad(h - 82.0, h, rgb(0xd8, 0x60, 0x34), rgb(0x7c, 0x24, 0x34)),
    );
    let mut near = BezPath::new();
    mesa(&mut near, 640.0, 724.0, h - 40.0, h);
    mesa(&mut near, 716.0, 790.0, h - 30.0, h);
    mesa(&mut near, 500.0, 648.0, h - 13.0, h);
    c.fill_with(near, rgb(0x20, 0x06, 0x1c));
    c.pop_clip();
}

/// A great butte against the setting sun.
fn butte(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (x0, x1, y0, y1) = (area.x0, area.x1, area.y0, area.y1);
    let h = area.height();
    let cx = area.center().x;
    c.fill_with(
        Circle::new(pt(cx + 10.0, y0 + h * 0.4), (h * 0.34).min(27.0)),
        vgrad(
            y0,
            y0 + h * 0.75,
            rgb(0xff, 0xe0, 0x74),
            rgb(0xf8, 0x54, 0x34),
        ),
    );
    let mut far = BezPath::new();
    mesa(&mut far, x0 - 8.0, x0 + 34.0, y0 + h * 0.56, y1);
    mesa(&mut far, x1 - 30.0, x1 + 8.0, y0 + h * 0.64, y1);
    c.fill_with(far, rgb(0xa4, 0x38, 0x3c));
    let mut near = BezPath::new();
    mesa(&mut near, x0 + 2.0, x1 - 4.0, y0 + h * 0.46, y1 - 8.0);
    c.fill_with(near, rgb(0x2c, 0x0a, 0x24));
    let mut ledges = BezPath::new();
    for (f, inset) in [(0.6, 20.0), (0.72, 15.0)] {
        ledges.move_to(pt(x0 + inset, y0 + h * f));
        ledges.line_to(pt(x1 - inset - 3.0, y0 + h * f));
    }
    c.stroke(
        &ledges.into(),
        &Stroke::new(1.2),
        &solid(with_alpha(SUNSET, 0.7)),
    );
    c.fill_with(Rect::new(x0, y1 - 8.0, x1, y1), rgb(0x2c, 0x0a, 0x24));
}

/// A rounded stone cut through its layers, with a pale pointer.
fn strata_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.2, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.2),
        &solid(with_alpha(DUNE, 0.3)),
    );
    if let Some(arc) = value_arc(at, 17.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.0), 14.2),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 14.2),
        vgrad(
            at.y - 14.2,
            at.y + 14.2,
            rgb(0xf4, 0x8c, 0x48),
            rgb(0x8c, 0x2c, 0x34),
        ),
    );
    let mut bands = BezPath::new();
    for (dy, half) in [(-7.0, 11.8), (1.0, 13.6), (8.0, 11.0)] {
        bands.move_to(at + Vec2::new(-half, dy));
        bands.quad_to(at + Vec2::new(0.0, dy + 2.4), at + Vec2::new(half, dy));
    }
    c.stroke(
        &bands.into(),
        &Stroke::new(2.0),
        &solid(rgb(0x5c, 0x18, 0x34)),
    );
    c.fill_with(Circle::new(at, 7.4), rgb(0x3c, 0x10, 0x2c));
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 12.0, n)).into(),
        &round_stroke(2.8),
        &solid(DUNE),
    );
}

fn rock_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 4.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 1.2, rgb(0xc4, 0x60, 0x2c));
}

fn sunset_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r, 4.0),
        2.0,
        vgrad(r.y0, r.y1, rgb(0xff, 0xc4, 0x60), rgb(0x9c, 0x2c, 0x44)),
    );
}
