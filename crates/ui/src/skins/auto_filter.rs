//! The skins of the Auto-Filter: Hardware, Synthwave and Rainforest.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, rgb, skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.auto-filter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Rainforest => Some(rainforest()),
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

// Hardware: moss-green pressed steel with cream bakelite.

/// The cream of the printing and of the knobs.
const CREAM: Color = rgb(0xf2, 0xe8, 0xc8);
/// The darkest moss: slots and lettering on cream.
const MOSS_INK: Color = rgb(0x16, 0x1d, 0x0c);

/// Moss-green steel with cream knobs.
fn hardware() -> Look {
    let top = rgb(0x4a, 0x58, 0x30);
    let mut t = skin_base(
        top,
        rgb(0x36, 0x42, 0x22),
        rgb(0xfa, 0xf4, 0xde),
        rgb(0xee, 0xe6, 0xc6),
        rgb(0x2a, 0x33, 0x1a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    // A paler amber: the body is a mid tone.
    t.warning = rgb(0xff, 0xee, 0xb4);
    t.screw_light = CREAM;
    t.screw_dark = rgb(0x6c, 0x66, 0x4a);
    t.lcd = rgb(0x12, 0x17, 0x0a);
    t.button = rgb(0x1c, 0x24, 0x10);
    t.led_off = rgb(0x6c, 0x58, 0x2c);
    t.on_accent = MOSS_INK;
    let style = PanelStyle {
        surface: Surface::Custom(pressed_steel),
        lettering: Lettering::Custom {
            caption: rgb(0xee, 0xe6, 0xc6),
            name: stamped_name,
            section: cream_tag,
        },
        knobs: Knobs::Custom(bakelite_knob),
        windows: Windows::Custom(cream_bezel),
        button: Some(cream_edged),
        lcd_text: rgb(0xff, 0xd9, 0x84),
        lcd_muted: rgb(0xc8, 0xc0, 0x90),
        button_text: CREAM,
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0xff, 0xc4, 0x5c), style)
}

/// A paint speckle, and on the free right end a pressed field with the three printed filter
/// shapes over a row of louvre slots.
fn pressed_steel(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut speck = BezPath::new();
    for at in crate::skin_paint::scatter(r, (r.area() / 190.0) as u32, 41) {
        speck.move_to(at);
        speck.line_to(at + Vec2::new(0.8, 0.0));
    }
    c.stroke(
        &speck.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::BLACK, 0.2)),
    );
    if r.height() < 60.0 {
        // Folded: a row of the louvre slots.
        let mut slots = BezPath::new();
        let mut x = r.x1 - 232.0;
        while x < r.x1 - 20.0 {
            let slot = Rect::new(x, 8.0, x + 9.0, r.height() - 8.0);
            slots.extend(RoundedRect::from_rect(slot, 4.5).path_elements(0.1));
            x += 21.0;
        }
        c.fill_with(slots.clone(), MOSS_INK);
        c.stroke(
            &slots.into(),
            &Stroke::new(0.9),
            &solid(with_alpha(CREAM, 0.4)),
        );
        return;
    }
    let field = Rect::new(r.x1 - 232.0, 14.0, r.x1 - 10.0, r.y1 - 12.0);
    let shape = RoundedRect::from_rect(field, 10.0);
    c.fill_with(shape, with_alpha(Color::BLACK, 0.12));
    c.stroke_with(shape, 1.4, with_alpha(Color::BLACK, 0.55));
    c.stroke_with(
        RoundedRect::from_rect(field.inset(-1.6), 11.5),
        1.0,
        with_alpha(Color::WHITE, 0.22),
    );
    // The three responses, printed: low pass, band pass, high pass.
    let mut curves = BezPath::new();
    let y = field.y0 + 16.0;
    let x = field.x0 + 20.0;
    curves.move_to(pt(x, y + 6.0));
    curves.line_to(pt(x + 24.0, y + 6.0));
    curves.curve_to(
        pt(x + 36.0, y - 8.0),
        pt(x + 36.0, y + 8.0),
        pt(x + 48.0, y + 20.0),
    );
    let x = x + 68.0;
    curves.move_to(pt(x, y + 20.0));
    curves.curve_to(
        pt(x + 20.0, y + 18.0),
        pt(x + 18.0, y - 2.0),
        pt(x + 24.0, y - 2.0),
    );
    curves.curve_to(
        pt(x + 30.0, y - 2.0),
        pt(x + 28.0, y + 18.0),
        pt(x + 48.0, y + 20.0),
    );
    let x = x + 68.0;
    curves.move_to(pt(x, y + 20.0));
    curves.curve_to(
        pt(x + 12.0, y + 8.0),
        pt(x + 12.0, y - 8.0),
        pt(x + 24.0, y + 6.0),
    );
    curves.line_to(pt(x + 48.0, y + 6.0));
    c.stroke(
        &curves.into(),
        &round_stroke(2.2),
        &solid(with_alpha(CREAM, 0.85)),
    );
    c.stroke_with(
        Line::new(pt(field.x0 + 14.0, y + 30.0), pt(field.x1 - 14.0, y + 30.0)),
        0.9,
        with_alpha(CREAM, 0.5),
    );
    let (mut slots, mut lips) = (BezPath::new(), BezPath::new());
    let mut x = field.x0 + 22.0;
    while x < field.x1 - 26.0 {
        let slot = Rect::new(x, y + 44.0, x + 9.0, field.y1 - 14.0);
        slots.extend(RoundedRect::from_rect(slot, 4.5).path_elements(0.1));
        lips.move_to(pt(slot.x1 + 1.0, slot.y0 + 5.0));
        lips.line_to(pt(slot.x1 + 1.0, slot.y1 - 5.0));
        x += 21.0;
    }
    c.fill_with(slots, MOSS_INK);
    c.stroke(
        &lips.into(),
        &round_stroke(1.4),
        &solid(with_alpha(CREAM, 0.45)),
    );
}

