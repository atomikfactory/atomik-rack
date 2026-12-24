//! The skins of the Semi-Modular: Hardware, Circuit and Laboratory.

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
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.semi-modular";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Circuit => Some(circuit()),
        SkinId::Laboratory => Some(laboratory()),
        _ => None,
    }
}

/// The point at `r` from `center` at the normalized knob position `n`.
fn on_sweep(center: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The arc of a knob's value at `r`, from the bottom of its range (its middle when bipolar).
fn value_arc(center: Point, r: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    (b - a > 1e-4).then(|| arc_path(center, r, KNOB_START + a * KNOB_SWEEP, (b - a) * KNOB_SWEEP))
}

/// Short marks around a knob, from `inner` to `outer`, at `steps` equal steps of its travel.
fn scale_marks(center: Point, inner: f64, outer: f64, steps: u32) -> BezPath {
    let mut marks = BezPath::new();
    for i in 0..=steps {
        let k = f64::from(i) / f64::from(steps);
        marks.move_to(on_sweep(center, inner, k));
        marks.line_to(on_sweep(center, outer, k));
    }
    marks
}

/// A section's title at its place, in `color`.
fn title_text(c: &mut DisplayList, t: &Theme, s: &Section, x: f64, color: Color) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(x, s.rect.y0 + 7.5),
            t.section_size + 0.5,
            color,
        )
        .weight(700)
        .spacing(0.8),
    );
}

// Hardware: bare aluminium with the signal's path printed on it.

/// The black of the printing.
const PRINT: Color = rgb(0x16, 0x18, 0x1b);
/// The green of the path the signal takes.
const SIGNAL: Color = rgb(0x08, 0x54, 0x3a);
/// The red of a patch lead.
const LEAD: Color = rgb(0xc4, 0x2a, 0x1c);

fn hardware() -> Look {
    let top = rgb(0xd2, 0xd4, 0xd3);
    let mut t = skin_base(
        top,
        rgb(0xb4, 0xb7, 0xb6),
        PRINT,
        rgb(0x22, 0x25, 0x28),
        rgb(0x6c, 0x70, 0x72),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    let style = PanelStyle {
        surface: Surface::Custom(bare_metal),
        picture: Some(signal_path),
        lettering: Lettering::Custom {
            caption: SIGNAL,
            name: plain_name,
            section: flow_title,
        },
        knobs: Knobs::Custom(beak_knob),
        ..crate::skin::gear_style()
    };
    Look::new(t, SIGNAL, style)
}

/// Aluminium as it left the mill: fine upright grain and bands of reflection.
fn bare_metal(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut light, mut dark) = (BezPath::new(), BezPath::new());
    let mut x = r.x0 + 1.0;
    let mut i = 0u32;
    while x < r.x1 {
        let path = if i.is_multiple_of(3) {
            &mut dark
        } else {
            &mut light
        };
        path.move_to(pt(x, r.y0));
        path.line_to(pt(x, r.y1));
        x += 2.0 + f64::from((i * 7) % 5) * 0.5;
        i += 1;
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.22)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::BLACK, 0.06)),
    );
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                (0.0, with_alpha(Color::WHITE, 0.0)),
                (0.3, with_alpha(Color::WHITE, 0.2)),
                (0.45, with_alpha(Color::WHITE, 0.0)),
                (0.8, with_alpha(Color::WHITE, 0.14)),
                (1.0, with_alpha(Color::WHITE, 0.0)),
            ]),
        ),
    );
}

/// The name as it is: the hook only comes with the printed titles.
fn plain_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title on a printed line of the signal's path: it starts at a node and ends in an arrow
/// towards the next section.
fn flow_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title_text(c, t, s, s.rect.x0, t.text);
    let y = s.rect.y0 + 10.5;
    let end = s.rect.x1;
    c.stroke_with(
        Line::new(pt(s.rect.x0 + 3.0, y), pt(end - 4.0, y)),
        1.4,
        PRINT,
    );
    c.fill_with(Circle::new(pt(s.rect.x0 + 2.0, y), 2.4), SIGNAL);
    let mut head = BezPath::new();
    head.move_to(pt(end, y));
    head.line_to(pt(end - 6.0, y - 3.2));
    head.line_to(pt(end - 6.0, y + 3.2));
    head.close_path();
    c.fill(&head.into(), &solid(SIGNAL));
}

/// A socket: a nut, its bore and the plug if one is in it.
fn jack(c: &mut DisplayList, at: Point, plug: Option<Color>) {
    c.fill_with(
        Circle::new(at, 7.6),
        vgrad(
            at.y - 7.6,
            at.y + 7.6,
            rgb(0xf6, 0xf7, 0xf8),
            rgb(0x60, 0x64, 0x68),
        ),
    );
    c.fill_with(Circle::new(at, 4.2), rgb(0x0c, 0x0d, 0x0e));
    if let Some(color) = plug {
        c.fill_with(Circle::new(at, 4.8), color);
        c.fill_with(
            Circle::new(at - Vec2::new(1.4, 1.6), 1.4),
            with_alpha(Color::WHITE, 0.6),
        );
    }
}

