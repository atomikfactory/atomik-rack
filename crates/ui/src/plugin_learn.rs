//! The Learn strip of a plugin editor window: a thin band, drawn by the app, that picks what a
//! touch on a control of the plugin's own interface does.
//!
//! ```text
//! Test Synth  [LEARN AUTOMATION] [LEARN MIDI]  Cutoff: lane shown   [<] Warm Pad [>]      [×]
//! ```
//!
//! **Presets.** A plugin that offers presets (CLAP presets, preset files, the program lists of a
//! VST3 plugin) gets `[<] name [>]` at the right of the status text: the arrows load the previous
//! and the next preset ([`UiAction::StepPluginPreset`]) and the name opens the list of presets
//! ([`UiAction::OpenPluginPresets`]). The status text keeps at least [`MIN_STATUS_W`]; on a strip
//! too narrow for that the name goes first, then the arrows.
//!
//! **Bypass.** A plugin gets a BYPASS toggle after the Learn buttons: it switches the plugin's
//! own `bypass` param (one undo step, like the switch of any device). On a narrow strip the
//! preset name goes first, then the preset arrows, then BYPASS, so the status text keeps its
//! room. The name opens the list as a pop-up under the strip ([`crate::PluginPresetPopup`]).
//!
//! **A/B.** A plugin that can be compared gets an `A|B` toggle left of the preset buttons (at the
//! right end of the room when it has none): it switches the device between its two settings slots
//! ([`UiAction::DeviceAb`]) and lights the live one. On a narrow strip the toggle goes right
//! after the preset name, before the preset arrows and BYPASS.
//!
//! **Pick before touching.** At most one of the two toggles is armed. With LEARN AUTOMATION, the
//! next control the user moves in the plugin shows its automation lane in the arrangement (an
//! empty lane is added when it has none); with LEARN MIDI, that control is armed as the MIDI
//! learn target and the next hardware control moved is mapped to it. The mode stays armed for the
//! next touch; a click on the lit button, the `×` or Esc in the main window disarms it.
//!
//! **Docking.** Beside the Learn buttons the strip carries the buttons that move the editor
//! between its own window and the app window: DOCK IN APP while it has a window of its own (where
//! the system can show it inside the app window), POP OUT and CLOSE while it sits in the app
//! window, where the strip is the title bar of the frame. A plugin that stopped is said so there.
//!
//! The strip owns nothing: the host gives it the state ([`PluginLearnStrip::set_state`]) and
//! acts on the [`UiAction::PluginLearn`] it returns. The same view is drawn in the window's strip
//! and, as the fallback where a window cannot have one, in the parameter pane.

use crate::action::{AbRequest, AbSide, UiAction};
use crate::canvas::{Align, Canvas, TextRun};
use crate::event::{PointerButton, UiEvent};
use crate::i18n::tf;
use crate::paint::fit_label_raw;
use crate::seq_paint::{self as sp, SeqTheme};
use crate::theme::Theme;
use crate::tooltip::Help;
use atomik_model::{Command, DeviceKey};
use vello::kurbo::{Affine, Point, Rect};

/// The height of the strip (logical pixels).
pub const STRIP_HEIGHT: f64 = 28.0;
const PAD: f64 = 8.0;
const NAME_W: f64 = 140.0;
const AUTO_W: f64 = 132.0;
const MIDI_W: f64 = 100.0;
const BYPASS_W: f64 = 64.0;
const AB_W: f64 = 40.0;
const GAP: f64 = 6.0;
const BTN_H: f64 = 20.0;
const CLOSE_W: f64 = 22.0;
const DOCK_W: f64 = 92.0;
const POP_W: f64 = 72.0;
const SHUT_W: f64 = 56.0;
const GRIP_W: f64 = 16.0;
const FONT: f32 = 10.5;
/// The width of a preset arrow.
const ARROW_W: f64 = 20.0;
/// The narrowest and the widest the preset name gets.
const PRESET_NAME_MIN: f64 = 70.0;
const PRESET_NAME_MAX: f64 = 150.0;
/// The room the status text keeps before the preset buttons take any.
pub const MIN_STATUS_W: f64 = 110.0;

