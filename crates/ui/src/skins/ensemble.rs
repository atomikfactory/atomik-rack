//! The skins of the Ensemble: Hardware, Opal and Murmuration.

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
pub(crate) const TYPE: &str = "atomik.ensemble";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Opal => Some(opal()),
        SkinId::Murmuration => Some(murmuration()),
        _ => None,
    }
}

/// The point at `r` from `center` at the normalized knob position `n`.
fn on(center: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The value arc of a knob at `radius`.
fn value_arc(center: Point, radius: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    (b - a > 1e-3).then(|| {
        arc_path(
            center,
            radius,
            KNOB_START + a * KNOB_SWEEP,
            (b - a) * KNOB_SWEEP,
        )
    })
}

// Hardware: deep red walnut under lacquer, printed in gold.

/// The gold of the print.
const GOLD: Color = rgb(0xf0, 0xc8, 0x68);

fn hardware() -> Look {
    let top = rgb(0x50, 0x1a, 0x10);
    let mut t = skin_base(
        top,
        rgb(0x26, 0x0a, 0x06),
        rgb(0xfa, 0xe0, 0x9c),
        rgb(0xf0, 0xd0, 0x88),
        rgb(0x20, 0x08, 0x04),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xf8, 0xe0, 0x9c);
    t.screw_dark = rgb(0x84, 0x5c, 0x1c);
    t.lcd = rgb(0x16, 0x06, 0x02);
    t.button = rgb(0x24, 0x0a, 0x04);
    t.led_off = rgb(0x6c, 0x48, 0x20);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(brass_ear),
        surface: Surface::Custom(walnut_lacquer),
        lettering: Lettering::Custom {
            caption: GOLD,
            name: gilt_name,
            section: gilt_title,
        },
        knobs: Knobs::Custom(brass_knob),
        windows: Windows::Custom(gilt_frame),
        button: Some(gilt_key),
        lcd_text: rgb(0xff, 0xd8, 0x80),
        lcd_muted: rgb(0xc8, 0xa0, 0x60),
        button_text: rgb(0xfa, 0xe0, 0x9c),
        ..crate::skin::gear_style()
    };
    Look::new(t, GOLD, style)
}

/// The figure of the wood, a broad sheen, gold pinstripes and a printed gold fan at the end.
fn walnut_lacquer(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let mut dark = BezPath::new();
    let mut light = BezPath::new();
    let mut y = -4.0;
    let mut i = 0u32;
    while y < h + 6.0 {
        let path = if i % 3 == 2 { &mut light } else { &mut dark };
        let phase = f64::from(i * 53 % 17);
        path.move_to(pt(r.x0, y));
        let mut x = r.x0;
        while x < r.x1 {
            let bend = ((x * 0.011 + phase).sin()) * 5.0;
            path.quad_to(pt(x + 45.0, y + bend), pt(x + 90.0, y + bend * 0.3));
            x += 90.0;
        }
        y += 5.5;
        i += 1;
    }
    c.stroke(
        &dark.into(),
        &Stroke::new(1.8),
        &solid(with_alpha(Color::BLACK, 0.3)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(rgb(0xd0, 0x70, 0x40), 0.16)),
    );
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0 + 120.0, 0.0), pt(r.x0 + 420.0, 120.0)).with_stops([
                with_alpha(Color::WHITE, 0.0),
                with_alpha(Color::WHITE, 0.09),
                with_alpha(Color::WHITE, 0.0),
            ]),
        ),
    );
    let mut stripes = BezPath::new();
    for y in [2.6, 4.8, h - 5.0, h - 2.8] {
        stripes.move_to(pt(r.x0 + 4.0, y));
        stripes.line_to(pt(r.x1 - 4.0, y));
    }
    c.stroke(
        &stripes.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(GOLD, 0.75)),
    );
    // The fan: rays over two arcs, standing on the lower pinstripe.
    let folded = h < 60.0;
    let foot = pt(r.x1 - if folded { 40.0 } else { 30.0 }, h - 9.0);
    let reach = (h * 0.62).min(28.0);
    let mut fan = BezPath::new();
    for i in 0..=8u32 {
        let a = std::f64::consts::PI * (1.0 + f64::from(i) / 8.0);
        let d = Vec2::new(a.cos(), a.sin());
        fan.move_to(foot + d * 8.0);
        fan.line_to(foot + d * reach);
    }
    for rad in [8.0, reach + 2.0] {
        fan.extend(
            arc_path(foot, rad, std::f64::consts::PI, std::f64::consts::PI)
                .elements()
                .to_vec(),
        );
    }
    c.stroke(&fan.into(), &Stroke::new(1.2), &solid(GOLD));
}

