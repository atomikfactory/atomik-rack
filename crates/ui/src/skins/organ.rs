//! The skins of the Organ: Hardware, Cathedral and Jazz Club.

use crate::autolayout::Section;
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::organ_panel::{bar_color, drawbar_travel};
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Drawbar, Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, light_tokens, rgb,
    skin_base,
};
use crate::theme::{Theme, mix};
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.organ";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Cathedral => Some(cathedral()),
        SkinId::JazzClub => Some(jazz_club()),
        _ => None,
    }
}

/// Cream lacquer with wood ends.
fn hardware() -> Look {
    let top = rgb(0xf0, 0xe5, 0xc9);
    let accent = rgb(0x8c, 0x1f, 0x1a);
    let mut t = skin_base(
        top,
        rgb(0xdc, 0xcb, 0xa4),
        rgb(0x2b, 0x1a, 0x10),
        rgb(0x45, 0x30, 0x1f),
        rgb(0x6d, 0x35, 0x17),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    light_tokens(&mut t);
    let style = PanelStyle {
        ears: Ears::Wood,
        surface: Surface::Lacquer,
        ..crate::skin::gear_style()
    };
    Look::new(t, accent, style)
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

/// The name over a shadow of `ink`.
fn shadowed(c: &mut DisplayList, run: TextRun, ink: Color) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.0, 1.4);
    under.color = ink;
    c.text(&under);
    c.text(&run);
}

/// A horizontal gradient from `x0` to `x1`.
fn across<const N: usize>(x0: f64, x1: f64, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(x0, 0.0), pt(x1, 0.0)).with_stops(stops))
}

/// Which of the three kinds of drawbar `n` is: the sub footages, the octaves or the mutations.
fn family(n: usize) -> usize {
    let c = bar_color(n).to_rgba8();
    match (c.r, c.g) {
        (r, _) if r > 200 => 1,
        (r, _) if r > 60 => 0,
        _ => 2,
    }
}

/// The figure over a drawbar and the footage under it.
fn drawbar_texts(c: &mut DisplayList, r: Rect, d: &Drawbar<'_>, figure: Color, footage: Color) {
    let x = r.center().x;
    c.text(
        &TextRun::new(d.number.to_string(), pt(x, r.y0 + 9.0), 9.0, figure)
            .weight(700)
            .align(Align::Center),
    );
    c.text(
        &TextRun::new(d.label, pt(x, r.y1 - 3.0), 8.0, footage)
            .weight(600)
            .align(Align::Center)
            .fit(r.width() + 4.0),
    );
}

// ---- Cathedral ----

/// The glass colours.
const RUBY: Color = rgb(0xd0, 0x2c, 0x44);
const SAPPHIRE: Color = rgb(0x2c, 0x66, 0xd8);
const EMERALD: Color = rgb(0x1c, 0x9c, 0x66);
const TOPAZ: Color = rgb(0xf2, 0xb4, 0x2c);
/// The lead between the panes.
const LEAD: Color = rgb(0x0c, 0x0b, 0x10);
/// Gilding.
const GILT: Color = rgb(0xe8, 0xc4, 0x6c);

/// Dark dressed stone, gilt lettering, a lancet of stained glass, organ pipes at the ends and
/// drawbars glazed in jewel colours.
fn cathedral() -> Look {
    let top = rgb(0x3c, 0x39, 0x42);
    let mut t = skin_base(
        top,
        rgb(0x23, 0x21, 0x2a),
        rgb(0xf4, 0xee, 0xe0),
        rgb(0xd4, 0xce, 0xc4),
        rgb(0x12, 0x10, 0x16),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = GILT.with_alpha(0.7);
    t.screw_light = rgb(0xe8, 0xd0, 0x90);
    t.screw_dark = rgb(0x6c, 0x52, 0x20);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 36);
    t.knob_top = rgb(0x6c, 0x67, 0x72);
    t.knob_bottom = rgb(0x26, 0x23, 0x2c);
    t.knob_track = rgb(0x0c, 0x0b, 0x10);
    t.lcd = rgb(0x0b, 0x0e, 0x20);
    t.button = rgb(0x1c, 0x1a, 0x26);
    t.led_off = rgb(0x52, 0x1c, 0x28);
    t.name_size = 16.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(pipes),
        surface: Surface::Custom(ashlar),
        picture: Some(lancet),
        lettering: Lettering::Custom {
            caption: GILT,
            name: gilt_name,
            section: gothic_title,
        },
        knobs: Knobs::Custom(boss_knob),
        drawbar: Some(glazed_drawbar),
        button: Some(gilt_key),
        windows: Windows::Custom(gilt_window),
        lcd_text: rgb(0xff, 0xd8, 0x84),
        lcd_muted: rgb(0x9c, 0xb4, 0xec),
        button_text: rgb(0xf8, 0xee, 0xd4),
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, TOPAZ, style)
}

