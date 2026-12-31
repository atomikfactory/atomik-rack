//! The skins of the Tonal Balance: Hardware, Tree Rings and Spice Market.

use super::eq::{across, polygon, shadowed, title};
use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb, skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.tonal-balance";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::TreeRings => Some(tree_rings()),
        SkinId::SpiceMarket => Some(spice_market()),
        _ => None,
    }
}

// ---- Hardware: cream, a balance and its weights ----

const PRINT: Color = rgb(0x1e, 0x1a, 0x16);
const SIGNAL: Color = rgb(0xb0, 0x30, 0x14);

/// Ivory enamel, a black dial in the window, a balance down the column and its brass weights in a tray.
fn hardware() -> Look {
    let top = rgb(0xf8, 0xf4, 0xe4);
    let mut t = skin_base(
        top,
        rgb(0xe8, 0xe0, 0xc8),
        PRINT,
        rgb(0x36, 0x30, 0x28),
        rgb(0x2a, 0x2a, 0x2c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = PRINT.with_alpha(0.8);
    t.lcd = rgb(0x1a, 0x16, 0x12);
    t.button = PRINT;
    let mut style = PanelStyle {
        ears: Ears::Custom(anodised_ear),
        surface: Surface::Custom(weight_tray),
        picture: Some(balance),
        windows: Windows::Custom(meter_frame),
        button: Some(ivory_key),
        lcd_text: rgb(0xfa, 0xf2, 0xdc),
        lcd_muted: rgb(0xc4, 0xb4, 0x94),
        button_text: rgb(0xfa, 0xf4, 0xe4),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xff, 0x8c, 0x5c);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, SIGNAL, style)
}

/// A fitted tray of brass weights in the empty corner, from the largest to the smallest.
fn weight_tray(c: &mut DisplayList, _: &Theme, r: Rect) {
    // A folded strip has no room for it.
    if r.height() < 60.0 {
        return;
    }
    let tray = Rect::new(436.0, r.y1 - 62.0, 724.0, r.y1 - 6.0);
    c.fill_with(
        RoundedRect::from_rect(tray, 6.0),
        vgrad(
            tray.y0,
            tray.y1,
            rgb(0x9c, 0x60, 0x30),
            rgb(0x5c, 0x32, 0x16),
        ),
    );
    let lining = tray.inset(-5.0);
    c.fill_with(RoundedRect::from_rect(lining, 3.0), rgb(0x5c, 0x14, 0x14));
    let floor = lining.y1 - 4.0;
    let mut x = lining.x0 + 10.0;
    for (wide, tall) in [
        (46.0, 30.0),
        (40.0, 26.0),
        (34.0, 22.0),
        (28.0, 19.0),
        (23.0, 16.0),
        (18.0, 13.0),
        (14.0, 11.0),
    ] {
        let body = Rect::new(x, floor - tall, x + wide, floor);
        let brass = across(
            body.x0,
            body.x1,
            [
                rgb(0x8c, 0x60, 0x1c),
                rgb(0xfc, 0xe4, 0x9c),
                rgb(0x6c, 0x46, 0x10),
            ],
        );
        // The hollow it sits in.
        c.fill_with(
            RoundedRect::from_rect(body.inflate(3.0, 2.0), 3.0),
            with_alpha(Color::BLACK, 0.4),
        );
        c.fill_with(RoundedRect::from_rect(body, 2.0), brass.clone());
        let neck = wide * 0.14;
        let mid = body.center().x;
        c.fill_with(
            Rect::new(mid - neck, body.y0 - 4.0, mid + neck, body.y0),
            brass.clone(),
        );
        c.fill_with(
            Ellipse::new(pt(mid, body.y0 - 6.0), (wide * 0.24, 3.6), 0.0),
            brass,
        );
        c.stroke_with(
            Line::new(
                pt(body.x0 + 1.0, body.y1 - 4.0),
                pt(body.x1 - 1.0, body.y1 - 4.0),
            ),
            0.8,
            with_alpha(Color::BLACK, 0.45),
        );
        x += wide + 9.0;
    }
}

/// A pair of scales, level: a beam on its column with two pans.
fn balance(c: &mut DisplayList, _: &Theme, area: Rect) {
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let o = pt(area.center().x - 40.0 * k, area.y0);
    let p = |x: f64, y: f64| o + Vec2::new(x, y) * k;
    let brass = vgrad(
        p(0.0, 10.0).y,
        p(0.0, 72.0).y,
        rgb(0xd8, 0xac, 0x50),
        rgb(0x74, 0x50, 0x14),
    );
    let mut beam = BezPath::new();
    beam.move_to(p(11.0, 18.0));
    beam.quad_to(p(40.0, 9.0), p(69.0, 18.0));
    c.stroke(&beam.into(), &round_stroke(3.2 * k), &brass);
    c.fill_with(
        Rect::from_points(p(37.5, 14.0), p(42.5, 68.0)),
        brass.clone(),
    );
    c.fill_with(
        polygon(&[p(24.0, 75.0), p(30.0, 66.0), p(50.0, 66.0), p(56.0, 75.0)]),
        brass.clone(),
    );
    c.fill_with(Circle::new(p(40.0, 12.0), 4.6 * k), brass.clone());
    c.fill_with(Circle::new(p(40.0, 12.0), 1.6 * k), PRINT);
    for x in [13.0, 67.0] {
        let mut chains = BezPath::new();
        for dx in [-11.0, 11.0] {
            chains.move_to(p(x, 18.0));
            chains.line_to(p(x + dx, 46.0));
        }
        c.stroke(&chains.into(), &Stroke::new(0.8), &solid(PRINT));
        let mut pan = BezPath::new();
        pan.move_to(p(x - 12.0, 46.0));
        pan.line_to(p(x + 12.0, 46.0));
        pan.quad_to(p(x, 60.0), p(x - 12.0, 46.0));
        c.fill_with(pan.clone(), brass.clone());
        c.stroke_with(pan, 0.8, PRINT);
        c.fill_with(Circle::new(p(x, 18.0), 2.2 * k), PRINT);
    }
}

fn anodised_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let inner = if left { r.x1 } else { r.x0 };
    let way = if left { -1.0 } else { 1.0 };
    let mut marks = BezPath::new();
    let mut y = r.y0 + 6.0;
    let mut i = 0u32;
    while y < r.y1 - 4.0 {
        marks.move_to(pt(inner, y));
        marks.line_to(pt(
            inner + way * if i.is_multiple_of(5) { 6.0 } else { 3.0 },
            y,
        ));
        y += 6.0;
        i += 1;
    }
    c.stroke(
        &marks.into(),
        &Stroke::new(1.0),
        &solid(rgb(0xf4, 0xec, 0xd8)),
    );
}

