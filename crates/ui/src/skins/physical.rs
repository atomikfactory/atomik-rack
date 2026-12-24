//! The skins of the Physical Model: Hardware, Crystal and Bronze.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::{clipped, contour, scatter};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.physical";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Crystal => Some(crystal()),
        SkinId::Bronze => Some(bronze()),
        _ => None,
    }
}

/// The point at `r` from `c` in the direction of the knob position `n`.
fn on_sweep(c: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    c + Vec2::new(a.cos(), a.sin()) * r
}

/// The arc of radius `r` over the value of a knob; none at the rest position.
fn value_arc(c: Point, r: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    (b - a > 1e-4).then(|| arc_path(c, r, KNOB_START + a * KNOB_SWEEP, (b - a) * KNOB_SWEEP))
}

/// A soft round glow.
fn glow(c: &mut DisplayList, at: Point, radius: f64, color: Color, alpha: f32) {
    c.fill_with(
        Circle::new(at, radius),
        Brush::Gradient(Gradient::new_radial(at, radius as f32).with_stops([
            with_alpha(color, alpha),
            with_alpha(color, alpha * 0.55),
            with_alpha(color, 0.0),
        ])),
    );
}

/// A closed polygon.
fn polygon(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    if let Some((first, rest)) = points.split_first() {
        p.move_to(*first);
        for at in rest {
            p.line_to(*at);
        }
        p.close_path();
    }
    p
}

/// A gradient from left to right across `x0..x1`.
fn hgrad<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

/// The words of a section title, in their place.
fn title(c: &mut DisplayList, theme: &Theme, s: &Section, color: Color) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            theme.section_size + 0.5,
            color,
        )
        .weight(700)
        .spacing(0.8),
    );
}

/// The name over a copy of it moved by `offset`, in `under`: cut into or raised from a material.
fn stamped(c: &mut DisplayList, run: TextRun, under: Color, offset: f64) {
    let mut copy = run.clone();
    copy.pos += Vec2::new(0.0, offset);
    copy.color = under;
    c.text(&copy);
    c.text(&run);
}

// Hardware: brushed brass, a felt strip and dark wood.

/// The deepest and the brightest brass.
const BRASS: [Color; 2] = [rgb(0x6e, 0x50, 0x1c), rgb(0xfa, 0xe4, 0xa8)];
/// Dark rosewood.
const WOOD: Color = rgb(0x32, 0x16, 0x0c);
/// Red felt.
const FELT: Color = rgb(0x8e, 0x1c, 0x18);

/// Brushed brass between rosewood ends, a felt strip, turned knobs and a set of struck bars.
fn hardware() -> Look {
    let top = rgb(0xde, 0xc0, 0x7c);
    let mut t = skin_base(
        top,
        rgb(0xc4, 0xa0, 0x5a),
        rgb(0x22, 0x12, 0x02),
        rgb(0x2e, 0x1b, 0x05),
        WOOD,
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xfc, 0xe8, 0xb0);
    t.screw_dark = rgb(0x7a, 0x58, 0x20);
    t.knob_top = rgb(0xf4, 0xdc, 0x9c);
    t.knob_bottom = rgb(0x9a, 0x74, 0x30);
    t.knob_track = WOOD;
    t.lcd = rgb(0x22, 0x10, 0x08);
    t.button = WOOD;
    t.led_off = rgb(0x8a, 0x40, 0x28);
    let text = rgb(0xff, 0xd8, 0x92);
    let muted = rgb(0xce, 0xa0, 0x6a);
    let mut style = PanelStyle {
        ears: Ears::Custom(rosewood_ear),
        surface: Surface::Custom(brass_and_felt),
        picture: Some(struck_bars),
        lettering: Lettering::Custom {
            caption: rgb(0x2e, 0x1b, 0x05),
            name: punched_name,
            section: felt_title,
        },
        knobs: Knobs::Custom(turned_knob),
        windows: Windows::Custom(rosewood_frame),
        lcd_text: text,
        lcd_muted: muted,
        button_text: rgb(0xfb, 0xea, 0xc4),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = text;
    style.display.rule = with_alpha(muted, 0.45);
    Look::new(t, FELT, style)
}

/// Long brush strokes in the brass and the felt that damps the top edge.
fn brass_and_felt(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    for (i, at) in scatter(r, (r.area() / 300.0) as u32, 43)
        .into_iter()
        .enumerate()
    {
        let path = if i % 2 == 0 { &mut light } else { &mut dark };
        path.move_to(at - Vec2::new(22.0, 0.0));
        path.line_to(at + Vec2::new(22.0, 0.0));
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::WHITE, 0.15)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(WOOD, 0.08)),
    );
    // A broad sheen, as brass rolled flat shows.
    c.fill_with(
        r,
        hgrad(
            r.x0,
            r.x1,
            [
                with_alpha(Color::WHITE, 0.0),
                with_alpha(Color::WHITE, 0.0),
                with_alpha(Color::WHITE, 0.24),
                with_alpha(Color::WHITE, 0.0),
                with_alpha(Color::WHITE, 0.0),
            ],
        ),
    );
    let felt = Rect::new(r.x0, r.y0, r.x1, r.y0 + 3.8);
    c.fill_with(
        felt,
        vgrad(
            felt.y0,
            felt.y1,
            rgb(0x6a, 0x10, 0x0e),
            rgb(0xae, 0x2c, 0x22),
        ),
    );
    let mut nap = BezPath::new();
    for at in scatter(felt, (felt.width() / 2.0) as u32, 47) {
        nap.move_to(at);
        nap.line_to(at + Vec2::new(0.4, 1.0));
    }
    c.stroke(
        &nap.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(Color::WHITE, 0.24)),
    );
    c.stroke_with(
        Line::new(pt(r.x0, felt.y1 + 0.5), pt(r.x1, felt.y1 + 0.5)),
        1.0,
        with_alpha(WOOD, 0.45),
    );
}