fn gilt_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0x8c, 0x68, 0x1c));
}

/// A gilt title over a fine rule with a diamond at each end.
fn gothic_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, GILT);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0 + 3.0, y), pt(s.rect.x1 - 3.0, y)),
        0.9,
        with_alpha(GILT, 0.75),
    );
    let mut ends = BezPath::new();
    for x in [s.rect.x0 + 2.5, s.rect.x1 - 2.5] {
        ends.move_to(pt(x - 2.5, y));
        ends.line_to(pt(x, y - 2.5));
        ends.line_to(pt(x + 2.5, y));
        ends.line_to(pt(x, y + 2.5));
        ends.close_path();
    }
    c.fill_with(ends, GILT);
}

/// Blocks of dressed stone, their joints barely seen, and coloured light falling across them.
fn ashlar(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    let course = 38.0;
    let mut y = r.y0;
    let mut row = 0u32;
    while y < r.y1 {
        dark.move_to(pt(r.x0, y));
        dark.line_to(pt(r.x1, y));
        light.move_to(pt(r.x0, y + 1.0));
        light.line_to(pt(r.x1, y + 1.0));
        let mut x = r.x0 + if row.is_multiple_of(2) { 46.0 } else { 90.0 };
        while x < r.x1 {
            dark.move_to(pt(x, y));
            dark.line_to(pt(x, (y + course).min(r.y1)));
            x += 88.0;
        }
        y += course;
        row += 1;
    }
    c.stroke(
        &dark.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.3)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.07)),
    );
    c.push_clip(&r.into());
    for (k, ink) in [RUBY, TOPAZ, SAPPHIRE].into_iter().enumerate() {
        let x = r.x0 + 60.0 + 46.0 * k as f64;
        let mut beam = BezPath::new();
        beam.move_to(pt(x, r.y0));
        beam.line_to(pt(x + 30.0, r.y0));
        beam.line_to(pt(x + 230.0, r.y1));
        beam.line_to(pt(x + 170.0, r.y1));
        beam.close_path();
        c.fill_with(beam, with_alpha(ink, 0.05));
    }
    c.pop_clip();
}

/// A rank of tin organ pipes in a dark case.
fn pipes(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let w = r.width() / 3.0;
    let mut mouths = BezPath::new();
    for i in 0..3u32 {
        // The pipes grow towards the middle of the organ.
        let step = if left { 2 - i } else { i };
        let x = r.x0 + f64::from(i) * w;
        let head = r.y0 + 6.0 + f64::from(step) * 14.0;
        let pipe = Rect::new(x + 0.3, head, x + w - 0.3, r.y1);
        c.fill_with(
            RoundedRect::from_rect(pipe, (2.4, 2.4, 0.0, 0.0)),
            across(
                pipe.x0,
                pipe.x1,
                [
                    rgb(0x5c, 0x58, 0x60),
                    rgb(0xf0, 0xea, 0xda),
                    rgb(0x46, 0x42, 0x4c),
                ],
            ),
        );
        let y = r.y1 - 46.0 + f64::from(step) * 8.0;
        mouths.move_to(pt(pipe.x0, y + 6.0));
        mouths.line_to(pt(pipe.center().x, y));
        mouths.line_to(pt(pipe.x1, y + 6.0));
        mouths.close_path();
    }
    c.fill_with(mouths, rgb(0x14, 0x12, 0x18));
}

