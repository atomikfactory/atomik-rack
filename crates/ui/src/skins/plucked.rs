//! The skins of the Plucked Strings: Hardware, Sunburst and Fiesta.
//!
//! The panel is short, so none of them has a picture area: the picture is part of the surface,
//! between the name and the patch strip and in the room right of the lower controls.

use crate::autolayout::{PLATE_X, Section};
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, gear_style, gear_tokens,
    light_tokens, rgb, skin_base,
};
use crate::theme::Theme;
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.plucked";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Sunburst => Some(sunburst()),
        SkinId::Fiesta => Some(fiesta()),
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

/// The value arc of a knob at radius `r`, from the middle for a bipolar param.
fn value_arc(
    c: &mut DisplayList,
    center: Point,
    r: f64,
    n: f64,
    bipolar: bool,
    w: f64,
    ink: Color,
) {
    let from: f64 = if bipolar { 0.5 } else { 0.0 };
    let (a, b) = (from.min(n), from.max(n));
    if b - a > 1e-4 {
        c.stroke(
            &arc_path(center, r, angle(a), (b - a) * KNOB_SWEEP).into(),
            &Stroke::new(w),
            &solid(ink),
        );
    }
}

/// A left to right gradient across `r`.
fn across(r: Rect, stops: [Color; 3]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops(stops))
}

/// The room in the name column between the caption and the patch strip; `None` on a folded
/// strip.
fn plate_room(r: Rect) -> Option<Rect> {
    (r.height() > 100.0).then(|| Rect::new(PLATE_X.0, r.y0 + 72.0, PLATE_X.1, r.y1 - 22.0))
}

/// The room right of the lower row of controls; `None` on a folded strip.
fn open_room(r: Rect) -> Option<Rect> {
    (r.height() > 100.0).then(|| Rect::new(r.x0 + 312.0, r.y0 + 78.0, r.x1, r.y1))
}

/// A title with a rule, the two parts of it in the given colours.
fn title(c: &mut DisplayList, theme: &Theme, s: &Section) {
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
}

/// The name over a shadow of the given colour.
fn shadowed(c: &mut DisplayList, run: TextRun, shadow: Color) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.2, 1.4);
    under.color = shadow;
    c.text(&under);
    c.text(&run);
}

// ---------------------------------------------------------------------------- Hardware

/// The dark brown of rosewood.
const ROSEWOOD: Color = rgb(0x46, 0x22, 0x14);
/// Bone, for nuts, saddles and inlays.
const BONE: Color = rgb(0xf4, 0xea, 0xd2);

/// A spruce top with its sound hole and rosette, rosewood ends and pearl-dot knobs.
fn hardware() -> Look {
    let ink = rgb(0x2a, 0x13, 0x08);
    let top = rgb(0xec, 0xd2, 0x9c);
    let mut t = skin_base(
        top,
        rgb(0xdc, 0xb8, 0x7a),
        ink,
        rgb(0x3c, 0x1f, 0x0e),
        rgb(0x46, 0x22, 0x14),
    );
    t.plate = top;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.screw_light = rgb(0xf4, 0xe0, 0xb0);
    t.screw_dark = rgb(0x86, 0x6a, 0x34);
    t.lcd = rgb(0x2c, 0x14, 0x0a);
    t.button = ROSEWOOD;
    t.name_size = 16.0;
    let gold = rgb(0xff, 0xcf, 0x80);
    let mut style = PanelStyle {
        ears: Ears::Custom(rosewood_ear),
        surface: Surface::Custom(spruce),
        lettering: Lettering::Custom {
            caption: rgb(0x6a, 0x22, 0x0c),
            name: burnt_name,
            section: purfled_section,
        },
        knobs: Knobs::Custom(pearl_knob),
        windows: Windows::Custom(bound_window),
        lcd_text: gold,
        lcd_muted: rgb(0xd8, 0xb0, 0x88),
        button_text: BONE,
        ..gear_style()
    };
    style.display.series[0] = gold;
    Look::new(t, rgb(0x8c, 0x2c, 0x0e), style)
}

