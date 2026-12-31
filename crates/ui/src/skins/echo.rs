//! The skins of the Echo: Hardware, Synthwave and Alpine.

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
use vello::peniko::Color;

/// The device type.
pub(crate) const TYPE: &str = "atomik.echo";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Alpine => Some(alpine()),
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

/// The name over a shadow of `ink` shifted by `by`.
fn shadowed(c: &mut DisplayList, run: TextRun, ink: Color, by: Vec2) {
    let mut under = run.clone();
    under.pos += by;
    under.color = ink;
    c.text(&under);
    c.text(&run);
}

// ---- Hardware: black crackle and a tape path ----

const GREEN: Color = rgb(0x62, 0xe0, 0x74);
const DEEP_GREEN: Color = rgb(0x2c, 0x7c, 0x3c);
const BONE: Color = rgb(0xea, 0xee, 0xe4);

/// Black crackle paint with the tape path printed on it in green.
fn hardware() -> Look {
    let top = rgb(0x1e, 0x21, 0x1e);
    let mut t = skin_base(
        top,
        rgb(0x11, 0x13, 0x11),
        BONE,
        rgb(0xc0, 0xd0, 0xbc),
        rgb(0x0a, 0x0b, 0x0a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = GREEN.with_alpha(0.75);
    t.knob_top = rgb(0x44, 0x48, 0x44);
    t.knob_bottom = rgb(0x0a, 0x0b, 0x0a);
    t.knob_track = rgb(0x05, 0x06, 0x05);
    t.lcd = rgb(0x05, 0x10, 0x07);
    t.button = rgb(0x0c, 0x0e, 0x0c);
    t.led_off = rgb(0x28, 0x50, 0x2c);
    let mut style = PanelStyle {
        ears: Ears::Custom(crackle_ear),
        surface: Surface::Custom(tape_path),
        lettering: Lettering::Custom {
            caption: GREEN,
            name: print_name,
            section: tape_title,
        },
        knobs: Knobs::Custom(collet_knob),
        windows: Windows::Custom(print_window),
        button: Some(print_key),
        lcd_text: rgb(0x84, 0xfc, 0x94),
        lcd_muted: rgb(0x58, 0xb8, 0x68),
        button_text: BONE,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    Look::new(t, GREEN, style)
}

fn print_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title over a run of tape between two small rollers.
fn tape_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 11.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0 + 3.0, y + 2.2), pt(s.rect.x1 - 3.0, y + 2.2)),
        1.0,
        GREEN,
    );
    for x in [s.rect.x0 + 3.0, s.rect.x1 - 3.0] {
        c.stroke_with(Circle::new(pt(x, y), 2.2), 1.0, GREEN);
    }
}

/// The wrinkles of the crackle paint.
fn crackle(c: &mut DisplayList, r: Rect, per: f64, seed: u64) {
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    for (i, p) in scatter(r, (r.area() / per) as u32, seed)
        .into_iter()
        .enumerate()
    {
        let a = f64::from((i as u32 * 53) % 63) / 10.0;
        let d = Vec2::new(a.cos(), a.sin()) * 2.6;
        let path = if i % 2 == 0 { &mut light } else { &mut dark };
        path.move_to(p - d);
        path.quad_to(p + Vec2::new(-d.y, d.x), p + d);
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.07)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.6)),
    );
}

