//! The skins of the Grain Sampler: Hardware, Dunes and Nebula.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::{clipped, scatter};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.granular";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Dunes => Some(dunes()),
        SkinId::Nebula => Some(nebula()),
        _ => None,
    }
}

/// The point at `r` from `c` in the direction of the knob position `n`.
fn on_sweep(c: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    c + Vec2::new(a.cos(), a.sin()) * r
}

/// The value arc of a knob at radius `r`; none at the rest position.
fn value_arc(c: Point, r: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    (b - a > 1e-4).then(|| arc_path(c, r, KNOB_START + a * KNOB_SWEEP, (b - a) * KNOB_SWEEP))
}

/// A dot, as a stroke of no length with round caps, so many dots make one path.
fn dot(path: &mut BezPath, at: Point) {
    path.move_to(at);
    path.line_to(at + Vec2::new(0.01, 0.0));
}

/// A soft round glow.
fn glow(c: &mut DisplayList, at: Point, radius: f64, color: Color, alpha: f32) {
    c.fill_with(
        Circle::new(at, radius),
        Brush::Gradient(Gradient::new_radial(at, radius as f32).with_stops([
            with_alpha(color, alpha),
            with_alpha(color, alpha * 0.4),
            with_alpha(color, 0.0),
        ])),
    );
}

// Hardware: sand-textured enamel, bronze.

/// The deepest and the brightest bronze.
const BRONZE: [Color; 2] = [rgb(0x4a, 0x2c, 0x10), rgb(0xe2, 0xb0, 0x6a)];

/// Sand-textured enamel with cast bronze knobs, ends and bezels, and a sieve under the name.
fn hardware() -> Look {
    let top = rgb(0xd8, 0xc4, 0x9e);
    let accent = rgb(0x8c, 0x2a, 0x08);
    let mut t = skin_base(
        top,
        rgb(0xc2, 0xa9, 0x7e),
        rgb(0x24, 0x14, 0x05),
        rgb(0x31, 0x1f, 0x0c),
        rgb(0x7a, 0x50, 0x24),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.knob_top = rgb(0x8a, 0x5c, 0x2a);
    t.knob_bottom = rgb(0x3c, 0x24, 0x0e);
    t.knob_track = rgb(0x2a, 0x1a, 0x0a);
    t.screw_light = rgb(0xf0, 0xce, 0x94);
    t.screw_dark = rgb(0x6a, 0x44, 0x1c);
    t.lcd = rgb(0x1d, 0x13, 0x08);
    t.button = rgb(0x46, 0x2d, 0x14);
    t.led_off = rgb(0x8a, 0x58, 0x28);
    let amber = rgb(0xff, 0xc4, 0x6a);
    let muted = rgb(0xd0, 0xa4, 0x6e);
    let mut style = PanelStyle {
        ears: Ears::Custom(bronze_ear),
        surface: Surface::Custom(sand_enamel),
        picture: Some(sieve),
        lettering: Lettering::Custom {
            caption: rgb(0x31, 0x1f, 0x0c),
            name: engraved_name,
            section: engraved_title,
        },
        knobs: Knobs::Custom(bronze_knob),
        windows: Windows::Custom(bronze_bezel),
        lcd_text: amber,
        lcd_muted: muted,
        button_text: rgb(0xfa, 0xe9, 0xc8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = amber;
    style.display.rule = with_alpha(muted, 0.45);
    Look::new(t, accent, style)
}

/// Sand in the enamel: dark and pale grains, and a pressed border.
fn sand_enamel(c: &mut DisplayList, _: &Theme, r: Rect) {
    let n = (r.area() / 70.0) as u32;
    let (mut dark, mut pale) = (BezPath::new(), BezPath::new());
    for (i, at) in scatter(r, n, 41).into_iter().enumerate() {
        dot(if i % 2 == 0 { &mut dark } else { &mut pale }, at);
    }
    c.stroke(
        &dark.into(),
        &round_stroke(0.9),
        &solid(Color::from_rgba8(0x60, 0x3c, 0x14, 66)),
    );
    c.stroke(
        &pale.into(),
        &round_stroke(1.0),
        &solid(Color::from_rgba8(0xff, 0xf6, 0xe0, 130)),
    );
    c.fill_with(
        r,
        vgrad(
            r.y0,
            r.y0 + 60.0,
            with_alpha(Color::WHITE, 0.16),
            with_alpha(Color::WHITE, 0.0),
        ),
    );
    let border = r.inset(-3.0);
    c.stroke_with(
        RoundedRect::from_rect(border + Vec2::new(0.0, 0.9), 5.0),
        0.9,
        with_alpha(Color::WHITE, 0.55),
    );
    c.stroke_with(
        RoundedRect::from_rect(border, 5.0),
        0.9,
        Color::from_rgba8(0x5a, 0x3a, 0x14, 110),
    );
}

/// A cast bronze end with two grooves.
fn bronze_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let stops = if left {
        [BRONZE[1], rgb(0x9a, 0x68, 0x32), BRONZE[0]]
    } else {
        [rgb(0xb4, 0x80, 0x44), rgb(0x8a, 0x5a, 0x28), BRONZE[0]]
    };
    c.fill_with(
        r,
        Brush::Gradient(Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops(stops)),
    );
    let (mut dark, mut lit) = (BezPath::new(), BezPath::new());
    for f in [0.2, 0.8] {
        let x = r.x0 + r.width() * f;
        dark.move_to(pt(x, r.y0));
        dark.line_to(pt(x, r.y1));
        lit.move_to(pt(x + 1.0, r.y0));
        lit.line_to(pt(x + 1.0, r.y1));
    }
    c.stroke(
        &dark.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.4)),
    );
    c.stroke(
        &lit.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.3)),
    );
}