/// What a touch on a control of the plugin's own window does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PluginLearnMode {
    /// Show the touched param's automation lane (adding an empty one when it has none).
    Automation,
    /// Arm the touched param as the MIDI learn target.
    Midi,
}

/// What the strip last has to say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum PluginLearnStatus {
    /// Nothing was touched since the mode was armed.
    #[default]
    Waiting,
    /// The lane of this param is shown.
    LaneShown(String),
    /// This param has no lane to show (a device inside a container, say).
    NoLane(String),
    /// This param waits for a hardware control.
    MoveHardware(String),
    /// This param was mapped to the source described.
    Mapped {
        /// The param's name.
        param: String,
        /// The source (`CC 21 ch 1`).
        source: String,
    },
    /// The control touched is not one of the plugin's automatable params.
    NotAutomatable,
}

/// The presets of the plugin as the strip shows them (only for a plugin that offers some).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginPresetsUi {
    /// The name of the preset loaded last, when it is one of the list.
    pub name: Option<String>,
}

/// The buttons of the preset group of the strip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresetRects {
    /// The `<` button (previous preset).
    pub prev: Rect,
    /// The name button that opens the list; dropped on a narrow strip.
    pub name: Option<Rect>,
    /// The `>` button (next preset).
    pub next: Rect,
}

/// What the strip shows for one plugin window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLearnState {
    /// The plugin's presets, `None` when it offers none (the strip has no preset buttons).
    pub presets: Option<PluginPresetsUi>,
    /// Whether the plugin is bypassed; `None` when the device has no bypass (the strip has no
    /// BYPASS button).
    pub bypassed: Option<bool>,
    /// The live A/B settings slot; `None` for a plugin that cannot be compared (the strip has no
    /// A|B toggle).
    pub ab: Option<AbSide>,
    /// The plugin device (path key).
    pub device: DeviceKey,
    /// The plugin's name, drawn as it is.
    pub plugin: String,
    /// The armed mode, if any.
    pub mode: Option<PluginLearnMode>,
    /// What happened last.
    pub status: PluginLearnStatus,
}

/// What the strip offers for where the editor is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginDockUi {
    /// No docking buttons (the parameter pane, or a system that cannot dock).
    #[default]
    Hidden,
    /// The editor has a window of its own and can move into the app window.
    CanDock,
    /// The editor sits in the app window.
    Docked,
    /// The editor sits in the app window and its plugin stopped.
    Stopped,
}

/// What is under a point of the strip of a docked editor, for the frame's own gestures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockStripHit {
    /// A button (it acts through [`PluginLearnStrip::handle`]).
    Button,
    /// The grip that resizes the frame.
    Grip,
    /// The rest of the title bar, which moves the frame.
    Bar,
}

/// A button of the docking part of the strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginDockRequest {
    /// Move the editor into the app window.
    Dock,
    /// Move the editor out into a window of its own.
    PopOut,
    /// Close the editor.
    Close,
}

/// What the strip asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginLearnRequest {
    /// Arm this mode, or disarm it when it is the armed one.
    Toggle(PluginLearnMode),
    /// Disarm whatever is armed.
    Off,
}

impl PluginLearnState {
    /// The status line in the interface language.
    pub fn status_text(&self) -> String {
        match &self.status {
            PluginLearnStatus::Waiting => match self.mode {
                None => crate::i18n::tr(
                    "Pick LEARN AUTOMATION or LEARN MIDI, then touch a control in the plugin",
                )
                .into_owned(),
                Some(PluginLearnMode::Automation) => {
                    crate::i18n::tr("Touch a control in the plugin to show its lane").into_owned()
                }
                Some(PluginLearnMode::Midi) => {
                    crate::i18n::tr("Touch a control in the plugin to map it to MIDI").into_owned()
                }
            },
            PluginLearnStatus::LaneShown(p) => tf("{param}: lane shown", &[("param", p)]),
            PluginLearnStatus::NoLane(p) => tf("{param}: no automation lane here", &[("param", p)]),
            PluginLearnStatus::MoveHardware(p) => {
                tf("{param}: move a hardware control", &[("param", p)])
            }
            PluginLearnStatus::Mapped { param, source } => {
                format!("{param} \u{2190} {source}")
            }
            PluginLearnStatus::NotAutomatable => {
                crate::i18n::tr("This control is not automatable").into_owned()
            }
        }
    }
}