/// Crackle paint all over, and the printed path of the tape: two reels, the guide rollers and
/// three heads.
fn tape_path(c: &mut DisplayList, _: &Theme, r: Rect) {
    crackle(c, r, 95.0, 13);
    if r.height() < 90.0 {
        return;
    }
    let y = r.y1 - 42.0;
    let (a, b) = (pt(r.x1 - 254.0, y), pt(r.x1 - 40.0, y - 4.0));
    let ink = with_alpha(GREEN, 0.75);
    let mut reels = BezPath::new();
    for hub in [a, b] {
        for rr in [30.0, 25.0, 8.0] {
            reels.extend(Circle::new(hub, rr).path_elements(0.2));
        }
        for i in 0..3u32 {
            let k = f64::from(i) * std::f64::consts::TAU / 3.0 + 0.3;
            let d = Vec2::new(k.cos(), k.sin());
            reels.move_to(hub + d * 8.0);
            reels.line_to(hub + d * 25.0);
        }
    }
    c.stroke(&reels.into(), &Stroke::new(1.0), &solid(ink));
    let mut tape = BezPath::new();
    tape.move_to(a + Vec2::new(0.0, -30.0));
    tape.line_to(pt(a.x + 46.0, y + 24.0));
    tape.line_to(pt(b.x - 48.0, y + 24.0));
    tape.line_to(b + Vec2::new(0.0, -30.0));
    c.stroke(&tape.into(), &Stroke::new(2.0), &solid(GREEN));
    let mut rollers = BezPath::new();
    for x in [a.x + 46.0, b.x - 48.0] {
        rollers.extend(Circle::new(pt(x, y + 19.0), 5.0).path_elements(0.2));
    }
    c.stroke(&rollers.into(), &Stroke::new(1.2), &solid(ink));
    let mut heads = BezPath::new();
    let mid = (a.x + b.x) / 2.0;
    for dx in [-28.0, 0.0, 28.0] {
        let x = mid + dx;
        heads.move_to(pt(x - 9.0, y + 9.0));
        heads.line_to(pt(x + 9.0, y + 9.0));
        heads.line_to(pt(x + 6.0, y + 22.0));
        heads.line_to(pt(x - 6.0, y + 22.0));
        heads.close_path();
    }
    c.fill_with(heads.clone(), with_alpha(DEEP_GREEN, 0.5));
    c.stroke(&heads.into(), &Stroke::new(1.0), &solid(ink));
}

/// Crackle on the ears too, with a green pinstripe.
fn crackle_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    crackle(c, r, 30.0, 71);
    let x = if left { r.x1 - 3.0 } else { r.x0 + 3.0 };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.4, DEEP_GREEN);
}

/// A black collet knob with a flat cap, numbered in green strokes.
fn collet_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut marks = BezPath::new();
    for i in 0..=10u32 {
        let k = f64::from(i) / 10.0;
        marks.move_to(on(at, 16.4, k));
        marks.line_to(on(at, if i % 5 == 0 { 20.0 } else { 18.2 }, k));
    }
    c.stroke(&marks.into(), &Stroke::new(1.0), &solid(DEEP_GREEN));
    if let Some(arc) = value_arc(at, 15.2, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.0), 13.0),
        with_alpha(Color::BLACK, 0.55),
    );
    c.fill_with(
        Circle::new(at, 13.0),
        vgrad(at.y - 13.0, at.y + 13.0, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(at, 13.0), 0.8, with_alpha(Color::WHITE, 0.2));
    c.fill_with(Circle::new(at, 8.8), rgb(0x9c, 0xe8, 0xa4));
    c.stroke_with(Circle::new(at, 8.8), 1.4, DEEP_GREEN);
    c.stroke(
        &Line::new(at, on(at, 8.4, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x04, 0x14, 0x06)),
    );
    c.stroke(
        &Line::new(on(at, 9.8, n), on(at, 12.8, n)).into(),
        &round_stroke(2.4),
        &solid(BONE),
    );
}

/// A green printed frame with cut corners.
fn print_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    let o = r.inset(0.6);
    let k = 5.0;
    let mut p = BezPath::new();
    p.move_to(pt(o.x0 + k, o.y0));
    p.line_to(pt(o.x1 - k, o.y0));
    p.line_to(pt(o.x1, o.y0 + k));
    p.line_to(pt(o.x1, o.y1 - k));
    p.line_to(pt(o.x1 - k, o.y1));
    p.line_to(pt(o.x0 + k, o.y1));
    p.line_to(pt(o.x0, o.y1 - k));
    p.line_to(pt(o.x0, o.y0 + k));
    p.close_path();
    c.stroke_with(p, 1.4, GREEN);
}

/// A black key outlined in green.
fn print_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 1.0, DEEP_GREEN);
}

// ---- Synthwave: receding neon frames ----

const CYAN: Color = rgb(0x54, 0xf4, 0xe0);
const MAGENTA: Color = rgb(0xff, 0x4c, 0xc8);

