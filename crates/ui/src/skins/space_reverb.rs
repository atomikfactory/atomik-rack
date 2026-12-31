//! The skins of the Space Reverb: Hardware, Galaxy and Moon Base.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::skin_paint::scatter;
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Ellipse, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.space-reverb";

/// The look of `skin`; `None` for a skin this effect does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Galaxy => Some(galaxy()),
        SkinId::MoonBase => Some(moon_base()),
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

/// Dots of radius `r` at `points`, as one path.
fn dots(points: impl IntoIterator<Item = Point>, r: f64) -> BezPath {
    let mut p = BezPath::new();
    for at in points {
        p.extend(Circle::new(at, r).path_elements(0.2));
    }
    p
}

/// A four-pointed glint of half size `s` at `at`.
fn glint(p: &mut BezPath, at: Point, s: f64) {
    p.move_to(at + Vec2::new(0.0, -s));
    p.quad_to(at, at + Vec2::new(s, 0.0));
    p.quad_to(at, at + Vec2::new(0.0, s));
    p.quad_to(at, at + Vec2::new(-s, 0.0));
    p.quad_to(at, at + Vec2::new(0.0, -s));
    p.close_path();
}

// ---- Hardware: the white spacecraft panel ----

const ORANGE: Color = rgb(0xf2, 0x6c, 0x14);
const DEEP_ORANGE: Color = rgb(0x8c, 0x32, 0x00);
const INK: Color = rgb(0x16, 0x1a, 0x20);
const SEAM: Color = rgb(0x8a, 0x8e, 0x94);

/// White thermal panels with orange tags: a porthole under the name, a tiled equipment bay at
/// the right, white collared knobs.
fn hardware() -> Look {
    let top = rgb(0xec, 0xeb, 0xe6);
    let mut t = skin_base(
        top,
        rgb(0xd8, 0xd8, 0xd4),
        INK,
        rgb(0x2a, 0x30, 0x38),
        rgb(0xc4, 0xc4, 0xc0),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    t.section_line = SEAM.with_alpha(0.9);
    t.screw_light = rgb(0xf8, 0xf8, 0xf6);
    t.screw_dark = rgb(0x6c, 0x70, 0x76);
    t.knob_track = rgb(0x9a, 0x9c, 0x9e);
    t.lcd = rgb(0x10, 0x14, 0x1a);
    t.button = rgb(0xf8, 0xf8, 0xf4);
    t.led_off = rgb(0xa8, 0x9c, 0x94);
    let mut style = PanelStyle {
        ears: Ears::Custom(hazard_ear),
        surface: Surface::Custom(panel_seams),
        picture: Some(porthole),
        lettering: Lettering::Custom {
            caption: DEEP_ORANGE,
            name: flight_name,
            section: tag_title,
        },
        knobs: Knobs::Custom(collar_knob),
        windows: Windows::Custom(tagged_window),
        button: Some(white_key),
        lcd_text: rgb(0xff, 0x8c, 0x30),
        lcd_muted: rgb(0xb4, 0xbc, 0xc8),
        button_text: INK,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    Look::new(t, rgb(0xaa, 0x40, 0x00), style)
}

fn flight_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title beside an orange tag, on a thin seam.
fn tag_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, INK);
    let y = s.rect.y0 + 10.5;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 0.8, SEAM);
    c.fill_with(
        Rect::new(s.rect.x0, y - 1.4, s.rect.x0 + 18.0, y + 1.4),
        ORANGE,
    );
}

