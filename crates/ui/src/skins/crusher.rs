//! The skins of the Crusher: Hardware, Glitch and Mosaic.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.crusher";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Glitch => Some(glitch()),
        SkinId::Mosaic => Some(mosaic()),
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

// ---- Hardware: galvanised steel ----

const ZINC_INK: Color = rgb(0x0c, 0x16, 0x1c);
const RIVET_LIGHT: Color = rgb(0xf0, 0xf4, 0xf6);
const RIVET_DARK: Color = rgb(0x5c, 0x66, 0x6c);

/// Spangled galvanised sheet held by rivets, hex-nut knobs and stencilled headings.
fn hardware() -> Look {
    let top = rgb(0xc6, 0xce, 0xd0);
    let mut t = skin_base(
        top,
        rgb(0xaa, 0xb3, 0xb6),
        ZINC_INK,
        rgb(0x14, 0x20, 0x26),
        rgb(0x78, 0x82, 0x86),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = ZINC_INK.with_alpha(0.7);
    t.screw_light = RIVET_LIGHT;
    t.screw_dark = RIVET_DARK;
    t.knob_top = rgb(0x8e, 0x98, 0x9c);
    t.knob_bottom = rgb(0x42, 0x4a, 0x50);
    t.lcd = rgb(0x0e, 0x16, 0x1a);
    t.button = rgb(0x22, 0x2a, 0x30);
    t.led_off = rgb(0x5c, 0x30, 0x20);
    let mut style = PanelStyle {
        ears: Ears::Custom(angle_iron),
        surface: Surface::Custom(spangle),
        lettering: Lettering::Custom {
            caption: ZINC_INK,
            name: punched_name,
            section: stencil_title,
        },
        knobs: Knobs::Custom(hex_knob),
        windows: Windows::Custom(riveted_frame),
        button: Some(rubber_key),
        lcd_text: rgb(0xff, 0xc0, 0x3c),
        lcd_muted: rgb(0x98, 0xb0, 0xb8),
        button_text: rgb(0xee, 0xf4, 0xf6),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    Look::new(t, rgb(0x86, 0x34, 0x00), style)
}

/// Adds a domed rivet at `at`: its shadow, its head and its glint.
fn rivet(paths: &mut [BezPath; 3], at: Point) {
    for (path, offset) in paths.iter_mut().zip([0.9, 0.0, -0.9]) {
        path.move_to(at + Vec2::new(offset, offset));
        path.line_to(at + Vec2::new(offset + 0.1, offset));
    }
}

fn draw_rivets(c: &mut DisplayList, paths: [BezPath; 3]) {
    let [shade, head, glint] = paths;
    c.stroke(&shade.into(), &round_stroke(4.6), &solid(RIVET_DARK));
    c.stroke(
        &head.into(),
        &round_stroke(3.8),
        &solid(rgb(0xb8, 0xc0, 0xc4)),
    );
    c.stroke(&glint.into(), &round_stroke(1.4), &solid(RIVET_LIGHT));
}

/// The crystals of the zinc coat, and a lapped seam of rivets along top and foot.
fn spangle(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut light, mut mid, mut dark) = (BezPath::new(), BezPath::new(), BezPath::new());
    for (i, at) in crate::skin_paint::scatter(r, (r.area() / 620.0) as u32, 47)
        .into_iter()
        .enumerate()
    {
        let turn = f64::from((i as u32 * 29) % 63) / 10.0;
        let size = 7.0 + f64::from((i as u32 * 11) % 9);
        let corner = |k: f64, m: f64| {
            let a = turn + k;
            at + Vec2::new(a.cos(), a.sin()) * size * m
        };
        let shard = polygon(&[
            corner(0.0, 1.0),
            corner(1.3, 0.55),
            corner(2.6, 0.95),
            corner(4.1, 0.5),
            corner(5.2, 0.8),
        ]);
        match i % 3 {
            0 => light.extend(shard),
            1 => mid.extend(shard),
            _ => dark.extend(shard),
        }
    }
    c.fill_with(light, with_alpha(Color::WHITE, 0.2));
    c.fill_with(mid, with_alpha(Color::WHITE, 0.09));
    c.fill_with(dark, with_alpha(rgb(0x30, 0x48, 0x58), 0.07));
    let mut heads: [BezPath; 3] = Default::default();
    let mut x = r.x0 + 108.0;
    while x < r.x1 - 4.0 {
        rivet(&mut heads, pt(x, r.y1 - 5.0));
        x += 34.0;
    }
    c.stroke_with(
        Line::new(pt(r.x0 + 96.0, r.y1 - 10.0), pt(r.x1, r.y1 - 10.0)),
        1.0,
        with_alpha(RIVET_DARK, 0.55),
    );
    draw_rivets(c, heads);
}

/// A folded angle of steel riveted along its flange.
fn angle_iron(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let fold = if left { r.x0 + 4.0 } else { r.x1 - 4.0 };
    c.stroke_with(Line::new(pt(fold, r.y0), pt(fold, r.y1)), 3.0, RIVET_LIGHT);
    c.stroke_with(
        Line::new(pt(fold + 2.0, r.y0), pt(fold + 2.0, r.y1)),
        1.0,
        ZINC_INK,
    );
    let mut heads: [BezPath; 3] = Default::default();
    let mut y = r.y0 + 58.0;
    while y < r.y1 - 40.0 {
        rivet(&mut heads, pt(r.center().x, y));
        y += 19.0;
    }
    draw_rivets(c, heads);
}

fn punched_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, RIVET_LIGHT, Vec2::new(0.8, 1.1));
}

