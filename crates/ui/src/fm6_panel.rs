//! The Six-Op FM synth's rack panel: the algorithm drawn as a diagram, one row per operator with
//! its controls and an envelope display, and the global sections.
//!
//! ```text
//! ALGORITHM          SOUND            PITCH         PLAY
//! +---------------+  (fb)(idx)(whl)   (amt)(dec)   [mode](glide)
//! | < 6>5>4>3>2>1 >|  LFO                          MASTER
//! |  [6]-[5]...    |  [wave](rate)(pitch)(amp)(idx)  |fader|
//! +---------------+
//! OP 1  [on][fixed](ratio)(fine)(detune)(level)(vel)(key)(rate)   ENV 1  +-----------+
//! OP 2  ...                                                              | /\__.     |
//! ...                                                                    +-----------+
//! ```
//!
//! The diagram comes from [`atomik_devices::fm6_synth::ALGORITHMS`], the table the voice reads: a
//! box per operator (dim when the operator is off or its level is zero), a line from every
//! modulator down to the operator it modulates, a bar under each carrier and a small loop on
//! the feedback operator. A click on a box switches that operator on or off, a click elsewhere
//! on the diagram or on one of its two arrows (or the wheel) steps through the routings.
//!
//! Each envelope display draws the four stages of its operator: the start at level 4, the
//! breakpoints of levels 1 to 3 and a stretch for the key held, and the breakpoint of the
//! release, which falls back to level 4. The width of a stage shows its time on a logarithmic
//! scale (half a millisecond to ten seconds); its height is its level. Dragging a breakpoint
//! moves its level (up and down) and its time (left and right) together, and a double click
//! puts both back to their defaults. The envelope knobs are on the back panel too, with the
//! rarely touched parameters (algorithm, voices, spread, bend range and the CV trims).

use crate::autolayout::{
    self, CONTENT_X, MARGIN_BOTTOM, MARGIN_TOP, PlacedControl, SOCKET_CELL, Section, TITLE_H,
};
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::theme::{Theme, mix};
use crate::widget::current_value;
use atomik_device_sdk::{ControlKind, DeviceDescriptor, RACK_UNIT};
use atomik_devices::fm6_synth::{ALGORITHM_COUNT, Algorithm, OPERATORS, algorithm};
use atomik_model::RackDevice;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect};
use vello::peniko::Color;

/// Type id of the Six-Op FM synth (it has its own panel, [`fm6_layout`]).
pub const FM6_TYPE: &str = "atomik.fm6-synth";

/// Width of the algorithm diagram.
const DIAGRAM_W: f64 = 170.0;
/// Height of one row of sections (title and a row of controls).
const SHELF_H: f64 = TITLE_H + autolayout::ROW_H;
/// Height of the band at the top: two shelves of global controls beside the diagram.
const BAND_H: f64 = 2.0 * SHELF_H + autolayout::SHELF_GAP;
/// Gap between two blocks.
const GAP: f64 = 10.0;
/// Pitch of the knobs of a row.
const STEP: f64 = 52.0;
/// Width of a knob cell, of a toggle cell.
const KNOB_W: f64 = 48.0;
const TOGGLE_W: f64 = 44.0;
/// Width of the controls of an operator row: the two switches, then seven knobs.
const OP_W: f64 = TOGGLE_W + 4.0 + 7.0 * STEP - 4.0;
/// Size of an operator box in the diagram.
const BOX: (f64, f64) = (22.0, 14.0);
/// Width of the two arrows of the diagram.
const ARROW_W: f64 = 16.0;
/// Radius, in px, within which a press takes a breakpoint of an envelope.
pub const PICK_RADIUS: f64 = 9.0;
/// Fraction of the width of an envelope display the held stretch takes.
const HOLD_FRACTION: f64 = 0.16;
/// Time range of a stage in ms (the range of the `t` params).
pub const TIME_RANGE: (f32, f32) = (0.5, 10_000.0);
/// Number of breakpoints of an envelope.
pub const POINTS: usize = 4;

/// The colours of the six operators (the first is the device accent).
const OP_COLORS: [Color; 5] = [
    Color::new([0.38, 0.78, 0.98, 1.0]),
    Color::new([0.62, 0.86, 0.46, 1.0]),
    Color::new([0.98, 0.72, 0.36, 1.0]),
    Color::new([0.86, 0.58, 0.96, 1.0]),
    Color::new([0.96, 0.52, 0.52, 1.0]),
];