/// A dark wooden end with long grain.
fn rosewood_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let (outer, inner) = if left { (r.x0, r.x1) } else { (r.x1, r.x0) };
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(outer, 0.0), pt(inner, 0.0)).with_stops([
                rgb(0x24, 0x0e, 0x08),
                rgb(0x58, 0x28, 0x14),
                rgb(0x34, 0x16, 0x0c),
            ]),
        ),
    );
    let mut grain = BezPath::new();
    for (i, f) in [0.12, 0.27, 0.46, 0.63, 0.84].into_iter().enumerate() {
        let x = r.x0 + r.width() * f;
        let sway = if i % 2 == 0 { 3.0 } else { -2.5 };
        grain.move_to(pt(x, r.y0));
        grain.curve_to(
            pt(x + sway, r.height() * 0.35),
            pt(x - sway, r.height() * 0.65),
            pt(x + sway * 0.3, r.y1),
        );
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::BLACK, 0.45)),
    );
    c.stroke_with(
        Line::new(pt(inner, r.y0), pt(inner, r.y1)),
        1.4,
        with_alpha(BRASS[1], 0.55),
    );
}

/// A brass disc turned on a lathe, seated in a rosewood collar.
fn turned_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut ticks = BezPath::new();
    for t in [0.0, 0.5, 1.0] {
        ticks.move_to(on_sweep(center, 17.4, t));
        ticks.line_to(on_sweep(center, 19.6, t));
    }
    c.stroke(&ticks.into(), &round_stroke(1.2), &solid(theme.text_muted));
    if let Some(arc) = value_arc(center, 16.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.4), 13.8),
        with_alpha(Color::BLACK, 0.28),
    );
    c.fill_with(
        Circle::new(center, 13.8),
        vgrad(
            center.y - 13.8,
            center.y + 13.8,
            rgb(0x68, 0x34, 0x1c),
            rgb(0x22, 0x0c, 0x06),
        ),
    );
    // The face takes the light in two opposite fans, as turned metal does.
    c.fill_with(
        Circle::new(center, 11.0),
        Brush::Gradient(
            Gradient::new_sweep(center, 0.0, std::f32::consts::TAU).with_stops([
                theme.knob_bottom,
                theme.knob_top,
                theme.knob_bottom,
                theme.knob_top,
                theme.knob_bottom,
            ]),
        ),
    );
    for r in [8.2, 5.6, 3.0] {
        c.stroke_with(Circle::new(center, r), 0.5, with_alpha(BRASS[0], 0.55));
    }
    c.stroke_with(Circle::new(center, 11.0), 0.8, BRASS[1]);
    c.stroke(
        &Line::new(on_sweep(center, 2.2, n), on_sweep(center, 10.4, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0x1c, 0x0a, 0x02)),
    );
}

/// A rosewood surround with a brass fillet.
fn rosewood_frame(c: &mut DisplayList, _: &Theme, w: Rect) {
    c.stroke_with(RoundedRect::from_rect(w.inset(-0.2), 4.0), 2.0, WOOD);
    c.stroke_with(
        RoundedRect::from_rect(w.inset(1.4), 3.0),
        0.8,
        vgrad(w.y0, w.y1, BRASS[0], BRASS[1]),
    );
}

/// The name punched into the brass.
fn punched_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    stamped(c, run, with_alpha(Color::WHITE, 0.6), 1.1);
}

/// A title over an engraved line with a tab of felt at its start.
fn felt_title(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s, theme.text);
    let y = s.rect.y0 + 10.4;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        0.9,
        with_alpha(WOOD, 0.75),
    );
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 0.9), pt(s.rect.x1, y + 0.9)),
        0.7,
        with_alpha(Color::WHITE, 0.6),
    );
    c.fill_with(
        Rect::new(
            s.rect.x0,
            y - 1.2,
            s.rect.x0 + s.rect.width().min(14.0),
            y + 1.6,
        ),
        FELT,
    );
}

