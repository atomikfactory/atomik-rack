//! The skins of the Duck: Hardware, Synthwave and Tide.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, gear_style, gear_tokens,
    light_tokens, rgb, skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.duck";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Tide => Some(tide()),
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

/// The title of a section at the place the shared lettering writes it.
fn title(c: &mut DisplayList, t: &Theme, s: &Section, ink: Color) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            t.section_size + 0.5,
            ink,
        )
        .weight(700)
        .spacing(0.8),
    );
}

// ---- Hardware ----

/// Silk-screen white.
const WHITE: Color = rgb(0xf0, 0xf5, 0xff);

/// A navy unit printed with white signal arrows: white-capped knobs, a signal flow chart.
fn hardware() -> Look {
    let top = rgb(0x12, 0x27, 0x5c);
    let mut t = skin_base(
        top,
        rgb(0x08, 0x14, 0x36),
        WHITE,
        rgb(0xd4, 0xe0, 0xfa),
        rgb(0x06, 0x0e, 0x28),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.section_line = WHITE.with_alpha(0.85);
    t.lcd = rgb(0x04, 0x0a, 0x1e);
    t.button = rgb(0x06, 0x10, 0x30);
    t.led_off = rgb(0x34, 0x48, 0x7c);
    t.on_accent = rgb(0x08, 0x14, 0x36);
    let mut style = PanelStyle {
        ears: Ears::Custom(arrow_ear),
        surface: Surface::Custom(flow_print),
        picture: Some(ducking_arrows),
        knobs: Knobs::Custom(white_cap),
        lettering: Lettering::Custom {
            caption: WHITE,
            name: plain_name,
            section: arrow_title,
        },
        button: Some(outlined_key),
        windows: Windows::Custom(silk_frame),
        lcd_text: rgb(0xe4, 0xee, 0xff),
        lcd_muted: rgb(0x8c, 0xac, 0xe8),
        button_text: WHITE,
        ..gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0xf4, 0xf8, 0xff), style)
}

fn plain_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title on a printed line that ends in an arrow head.
fn arrow_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, WHITE);
    let y = s.rect.y0 + 10.2;
    let x = s.rect.x1;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(x - 5.0, y)), 1.2, WHITE);
    let mut head = BezPath::new();
    head.move_to(pt(x, y));
    head.line_to(pt(x - 7.0, y - 3.4));
    head.line_to(pt(x - 7.0, y + 3.4));
    head.close_path();
    c.fill_with(head, WHITE);
}

/// A dark ear printed with chevrons pointing down.
fn arrow_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let cx = r.center().x;
    let mut marks = BezPath::new();
    let mut y = 56.0;
    while y < r.y1 - 20.0 {
        marks.move_to(pt(cx - 4.5, y));
        marks.line_to(pt(cx, y + 5.0));
        marks.line_to(pt(cx + 4.5, y));
        y += 8.0;
        if (y - 56.0) % 76.0 > 20.0 {
            y += 52.0;
        }
    }
    c.stroke(
        &marks.into(),
        &round_stroke(1.6),
        &solid(with_alpha(WHITE, 0.6)),
    );
}

