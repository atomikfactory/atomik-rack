//! The skins of the Dynamic EQ: Hardware, Loom and Reef.

use super::eq::{across, on, polygon, shadowed, title, value_arc};
use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.dynamic-eq";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Loom => Some(loom()),
        SkinId::Reef => Some(reef()),
        _ => None,
    }
}

/// The colour of each of the five bands.
const BANDS: [Color; 5] = [
    rgb(0xe8, 0x60, 0x4c),
    rgb(0xe8, 0xc8, 0x38),
    rgb(0x5c, 0xc4, 0x50),
    rgb(0x38, 0xc4, 0xc0),
    rgb(0x60, 0x94, 0xe8),
];
/// The line of the first row of knobs, and how far apart the rows are.
const FIRST_ROW: f64 = 249.0;
const ROW: f64 = 73.0;

// ---- Hardware: gunmetal, one colour per band ----

/// Machined gunmetal: a colour for each band on its knobs and its plate, and a spring for each
/// down the name column.
fn hardware() -> Look {
    let top = rgb(0x44, 0x4a, 0x50);
    let mut t = skin_base(
        top,
        rgb(0x2a, 0x2e, 0x34),
        rgb(0xf2, 0xf4, 0xf6),
        rgb(0xd4, 0xd9, 0xde),
        rgb(0x16, 0x18, 0x1c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.warning = rgb(0xff, 0xdc, 0x8c);
    t.section_line = rgb(0xd4, 0xd9, 0xde).with_alpha(0.45);
    t.lcd = rgb(0x0c, 0x0f, 0x12);
    t.button = rgb(0x1a, 0x1d, 0x22);
    t.knob_top = rgb(0x70, 0x78, 0x80);
    t.knob_bottom = rgb(0x22, 0x26, 0x2c);
    t.knob_track = rgb(0x10, 0x12, 0x15);
    let mut style = PanelStyle {
        ears: Ears::Custom(milled_ear),
        surface: Surface::Custom(band_plates),
        picture: Some(springs),
        knobs: Knobs::Custom(machined_knob),
        windows: Windows::Custom(chamfer),
        button: Some(steel_key),
        lcd_text: rgb(0xd4, 0xf0, 0xff),
        lcd_muted: rgb(0x8c, 0xa0, 0xb0),
        button_text: rgb(0xf0, 0xf4, 0xf8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xe8, 0xf4, 0xff);
    style.display.series[1] = rgb(0xff, 0xa8, 0x50);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x8c, 0xd4, 0xf8), style)
}

/// A screw ringed in its colour at the right end of each band's row, and tool marks on the metal.
fn band_plates(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut marks = BezPath::new();
    let mut y = r.y0 + 2.0;
    let mut i = 0u32;
    while y < r.y1 {
        let x = r.x0 + f64::from(i.wrapping_mul(83) % 101) / 101.0 * r.width() * 0.7;
        marks.move_to(pt(x, y));
        marks.line_to(pt(x + r.width() * 0.3, y));
        y += 4.0;
        i += 1;
    }
    c.stroke(
        &marks.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(Color::WHITE, 0.07)),
    );
    for (i, ink) in BANDS.into_iter().enumerate() {
        let y = r.y0 + FIRST_ROW + ROW * i as f64;
        screw(c, pt(712.0, y), 6.5);
        c.stroke_with(Circle::new(pt(712.0, y), 9.5), 2.4, ink);
        c.fill_with(
            Rect::new(104.0, y - 33.0, 700.0, y + 33.0),
            with_alpha(ink, 0.035),
        );
    }
}

fn screw(c: &mut DisplayList, at: Point, radius: f64) {
    c.fill_with(
        Circle::new(at, radius),
        vgrad(
            at.y - radius,
            at.y + radius,
            rgb(0xb0, 0xb6, 0xbc),
            rgb(0x40, 0x44, 0x4a),
        ),
    );
    let d = Vec2::new(radius * 0.6, -radius * 0.6);
    c.stroke_with(Line::new(at - d, at + d), 1.0, rgb(0x14, 0x16, 0x1a));
}

fn milled_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [rgb(0x5c, 0x62, 0x6a), t.ear, rgb(0x34, 0x38, 0x3e)],
        ),
    );
    // Cooling fins.
    let mut fins = BezPath::new();
    let mut lit = BezPath::new();
    let mut y = r.y0 + 40.0;
    while y < r.y1 - 40.0 {
        fins.move_to(pt(r.x0 + 2.0, y));
        fins.line_to(pt(r.x1 - 2.0, y));
        lit.move_to(pt(r.x0 + 2.0, y + 1.6));
        lit.line_to(pt(r.x1 - 2.0, y + 1.6));
        y += 9.0;
    }
    c.stroke(
        &fins.into(),
        &Stroke::new(2.0),
        &solid(with_alpha(Color::BLACK, 0.55)),
    );
    c.stroke(
        &lit.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.14)),
    );
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.0,
        with_alpha(Color::WHITE, 0.2),
    );
}

