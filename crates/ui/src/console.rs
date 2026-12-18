//! The console view: channel strips side by side, then the output bus strips (the same strip,
//! drawn by the same code), the master section on the right, a toolbar on top. It shares the lower pane with the arrangement.
//!
//! Hosting follows [`crate::ArrangementView`]: `new`, `set_bounds`, `set_scale`, `sync`,
//! `handle` → [`UiAction`]s, `paint`, `needs_repaint`, `set_focused`, `is_dragging`. The app
//! also feeds, once per frame:
//! - [`ConsoleView::set_meters`] with the engine meter readings (linear amplitude), then
//!   [`ConsoleView::set_frame_time`] with a monotonic time in seconds; ballistics are computed
//!   here ([`crate::console_meter`]). There is no time source in the view.
//! - [`ConsoleView::set_latency_readouts`] (per channel, in frames) and
//!   [`ConsoleView::set_pdc_warning`] when the routing plan changes.
//!
//! Actions: control edits are `Command::SetParam` (drags carry one merge id per gesture,
//! starting at 3·2⁴⁰, and end with [`UiAction::EndMerge`]); console edits are
//! `Command::Console(..)`; [`UiAction::ToggleConsole`] / [`UiAction::MaximiseConsole`] come
//! from the toolbar and from F5 / Shift+F5 ([`console_shortcut`]).
//!
//! Interactions: drag knobs vertically, send bars and faders along their travel (Shift =
//! fine), double-click resets to the default, wheel steps; click a section header to fold
//! that section on every strip; drag a strip's name plate to reorder; click an FX
//! return's name to pick its effect; click an INSERTS slot to select its effect in the rack, its
//! x to remove it, the first empty slot to add one (`ConsoleCommand::SetInsert`); middle-drag or
//! wheel scrolls (Shift+wheel or wheel over the faders scrolls sideways). A chain holds up to
//! [`INSERT_SLOTS`] effects and the section draws four rows: with more, the wheel over the rows
//! scrolls them and a thin bar at the right edge shows where they are.
//! A channel plate has RACK and SEQ buttons (select the channel's device in the rack, and go to
//! its track: [`UiAction::Select`] then `rack.go_to_track`) and, when the channel's device has a
//! song track, a colour band along its top that asks for the track's colour
//! ([`UiAction::PickColor`]). Dragging a channel plate with the copy role held asks for copies of
//! the channel ([`UiAction::CopyStrips`]) instead of moving it.
//!
//! Output buses: every strip has an output selector above its name plate (a menu of the master,
//! the buses that would not loop, the Audio I/O pairs with the unusable ones greyed, and "New
//! bus..."; `ConsoleCommand::SetOutput` / `RouteToNewBus`). Any name plate is edited by
//! double-click (a bus: `RenameBus`; a channel: `Command::Rename` of the device it shows;
//! [`ConsoleView::is_text_owner`] while editing; Enter commits, Esc or an empty name cancels);
//! a bus plate has a right-click menu (Rename, Delete bus) and is reordered by drag among the
//! buses (`ReorderBus`). A click on a plate selects the strip (Ctrl/Cmd toggles, Shift
//! extends); see [`ConsoleView::selected_strips`]. Left and Right move the selection to the
//! adjacent strip (Shift extends the range), Select All takes every strip and Delete removes the
//! selected ones. **Ganged edits**: a fader, a send level, a mute, a solo or a send switch of a
//! selected strip moves on every selected strip as one `Batch` ([`crate::console_gang`]): levels
//! by the same dB, switches to the state clicked, one undo step per drag. A right-click on a plate
//! also offers the strip clipboard (cut, copy, paste and duplicate) and the channel settings
//! commands (copy, paste, reset, clear inserts).
//! **Link faders** ([`ConsoleView::set_link_faders`]): while on, a fader or a send level of a
//! strip that is in a VCA group and is not part of a multiple selection moves the levels of
//! every member of its group by the same dB, selected or not; with it off a group's faders move
//! alone (the group's own fader offsets them all). The mode is a view setting, not saved in the
//! project.
//!
//! Keys: the arrows, Page Up / Down, Home and End are the `mixer.*` registry commands
//! ([`ConsoleView::command`]); `handle` reads only Escape and F5 itself. While a strip or bus
//! name is typed (double-click, or [`ConsoleView::begin_rename`]) the view is the one text owner
//! ([`ConsoleView::is_text_owner`]): one buffer, Enter commits, Esc cancels, a chord is not typed.
//!
//! VCA groups: after the buses come the VCA strips (one slot each, [`crate::console_vca`]): a tall
//! fader strip in the group's colour with the name, the member count, M and S (the group's mute
//! and solo, `SetVcaMute` / `SetVcaSolo`) and the offset fader (`SetVcaLevel`, drags carry a merge
//! id like a fader; a double-click resets to 0 dB; the wheel steps). A click on the plate selects
//! the members, a double-click renames (`RenameVca`), a right-click opens Rename, Colour, Select
//! members and Delete. A member's name plate shows the group's colour as a chip, its fader keeps
//! its own position with a marker at the level it plays at, and its readout shows that level.
//! Dragging a name plate onto a VCA strip assigns the strip (the selection, when the strip is in
//! it) to the group; a right-click on a channel or bus plate offers New VCA, Add to VCA and Remove
//! from VCA (`CreateVca`, `AssignToVca`).
//!
//! Groups of groups: a group inside another (`VcaGroup::parent`) is shown right after the group above
//! it, set in by a bar for each level, and a group with others inside it has a fold arrow
//! ([`VcaPart::Fold`], view state: `ConsoleView::toggle_vca_fold`) that hides the strips of the groups
//! inside it. The plate menu has Put in group and Take out of group (`SetVcaParent`).
//!
//! Snapshots: under the toolbar a slim bar ([`crate::console_snapshots`], [`SNAPSHOT_BAR_H`]) holds
//! a chip per mixer snapshot, a `+` that stores the mix (`StoreSnapshot`, named `A`, `B`, `1`, ...),
//! the A/B compare toggle (`Compare`, with an END button while it is on) and a status text. A click
//! on a chip recalls it (`RecallSnapshot`), a double-click edits its name in place (`RenameSnapshot`;
//! the console is the text owner), a right-click opens Recall (all, or levels, mutes and solos,
//! sends, insert bypass only), Compare with this, Update from current mix, Rename, Move and Delete.
//! The chip of the current snapshot is lit and carries a dot once the mix has moved
//! ([`ConsoleView::set_snapshot_hint`] gives the one last recalled).
//!
//! Solo display: with any channel soloed, every other channel is drawn as silenced (hollow
//! mute button, dimmed name), derived from the document's `solo` params. A soloed channel's
//! mute button is disabled (dimmed, ignores clicks). `internal.*` params are never shown.

mod help;

use crate::action::UiAction;
use crate::big_meter::MeterMode;
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::color_picker::ColorTarget;
use crate::console_gang as gang;
use crate::console_layout::{
    self as cl, CtrlKind, Folds, MASTER_W, MasterLayout, PlacedCtrl, STRIP_GAP, STRIP_W, SectionId,
    StripLayout,
};
use crate::console_meter::{ChannelMeters, GR_MAX_DB, MeterBallistics, meter_norm};
use crate::console_snapshots::{self as cs, CompareView, SnapView};
use crate::console_vca::{self as cv, VCA_LEVEL, VcaPart, VcaView};
use crate::display_list::DisplayList;
use crate::event::{Key, Modifiers, PointerButton, UiEvent};
use crate::keymap::{CommandOutcome, GestureClass, Role, Roles};
use crate::meter_panels::MeterKind;
use crate::paint::{self, fit_label};
use crate::pick_list::PickList;
use crate::seq_paint::{self as sp, SeqTheme};
use crate::text_field::{FieldColors, TextField};
use crate::theme::{Theme, mix};
use crate::widget::{self, ValueDrag};
use atomik_core::{ParamDescriptor, Taper, Unit};
use atomik_device_sdk::{DeviceDescriptor, DeviceKind, Registry};
use atomik_model::console::{
    MAX_BUS_NAME_CHARS, MAX_SNAPSHOT_NOTE_CHARS, OutputAvail, output_options,
};
use atomik_model::{
    Command, ConsoleCommand, DeviceKey, FX_SLOTS, INSERT_SLOTS, INTERFACE_KEY, InsertEffect,
    OutputDest, RackDevice, RackDoc, SnapshotScope, bypass_inserts_commands, insert_bypass_states,
    insert_chain, inserts_bypassed, output_dest,
};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Vec2};
use vello::peniko::Color;

/// Toolbar height.
pub const TOOLBAR_H: f64 = 28.0;
/// Height of the snapshot bar under the toolbar.
pub const SNAPSHOT_BAR_H: f64 = cs::BAR_H;
/// Height of the label under a knob, which the wheel treats as background (see `knob_cell`).
const KNOB_LABEL_H: f64 = 12.0;

/// A scrollbar of the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scrollbar {
    /// Under the strips: scrolls sideways.
    Horizontal,
    /// Beside the upper sections of the strips or of the master.
    Vertical,
}

/// Horizontal scrollbar height (below the strips).
pub const SCROLLBAR_H: f64 = 8.0;
/// Pixels of drag for the full range of a send bar.
pub const SLIDER_PIXELS_PER_RANGE: f64 = 120.0;
const MERGE_BASE: u64 = 3 << 40;
const CACHE_BASE: u64 = 1 << 48;
const MOVE_THRESHOLD: f64 = 4.0;
const SCROLL_STEP: f64 = 48.0;
const MENU_ROW: f64 = 20.0;
const MENU_W: f64 = 200.0;
const OUTPUT_MENU_W: f64 = 300.0;
/// Width of the snapshot chip menu: its longest rows ("Recall mutes and solos only (no change)")
/// must fit whole, the disabled ones included.
const SNAPSHOT_MENU_W: f64 = 270.0;
const MENU_ROWS: usize = 18;
const LEFT_PAD: f64 = 4.0;
const MASTER_GAP: f64 = 8.0;
/// Fader position of unity gain for position-type faders (cubic taper).
pub const FADER_UNITY_POS: f32 = 0.75;

/// A console button (toolbar or master section).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleButton {
    /// Fold every section, or unfold them all when everything is folded.
    FoldAll,
    /// Open the "add channel" menu (instruments without a channel).
    AddChannel,
    /// Delay compensation on/off.
    Compensation,
    /// Switch the pane back to the arrangement ([`UiAction::ToggleConsole`]).
    Arrange,
    /// Maximise / restore the console ([`UiAction::MaximiseConsole`]).
    Maximise,
    /// Master: clear every solo.
    ClearSolos,
    /// Master: clear every mute.
    ClearMutes,
    /// Master: fold the live output to mono (the translation lens's mono switch).
    Mono,
    /// Snapshot bar: store the mix as a new snapshot (the `+` button).
    StoreSnapshot,
    /// Snapshot bar: the A/B compare toggle.
    Compare,
    /// Snapshot bar: end the compare and keep the live mix (only while comparing).
    EndCompare,
}

const TOOLBAR: [(ConsoleButton, f64); 5] = [
    (ConsoleButton::FoldAll, 86.0),
    (ConsoleButton::AddChannel, 86.0),
    (ConsoleButton::Compensation, 62.0),
    (ConsoleButton::Arrange, 72.0),
    (ConsoleButton::Maximise, 44.0),
];

/// The console shortcuts for an app that routes them globally: F5 toggles the console and
/// the arrangement, Shift+F5 maximises / restores the console.
pub fn console_shortcut(key: &Key, modifiers: Modifiers) -> Option<UiAction> {
    if modifiers.command() || modifiers.alt || *key != Key::F(5) {
        return None;
    }
    Some(if modifiers.shift {
        UiAction::MaximiseConsole
    } else {
        UiAction::ToggleConsole
    })
}

/// The gain a fader value means, in dB, read from its descriptor:
/// - `Unit::Db`: the plain value (−∞ at the bottom of a `Taper::Decibel` range);
/// - a 0..1 position (`Unit::None` / `Unit::Percent`, linear): the cubic amplitude taper,
///   gain = (pos / 0.75)³, so unity sits at ¾ of the travel and the top is +7.5 dB;
/// - anything else: `None` (the value is shown with its own unit).
pub fn fader_db(p: &ParamDescriptor, plain: f32) -> Option<f32> {
    let v = p.clamp(plain);
    match p.unit {
        Unit::Db => Some(if matches!(p.taper, Taper::Decibel) && v <= p.min {
            f32::NEG_INFINITY
        } else {
            v
        }),
        Unit::None | Unit::Percent
            if matches!(p.taper, Taper::Linear)
                && p.min.abs() < 1e-6
                && (p.max - 1.0).abs() < 1e-6 =>
        {
            Some(if v <= 0.0 {
                f32::NEG_INFINITY
            } else {
                60.0 * (v / FADER_UNITY_POS).log10()
            })
        }
        _ => None,
    }
}

