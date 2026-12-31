//! The skins of the Stereo Delay: Hardware, Synthwave and Ping Pong.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.stereo-delay";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::PingPong => Some(ping_pong()),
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

/// A rule from `x0` to `x1` at `y`.
fn rule(c: &mut DisplayList, x0: f64, x1: f64, y: f64, width: f64, ink: Color) {
    c.stroke_with(Line::new(pt(x0, y), pt(x1, y)), width, ink);
}

// ---- Hardware: the sky-blue two-channel unit ----

const NAVY: Color = rgb(0x08, 0x20, 0x50);
const WHITE: Color = rgb(0xfa, 0xfc, 0xff);

/// Sky-blue enamel, everything in pairs: twin speaker rosettes, twin pinstripes, twin pointers.
fn hardware() -> Look {
    let top = rgb(0xb0, 0xdc, 0xf6);
    let mut t = skin_base(
        top,
        rgb(0x8a, 0xc2, 0xe8),
        NAVY,
        rgb(0x0c, 0x28, 0x56),
        rgb(0xc8, 0xd4, 0xe0),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = NAVY.with_alpha(0.6);
    t.screw_light = rgb(0xfa, 0xfc, 0xff);
    t.screw_dark = rgb(0x5c, 0x74, 0x8c);
    t.knob_track = rgb(0x44, 0x6c, 0x94);
    t.lcd = rgb(0x06, 0x1a, 0x40);
    t.button = rgb(0xf4, 0xf6, 0xf4);
    t.led_off = rgb(0x8c, 0xa0, 0xb4);
    let mut style = PanelStyle {
        ears: Ears::Custom(chrome_ear),
        surface: Surface::Custom(twin_grilles),
        lettering: Lettering::Custom {
            caption: NAVY,
            name: unit_name,
            section: twin_title,
        },
        knobs: Knobs::Custom(twin_knob),
        windows: Windows::Custom(chrome_window),
        button: Some(cream_key),
        lcd_text: rgb(0xa8, 0xe0, 0xff),
        lcd_muted: rgb(0x80, 0xb0, 0xe0),
        button_text: NAVY,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    Look::new(t, rgb(0x0c, 0x34, 0x8c), style)
}

fn unit_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.8, 1.0);
    under.color = WHITE;
    c.text(&under);
    c.text(&run);
}

/// A title over two stripes, one for each channel.
fn twin_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, NAVY);
    let y = s.rect.y0 + 10.2;
    rule(c, s.rect.x0, s.rect.x1, y, 1.2, NAVY);
    rule(c, s.rect.x0, s.rect.x1, y + 2.6, 1.2, WHITE);
}

/// Two pinstripes along the foot that end in two identical round grilles: left and right.
fn twin_grilles(c: &mut DisplayList, _: &Theme, r: Rect) {
    let end = if r.height() < 40.0 {
        r.x1
    } else {
        r.x1 - 170.0
    };
    rule(c, r.x0, end, r.y1 - 5.0, 2.0, WHITE);
    rule(c, r.x0, end, r.y1 - 2.0, 1.4, NAVY);
    if r.height() < 40.0 {
        return;
    }
    let radius = (r.height() / 2.0 - 8.0).min(31.0);
    let mut holes = BezPath::new();
    for cx in [r.x1 - 130.0, r.x1 - 50.0] {
        let at = pt(cx, r.center().y);
        c.fill_with(
            Circle::new(at, radius + 3.0),
            vgrad(at.y - radius, at.y + radius, WHITE, rgb(0x70, 0x8c, 0xa8)),
        );
        c.fill_with(Circle::new(at, radius), rgb(0x9c, 0xcc, 0xec));
        holes.extend(Circle::new(at, 2.0).path_elements(0.3));
        for ring in 1..=5u32 {
            let rr = f64::from(ring) * radius / 5.8;
            for i in 0..ring * 6 {
                let a = f64::from(i) * std::f64::consts::TAU / f64::from(ring * 6);
                let p = at + Vec2::new(a.cos(), a.sin()) * rr;
                holes.extend(Circle::new(p, 1.3).path_elements(0.3));
            }
        }
    }
    c.fill_with(holes, NAVY);
}

