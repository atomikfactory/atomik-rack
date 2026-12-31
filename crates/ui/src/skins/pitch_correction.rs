//! The skins of the Pitch Correction: Hardware, Sheet Music and Hummingbird.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::scatter;
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.pitch-correction";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::SheetMusic => Some(sheet_music()),
        SkinId::Hummingbird => Some(hummingbird()),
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

/// A gradient from `a` to `b`.
fn along<const N: usize>(a: Point, b: Point, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(a, b).with_stops(stops))
}

// ---- Hardware: white and rose gold ----

const ROSE: Color = rgb(0xc8, 0x84, 0x74);
const ROSE_LIGHT: Color = rgb(0xf8, 0xd4, 0xc4);
const ROSE_DARK: Color = rgb(0x8c, 0x4c, 0x40);
const PLUM: Color = rgb(0x3a, 0x22, 0x24);

/// Pearl white with rose gold: a rose engraved in the metal.
fn hardware() -> Look {
    let top = rgb(0xfb, 0xf8, 0xf6);
    let mut t = skin_base(
        top,
        rgb(0xec, 0xe4, 0xe1),
        PLUM,
        rgb(0x4c, 0x34, 0x34),
        rgb(0xe8, 0xc4, 0xb8),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = ROSE.with_alpha(0.9);
    t.screw_light = ROSE_LIGHT;
    t.screw_dark = ROSE_DARK;
    t.knob_track = rgb(0xc4, 0xac, 0xa6);
    t.lcd = rgb(0xff, 0xfc, 0xfa);
    t.button = rgb(0xff, 0xfd, 0xfc);
    t.led_off = rgb(0xc8, 0xb4, 0xb0);
    let mut style = PanelStyle {
        ears: Ears::Custom(rose_ear),
        surface: Surface::Custom(engraved_rose),
        lettering: Lettering::Custom {
            caption: rgb(0x80, 0x34, 0x2c),
            name: pearl_name,
            section: jewel_title,
        },
        knobs: Knobs::Custom(rose_knob),
        windows: Windows::Custom(rose_window),
        button: Some(rose_key),
        lcd_text: rgb(0x8c, 0x2c, 0x30),
        lcd_muted: rgb(0x74, 0x54, 0x50),
        button_text: PLUM,
        ..crate::skin::gear_style()
    };
    style.display.series = [
        rgb(0x8c, 0x2c, 0x30),
        rgb(0x1c, 0x44, 0x74),
        rgb(0x1c, 0x5c, 0x1c),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x0c, 0x3c),
        rgb(0x5c, 0x46, 0x00),
    ];
    Look::new(t, rgb(0xa4, 0x4c, 0x3e), style)
}

fn pearl_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title over a fine rose-gold line with a bead at its start.
fn jewel_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.6;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.0, ROSE);
    c.fill_with(Circle::new(pt(s.rect.x0 + 2.0, y), 2.0), ROSE_DARK);
}

/// A leaf from `from` to `tip` of half width `w`, its midrib and veins.
fn leaf(edge: &mut BezPath, veins: &mut BezPath, from: Point, tip: Point, w: f64) {
    let d = tip - from;
    let s = Vec2::new(-d.y, d.x).normalize() * w;
    edge.move_to(from);
    edge.curve_to(from + d * 0.2 + s * 1.3, from + d * 0.65 + s, tip);
    edge.curve_to(from + d * 0.65 - s, from + d * 0.2 - s * 1.3, from);
    edge.close_path();
    veins.move_to(from);
    veins.line_to(from + d * 0.82);
    for k in [0.25, 0.45, 0.63] {
        for side in [s, -s] {
            veins.move_to(from + d * k);
            veins.line_to(from + d * (k + 0.17) + side * 0.6);
        }
    }
}

