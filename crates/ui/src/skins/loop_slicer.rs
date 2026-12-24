//! The skins of the Loop Slicer: Hardware, Synthwave and Paper Cut.
//!
//! The panel is short, so none of them has a picture area: the picture is part of the surface,
//! between the name and the patch strip and along the foot right of the loop section.

use crate::autolayout::{PLATE_X, Section};
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, gear_style, gear_tokens,
    light_tokens, rgb, skin_base,
};
use crate::skin_paint::scatter;
use crate::theme::{Theme, mix};
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.loop-slicer";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::PaperCut => Some(paper_cut()),
        _ => None,
    }
}

/// The point at `r` from `center` at the angle `a`.
fn polar(center: Point, r: f64, a: f64) -> Point {
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// The angle of the normalized knob position `n`.
fn angle(n: f64) -> f64 {
    KNOB_START + n * KNOB_SWEEP
}

/// The part of the range a value arc covers, from the middle for a bipolar param.
fn span(n: f64, bipolar: bool) -> (f64, f64) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    (from.min(n), from.max(n))
}

/// The room in the name column between the caption and the patch strip; `None` on a folded
/// strip.
fn plate_room(r: Rect) -> Option<Rect> {
    (r.height() > 100.0).then(|| Rect::new(PLATE_X.0, r.y0 + 72.0, PLATE_X.1, r.y1 - 22.0))
}

/// The strip along the foot right of the loop section, clear of every label; `None` on a folded
/// strip.
fn foot_room(r: Rect) -> Option<Rect> {
    (r.height() > 100.0).then(|| Rect::new(r.x0 + 318.0, r.y1 - 19.0, r.x1, r.y1))
}

/// The half height of the drum loop drawn as art, at `f` of the way along.
fn loop_level(f: f64) -> f64 {
    let beat = (f * 4.0).fract();
    let hit = (-beat * 5.0).exp();
    let grain = (f * 173.0).sin().abs() * 0.45 + 0.55;
    (0.14 + 0.86 * hit) * grain
}

/// Vertical strokes of a waveform from `x0` to `x1` about `y`, `half` high.
fn waveform(path: &mut BezPath, x0: f64, x1: f64, y: f64, half: f64, from: f64, to: f64) {
    let mut x = x0;
    while x < x1 {
        let f = from + (to - from) * (x - x0) / (x1 - x0);
        let h = (half * loop_level(f)).max(0.6);
        path.move_to(pt(x, y - h));
        path.line_to(pt(x, y + h));
        x += 2.0;
    }
}

// ---------------------------------------------------------------------------- Hardware

/// The red of the cut marks.
const CUT: Color = rgb(0xbd, 0x1a, 0x12);

/// A white panel, red cut marks and turned steel knobs.
fn hardware() -> Look {
    let ink = rgb(0x17, 0x18, 0x1b);
    let top = rgb(0xf0, 0xf0, 0xee);
    let mut t = skin_base(
        top,
        rgb(0xd5, 0xd6, 0xd6),
        ink,
        rgb(0x2e, 0x30, 0x34),
        rgb(0x9a, 0x9d, 0xa2),
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.lcd = rgb(0x1a, 0x14, 0x14);
    t.button = rgb(0x2a, 0x2c, 0x30);
    t.knob_top = rgb(0xf2, 0xf3, 0xf4);
    t.knob_bottom = rgb(0x8d, 0x91, 0x97);
    let red = rgb(0xff, 0x6a, 0x5a);
    let mut style = PanelStyle {
        ears: Ears::Custom(steel_ear),
        surface: Surface::Custom(cutting_table),
        lettering: Lettering::Custom {
            caption: CUT,
            name: plain_name,
            section: cut_section,
        },
        knobs: Knobs::Custom(steel_knob),
        windows: Windows::Bezel,
        lcd_text: red,
        lcd_muted: rgb(0xe8, 0xb0, 0xa8),
        button_text: rgb(0xff, 0xff, 0xff),
        ..gear_style()
    };
    style.display.series[0] = red;
    style.display.rule = rgb(0xe8, 0xb0, 0xa8).with_alpha(0.4);
    Look::new(t, CUT, style)
}

/// A ground steel flange with a row of punched index holes.
fn steel_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                rgb(0x86, 0x8a, 0x90),
                rgb(0xe2, 0xe4, 0xe6),
                rgb(0x7c, 0x80, 0x86),
            ]),
        ),
    );
    let x = if left { r.x1 - 2.0 } else { r.x0 + 2.0 };
    let mut marks = BezPath::new();
    let mut y = r.y0 + 6.0;
    while y < r.y1 - 3.0 {
        marks.move_to(pt(x - 2.0, y));
        marks.line_to(pt(x + 2.0, y));
        y += 8.0;
    }
    c.stroke(&marks.into(), &Stroke::new(1.2), &solid(CUT));
}