/// A round window with a bolted ring on a dark sky: a planet's limb and a few stars.
fn porthole(c: &mut DisplayList, _: &Theme, area: Rect) {
    let at = area.center();
    let r = (area.width().min(area.height()) / 2.0) - 2.0;
    c.fill_with(
        Circle::new(at, r),
        vgrad(
            at.y - r,
            at.y + r,
            rgb(0xfa, 0xfa, 0xf8),
            rgb(0x96, 0x98, 0x9c),
        ),
    );
    let glass = r - 8.0;
    c.fill_with(Circle::new(at, glass), rgb(0x06, 0x08, 0x12));
    c.push_clip(&Circle::new(at, glass).into());
    c.fill_with(
        dots(scatter(Circle::new(at, glass).bounding_box(), 22, 8), 0.7),
        rgb(0xe8, 0xec, 0xff),
    );
    let planet = at + Vec2::new(14.0, 30.0);
    c.fill_with(
        Circle::new(planet, 33.0),
        Gradient::new_radial(planet + Vec2::new(-10.0, -22.0), 42.0)
            .with_stops([rgb(0x8c, 0xd4, 0xf4), rgb(0x14, 0x40, 0x8c)]),
    );
    c.stroke_with(
        Circle::new(planet, 33.8),
        1.2,
        with_alpha(rgb(0xc0, 0xec, 0xff), 0.8),
    );
    c.stroke_with(
        Line::new(at + Vec2::new(-22.0, -4.0), at + Vec2::new(-6.0, -24.0)),
        5.0,
        with_alpha(Color::WHITE, 0.12),
    );
    c.pop_clip();
    c.stroke_with(Circle::new(at, glass), 2.0, rgb(0x3c, 0x40, 0x48));
    let bolts = (0..8u32).map(|i| {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_4 + 0.39;
        at + Vec2::new(a.cos(), a.sin()) * (r - 4.0)
    });
    c.fill_with(dots(bolts, 1.7), rgb(0x50, 0x54, 0x5a));
    let tip = at + Vec2::new(r - 12.0, -r + 3.0);
    let mut tag = BezPath::new();
    tag.move_to(tip);
    tag.line_to(tip + Vec2::new(5.0, -4.0));
    tag.line_to(tip + Vec2::new(16.0, -4.0));
    tag.line_to(tip + Vec2::new(16.0, 4.0));
    tag.line_to(tip + Vec2::new(5.0, 4.0));
    tag.close_path();
    c.fill_with(tag, ORANGE);
    c.fill_with(Circle::new(tip + Vec2::new(5.0, 0.0), 1.4), Color::WHITE);
}

/// Panel seams with rivets, and an equipment bay with orange tags and heat tiles at the
/// right.
fn panel_seams(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut seam, mut light) = (BezPath::new(), BezPath::new());
    for x in [r.x0 + 96.0, r.x0 + 520.0] {
        if r.height() > 60.0 {
            seam.move_to(pt(x, r.y1 - 9.0));
            seam.line_to(pt(x, r.y1));
        }
        light.move_to(pt(x + 1.0, r.y1 - 9.0));
        light.line_to(pt(x + 1.0, r.y1));
    }
    seam.move_to(pt(r.x0, r.y1 - 7.0));
    seam.line_to(pt(r.x1, r.y1 - 7.0));
    c.stroke(
        &seam.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(SEAM, 0.55)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.7)),
    );
    let mut rivets = Vec::new();
    let mut x = r.x0 + 10.0;
    while x < r.x1 {
        rivets.push(pt(x, r.y1 - 3.6));
        x += 22.0;
    }
    c.fill_with(dots(rivets, 1.1), with_alpha(SEAM, 0.8));
    if r.height() < 90.0 {
        return;
    }
    // The bay.
    let bay = Rect::new(r.x1 - 160.0, r.y0 + 26.0, r.x1 - 14.0, r.y1 - 16.0);
    c.fill_with(RoundedRect::from_rect(bay, 14.0), rgb(0xe2, 0xe2, 0xde));
    c.stroke_with(RoundedRect::from_rect(bay, 14.0), 1.4, SEAM);
    c.stroke_with(
        RoundedRect::from_rect(bay.inset(-5.0), 10.0),
        0.8,
        with_alpha(SEAM, 0.7),
    );
    // Heat tiles bonded to the hatch: a honeycomb, a few of them replaced in grey.
    let (mut white, mut grey) = (BezPath::new(), BezPath::new());
    let side = 9.0;
    for col in 0..6u32 {
        for row in 0..9u32 {
            let x = bay.x0 + 18.0 + f64::from(col) * side * 1.6;
            let y = bay.y0 + 18.0 + f64::from(row) * side * 1.82 + f64::from(col % 2) * side * 0.91;
            if y > bay.y1 - 14.0 {
                continue;
            }
            let p = if (col * 5 + row * 3) % 11 == 0 {
                &mut grey
            } else {
                &mut white
            };
            for k in 0..6u32 {
                let turn = f64::from(k) * std::f64::consts::FRAC_PI_3;
                let at = pt(x, y) + Vec2::new(turn.cos(), turn.sin()) * side;
                if k == 0 {
                    p.move_to(at);
                } else {
                    p.line_to(at);
                }
            }
            p.close_path();
        }
    }
    c.fill_with(white.clone(), rgb(0xf6, 0xf6, 0xf2));
    c.fill_with(grey.clone(), rgb(0xb4, 0xb6, 0xb8));
    white.extend(grey.elements().iter().copied());
    c.stroke_with(white, 0.8, SEAM);
    let mut tags = BezPath::new();
    let mut holes = Vec::new();
    for k in 0..3u32 {
        let y = bay.y0 + 24.0 + f64::from(k) * 34.0;
        let x = bay.x1 - 36.0;
        tags.move_to(pt(x, y + 6.0));
        tags.line_to(pt(x + 7.0, y));
        tags.line_to(pt(x + 28.0, y));
        tags.line_to(pt(x + 28.0, y + 12.0));
        tags.line_to(pt(x + 7.0, y + 12.0));
        tags.close_path();
        holes.push(pt(x + 7.0, y + 6.0));
    }
    c.fill_with(tags, ORANGE);
    c.fill_with(dots(holes, 2.0), rgb(0xf8, 0xf8, 0xf4));
}

