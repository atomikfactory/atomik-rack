//! The skins of the Vocoder: Hardware, Synthwave and Tin Robot.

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
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.vocoder";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::TinRobot => Some(tin_robot()),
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

// Hardware: graphite with a great microphone grille in a chrome frame, printed in mint.

/// The mint of the printing.
const MINT: Color = rgb(0x84, 0xf0, 0xbc);

fn hardware() -> Look {
    let top = rgb(0x3a, 0x3e, 0x44);
    let mut t = skin_base(
        top,
        rgb(0x22, 0x25, 0x29),
        rgb(0xf0, 0xf6, 0xf4),
        rgb(0xd0, 0xd8, 0xd6),
        rgb(0x16, 0x18, 0x1b),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    // A paler amber: the body is a mid tone.
    t.warning = rgb(0xff, 0xee, 0xb4);
    t.lcd = rgb(0x0a, 0x10, 0x0e);
    t.button = rgb(0x1c, 0x1f, 0x23);
    t.led_off = rgb(0x30, 0x58, 0x48);
    let style = PanelStyle {
        surface: Surface::Custom(microphone_grille),
        lettering: Lettering::Custom {
            caption: MINT,
            name: graphite_name,
            section: band_title,
        },
        knobs: Knobs::Custom(aluminium_cap),
        windows: Windows::Custom(mint_window),
        lcd_text: MINT,
        lcd_muted: rgb(0x70, 0xb0, 0x94),
        button_text: rgb(0xf0, 0xf6, 0xf4),
        ..crate::skin::gear_style()
    };
    Look::new(t, MINT, style)
}

/// A fine grain, and at the free end the grille of the microphone: a perforated face in a
/// deep chrome frame, a chrome band across it.
fn microphone_grille(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let mut grain = BezPath::new();
    for at in crate::skin_paint::scatter(r, (r.area() / 150.0) as u32, 91) {
        grain.move_to(at);
        grain.line_to(at + Vec2::new(0.1, 0.0));
    }
    c.stroke(
        &grain.into(),
        &round_stroke(1.3),
        &solid(with_alpha(Color::BLACK, 0.3)),
    );
    let width = if folded { 420.0 } else { 284.0 };
    let inset = if folded { 4.0 } else { 9.0 };
    let outer = Rect::new(r.x1 - width - 12.0, inset, r.x1 - 12.0, h - inset);
    let rim = if folded { 4.0 } else { 11.0 };
    let face = outer.inset(-rim);
    let pill = |rect: Rect| RoundedRect::from_rect(rect, rect.height() / 2.0);
    c.fill_with(
        pill(outer + Vec2::new(0.0, 3.0)),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        pill(outer),
        Brush::Gradient(
            Gradient::new_linear(pt(0.0, outer.y0), pt(0.0, outer.y1)).with_stops([
                rgb(0xff, 0xff, 0xff),
                rgb(0x9c, 0xa6, 0xac),
                rgb(0x4c, 0x54, 0x5a),
                rgb(0xd8, 0xe0, 0xe4),
            ]),
        ),
    );
    c.fill_with(
        pill(face),
        vgrad(
            face.y0,
            face.y1,
            rgb(0x6c, 0x76, 0x7a),
            rgb(0x38, 0x3e, 0x42),
        ),
    );
    // Holes close set, offset row by row, each with a lit lower lip.
    let mut holes = BezPath::new();
    let mut lips = BezPath::new();
    let radius = face.height() / 2.0;
    let mut y = face.y0 + 6.0;
    let mut row = 0u32;
    while y < face.y1 - 4.0 {
        let from_middle = (y - face.center().y).abs() / radius;
        let cut = (1.0 - (1.0 - from_middle * from_middle).max(0.0).sqrt()) * radius;
        let mut x = face.x0 + 8.0 + 4.5 * f64::from(row % 2);
        while x < face.x1 - 6.0 {
            if x > face.x0 + cut + 6.0 && x < face.x1 - cut - 6.0 {
                holes.move_to(pt(x, y));
                holes.line_to(pt(x + 0.1, y));
                lips.move_to(pt(x, y + 1.2));
                lips.line_to(pt(x + 0.1, y + 1.2));
            }
            x += 9.0;
        }
        y += 8.0;
        row += 1;
    }
    c.stroke(
        &lips.into(),
        &round_stroke(5.4),
        &solid(with_alpha(Color::WHITE, 0.35)),
    );
    c.stroke(
        &holes.into(),
        &round_stroke(5.4),
        &solid(rgb(0x04, 0x06, 0x08)),
    );
    c.stroke_with(pill(face), 2.0, rgb(0x16, 0x1a, 0x1e));
    // The band that braces the face, with its mint inlay.
    let half = if folded { 3.0 } else { 9.0 };
    let band = Rect::new(
        outer.x0 + 1.0,
        h / 2.0 - half,
        outer.x1 - 1.0,
        h / 2.0 + half,
    );
    c.fill_with(
        RoundedRect::from_rect(band, 3.0),
        vgrad(
            band.y0,
            band.y1,
            rgb(0xf4, 0xf8, 0xfa),
            rgb(0x78, 0x82, 0x88),
        ),
    );
    c.stroke_with(
        Line::new(pt(band.x0 + 16.0, h / 2.0), pt(band.x1 - 16.0, h / 2.0)),
        half * 0.5,
        MINT,
    );
}

/// The name in white with a mint echo.
fn graphite_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.4, 1.0);
    under.color = rgb(0x1c, 0x70, 0x50);
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A title over a rule broken into bands.
fn band_title(c: &mut DisplayList, t: &Theme, s: &Section) {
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
    let y = r.y0 + 10.2;
    let mut bands = BezPath::new();
    let mut x = r.x0;
    while x < r.x1 {
        bands.move_to(pt(x, y));
        bands.line_to(pt((x + 16.0).min(r.x1), y));
        x += 19.0;
    }
    c.stroke(
        &bands.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(MINT, 0.75)),
    );
}