/// The device's name stamped into the steel.
fn stamped_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.0, 1.4);
    under.color = MOSS_INK;
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A section title on a small cream plate, with a cream rule.
fn cream_tag(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = s.rect;
    let w = (s.label.chars().count() as f64 * 7.4 + 12.0).min(r.width());
    c.fill_with(
        RoundedRect::new(r.x0 - 2.0, r.y0 - 1.0, r.x0 + w, r.y0 + 10.0, 2.5),
        CREAM,
    );
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            MOSS_INK,
        )
        .weight(700)
        .spacing(0.8)
        .fit(w - 4.0),
    );
    c.stroke_with(
        Line::new(pt(r.x0, r.y0 + 10.0), pt(r.x1, r.y0 + 10.0)),
        1.0,
        with_alpha(CREAM, 0.7),
    );
}

/// A scalloped cream bakelite knob with a dark pointer, inside an amber value arc.
fn bakelite_knob(
    c: &mut DisplayList,
    _: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut dots = BezPath::new();
    for i in 0..=8u32 {
        let p = on(center, 18.4, f64::from(i) / 8.0);
        dots.move_to(p);
        dots.line_to(p + Vec2::new(0.2, 0.0));
    }
    c.stroke(
        &dots.into(),
        &round_stroke(1.8),
        &solid(with_alpha(CREAM, 0.75)),
    );
    if let Some(arc) = value_arc(center, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.6), 13.4),
        with_alpha(Color::BLACK, 0.4),
    );
    // Eight soft lobes for the fingers, turning with the value.
    let turn = KNOB_START + n * KNOB_SWEEP;
    let mut grip = BezPath::new();
    for i in 0..=48u32 {
        let a = turn + std::f64::consts::TAU * f64::from(i) / 48.0;
        let k = 12.6 + 0.9 * (8.0 * (a - turn)).cos();
        let p = center + Vec2::new(a.cos(), a.sin()) * k;
        if i == 0 {
            grip.move_to(p);
        } else {
            grip.line_to(p);
        }
    }
    grip.close_path();
    c.fill_with(
        grip,
        vgrad(
            center.y - 13.0,
            center.y + 13.0,
            rgb(0xfb, 0xf4, 0xdc),
            rgb(0xbc, 0xad, 0x82),
        ),
    );
    c.stroke_with(Circle::new(center, 8.6), 1.0, with_alpha(MOSS_INK, 0.35));
    c.stroke(
        &Line::new(on(center, 2.5, n), on(center, 11.8, n)).into(),
        &round_stroke(2.4),
        &solid(MOSS_INK),
    );
}

/// A thick cream bezel around a window.
fn cream_bezel(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.2), 4.0),
        2.2,
        vgrad(r.y0, r.y1, rgb(0xfb, 0xf4, 0xdc), rgb(0xa8, 0x9a, 0x70)),
    );
}