/// The voice as a block diagram down the column, three oscillators to the output, and two sockets
/// with a lead between them at the foot.
fn signal_path(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    // A short panel keeps the sockets alone.
    let patch = area.y1 - (h * 0.12).min(78.0);
    let cx = area.center().x;
    if h > 300.0 {
        let y = |f: f64| area.y0 + 14.0 + f * (patch - area.y0 - 38.0);
        let mut lines = BezPath::new();
        // Three oscillators side by side, into one mixer.
        let xs = [cx - 26.0, cx, cx + 26.0];
        for x in xs {
            lines.move_to(pt(x, y(0.0) + 12.0));
            lines.line_to(pt(x, y(0.09)));
            lines.line_to(pt(cx, y(0.14)));
        }
        lines.move_to(pt(cx, y(0.14)));
        lines.line_to(pt(cx, y(1.0)));
        // The envelope reaches in from the side, the low oscillator from the other.
        lines.move_to(pt(area.x0 + 14.0, y(0.54)));
        lines.line_to(pt(area.x0 + 14.0, y(0.45)));
        lines.line_to(pt(cx - 12.0, y(0.45)));
        lines.move_to(pt(area.x1 - 14.0, y(0.68)));
        lines.line_to(pt(area.x1 - 14.0, y(0.77)));
        lines.line_to(pt(cx + 12.0, y(0.77)));
        c.stroke(&lines.into(), &Stroke::new(1.6), &solid(SIGNAL));
        let mut blocks = BezPath::new();
        for x in xs {
            blocks.extend(Circle::new(pt(x, y(0.0)), 11.0).path_elements(0.1));
        }
        for (f, r) in [(0.19, 11.0), (0.92, 14.0)] {
            blocks.extend(Circle::new(pt(cx, y(f)), r).path_elements(0.1));
        }
        for f in [0.32, 0.45] {
            blocks.extend(
                Rect::new(cx - 17.0, y(f) - 13.0, cx + 17.0, y(f) + 13.0).path_elements(0.1),
            );
        }
        // The amplifier, a triangle pointing down the path.
        blocks.move_to(pt(cx - 18.0, y(0.73)));
        blocks.line_to(pt(cx + 18.0, y(0.73)));
        blocks.line_to(pt(cx, y(0.81)));
        blocks.close_path();
        for at in [
            pt(area.x0 + 14.0, y(0.54) + 9.0),
            pt(area.x1 - 14.0, y(0.68) - 9.0),
        ] {
            blocks.extend(Circle::new(at, 9.0).path_elements(0.1));
        }
        let blocks: crate::canvas::Geom = blocks.into();
        c.fill(&blocks, &solid(rgb(0xe8, 0xea, 0xe9)));
        c.stroke(&blocks, &Stroke::new(1.5), &solid(PRINT));
        let mut signs = BezPath::new();
        // A saw, a square and a sine in the oscillators.
        let saw = pt(xs[0], y(0.0));
        signs.move_to(saw + Vec2::new(-6.0, 4.0));
        signs.line_to(saw + Vec2::new(4.0, -5.0));
        signs.line_to(saw + Vec2::new(4.0, 4.0));
        let square = pt(xs[1], y(0.0));
        signs.move_to(square + Vec2::new(-6.0, 4.0));
        signs.line_to(square + Vec2::new(-6.0, -4.0));
        signs.line_to(square + Vec2::new(0.0, -4.0));
        signs.line_to(square + Vec2::new(0.0, 4.0));
        signs.line_to(square + Vec2::new(6.0, 4.0));
        for (at, k) in [
            (pt(xs[2], y(0.0)), 1.0),
            (pt(area.x1 - 14.0, y(0.68) - 9.0), 0.8),
        ] {
            signs.move_to(at + Vec2::new(-6.0, 0.0) * k);
            signs.curve_to(
                at + Vec2::new(-2.0, -10.0) * k,
                at + Vec2::new(2.0, 10.0) * k,
                at + Vec2::new(6.0, 0.0) * k,
            );
        }
        // The sum in the mixer.
        let mix = pt(cx, y(0.19));
        signs.move_to(mix - Vec2::new(6.0, 0.0));
        signs.line_to(mix + Vec2::new(6.0, 0.0));
        signs.move_to(mix - Vec2::new(0.0, 6.0));
        signs.line_to(mix + Vec2::new(0.0, 6.0));
        // The response of the filter, and of the second one.
        for (f, bump) in [(0.32, -9.0), (0.45, -4.0)] {
            let at = pt(cx, y(f));
            signs.move_to(at + Vec2::new(-12.0, -2.0));
            signs.line_to(at + Vec2::new(0.0, -2.0));
            signs.quad_to(at + Vec2::new(5.0, bump), at + Vec2::new(6.0, -2.0));
            signs.line_to(at + Vec2::new(12.0, 8.0));
        }
        // The envelope, and the loudspeaker rings of the output.
        let env = pt(area.x0 + 14.0, y(0.54) + 9.0);
        signs.move_to(env + Vec2::new(-6.0, 4.0));
        signs.line_to(env + Vec2::new(-3.0, -5.0));
        signs.line_to(env + Vec2::new(0.0, -1.0));
        signs.line_to(env + Vec2::new(3.0, -1.0));
        signs.line_to(env + Vec2::new(6.0, 4.0));
        signs.extend(Circle::new(pt(cx, y(0.92)), 8.0).path_elements(0.1));
        c.stroke(&signs.into(), &round_stroke(1.4), &solid(PRINT));
        c.fill_with(Circle::new(pt(cx, y(0.92)), 2.8), PRINT);
    }
    let left = pt(area.x0 + w * 0.24, patch + 8.0);
    let right = pt(area.x0 + w * 0.76, patch + 8.0);
    jack(c, left, None);
    jack(c, right, None);
    jack(c, pt(left.x, area.y1 - 10.0), None);
    let low = pt(right.x, area.y1 - 10.0);
    jack(c, low, None);
    let mut lead = BezPath::new();
    lead.move_to(left);
    lead.curve_to(
        left + Vec2::new(-10.0, 40.0),
        low + Vec2::new(-30.0, 14.0),
        low,
    );
    let lead: crate::canvas::Geom = lead.into();
    c.stroke(&lead, &round_stroke(4.4), &solid(LEAD));
    c.stroke(
        &lead,
        &round_stroke(1.0),
        &solid(with_alpha(Color::WHITE, 0.45)),
    );
    jack(c, left, Some(LEAD));
    jack(c, low, Some(LEAD));
}