/// A knurled bronze knob with a polished cap, in a ring of punched grains.
fn bronze_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut grains = BezPath::new();
    for i in 0..=10u32 {
        dot(&mut grains, on_sweep(center, 18.4, f64::from(i) / 10.0));
    }
    c.stroke(&grains.into(), &round_stroke(1.7), &solid(theme.text_muted));
    if let Some(arc) = value_arc(center, 15.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.3), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.4, 2.8), 13.4),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(center, 13.2),
        Brush::Gradient(
            Gradient::new_linear(center - Vec2::new(9.0, 9.0), center + Vec2::new(9.0, 9.0))
                .with_stops([BRONZE[1], rgb(0x94, 0x62, 0x2c), BRONZE[0]]),
        ),
    );
    let mut knurl = BezPath::new();
    for i in 0..28u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 28.0;
        let d = Vec2::new(a.cos(), a.sin());
        knurl.move_to(center + d * 10.8);
        knurl.line_to(center + d * 13.2);
    }
    c.stroke(
        &knurl.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(BRONZE[0], 0.8)),
    );
    c.fill_with(
        Circle::new(center, 10.0),
        Brush::Gradient(
            Gradient::new_linear(center - Vec2::new(7.0, 7.0), center + Vec2::new(7.0, 7.0))
                .with_stops([
                    rgb(0xf6, 0xd4, 0x9a),
                    rgb(0xbc, 0x88, 0x48),
                    rgb(0x8e, 0x5e, 0x2a),
                ]),
        ),
    );
    c.stroke_with(Circle::new(center, 6.5), 0.7, with_alpha(BRONZE[0], 0.35));
    c.stroke(
        &Line::new(on_sweep(center, 2.0, n), on_sweep(center, 12.2, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x1e, 0x0e, 0x02)),
    );
}

/// A bevelled bronze frame around a window.
fn bronze_bezel(c: &mut DisplayList, _: &Theme, w: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(w.inflate(1.0, 1.0), 4.5),
        2.4,
        Brush::Gradient(
            Gradient::new_linear(pt(w.x0, w.y0), pt(w.x0, w.y1)).with_stops([
                BRONZE[0],
                rgb(0x9a, 0x68, 0x30),
                BRONZE[1],
            ]),
        ),
    );
    c.stroke_with(
        RoundedRect::from_rect(w.inset(-0.6), 3.0),
        1.2,
        with_alpha(Color::BLACK, 0.6),
    );
}

/// The name stamped into the enamel.
fn engraved_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut lit = run.clone();
    lit.pos += Vec2::new(0.0, 1.1);
    lit.color = with_alpha(Color::WHITE, 0.75);
    c.text(&lit);
    c.text(&run);
}

/// A title with a pressed groove under it.
fn engraved_title(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s, theme.text);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        1.0,
        Color::from_rgba8(0x5a, 0x3a, 0x14, 190),
    );
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 1.1), pt(s.rect.x1, y + 1.1)),
        1.0,
        with_alpha(Color::WHITE, 0.6),
    );
}

/// The words of a section title, in their place.
fn title(c: &mut DisplayList, theme: &Theme, s: &Section, color: Color) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            theme.section_size + 0.5,
            color,
        )
        .weight(700)
        .spacing(0.8),
    );
}