/// A dark push button with a cream rim.
fn cream_edged(c: &mut DisplayList, t: &Theme, r: Rect) {
    let shape = RoundedRect::from_rect(r, 3.0);
    c.fill_with(shape, t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.5), 3.0),
        1.0,
        with_alpha(CREAM, 0.8),
    );
}

// Synthwave: a filter's curve drawn in neon over a road at night.

/// The neon of the curve.
const AMBER: Color = rgb(0xff, 0xae, 0x3a);
/// The neon of the night around it.
const MAGENTA: Color = rgb(0xf0, 0x3c, 0xc0);

fn synthwave() -> Look {
    let top = rgb(0x07, 0x0c, 0x26);
    let mut t = skin_base(
        top,
        rgb(0x2c, 0x0c, 0x3e),
        rgb(0xfa, 0xf2, 0xff),
        rgb(0xdc, 0xd0, 0xf4),
        rgb(0x0a, 0x08, 0x1a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xc0, 0xb8, 0xdc);
    t.screw_dark = rgb(0x46, 0x3c, 0x68);
    t.knob_top = rgb(0x26, 0x2a, 0x58);
    t.knob_bottom = rgb(0x0a, 0x0a, 0x20);
    t.led_off = rgb(0x50, 0x30, 0x2c);
    t.lcd = rgb(0x06, 0x04, 0x12);
    t.button = rgb(0x14, 0x0c, 0x2c);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Neon(AMBER),
        surface: Surface::Custom(neon_road),
        lettering: Lettering::Neon {
            title: AMBER,
            shadow: MAGENTA,
        },
        knobs: Knobs::Rimmed,
        windows: Windows::Outline(MAGENTA),
        lcd_text: AMBER,
        lcd_muted: rgb(0xc8, 0x8c, 0xd8),
        button_text: rgb(0xfa, 0xf2, 0xff),
        ..crate::skin::gear_style()
    };
    Look::new(t, AMBER, style)
}