/// A black pointer knob: a round foot drawn out to a beak that points at the value.
fn beak_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &scale_marks(at, 17.0, 19.6, 8).into(),
        &Stroke::new(1.0),
        &solid(t.text),
    );
    if let Some(arc) = value_arc(at, 17.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    let a = KNOB_START + n * KNOB_SWEEP;
    let dir = |turn: f64, r: f64| at + Vec2::new((a + turn).cos(), (a + turn).sin()) * r;
    let mut body = arc_path(at, 11.0, a + 0.75, std::f64::consts::TAU - 1.5);
    body.line_to(dir(-0.11, 16.0));
    body.line_to(dir(0.11, 16.0));
    body.close_path();
    let mut shadow = body.clone();
    shadow.apply_affine(vello::kurbo::Affine::translate((1.4, 2.8)));
    c.fill(&shadow.into(), &solid(with_alpha(Color::BLACK, 0.3)));
    c.fill(
        &body.into(),
        &vgrad(
            at.y - 14.0,
            at.y + 14.0,
            rgb(0x44, 0x47, 0x4c),
            rgb(0x0a, 0x0b, 0x0d),
        ),
    );
    c.stroke_with(Circle::new(at, 6.4), 1.0, with_alpha(Color::WHITE, 0.25));
    c.stroke(
        &Line::new(dir(0.0, 2.0), dir(0.0, 14.6)).into(),
        &round_stroke(1.9),
        &solid(t.knob_pointer),
    );
}

// Circuit: the board itself, gold on green.

/// The gold of the plating.
const GOLD: Color = rgb(0xec, 0xc2, 0x5a);
/// The white of the silkscreen.
const SILK: Color = rgb(0xf0, 0xf6, 0xee);
/// A trace under the mask.
const TRACE: Color = rgb(0x22, 0x80, 0x4a);

