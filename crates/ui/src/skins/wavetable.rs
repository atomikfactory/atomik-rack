//! The skins of the Wavetable Synth: Hardware, Synthwave and Contour.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::{contour as ring, scatter};
use crate::theme::{Theme, mix};
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.wavetable-synth";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Synthwave => Some(synthwave()),
        SkinId::Contour => Some(contour()),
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

/// One cycle of a wave that goes from a sine (`k` 0) towards a saw (`k` 1), at `f` of the cycle.
fn morph_wave(f: f64, k: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    let saw: f64 = (1..=6)
        .map(|h| (tau * f64::from(h) * f).sin() / f64::from(h))
        .sum();
    (1.0 - k) * (tau * f).sin() + k * saw * 0.62
}

/// Adds the cycle of [`morph_wave`] across `r` to `path`.
fn add_wave(path: &mut BezPath, r: Rect, k: f64) {
    const STEPS: u32 = 48;
    for i in 0..=STEPS {
        let f = f64::from(i) / f64::from(STEPS);
        let p = pt(
            r.x0 + f * r.width(),
            r.center().y - morph_wave(f, k) * r.height() / 2.0,
        );
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
}

// ---- Hardware ----

/// The blue a laboratory instrument is printed in.
const PRINT: Color = rgb(0x12, 0x35, 0x80);
/// The one red mark of the instrument.
const SIGNAL: Color = rgb(0xaa, 0x2c, 0x16);

/// Pale grey laboratory instrument, blue printing: collet knobs on printed dials, a chart of
/// the table positions and two signal sockets.
fn hardware() -> Look {
    let top = rgb(0xdc, 0xdf, 0xdf);
    let mut t = skin_base(
        top,
        rgb(0xc4, 0xc9, 0xcb),
        rgb(0x0c, 0x1a, 0x40),
        PRINT,
        rgb(0x93, 0x99, 0x9e),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = PRINT.with_alpha(0.8);
    t.knob_top = rgb(0x5b, 0x66, 0x72);
    t.knob_bottom = rgb(0x27, 0x2e, 0x38);
    t.knob_track = rgb(0x1f, 0x26, 0x33);
    t.lcd = rgb(0x0b, 0x14, 0x22);
    t.button = rgb(0x22, 0x30, 0x4e);
    t.led_off = rgb(0x6b, 0x35, 0x2e);
    let mut style = PanelStyle {
        ears: Ears::Custom(vented_ear),
        surface: Surface::Custom(lab_surface),
        picture: Some(chart),
        knobs: Knobs::Custom(collet_knob),
        windows: Windows::Custom(lab_window),
        lcd_text: rgb(0x9c, 0xe4, 0xff),
        lcd_muted: rgb(0x92, 0xa9, 0xc6),
        button_text: rgb(0xf2, 0xf5, 0xf8),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = rgb(0x84, 0xdc, 0xff);
    style.display.series[1] = rgb(0xff, 0xc2, 0x66);
    style.display.rule = rgb(0x92, 0xa9, 0xc6).with_alpha(0.4);
    Look::new(t, SIGNAL, style)
}

/// A grey rack ear with rows of ventilation slots.
fn vented_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                rgb(0xb4, 0xba, 0xbe),
                rgb(0x9a, 0xa0, 0xa6),
                rgb(0x84, 0x8a, 0x90),
            ]),
        ),
    );
    let mut slots = BezPath::new();
    let mut y = r.y0 + 26.0;
    while y < r.y1 - 20.0 {
        slots.move_to(pt(r.x0 + 4.5, y));
        slots.line_to(pt(r.x1 - 4.5, y));
        y += 6.0;
    }
    c.stroke(
        &slots.into(),
        &round_stroke(2.4),
        &solid(rgb(0x4a, 0x50, 0x57)),
    );
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.0,
        with_alpha(Color::BLACK, 0.45),
    );
}

/// A blue double frame printed around the whole panel face.
fn lab_surface(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(r.inset(-3.0), 0.8, with_alpha(PRINT, 0.4));
    c.stroke_with(
        Line::new(pt(r.x0 + 3.0, r.y1 - 5.0), pt(r.x1 - 3.0, r.y1 - 5.0)),
        1.6,
        with_alpha(PRINT, 0.4),
    );
}