/// A heading painted through a stencil over a broken bar.
fn stencil_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, s.rect.x0, ZINC_INK);
    let y = s.rect.y0 + 10.6;
    let mut bar = BezPath::new();
    let mut x = s.rect.x0;
    while x < s.rect.x1 - 2.0 {
        bar.move_to(pt(x, y));
        bar.line_to(pt((x + 11.0).min(s.rect.x1), y));
        x += 14.0;
    }
    c.stroke(&bar.into(), &Stroke::new(2.2), &solid(ZINC_INK));
}

/// A steel hex nut that turns with the value, its slot the pointer.
fn hex_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(3.0),
        &solid(with_alpha(ZINC_INK, 0.25)),
    );
    if let Some(arc) = value_arc(at, 17.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.0), &solid(accent));
    }
    let turn = KNOB_START + n * KNOB_SWEEP;
    let nut = |center: Point, r: f64| {
        polygon(&[0, 1, 2, 3, 4, 5].map(|i| {
            let a = turn + f64::from(i) * std::f64::consts::FRAC_PI_3;
            center + Vec2::new(a.cos(), a.sin()) * r
        }))
    };
    c.fill_with(
        nut(at + Vec2::new(1.2, 2.8), 14.0),
        with_alpha(ZINC_INK, 0.35),
    );
    c.fill_with(nut(at, 14.0), t.knob_bottom);
    c.fill_with(
        nut(at, 12.2),
        vgrad(at.y - 12.0, at.y + 12.0, RIVET_LIGHT, t.knob_top),
    );
    c.fill_with(
        Circle::new(at, 8.0),
        vgrad(at.y - 8.0, at.y + 8.0, t.knob_bottom, t.knob_top),
    );
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 11.0, n)).into(),
        &round_stroke(3.2),
        &solid(Color::WHITE),
    );
}

/// A plate frame with a rivet in each corner.
fn riveted_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(1.6), 3.0), 3.4, RIVET_DARK);
    c.stroke_with(RoundedRect::from_rect(r.inset(3.0), 4.0), 0.8, RIVET_LIGHT);
    let mut heads: [BezPath; 3] = Default::default();
    for x in [r.x0 - 1.0, r.x1 + 1.0] {
        for y in [r.y0 - 1.0, r.y1 + 1.0] {
            rivet(&mut heads, pt(x, y));
        }
    }
    draw_rivets(c, heads);
}

fn rubber_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r.inset(1.8), 3.0),
        vgrad(r.y0, r.y1, RIVET_LIGHT, RIVET_DARK),
    );
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
}

// ---- Glitch ----

const CYAN: Color = rgb(0x22, 0xf4, 0xe4);
const MAGENTA: Color = rgb(0xff, 0x22, 0xa8);
const ACID: Color = rgb(0xf4, 0xf0, 0x30);