/// Geometry of the panel's extras (front, panel coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fm6Panel {
    /// The algorithm diagram, with its title row.
    pub diagram: Rect,
    /// The envelope display of each operator.
    pub envelopes: [Rect; OPERATORS],
    /// Bit `n` is set when param `n` is placed on the back panel.
    pub back_mask: u128,
}

impl Fm6Panel {
    /// The previous-algorithm arrow of the diagram.
    pub fn prev(&self) -> Rect {
        Rect::new(
            self.diagram.x0,
            self.diagram.y0,
            self.diagram.x0 + ARROW_W,
            self.diagram.y0 + TITLE_H + 2.0,
        )
    }

    /// The next-algorithm arrow of the diagram.
    pub fn next(&self) -> Rect {
        Rect::new(
            self.diagram.x1 - ARROW_W,
            self.diagram.y0,
            self.diagram.x1,
            self.diagram.y0 + TITLE_H + 2.0,
        )
    }

    /// The drawing area of the diagram, below its title row.
    pub fn diagram_area(&self) -> Rect {
        Rect::new(
            self.diagram.x0,
            self.diagram.y0 + TITLE_H + 2.0,
            self.diagram.x1,
            self.diagram.y1,
        )
    }

    /// Whether param `index` is on the back panel.
    pub fn on_back(&self, index: usize) -> bool {
        index < 128 && self.back_mask >> index & 1 == 1
    }
}

/// The key of field `field` of operator `op` (0-based).
pub fn op_key(op: usize, field: &str) -> String {
    format!("op{}.{field}", op + 1)
}

/// The short label of a control (`None`: the generated one).
pub fn fm6_label(key: &str) -> Option<&'static str> {
    if let Some((_, field)) = key
        .strip_prefix("op")
        .and_then(|r| r.split_once('.'))
        .filter(|(n, _)| n.len() == 1)
    {
        return Some(match field {
            "on" => "On",
            "fixed" => "Fixed",
            "coarse" => "Ratio",
            "fine" => "Fine",
            "detune" => "Detune",
            "level" => "Level",
            "velocity" => "Vel.",
            "key_scale" => "Key sc.",
            "rate_scale" => "Rate sc.",
            "l1" => "L1",
            "l2" => "L2",
            "l3" => "L3",
            "l4" => "L4",
            "t1" => "T1",
            "t2" => "T2",
            "t3" => "T3",
            "t4" => "T4",
            _ => return None,
        });
    }
    Some(match key {
        "algorithm" => "Algorithm",
        "feedback" => "Feedback",
        "index" => "Index",
        "wheel.to_index" => "Wheel",
        "pitch.env_amount" => "Amount",
        "pitch.env_decay" => "Decay",
        "lfo.wave" => "Wave",
        "lfo.rate" => "Rate",
        "lfo.to_pitch" => "Pitch",
        "lfo.to_amp" => "Amp",
        "lfo.to_index" => "Index",
        "play.mode" => "Mode",
        "play.glide" => "Glide",
        "voices" => "Voices",
        "spread" => "Spread",
        "bend.range" => "Bend",
        "master.level" => "Level",
        "pitch_cv_trim" => "Pitch",
        "cv.index_amount" => "Index",
        "master.level_cv_trim" => "Level",
        "pan_cv_trim" => "Pan",
        _ => return None,
    })
}

