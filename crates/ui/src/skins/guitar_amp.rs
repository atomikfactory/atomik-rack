//! The skins of the Guitar Amp: Hardware, Stage and Desert Road.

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
pub(crate) const TYPE: &str = "atomik.guitar-amp";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Stage => Some(stage()),
        SkinId::DesertRoad => Some(desert_road()),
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

/// A closed polygon through `points`.
fn polygon(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    for (i, at) in points.iter().enumerate() {
        if i == 0 {
            p.move_to(*at);
        } else {
            p.line_to(*at);
        }
    }
    p.close_path();
    p
}

/// A section title written where the shared lettering writes it.
fn title(c: &mut DisplayList, t: &Theme, s: &Section, ink: Color) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            t.section_size + 0.5,
            ink,
        )
        .weight(700)
        .spacing(0.8)
        .fit(s.rect.width()),
    );
}

/// The name over a shadow of `ink`.
fn shadowed(c: &mut DisplayList, run: TextRun, ink: Color, offset: Vec2) {
    let mut under = run.clone();
    under.pos += offset;
    under.color = ink;
    c.text(&under);
    c.text(&run);
}

/// A horizontal gradient from `x0` to `x1`.
fn across<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

// ---- Hardware: tweed ----

const TWEED_INK: Color = rgb(0x24, 0x10, 0x04);
const CLOTH: Color = rgb(0x4a, 0x2c, 0x18);
const PIPING: Color = rgb(0xf4, 0xe6, 0xc4);
const LEATHER: Color = rgb(0x66, 0x36, 0x1a);
const BRASS: Color = rgb(0xd8, 0xac, 0x58);

/// A tweed combo: woven cloth, brown grille with cream piping, leather handle and corners,
/// cream radio knobs.
fn hardware() -> Look {
    let top = rgb(0xe0, 0xbe, 0x7a);
    let mut t = skin_base(
        top,
        rgb(0xc8, 0xa4, 0x60),
        TWEED_INK,
        rgb(0x30, 0x18, 0x08),
        LEATHER,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = LEATHER;
    t.screw_light = rgb(0xf8, 0xf8, 0xf4);
    t.screw_dark = rgb(0x70, 0x68, 0x60);
    t.knob_top = rgb(0xfc, 0xf2, 0xd8);
    t.knob_bottom = rgb(0xcc, 0xb4, 0x84);
    t.knob_pointer = TWEED_INK;
    t.lcd = rgb(0x2c, 0x18, 0x0c);
    t.button = rgb(0x4a, 0x26, 0x12);
    t.led_off = rgb(0x8a, 0x40, 0x28);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(bound_leather),
        surface: Surface::Custom(tweed),
        picture: Some(handle_and_grille),
        lettering: Lettering::Custom {
            caption: TWEED_INK,
            name: embossed_name,
            section: stitched_title,
        },
        knobs: Knobs::Custom(radio_knob),
        windows: Windows::Custom(piped_frame),
        button: Some(leather_tab),
        lcd_text: rgb(0xff, 0xe0, 0xa4),
        lcd_muted: rgb(0xd4, 0xac, 0x78),
        button_text: rgb(0xfa, 0xee, 0xd0),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xff, 0xc4, 0x60);
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, rgb(0x6a, 0x20, 0x08), style)
}

/// The diagonal weave of tweed: stripes one way, a fine thread across them.
fn tweed(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let (mut brown, mut straw, mut thread) = (BezPath::new(), BezPath::new(), BezPath::new());
    let mut x = r.x0 - h;
    let mut i = 0u32;
    while x < r.x1 {
        let path = if i.is_multiple_of(2) {
            &mut brown
        } else {
            &mut straw
        };
        path.move_to(pt(x, r.y1));
        path.line_to(pt(x + h, r.y0));
        x += 5.0;
        i += 1;
    }
    let mut x = r.x0 - h;
    while x < r.x1 {
        thread.move_to(pt(x, r.y0));
        thread.line_to(pt(x + h, r.y1));
        x += 3.4;
    }
    c.stroke(
        &brown.into(),
        &Stroke::new(2.0).with_dashes(0.0, [7.0, 2.0]),
        &solid(with_alpha(LEATHER, 0.17)),
    );
    c.stroke(
        &straw.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(Color::WHITE, 0.2)),
    );
    c.stroke(
        &thread.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(CLOTH, 0.13)),
    );
}