/// A road running to the horizon under a low-pass curve with its resonant peak.
fn neon_road(c: &mut DisplayList, _: &Theme, r: Rect) {
    let folded = r.height() < 60.0;
    let x0 = if folded { r.x1 - 420.0 } else { r.x1 - 244.0 };
    let w = r.x1 - x0;
    let h = r.height();
    let horizon = h * 0.62;
    let vanish = pt(x0 + w * 0.52, horizon);
    let mut stars = BezPath::new();
    for at in crate::skin_paint::scatter(Rect::new(x0, 4.0, r.x1, horizon), 26, 5) {
        stars.move_to(at);
        stars.line_to(at + Vec2::new(0.2, 0.0));
    }
    c.stroke(
        &stars.into(),
        &round_stroke(1.3),
        &solid(with_alpha(Color::WHITE, 0.55)),
    );
    // The horizon, dying away towards the controls.
    for (width, alpha) in [(5.0, 0.18), (1.1, 0.9)] {
        c.stroke_with(
            Line::new(pt(x0, horizon), pt(r.x1, horizon)),
            width,
            vello::peniko::Brush::Gradient(
                vello::peniko::Gradient::new_linear(pt(x0, 0.0), pt(x0 + 90.0, 0.0))
                    .with_stops([with_alpha(MAGENTA, 0.0), with_alpha(MAGENTA, alpha)]),
            ),
        );
    }
    // The plain on both sides: lines across, further apart as they come nearer, and lines
    // running off to the vanishing point.
    let mut plain = BezPath::new();
    let mut step = 4.0;
    let mut y = horizon + step;
    while y < h {
        plain.move_to(pt(x0 + 8.0, y));
        plain.line_to(pt(r.x1, y));
        step *= 1.45;
        y += step;
    }
    for dx in [-1.35, -0.85, 0.85, 1.35] {
        plain.move_to(vanish + Vec2::new(dx * 14.0, 0.0));
        plain.line_to(pt((vanish.x + dx * w * 0.62).clamp(x0, r.x1), h));
    }
    c.stroke(
        &plain.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(rgb(0x8c, 0x5c, 0xf0), 0.55)),
    );
    let mut asphalt = BezPath::new();
    asphalt.move_to(vanish - Vec2::new(3.0, 0.0));
    asphalt.line_to(vanish + Vec2::new(3.0, 0.0));
    asphalt.line_to(pt(vanish.x + w * 0.46, h));
    asphalt.line_to(pt(vanish.x - w * 0.46, h));
    asphalt.close_path();
    c.fill_with(
        asphalt.clone(),
        vgrad(horizon, h, rgb(0x14, 0x0c, 0x30), rgb(0x05, 0x04, 0x10)),
    );
    let mut edges = BezPath::new();
    for side in [-1.0, 1.0] {
        edges.move_to(vanish + Vec2::new(side * 3.0, 0.0));
        edges.line_to(pt(vanish.x + side * w * 0.46, h));
    }
    let edges: crate::canvas::Geom = edges.into();
    c.stroke(&edges, &Stroke::new(4.5), &solid(with_alpha(MAGENTA, 0.25)));
    c.stroke(&edges, &Stroke::new(1.3), &solid(MAGENTA));
    // The dashes of the middle line, longer as they come nearer.
    let mut dashes = BezPath::new();
    let depth = h - horizon;
    for (a, b) in [(0.08, 0.14), (0.24, 0.36), (0.52, 0.72), (0.86, 1.0)] {
        let (ya, yb) = (horizon + depth * a, horizon + depth * b);
        let (wa, wb) = (0.4 + 3.0 * a, 0.4 + 3.0 * b);
        dashes.move_to(pt(vanish.x - wa, ya));
        dashes.line_to(pt(vanish.x + wa, ya));
        dashes.line_to(pt(vanish.x + wb, yb));
        dashes.line_to(pt(vanish.x - wb, yb));
        dashes.close_path();
    }
    c.fill_with(dashes, rgb(0xff, 0xe0, 0xa0));
    // The response of the filter: flat, a resonant peak, then down to the horizon.
    let at = |fx: f64, fy: f64| pt(x0 + w * fx, h * fy);
    let mut curve = BezPath::new();
    curve.move_to(at(0.02, 0.40));
    curve.curve_to(at(0.30, 0.40), at(0.46, 0.42), at(0.57, 0.30));
    curve.curve_to(at(0.65, 0.20), at(0.66, 0.08), at(0.71, 0.08));
    curve.curve_to(at(0.77, 0.08), at(0.77, 0.34), at(0.82, 0.45));
    curve.curve_to(at(0.87, 0.55), at(0.92, 0.59), at(0.98, 0.61));
    let curve: crate::canvas::Geom = curve.into();
    c.stroke(&curve, &round_stroke(10.0), &solid(with_alpha(AMBER, 0.13)));
    c.stroke(&curve, &round_stroke(5.0), &solid(with_alpha(AMBER, 0.3)));
    c.stroke(
        &curve,
        &round_stroke(2.2),
        &solid(mix(AMBER, Color::WHITE, 0.3)),
    );
}

// Rainforest: wet leaves over one another, deep greens, an orchid.

/// The orchid.
const ORCHID: Color = rgb(0xf0, 0x7a, 0xd8);
/// The light on wet leaves.
const DEW: Color = rgb(0xd8, 0xff, 0xe4);

fn rainforest() -> Look {
    let top = rgb(0x0e, 0x36, 0x22);
    let mut t = skin_base(
        top,
        rgb(0x04, 0x17, 0x0f),
        rgb(0xf0, 0xfc, 0xe8),
        rgb(0xd0, 0xee, 0xc6),
        rgb(0x07, 0x1c, 0x10),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xb0, 0xd0, 0xa0);
    t.screw_dark = rgb(0x2c, 0x4c, 0x30);
    t.knob_top = rgb(0x1e, 0x5c, 0x36);
    t.knob_bottom = rgb(0x02, 0x14, 0x0a);
    t.led_off = rgb(0x4c, 0x28, 0x46);
    t.lcd = rgb(0x02, 0x12, 0x0a);
    t.button = rgb(0x08, 0x26, 0x16);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(liana),
        surface: Surface::Custom(wet_leaves),
        lettering: Lettering::Custom {
            caption: rgb(0xd0, 0xee, 0xc6),
            name: leaf_name,
            section: vine_title,
        },
        knobs: Knobs::Custom(dew_knob),
        windows: Windows::Custom(leaf_window),
        lcd_text: rgb(0xf8, 0xa8, 0xe6),
        lcd_muted: rgb(0x8c, 0xcc, 0x94),
        button_text: rgb(0xf0, 0xfc, 0xe8),
        ..crate::skin::gear_style()
    };
    Look::new(t, ORCHID, style)
}

