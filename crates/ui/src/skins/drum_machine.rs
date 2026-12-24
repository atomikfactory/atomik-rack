//! The skins of the Drum Machine: Hardware, Synthwave and Street.

use crate::autolayout::Section;
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{
    KNOB_START, KNOB_SWEEP, PAD_NAME_SIZE, arc_path, round_stroke, solid, vgrad, with_alpha,
    wrap_pad_name,
};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PadState, PanelStyle, SkinId, Surface, Windows, gear_style,
    gear_tokens, light_tokens, rgb, skin_base,
};
use crate::skin_paint::{contour, scatter};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.drum-machine";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Street => Some(street()),
        _ => None,
    }
}

/// Dark grey with an orange band.
fn hardware() -> Look {
    let bottom = rgb(0x30, 0x33, 0x35);
    let accent = rgb(0xff, 0x8c, 0x42);
    let mut t = skin_base(
        rgb(0x42, 0x45, 0x47),
        bottom,
        rgb(0xf6, 0xf1, 0xe6),
        rgb(0xdc, 0xd6, 0xca),
        rgb(0x2a, 0x2c, 0x2e),
    );
    t.plate = bottom;
    crate::skin::gear_tokens(&mut t);
    let style = PanelStyle {
        ears: Ears::Metal,
        surface: Surface::Band(rgb(0xff, 0x7d, 0x2e)),
        ..crate::skin::gear_style()
    };
    Look::new(t, accent, style)
}

/// The point at `r` from `center` at the angle `a`.
fn polar(center: Point, r: f64, a: f64) -> Point {
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The angle of the normalized knob position `n`.
fn angle(n: f64) -> f64 {
    KNOB_START + n * KNOB_SWEEP
}

/// The part of the range a value arc covers, from the middle for a bipolar param.
fn span(n: f64, bipolar: bool) -> (f64, f64) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    (from.min(n), from.max(n))
}

/// The lines of a loaded pad's name, centred, or "empty".
fn pad_words(c: &mut DisplayList, r: Rect, name: &str, ink: Color, empty: Color) {
    if name.is_empty() {
        c.text(
            &TextRun::new("empty", pt(r.center().x, r.center().y + 4.0), 9.0, empty)
                .align(Align::Center),
        );
        return;
    }
    let lines = wrap_pad_name(name, r.width() - 8.0, PAD_NAME_SIZE);
    let first = r.center().y + 4.0 - (lines.len() as f64 - 1.0) * 7.0;
    for (n, line) in lines.into_iter().enumerate() {
        c.text(
            &TextRun::new(
                line,
                pt(r.center().x, first + n as f64 * 14.0),
                PAD_NAME_SIZE,
                ink,
            )
            .align(Align::Center)
            .weight(700)
            .fit(r.width() - 6.0),
        );
    }
}

/// The figure in a pad's corner.
fn pad_number(c: &mut DisplayList, r: Rect, pad: u8, ink: Color) {
    c.text(&TextRun::new(pad.to_string(), pt(r.x0 + 5.0, r.y0 + 11.0), 9.0, ink).weight(700));
}

// ---------------------------------------------------------------------------- Synthwave

/// The light of each row of pads, from the bottom row up.
const ROWS: [Color; 4] = [
    rgb(0xff, 0x2e, 0xc4),
    rgb(0xae, 0x6b, 0xff),
    rgb(0x2e, 0xe6, 0xff),
    rgb(0xc8, 0xff, 0x3a),
];
/// The black of the night behind the neon.
const NIGHT: Color = rgb(0x07, 0x09, 0x1a);