/// A dark tube screen in a pale moulded surround.
fn lab_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(1.6), 5.0),
        2.2,
        vgrad(r.y0, r.y1, rgb(0x8a, 0x91, 0x97), rgb(0xf4, 0xf6, 0xf6)),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.2), 3.5),
        1.0,
        with_alpha(PRINT, 0.9),
    );
}

/// A fine printed dial with a slate collet knob and a pale cap.
fn collet_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=20u32 {
        let f = f64::from(i) / 20.0;
        ticks.move_to(on(at, 16.0, f));
        ticks.line_to(on(at, if i % 5 == 0 { 19.5 } else { 17.8 }, f));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.8), &solid(PRINT));
    if let Some(arc) = value_arc(at, 14.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.4), 12.6),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(at, 12.4),
        vgrad(at.y - 12.4, at.y + 12.4, t.knob_top, t.knob_bottom),
    );
    c.fill_with(
        Circle::new(at, 7.0),
        vgrad(
            at.y - 7.0,
            at.y + 7.0,
            rgb(0xf6, 0xf7, 0xf7),
            rgb(0xa9, 0xb0, 0xb6),
        ),
    );
    c.stroke(
        &Line::new(at, on(at, 6.6, n)).into(),
        &round_stroke(1.4),
        &solid(t.knob_bottom),
    );
    c.stroke(
        &Line::new(on(at, 7.4, n), on(at, 11.6, n)).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// The printed chart of the table positions, from sine to saw, over two signal sockets.
fn chart(c: &mut DisplayList, t: &Theme, area: Rect) {
    let sockets = if area.height() > 240.0 { 96.0 } else { 0.0 };
    let frame = Rect::new(
        area.x0 + 3.0,
        area.y0 + 4.0,
        area.x1 - 3.0,
        area.y1 - sockets,
    );
    c.fill_with(frame, with_alpha(Color::WHITE, 0.45));
    c.stroke_with(frame, 1.0, PRINT);
    let rows = ((frame.height() / 46.0) as u32).clamp(1, 8);
    let row = frame.height() / f64::from(rows);
    let (mut grid, mut waves, mut hot) = (BezPath::new(), BezPath::new(), BezPath::new());
    for i in 1..8 {
        let x = frame.x0 + frame.width() * f64::from(i) / 8.0;
        grid.move_to(pt(x, frame.y0));
        grid.line_to(pt(x, frame.y1));
    }
    for k in 0..rows {
        let top = frame.y0 + row * f64::from(k);
        let mid = top + row / 2.0;
        grid.move_to(pt(frame.x0, mid));
        grid.line_to(pt(frame.x1, mid));
        let r = Rect::new(
            frame.x0 + 6.0,
            mid - row * 0.3,
            frame.x1 - 6.0,
            mid + row * 0.3,
        );
        let shape = f64::from(k) / f64::from(rows.max(2) - 1);
        add_wave(if k == rows / 2 { &mut hot } else { &mut waves }, r, shape);
    }
    c.stroke(
        &grid.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(PRINT, 0.22)),
    );
    c.stroke(&waves.into(), &round_stroke(1.3), &solid(PRINT));
    c.stroke(&hot.into(), &round_stroke(1.9), &solid(SIGNAL));
    if sockets == 0.0 {
        return;
    }
    let cx = area.center().x;
    for (k, mark) in [(0.0, 1), (1.0, 2)] {
        let at = pt(cx - 19.0 + 38.0 * k, area.y1 - 52.0);
        c.fill_with(
            Circle::new(at + Vec2::new(1.0, 2.0), 15.0),
            with_alpha(Color::BLACK, 0.28),
        );
        c.fill_with(
            Circle::new(at, 15.0),
            vgrad(
                at.y - 15.0,
                at.y + 15.0,
                rgb(0xf4, 0xf5, 0xf6),
                rgb(0x7d, 0x84, 0x8b),
            ),
        );
        c.fill_with(Circle::new(at, 9.5), t.knob_bottom);
        c.stroke_with(Circle::new(at, 6.0), 2.0, rgb(0xd7, 0xdb, 0xde));
        c.fill_with(Circle::new(at, 1.8), rgb(0xe0, 0xb4, 0x50));
        // One dot for the first socket, two for the second.
        for d in 0..mark {
            let x = at.x + (f64::from(d) - f64::from(mark - 1) / 2.0) * 6.0;
            c.fill_with(Circle::new(pt(x, at.y + 24.0), 2.0), PRINT);
        }
    }
}

