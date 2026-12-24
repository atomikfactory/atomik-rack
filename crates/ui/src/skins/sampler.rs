//! The skins of the Sampler: Hardware, Cassette and Vinyl.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{KNOB_START, KNOB_SWEEP, arc_path, round_stroke, solid, vgrad, with_alpha};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, gear_style, gear_tokens,
    light_tokens, rgb, skin_base,
};
use crate::skin_paint::{contour, scatter};
use crate::theme::Theme;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.sampler";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Cassette => Some(cassette()),
        SkinId::Vinyl => Some(vinyl()),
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

// ---------------------------------------------------------------------------- Hardware

/// The blue-grey of the keys and caps.
const SLATE: Color = rgb(0x46, 0x57, 0x6c);
/// The putty of the case.
const PUTTY: Color = rgb(0xca, 0xc6, 0xb8);

/// A putty-grey studio box with blue-grey keys, a disk slot, a data wheel and a green display.
fn hardware() -> Look {
    let ink = rgb(0x1b, 0x1d, 0x22);
    let accent = rgb(0x1d, 0x4a, 0x7a);
    let mut t = skin_base(
        PUTTY,
        rgb(0xb4, 0xb0, 0xa2),
        ink,
        rgb(0x2a, 0x2d, 0x33),
        rgb(0x8e, 0x8b, 0x80),
    );
    t.plate = PUTTY;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.lcd = rgb(0xb5, 0xc6, 0x8a);
    t.button = SLATE;
    t.knob_top = rgb(0x62, 0x75, 0x8c);
    t.knob_bottom = rgb(0x32, 0x40, 0x52);
    t.knob_track = rgb(0x2a, 0x2c, 0x30);
    t.led_off = rgb(0x6b, 0x3a, 0x30);
    let dark = rgb(0x15, 0x22, 0x0c);
    let muted = rgb(0x33, 0x45, 0x1c);
    let mut style = PanelStyle {
        ears: Ears::Custom(putty_ear),
        surface: Surface::Custom(putty_case),
        picture: Some(front_panel),
        knobs: Knobs::Custom(slate_knob),
        lcd_text: dark,
        lcd_muted: muted,
        button_text: rgb(0xf6, 0xf7, 0xf9),
        ..gear_style()
    };
    style.display.series = [
        dark,
        rgb(0x0e, 0x35, 0x4c),
        rgb(0x4a, 0x1d, 0x10),
        rgb(0x33, 0x1b, 0x4a),
        rgb(0x52, 0x14, 0x22),
        rgb(0x3c, 0x30, 0x00),
    ];
    style.display.rule = muted.with_alpha(0.4);
    Look::new(t, accent, style)
}

/// A folded sheet-metal flange with two long mounting slots.
fn putty_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r,
            if left {
                [
                    rgb(0xa8, 0xa4, 0x97),
                    rgb(0xbd, 0xb9, 0xab),
                    rgb(0x86, 0x83, 0x78),
                ]
            } else {
                [
                    rgb(0x86, 0x83, 0x78),
                    rgb(0xbd, 0xb9, 0xab),
                    rgb(0xa8, 0xa4, 0x97),
                ]
            },
        ),
    );
    let mid = r.center().x;
    for f in [0.3, 0.7] {
        let y = r.y0 + r.height() * f;
        let half = (r.height() * 0.07).min(14.0);
        c.fill_with(
            RoundedRect::new(mid - 3.0, y - half, mid + 3.0, y + half, 3.0),
            rgb(0x23, 0x22, 0x1f),
        );
    }
}

