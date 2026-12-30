//! The skins of the Poly Synth: Hardware, Synthwave and Aurora.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, rgb, skin_base,
};
use crate::skin_paint::scatter;
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.poly-synth";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Aurora => Some(aurora()),
        _ => None,
    }
}

/// The point at `r` from `center` at the normalized knob position `n`.
fn on_sweep(center: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The arc of a knob's value at `r`, from the bottom of its range (its middle when bipolar).
fn value_arc(center: Point, r: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    (b - a > 1e-4).then(|| arc_path(center, r, KNOB_START + a * KNOB_SWEEP, (b - a) * KNOB_SWEEP))
}

// Hardware: midnight-blue painted steel between walnut cheeks, ivory-capped knobs.

/// The cream of the printing, the caps and the keys.
const IVORY: Color = rgb(0xee, 0xe4, 0xca);
/// The brass of the arcs and the lamps.
const BRASS: Color = rgb(0xe8, 0xa6, 0x40);

fn hardware() -> Look {
    let top = rgb(0x22, 0x31, 0x5c);
    let mut t = skin_base(
        top,
        rgb(0x15, 0x1f, 0x3e),
        rgb(0xf3, 0xec, 0xd8),
        rgb(0xd0, 0xc9, 0xb5),
        rgb(0x3c, 0x22, 0x12),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.knob_track = rgb(0x08, 0x0c, 0x1a);
    t.button = rgb(0x0e, 0x14, 0x2a);
    t.lcd = rgb(0x0a, 0x0f, 0x20);
    let style = PanelStyle {
        ears: Ears::Custom(walnut_cheek),
        surface: Surface::Custom(blue_paint),
        picture: Some(vents_and_keys),
        knobs: Knobs::Custom(ivory_knob),
        ..crate::skin::gear_style()
    };
    Look::new(t, BRASS, style)
}

/// A rounded walnut cheek: lit on its crown, dark against the steel.
fn walnut_cheek(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let crown = if left { 0.35 } else { 0.65 };
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                (0.0, rgb(0x2a, 0x15, 0x0a)),
                (crown, rgb(0x87, 0x52, 0x2c)),
                (1.0, rgb(0x2a, 0x15, 0x0a)),
            ]),
        ),
    );
    let mut grain = BezPath::new();
    for (i, d) in [3.0, 6.5, 9.0, 12.0].into_iter().enumerate() {
        let x = r.x0 + d;
        let bend = if (i % 2 == 0) == left { 3.0 } else { -3.0 };
        grain.move_to(pt(x, r.y0));
        grain.curve_to(
            pt(x + bend, r.height() * 0.25),
            pt(x - bend, r.height() * 0.7),
            pt(x + bend * 0.4, r.y1),
        );
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(0.7),
        &solid(Color::from_rgba8(0x1a, 0x0a, 0x03, 130)),
    );
}

/// The speckle of the paint and the light falling on it from above.
fn blue_paint(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    for (i, at) in scatter(r, (r.area() / 420.0) as u32, 11)
        .into_iter()
        .enumerate()
    {
        let path = if i % 2 == 0 { &mut light } else { &mut dark };
        path.move_to(at);
        path.line_to(at + Vec2::new(0.9, 0.0));
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(Color::WHITE, 0.09)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(Color::BLACK, 0.2)),
    );
    let gloss = Rect::new(r.x0, r.y0, r.x1, r.y0 + r.height().min(90.0));
    c.fill_with(
        gloss,
        vgrad(
            gloss.y0,
            gloss.y1,
            with_alpha(Color::WHITE, 0.06),
            with_alpha(Color::WHITE, 0.0),
        ),
    );
}