/// Chrome with two navy stripes.
fn chrome_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    for dx in [3.0, r.width() - 5.0] {
        c.fill_with(Rect::new(r.x0 + dx, r.y0, r.x0 + dx + 2.0, r.y1), NAVY);
    }
}

/// A white cap in a navy skirt with two pointer lines side by side.
fn twin_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut marks = BezPath::new();
    for i in 0..=8u32 {
        let k = f64::from(i) / 8.0;
        marks.move_to(on(at, 17.0, k));
        marks.line_to(on(at, 19.4, k));
    }
    c.stroke(&marks.into(), &Stroke::new(1.0), &solid(t.text_muted));
    if let Some(arc) = value_arc(at, 15.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.6), 13.4),
        with_alpha(NAVY, 0.35),
    );
    c.fill_with(
        Circle::new(at, 13.4),
        vgrad(at.y - 13.4, at.y + 13.4, rgb(0x2c, 0x50, 0x88), NAVY),
    );
    c.fill_with(
        Circle::new(at, 9.6),
        vgrad(at.y - 9.6, at.y + 9.6, WHITE, rgb(0xc4, 0xd4, 0xe4)),
    );
    let a = KNOB_START + n * KNOB_SWEEP;
    let d = Vec2::new(a.cos(), a.sin());
    let s = Vec2::new(-d.y, d.x) * 1.9;
    let mut pointers = BezPath::new();
    for side in [s, -s] {
        pointers.move_to(at + d * 1.0 + side);
        pointers.line_to(at + d * 9.0 + side);
    }
    c.stroke(&pointers.into(), &round_stroke(1.7), &solid(NAVY));
    c.stroke(
        &Line::new(on(at, 10.4, n), on(at, 12.8, n)).into(),
        &round_stroke(2.4),
        &solid(WHITE),
    );
}

/// A chrome surround.
fn chrome_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.4), 5.0),
        2.6,
        vgrad(r.y0, r.y1, WHITE, rgb(0x54, 0x70, 0x90)),
    );
}

/// A white key.
fn cream_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.4), 4.0),
        with_alpha(NAVY, 0.45),
    );
    c.fill_with(RoundedRect::from_rect(r, 4.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 0.8, NAVY);
}

// ---- Synthwave: two suns ----

const HOT: Color = rgb(0xff, 0x50, 0x90);
const GOLD: Color = rgb(0xff, 0xb8, 0x3c);
const AQUA: Color = rgb(0x40, 0xe4, 0xf4);

/// Plum to crimson dusk with two striped suns, one gold for the left, one aqua for the right.
fn synthwave() -> Look {
    let top = rgb(0x28, 0x0a, 0x40);
    let mut t = skin_base(
        top,
        rgb(0x50, 0x10, 0x3c),
        rgb(0xff, 0xf2, 0xf8),
        rgb(0xf4, 0xcc, 0xe4),
        rgb(0x14, 0x04, 0x22),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = HOT.with_alpha(0.75);
    t.screw_light = rgb(0xe0, 0xc0, 0xe4);
    t.screw_dark = rgb(0x6c, 0x3c, 0x78);
    t.bevel_light = Color::from_rgba8(255, 200, 240, 50);
    t.knob_track = rgb(0x14, 0x02, 0x1c);
    t.lcd = rgb(0x12, 0x02, 0x1c);
    t.button = rgb(0x24, 0x08, 0x34);
    t.led_off = rgb(0x62, 0x1c, 0x48);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(sun_ear),
        surface: Surface::Custom(two_suns),
        lettering: Lettering::Custom {
            caption: GOLD,
            name: dusk_name,
            section: split_title,
        },
        knobs: Knobs::Custom(sun_knob),
        windows: Windows::Custom(split_frame),
        button: Some(dusk_key),
        bar: GOLD,
        lcd_text: GOLD,
        lcd_muted: AQUA,
        button_text: rgb(0xff, 0xf4, 0xfa),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = GOLD;
    Look::new(t, HOT, style)
}

/// The name over a hot pink shadow.
fn dusk_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.2, 1.4);
    under.color = HOT;
    c.text(&under);
    c.text(&run);
}