/// A loop on the cutting table: three pieces parted by red cuts in the name column, and a ruler
/// with its cut marks along the foot.
fn cutting_table(c: &mut DisplayList, _: &Theme, r: Rect) {
    if let Some(room) = plate_room(r) {
        let y = room.center().y;
        // The tape strip the loop is on.
        let pieces = [(0.0, 0.3, 4.0), (0.34, 0.62, -5.0), (0.66, 1.0, 2.0)];
        let mut wave = BezPath::new();
        let mut marks = BezPath::new();
        for (from, to, lift) in pieces {
            let x0 = room.x0 + room.width() * from;
            let x1 = room.x0 + room.width() * to;
            let tile = Rect::new(x0, y + lift - 18.0, x1, y + lift + 18.0);
            c.fill_with(tile + Vec2::new(1.0, 2.5), with_alpha(Color::BLACK, 0.25));
            c.fill_with(tile, rgb(0x24, 0x22, 0x24));
            waveform(&mut wave, x0 + 2.0, x1 - 1.0, y + lift, 15.0, from, to);
        }
        c.stroke(
            &wave.into(),
            &Stroke::new(1.1),
            &solid(rgb(0xf4, 0xf2, 0xee)),
        );
        for f in [0.32, 0.64] {
            let x = room.x0 + room.width() * f;
            marks.move_to(pt(x, room.y0));
            marks.line_to(pt(x, room.y1));
            for (tip, dir) in [(room.y0 + 6.0, -1.0), (room.y1 - 6.0, 1.0)] {
                c.fill(&triangle(pt(x, tip), 4.0, 6.0 * dir).into(), &solid(CUT));
            }
        }
        c.stroke(&marks.into(), &Stroke::new(1.3), &solid(CUT));
    }
    if let Some(foot) = foot_room(r) {
        let base = foot.y1 - 3.0;
        let mut ticks = BezPath::new();
        let mut x = foot.x0;
        let mut i = 0u32;
        while x < foot.x1 {
            let h = if i.is_multiple_of(8) {
                9.0
            } else if i.is_multiple_of(4) {
                6.0
            } else {
                3.5
            };
            ticks.move_to(pt(x, base - h));
            ticks.line_to(pt(x, base));
            x += 6.0;
            i += 1;
        }
        c.stroke(
            &ticks.into(),
            &Stroke::new(0.9),
            &solid(rgb(0x55, 0x58, 0x5e)),
        );
        let mut cuts = BezPath::new();
        for k in 0..9u32 {
            let at = pt(foot.x0 + 48.0 * f64::from(k), base - 9.0);
            cuts.extend(triangle(at, 4.5, -7.0).path_elements(0.1));
        }
        c.fill(&cuts.into(), &solid(CUT));
        let line = Line::new(pt(foot.x0, foot.y0 + 2.0), pt(foot.x1, foot.y0 + 2.0));
        c.stroke(
            &line.path_elements(0.1).collect::<BezPath>().into(),
            &Stroke::new(1.0).with_dashes(0.0, [7.0, 4.0]),
            &solid(CUT),
        );
    }
}

/// A triangle with its point at `tip`, `half` wide each side, opening `deep` away from it.
fn triangle(tip: Point, half: f64, deep: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(tip);
    p.line_to(tip + Vec2::new(-half, deep));
    p.line_to(tip + Vec2::new(half, deep));
    p.close_path();
    p
}

/// The name as printed.
fn plain_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title over a red dashed cut line with a mark at its start.
fn cut_section(c: &mut DisplayList, theme: &Theme, s: &Section) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            theme.section_size + 0.5,
            theme.text,
        )
        .weight(700)
        .spacing(1.2),
    );
    let y = s.rect.y0 + 10.5;
    let mut line = BezPath::new();
    line.move_to(pt(s.rect.x0, y));
    line.line_to(pt(s.rect.x1, y));
    c.stroke(
        &line.into(),
        &Stroke::new(1.1).with_dashes(0.0, [6.0, 3.0]),
        &solid(CUT),
    );
}