/// A white rail with black and orange hazard bands at its ends.
fn hazard_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    for y in [r.y0, r.y1 - 26.0] {
        let band = Rect::new(r.x0, y, r.x1, y + 26.0);
        c.fill_with(band, ORANGE);
        c.push_clip(&band.into());
        let mut stripes = BezPath::new();
        let mut x = -26.0;
        while x < r.width() + 26.0 {
            stripes.move_to(pt(r.x0 + x, band.y1));
            stripes.line_to(pt(r.x0 + x + 16.0, band.y0 - 8.0));
            x += 11.0;
        }
        c.stroke(&stripes.into(), &Stroke::new(4.0), &solid(INK));
        c.pop_clip();
    }
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.0, SEAM);
}

/// A white collared knob with an octagonal grip and an orange index.
fn collar_knob(c: &mut DisplayList, _: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.0, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(3.0),
        &solid(rgb(0xa8, 0xaa, 0xac)),
    );
    if let Some(arc) = value_arc(at, 17.0, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(3.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.6), 13.4),
        with_alpha(Color::BLACK, 0.25),
    );
    c.fill_with(
        Circle::new(at, 13.4),
        vgrad(
            at.y - 13.4,
            at.y + 13.4,
            rgb(0x80, 0x86, 0x8e),
            rgb(0x3c, 0x40, 0x48),
        ),
    );
    let turn = KNOB_START + n * KNOB_SWEEP;
    let mut grip = BezPath::new();
    for i in 0..8u32 {
        let a = turn + f64::from(i) * std::f64::consts::FRAC_PI_4 + std::f64::consts::FRAC_PI_8;
        let p = at + Vec2::new(a.cos(), a.sin()) * 11.2;
        if i == 0 {
            grip.move_to(p);
        } else {
            grip.line_to(p);
        }
    }
    grip.close_path();
    c.fill_with(
        grip.clone(),
        vgrad(
            at.y - 11.0,
            at.y + 11.0,
            rgb(0xff, 0xff, 0xfd),
            rgb(0xc8, 0xc8, 0xc4),
        ),
    );
    c.stroke_with(grip, 0.8, rgb(0x50, 0x54, 0x5a));
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 10.0, n)).into(),
        &round_stroke(3.2),
        &solid(ORANGE),
    );
    c.fill_with(Circle::new(at, 1.8), INK);
}

/// A grey frame with rounded corners and an orange tab.
fn tagged_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.6), 6.0),
        2.4,
        rgb(0x8c, 0x90, 0x96),
    );
    c.fill_with(
        Rect::new(r.x0 - 4.2, r.y0 + 4.0, r.x0 - 1.8, r.y1 - 4.0),
        ORANGE,
    );
}

