//! The skins of the Compressor: Hardware, Hydraulic and Origami.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, gear_style, gear_tokens,
    light_tokens, rgb, skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.compressor";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Hydraulic => Some(hydraulic()),
        SkinId::Origami => Some(origami()),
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

/// The printing on the blue-silver face.
const NAVY: Color = rgb(0x0c, 0x1c, 0x34);

/// Pale blue-silver with large black knobs, thick black window bezels, a heat sink under the
/// name and a row of cooling slots.
fn hardware() -> Look {
    let top = rgb(0xc9, 0xda, 0xe8);
    let mut t = skin_base(
        top,
        rgb(0xa2, 0xb8, 0xcc),
        NAVY,
        rgb(0x14, 0x26, 0x40),
        rgb(0x5c, 0x70, 0x86),
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = NAVY.with_alpha(0.8);
    t.lcd = rgb(0x0c, 0x14, 0x1e);
    t.button = rgb(0x14, 0x1c, 0x28);
    t.led_off = rgb(0x34, 0x4a, 0x62);
    t.name_size = 15.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(slotted_ear),
        surface: Surface::Custom(milled_face),
        picture: Some(heat_sink),
        knobs: Knobs::Custom(big_black_knob),
        lettering: Lettering::Custom {
            caption: NAVY,
            name: white_edge_name,
            section: ruled_title,
        },
        button: Some(black_key),
        windows: Windows::Custom(black_bezel),
        lcd_text: rgb(0x8c, 0xd4, 0xff),
        lcd_muted: rgb(0x8a, 0xa8, 0xc4),
        button_text: rgb(0xee, 0xf6, 0xff),
        ..gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, rgb(0x0f, 0x4c, 0x86), style)
}

fn white_edge_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, with_alpha(Color::WHITE, 0.9));
}

/// A title on an engraved groove: dark line with a lit edge under it.
fn ruled_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, NAVY);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        1.6,
        with_alpha(NAVY, 0.75),
    );
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 1.6), pt(s.rect.x1, y + 1.6)),
        1.0,
        with_alpha(Color::WHITE, 0.8),
    );
}

/// A rack ear with long mounting slots.
fn slotted_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [
                rgb(0x6c, 0x80, 0x98),
                rgb(0xa8, 0xbc, 0xd0),
                rgb(0x58, 0x6c, 0x84),
            ],
        ),
    );
    let cx = r.center().x;
    let mut slots = BezPath::new();
    let mut y = 22.0;
    while y + 30.0 < r.y1 {
        slots.extend(
            RoundedRect::new(cx - 2.5, y + 18.0, cx + 2.5, y + 38.0, 2.5).path_elements(0.1),
        );
        y += 76.0;
    }
    c.fill_with(slots, rgb(0x1c, 0x28, 0x38));
}

/// Fine horizontal milling, and cooling slots cut in the empty lower right.
fn milled_face(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut lines = BezPath::new();
    let mut y = r.y0 + 2.0;
    while y < r.y1 {
        lines.move_to(pt(r.x0, y));
        lines.line_to(pt(r.x1, y));
        y += 3.0;
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.16)),
    );
    if r.height() < 150.0 {
        return;
    }
    let (mut cut, mut lip) = (BezPath::new(), BezPath::new());
    for i in 0..7u32 {
        let x = 540.0 + 27.0 * f64::from(i);
        let y1 = r.y1 - 14.0;
        cut.move_to(pt(x + 16.0, y1 - 46.0));
        cut.line_to(pt(x, y1));
        lip.move_to(pt(x + 19.4, y1 - 45.0));
        lip.line_to(pt(x + 3.4, y1 + 1.0));
    }
    c.stroke(
        &lip.into(),
        &round_stroke(3.0),
        &solid(with_alpha(Color::WHITE, 0.85)),
    );
    c.stroke(
        &cut.into(),
        &round_stroke(6.0),
        &solid(rgb(0x1e, 0x2c, 0x40)),
    );
}