/// A boss of carved stone in a gilt ring, studs for its scale.
fn boss_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut studs = BezPath::new();
    for i in 0..=6u32 {
        let p = on(at, 17.4, f64::from(i) / 6.0);
        studs.move_to(p + Vec2::new(-1.7, 0.0));
        studs.line_to(p + Vec2::new(0.0, -1.7));
        studs.line_to(p + Vec2::new(1.7, 0.0));
        studs.line_to(p + Vec2::new(0.0, 1.7));
        studs.close_path();
    }
    c.fill_with(studs, with_alpha(GILT, 0.75));
    if let Some(arc) = value_arc(at, 14.6, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.4), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.4), 12.6),
        with_alpha(Color::BLACK, 0.4),
    );
    c.fill_with(
        Circle::new(at, 12.4),
        vgrad(
            at.y - 12.4,
            at.y + 12.4,
            rgb(0xf4, 0xd8, 0x8c),
            rgb(0x74, 0x54, 0x1c),
        ),
    );
    c.fill_with(
        Circle::new(at, 10.6),
        vgrad(at.y - 10.6, at.y + 10.6, t.knob_top, t.knob_bottom),
    );
    // A quatrefoil carved in the face.
    let mut foil = BezPath::new();
    for (dx, dy) in [(0.0, -3.4), (3.4, 0.0), (0.0, 3.4), (-3.4, 0.0)] {
        foil.extend(Circle::new(at + Vec2::new(dx, dy), 3.0).path_elements(0.1));
    }
    c.stroke(
        &foil.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::BLACK, 0.45)),
    );
    c.stroke(
        &Line::new(on(at, 2.0, n), on(at, 10.0, n)).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

/// A drawbar glazed with one pane of coloured glass for each step it is pulled out, and a
/// jewelled gilt handle.
fn glazed_drawbar(c: &mut DisplayList, t: &Theme, r: Rect, d: Drawbar<'_>) {
    let (x, top, bottom) = drawbar_travel(r);
    drawbar_texts(c, r, &d, t.text, t.text);
    c.fill_with(
        RoundedRect::new(x - 5.0, top - 2.0, x + 5.0, bottom + 2.0, 5.0),
        t.knob_track,
    );
    let mut ticks = BezPath::new();
    for i in 0..=8u32 {
        let y = top + (bottom - top) * f64::from(i) / 8.0;
        ticks.move_to(pt(x + 7.0, y));
        ticks.line_to(pt(x + if i % 4 == 0 { 11.0 } else { 9.5 }, y));
    }
    c.stroke(
        &ticks.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(GILT, 0.55)),
    );
    let y = top + (bottom - top) * d.pos;
    let (glass, jewel) = match family(d.n) {
        0 => (RUBY, rgb(0xf0, 0x4c, 0x60)),
        1 => (TOPAZ, rgb(0xff, 0xf2, 0xc8)),
        _ => (SAPPHIRE, rgb(0x58, 0x9c, 0xff)),
    };
    if y > top + 1.0 {
        c.fill_with(
            Rect::new(x - 3.6, top, x + 3.6, y),
            across(
                x - 3.6,
                x + 3.6,
                [
                    mix(glass, Color::BLACK, 0.25),
                    mix(glass, Color::WHITE, 0.4),
                    glass,
                ],
            ),
        );
        let mut leads = BezPath::new();
        for i in 1..=8u32 {
            let ly = y - (bottom - top) * f64::from(i) / 8.0;
            if ly > top + 1.0 {
                leads.move_to(pt(x - 3.6, ly));
                leads.line_to(pt(x + 3.6, ly));
            }
        }
        c.stroke(&leads.into(), &Stroke::new(1.3), &solid(LEAD));
    }
    let cap = Rect::new(x - 10.0, y - 4.0, x + 10.0, y + 4.0);
    c.fill_with(
        RoundedRect::from_rect(cap + Vec2::new(0.8, 0.6), 4.0),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        RoundedRect::from_rect(cap, 4.0),
        vgrad(cap.y0, cap.y1, rgb(0xf8, 0xe0, 0x9c), rgb(0x8c, 0x66, 0x24)),
    );
    let mut stone = BezPath::new();
    stone.move_to(pt(x - 5.5, y));
    stone.line_to(pt(x, y - 3.2));
    stone.line_to(pt(x + 5.5, y));
    stone.line_to(pt(x, y + 3.2));
    stone.close_path();
    c.fill_with(stone.clone(), jewel);
    c.stroke_with(stone, 0.8, LEAD);
}

