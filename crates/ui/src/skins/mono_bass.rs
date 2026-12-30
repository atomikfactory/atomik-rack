//! The skins of the Mono Bass: Hardware, Synthwave and Deep Sea.

use crate::canvas::{Canvas, CanvasExt, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.mono-bass";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::DeepSea => Some(deep_sea()),
        _ => None,
    }
}

/// Brushed silver with wood ends.
fn hardware() -> Look {
    let top = rgb(0xcf, 0xd2, 0xd4);
    let accent = rgb(0xa8, 0x24, 0x14);
    let mut t = skin_base(
        top,
        rgb(0xac, 0xb0, 0xb3),
        rgb(0x14, 0x15, 0x17),
        rgb(0x24, 0x26, 0x29),
        rgb(0x6d, 0x35, 0x17),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    let style = PanelStyle {
        ears: Ears::Wood,
        surface: Surface::Brushed,
        ..crate::skin::gear_style()
    };
    Look::new(t, accent, style)
}

/// Two neon colours, pink and cyan, on indigo to violet, with a night drive under the name.
fn synthwave() -> Look {
    let pink = rgb(0xff, 0x3d, 0x9a);
    let cyan = rgb(0x45, 0xe4, 0xf0);
    let mut t = skin_base(
        rgb(0x17, 0x11, 0x3a),
        rgb(0x4c, 0x12, 0x52),
        rgb(0xf6, 0xf0, 0xff),
        rgb(0xd6, 0xca, 0xf2),
        rgb(0x0c, 0x09, 0x17),
    );
    t.plate = rgb(0x17, 0x11, 0x3a);
    t.screw_light = rgb(0xb9, 0xb4, 0xd4);
    t.screw_dark = rgb(0x48, 0x42, 0x68);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 46);
    t.knob_top = rgb(0x34, 0x2b, 0x60);
    t.knob_bottom = rgb(0x0e, 0x0a, 0x22);
    t.knob_track = rgb(0x0b, 0x07, 0x1c);
    t.led_off = rgb(0x4a, 0x1f, 0x45);
    t.lcd = rgb(0x07, 0x04, 0x0f);
    t.button = rgb(0x14, 0x0c, 0x2a);
    // Wider, so the name carries the panel.
    t.name_size = 18.0;
    let style = PanelStyle {
        ears: Ears::Neon(pink),
        surface: Surface::Plain,
        picture: Some(night_drive),
        lettering: Lettering::Neon {
            title: cyan,
            shadow: pink,
        },
        knobs: Knobs::Rimmed,
        windows: Windows::Outline(pink),
        bar: pink,
        lcd_text: cyan,
        lcd_muted: rgb(0x52, 0xbd, 0xca),
        button_text: rgb(0xe9, 0xfb, 0xff),
        ..crate::skin::gear_style()
    };
    Look::new(t, pink, style)
}

/// The horizon and grid colour of the night drive.
const HORIZON: Color = rgb(0xff, 0x3d, 0x9a);
/// The sun, top and bottom.
const SUN: [Color; 2] = [rgb(0xff, 0xd4, 0x4a), rgb(0xff, 0x2f, 0x8e)];