/// The normalized fader position showing `db` (for scale marks), found by bisection on
/// [`fader_db`]; `None` when the fader has no dB meaning or `db` is out of its range.
pub fn fader_norm_at_db(p: &ParamDescriptor, db: f32) -> Option<f64> {
    let at = |n: f64| fader_db(p, p.from_normalized(n as f32));
    let (lo_db, hi_db) = (at(0.0)?, at(1.0)?);
    if db < lo_db || db > hi_db {
        return None;
    }
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if at(mid)? < db {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some((lo + hi) / 2.0)
}

/// The fader readout text ("-3.2 dB", "-inf dB", or the value with its unit).
pub fn fader_text(p: &ParamDescriptor, plain: f32) -> String {
    match fader_db(p, plain) {
        Some(db) if db == f32::NEG_INFINITY => "-inf dB".into(),
        Some(db) if db > 0.05 => format!("+{db:.1} dB"),
        Some(db) => format!("{:.1} dB", db + 0.0),
        None => widget::format_value(p, plain),
    }
}

/// A level in dB as the fader readout writes it.
fn db_text(db: f32) -> String {
    if db == f32::NEG_INFINITY {
        "-inf dB".into()
    } else if db > 0.05 {
        format!("+{db:.1} dB")
    } else {
        format!("{:.1} dB", db + 0.0)
    }
}

/// Whether `device` is part of the console (a channel strip, a bus strip or the master): referenced by the
/// document's console section, or of a console device type. Unknown types count only when
/// referenced; known types must be [`DeviceKind::Mixer`].
pub fn is_console_device(doc: &RackDoc, registry: &Registry, device: &RackDevice) -> bool {
    let referenced = doc.console.master.as_ref() == Some(&device.key)
        || doc.console.channels.iter().any(|c| c.channel == device.key)
        || doc.console.bus_index(&device.key).is_some();
    let typed = device.type_id == cl::CHANNEL_TYPE
        || device.type_id == cl::MASTER_TYPE
        || device.type_id == cl::BUS_TYPE;
    match registry.get(&device.type_id) {
        Some(f) => f.descriptor.kind == DeviceKind::Mixer && (referenced || typed),
        None => referenced,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Strip(usize),
    Master,
}

#[derive(Debug, Clone, PartialEq)]
enum Hit {
    Button(ConsoleButton),
    Header(SectionId),
    Ctrl(Target, usize),
    Name(usize),
    /// A strip's colour plate (the band along the top of its name plate): picks the colour of
    /// its track.
    Plate(usize),
    /// A strip's RACK or SEQ jump button.
    Jump(usize, Jump),
    /// A strip's meter button (top right of its name plate): opens its spectrum panel.
    Meter(usize),
    /// The master's meter button.
    MasterMeter,
    /// A strip's lock icon (top right of its name plate, left of the meter button).
    Lock(usize),
    /// The master's lock icon.
    MasterLock,
    /// A strip's output selector.
    OutputSel(usize),
    /// A part of VCA strip `i`.
    Vca(usize, VcaPart),
    /// Snapshot chip `i` (index into the snapshot list).
    Snap(usize),
    /// The arrow of the snapshot bar that scrolls the chips left (true) or right.
    SnapArrow(bool),
    Picker(usize),
    /// An insert chain slot (name or "+ add").
    Insert(Target, usize),
    /// The remove (x) part of a filled insert slot.
    InsertRemove(Target, usize),
    /// A peak readout of the master's OUTPUT section: a click resets the peaks.
    PeakReset,
    /// The master's name plate: a click selects the master.
    MasterName,
    /// The bypass (B) part of a filled insert slot whose effect has a bypass.
    InsertBypass(Target, usize),
    /// The EDIT (E) part of a filled insert slot: shows the effect in the rack.
    InsertEdit(Target, usize),
    Menu(usize),
    MenuArea,
    Empty,
}

/// Where a strip's jump button goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Jump {
    /// To the strip's device in the rack.
    Rack,
    /// To the strip's track in the arrangement.
    Seq,
}

/// The name plate of a strip as it is drawn: the plate rect inside the strip's name area.
fn plate_rect(name: Rect) -> Rect {
    name.inset((-2.0, -2.0))
}

/// The size of the text of the small buttons of a name plate (FFT, RACK, SEQ). It was 5.2, too small
/// to read; the buttons are tall enough for this.
const BUTTON_TEXT: f32 = 7.0;

/// The RACK and SEQ jump buttons along the bottom of a name plate, between the caption and the
/// lamp.
fn jump_rects(name: Rect) -> [(Jump, Rect); 2] {
    let r = plate_rect(name);
    let (y0, y1) = (r.y1 - 11.0, r.y1 - 3.0);
    let seq = Rect::new(r.x1 - 31.0, y0, r.x1 - 14.0, y1);
    let rack = Rect::new(seq.x0 - 22.0, y0, seq.x0 - 2.0, y1);
    [(Jump::Rack, rack), (Jump::Seq, seq)]
}

/// The meter button in the top right corner of a name plate: a small FFT button that opens the
/// spectrum panel of the strip. The strip name keeps the rest of the plate's width.
fn meter_rect(name: Rect) -> Rect {
    let r = plate_rect(name);
    Rect::new(r.x1 - 21.0, r.y0 + 6.0, r.x1 - 4.0, r.y0 + 16.0)
}

/// The lock icon of a name plate: left of the meter button, in the top right corner.
fn lock_rect(name: Rect) -> Rect {
    let r = plate_rect(name);
    Rect::new(r.x1 - 35.0, r.y0 + 5.0, r.x1 - 24.0, r.y0 + 17.0)
}

/// The colour plate hotspot: the top band of a name plate (a little deeper than it is drawn).
fn colour_rect(name: Rect) -> Rect {
    let r = plate_rect(name);
    Rect::new(r.x0, r.y0, r.x1, r.y0 + 6.0)
}

#[derive(Debug, Clone, PartialEq)]
enum MenuItem {
    /// "Empty Mix Channel" of the add-channel picker: a channel with no source.
    EmptyChannel,
    Source(DeviceKey),
    Effect(Option<DeviceKey>),
    /// A new effect device of this type (insert menu).
    NewEffect(String),
    /// One entry of a long choice param (the control-room source): its value.
    Choice(f32),
    /// A destination of the menu's strip (output selector).
    Output(OutputDest),
    /// "New bus...": a new bus named after the menu's `new_bus_name`, the strip routed to it.
    NewBus,
    /// Edit this bus's name in place.
    RenameBus(DeviceKey),
    /// Delete this bus.
    DeleteBus(DeviceKey),
    /// Open the meter panel of this kind on the strip (the meter button's menu).
    Meter(DeviceKey, MeterKind),
    /// Put the menu's strips in this VCA group, or (`None`) take them out of any.
    AssignVca(Option<u32>),
    /// "New VCA...": a group named after the menu's `new_vca_name` over the menu's strips.
    NewVca,
    /// Edit this group's name in place.
    RenameVca(u32),
    /// Delete this group.
    DeleteVca(u32),
    /// Put this group inside the other group (`Some`), or take it out to the top (`None`).
    VcaParent(u32, Option<u32>),
    /// Give this group a colour (`None` clears it).
    VcaColor(u32, Option<[u8; 3]>),
    /// Select the members of this group in the console.
    SelectVca(u32),
    /// Stop this group following its track folder (the members stay).
    Unfollow(u32),
    /// Add (`true`) or remove (`false`) the automation lane of this group's level, mute or solo.
    VcaLane(u32, atomik_model::VcaLaneKind, bool),
    /// Play this group into a new bus (the shell names it), or (`false`) stop playing it into its
    /// bus.
    VcaRoute(u32, bool),
    /// Run this registry command (it acts on the selected strips).
    Run(&'static str),
    /// Recall this snapshot, all of it or only the categories of the scope.
    SnapRecall(u32, SnapshotScope),
    /// Compare the mix with this snapshot.
    SnapCompare(u32),
    /// Overwrite this snapshot with the mix as it is now.
    SnapUpdate(u32),
    /// Edit this snapshot name in place.
    SnapRename(u32),
    /// Move this snapshot to a position in the list.
    SnapMove(u32, usize),
    /// Delete this snapshot.
    SnapDelete(u32),
    /// Morph the mix from the current snapshot to this one.
    SnapMorph(u32),
    /// Edit the note of this snapshot in place.
    SnapNote(u32),
    /// Hold all the params of the effect devices in this snapshot (true) or only their bypass.
    SnapEffects(u32, bool),
    /// Set the chip colour of this snapshot.
    SnapColor(u32, Option<[u8; 3]>),
    /// Make this snapshot recall at the marker of this name, or (`None`) at none.
    SnapMarker(u32, Option<String>),
    /// Compare this strip alone with this snapshot, or flip that compare.
    StripCompare(u32, DeviceKey),
    /// Add the snapshot lane to the master's automation track (true), or remove it.
    SnapLane(bool),
    Disabled,
}

#[derive(Debug, Clone)]
struct Menu {
    items: Vec<(String, MenuItem)>,
    slot: Option<usize>,
    /// The insert chain slot this menu fills: (channel or master, slot).
    insert: Option<(DeviceKey, usize)>,
    /// The device and param a pick list of a long choice sets.
    choice: Option<(DeviceKey, &'static str)>,
    /// The strip an output selector menu belongs to.
    strip: Option<DeviceKey>,
    /// The name "New bus..." gives the bus.
    new_bus_name: String,
    /// The strips a VCA entry acts on (the selection when the clicked strip is in it).
    targets: Vec<DeviceKey>,
    /// The name "New VCA..." gives the group.
    new_vca_name: String,
    /// The item that is the strip's current destination (marked with a dot).
    current: Option<usize>,
    /// A colour swatch per row (the buses of an output selector menu), by row.
    colors: Vec<Option<Color>>,
    /// Rows drawn greyed though they can be chosen (an Audio I/O pair with one channel the
    /// project switched off), by row.
    muted: Vec<bool>,
    /// Why a greyed row cannot be chosen, shown as its tooltip, by row.
    reasons: Vec<Option<String>>,
    /// The panel, its scrolling and the hover row (rows are list indices).
    list: PickList,
}

impl Menu {
    /// A plain pick list.
    fn plain(items: Vec<(String, MenuItem)>, origin: Point) -> Self {
        let list = PickList::new(origin, MENU_W, MENU_ROWS, items.len(), 0);
        Self {
            items,
            slot: None,
            insert: None,
            choice: None,
            strip: None,
            new_bus_name: String::new(),
            targets: Vec::new(),
            new_vca_name: String::new(),
            current: None,
            colors: Vec::new(),
            muted: Vec::new(),
            reasons: Vec::new(),
            list,
        }
    }
    /// The item of list row `i`.
    fn item(&self, i: usize) -> Option<&(String, MenuItem)> {
        self.list
            .visible()
            .contains(&i)
            .then(|| self.items.get(i))?
    }
    fn rect(&self) -> Rect {
        self.list.rect()
    }
    fn row_rect(&self, i: usize) -> Option<Rect> {
        self.list.row_rect(i)
    }
    fn row_at(&self, p: Point) -> Option<usize> {
        self.list.row_at(p)
    }
}

/// A strip that follows a ganged drag: the value its control had when the drag began.
#[derive(Debug, Clone)]
struct GangMember {
    key: DeviceKey,
    p: &'static ParamDescriptor,
    start: f32,
}

#[derive(Debug, Clone)]
enum Drag {
    None,
    Value {
        target: Target,
        ctrl: usize,
        drag: ValueDrag,
        merge: u64,
        last: Point,
        start: f32,
        value: f32,
        /// The selected strips the drag moves along (empty for a drag of one strip).
        gang: Vec<GangMember>,
    },
    Move {
        strip: usize,
        start_x: f64,
        x: f64,
    },
    Pan {
        last: Point,
    },
    /// A filled insert row pressed: a click selects its effect, a drag reorders the chain.
    Insert {
        target: Target,
        slot: usize,
        start_y: f64,
        y: f64,
    },
    /// The fader of VCA strip `index`.
    VcaFader {
        index: usize,
        drag: ValueDrag,
        merge: u64,
        last: Point,
        value: f32,
    },
}

/// What a strip's cached lists depend on (besides the layout generation).
#[derive(Debug, Clone, PartialEq)]
struct Sig {
    device: Option<RackDevice>,
    name: String,
    accent: Color,
    latency: Option<u32>,
    silenced: bool,
    extra: Vec<String>,
    generation: u64,
}

#[derive(Debug)]
struct StripView {
    key: DeviceKey,
    device: Option<RackDevice>,
    desc: Option<&'static DeviceDescriptor>,
    name: String,
    /// The device whose name `name` is (what a strip rename renames).
    name_device: DeviceKey,
    accent: Color,
    latency: Option<u32>,
    silenced: bool,
    /// The insert chain (effect device, display name), in signal order.
    inserts: Vec<(DeviceKey, String)>,
    /// Per slot of the chain: whether its effect is bypassed, `None` when it has no bypass.
    insert_bypass: Vec<Option<bool>>,
    /// The state of the strip's bypass-all switch (see `atomik_model::inserts_bypassed`).
    bypass_all: Option<bool>,
    /// The device that feeds a channel strip (the jump buttons go to it).
    source: Option<DeviceKey>,
    /// The channel's source has a song track (its colour plate can pick the track's colour).
    has_track: bool,
    /// The first chain slot the INSERTS section shows (a chain longer than its rows scrolls).
    insert_scroll: usize,
    /// A meter panel of this strip is open (its meter button is lit).
    meter_open: bool,
    /// The strip is locked (see `atomik_model::console_lock`): its controls are dimmed and idle.
    locked: bool,
    /// The name plate caption ("CH 1", "BUS 1").
    caption: String,
    /// Where the output goes, as the selector reads it.
    output: String,
    /// The colour of the bus the output goes to (the selector's swatch).
    output_color: Option<Color>,
    /// The output goes to an Audio I/O pair with a channel the project switched off (the
    /// selector is greyed).
    output_off: bool,
    /// Selected in the console (outlined name plate).
    selected: bool,
    /// The VCA group the strip is in: its colour and offset in dB.
    vca: Option<(Color, f32)>,
    /// The id of that group.
    vca_id: Option<u32>,
    /// The params a macro bank drives, with the macro (0-based): drawn locked with a tag.
    driven: Vec<(String, u8)>,
    /// The params with an automation lane (their controls carry the automation mark).
    automated: Vec<String>,
    cache_id: u64,
    revision: u64,
    sig: Option<Sig>,
    lists: [Option<DisplayList>; 2],
}

/// The params of `device` that have an automation lane (the keys, in order).
fn automated_of(
    automated: &std::collections::BTreeSet<(DeviceKey, String)>,
    device: &DeviceKey,
) -> Vec<String> {
    automated
        .range((device.clone(), String::new())..)
        .take_while(|(d, _)| d == device)
        .map(|(_, p)| p.clone())
        .collect()
}

impl StripView {
    fn new(key: DeviceKey, cache_id: u64) -> Self {
        Self {
            name_device: key.clone(),
            key,
            device: None,
            desc: None,
            name: String::new(),
            accent: Color::WHITE,
            output_color: None,
            output_off: false,
            latency: None,
            silenced: false,
            inserts: Vec::new(),
            insert_bypass: Vec::new(),
            bypass_all: None,
            insert_scroll: 0,
            source: None,
            has_track: false,
            meter_open: false,
            locked: false,
            caption: String::new(),
            output: String::new(),
            selected: false,
            vca: None,
            vca_id: None,
            driven: Vec::new(),
            automated: Vec::new(),
            cache_id,
            revision: 0,
            sig: None,
            lists: [None, None],
        }
    }

    fn value(&self, p: &ParamDescriptor) -> f32 {
        self.device
            .as_ref()
            .map_or(p.clamp(p.default), |d| widget::current_value(d, p))
    }

    /// The value a control shows: the bypass-all switch reads the state of the chain (every
    /// effect bypassed) when there is one, any other control its param.
    fn shown_value(&self, param: &str, p: &ParamDescriptor) -> f32 {
        match (param, self.bypass_all) {
            ("insert.bypass", Some(on)) => {
                if on {
                    p.max
                } else {
                    p.min
                }
            }
            _ => self.value(p),
        }
    }

    fn on(&self, key: &str) -> bool {
        self.desc
            .and_then(|d| d.param_by_key(key))
            .is_some_and(|p| self.value(p) >= (p.min + p.max) / 2.0)
    }

    fn update(&mut self, sig: Sig) {
        if self.sig.as_ref() != Some(&sig) {
            self.sig = Some(sig);
            self.revision += 1;
        }
    }
}

/// The insert chain of `device` with display names.
fn chain_names(doc: &RackDoc, registry: &Registry, device: &DeviceKey) -> Vec<(DeviceKey, String)> {
    insert_chain(doc, registry, device)
        .into_iter()
        .map(|k| {
            let name = doc
                .device(&k)
                .map_or_else(|| k.0.clone(), |d| d.name.clone());
            (k, name)
        })
        .collect()
}

/// The bypass state of each effect of a chain and of the whole chain, for a strip's view.
fn bypass_view(
    doc: &RackDoc,
    registry: &Registry,
    device: &DeviceKey,
    chain: &[(DeviceKey, String)],
) -> (Vec<Option<bool>>, Option<bool>) {
    let states = insert_bypass_states(doc, registry, device);
    let per_slot = chain
        .iter()
        .map(|(k, _)| states.iter().find(|(s, _)| s == k).map(|(_, on)| *on))
        .collect();
    (per_slot, inserts_bypassed(doc, registry, device))
}

/// Width of the remove (x) hotspot at the right end of a filled insert slot.
const INSERT_X_W: f64 = 14.0;

fn insert_x_rect(r: Rect) -> Rect {
    Rect::new(r.x1 - INSERT_X_W, r.y0, r.x1, r.y1)
}

/// Width of the bypass (B) hotspot left of the remove (x) of a slot.
const INSERT_B_W: f64 = 12.0;

fn insert_b_rect(r: Rect) -> Rect {
    Rect::new(
        r.x1 - INSERT_X_W - INSERT_B_W,
        r.y0,
        r.x1 - INSERT_X_W,
        r.y1,
    )
}

/// Width of the EDIT (E) hotspot left of the bypass (B) of a slot.
const INSERT_E_W: f64 = 12.0;

/// The EDIT hotspot of a filled slot: left of the B when the effect has a bypass, else right
/// of the name against the x.
fn insert_e_rect(r: Rect, has_bypass: bool) -> Rect {
    let right = INSERT_X_W + if has_bypass { INSERT_B_W } else { 0.0 };
    Rect::new(r.x1 - right - INSERT_E_W, r.y0, r.x1 - right, r.y1)
}

/// The insert slot hit by `p` (in the section's coordinates): a filled slot or the first
/// empty one ("+ add"); later empty slots are inert.
fn insert_hit(
    slots: &[Rect],
    bypass: &[Option<bool>],
    used: usize,
    first: usize,
    p: Point,
    target: Target,
) -> Option<Hit> {
    let row = slots.iter().position(|r| r.contains(p))?;
    let slot = first + row;
    if slot > used {
        return None;
    }
    let has_bypass = bypass.get(slot).is_some_and(Option::is_some);
    Some(if slot < used && insert_x_rect(slots[row]).contains(p) {
        Hit::InsertRemove(target, slot)
    } else if slot < used && has_bypass && insert_b_rect(slots[row]).contains(p) {
        Hit::InsertBypass(target, slot)
    } else if slot < used && insert_e_rect(slots[row], has_bypass).contains(p) {
        Hit::InsertEdit(target, slot)
    } else {
        Hit::Insert(target, slot)
    })
}

/// The rows an insert chain of `used` effects fills: its effects and, while it has room, the
/// "+ add" row.
fn chain_rows(used: usize) -> usize {
    (used + 1).min(INSERT_SLOTS)
}

/// The first slot shown after the chain changed from `was` to `now` effects: kept, brought back
/// into range, and moved to the end when the chain grew past its rows (the new "+ add" row
/// shows).
fn next_insert_scroll(scroll: usize, was: usize, now: usize) -> usize {
    if now > was && was >= cl::INSERT_ROWS - 1 {
        insert_scroll_max(now)
    } else {
        scroll.min(insert_scroll_max(now))
    }
}

/// The most the chain can scroll: the first slot shown when its last row is the bottom one.
fn insert_scroll_max(used: usize) -> usize {
    chain_rows(used).saturating_sub(cl::INSERT_ROWS)
}

fn chain_sig(chain: &[(DeviceKey, String)]) -> Vec<String> {
    chain.iter().map(|(k, n)| format!("{k}={n}")).collect()
}

/// The name of Audio I/O pair `n` (1-based: 1 is outputs 1+2).
fn pair_name(n: u16) -> String {
    format!("Audio I/O {}+{}", 2 * n - 1, 2 * n)
}

/// How much of Audio I/O pair `n` (outputs `2n-1` and `2n`) the project switched off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PairOff {
    /// Both outputs are on.
    None,
    /// One of the two is off.
    One,
    /// Both are off.
    Both,
}

/// The switched-off state of Audio I/O pair `n`.
fn pair_off(doc: &RackDoc, n: u16) -> PairOff {
    let off = |o: u16| doc.channels_off.output_off(o);
    match (off(2 * n - 1), off(2 * n)) {
        (true, true) => PairOff::Both,
        (false, false) => PairOff::None,
        _ => PairOff::One,
    }
}

/// What a strip's output selector reads.
fn output_label(doc: &RackDoc, strip: &DeviceKey) -> String {
    match output_dest(doc, strip) {
        OutputDest::Master => "Master".into(),
        OutputDest::Bus(b) => format!(
            "Bus {}",
            doc.console
                .buses
                .iter()
                .find(|x| x.bus == b)
                .map_or(b.0.as_str(), |x| x.name.as_str())
        ),
        OutputDest::AudioIo(n) => match pair_off(doc, n) {
            PairOff::Both => crate::i18n::tf("{pair} off", &[("pair", &pair_name(n))]),
            PairOff::One => crate::i18n::tf("{pair} half off", &[("pair", &pair_name(n))]),
            PairOff::None => pair_name(n),
        },
        OutputDest::Direct(_) => "Custom".into(),
        OutputDest::Mixed => "Mixed".into(),
        OutputDest::None => "none".into(),
    }
}

/// A strip name being edited.
#[derive(Debug, Clone)]
struct RenameState {
    /// The strip whose name plate shows the field.
    strip: DeviceKey,
    /// What the commit renames: the bus itself, or the device a channel strip shows the name of.
    target: DeviceKey,
    /// A bus (`RenameBus`) rather than a channel (`Rename` of the device).
    bus: bool,
    /// A VCA group (`RenameVca`); `strip` and `target` are then empty.
    vca: Option<u32>,
    /// A mixer snapshot (`RenameSnapshot`); `strip` and `target` are then empty.
    snapshot: Option<u32>,
    /// With `snapshot`: the text is the note (`SetSnapshotNote`) rather than the name.
    note: bool,
    field: TextField,
}

/// The console view. See the module documentation for hosting.
#[derive(Debug)]
pub struct ConsoleView {
    roles: Roles,
    st: SeqTheme,
    bounds: Rect,
    scale: f64,
    folds: Folds,
    generation: u64,
    /// The revision the host declared for the next `paint` ([`Self::set_doc_revision`]).
    doc_rev: Option<u64>,
    /// The revision `paint` last synced at; `None` once anything that a sync reads was set.
    synced_rev: Option<u64>,
    /// How many times the view read the document (a diagnostic for tests and benches).
    syncs: u64,
    scroll: Vec2,
    master_scroll: f64,
    /// The channel strips, then the bus strips (`n_channels` tells where they start).
    strips: Vec<StripView>,
    n_channels: usize,
    master: Option<StripView>,
    /// The VCA strips shown, after the buses: the groups at the top in group order, each followed by
    /// the groups inside it, none of those inside a folded group.
    vcas: Vec<VcaView>,
    /// Every group, shown or folded away, in the same order.
    vca_all: Vec<VcaView>,
    /// The groups whose inner groups are folded away (view state, not saved).
    vca_folded: BTreeSet<u32>,
    /// The snapshot chips, the compare in progress and what a recall of the current snapshot
    /// skips (see [`crate::console_snapshots`]).
    snaps: Vec<SnapView>,
    compare: Option<CompareView>,
    /// The strip a one-strip compare is about.
    compare_strip: Option<DeviceKey>,
    snap_hint: Option<u32>,
    snap_notes: Vec<String>,
    /// The first chip of the snapshot bar that is shown, and the snapshot last scrolled into
    /// view.
    snap_first: usize,
    snap_revealed: Option<u32>,
    return_names: Vec<String>,
    layouts: Vec<(&'static str, StripLayout)>,
    master_layout: Option<MasterLayout>,
    layout_height: f64,
    cache_ids: BTreeMap<DeviceKey, u64>,
    next_cache: u64,
    meters: BTreeMap<DeviceKey, MeterBallistics>,
    /// The CPU total of each channel's track in percent of the audio time (the figure on the
    /// name plate); empty = readout off.
    cpu: BTreeMap<DeviceKey, f32>,
    latencies: BTreeMap<DeviceKey, u32>,
    /// The latency of the whole mix up to the interface outputs, in frames.
    total_latency: u32,
    /// The ballistics the strip meters show.
    meter_mode: MeterMode,
    pdc_warning: bool,
    /// The live output is folded to mono (as the app last said): the MONO button is lit.
    monitor_mono: bool,
    maximised: bool,
    compensation: bool,
    sample_rate: u32,
    any_solo: bool,
    any_mute: bool,
    last_time: Option<f64>,
    menu: Option<Menu>,
    drag: Drag,
    pointer: Point,
    /// Selected strips (view state) and the last clicked one (the range anchor).
    selection: BTreeSet<DeviceKey>,
    anchor: Option<DeviceKey>,
    /// The master is the selection (alone: a click on its name plate), so its settings can be
    /// copied and pasted. Any change of the strip selection clears it.
    master_selected: bool,
    /// Link faders: a level of a strip in a VCA group moves the whole group's levels.
    link_faders: bool,
    /// The strip the arrow keys moved to last (the end of a range the Shift arrows extend).
    cursor: Option<DeviceKey>,
    /// A strip name being edited in place.
    rename: Option<RenameState>,
    /// Where the strip painted the name field being edited (its transform), for the pointer.
    field_off: Cell<(f64, f64)>,
    /// A pointer drag is selecting in the name field.
    field_drag: bool,
    /// The last rejected command, shown in the toolbar until the next click.
    notice: Option<String>,
    /// Whether the notice is news or an error.
    notice_kind: crate::paint::NoticeKind,
    focus: Option<(Target, usize)>,
    next_merge: u64,
    focused: bool,
    /// The mapped controls and the learn state (see [`crate::MidiMarks`]).
    midi: crate::MidiMarks,
    /// The values the strips show instead of the stored ones (the automation at the playhead,
    /// see [`ConsoleView::set_shown_values`]).
    shown: atomik_model::ShownValues,
    /// How far a knob or fader has to be dragged to sweep its range.
    knob_range: widget::KnobRange,
    repaint: bool,
}

/// The command ids `ConsoleView::command` handles, spelled out one by one (the command coverage
/// test in `atomik-app` checks them against the registry).
pub const COMMAND_IDS: &[&str] = &[
    "edit.delete",
    "edit.select_all",
    "mixer.extend_left",
    "mixer.extend_right",
    "mixer.scroll_end",
    "mixer.scroll_home",
    "mixer.scroll_left",
    "mixer.scroll_right",
    "mixer.select_left",
    "mixer.select_right",
    "mixer.value_down",
    "mixer.value_down_fine",
    "mixer.value_page_down",
    "mixer.value_page_down_fine",
    "mixer.value_page_up",
    "mixer.value_page_up_fine",
    "mixer.value_up",
    "mixer.value_up_fine",
];

impl ConsoleView {
    /// Sets how far a knob or fader has to be dragged to sweep its range.
    pub fn set_knob_range(&mut self, range: widget::KnobRange) {
        self.synced_rev = None;
        self.knob_range = range;
    }

    /// Switches to `theme`: the colours are derived again, every strip's recorded lists are
    /// dropped (they carry the old colours) and the view repaints.
    pub fn set_theme(&mut self, theme: Theme) {
        self.synced_rev = None;
        self.st = SeqTheme::from_theme(&theme);
        self.generation += 1;
        let generation = self.generation;
        for s in self.strips.iter_mut().chain(self.master.iter_mut()) {
            if let Some(mut sig) = s.sig.clone() {
                sig.generation = generation;
                s.update(sig);
            }
        }
        self.repaint = true;
    }

    /// An empty view; call [`Self::set_bounds`] and [`Self::sync`].
    pub fn new(theme: Theme) -> Self {
        Self {
            roles: Roles::defaults(crate::keymap::Os::host()),
            st: SeqTheme::from_theme(&theme),
            bounds: Rect::new(0.0, 0.0, 1000.0, 600.0),
            scale: 1.0,
            folds: Folds::default(),
            generation: 0,
            doc_rev: None,
            synced_rev: None,
            syncs: 0,
            scroll: Vec2::ZERO,
            master_scroll: 0.0,
            strips: Vec::new(),
            n_channels: 0,
            master: None,
            vcas: Vec::new(),
            vca_all: Vec::new(),
            vca_folded: BTreeSet::new(),
            snaps: Vec::new(),
            compare: None,
            compare_strip: None,
            snap_hint: None,
            snap_notes: Vec::new(),
            snap_first: 0,
            snap_revealed: None,
            return_names: Vec::new(),
            layouts: Vec::new(),
            master_layout: None,
            layout_height: -1.0,
            cache_ids: BTreeMap::new(),
            next_cache: 1,
            meters: BTreeMap::new(),
            cpu: BTreeMap::new(),
            latencies: BTreeMap::new(),
            total_latency: 0,
            meter_mode: MeterMode::Peak,
            pdc_warning: false,
            monitor_mono: false,
            maximised: false,
            compensation: true,
            sample_rate: 48_000,
            any_solo: false,
            any_mute: false,
            last_time: None,
            menu: None,
            drag: Drag::None,
            pointer: Point::ZERO,
            selection: BTreeSet::new(),
            anchor: None,
            master_selected: false,
            link_faders: false,
            cursor: None,
            rename: None,
            field_off: Cell::new((0.0, 0.0)),
            field_drag: false,
            notice: None,
            notice_kind: crate::paint::NoticeKind::default(),
            focus: None,
            next_merge: MERGE_BASE,
            focused: false,
            midi: crate::MidiMarks::default(),
            shown: Default::default(),
            knob_range: widget::KnobRange::default(),
            repaint: true,
        }
    }

    // ------------------------------------------------------------------ host API

    /// Replaces the role table (the shell pushes it on every keymap change).
    pub fn set_roles(&mut self, roles: Roles) {
        self.synced_rev = None;
        self.roles = roles;
    }

    /// Whether the edit-automation role is held with `modifiers` (a click on a control shows
    /// its automation lane).
    fn edit_automation_click(&self, modifiers: Modifiers) -> bool {
        self.roles
            .is_active(Role::EditAutomation, modifiers, GestureClass::ClickControl)
    }

    /// Whether the reset role is held with `modifiers` (a click on a control sets its default).
    fn reset_click(&self, modifiers: Modifiers) -> bool {
        self.roles
            .is_active(Role::ResetParam, modifiers, GestureClass::ClickControl)
    }

    /// Whether the fine-adjust role is held with `modifiers`.
    fn fine_adjust(&self, modifiers: Modifiers) -> bool {
        self.roles
            .is_active(Role::FineAdjust, modifiers, GestureClass::DragControl)
    }

    /// Whether a wheel notch over a knob or fader changes it. A plain wheel scrolls the strips
    /// (a user who scrolls past a knob must not turn it); Alt steps the control and Shift (the
    /// fine-adjust key) steps it finely.
    fn wheel_edits_control(&self, modifiers: Modifiers) -> bool {
        modifiers.alt || self.fine_adjust(modifiers)
    }

    /// Places the view in the window (logical pixels).
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.synced_rev = None;
        if bounds != self.bounds {
            self.bounds = bounds;
            self.snap_revealed = None;
            self.reveal_current_snapshot();
            self.clamp_scroll();
            self.repaint = true;
        }
    }

    /// The view's rectangle (logical pixels).
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Sets the display scale factor (also set by [`UiEvent::ScaleChanged`]).
    pub fn set_scale(&mut self, scale: f64) {
        self.synced_rev = None;
        self.scale = scale.max(0.1);
        self.repaint = true;
    }

    /// Marks the view as having keyboard focus (drawn as a thin top line).
    pub fn set_focused(&mut self, focused: bool) {
        self.synced_rev = None;
        if focused != self.focused {
            self.focused = focused;
            self.repaint = true;
        }
        if !focused {
            self.cancel_rename();
        }
    }

    // ------------------------------------------------------------------ text owner

    /// Whether the view owns the keyboard as a text field: a strip or bus name is being typed
    /// (one edit, one buffer: [`Self::begin_rename`], a double-click on a name plate). The
    /// shell then reports the `Text` context over `Mixer`, so plain keys reach [`Self::handle`]
    /// instead of commands; only chords with the primary modifier and function keys may be
    /// commands (a chord no binding took is not typed).
    pub fn is_text_owner(&self) -> bool {
        self.rename.is_some()
    }

    /// The name being typed, if an edit is open.
    pub fn rename_text(&self) -> Option<&str> {
        self.rename.as_ref().map(|r| r.field.text())
    }

    /// Starts typing the name of the strip `strip` (a channel or a bus): a channel renames the
    /// device whose name it shows (its source instrument, else the channel), a bus its own
    /// name. False when there is no such strip.
    pub fn begin_rename(&mut self, strip: &DeviceKey) -> bool {
        self.synced_rev = None;
        match self.strips.iter().position(|s| &s.key == strip) {
            Some(i) => {
                self.begin_rename_at(i);
                true
            }
            None => false,
        }
    }

    /// Ends an open edit without renaming.
    pub fn cancel_rename(&mut self) {
        self.synced_rev = None;
        if self.rename.take().is_some() {
            self.repaint = true;
        }
    }

    /// Whether the view has focus.
    pub fn focused(&self) -> bool {
        self.focused
    }

    /// True while a pointer gesture is in progress: keep routing pointer events here until
    /// the button is released.
    pub fn is_dragging(&self) -> bool {
        !matches!(self.drag, Drag::None)
    }

    /// True when something changed since the last [`Self::paint`].
    pub fn needs_repaint(&self) -> bool {
        self.repaint
    }

    /// Forces a repaint.
    pub fn request_repaint(&mut self) {
        self.repaint = true;
    }

    /// Records this frame's meter readings (channel or master device key → values). Call
    /// once per frame, then [`Self::set_frame_time`]. Unknown keys are ignored.
    pub fn set_meters(&mut self, readings: &[(DeviceKey, ChannelMeters)]) {
        self.set_meters_of(readings.iter().map(|(key, m)| (key, *m)));
    }

    /// [`Self::set_meters`] for readings the caller keeps apart from the keys (the app's feed,
    /// every frame): nothing is cloned once a strip has its ballistics.
    pub fn set_meters_of<'a>(
        &mut self,
        readings: impl IntoIterator<Item = (&'a DeviceKey, ChannelMeters)>,
    ) {
        for (key, m) in readings {
            if let Some(ballistics) = self.meters.get_mut(key) {
                ballistics.set_input(m);
                continue;
            }
            let known = self.strips.iter().any(|s| &s.key == key)
                || self.master.as_ref().is_some_and(|s| &s.key == key);
            if known {
                self.meters.entry(key.clone()).or_default().set_input(m);
            }
        }
    }

    /// Shows `loads` (channel key, the track's CPU total in percent of the audio time) on the
    /// name plates of the strips; `None` hides the readout. Repaints only when a shown figure
    /// changed.
    pub fn set_cpu_loads(&mut self, loads: Option<&BTreeMap<DeviceKey, f32>>) {
        let next = loads.cloned().unwrap_or_default();
        let shown = |m: &BTreeMap<DeviceKey, f32>| -> Vec<(DeviceKey, String)> {
            m.iter()
                .map(|(k, v)| (k.clone(), paint::cpu_text(*v)))
                .collect()
        };
        if shown(&next) != shown(&self.cpu) {
            self.repaint = true;
        }
        self.cpu = next;
    }

    /// The CPU total shown on the plate of strip `key`, if any.
    pub fn cpu_load(&self, key: &DeviceKey) -> Option<f32> {
        self.cpu.get(key).copied()
    }

    /// Advances the meter ballistics to `now_seconds` (any monotonic clock; the first call
    /// only sets the origin, a step backwards counts as zero).
    pub fn set_frame_time(&mut self, now_seconds: f64) {
        let dt = self.last_time.map_or(0.0, |t| (now_seconds - t).max(0.0));
        self.last_time = Some(now_seconds);
        let mut changed = false;
        for m in self.meters.values_mut() {
            changed |= m.advance_with(dt, self.meter_mode);
        }
        if changed {
            self.repaint = true;
        }
    }

    /// The ballistics of a channel's (or the master's) meter.
    pub fn meter(&self, key: &DeviceKey) -> Option<&MeterBallistics> {
        self.meters.get(key)
    }

    /// The ballistics of the strip meters: peak (the default), PPM or VU (see
    /// [`crate::console_meter`]). A view setting, not saved in the project.
    pub fn set_meter_mode(&mut self, mode: MeterMode) {
        self.synced_rev = None;
        if mode != self.meter_mode {
            self.meter_mode = mode;
            self.repaint = true;
        }
    }

    /// The ballistics of the strip meters.
    pub fn meter_mode(&self) -> MeterMode {
        self.meter_mode
    }

    /// Drops the peak holds, the clip lamps and the latched maximum of every meter (what a click
    /// on the master's peak readouts does).
    pub fn reset_peaks(&mut self) {
        self.synced_rev = None;
        for m in self.meters.values_mut() {
            m.reset_peaks();
        }
        self.repaint = true;
    }

    /// The latency of the whole mix, from the strips to the interface outputs (master inserts
    /// and the master's own latency included), in frames. The toolbar readout shows it beside the
    /// largest strip latency when the master chain adds some.
    pub fn set_total_latency(&mut self, frames: u32) {
        self.synced_rev = None;
        if frames != self.total_latency {
            self.total_latency = frames;
            self.repaint = true;
        }
    }

    /// The latency of the whole mix as last set, in frames.
    pub fn total_latency(&self) -> u32 {
        self.total_latency
    }

    /// Per-channel latency readouts in frames (from the routing plan's PDC report).
    pub fn set_latency_readouts(&mut self, readouts: &[(DeviceKey, u32)]) {
        self.synced_rev = None;
        let map: BTreeMap<DeviceKey, u32> = readouts.iter().cloned().collect();
        if map != self.latencies {
            self.latencies = map;
            self.repaint = true;
            self.layout_height = -1.0;
        }
    }

    /// Tells the view whether the app shows the console maximised (the MAX button is lit).
    pub fn set_maximised(&mut self, maximised: bool) {
        self.synced_rev = None;
        if maximised != self.maximised {
            self.maximised = maximised;
            self.repaint = true;
        }
    }

    /// Whether the console is shown maximised (as last told by the app).
    pub fn maximised(&self) -> bool {
        self.maximised
    }

    /// Tells the view whether the live output is folded to mono (the MONO button on the master
    /// strip is lit). A monitoring state of the app, never part of the project.
    pub fn set_monitor_mono(&mut self, mono: bool) {
        self.synced_rev = None;
        if mono != self.monitor_mono {
            self.monitor_mono = mono;
            if let Some(m) = &mut self.master {
                m.revision += 1;
            }
            self.repaint = true;
        }
    }

    /// Whether the MONO button is lit (as last told by the app).
    pub fn monitor_mono(&self) -> bool {
        self.monitor_mono
    }

    /// Shows the "compensation limit exceeded" warning in the toolbar.
    pub fn set_pdc_warning(&mut self, warning: bool) {
        self.synced_rev = None;
        if warning != self.pdc_warning {
            self.pdc_warning = warning;
            self.repaint = true;
        }
    }

    /// The fold state of every section (view state, shared by all strips).
    pub fn folds(&self) -> Folds {
        self.folds
    }

    /// Folds or unfolds one section on every strip.
    pub fn set_folded(&mut self, section: SectionId, folded: bool) {
        self.synced_rev = None;
        let mut f = self.folds;
        f.set(section, folded);
        self.set_folds(f);
    }

    /// Folds (`true`) or unfolds every section.
    pub fn set_all_folded(&mut self, folded: bool) {
        self.synced_rev = None;
        self.set_folds(Folds::all(folded));
    }

    fn set_folds(&mut self, f: Folds) {
        if f != self.folds {
            self.folds = f;
            self.layout_height = -1.0;
            self.relayout();
            self.repaint = true;
        }
    }

    /// Horizontal scroll of the strips (logical pixels).
    pub fn scroll_x(&self) -> f64 {
        self.scroll.x
    }

    /// Sets the horizontal scroll (clamped).
    pub fn set_scroll_x(&mut self, x: f64) {
        self.scroll.x = x;
        self.clamp_scroll();
        self.repaint = true;
    }

    /// Vertical scroll of the strips' upper sections.
    pub fn scroll_y(&self) -> f64 {
        self.scroll.y
    }

    /// Sets the vertical scroll of the upper sections (clamped).
    pub fn set_scroll_y(&mut self, y: f64) {
        self.scroll.y = y;
        self.clamp_scroll();
        self.repaint = true;
    }

    /// The strips with the names their plates show, for the Spectrum EQ window: the channels,
    /// the buses, then the master (`true`).
    pub fn strip_names(&self) -> Vec<(DeviceKey, String, bool)> {
        let name = |s: &StripView| {
            if s.name.is_empty() {
                s.caption.clone()
            } else {
                s.name.clone()
            }
        };
        let mut out: Vec<(DeviceKey, String, bool)> = self
            .strips
            .iter()
            .map(|s| (s.key.clone(), name(s), false))
            .collect();
        if let Some(m) = &self.master {
            out.push((m.key.clone(), "MASTER".to_string(), true));
        }
        out
    }

    /// Strip device keys: the channels in console order, then the buses in bus order.
    pub fn strip_keys(&self) -> Vec<DeviceKey> {
        self.strips.iter().map(|s| s.key.clone()).collect()
    }

    /// The layout used by channel strips (of the first strip's type).
    pub fn strip_layout(&self) -> Option<&StripLayout> {
        self.layouts.first().map(|(_, l)| l)
    }

    /// The master section layout.
    pub fn master_layout(&self) -> Option<&MasterLayout> {
        self.master_layout.as_ref()
    }

    /// Whether a channel's mute button responds (false while the channel is soloed).
    pub fn mute_enabled(&self, channel: &DeviceKey) -> bool {
        self.strips
            .iter()
            .find(|s| &s.key == channel)
            .is_some_and(|s| !s.on("solo"))
    }

    /// Lights the meter button of every strip (and the master) in `open`: the strips that have a
    /// meter panel open. The app sends it once a frame.
    pub fn set_meters_open(&mut self, open: &[DeviceKey]) {
        self.synced_rev = None;
        let mut changed = false;
        for s in self.strips.iter_mut().chain(self.master.iter_mut()) {
            let lit = open.contains(&s.key);
            if s.meter_open != lit {
                s.meter_open = lit;
                s.revision += 1;
                changed = true;
            }
        }
        if changed {
            self.repaint = true;
        }
    }

    /// The menu of a meter button: the spectrum or the phase meter of the strip.
    fn open_meter_menu(&mut self, key: DeviceKey, pos: Point) {
        let items = vec![
            (
                "Spectrum".to_string(),
                MenuItem::Meter(key.clone(), MeterKind::Spectrum),
            ),
            ("Phase".to_string(), MenuItem::Meter(key, MeterKind::Phase)),
        ];
        let origin = self.menu_origin(pos, items.len());
        self.menu = Some(Menu::plain(items, origin));
    }

    /// Centre of the meter button of a strip or of the master, when it is on screen.
    pub fn meter_button_center(&self, key: &DeviceKey) -> Option<Point> {
        if let Some(i) = self.strips.iter().position(|s| &s.key == key) {
            let l = self.layout_of(self.strips[i].desc)?;
            let p = (meter_rect(l.name) + Vec2::new(self.strip_x(i), self.area_top())).center();
            return matches!(self.hit(p), Hit::Meter(_)).then_some(p);
        }
        self.master.as_ref().filter(|m| &m.key == key)?;
        let l = self.master_layout.as_ref()?;
        let p = (meter_rect(l.name) + Vec2::new(self.master_x()?, self.area_top())).center();
        matches!(self.hit(p), Hit::MasterMeter).then_some(p)
    }

    /// Centre of the lock icon of a strip or of the master, when it is on screen.
    pub fn lock_button_center(&self, key: &DeviceKey) -> Option<Point> {
        if let Some(i) = self.strips.iter().position(|s| &s.key == key) {
            let l = self.layout_of(self.strips[i].desc)?;
            let p = (lock_rect(l.name) + Vec2::new(self.strip_x(i), self.area_top())).center();
            return matches!(self.hit(p), Hit::Lock(_)).then_some(p);
        }
        self.master.as_ref().filter(|m| &m.key == key)?;
        let l = self.master_layout.as_ref()?;
        let p = (lock_rect(l.name) + Vec2::new(self.master_x()?, self.area_top())).center();
        matches!(self.hit(p), Hit::MasterLock).then_some(p)
    }

    /// Switches link faders on or off (see the module documentation).
    pub fn set_link_faders(&mut self, on: bool) {
        self.synced_rev = None;
        if on != self.link_faders {
            self.link_faders = on;
            self.repaint = true;
        }
    }

    /// Whether link faders is on.
    pub fn link_faders(&self) -> bool {
        self.link_faders
    }

    /// The selected strips (channels and buses), in strip order.
    pub fn selected_strips(&self) -> Vec<DeviceKey> {
        self.strips
            .iter()
            .filter(|s| self.selection.contains(&s.key))
            .map(|s| s.key.clone())
            .collect()
    }

    /// The strip last clicked into the selection, while it is still selected.
    pub fn primary_strip(&self) -> Option<DeviceKey> {
        self.anchor.clone().filter(|a| self.selection.contains(a))
    }

    /// Replaces the selection (strips that are not shown are ignored). View state only.
    pub fn set_selected_strips(&mut self, keys: &[DeviceKey]) {
        self.synced_rev = None;
        let set: BTreeSet<DeviceKey> = keys
            .iter()
            .filter(|k| self.strips.iter().any(|s| &s.key == *k))
            .cloned()
            .collect();
        if set != self.selection {
            self.anchor = set.iter().next_back().cloned();
            self.selection = set;
            self.mark_selection();
        }
    }

    /// Shows a rejected command's message in the toolbar until the next click (the host calls
    /// it with the model's error, e.g. an invalid bus name).
    pub fn notify_rejected(&mut self, message: impl Into<String>) {
        self.synced_rev = None;
        self.notice = Some(message.into());
        self.notice_kind = crate::paint::NoticeKind::Error;
        self.repaint = true;
    }

    /// Shows news in the toolbar, in the neutral style, until the next click.
    pub fn notify_info(&mut self, message: impl Into<String>) {
        self.synced_rev = None;
        self.notice = Some(message.into());
        self.notice_kind = crate::paint::NoticeKind::Info;
        self.repaint = true;
    }

    /// Whether the message shown in the toolbar is news rather than an error.
    pub fn notice_is_info(&self) -> bool {
        self.notice_kind == crate::paint::NoticeKind::Info
    }

    /// The message shown in the toolbar, if any.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// What a strip's output selector reads ("Master", "Bus Drums", "Audio I/O 3+4", ...).
    pub fn output_text(&self, strip: &DeviceKey) -> Option<String> {
        self.strips
            .iter()
            .find(|s| &s.key == strip)
            .map(|s| s.output.clone())
    }

    /// The colour of the bus a strip's output goes to (the swatch its selector shows), `None`
    /// when it goes anywhere else.
    pub fn output_swatch(&self, strip: &DeviceKey) -> Option<Color> {
        self.strips
            .iter()
            .find(|s| &s.key == strip)
            .and_then(|s| s.output_color)
    }

    /// The colour swatch of each row of the open menu (buses of an output selector menu).
    pub fn menu_swatches(&self) -> Vec<Option<Color>> {
        self.menu.as_ref().map_or_else(Vec::new, |m| {
            (0..m.items.len())
                .map(|i| m.colors.get(i).copied().flatten())
                .collect()
        })
    }

    /// Centre of the master's left peak readout (a click resets the peaks).
    pub fn master_peak_center(&self) -> Option<Point> {
        let l = self.master_layout.as_ref()?;
        let (_, r) = l
            .output
            .iter()
            .find(|(item, _)| *item == cl::OutputItem::PeakLeft)?;
        Some(r.center() + Vec2::new(self.master_x()?, self.area_top()))
    }

    /// Centre of a strip's output selector.
    pub fn output_center(&self, strip: &DeviceKey) -> Option<Point> {
        let i = self.strips.iter().position(|s| &s.key == strip)?;
        let r = self.layout_of(self.strips[i].desc)?.output?;
        let p = (r + Vec2::new(self.strip_x(i), self.area_top())).center();
        (self.hit(p) == Hit::OutputSel(i)).then_some(p)
    }

    fn mark_selection(&mut self) {
        for s in &mut self.strips {
            s.selected = self.selection.contains(&s.key);
        }
        self.master_selected = false;
        if let Some(m) = &mut self.master {
            m.selected = false;
        }
        self.repaint = true;
    }

    /// Whether the master is the selection (see [`Self::select_master`]).
    pub fn master_selected(&self) -> bool {
        self.master_selected && self.master.is_some()
    }

    /// Selects the master alone: the strip selection is cleared. The channel settings commands
    /// then act on the master. Selecting any strip takes the master out again.
    pub fn select_master(&mut self) {
        self.synced_rev = None;
        if self.master.is_none() {
            return;
        }
        self.selection.clear();
        self.mark_selection();
        self.master_selected = true;
        if let Some(m) = &mut self.master {
            m.selected = true;
        }
    }

    /// Folds away (or shows again) the groups inside group `id`: their strips leave the console
    /// (or come back). A group with no group inside it has nothing to fold.
    pub fn toggle_vca_fold(&mut self, id: u32) {
        self.synced_rev = None;
        if !self.vca_all.iter().any(|v| v.parent == Some(id)) {
            return;
        }
        if !self.vca_folded.remove(&id) {
            self.vca_folded.insert(id);
        }
        self.vcas = self.visible_vcas();
        self.repaint = true;
    }

    /// True when the groups inside group `id` are folded away.
    pub fn vca_folded(&self, id: u32) -> bool {
        self.vca_folded.contains(&id)
    }

    /// The groups of `vca_all` that are shown: those with no folded group above them, with the
    /// fold state of each set.
    fn visible_vcas(&self) -> Vec<VcaView> {
        self.vca_all
            .iter()
            .filter(|v| {
                let mut up = v.parent;
                let mut guard = 0;
                while let Some(p) = up {
                    if self.vca_folded.contains(&p) || guard > 16 {
                        return false;
                    }
                    guard += 1;
                    up = self
                        .vca_all
                        .iter()
                        .find(|o| o.id == p)
                        .and_then(|o| o.parent);
                }
                true
            })
            .map(|v| VcaView {
                collapsed: self.vca_folded.contains(&v.id),
                ..v.clone()
            })
            .collect()
    }

    /// True when group `id` may go inside group `parent`: not itself, not a group inside it, no
    /// more than the model's depth, and neither has an automation lane.
    fn vca_can_nest(&self, id: u32, parent: u32) -> bool {
        let find = |i: u32| self.vca_all.iter().find(|v| v.id == i);
        let (Some(g), Some(p)) = (find(id), find(parent)) else {
            return false;
        };
        if id == parent || g.parent == Some(parent) || g.lane || p.lane {
            return false;
        }
        // The group above `parent`, up to the top: `id` must not be among them.
        let mut depth = 1;
        let mut up = p.parent;
        while let Some(a) = up {
            if a == id || depth > atomik_model::MAX_VCA_DEPTH {
                return false;
            }
            depth += 1;
            up = find(a).and_then(|o| o.parent);
        }
        // The levels below `id`.
        let mut height = 0;
        let mut level: Vec<u32> = vec![id];
        while !level.is_empty() && height <= atomik_model::MAX_VCA_DEPTH {
            level = self
                .vca_all
                .iter()
                .filter(|v| v.parent.is_some_and(|q| level.contains(&q)))
                .map(|v| v.id)
                .collect();
            if !level.is_empty() {
                height += 1;
            }
        }
        depth + 1 + height <= atomik_model::MAX_VCA_DEPTH
    }

    /// The ids of the VCA groups shown, in strip order (after the buses).
    pub fn vca_ids(&self) -> Vec<u32> {
        self.vcas.iter().map(|v| v.id).collect()
    }

    /// The rectangle of the strip of VCA group `id` (logical window coordinates).
    pub fn vca_rect(&self, id: u32) -> Option<Rect> {
        let i = self.vcas.iter().position(|v| v.id == id)?;
        let x = self.vca_x(i);
        Some(Rect::new(
            x,
            self.area_top(),
            x + STRIP_W,
            self.area_top() + self.area_height(),
        ))
    }

    /// The centre of a part of the strip of VCA group `id`, if a click there reaches it.
    pub fn vca_center(&self, id: u32, part: VcaPart) -> Option<Point> {
        let i = self.vcas.iter().position(|v| v.id == id)?;
        let l = cv::vca_layout(self.area_height());
        let r = match part {
            VcaPart::Plate => l.plate,
            VcaPart::Fold => l.fold,
            VcaPart::Mute => l.mute,
            VcaPart::Solo => l.solo,
            VcaPart::Readout => l.lcd,
            VcaPart::Fader => l.fader,
        };
        let p = r.center() + Vec2::new(self.vca_x(i), self.area_top());
        (self.hit(p) == Hit::Vca(i, part)).then_some(p)
    }

    /// The snapshot ids in list order (the chips, whether or not they fit the bar).
    pub fn snapshot_ids(&self) -> Vec<u32> {
        self.snaps.iter().map(|s| s.id).collect()
    }

    /// Centre of the chip of snapshot `id` (logical window coordinates), `None` when there is no
    /// such snapshot or its chip does not fit the bar.
    pub fn snapshot_center(&self, id: u32) -> Option<Point> {
        let i = self.snaps.iter().position(|s| s.id == id)?;
        let l = self.snapshot_layout();
        l.chips
            .iter()
            .find(|(c, _)| *c == i)
            .map(|(_, r)| r.center())
    }

    /// Tells the view which controls have a MIDI mapping (a dot on each; an outline on each while
    /// MIDI Learn is on, and in the warning colour on the one waiting for a hardware control).
    pub fn set_midi_marks(&mut self, marks: crate::MidiMarks) {
        self.synced_rev = None;
        if self.midi != marks {
            self.midi = marks;
            self.repaint = true;
        }
    }

    /// Tells the view which snapshot the mix was last recalled from, for the chip to stay lit
    /// (with a dot once the mix has moved) when no snapshot matches the mix exactly. The host
    /// keeps it; a snapshot that does not exist is ignored.
    pub fn set_snapshot_hint(&mut self, id: Option<u32>) {
        self.synced_rev = None;
        if self.snap_hint != id {
            self.snap_hint = id;
            self.reveal_current_snapshot();
            self.repaint = true;
        }
    }

    /// Scrolls the snapshot bar so that the chip of the current snapshot shows, when the current
    /// snapshot changed since it last did.
    fn reveal_current_snapshot(&mut self) {
        let current = self.current_snapshot();
        self.snap_first = self.snap_first.min(self.snaps.len().saturating_sub(1));
        if current == self.snap_revealed {
            return;
        }
        self.snap_revealed = current;
        if let Some(i) = current.and_then(|id| self.snaps.iter().position(|s| s.id == id)) {
            let first = cs::reveal(
                self.snapshot_bar(),
                &self.snaps,
                self.compare.is_some(),
                self.snap_first,
                i,
            );
            if first != self.snap_first {
                self.snap_first = first;
                self.repaint = true;
            }
        }
    }

    /// Scrolls the snapshot chips by `by` chips (negative towards the first).
    fn scroll_snapshots(&mut self, by: isize) {
        // Forward only while there are chips out of sight to the right.
        if by > 0 && self.snapshot_layout().right.is_none() {
            return;
        }
        let last = self.snaps.len().saturating_sub(1);
        let first = self.snap_first.saturating_add_signed(by).min(last);
        if first != self.snap_first {
            self.snap_first = first;
            self.repaint = true;
        }
    }

    /// The first chip of the snapshot bar that is shown.
    pub fn snapshot_first(&self) -> usize {
        self.snap_first
    }

    /// The snapshot that counts as the current one: the one being compared with, else the first
    /// that the mix matches exactly, else the host's hint.
    pub fn current_snapshot(&self) -> Option<u32> {
        cs::current(&self.snaps, self.compare, self.snap_hint)
    }

    /// The compare in progress: the snapshot and whether its side (B) is live, else the working
    /// mix (A).
    pub fn compare_state(&self) -> Option<(u32, bool)> {
        self.compare.map(|c| (c.snapshot, c.on_snapshot))
    }

    /// The text of the snapshot bar's status area (the live side of a compare, or what the
    /// current snapshot skips), if any.
    pub fn snapshot_status(&self) -> Option<String> {
        cs::status_text(
            &self.snaps,
            self.compare,
            self.current_snapshot(),
            &self.snap_notes,
        )
    }

    /// Whether the chip of snapshot `id` shows the "mix has moved" dot.
    pub fn snapshot_modified(&self, id: u32) -> bool {
        self.compare.is_none()
            && self.current_snapshot() == Some(id)
            && self.snaps.iter().any(|s| s.id == id && !s.matches)
    }

    /// Whether a channel is silenced by another channel's solo.
    pub fn solo_silenced(&self, channel: &DeviceKey) -> bool {
        self.strips
            .iter()
            .find(|s| &s.key == channel)
            .is_some_and(|s| s.silenced)
    }

    // ------------------------------------------------------------------ geometry

    fn area_top(&self) -> f64 {
        self.bounds.y0 + TOOLBAR_H + SNAPSHOT_BAR_H
    }

    fn area_height(&self) -> f64 {
        (self.bounds.height() - TOOLBAR_H - SNAPSHOT_BAR_H - SCROLLBAR_H).max(0.0)
    }

    /// The snapshot bar, under the toolbar.
    fn snapshot_bar(&self) -> Rect {
        let y = self.bounds.y0 + TOOLBAR_H;
        Rect::new(self.bounds.x0, y, self.bounds.x1, y + SNAPSHOT_BAR_H)
    }

    fn snapshot_layout(&self) -> cs::SnapLayout {
        cs::layout(
            self.snapshot_bar(),
            &self.snaps,
            self.compare.is_some(),
            self.snap_first,
        )
    }

    fn master_x(&self) -> Option<f64> {
        self.master
            .as_ref()
            .map(|_| self.bounds.x1 - MASTER_W - 4.0)
    }

    fn strips_rect(&self) -> Rect {
        let x1 = self
            .master_x()
            .map_or(self.bounds.x1, |x| (x - MASTER_GAP).max(self.bounds.x0));
        Rect::new(
            self.bounds.x0,
            self.area_top(),
            x1,
            self.area_top() + self.area_height(),
        )
    }

    /// The column slot of strip `i`: the "add channel" placeholder takes the slot between the
    /// channels and the buses.
    fn slot(&self, i: usize) -> usize {
        if i < self.n_channels { i } else { i + 1 }
    }

    fn slot_x(&self, slot: usize) -> f64 {
        self.bounds.x0 + LEFT_PAD + slot as f64 * (STRIP_W + STRIP_GAP) - self.scroll.x
    }

    fn strip_x(&self, i: usize) -> f64 {
        self.slot_x(self.slot(i))
    }

    /// Left edge of VCA strip `v`: the VCA strips follow the buses, one slot each.
    fn vca_x(&self, v: usize) -> f64 {
        self.slot_x(self.strips.len() + 1 + v)
    }

    /// The VCA strip under window x `x`.
    fn vca_at_x(&self, x: f64) -> Option<usize> {
        (0..self.vcas.len()).find(|v| {
            let sx = self.vca_x(*v);
            x >= sx && x < sx + STRIP_W
        })
    }

    /// x just right of the last strip.
    fn strips_end_x(&self) -> f64 {
        self.slot_x(self.strips.len() + usize::from(self.strips.len() > self.n_channels))
    }

    /// The strips a strip can be reordered among: the channels, or the buses.
    fn group(&self, strip: usize) -> Range<usize> {
        if strip < self.n_channels {
            0..self.n_channels
        } else {
            self.n_channels..self.strips.len()
        }
    }

    fn content_width(&self) -> f64 {
        LEFT_PAD * 2.0 + (self.strips.len() + 1 + self.vcas.len()) as f64 * (STRIP_W + STRIP_GAP)
    }

    /// The "add channel" placeholder after the last strip.
    fn placeholder_rect(&self) -> Rect {
        let x = self.slot_x(self.n_channels);
        let top = self.area_top();
        Rect::new(x + 10.0, top + 6.0, x + STRIP_W - 2.0, top + 6.0 + 90.0)
    }

    fn layout_of(&self, desc: Option<&'static DeviceDescriptor>) -> Option<&StripLayout> {
        let d = desc?;
        self.layouts
            .iter()
            .find(|(t, _)| *t == d.type_id)
            .map(|(_, l)| l)
    }

    fn max_scroll(&self) -> (Vec2, f64) {
        let sr = self.strips_rect();
        let x = (self.content_width() - sr.width()).max(0.0);
        let y = self
            .layouts
            .iter()
            .map(|(_, l)| (l.upper_height - l.pinned_top).max(0.0))
            .fold(0.0, f64::max);
        let m = self
            .master_layout
            .as_ref()
            .map_or(0.0, |l| (l.upper_height - self.area_height()).max(0.0));
        (Vec2::new(x, y), m)
    }

    fn clamp_scroll(&mut self) {
        let (m, ms) = self.max_scroll();
        self.scroll = Vec2::new(self.scroll.x.clamp(0.0, m.x), self.scroll.y.clamp(0.0, m.y));
        self.master_scroll = self.master_scroll.clamp(0.0, ms);
    }

    fn toolbar_rect(&self, button: ConsoleButton) -> Option<Rect> {
        let b = self.bounds;
        let (y0, y1) = (b.y0 + 5.0, b.y0 + TOOLBAR_H - 5.0);
        match button {
            ConsoleButton::FoldAll | ConsoleButton::AddChannel | ConsoleButton::Compensation => {
                let mut x = b.x0 + 70.0;
                for (bt, w) in &TOOLBAR[..3] {
                    if *bt == button {
                        return Some(Rect::new(x, y0, x + w, y1));
                    }
                    x += w + 6.0;
                }
                None
            }
            ConsoleButton::Arrange | ConsoleButton::Maximise => {
                let mut x = b.x1 - 6.0;
                for (bt, w) in TOOLBAR[3..].iter().rev() {
                    if *bt == button {
                        return Some(Rect::new(x - w, y0, x, y1));
                    }
                    x -= w + 6.0;
                }
                None
            }
            ConsoleButton::StoreSnapshot => Some(self.snapshot_layout().store),
            ConsoleButton::Compare => Some(self.snapshot_layout().compare),
            ConsoleButton::EndCompare => self.snapshot_layout().end,
            ConsoleButton::ClearSolos | ConsoleButton::ClearMutes | ConsoleButton::Mono => {
                let (l, mx) = (self.master_layout.as_ref()?, self.master_x()?);
                let r = match button {
                    ConsoleButton::ClearSolos => l.clear_solo,
                    ConsoleButton::ClearMutes => l.clear_mute,
                    _ => l.mono,
                };
                Some(r + Vec2::new(mx, self.area_top()))
            }
        }
    }

    /// Centre of a toolbar or master button (logical window coordinates).
    pub fn button_center(&self, button: ConsoleButton) -> Option<Point> {
        self.toolbar_rect(button).map(|r| r.center())
    }

    fn ctrl_rect(&self, target: Target, ctrl: usize) -> Option<Rect> {
        let top = self.area_top();
        match target {
            Target::Strip(i) => {
                let s = self.strips.get(i)?;
                let l = self.layout_of(s.desc)?;
                let c = l.controls.get(ctrl)?;
                let dy = if l.is_pinned(c.section) {
                    0.0
                } else {
                    -self.scroll.y
                };
                Some(c.rect + Vec2::new(self.strip_x(i), top + dy))
            }
            Target::Master => {
                let l = self.master_layout.as_ref()?;
                let c = l.controls.get(ctrl)?;
                let dy = if c.rect.x0 >= l.fader_x {
                    0.0
                } else {
                    -self.master_scroll
                };
                Some(c.rect + Vec2::new(self.master_x()?, top + dy))
            }
        }
    }

    fn find_ctrl(&self, key: &DeviceKey, param: &str) -> Option<(Target, usize)> {
        if let Some(i) = self.strips.iter().position(|s| &s.key == key) {
            let l = self.layout_of(self.strips[i].desc)?;
            let c = l.controls.iter().position(|c| c.param == param)?;
            return Some((Target::Strip(i), c));
        }
        self.master.as_ref().filter(|m| &m.key == key)?;
        let c = self
            .master_layout
            .as_ref()?
            .controls
            .iter()
            .position(|c| c.param == param)?;
        Some((Target::Master, c))
    }

    /// Centre of a control (channel or master device key, param key), when it is shown and
    /// inside its visible region.
    pub fn control_center(&self, key: &DeviceKey, param: &str) -> Option<Point> {
        let (t, c) = self.find_ctrl(key, param)?;
        let p = self.ctrl_rect(t, c)?.center();
        (self.hit(p) == Hit::Ctrl(t, c)).then_some(p)
    }

    /// Scrolls the upper sections (of the strips, or of the master) so that a control is in
    /// view. Returns false when the control is not shown (unknown, hidden or folded).
    pub fn scroll_to_control(&mut self, key: &DeviceKey, param: &str) -> bool {
        self.synced_rev = None;
        let Some((t, c)) = self.find_ctrl(key, param) else {
            return false;
        };
        let (rect, pinned, view_h) = match t {
            Target::Strip(i) => {
                let Some(l) = self.layout_of(self.strips[i].desc) else {
                    return false;
                };
                let pc = &l.controls[c];
                (pc.rect, l.is_pinned(pc.section), l.pinned_top)
            }
            Target::Master => {
                let Some(l) = &self.master_layout else {
                    return false;
                };
                let pc = &l.controls[c];
                (pc.rect, pc.rect.x0 >= l.fader_x, self.area_height())
            }
        };
        if let Target::Strip(i) = t {
            let sr = self.strips_rect();
            let x = self.strip_x(i);
            if x < sr.x0 || x + STRIP_W > sr.x1 {
                self.scroll.x += x - sr.x0 - LEFT_PAD;
            }
        }
        if !pinned {
            let cur = match t {
                Target::Strip(_) => self.scroll.y,
                Target::Master => self.master_scroll,
            };
            let new = if rect.y0 < cur {
                rect.y0 - 8.0
            } else if rect.y1 > cur + view_h {
                rect.y1 - view_h + 8.0
            } else {
                cur
            };
            match t {
                Target::Strip(_) => self.scroll.y = new,
                Target::Master => self.master_scroll = new,
            }
        }
        self.clamp_scroll();
        self.repaint = true;
        true
    }

    /// A channel strip's rectangle (logical window coordinates).
    pub fn strip_rect(&self, channel: &DeviceKey) -> Option<Rect> {
        let i = self.strips.iter().position(|s| &s.key == channel)?;
        let x = self.strip_x(i);
        Some(Rect::new(
            x,
            self.area_top(),
            x + STRIP_W,
            self.area_top() + self.area_height(),
        ))
    }

    /// Centre of a channel's name plate.
    pub fn name_center(&self, channel: &DeviceKey) -> Option<Point> {
        let i = self.strips.iter().position(|s| &s.key == channel)?;
        let l = self.layout_of(self.strips[i].desc)?;
        Some((l.name + Vec2::new(self.strip_x(i), self.area_top())).center())
    }

    /// Centre of the master's name plate (a click selects the master).
    pub fn master_name_center(&self) -> Option<Point> {
        let l = self.master_layout.as_ref()?;
        Some((l.name + Vec2::new(self.master_x()?, self.area_top())).center())
    }

    /// Centre of the RACK jump button of a channel strip, when it has one.
    pub fn rack_button_center(&self, channel: &DeviceKey) -> Option<Point> {
        self.jump_center(channel, Jump::Rack)
    }

    /// Centre of the SEQ jump button of a channel strip, when it has one.
    pub fn seq_button_center(&self, channel: &DeviceKey) -> Option<Point> {
        self.jump_center(channel, Jump::Seq)
    }

    fn jump_center(&self, channel: &DeviceKey, to: Jump) -> Option<Point> {
        let i = self.strips.iter().position(|s| &s.key == channel)?;
        let l = self.layout_of(self.strips[i].desc)?;
        let (_, r) = jump_rects(l.name).into_iter().find(|(j, _)| *j == to)?;
        let p = (r + Vec2::new(self.strip_x(i), self.area_top())).center();
        matches!(self.hit(p), Hit::Jump(..)).then_some(p)
    }

    /// Centre of the colour plate (the top band of the name plate) of a channel strip whose
    /// source has a track.
    pub fn colour_plate_center(&self, channel: &DeviceKey) -> Option<Point> {
        let i = self.strips.iter().position(|s| &s.key == channel)?;
        let l = self.layout_of(self.strips[i].desc)?;
        let p = (colour_rect(l.name) + Vec2::new(self.strip_x(i), self.area_top())).center();
        matches!(self.hit(p), Hit::Plate(_)).then_some(p)
    }

    /// Centre of a section header on the first strip, when it is in view.
    pub fn header_center(&self, section: SectionId) -> Option<Point> {
        let s = self.strips.first()?;
        let l = self.layout_of(s.desc)?;
        let ps = l.sections.iter().find(|p| p.id == section)?;
        let dy = if l.is_pinned(section) {
            0.0
        } else {
            -self.scroll.y
        };
        let p = (ps.header + Vec2::new(self.strip_x(0), self.area_top() + dy)).center();
        (self.hit(p) == Hit::Header(section)).then_some(p)
    }

    /// Centre of FX return `slot`'s effect picker.
    pub fn return_picker_center(&self, slot: usize) -> Option<Point> {
        let l = self.master_layout.as_ref()?;
        let (_, r) = l.return_pickers.get(slot)?;
        Some((*r + Vec2::new(self.master_x()?, self.area_top() - self.master_scroll)).center())
    }

    fn insert_rect(&self, device: &DeviceKey, slot: usize) -> Option<Rect> {
        if let Some(i) = self.strips.iter().position(|s| &s.key == device) {
            let l = self.layout_of(self.strips[i].desc)?;
            let row = slot.checked_sub(self.strips[i].insert_scroll)?;
            let r = *l.insert_slots.get(row)?;
            return Some(r + Vec2::new(self.strip_x(i), self.area_top() - self.scroll.y));
        }
        let m = self.master.as_ref().filter(|m| &m.key == device)?;
        let row = slot.checked_sub(m.insert_scroll)?;
        let r = *self.master_layout.as_ref()?.insert_slots.get(row)?;
        Some(r + Vec2::new(self.master_x()?, self.area_top() - self.master_scroll))
    }

    /// Centre of insert slot `slot` of channel (or master) `device`, when in view.
    pub fn insert_slot_center(&self, device: &DeviceKey, slot: usize) -> Option<Point> {
        let p = self.insert_rect(device, slot)?.center();
        matches!(self.hit(p), Hit::Insert(..)).then_some(p)
    }

    /// Centre of the remove (x) of insert slot `slot`, when the slot is filled and in view.
    pub fn insert_remove_center(&self, device: &DeviceKey, slot: usize) -> Option<Point> {
        let p = insert_x_rect(self.insert_rect(device, slot)?).center();
        matches!(self.hit(p), Hit::InsertRemove(..)).then_some(p)
    }

    /// Centre of the EDIT (E) of insert slot `slot`, when the slot is filled and in view.
    pub fn insert_edit_center(&self, device: &DeviceKey, slot: usize) -> Option<Point> {
        let view = self
            .strips
            .iter()
            .find(|s| &s.key == device)
            .or(self.master.as_ref().filter(|m| &m.key == device));
        let has_bypass = view
            .and_then(|s| s.insert_bypass.get(slot))
            .is_some_and(Option::is_some);
        let p = insert_e_rect(self.insert_rect(device, slot)?, has_bypass).center();
        matches!(self.hit(p), Hit::InsertEdit(..)).then_some(p)
    }

    /// Centre of the bypass (B) of insert slot `slot`, when the slot is filled with an effect
    /// that has a bypass and is in view.
    pub fn insert_bypass_center(&self, device: &DeviceKey, slot: usize) -> Option<Point> {
        let p = insert_b_rect(self.insert_rect(device, slot)?).center();
        matches!(self.hit(p), Hit::InsertBypass(..)).then_some(p)
    }

    /// The open menu's rows (empty when closed).
    pub fn menu_items(&self) -> Vec<String> {
        self.menu
            .as_ref()
            .map_or_else(Vec::new, |m| m.items.iter().map(|i| i.0.clone()).collect())
    }

    /// Centre of menu row `i`.
    pub fn menu_row_center(&self, i: usize) -> Option<Point> {
        self.menu.as_ref()?.row_rect(i).map(|r| r.center())
    }

    /// Whether each menu row is drawn greyed although it can be chosen (an Audio I/O pair with
    /// one channel the project switched off), by row.
    pub fn menu_muted(&self) -> Vec<bool> {
        self.menu.as_ref().map_or_else(Vec::new, |m| {
            (0..m.items.len())
                .map(|i| m.muted.get(i).copied().unwrap_or(false))
                .collect()
        })
    }

    /// The row of the open menu that is the strip's current destination (marked with a dot).
    pub fn menu_current(&self) -> Option<usize> {
        self.menu.as_ref()?.current
    }

    /// Whether menu row `i` can be chosen (greyed rows cannot).
    pub fn menu_enabled(&self, i: usize) -> bool {
        self.menu
            .as_ref()
            .and_then(|m| m.item(i))
            .is_some_and(|(_, item)| *item != MenuItem::Disabled)
    }

    fn hit(&self, p: Point) -> Hit {
        if let Some(m) = &self.menu {
            if let Some(i) = m.row_at(p) {
                return Hit::Menu(i);
            }
            if m.rect().contains(p) {
                return Hit::MenuArea;
            }
        }
        if !self.bounds.contains(p) {
            return Hit::Empty;
        }
        if p.y < self.area_top() {
            for (bt, _) in TOOLBAR {
                if self.toolbar_rect(bt).is_some_and(|r| r.contains(p)) {
                    return Hit::Button(bt);
                }
            }
            if self.snapshot_bar().contains(p) {
                let l = self.snapshot_layout();
                if let Some((i, _)) = l.chips.iter().find(|(_, r)| r.contains(p)) {
                    return Hit::Snap(*i);
                }
                for (left, r) in [(true, l.left), (false, l.right)] {
                    if r.is_some_and(|r| r.contains(p)) {
                        return Hit::SnapArrow(left);
                    }
                }
                for (bt, r) in [
                    (ConsoleButton::StoreSnapshot, Some(l.store)),
                    (ConsoleButton::Compare, Some(l.compare)),
                    (ConsoleButton::EndCompare, l.end),
                ] {
                    if r.is_some_and(|r| r.contains(p)) {
                        return Hit::Button(bt);
                    }
                }
            }
            return Hit::Empty;
        }
        let top = self.area_top();
        if let (Some(mx), Some(l)) = (self.master_x(), self.master_layout.as_ref())
            && p.x >= mx
        {
            let lp = Point::new(p.x - mx, p.y - top);
            if lp.x >= l.fader_x {
                if l.clear_solo.contains(lp) {
                    return Hit::Button(ConsoleButton::ClearSolos);
                }
                if l.clear_mute.contains(lp) {
                    return Hit::Button(ConsoleButton::ClearMutes);
                }
                if l.mono.contains(lp) {
                    return Hit::Button(ConsoleButton::Mono);
                }
                if l.output.iter().any(|(item, r)| {
                    matches!(item, cl::OutputItem::PeakLeft | cl::OutputItem::PeakRight)
                        && r.contains(lp)
                }) {
                    return Hit::PeakReset;
                }
                if let Some(i) = l
                    .controls
                    .iter()
                    .position(|c| c.rect.x0 >= l.fader_x && c.rect.contains(lp))
                {
                    return Hit::Ctrl(Target::Master, i);
                }
                if l.name.contains(lp) {
                    if lock_rect(l.name).contains(lp) {
                        return Hit::MasterLock;
                    }
                    if meter_rect(l.name).contains(lp) {
                        return Hit::MasterMeter;
                    }
                    return Hit::MasterName;
                }
                return Hit::Empty;
            }
            let up = lp + Vec2::new(0.0, self.master_scroll);
            if let Some((slot, _)) = l.return_pickers.iter().find(|(_, r)| r.contains(up)) {
                return Hit::Picker(*slot);
            }
            if let Some(h) = insert_hit(
                &l.insert_slots,
                self.master.as_ref().map_or(&[][..], |m| &m.insert_bypass),
                self.master.as_ref().map_or(0, |m| m.inserts.len()),
                self.master.as_ref().map_or(0, |m| m.insert_scroll),
                up,
                Target::Master,
            ) {
                return h;
            }
            if let Some(i) = l
                .controls
                .iter()
                .position(|c| c.rect.x0 < l.fader_x && c.rect.contains(up))
            {
                return Hit::Ctrl(Target::Master, i);
            }
            return Hit::Empty;
        }
        let sr = self.strips_rect();
        if !sr.contains(p) {
            return Hit::Empty;
        }
        if self.placeholder_rect().contains(p) {
            return Hit::Button(ConsoleButton::AddChannel);
        }
        if let Some(v) = self.vca_at_x(p.x) {
            let lp = Point::new(p.x - self.vca_x(v), p.y - top);
            let folds = self.vcas[v].children > 0;
            return cv::vca_layout(self.area_height()).part(lp).map_or(
                Hit::Empty,
                |part| match part {
                    // A group with no group inside it has no fold arrow: the plate is there.
                    VcaPart::Fold if !folds => Hit::Vca(v, VcaPart::Plate),
                    part => Hit::Vca(v, part),
                },
            );
        }
        for (i, s) in self.strips.iter().enumerate() {
            let x = self.strip_x(i);
            if p.x < x || p.x >= x + STRIP_W {
                continue;
            }
            let Some(l) = self.layout_of(s.desc) else {
                return Hit::Empty;
            };
            let lp = Point::new(p.x - x, p.y - top);
            let pinned = lp.y >= l.pinned_top;
            let q = if pinned {
                lp
            } else {
                lp + Vec2::new(0.0, self.scroll.y)
            };
            if pinned && l.name.contains(lp) {
                if lock_rect(l.name).contains(lp) {
                    return Hit::Lock(i);
                }
                if meter_rect(l.name).contains(lp) {
                    return Hit::Meter(i);
                }
                if s.source.is_some()
                    && let Some((j, _)) =
                        jump_rects(l.name).into_iter().find(|(_, r)| r.contains(lp))
                {
                    return Hit::Jump(i, j);
                }
                if (s.has_track || i >= self.n_channels) && colour_rect(l.name).contains(lp) {
                    return Hit::Plate(i);
                }
                return Hit::Name(i);
            }
            if pinned && l.output.is_some_and(|r| r.contains(lp)) {
                return Hit::OutputSel(i);
            }
            for sec in &l.sections {
                if l.is_pinned(sec.id) == pinned
                    && sec.id != SectionId::Name
                    && sec.header.contains(q)
                {
                    return Hit::Header(sec.id);
                }
            }
            if !pinned
                && let Some(h) = insert_hit(
                    &l.insert_slots,
                    &s.insert_bypass,
                    s.inserts.len(),
                    s.insert_scroll,
                    q,
                    Target::Strip(i),
                )
            {
                return h;
            }
            if let Some(c) = l
                .controls
                .iter()
                .position(|c| l.is_pinned(c.section) == pinned && c.rect.contains(q))
            {
                return Hit::Ctrl(Target::Strip(i), c);
            }
            return Hit::Empty;
        }
        Hit::Empty
    }

    // ------------------------------------------------------------------ sync

    fn cache_id(&mut self, key: &DeviceKey) -> u64 {
        if let Some(id) = self.cache_ids.get(key) {
            return *id;
        }
        let id = CACHE_BASE + self.next_cache * 2;
        self.next_cache += 1;
        self.cache_ids.insert(key.clone(), id);
        id
    }

    /// Sets the values the strips show instead of the stored ones: the automation at the
    /// playhead, by `(device, param key)` (see [`atomik_model::RackDoc::automation_values_at`]).
    /// The next [`Self::sync`] re-records only the strips whose displayed values changed.
    /// Returns whether the set changed.
    pub fn set_shown_values(&mut self, shown: &atomik_model::ShownValues) -> bool {
        if &self.shown == shown {
            return false;
        }
        self.shown.clone_from(shown);
        self.synced_rev = None;
        self.repaint = true;
        true
    }

    /// The value the control of `param` on strip device `device` shows now (a channel, a bus or
    /// the master), `None` for a device or param the view does not know.
    pub fn shown_value(&self, device: &DeviceKey, param: &str) -> Option<f32> {
        let s = self
            .strips
            .iter()
            .chain(self.master.as_ref())
            .find(|s| &s.key == device)?;
        Some(s.value(s.desc?.param_by_key(param)?))
    }

    /// Whether the control of `param` on strip device `device` is marked as automated.
    pub fn is_automated(&self, device: &DeviceKey, param: &str) -> bool {
        self.strips
            .iter()
            .chain(self.master.as_ref())
            .find(|s| &s.key == device)
            .is_some_and(|s| s.automated.iter().any(|k| k == param))
    }

    /// Tells the view the revision ([`atomik_model::Document::revision`]) of the document the
    /// next `paint` gets, so the paint can skip its sync while the revision is the one the view
    /// last synced at and nothing was set on the view since (every setter and event that can
    /// change what a sync reads marks the view out of date; meters, scrolling and repaint
    /// requests do not). The host sets it right before the call and clears it right after: a stale
    /// number would hide a change. `None` (the default) syncs every time.
    pub fn set_doc_revision(&mut self, revision: Option<u64>) {
        self.doc_rev = revision;
    }

    /// How many times the view read the document, through `sync`, `handle`, `command` or `paint`
    /// (a diagnostic for tests and benches).
    pub fn sync_count(&self) -> u64 {
        self.syncs
    }

    /// Updates the view from the document. Emits nothing; cheap when nothing changed.
    pub fn sync(&mut self, doc: &RackDoc, registry: &Registry) {
        self.synced_rev = None;
        self.syncs += 1;
        // The strips show the value an automation lane gives a param (see `set_shown_values`).
        let automated = doc.automated_params();
        let view = doc.view_with_shown(&self.shown);
        self.sync_in(&view, &automated, registry);
    }

    fn sync_in(
        &mut self,
        doc: &RackDoc,
        automated: &std::collections::BTreeSet<(DeviceKey, String)>,
        registry: &Registry,
    ) {
        let console = &doc.console;
        let desc_of = |key: &DeviceKey| {
            doc.device(key)
                .and_then(|d| registry.get(&d.type_id))
                .map(|f| f.descriptor)
        };
        let param_on = |key: &DeviceKey, param: &str| {
            let (Some(d), Some(desc)) = (doc.device(key), desc_of(key)) else {
                return false;
            };
            desc.param_by_key(param)
                .is_some_and(|p| widget::current_value(d, p) >= (p.min + p.max) / 2.0)
        };
        let strip_keys = || {
            console
                .channels
                .iter()
                .map(|c| &c.channel)
                .chain(console.buses.iter().map(|b| &b.bus))
        };
        let any_solo = strip_keys().any(|k| param_on(k, "solo"));
        let any_mute = strip_keys().any(|k| param_on(k, "mute"));
        // Who is silenced by a solo follows the routing (buses on a soloed path stay audible).
        let silence: BTreeMap<DeviceKey, bool> = if any_solo {
            doc.solo_silence(registry).into_iter().collect()
        } else {
            BTreeMap::new()
        };
        if any_solo != self.any_solo || any_mute != self.any_mute {
            self.any_solo = any_solo;
            self.any_mute = any_mute;
            self.repaint = true;
        }
        self.compensation = console.compensation;
        self.sample_rate = doc.sample_rate.max(1);

        // Strip list (channels, then buses), keeping existing views (and their caches) by key.
        let order: Vec<&DeviceKey> = strip_keys().collect();
        let n_channels = console.channels.len();
        let same = self.strips.len() == order.len()
            && self.n_channels == n_channels
            && self.strips.iter().zip(&order).all(|(s, k)| &s.key == *k);
        if !same {
            let mut old: Vec<StripView> = std::mem::take(&mut self.strips);
            for k in &order {
                let view = match old.iter().position(|s| &s.key == *k) {
                    Some(i) => old.swap_remove(i),
                    None => {
                        let id = self.cache_id(k);
                        StripView::new((*k).clone(), id)
                    }
                };
                self.strips.push(view);
            }
            self.n_channels = n_channels;
            self.meters
                .retain(|k, _| order.contains(&k) || console.master.as_ref() == Some(k));
            self.selection.retain(|k| order.contains(&k));
            if self.anchor.as_ref().is_some_and(|a| !order.contains(&a)) {
                self.anchor = None;
            }
            if self
                .rename
                .as_ref()
                .is_some_and(|r| r.vca.is_none() && !order.contains(&&r.strip))
            {
                self.rename = None;
            }
            self.drag = Drag::None;
            self.focus = None;
            self.rename = None;
            self.repaint = true;
        }
        // The VCA strips (one per group), and the strip a rename or selection named going away.
        let neutral = self.st.base.text_muted;
        let master = console.master.as_ref();
        let vcas: Vec<VcaView> = console
            .vcas
            .iter()
            .map(|g| {
                let lanes = atomik_model::VcaLaneKind::ALL.map(|kind| {
                    master.is_some_and(|m| {
                        automated.contains(&(m.clone(), atomik_model::vca_lane_key_of(g.id, kind)))
                    })
                });
                VcaView {
                    lane: lanes.contains(&true),
                    lanes,
                    ..VcaView::of(g, neutral)
                }
            })
            .collect();
        let vcas = cv::nest_order(vcas);
        if vcas != self.vca_all {
            self.vca_all = vcas;
            self.vcas = self.visible_vcas();
            if self
                .rename
                .as_ref()
                .and_then(|r| r.vca)
                .is_some_and(|id| !self.vcas.iter().any(|v| v.id == id))
            {
                self.rename = None;
            }
            self.repaint = true;
        }
        // The snapshot chips, the compare, and what the current snapshot would skip.
        let snaps = cs::views(doc, registry);
        let compare = console.compare.as_ref().map(|c| CompareView {
            snapshot: c.snapshot,
            on_snapshot: c.on_snapshot,
            strip: c.strip.is_some(),
        });
        self.compare_strip = console.compare.as_ref().and_then(|c| c.strip.clone());
        let notes = cs::current(&snaps, compare, self.snap_hint)
            .map_or_else(Vec::new, |id| doc.snapshot_notes(id));
        if snaps != self.snaps || compare != self.compare || notes != self.snap_notes {
            self.snaps = snaps;
            self.compare = compare;
            self.snap_notes = notes;
            self.reveal_current_snapshot();
            if self
                .rename
                .as_ref()
                .and_then(|r| r.snapshot)
                .is_some_and(|id| !self.snaps.iter().any(|s| s.id == id))
            {
                self.rename = None;
            }
            self.repaint = true;
        }
        let generation = self.generation;
        // A bus shows its device's colour when it has one (set from its name plate).
        let cable = self.st.base.cable_cv;
        let bus_accent = |k: &DeviceKey| {
            doc.device(k)
                .and_then(|d| d.color)
                .map_or(cable, |[r, g, b]| Color::from_rgb8(r, g, b))
        };
        for (i, s) in self.strips.iter_mut().enumerate() {
            let key = s.key.clone();
            // A param a macro drives shows the value the macro gives it.
            let device = doc.device_with_driven_values(registry, &key);
            s.driven = doc.driven_params(&key);
            s.automated = automated_of(automated, &key);
            s.desc = desc_of(&key);
            s.locked = console.is_locked(&key);
            if let Some(c) = console.channels.get(i) {
                let source = c.source.as_ref().and_then(|k| doc.device(k));
                // A second channel of one source (a drum pad's own channel) shows its own name.
                let extra = c.source.is_some()
                    && console.channels[..i].iter().any(|o| o.source == c.source);
                let shown = source.filter(|_| !extra).or(device.as_ref());
                s.name = shown.map_or_else(|| c.channel.0.clone(), |d| d.name.clone());
                s.name_device = shown.map_or_else(|| key.clone(), |d| d.key.clone());
                s.accent = source
                    .or(device.as_ref())
                    .map_or(self.st.base.text_muted, |d| self.st.base.accent_for(d));
                // A track with no colour of its own shows the colour of its folder.
                if let Some(src) = &c.source
                    && source.is_some_and(|d| d.color.is_none())
                    && let Some([cr, cg, cb]) = doc.song.shown_color(src)
                {
                    s.accent = Color::from_rgb8(cr, cg, cb);
                }
                s.source = c.source.clone();
                s.has_track = c
                    .source
                    .as_ref()
                    .is_some_and(|k| doc.song.track(k).is_some());
                s.caption = format!("CH {}", i + 1);
            } else if let Some(b) = console.buses.get(i - n_channels) {
                s.name = b.name.clone();
                s.name_device = key.clone();
                s.accent = bus_accent(&key);
                s.caption = format!("BUS {}", i - n_channels + 1);
            }
            s.output = output_label(doc, &key);
            s.output_off = matches!(
                output_dest(doc, &key),
                OutputDest::AudioIo(n) if pair_off(doc, n) != PairOff::None
            );
            s.output_color = match output_dest(doc, &key) {
                OutputDest::Bus(b) => Some(bus_accent(&b)),
                _ => None,
            };
            s.vca_id = console.vca_of(&key).map(|g| g.id);
            s.vca = console
                .vca_of(&key)
                .map(|g| (g.color.map_or(neutral, cv::color_of), g.level_db));
            s.selected = self.selection.contains(&key);
            s.latency = self.latencies.get(&key).copied();
            s.device = device;
            s.silenced = silence.get(&key).copied().unwrap_or(false);
            let was = s.inserts.len();
            s.inserts = chain_names(doc, registry, &key);
            s.insert_scroll = next_insert_scroll(s.insert_scroll, was, s.inserts.len());
            (s.insert_bypass, s.bypass_all) = bypass_view(doc, registry, &key, &s.inserts);
            let mut extra = vec![
                s.caption.clone(),
                s.output.clone(),
                format!("{}", s.selected),
                format!("{:?}", s.vca),
                format!("{:?} {:?}", s.insert_bypass, s.bypass_all),
                format!("{:?}", s.driven),
                format!("{:?}", s.automated),
                format!("{}", s.insert_scroll),
                format!("{:?} {}", s.source, s.has_track),
                format!("{:?} {}", s.output_color, s.output_off),
                format!("{}", s.locked),
            ];
            extra.extend(chain_sig(&s.inserts));
            let sig = Sig {
                device: s.device.clone(),
                name: s.name.clone(),
                accent: s.accent,
                latency: s.latency,
                silenced: s.silenced,
                extra,
                generation,
            };
            if s.sig.as_ref() != Some(&sig) {
                self.repaint = true;
            }
            s.update(sig);
        }

        // Master.
        match &console.master {
            Some(k) => {
                if self.master.as_ref().is_none_or(|m| &m.key != k) {
                    let id = self.cache_id(k);
                    self.master = Some(StripView::new(k.clone(), id));
                    self.repaint = true;
                }
                let names: Vec<String> = console
                    .returns
                    .iter()
                    .map(|r| {
                        r.as_ref().map_or_else(String::new, |k| {
                            doc.device(k)
                                .map_or_else(|| k.0.clone(), |d| d.name.clone())
                        })
                    })
                    .collect();
                let desc = desc_of(k);
                let accent = self.st.base.highlight;
                let flags = vec![format!("{any_solo} {any_mute}")];
                if let Some(m) = &mut self.master {
                    m.device = doc.device_with_driven_values(registry, k);
                    m.driven = doc.driven_params(k);
                    m.automated = automated_of(automated, k);
                    m.locked = console.is_locked(k);
                    m.desc = desc;
                    m.name = "MASTER".into();
                    m.accent = accent;
                    let was = m.inserts.len();
                    m.inserts = chain_names(doc, registry, k);
                    m.insert_scroll = next_insert_scroll(m.insert_scroll, was, m.inserts.len());
                    (m.insert_bypass, m.bypass_all) = bypass_view(doc, registry, k, &m.inserts);
                    let mut extra = names.clone();
                    extra.push(format!("{}", m.selected));
                    extra.push(format!("{:?} {:?}", m.insert_bypass, m.bypass_all));
                    extra.push(format!("{}", m.insert_scroll));
                    extra.push(format!("{:?}", m.driven));
                    extra.push(format!("{:?}", m.automated));
                    extra.push(format!("{}", m.locked));
                    extra.extend(flags);
                    extra.extend(chain_sig(&m.inserts));
                    let sig = Sig {
                        device: m.device.clone(),
                        name: m.name.clone(),
                        accent,
                        latency: None,
                        silenced: false,
                        extra,
                        generation,
                    };
                    if m.sig.as_ref() != Some(&sig) {
                        self.repaint = true;
                    }
                    m.update(sig);
                }
                self.return_names = names;
            }
            None => {
                if self.master.take().is_some() {
                    self.repaint = true;
                }
            }
        }
        self.relayout();
        self.clamp_scroll();
    }

    fn relayout(&mut self) {
        let h = self.area_height();
        let types: Vec<&'static DeviceDescriptor> = {
            let mut v: Vec<&'static DeviceDescriptor> = Vec::new();
            for d in self.strips.iter().filter_map(|s| s.desc) {
                if !v.iter().any(|x| x.type_id == d.type_id) {
                    v.push(d);
                }
            }
            v
        };
        let master_type = self.master.as_ref().and_then(|m| m.desc);
        let stale = (h - self.layout_height).abs() > 1e-9
            || types.len() != self.layouts.len()
            || types
                .iter()
                .zip(&self.layouts)
                .any(|(d, (t, _))| d.type_id != *t)
            || master_type.is_some() != self.master_layout.is_some();
        if !stale {
            return;
        }
        self.layout_height = h;
        self.layouts = types
            .iter()
            .map(|d| (d.type_id, cl::strip_layout(d, self.folds, h)))
            .collect();
        self.master_layout = master_type.map(|d| cl::master_layout(d, h));
        self.generation += 1;
        let generation = self.generation;
        for s in self.strips.iter_mut().chain(self.master.iter_mut()) {
            if let Some(mut sig) = s.sig.clone() {
                sig.generation = generation;
                s.update(sig);
            }
        }
        self.clamp_scroll();
        self.repaint = true;
    }

    // ------------------------------------------------------------------ events

    /// Handles one event and returns what the app must do. Calls [`Self::sync`] first.
    /// `Resize` is ignored (use [`Self::set_bounds`]).
    pub fn handle(&mut self, event: &UiEvent, doc: &RackDoc, registry: &Registry) -> Vec<UiAction> {
        self.synced_rev = None;
        self.sync(doc, registry);
        let mut out = Vec::new();
        match event {
            UiEvent::ScaleChanged(s) => self.set_scale(*s),
            UiEvent::Resize(_)
            | UiEvent::ModifiersChanged { .. }
            | UiEvent::FileHover { .. }
            | UiEvent::FileHoverCancel
            | UiEvent::FileDrop { .. } => {}
            UiEvent::PointerMove { pos, modifiers } => {
                self.pointer_move(*pos, *modifiers, &mut out)
            }
            UiEvent::PointerDown {
                pos,
                button,
                clicks,
                modifiers,
            } => self.pointer_down(*pos, *button, *clicks, *modifiers, doc, registry, &mut out),
            UiEvent::PointerUp { pos, modifiers, .. } => {
                self.pointer_up(*pos, *modifiers, &mut out)
            }
            UiEvent::PointerLeave => {
                if let Some(m) = &mut self.menu {
                    m.list.hover = None;
                    self.repaint = true;
                }
            }
            UiEvent::Wheel {
                delta,
                pos,
                modifiers,
            } => self.wheel(*delta, *pos, *modifiers, &mut out),
            UiEvent::Key {
                key,
                modifiers,
                pressed: true,
            } => self.key(key, *modifiers, &mut out),
            UiEvent::Ime(ime) => {
                if let Some(r) = &mut self.rename {
                    r.field.handle_ime(ime);
                    self.repaint = true;
                }
            }
            UiEvent::Key { .. } => {}
        }
        out
    }

    /// The macro (0-based) that drives `param` of the strip `t`.
    fn driven_by(&self, t: Target, param: &str) -> Option<u8> {
        self.view_of(t)?
            .driven
            .iter()
            .find(|(p, _)| p == param)
            .map(|(_, m)| *m)
    }

    fn view_of(&self, t: Target) -> Option<&StripView> {
        match t {
            Target::Strip(i) => self.strips.get(i),
            Target::Master => self.master.as_ref(),
        }
    }

    fn ctrl_of(&self, t: Target, c: usize) -> Option<(&PlacedCtrl, &'static ParamDescriptor, f32)> {
        let v = self.view_of(t)?;
        let desc = v.desc?;
        let pc = match t {
            Target::Strip(_) => self.layout_of(v.desc)?.controls.get(c)?,
            Target::Master => self.master_layout.as_ref()?.controls.get(c)?,
        };
        let p: &'static ParamDescriptor = desc.params.iter().find(|p| p.key == pc.param)?;
        Some((pc, p, v.value(p)))
    }

    fn set_param(
        &self,
        t: Target,
        param: &str,
        value: f32,
        merge: Option<u64>,
    ) -> Option<UiAction> {
        let v = self.view_of(t)?;
        // A switch of a selected strip is set on every selected strip (one undo step).
        if gang::is_switch(param) {
            let members = self.gang_members(t, param);
            if !members.is_empty() {
                let members: Vec<GangMember> = members
                    .into_iter()
                    .filter(|m| {
                        // A strip that is soloed cannot be muted by a click.
                        param != "mute"
                            || self
                                .strips
                                .iter()
                                .find(|s| s.key == m.key)
                                .is_none_or(|s| !s.on("solo"))
                    })
                    .collect();
                let values = vec![value; members.len()];
                return Some(Self::gang_batch(&members, &values, param, merge));
            }
        }
        Some(UiAction::Command(Command::SetParam {
            key: v.key.clone(),
            param: param.to_string(),
            value,
            merge,
        }))
    }

    /// The strips an edit of `param` on strip `t` also moves: the selected strips that have the
    /// param and no macro driving it, with the value each has now. Empty when the edit is of
    /// one strip: `t` is not a selected strip, nothing else is selected, the param is not ganged
    /// or only `t` qualifies.
    fn gang_members(&self, t: Target, param: &str) -> Vec<GangMember> {
        let Target::Strip(i) = t else {
            return Vec::new();
        };
        let Some(key) = self.strips.get(i).map(|s| &s.key) else {
            return Vec::new();
        };
        if !gang::is_ganged(param) {
            return Vec::new();
        }
        // A strip of a multiple selection takes the selection along; with link faders on, any
        // other strip of a VCA group takes its group along (levels only).
        let selected = self.selection.len() >= 2 && self.selection.contains(key);
        let linked = if !selected && self.link_faders && gang::is_level(param) {
            self.strips.get(i).and_then(|s| s.vca_id)
        } else {
            None
        };
        if !selected && linked.is_none() {
            return Vec::new();
        }
        let members: Vec<GangMember> = self
            .strips
            .iter()
            .filter(|s| {
                if selected {
                    self.selection.contains(&s.key)
                } else {
                    s.vca_id == linked
                }
            })
            .filter(|s| !s.driven.iter().any(|(p, _)| p == param))
            .filter_map(|s| {
                let p = s.desc?.params.iter().find(|p| p.key == param)?;
                Some(GangMember {
                    key: s.key.clone(),
                    p,
                    start: s.value(p),
                })
            })
            .collect();
        if members.len() > 1 && members.iter().any(|m| &m.key == key) {
            members
        } else {
            Vec::new()
        }
    }

    /// One `Batch` setting `param` of every member to its value; with a merge id the batch is
    /// a step of a drag (see `atomik_model::Document`).
    fn gang_batch(
        members: &[GangMember],
        values: &[f32],
        param: &str,
        merge: Option<u64>,
    ) -> UiAction {
        UiAction::Command(Command::Batch(
            members
                .iter()
                .zip(values)
                .map(|(m, v)| Command::SetParam {
                    key: m.key.clone(),
                    param: param.to_string(),
                    value: *v,
                    merge,
                })
                .collect(),
        ))
    }

    fn mute_blocked(&self, t: Target, param: &str) -> bool {
        param == "mute"
            && matches!(t, Target::Strip(_))
            && self.view_of(t).is_some_and(|v| v.on("solo"))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "the press, its modifiers and the document the strip reads"
    )]
    fn pointer_down(
        &mut self,
        pos: Point,
        button: PointerButton,
        clicks: u8,
        modifiers: Modifiers,
        doc: &RackDoc,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        self.pointer = pos;
        self.repaint = true;
        self.notice = None;
        let hit = self.hit(pos);
        if self.menu.is_some() {
            match hit {
                Hit::Menu(i) => self.choose_menu(i, out),
                Hit::MenuArea => return,
                _ => {}
            }
            self.menu = None;
            return;
        }
        // A click on the name being edited keeps editing; a click anywhere else commits it.
        if let Some(r) = &self.rename {
            let editing = self.strips.iter().position(|s| s.key == r.strip);
            if editing.is_some() && hit == Hit::Name(editing.unwrap_or(0)) {
                self.field_press(pos, clicks, modifiers, button);
                return;
            }
            let group = r
                .vca
                .and_then(|id| self.vcas.iter().position(|v| v.id == id));
            if group.is_some_and(|g| hit == Hit::Vca(g, VcaPart::Plate)) {
                self.field_press(pos, clicks, modifiers, button);
                return;
            }
            let chip = r
                .snapshot
                .and_then(|id| self.snaps.iter().position(|s| s.id == id));
            if chip.is_some_and(|c| hit == Hit::Snap(c)) {
                self.field_press(pos, clicks, modifiers, button);
                return;
            }
            self.finish_rename(true, out);
        }
        if button == PointerButton::Middle {
            self.drag = Drag::Pan { last: pos };
            return;
        }
        // A locked strip takes no edit: its controls, inserts and pickers do not react.
        if button == PointerButton::Primary
            && let Hit::Ctrl(t, _)
            | Hit::Insert(t, _)
            | Hit::InsertRemove(t, _)
            | Hit::InsertBypass(t, _) = &hit
            && let Some(v) = self.view_of(*t).filter(|v| v.locked)
        {
            self.notice = Some(format!("Channel {} is locked", v.name));
            self.notice_kind = crate::paint::NoticeKind::Error;
            return;
        }
        match (hit, button) {
            (Hit::Lock(i), PointerButton::Primary) => {
                if let Some(key) = self.strips.get(i).map(|s| s.key.clone()) {
                    self.toggle_lock(key, out);
                }
            }
            (Hit::MasterLock, PointerButton::Primary) => {
                if let Some(key) = self.master.as_ref().map(|m| m.key.clone()) {
                    self.toggle_lock(key, out);
                }
            }
            (Hit::Button(b), PointerButton::Primary) => {
                self.press_button(b, pos, doc, registry, out)
            }
            (Hit::Header(id), PointerButton::Primary) => {
                let folded = self.folds.is_folded(id);
                self.set_folded(id, !folded);
            }
            (Hit::Name(i), PointerButton::Primary) => {
                if clicks >= 2 {
                    self.begin_rename_at(i);
                    return;
                }
                self.drag = Drag::Move {
                    strip: i,
                    start_x: pos.x,
                    x: pos.x,
                };
            }
            (
                Hit::Name(i) | Hit::Plate(i) | Hit::Jump(i, _) | Hit::Lock(i),
                PointerButton::Secondary,
            ) => self.open_strip_menu(i, pos, doc),
            (Hit::Plate(i), PointerButton::Primary) => {
                if i >= self.n_channels {
                    if let Some(bus) = self.strips.get(i).map(|s| s.key.clone()) {
                        out.push(UiAction::PickColor(ColorTarget::Devices(vec![bus])));
                    }
                } else if let Some(source) = self.strips.get(i).and_then(|s| s.source.clone()) {
                    out.push(UiAction::PickColor(ColorTarget::Tracks(vec![source])));
                }
            }
            (Hit::Jump(i, to), PointerButton::Primary) => {
                if let Some(source) = self.strips.get(i).and_then(|s| s.source.clone()) {
                    out.push(UiAction::Select(source));
                    if to == Jump::Seq {
                        out.push(UiAction::RunCommand {
                            id: "rack.go_to_track".to_owned(),
                            arg: None,
                        });
                    }
                }
            }
            (Hit::SnapArrow(left), PointerButton::Primary) => {
                self.scroll_snapshots(if left { -1 } else { 1 })
            }
            (Hit::Snap(i), PointerButton::Primary) => self.snap_down(i, clicks, doc, registry, out),
            (Hit::Snap(i), PointerButton::Secondary) => {
                self.open_snapshot_menu(i, pos, doc, registry)
            }
            (Hit::Vca(i, VcaPart::Plate), PointerButton::Secondary) => self.open_vca_menu(i, pos),
            (Hit::Vca(i, part), PointerButton::Primary) => self.vca_down(i, part, clicks, out),
            (Hit::OutputSel(i), PointerButton::Primary) => self.open_output_menu(i, pos, doc),
            (Hit::PeakReset, PointerButton::Primary) => self.reset_peaks(),
            (Hit::Meter(i), PointerButton::Primary) => {
                if let Some(key) = self.strips.get(i).map(|s| s.key.clone()) {
                    out.push(UiAction::MeterButton {
                        device: key,
                        kind: MeterKind::Spectrum,
                        toggle: true,
                    });
                }
            }
            (Hit::MasterMeter, PointerButton::Primary) => {
                if let Some(key) = self.master.as_ref().map(|m| m.key.clone()) {
                    out.push(UiAction::MeterButton {
                        device: key,
                        kind: MeterKind::Spectrum,
                        toggle: true,
                    });
                }
            }
            (Hit::Meter(i), PointerButton::Secondary) => {
                if let Some(key) = self.strips.get(i).map(|s| s.key.clone()) {
                    self.open_meter_menu(key, pos);
                }
            }
            (Hit::MasterMeter, PointerButton::Secondary) => {
                if let Some(key) = self.master.as_ref().map(|m| m.key.clone()) {
                    self.open_meter_menu(key, pos);
                }
            }
            (Hit::MasterName, PointerButton::Primary) => self.select_master(),
            (Hit::MasterName, PointerButton::Secondary) => {
                self.select_master();
                let items = vec![
                    (
                        "Show spectrum".to_string(),
                        MenuItem::Run("mixer.show_spectrum"),
                    ),
                    (
                        "Show phase meter".to_string(),
                        MenuItem::Run("mixer.show_phase_meter"),
                    ),
                ];
                let origin = self.menu_origin(pos, items.len());
                self.menu = Some(Menu::plain(items, origin));
            }
            (Hit::Insert(t, slot), PointerButton::Primary) => {
                let filled = self.view_of(t).is_some_and(|v| slot < v.inserts.len());
                if filled {
                    // A press on a filled row selects its effect, unless it travels: then it
                    // reorders the chain.
                    self.drag = Drag::Insert {
                        target: t,
                        slot,
                        start_y: pos.y,
                        y: pos.y,
                    };
                } else {
                    self.insert_click(t, slot, pos, doc, registry, out)
                }
            }
            (Hit::InsertEdit(t, slot), PointerButton::Primary) => {
                if let Some(v) = self.view_of(t)
                    && let Some((effect, _)) = v.inserts.get(slot)
                {
                    out.push(UiAction::EditInsert(effect.clone()));
                }
            }
            (Hit::InsertRemove(t, slot), PointerButton::Primary) => {
                if let Some(v) = self.view_of(t) {
                    out.push(UiAction::Command(Command::Console(
                        ConsoleCommand::SetInsert {
                            channel: v.key.clone(),
                            slot,
                            effect: None,
                        },
                    )));
                }
            }
            (Hit::Picker(slot), PointerButton::Primary) => {
                self.open_return_menu(slot, pos, doc, registry);
            }
            (Hit::InsertBypass(t, slot), PointerButton::Primary) => {
                if let Some(v) = self.view_of(t)
                    && let Some((effect, _)) = v.inserts.get(slot)
                    && let Some(Some(on)) = v.insert_bypass.get(slot)
                {
                    out.push(UiAction::Command(Command::SetParam {
                        key: effect.clone(),
                        param: "bypass".into(),
                        value: if *on { 0.0 } else { 1.0 },
                        merge: None,
                    }));
                }
            }
            (Hit::Ctrl(t, c), PointerButton::Primary) if self.is_bypass_all(t, c) => {
                self.press_bypass_all(t, c, doc, registry, out);
            }
            (Hit::Ctrl(t, c), _) => self.ctrl_down(t, c, button, clicks, modifiers, out),
            _ => {}
        }
    }

    /// Locks the strip `key`, or unlocks it when it is locked, with the other selected strips when
    /// it is one of them (one undo step).
    fn toggle_lock(&mut self, key: DeviceKey, out: &mut Vec<UiAction>) {
        let on = !self
            .strips
            .iter()
            .chain(self.master.as_ref())
            .find(|s| s.key == key)
            .is_some_and(|s| s.locked);
        let strips = if self.selection.contains(&key) {
            self.selected_strips()
        } else {
            vec![key]
        };
        out.push(UiAction::Command(Command::Console(
            ConsoleCommand::SetLocked { strips, locked: on },
        )));
    }

    /// Whether control `c` of `t` is the bypass-all switch of the inserts.
    fn is_bypass_all(&self, t: Target, c: usize) -> bool {
        self.ctrl_of(t, c)
            .is_some_and(|(pc, _, _)| pc.param == "insert.bypass")
    }

    /// The bypass-all switch: bypasses every effect of the chain (each keeps its delay
    /// compensation), or restores them all, in one undo step. Without a chain to bypass it is
    /// the strip's own `insert.bypass` param, as before.
    fn press_bypass_all(
        &mut self,
        t: Target,
        c: usize,
        doc: &RackDoc,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        let Some(key) = self.view_of(t).map(|v| v.key.clone()) else {
            return;
        };
        let Some(state) = inserts_bypassed(doc, registry, &key) else {
            if let Some((_, p, value)) = self.ctrl_of(t, c) {
                let next = widget::toggled(p, value);
                out.extend(self.set_param(t, "insert.bypass", next, None));
            }
            return;
        };
        let mut commands = bypass_inserts_commands(doc, registry, &key, !state);
        match commands.len() {
            0 => {}
            1 => out.push(UiAction::Command(commands.remove(0))),
            _ => out.push(UiAction::Command(Command::Batch(commands))),
        }
    }

    fn press_button(
        &mut self,
        b: ConsoleButton,
        pos: Point,
        doc: &RackDoc,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        match b {
            ConsoleButton::FoldAll => {
                let fold = self.folds.any_unfolded();
                self.set_all_folded(fold);
            }
            ConsoleButton::AddChannel => self.open_add_menu(pos, doc, registry),
            ConsoleButton::Compensation => out.push(UiAction::Command(Command::Console(
                ConsoleCommand::SetCompensation(!doc.console.compensation),
            ))),
            ConsoleButton::Arrange => out.push(UiAction::ToggleConsole),
            ConsoleButton::Maximise => out.push(UiAction::MaximiseConsole),
            ConsoleButton::ClearSolos => {
                out.push(UiAction::Command(Command::Console(
                    ConsoleCommand::ClearSolos,
                )));
            }
            ConsoleButton::ClearMutes => {
                out.push(UiAction::Command(Command::Console(
                    ConsoleCommand::ClearMutes,
                )));
            }
            ConsoleButton::Mono => out.push(UiAction::RunCommand {
                id: "mixer.lens_mono".into(),
                arg: None,
            }),
            ConsoleButton::StoreSnapshot => out.push(UiAction::Command(Command::Console(
                ConsoleCommand::StoreSnapshot {
                    name: doc.console.default_snapshot_name(),
                },
            ))),
            ConsoleButton::Compare => {
                // The snapshot being compared with, else the current one, else the first.
                let target = self
                    .compare
                    .map(|c| c.snapshot)
                    .or_else(|| cs::current(&self.snaps, None, self.snap_hint))
                    .or_else(|| self.snaps.first().map(|s| s.id));
                if let Some(id) = target {
                    out.push(UiAction::Command(Command::Console(
                        ConsoleCommand::Compare { id },
                    )));
                }
            }
            ConsoleButton::EndCompare => out.push(UiAction::Command(Command::Console(
                ConsoleCommand::EndCompare,
            ))),
        }
    }

    /// A press on snapshot chip `i`: a click recalls it (nothing to do when the mix already is
    /// that snapshot and no compare is on), a double-click edits its name.
    fn snap_down(
        &mut self,
        i: usize,
        clicks: u8,
        doc: &RackDoc,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        let Some(s) = self.snaps.get(i) else { return };
        if clicks >= 2 {
            self.begin_rename_snapshot(s.id);
            return;
        }
        let id = s.id;
        if self.compare.is_none() && doc.snapshot_matches(id, registry, SnapshotScope::ALL) {
            return;
        }
        out.push(UiAction::Command(Command::Console(
            ConsoleCommand::RecallSnapshot {
                id,
                scope: SnapshotScope::ALL,
            },
        )));
    }

    /// The right-click menu of snapshot chip `i`.
    fn open_snapshot_menu(&mut self, i: usize, pos: Point, doc: &RackDoc, registry: &Registry) {
        let Some(s) = self.snaps.get(i) else { return };
        let id = s.id;
        let last = self.snaps.len() - 1;
        let comparing = self.compare.is_some();
        let mut items: Vec<(String, MenuItem)> = Vec::new();
        for (label, scope) in [
            ("Recall", SnapshotScope::ALL),
            ("Recall levels only", SnapshotScope::LEVELS),
            ("Recall mutes and solos only", SnapshotScope::MUTES),
            ("Recall sends only", SnapshotScope::SENDS),
            ("Recall insert bypass only", SnapshotScope::INSERTS),
            ("Recall routing only", SnapshotScope::ROUTING),
        ] {
            if !comparing && doc.snapshot_matches(id, registry, scope) {
                items.push((format!("{label} (no change)"), MenuItem::Disabled));
            } else {
                items.push((label.to_string(), MenuItem::SnapRecall(id, scope)));
            }
        }
        items.push(("Compare with this".to_string(), MenuItem::SnapCompare(id)));
        if comparing || self.current_snapshot() == Some(id) {
            items.push(("Morph to this (no change)".to_string(), MenuItem::Disabled));
        } else {
            items.push(("Morph to this".to_string(), MenuItem::SnapMorph(id)));
        }
        items.push((
            "Update from current mix".to_string(),
            MenuItem::SnapUpdate(id),
        ));
        items.push(("Rename".to_string(), MenuItem::SnapRename(id)));
        items.push(("Edit note".to_string(), MenuItem::SnapNote(id)));
        if s.effects {
            items.push((
                "Keep only the effect bypass".to_string(),
                MenuItem::SnapEffects(id, false),
            ));
        } else {
            items.push((
                "Include the effect parameters".to_string(),
                MenuItem::SnapEffects(id, true),
            ));
        }
        // The colour steps through the palette; "No colour" clears it.
        let palette = crate::marker_edit::PALETTE;
        let next = match s
            .color
            .and_then(|c| palette.iter().position(|(_, p)| *p == c))
        {
            Some(at) => palette[(at + 1) % palette.len()],
            None => palette[0],
        };
        items.push((
            format!("Next colour ({})", next.0),
            MenuItem::SnapColor(id, Some(next.1)),
        ));
        if s.color.is_some() {
            items.push(("No colour".to_string(), MenuItem::SnapColor(id, None)));
        }
        // The markers that can recall it while the song plays (the first few, in song order).
        let bound = doc.console.snapshot(id).and_then(|s| s.marker.clone());
        for m in doc.song.markers.iter().take(8) {
            let on = bound
                .as_ref()
                .is_some_and(|b| b.eq_ignore_ascii_case(&m.name));
            if on {
                items.push((
                    format!("Stop recalling at {}", m.name),
                    MenuItem::SnapMarker(id, None),
                ));
            } else {
                items.push((
                    format!("Recall at marker {}", m.name),
                    MenuItem::SnapMarker(id, Some(m.name.clone())),
                ));
            }
        }
        if let Some(b) = bound
            .filter(|b| {
                !doc.song
                    .markers
                    .iter()
                    .any(|m| m.name.eq_ignore_ascii_case(b))
            })
            .filter(|_| doc.song.markers.len() <= 8)
        {
            items.push((
                format!("Stop recalling at {b} (no such marker)"),
                MenuItem::SnapMarker(id, None),
            ));
        }
        // The lane whose points recall snapshots as the song plays.
        if doc.snapshot_lane().is_some() {
            items.push((
                "Remove snapshot lane".to_string(),
                MenuItem::SnapLane(false),
            ));
        } else if self.master.is_some() {
            items.push(("Add snapshot lane".to_string(), MenuItem::SnapLane(true)));
        }
        if i > 0 {
            items.push(("Move left".to_string(), MenuItem::SnapMove(id, i - 1)));
        }
        if i < last {
            items.push(("Move right".to_string(), MenuItem::SnapMove(id, i + 1)));
        }
        items.push(("Delete snapshot".to_string(), MenuItem::SnapDelete(id)));
        let origin = self.menu_origin_w(pos, items.len(), SNAPSHOT_MENU_W);
        let mut menu = Menu::plain(items, origin);
        menu.list.width = SNAPSHOT_MENU_W;
        self.menu = Some(menu);
    }

    /// Starts typing the name of snapshot `id` (a double-click on its chip); the console is the
    /// text owner while it is open and Enter sends `RenameSnapshot`. Nothing happens for an unknown
    /// snapshot.
    pub fn begin_rename_snapshot(&mut self, id: u32) {
        self.synced_rev = None;
        let Some(s) = self.snaps.iter().find(|s| s.id == id) else {
            return;
        };
        self.rename = Some(RenameState {
            strip: DeviceKey(String::new()),
            target: DeviceKey(String::new()),
            bus: false,
            vca: None,
            snapshot: Some(id),
            note: false,
            field: TextField::new(&s.name, MAX_BUS_NAME_CHARS, false),
        });
        self.drag = Drag::None;
        self.menu = None;
        self.repaint = true;
    }

    /// Starts typing the note of snapshot `id`; Enter sends `SetSnapshotNote` (an empty note
    /// clears it). Nothing happens for an unknown snapshot.
    pub fn begin_edit_snapshot_note(&mut self, id: u32) {
        self.synced_rev = None;
        let Some(s) = self.snaps.iter().find(|s| s.id == id) else {
            return;
        };
        self.rename = Some(RenameState {
            strip: DeviceKey(String::new()),
            target: DeviceKey(String::new()),
            bus: false,
            vca: None,
            snapshot: Some(id),
            note: true,
            field: TextField::new(&s.note, MAX_SNAPSHOT_NOTE_CHARS, false),
        });
        self.drag = Drag::None;
        self.menu = None;
        self.repaint = true;
    }

    fn menu_origin(&self, pos: Point, rows: usize) -> Point {
        self.menu_origin_w(pos, rows, MENU_W)
    }

    /// [`Self::menu_origin`] for a menu `width` wide.
    fn menu_origin_w(&self, pos: Point, rows: usize, width: f64) -> Point {
        let h = rows.min(MENU_ROWS) as f64 * MENU_ROW + 8.0;
        let x = pos.x.min(self.bounds.x1 - width - 2.0).max(self.bounds.x0);
        let y = if pos.y + h > self.bounds.y1 {
            (pos.y - h).max(self.bounds.y0)
        } else {
            pos.y
        };
        Point::new(x, y)
    }

    fn open_add_menu(&mut self, pos: Point, doc: &RackDoc, registry: &Registry) {
        // The empty channel is always on offer, so the picker never has nothing to add.
        let mut items: Vec<(String, MenuItem)> =
            vec![("Empty Mix Channel".into(), MenuItem::EmptyChannel)];
        items.extend(
            doc.devices
                .iter()
                .filter(|d| {
                    registry
                        .get(&d.type_id)
                        .is_some_and(|f| f.descriptor.kind == DeviceKind::Instrument)
                        && !doc
                            .console
                            .channels
                            .iter()
                            .any(|c| c.source.as_ref() == Some(&d.key))
                })
                .map(|d| (d.name.clone(), MenuItem::Source(d.key.clone()))),
        );
        let origin = self.menu_origin(Point::new(pos.x, self.area_top()), items.len());
        self.menu = Some(Menu {
            slot: None,
            insert: None,
            choice: None,
            ..Menu::plain(items, origin)
        });
    }

    /// Opens the pick list of the long choice `p` (the control-room source) under its cell,
    /// listing every entry of the descriptor, the current one first in view.
    fn open_choice_menu(&mut self, t: Target, c: usize, p: &'static ParamDescriptor) {
        let Some(v) = self.view_of(t) else { return };
        let Some(rect) = self.ctrl_rect(t, c) else {
            return;
        };
        let key = v.key.clone();
        let Unit::Choice(names) = p.unit else { return };
        let items: Vec<(String, MenuItem)> = names
            .iter()
            .enumerate()
            .map(|(i, n)| ((*n).to_string(), MenuItem::Choice(i as f32)))
            .collect();
        let at = Point::new(rect.x0, rect.y1);
        let origin = self.menu_origin(at, items.len());
        self.menu = Some(Menu {
            slot: None,
            insert: None,
            choice: Some((key, p.key)),
            ..Menu::plain(items, origin)
        });
    }

    fn open_return_menu(&mut self, slot: usize, pos: Point, doc: &RackDoc, registry: &Registry) {
        let mut items = vec![("(none)".to_string(), MenuItem::Effect(None))];
        items.extend(
            doc.devices
                .iter()
                .filter(|d| {
                    registry
                        .get(&d.type_id)
                        .is_some_and(|f| f.descriptor.kind == DeviceKind::Effect)
                })
                .map(|d| (d.name.clone(), MenuItem::Effect(Some(d.key.clone())))),
        );
        let origin = self.menu_origin(pos, items.len());
        self.menu = Some(Menu {
            slot: Some(slot),
            insert: None,
            choice: None,
            ..Menu::plain(items, origin)
        });
    }

    /// A click on insert slot `slot`: a filled slot selects its effect (the rack scrolls to
    /// it), the first empty one opens the add menu.
    fn insert_click(
        &mut self,
        t: Target,
        slot: usize,
        pos: Point,
        doc: &RackDoc,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        let Some(v) = self.view_of(t) else { return };
        if let Some((effect, _)) = v.inserts.get(slot) {
            out.push(UiAction::Select(effect.clone()));
        } else if slot == v.inserts.len() && slot < INSERT_SLOTS {
            let channel = v.key.clone();
            self.open_insert_menu(channel, slot, pos, doc, registry);
        }
    }

    /// The add menu of an insert slot: a new device of each effect type, then the effect
    /// devices already in the rack that are free (not a return, a chain member or a source).
    fn open_insert_menu(
        &mut self,
        channel: DeviceKey,
        slot: usize,
        pos: Point,
        doc: &RackDoc,
        registry: &Registry,
    ) {
        let is_effect = |type_id: &str| {
            registry
                .get(type_id)
                .is_some_and(|f| f.descriptor.kind == DeviceKind::Effect)
        };
        let mut types: Vec<(&'static str, &'static str)> = registry
            .type_ids()
            .filter_map(|t| registry.get(t))
            .filter(|f| f.descriptor.kind == DeviceKind::Effect)
            .map(|f| (f.descriptor.name, f.descriptor.type_id))
            .collect();
        types.sort();
        let mut items: Vec<(String, MenuItem)> = types
            .into_iter()
            .map(|(name, t)| (format!("New {name}"), MenuItem::NewEffect(t.to_owned())))
            .collect();
        let in_chain = |k: &DeviceKey| {
            doc.console
                .channels
                .iter()
                .map(|c| &c.channel)
                .chain(doc.console.master.iter())
                .any(|c| insert_chain(doc, registry, c).contains(k))
        };
        items.extend(
            doc.devices
                .iter()
                .filter(|d| {
                    is_effect(&d.type_id)
                        && doc.console.return_slot(&d.key).is_none()
                        && doc.console.channel_of(&d.key).is_none()
                        && !in_chain(&d.key)
                })
                .map(|d| (d.name.clone(), MenuItem::Effect(Some(d.key.clone())))),
        );
        let origin = self.menu_origin(pos, items.len());
        self.menu = Some(Menu {
            slot: None,
            insert: Some((channel, slot)),
            choice: None,
            ..Menu::plain(items, origin)
        });
    }

    fn choose_menu(&mut self, i: usize, out: &mut Vec<UiAction>) {
        let Some(m) = &self.menu else { return };
        let Some((_, item)) = m.item(i).cloned() else {
            return;
        };
        let (slot, insert, choice, strip) =
            (m.slot, m.insert.clone(), m.choice.clone(), m.strip.clone());
        let is_current = m.current == Some(i);
        let new_bus_name = m.new_bus_name.clone();
        let (targets, new_vca_name) = (m.targets.clone(), m.new_vca_name.clone());
        if let (MenuItem::Choice(value), Some((key, param))) = (&item, &choice) {
            out.push(UiAction::Command(Command::SetParam {
                key: key.clone(),
                param: (*param).to_string(),
                value: *value,
                merge: None,
            }));
            return;
        }
        // A group's lanes live on the master's automation track.
        if item == MenuItem::EmptyChannel {
            self.menu = None;
            out.push(UiAction::AddEmptyChannel);
            return;
        }
        if let MenuItem::VcaLane(vca, kind, add) = &item {
            if let Some(device) = self.master.as_ref().map(|m| m.key.clone()) {
                let param = atomik_model::vca_lane_key_of(*vca, *kind);
                out.push(UiAction::Command(Command::Song(if *add {
                    atomik_model::SongCommand::AddAutomationLane { device, param }
                } else {
                    atomik_model::SongCommand::RemoveAutomationLane { device, param }
                })));
            }
            return;
        }
        // The snapshot lane lives on the master's automation track too.
        if let MenuItem::SnapLane(add) = &item {
            if let Some(device) = self.master.as_ref().map(|m| m.key.clone()) {
                let param = atomik_model::SNAPSHOT_LANE_KEY.to_owned();
                out.push(UiAction::Command(Command::Song(if *add {
                    atomik_model::SongCommand::AddAutomationLane { device, param }
                } else {
                    atomik_model::SongCommand::RemoveAutomationLane { device, param }
                })));
            }
            return;
        }
        // Routing a group to a bus is the shell's (it names the new bus).
        if let MenuItem::VcaRoute(vca, on) = &item {
            out.push(UiAction::RunCommand {
                id: if *on {
                    "mixer.route_vca"
                } else {
                    "mixer.unroute_vca"
                }
                .to_owned(),
                arg: Some(vca.to_string()),
            });
            return;
        }
        // A meter panel of the strip the meter button belongs to.
        if let MenuItem::Meter(device, kind) = &item {
            out.push(UiAction::MeterButton {
                device: device.clone(),
                kind: *kind,
                toggle: false,
            });
            return;
        }
        // A registry command the shell runs on the selection.
        if let MenuItem::Run(id) = &item {
            out.push(UiAction::RunCommand {
                id: (*id).to_owned(),
                arg: None,
            });
            return;
        }
        let cmd = match (&item, slot) {
            (MenuItem::Output(dest), _) => match &strip {
                // Choosing the destination the strip already has changes nothing.
                Some(strip) if !is_current => ConsoleCommand::SetOutput {
                    strip: strip.clone(),
                    dest: dest.clone(),
                },
                _ => return,
            },
            (MenuItem::NewBus, _) => match strip {
                Some(strip) => ConsoleCommand::RouteToNewBus {
                    strips: vec![strip],
                    name: new_bus_name,
                },
                None => return,
            },
            (MenuItem::RenameBus(bus), _) => {
                if let Some(i) = self.strips.iter().position(|s| &s.key == bus) {
                    self.menu = None;
                    self.begin_rename_at(i);
                }
                return;
            }
            (MenuItem::DeleteBus(bus), _) => ConsoleCommand::DeleteBus { bus: bus.clone() },
            (MenuItem::AssignVca(vca), _) => ConsoleCommand::AssignToVca {
                vca: *vca,
                strips: targets,
            },
            (MenuItem::NewVca, _) => ConsoleCommand::CreateVca {
                name: new_vca_name,
                members: targets,
            },
            (MenuItem::RenameVca(id), _) => {
                if let Some(i) = self.vcas.iter().position(|v| v.id == *id) {
                    self.menu = None;
                    self.begin_rename_vca(i);
                }
                return;
            }
            (MenuItem::DeleteVca(id), _) => ConsoleCommand::DeleteVca { vca: *id },
            (MenuItem::VcaParent(id, parent), _) => ConsoleCommand::SetVcaParent {
                vca: *id,
                parent: *parent,
            },
            (MenuItem::Unfollow(id), _) => ConsoleCommand::SetVcaFollow {
                vca: *id,
                folder: None,
            },
            (MenuItem::SnapRecall(id, scope), _) => ConsoleCommand::RecallSnapshot {
                id: *id,
                scope: *scope,
            },
            (MenuItem::SnapCompare(id), _) => ConsoleCommand::Compare { id: *id },
            (MenuItem::SnapUpdate(id), _) => ConsoleCommand::UpdateSnapshot { id: *id },
            (MenuItem::SnapMorph(id), _) => {
                self.menu = None;
                out.push(UiAction::RunCommand {
                    id: "mixer.morph_snapshot".to_owned(),
                    arg: Some(id.to_string()),
                });
                return;
            }
            (MenuItem::SnapNote(id), _) => {
                self.begin_edit_snapshot_note(*id);
                return;
            }
            (MenuItem::SnapEffects(id, effects), _) => ConsoleCommand::SetSnapshotEffects {
                id: *id,
                effects: *effects,
            },
            (MenuItem::SnapColor(id, color), _) => ConsoleCommand::SetSnapshotColor {
                id: *id,
                color: *color,
            },
            (MenuItem::SnapRename(id), _) => {
                self.begin_rename_snapshot(*id);
                return;
            }
            (MenuItem::SnapMarker(id, marker), _) => ConsoleCommand::SetSnapshotMarker {
                id: *id,
                marker: marker.clone(),
            },
            (MenuItem::StripCompare(id, strip), _) => ConsoleCommand::CompareStrip {
                id: *id,
                strip: strip.clone(),
            },
            (MenuItem::SnapMove(id, to), _) => ConsoleCommand::MoveSnapshot { id: *id, to: *to },
            (MenuItem::SnapDelete(id), _) => ConsoleCommand::DeleteSnapshot { id: *id },
            (MenuItem::VcaColor(id, color), _) => ConsoleCommand::SetVcaColor {
                vca: *id,
                color: *color,
            },
            (MenuItem::SelectVca(id), _) => {
                self.menu = None;
                self.select_vca_members(*id);
                return;
            }
            (MenuItem::NewEffect(t), _) if insert.is_some() => {
                let (channel, slot) = insert.expect("checked");
                ConsoleCommand::SetInsert {
                    channel,
                    slot,
                    effect: Some(InsertEffect::New { type_id: t.clone() }),
                }
            }
            (MenuItem::Effect(Some(e)), _) if insert.is_some() => {
                let (channel, slot) = insert.expect("checked");
                ConsoleCommand::SetInsert {
                    channel,
                    slot,
                    effect: Some(InsertEffect::Existing(e.clone())),
                }
            }
            (MenuItem::Source(k), _) => ConsoleCommand::AddChannel { source: k.clone() },
            (MenuItem::Effect(e), Some(slot)) if slot < FX_SLOTS => ConsoleCommand::SetReturn {
                slot,
                effect: e.clone(),
            },
            _ => return,
        };
        out.push(UiAction::Command(Command::Console(cmd)));
    }

    /// The right-click menu of a strip's name plate: a bus has Rename and Delete bus first; every
    /// strip has the VCA entries, acting on the selection when the strip is in it (New VCA, Add to
    /// each group that would take a strip, Remove from VCA when one is in a group).
    fn open_strip_menu(&mut self, i: usize, pos: Point, doc: &RackDoc) {
        let key = self.strips[i].key.clone();
        if !self.selection.contains(&key) {
            self.click_select(i, Modifiers::NONE);
        }
        let targets: Vec<DeviceKey> = self.selected_strips();
        let mut items: Vec<(String, MenuItem)> = Vec::new();
        if i >= self.n_channels {
            items.push(("Rename".to_string(), MenuItem::RenameBus(key.clone())));
            items.push(("Delete bus".to_string(), MenuItem::DeleteBus(key.clone())));
        }
        items.push(("New VCA...".to_string(), MenuItem::NewVca));
        for g in &doc.console.vcas {
            if targets.iter().any(|t| !g.members.contains(t)) {
                items.push((
                    format!("Add to VCA {}", g.name),
                    MenuItem::AssignVca(Some(g.id)),
                ));
            }
        }
        if targets.iter().any(|t| doc.console.vca_of(t).is_some()) {
            items.push(("Remove from VCA".to_string(), MenuItem::AssignVca(None)));
        }
        // A/B of this strip alone: with the snapshot that is current, or the flip of a compare
        // that is already on it.
        let compared = self
            .compare
            .filter(|c| c.strip && self.compare_strip.as_ref() == Some(&key))
            .map(|c| c.snapshot);
        let current = compared.or_else(|| {
            self.current_snapshot()
                .filter(|id| self.compare.is_none() && doc.console.snapshot(*id).is_some())
        });
        if let Some(id) = current.filter(|id| {
            doc.console
                .snapshot(*id)
                .is_some_and(|s| s.state.devices.contains_key(&key))
        }) {
            let name = doc.console.snapshot(id).map_or("", |s| s.name.as_str());
            let label = if compared.is_some() {
                format!("Flip strip A/B ({name})")
            } else {
                format!("Compare strip with {name}")
            };
            items.push((label, MenuItem::StripCompare(id, key.clone())));
        }
        // Quick sidechain: a channel can duck under another track (the shell lists the tracks).
        if i < self.n_channels {
            for (label, id) in [
                ("Duck from...", "sequencer.duck_from"),
                ("Duck from (pre-fader)...", "sequencer.duck_from_pre"),
                ("Gentle pump", "sequencer.gentle_pump"),
                ("Remove ducking", "sequencer.remove_ducking"),
            ] {
                items.push((label.to_string(), MenuItem::Run(id)));
            }
        }
        // A meter panel of the strip, without inserting a device.
        for (label, id) in [
            ("Show spectrum", "mixer.show_spectrum"),
            ("Show phase meter", "mixer.show_phase_meter"),
        ] {
            items.push((label.to_string(), MenuItem::Run(id)));
        }
        // Sort Selected: the selected channels reordered by name, type or track order (a channel
        // strip only: a bus is not sorted).
        let channels = targets
            .iter()
            .filter(|t| {
                self.strips
                    .iter()
                    .take(self.n_channels)
                    .any(|s| &s.key == *t)
            })
            .count();
        let on_channel = i < self.n_channels;
        if on_channel && channels >= 2 {
            for (label, id) in [
                ("Sort selected by name", "mixer.sort_by_name"),
                ("Sort selected by type", "mixer.sort_by_type"),
                ("Sort selected by track order", "mixer.sort_by_track_order"),
            ] {
                items.push((label.to_string(), MenuItem::Run(id)));
            }
        } else if on_channel {
            items.push((
                "Sort selected (select two or more channels)".to_string(),
                MenuItem::Disabled,
            ));
        }
        // The channel settings commands act on the selection; the strip clicked joins it first
        // when it is not in it.
        for (label, id) in [
            ("Cut strip", "edit.cut"),
            ("Copy strip", "edit.copy"),
            ("Paste strip", "edit.paste"),
            ("Duplicate strip", "edit.duplicate"),
            ("Copy settings", "mixer.copy_settings"),
            ("Copy levels", "mixer.copy_settings_levels"),
            ("Copy sends", "mixer.copy_settings_sends"),
            ("Copy inserts", "mixer.copy_settings_inserts"),
            ("Paste settings", "mixer.paste_settings"),
            ("Lock / unlock channel", "mixer.lock_channel"),
            ("Reset channel", "mixer.reset_strip"),
            ("Clear inserts", "mixer.clear_inserts"),
            ("Create parallel channel", "mixer.create_parallel"),
            ("Delete channel", "mixer.remove_channel"),
        ] {
            items.push((label.to_string(), MenuItem::Run(id)));
        }
        let origin = self.menu_origin(pos, items.len());
        self.menu = Some(Menu {
            targets,
            new_vca_name: doc.console.default_vca_name(),
            ..Menu::plain(items, origin)
        });
    }

    /// The right-click menu of a VCA plate.
    fn open_vca_menu(&mut self, i: usize, pos: Point) {
        let Some(id) = self.vcas.get(i).map(|v| v.id) else {
            return;
        };
        let mut items: Vec<(String, MenuItem)> = vec![
            ("Rename".to_string(), MenuItem::RenameVca(id)),
            ("Select members".to_string(), MenuItem::SelectVca(id)),
        ];
        for (name, color) in crate::marker_edit::PALETTE {
            items.push((
                format!("Colour: {name}"),
                MenuItem::VcaColor(id, Some(color)),
            ));
        }
        items.push(("Colour: none".to_string(), MenuItem::VcaColor(id, None)));
        if self.master.is_some() {
            for (k, kind) in atomik_model::VcaLaneKind::ALL.into_iter().enumerate() {
                let lane = self.vcas.get(i).is_some_and(|v| v.lanes[k]);
                let word = match kind {
                    atomik_model::VcaLaneKind::Level => "Level",
                    atomik_model::VcaLaneKind::Mute => "Mute",
                    atomik_model::VcaLaneKind::Solo => "Solo",
                };
                items.push((
                    format!("{} {word} Lane", if lane { "Remove" } else { "Show" }),
                    MenuItem::VcaLane(id, kind, !lane),
                ));
            }
        }
        if self.vcas.get(i).is_some_and(|v| v.parent.is_some()) {
            items.push((
                "Take out of group".to_string(),
                MenuItem::VcaParent(id, None),
            ));
        }
        for g in &self.vca_all {
            if self.vca_can_nest(id, g.id) {
                items.push((
                    format!("Put in group {}", g.name),
                    MenuItem::VcaParent(id, Some(g.id)),
                ));
            }
        }
        let routed = self.vcas.get(i).is_some_and(|v| v.routed);
        items.push((
            if routed {
                "Stop Routing to Bus"
            } else {
                "Route to New Bus"
            }
            .to_string(),
            MenuItem::VcaRoute(id, !routed),
        ));
        if self.vcas.get(i).is_some_and(|v| v.follows) {
            items.push(("Stop following folder".to_string(), MenuItem::Unfollow(id)));
        }
        items.push(("Delete VCA".to_string(), MenuItem::DeleteVca(id)));
        let origin = self.menu_origin(pos, items.len());
        self.menu = Some(Menu::plain(items, origin));
    }

    /// A press on a part of VCA strip `i`.
    fn vca_down(&mut self, i: usize, part: VcaPart, clicks: u8, out: &mut Vec<UiAction>) {
        let Some(v) = self.vcas.get(i) else { return };
        let (id, level) = (v.id, v.level_db);
        let console = |c: ConsoleCommand| UiAction::Command(Command::Console(c));
        match part {
            VcaPart::Plate => {
                if clicks >= 2 {
                    self.begin_rename_vca(i);
                } else {
                    self.select_vca_members(id);
                }
            }
            VcaPart::Fold => self.toggle_vca_fold(id),
            VcaPart::Mute => out.push(console(ConsoleCommand::SetVcaMute {
                vca: id,
                on: !v.mute,
            })),
            VcaPart::Solo => out.push(console(ConsoleCommand::SetVcaSolo {
                vca: id,
                on: !v.solo,
            })),
            VcaPart::Readout | VcaPart::Fader if clicks >= 2 => {
                if level != 0.0 {
                    out.push(console(ConsoleCommand::SetVcaLevel {
                        vca: id,
                        db: 0.0,
                        merge: None,
                    }));
                }
            }
            VcaPart::Readout => {}
            VcaPart::Fader => {
                let ppr = (cv::vca_layout(self.area_height()).fader.height() - 16.0).max(20.0);
                let merge = self.next_merge;
                self.next_merge += 1;
                self.drag = Drag::VcaFader {
                    index: i,
                    drag: ValueDrag::new(&VCA_LEVEL, level, ppr * self.knob_range.travel()),
                    merge,
                    last: self.pointer,
                    value: level,
                };
            }
        }
    }

    /// Selects the member strips of group `id` (view state, like a click on a plate).
    fn select_vca_members(&mut self, id: u32) {
        let members: BTreeSet<DeviceKey> = self
            .strips
            .iter()
            .filter(|s| s.vca_id == Some(id))
            .map(|s| s.key.clone())
            .collect();
        self.anchor = members.iter().next().cloned();
        self.selection = members;
        self.mark_selection();
    }

    /// Starts editing the name of VCA strip `i` in place.
    fn begin_rename_vca(&mut self, i: usize) {
        let Some(v) = self.vcas.get(i) else { return };
        self.rename = Some(RenameState {
            strip: DeviceKey(String::new()),
            target: DeviceKey(String::new()),
            bus: false,
            vca: Some(v.id),
            snapshot: None,
            note: false,
            field: TextField::new(&v.name, MAX_BUS_NAME_CHARS, false),
        });
        self.drag = Drag::None;
        self.menu = None;
        self.repaint = true;
    }

    /// The output selector of strip `i`: Master, each bus that would not loop, the Audio I/O
    /// pairs (greyed with the reason when in use, switched off or beyond the project's outputs)
    /// and "New bus...". A pair with one channel off can still be chosen (the row says so); a
    /// pair with both off cannot, and its tooltip says why.
    fn open_output_menu(&mut self, i: usize, pos: Point, doc: &RackDoc) {
        let Some(strip) = self.strips.get(i).map(|s| s.key.clone()) else {
            return;
        };
        let now = output_dest(doc, &strip);
        let name_of = |k: &DeviceKey| {
            if doc.console.master.as_ref() == Some(k) {
                return "the master".to_string();
            }
            self.strips
                .iter()
                .find(|s| &s.key == k)
                .map(|s| s.name.clone())
                .or_else(|| doc.device(k).map(|d| d.name.clone()))
                .unwrap_or_else(|| k.0.clone())
        };
        let owner_of = |n: u16| {
            [2 * n - 1, 2 * n].iter().find_map(|o| {
                let socket = format!("out_{o}");
                doc.cables
                    .iter()
                    .find(|c| c.to.device.0 == INTERFACE_KEY && c.to.socket == socket)
                    .filter(|c| c.from.device != strip)
                    .map(|c| name_of(&c.from.device))
            })
        };
        let mut items: Vec<(String, MenuItem)> = Vec::new();
        let mut reasons: Vec<Option<String>> = Vec::new();
        // The row of the strip's own pair when that pair is off and so cannot be chosen.
        let mut current_off = None;
        let mut hinted = false;
        for o in output_options(doc, &strip) {
            match (&o.dest, o.avail) {
                (OutputDest::Master, _) => {
                    items.push(("Master".into(), MenuItem::Output(OutputDest::Master)))
                }
                (OutputDest::Bus(_), OutputAvail::Loop) => {}
                (OutputDest::Bus(b), _) => {
                    let name = doc
                        .console
                        .buses
                        .iter()
                        .find(|x| &x.bus == b)
                        .map_or(b.0.clone(), |x| x.name.clone());
                    items.push((name, MenuItem::Output(o.dest.clone())));
                }
                (OutputDest::AudioIo(n), OutputAvail::Available) => {
                    // A pair with both channels off is greyed and cannot be chosen (the tooltip
                    // says why); with one off it can, and the row says it will be half silent.
                    let (text, item) = match pair_off(doc, *n) {
                        PairOff::None => (pair_name(*n), MenuItem::Output(o.dest.clone())),
                        PairOff::One => (
                            crate::i18n::tf("{pair} (half off)", &[("pair", &pair_name(*n))]),
                            MenuItem::Output(o.dest.clone()),
                        ),
                        PairOff::Both => {
                            if o.dest == now {
                                current_off = Some(items.len());
                            }
                            reasons.resize(items.len(), None);
                            reasons.push(Some(
                                crate::i18n::tr(
                                    "Both channels of this pair are switched off on the Audio I/O panel: switch one on to choose it",
                                )
                                .into_owned(),
                            ));
                            (
                                crate::i18n::tf(
                                    "{pair} (off: silent)",
                                    &[("pair", &pair_name(*n))],
                                ),
                                MenuItem::Disabled,
                            )
                        }
                    };
                    items.push((text, item))
                }
                (OutputDest::AudioIo(n), OutputAvail::InUse) => {
                    let text = match owner_of(*n) {
                        Some(who) if who == "the master" => format!("{} ({who})", pair_name(*n)),
                        Some(who) => format!("{} (in use by {who})", pair_name(*n)),
                        None => format!("{} (in use)", pair_name(*n)),
                    };
                    items.push((text, MenuItem::Disabled));
                }
                (OutputDest::AudioIo(n), OutputAvail::BeyondOutputs) if !hinted => {
                    hinted = true;
                    items.push((
                        format!("{} and up: raise Outputs in Audio settings", pair_name(*n)),
                        MenuItem::Disabled,
                    ));
                }
                _ => {}
            }
        }
        items.push(("New bus...".into(), MenuItem::NewBus));
        let colors: Vec<Option<Color>> = items
            .iter()
            .map(|(_, it)| match it {
                MenuItem::Output(OutputDest::Bus(b)) => Some(
                    doc.device(b)
                        .and_then(|d| d.color)
                        .map_or(self.st.base.cable_cv, |[r, g, b]| Color::from_rgb8(r, g, b)),
                ),
                _ => None,
            })
            .collect();
        let muted: Vec<bool> = items
            .iter()
            .map(|(_, it)| {
                matches!(it, MenuItem::Output(OutputDest::AudioIo(n)) if pair_off(doc, *n) != PairOff::None)
            })
            .collect();
        let current = items
            .iter()
            .position(|(_, it)| matches!(it, MenuItem::Output(d) if *d == now))
            .or(current_off);
        let origin = self.menu_origin(pos, items.len());
        self.menu = Some(Menu {
            strip: Some(strip),
            new_bus_name: doc.console.default_bus_name(),
            current,
            colors,
            muted,
            reasons,
            ..Menu::plain(items, origin)
        });
        if let Some(m) = &mut self.menu {
            m.list.width = OUTPUT_MENU_W;
        }
    }

    // ---------------------------------------------------------------- rename and selection

    /// Starts editing the name of strip `i` in place.
    fn begin_rename_at(&mut self, i: usize) {
        let Some(s) = self.strips.get(i) else {
            return;
        };
        self.rename = Some(RenameState {
            strip: s.key.clone(),
            target: s.name_device.clone(),
            bus: i >= self.n_channels,
            vca: None,
            snapshot: None,
            note: false,
            field: TextField::new(&s.name, MAX_BUS_NAME_CHARS, false),
        });
        self.drag = Drag::None;
        self.menu = None;
        self.repaint = true;
    }

    /// Ends the rename: committing emits `RenameBus` (a bus) or `Rename` of the device the
    /// strip shows the name of (a channel) when the name changed; an empty name cancels. The
    /// model checks it; a refusal is shown by the host like any rejected command.
    fn finish_rename(&mut self, commit: bool, out: &mut Vec<UiAction>) {
        let Some(r) = self.rename.take() else { return };
        self.repaint = true;
        if !commit {
            return;
        }
        let name = r.field.text().trim();
        if let (Some(id), true) = (r.snapshot, r.note) {
            let current = self
                .snaps
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.note.as_str());
            if current.is_some_and(|c| c != name) {
                out.push(UiAction::Command(Command::Console(
                    ConsoleCommand::SetSnapshotNote {
                        id,
                        note: name.to_string(),
                    },
                )));
            }
            return;
        }
        if let Some(id) = r.snapshot {
            let current = self
                .snaps
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.name.as_str());
            if !name.is_empty() && current.is_some_and(|c| c != name) {
                out.push(UiAction::Command(Command::Console(
                    ConsoleCommand::RenameSnapshot {
                        id,
                        name: name.to_string(),
                    },
                )));
            }
            return;
        }
        if let Some(id) = r.vca {
            let current = self
                .vcas
                .iter()
                .find(|v| v.id == id)
                .map(|v| v.name.as_str());
            if !name.is_empty() && current.is_some_and(|c| c != name) {
                out.push(UiAction::Command(Command::Console(
                    ConsoleCommand::RenameVca {
                        vca: id,
                        name: name.to_string(),
                    },
                )));
            }
            return;
        }
        let current = self
            .strips
            .iter()
            .find(|s| s.key == r.strip)
            .map(|s| s.name.as_str());
        if name.is_empty() || current.is_none_or(|c| c == name) {
            return;
        }
        let name = name.to_string();
        out.push(UiAction::Command(if r.bus {
            Command::Console(ConsoleCommand::RenameBus {
                bus: r.target,
                name,
            })
        } else {
            Command::Rename {
                key: r.target,
                name,
            }
        }));
    }

    fn rename_key(&mut self, key: &Key, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        match key {
            Key::Enter => self.finish_rename(true, out),
            Key::Escape => self.finish_rename(false, out),
            _ => {
                if let Some(r) = &mut self.rename {
                    r.field.handle_key(key, modifiers);
                }
            }
        }
        self.repaint = true;
    }

    /// A click on a name plate: select the strip (Ctrl/Cmd toggles it, Shift selects the range
    /// from the last click).
    fn click_select(&mut self, strip: usize, modifiers: Modifiers) {
        let Some(key) = self.strips.get(strip).map(|s| s.key.clone()) else {
            return;
        };
        let anchor = self
            .anchor
            .as_ref()
            .and_then(|a| self.strips.iter().position(|s| &s.key == a));
        if let (true, Some(a)) = (modifiers.shift, anchor) {
            let (lo, hi) = (a.min(strip), a.max(strip));
            self.selection = self.strips[lo..=hi].iter().map(|s| s.key.clone()).collect();
        } else if modifiers.command() {
            if !self.selection.remove(&key) {
                self.selection.insert(key.clone());
            }
            self.anchor = Some(key.clone());
        } else {
            self.selection = BTreeSet::from([key.clone()]);
            self.anchor = Some(key.clone());
        }
        self.cursor = Some(key);
        self.mark_selection();
    }

    fn ctrl_down(
        &mut self,
        t: Target,
        c: usize,
        button: PointerButton,
        clicks: u8,
        modifiers: Modifiers,
        out: &mut Vec<UiAction>,
    ) {
        let Some((pc, p, value)) = self.ctrl_of(t, c) else {
            return;
        };
        let (kind, param, rect) = (pc.kind, pc.param, pc.rect);
        self.focus = Some((t, c));
        if let Some(v) = self.view_of(t) {
            out.push(UiAction::ParamTouched {
                device: v.key.clone(),
                param: param.to_owned(),
            });
        }
        // A primary click with the edit-automation role held shows the control's lane and does
        // nothing else.
        if button == PointerButton::Primary
            && self.edit_automation_click(modifiers)
            && let Some(v) = self.view_of(t)
        {
            out.push(UiAction::EditAutomation {
                device: v.key.clone(),
                param: param.to_owned(),
            });
            return;
        }
        // A param a macro drives is locked, but its right-click menu stays (Remove from Macro).
        if let Some(m) = self.driven_by(t, param)
            && button != PointerButton::Secondary
        {
            self.notice_kind = crate::paint::NoticeKind::Error;
            self.notice = Some(format!(
                "Driven by macro {}: right-click to remove it from the macro first",
                u16::from(m) + 1
            ));
            self.repaint = true;
            return;
        }
        match (kind, button) {
            (CtrlKind::Knob | CtrlKind::Slider | CtrlKind::Fader, PointerButton::Primary) => {
                if clicks >= 2 || self.reset_click(modifiers) {
                    let gang = if gang::is_level(param) {
                        self.gang_members(t, param)
                    } else {
                        Vec::new()
                    };
                    if gang.is_empty() {
                        out.extend(self.set_param(t, param, p.clamp(p.default), None));
                    } else {
                        let values: Vec<f32> =
                            gang.iter().map(|m| m.p.clamp(m.p.default)).collect();
                        out.push(Self::gang_batch(&gang, &values, param, None));
                    }
                    return;
                }
                let ppr = match kind {
                    CtrlKind::Fader => (rect.height() - 16.0).max(20.0),
                    CtrlKind::Slider => SLIDER_PIXELS_PER_RANGE,
                    _ => widget::KNOB_PIXELS_PER_RANGE,
                };
                let merge = self.next_merge;
                self.next_merge += 1;
                // A fader or a send level of a selected strip takes the other selected strips
                // along, when the start is a level (a strip that is off has none).
                let gang = if gang::is_level(param)
                    && gang::level_db(p, value).is_some_and(f32::is_finite)
                {
                    self.gang_members(t, param)
                } else {
                    Vec::new()
                };
                self.drag = Drag::Value {
                    target: t,
                    ctrl: c,
                    drag: ValueDrag::new(p, value, ppr * self.knob_range.travel()),
                    merge,
                    last: self.pointer,
                    start: value,
                    value,
                    gang,
                };
            }
            (CtrlKind::Button, PointerButton::Primary) => {
                if !self.mute_blocked(t, param) {
                    out.extend(self.set_param(t, param, widget::toggled(p, value), None));
                }
            }
            (CtrlKind::Choice, PointerButton::Primary) if crate::master_panel::is_pick_list(p) => {
                self.open_choice_menu(t, c, p);
            }
            (CtrlKind::Choice, PointerButton::Primary | PointerButton::Secondary) => {
                let v = widget::cycle_choice(p, value, button == PointerButton::Primary);
                out.extend(self.set_param(t, param, v, None));
            }
            // A right click on a knob, a slider, a fader or a button opens its MIDI menu.
            (_, PointerButton::Secondary) => {
                if let Some(v) = self.view_of(t) {
                    out.push(UiAction::ControlMenu {
                        device: v.key.clone(),
                        param: param.to_owned(),
                        at: self.pointer,
                    });
                }
            }
            _ => {}
        }
    }

    /// The pointer position in the coordinates the name field was painted in.
    fn field_local(&self, pos: Point) -> Point {
        let plain = self
            .rename
            .as_ref()
            .is_some_and(|r| r.vca.is_none() && r.snapshot.is_none());
        let (ox, oy) = if plain {
            self.field_off.get()
        } else {
            (0.0, 0.0)
        };
        Point::new(pos.x - ox, pos.y - oy)
    }

    /// A press on the name being edited: the caret goes there (a double click selects a word).
    fn field_press(&mut self, pos: Point, clicks: u8, modifiers: Modifiers, button: PointerButton) {
        let local = self.field_local(pos);
        if let Some(r) = &mut self.rename {
            match button {
                PointerButton::Primary => {
                    r.field.press(local, clicks, modifiers.shift);
                    self.field_drag = true;
                }
                PointerButton::Secondary => {
                    r.field.right_click(local);
                }
                _ => {}
            }
        }
    }

    fn pointer_move(&mut self, pos: Point, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        self.pointer = pos;
        if self.field_drag {
            let local = self.field_local(pos);
            if let Some(r) = &mut self.rename {
                r.field.drag(local);
            }
            return;
        }
        match self.drag.clone() {
            Drag::Value {
                target,
                ctrl,
                mut drag,
                merge,
                last,
                start,
                value,
                gang,
            } => {
                let Some((pc, p, _)) = self.ctrl_of(target, ctrl) else {
                    return;
                };
                let mut dy = last.y - pos.y;
                if pc.kind == CtrlKind::Slider {
                    dy += pos.x - last.x;
                }
                let param = pc.param;
                let mut v = drag.update(p, dy, self.fine_adjust(modifiers));
                if gang.is_empty() {
                    if v.to_bits() != value.to_bits() {
                        out.extend(self.set_param(target, param, v, Some(merge)));
                    }
                } else if v.to_bits() != value.to_bits() {
                    // Every member moves by the dB the dragged control moved from the start;
                    // the dragged control shows what the gang let it reach.
                    let delta = match (gang::level_db(p, v), gang::level_db(p, start)) {
                        (Some(now), Some(then)) => now - then,
                        _ => f32::NAN,
                    };
                    let starts: Vec<(&ParamDescriptor, f32)> =
                        gang.iter().map(|m| (m.p, m.start)).collect();
                    let values = gang::level_targets(&starts, delta);
                    if let Some(me) = self
                        .view_of(target)
                        .and_then(|s| gang.iter().position(|m| m.key == s.key))
                    {
                        v = values[me];
                    }
                    out.push(Self::gang_batch(&gang, &values, param, Some(merge)));
                }
                self.drag = Drag::Value {
                    target,
                    ctrl,
                    drag,
                    merge,
                    last: pos,
                    start,
                    value: v,
                    gang,
                };
                self.repaint = true;
            }
            Drag::Move { strip, start_x, .. } => {
                self.drag = Drag::Move {
                    strip,
                    start_x,
                    x: pos.x,
                };
                self.repaint = true;
            }
            Drag::Insert {
                target,
                slot,
                start_y,
                ..
            } => {
                self.drag = Drag::Insert {
                    target,
                    slot,
                    start_y,
                    y: pos.y,
                };
                self.repaint = true;
            }
            Drag::Pan { last } => {
                self.drag = Drag::Pan { last: pos };
                self.scroll += last - pos;
                self.clamp_scroll();
                self.repaint = true;
            }
            Drag::VcaFader {
                index,
                mut drag,
                merge,
                last,
                value,
            } => {
                let Some(v) = self.vcas.get(index) else {
                    return;
                };
                let id = v.id;
                let new = drag.update(&VCA_LEVEL, last.y - pos.y, self.fine_adjust(modifiers));
                if new.to_bits() != value.to_bits() {
                    out.push(UiAction::Command(Command::Console(
                        ConsoleCommand::SetVcaLevel {
                            vca: id,
                            db: new,
                            merge: Some(merge),
                        },
                    )));
                }
                self.drag = Drag::VcaFader {
                    index,
                    drag,
                    merge,
                    last: pos,
                    value: new,
                };
                self.repaint = true;
            }
            Drag::None => {
                if let Some(m) = &mut self.menu {
                    let hover = m.row_at(pos);
                    if hover != m.list.hover {
                        m.list.hover = hover;
                        self.repaint = true;
                    }
                }
            }
        }
    }

    fn pointer_up(&mut self, pos: Point, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        self.pointer = pos;
        if std::mem::take(&mut self.field_drag) {
            self.repaint = true;
            return;
        }
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Value { .. } | Drag::VcaFader { .. } => out.push(UiAction::EndMerge),
            Drag::Move { strip, start_x, x } if (x - start_x).abs() > MOVE_THRESHOLD => {
                // Dropped on a VCA strip: the strip (the selection, when it is in it) joins the
                // group, unless all of them are in it already.
                if let Some(v) = self.vca_at_x(x) {
                    let key = self.strips[strip].key.clone();
                    let strips = if self.selection.contains(&key) {
                        self.selected_strips()
                    } else {
                        vec![key]
                    };
                    let id = self.vcas[v].id;
                    if strips.iter().any(|k| {
                        self.strips
                            .iter()
                            .any(|s| &s.key == k && s.vca_id != Some(id))
                    }) {
                        out.push(UiAction::Command(Command::Console(
                            ConsoleCommand::AssignToVca {
                                vca: Some(id),
                                strips,
                            },
                        )));
                    }
                    self.repaint = true;
                    return;
                }
                // With the copy role held, a channel is copied (with the selected channels it
                // is part of) instead of moved.
                if strip < self.n_channels
                    && self
                        .roles
                        .is_active(Role::CopyDrag, modifiers, GestureClass::DragItem)
                {
                    let key = self.strips[strip].key.clone();
                    let strips: Vec<DeviceKey> = if self.selection.contains(&key) {
                        self.selected_strips()
                    } else {
                        vec![key]
                    };
                    let channels = &self.strips[..self.n_channels];
                    let strips: Vec<DeviceKey> = strips
                        .into_iter()
                        .filter(|k| channels.iter().any(|s| &s.key == k))
                        .collect();
                    let to = (0..self.n_channels)
                        .filter(|i| self.strip_x(*i) + STRIP_W / 2.0 < x)
                        .count();
                    out.push(UiAction::CopyStrips { strips, to });
                    self.repaint = true;
                    return;
                }
                // Channels move among the channels, buses among the buses.
                let to = self.drop_index(strip, x);
                let command = if strip < self.n_channels {
                    (to != strip).then(|| ConsoleCommand::MoveChannel {
                        channel: self.strips[strip].key.clone(),
                        to,
                    })
                } else {
                    (to != strip - self.n_channels).then(|| ConsoleCommand::ReorderBus {
                        bus: self.strips[strip].key.clone(),
                        to,
                    })
                };
                out.extend(command.map(|c| UiAction::Command(Command::Console(c))));
            }
            Drag::Move { strip, .. } => self.click_select(strip, modifiers),
            Drag::Insert {
                target,
                slot,
                start_y,
                y,
            } => {
                let Some(v) = self.view_of(target) else {
                    return;
                };
                let key = v.key.clone();
                let effect = v.inserts.get(slot).map(|(e, _)| e.clone());
                if (y - start_y).abs() > MOVE_THRESHOLD {
                    let to = self.insert_drop_index(target, slot, y);
                    if to != slot {
                        out.push(UiAction::Command(Command::Console(
                            ConsoleCommand::MoveInsert {
                                channel: key,
                                from: slot,
                                to,
                            },
                        )));
                    }
                } else if let Some(effect) = effect {
                    out.push(UiAction::Select(effect));
                }
            }
            _ => {}
        }
        self.repaint = true;
    }

    /// The final index of insert `slot` of the chain of `target` when dropped at window height
    /// `y`: the number of the chain's other effects whose row centre is above `y` (an effect
    /// scrolled out above the rows counts as above, one scrolled out below as below).
    fn insert_drop_index(&self, target: Target, slot: usize, y: f64) -> usize {
        let Some(v) = self.view_of(target) else {
            return slot;
        };
        let (first, used) = (v.insert_scroll, v.inserts.len());
        let key = v.key.clone();
        (0..used)
            .filter(|j| *j != slot)
            .filter(|j| *j < first || self.insert_rect(&key, *j).is_some_and(|r| r.center().y < y))
            .count()
    }

    /// The final index of strip `strip` among its group (the channels, or the buses) when
    /// dropped at window x `x`: the number of the group's other strips whose centre is left
    /// of `x`.
    fn drop_index(&self, strip: usize, x: f64) -> usize {
        self.group(strip)
            .filter(|i| *i != strip && self.strip_x(*i) + STRIP_W / 2.0 < x)
            .count()
    }

    fn step(&self, t: Target, c: usize, notches: f64, fine: bool) -> Option<UiAction> {
        let (pc, p, value) = self.ctrl_of(t, c)?;
        let v = match pc.kind {
            CtrlKind::Knob | CtrlKind::Slider | CtrlKind::Fader => {
                widget::wheel_value(p, value, notches, fine)
            }
            CtrlKind::Choice => widget::cycle_choice(p, value, notches > 0.0),
            CtrlKind::Button => {
                if self.mute_blocked(t, pc.param) {
                    return None;
                }
                widget::toggled(p, value)
            }
        };
        (v.to_bits() != value.to_bits()).then(|| self.set_param(t, pc.param, v, None))?
    }

    fn wheel(&mut self, delta: Vec2, pos: Point, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        if let Some(m) = &mut self.menu {
            // A long menu scrolls.
            if m.list.wheel(delta.y) {
                self.repaint = true;
            }
            return;
        }
        if !self.bounds.contains(pos) {
            return;
        }
        if self.snapshot_bar().contains(pos) {
            self.scroll_snapshots(if delta.y > 0.0 || delta.x > 0.0 {
                -1
            } else {
                1
            });
            return;
        }
        let hit = self.hit(pos);
        // Over a knob, a fader or a button Alt+wheel changes the control (Shift: finely, as in the
        // rack); a plain wheel scrolls the strips, over a control or not.
        let scrollbar = self.over_scrollbar(pos);
        if matches!(self.drag, Drag::None)
            && let Hit::Ctrl(t, c) = hit
            && !modifiers.command()
            && self.wheel_edits_control(modifiers)
            && !self.view_of(t).is_some_and(|v| v.locked)
            && scrollbar.is_none()
            && !self.on_knob_label(t, c, pos)
        {
            out.extend(self.step(t, c, delta.y.signum(), self.fine_adjust(modifiers)));
            return;
        }
        if matches!(self.drag, Drag::None)
            && let Hit::Vca(i, VcaPart::Fader | VcaPart::Readout) = hit
            && !modifiers.command()
            && self.wheel_edits_control(modifiers)
            && let Some(v) = self.vcas.get(i)
        {
            let fine = self.fine_adjust(modifiers);
            let next = widget::wheel_value(&VCA_LEVEL, v.level_db, delta.y.signum(), fine);
            if next.to_bits() != v.level_db.to_bits() {
                out.push(UiAction::Command(Command::Console(
                    ConsoleCommand::SetVcaLevel {
                        vca: v.id,
                        db: next,
                        merge: None,
                    },
                )));
            }
            return;
        }
        // Over an insert chain longer than its rows the wheel scrolls the chain; at either end
        // it stays there.
        if matches!(self.drag, Drag::None)
            && !modifiers.shift
            && delta.y != 0.0
            && let Some(t) = self.insert_area_at(pos)
        {
            self.scroll_inserts(t, if delta.y < 0.0 { 1 } else { -1 });
            return;
        }
        let horizontal = modifiers.shift
            || delta.x.abs() > delta.y.abs()
            || scrollbar == Some(Scrollbar::Horizontal);
        let amount = if delta.x.abs() > delta.y.abs() {
            -delta.x
        } else {
            -delta.y
        } * SCROLL_STEP;
        let in_master = self.master_x().is_some_and(|x| pos.x >= x);
        let pinned = self
            .strip_layout()
            .is_some_and(|l| pos.y - self.area_top() >= l.pinned_top);
        if in_master {
            self.master_scroll += amount;
        } else if horizontal || pinned {
            self.scroll.x += amount;
        } else {
            self.scroll.y += amount;
        }
        self.clamp_scroll();
        self.repaint = true;
    }

    /// The scrollbar `pos` is over (with a margin for the thin bars), when it is shown.
    fn over_scrollbar(&self, pos: Point) -> Option<Scrollbar> {
        let (top, sr) = (self.area_top(), self.strips_rect());
        if self.content_width() > sr.width() + 1e-9
            && pos.x >= sr.x0
            && pos.x < sr.x1
            && pos.y >= sr.y1
            && pos.y < sr.y1 + SCROLLBAR_H
        {
            return Some(Scrollbar::Horizontal);
        }
        let near = |x: f64, y0: f64, y1: f64| {
            pos.x >= x - 4.0 && pos.x <= x + 8.0 && pos.y >= y0 && pos.y < y1
        };
        if let Some(l) = self.strip_layout()
            && l.upper_height > l.pinned_top + 1e-9
        {
            let x = (self.strips_end_x() - STRIP_GAP + 1.0).min(sr.x1 - 6.0);
            if near(x, top, top + l.pinned_top) {
                return Some(Scrollbar::Vertical);
            }
        }
        if let (Some(mx), Some(l)) = (self.master_x(), self.master_layout.as_ref())
            && l.upper_height > self.area_height() + 1e-9
            && near(mx + l.fader_x - 7.0, top, top + self.area_height())
        {
            return Some(Scrollbar::Vertical);
        }
        None
    }

    /// Whether `pos` is on the label under a knob (the cell of control `c` of `t` minus its
    /// knob): that part of the cell is background to the wheel.
    fn on_knob_label(&self, t: Target, c: usize, pos: Point) -> bool {
        let Some((pc, ..)) = self.ctrl_of(t, c) else {
            return false;
        };
        if pc.kind != CtrlKind::Knob || pc.label.is_empty() {
            return false;
        }
        let top = self.area_top();
        let y = match t {
            Target::Strip(_) => {
                let pinned = self
                    .view_of(t)
                    .and_then(|v| self.layout_of(v.desc))
                    .is_some_and(|l| l.is_pinned(pc.section));
                pos.y - top + if pinned { 0.0 } else { self.scroll.y }
            }
            Target::Master => {
                let beside_fader = self
                    .master_layout
                    .as_ref()
                    .is_some_and(|l| pc.rect.x0 >= l.fader_x);
                pos.y - top
                    + if beside_fader {
                        0.0
                    } else {
                        self.master_scroll
                    }
            }
        };
        y >= pc.rect.y1 - KNOB_LABEL_H
    }

    /// The strip whose insert rows `pos` is over, when its chain has more rows than fit.
    fn insert_area_at(&self, pos: Point) -> Option<Target> {
        let top = self.area_top();
        if let (Some(mx), Some(l), Some(m)) = (
            self.master_x(),
            self.master_layout.as_ref(),
            self.master.as_ref(),
        ) && pos.x >= mx
        {
            let up = Point::new(pos.x - mx, pos.y - top + self.master_scroll);
            let over = l
                .insert_slots
                .first()
                .zip(l.insert_slots.last())
                .is_some_and(|(a, b)| Rect::new(a.x0, a.y0, a.x1, b.y1).contains(up));
            return (over && insert_scroll_max(m.inserts.len()) > 0).then_some(Target::Master);
        }
        if !self.strips_rect().contains(pos) {
            return None;
        }
        let i = (0..self.strips.len()).find(|i| {
            let x = self.strip_x(*i);
            pos.x >= x && pos.x < x + STRIP_W
        })?;
        let s = &self.strips[i];
        let l = self.layout_of(s.desc)?;
        let lp = Point::new(pos.x - self.strip_x(i), pos.y - top);
        if lp.y >= l.pinned_top {
            return None;
        }
        let q = lp + Vec2::new(0.0, self.scroll.y);
        let (a, b) = l.insert_slots.first().zip(l.insert_slots.last())?;
        (Rect::new(a.x0, a.y0, a.x1, b.y1).contains(q) && insert_scroll_max(s.inserts.len()) > 0)
            .then_some(Target::Strip(i))
    }

    /// Scrolls the insert rows of `t` by `rows` (clamped to the chain).
    fn scroll_inserts(&mut self, t: Target, rows: isize) {
        let view = match t {
            Target::Strip(i) => self.strips.get_mut(i),
            Target::Master => self.master.as_mut(),
        };
        let Some(v) = view else { return };
        let to = v
            .insert_scroll
            .saturating_add_signed(rows)
            .min(insert_scroll_max(v.inserts.len()));
        if to != v.insert_scroll {
            v.insert_scroll = to;
            // The strip's cached lists carry the rows: draw them again.
            v.revision += 1;
            self.repaint = true;
        }
    }

    /// First chain slot the INSERTS section of `device` shows (0 for a chain that fits).
    pub fn insert_scroll_of(&self, device: &DeviceKey) -> usize {
        self.strips
            .iter()
            .chain(self.master.as_ref())
            .find(|s| &s.key == device)
            .map_or(0, |s| s.insert_scroll)
    }

    /// Scrolls the insert rows of channel (or master) `device` so that slot `first` is the
    /// first one shown (clamped to the chain).
    pub fn scroll_inserts_to(&mut self, device: &DeviceKey, first: usize) {
        self.synced_rev = None;
        let target = if let Some(i) = self.strips.iter().position(|s| &s.key == device) {
            Target::Strip(i)
        } else if self.master.as_ref().is_some_and(|m| &m.key == device) {
            Target::Master
        } else {
            return;
        };
        let current = self.insert_scroll_of(device);
        self.scroll_inserts(target, first as isize - current as isize);
    }

    /// Runs a registry command of the `Mixer` context (what the arrow keys, Page Up / Down,
    /// Home and End did when the view read them itself): `mixer.value_*` step the focused
    /// control (`_fine` is the Shift form, a page is ten notches), `mixer.scroll_*` move the
    /// strips sideways. Anything else is declined.
    pub fn command(
        &mut self,
        id: &str,
        _arg: Option<&str>,
        doc: &RackDoc,
        registry: &Registry,
    ) -> CommandOutcome {
        self.synced_rev = None;
        self.sync(doc, registry);
        let (notches, fine) = match id {
            "mixer.value_up" => (1.0, false),
            "mixer.value_down" => (-1.0, false),
            "mixer.value_page_up" => (10.0, false),
            "mixer.value_page_down" => (-10.0, false),
            "mixer.value_up_fine" => (1.0, true),
            "mixer.value_down_fine" => (-1.0, true),
            "mixer.value_page_up_fine" => (10.0, true),
            "mixer.value_page_down_fine" => (-10.0, true),
            "mixer.scroll_left" => return self.scrolled(self.scroll.x - STRIP_W - STRIP_GAP),
            "mixer.scroll_right" => return self.scrolled(self.scroll.x + STRIP_W + STRIP_GAP),
            "mixer.scroll_home" => return self.scrolled(0.0),
            "mixer.scroll_end" => return self.scrolled(f64::MAX),
            "mixer.select_left" => return self.step_selection(-1, false),
            "mixer.select_right" => return self.step_selection(1, false),
            "mixer.extend_left" => return self.step_selection(-1, true),
            "mixer.extend_right" => return self.step_selection(1, true),
            "edit.select_all" => return self.select_all(),
            "edit.delete" => return self.delete_selected(),
            _ => return CommandOutcome::Declined,
        };
        self.repaint = true;
        let action = self.focus.and_then(|(t, c)| self.step(t, c, notches, fine));
        CommandOutcome::Handled(action.into_iter().collect())
    }

    /// Left and Right: the selection moves to the strip next to the one the arrows reached last
    /// (or the last one clicked; with nothing selected the first or the last strip), and the
    /// strip scrolls into view. With `extend` the range from the strip clicked first grows or
    /// shrinks instead.
    fn step_selection(&mut self, by: isize, extend: bool) -> CommandOutcome {
        let n = self.strips.len();
        if n == 0 {
            return CommandOutcome::Handled(Vec::new());
        }
        let position = |key: &Option<DeviceKey>| {
            key.as_ref()
                .filter(|k| self.selection.contains(*k))
                .and_then(|k| self.strips.iter().position(|s| &s.key == k))
        };
        let at = position(&self.cursor).or_else(|| position(&self.anchor));
        let to = match at {
            None if by > 0 => 0,
            None => n - 1,
            Some(i) => i.saturating_add_signed(by).min(n - 1),
        };
        let key = self.strips[to].key.clone();
        match position(&self.anchor).filter(|_| extend) {
            Some(a) => {
                let (lo, hi) = (a.min(to), a.max(to));
                self.selection = self.strips[lo..=hi].iter().map(|s| s.key.clone()).collect();
            }
            None => {
                self.selection = BTreeSet::from([key.clone()]);
                self.anchor = Some(key.clone());
            }
        }
        self.cursor = Some(key);
        self.mark_selection();
        self.reveal_strip(to);
        CommandOutcome::Handled(Vec::new())
    }

    /// Scrolls sideways just enough to show strip `i` whole.
    fn reveal_strip(&mut self, i: usize) {
        let view = self.strips_rect();
        let x = self.strip_x(i);
        if x + STRIP_W > view.x1 {
            self.set_scroll_x(self.scroll.x + (x + STRIP_W - view.x1) + STRIP_GAP);
        }
        // A view narrower than a strip shows its left edge.
        let x = self.strip_x(i);
        if x < view.x0 {
            self.set_scroll_x(self.scroll.x - (view.x0 - x) - LEFT_PAD);
        }
    }

    /// Select All: every channel and bus strip.
    fn select_all(&mut self) -> CommandOutcome {
        self.selection = self.strips.iter().map(|s| s.key.clone()).collect();
        if self.primary_strip().is_none() {
            self.anchor = self.strips.first().map(|s| s.key.clone());
        }
        self.cursor = self.strips.last().map(|s| s.key.clone());
        self.mark_selection();
        CommandOutcome::Handled(Vec::new())
    }

    /// Delete: the selected channels and buses are removed from the console, each its own undo
    /// step (a channel goes with its device and cables, a bus hands its feeders on).
    fn delete_selected(&mut self) -> CommandOutcome {
        // The app's Delete Channel deletes the selection: an instrument's strip takes the
        // instrument and its track with it (asking first when the track holds clips), a bus
        // is deleted as `DeleteBus` does.
        if self.selected_strips().is_empty() {
            return CommandOutcome::Declined;
        }
        CommandOutcome::Handled(vec![UiAction::RunCommand {
            id: "mixer.remove_channel".to_owned(),
            arg: None,
        }])
    }

    fn scrolled(&mut self, x: f64) -> CommandOutcome {
        self.set_scroll_x(x);
        CommandOutcome::Handled(Vec::new())
    }

    fn key(&mut self, key: &Key, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        self.repaint = true;
        if self.rename.is_some() {
            self.rename_key(key, modifiers, out);
            return;
        }
        if let Some(a) = console_shortcut(key, modifiers) {
            out.push(a);
            return;
        }
        // Command chords (undo, redo) and the arrows are registry commands the shell
        // resolves; what no command took is not a key of the view. Escape stays here.
        if modifiers.command() || *key != Key::Escape {
            return;
        }
        if self.menu.take().is_some() {
            return;
        }
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Value {
                target,
                ctrl,
                merge,
                start,
                value,
                gang,
                ..
            } => {
                if start.to_bits() != value.to_bits()
                    && let Some((pc, _, _)) = self.ctrl_of(target, ctrl)
                {
                    if gang.is_empty() {
                        out.extend(self.set_param(target, pc.param, start, Some(merge)));
                    } else {
                        let starts: Vec<f32> = gang.iter().map(|m| m.start).collect();
                        out.push(Self::gang_batch(&gang, &starts, pc.param, Some(merge)));
                    }
                }
                out.push(UiAction::EndMerge);
            }
            Drag::None => self.focus = None,
            _ => {}
        }
    }

    // ------------------------------------------------------------------ painting

    /// Paints the view into its bounds. The canvas receives **physical pixels** (everything is
    /// scaled by the scale factor), like [`crate::RackView::paint`]. Strip bodies are cached
    /// display lists (one per strip part, stamped with a revision); meters are drawn live.
    pub fn paint(&mut self, canvas: &mut dyn Canvas, doc: &RackDoc, registry: &Registry) {
        // A frame of a document that has not changed since the last one, with nothing set on the
        // view in between, has nothing to read: the strips are what they were (see
        // `Self::set_doc_revision`).
        if self.doc_rev.is_none() || self.synced_rev != self.doc_rev {
            self.sync(doc, registry);
            self.synced_rev = self.doc_rev;
        }
        let b = self.bounds;
        canvas.push_transform(Affine::scale(self.scale));
        canvas.push_clip(&b.into());
        sp::rect(canvas, b, self.st.background);
        self.record_lists();
        self.paint_strips(canvas);
        self.paint_master(canvas);
        self.paint_toolbar(canvas);
        self.paint_snapshot_bar(canvas);
        self.paint_scrollbar(canvas);
        if let Some(m) = &self.menu {
            paint_menu(canvas, &self.st, m);
        }
        if let Some(t) = self.drag_tooltip() {
            paint::tooltip(canvas, &self.st.base, self.pointer, &t);
        }
        if self.focused {
            sp::line(
                canvas,
                b.x0,
                b.y0 + 0.5,
                b.x1,
                b.y0 + 0.5,
                self.st.base.focus,
            );
        }
        canvas.pop_clip();
        canvas.pop_transform();
        self.repaint = false;
    }

    fn drag_tooltip(&self) -> Option<String> {
        let Drag::Value {
            target,
            ctrl,
            value,
            ..
        } = &self.drag
        else {
            return None;
        };
        let (pc, p, _) = self.ctrl_of(*target, *ctrl)?;
        let text = if pc.kind == CtrlKind::Fader {
            fader_text(p, *value)
        } else {
            widget::format_value(p, *value)
        };
        Some(format!("{}  {text}", p.name))
    }

    fn record_lists(&mut self) {
        let st = self.st.clone();
        for i in 0..self.strips.len() {
            let Some(layout) = self.layout_of(self.strips[i].desc).cloned() else {
                continue;
            };
            let s = &self.strips[i];
            let stale = s.lists[0]
                .as_ref()
                .is_none_or(|l| l.revision() != s.revision);
            if !stale {
                continue;
            }
            let mut upper = DisplayList::cached(s.cache_id, s.revision);
            let mut pinned = DisplayList::cached(s.cache_id + 1, s.revision);
            record_strip(&mut upper, &mut pinned, &st, s, &layout);
            self.strips[i].lists = [Some(upper), Some(pinned)];
        }
        if let (Some(m), Some(l)) = (&self.master, &self.master_layout) {
            let stale = m.lists[0]
                .as_ref()
                .is_none_or(|x| x.revision() != m.revision);
            if stale {
                let mut upper = DisplayList::cached(m.cache_id, m.revision);
                let mut pinned = DisplayList::cached(m.cache_id + 1, m.revision);
                record_master(
                    &mut upper,
                    &mut pinned,
                    &st,
                    m,
                    l,
                    &self.return_names,
                    (self.any_solo, self.any_mute, self.monitor_mono),
                );
                if let Some(m) = &mut self.master {
                    m.lists = [Some(upper), Some(pinned)];
                }
            }
        }
    }

    fn paint_strips(&self, c: &mut dyn Canvas) {
        let sr = self.strips_rect();
        let top = self.area_top();
        let t = &self.st.base;
        c.push_clip(&sr.into());
        let ph = self.placeholder_rect();
        if ph.x0 < sr.x1 {
            let col = t.text_muted.with_alpha(0.55);
            c.stroke(
                &RoundedRect::from_rect(ph, 4.0).into(),
                &vello::kurbo::Stroke::new(1.2).with_dashes(0.0, [4.0, 3.0]),
                &col.into(),
            );
            let cx = ph.center() - Vec2::new(0.0, 8.0);
            c.stroke_with(
                Line::new(cx - Vec2::new(8.0, 0.0), cx + Vec2::new(8.0, 0.0)),
                2.0,
                col,
            );
            c.stroke_with(
                Line::new(cx - Vec2::new(0.0, 8.0), cx + Vec2::new(0.0, 8.0)),
                2.0,
                col,
            );
            let cx = ph.center();
            c.text(
                &TextRun::new("ADD CHANNEL", pt(cx.x, ph.y1 - 12.0), 6.5, col)
                    .align(Align::Center)
                    .weight(600)
                    .spacing(0.8),
            );
        }
        c.pop_clip();
        if self.strips.is_empty() {
            return;
        }
        let pinned_top = self.strip_layout().map_or(sr.height(), |l| l.pinned_top);
        let upper_clip = Rect::new(sr.x0, top, sr.x1, top + pinned_top.min(sr.height()));
        let pinned_clip = Rect::new(sr.x0, top + pinned_top, sr.x1, sr.y1);
        c.push_clip(&sr.into());
        for (i, s) in self.strips.iter().enumerate() {
            let x = self.strip_x(i);
            if x + STRIP_W < sr.x0 || x > sr.x1 {
                continue;
            }
            strip_background(c, &self.st, Rect::new(x, sr.y0, x + STRIP_W, sr.y1));
            if i >= self.n_channels {
                // Buses sit on a faintly tinted strip.
                sp::rect(
                    c,
                    Rect::new(x + 1.0, sr.y0, x + STRIP_W - 1.0, sr.y1),
                    t.cable_cv.with_alpha(0.06),
                );
            }
            let Some(l) = self.layout_of(s.desc) else {
                sp::label(c, &s.name, x + 6.0, sr.y0 + 20.0, 9.0, t.text, Align::Start);
                sp::label(
                    c,
                    "unknown device",
                    x + 6.0,
                    sr.y0 + 34.0,
                    7.5,
                    t.text_muted,
                    Align::Start,
                );
                continue;
            };
            // Upper part (scrolls vertically).
            c.push_clip(&upper_clip.into());
            c.push_transform(Affine::translate((x, top - self.scroll.y)));
            if let Some(list) = &s.lists[0] {
                c.draw_list(list);
            }
            self.paint_strip_marks(c, &s.key, l, false);
            if let (Some(gr), Some(m)) = (l.gr_meter, self.meters.get(&s.key)) {
                gr_bar(c, &self.st, gr, m.gr_db);
            }
            self.focus_ring(c, Target::Strip(i), false, l);
            c.pop_transform();
            c.pop_clip();
            // Pinned part.
            c.push_clip(&pinned_clip.into());
            c.push_transform(Affine::translate((x, top)));
            if let Some(list) = &s.lists[1] {
                c.draw_list(list);
            }
            self.paint_strip_marks(c, &s.key, l, true);
            if let Some(r) = l.meter {
                stereo_meter(c, &self.st, r, self.meters.get(&s.key), s.silenced);
            }
            if let Some(pct) = self.cpu.get(&s.key) {
                let plate = plate_rect(l.name);
                c.text(
                    &TextRun::new(
                        paint::cpu_text(*pct),
                        pt(plate.x1 - 4.0, plate.y0 + 9.5),
                        6.0,
                        paint::cpu_color(&self.st.base, *pct),
                    )
                    .align(Align::End),
                );
            }
            if let Some(r) = self.rename.as_ref().filter(|r| r.strip == s.key) {
                self.field_off.set((x, top));
                rename_field(c, &self.st, l.name, &r.field);
            }
            self.focus_ring(c, Target::Strip(i), true, l);
            c.pop_transform();
            c.pop_clip();
        }
        // Vertical scroll affordance for the upper sections.
        if let Some(l) = self.strip_layout()
            && l.upper_height > pinned_top + 1e-9
        {
            // Just right of the last strip (or at the area edge when strips overflow).
            let bar_x = (self.strips_end_x() - STRIP_GAP + 1.0).min(sr.x1 - 6.0);
            v_scrollbar(
                c,
                &self.st,
                bar_x,
                top,
                pinned_top,
                self.scroll.y,
                l.upper_height,
            );
        }
        // Shadow where the scrolling sections slide under the pinned ones.
        let (x0, x1) = (
            self.strip_x(0).max(sr.x0),
            (self.strips_end_x() - STRIP_GAP).min(sr.x1),
        );
        let y = top + pinned_top;
        if x1 > x0 && pinned_top > 8.0 {
            c.fill(
                &Rect::new(x0, y - 8.0, x1, y).into(),
                &vello::peniko::Brush::Gradient(
                    vello::peniko::Gradient::new_linear(pt(0.0, y - 8.0), pt(0.0, y))
                        .with_stops([Color::BLACK.with_alpha(0.0), Color::BLACK.with_alpha(0.45)]),
                ),
            );
            sp::line(c, x0, y - 0.5, x1, y - 0.5, t.bevel_dark);
        }
        for (i, v) in self.vcas.iter().enumerate() {
            let x = self.vca_x(i);
            if x + STRIP_W < sr.x0 || x > sr.x1 {
                continue;
            }
            let dropping = matches!(&self.drag, Drag::Move { start_x, x: mx, .. }
                if (mx - start_x).abs() > MOVE_THRESHOLD && self.vca_at_x(*mx) == Some(i));
            let members_selected = v.members > 0
                && self
                    .strips
                    .iter()
                    .filter(|s| s.vca_id == Some(v.id))
                    .count()
                    == v.members
                && self
                    .strips
                    .iter()
                    .filter(|s| s.vca_id == Some(v.id))
                    .all(|s| s.selected);
            let rename = self
                .rename
                .as_ref()
                .filter(|r| r.vca == Some(v.id))
                .map(|r| &r.field);
            cv::paint_strip(
                c,
                &self.st,
                x,
                sr.y0,
                sr.height(),
                v,
                rename,
                dropping,
                members_selected,
            );
            self.midi.paint_vca(
                c,
                &self.st.base,
                v.id,
                Rect::new(x + 2.0, sr.y0 + 2.0, x + STRIP_W - 2.0, sr.y0 + 26.0),
            );
        }
        if let Drag::Insert {
            target,
            slot,
            start_y,
            y,
        } = &self.drag
            && (y - start_y).abs() > MOVE_THRESHOLD
            && let Some(v) = self.view_of(*target)
        {
            // The drop line: above the row the effect lands on when it moves up, below it
            // when it moves down.
            let to = self.insert_drop_index(*target, *slot, *y);
            if to != *slot
                && let Some(r) = self.insert_rect(&v.key, to)
            {
                let ly = if to < *slot { r.y0 } else { r.y1 };
                c.stroke_with(Line::new(pt(r.x0, ly), pt(r.x1, ly)), 2.5, t.highlight);
            }
        }
        if let Drag::Move { strip, start_x, x } = &self.drag
            && (x - start_x).abs() > MOVE_THRESHOLD
            && self.vca_at_x(*x).is_none()
        {
            let sx = self.strip_x(*strip);
            sp::rect(
                c,
                Rect::new(sx, sr.y0, sx + STRIP_W, sr.y1),
                t.dim.with_alpha(0.35),
            );
            let to = self.drop_index(*strip, *x);
            let others: Vec<usize> = self.group(*strip).filter(|i| i != strip).collect();
            let lx = match others.get(to) {
                Some(&i) => self.strip_x(i) - STRIP_GAP / 2.0,
                None => others
                    .last()
                    .map_or(sx, |&i| self.strip_x(i) + STRIP_W + 1.0),
            };
            c.stroke_with(Line::new(pt(lx, sr.y0), pt(lx, sr.y1)), 3.0, t.highlight);
        }
        c.pop_clip();
    }

    /// The MIDI marks of the controls of one strip (in the strip's own coordinates).
    fn paint_strip_marks(
        &self,
        c: &mut dyn Canvas,
        key: &DeviceKey,
        l: &StripLayout,
        pinned: bool,
    ) {
        let view = self.strips.iter().find(|s| &s.key == key);
        let driven = view.map_or(&[][..], |s| s.driven.as_slice());
        let automated = view.map_or(&[][..], |s| s.automated.as_slice());
        if self.midi.is_empty() && driven.is_empty() && automated.is_empty() {
            return;
        }
        for pc in &l.controls {
            if l.is_pinned(pc.section) != pinned {
                continue;
            }
            if !self.midi.is_empty() {
                self.midi
                    .paint_control(c, &self.st.base, key, pc.param, pc.rect);
            }
            if let Some((_, m)) = driven.iter().find(|(p, _)| p == pc.param) {
                crate::macro_marks::paint_tag(c, &self.st.base, pc.rect, *m);
            }
            if automated.iter().any(|p| p == pc.param) {
                paint::automation_mark(c, &self.st.base, pc.rect);
            }
        }
    }

    fn focus_ring(&self, c: &mut dyn Canvas, t: Target, pinned: bool, l: &StripLayout) {
        if let Some((ft, fc)) = self.focus
            && ft == t
            && self.focused
            && let Some(pc) = l.controls.get(fc)
            && l.is_pinned(pc.section) == pinned
        {
            paint::outline(c, pc.rect.inset(-1.0), 3.0, 1.2, self.st.base.focus);
        }
    }

    fn paint_master(&self, c: &mut dyn Canvas) {
        let (Some(mx), Some(m), Some(l)) = (self.master_x(), &self.master, &self.master_layout)
        else {
            return;
        };
        let top = self.area_top();
        let h = self.area_height();
        let area = Rect::new(mx - 4.0, top, self.bounds.x1, top + h);
        sp::rect(
            c,
            area,
            mix(self.st.base.panel_bottom, self.st.background, 0.5),
        );
        sp::line(c, area.x0, top, area.x0, top + h, self.st.separator);
        let upper = Rect::new(mx, top, mx + l.fader_x - 2.0, top + h);
        c.push_clip(&upper.into());
        c.push_transform(Affine::translate((mx, top - self.master_scroll)));
        if let Some(list) = &m.lists[0] {
            c.draw_list(list);
        }
        self.paint_master_marks(c, m, l, false);
        if let (Some(gr), Some(mt)) = (l.gr_meter, self.meters.get(&m.key)) {
            gr_bar(c, &self.st, gr, mt.gr_db);
        }
        c.pop_transform();
        c.pop_clip();
        let fader = Rect::new(mx + l.fader_x, top, mx + l.fader_x + STRIP_W, top + h);
        strip_background(c, &self.st, fader);
        c.push_clip(&fader.into());
        c.push_transform(Affine::translate((mx, top)));
        if let Some(list) = &m.lists[1] {
            c.draw_list(list);
        }
        self.paint_master_marks(c, m, l, true);
        if let Some(r) = l.meter {
            stereo_meter(c, &self.st, r, self.meters.get(&m.key), false);
        }
        self.paint_output(c, m, l);
        c.pop_transform();
        c.pop_clip();
        if l.upper_height > h + 1e-9 {
            let x = mx + l.fader_x - 7.0;
            v_scrollbar(c, &self.st, x, top, h, self.master_scroll, l.upper_height);
        }
    }

    /// The automation marks of the master's controls (in the master's own coordinates): the
    /// scrolling columns, or the pinned fader column.
    fn paint_master_marks(
        &self,
        c: &mut dyn Canvas,
        m: &StripView,
        l: &MasterLayout,
        pinned: bool,
    ) {
        for pc in &l.controls {
            if (pc.rect.x0 >= l.fader_x) == pinned && m.automated.iter().any(|p| p == pc.param) {
                paint::automation_mark(c, &self.st.base, pc.rect);
            }
        }
    }

    /// The master OUTPUT readouts (live: peak hold, bus gain reduction, status lamps).
    fn paint_output(&self, c: &mut dyn Canvas, m: &StripView, l: &MasterLayout) {
        let st = &self.st;
        let t = &st.base;
        let meter = self.meters.get(&m.key);
        // The readouts keep the highest peak until a click resets them.
        let peak =
            |ch: usize| meter.map_or(crate::console_meter::METER_FLOOR_DB, |b| b.latched_db(ch));
        let db_text = |db: f32| {
            if db <= crate::console_meter::METER_FLOOR_DB {
                "-inf".to_string()
            } else {
                format!("{:.1}", db + 0.0)
            }
        };
        for (item, r) in &l.output {
            match item {
                cl::OutputItem::PeakLeft | cl::OutputItem::PeakRight => {
                    let ch = usize::from(*item == cl::OutputItem::PeakRight);
                    let db = peak(ch);
                    let label = if ch == 0 { "L" } else { "R" };
                    let col = if db >= -0.5 { st.record } else { t.text };
                    lcd_text(c, st, *r, &format!("{label} {}", db_text(db)), col, 7.0);
                }
                cl::OutputItem::BusGr => {
                    let gr = meter.map_or(0.0, |b| b.gr_db);
                    lcd_text(c, st, *r, &format!("GR {gr:.1} dB"), st.mute, 7.0);
                }
                cl::OutputItem::Status => {
                    let lamps = [
                        ("DIM", m.on("monitor.dim"), st.mute),
                        ("SOLO", self.any_solo, st.solo),
                        ("PDC", self.compensation, t.cable_cv),
                    ];
                    let w = r.width() / lamps.len() as f64;
                    for (i, (text, on, col)) in lamps.into_iter().enumerate() {
                        let x = r.x0 + w * i as f64;
                        let lr = Rect::new(x + 1.0, r.y0, x + w - 1.0, r.y1);
                        let face = if on {
                            mix(col, t.button, 0.3)
                        } else {
                            t.led_off
                        };
                        c.fill_with(RoundedRect::from_rect(lr, 2.0), face);
                        let tc = if on { t.on_accent } else { t.text_muted };
                        c.text(
                            &TextRun::new(text, pt(lr.center().x, lr.center().y + 2.3), 6.0, tc)
                                .align(Align::Center)
                                .weight(700),
                        );
                    }
                }
            }
        }
    }

    fn paint_toolbar(&self, c: &mut dyn Canvas) {
        let b = self.bounds;
        let st = &self.st;
        let t = &st.base;
        let bar = Rect::new(b.x0, b.y0, b.x1, b.y0 + TOOLBAR_H);
        sp::rect(c, bar, st.header);
        sp::line(c, b.x0, bar.y1 - 0.5, b.x1, bar.y1 - 0.5, st.separator);
        c.text(
            &TextRun::new("MIXER", pt(b.x0 + 10.0, b.y0 + 18.0), 10.0, t.text)
                .weight(700)
                .spacing(1.2),
        );
        for (bt, _) in TOOLBAR {
            let Some(r) = self.toolbar_rect(bt) else {
                continue;
            };
            let (text, lit) = match bt {
                ConsoleButton::FoldAll => (
                    if self.folds.any_unfolded() {
                        "FOLD ALL"
                    } else {
                        "UNFOLD ALL"
                    },
                    None,
                ),
                ConsoleButton::AddChannel => ("+ CHANNEL", None),
                ConsoleButton::Compensation => ("PDC", self.compensation.then_some(t.cable_cv)),
                ConsoleButton::Arrange => ("ARRANGE", None),
                _ => ("MAX", self.maximised.then_some(t.highlight)),
            };
            small_button(c, st, r, text, lit, true, 8.0);
        }
        // PDC readout and warning.
        if let Some(r) = self.toolbar_rect(ConsoleButton::Compensation) {
            let max = self.latencies.values().copied().max().unwrap_or(0);
            let ms = f64::from(max) * 1000.0 / f64::from(self.sample_rate);
            let mut text = format!("LATENCY {max} smp  {ms:.1} ms");
            if self.total_latency > max {
                let total = self.total_latency;
                let total_ms = f64::from(total) * 1000.0 / f64::from(self.sample_rate);
                text.push_str(&format!("  TOTAL {total} smp  {total_ms:.1} ms"));
            }
            if !self.compensation {
                text.push_str("  (not compensated)");
            }
            sp::label(
                c,
                &text,
                r.x1 + 10.0,
                r.center().y + 3.5,
                8.5,
                t.text_muted,
                Align::Start,
            );
            let mut free_x = r.x1 + 10.0 + paint::estimate_width(&text, 8.5) + 12.0;
            if self.pdc_warning {
                let w = 178.0;
                let wr = Rect::new(free_x, r.y0, free_x + w, r.y1);
                c.fill_with(RoundedRect::from_rect(wr, 3.0), t.error_bg);
                c.text(
                    &TextRun::new(
                        "COMPENSATION LIMIT EXCEEDED",
                        pt(wr.center().x, wr.center().y + 3.0),
                        8.0,
                        t.text,
                    )
                    .align(Align::Center)
                    .weight(700),
                );
                free_x += w + 8.0;
            }
            // The last rejected command (an invalid bus name, a refused route).
            if let Some(n) = &self.notice
                && let Some(arrange) = self.toolbar_rect(ConsoleButton::Arrange)
                && let Some(max) = self.toolbar_rect(ConsoleButton::Maximise)
            {
                let right = arrange.x0.min(max.x0) - 8.0;
                if right - free_x > 40.0 {
                    let wr = Rect::new(free_x, r.y0, right, r.y1);
                    let (fill, ink) = paint::notice_colors(t, self.notice_kind);
                    c.fill_with(RoundedRect::from_rect(wr, 3.0), fill);
                    c.text(&TextRun::new(
                        fit_label(n, wr.width() - 12.0, 8.0),
                        pt(wr.x0 + 6.0, wr.center().y + 3.0),
                        8.0,
                        ink,
                    ));
                }
            }
        }
    }

    fn paint_snapshot_bar(&self, c: &mut dyn Canvas) {
        let editing = self
            .rename
            .as_ref()
            .and_then(|r| r.snapshot.map(|id| (id, &r.field, r.note)));
        cs::paint(
            c,
            self.snapshot_bar(),
            &cs::Paint {
                st: &self.st,
                snaps: &self.snaps,
                compare: self.compare,
                current: self.current_snapshot(),
                notes: &self.snap_notes,
                first: self.snap_first,
                editing,
            },
        );
    }

    fn paint_scrollbar(&self, c: &mut dyn Canvas) {
        let sr = self.strips_rect();
        let content = self.content_width();
        if content <= sr.width() + 1e-9 {
            return;
        }
        let track = Rect::new(
            sr.x0 + 4.0,
            sr.y1 + 2.0,
            sr.x1 - 4.0,
            sr.y1 + SCROLLBAR_H - 2.0,
        );
        c.fill_with(RoundedRect::from_rect(track, 2.0), self.st.base.lcd);
        let frac = sr.width() / content;
        let w = (track.width() * frac).max(20.0);
        let x = track.x0 + (track.width() - w) * (self.scroll.x / (content - sr.width()));
        c.fill_with(
            RoundedRect::new(x, track.y0, x + w, track.y1, 2.0),
            self.st.base.text_muted.with_alpha(0.6),
        );
    }
}