/// A dark key with a gilt line.
fn gilt_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.2, GILT);
}

/// A double gilt frame.
fn gilt_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 4.0), 1.4, GILT);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.0), 5.0),
        0.6,
        with_alpha(GILT, 0.5),
    );
}

/// The outline of a pointed arch from its foot at `y1`, springing at `spring`.
fn pointed(x0: f64, x1: f64, apex: f64, spring: f64, y1: f64) -> BezPath {
    let mid = (x0 + x1) / 2.0;
    let rise = spring - apex;
    let mut p = BezPath::new();
    p.move_to(pt(x0, y1));
    p.line_to(pt(x0, spring));
    p.curve_to(
        pt(x0, spring - rise * 0.55),
        pt(mid - (mid - x0) * 0.45, apex + rise * 0.1),
        pt(mid, apex),
    );
    p.curve_to(
        pt(mid + (x1 - mid) * 0.45, apex + rise * 0.1),
        pt(x1, spring - rise * 0.55),
        pt(x1, spring),
    );
    p.line_to(pt(x1, y1));
    p.close_path();
    p
}

/// A tall pointed window: a rose over two lights of diamond panes, set in pale stone.
fn lancet(c: &mut DisplayList, _: &Theme, area: Rect) {
    let h = area.height();
    let (x0, x1) = (area.x0 + 8.0, area.x1 - 8.0);
    let mid = (x0 + x1) / 2.0;
    let (apex, foot) = (area.y0 + 4.0, area.y1 - 9.0);
    let spring = apex + (h * 0.34).min(52.0);
    let stone = pointed(x0 - 5.0, x1 + 5.0, apex - 3.0, spring, foot);
    c.fill_with(
        stone,
        vgrad(apex, foot, rgb(0xb4, 0xac, 0x9c), rgb(0x6c, 0x66, 0x60)),
    );
    c.fill_with(
        Rect::new(x0 - 8.0, foot, x1 + 8.0, foot + 5.0),
        rgb(0xc4, 0xbc, 0xac),
    );
    let opening = pointed(x0, x1, apex + 3.0, spring, foot - 2.0);
    c.fill_with(opening.clone(), LEAD);
    c.push_clip(&opening.clone().into());
    // Diamond panes, four colours repeating.
    let mut panes = [
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
        BezPath::new(),
    ];
    let (half, tall) = ((x1 - x0) / 8.0, 9.0);
    let mut y = apex;
    let mut row = 0usize;
    while y < foot + tall {
        let mut col = 0usize;
        let mut x = x0 + if row.is_multiple_of(2) { 0.0 } else { half };
        while x <= x1 + half {
            // Ruby and sapphire ground, an emerald border, a topaz column in each light.
            let k = if x < x0 + half * 1.5 || x > x1 - half * 1.5 {
                2
            } else if (x - mid).abs() > half * 1.5 && !(row + col).is_multiple_of(3) {
                3
            } else {
                usize::from((row / 2 + col).is_multiple_of(2))
            };
            let p = &mut panes[k];
            p.move_to(pt(x, y - tall + 1.0));
            p.line_to(pt(x + half - 0.7, y));
            p.line_to(pt(x, y + tall - 1.0));
            p.line_to(pt(x - half + 0.7, y));
            p.close_path();
            x += half * 2.0;
            col += 1;
        }
        y += tall;
        row += 1;
    }
    for (p, ink) in panes.into_iter().zip([SAPPHIRE, RUBY, EMERALD, TOPAZ]) {
        c.fill_with(p, ink);
    }
    // Daylight from above.
    c.fill_with(
        Rect::new(x0, apex, x1, foot),
        vgrad(
            apex,
            foot,
            with_alpha(Color::WHITE, 0.28),
            with_alpha(Color::BLACK, 0.3),
        ),
    );
    let mut mullion = BezPath::new();
    mullion.move_to(pt(mid, spring + 4.0));
    mullion.line_to(pt(mid, foot));
    mullion.move_to(pt(x0, spring + 4.0));
    mullion.curve_to(
        pt(x0 + 6.0, spring - 10.0),
        pt(mid - 4.0, spring - 6.0),
        pt(mid, spring + 4.0),
    );
    mullion.curve_to(
        pt(mid + 4.0, spring - 6.0),
        pt(x1 - 6.0, spring - 10.0),
        pt(x1, spring + 4.0),
    );
    c.stroke(&mullion.into(), &Stroke::new(2.6), &solid(LEAD));
    // The rose in the head.
    let at = pt(mid, apex + (spring - apex) * 0.6);
    let radius = ((x1 - x0) * 0.3).min((spring - apex) * 0.36);
    c.fill_with(Circle::new(at, radius + 1.5), LEAD);
    let mut petals = BezPath::new();
    for i in 0..8u32 {
        let a = f64::from(i) * std::f64::consts::FRAC_PI_4;
        let p = at + Vec2::new(a.cos(), a.sin()) * (radius * 0.66);
        petals.extend(Circle::new(p, radius * 0.24).path_elements(0.1));
    }
    c.fill_with(petals, TOPAZ);
    c.fill_with(Circle::new(at, radius * 0.34), RUBY);
    c.stroke_with(Circle::new(at, radius), 1.4, GILT);
    c.pop_clip();
    c.stroke_with(opening, 2.0, LEAD);
}

