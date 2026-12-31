//! The skins of the Modulation: Hardware, Synthwave and Kaleidoscope.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Display, Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, rgb, skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.modulation";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Kaleidoscope => Some(kaleidoscope()),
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

// Hardware: turquoise enamel with white print.

/// The white of the print and of the bakelite.
const WHITE: Color = rgb(0xf6, 0xfa, 0xf2);
/// The deep teal of lettering on white.
const DEEP: Color = rgb(0x06, 0x36, 0x3a);

fn hardware() -> Look {
    let top = rgb(0x0e, 0x74, 0x78);
    let mut t = skin_base(
        top,
        rgb(0x07, 0x54, 0x5c),
        rgb(0xff, 0xff, 0xff),
        rgb(0xe8, 0xfa, 0xf4),
        rgb(0x05, 0x40, 0x46),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    // A paler amber: the body is a mid tone.
    t.warning = rgb(0xff, 0xee, 0xb4);
    t.screw_light = WHITE;
    t.screw_dark = rgb(0x6c, 0x90, 0x8c);
    t.lcd = rgb(0xee, 0xf2, 0xe4);
    t.button = WHITE;
    t.led_off = rgb(0xb8, 0xc8, 0xc0);
    t.knob_track = DEEP;
    let mut style = PanelStyle {
        surface: Surface::Custom(enamel_print),
        lettering: Lettering::Custom {
            caption: WHITE,
            name: enamel_name,
            section: diamond_title,
        },
        knobs: Knobs::Custom(white_knob),
        windows: Windows::Custom(white_rim),
        button: Some(white_key),
        lcd_text: DEEP,
        lcd_muted: rgb(0x2c, 0x5c, 0x5c),
        button_text: DEEP,
        ..crate::skin::gear_style()
    };
    style.display = Display {
        series: [
            rgb(0x08, 0x60, 0x66),
            rgb(0xa8, 0x34, 0x10),
            rgb(0x1c, 0x5c, 0x1c),
            rgb(0x6c, 0x1c, 0x7c),
            rgb(0x8c, 0x0c, 0x3c),
            rgb(0x5c, 0x46, 0x00),
        ],
        rule: style.lcd_muted.with_alpha(0.45),
    };
    Look::new(t, rgb(0xff, 0xf0, 0xc0), style)
}

/// Gloss enamel, two white pinstripes, and at the free end the three waves printed.
fn enamel_print(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    c.fill_with(
        Rect::new(r.x0, 0.0, r.x1, h * 0.42),
        vgrad(
            0.0,
            h * 0.42,
            with_alpha(Color::WHITE, 0.06),
            with_alpha(Color::WHITE, 0.0),
        ),
    );
    let mut stripes = BezPath::new();
    for y in [3.0, h - 3.5] {
        stripes.move_to(pt(r.x0 + 4.0, y));
        stripes.line_to(pt(r.x1 - 4.0, y));
    }
    c.stroke(
        &stripes.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(WHITE, 0.55)),
    );
    let folded = h < 60.0;
    if folded {
        let mut wave = BezPath::new();
        let x0 = r.x1 - 420.0;
        wave.move_to(pt(x0, h / 2.0));
        let mut x = x0;
        let mut up = -1.0;
        while x < r.x1 - 40.0 {
            wave.quad_to(pt(x + 20.0, h / 2.0 + up * h * 0.55), pt(x + 40.0, h / 2.0));
            x += 40.0;
            up = -up;
        }
        c.stroke(
            &wave.into(),
            &round_stroke(2.0),
            &solid(with_alpha(WHITE, 0.75)),
        );
        return;
    }
    // A sine, a triangle and a square, one over the other in the free column.
    let x = r.x1 - 45.0;
    let w = 34.0;
    let mut waves = BezPath::new();
    let y = 34.0;
    waves.move_to(pt(x, y));
    waves.curve_to(
        pt(x + w * 0.17, y - 17.0),
        pt(x + w * 0.33, y - 17.0),
        pt(x + w * 0.5, y),
    );
    waves.curve_to(
        pt(x + w * 0.67, y + 17.0),
        pt(x + w * 0.83, y + 17.0),
        pt(x + w, y),
    );
    let y = 76.0;
    waves.move_to(pt(x, y));
    waves.line_to(pt(x + w * 0.25, y - 12.0));
    waves.line_to(pt(x + w * 0.75, y + 12.0));
    waves.line_to(pt(x + w, y));
    let y = 118.0;
    waves.move_to(pt(x, y));
    waves.line_to(pt(x, y - 11.0));
    waves.line_to(pt(x + w * 0.5, y - 11.0));
    waves.line_to(pt(x + w * 0.5, y + 11.0));
    waves.line_to(pt(x + w, y + 11.0));
    waves.line_to(pt(x + w, y));
    c.stroke(&waves.into(), &round_stroke(2.6), &solid(WHITE));
    let mut rules = BezPath::new();
    for y in [13.0, 55.0, 97.0, 139.0] {
        rules.move_to(pt(x - 4.0, y));
        rules.line_to(pt(x + w + 4.0, y));
    }
    c.stroke(
        &rules.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(WHITE, 0.45)),
    );
}