/// A square white key with a grey rim.
fn white_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.4), 2.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(RoundedRect::from_rect(r, 2.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 1.0, rgb(0x6c, 0x70, 0x76));
}

// ---- Galaxy ----

const VIOLET: Color = rgb(0xa8, 0x8c, 0xff);
const PINK: Color = rgb(0xf4, 0x9c, 0xd8);
const STAR: Color = rgb(0xf4, 0xf0, 0xff);

/// Deep indigo: a tilted spiral of stars under the name and a second one far off at the right,
/// orbit knobs with a star that circles.
fn galaxy() -> Look {
    let top = rgb(0x1e, 0x18, 0x48);
    let mut t = skin_base(
        top,
        rgb(0x0a, 0x07, 0x22),
        STAR,
        rgb(0xc8, 0xbc, 0xf0),
        rgb(0x08, 0x05, 0x1a),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = VIOLET.with_alpha(0.7);
    t.screw_light = rgb(0xd0, 0xc4, 0xf4);
    t.screw_dark = rgb(0x3c, 0x30, 0x70);
    t.bevel_light = Color::from_rgba8(200, 180, 255, 44);
    t.knob_track = rgb(0x05, 0x03, 0x14);
    t.lcd = rgb(0x06, 0x04, 0x16);
    t.button = rgb(0x1a, 0x12, 0x40);
    t.led_off = rgb(0x3c, 0x28, 0x70);
    let mut style = PanelStyle {
        ears: Ears::Custom(nebula_ear),
        surface: Surface::Custom(deep_field),
        picture: Some(spiral),
        lettering: Lettering::Custom {
            caption: PINK,
            name: star_name,
            section: trail_title,
        },
        knobs: Knobs::Custom(orbit_knob),
        windows: Windows::Custom(star_window),
        button: Some(violet_key),
        lcd_text: rgb(0xf0, 0xc8, 0xff),
        lcd_muted: VIOLET,
        button_text: STAR,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    Look::new(t, rgb(0xc8, 0x8c, 0xff), style)
}

fn star_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut glow = run.clone();
    glow.pos += Vec2::new(0.0, 1.6);
    glow.color = rgb(0x6c, 0x34, 0xc0);
    c.text(&glow);
    c.text(&run);
}

/// A title over a trail of stardust ending in a glint.
fn trail_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.6;
    let mut trail = BezPath::new();
    let mut x = s.rect.x0 + 1.0;
    let end = s.rect.x1 - 6.0;
    while x < end {
        let k = (x - s.rect.x0) / (end - s.rect.x0).max(1.0);
        trail.extend(Circle::new(pt(x, y), 0.35 + 0.9 * k).path_elements(0.2));
        x += 4.2;
    }
    c.fill_with(trail, VIOLET);
    let mut star = BezPath::new();
    glint(&mut star, pt(s.rect.x1 - 3.0, y), 4.6);
    c.fill_with(star, STAR);
}

/// Two arms of stars wound round a bright core, seen at a tilt, about `at` with radius `r`.
fn arms(c: &mut DisplayList, at: Point, r: f64, alpha: f32) {
    let tilt = -0.45f64;
    let (sin, cos) = tilt.sin_cos();
    let place = |x: f64, y: f64| {
        let y = y * 0.5;
        at + Vec2::new(x * cos - y * sin, x * sin + y * cos)
    };
    let mut violet = BezPath::new();
    let mut white = BezPath::new();
    let jitter = scatter(Rect::new(-1.0, -1.0, 1.0, 1.0), 150, 77);
    for (i, j) in jitter.into_iter().enumerate() {
        let f = f64::from((i / 2) as u32) / 75.0;
        let a = f * 7.4
            + if i % 2 == 0 {
                0.0
            } else {
                std::f64::consts::PI
            };
        let rr = r * (0.12 + 0.9 * f);
        let p = place(
            a.cos() * rr + j.x * (2.0 + 4.0 * f) * r / 40.0,
            a.sin() * rr + j.y * (2.0 + 4.0 * f) * r / 40.0,
        );
        let size = if i % 9 == 0 { 1.4 } else { 0.8 };
        let path = if i % 3 == 0 { &mut white } else { &mut violet };
        path.extend(Circle::new(p, size * (1.0 - 0.3 * f)).path_elements(0.2));
    }
    let halo = [(r * 0.9, 0.06), (r * 0.55, 0.09)];
    for (rr, a) in halo {
        c.fill_with(
            Ellipse::new(at, (rr, rr * 0.5), tilt),
            with_alpha(VIOLET, a * alpha),
        );
    }
    c.fill_with(violet, with_alpha(VIOLET, alpha));
    c.fill_with(white, with_alpha(STAR, alpha));
    c.fill_with(
        Ellipse::new(at, (r * 0.22, r * 0.13), tilt),
        with_alpha(PINK, 0.75 * alpha),
    );
    c.fill_with(
        Ellipse::new(at, (r * 0.11, r * 0.07), tilt),
        with_alpha(rgb(0xff, 0xf4, 0xd8), alpha),
    );
}