/// The tooltip of a control: what the knob or button does, one short line. `None` for a key the
/// synth does not have.
pub fn fm6_help(key: &str) -> Option<&'static str> {
    if let Some((_, field)) = key
        .strip_prefix("op")
        .and_then(|r| r.split_once('.'))
        .filter(|(n, _)| n.len() == 1)
    {
        return Some(match field {
            "on" => "Switches this operator on or off; an operator that is off is silent",
            "fixed" => {
                "Fixed frequency: the operator ignores the key. Ratio and fine set the Hz, a decade per eight steps"
            }
            "coarse" => "Frequency ratio of the played pitch, whole steps (0 is 0.5)",
            "fine" => "Adds a fraction to the ratio for inharmonic tones: 3 + 0.5 is 3.5",
            "detune" => "Detune in cents, for a slow beat against the other operators",
            "level" => "Volume of a carrier, modulation depth of a modulator",
            "velocity" => "How much a harder key raises this operator: brighter on a modulator",
            "key_scale" => "Lowers the level above middle C (right) or below it (left)",
            "rate_scale" => "Speeds the envelope up on high keys and slows it down on low ones",
            "l1" => "Envelope level 1: where the first stage rises to after the key is struck",
            "l2" => "Envelope level 2: where the second stage goes next",
            "l3" => "Envelope level 3: the level held while the key is down",
            "l4" => "Envelope level 4: where a note starts and where the release ends",
            "t1" => "Envelope time 1: how long the first stage takes to cover the whole range",
            "t2" => "Envelope time 2: how long the second stage takes to cover the whole range",
            "t3" => "Envelope time 3: how long the third stage takes to cover the whole range",
            "t4" => "Envelope time 4: how long the release takes to cover the whole range",
            _ => return None,
        });
    }
    Some(match key {
        "algorithm" => {
            "How the six operators are routed: click to step through the twelve routings"
        }
        "feedback" => "Operator 6 modulates itself: a sine turns saw-like",
        "index" => "Modulation index of every modulator at once: the brightness of the sound",
        "wheel.to_index" => "How far the mod wheel opens the modulation index",
        "pitch.env_amount" => "Semitones the pitch starts away from the key, falling back to it",
        "pitch.env_decay" => "Time the pitch envelope takes to fall back to the key",
        "lfo.wave" => "Shape of the LFO",
        "lfo.rate" => "LFO speed in Hz",
        "lfo.to_pitch" => "Vibrato depth in semitones",
        "lfo.to_amp" => "Tremolo depth",
        "lfo.to_index" => "How far the LFO sweeps the modulation index",
        "play.mode" => "Poly plays chords, mono one note, legato glides between overlapping notes",
        "play.glide" => "Time the pitch takes to slide to the next note in mono and legato",
        "voices" => "Most notes sounding at once in poly: the oldest is stolen past it",
        "spread" => "Pans the notes by key: low to the left, high to the right",
        "bend.range" => {
            "Pitch bend range each way in semitones; a controller message can set it too"
        }
        "master.level" => "Output level",
        "pitch_cv_trim" => "How far the pitch CV moves the pitch (24 semitones at full)",
        "cv.index_amount" => "How far the index CV moves the modulation index",
        "master.level_cv_trim" => "How far the level CV moves the output level",
        "pan_cv_trim" => "How far the pan CV moves the sound across the stereo field",
        _ => return None,
    })
}