/// A striped sun setting behind a horizon, over a perspective grid, with a few stars.
fn night_drive(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let sky = area.y0 + area.height() * 0.56;
    let radius = (area.width() * 0.44).min((sky - area.y0) * 0.45);

    let mut stars = BezPath::new();
    for (i, (fx, fy)) in [
        (0.14, 0.06),
        (0.72, 0.03),
        (0.46, 0.17),
        (0.90, 0.24),
        (0.08, 0.31),
        (0.62, 0.36),
        (0.30, 0.46),
        (0.84, 0.50),
    ]
    .into_iter()
    .enumerate()
    {
        let at = pt(area.x0 + fx * area.width(), area.y0 + fy * (sky - area.y0));
        let arm = if i % 3 == 0 { 2.2 } else { 1.0 };
        stars.move_to(at - Vec2::new(arm, 0.0));
        stars.line_to(at + Vec2::new(arm, 0.0));
        stars.move_to(at - Vec2::new(0.0, arm));
        stars.line_to(at + Vec2::new(0.0, arm));
    }
    c.stroke(
        &stars.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.6)),
    );

    // The sun, cut into slices by gaps that widen on the way down. Its foot is under the
    // horizon.
    let middle = sky - radius * 0.72;
    let top = middle - radius;
    let mut slices = BezPath::new();
    let mut y = top;
    let (mut band, mut gap) = (radius * 0.95, 1.0);
    while y < sky {
        sun_slice(&mut slices, pt(cx, middle), radius, y, (y + band).min(sky));
        y += band + gap;
        band = (band * 0.34).max(3.2).min(radius * 0.26);
        gap += 0.75;
    }
    c.fill(&slices.into(), &vgrad(top, sky, SUN[0], SUN[1]));

    c.fill_with(
        Rect::new(area.x0, sky, area.x1, area.y1),
        vgrad(
            sky,
            area.y1,
            with_alpha(HORIZON, 0.28),
            with_alpha(HORIZON, 0.0),
        ),
    );
    let mut grid = BezPath::new();
    // Lines across, further apart as they come nearer.
    let mut step = 4.0;
    let mut y = sky + step;
    while y < area.y1 - 1.0 {
        grid.move_to(pt(area.x0, y));
        grid.line_to(pt(area.x1, y));
        step *= 1.3;
        y += step;
    }
    // Lines into the distance, fanning out from under the sun.
    for i in -4..=4 {
        let spread = f64::from(i);
        grid.move_to(pt(cx + spread * 5.0, sky));
        grid.line_to(pt(cx + spread * 30.0, area.y1));
    }
    // The grid dies away towards the foot, so the picture has no hard lower edge.
    c.stroke(
        &grid.into(),
        &Stroke::new(0.8),
        &vgrad(
            sky,
            area.y1,
            with_alpha(HORIZON, 0.85),
            with_alpha(HORIZON, 0.08),
        ),
    );
    let line = Line::new(pt(area.x0, sky), pt(area.x1, sky));
    c.stroke_with(line, 4.0, with_alpha(HORIZON, 0.3));
    c.stroke_with(line, 1.2, mix(HORIZON, Color::WHITE, 0.55));
}

/// Adds the slice of the disc at `center` between the heights `y0` and `y1` to `path`.
fn sun_slice(path: &mut BezPath, center: Point, radius: f64, y0: f64, y1: f64) {
    const STEPS: u32 = 16;
    // The edge is walked by angle from the top of the disc, so it stays round where it is flat.
    let angle = |y: f64| ((center.y - y) / radius).clamp(-1.0, 1.0).acos();
    let (a0, a1) = (angle(y0), angle(y1));
    let at = |i: u32, side: f64| {
        let a = a0 + (a1 - a0) * f64::from(i) / f64::from(STEPS);
        pt(
            center.x + side * radius * a.sin(),
            center.y - radius * a.cos(),
        )
    };
    path.move_to(at(0, -1.0));
    for i in 0..=STEPS {
        path.line_to(at(i, 1.0));
    }
    for i in (0..=STEPS).rev() {
        path.line_to(at(i, -1.0));
    }
    path.close_path();
}

// Deep Sea: blue water going black, light from above, sonar and a lantern fish below.

/// The glow of living things down there.
const GLOW: Color = rgb(0x6f, 0xf0, 0xd8);
/// The light of the lantern fish's lamps.
const PHOTOPHORE: Color = rgb(0xc8, 0xff, 0x9a);