// ------------------------------------------------------------------ painting helpers

/// A thin vertical scrollbar: track at `x` from `top` (`view` tall) showing `scroll` of a
/// `content`-tall column.
fn v_scrollbar(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    x: f64,
    top: f64,
    view: f64,
    scroll: f64,
    content: f64,
) {
    if view <= 8.0 || content <= view {
        return;
    }
    let track = Rect::new(x, top + 2.0, x + 4.0, top + view - 2.0);
    c.fill_with(
        RoundedRect::from_rect(track, 2.0),
        st.base.lcd.with_alpha(0.85),
    );
    let h = (track.height() * view / content).max(14.0);
    let y = track.y0 + (track.height() - h) * (scroll / (content - view)).clamp(0.0, 1.0);
    c.fill_with(
        RoundedRect::new(track.x0, y, track.x1, y + h, 2.0),
        st.base.text_muted.with_alpha(0.7),
    );
}

pub(crate) fn strip_background(c: &mut dyn Canvas, st: &SeqTheme, r: Rect) {
    let t = &st.base;
    c.fill(
        &r.into(),
        &vello::peniko::Brush::Gradient(
            vello::peniko::Gradient::new_linear(pt(r.x0, 0.0), pt(r.x1, 0.0))
                .with_stops([mix(t.panel_top, Color::WHITE, 0.02), t.panel_bottom]),
        ),
    );
    sp::line(c, r.x0 + 0.5, r.y0, r.x0 + 0.5, r.y1, t.bevel_light);
    sp::line(c, r.x1 - 0.5, r.y0, r.x1 - 0.5, r.y1, t.bevel_dark);
}