/// The fine sandy grain of a moulded case, and vent slots along the top right corner.
fn putty_case(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut grain = BezPath::new();
    for at in scatter(r, (r.area() / 520.0) as u32, 41) {
        grain.move_to(at);
        grain.line_to(at + Vec2::new(1.0, 0.0));
    }
    c.stroke(
        &grain.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::WHITE, 0.2)),
    );
    if r.height() < 120.0 {
        return;
    }
    let mut vents = BezPath::new();
    let mut lips = BezPath::new();
    for i in 0..14u32 {
        let x = r.x1 - 40.0 - f64::from(i) * 9.0;
        vents.move_to(pt(x, r.y1 - 44.0));
        vents.line_to(pt(x - 10.0, r.y1 - 14.0));
        lips.move_to(pt(x + 2.0, r.y1 - 44.0));
        lips.line_to(pt(x - 8.0, r.y1 - 14.0));
    }
    c.stroke(
        &vents.into(),
        &round_stroke(3.2),
        &solid(with_alpha(Color::BLACK, 0.42)),
    );
    c.stroke(
        &lips.into(),
        &round_stroke(1.0),
        &solid(with_alpha(Color::WHITE, 0.45)),
    );
}

/// The front of the box under the name: a disk drive, a data wheel and a keypad.
fn front_panel(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let top = area.y0 + 4.0;
    // The disk drive: a bay, its slot, the eject key and the lamp.
    let bay = Rect::new(area.x0 + 4.0, top, area.x1 - 4.0, top + 42.0);
    c.fill_with(
        RoundedRect::from_rect(bay, 3.0),
        vgrad(bay.y0, bay.y1, rgb(0x9c, 0x98, 0x8b), rgb(0xc4, 0xc0, 0xb2)),
    );
    c.stroke_with(
        RoundedRect::from_rect(bay, 3.0),
        1.0,
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        RoundedRect::new(bay.x0 + 5.0, top + 12.0, bay.x1 - 5.0, top + 18.0, 2.0),
        rgb(0x16, 0x15, 0x13),
    );
    c.fill_with(
        RoundedRect::new(cx - 9.0, top + 18.0, cx + 9.0, top + 22.0, 1.5),
        rgb(0x2b, 0x29, 0x25),
    );
    c.fill_with(
        RoundedRect::new(bay.x1 - 22.0, top + 28.0, bay.x1 - 6.0, top + 36.0, 2.0),
        vgrad(top + 28.0, top + 36.0, rgb(0x6d, 0x80, 0x97), SLATE),
    );
    c.fill_with(
        Circle::new(pt(bay.x0 + 10.0, top + 32.0), 2.6),
        rgb(0x3f, 0x8c, 0x3a),
    );
    // The data wheel, its dimple and the scale around it.
    let wheel = pt(cx, top + 82.0);
    let mut scale = BezPath::new();
    for i in 0..24u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 24.0;
        scale.move_to(polar(wheel, 30.0, a));
        scale.line_to(polar(wheel, 33.0, a));
    }
    c.stroke(
        &scale.into(),
        &Stroke::new(0.9),
        &solid(rgb(0x5d, 0x5a, 0x50)),
    );
    c.fill_with(
        Circle::new(wheel + Vec2::new(2.0, 4.0), 27.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        Circle::new(wheel, 27.0),
        vgrad(
            wheel.y - 27.0,
            wheel.y + 27.0,
            rgb(0x70, 0x83, 0x9b),
            rgb(0x2b, 0x37, 0x48),
        ),
    );
    c.stroke_with(Circle::new(wheel, 21.0), 1.0, with_alpha(Color::WHITE, 0.3));
    let dimple = wheel + Vec2::new(-9.0, -10.0);
    c.fill_with(
        Circle::new(dimple, 6.5),
        vgrad(
            dimple.y - 6.5,
            dimple.y + 6.5,
            rgb(0x1d, 0x26, 0x33),
            rgb(0x74, 0x87, 0x9e),
        ),
    );
    // The keypad.
    let keys_top = top + 124.0;
    let row_h = ((area.y1 - keys_top) / 4.0).min(24.0);
    if row_h < 10.0 {
        return;
    }
    let (mut shadows, mut keys, mut marks) = (BezPath::new(), BezPath::new(), BezPath::new());
    for row in 0..4u32 {
        for col in 0..3u32 {
            let x = area.x0 + 5.0 + f64::from(col) * 24.0;
            let y = keys_top + f64::from(row) * row_h;
            let key = RoundedRect::new(x, y, x + 20.0, y + row_h - 6.0, 2.5);
            shadows.extend(vello::kurbo::Shape::path_elements(
                &(key + Vec2::new(0.6, 2.2)),
                0.1,
            ));
            keys.extend(vello::kurbo::Shape::path_elements(&key, 0.1));
            marks.move_to(pt(x + 6.0, y + 3.0));
            marks.line_to(pt(x + 14.0, y + 3.0));
        }
    }
    c.fill(&shadows.into(), &solid(with_alpha(Color::BLACK, 0.3)));
    c.fill(
        &keys.into(),
        &vgrad(
            keys_top,
            keys_top + row_h * 4.0,
            rgb(0x5d, 0x70, 0x88),
            rgb(0x3b, 0x4a, 0x5d),
        ),
    );
    c.stroke(
        &marks.into(),
        &round_stroke(1.2),
        &solid(with_alpha(Color::WHITE, 0.6)),
    );
}

