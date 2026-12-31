//! The skins of the Spectrum: Hardware, Synthwave and Prism.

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
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.spectrum";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Prism => Some(prism()),
        _ => None,
    }
}

// ---- Hardware: a cream laboratory analyser ----

const BAKELITE: Color = rgb(0x2a, 0x1c, 0x12);
const PEN: Color = rgb(0x0c, 0x58, 0x2c);
const ENGRAVED: Color = rgb(0x6c, 0x5c, 0x3c);

/// Cream enamel, a pale green chart screen, pointer knobs of bakelite and aluminium rack handles.
fn hardware() -> Look {
    let top = rgb(0xec, 0xe4, 0xc8);
    let mut t = skin_base(
        top,
        rgb(0xd6, 0xcc, 0xa8),
        rgb(0x1c, 0x14, 0x0c),
        rgb(0x34, 0x2a, 0x1c),
        rgb(0x8c, 0x90, 0x94),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = BAKELITE.with_alpha(0.75);
    t.lcd = rgb(0xe6, 0xf2, 0xdc);
    t.button = BAKELITE;
    t.knob_top = rgb(0x4c, 0x36, 0x24);
    t.knob_bottom = rgb(0x18, 0x0e, 0x08);
    t.knob_track = rgb(0x6c, 0x60, 0x44);
    let mut style = PanelStyle {
        ears: Ears::Custom(rack_handle),
        surface: Surface::Custom(lab_plate),
        picture: Some(tuning_fork),
        knobs: Knobs::Custom(pointer_knob),
        windows: Windows::Custom(tube_bezel),
        button: Some(bakelite_key),
        lcd_text: rgb(0x0a, 0x34, 0x1c),
        lcd_muted: rgb(0x2c, 0x5c, 0x3c),
        button_text: rgb(0xf8, 0xf0, 0xd8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = PEN;
    style.display.series[1] = rgb(0x0c, 0x4c, 0x8c);
    style.display.series[2] = rgb(0x8c, 0x1c, 0x5c);
    style.display.series[3] = rgb(0x50, 0x2c, 0x80);
    style.display.series[4] = rgb(0x84, 0x24, 0x10);
    style.display.series[5] = rgb(0x58, 0x48, 0x08);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x14, 0x5c, 0x40), style)
}

fn lab_plate(c: &mut DisplayList, _: &Theme, r: Rect) {
    // A folded strip has no room for it.
    if r.height() < 60.0 {
        return;
    }
    // Ventilation holes punched into the empty right of the foot.
    let (mut holes, mut lips) = (BezPath::new(), BezPath::new());
    for row in 0..5u32 {
        for col in 0..15u32 {
            let x = 496.0 + f64::from(col) * 15.0 + f64::from(row % 2) * 7.5;
            let y = r.y0 + 312.0 + f64::from(row) * 12.0;
            holes.move_to(pt(x, y));
            holes.line_to(pt(x + 0.1, y));
            lips.move_to(pt(x, y + 1.0));
            lips.line_to(pt(x + 0.1, y + 1.0));
        }
    }
    c.stroke(
        &lips.into(),
        &round_stroke(6.4),
        &solid(with_alpha(Color::WHITE, 0.7)),
    );
    c.stroke(
        &holes.into(),
        &round_stroke(5.6),
        &solid(rgb(0x5c, 0x50, 0x34)),
    );
    // An engraved frame round the whole front.
    c.stroke_with(
        RoundedRect::new(104.0, r.y0 + 3.0, r.x1 - 22.0, r.y1 - 4.0, 5.0),
        0.8,
        with_alpha(ENGRAVED, 0.45),
    );
}

/// An aluminium grab handle on a rack end.
fn rack_handle(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [rgb(0xc4, 0xc8, 0xcc), t.ear, rgb(0x6c, 0x70, 0x76)],
        ),
    );
    let cx = r.center().x;
    let (a, b) = (r.y0 + r.height() * 0.2, r.y1 - r.height() * 0.2);
    let bar = Line::new(pt(cx, a), pt(cx, b));
    c.stroke(
        &bar.into(),
        &round_stroke(9.0),
        &solid(with_alpha(Color::BLACK, 0.4)),
    );
    c.stroke(
        &bar.into(),
        &round_stroke(7.0),
        &solid(rgb(0xa8, 0xac, 0xb2)),
    );
    c.stroke(
        &Line::new(pt(cx - 1.6, a), pt(cx - 1.6, b)).into(),
        &round_stroke(1.8),
        &solid(rgb(0xf4, 0xf6, 0xf8)),
    );
    for y in [a, b] {
        c.fill_with(Circle::new(pt(cx, y), 5.6), rgb(0x4c, 0x50, 0x56));
        c.fill_with(Circle::new(pt(cx, y), 2.2), rgb(0xd8, 0xda, 0xde));
    }
}