/// A small latching button: label inside, lit with `lit` when active, dimmed when disabled.
pub(crate) fn small_button(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    r: Rect,
    text: &str,
    lit: Option<Color>,
    enabled: bool,
    size: f32,
) {
    let t = &st.base;
    let face = match lit {
        Some(col) => mix(col, t.button, 0.2),
        None => t.button,
    };
    let face = if enabled {
        face
    } else {
        mix(face, t.panel_bottom, 0.6)
    };
    c.fill_with(
        RoundedRect::from_rect(r + Vec2::new(0.0, 1.0), 2.5),
        Color::BLACK.with_alpha(0.45),
    );
    c.fill_with(RoundedRect::from_rect(r, 2.5), face);
    c.stroke_with(
        Line::new(pt(r.x0 + 2.0, r.y0 + 0.5), pt(r.x1 - 2.0, r.y0 + 0.5)),
        1.0,
        t.bevel_light,
    );
    let col = match (lit, enabled) {
        (_, false) => t.text_muted.with_alpha(0.45),
        (Some(_), true) => t.plate,
        (None, true) => t.text,
    };
    let text = fit_label(text, r.width() - 2.0, size);
    c.text(
        &TextRun::new(
            text,
            pt(r.center().x, r.center().y + f64::from(size) * 0.36),
            size,
            col,
        )
        .align(Align::Center)
        .weight(700),
    );
}