/// Tuned bars on two felt rails in a rosewood cradle, and a mallet that has just struck.
fn struck_bars(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |fx: f64, fy: f64| pt(area.x0 + w * fx, area.y0 + h * fy);
    let tray = Rect::new(
        area.x0 + 2.0,
        area.y0 + h * 0.24,
        area.x1 - 2.0,
        area.y1 - 2.0,
    );
    c.fill_with(
        RoundedRect::from_rect(tray + Vec2::new(1.5, 2.5), 4.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        RoundedRect::from_rect(tray, 4.0),
        vgrad(
            tray.y0,
            tray.y1,
            rgb(0x52, 0x26, 0x12),
            rgb(0x20, 0x0b, 0x05),
        ),
    );
    // The two rails, under the bars at their still points.
    for (a, b) in [(0.34, 0.45), (0.85, 0.72)] {
        c.stroke(
            &Line::new(at(0.07, a), at(0.93, b)).into(),
            &round_stroke(4.2),
            &solid(FELT),
        );
    }
    const BARS: u32 = 6;
    let step = (tray.width() - 8.0) / f64::from(BARS);
    for i in 0..BARS {
        let k = f64::from(i) / f64::from(BARS - 1);
        let x = tray.x0 + 4.0 + step * f64::from(i) + 1.0;
        let bar = Rect::new(
            x,
            area.y0 + h * (0.28 + 0.1 * k),
            x + step - 2.2,
            area.y0 + h * (0.93 - 0.12 * k),
        );
        c.fill_with(
            RoundedRect::from_rect(bar + Vec2::new(1.2, 1.8), 2.0),
            with_alpha(Color::BLACK, 0.45),
        );
        c.fill_with(
            RoundedRect::from_rect(bar, 2.0),
            hgrad(bar.x0, bar.x1, [BRASS[1], rgb(0xcf, 0xa4, 0x52), BRASS[0]]),
        );
        let mut pins = BezPath::new();
        for f in [0.17, 0.82] {
            let p = pt(bar.center().x, bar.y0 + bar.height() * f);
            pins.move_to(p);
            pins.line_to(p + Vec2::new(0.01, 0.0));
        }
        c.stroke(&pins.into(), &round_stroke(2.4), &solid(WOOD));
    }
    // The mallet: a cane stick from the corner, a wool head on the third bar.
    let head = at(0.45, 0.46);
    let grip = at(0.97, 0.03);
    c.stroke(
        &Line::new(head + Vec2::new(2.5, 3.5), grip + Vec2::new(2.5, 4.0)).into(),
        &round_stroke(2.6),
        &solid(with_alpha(Color::BLACK, 0.3)),
    );
    c.stroke(
        &Line::new(head, grip).into(),
        &round_stroke(2.8),
        &solid(WOOD),
    );
    c.stroke(
        &Line::new(head, grip).into(),
        &round_stroke(1.2),
        &solid(rgb(0xc8, 0x8a, 0x4a)),
    );
    c.fill_with(
        Circle::new(head, 6.6),
        Brush::Gradient(
            Gradient::new_radial(head - Vec2::new(2.0, 2.5), 10.0).with_stops([
                rgb(0xe8, 0x6a, 0x54),
                FELT,
                rgb(0x4a, 0x0a, 0x08),
            ]),
        ),
    );
    let mut ring = BezPath::new();
    for r in [10.0, 13.5] {
        ring.extend(arc_path(head, r, 2.5, 1.5));
    }
    c.stroke(
        &ring.into(),
        &round_stroke(1.0),
        &solid(rgb(0xff, 0xf2, 0xcc)),
    );
}

// Crystal: pale ice glass with facets.

/// The deep blue of the print on the ice.
const DEPTH: Color = rgb(0x07, 0x2a, 0x48);
/// The blue of the value arcs.
const ICE: Color = rgb(0x0a, 0x68, 0xa8);

/// Pale glass cut in facets, gem knobs and a cluster of crystal bars.
fn crystal() -> Look {
    let top = rgb(0xec, 0xf6, 0xfb);
    let mut t = skin_base(
        top,
        rgb(0xc8, 0xe0, 0xee),
        DEPTH,
        rgb(0x17, 0x39, 0x55),
        rgb(0x9c, 0xc4, 0xdc),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xfa, 0xfe, 0xff);
    t.screw_dark = rgb(0x72, 0x9c, 0xba);
    t.knob_top = rgb(0xf8, 0xfd, 0xff);
    t.knob_bottom = rgb(0x6f, 0xa6, 0xcc);
    t.knob_track = rgb(0x9a, 0xbc, 0xd2);
    t.knob_pointer = DEPTH;
    t.lcd = rgb(0x08, 0x25, 0x40);
    t.button = rgb(0x0e, 0x34, 0x56);
    t.led_off = rgb(0x4c, 0x6c, 0x86);
    let text = rgb(0xc4, 0xee, 0xff);
    let muted = rgb(0x86, 0xb4, 0xd2);
    let mut style = PanelStyle {
        ears: Ears::Custom(cut_glass_ear),
        surface: Surface::Custom(ice_facets),
        picture: Some(cluster),
        lettering: Lettering::Custom {
            caption: ICE,
            name: frosted_name,
            section: gem_title,
        },
        knobs: Knobs::Custom(gem_knob),
        windows: Windows::Custom(chamfered_frame),
        lcd_text: text,
        lcd_muted: muted,
        button_text: rgb(0xe8, 0xf8, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = text;
    style.display.rule = with_alpha(muted, 0.45);
    Look::new(t, ICE, style)
}

/// Large shallow facets cut across the whole pane.
fn ice_facets(c: &mut DisplayList, _: &Theme, r: Rect) {
    const COLS: usize = 11;
    const ROWS: usize = 3;
    let cell = Vec2::new(r.width() / COLS as f64, r.height() / ROWS as f64);
    let unit = Rect::new(0.0, 0.0, 1.0, 1.0);
    let jitter = scatter(unit, ((COLS + 1) * (ROWS + 1)) as u32, 53);
    let corner = |i: usize, j: usize| {
        let p = jitter[j * (COLS + 1) + i];
        let free = |k: usize, n: usize| if k == 0 || k == n { 0.0 } else { 0.8 };
        pt(
            r.x0 + cell.x * (i as f64 + (p.x - 0.5) * free(i, COLS)),
            r.y0 + cell.y * (j as f64 + (p.y - 0.5) * free(j, ROWS)),
        )
    };
    let (mut lit, mut shaded, mut edges) = (BezPath::new(), BezPath::new(), BezPath::new());
    for j in 0..ROWS {
        for i in 0..COLS {
            let (a, b) = (corner(i, j), corner(i + 1, j));
            let (d, e) = (corner(i, j + 1), corner(i + 1, j + 1));
            let (one, two) = if (i + j) % 2 == 0 {
                ([a, b, e], [a, e, d])
            } else {
                ([a, b, d], [b, e, d])
            };
            for (k, tri) in [one, two].into_iter().enumerate() {
                match (i * 3 + j * 5 + k * 2) % 5 {
                    0 => lit.extend(polygon(&tri)),
                    2 => shaded.extend(polygon(&tri)),
                    _ => {}
                }
                edges.extend(polygon(&tri));
            }
        }
    }
    c.fill_with(lit, with_alpha(Color::WHITE, 0.38));
    c.fill_with(shaded, with_alpha(ICE, 0.055));
    c.stroke(
        &edges.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.45)),
    );
}

/// An end of cut glass: a column of diamonds.
fn cut_glass_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        hgrad(r.x0, r.x1, [rgb(0x86, 0xb4, 0xd2), rgb(0xc6, 0xe2, 0xf2)]),
    );
    let (mut lit, mut shaded) = (BezPath::new(), BezPath::new());
    let x = r.center().x;
    let tall = 30.0;
    let mut y = r.y0;
    while y < r.y1 {
        let (top, mid, foot) = (pt(x, y), y + tall / 2.0, pt(x, y + tall));
        lit.extend(polygon(&[top, pt(x, mid), pt(r.x0, mid)]));
        shaded.extend(polygon(&[pt(x, mid), foot, pt(r.x1, mid)]));
        lit.extend(polygon(&[top, pt(r.x1, y), pt(x, y)]));
        shaded.extend(polygon(&[pt(r.x0, mid), pt(x, mid), foot]));
        y += tall;
    }
    c.fill_with(lit, with_alpha(Color::WHITE, 0.6));
    c.fill_with(shaded, with_alpha(ICE, 0.28));
    let inner = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(inner, r.y0), pt(inner, r.y1)),
        1.0,
        Color::WHITE,
    );
}