/// A block of cooling fins.
fn heat_sink(c: &mut DisplayList, _: &Theme, area: Rect) {
    let body = area.inset((-6.0, -4.0));
    c.fill_with(
        RoundedRect::from_rect(body + Vec2::new(1.0, 2.0), 4.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(RoundedRect::from_rect(body, 4.0), rgb(0x1a, 0x22, 0x30));
    let fins = 9u32;
    let pitch = (body.width() - 6.0) / f64::from(fins);
    let mut fin = BezPath::new();
    let mut gleam = BezPath::new();
    for i in 0..fins {
        let x = body.x0 + 3.0 + pitch * f64::from(i) + 1.0;
        let face = Rect::new(x, body.y0 + 4.0, x + pitch - 2.4, body.y1 - 4.0);
        fin.extend(RoundedRect::from_rect(face, 2.0).path_elements(0.1));
        gleam.move_to(pt(x + 1.2, face.y0 + 2.0));
        gleam.line_to(pt(x + 1.2, face.y1 - 2.0));
    }
    c.fill_with(
        fin,
        vgrad(
            body.y0,
            body.y1,
            rgb(0xb4, 0xc8, 0xda),
            rgb(0x46, 0x5a, 0x72),
        ),
    );
    c.stroke(
        &gleam.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::WHITE, 0.6)),
    );
}

/// A large flat black knob with a bright rim line and a long white mark.
fn big_black_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut dots = BezPath::new();
    for i in 0..=8u32 {
        let p = on(at, 18.6, f64::from(i) / 8.0);
        dots.move_to(p);
        dots.line_to(p + Vec2::new(0.1, 0.0));
    }
    c.stroke(&dots.into(), &round_stroke(1.7), &solid(t.text_muted));
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.2), 16.0),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        Circle::new(at, 16.0),
        vgrad(
            at.y - 16.0,
            at.y + 16.0,
            rgb(0x46, 0x4c, 0x56),
            rgb(0x06, 0x08, 0x0c),
        ),
    );
    c.fill_with(
        Circle::new(at, 12.4),
        vgrad(
            at.y - 12.4,
            at.y + 12.4,
            rgb(0x14, 0x17, 0x1d),
            rgb(0x2c, 0x32, 0x3c),
        ),
    );
    c.stroke_with(Circle::new(at, 12.4), 0.8, with_alpha(Color::WHITE, 0.25));
    if let Some(arc) = value_arc(at, 14.2, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.2), &solid(accent));
    }
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 15.2, n)).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// A square black key with a lit upper edge.
fn black_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.6), 2.0),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(
        Line::new(pt(r.x0 + 2.0, r.y0 + 1.0), pt(r.x1 - 2.0, r.y0 + 1.0)),
        1.0,
        with_alpha(Color::WHITE, 0.35),
    );
}

/// A thick black bezel with a screw at each corner.
fn black_bezel(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(1.0), 4.0),
        3.4,
        rgb(0x14, 0x18, 0x20),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.8), 5.0),
        0.8,
        with_alpha(Color::WHITE, 0.85),
    );
}

// ---- Hydraulic ----

/// The warning red of the press.
const RED: Color = rgb(0xff, 0x6a, 0x50);
/// Cream stencil paint.
const STENCIL: Color = rgb(0xf4, 0xe8, 0xd4);