/// A rosewood end block with its grain.
fn rosewood_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(r, [rgb(0x5e, 0x30, 0x1a), ROSEWOOD, rgb(0x2a, 0x12, 0x0a)]),
    );
    let mut grain = BezPath::new();
    let h = r.height();
    for (i, d) in [2.0, 4.5, 8.0, 10.0, 13.0].into_iter().enumerate() {
        let x = r.x0 + d;
        let lean = if (i % 2 == 0) == left { -2.0 } else { 2.0 };
        grain.move_to(pt(x, r.y0));
        grain.curve_to(
            pt(x + lean * 2.0, r.y0 + h * 0.3),
            pt(x - lean, r.y0 + h * 0.7),
            pt(x + lean, r.y1),
        );
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(0.9),
        &solid(rgb(0x1a, 0x08, 0x04)),
    );
    let x = if left { r.x1 - 1.6 } else { r.x0 + 1.6 };
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.6, BONE);
}

/// The fine straight grain of spruce, the sound hole with its rosette, the strings across it and
/// their bridge; a headstock in the name column.
fn spruce(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut fine, mut broad) = (BezPath::new(), BezPath::new());
    let mut x = r.x0 + 2.0;
    let mut i = 0u32;
    while x < r.x1 {
        let path = if i.is_multiple_of(5) {
            &mut broad
        } else {
            &mut fine
        };
        path.move_to(pt(x, r.y0));
        path.line_to(pt(x + f64::from(i % 3) * 0.7 - 0.7, r.y1));
        x += 3.0 + f64::from((i * 7) % 4);
        i += 1;
    }
    let grain = rgb(0x9a, 0x5a, 0x1e);
    c.stroke(
        &fine.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(grain, 0.16)),
    );
    c.stroke(
        &broad.into(),
        &Stroke::new(1.6),
        &solid(with_alpha(grain, 0.2)),
    );
    if let Some(room) = open_room(r) {
        let hole = pt(room.x0 + 225.0, room.y0 + 66.0);
        c.push_clip(&room.into());
        // The rosette: purfling rings around a ring of little tiles.
        for (radius, w, ink) in [
            (66.0, 1.2, ROSEWOOD),
            (62.5, 2.4, ROSEWOOD),
            (49.0, 2.4, ROSEWOOD),
            (45.5, 1.0, ROSEWOOD),
        ] {
            c.stroke_with(Circle::new(hole, radius), w, ink);
        }
        let mut tiles = BezPath::new();
        let mut gems = BezPath::new();
        for k in 0..48u32 {
            let a = f64::from(k) * std::f64::consts::TAU / 48.0;
            let path = if k % 2 == 0 { &mut tiles } else { &mut gems };
            path.move_to(polar(hole, 52.0, a));
            path.line_to(polar(hole, 59.5, a + 0.05));
        }
        c.stroke(
            &tiles.into(),
            &Stroke::new(4.0),
            &solid(rgb(0x8c, 0x2c, 0x0e)),
        );
        c.stroke(
            &gems.into(),
            &Stroke::new(4.0),
            &solid(rgb(0x1e, 0x5a, 0x46)),
        );
        c.fill_with(
            Circle::new(hole, 41.0),
            vgrad(
                hole.y - 41.0,
                hole.y + 41.0,
                rgb(0x10, 0x07, 0x03),
                rgb(0x46, 0x22, 0x10),
            ),
        );
        c.pop_clip();
        // The bridge and its pins.
        let bx = room.x1 - 62.0;
        let bridge = RoundedRect::new(bx, room.y0 + 12.0, bx + 13.0, r.y1 - 7.0, 5.0);
        c.fill_with(
            RoundedRect::from_rect(bridge.rect() + Vec2::new(1.5, 3.0), 5.0),
            with_alpha(Color::BLACK, 0.3),
        );
        c.fill_with(bridge, ROSEWOOD);
        let saddle = Line::new(pt(bx + 3.5, room.y0 + 16.0), pt(bx + 3.5, r.y1 - 11.0));
        c.stroke_with(saddle, 2.0, BONE);
        let mut pins = BezPath::new();
        let mut strings = BezPath::new();
        let mut shade = BezPath::new();
        for k in 0..6u32 {
            let y = room.y0 + 19.0 + f64::from(k) * 9.6;
            pins.extend(Circle::new(pt(bx + 9.0, y), 2.0).path_elements(0.1));
            strings.move_to(pt(room.x0, y));
            strings.line_to(pt(bx + 9.0, y));
            shade.move_to(pt(room.x0, y + 1.6));
            shade.line_to(pt(bx + 3.0, y + 1.6));
        }
        c.stroke(
            &shade.into(),
            &Stroke::new(1.0),
            &solid(with_alpha(Color::BLACK, 0.28)),
        );
        c.stroke(
            &strings.into(),
            &Stroke::new(0.9),
            &solid(rgb(0xb4, 0x92, 0x58)),
        );
        c.fill(&pins.into(), &solid(BONE));
    }
    if let Some(room) = plate_room(r) {
        headstock(c, room);
    }
}