/// A flat blue-grey cap with a white line, in a ring of printed dots.
fn slate_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut dots = BezPath::new();
    for i in 0..=10u32 {
        let a = angle(f64::from(i) / 10.0);
        dots.move_to(polar(center, 18.2, a));
        dots.line_to(polar(center, 18.3, a));
    }
    c.stroke(&dots.into(), &round_stroke(2.0), &solid(theme.text_muted));
    value_arc(c, center, 15.0, n, bipolar, 2.2, accent);
    c.fill_with(
        Circle::new(center + Vec2::new(1.2, 2.8), 12.6),
        with_alpha(Color::BLACK, 0.32),
    );
    c.fill_with(Circle::new(center, 12.8), rgb(0x2a, 0x34, 0x42));
    c.fill_with(
        Circle::new(center, 11.0),
        vgrad(
            center.y - 11.0,
            center.y + 11.0,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    c.stroke(
        &arc_path(
            center,
            10.4,
            1.1 * std::f64::consts::PI,
            0.8 * std::f64::consts::PI,
        )
        .into(),
        &round_stroke(0.9),
        &solid(with_alpha(Color::WHITE, 0.4)),
    );
    c.stroke(
        &Line::new(polar(center, 2.5, angle(n)), polar(center, 11.2, angle(n))).into(),
        &round_stroke(2.4),
        &solid(Color::WHITE),
    );
}

// ---------------------------------------------------------------------------- Cassette

/// The orange, red and teal of the label stripes.
const STRIPES: [Color; 3] = [
    rgb(0xf0, 0x96, 0x2e),
    rgb(0xd4, 0x3f, 0x2b),
    rgb(0x1f, 0x6e, 0x72),
];
/// The brown of the tape.
const TAPE: Color = rgb(0x4a, 0x26, 0x17);

/// A cassette's paper label: cream with three stripes, smoked windows, reel-hub knobs.
fn cassette() -> Look {
    let ink = rgb(0x2a, 0x17, 0x10);
    let accent = rgb(0xb0, 0x2e, 0x1d);
    let cream = rgb(0xf2, 0xe7, 0xcd);
    let mut t = skin_base(
        cream,
        rgb(0xe6, 0xd6, 0xb4),
        ink,
        rgb(0x46, 0x2e, 0x22),
        rgb(0x24, 0x22, 0x25),
    );
    t.plate = cream;
    gear_tokens(&mut t);
    light_tokens(&mut t);
    t.lcd = rgb(0x2b, 0x26, 0x28);
    t.button = rgb(0x2c, 0x29, 0x2c);
    t.knob_track = rgb(0x2b, 0x26, 0x28);
    t.knob_top = rgb(0x4a, 0x45, 0x4a);
    t.knob_bottom = rgb(0x1c, 0x1a, 0x1d);
    let amber = rgb(0xff, 0xb4, 0x55);
    let mut style = PanelStyle {
        ears: Ears::Custom(shell_ear),
        surface: Surface::Custom(label_paper),
        picture: Some(tape_cassette),
        lettering: Lettering::Custom {
            caption: rgb(0x8a, 0x26, 0x16),
            name: label_name,
            section: label_section,
        },
        knobs: Knobs::Custom(hub_knob),
        windows: Windows::Custom(smoked_window),
        lcd_text: amber,
        lcd_muted: rgb(0xd8, 0xc4, 0xa0),
        button_text: cream,
        ..gear_style()
    };
    style.display.series[0] = amber;
    style.display.rule = rgb(0xd8, 0xc4, 0xa0).with_alpha(0.4);
    Look::new(t, accent, style)
}

/// The dark plastic of the shell, with moulded ribs.
fn shell_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r,
            [
                rgb(0x35, 0x31, 0x37),
                rgb(0x22, 0x1f, 0x24),
                rgb(0x2e, 0x2a, 0x30),
            ],
        ),
    );
    let mut ribs = BezPath::new();
    let mut y = r.y0 + r.height() * 0.36;
    while y < r.y0 + r.height() * 0.64 {
        ribs.move_to(pt(r.x0 + 3.0, y));
        ribs.line_to(pt(r.x1 - 3.0, y));
        y += 5.0;
    }
    c.stroke(
        &ribs.into(),
        &round_stroke(1.8),
        &solid(with_alpha(Color::WHITE, 0.14)),
    );
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.0,
        with_alpha(Color::BLACK, 0.6),
    );
}