/// Stamped louvres, the two performance wheels, a lamp for each of five voices and a short
/// keyboard on red felt.
fn vents_and_keys(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let keys_h = (area.height() * 0.2).clamp(14.0, 64.0);
    let keys = Rect::new(cx - 36.0, area.y1 - keys_h - 6.0, cx + 36.0, area.y1 - 6.0);
    // The wheels, where there is room for them above the lamps.
    let wheels = Rect::new(cx - 27.0, keys.y0 - 98.0, cx + 27.0, keys.y0 - 42.0);
    let room = wheels.y0 > area.y0 + 50.0;
    if room {
        for (x, at) in [(cx - 16.0, 0.3), (cx + 16.0, 0.55)] {
            let slot = Rect::new(x - 10.0, wheels.y0, x + 10.0, wheels.y1);
            c.fill_with(slot.inflate(1.5, 1.5), rgb(0x07, 0x0b, 0x18));
            c.fill_with(
                slot.inset((-3.0, -2.0)),
                Brush::Gradient(
                    Gradient::new_linear(pt(0.0, slot.y0), pt(0.0, slot.y1)).with_stops([
                        (0.0, rgb(0x0a, 0x0c, 0x14)),
                        (0.45, rgb(0x6a, 0x70, 0x86)),
                        (1.0, rgb(0x0a, 0x0c, 0x14)),
                    ]),
                ),
            );
            let mut ribs = BezPath::new();
            let mut y = slot.y0 + 6.0;
            while y < slot.y1 - 4.0 {
                ribs.move_to(pt(x - 6.0, y));
                ribs.line_to(pt(x + 6.0, y));
                y += 5.0;
            }
            c.stroke(
                &ribs.into(),
                &Stroke::new(1.2),
                &solid(with_alpha(Color::BLACK, 0.55)),
            );
            let mark = slot.y0 + slot.height() * at;
            c.stroke_with(Line::new(pt(x - 6.0, mark), pt(x + 6.0, mark)), 2.2, IVORY);
        }
    }
    // The louvres, pressed out of the steel: a dark slot under a lit lip, widest in the middle.
    let (mut slots, mut lips) = (BezPath::new(), BezPath::new());
    let end = if room {
        wheels.y0 - 20.0
    } else {
        keys.y0 - 40.0
    };
    let top = area.y0 + 16.0;
    let count = (((end - top) / 12.0).floor() + 1.0).clamp(0.0, 12.0) as u32;
    for i in 0..count {
        let y = top + f64::from(i) * 12.0;
        let k = (f64::from(i) + 0.5) / f64::from(count);
        let half = 13.0 + 17.0 * (k * std::f64::consts::PI).sin();
        slots.move_to(pt(cx - half, y));
        slots.line_to(pt(cx + half, y));
        lips.move_to(pt(cx - half, y + 3.6));
        lips.line_to(pt(cx + half, y + 3.6));
    }
    c.stroke(
        &slots.into(),
        &round_stroke(4.6),
        &solid(rgb(0x07, 0x0b, 0x18)),
    );
    c.stroke(
        &lips.into(),
        &round_stroke(1.4),
        &solid(with_alpha(Color::WHITE, 0.3)),
    );
    // Five lamps: the five fingers of a chord.
    let lamp_y = keys.y0 - 24.0;
    if lamp_y > area.y0 {
        for i in 0..5 {
            let at = pt(cx + f64::from(i - 2) * 14.0, lamp_y);
            c.fill_with(Circle::new(at, 6.0), with_alpha(BRASS, 0.18));
            c.fill_with(Circle::new(at, 3.4), BRASS);
            c.fill_with(
                Circle::new(at - Vec2::new(1.0, 1.0), 1.1),
                with_alpha(Color::WHITE, 0.85),
            );
        }
    }
    c.fill_with(keys.inflate(3.0, 4.0), rgb(0x0a, 0x0d, 0x1a));
    c.fill_with(
        Rect::new(keys.x0, keys.y0 - 3.0, keys.x1, keys.y0),
        rgb(0xa8, 0x24, 0x22),
    );
    c.fill_with(
        keys,
        vgrad(keys.y0, keys.y1, IVORY, mix(IVORY, Color::BLACK, 0.18)),
    );
    let w = keys.width() / 8.0;
    let mut gaps = BezPath::new();
    let mut black = BezPath::new();
    for i in 1..8 {
        let x = keys.x0 + w * f64::from(i);
        gaps.move_to(pt(x, keys.y0));
        gaps.line_to(pt(x, keys.y1));
        if !matches!(i, 3 | 7) {
            let (a, b) = (x - w * 0.3, x + w * 0.3);
            let y1 = keys.y0 + keys.height() * 0.6;
            black.move_to(pt(a, keys.y0));
            black.line_to(pt(b, keys.y0));
            black.line_to(pt(b, y1));
            black.line_to(pt(a, y1));
            black.close_path();
        }
    }
    c.stroke(
        &gaps.into(),
        &Stroke::new(0.8),
        &solid(rgb(0x6a, 0x60, 0x4c)),
    );
    c.fill(&black.into(), &solid(rgb(0x10, 0x11, 0x18)));
}