/// An engraved drawing of the laboratory's tuning fork on its box, ringing.
fn tuning_fork(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let cx = area.center().x;
    let y = |f: f64| area.y0 + h * f;
    // The paper plate it is drawn on.
    let plate = RoundedRect::new(area.x0 + 2.0, y(0.02), area.x1 - 2.0, y(0.98), 4.0);
    c.fill_with(plate, rgb(0xf8, 0xf2, 0xdc));
    c.stroke_with(plate, 1.2, ENGRAVED);
    // The waves of sound either side of the tines.
    let mut waves = BezPath::new();
    for k in 0..3u32 {
        let reach = 19.0 + f64::from(k) * 6.5;
        for side in [-1.0, 1.0] {
            waves.move_to(pt(cx + side * reach, y(0.09)));
            waves.quad_to(
                pt(cx + side * (reach + 8.0), y(0.23)),
                pt(cx + side * reach, y(0.37)),
            );
        }
    }
    c.stroke(
        &waves.into(),
        &round_stroke(1.0),
        &solid(with_alpha(ENGRAVED, 0.75)),
    );
    // The fork: two tines, the yoke and the stem, in steel.
    let mut fork = BezPath::new();
    fork.move_to(pt(cx - 11.0, y(0.06)));
    fork.line_to(pt(cx - 11.0, y(0.4)));
    fork.curve_to(
        pt(cx - 11.0, y(0.49)),
        pt(cx + 11.0, y(0.49)),
        pt(cx + 11.0, y(0.4)),
    );
    fork.line_to(pt(cx + 11.0, y(0.06)));
    fork.move_to(pt(cx, y(0.47)));
    fork.line_to(pt(cx, y(0.63)));
    let fork: crate::canvas::Geom = fork.into();
    c.stroke(&fork, &Stroke::new(8.0), &solid(rgb(0x34, 0x38, 0x3c)));
    c.stroke(&fork, &Stroke::new(5.4), &solid(rgb(0xa4, 0xac, 0xb4)));
    c.stroke(&fork, &Stroke::new(1.4), &solid(rgb(0xf4, 0xf8, 0xfa)));
    // The resonance box, its open end to the front.
    let wood = Rect::new(area.x0 + 10.0, y(0.63), area.x1 - 10.0, y(0.78));
    c.fill_with(
        wood,
        vgrad(
            wood.y0,
            wood.y1,
            rgb(0xac, 0x68, 0x30),
            rgb(0x5c, 0x30, 0x14),
        ),
    );
    let mouth = wood.inset((-9.0, -7.0));
    c.fill_with(mouth, rgb(0x1c, 0x0c, 0x04));
    let mut grain = BezPath::new();
    for f in [0.2, 0.55, 0.85] {
        let gy = wood.y0 + wood.height() * f;
        grain.move_to(pt(wood.x0 + 2.0, gy));
        grain.quad_to(pt(cx, gy - 3.0), pt(wood.x1 - 2.0, gy + 1.0));
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::WHITE, 0.18)),
    );
    c.stroke_with(wood, 0.9, BAKELITE);
    for x in [wood.x0 + 3.0, wood.x1 - 11.0] {
        c.fill_with(Rect::new(x, wood.y1, x + 8.0, wood.y1 + 5.0), BAKELITE);
    }
    // The figure's caption strip: a sine of the note, drawn by hand.
    let base = y(0.89);
    let mut sine = BezPath::new();
    sine.move_to(pt(area.x0 + 10.0, base));
    let mut x = area.x0 + 10.0;
    let step = (w - 20.0) / 6.0;
    let mut up = -1.0;
    for _ in 0..6 {
        sine.quad_to(pt(x + step / 2.0, base + up * 13.0), pt(x + step, base));
        x += step;
        up = -up;
    }
    c.stroke(&sine.into(), &round_stroke(1.3), &solid(BAKELITE));
    c.stroke(
        &Line::new(pt(area.x0 + 8.0, base), pt(area.x1 - 8.0, base)).into(),
        &Stroke::new(0.6),
        &solid(ENGRAVED),
    );
}