/// Leather binding with stitches and a plated corner at each end.
fn bound_leather(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [rgb(0x4a, 0x24, 0x10), LEATHER, rgb(0x3c, 0x1c, 0x0c)],
        ),
    );
    let seam = if left { r.x1 - 3.0 } else { r.x0 + 3.0 };
    c.stroke(
        &Line::new(pt(seam, r.y0), pt(seam, r.y1)).into(),
        &Stroke::new(1.2).with_dashes(0.0, [4.0, 3.0]),
        &solid(PIPING),
    );
    let (outer, inner) = if left { (r.x0, r.x1) } else { (r.x1, r.x0) };
    let mut corners = BezPath::new();
    corners.extend(polygon(&[
        pt(outer, r.y0),
        pt(inner, r.y0),
        pt(inner, r.y0 + 11.0),
        pt(outer, r.y0 + 27.0),
    ]));
    corners.extend(polygon(&[
        pt(outer, r.y1),
        pt(inner, r.y1),
        pt(inner, r.y1 - 11.0),
        pt(outer, r.y1 - 27.0),
    ]));
    c.fill_with(
        corners,
        across(
            r.x0,
            r.x1,
            [
                rgb(0x8c, 0x88, 0x80),
                rgb(0xfa, 0xf8, 0xf0),
                rgb(0x8c, 0x88, 0x80),
            ],
        ),
    );
}

/// The leather carrying handle over the grille cloth of the cabinet, with its badge.
fn handle_and_grille(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let cx = area.center().x;
    let k = (h / 230.0).min(1.0);
    // The handle: an arched strap between two plated feet.
    let y = area.y0 + 34.0 * k;
    let mut strap = BezPath::new();
    strap.move_to(pt(cx - w * 0.36, y));
    strap.curve_to(
        pt(cx - w * 0.24, y - 24.0 * k),
        pt(cx + w * 0.24, y - 24.0 * k),
        pt(cx + w * 0.36, y),
    );
    let strap: crate::canvas::Geom = strap.into();
    c.stroke(
        &strap,
        &round_stroke(13.0 * k),
        &solid(rgb(0x38, 0x1a, 0x0a)),
    );
    c.stroke(
        &strap,
        &round_stroke(10.0 * k),
        &solid(rgb(0x84, 0x4a, 0x24)),
    );
    c.stroke(
        &strap,
        &Stroke::new(0.8).with_dashes(0.0, [2.6, 2.4]),
        &solid(PIPING),
    );
    for x in [cx - w * 0.36, cx + w * 0.36] {
        let foot = Rect::from_center_size(pt(x, y + 2.0 * k), (17.0 * k, 11.0 * k));
        c.fill_with(
            RoundedRect::from_rect(foot, 3.0),
            vgrad(
                foot.y0,
                foot.y1,
                rgb(0xfa, 0xf8, 0xf0),
                rgb(0x80, 0x7a, 0x70),
            ),
        );
        c.fill_with(Circle::new(foot.center(), 1.8 * k), CLOTH);
    }
    // The grille.
    let grille = Rect::new(
        area.x0 + 2.0,
        area.y0 + 54.0 * k,
        area.x1 - 2.0,
        area.y1 - 3.0,
    );
    c.fill_with(RoundedRect::from_rect(grille, 9.0), CLOTH);
    c.push_clip(&RoundedRect::from_rect(grille, 9.0).into());
    let (mut warp, mut weft) = (BezPath::new(), BezPath::new());
    let mut x = grille.x0 + 2.0;
    while x < grille.x1 {
        warp.move_to(pt(x, grille.y0));
        warp.line_to(pt(x, grille.y1));
        x += 4.4;
    }
    let mut y = grille.y0 + 2.0;
    while y < grille.y1 {
        weft.move_to(pt(grille.x0, y));
        weft.line_to(pt(grille.x1, y));
        y += 4.4;
    }
    c.stroke(
        &warp.into(),
        &Stroke::new(1.7).with_dashes(0.0, [4.4, 4.4]),
        &solid(with_alpha(BRASS, 0.6)),
    );
    c.stroke(
        &weft.into(),
        &Stroke::new(1.7).with_dashes(4.4, [4.4, 4.4]),
        &solid(with_alpha(PIPING, 0.3)),
    );
    // The soft sheen of the cloth.
    c.fill_with(
        grille,
        vgrad(
            grille.y0,
            grille.y1,
            with_alpha(Color::WHITE, 0.1),
            with_alpha(Color::BLACK, 0.3),
        ),
    );
    c.pop_clip();
    c.stroke_with(RoundedRect::from_rect(grille, 9.0), 3.0, PIPING);
    // A plated badge with a star.
    let mid = pt(cx, grille.y0 + 26.0 * k);
    let badge = polygon(&[
        mid + Vec2::new(-24.0, 0.0) * k,
        mid + Vec2::new(-13.0, -12.0) * k,
        mid + Vec2::new(13.0, -12.0) * k,
        mid + Vec2::new(24.0, 0.0) * k,
        mid + Vec2::new(13.0, 12.0) * k,
        mid + Vec2::new(-13.0, 12.0) * k,
    ]);
    c.fill_with(
        badge.clone(),
        vgrad(
            mid.y - 12.0 * k,
            mid.y + 12.0 * k,
            rgb(0xff, 0xe8, 0xb0),
            rgb(0x90, 0x68, 0x24),
        ),
    );
    c.stroke(&badge.into(), &Stroke::new(1.0), &solid(TWEED_INK));
    let star: Vec<Point> = (0..10)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::PI / 5.0 - std::f64::consts::FRAC_PI_2;
            let rad = if i % 2 == 0 { 8.5 } else { 3.6 };
            mid + Vec2::new(a.cos(), a.sin()) * rad * k
        })
        .collect();
    c.fill_with(polygon(&star), CLOTH);
}

