//! The skins of the Six-Op FM: Hardware, Constellation and Cockpit.

use crate::autolayout::Section;
use crate::canvas::{Canvas, CanvasExt, TextRun, pt};
use crate::display_list::DisplayList;
use crate::paint::{
    KNOB_START, KNOB_SWEEP, arc_path, fader_travel, round_stroke, solid, vgrad, with_alpha,
};
use crate::skin::{
    Ears, Knobs, Lettering, Look, PanelStyle, SkinId, Surface, Windows, rgb, skin_base,
};
use crate::skin_paint::scatter;
use crate::theme::Theme;
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke, Vec2};
use vello::peniko::{Brush, Color, Gradient};

/// The device type.
pub(crate) const TYPE: &str = "atomik.fm6-synth";

/// The look of `skin`; `None` for a skin this instrument does not have.
pub(crate) fn look(skin: SkinId) -> Option<Look> {
    match skin {
        SkinId::Hardware => Some(hardware()),
        SkinId::Constellation => Some(constellation()),
        SkinId::Cockpit => Some(cockpit()),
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

/// The name as it is.
fn plain_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    c.text(&run);
}

/// A horizontal gradient across `r`.
fn across<const N: usize>(r: Rect, stops: [Color; N]) -> Brush {
    Brush::Gradient(Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0)).with_stops(stops))
}

/// Adds a four-pointed star of radius `r` to `path`.
fn spark(path: &mut BezPath, at: Point, r: f64) {
    let waist = r * 0.22;
    path.move_to(at + Vec2::new(0.0, -r));
    for (x, y) in [
        (waist, -waist),
        (r, 0.0),
        (waist, waist),
        (0.0, r),
        (-waist, waist),
        (-r, 0.0),
        (-waist, -waist),
    ] {
        path.line_to(at + Vec2::new(x, y));
    }
    path.close_path();
}

// ---- Hardware ----

/// The colours of the six operators: keys, rules and envelope curves.
const OPERATORS: [Color; 6] = [
    rgb(0xff, 0x8a, 0x80),
    rgb(0xff, 0xae, 0x55),
    rgb(0xf4, 0xdc, 0x58),
    rgb(0x86, 0xd8, 0x7c),
    rgb(0x6c, 0xc8, 0xff),
    rgb(0xcc, 0xa6, 0xff),
];

/// Slate grey with six coloured operator keys and the same six colours through the panel.
fn hardware() -> Look {
    let top = rgb(0x46, 0x50, 0x5b);
    let mut t = skin_base(
        top,
        rgb(0x35, 0x3d, 0x47),
        rgb(0xf6, 0xf8, 0xfa),
        rgb(0xde, 0xe4, 0xea),
        rgb(0x22, 0x27, 0x2d),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    // Pale enough to read on the slate.
    t.warning = rgb(0xff, 0xc8, 0x72);
    t.knob_top = rgb(0x8c, 0x96, 0xa2);
    t.knob_bottom = rgb(0x52, 0x5b, 0x66);
    t.knob_track = rgb(0x1a, 0x1e, 0x23);
    t.lcd = rgb(0x12, 0x16, 0x1b);
    t.button = rgb(0x22, 0x28, 0x30);
    t.led_off = rgb(0x58, 0x46, 0x46);
    let mut style = PanelStyle {
        ears: Ears::Metal,
        surface: Surface::Custom(slate_grooves),
        picture: Some(operator_keys),
        lettering: Lettering::Custom {
            caption: rgb(0xf4, 0xdc, 0x58),
            name: plain_name,
            section: keyed_title,
        },
        knobs: Knobs::Custom(slate_knob),
        lcd_text: rgb(0xe8, 0xf2, 0xfc),
        lcd_muted: rgb(0x9a, 0xac, 0xbe),
        button_text: rgb(0xf2, 0xf5, 0xf8),
        ..crate::skin::gear_style()
    };
    style.display.series = OPERATORS;
    style.display.rule = rgb(0x9a, 0xac, 0xbe).with_alpha(0.4);
    Look::new(t, rgb(0x8a, 0xd4, 0xff), style)
}

/// Pressed grooves in the slate, along the top and the foot.
fn slate_grooves(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut dark, mut light) = (BezPath::new(), BezPath::new());
    for y in [r.y0 + 3.0, r.y1 - 6.0] {
        dark.move_to(pt(r.x0, y));
        dark.line_to(pt(r.x1, y));
        light.move_to(pt(r.x0, y + 1.0));
        light.line_to(pt(r.x1, y + 1.0));
    }
    c.stroke(
        &dark.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::BLACK, 0.45)),
    );
    c.stroke(
        &light.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(Color::WHITE, 0.18)),
    );
}