/// Paper fibres, the three stripes along the foot, and the ruled lines one writes on.
fn label_paper(c: &mut DisplayList, _: &Theme, r: Rect) {
    let mut fibres = BezPath::new();
    for (i, at) in scatter(r, (r.area() / 700.0) as u32, 5)
        .into_iter()
        .enumerate()
    {
        fibres.move_to(at);
        fibres.line_to(at + Vec2::new(2.6, (i % 5) as f64 * 0.6 - 1.2));
    }
    c.stroke(
        &fibres.into(),
        &Stroke::new(0.5),
        &solid(with_alpha(TAPE, 0.16)),
    );
    if r.height() < 120.0 {
        return;
    }
    let mut ruled = BezPath::new();
    for k in 1..=3 {
        let y = r.y1 - 20.0 - f64::from(k) * 16.0;
        ruled.move_to(pt(r.x0 + 530.0, y));
        ruled.line_to(pt(r.x1 - 30.0, y));
    }
    c.stroke(
        &ruled.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(STRIPES[2], 0.45)),
    );
    for (i, ink) in STRIPES.into_iter().enumerate() {
        let y = r.y1 - 8.0 + i as f64 * 2.6;
        c.fill_with(Rect::new(r.x0 + 236.0, y, r.x1, y + 2.0), ink);
    }
}

/// The name written on the label, with a red shadow as if printed twice.
fn label_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.1, 1.1);
    under.color = STRIPES[0];
    c.text(&under);
    c.text(&run);
}

/// A title over a three-colour stripe.
fn label_section(c: &mut DisplayList, theme: &Theme, s: &Section) {
    c.text(
        &TextRun::new(
            s.label.as_str(),
            pt(s.rect.x0, s.rect.y0 + 7.5),
            theme.section_size + 0.5,
            theme.text,
        )
        .weight(700)
        .spacing(0.8),
    );
    for (i, ink) in STRIPES.into_iter().enumerate() {
        let y = s.rect.y0 + 9.2 + i as f64 * 1.5;
        c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.2, ink);
    }
}

/// A smoked window moulded into the shell.
fn smoked_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.6), 4.0),
        2.0,
        rgb(0x1a, 0x17, 0x1a),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.6), 4.6),
        1.0,
        with_alpha(TAPE, 0.45),
    );
}