/// The panel of `atomik.fm6-synth`; the back holds the sockets, the envelope knobs and the
/// rarely touched controls.
pub fn fm6_layout(desc: &DeviceDescriptor) -> autolayout::PanelSpec {
    let mut spec = autolayout::auto_layout(desc);
    let index = |key: &str| desc.params.iter().position(|p| p.key == key);
    let mut front: Vec<PlacedControl> = Vec::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut back_controls: Vec<PlacedControl> = Vec::new();
    let mut back_sections: Vec<Section> = Vec::new();
    let mut back_mask = 0u128;

    let x0 = CONTENT_X.0;
    let x1 = CONTENT_X.1;
    let y0 = MARGIN_TOP;

    fn cell(kind: ControlKind) -> (f64, f64) {
        match kind {
            ControlKind::Toggle => (TOGGLE_W, 28.0),
            ControlKind::Choice | ControlKind::Display => (62.0, 36.0),
            ControlKind::Fader => (36.0, autolayout::ROW_H),
            ControlKind::Knob => (KNOB_W, autolayout::ROW_H),
        }
    }
    let put = |list: &mut Vec<PlacedControl>, key: &str, x: f64, y: f64| -> f64 {
        let Some(param) = index(key) else {
            return 0.0;
        };
        let kind = autolayout::choose_widget(&desc.params[param]);
        let (w, h) = cell(kind);
        list.push(PlacedControl {
            param,
            kind,
            rect: Rect::new(x, y, x + w, y + h),
        });
        w
    };

    // The band: the diagram, then two shelves of global sections.
    let diagram = Rect::new(x0, y0 + TITLE_H, x0 + DIAGRAM_W, y0 + BAND_H);
    sections.push(Section {
        label: "ALGORITHM".to_string(),
        rect: Rect::new(x0, y0, x0 + DIAGRAM_W, y0 + TITLE_H),
    });
    let gx = x0 + DIAGRAM_W + GAP;
    let shelves: [&[(&str, &[&str])]; 2] = [
        &[
            ("SOUND", &["feedback", "index", "wheel.to_index"]),
            ("PITCH", &["pitch.env_amount", "pitch.env_decay"]),
            ("PLAY", &["play.mode", "play.glide"]),
        ],
        &[
            (
                "LFO",
                &[
                    "lfo.wave",
                    "lfo.rate",
                    "lfo.to_pitch",
                    "lfo.to_amp",
                    "lfo.to_index",
                ],
            ),
            ("MASTER", &["master.level"]),
        ],
    ];
    for (s, shelf) in shelves.iter().enumerate() {
        let y = y0 + s as f64 * (SHELF_H + autolayout::SHELF_GAP);
        let mut x = gx;
        for (label, keys) in *shelf {
            let start = x;
            for key in *keys {
                x += put(&mut front, key, x, y + TITLE_H) + 4.0;
            }
            sections.push(Section {
                label: (*label).to_string(),
                rect: Rect::new(start, y, x - 4.0, y + SHELF_H),
            });
            x += GAP - 4.0;
        }
    }

    // One row per operator: the controls, then the envelope display.
    let rows_y = y0 + BAND_H + autolayout::SHELF_GAP;
    let mut envelopes = [Rect::ZERO; OPERATORS];
    let env_x = x0 + OP_W + GAP;
    for (n, env) in envelopes.iter_mut().enumerate() {
        let y = rows_y + n as f64 * (SHELF_H + autolayout::SHELF_GAP);
        sections.push(Section {
            label: format!("OP {}", n + 1),
            rect: Rect::new(x0, y, x0 + OP_W, y + SHELF_H),
        });
        put(&mut front, &op_key(n, "on"), x0, y + TITLE_H);
        put(&mut front, &op_key(n, "fixed"), x0, y + TITLE_H + 28.0);
        for (i, field) in [
            "coarse",
            "fine",
            "detune",
            "level",
            "velocity",
            "key_scale",
            "rate_scale",
        ]
        .iter()
        .enumerate()
        {
            put(
                &mut front,
                &op_key(n, field),
                x0 + TOGGLE_W + 4.0 + i as f64 * STEP,
                y + TITLE_H,
            );
        }
        sections.push(Section {
            label: format!("ENV {}", n + 1),
            rect: Rect::new(env_x, y, x1, y + TITLE_H),
        });
        *env = Rect::new(env_x, y + TITLE_H, x1, y + SHELF_H);
    }
    let front_bottom =
        rows_y + OPERATORS as f64 * (SHELF_H + autolayout::SHELF_GAP) - autolayout::SHELF_GAP;

    // The back: the sockets on top, the envelope knobs below them, the rarely touched controls
    // beside them.
    let back_groups = autolayout::back_groups(desc);
    let sockets_h = TITLE_H + SOCKET_CELL.1;
    let env_rows_y = y0 + sockets_h + 8.0;
    let back_bottom =
        env_rows_y + OPERATORS as f64 * (SHELF_H + autolayout::SHELF_GAP) - autolayout::SHELF_GAP;
    for n in 0..OPERATORS {
        let y = env_rows_y + n as f64 * (SHELF_H + autolayout::SHELF_GAP);
        back_sections.push(Section {
            label: format!("OP {} ENV", n + 1),
            rect: Rect::new(x0, y, x0 + 8.0 * STEP + 4.0, y + SHELF_H),
        });
        for (i, field) in ["l1", "l2", "l3", "l4", "t1", "t2", "t3", "t4"]
            .iter()
            .enumerate()
        {
            let x = x0 + i as f64 * STEP + if i >= 4 { 8.0 } else { 0.0 };
            put(&mut back_controls, &op_key(n, field), x, y + TITLE_H);
        }
    }
    let rx = x0 + 8.0 * STEP + 8.0 + 12.0;
    let mut ry = env_rows_y;
    back_sections.push(Section {
        label: "ALGORITHM".to_string(),
        rect: Rect::new(rx, ry, rx + 62.0, ry + TITLE_H + 36.0),
    });
    put(&mut back_controls, "algorithm", rx, ry + TITLE_H);
    ry += TITLE_H + 36.0 + 8.0;
    back_sections.push(Section {
        label: "VOICES".to_string(),
        rect: Rect::new(rx, ry, rx + 3.0 * STEP - 4.0, ry + SHELF_H),
    });
    for (i, key) in ["voices", "spread", "bend.range"].iter().enumerate() {
        put(&mut back_controls, key, rx + i as f64 * STEP, ry + TITLE_H);
    }
    ry += SHELF_H + 8.0;
    back_sections.push(Section {
        label: "CV TRIM".to_string(),
        rect: Rect::new(
            rx,
            ry,
            rx + 2.0 * STEP - 4.0,
            ry + TITLE_H + 2.0 * autolayout::ROW_H,
        ),
    });
    for (i, key) in [
        "pitch_cv_trim",
        "cv.index_amount",
        "master.level_cv_trim",
        "pan_cv_trim",
    ]
    .iter()
    .enumerate()
    {
        put(
            &mut back_controls,
            key,
            rx + (i % 2) as f64 * STEP,
            ry + TITLE_H + (i / 2) as f64 * autolayout::ROW_H,
        );
    }

    // The height: both faces fit, whole rack units.
    let content = front_bottom.max(back_bottom) + MARGIN_BOTTOM;
    let unit = f64::from(RACK_UNIT);
    let units = ((content + MARGIN_TOP) / unit).ceil().max(1.0) as u8;
    let height = f64::from(units) * unit;
    // The front is centred in the height; the back keeps the sockets at the top.
    let dy = ((height - (front_bottom - y0) - MARGIN_TOP - MARGIN_BOTTOM) / 2.0).floor();
    let shift = |r: Rect| Rect::new(r.x0, r.y0 + dy, r.x1, r.y1 + dy);
    for pc in &mut front {
        pc.rect = shift(pc.rect);
    }
    for s in &mut sections {
        s.rect = shift(s.rect);
    }
    for e in &mut envelopes {
        *e = shift(*e);
    }
    let diagram = shift(diagram);

    // The sockets, packed as the generic back does, then moved to the top.
    let packed = autolayout::fit_with(&back_groups, units, SOCKET_CELL.1, 0.0, 0.0);
    let (sock_cells, sock_sections) = packed.unwrap_or_default();
    let top = sock_sections
        .iter()
        .map(|s| s.rect.y0)
        .fold(f64::MAX, f64::min);
    let up = if top.is_finite() && top < f64::MAX {
        y0 - top
    } else {
        0.0
    };
    spec.back = sock_cells
        .into_iter()
        .map(|(socket, rect)| autolayout::PlacedSocket {
            socket,
            rect: Rect::new(rect.x0, rect.y0 + up, rect.x1, rect.y1 + up),
        })
        .collect();
    spec.back_sections = sock_sections
        .into_iter()
        .map(|s| Section {
            rect: Rect::new(s.rect.x0, s.rect.y0 + up, s.rect.x1, s.rect.y1 + up),
            ..s
        })
        .collect();
    spec.back_sections.extend(back_sections);

    // The back controls ride in the same list as the front ones (`on_back` tells them apart).
    for pc in &back_controls {
        back_mask |= 1u128 << pc.param.min(127);
    }
    front.extend(back_controls);
    spec.height_units = units;
    spec.front = front;
    spec.front_sections = sections;
    spec.samples = None;
    spec.fm6 = Some(Fm6Panel {
        diagram,
        envelopes,
        back_mask,
    });
    spec
}