/// One leaf from its stalk to its tip: blade, midrib and side veins.
fn leaf(c: &mut DisplayList, base: Point, tip: Point, fat: f64, shade: Color) {
    let along = tip - base;
    let side = Vec2::new(-along.y, along.x) * fat;
    let mut blade = BezPath::new();
    blade.move_to(base);
    blade.curve_to(
        base + along * 0.15 + side,
        base + along * 0.65 + side * 0.9,
        tip,
    );
    blade.curve_to(
        base + along * 0.65 - side * 0.9,
        base + along * 0.15 - side,
        base,
    );
    blade.close_path();
    c.fill_with(blade.clone(), shade);
    c.stroke_with(blade, 0.8, with_alpha(DEW, 0.35));
    let mut veins = BezPath::new();
    veins.move_to(base);
    veins.line_to(base + along * 0.92);
    for k in [0.18, 0.36, 0.54, 0.7] {
        for s in [-1.0, 1.0] {
            veins.move_to(base + along * k);
            veins.line_to(base + along * (k + 0.17) + side * s * 0.52);
        }
    }
    c.stroke(
        &veins.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(DEW, 0.24)),
    );
}

/// Leaves over the free right end, one in the name column, drops of rain and an orchid.
fn wet_leaves(c: &mut DisplayList, _: &Theme, r: Rect) {
    let folded = r.height() < 60.0;
    let h = r.height();
    let x = r.x1;
    let deep = rgb(0x0c, 0x44, 0x24);
    let mid = rgb(0x17, 0x62, 0x30);
    let lit = rgb(0x2c, 0x80, 0x38);
    if folded {
        leaf(c, pt(x, h), pt(x - 190.0, 4.0), 0.16, deep);
        leaf(c, pt(x - 40.0, -10.0), pt(x - 280.0, h - 8.0), 0.11, mid);
        leaf(c, pt(x, -6.0), pt(x - 110.0, h), 0.24, lit);
        return;
    }
    // A leaf behind the name column.
    leaf(
        c,
        pt(r.x0 - 8.0, 46.0),
        pt(r.x0 + 82.0, 100.0),
        0.30,
        with_alpha(mid, 0.55),
    );
    leaf(c, pt(x - 40.0, h + 14.0), pt(x - 236.0, 46.0), 0.22, deep);
    leaf(c, pt(x - 10.0, -20.0), pt(x - 222.0, 34.0), 0.24, deep);
    leaf(c, pt(x + 4.0, h - 20.0), pt(x - 200.0, h - 6.0), 0.20, mid);
    leaf(c, pt(x + 10.0, -8.0), pt(x - 120.0, 100.0), 0.30, mid);
    leaf(c, pt(x + 14.0, h + 6.0), pt(x - 70.0, 22.0), 0.28, lit);
    // The orchid: two sepals, three petals and a lip.
    let o = pt(x - 148.0, h * 0.52);
    for (a, len, fat, shade) in [
        (-90.0_f64, 30.0, 0.34, rgb(0xb8, 0x44, 0xa8)),
        (35.0, 29.0, 0.32, rgb(0xb8, 0x44, 0xa8)),
        (145.0, 29.0, 0.32, rgb(0xb8, 0x44, 0xa8)),
        (-168.0, 32.0, 0.50, ORCHID),
        (-12.0, 32.0, 0.50, ORCHID),
    ] {
        let a = a.to_radians();
        let tip = o + Vec2::new(a.cos(), a.sin()) * len;
        leaf(c, o, tip, fat, shade);
    }
    let mut lip = BezPath::new();
    lip.move_to(o);
    lip.curve_to(
        o + Vec2::new(-24.0, 6.0),
        o + Vec2::new(-14.0, 30.0),
        o + Vec2::new(0.0, 18.0),
    );
    lip.curve_to(o + Vec2::new(14.0, 30.0), o + Vec2::new(24.0, 6.0), o);
    c.fill_with(lip, rgb(0x8c, 0x14, 0x78));
    c.fill_with(
        Circle::new(o + Vec2::new(0.0, 2.0), 5.0),
        rgb(0xff, 0xf2, 0xfa),
    );
    c.fill_with(
        Circle::new(o + Vec2::new(0.0, 4.0), 2.4),
        rgb(0xff, 0xc8, 0x30),
    );
    // Drops of rain lying on the leaves.
    let (mut drops, mut glints) = (BezPath::new(), BezPath::new());
    for (dx, dy, size) in [
        (206.0, 36.0, 3.4),
        (190.0, 44.0, 1.8),
        (64.0, 58.0, 4.2),
        (86.0, 118.0, 2.6),
        (168.0, 126.0, 3.0),
        (38.0, 102.0, 1.8),
        (112.0, 22.0, 2.2),
    ] {
        let p = pt(x - dx, dy);
        drops.extend(Circle::new(p, size).path_elements(0.1));
        glints.extend(Circle::new(p - Vec2::new(size, size) * 0.35, size * 0.3).path_elements(0.1));
    }
    c.fill_with(drops, with_alpha(DEW, 0.32));
    c.fill_with(glints, with_alpha(Color::WHITE, 0.95));
}