/// Five compression springs between steel plates, one for each band at the height of its row:
/// wide coils for the low bands, tight ones for the high.
fn springs(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (x0, x1) = (area.x0 + 8.0, area.x1 - 8.0);
    let cx = area.center().x;
    // The pressure head above: a piston in its sleeve.
    let head = area.y0 + 6.0;
    let steel = |a: f64, b: f64| {
        across(
            a,
            b,
            [
                rgb(0x34, 0x3a, 0x40),
                rgb(0xd8, 0xde, 0xe4),
                rgb(0x28, 0x2c, 0x32),
            ],
        )
    };
    c.fill_with(
        Rect::new(cx - 8.0, head, cx + 8.0, head + 62.0),
        steel(cx - 8.0, cx + 8.0),
    );
    c.fill_with(
        RoundedRect::new(cx - 22.0, head + 44.0, cx + 22.0, head + 108.0, 4.0),
        steel(cx - 22.0, cx + 22.0),
    );
    for y in [head + 54.0, head + 62.0, head + 98.0] {
        c.stroke_with(
            Line::new(pt(cx - 22.0, y), pt(cx + 22.0, y)),
            2.0,
            with_alpha(Color::BLACK, 0.5),
        );
    }
    screw(c, pt(cx, head + 80.0), 7.0);
    // The posts that hold the spring plates.
    for x in [x0, x1] {
        c.stroke(
            &Line::new(pt(x, area.y0 + 118.0), pt(x, area.y1 - 24.0)).into(),
            &round_stroke(5.0),
            &solid(rgb(0x14, 0x16, 0x1a)),
        );
    }
    for (i, ink) in BANDS.into_iter().enumerate() {
        let y = area.y0 + (FIRST_ROW - 96.0) + ROW * i as f64;
        let coils = 4 + i;
        let pitch = (x1 - x0 - 8.0) / coils as f64;
        let tall = 21.0 - i as f64 * 1.6;
        let (mut back, mut front) = (BezPath::new(), BezPath::new());
        for k in 0..coils {
            let x = x0 + 4.0 + pitch * k as f64;
            back.move_to(pt(x + pitch * 0.5, y + tall));
            back.quad_to(pt(x + pitch * 0.95, y), pt(x + pitch, y - tall));
            front.move_to(pt(x, y - tall));
            front.quad_to(pt(x + pitch * 0.45, y), pt(x + pitch * 0.5, y + tall));
        }
        c.stroke(
            &back.into(),
            &round_stroke(2.6),
            &solid(mix(ink, Color::BLACK, 0.3)),
        );
        let front: crate::canvas::Geom = front.into();
        c.stroke(
            &front,
            &round_stroke(5.6),
            &solid(with_alpha(Color::BLACK, 0.5)),
        );
        c.stroke(&front, &round_stroke(4.0), &solid(ink));
        c.stroke(
            &front,
            &round_stroke(1.0),
            &solid(with_alpha(Color::WHITE, 0.55)),
        );
        for x in [x0 + 2.0, x1 - 2.0] {
            c.fill_with(
                RoundedRect::new(x - 3.0, y - tall - 4.0, x + 3.0, y + tall + 4.0, 2.0),
                steel(x - 3.0, x + 3.0),
            );
        }
    }
    // The base it all stands on.
    let base = Rect::new(area.x0 + 3.0, area.y1 - 24.0, area.x1 - 3.0, area.y1 - 6.0);
    c.fill_with(RoundedRect::from_rect(base, 3.0), steel(base.x0, base.x1));
    screw(c, pt(base.x0 + 9.0, base.center().y), 3.6);
    screw(c, pt(base.x1 - 9.0, base.center().y), 3.6);
}

/// A collet knob turned from steel, its scale and cap in the colour of its band's row.
fn machined_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let row = ((at.y - FIRST_ROW) / ROW).round();
    let ink = if (0.0..5.0).contains(&row) {
        BANDS[row as usize]
    } else {
        accent
    };
    c.stroke(
        &arc_path(at, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(3.0),
        &solid(t.knob_track),
    );
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.0), &solid(ink));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.6), 13.0),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(at, 12.8),
        vgrad(at.y - 12.8, at.y + 12.8, t.knob_top, t.knob_bottom),
    );
    let mut knurl = BezPath::new();
    for i in 0..20u32 {
        let a = f64::from(i) * std::f64::consts::PI / 10.0;
        let d = Vec2::new(a.cos(), a.sin());
        knurl.move_to(at + d * 10.4);
        knurl.line_to(at + d * 12.8);
    }
    c.stroke(
        &knurl.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.55)),
    );
    c.fill_with(
        Circle::new(at, 8.6),
        vgrad(
            at.y - 8.6,
            at.y + 8.6,
            rgb(0xd0, 0xd6, 0xdc),
            rgb(0x62, 0x6a, 0x72),
        ),
    );
    c.stroke_with(Circle::new(at, 8.6), 1.4, ink);
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 7.4, n)).into(),
        &round_stroke(2.2),
        &solid(rgb(0x0c, 0x0e, 0x12)),
    );
    c.stroke(
        &Line::new(on(at, 9.6, n), on(at, 12.6, n)).into(),
        &round_stroke(2.2),
        &solid(Color::WHITE),
    );
}

