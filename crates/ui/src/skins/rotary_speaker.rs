//! The skins of the Rotary Speaker: Hardware, Carousel and Cyclone.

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
pub(crate) const TYPE: &str = "atomik.rotary-speaker";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Carousel => Some(carousel()),
        SkinId::Cyclone => Some(cyclone()),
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

// Hardware: a walnut cabinet with louvres.

/// The ivory of the lettering and of the knob lines.
const IVORY: Color = rgb(0xfa, 0xec, 0xc8);
/// The dark inside the cabinet.
const HOLLOW: Color = rgb(0x10, 0x07, 0x02);

fn hardware() -> Look {
    let top = rgb(0x74, 0x42, 0x1e);
    let mut t = skin_base(
        top,
        rgb(0x4c, 0x28, 0x10),
        rgb(0xff, 0xf6, 0xde),
        rgb(0xfc, 0xea, 0xc8),
        rgb(0x2c, 0x16, 0x08),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    // A paler amber: the body is a mid tone.
    t.warning = rgb(0xff, 0xee, 0xb4);
    t.lcd = rgb(0x1a, 0x0d, 0x04);
    t.button = rgb(0x22, 0x10, 0x06);
    t.led_off = rgb(0x70, 0x46, 0x24);
    t.name_size = 14.0;
    let style = PanelStyle {
        ears: Ears::Wood,
        surface: Surface::Custom(louvred_cabinet),
        lettering: Lettering::Custom {
            caption: IVORY,
            name: cabinet_name,
            section: inlaid_title,
        },
        knobs: Knobs::Custom(chicken_head),
        windows: Windows::Custom(brass_window),
        button: Some(ivory_edged),
        lcd_text: rgb(0xff, 0xc4, 0x70),
        lcd_muted: rgb(0xc8, 0x9c, 0x6c),
        button_text: IVORY,
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0xff, 0xdc, 0x9c), style)
}

/// Walnut grain over the whole cabinet and, at the free end, the louvres the sound turns out of.
fn louvred_cabinet(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    let mut y = 2.0;
    let mut i = 0u32;
    while y < h {
        let path = if i % 4 == 1 { &mut light } else { &mut dark };
        let phase = f64::from(i * 29 % 23);
        path.move_to(pt(r.x0, y));
        let mut x = r.x0;
        while x < r.x1 {
            let bend = ((x * 0.017 + phase).sin() + (x * 0.006 + phase).cos()) * 3.0;
            path.quad_to(pt(x + 30.0, y + bend), pt(x + 60.0, y + bend * 0.4));
            x += 60.0;
        }
        y += 4.6 + f64::from(i % 3);
        i += 1;
    }
    c.stroke(
        &dark.into(),
        &Stroke::new(1.3),
        &solid(with_alpha(HOLLOW, 0.28)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(rgb(0xe8, 0xa8, 0x60), 0.14)),
    );
    let width = if folded { 420.0 } else { 232.0 };
    let case = Rect::new(r.x1 - width - 10.0, 10.0, r.x1 - 10.0, h - 10.0);
    let case = if folded {
        Rect::new(case.x0, 5.0, case.x1, h - 5.0)
    } else {
        case
    };
    c.fill_with(
        RoundedRect::from_rect(case.inflate(4.0, 4.0), 9.0),
        rgb(0x3a, 0x1c, 0x0a),
    );
    c.stroke_with(
        RoundedRect::from_rect(case.inflate(4.0, 4.0), 9.0),
        1.2,
        with_alpha(rgb(0xf0, 0xb8, 0x70), 0.5),
    );
    c.fill_with(RoundedRect::from_rect(case, 6.0), HOLLOW);
    // Each slat: its sloping face, then the lit lip that faces up.
    let (mut faces, mut lips) = (BezPath::new(), BezPath::new());
    let pitch = if folded { 9.0 } else { 16.0 };
    let mut y = case.y0 + 3.0;
    while y + pitch * 0.6 < case.y1 {
        let slat = Rect::new(case.x0 + 6.0, y, case.x1 - 6.0, y + pitch * 0.62);
        faces.extend(RoundedRect::from_rect(slat, 2.0).path_elements(0.1));
        lips.move_to(pt(slat.x0 + 1.0, slat.y0 + 0.8));
        lips.line_to(pt(slat.x1 - 1.0, slat.y0 + 0.8));
        y += pitch;
    }
    c.fill_with(faces.clone(), rgb(0x66, 0x36, 0x16));
    c.fill_with(
        faces,
        vgrad(
            case.y0,
            case.y1,
            with_alpha(Color::WHITE, 0.14),
            with_alpha(Color::BLACK, 0.4),
        ),
    );
    c.stroke(
        &lips.into(),
        &Stroke::new(1.3),
        &solid(with_alpha(rgb(0xff, 0xd0, 0x90), 0.75)),
    );
    // The stile down the middle that holds the slats.
    if !folded {
        let cx = case.center().x;
        c.fill_with(
            Rect::new(cx - 6.0, case.y0, cx + 6.0, case.y1),
            rgb(0x4a, 0x24, 0x0e),
        );
        c.stroke_with(
            Line::new(pt(cx - 5.4, case.y0), pt(cx - 5.4, case.y1)),
            1.0,
            with_alpha(rgb(0xff, 0xd0, 0x90), 0.45),
        );
    }
}