/// A title over a rule that is gold on the left and aqua on the right.
fn split_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.6;
    let mid = s.rect.center().x;
    rule(c, s.rect.x0, mid - 2.0, y, 1.6, GOLD);
    rule(c, mid + 2.0, s.rect.x1, y, 1.6, AQUA);
}

/// A sun cut by slices, setting on `foot`, from `top` to `low`.
fn sun(c: &mut DisplayList, at: Point, r: f64, foot: f64, top: Color, low: Color) {
    c.push_clip(&Rect::new(at.x - r - 7.0, at.y - r - 7.0, at.x + r + 7.0, foot).into());
    c.fill_with(Circle::new(at, r + 7.0), with_alpha(low, 0.16));
    let brush = vgrad(at.y - r, foot, top, low);
    let mut y = at.y - r;
    let (mut band, mut gap) = (r * 0.8, 1.0);
    while y < foot {
        let lower = (y + band).min(foot);
        c.push_clip(&Rect::new(at.x - r, y, at.x + r, lower).into());
        c.fill_with(Circle::new(at, r), brush.clone());
        c.pop_clip();
        y += band + gap;
        band = (band * 0.4).max(3.0);
        gap += 0.6;
    }
    c.pop_clip();
}

/// Two suns over one gridded sea at the right.
fn two_suns(c: &mut DisplayList, _: &Theme, r: Rect) {
    if r.height() < 40.0 {
        let foot = r.y1 - 3.0;
        for (dx, ink) in [(96.0, GOLD), (44.0, AQUA)] {
            sun(c, pt(r.x1 - dx, foot), 14.0, foot, ink, HOT);
        }
        return;
    }
    let horizon = r.y1 - 21.0;
    let x0 = r.x1 - 182.0;
    sun(
        c,
        pt(r.x1 - 134.0, horizon - 11.0),
        29.0,
        horizon,
        rgb(0xff, 0xec, 0x60),
        HOT,
    );
    sun(
        c,
        pt(r.x1 - 48.0, horizon - 11.0),
        29.0,
        horizon,
        rgb(0xb0, 0xff, 0xf4),
        rgb(0x38, 0x70, 0xf4),
    );
    rule(c, x0, r.x1, horizon, 1.2, HOT);
    let mut grid = BezPath::new();
    let vanish = pt(r.x1 - 91.0, horizon - 14.0);
    for i in -6..=6 {
        let x = vanish.x + f64::from(i) * 16.0;
        let far = vanish + (pt(x, r.y1) - vanish) * (14.0 / (r.y1 - vanish.y));
        grid.move_to(far);
        grid.line_to(pt(far.x + (far.x - vanish.x) * 0.5, r.y1));
    }
    for y in [horizon + 5.0, horizon + 11.0, horizon + 18.0] {
        grid.move_to(pt(x0, y));
        grid.line_to(pt(r.x1, y));
    }
    c.stroke(
        &grid.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(HOT, 0.6)),
    );
}

/// Half a sun on each ear, gold on the left and aqua on the right.
fn sun_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let (ink, x) = if left {
        (GOLD, r.x1 - 1.0)
    } else {
        (AQUA, r.x0 + 1.0)
    };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.6, ink);
    c.push_clip(&r.into());
    let mut bands = BezPath::new();
    let at = pt(x, r.center().y);
    for i in 0..7u32 {
        let y = at.y - 15.0 + f64::from(i) * 4.6;
        let half = (225.0f64 - (y - at.y + 1.0).powi(2)).max(0.0).sqrt();
        bands.extend(Rect::new(at.x - half, y, at.x + half, y + 2.8).path_elements(0.1));
    }
    c.fill_with(bands, with_alpha(ink, 0.55));
    c.pop_clip();
}

