//! The skins of the Loudness Meter: Hardware, Lighthouse and Test Card.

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
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.loudness-meter";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Lighthouse => Some(lighthouse()),
        SkinId::TestCard => Some(test_card()),
        _ => None,
    }
}

// ---- Hardware: broadcast grey with green and red marks ----

const ON_GREEN: Color = rgb(0x2c, 0xc8, 0x60);
const ON_RED: Color = rgb(0xe4, 0x3c, 0x30);

/// Studio grey with green and red marks, and a ribbon microphone on its stand.
fn hardware() -> Look {
    let top = rgb(0x58, 0x5d, 0x62);
    let mut t = skin_base(
        top,
        rgb(0x46, 0x4a, 0x4f),
        rgb(0xff, 0xff, 0xff),
        rgb(0xf2, 0xf4, 0xf6),
        rgb(0x2c, 0x2f, 0x33),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = rgb(0xe0, 0xe4, 0xe8).with_alpha(0.5);
    t.warning = rgb(0xff, 0xdc, 0x8c);
    t.lcd = rgb(0x0e, 0x12, 0x12);
    t.button = rgb(0x24, 0x27, 0x2b);
    t.knob_top = rgb(0xd8, 0xdc, 0xe0);
    t.knob_bottom = rgb(0x84, 0x8a, 0x90);
    t.knob_track = rgb(0x1a, 0x1c, 0x1f);
    let mut style = PanelStyle {
        ears: Ears::Custom(marked_ear),
        surface: Surface::Custom(broadcast_panel),
        picture: Some(ribbon_mic),
        knobs: Knobs::Custom(collet_knob),
        windows: Windows::Custom(broadcast_window),
        button: Some(broadcast_key),
        lcd_text: rgb(0xe8, 0xfc, 0xec),
        lcd_muted: rgb(0x88, 0xb8, 0x9c),
        button_text: rgb(0xf8, 0xfa, 0xfa),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0x6c, 0xf0, 0x94);
    style.display.series[1] = rgb(0xff, 0x8c, 0x80);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x6c, 0xf0, 0x94), style)
}

fn broadcast_panel(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut ribs = BezPath::new();
    let mut y = r.y0 + 3.0;
    while y < r.y1 {
        ribs.move_to(pt(r.x0, y));
        ribs.line_to(pt(r.x1, y));
        y += 5.0;
    }
    c.stroke(
        &ribs.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::BLACK, 0.07)),
    );
    // The green and red bars of the two programme chains, along the foot.
    c.fill_with(Rect::new(104.0, r.y1 - 4.0, 560.0, r.y1 - 1.5), ON_GREEN);
    c.fill_with(Rect::new(564.0, r.y1 - 4.0, 744.0, r.y1 - 1.5), ON_RED);
}

fn marked_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let (a, b) = if left {
        (ON_GREEN, ON_RED)
    } else {
        (ON_RED, ON_GREEN)
    };
    let cx = r.center().x;
    let h = r.height();
    for (f, ink) in [(0.18, a), (0.62, b)] {
        c.fill_with(
            RoundedRect::new(cx - 3.0, r.y0 + h * f, cx + 3.0, r.y0 + h * (f + 0.2), 3.0),
            ink,
        );
    }
}