/// The corners of an octagon of radius `r` around `center`.
fn octagon(center: Point, r: f64) -> [Point; 8] {
    std::array::from_fn(|i| {
        let a = (i as f64 + 0.5) * std::f64::consts::FRAC_PI_4;
        center + Vec2::new(a.cos(), a.sin()) * r
    })
}

/// A brilliant seen from above: eight facets lit from the upper left round a flat table.
fn gem_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.6, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(DEPTH, 0.28)),
    );
    if let Some(arc) = value_arc(center, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    let outer = octagon(center, 13.8);
    let inner = octagon(center, 9.0);
    c.fill_with(
        polygon(&octagon(center + Vec2::new(1.4, 2.8), 13.8)),
        with_alpha(DEPTH, 0.2),
    );
    c.fill_with(
        polygon(&outer),
        Brush::Gradient(
            Gradient::new_linear(center - Vec2::new(9.0, 9.0), center + Vec2::new(9.0, 9.0))
                .with_stops([theme.knob_top, theme.knob_bottom]),
        ),
    );
    // Every other side facet catches the light or turns from it.
    let (mut lit, mut shaded, mut edges) = (BezPath::new(), BezPath::new(), BezPath::new());
    for i in 0..8 {
        let j = (i + 1) % 8;
        let facet = polygon(&[outer[i], outer[j], inner[j], inner[i]]);
        if i % 2 == 0 {
            lit.extend(facet.clone());
        } else {
            shaded.extend(facet.clone());
        }
        edges.extend(facet);
    }
    c.fill_with(lit, with_alpha(Color::WHITE, 0.5));
    c.fill_with(shaded, with_alpha(ICE, 0.2));
    c.fill_with(
        polygon(&inner),
        vgrad(
            center.y - 9.0,
            center.y + 9.0,
            rgb(0xff, 0xff, 0xff),
            rgb(0xc4, 0xe2, 0xf4),
        ),
    );
    c.stroke(
        &edges.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(DEPTH, 0.4)),
    );
    c.stroke(
        &Line::new(on_sweep(center, 2.0, n), on_sweep(center, 11.6, n)).into(),
        &round_stroke(2.4),
        &solid(theme.knob_pointer),
    );
}

