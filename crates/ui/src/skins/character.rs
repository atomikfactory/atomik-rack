//! The skins of the Character: Hardware, Tube Glow and Marble.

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
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.character";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::TubeGlow => Some(tube_glow()),
        SkinId::Marble => Some(marble()),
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

/// A horizontal gradient from `x0` to `x1`.
fn across<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

// ---- Hardware: burgundy enamel and ivory ----

const IVORY: Color = rgb(0xf4, 0xe8, 0xcc);
const IVORY_SHADE: Color = rgb(0xb8, 0xa0, 0x7c);
const WINE: Color = rgb(0x44, 0x08, 0x1c);

/// A burgundy enamelled front with ivory bakelite ends, keys and fluted knobs.
fn hardware() -> Look {
    let top = rgb(0x74, 0x14, 0x32);
    let mut t = skin_base(
        top,
        rgb(0x4e, 0x0a, 0x20),
        rgb(0xfa, 0xf0, 0xd8),
        rgb(0xf0, 0xdc, 0xc4),
        IVORY,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = IVORY.with_alpha(0.7);
    t.screw_light = rgb(0xf0, 0xe0, 0xc0);
    t.screw_dark = rgb(0x80, 0x68, 0x48);
    t.knob_top = IVORY;
    t.knob_bottom = IVORY_SHADE;
    t.knob_pointer = WINE;
    t.lcd = rgb(0x1c, 0x08, 0x0c);
    t.button = rgb(0x2c, 0x06, 0x12);
    t.led_off = rgb(0x6c, 0x28, 0x30);
    t.name_size = 15.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(bakelite_ends),
        surface: Surface::Custom(enamel_pinstripe),
        picture: Some(louvre_medallion),
        lettering: Lettering::Custom {
            caption: IVORY,
            name: ivory_name,
            section: pinstripe_title,
        },
        knobs: Knobs::Custom(fluted_ivory),
        windows: Windows::Custom(ivory_bezel),
        button: Some(ivory_key),
        lcd_text: rgb(0xff, 0xcc, 0x68),
        lcd_muted: rgb(0xd8, 0xa8, 0x98),
        button_text: rgb(0xe0, 0xcc, 0xb8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, IVORY, style)
}

/// The gloss of the enamel and an ivory pinstripe running round the front.
fn enamel_pinstripe(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.fill_with(
        Rect::new(r.x0, r.y0, r.x1, r.y0 + 34.0),
        vgrad(
            r.y0,
            r.y0 + 34.0,
            with_alpha(Color::WHITE, 0.1),
            with_alpha(Color::WHITE, 0.0),
        ),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-2.2), 7.0),
        1.1,
        with_alpha(IVORY, 0.6),
    );
}

/// Ivory bakelite end blocks with three rounded ribs.
fn bakelite_ends(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, rgb(0x8c, 0x74, 0x54));
    let w = r.width() / 3.0;
    for i in 0..3u32 {
        let x = r.x0 + f64::from(i) * w;
        c.fill_with(
            Rect::new(x + 0.4, r.y0, x + w - 0.4, r.y1),
            across(x, x + w, [IVORY_SHADE, rgb(0xff, 0xf8, 0xe4), IVORY_SHADE]),
        );
    }
    let inner = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(inner, r.y0), pt(inner, r.y1)),
        1.0,
        with_alpha(Color::BLACK, 0.5),
    );
}