/// The name in white, raised by a dark edge.
fn enamel_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.8, 1.2);
    under.color = DEEP;
    let mut over = run;
    over.color = t.text;
    c.text(&under);
    c.text(&over);
}

/// A title over a double white rule.
fn diamond_title(c: &mut DisplayList, t: &Theme, s: &Section) {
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
    for (dy, width) in [(9.4, 1.4), (11.8, 0.6)] {
        c.stroke_with(
            Line::new(pt(r.x0, r.y0 + dy), pt(r.x1, r.y0 + dy)),
            width,
            with_alpha(WHITE, 0.8),
        );
    }
}

/// A white bakelite knob with a teal dimple, and a teal pointer.
fn white_knob(c: &mut DisplayList, _: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(center, 16.8, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(2.4),
        &solid(DEEP),
    );
    if let Some(arc) = value_arc(center, 16.8, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.8), 13.4),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        Circle::new(center, 13.4),
        vgrad(
            center.y - 13.4,
            center.y + 13.4,
            rgb(0xff, 0xff, 0xff),
            rgb(0xbc, 0xd0, 0xca),
        ),
    );
    c.fill_with(Circle::new(center, 6.0), rgb(0x1c, 0x8c, 0x8c));
    c.stroke(
        &Line::new(on(center, 6.0, n), on(center, 12.4, n)).into(),
        &round_stroke(2.6),
        &solid(DEEP),
    );
}

/// A window in a broad white rim.
fn white_rim(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(0.4), 4.0), 2.4, WHITE);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-1.4), 5.0),
        0.8,
        with_alpha(DEEP, 0.8),
    );
}

/// A white key.
fn white_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.6), 3.0),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
}

// Synthwave: two neon ribbons twisted round one another over a horizon.

/// The two ribbons.
const RIBBONS: [Color; 2] = [rgb(0x4c, 0xd8, 0xff), rgb(0xff, 0x4c, 0xc0)];