// ---- Jazz Club ----

/// Polished brass.
const BRASS: Color = rgb(0xe2, 0xb0, 0x5c);
/// Bakelite cream.
const CREAM: Color = rgb(0xf8, 0xea, 0xcc);

/// Burgundy velvet and brass: a spot on a rotor horn, brass knobs and drawbars with round
/// bakelite handles.
fn jazz_club() -> Look {
    let top = rgb(0x62, 0x14, 0x2c);
    let mut t = skin_base(
        top,
        rgb(0x30, 0x07, 0x15),
        CREAM,
        rgb(0xec, 0xd2, 0xb4),
        rgb(0x1c, 0x04, 0x0c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = BRASS.with_alpha(0.8);
    t.screw_light = rgb(0xf4, 0xd8, 0x98);
    t.screw_dark = rgb(0x7c, 0x54, 0x1c);
    t.bevel_light = Color::from_rgba8(255, 220, 190, 50);
    t.knob_top = rgb(0x3a, 0x26, 0x20);
    t.knob_bottom = rgb(0x0e, 0x08, 0x06);
    t.knob_track = rgb(0x16, 0x04, 0x0a);
    t.lcd = rgb(0x18, 0x08, 0x08);
    t.button = rgb(0x26, 0x0a, 0x12);
    t.led_off = rgb(0x6a, 0x34, 0x20);
    t.name_size = 17.0;
    let mut style = PanelStyle {
        ears: Ears::Custom(brass_pole),
        surface: Surface::Custom(velvet),
        picture: Some(stage),
        lettering: Lettering::Custom {
            caption: BRASS,
            name: marquee_name,
            section: brass_title,
        },
        knobs: Knobs::Custom(brass_knob),
        drawbar: Some(bakelite_drawbar),
        button: Some(brass_key),
        windows: Windows::Custom(brass_window),
        lcd_text: rgb(0xff, 0xc8, 0x70),
        lcd_muted: rgb(0xd8, 0x9c, 0x94),
        button_text: CREAM,
        ..crate::skin::gear_style()
    };
    style.display.series[0] = style.lcd_text;
    style.display.rule = style.lcd_muted.with_alpha(0.45);
    Look::new(t, BRASS, style)
}

fn marquee_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    shadowed(c, run, rgb(0xc0, 0x80, 0x28));
}

/// A brass title over a double rail.
fn brass_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, rgb(0xf4, 0xcc, 0x80));
    let y = s.rect.y0 + 9.5;
    c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.4, BRASS);
    c.stroke_with(
        Line::new(pt(s.rect.x0, y + 2.6), pt(s.rect.x1, y + 2.6)),
        0.6,
        with_alpha(BRASS, 0.55),
    );
}