/// A round ivory badge with deco louvres across it and a sunburst behind.
fn louvre_medallion(c: &mut DisplayList, _: &Theme, area: Rect) {
    let mid = area.center();
    let radius = (area.width() / 2.0 - 8.0).min(area.height() / 2.0 - 4.0);
    let mut rays = BezPath::new();
    for i in 0..24u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 24.0;
        let d = Vec2::new(a.cos(), a.sin());
        rays.move_to(mid + d * (radius + 2.0));
        rays.line_to(mid + d * (radius + if i.is_multiple_of(2) { 8.0 } else { 5.0 }));
    }
    c.stroke(
        &rays.into(),
        &round_stroke(1.2),
        &solid(with_alpha(IVORY, 0.7)),
    );
    c.fill_with(
        Circle::new(mid, radius),
        vgrad(mid.y - radius, mid.y + radius, IVORY, IVORY_SHADE),
    );
    c.fill_with(Circle::new(mid, radius - 4.0), WINE);
    let inner = radius - 6.5;
    let mut bars = BezPath::new();
    let mut y = -inner + 3.0;
    while y < inner {
        let half = (inner * inner - y * y).max(0.0).sqrt();
        bars.move_to(mid + Vec2::new(-half, y));
        bars.line_to(mid + Vec2::new(half, y));
        y += 5.6;
    }
    c.stroke(&bars.into(), &round_stroke(2.6), &solid(IVORY));
    // The waist of the badge: a burgundy band with a diamond.
    c.fill_with(
        Rect::new(mid.x - 5.0, mid.y - inner, mid.x + 5.0, mid.y + inner),
        WINE,
    );
    let mut diamond = BezPath::new();
    diamond.move_to(mid + Vec2::new(0.0, -9.0));
    diamond.line_to(mid + Vec2::new(4.0, 0.0));
    diamond.line_to(mid + Vec2::new(0.0, 9.0));
    diamond.line_to(mid + Vec2::new(-4.0, 0.0));
    diamond.close_path();
    c.fill_with(diamond, IVORY);
}

fn ivory_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x20, 0x00, 0x08), Vec2::new(1.0, 1.4));
}

/// A title over an ivory double pinstripe.
fn pinstripe_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, IVORY);
    let y = s.rect.y0 + 10.0;
    for (dy, width, alpha) in [(0.0, 1.2, 0.85), (2.2, 0.6, 0.5)] {
        c.stroke_with(
            Line::new(pt(s.rect.x0, y + dy), pt(s.rect.x1, y + dy)),
            width,
            with_alpha(IVORY, alpha),
        );
    }
}

/// An ivory knob with a scalloped grip and a burgundy line.
fn fluted_ivory(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(IVORY, 0.35)),
    );
    if let Some(arc) = value_arc(at, 17.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 3.0), 13.6),
        with_alpha(Color::BLACK, 0.4),
    );
    let mut scallops = BezPath::new();
    const LOBES: u32 = 12;
    let tau = std::f64::consts::TAU;
    let turn = n * KNOB_SWEEP;
    for i in 0..=LOBES {
        let a = turn + tau * f64::from(i) / f64::from(LOBES);
        let p = at + Vec2::new(a.cos(), a.sin()) * 12.8;
        if i == 0 {
            scallops.move_to(p);
        } else {
            let m = a - tau / f64::from(LOBES) / 2.0;
            scallops.quad_to(at + Vec2::new(m.cos(), m.sin()) * 16.0, p);
        }
    }
    c.fill_with(
        scallops,
        vgrad(at.y - 14.0, at.y + 14.0, t.knob_top, t.knob_bottom),
    );
    c.fill_with(
        Circle::new(at, 9.6),
        vgrad(at.y - 9.6, at.y + 9.6, t.knob_bottom, t.knob_top),
    );
    c.stroke(
        &Line::new(on(at, 1.5, n), on(at, 12.0, n)).into(),
        &round_stroke(2.8),
        &solid(t.knob_pointer),
    );
}

/// A thick ivory surround with a fine gap, like an old set.
fn ivory_bezel(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(1.6), 9.0),
        3.6,
        vgrad(r.y0, r.y1, IVORY, IVORY_SHADE),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.4), 7.0),
        1.0,
        rgb(0x14, 0x00, 0x06),
    );
}

/// A deep burgundy key set in an ivory rim.
fn ivory_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 2.0), 6.0),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        RoundedRect::from_rect(r, 6.0),
        vgrad(r.y0, r.y1, IVORY, IVORY_SHADE),
    );
    c.fill_with(RoundedRect::from_rect(r.inset(-1.8), 4.4), t.button);
}

// ---- Tube Glow ----

const AMBER: Color = rgb(0xff, 0xa8, 0x28);
const AMBER_HOT: Color = rgb(0xff, 0xdc, 0x8c);
const AMBER_DIM: Color = rgb(0x8c, 0x4c, 0x10);