/// An open rose of radius `r`: petals in turns round a furled heart.
fn rose(c: &mut DisplayList, at: Point, r: f64) {
    let polar = |radius: f64, a: f64| at + Vec2::new(a.cos(), a.sin()) * radius;
    // Petals from the outside in, each ring turned against the last.
    for (ring, (reach, turn, fill)) in [
        (1.0, 0.0, rgb(0xfb, 0xe4, 0xda)),
        (0.74, 0.7, rgb(0xf4, 0xd0, 0xc2)),
        (0.5, 1.45, rgb(0xec, 0xbc, 0xac)),
    ]
    .into_iter()
    .enumerate()
    {
        let n = 5 - ring.min(1) as u32;
        let step = std::f64::consts::TAU / f64::from(n);
        let mut petals = BezPath::new();
        let mut folds = BezPath::new();
        for i in 0..n {
            let a = turn + step * f64::from(i);
            let (from, to) = (a - step * 0.62, a + step * 0.62);
            petals.move_to(polar(r * reach * 0.3, from));
            petals.curve_to(
                polar(r * reach * 1.05, from - 0.08),
                polar(r * reach * 1.2, a - step * 0.18),
                polar(r * reach * 0.98, a),
            );
            petals.curve_to(
                polar(r * reach * 1.2, a + step * 0.18),
                polar(r * reach * 1.05, to + 0.08),
                polar(r * reach * 0.3, to),
            );
            petals.close_path();
            // The turned lip of the petal.
            folds.move_to(polar(r * reach * 0.82, a - step * 0.3));
            folds.quad_to(
                polar(r * reach * 0.98, a),
                polar(r * reach * 0.82, a + step * 0.3),
            );
        }
        c.fill_with(petals.clone(), fill);
        c.stroke(&petals.into(), &Stroke::new(1.1), &solid(ROSE_DARK));
        c.stroke(&folds.into(), &Stroke::new(0.7), &solid(ROSE));
    }
    c.fill_with(Circle::new(at, r * 0.3), rgb(0xe4, 0xa8, 0x98));
    let mut heart = BezPath::new();
    for i in 0..56u32 {
        let k = f64::from(i) / 55.0;
        let p = polar(r * 0.3 * (1.0 - 0.85 * k), k * 13.0);
        if i == 0 {
            heart.move_to(p);
        } else {
            heart.line_to(p);
        }
    }
    c.stroke(&heart.into(), &round_stroke(1.1), &solid(ROSE_DARK));
}

/// A stem from `a` to `b` bowed through `over`.
fn stem(p: &mut BezPath, a: Point, over: Point, b: Point) {
    p.move_to(a);
    p.quad_to(over, b);
}

/// An inlaid band along the foot, and a rose with its leaves and buds engraved in rose gold
/// across the lower right.
fn engraved_rose(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.fill_with(
        Rect::new(r.x0, r.y1 - 4.0, r.x1, r.y1 - 1.4),
        along(
            pt(r.x0, 0.0),
            pt(r.x1, 0.0),
            [ROSE, ROSE_LIGHT, ROSE, ROSE_LIGHT, ROSE],
        ),
    );
    let folded = r.height() < 90.0;
    let (at, size) = if folded {
        (pt(r.x1 - 60.0, r.center().y), 12.0)
    } else {
        (pt(r.x1 - 82.0, r.y1 - 39.0), 33.0)
    };
    let k = size / 33.0;
    let p = |x: f64, y: f64| at + Vec2::new(x, y) * k;
    let mut stems = BezPath::new();
    let (mut edges, mut veins) = (BezPath::new(), BezPath::new());
    // A long cane sweeping in from the left, a short one going out to the right.
    stem(&mut stems, p(-28.0, 8.0), p(-120.0, 34.0), p(-232.0, 6.0));
    stem(&mut stems, p(26.0, 14.0), p(50.0, 30.0), p(72.0, 8.0));
    stem(&mut stems, p(-92.0, 21.0), p(-116.0, 0.0), p(-142.0, -3.0));
    // Curling tendrils.
    stems.move_to(p(-180.0, 18.0));
    stems.curve_to(p(-200.0, 34.0), p(-222.0, 26.0), p(-212.0, 20.0));
    stems.curve_to(p(-205.0, 16.0), p(-200.0, 24.0), p(-207.0, 25.0));
    stems.move_to(p(58.0, 20.0));
    stems.curve_to(p(76.0, 28.0), p(80.0, 16.0), p(72.0, 17.0));
    for (from, tip, w) in [
        (p(-28.0, -4.0), p(-72.0, -22.0), 12.0),
        (p(-30.0, 12.0), p(-70.0, 32.0), 10.0),
        (p(24.0, -12.0), p(62.0, -30.0), 12.0),
        (p(30.0, 8.0), p(76.0, -2.0), 10.0),
        (p(-118.0, 24.0), p(-150.0, 36.0), 8.0),
        (p(-152.0, 21.0), p(-176.0, 2.0), 8.0),
    ] {
        leaf(&mut edges, &mut veins, from, tip, w * k);
    }
    c.stroke(
        &stems.into(),
        &round_stroke((2.0 * k).max(1.0)),
        &solid(ROSE_DARK),
    );
    c.fill_with(edges.clone(), rgb(0xf6, 0xdc, 0xd0));
    c.stroke(&edges.into(), &Stroke::new(1.0), &solid(ROSE_DARK));
    c.stroke(&veins.into(), &Stroke::new(0.6), &solid(ROSE));
    rose(c, at, size);
    // Two closed buds on their own stalks.
    for (tip, s) in [(p(-142.0, -3.0), 1.0), (p(-232.0, 6.0), 0.8)] {
        let s = s * k;
        let mut bud = BezPath::new();
        bud.move_to(tip + Vec2::new(2.0, 4.0) * s);
        bud.curve_to(
            tip + Vec2::new(-12.0, 2.0) * s,
            tip + Vec2::new(-14.0, -10.0) * s,
            tip + Vec2::new(-10.0, -14.0) * s,
        );
        bud.curve_to(
            tip + Vec2::new(0.0, -12.0) * s,
            tip + Vec2::new(5.0, -5.0) * s,
            tip + Vec2::new(2.0, 4.0) * s,
        );
        bud.close_path();
        c.fill_with(bud.clone(), rgb(0xec, 0xbc, 0xac));
        c.stroke(&bud.into(), &Stroke::new(1.0), &solid(ROSE_DARK));
    }
}

