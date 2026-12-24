//! The skins of the Graintable: Hardware, Ink and Storm.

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
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.graintable";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Ink => Some(ink()),
        SkinId::Storm => Some(storm()),
        _ => None,
    }
}

/// The point at `r` from `c` in the direction of the knob position `n`.
fn on_sweep(c: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    c + Vec2::new(a.cos(), a.sin()) * r
}

/// The part of the range a knob's value covers, in normalized positions.
fn span(n: f64, bipolar: bool) -> (f64, f64) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    (from.min(n), from.max(n))
}

/// The arc of radius `r` over the value of a knob; none at the rest position.
fn value_arc(c: Point, r: f64, n: f64, bipolar: bool) -> Option<BezPath> {
    let (a, b) = span(n, bipolar);
    (b - a > 1e-4).then(|| arc_path(c, r, KNOB_START + a * KNOB_SWEEP, (b - a) * KNOB_SWEEP))
}

/// A dot, as a stroke of no length with round caps, so many dots make one path.
fn dot(path: &mut BezPath, at: Point) {
    path.move_to(at);
    path.line_to(at + Vec2::new(0.01, 0.0));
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

// Hardware: petrol-blue enamel, cream knobs.

/// The cream of the knobs, the ends and the print.
const CREAM: Color = rgb(0xf3, 0xe8, 0xca);
/// The orange of the pointers and of the frame in use.
const TANGERINE: Color = rgb(0xff, 0xa2, 0x4c);
/// The deepest petrol.
const DEEP: Color = rgb(0x07, 0x24, 0x2c);

/// Petrol enamel with cream bakelite, a pinstripe and a scope that shows the wave table.
fn hardware() -> Look {
    let top = rgb(0x15, 0x4c, 0x58);
    let mut t = skin_base(
        top,
        rgb(0x0e, 0x3a, 0x46),
        CREAM,
        rgb(0xdc, 0xd8, 0xc2),
        rgb(0xd9, 0xcc, 0xaa),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xd8, 0xda, 0xd6);
    t.screw_dark = rgb(0x5c, 0x66, 0x66);
    t.knob_top = rgb(0xfb, 0xf3, 0xdc);
    t.knob_bottom = rgb(0xc8, 0xb8, 0x90);
    t.knob_track = rgb(0x05, 0x1a, 0x20);
    t.knob_pointer = DEEP;
    t.lcd = rgb(0x05, 0x1b, 0x22);
    t.button = rgb(0x08, 0x2a, 0x33);
    t.led_off = rgb(0x70, 0x44, 0x2c);
    let muted = rgb(0x9c, 0xbc, 0xb6);
    let mut style = PanelStyle {
        ears: Ears::Custom(cream_cheek),
        surface: Surface::Custom(pinstriped_enamel),
        picture: Some(table_scope),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xc6, 0x86),
            name: enamel_name,
            section: tabbed_title,
        },
        knobs: Knobs::Custom(bakelite_knob),
        fader: Some(bakelite_fader),
        windows: Windows::Custom(cream_bezel),
        lcd_text: rgb(0xff, 0xdc, 0x9c),
        lcd_muted: muted,
        button_text: CREAM,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0xf7, 0xe6, 0xb4);
    style.display.series[1] = TANGERINE;
    style.display.rule = with_alpha(muted, 0.45);
    Look::new(t, TANGERINE, style)
}

/// Gloss enamel with a fine cream stripe inside the edges.
fn pinstriped_enamel(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.fill_with(
        Rect::new(r.x0, r.y0, r.x1, r.y0 + 56.0),
        vgrad(
            r.y0,
            r.y0 + 56.0,
            with_alpha(Color::WHITE, 0.09),
            with_alpha(Color::WHITE, 0.0),
        ),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-2.5), 7.0),
        1.0,
        with_alpha(CREAM, 0.55),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-4.8), 5.0),
        0.5,
        with_alpha(CREAM, 0.3),
    );
}

/// A rounded cream end with a shadow down its inner side.
fn cream_cheek(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let (outer, inner) = if left { (r.x0, r.x1) } else { (r.x1, r.x0) };
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(outer, 0.0), pt(inner, 0.0)).with_stops([
                rgb(0xa8, 0x9a, 0x76),
                rgb(0xfa, 0xf2, 0xda),
                rgb(0xe2, 0xd4, 0xb0),
                rgb(0x9c, 0x8c, 0x66),
            ]),
        ),
    );
    c.stroke_with(
        Line::new(pt(inner, r.y0), pt(inner, r.y1)),
        1.6,
        with_alpha(Color::BLACK, 0.45),
    );
}