/// A liana down the ear, with small leaves on it.
fn liana(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        vgrad(r.y0, r.y1, rgb(0x0a, 0x26, 0x14), rgb(0x03, 0x10, 0x08)),
    );
    let cx = r.center().x;
    let mut stem = BezPath::new();
    let mut leaves = BezPath::new();
    stem.move_to(pt(cx, r.y0));
    let mut y = r.y0;
    let mut side = if left { 1.0 } else { -1.0 };
    while y < r.y1 {
        stem.quad_to(pt(cx + 6.0 * side, y + 9.0), pt(cx, y + 18.0));
        let at = pt(cx + 2.5 * side, y + 9.0);
        leaves.move_to(at);
        leaves.quad_to(
            at + Vec2::new(5.0 * side, -6.0),
            at + Vec2::new(6.0 * side, -9.0),
        );
        leaves.quad_to(at + Vec2::new(-0.5 * side, -6.0), at);
        y += 18.0;
        side = -side;
    }
    c.stroke(
        &stem.into(),
        &Stroke::new(1.6),
        &solid(rgb(0x5a, 0x74, 0x2c)),
    );
    c.fill_with(leaves, rgb(0x3c, 0x8c, 0x44));
}

/// The name with a soft orchid shadow.
fn leaf_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.0, 1.2);
    under.color = rgb(0x7c, 0x1c, 0x6c);
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A section title over a tendril that ends in a curl.
fn vine_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(0.8),
    );
    let y = r.y0 + 10.0;
    let mut vine = BezPath::new();
    vine.move_to(pt(r.x0, y));
    let mut x = r.x0;
    let mut up = 1.0;
    while x + 24.0 < r.x1 - 8.0 {
        vine.quad_to(pt(x + 12.0, y + 2.4 * up), pt(x + 24.0, y));
        x += 24.0;
        up = -up;
    }
    vine.line_to(pt(r.x1 - 6.0, y));
    vine.curve_to(
        pt(r.x1 + 2.0, y),
        pt(r.x1, y - 7.0),
        pt(r.x1 - 4.0, y - 4.0),
    );
    c.stroke(
        &vine.into(),
        &round_stroke(1.2),
        &solid(rgb(0x6c, 0xb0, 0x54)),
    );
}

/// A drop of dew: dark glassy green with a bright glint, in an orchid arc.
fn dew_knob(c: &mut DisplayList, t: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(center, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.0),
        &solid(with_alpha(DEW, 0.18)),
    );
    if let Some(arc) = value_arc(center, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(0.8, 2.6), 12.8),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(center, 12.8),
        vgrad(center.y - 12.8, center.y + 12.8, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(center, 12.4), 0.9, with_alpha(DEW, 0.5));
    c.stroke(
        &arc_path(center, 9.4, 1.05 * std::f64::consts::PI, 1.1).into(),
        &round_stroke(2.0),
        &solid(with_alpha(Color::WHITE, 0.45)),
    );
    c.stroke(
        &Line::new(on(center, 3.0, n), on(center, 11.0, n)).into(),
        &round_stroke(2.4),
        &solid(t.knob_pointer),
    );
}

/// A window in a green rim with a leaf at its upper corner.
fn leaf_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.3), 6.0),
        1.4,
        rgb(0x5c, 0xa0, 0x54),
    );
    let at = pt(r.x0 + 2.0, r.y0 + 1.0);
    let mut sprig = BezPath::new();
    sprig.move_to(at);
    sprig.quad_to(at + Vec2::new(-6.0, -1.0), at + Vec2::new(-6.0, -6.0));
    sprig.quad_to(at + Vec2::new(0.0, -5.0), at);
    c.fill_with(sprig, rgb(0x7c, 0xc4, 0x64));
}