// ---- Synthwave ----

/// The near lines of the terrain.
const CYAN: Color = rgb(0x4c, 0xe6, 0xff);
/// The far lines and the frames.
const VIOLET: Color = rgb(0xa4, 0x62, 0xff);

/// Electric cyan and violet on a blue-black night, with a terrain of waves in wire.
fn synthwave() -> Look {
    let top = rgb(0x0a, 0x10, 0x2c);
    let mut t = skin_base(
        top,
        rgb(0x1d, 0x0f, 0x45),
        rgb(0xee, 0xf6, 0xff),
        rgb(0xbf, 0xcd, 0xf0),
        rgb(0x07, 0x09, 0x18),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.screw_light = rgb(0xa8, 0xb8, 0xdc);
    t.screw_dark = rgb(0x34, 0x40, 0x66);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 40);
    t.knob_top = rgb(0x1d, 0x2c, 0x5c);
    t.knob_bottom = rgb(0x06, 0x0a, 0x1c);
    t.knob_track = rgb(0x05, 0x08, 0x18);
    t.led_off = rgb(0x2a, 0x2c, 0x66);
    t.lcd = rgb(0x03, 0x06, 0x14);
    t.button = rgb(0x0e, 0x16, 0x38);
    t.name_size = 15.0;
    let mut style = PanelStyle {
        ears: Ears::Neon(VIOLET),
        surface: Surface::Custom(night_surface),
        picture: Some(wire_terrain),
        lettering: Lettering::Custom {
            caption: CYAN,
            name: wire_name,
            section: wave_title,
        },
        knobs: Knobs::Custom(segment_knob),
        windows: Windows::Custom(bracket_window),
        lcd_text: CYAN,
        lcd_muted: rgb(0x8f, 0x9c, 0xdc),
        button_text: rgb(0xe9, 0xfb, 0xff),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = CYAN;
    style.display.series[1] = rgb(0xc6, 0x94, 0xff);
    style.display.rule = VIOLET.with_alpha(0.5);
    Look::new(t, CYAN, style)
}

/// A faint perspective floor along the foot of the panel.
fn night_surface(c: &mut DisplayList, _: &Theme, r: Rect) {
    let y0 = r.y1 - (r.height() * 0.12).min(60.0);
    let mut floor = BezPath::new();
    let mut step = 5.0;
    let mut y = y0;
    while y < r.y1 {
        floor.move_to(pt(r.x0, y));
        floor.line_to(pt(r.x1, y));
        y += step;
        step *= 1.45;
    }
    let cx = r.center().x;
    for i in -9..=9 {
        floor.move_to(pt(cx + f64::from(i) * 34.0, y0));
        floor.line_to(pt(cx + f64::from(i) * 62.0, r.y1));
    }
    c.stroke(
        &floor.into(),
        &Stroke::new(0.6),
        &solid(with_alpha(VIOLET, 0.12)),
    );
}

/// The name leaning, with a violet shadow under it.
fn wire_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.push_transform(Affine::new([1.0, 0.0, -0.18, 1.0, 0.18 * run.pos.y, 0.0]));
    let mut under = run.clone();
    under.pos += Vec2::new(1.3, 1.3);
    under.color = rgb(0x8a, 0x3c, 0xf0);
    c.text(&under);
    c.text(&run);
    c.pop_transform();
}

/// A title over a violet rule that breaks into two cycles of a wave at its end.
fn wave_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, CYAN);
    let y = s.rect.y0 + 10.0;
    let wave = (s.rect.width() * 0.35).min(36.0);
    let mut p = BezPath::new();
    p.move_to(pt(s.rect.x0, y));
    p.line_to(pt(s.rect.x1 - wave, y));
    for i in 1..=24u32 {
        let f = f64::from(i) / 24.0;
        p.line_to(pt(
            s.rect.x1 - wave + wave * f,
            y - (f * 2.0 * std::f64::consts::TAU).sin() * 2.2,
        ));
    }
    c.stroke(&p.into(), &Stroke::new(1.0), &solid(VIOLET));
}