fn spiral(c: &mut DisplayList, _: &Theme, area: Rect) {
    arms(c, area.center(), area.width() * 0.54, 1.0);
}

/// A thin field of stars and, in the empty right end, another galaxy.
fn deep_field(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.fill_with(
        dots(scatter(r, (r.area() / 1100.0) as u32, 3), 0.55),
        with_alpha(STAR, 0.3),
    );
    let mut bright = BezPath::new();
    for p in scatter(r, (r.width() / 60.0) as u32, 91) {
        glint(&mut bright, p, 2.0);
    }
    c.fill_with(bright, with_alpha(PINK, 0.3));
    if r.height() < 90.0 {
        return;
    }
    let at = pt(r.x1 - 94.0, r.y0 + r.height() * 0.54);
    c.fill_with(
        Circle::new(at, 110.0),
        Gradient::new_radial(at, 110.0)
            .with_stops([with_alpha(VIOLET, 0.2), with_alpha(VIOLET, 0.0)]),
    );
    c.push_clip(&r.into());
    arms(c, at, 84.0, 0.85);
    c.pop_clip();
}

/// Dark sky with soft clouds of gas.
fn nebula_ear(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let (a, b) = if left { (0.25, 0.75) } else { (0.7, 0.2) };
    for (at, ink) in [(a, VIOLET), (b, PINK)] {
        let p = pt(r.center().x, r.y0 + r.height() * at);
        c.fill_with(Ellipse::new(p, (8.0, 34.0), 0.0), with_alpha(ink, 0.13));
    }
    c.fill_with(
        dots(scatter(r, (r.height() / 5.0) as u32, 12), 0.6),
        with_alpha(STAR, 0.8),
    );
}

/// A dark moon of a knob on an inclined orbit; a star runs along the arc to the value.
fn orbit_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.fill_with(
        dots((0..=20u32).map(|i| on(at, 16.6, f64::from(i) / 20.0)), 0.7),
        with_alpha(VIOLET, 0.6),
    );
    if let Some(arc) = value_arc(at, 16.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at, 12.4),
        Gradient::new_radial(at + Vec2::new(-5.0, -5.0), 19.0)
            .with_stops([rgb(0x6c, 0x58, 0xb8), rgb(0x0c, 0x08, 0x28)]),
    );
    c.stroke_with(Circle::new(at, 12.4), 0.8, with_alpha(VIOLET, 0.8));
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 11.0, n)).into(),
        &round_stroke(2.2),
        &solid(t.knob_pointer),
    );
    let mut star = BezPath::new();
    glint(&mut star, on(at, 16.6, n), 5.4);
    c.fill_with(star, STAR);
}

/// A violet line with a glint at one corner.
fn star_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 8.0), 1.0, with_alpha(VIOLET, 0.9));
    let mut star = BezPath::new();
    glint(&mut star, pt(r.x1 - 3.0, r.y0 + 1.0), 5.0);
    c.fill_with(star, STAR);
}

/// A rounded violet key.
fn violet_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = r.height() / 2.0;
    c.fill_with(RoundedRect::from_rect(r, round), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r, round),
        1.0,
        vgrad(r.y0, r.y1, VIOLET, rgb(0x40, 0x28, 0x80)),
    );
}