/// A turned stainless knob: the sweep of its grain, a red index.
fn steel_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let a = angle(f64::from(i) / 10.0);
        ticks.move_to(polar(center, 16.6, a));
        ticks.line_to(polar(center, 19.4, a));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(theme.text_muted));
    let (a, b) = span(n, bipolar);
    if b - a > 1e-4 {
        c.stroke(
            &arc_path(center, 15.2, angle(a), (b - a) * KNOB_SWEEP).into(),
            &Stroke::new(2.4),
            &solid(accent),
        );
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.4, 3.0), 13.2),
        with_alpha(Color::BLACK, 0.32),
    );
    c.fill_with(Circle::new(center, 13.2), theme.knob_bottom);
    c.fill_with(
        Circle::new(center, 12.0),
        Brush::Gradient(
            Gradient::new_linear(center + Vec2::new(-9.0, -9.0), center + Vec2::new(9.0, 9.0))
                .with_stops([
                    theme.knob_top,
                    rgb(0xa6, 0xaa, 0xb0),
                    theme.knob_top,
                    rgb(0x80, 0x84, 0x8a),
                ]),
        ),
    );
    let mut grain = BezPath::new();
    for r in [4.0, 6.5, 9.0] {
        grain.extend(Circle::new(center, r).path_elements(0.1));
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(Color::BLACK, 0.18)),
    );
    c.stroke(
        &Line::new(polar(center, 2.0, angle(n)), polar(center, 11.8, angle(n))).into(),
        &Stroke::new(2.4),
        &solid(CUT),
    );
}

// ---------------------------------------------------------------------------- Synthwave

/// The neon of the ring, going round.
const NEON: [Color; 6] = [
    rgb(0xff, 0xe0, 0x4a),
    rgb(0xff, 0x9a, 0x2e),
    rgb(0xff, 0x55, 0x55),
    rgb(0xff, 0x3d, 0xc0),
    rgb(0x8a, 0x6c, 0xff),
    rgb(0x2e, 0xb8, 0xff),
];

/// A neon ring cut into slices on a deep blue night.
fn synthwave() -> Look {
    let orange = rgb(0xff, 0x9a, 0x2e);
    let blue = rgb(0x5c, 0xc8, 0xff);
    let top = rgb(0x06, 0x1a, 0x3c);
    let mut t = skin_base(
        top,
        rgb(0x03, 0x07, 0x18),
        rgb(0xfa, 0xf6, 0xee),
        rgb(0xbd, 0xd4, 0xf2),
        rgb(0x05, 0x0a, 0x18),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.screw_light = rgb(0xb0, 0xc0, 0xd8);
    t.screw_dark = rgb(0x36, 0x46, 0x66);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 40);
    t.lcd = rgb(0x01, 0x04, 0x0c);
    t.button = rgb(0x0a, 0x18, 0x34);
    t.knob_top = rgb(0x17, 0x2c, 0x54);
    t.knob_bottom = rgb(0x06, 0x0e, 0x22);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Neon(orange),
        surface: Surface::Custom(sliced_ring),
        lettering: Lettering::Neon {
            title: orange,
            shadow: rgb(0xd8, 0x1e, 0x86),
        },
        knobs: Knobs::Custom(slice_knob),
        windows: Windows::Outline(blue),
        button: Some(chamfer_key),
        lcd_text: orange,
        lcd_muted: blue,
        button_text: rgb(0xff, 0xf4, 0xe4),
        ..gear_style()
    };
    style.display.series[0] = orange;
    style.display.rule = blue.with_alpha(0.4);
    Look::new(t, orange, style)
}

/// The sector of a ring between the radii `r0` and `r1`.
fn sector(center: Point, r0: f64, r1: f64, a0: f64, a1: f64) -> BezPath {
    const STEPS: u32 = 8;
    let mut p = BezPath::new();
    let a = |i: u32| a0 + (a1 - a0) * f64::from(i) / f64::from(STEPS);
    p.move_to(polar(center, r1, a0));
    for i in 1..=STEPS {
        p.line_to(polar(center, r1, a(i)));
    }
    for i in (0..=STEPS).rev() {
        p.line_to(polar(center, r0, a(i)));
    }
    p.close_path();
    p
}