/// The Learn strip. See the module documentation.
#[derive(Debug)]
pub struct PluginLearnStrip {
    st: SeqTheme,
    bounds: Rect,
    scale: f64,
    state: PluginLearnState,
    dock: PluginDockUi,
    hover: Option<Point>,
    repaint: bool,
}

impl PluginLearnStrip {
    /// A strip with nothing armed; call [`Self::set_bounds`] and [`Self::set_state`].
    pub fn new(theme: Theme) -> Self {
        Self {
            st: SeqTheme::from_theme(&theme),
            bounds: Rect::new(0.0, 0.0, 640.0, STRIP_HEIGHT),
            scale: 1.0,
            state: PluginLearnState {
                presets: None,
                bypassed: None,
                ab: None,
                device: DeviceKey(String::new()),
                plugin: String::new(),
                mode: None,
                status: PluginLearnStatus::Waiting,
            },
            dock: PluginDockUi::Hidden,
            hover: None,
            repaint: true,
        }
    }

    /// Shows the docking buttons `dock` asks for.
    pub fn set_dock(&mut self, dock: PluginDockUi) {
        if dock != self.dock {
            self.dock = dock;
            self.repaint = true;
        }
    }

    /// The docking part of the strip.
    pub fn dock(&self) -> PluginDockUi {
        self.dock
    }

    /// Switches to `theme` and repaints.
    pub fn set_theme(&mut self, theme: Theme) {
        self.st = SeqTheme::from_theme(&theme);
        self.repaint = true;
    }

    /// The area of the strip (logical pixels; the height is [`STRIP_HEIGHT`]).
    pub fn set_bounds(&mut self, bounds: Rect) {
        if bounds != self.bounds {
            self.bounds = bounds;
            self.repaint = true;
        }
    }