fn steel_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let cut = (r.height() * 0.25).min(5.0);
    let shape = polygon(&[
        pt(r.x0 + cut, r.y0),
        pt(r.x1 - cut, r.y0),
        pt(r.x1, r.y0 + cut),
        pt(r.x1, r.y1 - cut),
        pt(r.x1 - cut, r.y1),
        pt(r.x0 + cut, r.y1),
        pt(r.x0, r.y1 - cut),
        pt(r.x0, r.y0 + cut),
    ]);
    c.fill_with(shape.clone(), t.button);
    c.stroke_with(shape, 1.0, rgb(0x90, 0x98, 0xa0));
}

/// A window with a chamfered steel edge.
fn chamfer(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.4), 2.0),
        2.2,
        vgrad(r.y0, r.y1, rgb(0x0c, 0x0e, 0x10), rgb(0x9c, 0xa4, 0xac)),
    );
}

// ---- Loom ----

/// The dyed yarns.
const MADDER: Color = rgb(0xa8, 0x2c, 0x34);
const WELD: Color = rgb(0xd0, 0x92, 0x1c);
const WOAD: Color = rgb(0x28, 0x4c, 0x7c);
const MOSS: Color = rgb(0x4c, 0x70, 0x38);
const PLUM: Color = rgb(0x6c, 0x14, 0x46);
const BEECH: Color = rgb(0x8c, 0x5c, 0x30);

/// Undyed linen with a loom at work down the name column.
fn loom() -> Look {
    let top = rgb(0xea, 0xde, 0xc8);
    let mut t = skin_base(
        top,
        rgb(0xda, 0xca, 0xae),
        rgb(0x2a, 0x12, 0x20),
        rgb(0x3c, 0x22, 0x26),
        rgb(0x6c, 0x44, 0x22),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = PLUM.with_alpha(0.7);
    t.lcd = rgb(0x17, 0x14, 0x32);
    t.button = rgb(0x4a, 0x1c, 0x34);
    t.knob_track = rgb(0x4c, 0x32, 0x20);
    t.led_off = rgb(0x8c, 0x50, 0x3c);
    t.screw_light = rgb(0xf0, 0xd8, 0xa8);
    t.screw_dark = rgb(0x70, 0x50, 0x2c);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(spool_ear),
        surface: Surface::Custom(linen),
        picture: Some(frame_loom),
        lettering: Lettering::Custom {
            caption: PLUM,
            name: yarn_name,
            section: stitched_title,
        },
        knobs: Knobs::Custom(bobbin_knob),
        windows: Windows::Custom(stitched_window),
        button: Some(woven_key),
        lcd_text: rgb(0xfc, 0xe4, 0xb0),
        lcd_muted: rgb(0xb4, 0xa8, 0xdc),
        button_text: rgb(0xfa, 0xee, 0xd8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xfc, 0xe4, 0xb0);
    style.display.series[1] = rgb(0xff, 0x8c, 0x8c);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, MADDER, style)
}

/// The weave of the cloth, and a selvedge of coloured threads along the foot.
fn linen(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut warp, mut weft) = (BezPath::new(), BezPath::new());
    let mut x = r.x0 + 1.0;
    while x < r.x1 {
        warp.move_to(pt(x, r.y0));
        warp.line_to(pt(x, r.y1));
        x += 4.0;
    }
    let mut y = r.y0 + 1.0;
    while y < r.y1 {
        weft.move_to(pt(r.x0, y));
        weft.line_to(pt(r.x1, y));
        y += 4.0;
    }
    c.stroke(
        &warp.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.22)),
    );
    c.stroke(
        &weft.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(BEECH, 0.1)),
    );
    // A folded strip has room for the weave alone.
    if r.height() < 60.0 {
        return;
    }
    for (i, ink) in [MADDER, WELD, MOSS, WOAD, PLUM].into_iter().enumerate() {
        let y = r.y1 - 36.0 + i as f64 * 6.0;
        c.fill_with(Rect::new(200.0, y, r.x1, y + 3.6), with_alpha(ink, 0.8));
        let mut twist = BezPath::new();
        let mut x = 202.0;
        while x < r.x1 - 4.0 {
            twist.move_to(pt(x, y + 3.6));
            twist.line_to(pt(x + 3.0, y));
            x += 6.0;
        }
        c.stroke(
            &twist.into(),
            &Stroke::new(0.8),
            &solid(with_alpha(top_light(), 0.6)),
        );
    }
}

/// The colour of the light on a thread.
fn top_light() -> Color {
    rgb(0xff, 0xf6, 0xe0)
}