/// The signal flow printed in the empty lower right: the signal goes through an amplifier that
/// the key turns down from below.
fn flow_print(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    if h < 200.0 {
        return;
    }
    let y = h - 45.0;
    let mut lines = BezPath::new();
    // The signal, in and out.
    lines.move_to(pt(300.0, y));
    lines.line_to(pt(470.0, y));
    lines.move_to(pt(526.0, y));
    lines.line_to(pt(712.0, y));
    // The key, coming up into the amplifier.
    lines.move_to(pt(372.0, h - 14.0));
    lines.line_to(pt(498.0, h - 14.0));
    lines.line_to(pt(498.0, y + 19.0));
    // The tap of the detector.
    lines.move_to(pt(372.0, h - 20.0));
    lines.line_to(pt(372.0, h - 8.0));
    c.stroke(
        &lines.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(WHITE, 0.75)),
    );
    let mut heads = BezPath::new();
    let mut head = |tip: Point, way: Vec2| {
        let side = Vec2::new(-way.y, way.x);
        heads.move_to(tip);
        heads.line_to(tip - way * 9.0 + side * 4.5);
        heads.line_to(tip - way * 9.0 - side * 4.5);
        heads.close_path();
    };
    head(pt(470.0, y), Vec2::new(1.0, 0.0));
    head(pt(724.0, y), Vec2::new(1.0, 0.0));
    head(pt(498.0, y + 15.0), Vec2::new(0.0, -1.0));
    c.fill_with(heads, with_alpha(WHITE, 0.85));
    let mut amp = BezPath::new();
    amp.move_to(pt(472.0, y - 22.0));
    amp.line_to(pt(526.0, y));
    amp.line_to(pt(472.0, y + 22.0));
    amp.close_path();
    c.stroke(&amp.into(), &Stroke::new(2.0), &solid(WHITE));
    c.stroke_with(Circle::new(pt(296.0, y), 4.0), 1.6, WHITE);
    c.stroke_with(Circle::new(pt(368.0, h - 14.0), 4.0), 1.6, WHITE);
}

/// Three signals under the name, pushed down where the key arrow falls on them.
fn ducking_arrows(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let (y0, h) = (area.y0, area.height());
    // The key: one broad arrow from above.
    let tip = y0 + h * 0.42;
    let mut arrow = BezPath::new();
    arrow.move_to(pt(cx - 9.0, y0));
    arrow.line_to(pt(cx + 9.0, y0));
    arrow.line_to(pt(cx + 9.0, tip - 18.0));
    arrow.line_to(pt(cx + 20.0, tip - 18.0));
    arrow.line_to(pt(cx, tip));
    arrow.line_to(pt(cx - 20.0, tip - 18.0));
    arrow.line_to(pt(cx - 9.0, tip - 18.0));
    arrow.close_path();
    c.fill_with(arrow, WHITE);
    for k in 0..4u32 {
        let y = tip + 8.0 + h * 0.13 * f64::from(k);
        let dip = 20.0 - 6.0 * f64::from(k);
        let mut line = BezPath::new();
        line.move_to(pt(area.x0, y));
        line.line_to(pt(cx - 28.0, y));
        line.curve_to(pt(cx - 14.0, y), pt(cx - 12.0, y + dip), pt(cx, y + dip));
        line.curve_to(pt(cx + 12.0, y + dip), pt(cx + 14.0, y), pt(cx + 28.0, y));
        line.line_to(pt(area.x1 - 7.0, y));
        c.stroke(
            &line.into(),
            &Stroke::new(1.8),
            &solid(with_alpha(WHITE, 0.85 - 0.14 * k as f32)),
        );
        let mut head = BezPath::new();
        head.move_to(pt(area.x1, y));
        head.line_to(pt(area.x1 - 8.0, y - 4.0));
        head.line_to(pt(area.x1 - 8.0, y + 4.0));
        head.close_path();
        c.fill_with(head, with_alpha(WHITE, 0.85 - 0.14 * k as f32));
    }
}

/// A navy skirt with a flat white cap.
fn white_cap(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=4u32 {
        let f = f64::from(i) / 4.0;
        ticks.move_to(on(at, 17.0, f));
        ticks.line_to(on(at, 19.8, f));
    }
    c.stroke(&ticks.into(), &Stroke::new(1.4), &solid(WHITE));
    if let Some(arc) = value_arc(at, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.8), 13.6),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(Circle::new(at, 13.6), rgb(0x03, 0x08, 0x1c));
    c.stroke_with(Circle::new(at, 13.6), 1.0, with_alpha(WHITE, 0.35));
    c.fill_with(
        Circle::new(at, 9.6),
        vgrad(
            at.y - 9.6,
            at.y + 9.6,
            rgb(0xff, 0xff, 0xff),
            rgb(0xb8, 0xc4, 0xe0),
        ),
    );
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 9.0, n)).into(),
        &round_stroke(2.6),
        &solid(rgb(0x0a, 0x16, 0x40)),
    );
}

fn outlined_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 1.2, WHITE);
}

fn silk_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.4, with_alpha(WHITE, 0.9));
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.6), 5.0),
        0.6,
        with_alpha(WHITE, 0.4),
    );
}

