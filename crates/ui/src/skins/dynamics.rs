//! The skins of the Dynamics: Hardware, Vault and Wrought Iron.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, gear_style, gear_tokens,
    light_tokens, rgb, skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.dynamics";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Vault => Some(vault()),
        SkinId::WroughtIron => Some(wrought_iron()),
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

/// A horizontal gradient from `x0` to `x1`.
fn across<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

/// The name over an offset print of `ink`.
fn shadowed(c: &mut DisplayList, run: TextRun, ink: Color) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.9, 1.2);
    under.color = ink;
    // A long name set small on one unit reads better without it.
    if run.size >= 12.0 {
        c.text(&under);
    }
    c.text(&run);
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

/// A closed polygon through `points`.
fn polygon(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(points[0]);
    for at in &points[1..] {
        p.line_to(*at);
    }
    p.close_path();
    p
}

// ---- Hardware ----

/// Warm ivory printing.
const IVORY: Color = rgb(0xf4, 0xee, 0xd2);
/// Olive drab.
const OLIVE: Color = rgb(0x5a, 0x60, 0x2c);
/// Where the olive half (the gate) meets the black half (the compressor).
const SPLIT: f64 = 316.0;

/// Two halves, olive for the gate and black for the compressor, with pointer knobs of ivory
/// bakelite.
fn hardware() -> Look {
    let mut t = skin_base(
        OLIVE,
        rgb(0x3e, 0x43, 0x1c),
        IVORY,
        rgb(0xe8, 0xe4, 0xcc),
        rgb(0x12, 0x12, 0x0e),
    );
    t.plate = OLIVE;
    gear_tokens(&mut t);
    t.section_line = IVORY.with_alpha(0.8);
    t.lcd = rgb(0x10, 0x10, 0x0a);
    t.button = rgb(0x1a, 0x1a, 0x14);
    t.on_accent = rgb(0x12, 0x12, 0x0e);
    // Amber bright enough for the olive half.
    t.warning = rgb(0xff, 0xdc, 0x8c);
    let style = PanelStyle {
        ears: Ears::Custom(two_tone_ear),
        surface: Surface::Custom(halves),
        knobs: Knobs::Custom(pointer_knob),
        lettering: Lettering::Custom {
            caption: IVORY,
            name: black_edge_name,
            section: stencil_title,
        },
        button: Some(ivory_edge_key),
        lcd_text: rgb(0xf4, 0xe4, 0x84),
        lcd_muted: rgb(0xb8, 0xb4, 0x80),
        button_text: IVORY,
        ..gear_style()
    };
    Look::new(t, rgb(0xf4, 0xe4, 0x84), style)
}

fn black_edge_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x14, 0x16, 0x08));
}

fn stencil_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, IVORY);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        2.0,
        with_alpha(IVORY, 0.85),
    );
}

/// Olive on the gate's end, black on the compressor's.
fn two_tone_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let (a, b) = if left {
        (rgb(0x6c, 0x72, 0x38), rgb(0x30, 0x34, 0x14))
    } else {
        (rgb(0x2a, 0x2a, 0x24), rgb(0x06, 0x06, 0x04))
    };
    c.fill_with(r, across(r.x0, r.x1, [a, b]));
}

/// The black half, the ivory band between the halves and cooling holes on the black.
fn halves(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.fill_with(
        Rect::new(SPLIT, r.y0, r.x1, r.y1),
        vgrad(r.y0, r.y1, rgb(0x22, 0x22, 0x1e), rgb(0x0a, 0x0a, 0x08)),
    );
    c.fill_with(Rect::new(SPLIT - 2.2, r.y0, SPLIT, r.y1), IVORY);
    c.fill_with(
        Rect::new(SPLIT + 1.0, r.y0, SPLIT + 2.0, r.y1),
        rgb(0xd8, 0x8c, 0x1c),
    );
    let mut holes = BezPath::new();
    let h = r.height();
    let rows = ((h - 16.0) / 8.0).floor().max(2.0) as u32;
    for row in 0..rows.min(8) {
        for col in 0..6u32 {
            let x = 692.0 + 9.0 * f64::from(col) + if row.is_multiple_of(2) { 0.0 } else { 4.5 };
            let y = h / 2.0 + (f64::from(row) - f64::from(rows.min(8) - 1) / 2.0) * 8.0;
            holes.move_to(pt(x, y));
            holes.line_to(pt(x + 0.1, y));
        }
    }
    let holes: crate::canvas::Geom = holes.into();
    c.stroke(&holes, &round_stroke(5.0), &solid(rgb(0x00, 0x00, 0x00)));
    c.stroke(&holes, &round_stroke(1.4), &solid(with_alpha(IVORY, 0.2)));
}