/// A wooden frame with its warp strung, a band of pattern woven at the foot, the shuttle above it
/// and hanging yarns.
fn frame_loom(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let y = |f: f64| area.y0 + h * f;
    let (x0, x1) = (area.x0 + 7.0, area.x1 - 7.0);
    let wood = |a: f64, b: f64| vgrad(a, b, rgb(0xb8, 0x84, 0x4c), rgb(0x6c, 0x44, 0x20));
    for x in [area.x0 + 2.0, area.x1 - 8.0] {
        c.fill_with(
            Rect::new(x, y(0.0), x + 6.0, y(1.0)),
            across(
                x,
                x + 6.0,
                [
                    rgb(0x8c, 0x5c, 0x30),
                    rgb(0xc4, 0x94, 0x5c),
                    rgb(0x5c, 0x38, 0x18),
                ],
            ),
        );
    }
    // The warp.
    let mut warp = BezPath::new();
    let n = 17u32;
    for i in 0..n {
        let x = x0 + 4.0 + f64::from(i) * (x1 - x0 - 8.0) / f64::from(n - 1);
        warp.move_to(pt(x, y(0.04)));
        warp.line_to(pt(x, y(0.9)));
    }
    c.stroke(
        &warp.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(BEECH, 0.8)),
    );
    // The cloth woven so far, from the foot upwards: stripes, then a row of diamonds.
    let mut top = y(0.9);
    let stripes = [
        (MADDER, 0.05),
        (WELD, 0.02),
        (WOAD, 0.085),
        (WELD, 0.02),
        (MOSS, 0.045),
        (PLUM, 0.1),
        (WELD, 0.02),
        (MADDER, 0.06),
    ];
    for (ink, tall) in stripes {
        let next = top - h * tall;
        c.fill_with(Rect::new(x0, next, x1, top), ink);
        let mut picks = BezPath::new();
        let mut yy = next + 2.0;
        let mut odd = 0.0;
        while yy < top {
            let mut x = x0 + odd;
            while x < x1 - 3.0 {
                picks.move_to(pt(x, yy));
                picks.line_to(pt(x + 3.0, yy));
                x += 7.5;
            }
            odd = 3.75 - odd;
            yy += 3.0;
        }
        c.stroke(
            &picks.into(),
            &Stroke::new(1.0),
            &solid(with_alpha(top_light(), 0.28)),
        );
        if tall > 0.07 {
            let mid = (next + top) / 2.0;
            let half = (top - next) * 0.34;
            for i in 0..3u32 {
                let cx = x0 + (x1 - x0) * (f64::from(i) + 0.5) / 3.0;
                for (k, fill) in [(1.0, top_light()), (0.55, WELD)] {
                    c.fill_with(
                        polygon(&[
                            pt(cx, mid - half * k),
                            pt(cx + half * 0.6 * k, mid),
                            pt(cx, mid + half * k),
                            pt(cx - half * 0.6 * k, mid),
                        ]),
                        fill,
                    );
                }
            }
        }
        top = next;
    }
    // The beater above the cloth.
    let beat = top - h * 0.09;
    c.fill_with(
        Rect::new(area.x0, beat, area.x1, beat + 9.0),
        wood(beat, beat + 9.0),
    );
    // The shuttle with a thread trailing to the cloth.
    let sy = beat - h * 0.075;
    let cx = area.center().x + 4.0;
    let mut thread = BezPath::new();
    thread.move_to(pt(cx, sy));
    thread.curve_to(
        pt(cx - 40.0, sy + 6.0),
        pt(x0, top - 20.0),
        pt(x0 + 3.0, top),
    );
    c.stroke(&thread.into(), &round_stroke(1.6), &solid(MADDER));
    let mut shuttle = BezPath::new();
    shuttle.move_to(pt(cx - 30.0, sy));
    shuttle.quad_to(pt(cx, sy - 16.0), pt(cx + 30.0, sy));
    shuttle.quad_to(pt(cx, sy + 16.0), pt(cx - 30.0, sy));
    c.fill_with(shuttle.clone(), wood(sy - 8.0, sy + 8.0));
    c.stroke_with(shuttle, 1.0, rgb(0x4c, 0x2c, 0x10));
    let well = RoundedRect::new(cx - 13.0, sy - 4.5, cx + 13.0, sy + 4.5, 4.0);
    c.fill_with(well, MADDER);
    let mut wound = BezPath::new();
    for i in 0..7u32 {
        let x = cx - 9.0 + f64::from(i) * 3.0;
        wound.move_to(pt(x, sy - 4.0));
        wound.line_to(pt(x + 1.5, sy + 4.0));
    }
    c.stroke(
        &wound.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(top_light(), 0.5)),
    );
    // The beams at head and foot, and the fringe under the foot.
    for (a, b) in [(y(0.015), y(0.015) + 11.0), (y(0.9), y(0.9) + 10.0)] {
        c.fill_with(RoundedRect::new(area.x0, a, area.x1, b, 3.0), wood(a, b));
    }
    let mut fringe = BezPath::new();
    let foot = y(0.9) + 10.0;
    for i in 0..15u32 {
        let x = x0 + 3.0 + f64::from(i) * (w - 22.0) / 14.0;
        let lean = f64::from(i % 3) * 2.0 - 2.0;
        fringe.move_to(pt(x, foot));
        fringe.quad_to(pt(x - lean, foot + h * 0.03), pt(x + lean, y(0.995)));
    }
    c.stroke(&fringe.into(), &round_stroke(1.4), &solid(MADDER));
}