/// A flat aluminium cap on a black collar with a mint pointer.
fn aluminium_cap(
    c: &mut DisplayList,
    _: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(3.0),
        &solid(rgb(0x0c, 0x0e, 0x10)),
    );
    if let Some(arc) = value_arc(center, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(0.0, 2.8), 13.0),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(Circle::new(center, 13.0), rgb(0x0e, 0x10, 0x12));
    c.fill_with(
        Circle::new(center, 10.4),
        vgrad(
            center.y - 10.4,
            center.y + 10.4,
            rgb(0xe4, 0xea, 0xea),
            rgb(0x8a, 0x94, 0x96),
        ),
    );
    c.stroke_with(Circle::new(center, 6.6), 0.6, with_alpha(Color::BLACK, 0.2));
    c.stroke(
        &Line::new(on(center, 2.0, n), on(center, 10.0, n)).into(),
        &round_stroke(3.0),
        &solid(rgb(0x08, 0x4c, 0x30)),
    );
}

/// A window with a mint hairline in a black surround.
fn mint_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.8), 3.0),
        1.8,
        Color::BLACK,
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.6), 2.0),
        0.8,
        with_alpha(MINT, 0.7),
    );
}

// Synthwave: a mouth sung in bars of neon.

/// The lips, top to bottom.
const LIPS: [Color; 2] = [rgb(0xff, 0x3c, 0x6c), rgb(0xff, 0x8c, 0x3c)];
/// The gold of the sound that comes out.
const SONG: Color = rgb(0xff, 0xcc, 0x58);

fn synthwave() -> Look {
    let top = rgb(0x1a, 0x04, 0x14);
    let mut t = skin_base(
        top,
        rgb(0x40, 0x06, 0x1e),
        rgb(0xff, 0xf2, 0xf0),
        rgb(0xf4, 0xd0, 0xd4),
        rgb(0x12, 0x02, 0x0c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xe8, 0xb8, 0xc4);
    t.screw_dark = rgb(0x68, 0x28, 0x40);
    t.knob_top = rgb(0x58, 0x14, 0x30);
    t.knob_bottom = rgb(0x1a, 0x02, 0x0e);
    t.led_off = rgb(0x68, 0x20, 0x34);
    t.lcd = rgb(0x10, 0x02, 0x0a);
    t.button = rgb(0x24, 0x04, 0x14);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Neon(LIPS[0]),
        surface: Surface::Custom(singing_mouth),
        lettering: Lettering::Neon {
            title: SONG,
            shadow: LIPS[0],
        },
        knobs: Knobs::Rimmed,
        windows: Windows::Outline(LIPS[0]),
        lcd_text: SONG,
        lcd_muted: rgb(0xe0, 0x84, 0x94),
        button_text: rgb(0xff, 0xf2, 0xf0),
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0xff, 0x6c, 0x74), style)
}

