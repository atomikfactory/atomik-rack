//! The rack view: the root of the UI. See the crate docs for the hosting contract.

use crate::action::{AbRequest, AbSide, ContextTarget, PatchOp, SliceMode, UiAction};
use crate::autolayout::{self, PanelSpec};
use crate::breadcrumb::{self, CrumbHit};
use crate::browser::{BROWSER_WIDTH, Browser, CreateKind};
use crate::cables::{self, SocketEnd};
use crate::canvas::{Canvas, CanvasExt};
use crate::chord_wheel_panel::WheelButton;
use crate::container_panel::{self, ContainerButton, ContainerInfo};
use crate::display_list::DisplayList;
use crate::drum_gen_panel::DrumButton;
use crate::event::{Key, Modifiers, PointerButton, UiEvent};
use crate::fx::FxKind;
use crate::interface::{boundary_in_descriptor, boundary_out_descriptor, interface_descriptor};
use crate::keymap::{CommandOutcome, Roles};
use crate::library_drop;
use crate::mix_panel::MixButton;
use crate::paint::{self, CableLook, PanelInfo, Ring};
use crate::plugin_data::{PluginDeviceStatus, PluginEntryInfo};
use crate::plugin_panel::{PluginButton, PluginInfo};
use crate::search_field::SearchKey;
use crate::seq_panel::{self, PlayerInfo, SeqButton};
use crate::sidechain::{self, ScEntry, ScSource};
use crate::skin::SkinId;
use crate::text_field::TextField;
use crate::theme::Theme;
use crate::tree::ViewTree;
use crate::widget::{self, ValueDrag};
use atomik_audio_file::PeakPyramid;
use atomik_device_sdk::{
    ControlKind, DeviceDescriptor, Direction, PanelLayout, RACK_UNIT, RACK_WIDTH, Registry,
};
use atomik_model::song::AUDIO_TRACK_TYPE;
use atomik_model::{
    BOUNDARY_KEY, Cable, Command, ConsoleCommand, ContainerCommand, CreateOptions, CreateSource,
    CreateTarget, DeviceKey, INTERFACE_KEY, PatternDoc, RackDevice, RackDoc, RackSlot, SocketRef,
    WorkflowCommand,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use vello::kurbo::{Affine, Circle, ParamCurve, Point, Rect, Size, Vec2};
use vello::peniko::Color;

mod big_meter_view;
mod columns;
mod console_links;
mod container_input;
mod container_move;
mod cpu_readout;
mod device_drag;
mod device_maps;
mod drum_input;
mod duck_input;
mod eq_input;
mod fm6_input;
mod fx_input;
mod graintable_input;
mod group_chip;
mod handles;
mod headphone_input;
mod help;
mod inline;
mod insert_area;
mod io_input;
mod jacks;
mod live_panels;
mod macro_drag;
mod navigator;
mod pad_lights;
mod sat_input;
mod tonal_input;
mod wheel_input;
pub use jacks::{JackChoice, JackGroup, JackMenu, JackOp, JackPeer};
pub use navigator::NAVIGATOR_WIDTH;
mod master_input;
mod mix_input;
mod name_input;
mod player_input;
mod plugin_input;
mod selection;
mod spectrum_ref;
pub(crate) use spectrum_ref::button as spectrum_ref_button;
mod wave_drag;

pub use crate::paint::Side as Flip;
pub use columns::COLUMN_GAP;
pub use console_links::OutputDisplay;
pub use cpu_readout::load_under;
pub use insert_area::{InsertAreaInfo, SendGroupInfo};

/// Time constant of the fall of a CV activity indicator, seconds.
pub const CV_DECAY_SECONDS: f32 = 0.18;

/// The brightness step of a displayed CV level (0..=1).
fn step_of(level: f32) -> u8 {
    (level * f32::from(paint::CV_ACTIVITY_STEPS)).round() as u8
}

/// Smallest zoom.
pub const MIN_ZOOM: f64 = 0.5;
/// Largest zoom.
pub const MAX_ZOOM: f64 = 2.0;
/// Margin around the rack, logical units.
pub const RACK_MARGIN: f64 = 24.0;
/// Logical pixels scrolled per wheel notch.
pub const SCROLL_STEP: f64 = 48.0;
/// Zoom factor per wheel notch (with Ctrl / Cmd).
pub const ZOOM_STEP: f64 = 1.1;
/// Pointer travel before a plate press becomes a move.
const MOVE_THRESHOLD: f64 = 3.0;

/// Supplies hand-made panel layouts by type id (e.g. `atomik_devices::panel_layout`).
pub type LayoutProvider = fn(&str) -> Option<&'static PanelLayout>;

/// When cables are drawn (on the back view; the front never shows cables).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableVisibility {
    /// Always.
    Show,
    /// Only cables attached to the device under the pointer.
    HoverOnly,
    /// Only cables attached to the selected devices.
    SelectedOnly,
    /// Every cable except the ones the creation rules make: the console's insert, send and
    /// return cables and every cable of a console device. A dot on each jack of a hidden cable
    /// shows that it is there.
    HideAutoRouted,
    /// Never (except the one being dragged).
    Hide,
}

impl CableVisibility {
    /// The mode after this one in the order K cycles through.
    pub fn next(self) -> Self {
        match self {
            CableVisibility::Show => CableVisibility::HoverOnly,
            CableVisibility::HoverOnly => CableVisibility::SelectedOnly,
            CableVisibility::SelectedOnly => CableVisibility::HideAutoRouted,
            CableVisibility::HideAutoRouted => CableVisibility::Hide,
            CableVisibility::Hide => CableVisibility::Show,
        }
    }
}

/// The highlight state of a socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocketHighlight {
    /// Nothing special.
    Idle,
    /// The fixed end of the cable being dragged.
    Source,
    /// A valid drop target for the cable being dragged.
    Compatible,
    /// An invalid drop target (dimmed).
    Incompatible,
    /// The valid target under the pointer.
    Target,
    /// An end of the hovered cable.
    Hovered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    Rack,
    Device(usize),
    Plate(usize),
    /// The name on a device's plate: a double-click types a new name.
    Name(usize),
    Fold(usize),
    Control(usize, usize),
    Socket(usize, usize),
    /// The Edit button of a sampler or drum panel.
    Edit(usize),
    /// The SAMPLE button beside it.
    Sample(usize),
    /// The "TO CH" button of a drum panel.
    ToChannel(usize),
    /// A pad of a drum panel (device index, pad 1..=16).
    Pad(usize, u8),
    /// The background of the pad grid of a drum panel.
    PadGrid(usize),
    /// The Slice button of a slicer panel.
    SliceBtn(usize),
    /// The "To track" button of a slicer panel.
    ToTrack(usize),
    /// The sensitivity knob of a slicer panel.
    Sens(usize),
    /// The overview strip of a slicer panel.
    Strip(usize),
    /// The waveform of a granular sampler panel: a press sets the position.
    Wave(usize),
    /// The plot of an EQ panel (handles are picked by position).
    EqPlot(usize),
    /// The "SC from" button of a compressor panel.
    ScButton(usize),
    /// The FIND or CUT button of a dynamic EQ plot.
    Resonance(usize, crate::resonance_marks::ResonanceBtn),
    /// The REF button of a Spectrum plot: the list of its second curve.
    SpecRef(usize),
    /// The strip of correlation, peaks and clips under a Spectrum plot: a click resets the peaks
    /// and the clip count.
    SpecStats(usize),
    /// The TARGET button of a tonal balance panel: the list of its targets.
    Tonal(usize),
    /// The curve plot of a Sidechain Tool panel (points and segments are picked by position).
    DuckPlot(usize),
    /// The LEARN button of a Sidechain Tool panel.
    DuckLearn(usize),
    /// A table display of a wavetable synth panel: a click opens the table editor.
    TableEdit(usize),
    /// The algorithm diagram or an envelope display of a Six-Op FM panel.
    Fm6(usize, fm6_input::Fm6Part),
    /// An envelope display of a Graintable panel (envelope 0 amp, 1 mod), or the position view
    /// of a slot (`graintable_input::VIEW_HIT` plus 0 for slot A, 1 for slot B).
    Graintable(usize, u8),
    /// The TUNER button of an audio track panel.
    TunerButton(usize),
    /// A button of the Character preset matrix (device index, preset 0..16).
    Preset(usize, u8),
    /// The whole Character preset matrix: the focus target of the arrow keys.
    PresetGrid(usize),
    /// A button of a step sequencer or arpeggiator panel.
    Player(usize, PlayerBtn),
    /// A button of a container panel.
    Container(usize, ContainerButton),
    /// A button of a mix channel panel (a channel or an output bus).
    Mix(usize, MixButton),
    /// The header line or the drop row of the insert area under a mix channel panel (device
    /// index of the channel or bus).
    AreaRow(usize),
    /// The name of a macro on a container panel (device index, macro 0-based).
    MacroName(usize, u8),
    /// A button of a plugin panel.
    Plugin(usize, PluginButton),
    /// The BYPASS switch of a built-in effect's name strip.
    Bypass(usize),
    /// The lock button of a console strip's name strip.
    StripLock(usize),
    /// The play (preview) button of a note player's name strip.
    Preview(usize),
    /// A part of the patch strip on the foot of a name plate.
    Patch(usize, PatchOp),
    /// The A/B chip of a name plate: shown while the device holds two settings slots.
    Ab(usize),
    /// A socket cell of the Audio I/O panel (device index, socket): lamp, meter, clip lamp.
    IoCell(usize, usize),
    /// The clip lamp of an Audio I/O socket (click resets it).
    IoClip(usize, usize),
    /// The name plate of the Audio I/O panel (click resets every clip lamp).
    IoHeader(usize),
    /// A focus button on the plate of the Audio I/O panel (Play Focus or Input Focus).
    IoFocus(usize, crate::io_panel::SongFocus),
    /// The EDIT button of a master return (device index, slot 0..8).
    ReturnEdit(usize, usize),
    /// The IMPORT button of a Headphone Correction panel.
    HeadphoneImport(usize),
    /// The graph of a Headphone Correction panel: a click imports while it holds no data.
    HeadphoneGraph(usize),
    /// The REMOVE button of a Headphone Correction panel (works while it holds data).
    HeadphoneRemove(usize),
}

/// A button of a player panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlayerBtn {
    /// A button or the preview of a step sequencer panel.
    Seq(SeqButton),
    /// An arpeggiator mode button (`mode` param value).
    Mode(u8),
    /// An arpeggiator rate button (`rate` param value).
    Rate(u8),
    /// The octave stepper's minus button.
    OctaveDec,
    /// A step cell of the arpeggiator pattern (0-based step).
    Step(u8),
    /// The octave stepper's plus button.
    OctaveInc,
    /// The FROM CLIP button of a Key & Chord panel.
    FromClip,
    /// The name tag of a CV Quantizer's scale strip (click: next source, right click: before).
    ScaleTag,
    /// The NEW button of a CV Quantizer's scale strip.
    ScaleNew,
    /// The EDIT button of a CV Quantizer's scale strip.
    ScaleEdit,
    /// A button, a lane mute or the cells of a drum generator panel.
    Drum(DrumButton),
    /// A part of a Chord Wheel panel: the wheel, a card, a padlock, a length or a button.
    Wheel(WheelButton),
}

impl Hit {
    fn device(self) -> Option<usize> {
        match self {
            Hit::Rack => None,
            Hit::Device(i)
            | Hit::Plate(i)
            | Hit::Name(i)
            | Hit::Fold(i)
            | Hit::Edit(i)
            | Hit::Sample(i)
            | Hit::ToChannel(i)
            | Hit::Pad(i, _)
            | Hit::PadGrid(i)
            | Hit::SliceBtn(i)
            | Hit::ToTrack(i)
            | Hit::Sens(i)
            | Hit::Strip(i)
            | Hit::Wave(i)
            | Hit::EqPlot(i)
            | Hit::ScButton(i)
            | Hit::Resonance(i, _)
            | Hit::SpecRef(i)
            | Hit::SpecStats(i)
            | Hit::Tonal(i)
            | Hit::DuckPlot(i)
            | Hit::DuckLearn(i)
            | Hit::TableEdit(i)
            | Hit::Fm6(i, _)
            | Hit::Graintable(i, _)
            | Hit::TunerButton(i)
            | Hit::Preset(i, _)
            | Hit::PresetGrid(i)
            | Hit::Player(i, _)
            | Hit::Container(i, _)
            | Hit::Mix(i, _)
            | Hit::AreaRow(i)
            | Hit::MacroName(i, _)
            | Hit::Plugin(i, _)
            | Hit::Bypass(i)
            | Hit::StripLock(i)
            | Hit::Preview(i)
            | Hit::Patch(i, _)
            | Hit::Ab(i)
            | Hit::Control(i, _)
            | Hit::IoCell(i, _)
            | Hit::IoClip(i, _)
            | Hit::IoHeader(i)
            | Hit::IoFocus(i, _)
            | Hit::ReturnEdit(i, _)
            | Hit::HeadphoneImport(i)
            | Hit::HeadphoneGraph(i)
            | Hit::HeadphoneRemove(i)
            | Hit::Socket(i, _) => Some(i),
        }
    }
}

#[derive(Debug)]
struct DeviceView {
    key: DeviceKey,
    name: String,
    caption: String,
    accent: Color,
    desc: Option<DeviceDescriptor>,
    /// Snapshot of the document device (`None` for the interface).
    device: Option<RackDevice>,
    spec: Arc<PanelSpec>,
    /// The device type takes samples (sample strip, double-click opens the editor, drops).
    samples: bool,
    /// Drum panel: the selected pad (1..=16); 1 for other devices.
    pad: u8,
    /// Drum panel: the short name of each pad (empty for a pad without zones).
    pad_names: Vec<String>,
    /// Drum panel: for each pad, whether its individual outputs are cabled.
    pad_cabled: [bool; 16],
    /// Slicer panel: the sensitivity of its Slice button, percent.
    sens: u8,
    /// Step sequencer panel: the edited pattern, 0-based (view state).
    edit: usize,
    /// Drum generator panel: the visible page of steps, 0-based (view state).
    page: usize,
    /// Drum generator panel: what the cells edit, 0 velocity, 1 flam, 2 ratchet (view state).
    fx_mode: u8,
    /// The effect kind with a visual (`atomik.reverb`, ...).
    fx: Option<FxKind>,
    /// Effect panels: display meter values (see [`fx::update_display`]); player panels: the
    /// published meter values, rounded.
    meters: Vec<f32>,
    /// The loudness match gain the strip shows, in dB (`None`: the match is off).
    match_db: Option<f32>,
    /// The live A/B settings slot of the device, while it holds two (`None`: not comparing).
    ab: Option<AbSide>,
    /// Mod Source panel: the scope history fed from the published meter values.
    scope: crate::modsrc_panel::Scope,
    /// Granular panel: what the sample strip says about the loaded sample.
    sample: Option<crate::granular_panel::SampleInfo>,
    /// Spectrum and phase meter panels: what the app fed from the device's scope tap.
    analyser: crate::analyser::AnalyserData,
    /// The resonance finder's markers and state (dynamic EQ panels).
    resonance: crate::resonance_marks::ResonanceView,
    /// Headphone Correction panel: the curves of its data and settings, computed when they
    /// change (see [`crate::headphone_panel::graph_of`]).
    hp: Option<Arc<crate::headphone_panel::HpGraph>>,
    /// Master panel: the effect on each return and the key-in state.
    master: crate::master_panel::MasterData,
    /// Mix channel panel (a channel or bus): the insert bypass state, the fold state of the
    /// insert area and the output display.
    mix: crate::mix_panel::MixData,
    /// Compressor panel: the name of the device cabled to the sidechain input.
    sc: Option<String>,
    /// Character panel: whether the Transform and Dry/Wet CV inputs have a cable.
    cv: [bool; 2],
    /// Character panel: how often a feed changed the display (the screen animation phase).
    anim: u32,
    /// How many of the `revision` bumps were live display feeds (meters, scopes, analysers):
    /// `revision - live` only moves when the panel's picture changes for another reason, which
    /// is what the navigator's miniature follows.
    live: u64,
    /// The panel recorded for the navigator (see [`navigator`]).
    mini: Option<navigator::Mini>,
    /// Params a macro of an enclosing container drives (key, macro 0-based): drawn locked.
    driven: Vec<(String, u8)>,
    /// Params with an automation lane (keys): their controls are marked.
    automated: Vec<String>,
    /// Container panel: the console already has a channel fed by this container.
    has_channel: bool,
    /// The strip of this panel is locked (a channel, a bus or the master; see
    /// `atomik_model::console_lock`): its lock button is closed and its controls are dimmed.
    locked: bool,
    /// Plugin panel: what the app knows about the live instance.
    plugin_status: PluginDeviceStatus,
    /// Plugin panel: identity of the descriptor the panel was built from (0 for none), so a
    /// re-registered descriptor rebuilds the panel.
    desc_id: usize,
    /// The key sockets of this view are addressed by, when it is not the view key (the two
    /// boundary panels of a container's inside both use `boundary`).
    socket_device: Option<DeviceKey>,
    /// Left edge in rack coordinates (the left of its column).
    x: f64,
    y: f64,
    /// The column it sits in (always 0 inside a container).
    column: u16,
    height: f64,
    folded: bool,
    cache_id: u64,
    revision: u64,
    lists: [Option<DisplayList>; 2],
}

/// What decides the plugin panel of a device besides its type: the knobs it shows.
fn plugin_signature(d: &RackDevice) -> Option<Vec<u32>> {
    d.plugin.as_deref().map(crate::plugin_panel::featured_pins)
}

/// Identity of the descriptor a plugin device is drawn from (0 for other devices), so a
/// descriptor the app registered again after a rescan or a layout sync rebuilds the panel.
fn descriptor_id(registry: &Registry, d: &RackDevice) -> usize {
    if d.plugin.is_none() {
        return 0;
    }
    registry
        .descriptor(&d.type_id)
        .map_or(0, |x| std::ptr::from_ref(x) as usize)
}

impl DeviceView {
    /// Counts a display feed (meter, scope or analyser values) as a revision of the panel.
    fn bump_live(&mut self) {
        self.revision += 1;
        self.live += 1;
    }

    /// The panel's revision without the live display feeds.
    fn still_revision(&self) -> u64 {
        self.revision.saturating_sub(self.live)
    }

    /// The name the plate shows: a channel follows its source instrument's name.
    fn plate_name(&self) -> &str {
        self.mix
            .follows
            .as_ref()
            .map_or(self.name.as_str(), |(_, name)| name.as_str())
    }
    /// The device a rename of the plate's name renames.
    fn name_target(&self) -> &DeviceKey {
        self.mix.follows.as_ref().map_or(&self.key, |(key, _)| key)
    }
    /// The panel is a mix channel panel (a console channel or an output bus).
    fn is_mix(&self) -> bool {
        self.device.is_some()
            && self
                .desc
                .as_ref()
                .is_some_and(|d| crate::mix_panel::has_mix_top(d.type_id))
    }
    /// The panel is a console strip (a channel, a bus or the master): it has the lock button.
    fn has_lock(&self) -> bool {
        self.is_mix() || self.is_master()
    }
    /// The panel is the master section panel.
    fn is_master(&self) -> bool {
        self.device.is_some()
            && self
                .desc
                .as_ref()
                .is_some_and(|d| d.type_id == crate::master_panel::MASTER_TYPE)
    }
    /// The panel has the BYPASS switch of the name strip (see
    /// [`autolayout::has_strip_bypass`]).
    fn has_strip_bypass(&self) -> bool {
        self.device.is_some() && self.desc.as_ref().is_some_and(autolayout::has_strip_bypass)
    }
    /// A note player with the play button on its name strip.
    fn has_preview(&self) -> bool {
        self.has_strip_bypass()
            && self
                .desc
                .as_ref()
                .is_some_and(|d| crate::browser::is_player(d.type_id))
    }
    /// The effect's `bypass` param is on.
    fn is_bypassed(&self) -> bool {
        self.device
            .as_ref()
            .and_then(|d| d.params.get(autolayout::BYPASS_KEY))
            .is_some_and(|v| *v >= 0.5)
    }
    fn rect(&self) -> Rect {
        Rect::new(
            self.x,
            self.y,
            self.x + f64::from(RACK_WIDTH),
            self.y + self.height,
        )
    }
    /// Where the panel's origin is in rack coordinates.
    fn offset(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }
    fn is_interface(&self) -> bool {
        self.device.is_none()
    }
    /// The key of this view's sockets in cables.
    fn socket_key(&self) -> &DeviceKey {
        self.socket_device.as_ref().unwrap_or(&self.key)
    }
}

#[derive(Debug, Clone)]
struct SockGeo {
    end: SocketEnd,
    pos: Point,
    visible: bool,
}

#[derive(Debug, Clone)]
enum Drag {
    None,
    Value {
        dev: usize,
        slot: usize,
        drag: ValueDrag,
        merge: u64,
        /// The pointer's last coordinate along the drag: y, or x for the mix channel's fader.
        last_y: f64,
        start: f32,
        value: f32,
    },
    Cable {
        anchor: SocketEnd,
        pos: Point,
        detached: Option<Cable>,
    },
    Move {
        dev: usize,
        /// The press and the pointer, rack coordinates.
        start: Point,
        at: Point,
        /// A plain press on a member of a multi-selection: a release in place collapses the
        /// selection to this device.
        collapse: bool,
    },
    /// A device-browser row is dragged: `active` once the pointer travelled past the threshold
    /// (a click without travel only highlights the row). Positions are view coordinates.
    Browser {
        row: crate::browser::BrowserRow,
        start: Point,
        active: bool,
    },
    Pan {
        last: Point,
    },
    /// The sensitivity knob of a slicer panel (view state, no command): start y and value.
    Sens {
        dev: usize,
        start_y: f64,
        start: u8,
    },
    /// The navigator strip is dragged: the viewport follows the pointer, keeping `grab` (rack
    /// units from the viewport's top-left) under it.
    Navigator {
        grab: Vec2,
    },
    /// A drum pad is held: its audition note is on until release.
    Pad {
        device: DeviceKey,
        key: u8,
    },
    /// A knob is dragged with the assign-to-macro role held (see [`macro_drag`]): the param, the
    /// press and the pointer, rack coordinates.
    Assign {
        device: DeviceKey,
        param: String,
        from: Point,
        at: Point,
    },
    /// An EQ handle is dragged (see [`EqDrag`]).
    Eq(EqDrag),
    /// A handle of the EQ graph is dragged (see [`eq_input::BandDrag`]).
    EqBand(eq_input::BandDrag),
    /// The waveform of a granular sampler is dragged: it sets the position.
    Wave(wave_drag::WaveDrag),
    /// A point or a segment of a Sidechain Tool's curve is dragged (see [`duck_input`]).
    Duck(duck_input::DuckDrag),
    /// A breakpoint of a Six-Op FM envelope is dragged (see [`fm6_input`]).
    Fm6(fm6_input::Fm6Drag),
    /// A breakpoint of a Graintable envelope is dragged (see [`graintable_input`]).
    Graintable(graintable_input::GraintableDrag),
    /// A press or drag on a Graintable position view (see [`graintable_input`]).
    GraintableView(graintable_input::ViewDrag),
    /// A cell of a drum generator grid is pressed (see [`drum_input::DrumDrag`]).
    Drum(drum_input::DrumDrag),
    /// The length of a Chord Wheel slot is dragged (see [`wheel_input::BeatsDrag`]).
    Beats(wheel_input::BeatsDrag),
}

/// The axis an EQ handle drag is locked to (the model merges consecutive `SetParam`s of one
/// param only, so a drag moves one param to stay one undo step).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EqAxis {
    Freq,
    Gain,
}

/// State of an EQ handle drag.
#[derive(Debug, Clone)]
struct EqDrag {
    dev: usize,
    band: usize,
    merge: u64,
    /// Handle position minus pointer position at the press, rack coordinates.
    grab: Vec2,
    /// The press, rack coordinates.
    origin: Point,
    axis: Option<EqAxis>,
    start_freq: f32,
    start_gain: f32,
    freq: f32,
    gain: f32,
}

/// An open "SC from" list.
#[derive(Debug, Clone)]
struct ScMenu {
    dev: usize,
    entries: Vec<ScEntry>,
    current: Option<ScSource>,
    /// Menu rectangle in rack coordinates.
    rect: Rect,
    hover: Option<usize>,
}

/// Height of one row of the "SC from" list.
const SC_ROW_H: f64 = 18.0;
/// Most rows shown in the "SC from" list (Off plus sources).
const SC_MAX_ROWS: usize = 14;

