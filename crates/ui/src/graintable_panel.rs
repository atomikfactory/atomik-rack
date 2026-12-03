//! The Graintable's rack panel: two slot columns, the live input with a big FREEZE button, the
//! grain, filter, pitch and spectral sections, the two envelopes drawn and draggable and the
//! LFOs. The rarely touched controls (the envelope knobs, voices, bend, the CV trims) are on the
//! back panel; the modulation matrix is the device's usual one.
//!
//! ```text
//! SLOT A                    MIX         SLOT B                    LIVE
//! [engine][source][table]   (mix)(lvl)  [engine][source][table]   [ FREEZE ]
//! (position)(transp)(pan)               (position)(transp)(pan)    (length)
//! GRAIN  [window](density)(size)(spray)(scan)(timing)(spread)(reverse)(limit)   PITCH SYNC
//! FILTER [on][mode](cutoff)(res)(key)(env)      PITCH (key)(fine)(random)   SPECTRAL (blur)(shift)
//! AMP ENV  +---------+  MOD ENV  +---------+  LFO 1 [wave](rate)   LFO 2 [wave](rate)
//!          | /\__    |           | /\__    |
//! ```
//!
//! **Engine-specific controls.** The controls that only some engines read are dimmed while no
//! slot uses an engine that reads them (the grain section needs a grain engine, the spectral
//! section a spectral one, the pitch range a pitch-sync one; a slot's table pick needs the
//! wavetable engine and its source pick one of the engines that read a source). A dimmed control
//! still works: the dimming only says it is not heard now.
//!
//! **The envelope displays.** Each draws its attack, decay, release and the sustain level. The
//! width of a stage is its time on the knob's own scale; the height of the decay breakpoint is
//! the sustain level. A drag of the attack or the release breakpoint sets that time (left and
//! right), a drag of the decay breakpoint sets the decay time and the sustain level together;
//! one undo step per drag, Escape puts the values of the press back and a double click puts the
//! breakpoint's params back to their defaults.

use crate::autolayout::{
    self, CONTENT_X, MARGIN_BOTTOM, MARGIN_TOP, PlacedControl, SOCKET_CELL, Section, TITLE_H,
};
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::theme::{Theme, mix};
use crate::widget::current_value;
use atomik_core::ParamDescriptor;
use atomik_device_sdk::{ControlKind, DeviceDescriptor, RACK_UNIT};
use atomik_model::RackDevice;
use vello::kurbo::{BezPath, Circle, Line, Point, Rect, RoundedRect};
use vello::peniko::Color;

/// Type id of the Graintable (it has its own panel, [`graintable_layout`]).
pub const GRAINTABLE_TYPE: &str = "atomik.graintable";

/// Pitch of the knobs of a row, and the width of a knob, a toggle and a choice cell.
const STEP: f64 = 52.0;
const KNOB_W: f64 = 48.0;
const TOGGLE_W: f64 = 44.0;
const CHOICE_W: f64 = 62.0;
/// Height of a row of choice cells.
const CHOICE_H: f64 = 36.0;
/// Gap between two sections of a shelf.
const GAP: f64 = 10.0;
/// Gap between two cells of a row.
const CELL_GAP: f64 = 4.0;
/// Width of a slot column: three choice cells.
const SLOT_W: f64 = 3.0 * CHOICE_W + 2.0 * 4.0;
/// Width of the MIX section: two knobs.
const MIX_W: f64 = 2.0 * STEP - CELL_GAP;
/// Size of the big FREEZE button.
const FREEZE: (f64, f64) = (100.0, CHOICE_H);
/// Width of an envelope display.
const ENV_W: f64 = 180.0;
/// Height of a shelf of knobs: a title and a row.
const SHELF_H: f64 = TITLE_H + autolayout::ROW_H;
/// Height of the top shelf: a title, a row of choices and a row of knobs.
const TOP_H: f64 = TITLE_H + CHOICE_H + 2.0 + autolayout::ROW_H;
/// Radius, in px, within which a press takes a breakpoint of an envelope.
pub const PICK_RADIUS: f64 = 9.0;
/// Fraction of the width of an envelope display the held stretch takes.
const HOLD_FRACTION: f64 = 0.22;
/// The engine numbers of `slot_a.engine` and `slot_b.engine`.
const ENGINE_GRAIN: f32 = 1.0;
const ENGINE_WAVETABLE: f32 = 2.0;
const ENGINE_SPECTRAL: f32 = 3.0;
const ENGINE_PSYNC: f32 = 4.0;