fn embossed_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, with_alpha(PIPING, 0.95), Vec2::new(0.9, 1.2));
}

/// A title over a row of saddle stitches.
fn stitched_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, TWEED_INK);
    let y = s.rect.y0 + 10.5;
    let line = Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y));
    c.stroke_with(line, 3.4, LEATHER);
    c.stroke(
        &line.into(),
        &Stroke::new(1.0).with_dashes(0.0, [4.0, 3.0]),
        &solid(PIPING),
    );
}

/// A cream radio knob with a ribbed edge and a brass cap, on a dotted dial.
fn radio_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut dots = BezPath::new();
    for i in 0..=10u32 {
        let p = on(at, 17.4, f64::from(i) / 10.0);
        dots.move_to(p);
        dots.line_to(p + Vec2::new(0.1, 0.0));
    }
    c.stroke(&dots.into(), &round_stroke(1.9), &solid(t.text));
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 2.8), 14.0),
        with_alpha(TWEED_INK, 0.35),
    );
    c.fill_with(Circle::new(at, 13.8), t.knob_bottom);
    c.stroke(
        &Circle::new(at, 12.8).into(),
        &Stroke::new(2.0).with_dashes(0.0, [1.4, 2.0]),
        &solid(rgb(0x8c, 0x74, 0x48)),
    );
    c.fill_with(
        Circle::new(at, 11.4),
        vgrad(at.y - 11.4, at.y + 11.4, t.knob_top, t.knob_bottom),
    );
    c.fill_with(
        Circle::new(at, 4.8),
        vgrad(
            at.y - 4.8,
            at.y + 4.8,
            rgb(0xff, 0xe0, 0x94),
            rgb(0x8c, 0x60, 0x20),
        ),
    );
    c.stroke(
        &Line::new(on(at, 5.4, n), on(at, 11.4, n)).into(),
        &round_stroke(2.8),
        &solid(t.knob_pointer),
    );
}

/// The dark mouth of a window bound in cream piping.
fn piped_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(0.2), 6.0), 1.6, LEATHER);
    c.stroke_with(RoundedRect::from_rect(r.inset(1.2), 6.5), 1.8, PIPING);
}

fn leather_tab(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.8), 6.0),
        with_alpha(TWEED_INK, 0.35),
    );
    c.fill_with(RoundedRect::from_rect(r, 6.0), t.button);
    c.stroke(
        &RoundedRect::from_rect(r.inset(-2.0), 4.0).into(),
        &Stroke::new(0.7).with_dashes(0.0, [2.6, 2.0]),
        &solid(with_alpha(PIPING, 0.75)),
    );
}

// ---- Stage ----

const CHROME_LIGHT: Color = rgb(0xf6, 0xf8, 0xff);
const CHROME: Color = rgb(0x9c, 0xa4, 0xb8);
const CHROME_DARK: Color = rgb(0x38, 0x3e, 0x4e);
const GEL_BLUE: Color = rgb(0x50, 0x90, 0xff);
const GEL_VIOLET: Color = rgb(0xc0, 0x60, 0xff);
const GEL_WHITE: Color = rgb(0xd8, 0xe8, 0xff);