/// A scalloped cream knob with a petrol pointer, over printed cream dashes.
fn bakelite_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut ticks = BezPath::new();
    for i in 0..=6u32 {
        let t = f64::from(i) / 6.0;
        ticks.move_to(on_sweep(center, 17.6, t));
        ticks.line_to(on_sweep(center, 19.6, t));
    }
    c.stroke(
        &ticks.into(),
        &round_stroke(1.1),
        &solid(with_alpha(CREAM, 0.7)),
    );
    if let Some(arc) = value_arc(center, 15.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.3, 3.0), 13.6),
        with_alpha(Color::BLACK, 0.36),
    );
    // The scalloped skirt: a ring of round lobes.
    let mut skirt = Circle::new(center, 12.2).to_path(0.1);
    for i in 0..10u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 10.0;
        let at = center + Vec2::new(a.cos(), a.sin()) * 10.6;
        skirt.extend(Circle::new(at, 3.0).path_elements(0.1));
    }
    c.fill_with(
        skirt,
        vgrad(
            center.y - 13.6,
            center.y + 13.6,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    c.fill_with(
        Circle::new(center, 9.6),
        vgrad(
            center.y - 9.6,
            center.y + 9.6,
            rgb(0xe8, 0xda, 0xb6),
            rgb(0xff, 0xf8, 0xe6),
        ),
    );
    c.stroke_with(Circle::new(center, 9.6), 0.7, with_alpha(DEEP, 0.35));
    c.stroke(
        &Line::new(on_sweep(center, 1.5, n), on_sweep(center, 12.4, n)).into(),
        &round_stroke(2.6),
        &solid(theme.knob_pointer),
    );
}

/// A cream fader cap with a petrol line.
fn bakelite_fader(c: &mut DisplayList, theme: &Theme, r: Rect, n: f64, accent: Color) {
    let (x, top, bottom) = crate::paint::fader_travel(r);
    let mut ticks = BezPath::new();
    for i in 0..=8u32 {
        let y = top + (bottom - top) * f64::from(i) / 8.0;
        ticks.move_to(pt(x - 13.0, y));
        ticks.line_to(pt(x - 9.0, y));
    }
    c.stroke(
        &ticks.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(CREAM, 0.7)),
    );
    c.fill_with(
        RoundedRect::new(x - 2.8, top - 2.0, x + 2.8, bottom + 2.0, 2.8),
        theme.knob_track,
    );
    let y = bottom - (bottom - top) * n;
    c.stroke(
        &Line::new(pt(x, bottom), pt(x, y)).into(),
        &round_stroke(2.2),
        &solid(accent),
    );
    let cap = Rect::new(x - 10.0, y - 5.5, x + 10.0, y + 5.5);
    c.fill_with(
        RoundedRect::from_rect(cap + Vec2::new(1.0, 2.5), 4.0),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        RoundedRect::from_rect(cap, 4.0),
        vgrad(cap.y0, cap.y1, theme.knob_top, theme.knob_bottom),
    );
    c.stroke_with(
        Line::new(pt(cap.x0 + 3.0, y), pt(cap.x1 - 3.0, y)),
        2.0,
        DEEP,
    );
}

/// A rounded cream surround.
fn cream_bezel(c: &mut DisplayList, _: &Theme, w: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(w.inset(-0.2), 4.6),
        1.6,
        vgrad(w.y0, w.y1, rgb(0xb4, 0xa4, 0x7c), rgb(0xfb, 0xf3, 0xdc)),
    );
    c.stroke_with(
        RoundedRect::from_rect(w.inset(1.2), 3.4),
        1.0,
        with_alpha(Color::BLACK, 0.55),
    );
}

/// The name in cream with a hard shadow in the enamel.
fn enamel_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.0, 1.2);
    under.color = with_alpha(Color::BLACK, 0.55);
    c.text(&under);
    c.text(&run);
}

/// A cream title over a stripe that starts in orange.
fn tabbed_title(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s, CREAM);
    let y = s.rect.y0 + 10.5;
    let mid = s.rect.x0 + s.rect.width().min(18.0);
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(mid, y)), 2.0, TANGERINE);
    c.stroke_with(
        Line::new(pt(mid, y), pt(s.rect.x1, y)),
        1.0,
        with_alpha(CREAM, 0.5),
    );
}

/// The wave of frame `f` (0 at the back, 1 at the front) at `x` from 0 to 1: a sine that
/// sharpens into a saw.
fn table_wave(f: f64, x: f64) -> f64 {
    let sine = (x * std::f64::consts::TAU).sin();
    let saw = 2.0 * ((x + 0.5).fract()) - 1.0;
    sine * (1.0 - f) - saw * f
}