/// A studio ribbon microphone in its yoke, on a stand with a red and a green collar.
fn ribbon_mic(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (cx, h) = (area.center().x, area.height());
    let y = |f: f64| area.y0 + h * f;
    let chrome = |a: f64, b: f64| {
        across(
            a,
            b,
            [
                rgb(0x60, 0x66, 0x6c),
                rgb(0xf4, 0xf8, 0xfa),
                rgb(0x4c, 0x52, 0x58),
            ],
        )
    };
    // Sound arriving from both sides.
    let mut waves = BezPath::new();
    for k in 0..2u32 {
        let reach = 30.0 + f64::from(k) * 6.0;
        for side in [-1.0, 1.0] {
            waves.move_to(pt(cx + side * reach, y(0.1)));
            waves.quad_to(
                pt(cx + side * (reach + 7.0), y(0.25)),
                pt(cx + side * reach, y(0.4)),
            );
        }
    }
    c.stroke(
        &waves.into(),
        &round_stroke(1.4),
        &solid(with_alpha(Color::WHITE, 0.5)),
    );
    // The yoke.
    let mut yoke = BezPath::new();
    yoke.move_to(pt(cx - 26.0, y(0.26)));
    yoke.line_to(pt(cx - 26.0, y(0.46)));
    yoke.curve_to(
        pt(cx - 26.0, y(0.62)),
        pt(cx + 26.0, y(0.62)),
        pt(cx + 26.0, y(0.46)),
    );
    yoke.line_to(pt(cx + 26.0, y(0.26)));
    c.stroke(
        &yoke.into(),
        &Stroke::new(4.0),
        &solid(rgb(0x1c, 0x1e, 0x22)),
    );
    // Stand and foot.
    c.fill_with(
        Rect::new(cx - 3.0, y(0.58), cx + 3.0, y(0.9)),
        chrome(cx - 3.0, cx + 3.0),
    );
    let mut foot = BezPath::new();
    foot.move_to(pt(cx - 28.0, y(0.98)));
    foot.quad_to(pt(cx - 24.0, y(0.9)), pt(cx - 6.0, y(0.89)));
    foot.line_to(pt(cx + 6.0, y(0.89)));
    foot.quad_to(pt(cx + 24.0, y(0.9)), pt(cx + 28.0, y(0.98)));
    foot.close_path();
    c.fill_with(foot, rgb(0x1c, 0x1e, 0x22));
    for (f, ink) in [(0.68, ON_RED), (0.73, ON_GREEN)] {
        c.fill_with(
            RoundedRect::new(cx - 6.0, y(f), cx + 6.0, y(f) + 5.0, 2.0),
            ink,
        );
    }
    // The body.
    let body = Rect::new(cx - 20.0, y(0.02), cx + 20.0, y(0.5));
    c.fill_with(RoundedRect::from_rect(body, 20.0), chrome(body.x0, body.x1));
    let grille = body.inset((-6.0, -13.0));
    c.fill_with(RoundedRect::from_rect(grille, 12.0), rgb(0x14, 0x16, 0x1a));
    let mut slats = BezPath::new();
    let mut yy = grille.y0 + 6.0;
    while yy < grille.y1 - 4.0 {
        slats.move_to(pt(grille.x0 + 3.0, yy));
        slats.line_to(pt(grille.x1 - 3.0, yy));
        yy += 5.0;
    }
    c.stroke(
        &slats.into(),
        &Stroke::new(1.8),
        &solid(rgb(0x8c, 0x92, 0x98)),
    );
    c.stroke_with(
        Line::new(pt(cx, grille.y0), pt(cx, grille.y1)),
        2.6,
        rgb(0xc8, 0xcc, 0xd0),
    );
    for x in [cx - 26.0, cx + 26.0] {
        c.fill_with(Circle::new(pt(x, y(0.26)), 4.6), rgb(0xd8, 0xdc, 0xe0));
        c.fill_with(Circle::new(pt(x, y(0.26)), 1.8), rgb(0x2c, 0x2f, 0x33));
    }
}

/// A grey collet knob with a green cap and a white line.
fn collet_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let f = f64::from(i) / 10.0;
        ticks.move_to(on(at, 17.2, f));
        ticks.line_to(on(at, 19.6, f));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.6), 13.4),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(at, 13.4),
        vgrad(at.y - 13.4, at.y + 13.4, t.knob_top, t.knob_bottom),
    );
    c.fill_with(Circle::new(at, 9.0), rgb(0x1c, 0x78, 0x40));
    c.stroke_with(Circle::new(at, 9.0), 1.2, rgb(0x20, 0x22, 0x26));
    c.stroke(
        &arc_path(at, 6.6, 1.1 * std::f64::consts::PI, 1.3).into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::WHITE, 0.35)),
    );
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 12.6, n)).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