/// A bakelite pointer knob on a printed scale.
fn pointer_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let f = f64::from(i) / 10.0;
        ticks.move_to(on(at, 17.2, f));
        ticks.line_to(on(at, if i.is_multiple_of(5) { 20.0 } else { 18.8 }, f));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(1.8), &solid(accent));
    }
    let a = KNOB_START + n * KNOB_SWEEP;
    let dir = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-dir.y, dir.x);
    let head = polygon(&[
        at + dir * 15.0,
        at + dir * 4.0 + side * 8.0,
        at - dir * 8.0 + side * 7.0,
        at - dir * 8.0 - side * 7.0,
        at + dir * 4.0 - side * 8.0,
    ]);
    let shadow = Vec2::new(1.0, 2.8);
    c.fill_with(
        Circle::new(at + shadow, 10.6),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(at, 10.6),
        vgrad(at.y - 10.6, at.y + 10.6, t.knob_top, t.knob_bottom),
    );
    c.fill_with(
        head.clone(),
        vgrad(at.y - 12.0, at.y + 12.0, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(head, 0.8, with_alpha(Color::WHITE, 0.3));
    c.stroke(
        &Line::new(at + dir * 2.0, at + dir * 13.0).into(),
        &round_stroke(2.0),
        &solid(Color::WHITE),
    );
    c.fill_with(Circle::new(at - dir * 3.0, 2.4), rgb(0xb4, 0xb8, 0xbc));
}

/// The rounded mask of a chart screen in a brown bakelite surround.
fn tube_bezel(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 7.0), 3.0, BAKELITE);
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(2.0, 2.0), 9.0),
        0.9,
        rgb(0x9c, 0x8c, 0x64),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-2.0), 6.0),
        1.0,
        with_alpha(PEN, 0.3),
    );
}

fn bakelite_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r, 4.0),
        vgrad(r.y0, r.y1, mix(t.button, Color::WHITE, 0.08), t.button),
    );
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 1.0, rgb(0x9c, 0x8c, 0x64));
}

// ---- Synthwave: a wall of falling bars ----

const LIME: Color = rgb(0x8c, 0xff, 0x5c);
const TURQUOISE: Color = rgb(0x28, 0xe8, 0xd0);
const ULTRA: Color = rgb(0x7c, 0x5c, 0xff);