/// A bronze sieve pouring a thread of grain onto a heap.
fn sieve(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let w = area.width();
    let rx = w * 0.43;
    let ry = rx * 0.34;
    let depth = (area.height() * 0.07).min(17.0);
    let rim = pt(cx, area.y0 + ry + (area.height() * 0.08).min(34.0));
    let foot = area.y1 - 8.0;
    let heap_h = (area.height() * 0.27).min(w * 0.62);
    let apex = pt(cx, foot - heap_h);

    // Shadow of the heap on the panel.
    c.fill_with(
        Ellipse::new(pt(cx + 4.0, foot), (w * 0.47, 6.0), 0.0),
        with_alpha(Color::BLACK, 0.2),
    );

    // The drum of the sieve.
    let low = rim + Vec2::new(0.0, depth);
    let mut drum = BezPath::new();
    drum.move_to(pt(cx - rx, rim.y));
    drum.line_to(pt(cx - rx, low.y));
    drum.curve_to(
        pt(cx - rx, low.y + ry * 1.33),
        pt(cx + rx, low.y + ry * 1.33),
        pt(cx + rx, low.y),
    );
    drum.line_to(pt(cx + rx, rim.y));
    drum.close_path();
    c.fill_with(
        drum,
        Brush::Gradient(
            Gradient::new_linear(pt(cx - rx, 0.0), pt(cx + rx, 0.0)).with_stops([
                rgb(0x8a, 0x5a, 0x26),
                rgb(0xe8, 0xb8, 0x72),
                rgb(0x8e, 0x5e, 0x2a),
                BRONZE[0],
            ]),
        ),
    );
    let mouth = Ellipse::new(rim, (rx, ry), 0.0);
    c.fill_with(mouth, rgb(0x3a, 0x24, 0x0e));
    // The wire mesh, seen in the mouth, with what is still to fall through it.
    clipped(c, mouth.to_path(0.1), |c| {
        let mut mesh = BezPath::new();
        let mut x = cx - rx - ry * 2.0;
        while x < cx + rx + ry * 2.0 {
            mesh.move_to(pt(x, rim.y - ry));
            mesh.line_to(pt(x + ry * 2.0, rim.y + ry));
            mesh.move_to(pt(x, rim.y + ry));
            mesh.line_to(pt(x + ry * 2.0, rim.y - ry));
            x += 6.0;
        }
        c.stroke(
            &mesh.into(),
            &Stroke::new(0.6),
            &solid(rgb(0xc8, 0x98, 0x58)),
        );
        let mut load = BezPath::new();
        let heap = Rect::new(
            cx - rx * 0.6,
            rim.y - ry * 0.3,
            cx + rx * 0.5,
            rim.y + ry * 0.7,
        );
        for at in scatter(heap, 130, 5) {
            dot(&mut load, at);
        }
        c.stroke(
            &load.into(),
            &round_stroke(1.8),
            &solid(rgb(0xf0, 0xd6, 0xa0)),
        );
    });
    c.stroke_with(mouth, 2.2, rgb(0xf0, 0xc8, 0x86));
    c.stroke_with(Ellipse::new(rim, (rx - 1.6, ry - 1.2), 0.0), 0.8, BRONZE[0]);

    // The thread of grain, spreading as it falls.
    let from = low.y + ry + 2.0;
    let mut core = BezPath::new();
    core.move_to(pt(cx - 1.4, from));
    core.line_to(pt(cx - 3.6, apex.y + 3.0));
    core.line_to(pt(cx + 3.6, apex.y + 3.0));
    core.line_to(pt(cx + 1.4, from));
    core.close_path();
    c.fill_with(
        core,
        vgrad(
            from,
            apex.y,
            Color::from_rgba8(0x8a, 0x58, 0x1e, 190),
            Color::from_rgba8(0x8a, 0x58, 0x1e, 80),
        ),
    );
    let (mut near, mut far) = (BezPath::new(), BezPath::new());
    let unit = Rect::new(0.0, 0.0, 1.0, 1.0);
    for (i, at) in scatter(unit, 300, 11).into_iter().enumerate() {
        let y = from + (apex.y - from) * at.y;
        let spread = 1.6 + 7.0 * at.y * at.y;
        let p = pt(cx + (at.x - 0.5) * spread * 2.0, y);
        dot(if i % 3 == 0 { &mut far } else { &mut near }, p);
    }
    c.stroke(
        &near.into(),
        &round_stroke(1.4),
        &solid(rgb(0x7a, 0x4c, 0x18)),
    );
    c.stroke(
        &far.into(),
        &round_stroke(1.0),
        &solid(rgb(0xa8, 0x78, 0x38)),
    );

    // The heap, lit from the left.
    let left = pt(cx - w * 0.47, foot);
    let right = pt(cx + w * 0.47, foot);
    let mut heap = BezPath::new();
    heap.move_to(left);
    heap.curve_to(
        pt(left.x + w * 0.2, foot - 3.0),
        pt(cx - 9.0, apex.y + 6.0),
        apex,
    );
    heap.curve_to(
        pt(cx + 9.0, apex.y + 6.0),
        pt(right.x - w * 0.2, foot - 3.0),
        right,
    );
    heap.close_path();
    c.fill_with(
        heap.clone(),
        vgrad(apex.y, foot, rgb(0xe9, 0xc6, 0x84), rgb(0xb8, 0x8c, 0x4c)),
    );
    clipped(c, heap, |c| {
        let mut shade = BezPath::new();
        shade.move_to(apex);
        shade.curve_to(
            pt(cx + 8.0, apex.y + heap_h * 0.4),
            pt(cx - 4.0, apex.y + heap_h * 0.7),
            pt(cx + 10.0, foot),
        );
        shade.line_to(right);
        shade.line_to(pt(right.x, apex.y));
        shade.close_path();
        c.fill_with(shade, Color::from_rgba8(0x5a, 0x30, 0x0c, 120));
        let (mut dark, mut lit) = (BezPath::new(), BezPath::new());
        let body = Rect::new(left.x, apex.y, right.x, foot);
        for (i, at) in scatter(body, 420, 19).into_iter().enumerate() {
            dot(if i % 2 == 0 { &mut dark } else { &mut lit }, at);
        }
        c.stroke(
            &dark.into(),
            &round_stroke(1.1),
            &solid(rgb(0x6e, 0x44, 0x16)),
        );
        c.stroke(
            &lit.into(),
            &round_stroke(1.1),
            &solid(rgb(0xfa, 0xe2, 0xb0)),
        );
    });
    // Grains that rolled off.
    let mut stray = BezPath::new();
    let floor = Rect::new(area.x0 + 2.0, foot - 5.0, area.x1 - 2.0, foot + 5.0);
    for at in scatter(floor, 26, 29) {
        dot(&mut stray, at);
    }
    c.stroke(
        &stray.into(),
        &round_stroke(1.4),
        &solid(rgb(0x7a, 0x4c, 0x18)),
    );
}