/// A dark disc inside a ring of lit segments, violet at the low end and cyan at the high.
fn segment_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, _: Color) {
    const SEGMENTS: u32 = 15;
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    let (mut off, mut low, mut high) = (BezPath::new(), BezPath::new(), BezPath::new());
    for i in 0..SEGMENTS {
        let f = (f64::from(i) + 0.5) / f64::from(SEGMENTS);
        let lit = b - a > 1e-4 && f >= a - 0.02 && f <= b + 0.02;
        let path = match (lit, f < 0.5) {
            (false, _) => &mut off,
            (true, true) => &mut low,
            (true, false) => &mut high,
        };
        path.move_to(on(at, 14.6, f));
        path.line_to(on(at, 18.4, f));
    }
    c.stroke(
        &off.into(),
        &Stroke::new(1.8),
        &solid(with_alpha(VIOLET, 0.28)),
    );
    c.stroke(&low.into(), &Stroke::new(2.4), &solid(VIOLET));
    c.stroke(&high.into(), &Stroke::new(2.4), &solid(CYAN));
    c.fill_with(
        Circle::new(at, 12.0),
        vgrad(at.y - 12.0, at.y + 12.0, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(Circle::new(at, 12.0), 1.0, with_alpha(CYAN, 0.75));
    c.stroke(
        &Line::new(on(at, 3.0, n), on(at, 10.0, n)).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// Corner brackets around a screen.
fn bracket_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 0.8, with_alpha(VIOLET, 0.6));
    let k = (r.height() * 0.3).min(9.0);
    let mut p = BezPath::new();
    for (corner, dx, dy) in [
        (pt(r.x0, r.y0), 1.0, 1.0),
        (pt(r.x1, r.y0), -1.0, 1.0),
        (pt(r.x0, r.y1), 1.0, -1.0),
        (pt(r.x1, r.y1), -1.0, -1.0),
    ] {
        p.move_to(corner + Vec2::new(dx * k, 0.0));
        p.line_to(corner);
        p.line_to(corner + Vec2::new(0.0, dy * k));
    }
    c.stroke(&p.into(), &Stroke::new(1.8), &solid(CYAN));
}

/// A globe of wire low in a starry sky over mountains of stacked waves, drawn as a mesh.
fn wire_terrain(c: &mut DisplayList, t: &Theme, area: Rect) {
    let horizon = area.y0 + area.height() * 0.46;
    let mut stars = BezPath::new();
    for (i, at) in scatter(Rect::new(area.x0, area.y0, area.x1, horizon), 26, 5)
        .into_iter()
        .enumerate()
    {
        let arm = if i % 7 == 0 { 2.0 } else { 0.5 };
        stars.move_to(at - Vec2::new(arm, 0.0));
        stars.line_to(at + Vec2::new(arm, 0.0));
        if arm > 1.0 {
            stars.move_to(at - Vec2::new(0.0, arm));
            stars.line_to(at + Vec2::new(0.0, arm));
        }
    }
    c.stroke(
        &stars.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(Color::WHITE, 0.7)),
    );

    // The globe: meridians and parallels.
    let radius = (area.width() * 0.34).min((horizon - area.y0) * 0.3);
    let mid = pt(area.center().x, horizon - radius * 1.55);
    c.fill_with(Circle::new(mid, radius * 1.3), with_alpha(VIOLET, 0.14));
    c.fill_with(Circle::new(mid, radius), rgb(0x12, 0x10, 0x3c));
    let mut wire = BezPath::new();
    for k in [0.3, 0.68, 1.0] {
        let e = vello::kurbo::Ellipse::new(mid, (radius * k, radius), 0.0);
        wire.extend(vello::kurbo::Shape::path_elements(&e, 0.1));
    }
    for k in [-0.66, -0.33, 0.0, 0.33, 0.66] {
        let y = mid.y + radius * k;
        let w = radius * (1.0 - k * k).sqrt();
        wire.move_to(pt(mid.x - w, y));
        wire.line_to(pt(mid.x + w, y));
    }
    c.stroke(
        &wire.into(),
        &Stroke::new(0.8),
        &vgrad(mid.y - radius, mid.y + radius, CYAN, VIOLET),
    );

    // The terrain, back to front: each row hides what stands behind it.
    const ROWS: u32 = 12;
    const COLS: u32 = 32;
    const RIB: usize = 4;
    let depth = area.y1 - horizon;
    let ground = rgb(0x0d, 0x0a, 0x2a);
    let point = |row: u32, col: u32| {
        let z = f64::from(row) / f64::from(ROWS - 1);
        let f = f64::from(col) / f64::from(COLS);
        // A valley down the middle, its walls higher as they come nearer.
        let wall = 0.28 + (2.0 * f - 1.0).abs().powf(1.4);
        // Two cycles of one wave in each row, drifting from row to row.
        let wave = 0.55 + 0.45 * ((f * 2.25 + z * 1.6) * std::f64::consts::TAU).sin();
        let y = horizon + depth * z.powf(1.35) * 0.96;
        let rise = wall * wave * (12.0 + 34.0 * z) * (depth / 260.0).min(1.3);
        pt(area.x0 + f * area.width(), y - rise)
    };
    for row in 0..ROWS {
        let z = f64::from(row) / f64::from(ROWS - 1);
        let mut line = BezPath::new();
        line.move_to(point(row, 0));
        for col in 1..=COLS {
            line.line_to(point(row, col));
        }
        let mut body = line.clone();
        body.line_to(pt(area.x1, area.y1));
        body.line_to(pt(area.x0, area.y1));
        body.close_path();
        c.fill_with(body, mix(ground, t.panel_bottom, z as f32 * 0.5));
        let ink = mix(VIOLET, CYAN, z as f32);
        if row > 0 {
            let mut ribs = BezPath::new();
            for col in (0..=COLS).step_by(RIB) {
                ribs.move_to(point(row - 1, col));
                ribs.line_to(point(row, col));
            }
            c.stroke(
                &ribs.into(),
                &Stroke::new(0.6),
                &solid(with_alpha(ink, 0.45)),
            );
        }
        c.stroke(
            &line.into(),
            &Stroke::new(0.7 + z * 0.8),
            &solid(with_alpha(ink, 0.55 + 0.45 * z as f32)),
        );
    }
}

// ---- Contour ----

/// The ink of the lettering.
const FOREST: Color = rgb(0x17, 0x40, 0x2b);
/// Contour lines.
const UMBER: Color = rgb(0x9c, 0x62, 0x2c);
/// Water.
const RIVER: Color = rgb(0x3c, 0x7c, 0xa4);
/// The trail and the summits.
const TRAIL: Color = rgb(0xaa, 0x33, 0x1e);
/// The paper.
const MAP: Color = rgb(0xee, 0xe8, 0xd2);

/// Map paper with contour lines, forest-ink lettering, compass knobs and a leather case.
fn contour() -> Look {
    let mut t = skin_base(
        MAP,
        rgb(0xdc, 0xd4, 0xb6),
        rgb(0x10, 0x2a, 0x1c),
        FOREST,
        rgb(0x6b, 0x42, 0x24),
    );
    t.plate = MAP;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = UMBER.with_alpha(0.9);
    t.screw_light = rgb(0xe8, 0xcc, 0x86);
    t.screw_dark = rgb(0x7c, 0x5a, 0x1e);
    t.knob_track = FOREST;
    t.lcd = rgb(0xf9, 0xf6, 0xe8);
    t.button = FOREST;
    t.led_off = rgb(0x8a, 0x5a, 0x40);
    let mut style = PanelStyle {
        ears: Ears::Custom(leather_ear),
        surface: Surface::Custom(map_paper),
        picture: Some(survey),
        lettering: Lettering::Custom {
            caption: rgb(0x7c, 0x3c, 0x14),
            name: ink_name,
            section: map_title,
        },
        knobs: Knobs::Custom(compass_knob),
        windows: Windows::Custom(inset_window),
        lcd_text: FOREST,
        lcd_muted: rgb(0x55, 0x5a, 0x40),
        button_text: rgb(0xf6, 0xf1, 0xde),
        ..crate::skin::gear_style()
    };
    style.display.series = [
        rgb(0x1c, 0x5c, 0x34),
        rgb(0x17, 0x55, 0x82),
        rgb(0x8c, 0x2a, 0x18),
        rgb(0x7a, 0x46, 0x12),
        rgb(0x5a, 0x2c, 0x74),
        rgb(0x3c, 0x4a, 0x20),
    ];
    style.display.rule = UMBER.with_alpha(0.6);
    Look::new(t, TRAIL, style)
}

/// A leather strap with a row of stitches.
fn leather_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                rgb(0x5a, 0x34, 0x1a),
                rgb(0x84, 0x52, 0x2c),
                rgb(0x5a, 0x34, 0x1a),
            ]),
        ),
    );
    let mut stitches = BezPath::new();
    for x in [r.x0 + 2.5, r.x1 - 2.5] {
        let mut y = r.y0 + 3.0;
        while y < r.y1 - 4.0 {
            stitches.move_to(pt(x, y));
            stitches.line_to(pt(x, y + 4.0));
            y += 7.0;
        }
    }
    c.stroke(
        &stitches.into(),
        &round_stroke(1.0),
        &solid(rgb(0xe4, 0xc8, 0x90)),
    );
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.0,
        with_alpha(Color::BLACK, 0.5),
    );
}