/// The name in ivory, cut into the wood.
fn cabinet_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.6, 1.3);
    under.color = HOLLOW;
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A title over an inlaid strip of pale wood.
fn inlaid_title(c: &mut DisplayList, t: &Theme, s: &Section) {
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
        2.0,
        rgb(0xd8, 0xa0, 0x5c),
    );
    c.stroke_with(
        Line::new(pt(r.x0, r.y0 + 11.4), pt(r.x1, r.y0 + 11.4)),
        0.9,
        HOLLOW,
    );
}

/// A black pointer knob: a round foot drawn out to a beak that shows the value.
fn chicken_head(
    c: &mut DisplayList,
    t: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut dots = BezPath::new();
    for i in 0..=10u32 {
        let p = on(center, 18.6, f64::from(i) / 10.0);
        dots.move_to(p);
        dots.line_to(p + Vec2::new(0.2, 0.0));
    }
    c.stroke(&dots.into(), &round_stroke(1.6), &solid(t.text_muted));
    if let Some(arc) = value_arc(center, 16.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(1.6), &solid(accent));
    }
    let a = KNOB_START + n * KNOB_SWEEP;
    let dir = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-dir.y, dir.x);
    let mut beak = BezPath::new();
    beak.move_to(center + dir * 14.6);
    beak.line_to(center + dir * 5.0 + side * 6.0);
    beak.curve_to(
        center - dir * 3.0 + side * 13.0,
        center - dir * 14.0 + side * 8.0,
        center - dir * 12.0,
    );
    beak.curve_to(
        center - dir * 14.0 - side * 8.0,
        center - dir * 3.0 - side * 13.0,
        center + dir * 5.0 - side * 6.0,
    );
    beak.close_path();
    c.fill_with(
        Circle::new(center + Vec2::new(1.4, 3.2), 11.4),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        beak.clone(),
        vgrad(
            center.y - 13.0,
            center.y + 13.0,
            rgb(0x3c, 0x30, 0x2a),
            rgb(0x0a, 0x06, 0x04),
        ),
    );
    c.stroke_with(beak, 0.9, with_alpha(IVORY, 0.4));
    c.stroke(
        &Line::new(center, center + dir * 13.0).into(),
        &round_stroke(1.8),
        &solid(IVORY),
    );
}

/// A window in a brass plate with two pins.
fn brass_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.4), 3.0),
        2.0,
        vgrad(r.y0, r.y1, rgb(0xf4, 0xd4, 0x88), rgb(0x8c, 0x62, 0x24)),
    );
}

/// A dark key with an ivory edge.
fn ivory_edged(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 2.5), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.4), 2.5),
        0.9,
        with_alpha(IVORY, 0.7),
    );
}

// Carousel: fairground red and cream, with bulbs and a painted horse.

/// The red of the canvas.
const RED: Color = rgb(0xc0, 0x14, 0x24);
/// The cream of the canvas.
const CANVAS: Color = rgb(0xff, 0xf2, 0xd4);
/// The gilding.
const GILT: Color = rgb(0xe8, 0xa8, 0x20);