/// A polished brass ear.
fn brass_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                rgb(0x6c, 0x4a, 0x14),
                rgb(0xf8, 0xdc, 0x8c),
                rgb(0xb0, 0x84, 0x30),
                rgb(0x5c, 0x3c, 0x10),
            ]),
        ),
    );
}

/// The name in gold leaf.
fn gilt_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.8, 1.2);
    under.color = rgb(0x14, 0x04, 0x02);
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A title over a gold rule that ends in a lozenge.
fn gilt_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(1.6),
    );
    let y = r.y0 + 10.0;
    c.stroke_with(Line::new(pt(r.x0, y), pt(r.x1 - 7.0, y)), 1.0, GOLD);
    let mut gem = BezPath::new();
    gem.move_to(pt(r.x1 - 8.0, y));
    gem.line_to(pt(r.x1 - 4.0, y - 3.0));
    gem.line_to(pt(r.x1, y));
    gem.line_to(pt(r.x1 - 4.0, y + 3.0));
    gem.close_path();
    c.fill_with(gem, GOLD);
}

/// A turned brass knob with a dark inlay.
fn brass_knob(c: &mut DisplayList, _: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(center, 17.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.8),
        &solid(with_alpha(GOLD, 0.55)),
    );
    if let Some(arc) = value_arc(center, 17.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.6), 13.6),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(
        Circle::new(center, 13.6),
        Brush::Gradient(
            Gradient::new_linear(
                pt(center.x - 9.0, center.y - 11.0),
                pt(center.x + 9.0, center.y + 11.0),
            )
            .with_stops([
                rgb(0xff, 0xec, 0xb0),
                rgb(0xc8, 0x98, 0x3c),
                rgb(0x6c, 0x48, 0x14),
            ]),
        ),
    );
    c.stroke_with(
        Circle::new(center, 10.8),
        0.8,
        with_alpha(rgb(0x4c, 0x30, 0x0c), 0.8),
    );
    c.fill_with(Circle::new(center, 6.4), rgb(0x2c, 0x0e, 0x06));
    c.stroke(
        &Line::new(on(center, 7.0, n), on(center, 12.8, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x20, 0x08, 0x02)),
    );
    c.fill_with(Circle::new(on(center, 3.6, n), 1.6), rgb(0xff, 0xec, 0xb0));
}

/// A window in a double gold line.
fn gilt_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(0.3), 2.0), 1.2, GOLD);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-2.0), 3.0),
        0.6,
        with_alpha(GOLD, 0.6),
    );
}

/// A dark key with a gold line round it.
fn gilt_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.5), 2.0),
        0.9,
        rgb(0x62, 0x3e, 0x14),
    );
}

// Opal: milk white with bands of changing colour.

/// The colours that play in the stone.
const FIRE: [Color; 5] = [
    rgb(0xff, 0x8c, 0xc0),
    rgb(0xff, 0xb4, 0x80),
    rgb(0x70, 0xe0, 0xb0),
    rgb(0x74, 0xbc, 0xff),
    rgb(0xb8, 0x90, 0xff),
];
/// Lettering on the stone.
const PLUM: Color = rgb(0x22, 0x14, 0x3c);

fn opal() -> Look {
    let top = rgb(0xf2, 0xf2, 0xf6);
    let mut t = skin_base(
        top,
        rgb(0xe0, 0xe2, 0xec),
        PLUM,
        rgb(0x30, 0x22, 0x4c),
        rgb(0xb8, 0xb8, 0xc8),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xff, 0xff, 0xff);
    t.screw_dark = rgb(0x8c, 0x88, 0xa8);
    t.knob_top = rgb(0xff, 0xff, 0xff);
    t.knob_bottom = rgb(0xc4, 0xc4, 0xd8);
    t.knob_pointer = PLUM;
    t.lcd = rgb(0xfc, 0xfa, 0xff);
    t.button = rgb(0xfa, 0xf8, 0xff);
    t.led_off = rgb(0xc0, 0xbc, 0xd4);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(nacre_ear),
        surface: Surface::Custom(opal_bands),
        lettering: Lettering::Custom {
            caption: rgb(0x44, 0x2c, 0x74),
            name: iridescent_name,
            section: iridescent_title,
        },
        knobs: Knobs::Custom(pearl_knob),
        windows: Windows::Custom(nacre_frame),
        button: Some(pearl_key),
        lcd_text: PLUM,
        lcd_muted: rgb(0x54, 0x48, 0x74),
        button_text: PLUM,
        ..crate::skin::gear_style()
    };
    style.display.series = [
        rgb(0x6c, 0x2c, 0x8c),
        rgb(0x0a, 0x5a, 0x7c),
        rgb(0x1c, 0x5c, 0x1c),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x0c, 0x3c),
        rgb(0x5c, 0x46, 0x00),
    ];
    Look::new(t, rgb(0x6c, 0x38, 0xa0), style)
}