pub(crate) fn lcd_text(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    r: Rect,
    text: &str,
    color: Color,
    size: f32,
) {
    sp::lcd(c, st, r, None);
    let text = fit_label(text, r.width() - 6.0, size);
    c.text(
        &TextRun::new(
            text,
            pt(r.center().x, r.center().y + f64::from(size) * 0.36),
            size,
            color,
        )
        .align(Align::Center)
        .weight(600),
    );
}

fn section_header(c: &mut dyn Canvas, st: &SeqTheme, r: Rect, title: &str, folded: bool) {
    let t = &st.base;
    c.fill_with(r.inset((-2.0, -1.0)), mix(t.plate, t.panel_bottom, 0.45));
    let cx = pt(r.x0 + 9.0, r.center().y);
    let mut p = BezPath::new();
    if folded {
        p.move_to(cx + Vec2::new(-1.5, -3.0));
        p.line_to(cx + Vec2::new(1.8, 0.0));
        p.line_to(cx + Vec2::new(-1.5, 3.0));
    } else {
        p.move_to(cx + Vec2::new(-3.0, -1.5));
        p.line_to(cx + Vec2::new(0.0, 1.8));
        p.line_to(cx + Vec2::new(3.0, -1.5));
    }
    c.stroke_with(p, 1.3, t.text_muted);
    c.text(
        &TextRun::new(
            title,
            pt(r.x0 + 16.0, r.center().y + 2.6),
            6.5,
            t.text_muted,
        )
        .weight(600)
        .spacing(0.9),
    );
}