/// A broken video signal: black, torn scan lines, colours knocked out of register, square
/// everything.
fn glitch() -> Look {
    let top = rgb(0x08, 0x08, 0x0c);
    let mut t = skin_base(
        top,
        rgb(0x0e, 0x0a, 0x18),
        rgb(0xf4, 0xf8, 0xff),
        rgb(0xd4, 0xe0, 0xec),
        rgb(0x04, 0x04, 0x06),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = CYAN.with_alpha(0.7);
    t.screw_light = rgb(0xc0, 0xc8, 0xd8);
    t.screw_dark = rgb(0x38, 0x3c, 0x4c);
    t.lcd = rgb(0x02, 0x02, 0x04);
    t.button = rgb(0x14, 0x14, 0x22);
    t.led_off = rgb(0x44, 0x14, 0x3c);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(test_bars),
        surface: Surface::Custom(torn_signal),
        lettering: Lettering::Custom {
            caption: CYAN,
            name: split_name,
            section: split_title,
        },
        knobs: Knobs::Custom(block_knob),
        windows: Windows::Custom(split_window),
        button: Some(pixel_key),
        lcd_text: CYAN,
        lcd_muted: rgb(0xd8, 0x78, 0xc8),
        button_text: rgb(0xf4, 0xf8, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = CYAN;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, MAGENTA, style)
}

/// Rows of the picture that slipped sideways, faint scan lines and dead blocks.
fn torn_signal(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut scan = BezPath::new();
    let mut y = r.y0 + 1.0;
    while y < r.y1 {
        scan.move_to(pt(r.x0, y));
        scan.line_to(pt(r.x1, y));
        y += 3.0;
    }
    c.stroke(
        &scan.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(rgb(0x80, 0x90, 0xc0), 0.07)),
    );
    let h = r.height();
    let w = r.width();
    for (color, bars) in [
        (
            CYAN,
            [
                (0.02, 0.62, 0.09, 6.0),
                (0.70, 0.55, 0.30, 3.0),
                (0.50, 0.97, 0.22, 4.0),
            ],
        ),
        (
            MAGENTA,
            [
                (0.06, 0.66, 0.11, 3.0),
                (0.78, 0.60, 0.22, 9.0),
                (0.20, 0.965, 0.34, 2.0),
            ],
        ),
        (
            ACID,
            [
                (0.88, 0.80, 0.12, 2.0),
                (0.84, 0.51, 0.07, 2.0),
                (0.0, 0.70, 0.05, 2.0),
            ],
        ),
    ] {
        let mut slips = BezPath::new();
        for (x, y, wide, tall) in bars {
            let at = pt(r.x0 + w * x, r.y0 + h * y);
            slips.extend(Rect::new(at.x, at.y, at.x + w * wide, at.y + tall).path_elements(0.1));
        }
        c.fill_with(slips, with_alpha(color, 0.3));
    }
    let mut blocks = BezPath::new();
    let patch = Rect::new(r.x1 - 150.0, r.y1 - 62.0, r.x1 - 6.0, r.y1 - 8.0);
    for at in crate::skin_paint::scatter(patch, 46, 3) {
        let x = (at.x / 6.0).floor() * 6.0;
        let y = (at.y / 6.0).floor() * 6.0;
        blocks.extend(Rect::new(x, y, x + 5.0, y + 5.0).path_elements(0.1));
    }
    c.fill_with(blocks, with_alpha(CYAN, 0.2));
}

/// Stacked colour bars, shoved out of line.
fn test_bars(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let colors = [
        rgb(0xe8, 0xe8, 0xe8),
        ACID,
        CYAN,
        rgb(0x30, 0xf0, 0x40),
        MAGENTA,
        rgb(0xf0, 0x20, 0x30),
        rgb(0x20, 0x40, 0xf0),
    ];
    let h = r.height() / colors.len() as f64;
    for (i, color) in colors.into_iter().enumerate() {
        let shift = f64::from(((i as u32) * 5) % 4) * 2.4;
        let y = r.y0 + i as f64 * h;
        let (x0, x1) = if left {
            (r.x0, r.x1 - 3.0 - shift)
        } else {
            (r.x0 + 3.0 + shift, r.x1)
        };
        c.fill_with(Rect::new(x0, y, x1, y + h - 1.5), color);
    }
}

/// The text with its red and blue pulled apart.
fn split(c: &mut DisplayList, run: &TextRun, spread: f64) {
    for (dx, color) in [(-spread, MAGENTA), (spread, CYAN)] {
        let mut ghost = run.clone();
        ghost.pos += Vec2::new(dx, 0.0);
        ghost.color = color;
        c.text(&ghost);
    }
    c.text(run);
}

fn split_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    split(c, &run, 1.3);
}