/// Eight slices of a ring, one of them pulled out, and the loop running off along the foot.
fn sliced_ring(c: &mut DisplayList, _: &Theme, r: Rect) {
    if let Some(room) = plate_room(r) {
        let center = pt(room.center().x - 2.0, room.center().y + 1.0);
        let outer = (room.height() * 0.5 - 2.0).min(32.0);
        let step = std::f64::consts::TAU / 8.0;
        for i in 0..8u32 {
            let a0 = -std::f64::consts::FRAC_PI_2 + step * f64::from(i) + 0.07;
            let a1 = a0 + step - 0.14;
            let ink = NEON[(i as usize) % NEON.len()];
            let out = if i == 1 { 6.0 } else { 0.0 };
            let at = polar(center, out, (a0 + a1) / 2.0);
            let slice = sector(at, outer * 0.52, outer, a0, a1);
            c.stroke(
                &slice.clone().into(),
                &Stroke::new(4.0),
                &solid(with_alpha(ink, 0.25)),
            );
            c.fill(&slice.clone().into(), &solid(with_alpha(ink, 0.5)));
            c.stroke(&slice.into(), &Stroke::new(1.3), &solid(ink));
        }
        c.stroke_with(Circle::new(center, outer * 0.3), 1.2, rgb(0x5c, 0xc8, 0xff));
        c.fill_with(Circle::new(center, 2.6), Color::WHITE);
    }
    if let Some(foot) = foot_room(r) {
        let y = foot.center().y - 1.0;
        let width = foot.width() - 8.0;
        for (i, ink) in NEON.into_iter().enumerate() {
            let x0 = foot.x0 + width * i as f64 / 6.0;
            let mut wave = BezPath::new();
            waveform(
                &mut wave,
                x0,
                x0 + width / 6.0 - 5.0,
                y,
                9.0,
                i as f64 / 6.0,
                (i + 1) as f64 / 6.0,
            );
            c.stroke(&wave.into(), &Stroke::new(1.1), &solid(ink));
        }
    }
}