/// A black stage: truss at the sides, lamps and haze, chrome hardware of a flight case.
fn stage() -> Look {
    let top = rgb(0x0c, 0x0c, 0x12);
    let mut t = skin_base(
        top,
        rgb(0x1c, 0x1a, 0x28),
        rgb(0xf6, 0xf8, 0xff),
        rgb(0xd2, 0xd8, 0xea),
        rgb(0x06, 0x06, 0x0a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = CHROME.with_alpha(0.7);
    t.screw_light = CHROME_LIGHT;
    t.screw_dark = CHROME_DARK;
    t.knob_top = CHROME_LIGHT;
    t.knob_bottom = rgb(0x60, 0x68, 0x80);
    t.knob_pointer = rgb(0x08, 0x08, 0x10);
    t.lcd = rgb(0x05, 0x06, 0x0c);
    t.button = rgb(0x12, 0x12, 0x1a);
    t.led_off = rgb(0x30, 0x34, 0x50);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(truss),
        surface: Surface::Custom(beams),
        picture: Some(spotlights),
        lettering: Lettering::Custom {
            caption: rgb(0x9c, 0xc0, 0xff),
            name: chrome_name,
            section: fading_title,
        },
        knobs: Knobs::Custom(chrome_knob),
        windows: Windows::Custom(flight_case),
        button: Some(chrome_edged),
        lcd_text: rgb(0xc4, 0xdc, 0xff),
        lcd_muted: rgb(0x8c, 0x98, 0xc4),
        button_text: rgb(0xf0, 0xf4, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0x8c, 0xbc, 0xff);
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, rgb(0xa8, 0xc8, 0xff), style)
}

/// A beam of light from `from` widening to `wide` at the height `to`, `lean` to the side.
fn beam(c: &mut DisplayList, from: Point, to: f64, lean: f64, wide: f64, color: Color, a: f32) {
    let shape = polygon(&[
        from + Vec2::new(-3.0, 0.0),
        from + Vec2::new(3.0, 0.0),
        pt(from.x + lean + wide / 2.0, to),
        pt(from.x + lean - wide / 2.0, to),
    ]);
    c.fill_with(
        shape,
        vgrad(from.y, to, with_alpha(color, a), with_alpha(color, 0.0)),
    );
}

/// Coloured beams crossing the dark of the hall.
fn beams(c: &mut DisplayList, _: &Theme, r: Rect) {
    let w = r.width();
    c.push_clip(&r.into());
    for (at, lean, wide, color) in [
        (0.30, 80.0, 90.0, GEL_BLUE),
        (0.55, -60.0, 70.0, GEL_VIOLET),
        (0.78, 70.0, 110.0, GEL_BLUE),
        (0.97, -90.0, 100.0, GEL_VIOLET),
    ] {
        beam(c, pt(r.x0 + w * at, r.y0), r.y1, lean, wide, color, 0.16);
    }
    let mut dust = BezPath::new();
    for at in crate::skin_paint::scatter(r, (r.area() / 2400.0) as u32, 71) {
        dust.move_to(at);
        dust.line_to(at + Vec2::new(0.2, 0.0));
    }
    c.stroke(
        &dust.into(),
        &round_stroke(1.3),
        &solid(with_alpha(GEL_WHITE, 0.2)),
    );
    c.pop_clip();
}

/// A run of aluminium lattice truss.
fn truss(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let (x0, x1) = (r.x0 + 2.5, r.x1 - 2.5);
    let mut lattice = BezPath::new();
    let mut y = r.y0;
    let mut flip = false;
    lattice.move_to(pt(x0, y));
    while y < r.y1 {
        y += 13.0;
        flip = !flip;
        lattice.line_to(pt(if flip { x1 } else { x0 }, y));
    }
    c.stroke(&lattice.into(), &Stroke::new(1.4), &solid(CHROME_DARK));
    for x in [x0, x1] {
        c.stroke_with(
            Line::new(pt(x, r.y0), pt(x, r.y1)),
            2.4,
            across(x - 1.2, x + 1.2, [CHROME_DARK, CHROME_LIGHT, CHROME_DARK]),
        );
    }
}

/// Lamps on a bar throwing light through the haze onto the boards, with a wedge monitor and a
/// microphone stand in it.
fn spotlights(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |x: f64, y: f64| pt(area.x0 + x * w, area.y0 + y * h);
    let floor = at(0.0, 0.8).y;
    for (x, lean, color) in [
        (0.14, 0.24, GEL_VIOLET),
        (0.5, 0.0, GEL_WHITE),
        (0.86, -0.24, GEL_BLUE),
    ] {
        let lamp = at(x, 0.09);
        beam(c, lamp, floor, lean * w, w * 0.46, color, 0.5);
        let pool = vello::kurbo::Ellipse::new(pt(lamp.x + lean * w, floor), (w * 0.23, 5.0), 0.0);
        c.fill_with(pool, with_alpha(color, 0.34));
    }
    // The bar and the lamps hung from it.
    c.stroke_with(Line::new(at(0.0, 0.02), at(1.0, 0.02)), 2.2, CHROME);
    for (x, tilt, color) in [
        (0.14, -0.35, GEL_VIOLET),
        (0.5, 0.0, GEL_WHITE),
        (0.86, 0.35, GEL_BLUE),
    ] {
        let head = at(x, 0.075);
        c.stroke_with(Line::new(at(x, 0.02), head), 1.6, CHROME);
        let axis = Vec2::new(-f64::sin(tilt), f64::cos(tilt));
        let side = Vec2::new(axis.y, -axis.x);
        let can = polygon(&[
            head - axis * 7.0 + side * 6.0,
            head - axis * 7.0 - side * 6.0,
            head + axis * 8.0 - side * 9.0,
            head + axis * 8.0 + side * 9.0,
        ]);
        c.fill_with(can.clone(), rgb(0x24, 0x26, 0x34));
        c.stroke(&can.into(), &Stroke::new(1.0), &solid(CHROME));
        c.stroke_with(
            Line::new(
                head + axis * 9.0 - side * 8.0,
                head + axis * 9.0 + side * 8.0,
            ),
            2.6,
            color,
        );
    }
    // The stage and its edge.
    c.fill_with(
        Rect::new(area.x0, floor, area.x1, area.y1),
        vgrad(
            floor,
            area.y1,
            with_alpha(CHROME_DARK, 0.7),
            with_alpha(Color::BLACK, 0.0),
        ),
    );
    c.stroke_with(
        Line::new(pt(area.x0, floor), pt(area.x1, floor)),
        1.0,
        CHROME,
    );
    let mut boards = BezPath::new();
    for i in -3..=3 {
        boards.move_to(pt(area.center().x + f64::from(i) * 11.0, floor));
        boards.line_to(pt(area.center().x + f64::from(i) * 21.0, area.y1));
    }
    c.stroke(
        &boards.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(CHROME, 0.4)),
    );
    // A microphone on its stand in the middle beam.
    let mut stand = BezPath::new();
    stand.move_to(at(0.5, 0.56));
    stand.line_to(at(0.5, 0.82));
    stand.move_to(at(0.36, 0.86));
    stand.line_to(at(0.5, 0.82));
    stand.line_to(at(0.64, 0.86));
    stand.move_to(at(0.5, 0.56));
    stand.line_to(at(0.43, 0.535));
    c.stroke(
        &stand.into(),
        &round_stroke(2.0),
        &solid(rgb(0x02, 0x02, 0x06)),
    );
    c.fill_with(Circle::new(at(0.41, 0.528), 4.6), rgb(0x02, 0x02, 0x06));
    // The wedge at the front.
    let wedge = polygon(&[
        at(0.54, 0.97),
        at(0.62, 0.89),
        at(0.94, 0.89),
        at(0.99, 0.97),
    ]);
    c.fill_with(wedge.clone(), rgb(0x08, 0x08, 0x10));
    c.stroke(&wedge.into(), &Stroke::new(1.0), &solid(CHROME));
}