/// Broad soft bands of colour flowing across the stone, with bright threads between them.
fn opal_bands(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let mut threads = BezPath::new();
    // Each band: where it starts along the foot and its width.
    for (i, (at, wide)) in [
        (-0.02, 70.0),
        (0.17, 44.0),
        (0.33, 84.0),
        (0.54, 38.0),
        (0.68, 66.0),
        (0.83, 46.0),
        (0.94, 60.0),
    ]
    .into_iter()
    .enumerate()
    {
        let x = r.x0 + r.width() * at;
        let lean = h * 1.3;
        let sway = if i % 2 == 0 { 34.0 } else { -22.0 };
        let mut band = BezPath::new();
        band.move_to(pt(x, h));
        band.curve_to(
            pt(x + lean * 0.3 + sway, h * 0.66),
            pt(x + lean * 0.6 - sway, h * 0.33),
            pt(x + lean, 0.0),
        );
        band.line_to(pt(x + lean + wide, 0.0));
        band.curve_to(
            pt(x + lean * 0.6 + wide * 0.6, h * 0.33),
            pt(x + lean * 0.3 + wide + sway * 1.6, h * 0.66),
            pt(x + wide * 0.8, h),
        );
        band.close_path();
        threads.move_to(pt(x + wide * 0.5, h));
        threads.curve_to(
            pt(x + lean * 0.3 + wide * 0.7 + sway, h * 0.66),
            pt(x + lean * 0.6 - sway * 0.4, h * 0.33),
            pt(x + lean + wide * 0.45, 0.0),
        );
        let color = FIRE[i % 5];
        let next = FIRE[(i + 2) % 5];
        c.fill_with(
            band,
            vgrad(0.0, h, with_alpha(color, 0.5), with_alpha(next, 0.24)),
        );
    }
    c.stroke(
        &threads.into(),
        &Stroke::new(2.0),
        &solid(with_alpha(Color::WHITE, 0.85)),
    );
    // Flecks of fire in the free end.
    let mut flecks: [BezPath; 3] = Default::default();
    let end = Rect::new(r.x1 - 58.0, 6.0, r.x1 - 4.0, h - 6.0);
    for (i, p) in crate::skin_paint::scatter(end, 30, 37)
        .into_iter()
        .enumerate()
    {
        let path = &mut flecks[i % 3];
        let s = 1.6 + f64::from(i as u32 % 4);
        path.move_to(p + Vec2::new(-s, 0.0));
        path.line_to(p + Vec2::new(-0.3 * s, -0.8 * s));
        path.line_to(p + Vec2::new(s, -0.2 * s));
        path.line_to(p + Vec2::new(0.2 * s, 0.9 * s));
        path.close_path();
    }
    for (path, color) in flecks.into_iter().zip([FIRE[0], FIRE[2], FIRE[3]]) {
        c.fill_with(path, color);
    }
}

/// The stops of mother of pearl down a height.
fn nacre(y0: f64, y1: f64) -> Brush {
    Brush::Gradient(
        Gradient::new_linear(pt(0.0, y0), pt(0.0, y1))
            .with_stops([FIRE[4], FIRE[3], FIRE[2], FIRE[1], FIRE[0]]),
    )
}

/// An ear of mother of pearl.
fn nacre_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, nacre(r.y0, r.y1));
    c.fill_with(
        Rect::new(r.x0 + 3.0, r.y0, r.x0 + 6.0, r.y1),
        with_alpha(Color::WHITE, 0.65),
    );
}

/// The name in plum with a pink and a blue play of light behind it.
fn iridescent_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    for (d, color) in [
        (Vec2::new(-0.8, -0.3), FIRE[3]),
        (Vec2::new(1.1, 0.9), FIRE[0]),
    ] {
        let mut under = run.clone();
        under.pos += d;
        under.color = color;
        c.text(&under);
    }
    let mut over = run;
    over.color = t.text;
    c.text(&over);
}