/// Black chassis with the valves alight: amber outlines, glass and glow.
fn tube_glow() -> Look {
    let top = rgb(0x0e, 0x09, 0x06);
    let mut t = skin_base(
        top,
        rgb(0x1a, 0x0c, 0x04),
        rgb(0xff, 0xe4, 0xb8),
        rgb(0xe4, 0xbc, 0x88),
        rgb(0x14, 0x10, 0x0d),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = AMBER.with_alpha(0.55);
    t.screw_light = rgb(0xc8, 0xa8, 0x80);
    t.screw_dark = rgb(0x48, 0x34, 0x20);
    t.bevel_light = Color::from_rgba8(255, 180, 80, 40);
    t.knob_top = rgb(0x34, 0x26, 0x1c);
    t.knob_bottom = rgb(0x0a, 0x06, 0x04);
    t.lcd = rgb(0x0a, 0x05, 0x02);
    t.button = rgb(0x17, 0x0e, 0x08);
    t.led_off = rgb(0x52, 0x2c, 0x08);
    let mut style = PanelStyle {
        ears: Ears::Custom(vent_cage),
        surface: Surface::Custom(schematic),
        picture: Some(valve),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xa8, 0x28),
            name: glow_name,
            section: terminal_title,
        },
        knobs: Knobs::Custom(glow_knob),
        windows: Windows::Custom(glass_rim),
        button: Some(socket_key),
        lcd_text: AMBER_HOT,
        lcd_muted: rgb(0xd0, 0x94, 0x4c),
        button_text: rgb(0xc8, 0x9c, 0x70),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = AMBER;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, AMBER, style)
}

/// Traces of a circuit diagram, barely lit.
fn schematic(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut wires = BezPath::new();
    let mut dots = BezPath::new();
    for (i, at) in crate::skin_paint::scatter(r, 26, 77)
        .into_iter()
        .enumerate()
    {
        let run = if i.is_multiple_of(2) { 46.0 } else { -38.0 };
        let drop = if i.is_multiple_of(3) { 24.0 } else { -18.0 };
        wires.move_to(at);
        wires.line_to(at + Vec2::new(run, 0.0));
        wires.line_to(at + Vec2::new(run, drop));
        wires.line_to(at + Vec2::new(run * 1.4, drop));
        dots.move_to(at);
        dots.line_to(at + Vec2::new(0.2, 0.0));
    }
    c.stroke(
        &wires.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(AMBER, 0.11)),
    );
    c.stroke(
        &dots.into(),
        &round_stroke(3.4),
        &solid(with_alpha(AMBER, 0.22)),
    );
}

/// The perforated cage of the chassis with the glow coming through.
fn vent_cage(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut holes = BezPath::new();
    let mut y = r.y0 + 32.0;
    let mut row = 0u32;
    while y < r.y1 - 28.0 {
        let shift = if row.is_multiple_of(2) { 0.0 } else { 2.6 };
        for i in 0..2u32 {
            let x = r.x0 + 4.2 + shift + 5.2 * f64::from(i);
            holes.move_to(pt(x, y));
            holes.line_to(pt(x + 0.2, y));
        }
        y += 5.4;
        row += 1;
    }
    c.stroke(&holes.into(), &round_stroke(3.2), &solid(AMBER_DIM));
}