/// A knurled blue-black skirt under an ivory cap, inside printed ticks.
fn ivory_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    const SKIRT: f64 = 13.6;
    let mut ticks = BezPath::new();
    for i in 0..=6u32 {
        let k = f64::from(i) / 6.0;
        ticks.move_to(on_sweep(at, 17.4, k));
        ticks.line_to(on_sweep(at, 19.4, k));
    }
    c.stroke(&ticks.into(), &Stroke::new(1.0), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 2.8), SKIRT),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, SKIRT),
        vgrad(
            at.y - SKIRT,
            at.y + SKIRT,
            rgb(0x34, 0x39, 0x4a),
            rgb(0x08, 0x0a, 0x12),
        ),
    );
    let mut knurl = BezPath::new();
    for i in 0..24u32 {
        let a = f64::from(i) * std::f64::consts::PI / 12.0;
        let d = Vec2::new(a.cos(), a.sin());
        knurl.move_to(at + d * 11.0);
        knurl.line_to(at + d * 13.2);
    }
    c.stroke(
        &knurl.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::WHITE, 0.22)),
    );
    c.fill_with(
        Circle::new(at, 9.8),
        vgrad(
            at.y - 9.8,
            at.y + 9.8,
            rgb(0xfb, 0xf5, 0xe2),
            rgb(0xbd, 0xae, 0x8a),
        ),
    );
    c.stroke(
        &Line::new(on_sweep(at, 2.0, n), on_sweep(at, 9.0, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x14, 0x18, 0x2c)),
    );
}

// Synthwave: a city at night under a big moon.

/// The amber of the lit windows.
const LAMPLIGHT: Color = rgb(0xff, 0xb0, 0x3a);
/// The electric blue of the city's glow.
const ELECTRIC: Color = rgb(0x4f, 0xa8, 0xff);
/// The moon.
const MOON: Color = rgb(0xf4, 0xee, 0xd8);

fn synthwave() -> Look {
    let top = rgb(0x0a, 0x10, 0x2c);
    let mut t = skin_base(
        top,
        rgb(0x2e, 0x17, 0x3c),
        rgb(0xf2, 0xf4, 0xff),
        rgb(0xc4, 0xcd, 0xee),
        rgb(0x06, 0x08, 0x16),
    );
    t.plate = top;
    t.screw_light = rgb(0x9a, 0xb4, 0xdc);
    t.screw_dark = rgb(0x2c, 0x3a, 0x60);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 36);
    t.knob_top = rgb(0x1c, 0x26, 0x4c);
    t.knob_bottom = rgb(0x05, 0x08, 0x18);
    t.knob_track = rgb(0x05, 0x07, 0x14);
    t.led_off = rgb(0x4a, 0x35, 0x20);
    t.lcd = rgb(0x04, 0x07, 0x14);
    t.button = rgb(0x0c, 0x12, 0x2a);
    t.name_size = 18.0;
    let style = PanelStyle {
        ears: Ears::Neon(ELECTRIC),
        surface: Surface::Custom(night_sky),
        picture: Some(skyline),
        lettering: Lettering::Neon {
            title: LAMPLIGHT,
            shadow: rgb(0x2a, 0x62, 0xd8),
        },
        knobs: Knobs::Custom(window_knob),
        windows: Windows::Outline(ELECTRIC),
        bar: LAMPLIGHT,
        lcd_text: rgb(0xff, 0xc4, 0x66),
        lcd_muted: rgb(0x7c, 0xbc, 0xff),
        button_text: rgb(0xe8, 0xf2, 0xff),
        ..crate::skin::gear_style()
    };
    Look::new(t, LAMPLIGHT, style)
}