fn carousel() -> Look {
    let top = rgb(0xfc, 0xee, 0xcc);
    let mut t = skin_base(
        top,
        rgb(0xf4, 0xdc, 0xac),
        rgb(0x58, 0x04, 0x0c),
        rgb(0x50, 0x10, 0x10),
        RED,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xff, 0xe0, 0x80);
    t.screw_dark = rgb(0x94, 0x60, 0x10);
    t.lcd = rgb(0x5c, 0x06, 0x10);
    t.button = rgb(0x8c, 0x0a, 0x18);
    t.led_off = rgb(0xd8, 0x70, 0x60);
    t.name_size = 14.0;
    let style = PanelStyle {
        ears: Ears::Custom(tent_ear),
        surface: Surface::Custom(fairground),
        lettering: Lettering::Custom {
            caption: rgb(0x50, 0x10, 0x10),
            name: fair_name,
            section: fair_title,
        },
        knobs: Knobs::Custom(roundabout_knob),
        windows: Windows::Custom(bulb_frame),
        button: Some(red_key),
        lcd_text: rgb(0xff, 0xe9, 0xa8),
        lcd_muted: rgb(0xf0, 0xb4, 0x98),
        button_text: CANVAS,
        ..crate::skin::gear_style()
    };
    Look::new(t, rgb(0x8c, 0x0a, 0x18), style)
}

