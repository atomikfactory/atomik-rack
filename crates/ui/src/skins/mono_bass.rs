//! The skins of the Mono Bass: Hardware, Synthwave and Deep Sea.

use crate::canvas::{Canvas, CanvasExt, pt};
use crate::display_list::DisplayList;
use crate::paint::{solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Line, Point, Rect, Stroke, Vec2};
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

// PLACEHOLDER
fn deep_sea() -> Look {
    crate::skin::placeholder(
        rgb(0x0b, 0x3a, 0x5c),
        rgb(0x03, 0x0c, 0x16),
        rgb(0x6f, 0xe8, 0xd8),
    )
}