/// The bezel of an old meter: a black frame with a red line inside it.
fn meter_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inflate(0.6, 0.6), 4.0), 1.8, PRINT);
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(2.4, 2.4), 6.0),
        0.8,
        with_alpha(SIGNAL, 0.7),
    );
}

fn ivory_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(1.4, 1.4), 4.0),
        0.8,
        rgb(0x8c, 0x80, 0x68),
    );
}

// ---- Tree Rings ----

const HEART: Color = rgb(0x9c, 0x54, 0x24);
const SAPWOOD: Color = rgb(0xe4, 0xb8, 0x7c);
const BARK: Color = rgb(0x28, 0x16, 0x0a);
const PALE: Color = rgb(0xff, 0xe4, 0xb8);

/// Cut timber: rings round the heart of the tree, bark at the ends.
fn tree_rings() -> Look {
    let top = rgb(0x70, 0x46, 0x26);
    let mut t = skin_base(
        top,
        rgb(0x46, 0x2a, 0x16),
        rgb(0xff, 0xf6, 0xe6),
        rgb(0xf6, 0xe0, 0xc4),
        BARK,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.warning = rgb(0xff, 0xdc, 0x8c);
    t.section_line = SAPWOOD.with_alpha(0.7);
    t.screw_light = rgb(0xd8, 0xc4, 0xa8);
    t.screw_dark = rgb(0x5c, 0x48, 0x30);
    t.lcd = rgb(0x1c, 0x0f, 0x07);
    t.button = rgb(0x32, 0x1c, 0x0c);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(bark_ear),
        surface: Surface::Custom(growth_rings),
        picture: Some(cut_log),
        lettering: Lettering::Custom {
            caption: PALE,
            name: burnt_name,
            section: twig_title,
        },
        windows: Windows::Custom(timber_frame),
        button: Some(peg_key),
        lcd_text: PALE,
        lcd_muted: rgb(0xcc, 0x9c, 0x68),
        button_text: rgb(0xfa, 0xe8, 0xc8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = PALE;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0xff, 0xcc, 0x7c), style)
}

/// An uneven ring about `at`.
fn ring(at: Point, radius: f64, seed: u64) -> BezPath {
    crate::skin_paint::contour(at, radius, 0.035, seed)
}