/// A few faint stars and the city's glow rising from the foot of the panel.
fn night_sky(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut stars = BezPath::new();
    for at in scatter(r, (r.area() / 3600.0) as u32, 41) {
        stars.move_to(at);
        stars.line_to(at + Vec2::new(1.0, 0.0));
    }
    c.stroke(
        &stars.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::WHITE, 0.3)),
    );
    let glow = Rect::new(r.x0, r.y1 - r.height().min(120.0), r.x1, r.y1);
    c.fill_with(
        glow,
        vgrad(
            glow.y0,
            glow.y1,
            with_alpha(rgb(0xc0, 0x3c, 0x80), 0.0),
            with_alpha(rgb(0xc0, 0x3c, 0x80), 0.14),
        ),
    );
}

/// A full moon over two ranks of towers with lit windows, and their lights on the water.
fn skyline(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let shore = area.y0 + h * 0.84;
    let radius = (w * 0.27).min(h * 0.13);
    let moon = pt(area.x0 + w * 0.6, area.y0 + h * 0.1 + radius);
    for (grow, alpha) in [(1.7, 0.05), (1.4, 0.08), (1.18, 0.14)] {
        c.fill_with(Circle::new(moon, radius * grow), with_alpha(MOON, alpha));
    }
    c.fill_with(
        Circle::new(moon, radius),
        vgrad(
            moon.y - radius,
            moon.y + radius,
            MOON,
            rgb(0xc8, 0xc2, 0xd8),
        ),
    );
    for (dx, dy, k) in [(-0.34, -0.2, 0.24), (0.22, 0.3, 0.17), (0.3, -0.42, 0.1)] {
        c.fill_with(
            Circle::new(moon + Vec2::new(dx, dy) * radius, k * radius),
            with_alpha(rgb(0x6a, 0x62, 0x90), 0.28),
        );
    }
    // Far towers: hazy, no windows. Near towers: black, lit. (left, width, height).
    let far: [(f64, f64, f64); 5] = [
        (0.0, 0.2, 0.4),
        (0.18, 0.18, 0.54),
        (0.42, 0.22, 0.34),
        (0.62, 0.16, 0.48),
        (0.8, 0.2, 0.38),
    ];
    let near: [(f64, f64, f64); 5] = [
        (0.02, 0.24, 0.27),
        (0.26, 0.2, 0.43),
        (0.46, 0.14, 0.19),
        (0.6, 0.22, 0.35),
        (0.82, 0.18, 0.23),
    ];
    let tower = |(x, width, tall): (f64, f64, f64)| {
        Rect::new(
            area.x0 + x * w,
            shore - tall * h,
            area.x0 + (x + width) * w,
            shore,
        )
    };
    for b in far {
        c.fill_with(tower(b), rgb(0x34, 0x2a, 0x62));
    }
    let (mut amber, mut blue) = (BezPath::new(), BezPath::new());
    for (i, b) in near.into_iter().enumerate() {
        let r = tower(b);
        c.fill_with(r, rgb(0x07, 0x08, 0x18));
        let mut y = r.y0 + 5.0;
        let mut row = 0;
        while y < r.y1 - 5.0 {
            let mut x = r.x0 + 3.0;
            let mut col = 0;
            while x < r.x1 - 3.0 {
                // A fixed pattern of who is still up.
                let lit = (i * 7 + row * 5 + col * 3) % 8;
                let path = match lit {
                    0 | 3 | 5 => Some(&mut amber),
                    6 => Some(&mut blue),
                    _ => None,
                };
                if let Some(path) = path {
                    path.move_to(pt(x, y));
                    path.line_to(pt(x + 2.4, y));
                }
                x += 5.0;
                col += 1;
            }
            y += 6.0;
            row += 1;
        }
    }
    c.stroke(&amber.into(), &Stroke::new(2.6), &solid(LAMPLIGHT));
    c.stroke(&blue.into(), &Stroke::new(2.6), &solid(ELECTRIC));
    // A mast with its red light on the tallest tower.
    let mast = area.x0 + 0.36 * w;
    let roof = shore - 0.43 * h;
    c.stroke_with(
        Line::new(pt(mast, roof), pt(mast, roof - 0.07 * h)),
        1.0,
        rgb(0x07, 0x08, 0x18),
    );
    c.fill_with(
        Circle::new(pt(mast, roof - 0.07 * h), 1.8),
        rgb(0xff, 0x45, 0x55),
    );
    // The water: the moon's and the towers' lights broken into strokes.
    c.fill_with(
        Rect::new(area.x0, shore, area.x1, area.y1),
        vgrad(
            shore,
            area.y1,
            rgb(0x16, 0x1c, 0x48),
            with_alpha(rgb(0x16, 0x1c, 0x48), 0.0),
        ),
    );
    let (mut pale, mut warm) = (BezPath::new(), BezPath::new());
    let mut y = shore + 4.0;
    let mut i = 0u32;
    while y < area.y1 - 2.0 {
        let half = radius * (0.9 - 0.05 * f64::from(i)).max(0.2);
        let drift = if i.is_multiple_of(2) { 2.5 } else { -2.5 };
        pale.move_to(pt(moon.x - half + drift, y));
        pale.line_to(pt(moon.x + half * 0.5 + drift, y));
        let x = area.x0 + w * f64::from((i * 29 + 5) % 41) / 100.0;
        warm.move_to(pt(x, y + 2.5));
        warm.line_to(pt(x + 7.0, y + 2.5));
        y += 6.0;
        i += 1;
    }
    c.stroke(
        &pale.into(),
        &round_stroke(1.6),
        &solid(with_alpha(MOON, 0.3)),
    );
    c.stroke(
        &warm.into(),
        &round_stroke(1.6),
        &solid(with_alpha(LAMPLIGHT, 0.45)),
    );
    c.stroke_with(
        Line::new(pt(area.x0, shore), pt(area.x1, shore)),
        1.0,
        with_alpha(ELECTRIC, 0.8),
    );
}