/// A tall valve: glass envelope, plates, the heater alight and its pins.
fn valve(c: &mut DisplayList, _: &Theme, area: Rect) {
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let mid = area.center();
    let at = |x: f64, y: f64| mid + Vec2::new(x, y) * k;
    for (radius, alpha) in [(37.0, 0.07), (27.0, 0.1), (17.0, 0.16)] {
        c.fill_with(
            Circle::new(at(0.0, -3.0), radius * k),
            with_alpha(AMBER, alpha),
        );
    }
    let mut glass = BezPath::new();
    glass.move_to(at(-18.0, 24.0));
    glass.line_to(at(-18.0, -18.0));
    glass.curve_to(at(-18.0, -30.0), at(-8.0, -34.0), at(-3.0, -34.0));
    glass.line_to(at(0.0, -38.0));
    glass.line_to(at(3.0, -34.0));
    glass.curve_to(at(8.0, -34.0), at(18.0, -30.0), at(18.0, -18.0));
    glass.line_to(at(18.0, 24.0));
    glass.close_path();
    c.fill_with(glass.clone(), with_alpha(AMBER_HOT, 0.07));
    c.stroke(&glass.into(), &Stroke::new(1.3 * k), &solid(AMBER_HOT));
    // The anode: a dark can with its fins, the heater glowing inside.
    let plate = Rect::from_points(at(-10.0, -20.0), at(10.0, 14.0));
    c.fill_with(plate, rgb(0x34, 0x22, 0x14));
    c.stroke_with(plate, 1.0, AMBER_DIM);
    let mut fins = BezPath::new();
    for y in [-14.0, -8.0, -2.0, 4.0, 10.0] {
        fins.move_to(at(-14.0, y));
        fins.line_to(at(-10.0, y));
        fins.move_to(at(10.0, y));
        fins.line_to(at(14.0, y));
    }
    c.stroke(&fins.into(), &Stroke::new(1.0), &solid(AMBER_DIM));
    let mut heater = BezPath::new();
    heater.move_to(at(-5.0, 16.0));
    for (i, y) in [8.0, 2.0, -4.0, -10.0, -15.0].into_iter().enumerate() {
        heater.line_to(at(if i.is_multiple_of(2) { 4.0 } else { -4.0 }, y));
    }
    let heater: crate::canvas::Geom = heater.into();
    c.stroke(
        &heater,
        &round_stroke(5.0 * k),
        &solid(with_alpha(AMBER, 0.45)),
    );
    c.stroke(&heater, &round_stroke(1.6 * k), &solid(AMBER_HOT));
    // A reflection down the glass.
    c.stroke_with(
        Line::new(at(-14.5, -16.0), at(-14.5, 18.0)),
        1.6 * k,
        with_alpha(Color::WHITE, 0.3),
    );
    c.fill_with(
        Rect::from_points(at(-20.0, 24.0), at(20.0, 31.0)),
        vgrad(
            at(0.0, 24.0).y,
            at(0.0, 31.0).y,
            rgb(0x6c, 0x58, 0x44),
            rgb(0x24, 0x1a, 0x12),
        ),
    );
    let mut pins = BezPath::new();
    for x in [-13.0, -5.0, 5.0, 13.0] {
        pins.move_to(at(x, 31.0));
        pins.line_to(at(x, 37.0));
    }
    c.stroke(
        &pins.into(),
        &Stroke::new(1.8 * k),
        &solid(rgb(0xc8, 0xa8, 0x80)),
    );
}

fn glow_name(c: &mut DisplayList, _: &Theme, mut run: TextRun) {
    run.color = AMBER_HOT;
    shadowed(c, run, with_alpha(AMBER, 0.4), Vec2::new(0.0, 1.2));
}

/// A title over a wire that ends in two terminals.
fn terminal_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, rgb(0xff, 0xb8, 0x48));
    let y = s.rect.y0 + 10.5;
    c.stroke_with(
        Line::new(pt(s.rect.x0 + 3.0, y), pt(s.rect.x1 - 3.0, y)),
        0.9,
        with_alpha(AMBER, 0.75),
    );
    for x in [s.rect.x0 + 1.0, s.rect.x1 - 2.0] {
        c.stroke_with(Circle::new(pt(x, y), 2.0), 1.0, AMBER);
    }
}

/// A glass dome over a filament: the light under it grows with the value.
fn glow_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.fill_with(
        Circle::new(at, 19.0),
        with_alpha(accent, 0.05 + 0.12 * n as f32),
    );
    if let Some(arc) = value_arc(at, 16.6, n, bipolar) {
        let arc: crate::canvas::Geom = arc.into();
        c.stroke(&arc, &round_stroke(6.0), &solid(with_alpha(accent, 0.3)));
        c.stroke(&arc, &round_stroke(2.2), &solid(AMBER_HOT));
    }
    c.fill_with(
        Circle::new(at, 13.0),
        vgrad(at.y - 13.0, at.y + 13.0, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(at, 12.6), 1.2, AMBER_DIM);
    c.stroke(
        &arc_path(at, 9.6, std::f64::consts::PI * 1.1, 1.2).into(),
        &round_stroke(1.6),
        &solid(with_alpha(Color::WHITE, 0.3)),
    );
    let pointer: crate::canvas::Geom = Line::new(on(at, 2.0, n), on(at, 11.0, n)).into();
    c.stroke(
        &pointer,
        &round_stroke(5.0),
        &solid(with_alpha(accent, 0.4)),
    );
    c.stroke(&pointer, &round_stroke(2.0), &solid(AMBER_HOT));
}