/// A headstock stood in the name column, three pegs a side.
fn headstock(c: &mut DisplayList, room: Rect) {
    let cx = room.center().x;
    let (top, foot) = (room.y0 + 1.0, room.y1);
    let mut head = BezPath::new();
    head.move_to(pt(cx - 13.0, foot));
    head.line_to(pt(cx - 19.0, top + 6.0));
    head.quad_to(pt(cx - 9.0, top - 2.0), pt(cx, top + 6.0));
    head.quad_to(pt(cx + 9.0, top - 2.0), pt(cx + 19.0, top + 6.0));
    head.line_to(pt(cx + 13.0, foot));
    head.close_path();
    c.fill(
        &(Affine::translate((1.6, 2.4)) * head.clone()).into(),
        &solid(with_alpha(Color::BLACK, 0.28)),
    );
    c.fill(&head.clone().into(), &solid(ROSEWOOD));
    c.stroke(&head.into(), &Stroke::new(1.0), &solid(BONE));
    let (mut stems, mut buttons, mut posts, mut strings) = (
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
    );
    let step = (foot - top - 20.0) / 2.0;
    for k in 0..3u32 {
        let y = top + 10.0 + step * f64::from(k);
        for (side, lane) in [(-1.0, k), (1.0, k)] {
            let post = pt(cx + side * 9.0, y);
            stems.move_to(post);
            stems.line_to(pt(cx + side * 27.0, y));
            buttons.extend(
                vello::kurbo::Ellipse::new(pt(cx + side * 30.0, y), (4.4, 5.6), 0.0)
                    .path_elements(0.1),
            );
            posts.extend(Circle::new(post, 2.6).path_elements(0.1));
            strings.move_to(post);
            strings.line_to(pt(cx + side * (7.5 - 2.5 * f64::from(lane)), foot));
        }
    }
    c.stroke(
        &stems.into(),
        &Stroke::new(3.0),
        &solid(rgb(0x9a, 0x80, 0x48)),
    );
    c.fill(&buttons.into(), &solid(BONE));
    c.stroke(
        &strings.into(),
        &Stroke::new(0.7),
        &solid(rgb(0xe8, 0xcc, 0x90)),
    );
    c.fill(&posts.into(), &solid(rgb(0xd8, 0xb4, 0x60)));
}

/// The name burnt into the wood.
fn burnt_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, with_alpha(Color::WHITE, 0.55));
}

/// A title over a three line purfling.
fn purfled_section(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s);
    for (dy, w, ink) in [
        (9.6, 0.8, ROSEWOOD),
        (11.0, 0.8, BONE),
        (12.4, 0.8, ROSEWOOD),
    ] {
        let y = s.rect.y0 + dy;
        c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), w, ink);
    }
}

/// A window bound like the edge of a guitar.
fn bound_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(1.0), 5.0), 1.6, ROSEWOOD);
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.2), 4.0), 1.0, BONE);
}

/// A rosewood button with a bone ring and a pearl dot that turns.
fn pearl_knob(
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
        ticks.move_to(polar(center, 17.6, a));
        ticks.line_to(polar(center, 19.4, a));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(theme.text_muted));
    value_arc(c, center, 15.6, n, bipolar, 2.4, accent);
    c.fill_with(
        Circle::new(center + Vec2::new(1.4, 3.0), 13.4),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        Circle::new(center, 13.4),
        vgrad(
            center.y - 13.4,
            center.y + 13.4,
            rgb(0x74, 0x3e, 0x22),
            rgb(0x24, 0x0e, 0x06),
        ),
    );
    c.stroke_with(Circle::new(center, 10.6), 1.2, BONE);
    c.fill_with(Circle::new(center, 4.2), rgb(0xd4, 0xe4, 0xe0));
    c.fill_with(
        Circle::new(center + Vec2::new(-1.0, -1.0), 2.0),
        Color::WHITE,
    );
    c.stroke(
        &Line::new(polar(center, 5.6, angle(n)), polar(center, 12.8, angle(n))).into(),
        &round_stroke(2.4),
        &solid(BONE),
    );
}