/// Pads lit in neon by row, over a tall equaliser.
fn synthwave() -> Look {
    let cyan = ROWS[2];
    let accent = rgb(0xc8, 0xff, 0x3a);
    let mut t = skin_base(
        rgb(0x0b, 0x10, 0x2c),
        NIGHT,
        rgb(0xee, 0xf6, 0xff),
        rgb(0xb4, 0xc4, 0xee),
        rgb(0x0a, 0x0c, 0x1c),
    );
    t.plate = rgb(0x0b, 0x10, 0x2c);
    gear_tokens(&mut t);
    t.screw_light = rgb(0xaa, 0xb6, 0xd8);
    t.screw_dark = rgb(0x3b, 0x44, 0x6c);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 40);
    t.lcd = rgb(0x02, 0x03, 0x0a);
    t.button = rgb(0x12, 0x17, 0x38);
    t.knob_top = rgb(0x23, 0x2b, 0x58);
    t.knob_bottom = rgb(0x0a, 0x0d, 0x22);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(neon_rail),
        surface: Surface::Custom(neon_floor),
        picture: Some(equaliser),
        lettering: Lettering::Neon {
            title: accent,
            shadow: ROWS[0],
        },
        knobs: Knobs::Custom(ring_knob),
        pad: Some(neon_pad),
        windows: Windows::Outline(cyan),
        lcd_text: accent,
        lcd_muted: cyan,
        button_text: rgb(0xe8, 0xfd, 0xff),
        button: Some(neon_key),
        ..gear_style()
    };
    style.display.series[0] = cyan;
    style.display.rule = cyan.with_alpha(0.4);
    Look::new(t, accent, style)
}

/// A black rail carrying four short tubes, one per row of pads.
fn neon_rail(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        vgrad(r.y0, r.y1, rgb(0x14, 0x18, 0x34), rgb(0x04, 0x05, 0x0e)),
    );
    let x = if left { r.x1 - 2.0 } else { r.x0 + 2.0 };
    let step = r.height() / 4.0;
    for (i, ink) in ROWS.into_iter().rev().enumerate() {
        let y = r.y0 + step * i as f64;
        let tube = Line::new(pt(x, y + step * 0.12), pt(x, y + step * 0.88));
        c.stroke(
            &tube.into(),
            &round_stroke(5.0),
            &solid(with_alpha(ink, 0.22)),
        );
        c.stroke(&tube.into(), &round_stroke(1.6), &solid(ink));
    }
}

/// A faint grid of light running under the whole panel.
fn neon_floor(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut grid = BezPath::new();
    let mut x = r.x0 + 12.0;
    while x < r.x1 {
        grid.move_to(pt(x, r.y0));
        grid.line_to(pt(x, r.y1));
        x += 24.0;
    }
    let mut y = r.y0 + 12.0;
    while y < r.y1 {
        grid.move_to(pt(r.x0, y));
        grid.line_to(pt(r.x1, y));
        y += 24.0;
    }
    c.stroke(
        &grid.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(ROWS[1], 0.1)),
    );
}