/// A curtain of neon bars falling in a midnight hall with a shining floor.
fn synthwave() -> Look {
    let top = rgb(0x04, 0x08, 0x24);
    let mut t = skin_base(
        top,
        rgb(0x14, 0x06, 0x34),
        rgb(0xf0, 0xfa, 0xff),
        rgb(0xc4, 0xd4, 0xf0),
        rgb(0x02, 0x04, 0x12),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xb0, 0xc8, 0xe8);
    t.screw_dark = rgb(0x34, 0x44, 0x6c);
    t.lcd = rgb(0x01, 0x03, 0x10);
    t.button = rgb(0x08, 0x0c, 0x30);
    t.knob_top = rgb(0x16, 0x22, 0x54);
    t.knob_bottom = rgb(0x04, 0x06, 0x1a);
    t.knob_track = rgb(0x02, 0x03, 0x10);
    t.led_off = rgb(0x1c, 0x34, 0x48);
    t.section_line = TURQUOISE.with_alpha(0.75);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(bar_ear),
        surface: Surface::Custom(floor_grid),
        picture: Some(falling_bars),
        lettering: Lettering::Neon {
            title: LIME,
            shadow: ULTRA,
        },
        knobs: Knobs::Custom(segment_knob),
        windows: Windows::Custom(bracket_window),
        button: Some(neon_key),
        lcd_text: LIME,
        lcd_muted: rgb(0x58, 0xb0, 0xe8),
        button_text: rgb(0xec, 0xfc, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = LIME;
    style.display.series[1] = rgb(0xd0, 0x8c, 0xff);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, TURQUOISE, style)
}

fn floor_grid(c: &mut DisplayList, _: &Theme, r: Rect) {
    // A floor running into the distance on the empty right of the foot.
    let horizon = r.y0 + 304.0;
    let vanish = pt(610.0, horizon);
    let mut grid = BezPath::new();
    for i in -7..=7 {
        let x = f64::from(i);
        grid.move_to(pt(vanish.x + x * 9.0, horizon));
        grid.line_to(pt(vanish.x + x * 30.0, r.y1));
    }
    let mut y = horizon;
    let mut step = 4.0;
    while y < r.y1 {
        let spread = 66.0 + (y - horizon) * 1.3;
        grid.move_to(pt(vanish.x - spread, y));
        grid.line_to(pt(vanish.x + spread, y));
        y += step;
        step *= 1.32;
    }
    c.stroke(
        &grid.into(),
        &Stroke::new(0.9),
        &vgrad(
            horizon,
            r.y1,
            with_alpha(ULTRA, 0.15),
            with_alpha(ULTRA, 0.8),
        ),
    );
    c.stroke_with(
        Line::new(pt(vanish.x - 74.0, horizon), pt(vanish.x + 74.0, horizon)),
        1.2,
        with_alpha(TURQUOISE, 0.8),
    );
}

/// The colour at `f` of the way down a bar.
fn fall_color(f: f64) -> Color {
    if f < 0.5 {
        mix(ULTRA, TURQUOISE, (f * 2.0) as f32)
    } else {
        mix(TURQUOISE, LIME, (f * 2.0 - 1.0) as f32)
    }
}

/// Bars of blocks hanging from the dark, each of its own length, a drop falling under it, and
/// their reflection in the floor.
fn falling_bars(c: &mut DisplayList, _: &Theme, area: Rect) {
    const BARS: usize = 9;
    const BANDS: usize = 7;
    let h = area.height();
    let pitch = area.width() / BARS as f64;
    let floor = area.y0 + h * 0.8;
    let longs = [0.46, 0.66, 0.54, 0.9, 0.74, 0.97, 0.6, 0.78, 0.42];
    let mut bands: [BezPath; BANDS] = std::array::from_fn(|_| BezPath::new());
    let mut drops = BezPath::new();
    let mut heads = BezPath::new();
    let mut mirror = BezPath::new();
    for (i, long) in longs.into_iter().enumerate() {
        let x = area.x0 + pitch * (i as f64 + 0.5);
        let end = area.y0 + (floor - area.y0) * long * 0.92;
        let mut y = area.y0;
        while y + 4.0 < end {
            let f = (y - area.y0) / (floor - area.y0);
            let band = ((f * BANDS as f64) as usize).min(BANDS - 1);
            bands[band].move_to(pt(x, y));
            bands[band].line_to(pt(x, y + 4.0));
            y += 6.4;
        }
        heads.move_to(pt(x, y));
        heads.line_to(pt(x, y + 4.0));
        let fall = y + 12.0 + (i * 7 % 17) as f64;
        if fall < floor - 4.0 {
            drops.move_to(pt(x, fall));
            drops.line_to(pt(x, fall + 0.1));
        }
        mirror.move_to(pt(x, floor + 5.0));
        mirror.line_to(pt(x, floor + 5.0 + (y - area.y0) * 0.2));
    }
    for (k, band) in bands.into_iter().enumerate() {
        let ink = fall_color(k as f64 / (BANDS - 1) as f64);
        c.stroke(&band.into(), &Stroke::new(pitch - 2.6), &solid(ink));
    }
    c.stroke(
        &heads.into(),
        &Stroke::new(pitch - 2.6),
        &solid(rgb(0xf4, 0xff, 0xf4)),
    );
    c.stroke(&drops.into(), &round_stroke(3.6), &solid(LIME));
    c.stroke(
        &mirror.into(),
        &Stroke::new(pitch - 2.6),
        &vgrad(
            floor,
            area.y1,
            with_alpha(TURQUOISE, 0.55),
            with_alpha(TURQUOISE, 0.0),
        ),
    );
    c.stroke_with(
        Line::new(pt(area.x0, floor + 2.0), pt(area.x1, floor + 2.0)),
        1.4,
        TURQUOISE,
    );
}