/// The two envelopes: the key prefix of their params and the title of their display.
pub const ENVELOPES: [(&str, &str); 2] = [("env.amp", "AMP ENV"), ("env.mod", "MOD ENV")];
/// The breakpoints of an envelope display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvPoint {
    /// The end of the attack (the time only).
    Attack,
    /// The end of the decay (the time and the sustain level).
    Decay,
    /// The end of the release (the time only).
    Release,
}

/// Geometry of the panel's extras (front, panel coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraintablePanel {
    /// The display of each envelope ([`ENVELOPES`] order).
    pub envelopes: [Rect; 2],
    /// The big FREEZE button.
    pub freeze: Rect,
    /// The engine-specific sections and picks the panel dims: the grain section, the spectral
    /// section, the pitch-sync range, and the table and source picks of slot A and slot B.
    pub grain: Rect,
    /// See [`Self::grain`].
    pub spectral: Rect,
    /// See [`Self::grain`].
    pub psync: Rect,
    /// The table pick of each slot.
    pub tables: [Rect; 2],
    /// The source pick of each slot.
    pub sources: [Rect; 2],
    /// Bit `n` is set when param `n` is placed on the back panel.
    pub back_mask: u128,
}

impl GraintablePanel {
    /// Whether param `index` is on the back panel.
    pub fn on_back(&self, index: usize) -> bool {
        index < 128 && self.back_mask >> index & 1 == 1
    }
}

/// The short label of a control (`None`: the generated one).
pub fn graintable_label(key: &str) -> Option<&'static str> {
    Some(match key {
        "slot_a.engine" | "slot_b.engine" => "Engine",
        "slot_a.source" | "slot_b.source" => "Source",
        "slot_a.table" | "slot_b.table" => "Table",
        "slot_a.position" | "slot_b.position" => "Position",
        "slot_a.transpose" | "slot_b.transpose" => "Transp.",
        "slot_a.pan" | "slot_b.pan" => "Pan",
        "mix" => "A / B",
        "master.level" => "Level",
        "live.length" => "Length",
        "live.freeze" => "FREEZE",
        "grain.window" => "Window",
        "grain.density" => "Density",
        "grain.size" => "Size",
        "grain.spray" => "Spray",
        "grain.scan" => "Scan",
        "grain.timing" => "Timing",
        "grain.spread" => "Spread",
        "grain.reverse" => "Reverse",
        "grain.limit" => "Limit",
        "psync.range" => "Range",
        "filter.enabled" => "On",
        "filter.mode" => "Mode",
        "filter.cutoff" => "Cutoff",
        "filter.resonance" => "Reson.",
        "filter.key_track" => "Key",
        "filter.env_amount" => "Env",
        "pitch.key_track" => "Key",
        "pitch.fine" => "Fine",
        "pitch.random" => "Random",
        "spectral.blur" => "Blur",
        "spectral.shift" => "Shift",
        "lfo1.wave" | "lfo2.wave" => "Wave",
        "lfo1.rate" | "lfo2.rate" => "Rate",
        "env.amp.attack" | "env.mod.attack" => "Attack",
        "env.amp.decay" | "env.mod.decay" => "Decay",
        "env.amp.sustain" | "env.mod.sustain" => "Sustain",
        "env.amp.release" | "env.mod.release" => "Release",
        "velocity.amp" => "Velocity",
        "voices" => "Voices",
        "bend.range" => "Bend",
        "wheel.spray" => "Wheel",
        "cv.pitch_amount" => "Pitch",
        "cv.position_amount" => "Position",
        "cv.cutoff_amount" => "Cutoff",
        "cv.level_amount" => "Level",
        _ => return None,
    })
}