/// A title of an operator or of its envelope takes the operator's colour in its rule and a key
/// cap at the end; the others a plain pale rule.
fn keyed_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, t.text);
    let y = s.rect.y0 + 10.0;
    let operator = s
        .label
        .rsplit(' ')
        .next()
        .and_then(|n| n.parse::<usize>().ok())
        .and_then(|n| OPERATORS.get(n.wrapping_sub(1)));
    match operator {
        Some(&ink) => {
            c.stroke_with(Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)), 1.6, ink);
            c.fill_with(
                RoundedRect::new(s.rect.x1 - 16.0, y - 7.5, s.rect.x1, y - 2.0, 1.5),
                ink,
            );
        }
        None => c.stroke_with(
            Line::new(pt(s.rect.x0, y), pt(s.rect.x1, y)),
            1.0,
            with_alpha(t.text_muted, 0.6),
        ),
    }
}

/// A soft grey encoder with a dished top, its value an arc in a black groove.
fn slate_knob(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    c.stroke(
        &arc_path(at, 16.2, KNOB_START, KNOB_SWEEP).into(),
        &round_stroke(3.6),
        &solid(t.knob_track),
    );
    if let Some(arc) = value_arc(at, 16.2, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.0), &solid(accent));
    }
    c.fill_with(
        Circle::new(at + Vec2::new(1.0, 2.4), 12.6),
        with_alpha(Color::BLACK, 0.35),
    );
    c.fill_with(
        Circle::new(at, 12.4),
        vgrad(at.y - 12.4, at.y + 12.4, t.knob_top, t.knob_bottom),
    );
    c.fill_with(
        Circle::new(at, 8.4),
        vgrad(at.y - 8.4, at.y + 8.4, t.knob_bottom, t.knob_top),
    );
    c.stroke(
        &Line::new(on(at, 4.0, n), on(at, 11.4, n)).into(),
        &round_stroke(2.6),
        &solid(Color::WHITE),
    );
}

/// The six operator keys in a column, each counted by its dots and patched into the next.
fn operator_keys(c: &mut DisplayList, _: &Theme, area: Rect) {
    let cell = (area.height() / 6.0).min(86.0);
    let height = (cell * 0.66).min(52.0);
    let cx = area.center().x;
    let well = Rect::new(cx - 27.0, area.y0, cx + 27.0, area.y0 + cell * 6.0);
    c.fill_with(RoundedRect::from_rect(well, 6.0), rgb(0x23, 0x29, 0x31));
    c.fill_with(
        Rect::new(
            cx - 1.5,
            area.y0 + cell * 0.5,
            cx + 1.5,
            area.y0 + cell * 5.5,
        ),
        rgb(0x8c, 0x96, 0xa2),
    );
    for (i, &ink) in OPERATORS.iter().enumerate() {
        let mid = area.y0 + cell * (i as f64 + 0.5);
        let key = Rect::new(cx - 21.0, mid - height / 2.0, cx + 21.0, mid + height / 2.0);
        c.fill_with(
            RoundedRect::from_rect(key + Vec2::new(1.0, 3.0), 4.0),
            with_alpha(Color::BLACK, 0.5),
        );
        c.fill_with(RoundedRect::from_rect(key, 4.0), ink);
        c.fill_with(
            Rect::new(key.x0 + 3.0, key.y0 + 2.0, key.x1 - 3.0, key.y0 + 4.0),
            with_alpha(Color::WHITE, 0.55),
        );
        let mut dots = BezPath::new();
        for d in 0..=i {
            // Two rows of three, as on a die.
            let (col, row) = (d % 3, d / 3);
            let in_row = if row == 0 { (i + 1).min(3) } else { i - 2 };
            let x = cx + (col as f64 - (in_row as f64 - 1.0) / 2.0) * 8.0;
            let y = mid + (row as f64 - (i / 3) as f64 / 2.0) * 8.0;
            dots.extend(Circle::new(pt(x, y), 2.4).path_elements(0.1));
        }
        c.fill_with(dots, rgb(0x14, 0x18, 0x1e));
    }
    let foot = area.y0 + cell * 6.0;
    if area.y1 - foot > 30.0 {
        let mut bars = BezPath::new();
        let mut y = foot + 14.0;
        while y < area.y1 - 6.0 {
            bars.move_to(pt(cx - 22.0, y));
            bars.line_to(pt(cx + 22.0, y));
            y += 6.0;
        }
        c.stroke(
            &bars.into(),
            &round_stroke(2.0),
            &solid(rgb(0x23, 0x29, 0x31)),
        );
    }
}