/// The soft folds of a velvet curtain.
fn velvet(c: &mut DisplayList, _: &Theme, r: Rect) {
    let folds = (r.width() / 58.0).round().max(1.0);
    let pitch = r.width() / folds;
    for i in 0..folds as u32 {
        let x = r.x0 + f64::from(i) * pitch;
        c.fill_with(
            Rect::new(x, r.y0, x + pitch, r.y1),
            across(
                x,
                x + pitch,
                [
                    with_alpha(Color::BLACK, 0.22),
                    with_alpha(Color::WHITE, 0.035),
                    with_alpha(Color::BLACK, 0.22),
                ],
            ),
        );
    }
}

/// A brass post for a curtain, with a rope collar.
fn brass_pole(c: &mut DisplayList, t: &Theme, r: Rect, _: bool) {
    c.fill_with(r, t.ear);
    let pole = r.inset((-2.5, 0.0));
    c.fill_with(
        pole,
        across(
            pole.x0,
            pole.x1,
            [
                rgb(0x5c, 0x38, 0x10),
                rgb(0xff, 0xe8, 0xb0),
                rgb(0xc8, 0x94, 0x40),
                rgb(0x48, 0x2a, 0x0c),
            ],
        ),
    );
    let mut collars = BezPath::new();
    for y in [r.y0 + 56.0, r.y1 - 56.0] {
        collars.extend(Rect::new(r.x0 + 0.5, y, r.x1 - 0.5, y + 4.0).path_elements(0.1));
    }
    c.fill_with(collars, rgb(0x6c, 0x44, 0x14));
}

/// A knurled brass skirt round a black dome with a cream line.
fn brass_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, _: Color) {
    let mut ticks = BezPath::new();
    for i in 0..=10u32 {
        let f = f64::from(i) / 10.0;
        ticks.move_to(on(at, 17.0, f));
        ticks.line_to(on(at, 19.0, f));
    }
    c.stroke(
        &ticks.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(CREAM, 0.6)),
    );
    if let Some(arc) = value_arc(at, 15.4, n, bipolar) {
        c.stroke(
            &arc.into(),
            &Stroke::new(2.2),
            &solid(rgb(0xff, 0xcc, 0x6c)),
        );
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.2, 3.0), 13.4),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        Circle::new(at, 13.4),
        vgrad(
            at.y - 13.4,
            at.y + 13.4,
            rgb(0xff, 0xe6, 0xac),
            rgb(0x80, 0x54, 0x18),
        ),
    );
    let mut knurl = BezPath::new();
    for i in 0..24u32 {
        let a = f64::from(i) * std::f64::consts::PI / 12.0;
        let d = Vec2::new(a.cos(), a.sin());
        knurl.move_to(at + d * 10.8);
        knurl.line_to(at + d * 13.2);
    }
    c.stroke(
        &knurl.into(),
        &Stroke::new(0.9),
        &solid(rgb(0x5c, 0x3a, 0x0e)),
    );
    c.fill_with(
        Circle::new(at, 9.6),
        vgrad(at.y - 9.6, at.y + 9.6, t.knob_top, t.knob_bottom),
    );
    c.stroke(
        &arc_path(at, 7.4, 1.15 * std::f64::consts::PI, 1.2).into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::WHITE, 0.25)),
    );
    c.stroke(
        &Line::new(on(at, 2.5, n), on(at, 9.0, n)).into(),
        &round_stroke(2.3),
        &solid(CREAM),
    );
}

