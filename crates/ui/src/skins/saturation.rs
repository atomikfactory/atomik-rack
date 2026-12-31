//! The skins of the Saturation: Hardware, Ember and Watercolour.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.saturation";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Ember => Some(ember()),
        SkinId::Watercolour => Some(watercolour()),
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
fn title(c: &mut DisplayList, t: &Theme, s: &Section, ink: Color) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            t.section_size + 0.5,
            ink,
        )
        .weight(700)
        .spacing(0.8)
        .fit(s.rect.width()),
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

// ---- Hardware: polished copper ----

const COPPER_DARK: Color = rgb(0x8c, 0x44, 0x22);
const COPPER_LIGHT: Color = rgb(0xff, 0xd4, 0xb4);
const BROWN: Color = rgb(0x22, 0x0a, 0x00);

/// A strip of polished copper with pipe ends, spun-metal knobs and engraved lettering.
fn hardware() -> Look {
    let top = rgb(0xee, 0xb0, 0x8a);
    let mut t = skin_base(
        top,
        rgb(0xd8, 0x90, 0x6a),
        BROWN,
        rgb(0x2c, 0x10, 0x04),
        COPPER_DARK,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    // Deeper than on a pale panel: copper is a middle tone.
    t.warning = rgb(0x3a, 0x18, 0x00);
    t.cable_cv = rgb(0x04, 0x2c, 0x54);
    t.section_line = COPPER_DARK;
    t.screw_light = rgb(0xff, 0xe0, 0xc4);
    t.screw_dark = rgb(0x70, 0x34, 0x18);
    t.knob_top = rgb(0xf6, 0xc0, 0x98);
    t.knob_bottom = rgb(0x8c, 0x46, 0x24);
    t.knob_pointer = BROWN;
    t.knob_track = rgb(0x5a, 0x28, 0x12);
    t.lcd = rgb(0x26, 0x10, 0x08);
    t.button = rgb(0x3a, 0x18, 0x0a);
    t.led_off = rgb(0x70, 0x30, 0x18);
    let mut style = PanelStyle {
        ears: Ears::Custom(pipe_ends),
        surface: Surface::Custom(polish),
        lettering: Lettering::Custom {
            caption: BROWN,
            name: engraved_name,
            section: engraved_title,
        },
        knobs: Knobs::Custom(spun_knob),
        windows: Windows::Custom(copper_bezel),
        button: Some(oxide_key),
        lcd_text: rgb(0xff, 0xb8, 0x80),
        lcd_muted: rgb(0xe0, 0x98, 0x70),
        button_text: rgb(0xff, 0xe4, 0xd0),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    Look::new(t, rgb(0x6c, 0x1c, 0x04), style)
}

/// Long reflections across the polish and a fine lengthwise grain.
fn polish(c: &mut DisplayList, _: &Theme, r: Rect) {
    let w = r.width();
    for (at, wide, alpha) in [(0.14, 0.16, 0.34), (0.55, 0.07, 0.22), (0.8, 0.14, 0.3)] {
        let x = r.x0 + w * at;
        let mut p = BezPath::new();
        p.move_to(pt(x + 24.0, r.y0));
        p.line_to(pt(x + w * wide + 24.0, r.y0));
        p.line_to(pt(x + w * wide, r.y1));
        p.line_to(pt(x, r.y1));
        p.close_path();
        c.fill_with(p, with_alpha(COPPER_LIGHT, alpha));
    }
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 2.0;
    let mut i = 0u32;
    while y < r.y1 {
        let p = if i.is_multiple_of(2) {
            &mut light
        } else {
            &mut dark
        };
        p.move_to(pt(r.x0, y));
        p.line_to(pt(r.x1, y));
        y += 2.4;
        i += 1;
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::WHITE, 0.16)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(COPPER_DARK, 0.12)),
    );
}