/// A reel hub: a white wheel with six drive teeth, turning with the value, on wound tape.
fn hub_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke_with(
        Circle::new(center, 17.4),
        1.0,
        with_alpha(theme.text_muted, 0.45),
    );
    value_arc(c, center, 17.4, n, bipolar, 2.8, accent);
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.4), 14.0),
        with_alpha(Color::BLACK, 0.28),
    );
    c.fill_with(Circle::new(center, 14.0), TAPE);
    c.stroke_with(
        Circle::new(center, 12.6),
        0.7,
        with_alpha(Color::WHITE, 0.18),
    );
    c.fill_with(
        Circle::new(center, 10.8),
        vgrad(
            center.y - 10.8,
            center.y + 10.8,
            Color::WHITE,
            rgb(0xce, 0xc6, 0xb6),
        ),
    );
    c.fill_with(Circle::new(center, 6.2), rgb(0x2b, 0x26, 0x28));
    let turn = angle(n);
    let mut teeth = BezPath::new();
    for i in 0..6u32 {
        let a = turn + f64::from(i) * std::f64::consts::TAU / 6.0;
        teeth.move_to(polar(center, 3.6, a));
        teeth.line_to(polar(center, 6.4, a));
    }
    c.stroke(
        &teeth.into(),
        &Stroke::new(1.8),
        &solid(rgb(0xf4, 0xef, 0xe2)),
    );
    // The mark that reads the value.
    c.stroke(
        &Line::new(polar(center, 7.2, turn), polar(center, 13.6, turn)).into(),
        &round_stroke(2.6),
        &solid(STRIPES[1]),
    );
}

/// A cassette stood on end, its reels behind the window, and a loop of tape pulled out of it.
fn tape_cassette(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let h = (area.height() * 0.66).min(132.0);
    let body = Rect::new(cx - 37.0, area.y0 + 2.0, cx + 37.0, area.y0 + 2.0 + h);
    c.fill_with(
        RoundedRect::from_rect(body + Vec2::new(1.5, 3.5), 6.0),
        with_alpha(Color::BLACK, 0.3),
    );
    c.fill_with(
        RoundedRect::from_rect(body, 6.0),
        across(
            body,
            [
                rgb(0x45, 0x40, 0x47),
                rgb(0x2c, 0x29, 0x2f),
                rgb(0x1d, 0x1b, 0x20),
            ],
        ),
    );
    // The paper label on the shell, with its stripes running its length.
    let label = Rect::new(body.x0 + 6.0, body.y0 + 7.0, body.x1 - 12.0, body.y1 - 7.0);
    c.fill_with(RoundedRect::from_rect(label, 3.0), rgb(0xf6, 0xee, 0xda));
    for (i, ink) in STRIPES.into_iter().enumerate() {
        let x = label.x1 - 17.0 + i as f64 * 5.0;
        c.fill_with(Rect::new(x, label.y0, x + 4.0, label.y1), ink);
    }
    // The window and the two reels: one full, one nearly empty.
    let mid = label.x0 + 20.0;
    let win = Rect::new(
        mid - 15.0,
        body.center().y - 39.0,
        mid + 15.0,
        body.center().y + 39.0,
    );
    c.fill_with(RoundedRect::from_rect(win, 14.0), rgb(0x1a, 0x16, 0x19));
    c.push_clip(&RoundedRect::from_rect(win, 14.0).into());
    for (y, full) in [(win.y0 + 17.0, 22.0), (win.y1 - 17.0, 13.0)] {
        let hub = pt(mid, y);
        c.fill_with(Circle::new(hub, full), TAPE);
        c.stroke_with(
            Circle::new(hub, full - 2.5),
            0.7,
            with_alpha(Color::WHITE, 0.2),
        );
        c.fill_with(Circle::new(hub, 8.5), rgb(0xee, 0xe8, 0xda));
        c.fill_with(Circle::new(hub, 4.6), rgb(0x1a, 0x16, 0x19));
        let mut teeth = BezPath::new();
        for i in 0..6u32 {
            let a = f64::from(i) * std::f64::consts::TAU / 6.0 + y;
            teeth.move_to(polar(hub, 2.6, a));
            teeth.line_to(polar(hub, 4.8, a));
        }
        c.stroke(
            &teeth.into(),
            &Stroke::new(1.6),
            &solid(rgb(0xee, 0xe8, 0xda)),
        );
    }
    c.pop_clip();
    c.stroke_with(
        RoundedRect::from_rect(win, 14.0),
        1.2,
        with_alpha(Color::BLACK, 0.5),
    );
    // The tape head openings on the edge of the shell.
    let mut holes = BezPath::new();
    for (i, y) in [-34.0, -12.0, 12.0, 34.0].into_iter().enumerate() {
        let r = if i % 3 == 0 { 2.6 } else { 1.8 };
        holes.extend(vello::kurbo::Shape::path_elements(
            &Circle::new(pt(body.x1 - 6.0, body.center().y + y * h / 132.0), r),
            0.1,
        ));
    }
    c.fill(&holes.into(), &solid(rgb(0xb9, 0xb3, 0xa6)));
    // The loose tape, looping down from the shell.
    let drop = area.y1 - body.y1;
    if drop > 20.0 {
        let at = |x: f64, f: f64| pt(cx + x, body.y1 + drop * f);
        let mut ribbon = BezPath::new();
        ribbon.move_to(at(14.0, 0.0));
        ribbon.curve_to(at(14.0, 0.35), at(-42.0, 0.2), at(-28.0, 0.55));
        ribbon.curve_to(at(-12.0, 0.95), at(40.0, 0.5), at(24.0, 0.36));
        ribbon.curve_to(at(6.0, 0.2), at(-6.0, 0.75), at(12.0, 0.96));
        c.stroke(&ribbon.clone().into(), &round_stroke(4.0), &solid(TAPE));
        c.stroke(
            &ribbon.into(),
            &round_stroke(0.8),
            &solid(with_alpha(Color::WHITE, 0.3)),
        );
    }
}

