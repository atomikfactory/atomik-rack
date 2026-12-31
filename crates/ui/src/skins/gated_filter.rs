//! The skins of the Gated Filter: Hardware, Synthwave and Film Noir.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, rgb, skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.gated-filter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::FilmNoir => Some(film_noir()),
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

// Hardware: black steel with a printed row of step lamps.

/// The red of the step lamps.
const STEP_RED: Color = rgb(0xff, 0x52, 0x38);
/// The white of the printing.
const PRINT: Color = rgb(0xee, 0xee, 0xe8);

fn hardware() -> Look {
    let top = rgb(0x1a, 0x1b, 0x1f);
    let mut t = skin_base(
        top,
        rgb(0x08, 0x09, 0x0b),
        rgb(0xf4, 0xf4, 0xf0),
        rgb(0xc8, 0xc8, 0xc4),
        rgb(0x10, 0x10, 0x12),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.lcd = rgb(0x02, 0x02, 0x03);
    t.button = rgb(0x1c, 0x1d, 0x22);
    t.led_off = rgb(0x5c, 0x24, 0x1c);
    let style = PanelStyle {
        surface: Surface::Custom(step_print),
        picture: Some(gate_print),
        lettering: Lettering::Custom {
            caption: rgb(0xc8, 0xc8, 0xc4),
            name: plain_name,
            section: step_title,
        },
        knobs: Knobs::Custom(knurled_knob),
        windows: Windows::Custom(print_frame),
        lcd_text: rgb(0xff, 0x7a, 0x60),
        lcd_muted: rgb(0xb4, 0xb4, 0xb0),
        button_text: PRINT,
        ..crate::skin::gear_style()
    };
    Look::new(t, STEP_RED, style)
}

/// Brushed black steel; on the free right end the printed sequence: two rows of eight step
/// lamps and the gate that they open.
fn step_print(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut lines = BezPath::new();
    for (i, at) in crate::skin_paint::scatter(r, (r.area() / 260.0) as u32, 83)
        .into_iter()
        .enumerate()
    {
        lines.move_to(at);
        lines.line_to(at + Vec2::new(6.0 + f64::from(i as u32 % 5) * 3.0, 0.0));
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::WHITE, 0.055)),
    );
    if r.height() < 60.0 {
        // Folded: one row of sixteen steps.
        let (mut frames, mut lit) = (BezPath::new(), BezPath::new());
        for i in 0..16u32 {
            let at = pt(r.x1 - 360.0 + 22.0 * f64::from(i), r.height() / 2.0);
            frames.extend(Circle::new(at, 7.0).path_elements(0.1));
            if 0b0110_1011_1001_0110_u32 & (1 << i) != 0 {
                lit.extend(Circle::new(at, 4.4).path_elements(0.1));
            }
        }
        c.fill_with(lit, STEP_RED);
        c.stroke(
            &frames.into(),
            &Stroke::new(1.1),
            &solid(with_alpha(PRINT, 0.7)),
        );
        return;
    }
    let x = r.x1 - 180.0;
    let (mut frames, mut lit, mut glow) = (BezPath::new(), BezPath::new(), BezPath::new());
    for (row, pattern) in [0b1001_0110_u8, 0b0110_1011].into_iter().enumerate() {
        let y = 36.0 + 30.0 * row as f64;
        for i in 0..8u32 {
            let at = pt(x + 10.0 + 22.5 * f64::from(i), y);
            frames.extend(Circle::new(at, 7.6).path_elements(0.1));
            if pattern & (1 << i) != 0 {
                lit.extend(Circle::new(at, 4.8).path_elements(0.1));
                glow.extend(Circle::new(at, 10.6).path_elements(0.1));
            }
        }
    }
    // The count, printed: a mark for each step, a longer one on every fourth.
    let mut marks = BezPath::new();
    for i in 0..8u32 {
        let px = x + 10.0 + 22.5 * f64::from(i);
        marks.move_to(pt(px, 82.0));
        marks.line_to(pt(px, if i % 4 == 0 { 92.0 } else { 87.0 }));
    }
    marks.move_to(pt(x - 2.0, 22.0));
    marks.line_to(pt(x - 2.0, 16.0));
    marks.line_to(pt(r.x1 - 9.0, 16.0));
    marks.line_to(pt(r.x1 - 9.0, 22.0));
    c.fill_with(glow, with_alpha(STEP_RED, 0.2));
    c.fill_with(lit, STEP_RED);
    c.stroke(
        &frames.into(),
        &Stroke::new(1.2),
        &solid(with_alpha(PRINT, 0.7)),
    );
    c.stroke(
        &marks.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(PRINT, 0.6)),
    );
    // The gate that the pattern opens.
    let (lo, hi) = (158.0, 118.0);
    let mut gate = BezPath::new();
    gate.move_to(pt(x, lo));
    for (i, open) in [true, false, false, true, false, true, true, false]
        .into_iter()
        .enumerate()
    {
        let x0 = x + 10.0 + 22.5 * i as f64 - 11.0;
        let y = if open { hi } else { lo };
        gate.line_to(pt(x0, lo));
        gate.line_to(pt(x0, y));
        gate.line_to(pt(x0 + 20.0, y));
        gate.line_to(pt(x0 + 20.0, lo));
    }
    gate.line_to(pt(r.x1 - 8.0, lo));
    c.stroke(&gate.into(), &Stroke::new(1.6), &solid(STEP_RED));
    // Ventilation: a band of round holes along the foot.
    let mut holes = BezPath::new();
    for row in 0..3u32 {
        for i in 0..15u32 {
            let at = pt(
                x + 6.0 + 11.6 * f64::from(i) + 5.8 * f64::from(row % 2),
                182.0 + 9.0 * f64::from(row),
            );
            holes.extend(Circle::new(at, 3.0).path_elements(0.1));
        }
    }
    c.fill_with(holes.clone(), Color::BLACK);
    c.stroke(
        &holes.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(PRINT, 0.22)),
    );
}