/// An oil-dark press: valve handwheels, chrome rams, hoses and warning red.
fn hydraulic() -> Look {
    let top = rgb(0x2b, 0x23, 0x18);
    let mut t = skin_base(
        top,
        rgb(0x10, 0x0c, 0x08),
        STENCIL,
        rgb(0xdc, 0xcc, 0xb0),
        rgb(0x14, 0x10, 0x0c),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.section_line = RED.with_alpha(0.85);
    t.screw_light = rgb(0xc8, 0xbc, 0xa8);
    t.screw_dark = rgb(0x50, 0x44, 0x34);
    t.lcd = rgb(0x12, 0x0a, 0x06);
    t.button = rgb(0x2a, 0x20, 0x18);
    t.led_off = rgb(0x6c, 0x24, 0x1a);
    t.on_accent = rgb(0x14, 0x08, 0x06);
    let mut style = PanelStyle {
        ears: Ears::Custom(ram_ear),
        surface: Surface::Custom(oiled_steel),
        picture: Some(press),
        knobs: Knobs::Custom(handwheel),
        lettering: Lettering::Custom {
            caption: RED,
            name: red_edge_name,
            section: red_title,
        },
        button: Some(valve_block),
        windows: Windows::Custom(bolted_window),
        lcd_text: rgb(0xff, 0x8a, 0x68),
        lcd_muted: rgb(0xc8, 0x9c, 0x78),
        button_text: STENCIL,
        ..gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, rgb(0xff, 0x60, 0x48), style)
}

fn red_edge_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x9c, 0x20, 0x14));
}

fn red_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, rgb(0xff, 0x86, 0x6c));
    let y = s.rect.y0 + 10.2;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        2.0,
        rgb(0xb8, 0x2c, 0x1c),
    );
    let ends = [s.rect.x0 + 2.0, s.rect.x1 - 2.0];
    for x in ends {
        c.fill_with(Circle::new(pt(x, y), 2.2), rgb(0xc8, 0xbc, 0xa8));
    }
}

/// A chrome ram with its collars.
fn ram_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let rod = r.inset((-3.0, 0.0));
    c.fill_with(
        rod,
        across(
            rod.x0,
            rod.x1,
            [
                rgb(0x34, 0x30, 0x2a),
                rgb(0xe8, 0xe4, 0xdc),
                rgb(0x80, 0x78, 0x6c),
                rgb(0x1c, 0x18, 0x14),
            ],
        ),
    );
    let mut collars = BezPath::new();
    let mut y = 52.0;
    while y < r.y1 - 20.0 {
        collars.extend(Rect::new(r.x0, y, r.x1, y + 7.0).path_elements(0.1));
        y += 76.0;
    }
    c.fill_with(collars, rgb(0xa8, 0x2c, 0x1c));
}

/// Dark plate with rivet rows, and a pair of hoses snaking through the empty lower right.
fn oiled_steel(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut rivets = BezPath::new();
    let mut x = r.x0 + 96.0;
    while x < r.x1 - 8.0 {
        for y in [r.y0 + 2.6, r.y1 - 3.0] {
            rivets.move_to(pt(x, y));
            rivets.line_to(pt(x + 0.1, y));
        }
        x += 24.0;
    }
    c.stroke(
        &rivets.into(),
        &round_stroke(3.0),
        &solid(with_alpha(STENCIL, 0.22)),
    );
    if r.height() < 150.0 {
        return;
    }
    let foot = r.y1;
    for (lift, wide) in [(0.0, 11.0), (20.0, 8.0)] {
        let mut hose = BezPath::new();
        hose.move_to(pt(486.0 + lift * 2.0, foot + 10.0));
        hose.curve_to(
            pt(520.0 + lift, foot - 72.0 - lift),
            pt(640.0, foot - 4.0 - lift),
            pt(r.x1 + 8.0, foot - 46.0 - lift),
        );
        let hose: crate::canvas::Geom = hose.into();
        c.stroke(&hose, &round_stroke(wide), &solid(rgb(0x04, 0x02, 0x01)));
        c.stroke(
            &hose,
            &round_stroke(wide * 0.55),
            &solid(rgb(0x4a, 0x3c, 0x2c)),
        );
        c.stroke(&hose, &round_stroke(1.2), &solid(with_alpha(STENCIL, 0.3)));
    }
    // Brass couplings where the hoses meet the wall.
    for (y, h) in [(foot - 52.0, 14.0), (foot - 70.0, 11.0)] {
        let nut = Rect::new(r.x1 - 18.0, y, r.x1, y + h);
        c.fill_with(
            nut,
            vgrad(nut.y0, nut.y1, rgb(0xf0, 0xcc, 0x78), rgb(0x6c, 0x4c, 0x14)),
        );
    }
}