/// A frame with its corners cut.
fn chamfered_frame(c: &mut DisplayList, _: &Theme, w: Rect) {
    let cut = |r: Rect, k: f64| {
        polygon(&[
            pt(r.x0 + k, r.y0),
            pt(r.x1 - k, r.y0),
            pt(r.x1, r.y0 + k),
            pt(r.x1, r.y1 - k),
            pt(r.x1 - k, r.y1),
            pt(r.x0 + k, r.y1),
            pt(r.x0, r.y1 - k),
            pt(r.x0, r.y0 + k),
        ])
    };
    // The window under it is rounded: the frame covers its corners.
    c.stroke_with(cut(w.inset(-0.4), 4.0), 2.2, rgb(0x8c, 0xbc, 0xda));
    c.stroke_with(cut(w.inset(-1.5), 4.6), 0.9, Color::WHITE);
}

/// The name on a frosted edge.
fn frosted_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    stamped(c, run, Color::WHITE, 1.2);
}

/// A title over a hairline that starts at a cut stone.
fn gem_title(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s, DEPTH);
    let y = s.rect.y0 + 10.5;
    let x = s.rect.x0;
    c.stroke(
        &Line::new(pt(x + 8.0, y), pt(s.rect.x1, y)).into(),
        &Stroke::new(0.9),
        &hgrad(x, s.rect.x1, [ICE, with_alpha(ICE, 0.25)]),
    );
    c.fill_with(
        polygon(&[
            pt(x, y),
            pt(x + 3.6, y - 2.4),
            pt(x + 7.2, y),
            pt(x + 3.6, y + 2.4),
        ]),
        ICE,
    );
}

/// One prism of the cluster: its foot, its length, its half width and how far it leans.
fn prism(c: &mut DisplayList, foot: Point, long: f64, half: f64, lean: f64) {
    let up = Vec2::new(lean.sin(), -lean.cos());
    let side = Vec2::new(lean.cos(), lean.sin());
    let shoulder = foot + up * (long - half * 1.5);
    let tip = foot + up * long;
    let ridge = shoulder + up * half * 0.35 - side * half * 0.15;
    let base = foot - side * half * 0.15;
    let (l, r) = (shoulder - side * half, shoulder + side * half);
    let (fl, fr) = (foot - side * half, foot + side * half);
    // The face towards the light, the face away from it, and the two of the point.
    c.fill_with(
        polygon(&[fl, l, ridge, base]),
        vgrad(tip.y, foot.y, rgb(0xfa, 0xfe, 0xff), rgb(0x8c, 0xca, 0xec)),
    );
    c.fill_with(
        polygon(&[base, ridge, r, fr]),
        vgrad(tip.y, foot.y, rgb(0x74, 0xb4, 0xe0), rgb(0x14, 0x5c, 0x94)),
    );
    c.fill_with(polygon(&[l, tip, ridge]), rgb(0xff, 0xff, 0xff));
    c.fill_with(polygon(&[ridge, tip, r]), rgb(0xa4, 0xd6, 0xf2));
    let mut edges = polygon(&[fl, l, tip, r, fr]);
    edges.move_to(l);
    edges.line_to(ridge);
    edges.line_to(r);
    edges.move_to(tip);
    edges.line_to(ridge);
    edges.line_to(base);
    c.stroke(
        &edges.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(DEPTH, 0.7)),
    );
}

