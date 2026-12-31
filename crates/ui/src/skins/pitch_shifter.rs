//! The skins of the Pitch Shifter: Hardware, Staircase and Balloon.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.pitch-shifter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Staircase => Some(staircase()),
        SkinId::Balloon => Some(balloon()),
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

// Hardware: cobalt blue with white arrows up and down.

/// The white of the arrows.
const WHITE: Color = rgb(0xf8, 0xfa, 0xff);
/// The deep cobalt of the lettering on white.
const COBALT: Color = rgb(0x06, 0x1c, 0x64);

fn hardware() -> Look {
    let top = rgb(0x1a, 0x48, 0xc0);
    let mut t = skin_base(
        top,
        rgb(0x0c, 0x2c, 0x8c),
        rgb(0xff, 0xff, 0xff),
        rgb(0xe8, 0xf0, 0xff),
        rgb(0x06, 0x18, 0x54),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    // A paler amber: the body is a mid tone.
    t.warning = rgb(0xff, 0xee, 0xb4);
    t.name_size = 14.0;
    t.screw_light = WHITE;
    t.screw_dark = rgb(0x6c, 0x80, 0xb8);
    t.lcd = rgb(0x02, 0x0c, 0x34);
    t.button = rgb(0x06, 0x18, 0x54);
    t.led_off = rgb(0x3c, 0x58, 0xa8);
    let style = PanelStyle {
        surface: Surface::Custom(printed_arrows),
        lettering: Lettering::Custom {
            caption: WHITE,
            name: raised_name,
            section: arrow_title,
        },
        knobs: Knobs::Custom(white_cap),
        windows: Windows::Custom(white_line),
        button: Some(outlined_key),
        lcd_text: WHITE,
        lcd_muted: rgb(0x94, 0xac, 0xf0),
        button_text: WHITE,
        ..crate::skin::gear_style()
    };
    Look::new(t, WHITE, style)
}

/// An arrow from `foot` to `tip`, `wide` across its head.
fn arrow(path: &mut BezPath, foot: Point, tip: Point, wide: f64) {
    let along = (tip - foot).normalize();
    let side = Vec2::new(-along.y, along.x);
    let neck = tip - along * wide * 0.62;
    path.move_to(foot + side * wide * 0.2);
    path.line_to(neck + side * wide * 0.2);
    path.line_to(neck + side * wide * 0.5);
    path.line_to(tip);
    path.line_to(neck - side * wide * 0.5);
    path.line_to(neck - side * wide * 0.2);
    path.line_to(foot - side * wide * 0.2);
    path.close_path();
}

/// White pinstripes, then the two big arrows: up an octave, down an octave.
fn printed_arrows(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let x0 = r.x1 - if folded { 450.0 } else { 186.0 };
    let mut stripes = BezPath::new();
    let rows: &[f64] = if folded {
        &[0.3, 0.5, 0.7]
    } else {
        &[0.34, 0.5, 0.66]
    };
    for &f in rows {
        stripes.move_to(pt(x0, h * f));
        stripes.line_to(pt(r.x1, h * f));
    }
    c.stroke(
        &stripes.into(),
        &Stroke::new(3.0),
        &solid(with_alpha(WHITE, 0.45)),
    );
    let mut arrows = BezPath::new();
    let at: &[f64] = if folded {
        &[360.0, 290.0, 220.0, 150.0, 80.0]
    } else {
        &[138.0, 92.0, 46.0]
    };
    for (i, &dx) in at.iter().enumerate() {
        let x = r.x1 - dx;
        let up = i % 2 == 0;
        let (a, b) = if up { (h - 7.0, 6.0) } else { (6.0, h - 7.0) };
        arrow(&mut arrows, pt(x, a), pt(x, b), 34.0_f64.min(h * 0.9));
    }
    let arrows: crate::canvas::Geom = arrows.into();
    c.stroke(&arrows, &Stroke::new(5.0), &solid(rgb(0x0e, 0x30, 0x96)));
    c.fill(&arrows, &solid(WHITE));
}

/// The name with a dark edge below.
fn raised_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.8, 1.3);
    under.color = COBALT;
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A title over a white rule that ends in an arrow head.
fn arrow_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(1.2),
    );
    let y = r.y0 + 10.0;
    c.stroke_with(Line::new(pt(r.x0, y), pt(r.x1 - 5.0, y)), 1.4, WHITE);
    let mut head = BezPath::new();
    head.move_to(pt(r.x1 - 7.0, y - 3.5));
    head.line_to(pt(r.x1, y));
    head.line_to(pt(r.x1 - 7.0, y + 3.5));
    head.close_path();
    c.fill_with(head, WHITE);
}