/// A ring of neon segments, lit up to the value.
fn ring_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let (a, b) = span(n, bipolar);
    let (mut lit, mut dim) = (BezPath::new(), BezPath::new());
    const SEGMENTS: u32 = 15;
    for i in 0..SEGMENTS {
        let mid = (f64::from(i) + 0.5) / f64::from(SEGMENTS);
        let path = if mid >= a && mid <= b {
            &mut lit
        } else {
            &mut dim
        };
        let from = angle(f64::from(i) / f64::from(SEGMENTS)) + 0.05;
        path.extend(arc_path(
            center,
            16.2,
            from,
            KNOB_SWEEP / f64::from(SEGMENTS) - 0.1,
        ));
    }
    c.stroke(
        &dim.into(),
        &Stroke::new(3.2),
        &solid(with_alpha(ROWS[2], 0.2)),
    );
    c.stroke(
        &lit.clone().into(),
        &Stroke::new(6.4),
        &solid(with_alpha(accent, 0.22)),
    );
    c.stroke(&lit.into(), &Stroke::new(3.2), &solid(accent));
    c.fill_with(
        Circle::new(center, 12.0),
        vgrad(
            center.y - 12.0,
            center.y + 12.0,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    c.stroke_with(Circle::new(center, 11.4), 1.2, ROWS[2]);
    c.stroke(
        &Line::new(polar(center, 3.0, angle(n)), polar(center, 9.6, angle(n))).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// A dark key edged in cyan.
fn neon_key(c: &mut DisplayList, theme: &Theme, r: Rect) {
    let key = RoundedRect::from_rect(r.inset(-0.5), 3.0);
    c.fill_with(key, theme.button);
    c.stroke_with(key, 3.0, with_alpha(ROWS[2], 0.2));
    c.stroke_with(key, 1.0, ROWS[2]);
}

/// A square of dark glass in a neon tube of its row's colour. Loaded: the tube is whole and the
/// glass tinted; empty: four corners only; selected: filled with the colour; struck: white hot.
fn neon_pad(c: &mut DisplayList, _: &Theme, r: Rect, s: PadState<'_>) {
    let ink = ROWS[usize::from((s.pad - 1) / 4)];
    let lit = f64::from(s.lit);
    let loaded = !s.name.is_empty();
    let pane = RoundedRect::from_rect(r.inset(-1.5), 4.0);
    if lit > 0.05 {
        c.stroke_with(
            RoundedRect::from_rect(r.inset(1.0), 6.0),
            5.0,
            with_alpha(ink, 0.75 * lit as f32),
        );
    }
    let white = (0.9 * lit) as f32;
    let (top, bottom, words) = if s.selected {
        (mix(ink, Color::WHITE, 0.3), ink, NIGHT)
    } else if loaded {
        (mix(NIGHT, ink, 0.07), mix(NIGHT, ink, 0.3), Color::WHITE)
    } else {
        (NIGHT, NIGHT, rgb(0x8f, 0x9a, 0xc4))
    };
    let (top, bottom) = (
        mix(top, Color::WHITE, white),
        mix(bottom, Color::WHITE, white),
    );
    let words = if lit > 0.45 { NIGHT } else { words };
    c.fill_with(pane, vgrad(r.y0, r.y1, top, bottom));
    if loaded || s.selected {
        c.stroke_with(pane, 4.0, with_alpha(ink, 0.3));
        c.stroke_with(pane, 1.4, ink);
        // A bar of light along the foot of the pad.
        let foot = Line::new(pt(r.x0 + 12.0, r.y1 - 6.0), pt(r.x1 - 12.0, r.y1 - 6.0));
        let foot_ink = if s.selected { NIGHT } else { ink };
        c.stroke(&foot.into(), &round_stroke(2.0), &solid(foot_ink));
    } else {
        let mut corners = BezPath::new();
        let q = r.inset(-2.5);
        for (x, y, dx, dy) in [
            (q.x0, q.y0, 9.0, 9.0),
            (q.x1, q.y0, -9.0, 9.0),
            (q.x1, q.y1, -9.0, -9.0),
            (q.x0, q.y1, 9.0, -9.0),
        ] {
            corners.move_to(pt(x, y + dy));
            corners.line_to(pt(x, y));
            corners.line_to(pt(x + dx, y));
        }
        c.stroke(
            &corners.into(),
            &round_stroke(1.2),
            &solid(with_alpha(ink, 0.55)),
        );
    }
    if s.selected {
        c.stroke_with(RoundedRect::from_rect(r.inset(0.2), 5.0), 1.6, Color::WHITE);
        let lamp = pt(r.x1 - 9.0, r.y0 + 9.0);
        c.fill_with(Circle::new(lamp, 4.0), NIGHT);
        c.fill_with(Circle::new(lamp, 2.0), Color::WHITE);
    }
    let figure = if s.selected || lit > 0.45 { NIGHT } else { ink };
    pad_number(c, r, s.pad, figure);
    pad_words(c, r, s.name, words, words);
}

/// A kick drum's shock wave over a five band equaliser.
fn equaliser(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    // The speaker at the top, ringing.
    let top = pt(cx, area.y0 + 42.0);
    for (i, ink) in ROWS.into_iter().enumerate() {
        let radius = 10.0 + 9.0 * i as f64;
        let ring = Circle::new(top, radius);
        let fade = 1.0 - 0.18 * i as f32;
        c.stroke_with(ring, 4.0, with_alpha(ink, 0.18 * fade));
        c.stroke_with(ring, 1.3, with_alpha(ink, fade));
    }
    c.fill_with(Circle::new(top, 4.0), Color::WHITE);
    // The bars.
    let foot = area.y1 - area.height() * 0.14;
    let ceiling = area.y0 + 96.0;
    let cell = 8.0;
    let count = ((foot - ceiling) / cell).floor().max(3.0);
    let heights = [0.52, 0.82, 1.0, 0.64, 0.38];
    let mut bands: [BezPath; 4] = Default::default();
    let (mut ghosts, mut peaks, mut mirror) = (BezPath::new(), BezPath::new(), BezPath::new());
    for (col, h) in heights.into_iter().enumerate() {
        let x = area.x0 + 4.0 + col as f64 * 15.0;
        let on = (count * h * 0.92).round();
        for i in 0..count as u32 {
            let f = f64::from(i);
            let y = foot - cell * (f + 1.0);
            let block = Rect::new(x, y, x + 12.0, y + cell - 2.5);
            if f < on {
                let band = ((f / count) * 4.0).min(3.0) as usize;
                bands[band].extend(block.path_elements(0.1));
                if i < 4 {
                    let my = foot + 3.0 + cell * f;
                    mirror.extend(Rect::new(x, my, x + 12.0, my + cell - 2.5).path_elements(0.1));
                }
            } else {
                ghosts.extend(block.path_elements(0.1));
            }
        }
        let cap = foot - cell * (on + 1.6);
        if cap > ceiling - cell {
            peaks.extend(Rect::new(x, cap, x + 12.0, cap + 2.0).path_elements(0.1));
        }
    }
    c.fill(&ghosts.into(), &solid(with_alpha(ROWS[1], 0.12)));
    for (band, ink) in bands.into_iter().zip(ROWS) {
        c.fill(&band.into(), &solid(ink));
    }
    c.fill(&peaks.into(), &solid(Color::WHITE));
    c.fill(&mirror.into(), &solid(with_alpha(ROWS[0], 0.2)));
    c.stroke_with(
        Line::new(pt(area.x0, foot + 1.0), pt(area.x1, foot + 1.0)),
        1.2,
        Color::WHITE,
    );
}

// ---------------------------------------------------------------------------- Street

/// The black of the spray can.
const BLACK_PAINT: Color = rgb(0x17, 0x16, 0x18);
/// Hot pink, the first colour of the wall.
const PINK: Color = rgb(0xff, 0x4a, 0x96);
/// Acid yellow.
const YELLOW: Color = rgb(0xff, 0xd8, 0x1f);
/// Teal.
const TEAL: Color = rgb(0x1f, 0xc7, 0xb6);
/// White paint.
const CHALK: Color = rgb(0xf6, 0xf4, 0xee);
/// The paint of each row of pads, from the bottom row up.
const SPRAY: [Color; 4] = [PINK, rgb(0xff, 0x8a, 0x2a), YELLOW, TEAL];

/// A concrete wall with stencilled, sprayed shapes and runs of paint.
fn street() -> Look {
    let accent = rgb(0x70, 0x07, 0x3a);
    let top = rgb(0xc3, 0xc1, 0xbc);
    let mut t = skin_base(
        top,
        rgb(0xae, 0xac, 0xa6),
        rgb(0x12, 0x11, 0x13),
        rgb(0x22, 0x20, 0x23),
        rgb(0x3c, 0x3b, 0x3d),
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.lcd = BLACK_PAINT;
    t.button = BLACK_PAINT;
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(steel_shutter),
        surface: Surface::Custom(concrete),
        picture: Some(stencils),
        lettering: Lettering::Custom {
            caption: accent,
            name: tag_name,
            section: marker_section,
        },
        knobs: Knobs::Custom(can_knob),
        pad: Some(paint_pad),
        windows: Windows::Custom(taped_window),
        lcd_text: YELLOW,
        lcd_muted: rgb(0x6f, 0xe0, 0xd4),
        button_text: CHALK,
        ..gear_style()
    };
    style.display.series[0] = YELLOW;
    style.display.rule = CHALK.with_alpha(0.35);
    Look::new(t, accent, style)
}

/// The slats of a roller shutter.
fn steel_shutter(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, rgb(0x55, 0x55, 0x58));
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 6.0;
    while y < r.y1 {
        dark.move_to(pt(r.x0, y));
        dark.line_to(pt(r.x1, y));
        light.move_to(pt(r.x0, y + 2.0));
        light.line_to(pt(r.x1, y + 2.0));
        y += 9.0;
    }
    c.stroke(
        &dark.into(),
        &Stroke::new(2.0),
        &solid(rgb(0x26, 0x26, 0x28)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::WHITE, 0.25)),
    );
    let x = if left { r.x1 - 1.0 } else { r.x0 + 1.0 };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 2.0, BLACK_PAINT);
}