fn bar_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let cx = r.center().x;
    let long = r.height();
    let mut y = r.y0 + 2.0;
    let mut lit = [BezPath::new(), BezPath::new(), BezPath::new()];
    while y < r.y1 - 4.0 {
        let k = (((y - r.y0) / long) * 3.0) as usize;
        let p = &mut lit[k.min(2)];
        p.move_to(pt(cx - 4.0, y));
        p.line_to(pt(cx + 4.0, y));
        y += 7.0;
    }
    for (p, ink) in lit.into_iter().zip([ULTRA, TURQUOISE, LIME]) {
        c.stroke(&p.into(), &Stroke::new(2.0), &solid(with_alpha(ink, 0.6)));
    }
}

/// A ring of blocks lit up to the value round a dark cap.
fn segment_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    const SEGMENTS: u32 = 15;
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    let (mut lit, mut dim) = (BezPath::new(), BezPath::new());
    for i in 0..SEGMENTS {
        let f = (f64::from(i) + 0.5) / f64::from(SEGMENTS);
        let p = if f >= a - 0.02 && f <= b + 0.02 {
            &mut lit
        } else {
            &mut dim
        };
        p.move_to(on(at, 13.8, f));
        p.line_to(on(at, 18.6, f));
    }
    c.stroke(
        &dim.into(),
        &Stroke::new(3.0),
        &solid(with_alpha(ULTRA, 0.35)),
    );
    c.stroke(&lit.into(), &Stroke::new(3.0), &solid(accent));
    c.fill_with(
        Circle::new(at, 11.4),
        vgrad(at.y - 11.4, at.y + 11.4, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(at, 11.4), 1.0, ULTRA);
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 9.6, n)).into(),
        &round_stroke(2.6),
        &solid(LIME),
    );
}

/// Four bright corner brackets round a thin line.
fn bracket_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r, 0.8, with_alpha(ULTRA, 0.8));
    let k = (r.height() * 0.3).min(12.0);
    let out = r.inflate(1.8, 1.8);
    let mut corners = BezPath::new();
    for (x, y, dx, dy) in [
        (out.x0, out.y0, 1.0, 1.0),
        (out.x1, out.y0, -1.0, 1.0),
        (out.x0, out.y1, 1.0, -1.0),
        (out.x1, out.y1, -1.0, -1.0),
    ] {
        corners.move_to(pt(x, y + dy * k));
        corners.line_to(pt(x, y));
        corners.line_to(pt(x + dx * k, y));
    }
    c.stroke(&corners.into(), &Stroke::new(1.8), &solid(TURQUOISE));
}

fn neon_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r, t.button);
    c.stroke_with(r, 1.0, TURQUOISE);
}