/// A press: two rams closing on a red billet.
fn press(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let (y0, y1) = (area.y0, area.y1);
    let mid = area.center().y;
    let steel = across(
        area.x0,
        area.x1,
        [
            rgb(0x34, 0x30, 0x2a),
            rgb(0xe4, 0xe0, 0xd8),
            rgb(0x2c, 0x28, 0x22),
        ],
    );
    // The uprights of the frame.
    for x in [area.x0 + 5.0, area.x1 - 11.0] {
        c.fill_with(Rect::new(x, y0, x + 6.0, y1), rgb(0x5c, 0x4a, 0x34));
    }
    // Cylinders, rods and jaws, from above and from below.
    for (from, way) in [(y0, 1.0), (y1, -1.0)] {
        let y = |d: f64| from + way * d;
        let cylinder = Rect::new(
            cx - 18.0,
            y(0.0).min(y(14.0)),
            cx + 18.0,
            y(0.0).max(y(14.0)),
        );
        c.fill_with(RoundedRect::from_rect(cylinder, 3.0), steel.clone());
        let rod = Rect::new(
            cx - 7.0,
            y(14.0).min(y(24.0)),
            cx + 7.0,
            y(14.0).max(y(24.0)),
        );
        c.fill_with(rod, steel.clone());
        let jaw = Rect::new(
            cx - 27.0,
            y(24.0).min(y(31.0)),
            cx + 27.0,
            y(24.0).max(y(31.0)),
        );
        c.fill_with(jaw, rgb(0x8c, 0x82, 0x70));
    }
    // The billet, bulging under the load.
    let half = (area.height() / 2.0 - 31.0).max(3.0);
    let mut billet = BezPath::new();
    billet.move_to(pt(cx - 19.0, mid - half));
    billet.line_to(pt(cx + 19.0, mid - half));
    billet.quad_to(pt(cx + 33.0, mid), pt(cx + 19.0, mid + half));
    billet.line_to(pt(cx - 19.0, mid + half));
    billet.quad_to(pt(cx - 33.0, mid), pt(cx - 19.0, mid - half));
    billet.close_path();
    c.fill_with(
        billet,
        vgrad(
            mid - half,
            mid + half,
            rgb(0xff, 0x8c, 0x5c),
            rgb(0xa8, 0x1c, 0x10),
        ),
    );
}

/// A valve handwheel: a red rim on three steel spokes that turn with the value.
fn handwheel(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.6),
        &solid(with_alpha(STENCIL, 0.25)),
    );
    if let Some(arc) = value_arc(at, 17.6, n, bipolar) {
        c.stroke(
            &arc.into(),
            &Stroke::new(2.4),
            &solid(rgb(0xff, 0xb0, 0x40)),
        );
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 3.0), 13.6),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(Circle::new(at, 12.0), rgb(0x1a, 0x14, 0x0e));
    let mut spokes = BezPath::new();
    for k in 1..3 {
        let a = KNOB_START + n * KNOB_SWEEP + f64::from(k) * std::f64::consts::TAU / 3.0;
        spokes.move_to(at);
        spokes.line_to(at + Vec2::new(a.cos(), a.sin()) * 11.0);
    }
    c.stroke(
        &spokes.into(),
        &Stroke::new(2.6),
        &solid(rgb(0x9c, 0x92, 0x84)),
    );
    c.stroke_with(Circle::new(at, 12.0), 3.6, accent);
    c.stroke(
        &arc_path(at, 12.6, 1.1 * std::f64::consts::PI, 1.5).into(),
        &round_stroke(1.0),
        &solid(with_alpha(Color::WHITE, 0.4)),
    );
    c.stroke(
        &Line::new(at, on(at, 11.6, n)).into(),
        &round_stroke(3.0),
        &solid(Color::WHITE),
    );
    c.fill_with(
        Circle::new(at, 3.6),
        vgrad(
            at.y - 3.6,
            at.y + 3.6,
            rgb(0xf0, 0xec, 0xe4),
            rgb(0x60, 0x58, 0x4c),
        ),
    );
}