/// Poured concrete: speckle, pores, the seams of the formwork and its tie holes.
fn concrete(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    for (i, at) in scatter(r, (r.area() / 230.0) as u32, 77)
        .into_iter()
        .enumerate()
    {
        let path = if i % 2 == 0 { &mut dark } else { &mut light };
        let len = if i % 11 == 0 { 2.2 } else { 0.8 };
        path.move_to(at);
        path.line_to(at + Vec2::new(len, 0.0));
    }
    c.stroke(
        &dark.into(),
        &round_stroke(1.0),
        &solid(with_alpha(Color::BLACK, 0.16)),
    );
    c.stroke(
        &light.into(),
        &round_stroke(1.0),
        &solid(with_alpha(Color::WHITE, 0.3)),
    );
    if r.height() < 120.0 {
        return;
    }
    let mut seams = BezPath::new();
    for f in [0.34, 0.67] {
        let y = r.y0 + r.height() * f;
        seams.move_to(pt(r.x0, y));
        seams.line_to(pt(r.x1, y));
    }
    c.stroke(
        &seams.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.14)),
    );
    for x in [r.x0 + 108.0, r.x1 - 12.0] {
        for f in [0.34, 0.67] {
            let at = pt(x, r.y0 + r.height() * f - 10.0);
            c.fill_with(Circle::new(at, 3.4), with_alpha(Color::BLACK, 0.3));
            c.fill_with(
                Circle::new(at + Vec2::new(0.0, 0.8), 2.2),
                with_alpha(Color::BLACK, 0.25),
            );
        }
    }
}