// ---- Constellation ----

/// The gold of the chart's lines and lettering.
const GOLD: Color = rgb(0xe8, 0xc6, 0x72);
/// Starlight.
const IVORY: Color = rgb(0xf6, 0xf0, 0xda);

/// An indigo night with six linked stars, a brass astrolabe for knobs and star-chart lines.
fn constellation() -> Look {
    let top = rgb(0x15, 0x1f, 0x48);
    let mut t = skin_base(
        top,
        rgb(0x07, 0x0a, 0x1c),
        IVORY,
        rgb(0xc4, 0xd0, 0xee),
        rgb(0x0a, 0x0d, 0x20),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = GOLD.with_alpha(0.6);
    t.screw_light = rgb(0xe8, 0xd0, 0x94);
    t.screw_dark = rgb(0x6c, 0x54, 0x24);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 30);
    t.knob_top = rgb(0x24, 0x30, 0x66);
    t.knob_bottom = rgb(0x0a, 0x0f, 0x28);
    t.knob_track = rgb(0x3a, 0x44, 0x78);
    t.lcd = rgb(0x04, 0x06, 0x12);
    t.button = rgb(0x1a, 0x22, 0x4c);
    t.led_off = rgb(0x46, 0x40, 0x5c);
    let mut style = PanelStyle {
        ears: Ears::Custom(brass_limb),
        surface: Surface::Custom(star_field),
        picture: Some(six_stars),
        lettering: Lettering::Custom {
            caption: GOLD,
            name: star_name,
            section: chart_title,
        },
        knobs: Knobs::Custom(astrolabe),
        windows: Windows::Custom(chart_window),
        lcd_text: IVORY,
        lcd_muted: rgb(0x93, 0xa4, 0xd0),
        button_text: IVORY,
        ..crate::skin::gear_style()
    };
    style.display.series = [
        rgb(0x9c, 0xc4, 0xff),
        rgb(0xf6, 0xf0, 0xda),
        rgb(0xff, 0xd8, 0x6c),
        rgb(0xff, 0xa8, 0x66),
        rgb(0xff, 0x8c, 0xa8),
        rgb(0xbc, 0xac, 0xff),
    ];
    style.display.rule = GOLD.with_alpha(0.35);
    Look::new(t, GOLD, style)
}

/// The graduated brass limb of a star chart.
fn brass_limb(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let x = if left { r.x1 } else { r.x0 };
    let inward = if left { -1.0 } else { 1.0 };
    let mut marks = BezPath::new();
    let mut y = r.y0 + 4.0;
    let mut i = 0u32;
    while y < r.y1 {
        let long = if i.is_multiple_of(5) { 6.0 } else { 3.0 };
        marks.move_to(pt(x, y));
        marks.line_to(pt(x + inward * long, y));
        y += 5.0;
        i += 1;
    }
    c.stroke(
        &marks.into(),
        &Stroke::new(0.7),
        &solid(with_alpha(GOLD, 0.75)),
    );
    c.stroke_with(Line::new(pt(x, r.y0), pt(x, r.y1)), 1.4, GOLD);
}

/// A thin scatter of stars and two circles of the chart, all very faint.
fn star_field(c: &mut DisplayList, _: &Theme, r: Rect) {
    let (mut small, mut bright) = (BezPath::new(), BezPath::new());
    let count = (r.area() / 2600.0) as u32;
    for (i, at) in scatter(r, count, 41).into_iter().enumerate() {
        if i % 17 == 0 {
            spark(&mut bright, at, 3.0);
        } else {
            small.move_to(at);
            small.line_to(at + Vec2::new(0.9, 0.0));
        }
    }
    c.stroke(
        &small.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(IVORY, 0.3)),
    );
    c.fill_with(bright, with_alpha(IVORY, 0.25));
    c.push_clip(&r.into());
    let pole = pt(r.x0 + r.width() * 0.72, r.y0 + r.height() * 0.1);
    for k in [0.28, 0.52] {
        c.stroke_with(
            Circle::new(pole, r.width() * k),
            0.6,
            with_alpha(GOLD, 0.11),
        );
    }
    c.pop_clip();
}

/// The name in ivory over a soft indigo echo.
fn star_name(c: &mut DisplayList, _: &Theme, run: TextRun) {
    let mut under = run.clone();
    under.pos += Vec2::new(0.0, 1.4);
    under.color = rgb(0x4a, 0x5c, 0xb8);
    c.text(&under);
    c.text(&run);
}