// ---- Prism ----

/// The tints light takes in the crystal, in no order of the spectrum.
const ROSE: Color = rgb(0xff, 0x8c, 0xc0);
const AQUA: Color = rgb(0x6c, 0xf0, 0xdc);
const HONEY: Color = rgb(0xff, 0xd0, 0x7c);
const IRIS: Color = rgb(0xac, 0x90, 0xff);
const SKY: Color = rgb(0x84, 0xc4, 0xff);
const ICE: Color = rgb(0xe8, 0xf2, 0xff);
/// The sheen along an edge of cut glass.
const SHEEN: [Color; 3] = [AQUA, IRIS, ROSE];

/// Violet-grey stone, a cluster of crystal and the patches of coloured light it scatters.
fn prism() -> Look {
    let top = rgb(0x44, 0x3e, 0x56);
    let mut t = skin_base(
        top,
        rgb(0x24, 0x20, 0x34),
        rgb(0xfc, 0xfa, 0xff),
        rgb(0xe0, 0xda, 0xee),
        rgb(0x1a, 0x16, 0x26),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.warning = rgb(0xff, 0xdc, 0x8c);
    t.section_line = ICE.with_alpha(0.4);
    t.screw_light = rgb(0xf4, 0xf0, 0xff);
    t.screw_dark = rgb(0x6c, 0x64, 0x84);
    t.lcd = rgb(0x12, 0x0e, 0x20);
    t.button = rgb(0x22, 0x1c, 0x34);
    t.knob_top = rgb(0x8c, 0x84, 0xac);
    t.knob_bottom = rgb(0x2c, 0x26, 0x44);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(shard_ear),
        surface: Surface::Custom(caustics),
        picture: Some(crystal_cluster),
        lettering: Lettering::Custom {
            caption: AQUA,
            name: glint_name,
            section: sheen_title,
        },
        knobs: Knobs::Custom(gem_knob),
        windows: Windows::Custom(cut_window),
        button: Some(cut_key),
        lcd_text: ICE,
        lcd_muted: rgb(0xa8, 0x9c, 0xd0),
        button_text: rgb(0xf8, 0xf4, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = ICE;
    style.display.series[1] = ROSE;
    style.display.series[2] = AQUA;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0xc4, 0xb0, 0xff), style)
}

/// A soft pool of light at `at`, a little uneven and drawn out along `lean`: faint skins one
/// inside the other, so that its edge dies away into the stone.
fn patch(c: &mut DisplayList, at: Point, long: f64, lean: f64, ink: Color, strength: f32) {
    let seed = at.x as u64 * 7 + at.y as u64;
    let place = Affine::translate(at.to_vec2())
        * Affine::rotate(lean)
        * Affine::scale_non_uniform(1.0, 0.5);
    for k in [1.15, 0.98, 0.81, 0.64, 0.47, 0.3] {
        let pool = place * crate::skin_paint::contour(Point::ZERO, long * k, 0.08, seed);
        c.fill_with(pool, with_alpha(ink, strength * 0.34));
    }
}

/// Caustics: patches of light of many tints lying every which way over the stone.
fn caustics(c: &mut DisplayList, _: &Theme, r: Rect) {
    // A folded strip keeps the plain stone.
    if r.height() < 60.0 {
        return;
    }
    // (x, y, length, lean, tint, strength); the bright ones are in the empty foot.
    for (x, y, long, lean, ink, strength) in [
        (512.0, 322.0, 34.0, -0.5, AQUA, 0.14),
        (566.0, 352.0, 26.0, 0.7, ROSE, 0.15),
        (548.0, 318.0, 20.0, 2.3, HONEY, 0.13),
        (648.0, 334.0, 44.0, -0.2, IRIS, 0.16),
        (700.0, 290.0, 24.0, 1.1, SKY, 0.13),
        (712.0, 356.0, 30.0, -0.9, HONEY, 0.11),
        (470.0, 360.0, 22.0, 0.2, SKY, 0.11),
        (730.0, 240.0, 26.0, -1.2, AQUA, 0.09),
        (320.0, 368.0, 40.0, 0.1, IRIS, 0.06),
        (210.0, 204.0, 60.0, -0.4, SKY, 0.035),
        (560.0, 190.0, 50.0, 0.5, ROSE, 0.035),
    ] {
        patch(c, pt(x, y), long, lean, ink, strength);
    }
}