/// The end of a copper pipe with a soldered collar above and below.
fn pipe_ends(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                rgb(0x5c, 0x26, 0x10),
                rgb(0xfa, 0xc4, 0x9c),
                rgb(0x70, 0x32, 0x18),
            ]),
        ),
    );
    for y in [r.y0 + 2.0, r.y1 - 10.0] {
        let collar = Rect::new(r.x0, y, r.x1, y + 8.0);
        c.fill_with(
            collar,
            vgrad(
                collar.y0,
                collar.y1,
                rgb(0xff, 0xdc, 0xc0),
                rgb(0x6a, 0x2c, 0x14),
            ),
        );
    }
}

fn engraved_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, with_alpha(COPPER_LIGHT, 0.95), Vec2::new(0.7, 1.0));
}

/// An engraved title over a groove with a rivet at its end.
fn engraved_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, BROWN);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        1.0,
        COPPER_DARK,
    );
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 1.1), pt(s.rect.x1, y + 1.1)),
        0.9,
        with_alpha(COPPER_LIGHT, 0.9),
    );
    c.fill_with(Circle::new(pt(s.rect.x1 - 2.0, y), 2.2), COPPER_DARK);
}

/// A turned copper knob: the light falls on its spun face in two opposite fans.
fn spun_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let k = f64::from(i) / 10.0;
        ticks.move_to(on(at, 17.2, k));
        ticks.line_to(on(at, 19.4, k));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.8), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.8), 13.0),
        with_alpha(rgb(0x50, 0x18, 0x00), 0.35),
    );
    c.fill_with(
        Circle::new(at, 13.0),
        vgrad(at.y - 13.0, at.y + 13.0, t.knob_top, t.knob_bottom),
    );
    let mut fans = BezPath::new();
    for base in [-2.2, 0.94] {
        fans.move_to(at);
        for i in 0..=4 {
            let a: f64 = base + f64::from(i) * 0.14;
            fans.line_to(at + Vec2::new(a.cos(), a.sin()) * 11.6);
        }
        fans.close_path();
    }
    c.fill_with(fans, with_alpha(Color::WHITE, 0.34));
    let mut rings = BezPath::new();
    for r in [4.0, 7.0, 10.0] {
        rings.extend(arc_path(at, r, 0.0, std::f64::consts::TAU));
    }
    c.stroke(
        &rings.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(COPPER_DARK, 0.6)),
    );
    c.stroke_with(Circle::new(at, 12.6), 1.0, rgb(0x6a, 0x2c, 0x12));
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 11.4, n)).into(),
        &round_stroke(2.6),
        &solid(t.knob_pointer),
    );
}

fn copper_bezel(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(1.2), 6.0),
        3.0,
        vgrad(r.y0, r.y1, rgb(0xff, 0xdc, 0xc0), rgb(0x8c, 0x40, 0x1c)),
    );
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.2), 4.0), 1.0, BROWN);
}

fn oxide_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.5), 4.0),
        with_alpha(BROWN, 0.4),
    );
    c.fill_with(RoundedRect::from_rect(r, 4.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.8), 3.4),
        1.0,
        rgb(0xc8, 0x78, 0x50),
    );
}

// ---- Ember ----

const COAL: Color = rgb(0x17, 0x0e, 0x0c);
const GLOW_HOT: Color = rgb(0xff, 0xcc, 0x60);
const GLOW: Color = rgb(0xff, 0x6c, 0x1c);
const GLOW_RED: Color = rgb(0xb4, 0x20, 0x08);