/// The striped tent roof with its scalloped valance and bulbs, and a horse on its twisted pole.
fn fairground(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let width = if folded { 450.0 } else { 240.0 };
    let x0 = r.x1 - width;
    // Faint stripes of the canvas behind the name.
    let mut faint = BezPath::new();
    let mut x = r.x0 + 4.0;
    while x < r.x0 + 90.0 {
        faint.extend(Rect::new(x, 0.0, x + 9.0, h).path_elements(0.1));
        x += 18.0;
    }
    c.fill_with(faint, with_alpha(RED, 0.08));
    // The back of the roundabout: stripes of canvas fanning down from the peak.
    let peak = pt(x0 + width * 0.5, -h * 0.55);
    let panels = if folded { 20 } else { 10 };
    let step = width / f64::from(panels);
    let mut red = BezPath::new();
    for i in (0..panels).step_by(2) {
        red.move_to(peak);
        red.line_to(pt(x0 + step * f64::from(i), h));
        red.line_to(pt(x0 + step * f64::from(i + 1), h));
        red.close_path();
    }
    c.push_clip(&Rect::new(x0, 0.0, r.x1, h).into());
    c.fill_with(red, RED);
    // The valance: scallops hanging from a gilded rail.
    let rail = if folded { h * 0.2 } else { 22.0 };
    let drop = if folded { 6.0 } else { 12.0 };
    let tabs = if folded { 26 } else { 12 };
    let w = width / f64::from(tabs);
    let (mut even, mut odd) = (BezPath::new(), BezPath::new());
    for i in 0..tabs {
        let x = x0 + w * f64::from(i);
        let p = if i % 2 == 0 { &mut even } else { &mut odd };
        p.move_to(pt(x, 0.0));
        p.line_to(pt(x + w, 0.0));
        p.line_to(pt(x + w, rail));
        p.curve_to(
            pt(x + w, rail + drop * 1.3),
            pt(x, rail + drop * 1.3),
            pt(x, rail),
        );
        p.close_path();
    }
    c.fill_with(odd, rgb(0x8c, 0x08, 0x18));
    c.fill_with(even, CANVAS);
    c.stroke_with(Line::new(pt(x0, rail), pt(r.x1, rail)), 4.0, GILT);
    let (mut halo, mut bulbs) = (BezPath::new(), BezPath::new());
    for i in 0..=tabs {
        let p = pt(x0 + w * f64::from(i), rail);
        halo.extend(Circle::new(p, 5.6).path_elements(0.1));
        bulbs.extend(Circle::new(p, 2.6).path_elements(0.1));
    }
    c.fill_with(halo, with_alpha(rgb(0xff, 0xd8, 0x40), 0.55));
    c.fill_with(bulbs, rgb(0xff, 0xff, 0xe0));
    c.pop_clip();
    c.stroke_with(Line::new(pt(x0, 0.0), pt(x0, h)), 2.0, GILT);
    if folded {
        return;
    }
    // The platform.
    c.fill_with(Rect::new(x0, h - 14.0, r.x1, h), rgb(0x8c, 0x08, 0x18));
    c.stroke_with(Line::new(pt(x0, h - 14.0), pt(r.x1, h - 14.0)), 3.0, GILT);
    // The pole, twisted with gold.
    let pole = x0 + width * 0.52;
    c.fill_with(Rect::new(pole - 3.5, rail, pole + 3.5, h - 14.0), GILT);
    let mut twist = BezPath::new();
    let mut y = rail + 4.0;
    while y < h - 20.0 {
        twist.move_to(pt(pole - 3.5, y + 5.0));
        twist.line_to(pt(pole + 3.5, y));
        y += 8.0;
    }
    c.stroke(
        &twist.into(),
        &Stroke::new(2.4),
        &solid(rgb(0x8c, 0x54, 0x08)),
    );
    // The horse, leaping to the left, on the pole.
    let o = pt(pole, rail + (h - 14.0 - rail) * 0.54);
    let at = |x: f64, y: f64| o + Vec2::new(x, y);
    let mut legs = BezPath::new();
    legs.move_to(at(-20.0, 6.0));
    legs.line_to(at(-36.0, 14.0));
    legs.line_to(at(-32.0, 28.0));
    legs.move_to(at(-12.0, 8.0));
    legs.line_to(at(-22.0, 24.0));
    legs.line_to(at(-36.0, 28.0));
    legs.move_to(at(20.0, 4.0));
    legs.line_to(at(36.0, 18.0));
    legs.line_to(at(30.0, 34.0));
    legs.move_to(at(14.0, 8.0));
    legs.line_to(at(20.0, 24.0));
    legs.line_to(at(12.0, 36.0));
    let legs: crate::canvas::Geom = legs.into();
    c.stroke(&legs, &round_stroke(7.0), &solid(rgb(0x58, 0x04, 0x0c)));
    c.stroke(&legs, &round_stroke(4.6), &solid(CANVAS));
    let mut horse = BezPath::new();
    horse.move_to(at(26.0, -6.0));
    horse.curve_to(at(32.0, 6.0), at(24.0, 14.0), at(10.0, 12.0));
    horse.line_to(at(-12.0, 13.0));
    horse.curve_to(at(-24.0, 12.0), at(-28.0, 2.0), at(-28.0, -8.0));
    horse.line_to(at(-34.0, -18.0));
    horse.line_to(at(-48.0, -12.0));
    horse.curve_to(at(-52.0, -18.0), at(-48.0, -24.0), at(-38.0, -30.0));
    horse.line_to(at(-34.0, -40.0));
    horse.line_to(at(-29.0, -32.0));
    horse.curve_to(at(-18.0, -30.0), at(-16.0, -14.0), at(-8.0, -9.0));
    horse.curve_to(at(4.0, -7.0), at(14.0, -12.0), at(26.0, -6.0));
    horse.close_path();
    c.fill_with(horse.clone(), CANVAS);
    c.stroke_with(horse, 1.4, rgb(0x58, 0x04, 0x0c));
    let mut mane = BezPath::new();
    mane.move_to(at(-31.0, -34.0));
    mane.curve_to(at(-18.0, -36.0), at(-10.0, -24.0), at(-4.0, -14.0));
    mane.curve_to(at(-14.0, -18.0), at(-18.0, -22.0), at(-26.0, -28.0));
    mane.close_path();
    // And the tail streaming behind.
    mane.move_to(at(26.0, -5.0));
    mane.curve_to(at(42.0, -16.0), at(46.0, 0.0), at(56.0, -8.0));
    mane.curve_to(at(52.0, 8.0), at(40.0, 2.0), at(30.0, 6.0));
    mane.close_path();
    c.fill_with(mane, GILT);
    c.fill_with(Circle::new(at(-38.0, -24.0), 1.8), rgb(0x20, 0x02, 0x04));
    // The saddle cloth.
    let mut saddle = BezPath::new();
    saddle.move_to(at(-12.0, -8.0));
    saddle.quad_to(at(0.0, -5.0), at(12.0, -9.0));
    saddle.line_to(at(10.0, 8.0));
    saddle.quad_to(at(0.0, 13.0), at(-10.0, 8.0));
    saddle.close_path();
    c.fill_with(saddle.clone(), RED);
    c.stroke_with(saddle, 1.8, GILT);
}