fn deep_sea() -> Look {
    let top = rgb(0x0d, 0x45, 0x68);
    let mut t = skin_base(
        top,
        rgb(0x01, 0x06, 0x0e),
        rgb(0xee, 0xfa, 0xff),
        rgb(0xc8, 0xe4, 0xee),
        rgb(0x03, 0x10, 0x1a),
    );
    t.plate = top;
    t.screw_light = rgb(0x8c, 0xb8, 0xc0);
    t.screw_dark = rgb(0x1c, 0x3a, 0x46);
    t.bevel_light = Color::from_rgba8(190, 240, 255, 60);
    t.knob_top = rgb(0x0e, 0x36, 0x46);
    t.knob_bottom = rgb(0x01, 0x0a, 0x12);
    t.knob_track = rgb(0x01, 0x0a, 0x12);
    t.led_off = rgb(0x1c, 0x48, 0x50);
    t.lcd = rgb(0x01, 0x0c, 0x14);
    t.button = rgb(0x05, 0x1e, 0x2c);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(hull_rail),
        surface: Surface::Custom(light_shafts),
        picture: Some(lantern_fish),
        knobs: Knobs::Custom(sonar_knob),
        windows: Windows::Custom(porthole),
        bar: GLOW,
        lcd_text: rgb(0x8c, 0xfc, 0xe4),
        lcd_muted: rgb(0x5e, 0xc4, 0xd4),
        button_text: rgb(0xe4, 0xfa, 0xff),
        ..crate::skin::gear_style()
    };
    Look::new(t, GLOW, style)
}

/// A riveted rail of a pressure hull.
fn hull_rail(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        vgrad(r.y0, r.y1, rgb(0x14, 0x3c, 0x4c), rgb(0x02, 0x08, 0x0e)),
    );
    let cx = r.center().x;
    let mut rivets = BezPath::new();
    let mut y = r.y0 + 26.0;
    while y < r.y1 - 20.0 {
        for dx in [-4.0, 4.0] {
            rivets.move_to(pt(cx + dx, y));
            rivets.line_to(pt(cx + dx + 0.2, y));
        }
        y += 22.0;
    }
    c.stroke(
        &rivets.into(),
        &round_stroke(2.6),
        &solid(with_alpha(GLOW, 0.35)),
    );
    for x in [r.x0 + 0.5, r.x1 - 0.5] {
        c.stroke_with(
            Line::new(pt(x, r.y0), pt(x, r.y1)),
            1.0,
            with_alpha(Color::BLACK, 0.6),
        );
    }
}

/// Shafts of daylight slanting down from the surface, dying with depth, and drifting snow.
fn light_shafts(c: &mut DisplayList, _: &Theme, r: Rect) {
    let depth = r.height().min(360.0);
    // (place at the top, width, depth, strength); the first falls behind the name column.
    for (at, wide, deep, alpha) in [
        (0.015, 16.0, 1.0, 0.14),
        (0.07, 9.0, 0.7, 0.12),
        (0.26, 46.0, 0.9, 0.06),
        (0.52, 22.0, 0.6, 0.05),
        (0.72, 60.0, 0.75, 0.045),
    ] {
        let x = r.x0 + r.width() * at;
        let y = r.y0 + depth * deep;
        let lean = depth * deep * 0.22;
        let mut p = BezPath::new();
        p.move_to(pt(x, r.y0));
        p.line_to(pt(x + wide, r.y0));
        p.line_to(pt(x + wide * 1.9 + lean, y));
        p.line_to(pt(x + lean, y));
        p.close_path();
        let shade = rgb(0x9c, 0xf0, 0xf4);
        c.fill_with(
            p,
            vgrad(r.y0, y, with_alpha(shade, alpha), with_alpha(shade, 0.0)),
        );
    }
    let mut snow = BezPath::new();
    for at in crate::skin_paint::scatter(r, (r.area() / 2600.0) as u32, 17) {
        snow.move_to(at);
        snow.line_to(at + Vec2::new(0.3, 0.6));
    }
    c.stroke(
        &snow.into(),
        &round_stroke(1.2),
        &solid(with_alpha(GLOW, 0.22)),
    );
}