/// The tooltip of a control: what it does, one short line. `None` for a key the device does not
/// have.
pub fn graintable_help(key: &str) -> Option<&'static str> {
    if let Some((_, field)) = key.split_once('.')
        && (key.starts_with("slot_a.") || key.starts_with("slot_b."))
    {
        return Some(match field {
            "engine" => {
                "What this slot plays: grains, a wavetable, spectral frames or pitch-synchronous grains"
            }
            "source" => {
                "The sound the grain, spectral and pitch sync engines read: the sample or the live input"
            }
            "table" => "The wavetable of the wavetable engine",
            "position" => "Where in the sound (or in the table) this slot plays from",
            "transpose" => "Transposes this slot, in semitones",
            "pan" => "Places this slot in the stereo field",
            _ => return None,
        });
    }
    Some(match key {
        "mix" => "Crossfades from slot A to slot B",
        "master.level" => "Output level",
        "live.length" => "How much of the live input the engines read: the last seconds it heard",
        "live.freeze" => {
            "Stops recording the live input: the notes keep playing what it held at that moment"
        }
        "grain.window" => "The shape of every grain's fade in and out",
        "grain.density" => "Grains started per second",
        "grain.size" => "How long a grain lasts, in milliseconds",
        "grain.spray" => "Random spread of the grain starts around the position",
        "grain.scan" => "How fast the position moves through the sound; 0 holds it still",
        "grain.timing" => "Randomness of the time between grains",
        "grain.spread" => "Pans each grain at random",
        "grain.reverse" => "The share of grains that play backwards",
        "grain.limit" => "Most grains a voice plays at once",
        "psync.range" => "How far a pitch-sync grain may move from the pitch of the source",
        "filter.enabled" => "Switches the filter on or off",
        "filter.mode" => "Low-pass, band-pass or high-pass",
        "filter.cutoff" => "Filter cutoff frequency",
        "filter.resonance" => "Filter resonance",
        "filter.key_track" => "How much the cutoff follows the key",
        "filter.env_amount" => "How far the mod envelope opens the cutoff",
        "pitch.key_track" => "How much the pitch follows the key",
        "pitch.fine" => "Fine tuning in cents",
        "pitch.random" => "Random detune of every grain, in cents",
        "spectral.blur" => "Smears the spectral frames over time",
        "spectral.shift" => "Shifts the spectrum up or down in Hz",
        "lfo1.wave" | "lfo2.wave" => "Shape of the LFO",
        "lfo1.rate" | "lfo2.rate" => "LFO speed in Hz",
        "env.amp.attack" => "Amp envelope attack time",
        "env.amp.decay" => "Amp envelope decay time",
        "env.amp.sustain" => "Amp envelope sustain level",
        "env.amp.release" => "Amp envelope release time",
        "env.mod.attack" => "Mod envelope attack time",
        "env.mod.decay" => "Mod envelope decay time",
        "env.mod.sustain" => "Mod envelope sustain level",
        "env.mod.release" => "Mod envelope release time",
        "velocity.amp" => "How much a harder key raises the level",
        "voices" => "Most notes sounding at once: the oldest is stolen past it",
        "bend.range" => "Pitch bend range each way in semitones",
        "wheel.spray" => "How far the mod wheel widens the spray",
        "cv.pitch_amount" => "How far the pitch CV moves the pitch",
        "cv.position_amount" => "How far the position CV moves both positions",
        "cv.cutoff_amount" => "How far the cutoff CV moves the cutoff",
        "cv.level_amount" => "How far the level CV moves the output level",
        _ => return None,
    })
}