/// A title over an iridescent rule.
fn iridescent_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(1.4),
    );
    c.stroke_with(
        Line::new(pt(r.x0, r.y0 + 10.0), pt(r.x1, r.y0 + 10.0)),
        1.8,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                mix(FIRE[4], PLUM, 0.35),
                mix(FIRE[3], PLUM, 0.2),
                FIRE[2],
                FIRE[0],
            ]),
        ),
    );
}

/// A pearl with an iridescent collar, its value in violet.
fn pearl_knob(c: &mut DisplayList, t: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(center, 16.8, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.6),
        &solid(with_alpha(Color::WHITE, 0.95)),
    );
    if let Some(arc) = value_arc(center, 16.8, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.6), 13.0),
        with_alpha(PLUM, 0.28),
    );
    c.fill_with(
        Circle::new(center, 13.2),
        nacre(center.y - 13.0, center.y + 13.0),
    );
    c.fill_with(
        Circle::new(center, 10.8),
        vgrad(center.y - 10.8, center.y + 10.8, t.knob_top, t.knob_bottom),
    );
    c.fill_with(
        Circle::new(center + Vec2::new(-3.6, -4.4), 2.6),
        Color::WHITE,
    );
    c.stroke(
        &Line::new(on(center, 3.0, n), on(center, 9.8, n)).into(),
        &round_stroke(2.4),
        &solid(t.knob_pointer),
    );
}

/// A window set in mother of pearl.
fn nacre_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.2), 6.0),
        2.2,
        nacre(r.y0, r.y1),
    );
}

/// A white key with a soft shadow.
fn pearl_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.6), 6.0),
        with_alpha(PLUM, 0.28),
    );
    c.fill_with(RoundedRect::from_rect(r, 6.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 6.0), 0.8, with_alpha(PLUM, 0.45));
}

// Murmuration: a flock of starlings at dusk.

/// The last light over the trees.
const AFTERGLOW: Color = rgb(0xff, 0xb0, 0x70);
/// The birds.
const STARLING: Color = rgb(0x0c, 0x08, 0x18);

fn murmuration() -> Look {
    let top = rgb(0x1e, 0x26, 0x50);
    let mut t = skin_base(
        top,
        rgb(0x5c, 0x2c, 0x42),
        rgb(0xff, 0xf2, 0xe6),
        rgb(0xf2, 0xdc, 0xd4),
        rgb(0x16, 0x12, 0x28),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xf0, 0xc8, 0xb0);
    t.screw_dark = rgb(0x50, 0x34, 0x50);
    t.knob_top = rgb(0x3c, 0x34, 0x5c);
    t.knob_bottom = STARLING;
    t.lcd = rgb(0x14, 0x0e, 0x24);
    t.button = rgb(0x1c, 0x14, 0x30);
    t.led_off = rgb(0x68, 0x40, 0x48);
    t.name_size = 16.0;
    let style = PanelStyle {
        surface: Surface::Custom(starlings),
        knobs: Knobs::Custom(dusk_knob),
        windows: Windows::Custom(dusk_frame),
        button: Some(dusk_key),
        lcd_text: AFTERGLOW,
        lcd_muted: rgb(0xc8, 0x98, 0xa8),
        button_text: rgb(0xff, 0xf2, 0xe6),
        ..crate::skin::gear_style()
    };
    Look::new(t, AFTERGLOW, style)
}

/// One bird seen far off: two raised wings.
fn bird(path: &mut BezPath, at: Point, size: f64, tilt: f64) {
    let (s, c) = tilt.sin_cos();
    let turn = |x: f64, y: f64| at + Vec2::new(x * c - y * s, x * s + y * c) * size;
    path.move_to(turn(-1.0, -0.45));
    path.quad_to(turn(-0.45, -0.5), turn(0.0, 0.18));
    path.quad_to(turn(0.45, -0.5), turn(1.0, -0.45));
    path.quad_to(turn(0.4, -0.1), turn(0.0, 0.55));
    path.quad_to(turn(-0.4, -0.1), turn(-1.0, -0.45));
    path.close_path();
}