/// A tall scope in a cream bezel: the frames of a wave table standing one behind the other,
/// the one in use lit, grains loose around it.
fn table_scope(c: &mut DisplayList, _: &Theme, area: Rect) {
    let tall = area.height().min(area.width() * 3.2);
    let glass = Rect::new(
        area.x0 + 5.0,
        area.center().y - tall / 2.0 + 4.0,
        area.x1 - 5.0,
        area.center().y + tall / 2.0 - 4.0,
    );
    let round = (glass.width() / 2.0).min(glass.height() / 2.0);
    let bezel = RoundedRect::from_rect(glass, round);
    c.fill_with(
        RoundedRect::from_rect(glass.inflate(4.5, 4.5) + Vec2::new(1.0, 2.5), round + 4.5),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        RoundedRect::from_rect(glass.inflate(4.5, 4.5), round + 4.5),
        Brush::Gradient(
            Gradient::new_linear(pt(glass.x0, glass.y0), pt(glass.x1, glass.y0 + 90.0))
                .with_stops([rgb(0xfd, 0xf6, 0xe0), rgb(0x9a, 0x8a, 0x64)]),
        ),
    );
    c.fill_with(
        bezel,
        vgrad(glass.y0, glass.y1, rgb(0x02, 0x10, 0x15), DEEP),
    );
    clipped(c, bezel.to_path(0.1), |c| {
        const FRAMES: u32 = 11;
        const LIT: u32 = 6;
        let (mut far, mut near, mut lit) = (BezPath::new(), BezPath::new(), BezPath::new());
        let first = glass.y0 + glass.height() * 0.16;
        let step = glass.height() * 0.7 / f64::from(FRAMES - 1);
        for k in 0..FRAMES {
            let f = f64::from(k) / f64::from(FRAMES - 1);
            let wide = glass.width() * (0.56 + 0.34 * f);
            let amp = step * (0.55 + 0.45 * f);
            let y = first + step * f64::from(k);
            let path = if k == LIT {
                &mut lit
            } else if k < LIT {
                &mut far
            } else {
                &mut near
            };
            for i in 0..=32u32 {
                let x = f64::from(i) / 32.0;
                let at = pt(
                    glass.center().x + (x - 0.5) * wide,
                    y - amp * table_wave(f, x),
                );
                if i == 0 {
                    path.move_to(at);
                } else {
                    path.line_to(at);
                }
            }
        }
        c.stroke(
            &far.into(),
            &round_stroke(0.8),
            &solid(with_alpha(CREAM, 0.42)),
        );
        c.stroke(
            &near.into(),
            &round_stroke(1.0),
            &solid(with_alpha(CREAM, 0.85)),
        );
        let lit: crate::canvas::Geom = lit.into();
        c.stroke(&lit, &round_stroke(5.0), &solid(with_alpha(TANGERINE, 0.3)));
        c.stroke(&lit, &round_stroke(1.8), &solid(TANGERINE));
        let mut grains = BezPath::new();
        let y = first + step * f64::from(LIT);
        let cloud = Rect::new(
            glass.x0 + 8.0,
            y - step * 1.4,
            glass.x1 - 8.0,
            y + step * 1.4,
        );
        for at in scatter(cloud, 46, 13) {
            dot(&mut grains, at);
        }
        c.stroke(
            &grains.into(),
            &round_stroke(1.3),
            &solid(rgb(0xff, 0xd8, 0xa0)),
        );
        // The glint on the glass.
        let mut glint = BezPath::new();
        glint.move_to(pt(glass.x0 + 6.0, glass.y0 + round * 1.1));
        glint.curve_to(
            pt(glass.x0 + 7.0, glass.y0 + round * 0.4),
            pt(glass.x0 + round * 0.6, glass.y0 + 6.0),
            pt(glass.x0 + round * 1.1, glass.y0 + 5.0),
        );
        c.stroke(
            &glint.into(),
            &round_stroke(1.6),
            &solid(with_alpha(Color::WHITE, 0.45)),
        );
    });
    c.stroke_with(bezel, 1.4, with_alpha(Color::BLACK, 0.6));
}

// Ink: black ink blooming in water, on white paper.

/// The blue-black of the ink.
const INK: Color = rgb(0x14, 0x17, 0x38);
/// The blue of a thinned drop.
const BLUE: Color = rgb(0x24, 0x34, 0x92);
/// The red of the second ink.
const VERMILION: Color = rgb(0xa6, 0x2c, 0x16);

/// White paper, blue-black and vermilion ink: brush knobs, brush rules, drops in water.
fn ink() -> Look {
    let top = rgb(0xf8, 0xf6, 0xf0);
    let mut t = skin_base(
        top,
        rgb(0xea, 0xe7, 0xdd),
        INK,
        rgb(0x2e, 0x31, 0x4c),
        rgb(0x1c, 0x22, 0x4c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xf4, 0xf2, 0xec);
    t.screw_dark = rgb(0x7a, 0x7c, 0x90);
    t.knob_top = rgb(0xff, 0xfe, 0xfa);
    t.knob_bottom = rgb(0xe2, 0xde, 0xd2);
    t.knob_track = rgb(0xc9, 0xc6, 0xbe);
    t.knob_pointer = INK;
    t.lcd = rgb(0xfd, 0xfc, 0xf8);
    t.button = rgb(0xe4, 0xe1, 0xd8);
    t.led_off = rgb(0xa9, 0xa6, 0xa4);
    let muted = rgb(0x50, 0x52, 0x6c);
    let mut style = PanelStyle {
        ears: Ears::Custom(dyed_binding),
        surface: Surface::Custom(washed_paper),
        picture: Some(ink_drops),
        lettering: Lettering::Custom {
            caption: VERMILION,
            name: brushed_name,
            section: stroke_title,
        },
        knobs: Knobs::Custom(brush_knob),
        fader: Some(brush_fader),
        windows: Windows::Custom(brush_frame),
        lcd_text: BLUE,
        lcd_muted: muted,
        button_text: INK,
        ..crate::skin::gear_style()
    };
    // Every series is an ink: the windows are paper.
    style.display.series = [
        BLUE,
        VERMILION,
        INK,
        rgb(0x0c, 0x58, 0x50),
        rgb(0x66, 0x22, 0x70),
        rgb(0x6e, 0x44, 0x0c),
    ];
    style.display.rule = with_alpha(muted, 0.35);
    Look::new(t, BLUE, style)
}

/// Fibres in the sheet, two thin washes and a few spatters.
fn washed_paper(c: &mut DisplayList, _: &Theme, r: Rect) {
    for (fx, fy, radius, color) in [(0.97, 0.04, 150.0, BLUE), (0.55, 1.02, 170.0, BLUE)] {
        glow(
            c,
            pt(r.x0 + fx * r.width(), r.y0 + fy * r.height()),
            radius,
            color,
            0.07,
        );
    }
    let mut fibres = BezPath::new();
    let n = (r.area() / 700.0) as u32;
    for (i, at) in scatter(r, n, 37).into_iter().enumerate() {
        let a = f64::from((i as u32).wrapping_mul(53) % 31) / 10.0;
        fibres.move_to(at);
        fibres.line_to(at + Vec2::new(a.cos(), a.sin()) * 3.4);
    }
    c.stroke(
        &fibres.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(INK, 0.09)),
    );
    let mut spatter = BezPath::new();
    let corner = Rect::new(r.x1 - 130.0, r.y0, r.x1, r.y0 + 26.0);
    for at in scatter(corner, 16, 8) {
        dot(&mut spatter, at);
    }
    c.stroke(
        &spatter.into(),
        &round_stroke(1.6),
        &solid(with_alpha(INK, 0.22)),
    );
}

