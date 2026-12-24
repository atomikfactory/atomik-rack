//! The shapes of the skinned panels (see [`crate::skin`]): each part of a [`PanelStyle`] has its
//! painter here, chosen by the part and never by the skin. All of it is vector drawing, and the
//! repeated strokes of one element (ticks, flutes, brush lines, grain, grid) are a single path.
//!
//! The painters take the same rectangles as the standard ones: a skin never moves a control.

use crate::autolayout::{PLATE_X, Section};
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::organ_panel::{bar_color, drawbar_travel};
use crate::paint::{
    KNOB_START, KNOB_SWEEP, PAD_NAME_SIZE, arc_path, round_stroke, solid, vgrad, with_alpha,
    wrap_pad_name,
};
use crate::skin::{Knobs, Lettering, PanelStyle, Surface, Windows};
use crate::theme::{Theme, mix};
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

/// The height of the band of [`Surface::Band`].
const BAND_H: f64 = 3.5;
/// How far the name of [`Lettering::Neon`] leans.
const SLANT: f64 = 0.18;

/// The lit inner edge of a rack ear.
pub(crate) fn neon_edge<C: Canvas + ?Sized>(
    c: &mut C,
    x0: f64,
    x1: f64,
    h: f64,
    left: bool,
    color: Color,
) {
    let x = if left { x1 - 1.0 } else { x0 + 1.0 };
    let line = Line::new(pt(x, 0.0), pt(x, h));
    c.stroke_with(line, 3.0, with_alpha(color, 0.18));
    c.stroke_with(line, 1.0, color);
}

/// A wooden end over the ear from `x0` to `x1`; the screws are drawn on top of it.
pub(crate) fn wood_end<C: Canvas + ?Sized>(c: &mut C, x0: f64, x1: f64, h: f64, left: bool) {
    let r = Rect::new(x0, 0.0, x1, h);
    c.fill_with(
        r,
        Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops([
            rgb(0x8f, 0x4e, 0x29),
            rgb(0x70, 0x37, 0x19),
            rgb(0x4e, 0x23, 0x0e),
        ])),
    );
    let mut grain = BezPath::new();
    for (i, d) in [2.5, 6.0, 10.5, 13.5].into_iter().enumerate() {
        let x = x0 + d;
        let lean = if (i % 2 == 0) == left { -1.2 } else { 1.6 };
        grain.move_to(pt(x, 0.0));
        grain.curve_to(pt(x + 3.0, h * 0.3), pt(x - 3.0, h * 0.65), pt(x + lean, h));
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(0.8),
        &solid(Color::from_rgba8(0x2a, 0x12, 0x07, 120)),
    );
    let (inner, outer) = if left {
        (x1 - 0.5, x0 + 0.5)
    } else {
        (x0 + 0.5, x1 - 0.5)
    };
    c.stroke_with(
        Line::new(pt(inner, 0.0), pt(inner, h)),
        1.0,
        with_alpha(Color::BLACK, 0.55),
    );
    c.stroke_with(
        Line::new(pt(outer, 0.0), pt(outer, h)),
        1.0,
        with_alpha(Color::WHITE, 0.14),
    );
}

