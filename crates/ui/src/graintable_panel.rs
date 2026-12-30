//! The Graintable's rack panel: two slot columns, the live input with a big FREEZE button, a
//! position view for each slot, the grain, filter, pitch and spectral sections, the two
//! envelopes drawn and draggable and the LFOs. The rarely touched controls (the envelope knobs,
//! voices, bend, the CV trims) are on the back panel; the modulation matrix is the device's usual
//! one.
//!
//! ```text
//! SLOT A                    MIX         SLOT B                    LIVE
//! [engine][source][table]   (mix)(lvl)  [engine][source][table]   [ FREEZE ]
//! (position)(transp)(pan)               (position)(transp)(pan)    (length)
//! VIEW A                                VIEW B
//! +-----------------------------------+ +-----------------------------------+
//! |  .||.   .|||||.     |spray|  .|||. | |  the frames of the table, one each |
//! +-----------------------------------+ +-----------------------------------+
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
//!
//! **The position views.** Each slot shows what its engine reads, and where. A grain, spectral or
//! pitch-sync engine that reads the **sample** shows its waveform (the window of the first zone,
//! from the peaks of its asset that the app fed the view with, or the built-in source); one that
//! reads the **live input** shows the peaks of its recent audio, the oldest at the left and the
//! newest at the right, over the length the `live.length` knob sets. The **wavetable** engine
//! shows the frames of its table side by side (the position is the frame), the ones the position
//! lies between lit. Over the first two: the **position** (a line with a triangle), the **spray**
//! band centred on it (the spray is its width, as a fraction of the window) and, for the grain
//! engine, the **grain size** as a bar from the position (its length against the length of the
//! window, with the size in ms written over it). A press or a drag on a view sets the slot's
//! position to the place under the pointer, rounded to a tenth of a percent, as one undo step;
//! Escape puts the value of the press back. The markers show the knobs: the modulation moves the
//! sound, not the drawing. A slot whose engine is off dims its view.

use crate::autolayout::{
    self, CONTENT_X, MARGIN_BOTTOM, MARGIN_TOP, PlacedControl, SOCKET_CELL, Section, TITLE_H,
};
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::granular_panel::{GrainInfo, SampleInfo, paint_zone_wave};
use crate::theme::{Theme, mix};
use crate::widget::current_value;
use atomik_core::ParamDescriptor;
use atomik_device_sdk::{ControlKind, DeviceDescriptor, RACK_UNIT};
use atomik_devices::graintable::{LIVE_BIN_MS, LIVE_BINS};
use atomik_dsp::grain::default_source;
use atomik_dsp::wavetable::{FRAMES, TABLE_COUNT, TABLE_NAMES, display_frame};
use atomik_model::RackDevice;
use std::sync::OnceLock;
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
/// Height of a position view, below its title.
const VIEW_H: f64 = 46.0;
/// Height of the shelf of the two views: a title and the views.
const VIEW_SHELF_H: f64 = TITLE_H + VIEW_H;
/// Margin between the frame of a view and what it draws.
const VIEW_INSET: f64 = 6.0;
/// Points of the curve of one frame of a table in the view.
const FRAME_POINTS: usize = 24;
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
    /// The position view of each slot (see [`view_track`]).
    pub views: [Rect; 2],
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

    // The views shelf: what each slot reads, side by side across the panel.
    let view_y = y0 + TOP_H + 4.0;
    let view_w = (x1 - x0 - GAP) / 2.0;
    let mut views = [Rect::ZERO; 2];
    for (s, view) in views.iter_mut().enumerate() {
        let x = x0 + s as f64 * (view_w + GAP);
        section(
            &mut sections,
            if s == 0 { "VIEW A" } else { "VIEW B" },
            x,
            view_y,
            view_w,
        );
        *view = Rect::new(x, view_y + TITLE_H, x + view_w, view_y + VIEW_SHELF_H);
    }

    // The grain shelf: the window, the grain knobs and the pitch-sync range.
    let grain_y = view_y + VIEW_SHELF_H + 4.0;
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
    for t in tables
        .iter_mut()
        .chain(sources.iter_mut())
        .chain(views.iter_mut())
    {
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
        views,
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
fn env_params(desc: &DeviceDescriptor, env: usize) -> Option<[&ParamDescriptor; 4]> {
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
        // A slot that is off plays nothing: its view is dimmed.
        if *e < ENGINE_GRAIN {
            out.push(panel.views[s]);
        }
    }
    out
}