// ---- Moon Base ----

const DUST: Color = rgb(0x8e, 0x8d, 0x8a);
const AMBER: Color = rgb(0xff, 0xc0, 0x40);
const AQUA: Color = rgb(0x8c, 0xf0, 0xe0);

/// A black sky over grey dust: domes under the name and along the far right, domed knobs.
fn moon_base() -> Look {
    let top = rgb(0x0c, 0x0c, 0x0e);
    let mut t = skin_base(
        top,
        rgb(0x34, 0x34, 0x36),
        rgb(0xf2, 0xf2, 0xee),
        rgb(0xd6, 0xd5, 0xd0),
        rgb(0x2c, 0x2c, 0x2e),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = DUST.with_alpha(0.9);
    t.screw_light = rgb(0xe8, 0xe8, 0xe4);
    t.screw_dark = rgb(0x56, 0x56, 0x54);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 30);
    t.knob_track = rgb(0x05, 0x05, 0x06);
    t.lcd = rgb(0x03, 0x0c, 0x0c);
    t.button = rgb(0x44, 0x44, 0x46);
    t.led_off = rgb(0x5c, 0x46, 0x20);
    let mut style = PanelStyle {
        ears: Ears::Custom(truss_ear),
        surface: Surface::Custom(regolith),
        picture: Some(outpost),
        lettering: Lettering::Custom {
            caption: AMBER,
            name: base_name,
            section: antenna_title,
        },
        knobs: Knobs::Custom(dome_knob),
        windows: Windows::Custom(capsule),
        button: Some(hatch_key),
        lcd_text: AQUA,
        lcd_muted: rgb(0x6c, 0xc0, 0xb4),
        button_text: rgb(0xfa, 0xfa, 0xf6),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = AQUA;
    Look::new(t, AMBER, style)
}

fn base_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A title on a mast line: short uprights like a fence of antennae.
fn antenna_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 11.0;
    let mut p = BezPath::new();
    p.move_to(pt(s.rect.x0, y));
    p.line_to(pt(s.rect.x1, y));
    for x in [s.rect.x0, s.rect.x1] {
        p.move_to(pt(x, y));
        p.line_to(pt(x, y - 3.4));
    }
    c.stroke(&p.into(), &Stroke::new(0.9), &solid(DUST));
    c.fill_with(Circle::new(pt(s.rect.x1, y - 4.4), 1.6), AMBER);
}

/// A dome on a ring wall with its ribs and a lit door.
fn dome(c: &mut DisplayList, foot: Point, r: f64) {
    let mut shell = BezPath::new();
    shell.move_to(foot - Vec2::new(r, 0.0));
    shell.curve_to(
        foot + Vec2::new(-r, -r * 1.3),
        foot + Vec2::new(r, -r * 1.3),
        foot + Vec2::new(r, 0.0),
    );
    shell.close_path();
    c.fill_with(
        shell.clone(),
        Gradient::new_radial(foot + Vec2::new(-r * 0.4, -r * 0.8), (r * 1.6) as f32)
            .with_stops([rgb(0xe8, 0xe8, 0xe4), rgb(0x54, 0x54, 0x56)]),
    );
    let mut ribs = BezPath::new();
    for k in [-0.55, 0.0, 0.55] {
        ribs.move_to(foot + Vec2::new(r * k, 0.0));
        ribs.quad_to(
            foot + Vec2::new(r * k, -r * 0.8),
            foot + Vec2::new(0.0, -r * 0.97),
        );
    }
    c.stroke(
        &ribs.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::BLACK, 0.4)),
    );
    c.fill_with(
        Rect::new(
            foot.x - r - 1.0,
            foot.y - 1.0,
            foot.x + r + 1.0,
            foot.y + 3.0,
        ),
        rgb(0x3a, 0x3a, 0x3c),
    );
    c.fill_with(
        RoundedRect::new(
            foot.x - r * 0.17,
            foot.y - r * 0.34,
            foot.x + r * 0.17,
            foot.y,
            r * 0.12,
        ),
        AMBER,
    );
}