/// Midnight indigo where neon frames recede down a corridor, echo after echo.
fn synthwave() -> Look {
    let top = rgb(0x0c, 0x08, 0x2e);
    let mut t = skin_base(
        top,
        rgb(0x22, 0x08, 0x48),
        rgb(0xf4, 0xf0, 0xff),
        rgb(0xd0, 0xc4, 0xf4),
        rgb(0x06, 0x04, 0x18),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = CYAN.with_alpha(0.7);
    t.screw_light = rgb(0xc4, 0xbc, 0xe8);
    t.screw_dark = rgb(0x44, 0x38, 0x78);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 40);
    t.knob_track = rgb(0x05, 0x02, 0x16);
    t.lcd = rgb(0x04, 0x02, 0x12);
    t.button = rgb(0x14, 0x0a, 0x36);
    t.led_off = rgb(0x42, 0x1c, 0x52);
    t.name_size = 18.0;
    let mut style = PanelStyle {
        ears: Ears::Neon(CYAN),
        surface: Surface::Custom(corridor),
        lettering: Lettering::Custom {
            caption: CYAN,
            name: echo_name,
            section: echo_title,
        },
        knobs: Knobs::Custom(tunnel_knob),
        windows: Windows::Custom(double_frame),
        button: Some(frame_key),
        bar: MAGENTA,
        lcd_text: CYAN,
        lcd_muted: rgb(0xc0, 0x98, 0xf8),
        button_text: rgb(0xf0, 0xfc, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = CYAN;
    Look::new(t, MAGENTA, style)
}

/// The name in magenta behind, and behind that in violet: an echo of it.
fn echo_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut far = run.clone();
    far.pos += Vec2::new(3.2, 3.2);
    far.color = rgb(0x52, 0x28, 0x90);
    c.text(&far);
    shadowed(c, run, MAGENTA, Vec2::new(1.6, 1.6));
}

/// A title whose rule repeats itself, fainter each time.
fn echo_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, CYAN);
    for (k, ink) in [(0.0, CYAN), (1.0, MAGENTA), (2.0, rgb(0x6c, 0x38, 0xb0))] {
        let y = s.rect.y0 + 9.8 + k * 1.7;
        c.stroke_with(
            Line::new(
                pt(s.rect.x0 + k * 5.0, y),
                pt((s.rect.x1 - k * 14.0).max(s.rect.x0 + k * 5.0 + 4.0), y),
            ),
            1.0,
            ink,
        );
    }
}

/// Frame within frame down a corridor to a bright point, low at the right.
fn corridor(c: &mut DisplayList, _: &Theme, r: Rect) {
    if r.height() < 90.0 {
        // Folded: the frames in a short row, each smaller than the last.
        let mut x = r.x1 - 90.0;
        for i in 0..5u32 {
            let half = 13.0 - 2.2 * f64::from(i);
            let ink = if i % 2 == 0 { MAGENTA } else { CYAN };
            let mid = r.center().y;
            c.stroke_with(
                Rect::new(x, mid - half, x + half * 1.5, mid + half),
                1.1,
                with_alpha(ink, 0.9 - 0.12 * i as f32),
            );
            x += half * 1.5 + 5.0;
        }
        return;
    }
    let outer = Rect::new(r.x1 - 290.0, r.y1 - 78.0, r.x1 - 10.0, r.y1 - 5.0);
    let vanish = pt(outer.center().x + 20.0, outer.center().y);
    c.push_clip(&outer.inset(2.0).into());
    let mut rays = BezPath::new();
    for p in [
        pt(outer.x0, outer.y0),
        pt(outer.x1, outer.y0),
        pt(outer.x0, outer.y1),
        pt(outer.x1, outer.y1),
    ] {
        rays.move_to(vanish);
        rays.line_to(p);
    }
    c.stroke(
        &rays.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(rgb(0x8c, 0x5c, 0xf0), 0.6)),
    );
    let mut k = 1.0;
    for i in 0..6u32 {
        let at = |x: f64, y: f64| pt(vanish.x + (x - vanish.x) * k, vanish.y + (y - vanish.y) * k);
        let f = Rect::from_points(at(outer.x0, outer.y0), at(outer.x1, outer.y1));
        let ink = if i % 2 == 0 { MAGENTA } else { CYAN };
        let alpha = 0.95 - 0.1 * i as f32;
        c.stroke_with(f, 2.4 * k + 2.0, with_alpha(ink, alpha * 0.2));
        c.stroke_with(f, 1.4 * k + 0.3, with_alpha(ink, alpha));
        k *= 0.66;
    }
    c.fill_with(Circle::new(vanish, 2.2), Color::WHITE);
    c.pop_clip();
}