/// The glow of the sunset at the end of the panel, the flock turning over it, stragglers along
/// the top, and the black tops of the trees.
fn starlings(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let end = r.x1;
    // The glow, built of soft discs, lies to the right of the last knob.
    let sun = pt(end - 4.0, h * 0.78);
    c.push_clip(&Rect::new(end - 66.0, 0.0, end, h).into());
    for (radius, alpha) in [(64.0, 0.22), (48.0, 0.3), (33.0, 0.42), (19.0, 0.7)] {
        c.fill_with(Circle::new(sun, radius), with_alpha(AFTERGLOW, alpha));
    }
    c.pop_clip();
    // The flock: a ribbon of birds wheeling round on itself, loose at its ends.
    let mut flock = BezPath::new();
    let (cx, sx) = if folded {
        (end - 170.0, 4.6)
    } else {
        (end - 30.0, 1.0)
    };
    let count = 58u32;
    for (i, p) in crate::skin_paint::scatter(Rect::new(-1.0, -1.0, 1.0, 1.0), count, 47)
        .into_iter()
        .enumerate()
    {
        let u = (i as f64 + 0.5) / f64::from(count);
        let a = 2.5 + u * 5.2;
        let reach = 8.0 + 20.0 * u;
        let thick = 3.0 + 9.0 * (std::f64::consts::PI * u).sin();
        let x = cx + (a.cos() * reach + p.x * thick) * sx;
        let y = h * 0.44 + a.sin() * reach * (h / 110.0).min(0.9) + p.y * thick * 0.7;
        // Nearer birds are larger.
        let size = 1.4 + 2.2 * u * u + f64::from(i as u32 % 3) * 0.25;
        bird(
            &mut flock,
            pt(x.min(end - 3.0), y.clamp(3.0, h - 3.0)),
            size,
            (a + 1.6).sin() * 0.45,
        );
    }
    let flock: crate::canvas::Geom = flock.into();
    c.stroke(
        &flock,
        &Stroke::new(0.8),
        &solid(with_alpha(AFTERGLOW, 0.45)),
    );
    c.fill(&flock, &solid(STARLING));
    // Stragglers drifting off over the controls, high above the labels.
    let mut far = BezPath::new();
    for (i, p) in crate::skin_paint::scatter(
        Rect::new(
            r.x0 + 180.0,
            3.0,
            end - 70.0,
            if folded { h - 4.0 } else { 13.0 },
        ),
        16,
        53,
    )
    .into_iter()
    .enumerate()
    {
        if !folded || i % 2 == 0 {
            bird(&mut far, p, 1.8 + f64::from(i as u32 % 3) * 0.6, 0.2);
        }
    }
    c.fill_with(far, with_alpha(AFTERGLOW, 0.55));
    if folded {
        return;
    }
    // The wood under the flock.
    let mut wood = BezPath::new();
    wood.move_to(pt(end - 66.0, h));
    let mut x = end - 66.0;
    for (i, tall) in [4.0, 9.0, 7.0, 13.0, 8.0, 15.0, 11.0, 17.0]
        .into_iter()
        .enumerate()
    {
        let w = 8.25;
        wood.quad_to(pt(x + w * 0.3, h - tall * 0.4), pt(x + w * 0.5, h - tall));
        wood.quad_to(
            pt(x + w * 0.7, h - tall * 0.4),
            pt(x + w, h - 3.0 - f64::from(i as u32 % 2)),
        );
        x += w;
    }
    wood.line_to(pt(end, h));
    wood.close_path();
    c.fill_with(wood, STARLING);
}

/// A dark knob with a rim of the last light.
fn dusk_knob(c: &mut DisplayList, t: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(center, 16.0, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(1.0),
        &solid(with_alpha(t.text_muted, 0.4)),
    );
    if let Some(arc) = value_arc(center, 16.0, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(0.0, 2.4), 12.6),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        Circle::new(center, 12.6),
        vgrad(center.y - 12.6, center.y + 12.6, t.knob_top, t.knob_bottom),
    );
    c.stroke(
        &arc_path(center, 12.0, 0.1, 2.4).into(),
        &round_stroke(1.3),
        &solid(with_alpha(AFTERGLOW, 0.9)),
    );
    // The pointer is a bird flying at the value.
    c.stroke(
        &Line::new(center, on(center, 5.0, n)).into(),
        &round_stroke(1.4),
        &solid(with_alpha(Color::WHITE, 0.55)),
    );
    let mut wing = BezPath::new();
    let tilt = KNOB_START + n * KNOB_SWEEP + std::f64::consts::FRAC_PI_2;
    bird(&mut wing, on(center, 7.0, n), 5.4, tilt);
    c.fill_with(wing, Color::WHITE);
}

/// A window with a soft rim of dusk colours.
fn dusk_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.2), 8.0),
        1.3,
        vgrad(r.y0, r.y1, rgb(0x8c, 0x90, 0xd0), AFTERGLOW),
    );
}

/// A dusky key.
fn dusk_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 6.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r, 6.0),
        0.8,
        with_alpha(AFTERGLOW, 0.6),
    );
}
