//! The skins of the Gate: Hardware, Castle and Shoji.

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
pub(crate) const TYPE: &str = "atomik.gate";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Castle => Some(castle()),
        SkinId::Shoji => Some(shoji()),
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

/// The one stripe.
const STRIPE: Color = rgb(0xd8, 0x22, 0x26);
/// The printing on the charcoal.
const CHALK: Color = rgb(0xee, 0xec, 0xe8);

/// Matte charcoal with one red stripe, slotted vents and knurled black knobs.
fn hardware() -> Look {
    let top = rgb(0x36, 0x36, 0x39);
    let mut t = skin_base(
        top,
        rgb(0x20, 0x20, 0x23),
        CHALK,
        rgb(0xd4, 0xd2, 0xce),
        rgb(0x0e, 0x0e, 0x10),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.section_line = STRIPE.with_alpha(0.9);
    t.lcd = rgb(0x10, 0x0a, 0x0a);
    t.button = rgb(0x12, 0x12, 0x14);
    let style = PanelStyle {
        ears: Ears::Custom(anodised_ear),
        surface: Surface::Custom(red_stripe),
        knobs: Knobs::Custom(knurled_knob),
        button: Some(red_foot_key),
        lcd_text: rgb(0xff, 0x6c, 0x64),
        lcd_muted: rgb(0xc8, 0x90, 0x8c),
        button_text: CHALK,
        ..gear_style()
    };
    Look::new(t, rgb(0xff, 0x84, 0x7c), style)
}

/// Black anodised metal with a slot.
fn anodised_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let x = if left { r.x1 - 1.5 } else { r.x0 + 1.5 };
    c.stroke_with(
        Line::new(pt(x, 0.0), pt(x, r.y1)),
        1.0,
        with_alpha(Color::WHITE, 0.2),
    );
}

/// The stripe, two thin fellows of it left unpainted, and vent slots cut towards the end.
fn red_stripe(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.push_clip(&r.into());
    let h = r.height();
    let lean = h * 0.45;
    let band = |x: f64, w: f64| {
        polygon(&[
            pt(x + lean, r.y0),
            pt(x + lean + w, r.y0),
            pt(x + w, h),
            pt(x, h),
        ])
    };
    c.fill_with(band(536.0, 30.0), STRIPE);
    c.fill_with(band(569.0, 3.0), with_alpha(CHALK, 0.5));
    let (mut cut, mut lip) = (BezPath::new(), BezPath::new());
    let rows = if h < 60.0 { 3u32 } else { 6 };
    let pitch = (h - 14.0) / f64::from(rows - 1);
    for i in 0..rows {
        let y = 7.0 + pitch * f64::from(i);
        cut.move_to(pt(622.0, y));
        cut.line_to(pt(728.0, y));
        lip.move_to(pt(622.0, y + 2.6));
        lip.line_to(pt(728.0, y + 2.6));
    }
    c.stroke(
        &lip.into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::WHITE, 0.22)),
    );
    c.stroke(
        &cut.into(),
        &round_stroke(4.4),
        &solid(rgb(0x04, 0x04, 0x05)),
    );
    c.pop_clip();
}

/// A tall black knob with a knurled edge and a red line across the top.
fn knurled_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.8, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.2),
        &solid(with_alpha(CHALK, 0.3)),
    );
    if let Some(arc) = value_arc(at, 17.8, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.4), 14.6),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(Circle::new(at, 14.6), rgb(0x06, 0x06, 0x07));
    let mut knurl = BezPath::new();
    for i in 0..32u32 {
        let a = f64::from(i) * std::f64::consts::PI / 16.0;
        let d = Vec2::new(a.cos(), a.sin());
        knurl.move_to(at + d * 12.0);
        knurl.line_to(at + d * 14.4);
    }
    c.stroke(
        &knurl.into(),
        &Stroke::new(1.1),
        &solid(rgb(0x52, 0x52, 0x57)),
    );
    c.fill_with(
        Circle::new(at, 11.4),
        vgrad(
            at.y - 11.4,
            at.y + 11.4,
            rgb(0x3c, 0x3c, 0x41),
            rgb(0x12, 0x12, 0x14),
        ),
    );
    c.stroke(
        &Line::new(on(at, 1.0, n), on(at, 11.0, n)).into(),
        &round_stroke(2.8),
        &solid(CHALK),
    );
    c.fill_with(Circle::new(on(at, 7.6, n), 1.3), STRIPE);
}