fn knob_cell(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    pc: &PlacedCtrl,
    p: &ParamDescriptor,
    v: f32,
    accent: Color,
) {
    let r = pc.rect;
    let label_h = if pc.label.is_empty() {
        0.0
    } else {
        KNOB_LABEL_H
    };
    let radius = ((r.width() / 2.0 - 1.0).min((r.height() - label_h) / 2.0 - 1.0)).min(14.0);
    let center = pt(r.center().x, r.y0 + (r.height() - label_h) / 2.0);
    let scale = radius / (paint::KNOB_RING_R + 1.3);
    let bipolar = p.min < 0.0 && p.max > 0.0 && matches!(p.taper, Taper::Linear);
    c.push_transform(
        Affine::translate(center.to_vec2())
            * Affine::scale(scale)
            * Affine::translate(-center.to_vec2()),
    );
    paint::knob(
        c,
        &st.base,
        center,
        f64::from(p.to_normalized(v)),
        bipolar,
        accent,
    );
    c.pop_transform();
    if pc.param == TRIM_PARAM {
        // The trim reads its value at rest, in the place of the label (the section is INPUT).
        let text = trim_readout(c, v, r.width() - 2.0, st.base.text);
        c.text(
            &TextRun::new(text, pt(r.center().x, r.y1 - 3.0), 6.5, st.base.text)
                .align(Align::Center),
        );
    } else if !pc.label.is_empty() {
        c.text(
            &TextRun::new(
                pc.label.as_str(),
                pt(r.center().x, r.y1 - 3.0),
                6.5,
                st.base.text_muted,
            )
            .align(Align::Center)
            .spacing(0.4),
        );
    }
}