/// Sonar rings going out from a lantern fish, with the weed of the bottom under it.
fn lantern_fish(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let fish = pt(area.x0 + w * 0.5, area.y0 + h * 0.72);
    // The fish is as long as the column allows, or as the height does on a short panel.
    let k = (w / 80.0).min(h / 120.0);
    let at = |x: f64, y: f64| fish + Vec2::new(x, y) * k;
    // A halo of its own light.
    for (radius, alpha) in [(52.0, 0.04), (38.0, 0.06), (26.0, 0.07)] {
        c.fill_with(Circle::new(fish, radius * k), with_alpha(GLOW, alpha));
    }
    // The ping: rings fading as they travel up.
    for i in 0..6u32 {
        let radius = (48.0 + 32.0 * f64::from(i)) * k;
        let alpha = 0.55 - 0.085 * i as f32;
        c.stroke_with(Circle::new(fish, radius), 1.1, with_alpha(GLOW, alpha));
    }
    // Bubbles from its mouth up into the dark.
    for (dx, dy, radius) in [
        (-30.0, -16.0, 2.4),
        (-24.0, -34.0, 1.6),
        (-31.0, -52.0, 3.2),
        (-22.0, -78.0, 2.0),
        (-28.0, -108.0, 1.4),
    ] {
        c.stroke_with(
            Circle::new(at(dx, dy), radius * k),
            0.9,
            with_alpha(rgb(0xc8, 0xf4, 0xff), 0.7),
        );
    }
    let mut body = BezPath::new();
    body.move_to(at(-34.0, 1.0));
    body.curve_to(at(-30.0, -14.0), at(-6.0, -17.0), at(16.0, -5.0));
    body.line_to(at(22.0, -3.0));
    body.line_to(at(36.0, -14.0));
    body.quad_to(at(30.0, 0.0), at(36.0, 13.0));
    body.line_to(at(22.0, 3.0));
    body.line_to(at(16.0, 5.0));
    body.curve_to(at(0.0, 16.0), at(-24.0, 16.0), at(-34.0, 1.0));
    body.close_path();
    let mut fins = BezPath::new();
    // A sail on its back and a small fin under it, each spread on three rays.
    for [root, a, tip, b] in [
        [(-6.0, -12.0), (-1.0, -24.0), (12.0, -23.0), (9.0, -9.0)],
        [(-4.0, 11.0), (0.0, 18.0), (10.0, 20.0), (8.0, 8.0)],
    ] {
        let p = |v: (f64, f64)| at(v.0, v.1);
        fins.move_to(p(root));
        fins.line_to(p(a));
        fins.line_to(p(tip));
        fins.line_to(p(b));
        fins.close_path();
    }
    let fins: crate::canvas::Geom = fins.into();
    c.fill(&fins, &solid(with_alpha(GLOW, 0.3)));
    c.stroke(&fins, &Stroke::new(0.8), &solid(with_alpha(GLOW, 0.8)));
    c.fill(
        &body.clone().into(),
        &vgrad(
            fish.y - 15.0 * k,
            fish.y + 14.0 * k,
            rgb(0x2a, 0x6c, 0x8c),
            rgb(0x06, 0x18, 0x28),
        ),
    );
    c.stroke(
        &body.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(GLOW, 0.8)),
    );
    let mut face = BezPath::new();
    face.move_to(at(-34.0, 2.0));
    face.quad_to(at(-27.0, 8.0), at(-18.0, 6.0));
    face.move_to(at(-15.0, -11.0));
    face.quad_to(at(-10.0, 0.0), at(-15.0, 11.0));
    c.stroke(
        &face.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(GLOW, 0.7)),
    );
    // The eye of a creature of the dark: big and bright.
    let eye = at(-23.0, -4.0);
    c.fill_with(Circle::new(eye, 6.0 * k), rgb(0xe8, 0xff, 0xf4));
    c.fill_with(Circle::new(eye, 3.6 * k), rgb(0x02, 0x10, 0x18));
    c.fill_with(
        Circle::new(eye - Vec2::new(1.3, 1.5) * k, 1.2 * k),
        Color::WHITE,
    );
    // The row of lamps along its belly, each in its glow.
    for (x, y) in [
        (-18.0, 10.0),
        (-10.0, 11.0),
        (-2.0, 10.0),
        (6.0, 7.5),
        (13.0, 4.5),
        (19.0, 1.5),
    ] {
        c.fill_with(Circle::new(at(x, y), 3.6 * k), with_alpha(PHOTOPHORE, 0.25));
        c.fill_with(Circle::new(at(x, y), 1.6 * k), PHOTOPHORE);
    }
    // Weed on the floor of the sea.
    let mut weed = BezPath::new();
    for (fx, tall, sway) in [
        (0.08, 0.13, 7.0),
        (0.17, 0.08, -6.0),
        (0.8, 0.07, 5.0),
        (0.9, 0.15, -8.0),
    ] {
        let x = area.x0 + w * fx;
        let top = area.y1 - h * tall;
        weed.move_to(pt(x, area.y1));
        weed.curve_to(
            pt(x + sway, area.y1 - h * tall * 0.35),
            pt(x - sway, area.y1 - h * tall * 0.65),
            pt(x + sway * 0.3, top),
        );
    }
    c.stroke(
        &weed.into(),
        &round_stroke(2.6),
        &vgrad(
            area.y1 - h * 0.15,
            area.y1,
            with_alpha(GLOW, 0.55),
            with_alpha(GLOW, 0.1),
        ),
    );
}