/// What goes over the panel gradient of the body `r`: the surface, the bevels and the line that
/// parts the name from the controls.
pub(crate) fn body<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, style: PanelStyle, r: Rect) {
    match style.surface {
        Surface::Brushed => brushed(c, r),
        Surface::Lacquer => {
            // A soft sheen across the lacquer.
            c.fill_with(
                r,
                Brush::Gradient(
                    Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                        with_alpha(Color::WHITE, 0.0),
                        with_alpha(Color::WHITE, 0.16),
                        with_alpha(Color::WHITE, 0.0),
                    ]),
                ),
            );
        }
        Surface::Band(color) => c.fill_with(Rect::new(r.x0, 0.0, r.x1, BAND_H), color),
        Surface::NightDrive { horizon, sun } => night_drive(c, r.y1, horizon, sun),
    }
    if !matches!(style.surface, Surface::Band(_)) {
        c.stroke_with(
            Line::new(pt(r.x0, 0.5), pt(r.x1, 0.5)),
            1.0,
            theme.bevel_light,
        );
    }
    c.stroke_with(
        Line::new(pt(r.x0, r.y1 - 0.5), pt(r.x1, r.y1 - 0.5)),
        1.0,
        theme.bevel_dark,
    );
    // The name is printed on the panel; an engraved line parts it from the controls.
    let x = PLATE_X.1 + 3.0;
    if r.height() > 60.0 {
        c.stroke_with(
            Line::new(pt(x, 8.0), pt(x, r.y1 - 8.0)),
            1.0,
            with_alpha(theme.text_muted, 0.45),
        );
    }
}

/// The part of the name column the picture may use: under the name, and above everything the
/// rack writes on the foot of the plate (group chip, CPU figure, patch strip, fold button).
/// `None` on a panel too short for it.
fn art_area(height: f64) -> Option<Rect> {
    let area = Rect::new(PLATE_X.0, 96.0, PLATE_X.1, height - 54.0);
    (area.height() >= 120.0).then_some(area)
}

/// A striped sun setting behind a horizon, over a perspective grid, with a few stars.
fn night_drive<C: Canvas + ?Sized>(c: &mut C, height: f64, horizon: Color, sun: [Color; 2]) {
    let Some(area) = art_area(height) else { return };
    c.push_clip(&area.into());
    let cx = area.center().x;
    let sky = area.y0 + area.height() * 0.56;
    let radius = (area.width() * 0.44).min((sky - area.y0) * 0.45);

    let mut stars = BezPath::new();
    for (i, (fx, fy)) in [
        (0.14, 0.06),
        (0.72, 0.03),
        (0.46, 0.17),
        (0.90, 0.24),
        (0.08, 0.31),
        (0.62, 0.36),
        (0.30, 0.46),
        (0.84, 0.50),
    ]
    .into_iter()
    .enumerate()
    {
        let at = pt(area.x0 + fx * area.width(), area.y0 + fy * (sky - area.y0));
        let arm = if i % 3 == 0 { 2.2 } else { 1.0 };
        stars.move_to(at - Vec2::new(arm, 0.0));
        stars.line_to(at + Vec2::new(arm, 0.0));
        stars.move_to(at - Vec2::new(0.0, arm));
        stars.line_to(at + Vec2::new(0.0, arm));
    }
    c.stroke(
        &stars.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.6)),
    );

    // The sun, cut into slices by gaps that widen on the way down. Its foot is under the
    // horizon.
    let middle = sky - radius * 0.72;
    let top = middle - radius;
    let mut slices = BezPath::new();
    let mut y = top;
    let (mut band, mut gap) = (radius * 0.95, 1.0);
    while y < sky {
        sun_slice(&mut slices, pt(cx, middle), radius, y, (y + band).min(sky));
        y += band + gap;
        band = (band * 0.34).max(3.2).min(radius * 0.26);
        gap += 0.75;
    }
    c.fill(&slices.into(), &vgrad(top, sky, sun[0], sun[1]));

    c.fill_with(
        Rect::new(area.x0, sky, area.x1, area.y1),
        vgrad(
            sky,
            area.y1,
            with_alpha(horizon, 0.28),
            with_alpha(horizon, 0.0),
        ),
    );
    let mut grid = BezPath::new();
    // Lines across, further apart as they come nearer.
    let mut step = 4.0;
    let mut y = sky + step;
    while y < area.y1 - 1.0 {
        grid.move_to(pt(area.x0, y));
        grid.line_to(pt(area.x1, y));
        step *= 1.3;
        y += step;
    }
    // Lines into the distance, fanning out from under the sun.
    for i in -4..=4 {
        let spread = f64::from(i);
        grid.move_to(pt(cx + spread * 5.0, sky));
        grid.line_to(pt(cx + spread * 30.0, area.y1));
    }
    // The grid dies away towards the foot, so the picture has no hard lower edge.
    c.stroke(
        &grid.into(),
        &Stroke::new(0.8),
        &vgrad(
            sky,
            area.y1,
            with_alpha(horizon, 0.85),
            with_alpha(horizon, 0.08),
        ),
    );
    let line = Line::new(pt(area.x0, sky), pt(area.x1, sky));
    c.stroke_with(line, 4.0, with_alpha(horizon, 0.3));
    c.stroke_with(line, 1.2, mix(horizon, Color::WHITE, 0.55));
    c.pop_clip();
}