// ---------------------------------------------------------------------------- Vinyl

/// The red of the record's label.
const LABEL_RED: Color = rgb(0xd8, 0x3a, 0x2e);

/// Black wax with its grooves, a paper label, a tone arm and brushed aluminium.
fn vinyl() -> Look {
    let text = rgb(0xf4, 0xf1, 0xea);
    let accent = rgb(0xf2, 0x60, 0x48);
    let mut t = skin_base(
        rgb(0x1b, 0x1a, 0x1c),
        rgb(0x07, 0x07, 0x08),
        text,
        rgb(0xc4, 0xc0, 0xb8),
        rgb(0xa8, 0xaa, 0xae),
    );
    t.plate = rgb(0x1b, 0x1a, 0x1c);
    gear_tokens(&mut t);
    t.lcd = rgb(0xe9, 0xe1, 0xcc);
    t.button = rgb(0xc9, 0xcb, 0xcf);
    t.knob_top = rgb(0xe4, 0xe6, 0xe8);
    t.knob_bottom = rgb(0x84, 0x87, 0x8d);
    t.knob_track = rgb(0x00, 0x00, 0x00);
    t.led_off = rgb(0x8a, 0x3a, 0x33);
    let ink = rgb(0x22, 0x12, 0x0e);
    let brown = rgb(0x70, 0x22, 0x16);
    let mut style = PanelStyle {
        ears: Ears::Custom(strobe_ear),
        surface: Surface::Custom(grooves),
        picture: Some(turntable),
        lettering: Lettering::Custom {
            caption: accent,
            name: record_name,
            section: groove_section,
        },
        knobs: Knobs::Custom(platter_knob),
        windows: Windows::Outline(LABEL_RED),
        lcd_text: ink,
        lcd_muted: brown,
        button_text: rgb(0x17, 0x16, 0x18),
        ..gear_style()
    };
    style.display.series = [
        brown,
        rgb(0x0e, 0x35, 0x4c),
        rgb(0x1c, 0x45, 0x14),
        rgb(0x33, 0x1b, 0x4a),
        rgb(0x52, 0x14, 0x22),
        rgb(0x3c, 0x30, 0x00),
    ];
    style.display.rule = brown.with_alpha(0.4);
    Look::new(t, accent, style)
}