/// A gold title over a hairline that ends in a star.
fn chart_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, GOLD);
    let y = s.rect.y0 + 10.0;
    c.stroke_with(
        Line::new(pt(s.rect.x0, y), pt(s.rect.x1 - 8.0, y)),
        0.8,
        across(s.rect, [GOLD, with_alpha(GOLD, 0.3)]),
    );
    let mut star = BezPath::new();
    spark(&mut star, pt(s.rect.x1 - 4.0, y), 4.0);
    c.fill_with(star, IVORY);
}

/// A dark dial in a brass ring, its scale dotted like a chart, a star at the pointer's end.
fn astrolabe(c: &mut DisplayList, t: &Theme, at: Point, n: f64, bipolar: bool, accent: Color) {
    let mut dots = BezPath::new();
    for i in 0..=8u32 {
        let p = on(at, 17.6, f64::from(i) / 8.0);
        dots.extend(Circle::new(p, 0.9).path_elements(0.1));
    }
    c.fill_with(dots, with_alpha(IVORY, 0.55));
    if let Some(arc) = value_arc(at, 15.0, n, bipolar) {
        c.stroke(&arc.into(), &round_stroke(2.6), &solid(accent));
    }
    c.fill_with(
        Circle::new(at, 12.4),
        vgrad(at.y - 12.4, at.y + 12.4, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(
        Circle::new(at, 12.4),
        1.1,
        vgrad(
            at.y - 12.4,
            at.y + 12.4,
            rgb(0xa8, 0x90, 0x5c),
            rgb(0x4c, 0x3c, 0x20),
        ),
    );
    c.stroke_with(Circle::new(at, 8.6), 0.6, with_alpha(GOLD, 0.5));
    c.stroke(
        &Line::new(at, on(at, 8.0, n)).into(),
        &round_stroke(1.4),
        &solid(IVORY),
    );
    let mut star = BezPath::new();
    spark(&mut star, on(at, 8.2, n), 4.4);
    c.fill_with(star, IVORY);
}

/// A double gold line with a star at two corners.
fn chart_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(RoundedRect::from_rect(r, 2.0), 1.0, GOLD);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(2.0), 3.0),
        0.5,
        with_alpha(GOLD, 0.6),
    );
    let mut stars = BezPath::new();
    spark(&mut stars, pt(r.x0, r.y0), 3.4);
    spark(&mut stars, pt(r.x1, r.y1), 3.4);
    c.fill_with(stars, IVORY);
}