fn slot_key(slot: usize, field: &str) -> String {
    format!("slot_{}.{field}", if slot == 0 { 'a' } else { 'b' })
}

/// The panel of `atomik.graintable`; the back holds the sockets, the envelope knobs and the
/// rarely touched controls.
pub fn graintable_layout(desc: &DeviceDescriptor) -> autolayout::PanelSpec {
    let mut spec = autolayout::auto_layout(desc);
    let index = |key: &str| desc.params.iter().position(|p| p.key == key);
    let mut front: Vec<PlacedControl> = Vec::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut back_controls: Vec<PlacedControl> = Vec::new();
    let mut back_sections: Vec<Section> = Vec::new();
    let mut back_mask = 0u128;
    let (x0, x1, y0) = (CONTENT_X.0, CONTENT_X.1, MARGIN_TOP);

    fn cell(kind: ControlKind) -> (f64, f64) {
        match kind {
            ControlKind::Toggle => (TOGGLE_W, 28.0),
            ControlKind::Choice | ControlKind::Display => (CHOICE_W, CHOICE_H),
            ControlKind::Fader => (36.0, autolayout::ROW_H),
            ControlKind::Knob => (KNOB_W, autolayout::ROW_H),
        }
    }
    let put = |list: &mut Vec<PlacedControl>, key: &str, x: f64, y: f64| -> (f64, Rect) {
        let Some(param) = index(key) else {
            return (0.0, Rect::ZERO);
        };
        let kind = autolayout::choose_widget(&desc.params[param]);
        let (w, h) = cell(kind);
        let rect = Rect::new(x, y, x + w, y + h);
        list.push(PlacedControl { param, kind, rect });
        (w, rect)
    };
    let section = |list: &mut Vec<Section>, label: &str, x: f64, y: f64, w: f64| {
        list.push(Section {
            label: label.to_string(),
            rect: Rect::new(x, y, x + w, y + TITLE_H),
        });
    };
    // A row of cells from `x`; returns the x after the last one (without the trailing gap).
    let row = |list: &mut Vec<PlacedControl>, keys: &[&str], x: f64, y: f64| -> f64 {
        let mut at = x;
        for key in keys {
            let (w, _) = put(list, key, at, y);
            at += w + CELL_GAP;
        }
        at - CELL_GAP
    };

    // The top shelf: slot A, the mix, slot B and the live input.
    let mut tables = [Rect::ZERO; 2];
    let mut sources = [Rect::ZERO; 2];
    let slot_x = [x0, x0 + SLOT_W + GAP + MIX_W + GAP];
    for (s, x) in slot_x.iter().enumerate() {
        section(
            &mut sections,
            if s == 0 { "SLOT A" } else { "SLOT B" },
            *x,
            y0,
            SLOT_W,
        );
        let top = y0 + TITLE_H;
        put(&mut front, &slot_key(s, "engine"), *x, top);
        sources[s] = put(&mut front, &slot_key(s, "source"), *x + CHOICE_W + 4.0, top).1;
        tables[s] = put(
            &mut front,
            &slot_key(s, "table"),
            *x + 2.0 * (CHOICE_W + 4.0),
            top,
        )
        .1;
        row(
            &mut front,
            &[
                &slot_key(s, "position"),
                &slot_key(s, "transpose"),
                &slot_key(s, "pan"),
            ]
            .map(String::as_str),
            *x,
            top + CHOICE_H + 2.0,
        );
    }
    let mix_x = x0 + SLOT_W + GAP;
    section(&mut sections, "MIX", mix_x, y0, MIX_W);
    row(
        &mut front,
        &["mix", "master.level"],
        mix_x,
        y0 + TITLE_H + CHOICE_H + 2.0,
    );
    let live_x = slot_x[1] + SLOT_W + GAP;
    section(&mut sections, "LIVE", live_x, y0, x1 - live_x);
    let freeze = Rect::new(
        live_x,
        y0 + TITLE_H,
        live_x + FREEZE.0.min(x1 - live_x),
        y0 + TITLE_H + FREEZE.1,
    );
    if let Some(param) = index("live.freeze") {
        front.push(PlacedControl {
            param,
            kind: ControlKind::Toggle,
            rect: freeze,
        });
    }
    put(
        &mut front,
        "live.length",
        live_x,
        y0 + TITLE_H + CHOICE_H + 2.0,
    );

    // The grain shelf: the window, the grain knobs and the pitch-sync range.
    let grain_y = y0 + TOP_H + 4.0;
    section(&mut sections, "GRAIN", x0, grain_y, 10.0);
    let grain_end = row(
        &mut front,
        &[
            "grain.window",
            "grain.density",
            "grain.size",
            "grain.spray",
            "grain.scan",
            "grain.timing",
            "grain.spread",
            "grain.reverse",
            "grain.limit",
        ],
        x0,
        grain_y + TITLE_H,
    );
    if let Some(s) = sections.last_mut() {
        s.rect = Rect::new(x0, grain_y, grain_end, grain_y + TITLE_H);
    }
    let grain = Rect::new(x0, grain_y, grain_end, grain_y + SHELF_H);
    let psync_x = grain_end + GAP;
    section(&mut sections, "PITCH SYNC", psync_x, grain_y, CHOICE_W);
    let psync = Rect::new(psync_x, grain_y, psync_x + CHOICE_W, grain_y + SHELF_H);
    put(&mut front, "psync.range", psync_x, grain_y + TITLE_H);

    // The filter, pitch and spectral shelf.
    let filter_y = grain_y + SHELF_H + 4.0;
    let filter_end = row(
        &mut front,
        &[
            "filter.enabled",
            "filter.mode",
            "filter.cutoff",
            "filter.resonance",
            "filter.key_track",
            "filter.env_amount",
        ],
        x0,
        filter_y + TITLE_H,
    );
    section(&mut sections, "FILTER", x0, filter_y, filter_end - x0);
    let pitch_x = filter_end + GAP;
    let pitch_end = row(
        &mut front,
        &["pitch.key_track", "pitch.fine", "pitch.random"],
        pitch_x,
        filter_y + TITLE_H,
    );
    section(
        &mut sections,
        "PITCH",
        pitch_x,
        filter_y,
        pitch_end - pitch_x,
    );
    let spec_x = pitch_end + GAP;
    let spec_end = row(
        &mut front,
        &["spectral.blur", "spectral.shift"],
        spec_x,
        filter_y + TITLE_H,
    );
    section(
        &mut sections,
        "SPECTRAL",
        spec_x,
        filter_y,
        spec_end - spec_x,
    );
    let spectral = Rect::new(spec_x, filter_y, spec_end, filter_y + SHELF_H);

    // The last shelf: the two envelope displays and the two LFOs.
    let env_y = filter_y + SHELF_H + 4.0;
    let mut envelopes = [Rect::ZERO; 2];
    for (n, (_, title)) in ENVELOPES.iter().enumerate() {
        let x = x0 + n as f64 * (ENV_W + GAP);
        section(&mut sections, title, x, env_y, ENV_W);
        envelopes[n] = Rect::new(x, env_y + TITLE_H, x + ENV_W, env_y + SHELF_H);
    }
    let mut lx = x0 + 2.0 * (ENV_W + GAP);
    for (n, title) in ["LFO 1", "LFO 2"].iter().enumerate() {
        let keys = [format!("lfo{}.wave", n + 1), format!("lfo{}.rate", n + 1)];
        let end = row(
            &mut front,
            &keys.each_ref().map(String::as_str),
            lx,
            env_y + TITLE_H,
        );
        section(&mut sections, title, lx, env_y, end - lx);
        lx = end + GAP;
    }
    let front_bottom = env_y + SHELF_H;

    // The back: the sockets on top, then the envelope knobs, the voice settings and the CV
    // trims.
    let back_groups = autolayout::back_groups(desc);
    let sockets_h = TITLE_H + SOCKET_CELL.1;
    let by = y0 + sockets_h + 8.0;
    let mut bx = x0;
    for (prefix, title) in [("env.amp", "AMP ENV"), ("env.mod", "MOD ENV")] {
        let mut keys: Vec<String> = ["attack", "decay", "sustain", "release"]
            .iter()
            .map(|f| format!("{prefix}.{f}"))
            .collect();
        if prefix == "env.amp" {
            keys.push("velocity.amp".to_string());
        }
        let end = row(
            &mut back_controls,
            &keys.iter().map(String::as_str).collect::<Vec<_>>(),
            bx,
            by + TITLE_H,
        );
        back_sections.push(Section {
            label: title.to_string(),
            rect: Rect::new(bx, by, end, by + TITLE_H),
        });
        bx = end + GAP;
    }
    let by2 = by + SHELF_H + 4.0;
    let voices_end = row(
        &mut back_controls,
        &["voices", "bend.range", "wheel.spray"],
        x0,
        by2 + TITLE_H,
    );
    back_sections.push(Section {
        label: "VOICES".to_string(),
        rect: Rect::new(x0, by2, voices_end, by2 + TITLE_H),
    });
    let cv_x = voices_end + GAP;
    let cv_end = row(
        &mut back_controls,
        &[
            "cv.pitch_amount",
            "cv.position_amount",
            "cv.cutoff_amount",
            "cv.level_amount",
        ],
        cv_x,
        by2 + TITLE_H,
    );
    back_sections.push(Section {
        label: "CV TRIM".to_string(),
        rect: Rect::new(cv_x, by2, cv_end, by2 + TITLE_H),
    });
    let back_bottom = by2 + SHELF_H;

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
    for t in tables.iter_mut().chain(sources.iter_mut()) {
        *t = shift(*t);
    }
    let (freeze, grain, spectral, psync) =
        (shift(freeze), shift(grain), shift(spectral), shift(psync));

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
    spec.graintable = Some(GraintablePanel {
        envelopes,
        freeze,
        grain,
        spectral,
        psync,
        tables,
        sources,
        back_mask,
    });
    spec
}