// ---------------------------------------------------------------------------- Sunburst

/// The amber heart of the burst.
const AMBER: Color = rgb(0xf0, 0x9a, 0x1e);
/// The cream of bindings and lettering.
const CREAM: Color = rgb(0xfb, 0xee, 0xd2);

/// Amber to black burst lacquer with chrome hardware.
fn sunburst() -> Look {
    let top = rgb(0x16, 0x09, 0x04);
    let mut t = skin_base(
        top,
        rgb(0x0c, 0x05, 0x02),
        CREAM,
        rgb(0xf0, 0xd6, 0xa8),
        rgb(0xc4, 0xc8, 0xce),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.lcd = rgb(0x0a, 0x04, 0x02);
    t.knob_top = rgb(0xf4, 0xf6, 0xf8);
    t.knob_bottom = rgb(0x6c, 0x72, 0x7c);
    t.name_size = 16.0;
    let amber = rgb(0xff, 0xb4, 0x3c);
    let mut style = PanelStyle {
        ears: Ears::Custom(chrome_ear),
        surface: Surface::Custom(burst),
        lettering: Lettering::Custom {
            caption: amber,
            name: burst_name,
            section: binding_section,
        },
        knobs: Knobs::Custom(bell_knob),
        windows: Windows::Custom(chrome_window),
        lcd_text: amber,
        lcd_muted: rgb(0xd8, 0xa8, 0x70),
        ..gear_style()
    };
    style.display.series[0] = amber;
    Look::new(t, amber, style)
}

/// Polished chrome.
fn chrome(r: Rect) -> Brush {
    Brush::Gradient(
        Gradient::new_linear(pt(0.0, r.y0), pt(0.0, r.y1)).with_stops([
            rgb(0xfa, 0xfb, 0xfc),
            rgb(0xb6, 0xbc, 0xc6),
            rgb(0x52, 0x58, 0x62),
            rgb(0xd8, 0xdc, 0xe2),
        ]),
    )
}

/// A chrome strap with the mirror streaks of a polished part.
fn chrome_ear(c: &mut DisplayList, _: &Theme, r: Rect, _left: bool) {
    c.fill_with(
        r,
        Brush::Gradient(
            Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops([
                rgb(0x3c, 0x40, 0x48),
                rgb(0xf4, 0xf6, 0xf8),
                rgb(0x80, 0x86, 0x90),
                rgb(0xd0, 0xd4, 0xda),
                rgb(0x34, 0x38, 0x40),
            ]),
        ),
    );
}

/// The burst: amber low on the right, running out through red brown to black, the flame of the
/// maple under it, two chrome pickups under the strings and an f-hole in the name column.
fn burst(c: &mut DisplayList, _: &Theme, r: Rect) {
    let heart = pt(r.x0 + 535.0, r.y1 + 8.0);
    let reach = 330.0;
    let squash = 0.42;
    c.push_clip(&r.into());
    // Squashed about the top left corner, so the transform moves nothing.
    c.push_transform(Affine::scale_non_uniform(1.0, squash));
    let low = pt(heart.x, heart.y / squash);
    let gradient = Gradient::new_radial(low, reach as f32).with_stops([
        (0.0, AMBER),
        (0.22, rgb(0xd8, 0x74, 0x12)),
        (0.42, rgb(0x78, 0x28, 0x0a)),
        (0.64, rgb(0x34, 0x10, 0x06)),
        (1.0, with_alpha(rgb(0x10, 0x06, 0x03), 0.0)),
    ]);
    c.fill_with(Circle::new(low, reach), Brush::Gradient(gradient));
    c.pop_transform();
    let mut flame = BezPath::new();
    let mut x = r.x0 + 270.0;
    let mut i = 0u32;
    while x < r.x1 - 30.0 {
        let y = r.y1 - 68.0 + f64::from((i * 13) % 11);
        flame.move_to(pt(x, y));
        flame.curve_to(
            pt(x + 7.0, y + 20.0),
            pt(x - 5.0, y + 46.0),
            pt(x + 3.0, r.y1),
        );
        x += 9.0 + f64::from(i % 3) * 3.0;
        i += 1;
    }
    c.stroke(
        &flame.into(),
        &Stroke::new(3.0),
        &solid(with_alpha(Color::BLACK, 0.13)),
    );
    c.pop_clip();
    if let Some(room) = open_room(r) {
        let mut strings = BezPath::new();
        for (x, _) in [(room.x0 + 90.0, 0), (room.x0 + 210.0, 1)] {
            let body = Rect::new(x, room.y0 + 19.0, x + 44.0, r.y1 - 6.0);
            c.fill_with(
                RoundedRect::from_rect(body + Vec2::new(1.5, 3.0), 6.0),
                with_alpha(Color::BLACK, 0.45),
            );
            c.fill_with(RoundedRect::from_rect(body, 6.0), chrome(body));
            c.stroke_with(
                RoundedRect::from_rect(body.inset(-3.5), 4.0),
                0.9,
                rgb(0x6a, 0x70, 0x7a),
            );
            let mut poles = BezPath::new();
            for k in 0..6u32 {
                let y = body.y0 + 7.0 + f64::from(k) * (body.height() - 14.0) / 5.0;
                poles.extend(Circle::new(pt(x + 22.0, y), 3.0).path_elements(0.1));
            }
            c.fill(&poles.into(), &solid(rgb(0x2a, 0x2e, 0x36)));
        }
        // The tailpiece the strings end in.
        let tail = Rect::new(room.x1 - 74.0, room.y0 + 17.0, room.x1 - 58.0, r.y1 - 5.0);
        c.fill_with(
            RoundedRect::from_rect(tail + Vec2::new(1.5, 3.0), 7.0),
            with_alpha(Color::BLACK, 0.45),
        );
        c.fill_with(RoundedRect::from_rect(tail, 7.0), chrome(tail));
        let mut ferrules = BezPath::new();
        for k in 0..6u32 {
            let y = tail.y0 + 7.0 + f64::from(k) * (tail.height() - 14.0) / 5.0;
            strings.move_to(pt(room.x0, y));
            strings.line_to(pt(tail.x0 + 8.0, y));
            ferrules.extend(Circle::new(pt(tail.x0 + 8.0, y), 2.4).path_elements(0.1));
        }
        c.stroke(
            &strings.into(),
            &Stroke::new(0.9),
            &solid(rgb(0xe8, 0xea, 0xee)),
        );
        c.fill(&ferrules.into(), &solid(rgb(0x2a, 0x2e, 0x36)));
    }
    if let Some(room) = plate_room(r) {
        f_hole(c, room);
    }
}

/// An f-hole bound in cream, on its own small burst.
fn f_hole(c: &mut DisplayList, room: Rect) {
    let mid = room.center();
    let h = room.height() * 0.5 - 4.0;
    let glow = Gradient::new_radial(mid, 34.0).with_stops([
        (0.0, AMBER),
        (0.45, rgb(0xa8, 0x46, 0x0c)),
        (1.0, with_alpha(rgb(0x34, 0x10, 0x06), 0.0)),
    ]);
    c.fill_with(Circle::new(mid, 34.0), Brush::Gradient(glow));
    let at = |x: f64, f: f64| pt(mid.x + x, mid.y + h * f);
    let mut body = BezPath::new();
    body.move_to(at(14.0, -0.76));
    body.curve_to(at(12.0, -1.15), at(0.0, -1.05), at(0.0, -0.55));
    body.curve_to(at(0.0, -0.1), at(2.0, 0.35), at(-3.0, 0.72));
    body.curve_to(at(-6.0, 0.96), at(-13.0, 0.96), at(-14.0, 0.76));
    let mut bars = BezPath::new();
    bars.move_to(at(-8.0, 0.0));
    bars.line_to(at(9.0, 0.0));
    for (width, ink) in [(8.0, CREAM), (5.0, rgb(0x0a, 0x04, 0x02))] {
        c.stroke(&body.clone().into(), &round_stroke(width), &solid(ink));
        c.fill_with(Circle::new(at(14.0, -0.76), width * 0.82), ink);
        c.fill_with(Circle::new(at(-14.0, 0.76), width * 1.05), ink);
    }
    c.stroke(&bars.into(), &round_stroke(2.0), &solid(CREAM));
}

/// The name in cream over an amber shadow.
fn burst_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xb8, 0x5a, 0x0c));
}