/// Six bright stars linked into one figure, over a milky band and the arcs of a chart.
fn six_stars(c: &mut DisplayList, _: &Theme, area: Rect) {
    let (w, h) = (area.width(), area.height());
    let at = |fx: f64, fy: f64| pt(area.x0 + fx * w, area.y0 + fy * h);
    // The milky way, a slanted haze of three widths.
    for (wide, alpha) in [(0.9, 0.05), (0.55, 0.06), (0.25, 0.08)] {
        let half = w * wide / 2.0;
        let mut band = BezPath::new();
        band.move_to(at(0.9, 0.0) + Vec2::new(-half, 0.0));
        band.curve_to(
            at(0.2, 0.3) + Vec2::new(-half, 0.0),
            at(0.9, 0.6) + Vec2::new(-half, 0.0),
            at(0.2, 1.0) + Vec2::new(-half, 0.0),
        );
        band.line_to(at(0.2, 1.0) + Vec2::new(half, 0.0));
        band.curve_to(
            at(0.9, 0.6) + Vec2::new(half, 0.0),
            at(0.2, 0.3) + Vec2::new(half, 0.0),
            at(0.9, 0.0) + Vec2::new(half, 0.0),
        );
        band.close_path();
        let haze = rgb(0x8c, 0xa4, 0xf0);
        c.fill_with(
            band,
            Brush::Gradient(
                Gradient::new_linear(pt(0.0, area.y0), pt(0.0, area.y1)).with_stops([
                    haze.with_alpha(0.0),
                    haze.with_alpha(alpha),
                    haze.with_alpha(alpha),
                    haze.with_alpha(0.0),
                ]),
            ),
        );
    }
    let mut dust = BezPath::new();
    for p in scatter(area, (h / 7.0) as u32, 12) {
        dust.move_to(p);
        dust.line_to(p + Vec2::new(0.8, 0.0));
    }
    c.stroke(
        &dust.into(),
        &Stroke::new(0.9),
        &solid(with_alpha(IVORY, 0.55)),
    );
    // Declination arcs about a pole under the column.
    let pole = at(0.5, 1.08);
    for k in [0.25, 0.5, 0.75, 1.0] {
        c.stroke_with(Circle::new(pole, h * k), 0.6, with_alpha(GOLD, 0.25));
    }
    let stars = [
        (at(0.66, 0.08), 8.0),
        (at(0.26, 0.23), 6.0),
        (at(0.6, 0.4), 9.5),
        (at(0.22, 0.56), 6.5),
        (at(0.74, 0.71), 7.5),
        (at(0.36, 0.89), 10.0),
    ];
    let mut links = BezPath::new();
    links.move_to(stars[0].0);
    for &(p, _) in &stars[1..] {
        links.line_to(p);
    }
    links.move_to(stars[2].0);
    links.line_to(stars[4].0);
    c.stroke(
        &links.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(GOLD, 0.85)),
    );
    let colors = [
        rgb(0x9c, 0xc4, 0xff),
        IVORY,
        rgb(0xff, 0xd8, 0x6c),
        rgb(0xff, 0xa8, 0x66),
        rgb(0xff, 0x8c, 0xa8),
        rgb(0xbc, 0xac, 0xff),
    ];
    for (&(p, r), ink) in stars.iter().zip(colors) {
        c.fill_with(Circle::new(p, r * 1.5), with_alpha(ink, 0.12));
        c.fill_with(Circle::new(p, r * 0.85), with_alpha(ink, 0.2));
        let mut star = BezPath::new();
        spark(&mut star, p, r * 1.35);
        c.fill_with(star, ink);
        c.fill_with(Circle::new(p, r * 0.28), Color::WHITE);
    }
    c.stroke_with(Circle::new(stars[2].0, 15.0), 0.7, GOLD);
    c.stroke_with(Circle::new(stars[5].0, 15.0), 0.7, GOLD);
}

// ---- Cockpit ----

/// The white of the panel's markings.
const WHITE: Color = rgb(0xee, 0xee, 0xe6);
/// The amber of its cautions.
const AMBER: Color = rgb(0xff, 0xb0, 0x1c);

/// A matte black aviation panel: white and amber markings, flight instruments down the side.
fn cockpit() -> Look {
    let top = rgb(0x1f, 0x20, 0x20);
    let mut t = skin_base(
        top,
        rgb(0x13, 0x14, 0x14),
        WHITE,
        rgb(0xd2, 0xd3, 0xcc),
        rgb(0x0c, 0x0c, 0x0c),
    );
    t.plate = top;
    crate::skin::gear_tokens(&mut t);
    t.section_line = WHITE.with_alpha(0.7);
    t.screw_light = rgb(0x8c, 0x8e, 0x8c);
    t.screw_dark = rgb(0x2e, 0x30, 0x30);
    t.bevel_light = Color::from_rgba8(255, 255, 255, 34);
    t.knob_top = rgb(0x46, 0x48, 0x49);
    t.knob_bottom = rgb(0x06, 0x07, 0x07);
    t.knob_track = rgb(0x05, 0x05, 0x05);
    t.lcd = rgb(0x05, 0x06, 0x05);
    t.button = rgb(0x0b, 0x0b, 0x0a);
    t.led_off = rgb(0x5a, 0x40, 0x10);
    let mut style = PanelStyle {
        ears: Ears::Custom(rail),
        surface: Surface::Custom(panel_plates),
        picture: Some(flight_instruments),
        lettering: Lettering::Custom {
            caption: AMBER,
            name: plain_name,
            section: bracket_title,
        },
        knobs: Knobs::Custom(instrument_knob),
        fader: Some(throttle),
        button: Some(annunciator),
        windows: Windows::Custom(gauge_window),
        lcd_text: AMBER,
        lcd_muted: rgb(0xb8, 0xba, 0xb0),
        button_text: AMBER,
        ..crate::skin::gear_style()
    };
    style.display.series = [
        AMBER,
        rgb(0xc4, 0xc8, 0xbc),
        rgb(0x5c, 0xe8, 0x70),
        rgb(0x58, 0xd4, 0xf0),
        rgb(0xf4, 0x80, 0xe4),
        rgb(0xff, 0x7a, 0x60),
    ];
    style.display.rule = WHITE.with_alpha(0.3);
    Look::new(t, AMBER, style)
}

