//! The skins of the Tuner: Hardware, Strobe and Luthier.

use super::eq::{across, on, shadowed, title, value_arc};
use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.tuner";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Strobe => Some(strobe()),
        SkinId::Luthier => Some(luthier()),
        _ => None,
    }
}

// ---- Hardware: black and chrome ----

const CHROME: [Color; 3] = [
    rgb(0xf4, 0xf8, 0xfc),
    rgb(0x8c, 0x94, 0xa0),
    rgb(0x3c, 0x42, 0x4c),
];

/// Black lacquer, chrome rails and knobs, strings stretched across the foot.
fn hardware() -> Look {
    let top = rgb(0x1a, 0x1c, 0x22);
    let mut t = skin_base(
        top,
        rgb(0x02, 0x02, 0x04),
        rgb(0xfa, 0xfc, 0xff),
        rgb(0xd0, 0xd6, 0xde),
        rgb(0x50, 0x56, 0x60),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = CHROME[0].with_alpha(0.6);
    t.screw_light = CHROME[0];
    t.screw_dark = CHROME[2];
    t.lcd = rgb(0x05, 0x07, 0x0a);
    t.button = rgb(0x14, 0x16, 0x1c);
    let mut style = PanelStyle {
        ears: Ears::Custom(chrome_ear),
        surface: Surface::Custom(strings),
        picture: Some(standing_wave),
        knobs: Knobs::Custom(chrome_knob),
        windows: Windows::Custom(chrome_bezel),
        button: Some(chrome_key),
        lcd_text: rgb(0xe8, 0xf4, 0xff),
        lcd_muted: rgb(0x94, 0xa4, 0xbc),
        button_text: rgb(0xf4, 0xf8, 0xfc),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0xc8, 0xe0, 0xf4), style)
}

/// Six strings from the fifth of the panel to its end, thickest first, over two chrome bridges.
fn strings(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (a, b) = (240.0, 716.0);
    for i in 0..6u32 {
        let y = r.y0 + 124.0 + f64::from(i) * 16.0;
        let thick = 3.4 - f64::from(i) * 0.5;
        c.stroke_with(
            Line::new(pt(a, y + 1.6), pt(b, y + 1.6)),
            thick,
            with_alpha(Color::BLACK, 0.6),
        );
        c.stroke_with(Line::new(pt(a, y), pt(b, y)), thick, rgb(0xac, 0xb4, 0xc0));
        c.stroke_with(
            Line::new(pt(a, y - thick * 0.25), pt(b, y - thick * 0.25)),
            thick * 0.3,
            CHROME[0],
        );
    }
    // The fifth string has just been struck.
    let y = r.y0 + 124.0 + 4.0 * 16.0;
    let mut ring = BezPath::new();
    for way in [-1.0, 1.0] {
        ring.move_to(pt(a, y));
        ring.quad_to(pt((a + b) / 2.0, y + way * 16.0), pt(b, y));
    }
    c.stroke(
        &ring.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(CHROME[0], 0.55)),
    );
    for x in [a, b] {
        let bridge = Rect::new(x - 5.0, r.y0 + 114.0, x + 5.0, r.y0 + 214.0);
        c.fill_with(
            RoundedRect::from_rect(bridge, 5.0),
            across(bridge.x0, bridge.x1, [CHROME[2], CHROME[0], CHROME[2]]),
        );
        for yy in [bridge.y0 + 4.0, bridge.y1 - 4.0] {
            c.fill_with(Circle::new(pt(x, yy), 2.0), Color::BLACK);
        }
    }
}

/// A vibrating string seen as its standing waves, between two chrome stops.
fn standing_wave(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let (a, b) = (area.y0 + 9.0, area.y1 - 9.0);
    let span = b - a;
    for (loops, wide, alpha) in [(1.0, 27.0, 0.95), (2.0, 17.0, 0.6), (3.0, 10.0, 0.45)] {
        let mut wave = BezPath::new();
        let step = span / loops;
        for side in [-1.0, 1.0] {
            let mut way = side;
            let mut y = a;
            wave.move_to(pt(cx, y));
            for _ in 0..loops as u32 {
                wave.quad_to(pt(cx + way * wide * 2.0, y + step / 2.0), pt(cx, y + step));
                way = -way;
                y += step;
            }
        }
        c.stroke(
            &wave.into(),
            &Stroke::new(1.2),
            &solid(with_alpha(CHROME[0], alpha)),
        );
    }
    c.stroke_with(Line::new(pt(cx, a), pt(cx, b)), 0.8, CHROME[1]);
    for y in [a, b] {
        let stop = RoundedRect::new(cx - 17.0, y - 5.0, cx + 17.0, y + 5.0, 5.0);
        c.fill_with(stop, vgrad(y - 5.0, y + 5.0, CHROME[0], CHROME[2]));
        c.fill_with(Circle::new(pt(cx, y), 2.0), Color::BLACK);
    }
}