/// A white cap with a cobalt arrow for its pointer.
fn white_cap(c: &mut DisplayList, _: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(center, 16.8, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(2.4),
        &solid(COBALT),
    );
    if let Some(arc) = value_arc(center, 16.8, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.8), 13.0),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(center, 13.0),
        vgrad(
            center.y - 13.0,
            center.y + 13.0,
            rgb(0xff, 0xff, 0xff),
            rgb(0xb8, 0xc4, 0xe4),
        ),
    );
    let mut pointer = BezPath::new();
    arrow(&mut pointer, on(center, -3.0, n), on(center, 12.0, n), 10.0);
    c.fill_with(pointer, COBALT);
}

/// A window with a white border.
fn white_line(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(0.2), 2.0), 1.4, WHITE);
}

/// A dark blue key with a white border.
fn outlined_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.5), 2.0),
        1.0,
        with_alpha(WHITE, 0.8),
    );
}

// Staircase: isometric steps in three flat tones.

/// The tone of what faces up.
const LIT: Color = rgb(0xf6, 0xae, 0x60);
/// The tone of the left faces.
const HALF: Color = rgb(0xbc, 0x50, 0x3c);
/// The tone of the right faces.
const SHADE: Color = rgb(0x54, 0x24, 0x44);

fn staircase() -> Look {
    let top = rgb(0xf4, 0xe6, 0xcc);
    let mut t = skin_base(
        top,
        rgb(0xe6, 0xd2, 0xb0),
        rgb(0x34, 0x10, 0x2a),
        rgb(0x44, 0x1a, 0x36),
        SHADE,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xf4, 0xe6, 0xcc);
    t.screw_dark = HALF;
    t.lcd = SHADE;
    t.button = SHADE;
    t.led_off = rgb(0x94, 0x54, 0x70);
    t.name_size = 14.0;
    let style = PanelStyle {
        ears: Ears::Custom(cube_ear),
        surface: Surface::Custom(isometric_steps),
        lettering: Lettering::Custom {
            caption: HALF_INK,
            name: solid_name,
            section: step_title,
        },
        knobs: Knobs::Custom(three_tone_knob),
        windows: Windows::Custom(block_window),
        button: Some(block_key),
        lcd_text: rgb(0xff, 0xc4, 0x84),
        lcd_muted: rgb(0xd0, 0x94, 0xa0),
        button_text: rgb(0xfa, 0xee, 0xd8),
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0x8c, 0x2c, 0x20), style)
}

/// The caption's brick red, deep enough for sand.
const HALF_INK: Color = rgb(0x70, 0x20, 0x18);

/// The three faces of a block whose top diamond is centred on `p`: half width `w`, down to the
/// height `foot`.
fn block(faces: &mut [BezPath; 3], p: Point, w: f64, foot: f64) {
    let d = w * 0.5;
    let [top, left, right] = faces;
    top.move_to(p + Vec2::new(-w, 0.0));
    top.line_to(p + Vec2::new(0.0, -d));
    top.line_to(p + Vec2::new(w, 0.0));
    top.line_to(p + Vec2::new(0.0, d));
    top.close_path();
    left.move_to(p + Vec2::new(-w, 0.0));
    left.line_to(p + Vec2::new(0.0, d));
    left.line_to(pt(p.x, foot + d));
    left.line_to(pt(p.x - w, foot));
    left.close_path();
    right.move_to(p + Vec2::new(w, 0.0));
    right.line_to(p + Vec2::new(0.0, d));
    right.line_to(pt(p.x, foot + d));
    right.line_to(pt(p.x + w, foot));
    right.close_path();
}

/// A flight of blocks climbing to the right.
fn isometric_steps(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let count = if folded { 14u32 } else { 7 };
    let w = 13.0;
    let x0 = r.x1 - f64::from(count) * w * 2.0 + w - 4.0;
    let low = h - 10.0;
    let high = if folded { 7.0 } else { 14.0 };
    // A block is drawn over the one before it, so each gets its own three fills.
    for i in 0..count {
        let f = f64::from(i) / f64::from(count - 1);
        let p = pt(x0 + f64::from(i) * w * 2.0, low + (high - low) * f);
        let mut faces: [BezPath; 3] = Default::default();
        block(&mut faces, p, w, h + 2.0);
        for (face, tone) in faces.into_iter().zip([LIT, HALF, SHADE]) {
            c.fill_with(face, tone);
        }
    }
}