/// A machined steel block with a red seat.
fn valve_block(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 2.0), 2.0),
        rgb(0x9c, 0x24, 0x16),
    );
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 1.0, rgb(0x8c, 0x7c, 0x64));
}

/// A heavy steel flange with bolts.
fn bolted_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.8), 3.0),
        3.0,
        vgrad(r.y0, r.y1, rgb(0xb8, 0xac, 0x98), rgb(0x4c, 0x40, 0x30)),
    );
    if r.height() > 40.0 {
        let mut bolts = BezPath::new();
        for x in [r.x0 + 1.0, r.x1 - 1.0] {
            for y in [r.y0 + 1.0, r.y1 - 1.0] {
                bolts.extend(Circle::new(pt(x, y), 2.6).path_elements(0.1));
            }
        }
        c.fill_with(bolts, rgb(0xe4, 0xdc, 0xcc));
    }
}

// ---- Origami ----

/// Paper white.
const PAPER: Color = rgb(0xf6, 0xf4, 0xee);
/// The indigo of the paper's printed side.
const INDIGO: Color = rgb(0x22, 0x28, 0x6e);

/// Folded planes in indigo and white: faceted paper knobs, a crane under the name and a paper
/// dart crossing the foot of the panel.
fn origami() -> Look {
    let top = rgb(0x31, 0x37, 0x8a);
    let mut t = skin_base(
        top,
        rgb(0x1a, 0x1e, 0x5a),
        rgb(0xfb, 0xfa, 0xf6),
        rgb(0xe4, 0xe4, 0xf6),
        rgb(0x14, 0x16, 0x48),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.section_line = PAPER.with_alpha(0.8);
    t.screw_light = PAPER;
    t.screw_dark = rgb(0x8c, 0x90, 0xc0);
    t.lcd = PAPER;
    t.button = PAPER;
    t.led_off = rgb(0xb4, 0xb6, 0xd4);
    t.on_accent = INDIGO;
    let mut style = PanelStyle {
        ears: Ears::Custom(pleats),
        surface: Surface::Custom(creases),
        picture: Some(crane),
        knobs: Knobs::Custom(paper_knob),
        lettering: Lettering::Custom {
            caption: PAPER,
            name: folded_name,
            section: ribbon_title,
        },
        button: Some(paper_tab),
        windows: Windows::Custom(paper_frame),
        lcd_text: INDIGO,
        lcd_muted: rgb(0x50, 0x54, 0x84),
        button_text: INDIGO,
        ..gear_style()
    };
    style.display.series = [
        INDIGO,
        rgb(0xa8, 0x24, 0x2c),
        rgb(0x14, 0x60, 0x40),
        rgb(0x6c, 0x1c, 0x7c),
        rgb(0x8c, 0x3c, 0x0c),
        rgb(0x5c, 0x46, 0x00),
    ];
    style.display.rule = style.lcd_muted.with_alpha(0.4);
    Look::new(t, rgb(0xf4, 0xf4, 0xff), style)
}

fn folded_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x0c, 0x0e, 0x34));
}

/// A title over a narrow strip of paper with a turned-up end.
fn ribbon_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, PAPER);
    let y = s.rect.y0 + 10.0;
    let x1 = s.rect.x1;
    c.fill_with(
        Rect::new(s.rect.x0, y - 0.6, x1 - 7.0, y + 1.0),
        with_alpha(PAPER, 0.85),
    );
    c.fill_with(
        polygon(&[
            pt(x1 - 7.0, y - 0.6),
            pt(x1, y - 5.0),
            pt(x1 - 3.0, y + 1.0),
        ]),
        PAPER,
    );
}