/// An ear striped like the canvas.
fn tent_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, CANVAS);
    let lean = if left { r.width() } else { -r.width() };
    let mut stripes = BezPath::new();
    let mut y = r.y0 - r.width();
    while y < r.y1 + r.width() {
        stripes.move_to(pt(r.x0, y));
        stripes.line_to(pt(r.x1, y + lean));
        stripes.line_to(pt(r.x1, y + lean + 10.0));
        stripes.line_to(pt(r.x0, y + 10.0));
        stripes.close_path();
        y += 20.0;
    }
    c.push_clip(&r.into());
    c.fill_with(stripes, RED);
    c.pop_clip();
}

/// Poster lettering: red over a gilded drop.
fn fair_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.6, 1.4);
    under.color = GILT;
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A title over a rail of little bulbs.
fn fair_title(c: &mut DisplayList, t: &Theme, s: &Section) {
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
    let y = r.y0 + 10.4;
    c.stroke_with(Line::new(pt(r.x0, y), pt(r.x1, y)), 1.0, RED);
    let mut bulbs = BezPath::new();
    let mut x = r.x0 + 3.0;
    while x < r.x1 {
        bulbs.move_to(pt(x, y));
        bulbs.line_to(pt(x + 0.1, y));
        x += 12.0;
    }
    c.stroke(&bulbs.into(), &round_stroke(3.2), &solid(GILT));
}

/// The top of a roundabout seen from above: red and cream wedges turning with the value.
fn roundabout_knob(
    c: &mut DisplayList,
    _: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.6),
        &solid(with_alpha(RED, 0.22)),
    );
    if let Some(arc) = value_arc(center, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(0.8, 2.4), 13.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(Circle::new(center, 13.0), CANVAS);
    let turn = KNOB_START + n * KNOB_SWEEP;
    let step = std::f64::consts::TAU / 10.0;
    let mut red = BezPath::new();
    for i in 0..5u32 {
        let a = turn + step * (2.0 * f64::from(i) + 0.5);
        let mut wedge = arc_path(center, 13.0, a, step);
        wedge.line_to(center);
        wedge.close_path();
        red.extend(wedge.elements().to_vec());
    }
    c.fill_with(red, RED);
    c.stroke_with(Circle::new(center, 13.0), 1.6, GILT);
    c.fill_with(Circle::new(center, 4.6), GILT);
    c.stroke(
        &Line::new(center, on(center, 12.0, n)).into(),
        &round_stroke(2.6),
        &solid(rgb(0x20, 0x02, 0x04)),
    );
}

/// A window in a red board ringed with bulbs.
fn bulb_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.4), 4.0), 2.0, GILT);
    let mut bulbs = BezPath::new();
    for p in [
        pt(r.x0, r.y0),
        pt(r.x1, r.y0),
        pt(r.x0, r.y1),
        pt(r.x1, r.y1),
        pt(r.center().x, r.y0 - 0.5),
        pt(r.center().x, r.y1 + 0.5),
    ] {
        bulbs.extend(Circle::new(p, 2.0).path_elements(0.1));
    }
    c.fill_with(bulbs, rgb(0xff, 0xfa, 0xd8));
}

/// A red key edged in gold.
fn red_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 4.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r.inset(0.4), 4.0), 1.2, GILT);
}

// Cyclone: a spiral cloud over slate, ice blue.

/// The cold light of the storm.
const ICE: Color = rgb(0xa8, 0xe8, 0xff);