fn broadcast_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 2.4, rgb(0x1c, 0x1e, 0x22));
    c.stroke_with(
        RoundedRect::from_rect(r.inflate(1.8, 1.8), 4.0),
        0.9,
        with_alpha(Color::WHITE, 0.45),
    );
}

fn broadcast_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(
        Line::new(pt(r.x0 + 2.0, r.y1 - 0.8), pt(r.x1 - 2.0, r.y1 - 0.8)),
        1.6,
        ON_GREEN,
    );
}

// ---- Lighthouse ----

const LAMP: Color = rgb(0xff, 0xec, 0xa0);
const TOWER_RED: Color = rgb(0xd8, 0x40, 0x34);
const FOAM: Color = rgb(0xa8, 0xd8, 0xec);

/// A lighthouse beam over a night sea.
fn lighthouse() -> Look {
    let top = rgb(0x0c, 0x26, 0x44);
    let mut t = skin_base(
        top,
        rgb(0x04, 0x12, 0x22),
        rgb(0xf4, 0xfa, 0xff),
        rgb(0xc8, 0xdc, 0xec),
        rgb(0x02, 0x0a, 0x14),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = LAMP.with_alpha(0.55);
    t.screw_light = rgb(0xf0, 0xd8, 0x98);
    t.screw_dark = rgb(0x70, 0x54, 0x20);
    t.lcd = rgb(0x02, 0x0a, 0x16);
    t.button = rgb(0x0a, 0x20, 0x34);
    t.knob_track = rgb(0x02, 0x0a, 0x14);
    t.led_off = rgb(0x34, 0x3c, 0x4c);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(tower_ear),
        surface: Surface::Custom(night_sea),
        picture: Some(tower),
        lettering: Lettering::Custom {
            caption: LAMP,
            name: lamp_name,
            section: buoy_title,
        },
        knobs: Knobs::Custom(lamp_knob),
        windows: Windows::Custom(cabin_window),
        button: Some(lamp_key),
        lcd_text: rgb(0xff, 0xf0, 0xb8),
        lcd_muted: rgb(0x7c, 0xac, 0xcc),
        button_text: rgb(0xfa, 0xf8, 0xe8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = LAMP;
    style.display.series[1] = rgb(0x6c, 0xd8, 0xf0);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, LAMP, style)
}

fn night_sea(c: &mut DisplayList, _: &Theme, r: Rect) {
    // The beam sweeping out across the sky.
    let lamp = pt(60.0, r.y0 + 122.0);
    c.fill_with(
        polygon(&[lamp, pt(r.x1, r.y0 + 40.0), pt(r.x1, r.y0 + 130.0)]),
        with_alpha(LAMP, 0.055),
    );
    // Swell along the foot.
    let mut swell = BezPath::new();
    for row in 0..3u32 {
        let y = r.y1 - 26.0 + f64::from(row) * 10.0;
        let mut x = 104.0 + f64::from(row) * 13.0;
        swell.move_to(pt(x, y));
        while x + 40.0 < r.x1 - 16.0 {
            swell.quad_to(pt(x + 10.0, y - 6.0), pt(x + 20.0, y));
            swell.quad_to(pt(x + 30.0, y + 3.0), pt(x + 40.0, y));
            x += 40.0;
        }
    }
    c.stroke(
        &swell.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(FOAM, 0.13)),
    );
}