/// Three rows of gate pulses printed in the name column.
fn gate_print(c: &mut DisplayList, _: &Theme, area: Rect) {
    let mut rows = BezPath::new();
    let mut dots = BezPath::new();
    let step = area.height() / 4.0;
    for (k, widths) in [[14.0, 26.0], [30.0, 10.0], [8.0, 18.0]]
        .into_iter()
        .enumerate()
    {
        let y = area.y0 + step * (k as f64 + 1.0);
        let mut x = area.x0 + 8.0;
        rows.move_to(pt(x - 6.0, y));
        for w in widths {
            rows.line_to(pt(x, y));
            rows.line_to(pt(x, y - step * 0.55));
            rows.line_to(pt(x + w, y - step * 0.55));
            rows.line_to(pt(x + w, y));
            x += w + 14.0;
        }
        rows.line_to(pt(area.x1 - 4.0, y));
        dots.extend(Circle::new(pt(area.x1 - 3.0, y), 2.0).path_elements(0.1));
    }
    c.stroke(
        &rows.into(),
        &Stroke::new(1.2),
        &solid(with_alpha(PRINT, 0.55)),
    );
    c.fill_with(dots, STEP_RED);
}

/// The name printed white (the plate draws the red bar under it).
fn plain_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut over = run;
    over.color = t.text;
    c.text(&over);
}

/// A title over a white rule that begins with a red block.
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
        .spacing(1.2),
    );
    c.stroke_with(
        Line::new(pt(r.x0, r.y0 + 10.0), pt(r.x1, r.y0 + 10.0)),
        1.0,
        with_alpha(PRINT, 0.45),
    );
    c.fill_with(
        Rect::new(r.x0, r.y0 + 8.9, r.x0 + 16.0, r.y0 + 11.4),
        STEP_RED,
    );
}