fn value(device: &RackDevice, desc: &DeviceDescriptor, key: &str) -> f32 {
    desc.param_by_key(key)
        .map_or(0.0, |p| current_value(device, p))
}

// ------------------------------------------------------------------ the envelope displays

/// The drawing area inside an envelope display.
pub fn env_inner(r: Rect) -> Rect {
    r.inset(-6.0)
}

/// The key of field `field` (`attack`, `decay`, `sustain`, `release`) of envelope `env`.
pub fn env_key(env: usize, field: &str) -> String {
    format!("{}.{field}", ENVELOPES[env.min(1)].0)
}

/// The values of an envelope as the params hold them: attack, decay, sustain, release.
pub fn env_values(device: &RackDevice, desc: &DeviceDescriptor, env: usize) -> [f32; 4] {
    ["attack", "decay", "sustain", "release"].map(|f| value(device, desc, &env_key(env, f)))
}

/// The four params of an envelope, in the order of [`env_values`].
fn env_params<'a>(desc: &'a DeviceDescriptor, env: usize) -> Option<[&'a ParamDescriptor; 4]> {
    let get = |f: &str| desc.param_by_key(&env_key(env, f));
    Some([
        get("attack")?,
        get("decay")?,
        get("sustain")?,
        get("release")?,
    ])
}

