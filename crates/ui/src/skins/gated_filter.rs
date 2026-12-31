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

// Hardware: black steel with the works of a sliding gate, its edges stencilled red.

/// The red of the stencilled edges.
const STENCIL: Color = rgb(0xff, 0x52, 0x38);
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
        surface: Surface::Custom(sluice_gate),
        picture: Some(shutter_plates),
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
    Look::new(t, STENCIL, style)
}

/// Slanted red bars painted over `band`: the stencil along a moving edge.
fn stencil(c: &mut DisplayList, band: Rect) {
    let h = band.height();
    let mut bars = BezPath::new();
    let mut x = band.x0 - h;
    while x < band.x1 {
        bars.move_to(pt(x, band.y1));
        bars.line_to(pt(x + h, band.y0));
        bars.line_to(pt(x + h + 8.0, band.y0));
        bars.line_to(pt(x + 8.0, band.y1));
        bars.close_path();
        x += 17.0;
    }
    c.push_clip(&band.into());
    c.fill_with(band, Color::BLACK);
    c.fill_with(bars, STENCIL);
    c.pop_clip();
}

/// Adds a hexagonal bolt head at `p`.
fn bolt(path: &mut BezPath, p: Point, size: f64) {
    for i in 0..6u32 {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_3 + 0.3;
        let q = p + Vec2::new(a.cos(), a.sin()) * size;
        if i == 0 {
            path.move_to(q);
        } else {
            path.line_to(q);
        }
    }
    path.close_path();
}

/// Brushed black steel; at the free end a heavy gate half lowered in its guides.
fn sluice_gate(c: &mut DisplayList, _: &Theme, r: Rect) {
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
    let h = r.height();
    let steel = |y0: f64, y1: f64| vgrad(y0, y1, rgb(0x6a, 0x6e, 0x76), rgb(0x24, 0x26, 0x2c));
    if h < 60.0 {
        // Folded: a row of shutter plates, each lapping the next.
        for i in 0..9u32 {
            let x = r.x1 - 420.0 + 45.0 * f64::from(i);
            let mut plate = BezPath::new();
            plate.move_to(pt(x + 12.0, 6.0));
            plate.line_to(pt(x + 52.0, 6.0));
            plate.line_to(pt(x + 40.0, h - 6.0));
            plate.line_to(pt(x, h - 6.0));
            plate.close_path();
            c.fill_with(plate.clone(), steel(6.0, h - 6.0));
            c.stroke_with(plate, 1.0, Color::BLACK);
            c.stroke_with(
                Line::new(pt(x + 2.0, h - 7.5), pt(x + 40.0, h - 7.5)),
                2.6,
                STENCIL,
            );
        }
        return;
    }
    let x0 = r.x1 - 184.0;
    let x1 = r.x1 - 14.0;
    let (left, right) = (x0 + 20.0, x1 - 20.0);
    let cx = (x0 + x1) / 2.0;
    let sill = h - 24.0;
    // The dark way through, under the plate.
    c.fill_with(
        Rect::new(left, 46.0, right, sill),
        vgrad(46.0, sill, Color::BLACK, rgb(0x16, 0x10, 0x10)),
    );
    // The toothed stem that lifts the plate.
    let stem = Rect::new(cx - 6.0, 8.0, cx + 6.0, 60.0);
    c.fill_with(stem, rgb(0x8c, 0x90, 0x98));
    let mut teeth = BezPath::new();
    let mut y = stem.y0 + 3.0;
    while y < stem.y1 {
        teeth.move_to(pt(stem.x0, y));
        teeth.line_to(pt(cx + 1.0, y));
        y += 5.0;
    }
    c.stroke(&teeth.into(), &Stroke::new(2.0), &solid(Color::BLACK));
    // The plate, with its ribs.
    let plate = Rect::new(left - 4.0, 56.0, right + 4.0, h * 0.64);
    c.fill_with(
        Rect::new(plate.x0, plate.y1, plate.x1, plate.y1 + 9.0),
        with_alpha(Color::BLACK, 0.7),
    );
    c.fill_with(plate, steel(plate.y0, plate.y1));
    let mut ribs = BezPath::new();
    let mut lights = BezPath::new();
    for f in [0.22, 0.52] {
        let y = plate.y0 + plate.height() * f;
        ribs.extend(Rect::new(plate.x0, y, plate.x1, y + 9.0).path_elements(0.1));
        lights.move_to(pt(plate.x0, y + 0.5));
        lights.line_to(pt(plate.x1, y + 0.5));
    }
    c.fill_with(ribs, rgb(0x34, 0x37, 0x3e));
    c.stroke(
        &lights.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::WHITE, 0.4)),
    );
    stencil(c, Rect::new(plate.x0, plate.y1 - 16.0, plate.x1, plate.y1));
    // The sill it closes on.
    stencil(c, Rect::new(left, sill, right, sill + 12.0));
    // The guides and the beam over them, bolted.
    let mut frame = BezPath::new();
    for part in [
        Rect::new(x0, 14.0, left, h - 10.0),
        Rect::new(right, 14.0, x1, h - 10.0),
        Rect::new(x0 - 6.0, 24.0, x1 + 6.0, 46.0),
    ] {
        frame.extend(RoundedRect::from_rect(part, 2.0).path_elements(0.1));
    }
    c.fill(&frame.clone().into(), &solid(rgb(0x3e, 0x41, 0x49)));
    c.stroke(
        &frame.into(),
        &Stroke::new(1.2),
        &solid(rgb(0x8c, 0x90, 0x98)),
    );
    let mut bolts = BezPath::new();
    for x in [x0 + 10.0, x1 - 10.0] {
        let mut y = 62.0;
        while y < h - 16.0 {
            bolt(&mut bolts, pt(x, y), 5.0);
            y += 32.0;
        }
    }
    for x in [x0 + 10.0, x0 + 46.0, x1 - 46.0, x1 - 10.0] {
        bolt(&mut bolts, pt(x, 35.0), 5.6);
    }
    c.fill(&bolts.clone().into(), &solid(rgb(0xb4, 0xb8, 0xc0)));
    c.stroke(&bolts.into(), &Stroke::new(1.0), &solid(Color::BLACK));
    // The collar the stem runs through.
    let collar = RoundedRect::new(cx - 13.0, 24.0, cx + 13.0, 46.0, 3.0);
    c.fill_with(collar, rgb(0x6a, 0x6e, 0x76));
    c.stroke_with(collar, 1.2, Color::BLACK);
}

/// In the name column: three shutter plates lapping one another, their edges stencilled.
fn shutter_plates(c: &mut DisplayList, _: &Theme, area: Rect) {
    let step = area.height() / 3.0;
    for i in 0..3u32 {
        let y = area.y0 + step * f64::from(i);
        let plate = Rect::new(area.x0 + 6.0, y + 2.0, area.x1 - 6.0, y + step + 3.0);
        c.fill_with(
            plate,
            vgrad(
                plate.y0,
                plate.y1,
                rgb(0x5c, 0x60, 0x68),
                rgb(0x1e, 0x20, 0x26),
            ),
        );
        c.stroke_with(plate, 1.0, Color::BLACK);
        stencil(c, Rect::new(plate.x0, plate.y1 - 6.0, plate.x1, plate.y1));
    }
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
        STENCIL,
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