fn chrome_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x4c, 0x60, 0x9c), Vec2::new(0.0, 1.6));
}

/// A title over a beam that fades out along the section.
fn fading_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, CHROME_LIGHT);
    let y = s.rect.y0 + 10.0;
    let ray = polygon(&[
        pt(s.rect.x0, y - 0.2),
        pt(s.rect.x1, y - 0.8),
        pt(s.rect.x1, y + 2.6),
        pt(s.rect.x0, y + 1.0),
    ]);
    c.fill_with(
        ray,
        across(
            s.rect.x0,
            s.rect.x1,
            [
                CHROME_LIGHT,
                with_alpha(GEL_BLUE, 0.55),
                with_alpha(GEL_VIOLET, 0.0),
            ],
        ),
    );
}

/// A turned chrome knob: a knurled barrel and a mirror cap, lit ring behind.
fn chrome_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.6),
        &solid(rgb(0x3c, 0x40, 0x5c)),
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        let arc: crate::canvas::Geom = arc.into();
        c.stroke(&arc, &round_stroke(5.4), &solid(with_alpha(GEL_BLUE, 0.35)));
        c.stroke(&arc, &round_stroke(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(0.8, 3.0), 13.4),
        with_alpha(Color::BLACK, 0.55),
    );
    c.fill_with(Circle::new(at, 13.4), CHROME_DARK);
    c.stroke(
        &Circle::new(at, 12.2).into(),
        &Stroke::new(2.4).with_dashes(0.0, [1.0, 1.4]),
        &solid(CHROME),
    );
    c.fill_with(
        Circle::new(at, 10.8),
        Brush::Gradient(
            Gradient::new_linear(at - Vec2::new(7.0, 9.0), at + Vec2::new(7.0, 9.0)).with_stops([
                t.knob_top,
                t.knob_bottom,
                t.knob_top,
                t.knob_bottom,
            ]),
        ),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 10.0, n)).into(),
        &round_stroke(2.6),
        &solid(t.knob_pointer),
    );
}

