//! The skins of the Bass Amp: Hardware, Subway and Redwood.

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
pub(crate) const TYPE: &str = "atomik.bass-amp";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Subway => Some(subway()),
        SkinId::Redwood => Some(redwood()),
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

/// Silver piping.
const SILVER: Color = rgb(0xd8, 0xdc, 0xe0);

/// Black grained covering with silver piping, a woven grille at the end and silver-topped knobs.
fn hardware() -> Look {
    let top = rgb(0x22, 0x22, 0x23);
    let mut t = skin_base(
        top,
        rgb(0x14, 0x14, 0x15),
        rgb(0xf2, 0xf2, 0xf4),
        rgb(0xd8, 0xda, 0xde),
        rgb(0x0a, 0x0a, 0x0b),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.section_line = SILVER;
    t.lcd = rgb(0x08, 0x08, 0x09);
    t.button = rgb(0x0c, 0x0c, 0x0d);
    t.led_off = rgb(0x6a, 0x30, 0x2a);
    let style = PanelStyle {
        ears: Ears::Custom(corner_ear),
        surface: Surface::Custom(covering),
        knobs: Knobs::Custom(silver_top),
        lettering: Lettering::Custom {
            caption: SILVER,
            name: silver_name,
            section: piped_title,
        },
        button: Some(rocker),
        lcd_text: rgb(0xe8, 0xec, 0xf0),
        lcd_muted: rgb(0xa8, 0xac, 0xb4),
        button_text: rgb(0xf2, 0xf2, 0xf4),
        ..gear_style()
    };
    Look::new(t, rgb(0xff, 0x8c, 0x28), style)
}

fn silver_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x00, 0x00, 0x00));
}

fn piped_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, SILVER);
    let y = s.rect.y0 + 10.4;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 2.2, SILVER);
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 0.5), pt(s.rect.x1, y + 0.5)),
        0.6,
        rgb(0x6c, 0x70, 0x76),
    );
}

/// Black ends with metal corner protectors.
fn corner_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let (a, b) = if left { (r.x0, r.x1) } else { (r.x1, r.x0) };
    let steel = vgrad(r.y0, r.y1, rgb(0xe8, 0xec, 0xf0), rgb(0x6c, 0x70, 0x78));
    let mut corners = BezPath::new();
    corners.extend(polygon(&[
        pt(a, r.y0),
        pt(b, r.y0),
        pt(b, r.y0 + 8.0),
        pt(a, r.y0 + 20.0),
    ]));
    corners.extend(polygon(&[
        pt(a, r.y1),
        pt(b, r.y1),
        pt(b, r.y1 - 8.0),
        pt(a, r.y1 - 20.0),
    ]));
    c.fill_with(corners, steel);
}

/// The pebbled grain, the piping and the grille.
fn covering(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut lit, mut dim) = (BezPath::new(), BezPath::new());
    for (i, at) in crate::skin_paint::scatter(r, (r.area() / 34.0) as u32, 29)
        .into_iter()
        .enumerate()
    {
        let p = if i.is_multiple_of(2) {
            &mut lit
        } else {
            &mut dim
        };
        p.move_to(at);
        p.line_to(at + Vec2::new(1.4, 0.8));
    }
    c.stroke(
        &lit.into(),
        &round_stroke(1.6),
        &solid(with_alpha(Color::WHITE, 0.08)),
    );
    c.stroke(
        &dim.into(),
        &round_stroke(2.0),
        &solid(with_alpha(Color::BLACK, 0.5)),
    );
    let h = r.height();
    let cloth = Rect::new(692.0, r.y0 + 5.0, r.x1 - 5.0, h - 5.0);
    c.fill_with(cloth, rgb(0x46, 0x48, 0x4e));
    c.push_clip(&cloth.into());
    let (mut warp, mut weft) = (BezPath::new(), BezPath::new());
    let mut d = cloth.x0 - cloth.height();
    while d < cloth.x1 {
        warp.move_to(pt(d, cloth.y0));
        warp.line_to(pt(d + cloth.height(), cloth.y1));
        weft.move_to(pt(d + cloth.height(), cloth.y0));
        weft.line_to(pt(d, cloth.y1));
        d += 6.0;
    }
    c.stroke(
        &warp.into(),
        &Stroke::new(2.0),
        &solid(rgb(0x08, 0x08, 0x09)),
    );
    c.stroke(
        &weft.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(SILVER, 0.55)),
    );
    c.pop_clip();
    c.stroke_with(RoundedRect::from_rect(cloth, 4.0), 2.4, SILVER);
    // The piping round the cabinet.
    c.stroke_with(
        RoundedRect::new(r.x0 + 2.0, r.y0 + 1.8, r.x1 - 1.8, h - 2.0, 4.0),
        1.3,
        SILVER,
    );
}