fn stage_width(inner: Rect) -> f64 {
    (inner.width() * (1.0 - HOLD_FRACTION) / 3.0).max(1.0)
}

/// Where the breakpoints of an envelope sit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvPoints {
    /// The start, at the bottom left.
    pub start: Point,
    /// The end of the attack, at full level.
    pub attack: Point,
    /// The end of the decay, at the sustain level.
    pub decay: Point,
    /// The end of the held stretch.
    pub hold_end: Point,
    /// The end of the release, at the bottom.
    pub release: Point,
}

/// The points of an envelope of values `v` (see [`env_values`]) in `inner`.
pub fn env_points(params: &[&ParamDescriptor; 4], v: [f32; 4], inner: Rect) -> EnvPoints {
    let sw = stage_width(inner);
    let hold = inner.width() * HOLD_FRACTION;
    let time = |k: usize| f64::from(params[k].to_normalized(v[k])).clamp(0.0, 1.0) * sw;
    let level = f64::from(params[2].to_normalized(v[2])).clamp(0.0, 1.0);
    let start = pt(inner.x0, inner.y1);
    let attack = pt(start.x + time(0), inner.y0);
    let decay = pt(attack.x + time(1), inner.y1 - level * inner.height());
    let hold_end = pt(decay.x + hold, decay.y);
    let release = pt(hold_end.x + time(3), inner.y1);
    EnvPoints {
        start,
        attack,
        decay,
        hold_end,
        release,
    }
}