/// The aluminium rim of the platter, with its strobe dots.
fn strobe_ear(c: &mut DisplayList, _: &Theme, r: Rect, left: bool) {
    c.fill_with(
        r,
        across(
            r,
            [
                rgb(0x6f, 0x72, 0x78),
                rgb(0xd8, 0xda, 0xde),
                rgb(0x66, 0x69, 0x6f),
            ],
        ),
    );
    let x = if left { r.x1 - 3.5 } else { r.x0 + 3.5 };
    let mut dots = BezPath::new();
    let mut y = r.y0 + 4.0;
    while y < r.y1 - 2.0 {
        dots.move_to(pt(x - 0.8, y));
        dots.line_to(pt(x + 0.8, y));
        y += 7.0;
    }
    c.stroke(
        &dots.into(),
        &round_stroke(2.8),
        &solid(rgb(0x18, 0x18, 0x1a)),
    );
}

/// The grooves of a very large record running under the controls, and the light across them.
fn grooves(c: &mut DisplayList, _: &Theme, r: Rect) {
    let hub = pt(r.x1 - 60.0, r.y1 + 60.0);
    let mut rings = BezPath::new();
    let far = (r.width() * 0.95).min(720.0);
    let mut radius = 80.0;
    while radius < far {
        rings.extend(arc_path(hub, radius, std::f64::consts::PI * 0.95, 1.9));
        radius += 7.0;
    }
    c.stroke(
        &rings.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(Color::WHITE, 0.055)),
    );
    // The two wedges of glare a record throws.
    for (a, sweep, alpha) in [(3.72, 0.13, 0.022), (4.0, 0.05, 0.016)] {
        let mut wedge = BezPath::new();
        wedge.move_to(hub);
        wedge.line_to(polar(hub, far, a));
        wedge.line_to(polar(hub, far, a + sweep));
        wedge.close_path();
        c.fill(&wedge.into(), &solid(with_alpha(Color::WHITE, alpha)));
    }
}

/// The name in cream with a red offset.
fn record_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(1.4, 1.4);
    under.color = LABEL_RED;
    c.text(&under);
    c.text(&run);
}

/// A title on a pair of grooves, with a small red label at the start of the rule.
fn groove_section(c: &mut DisplayList, theme: &Theme, s: &Section) {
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
    let y = s.rect.y0 + 10.5;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
        1.0,
        with_alpha(Color::WHITE, 0.28),
    );
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x0 + 14.0, y)),
        2.2,
        LABEL_RED,
    );
}

/// A small aluminium platter turned by its value: a knurled rim, a red dot at the centre.
fn platter_knob(
    c: &mut DisplayList,
    theme: &Theme,
    center: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    c.stroke_with(
        Circle::new(center, 17.0),
        1.0,
        with_alpha(Color::WHITE, 0.2),
    );
    value_arc(c, center, 17.0, n, bipolar, 2.6, accent);
    c.fill_with(
        Circle::new(center + Vec2::new(1.0, 2.6), 13.4),
        with_alpha(Color::BLACK, 0.6),
    );
    c.fill_with(
        Circle::new(center, 13.4),
        vgrad(
            center.y - 13.4,
            center.y + 13.4,
            theme.knob_top,
            theme.knob_bottom,
        ),
    );
    let mut knurl = BezPath::new();
    for i in 0..24u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 24.0;
        knurl.move_to(polar(center, 11.6, a));
        knurl.line_to(polar(center, 13.2, a));
    }
    c.stroke(
        &knurl.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.45)),
    );
    c.fill_with(Circle::new(center, 9.6), rgb(0x12, 0x11, 0x13));
    c.stroke_with(
        Circle::new(center, 7.6),
        0.6,
        with_alpha(Color::WHITE, 0.25),
    );
    c.stroke_with(Circle::new(center, 5.6), 0.6, with_alpha(Color::WHITE, 0.2));
    c.fill_with(Circle::new(center, 3.2), LABEL_RED);
    c.stroke(
        &Line::new(polar(center, 3.0, angle(n)), polar(center, 9.4, angle(n))).into(),
        &round_stroke(2.2),
        &solid(Color::WHITE),
    );
}