/// A binding of indigo cloth with a line of pale stitches.
fn dyed_binding(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let (outer, inner) = if left { (r.x0, r.x1) } else { (r.x1, r.x0) };
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(outer, 0.0), pt(inner, 0.0))
                .with_stops([rgb(0x10, 0x14, 0x34), rgb(0x2a, 0x36, 0x6c)]),
        ),
    );
    let mut weave = BezPath::new();
    let mut y = r.y0 + 2.0;
    while y < r.y1 {
        weave.move_to(pt(r.x0, y));
        weave.line_to(pt(r.x1, y));
        y += 3.0;
    }
    c.stroke(
        &weave.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(Color::WHITE, 0.08)),
    );
    let x = if left { r.x1 - 3.0 } else { r.x0 + 3.0 };
    let mut stitches = BezPath::new();
    let mut y = r.y0 + 4.0;
    while y < r.y1 - 6.0 {
        stitches.move_to(pt(x, y));
        stitches.line_to(pt(x, y + 6.0));
        y += 10.0;
    }
    c.stroke(
        &stitches.into(),
        &round_stroke(1.1),
        &solid(Color::from_rgba8(0xf4, 0xf0, 0xe4, 190)),
    );
}

/// A brush stroke along the arc from angle `a0` over `sweep`: thick where the brush lands, thin
/// where it lifts.
fn brush_arc(center: Point, r: f64, a0: f64, sweep: f64, heavy: f64, light: f64) -> BezPath {
    const STEPS: u32 = 20;
    let at = |i: u32, side: f64| {
        let f = f64::from(i) / f64::from(STEPS);
        let a = a0 + sweep * f;
        let half = (heavy + (light - heavy) * f) / 2.0;
        center + Vec2::new(a.cos(), a.sin()) * (r + side * half)
    };
    let mut p = BezPath::new();
    p.move_to(at(0, 1.0));
    for i in 1..=STEPS {
        p.line_to(at(i, 1.0));
    }
    for i in (0..=STEPS).rev() {
        p.line_to(at(i, -1.0));
    }
    p.close_path();
    p
}