// ---- Synthwave ----

/// The pulse.
const MINT: Color = rgb(0x3c, 0xff, 0xc4);
/// Its afterglow.
const VIOLET: Color = rgb(0xb0, 0x62, 0xff);

/// A kick pulse going out in concentric rings, mint and violet on black violet.
fn synthwave() -> Look {
    let top = rgb(0x14, 0x08, 0x30);
    let mut t = skin_base(
        top,
        rgb(0x2a, 0x0c, 0x54),
        rgb(0xf4, 0xf0, 0xff),
        rgb(0xd8, 0xcc, 0xf8),
        rgb(0x0a, 0x04, 0x18),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.screw_light = rgb(0xb4, 0xf4, 0xe0);
    t.screw_dark = rgb(0x3c, 0x2c, 0x70);
    t.lcd = rgb(0x08, 0x02, 0x16);
    t.button = rgb(0x14, 0x08, 0x30);
    t.led_off = rgb(0x42, 0x24, 0x70);
    t.on_accent = rgb(0x08, 0x02, 0x16);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Neon(MINT),
        surface: Surface::Custom(wavefronts),
        picture: Some(pulse_rings),
        knobs: Knobs::Custom(ring_knob),
        lettering: Lettering::Neon {
            title: MINT,
            shadow: VIOLET,
        },
        button: Some(glow_key),
        windows: Windows::Custom(glow_window),
        lcd_text: MINT,
        lcd_muted: rgb(0xa4, 0x8c, 0xe8),
        button_text: rgb(0xec, 0xfb, 0xf6),
        ..gear_style()
    };
    style.display.series[0] = MINT;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, MINT, style)
}

/// Faint rings spreading over the whole body from the lower right corner.
fn wavefronts(c: &mut DisplayList, _: &Theme, r: Rect) {
    let from = pt(r.x1 - 40.0, r.y1);
    c.push_clip(&r.into());
    if r.height() > 200.0 {
        for (i, radius) in [26.0, 52.0, 82.0].into_iter().enumerate() {
            c.stroke(
                &arc_path(from, radius, std::f64::consts::PI, std::f64::consts::PI).into(),
                &Stroke::new(3.0 - 0.7 * i as f64),
                &solid(with_alpha(
                    if i == 1 { VIOLET } else { MINT },
                    0.7 - 0.16 * i as f32,
                )),
            );
        }
    }
    for i in 0..9u32 {
        let radius = 116.0 + 42.0 * f64::from(i);
        c.stroke(
            &arc_path(from, radius, std::f64::consts::PI, std::f64::consts::PI).into(),
            &Stroke::new(1.4),
            &solid(with_alpha(VIOLET, 0.16)),
        );
    }
    c.pop_clip();
}

/// The source of the pulse and its rings, under the name.
fn pulse_rings(c: &mut DisplayList, _: &Theme, area: Rect) {
    let mid = area.center();
    let reach = (area.height() / 2.0).min(area.width() * 0.9);
    for (i, f) in [0.2, 0.34, 0.49, 0.65, 0.82, 1.0].into_iter().enumerate() {
        let k = i as f32 / 5.0;
        let ink = mix(MINT, VIOLET, k);
        let ring = Circle::new(mid, reach * f);
        c.stroke_with(ring, 4.0 - 3.0 * f64::from(k) + 2.4, with_alpha(ink, 0.18));
        c.stroke_with(
            ring,
            3.4 - 2.6 * f64::from(k),
            with_alpha(ink, 1.0 - 0.45 * k),
        );
    }
    c.fill_with(Circle::new(mid, reach * 0.11), mix(MINT, Color::WHITE, 0.7));
    // The beat running through, flat then struck.
    let y = area.y1 - 14.0;
    let mut beat = BezPath::new();
    beat.move_to(pt(area.x0, y));
    for (x, dy) in [
        (24.0, 0.0),
        (29.0, -16.0),
        (35.0, 11.0),
        (40.0, -5.0),
        (46.0, 0.0),
    ] {
        beat.line_to(pt(area.x0 + x, y + dy));
    }
    beat.line_to(pt(area.x1, y));
    c.stroke(&beat.into(), &round_stroke(1.6), &solid(MINT));
}