/// A black steel knob with a knurled edge and a white dot.
fn knurled_knob(
    c: &mut DisplayList,
    _: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 17.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(PRINT, 0.4)),
    );
    if let Some(arc) = value_arc(center, 17.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(0.8, 2.4), 13.8),
        with_alpha(Color::BLACK, 0.6),
    );
    c.fill_with(Circle::new(center, 13.8), rgb(0x3a, 0x3c, 0x42));
    let mut knurl = BezPath::new();
    for i in 0..28u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 28.0;
        let d = Vec2::new(a.cos(), a.sin());
        knurl.move_to(center + d * 11.2);
        knurl.line_to(center + d * 13.8);
    }
    c.stroke(&knurl.into(), &Stroke::new(1.1), &solid(Color::BLACK));
    c.fill_with(
        Circle::new(center, 11.0),
        vgrad(
            center.y - 11.0,
            center.y + 11.0,
            rgb(0x45, 0x47, 0x50),
            rgb(0x0e, 0x0f, 0x12),
        ),
    );
    c.stroke_with(
        Circle::new(center, 10.6),
        0.8,
        with_alpha(Color::WHITE, 0.25),
    );
    c.fill_with(Circle::new(on(center, 7.6, n), 2.4), Color::WHITE);
}

/// A window inside a fine printed border.
fn print_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.2), 2.0),
        1.0,
        with_alpha(PRINT, 0.65),
    );
}

// Synthwave: a lit staircase climbing to a bright door.

/// The neon of the upper steps.
const MINT: Color = rgb(0x3c, 0xff, 0xc4);
/// The neon of the lower steps.
const ULTRA: Color = rgb(0xb4, 0x5c, 0xff);

fn synthwave() -> Look {
    let top = rgb(0x05, 0x18, 0x28);
    let mut t = skin_base(
        top,
        rgb(0x16, 0x08, 0x36),
        rgb(0xf0, 0xff, 0xfa),
        rgb(0xc8, 0xe6, 0xe8),
        rgb(0x06, 0x0a, 0x16),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xa8, 0xd8, 0xd0);
    t.screw_dark = rgb(0x28, 0x4c, 0x54);
    t.knob_top = rgb(0x12, 0x3a, 0x4a);
    t.knob_bottom = rgb(0x04, 0x0e, 0x1c);
    t.led_off = rgb(0x1c, 0x4c, 0x44);
    t.lcd = rgb(0x02, 0x0a, 0x10);
    t.button = rgb(0x0c, 0x12, 0x2a);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Neon(MINT),
        surface: Surface::Custom(lit_stairs),
        picture: Some(rising_chevrons),
        lettering: Lettering::Neon {
            title: MINT,
            shadow: ULTRA,
        },
        knobs: Knobs::Rimmed,
        windows: Windows::Outline(ULTRA),
        lcd_text: MINT,
        lcd_muted: rgb(0x8c, 0xb4, 0xd8),
        button_text: rgb(0xf0, 0xff, 0xfa),
        ..crate::skin::gear_style()
    };
    Look::new(t, MINT, style)
}

/// Steps of light going up from the foot of the panel to a door at the top of the right end.
fn lit_stairs(c: &mut DisplayList, _: &Theme, r: Rect) {
    let folded = r.height() < 60.0;
    let h = r.height();
    let x0 = if folded { r.x1 - 300.0 } else { r.x1 - 192.0 };
    let steps = 7u32;
    let run = (r.x1 - 8.0 - x0) / f64::from(steps);
    let top = if folded { 6.0 } else { 62.0 };
    let rise = (h - 8.0 - top) / f64::from(steps - 1);
    if !folded {
        // The door at the head of the stairs.
        let door = Rect::new(r.x1 - 8.0 - run * 1.4, 14.0, r.x1 - 10.0, top);
        for (grow, alpha) in [(14.0, 0.07), (7.0, 0.12)] {
            c.fill_with(
                RoundedRect::from_rect(door.inflate(grow, grow), 16.0),
                with_alpha(MINT, alpha),
            );
        }
        c.fill_with(
            RoundedRect::new(door.x0, door.y0, door.x1, door.y1, (14.0, 14.0, 0.0, 0.0)),
            vgrad(door.y0, door.y1, rgb(0xff, 0xff, 0xff), MINT),
        );
    }
    for i in 0..steps {
        let f = f64::from(i) / f64::from(steps - 1);
        let neon = mix(ULTRA, MINT, f as f32);
        let x = x0 + run * f64::from(i);
        let y = h - 8.0 - rise * f64::from(i);
        let face = Rect::new(x, y, r.x1 - 6.0, h);
        c.fill_with(
            face,
            Brush::Gradient(
                Gradient::new_linear(pt(0.0, y), pt(0.0, y + 46.0)).with_stops([
                    mix(rgb(0x0a, 0x0c, 0x20), neon, 0.34),
                    rgb(0x0a, 0x08, 0x1e),
                ]),
            ),
        );
        let edge = Line::new(pt(x, y), pt(x + run, y));
        c.stroke_with(edge, 6.0, with_alpha(neon, 0.24));
        c.stroke_with(edge, 1.8, neon);
        c.stroke_with(
            Line::new(pt(x, y), pt(x, y + rise)),
            1.0,
            with_alpha(neon, 0.65),
        );
    }
}