/// Brushed rose gold.
fn rose_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        along(
            pt(r.x0, 0.0),
            pt(r.x1, 0.0),
            [ROSE, ROSE_LIGHT, ROSE, ROSE_DARK],
        ),
    );
    let mut lines = BezPath::new();
    let mut y = r.y0 + 2.0;
    while y < r.y1 {
        lines.move_to(pt(r.x0, y));
        lines.line_to(pt(r.x1, y));
        y += 3.0;
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::WHITE, 0.25)),
    );
}

/// A polished rose-gold cap on a white collar.
fn rose_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(ROSE_DARK, 0.45)),
    );
    if let Some(arc) = value_arc(at, 17.0, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.8), 13.6),
        with_alpha(PLUM, 0.22),
    );
    c.fill_with(Circle::new(at, 13.6), Color::WHITE);
    c.stroke_with(Circle::new(at, 13.6), 0.7, ROSE);
    c.fill_with(
        Circle::new(at, 10.6),
        Brush::Gradient(
            Gradient::new_sweep(at, 0.0, std::f32::consts::TAU)
                .with_stops([ROSE_LIGHT, ROSE, ROSE_LIGHT, ROSE, ROSE_LIGHT]),
        ),
    );
    c.stroke_with(Circle::new(at, 10.6), 0.8, ROSE_DARK);
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 10.0, n)).into(),
        &round_stroke(2.0),
        &solid(PLUM),
    );
}

/// A rose-gold bezel.
fn rose_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.2), 6.0),
        2.0,
        along(
            pt(r.x0, r.y0),
            pt(r.x1, r.y1),
            [ROSE_DARK, ROSE_LIGHT, ROSE, ROSE_DARK],
        ),
    );
}

/// A white key in a rose-gold rim.
fn rose_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.2), 5.0),
        with_alpha(PLUM, 0.2),
    );
    c.fill_with(RoundedRect::from_rect(r, 5.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 5.0), 1.2, ROSE);
}

// ---- Sheet Music ----

const INK: Color = rgb(0x16, 0x12, 0x0e);
const PAPER: Color = rgb(0xf7, 0xef, 0xd8);
const RUBRIC: Color = rgb(0x96, 0x1e, 0x12);