/// A dark dome ringed by little lit windows, amber up to the value.
fn window_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    let (mut lit, mut unlit) = (BezPath::new(), BezPath::new());
    for i in 0..=12u32 {
        let k = f64::from(i) / 12.0;
        let on = b - a > 1e-4 && k >= a - 0.02 && k <= b + 0.02;
        let path = if on { &mut lit } else { &mut unlit };
        path.move_to(on_sweep(at, 15.2, k));
        path.line_to(on_sweep(at, 18.8, k));
    }
    c.stroke(
        &unlit.into(),
        &Stroke::new(2.6),
        &solid(with_alpha(ELECTRIC, 0.26)),
    );
    c.stroke(&lit.into(), &Stroke::new(2.8), &solid(accent));
    c.fill_with(
        Circle::new(at + Vec2::new(0.0, 2.6), 12.4),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(
        Circle::new(at, 12.4),
        vgrad(at.y - 12.4, at.y + 12.4, t.knob_top, t.knob_bottom),
    );
    // Moonlight on the upper left, the city on the lower right.
    c.stroke(
        &arc_path(at, 11.6, 0.95 * std::f64::consts::PI, 1.9).into(),
        &round_stroke(1.3),
        &solid(with_alpha(MOON, 0.8)),
    );
    c.stroke(
        &arc_path(at, 11.6, 0.0, 1.5).into(),
        &round_stroke(1.3),
        &solid(ELECTRIC),
    );
    c.stroke(
        &Line::new(on_sweep(at, 3.0, n), on_sweep(at, 10.0, n)).into(),
        &round_stroke(2.3),
        &solid(t.knob_pointer),
    );
}

// Aurora: northern lights over dark mountains.