/// Adds the slice of the disc at `center` between the heights `y0` and `y1` to `path`.
fn sun_slice(path: &mut BezPath, center: Point, radius: f64, y0: f64, y1: f64) {
    const STEPS: u32 = 16;
    // The edge is walked by angle from the top of the disc, so it stays round where it is flat.
    let angle = |y: f64| ((center.y - y) / radius).clamp(-1.0, 1.0).acos();
    let (a0, a1) = (angle(y0), angle(y1));
    let at = |i: u32, side: f64| {
        let a = a0 + (a1 - a0) * f64::from(i) / f64::from(STEPS);
        pt(
            center.x + side * radius * a.sin(),
            center.y - radius * a.cos(),
        )
    };
    path.move_to(at(0, -1.0));
    for i in 0..=STEPS {
        path.line_to(at(i, 1.0));
    }
    for i in (0..=STEPS).rev() {
        path.line_to(at(i, -1.0));
    }
    path.close_path();
}

/// A device's name: as it is, or slanted over an offset shadow.
pub(crate) fn name<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, run: TextRun) {
    let Some(Lettering::Neon { shadow, .. }) = theme.skin.map(|s| s.lettering) else {
        c.text(&run);
        return;
    };
    // A shear about the baseline: the baseline stays where it was.
    c.push_transform(Affine::new([1.0, 0.0, -SLANT, 1.0, SLANT * run.pos.y, 0.0]));
    let mut under = run.clone();
    under.pos += Vec2::new(1.3, 1.3);
    under.color = shadow;
    c.text(&under);
    c.text(&run);
    c.pop_transform();
}

/// Brushed metal: short horizontal strokes, one path light and one dark.
fn brushed<C: Canvas + ?Sized>(c: &mut C, r: Rect) {
    let mut light = BezPath::new();
    let mut dark = BezPath::new();
    let width = r.width();
    let mut y = r.y0 + 1.5;
    let mut i = 0u32;
    while y < r.y1 {
        // A fixed scatter: the same panel is brushed the same way every time.
        let split = r.x0 + width * f64::from((i * 37 + 11) % 97) / 97.0;
        light.move_to(pt(r.x0, y));
        light.line_to(pt(split, y));
        let other = if i.is_multiple_of(3) {
            &mut dark
        } else {
            &mut light
        };
        other.move_to(pt(split, y + 0.9));
        other.line_to(pt(r.x1, y + 0.9));
        y += 2.6;
        i += 1;
    }
    c.stroke(
        &light.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.2)),
    );
    c.stroke(
        &dark.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::BLACK, 0.07)),
    );
}

/// Section lettering with a rule under it.
pub(crate) fn section_title<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, s: &Section) {
    let (ink, rule) = match theme.skin.map(|k| k.lettering) {
        Some(Lettering::Neon { title, shadow }) => (
            title,
            Brush::Gradient(
                Gradient::new_linear(pt(s.rect.x0, 0.0), pt(s.rect.x1, 0.0))
                    .with_stops([shadow, with_alpha(title, 0.45)]),
            ),
        ),
        _ => (theme.text, solid(theme.section_line)),
    };
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            theme.section_size + 0.5,
            ink,
        )
        .weight(700)
        .spacing(0.8),
    );
    c.stroke_with(
        Line::new(
            pt(s.rect.x0, s.rect.y0 + 10.0),
            pt(s.rect.x1, s.rect.y0 + 10.0),
        ),
        1.0,
        rule,
    );
}