/// A wooden bar wound with coloured yarn.
fn spool_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [rgb(0x9c, 0x6c, 0x3c), t.ear, rgb(0x44, 0x28, 0x10)],
        ),
    );
    let yarns = [MADDER, WOAD, WELD, MOSS, PLUM];
    let mut y = r.y0 + 46.0;
    let mut k = 0usize;
    while y + 36.0 < r.y1 - 20.0 {
        let spool = Rect::new(r.x0, y, r.x1, y + 34.0);
        c.fill_with(spool, yarns[k % 5]);
        let mut turns = BezPath::new();
        let mut yy = y + 3.0;
        while yy < spool.y1 {
            turns.move_to(pt(r.x0, yy + 1.5));
            turns.line_to(pt(r.x1, yy - 1.5));
            yy += 4.0;
        }
        c.stroke(
            &turns.into(),
            &Stroke::new(1.0),
            &solid(with_alpha(Color::BLACK, 0.3)),
        );
        y += 74.0;
        k += 1;
    }
}

fn yarn_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xc8, 0xa0, 0x74), Vec2::new(1.2, 1.2));
}

/// A title over a running stitch.
fn stitched_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, PLUM);
    let y = s.rect.y0 + 10.0;
    let mut stitches = BezPath::new();
    let mut x = s.rect.x0 + 1.0;
    while x < s.rect.x1 - 5.0 {
        stitches.move_to(pt(x, y));
        stitches.line_to(pt(x + 5.0, y));
        x += 8.5;
    }
    c.stroke(&stitches.into(), &round_stroke(1.5), &solid(MADDER));
}

/// The end of a bobbin: a wooden flange, the yarn wound up to the value, a wooden hub.
fn bobbin_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let row = ((at.y - FIRST_ROW) / ROW).round();
    let yarn = if (0.0..5.0).contains(&row) {
        [MADDER, WELD, MOSS, WOAD, PLUM][row as usize]
    } else {
        accent
    };
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 2.4), 16.0),
        with_alpha(rgb(0x3c, 0x20, 0x10), 0.3),
    );
    c.fill_with(
        Circle::new(at, 16.2),
        vgrad(
            at.y - 16.0,
            at.y + 16.0,
            rgb(0xc8, 0x98, 0x60),
            rgb(0x74, 0x48, 0x22),
        ),
    );
    c.stroke(
        &arc_path(at, 12.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(5.0),
        &solid(t.knob_track),
    );
    if let Some(arc) = value_arc(at, 12.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(5.0), &solid(yarn));
    }
    c.stroke_with(Circle::new(at, 11.4), 0.6, with_alpha(top_light(), 0.45));
    c.stroke_with(Circle::new(at, 13.8), 0.6, with_alpha(top_light(), 0.45));
    c.fill_with(
        Circle::new(at, 9.6),
        vgrad(
            at.y - 9.6,
            at.y + 9.6,
            rgb(0xf0, 0xcc, 0x94),
            rgb(0xac, 0x7c, 0x48),
        ),
    );
    c.stroke_with(Circle::new(at, 5.0), 0.8, with_alpha(BEECH, 0.7));
    c.stroke(
        &Line::new(at, on(at, 15.0, n)).into(),
        &round_stroke(2.6),
        &solid(rgb(0x2a, 0x12, 0x08)),
    );
    c.fill_with(Circle::new(at, 2.4), rgb(0x2a, 0x12, 0x08));
}

/// A wooden frame with stitches round it.
fn stitched_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 2.0, BEECH);
    let out = r.inflate(3.0, 3.0);
    let mut stitches = BezPath::new();
    let mut x = out.x0 + 4.0;
    while x < out.x1 - 6.0 {
        for y in [out.y0, out.y1] {
            stitches.move_to(pt(x, y));
            stitches.line_to(pt(x + 4.0, y));
        }
        x += 8.0;
    }
    c.stroke(&stitches.into(), &round_stroke(1.1), &solid(MADDER));
}

fn woven_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.6), 1.0),
        0.8,
        with_alpha(WELD, 0.8),
    );
}

// ---- Reef ----

/// The living colours of the reef.
const CORAL: Color = rgb(0xff, 0x7c, 0x64);
const ROSE: Color = rgb(0xf0, 0x5c, 0x9c);
const SUNFISH: Color = rgb(0xff, 0xc8, 0x48);
const SEAFOAM: Color = rgb(0x8c, 0xf0, 0xd0);
const VIOLA: Color = rgb(0xa0, 0x7c, 0xe8);
const SAND: Color = rgb(0xd8, 0xbc, 0x84);