/// One column of crystal from the middle of its foot, leaning, with a pointed cut head.
fn column(c: &mut DisplayList, foot: Point, half: f64, tall: f64, lean: f64, tint: Color) {
    let up = Vec2::new(lean.sin(), -lean.cos());
    let side = Vec2::new(lean.cos(), lean.sin()) * half;
    let neck = foot + up * tall;
    let tip = foot + up * (tall + half * 1.3) - side * 0.15;
    let ridge = -0.3;
    let faces = [(-1.0, ridge, 0.82), (ridge, 0.55, 0.55), (0.55, 1.0, 0.32)];
    for (a, b, strength) in faces {
        let shaft = polygon(&[
            foot + side * a,
            neck + side * a,
            neck + side * b,
            foot + side * b,
        ]);
        c.fill_with(
            shaft,
            vgrad(
                neck.y,
                foot.y,
                mix(rgb(0x2c, 0x26, 0x44), tint, strength),
                mix(rgb(0x2c, 0x26, 0x44), tint, strength * 0.4),
            ),
        );
        c.fill_with(
            polygon(&[neck + side * a, tip, neck + side * b]),
            mix(
                rgb(0x2c, 0x26, 0x44),
                mix(tint, Color::WHITE, 0.35),
                strength,
            ),
        );
    }
    let mut edges = BezPath::new();
    for k in [-1.0, ridge, 0.55, 1.0] {
        edges.move_to(foot + side * k);
        edges.line_to(neck + side * k);
        edges.line_to(tip);
    }
    edges.move_to(neck - side);
    edges.line_to(neck + side * ridge);
    edges.line_to(neck + side * 0.55);
    edges.line_to(neck + side);
    c.stroke(
        &edges.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(ICE, 0.75)),
    );
}

/// A cluster of crystal columns growing from its rock.
fn crystal_cluster(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let p = |fx: f64, fy: f64| pt(area.x0 + w * fx, area.y0 + h * fy);
    patch(c, p(0.3, 0.16), 24.0, -0.6, AQUA, 0.12);
    patch(c, p(0.74, 0.3), 20.0, 0.8, ROSE, 0.13);
    patch(c, p(0.2, 0.45), 16.0, 0.3, HONEY, 0.12);
    column(c, p(0.3, 0.84), w * 0.1, h * 0.34, -0.42, ROSE);
    column(c, p(0.72, 0.85), w * 0.11, h * 0.4, 0.36, AQUA);
    column(c, p(0.5, 0.86), w * 0.17, h * 0.58, -0.05, IRIS);
    column(c, p(0.3, 0.9), w * 0.11, h * 0.2, -0.2, SKY);
    column(c, p(0.68, 0.91), w * 0.09, h * 0.16, 0.12, HONEY);
    // The rock it grows from, broken into flat faces.
    c.fill_with(
        polygon(&[
            p(0.04, 0.97),
            p(0.14, 0.84),
            p(0.4, 0.87),
            p(0.6, 0.83),
            p(0.88, 0.86),
            p(0.97, 0.97),
        ]),
        rgb(0x18, 0x14, 0x24),
    );
    for (face, shade) in [
        ([p(0.14, 0.84), p(0.4, 0.87), p(0.26, 0.97)], 0x44),
        ([p(0.6, 0.83), p(0.88, 0.86), p(0.7, 0.95)], 0x3a),
        ([p(0.4, 0.87), p(0.6, 0.83), p(0.52, 0.97)], 0x2e),
    ] {
        c.fill_with(polygon(&face), rgb(shade, shade - 6, shade + 16));
    }
    // Glints on two of the heads.
    let mut stars = BezPath::new();
    for (at, k) in [(p(0.45, 0.21), 8.0), (p(0.86, 0.45), 5.0)] {
        stars.move_to(at - Vec2::new(k, 0.0));
        stars.line_to(at + Vec2::new(k, 0.0));
        stars.move_to(at - Vec2::new(0.0, k));
        stars.line_to(at + Vec2::new(0.0, k));
    }
    c.stroke(&stars.into(), &round_stroke(1.0), &solid(Color::WHITE));
}