fn param(device: &RackDevice, desc: &DeviceDescriptor, key: &str) -> f32 {
    desc.param_by_key(key)
        .map_or(0.0, |p| current_value(device, p))
}

fn op_color(n: usize, accent: Color) -> Color {
    if n == 0 {
        accent
    } else {
        OP_COLORS[(n - 1) % OP_COLORS.len()]
    }
}

/// The rows of the diagram: each operator's rank, 0 for one that modulates nothing and 1 more
/// than the highest of its targets otherwise.
pub fn ranks(alg: &Algorithm) -> [usize; OPERATORS] {
    let mut r = [0usize; OPERATORS];
    for op in 0..OPERATORS {
        for to in 0..op {
            if modulates(alg, op, to) {
                r[op] = r[op].max(r[to] + 1);
            }
        }
    }
    r
}

/// Whether operator `from` (0-based) modulates operator `to`.
pub fn modulates(alg: &Algorithm, from: usize, to: usize) -> bool {
    from < OPERATORS && to < OPERATORS && alg.mods[to] >> from & 1 == 1
}

/// The box of each operator in the diagram `area`: the rows by rank (rank 0 at the bottom), the
/// operators of a row centred side by side in operator order.
pub fn diagram_boxes(alg: &Algorithm, area: Rect) -> [Rect; OPERATORS] {
    let rank = ranks(alg);
    let rows = rank.iter().max().copied().unwrap_or(0) + 1;
    let (pad_top, pad_bottom) = (6.0, 8.0);
    let usable = (area.height() - pad_top - pad_bottom - BOX.1).max(0.0);
    let step = if rows > 1 {
        usable / (rows - 1) as f64
    } else {
        0.0
    };
    let spacing = (area.width() / OPERATORS as f64).min(BOX.0 + 8.0);
    let mut out = [Rect::ZERO; OPERATORS];
    for r in 0..rows {
        let ops: Vec<usize> = (0..OPERATORS).filter(|o| rank[*o] == r).collect();
        for (i, op) in ops.iter().enumerate() {
            let cx = area.center().x + (i as f64 - (ops.len() as f64 - 1.0) / 2.0) * spacing;
            let y1 = area.y1 - pad_bottom - r as f64 * step;
            out[*op] = Rect::new(cx - BOX.0 / 2.0, y1 - BOX.1, cx + BOX.0 / 2.0, y1);
        }
    }
    out
}