/// A heading over a rule that has lost pieces and jumped a line.
fn split_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, s.rect.x0, t.text);
    let y = s.rect.y0 + 10.5;
    let w = s.rect.width();
    for (from, to, dy, color) in [
        (0.0, 0.46, 0.0, CYAN),
        (0.48, 0.62, 1.6, MAGENTA),
        (0.66, 0.90, 0.0, CYAN),
        (0.93, 1.0, -1.6, ACID),
    ] {
        c.stroke_with(
            Line::new(
                pt(s.rect.x0 + w * from, y + dy),
                pt(s.rect.x0 + w * to, y + dy),
            ),
            1.6,
            color,
        );
    }
}

/// A dial of square blocks lit up to the value round a square cap.
fn block_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (lo, hi) = (from.min(n), from.max(n));
    let (mut cold, mut lit) = (BezPath::new(), BezPath::new());
    for i in 0..=10u32 {
        let k = f64::from(i) / 10.0;
        let p = on(at, 16.4, k);
        let square = Rect::from_center_size(p, (4.0, 4.0));
        let ring = if hi - lo > 1e-4 && k >= lo - 1e-6 && k <= hi + 1e-6 {
            &mut lit
        } else {
            &mut cold
        };
        ring.extend(square.path_elements(0.1));
    }
    c.fill_with(cold, rgb(0x34, 0x34, 0x4c));
    c.fill_with(lit, accent);
    let cap = Rect::from_center_size(at, (20.0, 20.0));
    c.fill_with(cap + Vec2::new(2.2, 1.6), with_alpha(MAGENTA, 0.75));
    c.fill_with(cap - Vec2::new(2.2, 1.6), with_alpha(CYAN, 0.75));
    c.fill_with(cap, t.button);
    c.stroke_with(cap, 1.0, t.text);
    c.stroke(
        &Line::new(on(at, 0.0, n), on(at, 10.0, n)).into(),
        &Stroke::new(3.0),
        &solid(t.knob_pointer),
    );
}

/// A square frame with a cyan and a magenta copy of itself slipped off it.
fn split_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r.inset(-0.4) + Vec2::new(-1.6, -0.8), 1.2, CYAN);
    c.stroke_with(r.inset(-0.4) + Vec2::new(1.6, 0.8), 1.2, MAGENTA);
}

fn pixel_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r + Vec2::new(-2.0, -1.2), CYAN);
    c.fill_with(r + Vec2::new(2.0, 1.2), MAGENTA);
    c.fill_with(r, t.button);
}

// ---- Mosaic ----

const TERRACOTTA: Color = rgb(0xc8, 0x60, 0x38);
const CLAY: Color = rgb(0x9c, 0x44, 0x28);
const SAND: Color = rgb(0xf0, 0xd8, 0xa8);
const AZURE: Color = rgb(0x2c, 0x8c, 0xc0);
const COBALT: Color = rgb(0x10, 0x2c, 0x60);
const SKY: Color = rgb(0x8c, 0xe0, 0xf4);