fn cyclone() -> Look {
    let top = rgb(0x42, 0x54, 0x6a);
    let mut t = skin_base(
        top,
        rgb(0x18, 0x22, 0x32),
        rgb(0xf0, 0xfa, 0xff),
        rgb(0xd8, 0xea, 0xf6),
        rgb(0x12, 0x1a, 0x26),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    // A paler amber: the body is a mid tone.
    t.warning = rgb(0xff, 0xee, 0xb4);
    t.screw_light = rgb(0xd0, 0xe8, 0xf8);
    t.screw_dark = rgb(0x40, 0x54, 0x6c);
    t.knob_top = rgb(0x52, 0x66, 0x80);
    t.knob_bottom = rgb(0x14, 0x1e, 0x2e);
    t.lcd = rgb(0x0a, 0x12, 0x1e);
    t.button = rgb(0x1a, 0x28, 0x3a);
    t.led_off = rgb(0x40, 0x5c, 0x74);
    t.name_size = 14.0;
    let style = PanelStyle {
        ears: Ears::Custom(sleet_ear),
        surface: Surface::Custom(storm_eye),
        lettering: Lettering::Custom {
            caption: ICE,
            name: blown_name,
            section: wind_title,
        },
        knobs: Knobs::Custom(vortex_knob),
        windows: Windows::Custom(ice_frame),
        button: Some(slate_key),
        lcd_text: ICE,
        lcd_muted: rgb(0x80, 0xa4, 0xc0),
        button_text: rgb(0xf0, 0xfa, 0xff),
        ..crate::skin::gear_style()
    };
    Look::new(t, ICE, style)
}

/// Streaks of wind across the slate, and the great spiral of cloud at the free end.
fn storm_eye(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let mut streaks = BezPath::new();
    for (i, p) in crate::skin_paint::scatter(r, (r.area() / 2400.0) as u32, 59)
        .into_iter()
        .enumerate()
    {
        let len = 14.0 + f64::from(i as u32 % 5) * 9.0;
        streaks.move_to(p);
        streaks.quad_to(p + Vec2::new(len * 0.6, -1.0), p + Vec2::new(len, -5.0));
    }
    c.stroke(
        &streaks.into(),
        &round_stroke(0.9),
        &solid(with_alpha(ICE, 0.1)),
    );
    let eye = if folded {
        pt(r.x1 - 130.0, h * 0.5)
    } else {
        pt(r.x1 - 108.0, h * 0.5)
    };
    let (sx, sy) = if folded { (2.6, 0.34) } else { (1.08, 0.82) };
    c.fill_with(
        Circle::new(eye, h * 0.34),
        with_alpha(rgb(0xd8, 0xf0, 0xff), 0.12),
    );
    c.push_clip(&Rect::new(r.x0 + 100.0, 0.0, r.x1, h).into());
    // A band of cloud winding in from a point at the edge to a point at the eye.
    let band = |arms: &mut BezPath, start: f64, reach: f64, fat: f64| {
        const STEPS: u32 = 30;
        let at = |s: f64, side: f64| {
            let a = start + s * 4.4;
            let width = fat * (std::f64::consts::PI * s).sin().max(0.0).powf(0.9);
            let rad = 9.0 + reach * (1.0 - s).powf(1.4) + side * width * 0.5;
            eye + Vec2::new(a.cos() * sx, a.sin() * sy) * rad
        };
        arms.move_to(at(0.0, 0.0));
        for i in 1..=STEPS {
            arms.line_to(at(f64::from(i) / f64::from(STEPS), 1.0));
        }
        for i in (1..STEPS).rev() {
            arms.line_to(at(f64::from(i) / f64::from(STEPS), -1.0));
        }
        arms.close_path();
    };
    // Three layers, broad and dim under narrow and bright; all thin away towards the edge.
    let edge = 104.0 * sx.max(1.0);
    for (turn, reach, fat, color, alpha) in [
        (0.0, 100.0, 17.0, rgb(0x7c, 0xa4, 0xc8), 0.75),
        (0.42, 88.0, 10.0, ICE, 0.85),
        (0.78, 72.0, 5.5, rgb(0xf4, 0xfc, 0xff), 0.95),
    ] {
        let mut arms = BezPath::new();
        for k in 0..5u32 {
            let start = f64::from(k) * std::f64::consts::TAU / 5.0 + turn;
            // Uneven, as clouds are.
            let ragged = 1.0 - 0.09 * f64::from((k * 3) % 5) / 2.0;
            band(&mut arms, start, reach * ragged, fat);
        }
        c.fill_with(
            arms,
            Brush::Gradient(Gradient::new_radial(eye, edge as f32).with_stops([
                with_alpha(color, alpha),
                with_alpha(color, alpha * 0.6),
                with_alpha(color, 0.0),
            ])),
        );
    }
    c.pop_clip();
    c.fill_with(Circle::new(eye, 8.0 * sy.max(0.6)), rgb(0x0e, 0x16, 0x24));
    c.stroke_with(
        Circle::new(eye, 10.0 * sy.max(0.6)),
        2.0,
        rgb(0xe8, 0xf8, 0xff),
    );
}

/// A slate ear with slanting sleet.
fn sleet_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        vgrad(r.y0, r.y1, rgb(0x30, 0x40, 0x54), rgb(0x0c, 0x12, 0x1c)),
    );
    let mut sleet = BezPath::new();
    let mut y = r.y0 + 5.0;
    while y < r.y1 {
        sleet.move_to(pt(r.x0 + 2.0, y + 7.0));
        sleet.line_to(pt(r.x1 - 2.0, y));
        y += 11.0;
    }
    c.stroke(
        &sleet.into(),
        &round_stroke(1.0),
        &solid(with_alpha(ICE, 0.4)),
    );
}