/// An open singing mouth in neon: lips with a cupid's bow, teeth and tongue inside, and a
/// faint glow of bars in the lips.
fn singing_mouth(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let mut scan = BezPath::new();
    let mut y = 3.0;
    while y < h {
        scan.move_to(pt(r.x0, y));
        scan.line_to(pt(r.x1, y));
        y += 4.0;
    }
    c.stroke(
        &scan.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.16)),
    );
    let half = if folded { 96.0 } else { 128.0 };
    let cx = r.x1 - half - if folded { 40.0 } else { 20.0 };
    // A point of the drawing: `x` in half widths, `y` in units of a two-unit panel.
    let sy = h / 152.0;
    let at = |x: f64, y: f64| pt(cx + x * half, h * 0.5 + y * sy);
    let mut lips = BezPath::new();
    lips.move_to(at(-1.0, -4.0));
    lips.curve_to(at(-0.72, -20.0), at(-0.46, -62.0), at(-0.22, -60.0));
    lips.curve_to(at(-0.12, -59.0), at(-0.07, -44.0), at(0.0, -43.0));
    lips.curve_to(at(0.07, -44.0), at(0.12, -59.0), at(0.22, -60.0));
    lips.curve_to(at(0.46, -62.0), at(0.72, -20.0), at(1.0, -4.0));
    lips.curve_to(at(0.66, 44.0), at(0.38, 66.0), at(0.0, 66.0));
    lips.curve_to(at(-0.38, 66.0), at(-0.66, 44.0), at(-1.0, -4.0));
    lips.close_path();
    let mut open = BezPath::new();
    open.move_to(at(-0.80, -4.0));
    open.curve_to(at(-0.46, -18.0), at(-0.30, -32.0), at(-0.12, -30.0));
    open.quad_to(at(0.0, -24.0), at(0.12, -30.0));
    open.curve_to(at(0.30, -32.0), at(0.46, -18.0), at(0.80, -4.0));
    open.curve_to(at(0.52, 26.0), at(0.30, 38.0), at(0.0, 38.0));
    open.curve_to(at(-0.30, 38.0), at(-0.52, 26.0), at(-0.80, -4.0));
    open.close_path();
    let outline: crate::canvas::Geom = lips.clone().into();
    c.stroke(
        &outline,
        &round_stroke(13.0),
        &solid(with_alpha(LIPS[0], 0.14)),
    );
    c.fill_with(
        lips,
        vgrad(
            at(0.0, -60.0).y,
            at(0.0, 66.0).y,
            LIPS[0],
            rgb(0xc0, 0x14, 0x48),
        ),
    );
    // The sound in the lips: thin bars, barely lighter.
    let mut bars = BezPath::new();
    let mut x = -0.96;
    while x < 0.97 {
        bars.move_to(at(x, -64.0));
        bars.line_to(at(x, 70.0));
        x += 0.07;
    }
    c.push_clip(&outline);
    c.stroke(
        &bars.into(),
        &Stroke::new(3.0),
        &solid(with_alpha(LIPS[1], 0.28)),
    );
    c.pop_clip();
    // Inside: the dark, the upper teeth, the tongue.
    let hollow: crate::canvas::Geom = open.clone().into();
    c.fill_with(open.clone(), rgb(0x14, 0x00, 0x0c));
    c.push_clip(&hollow);
    let mut teeth = BezPath::new();
    for i in -4..4 {
        let x = f64::from(i) * 0.17;
        let tooth = Rect::from_points(at(x + 0.008, -40.0), at(x + 0.162, -11.0));
        teeth.extend(RoundedRect::from_rect(tooth, 5.0 * sy).path_elements(0.1));
    }
    c.fill_with(teeth, rgb(0xff, 0xf4, 0xf0));
    let mut tongue = BezPath::new();
    tongue.move_to(at(-0.52, 42.0));
    tongue.curve_to(at(-0.46, 8.0), at(-0.12, 6.0), at(0.0, 17.0));
    tongue.curve_to(at(0.12, 6.0), at(0.46, 8.0), at(0.52, 42.0));
    tongue.close_path();
    c.fill_with(tongue, rgb(0xff, 0x6c, 0x8c));
    c.stroke_with(
        Line::new(at(0.0, 18.0), at(0.0, 32.0)),
        1.4,
        rgb(0xc0, 0x24, 0x54),
    );
    c.pop_clip();
    // The neon itself: round the lips and round the opening.
    for shape in [outline, hollow] {
        c.stroke(&shape, &round_stroke(3.4), &solid(SONG));
        c.stroke(&shape, &round_stroke(1.0), &solid(rgb(0xff, 0xfa, 0xe4)));
    }
    let mut shine = BezPath::new();
    shine.move_to(at(-0.34, 53.0));
    shine.quad_to(at(-0.14, 59.0), at(0.08, 58.0));
    c.stroke(
        &shine.into(),
        &round_stroke(3.0 * sy.max(0.4)),
        &solid(with_alpha(Color::WHITE, 0.75)),
    );
}