fn growth_rings(c: &mut DisplayList, _: &Theme, r: Rect) {
    // The heart is off the lower right of the panel.
    let heart = pt(660.0, r.y1 + 6.0);
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    let mut radius = 8.0;
    let mut i = 0u64;
    while radius < 300.0 {
        let wobbled = ring(heart, radius, 40);
        dark.extend(wobbled.elements().iter().copied());
        if i.is_multiple_of(3) {
            light.extend(ring(heart, radius + 3.0, 40).elements().iter().copied());
        }
        radius += 7.0 + (i * 5 % 9) as f64;
        i += 1;
    }
    c.fill_with(ring(heart, 34.0, 40), with_alpha(HEART, 0.8));
    c.stroke(
        &dark.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(BARK, 0.32)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(SAPWOOD, 0.14)),
    );
    // A drying check from the heart.
    c.fill_with(
        polygon(&[
            heart + Vec2::new(-4.0, -6.0),
            heart + Vec2::new(-92.0, -58.0),
            heart + Vec2::new(3.0, -9.0),
        ]),
        with_alpha(BARK, 0.6),
    );
}

/// The end of a log: bark, sapwood, rings to the heart.
fn cut_log(c: &mut DisplayList, _: &Theme, area: Rect) {
    let at = area.center();
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let radius = 37.0 * k;
    c.fill_with(ring(at, radius, 7), BARK);
    c.fill_with(ring(at, radius - 4.5 * k, 7), SAPWOOD);
    let heart = at + Vec2::new(-3.0, 2.0) * k;
    c.fill_with(ring(heart, 17.0 * k, 11), rgb(0xc4, 0x84, 0x48));
    let mut rings = BezPath::new();
    let mut r = 4.0;
    let mut i = 0u32;
    while r < 29.0 {
        let towards = heart.lerp(at, r / 30.0);
        rings.extend(
            ring(towards, r * k, 7 + u64::from(i))
                .elements()
                .iter()
                .copied(),
        );
        r += 2.6 + f64::from(i % 3);
        i += 1;
    }
    c.stroke(
        &rings.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(HEART, 0.85)),
    );
    c.fill_with(Circle::new(heart, 2.6 * k), HEART);
    let mut checks = BezPath::new();
    for (a, long) in [(-0.7, 30.0), (2.4, 18.0)] {
        let d = Vec2::new(f64::cos(a), f64::sin(a));
        checks.move_to(heart);
        checks.line_to(heart + d * long * k * 0.5 + Vec2::new(1.5, 0.5));
        checks.line_to(heart + d * long * k);
    }
    c.stroke(&checks.into(), &round_stroke(1.2), &solid(BARK));
}

fn bark_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let (mut ridges, mut lit) = (BezPath::new(), BezPath::new());
    for (i, x) in [2.5, 6.5, 10.0, 13.5].into_iter().enumerate() {
        let mut y = r.y0 + i as f64 * 9.0;
        while y < r.y1 {
            let lean = if i.is_multiple_of(2) { 2.0 } else { -2.0 };
            ridges.move_to(pt(r.x0 + x, y));
            ridges.quad_to(pt(r.x0 + x + lean, y + 12.0), pt(r.x0 + x, y + 24.0));
            lit.move_to(pt(r.x0 + x + 1.4, y + 2.0));
            lit.quad_to(
                pt(r.x0 + x + 1.4 + lean, y + 12.0),
                pt(r.x0 + x + 1.4, y + 22.0),
            );
            y += 31.0;
        }
    }
    c.stroke(
        &ridges.into(),
        &round_stroke(2.4),
        &solid(rgb(0x0c, 0x06, 0x02)),
    );
    c.stroke(
        &lit.into(),
        &round_stroke(0.8),
        &solid(with_alpha(SAPWOOD, 0.3)),
    );
}

fn burnt_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, BARK, Vec2::new(1.4, 1.5));
}

/// A title over a twig with a few buds.
fn twig_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.0;
    let mut twig = BezPath::new();
    twig.move_to(pt(s.rect.x0, y));
    twig.quad_to(pt(s.rect.center().x, y - 1.6), pt(s.rect.x1, y));
    let mut x = s.rect.x0 + 18.0;
    while x < s.rect.x1 - 4.0 {
        twig.move_to(pt(x, y - 0.6));
        twig.line_to(pt(x + 4.0, y + 2.4));
        x += 31.0;
    }
    c.stroke(&twig.into(), &round_stroke(1.1), &solid(SAPWOOD));
}