/// A brass rod, a ring at every step, ending in a round-shouldered bakelite handle.
fn bakelite_drawbar(c: &mut DisplayList, t: &Theme, r: Rect, d: Drawbar<'_>) {
    let (x, top, bottom) = drawbar_travel(r);
    drawbar_texts(c, r, &d, t.text, rgb(0xf4, 0xcc, 0x80));
    c.fill_with(
        RoundedRect::new(x - 4.0, top - 2.0, x + 4.0, bottom + 2.0, 4.0),
        t.knob_track,
    );
    let mut dots = BezPath::new();
    for i in 0..=8u32 {
        let y = top + (bottom - top) * f64::from(i) / 8.0;
        let size = if i % 4 == 0 { 1.4 } else { 0.9 };
        dots.extend(Circle::new(pt(x + 8.5, y), size).path_elements(0.1));
    }
    c.fill_with(dots, with_alpha(BRASS, 0.75));
    let y = top + (bottom - top) * d.pos;
    if y > top + 1.0 {
        c.fill_with(
            Rect::new(x - 2.6, top, x + 2.6, y),
            across(
                x - 2.6,
                x + 2.6,
                [
                    rgb(0x80, 0x54, 0x18),
                    rgb(0xff, 0xec, 0xb8),
                    rgb(0x8c, 0x60, 0x20),
                ],
            ),
        );
        let mut rings = BezPath::new();
        for i in 1..=8u32 {
            let ry = y - (bottom - top) * f64::from(i) / 8.0;
            if ry > top + 1.0 {
                rings.move_to(pt(x - 2.6, ry));
                rings.line_to(pt(x + 2.6, ry));
            }
        }
        c.stroke(
            &rings.into(),
            &Stroke::new(0.9),
            &solid(rgb(0x4c, 0x2e, 0x08)),
        );
    }
    let body = match family(d.n) {
        0 => rgb(0xb0, 0x40, 0x20),
        1 => rgb(0xf6, 0xe8, 0xc6),
        _ => rgb(0x24, 0x1c, 0x1a),
    };
    let cap = Rect::new(x - 10.0, y - 4.0, x + 10.0, y + 4.0);
    c.fill_with(
        RoundedRect::from_rect(cap + Vec2::new(0.8, 0.6), 4.0),
        with_alpha(Color::BLACK, 0.45),
    );
    c.fill_with(
        RoundedRect::from_rect(cap, 4.0),
        vgrad(
            cap.y0,
            cap.y1,
            mix(body, Color::WHITE, 0.3),
            mix(body, Color::BLACK, 0.15),
        ),
    );
    c.stroke_with(RoundedRect::from_rect(cap, 4.0), 0.8, BRASS);
    c.stroke(
        &Line::new(pt(x - 5.0, y - 1.6), pt(x + 5.0, y - 1.6)).into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::WHITE, 0.6)),
    );
}

/// A dark key with a brass rim.
fn brass_key(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 7.0), t.button);
    c.stroke_with(RoundedRect::from_rect(r, 7.0), 1.6, BRASS);
}

/// A brass frame, lit from above.
fn brass_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.6), 4.5),
        2.2,
        vgrad(r.y0, r.y1, rgb(0xff, 0xe6, 0xac), rgb(0x80, 0x54, 0x18)),
    );
}