fn chrome_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [
                CHROME[2],
                CHROME[0],
                CHROME[1],
                rgb(0x1c, 0x20, 0x28),
                CHROME[1],
            ],
        ),
    );
}

fn chrome_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.4),
        &solid(rgb(0x30, 0x36, 0x40)),
    );
    if let Some(arc) = value_arc(at, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 3.0), 13.2),
        with_alpha(Color::BLACK, 0.55),
    );
    c.fill_with(
        Circle::new(at, 13.2),
        vgrad(at.y - 13.2, at.y + 13.2, CHROME[0], CHROME[2]),
    );
    c.fill_with(
        Circle::new(at, 10.0),
        vgrad(at.y - 10.0, at.y + 10.0, CHROME[1], CHROME[0]),
    );
    // Spun metal: bright wedges.
    for from in [3.6, 0.45] {
        let mut wedge = arc_path(at, 9.6, from, 0.7);
        wedge.line_to(at);
        wedge.close_path();
        c.fill_with(wedge, with_alpha(Color::WHITE, 0.55));
    }
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 12.0, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x08, 0x0a, 0x0e)),
    );
    let _ = t;
}

fn chrome_bezel(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(1.0, 1.0), 6.0),
        3.2,
        vgrad(r.y0, r.y1, CHROME[0], CHROME[2]),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(3.2, 3.2), 8.0),
        0.8,
        with_alpha(CHROME[0], 0.45),
    );
}

fn chrome_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r, 3.0),
        1.4,
        vgrad(r.y0, r.y1, CHROME[0], CHROME[2]),
    );
}

// ---- Strobe ----

const AMBER: Color = rgb(0xff, 0xac, 0x14);
const WHITE: Color = rgb(0xf4, 0xf0, 0xe4);
const PITCH: Color = rgb(0x0a, 0x09, 0x07);

/// The turning disc of a strobe: rings of black and white stripes, lit amber.
fn strobe() -> Look {
    let top = rgb(0x26, 0x1c, 0x0a);
    let mut t = skin_base(
        top,
        rgb(0x12, 0x0d, 0x04),
        rgb(0xff, 0xf8, 0xe8),
        rgb(0xf0, 0xd8, 0xac),
        PITCH,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = AMBER.with_alpha(0.8);
    t.screw_light = rgb(0xf8, 0xd0, 0x80);
    t.screw_dark = rgb(0x6c, 0x48, 0x10);
    t.lcd = rgb(0x0e, 0x09, 0x02);
    t.button = rgb(0x1c, 0x14, 0x06);
    t.knob_track = rgb(0x06, 0x04, 0x00);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(stripe_ear),
        surface: Surface::Custom(great_disc),
        picture: Some(small_disc),
        lettering: Lettering::Custom {
            caption: AMBER,
            name: strobe_name,
            section: stripe_title,
        },
        knobs: Knobs::Custom(disc_knob),
        windows: Windows::Custom(lamp_window),
        button: Some(amber_key),
        lcd_text: rgb(0xff, 0xc8, 0x58),
        lcd_muted: rgb(0xc8, 0x94, 0x3c),
        button_text: rgb(0xfc, 0xec, 0xc8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, AMBER, style)
}

/// Rings of alternating segments about `at`, each ring twice as fine as the one inside it.
fn rings(c: &mut DisplayList, at: Point, radii: &[(f64, f64, u32)], light: Color) {
    for (k, (inner, outer, n)) in radii.iter().enumerate() {
        let mut stripes = BezPath::new();
        let step = std::f64::consts::TAU / f64::from(*n);
        for i in 0..*n {
            // Each ring lags a little, as a turning disc does.
            let from = f64::from(i) * step + k as f64 * step * 0.35;
            let p = |r: f64, a: f64| at + Vec2::new(a.cos(), a.sin()) * r;
            stripes.move_to(p(*inner, from));
            stripes.line_to(p(*outer, from));
            stripes.line_to(p(*outer, from + step * 0.5));
            stripes.line_to(p(*inner, from + step * 0.5));
            stripes.close_path();
        }
        c.fill_with(stripes, light);
    }
}

fn great_disc(c: &mut DisplayList, _: &Theme, r: Rect) {
    // A folded strip has no room for it.
    if r.height() < 60.0 {
        return;
    }
    // Half a disc rising from the foot, in the empty right of the panel.
    let hub = pt(530.0, r.y1 + 30.0);
    c.fill_with(Circle::new(hub, 152.0), PITCH);
    rings(
        c,
        hub,
        &[(48.0, 72.0, 16), (78.0, 102.0, 32), (108.0, 128.0, 48)],
        with_alpha(AMBER, 0.85),
    );
    rings(c, hub, &[(133.0, 145.0, 64)], WHITE);
    for (radius, ink) in [(152.0, AMBER), (44.0, AMBER)] {
        c.stroke_with(Circle::new(hub, radius), 1.6, ink);
    }
}

fn small_disc(c: &mut DisplayList, _: &Theme, area: Rect) {
    let at = area.center();
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    c.fill_with(Circle::new(at, 38.0 * k), PITCH);
    rings(c, at, &[(9.0 * k, 18.0 * k, 8)], AMBER);
    rings(c, at, &[(20.0 * k, 28.0 * k, 16)], WHITE);
    rings(c, at, &[(30.0 * k, 36.0 * k, 32)], AMBER);
    c.stroke_with(Circle::new(at, 38.0 * k), 1.6, AMBER);
    c.fill_with(Circle::new(at, 6.0 * k), AMBER);
    c.fill_with(Circle::new(at, 2.2 * k), PITCH);
}

fn stripe_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut white = BezPath::new();
    let mut y = r.y0 + 2.0;
    // Stripes that narrow down the end, as they seem to when they turn.
    let mut tall = 12.0;
    while y < r.y1 - 2.0 {
        white.move_to(pt(r.x0, y));
        white.line_to(pt(r.x1, y));
        white.line_to(pt(r.x1, (y + tall).min(r.y1)));
        white.line_to(pt(r.x0, (y + tall).min(r.y1)));
        white.close_path();
        y += tall * 2.0;
        tall = (tall * 0.9_f64).max(3.0);
    }
    c.fill_with(white, WHITE);
}