/// The param of the input trim knob, whose value the console shows at rest.
const TRIM_PARAM: &str = "input.gain";

/// The trim's value in dB with its sign, with the unit when `width` has room for it.
fn trim_readout(c: &mut dyn Canvas, db: f32, width: f64, color: Color) -> String {
    let db = if db.abs() < 0.05 { 0.0 } else { db };
    let with_unit = format!("{db:+.1} dB");
    let fits = c.text_width(&TextRun::new(with_unit.as_str(), pt(0.0, 0.0), 6.5, color));
    if fits <= width {
        with_unit
    } else {
        format!("{db:+.1}")
    }
}

fn slider_cell(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    r: Rect,
    p: &ParamDescriptor,
    v: f32,
    color: Color,
) {
    let t = &st.base;
    let track = Rect::new(r.x0, r.center().y - 4.0, r.x1, r.center().y + 4.0);
    c.fill_with(RoundedRect::from_rect(track, 2.0), t.lcd);
    let n = f64::from(p.to_normalized(v));
    if n > 0.0 {
        c.fill_with(
            RoundedRect::new(
                track.x0 + 1.0,
                track.y0 + 1.0,
                track.x0 + 1.0 + (track.width() - 2.0) * n,
                track.y1 - 1.0,
                1.5,
            ),
            color,
        );
    }
    let x = track.x0 + 1.0 + (track.width() - 2.0) * n;
    c.stroke_with(
        Line::new(pt(x, track.y0 - 1.5), pt(x, track.y1 + 1.5)),
        1.5,
        t.knob_pointer,
    );
}