// ------------------------------------------------------------------ the position views

/// What a slot's position view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    /// The slot is off.
    Off,
    /// The waveform of the loaded sample (or of the built-in source).
    Sample,
    /// The peaks of the live input.
    Live,
    /// The frames of a factory table (its index).
    Table(usize),
}

/// A slot's view: what it shows and whether the grain size is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotView {
    /// What the view shows.
    pub kind: ViewKind,
    /// The grain engine's size bar is drawn (only the grain engine reads `grain.size`).
    pub size: bool,
}

/// What the view of slot `slot` (0 or 1) shows for the device's params now.
pub fn slot_view(device: &RackDevice, desc: &DeviceDescriptor, slot: usize) -> SlotView {
    let engine = value(device, desc, &slot_key(slot, "engine")).round();
    let live = value(device, desc, &slot_key(slot, "source")).round() >= 1.0;
    let reads = |live: bool| {
        if live {
            ViewKind::Live
        } else {
            ViewKind::Sample
        }
    };
    let kind = if engine == ENGINE_WAVETABLE {
        let table = value(device, desc, &slot_key(slot, "table"))
            .round()
            .max(0.0) as usize;
        ViewKind::Table(table.min(TABLE_COUNT - 1))
    } else if [ENGINE_GRAIN, ENGINE_SPECTRAL, ENGINE_PSYNC].contains(&engine) {
        reads(live)
    } else {
        ViewKind::Off
    };
    SlotView {
        kind,
        size: engine == ENGINE_GRAIN,
    }
}

/// The frame of a view without its margin: what it draws in.
pub fn view_inner(view: Rect) -> Rect {
    Rect::new(
        view.x0 + VIEW_INSET,
        view.y0 + VIEW_INSET,
        view.x1 - VIEW_INSET,
        view.y1 - VIEW_INSET,
    )
}

/// The span of a view that the position `0..=1` runs over: the left edge is 0, the right edge 1.
/// A table's frames are cells with the frame at their middle, so its span stops half a cell
/// short of each edge of the drawing.
pub fn view_track(view: Rect, kind: ViewKind) -> Rect {
    let inner = view_inner(view);
    match kind {
        ViewKind::Table(_) => {
            let half = inner.width() / FRAMES as f64 / 2.0;
            Rect::new(inner.x0 + half, inner.y0, inner.x1 - half, inner.y1)
        }
        _ => inner,
    }
}

/// The position `0..=1` at x `x` of a view, rounded to a tenth of a percent (so a drag does not
/// flood the document with commands). Points outside the span give 0 or 1.
pub fn view_position_at(view: Rect, kind: ViewKind, x: f64) -> f32 {
    let track = view_track(view, kind);
    let f = ((x - track.x0) / track.width().max(1.0)).clamp(0.0, 1.0);
    ((f * 1000.0).round() / 1000.0) as f32
}

/// The x of position `position` in a view.
pub fn view_x(view: Rect, kind: ViewKind, position: f32) -> f64 {
    let track = view_track(view, kind);
    track.x0 + f64::from(position.clamp(0.0, 1.0)) * track.width()
}

/// The edges of the spray band round `position`, as fractions of the window: the spray is its
/// width, kept inside the window.
pub fn spray_band(position: f32, spray: f32) -> (f32, f32) {
    let half = spray.clamp(0.0, 1.0) * 0.5;
    (
        (position - half).clamp(0.0, 1.0),
        (position + half).clamp(0.0, 1.0),
    )
}