/// Cream paper printed in black ink: staves with a phrase on them, knobs that are note heads.
fn sheet_music() -> Look {
    let mut t = skin_base(
        PAPER,
        rgb(0xee, 0xe2, 0xc2),
        INK,
        rgb(0x2a, 0x24, 0x1c),
        rgb(0x20, 0x18, 0x12),
    );
    t.plate = PAPER;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = INK;
    t.screw_light = rgb(0xe8, 0xd4, 0x9c);
    t.screw_dark = rgb(0x7c, 0x64, 0x34);
    t.knob_track = rgb(0x8c, 0x80, 0x68);
    t.lcd = rgb(0xfd, 0xf8, 0xe8);
    t.button = INK;
    t.led_off = rgb(0x6c, 0x60, 0x50);
    let mut style = PanelStyle {
        ears: Ears::Custom(binding),
        surface: Surface::Custom(score),
        lettering: Lettering::Custom {
            caption: RUBRIC,
            name: score_name,
            section: stave_title,
        },
        knobs: Knobs::Custom(note_knob),
        windows: Windows::Custom(bar_lines),
        button: Some(ink_block),
        lcd_text: INK,
        lcd_muted: rgb(0x54, 0x46, 0x34),
        button_text: PAPER,
        ..crate::skin::gear_style()
    };
    style.display.series = [
        RUBRIC,
        rgb(0x1c, 0x44, 0x74),
        rgb(0x1c, 0x5c, 0x1c),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x0c, 0x3c),
        rgb(0x5c, 0x46, 0x00),
    ];
    style.display.rule = INK.with_alpha(0.4);
    Look::new(t, RUBRIC, style)
}

fn score_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title between a thick and a thin rule, closed by a double bar line.
fn stave_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.0;
    let mut thin = BezPath::new();
    thin.move_to(pt(s.rect.x0, y + 3.0));
    thin.line_to(pt(s.rect.x1, y + 3.0));
    thin.move_to(pt(s.rect.x1 - 3.4, y - 3.0));
    thin.line_to(pt(s.rect.x1 - 3.4, y + 3.0));
    c.stroke(&thin.into(), &Stroke::new(0.7), &solid(INK));
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.0, INK);
    c.fill_with(Rect::new(s.rect.x1 - 1.8, y - 3.0, s.rect.x1, y + 3.0), INK);
}

/// A note head, its stem up (`down` false) or down.
fn head(p: &mut BezPath, at: Point) {
    p.extend(Ellipse::new(at, (4.4, 3.1), -0.38).path_elements(0.1));
}