/// A black mounting rail with two milled grooves.
fn rail(c: &mut DisplayList, t: &Theme, r: Rect, left: bool) {
    c.fill_with(r, t.ear);
    let mut grooves = BezPath::new();
    for x in [r.x0 + 2.5, r.x1 - 2.5] {
        grooves.move_to(pt(x, r.y0));
        grooves.line_to(pt(x, r.y1));
    }
    c.stroke(
        &grooves.into(),
        &Stroke::new(1.0),
        &solid(rgb(0x30, 0x32, 0x31)),
    );
    let x = if left { r.x1 - 0.5 } else { r.x0 + 0.5 };
    c.stroke_with(
        Line::new(pt(x, r.y0), pt(x, r.y1)),
        1.0,
        with_alpha(AMBER, 0.5),
    );
}

/// The joints between the plates of the panel.
fn panel_plates(c: &mut DisplayList, _: &Theme, r: Rect) {
    let edge = r.inset(-2.5);
    c.stroke_with(
        RoundedRect::from_rect(edge, 6.0),
        1.0,
        with_alpha(Color::WHITE, 0.16),
    );
    let mut dots = BezPath::new();
    for x in [edge.x0 + 6.0, edge.x1 - 6.0] {
        for y in [edge.y0 + 6.0, edge.y1 - 6.0] {
            dots.extend(Circle::new(pt(x, y), 1.6).path_elements(0.1));
        }
    }
    c.fill_with(dots, rgb(0x70, 0x72, 0x70));
}

/// A white title under an open bracket, as a group of switches is marked.
fn bracket_title(c: &mut DisplayList, t: &Theme, s: &Section) {
    title(c, t, s, WHITE);
    let y = s.rect.y0 + 10.0;
    let mut p = BezPath::new();
    p.move_to(pt(s.rect.x0 + 0.5, y + 3.5));
    p.line_to(pt(s.rect.x0 + 0.5, y));
    p.line_to(pt(s.rect.x1 - 0.5, y));
    p.line_to(pt(s.rect.x1 - 0.5, y + 3.5));
    c.stroke(
        &p.into(),
        &Stroke::new(1.0),
        &solid(with_alpha(WHITE, 0.75)),
    );
    c.fill_with(
        Rect::new(s.rect.x0, y - 1.0, s.rect.x0 + 18.0, y + 1.0),
        AMBER,
    );
}

/// A knurled black knob with a white index bar on a graduated dial.
fn instrument_knob(
    c: &mut DisplayList,
    t: &Theme,
    at: Point,
    n: f64,
    bipolar: bool,
    accent: Color,
) {
    let mut ticks = BezPath::new();
    for i in 0..=20u32 {
        let f = f64::from(i) / 20.0;
        ticks.move_to(on(at, if i % 5 == 0 { 15.0 } else { 16.6 }, f));
        ticks.line_to(on(at, 19.0, f));
    }
    c.stroke(
        &ticks.into(),
        &Stroke::new(0.8),
        &solid(with_alpha(WHITE, 0.8)),
    );
    if let Some(arc) = value_arc(at, 14.6, n, bipolar) {
        c.stroke(&arc.into(), &Stroke::new(2.4), &solid(accent));
    }
    let mut grip = BezPath::new();
    for i in 0..20u32 {
        let a = f64::from(i) * std::f64::consts::TAU / 20.0;
        let r = if i % 2 == 0 { 12.8 } else { 11.4 };
        let p = at + Vec2::new(a.cos(), a.sin()) * r;
        if i == 0 {
            grip.move_to(p);
        } else {
            grip.line_to(p);
        }
    }
    grip.close_path();
    c.fill_with(
        grip.clone(),
        vgrad(at.y - 13.0, at.y + 13.0, t.knob_top, t.knob_bottom),
    );
    c.stroke_with(grip, 0.7, with_alpha(WHITE, 0.3));
    c.fill_with(Circle::new(at, 8.6), t.knob_bottom);
    let angle = KNOB_START + n * KNOB_SWEEP;
    let bar = Affine::translate(at.to_vec2()) * Affine::rotate(angle);
    let mut index = Rect::new(-4.0, -1.7, 11.4, 1.7).to_path(0.1);
    index.apply_affine(bar);
    c.fill_with(index, WHITE);
}