/// A square-shouldered neon knob: its value ring echoes inward.
fn tunnel_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let frame = |half: f64| {
        RoundedRect::new(
            at.x - half,
            at.y - half,
            at.x + half,
            at.y + half,
            half * 0.45,
        )
    };
    c.stroke(
        &arc_path(at, 17.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(rgb(0x50, 0x34, 0x8c)),
    );
    if let Some(arc) = value_arc(at, 17.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(frame(12.0), t.knob_track);
    c.stroke_with(frame(12.0), 1.4, CYAN);
    c.stroke_with(frame(8.2), 1.0, with_alpha(CYAN, 0.55));
    c.stroke_with(frame(4.6), 0.8, with_alpha(CYAN, 0.3));
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 11.0, n)).into(),
        &round_stroke(2.6),
        &solid(Color::WHITE),
    );
}

/// A cyan frame with a magenta one offset behind it.
fn double_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r + Vec2::new(2.4, 2.4), 0.9, with_alpha(MAGENTA, 0.75));
    c.stroke_with(r, 1.0, CYAN);
}

/// A dark key in a cyan line with its magenta echo.
fn frame_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.stroke_with(r + Vec2::new(2.0, 2.0), 0.9, MAGENTA);
    c.fill_with(r, t.button);
    c.stroke_with(r, 1.0, CYAN);
}

// ---- Alpine ----

const NAVY: Color = rgb(0x0c, 0x24, 0x40);
const PINE: Color = rgb(0x0c, 0x4c, 0x48);
const SNOW: Color = rgb(0xfc, 0xfd, 0xff);

/// Pale morning mist with mountain ridges fading one behind another.
fn alpine() -> Look {
    let top = rgb(0xc4, 0xda, 0xea);
    let mut t = skin_base(
        top,
        rgb(0xec, 0xf1, 0xf4),
        NAVY,
        rgb(0x1c, 0x36, 0x52),
        rgb(0x3c, 0x58, 0x72),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = NAVY.with_alpha(0.45);
    t.screw_light = rgb(0xf0, 0xf6, 0xfa);
    t.screw_dark = rgb(0x54, 0x70, 0x88);
    t.knob_track = rgb(0x8c, 0xa4, 0xb8);
    t.lcd = rgb(0xf8, 0xfb, 0xfd);
    t.button = rgb(0x26, 0x44, 0x60);
    t.led_off = rgb(0x6c, 0x84, 0x98);
    let mut style = PanelStyle {
        ears: Ears::Custom(peak_ear),
        surface: Surface::Custom(ridges),
        lettering: Lettering::Custom {
            caption: PINE,
            name: alpine_name,
            section: ridge_title,
        },
        knobs: Knobs::Custom(summit_knob),
        windows: Windows::Custom(snow_window),
        button: Some(slate_key),
        lcd_text: rgb(0x0c, 0x3c, 0x6c),
        lcd_muted: rgb(0x3c, 0x56, 0x70),
        button_text: SNOW,
        ..crate::skin::gear_style()
    };
    style.display.series = [
        rgb(0x1c, 0x44, 0x74),
        rgb(0x8c, 0x2a, 0x0a),
        rgb(0x1c, 0x5c, 0x1c),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x0c, 0x3c),
        rgb(0x5c, 0x46, 0x00),
    ];
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, PINE, style)
}

fn alpine_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, SNOW, Vec2::new(0.9, 1.1));
}