/// A record on its platter with the tone arm resting on the outer groove.
fn turntable(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cx = area.center().x;
    let radius = (area.width() * 0.5 - 1.0).min(area.height() * 0.34);
    let hub = pt(cx, area.y0 + area.height() * 0.52);
    c.fill_with(
        Circle::new(hub + Vec2::new(1.5, 4.0), radius),
        with_alpha(Color::BLACK, 0.7),
    );
    c.fill_with(Circle::new(hub, radius), rgb(0x1c, 0x1b, 0x1f));
    c.stroke_with(Circle::new(hub, radius - 0.6), 1.2, rgb(0x6a, 0x69, 0x70));
    let mut rings = BezPath::new();
    let mut r = 17.0;
    while r < radius - 2.0 {
        rings.extend(vello::kurbo::Shape::path_elements(
            &Circle::new(hub, r),
            0.1,
        ));
        r += 2.4;
    }
    c.stroke(
        &rings.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(Color::WHITE, 0.14)),
    );
    // Glare from the upper left and its answer below right.
    for (a, alpha) in [(3.75, 0.2), (0.6, 0.11)] {
        let mut wedge = BezPath::new();
        wedge.move_to(hub);
        wedge.line_to(polar(hub, radius - 1.5, a));
        wedge.line_to(polar(hub, radius - 1.5, a + 0.25));
        wedge.line_to(polar(hub, radius - 1.5, a + 0.5));
        wedge.close_path();
        c.fill(&wedge.into(), &solid(with_alpha(Color::WHITE, alpha)));
    }
    c.fill_with(
        Circle::new(hub, 14.5),
        vgrad(
            hub.y - 14.5,
            hub.y + 14.5,
            rgb(0xee, 0x55, 0x3c),
            rgb(0xa8, 0x22, 0x1e),
        ),
    );
    c.fill(
        &contour(hub, 10.0, 0.02, 3).into(),
        &solid(rgb(0xf0, 0xe4, 0xc8)),
    );
    c.fill_with(Circle::new(hub, 7.0), rgb(0xc4, 0x32, 0x27));
    c.fill_with(Circle::new(hub, 2.0), rgb(0xd8, 0xda, 0xde));
    // The tone arm: pivot above, a straight tube, a bent head on the record.
    let pivot = pt(area.x1 - 17.0, area.y0 + 20.0);
    c.fill_with(
        Circle::new(pivot + Vec2::new(1.0, 3.0), 13.0),
        with_alpha(Color::BLACK, 0.6),
    );
    c.fill_with(
        Circle::new(pivot, 13.0),
        vgrad(
            pivot.y - 13.0,
            pivot.y + 13.0,
            rgb(0xd6, 0xd8, 0xdc),
            rgb(0x55, 0x58, 0x5e),
        ),
    );
    c.fill_with(Circle::new(pivot, 7.0), rgb(0x2a, 0x2a, 0x2e));
    let elbow = pt(area.x1 - 9.0, hub.y - radius * 0.55);
    let head = hub + Vec2::new(radius * 0.52, radius * 0.56);
    let mut arm = BezPath::new();
    arm.move_to(pivot + Vec2::new(-1.0, -14.0));
    arm.line_to(pivot);
    arm.line_to(elbow);
    arm.quad_to(pt(elbow.x + 1.0, hub.y + 2.0), head);
    c.stroke(
        &(vello::kurbo::Affine::translate((2.0, 4.0)) * arm.clone()).into(),
        &round_stroke(3.6),
        &solid(with_alpha(Color::BLACK, 0.55)),
    );
    c.stroke(
        &arm.clone().into(),
        &round_stroke(3.6),
        &solid(rgb(0xb4, 0xb7, 0xbd)),
    );
    c.stroke(&arm.into(), &round_stroke(1.1), &solid(Color::WHITE));
    c.stroke(
        &Line::new(head + Vec2::new(2.0, -2.5), head + Vec2::new(-7.0, 7.0)).into(),
        &Stroke::new(8.0),
        &solid(rgb(0xd8, 0xda, 0xde)),
    );
    c.fill_with(Circle::new(head + Vec2::new(-4.0, 4.0), 2.0), LABEL_RED);
}