/// The rack view. See the crate documentation for how an app hosts it.
#[derive(Debug)]
pub struct RackView {
    theme: Theme,
    /// The device a sampling runs into (its SAMPLE button reads STOP).
    sampling: Option<DeviceKey>,
    /// The player whose preview runs (its play button reads as pressed).
    previewing: Option<DeviceKey>,
    layout_provider: Option<LayoutProvider>,
    devices: Vec<DeviceView>,
    specs: BTreeMap<String, Arc<PanelSpec>>,
    cache_ids: BTreeMap<DeviceKey, u64>,
    next_cache_id: u64,
    /// See [`Self::force_skin`].
    forced_skin: Option<SkinId>,
    tree: ViewTree<Hit>,
    sockets: BTreeMap<SocketRef, SockGeo>,
    cables: Vec<Cable>,
    input_channels: u16,
    output_channels: u16,
    /// The interface channels the document switched off.
    channels_off: atomik_core::ChannelsOff,
    synced: bool,
    flip: Flip,
    /// The window that holds the rack is on screen (not minimized, the rack pane is shown): the
    /// host says so, see [`RackView::set_window_shown`].
    window_shown: bool,
    cable_visibility: CableVisibility,
    size: Size,
    scale: f64,
    zoom: f64,
    scroll: Vec2,
    pointer: Point,
    hover: Option<Hit>,
    hover_cable: Option<Cable>,
    /// Displayed CV activity per cable, 0..=1 (decaying; see [`RackView::set_cv_activity`]).
    cv_activity: BTreeMap<Cable, f32>,
    /// The audio cables that reach their device ahead of the slowest cable of the same stage
    /// and are not delayed to match, with the frames early (see [`RackView::set_early_cables`]).
    early_cables: Vec<(Option<DeviceKey>, Cable, u32, f64)>,
    drag: Drag,
    next_merge: u64,
    /// The primary selected device (local key): the last clicked.
    selected: Option<DeviceKey>,
    /// Every selected device (local keys), the primary included.
    selection: BTreeSet<DeviceKey>,
    /// Where a Shift-click range starts.
    anchor: Option<DeviceKey>,
    /// The role table of the click gestures (toggle and range selection).
    roles: Roles,
    browser: Browser,
    toast: Option<String>,
    /// Whether the toast is news or an error.
    toast_kind: crate::paint::NoticeKind,
    /// The mapped controls and the learn state (see [`crate::MidiMarks`]).
    midi: crate::MidiMarks,
    /// The scale of the clip open in the piano roll, for the FROM CLIP button of a Key & Chord
    /// panel (`None`: no clip, or a clip without a scale; the button is disabled).
    clip_scale: Option<atomik_model::theory::Scale>,
    /// The song key (short) and the chord at the playhead, for the SONG tags of the devices that
    /// follow the song.
    song_harmony: (Option<String>, Option<String>),
    /// The scales saved in the song (id, name), for the scale strips of the CV Quantizers.
    song_scales: Vec<(u8, String)>,
    repaint: bool,
    content_height: f64,
    /// How many columns the view lays out (1 inside a container).
    columns: u16,
    /// The column a right click on the empty rack was in (the target of Remove Column).
    column_target: u16,
    /// The slot under the last right click on the empty rack, for a paste from its menu.
    context_slot: Option<RackSlot>,
    /// Where the effect the open create browser makes goes, when "Add Send Effect" or "Add
    /// Insert Effect" opened it: the choice is created on that target whatever the selection
    /// is. Forgotten whenever the browser opens again or closes.
    bound_effect: Option<CreateTarget>,
    /// Whether that right click was past the last column (a device created from the menu
    /// then gets a new column).
    context_new_column: bool,
    /// The clock of the last auto-scroll tick, while one is running.
    tick_clock: Option<f64>,
    /// The clock of the last pad light fade, while a light is on.
    lights_clock: Option<f64>,
    /// The slot a "+" handle was pressed on: the browser opened by it adds there.
    insert_at: Option<RackSlot>,
    /// The container and index a "+" handle inside an unfolded container was pressed on.
    insert_in: Option<(DeviceKey, usize)>,
    /// The "+" handle the pointer is on.
    plus: Option<handles::Seam>,
    /// The folded device a cable is dragged over, and when the pointer came to rest on it.
    unfold: Option<(DeviceKey, f64)>,
    /// The rack navigator is switched on (see [`NAVIGATOR_WIDTH`]).
    navigator: bool,
    /// The pointer is over the navigator strip.
    nav_hover: bool,
    /// Bumped by every rebuild of the device views: the navigator's block cache key.
    nav_layout: u64,
    /// The revision stamp of the navigator's cached block list.
    nav_revision: u64,
    nav_cache: Option<navigator::NavCache>,
    /// Lay every column out as one: the devices stack in rack order (view state, never saved).
    single_column: bool,
    /// The channels, buses and masters whose SHOW INSERT FX switch is off (view state, never
    /// saved): every device starts with its insert area shown.
    inserts_hidden: BTreeSet<DeviceKey>,
    /// Draw the channel-to-master console links as cables (default off).
    show_links: bool,
    /// The console links of the document in view (hidden unless `show_links`).
    links: BTreeSet<Cable>,
    /// The output display of each channel and of the master.
    outputs: BTreeMap<DeviceKey, OutputDisplay>,
    /// The mixer group of each device that is in one (the chip on its header).
    groups: BTreeMap<DeviceKey, group_chip::GroupChip>,
    /// The CPU load shown on each plate (percent; see `set_cpu_loads`); empty = readout off.
    cpu: BTreeMap<DeviceKey, f32>,
    /// The Master Section while it is the first device: it cannot be moved or deleted.
    locked: Option<DeviceKey>,
    /// What the output displays were last computed from (the console and the device names).
    console_seen: Option<(Option<DeviceKey>, Vec<DeviceKey>)>,
    /// The sampler panel (device index) files are being dragged over.
    drop_hover: Option<usize>,
    /// The drum pad (device index, pad) files are being dragged over.
    drop_pad: Option<(usize, u8)>,
    /// A library item (a patch, a container or a device) is being dragged over the rack: the
    /// drop line follows the pointer.
    lib_drop: bool,
    /// The device type of the patch file being dragged (read once per drag).
    patch_peek: Option<(std::path::PathBuf, Option<String>)>,
    /// Selected pad of each drum machine (view state, not in the document).
    pads: BTreeMap<DeviceKey, u8>,
    /// Sensitivity of each loop slicer panel (view state, not in the document).
    sens: BTreeMap<DeviceKey, u8>,
    /// The waveform peaks of the pool assets a granular panel draws (fed by the app, see
    /// [`RackView::set_sample_peaks`]).
    sample_peaks: BTreeMap<String, Arc<PeakPyramid>>,
    /// The peaks of the live input each Graintable panel draws (fed by the app, see
    /// [`RackView::set_graintable_live`]).
    graintable_live: BTreeMap<DeviceKey, Vec<f32>>,
    /// The open "SC from" list of a compressor panel.
    sc_menu: Option<ScMenu>,
    /// The open list of the second curve of a Spectrum panel.
    ref_menu: Option<spectrum_ref::RefMenu>,
    /// The open target list of a tonal balance panel.
    tonal_menu: Option<tonal_input::TonalMenu>,
    /// The open pick list of a long choice (the master's control-room source).
    choice_menu: Option<master_input::ChoiceMenu>,
    /// The open menu of an EQ graph handle.
    eq_menu: Option<eq_input::EqMenu>,
    /// The Audio I/O panel's state: host channels, lamps, levels, clip flags.
    io: crate::io_panel::IoView,
    /// The Big Meter overlay (View > Big Meter).
    big: crate::big_meter::BigMeter,
    /// The Big Meter window has changes to paint (the rack's own repaint flag stays clear while
    /// the meter is detached, so the rack does not repaint with it).
    big_window_dirty: bool,
    /// Edited pattern of each step sequencer (view state, not in the document).
    edits: BTreeMap<DeviceKey, usize>,
    /// The pattern clipboard of the sequencer panels (COPY, PASTE).
    pattern_clip: Option<PatternDoc>,
    /// The curves copied with the pattern (a CV sequencer row A and B).
    curve_clip: Option<atomik_model::CurvePatternDoc>,
    /// The drum generator panels' pattern clipboard.
    drum_clip: Option<atomik_model::DrumPatternDoc>,
    /// The visible page of each drum generator panel (view state).
    pages: BTreeMap<DeviceKey, usize>,
    /// What the cells of each drum generator panel edit (survives rebuilds).
    fx_modes: BTreeMap<DeviceKey, u8>,
    /// The pattern name (or macro name) being edited on a panel.
    rename: Option<Rename>,
    /// A pointer drag is selecting in the name being typed.
    rename_drag: bool,
    /// The hover tooltips of the BYPASS and EDIT buttons show (the "Show tooltips" setting).
    button_tips: bool,
    /// Hovering a control shows its name and value, not only while it is automated or driven.
    value_tips: bool,
    /// How far a knob or fader has to be dragged to sweep its range.
    knob_range: widget::KnobRange,
    /// The device the patch browser is aimed at: its patch name is drawn in the browse colour.
    patch_browse: Option<DeviceKey>,
    /// The container whose inside is shown: the local keys from the top level down (empty =
    /// the top level). View state, not in the document.
    scope: Vec<DeviceKey>,
    /// The display names of the containers of `scope` (for the breadcrumb).
    scope_names: Vec<String>,
    /// A scope change decided by a gesture, applied after the actions of that event were lifted.
    pending_scope: Option<Vec<DeviceKey>>,
    /// Actions already carrying absolute (path) keys, appended after the lifted ones.
    direct: Vec<UiAction>,
    /// Macro params of the shown devices: view key to (param, macro, driven by this scope's
    /// container).
    driven: BTreeMap<DeviceKey, Vec<(String, u8, bool)>>,
    /// The params of the shown devices that have an automation lane (top level only): view key
    /// to param keys, recomputed from the document at every sync.
    automated: BTreeMap<DeviceKey, Vec<String>>,
    /// The values the controls show instead of the stored ones (the automation at the playhead,
    /// see [`RackView::set_shown_values`]); top level only.
    shown: atomik_model::ShownValues,
    /// Counts the changes of `shown`; with the document revision it names a kept overlay.
    shown_gen: u64,
    /// The revision of the document the host hands the next calls (see
    /// [`Self::set_doc_revision`]).
    doc_rev: Option<u64>,
    /// The document with `shown` laid over it, kept while neither moves (see
    /// `RackView::shown_doc`).
    shown_memo: Option<container_input::ShownMemo>,
    /// How many times that overlay was built (a diagnostic, see [`Self::shown_doc_builds`]).
    shown_builds: u64,
    /// The kept overlay the devices were last synced with: while a sync gets that very document
    /// the stored copies of the devices are known to be current.
    synced_shown: Option<Arc<RackDoc>>,
    /// The breadcrumb element under the pointer.
    crumb_hover: Option<CrumbHit>,
    /// Where the container of the scope sits among the devices of the rack (the place a device
    /// dragged out of it lands after); set on every sync inside a container.
    scope_rack_at: usize,
    /// The project, kept for the press that may start a drag out of an open container.
    host_doc: Option<RackDoc>,
    /// The containers the device being dragged may be dropped into (the model accepts the move).
    move_in_ok: Vec<DeviceKey>,
    /// The device being dragged may be dropped on the breadcrumb (the model accepts the move out).
    move_out_ok: bool,
    /// The open "map to macro" menu.
    macro_menu: Option<container_input::MacroMenu>,
    /// What the app knows about each plugin instance, by path key.
    plugin_status: BTreeMap<DeviceKey, PluginDeviceStatus>,
    /// The installed plugins (the browser group and the RELINK menu).
    plugin_catalog: Vec<PluginEntryInfo>,
    /// The open RELINK menu of a plugin panel.
    plugin_menu: Option<plugin_input::PluginMenu>,
    /// The stored names of the macros of the container in view (menu labels).
    scope_macros: [String; atomik_model::CONTAINER_MACROS],
    /// Levels the scope was left because its container disappeared, not yet reported.
    popped: usize,
    /// First revision of a new panel view (bumped when the scope changes, so the scene cache
    /// never mixes panels of two scopes).
    epoch: u64,
    /// Panel rebuilds so far, see [`Self::rebuild_count`].
    rebuilds: u64,
    /// The Workflow setting "Auto-route new devices" (default on): creating routes the device,
    /// deleting bridges its audio path. Shift at the create action inverts it for one device.
    auto_route: bool,
    /// The view works on the flat document of the unfolded containers (see [`inline`]).
    inline: bool,
    /// The frames around the inside of the unfolded containers.
    frames: Vec<inline::Frame>,
    /// The insert areas under the channels and buses (see [`insert_area`]).
    areas: Vec<insert_area::InsertArea>,
    /// The effects drawn stacked under a channel or bus (shown or hidden) and the send effects
    /// grouped under the master.
    stacked: BTreeSet<DeviceKey>,
    /// The send groups under the master section (see [`insert_area`]).
    sends: Vec<insert_area::SendGroup>,
    /// The master's insert area was clicked while the master was selected: an effect created
    /// now becomes a master insert instead of a send (cleared by any selection change).
    area_pick: Option<DeviceKey>,
}

/// What a [`Rename`] types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenameKind {
    /// A pattern name of a player panel.
    Pattern,
    /// A macro name of a container panel.
    Macro,
    /// The name of a target of a tonal balance panel, typed in place of its TARGET button.
    Target,
    /// The name of the device itself, on its plate.
    Device,
}

/// A device name, a pattern name or a macro name being edited in place.
#[derive(Debug, Clone)]
struct Rename {
    dev: usize,
    index: u8,
    field: TextField,
    kind: RenameKind,
}

fn param_cmd(key: &DeviceKey, param: &str, value: f32, merge: Option<u64>) -> UiAction {
    UiAction::Command(Command::SetParam {
        key: key.clone(),
        param: param.to_string(),
        value,
        merge,
    })
}

/// The command ids `RackView::command`: the device selection commands (its search field also takes the text commands, see `text_field::COMMAND_IDS`) handles, spelled out one by one (the command coverage
/// test in `atomik-app` checks them against the registry).
pub const COMMAND_IDS: &[&str] = &[
    "browser.cancel",
    "browser.create",
    "browser.move_down",
    "browser.move_up",
    "edit.delete",
    "edit.duplicate",
    "edit.select_all",
    "rack.add_column",
    "rack.add_insert_effect",
    "rack.add_send_effect",
    "rack.assign_send",
    "rack.auto_route",
    "rack.disconnect",
    "rack.extend_next",
    "rack.extend_prev",
    "rack.remove_column",
    "rack.select_group",
    "rack.select_next",
    "rack.select_prev",
];

impl RackView {
    /// Tells the view the song key (short name) and the chord of the lane at the playhead: the
    /// SONG tags of the Key & Chord and Arpeggiator panels that follow the song name them.
    pub fn set_song_harmony(&mut self, key: Option<String>, chord: Option<String>) {
        let now = (key, chord);
        if self.song_harmony != now {
            self.song_harmony = now;
            for d in &mut self.devices {
                if d.spec.key_chord.is_some()
                    || d.spec.arp.is_some()
                    || d.spec.chord_wheel.is_some()
                {
                    d.revision += 1;
                    d.lists = [None, None];
                }
            }
            self.repaint = true;
        }
    }

    /// The song key and chord the SONG tags show ([`RackView::set_song_harmony`]).
    pub fn song_harmony(&self) -> (Option<&str>, Option<&str>) {
        (
            self.song_harmony.0.as_deref(),
            self.song_harmony.1.as_deref(),
        )
    }

    /// Tells the view the scales saved in the song (id and name, in the song's order): the scale
    /// strips of the CV Quantizers name and cycle through them.
    pub fn set_song_scales<'a>(
        &mut self,
        scales: impl ExactSizeIterator<Item = (u8, &'a str)> + Clone,
    ) {
        let same = self.song_scales.len() == scales.len()
            && self
                .song_scales
                .iter()
                .zip(scales.clone())
                .all(|((i, n), (j, m))| *i == j && n == m);
        if !same {
            self.song_scales = scales.map(|(i, n)| (i, n.to_owned())).collect();
            for d in &mut self.devices {
                if d.spec.scale_strip.is_some() {
                    d.revision += 1;
                    d.lists = [None, None];
                }
            }
            self.repaint = true;
        }
    }

    /// Tells the view the scale of the clip open in the piano roll (`None` when no clip is open
    /// or it has no scale): it enables the FROM CLIP button of the Key & Chord panels.
    pub fn set_clip_scale(&mut self, scale: Option<atomik_model::theory::Scale>) {
        if self.clip_scale != scale {
            self.clip_scale = scale;
            for d in &mut self.devices {
                if d.spec.key_chord.is_some() {
                    d.revision += 1;
                    d.lists = [None, None];
                }
            }
            self.repaint = true;
        }
    }

    /// Tells the panels which device is being sampled into (`None`: none): its SAMPLE button
    /// reads STOP. The app calls it when the state changes.
    pub fn set_sampling(&mut self, device: Option<DeviceKey>) {
        if self.sampling == device {
            return;
        }
        for d in &mut self.devices {
            if d.spec.samples.is_some() || d.spec.drum.is_some() || d.spec.slicer.is_some() {
                d.lists = [None, None];
            }
        }
        self.sampling = device;
    }

    /// Tells the panels which note player is previewing (`None`: none): its play button is lit.
    /// The app calls it when the state changes.
    pub fn set_previewing(&mut self, device: Option<DeviceKey>) {
        if self.previewing == device {
            return;
        }
        for d in &mut self.devices {
            if self.previewing.as_ref() == Some(&d.key) || device.as_ref() == Some(&d.key) {
                d.lists = [None, None];
                d.revision += 1;
            }
        }
        self.previewing = device;
        self.repaint = true;
    }

    /// Tells the panel of `key` the gain its loudness match applies, in dB (`None`: the match is
    /// off, nothing is drawn). The app calls it every frame; the value is shown to 0.1 dB and
    /// the panel is re-recorded only when that reading changes.
    pub fn set_match_gain(&mut self, key: &DeviceKey, db: Option<f32>) {
        let Some(i) = self.device_index(key) else {
            return;
        };
        let db = db.map(paint::match_reading);
        if self.devices[i].match_db == db {
            return;
        }
        self.devices[i].match_db = db;
        self.devices[i].bump_live();
        if self.flip == Flip::Front && !self.devices[i].folded {
            self.repaint = true;
        }
    }

    /// Tells the panel of `key` which A/B settings slot is live (`None`: the device holds one
    /// slot only and the plate shows no chip). The app calls it when the slots change.
    pub fn set_ab(&mut self, key: &DeviceKey, ab: Option<AbSide>) {
        let Some(i) = self.device_index(key) else {
            return;
        };
        if self.devices[i].ab == ab {
            return;
        }
        self.devices[i].ab = ab;
        // The chip is a hit target: rebuild the tree, and record the plate again.
        self.devices[i].lists = [None, None];
        self.devices[i].revision += 1;
        self.rebuild_tree();
        self.repaint = true;
    }

    /// The A/B slot the panel of `key` shows as live.
    pub fn ab_side(&self, key: &DeviceKey) -> Option<AbSide> {
        self.device_index(key).and_then(|i| self.devices[i].ab)
    }

    /// The A/B chip of the name plate of `key` (logical view coordinates), while the device holds
    /// two slots and its plate is unfolded.
    pub fn ab_chip_rect(&self, key: &DeviceKey) -> Option<Rect> {
        let d = &self.devices[self.device_index(key)?];
        paint::has_ab_chip(d.device.as_ref(), d.folded, d.ab)
            .then(|| self.panel_rect_to_view(paint::ab_chip_rect(d.height) + d.offset()))
    }

    /// The loudness match gain the panel of `key` shows, in dB.
    pub fn match_gain(&self, key: &DeviceKey) -> Option<f32> {
        self.device_index(key)
            .and_then(|i| self.devices[i].match_db)
    }

    /// The note player whose preview the panels show (see [`Self::set_previewing`]).
    pub fn previewing(&self) -> Option<&DeviceKey> {
        self.previewing.as_ref()
    }

    /// Gives the granular sampler panels the waveform peaks of pool asset `asset` (its content
    /// hash), replacing earlier ones; the panels that draw it are repainted. The app shares the
    /// pyramids it feeds the arrangement and the sample editor with.
    pub fn set_sample_peaks(&mut self, asset: &str, peaks: Arc<PeakPyramid>) {
        self.sample_peaks.insert(asset.to_string(), peaks);
        self.refresh_granular_panels(asset);
    }

    /// Forgets the peaks of `asset` (its audio was replaced or removed).
    pub fn clear_sample_peaks(&mut self, asset: &str) {
        if self.sample_peaks.remove(asset).is_some() {
            self.refresh_granular_panels(asset);
        }
    }

    /// Gives the Graintable panel of `key` the peaks of its live input, the oldest first (one per
    /// `atomik_devices::graintable::LIVE_BIN_MS`; the app reads them from the device's tap while
    /// the panel is on screen). The panel is re-recorded and a repaint asked for only when the
    /// peaks changed. Empty peaks clear them.
    pub fn set_graintable_live(&mut self, key: &DeviceKey, bins: &[f32]) {
        let same = self
            .graintable_live
            .get(key)
            .map_or(bins.is_empty(), |old| old.as_slice() == bins);
        if same {
            return;
        }
        if bins.is_empty() {
            self.graintable_live.remove(key);
        } else {
            let slot = self.graintable_live.entry(key.clone()).or_default();
            slot.clear();
            slot.extend_from_slice(bins);
        }
        let Some(i) = self.device_index(key) else {
            return;
        };
        let d = &mut self.devices[i];
        if d.spec.graintable.is_none() {
            return;
        }
        d.bump_live();
        d.lists = [None, None];
        self.repaint = true;
    }

    /// The live peaks the Graintable panel of `key` draws (empty without a feed).
    pub fn graintable_live(&self, key: &DeviceKey) -> &[f32] {
        self.graintable_live.get(key).map_or(&[], Vec::as_slice)
    }

    /// Re-records the granular panels that have a zone on `asset`.
    fn refresh_granular_panels(&mut self, asset: &str) {
        for d in &mut self.devices {
            let uses = (d.spec.granular.is_some() || d.spec.graintable.is_some())
                && d.device
                    .as_ref()
                    .is_some_and(|x| x.zones.iter().any(|z| z.asset == asset));
            if uses {
                d.revision += 1;
                d.lists = [None, None];
                self.repaint = true;
            }
        }
    }

    /// Tells the view which controls have a MIDI mapping (a dot on each; an outline on each
    /// while MIDI Learn is on, and in the warning colour on the one waiting for a hardware
    /// control).
    pub fn set_midi_marks(&mut self, marks: crate::MidiMarks) {
        if self.midi != marks {
            self.midi = marks;
            self.repaint = true;
        }
    }