/// A black amplifier knob with a spun silver top.
fn silver_top(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let p = on(at, 18.4, f64::from(i) / 10.0);
        ticks.move_to(p);
        ticks.line_to(p + Vec2::new(0.1, 0.0));
    }
    c.stroke(&ticks.into(), &round_stroke(1.5), &solid(SILVER));
    if let Some(arc) = value_arc(at, 15.8, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.8), 14.0),
        with_alpha(Color::BLACK, 0.55),
    );
    c.fill_with(
        Circle::new(at, 14.0),
        vgrad(
            at.y - 14.0,
            at.y + 14.0,
            rgb(0x48, 0x48, 0x4c),
            rgb(0x04, 0x04, 0x05),
        ),
    );
    c.stroke_with(Circle::new(at, 14.0), 0.8, with_alpha(Color::WHITE, 0.25));
    c.fill_with(
        Circle::new(at, 8.6),
        across(
            at.x - 8.6,
            at.x + 8.6,
            [
                rgb(0x7c, 0x80, 0x88),
                rgb(0xfa, 0xfc, 0xff),
                rgb(0x8c, 0x90, 0x98),
            ],
        ),
    );
    c.stroke(
        &Line::new(on(at, 9.6, n), on(at, 13.4, n)).into(),
        &round_stroke(2.6),
        &solid(Color::WHITE),
    );
    c.stroke(
        &Line::new(at, on(at, 8.0, n)).into(),
        &round_stroke(1.6),
        &solid(rgb(0x14, 0x14, 0x16)),
    );
}

fn rocker(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.2, SILVER);
}

// ---- Subway ----

/// The deep blue of the station band.
const DEEP: Color = rgb(0x0e, 0x24, 0x6c);
/// White glaze.
const GLAZE: Color = rgb(0xfa, 0xf8, 0xf2);

/// A tiled station wall: white tiles, a deep blue band over the controls and a mosaic panel.
fn subway() -> Look {
    let top = rgb(0xf6, 0xf4, 0xee);
    let mut t = skin_base(
        top,
        rgb(0xe4, 0xe2, 0xda),
        DEEP,
        rgb(0x0a, 0x14, 0x34),
        DEEP,
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = GLAZE;
    t.screw_dark = rgb(0x5c, 0x64, 0x84);
    t.lcd = rgb(0x08, 0x12, 0x38);
    t.button = DEEP;
    t.led_off = rgb(0x4c, 0x60, 0xa8);
    let style = PanelStyle {
        ears: Ears::Custom(column_ear),
        surface: Surface::Custom(tiles),
        knobs: Knobs::Custom(enamel_knob),
        lettering: Lettering::Custom {
            caption: DEEP,
            name: sign_name,
            section: band_title,
        },
        button: Some(tile_key),
        lcd_text: rgb(0xf4, 0xf6, 0xff),
        lcd_muted: rgb(0x98, 0xac, 0xe4),
        button_text: GLAZE,
        ..gear_style()
    };
    Look::new(t, DEEP, style)
}

fn sign_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// The title written in white in the blue band.
fn band_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    c.fill_with(
        Rect::new(
            s.rect.x0 - 4.0,
            s.rect.y0 - 3.0,
            s.rect.x1 + 4.0,
            s.rect.y0 + 10.5,
        ),
        DEEP,
    );
    title(c, t, s, GLAZE);
}

/// A riveted steel column painted blue.
fn column_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [rgb(0x1c, 0x38, 0x8c), DEEP, rgb(0x06, 0x10, 0x38)],
        ),
    );
    let mut rivets = BezPath::new();
    let mut y = r.y0 + 7.0;
    while y < r.y1 {
        for x in [r.x0 + 2.6, r.x1 - 2.6] {
            rivets.move_to(pt(x, y));
            rivets.line_to(pt(x + 0.1, y));
        }
        y += 10.0;
    }
    c.stroke(
        &rivets.into(),
        &round_stroke(2.4),
        &solid(with_alpha(GLAZE, 0.6)),
    );
}