/// A title over a cream binding.
fn binding_section(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.6, CREAM);
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 2.4), pt(s.rect.x1, y + 2.4)),
        0.8,
        with_alpha(AMBER, 0.8),
    );
}

/// A chrome surround.
fn chrome_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.4), 5.0), 2.2, chrome(r));
}

/// An amber bell knob with a chrome top, its figures round the skirt.
fn bell_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke_with(Circle::new(center, 17.4), 1.0, with_alpha(CREAM, 0.3));
    value_arc(c, center, 17.4, n, bipolar, 2.6, accent);
    c.fill_with(
        Circle::new(center + Vec2::new(1.4, 3.0), 13.6),
        with_alpha(Color::BLACK, 0.5),
    );
    c.fill_with(
        Circle::new(center, 13.6),
        vgrad(
            center.y - 13.6,
            center.y + 13.6,
            rgb(0xf8, 0xac, 0x30),
            rgb(0x7c, 0x3a, 0x06),
        ),
    );
    let mut figures = BezPath::new();
    for i in 0..=10u32 {
        let a = angle(n) + f64::from(i) * std::f64::consts::TAU / 11.0;
        figures.move_to(polar(center, 10.4, a));
        figures.line_to(polar(center, 12.4, a));
    }
    c.stroke(&figures.into(), &Stroke::new(1.1), &solid(CREAM));
    c.fill_with(
        Circle::new(center, 8.6),
        vgrad(
            center.y - 8.6,
            center.y + 8.6,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    c.stroke(
        &Line::new(polar(center, 1.0, angle(n)), polar(center, 8.6, angle(n))).into(),
        &round_stroke(2.2),
        &solid(rgb(0x14, 0x08, 0x04)),
    );
    // The fixed pointer of a bell knob is the mark that turns with it here.
    c.stroke(
        &Line::new(polar(center, 9.6, angle(n)), polar(center, 14.6, angle(n))).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

// ---------------------------------------------------------------------------- Fiesta

/// The red of the fan.
const RED: Color = rgb(0xd8, 0x20, 0x26);
/// The gold of its ribs.
const GOLD: Color = rgb(0xf4, 0xc2, 0x55);
/// The white of the lace.
const LACE: Color = rgb(0xf8, 0xf2, 0xee);

/// Red and black, an open fan and a lace edge.
fn fiesta() -> Look {
    let top = rgb(0x8c, 0x0c, 0x16);
    let mut t = skin_base(
        top,
        rgb(0x3a, 0x03, 0x0a),
        rgb(0xff, 0xf6, 0xf0),
        rgb(0xf6, 0xd4, 0xd0),
        rgb(0x12, 0x08, 0x0a),
    );
    t.plate = top;
    gear_tokens(&mut t);
    t.screw_light = rgb(0xf6, 0xd8, 0x90);
    t.screw_dark = rgb(0x7a, 0x58, 0x1c);
    t.lcd = rgb(0x0c, 0x04, 0x05);
    t.knob_top = rgb(0x2e, 0x24, 0x26);
    t.knob_bottom = rgb(0x06, 0x03, 0x04);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(lace_ear),
        surface: Surface::Custom(fan_and_lace),
        lettering: Lettering::Custom {
            caption: GOLD,
            name: fiesta_name,
            section: scalloped_section,
        },
        knobs: Knobs::Custom(rosette_knob),
        windows: Windows::Custom(gold_window),
        lcd_text: GOLD,
        lcd_muted: rgb(0xf0, 0xa0, 0x98),
        ..gear_style()
    };
    style.display.series[0] = GOLD;
    Look::new(t, GOLD, style)
}

/// Black lacquer with a ribbon of lace down the inner edge.
fn lace_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r,
            [
                rgb(0x1e, 0x0e, 0x12),
                rgb(0x0c, 0x04, 0x06),
                rgb(0x1e, 0x0e, 0x12),
            ],
        ),
    );
    let edge = if left { r.x1 } else { r.x0 };
    let dir = if left { -1.0 } else { 1.0 };
    let (mut scallops, mut eyes) = (BezPath::new(), BezPath::new());
    let mut y = r.y0 + 5.0;
    while y < r.y1 + 4.0 {
        scallops.extend(Circle::new(pt(edge, y), 4.6).path_elements(0.1));
        eyes.extend(Circle::new(pt(edge + dir * 1.8, y), 1.2).path_elements(0.1));
        y += 8.0;
    }
    c.push_clip(&r.into());
    c.fill(&scallops.into(), &solid(LACE));
    c.fill(&eyes.into(), &solid(rgb(0x0c, 0x04, 0x06)));
    c.pop_clip();
}