/// The green of the lights.
const GREEN: Color = rgb(0x5c, 0xf0, 0x9c);
/// Their teal.
const TEAL: Color = rgb(0x2c, 0xc8, 0xd0);
/// Their violet crown.
const VIOLET: Color = rgb(0x9a, 0x6c, 0xf0);

fn aurora() -> Look {
    let top = rgb(0x07, 0x14, 0x22);
    let mut t = skin_base(
        top,
        rgb(0x0b, 0x26, 0x2c),
        rgb(0xec, 0xfb, 0xf6),
        rgb(0xb4, 0xd8, 0xd2),
        rgb(0x03, 0x0a, 0x10),
    );
    t.plate = top;
    t.screw_light = rgb(0xa8, 0xd8, 0xd0);
    t.screw_dark = rgb(0x24, 0x48, 0x4c);
    t.bevel_light = Color::from_rgba8(200, 255, 235, 34);
    t.knob_top = rgb(0x1e, 0x40, 0x4a);
    t.knob_bottom = rgb(0x04, 0x10, 0x18);
    t.knob_track = rgb(0x02, 0x0a, 0x0e);
    t.led_off = rgb(0x1c, 0x45, 0x40);
    t.lcd = rgb(0x02, 0x0b, 0x12);
    t.button = rgb(0x09, 0x1c, 0x24);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(ice_ear),
        surface: Surface::Custom(faint_lights),
        picture: Some(northern_lights),
        lettering: Lettering::Custom {
            caption: GREEN,
            name: glow_name,
            section: ribbon_title,
        },
        knobs: Knobs::Custom(halo_knob),
        windows: Windows::Outline(rgb(0x2a, 0x8c, 0x8a)),
        bar: GREEN,
        lcd_text: rgb(0x8c, 0xf8, 0xbc),
        lcd_muted: rgb(0x62, 0xcc, 0xd2),
        button_text: rgb(0xe4, 0xfc, 0xf4),
        ..crate::skin::gear_style()
    };
    Look::new(t, GREEN, style)
}

/// Black ice with one green edge.
fn ice_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        vgrad(r.y0, r.y1, rgb(0x04, 0x0c, 0x16), rgb(0x0a, 0x1e, 0x24)),
    );
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.0,
        Brush::Gradient(
            Gradient::new_linear(pt(0.0, r.y0), pt(0.0, r.y1)).with_stops([
                with_alpha(VIOLET, 0.7),
                with_alpha(GREEN, 0.9),
                with_alpha(TEAL, 0.3),
            ]),
        ),
    );
}

/// The same lights, barely, across the whole sky of the panel.
fn faint_lights(c: &mut DisplayList, _: &Theme, r: Rect) {
    let tall = r.height().min(330.0);
    for (from, deep, color) in [(0.1, 0.55, GREEN), (0.42, 0.5, TEAL)] {
        let y = r.y0 + tall * from;
        let w = r.width();
        let mut p = BezPath::new();
        p.move_to(pt(r.x0, y + 46.0));
        p.curve_to(
            pt(r.x0 + w * 0.3, y - 26.0),
            pt(r.x0 + w * 0.6, y + 80.0),
            pt(r.x1, y),
        );
        p.line_to(pt(r.x1, y + tall * deep * 0.5));
        p.curve_to(
            pt(r.x0 + w * 0.6, y + 80.0 + tall * deep * 0.6),
            pt(r.x0 + w * 0.3, y - 26.0 + tall * deep * 0.6),
            pt(r.x0, y + 46.0 + tall * deep * 0.5),
        );
        p.close_path();
        c.fill_with(
            p,
            vgrad(
                y,
                y + tall * deep,
                with_alpha(color, 0.0),
                with_alpha(color, 0.045),
            ),
        );
    }
}