/// The survey grid and a few very faint contour lines behind the controls.
fn map_paper(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut grid = BezPath::new();
    let mut x = r.x0 + 104.0;
    while x < r.x1 {
        grid.move_to(pt(x, r.y0));
        grid.line_to(pt(x, r.y1));
        x += 96.0;
    }
    let mut y = r.y0 + 72.0;
    while y < r.y1 {
        grid.move_to(pt(r.x0, y));
        grid.line_to(pt(r.x1, y));
        y += 96.0;
    }
    c.stroke(
        &grid.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(RIVER, 0.16)),
    );
    let mut lines = BezPath::new();
    for (fx, fy, seed) in [(0.62, 0.14, 4), (0.9, 0.7, 11), (0.34, 0.86, 2)] {
        let at = pt(r.x0 + r.width() * fx, r.y0 + r.height() * fy);
        for k in 1..=5u32 {
            let p = ring(at, f64::from(k) * 19.0, 0.16, seed + u64::from(k));
            lines.extend(p.elements().iter().copied());
        }
    }
    c.stroke(
        &lines.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(UMBER, 0.17)),
    );
}

/// The name printed flat, as on a map's title block.
fn ink_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title in ink over a dashed trail ending in a summit mark.
fn map_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, FOREST);
    let y = s.rect.y0 + 10.0;
    c.stroke(
        &Line::new(pt(s.rect.x0, y), pt(s.rect.x1 - 7.0, y)).into(),
        &Stroke::new(1.1).with_dashes(0.0, [7.0, 2.5]),
        &solid(UMBER),
    );
    let mut peak = BezPath::new();
    peak.move_to(pt(s.rect.x1 - 6.0, y + 1.5));
    peak.line_to(pt(s.rect.x1 - 3.0, y - 4.0));
    peak.line_to(pt(s.rect.x1, y + 1.5));
    peak.close_path();
    c.fill_with(peak, TRAIL);
}