/// A bakelite pointer knob: a round base and a beak that shows the value.
fn pointer_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=6u32 {
        let p = on(at, 19.0, f64::from(i) / 6.0);
        ticks.move_to(p);
        ticks.line_to(p + Vec2::new(0.1, 0.0));
    }
    c.stroke(&ticks.into(), &round_stroke(1.8), &solid(IVORY));
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.0), &solid(accent));
    }
    let a = KNOB_START + n * KNOB_SWEEP;
    let along = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-along.y, along.x);
    let beak = polygon(&[
        at + side * 9.5,
        at + along * 16.0 + side * 1.6,
        at + along * 16.0 - side * 1.6,
        at - side * 9.5,
        at - along * 9.5 - side * 5.0,
        at - along * 9.5 + side * 5.0,
    ]);
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 3.0), 12.5),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(Circle::new(at, 12.0), rgb(0x14, 0x12, 0x0c));
    c.stroke_with(Circle::new(at, 12.0), 0.9, with_alpha(IVORY, 0.45));
    c.fill_with(
        beak,
        vgrad(
            at.y - 14.0,
            at.y + 14.0,
            rgb(0x48, 0x44, 0x34),
            rgb(0x0c, 0x0a, 0x06),
        ),
    );
    c.stroke(
        &Line::new(at - along * 4.0, at + along * 15.0).into(),
        &round_stroke(2.2),
        &solid(IVORY),
    );
}

fn ivory_edge_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 1.0, with_alpha(IVORY, 0.7));
}

// ---- Vault ----

/// Brass of the fittings.
const BRASS: Color = rgb(0xd8, 0xae, 0x58);
/// The ink engraved in the steel.
const ENGRAVE: Color = rgb(0x0c, 0x0e, 0x12);

/// Brushed steel with a round bolted door at the end, brass combination dials and brass rails.
fn vault() -> Look {
    let top = rgb(0xc6, 0xcb, 0xd2);
    let mut t = skin_base(
        top,
        rgb(0x9c, 0xa2, 0xac),
        ENGRAVE,
        rgb(0x14, 0x17, 0x1d),
        rgb(0x50, 0x56, 0x60),
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.warning = rgb(0x46, 0x22, 0x00);
    t.screw_light = rgb(0xf4, 0xdc, 0x9c);
    t.screw_dark = rgb(0x7c, 0x5c, 0x1c);
    t.lcd = rgb(0x14, 0x14, 0x16);
    t.button = rgb(0x2a, 0x2e, 0x36);
    t.name_size = 15.0;
    let style = PanelStyle {
        ears: Ears::Custom(hinge_ear),
        surface: Surface::Custom(door),
        knobs: Knobs::Custom(dial),
        lettering: Lettering::Custom {
            caption: ENGRAVE,
            name: engraved_name,
            section: brass_rail_title,
        },
        button: Some(brass_key),
        lcd_text: rgb(0xff, 0xd8, 0x80),
        lcd_muted: rgb(0xc0, 0xa4, 0x6c),
        button_text: rgb(0xf8, 0xec, 0xcc),
        ..gear_style()
    };
    Look::new(t, rgb(0x6c, 0x48, 0x06), style)
}

fn engraved_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, with_alpha(Color::WHITE, 0.85));
}

fn brass_rail_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, ENGRAVE);
    let y = s.rect.y0 + 10.4;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        2.6,
        rgb(0x8c, 0x68, 0x20),
    );
    c.stroke_with(
        Line::new(pt(s.rect.x0, y - 0.7), pt(s.rect.x1, y - 0.7)),
        0.8,
        BRASS,
    );
    for x in [s.rect.x0 + 2.0, s.rect.x1 - 2.0] {
        c.fill_with(Circle::new(pt(x, y), 2.6), BRASS);
    }
}