/// A rose in the name column, an open fan in the free room and lace along the foot.
fn fan_and_lace(c: &mut DisplayList, _: &Theme, r: Rect) {
    // A faint damask of little flowers.
    let mut flowers = BezPath::new();
    for (row, y) in [20.0, 52.0, 84.0, 116.0].into_iter().enumerate() {
        if y > r.height() - 8.0 {
            break;
        }
        let mut x = r.x0 + 24.0 + (row % 2) as f64 * 22.0;
        while x < r.x1 {
            for k in 0..5u32 {
                let a = f64::from(k) * std::f64::consts::TAU / 5.0;
                let petal = Circle::new(polar(pt(x, r.y0 + y), 3.4, a), 2.2);
                flowers.extend(petal.path_elements(0.1));
            }
            x += 44.0;
        }
    }
    c.fill(&flowers.into(), &solid(with_alpha(Color::BLACK, 0.14)));
    if let Some(room) = open_room(r) {
        c.push_clip(&room.into());
        fan(c, pt(room.x0 + 262.0, r.y1 - 5.0), 118.0);
        c.pop_clip();
        lace(c, Rect::new(r.x0 + 104.0, r.y1 - 9.0, r.x1, r.y1));
    }
    if let Some(room) = plate_room(r) {
        rose(c, room.center(), room.height() * 0.5 - 2.0);
    }
}