/// A bed of coals under a sooty iron strip.
fn ember() -> Look {
    let top = rgb(0x1a, 0x0d, 0x0a);
    let mut t = skin_base(
        top,
        rgb(0x2a, 0x0e, 0x06),
        rgb(0xff, 0xee, 0xdc),
        rgb(0xf4, 0xd4, 0xb8),
        COAL,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = GLOW.with_alpha(0.7);
    t.screw_light = rgb(0x9c, 0x90, 0x8c);
    t.screw_dark = rgb(0x30, 0x28, 0x26);
    t.bevel_light = Color::from_rgba8(255, 150, 80, 40);
    t.knob_top = rgb(0x3c, 0x2e, 0x2a);
    t.knob_bottom = rgb(0x10, 0x0a, 0x09);
    t.lcd = rgb(0x0e, 0x05, 0x02);
    t.button = rgb(0x26, 0x1c, 0x1a);
    t.led_off = rgb(0x5c, 0x20, 0x0c);
    let mut style = PanelStyle {
        ears: Ears::Custom(charred_beam),
        surface: Surface::Custom(coal_bed),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xa8, 0x50),
            name: glowing_name,
            section: ember_title,
        },
        knobs: Knobs::Custom(coal_knob),
        windows: Windows::Custom(hearth_window),
        button: Some(iron_key),
        lcd_text: GLOW_HOT,
        lcd_muted: rgb(0xe8, 0x94, 0x5c),
        button_text: rgb(0xff, 0xe0, 0xc0),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = GLOW_HOT;
    Look::new(t, GLOW, style)
}

/// A heat haze rising from the foot, lumps of coal with fire in their cracks and a few sparks.
fn coal_bed(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.fill_with(
        Rect::new(r.x0, r.y1 - 20.0, r.x1, r.y1),
        vgrad(
            r.y1 - 20.0,
            r.y1,
            with_alpha(GLOW_RED, 0.0),
            with_alpha(GLOW, 0.4),
        ),
    );
    let (mut lumps, mut seams) = (BezPath::new(), BezPath::new());
    let mut x = r.x0 + 4.0;
    let mut i = 0u32;
    while x < r.x1 {
        let w = 17.0 + f64::from((i * 7) % 11);
        let h = 4.0 + f64::from((i * 5) % 4);
        let lump = [
            pt(x, r.y1),
            pt(x + w * 0.2, r.y1 - h),
            pt(x + w * 0.62, r.y1 - h - 1.6),
            pt(x + w - 1.6, r.y1 - h * 0.45),
            pt(x + w, r.y1),
        ];
        lumps.extend(polygon(&lump));
        seams.move_to(lump[0]);
        seams.line_to(lump[1]);
        seams.line_to(lump[2]);
        seams.line_to(lump[3]);
        x += w;
        i += 1;
    }
    c.fill_with(lumps, COAL);
    c.stroke(
        &seams.into(),
        &Stroke::new(1.1),
        &solid(with_alpha(GLOW, 0.95)),
    );
    let mut sparks = BezPath::new();
    let air = Rect::new(r.x0, r.y0 + 4.0, r.x1, r.y1 - 12.0);
    for at in crate::skin_paint::scatter(air, 44, 19) {
        sparks.move_to(at);
        sparks.line_to(at + Vec2::new(0.6, -1.4));
    }
    c.stroke(
        &sparks.into(),
        &round_stroke(1.2),
        &solid(with_alpha(GLOW, 0.34)),
    );
}

/// A charred beam, alligatored, with the fire still in the checks.
fn charred_beam(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, vgrad(r.y0, r.y1, GLOW_RED, GLOW));
    let mut blocks = BezPath::new();
    let mut y = r.y0;
    let mut i = 0u32;
    while y < r.y1 {
        let split = r.x0 + 5.0 + f64::from((i * 5) % 7);
        for (a, b) in [(r.x0, split - 0.7), (split + 0.7, r.x1)] {
            blocks.extend(polygon(&[
                pt(a, y + 1.0),
                pt(b, y + 2.0),
                pt(b - 0.6, y + 12.0),
                pt(a + 0.6, y + 11.0),
            ]));
        }
        y += 13.0;
        i += 1;
    }
    c.fill_with(blocks, COAL);
}

fn glowing_name(c: &mut DisplayList, _: &Theme, mut run: TextRun) {
    run.color = rgb(0xff, 0xdc, 0x9c);
    shadowed(c, run, GLOW_RED, Vec2::new(0.0, 1.0));
}

/// A title over a rule that burns from white heat to red.
fn ember_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, rgb(0xff, 0xb4, 0x60));
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        1.6,
        Brush::Gradient(
            Gradient::new_linear(pt(s.rect.x0, 0.0), pt(s.rect.x1, 0.0)).with_stops([
                GLOW_HOT,
                GLOW,
                with_alpha(GLOW_RED, 0.2),
            ]),
        ),
    );
}