/// Glazed tiles in running bond, the blue band along the top and a small-tile panel at the end.
fn tiles(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let (mut joint, mut gloss) = (BezPath::new(), BezPath::new());
    let (w, t) = (34.0, 15.0);
    let mut y = r.y0 + 14.0;
    let mut row = 0u32;
    while y < h {
        joint.move_to(pt(r.x0, y));
        joint.line_to(pt(r.x1, y));
        let mut x = r.x0 + if row.is_multiple_of(2) { 0.0 } else { w / 2.0 };
        while x < r.x1 {
            joint.move_to(pt(x, y));
            joint.line_to(pt(x, (y + t).min(h)));
            gloss.move_to(pt(x + 3.0, y + 3.0));
            gloss.line_to(pt(x + 7.0, y + 3.0));
            x += w;
        }
        y += t;
        row += 1;
    }
    c.stroke(
        &joint.into(),
        &Stroke::new(1.4),
        &solid(rgb(0xd2, 0xce, 0xc2)),
    );
    c.stroke(&gloss.into(), &round_stroke(1.6), &solid(Color::WHITE));
    // The band, right of the name; on a folded strip a line along the foot.
    if h < 50.0 {
        c.fill_with(Rect::new(r.x0, h - 5.0, r.x1, h), DEEP);
    } else {
        c.fill_with(Rect::new(104.0, r.y0, r.x1, 14.0), DEEP);
    }
    // A mosaic diamond in small tiles.
    let size = 6.4;
    let (cx, cy) = (
        718.0,
        if h < 50.0 {
            h / 2.0 - 2.0
        } else {
            h / 2.0 + 7.0
        },
    );
    let reach = if h < 50.0 { 2 } else { 4 };
    let mut inks = [BezPath::new(), BezPath::new(), BezPath::new()];
    for i in -reach..=reach {
        for j in -reach..=reach {
            let d = i32::abs(i) + i32::abs(j);
            if d > reach {
                continue;
            }
            let at = pt(cx + f64::from(i) * size, cy + f64::from(j) * size);
            let tile = Rect::from_center_size(at, (size - 1.0, size - 1.0));
            let k = match reach - d {
                0 => 0,
                1 => 1,
                2 => 2,
                _ => 0,
            };
            inks[k].extend(tile.path_elements(0.1));
        }
    }
    let [outer, middle, core] = inks;
    c.fill_with(outer, DEEP);
    c.fill_with(middle, rgb(0xc8, 0x94, 0x2c));
    c.fill_with(core, rgb(0x2c, 0x74, 0x8c));
}

/// A white enamel ring round a domed blue cap.
fn enamel_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 3.0), 15.4),
        with_alpha(rgb(0x2c, 0x28, 0x18), 0.3),
    );
    c.fill_with(Circle::new(at, 15.4), Color::WHITE);
    c.stroke_with(Circle::new(at, 15.4), 1.0, rgb(0x8c, 0x90, 0xa4));
    c.stroke(
        &arc_path(at, 12.8, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(3.2),
        &solid(rgb(0xc8, 0xc8, 0xd4)),
    );
    if let Some(arc) = value_arc(at, 12.8, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(at, 9.8),
        vgrad(
            at.y - 9.8,
            at.y + 9.8,
            rgb(0x34, 0x54, 0xb4),
            rgb(0x08, 0x14, 0x44),
        ),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 9.0, n)).into(),
        &round_stroke(2.6),
        &solid(Color::WHITE),
    );
}

fn tile_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r.inset(1.6), rgb(0xbc, 0xb8, 0xac));
    c.fill_with(r, t.button);
}

// ---- Redwood ----

/// Cream of fresh sapwood.
const SAP: Color = rgb(0xff, 0xee, 0xd8);

/// Red heartwood with its long grain, ridged bark at the ends, a cut log face and turned knobs.
fn redwood() -> Look {
    let top = rgb(0x8a, 0x36, 0x1e);
    let mut t = skin_base(
        top,
        rgb(0x5c, 0x20, 0x12),
        SAP,
        rgb(0xfc, 0xdc, 0xc4),
        rgb(0x2a, 0x12, 0x08),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.warning = rgb(0xff, 0xe0, 0x84);
    t.screw_light = rgb(0xe8, 0xc0, 0x98);
    t.screw_dark = rgb(0x64, 0x34, 0x1c);
    t.lcd = rgb(0x1e, 0x0a, 0x04);
    t.button = rgb(0x34, 0x14, 0x08);
    t.led_off = rgb(0x84, 0x3c, 0x20);
    t.on_accent = rgb(0x2c, 0x10, 0x04);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(bark_ear),
        surface: Surface::Custom(heartwood),
        knobs: Knobs::Custom(ringed_knob),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xd0, 0x94),
            name: carved_name,
            section: grain_title,
        },
        button: Some(bark_key),
        lcd_text: rgb(0xff, 0xc8, 0x84),
        lcd_muted: rgb(0xd0, 0x9c, 0x78),
        button_text: SAP,
        ..gear_style()
    };
    Look::new(t, rgb(0xff, 0xcc, 0x80), style)
}

fn carved_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x2c, 0x0c, 0x02));
}