fn red_foot_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(Rect::new(r.x0, r.y1 - 3.0, r.x1, r.y1 + 1.4), STRIPE);
    c.fill_with(Rect::new(r.x0, r.y0, r.x1, r.y1 - 1.4), t.button);
}

// ---- Castle ----

/// Torch flame.
const FLAME: Color = rgb(0xff, 0xbc, 0x50);

/// Dressed stone, an arched gatehouse with its portcullis, torches and iron-bound keys.
fn castle() -> Look {
    let top = rgb(0x5a, 0x54, 0x4c);
    let mut t = skin_base(
        top,
        rgb(0x36, 0x32, 0x2e),
        rgb(0xfc, 0xf6, 0xe8),
        rgb(0xee, 0xe6, 0xd4),
        rgb(0x24, 0x20, 0x1c),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.warning = rgb(0xff, 0xd8, 0x84);
    t.screw_light = rgb(0xa8, 0xa0, 0x94);
    t.screw_dark = rgb(0x34, 0x2e, 0x26);
    t.lcd = rgb(0x14, 0x0e, 0x08);
    t.button = rgb(0x3a, 0x22, 0x10);
    t.on_accent = rgb(0x1c, 0x14, 0x08);
    t.name_size = 17.0;
    let style = PanelStyle {
        ears: Ears::Custom(tower_ear),
        surface: Surface::Custom(gatehouse),
        knobs: Knobs::Custom(shield_boss),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xd8, 0x90),
            name: hewn_name,
            section: studded_title,
        },
        button: Some(oak_plank),
        lcd_text: FLAME,
        lcd_muted: rgb(0xc8, 0xb4, 0x94),
        button_text: rgb(0xfc, 0xf0, 0xd4),
        ..gear_style()
    };
    Look::new(t, rgb(0xff, 0xca, 0x70), style)
}

fn hewn_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x1a, 0x14, 0x0e));
}

fn studded_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, rgb(0xff, 0xd8, 0x90));
    let y = s.rect.y0 + 10.2;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        2.4,
        rgb(0x16, 0x12, 0x0e),
    );
    let mut studs = BezPath::new();
    let mut x = s.rect.x0 + 3.0;
    while x < s.rect.x1 {
        studs.extend(Circle::new(pt(x, y), 1.1).path_elements(0.2));
        x += 24.0;
    }
    c.fill_with(studs, rgb(0xc8, 0xbc, 0xa4));
}

/// The stonework of a round tower with its battlements.
fn tower_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [
                rgb(0x3a, 0x34, 0x2e),
                rgb(0x8c, 0x84, 0x76),
                rgb(0x2c, 0x28, 0x22),
            ],
        ),
    );
    let mut joints = BezPath::new();
    let mut y = r.y0 + 11.0;
    let mut i = 0u32;
    while y < r.y1 {
        joints.move_to(pt(r.x0, y));
        joints.line_to(pt(r.x1, y));
        let x = r.x0 + if i.is_multiple_of(2) { 5.0 } else { 11.0 };
        joints.move_to(pt(x, y));
        joints.line_to(pt(x, y + 11.0));
        y += 11.0;
        i += 1;
    }
    c.stroke(
        &joints.into(),
        &Stroke::new(1.0),
        &solid(rgb(0x1c, 0x18, 0x14)),
    );
}