/// The base under the name: the home world in the sky, domes and craters in the dust.
fn outpost(c: &mut DisplayList, _: &Theme, area: Rect) {
    let ground = area.y1 - 24.0;
    c.fill_with(
        dots(
            scatter(Rect::new(area.x0, area.y0, area.x1, ground - 6.0), 24, 19),
            0.6,
        ),
        rgb(0xc8, 0xc8, 0xd0),
    );
    let earth = pt(area.x0 + 20.0, area.y0 + 16.0);
    c.fill_with(Circle::new(earth, 9.0), rgb(0x2c, 0x6c, 0xc0));
    let mut land = BezPath::new();
    land.extend(Ellipse::new(earth + Vec2::new(-2.0, -2.0), (4.0, 2.6), 0.5).path_elements(0.1));
    land.extend(Ellipse::new(earth + Vec2::new(3.0, 3.0), (2.4, 3.2), 0.2).path_elements(0.1));
    c.fill_with(land, rgb(0x54, 0xb0, 0x68));
    let mut hills = BezPath::new();
    hills.move_to(pt(area.x0, ground + 2.0));
    hills.quad_to(pt(area.x0 + 22.0, ground - 9.0), pt(area.x0 + 46.0, ground));
    hills.quad_to(pt(area.x0 + 62.0, ground - 6.0), pt(area.x1, ground - 2.0));
    hills.line_to(pt(area.x1, area.y1));
    hills.line_to(pt(area.x0, area.y1));
    hills.close_path();
    c.fill_with(
        hills,
        vgrad(
            ground - 8.0,
            area.y1,
            rgb(0x9a, 0x99, 0x96),
            rgb(0x58, 0x57, 0x55),
        ),
    );
    dome(c, pt(area.x0 + 27.0, ground + 9.0), 19.0);
    dome(c, pt(area.x0 + 58.0, ground + 6.0), 12.0);
    let mast = area.x1 - 7.0;
    c.stroke_with(
        Line::new(pt(mast, ground + 5.0), pt(mast, ground - 28.0)),
        1.0,
        DUST,
    );
    c.fill_with(Circle::new(pt(mast, ground - 29.0), 2.0), AMBER);
    let mut craters = BezPath::new();
    for (x, y, w) in [(14.0, 17.0, 8.0), (50.0, 20.0, 5.0), (70.0, 14.0, 4.0)] {
        craters.extend(
            Ellipse::new(pt(area.x0 + x, ground + y), (w, w * 0.32), 0.0).path_elements(0.1),
        );
    }
    c.fill_with(craters, rgb(0x3c, 0x3b, 0x3a));
}

/// The horizon along the foot of the panel, craters, a far sky and a dome at the right.
fn regolith(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.fill_with(
        dots(
            scatter(
                Rect::new(r.x0, r.y0, r.x1, r.y0 + r.height() * 0.6),
                (r.width() / 9.0) as u32,
                55,
            ),
            0.5,
        ),
        with_alpha(Color::WHITE, 0.35),
    );
    let horizon = r.y1 - 10.0;
    let mut ground = BezPath::new();
    ground.move_to(pt(r.x0, horizon + 3.0));
    ground.quad_to(
        pt(r.x0 + 180.0, horizon - 3.0),
        pt(r.x0 + 380.0, horizon + 2.0),
    );
    ground.quad_to(
        pt(r.x1 - 210.0, horizon + 5.0),
        pt(r.x1 - 160.0, horizon - 6.0),
    );
    ground.quad_to(pt(r.x1 - 70.0, horizon - 18.0), pt(r.x1, horizon - 8.0));
    ground.line_to(pt(r.x1, r.y1));
    ground.line_to(pt(r.x0, r.y1));
    ground.close_path();
    c.fill_with(ground, rgb(0x60, 0x5f, 0x5c));
    if r.height() < 90.0 {
        return;
    }
    dome(c, pt(r.x1 - 98.0, horizon - 8.0), 46.0);
    dome(c, pt(r.x1 - 36.0, horizon - 6.0), 24.0);
    c.stroke_with(
        Line::new(
            pt(r.x1 - 62.0, horizon - 16.0),
            pt(r.x1 - 50.0, horizon - 16.0),
        ),
        6.0,
        rgb(0x6c, 0x6c, 0x6c),
    );
    let mast = r.x1 - 160.0;
    let mut frame = BezPath::new();
    frame.move_to(pt(mast - 6.0, horizon - 4.0));
    frame.line_to(pt(mast, horizon - 62.0));
    frame.line_to(pt(mast + 6.0, horizon - 4.0));
    frame.move_to(pt(mast - 4.0, horizon - 22.0));
    frame.line_to(pt(mast + 2.0, horizon - 40.0));
    c.stroke(&frame.into(), &Stroke::new(1.0), &solid(DUST));
    c.fill_with(Circle::new(pt(mast, horizon - 64.0), 2.4), AMBER);
    let mut craters = BezPath::new();
    for (x, w) in [(70.0, 14.0), (260.0, 9.0), (430.0, 18.0)] {
        craters.extend(Ellipse::new(pt(r.x0 + x, r.y1 - 3.0), (w, 2.2), 0.0).path_elements(0.2));
    }
    c.fill_with(craters, rgb(0x3e, 0x3d, 0x3b));
}