/// The point at `r` from `center` at the angle of the normalized knob position `n`.
fn on_sweep(center: Point, r: f64, n: f64) -> Point {
    let a = KNOB_START + n * KNOB_SWEEP;
    center + Vec2::new(a.cos(), a.sin()) * r
}

/// Radius of the black skirt of a knob.
const SKIRT_R: f64 = 13.4;
/// Radius of the metal cap.
const CAP_R: f64 = 7.4;
/// Radius of the value arc, between the skirt and the ticks.
const VALUE_R: f64 = 15.4;

/// The knob of the panel's style. The value is the pointer and, as on the standard knob, an arc
/// from the bottom of the range (from the top for a bipolar param).
pub(crate) fn knob<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    match theme.skin.map(|s| s.knobs) {
        Some(Knobs::Rimmed) => rimmed_knob(c, theme, center, n, bipolar, accent),
        _ => skirted_knob(c, theme, center, n, bipolar, accent),
    }
}

/// The start and end of the value arc of a knob, normalized.
fn value_span(n: f64, bipolar: bool) -> (f64, f64) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    (from.min(n), from.max(n))
}

/// A dark body with a chrome rim inside a lit arc with a soft halo.
fn rimmed_knob<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    const RING_R: f64 = 16.4;
    const BODY_R: f64 = 12.6;
    let arc = |a: f64, b: f64| {
        arc_path(
            center,
            RING_R,
            KNOB_START + a * KNOB_SWEEP,
            (b - a) * KNOB_SWEEP,
        )
    };
    c.stroke(
        &arc(0.0, 1.0).into(),
        &round_stroke(2.2),
        &solid(with_alpha(Color::WHITE, 0.16)),
    );
    let (a, b) = value_span(n, bipolar);
    if b - a > 1e-4 {
        c.stroke(
            &arc(a, b).into(),
            &round_stroke(5.4),
            &solid(with_alpha(accent, 0.28)),
        );
        c.stroke(&arc(a, b).into(), &round_stroke(2.2), &solid(accent));
    }
    c.fill_with(
        Circle::new(center + Vec2::new(0.0, 2.4), BODY_R),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(center, BODY_R),
        vgrad(
            center.y - BODY_R,
            center.y + BODY_R,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    c.stroke_with(
        Circle::new(center, BODY_R - 0.7),
        1.4,
        vgrad(
            center.y - BODY_R,
            center.y + BODY_R,
            rgb(0xf2, 0xef, 0xff),
            rgb(0x55, 0x4d, 0x7e),
        ),
    );
    c.stroke(
        &Line::new(on_sweep(center, 3.5, n), on_sweep(center, BODY_R - 2.4, n)).into(),
        &round_stroke(2.3),
        &solid(theme.knob_pointer),
    );
}

/// A black skirted knob with a fluted grip and a metal cap, inside a ring of printed ticks.
fn skirted_knob<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let t = f64::from(i) / 10.0;
        let out = if i % 5 == 0 { 19.8 } else { 18.6 };
        ticks.move_to(on_sweep(center, 17.0, t));
        ticks.line_to(on_sweep(center, out, t));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(theme.text_muted));
    let (a, b) = value_span(n, bipolar);
    if b - a > 1e-4 {
        c.stroke(
            &arc_path(
                center,
                VALUE_R,
                KNOB_START + a * KNOB_SWEEP,
                (b - a) * KNOB_SWEEP,
            )
            .into(),
            &Stroke::new(2.0),
            &solid(accent),
        );
    }
    c.fill_with(
        Circle::new(center + Vec2::new(1.2, 2.6), SKIRT_R + 0.3),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        Circle::new(center, SKIRT_R),
        vgrad(
            center.y - SKIRT_R,
            center.y + SKIRT_R,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    // The light on the upper left edge of the skirt.
    c.stroke(
        &arc_path(center, SKIRT_R - 0.5, 1.1 * std::f64::consts::PI, 1.3).into(),
        &round_stroke(0.9),
        &solid(with_alpha(Color::WHITE, 0.22)),
    );
    if theme.dark {
        // A black knob on a dark panel needs its edge drawn.
        c.stroke_with(
            Circle::new(center, SKIRT_R),
            0.8,
            with_alpha(Color::WHITE, 0.16),
        );
    }
    c.fill_with(Circle::new(center, 10.4), rgb(0x2b, 0x2d, 0x30));
    let mut flutes = BezPath::new();
    for i in 0..16u32 {
        let a = f64::from(i) * std::f64::consts::PI / 8.0;
        let d = Vec2::new(a.cos(), a.sin());
        flutes.move_to(center + d * 8.2);
        flutes.line_to(center + d * 10.4);
    }
    c.stroke(
        &flutes.into(),
        &Stroke::new(1.3),
        &solid(rgb(0x0c, 0x0d, 0x0e)),
    );
    c.fill_with(
        Circle::new(center, CAP_R),
        vgrad(
            center.y - CAP_R,
            center.y + CAP_R,
            rgb(0xee, 0xef, 0xf0),
            rgb(0x87, 0x8b, 0x90),
        ),
    );
    // One pointer over the two materials: dark on the metal, white on the black.
    c.stroke(
        &Line::new(on_sweep(center, 1.6, n), on_sweep(center, CAP_R - 0.6, n)).into(),
        &round_stroke(1.8),
        &solid(rgb(0x17, 0x18, 0x1a)),
    );
    c.stroke(
        &Line::new(
            on_sweep(center, CAP_R + 0.9, n),
            on_sweep(center, SKIRT_R - 0.7, n),
        )
        .into(),
        &round_stroke(2.3),
        &solid(theme.knob_pointer),
    );
}

/// A fader: a slot in the panel, a scale and a cap (black with a metal line, or chrome and a
/// lit track).
pub(crate) fn fader<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, r: Rect, n: f64, accent: Color) {
    let (x, top, bottom) = crate::paint::fader_travel(r);
    let mut ticks = BezPath::new();
    for i in 0..=8u32 {
        let y = top + (bottom - top) * f64::from(i) / 8.0;
        let w = if i % 4 == 0 { 5.0 } else { 3.0 };
        ticks.move_to(pt(x - 9.0 - w, y));
        ticks.line_to(pt(x - 9.0, y));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(theme.text_muted));
    c.fill_with(
        RoundedRect::new(x - 2.8, top - 2.0, x + 2.8, bottom + 2.0, 2.8),
        theme.knob_track,
    );
    let y = bottom - (bottom - top) * n;
    let chrome = theme.skin.is_some_and(|s| s.knobs == Knobs::Rimmed);
    if chrome {
        c.stroke(
            &Line::new(pt(x, bottom), pt(x, y)).into(),
            &round_stroke(5.4),
            &solid(with_alpha(accent, 0.28)),
        );
    }
    c.stroke(
        &Line::new(pt(x, bottom), pt(x, y)).into(),
        &round_stroke(2.2),
        &solid(accent),
    );
    let cap = Rect::new(x - 10.0, y - 5.5, x + 10.0, y + 5.5);
    c.fill_with(
        RoundedRect::from_rect(cap + Vec2::new(1.0, 2.5), 2.5),
        with_alpha(Color::BLACK, 0.35),
    );
    let (face, line) = if chrome {
        (
            vgrad(cap.y0, cap.y1, rgb(0xf2, 0xef, 0xff), rgb(0x76, 0x6e, 0x9e)),
            theme.knob_bottom,
        )
    } else {
        (
            vgrad(cap.y0, cap.y1, theme.knob_top, theme.knob_bottom),
            rgb(0xd8, 0xda, 0xdc),
        )
    };
    c.fill_with(RoundedRect::from_rect(cap, 2.5), face);
    c.stroke_with(
        Line::new(pt(cap.x0 + 2.0, y), pt(cap.x1 - 2.0, y)),
        1.8,
        line,
    );
}