/// The rounded mouth of a glass envelope, glowing at its edge.
fn glass_rim(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.0), 11.0),
        4.0,
        with_alpha(AMBER, 0.16),
    );
    c.stroke_with(RoundedRect::from_rect(r.inset(0.5), 9.0), 1.2, AMBER_DIM);
}

/// A key with the domed head of a valve and a lit foot.
fn socket_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = (r.height() * 0.42).min(14.0);
    let shape = RoundedRect::from_rect(r, (round, round, 2.0, 2.0));
    c.fill_with(shape, t.button);
    c.stroke_with(shape, 1.0, rgb(0x6c, 0x40, 0x18));
    c.stroke_with(
        Line::new(pt(r.x0 + 3.0, r.y1 - 0.8), pt(r.x1 - 3.0, r.y1 - 0.8)),
        1.6,
        AMBER_DIM,
    );
}

// ---- Marble ----

const GILT: Color = rgb(0xb8, 0x8c, 0x28);
const GILT_LIGHT: Color = rgb(0xf4, 0xd8, 0x84);
const GILT_DEEP: Color = rgb(0x5e, 0x40, 0x00);
const VEIN: Color = rgb(0x5c, 0x60, 0x6c);

/// Polished white stone veined in grey and gold, with gilt fittings.
fn marble() -> Look {
    let top = rgb(0xf6, 0xf4, 0xf0);
    let mut t = skin_base(
        top,
        rgb(0xe4, 0xe1, 0xdc),
        rgb(0x20, 0x1e, 0x22),
        rgb(0x33, 0x30, 0x34),
        GILT,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = GILT;
    t.screw_light = GILT_LIGHT;
    t.screw_dark = GILT_DEEP;
    t.knob_top = rgb(0xff, 0xff, 0xfc);
    t.knob_bottom = rgb(0xc4, 0xc0, 0xbc);
    t.knob_pointer = rgb(0x20, 0x1e, 0x22);
    t.lcd = rgb(0xfb, 0xf8, 0xf0);
    t.button = rgb(0xf8, 0xf6, 0xf2);
    t.led_off = rgb(0xb0, 0xa8, 0x98);
    t.name_size = 15.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(gilt_pilaster),
        surface: Surface::Custom(veins),
        picture: Some(capital),
        lettering: Lettering::Custom {
            caption: GILT_DEEP,
            name: carved_name,
            section: gilt_title,
        },
        knobs: Knobs::Custom(sphere_knob),
        windows: Windows::Custom(gilt_fillet),
        button: Some(stone_key),
        lcd_text: GILT_DEEP,
        lcd_muted: rgb(0x58, 0x54, 0x52),
        button_text: rgb(0x3c, 0x39, 0x3c),
        ..crate::skin::gear_style()
    };
    style.display.series = [
        GILT_DEEP,
        rgb(0x1c, 0x44, 0x7c),
        rgb(0x1c, 0x5c, 0x40),
        rgb(0x6c, 0x1c, 0x6c),
        rgb(0x8c, 0x1c, 0x2c),
        rgb(0x3c, 0x3c, 0x40),
    ];
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, rgb(0x7a, 0x56, 0x04), style)
}

/// Broad soft bands of grey drifting through the slab, one of them warmed with gold: each is
/// the same curve laid several times, wide and faint under narrow and a little stronger.
fn veins(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (w, h) = (r.width(), r.height());
    let at = |x: f64, y: f64| pt(r.x0 + w * x, r.y0 + h * y);
    let mut grey = BezPath::new();
    grey.move_to(at(0.02, -0.1));
    grey.curve_to(at(0.16, 0.3), at(0.10, 0.62), at(0.27, 1.1));
    grey.move_to(at(0.46, -0.1));
    grey.curve_to(at(0.52, 0.45), at(0.70, 0.40), at(0.76, 1.1));
    grey.move_to(at(0.82, -0.1));
    grey.curve_to(at(0.86, 0.35), at(0.96, 0.45), at(1.04, 0.62));
    let mut gold = BezPath::new();
    gold.move_to(at(0.28, 1.1));
    gold.curve_to(at(0.38, 0.55), at(0.50, 0.75), at(0.60, -0.1));
    let grey: crate::canvas::Geom = grey.into();
    for (width, alpha) in [(34.0, 0.03), (19.0, 0.04), (8.0, 0.05)] {
        c.stroke(&grey, &round_stroke(width), &solid(with_alpha(VEIN, alpha)));
    }
    let gold: crate::canvas::Geom = gold.into();
    for (width, alpha) in [(18.0, 0.05), (7.0, 0.09)] {
        c.stroke(&gold, &round_stroke(width), &solid(with_alpha(GILT, alpha)));
    }
}