/// The aluminium edging of a flight case with ball corners.
fn flight_case(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.8), 3.0),
        2.4,
        vgrad(r.y0, r.y1, CHROME_LIGHT, CHROME_DARK),
    );
    let mut corners = BezPath::new();
    for x in [r.x0 - 1.0, r.x1 + 1.0] {
        for y in [r.y0 - 1.0, r.y1 + 1.0] {
            corners.extend(Circle::new(pt(x, y), 2.6).path_elements(0.1));
        }
    }
    c.fill_with(corners, CHROME);
}

fn chrome_edged(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r.inset(1.5), 4.0),
        vgrad(r.y0, r.y1, CHROME_LIGHT, CHROME_DARK),
    );
    c.fill_with(RoundedRect::from_rect(r, 2.5), t.button);
}

// ---- Desert Road ----

const SAND_INK: Color = rgb(0xff, 0xee, 0xcc);
const RUST: Color = rgb(0x8c, 0x3a, 0x10);
const RUST_DARK: Color = rgb(0x3c, 0x14, 0x06);
const SUN: Color = rgb(0xff, 0xc8, 0x48);
const ROAD_YELLOW: Color = rgb(0xff, 0xc4, 0x20);

/// Rusted sheet in the heat: a long road, the sun low over it, bottle-cap knobs.
fn desert_road() -> Look {
    let top = rgb(0x7c, 0x36, 0x12);
    let mut t = skin_base(
        top,
        rgb(0x46, 0x1a, 0x0a),
        rgb(0xff, 0xf4, 0xe0),
        rgb(0xff, 0xe4, 0xc0),
        RUST_DARK,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = SAND_INK.with_alpha(0.6);
    t.screw_light = rgb(0xd8, 0xa8, 0x80);
    t.screw_dark = rgb(0x50, 0x20, 0x08);
    t.bevel_light = Color::from_rgba8(255, 210, 160, 60);
    t.knob_top = rgb(0xf8, 0xe4, 0xbc);
    t.knob_bottom = rgb(0xd0, 0xac, 0x78);
    t.knob_pointer = RUST_DARK;
    t.lcd = rgb(0x1e, 0x0c, 0x06);
    t.button = rgb(0x34, 0x14, 0x08);
    t.led_off = rgb(0x70, 0x34, 0x18);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(corroded_rail),
        surface: Surface::Custom(rust),
        picture: Some(long_road),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xd0, 0x60),
            name: sign_name,
            section: lane_title,
        },
        knobs: Knobs::Custom(bottle_cap),
        windows: Windows::Custom(road_sign),
        button: Some(enamel_plate),
        lcd_text: rgb(0xff, 0xd4, 0x74),
        lcd_muted: rgb(0xe0, 0x9c, 0x68),
        button_text: SAND_INK,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xff, 0xb0, 0x40);
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, ROAD_YELLOW, style)
}

/// Blooms of rust, pitting and a few long scratches.
fn rust(c: &mut DisplayList, _: &Theme, r: Rect) {
    for (i, at) in crate::skin_paint::scatter(r, 14, 91)
        .into_iter()
        .enumerate()
    {
        let radius = 14.0 + f64::from((i as u32 * 13) % 27);
        let blot = crate::skin_paint::contour(at, radius, 0.3, i as u64 * 17 + 3);
        let color = if i.is_multiple_of(2) {
            rgb(0x2c, 0x0c, 0x00)
        } else {
            rgb(0xc0, 0x5c, 0x14)
        };
        c.fill_with(blot, with_alpha(color, 0.17));
    }
    let mut pits = BezPath::new();
    for at in crate::skin_paint::scatter(r, (r.area() / 420.0) as u32, 53) {
        pits.move_to(at);
        pits.line_to(at + Vec2::new(0.7, 0.3));
    }
    c.stroke(
        &pits.into(),
        &round_stroke(1.4),
        &solid(with_alpha(rgb(0x1c, 0x06, 0x00), 0.35)),
    );
    let mut scratches = BezPath::new();
    for at in crate::skin_paint::scatter(r, 9, 12) {
        scratches.move_to(at);
        scratches.line_to(at + Vec2::new(38.0, -9.0));
    }
    c.stroke(
        &scratches.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(SAND_INK, 0.16)),
    );
}