/// A cloud of paint: the soft edge is overspray.
fn cloud(c: &mut DisplayList, at: Point, radius: f64, ink: Color, seed: u64) {
    c.fill(
        &contour(at, radius * 1.18, 0.14, seed).into(),
        &solid(with_alpha(ink, 0.3)),
    );
    c.fill(
        &contour(at, radius, 0.1, seed + 3).into(),
        &solid(with_alpha(ink, 0.92)),
    );
    let mut spray = BezPath::new();
    let reach = radius * 1.55;
    let square = Rect::new(at.x - reach, at.y - reach, at.x + reach, at.y + reach);
    for p in scatter(square, (radius * 6.0) as u32, seed + 9) {
        let d = p.distance(at);
        if d > radius && d < reach {
            spray.move_to(p);
            spray.line_to(p + Vec2::new(0.5, 0.0));
        }
    }
    c.stroke(
        &spray.into(),
        &round_stroke(1.3),
        &solid(with_alpha(ink, 0.8)),
    );
}

/// Runs of paint from `at`, each with its drop.
fn drips(c: &mut DisplayList, runs: &[(Point, f64)], ink: Color) {
    let mut lines = BezPath::new();
    let mut drops = BezPath::new();
    for &(at, len) in runs {
        lines.move_to(at);
        lines.line_to(at + Vec2::new(0.0, len));
        drops.extend(Circle::new(at + Vec2::new(0.0, len), 2.3).path_elements(0.1));
    }
    c.stroke(&lines.into(), &round_stroke(2.4), &solid(ink));
    c.fill(&drops.into(), &solid(ink));
}