/// Chevrons climbing the name column, brighter as they go.
fn rising_chevrons(c: &mut DisplayList, _: &Theme, area: Rect) {
    let step = area.height() / 4.0;
    let cx = area.center().x;
    for i in 0..4u32 {
        let f = f64::from(i) / 3.0;
        let y = area.y1 - step * f64::from(i) - 6.0;
        let wide = 30.0 - 4.0 * f64::from(i);
        let mut p = BezPath::new();
        p.move_to(pt(cx - wide, y));
        p.line_to(pt(cx, y - 10.0));
        p.line_to(pt(cx + wide, y));
        let neon = mix(ULTRA, MINT, f as f32);
        let p: crate::canvas::Geom = p.into();
        c.stroke(&p, &round_stroke(7.0), &solid(with_alpha(neon, 0.18)));
        c.stroke(&p, &round_stroke(2.0), &solid(neon));
    }
}

// Film Noir: slats of blind light on dark grey, a figure in a hat.

/// The pale light through the blind.
const MOON: Color = rgb(0xf2, 0xee, 0xe0);

fn film_noir() -> Look {
    let top = rgb(0x42, 0x44, 0x48);
    let mut t = skin_base(
        top,
        rgb(0x18, 0x19, 0x1c),
        rgb(0xf6, 0xf2, 0xe6),
        rgb(0xdc, 0xd8, 0xcc),
        rgb(0x12, 0x12, 0x14),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    // A paler amber: the body is a mid tone.
    t.warning = rgb(0xff, 0xee, 0xb4);
    t.screw_light = rgb(0xc8, 0xc6, 0xbc);
    t.screw_dark = rgb(0x44, 0x44, 0x44);
    t.knob_top = rgb(0x26, 0x27, 0x2a);
    t.knob_bottom = rgb(0x06, 0x06, 0x08);
    t.lcd = rgb(0x08, 0x08, 0x0a);
    t.button = rgb(0x12, 0x12, 0x15);
    t.led_off = rgb(0x48, 0x46, 0x40);
    t.name_size = 16.0;
    let style = PanelStyle {
        surface: Surface::Custom(blind_light),
        picture: Some(street_lamp),
        lettering: Lettering::Custom {
            caption: rgb(0xdc, 0xd8, 0xcc),
            name: hard_shadow_name,
            section: noir_title,
        },
        knobs: Knobs::Custom(ivory_line_knob),
        windows: Windows::Custom(black_glass),
        lcd_text: MOON,
        lcd_muted: rgb(0xa8, 0xa6, 0x9c),
        button_text: MOON,
        ..crate::skin::gear_style()
    };
    Look::new(t, MOON, style)
}

/// The light of a blind falling aslant: faint over the controls, strong at the free end, where
/// a man in a hat stands in it.
fn blind_light(c: &mut DisplayList, _: &Theme, r: Rect) {
    let folded = r.height() < 60.0;
    let h = r.height();
    // Slats rising to the right; those that start above the panel reach down into it.
    let mut slats = BezPath::new();
    let drop = |x: f64| (x - r.x0) * 0.34;
    let mut y = 6.0;
    while y < h + drop(r.x1) {
        slats.move_to(pt(r.x0, y - drop(r.x0)));
        slats.line_to(pt(r.x1, y - drop(r.x1)));
        slats.line_to(pt(r.x1, y - drop(r.x1) + 11.0));
        slats.line_to(pt(r.x0, y - drop(r.x0) + 11.0));
        slats.close_path();
        y += 25.0;
    }
    c.push_clip(&r.into());
    c.fill_with(
        slats,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x1 - 270.0, 0.0), pt(r.x1 - 140.0, 0.0))
                .with_stops([with_alpha(MOON, 0.04), with_alpha(MOON, 0.2)]),
        ),
    );
    c.pop_clip();
    if folded {
        return;
    }
    let cx = r.x1 - 92.0;
    let at = |x: f64, y: f64| pt(cx + x, h + y);
    // Shoulders of a long coat.
    let mut coat = BezPath::new();
    coat.move_to(at(-62.0, 0.0));
    coat.curve_to(at(-58.0, -46.0), at(-44.0, -66.0), at(-17.0, -74.0));
    coat.line_to(at(-11.0, -86.0));
    coat.line_to(at(13.0, -86.0));
    coat.line_to(at(17.0, -74.0));
    coat.curve_to(at(44.0, -66.0), at(58.0, -46.0), at(62.0, 0.0));
    coat.close_path();
    // Head in profile, turned to the left, under a wide hat.
    let mut head = BezPath::new();
    head.move_to(at(-13.0, -82.0));
    head.curve_to(at(-17.0, -90.0), at(-15.0, -94.0), at(-23.0, -98.0));
    head.line_to(at(-17.0, -103.0));
    head.line_to(at(-18.0, -116.0));
    head.line_to(at(18.0, -116.0));
    head.curve_to(at(22.0, -100.0), at(18.0, -90.0), at(12.0, -82.0));
    head.close_path();
    let mut hat = BezPath::new();
    hat.move_to(at(-40.0, -108.0));
    hat.curve_to(at(-24.0, -116.0), at(-22.0, -116.0), at(-21.0, -117.0));
    hat.curve_to(at(-20.0, -142.0), at(-12.0, -146.0), at(-2.0, -139.0));
    hat.curve_to(at(8.0, -148.0), at(20.0, -144.0), at(21.0, -119.0));
    hat.curve_to(at(30.0, -118.0), at(36.0, -116.0), at(40.0, -112.0));
    hat.curve_to(at(16.0, -108.0), at(-18.0, -106.0), at(-40.0, -108.0));
    hat.close_path();
    let night = rgb(0x05, 0x05, 0x07);
    for part in [coat, head, hat] {
        let part: crate::canvas::Geom = part.into();
        c.fill(&part, &solid(night));
        c.stroke(&part, &Stroke::new(0.9), &solid(with_alpha(MOON, 0.5)));
    }
    // The band of the hat and the lapels catch the light.
    let mut rim = BezPath::new();
    rim.move_to(at(-20.0, -121.0));
    rim.quad_to(at(0.0, -117.0), at(20.0, -123.0));
    rim.move_to(at(-11.0, -80.0));
    rim.line_to(at(-4.0, -52.0));
    rim.line_to(at(2.0, -66.0));
    rim.move_to(at(14.0, -78.0));
    rim.line_to(at(4.0, -40.0));
    c.stroke(
        &rim.into(),
        &Stroke::new(1.4),
        &solid(with_alpha(MOON, 0.55)),
    );
    // His cigarette, and the smoke curling up from it.
    c.stroke_with(Line::new(at(-15.0, -88.0), at(-31.0, -84.0)), 2.2, MOON);
    let mut smoke = BezPath::new();
    smoke.move_to(at(-33.0, -87.0));
    smoke.curve_to(at(-46.0, -108.0), at(-22.0, -122.0), at(-44.0, -142.0));
    smoke.curve_to(at(-64.0, -160.0), at(-34.0, -176.0), at(-54.0, -200.0));
    c.stroke(
        &smoke.into(),
        &round_stroke(1.6),
        &solid(with_alpha(MOON, 0.4)),
    );
    c.fill_with(Circle::new(at(-32.0, -84.0), 2.0), rgb(0xff, 0xa8, 0x48));
}