fn circuit() -> Look {
    let top = rgb(0x0b, 0x46, 0x2a);
    let mut t = skin_base(
        top,
        rgb(0x06, 0x2e, 0x1c),
        SILK,
        rgb(0xcf, 0xe4, 0xd0),
        rgb(0x08, 0x2c, 0x1a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xff, 0xe6, 0xa0);
    t.screw_dark = rgb(0x8a, 0x66, 0x20);
    t.bevel_light = Color::from_rgba8(190, 255, 190, 40);
    t.led_off = rgb(0x3c, 0x4c, 0x14);
    t.lcd = rgb(0x02, 0x14, 0x0c);
    t.button = rgb(0x10, 0x12, 0x10);
    t.name_size = 15.0;
    let style = PanelStyle {
        ears: Ears::Custom(edge_fingers),
        surface: Surface::Custom(routing),
        picture: Some(components),
        lettering: Lettering::Custom {
            caption: GOLD,
            name: plain_name,
            section: silk_title,
        },
        knobs: Knobs::Custom(trimmer_knob),
        windows: Windows::Custom(solder_frame),
        bar: GOLD,
        lcd_text: rgb(0x9c, 0xf8, 0x70),
        lcd_muted: rgb(0xd8, 0xb8, 0x60),
        button_text: SILK,
        ..crate::skin::gear_style()
    };
    Look::new(t, GOLD, style)
}

/// The board's edge connector: gold fingers in place of rack ears.
fn edge_fingers(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, rgb(0x06, 0x26, 0x18));
    let mut fingers = BezPath::new();
    let mut y = r.y0 + 24.0;
    while y < r.y1 - 22.0 {
        fingers
            .extend(RoundedRect::new(r.x0 + 2.5, y, r.x1 - 2.5, y + 5.0, 1.5).path_elements(0.1));
        y += 8.5;
    }
    c.fill(
        &fingers.into(),
        &Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                rgb(0x9a, 0x74, 0x28),
                rgb(0xf6, 0xd8, 0x80),
                rgb(0x9a, 0x74, 0x28),
            ]),
        ),
    );
}

/// Buses of traces crossing the board, bending at 45 degrees, and the vias that end them.
fn routing(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut traces = BezPath::new();
    let mut pads = BezPath::new();
    let mut y = r.y0 + 40.0;
    let mut i = 0u32;
    while y < r.y1 - 40.0 {
        let turn = r.x0 + r.width() * (0.2 + f64::from((i * 37) % 53) / 100.0);
        let drop = if i.is_multiple_of(2) { 34.0 } else { -28.0 };
        for k in 0..4u32 {
            let off = f64::from(k) * 5.0;
            let end = turn + f64::abs(drop) + 130.0 - off * 6.0;
            traces.move_to(pt(r.x0, y + off));
            traces.line_to(pt(turn - off, y + off));
            traces.line_to(pt(turn - off + f64::abs(drop), y + off + drop));
            traces.line_to(pt(end.min(r.x1), y + off + drop));
            pads.extend(Circle::new(pt(end.min(r.x1), y + off + drop), 1.8).path_elements(0.2));
        }
        y += 118.0;
        i += 1;
    }
    c.stroke(
        &traces.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(TRACE, 0.34)),
    );
    let mut vias = BezPath::new();
    for at in scatter(r, (r.area() / 9000.0) as u32, 61) {
        vias.extend(Circle::new(at, 1.8).path_elements(0.2));
    }
    c.fill(&pads.into(), &solid(with_alpha(GOLD, 0.3)));
    c.stroke(
        &vias.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(GOLD, 0.28)),
    );
}