/// A lump of charcoal inside a ring of embers, lit up to the value.
fn coal_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (lo, hi) = (from.min(n), from.max(n));
    let (mut cold, mut lit) = (BezPath::new(), BezPath::new());
    for i in 0..=12u32 {
        let k = f64::from(i) / 12.0;
        let p = on(at, 17.0, k);
        let ring = if k >= lo - 1e-6 && k <= hi + 1e-6 {
            &mut lit
        } else {
            &mut cold
        };
        ring.move_to(p);
        ring.line_to(p + Vec2::new(0.2, 0.0));
    }
    c.stroke(
        &cold.into(),
        &round_stroke(2.4),
        &solid(rgb(0x6c, 0x34, 0x24)),
    );
    let lit: crate::canvas::Geom = lit.into();
    c.stroke(&lit, &round_stroke(6.0), &solid(with_alpha(accent, 0.3)));
    c.stroke(&lit, &round_stroke(3.4), &solid(accent));
    let lump = [
        (-11.0, -6.0),
        (-3.0, -13.0),
        (7.0, -11.0),
        (13.0, -2.0),
        (10.0, 9.0),
        (0.0, 13.0),
        (-9.0, 9.0),
        (-13.0, 1.0),
    ]
    .map(|(x, y)| at + Vec2::new(x, y));
    let lump = polygon(&lump);
    c.fill_with(
        lump.clone(),
        vgrad(at.y - 13.0, at.y + 13.0, t.knob_top, t.knob_bottom),
    );
    c.stroke(
        &lump.into(),
        &Stroke::new(1.1),
        &solid(with_alpha(GLOW, 0.8)),
    );
    let mut cracks = BezPath::new();
    cracks.move_to(at + Vec2::new(-9.0, 5.0));
    cracks.line_to(at + Vec2::new(-3.0, 3.0));
    cracks.line_to(at + Vec2::new(0.0, 9.0));
    cracks.move_to(at + Vec2::new(10.0, -4.0));
    cracks.line_to(at + Vec2::new(5.0, 1.0));
    cracks.line_to(at + Vec2::new(8.0, 6.0));
    c.stroke(
        &cracks.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(GLOW, 0.75)),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 11.0, n)).into(),
        &round_stroke(2.8),
        &solid(rgb(0xff, 0xec, 0xc0)),
    );
}

/// The mouth of a stove: an iron frame with the fire showing round it.
fn hearth_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.2), (7.0, 7.0, 3.0, 3.0)),
        4.0,
        with_alpha(GLOW, 0.22),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.6), (6.0, 6.0, 2.0, 2.0)),
        1.6,
        rgb(0x7c, 0x6a, 0x66),
    );
    c.stroke_with(
        Line::new(pt(r.x0 + 4.0, r.y1 - 0.6), pt(r.x1 - 4.0, r.y1 - 0.6)),
        1.6,
        GLOW,
    );
}

fn iron_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r.inset(1.6), 4.0),
        with_alpha(GLOW, 0.28),
    );
    c.fill_with(RoundedRect::from_rect(r, 2.5), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.6), 2.0),
        1.0,
        rgb(0x80, 0x60, 0x58),
    );
}

// ---- Watercolour ----

/// The paint box.
const ULTRAMARINE: Color = rgb(0x2c, 0x5c, 0xc0);
const ROSE: Color = rgb(0xd8, 0x3c, 0x6c);
const OCHRE: Color = rgb(0xe0, 0x94, 0x1c);
const VIRIDIAN: Color = rgb(0x14, 0x8c, 0x7c);
const PENCIL: Color = rgb(0x52, 0x50, 0x5c);
const INDIGO: Color = rgb(0x14, 0x1c, 0x40);