/// A street lamp and the cone of its light, in the name column.
fn street_lamp(c: &mut DisplayList, _: &Theme, area: Rect) {
    let x = area.x0 + area.width() * 0.68;
    let y = area.y0 + 12.0;
    let mut cone = BezPath::new();
    cone.move_to(pt(x - 18.0, y + 6.0));
    cone.line_to(pt(x - 8.0, y + 6.0));
    cone.line_to(pt(x + 6.0, area.y1));
    cone.line_to(pt(x - 50.0, area.y1));
    cone.close_path();
    c.fill_with(
        cone,
        vgrad(y, area.y1, with_alpha(MOON, 0.34), with_alpha(MOON, 0.03)),
    );
    let mut post = BezPath::new();
    post.move_to(pt(x, area.y1));
    post.line_to(pt(x, y));
    post.quad_to(pt(x, y - 8.0), pt(x - 13.0, y - 4.0));
    c.stroke(&post.into(), &round_stroke(2.4), &solid(Color::BLACK));
    let mut lantern = BezPath::new();
    lantern.move_to(pt(x - 19.0, y + 6.0));
    lantern.line_to(pt(x - 16.0, y - 4.0));
    lantern.line_to(pt(x - 10.0, y - 4.0));
    lantern.line_to(pt(x - 7.0, y + 6.0));
    lantern.close_path();
    c.fill_with(lantern, MOON);
}