    /// The area of the strip.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Sets the display scale factor.
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.max(0.1);
        self.repaint = true;
    }

    /// Shows `state`; a repaint only when it changed.
    pub fn set_state(&mut self, state: PluginLearnState) {
        if state != self.state {
            self.state = state;
            self.repaint = true;
        }
    }

    /// Where the pointer is over the strip, if it is.
    pub fn hover(&self) -> Option<Point> {
        self.hover
    }

    /// What the strip shows.
    pub fn state(&self) -> &PluginLearnState {
        &self.state
    }

    /// True when something changed since the last [`Self::paint`] (call [`Self::painted`]).
    pub fn needs_repaint(&self) -> bool {
        self.repaint
    }

    /// The host painted the strip.
    pub fn painted(&mut self) {
        self.repaint = false;
    }

    // ------------------------------------------------------------------ geometry

    fn button_top(&self) -> f64 {
        self.bounds.y0 + (STRIP_HEIGHT - BTN_H) / 2.0
    }

    /// The LEARN AUTOMATION toggle.
    pub fn automation_rect(&self) -> Rect {
        let x = self.bounds.x0 + PAD + self.lead() + NAME_W + GAP;
        let y = self.button_top();
        Rect::new(x, y, x + AUTO_W, y + BTN_H)
    }

    /// The LEARN MIDI toggle.
    pub fn midi_rect(&self) -> Rect {
        let x = self.automation_rect().x1 + GAP;
        let y = self.button_top();
        Rect::new(x, y, x + MIDI_W, y + BTN_H)
    }

    /// The BYPASS toggle, right of LEARN MIDI. It is dropped when the strip is too narrow to
    /// leave [`MIN_STATUS_W`] for the status text after it (the preset buttons go first).
    pub fn bypass_rect(&self) -> Option<Rect> {
        self.state.bypassed?;
        let x = self.midi_rect().x1 + GAP;
        let y = self.button_top();
        let r = Rect::new(x, y, x + BYPASS_W, y + BTN_H);
        (self.room_right() - (r.x1 + 2.0 * GAP) >= MIN_STATUS_W).then_some(r)
    }

    /// The `×` that disarms.
    pub fn close_rect(&self) -> Rect {
        let x1 = self.bounds.x1 - PAD;
        let y = self.button_top();
        Rect::new(x1 - CLOSE_W, y, x1, y + BTN_H)
    }

    /// The grip of a frame in the app window, at the left end of its title bar: dragging it
    /// resizes the frame (the editor follows when it can).
    pub fn grip_rect(&self) -> Option<Rect> {
        matches!(self.dock, PluginDockUi::Docked).then(|| {
            let x = self.bounds.x0 + PAD;
            let y = self.button_top();
            Rect::new(x, y, x + GRIP_W, y + BTN_H)
        })
    }

    /// Where the title bar's text starts (after the grip of a frame in the app window).
    fn lead(&self) -> f64 {
        if self.grip_rect().is_some() {
            GRIP_W + GAP
        } else {
            0.0
        }
    }

    /// What `pos` is over: a button, the grip, or the bar between them.
    pub fn hit(&self, pos: Point) -> DockStripHit {
        let buttons = [
            Some(self.automation_rect()),
            Some(self.midi_rect()),
            self.bypass_rect(),
            self.ab_rect(),
            Some(self.close_rect()),
            self.dock_rect(),
            self.shut_rect(),
        ]
        .into_iter()
        .chain(
            self.preset_rects()
                .into_iter()
                .flat_map(|p| [Some(p.prev), p.name, Some(p.next)]),
        )
        .collect::<Vec<_>>();
        if buttons.into_iter().flatten().any(|r| r.contains(pos)) {
            DockStripHit::Button
        } else if self.grip_rect().is_some_and(|r| r.contains(pos)) {
            DockStripHit::Grip
        } else {
            DockStripHit::Bar
        }
    }

    /// DOCK IN APP (an editor with a window of its own) or POP OUT (one in the app window).
    pub fn dock_rect(&self) -> Option<Rect> {
        let w = match self.dock {
            PluginDockUi::Hidden => return None,
            PluginDockUi::CanDock => DOCK_W,
            PluginDockUi::Docked | PluginDockUi::Stopped => POP_W,
        };
        let x1 = self.close_rect().x0 - GAP - self.shut_width();
        let y = self.button_top();
        Some(Rect::new(x1 - w, y, x1, y + BTN_H))
    }

    /// CLOSE of an editor in the app window.
    pub fn shut_rect(&self) -> Option<Rect> {
        matches!(self.dock, PluginDockUi::Docked | PluginDockUi::Stopped).then(|| {
            let x1 = self.close_rect().x0 - GAP;
            let y = self.button_top();
            Rect::new(x1 - SHUT_W, y, x1, y + BTN_H)
        })
    }

    fn shut_width(&self) -> f64 {
        self.shut_rect().map_or(0.0, |r| r.width() + GAP)
    }

    fn status_left(&self) -> f64 {
        self.bypass_rect().unwrap_or(self.midi_rect()).x1 + 2.0 * GAP
    }

    /// The right end of the room between the Learn buttons and the docking buttons.
    fn room_right(&self) -> f64 {
        self.dock_rect().map_or(self.close_rect().x0, |r| r.x0) - GAP
    }

    fn status_right(&self) -> f64 {
        let presets = self
            .preset_rects()
            .map_or(self.room_right(), |p| p.prev.x0 - GAP);
        self.ab_rect().map_or(presets, |r| r.x0 - GAP)
    }

    /// Whether the strip has room for the A|B toggle: the status text keeps [`MIN_STATUS_W`]
    /// beside the preset arrows (when the plugin has presets) and the toggle. The toggle goes
    /// right after the preset name when the strip narrows, before the arrows and BYPASS do.
    fn ab_shown(&self) -> bool {
        if self.state.ab.is_none() {
            return false;
        }
        if self.state.bypassed.is_some() && self.bypass_rect().is_none() {
            return false;
        }
        let room = self.room_right() - self.status_left();
        let arrows = if self.state.presets.is_some() {
            2.0 * ARROW_W + 2.0 * GAP
        } else {
            0.0
        };
        room >= MIN_STATUS_W + GAP + arrows + AB_W
    }

    /// The A|B toggle: left of the preset buttons, else at the right end of the room the strip
    /// has. `None` when the plugin cannot be compared or the strip is too narrow (the preset
    /// name is dropped first, then this toggle, then the preset arrows).
    pub fn ab_rect(&self) -> Option<Rect> {
        if !self.ab_shown() {
            return None;
        }
        let right = self
            .preset_edge()
            .map_or(self.room_right(), |left| left - GAP);
        let y = self.button_top();
        Some(Rect::new(right - AB_W, y, right, y + BTN_H))
    }

    /// The left edge of the preset buttons (the A|B toggle sits left of them).
    fn preset_edge(&self) -> Option<f64> {
        self.preset_rects().map(|p| p.prev.x0)
    }

    /// The preset buttons: `[<] name [>]` at the right end of the room the strip has, when the
    /// plugin offers presets. The status text keeps [`MIN_STATUS_W`]; the name is dropped
    /// before the arrows when the room is short, and the arrows when even they do not fit.
    pub fn preset_rects(&self) -> Option<PresetRects> {
        self.state.presets.as_ref()?;
        // The arrows go before the BYPASS button does.
        if self.state.bypassed.is_some() && self.bypass_rect().is_none() {
            return None;
        }
        let right = self.room_right();
        let room = right - self.status_left();
        let arrows = 2.0 * ARROW_W + GAP;
        if room < MIN_STATUS_W + GAP + arrows {
            return None;
        }
        let name_room = room
            - MIN_STATUS_W
            - GAP
            - arrows
            - 2.0 * GAP
            - if self.ab_shown() { AB_W + GAP } else { 0.0 };
        let name_w = (name_room >= PRESET_NAME_MIN).then(|| name_room.min(PRESET_NAME_MAX));
        let y = self.button_top();
        let rect = |x0: f64, w: f64| Rect::new(x0, y, x0 + w, y + BTN_H);
        let next = rect(right - ARROW_W, ARROW_W);
        Some(match name_w {
            Some(w) => {
                let name = rect(next.x0 - GAP - w, w);
                PresetRects {
                    prev: rect(name.x0 - GAP - ARROW_W, ARROW_W),
                    name: Some(name),
                    next,
                }
            }
            None => PresetRects {
                prev: rect(next.x0 - GAP - ARROW_W, ARROW_W),
                name: None,
                next,
            },
        })
    }

    /// Where the preset list drops from: the name button, else the arrows together (the name
    /// is dropped on a narrow strip). `None` for a plugin without presets or a strip too narrow
    /// for the arrows.
    pub fn preset_anchor(&self) -> Option<Rect> {
        let p = self.preset_rects()?;
        Some(p.name.unwrap_or_else(|| p.prev.union(p.next)))
    }

    // ------------------------------------------------------------------ events

    /// What the control under `pos` does, for its tooltip.
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        if self.automation_rect().contains(pos) {
            return Some(
                Help::new(
                    self.automation_rect(),
                    "Touch a control in the plugin to show its automation lane",
                )
                .id("modal.plugin_learn.automation"),
            );
        }
        if self.midi_rect().contains(pos) {
            return Some(
                Help::new(
                    self.midi_rect(),
                    "Touch a control in the plugin, then move a hardware control to map it",
                )
                .id("modal.plugin_learn.midi"),
            );
        }
        if let Some(r) = self.bypass_rect().filter(|r| r.contains(pos)) {
            return Some(
                Help::new(
                    r,
                    if self.state.bypassed == Some(true) {
                        "Bypassed: the plugin is left out. Click to switch it back in"
                    } else {
                        "Leave this plugin out of the signal path"
                    },
                )
                .id("modal.plugin_learn.bypass"),
            );
        }
        if let Some(r) = self.ab_rect().filter(|r| r.contains(pos)) {
            return Some(
                Help::new(
                    r,
                    if self.state.ab == Some(AbSide::B) {
                        "Settings B are live. Click to go back to settings A"
                    } else {
                        "Settings A are live. Click to compare with settings B"
                    },
                )
                .id("modal.plugin_learn.ab"),
            );
        }
        if self.close_rect().contains(pos) {
            return Some(Help::new(self.close_rect(), "Stop learning (Esc)").id("modal.close"));
        }
        if let Some(r) = self.dock_rect().filter(|r| r.contains(pos)) {
            return Some(
                Help::new(
                    r,
                    if self.dock == PluginDockUi::CanDock {
                        "Move this editor into the Atomik window"
                    } else {
                        "Move this editor out into a window of its own"
                    },
                )
                .id("modal.plugin_learn.dock"),
            );
        }
        if let Some(r) = self.shut_rect().filter(|r| r.contains(pos)) {
            return Some(Help::new(r, "Close this editor").id("modal.plugin_learn.shut"));
        }
        if let Some(p) = self.preset_rects() {
            if p.prev.contains(pos) {
                return Some(
                    Help::new(p.prev, "Load the previous preset of this plugin")
                        .id("modal.plugin_learn.preset_prev"),
                );
            }
            if p.next.contains(pos) {
                return Some(
                    Help::new(p.next, "Load the next preset of this plugin")
                        .id("modal.plugin_learn.preset_next"),
                );
            }
            if let Some(name) = p.name.filter(|r| r.contains(pos)) {
                return Some(
                    Help::new(name, "Choose a preset of this plugin")
                        .id("modal.plugin_learn.preset_name"),
                );
            }
        }
        None
    }

    fn dock_request(&self, request: PluginDockRequest) -> UiAction {
        UiAction::PluginDock {
            device: self.state.device.clone(),
            request,
        }
    }

    fn request(&self, request: PluginLearnRequest) -> UiAction {
        UiAction::PluginLearn {
            device: self.state.device.clone(),
            request,
        }
    }

    /// Handles one event (in the strip's logical coordinates) and returns what the app must do.
    pub fn handle(&mut self, event: &UiEvent) -> Vec<UiAction> {
        let mut out = Vec::new();
        match event {
            UiEvent::ScaleChanged(s) => self.set_scale(*s),
            UiEvent::PointerMove { pos, .. } => {
                if self.hover != Some(*pos) {
                    self.hover = Some(*pos);
                    self.repaint = true;
                }
            }
            UiEvent::PointerLeave => {
                self.hover = None;
                self.repaint = true;
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } => {
                if self.automation_rect().contains(*pos) {
                    out.push(self.request(PluginLearnRequest::Toggle(PluginLearnMode::Automation)));
                } else if self.midi_rect().contains(*pos) {
                    out.push(self.request(PluginLearnRequest::Toggle(PluginLearnMode::Midi)));
                } else if self.bypass_rect().is_some_and(|r| r.contains(*pos)) {
                    out.push(UiAction::Command(Command::SetParam {
                        key: self.state.device.clone(),
                        param: "bypass".to_owned(),
                        value: if self.state.bypassed == Some(true) {
                            0.0
                        } else {
                            1.0
                        },
                        merge: None,
                    }));
                } else if self.ab_rect().is_some_and(|r| r.contains(*pos)) {
                    out.push(UiAction::DeviceAb {
                        device: self.state.device.clone(),
                        request: AbRequest::Toggle,
                    });
                } else if self.close_rect().contains(*pos) {
                    out.push(self.request(PluginLearnRequest::Off));
                } else if self.dock_rect().is_some_and(|r| r.contains(*pos)) {
                    let request = if self.dock == PluginDockUi::CanDock {
                        PluginDockRequest::Dock
                    } else {
                        PluginDockRequest::PopOut
                    };
                    out.push(self.dock_request(request));
                } else if self.shut_rect().is_some_and(|r| r.contains(*pos)) {
                    out.push(self.dock_request(PluginDockRequest::Close));
                } else if let Some(p) = self.preset_rects() {
                    let device = self.state.device.clone();
                    if p.prev.contains(*pos) {
                        out.push(UiAction::StepPluginPreset { device, delta: -1 });
                    } else if p.next.contains(*pos) {
                        out.push(UiAction::StepPluginPreset { device, delta: 1 });
                    } else if p.name.is_some_and(|r| r.contains(*pos)) {
                        out.push(UiAction::OpenPluginPresets { device });
                    }
                }
            }
            _ => {}
        }
        out
    }

    // ------------------------------------------------------------------ painting

    /// Paints the strip (scaled by the scale factor).
    pub fn paint(&self, c: &mut dyn Canvas) {
        let st = &self.st;
        let t = &st.base;
        let b = self.bounds;
        let hovered = |r: Rect| self.hover.is_some_and(|h| r.contains(h));
        c.push_transform(Affine::scale(self.scale));
        c.push_clip(&b.into());
        sp::rect(c, b, st.header);
        sp::line(c, b.x0, b.y1 - 0.5, b.x1, b.y1 - 0.5, st.separator);
        let baseline = b.y0 + STRIP_HEIGHT / 2.0 + 4.0;
        c.text(
            &TextRun::verbatim(
                fit_label_raw(&self.state.plugin, NAME_W, FONT),
                Point::new(b.x0 + PAD + self.lead(), baseline),
                FONT,
                t.text,
            )
            .align(Align::Start)
            .weight(700),
        );
        if let Some(g) = self.grip_rect() {
            // Three diagonal strokes, the usual mark of a corner that resizes.
            for k in 1..=3 {
                let d = f64::from(k) * 4.0;
                sp::line(
                    c,
                    g.x0 + 3.0 + d,
                    g.y1 - 4.0,
                    g.x0 + 3.0,
                    g.y1 - 4.0 - d,
                    st.separator,
                );
            }
        }
        let (auto, midi) = (self.automation_rect(), self.midi_rect());
        let lit = |mode| self.state.mode == Some(mode);
        sp::button(
            c,
            st,
            auto,
            "LEARN AUTOMATION",
            lit(PluginLearnMode::Automation).then_some(st.loop_on),
            hovered(auto),
        );
        sp::button(
            c,
            st,
            midi,
            "LEARN MIDI",
            lit(PluginLearnMode::Midi).then_some(t.warning),
            hovered(midi),
        );
        if let Some(r) = self.bypass_rect() {
            let lit = (self.state.bypassed == Some(true)).then_some(t.warning);
            sp::button(c, st, r, "BYPASS", lit, hovered(r));
        }
        if let (Some(r), Some(side)) = (self.ab_rect(), self.state.ab) {
            // Two halves, the live slot lit.
            let half = r.width() / 2.0;
            for (k, slot) in [AbSide::A, AbSide::B].into_iter().enumerate() {
                let x0 = r.x0 + half * k as f64;
                let part = Rect::new(x0, r.y0, x0 + half, r.y1);
                let lit = (slot == side).then_some(st.loop_on);
                sp::button(c, st, part, slot.letter(), lit, hovered(r));
            }
        }
        let close = self.close_rect();
        sp::button(c, st, close, "\u{d7}", None, hovered(close));
        if let Some(r) = self.dock_rect() {
            let text = if self.dock == PluginDockUi::CanDock {
                "DOCK IN APP"
            } else {
                "POP OUT"
            };
            sp::button(c, st, r, text, None, hovered(r));
        }
        if let Some(r) = self.shut_rect() {
            sp::button(c, st, r, "CLOSE", None, hovered(r));
        }
        if let (Some(p), Some(presets)) = (self.preset_rects(), self.state.presets.as_ref()) {
            sp::button(c, st, p.prev, "<", None, hovered(p.prev));
            sp::button(c, st, p.next, ">", None, hovered(p.next));
            if let Some(name) = p.name {
                let lit = presets.name.as_ref().map(|_| st.loop_on);
                sp::lcd(c, st, name, lit);
                let text = presets
                    .name
                    .clone()
                    .unwrap_or_else(|| crate::i18n::tr("Presets").into_owned());
                c.text(
                    &TextRun::verbatim(
                        fit_label_raw(&text, name.width() - 14.0, FONT),
                        Point::new(name.x0 + 8.0, baseline),
                        FONT,
                        if lit.is_some() { t.text } else { t.text_muted },
                    )
                    .align(Align::Start),
                );
            }
        }
        let room = (self.status_right() - self.status_left()).max(1.0);
        let stopped = self.dock == PluginDockUi::Stopped;
        let colour = match (&self.state.status, self.state.mode) {
            _ if stopped => t.warning,
            (PluginLearnStatus::NotAutomatable | PluginLearnStatus::NoLane(_), _) => t.warning,
            (_, None) => t.text_muted,
            _ => t.text,
        };
        c.text(
            &TextRun::verbatim(
                fit_label_raw(
                    &if stopped {
                        crate::i18n::tr("The plugin stopped").into_owned()
                    } else {
                        self.state.status_text()
                    },
                    room,
                    FONT,
                ),
                Point::new(self.status_left(), baseline),
                FONT,
                colour,
            )
            .align(Align::Start),
        );
        c.pop_clip();
        c.pop_transform();
    }
}