// Tin Robot: a painted tin toy, red and sky blue.

/// The red of the paint.
const TIN_RED: Color = rgb(0xc4, 0x1c, 0x1c);
/// The yellow of the eyes and the gears.
const TIN_GOLD: Color = rgb(0xff, 0xc4, 0x1c);
/// The line stamped round each plate.
const SEAM: Color = rgb(0x0a, 0x24, 0x3c);

fn tin_robot() -> Look {
    let top = rgb(0xa8, 0xdc, 0xf4);
    let mut t = skin_base(
        top,
        rgb(0x74, 0xbc, 0xe2),
        rgb(0x08, 0x14, 0x28),
        rgb(0x0a, 0x1c, 0x32),
        TIN_RED,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xf4, 0xf8, 0xfc);
    t.screw_dark = rgb(0x5c, 0x6c, 0x80);
    t.lcd = rgb(0xfc, 0xf2, 0xd4);
    t.button = TIN_RED;
    t.led_off = rgb(0x70, 0x10, 0x10);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(tin_ear),
        surface: Surface::Custom(tin_plates),
        lettering: Lettering::Custom {
            caption: SEAM,
            name: toy_name,
            section: toy_title,
        },
        knobs: Knobs::Custom(windup_knob),
        windows: Windows::Custom(riveted_window),
        button: Some(red_tin_key),
        lcd_text: rgb(0x7c, 0x0c, 0x0c),
        lcd_muted: rgb(0x58, 0x40, 0x30),
        button_text: rgb(0xff, 0xf6, 0xe4),
        ..crate::skin::gear_style()
    };
    style.display.series = [
        rgb(0x9c, 0x14, 0x14),
        rgb(0x0a, 0x4a, 0x8c),
        rgb(0x1c, 0x5c, 0x1c),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x0c, 0x3c),
        rgb(0x5c, 0x46, 0x00),
    ];
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x8c, 0x0c, 0x0c), style)
}

/// Adds a rivet at `p`: its head and the light on it.
fn rivet(heads: &mut BezPath, lights: &mut BezPath, p: Point) {
    heads.extend(Circle::new(p, 2.8).path_elements(0.1));
    lights.extend(Circle::new(p - Vec2::new(0.8, 0.9), 1.0).path_elements(0.1));
}