/// A spot lamp over a rotor horn: the two bells on their spindle, the air they stir drawn as
/// arcs, a pool of light on the boards.
fn stage(c: &mut DisplayList, _: &Theme, area: Rect) {
    let h = area.height();
    let cx = area.center().x;
    let (lamp, floor) = (area.y0 + 9.0, area.y1 - 8.0);
    let light = rgb(0xff, 0xdc, 0x9c);
    // The cone of light.
    let mut cone = BezPath::new();
    cone.move_to(pt(cx - 6.0, lamp + 4.0));
    cone.line_to(pt(cx + 6.0, lamp + 4.0));
    cone.line_to(pt(area.x1 - 3.0, floor));
    cone.line_to(pt(area.x0 + 3.0, floor));
    cone.close_path();
    c.fill_with(
        cone,
        vgrad(lamp, floor, with_alpha(light, 0.5), with_alpha(light, 0.05)),
    );
    c.fill_with(
        vello::kurbo::Ellipse::new(pt(cx, floor), (area.width() * 0.46, 6.0), 0.0),
        with_alpha(light, 0.35),
    );
    // The lamp.
    let mut shade = BezPath::new();
    shade.move_to(pt(cx - 5.0, area.y0));
    shade.line_to(pt(cx + 5.0, area.y0));
    shade.line_to(pt(cx + 9.0, lamp + 4.0));
    shade.line_to(pt(cx - 9.0, lamp + 4.0));
    shade.close_path();
    c.fill_with(
        shade,
        across(
            cx - 9.0,
            cx + 9.0,
            [rgb(0x5c, 0x38, 0x10), BRASS, rgb(0x48, 0x2a, 0x0c)],
        ),
    );
    c.fill_with(
        vello::kurbo::Ellipse::new(pt(cx, lamp + 4.0), (9.0, 2.4), 0.0),
        rgb(0xff, 0xf4, 0xd8),
    );
    // The rotor horn: the near bell to the right, its counterweight to the left.
    let hub = pt(cx, area.y0 + h * 0.6);
    let reach = area.width() * 0.4;
    let mouth = (h * 0.13).min(21.0);
    let brass = vgrad(
        hub.y - mouth,
        hub.y + mouth,
        rgb(0xff, 0xea, 0xb4),
        rgb(0x7c, 0x50, 0x16),
    );
    // The stand.
    c.fill_with(
        Rect::new(cx - 2.2, hub.y, cx + 2.2, floor - 4.0),
        rgb(0x8c, 0x60, 0x20),
    );
    let mut base = BezPath::new();
    base.move_to(pt(cx - 15.0, floor));
    base.line_to(pt(cx - 7.0, floor - 6.0));
    base.line_to(pt(cx + 7.0, floor - 6.0));
    base.line_to(pt(cx + 15.0, floor));
    base.close_path();
    c.fill_with(base, rgb(0xb0, 0x80, 0x30));
    for side in [-1.0, 1.0] {
        let end = cx + side * reach;
        let mut bell = BezPath::new();
        bell.move_to(pt(cx, hub.y - 3.5));
        bell.curve_to(
            pt(cx + side * reach * 0.55, hub.y - 4.0),
            pt(end - side * 6.0, hub.y - mouth * 0.55),
            pt(end, hub.y - mouth),
        );
        bell.line_to(pt(end, hub.y + mouth));
        bell.curve_to(
            pt(end - side * 6.0, hub.y + mouth * 0.55),
            pt(cx + side * reach * 0.55, hub.y + 4.0),
            pt(cx, hub.y + 3.5),
        );
        bell.close_path();
        c.fill_with(bell, brass.clone());
        let rim = vello::kurbo::Ellipse::new(pt(end, hub.y), (4.6, mouth), 0.0);
        c.fill_with(rim, rgb(0x2a, 0x10, 0x06));
        c.stroke_with(rim, 1.6, rgb(0xff, 0xe6, 0xac));
    }
    c.fill_with(Circle::new(hub, 7.0), rgb(0xe8, 0xbc, 0x68));
    c.fill_with(Circle::new(hub, 2.6), rgb(0x48, 0x2a, 0x0c));
    // The spin: arcs above and below, each with an arrow head.
    let mut spin = BezPath::new();
    for start in [1.2, 0.2] {
        let start = start * std::f64::consts::PI;
        for k in [1.0, 1.24] {
            let radius = (mouth + 8.0) * k;
            let arc = arc_path(hub, radius, start, 0.6 * std::f64::consts::PI);
            spin.extend(arc.elements().iter().copied());
        }
    }
    c.stroke(
        &spin.into(),
        &round_stroke(1.2),
        &solid(with_alpha(CREAM, 0.7)),
    );
}