/// A floor of small glazed tiles: terracotta, blue and cream in pale grout.
fn mosaic() -> Look {
    let top = rgb(0x6c, 0x2c, 0x1a);
    let mut t = skin_base(
        top,
        rgb(0x52, 0x20, 0x14),
        rgb(0xff, 0xf6, 0xe4),
        rgb(0xfa, 0xe4, 0xc8),
        SAND,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = SAND.with_alpha(0.8);
    t.screw_light = SAND;
    t.screw_dark = rgb(0x70, 0x50, 0x30);
    t.lcd = rgb(0x08, 0x18, 0x34);
    t.button = COBALT;
    t.led_off = rgb(0x5c, 0x40, 0x50);
    let mut style = PanelStyle {
        ears: Ears::Custom(tile_border),
        surface: Surface::Custom(floor),
        lettering: Lettering::Custom {
            caption: SKY,
            name: glazed_name,
            section: tile_title,
        },
        knobs: Knobs::Custom(rosette_knob),
        windows: Windows::Custom(tiled_frame),
        button: Some(glazed_tile),
        lcd_text: SKY,
        lcd_muted: rgb(0xe8, 0xb8, 0x88),
        button_text: rgb(0xff, 0xf6, 0xe4),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = SKY;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, rgb(0x5c, 0xc8, 0xec), style)
}

/// The side of a tessera and the joint beside it.
const TESSERA: f64 = 5.2;
const JOINT: f64 = 1.0;

/// Lays square tesserae of `color` along `path`: every one of them, or with `every` over 1 one
/// in that many, from the `first`.
fn lay(c: &mut DisplayList, path: &crate::canvas::Geom, color: Color, every: u32, first: u32) {
    let pitch = TESSERA + JOINT;
    let gap = pitch * f64::from(every) - TESSERA;
    let stroke = Stroke::new(TESSERA)
        .with_caps(vello::kurbo::Cap::Butt)
        .with_dashes(pitch * f64::from(first), [TESSERA, gap]);
    c.stroke(path, &stroke, &solid(color));
}

/// An old floor: small tiles in slightly different tones laid along swinging courses, a wave of
/// blue ones along the foot and a fish of them at the free end.
fn floor(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.push_clip(&r.into());
    let mut courses: [BezPath; 2] = [BezPath::new(), BezPath::new()];
    let mut row = 0u32;
    let mut y = r.y0 - 12.0;
    while y < r.y1 + 12.0 {
        let path = &mut courses[(row % 2) as usize];
        // Each course starts a little further on, so that the joints do not line up.
        let mut x = r.x0 - f64::from((row * 5) % 7);
        let swing = |x: f64| y + 9.0 * (x / 58.0).sin() + 3.0 * (x / 23.0).sin();
        path.move_to(pt(x, swing(x)));
        while x < r.x1 {
            x += 9.0;
            path.line_to(pt(x, swing(x)));
        }
        y += TESSERA + JOINT;
        row += 1;
    }
    for (k, path) in courses.into_iter().enumerate() {
        let path: crate::canvas::Geom = path.into();
        let k = k as u32;
        lay(c, &path, with_alpha(TERRACOTTA, 0.24), 1, 0);
        lay(c, &path, with_alpha(SAND, 0.07), 5, k * 2);
        lay(c, &path, with_alpha(Color::BLACK, 0.17), 7, 3 + k);
    }
    // The wave stays under the lowest labels.
    for (lift, color) in [(7.0, SAND), (1.5, AZURE)] {
        let mut wave = BezPath::new();
        let mut x = r.x0 + 96.0;
        wave.move_to(pt(x, r.y1 - lift));
        while x < r.x1 {
            x += 4.0;
            wave.line_to(pt(x, r.y1 - lift + 1.8 * (x / 17.0).sin()));
        }
        lay(c, &wave.into(), color, 1, 0);
    }
    // The fish keeps to the panel that has room for it.
    if r.height() > 100.0 {
        fish(c, pt(r.x1 - 66.0, r.y0 + 68.0));
    }
    c.pop_clip();
}

/// A fish in tesserae, swimming towards the controls: courses of cream, sky and blue that follow
/// its head, a dark outline one tile wide, and three bubbles.
fn fish(c: &mut DisplayList, at: Point) {
    let p = |x: f64, y: f64| at + Vec2::new(x, y);
    let mut body = BezPath::new();
    body.move_to(p(-52.0, 2.0));
    body.curve_to(p(-30.0, -34.0), p(8.0, -30.0), p(26.0, -5.0));
    body.line_to(p(52.0, -27.0));
    body.quad_to(p(40.0, 0.0), p(52.0, 27.0));
    body.line_to(p(26.0, 6.0));
    body.curve_to(p(8.0, 31.0), p(-30.0, 36.0), p(-52.0, 2.0));
    body.close_path();
    c.fill_with(body.clone(), COBALT);
    c.push_clip(&body.clone().into());
    // Courses as arcs about the snout.
    for i in 0..17u32 {
        let radius = 4.0 + f64::from(i) * (TESSERA + JOINT);
        let arc: crate::canvas::Geom = arc_path(p(-52.0, 2.0), radius, -1.3, 2.6).into();
        let color = [SAND, SKY, AZURE, SKY, SAND, AZURE][(i % 6) as usize];
        let color = if i == 5 || i > 12 { TERRACOTTA } else { color };
        lay(c, &arc, color, 1, 0);
    }
    c.pop_clip();
    lay(c, &body.into(), rgb(0x08, 0x14, 0x30), 1, 0);
    c.fill_with(Rect::from_center_size(p(-36.0, -5.0), (9.0, 9.0)), SAND);
    c.fill_with(Rect::from_center_size(p(-37.0, -5.0), (4.6, 4.6)), COBALT);
    // Bubbles of one tile each, smaller as they rise, set on their corners.
    for (x, y, half) in [
        (-52.0, -22.0, 4.2),
        (-43.0, -36.0, 3.4),
        (-52.0, -49.0, 2.6),
    ] {
        let m = p(x, y);
        c.fill_with(
            polygon(&[
                m + Vec2::new(-half, 0.0),
                m + Vec2::new(0.0, -half),
                m + Vec2::new(half, 0.0),
                m + Vec2::new(0.0, half),
            ]),
            SKY,
        );
    }
}

/// A border of square tiles with a diamond in every other one.
fn tile_border(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let (mut blue, mut clay, mut dots) = (BezPath::new(), BezPath::new(), BezPath::new());
    let side = r.width() - 3.0;
    let mut y = r.y0 + 1.5;
    let mut i = 0u32;
    while y < r.y1 {
        let tile = Rect::new(r.x0 + 1.5, y, r.x0 + 1.5 + side, y + side);
        let path = if i.is_multiple_of(2) {
            &mut blue
        } else {
            &mut clay
        };
        path.extend(tile.path_elements(0.1));
        let m = tile.center();
        dots.extend(polygon(&[
            m + Vec2::new(0.0, -4.0),
            m + Vec2::new(4.0, 0.0),
            m + Vec2::new(0.0, 4.0),
            m + Vec2::new(-4.0, 0.0),
        ]));
        y += side + 1.5;
        i += 1;
    }
    c.fill_with(blue, AZURE);
    c.fill_with(clay, CLAY);
    c.fill_with(dots, SAND);
}

fn glazed_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, COBALT, Vec2::new(1.2, 1.4));
}