/// A fan open to a little less than half a turn, wider than it is tall.
fn fan(c: &mut DisplayList, pivot: Point, radius: f64) {
    const FOLDS: u32 = 14;
    let tall = 0.6;
    let (from, sweep) = (std::f64::consts::PI + 0.04, std::f64::consts::PI - 0.08);
    let at = |r: f64, a: f64| pivot + Vec2::new(a.cos() * r * 1.0, a.sin() * r * tall);
    let step = sweep / f64::from(FOLDS);
    let (mut reds, mut darks, mut lacework, mut ribs) = (
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
    );
    for i in 0..FOLDS {
        let (a, b) = (from + step * f64::from(i), from + step * f64::from(i + 1));
        let path = if i % 2 == 0 { &mut reds } else { &mut darks };
        path.move_to(at(radius * 0.4, a));
        path.line_to(at(radius, a));
        path.quad_to(at(radius * 1.07, (a + b) / 2.0), at(radius, b));
        path.line_to(at(radius * 0.4, b));
        path.close_path();
        lacework.move_to(at(radius * 0.93, a));
        lacework.quad_to(at(radius * 1.02, (a + b) / 2.0), at(radius * 0.93, b));
        lacework.extend(Circle::new(at(radius * 0.86, (a + b) / 2.0), 1.6).path_elements(0.1));
        ribs.move_to(pivot);
        ribs.line_to(at(radius * 0.52, a));
    }
    ribs.move_to(pivot);
    ribs.line_to(at(radius * 0.52, from + sweep));
    c.fill(&reds.into(), &solid(RED));
    c.fill(&darks.into(), &solid(rgb(0x1a, 0x06, 0x09)));
    c.stroke(&lacework.into(), &Stroke::new(1.3), &solid(LACE));
    let mut band = BezPath::new();
    for i in 0..=40u32 {
        let a = from + sweep * f64::from(i) / 40.0;
        let p = at(radius * 0.64, a);
        if i == 0 {
            band.move_to(p);
        } else {
            band.line_to(p);
        }
    }
    c.stroke(&band.clone().into(), &Stroke::new(3.0), &solid(GOLD));
    c.stroke(
        &band.into(),
        &Stroke::new(8.0).with_dashes(0.0, [2.0, 9.0]),
        &solid(with_alpha(GOLD, 0.6)),
    );
    c.stroke(&ribs.into(), &round_stroke(2.4), &solid(GOLD));
    c.fill_with(Circle::new(pivot, 5.0), GOLD);
    c.fill_with(Circle::new(pivot, 1.8), rgb(0x1a, 0x06, 0x09));
}

/// A white lace edge: scallops with eyelets hanging from a band.
fn lace(c: &mut DisplayList, r: Rect) {
    let (mut scallops, mut eyes) = (BezPath::new(), BezPath::new());
    let mut x = r.x0 + 5.0;
    while x < r.x1 + 4.0 {
        scallops.extend(Circle::new(pt(x, r.y1 - 2.0), 5.0).path_elements(0.1));
        eyes.extend(Circle::new(pt(x, r.y1 - 3.6), 1.4).path_elements(0.1));
        x += 9.0;
    }
    c.push_clip(&r.into());
    c.fill(&scallops.into(), &solid(LACE));
    c.fill(&eyes.into(), &solid(rgb(0x3a, 0x03, 0x0a)));
    c.pop_clip();
}