/// A dark core inside a broken neon ring; a bead rides the value.
fn ring_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.0, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.0),
        &solid(with_alpha(VIOLET, 0.35)),
    );
    if let Some(arc) = value_arc(at, 16.0, n, bipolar) {
        let arc: crate::canvas::Geom = arc.into();
        c.stroke(&arc, &round_stroke(6.0), &solid(with_alpha(accent, 0.22)));
        c.stroke(&arc, &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at, 12.0),
        vgrad(at.y - 12.0, at.y + 12.0, rgb(0x3c, 0x20, 0x70), t.lcd),
    );
    c.stroke_with(Circle::new(at, 12.0), 1.4, VIOLET);
    c.stroke_with(Circle::new(at, 7.6), 0.8, with_alpha(VIOLET, 0.55));
    let bead = on(at, 8.6, n);
    c.stroke(
        &Line::new(on(at, 2.0, n), bead).into(),
        &round_stroke(1.6),
        &solid(with_alpha(MINT, 0.7)),
    );
    c.fill_with(Circle::new(bead, 3.2), Color::WHITE);
}

fn glow_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 6.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 6.0), 3.0, with_alpha(VIOLET, 0.3));
    c.stroke_with(RoundedRect::from_rect(r, 6.0), 1.0, VIOLET);
}

fn glow_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.0), 5.0),
        4.0,
        with_alpha(MINT, 0.14),
    );
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 1.1, MINT);
}

// ---- Tide ----

/// Deep water.
const SEA: Color = rgb(0x06, 0x34, 0x46);
/// The shallows.
const SHALLOW: Color = rgb(0x2c, 0x9c, 0x9c);
/// Foam.
const FOAM: Color = rgb(0xff, 0xfd, 0xf6);

/// Pale sand under lines of foam: the sea drawing back, pebble knobs, a wave on the foot.
fn tide() -> Look {
    let top = rgb(0xf0, 0xe2, 0xc2);
    let mut t = skin_base(
        top,
        rgb(0xda, 0xc4, 0x98),
        SEA,
        rgb(0x0c, 0x38, 0x48),
        rgb(0x9c, 0x84, 0x5c),
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = SHALLOW.with_alpha(0.9);
    t.screw_light = FOAM;
    t.screw_dark = rgb(0x8c, 0x74, 0x50);
    t.lcd = rgb(0x05, 0x2c, 0x3a);
    t.button = rgb(0x08, 0x3a, 0x4c);
    t.led_off = rgb(0x2c, 0x70, 0x7c);
    let mut style = PanelStyle {
        ears: Ears::Custom(driftwood_ear),
        surface: Surface::Custom(sand),
        picture: Some(shoreline),
        knobs: Knobs::Custom(pebble),
        lettering: Lettering::Custom {
            caption: SEA,
            name: foam_name,
            section: foam_title,
        },
        button: Some(sea_glass),
        windows: Windows::Custom(surf_window),
        lcd_text: rgb(0xae, 0xf4, 0xe6),
        lcd_muted: rgb(0x78, 0xc0, 0xc4),
        button_text: FOAM,
        ..gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x0c, 0x6c, 0x7c), style)
}

fn foam_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.9, 1.2);
    under.color = FOAM;
    c.text(&under);
    c.text(&run);
}

/// A scalloped line of foam from `x0` to `x1` at the height `y`.
fn scallops(x0: f64, x1: f64, y: f64, pitch: f64, depth: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(pt(x0, y));
    let mut x = x0;
    let mut i = 0u32;
    while x < x1 {
        let d = depth * if i.is_multiple_of(3) { 1.6 } else { 1.0 };
        let next = (x + pitch).min(x1);
        p.quad_to(pt((x + next) / 2.0, y + d), pt(next, y));
        x = next;
        i += 1;
    }
    p
}

/// A title over a ripple.
fn foam_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, SEA);
    let y = s.rect.y0 + 9.6;
    c.stroke(
        &scallops(s.rect.x0, s.rect.x1, y, 11.0, 4.0).into(),
        &round_stroke(1.4),
        &solid(rgb(0x14, 0x78, 0x84)),
    );
}