// Dunes: a warm desert at dusk.

/// The low sun's gold, on titles and in the windows.
const GOLD: Color = rgb(0xff, 0xc4, 0x6c);

/// Plum dusk over burnt sand, ridges of dunes under a low sun, grains on the wind.
fn dunes() -> Look {
    let accent = rgb(0xff, 0xb3, 0x47);
    let top = rgb(0x2b, 0x17, 0x36);
    let mut t = skin_base(
        top,
        rgb(0x62, 0x29, 0x18),
        rgb(0xff, 0xf1, 0xdc),
        rgb(0xf8, 0xdc, 0xbc),
        rgb(0x52, 0x22, 0x16),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xf0, 0xbc, 0x8c);
    t.screw_dark = rgb(0x6c, 0x30, 0x20);
    t.bevel_light = Color::from_rgba8(255, 220, 180, 56);
    t.knob_top = rgb(0xc4, 0x74, 0x48);
    t.knob_bottom = rgb(0x6a, 0x2e, 0x1c);
    t.knob_track = rgb(0x1e, 0x0c, 0x12);
    t.lcd = rgb(0x1a, 0x0b, 0x13);
    t.button = rgb(0x3a, 0x17, 0x17);
    t.led_off = rgb(0x8a, 0x44, 0x2a);
    let muted = rgb(0xdd, 0xa4, 0x86);
    let mut style = PanelStyle {
        ears: Ears::Custom(sandstone_ear),
        surface: Surface::Custom(wind_ripples),
        picture: Some(desert),
        lettering: Lettering::Custom {
            caption: accent,
            name: dusk_name,
            section: ridge_title,
        },
        knobs: Knobs::Custom(raked_knob),
        windows: Windows::Custom(sunlit_frame),
        lcd_text: GOLD,
        lcd_muted: muted,
        button_text: rgb(0xff, 0xea, 0xd0),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = GOLD;
    style.display.rule = with_alpha(muted, 0.45);
    Look::new(t, accent, style)
}

/// Faint ripples in the sand over the lower half of the panel.
fn wind_ripples(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut lit, mut shade) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + r.height() * 0.45;
    let mut k = 0.0f64;
    while y < r.y1 + 6.0 {
        let wave = |x: f64| (x * 0.021 + k * 1.3).sin() * 3.0 + (x * 0.0063 + k).sin() * 5.0;
        let mut x = r.x0;
        lit.move_to(pt(x, y + wave(x)));
        shade.move_to(pt(x, y + wave(x) + 2.0));
        while x < r.x1 {
            x += 14.0;
            lit.line_to(pt(x, y + wave(x)));
            shade.line_to(pt(x, y + wave(x) + 2.0));
        }
        y += 15.0;
        k += 1.0;
    }
    c.stroke(
        &lit.into(),
        &Stroke::new(1.0),
        &solid(Color::from_rgba8(0xff, 0xc0, 0x90, 12)),
    );
    c.stroke(
        &shade.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(Color::BLACK, 0.08)),
    );
}

/// An end of banded sandstone.
fn sandstone_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        vgrad(r.y0, r.y1, rgb(0x6e, 0x34, 0x42), rgb(0xa8, 0x50, 0x2a)),
    );
    let mut strata = BezPath::new();
    let mut y = r.y0 + 9.0;
    let mut i = 0.0f64;
    while y < r.y1 {
        let lift = (i * 1.7).sin() * 5.0;
        strata.move_to(pt(r.x0, y));
        strata.curve_to(
            pt(r.x0 + r.width() * 0.3, y + lift),
            pt(r.x0 + r.width() * 0.7, y - lift),
            pt(r.x1, y + lift * 0.5),
        );
        y += 11.0 + (i * 2.3).sin() * 5.0;
        i += 1.0;
    }
    c.stroke(
        &strata.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.16)),
    );
    let inner = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(inner, r.y0), pt(inner, r.y1)),
        1.0,
        Color::from_rgba8(0xff, 0xb3, 0x47, 150),
    );
}