/// The tower on its rock, its lamp throwing two beams, the sea round its foot.
fn tower(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let cx = area.center().x;
    let y = |f: f64| area.y0 + h * f;
    let lamp = pt(cx, y(0.19));
    // Stars.
    let mut stars = BezPath::new();
    for at in crate::skin_paint::scatter(Rect::new(area.x0, area.y0, area.x1, y(0.6)), 16, 8) {
        stars.move_to(at);
        stars.line_to(at + Vec2::new(0.2, 0.0));
    }
    c.stroke(
        &stars.into(),
        &round_stroke(1.4),
        &solid(with_alpha(Color::WHITE, 0.7)),
    );
    // The beams.
    for (side, spread) in [(-1.0, 0.1), (1.0, 0.16)] {
        let x = if side < 0.0 { area.x0 } else { area.x1 };
        for (k, alpha) in [(1.0, 0.28), (0.45, 0.35)] {
            c.fill_with(
                polygon(&[
                    lamp,
                    pt(x, lamp.y - h * spread * k),
                    pt(x, lamp.y + h * spread * k),
                ]),
                with_alpha(LAMP, alpha),
            );
        }
    }
    // The tower, red and white.
    let (head, base) = (y(0.25), y(0.82));
    let half = |f: f64| 9.0 + 9.0 * f;
    let at_f = |f: f64| head + (base - head) * f;
    for i in 0..5u32 {
        let (a, b) = (f64::from(i) / 5.0, f64::from(i + 1) / 5.0);
        let ink = if i.is_multiple_of(2) {
            TOWER_RED
        } else {
            rgb(0xf0, 0xee, 0xe4)
        };
        c.fill_with(
            polygon(&[
                pt(cx - half(a), at_f(a)),
                pt(cx + half(a), at_f(a)),
                pt(cx + half(b), at_f(b)),
                pt(cx - half(b), at_f(b)),
            ]),
            ink,
        );
    }
    c.fill_with(
        polygon(&[
            pt(cx + 2.0, head),
            pt(cx + half(0.0), head),
            pt(cx + half(1.0), base),
            pt(cx + 4.0, base),
        ]),
        with_alpha(rgb(0x04, 0x10, 0x28), 0.35),
    );
    for f in [0.3, 0.7] {
        c.fill_with(
            RoundedRect::new(cx - 2.4, at_f(f), cx + 2.4, at_f(f) + 8.0, 2.4),
            rgb(0x0c, 0x18, 0x28),
        );
    }
    // Gallery, lantern and cap.
    c.fill_with(
        Rect::new(cx - 13.0, head - 3.0, cx + 13.0, head + 1.0),
        rgb(0x0c, 0x14, 0x20),
    );
    let lantern = Rect::new(cx - 7.0, y(0.135), cx + 7.0, head - 3.0);
    c.fill_with(lantern, LAMP);
    c.stroke_with(lantern, 1.2, rgb(0x0c, 0x14, 0x20));
    c.stroke_with(
        Line::new(pt(cx, lantern.y0), pt(cx, lantern.y1)),
        1.0,
        rgb(0x0c, 0x14, 0x20),
    );
    let mut cap = BezPath::new();
    cap.move_to(pt(cx - 10.0, lantern.y0));
    cap.quad_to(pt(cx - 7.0, y(0.075)), pt(cx, y(0.07)));
    cap.quad_to(pt(cx + 7.0, y(0.075)), pt(cx + 10.0, lantern.y0));
    cap.close_path();
    c.fill_with(cap, TOWER_RED);
    c.stroke_with(Line::new(pt(cx, y(0.07)), pt(cx, y(0.035))), 1.4, FOAM);
    c.fill_with(Circle::new(lamp, 11.0), with_alpha(LAMP, 0.25));
    // The rock and the sea.
    c.fill_with(
        polygon(&[
            pt(cx - w * 0.4, y(0.94)),
            pt(cx - w * 0.27, y(0.82)),
            pt(cx - 6.0, y(0.8)),
            pt(cx + w * 0.3, y(0.83)),
            pt(cx + w * 0.42, y(0.94)),
        ]),
        rgb(0x2c, 0x34, 0x44),
    );
    let mut waves = BezPath::new();
    for (k, f) in [0.875, 0.93, 0.98].into_iter().enumerate() {
        let mut x = area.x0 + k as f64 * 5.0;
        waves.move_to(pt(x, y(f)));
        while x + 18.0 <= area.x1 {
            waves.quad_to(pt(x + 4.5, y(f) - 6.0), pt(x + 9.0, y(f)));
            waves.quad_to(pt(x + 13.5, y(f) + 2.0), pt(x + 18.0, y(f)));
            x += 18.0;
        }
    }
    c.stroke(&waves.into(), &round_stroke(1.6), &solid(FOAM));
}