/// A slot and a throttle handle.
fn throttle(c: &mut DisplayList, t: &Theme, r: Rect, n: f64, accent: Color) {
    let (x, top, bottom) = fader_travel(r);
    c.fill_with(
        RoundedRect::new(x - 3.0, top - 3.0, x + 3.0, bottom + 3.0, 3.0),
        t.knob_track,
    );
    let mut ticks = BezPath::new();
    for i in 0..=8u32 {
        let y = top + (bottom - top) * f64::from(i) / 8.0;
        ticks.move_to(pt(x - 14.0, y));
        ticks.line_to(pt(x - 9.0, y));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.9), &solid(WHITE));
    let y = bottom - (bottom - top) * n;
    c.stroke_with(Line::new(pt(x, bottom), pt(x, y)), 2.0, accent);
    let grip = RoundedRect::new(x - 11.0, y - 6.0, x + 11.0, y + 6.0, 5.0);
    c.fill_with(grip, vgrad(y - 6.0, y + 6.0, t.knob_top, t.knob_bottom));
    c.stroke_with(grip, 0.8, with_alpha(WHITE, 0.4));
    c.stroke_with(Line::new(pt(x - 8.0, y), pt(x + 8.0, y)), 2.0, AMBER);
}

/// A square annunciator in a guarded frame.
fn annunciator(c: &mut DisplayList, t: &Theme, r: Rect) {
    c.fill_with(r.inflate(1.5, 1.5), rgb(0x55, 0x57, 0x56));
    c.fill_with(r, t.button);
    c.stroke_with(r.inset(-1.5), 0.8, with_alpha(AMBER, 0.7));
}

/// An instrument bezel with a screw head at each corner.
fn gauge_window(c: &mut DisplayList, _: &Theme, r: Rect) {
    c.stroke_with(
        RoundedRect::from_rect(r.inset(0.8), 5.0),
        2.6,
        rgb(0x54, 0x57, 0x56),
    );
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.6), 3.0),
        0.8,
        rgb(0x00, 0x00, 0x00),
    );
    let mut screws = BezPath::new();
    for x in [r.x0, r.x1] {
        for y in [r.y0, r.y1] {
            screws.extend(Circle::new(pt(x, y), 2.0).path_elements(0.1));
        }
    }
    c.fill_with(screws, rgb(0xa4, 0xa8, 0xa4));
}

/// The case of a round instrument and its black face.
fn gauge_case(c: &mut DisplayList, at: Point, r: f64) {
    let case = RoundedRect::from_rect(Rect::from_center_size(at, (r * 2.3, r * 2.3)), 6.0);
    c.fill_with(case, rgb(0x2e, 0x30, 0x30));
    c.stroke_with(case, 0.8, with_alpha(Color::WHITE, 0.18));
    let mut screws = BezPath::new();
    for dx in [-1.0, 1.0] {
        for dy in [-1.0, 1.0] {
            let p = at + Vec2::new(dx, dy) * (r * 0.96);
            screws.extend(Circle::new(p, 1.8).path_elements(0.1));
        }
    }
    c.fill_with(screws, rgb(0x90, 0x94, 0x90));
    c.fill_with(Circle::new(at, r), rgb(0x04, 0x05, 0x05));
}

/// Graduations round a dial of radius `r`, every `long`th one longer.
fn dial(c: &mut DisplayList, at: Point, r: f64, count: u32, long: u32) {
    let mut ticks = BezPath::new();
    for i in 0..count {
        let a = std::f64::consts::TAU * f64::from(i) / f64::from(count);
        let d = Vec2::new(a.cos(), a.sin());
        ticks.move_to(at + d * (r * if i % long == 0 { 0.68 } else { 0.8 }));
        ticks.line_to(at + d * (r * 0.92));
    }
    c.stroke(&ticks.into(), &Stroke::new(0.8), &solid(WHITE));
}