/// The operator box under `at` in the diagram `area` of algorithm `alg`.
pub fn box_at(alg: &Algorithm, area: Rect, at: Point) -> Option<usize> {
    diagram_boxes(alg, area)
        .iter()
        .position(|b| b.inflate(2.0, 2.0).contains(at))
}

// ------------------------------------------------------------------ the envelope displays

/// The drawing area inside an envelope display.
pub fn env_inner(r: Rect) -> Rect {
    r.inset(-6.0)
}

/// Where the points of an envelope sit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvPoints {
    /// The start, at level 4.
    pub start: Point,
    /// The breakpoints at the ends of the four stages.
    pub stage: [Point; POINTS],
    /// The end of the stretch held after the third stage.
    pub hold_end: Point,
}

fn stage_width(inner: Rect) -> f64 {
    (inner.width() * (1.0 - HOLD_FRACTION) / POINTS as f64).max(1.0)
}

/// The width a stage time takes, in `0..=` the width of one stage.
pub fn width_for_time(ms: f32, inner: Rect) -> f64 {
    let (lo, hi) = (f64::from(TIME_RANGE.0), f64::from(TIME_RANGE.1));
    let t = f64::from(ms).clamp(lo, hi);
    stage_width(inner) * (t / lo).log2() / (hi / lo).log2()
}

/// The stage time a width stands for (the inverse of [`width_for_time`]).
pub fn time_for_width(w: f64, inner: Rect) -> f32 {
    let (lo, hi) = (f64::from(TIME_RANGE.0), f64::from(TIME_RANGE.1));
    let f = (w / stage_width(inner)).clamp(0.0, 1.0);
    (lo * (hi / lo).powf(f)) as f32
}

fn level_y(l: f32, inner: Rect) -> f64 {
    inner.y1 - f64::from(l.clamp(0.0, 1.0)) * inner.height()
}

/// The level a height stands for, to a hundredth.
pub fn level_for_y(y: f64, inner: Rect) -> f32 {
    let l = ((inner.y1 - y) / inner.height().max(1.0)).clamp(0.0, 1.0);
    ((l * 100.0).round() / 100.0) as f32
}