fn strobe_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut ghost = run.clone();
    ghost.pos.x += 3.0;
    ghost.color = with_alpha(AMBER, 0.45);
    c.text(&ghost);
    shadowed(c, run, rgb(0xb0, 0x70, 0x00), Vec2::new(1.4, 0.0));
}

fn stripe_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.0;
    let mut dashes = BezPath::new();
    let mut x = s.rect.x0;
    while x < s.rect.x1 {
        dashes.move_to(pt(x, y));
        dashes.line_to(pt((x + 5.0).min(s.rect.x1), y));
        x += 10.0;
    }
    c.stroke(&dashes.into(), &Stroke::new(2.4), &solid(AMBER));
}

fn disc_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(2.6),
        &solid(with_alpha(AMBER, 0.25)),
    );
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    c.fill_with(Circle::new(at, 13.6), t.knob_track);
    rings(c, at, &[(8.6, 12.4, 12)], WHITE);
    c.stroke_with(Circle::new(at, 13.6), 1.0, AMBER);
    c.fill_with(Circle::new(at, 7.4), rgb(0x2c, 0x22, 0x10));
    let line = Line::new(on(at, 1.0, n), on(at, 12.6, n));
    c.stroke(&line.into(), &round_stroke(4.4), &solid(PITCH));
    c.stroke(&line.into(), &round_stroke(2.4), &solid(AMBER));
}

fn lamp_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 4.0, with_alpha(AMBER, 0.22));
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 1.4, AMBER);
}

fn amber_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r, t.button);
    c.stroke_with(r, 1.2, AMBER);
}

// ---- Luthier ----

const EBONY: Color = rgb(0x1e, 0x10, 0x08);
const ROSEWOOD: Color = rgb(0x5c, 0x24, 0x10);
const SPRUCE: Color = rgb(0xec, 0xcc, 0x94);
const PEARL: Color = rgb(0xf4, 0xee, 0xe0);