/// A square gilt column: two flutes between capital and base.
fn gilt_pilaster(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(r.x0, r.x1, [GILT_DEEP, GILT_LIGHT, GILT, GILT_DEEP]),
    );
    let mut flutes = BezPath::new();
    for dx in [5.5, 10.5] {
        flutes.move_to(pt(r.x0 + dx, r.y0 + 30.0));
        flutes.line_to(pt(r.x0 + dx, r.y1 - 30.0));
    }
    c.stroke(&flutes.into(), &round_stroke(2.0), &solid(GILT_DEEP));
    for y in [r.y0 + 2.0, r.y1 - 6.0] {
        c.fill_with(Rect::new(r.x0, y, r.x1, y + 4.0), GILT_LIGHT);
    }
}

/// The capital of a column carved in relief: the slab on top, two scrolls joined by a band of
/// eggs, and the fluted shaft going down.
fn capital(c: &mut DisplayList, _: &Theme, area: Rect) {
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let mid = area.center();
    let at = |x: f64, y: f64| mid + Vec2::new(x, y) * k;
    let stone = |y0: f64, y1: f64| {
        vgrad(
            at(0.0, y0).y,
            at(0.0, y1).y,
            rgb(0xfd, 0xfc, 0xfa),
            rgb(0xbc, 0xb8, 0xb4),
        )
    };
    let edge = rgb(0x5a, 0x56, 0x58);
    let shadow = with_alpha(rgb(0x30, 0x20, 0x10), 0.22);
    // The shaft, its flutes shaded on one side and lit on the other.
    let shaft = Rect::from_points(at(-19.0, -4.0), at(19.0, 39.0));
    c.fill_with(
        shaft,
        across(
            shaft.x0,
            shaft.x1,
            [
                rgb(0xb4, 0xb0, 0xac),
                rgb(0xfc, 0xfb, 0xf8),
                rgb(0x9c, 0x98, 0x98),
            ],
        ),
    );
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    for x in [-12.6, -4.2, 4.2, 12.6] {
        dark.move_to(at(x, 8.0));
        dark.line_to(at(x, 39.0));
        light.move_to(at(x + 2.4, 8.0));
        light.line_to(at(x + 2.4, 39.0));
    }
    c.stroke(
        &dark.into(),
        &round_stroke(3.4 * k),
        &solid(rgb(0x8c, 0x88, 0x8a)),
    );
    c.stroke(&light.into(), &round_stroke(1.2 * k), &solid(Color::WHITE));
    // The collar under the scrolls.
    let collar = Rect::from_points(at(-22.0, 0.0), at(22.0, 6.0));
    c.fill_with(RoundedRect::from_rect(collar, 3.0 * k), stone(0.0, 6.0));
    c.stroke_with(RoundedRect::from_rect(collar, 3.0 * k), 0.8, edge);
    // The cushion that joins the scrolls.
    let mut cushion = BezPath::new();
    cushion.move_to(at(-27.0, -28.0));
    cushion.line_to(at(27.0, -28.0));
    cushion.line_to(at(26.0, -13.0));
    cushion.quad_to(at(0.0, 3.0), at(-26.0, -13.0));
    cushion.close_path();
    c.fill_with(cushion.clone(), stone(-28.0, 0.0));
    c.stroke(&cushion.into(), &Stroke::new(0.9), &solid(edge));
    let mut eggs = BezPath::new();
    for x in [-11.0, 0.0, 11.0] {
        eggs.extend(arc_path(at(x, -15.0), 4.6 * k, 0.0, std::f64::consts::PI));
    }
    c.stroke(&eggs.into(), &round_stroke(1.5 * k), &solid(edge));
    for side in [-1.0, 1.0] {
        let eye = at(side * 27.0, -15.0);
        c.fill_with(Circle::new(eye + Vec2::new(1.0, 2.0) * k, 13.0 * k), shadow);
        c.fill_with(Circle::new(eye, 13.0 * k), stone(-28.0, -2.0));
        c.stroke_with(Circle::new(eye, 13.0 * k), 0.9, edge);
        // The spiral of the scroll, winding in to its eye.
        let mut spiral = BezPath::new();
        for i in 0..=56u32 {
            let turn = f64::from(i) / 56.0;
            let a = -std::f64::consts::FRAC_PI_2 - side * turn * 2.2 * std::f64::consts::TAU;
            let p = eye + Vec2::new(a.cos(), a.sin()) * (10.6 - 8.6 * turn) * k;
            if i == 0 {
                spiral.move_to(p);
            } else {
                spiral.line_to(p);
            }
        }
        c.stroke(&spiral.into(), &round_stroke(1.7 * k), &solid(edge));
        c.fill_with(Circle::new(eye, 2.2 * k), GILT);
    }
    // The slab on top, with a fillet of gold.
    let slab = Rect::from_points(at(-39.0, -37.0), at(39.0, -28.0));
    c.fill_with(slab, stone(-37.0, -28.0));
    c.stroke_with(slab, 0.9, edge);
    c.stroke_with(Line::new(at(-37.0, -32.5), at(37.0, -32.5)), 1.6 * k, GILT);
}