/// The plates of the toy with their seams and rivets, and the robot himself at the free end.
fn tin_plates(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let (mut heads, mut lights) = (BezPath::new(), BezPath::new());
    let mut x = r.x0 + 112.0;
    while x < r.x1 - 6.0 {
        for y in [5.0, h - 5.0] {
            if !folded {
                rivet(&mut heads, &mut lights, pt(x, y));
            }
        }
        x += 44.0;
    }
    // A broad red stripe marks the free end.
    let x0 = r.x1 - if folded { 450.0 } else { 280.0 };
    let plate = Rect::new(
        x0,
        if folded { 4.0 } else { 12.0 },
        r.x1 - 8.0,
        h - if folded { 4.0 } else { 12.0 },
    );
    let shape = RoundedRect::from_rect(plate, 10.0);
    c.fill_with(
        shape,
        vgrad(
            plate.y0,
            plate.y1,
            rgb(0xe4, 0x34, 0x28),
            rgb(0x9c, 0x10, 0x14),
        ),
    );
    c.stroke_with(shape, 1.6, SEAM);
    for p in [
        pt(plate.x0 + 8.0, plate.y0 + 8.0),
        pt(plate.x1 - 8.0, plate.y0 + 8.0),
        pt(plate.x0 + 8.0, plate.y1 - 8.0),
        pt(plate.x1 - 8.0, plate.y1 - 8.0),
    ] {
        rivet(&mut heads, &mut lights, p);
    }
    c.fill_with(heads, rgb(0x54, 0x64, 0x78));
    c.fill_with(lights, Color::WHITE);
    if folded {
        // Folded, the robot peers over the foot of the strip: eyes and speaker.
        let cx = plate.center().x;
        for dx in [-58.0, 58.0] {
            let eye = pt(cx + dx, h / 2.0);
            c.fill_with(Circle::new(eye, 11.0), SEAM);
            c.fill_with(Circle::new(eye, 8.0), TIN_GOLD);
            c.fill_with(Circle::new(eye + Vec2::new(-2.4, -2.4), 2.6), Color::WHITE);
        }
        let mouth = Rect::new(cx - 36.0, h / 2.0 - 7.0, cx + 36.0, h / 2.0 + 7.0);
        c.fill_with(RoundedRect::from_rect(mouth, 4.0), SEAM);
        let mut bars = BezPath::new();
        let mut x = mouth.x0 + 8.0;
        while x < mouth.x1 - 4.0 {
            bars.move_to(pt(x, mouth.y0 + 3.0));
            bars.line_to(pt(x, mouth.y1 - 3.0));
            x += 8.0;
        }
        c.stroke(
            &bars.into(),
            &round_stroke(3.0),
            &solid(rgb(0xd0, 0xe0, 0xec)),
        );
        return;
    }
    let cx = plate.center().x;
    let steel = vgrad(20.0, 130.0, rgb(0xf0, 0xf6, 0xfa), rgb(0x8c, 0xa0, 0xb4));
    // The aerial.
    c.stroke_with(Line::new(pt(cx, 36.0), pt(cx, 22.0)), 2.6, SEAM);
    c.fill_with(Circle::new(pt(cx, 21.0), 5.0), TIN_GOLD);
    c.stroke_with(Circle::new(pt(cx, 21.0), 5.0), 1.2, SEAM);
    // Head, ears, neck and shoulders, all one stamping.
    let mut body = BezPath::new();
    for part in [
        Rect::new(cx - 42.0, 36.0, cx + 42.0, 98.0),
        Rect::new(cx - 52.0, 56.0, cx - 42.0, 76.0),
        Rect::new(cx + 42.0, 56.0, cx + 52.0, 76.0),
        Rect::new(cx - 14.0, 98.0, cx + 14.0, 108.0),
        Rect::new(cx - 62.0, 108.0, cx + 62.0, plate.y1),
    ] {
        body.extend(RoundedRect::from_rect(part, 5.0).path_elements(0.1));
    }
    c.fill(&body.clone().into(), &steel);
    c.stroke(&body.into(), &Stroke::new(1.6), &solid(SEAM));
    for dx in [-18.0, 18.0] {
        let eye = pt(cx + dx, 58.0);
        c.fill_with(Circle::new(eye, 12.0), SEAM);
        c.fill_with(Circle::new(eye, 8.6), TIN_GOLD);
        c.fill_with(Circle::new(eye + Vec2::new(-2.6, -2.6), 2.8), Color::WHITE);
    }
    // The speaker he talks through.
    let mouth = Rect::new(cx - 26.0, 76.0, cx + 26.0, 92.0);
    c.fill_with(RoundedRect::from_rect(mouth, 4.0), SEAM);
    let mut bars = BezPath::new();
    let mut x = mouth.x0 + 6.0;
    while x < mouth.x1 - 2.0 {
        bars.move_to(pt(x, mouth.y0 + 3.0));
        bars.line_to(pt(x, mouth.y1 - 3.0));
        x += 8.0;
    }
    c.stroke(
        &bars.into(),
        &round_stroke(3.0),
        &solid(rgb(0xd0, 0xe0, 0xec)),
    );
    // Two cog wheels show through the chest.
    let (mut teeth, mut hubs) = (BezPath::new(), BezPath::new());
    for (x, rad) in [(cx - 16.0, 12.0), (cx + 13.0, 16.0)] {
        let o = pt(x, plate.y1 - 6.0);
        teeth.extend(Circle::new(o, rad * 0.72).path_elements(0.1));
        for i in 0..8u32 {
            let a = f64::from(i) * std::f64::consts::FRAC_PI_4;
            let d = Vec2::new(a.cos(), a.sin());
            let s = Vec2::new(-d.y, d.x) * 2.6;
            teeth.move_to(o + d * (rad * 0.6) + s);
            teeth.line_to(o + d * rad + s * 0.7);
            teeth.line_to(o + d * rad - s * 0.7);
            teeth.line_to(o + d * (rad * 0.6) - s);
            teeth.close_path();
        }
        hubs.extend(Circle::new(o, rad * 0.26).path_elements(0.1));
    }
    c.push_clip(&Rect::new(cx - 58.0, 111.0, cx + 58.0, plate.y1).into());
    c.fill_with(teeth, TIN_GOLD);
    c.fill_with(hubs, SEAM);
    c.pop_clip();
}