/// A title over a line of pale grain.
fn grain_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, SAP);
    let y = s.rect.y0 + 10.2;
    let (x0, x1) = (s.rect.x0, s.rect.x1);
    let mut grain = BezPath::new();
    grain.move_to(pt(x0, y));
    grain.curve_to(
        pt(x0 + (x1 - x0) * 0.3, y - 2.0),
        pt(x0 + (x1 - x0) * 0.6, y + 2.0),
        pt(x1, y),
    );
    c.stroke(
        &grain.into(),
        &round_stroke(1.6),
        &solid(rgb(0xf0, 0xb4, 0x80)),
    );
}

/// Thick furrowed bark.
fn bark_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, rgb(0x5c, 0x2c, 0x18));
    let (mut furrow, mut ridge) = (BezPath::new(), BezPath::new());
    for (i, dx) in [3.0, 8.0, 13.0].into_iter().enumerate() {
        let mut y = r.y0 - 10.0 * i as f64;
        let mut k = i;
        while y < r.y1 {
            let x = r.x0 + dx + if k.is_multiple_of(2) { 1.6 } else { -1.6 };
            furrow.move_to(pt(x, y));
            furrow.quad_to(pt(x + (r.x0 + dx - x) * 2.0, y + 9.0), pt(x, y + 20.0));
            ridge.move_to(pt(x + 2.4, y + 3.0));
            ridge.line_to(pt(x + 2.4, y + 15.0));
            y += 24.0;
            k += 1;
        }
    }
    c.stroke(
        &furrow.into(),
        &round_stroke(2.4),
        &solid(rgb(0x1e, 0x0a, 0x04)),
    );
    c.stroke(
        &ridge.into(),
        &round_stroke(1.2),
        &solid(rgb(0x94, 0x54, 0x34)),
    );
}

/// Long grain down the plank and the sawn face of a log at the end.
fn heartwood(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let (mut dark, mut pale) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 3.0;
    let mut i = 0u32;
    while y < h {
        let sway = 2.0 + f64::from(i % 4);
        let p = if i.is_multiple_of(3) {
            &mut pale
        } else {
            &mut dark
        };
        p.move_to(pt(r.x0, y));
        p.curve_to(pt(220.0, y - sway), pt(430.0, y + sway), pt(r.x1, y - 1.0));
        y += 4.6;
        i += 1;
    }
    c.stroke(
        &dark.into(),
        &Stroke::new(1.3),
        &solid(with_alpha(rgb(0x24, 0x08, 0x02), 0.3)),
    );
    c.stroke(
        &pale.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(rgb(0xff, 0xa8, 0x70), 0.16)),
    );
    c.push_clip(&r.into());
    let at = pt(734.0, h / 2.0);
    let big = (h * 0.66).min(48.0);
    let ring = |radius: f64, seed: u64| crate::skin_paint::contour(at, radius, 0.035, seed);
    c.fill_with(ring(big + 4.0, 9), rgb(0x2a, 0x0e, 0x04));
    c.fill_with(ring(big, 9), rgb(0xe8, 0xac, 0x74));
    c.fill_with(ring(big * 0.78, 9), rgb(0xb8, 0x50, 0x2c));
    let mut rings = BezPath::new();
    for k in 1..=6u32 {
        rings.extend(
            ring(big * 0.12 * f64::from(k), 9)
                .elements()
                .iter()
                .copied(),
        );
    }
    c.stroke(
        &rings.into(),
        &Stroke::new(1.0),
        &solid(rgb(0x6c, 0x22, 0x10)),
    );
    let mut check = BezPath::new();
    check.move_to(at);
    check.line_to(at + Vec2::new(-big * 0.8, big * 0.3));
    c.stroke(
        &check.into(),
        &round_stroke(1.4),
        &solid(rgb(0x3c, 0x10, 0x06)),
    );
    c.pop_clip();
}

/// A knob turned across the grain: its rings and a pale pointer.
fn ringed_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.2),
        &solid(with_alpha(SAP, 0.3)),
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.0), 14.4),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 14.4),
        vgrad(
            at.y - 14.4,
            at.y + 14.4,
            rgb(0x5c, 0x2c, 0x18),
            rgb(0x1c, 0x08, 0x02),
        ),
    );
    c.fill_with(
        Circle::new(at, 11.4),
        vgrad(
            at.y - 11.4,
            at.y + 11.4,
            rgb(0xfc, 0xcc, 0x94),
            rgb(0xc8, 0x7c, 0x48),
        ),
    );
    let off = at + Vec2::new(1.0, 0.8);
    for radius in [8.0, 5.0, 2.2] {
        c.stroke_with(Circle::new(off, radius), 0.8, rgb(0x94, 0x48, 0x24));
    }
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 11.0, n)).into(),
        &round_stroke(2.8),
        &solid(rgb(0x2a, 0x0c, 0x02)),
    );
}

fn bark_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 5.0), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.4), 4.0),
        1.0,
        rgb(0xc8, 0x7c, 0x48),
    );
}