/// A compass: an ivory dial in a brass ring with a two-coloured needle.
fn compass_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.2, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(0.8),
        &solid(UMBER),
    );
    if let Some(arc) = value_arc(at, 17.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.2), 14.0),
        with_alpha(Color::BLACK, 0.25),
    );
    c.fill_with(
        Circle::new(at, 14.0),
        vgrad(
            at.y - 14.0,
            at.y + 14.0,
            rgb(0xe6, 0xc8, 0x78),
            rgb(0x86, 0x60, 0x20),
        ),
    );
    c.fill_with(Circle::new(at, 11.6), rgb(0xfb, 0xf8, 0xec));
    let mut marks = BezPath::new();
    for i in 0..8u32 {
        let a = f64::from(i) * std::f64::consts::PI / 4.0;
        let d = Vec2::new(a.cos(), a.sin());
        marks.move_to(at + d * if i % 2 == 0 { 8.0 } else { 9.6 });
        marks.line_to(at + d * 11.2);
    }
    c.stroke(&marks.into(), &Stroke::new(0.8), &solid(FOREST));
    let a = KNOB_START + n * KNOB_SWEEP;
    let dir = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-dir.y, dir.x) * 3.0;
    let tail = with_alpha(FOREST, 0.55);
    for (tip, side, color) in [(dir * 11.0, side, TRAIL), (dir * -6.5, side * 0.6, tail)] {
        let mut needle = BezPath::new();
        needle.move_to(at + side);
        needle.line_to(at + tip);
        needle.line_to(at - side);
        needle.close_path();
        c.fill_with(needle, color);
    }
    c.fill_with(Circle::new(at, 1.6), rgb(0xe6, 0xc8, 0x78));
}