/// An accordion fold of white paper.
fn pleats(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, rgb(0xd8, 0xd8, 0xe8));
    let (mut lit, mut shade) = (BezPath::new(), BezPath::new());
    let mut y = r.y0;
    let (a, b) = if left { (r.x0, r.x1) } else { (r.x1, r.x0) };
    while y < r.y1 {
        lit.extend(polygon(&[pt(a, y), pt(b, y + 10.0), pt(a, y + 19.0)]));
        shade.extend(polygon(&[
            pt(a, y + 19.0),
            pt(b, y + 10.0),
            pt(b, y + 29.0),
            pt(a, y + 38.0),
        ]));
        y += 38.0;
    }
    c.fill_with(lit, PAPER);
    c.fill_with(shade, rgb(0x9c, 0x9e, 0xc4));
}

/// Broad faint facets left by folding, and a paper dart in the empty lower right.
fn creases(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let (mut lit, mut dim) = (BezPath::new(), BezPath::new());
    let mut x = r.x0 + 30.0;
    let mut i = 0u32;
    while x < r.x1 {
        let p = polygon(&[pt(x, r.y0), pt(x + 130.0, r.y0), pt(x + 40.0, r.y1)]);
        if i.is_multiple_of(2) {
            lit.extend(p);
        } else {
            dim.extend(p);
        }
        x += 130.0;
        i += 1;
    }
    c.push_clip(&r.into());
    c.fill_with(lit, with_alpha(Color::WHITE, 0.035));
    c.fill_with(dim, with_alpha(Color::BLACK, 0.1));
    c.pop_clip();
    if h < 150.0 {
        return;
    }
    // The dart and the fold line of its flight.
    let mut trail = BezPath::new();
    trail.move_to(pt(496.0, h - 14.0));
    trail.curve_to(pt(560.0, h - 2.0), pt(600.0, h - 54.0), pt(644.0, h - 40.0));
    c.stroke(
        &trail.into(),
        &Stroke::new(1.0).with_dashes(0.0, [5.0, 4.0]),
        &solid(with_alpha(PAPER, 0.6)),
    );
    let nose = pt(734.0, h - 66.0);
    let tail = pt(650.0, h - 56.0);
    let keel = pt(668.0, h - 34.0);
    let low = pt(686.0, h - 16.0);
    c.fill_with(polygon(&[nose, tail, keel]), PAPER);
    c.fill_with(polygon(&[nose, keel, low]), rgb(0xb8, 0xbc, 0xe4));
    c.fill_with(
        polygon(&[nose, keel, pt(676.0, h - 38.0)]),
        rgb(0x78, 0x7c, 0xb4),
    );
}