/// The surround of a display window.
pub(crate) fn window<C: Canvas + ?Sized>(c: &mut C, style: PanelStyle, window: Rect) {
    match style.windows {
        // Shadow above, light below.
        Windows::Bezel => c.stroke_with(
            RoundedRect::from_rect(window.inset(0.5), 3.5),
            1.0,
            Brush::Gradient(
                Gradient::new_linear(pt(0.0, window.y0), pt(0.0, window.y1)).with_stops([
                    with_alpha(Color::BLACK, 0.7),
                    with_alpha(Color::WHITE, 0.55),
                ]),
            ),
        ),
        Windows::Outline(color) => c.stroke_with(
            RoundedRect::from_rect(window, 3.0),
            1.0,
            with_alpha(color, 0.8),
        ),
    }
}

/// The colour of the pads of the row of `pad`, from the bottom row up.
fn row_color(pad: u8) -> Color {
    match (pad - 1) / 4 {
        0 => rgb(0xe8, 0x62, 0x48),
        1 => rgb(0xf0, 0x92, 0x36),
        2 => rgb(0xec, 0xc6, 0x40),
        _ => rgb(0xec, 0xe6, 0xd8),
    }
}

/// Dark lettering on a loaded pad.
pub(crate) const PAD_INK: Color = rgb(0x17, 0x11, 0x0c);