fn button_color(st: &SeqTheme, param: &str, accent: Color) -> Color {
    match param {
        "mute" => st.mute,
        "solo" => st.solo,
        p if p.ends_with(".bypass") || p == "monitor.dim" => st.mute,
        _ => accent,
    }
}

#[allow(clippy::too_many_arguments, reason = "painting context")]
fn control(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    pc: &PlacedCtrl,
    p: &ParamDescriptor,
    v: f32,
    accent: Color,
    enabled: bool,
    hollow: bool,
) {
    let on = v >= (p.min + p.max) / 2.0;
    match pc.kind {
        CtrlKind::Knob => knob_cell(c, st, pc, p, v, accent),
        CtrlKind::Button => {
            let h = (pc.rect.height() - 4.0).min(15.0);
            let r = Rect::new(
                pc.rect.x0 + 2.0,
                pc.rect.center().y - h / 2.0,
                pc.rect.x1 - 2.0,
                pc.rect.center().y + h / 2.0,
            );
            let col = button_color(st, pc.param, accent);
            small_button(c, st, r, &pc.label, on.then_some(col), enabled, 6.8);
            if hollow && !on {
                paint::outline(c, r.inset(-0.5), 2.5, 1.2, col);
            }
        }
        CtrlKind::Slider => {
            let col = if hollow {
                accent.with_alpha(0.4)
            } else {
                accent
            };
            slider_cell(c, st, pc.rect, p, v, col);
        }
        CtrlKind::Choice => {
            let r = Rect::new(
                pc.rect.x0 + 2.0,
                pc.rect.y0 + 3.0,
                pc.rect.x1 - 2.0,
                pc.rect.y1 - 3.0,
            );
            lcd_text(
                c,
                st,
                r,
                &widget::format_value(p, v),
                mix(accent, Color::WHITE, 0.3),
                7.0,
            );
        }
        CtrlKind::Fader => fader(c, st, pc.rect, p, v, accent),
    }
}

pub(crate) fn fader(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    r: Rect,
    p: &ParamDescriptor,
    v: f32,
    accent: Color,
) {
    let t = &st.base;
    let x = r.x0 + 13.0;
    let (top, bottom) = (r.y0 + 8.0, r.y1 - 8.0);
    let marks: [(f32, &str); 7] = [
        (6.0, "+6"),
        (0.0, "0"),
        (-6.0, "-6"),
        (-12.0, "-12"),
        (-24.0, "-24"),
        (-48.0, "-48"),
        (f32::NEG_INFINITY, "-∞"),
    ];
    let mut shown = false;
    for (db, text) in marks {
        let n = if db == f32::NEG_INFINITY {
            fader_db(p, p.min)
                .filter(|d| *d == f32::NEG_INFINITY)
                .map(|_| 0.0)
        } else {
            fader_norm_at_db(p, db)
        };
        let Some(n) = n else { continue };
        shown = true;
        let y = bottom - (bottom - top) * n;
        let w = if db == 0.0 { 7.0 } else { 4.0 };
        c.stroke_with(
            Line::new(pt(x + 6.0, y), pt(x + 6.0 + w, y)),
            1.0,
            t.text_muted.with_alpha(0.7),
        );
        c.text(&TextRun::new(text, pt(r.x1 - 1.0, y + 2.5), 6.0, t.text_muted).align(Align::End));
    }
    if !shown {
        for i in 0..=4 {
            let y = top + (bottom - top) * f64::from(i) / 4.0;
            c.stroke_with(
                Line::new(pt(x + 6.0, y), pt(x + 10.0, y)),
                1.0,
                t.text_muted.with_alpha(0.6),
            );
        }
    }
    c.fill_with(
        RoundedRect::new(x - 2.5, top - 2.0, x + 2.5, bottom + 2.0, 2.5),
        t.knob_track,
    );
    let n = f64::from(p.to_normalized(v));
    let y = bottom - (bottom - top) * n;
    c.stroke_with(Line::new(pt(x, bottom), pt(x, y)), 2.0, accent);
    let cap = Rect::new(x - 11.0, y - 6.5, x + 11.0, y + 6.5);
    c.fill_with(
        RoundedRect::from_rect(cap + Vec2::new(0.0, 2.0), 2.0),
        Color::BLACK.with_alpha(0.5),
    );
    c.fill(
        &RoundedRect::from_rect(cap, 2.0).into(),
        &vello::peniko::Brush::Gradient(
            vello::peniko::Gradient::new_linear(pt(0.0, cap.y0), pt(0.0, cap.y1))
                .with_stops([t.knob_top, t.knob_bottom]),
        ),
    );
    c.stroke_with(
        Line::new(pt(cap.x0 + 3.0, y), pt(cap.x1 - 3.0, y)),
        1.4,
        t.knob_pointer,
    );
}

fn meter_color(st: &SeqTheme, db: f32) -> Color {
    if db >= -0.5 {
        st.meter_high
    } else if db >= -9.0 {
        st.meter_mid
    } else {
        st.meter_low
    }
}

/// Fills a meter bar from the bottom up to `db`, coloured by level zone (green, amber from
/// -9 dB, red from -0.5 dB).
fn zone_fill(c: &mut dyn Canvas, st: &SeqTheme, bar: Rect, db: f32, alpha: f32) {
    let top = meter_norm(db);
    if top <= 0.0 {
        return;
    }
    let zones = [
        (f32::NEG_INFINITY, -9.0f32),
        (-9.0, -0.5),
        (-0.5, f32::INFINITY),
    ];
    for (lo, hi) in zones {
        let n0 = if lo == f32::NEG_INFINITY {
            0.0
        } else {
            meter_norm(lo)
        };
        let n1 = if hi == f32::INFINITY {
            1.0
        } else {
            meter_norm(hi)
        }
        .min(top);
        if n1 <= n0 {
            continue;
        }
        let y0 = bar.y1 - bar.height() * n1;
        let y1 = bar.y1 - bar.height() * n0;
        c.fill_with(
            Rect::new(bar.x0, y0, bar.x1, y1),
            meter_color(st, lo.max(-60.0)).with_alpha(alpha),
        );
    }
}

fn meter_trough(c: &mut dyn Canvas, st: &SeqTheme, r: Rect) {
    for bar in meter_bars(r) {
        c.fill_with(RoundedRect::from_rect(bar, 1.5), st.base.lcd);
    }
    // 0 dB mark.
    let (_, b0) = meter_span(r);
    let y = b0.1 - (b0.1 - b0.0) * meter_norm(0.0);
    c.stroke_with(
        Line::new(pt(r.x0 + 12.0, y), pt(r.x1 - 12.0, y)),
        1.0,
        st.base.text_muted.with_alpha(0.7),
    );
}

/// (clip LED row, (top, bottom) of the bars).
fn meter_span(r: Rect) -> ((f64, f64), (f64, f64)) {
    ((r.y0, r.y0 + 4.0), (r.y0 + 6.0, r.y1))
}

fn meter_bars(r: Rect) -> [Rect; 2] {
    let (_, (t, b)) = meter_span(r);
    [
        Rect::new(r.x0, t, r.x0 + 11.0, b),
        Rect::new(r.x1 - 11.0, t, r.x1, b),
    ]
}

fn stereo_meter(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    r: Rect,
    m: Option<&MeterBallistics>,
    silenced: bool,
) {
    let ((c0, c1), _) = meter_span(r);
    for (ch, bar) in meter_bars(r).into_iter().enumerate() {
        let inner = bar.inset(-1.5);
        let led = Rect::new(bar.x0, c0, bar.x1, c1);
        let clip = m.is_some_and(|m| m.clip(ch));
        c.fill_with(
            RoundedRect::from_rect(led, 1.0),
            if clip { st.record } else { st.base.led_off },
        );
        let Some(m) = m else { continue };
        let h = inner.height();
        let alpha = if silenced { 0.35 } else { 1.0 };
        let peak = m.peak[ch].level_db;
        let rms = m.rms[ch].level_db;
        if st.base.glow.active() && !silenced && meter_norm(peak) > 0.0 {
            // The lit part of the bar glows in the colour of the zone it reaches.
            let lit = Rect::new(
                inner.x0,
                inner.y1 - h * meter_norm(peak),
                inner.x1,
                inner.y1,
            );
            st.base.glow.halo(c, lit, meter_color(st, peak));
        }
        zone_fill(c, st, inner, peak, 0.38 * alpha);
        zone_fill(c, st, inner, rms, alpha);
        let hold = m.peak[ch].hold_db;
        if meter_norm(hold) > 0.0 {
            let yh = inner.y1 - h * meter_norm(hold);
            c.fill_with(
                Rect::new(inner.x0, yh - 1.0, inner.x1, yh + 1.0),
                meter_color(st, hold).with_alpha(alpha),
            );
        }
    }
}

fn gr_bar(c: &mut dyn Canvas, st: &SeqTheme, r: Rect, gr_db: f32) {
    if gr_db <= 0.05 {
        return;
    }
    let inner = r.inset(-1.0);
    let w = inner.width() * f64::from((gr_db / GR_MAX_DB).clamp(0.0, 1.0)).sqrt();
    c.fill_with(
        Rect::new(inner.x1 - w, inner.y0, inner.x1, inner.y1),
        st.mute,
    );
    // The reduction in dB takes the place of the GR label while the bar moves.
    let label = Rect::new(r.x0, r.y0, r.x0 + GR_READOUT_W, r.y1);
    c.fill_with(RoundedRect::from_rect(label, 1.5), st.base.lcd);
    c.text(
        &TextRun::new(
            format!("-{gr_db:.1}"),
            pt(r.x0 + 2.0, r.y1 - 1.5),
            5.5,
            st.base.text,
        )
        .weight(700),
    );
}

/// Width of the numeric readout at the left end of a gain-reduction bar.
const GR_READOUT_W: f64 = 20.0;

fn gr_trough(c: &mut dyn Canvas, st: &SeqTheme, r: Rect) {
    c.fill_with(RoundedRect::from_rect(r, 1.5), st.base.lcd);
    c.text(&TextRun::new("GR", pt(r.x0 + 2.0, r.y1 - 1.5), 5.5, st.base.text_muted).weight(700));
}

fn record_strip(
    upper: &mut DisplayList,
    pinned: &mut DisplayList,
    st: &SeqTheme,
    s: &StripView,
    l: &StripLayout,
) {
    let t = &st.base;
    let soloed = s.on("solo");
    for sec in &l.sections {
        if sec.id == SectionId::Name {
            continue;
        }
        let c: &mut DisplayList = if l.is_pinned(sec.id) { pinned } else { upper };
        section_header(c, st, sec.header, sec.id.title(), sec.folded);
    }
    if let Some(desc) = s.desc {
        for pc in &l.controls {
            let Some(p) = desc.params.iter().find(|p| p.key == pc.param) else {
                continue;
            };
            let c: &mut DisplayList = if l.is_pinned(pc.section) {
                pinned
            } else {
                upper
            };
            let v = s.shown_value(pc.param, p);
            let enabled = !(pc.param == "mute" && soloed);
            let hollow = (pc.param == "mute" && s.silenced)
                || (pc.kind == CtrlKind::Slider && !send_on(s, pc.param));
            control(c, st, pc, p, v, s.accent, enabled, hollow);
            // A member of a VCA keeps its own fader position; a marker shows where it plays.
            if let (CtrlKind::Fader, Some((color, db))) = (pc.kind, s.vca)
                && db != 0.0
                && pc.param == "fader"
            {
                let pos = cv::pos_for_db(cv::effective_db(v, db));
                cv::effective_marker(c, pc.rect, f64::from(pos), color);
            }
        }
        if let (Some(r), Some(p)) = (l.fader_lcd, desc.param_by_key("fader")) {
            match s.vca {
                Some((color, db)) if db != 0.0 => {
                    let eff = cv::effective_db(s.value(p), db);
                    lcd_text(
                        pinned,
                        st,
                        r,
                        &db_text(eff),
                        mix(color, Color::WHITE, 0.35),
                        7.5,
                    );
                }
                _ => lcd_text(pinned, st, r, &fader_text(p, s.value(p)), t.text, 7.5),
            }
        }
    }
    record_inserts(
        upper,
        st,
        &l.insert_slots,
        &s.inserts,
        &s.insert_bypass,
        s.insert_scroll,
        s.accent,
    );
    if let Some(r) = l.gr_meter {
        gr_trough(upper, st, r);
    }
    if s.locked {
        // A locked strip is drawn dimmed: still readable, and it does not react.
        let veil = t.dim.with_alpha(0.3);
        upper.fill_with(Rect::new(0.0, 0.0, STRIP_W, l.upper_height), veil);
        pinned.fill_with(Rect::new(0.0, l.pinned_top, STRIP_W, l.name.y0), veil);
    }
    if let Some(r) = l.meter {
        meter_trough(pinned, st, r);
    }
    if let Some(r) = l.output {
        output_selector(pinned, st, r, &s.output, s.output_color, s.output_off);
    }
    name_plate(
        pinned,
        st,
        l.name,
        &s.name,
        &s.caption,
        s.accent,
        s.silenced,
        s.selected,
        s.source.is_some(),
        Some(s.meter_open),
        s.locked,
    );
    if let Some((color, _)) = s.vca {
        cv::chip(pinned, l.name, color);
    }
    // Latency by the name plate, only when there is some.
    if let (Some(r), Some(n)) = (l.latency, s.latency.filter(|n| *n > 0)) {
        pinned.text(
            &TextRun::new(
                format!("lat {n}"),
                pt(r.x1, r.y1 - 0.5),
                6.0,
                mix(t.cable_cv, Color::WHITE, 0.2),
            )
            .align(Align::End)
            .weight(600),
        );
    }
}

/// Draws an insert chain: one row per slot, a filled slot with its effect name, a B that is lit
/// while the effect is bypassed (when it has a bypass) and an x, the first empty slot as
/// "+ add", the rest dim and empty.
fn record_inserts(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    slots: &[Rect],
    inserts: &[(DeviceKey, String)],
    bypass: &[Option<bool>],
    first: usize,
    accent: Color,
) {
    let t = &st.base;
    for (row, r) in slots.iter().enumerate() {
        let i = first + row;
        match inserts.get(i) {
            Some((_, name)) => {
                let state = bypass.get(i).copied().flatten();
                let right = INSERT_E_W
                    + if state.is_some() {
                        INSERT_X_W + INSERT_B_W
                    } else {
                        INSERT_X_W
                    };
                let body = Rect::new(r.x0, r.y0, r.x1 - right, r.y1);
                let color = mix(accent, Color::WHITE, 0.3);
                let color = if state == Some(true) {
                    t.text_muted.with_alpha(0.6)
                } else {
                    color
                };
                lcd_text(c, st, body, name, color, 7.0);
                if let Some(on) = state {
                    small_button(
                        c,
                        st,
                        insert_b_rect(*r).inset((-1.0, -1.0)),
                        "B",
                        on.then_some(st.mute),
                        true,
                        6.0,
                    );
                }
                small_button(
                    c,
                    st,
                    insert_e_rect(*r, state.is_some()).inset((-1.0, -1.0)),
                    "E",
                    None,
                    true,
                    6.0,
                );
                let x = insert_x_rect(*r);
                lcd_text(c, st, x.inset((-1.0, 0.0)), "x", t.text_muted, 7.0);
            }
            None if i == inserts.len() && i < INSERT_SLOTS => {
                lcd_text(c, st, *r, "+ add", t.text_muted, 7.0);
            }
            None => lcd_text(c, st, *r, "—", t.text_muted.with_alpha(0.4), 7.0),
        }
    }
    // A chain longer than its rows shows a thin bar at the right edge: where the rows are.
    let rows = chain_rows(inserts.len());
    if let (Some(top), Some(bottom)) = (slots.first(), slots.last())
        && rows > slots.len()
    {
        let (y0, y1) = (top.y0, bottom.y1);
        let x1 = top.x1;
        c.fill_with(
            Rect::new(x1 - 1.5, y0, x1, y1),
            t.text_muted.with_alpha(0.25),
        );
        let h = (y1 - y0) * slots.len() as f64 / rows as f64;
        let y = y0 + (y1 - y0 - h) * first as f64 / (rows - slots.len()) as f64;
        c.fill_with(Rect::new(x1 - 1.5, y, x1, y + h), t.text_muted);
    }
}

fn send_on(s: &StripView, level_key: &str) -> bool {
    let on = level_key.replace(".level", ".on");
    s.on(&on)
}

/// A strip's output selector: the destination on a small display with a drop-down mark.
fn output_selector(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    r: Rect,
    text: &str,
    swatch: Option<Color>,
    muted: bool,
) {
    let t = &st.base;
    sp::lcd(c, st, r, None);
    let col = if text == "none" || muted {
        t.text_muted
    } else {
        t.text
    };
    // The colour of the bus the strip plays into, or the warning dot of a route to switched-off
    // channels (the strip is silent there).
    let shift = if let Some(color) = swatch {
        let dot = Rect::new(
            r.x0 + 3.0,
            r.center().y - 2.5,
            r.x0 + 8.0,
            r.center().y + 2.5,
        );
        c.fill_with(RoundedRect::from_rect(dot, 1.5), color);
        7.0
    } else if muted {
        c.fill_with(Circle::new(pt(r.x0 + 5.5, r.center().y), 2.5), t.warning);
        7.0
    } else {
        0.0
    };
    c.text(&TextRun::new(
        fit_label(text, r.width() - 16.0 - shift, 7.0),
        pt(r.x0 + 4.0 + shift, r.center().y + 2.5),
        7.0,
        col,
    ));
    let (cx, cy) = (r.x1 - 6.0, r.center().y);
    let mut tri = BezPath::new();
    tri.move_to(pt(cx - 3.0, cy - 1.5));
    tri.line_to(pt(cx + 3.0, cy - 1.5));
    tri.line_to(pt(cx, cy + 2.0));
    tri.close_path();
    c.fill_with(tri, t.text_muted);
}

/// The text field drawn over a bus name plate while its name is edited: the text, the
/// selection and the caret of the shared field.
fn rename_field(c: &mut dyn Canvas, st: &SeqTheme, plate: Rect, field: &TextField) {
    let t = &st.base;
    let r = plate.inset((-2.0, -2.0));
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.lcd);
    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.2, t.focus);
    field.paint(c, r, 10.0, 16.0, FieldColors::of(t), true);
}

#[allow(clippy::too_many_arguments, reason = "a plate is drawn from its parts")]
fn name_plate(
    c: &mut dyn Canvas,
    st: &SeqTheme,
    r: Rect,
    name: &str,
    caption: &str,
    accent: Color,
    dim: bool,
    selected: bool,
    jumps: bool,
    meter: Option<bool>,
    locked: bool,
) {
    let t = &st.base;
    let name_rect = r;
    let r = plate_rect(r);
    if selected {
        paint::outline(c, r.inset(1.5), 4.0, 1.6, t.highlight);
    }
    c.fill_with(RoundedRect::from_rect(r, 3.0), t.plate);
    c.fill_with(RoundedRect::new(r.x0, r.y0, r.x1, r.y0 + 3.0, 1.5), accent);
    let col = if dim { t.text_muted } else { t.text };
    // The name takes the room the lock and FFT buttons leave. A long one is set smaller (down to
    // 8) before it is cut, so "Drum machine" reads whole where "Drum ma." used to show.
    let (shown, size) = crate::paint::fit_label_shrink(
        c,
        name,
        r.width() - 8.0 - if meter.is_some() { 34.0 } else { 0.0 },
        10.0,
        8.0,
        700,
    );
    c.text(&TextRun::verbatim(&shown, pt(r.x0 + 5.0, r.y0 + 15.0), size, col).weight(700));
    c.text(
        &TextRun::new(caption, pt(r.x0 + 5.0, r.y1 - 3.5), 6.0, t.text_muted)
            .weight(600)
            .spacing(0.8),
    );
    let led = pt(r.x1 - 7.0, r.y1 - 6.0);
    c.fill_with(Circle::new(led, 2.2), if dim { t.led_off } else { accent });
    paint::padlock(c, &st.base, lock_rect(name_rect), locked);
    if let Some(lit) = meter {
        small_button(
            c,
            st,
            meter_rect(name_rect),
            "FFT",
            lit.then_some(t.highlight),
            true,
            BUTTON_TEXT,
        );
    }
    if jumps {
        for (jump, rect) in jump_rects(name_rect) {
            let label = if jump == Jump::Rack { "RACK" } else { "SEQ" };
            small_button(c, st, rect, label, None, true, BUTTON_TEXT);
        }
    }
}

fn record_master(
    upper: &mut DisplayList,
    pinned: &mut DisplayList,
    st: &SeqTheme,
    m: &StripView,
    l: &MasterLayout,
    return_names: &[String],
    (any_solo, any_mute, monitor_mono): (bool, bool, bool),
) {
    let t = &st.base;
    for sec in &l.sections {
        if sec.id == SectionId::Name {
            continue;
        }
        let c: &mut DisplayList = if sec.rect.x0 >= l.fader_x {
            pinned
        } else {
            upper
        };
        section_header(c, st, sec.header, sec.id.title(), false);
    }
    // Returns legend and slot numbers.
    if let Some(&(_, first)) = l.return_pickers.first().as_ref() {
        let y = first.y0 - 9.0;
        for (text, x) in [
            ("EFFECT", 56.0),
            ("LEVEL", 112.0),
            ("PAN", 142.0),
            ("M", 170.0),
        ] {
            upper.text(
                &TextRun::new(text, pt(x, y), 5.8, t.text_muted)
                    .align(Align::Center)
                    .spacing(0.6),
            );
        }
    }
    for (slot, r) in &l.return_pickers {
        upper.text(
            &TextRun::new(
                format!("{}", slot + 1),
                pt(8.0, r.center().y + 3.0),
                8.0,
                t.text_muted,
            )
            .align(Align::Center)
            .weight(700),
        );
        let name = return_names.get(*slot).map_or("", String::as_str);
        let (text, col) = if name.is_empty() {
            ("—", t.text_muted)
        } else {
            (name, mix(t.highlight, Color::WHITE, 0.2))
        };
        lcd_text(upper, st, *r, text, col, 7.5);
    }
    if let Some(desc) = m.desc {
        for pc in &l.controls {
            let Some(p) = desc.params.iter().find(|p| p.key == pc.param) else {
                continue;
            };
            let c: &mut DisplayList = if pc.rect.x0 >= l.fader_x {
                pinned
            } else {
                upper
            };
            // An FX return without an effect is drawn subdued.
            let unassigned = pc.section == SectionId::Returns
                && pc
                    .param
                    .strip_prefix("return")
                    .and_then(|r| r.split('.').next())
                    .and_then(|n| n.parse::<usize>().ok())
                    .is_some_and(|n| return_names.get(n - 1).is_none_or(String::is_empty));
            let accent = if unassigned {
                mix(t.text_muted, t.panel_bottom, 0.3)
            } else {
                t.highlight
            };
            control(
                c,
                st,
                pc,
                p,
                m.shown_value(pc.param, p),
                accent,
                true,
                false,
            );
        }
        if let (Some(r), Some(p)) = (l.fader_lcd, desc.param_by_key("fader")) {
            lcd_text(pinned, st, r, &fader_text(p, m.value(p)), t.text, 7.5);
        }
    }
    record_inserts(
        upper,
        st,
        &l.insert_slots,
        &m.inserts,
        &m.insert_bypass,
        m.insert_scroll,
        t.highlight,
    );
    if let Some(r) = l.gr_meter {
        gr_trough(upper, st, r);
    }
    if let Some(r) = l.meter {
        meter_trough(pinned, st, r);
    }
    small_button(
        pinned,
        st,
        l.clear_solo,
        "CLR S",
        any_solo.then_some(st.solo),
        true,
        6.8,
    );
    small_button(
        pinned,
        st,
        l.clear_mute,
        "CLR M",
        any_mute.then_some(st.mute),
        true,
        6.8,
    );
    small_button(
        pinned,
        st,
        l.mono,
        "MONO",
        monitor_mono.then_some(t.warning),
        true,
        7.0,
    );
    lcd_text(pinned, st, l.output_row, "MAIN 1+2", t.text_muted, 7.0);
    if m.locked {
        let veil = t.dim.with_alpha(0.3);
        upper.fill_with(Rect::new(0.0, 0.0, l.fader_x, l.upper_height), veil);
        pinned.fill_with(
            Rect::new(l.fader_x, l.pinned_top, MASTER_W, l.name.y0),
            veil,
        );
    }
    name_plate(
        pinned,
        st,
        l.name,
        "MASTER",
        "MAIN OUT",
        t.highlight,
        false,
        m.selected,
        false,
        Some(m.meter_open),
        m.locked,
    );
}

fn paint_menu(c: &mut dyn Canvas, st: &SeqTheme, m: &Menu) {
    let t = &st.base;
    m.list.paint_frame(c, st);
    for i in m.list.visible() {
        let (Some(rr), Some((label, item))) = (m.row_rect(i), m.item(i)) else {
            continue;
        };
        let disabled = *item == MenuItem::Disabled;
        if m.list.hover == Some(i) && !disabled {
            c.fill_with(RoundedRect::from_rect(rr, 3.0), t.browser_row);
        }
        let swatch = m.colors.get(i).copied().flatten();
        let shift = if swatch.is_some() { 12.0 } else { 0.0 };
        let text = fit_label(label, m.list.width - 24.0 - shift, 10.0);
        let col = if disabled || m.muted.get(i).copied().unwrap_or(false) {
            t.text_muted
        } else {
            t.text
        };
        if m.current == Some(i) {
            c.fill_with(Circle::new(pt(rr.x0 + 5.0, rr.y0 + 10.0), 2.0), t.highlight);
        }
        if let Some(color) = swatch {
            let dot = Rect::new(rr.x0 + 11.0, rr.y0 + 6.0, rr.x0 + 19.0, rr.y0 + 14.0);
            c.fill_with(RoundedRect::from_rect(dot, 2.0), color);
        }
        sp::label(
            c,
            &text,
            rr.x0 + 11.0 + shift,
            rr.y0 + 14.0,
            10.0,
            col,
            Align::Start,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_core::ParamId;

    const POS: ParamDescriptor = ParamDescriptor {
        id: ParamId(0),
        key: "fader",
        name: "Fader",
        min: 0.0,
        max: 1.0,
        default: 0.75,
        taper: Taper::Linear,
        unit: Unit::None,
        discrete: false,
    };
    const DB: ParamDescriptor = ParamDescriptor {
        min: -60.0,
        max: 6.0,
        default: 0.0,
        taper: Taper::Decibel,
        unit: Unit::Db,
        ..POS
    };
    const HZ: ParamDescriptor = ParamDescriptor {
        min: 20.0,
        max: 20_000.0,
        default: 1000.0,
        taper: Taper::Exponential,
        unit: Unit::Hz,
        ..POS
    };

    #[test]
    fn position_faders_use_the_s04_cubic_taper() {
        assert!(fader_db(&POS, 0.75).unwrap().abs() < 1e-5);
        assert!((fader_db(&POS, 1.0).unwrap() - 7.4963).abs() < 1e-3);
        assert_eq!(fader_db(&POS, 0.0), Some(f32::NEG_INFINITY));
        // Half the position below unity is three times the dB of an amplitude halving.
        assert!((fader_db(&POS, 0.375).unwrap() + 18.0618).abs() < 1e-3);
        assert_eq!(fader_text(&POS, 0.75), "0.0 dB");
        assert_eq!(fader_text(&POS, 1.0), "+7.5 dB");
        assert_eq!(fader_text(&POS, 0.0), "-inf dB");
    }

    #[test]
    fn db_faders_show_their_plain_value() {
        assert_eq!(fader_db(&DB, -6.0), Some(-6.0));
        assert_eq!(fader_db(&DB, -60.0), Some(f32::NEG_INFINITY));
        assert_eq!(fader_text(&DB, -6.0), "-6.0 dB");
        assert_eq!(fader_text(&DB, 3.0), "+3.0 dB");
        // Other units fall back to their own formatting.
        assert_eq!(fader_db(&HZ, 440.0), None);
        assert_eq!(fader_text(&HZ, 440.0), "440 Hz");
    }

    #[test]
    fn scale_marks_invert_the_display_mapping() {
        let n = fader_norm_at_db(&POS, 0.0).unwrap();
        assert!((n - 0.75).abs() < 1e-6, "{n}");
        let n = fader_norm_at_db(&POS, -6.0).unwrap();
        assert!((fader_db(&POS, POS.from_normalized(n as f32)).unwrap() + 6.0).abs() < 1e-3);
        let n = fader_norm_at_db(&DB, -6.0).unwrap();
        assert!((n - 54.0 / 66.0).abs() < 1e-6, "{n}");
        assert_eq!(fader_norm_at_db(&POS, 12.0), None);
        assert_eq!(fader_norm_at_db(&HZ, 0.0), None);
    }

    #[test]
    fn f5_toggles_and_shift_f5_maximises() {
        assert_eq!(
            console_shortcut(&Key::F(5), Modifiers::NONE),
            Some(UiAction::ToggleConsole)
        );
        assert_eq!(
            console_shortcut(&Key::F(5), Modifiers::SHIFT),
            Some(UiAction::MaximiseConsole)
        );
        assert_eq!(console_shortcut(&Key::F(5), Modifiers::CTRL), None);
        assert_eq!(console_shortcut(&Key::F(6), Modifiers::NONE), None);
        assert_eq!(console_shortcut(&Key::Char('m'), Modifiers::CTRL), None);
    }
}