/// A spruce top on the bench: fine grain, a sound hole, shavings and a neck waiting.
fn luthier() -> Look {
    let top = rgb(0xf0, 0xd4, 0x9c);
    let mut t = skin_base(
        top,
        rgb(0xdc, 0xb8, 0x7c),
        EBONY,
        rgb(0x36, 0x1c, 0x0a),
        rgb(0x6c, 0x34, 0x18),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = ROSEWOOD.with_alpha(0.8);
    t.lcd = rgb(0x22, 0x0e, 0x08);
    t.button = ROSEWOOD;
    t.screw_light = rgb(0xf4, 0xd8, 0x90);
    t.screw_dark = rgb(0x84, 0x5c, 0x1c);
    t.knob_top = rgb(0x44, 0x28, 0x18);
    t.knob_bottom = rgb(0x10, 0x08, 0x04);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(bound_edge),
        surface: Surface::Custom(spruce_top),
        picture: Some(headstock),
        lettering: Lettering::Custom {
            caption: ROSEWOOD,
            name: inlaid_name,
            section: purfled_title,
        },
        knobs: Knobs::Custom(peg_knob),
        windows: Windows::Custom(inlay_window),
        button: Some(rosewood_key),
        lcd_text: rgb(0xff, 0xe4, 0xb4),
        lcd_muted: rgb(0xd0, 0x9c, 0x6c),
        button_text: PEARL,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, ROSEWOOD, style)
}

fn spruce_top(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut fine, mut broad) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 3.0;
    let mut i = 0u32;
    while y < r.y1 {
        let p = if i.is_multiple_of(4) {
            &mut broad
        } else {
            &mut fine
        };
        let drift = f64::from(i % 5) - 2.0;
        p.move_to(pt(r.x0, y));
        p.quad_to(pt(r.x0 + r.width() * 0.5, y + drift), pt(r.x1, y));
        y += 4.0 + f64::from(i * 3 % 5);
        i += 1;
    }
    c.stroke(
        &fine.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(rgb(0xa0, 0x6c, 0x30), 0.28)),
    );
    c.stroke(
        &broad.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(rgb(0xa0, 0x6c, 0x30), 0.2)),
    );
    // A folded strip has room for the grain alone.
    if r.height() < 60.0 {
        return;
    }
    // The sound hole with its rosette, half off the foot.
    let hole = pt(606.0, r.y1 + 8.0);
    for (radius, width, ink) in [
        (112.0, 2.0, ROSEWOOD),
        (104.0, 9.0, EBONY),
        (96.0, 1.2, PEARL),
        (90.0, 4.0, ROSEWOOD),
    ] {
        c.stroke_with(Circle::new(hole, radius), width, ink);
    }
    c.fill_with(Circle::new(hole, 78.0), EBONY);
    let mut pearls = BezPath::new();
    for i in 0..40u32 {
        let a = std::f64::consts::PI * (1.0 + f64::from(i) / 40.0);
        let p = hole + Vec2::new(a.cos(), a.sin()) * 104.0;
        pearls.move_to(p);
        pearls.line_to(p + Vec2::new(0.2, 0.0));
    }
    c.stroke(&pearls.into(), &round_stroke(4.0), &solid(SPRUCE));
    // Strings over the hole.
    let mut wires = BezPath::new();
    for k in 0..6u32 {
        let y = r.y1 - 62.0 + f64::from(k) * 10.0;
        wires.move_to(pt(420.0, y));
        wires.line_to(pt(r.x1, y));
    }
    c.stroke(
        &wires.into(),
        &Stroke::new(1.2),
        &solid(rgb(0xb8, 0xb0, 0x9c)),
    );
    // Curls of shaving on the bench.
    for (x, y, size) in [
        (268.0, 190.0, 15.0),
        (322.0, 204.0, 10.0),
        (226.0, 208.0, 8.0),
    ] {
        let at = pt(x, r.y0 + y);
        let mut curl = BezPath::new();
        curl.move_to(at + Vec2::new(size * 2.4, size * 0.7));
        for i in 0..=30u32 {
            let a = 1.2 + f64::from(i) * 0.36;
            let rr = size * (1.0 - f64::from(i) * 0.026);
            curl.line_to(at + Vec2::new(a.cos(), a.sin()) * rr);
        }
        c.stroke(
            &curl.clone().into(),
            &round_stroke(5.0),
            &solid(with_alpha(ROSEWOOD, 0.45)),
        );
        c.stroke(
            &curl.into(),
            &round_stroke(3.4),
            &solid(rgb(0xfa, 0xe4, 0xb4)),
        );
    }
}