/// A sonar scope: the sweep has lit the dial up to the value.
fn sonar_knob(c: &mut DisplayList, t: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    const DIAL: f64 = 13.0;
    let angle = |k: f64| KNOB_START + k * KNOB_SWEEP;
    let toward = |a: f64, r: f64| center + Vec2::new(a.cos(), a.sin()) * r;
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (angle(from.min(n)), angle(from.max(n)));
    c.fill_with(
        Circle::new(center + Vec2::new(0.0, 2.2), DIAL + 2.0),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(center, DIAL),
        vgrad(center.y - DIAL, center.y + DIAL, t.knob_top, t.knob_bottom),
    );
    if b - a > 1e-3 {
        let mut wedge = arc_path(center, DIAL - 1.0, a, b - a);
        wedge.line_to(center);
        wedge.close_path();
        c.fill(&wedge.into(), &solid(with_alpha(accent, 0.3)));
        c.stroke(
            &arc_path(center, 17.0, a, b - a).into(),
            &round_stroke(2.4),
            &solid(accent),
        );
    }
    c.stroke_with(Circle::new(center, 7.0), 0.7, with_alpha(GLOW, 0.3));
    // The steel bezel of the instrument, lit from above.
    c.stroke_with(
        Circle::new(center, DIAL + 0.6),
        2.0,
        vgrad(
            center.y - DIAL,
            center.y + DIAL,
            rgb(0xbc, 0xe0, 0xe4),
            rgb(0x1c, 0x44, 0x52),
        ),
    );
    let mut marks = BezPath::new();
    for k in [0.0, 0.5, 1.0] {
        marks.move_to(toward(angle(k), 17.0));
        marks.line_to(toward(angle(k), 19.4));
    }
    c.stroke(&marks.into(), &Stroke::new(1.0), &solid(t.text_muted));
    c.stroke(
        &Line::new(center, toward(angle(n), DIAL - 1.6)).into(),
        &round_stroke(1.8),
        &solid(t.knob_pointer),
    );
    c.fill_with(Circle::new(center, 2.0), GLOW);
}

/// A window of thick glass in a steel frame.
fn porthole(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.6), 8.0),
        2.2,
        vgrad(r.y0, r.y1, rgb(0x9c, 0xc8, 0xd0), rgb(0x16, 0x38, 0x46)),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.6), 7.0),
        0.8,
        with_alpha(GLOW, 0.45),
    );
}