/// Letters cut into the stone: a light edge below them.
fn carved_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xd0, 0xb4, 0x6c), Vec2::new(1.0, 1.2));
}

/// A title over a gold rule with a square of gold leaf at its end.
fn gilt_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, GILT_DEEP);
    let y = s.rect.y0 + 10.5;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1 - 6.0, y)),
        1.2,
        GILT,
    );
    let x = s.rect.x1 - 4.0;
    let mut gem = BezPath::new();
    gem.move_to(pt(x - 3.0, y));
    gem.line_to(pt(x, y - 3.0));
    gem.line_to(pt(x + 3.0, y));
    gem.line_to(pt(x, y + 3.0));
    gem.close_path();
    c.fill_with(gem, GILT);
}

/// A sphere of white stone in a gold collar.
fn sphere_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, _: Color) {
    c.stroke(
        &arc_path(at, 17.2, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.8),
        &solid(with_alpha(VEIN, 0.6)),
    );
    if let Some(arc) = value_arc(at, 17.2, n, bipolar) {
        c.stroke(
            &arc.into(),
            &round_stroke(2.8),
            &solid(rgb(0x9c, 0x70, 0x08)),
        );
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 3.0), 13.6),
        with_alpha(rgb(0x30, 0x20, 0x10), 0.28),
    );
    c.fill_with(
        Circle::new(at, 13.6),
        vgrad(at.y - 13.6, at.y + 13.6, GILT_LIGHT, GILT_DEEP),
    );
    c.fill_with(
        Circle::new(at, 11.6),
        Brush::Gradient(
            Gradient::new_radial(at - Vec2::new(4.0, 5.0), 20.0_f32)
                .with_stops([t.knob_top, t.knob_bottom]),
        ),
    );
    let mut vein = BezPath::new();
    vein.move_to(at + Vec2::new(-10.0, 3.0));
    vein.quad_to(at + Vec2::new(-2.0, 2.0), at + Vec2::new(1.0, 10.0));
    c.stroke(
        &vein.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(VEIN, 0.55)),
    );
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 10.6, n)).into(),
        &round_stroke(2.6),
        &solid(t.knob_pointer),
    );
}

fn gilt_fillet(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(1.4), 2.0),
        2.4,
        vgrad(r.y0, r.y1, GILT_LIGHT, rgb(0x8c, 0x68, 0x14)),
    );
    c.stroke_with(RoundedRect::from_rect(r.inset(-1.8), 1.0), 0.7, GILT);
}

/// A small slab of the same stone with a gilt edge.
fn stone_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.6, 2.0), 3.0),
        with_alpha(rgb(0x30, 0x20, 0x10), 0.25),
    );
    c.fill_with(
        RoundedRect::from_rect(r, 3.0),
        vgrad(r.y0, r.y1, t.button, rgb(0xdc, 0xd8, 0xd2)),
    );
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 0.9, GILT);
}