/// Heavy strap hinges on the frame.
fn hinge_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let barrel = across(
        r.x0 + 2.0,
        r.x1 - 2.0,
        [
            rgb(0x70, 0x52, 0x18),
            rgb(0xf8, 0xe0, 0x9c),
            rgb(0x60, 0x44, 0x10),
        ],
    );
    let mut y = 4.0;
    while y + 16.0 < r.y1 {
        for y0 in [y, r.y1.min(76.0) + y - 24.0] {
            if y0 + 16.0 < r.y1 {
                c.fill_with(
                    RoundedRect::new(r.x0 + 2.0, y0, r.x1 - 2.0, y0 + 16.0, 3.0),
                    barrel.clone(),
                );
            }
        }
        y += 76.0;
    }
}

/// Brushed steel, rivets along the foot and the round door at the right end.
fn door(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut lines = BezPath::new();
    let mut y = r.y0 + 1.5;
    let mut i = 0u32;
    while y < r.y1 {
        let x = r.x0 + f64::from((i * 53 + 7) % 89) * 3.0;
        lines.move_to(pt(x, y));
        lines.line_to(pt((x + 420.0).min(r.x1), y));
        y += 2.4;
        i += 1;
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.3)),
    );
    let h = r.height();
    let mut rivets = BezPath::new();
    let mut x = r.x0 + 100.0;
    while x < 670.0 {
        rivets.extend(Circle::new(pt(x, h - 3.4), 2.0).path_elements(0.2));
        x += 38.0;
    }
    c.fill_with(rivets, rgb(0x54, 0x5a, 0x66));
    // The door.
    c.push_clip(&r.into());
    let at = pt(r.x1 - 16.0, h / 2.0);
    let big = (h * 0.62).min(48.0);
    c.fill_with(Circle::new(at, big + 2.0), rgb(0x34, 0x38, 0x42));
    c.fill_with(
        Circle::new(at, big),
        vgrad(
            at.y - big,
            at.y + big,
            rgb(0xe8, 0xec, 0xf0),
            rgb(0x5c, 0x64, 0x70),
        ),
    );
    c.fill_with(
        Circle::new(at, big * 0.72),
        vgrad(
            at.y - big,
            at.y + big,
            rgb(0x5c, 0x64, 0x70),
            rgb(0xd8, 0xdc, 0xe4),
        ),
    );
    let mut bolts = BezPath::new();
    for i in 0..14u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 14.0;
        let p = at + Vec2::new(a.cos(), a.sin()) * big * 0.86;
        bolts.extend(Circle::new(p, big * 0.075).path_elements(0.2));
    }
    c.fill_with(bolts, rgb(0x2a, 0x2e, 0x36));
    let mut spokes = BezPath::new();
    for i in 0..5u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 5.0 + 0.3;
        spokes.move_to(at);
        spokes.line_to(at + Vec2::new(a.cos(), a.sin()) * big * 0.62);
    }
    let spokes: crate::canvas::Geom = spokes.into();
    c.stroke(&spokes, &round_stroke(5.0), &solid(rgb(0x6c, 0x50, 0x18)));
    c.stroke(&spokes, &round_stroke(2.4), &solid(BRASS));
    c.stroke_with(Circle::new(at, big * 0.42), 3.0, BRASS);
    c.fill_with(Circle::new(at, big * 0.14), rgb(0xf4, 0xd8, 0x8c));
    c.pop_clip();
}