/// Shallow teal water over a reef.
fn reef() -> Look {
    let top = rgb(0x06, 0x48, 0x54);
    let mut t = skin_base(
        top,
        rgb(0x03, 0x2c, 0x3a),
        rgb(0xf4, 0xfe, 0xfc),
        rgb(0xd0, 0xf0, 0xea),
        rgb(0x04, 0x22, 0x2c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.warning = rgb(0xff, 0xdc, 0x8c);
    t.section_line = CORAL.with_alpha(0.85);
    t.screw_light = rgb(0xfc, 0xe4, 0xd0);
    t.screw_dark = rgb(0x8c, 0x5c, 0x54);
    t.lcd = rgb(0x02, 0x16, 0x20);
    t.button = rgb(0x04, 0x30, 0x3c);
    t.knob_top = rgb(0xff, 0xf0, 0xe4);
    t.knob_bottom = rgb(0xd0, 0xa8, 0xb4);
    t.knob_track = rgb(0x02, 0x18, 0x22);
    t.led_off = rgb(0x6c, 0x44, 0x48);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(sand_ear),
        surface: Surface::Custom(caustics),
        picture: Some(coral_wall),
        lettering: Lettering::Custom {
            caption: SEAFOAM,
            name: coral_name,
            section: wave_title,
        },
        knobs: Knobs::Custom(shell_knob),
        windows: Windows::Custom(aqua_window),
        button: Some(pebble_key),
        lcd_text: rgb(0xb4, 0xfc, 0xe8),
        lcd_muted: rgb(0x6c, 0xc4, 0xc8),
        button_text: rgb(0xf0, 0xfe, 0xfa),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = SEAFOAM;
    style.display.series[1] = rgb(0xff, 0x9c, 0x80);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0xff, 0x9c, 0x84), style)
}

/// The net of light the surface throws, and bubbles rising up the right edge.
fn caustics(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut net = BezPath::new();
    let mut y = r.y0 + 10.0;
    let mut row = 0u32;
    while y < r.y1 {
        let mut x = r.x0 + if row.is_multiple_of(2) { 0.0 } else { 26.0 };
        net.move_to(pt(x, y));
        while x < r.x1 {
            net.quad_to(pt(x + 13.0, y - 9.0), pt(x + 26.0, y));
            net.quad_to(pt(x + 39.0, y + 9.0), pt(x + 52.0, y));
            x += 52.0;
        }
        y += 24.0;
        row += 1;
    }
    c.stroke(
        &net.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(SEAFOAM, 0.055)),
    );
    for (i, fy) in [0.96, 0.91, 0.87, 0.8, 0.71, 0.6, 0.52, 0.4]
        .into_iter()
        .enumerate()
    {
        let x = 718.0 + [0.0, 9.0, -4.0, 6.0][i % 4];
        let radius = 2.0 + (i % 3) as f64 * 1.4;
        c.stroke_with(
            Circle::new(pt(x, r.y0 + r.height() * fy), radius),
            0.9,
            with_alpha(Color::WHITE, 0.4),
        );
    }
}

/// A branching coral from `foot`, `tall` high.
fn branches(c: &mut DisplayList, foot: Point, tall: f64, ink: Color) {
    let at = |x: f64, y: f64| foot + Vec2::new(x, -y) * tall;
    let mut thick = BezPath::new();
    let mut thin = BezPath::new();
    thick.move_to(at(0.0, 0.0));
    thick.quad_to(at(0.02, 0.3), at(-0.04, 0.52));
    thick.quad_to(at(-0.1, 0.72), at(-0.06, 0.98));
    thick.move_to(at(0.01, 0.22));
    thick.quad_to(at(0.2, 0.34), at(0.24, 0.56));
    thick.quad_to(at(0.27, 0.68), at(0.22, 0.82));
    thin.move_to(at(-0.04, 0.5));
    thin.quad_to(at(-0.22, 0.56), at(-0.27, 0.77));
    thin.move_to(at(-0.08, 0.74));
    thin.quad_to(at(0.06, 0.8), at(0.06, 0.92));
    thin.move_to(at(0.24, 0.55));
    thin.quad_to(at(0.34, 0.58), at(0.37, 0.7));
    thin.move_to(at(0.0, 0.14));
    thin.quad_to(at(-0.18, 0.2), at(-0.22, 0.38));
    c.stroke(
        &thick.into(),
        &round_stroke((tall * 0.085).max(3.0)),
        &solid(ink),
    );
    c.stroke(
        &thin.into(),
        &round_stroke((tall * 0.06).max(2.0)),
        &solid(ink),
    );
}