/// Curtains of light over two ridges and a lake.
fn northern_lights(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |x: f64, y: f64| pt(area.x0 + x * w, area.y0 + y * h);
    let mut stars = BezPath::new();
    for p in scatter(Rect::from_points(at(0.0, 0.0), at(1.0, 0.6)), 22, 5) {
        stars.move_to(p);
        stars.line_to(p + Vec2::new(1.1, 0.0));
    }
    c.stroke(
        &stars.into(),
        &Stroke::new(1.1),
        &solid(with_alpha(Color::WHITE, 0.7)),
    );
    // Each curtain: a folding lower hem, and rays rising from it that fade upwards.
    let curtains: [(f64, f64, f64, Color, Color); 2] = [
        (0.34, 0.3, 0.0, VIOLET, TEAL),
        (0.56, 0.42, 2.4, TEAL, GREEN),
    ];
    for (hem, tall, phase, crown, foot) in curtains {
        let edge = |f: f64| hem + 0.06 * (f * 6.5 + phase).sin() + 0.025 * (f * 15.0).cos();
        let mut rays = BezPath::new();
        let mut body = BezPath::new();
        const STEPS: u32 = 20;
        for i in 0..=STEPS {
            let f = f64::from(i) / f64::from(STEPS);
            let y = edge(f);
            let reach = tall * (0.55 + 0.45 * (f * 17.0 + phase * 3.0).sin().abs());
            rays.move_to(at(f, y));
            rays.line_to(at(f, y - reach));
            if i == 0 {
                body.move_to(at(f, y));
            } else {
                body.line_to(at(f, y));
            }
        }
        let hem_line = body.clone();
        for i in (0..=STEPS).rev() {
            let f = f64::from(i) / f64::from(STEPS);
            body.line_to(at(f, edge(f) - tall));
        }
        body.close_path();
        let (y0, y1) = (area.y0 + (hem - tall) * h, area.y0 + (hem + 0.05) * h);
        let fade = |a: f32, b: f32| {
            Brush::Gradient(Gradient::new_linear(pt(0.0, y0), pt(0.0, y1)).with_stops([
                (0.0, with_alpha(crown, 0.0)),
                (0.45, with_alpha(crown, a)),
                (1.0, with_alpha(foot, b)),
            ]))
        };
        c.fill(&body.into(), &fade(0.14, 0.6));
        c.stroke(&rays.into(), &Stroke::new(1.8), &fade(0.3, 0.75));
        c.stroke(
            &hem_line.into(),
            &round_stroke(1.0),
            &solid(with_alpha(mix(foot, Color::WHITE, 0.45), 0.6)),
        );
    }
    // The far ridge with its snow, then the near one with its pines.
    let ridge = |points: &[(f64, f64)], base: f64| {
        let mut p = BezPath::new();
        p.move_to(at(0.0, base));
        for &(x, y) in points {
            p.line_to(at(x, y));
        }
        p.line_to(at(1.0, base));
        p.close_path();
        p
    };
    let far = [
        (0.0, 0.74),
        (0.2, 0.66),
        (0.34, 0.72),
        (0.64, 0.6),
        (0.84, 0.72),
        (1.0, 0.68),
    ];
    c.fill(&ridge(&far, 0.86).into(), &solid(rgb(0x14, 0x34, 0x44)));
    let mut snow = BezPath::new();
    for (peak, left, right) in [
        ((0.64, 0.6), (0.5, 0.656), (0.75, 0.66)),
        ((0.2, 0.66), (0.08, 0.708), (0.29, 0.698)),
    ] {
        snow.move_to(at(peak.0, peak.1));
        snow.line_to(at(right.0, right.1));
        snow.line_to(at(peak.0 + 0.02, peak.1 + 0.035));
        snow.line_to(at(peak.0 - 0.05, peak.1 + 0.055));
        snow.line_to(at(left.0, left.1));
        snow.close_path();
    }
    c.fill(&snow.into(), &solid(rgb(0xa4, 0xe4, 0xd0)));
    let near = [
        (0.0, 0.79),
        (0.18, 0.76),
        (0.42, 0.83),
        (0.7, 0.77),
        (1.0, 0.8),
    ];
    c.fill(&ridge(&near, 0.86).into(), &solid(rgb(0x02, 0x0a, 0x0e)));
    let mut pines = BezPath::new();
    for (x, foot, tall) in [
        (0.07, 0.8, 0.09),
        (0.17, 0.79, 0.06),
        (0.74, 0.8, 0.07),
        (0.86, 0.81, 0.11),
        (0.95, 0.81, 0.06),
    ] {
        for (k, spread) in [(0.0, 0.085), (0.28, 0.07), (0.54, 0.052)] {
            let base = foot - tall * k;
            pines.move_to(at(x - spread, base));
            pines.line_to(at(x, base - tall * 0.5));
            pines.line_to(at(x + spread, base));
            pines.close_path();
        }
    }
    c.fill(&pines.into(), &solid(rgb(0x02, 0x0a, 0x0e)));
    // The lake gives the light back.
    let shore = area.y0 + 0.86 * h;
    c.fill_with(
        Rect::new(area.x0, shore, area.x1, area.y1),
        vgrad(shore, area.y1, with_alpha(TEAL, 0.3), with_alpha(TEAL, 0.0)),
    );
    let mut ripples = BezPath::new();
    let mut y = shore + 4.0;
    let mut i = 0u32;
    while y < area.y1 - 2.0 {
        let x = area.x0 + w * f64::from((i * 31 + 9) % 53) / 100.0;
        ripples.move_to(pt(x, y));
        ripples.line_to(pt(x + w * 0.3, y));
        y += 5.5;
        i += 1;
    }
    c.stroke(
        &ripples.into(),
        &round_stroke(1.4),
        &solid(with_alpha(GREEN, 0.45)),
    );
}