/// A paper disc circled by one brush stroke; the value is a heavy stroke of blue ink that ends
/// in a drop.
fn brush_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(0.8),
        &solid(with_alpha(INK, 0.3)),
    );
    c.fill_with(
        Circle::new(center + Vec2::new(0.6, 1.8), 12.6),
        with_alpha(INK, 0.14),
    );
    c.fill_with(
        Circle::new(center, 12.4),
        vgrad(
            center.y - 12.4,
            center.y + 12.4,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    // The circle of the brush, open where it lifted.
    c.fill_with(
        brush_arc(center, 12.2, 2.0, 5.7, 3.2, 0.5),
        with_alpha(INK, 0.92),
    );
    let (a, b) = span(n, bipolar);
    if b - a > 1e-4 {
        let (from, to) = if n >= a + (b - a) / 2.0 {
            (a, b)
        } else {
            (b, a)
        };
        c.fill_with(
            brush_arc(
                center,
                16.4,
                KNOB_START + from * KNOB_SWEEP,
                (to - from) * KNOB_SWEEP,
                1.2,
                3.8,
            ),
            accent,
        );
        c.fill_with(Circle::new(on_sweep(center, 16.4, to), 2.1), accent);
    }
    // The pointer is a drop drawn out from the middle.
    let tip = on_sweep(center, 10.0, n);
    let dir = (tip - center) / 10.0;
    let side = Vec2::new(-dir.y, dir.x);
    let mut drop = BezPath::new();
    drop.move_to(center + dir * 1.5);
    drop.line_to(tip + side * 2.0);
    drop.quad_to(tip + dir * 2.6, tip - side * 2.0);
    drop.close_path();
    c.fill_with(drop, theme.knob_pointer);
}

/// A bar of ink under a brush stroke.
fn brush_fader(c: &mut DisplayList, _: &Theme, r: Rect, n: f64, accent: Color) {
    let (x, top, bottom) = crate::paint::fader_travel(r);
    let mut ticks = BezPath::new();
    for i in 0..=8u32 {
        let y = top + (bottom - top) * f64::from(i) / 8.0;
        ticks.move_to(pt(x - 13.0, y));
        ticks.line_to(pt(x - 9.0, y));
    }
    c.stroke(
        &ticks.into(),
        &round_stroke(1.0),
        &solid(with_alpha(INK, 0.6)),
    );
    c.stroke_with(
        Line::new(pt(x, top), pt(x, bottom)),
        1.0,
        with_alpha(INK, 0.45),
    );
    let y = bottom - (bottom - top) * n;
    let mut stem = BezPath::new();
    stem.move_to(pt(x - 2.6, bottom));
    stem.line_to(pt(x - 0.8, y));
    stem.line_to(pt(x + 0.8, y));
    stem.line_to(pt(x + 2.6, bottom));
    stem.close_path();
    c.fill_with(stem, accent);
    let mut cap = BezPath::new();
    cap.move_to(pt(x - 11.0, y + 1.0));
    cap.curve_to(
        pt(x - 9.0, y - 6.0),
        pt(x + 4.0, y - 5.5),
        pt(x + 11.0, y - 2.5),
    );
    cap.curve_to(
        pt(x + 8.0, y + 4.5),
        pt(x - 6.0, y + 6.0),
        pt(x - 11.0, y + 1.0),
    );
    cap.close_path();
    c.fill_with(cap, INK);
}

/// A window framed by two loose passes of a brush.
fn brush_frame(c: &mut DisplayList, _: &Theme, w: Rect) {
    c.stroke_with(RoundedRect::from_rect(w, 3.0), 0.8, with_alpha(INK, 0.55));
    let o = w.inflate(0.8, 0.8);
    let mut heavy = BezPath::new();
    heavy.move_to(pt(o.x0 + 1.0, o.y1 - 1.0));
    heavy.quad_to(pt(o.x0 + o.width() * 0.5, o.y1 + 2.2), pt(o.x1, o.y1 - 0.5));
    heavy.quad_to(
        pt(o.x0 + o.width() * 0.5, o.y1 + 0.2),
        pt(o.x0 + 1.0, o.y1 - 1.0),
    );
    heavy.close_path();
    c.fill_with(heavy, INK);
    let mut side = BezPath::new();
    side.move_to(pt(o.x0, o.y0 + 1.0));
    side.quad_to(
        pt(o.x0 - 2.0, o.y0 + o.height() * 0.5),
        pt(o.x0 + 0.6, o.y1),
    );
    side.quad_to(
        pt(o.x0 + 0.2, o.y0 + o.height() * 0.5),
        pt(o.x0, o.y0 + 1.0),
    );
    side.close_path();
    c.fill_with(side, INK);
}

/// The name in plain black ink.
fn brushed_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title over one stroke of the brush.
fn stroke_title(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s, INK);
    let y = s.rect.y0 + 10.6;
    let (x0, x1) = (s.rect.x0, s.rect.x1);
    let w = x1 - x0;
    let mut stroke = BezPath::new();
    stroke.move_to(pt(x0, y));
    stroke.curve_to(
        pt(x0 + 3.0, y - 2.2),
        pt(x0 + w * 0.4, y - 0.6),
        pt(x1, y - 0.3),
    );
    stroke.curve_to(pt(x0 + w * 0.45, y + 1.0), pt(x0 + 6.0, y + 1.8), pt(x0, y));
    stroke.close_path();
    c.fill_with(stroke, with_alpha(INK, 0.85));
}

/// A tendril of ink: from `from`, curling towards `to`, thinning to nothing.
fn tendril(from: Point, bend: Point, to: Point, width: f64) -> BezPath {
    let across = {
        let d = bend - from;
        let len = d.hypot().max(1.0);
        Vec2::new(-d.y, d.x) / len * (width / 2.0)
    };
    let mut p = BezPath::new();
    p.move_to(from + across);
    p.quad_to(bend + across * 0.6, to);
    p.quad_to(bend - across * 0.6, from - across);
    p.close_path();
    p
}

/// A plume of ink in water: a thread from above, a billowing cap that rolls under at both sides
/// and hairs of ink that drift down from it.
fn plume(c: &mut DisplayList, from: Point, head: Point, r: f64, color: Color, seed: u64) {
    c.fill_with(
        tendril(
            from,
            pt(head.x + r * 0.7, (from.y + head.y) * 0.5 - r * 0.3),
            head - Vec2::new(0.0, r * 0.5),
            r * 0.2,
        ),
        with_alpha(color, 0.7),
    );
    glow(c, head, r * 1.6, color, 0.3);
    // The cap: a cauliflower of soft puffs, denser towards its crown.
    let puffs = Rect::new(-1.0, -0.75, 1.0, 0.35);
    for (i, p) in scatter(puffs, 13, seed).into_iter().enumerate() {
        let lift = p.y - 0.35 * (1.0 - p.x * p.x);
        let at = head + Vec2::new(p.x * 0.85, lift) * r;
        let size = r * (0.26 + 0.05 * (i % 4) as f64);
        c.fill_with(
            contour(at, size, 0.14, seed + i as u64),
            with_alpha(color, 0.2),
        );
        glow(c, at, size * 1.35, color, 0.45);
    }
    // The vortex that rolls under, never the same on both sides.
    let lean = if seed.is_multiple_of(2) { -1.0 } else { 1.0 };
    for (side, out, down, size) in [(-lean, 0.95, 0.4, 0.55), (lean, 0.72, -0.12, 0.33)] {
        let eye = head + Vec2::new(side * out, down) * r;
        let mut curl = [BezPath::new(), BezPath::new()];
        for i in 0..=36u32 {
            let t = f64::from(i) / 36.0;
            let a = -2.1 + t * 7.2;
            let radius = r * size * (1.0 - 0.8 * t);
            let at = eye + Vec2::new(side * a.cos(), a.sin()) * radius;
            if i == 0 {
                curl[0].move_to(at);
            } else if i <= 16 {
                curl[0].line_to(at);
            }
            if i == 16 {
                curl[1].move_to(at);
            } else if i > 16 {
                curl[1].line_to(at);
            }
        }
        let [outer, inner] = curl;
        c.stroke(
            &outer.into(),
            &round_stroke(r * size * 0.3),
            &solid(with_alpha(color, 0.78)),
        );
        c.stroke(
            &inner.into(),
            &round_stroke(r * size * 0.12),
            &solid(with_alpha(color, 0.78)),
        );
    }
    let mut hairs = BezPath::new();
    for (dx, sway, long) in [(-0.55, -0.9, 1.3), (-0.1, 0.5, 2.3), (0.4, 0.2, 1.6)] {
        let start = head + Vec2::new(dx, 0.15) * r;
        hairs.move_to(start);
        hairs.curve_to(
            start + Vec2::new(sway * lean, long * 0.3) * r,
            start + Vec2::new(-sway * lean, long * 0.65) * r,
            start + Vec2::new(sway * lean * 0.7, long) * r,
        );
    }
    c.stroke(
        &hairs.into(),
        &round_stroke(0.8),
        &solid(with_alpha(color, 0.6)),
    );
}