/// A carved head with three pegs a side, the strings running down to the nut.
fn headstock(c: &mut DisplayList, _: &Theme, area: Rect) {
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let o = pt(area.center().x - 40.0 * k, area.y0);
    let p = |x: f64, y: f64| o + Vec2::new(x, y) * k;
    let mut pegs = BezPath::new();
    for y in [17.0, 32.0, 47.0] {
        for x in [13.0, 67.0] {
            pegs.move_to(p(x, y));
            pegs.line_to(p(40.0, y));
        }
    }
    c.stroke(
        &pegs.into(),
        &round_stroke(3.0 * k),
        &solid(rgb(0x8c, 0x68, 0x2c)),
    );
    for y in [17.0, 32.0, 47.0] {
        for x in [11.0, 69.0] {
            c.fill_with(
                RoundedRect::from_rect(
                    Rect::from_points(p(x - 6.0, y - 5.0), p(x + 6.0, y + 5.0)),
                    5.0 * k,
                ),
                EBONY,
            );
        }
    }
    let mut head = BezPath::new();
    head.move_to(p(33.0, 64.0));
    head.line_to(p(24.0, 10.0));
    head.quad_to(p(32.0, 0.0), p(40.0, 8.0));
    head.quad_to(p(48.0, 0.0), p(56.0, 10.0));
    head.line_to(p(47.0, 64.0));
    head.close_path();
    c.fill_with(
        head.clone(),
        across(
            p(24.0, 0.0).x,
            p(56.0, 0.0).x,
            [ROSEWOOD, rgb(0x8c, 0x44, 0x20), ROSEWOOD],
        ),
    );
    c.stroke_with(head, 1.2, PEARL);
    // The neck and the nut.
    c.fill_with(Rect::from_points(p(33.0, 64.0), p(47.0, 78.0)), EBONY);
    c.fill_with(Rect::from_points(p(32.0, 62.0), p(48.0, 66.0)), PEARL);
    let mut wires = BezPath::new();
    for i in 0..6u32 {
        let post_y = 17.0 + f64::from(i % 3) * 15.0;
        let x = 34.5 + f64::from(i) * 2.2;
        let post_x = if i < 3 {
            31.0 + f64::from(i)
        } else {
            49.0 - f64::from(5 - i)
        };
        wires.move_to(p(x, 78.0));
        wires.line_to(p(x, 64.0));
        wires.line_to(p(post_x, post_y));
        c.fill_with(
            Circle::new(p(post_x, post_y), 2.4 * k),
            rgb(0xe8, 0xc8, 0x74),
        );
    }
    c.stroke(&wires.into(), &Stroke::new(0.7), &solid(PEARL));
}

/// The bound edge of a body: rosewood with ivory and ebony purfling.
fn bound_edge(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let (inner, way) = if left { (r.x1, -1.0) } else { (r.x0, 1.0) };
    for (d, width, ink) in [(1.5, 3.0, PEARL), (4.0, 2.0, EBONY), (5.8, 1.0, PEARL)] {
        let x = inner + way * d;
        c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), width, ink);
    }
}

fn inlaid_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, PEARL, Vec2::new(1.0, 1.1));
}

/// A title over a line of purfling.
fn purfled_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, EBONY);
    let y = s.rect.y0 + 9.6;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.0, ROSEWOOD);
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 2.4), pt(s.rect.x1, y + 2.4)),
        0.6,
        ROSEWOOD,
    );
}

/// An ebony peg head in a brass ring, a pearl dot for its mark.
fn peg_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=8u32 {
        let f = f64::from(i) / 8.0;
        ticks.move_to(on(at, 17.4, f));
        ticks.line_to(on(at, 19.6, f));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.8), 13.6),
        with_alpha(EBONY, 0.4),
    );
    c.fill_with(
        Circle::new(at, 13.6),
        vgrad(
            at.y - 13.6,
            at.y + 13.6,
            rgb(0xf4, 0xd4, 0x84),
            rgb(0x8c, 0x60, 0x20),
        ),
    );
    c.fill_with(
        Circle::new(at, 11.6),
        vgrad(at.y - 11.6, at.y + 11.6, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(at, 7.0), 0.8, with_alpha(PEARL, 0.25));
    c.fill_with(Circle::new(on(at, 8.2, n), 2.8), PEARL);
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 5.0, n)).into(),
        &round_stroke(1.6),
        &solid(PEARL),
    );
}

fn inlay_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(1.4, 1.4), 5.0),
        3.4,
        ROSEWOOD,
    );
    c.stroke_with(RoundedRect::from_rect(r.inflate(0.2, 0.2), 4.0), 1.0, PEARL);
    c.stroke_with(RoundedRect::from_rect(r.inflate(3.6, 3.6), 7.0), 0.9, EBONY);
}

fn rosewood_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 5.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 5.0), 1.0, PEARL);
}