/// A speaker, a bolt and a pair of sticks, stencilled one above the other.
fn stencils(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let h = area.height();
    let at = |x: f64, f: f64| pt(cx + x, area.y0 + h * f);
    // A speaker cone over a pink cloud; the stencil's bridges leave gaps in its rings.
    let speaker = pt(cx, area.y0 + 48.0);
    cloud(c, speaker, 33.0, PINK, 12);
    drips(
        c,
        &[
            (speaker + Vec2::new(-20.0, 26.0), 34.0),
            (speaker + Vec2::new(-7.0, 31.0), 17.0),
            (speaker + Vec2::new(19.0, 27.0), 48.0),
        ],
        PINK,
    );
    let mut ring = BezPath::new();
    for k in 0..4 {
        let a = f64::from(k) * std::f64::consts::FRAC_PI_2 + 0.16;
        ring.extend(arc_path(speaker, 27.0, a, 1.25));
        ring.extend(arc_path(speaker, 18.0, a + 0.78, 1.2));
    }
    c.stroke(&ring.into(), &Stroke::new(6.0), &solid(BLACK_PAINT));
    c.fill_with(Circle::new(speaker, 9.0), BLACK_PAINT);
    c.fill_with(Circle::new(speaker + Vec2::new(-3.0, -3.0), 2.2), CHALK);
    // A yellow bolt with a black shadow.
    let mut bolt = BezPath::new();
    let mid = at(0.0, 0.48);
    for (i, (x, y)) in [
        (10.0, -52.0),
        (-24.0, 8.0),
        (-4.0, 8.0),
        (-14.0, 52.0),
        (26.0, -12.0),
        (5.0, -12.0),
        (26.0, -52.0),
    ]
    .into_iter()
    .enumerate()
    {
        let p = mid + Vec2::new(x, y);
        if i == 0 {
            bolt.move_to(p);
        } else {
            bolt.line_to(p);
        }
    }
    bolt.close_path();
    cloud(c, mid, 20.0, TEAL, 31);
    c.fill(
        &(vello::kurbo::Affine::translate((4.0, 4.0)) * bolt.clone()).into(),
        &solid(BLACK_PAINT),
    );
    c.fill(&bolt.clone().into(), &solid(YELLOW));
    c.stroke(&bolt.into(), &Stroke::new(1.4), &solid(BLACK_PAINT));
    // A snare drum and the two sticks falling on it.
    let drum = at(0.0, 0.82);
    cloud(c, drum, 27.0, rgb(0xff, 0x8a, 0x2a), 52);
    drips(
        c,
        &[
            (drum + Vec2::new(14.0, 24.0), 32.0),
            (drum + Vec2::new(-10.0, 25.0), 16.0),
        ],
        rgb(0xff, 0x8a, 0x2a),
    );
    let head = vello::kurbo::Ellipse::new(drum + Vec2::new(0.0, -2.0), (30.0, 9.0), 0.0);
    let mut shell = BezPath::new();
    shell.move_to(drum + Vec2::new(-30.0, -2.0));
    shell.line_to(drum + Vec2::new(-30.0, 17.0));
    shell.curve_to(
        drum + Vec2::new(-22.0, 30.0),
        drum + Vec2::new(22.0, 30.0),
        drum + Vec2::new(30.0, 17.0),
    );
    shell.line_to(drum + Vec2::new(30.0, -2.0));
    shell.close_path();
    c.fill(&shell.into(), &solid(BLACK_PAINT));
    let mut lugs = BezPath::new();
    for x in [-20.0, 0.0, 20.0] {
        lugs.move_to(drum + Vec2::new(x, 12.0));
        lugs.line_to(drum + Vec2::new(x, 20.0));
    }
    c.stroke(&lugs.into(), &round_stroke(3.4), &solid(CHALK));
    c.fill_with(head, CHALK);
    c.stroke_with(head, 3.0, BLACK_PAINT);
    let (mut sticks, mut tips) = (BezPath::new(), BezPath::new());
    for side in [-1.0, 1.0] {
        let tip = drum + Vec2::new(4.0 * side, -8.0);
        sticks.move_to(drum + Vec2::new(34.0 * side, -42.0 + 6.0 * side));
        sticks.line_to(tip);
        tips.extend(Circle::new(tip, 4.0).path_elements(0.1));
    }
    c.stroke(&sticks.into(), &round_stroke(4.6), &solid(BLACK_PAINT));
    c.fill(&tips.into(), &solid(BLACK_PAINT));
}

/// The name stencilled, the chalk of the wall catching its lower edge.
fn tag_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.0, 1.1);
    under.color = CHALK;
    c.text(&under);
    c.text(&run);
}

/// A title over a stroke of a fat marker.
fn marker_section(c: &mut DisplayList, theme: &Theme, s: &Section) {
    let y = s.rect.y0 + 10.2;
    let mut stroke = BezPath::new();
    stroke.move_to(pt(s.rect.x0, y + 0.6));
    stroke.quad_to(pt(s.rect.center().x, y - 1.4), pt(s.rect.x1 - 2.0, y));
    c.stroke(&stroke.into(), &round_stroke(2.8), &solid(BLACK_PAINT));
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            theme.section_size + 0.5,
            theme.text,
        )
        .weight(700)
        .spacing(1.0),
    );
}

/// A black window held by two strips of masking tape.
fn taped_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 2.0, BLACK_PAINT);
    let tape = rgb(0xe8, 0xdc, 0xb4);
    for (x, lean) in [(r.x0, 1.0), (r.x1, -1.0)] {
        c.stroke(
            &Line::new(
                pt(x - 4.0, r.y0 + 4.0 * lean),
                pt(x + 4.0, r.y0 - 4.0 * lean),
            )
            .into(),
            &Stroke::new(5.0),
            &solid(with_alpha(tape, 0.95)),
        );
    }
}