/// A combination dial: a brass ring cut with notches round a steel boss.
fn dial(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.8), 15.0),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        Circle::new(at, 14.8),
        vgrad(
            at.y - 14.8,
            at.y + 14.8,
            rgb(0xfa, 0xe4, 0xa4),
            rgb(0x84, 0x60, 0x1c),
        ),
    );
    // The notches turn with the dial.
    let mut notches = BezPath::new();
    for i in 0..20u32 {
        let a = KNOB_START + n * KNOB_SWEEP + f64::from(i) * std::f64::consts::PI / 10.0;
        let d = Vec2::new(a.cos(), a.sin());
        notches.move_to(at + d * 11.4);
        notches.line_to(at + d * if i.is_multiple_of(5) { 14.6 } else { 13.6 });
    }
    c.stroke(
        &notches.into(),
        &Stroke::new(0.9),
        &solid(rgb(0x3c, 0x28, 0x06)),
    );
    c.fill_with(
        Circle::new(at, 9.6),
        vgrad(
            at.y - 9.6,
            at.y + 9.6,
            rgb(0x4c, 0x52, 0x5e),
            rgb(0x14, 0x17, 0x1d),
        ),
    );
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 9.0, n)).into(),
        &round_stroke(2.6),
        &solid(Color::WHITE),
    );
    c.stroke(
        &Line::new(on(at, 11.0, n), on(at, 14.6, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x14, 0x10, 0x04)),
    );
}

fn brass_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r, 3.0),
        vgrad(r.y0, r.y1, rgb(0xf4, 0xd8, 0x90), rgb(0x84, 0x60, 0x1c)),
    );
    c.fill_with(RoundedRect::from_rect(r.inset(-1.8), 2.0), t.button);
}

// ---- Wrought Iron ----

/// Black iron.
const IRON: Color = rgb(0x08, 0x0a, 0x0c);
/// The last light of the day.
const PEACH: Color = rgb(0xf4, 0xbc, 0x90);

/// Black iron scrolls against a dusk sky at the end of a deep green panel; rosette knobs.
fn wrought_iron() -> Look {
    let top = rgb(0x24, 0x46, 0x3e);
    let mut t = skin_base(
        top,
        rgb(0x0e, 0x22, 0x1e),
        rgb(0xf8, 0xea, 0xda),
        rgb(0xe4, 0xd8, 0xc8),
        IRON,
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.screw_light = rgb(0x8c, 0x90, 0x94);
    t.screw_dark = rgb(0x24, 0x28, 0x2c);
    t.lcd = rgb(0x06, 0x12, 0x10);
    t.button = IRON;
    t.on_accent = IRON;
    let style = PanelStyle {
        ears: Ears::Custom(railing_ear),
        surface: Surface::Custom(scrollwork),
        knobs: Knobs::Custom(rosette),
        lettering: Lettering::Custom {
            caption: PEACH,
            name: iron_name,
            section: iron_title,
        },
        button: Some(forged_key),
        lcd_text: PEACH,
        lcd_muted: rgb(0xa8, 0xc0, 0xac),
        button_text: rgb(0xf8, 0xea, 0xda),
        ..gear_style()
    };
    Look::new(t, rgb(0xff, 0xa4, 0x6c), style)
}

fn iron_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, IRON);
}

/// A curl of iron: a spiral from radius `r` at `from`, turning the way of `turn`.
fn curl(p: &mut BezPath, at: Point, r: f64, from: f64, turn: f64) {
    const STEPS: u32 = 26;
    for i in 0..=STEPS {
        let k = f64::from(i) / f64::from(STEPS);
        let a = from + turn * k * 1.6 * std::f64::consts::TAU;
        let q = at + Vec2::new(a.cos(), a.sin()) * r * (1.0 - 0.8 * k);
        if i == 0 {
            p.move_to(q);
        } else {
            p.line_to(q);
        }
    }
}

/// A forged rail with a curl at each end.
fn iron_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, PEACH);
    let y = s.rect.y0 + 10.0;
    let (x0, x1) = (s.rect.x0, s.rect.x1);
    let mut rail = BezPath::new();
    rail.move_to(pt(x0, y));
    rail.line_to(pt(x1 - 5.0, y));
    curl(
        &mut rail,
        pt(x1 - 5.0, y - 3.4),
        3.4,
        std::f64::consts::FRAC_PI_2,
        -1.0,
    );
    c.stroke(
        &rail.into(),
        &round_stroke(1.5),
        &solid(with_alpha(PEACH, 0.85)),
    );
}