/// The points of an envelope of levels `l` and times `t` in `inner`.
pub fn env_points(l: [f32; POINTS], t: [f32; POINTS], inner: Rect) -> EnvPoints {
    let hold = inner.width() * HOLD_FRACTION;
    let start = pt(inner.x0, level_y(l[3], inner));
    let mut x = inner.x0;
    let mut stage = [Point::ZERO; POINTS];
    for k in 0..POINTS {
        if k == POINTS - 1 {
            x += hold;
        }
        x += width_for_time(t[k], inner);
        stage[k] = pt(x, level_y(l[k], inner));
    }
    let hold_end = pt(stage[POINTS - 2].x + hold, level_y(l[POINTS - 2], inner));
    EnvPoints {
        start,
        stage,
        hold_end,
    }
}

/// The x of the point a stage `k` starts from: the previous breakpoint (the end of the held
/// stretch for the release).
pub fn stage_origin(l: [f32; POINTS], t: [f32; POINTS], inner: Rect, k: usize) -> f64 {
    let p = env_points(l, t, inner);
    match k {
        0 => p.start.x,
        k if k == POINTS - 1 => p.hold_end.x,
        k => p.stage[k - 1].x,
    }
}

/// The breakpoint of an envelope nearest to `at` within [`PICK_RADIUS`].
pub fn pick_point(l: [f32; POINTS], t: [f32; POINTS], inner: Rect, at: Point) -> Option<usize> {
    let p = env_points(l, t, inner);
    let mut best: Option<(usize, f64)> = None;
    for (k, q) in p.stage.iter().enumerate() {
        let d = (q.x - at.x).hypot(q.y - at.y);
        if d <= PICK_RADIUS && best.is_none_or(|(_, b)| d < b) {
            best = Some((k, d));
        }
    }
    best.map(|(k, _)| k)
}

/// The level and the time breakpoint `k` takes when the pointer is at `at` (the pointer position
/// plus the grab offset).
pub fn moved(l: [f32; POINTS], t: [f32; POINTS], inner: Rect, k: usize, at: Point) -> (f32, f32) {
    let origin = stage_origin(l, t, inner, k);
    let width = (at.x - origin).clamp(0.0, stage_width(inner));
    (level_for_y(at.y, inner), time_for_width(width, inner))
}

/// The levels and times of operator `op` as the params hold them.
pub fn env_values(
    device: &RackDevice,
    desc: &DeviceDescriptor,
    op: usize,
) -> ([f32; POINTS], [f32; POINTS]) {
    let get = |f: &str| param(device, desc, &op_key(op, f));
    (
        std::array::from_fn(|k| get(&format!("l{}", k + 1))),
        std::array::from_fn(|k| get(&format!("t{}", k + 1))),
    )
}

// ------------------------------------------------------------------ painting

/// Draws the panel's extras.
pub(crate) fn paint_panel<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    panel: &Fm6Panel,
    device: &RackDevice,
    desc: &DeviceDescriptor,
    accent: Color,
) {
    let alg = algorithm(param(device, desc, "algorithm").round().max(0.0) as usize);
    let live: [bool; OPERATORS] = std::array::from_fn(|n| {
        param(device, desc, &op_key(n, "on")) >= 0.5
            && param(device, desc, &op_key(n, "level")) > 0.0
    });
    paint_diagram(c, theme, panel, alg, &live, accent);
    for (n, r) in panel.envelopes.iter().enumerate() {
        let (l, t) = env_values(device, desc, n);
        paint_envelope(
            c,
            theme,
            *r,
            l,
            t,
            live[n],
            theme.data(n, op_color(n, accent)),
        );
    }
}

fn lcd<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), theme.lcd);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.5), 3.5),
        1.0,
        theme.ink.with_alpha(0.07),
    );
    crate::skin_paint::frame(c, theme, r);
}