/// A heading over a row of little tiles.
fn tile_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, s.rect.x0, t.text);
    let (mut blue, mut sand) = (BezPath::new(), BezPath::new());
    let y = s.rect.y0 + 9.4;
    let mut x = s.rect.x0;
    let mut i = 0u32;
    while x + 4.0 <= s.rect.x1 {
        let path = if i.is_multiple_of(2) {
            &mut blue
        } else {
            &mut sand
        };
        path.extend(Rect::new(x, y, x + 4.0, y + 3.2).path_elements(0.1));
        x += 5.0;
        i += 1;
    }
    c.fill_with(blue, AZURE);
    c.fill_with(sand, SAND);
}

/// A rosette: a ring of tesserae laid round a glazed boss, turned blue up to the value.
fn rosette_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (lo, hi) = (from.min(n), from.max(n));
    let (mut cold, mut lit) = (BezPath::new(), BezPath::new());
    const STONES: u32 = 11;
    let half = KNOB_SWEEP / f64::from(STONES) / 2.0 - 0.035;
    for i in 0..STONES {
        let k = (f64::from(i) + 0.5) / f64::from(STONES);
        let a = KNOB_START + k * KNOB_SWEEP;
        let p = |angle: f64, r: f64| at + Vec2::new(angle.cos(), angle.sin()) * r;
        let stone = polygon(&[
            p(a - half, 14.0),
            p(a - half, 19.0),
            p(a + half, 19.0),
            p(a + half, 14.0),
        ]);
        if hi - lo > 1e-4 && k >= lo && k <= hi {
            lit.extend(stone);
        } else {
            cold.extend(stone);
        }
    }
    c.fill_with(cold, TERRACOTTA);
    c.fill_with(lit, accent);
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.4), 12.6),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(Circle::new(at, 12.4), COBALT);
    c.fill_with(
        Circle::new(at, 10.6),
        vgrad(at.y - 10.6, at.y + 10.6, rgb(0xff, 0xf4, 0xdc), SAND),
    );
    // Eight petals of grout across the boss.
    let mut grout = BezPath::new();
    for i in 0..4u32 {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_4;
        let d = Vec2::new(a.cos(), a.sin()) * 10.6;
        grout.move_to(at - d);
        grout.line_to(at + d);
    }
    c.stroke(
        &grout.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(CLAY, 0.45)),
    );
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 10.6, n)).into(),
        &round_stroke(3.4),
        &solid(COBALT),
    );
}

/// A fine frame of alternating blue and cream tiles.
fn tiled_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    let frame = RoundedRect::from_rect(r.inset(0.6), 1.0);
    c.stroke_with(frame, 2.0, SAND);
    c.stroke(
        &frame.into(),
        &Stroke::new(2.0).with_dashes(0.0, [4.0, 4.0]),
        &solid(AZURE),
    );
}

fn glazed_tile(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r.inset(1.8), SAND);
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(
        Line::new(pt(r.x0 + 3.0, r.y0 + 1.6), pt(r.x1 - 3.0, r.y0 + 1.6)),
        1.0,
        with_alpha(SKY, 0.6),
    );
}