/// A cluster of crystal bars growing from a shelf of ice, ringing.
fn cluster(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |fx: f64, fy: f64| pt(area.x0 + w * fx, area.y0 + h * fy);
    let floor = 0.86;
    glow(c, at(0.48, 0.5), h * 0.62, Color::WHITE, 0.95);
    // Rings in the air around the tallest.
    let mut rings = BezPath::new();
    for r in [0.38, 0.45] {
        rings.extend(arc_path(at(0.46, 0.34), w * r, 2.75, 1.0));
        rings.extend(arc_path(at(0.46, 0.34), w * r, -0.6, 1.0));
    }
    c.stroke(
        &rings.into(),
        &round_stroke(0.9),
        &solid(with_alpha(ICE, 0.55)),
    );
    c.fill_with(
        Ellipse::new(at(0.5, floor + 0.04), (w * 0.46, h * 0.075), 0.0),
        with_alpha(DEPTH, 0.22),
    );
    for (fx, long, half, lean) in [
        (0.23, 0.50, 0.08, -0.42),
        (0.76, 0.54, 0.085, 0.38),
        (0.60, 0.70, 0.095, 0.17),
        (0.44, 0.84, 0.115, -0.07),
        (0.30, 0.48, 0.085, -0.2),
        (0.70, 0.34, 0.075, 0.28),
    ] {
        prism(c, at(fx, floor), h * long, w * half, lean);
    }
    // A broken shelf of ice at the foot.
    let shelf = [
        at(0.06, floor + 0.02),
        at(0.24, floor - 0.08),
        at(0.42, floor),
        at(0.6, floor - 0.09),
        at(0.8, floor - 0.02),
        at(0.95, floor + 0.04),
        at(0.72, 0.99),
        at(0.3, 0.98),
    ];
    let shelf = polygon(&shelf);
    c.fill_with(
        shelf.clone(),
        vgrad(
            at(0.0, 0.76).y,
            area.y1,
            rgb(0xe8, 0xf8, 0xff),
            rgb(0x5c, 0x9c, 0xc8),
        ),
    );
    clipped(c, shelf, |c| {
        c.fill_with(
            polygon(&[at(0.42, floor), at(0.6, floor - 0.09), at(0.72, 0.99)]),
            with_alpha(ICE, 0.35),
        );
    });
    let mut sparks = BezPath::new();
    for (fx, fy, arm) in [(0.43, 0.06, 6.0), (0.88, 0.34, 3.5), (0.1, 0.5, 3.0)] {
        let p = at(fx, fy);
        sparks.move_to(p - Vec2::new(arm, 0.0));
        sparks.line_to(p + Vec2::new(arm, 0.0));
        sparks.move_to(p - Vec2::new(0.0, arm));
        sparks.line_to(p + Vec2::new(0.0, arm));
    }
    c.stroke(&sparks.into(), &round_stroke(0.8), &solid(ICE));
}

// Bronze: old bell bronze with a green patina.

/// The green of the patina.
const VERDIGRIS: Color = rgb(0x6c, 0xd2, 0xb0);
/// The pale gold of rubbed bronze.
const GILT: Color = rgb(0xf6, 0xd8, 0x98);

/// Cast bronze gone green at the edges, engraved rings and a bell that rings.
fn bronze() -> Look {
    let top = rgb(0x52, 0x3c, 0x22);
    let mut t = skin_base(
        top,
        rgb(0x2a, 0x2a, 0x1e),
        rgb(0xfd, 0xf1, 0xd4),
        rgb(0xea, 0xd8, 0xb0),
        rgb(0x2c, 0x4a, 0x3c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xe4, 0xc0, 0x80);
    t.screw_dark = rgb(0x4a, 0x34, 0x16);
    t.bevel_light = Color::from_rgba8(255, 222, 160, 60);
    t.knob_top = rgb(0xb8, 0x88, 0x4a);
    t.knob_bottom = rgb(0x38, 0x24, 0x10);
    t.knob_track = rgb(0x14, 0x10, 0x08);
    t.lcd = rgb(0x0e, 0x17, 0x12);
    t.button = rgb(0x1e, 0x2a, 0x20);
    t.led_off = rgb(0x5a, 0x50, 0x30);
    let text = rgb(0x9c, 0xf0, 0xd0);
    let muted = rgb(0x8a, 0xb0, 0x98);
    let mut style = PanelStyle {
        ears: Ears::Custom(patina_ear),
        surface: Surface::Custom(patina),
        picture: Some(bell),
        lettering: Lettering::Custom {
            caption: VERDIGRIS,
            name: cast_name,
            section: ringed_title,
        },
        knobs: Knobs::Custom(boss_knob),
        windows: Windows::Custom(engraved_frame),
        lcd_text: text,
        lcd_muted: muted,
        button_text: rgb(0xfa, 0xee, 0xcc),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = text;
    style.display.rule = with_alpha(muted, 0.45);
    Look::new(t, VERDIGRIS, style)
}

/// Pitted metal, green where water has stood, and rings cut round a strike point far right.
fn patina(c: &mut DisplayList, _: &Theme, r: Rect) {
    for (fx, fy, radius, alpha) in [
        (0.99, 0.95, 170.0, 0.3),
        (0.82, 0.02, 90.0, 0.16),
        (0.13, 1.0, 130.0, 0.24),
        (0.47, 1.06, 80.0, 0.16),
    ] {
        let at = pt(r.x0 + fx * r.width(), r.y0 + fy * r.height());
        glow(c, at, radius, rgb(0x3e, 0x9a, 0x7c), alpha);
        for (i, k) in [0.34, 0.2].into_iter().enumerate() {
            c.fill_with(
                contour(at, radius * k, 0.34, 31 + i as u64 * 7),
                with_alpha(rgb(0x52, 0xb0, 0x8e), alpha * 0.3),
            );
        }
    }
    let (mut pale, mut pit) = (BezPath::new(), BezPath::new());
    for (i, p) in scatter(r, (r.area() / 210.0) as u32, 67)
        .into_iter()
        .enumerate()
    {
        let path = if i % 3 == 0 { &mut pale } else { &mut pit };
        path.move_to(p);
        path.line_to(p + Vec2::new(0.8, 0.3));
    }
    c.stroke(
        &pale.into(),
        &round_stroke(1.0),
        &solid(with_alpha(GILT, 0.17)),
    );
    c.stroke(
        &pit.into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::BLACK, 0.25)),
    );
    let strike = pt(r.x1 - r.width() * 0.07, r.y0 + r.height() * 0.62);
    let (mut cut, mut lip) = (BezPath::new(), BezPath::new());
    for radius in [22.0, 27.0, 50.0, 78.0, 83.0, 118.0] {
        cut.extend(arc_path(strike, radius, 0.0, std::f64::consts::TAU));
        lip.extend(arc_path(
            strike + Vec2::new(0.0, 1.2),
            radius,
            0.0,
            std::f64::consts::TAU,
        ));
    }
    c.stroke(
        &lip.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(GILT, 0.14)),
    );
    c.stroke(
        &cut.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.22)),
    );
}