/// Paper fibres, and a stave across the lower right with a treble sweep of notes.
fn score(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut fibres = BezPath::new();
    for (i, p) in scatter(r, (r.area() / 700.0) as u32, 61)
        .into_iter()
        .enumerate()
    {
        let a = f64::from((i as u32 * 47) % 31) / 10.0;
        fibres.move_to(p);
        fibres.line_to(p + Vec2::new(a.cos(), a.sin()) * 3.0);
    }
    c.stroke(
        &fibres.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(INK, 0.12)),
    );
    if r.height() < 90.0 {
        // Folded: a short stave with three notes.
        let (x0, top) = (r.x1 - 150.0, r.center().y - 10.0);
        let mut staff = BezPath::new();
        for i in 0..5u32 {
            staff.move_to(pt(x0, top + 5.0 * f64::from(i)));
            staff.line_to(pt(r.x1 - 14.0, top + 5.0 * f64::from(i)));
        }
        let mut heads = BezPath::new();
        for (dx, dy) in [(34.0, 15.0), (68.0, 10.0), (102.0, 12.5)] {
            let at = pt(x0 + dx, top + dy);
            head(&mut heads, at);
            staff.move_to(at + Vec2::new(3.8, 0.0));
            staff.line_to(at + Vec2::new(3.8, -17.0));
        }
        c.stroke(&staff.into(), &Stroke::new(0.8), &solid(INK));
        c.fill_with(heads, INK);
        return;
    }
    let (x0, x1) = (r.x0 + 214.0, r.x1 - 16.0);
    let top = r.y1 - 50.0;
    let gap = 7.0;
    let mut staff = BezPath::new();
    for i in 0..5u32 {
        let y = top + gap * f64::from(i);
        staff.move_to(pt(x0, y));
        staff.line_to(pt(x1, y));
    }
    let foot = top + gap * 4.0;
    for x in [x0, x0 + 190.0, x0 + 350.0, x1 - 5.0] {
        staff.move_to(pt(x, top));
        staff.line_to(pt(x, foot));
    }
    c.stroke(&staff.into(), &Stroke::new(0.9), &solid(INK));
    c.fill_with(Rect::new(x1 - 2.6, top, x1, foot), INK);
    // The clef: one looping stroke.
    let cx = x0 + 17.0;
    let mut clef = BezPath::new();
    clef.move_to(pt(cx - 2.0, foot + 9.0));
    clef.curve_to(
        pt(cx + 8.0, foot + 14.0),
        pt(cx + 4.0, foot - 2.0),
        pt(cx, top + 4.0),
    );
    clef.curve_to(
        pt(cx - 4.0, top - 8.0),
        pt(cx + 8.0, top - 16.0),
        pt(cx + 6.0, top - 4.0),
    );
    clef.curve_to(
        pt(cx + 4.0, top + 8.0),
        pt(cx - 12.0, top + 10.0),
        pt(cx - 10.0, top + 21.0),
    );
    clef.curve_to(
        pt(cx - 8.0, foot + 5.0),
        pt(cx + 12.0, foot + 2.0),
        pt(cx + 10.0, top + 19.0),
    );
    clef.curve_to(
        pt(cx + 8.0, top + 9.0),
        pt(cx - 6.0, top + 14.0),
        pt(cx - 1.0, top + 22.0),
    );
    c.stroke(&clef.into(), &round_stroke(1.7), &solid(INK));
    let mut heads = BezPath::new();
    let mut stems = BezPath::new();
    let mut beams = BezPath::new();
    // (x from the start of the stave, place in half spaces from the top line)
    let groups: [&[(f64, i32)]; 4] = [
        &[(48.0, 7), (72.0, 6), (96.0, 5), (120.0, 4)],
        &[(152.0, 6)],
        &[(214.0, 3), (238.0, 4), (262.0, 5), (286.0, 6)],
        &[(378.0, 2), (402.0, 3), (426.0, 4), (450.0, 4)],
    ];
    for group in groups {
        let mut tips = Vec::new();
        for &(dx, half) in group {
            let at = pt(x0 + dx, top + gap / 2.0 * f64::from(half));
            head(&mut heads, at);
            tips.push(pt(at.x + 3.8, at.y - 22.0));
            stems.move_to(pt(at.x + 3.8, at.y));
            stems.line_to(pt(at.x + 3.8, at.y - 22.0));
        }
        if let [a, .., b] = tips[..] {
            beams.move_to(a);
            beams.line_to(b);
            beams.line_to(b + Vec2::new(0.0, 3.4));
            beams.line_to(a + Vec2::new(0.0, 3.4));
            beams.close_path();
        }
    }
    c.fill_with(heads, INK);
    c.stroke(&stems.into(), &Stroke::new(1.2), &solid(INK));
    c.fill_with(beams, INK);
    let mut slur = BezPath::new();
    slur.move_to(pt(x0 + 214.0, foot + 6.0));
    slur.quad_to(pt(x0 + 250.0, foot + 16.0), pt(x0 + 286.0, foot + 6.0));
    c.stroke(&slur.into(), &round_stroke(1.1), &solid(INK));
}

/// The sewn spine of a score.
fn binding(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let x = if left { r.x1 - 3.0 } else { r.x0 + 3.0 };
    let mut stitches = BezPath::new();
    let mut y = r.y0 + 4.0;
    while y < r.y1 {
        stitches.move_to(pt(x, y));
        stitches.line_to(pt(x, y + 6.0));
        y += 11.0;
    }
    c.stroke(
        &stitches.into(),
        &round_stroke(1.4),
        &solid(rgb(0xd8, 0xc0, 0x80)),
    );
}

/// A note: an inked head in a ring, its stem the pointer.
fn note_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.7),
        &solid(with_alpha(INK, 0.55)),
    );
    if let Some(arc) = value_arc(at, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.0), &solid(accent));
    }
    c.fill_with(Circle::new(at, 13.0), t.lcd);
    c.stroke_with(Circle::new(at, 13.0), 1.2, INK);
    let mut head = BezPath::new();
    head.extend(Ellipse::new(at, (7.6, 5.4), -0.42).path_elements(0.1));
    c.fill_with(head, INK);
    c.fill_with(
        Ellipse::new(at + Vec2::new(-1.6, -1.4), (3.0, 1.5), -0.42),
        with_alpha(PAPER, 0.35),
    );
    let a = KNOB_START + n * KNOB_SWEEP;
    let d = Vec2::new(a.cos(), a.sin());
    let s = Vec2::new(-d.y, d.x);
    c.stroke(
        &Line::new(at + d * 4.0, at + d * 12.4).into(),
        &Stroke::new(2.2),
        &solid(INK),
    );
    let mut flag = BezPath::new();
    flag.move_to(at + d * 12.6);
    flag.quad_to(at + d * 11.0 + s * 4.4, at + d * 7.0 + s * 4.2);
    c.stroke(&flag.into(), &round_stroke(1.6), &solid(INK));
}