/// A small fish of length `long`, heading to the right when `way` is 1.
fn fish(c: &mut DisplayList, at: Point, long: f64, way: f64, body: Color, stripe: Color) {
    let k = long / 2.0;
    let p = |x: f64, y: f64| at + Vec2::new(x * way, y) * k;
    let mut shape = BezPath::new();
    shape.move_to(p(1.0, 0.0));
    shape.curve_to(p(0.5, -0.8), p(-0.3, -0.6), p(-0.6, -0.08));
    shape.line_to(p(-1.1, -0.55));
    shape.line_to(p(-1.1, 0.55));
    shape.line_to(p(-0.6, 0.08));
    shape.curve_to(p(-0.3, 0.6), p(0.5, 0.8), p(1.0, 0.0));
    c.fill_with(shape, body);
    let mut bands = BezPath::new();
    for x in [0.22, -0.2] {
        bands.move_to(p(x, -0.48));
        bands.quad_to(p(x + 0.14, 0.0), p(x, 0.48));
    }
    c.stroke(&bands.into(), &round_stroke(k * 0.17), &solid(stripe));
    c.fill_with(Circle::new(p(0.6, -0.12), k * 0.13), rgb(0x04, 0x14, 0x1c));
}

/// A reef climbing the column: sand, brain coral, a sea fan, branches, anemone and fish.
fn coral_wall(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |fx: f64, fy: f64| pt(area.x0 + w * fx, area.y0 + h * fy);
    // Light falling in shafts.
    for (fx, wide, alpha) in [(0.1, 12.0, 0.1), (0.55, 18.0, 0.08)] {
        let top = at(fx, 0.0);
        c.fill_with(
            polygon(&[
                top,
                top + Vec2::new(wide, 0.0),
                top + Vec2::new(wide + 26.0, h * 0.5),
                top + Vec2::new(16.0, h * 0.5),
            ]),
            vgrad(
                area.y0,
                area.y0 + h * 0.5,
                with_alpha(SEAFOAM, alpha),
                with_alpha(SEAFOAM, 0.0),
            ),
        );
    }
    // A school of fish going up.
    fish(c, at(0.64, 0.07), 22.0, 1.0, SUNFISH, rgb(0x14, 0x40, 0x50));
    fish(c, at(0.3, 0.13), 17.0, 1.0, SUNFISH, rgb(0x14, 0x40, 0x50));
    fish(c, at(0.55, 0.2), 14.0, 1.0, SUNFISH, rgb(0x14, 0x40, 0x50));
    fish(c, at(0.36, 0.32), 30.0, -1.0, CORAL, Color::WHITE);
    fish(c, at(0.7, 0.42), 20.0, -1.0, VIOLA, SEAFOAM);
    // The rock of the reef.
    let mut rock = BezPath::new();
    rock.move_to(at(0.0, 0.54));
    rock.quad_to(at(0.3, 0.55), at(0.24, 0.66));
    rock.quad_to(at(0.2, 0.76), at(0.5, 0.79));
    rock.quad_to(at(0.82, 0.82), at(0.78, 0.95));
    rock.line_to(at(1.0, 1.0));
    rock.line_to(at(0.0, 1.0));
    rock.close_path();
    c.fill_with(
        rock,
        vgrad(
            at(0.0, 0.54).y,
            area.y1,
            rgb(0x5c, 0x90, 0x88),
            rgb(0x24, 0x48, 0x54),
        ),
    );
    // A sea fan on the upper ledge.
    let hub = at(0.34, 0.58);
    let reach = (h * 0.1).min(50.0);
    let mut ribs = BezPath::new();
    for i in 0..11u32 {
        let a = std::f64::consts::PI * (1.08 + 0.84 * f64::from(i) / 10.0);
        let d = Vec2::new(a.cos() * 0.62, a.sin());
        ribs.move_to(hub);
        ribs.quad_to(hub + d * reach * 0.5 + Vec2::new(3.0, 0.0), hub + d * reach);
    }
    for k in [0.45, 0.68, 0.9] {
        for i in 0..11u32 {
            let a = std::f64::consts::PI * (1.08 + 0.84 * f64::from(i) / 10.0);
            let p = hub + Vec2::new(a.cos() * 0.62, a.sin()) * reach * k;
            if i == 0 {
                ribs.move_to(p);
            } else {
                ribs.line_to(p);
            }
        }
    }
    c.stroke(&ribs.into(), &round_stroke(1.3), &solid(ROSE));
    branches(c, at(0.2, 0.8), h * 0.19, CORAL);
    // A brain coral.
    let brain = at(0.68, 0.81);
    let big = w * 0.25;
    let mut dome = BezPath::new();
    dome.move_to(brain + Vec2::new(-big, 0.0));
    dome.curve_to(
        brain + Vec2::new(-big, -big * 1.3),
        brain + Vec2::new(big, -big * 1.3),
        brain + Vec2::new(big, 0.0),
    );
    dome.close_path();
    c.fill_with(dome, SUNFISH);
    let mut folds = BezPath::new();
    for (k, dy) in [(0.8, -0.18), (0.58, -0.42), (0.34, -0.66)] {
        let y = brain.y + big * dy;
        let mut x = brain.x - big * k;
        folds.move_to(pt(x, y));
        while x < brain.x + big * k - 4.0 {
            folds.quad_to(pt(x + 2.2, y - 3.4), pt(x + 4.4, y));
            folds.quad_to(pt(x + 6.6, y + 3.4), pt(x + 8.8, y));
            x += 8.8;
        }
    }
    c.stroke(
        &folds.into(),
        &round_stroke(1.2),
        &solid(rgb(0x9c, 0x64, 0x14)),
    );
    branches(c, at(0.8, 0.96), h * 0.12, VIOLA);
    // An anemone in the foreground.
    let root = at(0.32, 0.945);
    let mut arms = BezPath::new();
    for i in 0..9u32 {
        let dx = f64::from(i) * 5.0 - 20.0;
        let tip = root + Vec2::new(dx * 1.1, -24.0 + dx.abs() * 0.4);
        arms.move_to(root + Vec2::new(dx * 0.3, 0.0));
        arms.quad_to(root + Vec2::new(dx * 1.3, -10.0), tip);
    }
    c.stroke(&arms.into(), &round_stroke(3.0), &solid(SEAFOAM));
    c.fill_with(Ellipse::new(root, (11.0, 6.0), 0.0), ROSE);
    // Sand.
    let mut sand = BezPath::new();
    sand.move_to(at(0.0, 0.95));
    sand.quad_to(at(0.35, 0.93), at(0.6, 0.965));
    sand.quad_to(at(0.85, 0.99), at(1.0, 0.955));
    sand.line_to(at(1.0, 1.0));
    sand.line_to(at(0.0, 1.0));
    sand.close_path();
    c.fill_with(sand, SAND);
}