fn timber_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(0.6, 0.6), 4.0),
        2.0,
        vgrad(r.y0, r.y1, SAPWOOD, rgb(0x9c, 0x68, 0x34)),
    );
    c.stroke_with(RoundedRect::from_rect(r.inflate(2.2, 2.2), 6.0), 1.0, BARK);
}

fn peg_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 4.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 1.4, SAPWOOD);
}

// ---- Spice Market ----

const TURMERIC: Color = rgb(0xf4, 0xa8, 0x0c);
const PAPRIKA: Color = rgb(0xd0, 0x38, 0x14);
const CUMIN: Color = rgb(0x9c, 0x70, 0x30);
const HENNA: Color = rgb(0x6c, 0x84, 0x24);
const INDIGO: Color = rgb(0x30, 0x40, 0x9c);
const COTTON: Color = rgb(0xf8, 0xe8, 0xc8);

/// A stall's awning over heaps of ground colour.
fn spice_market() -> Look {
    let top = rgb(0x50, 0x14, 0x24);
    let mut t = skin_base(
        top,
        rgb(0x2c, 0x08, 0x14),
        rgb(0xff, 0xf4, 0xe0),
        rgb(0xf8, 0xda, 0xc0),
        rgb(0x1c, 0x04, 0x0c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = TURMERIC.with_alpha(0.75);
    t.screw_light = rgb(0xf8, 0xd4, 0x88);
    t.screw_dark = rgb(0x7c, 0x50, 0x18);
    t.lcd = rgb(0x0c, 0x10, 0x34);
    t.button = rgb(0x1c, 0x24, 0x64);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(awning_ear),
        surface: Surface::Custom(stall),
        picture: Some(sacks),
        lettering: Lettering::Custom {
            caption: TURMERIC,
            name: stall_name,
            section: bunting_title,
        },
        windows: Windows::Custom(tiled_window),
        button: Some(glazed_key),
        lcd_text: rgb(0xff, 0xd0, 0x58),
        lcd_muted: rgb(0x9c, 0xac, 0xf0),
        button_text: COTTON,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, TURMERIC, style)
}

/// A conical heap on its foot `at`, with the light on one side and grains at its foot.
fn heap(c: &mut DisplayList, at: Point, half: f64, tall: f64, ink: Color) {
    let p = |x: f64, y: f64| at + Vec2::new(x * half, -y * tall);
    let mut cone = BezPath::new();
    cone.move_to(p(-1.0, 0.0));
    cone.quad_to(p(-0.45, 0.35), p(-0.08, 0.95));
    cone.quad_to(p(0.0, 1.05), p(0.08, 0.95));
    cone.quad_to(p(0.45, 0.35), p(1.0, 0.0));
    cone.close_path();
    c.fill_with(
        cone,
        across(
            at.x - half,
            at.x + half,
            [
                ink,
                crate::theme::mix(ink, Color::WHITE, 0.25),
                crate::theme::mix(ink, Color::BLACK, 0.35),
            ],
        ),
    );
    let mut grains = BezPath::new();
    for i in 0..14u32 {
        let x = f64::from(i * 37 % 29) / 29.0 * 1.6 - 0.8;
        let y = f64::from(i * 17 % 23) / 23.0 * 0.6 * (1.0 - x.abs());
        grains.move_to(p(x, y + 0.04));
        grains.line_to(p(x, y + 0.041));
    }
    c.stroke(
        &grains.into(),
        &round_stroke(1.6),
        &solid(with_alpha(Color::BLACK, 0.3)),
    );
}

/// A wide clay bowl under a heap, its rim at `at`.
fn bowl(c: &mut DisplayList, at: Point, half: f64, deep: f64) {
    let mut p = BezPath::new();
    p.move_to(at - Vec2::new(half, 0.0));
    p.line_to(at + Vec2::new(half, 0.0));
    p.quad_to(
        at + Vec2::new(half * 0.7, deep * 1.6),
        at + Vec2::new(0.0, deep),
    );
    p.quad_to(
        at + Vec2::new(-half * 0.7, deep * 1.6),
        at - Vec2::new(half, 0.0),
    );
    c.fill_with(
        p,
        vgrad(
            at.y,
            at.y + deep,
            rgb(0xc8, 0x70, 0x40),
            rgb(0x6c, 0x2c, 0x14),
        ),
    );
    c.stroke_with(
        Line::new(at - Vec2::new(half, 0.0), at + Vec2::new(half, 0.0)),
        2.0,
        COTTON,
    );
}

fn stall(c: &mut DisplayList, _: &Theme, r: Rect) {
    // A folded strip has no room for it.
    if r.height() < 60.0 {
        return;
    }
    // Bowls of spice along the foot, in the empty corner.
    for (x, ink, tall) in [
        (444.0, HENNA, 30.0),
        (510.0, CUMIN, 40.0),
        (582.0, PAPRIKA, 52.0),
        (660.0, TURMERIC, 62.0),
        (724.0, INDIGO, 36.0),
    ] {
        let at = pt(x, r.y1 - 14.0);
        heap(c, at, 32.0, tall, ink);
        bowl(c, at, 34.0, 10.0);
    }
}

/// Three open sacks, one above another, heaped with colour.
fn sacks(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    for (fx, fy, half, ink) in [
        (0.5, 0.36, 0.28, PAPRIKA),
        (0.27, 0.86, 0.26, HENNA),
        (0.68, 0.82, 0.3, TURMERIC),
    ] {
        let rim = pt(area.x0 + w * fx, area.y0 + h * fy);
        let half = w * half;
        let mut sack = BezPath::new();
        sack.move_to(rim + Vec2::new(-half, 0.0));
        sack.line_to(rim + Vec2::new(half, 0.0));
        sack.quad_to(
            rim + Vec2::new(half * 1.2, h * 0.1),
            rim + Vec2::new(half * 0.8, h * 0.13),
        );
        sack.line_to(rim + Vec2::new(-half * 0.8, h * 0.13));
        sack.quad_to(
            rim + Vec2::new(-half * 1.2, h * 0.1),
            rim + Vec2::new(-half, 0.0),
        );
        c.fill_with(sack, rgb(0xb8, 0x94, 0x5c));
        heap(c, rim, half * 0.92, h * 0.3, ink);
        let roll = RoundedRect::new(
            rim.x - half - 2.0,
            rim.y - 2.5,
            rim.x + half + 2.0,
            rim.y + 3.0,
            2.7,
        );
        c.fill_with(roll, rgb(0xe0, 0xbc, 0x80));
    }
    // A scoop.
    let at = pt(area.x0 + w * 0.82, area.y0 + h * 0.18);
    c.stroke(
        &Line::new(at, at + Vec2::new(8.0, -10.0)).into(),
        &round_stroke(3.0),
        &solid(COTTON),
    );
    c.fill_with(
        Ellipse::new(at + Vec2::new(-3.0, 4.0), (8.0, 4.5), -0.8),
        rgb(0xc8, 0xa0, 0x60),
    );
}

/// The striped cloth of the awning.
fn awning_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut y = r.y0;
    let mut i = 0usize;
    while y < r.y1 {
        let ink = [PAPRIKA, COTTON, INDIGO, TURMERIC][i % 4];
        c.fill_with(Rect::new(r.x0, y, r.x1, (y + 11.0).min(r.y1)), ink);
        y += 19.0;
        i += 1;
    }
}