/// A bar: a thin line round, a thick one at each end.
fn bar_lines(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r, 0.9, INK);
    for (x0, x1) in [(r.x0 - 3.0, r.x0 - 0.8), (r.x1 + 0.8, r.x1 + 3.0)] {
        c.fill_with(Rect::new(x0, r.y0, x1, r.y1), INK);
    }
}

/// A block of ink with a cream keyline.
fn ink_block(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r, t.button);
    c.stroke_with(r.inset(-2.0), 0.6, PAPER);
    c.stroke_with(r.inset(0.3), 0.6, INK);
}

// ---- Hummingbird ----

const EMERALD: Color = rgb(0x1c, 0xb4, 0x7c);
const JADE: Color = rgb(0x8c, 0xf0, 0xb4);
const TEAL: Color = rgb(0x0c, 0x78, 0x78);
const RUBY: Color = rgb(0xe8, 0x1c, 0x54);
const GOLDEN: Color = rgb(0xff, 0xd8, 0x70);

/// Deep leaf green with a hummingbird at its flower, knobs of fanned feathers.
fn hummingbird() -> Look {
    let top = rgb(0x06, 0x3e, 0x34);
    let mut t = skin_base(
        top,
        rgb(0x03, 0x22, 0x20),
        rgb(0xf4, 0xfc, 0xee),
        rgb(0xc4, 0xe8, 0xd4),
        rgb(0x02, 0x18, 0x14),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = EMERALD.with_alpha(0.8);
    t.screw_light = rgb(0xc0, 0xf4, 0xd8);
    t.screw_dark = rgb(0x1c, 0x5c, 0x48);
    t.bevel_light = Color::from_rgba8(180, 255, 220, 40);
    t.knob_track = rgb(0x01, 0x14, 0x10);
    t.lcd = rgb(0x01, 0x18, 0x14);
    t.button = rgb(0x50, 0x0a, 0x24);
    t.led_off = rgb(0x86, 0x34, 0x4c);
    let mut style = PanelStyle {
        ears: Ears::Custom(plumage_ear),
        surface: Surface::Custom(bird_and_bloom),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0x90, 0xac),
            name: jewel_name,
            section: feather_title,
        },
        knobs: Knobs::Custom(feather_knob),
        windows: Windows::Custom(iridescent),
        button: Some(ruby_key),
        lcd_text: JADE,
        lcd_muted: rgb(0x5c, 0xc0, 0xa4),
        button_text: rgb(0xff, 0xee, 0xf0),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = JADE;
    Look::new(t, rgb(0xff, 0x80, 0xa0), style)
}

fn jewel_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.2, 1.4);
    under.color = rgb(0x4c, 0x02, 0x1c);
    c.text(&under);
    c.text(&run);
}

/// A leaf-shaped feather: a lens from `from` to `to` of half width `w`.
fn feather(p: &mut BezPath, from: Point, to: Point, w: f64) {
    let d = to - from;
    let s = Vec2::new(-d.y, d.x).normalize() * w;
    p.move_to(from);
    p.quad_to(from + d * 0.55 + s * 1.6, to);
    p.quad_to(from + d * 0.55 - s * 0.9, from);
    p.close_path();
}

/// A title over a long quill.
fn feather_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 11.0;
    let mut quill = BezPath::new();
    feather(&mut quill, pt(s.rect.x0, y), pt(s.rect.x1, y - 0.5), 1.6);
    c.fill_with(
        quill,
        along(pt(s.rect.x0, y), pt(s.rect.x1, y), [RUBY, EMERALD, TEAL]),
    );
}