/// An end set with flat shards.
fn shard_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let mut y = r.y0;
    let mut i = 0usize;
    while y < r.y1 {
        let ink = [IRIS, AQUA, ROSE, SKY, HONEY][i * 3 % 5];
        let (a, b) = (r.x0 + 2.0, r.x1 - 2.0);
        let mid = if i.is_multiple_of(2) {
            a + 3.0
        } else {
            b - 3.0
        };
        c.fill_with(
            polygon(&[
                pt(a, y + 8.0),
                pt(mid, y),
                pt(b, y + 14.0),
                pt(mid, y + 30.0),
            ]),
            with_alpha(ink, 0.34),
        );
        y += 34.0;
        i += 1;
    }
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.0,
        with_alpha(ICE, 0.45),
    );
}

fn glint_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x7c, 0x60, 0xc8), Vec2::new(1.3, 1.3));
}

/// A title over an edge of cut glass.
fn sheen_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        1.4,
        across(s.rect.x0, s.rect.x1, SHEEN),
    );
}

/// A gem cut with eight sides, in a ring that lights up to the value.
fn gem_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.6),
        &solid(with_alpha(ICE, 0.18)),
    );
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.8), &solid(accent));
    }
    let corner = |i: u32, r: f64| {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_4 + 0.39;
        at + Vec2::new(a.cos(), a.sin()) * r
    };
    for i in 0..8u32 {
        let shade = [0.2, 0.08, 0.0, 0.15, 0.4, 0.62, 0.55, 0.38][i as usize];
        c.fill_with(
            polygon(&[
                corner(i, 13.4),
                corner(i + 1, 13.4),
                corner(i + 1, 8.0),
                corner(i, 8.0),
            ]),
            mix(t.knob_bottom, t.knob_top, shade * 1.6),
        );
    }
    let table: Vec<Point> = (0..8).map(|i| corner(i, 8.0)).collect();
    c.fill_with(
        polygon(&table),
        vgrad(at.y - 8.0, at.y + 8.0, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(polygon(&table), 0.7, with_alpha(ICE, 0.6));
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 12.0, n)).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// A window with its corners cut, as a stone is.
fn cut_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    let out = r.inflate(0.8, 0.8);
    let k = (r.height() * 0.22).min(6.0);
    c.stroke_with(
        polygon(&[
            pt(out.x0 + k, out.y0),
            pt(out.x1 - k, out.y0),
            pt(out.x1, out.y0 + k),
            pt(out.x1, out.y1 - k),
            pt(out.x1 - k, out.y1),
            pt(out.x0 + k, out.y1),
            pt(out.x0, out.y1 - k),
            pt(out.x0, out.y0 + k),
        ]),
        1.3,
        across(r.x0, r.x1, SHEEN),
    );
}

fn cut_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let k = (r.height() * 0.3).min(5.0);
    let shape = polygon(&[
        pt(r.x0 + k, r.y0),
        pt(r.x1 - k, r.y0),
        pt(r.x1, r.y0 + k),
        pt(r.x1, r.y1 - k),
        pt(r.x1 - k, r.y1),
        pt(r.x0 + k, r.y1),
        pt(r.x0, r.y1 - k),
        pt(r.x0, r.y0 + k),
    ]);
    c.fill_with(shape.clone(), t.button);
    c.stroke_with(shape, 1.0, with_alpha(ICE, 0.65));
}