/// A green end with two cut lines and streaks of darker metal.
fn patina_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let (outer, inner) = if left { (r.x0, r.x1) } else { (r.x1, r.x0) };
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(outer, 0.0), pt(inner, 0.0)).with_stops([
                rgb(0x1a, 0x30, 0x28),
                rgb(0x4e, 0x86, 0x6e),
                rgb(0x24, 0x44, 0x36),
            ]),
        ),
    );
    let mut blooms = BezPath::new();
    for (i, p) in scatter(r, 9, if left { 71 } else { 72 })
        .into_iter()
        .enumerate()
    {
        blooms.extend(contour(p, 3.0 + (i % 3) as f64 * 2.0, 0.3, i as u64));
    }
    c.fill_with(blooms, with_alpha(rgb(0x96, 0xdc, 0xbc), 0.2));
    let mut lines = BezPath::new();
    for f in [0.22, 0.78] {
        lines.move_to(pt(r.x0 + r.width() * f, r.y0));
        lines.line_to(pt(r.x0 + r.width() * f, r.y1));
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(1.2),
        &solid(with_alpha(Color::BLACK, 0.4)),
    );
    c.stroke_with(
        Line::new(pt(inner, r.y0), pt(inner, r.y1)),
        1.2,
        with_alpha(GILT, 0.6),
    );
}

/// A cast boss with green in its grooves, in a ring of studs.
fn boss_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut studs = BezPath::new();
    for i in 0..=8u32 {
        let p = on_sweep(center, 18.4, f64::from(i) / 8.0);
        studs.move_to(p);
        studs.line_to(p + Vec2::new(0.01, 0.0));
    }
    c.stroke(
        &studs.into(),
        &round_stroke(2.0),
        &solid(with_alpha(GILT, 0.75)),
    );
    c.stroke(
        &arc_path(center, 15.2, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.6),
        &solid(with_alpha(Color::BLACK, 0.4)),
    );
    if let Some(arc) = value_arc(center, 15.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.2, 2.8), 12.8),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(center, 12.6),
        Brush::Gradient(
            Gradient::new_linear(center - Vec2::new(9.0, 9.0), center + Vec2::new(9.0, 9.0))
                .with_stops([GILT, theme.knob_top, theme.knob_bottom]),
        ),
    );
    c.stroke_with(Circle::new(center, 9.6), 1.6, rgb(0x2a, 0x54, 0x42));
    c.fill_with(
        Circle::new(center, 8.8),
        Brush::Gradient(
            Gradient::new_radial(center - Vec2::new(3.0, 4.0), 13.0)
                .with_stops([rgb(0xa4, 0x78, 0x40), rgb(0x3c, 0x26, 0x10)]),
        ),
    );
    c.stroke_with(Circle::new(center, 5.0), 0.6, with_alpha(GILT, 0.35));
    c.stroke(
        &Line::new(on_sweep(center, 1.8, n), on_sweep(center, 11.0, n)).into(),
        &round_stroke(2.4),
        &solid(rgb(0xff, 0xf6, 0xdc)),
    );
}