/// A piece of the board under the name: a chip with its legs, resistors, capacitors and the gold
/// runs that join them.
fn components(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |x: f64, y: f64| pt(area.x0 + x * w, area.y0 + y * h);
    let cx = area.center().x;
    let tall = h > 300.0;
    let mut runs = BezPath::new();
    let mut pads: Vec<Point> = Vec::new();
    // Runs down the column, each with one bend.
    for (x0, x1, bend) in [
        (0.1, 0.2, 0.3),
        (0.22, 0.1, 0.62),
        (0.78, 0.9, 0.22),
        (0.9, 0.8, 0.7),
    ] {
        runs.move_to(at(x0, 0.02));
        runs.line_to(at(x0, bend));
        runs.line_to(at(x1, bend + (x1 - x0).abs() * w / h));
        runs.line_to(at(x1, 0.98));
        pads.push(at(x0, 0.02));
        pads.push(at(x1, 0.98));
    }
    c.stroke(&runs.into(), &round_stroke(2.2), &solid(GOLD));
    // The big chip: its legs, its black body, the mark of pin one.
    let chip_h = (h * 0.2).clamp(18.0, 130.0);
    let chip = Rect::new(
        cx - 17.0,
        area.y0 + h * 0.36,
        cx + 17.0,
        area.y0 + h * 0.36 + chip_h,
    );
    let mut legs = BezPath::new();
    let mut y = chip.y0 + 6.0;
    while y < chip.y1 - 3.0 {
        for (from, to) in [(chip.x0 - 8.0, chip.x0), (chip.x1, chip.x1 + 8.0)] {
            legs.move_to(pt(from, y));
            legs.line_to(pt(to, y));
        }
        y += 9.0;
    }
    c.stroke(
        &legs.into(),
        &Stroke::new(3.6),
        &solid(rgb(0xd8, 0xdc, 0xd4)),
    );
    c.fill_with(
        RoundedRect::from_rect(chip + Vec2::new(2.0, 3.0), 3.0),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        RoundedRect::from_rect(chip, 3.0),
        vgrad(
            chip.y0,
            chip.y1,
            rgb(0x2c, 0x30, 0x30),
            rgb(0x10, 0x12, 0x12),
        ),
    );
    c.stroke_with(
        Circle::new(pt(chip.x0 + 8.0, chip.y0 + 8.0), 2.6),
        1.0,
        SILK,
    );
    if tall {
        // Resistors lying across, each with its bands.
        for (row, bands) in [
            (0.07, [rgb(0x8a, 0x46, 0x1c), rgb(0x10, 0x10, 0x10), LEAD]),
            (0.13, [rgb(0xe8, 0xc0, 0x20), rgb(0x7a, 0x3c, 0x9a), LEAD]),
            (0.19, [rgb(0x1c, 0x50, 0xb0), rgb(0x8a, 0x46, 0x1c), GOLD]),
        ] {
            let mid = at(0.5, row);
            c.stroke_with(
                Line::new(mid - Vec2::new(25.0, 0.0), mid + Vec2::new(25.0, 0.0)),
                1.6,
                rgb(0xd8, 0xdc, 0xd4),
            );
            c.fill_with(
                RoundedRect::new(mid.x - 15.0, mid.y - 6.0, mid.x + 15.0, mid.y + 6.0, 5.0),
                vgrad(
                    mid.y - 6.0,
                    mid.y + 6.0,
                    rgb(0xec, 0xd8, 0xac),
                    rgb(0xa8, 0x8c, 0x60),
                ),
            );
            for (i, band) in bands.into_iter().enumerate() {
                let x = mid.x - 8.0 + i as f64 * 6.0;
                c.stroke_with(Line::new(pt(x, mid.y - 6.0), pt(x, mid.y + 6.0)), 2.6, band);
            }
            pads.push(mid - Vec2::new(25.0, 0.0));
            pads.push(mid + Vec2::new(25.0, 0.0));
        }
        // Two tall capacitors seen from above, and a small one.
        for (x, y, r) in [(0.36, 0.67, 15.0), (0.64, 0.755, 15.0), (0.4, 0.84, 9.0)] {
            let mid = at(x, y);
            c.fill_with(
                Circle::new(mid + Vec2::new(2.0, 3.5), r),
                with_alpha(Color::BLACK, 0.4),
            );
            c.fill_with(
                Circle::new(mid, r),
                vgrad(
                    mid.y - r,
                    mid.y + r,
                    rgb(0x34, 0x60, 0xb8),
                    rgb(0x12, 0x20, 0x50),
                ),
            );
            c.fill_with(
                Circle::new(mid, r * 0.68),
                vgrad(
                    mid.y - r,
                    mid.y + r,
                    rgb(0xf0, 0xf2, 0xf4),
                    rgb(0x84, 0x8c, 0x94),
                ),
            );
            let mut vent = BezPath::new();
            vent.move_to(mid - Vec2::new(r * 0.45, 0.0));
            vent.line_to(mid + Vec2::new(r * 0.45, 0.0));
            vent.move_to(mid - Vec2::new(0.0, r * 0.45));
            vent.line_to(mid + Vec2::new(0.0, r * 0.45));
            c.stroke(
                &vent.into(),
                &Stroke::new(1.0),
                &solid(rgb(0x4a, 0x50, 0x58)),
            );
        }
        // A lit diode.
        let led = at(0.5, 0.93);
        c.fill_with(Circle::new(led, 12.0), with_alpha(LEAD, 0.35));
        c.fill_with(Circle::new(led, 6.0), rgb(0xff, 0x4a, 0x38));
        c.fill_with(
            Circle::new(led - Vec2::new(1.8, 2.0), 1.6),
            with_alpha(Color::WHITE, 0.8),
        );
        // The outlines the silkscreen prints around the parts.
        let mut outline = BezPath::new();
        outline.extend(chip.inflate(13.0, 6.0).path_elements(0.1));
        outline.extend(Circle::new(at(0.36, 0.67), 18.0).path_elements(0.1));
        outline.extend(Circle::new(at(0.64, 0.755), 18.0).path_elements(0.1));
        c.stroke(
            &outline.into(),
            &Stroke::new(0.8),
            &solid(with_alpha(SILK, 0.75)),
        );
    }
    let mut rings = BezPath::new();
    for p in pads {
        rings.extend(Circle::new(p, 2.8).path_elements(0.1));
    }
    let rings: crate::canvas::Geom = rings.into();
    c.fill(&rings, &solid(rgb(0x04, 0x20, 0x12)));
    c.stroke(&rings, &Stroke::new(2.0), &solid(GOLD));
}