/// A title over a low skyline.
fn ridge_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 12.0;
    let mut p = BezPath::new();
    p.move_to(pt(s.rect.x0, y));
    let mut x = s.rect.x0;
    let mut i = 0u32;
    while x + 14.0 <= s.rect.x1.min(s.rect.x0 + 70.0) {
        let h = [3.6, 2.2, 3.0][(i % 3) as usize];
        p.line_to(pt(x + 6.0, y - h));
        p.line_to(pt(x + 9.0, y - h * 0.4));
        p.line_to(pt(x + 14.0, y));
        x += 14.0;
        i += 1;
    }
    p.line_to(pt(s.rect.x1, y));
    c.stroke(&p.into(), &Stroke::new(0.9), &solid(PINE));
}

/// A ridge from `x0` to `x1` whose summits are `peaks`, `(x, height over foot)`.
fn ridge(x0: f64, x1: f64, foot: f64, bottom: f64, peaks: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(pt(x0, bottom));
    for &(x, h) in peaks {
        p.line_to(pt(x, foot - h));
    }
    p.line_to(pt(x1, foot));
    p.line_to(pt(x1, bottom));
    p.close_path();
    p
}

/// Four ranges, each darker and nearer, with snow on the far summit and firs at the foot.
fn ridges(c: &mut DisplayList, _: &Theme, r: Rect) {
    if r.height() < 90.0 {
        let x = |d: f64| r.x1 - d;
        let far = [
            (x(150.0), 20.0),
            (x(116.0), 8.0),
            (x(70.0), 27.0),
            (x(30.0), 12.0),
        ];
        c.fill_with(
            ridge(x(200.0), r.x1, r.y1 - 2.0, r.y1, &far),
            rgb(0xa4, 0xbc, 0xd4),
        );
        let near = [(x(128.0), 9.0), (x(92.0), 2.0), (x(48.0), 13.0)];
        c.fill_with(
            ridge(x(170.0), r.x1, r.y1 - 1.0, r.y1, &near),
            rgb(0x44, 0x66, 0x80),
        );
        return;
    }
    let x = |d: f64| r.x1 - d;
    let far = ridge(
        x(330.0),
        r.x1,
        r.y1 - 20.0,
        r.y1,
        &[
            (x(280.0), 16.0),
            (x(250.0), 10.0),
            (x(196.0), 40.0),
            (x(168.0), 26.0),
            (x(104.0), 66.0),
            (x(70.0), 38.0),
            (x(36.0), 52.0),
        ],
    );
    c.fill_with(far, rgb(0xa4, 0xbc, 0xd4));
    let mut caps = BezPath::new();
    for (px, h, w) in [
        (x(104.0), 66.0, 15.0),
        (x(196.0), 40.0, 11.0),
        (x(36.0), 52.0, 9.0),
    ] {
        let tip = pt(px, r.y1 - 20.0 - h);
        caps.move_to(tip);
        caps.line_to(tip + Vec2::new(w, 13.0));
        caps.line_to(tip + Vec2::new(w * 0.35, 9.0));
        caps.line_to(tip + Vec2::new(0.0, 14.0));
        caps.line_to(tip + Vec2::new(-w * 0.45, 9.0));
        caps.line_to(tip + Vec2::new(-w, 12.0));
        caps.close_path();
    }
    c.fill_with(caps, SNOW);
    for (peaks, foot, ink) in [
        (
            [
                (x(250.0), 12.0),
                (x(214.0), 26.0),
                (x(150.0), 8.0),
                (x(58.0), 30.0),
            ],
            r.y1 - 12.0,
            rgb(0x74, 0x94, 0xb0),
        ),
        (
            [
                (x(268.0), 2.0),
                (x(170.0), 18.0),
                (x(120.0), 8.0),
                (x(20.0), 24.0),
            ],
            r.y1 - 6.0,
            rgb(0x44, 0x66, 0x80),
        ),
    ] {
        c.fill_with(ridge(x(300.0), r.x1, foot, r.y1, &peaks), ink);
    }
    let mut firs = BezPath::new();
    for (i, d) in [236.0, 226.0, 217.0, 96.0, 84.0, 74.0, 62.0, 30.0, 18.0]
        .into_iter()
        .enumerate()
    {
        let h = 10.0 + f64::from((i as u32 * 5) % 8);
        let foot = pt(x(d), r.y1);
        firs.move_to(foot + Vec2::new(-4.5, 0.0));
        firs.line_to(foot + Vec2::new(0.0, -h));
        firs.line_to(foot + Vec2::new(4.5, 0.0));
        firs.close_path();
    }
    c.fill_with(firs, PINE);
    let mut mist = BezPath::new();
    for (d, y, w) in [(270.0, 17.0, 80.0), (130.0, 25.0, 66.0)] {
        for (dx, tall) in [(0.0, 4.0), (-14.0, 2.0)] {
            mist.extend(
                Ellipse::new(pt(x(d) + dx, r.y1 - y - dx * 0.2), (w, tall), 0.0).path_elements(0.2),
            );
        }
    }
    c.fill_with(mist, with_alpha(SNOW, 0.3));
}