fn tower_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut y = r.y0 + 6.0;
    let mut stripes = BezPath::new();
    while y < r.y1 - 20.0 {
        stripes.move_to(pt(r.x0, y + 12.0));
        stripes.line_to(pt(r.x1, y));
        stripes.line_to(pt(r.x1, y + 9.0));
        stripes.line_to(pt(r.x0, y + 21.0));
        stripes.close_path();
        y += 38.0;
    }
    c.push_clip(&r.into());
    c.fill_with(stripes, with_alpha(TOWER_RED, 0.75));
    c.pop_clip();
}

fn lamp_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x8c, 0x6c, 0x18), Vec2::new(1.3, 1.4));
}

/// A title over a rope line with a red buoy.
fn buoy_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        0.9,
        with_alpha(LAMP, 0.6),
    );
    c.fill_with(Circle::new(pt(s.rect.x1 - 3.0, y), 2.8), TOWER_RED);
}

/// The lens of a lamp: rings of glass, lit up to the value.
fn lamp_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(3.0),
        &solid(t.knob_track),
    );
    if let Some(arc) = value_arc(at, 16.4, n, bipolar) {
        let arc: crate::canvas::Geom = arc.into();
        c.stroke(&arc, &round_stroke(5.6), &solid(with_alpha(accent, 0.25)));
        c.stroke(&arc, &round_stroke(2.8), &solid(accent));
    }
    c.fill_with(
        Circle::new(at, 13.0),
        vgrad(
            at.y - 13.0,
            at.y + 13.0,
            rgb(0xf4, 0xd8, 0x88),
            rgb(0x70, 0x50, 0x1c),
        ),
    );
    c.fill_with(
        Circle::new(at, 10.6),
        vgrad(
            at.y - 10.6,
            at.y + 10.6,
            rgb(0x6c, 0xa8, 0xc8),
            rgb(0x0c, 0x28, 0x40),
        ),
    );
    for radius in [7.4, 4.4] {
        c.stroke_with(Circle::new(at, radius), 1.0, with_alpha(FOAM, 0.6));
    }
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 11.6, n)).into(),
        &round_stroke(2.6),
        &solid(rgb(0xff, 0xf8, 0xd8)),
    );
    c.fill_with(Circle::new(at, 2.6), LAMP);
}

/// A window of the lantern room: white frame, red corners.
fn cabin_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r, 1.4, rgb(0xd8, 0xd8, 0xcc));
    let k = 7.0;
    let out = r.inflate(1.6, 1.6);
    let mut corners = BezPath::new();
    for (x, y, dx, dy) in [
        (out.x0, out.y0, 1.0, 1.0),
        (out.x1, out.y0, -1.0, 1.0),
        (out.x0, out.y1, 1.0, -1.0),
        (out.x1, out.y1, -1.0, -1.0),
    ] {
        corners.move_to(pt(x, y + dy * k));
        corners.line_to(pt(x, y));
        corners.line_to(pt(x + dx * k, y));
    }
    c.stroke(&corners.into(), &Stroke::new(1.6), &solid(TOWER_RED));
}

fn lamp_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 5.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 5.0), 1.0, rgb(0xc8, 0xa8, 0x58));
}

// ---- Test Card ----

/// The flat colours of the card's blocks.
const BLOCKS: [Color; 6] = [
    rgb(0xf0, 0xd0, 0x20),
    rgb(0x20, 0xc0, 0xc8),
    rgb(0x38, 0xa8, 0x48),
    rgb(0xc8, 0x3c, 0xa8),
    rgb(0xd8, 0x38, 0x30),
    rgb(0x2c, 0x50, 0xc0),
];
const BLACK_BAR: Color = rgb(0x10, 0x10, 0x14);