/// A title in silkscreen, its rule a gold run that drops to a via at each end.
fn silk_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title_text(c, t, s, s.rect.x0, SILK);
    let y = s.rect.y0 + 10.5;
    let (a, b) = (s.rect.x0, s.rect.x1);
    let mut run = BezPath::new();
    run.move_to(pt(a + 2.0, y));
    run.line_to(pt(b - 6.0, y));
    run.line_to(pt(b - 2.0, y - 4.0));
    c.stroke(&run.into(), &Stroke::new(1.3), &solid(GOLD));
    let mut vias = BezPath::new();
    for at in [pt(a + 2.0, y), pt(b - 2.0, y - 4.0)] {
        vias.extend(Circle::new(at, 2.2).path_elements(0.1));
    }
    let vias: crate::canvas::Geom = vias.into();
    c.fill(&vias, &solid(rgb(0x04, 0x20, 0x12)));
    c.stroke(&vias, &Stroke::new(1.4), &solid(GOLD));
}

/// A gold trimmer on its ring of plating, turned by a slot.
fn trimmer_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    // The plated dots of the scale, then the value as a gold run over them.
    c.stroke(
        &scale_marks(at, 17.4, 18.8, 10).into(),
        &Stroke::new(1.8),
        &solid(with_alpha(SILK, 0.6)),
    );
    if let Some(arc) = value_arc(at, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 2.8), 13.0),
        with_alpha(Color::BLACK, 0.45),
    );
    // A black body with a brass screw head in it.
    c.fill_with(
        Circle::new(at, 13.0),
        vgrad(
            at.y - 13.0,
            at.y + 13.0,
            rgb(0x34, 0x38, 0x38),
            rgb(0x0a, 0x0c, 0x0c),
        ),
    );
    c.fill_with(
        Circle::new(at, 8.8),
        vgrad(
            at.y - 8.8,
            at.y + 8.8,
            rgb(0xff, 0xea, 0xa8),
            rgb(0xa4, 0x78, 0x24),
        ),
    );
    let slot = Line::new(on_sweep(at, -7.4, n), on_sweep(at, 7.4, n));
    c.stroke(
        &slot.into(),
        &Stroke::new(2.2),
        &solid(rgb(0x30, 0x22, 0x08)),
    );
    c.stroke(
        &Line::new(on_sweep(at, 8.4, n), on_sweep(at, 12.8, n)).into(),
        &round_stroke(2.6),
        &solid(SILK),
    );
}

/// A gold edge with a pad at each corner, like a footprint.
fn solder_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 1.0, GOLD);
    let mut pads = BezPath::new();
    for p in [
        pt(r.x0, r.y0),
        pt(r.x1, r.y0),
        pt(r.x0, r.y1),
        pt(r.x1, r.y1),
    ] {
        pads.extend(Circle::new(p, 2.0).path_elements(0.2));
    }
    c.fill(&pads.into(), &solid(GOLD));
}

// Laboratory: a cream enamelled bench instrument of the sixties.

/// The orange of the trim and the needle.
const ORANGE: Color = rgb(0xd4, 0x56, 0x0c);
/// The orange dark enough to be read on cream.
const RUSTED: Color = rgb(0x8a, 0x36, 0x00);
/// The brown of the bakelite and the printing.
const BAKELITE: Color = rgb(0x32, 0x1e, 0x12);
/// The cream of the dials.
const DIAL: Color = rgb(0xfb, 0xf4, 0xdc);

fn laboratory() -> Look {
    let top = rgb(0xf0, 0xe4, 0xc4);
    let mut t = skin_base(
        top,
        rgb(0xdc, 0xca, 0x9e),
        BAKELITE,
        rgb(0x46, 0x2e, 0x1e),
        rgb(0x8c, 0x3c, 0x0c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.ink = BAKELITE;
    t.lcd = rgb(0x1e, 0x14, 0x0c);
    t.button = BAKELITE;
    t.led_off = rgb(0x9a, 0x52, 0x2a);
    t.name_size = 16.0;
    let style = PanelStyle {
        ears: Ears::Custom(orange_cheek),
        surface: Surface::Custom(enamel_stripes),
        picture: Some(meters),
        lettering: Lettering::Custom {
            caption: RUSTED,
            name: plain_name,
            section: plaque_title,
        },
        knobs: Knobs::Custom(dial_knob),
        windows: Windows::Custom(chrome_frame),
        bar: ORANGE,
        lcd_text: rgb(0xff, 0x9c, 0x44),
        lcd_muted: rgb(0xe4, 0xc8, 0x90),
        button_text: DIAL,
        ..crate::skin::gear_style()
    };
    // The trim orange, a shade deeper where cream is written on it.
    Look::new(t, rgb(0xa8, 0x40, 0x02), style)
}

/// A side of the case sprayed orange, rounded at the fold.
fn orange_cheek(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let crown = if left { 0.3 } else { 0.7 };
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                (0.0, rgb(0x8a, 0x34, 0x04)),
                (crown, rgb(0xf0, 0x7c, 0x2c)),
                (1.0, rgb(0x9c, 0x3c, 0x06)),
            ]),
        ),
    );
}