/// A bleached plank with its grain.
fn driftwood_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, rgb(0xac, 0x98, 0x76));
    let mut grain = BezPath::new();
    for (i, dx) in [3.0, 6.5, 10.0, 13.0].into_iter().enumerate() {
        let x = r.x0 + dx;
        let bend = if i.is_multiple_of(2) { 2.2 } else { -1.8 };
        grain.move_to(pt(x, r.y0));
        grain.curve_to(
            pt(x + bend, r.y0 + r.height() * 0.3),
            pt(x - bend, r.y0 + r.height() * 0.7),
            pt(x, r.y1),
        );
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(0.9),
        &solid(rgb(0x6c, 0x58, 0x3c)),
    );
}

/// Grains of sand, old foam lines, and a wave running up the empty foot from the right.
fn sand(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut grains = BezPath::new();
    for at in crate::skin_paint::scatter(r, (r.area() / 500.0) as u32, 41) {
        grains.move_to(at);
        grains.line_to(at + Vec2::new(0.4, 0.2));
    }
    c.stroke(
        &grains.into(),
        &round_stroke(1.1),
        &solid(with_alpha(rgb(0x8c, 0x6c, 0x3c), 0.4)),
    );
    let h = r.height();
    if h < 200.0 {
        return;
    }
    c.push_clip(&r.into());
    // Where earlier waves stopped.
    for (y, x) in [(h - 58.0, 236.0), (h - 50.0, 262.0)] {
        let mut old = BezPath::new();
        old.move_to(pt(x, h));
        old.curve_to(
            pt(x + 60.0, y - 10.0),
            pt(560.0, y + 16.0),
            pt(r.x1, y - 26.0),
        );
        c.stroke(
            &old.into(),
            &round_stroke(2.0),
            &solid(with_alpha(FOAM, 0.8)),
        );
    }
    let edge = |lift: f64| {
        let mut p = BezPath::new();
        p.move_to(pt(300.0 + lift, h + 4.0));
        p.curve_to(
            pt(350.0 + lift, h - 34.0 + lift),
            pt(450.0, h - 8.0 + lift * 0.5),
            pt(530.0, h - 34.0 + lift),
        );
        p.curve_to(
            pt(610.0, h - 60.0 + lift),
            pt(670.0, h - 30.0 + lift),
            pt(r.x1, h - 62.0 + lift),
        );
        p
    };
    let water = |lift: f64| {
        let mut p = edge(lift);
        p.line_to(pt(r.x1, h + 4.0));
        p.close_path();
        p
    };
    c.fill_with(water(0.0), with_alpha(SHALLOW, 0.55));
    c.fill_with(water(14.0), SHALLOW);
    c.fill_with(water(30.0), rgb(0x10, 0x60, 0x74));
    c.stroke(&edge(0.0).into(), &round_stroke(4.0), &solid(FOAM));
    c.stroke(
        &edge(14.0).into(),
        &round_stroke(1.4),
        &solid(with_alpha(FOAM, 0.75)),
    );
    let mut bubbles = BezPath::new();
    for at in crate::skin_paint::scatter(Rect::new(470.0, h - 40.0, r.x1, h - 22.0), 26, 5) {
        bubbles.extend(Circle::new(at, 1.3).path_elements(0.2));
    }
    c.fill_with(bubbles, with_alpha(FOAM, 0.85));
    c.pop_clip();
}