/// The breakpoint of an envelope nearest to `at` within [`PICK_RADIUS`].
pub fn pick_point(p: &EnvPoints, at: Point) -> Option<EnvPoint> {
    [
        (EnvPoint::Attack, p.attack),
        (EnvPoint::Decay, p.decay),
        (EnvPoint::Release, p.release),
    ]
    .into_iter()
    .map(|(k, q)| (k, (q.x - at.x).hypot(q.y - at.y)))
    .filter(|(_, d)| *d <= PICK_RADIUS)
    .min_by(|a, b| a.1.total_cmp(&b.1))
    .map(|(k, _)| k)
}

/// The params `(key field, plain value)` breakpoint `point` takes when the pointer is at `at`.
/// The attack and the release take a time only, the decay a time and the sustain level.
pub fn moved(
    params: &[&ParamDescriptor; 4],
    v: [f32; 4],
    inner: Rect,
    point: EnvPoint,
    at: Point,
) -> Vec<(&'static str, f32)> {
    let sw = stage_width(inner);
    let pts = env_points(params, v, inner);
    let time = |k: usize, origin: f64| {
        let n = ((at.x - origin) / sw).clamp(0.0, 1.0) as f32;
        params[k].clamp(params[k].from_normalized(n))
    };
    match point {
        EnvPoint::Attack => vec![("attack", time(0, pts.start.x))],
        EnvPoint::Decay => {
            let level = ((inner.y1 - at.y) / inner.height().max(1.0)).clamp(0.0, 1.0);
            let sustain = params[2].clamp(params[2].from_normalized(level as f32));
            vec![("decay", time(1, pts.attack.x)), ("sustain", sustain)]
        }
        EnvPoint::Release => vec![("release", time(3, pts.hold_end.x))],
    }
}

/// The params breakpoint `point` sets, with their defaults (a double click puts them back).
pub fn point_defaults(params: &[&ParamDescriptor; 4], point: EnvPoint) -> Vec<(&'static str, f32)> {
    match point {
        EnvPoint::Attack => vec![("attack", params[0].default)],
        EnvPoint::Decay => vec![("decay", params[1].default), ("sustain", params[2].default)],
        EnvPoint::Release => vec![("release", params[3].default)],
    }
}

/// The descriptors of envelope `env`, for the pointer handling.
pub fn env_descriptors(desc: &DeviceDescriptor, env: usize) -> Option<[&ParamDescriptor; 4]> {
    env_params(desc, env)
}

// ------------------------------------------------------------------ dimming