/// The gloss of the enamel and the two stripes of trim along the head of the case.
fn enamel_stripes(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.fill_with(Rect::new(r.x0, r.y0, r.x1, r.y0 + 4.0), ORANGE);
    c.fill_with(Rect::new(r.x0, r.y0 + 5.5, r.x1, r.y0 + 7.0), ORANGE);
    let gloss = Rect::new(r.x0, r.y0 + 7.0, r.x1, r.y0 + r.height().min(130.0));
    c.fill_with(
        gloss,
        vgrad(
            gloss.y0,
            gloss.y1,
            with_alpha(Color::WHITE, 0.35),
            with_alpha(Color::WHITE, 0.0),
        ),
    );
    let mut speckle = BezPath::new();
    for at in scatter(r, (r.area() / 1500.0) as u32, 67) {
        speckle.move_to(at);
        speckle.line_to(at + Vec2::new(0.8, 0.0));
    }
    c.stroke(
        &speckle.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(BAKELITE, 0.14)),
    );
}

/// A round meter in a chrome bezel, its needle at `value` of its quarter turn.
fn gauge(c: &mut DisplayList, at: Point, r: f64, value: f64) {
    c.fill_with(
        Circle::new(at + Vec2::new(1.5, 3.5), r),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(at, r),
        Brush::Gradient(
            Gradient::new_linear(at - Vec2::new(r, r), at + Vec2::new(r, r)).with_stops([
                rgb(0xff, 0xff, 0xff),
                rgb(0x8c, 0x8a, 0x84),
                rgb(0xe0, 0xdc, 0xd0),
                rgb(0x4a, 0x46, 0x40),
            ]),
        ),
    );
    c.fill_with(Circle::new(at, r * 0.82), DIAL);
    // The scale lies over a pivot set low on the face.
    let pivot = at + Vec2::new(0.0, r * 0.3);
    let (from, sweep) = (std::f64::consts::PI * 1.22, std::f64::consts::PI * 0.56);
    let toward = |k: f64, len: f64| {
        let a = from + sweep * k;
        pivot + Vec2::new(a.cos(), a.sin()) * len
    };
    c.stroke(
        &arc_path(pivot, r * 0.8, from + sweep * 0.72, sweep * 0.28).into(),
        &Stroke::new(r * 0.11),
        &solid(rgb(0xc4, 0x2a, 0x1c)),
    );
    let mut scale = BezPath::new();
    for i in 0..=10u32 {
        let k = f64::from(i) / 10.0;
        scale.move_to(toward(k, r * if i % 5 == 0 { 0.68 } else { 0.76 }));
        scale.line_to(toward(k, r * 0.88));
    }
    c.stroke(&scale.into(), &Stroke::new(0.9), &solid(BAKELITE));
    c.stroke(
        &Line::new(pivot, toward(value, r * 0.86)).into(),
        &round_stroke(1.6),
        &solid(ORANGE),
    );
    c.fill_with(Circle::new(pivot, r * 0.13), BAKELITE);
    // The dome of glass over the face.
    c.stroke(
        &arc_path(at, r * 0.68, std::f64::consts::PI * 1.02, 1.1).into(),
        &round_stroke(2.0),
        &solid(with_alpha(Color::WHITE, 0.8)),
    );
}