/// An ear of stacked cubes.
fn cube_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, SHADE);
    let mut faces: [BezPath; 3] = Default::default();
    let w = r.width() / 2.0;
    let mut y = r.y0 + w * 0.5;
    while y < r.y1 + w {
        block(&mut faces, pt(r.center().x, y), w, y + w);
        y += w * 2.0;
    }
    for (face, tone) in faces.into_iter().zip([LIT, HALF, SHADE]) {
        c.fill_with(face, tone);
    }
}

/// The name standing out as a solid: its side runs down and to the right.
fn solid_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.7, 1.5);
    under.color = LIT;
    c.text(&under);
    let mut over = run;
    over.color = t.text;
    c.text(&over);
}

/// A title on a flat ledge of two tones.
fn step_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(1.0),
    );
    c.fill_with(Rect::new(r.x0, r.y0 + 9.0, r.x1, r.y0 + 10.4), LIT);
    c.fill_with(Rect::new(r.x0, r.y0 + 10.4, r.x1, r.y0 + 12.2), HALF);
}

/// A flat hexagonal knob shaded as a block seen from its corner.
fn three_tone_knob(
    c: &mut DisplayList,
    _: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.8, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(2.6),
        &solid(with_alpha(SHADE, 0.22)),
    );
    if let Some(arc) = value_arc(center, 16.8, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    let corner = |k: u32| {
        let a = std::f64::consts::FRAC_PI_6 + f64::from(k) * std::f64::consts::FRAC_PI_3;
        center + Vec2::new(a.cos(), a.sin()) * 14.0
    };
    // The top, the left and the right rhombus of a cube.
    for (from, tone) in [(3, LIT), (1, HALF), (5, SHADE)] {
        let mut face = BezPath::new();
        face.move_to(center);
        face.line_to(corner(from));
        face.line_to(corner(from + 1));
        face.line_to(corner(from + 2));
        face.close_path();
        c.fill_with(face, tone);
    }
    c.fill_with(Circle::new(center, 6.4), rgb(0xfa, 0xee, 0xd8));
    c.stroke(
        &Line::new(center, on(center, 12.6, n)).into(),
        &round_stroke(3.4),
        &solid(rgb(0xfa, 0xee, 0xd8)),
    );
    c.stroke(
        &Line::new(center, on(center, 11.6, n)).into(),
        &round_stroke(1.4),
        &solid(SHADE),
    );
}

/// A window raised as a block.
fn block_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut side = BezPath::new();
    side.move_to(pt(r.x0 + 3.0, r.y1));
    side.line_to(pt(r.x1, r.y1));
    side.line_to(pt(r.x1, r.y0 + 3.0));
    side.line_to(pt(r.x1 + 3.0, r.y0 + 6.0));
    side.line_to(pt(r.x1 + 3.0, r.y1 + 3.0));
    side.line_to(pt(r.x0 + 6.0, r.y1 + 3.0));
    side.close_path();
    c.fill_with(side, HALF);
}

/// A flat key standing on its side.
fn block_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r + Vec2::new(2.5, 2.5), HALF);
    c.fill_with(r, t.button);
}

// Balloon: hot-air balloons in a pale morning sky.

/// The navy of the lettering and the ropes.
const NAVY: Color = rgb(0x12, 0x20, 0x48);
/// The coral of the biggest balloon.
const CORAL: Color = rgb(0xe8, 0x4c, 0x48);

fn balloon() -> Look {
    let top = rgb(0xbc, 0xe0, 0xf8);
    let mut t = skin_base(
        top,
        rgb(0xfc, 0xe4, 0xd4),
        NAVY,
        rgb(0x20, 0x2c, 0x54),
        rgb(0x9c, 0xc0, 0xe0),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xff, 0xff, 0xff);
    t.screw_dark = rgb(0x6c, 0x8c, 0xb0);
    t.lcd = rgb(0xff, 0xfc, 0xf6);
    t.button = rgb(0xff, 0xfc, 0xf6);
    t.led_off = rgb(0xc4, 0xb4, 0xbc);
    t.name_size = 14.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(wicker_ear),
        surface: Surface::Custom(morning_sky),
        lettering: Lettering::Custom {
            caption: rgb(0x8c, 0x1c, 0x24),
            name: airy_name,
            section: bunting_title,
        },
        knobs: Knobs::Custom(envelope_knob),
        windows: Windows::Custom(cloud_window),
        button: Some(cloud_key),
        lcd_text: NAVY,
        lcd_muted: rgb(0x4c, 0x54, 0x74),
        button_text: NAVY,
        ..crate::skin::gear_style()
    };
    style.display.series = [
        rgb(0x8c, 0x1c, 0x24),
        rgb(0x0a, 0x4a, 0x8c),
        rgb(0x1c, 0x5c, 0x1c),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x0c, 0x3c),
        rgb(0x5c, 0x46, 0x00),
    ];
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x9c, 0x20, 0x28), style)
}