/// The name with a green glow under it.
fn glow_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.0, 1.6);
    under.color = rgb(0x14, 0x7a, 0x60);
    c.text(&under);
    c.text(&run);
}

/// A title with a rippling rule, green to violet.
fn ribbon_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            t.section_size + 0.5,
            rgb(0x8c, 0xf8, 0xbc),
        )
        .weight(700)
        .spacing(0.8),
    );
    let y = s.rect.y0 + 10.5;
    let mut wave = BezPath::new();
    wave.move_to(pt(s.rect.x0, y));
    let mut x = s.rect.x0;
    let mut up = 1.4;
    while x < s.rect.x1 {
        let next = (x + 18.0).min(s.rect.x1);
        wave.quad_to(pt((x + next) * 0.5, y - up), pt(next, y));
        up = -up;
        x = next;
    }
    c.stroke(
        &wave.into(),
        &Stroke::new(1.1),
        &Brush::Gradient(
            Gradient::new_linear(pt(s.rect.x0, 0.0), pt(s.rect.x1, 0.0)).with_stops([
                with_alpha(GREEN, 0.95),
                with_alpha(TEAL, 0.7),
                with_alpha(VIOLET, 0.35),
            ]),
        ),
    );
}

/// A pane of black ice in a halo that runs from green to violet with the value.
fn halo_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    const RING: f64 = 16.4;
    c.stroke(
        &arc_path(at, RING, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.0),
        &solid(with_alpha(Color::WHITE, 0.13)),
    );
    if let Some(arc) = value_arc(at, RING, n, bipolar) {
        let sweep = Brush::Gradient(
            Gradient::new_linear(at - Vec2::new(RING, 0.0), at + Vec2::new(RING, 0.0))
                .with_stops([accent, mix(accent, TEAL, 0.8), VIOLET]),
        );
        c.stroke(
            &arc.clone().into(),
            &round_stroke(6.0),
            &solid(with_alpha(accent, 0.18)),
        );
        c.stroke(&arc.into(), &round_stroke(2.6), &sweep);
    }
    c.fill_with(
        Circle::new(at, 12.6),
        vgrad(at.y - 12.6, at.y + 12.6, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(
        Circle::new(at, 12.2),
        0.9,
        vgrad(
            at.y - 12.6,
            at.y + 12.6,
            with_alpha(rgb(0xc8, 0xff, 0xea), 0.75),
            with_alpha(TEAL, 0.15),
        ),
    );
    c.stroke(
        &Line::new(on_sweep(at, 4.0, n), on_sweep(at, 10.4, n)).into(),
        &round_stroke(2.3),
        &solid(t.knob_pointer),
    );
}