/// An angle iron eaten by rust, bolted.
fn corroded_rail(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, across(r.x0, r.x1, [RUST_DARK, RUST, RUST_DARK]));
    let mut flakes = BezPath::new();
    for at in crate::skin_paint::scatter(r, (r.height() / 5.0) as u32, 29) {
        flakes.move_to(at);
        flakes.line_to(at + Vec2::new(1.6, 1.0));
    }
    c.stroke(
        &flakes.into(),
        &round_stroke(2.4),
        &solid(with_alpha(rgb(0xe0, 0x80, 0x30), 0.45)),
    );
}

/// The sun low in a banded sky, hills, a line of poles and the road running to the horizon
/// through the heat.
fn long_road(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |x: f64, y: f64| pt(area.x0 + x * w, area.y0 + y * h);
    let horizon = at(0.0, 0.44).y;
    let frame = RoundedRect::from_rect(area.inset(-1.0), 8.0);
    c.push_clip(&frame.into());
    c.fill_with(
        Rect::new(area.x0, area.y0, area.x1, horizon),
        Brush::Gradient(
            Gradient::new_linear(pt(0.0, area.y0), pt(0.0, horizon)).with_stops([
                rgb(0x34, 0x10, 0x30),
                rgb(0xb0, 0x30, 0x20),
                rgb(0xf8, 0x88, 0x28),
                rgb(0xff, 0xd8, 0x78),
            ]),
        ),
    );
    let sun = at(0.5, 0.33);
    c.fill_with(Circle::new(sun, w * 0.3), with_alpha(SUN, 0.3));
    c.fill_with(Circle::new(sun, w * 0.2), rgb(0xff, 0xec, 0xa8));
    let mut shimmer = BezPath::new();
    for (i, dy) in [2.0, 8.0, 13.0].into_iter().enumerate() {
        let y = sun.y + dy;
        let half = w * (0.34 - 0.05 * i as f64);
        shimmer.move_to(pt(sun.x - half, y));
        shimmer.quad_to(pt(sun.x - half / 2.0, y - 2.0), pt(sun.x, y));
        shimmer.quad_to(pt(sun.x + half / 2.0, y + 2.0), pt(sun.x + half, y));
    }
    c.stroke(
        &shimmer.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(rgb(0xe0, 0x58, 0x20), 0.8)),
    );
    // Low hills, far off.
    c.fill_with(
        polygon(&[
            at(0.0, 0.44),
            at(0.0, 0.40),
            at(0.12, 0.38),
            at(0.27, 0.415),
            at(0.42, 0.44),
            at(0.62, 0.44),
            at(0.74, 0.405),
            at(0.88, 0.39),
            at(1.0, 0.42),
            at(1.0, 0.44),
        ]),
        rgb(0x58, 0x18, 0x20),
    );
    c.fill_with(
        Rect::new(area.x0, horizon, area.x1, area.y1),
        vgrad(
            horizon,
            area.y1,
            rgb(0xd8, 0x70, 0x28),
            rgb(0x5c, 0x24, 0x10),
        ),
    );
    let road = polygon(&[
        at(0.47, 0.44),
        at(0.53, 0.44),
        at(1.12, 1.0),
        at(-0.12, 1.0),
    ]);
    c.fill_with(
        road,
        vgrad(
            horizon,
            area.y1,
            rgb(0x74, 0x50, 0x50),
            rgb(0x1e, 0x16, 0x1a),
        ),
    );
    let mut edges = BezPath::new();
    edges.move_to(at(0.48, 0.44));
    edges.line_to(at(-0.04, 1.0));
    edges.move_to(at(0.52, 0.44));
    edges.line_to(at(1.04, 1.0));
    c.stroke(&edges.into(), &Stroke::new(1.3), &solid(SAND_INK));
    let mut centre = BezPath::new();
    let (mut y, mut length) = (0.46, 0.014);
    while y < 1.0 {
        let half = 0.004 + (y - 0.44) * 0.045;
        let far = (length * 0.5_f64).min(1.0 - y);
        centre.extend(polygon(&[
            at(0.5 - half * 0.7, y),
            at(0.5 + half * 0.7, y),
            at(0.5 + half, y + far * 1.6),
            at(0.5 - half, y + far * 1.6),
        ]));
        y += length * 1.6;
        length *= 1.45;
    }
    c.fill_with(centre, ROAD_YELLOW);
    // Telephone poles marching away, and their wire.
    let mut poles = BezPath::new();
    let mut wire = BezPath::new();
    let tops = [
        (0.90, 0.21, 0.78),
        (0.76, 0.31, 0.62),
        (0.66, 0.37, 0.53),
        (0.60, 0.40, 0.49),
    ];
    for (i, (x, top, foot)) in tops.into_iter().enumerate() {
        let arm = 0.11 - 0.024 * i as f64;
        poles.move_to(at(x, foot));
        poles.line_to(at(x, top));
        poles.move_to(at(x - arm, top + 0.014));
        poles.line_to(at(x + arm, top + 0.014));
        if i == 0 {
            wire.move_to(at(1.05, 0.15));
            wire.quad_to(at(0.98, 0.24), at(x, top + 0.014));
        } else {
            let (px, ptop, _) = tops[i - 1];
            wire.move_to(at(px, ptop + 0.014));
            wire.quad_to(
                at((px + x) / 2.0, (ptop + top) / 2.0 + 0.05),
                at(x, top + 0.014),
            );
        }
    }
    c.stroke(&poles.into(), &round_stroke(2.2), &solid(RUST_DARK));
    c.stroke(&wire.into(), &Stroke::new(0.7), &solid(RUST_DARK));
    // A tall cactus by the road.
    let mut cactus = BezPath::new();
    cactus.move_to(at(0.16, 0.66));
    cactus.line_to(at(0.16, 0.43));
    cactus.move_to(at(0.16, 0.57));
    cactus.quad_to(at(0.06, 0.575), at(0.06, 0.49));
    cactus.move_to(at(0.16, 0.54));
    cactus.quad_to(at(0.27, 0.54), at(0.27, 0.47));
    c.stroke(
        &cactus.into(),
        &round_stroke(5.4),
        &solid(rgb(0x1c, 0x24, 0x10)),
    );
    c.pop_clip();
    c.stroke_with(frame, 2.0, SAND_INK);
}