/// A light grey card with colour blocks, circles and a grid.
fn test_card() -> Look {
    let top = rgb(0xd4, 0xd4, 0xd8);
    let mut t = skin_base(
        top,
        rgb(0xbe, 0xbe, 0xc4),
        BLACK_BAR,
        rgb(0x1e, 0x1e, 0x24),
        BLACK_BAR,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = BLACK_BAR;
    t.lcd = rgb(0x0a, 0x0a, 0x10);
    t.button = BLACK_BAR;
    t.knob_top = rgb(0xff, 0xff, 0xff);
    t.knob_bottom = rgb(0xd0, 0xd0, 0xd8);
    t.knob_track = BLACK_BAR;
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(chequer_ear),
        surface: Surface::Custom(card_grid),
        picture: Some(card),
        lettering: Lettering::Custom {
            caption: rgb(0x14, 0x2c, 0x84),
            name: card_name,
            section: block_title,
        },
        knobs: Knobs::Custom(disc_knob),
        windows: Windows::Custom(card_window),
        button: Some(block_key),
        lcd_text: rgb(0xfa, 0xfa, 0xff),
        lcd_muted: rgb(0x8c, 0xc8, 0xd8),
        button_text: rgb(0xfc, 0xfc, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0x38, 0xe0, 0xe8);
    style.display.series[1] = rgb(0xf8, 0x70, 0xd8);
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x2c, 0x50, 0xc0), style)
}

fn card_grid(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut grid = BezPath::new();
    let mut x = r.x0 + 8.0;
    while x < r.x1 {
        grid.move_to(pt(x, r.y0));
        grid.line_to(pt(x, r.y1));
        x += 32.0;
    }
    let mut y = r.y0 + 8.0;
    while y < r.y1 {
        grid.move_to(pt(r.x0, y));
        grid.line_to(pt(r.x1, y));
        y += 32.0;
    }
    c.stroke(
        &grid.into(),
        &Stroke::new(1.2),
        &solid(with_alpha(Color::WHITE, 0.6)),
    );
    let wide = (r.x1 - 16.0 - (104.0)) / 6.0;
    for (i, ink) in BLOCKS.into_iter().enumerate() {
        let x = 104.0 + wide * i as f64;
        c.fill_with(Rect::new(x, r.y1 - 6.0, x + wide, r.y1 - 1.0), ink);
    }
}

fn chequer_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut white = BezPath::new();
    let mut y = r.y0;
    let mut row = 0u32;
    while y + 8.0 <= r.y1 {
        let x = r.x0 + f64::from(row % 2) * 8.0;
        white.move_to(pt(x, y));
        white.line_to(pt(x + 8.0, y));
        white.line_to(pt(x + 8.0, y + 8.0));
        white.line_to(pt(x, y + 8.0));
        white.close_path();
        y += 8.0;
        row += 1;
    }
    c.fill_with(white, rgb(0xf4, 0xf4, 0xf8));
}