/// Wet washes on cold-pressed paper, lettered in indigo ink.
fn watercolour() -> Look {
    let top = rgb(0xfc, 0xfa, 0xf4);
    let mut t = skin_base(
        top,
        rgb(0xf4, 0xf0, 0xe6),
        INDIGO,
        rgb(0x26, 0x2c, 0x4c),
        rgb(0xec, 0xe6, 0xd8),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = PENCIL.with_alpha(0.6);
    t.screw_light = rgb(0xd8, 0xd4, 0xcc);
    t.screw_dark = rgb(0x70, 0x6c, 0x66);
    t.knob_pointer = INDIGO;
    t.knob_track = rgb(0xd8, 0xd4, 0xcc);
    t.lcd = rgb(0xff, 0xfd, 0xf8);
    t.button = rgb(0xf8, 0xe4, 0xdc);
    t.led_off = rgb(0xb4, 0xa8, 0xb0);
    t.name_size = 16.0;
    let ink = rgb(0x14, 0x34, 0x7c);
    let mut style = PanelStyle {
        ears: Ears::Custom(swatches),
        surface: Surface::Custom(washes),
        lettering: Lettering::Custom {
            caption: rgb(0x8c, 0x14, 0x40),
            name: inked_name,
            section: brush_title,
        },
        knobs: Knobs::Custom(dab_knob),
        windows: Windows::Custom(pencil_frame),
        button: Some(dab_key),
        lcd_text: ink,
        lcd_muted: PENCIL,
        button_text: INDIGO,
        ..crate::skin::gear_style()
    };
    style.display.series = [
        ink,
        rgb(0x9c, 0x14, 0x40),
        rgb(0x0a, 0x5c, 0x50),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x4a, 0x00),
        rgb(0x3c, 0x3c, 0x3c),
    ];
    style.display.rule = PENCIL.with_alpha(0.45);
    Look::new(t, ULTRAMARINE, style)
}

/// Loose washes that bled into each other, each with the darker tide line of dried water, and
/// the tooth of the paper.
fn washes(c: &mut DisplayList, _: &Theme, r: Rect) {
    let w = r.width();
    for (fx, fy, radius, color, seed) in [
        (0.03, 0.15, 46.0, ULTRAMARINE, 3u64),
        (0.11, 0.9, 30.0, VIRIDIAN, 8),
        (0.38, 1.05, 44.0, ROSE, 21),
        (0.57, -0.1, 40.0, OCHRE, 34),
        (0.76, 0.95, 34.0, ULTRAMARINE, 55),
        (0.97, 0.2, 52.0, ROSE, 89),
    ] {
        let at = pt(r.x0 + w * fx, r.y0 + r.height() * fy);
        let blot = crate::skin_paint::contour(at, radius, 0.16, seed);
        c.fill_with(blot.clone(), with_alpha(color, 0.13));
        c.stroke(
            &blot.into(),
            &Stroke::new(1.2),
            &solid(with_alpha(color, 0.24)),
        );
        let core =
            crate::skin_paint::contour(at + Vec2::new(8.0, 3.0), radius * 0.6, 0.24, seed * 3);
        c.fill_with(core, with_alpha(color, 0.08));
    }
    let mut tooth = BezPath::new();
    for at in crate::skin_paint::scatter(r, (r.area() / 190.0) as u32, 43) {
        tooth.move_to(at);
        tooth.line_to(at + Vec2::new(0.8, 0.5));
    }
    c.stroke(
        &tooth.into(),
        &round_stroke(0.9),
        &solid(with_alpha(PENCIL, 0.12)),
    );
}

/// The edge of a paint box: a column of pans.
fn swatches(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let h = (r.height() - 8.0) / 4.0;
    for (i, color) in [ULTRAMARINE, VIRIDIAN, OCHRE, ROSE].into_iter().enumerate() {
        let y = r.y0 + 4.0 + i as f64 * h;
        let pan = Rect::new(r.x0 + 2.0, y + 1.0, r.x1 - 2.0, y + h - 1.0);
        c.fill_with(
            RoundedRect::from_rect(pan, 2.0),
            vgrad(
                pan.y0,
                pan.y1,
                mix(color, Color::WHITE, 0.3),
                mix(color, Color::BLACK, 0.15),
            ),
        );
    }
}