fn synthwave() -> Look {
    let top = rgb(0x0c, 0x08, 0x2e);
    let mut t = skin_base(
        top,
        rgb(0x16, 0x04, 0x30),
        rgb(0xf6, 0xf0, 0xff),
        rgb(0xd4, 0xcc, 0xf6),
        rgb(0x08, 0x05, 0x1a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xb8, 0xb0, 0xe8);
    t.screw_dark = rgb(0x3c, 0x34, 0x74);
    t.knob_top = rgb(0x2a, 0x1e, 0x66);
    t.knob_bottom = rgb(0x0a, 0x06, 0x22);
    t.led_off = rgb(0x38, 0x28, 0x6c);
    t.lcd = rgb(0x04, 0x02, 0x10);
    t.button = rgb(0x14, 0x0c, 0x38);
    t.name_size = 16.0;
    let violet = rgb(0xa8, 0x84, 0xff);
    let mut style = PanelStyle {
        ears: Ears::Neon(violet),
        surface: Surface::Custom(neon_helix),
        lettering: Lettering::Neon {
            title: rgb(0x8c, 0xd0, 0xff),
            shadow: rgb(0x80, 0x3c, 0xf0),
        },
        knobs: Knobs::Rimmed,
        windows: Windows::Outline(violet),
        lcd_text: rgb(0x8c, 0xe0, 0xff),
        lcd_muted: rgb(0x9c, 0x88, 0xe0),
        button_text: rgb(0xf6, 0xf0, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0x6c, 0xd8, 0xff);
    style.display.series[1] = rgb(0xff, 0x6c, 0xc8);
    style.display.rule = with_alpha(violet, 0.4);
    Look::new(t, violet, style)
}

/// A double helix of light running the height of the free end, the glow of a horizon behind.
fn neon_helix(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    // A point `u` along the axis of the helix and `v` across it.
    let at = |u: f64, v: f64| {
        if folded {
            pt(r.x1 - 420.0 + u, h * 0.5 + v)
        } else {
            pt(r.x1 - 30.0 + v, u)
        }
    };
    let (length, swing, turn) = if folded {
        (400.0, h * 0.34, 90.0)
    } else {
        (h, 21.0, 76.0)
    };
    if !folded {
        let horizon = h * 0.66;
        c.push_clip(&Rect::new(r.x1 - 60.0, 0.0, r.x1, h).into());
        for (wide, tall, alpha) in [(30.0, 40.0, 0.10), (27.0, 24.0, 0.14), (22.0, 12.0, 0.24)] {
            c.fill_with(
                Ellipse::new(pt(r.x1 - 30.0, horizon), (wide, tall), 0.0),
                with_alpha(rgb(0xc0, 0x3c, 0xf0), alpha),
            );
        }
        c.pop_clip();
        let line = Line::new(pt(r.x1 - 58.0, horizon), pt(r.x1 - 2.0, horizon));
        for (width, alpha) in [(4.0, 0.3), (1.2, 0.9)] {
            c.stroke_with(
                line,
                width,
                Brush::Gradient(
                    Gradient::new_linear(pt(r.x1 - 58.0, 0.0), pt(r.x1 - 2.0, 0.0)).with_stops([
                        with_alpha(RIBBONS[1], 0.0),
                        with_alpha(RIBBONS[1], alpha),
                        with_alpha(RIBBONS[1], 0.0),
                    ]),
                ),
            );
        }
    }
    // Each ribbon by half turns: the ones going away first, then those coming forward.
    let mut back: [BezPath; 2] = Default::default();
    let mut front: [BezPath; 2] = Default::default();
    let halves = (length / (turn * 0.5)).ceil() as i32 + 1;
    for half in 0..=halves {
        let start = (f64::from(half) - 0.5) * turn * 0.5;
        for strand in 0..2 {
            let sign = if strand == 0 { 1.0 } else { -1.0 };
            let forward = (half % 2 == 0) == (strand == 0);
            let path = if forward {
                &mut front[strand]
            } else {
                &mut back[strand]
            };
            for i in 0..=12u32 {
                let u = start + turn * 0.5 * f64::from(i) / 12.0;
                let v = sign * swing * (std::f64::consts::TAU * u / turn).sin();
                if i == 0 {
                    path.move_to(at(u, v));
                } else {
                    path.line_to(at(u, v));
                }
            }
        }
    }
    let clip = if folded {
        Rect::new(r.x1 - 420.0, 0.0, r.x1 - 20.0, h)
    } else {
        Rect::new(r.x1 - 60.0, 0.0, r.x1, h)
    };
    c.push_clip(&clip.into());
    for (path, color) in back.into_iter().zip(RIBBONS) {
        c.stroke(
            &path.into(),
            &round_stroke(5.0),
            &solid(mix(color, rgb(0x14, 0x04, 0x30), 0.45)),
        );
    }
    for (path, color) in front.into_iter().zip(RIBBONS) {
        let path: crate::canvas::Geom = path.into();
        c.stroke(&path, &round_stroke(14.0), &solid(with_alpha(color, 0.22)));
        c.stroke(&path, &round_stroke(7.0), &solid(color));
        c.stroke(
            &path,
            &round_stroke(1.8),
            &solid(mix(color, Color::WHITE, 0.8)),
        );
    }
    c.pop_clip();
}

// Kaleidoscope: mirrored facets in jewel colours.

/// Ruby, sapphire, emerald, topaz and amethyst.
const JEWELS: [Color; 5] = [
    rgb(0xd4, 0x14, 0x50),
    rgb(0x1c, 0x54, 0xd8),
    rgb(0x08, 0x98, 0x6c),
    rgb(0xf0, 0xa0, 0x14),
    rgb(0x8c, 0x2c, 0xc4),
];
/// The lead between the facets.
const LEAD: Color = rgb(0x0a, 0x04, 0x12);

fn kaleidoscope() -> Look {
    let top = rgb(0x2a, 0x0e, 0x42);
    let mut t = skin_base(
        top,
        rgb(0x12, 0x06, 0x22),
        rgb(0xfc, 0xf4, 0xff),
        rgb(0xe4, 0xd4, 0xf2),
        rgb(0x0e, 0x04, 0x1a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xf8, 0xd8, 0x90);
    t.screw_dark = rgb(0x7c, 0x54, 0x20);
    t.lcd = rgb(0x0a, 0x04, 0x14);
    t.button = rgb(0x22, 0x0c, 0x34);
    t.led_off = rgb(0x50, 0x2c, 0x68);
    t.name_size = 16.0;
    let gold = rgb(0xff, 0xc8, 0x50);
    let mut style = PanelStyle {
        ears: Ears::Custom(jewel_ear),
        surface: Surface::Custom(mirrored_facets),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xc8, 0x50),
            name: jewel_name,
            section: jewel_title,
        },
        knobs: Knobs::Custom(cut_stone),
        windows: Windows::Custom(jewel_frame),
        lcd_text: gold,
        lcd_muted: rgb(0xbc, 0x9c, 0xdc),
        button_text: rgb(0xfc, 0xf4, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = gold;
    style.display.series[1] = rgb(0x40, 0xd8, 0xb0);
    Look::new(t, gold, style)
}

/// The free end seen through a kaleidoscope: rings of triangles, each sector the mirror of the
/// next; a few small shards strewn elsewhere.
fn mirrored_facets(c: &mut DisplayList, _: &Theme, r: Rect) {
    let h = r.height();
    let folded = h < 60.0;
    let eye = pt(r.x1 + 2.0, h * 0.5);
    let mut colors: [BezPath; 5] = Default::default();
    let mut lead = BezPath::new();
    let radii: &[f64] = if folded {
        &[12.0, 30.0, 66.0, 130.0, 220.0]
    } else {
        &[13.0, 30.0, 52.0, 58.0]
    };
    let sectors = 8u32;
    let step = std::f64::consts::PI / f64::from(sectors);
    let at = |a: f64, rad: f64| {
        let reach = if folded { 2.0 } else { 1.0 };
        let p = Vec2::new(a.cos() * rad * reach, a.sin() * rad * 1.3);
        eye + p
    };
    for s in 0..sectors {
        // From straight down, round through the left, to straight up.
        let a0 = std::f64::consts::FRAC_PI_2 + step * f64::from(s);
        let a1 = a0 + step;
        let am = a0 + step * 0.5;
        let mirrored = s % 2 == 1;
        for (ring, pair) in radii.windows(2).enumerate() {
            let (r0, r1) = (pair[0], pair[1]);
            let (edge, far) = if mirrored { (a1, a0) } else { (a0, a1) };
            for (tri, color) in [
                ([at(edge, r0), at(edge, r1), at(am, r1)], ring * 2),
                ([at(edge, r0), at(am, r1), at(far, r0)], ring * 2 + 3),
                ([at(far, r0), at(am, r1), at(far, r1)], ring + 1),
            ] {
                let path = &mut colors[color % 5];
                for p in [&mut *path, &mut lead] {
                    p.move_to(tri[0]);
                    p.line_to(tri[1]);
                    p.line_to(tri[2]);
                    p.close_path();
                }
            }
        }
    }
    for (path, color) in colors.into_iter().zip(JEWELS) {
        c.fill_with(path, with_alpha(color, 0.92));
    }
    c.stroke(&lead.into(), &Stroke::new(1.2), &solid(LEAD));
    // The stone at the heart of the figure.
    c.fill_with(Circle::new(eye, radii[0] - 1.5), rgb(0xff, 0xc8, 0x50));
    c.stroke_with(Circle::new(eye, radii[0] - 1.5), 1.6, LEAD);
    // Shards along the upper and lower edges.
    let mut shards: [BezPath; 2] = Default::default();
    for (i, p) in crate::skin_paint::scatter(r, (r.width() / 22.0) as u32, 29)
        .into_iter()
        .enumerate()
    {
        let y = if i % 2 == 0 { 3.0 } else { h - 4.0 };
        let p = pt(p.x, y);
        let path = &mut shards[i % 2];
        path.move_to(p + Vec2::new(-5.0, 0.0));
        path.line_to(p + Vec2::new(0.0, -3.0));
        path.line_to(p + Vec2::new(5.0, 0.0));
        path.line_to(p + Vec2::new(0.0, 3.0));
        path.close_path();
    }
    for (path, color) in shards.into_iter().zip([JEWELS[1], JEWELS[0]]) {
        c.fill_with(path, with_alpha(color, 0.55));
    }
}

/// A gold ear set with lozenges of stone.
fn jewel_ear(c: &mut DisplayList, _: &Theme, r: Rect, _: bool) {
    c.fill_with(r, LEAD);
    let cx = r.center().x;
    let mut stones: [BezPath; 2] = Default::default();
    let mut y = r.y0 + 10.0;
    let mut i = 0usize;
    while y < r.y1 {
        let p = &mut stones[i % 2];
        p.move_to(pt(cx, y - 10.0));
        p.line_to(pt(cx + 6.0, y));
        p.line_to(pt(cx, y + 10.0));
        p.line_to(pt(cx - 6.0, y));
        p.close_path();
        y += 20.0;
        i += 1;
    }
    for (path, color) in stones.into_iter().zip([JEWELS[4], JEWELS[2]]) {
        c.fill(&path.clone().into(), &solid(color));
        c.stroke(
            &path.into(),
            &Stroke::new(1.0),
            &solid(rgb(0xe0, 0xb0, 0x50)),
        );
    }
}

/// The name with a ruby and a sapphire reflection to either side.
fn jewel_name(c: &mut DisplayList, t: &Theme, run: TextRun) {
    for (d, color) in [
        (Vec2::new(-0.7, 0.0), JEWELS[1]),
        (Vec2::new(1.1, 0.9), JEWELS[0]),
    ] {
        let mut under = run.clone();
        under.pos += d;
        under.color = color;
        c.text(&under);
    }
    let mut over = run;
    over.color = t.text;
    c.text(&over);
}

/// A title over a rule of five colours.
fn jewel_title(c: &mut DisplayList, t: &Theme, s: &Section) {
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
    c.stroke_with(
        Line::new(pt(r.x0, r.y0 + 10.0), pt(r.x1, r.y0 + 10.0)),
        2.0,
        Brush::Gradient(Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops(JEWELS)),
    );
}

/// A round cut stone: eight facets round a table, the value in gold.
fn cut_stone(c: &mut DisplayList, _: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(center, 17.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.0),
        &solid(with_alpha(accent, 0.4)),
    );
    if let Some(arc) = value_arc(center, 17.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    let corner = |i: u32, rad: f64| {
        let a = (f64::from(i) + 0.5) * std::f64::consts::FRAC_PI_4;
        center + Vec2::new(a.cos(), a.sin()) * rad
    };
    let (mut pale, mut deep) = (BezPath::new(), BezPath::new());
    let mut table = BezPath::new();
    for i in 0..8u32 {
        let p = if i % 2 == 0 { &mut pale } else { &mut deep };
        p.move_to(corner(i, 14.0));
        p.line_to(corner(i + 1, 14.0));
        p.line_to(corner(i + 1, 8.6));
        p.line_to(corner(i, 8.6));
        p.close_path();
        if i == 0 {
            table.move_to(corner(i, 8.6));
        } else {
            table.line_to(corner(i, 8.6));
        }
    }
    table.close_path();
    c.fill_with(
        Circle::new(center + Vec2::new(0.8, 2.4), 13.6),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(pale, mix(JEWELS[4], Color::WHITE, 0.35));
    c.fill_with(deep, JEWELS[4]);
    c.fill_with(table, rgb(0x2c, 0x10, 0x44));
    c.stroke(
        &Line::new(on(center, 2.0, n), on(center, 12.6, n)).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// A window in a gold setting with a stone at each corner.
fn jewel_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.2), 2.0),
        1.4,
        rgb(0xe0, 0xac, 0x48),
    );
    let mut stones = BezPath::new();
    for p in [
        pt(r.x0, r.y0),
        pt(r.x1, r.y0),
        pt(r.x0, r.y1),
        pt(r.x1, r.y1),
    ] {
        stones.extend(Circle::new(p, 2.6).path_elements(0.1));
    }
    c.fill_with(stones, JEWELS[0]);
}