/// One balloon: striped envelope, ropes and basket. `rad` is half the width of the envelope.
fn hot_air(c: &mut DisplayList, o: Point, rad: f64, main: Color, stripe: Color) {
    let at = |x: f64, y: f64| o + Vec2::new(x, y) * rad;
    let envelope = |wide: f64| {
        let mut p = BezPath::new();
        p.move_to(at(0.0, -1.0));
        p.curve_to(at(0.62 * wide, -1.0), at(wide, -0.56), at(wide, -0.05));
        p.curve_to(at(wide, 0.5), at(0.42 * wide, 0.8), at(0.24 * wide, 1.12));
        p.line_to(at(-0.24 * wide, 1.12));
        p.curve_to(at(-0.42 * wide, 0.8), at(-wide, 0.5), at(-wide, -0.05));
        p.curve_to(at(-wide, -0.56), at(-0.62 * wide, -1.0), at(0.0, -1.0));
        p.close_path();
        p
    };
    c.fill_with(envelope(1.0), main);
    c.fill_with(envelope(0.64), stripe);
    c.fill_with(envelope(0.26), main);
    let mut ropes = BezPath::new();
    for (a, b) in [(-0.22, -0.2), (0.22, 0.2), (0.0, 0.0)] {
        ropes.move_to(at(a, 1.12));
        ropes.line_to(at(b, 1.46));
    }
    c.stroke(&ropes.into(), &Stroke::new(0.8), &solid(NAVY));
    let basket = Rect::from_points(at(-0.24, 1.44), at(0.24, 1.76));
    c.fill_with(RoundedRect::from_rect(basket, 1.5), rgb(0x8c, 0x54, 0x24));
}

/// A cloud as one shape of overlapping puffs on a flat foot.
fn cloud(path: &mut BezPath, o: Point, size: f64) {
    for (x, y, rad) in [
        (-1.2, 0.0, 0.62),
        (-0.35, -0.38, 0.92),
        (0.6, -0.18, 0.78),
        (1.35, 0.1, 0.5),
    ] {
        path.extend(Circle::new(o + Vec2::new(x, y) * size, rad * size).path_elements(0.1));
    }
    let foot = Rect::new(o.x - 1.7 * size, o.y, o.x + 1.7 * size, o.y + 0.6 * size);
    path.extend(RoundedRect::from_rect(foot, 0.3 * size).path_elements(0.1));
}

/// Clouds, low hills and three balloons drifting at the free end.
fn morning_sky(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let x = r.x1;
    let mut clouds = BezPath::new();
    let at: &[(f64, f64, f64)] = if folded {
        &[(400.0, 0.7, 14.0), (250.0, 0.3, 9.0), (90.0, 0.72, 12.0)]
    } else {
        &[
            (150.0, 0.62, 14.0),
            (58.0, 0.24, 9.0),
            (500.0, 0.1, 9.0),
            (12.0, 0.74, 11.0),
        ]
    };
    for &(dx, fy, size) in at {
        cloud(&mut clouds, pt(x - dx, h * fy), size);
    }
    c.fill_with(clouds, with_alpha(Color::WHITE, 0.85));
    if folded {
        hot_air(c, pt(x - 330.0, 14.0), 11.0, CORAL, rgb(0xff, 0xe8, 0xb0));
        hot_air(c, pt(x - 170.0, 17.0), 9.0, rgb(0x2c, 0x84, 0xc0), WHITE);
        hot_air(c, pt(x - 40.0, 13.0), 10.0, rgb(0xf0, 0xa0, 0x20), CORAL);
        return;
    }
    let mut hills = BezPath::new();
    hills.move_to(pt(x - 190.0, h));
    hills.curve_to(
        pt(x - 150.0, h - 18.0),
        pt(x - 110.0, h - 14.0),
        pt(x - 84.0, h - 4.0),
    );
    hills.curve_to(
        pt(x - 56.0, h - 22.0),
        pt(x - 24.0, h - 18.0),
        pt(x, h - 10.0),
    );
    hills.line_to(pt(x, h));
    hills.close_path();
    c.fill_with(hills, rgb(0x8c, 0xb8, 0x9c));
    hot_air(c, pt(x - 104.0, 28.0), 22.0, CORAL, rgb(0xff, 0xe8, 0xb0));
    hot_air(c, pt(x - 36.0, 32.0), 15.0, rgb(0x2c, 0x84, 0xc0), WHITE);
    hot_air(
        c,
        pt(x - 160.0, 22.0),
        10.0,
        rgb(0xf0, 0xa0, 0x20),
        rgb(0xff, 0xf4, 0xd0),
    );
}