/// The bench's meters down the column: the large one, two small ones, a jewel lamp, the orange
/// stripes and the louvres of a warm case.
fn meters(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let cx = area.center().x;
    let big = (w * 0.47).min(h * 0.46);
    gauge(c, pt(cx, area.y0 + big + 6.0), big, 0.62);
    if h < 300.0 {
        return;
    }
    let mut y = area.y0 + big * 2.0 + 30.0;
    for (color, lit) in [
        (rgb(0xc4, 0x2a, 0x1c), true),
        (rgb(0x2c, 0x80, 0x50), false),
    ] {
        let at = pt(if lit { cx - 17.0 } else { cx + 17.0 }, y);
        c.fill_with(Circle::new(at, 9.0), rgb(0x9c, 0x98, 0x90));
        c.fill_with(Circle::new(at, 6.6), color);
        if lit {
            c.fill_with(Circle::new(at, 14.0), with_alpha(ORANGE, 0.22));
        }
        c.fill_with(
            Circle::new(at - Vec2::new(2.0, 2.2), 2.0),
            with_alpha(Color::WHITE, 0.85),
        );
    }
    y += 26.0;
    for (i, thick) in [9.0, 5.0, 2.5].into_iter().enumerate() {
        let yy = y + [0.0, 12.0, 20.0][i];
        c.fill_with(Rect::new(area.x0, yy, area.x1, yy + thick), ORANGE);
    }
    y += 40.0;
    let small = w * 0.34;
    for (value, dx) in [(0.3, -3.0), (0.82, 3.0)] {
        y += small;
        gauge(c, pt(cx + dx, y), small, value);
        y += small + 16.0;
    }
    // A strip-chart recorder, its pen drawing the last few seconds in orange.
    let paper = Rect::new(
        cx - 31.0,
        y + 2.0,
        cx + 31.0,
        (y + 150.0).min(area.y1 - 100.0),
    );
    if paper.height() > 40.0 {
        c.fill_with(paper.inflate(4.0, 6.0), BAKELITE);
        c.fill_with(paper, DIAL);
        let mut ruled = BezPath::new();
        let mut x = paper.x0 + 10.0;
        while x < paper.x1 - 2.0 {
            ruled.move_to(pt(x, paper.y0));
            ruled.line_to(pt(x, paper.y1));
            x += 10.5;
        }
        let mut yy = paper.y0 + 10.0;
        while yy < paper.y1 - 2.0 {
            ruled.move_to(pt(paper.x0, yy));
            ruled.line_to(pt(paper.x1, yy));
            yy += 10.5;
        }
        c.stroke(
            &ruled.into(),
            &Stroke::new(0.6),
            &solid(with_alpha(BAKELITE, 0.25)),
        );
        let mut trace = BezPath::new();
        for i in 0..=40u32 {
            let f = f64::from(i) / 40.0;
            let swing = (f * 26.0).sin() * (1.0 - f * 0.7) + 0.35 * (f * 9.0).sin();
            let p = pt(cx + swing * 18.0, paper.y0 + f * paper.height());
            if i == 0 {
                trace.move_to(p);
            } else {
                trace.line_to(p);
            }
        }
        c.stroke(&trace.into(), &round_stroke(1.6), &solid(ORANGE));
        y = paper.y1 + 6.0;
    }
    let (mut slots, mut lips) = (BezPath::new(), BezPath::new());
    let mut yy = area.y1 - 10.0;
    for _ in 0..12 {
        if yy < y + 10.0 {
            break;
        }
        slots.move_to(pt(cx - 25.0, yy));
        slots.line_to(pt(cx + 25.0, yy));
        lips.move_to(pt(cx - 25.0, yy + 2.6));
        lips.line_to(pt(cx + 25.0, yy + 2.6));
        yy -= 10.0;
    }
    c.stroke(&slots.into(), &round_stroke(3.6), &solid(BAKELITE));
    c.stroke(
        &lips.into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::WHITE, 0.8)),
    );
}

/// A title beside an orange tab, over a double rule.
fn plaque_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title_text(c, t, s, s.rect.x0, BAKELITE);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 2.2, ORANGE);
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 2.6), pt(s.rect.x1, y + 2.6)),
        0.8,
        BAKELITE,
    );
}

/// A small meter for a knob: a cream scale plate, a brown bakelite boss and an orange needle.
fn dial_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.fill_with(
        Circle::new(at + Vec2::new(1.4, 3.0), 17.6),
        with_alpha(Color::BLACK, 0.22),
    );
    c.fill_with(
        Circle::new(at, 17.6),
        vgrad(
            at.y - 17.6,
            at.y + 17.6,
            rgb(0xff, 0xff, 0xff),
            rgb(0x74, 0x70, 0x68),
        ),
    );
    c.fill_with(Circle::new(at, 15.8), DIAL);
    c.stroke(
        &scale_marks(at, 12.6, 15.0, 10).into(),
        &Stroke::new(0.8),
        &solid(BAKELITE),
    );
    if let Some(arc) = value_arc(at, 13.8, n, bipolar) {
        c.stroke(
            &arc.into(),
            &Stroke::new(3.0),
            &solid(with_alpha(accent, 0.75)),
        );
    }
    c.fill_with(
        Circle::new(at, 9.0),
        vgrad(
            at.y - 9.0,
            at.y + 9.0,
            rgb(0x6a, 0x44, 0x2c),
            rgb(0x1c, 0x0e, 0x06),
        ),
    );
    c.stroke(
        &Line::new(on_sweep(at, 0.0, n), on_sweep(at, 15.0, n)).into(),
        &round_stroke(2.4),
        &solid(ORANGE),
    );
    c.fill_with(Circle::new(at, 3.0), DIAL);
}

/// A chrome surround with rounded corners.
fn chrome_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.8), 6.0),
        2.6,
        vgrad(r.y0, r.y1, rgb(0x6c, 0x66, 0x5c), rgb(0xff, 0xff, 0xff)),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.8), 7.0),
        0.8,
        with_alpha(BAKELITE, 0.6),
    );
}