/// A little striped sun of a knob with a white hand from a dark hub.
fn sun_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.2, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.2),
        &solid(rgb(0x7c, 0x2c, 0x68)),
    );
    if let Some(arc) = value_arc(at, 17.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at, 13.0),
        vgrad(
            at.y - 13.0,
            at.y + 13.0,
            rgb(0xff, 0xe0, 0x50),
            rgb(0xff, 0x28, 0x88),
        ),
    );
    let mut slits = BezPath::new();
    for (dy, h) in [(3.0, 1.0), (6.4, 1.5), (9.8, 2.0)] {
        let half = (169.0f64 - f64::powi(dy + h / 2.0, 2)).max(0.0).sqrt();
        slits.extend(
            Rect::new(at.x - half, at.y + dy, at.x + half, at.y + dy + h).path_elements(0.1),
        );
    }
    c.fill_with(slits, t.knob_track);
    c.fill_with(Circle::new(at, 7.6), t.knob_track);
    c.stroke(
        &Line::new(at, on(at, 11.6, n)).into(),
        &round_stroke(3.4),
        &solid(t.knob_track),
    );
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 11.0, n)).into(),
        &round_stroke(1.8),
        &solid(Color::WHITE),
    );
}

/// A frame gold down its left half and aqua down its right.
fn split_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mid = r.center().x;
    for (x, ink) in [(r.x0, GOLD), (r.x1, AQUA)] {
        let mut p = BezPath::new();
        p.move_to(pt(mid, r.y0));
        p.line_to(pt(x, r.y0));
        p.line_to(pt(x, r.y1));
        p.line_to(pt(mid, r.y1));
        c.stroke(&p.into(), &Stroke::new(1.3), &solid(ink));
    }
}

/// A plum key lit from two sides.
fn dusk_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    split_frame(c, t, r);
}

// ---- Ping Pong ----

const LINE: Color = rgb(0xf6, 0xf8, 0xf2);
const BALL: Color = rgb(0xff, 0x8a, 0x14);
const RUBBER: Color = rgb(0xc4, 0x20, 0x20);

/// A green table with its white lines, a net and an orange ball in flight; paddle knobs.
fn ping_pong() -> Look {
    let top = rgb(0x08, 0x52, 0x31);
    let mut t = skin_base(
        top,
        rgb(0x07, 0x42, 0x28),
        rgb(0xf8, 0xfc, 0xf4),
        rgb(0xdc, 0xf0, 0xe0),
        rgb(0x16, 0x18, 0x1a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = LINE;
    t.warning = rgb(0xff, 0xd8, 0x90);
    t.screw_light = rgb(0xf0, 0xf0, 0xec);
    t.screw_dark = rgb(0x6c, 0x70, 0x70);
    t.knob_track = rgb(0x04, 0x20, 0x12);
    t.lcd = rgb(0x03, 0x20, 0x12);
    t.button = rgb(0x06, 0x32, 0x1e);
    t.led_off = rgb(0x6c, 0x40, 0x1c);
    let mut style = PanelStyle {
        ears: Ears::Custom(net_post),
        surface: Surface::Custom(table),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xc4, 0x7c),
            name: table_name,
            section: court_title,
        },
        knobs: Knobs::Custom(paddle_knob),
        windows: Windows::Custom(line_window),
        button: Some(line_key),
        lcd_text: rgb(0xff, 0xac, 0x50),
        lcd_muted: rgb(0xa0, 0xd0, 0xac),
        button_text: LINE,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    Look::new(t, rgb(0xff, 0xac, 0x4c), style)
}

fn table_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.2, 1.4);
    under.color = rgb(0x02, 0x1c, 0x0e);
    c.text(&under);
    c.text(&run);
}

/// A title over a solid court line, a ball resting at its end.
fn court_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 11.0;
    rule(c, s.rect.x0, s.rect.x1, y, 1.8, LINE);
    c.fill_with(Circle::new(pt(s.rect.x1 - 2.4, y - 3.6), 2.4), BALL);
}