/// The length of the window a view shows, in ms: the sample's window (the built-in source's
/// when the device has no zone; `None` for a zone whose pool entry is missing), the live length,
/// no window for a table.
pub fn window_ms(
    kind: ViewKind,
    sample: Option<&SampleInfo>,
    has_zone: bool,
    live_ms: f32,
) -> Option<f32> {
    match kind {
        ViewKind::Sample if !has_zone => Some(builtin_ms()),
        ViewKind::Sample => sample.map(|s| (s.seconds * 1000.0) as f32),
        ViewKind::Live => Some(live_ms),
        _ => None,
    }
}

/// The length of the built-in source, in ms (measured once from the device's own arithmetic).
fn builtin_ms() -> f32 {
    static MS: OnceLock<f32> = OnceLock::new();
    *MS.get_or_init(|| default_source(48_000.0).len() as f32 / 48.0)
}

/// The share of the window a grain of `size_ms` covers, `0..=1`.
pub fn grain_fraction(size_ms: f32, window_ms: f32) -> f32 {
    if window_ms > 0.0 {
        (size_ms / window_ms).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The peaks of the live window over `columns` columns, the oldest sound at the first: the
/// window is the newest `live_ms` of `bins` (the newest at the end, [`LIVE_BIN_MS`] each); what
/// the input has not filled yet is silence.
pub fn live_columns(bins: &[f32], live_ms: f32, columns: usize) -> Vec<f32> {
    let want = ((live_ms / LIVE_BIN_MS).ceil().max(1.0) as usize).min(LIVE_BINS);
    let have = bins.len().min(want);
    let pad = want - have;
    let newest = &bins[bins.len() - have..];
    (0..columns)
        .map(|c| {
            let from = c * want / columns.max(1);
            let to = ((c + 1) * want / columns.max(1)).max(from + 1).min(want);
            (from..to)
                .filter_map(|i| i.checked_sub(pad).and_then(|j| newest.get(j)))
                .fold(0.0f32, |m, p| if p.is_finite() { m.max(*p) } else { m })
        })
        .collect()
}

/// The curves of the frames of factory table `table`, one per frame, made once.
fn table_frames(table: usize) -> &'static [[f32; FRAME_POINTS]] {
    static CACHE: [OnceLock<Vec<[f32; FRAME_POINTS]>>; TABLE_COUNT] =
        [const { OnceLock::new() }; TABLE_COUNT];
    CACHE[table.min(TABLE_COUNT - 1)].get_or_init(|| {
        (0..FRAMES)
            .map(|f| {
                let mut curve = [0.0; FRAME_POINTS];
                display_frame(table, f as f32 / (FRAMES - 1) as f32, &mut curve);
                curve
            })
            .collect()
    })
}

/// The name of factory table `table`.
fn table_name(table: usize) -> &'static str {
    TABLE_NAMES[table.min(TABLE_COUNT - 1)]
}

// ------------------------------------------------------------------ painting

fn lcd<C: Canvas + ?Sized>(c: &mut C, theme: &Theme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 3.0), theme.lcd);
    c.stroke_with(
        RoundedRect::from_rect(r.inset(-0.5), 3.5),
        1.0,
        theme.ink.with_alpha(0.07),
    );
    crate::skin_paint::frame(c, theme, r);
}

/// Draws the panel's extras: the big FREEZE button's frame, the position views, the envelope
/// displays and the dimming of the controls no engine uses (drawn last, over the controls).
pub(crate) fn paint_panel<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    panel: &GraintablePanel,
    device: &RackDevice,
    desc: &DeviceDescriptor,
    accent: Color,
    grain: &GrainInfo<'_>,
) {
    for (s, r) in panel.views.iter().enumerate() {
        let color = theme.data(s, accent);
        paint_view(c, theme, *r, device, desc, s, color, grain);
    }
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
            paint_envelope(c, theme, *r, &params, v, theme.data(n, accent));
        }
    }
    for r in dimmed(panel, device, desc) {
        c.fill_with(
            RoundedRect::from_rect(r.inflate(2.0, 1.0), 3.0),
            theme.veil(),
        );
    }
}