/// The cap of a spray can seen from above: a black collar, a white button with its nozzle.
fn can_knob(c: &mut DisplayList, _: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    let (a, b) = span(n, bipolar);
    c.stroke(
        &arc_path(center, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(1.0),
        &solid(with_alpha(BLACK_PAINT, 0.45)),
    );
    if b - a > 1e-4 {
        let arc = arc_path(center, 16.6, angle(a), (b - a) * KNOB_SWEEP);
        c.stroke(&arc.into(), &round_stroke(3.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.4, 2.6), 13.2),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(Circle::new(center, 13.2), BLACK_PAINT);
    c.stroke_with(
        Circle::new(center, 11.4),
        1.0,
        with_alpha(Color::WHITE, 0.2),
    );
    c.fill_with(
        Circle::new(center, 9.0),
        vgrad(
            center.y - 9.0,
            center.y + 9.0,
            Color::WHITE,
            rgb(0xc4, 0xc2, 0xbc),
        ),
    );
    c.stroke(
        &Line::new(polar(center, 1.0, angle(n)), polar(center, 12.4, angle(n))).into(),
        &round_stroke(2.8),
        &solid(BLACK_PAINT),
    );
    c.fill_with(Circle::new(polar(center, 6.4, angle(n)), 1.5), PINK);
}

/// A square sprayed through a stencil. Loaded: the row's paint; empty: bare wall inside a taped
/// outline; selected: black with a frame of the row's paint and its runs; struck: white.
fn paint_pad(c: &mut DisplayList, theme: &Theme, r: Rect, s: PadState<'_>) {
    let paint = SPRAY[usize::from((s.pad - 1) / 4)];
    let lit = f64::from(s.lit);
    let loaded = !s.name.is_empty();
    let square = RoundedRect::from_rect(r.inset(-1.0), 2.0);
    let face = mix(
        if s.selected { BLACK_PAINT } else { paint },
        Color::WHITE,
        (0.92 * lit) as f32,
    );
    if lit > 0.05 {
        cloud(
            c,
            r.center(),
            r.width().min(r.height()) * 0.4,
            CHALK,
            u64::from(s.pad),
        );
    }
    if loaded || s.selected || lit > 0.05 {
        // Overspray around the stencil, then the square itself.
        c.stroke_with(
            RoundedRect::from_rect(r.inset(0.6), 3.0),
            2.6,
            with_alpha(paint, 0.35),
        );
        c.fill_with(
            square,
            vgrad(r.y0, r.y1, mix(face, Color::WHITE, 0.1), face),
        );
        // The wall shows through where the paint is thin.
        let mut grain = BezPath::new();
        for p in scatter(r.inset(-4.0), 70, u64::from(s.pad) + 100) {
            grain.move_to(p);
            grain.line_to(p + Vec2::new(0.6, 0.0));
        }
        c.stroke(
            &grain.into(),
            &round_stroke(1.2),
            &solid(with_alpha(CHALK, 0.4)),
        );
    } else {
        c.fill_with(square, with_alpha(Color::BLACK, 0.07));
        let mut dashes = BezPath::new();
        dashes.extend(r.inset(-3.0).path_elements(0.1));
        c.stroke(
            &dashes.into(),
            &Stroke::new(1.2).with_dashes(0.0, [5.0, 3.5]),
            &solid(with_alpha(BLACK_PAINT, 0.55)),
        );
    }
    let ink = if s.selected && lit <= 0.45 {
        CHALK
    } else if loaded || lit > 0.45 {
        BLACK_PAINT
    } else {
        theme.text_muted
    };
    if s.selected {
        c.stroke_with(RoundedRect::from_rect(r.inset(-3.0), 2.0), 2.6, paint);
        drips(
            c,
            &[
                (pt(r.x0 + r.width() * 0.18, r.y1 - 4.0), -0.0 + 8.0),
                (pt(r.x0 + r.width() * 0.82, r.y1 - 4.0), 5.0),
            ],
            paint,
        );
        c.fill_with(Circle::new(pt(r.x1 - 9.0, r.y0 + 9.0), 3.2), paint);
    }
    pad_number(c, r, s.pad, ink);
    pad_words(c, r, s.name, ink, ink);
}