/// Courses of stone over the whole wall, and the gate with its torches at the end.
fn gatehouse(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    let course = 19.0;
    let mut y = r.y0;
    let mut row = 0u32;
    while y < r.y1 {
        dark.move_to(pt(r.x0, y));
        dark.line_to(pt(r.x1, y));
        light.move_to(pt(r.x0, y + 1.2));
        light.line_to(pt(r.x1, y + 1.2));
        let mut x = r.x0 + if row.is_multiple_of(2) { 24.0 } else { 48.0 };
        while x < r.x1 {
            dark.move_to(pt(x, y));
            dark.line_to(pt(x, y + course));
            x += 48.0;
        }
        y += course;
        row += 1;
    }
    c.stroke(
        &dark.into(),
        &Stroke::new(1.2),
        &solid(with_alpha(Color::BLACK, 0.32)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.08)),
    );

    c.push_clip(&r.into());
    let mid = 646.0;
    let half = (h * 0.62).min(44.0);
    let spring = h * 0.5;
    let arch = |grow: f64| {
        let w = half + grow;
        let apex = 9.0_f64.min(h * 0.16) - grow;
        let mut p = BezPath::new();
        p.move_to(pt(mid - w, h));
        p.line_to(pt(mid - w, spring));
        p.curve_to(
            pt(mid - w, apex + 6.0),
            pt(mid - w * 0.5, apex),
            pt(mid, apex),
        );
        p.curve_to(
            pt(mid + w * 0.5, apex),
            pt(mid + w, apex + 6.0),
            pt(mid + w, spring),
        );
        p.line_to(pt(mid + w, h));
        p.close_path();
        p
    };
    c.fill_with(arch(7.0), rgb(0xa8, 0x9e, 0x8c));
    // The joints of the arch stones.
    let mut joints = BezPath::new();
    for i in 0..=8u32 {
        let a = std::f64::consts::PI * (1.0 + f64::from(i) / 8.0);
        let d = Vec2::new(a.cos(), a.sin() * 0.86);
        joints.move_to(pt(mid, spring) + d * (half - 1.0));
        joints.line_to(pt(mid, spring) + d * (half + 11.0));
    }
    c.stroke(
        &joints.into(),
        &Stroke::new(1.0),
        &solid(rgb(0x3a, 0x32, 0x28)),
    );
    let opening: crate::canvas::Geom = arch(0.0).into();
    c.fill(
        &opening,
        &vgrad(0.0, h, rgb(0x08, 0x05, 0x04), rgb(0x54, 0x28, 0x0c)),
    );
    c.push_clip(&opening);
    let mut grid = BezPath::new();
    let mut x = mid - half + 6.0;
    let gate_foot = h - 13.0;
    while x < mid + half {
        grid.move_to(pt(x, 0.0));
        grid.line_to(pt(x, gate_foot));
        x += 13.0;
    }
    let mut y = 16.0;
    while y < gate_foot - 4.0 {
        grid.move_to(pt(mid - half, y));
        grid.line_to(pt(mid + half, y));
        y += 13.0;
    }
    c.stroke(
        &grid.into(),
        &Stroke::new(2.8),
        &solid(rgb(0x8c, 0x86, 0x7c)),
    );
    let mut spikes = BezPath::new();
    let mut x = mid - half + 6.0;
    while x < mid + half {
        spikes.extend(polygon(&[
            pt(x - 3.0, gate_foot - 1.0),
            pt(x, gate_foot + 8.0),
            pt(x + 3.0, gate_foot - 1.0),
        ]));
        x += 13.0;
    }
    c.fill_with(spikes, rgb(0xb4, 0xac, 0x9c));
    c.pop_clip();
    // A torch on each side.
    let k = (h / 76.0).min(1.0);
    for x in [mid - half - 24.0, mid + half + 24.0] {
        let foot = pt(x, h * 0.5 + 18.0 * k);
        c.fill_with(
            Circle::new(foot - Vec2::new(0.0, 27.0 * k), 17.0 * k),
            with_alpha(FLAME, 0.2),
        );
        c.fill_with(
            polygon(&[
                foot + Vec2::new(-2.0, 0.0),
                foot + Vec2::new(-4.5, -18.0 * k),
                foot + Vec2::new(4.5, -18.0 * k),
                foot + Vec2::new(2.0, 0.0),
            ]),
            rgb(0x1a, 0x12, 0x0a),
        );
        let mut flame = BezPath::new();
        flame.move_to(foot + Vec2::new(-4.5, -20.0 * k));
        flame.quad_to(
            foot + Vec2::new(-7.0, -29.0 * k),
            foot + Vec2::new(1.0, -38.0 * k),
        );
        flame.quad_to(
            foot + Vec2::new(8.0, -26.0 * k),
            foot + Vec2::new(4.5, -20.0 * k),
        );
        flame.close_path();
        c.fill_with(flame, FLAME);
        c.fill_with(
            Circle::new(foot - Vec2::new(0.0, 23.0 * k), 2.6 * k),
            rgb(0xff, 0xf4, 0xc4),
        );
    }
    c.pop_clip();
}