/// One slot's position view: the source, the spray band, the grain size and the position.
#[allow(clippy::too_many_arguments)]
fn paint_view<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    r: Rect,
    device: &RackDevice,
    desc: &DeviceDescriptor,
    slot: usize,
    accent: Color,
    grain: &GrainInfo<'_>,
) {
    lcd(c, theme, r);
    let view = slot_view(device, desc, slot);
    let inner = view_inner(r);
    let position = value(device, desc, &slot_key(slot, "position")).clamp(0.0, 1.0);
    let muted = mix(theme.lcd, theme.lcd_dim(), 0.9);
    let x_of = |f: f32| view_x(r, view.kind, f);
    let mut caption = None;
    match view.kind {
        ViewKind::Off => {}
        ViewKind::Sample => {
            // The spray band first, the waveform over it.
            paint_spray(c, device, desc, r, view.kind, position, accent);
            let zone = device.zones.first();
            paint_zone_wave(c, theme, inner, zone, grain.peaks, accent);
            caption = Some(match (zone, grain.sample) {
                (Some(_), Some(s)) => {
                    TextRun::verbatim(s.name.clone(), pt(r.x0 + 8.0, r.y1 - 4.0), 7.5, muted)
                }
                _ => TextRun::new("Built-in source", pt(r.x0 + 8.0, r.y1 - 4.0), 7.5, muted),
            });
        }
        ViewKind::Live => {
            paint_spray(c, device, desc, r, view.kind, position, accent);
            let live_ms = value(device, desc, "live.length");
            paint_live(c, theme, inner, grain.live, live_ms, accent);
            caption = Some(TextRun::new(
                "Live input",
                pt(r.x0 + 8.0, r.y1 - 4.0),
                7.5,
                muted,
            ));
        }
        ViewKind::Table(table) => {
            paint_frames(c, theme, r, table, position, accent);
            caption = Some(TextRun::verbatim(
                table_name(table),
                pt(r.x0 + 8.0, r.y1 - 4.0),
                7.5,
                muted,
            ));
        }
    }
    if view.kind == ViewKind::Off {
        return;
    }
    // The grain size: a bar from the position, as long as a grain is against the window.
    if view.size {
        let size = value(device, desc, "grain.size");
        let live_ms = value(device, desc, "live.length");
        let has_zone = !device.zones.is_empty();
        if let Some(window) = window_ms(view.kind, grain.sample, has_zone, live_ms) {
            let x0 = x_of(position);
            let x1 = x_of((position + grain_fraction(size, window)).min(1.0)).max(x0 + 2.0);
            let y = inner.y1 - 1.5;
            c.stroke_with(
                Line::new(pt(x0, y), pt(x1, y)),
                2.0,
                theme.lcd_ink(theme.ink).with_alpha(0.55),
            );
        }
        c.text(
            &TextRun::new(
                format!("{} ms", size.round() as i32),
                pt(r.x1 - 8.0, r.y0 + 9.0),
                7.5,
                muted,
            )
            .align(Align::End),
        );
    }
    // The position: a line with a triangle on top.
    let x = x_of(position).round() + 0.5;
    c.stroke_with(
        Line::new(pt(x, inner.y0 + 4.0), pt(x, inner.y1)),
        1.5,
        theme.lift(accent, 0.3),
    );
    let mut tri = BezPath::new();
    tri.move_to(pt(x - 4.0, inner.y0));
    tri.line_to(pt(x + 4.0, inner.y0));
    tri.line_to(pt(x, inner.y0 + 5.0));
    tri.close_path();
    c.fill_with(tri, theme.lift(accent, 0.3));
    if let Some(text) = caption {
        c.text(&text);
    }
    c.text(
        &TextRun::new(
            format!("{} %", (position * 100.0).round() as i32),
            pt(r.x1 - 8.0, r.y1 - 4.0),
            7.5,
            muted,
        )
        .align(Align::End),
    );
}