/// A folded paper crane.
fn crane(c: &mut DisplayList, _: &Theme, area: Rect) {
    let k = (area.width() / 80.0).min(area.height() / 78.0);
    let o = area.center();
    let p = |x: f64, y: f64| o + Vec2::new(x, y) * k;
    let shade = rgb(0xb4, 0xb8, 0xe2);
    let deep = rgb(0x7c, 0x80, 0xb8);
    // Far wing, neck, tail, near wing and body, back to front.
    c.fill_with(polygon(&[p(-4.0, 6.0), p(2.0, -36.0), p(14.0, 4.0)]), deep);
    c.fill_with(
        polygon(&[p(-10.0, 12.0), p(-30.0, -18.0), p(-2.0, 6.0)]),
        shade,
    );
    c.fill_with(
        polygon(&[p(-30.0, -18.0), p(-39.0, -9.0), p(-26.0, -11.0)]),
        PAPER,
    );
    c.fill_with(
        polygon(&[p(10.0, 6.0), p(38.0, -20.0), p(20.0, 14.0)]),
        shade,
    );
    c.fill_with(
        polygon(&[p(-12.0, 10.0), p(30.0, -28.0), p(16.0, 14.0)]),
        PAPER,
    );
    c.fill_with(
        polygon(&[p(-12.0, 10.0), p(16.0, 14.0), p(2.0, 26.0)]),
        shade,
    );
    c.fill_with(polygon(&[p(2.0, 26.0), p(16.0, 14.0), p(20.0, 14.0)]), deep);
    let mut fold = BezPath::new();
    fold.move_to(p(-12.0, 10.0));
    fold.line_to(p(30.0, -28.0));
    fold.move_to(p(2.0, 26.0));
    fold.line_to(p(4.0, 9.0));
    c.stroke(
        &fold.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(INDIGO, 0.6)),
    );
    c.stroke(
        &Line::new(p(-22.0, 36.0), p(26.0, 36.0)).into(),
        &round_stroke(2.0),
        &solid(with_alpha(Color::BLACK, 0.3)),
    );
}

/// An octagon of folded paper, each facet catching the light differently; a dark crease points.
fn paper_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let corner = |i: u32, r: f64| {
        let a = (f64::from(i) + 0.5) * std::f64::consts::FRAC_PI_4;
        at + Vec2::new(a.cos(), a.sin()) * r
    };
    c.stroke(
        &arc_path(at, 17.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(PAPER, 0.3)),
    );
    if let Some(arc) = value_arc(at, 17.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    let octagon: Vec<Point> = (0..8).map(|i| corner(i, 14.0)).collect();
    let drop: Vec<Point> = octagon.iter().map(|p| *p + Vec2::new(1.4, 2.8)).collect();
    c.fill_with(polygon(&drop), with_alpha(Color::BLACK, 0.4));
    c.fill_with(polygon(&octagon), PAPER);
    let (mut mid, mut deep) = (BezPath::new(), BezPath::new());
    for i in [0u32, 2, 7] {
        mid.extend(polygon(&[at, corner(i, 14.0), corner(i + 1, 14.0)]));
    }
    deep.extend(polygon(&[at, corner(1, 14.0), corner(2, 14.0)]));
    c.fill_with(mid, rgb(0xc4, 0xc6, 0xe8));
    c.fill_with(deep, rgb(0x9c, 0xa0, 0xd0));
    c.stroke(
        &Line::new(at, on(at, 12.4, n)).into(),
        &round_stroke(2.6),
        &solid(INDIGO),
    );
}

/// A tab of paper with a turned corner.
fn paper_tab(c: &mut DisplayList, t: &Theme, r: Rect) {
    let cut = (r.height() * 0.4).min(7.0);
    c.fill_with(r + Vec2::new(1.2, 2.0), with_alpha(Color::BLACK, 0.4));
    c.fill_with(
        polygon(&[
            pt(r.x0, r.y0),
            pt(r.x1 - cut, r.y0),
            pt(r.x1, r.y0 + cut),
            pt(r.x1, r.y1),
            pt(r.x0, r.y1),
        ]),
        t.button,
    );
    c.fill_with(
        polygon(&[
            pt(r.x1 - cut, r.y0),
            pt(r.x1 - cut, r.y0 + cut),
            pt(r.x1, r.y0 + cut),
        ]),
        rgb(0x9c, 0xa0, 0xd0),
    );
}

/// A white mount with a folded corner over the lower right.
fn paper_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r.inset(1.2), 2.4, PAPER);
    if r.height() > 40.0 {
        c.fill_with(
            polygon(&[
                pt(r.x0 - 3.0, r.y0 - 3.0),
                pt(r.x0 + 9.0, r.y0 - 3.0),
                pt(r.x0 - 3.0, r.y0 + 9.0),
            ]),
            rgb(0x9c, 0xa0, 0xd0),
        );
    }
}