/// A clay knob with sand raked in rings around its hub, under a low light.
fn raked_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(1.6),
        &solid(Color::from_rgba8(0xff, 0xe0, 0xc0, 56)),
    );
    if let Some(arc) = value_arc(center, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(-2.0, 3.4), 13.0),
        with_alpha(Color::BLACK, 0.38),
    );
    c.fill_with(
        Circle::new(center, 13.0),
        Brush::Gradient(
            Gradient::new_linear(center + Vec2::new(9.0, -9.0), center + Vec2::new(-9.0, 9.0))
                .with_stops([rgb(0xe8, 0x9a, 0x5e), theme.knob_top, theme.knob_bottom]),
        ),
    );
    for r in [9.6, 6.2] {
        c.stroke_with(
            Circle::new(center + Vec2::new(-0.5, 0.7), r),
            0.9,
            with_alpha(Color::BLACK, 0.22),
        );
        c.stroke_with(
            Circle::new(center, r),
            0.7,
            Color::from_rgba8(0xff, 0xd0, 0xa0, 80),
        );
    }
    // The sunlit crescent.
    c.stroke(
        &arc_path(center, 12.4, -1.25, 1.35).into(),
        &round_stroke(1.2),
        &solid(Color::from_rgba8(0xff, 0xe2, 0xa8, 190)),
    );
    let pointer = Line::new(on_sweep(center, 2.4, n), on_sweep(center, 11.2, n));
    c.stroke(
        &pointer.into(),
        &round_stroke(4.0),
        &solid(Color::from_rgba8(0x2a, 0x0c, 0x08, 166)),
    );
    c.stroke(
        &pointer.into(),
        &round_stroke(2.2),
        &solid(rgb(0xff, 0xf4, 0xe2)),
    );
}

/// A thin frame catching the sunset along its foot.
fn sunlit_frame(c: &mut DisplayList, _: &Theme, w: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(w, 4.0),
        1.3,
        vgrad(w.y0, w.y1, rgb(0x8c, 0x4a, 0x52), rgb(0xf0, 0x98, 0x50)),
    );
}

/// The name with the long shadow of a low sun.
fn dusk_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(-1.2, 1.3);
    under.color = rgb(0xc0, 0x4a, 0x28);
    c.text(&under);
    c.text(&run);
}

/// A gold title over a rule that runs out like a ridge.
fn ridge_title(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s, GOLD);
    let y = s.rect.y0 + 10.5;
    let (x0, x1) = (s.rect.x0, s.rect.x1);
    let crest = x0 + (x1 - x0) * 0.3;
    let mut ridge = BezPath::new();
    ridge.move_to(pt(x0, y + 0.8));
    ridge.curve_to(
        pt(x0 + (crest - x0) * 0.6, y + 0.8),
        pt(crest - 6.0, y - 1.0),
        pt(crest, y - 1.0),
    );
    ridge.curve_to(
        pt(crest + 12.0, y + 0.5),
        pt(crest + 20.0, y + 0.8),
        pt(x1, y + 0.4),
    );
    c.stroke(
        &ridge.into(),
        &Stroke::new(1.0),
        &Brush::Gradient(
            Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0))
                .with_stops([GOLD, with_alpha(GOLD, 0.3)]),
        ),
    );
}