/// A ring of eight slices lit up to the value.
fn slice_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let (a, b) = span(n, bipolar);
    let (mut lit, mut dim) = (BezPath::new(), BezPath::new());
    for i in 0..9u32 {
        let mid = (f64::from(i) + 0.5) / 9.0;
        let path = if mid >= a && mid <= b {
            &mut lit
        } else {
            &mut dim
        };
        let from = angle(f64::from(i) / 9.0) + 0.06;
        path.extend(sector(
            center,
            14.0,
            18.0,
            from,
            from + KNOB_SWEEP / 9.0 - 0.12,
        ));
    }
    c.fill(&dim.into(), &solid(with_alpha(rgb(0x5c, 0xc8, 0xff), 0.2)));
    c.stroke(
        &lit.clone().into(),
        &Stroke::new(3.0),
        &solid(with_alpha(accent, 0.3)),
    );
    c.fill(&lit.into(), &solid(accent));
    c.fill_with(
        Circle::new(center, 12.0),
        vgrad(
            center.y - 12.0,
            center.y + 12.0,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    c.stroke_with(Circle::new(center, 11.4), 1.2, rgb(0x5c, 0xc8, 0xff));
    c.stroke(
        &Line::new(polar(center, 2.5, angle(n)), polar(center, 9.8, angle(n))).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// A key with two corners cut off, edged in blue.
fn chamfer_key(c: &mut DisplayList, theme: &Theme, r: Rect) {
    let cut = 7.0;
    let mut p = BezPath::new();
    p.move_to(pt(r.x0 + cut, r.y0));
    p.line_to(pt(r.x1, r.y0));
    p.line_to(pt(r.x1, r.y1 - cut));
    p.line_to(pt(r.x1 - cut, r.y1));
    p.line_to(pt(r.x0, r.y1));
    p.line_to(pt(r.x0, r.y0 + cut));
    p.close_path();
    let blue = rgb(0x5c, 0xc8, 0xff);
    c.fill(&p.clone().into(), &solid(theme.button));
    c.stroke(
        &p.clone().into(),
        &Stroke::new(3.0),
        &solid(with_alpha(blue, 0.2)),
    );
    c.stroke(&p.into(), &Stroke::new(1.0), &solid(blue));
}

// ---------------------------------------------------------------------------- Paper Cut

/// The coral paper.
const CORAL: Color = rgb(0xf4, 0x7c, 0x62);
/// The cream paper.
const CREAM: Color = rgb(0xf6, 0xe9, 0xca);
/// The deepest teal paper.
const DEEP: Color = rgb(0x07, 0x2c, 0x30);

/// Layers of cut paper in teal, coral and cream.
fn paper_cut() -> Look {
    let top = rgb(0x17, 0x5c, 0x5e);
    let mut t = skin_base(
        top,
        rgb(0x0e, 0x46, 0x4a),
        rgb(0xfb, 0xf1, 0xda),
        rgb(0xd8, 0xe8, 0xdc),
        rgb(0x06, 0x30, 0x34),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.screw_light = CREAM;
    t.screw_dark = rgb(0x8a, 0x7c, 0x5c);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 36);
    t.warning = rgb(0xff, 0xdc, 0x90);
    t.lcd = CREAM;
    t.button = CREAM;
    t.led_off = rgb(0x8a, 0x3a, 0x2c);
    t.name_size = 17.0;
    let ink = rgb(0x0a, 0x34, 0x38);
    let brick = rgb(0x8c, 0x2a, 0x18);
    let mut style = PanelStyle {
        ears: Ears::Custom(torn_ear),
        surface: Surface::Custom(layers),
        lettering: Lettering::Custom {
            caption: rgb(0xff, 0xc2, 0xac),
            name: cut_name,
            section: paper_section,
        },
        knobs: Knobs::Custom(paper_knob),
        windows: Windows::Custom(paper_frame),
        button: Some(paper_key),
        lcd_text: ink,
        lcd_muted: brick,
        button_text: ink,
        ..gear_style()
    };
    style.display.series = [
        brick,
        ink,
        rgb(0x1c, 0x45, 0x14),
        rgb(0x33, 0x1b, 0x4a),
        rgb(0x52, 0x14, 0x22),
        rgb(0x3c, 0x30, 0x00),
    ];
    style.display.rule = brick.with_alpha(0.4);
    Look::new(t, rgb(0xff, 0xc0, 0xaa), style)
}

/// Coral paper under a cream strip cut in scallops.
fn torn_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(r, DEEP);
    let (edge, dir) = if left { (r.x1, -1.0) } else { (r.x0, 1.0) };
    for (ink, deep, bite) in [(CORAL, 11.0, 3.0), (CREAM, 5.0, 2.4)] {
        let mut p = BezPath::new();
        p.move_to(pt(edge, r.y0));
        p.line_to(pt(edge + dir * deep, r.y0));
        let mut y = r.y0;
        while y < r.y1 {
            p.quad_to(
                pt(edge + dir * (deep + bite), y + 6.0),
                pt(edge + dir * deep, y + 12.0),
            );
            y += 12.0;
        }
        p.line_to(pt(edge, y));
        p.close_path();
        c.fill(&p.into(), &solid(ink));
    }
}

/// A sheet of paper with a wavy top edge over `area`, its foot at `area.y1`, with its shadow.
fn hill(c: &mut DisplayList, area: Rect, crest: f64, waves: f64, phase: f64, ink: Color) {
    const STEPS: u32 = 48;
    let mut p = BezPath::new();
    p.move_to(pt(area.x0, area.y1));
    for i in 0..=STEPS {
        let f = f64::from(i) / f64::from(STEPS);
        let a = std::f64::consts::TAU * (waves * f + phase);
        p.line_to(pt(
            area.x0 + area.width() * f,
            area.y0 + crest * (0.5 + 0.5 * a.sin()),
        ));
    }
    p.line_to(pt(area.x1, area.y1));
    p.close_path();
    c.fill(
        &(Affine::translate((1.0, -2.0)) * p.clone()).into(),
        &solid(with_alpha(Color::BLACK, 0.3)),
    );
    c.fill(&p.into(), &solid(ink));
}

/// A cream sun cut in slices over teal and coral hills, the hills running on along the foot.
fn layers(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut fibres = BezPath::new();
    for (i, at) in scatter(r, (r.area() / 700.0) as u32, 61)
        .into_iter()
        .enumerate()
    {
        fibres.move_to(at);
        fibres.line_to(at + Vec2::new(2.4, (i % 5) as f64 * 0.6 - 1.2));
    }
    c.stroke(
        &fibres.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(CREAM, 0.1)),
    );
    if let Some(room) = plate_room(r) {
        medallion(c, pt(room.center().x, room.center().y), room.height() * 0.5);
    }
    if let Some(foot) = foot_room(r) {
        let at = |dy: f64| Rect::new(foot.x0, foot.y0 + dy, foot.x1, foot.y1);
        hill(c, at(0.0), 8.0, 4.0, 0.2, rgb(0x2a, 0x78, 0x76));
        hill(c, at(5.0), 7.0, 5.5, 0.65, CORAL);
        hill(c, at(11.0), 5.0, 7.0, 0.05, CREAM);
    }
}

/// A round cut through the sheets: a cream sun already sliced, a wedge slid out, two hills.
fn medallion(c: &mut DisplayList, center: Point, radius: f64) {
    let ring = Circle::new(center, radius);
    c.fill_with(
        Circle::new(center + Vec2::new(1.8, 3.0), radius + 2.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(Circle::new(center, radius + 2.0), CREAM);
    c.fill_with(ring, rgb(0x2a, 0x78, 0x76));
    c.push_clip(&ring.into());
    let sun = center + Vec2::new(-3.0, -4.0);
    let r = radius * 0.62;
    c.fill_with(
        Circle::new(sun + Vec2::new(1.2, 2.2), r),
        with_alpha(Color::BLACK, 0.28),
    );
    c.fill_with(Circle::new(sun, r), CREAM);
    let mut cuts = BezPath::new();
    for i in 0..6u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 6.0;
        cuts.move_to(sun);
        cuts.line_to(polar(sun, r, a));
    }
    c.stroke(
        &cuts.into(),
        &Stroke::new(1.4),
        &solid(rgb(0x2a, 0x78, 0x76)),
    );
    let out = polar(sun, 6.0, -std::f64::consts::FRAC_PI_6);
    let wedge = sector(out, 0.0, r, -std::f64::consts::FRAC_PI_3, 0.0);
    c.fill(
        &(Affine::translate((1.2, 2.2)) * wedge.clone()).into(),
        &solid(with_alpha(Color::BLACK, 0.3)),
    );
    c.fill(&wedge.into(), &solid(CORAL));
    let span = |top: f64| {
        Rect::new(
            center.x - radius,
            center.y + top,
            center.x + radius,
            center.y + radius,
        )
    };
    hill(c, span(radius * 0.18), 11.0, 1.1, 0.1, DEEP);
    hill(c, span(radius * 0.55), 7.0, 1.5, 0.55, CORAL);
    c.pop_clip();
}

/// The name cut out, a coral sheet showing under it.
fn cut_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.5, 1.8);
    under.color = DEEP;
    c.text(&under);
    c.text(&run);
}