/// An attitude indicator, a heading dial and an altimeter over a striped guard.
fn flight_instruments(c: &mut DisplayList, _: &Theme, area: Rect) {
    let r = (area.width() * 0.4).min((area.height() - 40.0) / 7.2);
    if r < 8.0 {
        return;
    }
    let cx = area.center().x;
    let step = r * 2.3 + 8.0;
    let first = area.y0 + r * 1.15 + 2.0;

    // Attitude: sky over ground, banked a little, with the aircraft fixed in amber.
    let at = pt(cx, first);
    gauge_case(c, at, r);
    let ball = r * 0.9;
    c.push_clip(&Circle::new(at, ball).into());
    // The bank is applied to the shapes themselves.
    let bank = Affine::rotate_about(-0.2, at);
    for (top, bottom, ink) in [
        (at.y - r * 1.4, at.y + 3.0, rgb(0x2c, 0x7c, 0xc0)),
        (at.y + 3.0, at.y + r * 1.4, rgb(0x7c, 0x4c, 0x22)),
    ] {
        let mut half = Rect::new(at.x - r * 1.4, top, at.x + r * 1.4, bottom).to_path(0.1);
        half.apply_affine(bank);
        c.fill_with(half, ink);
    }
    let mut ladder = BezPath::new();
    for (k, half) in [
        (-0.5, 0.3),
        (-0.25, 0.16),
        (0.0, 1.0),
        (0.25, 0.16),
        (0.5, 0.3),
    ] {
        let y = at.y + 3.0 + r * k;
        ladder.move_to(pt(at.x - r * half, y));
        ladder.line_to(pt(at.x + r * half, y));
    }
    ladder.apply_affine(bank);
    c.stroke(&ladder.into(), &Stroke::new(0.9), &solid(WHITE));
    c.pop_clip();
    let mut plane = BezPath::new();
    plane.move_to(at + Vec2::new(-r * 0.62, 0.0));
    plane.line_to(at + Vec2::new(-r * 0.24, 0.0));
    plane.line_to(at + Vec2::new(0.0, r * 0.18));
    plane.line_to(at + Vec2::new(r * 0.24, 0.0));
    plane.line_to(at + Vec2::new(r * 0.62, 0.0));
    c.stroke(&plane.into(), &round_stroke(2.4), &solid(AMBER));

    // Heading: a rose of graduations under an amber lubber mark.
    let at = pt(cx, first + step);
    gauge_case(c, at, r);
    dial(c, at, r, 36, 9);
    let mut needle = BezPath::new();
    let dir = Vec2::new(0.55, -0.83);
    let side = Vec2::new(-dir.y, dir.x) * (r * 0.12);
    needle.move_to(at + dir * (r * 0.66));
    needle.line_to(at + side);
    needle.line_to(at - dir * (r * 0.4));
    needle.line_to(at - side);
    needle.close_path();
    c.fill_with(needle, AMBER);
    c.fill_with(Circle::new(at, 2.0), WHITE);

    // Altitude: two hands.
    let at = pt(cx, first + step * 2.0);
    gauge_case(c, at, r);
    dial(c, at, r, 50, 5);
    for (a, len, wide) in [(-0.6_f64, 0.7, 2.0), (2.4, 0.46, 3.0)] {
        c.stroke(
            &Line::new(at, at + Vec2::new(a.cos(), a.sin()) * (r * len)).into(),
            &round_stroke(wide),
            &solid(WHITE),
        );
    }
    c.fill_with(Circle::new(at, 2.4), AMBER);

    // A vertical tape and the guard stripes in what is left.
    let top = first + step * 2.0 + r * 1.15 + 10.0;
    let guard = area.y1 - 18.0;
    if guard - top > 34.0 {
        let tape = Rect::new(cx - 13.0, top, cx + 13.0, guard - 8.0);
        c.fill_with(tape, rgb(0x04, 0x05, 0x05));
        let mut marks = BezPath::new();
        let mut y = tape.y0 + 5.0;
        let mut i = 0u32;
        while y < tape.y1 - 3.0 {
            marks.move_to(pt(tape.x0 + 3.0, y));
            marks.line_to(pt(
                tape.x0 + if i.is_multiple_of(4) { 15.0 } else { 9.0 },
                y,
            ));
            y += 6.0;
            i += 1;
        }
        c.stroke(&marks.into(), &Stroke::new(1.0), &solid(WHITE));
        let y = tape.y0 + tape.height() * 0.38;
        let mut bug = BezPath::new();
        bug.move_to(pt(tape.x0 + 15.0, y));
        bug.line_to(pt(tape.x1 + 3.0, y - 6.0));
        bug.line_to(pt(tape.x1 + 3.0, y + 6.0));
        bug.close_path();
        c.fill_with(bug, AMBER);
    }
    let stripes = Rect::new(area.x0 + 4.0, guard, area.x1 - 4.0, area.y1 - 4.0);
    c.push_clip(&stripes.into());
    c.fill_with(stripes, AMBER);
    let mut dark = BezPath::new();
    let mut x = stripes.x0 - stripes.height();
    while x < stripes.x1 {
        dark.move_to(pt(x, stripes.y1));
        dark.line_to(pt(x + stripes.height(), stripes.y0));
        dark.line_to(pt(x + stripes.height() + 7.0, stripes.y0));
        dark.line_to(pt(x + 7.0, stripes.y1));
        dark.close_path();
        x += 14.0;
    }
    c.fill_with(dark, rgb(0x0a, 0x0a, 0x0a));
    c.pop_clip();
}