/// The rectangles the panel dims for the engines the two slots have now: what no slot would
/// use. A dimmed control still works.
pub fn dimmed(panel: &GraintablePanel, device: &RackDevice, desc: &DeviceDescriptor) -> Vec<Rect> {
    let engines = [
        value(device, desc, "slot_a.engine").round(),
        value(device, desc, "slot_b.engine").round(),
    ];
    let any = |e: f32| engines.contains(&e);
    let mut out = Vec::new();
    if !any(ENGINE_GRAIN) {
        out.push(panel.grain);
    }
    if !any(ENGINE_SPECTRAL) {
        out.push(panel.spectral);
    }
    if !any(ENGINE_PSYNC) {
        out.push(panel.psync);
    }
    for (s, e) in engines.iter().enumerate() {
        if *e != ENGINE_WAVETABLE {
            out.push(panel.tables[s]);
        }
        // Only the grain, spectral and pitch-sync engines read a source.
        if ![ENGINE_GRAIN, ENGINE_SPECTRAL, ENGINE_PSYNC].contains(e) {
            out.push(panel.sources[s]);
        }
    }
    out
}

// ------------------------------------------------------------------ painting

fn lcd<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), theme.lcd);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.5), 3.5),
        1.0,
        theme.ink.with_alpha(0.07),
    );
}

/// Draws the panel's extras: the big FREEZE button's frame, the envelope displays and the
/// dimming of the controls no engine uses (drawn last, over the controls).
pub(crate) fn paint_panel<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    panel: &GraintablePanel,
    device: &RackDevice,
    desc: &DeviceDescriptor,
    accent: Color,
) {
    // The FREEZE button: a plate round the toggle that lights while the input is held.
    let frozen = value(device, desc, "live.freeze") >= 0.5;
    let plate = RoundedRect::from_rect(panel.freeze, 4.0);
    if frozen {
        c.fill_with(plate, accent.with_alpha(0.2));
    }
    c.stroke_with(
        plate,
        if frozen { 1.6 } else { 1.0 },
        if frozen { accent } else { theme.section_line },
    );
    for (n, r) in panel.envelopes.iter().enumerate() {
        if let Some(params) = env_params(desc, n) {
            let v = env_values(device, desc, n);
            paint_envelope(c, theme, *r, &params, v, accent);
        }
    }
    for r in dimmed(panel, device, desc) {
        c.fill_with(
            RoundedRect::from_rect(r.inflate(2.0, 1.0), 3.0),
            Color::BLACK.with_alpha(0.42),
        );
    }
}

fn paint_envelope<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    r: Rect,
    params: &[&ParamDescriptor; 4],
    v: [f32; 4],
    color: Color,
) {
    lcd(c, theme, r);
    let inner = env_inner(r);
    c.stroke_with(
        Line::new(pt(inner.x0, inner.y1), pt(inner.x1, inner.y1)),
        0.5,
        theme.section_line,
    );
    let p = env_points(params, v, inner);
    let mut path = BezPath::new();
    path.move_to(p.start);
    path.line_to(p.attack);
    path.line_to(p.decay);
    path.line_to(p.hold_end);
    path.line_to(p.release);
    let mut fill = path.clone();
    fill.line_to(pt(inner.x0, inner.y1));
    fill.close_path();
    c.fill_with(fill, color.with_alpha(0.16));
    c.stroke_with(path, 1.4, color);
    for (label, q) in [("A", p.attack), ("D", p.decay), ("R", p.release)] {
        c.fill_with(Circle::new(q, 3.0), color);
        c.stroke_with(Circle::new(q, 3.0), 0.8, theme.lcd);
        c.text(
            &TextRun::new(
                label,
                pt(q.x, (q.y - 5.0).max(inner.y0 + 2.0)),
                6.5,
                mix(theme.lcd, theme.text_muted, 0.9),
            )
            .align(Align::Center),
        );
    }
}