/// A title over two strips of paper.
fn paper_section(c: &mut DisplayList, theme: &Theme, s: &Section) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            theme.section_size + 0.5,
            theme.text,
        )
        .weight(700)
        .spacing(1.0),
    );
    let y = s.rect.y0 + 9.0;
    c.fill_with(Rect::new(s.rect.x0, y, s.rect.x1, y + 2.0), CORAL);
    c.fill_with(Rect::new(s.rect.x0, y + 2.0, s.rect.x1, y + 3.2), DEEP);
}

/// A window cut in a cream sheet lying on a coral one.
fn paper_frame(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(1.5), 6.0), 3.0, CORAL);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.6), 5.0),
        1.2,
        with_alpha(DEEP, 0.5),
    );
}

/// A tab of cream paper with its shadow.
fn paper_key(c: &mut DisplayList, theme: &Theme, r: Rect) {
    let tab = RoundedRect::from_rect(r, 7.0);
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(1.2, 2.6), 7.0),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(tab, mix(theme.button, CORAL, 0.06));
}

/// Three discs of paper one on another, a coral pointer cut to a point.
fn paper_knob(c: &mut DisplayList, _: &Theme, center: Point, n: f64, bipolar: bool, accent: Color) {
    c.fill_with(
        Circle::new(center + Vec2::new(1.6, 2.8), 17.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(Circle::new(center, 17.0), DEEP);
    let (a, b) = span(n, bipolar);
    if b - a > 1e-4 {
        c.fill(
            &sector(center, 0.0, 17.0, angle(a), angle(b)).into(),
            &solid(mix(accent, CORAL, 0.65)),
        );
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.2), 12.0),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(Circle::new(center, 12.0), CREAM);
    let mut needle = BezPath::new();
    let turn = angle(n);
    needle.move_to(polar(center, 11.4, turn));
    needle.line_to(polar(center, 3.4, turn + 2.2));
    needle.line_to(polar(center, 3.4, turn - 2.2));
    needle.close_path();
    c.fill(&needle.into(), &solid(rgb(0xc8, 0x40, 0x2c)));
}