/// A red tin ear with a row of rivets.
fn tin_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, TIN_RED);
    c.stroke_with(
        Line::new(pt(r.center().x, r.y0), pt(r.center().x, r.y1)),
        5.0,
        with_alpha(Color::WHITE, 0.25),
    );
    let (mut heads, mut lights) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 30.0;
    while y < r.y1 - 26.0 {
        rivet(&mut heads, &mut lights, pt(r.center().x, y));
        y += 16.0;
    }
    c.fill_with(heads, rgb(0xc8, 0xd4, 0xe0));
    c.fill_with(lights, Color::WHITE);
}

/// Toy box lettering: a red drop behind the name.
fn toy_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.6, 1.4);
    under.color = rgb(0xf0, 0x40, 0x30);
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A title over a red strip.
fn toy_title(c: &mut DisplayList, t: &Theme, s: &Section) {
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
    c.fill_with(
        RoundedRect::new(r.x0, r.y0 + 9.0, r.x1, r.y0 + 12.0, 1.5),
        TIN_RED,
    );
}

/// A red tin wheel with a toothed rim and a cream centre.
fn windup_knob(
    c: &mut DisplayList,
    _: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(2.0),
        &solid(with_alpha(SEAM, 0.25)),
    );
    if let Some(arc) = value_arc(center, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    let turn = KNOB_START + n * KNOB_SWEEP;
    let mut cog = BezPath::new();
    for i in 0..48u32 {
        let a = turn + std::f64::consts::TAU * f64::from(i) / 48.0;
        let k = if (i / 2).is_multiple_of(2) {
            14.4
        } else {
            12.4
        };
        let p = center + Vec2::new(a.cos(), a.sin()) * k;
        if i == 0 {
            cog.move_to(p);
        } else {
            cog.line_to(p);
        }
    }
    cog.close_path();
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.6), 13.4),
        with_alpha(SEAM, 0.35),
    );
    c.fill_with(
        cog.clone(),
        vgrad(
            center.y - 14.0,
            center.y + 14.0,
            rgb(0xf4, 0x4c, 0x3c),
            rgb(0x94, 0x0c, 0x10),
        ),
    );
    c.stroke_with(cog, 0.9, SEAM);
    c.fill_with(Circle::new(center, 8.4), rgb(0xfc, 0xf2, 0xd4));
    c.stroke_with(Circle::new(center, 8.4), 1.0, SEAM);
    c.stroke(
        &Line::new(center, on(center, 7.6, n)).into(),
        &round_stroke(2.4),
        &solid(SEAM),
    );
    c.fill_with(Circle::new(center, 2.6), SEAM);
}

/// A window pressed into the tin, a rivet at each side.
fn riveted_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.6), 4.0), 2.2, SEAM);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(1.0), 3.0),
        0.8,
        with_alpha(SEAM, 0.3),
    );
}

/// A red tin key.
fn red_tin_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let shape = RoundedRect::from_rect(r, 3.0);
    c.fill_with(shape, t.button);
    c.stroke_with(shape, 1.4, SEAM);
}