/// The face of a pad before a hit lights it: the row's colour, or a dark tint of it when empty.
pub(crate) fn pad_face(theme: &Theme, pad: u8, loaded: bool) -> Color {
    if loaded {
        row_color(pad)
    } else {
        mix(theme.panel_bottom, row_color(pad), 0.16)
    }
}

/// One drum pad: a coloured rubber key with its number and sample name. The selected pad has a
/// white frame and lamp, a pad just played flashes towards white.
pub(crate) fn drum_pad<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    r: Rect,
    pad: u8,
    name: &str,
    selected: bool,
    lit: f32,
) {
    let loaded = !name.is_empty();
    let face = mix(pad_face(theme, pad, loaded), Color::WHITE, 0.75 * lit);
    let ink = if loaded || lit > 0.5 {
        PAD_INK
    } else {
        theme.text_muted
    };
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(1.0, 2.0), 5.0),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        RoundedRect::from_rect(r, 5.0),
        vgrad(r.y0, r.y1, mix(face, Color::WHITE, 0.08), face),
    );
    if loaded {
        c.stroke(
            &Line::new(pt(r.x0 + 5.0, r.y0 + 1.6), pt(r.x1 - 5.0, r.y0 + 1.6)).into(),
            &round_stroke(1.2),
            &solid(with_alpha(Color::WHITE, 0.55)),
        );
    }
    if selected || lit > 0.05 {
        c.stroke_with(
            RoundedRect::from_rect(r.inset(-0.8), 5.5),
            2.0,
            if lit > 0.05 {
                mix(theme.panel_top, Color::WHITE, lit)
            } else {
                Color::WHITE
            },
        );
    }
    if selected {
        let lamp = pt(r.x1 - 8.0, r.y0 + 8.0);
        c.fill_with(Circle::new(lamp, 3.8), rgb(0x17, 0x11, 0x0c));
        c.fill_with(Circle::new(lamp, 2.2), Color::WHITE);
    }
    c.text(&TextRun::new(pad.to_string(), pt(r.x0 + 5.0, r.y0 + 11.0), 9.0, ink).weight(700));
    if loaded {
        let lines = wrap_pad_name(name, r.width() - 8.0, PAD_NAME_SIZE);
        let first = r.center().y + 4.0 - (lines.len() as f64 - 1.0) * 7.0;
        for (n, line) in lines.into_iter().enumerate() {
            c.text(
                &TextRun::new(
                    line,
                    pt(r.center().x, first + n as f64 * 14.0),
                    PAD_NAME_SIZE,
                    ink,
                )
                .align(Align::Center)
                .weight(700),
            );
        }
    } else {
        c.text(
            &TextRun::new("empty", pt(r.center().x, r.center().y + 4.0), 9.0, ink)
                .align(Align::Center),
        );
    }
}