/// The edge lines and the centre line of the table, the net at the right and the ball's flight
/// over it.
fn table(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        Rect::new(r.x0 + 2.5, r.y0 + 2.0, r.x1 - 2.5, r.y1 - 2.5),
        1.6,
        with_alpha(LINE, 0.85),
    );
    if r.height() < 40.0 {
        let y = r.center().y;
        for i in 0..5u32 {
            let at = pt(
                r.x1 - 110.0 + f64::from(i) * 13.0,
                y + 6.0 - f64::from(i) * 2.2,
            );
            c.fill_with(
                Circle::new(at, 1.0 + 0.3 * f64::from(i)),
                with_alpha(BALL, 0.8),
            );
        }
        c.fill_with(Circle::new(pt(r.x1 - 36.0, y - 6.0), 6.5), BALL);
        return;
    }
    let net = r.x1 - 96.0;
    rule(
        c,
        net - 96.0,
        r.x1 - 3.0,
        r.y1 - 17.0,
        1.2,
        with_alpha(LINE, 0.6),
    );
    // The net: mesh under a white tape, on two posts.
    let (top, foot) = (r.y0 + 24.0, r.y1 - 3.0);
    let mut mesh = BezPath::new();
    let mut y = top + 4.0;
    while y < foot {
        mesh.move_to(pt(net - 9.0, y));
        mesh.line_to(pt(net + 9.0, y));
        y += 4.0;
    }
    for dx in [-9.0, -4.5, 0.0, 4.5, 9.0] {
        mesh.move_to(pt(net + dx, top));
        mesh.line_to(pt(net + dx, foot));
    }
    c.fill_with(
        Rect::new(net - 9.0, top, net + 9.0, foot),
        rgb(0x05, 0x34, 0x1f),
    );
    c.stroke(
        &mesh.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(LINE, 0.55)),
    );
    c.fill_with(
        Rect::new(net - 11.0, top - 3.0, net + 11.0, top + 2.0),
        LINE,
    );
    // The flight: from one side, over the net, bouncing on the other.
    let mut flight = BezPath::new();
    for k in 1..=15u32 {
        let f = f64::from(k) / 16.0;
        let x = net - 82.0 + 144.0 * f;
        let lift = 4.0 * f * (1.0 - f);
        let y = r.y1 - 21.0 - lift * (r.height() - 30.0);
        flight.extend(Circle::new(pt(x, y), 0.6 + 1.6 * f).path_elements(0.2));
    }
    c.fill_with(flight, with_alpha(BALL, 0.75));
    let ball = pt(net + 62.0, r.y1 - 26.0);
    c.fill_with(
        Circle::new(ball + Vec2::new(3.0, 11.0), 6.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(ball, 9.0),
        Gradient::new_radial(ball + Vec2::new(-3.0, -3.0), 13.0).with_stops([
            rgb(0xff, 0xd8, 0x8c),
            BALL,
            rgb(0xb4, 0x50, 0x04),
        ]),
    );
}

/// A white post on the black table edge.
fn net_post(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let x = if left { r.x1 - 1.6 } else { r.x0 + 1.6 };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 3.0, LINE);
}

/// A paddle seen face on, red rubber in a wooden rim; a white stripe points.
fn paddle_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.9),
        &solid(with_alpha(LINE, 0.5)),
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.6, 3.0), 13.4),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        Circle::new(at, 13.4),
        vgrad(
            at.y - 13.4,
            at.y + 13.4,
            rgb(0xf0, 0xc8, 0x8c),
            rgb(0x9c, 0x6c, 0x34),
        ),
    );
    c.fill_with(
        Circle::new(at, 11.2),
        vgrad(
            at.y - 11.2,
            at.y + 11.2,
            mix(RUBBER, Color::WHITE, 0.12),
            RUBBER,
        ),
    );
    c.stroke(
        &Line::new(on(at, 1.6, n), on(at, 11.0, n)).into(),
        &round_stroke(2.8),
        &solid(t.text),
    );
}

/// A bold white court line.
fn line_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r.inset(0.4), 1.8, LINE);
}

/// A dark green key edged in white.
fn line_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 1.5), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 1.5), 1.2, LINE);
}