/// The bird hovering, wings raised, its long bill in a trumpet flower at the right.
fn bird_and_bloom(c: &mut DisplayList, _: &Theme, r: Rect) {
    // Scale-like feathers, very faint, over the whole panel.
    let mut scales = BezPath::new();
    let mut y = r.y0 + 8.0;
    let mut row = 0u32;
    while y < r.y1 + 8.0 {
        let mut x = r.x0 + if row.is_multiple_of(2) { 0.0 } else { 9.0 };
        while x < r.x1 {
            scales.extend(arc_path(pt(x, y - 6.0), 9.0, 0.5, 2.14).path_elements(0.3));
            x += 18.0;
        }
        y += 9.0;
        row += 1;
    }
    c.push_clip(&r.into());
    c.stroke(
        &scales.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(EMERALD, 0.13)),
    );
    if r.height() >= 90.0 {
        let body = pt(r.x1 - 200.0, r.y1 - 38.0);
        let at = |x: f64, y: f64| body + Vec2::new(x, y);
        // The far wing, then tail, body, head and near wing.
        let mut far = BezPath::new();
        for (i, tip) in [(-62.0, -34.0), (-48.0, -40.0), (-32.0, -42.0)]
            .into_iter()
            .enumerate()
        {
            feather(
                &mut far,
                at(-2.0 - i as f64 * 2.0, -8.0),
                at(tip.0, tip.1),
                5.0,
            );
        }
        c.fill_with(far, with_alpha(TEAL, 0.75));
        let mut tail = BezPath::new();
        for tip in [(-78.0, 20.0), (-74.0, 30.0), (-62.0, 36.0)] {
            feather(&mut tail, at(-18.0, 6.0), at(tip.0, tip.1), 4.6);
        }
        c.fill_with(
            tail,
            along(at(-78.0, 30.0), at(-18.0, 6.0), [TEAL, EMERALD]),
        );
        let mut form = BezPath::new();
        form.move_to(at(-26.0, 12.0));
        form.curve_to(at(-14.0, -8.0), at(2.0, -18.0), at(20.0, -20.0));
        form.curve_to(at(38.0, -24.0), at(46.0, -12.0), at(40.0, -6.0));
        form.curve_to(at(30.0, 8.0), at(4.0, 24.0), at(-26.0, 12.0));
        form.close_path();
        c.fill_with(
            form,
            along(
                at(0.0, -22.0),
                at(8.0, 20.0),
                [JADE, EMERALD, rgb(0xc8, 0xe8, 0xdc)],
            ),
        );
        let mut throat = BezPath::new();
        throat.move_to(at(41.0, -8.0));
        throat.curve_to(at(36.0, 4.0), at(24.0, 8.0), at(16.0, 8.0));
        throat.curve_to(at(20.0, -2.0), at(28.0, -10.0), at(41.0, -8.0));
        throat.close_path();
        c.fill_with(
            throat,
            along(
                at(20.0, 8.0),
                at(40.0, -10.0),
                [RUBY, rgb(0xff, 0x6c, 0x7c)],
            ),
        );
        c.fill_with(Circle::new(at(32.0, -15.0), 2.4), rgb(0x04, 0x0c, 0x0a));
        c.fill_with(Circle::new(at(32.7, -15.7), 0.7), Color::WHITE);
        let mut bill = BezPath::new();
        bill.move_to(at(41.0, -15.0));
        bill.quad_to(at(66.0, -16.0), at(98.0, -4.0));
        bill.quad_to(at(66.0, -12.0), at(42.0, -10.0));
        bill.close_path();
        c.fill_with(bill, rgb(0xd8, 0xc8, 0xa8));
        let mut wing = BezPath::new();
        for (i, tip) in [
            (-52.0, -20.0),
            (-36.0, -30.0),
            (-19.0, -36.0),
            (-3.0, -38.0),
        ]
        .into_iter()
        .enumerate()
        {
            feather(&mut wing, at(10.0 - i as f64, -4.0), at(tip.0, tip.1), 5.2);
        }
        c.fill_with(
            wing.clone(),
            along(at(10.0, -4.0), at(-40.0, -36.0), [EMERALD, JADE, TEAL]),
        );
        c.stroke(
            &wing.into(),
            &Stroke::new(0.7),
            &solid(rgb(0x04, 0x30, 0x28)),
        );
        // The flower and its stem.
        let mouth = at(94.0, -5.0);
        let mut stem = BezPath::new();
        stem.move_to(mouth + Vec2::new(52.0, 8.0));
        stem.quad_to(mouth + Vec2::new(68.0, 16.0), pt(r.x1 - 16.0, r.y1));
        c.stroke(&stem.into(), &round_stroke(2.4), &solid(TEAL));
        let mut bloom = BezPath::new();
        bloom.move_to(mouth + Vec2::new(-4.0, -18.0));
        bloom.quad_to(mouth + Vec2::new(18.0, -4.0), mouth + Vec2::new(52.0, 5.0));
        bloom.quad_to(mouth + Vec2::new(52.0, 13.0), mouth + Vec2::new(46.0, 12.0));
        bloom.quad_to(mouth + Vec2::new(14.0, 12.0), mouth + Vec2::new(-2.0, 22.0));
        bloom.quad_to(mouth + Vec2::new(9.0, 2.0), mouth + Vec2::new(-4.0, -18.0));
        bloom.close_path();
        c.fill_with(
            bloom,
            along(
                mouth,
                mouth + Vec2::new(50.0, 8.0),
                [rgb(0xff, 0x6c, 0x90), RUBY, rgb(0x8c, 0x08, 0x38)],
            ),
        );
        c.fill_with(
            Ellipse::new(mouth + Vec2::new(1.0, 2.0), (3.0, 15.0), 0.1),
            rgb(0x6c, 0x04, 0x28),
        );
        let mut pollen = BezPath::new();
        for d in [(-10.0, 8.0), (-8.0, 14.0), (-13.0, 2.0)] {
            pollen.extend(Circle::new(mouth + Vec2::new(d.0, d.1), 1.6).path_elements(0.2));
        }
        c.fill_with(pollen, GOLDEN);
    }
    c.pop_clip();
}