/// A carnation of red petals with two leaves.
fn rose(c: &mut DisplayList, center: Point, radius: f64) {
    let mut leaves = BezPath::new();
    for side in [-1.0, 1.0] {
        let tip = center + Vec2::new(38.0 * side, radius * 0.75);
        leaves.move_to(center);
        leaves.quad_to(center + Vec2::new(30.0 * side, -4.0), tip);
        leaves.quad_to(center + Vec2::new(14.0 * side, radius * 1.05), center);
    }
    c.fill(&leaves.into(), &solid(rgb(0x14, 0x46, 0x2a)));
    for (k, (scale, ink)) in [
        (1.0, rgb(0xb4, 0x10, 0x1e)),
        (0.76, RED),
        (0.52, rgb(0xee, 0x3c, 0x3a)),
        (0.28, rgb(0x9a, 0x0a, 0x18)),
    ]
    .into_iter()
    .enumerate()
    {
        let petals = 9 - k as u32;
        let ring = radius * scale;
        let turn = k as f64 * 0.4;
        let step = std::f64::consts::TAU / f64::from(petals);
        let mut p = BezPath::new();
        p.move_to(polar(center, ring * 0.82, turn));
        for i in 0..petals {
            let a = turn + step * f64::from(i);
            p.quad_to(
                polar(center, ring * 1.22, a + step * 0.5),
                polar(center, ring * 0.82, a + step),
            );
        }
        p.close_path();
        c.fill(&p.clone().into(), &solid(ink));
        c.stroke(
            &p.into(),
            &Stroke::new(0.8),
            &solid(with_alpha(Color::BLACK, 0.45)),
        );
    }
}

/// The name in white over black.
fn fiesta_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x0c, 0x02, 0x04));
}

/// A title over a gold rule with a row of small scallops.
fn scalloped_section(c: &mut DisplayList, theme: &Theme, s: &Section) {
    title(c, theme, s);
    let y = s.rect.y0 + 9.6;
    let mut p = BezPath::new();
    p.move_to(pt(s.rect.x0, y));
    p.line_to(pt(s.rect.x1, y));
    let mut x = s.rect.x0;
    p.move_to(pt(x, y));
    while x + 7.0 <= s.rect.x1 {
        p.quad_to(pt(x + 3.5, y + 4.6), pt(x + 7.0, y));
        x += 7.0;
    }
    c.stroke(&p.into(), &Stroke::new(1.0), &solid(GOLD));
}

/// A double gold line.
fn gold_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r.inset(-0.4), 8.0), 1.6, GOLD);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.2), 6.0),
        0.7,
        with_alpha(GOLD, 0.7),
    );
}

/// A black lacquer knob with a scalloped gold collar.
fn rosette_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke_with(Circle::new(center, 17.8), 1.0, with_alpha(LACE, 0.3));
    value_arc(c, center, 17.8, n, bipolar, 2.6, accent);
    c.fill_with(
        Circle::new(center + Vec2::new(1.4, 3.0), 14.0),
        with_alpha(Color::BLACK, 0.45),
    );
    let mut collar = BezPath::new();
    let step = std::f64::consts::TAU / 14.0;
    collar.move_to(polar(center, 13.2, 0.0));
    for i in 0..14u32 {
        let a = step * f64::from(i);
        collar.quad_to(
            polar(center, 16.0, a + step * 0.5),
            polar(center, 13.2, a + step),
        );
    }
    collar.close_path();
    c.fill(&collar.into(), &solid(GOLD));
    c.fill_with(
        Circle::new(center, 11.6),
        vgrad(
            center.y - 11.6,
            center.y + 11.6,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    c.stroke(
        &arc_path(
            center,
            9.6,
            1.1 * std::f64::consts::PI,
            0.8 * std::f64::consts::PI,
        )
        .into(),
        &round_stroke(1.0),
        &solid(with_alpha(Color::WHITE, 0.4)),
    );
    c.stroke(
        &Line::new(polar(center, 2.5, angle(n)), polar(center, 11.0, angle(n))).into(),
        &round_stroke(2.4),
        &solid(RED),
    );
    c.fill_with(Circle::new(polar(center, 8.4, angle(n)), 1.6), LACE);
}