fn inked_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, with_alpha(ROSE, 0.35), Vec2::new(0.8, 0.8));
}

/// An inked title over one stroke of a loaded brush that thins as it runs out.
fn brush_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, INDIGO);
    let hues = [ULTRAMARINE, ROSE, VIRIDIAN, OCHRE];
    let color = hues[(s.rect.x0 / 140.0) as usize % hues.len()];
    let y = s.rect.y0 + 10.6;
    let (x0, x1) = (s.rect.x0 - 2.0, s.rect.x1);
    let mut stroke = BezPath::new();
    stroke.move_to(pt(x0, y - 1.4));
    stroke.curve_to(
        pt(x0 + (x1 - x0) * 0.3, y - 2.6),
        pt(x0 + (x1 - x0) * 0.7, y - 0.2),
        pt(x1, y - 0.6),
    );
    stroke.curve_to(
        pt(x0 + (x1 - x0) * 0.7, y + 1.4),
        pt(x0 + (x1 - x0) * 0.3, y + 1.0),
        pt(x0, y + 1.8),
    );
    stroke.close_path();
    c.fill_with(stroke, with_alpha(color, 0.75));
}

/// A dab of paint with its tide line and an ink pointer; the value is a brush stroke round it.
/// Each place along the panel has its own pigment.
fn dab_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, _: Color) {
    let color = if at.x < 250.0 {
        ROSE
    } else if at.x < 520.0 {
        VIRIDIAN
    } else {
        ULTRAMARINE
    };
    c.stroke(
        &arc_path(at, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.8),
        &solid(with_alpha(PENCIL, 0.55)),
    );
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        let arc: crate::canvas::Geom = arc.into();
        c.stroke(&arc, &round_stroke(5.0), &solid(with_alpha(color, 0.45)));
        c.stroke(&arc, &round_stroke(2.0), &solid(color));
    }
    let blot = crate::skin_paint::contour(at, 12.2, 0.07, (at.x as u64) * 7 + 1);
    c.fill_with(blot.clone(), mix(color, Color::WHITE, 0.6));
    c.stroke(
        &blot.into(),
        &Stroke::new(1.3),
        &solid(with_alpha(color, 0.9)),
    );
    let core = crate::skin_paint::contour(at + Vec2::new(1.5, 2.0), 8.0, 0.16, (at.x as u64) + 9);
    c.fill_with(core, with_alpha(color, 0.3));
    c.fill_with(
        Circle::new(at - Vec2::new(4.0, 4.5), 3.0),
        with_alpha(Color::WHITE, 0.6),
    );
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 11.0, n)).into(),
        &round_stroke(2.6),
        &solid(t.knob_pointer),
    );
}

/// The window drawn twice in pencil, the corners overshot.
fn pencil_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut p = BezPath::new();
    for y in [r.y0, r.y1] {
        p.move_to(pt(r.x0 - 3.0, y + 0.3));
        p.line_to(pt(r.x1 + 2.0, y - 0.4));
    }
    for x in [r.x0, r.x1] {
        p.move_to(pt(x - 0.3, r.y0 - 2.5));
        p.line_to(pt(x + 0.4, r.y1 + 3.0));
    }
    c.stroke(&p.into(), &Stroke::new(1.0), &solid(PENCIL));
    c.stroke_with(
        RoundedRect::from_rect(r.inset(1.6), 5.0),
        2.0,
        with_alpha(ULTRAMARINE, 0.22),
    );
}

/// A key painted as a pale rose swatch with a pencil edge.
fn dab_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let shape = RoundedRect::from_rect(r, (6.0, 3.0, 7.0, 4.0));
    c.fill_with(shape, t.button);
    c.stroke_with(shape, 1.0, with_alpha(ROSE, 0.9));
    c.stroke_with(
        Line::new(pt(r.x0 + 3.0, r.y1 + 1.4), pt(r.x1 - 2.0, r.y1 + 0.8)),
        0.8,
        with_alpha(PENCIL, 0.7),
    );
}