/// The name with a long hard shadow, as on a poster.
fn hard_shadow_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(2.4, 1.8);
    under.color = Color::BLACK;
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A widely spaced title between two fine rules.
fn noir_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(600)
        .spacing(2.4)
        .fit(r.width()),
    );
    for (dy, alpha) in [(9.6, 0.6), (11.6, 0.25)] {
        c.stroke_with(
            Line::new(pt(r.x0, r.y0 + dy), pt(r.x1, r.y0 + dy)),
            0.8,
            with_alpha(MOON, alpha),
        );
    }
}

/// A matte black knob with one ivory line.
fn ivory_line_knob(
    c: &mut DisplayList,
    t: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    if let Some(arc) = value_arc(center, 16.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(1.4), &solid(accent));
    }
    let mut ends = BezPath::new();
    for k in [0.0, 0.5, 1.0] {
        ends.move_to(on(center, 15.0, k));
        ends.line_to(on(center, 19.4, k));
    }
    c.stroke(&ends.into(), &Stroke::new(1.0), &solid(t.text_muted));
    // A long shadow thrown down and to the right.
    c.fill_with(
        Circle::new(center + Vec2::new(3.4, 3.8), 13.0),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(center, 13.0),
        vgrad(center.y - 13.0, center.y + 13.0, t.knob_top, t.knob_bottom),
    );
    c.stroke(
        &arc_path(center, 12.4, 0.95 * std::f64::consts::PI, 1.7).into(),
        &Stroke::new(1.2),
        &solid(with_alpha(accent, 0.75)),
    );
    c.stroke(
        &Line::new(center, on(center, 12.4, n)).into(),
        &Stroke::new(2.2),
        &solid(accent),
    );
}

/// A black glass window with a pale edge and a glancing reflection at one corner.
fn black_glass(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.2), 1.5),
        1.0,
        with_alpha(MOON, 0.55),
    );
    let mut flash = BezPath::new();
    flash.move_to(pt(r.x1 - 16.0, r.y0 + 1.5));
    flash.line_to(pt(r.x1 - 2.0, r.y0 + 1.5));
    flash.line_to(pt(r.x1 - 2.0, r.y0 + 9.0));
    c.stroke(
        &flash.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(MOON, 0.35)),
    );
}