/// A map inset: a heavy ink line inside a fine one.
fn inset_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 1.4, FOREST);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(1.8), 3.0),
        0.6,
        with_alpha(FOREST, 0.7),
    );
}

/// A survey sheet: two summits in contour lines, a river between them, a trail up to the top
/// and a compass rose.
fn survey(c: &mut DisplayList, _: &Theme, area: Rect) {
    let h = area.height();
    let w = area.width();
    let at = |fx: f64, fy: f64| pt(area.x0 + fx * w, area.y0 + fy * h);
    let summits = [(at(0.56, 0.2), 6, 3u64), (at(0.36, 0.63), 7, 8u64)];
    let step = (h / 40.0).clamp(4.0, 10.0);
    for (top, rings, seed) in summits {
        // Height tints, the lowest first.
        for k in (1..=rings).rev().step_by(2) {
            c.fill_with(
                ring(top, f64::from(k) * step, 0.17, seed),
                with_alpha(UMBER, 0.1),
            );
        }
        let (mut fine, mut index) = (BezPath::new(), BezPath::new());
        for k in 1..=rings {
            let p = ring(top, f64::from(k) * step, 0.17, seed);
            let into = if k % 3 == 0 { &mut index } else { &mut fine };
            into.extend(p.elements().iter().copied());
        }
        c.stroke(&fine.into(), &Stroke::new(0.6), &solid(UMBER));
        c.stroke(&index.into(), &Stroke::new(1.4), &solid(UMBER));
    }
    let mut river = BezPath::new();
    river.move_to(at(1.05, 0.33));
    river.curve_to(at(0.7, 0.4), at(1.0, 0.47), at(0.62, 0.5));
    river.curve_to(at(0.2, 0.53), at(0.55, 0.4), at(-0.05, 0.42));
    c.stroke(&river.clone().into(), &round_stroke(4.6), &solid(RIVER));
    c.stroke(
        &river.into(),
        &round_stroke(1.6),
        &solid(rgb(0xa8, 0xd2, 0xe4)),
    );
    let mut trail = BezPath::new();
    trail.move_to(at(0.82, 0.86));
    trail.curve_to(at(0.2, 0.8), at(0.9, 0.68), summits[1].0);
    trail.curve_to(at(0.1, 0.5), at(0.85, 0.36), summits[0].0);
    c.stroke(
        &trail.into(),
        &Stroke::new(1.6).with_dashes(0.0, [4.0, 3.0]),
        &solid(TRAIL),
    );
    for (top, ..) in summits {
        let mut peak = BezPath::new();
        peak.move_to(top + Vec2::new(-5.0, 3.5));
        peak.line_to(top + Vec2::new(0.0, -5.5));
        peak.line_to(top + Vec2::new(5.0, 3.5));
        peak.close_path();
        c.fill_with(peak.clone(), TRAIL);
        c.stroke_with(peak, 0.8, MAP);
    }
    if h < 200.0 {
        return;
    }
    // The rose: four long points, four short ones.
    let mid = at(0.34, 0.9);
    let long = (w * 0.3).min(h * 0.07);
    c.fill_with(Circle::new(mid, long * 0.72), with_alpha(MAP, 0.9));
    c.stroke_with(Circle::new(mid, long * 0.72), 0.8, FOREST);
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    for i in 0..4u32 {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_2;
        let d = Vec2::new(a.cos(), a.sin());
        let s = Vec2::new(-d.y, d.x);
        let waist = (d + s) * (long * 0.18);
        dark.move_to(mid);
        dark.line_to(mid + d * long);
        dark.line_to(mid + waist);
        dark.close_path();
        light.move_to(mid);
        light.line_to(mid + d * long);
        light.line_to(mid + (d - s) * (long * 0.18));
        light.close_path();
    }
    c.fill_with(light.clone(), MAP);
    c.stroke_with(light, 0.7, FOREST);
    c.fill_with(dark, FOREST);
}