/// Overlapping feathers down the ear.
fn plumage_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut y = r.y1;
    let mut i = 0u32;
    c.push_clip(&r.into());
    while y > r.y0 - 20.0 {
        let mut plume = BezPath::new();
        let x = r.center().x + if i.is_multiple_of(2) { -3.0 } else { 3.0 };
        feather(&mut plume, pt(x, y - 24.0), pt(x, y), 7.0);
        let ink = [TEAL, EMERALD, TEAL, RUBY][(i % 4) as usize];
        c.fill_with(plume, ink);
        y -= 14.0;
        i += 1;
    }
    c.pop_clip();
}

/// A ring of little feathers round a dark eye; a ruby bill points.
fn feather_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.8),
        &solid(with_alpha(JADE, 0.45)),
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    let turn = KNOB_START + n * KNOB_SWEEP;
    let mut ring = BezPath::new();
    for i in 0..12u32 {
        let a = turn + f64::from(i) * std::f64::consts::TAU / 12.0;
        let d = Vec2::new(a.cos(), a.sin());
        feather(&mut ring, at + d * 6.0, at + d * 14.4, 3.0);
    }
    c.fill_with(
        ring,
        along(
            at - Vec2::new(10.0, 10.0),
            at + Vec2::new(10.0, 10.0),
            [JADE, EMERALD, TEAL],
        ),
    );
    c.fill_with(Circle::new(at, 8.4), t.knob_track);
    c.stroke_with(Circle::new(at, 8.4), 1.0, GOLDEN);
    let d = Vec2::new(turn.cos(), turn.sin());
    let s = Vec2::new(-d.y, d.x);
    let mut bill = BezPath::new();
    bill.move_to(at + d * 13.6);
    bill.line_to(at + s * 2.8);
    bill.line_to(at - s * 2.8);
    bill.close_path();
    c.fill_with(bill, rgb(0xff, 0xf0, 0xf2));
    c.fill_with(Circle::new(at, 2.6), RUBY);
}

/// A frame that runs from ruby to emerald.
fn iridescent(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r, 7.0),
        1.8,
        along(
            pt(r.x0, r.y0),
            pt(r.x1, r.y1),
            [RUBY, GOLDEN, JADE, EMERALD],
        ),
    );
}

/// A ruby key with a light on its upper edge.
fn ruby_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = r.height() / 2.0;
    c.fill_with(
        RoundedRect::from_rect(r, round),
        vgrad(r.y0, r.y1, rgb(0x78, 0x10, 0x34), t.button),
    );
    c.stroke_with(
        RoundedRect::from_rect(r, round),
        1.0,
        vgrad(r.y0, r.y1, rgb(0xff, 0x8c, 0xa4), rgb(0x8c, 0x0c, 0x34)),
    );
}