/// An ear of rippled sand.
fn sand_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let mut weed = BezPath::new();
    let cx = r.center().x;
    let way = if left { 1.0 } else { -1.0 };
    let mut y = r.y1;
    weed.move_to(pt(cx, y));
    while y > r.y1 * 0.3 {
        weed.quad_to(pt(cx + 7.0 * way, y - 17.0), pt(cx, y - 34.0));
        weed.quad_to(pt(cx - 7.0 * way, y - 51.0), pt(cx, y - 68.0));
        y -= 68.0;
    }
    c.stroke(
        &weed.into(),
        &round_stroke(3.0),
        &solid(with_alpha(SEAFOAM, 0.4)),
    );
    let mut dots = BezPath::new();
    for at in crate::skin_paint::scatter(Rect::new(r.x0, r.y1 - 90.0, r.x1, r.y1), 60, 9) {
        dots.move_to(at);
        dots.line_to(at + Vec2::new(0.2, 0.0));
    }
    c.stroke(&dots.into(), &round_stroke(2.0), &solid(SAND));
}

fn coral_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xc0, 0x40, 0x40), Vec2::new(1.3, 1.4));
}

/// A title over a wavy line of coral red.
fn wave_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.0;
    let mut wave = BezPath::new();
    let mut x = s.rect.x0;
    wave.move_to(pt(x, y));
    while x + 12.0 <= s.rect.x1 {
        wave.quad_to(pt(x + 3.0, y - 2.0), pt(x + 6.0, y));
        wave.quad_to(pt(x + 9.0, y + 2.0), pt(x + 12.0, y));
        x += 12.0;
    }
    c.stroke(&wave.into(), &round_stroke(1.2), &solid(CORAL));
}

/// A scallop shell in a ring that fills with coral.
fn shell_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.8),
        &solid(t.knob_track),
    );
    if let Some(arc) = value_arc(at, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.8), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 2.4), 13.0),
        with_alpha(Color::BLACK, 0.35),
    );
    let mut shell = BezPath::new();
    for i in 0..12u32 {
        let a = |k: f64| std::f64::consts::TAU * k / 12.0;
        let p = |k: f64, r: f64| at + Vec2::new(a(k).cos(), a(k).sin()) * r;
        let k = f64::from(i);
        if i == 0 {
            shell.move_to(p(k, 12.0));
        }
        shell.quad_to(p(k + 0.5, 14.6), p(k + 1.0, 12.0));
    }
    shell.close_path();
    c.fill_with(
        shell,
        vgrad(at.y - 13.0, at.y + 13.0, t.knob_top, t.knob_bottom),
    );
    let mut ribs = BezPath::new();
    let hinge = at + Vec2::new(0.0, 8.0);
    for i in 0..5u32 {
        let x = f64::from(i) * 4.6 - 9.2;
        ribs.move_to(hinge);
        ribs.line_to(at + Vec2::new(x, -6.0 + x.abs() * 0.35));
    }
    c.stroke(
        &ribs.into(),
        &round_stroke(0.8),
        &solid(with_alpha(rgb(0x8c, 0x44, 0x50), 0.55)),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 11.4, n)).into(),
        &round_stroke(2.6),
        &solid(rgb(0x4c, 0x10, 0x24)),
    );
    c.fill_with(Circle::new(at, 2.6), rgb(0x4c, 0x10, 0x24));
}

/// A rounded window in an aqua rim.
fn aqua_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 7.0), 1.4, SEAFOAM);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.0), 8.0),
        1.0,
        with_alpha(SEAFOAM, 0.3),
    );
}

fn pebble_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let pebble = RoundedRect::from_rect(r, r.height() / 2.0);
    c.fill_with(pebble, t.button);
    c.stroke_with(pebble, 1.0, CORAL);
}