/// The spray band round the position, over the whole height of the view.
fn paint_spray<C: Canvas + ?Sized>(
    c: &mut C,
    device: &RackDevice,
    desc: &DeviceDescriptor,
    r: Rect,
    kind: ViewKind,
    position: f32,
    accent: Color,
) {
    let spray = value(device, desc, "grain.spray");
    if spray <= 0.0 {
        return;
    }
    let inner = view_inner(r);
    let (lo, hi) = spray_band(position, spray);
    let (x0, x1) = (view_x(r, kind, lo), view_x(r, kind, hi));
    c.fill_with(
        Rect::new(x0, inner.y0, x1.max(x0 + 1.0), inner.y1),
        accent.with_alpha(0.16),
    );
}

/// The peaks of the live input, the oldest at the left, as a mirrored bar chart.
fn paint_live<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    area: Rect,
    bins: &[f32],
    live_ms: f32,
    accent: Color,
) {
    let cy = area.center().y;
    let half = area.height() * 0.5 - 2.0;
    c.stroke_with(
        Line::new(pt(area.x0, cy.round() + 0.5), pt(area.x1, cy.round() + 0.5)),
        0.5,
        theme.lcd_rule(),
    );
    let columns = area.width().floor().max(1.0) as usize;
    let peaks = live_columns(bins, live_ms, columns);
    let mut path = BezPath::new();
    let y_of = |v: f32, sign: f64| cy - sign * f64::from(v).min(1.0) * half;
    for (i, p) in peaks.iter().enumerate() {
        let at = pt(area.x0 + i as f64 + 0.5, y_of(*p, 1.0));
        if i == 0 {
            path.move_to(at);
        } else {
            path.line_to(at);
        }
    }
    for (i, p) in peaks.iter().enumerate().rev() {
        path.line_to(pt(area.x0 + i as f64 + 0.5, y_of(*p, -1.0)));
    }
    path.close_path();
    c.fill_with(path, accent.with_alpha(0.62));
}

/// The frames of a table side by side, the two the position lies between lit, the nearer brighter.
fn paint_frames<C: Canvas + ?Sized>(
    c: &mut C,
    theme: &Theme,
    r: Rect,
    table: usize,
    position: f32,
    accent: Color,
) {
    let kind = ViewKind::Table(table);
    let (inner, track) = (view_inner(r), view_track(r, kind));
    let cell = inner.width() / FRAMES as f64;
    let mid = inner.center().y;
    let amp = inner.height() * 0.5 - 3.0;
    let at = f64::from(position.clamp(0.0, 1.0)) * (FRAMES - 1) as f64;
    let base = mix(theme.lcd, theme.lcd_dim(), 0.45);
    for (f, curve) in table_frames(table).iter().enumerate() {
        let centre = track.x0 + f as f64 / (FRAMES - 1) as f64 * track.width();
        let near = (1.0 - (f as f64 - at).abs()).clamp(0.0, 1.0);
        let color = mix(base, accent, near as f32);
        let mut path = BezPath::new();
        for (i, v) in curve.iter().enumerate() {
            let x = centre - cell * 0.4 + (i as f64 / (FRAME_POINTS - 1) as f64) * cell * 0.8;
            let y = mid - f64::from(*v).clamp(-1.0, 1.0) * amp;
            if i == 0 {
                path.move_to(pt(x, y));
            } else {
                path.line_to(pt(x, y));
            }
        }
        c.stroke_with(path, 0.9 + near * 0.8, color);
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
        theme.lcd_rule(),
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
                mix(theme.lcd, theme.lcd_dim(), 0.9),
            )
            .align(Align::Center),
        );
    }
}