/// The card: a circle holding colour bars, a grey scale, line gratings and a cross.
fn card(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let cx = area.center().x;
    let radius = (w * 0.5 - 2.0).min(h * 0.3);
    let at = pt(cx, area.y0 + radius + 2.0);
    c.fill_with(Circle::new(at, radius + 2.0), Color::WHITE);
    // Inside the circle: bars above, greys below.
    let disc = |c: &mut DisplayList, shade: &[Color], y0: f64, y1: f64| {
        let wide = 2.0 * radius / shade.len() as f64;
        for (i, ink) in shade.iter().enumerate() {
            // Each bar is cut off by the circle at its own middle.
            let x = at.x - radius + wide * i as f64;
            let off = (x + wide / 2.0 - at.x).abs().min(radius);
            let reach = (radius * radius - off * off).sqrt();
            let (a, b) = (y0.max(at.y - reach), y1.min(at.y + reach));
            if b > a {
                c.fill_with(Rect::new(x, a, x + wide + 0.4, b), *ink);
            }
        }
    };
    disc(c, &BLOCKS, at.y - radius, at.y + radius * 0.2);
    let greys: [Color; 6] = std::array::from_fn(|i| {
        let v = (i * 51) as u8;
        rgb(v, v, v)
    });
    disc(c, &greys, at.y + radius * 0.2, at.y + radius);
    c.stroke_with(Circle::new(at, radius), 2.0, BLACK_BAR);
    let mut cross = BezPath::new();
    cross.move_to(at - Vec2::new(radius * 0.4, -radius * 0.2));
    cross.line_to(at + Vec2::new(radius * 0.4, radius * 0.2));
    cross.move_to(at - Vec2::new(0.0, radius * 0.2));
    cross.line_to(at + Vec2::new(0.0, radius * 0.6));
    c.stroke(&cross.into(), &Stroke::new(1.4), &solid(Color::WHITE));
    // Gratings, finer to the right.
    let top = at.y + radius + 8.0;
    let tall = (area.y1 - top - 30.0).max(8.0);
    let plate = Rect::new(area.x0 + 3.0, top, area.x1 - 3.0, top + tall);
    c.fill_with(plate, Color::WHITE);
    let mut lines = BezPath::new();
    let mut x = plate.x0 + 3.0;
    let mut pitch = 7.0;
    while x < plate.x1 - 2.0 {
        lines.move_to(pt(x, plate.y0 + 3.0));
        lines.line_to(pt(x, plate.y1 - 3.0));
        x += pitch;
        pitch = (pitch * 0.86_f64).max(2.2);
    }
    c.stroke(&lines.into(), &Stroke::new(1.3), &solid(BLACK_BAR));
    // Two target rings and a chequer at the foot.
    let y = area.y1 - 11.0;
    for x in [area.x0 + 13.0, area.x1 - 13.0] {
        for (rr, ink) in [(9.0, BLACK_BAR), (6.0, Color::WHITE), (3.0, BLOCKS[4])] {
            c.fill_with(Circle::new(pt(x, y), rr), ink);
        }
    }
    for i in 0..4u32 {
        for j in 0..2u32 {
            let x = cx - 16.0 + f64::from(i) * 8.0;
            let yy = y - 8.0 + f64::from(j) * 8.0;
            let ink = if (i + j).is_multiple_of(2) {
                BLACK_BAR
            } else {
                Color::WHITE
            };
            c.fill_with(Rect::new(x, yy, x + 8.0, yy + 8.0), ink);
        }
    }
}

fn card_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xff, 0xff, 0xff), Vec2::new(1.4, 1.4));
}

/// A title over a black rule that starts in three colour blocks.
fn block_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, BLACK_BAR);
    let y = s.rect.y0 + 9.0;
    for (i, ink) in [BLOCKS[0], BLOCKS[1], BLOCKS[3]].into_iter().enumerate() {
        let x = s.rect.x0 + 9.0 * i as f64;
        c.fill_with(Rect::new(x, y, x + 9.0, y + 3.0), ink);
    }
    c.stroke_with(
        Line::new(pt(s.rect.x0 + 27.0, y + 1.5), pt(s.rect.x1, y + 1.5)),
        1.0,
        BLACK_BAR,
    );
}

/// A white disc in concentric rings of colour, a black pointer.
fn disc_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(4.0),
        &solid(Color::WHITE),
    );
    if let Some(arc) = value_arc(at, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(4.0), &solid(accent));
    }
    c.fill_with(Circle::new(at, 13.6), t.knob_track);
    c.fill_with(
        Circle::new(at, 11.6),
        vgrad(
            at.y - 11.6,
            at.y + 11.6,
            t.knob_top,
            mix(t.knob_bottom, BLACK_BAR, 0.05),
        ),
    );
    c.stroke_with(Circle::new(at, 7.0), 2.0, BLOCKS[1]);
    c.stroke(
        &Line::new(on(at, 0.0, n), on(at, 11.6, n)).into(),
        &Stroke::new(3.0),
        &solid(BLACK_BAR),
    );
    c.fill_with(Circle::new(at, 2.8), BLOCKS[4]);
}

fn card_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r, 3.0, BLACK_BAR);
    c.stroke_with(r.inflate(2.4, 2.4), 1.4, Color::WHITE);
}

fn block_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r, t.button);
    c.stroke_with(r.inset(-0.8), 1.6, Color::WHITE);
}