/// A low sun, far to near ridges with a lit and a shaded face, and grains blown off the crests.
fn desert(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (x0, x1, w, h) = (area.x0, area.x1, area.width(), area.height());
    let horizon = area.y0 + h * 0.6;
    let sun = pt(x0 + w * 0.62, horizon - (h * 0.09).min(30.0));
    let radius = (w * 0.24).min(h * 0.16);
    glow(c, sun, radius * 2.1, rgb(0xff, 0x8a, 0x3c), 0.5);
    c.fill_with(
        Circle::new(sun, radius),
        vgrad(
            sun.y - radius,
            sun.y + radius,
            rgb(0xff, 0xe6, 0x9c),
            rgb(0xff, 0x70, 0x38),
        ),
    );

    // Wind high in the sky: thin streaks of carried sand, finer towards the top.
    let mut wind = BezPath::new();
    let mut carried = BezPath::new();
    let sky = horizon - area.y0;
    for (i, (fy, fx, long)) in [(0.16, 0.0, 0.75), (0.34, 0.25, 0.75), (0.52, 0.0, 0.55)]
        .into_iter()
        .enumerate()
    {
        let y = area.y0 + sky * fy;
        let (from, to) = (x0 + w * fx, x0 + w * (fx + long));
        for lift in [0.0, 4.0] {
            wind.move_to(pt(from + lift * 2.0, y + lift));
            wind.curve_to(
                pt(from + (to - from) * 0.35, y + lift - 7.0),
                pt(from + (to - from) * 0.65, y + lift + 5.0),
                pt(to - lift * 3.0, y + lift - 3.0),
            );
        }
        for at in scatter(Rect::new(from, y - 6.0, to, y + 9.0), 14, 90 + i as u64) {
            dot(&mut carried, at);
        }
    }
    c.stroke(
        &wind.into(),
        &round_stroke(0.6),
        &solid(Color::from_rgba8(0xff, 0xd8, 0xb8, 46)),
    );
    c.stroke(
        &carried.into(),
        &round_stroke(1.0),
        &solid(Color::from_rgba8(0xff, 0xd8, 0xb0, 120)),
    );

    let rest = area.y1 - horizon;
    // Each ridge: where its crest is across, its crest level and its height as parts of the
    // sand's height, the lit and the shaded face.
    let ridges = [
        (
            0.30,
            0.00,
            0.16,
            rgb(0xb4, 0x5c, 0x5c),
            rgb(0x84, 0x3c, 0x50),
        ),
        (
            0.78,
            0.17,
            0.20,
            rgb(0xd4, 0x74, 0x44),
            rgb(0x8e, 0x38, 0x34),
        ),
        (
            0.30,
            0.38,
            0.26,
            rgb(0xe8, 0x90, 0x44),
            rgb(0x78, 0x2a, 0x22),
        ),
        (
            0.70,
            0.64,
            0.30,
            rgb(0xac, 0x52, 0x28),
            rgb(0x48, 0x18, 0x18),
        ),
    ];
    for (fx, top, tall, lit, shade) in ridges {
        let crest = pt(x0 + w * fx, horizon + rest * top);
        let drop = rest * tall;
        let (west, east) = (crest.y + drop * 0.8, crest.y + drop);
        let mut face = BezPath::new();
        face.move_to(pt(x0, west));
        face.curve_to(
            pt(x0 + (crest.x - x0) * 0.4, west - drop * 0.2),
            pt(x0 + (crest.x - x0) * 0.7, crest.y),
            crest,
        );
        face.curve_to(
            pt(crest.x + (x1 - crest.x) * 0.35, crest.y + drop * 0.25),
            pt(crest.x + (x1 - crest.x) * 0.65, east),
            pt(x1, east - drop * 0.15),
        );
        face.line_to(pt(x1, area.y1));
        face.line_to(pt(x0, area.y1));
        face.close_path();
        c.fill_with(
            face,
            vgrad(crest.y, crest.y + drop * 2.0, lit, mix(lit, shade, 0.6)),
        );
        // The slip face, behind a ridge line that winds down from the crest.
        let foot = crest.y + drop * 1.7;
        let mut slip = BezPath::new();
        slip.move_to(crest);
        slip.curve_to(
            pt(crest.x + 16.0, crest.y + drop * 0.6),
            pt(crest.x - 22.0, crest.y + drop * 0.9),
            pt(crest.x - 6.0, foot),
        );
        slip.line_to(pt(x1, foot));
        slip.line_to(pt(x1, east - drop * 0.15));
        slip.curve_to(
            pt(crest.x + (x1 - crest.x) * 0.65, east),
            pt(crest.x + (x1 - crest.x) * 0.35, crest.y + drop * 0.25),
            crest,
        );
        slip.close_path();
        c.fill_with(slip, vgrad(crest.y, foot, shade, with_alpha(shade, 0.25)));
        // Grains lifted off the crest.
        let mut blown = BezPath::new();
        let unit = Rect::new(0.0, 0.0, 1.0, 1.0);
        for at in scatter(unit, 34, (fx * 100.0) as u64) {
            let d = at.x * at.x;
            dot(
                &mut blown,
                pt(
                    crest.x - d * w * 0.45,
                    crest.y - 1.0 - d * 12.0 + (at.y - 0.5) * (1.0 + d * 12.0),
                ),
            );
        }
        c.stroke(
            &blown.into(),
            &round_stroke(1.0),
            &solid(Color::from_rgba8(0xff, 0xd8, 0x9c, 190)),
        );
    }
    // The sand dies away into the panel at the foot.
    c.fill_with(
        Rect::new(x0, area.y1 - 26.0, x1, area.y1),
        vgrad(
            area.y1 - 26.0,
            area.y1,
            Color::from_rgba8(0x5e, 0x27, 0x18, 0),
            rgb(0x5e, 0x27, 0x18),
        ),
    );
}

// Nebula: a particle cloud on black.

/// The rose of the cloud.
const ROSE: Color = rgb(0xff, 0x6f, 0xae);
/// The violet of the cloud.
const VIOLET: Color = rgb(0x8e, 0x6c, 0xff);