/// One drop.
fn dot_fill(c: &mut DisplayList, at: Point, radius: f64, color: Color) {
    c.fill_with(Circle::new(at, radius), color);
}

/// A falling drop, a blue-black plume and a red one below it.
fn ink_drops(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |fx: f64, fy: f64| pt(area.x0 + w * fx, area.y0 + h * fy);
    let r = (w * 0.3).min(h * 0.11);
    plume(c, at(0.42, 0.0), at(0.46, 0.32), r, INK, 3);
    plume(c, at(0.8, 0.38), at(0.56, 0.7), r * 0.82, VERMILION, 12);
    // A drop about to land.
    let drop = at(0.8, 0.12);
    let size = r * 0.19;
    let mut tear = BezPath::new();
    tear.move_to(drop - Vec2::new(0.0, size * 2.6));
    tear.curve_to(
        drop + Vec2::new(size * 0.3, -size * 1.4),
        drop + Vec2::new(size, -size * 0.7),
        drop + Vec2::new(size, 0.0),
    );
    tear.curve_to(
        drop + Vec2::new(size, size * 1.35),
        drop + Vec2::new(-size, size * 1.35),
        drop + Vec2::new(-size, 0.0),
    );
    tear.curve_to(
        drop + Vec2::new(-size, -size * 0.7),
        drop + Vec2::new(-size * 0.3, -size * 1.4),
        drop - Vec2::new(0.0, size * 2.6),
    );
    tear.close_path();
    c.fill_with(tear, INK);
    // Rings where the drops broke the surface, and loose beads.
    for k in [1.0, 1.7] {
        c.stroke_with(
            vello::kurbo::Ellipse::new(at(0.42, 0.04), (r * 0.6 * k, r * 0.15 * k), 0.0),
            0.7,
            with_alpha(INK, 0.5 / k as f32),
        );
    }
    for (fx, fy, size, color) in [
        (0.14, 0.52, 1.8, INK),
        (0.22, 0.58, 1.0, INK),
        (0.86, 0.5, 1.3, INK),
        (0.2, 0.86, 1.6, VERMILION),
        (0.82, 0.92, 2.0, VERMILION),
        (0.7, 0.96, 0.9, VERMILION),
    ] {
        dot_fill(c, at(fx, fy), size, color);
    }
}

// Storm: slate clouds, slanted rain, one line of lightning.

/// The colour of the lightning.
const BOLT: Color = rgb(0xff, 0xe8, 0x7c);
/// The cold blue of the rain.
const RAIN: Color = rgb(0xa9, 0xd6, 0xfa);