/// An ear woven like a basket.
fn wicker_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, rgb(0x9c, 0x66, 0x30));
    let (mut over, mut under) = (BezPath::new(), BezPath::new());
    let w = r.width() / 4.0;
    let mut y = r.y0 + 3.0;
    let mut row = 0u32;
    while y < r.y1 {
        for i in 0..4u32 {
            let x = r.x0 + w * f64::from(i);
            let p = if (i + row).is_multiple_of(2) {
                &mut over
            } else {
                &mut under
            };
            p.move_to(pt(x + 0.5, y));
            p.line_to(pt(x + w - 0.5, y));
        }
        y += 5.0;
        row += 1;
    }
    c.stroke(
        &over.into(),
        &round_stroke(3.6),
        &solid(rgb(0xd0, 0x98, 0x54)),
    );
    c.stroke(
        &under.into(),
        &round_stroke(3.6),
        &solid(rgb(0x6c, 0x40, 0x18)),
    );
}

/// The name in navy with a white lift.
fn airy_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.4, 1.4);
    under.color = Color::WHITE;
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A title over a string of little flags.
fn bunting_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(1.0),
    );
    let y = r.y0 + 9.4;
    c.stroke_with(Line::new(pt(r.x0, y), pt(r.x1, y)), 0.8, NAVY);
    let mut flags: [BezPath; 2] = Default::default();
    let mut x = r.x0 + 2.0;
    let mut i = 0usize;
    while x + 7.0 < r.x1 {
        let p = &mut flags[i % 2];
        p.move_to(pt(x, y));
        p.line_to(pt(x + 7.0, y));
        p.line_to(pt(x + 3.5, y + 3.6));
        p.close_path();
        x += 11.0;
        i += 1;
    }
    for (path, color) in flags.into_iter().zip([CORAL, rgb(0x2c, 0x84, 0xc0)]) {
        c.fill_with(path, color);
    }
}

/// A balloon seen from above: white with coral gores that turn with the value.
fn envelope_knob(
    c: &mut DisplayList,
    _: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
    if let Some(arc) = value_arc(center, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.2, 3.0), 12.8),
        with_alpha(NAVY, 0.22),
    );
    c.fill_with(Circle::new(center, 12.8), rgb(0xff, 0xfc, 0xf6));
    let turn = KNOB_START + n * KNOB_SWEEP;
    let mut gores = BezPath::new();
    for i in 0..4u32 {
        let a = turn + std::f64::consts::FRAC_PI_4 + f64::from(i) * std::f64::consts::FRAC_PI_2;
        let d = |a: f64, rad: f64| center + Vec2::new(a.cos(), a.sin()) * rad;
        gores.move_to(center);
        gores.quad_to(d(a - 0.55, 9.0), d(a - 0.28, 12.8));
        gores.quad_to(d(a, 14.2), d(a + 0.28, 12.8));
        gores.quad_to(d(a + 0.55, 9.0), center);
        gores.close_path();
    }
    c.fill_with(gores, CORAL);
    c.stroke_with(Circle::new(center, 12.8), 1.0, NAVY);
    c.stroke(
        &Line::new(center, on(center, 11.8, n)).into(),
        &round_stroke(2.6),
        &solid(NAVY),
    );
    c.fill_with(Circle::new(center, 2.8), NAVY);
}

/// A window with a soft white surround.
fn cloud_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.6), 8.0),
        2.6,
        Color::WHITE,
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-2.0), 9.5),
        0.8,
        with_alpha(NAVY, 0.55),
    );
}

/// A white key with a navy hem.
fn cloud_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 6.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 6.0), 1.0, with_alpha(NAVY, 0.7));
}