    /// A view with no devices; call [`Self::sync`] with a document.
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            layout_provider: None,
            devices: Vec::new(),
            specs: BTreeMap::new(),
            sample_peaks: BTreeMap::new(),
            graintable_live: BTreeMap::new(),
            cache_ids: BTreeMap::new(),
            next_cache_id: 1,
            forced_skin: None,
            tree: ViewTree::new(Rect::ZERO, Hit::Rack),
            sockets: BTreeMap::new(),
            cables: Vec::new(),
            input_channels: 0,
            output_channels: 0,
            channels_off: atomik_core::ChannelsOff::NONE,
            synced: false,
            flip: Flip::Front,
            window_shown: true,
            cable_visibility: CableVisibility::Show,
            size: Size::new(800.0, 600.0),
            scale: 1.0,
            zoom: 1.0,
            scroll: Vec2::ZERO,
            pointer: Point::ZERO,
            hover: None,
            hover_cable: None,
            cv_activity: BTreeMap::new(),
            early_cables: Vec::new(),
            drag: Drag::None,
            next_merge: 1,
            selected: None,
            selection: BTreeSet::new(),
            anchor: None,
            roles: Roles::defaults(crate::keymap::Os::host()),
            browser: Browser {
                show_console: true,
                ..Browser::default()
            },
            toast: None,
            toast_kind: crate::paint::NoticeKind::default(),
            sampling: None,
            previewing: None,
            midi: crate::MidiMarks::default(),
            clip_scale: None,
            song_harmony: (None, None),
            song_scales: Vec::new(),
            repaint: true,
            content_height: 0.0,
            columns: 1,
            column_target: 0,
            context_slot: None,
            bound_effect: None,
            context_new_column: false,
            tick_clock: None,
            lights_clock: None,
            insert_at: None,
            insert_in: None,
            plus: None,
            unfold: None,
            navigator: false,
            nav_hover: false,
            nav_layout: 0,
            nav_revision: 0,
            nav_cache: None,
            single_column: false,
            inserts_hidden: BTreeSet::new(),
            show_links: false,
            links: BTreeSet::new(),
            outputs: BTreeMap::new(),
            groups: BTreeMap::new(),
            cpu: BTreeMap::new(),
            locked: None,
            console_seen: None,
            drop_hover: None,
            drop_pad: None,
            lib_drop: false,
            patch_peek: None,
            pads: BTreeMap::new(),
            sens: BTreeMap::new(),
            sc_menu: None,
            ref_menu: None,
            tonal_menu: None,
            choice_menu: None,
            eq_menu: None,
            io: crate::io_panel::IoView::default(),
            big: crate::big_meter::BigMeter::default(),
            big_window_dirty: false,
            edits: BTreeMap::new(),
            pattern_clip: None,
            curve_clip: None,
            drum_clip: None,
            pages: BTreeMap::new(),
            fx_modes: BTreeMap::new(),
            rename: None,
            rename_drag: false,
            button_tips: true,
            value_tips: false,
            knob_range: widget::KnobRange::default(),
            patch_browse: None,
            scope: Vec::new(),
            scope_names: Vec::new(),
            pending_scope: None,
            direct: Vec::new(),
            driven: BTreeMap::new(),
            automated: BTreeMap::new(),
            shown: Default::default(),
            shown_gen: 0,
            doc_rev: None,
            shown_memo: None,
            shown_builds: 0,
            synced_shown: None,
            crumb_hover: None,
            scope_rack_at: 0,
            host_doc: None,
            move_in_ok: Vec::new(),
            move_out_ok: false,
            macro_menu: None,
            plugin_status: BTreeMap::new(),
            plugin_catalog: Vec::new(),
            plugin_menu: None,
            scope_macros: Default::default(),
            popped: 0,
            epoch: 0,
            rebuilds: 0,
            auto_route: true,
            inline: false,
            frames: Vec::new(),
            areas: Vec::new(),
            stacked: BTreeSet::new(),
            sends: Vec::new(),
            area_pick: None,
        }
    }

    /// Uses hand-made panel layouts where `provider` returns one (auto-layout otherwise).
    pub fn set_layout_provider(&mut self, provider: LayoutProvider) {
        self.layout_provider = Some(provider);
        self.specs.clear();
        self.synced = false;
    }

    /// The theme.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Replaces the theme (re-records every panel).
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        self.synced = false;
        for d in &mut self.devices {
            d.revision += 1;
            d.lists = [None, None];
        }
        self.nav_cache = None;
        self.repaint = true;
    }

    /// Lays the columns out as one column (the devices stack in rack order), or as they are.
    /// View state: the document keeps its columns.
    pub fn set_single_column(&mut self, single: bool) {
        if single != self.single_column {
            self.single_column = single;
            self.synced = false;
            self.repaint = true;
        }
    }

    /// Whether the columns are laid out as one.
    pub fn single_column(&self) -> bool {
        self.single_column
    }

    /// How many columns the view lays out for `doc`: one inside a container or in the single
    /// column view, else the document's.
    fn laid_columns(&self, doc: &RackDoc, scoped: bool) -> u16 {
        if scoped || self.single_column {
            1
        } else {
            doc.columns.max(1)
        }
    }

    /// Aims the patch browse colour at device `key` (or at none): its patch name is drawn in
    /// orange while the file browser applies patches to it.
    pub fn set_patch_browse(&mut self, key: Option<DeviceKey>) {
        if self.patch_browse == key {
            return;
        }
        let old = std::mem::replace(&mut self.patch_browse, key);
        for d in &mut self.devices {
            if Some(&d.key) == old.as_ref() || Some(&d.key) == self.patch_browse.as_ref() {
                d.revision += 1;
                d.lists = [None, None];
            }
        }
        self.repaint = true;
    }

    /// Shows or hides the hover tooltips of the buttons the rack explains by itself (BYPASS,
    /// a return's EDIT). The names of jacks and presets and the value readout of a drag stay.
    pub fn set_button_tips(&mut self, on: bool) {
        if on != self.button_tips {
            self.button_tips = on;
            self.repaint = true;
        }
    }

    /// Shows the name and value of every control under the pointer (default: only a control that
    /// is automated or driven by a macro says so).
    pub fn set_value_tips(&mut self, on: bool) {
        if on != self.value_tips {
            self.value_tips = on;
            self.repaint = true;
        }
    }

    /// Sets how far a knob or fader has to be dragged to sweep its range.
    pub fn set_knob_range(&mut self, range: widget::KnobRange) {
        self.knob_range = range;
    }

    /// Draws the console links (channel `out` and `send{k}` to the master) as cables, or hides
    /// them (the default): a channel then reads "Output: Master" instead.
    pub fn set_show_console_links(&mut self, show: bool) {
        if show != self.show_links {
            self.show_links = show;
            self.hover_cable = None;
            self.repaint = true;
        }
    }

    /// Whether the console links are drawn as cables.
    pub fn show_console_links(&self) -> bool {
        self.show_links
    }

    /// Whether a device is being dragged out of the device browser (Escape cancels it).
    pub fn is_browser_dragging(&self) -> bool {
        matches!(self.drag, Drag::Browser { .. })
    }

    /// The tooltip of the locked Master Section.
    pub const MASTER_LOCKED_TEXT: &'static str =
        "The Master Section is locked: it cannot be moved or deleted";

    /// Whether `key` is the Master Section while it is the first device of the rack: it cannot
    /// be moved, deleted or have a device placed above it.
    pub fn is_locked(&self, key: &DeviceKey) -> bool {
        self.locked.as_ref() == Some(&self.local_key(key))
    }

    /// The output display of a channel ("Output: Master", ...) or of the master (where `main`
    /// goes); `None` for any other device.
    pub fn output_display(&self, key: &DeviceKey) -> Option<&OutputDisplay> {
        self.outputs.get(&self.local_key(key))
    }

    /// The document devices shown in the rack, in rack order: every one, the channels, buses
    /// and the master included.
    fn shown<'a>(&self, doc: &'a RackDoc, registry: &Registry) -> Vec<&'a RackDevice> {
        self.displayed(doc, registry)
    }

    // ------------------------------------------------------------------ sync

    /// Updates the views from the document. Emits nothing. Cheap when nothing changed;
    /// only devices whose data changed are re-recorded. Inside a container (see
    /// [`Self::set_scope`]) the views show that container's inside; a scope whose container no
    /// longer exists is left for the nearest one that does.
    pub fn sync(&mut self, doc: &RackDoc, registry: &Registry) {
        self.prune_device_maps(doc);
        let view = self.prepare(doc, registry);
        self.sync_in(&view, registry);
    }

    /// [`Self::sync`] on the document of the current scope (`doc` is the scope's view
    /// document, see [`Self::prepare`]).
    fn sync_in(&mut self, doc: &RackDoc, registry: &Registry) {
        let stacks = self.stacks(doc, registry);
        let send_stacks = self.send_stacks(doc, registry, &stacks);
        let shown = self.displayed_with(doc, &stacks, &send_stacks);
        let trailing = usize::from(!self.scope.is_empty());
        let same_structure = self.synced
            && self.input_channels == doc.input_channels
            && self.output_channels == doc.output_channels
            && self.channels_off == doc.channels_off
            && self.columns == self.laid_columns(doc, trailing == 1)
            && self.devices.len() == shown.len() + 1 + trailing
            && self.devices[1..=shown.len()]
                .iter()
                .zip(&shown)
                .all(|(v, d)| {
                    v.key == d.key
                        && (trailing == 1 || v.column == d.column.min(self.columns - 1))
                        && match inline::strip_of(d) {
                            Some(_) => v.is_interface() && v.folded == self.strip_folded(),
                            None => true,
                        }
                        && (inline::strip_of(d).is_some()
                            || v.device
                            .as_ref()
                            .is_some_and(|s| s.type_id == d.type_id && s.folded == d.folded)
                        && v.device
                            .as_ref()
                            .is_some_and(|s| plugin_signature(s) == plugin_signature(d))
                        && v.desc_id == descriptor_id(registry, d)
                        // The gain tool's BLEND knob comes and goes with its mode.
                        && v.desc.as_ref().is_none_or(|desc| {
                            crate::gain_panel::blend_shown(desc, v.device.as_ref())
                                == crate::gain_panel::blend_shown(desc, Some(d))
                        })
                        // An audio track's panel opens and closes with its tuner.
                        && (v.fx != Some(FxKind::AudioTrack)
                            || v.spec.fx.is_some() == v.analyser.tuner_on))
                });
        if !same_structure || !self.areas_current(doc, &stacks, &send_stacks) {
            self.synced_shown = None;
            self.rebuild(doc, registry);
            self.repaint = true;
            return;
        }
        // The stored copies of the devices came from this very document: nothing to compare.
        let same_doc = self
            .synced_shown
            .as_ref()
            .is_some_and(|a| std::ptr::eq(Arc::as_ptr(a), doc));
        let mut renewed = false;
        for (i, d) in shown.iter().enumerate() {
            let d: &RackDevice = d;
            if inline::strip_of(d).is_some() {
                continue;
            }
            let driven = self.driven_for(&d.key);
            let automated = self.automated_for(&d.key);
            let has_channel = doc.console.channel_of(&d.key).is_some();
            let locked = doc.console.is_locked(&d.key);
            let v = &mut self.devices[i + 1];
            if (!same_doc && v.device.as_ref() != Some(d))
                || v.driven != driven
                || v.automated != automated
                || v.locked != locked
                || v.has_channel != has_channel
            {
                renewed |= v.device.as_ref().is_some_and(|old| old.name != d.name);
                v.driven = driven;
                v.automated = automated;
                v.has_channel = has_channel;
                v.locked = locked;
                v.name.clone_from(&d.name);
                v.accent = self.theme.accent_for(d);
                v.device = Some(d.clone());
                if v.spec.fx.is_some_and(|f| f.headphone.is_some()) {
                    v.hp = crate::headphone_panel::graph_of(v.desc.as_ref(), d, v.hp.take());
                }
                if v.spec.seq.is_some() || v.spec.drum_gen.is_some() {
                    let last = pattern_count(d) - 1;
                    if v.edit > last {
                        v.edit = last;
                        self.edits.insert(v.key.clone(), last);
                    }
                }
                v.revision += 1;
                if let Some(n) = self.tree.find(|h| *h == Hit::Device(i + 1)) {
                    self.tree.mark_dirty(n);
                }
                self.repaint = true;
            }
            // The pad names follow the zones and the pool: a drop adds zones to a device that
            // keeps its place, so the panel is not rebuilt for it.
            let v = &mut self.devices[i + 1];
            let names = if v.spec.drum.is_some() {
                Some(drum_pad_names(d, doc))
            } else if v.spec.drum_gen.is_some() {
                Some(linked_pad_names(d, doc))
            } else {
                None
            };
            if let Some(names) = names
                && v.pad_names != names
            {
                v.pad_names = names;
                v.revision += 1;
                self.repaint = true;
            }
            // The strip's text also follows the pool (an asset registered or renamed).
            let v = &mut self.devices[i + 1];
            if v.spec.granular.is_some() || v.spec.graintable.is_some() {
                let sample = crate::granular_panel::sample_info(d, doc);
                if v.sample != sample {
                    v.sample = sample;
                    v.revision += 1;
                    self.repaint = true;
                }
            }
        }
        let cables_changed = self.cables != doc.cables;
        if cables_changed {
            self.cables.clone_from(&doc.cables);
            for v in &mut self.devices {
                if v.spec.drum.is_some() {
                    let now = pad_cabled_of(&v.key, &doc.cables);
                    if now != v.pad_cabled {
                        v.pad_cabled = now;
                        v.revision += 1;
                    }
                }
                if v.fx == Some(FxKind::Character) {
                    let now = cv_cabled_of(&v.key, &doc.cables);
                    if now != v.cv {
                        v.cv = now;
                        v.revision += 1;
                    }
                }
            }
            if let Some(h) = &self.hover_cable
                && !self.cables.contains(h)
            {
                self.hover_cable = None;
            }
            self.repaint = true;
        }
        self.refresh_sidechain(doc);
        self.refresh_master(doc);
        self.refresh_io();
        self.refresh_console(doc, registry, cables_changed || renewed);
        self.refresh_mix(doc, registry);
        self.refresh_groups(doc);
        self.synced_shown = self
            .shown_memo
            .as_ref()
            .filter(|m| std::ptr::eq(Arc::as_ptr(&m.doc), doc))
            .map(|m| m.doc.clone());
    }

    /// Re-reads the group chips from `doc`'s console.
    fn refresh_groups(&mut self, doc: &RackDoc) {
        let groups = group_chip::chips_of(doc);
        if groups != self.groups {
            self.groups = groups;
            self.repaint = true;
        }
    }

    /// Re-reads the master panel data (return effect names, key-in state) from `doc`.
    fn refresh_master(&mut self, doc: &RackDoc) {
        let data = crate::master_panel::master_data(doc);
        for v in &mut self.devices {
            if v.device
                .as_ref()
                .is_none_or(|d| d.type_id != crate::master_panel::MASTER_TYPE)
            {
                continue;
            }
            if v.master != data {
                v.master.clone_from(&data);
                v.revision += 1;
                self.repaint = true;
            }
        }
    }

    /// Re-reads the console links, the output displays and the master lock from `doc` (when
    /// `force`, its cables or a device name changed, or the console's members changed).
    fn refresh_console(&mut self, doc: &RackDoc, registry: &Registry, force: bool) {
        let seen = (
            doc.console.master.clone(),
            doc.console
                .channels
                .iter()
                .map(|c| c.channel.clone())
                .collect::<Vec<_>>(),
        );
        if !force && self.console_seen.as_ref() == Some(&seen) {
            return;
        }
        self.console_seen = Some(seen);
        let links = console_links::links_of(doc);
        let outputs = console_links::displays_of(doc, registry);
        let locked = doc
            .console
            .master
            .clone()
            .filter(|m| doc.devices.first().is_some_and(|d| &d.key == m));
        if links != self.links || outputs != self.outputs || locked != self.locked {
            self.repaint = true;
        }
        self.links = links;
        self.outputs = outputs;
        self.locked = locked;
    }

    /// Re-reads which device keys each compressor panel (cables or names changed).
    fn refresh_sidechain(&mut self, doc: &RackDoc) {
        for v in &mut self.devices {
            if v.fx != Some(FxKind::Compressor) {
                continue;
            }
            let now = sidechain::current_name(doc, &v.key);
            if now != v.sc {
                v.sc = now;
                v.revision += 1;
                self.repaint = true;
            }
        }
    }

    /// The panel of an audio track: with the tuner display when it is shown, shorter when not
    /// (both cached, the second under its own key).
    fn audio_track_spec(&mut self, desc: &DeviceDescriptor, tuner_on: bool) -> Arc<PanelSpec> {
        if tuner_on {
            return self.spec_for(desc.type_id, Some(desc), false);
        }
        let key = format!("{}#tuner-off", desc.type_id);
        Arc::clone(
            self.specs
                .entry(key)
                .or_insert_with(|| Arc::new(crate::fx_layout::audio_track_layout(desc, false))),
        )
    }

    fn spec_for(
        &mut self,
        type_id: &str,
        desc: Option<&DeviceDescriptor>,
        samples: bool,
    ) -> Arc<PanelSpec> {
        if let Some(s) = self.specs.get(type_id) {
            return Arc::clone(s);
        }
        let spec = match (desc, self.layout_provider.and_then(|f| f(type_id))) {
            (Some(d), _) if type_id == autolayout::DRUM_TYPE => autolayout::drum_layout(d),
            (Some(d), _) if type_id == autolayout::SLICER_TYPE => autolayout::slicer_layout(d),
            (Some(d), _) if type_id == seq_panel::SEQ_TYPE => seq_panel::seq_layout(d),
            (Some(d), _) if type_id == seq_panel::CV_SEQ_TYPE => seq_panel::cv_seq_layout(d),
            (Some(d), _) if type_id == crate::drum_gen_panel::DRUM_GEN_TYPE => {
                crate::drum_gen_panel::drum_gen_layout(d)
            }
            (Some(d), _) if type_id == container_panel::CONTAINER_TYPE => {
                container_panel::container_layout(d)
            }
            (Some(d), _) if crate::mix_panel::is_mix_type(type_id) => {
                crate::mix_panel::mix_layout(d)
            }
            (Some(d), _) if type_id == crate::master_panel::MASTER_TYPE => {
                crate::master_panel::master_layout(d)
            }
            (Some(d), _) if type_id == crate::modsrc_panel::MODSRC_TYPE => {
                crate::modsrc_panel::modsrc_layout(d)
            }
            (Some(d), _) if type_id == crate::wavetable_panel::WAVETABLE_TYPE => {
                crate::wavetable_panel::wavetable_layout(d)
            }
            (Some(d), _) if type_id == crate::fm_panel::FM_TYPE => crate::fm_panel::fm_layout(d),
            (Some(d), _) if type_id == crate::fm6_panel::FM6_TYPE => {
                crate::fm6_panel::fm6_layout(d)
            }
            (Some(d), _) if type_id == crate::graintable_panel::GRAINTABLE_TYPE => {
                crate::graintable_panel::graintable_layout(d)
            }
            (Some(d), _) if type_id == crate::organ_panel::ORGAN_TYPE => {
                crate::organ_panel::organ_layout(d)
            }
            (Some(d), _) if type_id == crate::granular_panel::GRANULAR_TYPE => {
                crate::granular_panel::granular_layout(d)
            }
            (Some(d), _) if type_id == crate::plucked_panel::PLUCKED_TYPE => {
                crate::plucked_panel::plucked_layout(d)
            }
            (Some(d), _) if type_id == crate::physical_panel::PHYSICAL_TYPE => {
                crate::physical_panel::physical_layout(d)
            }
            (Some(d), _) if type_id == crate::arp_panel::ARP_TYPE => {
                crate::arp_panel::arp_layout(d)
            }
            (Some(d), _) if type_id == crate::chord_wheel_panel::CHORD_WHEEL_TYPE => {
                crate::chord_wheel_panel::chord_wheel_layout(d)
            }
            (Some(d), _) if type_id == crate::key_chord_panel::KEY_CHORD_TYPE => {
                crate::key_chord_panel::key_chord_layout(d)
            }
            (Some(d), _) if type_id == crate::scale_strip::QUANTIZER_TYPE => {
                crate::scale_strip::quantizer_layout(d)
            }
            (Some(d), _) if crate::fx::FxKind::of(type_id).is_some() => {
                crate::fx_layout::fx_layout(
                    crate::fx::FxKind::of(type_id).unwrap_or(crate::fx::FxKind::Reverb),
                    d,
                )
            }
            (Some(d), Some(layout)) => autolayout::from_panel_layout(layout, d),
            (Some(d), None) if samples => autolayout::auto_layout_with_samples(d),
            (Some(d), None) => autolayout::auto_layout(d),
            (None, _) => PanelSpec {
                height_units: 1,
                samples: None,
                drum: None,
                slicer: None,
                fx: None,
                seq: None,
                drum_gen: None,
                arp: None,
                key_chord: None,
                scale_strip: None,
                chord_wheel: None,
                modsrc: None,
                wavetable: None,
                fm: None,
                fm6: None,
                graintable: None,
                granular: None,
                container: None,
                plugin: None,
                front: Vec::new(),
                front_sections: Vec::new(),
                back: Vec::new(),
                back_sections: Vec::new(),
            },
        };
        let spec = Arc::new(spec);
        // The interface spec depends on the channel count, so it is not cached by type.
        if desc.is_some_and(|d| !d.sockets.is_empty() || !d.params.is_empty())
            && type_id != crate::interface::INTERFACE_TYPE_ID
        {
            self.specs.insert(type_id.to_string(), Arc::clone(&spec));
        }
        spec
    }

    fn cache_id(&mut self, key: &DeviceKey) -> u64 {
        if let Some(id) = self.cache_ids.get(key) {
            return *id;
        }
        let id = self.next_cache_id;
        self.next_cache_id += 1;
        self.cache_ids.insert(key.clone(), id);
        id
    }

    fn rebuild(&mut self, doc: &RackDoc, registry: &Registry) {
        self.rebuilds += 1;
        let mut old: BTreeMap<DeviceKey, DeviceView> =
            self.devices.drain(..).map(|d| (d.key.clone(), d)).collect();
        let unit = f64::from(RACK_UNIT);

        let scoped = !self.scope.is_empty();
        let (iface_desc, iface_key, iface_name, iface_caption) = if scoped {
            (
                boundary_in_descriptor(),
                DeviceKey(BOUNDARY_KEY.to_string()),
                "Container",
                "INPUT",
            )
        } else {
            (
                interface_descriptor(doc.input_channels, doc.output_channels),
                DeviceKey(INTERFACE_KEY.to_string()),
                "Audio I/O",
                "AUDIO I/O",
            )
        };
        let spec = self.spec_for(iface_desc.type_id, Some(&iface_desc), false);
        let cache_id = self.cache_id(&self.abs_key(&iface_key));
        let prev = old.remove(&iface_key);
        let same = prev
            .as_ref()
            .is_some_and(|p| p.desc.map(|d| d.sockets.len()) == Some(iface_desc.sockets.len()));
        let (revision, lists) = match prev {
            Some(p) if same => (p.revision, p.lists),
            Some(p) => (p.revision + 1, [None, None]),
            None => (self.epoch, [None, None]),
        };
        let height = spec.height();
        self.devices.push(DeviceView {
            key: iface_key,
            name: iface_name.into(),
            caption: iface_caption.into(),
            accent: self.theme.accent_for_type(iface_desc.type_id),
            desc: Some(iface_desc),
            device: None,
            spec,
            samples: false,
            pad: 1,
            pad_names: Vec::new(),
            pad_cabled: [false; 16],
            sens: autolayout::DEFAULT_SLICE_SENSITIVITY,
            edit: 0,
            page: 0,
            fx_mode: 0,
            fx: None,
            meters: Vec::new(),
            match_db: None,
            ab: None,
            scope: crate::modsrc_panel::Scope::new(),
            sample: None,
            analyser: Default::default(),
            resonance: Default::default(),
            hp: None,
            master: Default::default(),
            mix: Default::default(),
            sc: None,
            cv: [false; 2],
            anim: 0,
            live: 0,
            mini: None,
            driven: Vec::new(),
            automated: Vec::new(),
            has_channel: false,
            locked: false,
            plugin_status: PluginDeviceStatus::default(),
            desc_id: 0,
            socket_device: None,
            x: 0.0,
            y: 0.0,
            column: 0,
            height,
            folded: false,
            cache_id,
            revision,
            lists,
        });
        // Each column stacks from its own top; the Audio I/O strip heads column 0.
        let columns = self.laid_columns(doc, scoped);
        let mut ys = vec![0.0; usize::from(columns)];
        ys[0] = height;
        // The insert area of a channel or bus takes room under its panel and under its stack.
        let stacks = self.stacks(doc, registry);
        let send_stacks = self.send_stacks(doc, registry, &stacks);
        let gaps = self.area_gaps(doc, &stacks, &send_stacks);

        for d in self.shown(doc, registry) {
            let column = d.column.min(columns - 1);
            let (x, y) = (columns::column_left(column), ys[usize::from(column)]);
            // The strips of an unfolded container have no device behind them.
            if let Some(out) = inline::strip_of(d) {
                let prev = old.remove(&d.key);
                let view = self.strip_view(d, out, x, y, column, prev);
                ys[usize::from(column)] += view.height;
                self.devices.push(view);
                continue;
            }
            let desc = registry.get(&d.type_id).map(|f| *f.descriptor);
            let desc_id = descriptor_id(registry, d);
            let samples = registry.takes_samples(&d.type_id);
            let tuner_on = old.get(&d.key).is_some_and(|p| p.analyser.tuner_on);
            let spec = match (&d.plugin, &desc) {
                (Some(p), Some(dd)) => self.plugin_spec(&d.type_id, dd, p),
                (None, Some(dd)) if d.type_id == AUDIO_TRACK_TYPE => {
                    self.audio_track_spec(dd, tuner_on)
                }
                _ => self.spec_for(&d.type_id, desc.as_ref(), samples),
            };
            let plugin_status = self
                .plugin_status
                .get(&self.abs_key(&d.key))
                .cloned()
                .unwrap_or_default();
            let height = if d.folded { unit / 2.0 } else { spec.height() };
            let cache_id = self.cache_id(&self.abs_key(&d.key));
            let pad = self.pads.get(&d.key).copied().unwrap_or(1).clamp(1, 16);
            let pad_names = if spec.drum.is_some() {
                drum_pad_names(d, doc)
            } else if spec.drum_gen.is_some() {
                linked_pad_names(d, doc)
            } else {
                Vec::new()
            };
            let pad_cabled = if spec.drum.is_some() {
                pad_cabled_of(&d.key, &doc.cables)
            } else {
                [false; 16]
            };
            let sens = self
                .sens
                .get(&d.key)
                .copied()
                .unwrap_or(autolayout::DEFAULT_SLICE_SENSITIVITY);
            let edit = if spec.seq.is_some() || spec.drum_gen.is_some() {
                self.edits
                    .get(&d.key)
                    .copied()
                    .unwrap_or(0)
                    .min(pattern_count(d) - 1)
            } else if spec.chord_wheel.is_some() {
                self.edits
                    .get(&d.key)
                    .copied()
                    .unwrap_or(0)
                    .min(crate::chord_wheel_panel::SLOTS - 1)
            } else {
                0
            };
            let page = if spec.drum_gen.is_some() {
                let wanted = self.pages.get(&d.key).copied().unwrap_or(0);
                let length = d
                    .drums
                    .as_ref()
                    .and_then(|x| x.patterns.get(edit))
                    .map_or(16, |p| p.length);
                crate::drum_gen_panel::clamp_page(wanted, length)
            } else {
                0
            };
            let fx_mode = self.fx_modes.get(&d.key).copied().unwrap_or(0);
            let fx = FxKind::of(&d.type_id);
            let sc = if fx == Some(FxKind::Compressor) {
                sidechain::current_name(doc, &d.key)
            } else {
                None
            };
            let driven = self.driven_for(&d.key);
            let automated = self.automated_for(&d.key);
            let has_channel = doc.console.channel_of(&d.key).is_some();
            let locked = doc.console.is_locked(&d.key);
            let mut prev = old.remove(&d.key);
            let meters = prev.as_ref().map(|p| p.meters.clone()).unwrap_or_default();
            let match_db = prev.as_ref().and_then(|p| p.match_db);
            let ab = prev.as_ref().and_then(|p| p.ab);
            let mix = prev.as_ref().map(|p| p.mix.clone()).unwrap_or_default();
            let anim = prev.as_ref().map_or(0, |p| p.anim);
            let live = prev.as_ref().map_or(0, |p| p.live);
            let mini = prev.as_mut().and_then(|p| p.mini.take());
            let scope = prev
                .as_mut()
                .map(|p| std::mem::take(&mut p.scope))
                .unwrap_or_default();
            let analyser = prev
                .as_mut()
                .map(|p| std::mem::take(&mut p.analyser))
                .unwrap_or_default();
            let resonance = prev
                .as_mut()
                .map(|p| std::mem::take(&mut p.resonance))
                .unwrap_or_default();
            let cv = if fx == Some(FxKind::Character) {
                cv_cabled_of(&d.key, &doc.cables)
            } else {
                [false; 2]
            };
            let master = if d.type_id == crate::master_panel::MASTER_TYPE {
                crate::master_panel::master_data(doc)
            } else {
                Default::default()
            };
            let sample = if spec.granular.is_some() {
                crate::granular_panel::sample_info(d, doc)
            } else {
                None
            };
            let hp = if spec.fx.is_some_and(|f| f.headphone.is_some()) {
                crate::headphone_panel::graph_of(
                    desc.as_ref(),
                    d,
                    prev.as_ref().and_then(|p| p.hp.clone()),
                )
            } else {
                None
            };
            let (revision, lists) = match prev {
                Some(p)
                    if p.device.as_ref() == Some(d)
                        && p.driven == driven
                        && p.automated == automated
                        && p.has_channel == has_channel
                        && p.locked == locked
                        && p.pad == pad
                        && p.pad_names == pad_names
                        && p.pad_cabled == pad_cabled
                        && p.sens == sens
                        && p.edit == edit
                        && p.page == page
                        && p.plugin_status == plugin_status
                        && p.master == master
                        && p.cv == cv
                        && p.sample == sample
                        && p.sc == sc =>
                {
                    (p.revision, p.lists)
                }
                Some(p) => (p.revision + 1, [None, None]),
                None => (self.epoch, [None, None]),
            };
            self.devices.push(DeviceView {
                key: d.key.clone(),
                name: d.name.clone(),
                caption: desc.map_or_else(|| d.type_id.clone(), |x| x.name.to_uppercase()),
                accent: self.theme.accent_for(d),
                desc,
                device: Some(d.clone()),
                spec,
                samples,
                pad,
                pad_names,
                pad_cabled,
                sens,
                edit,
                page,
                fx_mode,
                fx,
                meters,
                match_db,
                ab,
                scope,
                sample,
                analyser,
                resonance,
                hp,
                master,
                mix,
                sc,
                cv,
                anim,
                live,
                mini,
                driven,
                automated,
                has_channel,
                locked,
                plugin_status,
                desc_id,
                socket_device: None,
                x,
                y,
                column,
                height,
                folded: d.folded,
                cache_id,
                revision,
                lists,
            });
            ys[usize::from(column)] += height + gaps.get(&d.key).copied().unwrap_or(0.0);
        }
        let y = ys[0];
        if scoped {
            let desc = boundary_out_descriptor();
            let key = DeviceKey(format!("{BOUNDARY_KEY}~out"));
            let spec = self.spec_for(desc.type_id, Some(&desc), false);
            let cache_id = self.cache_id(&self.abs_key(&key));
            let prev = old.remove(&key);
            let (revision, lists) = match prev {
                Some(p) => (p.revision, p.lists),
                None => (self.epoch, [None, None]),
            };
            let height = spec.height();
            self.devices.push(DeviceView {
                key,
                name: "Container".into(),
                caption: "OUTPUT".into(),
                accent: self.theme.accent_for_type(desc.type_id),
                desc: Some(desc),
                device: None,
                spec,
                samples: false,
                pad: 1,
                pad_names: Vec::new(),
                pad_cabled: [false; 16],
                sens: autolayout::DEFAULT_SLICE_SENSITIVITY,
                edit: 0,
                page: 0,
                fx_mode: 0,
                fx: None,
                meters: Vec::new(),
                match_db: None,
                ab: None,
                scope: crate::modsrc_panel::Scope::new(),
                sample: None,
                analyser: Default::default(),
                resonance: Default::default(),
                hp: None,
                master: Default::default(),
                mix: Default::default(),
                sc: None,
                cv: [false; 2],
                anim: 0,
                live: 0,
                mini: None,
                driven: Vec::new(),
                automated: Vec::new(),
                has_channel: false,
                locked: false,
                plugin_status: PluginDeviceStatus::default(),
                desc_id: 0,
                socket_device: Some(DeviceKey(BOUNDARY_KEY.to_string())),
                x: 0.0,
                y,
                column: 0,
                height,
                folded: false,
                cache_id,
                revision,
                lists,
            });
            ys[0] += height;
        }
        self.nav_layout += 1;
        self.columns = columns;
        self.content_height = ys.iter().copied().fold(0.0, f64::max);
        self.compute_frames(doc);
        self.compute_areas(doc, &stacks, &send_stacks);
        self.cables.clone_from(&doc.cables);
        self.refresh_console(doc, registry, true);
        self.refresh_mix(doc, registry);
        self.refresh_groups(doc);
        self.input_channels = doc.input_channels;
        self.output_channels = doc.output_channels;
        self.channels_off = doc.channels_off;
        self.refresh_io();
        self.synced = true;
        self.prune_selection();
        // Indices may have shifted: drop transient state tied to them.
        // A cable is held by its sockets' names, which a re-layout does not change (a device
        // unfolded under it must not end the drag).
        if !matches!(self.drag, Drag::Pad { .. } | Drag::Cable { .. }) {
            self.drag = Drag::None;
        }
        self.set_insert(None);
        self.plus = None;
        self.unfold = None;
        self.hover = None;
        self.drop_hover = None;
        self.drop_pad = None;
        self.lib_drop = false;
        self.rename = None;
        self.rebuild_tree();
        self.clamp_scroll();
    }

    fn rebuild_tree(&mut self) {
        let focus_key = self.focused_control();
        let mut tree = ViewTree::new(Rect::new(-1e7, -1e7, 1e7, 1e7), Hit::Rack);
        let mut sockets = BTreeMap::new();
        let root = tree.root();
        for (i, d) in self.devices.iter().enumerate() {
            let off = d.offset();
            let dn = tree.add(root, d.rect(), Hit::Device(i), false);
            if !d.is_interface() {
                let pn = tree.add(
                    dn,
                    paint::plate_rect(d.height, d.folded) + off,
                    Hit::Plate(i),
                    false,
                );
                if self.locked.as_ref() != Some(&d.key) {
                    let name = paint::name_rect_for(
                        d.height,
                        d.folded,
                        d.has_strip_bypass(),
                        d.has_preview(),
                    );
                    tree.add(pn, name + off, Hit::Name(i), false);
                }
                let fc = paint::fold_button_center(d.height, d.folded) + off;
                tree.add(
                    pn,
                    Circle::new(fc, 8.0).bounding_box_rect(),
                    Hit::Fold(i),
                    false,
                );
                if d.has_lock() && !d.folded && self.flip == Flip::Front {
                    tree.add(
                        pn,
                        paint::lock_button_rect(d.height) + off,
                        Hit::StripLock(i),
                        false,
                    );
                }
                if d.has_strip_bypass() {
                    let bypass = if d.has_preview() {
                        paint::player_bypass_rect(d.height, d.folded)
                    } else {
                        paint::bypass_button_rect(d.height, d.folded)
                    };
                    tree.add(pn, bypass + off, Hit::Bypass(i), false);
                }
                if d.has_preview() {
                    tree.add(
                        pn,
                        paint::preview_button_rect(d.height, d.folded) + off,
                        Hit::Preview(i),
                        false,
                    );
                }
                if self.flip == Flip::Front && paint::has_ab_chip(d.device.as_ref(), d.folded, d.ab)
                {
                    tree.add(pn, paint::ab_chip_rect(d.height) + off, Hit::Ab(i), false);
                }
                if self.flip == Flip::Front && paint::has_patch_strip(d.device.as_ref(), d.folded) {
                    let strip = paint::patch_strip(d.height);
                    for (rect, op) in [
                        (strip.prev, PatchOp::Previous),
                        (strip.name, PatchOp::Browse),
                        (strip.next, PatchOp::Next),
                        (strip.save, PatchOp::Save),
                    ] {
                        tree.add(pn, rect + off, Hit::Patch(i, op), false);
                    }
                }
                if d.fx == Some(FxKind::AudioTrack) && !d.folded && self.flip == Flip::Front {
                    tree.add(
                        pn,
                        paint::tuner_button_rect() + off,
                        Hit::TunerButton(i),
                        false,
                    );
                }
            }
            let Some(desc) = d.desc else { continue };
            if !d.folded {
                match self.flip {
                    Flip::Front => {
                        if let Some(strip) = d.spec.samples {
                            tree.add(
                                dn,
                                paint::button_halves(paint::sample_edit_button(strip)).0 + off,
                                Hit::Edit(i),
                                false,
                            );
                            tree.add(
                                dn,
                                paint::button_halves(paint::sample_edit_button(strip)).1 + off,
                                Hit::Sample(i),
                                false,
                            );
                        }
                        if let Some(dr) = d.spec.drum {
                            tree.add(dn, dr.pads + off, Hit::PadGrid(i), false);
                            for pad in 1..=16u8 {
                                let r = autolayout::drum_pad_rect(dr.pads, pad);
                                tree.add(dn, r + off, Hit::Pad(i, pad), false);
                            }
                            tree.add(
                                dn,
                                paint::button_halves(dr.edit).0 + off,
                                Hit::Edit(i),
                                false,
                            );
                            tree.add(
                                dn,
                                paint::button_halves(dr.edit).1 + off,
                                Hit::Sample(i),
                                false,
                            );
                            tree.add(dn, dr.to_channel + off, Hit::ToChannel(i), false);
                        }
                        if let Some(g) = d.spec.granular {
                            tree.add(
                                dn,
                                crate::granular_panel::wave_hit_area(g.wave) + off,
                                Hit::Wave(i),
                                false,
                            );
                        }
                        if let Some(sl) = d.spec.slicer {
                            tree.add(dn, sl.strip + off, Hit::Strip(i), false);
                            tree.add(dn, sl.sens + off, Hit::Sens(i), false);
                            tree.add(dn, sl.slice + off, Hit::SliceBtn(i), false);
                            tree.add(dn, sl.to_track + off, Hit::ToTrack(i), false);
                            tree.add(
                                dn,
                                paint::button_halves(sl.edit).0 + off,
                                Hit::Edit(i),
                                false,
                            );
                            tree.add(
                                dn,
                                paint::button_halves(sl.edit).1 + off,
                                Hit::Sample(i),
                                false,
                            );
                        }
                        if let Some(cp) = d.spec.container {
                            for b in [
                                ContainerButton::Fold,
                                ContainerButton::Open,
                                ContainerButton::Edit,
                                ContainerButton::ToChannel,
                            ] {
                                tree.add(dn, cp.button(b) + off, Hit::Container(i, b), false);
                            }
                            for (n, r) in cp.names.iter().enumerate() {
                                tree.add(dn, *r + off, Hit::MacroName(i, n as u8), false);
                            }
                        }
                        for (r, hit) in self.mix_hits(i) {
                            tree.add(dn, r + off, hit, false);
                        }
                        for (r, hit) in Self::plugin_hits(d, i) {
                            tree.add(dn, r + off, hit, false);
                        }
                        if let Some(sp) = d.spec.seq {
                            tree.add(
                                dn,
                                sp.preview + off,
                                Hit::Player(i, PlayerBtn::Seq(SeqButton::Preview)),
                                false,
                            );
                            for (b, r) in sp.buttons() {
                                tree.add(dn, r + off, Hit::Player(i, PlayerBtn::Seq(b)), false);
                            }
                        }
                        if let Some(dp) = d.spec.drum_gen {
                            let grid = Hit::Player(i, PlayerBtn::Drum(DrumButton::Grid));
                            tree.add(dn, dp.grid + off, grid, false);
                            for (b, r) in dp.buttons() {
                                tree.add(dn, r + off, Hit::Player(i, PlayerBtn::Drum(b)), false);
                            }
                        }
                        if let Some(ap) = d.spec.arp {
                            for (m, r) in ap.modes.iter().enumerate() {
                                let hit = Hit::Player(i, PlayerBtn::Mode(m as u8));
                                tree.add(dn, *r + off, hit, false);
                            }
                            for (m, r) in ap.rates.iter().enumerate() {
                                let hit = Hit::Player(i, PlayerBtn::Rate(m as u8));
                                tree.add(dn, *r + off, hit, false);
                            }
                            let dec = Hit::Player(i, PlayerBtn::OctaveDec);
                            tree.add(dn, ap.octave_dec + off, dec, false);
                            let inc = Hit::Player(i, PlayerBtn::OctaveInc);
                            tree.add(dn, ap.octave_inc + off, inc, false);
                            for (n, r) in ap.steps.iter().enumerate() {
                                let hit = Hit::Player(i, PlayerBtn::Step(n as u8));
                                tree.add(dn, *r + off, hit, false);
                            }
                        }
                        if let Some(kc) = d.spec.key_chord {
                            let hit = Hit::Player(i, PlayerBtn::FromClip);
                            tree.add(dn, kc.from_clip + off, hit, false);
                        }
                        if let Some(ss) = d.spec.scale_strip {
                            tree.add(dn, ss.tag + off, Hit::Player(i, PlayerBtn::ScaleTag), false);
                            tree.add(dn, ss.new + off, Hit::Player(i, PlayerBtn::ScaleNew), false);
                            tree.add(
                                dn,
                                ss.edit + off,
                                Hit::Player(i, PlayerBtn::ScaleEdit),
                                false,
                            );
                        }
                        if let Some(cw) = d.spec.chord_wheel {
                            let wheel = Hit::Player(i, PlayerBtn::Wheel(WheelButton::Wheel));
                            tree.add(dn, cw.wheel + off, wheel, false);
                            for (b, r) in cw.buttons() {
                                tree.add(dn, r + off, Hit::Player(i, PlayerBtn::Wheel(b)), false);
                            }
                        }
                        if let Some(w) = d.spec.wavetable {
                            for r in w.displays {
                                tree.add(dn, r + off, Hit::TableEdit(i), false);
                            }
                        }
                        if let Some(f) = d.spec.fm6 {
                            let diagram = Hit::Fm6(i, fm6_input::Fm6Part::Diagram);
                            tree.add(dn, f.diagram + off, diagram, false);
                            for (n, r) in f.envelopes.iter().enumerate() {
                                let hit = Hit::Fm6(i, fm6_input::Fm6Part::Envelope(n as u8));
                                tree.add(dn, r.inflate(4.0, 2.0) + off, hit, false);
                            }
                        }
                        if let Some(g) = d.spec.graintable {
                            for (n, r) in g.envelopes.iter().enumerate() {
                                let hit = Hit::Graintable(i, n as u8);
                                tree.add(dn, r.inflate(4.0, 2.0) + off, hit, false);
                            }
                            for (n, r) in g.views.iter().enumerate() {
                                let hit = Hit::Graintable(i, graintable_input::VIEW_HIT + n as u8);
                                tree.add(dn, *r + off, hit, false);
                            }
                        }
                        if let Some(fx) = d.spec.fx {
                            if matches!(fx.kind, FxKind::Eq | FxKind::DynamicEq) {
                                let area = if fx.kind == FxKind::Eq {
                                    fx.plot.inflate(8.0, 8.0)
                                } else {
                                    fx.plot.inset(8.0)
                                };
                                tree.add(dn, area + off, Hit::EqPlot(i), false);
                            }
                            if fx.kind == FxKind::DynamicEq {
                                for (btn, r) in crate::resonance_marks::buttons(fx.plot) {
                                    tree.add(dn, r + off, Hit::Resonance(i, btn), false);
                                }
                            }
                            if fx.kind == FxKind::Spectrum {
                                let b = spectrum_ref::button(fx.plot);
                                tree.add(dn, b + off, Hit::SpecRef(i), false);
                                if !fx.aux.is_zero_area() {
                                    tree.add(dn, fx.aux + off, Hit::SpecStats(i), false);
                                }
                            }
                            if fx.kind == FxKind::TonalBalance {
                                let b = crate::tonal_panel::geometry(fx.visual, 2).target;
                                tree.add(dn, b + off, Hit::Tonal(i), false);
                            }
                            if fx.kind == FxKind::Duck {
                                let area = crate::duck_panel::inner(fx.plot).inflate(8.0, 4.0);
                                tree.add(dn, area + off, Hit::DuckPlot(i), false);
                                let learn = crate::duck_panel::learn_button(fx.plot);
                                tree.add(dn, learn + off, Hit::DuckLearn(i), false);
                            }
                            if let Some(h) = fx.headphone {
                                tree.add(dn, h.plot + off, Hit::HeadphoneGraph(i), false);
                                tree.add(dn, h.import + off, Hit::HeadphoneImport(i), false);
                                tree.add(dn, h.remove + off, Hit::HeadphoneRemove(i), false);
                            }
                            if let Some(b) = fx.button {
                                tree.add(dn, b + off, Hit::ScButton(i), false);
                            }
                            if let Some(g) = fx.character {
                                let grid = tree.add(dn, g.matrix + off, Hit::PresetGrid(i), true);
                                for n in 0..crate::fx::CHARACTER_PRESETS {
                                    let r = crate::character_panel::cell_rect(g.matrix, n);
                                    tree.add(grid, r + off, Hit::Preset(i, n as u8), false);
                                }
                            }
                        }
                        if desc.type_id == crate::master_panel::MASTER_TYPE && d.device.is_some() {
                            for (slot, r) in crate::master_panel::edit_rects() {
                                tree.add(dn, r + off, Hit::ReturnEdit(i, slot), false);
                            }
                        }
                        if desc.type_id == crate::interface::INTERFACE_TYPE_ID {
                            let plate = tree.add(
                                dn,
                                paint::plate_rect(d.height, false) + off,
                                Hit::IoHeader(i),
                                false,
                            );
                            for (which, r) in crate::io_panel::focus_rects(d.height) {
                                tree.add(plate, r + off, Hit::IoFocus(i, which), false);
                            }
                            for cell in crate::io_panel::cells(&desc) {
                                let cn = tree.add(
                                    dn,
                                    cell.rect + off,
                                    Hit::IoCell(i, cell.socket),
                                    false,
                                );
                                tree.add(cn, cell.clip + off, Hit::IoClip(i, cell.socket), false);
                            }
                        }
                        for (slot, pc) in d.spec.front.iter().enumerate() {
                            if !d.spec.on_back(pc)
                                && !crate::gain_panel::hidden(&desc, d.device.as_ref(), pc.param)
                            {
                                tree.add(dn, pc.rect + off, Hit::Control(i, slot), true);
                            }
                        }
                    }
                    Flip::Back => {
                        for (slot, pc) in d.spec.front.iter().enumerate() {
                            if d.spec.on_back(pc) {
                                tree.add(dn, pc.rect + off, Hit::Control(i, slot), true);
                            }
                        }
                        for (slot, ps) in d.spec.back.iter().enumerate() {
                            tree.add(dn, ps.rect + off, Hit::Socket(i, slot), false);
                        }
                    }
                }
            }
            for ps in &d.spec.back {
                let s = &desc.sockets[ps.socket];
                let pos = if d.folded {
                    Point::new(d.x + ps.center().x, d.y + d.height / 2.0)
                } else {
                    ps.center() + off
                };
                let at = SocketRef {
                    device: d.socket_key().clone(),
                    socket: s.key.to_string(),
                };
                sockets.insert(
                    at.clone(),
                    SockGeo {
                        end: SocketEnd {
                            at,
                            kind: s.kind,
                            direction: s.direction,
                        },
                        pos,
                        visible: !d.folded,
                    },
                );
            }
        }
        for (rect, hit) in self.area_hits() {
            tree.add(root, rect, hit, false);
        }
        self.tree = tree;
        self.sockets = sockets;
        if let Some((key, param)) = focus_key {
            let target = self.devices.iter().enumerate().find_map(|(i, d)| {
                (d.key == key)
                    .then(|| {
                        let desc = d.desc?;
                        d.spec
                            .front
                            .iter()
                            .position(|pc| {
                                desc.params[d.spec.param_index(&desc, pc, d.pad)].key == param
                            })
                            .map(|slot| (i, slot))
                    })
                    .flatten()
            });
            let node = target.and_then(|(i, s)| self.tree.find(|h| *h == Hit::Control(i, s)));
            let node = node.or_else(|| {
                // The Character matrix is not a placed control: its focus is the param preset.
                (param == "preset")
                    .then(|| self.devices.iter().position(|d| d.key == key))
                    .flatten()
                    .and_then(|i| self.tree.find(|h| *h == Hit::PresetGrid(i)))
            });
            self.tree.set_focus(node);
        }
    }

    // ------------------------------------------------------------------ geometry

    fn rack_area(&self) -> Rect {
        let x0 = self.browser_edge();
        let x1 = self
            .navigator_rect()
            .map_or(self.size.width, |r| r.x0)
            .max(x0);
        Rect::new(x0, self.bar_height(), x1, self.size.height)
    }

    /// The right edge of the device browser (0 while it is closed).
    fn browser_edge(&self) -> f64 {
        if self.browser.visible {
            BROWSER_WIDTH
        } else {
            0.0
        }
    }

    /// Height of the breadcrumb bar: only inside a container.
    fn bar_height(&self) -> f64 {
        if self.scope.is_empty() {
            0.0
        } else {
            breadcrumb::BAR_HEIGHT
        }
    }

    /// Whether the columns alone are wider than the rack area: the rack then scrolls sideways
    /// from the left; otherwise it is centred.
    fn is_wide(&self) -> bool {
        self.content_width() * self.zoom + 2.0 * RACK_MARGIN > self.rack_area().width()
    }

    fn origin(&self) -> Point {
        let area = self.rack_area();
        let rack_w = self.content_width() * self.zoom;
        let avail = area.width() - 2.0 * RACK_MARGIN;
        let x = if self.is_wide() {
            area.x0 + RACK_MARGIN - self.scroll.x
        } else {
            let centred = area.x0 + RACK_MARGIN + (avail - rack_w) / 2.0;
            if self.zone_visible() {
                // The new-column zone of a drag stays in view: a rack that fits moves left only
                // as far as it takes, even if that cuts the margin on its left.
                centred.min(area.x1 - RACK_MARGIN - self.extent_width() * self.zoom)
            } else {
                centred
            }
        };
        Point::new(x, area.y0 + RACK_MARGIN - self.scroll.y)
    }

    fn max_scroll(&self) -> Vec2 {
        let area = self.rack_area();
        // A rack that fits is centred and does not scroll sideways.
        Vec2::new(
            if self.is_wide() {
                (self.extent_width() * self.zoom + 2.0 * RACK_MARGIN - area.width()).max(0.0)
            } else {
                0.0
            },
            (self.content_height * self.zoom + 2.0 * RACK_MARGIN - area.height()).max(0.0),
        )
    }

    fn clamp_scroll(&mut self) {
        let m = self.max_scroll();
        self.scroll = Vec2::new(self.scroll.x.clamp(0.0, m.x), self.scroll.y.clamp(0.0, m.y));
    }

    /// Converts a logical view position to rack coordinates.
    pub fn view_to_rack(&self, p: Point) -> Point {
        ((p - self.origin()) / self.zoom).to_point()
    }

    /// Converts rack coordinates to a logical view position.
    pub fn rack_to_view(&self, p: Point) -> Point {
        self.origin() + p.to_vec2() * self.zoom
    }

    /// Height of the tallest column (rack coordinates).
    pub fn content_height(&self) -> f64 {
        self.content_height
    }

    /// Width of all the columns (rack coordinates): one rack width for a single column.
    pub fn content_width(&self) -> f64 {
        columns::columns_width(self.columns)
    }

    /// A device's rectangle in rack coordinates (`"interface"` is the top strip).
    pub fn device_rect(&self, key: &DeviceKey) -> Option<Rect> {
        self.device_index(key).map(|i| self.devices[i].rect())
    }

    /// The index of the view of a device. Inside a container `key` may be the local key or the
    /// path key.
    fn device_index(&self, key: &DeviceKey) -> Option<usize> {
        let name = self.local_name(key);
        self.devices.iter().position(|d| d.key.0 == name)
    }

    /// Centre of a control (logical view coordinates), when it is on screen-side (front,
    /// unfolded).
    pub fn control_center(&self, key: &DeviceKey, param: &str) -> Option<Point> {
        let d = &self.devices[self.device_index(key)?];
        if d.folded {
            return None;
        }
        let desc = d.desc?;
        let pc = d
            .spec
            .front
            .iter()
            .find(|pc| desc.params[d.spec.param_index(&desc, pc, d.pad)].key == param)?;
        // A control of the back face (the Character CV trims) answers on the back only.
        if (self.flip == Flip::Back) != d.spec.on_back(pc) {
            return None;
        }
        let c = match pc.kind {
            ControlKind::Knob => Point::new(pc.rect.center().x, pc.rect.y0 + paint::KNOB_DY),
            _ => pc.rect.center(),
        };
        Some(self.rack_to_view(c + d.offset()))
    }

    /// The part of a granular sampler's waveform that takes a press (logical view coordinates):
    /// the sample window and its margin; `None` off the front face or when folded.
    pub fn wave_rect(&self, key: &DeviceKey) -> Option<Rect> {
        if self.flip != Flip::Front {
            return None;
        }
        let i = self.device_index(key)?;
        if self.devices[i].folded {
            return None;
        }
        let r = self.wave_area(i)?;
        let (a, b) = (
            self.rack_to_view(Point::new(r.x0, r.y0)),
            self.rack_to_view(Point::new(r.x1, r.y1)),
        );
        Some(Rect::new(a.x, a.y, b.x, b.y))
    }

    /// Centre of the table display of oscillator `osc` (0 or 1) of a wavetable synth panel
    /// (logical view coordinates), front side only: a click there opens the table editor.
    pub fn table_display_center(&self, key: &DeviceKey, osc: usize) -> Option<Point> {
        if self.flip != Flip::Front {
            return None;
        }
        let d = &self.devices[self.device_index(key)?];
        if d.folded {
            return None;
        }
        let r = d.spec.wavetable?.displays.get(osc).copied()?;
        Some(self.rack_to_view(r.center() + d.offset()))
    }

    /// Centre of the FROM CLIP button of a Key & Chord panel (logical view coordinates), when it
    /// is on screen-side (front, unfolded).
    pub fn from_clip_button_center(&self, key: &DeviceKey) -> Option<Point> {
        if self.flip != Flip::Front {
            return None;
        }
        let d = &self.devices[self.device_index(key)?];
        if d.folded {
            return None;
        }
        let b = d.spec.key_chord?.from_clip;
        Some(self.rack_to_view(b.center() + d.offset()))
    }

    /// Centre of the name tag (`0`), NEW button (`1`) or EDIT button (`2`) of a CV Quantizer's scale
    /// strip (logical view coordinates), when it is on screen-side (front, unfolded).
    pub fn scale_strip_center(&self, key: &DeviceKey, part: u8) -> Option<Point> {
        if self.flip != Flip::Front {
            return None;
        }
        let d = &self.devices[self.device_index(key)?];
        if d.folded {
            return None;
        }
        let s = d.spec.scale_strip?;
        let b = [s.tag, s.new, s.edit][usize::from(part.min(2))];
        Some(self.rack_to_view(b.center() + d.offset()))
    }

    /// Centre of the Edit button of a sampler panel (logical view coordinates), when it is on
    /// screen-side (front, unfolded).
    pub fn edit_button_center(&self, key: &DeviceKey) -> Option<Point> {
        if self.flip != Flip::Front {
            return None;
        }
        let d = &self.devices[self.device_index(key)?];
        if d.folded {
            return None;
        }
        let b = match (d.spec.samples, d.spec.drum) {
            _ if d.spec.slicer.is_some() => {
                d.spec.slicer.map(|s| paint::button_halves(s.edit).0)?
            }
            (Some(strip), _) => paint::button_halves(paint::sample_edit_button(strip)).0,
            (None, Some(drum)) => paint::button_halves(drum.edit).0,
            (None, None) => return None,
        };
        Some(self.rack_to_view(b.center() + d.offset()))
    }

    /// The rectangle `pick` selects of a slicer panel and the device's y (front, unfolded).
    fn slicer_rect(
        &self,
        key: &DeviceKey,
        pick: impl Fn(&autolayout::SlicerPanel) -> Rect,
    ) -> Option<(Rect, Vec2)> {
        if self.flip != Flip::Front {
            return None;
        }
        let d = &self.devices[self.device_index(key)?];
        if d.folded {
            return None;
        }
        Some((pick(&d.spec.slicer?), d.offset()))
    }

    fn slicer_point(
        &self,
        key: &DeviceKey,
        pick: impl Fn(&autolayout::SlicerPanel) -> Rect,
    ) -> Option<Point> {
        let (rect, off) = self.slicer_rect(key, pick)?;
        Some(self.rack_to_view(rect.center() + off))
    }

    /// Centre of the Slice button of a slicer panel (logical view coordinates), when it is on
    /// screen-side (front, unfolded).
    pub fn slice_button_center(&self, key: &DeviceKey) -> Option<Point> {
        self.slicer_point(key, |s| s.slice)
    }

    /// Centre of the "To track" button of a slicer panel (logical view coordinates).
    pub fn to_track_button_center(&self, key: &DeviceKey) -> Option<Point> {
        self.slicer_point(key, |s| s.to_track)
    }

    /// Centre of the overview strip of a slicer panel (logical view coordinates): a
    /// double-click on it opens the slice editor.
    pub fn slice_strip_center(&self, key: &DeviceKey) -> Option<Point> {
        self.slicer_point(key, |s| s.strip)
    }

    /// Centre of the sensitivity knob of a slicer panel (logical view coordinates).
    pub fn sensitivity_knob_center(&self, key: &DeviceKey) -> Option<Point> {
        let (rect, off) = self.slicer_rect(key, |s| s.sens)?;
        let c = autolayout::slicer_sens_knob(rect);
        Some(self.rack_to_view(c + off))
    }

    /// The slicing sensitivity (percent) of a loop slicer panel, `None` for other devices. The
    /// panel's Slice button emits it; it is view state, not part of the document.
    pub fn slice_sensitivity(&self, key: &DeviceKey) -> Option<u8> {
        let d = &self.devices[self.device_index(key)?];
        d.spec.slicer.is_some().then_some(d.sens)
    }

    /// Sets the sensitivity of a loop slicer panel (percent, clamped; no action emitted).
    pub fn set_slice_sensitivity(&mut self, key: &DeviceKey, percent: u8) {
        if let Some(i) = self.device_index(key)
            && self.devices[i].spec.slicer.is_some()
        {
            self.store_sens(i, percent.min(100));
        }
    }

    fn store_sens(&mut self, i: usize, percent: u8) {
        let d = &mut self.devices[i];
        if d.sens != percent {
            d.sens = percent;
            d.revision += 1;
            d.lists = [None, None];
            self.sens.insert(d.key.clone(), percent);
            self.repaint = true;
        }
    }

    /// Centre of the "TO CH" button of a drum panel (logical view coordinates), when it is on
    /// screen-side (front, unfolded).
    pub fn to_channel_button_center(&self, key: &DeviceKey) -> Option<Point> {
        if self.flip != Flip::Front {
            return None;
        }
        let d = &self.devices[self.device_index(key)?];
        if d.folded {
            return None;
        }
        let b = d.spec.drum?.to_channel;
        Some(self.rack_to_view(b.center() + d.offset()))
    }

    /// The selected pad (1..=16) of a drum machine panel; `None` for other devices.
    pub fn selected_pad(&self, key: &DeviceKey) -> Option<u8> {
        let d = &self.devices[self.device_index(key)?];
        d.spec.drum.is_some().then_some(d.pad)
    }

    /// Selects a pad of a drum machine panel (no action emitted; also done by a click on it).
    pub fn set_selected_pad(&mut self, key: &DeviceKey, pad: u8) {
        if let Some(i) = self.device_index(key)
            && self.devices[i].spec.drum.is_some()
        {
            self.select_pad(i, pad.clamp(1, 16));
        }
    }

    /// Centre of a pad of a drum panel (logical view coordinates), front side, unfolded.
    pub fn pad_center(&self, key: &DeviceKey, pad: u8) -> Option<Point> {
        let d = &self.devices[self.device_index(key)?];
        if self.flip != Flip::Front || d.folded {
            return None;
        }
        let r = autolayout::drum_pad_rect(d.spec.drum?.pads, pad);
        Some(self.rack_to_view(r.center() + d.offset()))
    }

    /// A point of the pad grid between two pads (logical view coordinates): the background that
    /// a double-click opens the step editor from.
    pub fn pad_grid_background(&self, key: &DeviceKey) -> Option<Point> {
        let d = &self.devices[self.device_index(key)?];
        if self.flip != Flip::Front || d.folded {
            return None;
        }
        let g = d.spec.drum?.pads;
        let p = Point::new(g.x0 + g.width() / 4.0, g.y1 - g.height() / 8.0);
        Some(self.rack_to_view(p + d.offset()))
    }

    /// The drum pad files are being dragged over (highlighted as a drop target).
    pub fn drop_pad(&self) -> Option<(&DeviceKey, u8)> {
        self.drop_pad.map(|(i, p)| (&self.devices[i].key, p))
    }

    /// Centre of a jack (logical view coordinates), on the back view only.
    pub fn socket_center(&self, socket: &SocketRef) -> Option<Point> {
        let local = SocketRef {
            device: self.local_key(&socket.device),
            socket: socket.socket.clone(),
        };
        let g = self.sockets.get(&local)?;
        (self.flip == Flip::Back && g.visible).then(|| self.rack_to_view(g.pos))
    }

    /// Centre of a device's name plate (logical view coordinates).
    pub fn plate_center(&self, key: &DeviceKey) -> Option<Point> {
        let d = &self.devices[self.device_index(key)?];
        (!d.is_interface())
            .then(|| self.rack_to_view(paint::plate_rect(d.height, d.folded).center() + d.offset()))
    }

    /// Centre of a device's fold button (logical view coordinates).
    pub fn fold_button_center(&self, key: &DeviceKey) -> Option<Point> {
        let d = &self.devices[self.device_index(key)?];
        (!d.is_interface())
            .then(|| self.rack_to_view(paint::fold_button_center(d.height, d.folded) + d.offset()))
    }

    /// The centre of a part of the patch strip of device `key` (logical view coordinates), when
    /// its plate has one (unfolded devices of the document, console devices excepted).
    pub fn patch_strip_center(&self, key: &DeviceKey, op: PatchOp) -> Option<Point> {
        let d = &self.devices[self.device_index(key)?];
        paint::has_patch_strip(d.device.as_ref(), d.folded).then(|| {
            let strip = paint::patch_strip(d.height);
            let rect = match op {
                PatchOp::Previous => strip.prev,
                PatchOp::Browse | PatchOp::Siblings => strip.name,
                PatchOp::Next => strip.next,
                PatchOp::Save => strip.save,
            };
            self.rack_to_view(rect.center() + d.offset())
        })
    }

    /// The BYPASS switch of an effect's name strip (logical view coordinates, front or back
    /// side): `None` for a device without one (instruments, utilities, plugins, the
    /// interface).
    pub fn bypass_button_rect(&self, key: &DeviceKey) -> Option<Rect> {
        let d = &self.devices[self.device_index(key)?];
        d.has_strip_bypass().then(|| {
            let r = if d.has_preview() {
                paint::player_bypass_rect(d.height, d.folded)
            } else {
                paint::bypass_button_rect(d.height, d.folded)
            };
            self.panel_rect_to_view(r + d.offset())
        })
    }

    /// The play (preview) button of a note player's name strip (logical view coordinates, front
    /// or back side): `None` for any other device.
    pub fn preview_button_rect(&self, key: &DeviceKey) -> Option<Rect> {
        let d = &self.devices[self.device_index(key)?];
        d.has_preview().then(|| {
            self.panel_rect_to_view(paint::preview_button_rect(d.height, d.folded) + d.offset())
        })
    }

    /// `r`, in rack coordinates, in logical view coordinates.
    fn panel_rect_to_view(&self, r: Rect) -> Rect {
        let (a, b) = (
            self.rack_to_view(Point::new(r.x0, r.y0)),
            self.rack_to_view(Point::new(r.x1, r.y1)),
        );
        Rect::new(a.x, a.y, b.x, b.y)
    }

    /// Midpoint of a cable's curve (logical view coordinates).
    pub fn cable_midpoint(&self, cable: &Cable) -> Option<Point> {
        let c = self.cable_curve(cable)?;
        Some(self.rack_to_view(c.eval(0.5)))
    }

    /// Feeds the linear peak of the signal on each CV cable since the last call, once per frame
    /// (`dt` seconds since the previous call). The view keeps a displayed level per cable that
    /// rises at once and falls with a time constant of [`CV_DECAY_SECONDS`], so a pulse stays
    /// visible and a steady modulation does not flicker. Cables missing from `peaks` are
    /// forgotten. It repaints only when a cable's brightness step changed while the back is
    /// showing.
    pub fn set_cv_activity(&mut self, peaks: &[(Cable, f32)], dt: f32) {
        let fall = if dt.is_finite() && dt > 0.0 {
            (-dt / CV_DECAY_SECONDS).exp()
        } else {
            1.0
        };
        let steps = f32::from(paint::CV_ACTIVITY_STEPS);
        let mut next = BTreeMap::new();
        let mut changed = false;
        for (cable, peak) in peaks {
            let peak = if peak.is_finite() {
                peak.abs().min(1.0)
            } else {
                0.0
            };
            // Square root: a small modulation (0.05) must still be visible.
            let held = self.cv_activity.get(cable).copied().unwrap_or(0.0);
            let level = peak.sqrt().max(held * fall);
            let level = if level < 0.5 / steps { 0.0 } else { level };
            changed |= step_of(held) != step_of(level);
            next.insert(cable.clone(), level);
        }
        // A cable that left the feed while lit goes dark.
        changed |= self
            .cv_activity
            .iter()
            .any(|(c, l)| step_of(*l) != 0 && !next.contains_key(c));
        self.cv_activity = next;
        if changed && self.flip == Flip::Back {
            self.repaint = true;
        }
    }

    /// Tells the view which audio cables arrive early: `(scope, cable as the view of that scope
    /// keys it, frames early, sample rate)`. The back draws a warning dot on each cable of the
    /// shown scope; the tooltip names the delay. Call it whenever the routing is compiled.
    pub fn set_early_cables(&mut self, early: Vec<(Option<DeviceKey>, Cable, u32, f64)>) {
        if self.early_cables != early {
            self.early_cables = early;
            if self.flip == Flip::Back {
                self.repaint = true;
            }
        }
    }

    /// The frames (and the sample rate) by which `cable` of the shown scope arrives early.
    pub fn early_cable(&self, cable: &Cable) -> Option<(u32, f64)> {
        let scope = self.scope_path();
        self.early_cables
            .iter()
            .find(|(s, c, _, _)| *s == scope && c == cable)
            .map(|(_, _, frames, rate)| (*frames, *rate))
    }

    /// The tooltip of a cable that arrives early.
    fn early_cable_tooltip(&self, cable: &Cable) -> Option<String> {
        let (frames, rate) = self.early_cable(cable)?;
        let ms = if rate > 0.0 {
            f64::from(frames) * 1000.0 / rate
        } else {
            0.0
        };
        Some(crate::i18n::tf(
            "This cable arrives {frames} frames ({ms} ms) ahead of the others into the same device: delay compensation is off for it. Switch on Mixer > Align Returns to line it up",
            &[("frames", &frames.to_string()), ("ms", &format!("{ms:.1}"))],
        ))
    }

    /// The brightness step (0 = off, up to [`paint::CV_ACTIVITY_STEPS`]) of a cable's CV
    /// activity indicator.
    pub fn cv_activity_step(&self, cable: &Cable) -> u8 {
        self.cv_activity.get(cable).map_or(0, |l| step_of(*l))
    }

    fn cable_curve(&self, cable: &Cable) -> Option<vello::kurbo::CubicBez> {
        let a = self.sockets.get(&cable.from)?;
        let b = self.sockets.get(&cable.to)?;
        Some(cables::cable_curve(a.pos, b.pos))
    }

    // ------------------------------------------------------------------ state accessors

    /// Shows the front or the back of the rack.
    pub fn set_flip(&mut self, flip: Flip) {
        if self.flip != flip {
            self.flip = flip;
            // The strips of an unfolded container change height with the side.
            if self.inline {
                self.synced = false;
            }
            self.drag = Drag::None;
            self.hover = None;
            self.hover_cable = None;
            self.rebuild_tree();
            self.repaint = true;
        }
    }

    /// The visible side.
    pub fn flip(&self) -> Flip {
        self.flip
    }

    /// Sets cable visibility.
    pub fn set_cable_visibility(&mut self, visibility: CableVisibility) {
        self.cable_visibility = visibility;
        self.repaint = true;
    }

    /// Cable visibility.
    pub fn cable_visibility(&self) -> CableVisibility {
        self.cable_visibility
    }

    /// Zoom factor (0.5–2).
    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// Sets the zoom (clamped to 0.5–2), keeping the top-left rack point fixed.
    pub fn set_zoom(&mut self, zoom: f64) {
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.clamp_scroll();
        self.repaint = true;
    }

    /// Zooms keeping the rack point under `anchor` (logical view position) fixed.
    pub fn zoom_at(&mut self, zoom: f64, anchor: Point) {
        let r = self.view_to_rack(anchor);
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.scroll.y = self.rack_area().y0 + RACK_MARGIN + r.y * self.zoom - anchor.y;
        self.scroll.x = self.rack_area().x0 + RACK_MARGIN + r.x * self.zoom - anchor.x;
        self.clamp_scroll();
        self.repaint = true;
    }

    /// Vertical scroll offset in logical pixels.
    pub fn scroll(&self) -> f64 {
        self.scroll.y
    }

    /// Sets the vertical scroll (clamped).
    pub fn set_scroll(&mut self, y: f64) {
        self.scroll.y = y;
        self.clamp_scroll();
        self.repaint = true;
    }

    /// Scrolls by a delta in logical pixels (clamped).
    pub fn scroll_by(&mut self, delta: Vec2) {
        self.scroll += delta;
        self.clamp_scroll();
        self.repaint = true;
    }

    /// The display scale factor.
    pub fn scale_factor(&self) -> f64 {
        self.scale
    }

    /// Size of the render target in physical pixels.
    pub fn physical_size(&self) -> (u32, u32) {
        (
            (self.size.width * self.scale).ceil().max(1.0) as u32,
            (self.size.height * self.scale).ceil().max(1.0) as u32,
        )
    }

    /// How many times the panels were rebuilt from the document (a new rack, a new scope, a
    /// change of structure): a panel made again starts without the meter values it was fed, so
    /// a host that skips feeding unchanged values must feed everything once more when this moves.
    pub fn rebuild_count(&self) -> u64 {
        self.rebuilds
    }

    /// True when something changed since the last [`Self::paint`].
    pub fn needs_repaint(&self) -> bool {
        self.repaint
    }

    /// Forces a repaint (e.g. after the window was exposed).
    pub fn request_repaint(&mut self) {
        self.repaint = true;
    }

    /// The selected device.
    pub fn selected(&self) -> Option<&DeviceKey> {
        self.selected.as_ref()
    }

    /// The selected device as the document names it: a path key inside a container (see
    /// [`Self::selected`], which is the view's local key).
    pub fn selected_path(&self) -> Option<DeviceKey> {
        self.selected.as_ref().map(|k| self.abs_key(k))
    }

    /// Selects a device (no action emitted).
    pub fn set_selected(&mut self, key: Option<DeviceKey>) {
        self.area_pick = None;
        self.selected = key.map(|k| self.local_key(&k));
        self.selection = self.selected.iter().cloned().collect();
        self.anchor.clone_from(&self.selected);
        self.repaint = true;
    }

    /// The control with keyboard focus: (device, param key).
    pub fn focused_control(&self) -> Option<(DeviceKey, String)> {
        match self.tree.focused().map(|n| *self.tree.data(n)) {
            Some(Hit::Control(i, slot)) => {
                let d = self.devices.get(i)?;
                let desc = d.desc?;
                let pc = d.spec.front.get(slot)?;
                Some((
                    d.key.clone(),
                    desc.params[d.spec.param_index(&desc, pc, d.pad)]
                        .key
                        .to_string(),
                ))
            }
            Some(Hit::PresetGrid(i)) => {
                Some((self.devices.get(i)?.key.clone(), "preset".to_string()))
            }
            _ => None,
        }
    }

    /// Whether the view owns the keyboard as a text field: the browser filter has focus, or a
    /// name is being edited. The shell then routes plain keys (letters, digits, Space, Enter)
    /// to the view instead of to commands.
    pub fn is_text_owner(&self) -> bool {
        self.rename.is_some() || (self.browser.visible && self.browser.focused)
    }

    /// The device browser's search text.
    pub fn browser_query(&self) -> &str {
        self.browser.query()
    }

    /// Whether the device browser's search field has the keyboard: Select All, Copy, Cut and
    /// Paste then work on its text, not on the rack's devices.
    pub fn search_has_focus(&self) -> bool {
        self.browser.visible && self.browser.focused
    }

    /// The device browser's state (what it lists, what is hidden).
    pub fn browser(&self) -> &Browser {
        &self.browser
    }

    /// Hands the built-in devices the user starred to the browser: they lead their group.
    pub fn set_palette_favourites(&mut self, favourites: std::collections::BTreeSet<String>) {
        if self.browser.favourites != favourites {
            self.browser.favourites = favourites;
            self.repaint = true;
        }
    }

    /// Tells the device browser which devices (built-in type ids and plugin ids) the user hid
    /// from the palette, and whether the hidden ones are listed anyway.
    pub fn set_palette_hidden(&mut self, hidden: std::collections::BTreeSet<String>, show: bool) {
        if self.browser.hidden != hidden || self.browser.show_hidden != show {
            self.browser.hidden = hidden;
            self.browser.show_hidden = show;
            self.browser.scroll = 0.0;
            self.browser.highlighted = 0;
            self.repaint = true;
        }
    }

    /// Shows or hides the device browser (showing it focuses its search field). Either way it
    /// is the normal browser afterwards, not the create mode.
    pub fn set_browser_visible(&mut self, visible: bool) {
        self.browser.visible = visible;
        self.browser.focused = visible;
        self.browser.create = None;
        self.bound_effect = None;
        self.set_insert(None);
        self.clamp_scroll();
        self.repaint = true;
    }

    /// Opens the browser in create mode: the list is filtered to
    /// `kind`, the search field is focused and empty, Enter creates the highlighted device
    /// (and closes the browser unless [`Self::set_create_keeps_browser_open`]), Esc cancels.
    pub fn open_browser_create(&mut self, kind: CreateKind, registry: &Registry) {
        self.browser.visible = true;
        self.browser.focused = true;
        self.browser.create = Some(kind);
        self.bound_effect = None;
        self.set_insert(None);
        self.browser.clear_query();
        self.browser.scroll = 0.0;
        self.browser.highlighted = Browser::first_selectable(&self.browser.list(registry));
        self.clamp_scroll();
        self.repaint = true;
    }

    /// [`Self::open_browser_create`] whose chosen row goes to `slot` (top level only), as a
    /// browser opened by a "+" handle does: the Create item of the rack's right-click menu
    /// creates in the column that was clicked.
    pub fn open_browser_create_at(
        &mut self,
        kind: CreateKind,
        registry: &Registry,
        slot: Option<RackSlot>,
    ) {
        self.open_browser_create(kind, registry);
        if let Some(slot) = slot.filter(|_| self.scope.is_empty()) {
            self.set_insert(Some(slot));
        }
    }

    /// The kind the browser was opened to create (`None`: the normal browser).
    pub fn browser_create(&self) -> Option<CreateKind> {
        self.browser.create
    }

    /// Whether a create-mode browser stays open after creating a device (the Workflow
    /// setting; default off).
    pub fn set_create_keeps_browser_open(&mut self, keep: bool) {
        self.browser.keep_open = keep;
    }

    /// The Workflow setting "Auto-route new devices" (default on): the browser creates devices
    /// routed (Shift inverts it for one device) and Delete bridges the audio path of a removed
    /// effect.
    pub fn set_auto_route(&mut self, on: bool) {
        self.auto_route = on;
    }

    /// The Workflow setting "Auto-route new devices".
    pub fn auto_route(&self) -> bool {
        self.auto_route
    }

    /// The send entry of the effect create browser: shown with the Master Section selected (the
    /// created effect goes to the first free send/return slot), greyed when all eight are used.
    /// `None` outside the effect create mode and for any other selection.
    pub fn browser_send_entry(&self, doc: &RackDoc) -> Option<crate::browser::SendEntry> {
        use crate::browser::SendEntry;
        if !self.browser.visible
            || self.browser.create != Some(CreateKind::Effect)
            || !self.scope.is_empty()
        {
            return None;
        }
        let master = doc.console.master.as_ref()?;
        // The master selected makes a send, unless the next effect is bound to its inserts
        // (after a click on the insert area or "Add Insert Effect").
        let sends = match self.effect_create_target() {
            CreateTarget::Master => true,
            CreateTarget::Selected(k) => k == *master,
            _ => false,
        };
        sends.then(|| {
            atomik_model::first_free_send_slot(doc).map_or(SendEntry::Full, SendEntry::Slot)
        })
    }

    /// Whether the browser is shown.
    pub fn browser_visible(&self) -> bool {
        self.browser.visible
    }

    /// The type ids listed by the browser (after search filtering).
    pub fn browser_rows(&self, registry: &Registry) -> Vec<&'static str> {
        self.browser
            .rows(registry)
            .iter()
            .map(|d| d.type_id)
            .collect()
    }

    /// Every row of the browser list: the device types, then the Plugins group (see
    /// [`crate::browser::Browser::list`]).
    pub fn browser_list(&self, registry: &Registry) -> Vec<crate::browser::BrowserRow> {
        self.browser.list(registry)
    }

    /// Centre of browser row `i` (logical view coordinates).
    pub fn browser_row_center(&self, i: usize) -> Option<Point> {
        self.browser
            .visible
            .then(|| self.browser.row_rect(i).center())
    }

    /// The chips of the browser's tag cloud (see [`Browser::chips`]).
    pub fn browser_chips(&self) -> Vec<crate::browser::Chip> {
        self.browser.chips()
    }

    /// The centre of the tag-cloud chip labelled `label` (`None` while the browser is hidden or
    /// no chip has that label); a test hook, like [`Self::browser_row_center`].
    pub fn browser_chip_center(&self, registry: &Registry, label: &str) -> Option<Point> {
        if !self.browser.visible {
            return None;
        }
        let chips = self.browser.chips();
        let at = chips.iter().position(|c| c.label == label)?;
        let line = crate::browser::chip_lines(&chips)
            .iter()
            .position(|l| l.iter().any(|(i, _, _)| *i == at))?;
        let row = self
            .browser
            .list(registry)
            .iter()
            .position(|r| *r == crate::browser::BrowserRow::Chips(line))?;
        let (_, x0, x1) = crate::browser::chip_lines(&chips)[line]
            .iter()
            .copied()
            .find(|(i, _, _)| *i == at)?;
        Some(Point::new(
            (x0 + x1) / 2.0,
            self.browser.row_rect(row).center().y,
        ))
    }

    /// Shows an error (e.g. a rejected command) until the next click.
    pub fn notify_rejected(&mut self, message: impl Into<String>) {
        self.toast = Some(message.into());
        self.toast_kind = crate::paint::NoticeKind::Error;
        self.repaint = true;
    }

    /// Whether the message on show is news ([`Self::notify_info`]) rather than an error.
    pub fn toast_is_info(&self) -> bool {
        self.toast.is_some() && self.toast_kind == crate::paint::NoticeKind::Info
    }

    /// Shows news (something was created or done) in the neutral style until the next click.
    pub fn notify_info(&mut self, message: impl Into<String>) {
        self.toast = Some(message.into());
        self.toast_kind = crate::paint::NoticeKind::Info;
        self.repaint = true;
    }

    /// Sets the values the controls show instead of the stored ones: the automation at the
    /// playhead, by `(device, param key)` (see [`atomik_model::RackDoc::automation_values_at`]).
    /// A control shows its param's entry; with none it shows the document's value. The next sync
    /// or paint re-records only the panels whose displayed values changed. Returns whether the set
    /// changed. Top level only: inside a container the controls show the document's values.
    pub fn set_shown_values(&mut self, shown: &atomik_model::ShownValues) -> bool {
        if &self.shown == shown {
            return false;
        }
        self.shown.clone_from(shown);
        self.shown_gen += 1;
        if self.shown.is_empty() {
            self.shown_memo = None;
            self.synced_shown = None;
        }
        self.repaint = true;
        true
    }

    /// Tells the view the revision ([`atomik_model::Document::revision`]) of the document the
    /// next `handle` and `paint` calls get, so the copy of the document with the shown values
    /// is built once per revision and set of shown values instead of once per call; `None` (the
    /// default) builds it every time. The host sets it right before such a call and clears it
    /// right after: a stale number would hide a change.
    pub fn set_doc_revision(&mut self, revision: Option<u64>) {
        self.doc_rev = revision;
    }

    /// How many times the document with the shown values was built for a declared revision (a
    /// diagnostic for tests and benches).
    pub fn shown_doc_builds(&self) -> u64 {
        self.shown_builds
    }

    /// The value the control of `param` on top-level device `device` shows now, `None` for a
    /// device or param the view does not know. What the panel was last synced with: the shown
    /// value of an automated param, else the document's.
    pub fn shown_value(&self, device: &DeviceKey, param: &str) -> Option<f32> {
        let v = self.devices.iter().find(|d| &d.key == device)?;
        let desc = v.desc.as_ref()?;
        let p = desc.param_by_key(param)?;
        Some(
            v.device
                .as_ref()
                .map_or(p.default, |d| widget::current_value(d, p)),
        )
    }

    /// Whether the control of `param` on top-level device `device` is marked as automated (the
    /// param has an automation lane).
    pub fn is_automated(&self, device: &DeviceKey, param: &str) -> bool {
        self.devices
            .iter()
            .find(|d| &d.key == device)
            .is_some_and(|d| d.automated.iter().any(|k| k == param))
    }

    /// (device, panel revision) in rack order; a revision changes only when that device's
    /// panel must be re-recorded.
    pub fn panel_revisions(&self) -> Vec<(DeviceKey, u64)> {
        self.devices
            .iter()
            .map(|d| (d.key.clone(), d.revision))
            .collect()
    }

    /// The cable under the pointer.
    pub fn hovered_cable(&self) -> Option<&Cable> {
        self.hover_cable.as_ref()
    }

    fn hover_device(&self) -> Option<usize> {
        self.hover.and_then(Hit::device)
    }

    /// Cables currently drawn.
    pub fn visible_cables(&self, doc: &RackDoc) -> Vec<Cable> {
        if self.flip != Flip::Back {
            return Vec::new();
        }
        self.cables_in_scope(doc)
            .iter()
            .filter(|c| self.sockets.contains_key(&c.from) && self.sockets.contains_key(&c.to))
            .filter(|c| self.show_links || !self.links.contains(c))
            .filter(|c| !self.is_detached(c))
            .filter(|c| self.mode_shows(c) || self.hover_cable.as_ref() == Some(*c))
            .cloned()
            .collect()
    }

    /// The cables of the open scope (the document's at the top level).
    fn cables_in_scope<'a>(&'a self, doc: &'a RackDoc) -> &'a [Cable] {
        if self.scope.is_empty() && !self.inline {
            &doc.cables
        } else {
            &self.cables
        }
    }

    /// Whether the cable display mode draws `cable` (a hovered cable is drawn in every mode).
    fn mode_shows(&self, cable: &Cable) -> bool {
        let on = |k: &DeviceKey| cable.from.device == *k || cable.to.device == *k;
        match self.cable_visibility {
            CableVisibility::Show => true,
            CableVisibility::Hide => false,
            CableVisibility::HoverOnly => self
                .hover_device()
                .is_some_and(|i| on(self.devices[i].socket_key())),
            CableVisibility::SelectedOnly => self
                .devices
                .iter()
                .filter(|d| {
                    self.selection.contains(&d.key) || self.selected.as_ref() == Some(&d.key)
                })
                .any(|d| on(d.socket_key())),
            CableVisibility::HideAutoRouted => {
                let console = |k: &DeviceKey| {
                    self.devices.iter().any(|d| {
                        d.socket_key() == k
                            && d.desc
                                .as_ref()
                                .is_some_and(|x| atomik_model::console::is_console_type(x.type_id))
                    })
                };
                let kind = self.sockets.get(&cable.from).map(|g| g.end.kind);
                let role = kind.map(|k| cables::role_of(cable, k));
                !matches!(
                    role,
                    Some(cables::CableRole::Insert | cables::CableRole::Send)
                ) && !console(&cable.from.device)
                    && !console(&cable.to.device)
            }
        }
    }

    /// The highlight of a socket (drag compatibility or cable hover).
    pub fn socket_highlight(&self, socket: &SocketRef) -> SocketHighlight {
        if let Drag::Cable { anchor, .. } = &self.drag {
            if &anchor.at == socket {
                return SocketHighlight::Source;
            }
            let Some(g) = self.sockets.get(socket) else {
                return SocketHighlight::Idle;
            };
            if !self.can_cable(anchor, &g.end) {
                return SocketHighlight::Incompatible;
            }
            if self.drop_target().is_some_and(|t| &t.end.at == socket) {
                return SocketHighlight::Target;
            }
            return SocketHighlight::Compatible;
        }
        if let Some(c) = &self.hover_cable
            && (&c.from == socket || &c.to == socket)
        {
            return SocketHighlight::Hovered;
        }
        SocketHighlight::Idle
    }

    /// The tooltip text (value while dragging a control, socket name when hovering a jack).
    pub fn tooltip(&self) -> Option<String> {
        match &self.drag {
            Drag::Value {
                dev, slot, value, ..
            } => {
                let d = &self.devices[*dev];
                let desc = d.desc?;
                let p = &desc.params[d.spec.param_index(&desc, &d.spec.front[*slot], d.pad)];
                let text = (d.fx == Some(FxKind::Character))
                    .then(|| crate::fx::character_value_text(p.key, *value))
                    .flatten()
                    .or_else(|| self.gain_fader_text(*dev, p.key, *value))
                    .or_else(|| self.sat_knob_text(*dev, p.key, *value))
                    .unwrap_or_else(|| mix_input::value_text(p, *value));
                Some(format!("{}  {}", autolayout::control_label(p), text))
            }
            Drag::None => match self.hover {
                None if self.hover_cable.is_some() => self
                    .hover_cable
                    .as_ref()
                    .and_then(|c| self.early_cable_tooltip(c)),
                Some(Hit::Socket(i, slot)) => self.jack_tooltip(i, slot),
                Some(
                    h @ (Hit::IoCell(..) | Hit::IoClip(..) | Hit::IoHeader(_) | Hit::IoFocus(..)),
                ) => self.io_tooltip(h),
                Some(h @ Hit::ReturnEdit(..)) if self.button_tips => self.return_edit_tooltip(h),
                Some(Hit::AreaRow(i)) if self.button_tips => self.area_tip(i),
                Some(Hit::Preset(i, n)) => self.preset_name(i, n),
                // A control a macro drives says what it shows and who moves it.
                Some(Hit::Control(i, slot)) => {
                    let (p, _, value) = self.param_of(i, slot)?;
                    let Some(m) = self.driven_by(i, p.key) else {
                        if self.devices[i].automated.iter().any(|k| k == p.key) {
                            return Some(format!(
                                "{}  {}  (automated)",
                                autolayout::control_label(p),
                                mix_input::value_text(p, value)
                            ));
                        }
                        return self.value_tips.then(|| {
                            format!(
                                "{}  {}",
                                autolayout::control_label(p),
                                mix_input::value_text(p, value)
                            )
                        });
                    };
                    Some(format!(
                        "{}  {}  (driven by macro {})",
                        autolayout::control_label(p),
                        widget::format_value(p, value),
                        u16::from(m) + 1
                    ))
                }
                Some(Hit::Patch(i, op)) if self.button_tips => {
                    let name = &self.devices[i].device.as_ref()?.patch_name;
                    Some(match op {
                        PatchOp::Previous => "Previous patch of this device type".to_string(),
                        PatchOp::Next => "Next patch of this device type".to_string(),
                        PatchOp::Browse | PatchOp::Siblings
                            if name.is_empty()
                                && self.devices[i].device.as_ref().is_some_and(|d| {
                                    d.type_id == crate::step_editor::DRUM_MACHINE_TYPE
                                }) =>
                        {
                            "Browse drum kits (right-click: the kits of this folder)".to_string()
                        }
                        PatchOp::Browse | PatchOp::Siblings if name.is_empty() => {
                            "Browse patches (right-click: the patches of this folder)".to_string()
                        }
                        PatchOp::Browse | PatchOp::Siblings => {
                            format!(
                                "{name}: browse patches (right-click: the patches of this folder)"
                            )
                        }
                        PatchOp::Save => "Save this device as a patch".to_string(),
                    })
                }
                Some(Hit::Ab(i)) if self.button_tips => Some(
                    if self.devices[i].ab == Some(AbSide::B) {
                        "Settings B are live. Click to go back to settings A"
                    } else {
                        "Settings A are live. Click to compare with settings B"
                    }
                    .to_string(),
                ),
                Some(Hit::StripLock(i)) if self.button_tips => Some(
                    if self.devices[i].locked {
                        "Unlock channel"
                    } else {
                        "Lock channel (blocks every edit; automation still plays)"
                    }
                    .to_string(),
                ),
                Some(Hit::Preview(i)) if self.button_tips => {
                    Some(if self.previewing.as_ref() == Some(&self.devices[i].key) {
                        "Click to stop the preview".to_string()
                    } else {
                        "Preview: run this player and the ones after it on their own while the \
                         song is stopped, to hear them through the track's instrument"
                            .to_string()
                    })
                }
                Some(Hit::Bypass(i)) if self.button_tips => {
                    let player = self.devices[i]
                        .desc
                        .as_ref()
                        .is_some_and(|d| crate::browser::is_player(d.type_id));
                    let container = self.devices[i]
                        .desc
                        .as_ref()
                        .is_some_and(|d| d.type_id == container_panel::CONTAINER_TYPE);
                    if container {
                        return Some(
                            if self.devices[i].is_bypassed() {
                                "Bypassed: the inside is left out and the audio passes straight \
                                 through. Click to switch the container back in"
                            } else {
                                "Click to bypass the container: its inside is left out and the \
                                 audio passes straight through"
                            }
                            .to_string(),
                        );
                    }
                    Some(
                        match (player, self.devices[i].is_bypassed()) {
                            (false, true) => {
                                "Bypassed: the dry signal passes. Click to switch the effect back in"
                            }
                            (false, false) => "Click to bypass the effect: the dry signal passes",
                            (true, true) => {
                                "Bypassed: the notes pass through unchanged. Click to switch the player back in"
                            }
                            (true, false) => {
                                "Click to bypass the player: the notes pass through unchanged"
                            }
                        }
                        .to_string(),
                    )
                }
                Some(Hit::Plate(i) | Hit::Name(i)) => {
                    let d = &self.devices[i];
                    if self.locked.as_ref() == Some(&d.key) {
                        Some(Self::MASTER_LOCKED_TEXT.to_string())
                    } else {
                        self.outputs.get(&d.key).and_then(|o| o.tooltip.clone())
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn hit(&self, view_pos: Point) -> Option<Hit> {
        if !self.rack_area().contains(view_pos) {
            return None;
        }
        let rp = self.view_to_rack(view_pos);
        self.tree.hit_test(rp).map(|n| *self.tree.data(n))
    }

    fn socket_geo(&self, i: usize, slot: usize) -> Option<&SockGeo> {
        let d = &self.devices[i];
        let s = &d.desc?.sockets[d.spec.back.get(slot)?.socket];
        self.sockets.get(&SocketRef {
            device: d.socket_key().clone(),
            socket: s.key.to_string(),
        })
    }

    /// The compatible socket under the pointer while dragging a cable.
    fn drop_target(&self) -> Option<&SockGeo> {
        let Drag::Cable { anchor, .. } = &self.drag else {
            return None;
        };
        match self.hit(self.pointer) {
            Some(Hit::Socket(i, slot)) => self
                .socket_geo(i, slot)
                .filter(|g| self.can_cable(anchor, &g.end)),
            _ => None,
        }
    }

    fn param_of(
        &self,
        i: usize,
        slot: usize,
    ) -> Option<(&'static atomik_core::ParamDescriptor, ControlKind, f32)> {
        let d = self.devices.get(i)?;
        let desc = d.desc?;
        let pc = d.spec.front.get(slot)?;
        // Descriptors of registered devices are 'static; the interface has no params.
        let p: &'static atomik_core::ParamDescriptor =
            &desc.params[d.spec.param_index(&desc, pc, d.pad)];
        let value = d
            .device
            .as_ref()
            .map_or(p.default, |dev| widget::current_value(dev, p));
        Some((p, pc.kind, value))
    }

    // ------------------------------------------------------------------ events

    /// Handles one event and returns what the app must do. Calls [`Self::sync`] first. Inside a
    /// container the commands and actions carry **path keys** (`layer/synth`), and a gesture
    /// that changes the scope has already changed it when this returns.
    pub fn handle(&mut self, event: &UiEvent, doc: &RackDoc, registry: &Registry) -> Vec<UiAction> {
        // An unfolded container is part of the rack itself: its devices carry path keys and
        // the commands go to the project as they are (see [`inline`]).
        // A press inside a container may start a drag out of it, which the model plans on the
        // whole project (the scope document has only the inside).
        let unfolded = self.scope.is_empty() && doc.devices.iter().any(inline::is_open);
        self.host_doc = match event {
            UiEvent::PointerDown { .. } if self.scope.len() == 1 => Some(doc.clone()),
            UiEvent::PointerDown { .. }
            | UiEvent::PointerUp { .. }
            | UiEvent::Key { .. }
            | UiEvent::FileDrop { .. }
                if unfolded =>
            {
                Some(doc.clone())
            }
            _ => None,
        };
        let view = self.prepare(doc, registry);
        let out = self.handle_in(event, &view, registry);
        self.finish(out, registry)
    }

    fn handle_in(&mut self, event: &UiEvent, doc: &RackDoc, registry: &Registry) -> Vec<UiAction> {
        self.sync_in(doc, registry);
        let mut out = Vec::new();
        match event {
            UiEvent::ModifiersChanged { .. } => {}
            UiEvent::Resize(size) => {
                self.size = *size;
                self.clamp_scroll();
                self.repaint = true;
            }
            UiEvent::Ime(ime) => {
                if let Some(r) = &mut self.rename {
                    r.field.handle_ime(ime);
                    let dev = r.dev;
                    self.bump(dev);
                } else if self.search_has_focus() && self.browser.search.ime(ime) {
                    self.browser.query_changed(registry);
                    self.repaint = true;
                }
            }
            UiEvent::ScaleChanged(s) => {
                self.scale = s.max(0.1);
                self.repaint = true;
            }
            UiEvent::PointerMove { pos, modifiers } => {
                self.pointer_move(*pos, *modifiers, &mut out)
            }
            UiEvent::PointerDown {
                pos,
                button,
                modifiers,
                clicks,
            } => self.pointer_down(*pos, *button, *modifiers, *clicks, doc, registry, &mut out),
            UiEvent::PointerUp { pos, modifiers, .. } => {
                self.pointer_up(*pos, *modifiers, doc, registry, &mut out)
            }
            UiEvent::PointerLeave => {
                self.nav_hover = false;
                self.hover = None;
                self.plus = None;
                self.hover_cable = None;
                self.browser.hover = None;
                self.repaint = true;
            }
            UiEvent::Wheel {
                delta,
                pos,
                modifiers,
            } => self.wheel(*delta, *pos, *modifiers, registry, &mut out),
            UiEvent::Key {
                key,
                modifiers,
                pressed,
            } => {
                if *pressed {
                    self.key(key, *modifiers, doc, registry, &mut out);
                }
            }
            UiEvent::FileHover { pos, paths } => {
                let library = paths.iter().any(|p| library_drop::is_library(p));
                let into = self.patch_target(paths, *pos);
                let replace = if into.is_none() {
                    self.library_replace(paths, *pos, doc, registry)
                        .map(|(_, i)| i)
                } else {
                    None
                };
                let line = into.is_none()
                    && replace.is_none()
                    && library_drop::rack_item(paths).is_some()
                    && self.rack_area().contains(*pos);
                if line {
                    self.pointer = self.patch_insert_point(paths, *pos);
                }
                self.set_lib_drop(line);
                // A library item is never a sample: the sampler panel does not light up. A
                // patch over a device of its own type outlines that device instead of the line.
                let target = if into.is_some() || replace.is_some() {
                    into.or(replace)
                } else if paths.is_empty() || library {
                    None
                } else {
                    self.sampler_at(*pos)
                };
                let pad = target.and_then(|_| self.pad_at(*pos));
                self.set_drop_hover(target);
                self.set_drop_pad(pad);
            }
            UiEvent::FileHoverCancel => {
                self.set_drop_hover(None);
                self.set_drop_pad(None);
                self.set_lib_drop(false);
                self.patch_peek = None;
            }
            UiEvent::FileDrop { pos, paths } => {
                self.set_lib_drop(false);
                if paths.iter().any(|p| library_drop::is_library(p)) {
                    self.set_drop_hover(None);
                    self.set_drop_pad(None);
                    // A patch dropped on a device of its own type is for that device (anywhere
                    // on the panel, not only on its patch strip).
                    let into = self.patch_target(paths, *pos);
                    self.patch_peek = None;
                    if let Some(path) = library_drop::patch_item(paths)
                        && let Some(i) = into
                    {
                        out.push(UiAction::ApplyLibraryPatch {
                            path: path.clone(),
                            device: self.devices[i].key.clone(),
                        });
                        return out;
                    }
                    // A patch dropped on the patch strip of a device is for that device (the
                    // app says why when its type does not fit).
                    if let Some(path) = library_drop::patch_item(paths)
                        && let Some(Hit::Patch(i, _)) = self.hit(*pos)
                    {
                        out.push(UiAction::ApplyLibraryPatch {
                            path: path.clone(),
                            device: self.devices[i].key.clone(),
                        });
                        return out;
                    }
                    // A device row or a patch over the middle of a device of its kind replaces
                    // that device in place.
                    if let Some((path, i)) = self.library_replace(paths, *pos, doc, registry) {
                        out.push(UiAction::ReplaceWithLibrary {
                            path,
                            device: self.devices[i].key.clone(),
                        });
                        return out;
                    }
                    if let Some(path) = library_drop::rack_item(paths)
                        && let Some((container, slot)) =
                            self.drop_slot_at(self.patch_insert_point(paths, *pos), doc)
                    {
                        out.push(UiAction::InsertLibrary {
                            path: path.clone(),
                            container,
                            slot,
                        });
                    }
                    return out;
                }
                let target = self.sampler_at(*pos);
                let pad = target.and_then(|_| self.pad_at(*pos));
                self.set_drop_hover(None);
                self.set_drop_pad(None);
                if let Some(i) = target
                    && !paths.is_empty()
                {
                    out.push(UiAction::ImportSamples {
                        paths: paths.clone(),
                        device: self.devices[i].key.clone(),
                        at_key: pad.map(|(_, p)| atomik_model::pad_key(p)),
                    });
                }
            }
        }
        out
    }

    /// Where devices dropped at the view position `pos` would go: the container they land in
    /// (`None`: the scope the rack shows) and the slot there. `None` outside the rack area.
    pub fn drop_slot_at(&self, pos: Point, doc: &RackDoc) -> Option<(Option<DeviceKey>, RackSlot)> {
        if !self.rack_area().contains(pos) {
            return None;
        }
        let none = vec![false; self.devices.len()];
        let rp = self.view_to_rack(pos);
        let dp = self.drop_point(rp, &none);
        let index = self.slot_index(doc, &dp, &[]);
        // Inside a container there is one column: the index counts its devices.
        let column = if self.scope.is_empty() { dp.column } else { 0 };
        // Dropped in the frame of an unfolded container it lands inside it.
        let frame = self.frame_at(rp, &[]).map(|f| f.container.clone());
        Some(match frame {
            Some(c) => {
                let (index, _, _) = self.inside_drop(&c, rp, &none);
                (Some(c), RackSlot { column: 0, index })
            }
            None => (self.scope_path(), RackSlot { column, index }),
        })
    }

    /// True while devices are being dragged to another place of the rack: the gesture a
    /// release over another song's window turns into a copy there (the press has travelled
    /// or not; the pointer is still down).
    pub fn carries_devices(&self) -> bool {
        matches!(self.drag, Drag::Move { .. })
    }

    /// The marker for devices another song is dragging over this rack, with the pointer at the
    /// view position `pos` (`None`, or a position outside the rack area: the drag left): the
    /// drop line the rack shows for a library item hovering over it, at the slot
    /// [`Self::drop_slot_at`] gives for the drop itself.
    pub fn carried_devices_hover(&mut self, pos: Option<Point>) {
        match pos.filter(|p| self.rack_area().contains(*p)) {
            Some(p) => {
                if self.pointer != p {
                    self.pointer = p;
                    self.repaint = true;
                }
                self.set_lib_drop(true);
            }
            None => self.set_lib_drop(false),
        }
    }

    /// Whether the drop line of a hover over the rack (devices of another song, or a library
    /// item) is shown.
    pub fn drop_line_shown(&self) -> bool {
        self.lib_drop
    }

    /// Ends the drag of devices without moving them (the pointer is released elsewhere).
    pub fn drop_carried(&mut self) {
        if self.carries_devices() {
            self.drag = Drag::None;
            self.repaint = true;
        }
    }

    /// The sampler panel (a front-side, unfolded device that takes samples) at a view
    /// position, as a device index.
    fn sampler_at(&self, pos: Point) -> Option<usize> {
        if self.in_browser(pos) || self.flip != Flip::Front {
            return None;
        }
        let i = self.hit(pos)?.device()?;
        let d = &self.devices[i];
        (d.samples && !d.folded).then_some(i)
    }

    /// The drum pad (device index, pad) at a view position on the front side.
    fn pad_at(&self, pos: Point) -> Option<(usize, u8)> {
        match self.hit(pos)? {
            Hit::Pad(i, pad) => Some((i, pad)),
            _ => None,
        }
    }

    /// The device panel (device index) a patch in `paths` dropped at `pos` loads into: the
    /// panel under the pointer when the file holds one device of that panel's type.
    fn patch_target(&mut self, paths: &[std::path::PathBuf], pos: Point) -> Option<usize> {
        let path = library_drop::patch_item(paths)?;
        let i = self.hit(pos)?.device()?;
        let type_id = self.devices[i].device.as_ref()?.type_id.clone();
        if self.patch_peek.as_ref().is_none_or(|(p, _)| p != path) {
            self.patch_peek = Some((path.clone(), library_drop::patch_device_type(path)));
        }
        let held = self.patch_peek.as_ref()?.1.as_deref()?;
        (held == type_id).then_some(i)
    }

    /// Where a library item dropped at `pos` goes, as a view position: the pointer, except
    /// for a patch over a device panel that does not take it, which goes right below that
    /// device.
    fn patch_insert_point(&self, paths: &[std::path::PathBuf], pos: Point) -> Point {
        if library_drop::patch_item(paths).is_some()
            && let Some(i) = self.hit(pos).and_then(Hit::device)
            && i > 0
        {
            let d = &self.devices[i];
            let rp = self.view_to_rack(pos);
            return self.rack_to_view(Point::new(rp.x, d.y + d.height / 2.0 + 1.0));
        }
        pos
    }

    fn set_lib_drop(&mut self, on: bool) {
        if self.lib_drop != on {
            self.lib_drop = on;
            self.repaint = true;
        }
    }

    fn set_drop_pad(&mut self, target: Option<(usize, u8)>) {
        if self.drop_pad != target {
            self.drop_pad = target;
            self.repaint = true;
        }
    }

    /// Selects a pad of a drum panel (view state; the panel shows that pad's knobs).
    fn select_pad(&mut self, i: usize, pad: u8) {
        let d = &mut self.devices[i];
        if d.pad != pad {
            d.pad = pad;
            d.revision += 1;
            d.lists = [None, None];
            self.pads.insert(d.key.clone(), pad);
            self.repaint = true;
        }
    }

    fn set_drop_hover(&mut self, target: Option<usize>) {
        if self.drop_hover != target {
            self.drop_hover = target;
            self.repaint = true;
        }
    }

    /// The mouse cursor to show. A device dragged past the threshold shows the closed hand over
    /// the rack and the not-allowed cursor where a release drops it (the navigator, anywhere
    /// outside the rack area); a palette row dragged out shows the copy cursor over the rack
    /// (the release inserts a device) and not-allowed elsewhere. Over the plate or the name of
    /// a device that can be dragged it is the open hand.
    pub fn cursor(&self) -> crate::CursorHint {
        use crate::CursorHint;
        let over_rack = self.rack_area().contains(self.pointer) && !self.in_navigator(self.pointer);
        match &self.drag {
            Drag::Move { start, at, .. } if (*at - *start).hypot() > MOVE_THRESHOLD => {
                if over_rack {
                    CursorHint::Dragging
                } else {
                    CursorHint::NotAllowed
                }
            }
            Drag::Browser { active: true, .. } => {
                if over_rack {
                    CursorHint::Copy
                } else {
                    CursorHint::NotAllowed
                }
            }
            Drag::None => match self.hover {
                Some(Hit::Plate(i) | Hit::Name(i))
                    if self.locked.as_ref() != Some(&self.devices[i].key) =>
                {
                    CursorHint::Hand
                }
                _ => CursorHint::Default,
            },
            _ => CursorHint::Default,
        }
    }

    /// The sampler panel files are being dragged over (it is highlighted as a drop target).
    pub fn drop_hover(&self) -> Option<&DeviceKey> {
        self.drop_hover.map(|i| &self.devices[i].key)
    }

    fn in_browser(&self, pos: Point) -> bool {
        self.browser.visible && pos.x < BROWSER_WIDTH
    }

    fn select(&mut self, i: usize, out: &mut Vec<UiAction>) {
        self.select_only(i, out);
    }

    fn update_hover(&mut self, pos: Point) {
        let hit = if self.in_browser(pos) {
            None
        } else {
            self.hit(pos)
        };
        let old_hover = (self.hover, self.hover_cable.clone());
        self.hover = hit;
        self.hover_cable = None;
        if self.flip == Flip::Back
            && !matches!(hit, Some(Hit::Socket(..) | Hit::Control(..) | Hit::Fold(_)))
            && self.rack_area().contains(pos)
        {
            let rp = self.view_to_rack(pos);
            let tol = cables::HIT_TOLERANCE / self.zoom.min(1.0);
            let candidates: Vec<Cable> = self.cables.clone();
            for c in candidates.iter().rev() {
                if self.mode_shows(c)
                    && (self.show_links || !self.links.contains(c))
                    && let Some(curve) = self.cable_curve(c)
                    && cables::hits_curve(&curve, rp, tol)
                {
                    self.hover_cable = Some(c.clone());
                    break;
                }
            }
        }
        self.update_plus(pos);
        let rows = self.browser.hover;
        self.browser.hover = None;
        if old_hover != (self.hover, self.hover_cable.clone()) || rows != self.browser.hover {
            self.repaint = true;
        }
    }

    fn pointer_move(&mut self, pos: Point, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        self.pointer = pos;
        if self.rename_field_drag(pos) {
            return;
        }
        let rp = self.view_to_rack(pos);
        if self.sc_menu.is_some() {
            self.sc_hover(pos);
        }
        if self.tonal_menu.is_some() {
            self.tonal_hover(pos);
        }
        if self.ref_menu.is_some() {
            self.ref_hover(pos);
        }
        if self.eq_menu.is_some() {
            self.eq_menu_hover(pos);
        }
        if self.choice_menu.is_some() {
            self.choice_hover(pos);
        }
        if self.plugin_menu.is_some() {
            self.plugin_menu_hover(pos);
        }
        if self.macro_menu.is_some() {
            self.macro_hover(pos);
        }
        self.crumb_hover_at(pos);
        match self.drag.clone() {
            Drag::Eq(e) => self.eq_move(e, rp, out),
            Drag::EqBand(e) => self.eq_graph_move(e, rp, out),
            Drag::Wave(w) => self.wave_move(w, rp, out),
            Drag::Duck(d) => self.duck_move(d, rp, out),
            Drag::Fm6(d) => self.fm6_move(d, rp, out),
            Drag::Graintable(d) => self.graintable_move(d, rp, out),
            Drag::GraintableView(d) => self.graintable_view_move(d, rp, out),
            Drag::Drum(d) => self.drum_move(d, pos, out),
            Drag::Beats(d) => self.beats_move(d, pos, out),
            Drag::Value {
                dev,
                slot,
                mut drag,
                merge,
                last_y,
                start,
                value,
            } => {
                let Some((p, _, _)) = self.param_of(dev, slot) else {
                    return;
                };
                let horizontal = self.is_mix_fader(dev, p.key) || self.is_gain_fader(dev, p.key);
                let (along, delta) = if horizontal {
                    (pos.x, pos.x - last_y)
                } else {
                    (pos.y, last_y - pos.y)
                };
                let v = drag.update(p, delta, self.fine_adjust(modifiers));
                if v.to_bits() != value.to_bits() {
                    out.push(param_cmd(&self.devices[dev].key, p.key, v, Some(merge)));
                }
                self.drag = Drag::Value {
                    dev,
                    slot,
                    drag,
                    merge,
                    last_y: along,
                    start,
                    value: v,
                };
                self.repaint = true;
            }
            Drag::Cable {
                anchor, detached, ..
            } => {
                self.drag = Drag::Cable {
                    anchor,
                    pos: rp,
                    detached,
                };
                self.repaint = true;
            }
            Drag::Move {
                dev,
                start,
                collapse,
                ..
            } => {
                self.drag = Drag::Move {
                    dev,
                    start,
                    at: rp,
                    collapse,
                };
                self.repaint = true;
            }
            Drag::Browser { row, start, active } => {
                let active = active || (pos - start).hypot() > MOVE_THRESHOLD;
                self.drag = Drag::Browser { row, start, active };
                self.repaint = true;
            }
            Drag::Pan { last } => {
                self.drag = Drag::Pan { last: pos };
                self.scroll_by(last - pos);
            }
            Drag::Navigator { .. } => self.navigator_follow(pos),
            Drag::Assign {
                device,
                param,
                from,
                ..
            } => {
                self.drag = Drag::Assign {
                    device,
                    param,
                    from,
                    at: rp,
                };
                self.repaint = true;
            }
            Drag::Pad { .. } => {}
            Drag::Sens {
                dev,
                start_y,
                start,
            } => {
                let v = f64::from(start) + (start_y - pos.y) * 0.8;
                self.store_sens(dev, v.round().clamp(0.0, 100.0) as u8);
            }
            Drag::None => {
                self.navigator_hover(pos);
                if self.in_navigator(pos) {
                    if self.hover.take().is_some() || self.hover_cable.take().is_some() {
                        self.repaint = true;
                    }
                } else if self.in_browser(pos) {
                    let row = self.browser.row_at(pos, 64);
                    if row != self.browser.hover || self.hover.is_some() {
                        self.browser.hover = row;
                        self.hover = None;
                        self.hover_cable = None;
                        self.repaint = true;
                    }
                } else {
                    self.update_hover(pos);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments, reason = "event fields are passed through")]
    fn pointer_down(
        &mut self,
        pos: Point,
        button: PointerButton,
        modifiers: Modifiers,
        clicks: u8,
        doc: &RackDoc,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        self.toast = None;
        self.context_slot = None;
        self.context_new_column = false;
        self.pointer = pos;
        self.repaint = true;
        if self.big_meter_press(pos, button, out) {
            return;
        }
        if self.macro_press(pos, out) || self.plugin_menu_press(pos) {
            return;
        }
        if self.sc_press(pos, doc, registry, out)
            || self.ref_press(pos, out)
            || self.tonal_press(pos, out)
            || self.choice_press(pos, out)
            || self.eq_menu_press(pos, out)
        {
            return;
        }
        if self.crumb_press(pos, button) {
            return;
        }
        if self.navigator_press(pos, button) {
            return;
        }
        if self.in_browser(pos) {
            self.browser.focused = true;
            if button == PointerButton::Primary && Browser::in_search(pos) {
                self.browser.search_press(pos, clicks, modifiers.shift);
                return;
            }
            if button == PointerButton::Secondary && self.browser.search.right_click(pos) {
                return;
            }
            let rows = self.browser.list(registry);
            if let Some(i) = self.browser.row_at(pos, rows.len())
                && let crate::browser::BrowserRow::Chips(line) = &rows[i]
            {
                // A chip of the tag cloud switches its filter on or off.
                if button == PointerButton::Primary
                    && let Some(key) = self.browser.chip_at(i, *line, pos)
                {
                    self.browser.toggle_chip(&key, registry);
                    self.repaint = true;
                }
                return;
            }
            if let Some(i) = self.browser.row_at(pos, rows.len())
                && rows[i].selectable()
            {
                self.browser.highlighted = i;
                if clicks >= 2 && button == PointerButton::Primary {
                    let inserting = self.inserting();
                    out.extend(self.add_row_action(&rows[i], doc, modifiers));
                    if inserting {
                        self.set_browser_visible(false);
                    }
                } else if button == PointerButton::Primary {
                    // A press that travels past the threshold drags the device out.
                    self.drag = Drag::Browser {
                        row: rows[i].clone(),
                        start: pos,
                        active: false,
                    };
                }
            }
            return;
        }
        self.browser.focused = false;
        if self.rename_field_press(pos, clicks, modifiers.shift, button) {
            return;
        }
        if self.device_rename_press(pos, out) {
            return;
        }
        self.cancel_rename();
        if button == PointerButton::Middle {
            self.drag = Drag::Pan { last: pos };
            return;
        }
        if button == PointerButton::Primary && self.handle_press(pos, doc, registry, out) {
            return;
        }
        let Some(hit) = self.hit(pos) else { return };
        let rp = self.view_to_rack(pos);
        // A locked strip takes no edit: its controls and mix parts do not react.
        if button == PointerButton::Primary
            && matches!(hit, Hit::Control(..) | Hit::Mix(..))
            && let Some(i) = hit.device()
            && self.devices[i].locked
        {
            self.notify_rejected(format!("Channel {} is locked", self.devices[i].name));
            return;
        }
        match (hit, button) {
            (Hit::StripLock(i), PointerButton::Primary) => self.lock_down(i, out),
            (Hit::Fold(i), PointerButton::Primary) if modifiers.alt => {
                // Alt folds or unfolds the whole column the device is in, to the state the
                // click would give this device.
                let (column, folded) = (self.devices[i].column, !self.devices[i].folded);
                let keys: Vec<DeviceKey> = self
                    .inner_range()
                    .map(|j| &self.devices[j])
                    .filter(|d| {
                        d.column == column
                            && !inline::is_inner(&d.key)
                            && self.locked.as_ref() != Some(&d.key)
                    })
                    .map(|d| d.key.clone())
                    .collect();
                out.push(UiAction::Command(Command::Workflow(
                    WorkflowCommand::SetFoldedMany { keys, folded },
                )));
            }
            (Hit::Fold(i), PointerButton::Primary) => {
                let d = &self.devices[i];
                out.push(UiAction::Command(Command::SetFolded {
                    key: d.key.clone(),
                    folded: !d.folded,
                }));
            }
            (Hit::Bypass(i), PointerButton::Primary) => self.bypass_down(i, out),
            (Hit::Preview(i), PointerButton::Primary) => self.preview_down(i, out),
            (Hit::Ab(i), PointerButton::Primary) => {
                self.select(i, out);
                out.push(UiAction::DeviceAb {
                    device: self.devices[i].key.clone(),
                    request: AbRequest::Toggle,
                });
            }
            (Hit::Patch(i, op), PointerButton::Primary) => {
                self.select(i, out);
                out.push(UiAction::DevicePatch {
                    device: self.devices[i].key.clone(),
                    op,
                });
            }
            (Hit::Patch(i, PatchOp::Browse), PointerButton::Secondary) => {
                self.select(i, out);
                out.push(UiAction::DevicePatch {
                    device: self.devices[i].key.clone(),
                    op: PatchOp::Siblings,
                });
            }
            (Hit::Name(i), PointerButton::Primary) if clicks >= 2 => {
                self.begin_device_rename(i, out)
            }
            (Hit::Plate(i) | Hit::Name(i), PointerButton::Primary) => {
                let collapse = self.select_click(i, modifiers, out);
                if self.locked.as_ref() == Some(&self.devices[i].key) {
                    // The Master Section is selected by the press but never dragged.
                    if collapse {
                        self.collapse_to(i, out);
                    }
                    return;
                }
                self.drag = Drag::Move {
                    dev: i,
                    start: rp,
                    at: rp,
                    collapse,
                };
                self.plan_container_drops(i, doc, registry);
            }
            (Hit::Edit(i), PointerButton::Primary) => {
                self.select(i, out);
                let device = self.devices[i].key.clone();
                out.push(if self.devices[i].spec.drum.is_some() {
                    UiAction::OpenStepEditor { device, clip: None }
                } else if self.devices[i].spec.slicer.is_some() {
                    UiAction::OpenSliceEditor(device)
                } else {
                    UiAction::OpenSampleEditor(device)
                });
            }
            (Hit::Sample(i), PointerButton::Primary) => {
                self.select(i, out);
                let d = &self.devices[i];
                let at_key = d.spec.drum.is_some().then(|| atomik_model::pad_key(d.pad));
                out.push(UiAction::SampleInto {
                    device: d.key.clone(),
                    at_key,
                });
            }
            (Hit::Sample(_), PointerButton::Secondary) => out.push(UiAction::CycleSamplingInput),
            (Hit::SliceBtn(i), PointerButton::Primary) => {
                self.select(i, out);
                let d = &self.devices[i];
                // Without a loop there is nothing to slice.
                if d.device.as_ref().is_some_and(|dev| !dev.zones.is_empty()) {
                    out.push(UiAction::SliceLoop {
                        device: d.key.clone(),
                        mode: SliceMode::Transients {
                            sensitivity: d.sens,
                        },
                    });
                }
            }
            (Hit::ToTrack(i), PointerButton::Primary) => {
                self.select(i, out);
                let d = &self.devices[i];
                if d.device.as_ref().is_some_and(|dev| !dev.zones.is_empty()) {
                    out.push(UiAction::SlicesToTrack {
                        device: d.key.clone(),
                    });
                }
            }
            (Hit::Sens(i), PointerButton::Primary) => {
                self.select(i, out);
                if clicks >= 2 {
                    self.store_sens(i, autolayout::DEFAULT_SLICE_SENSITIVITY);
                } else {
                    self.drag = Drag::Sens {
                        dev: i,
                        start_y: pos.y,
                        start: self.devices[i].sens,
                    };
                }
            }
            (Hit::Strip(i), PointerButton::Primary) if clicks >= 2 => {
                self.select(i, out);
                out.push(UiAction::OpenSliceEditor(self.devices[i].key.clone()));
            }
            (Hit::ToChannel(i), PointerButton::Primary) => {
                self.select(i, out);
                let d = &self.devices[i];
                if !self.scope.is_empty() || inline::is_inner(&d.key) {
                    self.notify_info(
                        "Devices inside a container reach the console through the container",
                    );
                } else if !d.pad_cabled[usize::from(d.pad - 1)] {
                    out.push(UiAction::Command(Command::Console(
                        ConsoleCommand::AddChannelFor {
                            source: d.key.clone(),
                            out_l: format!("pad{}_out_l", d.pad),
                            out_r: format!("pad{}_out_r", d.pad),
                            name: None,
                        },
                    )));
                }
            }
            (Hit::Pad(i, pad), PointerButton::Primary) => {
                self.select(i, out);
                self.select_pad(i, pad);
                let device = self.devices[i].key.clone();
                let key = atomik_model::pad_key(pad);
                out.push(UiAction::AuditionVelocity {
                    device: device.clone(),
                    key,
                    velocity: PAD_AUDITION_VELOCITY,
                    on: true,
                });
                self.drag = Drag::Pad { device, key };
            }
            (Hit::PadGrid(i), PointerButton::Primary) if clicks >= 2 => {
                self.select(i, out);
                out.push(UiAction::OpenStepEditor {
                    device: self.devices[i].key.clone(),
                    clip: None,
                });
            }
            (Hit::Container(i, b), PointerButton::Primary) => self.container_down(i, b, out),
            (Hit::Mix(i, b), PointerButton::Primary) => self.mix_down(i, b, doc, registry, out),
            (Hit::AreaRow(i), PointerButton::Primary) => self.area_row_down(i, out),
            (Hit::MacroName(i, n), PointerButton::Primary) => {
                self.macro_name_down(i, n, clicks, out);
            }
            (Hit::Plugin(i, b), PointerButton::Primary) => self.plugin_down(i, b, rp, out),
            (Hit::Device(i), PointerButton::Primary)
                if clicks >= 2
                    && self.flip == Flip::Front
                    && self.devices[i].spec.container.is_some() =>
            {
                self.container_down(i, ContainerButton::Fold, out);
            }
            (Hit::Device(i), PointerButton::Primary)
                if clicks >= 2
                    && self.flip == Flip::Front
                    && self.devices[i].samples
                    && self.devices[i].spec.drum.is_none()
                    && self.devices[i].spec.slicer.is_none() =>
            {
                self.select(i, out);
                out.push(UiAction::OpenSampleEditor(self.devices[i].key.clone()));
            }
            (Hit::Player(i, PlayerBtn::Wheel(WheelButton::Wheel)), PointerButton::Secondary) => {
                self.wheel_menu(i, rp, pos, out);
            }
            (Hit::Player(i, PlayerBtn::ScaleTag), PointerButton::Secondary) => {
                self.scale_tag_down(i, false, out);
            }
            (Hit::Player(i, b), PointerButton::Primary) => {
                self.player_down(i, b, modifiers, clicks, out);
            }
            (Hit::EqPlot(i), PointerButton::Primary | PointerButton::Secondary)
                if self.is_eq(i) =>
            {
                self.eq_graph_down(i, rp, pos, button, modifiers, clicks, out);
            }
            (Hit::EqPlot(i), PointerButton::Primary) => self.eq_down(i, rp, clicks, out),
            (Hit::Wave(i), PointerButton::Primary) => self.wave_down(i, rp, out),
            (Hit::Preset(i, n), PointerButton::Primary) => self.preset_down(i, n, out),
            (Hit::ScButton(i), PointerButton::Primary) => self.sc_open(i, doc, registry),
            (Hit::Resonance(i, btn), PointerButton::Primary) => self.resonance_down(i, btn, out),
            (Hit::SpecRef(i), PointerButton::Primary) => self.ref_open(i, out),
            (Hit::SpecStats(i), PointerButton::Primary) => {
                self.select(i, out);
                out.push(UiAction::PulseParam {
                    device: self.devices[i].key.clone(),
                    param: crate::analyser_paint::STATS_RESET_KEY.to_owned(),
                });
            }
            (Hit::Tonal(i), PointerButton::Primary) => self.tonal_open(i, out),
            (Hit::DuckPlot(i), PointerButton::Primary) => self.duck_down(i, rp, clicks, out),
            (Hit::DuckLearn(i), PointerButton::Primary) => self.duck_learn_down(i, out),
            (
                h @ (Hit::HeadphoneImport(i) | Hit::HeadphoneGraph(i) | Hit::HeadphoneRemove(i)),
                PointerButton::Primary,
            ) => self.headphone_down(i, h, out),
            (Hit::TableEdit(i), PointerButton::Primary) => {
                self.select(i, out);
                out.push(UiAction::EditWavetable(self.devices[i].key.clone()));
            }
            (Hit::Graintable(i, env), PointerButton::Primary | PointerButton::Secondary) => {
                self.graintable_down(i, usize::from(env), rp, button, clicks, out);
            }
            (Hit::Fm6(i, part), PointerButton::Primary | PointerButton::Secondary) => {
                self.fm6_down(i, part, rp, button, clicks, out);
            }
            (Hit::TunerButton(i), PointerButton::Primary) => self.tuner_toggle(i, out),
            (h @ (Hit::IoClip(..) | Hit::IoHeader(_)), PointerButton::Primary) => self.io_down(h),
            (Hit::IoFocus(_, which), PointerButton::Primary) => {
                out.push(UiAction::TakeFocus(which));
            }
            (Hit::IoCell(i, socket), PointerButton::Primary) => self.io_cell_down(i, socket, out),
            (Hit::ReturnEdit(i, slot), PointerButton::Primary) => {
                self.return_edit_down(i, slot, out)
            }
            (Hit::Plate(i) | Hit::Name(i) | Hit::Device(i), PointerButton::Secondary) => {
                self.select_for_menu(i, out);
                out.push(UiAction::ContextMenu {
                    target: ContextTarget::Device,
                    at: pos,
                });
            }
            (Hit::Device(i), PointerButton::Primary) => {
                if self.select_click(i, modifiers, out) {
                    self.collapse_to(i, out);
                }
            }
            (
                Hit::Plate(i)
                | Hit::Edit(i)
                | Hit::ToChannel(i)
                | Hit::Pad(i, _)
                | Hit::PadGrid(i)
                | Hit::SliceBtn(i)
                | Hit::ToTrack(i)
                | Hit::Sens(i)
                | Hit::Strip(i)
                | Hit::Wave(i)
                | Hit::EqPlot(i)
                | Hit::Preset(i, _)
                | Hit::PresetGrid(i)
                | Hit::Player(i, _)
                | Hit::Container(i, _)
                | Hit::Mix(i, _)
                | Hit::MacroName(i, _)
                | Hit::Plugin(i, _)
                | Hit::ScButton(i)
                | Hit::Resonance(i, _)
                | Hit::SpecRef(i)
                | Hit::SpecStats(i)
                | Hit::Tonal(i)
                | Hit::DuckPlot(i)
                | Hit::DuckLearn(i)
                | Hit::HeadphoneImport(i)
                | Hit::HeadphoneGraph(i)
                | Hit::HeadphoneRemove(i)
                | Hit::TableEdit(i)
                | Hit::Fm6(i, _)
                | Hit::Graintable(i, _)
                | Hit::Preview(i)
                | Hit::TunerButton(i),
                _,
            ) => self.select(i, out),
            (Hit::Control(i, slot), _) => {
                if let Some(n) = self.tree.find(|h| *h == Hit::Control(i, slot)) {
                    self.tree.set_focus(Some(n));
                }
                if self.plugin_unpin_wanted(i, button, modifiers) {
                    self.plugin_unpin(i, slot, out);
                } else if self.macro_menu_wanted(i, slot, button, modifiers) {
                    self.macro_menu_open(i, slot, rp);
                } else {
                    self.control_down(i, slot, button, clicks, modifiers, out);
                }
            }
            (Hit::Socket(i, slot), PointerButton::Primary) => self.cable_down(i, slot, rp, doc),
            (Hit::Socket(i, slot), PointerButton::Secondary) => {
                self.jack_menu_down(i, slot, pos, out)
            }
            (Hit::Rack, PointerButton::Primary) if clicks >= 2 => {
                self.set_browser_visible(true);
                out.push(UiAction::OpenBrowser);
            }
            (Hit::Rack, PointerButton::Primary) => self.clear_selection_by_click(),
            (Hit::Rack, PointerButton::Secondary) => {
                self.column_target = self.column_at(rp.x);
                self.context_slot = self.slot_at(rp, doc);
                self.context_new_column =
                    self.context_slot.is_some() && self.drop_column(rp.x) == self.columns;
                out.push(UiAction::ContextMenu {
                    target: ContextTarget::Rack,
                    at: pos,
                });
            }
            _ => {}
        }
    }

    /// A press on the BYPASS switch of an effect's name strip: toggles its `bypass` param,
    /// one undo step like any other param edit.
    /// A press on the play button of a note player: selects it (live notes then go to it) and
    /// asks the app to start or stop its preview. The lamp follows the app's answer
    /// ([`Self::set_previewing`]).
    fn preview_down(&mut self, i: usize, out: &mut Vec<UiAction>) {
        self.select(i, out);
        out.push(UiAction::PreviewPlayer(self.devices[i].key.clone()));
    }

    /// A press on the lock button of a console strip: locks it, or unlocks it when it is locked.
    fn lock_down(&mut self, i: usize, out: &mut Vec<UiAction>) {
        self.select(i, out);
        let d = &self.devices[i];
        out.push(UiAction::Command(Command::Console(
            ConsoleCommand::SetLocked {
                strips: vec![d.key.clone()],
                locked: !d.locked,
            },
        )));
    }

    fn bypass_down(&mut self, i: usize, out: &mut Vec<UiAction>) {
        self.select(i, out);
        if self.driven_by(i, autolayout::BYPASS_KEY).is_some() {
            self.notify_driven(i, autolayout::BYPASS_KEY);
            return;
        }
        let on = self.devices[i].is_bypassed();
        let key = self.devices[i].key.clone();
        out.push(param_cmd(
            &key,
            autolayout::BYPASS_KEY,
            if on { 0.0 } else { 1.0 },
            None,
        ));
    }

    fn control_down(
        &mut self,
        i: usize,
        slot: usize,
        button: PointerButton,
        clicks: u8,
        modifiers: Modifiers,
        out: &mut Vec<UiAction>,
    ) {
        let Some((p, kind, value)) = self.param_of(i, slot) else {
            return;
        };
        out.push(UiAction::ParamTouched {
            device: self.devices[i].key.clone(),
            param: p.key.to_owned(),
        });
        // A primary click with the edit-automation role held shows the control's lane and does
        // nothing else (no drag, no change of value).
        if button == PointerButton::Primary && self.edit_automation_click(modifiers) {
            out.push(UiAction::EditAutomation {
                device: self.devices[i].key.clone(),
                param: p.key.to_owned(),
            });
            return;
        }
        // A knob dragged with the assign role held is dropped on a macro knob.
        if button == PointerButton::Primary
            && self.assign_drag_wanted(modifiers)
            && self.assign_down(i, slot)
        {
            return;
        }
        // A param a container's macro drives is locked, and so is one a bank drives inside an
        // open container; the right-click menu stays (Remove from Macro). A param a bank drives
        // at the top level is edited like any other: the app moves the range of its assignment.
        if self.driven_by(i, p.key).is_some()
            && !(self.scope.is_empty()
                && (button == PointerButton::Secondary || !inline::is_inner(&self.devices[i].key)))
        {
            self.notify_driven(i, p.key);
            return;
        }
        let key = self.devices[i].key.clone();
        // The gain tool's RESET is momentary: nothing is stored, the app pulses the param.
        if button == PointerButton::Primary
            && kind == ControlKind::Toggle
            && self.is_momentary(i, p.key)
        {
            out.push(UiAction::PulseParam {
                device: key,
                param: p.key.to_owned(),
            });
            return;
        }
        match (kind, button) {
            // A right click on a knob, a fader or a switch opens its MIDI menu.
            (
                ControlKind::Knob | ControlKind::Fader | ControlKind::Toggle,
                PointerButton::Secondary,
            ) => {
                out.push(UiAction::ControlMenu {
                    device: key,
                    param: p.key.to_owned(),
                    at: self.pointer,
                });
            }
            (ControlKind::Knob | ControlKind::Fader, PointerButton::Primary) => {
                // A double-click or a click with the reset role held resets to the default.
                if clicks >= 2 || self.reset_click(modifiers) {
                    out.push(param_cmd(&key, p.key, p.clamp(p.default), None));
                } else {
                    // The mix channel's fader runs along its track: its length is the range.
                    let gain_fader = self.is_gain_fader(i, p.key);
                    let horizontal = self.is_mix_fader(i, p.key) || gain_fader;
                    let ppr = if gain_fader {
                        self.gain_fader_pixels(i)
                    } else if horizontal {
                        let (x0, x1, _) = self.mix_travel(i, p.key);
                        (x1 - x0) * self.zoom
                    } else if let Some(len) = self.drawbar_pixels(i, p.key, slot) {
                        len
                    } else if kind == ControlKind::Fader {
                        widget::FADER_PIXELS_PER_RANGE
                    } else {
                        widget::KNOB_PIXELS_PER_RANGE
                    };
                    let merge = self.next_merge;
                    self.next_merge += 1;
                    self.drag = Drag::Value {
                        dev: i,
                        slot,
                        drag: self.value_drag(i, p, value, ppr * self.knob_range.travel()),
                        merge,
                        last_y: if horizontal {
                            self.pointer.x
                        } else {
                            self.pointer.y
                        },
                        start: value,
                        value,
                    };
                    if let Some(n) = self.tree.find(|h| *h == Hit::Control(i, slot)) {
                        self.tree.set_capture(n);
                    }
                }
            }
            (ControlKind::Toggle, PointerButton::Primary) => {
                out.push(param_cmd(&key, p.key, widget::toggled(p, value), None));
            }
            // The stereo tool's SOLO: a press picks the button under the pointer, a right click
            // opens the MIDI menu of the param (a radio does not step backwards).
            (ControlKind::Choice, PointerButton::Secondary) if self.is_stereo_solo(i, p.key) => {
                out.push(UiAction::ControlMenu {
                    device: key,
                    param: p.key.to_owned(),
                    at: self.pointer,
                });
            }
            (ControlKind::Choice, PointerButton::Primary) if self.is_stereo_solo(i, p.key) => {
                let rp = self.view_to_rack(self.pointer);
                if let Some(v) = self.stereo_solo_at(i, rp)
                    && (v - value).abs() > 0.5
                {
                    out.push(param_cmd(&key, p.key, v, None));
                }
            }
            (ControlKind::Choice, PointerButton::Primary) if self.is_sat_type(i, p.key) => {
                self.sat_type_down(i, slot, p, value, out);
            }
            (ControlKind::Choice, PointerButton::Primary)
                if crate::master_panel::is_pick_list(p) =>
            {
                self.choice_open(i, slot);
            }
            (ControlKind::Choice, PointerButton::Primary | PointerButton::Secondary) => {
                let forward = button == PointerButton::Primary;
                out.push(param_cmd(
                    &key,
                    p.key,
                    widget::cycle_choice(p, value, forward),
                    None,
                ));
            }
            _ => {}
        }
    }

    fn cable_down(&mut self, i: usize, slot: usize, rp: Point, doc: &RackDoc) {
        let Some(g) = self.socket_geo(i, slot).cloned() else {
            return;
        };
        let mut anchor = g.end.clone();
        let mut detached = None;
        if g.end.direction == Direction::Input
            && let Some(c) = doc.cables.iter().find(|c| c.to == g.end.at)
            && let Some(from) = self.sockets.get(&c.from)
        {
            anchor = from.end.clone();
            detached = Some(c.clone());
        }
        self.hover_cable = None;
        self.drag = Drag::Cable {
            anchor,
            pos: rp,
            detached,
        };
    }

    fn pointer_up(
        &mut self,
        pos: Point,
        modifiers: Modifiers,
        doc: &RackDoc,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        self.pointer = pos;
        if std::mem::take(&mut self.rename_drag) {
            return;
        }
        // A device drop is worked out in the layout of the drag (which may show the new-column
        // zone), so that drag ends after it.
        let drag = if matches!(self.drag, Drag::Move { .. } | Drag::Browser { .. }) {
            self.drag.clone()
        } else {
            std::mem::replace(&mut self.drag, Drag::None)
        };
        self.repaint = true;
        match drag {
            Drag::None | Drag::Pan { .. } | Drag::Navigator { .. } => {}
            Drag::Pad { device, key } => out.push(audition_off(device, key)),
            Drag::Sens { .. } => {}
            Drag::Assign { device, param, .. } => self.assign_up(&device, &param, pos, out),
            Drag::Eq(_)
            | Drag::EqBand(_)
            | Drag::Wave(_)
            | Drag::Duck(_)
            | Drag::Fm6(_)
            | Drag::Graintable(_)
            | Drag::GraintableView(_) => {
                out.push(UiAction::EndMerge);
            }
            Drag::Drum(d) => self.drum_up(&d, out),
            Drag::Beats(d) => self.beats_up(&d, out),
            Drag::Value { .. } => {
                self.tree.release_capture();
                out.push(UiAction::EndMerge);
            }
            Drag::Cable {
                anchor, detached, ..
            } => {
                self.drag = Drag::Cable {
                    anchor: anchor.clone(),
                    pos: Point::ZERO,
                    detached: detached.clone(),
                };
                let target = self.drop_target().map(|g| g.end.clone());
                self.drag = Drag::None;
                self.cable_up(&anchor, target, detached, modifiers, (doc, registry), out);
            }
            Drag::Move {
                dev,
                start,
                at,
                collapse,
            } => {
                // Released over the navigator the move is dropped, not applied.
                if (at - start).hypot() > MOVE_THRESHOLD && !self.in_navigator(pos) {
                    self.move_drop(dev, doc, registry, modifiers, out);
                } else if collapse {
                    self.collapse_to(dev, out);
                }
            }
            Drag::Browser {
                row, active: true, ..
            } => {
                self.browser_drop(&row, doc, registry, modifiers, out);
                // The drop is done with the search: Ctrl+Z is the document's undo again.
                self.browser.focused = false;
            }
            Drag::Browser { .. } => {}
        }
        self.drag = Drag::None;
        // A drag may have shown the new-column zone: the range is the columns again.
        self.clamp_scroll();
        self.update_hover(pos);
    }

    fn step_control(&self, i: usize, slot: usize, notches: f64, fine: bool) -> Option<UiAction> {
        self.step_control_wrap(i, slot, notches, fine, false)
    }

    /// [`Rack::step_control`]; with `wrap` the saturation type switch cycles round (down, then
    /// back to the top) instead of stopping at its ends, as Space and Enter do.
    fn step_control_wrap(
        &self,
        i: usize,
        slot: usize,
        notches: f64,
        fine: bool,
        wrap: bool,
    ) -> Option<UiAction> {
        let (p, kind, value) = self.param_of(i, slot)?;
        if self.driven_by(i, p.key).is_some()
            && !(self.scope.is_empty() && !inline::is_inner(&self.devices[i].key))
        {
            return None;
        }
        if self.is_momentary(i, p.key) {
            return None;
        }
        let new = match kind {
            ControlKind::Knob | ControlKind::Fader => {
                // A VCA fader stops at 0 dB.
                self.stepped_value(i, p, value, notches, fine)
            }
            ControlKind::Choice if self.is_sat_type(i, p.key) && wrap => {
                widget::cycle_choice(p, value, true)
            }
            ControlKind::Choice if self.is_sat_type(i, p.key) => {
                crate::saturation_panel::type_step(value, notches)
            }
            // A radio stops at its ends: HI does not jump back to NORMAL.
            ControlKind::Choice if self.is_stereo_solo(i, p.key) => {
                p.clamp(p.clamp(value) + if notches > 0.0 { 1.0 } else { -1.0 })
            }
            ControlKind::Choice => widget::cycle_choice(p, value, notches > 0.0),
            ControlKind::Toggle => widget::toggled(p, value),
            ControlKind::Display => return None,
        };
        (new.to_bits() != value.to_bits())
            .then(|| param_cmd(&self.devices[i].key, p.key, new, None))
    }

    fn wheel(
        &mut self,
        delta: Vec2,
        pos: Point,
        modifiers: Modifiers,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        self.sc_menu = None;
        self.ref_menu = None;
        self.tonal_menu = None;
        self.choice_menu = None;
        self.eq_menu = None;
        self.macro_menu = None;
        self.plugin_menu = None;
        if self.navigator_wheel(delta, pos, modifiers) {
            return;
        }
        if self.in_browser(pos) {
            let rows = self.browser.list(registry).len() as f64;
            let max = (rows * 36.0 - (self.size.height - 80.0)).max(0.0);
            self.browser.scroll = (self.browser.scroll - delta.y * SCROLL_STEP).clamp(0.0, max);
            self.repaint = true;
            return;
        }
        if modifiers.command() {
            self.zoom_at(self.zoom * ZOOM_STEP.powf(delta.y), pos);
            return;
        }
        if matches!(self.drag, Drag::None)
            && let Some(Hit::EqPlot(i)) = self.hit(pos)
            && self.eq_wheel(
                i,
                self.view_to_rack(pos),
                delta.y.signum(),
                modifiers.shift,
                out,
            )
        {
            return;
        }
        if matches!(self.drag, Drag::None)
            && let Some(Hit::Fm6(i, fm6_input::Fm6Part::Diagram)) = self.hit(pos)
        {
            self.fm6_wheel(i, delta.y.signum(), out);
            return;
        }
        if matches!(self.drag, Drag::None)
            && let Some(Hit::Preset(i, _) | Hit::PresetGrid(i)) = self.hit(pos)
        {
            out.extend(self.preset_step(i, delta.y.signum()));
            return;
        }
        if matches!(self.drag, Drag::None)
            && let Some(Hit::Player(i, PlayerBtn::Wheel(WheelButton::Beats(n)))) = self.hit(pos)
        {
            self.beats_step(i, usize::from(n), delta.y.signum(), out);
            return;
        }
        if matches!(self.drag, Drag::None)
            && self.wheel_edits_control(modifiers)
            && let Some(Hit::Control(i, slot)) = self.hit(pos)
        {
            if let Some(a) =
                self.step_control(i, slot, delta.y.signum(), self.fine_adjust(modifiers))
            {
                out.push(a);
            }
            return;
        }
        self.wheel_scroll(delta, modifiers);
        self.update_hover(pos);
    }

    /// Scrolls the rack by a wheel delta (Shift turns the vertical wheel sideways).
    fn wheel_scroll(&mut self, delta: Vec2, modifiers: Modifiers) {
        let d = if modifiers.shift && delta.x.abs() < 1e-9 {
            Vec2::new(-delta.y, 0.0)
        } else {
            -delta
        };
        self.scroll_by(d * SCROLL_STEP);
    }

    /// Where a device added from the browser goes: below the selection, else at the end. The
    /// container is `Some` when the selection is inside an unfolded container (`doc` is the
    /// project): the device is added there, after the selected one.
    fn add_place(&self, doc: &RackDoc) -> (Option<DeviceKey>, usize) {
        match self.selected.as_ref() {
            Some(k) if self.scope.is_empty() && inline::is_inner(k) => {
                let (parent, local) = atomik_model::split_path(k);
                let at = parent
                    .as_ref()
                    .and_then(|p| doc.inner(p))
                    .and_then(|c| c.devices.iter().position(|d| d.key == local))
                    .map_or(usize::MAX, |i| i + 1);
                (parent, at)
            }
            Some(k) => (
                None,
                doc.devices
                    .iter()
                    .position(|d| &d.key == k)
                    .map_or(doc.devices.len(), |i| i + 1),
            ),
            None => (None, doc.devices.len()),
        }
    }

    /// The action the browser's add (Enter on a device row) emits for the built-in device
    /// `desc`: below the selection, else at the end, through the creation chain for an
    /// instrument or an effect. Top level only: a container is added to with
    /// `ContainerCommand::AddInner`. For callers that hold a device by type, such as the
    /// library's device rows.
    pub fn add_device_action_for(
        &self,
        desc: &atomik_device_sdk::DeviceDescriptor,
        doc: &RackDoc,
        modifiers: Modifiers,
    ) -> UiAction {
        match self.add_place(doc) {
            (Some(container), index) => {
                self.add_device_inside(desc.type_id, desc.kind, &container, index)
            }
            (None, index) => self.add_device_action(desc.type_id, desc.kind, index, modifiers),
        }
    }

    /// The row of the browser's plugin list for the plugin of type id `type_id`.
    fn plugin_row_of(&self, type_id: &str) -> Option<crate::browser::BrowserRow> {
        self.plugin_catalog
            .iter()
            .position(|e| e.type_id() == type_id)
            .map(crate::browser::BrowserRow::Plugin)
    }

    /// [`Self::add_device_action_for`] for the installed plugin `type_id` (`clap.<id>`,
    /// `vst3.<id>`): `None` when the plugin is not in the catalog the rack knows.
    pub fn add_plugin_action_for(
        &self,
        type_id: &str,
        doc: &RackDoc,
        modifiers: Modifiers,
    ) -> Option<UiAction> {
        let row = self.plugin_row_of(type_id)?;
        match self.add_place(doc) {
            (Some(container), index) => self.add_row_inside(&row, &container, index),
            (None, index) => self.add_row_action_at(&row, index, modifiers),
        }
    }

    /// The action that adds the installed plugin `type_id` at a rack slot (a drop on the rack).
    pub fn add_plugin_slot_action_for(
        &self,
        type_id: &str,
        slot: RackSlot,
        modifiers: Modifiers,
    ) -> Option<UiAction> {
        let row = self.plugin_row_of(type_id)?;
        self.add_row_slot_action(&row, slot, modifiers)
    }

    /// The action that adds the installed plugin `type_id` inside `container` at `index`.
    pub fn add_plugin_inside_for(
        &self,
        type_id: &str,
        container: &DeviceKey,
        index: usize,
    ) -> Option<UiAction> {
        let row = self.plugin_row_of(type_id)?;
        self.add_row_inside(&row, container, index)
    }

    fn add_device_action(
        &self,
        type_id: &str,
        kind: atomik_device_sdk::DeviceKind,
        index: usize,
        modifiers: Modifiers,
    ) -> UiAction {
        // A note player is created on the stack of the selection (Shift adds it unrouted).
        if self.scope.is_empty() && crate::browser::is_player(type_id) {
            return self.create_player_action(type_id, modifiers);
        }
        // At the top level an instrument or an effect is created through the creation chain
        //; inside a container, and for every other device, it is a plain add.
        match self.creation_of(kind) {
            Some(create) if self.scope.is_empty() => self.create_action(
                CreateSource::Type(type_id.to_string()),
                create,
                index,
                modifiers,
            ),
            _ => UiAction::Command(Command::AddDevice {
                index,
                type_id: type_id.to_string(),
                key: None,
            }),
        }
    }

    /// Which creation command a device kind goes through (a utility only in the effect create
    /// browser).
    fn creation_of(&self, kind: atomik_device_sdk::DeviceKind) -> Option<CreateKind> {
        use atomik_device_sdk::DeviceKind;
        match kind {
            DeviceKind::Instrument => Some(CreateKind::Instrument),
            DeviceKind::Effect => Some(CreateKind::Effect),
            DeviceKind::Utility if self.browser.create == Some(CreateKind::Effect) => {
                Some(CreateKind::Effect)
            }
            _ => None,
        }
    }

    /// The creation command of the browser: route = the setting, inverted by Shift; Alt skips
    /// the track. An effect is routed from the selected device.
    fn create_action(
        &self,
        source: CreateSource,
        kind: CreateKind,
        index: usize,
        modifiers: Modifiers,
    ) -> UiAction {
        // An effect bound to a target (Add Send Effect, Add Insert Effect) is always routed
        // there: neither the Workflow setting nor Shift makes it a plain add.
        let bound = kind == CreateKind::Effect && self.bound_target().is_some();
        let options = CreateOptions {
            route: bound || self.auto_route != modifiers.shift,
            skip_track: modifiers.alt,
            disarm: Vec::new(),
        };
        UiAction::Command(Command::Workflow(match kind {
            CreateKind::Instrument => WorkflowCommand::CreateInstrument {
                index,
                source,
                key: None,
                options,
            },
            CreateKind::Player => match &source {
                CreateSource::Type(type_id) => {
                    return self.create_player_action(type_id, modifiers);
                }
                CreateSource::Plugin { .. } => WorkflowCommand::CreateEffect {
                    source,
                    target: CreateTarget::Nothing,
                    key: None,
                    options,
                },
            },
            CreateKind::Effect => WorkflowCommand::CreateEffect {
                source,
                target: self.effect_create_target(),
                key: None,
                options,
            },
        }))
    }

    /// The target "Add Send Effect" or "Add Insert Effect" bound the open effect browser to.
    fn bound_target(&self) -> Option<CreateTarget> {
        self.bound_effect
            .clone()
            .filter(|_| self.browser.visible && self.browser.create == Some(CreateKind::Effect))
    }

    /// What an effect created now is routed from: the target the browser was bound to, else
    /// the selected device, or the master's insert area right after a click on it.
    pub fn effect_create_target(&self) -> CreateTarget {
        if let Some(target) = self.bound_target() {
            return target;
        }
        self.selected
            .clone()
            .map_or(CreateTarget::Nothing, |k| self.effect_target(k))
    }

    /// The creation command of a note player: the stack of the selected device, route = the
    /// setting, inverted by Shift.
    fn create_player_action(&self, type_id: &str, modifiers: Modifiers) -> UiAction {
        UiAction::Command(Command::Workflow(WorkflowCommand::CreatePlayer {
            type_id: type_id.to_string(),
            target: self
                .selected
                .clone()
                .map_or(CreateTarget::Nothing, CreateTarget::Selected),
            options: CreateOptions {
                route: self.auto_route != modifiers.shift,
                skip_track: false,
                disarm: Vec::new(),
            },
        }))
    }

    /// The action that adds a browser row: a device type, or a plugin (`PluginCommand::Add`;
    /// inside a scope the command is lifted into the container on the way out).
    fn add_row_action(
        &self,
        row: &crate::browser::BrowserRow,
        doc: &RackDoc,
        modifiers: Modifiers,
    ) -> Option<UiAction> {
        // A browser opened by a "+" handle inserts at the handle's slot.
        if let Some(slot) = self.insert_at.filter(|_| self.scope.is_empty()) {
            return self.add_row_slot_action(row, slot, modifiers);
        }
        if let Some((container, index)) = self.insert_in.clone().filter(|_| self.scope.is_empty()) {
            return self.add_row_inside(row, &container, index);
        }
        match self.add_place(self.host(doc)) {
            (Some(container), index) => self.add_row_inside(row, &container, index),
            (None, index) => self.add_row_action_at(row, index, modifiers),
        }
    }

    /// [`Self::add_row_action`] at rack index `index` (the flat index of the add commands).
    pub(super) fn add_row_action_at(
        &self,
        row: &crate::browser::BrowserRow,
        index: usize,
        modifiers: Modifiers,
    ) -> Option<UiAction> {
        match row {
            crate::browser::BrowserRow::Device(d) => {
                Some(self.add_device_action(d.type_id, d.kind, index, modifiers))
            }
            crate::browser::BrowserRow::Plugin(n) => {
                let e = self.plugin_catalog.get(*n)?;
                let create = match e.kind {
                    atomik_device_sdk::PluginKindHint::Instrument => Some(CreateKind::Instrument),
                    atomik_device_sdk::PluginKindHint::Effect => Some(CreateKind::Effect),
                    _ => None,
                };
                if self.scope.is_empty()
                    && let Some(kind) = create
                {
                    return Some(self.create_action(
                        CreateSource::Plugin {
                            plugin: e.plugin.clone(),
                            layout: (*e.layout).clone(),
                            path_hint: e.path.clone(),
                        },
                        kind,
                        index,
                        modifiers,
                    ));
                }
                Some(UiAction::Command(Command::Plugin(
                    atomik_model::PluginCommand::Add {
                        index,
                        container: None,
                        plugin: e.plugin.clone(),
                        layout: (*e.layout).clone(),
                        path_hint: e.path.clone(),
                        key: None,
                        auto_split: false,
                    },
                )))
            }
            _ => None,
        }
    }

    fn key(
        &mut self,
        key: &Key,
        modifiers: Modifiers,
        doc: &RackDoc,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        self.repaint = true;
        self.context_slot = None;
        self.context_new_column = false;
        // A name or a search being typed takes the letter chords (undo, copy, paste, ...) itself.
        let typing_chord = self.is_text_owner() && matches!(key, Key::Char(_));
        // Chords with the primary modifier are commands (undo, duplicate, ...): the shell
        // resolves them through the keymap and offers them to `command`.
        if modifiers.command() && !typing_chord {
            return;
        }
        if self.rename.is_some() {
            self.rename_key_press(key, modifiers, out);
            return;
        }
        // Escape drops a device being dragged out of the browser, whatever has the focus.
        if matches!(self.drag, Drag::Browser { .. }) && matches!(key, Key::Escape) {
            self.drag = Drag::None;
            self.tick_clock = None;
            self.clamp_scroll();
            return;
        }
        if self.browser.visible && self.browser.focused {
            let rows = self.browser.list(registry);
            match key {
                Key::Escape | Key::Enter | Key::Up | Key::Down => {}
                // Text, caret moves and deletes: the search field's.
                _ => {
                    if self.browser.search.key(key, modifiers) == SearchKey::Edited {
                        self.browser.query_changed(registry);
                    }
                    return;
                }
            }
            match key {
                Key::Escape => self.browser_escape(registry),
                Key::Down => self.browser_step(true, &rows),
                Key::Up => self.browser_step(false, &rows),
                Key::Enter => self.browser_add_row(&rows, doc, modifiers, out),
                _ => {}
            }
            return;
        }
        let focused = match self.tree.focused().map(|n| *self.tree.data(n)) {
            Some(Hit::Control(i, s)) => Some((i, s)),
            _ => None,
        };
        let fine = self.fine_adjust(modifiers);
        let grid = match self.tree.focused().map(|n| *self.tree.data(n)) {
            Some(Hit::PresetGrid(i)) => Some(i),
            _ => None,
        };
        match key {
            Key::Escape if self.sc_menu.take().is_some() => {}
            Key::Escape if self.ref_close() => {}
            Key::Escape if self.tonal_close() => {}
            Key::Escape if self.choice_menu.take().is_some() => {}
            Key::Escape if self.eq_menu.take().is_some() => {}
            Key::Escape if self.macro_menu.take().is_some() => {}
            Key::Escape if self.plugin_menu.take().is_some() => {}
            Key::Escape if self.escape_goes_up() => self.go_up(1),
            // With nothing to cancel or unfocus, Escape clears the selection.
            Key::Escape if matches!(self.drag, Drag::None) && self.tree.focused().is_none() => {
                self.clear_selection_by_click();
            }
            // A cable drag ends with nothing changed: a cable picked up from an input stays.
            Key::Escape if matches!(self.drag, Drag::Cable { .. }) => {
                self.drag = Drag::None;
                self.update_hover(self.pointer);
            }
            Key::Escape => self.cancel_drag(out),
            Key::Tab => {
                if modifiers.shift {
                    self.tree.focus_prev();
                } else {
                    self.tree.focus_next();
                }
            }
            // Delete is the `edit.delete` command; Backspace with nothing selected leaves the
            // container scope.
            Key::Backspace if self.selected.is_none() && !self.scope.is_empty() => {
                self.go_up(1);
            }
            Key::Up | Key::Right | Key::Down | Key::Left | Key::Home | Key::End
                if grid.is_some() =>
            {
                if let Some(i) = grid {
                    out.extend(self.preset_key(i, key));
                }
            }
            Key::Up | Key::Right | Key::Down | Key::Left | Key::PageUp | Key::PageDown => {
                if let Some((i, s)) = focused {
                    let n = match key {
                        Key::Up | Key::Right => 1.0,
                        Key::Down | Key::Left => -1.0,
                        Key::PageUp => 10.0,
                        _ => -10.0,
                    };
                    out.extend(self.step_control(i, s, n, fine));
                } else if matches!(key, Key::PageUp | Key::PageDown) {
                    let dir = if *key == Key::PageUp { -1.0 } else { 1.0 };
                    self.scroll_by(Vec2::new(0.0, dir * self.size.height * 0.8));
                }
            }
            Key::Space | Key::Enter => {
                if let Some((i, s)) = focused
                    && let Some((_, kind, _)) = self.param_of(i, s)
                    && matches!(kind, ControlKind::Toggle | ControlKind::Choice)
                {
                    if let Some((p, _, _)) = self.param_of(i, s)
                        && self.is_momentary(i, p.key)
                    {
                        out.push(UiAction::PulseParam {
                            device: self.devices[i].key.clone(),
                            param: p.key.to_owned(),
                        });
                        return;
                    }
                    // The saturation type switch cycles round, down and then back to the top.
                    out.extend(self.step_control_wrap(i, s, 1.0, false, true));
                }
            }
            Key::Home => self.set_scroll(0.0),
            Key::End => self.set_scroll(f64::MAX),
            _ => {}
        }
    }

    /// Runs a registry command the shell offers to this view: select all, delete, duplicate,
    /// disconnect and the neighbour keys work on the multi-selection; the device
    /// clipboard is the app's (it needs the document and the clipboard holder). Anything else,
    /// or nothing selected, is [`CommandOutcome::Declined`].
    pub fn command(
        &mut self,
        id: &str,
        _arg: Option<&str>,
        doc: &RackDoc,
        registry: &Registry,
    ) -> CommandOutcome {
        // With the search field focused, Select All, Copy, Cut and Paste are the field's.
        if self.search_has_focus()
            && let Some(changed) = self.browser.search.command(id)
        {
            if changed {
                self.browser.query_changed(registry);
            }
            self.repaint = true;
            return CommandOutcome::Handled(Vec::new());
        }
        // The browser keys, while the browser has the keyboard (a rename in progress and a
        // device dragged out of the browser keep their own Escape: the key goes to them).
        if matches!(
            id,
            "browser.cancel" | "browser.create" | "browser.move_down" | "browser.move_up"
        ) {
            let free = self.rename.is_none() && !matches!(self.drag, Drag::Browser { .. });
            if !(free && self.search_has_focus()) {
                return CommandOutcome::Declined;
            }
            self.repaint = true;
            let rows = self.browser.list(registry);
            let mut out = Vec::new();
            match id {
                "browser.cancel" => self.browser_escape(registry),
                "browser.move_down" => self.browser_step(true, &rows),
                "browser.move_up" => self.browser_step(false, &rows),
                _ => self.browser_add_row(&rows, doc, Modifiers::default(), &mut out),
            }
            return CommandOutcome::Handled(out);
        }
        // The selection holds keys local to the scope: work on the scope's view of the
        // document and lift the actions out, as `handle` does.
        let view = self.prepare(doc, registry);
        self.sync_in(&view, registry);
        match self.selection_command(id, &view, registry) {
            Some(outcome) => outcome,
            None => CommandOutcome::Declined,
        }
    }

    /// Escape in the focused device browser: Create mode (or an insert) cancels and closes,
    /// nothing is removed; otherwise the search is cleared, then the focus leaves the field.
    fn browser_escape(&mut self, registry: &Registry) {
        if self.browser.create.is_some() || self.inserting() {
            self.set_browser_visible(false);
        } else if self.browser.search.is_empty() {
            self.browser.focused = false;
        } else {
            self.browser.clear_query();
            self.browser.query_changed(registry);
        }
    }

    /// Down or Up in the focused device browser: the next or previous selectable row.
    fn browser_step(&mut self, down: bool, rows: &[crate::browser::BrowserRow]) {
        if down {
            if !rows.is_empty() {
                self.browser.highlighted = Browser::next_selectable(rows, self.browser.highlighted);
            }
        } else {
            self.browser.highlighted = Browser::prev_selectable(rows, self.browser.highlighted);
        }
    }

    /// Enter in the focused device browser: adds the highlighted row.
    fn browser_add_row(
        &mut self,
        rows: &[crate::browser::BrowserRow],
        doc: &RackDoc,
        modifiers: Modifiers,
        out: &mut Vec<UiAction>,
    ) {
        if let Some(row) = rows.get(self.browser.highlighted)
            && row.selectable()
        {
            let inserting = self.inserting();
            out.extend(self.add_row_action(row, doc, modifiers));
            if inserting || (self.browser.create.is_some() && !self.browser.keep_open) {
                self.set_browser_visible(false);
            }
        }
    }

    fn cancel_drag(&mut self, out: &mut Vec<UiAction>) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Value {
                dev,
                slot,
                merge,
                start,
                value,
                ..
            } => {
                self.tree.release_capture();
                if start.to_bits() != value.to_bits()
                    && let Some((p, _, _)) = self.param_of(dev, slot)
                {
                    out.push(param_cmd(&self.devices[dev].key, p.key, start, Some(merge)));
                }
                out.push(UiAction::EndMerge);
            }
            Drag::None => self.tree.set_focus(None),
            Drag::Pad { device, key } => out.push(audition_off(device, key)),
            Drag::Sens { dev, start, .. } => self.store_sens(dev, start),
            Drag::Eq(e) => self.eq_cancel(&e, out),
            Drag::EqBand(e) => self.eq_graph_cancel(&e, out),
            Drag::Wave(w) => self.wave_cancel(&w, out),
            Drag::Duck(d) => self.duck_cancel(&d, out),
            Drag::Fm6(d) => self.fm6_cancel(&d, out),
            Drag::Graintable(d) => self.graintable_cancel(&d, out),
            Drag::GraintableView(d) => self.graintable_view_cancel(&d, out),
            Drag::Drum(d) => self.drum_cancel(&d, out),
            Drag::Beats(d) => self.beats_cancel(&d, out),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ painting

    /// Paints the whole view. The canvas receives **physical pixels**: everything is scaled by
    /// the scale factor. Panels are cached per device; cables are an overlay.
    pub fn paint(&mut self, canvas: &mut dyn Canvas, doc: &RackDoc, registry: &Registry) {
        let view = self.prepare(doc, registry);
        self.paint_in(canvas, &view, registry);
    }

    fn paint_in(&mut self, canvas: &mut dyn Canvas, doc: &RackDoc, registry: &Registry) {
        self.sync_in(doc, registry);
        let (w, h) = (self.size.width, self.size.height);
        canvas.push_transform(Affine::scale(self.scale));
        paint::background(canvas, &self.theme, Rect::new(0.0, 0.0, w, h));
        let area = self.rack_area();
        if !self.scope.is_empty() {
            self.paint_breadcrumb(canvas);
        }
        canvas.push_clip(&area.into());
        let origin = self.origin();
        canvas.push_transform(Affine::translate(origin.to_vec2()) * Affine::scale(self.zoom));
        let top = self.view_to_rack(Point::new(area.x0, area.y0)).y;
        let bottom = self.view_to_rack(Point::new(area.x0, h)).y;
        let (rail_top, rail_bottom) = (top.min(0.0) - 40.0, bottom.max(self.content_height) + 40.0);
        for column in 0..self.columns {
            if column == 0 {
                paint::rails(canvas, &self.theme, rail_top, rail_bottom);
            } else {
                canvas.push_transform(Affine::translate((columns::column_left(column), 0.0)));
                paint::rails(canvas, &self.theme, rail_top, rail_bottom);
                canvas.pop_transform();
            }
        }
        self.paint_frames(canvas, top, bottom);
        self.paint_areas(canvas, top, bottom);
        let side = self.flip as usize;
        for i in 0..self.devices.len() {
            let d = &self.devices[i];
            if d.y + d.height < top || d.y > bottom {
                continue;
            }
            let stale = d.lists[side]
                .as_ref()
                .is_none_or(|l| l.revision() != d.revision);
            if stale {
                let list = self.record_panel_list(i, side);
                self.devices[i].lists[side] = Some(list);
            }
            let d = &self.devices[i];
            canvas.push_transform(Affine::translate(d.offset()));
            if let Some(list) = &d.lists[side] {
                canvas.draw_list(list);
            }
            canvas.pop_transform();
        }
        self.paint_overlays(canvas, doc, top, bottom);
        self.paint_midi_marks(canvas, top, bottom);
        canvas.pop_transform();
        canvas.pop_clip();
        self.paint_navigator(canvas);
        self.paint_big_meter(canvas);
        if let Some(t) = self.tooltip() {
            paint::tooltip(canvas, &self.theme, self.pointer, &t);
        }
        if let Some(t) = &self.toast {
            paint::toast(canvas, &self.theme, w, h, t, self.toast_kind);
        }
        if self.browser.visible {
            let send = self.browser_send_entry(doc);
            self.browser.paint(canvas, &self.theme, registry, h, send);
        }
        self.paint_browser_ghost(canvas);
        canvas.pop_transform();
        self.tree.clear_dirty();
        self.repaint = false;
    }

    /// The skin the panel of `d` draws with: the device's own, unless a test forces one.
    fn skin_of(&self, d: &DeviceView) -> Option<SkinId> {
        let device = d.device.as_ref()?;
        self.forced_skin
            .filter(|s| s.fits(&device.type_id))
            .or_else(|| SkinId::resolve(&device.skin, &device.type_id))
    }

    /// The theme of the front panel of `d` when it wears a skin.
    fn skinned_theme(&self, d: &DeviceView) -> Option<Theme> {
        let skin = self.skin_of(d).filter(|_| self.flip == Flip::Front)?;
        let device = d.device.as_ref()?;
        crate::skin::panel_theme(skin, &device.type_id, device.color).map(|(t, _)| t)
    }

    /// Forces a skin on every device that has it, whatever the document says (for tests and
    /// screenshots).
    #[doc(hidden)]
    pub fn force_skin(&mut self, skin: Option<SkinId>) {
        self.forced_skin = skin;
        for d in &mut self.devices {
            d.revision += 1;
            d.lists = [None, None];
        }
        self.nav_cache = None;
        self.repaint = true;
    }

    /// Records the panel of device `i` as seen from `side` into a display list stamped for the
    /// panel cache (the rack paints it, the navigator draws it scaled down).
    fn record_panel_list(&self, i: usize, side: usize) -> DisplayList {
        let d = &self.devices[i];
        let mut list = DisplayList::cached(d.cache_id * 2 + side as u64, d.revision);
        let info = PanelInfo {
            name: d.plate_name(),
            tonal_edit: self
                .rename
                .as_ref()
                .filter(|r| r.dev == i && r.kind == RenameKind::Target)
                .map(|r| &r.field),
            editing_name: self
                .rename
                .as_ref()
                .filter(|r| r.dev == i && r.kind == RenameKind::Device)
                .map(|r| &r.field),
            caption: &d.caption,
            accent: d.accent,
            desc: d.desc.as_ref(),
            device: d.device.as_ref(),
            spec: &d.spec,
            side: self.flip,
            skin: self.skin_of(d),
            folded: d.folded,
            height: d.height,
            patch_browse: self.patch_browse.as_ref() == Some(&d.key),
            seed: paint::seed_of(&d.key.0),
            pad: d.pad,
            pad_names: &d.pad_names,
            pad_cabled: d.pad_cabled[usize::from(d.pad - 1)],
            sensitivity: d.sens,
            fx_meters: &d.meters,
            analyser: &d.analyser,
            sc_source: d.sc.as_deref(),
            headphone: d.hp.as_deref(),
            fx_cv: d.cv,
            fx_phase: (f64::from(d.anim) * 0.03).rem_euclid(1.0) as f32,
            resonance: &d.resonance,
            player: PlayerInfo {
                edit: d.edit,
                meters: &d.meters,
                page: d.page,
                fx_mode: d.fx_mode,
                pad_names: &d.pad_names,
                scope: d.spec.modsrc.is_some().then_some(&d.scope),
                rename: self
                    .rename
                    .as_ref()
                    .filter(|r| r.dev == i && r.kind == RenameKind::Pattern)
                    .map(|r| &r.field),
            },
            plugin: PluginInfo {
                status: &d.plugin_status,
                meters: &d.meters,
                has_channel: d.has_channel,
            },
            container: ContainerInfo {
                rename: self
                    .rename
                    .as_ref()
                    .filter(|r| r.dev == i && r.kind == RenameKind::Macro)
                    .map(|r| (usize::from(r.index), &r.field)),
                has_channel: d.has_channel,
            },
            driven: &d.driven,
            automated: &d.automated,
            io: self.io.info(),
            master: d.master.info(),
            mix: d.mix.info(if d.is_mix() { &d.meters } else { &[] }),
            from_clip: self.clip_scale.is_some(),
            song_scales: &self.song_scales,
            song_key: self.song_harmony.0.as_deref(),
            song_chord: self.song_harmony.1.as_deref(),
            sampling: self.sampling.as_ref() == Some(&d.key),
            previewing: self.previewing.as_ref() == Some(&d.key),
            lock: d.has_lock().then_some(d.locked),
            match_db: d.match_db,
            ab: d.ab,
            grain: crate::granular_panel::GrainInfo {
                meters: &d.meters,
                sample: d.sample.as_ref(),
                peaks: d
                    .device
                    .as_ref()
                    .filter(|_| d.spec.granular.is_some() || d.spec.graintable.is_some())
                    .and_then(|dev| crate::granular_panel::shown_zone(dev, &d.meters))
                    .and_then(|z| self.sample_peaks.get(&z.asset))
                    .map(|p| &**p),
                live: self.graintable_live.get(&d.key).map_or(&[], Vec::as_slice),
            },
        };
        paint::record_panel(&mut list, &self.theme, &info);
        list
    }

    /// The marks of the mapped controls of the front panels in view.
    fn paint_midi_marks(&self, c: &mut dyn Canvas, top: f64, bottom: f64) {
        if self.flip != Flip::Front || self.midi.is_empty() {
            return;
        }
        for d in &self.devices {
            if d.folded || d.y + d.height < top || d.y > bottom {
                continue;
            }
            let Some(desc) = d.desc else { continue };
            for pc in &d.spec.front {
                let Some(p) = desc.params.get(d.spec.param_index(&desc, pc, d.pad)) else {
                    continue;
                };
                self.midi
                    .paint_control(c, &self.theme, &d.key, p.key, pc.rect + d.offset());
            }
        }
    }

    fn paint_overlays(&self, c: &mut dyn Canvas, doc: &RackDoc, top: f64, bottom: f64) {
        let theme = &self.theme;
        // Every selected device is outlined; the primary one (the editors and the live keyboard
        // follow it) is drawn solid, the others lighter.
        for key in &self.selection {
            if let Some(i) = self.device_index(key) {
                let primary = self.selected.as_ref() == Some(key) || self.selection.len() == 1;
                let color = if primary {
                    theme.selection
                } else {
                    theme.selection.with_alpha(0.55)
                };
                paint::outline(c, self.devices[i].rect().inset(-1.0), 3.0, 2.0, color);
            }
        }
        // The output display of the channels and the master, and the lock of the master.
        for d in self.devices.iter().skip(1) {
            if d.y + d.height < top || d.y > bottom {
                continue;
            }
            let plate = paint::plate_rect(d.height, d.folded) + d.offset();
            // What is written on a skinned plate is written in the skin's colours.
            let skinned = self.skinned_theme(d);
            let theme = skinned.as_ref().unwrap_or(theme);
            // A mix channel panel carries its own AUDIO OUTPUT display while it is unfolded.
            if let Some(o) = self.outputs.get(&d.key)
                && !(d.is_mix() && !d.folded)
            {
                paint::output_display(c, theme, plate, d.folded, &o.text, o.warn);
            }
            if let Some(pct) = self.cpu.get(&d.key) {
                paint::cpu_readout(c, theme, plate, d.folded, *pct);
            }
            if let Some(chip) = self.groups.get(&d.key) {
                paint::group_chip(c, theme, plate, d.folded, &chip.name, chip.color);
            }
            if self.locked.as_ref() == Some(&d.key) {
                let at = if d.folded {
                    Point::new(plate.x0 + 112.0, plate.center().y - 1.0)
                } else {
                    Point::new(plate.x1 - 10.0, plate.y0 + 13.0)
                };
                paint::lock_icon(c, theme, at);
            }
        }
        if let Some(n) = self.tree.focused() {
            paint::outline(c, self.tree.rect(n).inset(1.0), 4.0, 1.5, theme.focus);
        }
        if let Some(i) = self.drop_hover {
            let r = self.devices[i].rect();
            paint::fill_rect(c, r, theme.highlight.with_alpha(0.12));
            paint::outline(c, r.inset(-1.0), 3.0, 2.5, theme.highlight);
        }
        if let Some((i, pad)) = self.drop_pad
            && let Some(dr) = self.devices[i].spec.drum
        {
            let r = autolayout::drum_pad_rect(dr.pads, pad) + self.devices[i].offset();
            paint::fill_rect(c, r, theme.highlight.with_alpha(0.3));
            paint::outline(c, r.inset(-1.0), 3.0, 2.5, theme.highlight);
        }
        if self.flip == Flip::Back {
            if let Drag::Cable { anchor, .. } = &self.drag {
                for g in self.sockets.values() {
                    if !g.visible || g.pos.y < top - 20.0 || g.pos.y > bottom + 20.0 {
                        continue;
                    }
                    let ring = match self.socket_highlight(&g.end.at) {
                        SocketHighlight::Source | SocketHighlight::Target => Ring::Strong,
                        SocketHighlight::Compatible => Ring::Highlight,
                        SocketHighlight::Incompatible => Ring::Dim,
                        _ => continue,
                    };
                    let _ = anchor;
                    paint::socket_ring(c, theme, g.pos, ring);
                }
            }
            // CV activity: a lit disc on both jacks of every active CV cable (also while the
            // cables themselves are hidden); the cable glows below.
            for cable in self.cv_activity.keys() {
                let step = self.cv_activity_step(cable);
                if step == 0 {
                    continue;
                }
                for end in [&cable.from, &cable.to] {
                    if let Some(g) = self.sockets.get(end)
                        && g.visible
                        && g.pos.y >= top - 20.0
                        && g.pos.y <= bottom + 20.0
                    {
                        paint::jack_activity(c, theme, g.pos, g.end.kind, step);
                    }
                }
            }
            for cable in self.visible_cables(doc) {
                let Some(curve) = self.cable_curve(&cable) else {
                    continue;
                };
                let bb = vello::kurbo::Shape::bounding_box(&curve);
                if bb.y1 < top - 20.0 || bb.y0 > bottom + 20.0 {
                    continue;
                }
                let kind = self.sockets.get(&cable.from).map(|g| g.end.kind);
                let color = kind.map_or(theme.cable_audio, |k| {
                    theme.cable_role_color(cables::role_of(&cable, k))
                });
                let look = if self.hover_cable.as_ref() == Some(&cable) {
                    CableLook::Hovered
                } else {
                    CableLook::Normal
                };
                paint::cable(c, theme, curve, color, look, true);
                if self.early_cable(&cable).is_some() {
                    paint::early_cable_dot(c, theme, curve);
                }
                let step = self.cv_activity_step(&cable);
                if step > 0 {
                    paint::cable_activity(c, curve, color, step);
                }
            }
            // A dot on both jacks of a cable the display mode hides, in its role colour.
            if matches!(
                self.cable_visibility,
                CableVisibility::HoverOnly
                    | CableVisibility::SelectedOnly
                    | CableVisibility::HideAutoRouted
            ) {
                for cable in self.cables_in_scope(doc) {
                    let (Some(a), Some(b)) =
                        (self.sockets.get(&cable.from), self.sockets.get(&cable.to))
                    else {
                        continue;
                    };
                    if (!self.show_links && self.links.contains(cable))
                        || self.is_detached(cable)
                        || self.mode_shows(cable)
                    {
                        continue;
                    }
                    let color = theme.cable_role_color(cables::role_of(cable, a.end.kind));
                    for g in [a, b] {
                        if g.visible && g.pos.y >= top - 20.0 && g.pos.y <= bottom + 20.0 {
                            c.fill_with(Circle::new(g.pos, 3.5), color.with_alpha(0.85));
                        }
                    }
                }
            }
            if let Some(hc) = &self.hover_cable {
                for end in [&hc.from, &hc.to] {
                    if let Some(g) = self.sockets.get(end) {
                        paint::socket_ring(c, theme, g.pos, Ring::Highlight);
                    }
                }
            }
            if let Drag::Cable { anchor, pos, .. } = &self.drag {
                let start = self.sockets.get(&anchor.at).map_or(*pos, |g| g.pos);
                let end = self.drop_target().map_or(*pos, |g| g.pos);
                let curve = cables::cable_curve(start, end);
                paint::cable(
                    c,
                    theme,
                    curve,
                    theme.cable_color(anchor.kind),
                    CableLook::Dragging,
                    true,
                );
            }
        }
        self.paint_sc_menu(c);
        self.paint_ref_menu(c);
        self.paint_tonal_menu(c);
        self.paint_choice_menu(c);
        self.paint_eq_menu(c);
        self.paint_macro_menu(c);
        self.paint_plugin_menu(c);
        self.paint_drag_feedback(c);
        self.paint_assign_drag(c);
        self.paint_handle(c);
    }
}

trait CircleExt {
    fn bounding_box_rect(&self) -> Rect;
}

impl CircleExt for Circle {
    fn bounding_box_rect(&self) -> Rect {
        vello::kurbo::Shape::bounding_box(self)
    }
}

/// The number of patterns a step sequencer view shows (a device without stored `steps` has the
/// default single pattern).
fn pattern_count(d: &RackDevice) -> usize {
    let n = match (&d.steps, &d.drums) {
        (Some(s), _) => s.patterns.len(),
        (None, Some(x)) => x.patterns.len(),
        (None, None) => 1,
    };
    n.max(1)
}

/// Velocity (7-bit) of the audition when a drum pad is clicked: fixed, not read from the click
/// height.
pub const PAD_AUDITION_VELOCITY: u8 = 100;

fn audition_off(device: DeviceKey, key: u8) -> UiAction {
    UiAction::AuditionVelocity {
        device,
        key,
        velocity: PAD_AUDITION_VELOCITY,
        on: false,
    }
}

/// The short name of a file: its name without the extension.
fn file_stem(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => name.to_string(),
    }
}

/// For each pad of drum machine `key`, whether `padN_out_l` or `padN_out_r` is cabled.
/// Whether the Transform and the Dry/Wet CV inputs of a Character have a cable.
fn cv_cabled_of(key: &DeviceKey, cables: &[Cable]) -> [bool; 2] {
    let cabled = |socket: &str| {
        cables
            .iter()
            .any(|c| &c.to.device == key && c.to.socket == socket)
    };
    [cabled("transform_cv_in"), cabled("mix_cv_in")]
}

fn pad_cabled_of(key: &DeviceKey, cables: &[Cable]) -> [bool; 16] {
    let mut out = [false; 16];
    for c in cables.iter().filter(|c| &c.from.device == key) {
        let pad = c
            .from
            .socket
            .strip_prefix("pad")
            .and_then(|r| r.split_once("_out_"))
            .and_then(|(n, _)| n.parse::<usize>().ok());
        if let Some(n) = pad.filter(|n| (1..=16).contains(n)) {
            out[n - 1] = true;
        }
    }
    out
}

/// The 16 pad labels of a drum machine panel: the module name of a synthesised pad, else the
/// file name (no extension) of the first zone of the pad, `missing` if its asset is not in the
/// pool, and empty for a pad without zones.
fn drum_pad_names(d: &RackDevice, doc: &RackDoc) -> Vec<String> {
    (1..=atomik_model::PAD_COUNT)
        .map(|pad| {
            if let Some(module) = drum_module(d, pad) {
                return module.to_string();
            }
            match atomik_model::pad_zones(&d.zones, pad).next() {
                None => String::new(),
                Some(zi) => doc
                    .assets
                    .get(&d.zones[zi].asset)
                    .map_or_else(|| "missing".to_string(), |m| file_stem(&m.original_name)),
            }
        })
        .collect()
}

/// The name of the module pad `pad` (1..=16) of drum machine `d` plays, `None` for a sample pad.
fn drum_module(d: &RackDevice, pad: u8) -> Option<&'static str> {
    let v = *d.params.get(&format!("pad{pad}.module"))?;
    let i = if v.is_nan() {
        0
    } else {
        v.round().clamp(0.0, 6.0) as usize
    };
    (i > 0).then(|| autolayout::DRUM_MODULES[i])
}

/// The 16 pad names of the drum machine a drum generator's `notes_out` reaches, directly or
/// through other note players (the first such drum machine found, following the cables
/// breadth first); empty when it reaches none.
fn linked_pad_names(generator: &RackDevice, doc: &RackDoc) -> Vec<String> {
    let mut seen = vec![generator.key.clone()];
    let mut frontier = vec![generator.key.clone()];
    for _ in 0..8 {
        let mut next = Vec::new();
        for from in &frontier {
            for c in doc
                .cables
                .iter()
                .filter(|c| &c.from.device == from && c.from.socket == "notes_out")
            {
                let to = &c.to.device;
                if seen.contains(to) {
                    continue;
                }
                seen.push(to.clone());
                let Some(t) = doc.device(to) else {
                    continue;
                };
                if t.type_id == autolayout::DRUM_TYPE {
                    return drum_pad_names(t, doc);
                }
                if crate::browser::is_player(&t.type_id) {
                    next.push(to.clone());
                }
            }
        }
        if next.is_empty() {
            break;
        }
        frontier = next;
    }
    Vec::new()
}