fn stall_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, PAPRIKA, Vec2::new(1.4, 1.5));
}

/// A title over a string of little flags.
fn bunting_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 9.0;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 0.8, COTTON);
    let mut flags = [BezPath::new(), BezPath::new(), BezPath::new()];
    let mut x = s.rect.x0 + 1.0;
    let mut i = 0usize;
    while x + 6.0 <= s.rect.x1 {
        let p = &mut flags[i % 3];
        p.move_to(pt(x, y));
        p.line_to(pt(x + 6.0, y));
        p.line_to(pt(x + 3.0, y + 3.6));
        p.close_path();
        x += 9.0;
        i += 1;
    }
    for (p, ink) in flags.into_iter().zip([TURMERIC, PAPRIKA, HENNA]) {
        c.fill_with(p, ink);
    }
}

/// A window set in small glazed tiles.
fn tiled_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    let out = r.inflate(1.2, 1.2);
    c.stroke_with(out, 2.4, INDIGO);
    let mut tiles = BezPath::new();
    let mut x = out.x0 + 3.0;
    while x < out.x1 - 6.0 {
        for y in [out.y0, out.y1] {
            tiles.move_to(pt(x, y));
            tiles.line_to(pt(x + 5.0, y));
        }
        x += 11.0;
    }
    c.stroke(&tiles.into(), &Stroke::new(1.6), &solid(COTTON));
    c.stroke_with(r, 1.0, TURMERIC);
}

fn glazed_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.2, TURMERIC);
}