/// A round iron shield with studs round its rim and a brass blade for a pointer.
fn shield_boss(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    if let Some(arc) = value_arc(at, 17.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 3.0), 14.8),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 14.8),
        vgrad(
            at.y - 14.8,
            at.y + 14.8,
            rgb(0x9c, 0x96, 0x8c),
            rgb(0x24, 0x20, 0x1c),
        ),
    );
    c.fill_with(Circle::new(at, 11.0), rgb(0x1c, 0x18, 0x16));
    let mut studs = BezPath::new();
    for i in 0..8u32 {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_4;
        studs.extend(Circle::new(at + Vec2::new(a.cos(), a.sin()) * 12.9, 1.3).path_elements(0.2));
    }
    c.fill_with(studs, rgb(0xe8, 0xe0, 0xd0));
    let a = KNOB_START + n * KNOB_SWEEP;
    let along = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-along.y, along.x);
    c.fill_with(
        polygon(&[at + side * 2.8, at + along * 12.0, at - side * 2.8]),
        rgb(0xff, 0xdc, 0x8c),
    );
    c.fill_with(Circle::new(at, 3.2), rgb(0xc8, 0xa0, 0x50));
}

/// An oak plank bound with iron at both ends.
fn oak_plank(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r, t.button);
    let strap = (r.width() * 0.08).clamp(1.5, 5.0);
    for x in [r.x0, r.x1 - strap] {
        c.fill_with(Rect::new(x, r.y0, x + strap, r.y1), rgb(0x14, 0x10, 0x0c));
    }
    c.stroke_with(r, 1.0, rgb(0x14, 0x10, 0x0c));
}

// ---- Shoji ----

/// The dark wood of the lattice.
const WOOD: Color = rgb(0x3c, 0x1e, 0x0e);
/// Sumi ink.
const SUMI: Color = rgb(0x1a, 0x10, 0x0a);
/// A red seal.
const SEAL: Color = rgb(0xb8, 0x2c, 0x1c);

/// Rice paper in a dark wooden lattice, with bamboo shadows behind it and turned wood knobs.
fn shoji() -> Look {
    let top = rgb(0xf6, 0xef, 0xdf);
    let mut t = skin_base(
        top,
        rgb(0xe8, 0xdc, 0xc0),
        SUMI,
        rgb(0x30, 0x1c, 0x10),
        WOOD,
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0x9c, 0x7c, 0x5c);
    t.screw_dark = rgb(0x24, 0x10, 0x06);
    t.lcd = rgb(0x24, 0x14, 0x0a);
    t.button = rgb(0x42, 0x22, 0x10);
    t.led_off = rgb(0x8c, 0x54, 0x34);
    let style = PanelStyle {
        ears: Ears::Custom(post_ear),
        surface: Surface::Custom(screen),
        knobs: Knobs::Custom(turned_knob),
        lettering: Lettering::Custom {
            caption: WOOD,
            name: brush_name,
            section: beam_title,
        },
        button: Some(lacquer_key),
        lcd_text: rgb(0xff, 0xe4, 0xbc),
        lcd_muted: rgb(0xc8, 0xa8, 0x84),
        button_text: rgb(0xfc, 0xf0, 0xdc),
        ..gear_style()
    };
    Look::new(t, SEAL, style)
}

fn brush_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

fn beam_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, SUMI);
    let y = s.rect.y0 + 10.4;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 3.0, WOOD);
}

/// A wooden post.
fn post_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(
        r,
        across(
            r.x0,
            r.x1,
            [
                rgb(0x5c, 0x32, 0x1a),
                rgb(0x42, 0x20, 0x0e),
                rgb(0x24, 0x10, 0x06),
            ],
        ),
    );
    let mut grain = BezPath::new();
    for dx in [4.0, 8.0, 12.0] {
        grain.move_to(pt(r.x0 + dx, r.y0));
        grain.curve_to(
            pt(r.x0 + dx + 2.0, r.y1 * 0.4),
            pt(r.x0 + dx - 2.0, r.y1 * 0.6),
            pt(r.x0 + dx, r.y1),
        );
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::BLACK, 0.5)),
    );
}