/// The cap colour of drawbar `n`: the standard three, a little richer.
fn drawbar_color(n: usize) -> Color {
    let standard = bar_color(n).to_rgba8();
    match (standard.r, standard.g) {
        (r, _) if r > 200 => rgb(0xf8, 0xf3, 0xe6),
        (r, _) if r > 60 => rgb(0x74, 0x3b, 0x20),
        _ => rgb(0x1c, 0x1b, 0x1a),
    }
}

/// One drawbar: a slot in the panel, the metal bar with its marks and a moulded handle.
pub(crate) fn drawbar<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    r: Rect,
    n: usize,
    pos: f64,
    number: i32,
    label: &str,
) {
    let (x, top, bottom) = drawbar_travel(r);
    c.text(
        &TextRun::new(number.to_string(), pt(x, r.y0 + 9.0), 9.0, theme.text)
            .weight(700)
            .align(Align::Center),
    );
    c.fill_with(
        RoundedRect::new(x - 4.0, top - 2.0, x + 4.0, bottom + 2.0, 3.0),
        theme.knob_track,
    );
    let mut ticks = BezPath::new();
    for i in 0..=8u32 {
        let y = top + (bottom - top) * f64::from(i) / 8.0;
        let len = if i % 4 == 0 { 4.5 } else { 3.0 };
        ticks.move_to(pt(x + 6.0, y));
        ticks.line_to(pt(x + 6.0 + len, y));
    }
    c.stroke(
        &ticks.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(theme.text_muted, 0.7)),
    );
    let y = top + (bottom - top) * pos;
    let body = drawbar_color(n);
    if y > top {
        // The metal bar, with a notch at every position pulled out.
        let shaft = Rect::new(x - 3.2, top, x + 3.2, y);
        c.fill_with(
            shaft,
            Brush::Gradient(
                Gradient::new_linear(pt(shaft.x0, 0.0), pt(shaft.x1, 0.0)).with_stops([
                    rgb(0x8d, 0x8a, 0x84),
                    rgb(0xe6, 0xe2, 0xd8),
                    rgb(0x7a, 0x77, 0x72),
                ]),
            ),
        );
        let mut notches = BezPath::new();
        for i in 1..=8u32 {
            let ny = y - (bottom - top) * f64::from(i) / 8.0;
            if ny > top + 1.0 {
                notches.move_to(pt(shaft.x0, ny));
                notches.line_to(pt(shaft.x1, ny));
            }
        }
        c.stroke(
            &notches.into(),
            &Stroke::new(0.7),
            &solid(with_alpha(Color::BLACK, 0.45)),
        );
    }
    // Slimmer than the standard handle: with its edge and shadow it clears the number at 0 and
    // the footage at 8.
    let cap = Rect::new(x - 10.0, y - 4.0, x + 10.0, y + 4.0);
    c.fill_with(
        RoundedRect::from_rect(cap + Vec2::new(0.8, 0.6), 3.0),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        RoundedRect::from_rect(cap, 3.0),
        vgrad(
            cap.y0,
            cap.y1,
            mix(body, Color::WHITE, 0.18),
            mix(body, Color::BLACK, 0.12),
        ),
    );
    c.stroke_with(
        RoundedRect::from_rect(cap, 3.0),
        0.8,
        with_alpha(Color::BLACK, 0.6),
    );
    c.stroke(
        &Line::new(pt(cap.x0 + 4.0, y), pt(cap.x1 - 4.0, y)).into(),
        &round_stroke(1.3),
        &solid(mix(body, theme.text_muted, 0.6)),
    );
    c.text(
        &TextRun::new(label, pt(x, r.y1 - 3.0), 8.0, theme.text)
            .weight(600)
            .align(Align::Center),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::tests::{contrast, skinned_themes};

    #[test]
    fn the_lettering_of_every_pad_reads() {
        for (id, theme, _) in skinned_themes() {
            for pad in 1..=16 {
                // A loaded pad is a gradient from a lighter top to its face.
                let face = pad_face(&theme, pad, true);
                assert!(contrast(PAD_INK, face) >= 4.5, "{id} pad {pad}");
                let empty = pad_face(&theme, pad, false);
                let lighter = mix(empty, Color::WHITE, 0.08);
                if theme.dark {
                    let c = contrast(theme.text_muted, lighter);
                    assert!(c >= 4.5, "{id} empty pad {pad} is {c:.2}");
                }
            }
        }
    }

    #[test]
    fn a_drawbar_handle_clears_its_number_and_its_footage() {
        use crate::display_list::{DisplayList, Op};
        use vello::kurbo::Shape;
        // The organ's cell height is the least that matters: the travel follows the cell.
        let cell = Rect::new(100.0, 20.0, 126.0, 110.0);
        for (id, theme, _) in skinned_themes() {
            for (pos, number) in [(0.0, 0), (1.0, 8)] {
                let mut list = DisplayList::new();
                drawbar(&mut list, &theme, cell, 0, pos, number, "5 1/3'");
                // From the ascent of a text to its baseline.
                let texts: Vec<Rect> = list
                    .ops()
                    .iter()
                    .filter_map(|op| match op {
                        Op::Text(t) => {
                            let size = f64::from(t.size);
                            let w = crate::paint::estimate_width(&t.text, t.size);
                            Some(Rect::new(
                                t.pos.x - w / 2.0,
                                t.pos.y - 0.8 * size,
                                t.pos.x + w / 2.0,
                                t.pos.y,
                            ))
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(texts.len(), 2);
                for op in list.ops() {
                    let drawn = match op {
                        Op::Fill { shape, .. } => shape.to_path().bounding_box(),
                        Op::Stroke { shape, stroke, .. } => shape
                            .to_path()
                            .bounding_box()
                            .inflate(stroke.width / 2.0, stroke.width / 2.0),
                        _ => continue,
                    };
                    for text in &texts {
                        let hit = drawn.intersect(*text);
                        assert!(
                            hit.width() <= 0.0 || hit.height() <= 0.0,
                            "{id} at {number}: {drawn:?} covers {text:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_picture_keeps_off_the_name_and_off_the_foot_of_the_plate() {
        for units in 1..=8u8 {
            let height = f64::from(units) * f64::from(atomik_device_sdk::RACK_UNIT);
            let Some(art) = art_area(height) else {
                continue;
            };
            let plate = crate::paint::plate_rect(height, false);
            let strip = crate::paint::patch_strip(height);
            // The group chip is the highest thing the rack writes on the foot.
            assert!(art.y1 < plate.y1 - 44.0);
            assert!(art.y1 < strip.name.y0);
            assert!(art.y1 < crate::paint::fold_button_center(height, false).y - 7.0);
            // Two lines of name, the caption and the bar are above it.
            assert!(art.y0 >= plate.y0 + 90.0);
            assert!(art.x0 >= plate.x0 && art.x1 <= plate.x1);
        }
        assert!(art_area(7.0 * f64::from(atomik_device_sdk::RACK_UNIT)).is_some());
    }
}