/// Near black, a cloud of particles in violet and rose, knobs as small planets.
fn nebula() -> Look {
    let top = rgb(0x12, 0x09, 0x1f);
    let mut t = skin_base(
        top,
        rgb(0x05, 0x03, 0x0a),
        rgb(0xf4, 0xee, 0xff),
        rgb(0xc6, 0xb6, 0xe2),
        rgb(0x07, 0x05, 0x0e),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xb0, 0x9c, 0xd8);
    t.screw_dark = rgb(0x3c, 0x2c, 0x60);
    t.bevel_light = Color::from_rgba8(200, 170, 255, 50);
    t.knob_top = rgb(0x4a, 0x2e, 0x78);
    t.knob_bottom = rgb(0x10, 0x08, 0x20);
    t.knob_track = rgb(0x1c, 0x10, 0x30);
    t.lcd = rgb(0x09, 0x05, 0x11);
    t.button = rgb(0x1e, 0x0f, 0x32);
    t.led_off = rgb(0x52, 0x24, 0x58);
    let pink = rgb(0xff, 0x8c, 0xc2);
    let muted = rgb(0xa9, 0x93, 0xd4);
    let mut style = PanelStyle {
        ears: Ears::Custom(star_ear),
        surface: Surface::Custom(star_field),
        picture: Some(cloud),
        lettering: Lettering::Custom {
            caption: pink,
            name: glowing_name,
            section: trail_title,
        },
        knobs: Knobs::Custom(orb_knob),
        windows: Windows::Custom(corner_frame),
        lcd_text: pink,
        lcd_muted: muted,
        button_text: rgb(0xf4, 0xe8, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = pink;
    style.display.rule = with_alpha(muted, 0.45);
    Look::new(t, ROSE, style)
}

/// Faint stars and two far clouds behind the controls.
fn star_field(c: &mut DisplayList, _: &Theme, r: Rect) {
    for (fx, fy, radius, color) in [(0.82, 0.18, 190.0, VIOLET), (0.45, 0.9, 230.0, ROSE)] {
        let at = pt(r.x0 + fx * r.width(), r.y0 + fy * r.height());
        glow(c, at, radius, color, 0.09);
    }
    let (mut faint, mut bright) = (BezPath::new(), BezPath::new());
    let n = (r.area() / 1100.0) as u32;
    for (i, at) in scatter(r, n, 61).into_iter().enumerate() {
        dot(if i % 9 == 0 { &mut bright } else { &mut faint }, at);
    }
    c.stroke(
        &faint.into(),
        &round_stroke(0.8),
        &solid(with_alpha(Color::WHITE, 0.2)),
    );
    c.stroke(
        &bright.into(),
        &round_stroke(1.3),
        &solid(with_alpha(Color::WHITE, 0.4)),
    );
}

/// A black end with star dust and a violet edge.
fn star_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        vgrad(r.y0, r.y1, rgb(0x1a, 0x0e, 0x2e), rgb(0x05, 0x03, 0x0a)),
    );
    let mut dust = BezPath::new();
    for at in scatter(r, (r.area() / 130.0) as u32, if left { 3 } else { 4 }) {
        dot(&mut dust, at);
    }
    c.stroke(
        &dust.into(),
        &round_stroke(0.9),
        &solid(Color::from_rgba8(0xd8, 0xc0, 0xff, 128)),
    );
    let x = if left { r.x1 - 0.7 } else { r.x0 + 0.7 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.2,
        vgrad(r.y0, r.y1, VIOLET, ROSE),
    );
}

/// A small planet with a lit limb; its value is a trail of particles that thickens to the end.
fn orb_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.8),
        &solid(Color::from_rgba8(0xc0, 0xa0, 0xff, 70)),
    );
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    if (n - from).abs() > 1e-4 {
        // Sparse small dots at the start, dense large ones at the value.
        let mut trail = [BezPath::new(), BezPath::new(), BezPath::new()];
        let count = ((n - from).abs() * 30.0).ceil() as u32 + 1;
        for i in 0..count {
            let f = f64::from(i) / f64::from((count - 1).max(1));
            let part = ((f * 3.0) as usize).min(2);
            dot(
                &mut trail[part],
                on_sweep(center, 16.6, from + (n - from) * f),
            );
        }
        for (i, path) in trail.into_iter().enumerate() {
            let color = mix(VIOLET, accent, [0.25, 0.65, 1.0][i]);
            c.stroke(
                &path.into(),
                &round_stroke([1.8, 2.5, 3.1][i]),
                &solid(color),
            );
        }
        glow(c, on_sweep(center, 16.6, n), 6.0, accent, 0.7);
    }
    c.fill_with(
        Circle::new(center, 12.6),
        Brush::Gradient(
            Gradient::new_radial(center - Vec2::new(5.0, 6.0), 21.0).with_stops([
                rgb(0x9a, 0x78, 0xd8),
                theme.knob_top,
                theme.knob_bottom,
            ]),
        ),
    );
    c.stroke(
        &arc_path(center, 12.1, 0.05, 1.9).into(),
        &round_stroke(1.0),
        &solid(with_alpha(accent, 0.85)),
    );
    c.stroke(
        &Line::new(on_sweep(center, 3.0, n), on_sweep(center, 10.6, n)).into(),
        &round_stroke(2.3),
        &solid(Color::WHITE),
    );
}

/// A violet hairline with rose corners, like a sighting frame.
fn corner_frame(c: &mut DisplayList, _: &Theme, w: Rect) {
    c.stroke_with(RoundedRect::from_rect(w, 3.0), 0.9, with_alpha(VIOLET, 0.6));
    let arm = 7.0f64.min(w.height() * 0.3);
    let o = w.inflate(1.2, 1.2);
    let mut corners = BezPath::new();
    for (x, y, dx, dy) in [
        (o.x0, o.y0, 1.0, 1.0),
        (o.x1, o.y0, -1.0, 1.0),
        (o.x0, o.y1, 1.0, -1.0),
        (o.x1, o.y1, -1.0, -1.0),
    ] {
        corners.move_to(pt(x + arm * dx, y));
        corners.line_to(pt(x, y));
        corners.line_to(pt(x, y + arm * dy));
    }
    c.stroke(&corners.into(), &round_stroke(1.4), &solid(ROSE));
}

/// The name in a halo of violet and rose.
fn glowing_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    for (dx, dy, color) in [(-1.3, -0.6, VIOLET), (1.4, 0.9, ROSE)] {
        let mut halo = run.clone();
        halo.pos += Vec2::new(dx, dy);
        halo.color = with_alpha(color, 0.75);
        c.text(&halo);
    }
    c.text(&run);
}