/// A lattice girder.
fn truss_ear(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let mut bars = BezPath::new();
    let (a, b) = (r.x0 + 2.5, r.x1 - 2.5);
    bars.move_to(pt(a, r.y0));
    bars.line_to(pt(a, r.y1));
    bars.move_to(pt(b, r.y0));
    bars.line_to(pt(b, r.y1));
    let mut y = r.y0;
    let mut left = true;
    while y < r.y1 {
        bars.move_to(pt(if left { a } else { b }, y));
        bars.line_to(pt(if left { b } else { a }, y + 13.0));
        left = !left;
        y += 13.0;
    }
    c.stroke(
        &bars.into(),
        &Stroke::new(1.6),
        &solid(rgb(0x86, 0x86, 0x84)),
    );
}

/// A grey dome seen from above, ringed with ports, a lit slit for a pointer.
fn dome_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 17.4, KNOB_START, KNOB_SWEEP).into(),
        &Stroke::new(1.4),
        &solid(rgb(0x6c, 0x6c, 0x6a)),
    );
    if let Some(arc) = value_arc(at, 17.4, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(2.0, 3.0), 14.0),
        with_alpha(Color::BLACK, 0.55),
    );
    c.fill_with(Circle::new(at, 14.0), rgb(0x56, 0x56, 0x58));
    c.fill_with(
        dots(
            (0..10u32).map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU / 10.0;
                at + Vec2::new(a.cos(), a.sin()) * 12.0
            }),
            1.0,
        ),
        rgb(0xc8, 0xc8, 0xc4),
    );
    c.fill_with(
        Circle::new(at, 10.0),
        Gradient::new_radial(at + Vec2::new(-4.0, -5.0), 16.0)
            .with_stops([mix(t.text, Color::BLACK, 0.05), rgb(0x62, 0x62, 0x66)]),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 13.0, n)).into(),
        &round_stroke(3.6),
        &solid(rgb(0x10, 0x10, 0x12)),
    );
    c.stroke(
        &Line::new(on(at, 4.0, n), on(at, 12.0, n)).into(),
        &round_stroke(1.6),
        &solid(AMBER),
    );
}

/// A capsule frame: a thick grey ring with a fine inner line.
fn capsule(c: &mut DisplayList, _: &Theme, r: Rect) {
    let round = (r.height() / 2.0).min(12.0);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.4), round),
        2.8,
        vgrad(r.y0, r.y1, rgb(0xd4, 0xd4, 0xd0), rgb(0x56, 0x56, 0x58)),
    );
}

/// A grey pill like an airlock switch.
fn hatch_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    let round = r.height() / 2.0;
    c.fill_with(RoundedRect::from_rect(r, round), t.button);
    c.stroke_with(
        RoundedRect::from_rect(r, round),
        1.4,
        vgrad(r.y0, r.y1, rgb(0xe4, 0xe4, 0xe0), rgb(0x60, 0x60, 0x62)),
    );
}