/// Rock and snow on the ears.
fn peak_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    c.fill_with(
        ridge(r.x0, r.x1, r.y1 - 26.0, r.y1, &[(r.center().x, 34.0)]),
        rgb(0x1c, 0x32, 0x48),
    );
    let tip = pt(r.center().x, r.y1 - 60.0);
    let mut cap = BezPath::new();
    cap.move_to(tip);
    cap.line_to(tip + Vec2::new(3.4, 14.0));
    cap.line_to(tip + Vec2::new(0.0, 10.0));
    cap.line_to(tip + Vec2::new(-3.4, 14.0));
    cap.close_path();
    c.fill_with(cap, SNOW);
}

/// A slate dial whose pointer is a mountain, snow on its summit.
fn summit_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(NAVY, 0.4)),
    );
    if let Some(arc) = value_arc(at, 17.0, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.8), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.6, 2.6), 13.6),
        with_alpha(NAVY, 0.3),
    );
    c.fill_with(
        Circle::new(at, 13.6),
        vgrad(
            at.y - 13.6,
            at.y + 13.6,
            rgb(0x54, 0x74, 0x90),
            rgb(0x18, 0x30, 0x48),
        ),
    );
    c.stroke_with(Circle::new(at, 13.6), 1.2, SNOW);
    let a = KNOB_START + n * KNOB_SWEEP;
    let d = Vec2::new(a.cos(), a.sin());
    let s = Vec2::new(-d.y, d.x);
    let tip = at + d * 12.6;
    let mut peak = BezPath::new();
    peak.move_to(tip);
    peak.line_to(at + s * 7.0);
    peak.line_to(at - s * 7.0);
    peak.close_path();
    c.fill_with(peak, rgb(0x9c, 0xbc, 0xd4));
    let mut cap = BezPath::new();
    cap.move_to(tip);
    cap.line_to(at + d * 5.0 + s * 4.2);
    cap.line_to(at + d * 7.0 + s * 1.4);
    cap.line_to(at + d * 4.4 - s * 0.8);
    cap.line_to(at + d * 6.4 - s * 3.6);
    cap.close_path();
    c.fill_with(cap, SNOW);
}

/// A thin frame with snow lying on top of it.
fn snow_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 1.2, rgb(0x44, 0x66, 0x80));
    let mut cap = BezPath::new();
    let y = r.y0 + 0.4;
    cap.move_to(pt(r.x0 + 1.0, y));
    let w = (r.width() - 2.0) / 4.0;
    for i in 0..4u32 {
        let x = r.x0 + 1.0 + w * f64::from(i);
        let h = if i % 2 == 0 { 4.6 } else { 2.8 };
        cap.quad_to(pt(x + w / 2.0, y - h), pt(x + w, y - 0.6));
    }
    cap.close_path();
    c.fill_with(cap.clone(), SNOW);
    c.stroke_with(cap, 0.5, rgb(0x8c, 0xa4, 0xbc));
}

/// A slate key with snow light on its top edge.
fn slate_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    c.stroke_with(
        Line::new(pt(r.x0 + 2.0, r.y0 + 1.0), pt(r.x1 - 2.0, r.y0 + 1.0)),
        1.6,
        SNOW,
    );
}