/// The name with its trail blown behind it.
fn blown_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    for (d, alpha) in [(2.8, 0.2), (1.4, 0.4)] {
        let mut under = run.clone();
        under.pos += Vec2::new(d, 0.0);
        under.color = with_alpha(ICE, alpha);
        c.text(&under);
    }
    let mut over = run;
    over.color = t.text;
    c.text(&over);
}

/// A title over a gust that fades away.
fn wind_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    let r = s.rect;
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(r.x0, r.y0 + 7.5),
            t.section_size + 0.5,
            t.text,
        )
        .weight(700)
        .spacing(1.6),
    );
    let y = r.y0 + 10.4;
    let mut gust = BezPath::new();
    gust.move_to(pt(r.x0, y - 1.2));
    gust.line_to(pt(r.x1, y));
    gust.line_to(pt(r.x0, y + 1.2));
    gust.close_path();
    c.fill_with(
        gust,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0))
                .with_stops([ICE, with_alpha(ICE, 0.35)]),
        ),
    );
}

/// A disc of slate cut with three spiral grooves that turn with the value.
fn vortex_knob(
    c: &mut DisplayList,
    t: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(1.2),
        &solid(with_alpha(ICE, 0.3)),
    );
    if let Some(arc) = value_arc(center, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.6), 13.2),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(center, 13.2),
        vgrad(center.y - 13.2, center.y + 13.2, t.knob_top, t.knob_bottom),
    );
    let turn = KNOB_START + n * KNOB_SWEEP;
    let mut grooves = BezPath::new();
    for k in 0..3u32 {
        let base = turn + f64::from(k) * std::f64::consts::TAU / 3.0;
        for i in 0..=8u32 {
            let s = f64::from(i) / 8.0;
            let a = base - s * 2.2;
            let p = center + Vec2::new(a.cos(), a.sin()) * (12.0 - 8.5 * s);
            if i == 0 {
                grooves.move_to(p);
            } else {
                grooves.line_to(p);
            }
        }
    }
    c.stroke(
        &grooves.into(),
        &round_stroke(1.3),
        &solid(with_alpha(ICE, 0.55)),
    );
    c.stroke_with(Circle::new(center, 13.0), 0.9, with_alpha(ICE, 0.45));
    c.fill_with(Circle::new(on(center, 9.8, n), 2.6), Color::WHITE);
}

/// A window edged with frost.
fn ice_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(0.3), 9.0), 1.4, ICE);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.8), 11.0),
        0.8,
        with_alpha(ICE, 0.35),
    );
}

/// A slate key with a pale edge above.
fn slate_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 7.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.4), 7.0),
        0.9,
        with_alpha(ICE, 0.55),
    );
}