/// A title over a line of particles that thins out.
fn trail_title(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s, rgb(0xd8, 0xc4, 0xff));
    let y = s.rect.y0 + 10.5;
    let (mut near, mut far) = (BezPath::new(), BezPath::new());
    let (mut x, mut step) = (s.rect.x0 + 1.0, 2.6);
    while x < s.rect.x1 {
        dot(if step < 4.5 { &mut near } else { &mut far }, pt(x, y));
        x += step;
        step *= 1.04;
    }
    c.stroke(&near.into(), &round_stroke(1.8), &solid(ROSE));
    c.stroke(
        &far.into(),
        &round_stroke(1.2),
        &solid(with_alpha(VIOLET, 0.9)),
    );
}

/// A stream of gas and grains that winds down into a two-armed swirl, and a few stars.
fn cloud(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let cx = area.center().x;
    let eye = pt(cx, area.y0 + h * 0.64);
    let (rx, ry) = (w * 0.48, (h * 0.25).min(w * 0.95));
    let feed = |t: f64| {
        // From the top of the column down to the rim of the swirl.
        pt(
            cx + (t * 5.2 + 0.4).sin() * w * 0.2 * (1.0 - 0.4 * t) + w * 0.1 * t,
            area.y0 + 8.0 + (eye.y - ry * 0.7 - area.y0 - 8.0) * t,
        )
    };
    // The arm `side` (0 or 1) at `t` from the eye to its tip.
    let arm = |side: f64, t: f64| {
        let a = side * std::f64::consts::PI + t * 4.4 - 0.6;
        eye + Vec2::new(a.cos() * rx * t, a.sin() * ry * t)
    };
    glow(c, eye, rx * 1.25, VIOLET, 0.34);
    for (at, radius, color, alpha) in [
        (feed(0.25), 0.42, VIOLET, 0.26),
        (feed(0.75), 0.46, ROSE, 0.22),
        (arm(0.0, 0.55), 0.46, ROSE, 0.40),
        (arm(1.0, 0.6), 0.42, ROSE, 0.30),
        (arm(1.0, 0.9), 0.36, VIOLET, 0.34),
        (eye, 0.34, rgb(0xff, 0xc0, 0xe4), 0.75),
    ] {
        glow(c, at, w * radius, color, alpha);
    }
    let unit = Rect::new(0.0, 0.0, 1.0, 1.0);
    let mut paths = [
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
    ];
    // Grains: close to their line for the most part, a few far from it.
    let jitter = |s: Point, width: f64| {
        let (u, v) = (s.x - 0.5, s.y - 0.5);
        Vec2::new(u * u.abs(), v * v.abs()) * width * 4.0
    };
    let along = scatter(unit, 260, 71);
    for (i, (p, s)) in along.into_iter().zip(scatter(unit, 260, 72)).enumerate() {
        let at = feed(p.x) + jitter(s, 5.0 + 9.0 * p.x);
        let colour = if i % 31 == 0 {
            3
        } else {
            usize::from((p.x * 7.0).sin() > 0.2)
        };
        dot(&mut paths[colour], at);
    }
    let along = scatter(unit, 800, 73);
    for (i, (p, s)) in along.into_iter().zip(scatter(unit, 800, 74)).enumerate() {
        let t = p.x.powf(0.8);
        let side = f64::from(u8::from(i % 2 == 0));
        let at = arm(side, t) + jitter(s, 4.0 + 13.0 * t);
        let colour = if i % 41 == 0 {
            3
        } else if t < 0.3 {
            2
        } else {
            usize::from((i % 2 == 0) != (t > 0.75))
        };
        let at = pt(at.x.clamp(area.x0 + 1.0, area.x1 - 1.0), at.y);
        dot(&mut paths[colour], at);
    }
    let inks = [
        (rgb(0xb4, 0x98, 0xff), 1.1),
        (rgb(0xff, 0x8c, 0xc0), 1.1),
        (rgb(0xff, 0xe4, 0xf4), 1.2),
        (Color::WHITE, 1.9),
    ];
    for (path, (color, width)) in paths.into_iter().zip(inks) {
        c.stroke(&path.into(), &round_stroke(width), &solid(color));
    }
    // The bright eye and three flaring stars.
    glow(c, eye, 10.0, Color::WHITE, 0.95);
    let mut flares = BezPath::new();
    for (at, reach) in [
        (eye, 12.0),
        (pt(area.x0 + w * 0.16, area.y0 + h * 0.3), 5.0),
        (pt(area.x0 + w * 0.8, area.y0 + h * 0.93), 4.0),
    ] {
        flares.move_to(at - Vec2::new(reach, 0.0));
        flares.line_to(at + Vec2::new(reach, 0.0));
        flares.move_to(at - Vec2::new(0.0, reach));
        flares.line_to(at + Vec2::new(0.0, reach));
    }
    c.stroke(
        &flares.into(),
        &round_stroke(0.7),
        &solid(Color::from_rgba8(255, 255, 255, 216)),
    );
}