/// Railings with spear heads.
fn railing_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        vgrad(r.y0, r.y1, rgb(0x6c, 0x44, 0x4c), rgb(0x34, 0x28, 0x34)),
    );
    let mut bars = BezPath::new();
    let mut heads = BezPath::new();
    for x in [r.x0 + 2.0, r.x1 - 2.0] {
        bars.move_to(pt(x, r.y0 + 9.0));
        bars.line_to(pt(x, r.y1));
        heads.extend(polygon(&[
            pt(x - 2.6, r.y0 + 10.0),
            pt(x, r.y0 + 2.0),
            pt(x + 2.6, r.y0 + 10.0),
        ]));
    }
    c.stroke(&bars.into(), &Stroke::new(2.6), &solid(IRON));
    c.fill_with(heads, IRON);
}

/// The dusk behind the gate at the right end, and the iron drawn against it.
fn scrollwork(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let sky = Rect::new(682.0, r.y0, r.x1, r.y1);
    c.fill_with(
        sky,
        vgrad(r.y0, h, rgb(0x6c, 0x44, 0x6c), rgb(0xf8, 0x9c, 0x64)),
    );
    c.fill_with(
        Rect::new(668.0, r.y0, 682.0, r.y1),
        across(
            668.0,
            682.0,
            [
                with_alpha(rgb(0x6c, 0x50, 0x5c), 0.0),
                with_alpha(rgb(0x6c, 0x50, 0x5c), 0.55),
            ],
        ),
    );
    c.push_clip(&sky.into());
    let mid = 713.0;
    let k = (h / 76.0).min(1.0);
    let mut iron = BezPath::new();
    // Two pairs of scrolls, mirrored about the upright.
    for side in [-1.0, 1.0] {
        let turn = side;
        let from = if side > 0.0 {
            std::f64::consts::PI
        } else {
            0.0
        };
        curl(
            &mut iron,
            pt(mid + side * 12.0, h / 2.0 - 16.0 * k),
            12.0 * k,
            from,
            turn,
        );
        curl(
            &mut iron,
            pt(mid + side * 12.0, h / 2.0 + 16.0 * k),
            12.0 * k,
            from,
            -turn,
        );
    }
    let mut bars = BezPath::new();
    for x in [mid, mid - 27.0, mid + 27.0] {
        bars.move_to(pt(x, 8.0 * k));
        bars.line_to(pt(x, h));
    }
    for y in [13.0 * k, h - 9.0 * k] {
        bars.move_to(pt(sky.x0, y));
        bars.line_to(pt(r.x1, y));
    }
    c.stroke(&iron.into(), &round_stroke(2.6 * k.max(0.6)), &solid(IRON));
    c.stroke(&bars.into(), &Stroke::new(2.4), &solid(IRON));
    let mut tips = BezPath::new();
    for x in [mid, mid - 27.0, mid + 27.0] {
        tips.extend(polygon(&[
            pt(x - 3.4, 9.0 * k),
            pt(x, 1.0),
            pt(x + 3.4, 9.0 * k),
        ]));
    }
    c.fill_with(tips, IRON);
    c.pop_clip();
}

/// A forged rosette: eight round lobes of black iron with a bright rim, and a copper pointer.
fn rosette(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 18.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(PEACH, 0.35)),
    );
    if let Some(arc) = value_arc(at, 18.0, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    let mut lobes = BezPath::new();
    for i in 0..8u32 {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_4;
        lobes.extend(Circle::new(at + Vec2::new(a.cos(), a.sin()) * 9.6, 4.8).path_elements(0.1));
    }
    let lobes: crate::canvas::Geom = lobes.into();
    c.stroke(&lobes, &Stroke::new(1.8), &solid(rgb(0x84, 0x9c, 0x94)));
    c.fill(&lobes, &solid(IRON));
    c.fill_with(
        Circle::new(at, 10.4),
        vgrad(at.y - 10.4, at.y + 10.4, rgb(0x3c, 0x42, 0x44), IRON),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 12.4, n)).into(),
        &round_stroke(2.6),
        &solid(rgb(0xff, 0xd8, 0xbc)),
    );
}

fn forged_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 7.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 7.0), 1.4, rgb(0x84, 0x9c, 0x94));
}