/// The shore from above: deep water, the foam drawing back and two shells left on the sand.
fn shoreline(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (x0, x1, y0, h) = (area.x0, area.x1, area.y0, area.height());
    let water = |y: f64| {
        let mut p = scallops(x0, x1, y, 20.0, 7.0);
        p.line_to(pt(x1, y0));
        p.line_to(pt(x0, y0));
        p.close_path();
        p
    };
    c.fill_with(water(y0 + h * 0.5), with_alpha(SHALLOW, 0.5));
    c.fill_with(water(y0 + h * 0.36), SHALLOW);
    let deep = rgb(0x10, 0x60, 0x74);
    let mut far = scallops(x0, x1, y0 + h * 0.2, 20.0, 7.0);
    far.line_to(pt(x1, y0 + h * 0.08));
    far.line_to(pt(x0, y0 + h * 0.08));
    far.close_path();
    c.fill_with(far, deep);
    // The open water fades into the sand above.
    c.fill_with(
        Rect::new(x0, y0, x1, y0 + h * 0.08),
        vgrad(y0, y0 + h * 0.08, with_alpha(deep, 0.0), deep),
    );
    for (at, wide) in [(0.2, 1.4), (0.36, 2.4), (0.5, 3.4)] {
        c.stroke(
            &scallops(x0, x1, y0 + h * at, 20.0, 7.0).into(),
            &round_stroke(wide),
            &solid(FOAM),
        );
    }
    // A scallop shell and a starfish.
    let hinge = pt(x0 + 24.0, y0 + h * 0.82);
    let mut shell = BezPath::new();
    shell.move_to(hinge);
    shell.line_to(hinge + Vec2::new(-13.0, -11.0));
    shell.curve_to(
        hinge + Vec2::new(-9.0, -22.0),
        hinge + Vec2::new(9.0, -22.0),
        hinge + Vec2::new(13.0, -11.0),
    );
    shell.close_path();
    c.fill_with(shell, rgb(0xfc, 0xf0, 0xe4));
    let mut ribs = BezPath::new();
    for dx in [-8.0, -3.0, 3.0, 8.0] {
        ribs.move_to(hinge);
        ribs.line_to(hinge + Vec2::new(dx, -16.0));
    }
    c.stroke(
        &ribs.into(),
        &Stroke::new(0.9),
        &solid(rgb(0xb0, 0x78, 0x54)),
    );
    let star = pt(x0 + 58.0, y0 + h * 0.68);
    let mut arms = BezPath::new();
    for i in 0..10u32 {
        let a = f64::from(i) * std::f64::consts::PI / 5.0 - 1.2;
        let reach = if i.is_multiple_of(2) { 13.0 } else { 4.6 };
        let p = star + Vec2::new(a.cos(), a.sin()) * reach;
        if i == 0 {
            arms.move_to(p);
        } else {
            arms.line_to(p);
        }
    }
    arms.close_path();
    c.fill_with(arms, rgb(0xd8, 0x6c, 0x3c));
    c.fill_with(Circle::new(star, 2.0), rgb(0xfc, 0xd4, 0xac));
}

/// A smooth wet pebble with a white vein for the pointer.
fn pebble(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.0),
        &solid(with_alpha(SEA, 0.2)),
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        vello::kurbo::Ellipse::new(at + Vec2::new(1.6, 3.4), (14.0, 12.6), 0.0),
        with_alpha(rgb(0x4c, 0x34, 0x14), 0.4),
    );
    c.fill_with(
        vello::kurbo::Ellipse::new(at, (13.8, 12.8), -0.35),
        vgrad(
            at.y - 13.0,
            at.y + 13.0,
            rgb(0x7c, 0x9c, 0xa4),
            rgb(0x14, 0x30, 0x3c),
        ),
    );
    c.stroke(
        &arc_path(at, 9.6, 1.1 * std::f64::consts::PI, 1.1).into(),
        &round_stroke(2.0),
        &solid(with_alpha(Color::WHITE, 0.4)),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 10.6, n)).into(),
        &round_stroke(2.6),
        &solid(FOAM),
    );
}

fn sea_glass(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = (r.height() * 0.5).min(9.0);
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.6, 1.8), round),
        with_alpha(rgb(0x4c, 0x34, 0x14), 0.35),
    );
    c.fill_with(RoundedRect::from_rect(r, round), t.button);
    c.stroke_with(RoundedRect::from_rect(r, round), 1.0, rgb(0x6c, 0xc4, 0xbc));
}

fn surf_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    // A broad line of foam round the curve, a thin one round the small windows.
    let foam = if r.height() > 40.0 { 2.4 } else { 0.8 };
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.2 + foam / 2.0), 6.0),
        foam,
        FOAM,
    );
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 0.9, SHALLOW);
}