/// A cut groove round a window, with a gilt edge.
fn engraved_frame(c: &mut DisplayList, _: &Theme, w: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(w.inset(-0.2), 4.0),
        2.0,
        rgb(0x12, 0x0c, 0x04),
    );
    c.stroke_with(
        RoundedRect::from_rect(w.inset(-1.6), 5.2),
        0.9,
        vgrad(w.y0, w.y1, with_alpha(GILT, 0.3), GILT),
    );
}

/// The name raised in the casting.
fn cast_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    stamped(c, run, with_alpha(Color::BLACK, 0.7), 1.4);
}

/// A gilt title over two cut lines.
fn ringed_title(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s, GILT);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        1.0,
        with_alpha(GILT, 0.6),
    );
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 2.2), pt(s.rect.x1, y + 2.2)),
        0.7,
        with_alpha(VERDIGRIS, 0.5),
    );
}

/// A hanging bell with banded waist, green running from its bands, and its sound going out.
fn bell(c: &mut DisplayList, _: &Theme, area: Rect) {
    let h = area.height();
    let tall = (h - 4.0).min(area.width());
    let cx = area.center().x;
    let top = area.center().y - tall / 2.0;
    // Points in units of the bell's height, from the middle of its top.
    let at = |x: f64, y: f64| pt(cx + x * tall, top + y * tall);
    let gold = |x0: f64, x1: f64| {
        hgrad(
            x0,
            x1,
            [
                rgb(0x6a, 0x46, 0x1c),
                rgb(0xf2, 0xce, 0x86),
                rgb(0xa0, 0x72, 0x34),
                rgb(0x34, 0x22, 0x0e),
            ],
        )
    };
    // Sound going out both sides.
    let mut waves = BezPath::new();
    for r in [0.45, 0.54] {
        waves.extend(arc_path(at(0.0, 0.52), tall * r, -0.42, 0.84));
        waves.extend(arc_path(
            at(0.0, 0.52),
            tall * r,
            std::f64::consts::PI - 0.42,
            0.84,
        ));
    }
    c.stroke(
        &waves.into(),
        &round_stroke(1.2),
        &solid(with_alpha(VERDIGRIS, 0.8)),
    );
    // The loop it hangs by, and the clapper.
    c.stroke_with(
        Circle::new(at(0.0, 0.08), tall * 0.075),
        3.2,
        gold(at(-0.1, 0.0).x, at(0.1, 0.0).x),
    );
    c.fill_with(
        Circle::new(at(0.04, 0.9), tall * 0.085),
        rgb(0x2c, 0x1c, 0x0a),
    );
    let mut body = BezPath::new();
    body.move_to(at(-0.19, 0.2));
    body.curve_to(at(-0.14, 0.11), at(0.14, 0.11), at(0.19, 0.2));
    body.curve_to(at(0.24, 0.38), at(0.21, 0.6), at(0.37, 0.77));
    body.quad_to(at(0.42, 0.82), at(0.4, 0.85));
    body.quad_to(at(0.0, 0.94), at(-0.4, 0.85));
    body.quad_to(at(-0.42, 0.82), at(-0.37, 0.77));
    body.curve_to(at(-0.21, 0.6), at(-0.24, 0.38), at(-0.19, 0.2));
    body.close_path();
    let (x0, x1) = (at(-0.4, 0.0).x, at(0.4, 0.0).x);
    c.fill_with(body.clone(), gold(x0, x1));
    clipped(c, body.clone(), |c| {
        // Green that ran down from the bands.
        let mut runs = BezPath::new();
        for (x, y, long) in [
            (-0.2, 0.32, 0.22),
            (-0.13, 0.32, 0.1),
            (0.14, 0.32, 0.34),
            (0.2, 0.67, 0.17),
            (-0.28, 0.77, 0.08),
            (0.03, 0.67, 0.09),
        ] {
            runs.move_to(at(x, y));
            runs.line_to(at(x + 0.012, y + long));
        }
        c.stroke(
            &runs.into(),
            &round_stroke(1.6),
            &solid(with_alpha(VERDIGRIS, 0.5)),
        );
        let (mut cut, mut lip) = (BezPath::new(), BezPath::new());
        for y in [0.27, 0.32, 0.67, 0.77] {
            cut.move_to(at(-0.45, y - 0.02));
            cut.quad_to(at(0.0, y + 0.05), at(0.45, y - 0.02));
            lip.move_to(at(-0.45, y));
            lip.quad_to(at(0.0, y + 0.07), at(0.45, y));
        }
        c.stroke(
            &cut.into(),
            &Stroke::new(1.0),
            &solid(with_alpha(Color::BLACK, 0.55)),
        );
        c.stroke(
            &lip.into(),
            &Stroke::new(0.7),
            &solid(with_alpha(GILT, 0.65)),
        );
    });
    c.stroke_with(body, 0.8, with_alpha(mix(GILT, Color::BLACK, 0.5), 0.9));
}