/// A slate sky with rain over the whole panel, wet stone knobs and one lightning strike.
fn storm() -> Look {
    let top = rgb(0x3b, 0x48, 0x58);
    let mut t = skin_base(
        top,
        rgb(0x18, 0x1f, 0x2a),
        rgb(0xf0, 0xf6, 0xfd),
        rgb(0xcc, 0xda, 0xe8),
        rgb(0x20, 0x28, 0x34),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xc4, 0xd4, 0xe2);
    t.screw_dark = rgb(0x3e, 0x4c, 0x5c);
    t.bevel_light = Color::from_rgba8(200, 225, 255, 56);
    t.knob_top = rgb(0x5a, 0x6a, 0x7e);
    t.knob_bottom = rgb(0x12, 0x18, 0x22);
    t.knob_track = rgb(0x0a, 0x0f, 0x16);
    t.lcd = rgb(0x0b, 0x11, 0x19);
    t.button = rgb(0x1a, 0x22, 0x2e);
    t.led_off = rgb(0x46, 0x50, 0x52);
    let muted = rgb(0x8f, 0xa8, 0xbe);
    let mut style = PanelStyle {
        ears: Ears::Custom(wet_steel_ear),
        surface: Surface::Custom(rain),
        picture: Some(lightning),
        lettering: Lettering::Custom {
            caption: BOLT,
            name: flash_name,
            section: bolt_title,
        },
        knobs: Knobs::Custom(wet_knob),
        windows: Windows::Custom(rain_frame),
        lcd_text: RAIN,
        lcd_muted: muted,
        button_text: rgb(0xec, 0xf5, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = RAIN;
    style.display.series[1] = BOLT;
    style.display.rule = with_alpha(muted, 0.45);
    Look::new(t, BOLT, style)
}

/// Slanted rain over the whole panel, faint.
fn rain(c: &mut DisplayList, _: &Theme, r: Rect) {
    for (seed, count, long, alpha) in [(17u64, 560.0, 9.0, 0.08), (18, 1900.0, 20.0, 0.13)] {
        let mut drops = BezPath::new();
        for at in scatter(r, (r.area() / count) as u32, seed) {
            drops.move_to(at);
            drops.line_to(at + Vec2::new(-0.32, 1.0) * long);
        }
        c.stroke(
            &drops.into(),
            &Stroke::new(0.7),
            &solid(with_alpha(RAIN, alpha)),
        );
    }
}

/// A dark steel end with drops of water standing on it.
fn wet_steel_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    let (outer, inner) = if left { (r.x0, r.x1) } else { (r.x1, r.x0) };
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(outer, 0.0), pt(inner, 0.0)).with_stops([
                rgb(0x10, 0x15, 0x1d),
                rgb(0x39, 0x46, 0x56),
                rgb(0x1a, 0x21, 0x2c),
            ]),
        ),
    );
    let (mut beads, mut glints) = (BezPath::new(), BezPath::new());
    for at in scatter(
        r.inset(-3.0),
        (r.area() / 420.0) as u32,
        if left { 5 } else { 6 },
    ) {
        dot(&mut beads, at);
        dot(&mut glints, at + Vec2::new(-0.5, -0.6));
    }
    c.stroke(
        &beads.into(),
        &round_stroke(2.8),
        &solid(with_alpha(RAIN, 0.3)),
    );
    c.stroke(
        &glints.into(),
        &round_stroke(1.0),
        &solid(with_alpha(Color::WHITE, 0.75)),
    );
}

/// A wet slate pebble: a cold rim, a drop of light, and a value arc that glows like a strike.
fn wet_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke(
        &arc_path(center, 16.4, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(2.4),
        &solid(Color::from_rgba8(0x06, 0x0a, 0x10, 150)),
    );
    if let Some(arc) = value_arc(center, 16.4, n, bipolar) {
        let arc: crate::canvas::Geom = arc.into();
        c.stroke(&arc, &round_stroke(5.6), &solid(with_alpha(accent, 0.24)));
        c.stroke(&arc, &round_stroke(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(-0.8, 2.8), 13.0),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(center, 12.8),
        Brush::Gradient(
            Gradient::new_radial(center - Vec2::new(4.0, 6.0), 21.0).with_stops([
                mix(theme.knob_top, Color::WHITE, 0.14),
                theme.knob_top,
                theme.knob_bottom,
            ]),
        ),
    );
    // Sky light on the upper rim, its echo below.
    c.stroke(
        &arc_path(center, 12.3, 3.5, 2.3).into(),
        &round_stroke(1.1),
        &solid(with_alpha(RAIN, 0.85)),
    );
    c.stroke(
        &arc_path(center, 12.3, 0.45, 1.3).into(),
        &round_stroke(0.9),
        &solid(with_alpha(RAIN, 0.35)),
    );
    c.fill_with(
        vello::kurbo::Ellipse::new(center + Vec2::new(-4.6, -5.6), (3.0, 1.7), -0.7),
        with_alpha(Color::WHITE, 0.5),
    );
    c.stroke(
        &Line::new(on_sweep(center, 2.6, n), on_sweep(center, 10.8, n)).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// A cold steel frame, wet along its foot.
fn rain_frame(c: &mut DisplayList, _: &Theme, w: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(w, 4.0),
        1.3,
        vgrad(w.y0, w.y1, rgb(0x0a, 0x0e, 0x14), rgb(0x9c, 0xc4, 0xe6)),
    );
}

/// The name lit by the flash from below.
fn flash_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.0, 1.1);
    under.color = rgb(0x0a, 0x0e, 0x14);
    c.text(&under);
    c.text(&run);
}

/// A title over a rule that breaks into a small strike.
fn bolt_title(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s, rgb(0xdc, 0xee, 0xff));
    let y = s.rect.y0 + 10.5;
    let (x0, x1) = (s.rect.x0, s.rect.x1);
    let knee = x0 + (x1 - x0).min(26.0);
    let mut lit = BezPath::new();
    lit.move_to(pt(x0, y));
    lit.line_to(pt(knee - 5.0, y));
    lit.line_to(pt(knee - 1.0, y - 1.8));
    lit.line_to(pt(knee + 1.0, y + 1.6));
    lit.line_to(pt(knee + 5.0, y));
    c.stroke(&lit.into(), &round_stroke(1.2), &solid(BOLT));
    c.stroke_with(
        Line::new(pt((knee + 5.0).min(x1), y), pt(x1, y)),
        0.9,
        with_alpha(RAIN, 0.55),
    );
}