fn sign_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, RUST_DARK, Vec2::new(1.2, 1.6));
}

/// A title over the broken yellow line of the road.
fn lane_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, SAND_INK);
    let y = s.rect.y0 + 10.5;
    let line: crate::canvas::Geom = Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)).into();
    c.stroke(&line, &Stroke::new(3.4), &solid(with_alpha(RUST_DARK, 0.9)));
    c.stroke(
        &line,
        &Stroke::new(1.8).with_dashes(0.0, [9.0, 5.0]),
        &solid(ROAD_YELLOW),
    );
}

/// A crimped bottle cap, rusted round its edge, enamelled cream in the middle.
fn bottle_cap(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.8, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(2.0),
        &solid(with_alpha(RUST_DARK, 0.85)),
    );
    if let Some(arc) = value_arc(at, 17.8, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    let crimp = |center: Point| {
        let turn = n * KNOB_SWEEP;
        let points: Vec<Point> = (0..32u32)
            .map(|i| {
                let a = turn + f64::from(i) * std::f64::consts::TAU / 32.0;
                let rad = if i.is_multiple_of(2) { 14.6 } else { 12.4 };
                center + Vec2::new(a.cos(), a.sin()) * rad
            })
            .collect();
        polygon(&points)
    };
    c.fill_with(
        crimp(at + Vec2::new(1.0, 2.8)),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        crimp(at),
        vgrad(
            at.y - 14.6,
            at.y + 14.6,
            rgb(0xe8, 0xa0, 0x64),
            rgb(0x64, 0x28, 0x0c),
        ),
    );
    c.fill_with(
        Circle::new(at, 10.4),
        vgrad(at.y - 10.4, at.y + 10.4, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(at, 8.4), 0.8, with_alpha(RUST, 0.7));
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 9.6, n)).into(),
        &round_stroke(3.0),
        &solid(t.knob_pointer),
    );
    c.fill_with(Circle::new(at, 2.6), RUST_DARK);
}

/// The white keyline of a road sign, bolted at its corners.
fn road_sign(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(1.2), 6.0), 2.4, RUST_DARK);
    c.stroke_with(RoundedRect::from_rect(r.inset(0.4), 5.0), 1.2, SAND_INK);
    let mut bolts = BezPath::new();
    for x in [r.x0 - 1.4, r.x1 + 1.4] {
        for y in [r.y0 - 1.4, r.y1 + 1.4] {
            bolts.move_to(pt(x, y));
            bolts.line_to(pt(x + 0.1, y));
        }
    }
    c.stroke(
        &bolts.into(),
        &round_stroke(3.4),
        &solid(rgb(0xc8, 0x90, 0x60)),
    );
}

fn enamel_plate(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.8, 1.8), 4.0),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(RoundedRect::from_rect(r, 4.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.6), 3.0),
        0.9,
        with_alpha(SAND_INK, 0.7),
    );
}