/// The rails of the frame and the lattice screen at the end, with bamboo behind the paper.
fn screen(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    c.push_clip(&r.into());
    // Fibres of the paper.
    let mut fibres = BezPath::new();
    for (i, at) in crate::skin_paint::scatter(r, (r.area() / 700.0) as u32, 3)
        .into_iter()
        .enumerate()
    {
        let a = (i % 31) as f64 / 10.0;
        fibres.move_to(at);
        fibres.line_to(at + Vec2::new(a.cos(), a.sin()) * 4.0);
    }
    c.stroke(
        &fibres.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(WOOD, 0.14)),
    );
    // Bamboo, seen through the screen.
    let shade = with_alpha(rgb(0x3c, 0x5c, 0x2c), 0.75);
    let mut stems = BezPath::new();
    for (x, lean) in [(700.0, 10.0), (722.0, -6.0)] {
        stems.move_to(pt(x, h + 2.0));
        stems.line_to(pt(x + lean, -2.0));
    }
    c.stroke(
        &stems.into(),
        &Stroke::new(4.6).with_dashes(0.0, [19.0, 2.0]),
        &solid(shade),
    );
    let mut leaves = BezPath::new();
    let k = h / 76.0;
    for (x, y, dx, dy) in [
        (704.0, 24.0, -40.0, -8.0),
        (704.0, 26.0, -34.0, 14.0),
        (707.0, 27.0, -20.0, 25.0),
        (702.0, 54.0, -38.0, 2.0),
        (702.0, 55.0, -24.0, -17.0),
        (718.0, 37.0, -22.0, -20.0),
    ] {
        let from = pt(x, y * k);
        let to = from + Vec2::new(dx, dy * k);
        let mid = from.midpoint(to);
        let off = Vec2::new(-dy, dx) * 0.14;
        leaves.move_to(from);
        leaves.quad_to(mid + off, to);
        leaves.quad_to(mid - off, from);
        leaves.close_path();
    }
    c.fill_with(leaves, shade);
    // The lattice, and the frame rails along the whole panel.
    let mut lattice = BezPath::new();
    let mut x = 594.0;
    while x < r.x1 {
        lattice.move_to(pt(x, 0.0));
        lattice.line_to(pt(x, h));
        x += 30.0;
    }
    for f in [0.33, 0.67] {
        lattice.move_to(pt(594.0, h * f));
        lattice.line_to(pt(r.x1, h * f));
    }
    c.stroke(&lattice.into(), &Stroke::new(2.2), &solid(WOOD));
    c.fill_with(Rect::new(590.0, 0.0, 596.0, h), WOOD);
    c.fill_with(Rect::new(r.x0, h - 3.6, r.x1, h), WOOD);
    c.fill_with(Rect::new(590.0, 0.0, r.x1, 4.0), WOOD);
    // A seal on the post of the frame.
    c.fill_with(RoundedRect::new(574.0, h - 17.0, 585.0, h - 6.0, 2.0), SEAL);
    c.stroke_with(
        Rect::new(576.5, h - 14.5, 582.5, h - 8.5),
        1.0,
        rgb(0xf6, 0xef, 0xdf),
    );
    c.pop_clip();
}

/// A knob turned from dark wood: its rings, and an ivory inlay for the pointer.
fn turned_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.2),
        &solid(with_alpha(WOOD, 0.4)),
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.0), 14.0),
        with_alpha(rgb(0x5c, 0x40, 0x20), 0.45),
    );
    c.fill_with(
        Circle::new(at, 14.0),
        vgrad(
            at.y - 14.0,
            at.y + 14.0,
            rgb(0x7c, 0x48, 0x28),
            rgb(0x2a, 0x12, 0x06),
        ),
    );
    for (radius, shift) in [(10.6, 0.8), (6.4, 1.4)] {
        c.stroke_with(
            Circle::new(at + Vec2::new(shift, -shift * 0.5), radius),
            0.8,
            with_alpha(rgb(0xc8, 0x94, 0x64), 0.5),
        );
    }
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 12.0, n)).into(),
        &round_stroke(2.8),
        &solid(rgb(0xfc, 0xf4, 0xe0)),
    );
}

fn lacquer_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 1.5), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-2.0), 1.0),
        0.7,
        with_alpha(rgb(0xfc, 0xf0, 0xdc), 0.4),
    );
}