/// Heaped clouds, a forked strike down to a rough sea, rain across it all.
fn lightning(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (x0, x1, w, h) = (area.x0, area.x1, area.width(), area.height());
    let at = |fx: f64, fy: f64| pt(x0 + w * fx, area.y0 + h * fy);
    let cloud_foot = area.y0 + h * 0.3;
    let sea = area.y0 + h * 0.8;
    // The flash behind the cloud and along the water.
    glow(c, at(0.55, 0.3), w * 0.75, rgb(0xc8, 0xe4, 0xff), 0.5);
    glow(c, pt(x0 + w * 0.42, sea), w * 0.6, BOLT, 0.35);

    // The strike and two forks.
    let trunk = [
        (0.56, 0.24),
        (0.44, 0.40),
        (0.58, 0.43),
        (0.36, 0.60),
        (0.47, 0.62),
        (0.40, 0.80),
    ];
    let mut main = BezPath::new();
    main.move_to(at(trunk[0].0, trunk[0].1));
    for (fx, fy) in &trunk[1..] {
        main.line_to(at(*fx, *fy));
    }
    let mut forks = BezPath::new();
    forks.move_to(at(0.58, 0.43));
    forks.line_to(at(0.76, 0.50));
    forks.line_to(at(0.72, 0.56));
    forks.line_to(at(0.84, 0.66));
    forks.move_to(at(0.36, 0.60));
    forks.line_to(at(0.2, 0.66));
    forks.line_to(at(0.22, 0.72));
    let main: crate::canvas::Geom = main.into();
    c.stroke(&main, &round_stroke(8.0), &solid(with_alpha(BOLT, 0.14)));
    c.stroke(&main, &round_stroke(4.0), &solid(with_alpha(BOLT, 0.3)));
    c.stroke(&main, &round_stroke(1.8), &solid(rgb(0xff, 0xfb, 0xe4)));
    c.stroke(&forks.into(), &round_stroke(0.9), &solid(BOLT));

    // Clouds in three layers, the nearest the darkest; each a heap of round puffs.
    for (lift, color, puffs) in [
        (
            0.0,
            rgb(0x8a, 0x9c, 0xb2),
            [
                (0.2, 0.15, 0.26),
                (0.62, 0.12, 0.32),
                (0.92, 0.2, 0.22),
                (0.42, 0.2, 0.24),
            ],
        ),
        (
            0.02,
            rgb(0x52, 0x60, 0x74),
            [
                (0.06, 0.2, 0.22),
                (0.38, 0.17, 0.28),
                (0.72, 0.22, 0.26),
                (0.98, 0.24, 0.18),
            ],
        ),
        (
            0.04,
            rgb(0x2c, 0x36, 0x46),
            [
                (0.1, 0.24, 0.2),
                (0.3, 0.22, 0.22),
                (0.58, 0.245, 0.2),
                (0.86, 0.235, 0.24),
            ],
        ),
    ] {
        for (fx, fy, fr) in puffs {
            let radius = w * fr;
            let center = at(fx, fy + lift);
            let center = pt(center.x.clamp(x0 + radius, x1 - radius), center.y);
            c.fill_with(
                Circle::new(center, radius),
                vgrad(
                    center.y - radius,
                    center.y + radius,
                    color,
                    mix(color, rgb(0x14, 0x1a, 0x26), 0.7),
                ),
            );
            // The upper edge catches what light there is.
            c.stroke(
                &arc_path(center, radius - 0.5, 3.7, 2.0).into(),
                &round_stroke(0.9),
                &solid(with_alpha(mix(color, Color::WHITE, 0.45), 0.6)),
            );
        }
    }

    // Rain falling from the cloud.
    let mut falling = BezPath::new();
    let shaft = Rect::new(x0 + 4.0, cloud_foot + 6.0, x1 + 10.0, sea - 14.0);
    for at in scatter(shaft, 60, 23) {
        falling.move_to(at);
        falling.line_to(at + Vec2::new(-0.32, 1.0) * 13.0);
    }
    c.stroke(
        &falling.into(),
        &round_stroke(0.7),
        &solid(with_alpha(RAIN, 0.55)),
    );

    // The sea: rows of sharp swell, each darker and nearer.
    for (k, color) in [
        rgb(0x3a, 0x52, 0x6a),
        rgb(0x22, 0x36, 0x4c),
        rgb(0x12, 0x20, 0x32),
    ]
    .into_iter()
    .enumerate()
    {
        let k = k as f64;
        let y = sea + (area.y1 - sea) * k * 0.3;
        let swell = w / (3.0 + k * 0.4);
        let mut wave = BezPath::new();
        let mut x = x0 - swell * k * 0.37;
        wave.move_to(pt(x, y));
        while x < x1 {
            let high = 3.0 + k + (x * 0.37 + k).sin() * 2.5;
            wave.quad_to(pt(x + swell * 0.5, y - 1.0), pt(x + swell * 0.66, y - high));
            wave.quad_to(pt(x + swell * 0.74, y - 0.5), pt(x + swell, y));
            x += swell;
        }
        let crest: crate::canvas::Geom = wave.clone().into();
        wave.line_to(pt(x, area.y1));
        wave.line_to(pt(x0 - swell, area.y1));
        wave.close_path();
        c.fill_with(wave, vgrad(y - 6.0, area.y1, color, with_alpha(color, 0.0)));
        c.stroke(&crest, &Stroke::new(0.9), &solid(with_alpha(RAIN, 0.7)));
    }
    // Where the strike meets the water.
    glow(c, at(0.40, 0.80), 9.0, BOLT, 0.95);
}