fn paint_diagram<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    panel: &Fm6Panel,
    alg: &Algorithm,
    live: &[bool; OPERATORS],
    accent: Color,
) {
    let whole = panel.diagram;
    lcd(c, theme, whole);
    // The title row: the two arrows and the name of the routing.
    for (r, glyph) in [(panel.prev(), "<"), (panel.next(), ">")] {
        c.text(
            &TextRun::new(glyph, pt(r.center().x, r.y0 + 10.0), 9.5, theme.lcd_dim())
                .align(Align::Center),
        );
    }
    c.text(
        &TextRun::new(
            alg.name,
            pt(whole.center().x, whole.y0 + 10.0),
            8.5,
            theme.lcd_dim(),
        )
        .align(Align::Center),
    );
    let area = panel.diagram_area();
    let boxes = diagram_boxes(alg, area);
    let line = mix(theme.lcd, theme.lcd_dim(), 0.7);
    for from in 0..OPERATORS {
        for to in 0..OPERATORS {
            if modulates(alg, from, to) {
                let (a, b) = (boxes[from], boxes[to]);
                c.stroke_with(
                    Line::new(pt(a.center().x, a.y1), pt(b.center().x, b.y0)),
                    1.2,
                    line,
                );
            }
        }
    }
    for (n, b) in boxes.iter().enumerate() {
        let col = theme.data(n, op_color(n, accent));
        let on = live[n];
        let fill = if on {
            mix(theme.lcd, col, 0.35)
        } else {
            mix(theme.lcd, col, 0.08)
        };
        c.fill_with(RoundedRect::from_rect(*b, 3.0), fill);
        c.stroke_with(
            RoundedRect::from_rect(*b, 3.0),
            1.0,
            if on { col } else { mix(theme.lcd, col, 0.3) },
        );
        c.text(
            &TextRun::new(
                (n + 1).to_string(),
                pt(b.center().x, b.center().y + 3.2),
                9.0,
                if on {
                    theme.lcd_ink(theme.text)
                } else {
                    theme.lcd_dim()
                },
            )
            .align(Align::Center),
        );
        if alg.is_carrier(n) {
            // A bar under a carrier: it reaches the output.
            c.stroke_with(
                Line::new(pt(b.x0 + 2.0, b.y1 + 3.0), pt(b.x1 - 2.0, b.y1 + 3.0)),
                2.0,
                col,
            );
        }
        if n == atomik_devices::fm6_synth::FEEDBACK_OP {
            // The feedback loop: out of the right side, up and back in.
            let (x, y) = (b.x1, b.center().y);
            let mut path = BezPath::new();
            path.move_to(pt(x, y));
            path.line_to(pt(x + 6.0, y));
            path.line_to(pt(x + 6.0, b.y0 - 3.0));
            path.line_to(pt(b.center().x + 4.0, b.y0 - 3.0));
            path.line_to(pt(b.center().x + 4.0, b.y0));
            c.stroke_with(path, 1.0, mix(theme.lcd, col, 0.8));
        }
    }
}

fn paint_envelope<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    r: Rect,
    l: [f32; POINTS],
    t: [f32; POINTS],
    on: bool,
    color: Color,
) {
    lcd(c, theme, r);
    let col = if on {
        color
    } else {
        mix(theme.lcd, color, 0.35)
    };
    let inner = env_inner(r);
    c.stroke_with(
        Line::new(pt(inner.x0, inner.y1), pt(inner.x1, inner.y1)),
        0.5,
        theme.lcd_rule(),
    );
    let p = env_points(l, t, inner);
    let mut path = BezPath::new();
    path.move_to(p.start);
    for q in p.stage.iter().take(POINTS - 1) {
        path.line_to(*q);
    }
    path.line_to(p.hold_end);
    path.line_to(p.stage[POINTS - 1]);
    let mut fill = path.clone();
    fill.line_to(pt(p.stage[POINTS - 1].x, inner.y1));
    fill.line_to(pt(inner.x0, inner.y1));
    fill.close_path();
    c.fill_with(fill, col.with_alpha(0.16));
    c.stroke_with(path, 1.4, col);
    // The breakpoints, the handles of the drag; the start shares the height of the last.
    for (k, q) in p.stage.iter().enumerate() {
        c.fill_with(Circle::new(*q, 3.0), col);
        c.stroke_with(Circle::new(*q, 3.0), 0.8, theme.lcd);
        c.text(
            &TextRun::new(
                (k + 1).to_string(),
                pt(q.x, (q.y - 5.0).max(inner.y0 + 2.0)),
                6.5,
                theme.lcd_dim(),
            )
            .align(Align::Center),
        );
    }
    c.fill_with(Circle::new(p.start, 1.8), col.with_alpha(0.6));
}

/// How many routings the diagram steps through.
pub const fn algorithm_count() -> usize {
    ALGORITHM_COUNT
}
