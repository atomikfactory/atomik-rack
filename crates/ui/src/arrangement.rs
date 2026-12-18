//! The arrangement view: a track list, a bar/beat ruler with a loop bar, and
//! lanes of clips on a snapped timeline, with automation editing inside automation clips.
//!
//! Hosting follows [`crate::RackView`]: `sync`, `handle` → [`UiAction`]s, `paint`. The view
//! lives in a sub-rectangle of the window ([`ArrangementView::set_bounds`], logical pixels);
//! events and bounds share the window's logical coordinates. The app passes the transport
//! position in with [`ArrangementView::set_playhead`]; there is no time source.
//!
//! Drags emit `SetClipGeometry` / `SetClipContent` (`SetAudioClip` for audio clips) with a
//! merge id per gesture (ids start at 2⁴⁰ so they never collide with the rack view's knob
//! drags) and finish with [`UiAction::EndMerge`].
//!
//! An undo or redo that takes away what a drag holds (the clip it drags, the point it moves) cancels
//! the drag without sending anything for it; the `EndMerge` and the close of a preview follow with
//! the answer to the next event.
//!
//! Audio: audio lanes draw their clips with a waveform from the peaks the host
//! hands in ([`ArrangementView::set_peaks`]; stereo is drawn as two stacked halves, channel 0
//! on top, mono at full height), fade-in / fade-out / gain handles
//! ([`ArrangementView::audio_handle_center`]) and trim edges. Audio track headers carry the
//! arm button, an input selector (cable commands) and a monitor button. File drops
//! ([`UiEvent::FileDrop`]) become [`UiAction::ImportAudio`], or [`UiAction::ImportMidi`] for
//! MIDI files.
//!
//! Track organisation (folders, track colours and comments, folded automation lanes, the
//! height presets) is in the `organise` submodule.

use crate::action::{ContextTarget, ImportTarget, TransportAction, UiAction};
use crate::audio::{self, InputSel, TempoMap, clip_frames, trim_start_audio};
use crate::canvas::{Align, Canvas, CanvasExt, TextRun, pt};
use crate::cursor::CursorHint;
use crate::event::{Key, Modifiers, PointerButton, UiEvent};
use crate::keymap::{CommandOutcome, GestureClass, Os, Role, Roles};
use crate::library_drop;
use crate::marker_edit::RangePart;
use crate::paint::fit_label;
use crate::pick_list::PickList;
use crate::quantize_panel::QuantizeAction;
use crate::seq_edit::{self, Selection, SpanPart};
use crate::seq_paint::{self as sp, SeqTheme};
use crate::step_drag::{PX_PER_STEP, StepDrag, wheel_steps};
use crate::tempo_lane::{self as lane, TEMPO_LANE_HEIGHT};
use crate::theme::{Theme, mix};
use crate::timeline::{Bars, PPQ, Quant, Snap, SnapGrid, TimeAxis, snap_floor, snap_round};
use crate::viewport::{SnapMode, Tool, ViewportState};
use crate::wave_paint::{MAX_COLUMNS, WaveChannel, WaveDetail, paint_channel};
use atomik_audio_file::PeakPyramid;
use atomik_core::ParamDescriptor;
use atomik_device_sdk::Registry;
use atomik_model::{
    AssetMeta, AudioClipContent, AutomationPoint, Clip, ClipContent, ClipId, ClipMove, Command,
    Curve, DeviceKey, FadeCurve, LaneKind, MeterEvent, RackDoc, RecSource, Song, SongCommand,
    TempoEvent, WorkflowCommand, WriteMode,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use vello::kurbo::{Affine, BezPath, Circle, Point, Rect, RoundedRect, Stroke};
use vello::peniko::Color;

mod ara_chips;
mod audio_edit;
mod crossfade_drag;
mod draw_series;
mod energy_lane;
mod folder_clips;
mod folder_fader;
mod ghost;
mod harmony_lanes;
mod header_band;
mod header_drop;
mod heights;
mod help;
mod inspector;
mod pattern_offset;
mod points;
pub use inspector::{ClipField, INSPECTOR_HEIGHT};
pub use pattern_offset::PatternOffsetShown;
pub use points::{PointField, PointShown};
mod lanes;
mod loops;
use loops::loop_handle_rect;
mod lane_move;
mod lane_range;
mod markers;
mod meters;
mod nav;
pub use nav::{OVERVIEW_HEIGHT, VSCROLL_WIDTH};
mod organise;
mod paint_cache;
mod pattern_lane;
mod restructure;
mod split;
pub use split::{
    DEFAULT_SPLIT_FRACTION, DIVIDER_HEIGHT, MAX_SPLIT_FRACTION, MIN_SPLIT_FRACTION, SplitPane,
    clamp_fraction as clamp_split_fraction,
};
mod static_handle;
mod stretch;
mod takes;
mod tempo;
mod track_move;
mod video_row;

pub use crate::wave_paint::PlayedWave;
pub use ara_chips::{AraClipState, AraMark};
pub use audio_edit::AudioMenu;
pub use energy_lane::ENERGY_LANE_HEIGHT;
pub use ghost::TakeGhost;
pub use harmony_lanes::{CHORD_LANE_HEIGHT, KEY_LANE_HEIGHT};
pub use header_drop::HeaderDrop;
pub use heights::{
    COMPACT_BELOW, MAX_ROW_HEIGHT, MAX_TRACK_ZOOM, MIN_ROW_HEIGHT, MIN_TRACK_ZOOM, TRACK_ZOOM_STEP,
    clamp_track_zoom, scaled_height,
};
pub use lanes::LaneMenu;
pub use markers::{MARKER_LIST_WIDTH, MARKER_STRIP_HEIGHT};
pub use meters::{MeterSource, TrackLevel, TrackMeterInfo};
pub use organise::{
    FOLDED_LANE_HEIGHT, FOLDER_ROW_HEIGHT, FolderButton, HEIGHT_LARGE, HEIGHT_SMALL, HeightPreset,
    OrgMenu, TRACK_INDENT,
};
pub use takes::{TAKE_GROUP_HEIGHT, TAKE_ROW_HEIGHT, take_color};
pub use tempo::TempoMenu;
pub use track_move::TrackDrop;
pub use video_row::{
    VIDEO_ROW_COLLAPSED, VIDEO_ROW_HEIGHT, VIDEO_THUMB_HEIGHT, VideoFeed, VideoSlot,
};

/// Width of the track list.
pub const TRACK_LIST_WIDTH: f64 = 208.0;

/// The id of the clip a frozen track plays as ([`atomik_model::Frozen::clip`]): no lane has a
/// clip with it, so it is never selected, hit or edited.
const FROZEN_CLIP: ClipId = ClipId(0);

/// The ice blue of everything frozen: the snowflake in the header and the render's clip.
pub(crate) const ICE: Color = Color::new([0.55, 0.82, 0.97, 1.0]);
/// Height of the ruler (bar labels above the loop band).
pub const RULER_HEIGHT: f64 = 40.0;
const LABEL_BAND: f64 = 18.0;
/// Height of a track's note lane.
pub const TRACK_HEIGHT: f64 = 60.0;
/// Height of an automation lane.
pub const LANE_HEIGHT: f64 = 52.0;
/// Height of an "add track" row.
pub const ADD_ROW_HEIGHT: f64 = 28.0;
const CLIP_HEADER: f64 = 12.0;
/// A clip rectangle shorter than this (a track under 32 px) has no header: a note clip is drawn
/// as stacked bars over its whole height, and the mute button is left out.
const STACKED_BELOW: f64 = 26.0;
/// Side of the mute button at the right end of a clip header.
const MUTE_BUTTON: f64 = 10.0;
/// Space the fade-out handle of an audio clip takes at the right end of the header.
const AUDIO_HANDLE_INSET: f64 = 12.0;
const EDGE_PX: f64 = 6.0;
const DRAG_THRESHOLD: f64 = 3.0;
/// The smallest side of a magnifier rectangle that counts as a zoom to it.
const ZOOM_BAND_MIN: f64 = 8.0;
/// How far from the playhead, a marker line or a loop locator a press still grabs it.
const LINE_GRAB: f64 = 3.0;
/// The height of the playhead's flag at the bottom of the ruler.
const PLAYHEAD_FLAG: f64 = 9.0;
/// Width and height of a flag (L, R, E) hanging from its line in the lower band of the ruler,
/// and the step between the two rows a flag can sit in (flags that would cover each other take
/// the second row).
const FLAG_W: f64 = 11.0;
const FLAG_H: f64 = 9.0;
const POINT_RADIUS: f64 = 6.0;
const SCROLL_STEP: f64 = 48.0;
/// Height of the horizontal scrollbar along the bottom of the timeline.
const HSCROLL_HEIGHT: f64 = 12.0;
const ZOOM_STEP: f64 = 1.15;
/// Zoom factor of the zoom commands (H and G).
const ZOOM_KEY: f64 = 1.25;
const MENU_W: f64 = 200.0;
const MENU_ROWS: usize = 12;
const MERGE_BASE: u64 = 1 << 40;
/// Default zoom: logical pixels per 4/4 bar.
pub const DEFAULT_BAR_PX: f64 = 96.0;
/// Minimum clip length with snapping off (a 64th note).
const MIN_TICKS: i64 = PPQ / 16;
/// Header controls of a note track.
const NOTE_BUTTONS: [TrackButton; 6] = [
    TrackButton::Expand,
    TrackButton::Mute,
    TrackButton::Solo,
    TrackButton::Arm,
    TrackButton::AddLane,
    TrackButton::Keys,
];
/// Header controls of a note track that holds controller lanes of its own: the same, with the
/// badge that opens them.
const NOTE_BUTTONS_CC: [TrackButton; 7] = [
    TrackButton::Expand,
    TrackButton::Mute,
    TrackButton::Solo,
    TrackButton::Arm,
    TrackButton::AddLane,
    TrackButton::Keys,
    TrackButton::Controllers,
];
/// Header controls of an automation track (no solo, arm or note lane to add to; the lane picker
/// adds and removes its lanes).
const AUTOMATION_BUTTONS: [TrackButton; 3] =
    [TrackButton::Expand, TrackButton::Mute, TrackButton::AddLane];
/// Header controls of an audio track.
const AUDIO_BUTTONS: [TrackButton; 7] = [
    TrackButton::Expand,
    TrackButton::Mute,
    TrackButton::Solo,
    TrackButton::Arm,
    TrackButton::Input,
    TrackButton::Monitor,
    TrackButton::Tuner,
];
/// Monitor mode `auto` of the audio track device (`off` = 0, `auto` = 1, `on` = 2).
const MONITOR_AUTO: u8 = 1;
/// Frame rate assumed for an audio clip whose asset is missing from the pool.
const DEFAULT_RATE: u32 = 48_000;
/// Edge length of a fade handle.
const HANDLE: f64 = 8.0;
/// How far a fade handle stays inside the clip edges.
const HANDLE_INSET: f64 = 5.0;
/// Narrowest audio clip that shows a gain handle.
const GAIN_MIN_WIDTH: f64 = 64.0;
/// Gain handle size.
const GAIN_W: f64 = 28.0;
const GAIN_H: f64 = 6.0;

/// A handle on an audio clip (see [`ArrangementView::audio_handle_center`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioHandle {
    /// Fade-in length (top left; drag horizontally).
    FadeIn,
    /// Fade-out length (top right; drag horizontally).
    FadeOut,
    /// Clip gain (the line across the clip; drag vertically, Shift = fine).
    Gain,
}

/// A control in a track's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackButton {
    /// Mute toggle.
    Mute,
    /// Solo toggle.
    Solo,
    /// Record-arm toggle.
    Arm,
    /// Show or hide the automation lanes.
    Expand,
    /// Open the "add automation lane" param picker (note tracks).
    AddLane,
    /// Open the input selector (audio tracks).
    Input,
    /// Cycle the monitor mode off / auto / on (audio tracks).
    Monitor,
    /// Show or hide the track's tuner (audio tracks, two-line headers).
    Tuner,
    /// The arrow that marks the track receiving the master keyboard; in Separated mode a click
    /// sends the keyboard to this track (note tracks).
    Keys,
    /// The CC badge of a note track that holds controller lanes of its own (it is not there
    /// otherwise, nor on a compact row): a click opens the lanes in the piano roll.
    Controllers,
}

/// A button in the corner above the track list: the master mute and solo clear every track's,
/// QUANT quantizes the selected clips, the last switches Manual Rec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerButton {
    /// Clear every mute.
    ClearMutes,
    /// Clear every solo.
    ClearSolos,
    /// Quantize the selected clips with the quantize panel's last settings (a right click opens
    /// the panel).
    Quantize,
    /// Manual Rec: selecting a track does not arm it.
    ManualRec,
}

impl CornerButton {
    /// Every button, left to right.
    pub const ALL: [CornerButton; 4] = [
        CornerButton::ClearMutes,
        CornerButton::ClearSolos,
        CornerButton::Quantize,
        CornerButton::ManualRec,
    ];
}

/// A control in the header of a lane: the automation lanes have fold, arm, write mode, mute and
/// delete, the note lanes the mute button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneButton {
    /// Mute the note lane, or unmute it.
    Mute,
    /// Solo the note lane, or unsolo it.
    Solo,
    /// Fold the lane to a thin strip, or unfold it (the chevron at the left of the header).
    Fold,
    /// Arm the lane for automation recording.
    Arm,
    /// Cycle the write mode: Overwrite, Touch, Latch.
    Mode,
    /// Delete the automation lane (the X at the right end of its header).
    Delete,
}

#[derive(Debug, Clone, PartialEq)]
enum RowKind {
    Lane {
        track: usize,
        lane: usize,
    },
    /// The header row of folder `group`, above its first track.
    Folder {
        group: u32,
    },
    AddTrack(DeviceKey),
    AddAudio,
    /// The comp strip of take group `group` under the note or audio lane that holds it.
    TakeGroup {
        track: usize,
        group: u32,
    },
    /// The row of take `take` of an open group.
    Take {
        track: usize,
        group: u32,
        take: usize,
    },
}

/// The VCA group a track's channel is in: the colour of the bar on its header and the group id a
/// header dropped on the bar joins.
#[derive(Debug, Clone, PartialEq)]
struct VcaChip {
    color: Color,
    group: u32,
}

#[derive(Debug, Clone, PartialEq)]
struct Row {
    kind: RowKind,
    y: f64,
    h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipPart {
    Body,
    Header,
    Edge,
    AutoBody,
    Point(usize),
    EdgeStart,
    FadeIn,
    FadeOut,
    Gain,
    /// A point of the gain envelope of an audio clip.
    GainPoint(usize),
    /// The loop handle in the upper right corner of the body.
    LoopHandle,
    /// The mute button in the header strip.
    Mute,
    /// The handle at the end of the crossfade zone of an audio clip: drag it to change the
    /// crossfade's length.
    CrossfadeLength,
}

#[derive(Debug, Clone, PartialEq)]
enum Hit {
    Snap,
    Tool(Tool),
    /// A button of the corner under the snap selector.
    CornerButton(CornerButton),
    Corner,
    /// The bottom edge of the header of track `i` (drag to resize the track).
    TrackEdge(usize),
    RulerLabel,
    /// The lower band of the ruler away from the flags and lines: a press locates like the
    /// bar labels do.
    RulerBand,
    /// The playhead: its flag in the ruler, or its line in the grid (a drag locates).
    Playhead,
    /// A loop locator in the ruler (`true`: the right one); a drag moves it.
    LoopEdge(bool),
    /// The song End in the ruler: its flag at the top of the lower band, or its line below it.
    EndMark,
    /// The line of a marker in the grid (the same grab as the marker's label in the strip).
    MarkerLine(u32),
    /// A point of the tempo lane.
    TempoPoint(usize),
    /// The tempo lane away from its points.
    TempoLane,
    /// The energy lane.
    EnergyLane,
    /// The key or chord lane.
    Harmony(harmony_lanes::HarmonyHit),
    /// The chevron in the video row header cell.
    VideoToggle,
    /// The video row header cell.
    VideoHeader,
    /// The bar of the film in the video row.
    VideoBar(video_row::VideoPart),
    /// The arm button in the tempo lane's header.
    TempoArm,
    /// The meter tag of change `i` in the ruler.
    MeterTag(usize),
    /// The marker strip away from its markers and ranges (`true`: the row of markers).
    MarkerStrip(bool),
    /// A marker of the strip.
    Marker(u32),
    /// A range of the strip, and the part of it under the pointer.
    Range(u32, RangePart),
    /// The marker list.
    Panel(markers::ListHit),
    /// The chevron of a folder row.
    FolderToggle(u32),
    /// A button of a folder row.
    FolderButton(u32, FolderButton),
    /// The level bar of a folder row (`folder_fader.rs`).
    FolderFader(u32),
    /// A folder row away from its controls (the name; the timeline part).
    Folder(u32),
    /// A folder clip of a folder row: the folder and the index of the bar.
    FolderClip(u32, usize),
    /// The note mark of the header of a track with a comment.
    Comment(usize),
    Button(usize, TrackButton),
    /// A control in the header of automation lane `lane` of track `track`.
    LaneButton(usize, usize, LaneButton),
    /// The label of the header of note lane `lane` of track `track` (also the chip of lane 0).
    NoteLaneHeader(usize, usize),
    /// The name in the header of track `i` (a double-click types a new one).
    TrackName(usize),
    /// The level meter in the header of audio track `i` (a click clears its clip lamp).
    TrackMeter(usize),
    Header(usize),
    AddTrack(DeviceKey),
    AddAudio,
    HScroll,
    /// The overview strip under the ruler.
    Overview,
    /// The vertical scrollbar along the right edge of the lanes.
    VScroll,
    /// A vertical zoom button under it: `true` is the plus.
    VZoom(bool),
    Menu(usize),
    Clip {
        track: usize,
        lane: usize,
        id: ClipId,
        part: ClipPart,
    },
    Lane {
        track: usize,
        lane: usize,
    },
    /// The handle of the static value of automation lane `lane` of track `track`.
    StaticHandle(usize, usize),
    /// The chevron of a take group's strip (opens or closes its take rows).
    TakeToggle(u32),
    /// The FLATTEN button of a take group.
    TakeFlatten(u32),
    /// The name of a take: a click picks it.
    TakePick(u32, usize),
    /// The cross of a take.
    TakeDelete(u32, usize),
    /// A take row's timeline part: a drag comps a range from the take.
    TakeSpan(u32, usize),
    /// A group's comp strip.
    TakeStrip(u32),
    Empty,
}

#[derive(Debug, Clone)]
struct Menu {
    device: DeviceKey,
    kind: MenuKind,
    items: Vec<(String, String)>,
    /// The panel, its scrolling and the hover row.
    list: PickList,
    /// The row of the current choice (input menu), drawn lit.
    current: Option<usize>,
    /// Rows drawn with a check mark (the lanes the track has, in the parameter menu).
    checked: Vec<bool>,
}

/// What a menu row does.
#[derive(Debug, Clone)]
enum MenuKind {
    /// Add an automation lane for the row's param, or remove it when the row is checked.
    Param,
    /// Choose the audio input; row `i` selects `options[i]`.
    Input(Vec<InputSel>),
    /// Do the action of row `i` (the menu of a take row or comp strip, or the pattern menu).
    Takes(Vec<UiAction>),
    /// Do the row of a key or chord lane menu (kept apart: it belongs to no track).
    Harmony(Vec<harmony_lanes::HarmonyRow>),
}

impl Menu {
    /// A menu at `origin` whose first shown row is `top`.
    fn new(
        device: DeviceKey,
        kind: MenuKind,
        items: Vec<(String, String)>,
        origin: Point,
        top: usize,
    ) -> Self {
        let list = PickList::new(origin, MENU_W, MENU_ROWS, items.len(), top);
        Self {
            device,
            kind,
            items,
            list,
            current: None,
            checked: Vec::new(),
        }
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

/// The locator a modified press in the ruler sets, `Some(false)` the left one, `Some(true)` the
/// right one. On macOS Alt sets the left and Cmd the right; on Windows and Linux Ctrl sets the
/// left and Alt the right. Both together (Ctrl+Alt is the no-snap hold) set none.
fn locator_edge(m: Modifiers) -> Option<bool> {
    locator_edge_on(m, Os::host() == Os::Mac)
}

/// [`locator_edge`] for the macOS order (`mac`) or the Windows and Linux one.
fn locator_edge_on(m: Modifiers, mac: bool) -> Option<bool> {
    match (m.alt, m.command()) {
        (true, false) => Some(!mac),
        (false, true) => Some(mac),
        _ => None,
    }
}

/// The loop range with one locator moved to `t`: the other one stays unless the range would
/// shrink under `min`, then it gives way (the left one stops at zero).
fn locator_range(range: (i64, i64), right: bool, t: i64, min: i64) -> (i64, i64) {
    let (a, z) = range;
    if right {
        if t >= a + min {
            (a, t)
        } else {
            let a = (t - min).max(0);
            (a, (a + min).max(t))
        }
    } else {
        (t, z.max(t + min))
    }
}

/// What a ruler flag marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlagKind {
    Left,
    Right,
    End,
}

/// A flag of the ruler: its line at `x`, the side it hangs to and its row.
#[derive(Debug, Clone, Copy)]
struct Flag {
    kind: FlagKind,
    x: f64,
    right: bool,
    row: usize,
}

impl Flag {
    /// The painted body, hanging from the line at `top`.
    fn body(&self, top: f64) -> Rect {
        let (x0, x1) = if self.right {
            (self.x, self.x + FLAG_W)
        } else {
            (self.x - FLAG_W, self.x)
        };
        Rect::new(x0, top, x1, top + FLAG_H)
    }

    fn label(&self) -> &'static str {
        match self.kind {
            FlagKind::Left => "L",
            FlagKind::Right => "R",
            FlagKind::End => "E",
        }
    }
}

// One drag lives at a time and is rebuilt on every pointer event anyway: the audio variant holds
// whole clips, and boxing them would only add an allocation per drag.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
enum Drag {
    None,
    /// A track header is dragged to another place of the list (`OrgUi::mv` has the state).
    TrackMove,
    /// The bar of the film is dragged or trimmed (`VideoUi::drag` has the state).
    Video,
    /// A note lane header is dragged to another place among the note lanes (`OrgUi::lane_mv`).
    LaneMove,
    /// A rubber band is dragged over the track headers (`OrgUi::band`).
    HeaderBand,
    /// The bottom edge of a track header is dragged (`HeightUi::drag` has the state).
    Height,
    /// A key change or a chord is dragged (`HarmonyUi::drag` has the state).
    Harmony,
    Move {
        start: Point,
        grabbed_start: i64,
        originals: Vec<Clip>,
        merge: u64,
        moved: bool,
        emitted: bool,
        last_dt: i64,
        reselect: Option<ClipId>,
        /// Ctrl pressed on a selected clip: a drag copies the selection, a click without a
        /// drag takes the clip out of it again.
        toggle_off: Option<ClipId>,
        /// A drag drops copies (Ctrl at the press); the clips themselves stay put meanwhile.
        copy: bool,
        /// The `(track, lane)` of the grabbed clip, and the one under the pointer now (`None`
        /// over a row that is no lane).
        grab: (usize, usize),
        over: Option<(usize, usize)>,
        /// A folder clip is dragged: the clips move in time only and keep their tracks and
        /// lanes whatever row the pointer is over.
        horizontal: bool,
    },
    /// A rubber band over the lanes: the clips it touches are the selection (plus `base`).
    Marquee {
        start: Point,
        end: Point,
        /// The selection at the press, kept when the band adds (Shift or Ctrl).
        base: BTreeSet<ClipId>,
        moved: bool,
        /// The eraser's band: the clips it touches are deleted on the release, the selection
        /// is not touched.
        erase: bool,
    },
    /// The magnifier is dragged: the rectangle fills the view on the release.
    Zoom {
        start: Point,
        end: Point,
        moved: bool,
        /// Shift at the press: a click zooms out.
        out: bool,
    },
    Resize {
        start: Point,
        clip: Clip,
        /// The other selected clips: each takes the grabbed clip's change of length.
        others: Vec<Clip>,
        merge: u64,
        moved: bool,
        emitted: bool,
        loop_mode: bool,
        /// The loop handle: the clip grows by repeating what it shows.
        looping: bool,
        /// The loop handle of a selection of several clips: the selection is repeated as
        /// copies (see `loops.rs`) instead of one clip looping.
        repeat: Option<loops::RepeatDrag>,
        last: (i64, Option<i64>),
    },
    /// The left edge of note and automation clips: the start moves, the end stays.
    Trim {
        start: Point,
        /// The grabbed clip first, then the other selected clips that are not audio.
        originals: Vec<Clip>,
        merge: u64,
        moved: bool,
        emitted: bool,
        /// How far the starts have moved so far.
        applied: i64,
    },
    /// A clip edge dragged with the stretch role (`stretch.rs`): every selected clip changes
    /// length by one ratio about its own fixed edge, the content with it.
    Stretch {
        start: Point,
        /// The grabbed clip as it was at the press.
        clip: Clip,
        /// The grabbed clip and the other selected clips as they were at the press.
        originals: Vec<Clip>,
        /// The start edge is grabbed (the end stays), else the end edge.
        from_start: bool,
        /// The whole selection scales about its earliest start (the scale-selection role)
        /// instead of each clip about its own fixed edge.
        whole: bool,
        moved: bool,
        /// The host holds a preview that the release accepts.
        open: bool,
        /// The tempo percentage of the last step sent.
        last: Option<f64>,
    },
    /// The crossfade zone at the start of an audio clip dragged (`crossfade_drag.rs`): the cut
    /// and the crossfade move together, or with `length` the handle at the zone's end changes
    /// how long the crossfade is.
    Crossfade {
        start: Point,
        /// The later clip as it was at the press.
        clip: Clip,
        /// The tick that follows the pointer: the later clip's start, or the zone's end.
        anchor: i64,
        /// The handle at the zone's end is dragged.
        length: bool,
        /// The furthest the zone may move (or grow) earlier and later, in ticks.
        min: i64,
        max: i64,
        moved: bool,
        /// The host holds a preview that the release accepts.
        open: bool,
        /// The distance of the last step sent.
        last: Option<i64>,
    },
    /// The speaker tool is held on an audio clip: the audition stops on the release.
    Audition,
    /// The razor dragged over a lane: the range is cut out on the release (a press without a
    /// drag splits the clip under it).
    Razor {
        start: Point,
        track: usize,
        lane: usize,
        /// The clip a click without a drag splits.
        clip: Option<ClipId>,
        t0: i64,
        t1: i64,
        moved: bool,
        /// The copy role was held at the last move: the range is copied, not cut out.
        copy: bool,
    },
    Draw {
        start: Point,
        device: DeviceKey,
        lane: usize,
        automation: bool,
        t0: i64,
        t1: i64,
        moved: bool,
        modifiers: Modifiers,
        /// The pencil is the effective tool: a click without a drag draws a one-bar clip.
        pencil: bool,
    },
    Point {
        start: Point,
        id: ClipId,
        merge: u64,
        shift: i64,
        top: f64,
        height: f64,
        param: ParamDescriptor,
        original: Vec<AutomationPoint>,
        points: Vec<AutomationPoint>,
        index: usize,
        moved: bool,
        emitted: bool,
        last: Vec<AutomationPoint>,
    },
    /// A segment of an automation clip is bent: the curve follows the pointer's height at the
    /// middle of the segment (see [`seq_edit::bend_to`]); a click without a drag straightens it.
    Bend {
        start: Point,
        id: ClipId,
        merge: u64,
        top: f64,
        height: f64,
        param: ParamDescriptor,
        original: Vec<AutomationPoint>,
        /// The first point of the segment.
        index: usize,
        moved: bool,
        emitted: bool,
        last: Vec<AutomationPoint>,
    },
    /// Drawing a series of automation points with the pencil.
    Series(Box<draw_series::SeriesDrag>),
    /// The handle of a lane's static value is dragged (`static_handle.rs`).
    Static(Box<static_handle::StaticDrag>),
    /// The level bar of a folder row is dragged (`folder_fader.rs`).
    FolderFader(Box<folder_fader::FaderDrag>),
    /// A time range is dragged on a lane (`lane_range.rs`).
    Range(Box<lane_range::RangeDrag>),
    /// Dragging the snap selector: up steps through the resolutions, a press without a drag
    /// cycles forward on release.
    Snap {
        steps: StepDrag,
    },
    /// Dragging the playhead: every new snapped tick is located.
    Playhead {
        /// The pointer's offset from the playhead at the press (zero when it was placed there).
        grab: i64,
        last: i64,
    },
    /// Dragging the song End: the new End is committed on release.
    End {
        start: Point,
        original: i64,
        end: i64,
        moved: bool,
    },
    /// Dragging a loop locator: the range is committed on release.
    LoopEdge {
        start: Point,
        right: bool,
        original: (i64, i64),
        range: (i64, i64),
        moved: bool,
    },
    /// Moving a point of the tempo lane.
    TempoPoint {
        start: Point,
        index: usize,
        original: Vec<TempoEvent>,
        /// The BPM scale at the press (it stays put while the point moves).
        range: (f64, f64),
        merge: u64,
        moved: bool,
        emitted: bool,
        last: Vec<TempoEvent>,
    },
    /// Moving a meter change to another bar.
    Meter {
        start: Point,
        index: usize,
        original: Vec<MeterEvent>,
        merge: u64,
        moved: bool,
        emitted: bool,
        last: Vec<MeterEvent>,
    },
    /// Moving or resizing a marker or range ([`markers::MarkDrag`] holds the gesture).
    Mark,
    Pan {
        last: Point,
    },
    /// Comping a range from a take: a drag across a take row (see `takes`).
    Comp {
        start: Point,
        group: u32,
        take: usize,
        t0: i64,
        t1: i64,
        moved: bool,
        mode: takes::CompDrag,
    },
    /// Dragging the horizontal scrollbar thumb; `grab` is the x offset inside the thumb.
    HScroll {
        grab: f64,
    },
    /// Dragging the vertical scrollbar thumb.
    VScroll(nav::VGrab),
    /// Dragging the visible-range rectangle of the overview strip (or one of its edges);
    /// `total` is the span the strip showed when the drag began.
    Overview {
        grab: crate::overview::OverviewGrab,
        total: f64,
    },
    /// A fade, gain or left-trim gesture on an audio clip.
    Audio {
        start: Point,
        clip: Clip,
        content: AudioClipContent,
        grab: AudioGrab,
        rate: u32,
        asset_frames: u64,
        merge: u64,
        moved: bool,
        emitted: bool,
        last: (i64, i64, AudioClipContent),
        /// The other selected audio clips of a start trim: each trims by the same distance
        /// (as far as its own file allows).
        others: Vec<AudioOther>,
    },
}

/// A selected audio clip that follows the start trim of the grabbed one.
#[derive(Debug, Clone)]
struct AudioOther {
    clip: Clip,
    content: AudioClipContent,
    rate: u32,
    asset_frames: u64,
    /// What the clip was last given.
    last: (i64, i64, AudioClipContent),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum AudioGrab {
    FadeIn,
    FadeOut,
    /// The gain scale: `(top y, height)`.
    Gain(f64, f64),
    TrimStart,
    /// An envelope point: `(index, top y, height)` of the gain scale.
    EnvPoint(usize, f64, f64),
}

/// The arrangement view. See the module documentation for hosting.
#[derive(Debug)]
pub struct ArrangementView {
    st: SeqTheme,
    bounds: Rect,
    scale: f64,
    axis: TimeAxis,
    scroll_y: f64,
    snap: Snap,
    vp: ViewportState,
    song: Arc<Song>,
    synced: bool,
    /// The document revision [`Self::sync_at`] last synced at (`None` after a plain [`Self::sync`]).
    synced_rev: Option<u64>,
    /// The revision of the document the host hands the next calls (see [`Self::set_doc_revision`]).
    doc_rev: Option<u64>,
    device_sig: Vec<(DeviceKey, String, String, Option<[u8; 3]>)>,
    /// The colour chip of each track whose console channel is in a VCA group (the group's colour,
    /// a neutral grey when it has none).
    vca_chips: BTreeMap<DeviceKey, VcaChip>,
    /// The level bar of each folder that plays into a bus or has a VCA group following it.
    folder_faders: BTreeMap<u32, folder_fader::FolderFader>,
    /// The console channel of each track that has one (the strips a header drag assigns).
    track_channels: BTreeMap<DeviceKey, DeviceKey>,
    rows: Vec<Row>,
    content_height: f64,
    lane_params: Vec<Vec<Option<ParamDescriptor>>>,
    collapsed: BTreeSet<DeviceKey>,
    /// The automation lane that follows the selected parameter (view state): drawn highlighted
    /// and shown open even when it is folded.
    follow: Option<(DeviceKey, String)>,
    /// The followed lane was folded by hand: it stays folded until the followed parameter
    /// changes or the lane is unfolded (view state).
    follow_folded: bool,
    /// Selecting a track does not arm it (the app's Manual Rec switch): view state.
    manual_rec: bool,
    /// The track that receives the master keyboard (its header arrow is lit): view state set by
    /// the app.
    keys_track: Option<DeviceKey>,
    /// Master keyboard Separated mode: the header arrows can be clicked to choose the track.
    keys_separated: bool,
    /// A reveal of the followed lane waits for the next rebuild of the rows.
    reveal_pending: bool,
    selection: Selection<ClipId>,
    /// The selected track (a click on its header or the Up and Down keys): view state.
    selected_track: Option<DeviceKey>,
    /// The note lane picked per track (the lane recordings, pastes and imports land on): view
    /// state, not saved.
    note_lane_sel: BTreeMap<DeviceKey, usize>,
    /// The note lanes armed to record together, per track (view state, not saved): a take goes
    /// to each of them. A track without any records to its selected lane only.
    note_lane_rec: BTreeMap<DeviceKey, BTreeSet<usize>>,
    /// The automation lane whose header was pressed last (view state): what the lane items of
    /// the track header menu act on.
    picked_lane: Option<(DeviceKey, String)>,
    /// The extra note lane whose header was pressed last (view state): Delete removes it, not
    /// its track.
    picked_note_lane: Option<(DeviceKey, usize)>,
    /// The selected automation points of one clip (positions in its point list).
    point_sel: Option<(ClipId, BTreeSet<usize>)>,
    menu: Option<Menu>,
    drag: Drag,
    /// What the host is still owed for a drag that an undo or redo cut short (see
    /// [`Self::drop_orphaned_drag`]): sent with the answer to the next event.
    lost_drag: Vec<UiAction>,
    /// The time range selected on one lane (`lane_range.rs`).
    range_sel: Option<lane_range::LaneRange>,
    /// Where the last press on an empty stretch of a lane was (a click or a right-click): the
    /// track and the song tick. Any other press, a track selection, a copy or a paste forgets it.
    lane_click: Option<(DeviceKey, i64)>,
    hover: Option<Hit>,
    next_merge: u64,
    /// Counts the uses of the random note tools: each run is its own take.
    tool_seed: u32,
    /// What a Reverse Clips without an explicit mode does with notes: mirror them as bars (the
    /// Workflow preference; default on), else mirror their starts.
    reverse_graphical: bool,
    playhead: i64,
    recording: bool,
    /// The takes in progress, drawn as growing red clips.
    ghosts: Vec<TakeGhost>,
    /// The automation lanes armed for recording (device, param), fed by the app.
    armed_lanes: BTreeSet<(DeviceKey, String)>,
    /// How much of a parameter's range the pencil's series may deviate from the line it keeps,
    /// as a fraction (fed by the app from the thinning preference).
    thinning: f32,
    /// The tempo lane is armed for recording (fed by the app).
    tempo_armed: bool,
    /// The warped audio clips whose finished buffer is still rendering (fed by the app): their
    /// header shows the CALC chip.
    calculating: BTreeSet<ClipId>,
    /// The audio clips an ARA plugin edits and where the plugin is (fed by the app): their
    /// header shows the ARA marker and the state chip.
    ara_marks: BTreeMap<ClipId, AraMark>,
    /// The clips whose waveform is not their own file's: the render of their ARA edit (fed by
    /// the app, see [`PlayedWave`]).
    played: BTreeMap<ClipId, PlayedWave>,
    /// The mixer snapshots by id, name and colour, for the snapshot lane (see `pattern_lane`).
    snapshot_names: Vec<(u32, String, Option<[u8; 3]>)>,
    focused: bool,
    /// Something the cached layers draw changed: they are recorded again.
    repaint: bool,
    /// Only what is drawn live over the cached layers moved (the playhead and what reads it).
    playhead_dirty: bool,
    /// Only the track meters changed: the track list is recorded again, the lanes are not.
    headers_dirty: bool,
    /// The recorded lanes and track list.
    pc: paint_cache::PaintCache,
    peaks: BTreeMap<String, Arc<PeakPyramid>>,
    /// The samples of the assets held in RAM, for the waveform below the finest peak level.
    samples: BTreeMap<String, Arc<[Vec<f32>]>>,
    assets: BTreeMap<String, AssetMeta>,
    tempo: TempoMap,
    /// The song's tempo events compiled for the playhead's per-frame lookup; rebuilt with
    /// `tempo` whenever the song changes.
    tempo_curve: crate::tempo_lane::TempoCurve,
    /// The meter map: bar lines, beat lines, bar numbers and the snap grid.
    bars: Bars,
    /// Whether the tempo lane is shown between the ruler and the lanes.
    tempo_lane: bool,
    /// Whether the energy lane is shown under the tempo lane.
    energy_lane: bool,
    /// What the energy lane draws.
    en: energy_lane::EnergyUi,
    /// The key and chord lanes.
    hl: harmony_lanes::HarmonyUi,
    /// The video row above the lanes.
    vid: video_row::VideoUi,
    /// The selected tempo point and meter change.
    tempo_sel: Option<usize>,
    meter_sel: Option<usize>,
    /// Where the last context menu of the tempo lane or ruler opened: the tick, the bar and the
    /// tempo point or meter change it was on.
    ctx_tick: i64,
    ctx_bar: u32,
    ctx_tempo: Option<usize>,
    ctx_meter: Option<usize>,
    /// The marker strip, the marker list and their state.
    mk: markers::MarkerUi,
    insp: inspector::InspectorUi,
    /// The second pane of a split view (see `split.rs`); `None` is one pane.
    split: Option<Box<split::SplitUi>>,
    /// The top pane's share of the height when the view is split: kept while it is not.
    split_fraction: f64,
    /// The song overview strip and the vertical scrollbar.
    nav: nav::NavUi,
    pts: points::PointInspectorUi,
    /// Vertical zoom and the track height drag.
    th: heights::HeightUi,
    /// Folders, the selection of several tracks and the text being typed in the track list.
    og: organise::OrgUi,
    /// Audio editing: the crossfade zones.
    au: audio_edit::AudioUi,
    /// Which take groups are open.
    tk: takes::TakesUi,
    /// The level meters of the audio track headers.
    mt: meters::MetersUi,
    /// The view's whole rectangle; `bounds` is what is left of it when the marker list is
    /// docked at the right edge.
    outer: Rect,
    input_channels: u16,
    audio_headers: Vec<AudioHeader>,
    /// The audio tracks whose tuner shows (the app tells: [`Self::set_tuner_tracks`]).
    tuner_tracks: BTreeSet<DeviceKey>,
    /// The console strips an audio track can record, with their menu labels.
    rec_sources: Vec<(RecSource, String)>,
    drop_hover: Option<DropHover>,
    /// A library clip hovering over a note lane: track, lane and snapped tick.
    clip_hover: Option<(DeviceKey, usize, i64)>,
    /// The track header a library device or patch that can replace its device hovers over.
    header_hover: Option<DeviceKey>,
    /// The place between two tracks where an instrument hovering at a header's edge would get
    /// a new track (the line is drawn there).
    header_insert: Option<TrackDrop>,
    /// The device type a hovering patch file holds, read once per file.
    lib_peek: Option<(std::path::PathBuf, Option<String>)>,
}

/// The header state of an audio track, derived from the document (cables and params).
#[derive(Debug, Clone, PartialEq)]
struct AudioHeader {
    device: DeviceKey,
    input: InputSel,
    /// What the track records: the inputs it is cabled to, or a console strip.
    source: RecSource,
    /// Monitor mode: 0 off, 1 auto, 2 on.
    monitor: u8,
}

/// A file drag hovering over the arrangement: where it would land and how many files.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DropHover {
    target: ImportTarget,
    tick: i64,
    count: usize,
}

/// The command ids `ArrangementView::command` and the helpers it delegates to (video, harmony lanes, tempo, markers, organise, lanes, audio edit, restructure, loops); the `tool.*` ids are in `viewport::TOOL_COMMAND_IDS` handles, spelled out one by one (the command coverage
/// test in `atomik-app` checks them against the registry).
pub const COMMAND_IDS: &[&str] = &[
    "edit.copy",
    "edit.delete",
    "edit.duplicate",
    "edit.paste_chord",
    "edit.select_all",
    "sequencer.add_note_lane",
    "sequencer.audio_crossfade",
    "sequencer.audio_envelope_clear",
    "sequencer.audio_fade_shape",
    "sequencer.audio_fades",
    "sequencer.audio_gain",
    "sequencer.audio_reverse",
    "sequencer.audio_transpose",
    "sequencer.audio_warp",
    "sequencer.audio_warp_mode",
    "sequencer.automation_into_clip",
    "sequencer.chop_clips",
    "sequencer.cleanup_automation",
    "sequencer.clear_mutes",
    "sequencer.clear_param_lanes",
    "sequencer.clear_solos",
    "sequencer.clip_color",
    "sequencer.convert_loop",
    "sequencer.delete_note_lane",
    "sequencer.delete_outside_events",
    "sequencer.delete_track_and_device",
    "sequencer.extend_to_next_clip",
    "sequencer.extend_to_previous_clip",
    "sequencer.extend_track_selection_down",
    "sequencer.extend_track_selection_up",
    "sequencer.fold_lanes",
    "sequencer.follow",
    "sequencer.group_tracks",
    "sequencer.insert_bars",
    "sequencer.join",
    "sequencer.lane_color",
    "sequencer.lane_split",
    "sequencer.locator_left_here",
    "sequencer.locator_right_here",
    "sequencer.loop_instance",
    "sequencer.manual_rec",
    "sequencer.marker_add_here",
    "sequencer.marker_color",
    "sequencer.marker_delete",
    "sequencer.marker_end_here",
    "sequencer.marker_loop_range",
    "sequencer.marker_range_from_selection",
    "sequencer.marker_rename",
    "sequencer.marker_select_clips",
    "sequencer.meter_delete",
    "sequencer.meter_insert",
    "sequencer.meter_set",
    "sequencer.move_track_down",
    "sequencer.move_track_up",
    "sequencer.note_tool",
    "sequencer.nudge_left",
    "sequencer.nudge_left_beat",
    "sequencer.nudge_left_tick",
    "sequencer.nudge_right",
    "sequencer.nudge_right_beat",
    "sequencer.nudge_right_tick",
    "sequencer.open_clip",
    "sequencer.record_stretch",
    "sequencer.remove_bars",
    "sequencer.rename_clip",
    "sequencer.rename_folder",
    "sequencer.rename_note_lane",
    "sequencer.rename_track",
    "sequencer.reverse_clips",
    "sequencer.scale_tempo",
    "sequencer.select_next_clip",
    "sequencer.select_next_track",
    "sequencer.select_prev_clip",
    "sequencer.select_prev_track",
    "sequencer.set_snap",
    "sequencer.set_snap_mode",
    "sequencer.snap_toggle",
    "sequencer.split_at_playhead",
    "sequencer.take_next",
    "sequencer.take_pick",
    "sequencer.take_prev",
    "sequencer.tempo_add_point",
    "sequencer.tempo_delete_point",
    "sequencer.tempo_set_value",
    "sequencer.tempo_toggle_ramp",
    "sequencer.toggle_chase",
    "sequencer.toggle_folder",
    "sequencer.toggle_lane_mute",
    "sequencer.toggle_lane_record",
    "sequencer.toggle_lane_solo",
    "sequencer.toggle_mute",
    "sequencer.track_color",
    "sequencer.track_comment",
    "sequencer.track_height",
    "sequencer.track_tool",
    "sequencer.ungroup_tracks",
    "sequencer.zoom_selection",
    "sequencer.zoom_tracks_in",
    "sequencer.zoom_tracks_out",
    "sequencer.zoom_tracks_reset",
    "transport.add_marker",
    "transport.add_range_from_loop",
    "transport.loop_and_play",
    "transport.loop_to_selection",
    "transport.next_marker",
    "transport.prev_marker",
    "transport.set_end_marker",
    "transport.set_left_locator",
    "transport.set_right_locator",
    "view.zoom_in",
    "view.zoom_out",
];

impl ArrangementView {
    /// Switches to `theme`: the colours are derived again, what the last sync derived from the
    /// old ones (the VCA chips) is rebuilt, and the view repaints.
    pub fn set_theme(&mut self, theme: Theme) {
        self.st = SeqTheme::from_theme(&theme);
        self.synced = false;
        self.synced_rev = None;
        self.repaint = true;
    }

    /// An empty view; call [`Self::set_bounds`] and [`Self::sync`].
    pub fn new(theme: Theme) -> Self {
        let song = Arc::new(atomik_model::empty_song(120.0));
        Self {
            st: SeqTheme::from_theme(&theme),
            bounds: Rect::new(0.0, 0.0, 800.0, 300.0),
            scale: 1.0,
            axis: TimeAxis::new(TRACK_LIST_WIDTH, DEFAULT_BAR_PX),
            scroll_y: 0.0,
            snap: Snap::default(),
            vp: ViewportState::new(),
            song,
            synced: false,
            synced_rev: None,
            doc_rev: None,
            device_sig: Vec::new(),
            vca_chips: BTreeMap::new(),
            folder_faders: BTreeMap::new(),
            track_channels: BTreeMap::new(),
            rows: Vec::new(),
            content_height: 0.0,
            lane_params: Vec::new(),
            collapsed: BTreeSet::new(),
            follow: None,
            follow_folded: false,
            manual_rec: false,
            keys_track: None,
            keys_separated: false,
            reveal_pending: false,
            selection: Selection::new(),
            selected_track: None,
            note_lane_sel: BTreeMap::new(),
            note_lane_rec: BTreeMap::new(),
            picked_lane: None,
            picked_note_lane: None,
            point_sel: None,
            menu: None,
            drag: Drag::None,
            lost_drag: Vec::new(),
            range_sel: None,
            lane_click: None,
            hover: None,
            next_merge: MERGE_BASE,
            tool_seed: 0,
            reverse_graphical: true,
            playhead: 0,
            recording: false,
            ghosts: Vec::new(),
            armed_lanes: BTreeSet::new(),
            thinning: 0.005,
            tempo_armed: false,
            calculating: BTreeSet::new(),
            ara_marks: BTreeMap::new(),
            played: BTreeMap::new(),
            snapshot_names: Vec::new(),
            focused: false,
            repaint: true,
            playhead_dirty: false,
            headers_dirty: false,
            pc: paint_cache::PaintCache::default(),
            peaks: BTreeMap::new(),
            samples: BTreeMap::new(),
            assets: BTreeMap::new(),
            tempo: TempoMap::default(),
            tempo_curve: crate::tempo_lane::TempoCurve::default(),
            bars: Bars::default(),
            tempo_lane: false,
            energy_lane: false,
            en: energy_lane::EnergyUi::default(),
            hl: harmony_lanes::HarmonyUi::default(),
            vid: video_row::VideoUi::default(),
            tempo_sel: None,
            meter_sel: None,
            ctx_tick: 0,
            ctx_bar: 1,
            ctx_tempo: None,
            ctx_meter: None,
            mk: markers::MarkerUi::default(),
            insp: inspector::InspectorUi::default(),
            split: None,
            split_fraction: DEFAULT_SPLIT_FRACTION,
            nav: nav::NavUi::default(),
            pts: points::PointInspectorUi::default(),
            th: heights::HeightUi::default(),
            og: organise::OrgUi::default(),
            au: audio_edit::AudioUi::default(),
            tk: takes::TakesUi::default(),
            mt: meters::MetersUi::default(),
            outer: Rect::new(0.0, 0.0, 800.0, 300.0),
            input_channels: 0,
            audio_headers: Vec::new(),
            tuner_tracks: BTreeSet::new(),
            rec_sources: Vec::new(),
            drop_hover: None,
            clip_hover: None,
            header_hover: None,
            header_insert: None,
            lib_peek: None,
        }
    }

    // ------------------------------------------------------------------ host API

    /// Places the view in the window (logical pixels).
    pub fn set_bounds(&mut self, bounds: Rect) {
        match &mut self.split {
            Some(s) => s.whole = bounds,
            None => self.outer = bounds,
        }
        self.apply_bounds();
    }

    /// Sets the timeline's rectangle from the whole one: the marker list, when shown, takes its
    /// width off the right edge.
    fn apply_bounds(&mut self) {
        if self.split.is_some() {
            self.layout_split();
        } else {
            self.apply_bounds_one();
        }
    }

    /// [`Self::apply_bounds`] for the pane in the view's fields.
    fn apply_bounds_one(&mut self) {
        let o = self.outer;
        let hidden = self.chrome_hidden();
        let y1 = if self.insp.visible && !hidden {
            (o.y1 - inspector::INSPECTOR_HEIGHT).max(o.y0 + RULER_HEIGHT)
        } else {
            o.y1
        };
        let bounds = if self.mk.list && !hidden {
            let x1 = (o.x1 - markers::MARKER_LIST_WIDTH).max(o.x0 + TRACK_LIST_WIDTH + 64.0);
            Rect::new(o.x0, o.y0, x1.min(o.x1), y1)
        } else {
            Rect::new(o.x0, o.y0, o.x1, y1)
        };
        if bounds != self.bounds {
            self.bounds = bounds;
            self.axis.x0 = bounds.x0 + TRACK_LIST_WIDTH;
            self.clamp_scroll();
            self.repaint = true;
        }
    }

    /// The view's rectangle (logical pixels), the marker list included.
    #[allow(
        clippy::misnamed_getters,
        reason = "`bounds` is the timeline part of the whole rectangle"
    )]
    pub fn bounds(&self) -> Rect {
        self.split.as_ref().map_or(self.outer, |s| s.whole)
    }

    /// Sets the display scale factor (also set by [`UiEvent::ScaleChanged`]).
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.max(0.1);
        self.repaint = true;
    }

    /// Sets the transport position shown by the playhead (song ticks).
    pub fn set_playhead(&mut self, tick: i64) {
        if tick != self.playhead {
            let old = self.playhead;
            self.playhead = tick;
            // Everything the playhead draws moves with its physical x (the line, the ruler
            // flag); a take ghost grows to it and the tempo lane reads the tempo under it.
            let px = |t: i64| (self.axis.tick_to_x(t) * self.scale).round() as i64;
            if !self.ghosts.is_empty() {
                self.repaint = true;
            } else if px(old) != px(tick)
                || self.tempo_curve.at(old).to_bits() != self.tempo_curve.at(tick).to_bits()
            {
                // The cached lanes and track list stay as they are.
                self.playhead_dirty = true;
            }
            if self.vp.following() && self.axis.page_to(tick, self.bounds.x1) {
                self.repaint = true;
            }
            if self.split_follow(tick) {
                self.repaint = true;
            }
        }
    }

    /// The playhead position.
    pub fn playhead(&self) -> i64 {
        self.playhead
    }

    /// Shows the recording state (red playhead).
    pub fn set_recording(&mut self, recording: bool) {
        if recording != self.recording {
            self.recording = recording;
            self.repaint = true;
        }
    }

    /// Sets the thinning of the pencil's series: a fraction of a parameter's range (0 keeps every
    /// point).
    pub fn set_automation_thinning(&mut self, fraction: f32) {
        self.thinning = if fraction.is_finite() {
            fraction.clamp(0.0, 0.25)
        } else {
            0.005
        };
    }

    /// Shows whether the tempo lane is armed for recording (the app owns the state).
    pub fn set_tempo_armed(&mut self, armed: bool) {
        if self.tempo_armed != armed {
            self.tempo_armed = armed;
            self.repaint = true;
        }
    }

    /// Sets the warped clips that are still calculating their buffer (the app owns the state).
    pub fn set_calculating(&mut self, clips: &[ClipId]) {
        if self.calculating.len() != clips.len()
            || !clips.iter().all(|c| self.calculating.contains(c))
        {
            self.calculating = clips.iter().copied().collect();
            self.repaint = true;
        }
    }

    /// The rectangle of the arm button in the tempo lane's header.
    pub fn tempo_arm_rect(&self) -> Rect {
        let r = self.tempo_rect();
        Rect::new(r.x0 - 30.0, r.y0 + 6.0, r.x0 - 10.0, r.y0 + 22.0)
    }

    /// Shows which automation lanes are armed for recording (the app owns the set): an armed
    /// lane's arm button is lit, and a red bar marks it while a take records.
    pub fn set_armed_lanes(&mut self, armed: &BTreeSet<(DeviceKey, String)>) {
        if &self.armed_lanes != armed {
            self.armed_lanes.clone_from(armed);
            self.repaint = true;
        }
    }

    /// The rectangle of a control in the header row `row` of an automation lane. The controls
    /// sit at the right end of the header, centred vertically.
    fn lane_button_rect(&self, row: Rect, track: usize, lane: usize, button: LaneButton) -> Rect {
        let x = self.bounds.x0;
        // The first lane of an automation track shares the track's header row: its controls sit
        // on the second line of the header, beside the mute button (a short row has no room).
        let cy = if lane == 0 {
            if row.height() < COMPACT_BELOW {
                return Rect::ZERO;
            }
            row.y0 + 41.0
        } else {
            row.y0 + row.height() / 2.0
        };
        let indent = self.track_indent(track);
        let at = |x0: f64, x1: f64| Rect::new(x + x0, cy - 8.0, x + x1, cy + 8.0);
        match (button, lane == 0) {
            (LaneButton::Fold, _) => {
                Rect::new(x + indent + 3.0, cy - 7.0, x + indent + 15.0, cy + 7.0)
            }
            // The first lane of an automation track shares its header line: only write mode and
            // arm fit there (the menu and the lane picker do the rest).
            (LaneButton::Mode, true) => at(134.0, 168.0),
            (LaneButton::Arm, true) => at(174.0, 194.0),
            (LaneButton::Mute | LaneButton::Solo | LaneButton::Delete, true) => Rect::ZERO,
            (LaneButton::Mode, false) => at(115.0, 145.0),
            (LaneButton::Arm, false) => at(148.0, 166.0),
            (LaneButton::Mute, false) => at(169.0, 187.0),
            (LaneButton::Solo, false) => Rect::ZERO,
            (LaneButton::Delete, false) => at(190.0, 204.0),
        }
    }

    /// Marks the view as having keyboard focus (drawn as a thin top line). The app decides
    /// focus (e.g. the last view clicked) and sends key events only to the focused view.
    pub fn set_focused(&mut self, focused: bool) {
        if focused != self.focused {
            self.focused = focused;
            self.repaint = true;
        }
        if !focused {
            self.marker_blur();
        }
    }

    /// Whether the view has focus.
    pub fn focused(&self) -> bool {
        self.focused
    }

    /// True while a pointer gesture is in progress: keep routing pointer events here until
    /// the button is released, even outside the bounds.
    pub fn is_dragging(&self) -> bool {
        !matches!(self.drag, Drag::None)
    }

    /// True while clips are being moved or copied by a drag, or a track header is being dragged
    /// to another place: the gestures a release over another song's window turns into a copy
    /// there.
    pub fn carries_selection(&self) -> bool {
        matches!(self.drag, Drag::Move { .. } | Drag::TrackMove)
    }

    /// Ends the drag of [`Self::carries_selection`] as Escape does, putting what it moved back
    /// (the actions say how). Nothing when no such drag is in progress.
    pub fn cancel_carried(&mut self) -> Vec<UiAction> {
        let mut out = Vec::new();
        if self.carries_selection() {
            self.cancel_drag(&mut out);
            self.repaint = true;
        }
        out
    }

    /// Where something dropped at the view position `pos` lands: the track and lane of the row
    /// under it (`None` over a row that is no lane) and the snapped tick. `None` outside the
    /// track area. A pointer in the track list counts as the left edge of the timeline.
    pub fn drop_spot_at(&self, pos: Point) -> Option<(Option<(DeviceKey, usize)>, i64)> {
        let tick = self.drop_tick_at(pos)?;
        let lane = match self.row_at(pos.y).map(|r| &r.kind) {
            Some(RowKind::Lane { track, lane }) => {
                Some((self.song.tracks[*track].device.clone(), *lane))
            }
            _ => None,
        };
        Some((lane, tick))
    }

    /// True while a gesture or a menu would take Escape itself (a drag to cancel, a menu to
    /// close), so Escape does not close the open clip.
    pub fn escape_pending(&self) -> bool {
        self.is_dragging() || self.menu.is_some()
    }

    /// True when something changed since the last [`Self::paint`].
    pub fn needs_repaint(&self) -> bool {
        self.repaint || self.playhead_dirty || self.headers_dirty
    }

    /// Forces a repaint (the cached layers are recorded again).
    pub fn request_repaint(&mut self) {
        self.repaint = true;
    }

    /// How many times the lanes layer and the track list layer were recorded: a paint that
    /// replays them leaves both unchanged.
    pub fn layer_records(&self) -> (u64, u64) {
        self.pc.records()
    }

    /// Records every layer on every paint (and `false` caches them again): the reference the
    /// cached paint is compared with in tests.
    pub fn set_layer_cache(&mut self, on: bool) {
        self.pc.off = !on;
    }

    /// The snap resolution.
    pub fn snap(&self) -> Snap {
        self.snap
    }

    /// Whether a move snaps to grid lines or by whole steps.
    pub fn snap_mode(&self) -> SnapMode {
        self.vp.snap_mode()
    }

    /// Sets the snap resolution.
    pub fn set_snap(&mut self, snap: Snap) {
        self.snap = snap;
        self.repaint = true;
    }

    /// Sets whether a move snaps to grid lines or by whole steps.
    pub fn set_snap_mode(&mut self, mode: SnapMode) {
        self.vp.set_snap_mode(mode);
    }

    /// The active tool.
    pub fn tool(&self) -> Tool {
        self.vp.tool()
    }

    /// The tool the toolbar shows: the active one, or its alternate while the alternate-tool
    /// role is held.
    pub fn shown_tool(&self) -> Tool {
        self.vp.shown_tool()
    }

    /// Selects a tool (the `tool.*` commands and the toolbar buttons do this).
    pub fn set_tool(&mut self, tool: Tool) {
        if self.vp.set_tool(tool) {
            self.repaint = true;
        }
    }

    /// Sets the modifier role table (the shell pushes it when the keymap changes).
    pub fn set_roles(&mut self, roles: Roles) {
        if self.vp.set_roles(roles) {
            self.repaint = true;
        }
    }

    /// Whether follow is on.
    pub fn follow(&self) -> bool {
        self.vp.follow()
    }

    /// Shows whether Manual Rec is on (the app owns the switch).
    pub fn set_manual_rec(&mut self, on: bool) {
        if self.manual_rec != on {
            self.manual_rec = on;
            self.repaint = true;
        }
    }

    /// Shows which track receives the master keyboard (its header arrow is lit) and whether
    /// the arrows can be clicked to choose it (Separated mode).
    pub fn set_master_keyboard(&mut self, track: Option<DeviceKey>, separated: bool) {
        if self.keys_track != track || self.keys_separated != separated {
            self.keys_track = track;
            self.keys_separated = separated;
            self.repaint = true;
        }
    }

    /// A button of the corner above the track list.
    fn corner_button_rect(&self, button: CornerButton) -> Rect {
        let (x, y) = (self.bounds.x0 + 12.0, self.bounds.y0 + 27.0);
        match button {
            CornerButton::ClearMutes => Rect::new(x, y, x + 18.0, y + 11.0),
            CornerButton::ClearSolos => Rect::new(x + 21.0, y, x + 39.0, y + 11.0),
            CornerButton::Quantize => Rect::new(x + 42.0, y, x + 74.0, y + 11.0),
            CornerButton::ManualRec => Rect::new(x + 78.0, y, x + 112.0, y + 11.0),
        }
    }

    /// One undo step that clears every mute (`solo` false) or every solo of the song tracks;
    /// `None` when none is set.
    fn clear_flags(&self, solo: bool) -> Option<UiAction> {
        let commands: Vec<Command> = self
            .song
            .tracks
            .iter()
            .filter(|t| if solo { t.solo } else { t.muted })
            .map(|t| {
                Command::Song(SongCommand::SetTrackFlags {
                    device: t.device.clone(),
                    muted: t.muted && solo,
                    solo: t.solo && !solo,
                    armed: t.armed,
                })
            })
            .collect();
        (!commands.is_empty()).then_some(UiAction::Command(Command::Batch(commands)))
    }

    /// The action of a corner button.
    fn corner_action(&self, button: CornerButton) -> Vec<UiAction> {
        match button {
            CornerButton::ClearMutes => self.clear_flags(false).into_iter().collect(),
            CornerButton::ClearSolos => self.clear_flags(true).into_iter().collect(),
            CornerButton::Quantize => vec![UiAction::Quantize(QuantizeAction::ApplyClips)],
            CornerButton::ManualRec => vec![UiAction::ToggleManualRec],
        }
    }

    /// Switches follow on or off (the workflow preference sets the start state).
    pub fn set_follow(&mut self, on: bool) {
        self.vp.set_follow(on);
        self.repaint = true;
    }

    /// The transport runs or is stopped: follow only pages while it runs.
    pub fn set_playing(&mut self, playing: bool) {
        self.vp.set_playing(playing);
    }

    /// Centre of a toolbar button (the corner above the track list).
    pub fn tool_button_center(&self, tool: Tool) -> Point {
        self.tool_rect(tool).center()
    }

    /// Centre of a button of the corner above the track list.
    pub fn corner_button_center(&self, button: CornerButton) -> Point {
        self.corner_button_rect(button).center()
    }

    /// Zoom in logical pixels per tick.
    pub fn px_per_tick(&self) -> f64 {
        self.axis.px_per_tick
    }

    /// Sets what a Reverse Clips without an explicit mode does with notes (the Workflow
    /// preference): `true` mirrors them as bars, `false` mirrors only their starts.
    pub fn set_reverse_graphical(&mut self, graphical: bool) {
        self.reverse_graphical = graphical;
    }

    /// Sets the zoom (clamped), keeping the left edge.
    pub fn set_px_per_tick(&mut self, ppt: f64) {
        let factor = ppt / self.axis.px_per_tick;
        self.axis.zoom_at(factor, self.axis.x0);
        self.repaint = true;
    }

    /// The tick at the left edge of the timeline.
    pub fn scroll_ticks(&self) -> f64 {
        self.axis.scroll
    }

    /// Scrolls the timeline so `tick` is at its left edge.
    pub fn set_scroll_ticks(&mut self, tick: f64) {
        self.axis.scroll = tick.max(0.0);
        self.repaint = true;
    }

    /// Vertical scroll of the lanes, logical pixels.
    pub fn scroll_y(&self) -> f64 {
        self.scroll_y
    }

    /// Sets the vertical scroll (clamped).
    pub fn set_scroll_y(&mut self, y: f64) {
        self.scroll_y = y;
        self.clamp_scroll();
        self.repaint = true;
    }

    /// Logical x of a song tick.
    pub fn tick_to_x(&self, tick: i64) -> f64 {
        self.axis.tick_to_x(tick)
    }

    /// The song tick at a logical x.
    pub fn x_to_tick(&self, x: f64) -> i64 {
        self.axis.x_to_tick(x)
    }

    /// Where the last press on an empty stretch of a lane was: its track and song tick (the
    /// place "Ask Assistant" asks about, and where a paste lands).
    pub fn lane_click(&self) -> Option<(DeviceKey, i64)> {
        self.lane_click.clone()
    }

    /// [`Self::lane_click`] with the tick put on the grid line at or before it, as a clip drawn
    /// there starts: the spot a paste lands on.
    pub fn paste_spot(&self) -> Option<(DeviceKey, i64)> {
        let (device, tick) = self.lane_click.clone()?;
        Some((device, snap_floor(tick, self.step(Modifiers::NONE)).max(0)))
    }

    /// Forgets the pressed lane spot (a copy or a paste used it up).
    pub fn clear_lane_click(&mut self) {
        self.lane_click = None;
    }

    /// Selected clips, by id.
    pub fn selected_clips(&self) -> Vec<ClipId> {
        self.selection.items().iter().copied().collect()
    }

    /// Replaces the clip selection.
    pub fn set_selected_clips(&mut self, ids: &[ClipId]) {
        self.selection.set(ids.iter().copied());
        self.repaint = true;
    }

    /// The selected track (its device), if one is: a click on a track header or the Up and Down
    /// keys select it, a click on a clip drops it. Paste lands on it and Duplicate and Delete
    /// act on it when no clip is selected.
    pub fn selected_track(&self) -> Option<&DeviceKey> {
        self.selected_track.as_ref()
    }

    /// The state of the selected track for the "Chase Notes" menu item: whether it has a note
    /// lane (an audio track has no notes to chase) and whether it chases now.
    pub fn chase_menu(&self) -> (bool, bool) {
        self.selected_track
            .as_ref()
            .and_then(|d| self.song.track(d))
            .map_or((false, false), |t| (t.note_lane_count() > 0, t.chase))
    }

    /// Selects a track (or none); the clip and point selections are cleared.
    pub fn set_selected_track(&mut self, device: Option<DeviceKey>) {
        if device.is_some() {
            self.selection.clear();
            self.point_sel = None;
            self.lane_click = None;
            self.og.group = None;
            self.og.extra.clear();
            self.og.anchor = device.clone();
        }
        self.selected_track = device;
        self.repaint = true;
    }

    /// The selected automation points: the clip and the positions in its point list.
    pub fn selected_points(&self) -> Option<(ClipId, Vec<usize>)> {
        self.point_sel
            .as_ref()
            .map(|(id, s)| (*id, s.iter().copied().collect()))
    }

    /// Selects points of an automation clip (the clip selection becomes that clip).
    pub fn set_selected_points(&mut self, clip: ClipId, indices: &[usize]) {
        if indices.is_empty() {
            self.point_sel = None;
        } else {
            self.point_sel = Some((clip, indices.iter().copied().collect()));
            self.selection.select_only(clip);
            self.selected_track = None;
        }
        self.repaint = true;
    }

    /// Centre of a track's header, away from its buttons.
    pub fn track_header_center(&self, device: &DeviceKey) -> Option<Point> {
        let track = self.song.tracks.iter().position(|t| &t.device == device)?;
        let row = self.row_of(track, 0)?;
        let r = self.row_rect(row);
        Some(Point::new(self.bounds.x0 + 100.0, r.y0 + 14.0))
    }

    /// Marks the automation lane of `param` on `device` as the one that follows the selected
    /// parameter (or none): it is drawn highlighted and kept open even when it is folded, so
    /// the fold in the project is not touched. See [`Self::reveal_lane`].
    pub fn follow_lane(&mut self, target: Option<(DeviceKey, String)>) {
        if self.follow != target {
            self.follow = target;
            self.follow_folded = false;
            self.synced = false;
            self.repaint = true;
        }
    }

    /// The lane that follows the selected parameter.
    pub fn followed_lane(&self) -> Option<&(DeviceKey, String)> {
        self.follow.as_ref()
    }

    /// Follows the lane of `param` on `device` and brings it into view: the track's lanes are
    /// shown (the collapse is view state) and the list scrolls to the lane when it is not
    /// already in sight (on the next [`Self::sync`]). A folder that holds the track is the
    /// document's to open (`SongCommand::SetGroupCollapsed`); a lane that does not exist is
    /// followed once it does.
    pub fn reveal_lane(&mut self, device: &DeviceKey, param: &str) {
        let target = Some((device.clone(), param.to_owned()));
        if self.follow != target {
            self.follow_folded = false;
        }
        self.follow = target;
        self.collapsed.remove(device);
        self.reveal_pending = true;
        self.synced = false;
        self.repaint = true;
    }

    /// Whether lane `lane` of track `track` is the followed one.
    pub(super) fn is_followed(&self, track: usize, lane: usize) -> bool {
        self.follow.is_some() && self.lane_id(track, lane).as_ref() == self.follow.as_ref()
    }

    /// Scrolls the followed lane into view (after the rows are rebuilt).
    fn apply_reveal(&mut self) {
        if !std::mem::take(&mut self.reveal_pending) {
            return;
        }
        let Some((device, param)) = self.follow.clone() else {
            return;
        };
        let Some(ti) = self.song.tracks.iter().position(|t| t.device == device) else {
            return;
        };
        let Some(li) = self.song.tracks[ti].automation_lane(&param) else {
            return;
        };
        let Some(row) = self.row_of(ti, li) else {
            return;
        };
        let (top, bottom) = (row.y, row.y + row.h);
        let visible = (self.bounds.y1 - self.lanes_top()).max(0.0);
        if top < self.scroll_y || bottom > self.scroll_y + visible {
            // A third of the way down, so the track's own header is usually in sight too.
            self.scroll_y = top - visible / 3.0;
        }
        self.clamp_scroll();
    }

    /// Shows or hides a track's automation lanes.
    pub fn set_expanded(&mut self, device: &DeviceKey, expanded: bool) {
        if expanded {
            self.collapsed.remove(device);
        } else {
            self.collapsed.insert(device.clone());
        }
        self.synced = false;
        self.repaint = true;
    }

    // ------------------------------------------------------------------ geometry (public)

    /// The timeline part of a lane row (logical pixels), if shown.
    pub fn lane_rect(&self, device: &DeviceKey, lane: usize) -> Option<Rect> {
        let track = self.song.tracks.iter().position(|t| &t.device == device)?;
        let row = self.row_of(track, lane)?;
        let r = self.row_rect(row);
        Some(Rect::new(self.axis.x0, r.y0, self.bounds.x1, r.y1))
    }

    /// A clip's rectangle (logical pixels), if its lane is shown.
    pub fn clip_rect(&self, id: ClipId) -> Option<Rect> {
        let (track, lane, clip) = self.find_clip(id)?;
        let row = self.row_of(track, lane)?;
        Some(self.clip_rect_in(self.row_rect(row), clip))
    }

    fn is_audio(&self, id: ClipId) -> bool {
        self.find_clip(id)
            .is_some_and(|(_, _, c)| matches!(c.content, ClipContent::Audio(_)))
    }

    /// Centre of a clip's header mute button, `None` when the clip is hidden or too narrow
    /// to show one.
    pub fn mute_button_center(&self, id: ClipId) -> Option<Point> {
        let r = self.clip_rect(id)?;
        Some(mute_button_rect(r, self.timeline_rect(), self.is_audio(id))?.center())
    }

    /// Centre of a track header control.
    pub fn track_button_center(&self, device: &DeviceKey, button: TrackButton) -> Option<Point> {
        let track = self.song.tracks.iter().position(|t| &t.device == device)?;
        if !self.header_buttons(track).contains(&button) {
            return None;
        }
        let rr = self.row_rect(self.row_of(track, 0)?);
        button_shown(rr, button).then(|| self.track_button_rect(rr, track, button).center())
    }

    /// Centre of a control in the header of the automation lane of `param` on `device`'s track
    /// (`None` when there is no such lane or it is hidden).
    pub fn lane_button_center(
        &self,
        device: &DeviceKey,
        param: &str,
        button: LaneButton,
    ) -> Option<Point> {
        let track = self.song.tracks.iter().position(|t| &t.device == device)?;
        let lane = self.song.tracks[track].automation_lane(param)?;
        let rr = self.row_rect(self.row_of(track, lane)?);
        Some(self.lane_button_rect(rr, track, lane, button).center())
    }

    /// Centre of the "+ track" row of a device that can have a track but has none.
    pub fn add_track_center(&self, device: &DeviceKey) -> Option<Point> {
        let row = self
            .rows
            .iter()
            .find(|r| r.kind == RowKind::AddTrack(device.clone()))?;
        let r = self.row_rect(row);
        Some(Point::new(
            self.bounds.x0 + TRACK_LIST_WIDTH / 2.0,
            r.center().y,
        ))
    }

    /// Centre of a handle of an audio clip (logical pixels), if the clip is an audio clip in a
    /// shown lane and the handle exists (a clip narrower than 64 px has no gain handle).
    pub fn audio_handle_center(&self, id: ClipId, handle: AudioHandle) -> Option<Point> {
        let (track, lane, clip) = self.find_clip(id)?;
        let ClipContent::Audio(a) = &clip.content else {
            return None;
        };
        let r = self.clip_rect_in(self.row_rect(self.row_of(track, lane)?), clip);
        let g = self.audio_geo(r, clip, a, self.timeline_rect());
        match handle {
            AudioHandle::FadeIn => Some(g.fade_in.center()),
            AudioHandle::FadeOut => Some(g.fade_out.center()),
            AudioHandle::Gain => g.gain.map(|h| h.center()),
        }
    }

    /// Centre of the "+ audio track" row at the end of the track list.
    pub fn add_audio_track_center(&self) -> Option<Point> {
        let row = self.rows.iter().find(|r| r.kind == RowKind::AddAudio)?;
        let r = self.row_rect(row);
        Some(Point::new(
            self.bounds.x0 + TRACK_LIST_WIDTH / 2.0,
            r.center().y,
        ))
    }

    /// Where a file drop at the pointer would go and the snapped tick: see
    /// [`UiAction::ImportAudio`]. `None` outside the track area (ruler, corner, outside the
    /// view). A pointer in the track list counts as the left edge of the timeline.
    pub fn drop_target_at(&self, pos: Point) -> Option<(ImportTarget, i64)> {
        let tick = self.drop_tick_at(pos)?;
        let target = match self.row_at(pos.y).map(|r| &r.kind) {
            Some(RowKind::Lane { track, .. }) if self.song.tracks[*track].is_audio() => {
                ImportTarget::ExistingTrack(self.song.tracks[*track].device.clone())
            }
            _ => ImportTarget::NewTracks,
        };
        Some((target, tick))
    }

    /// The snapped tick of a drop at `pos`, `None` outside the track area (see
    /// [`Self::drop_target_at`]).
    fn drop_tick_at(&self, pos: Point) -> Option<i64> {
        if !self.bounds.contains(pos) || pos.y < self.lanes_top() {
            return None;
        }
        let x = pos.x.max(self.axis.x0);
        Some(snap_round(self.axis.x_to_tick(x), self.step(Modifiers::NONE)).max(0))
    }

    /// Where a library clip dropped at the pointer would go: the track, the note lane under the
    /// pointer (an index into the track's lanes) and the snapped tick; see
    /// [`UiAction::InsertLibraryClip`]. `None` anywhere but on a note lane row (an audio or
    /// automation lane, a header or folder row, the ruler, outside the view). A pointer in the
    /// track list counts as the left edge of the timeline.
    pub fn clip_drop_target_at(&self, pos: Point) -> Option<(DeviceKey, usize, i64)> {
        let tick = self.drop_tick_at(pos)?;
        let Some(RowKind::Lane { track, lane }) = self.row_at(pos.y).map(|r| &r.kind) else {
            return None;
        };
        let t = &self.song.tracks[*track];
        t.is_note_lane(*lane)
            .then(|| (t.device.clone(), *lane, tick))
    }

    /// The marker state while a library clip hovers over a note lane: the track, the lane and
    /// the snapped tick the clip would land on.
    pub fn clip_drop_hover(&self) -> Option<(DeviceKey, usize, i64)> {
        self.clip_hover.clone()
    }

    /// The marker for clips another song is dragging over this view, at the view position `pos`
    /// (`None`: the drag left): the same marker files show. `notes` and `audio` say what every
    /// carried clip is (a mix of both fits no lane). A note lane that takes them shows the lane
    /// marker, an audio track the track marker, anywhere else in the track area the marker for
    /// new tracks; outside the track area there is none. The place is the one
    /// [`Self::drop_spot_at`] gives for the drop itself.
    pub fn carried_clips_hover(&mut self, pos: Option<Point>, notes: bool, audio: bool) {
        if let Some(p) = pos {
            self.focus_pane_at(p);
        }
        let spot = pos.and_then(|p| self.drop_spot_at(p));
        let Some((lane, tick)) = spot else {
            self.set_clip_hover(None);
            self.set_drop_hover(None);
            return;
        };
        let lane = lane.filter(|(device, lane)| {
            self.song
                .tracks
                .iter()
                .find(|t| &t.device == device)
                .is_some_and(|t| (notes && t.is_note_lane(*lane)) || (audio && t.is_audio()))
        });
        match lane {
            Some((device, lane)) if notes => {
                self.set_drop_hover(None);
                self.set_clip_hover(Some((device, lane, tick)));
            }
            Some((device, _)) => {
                self.set_clip_hover(None);
                self.set_drop_hover(Some(DropHover {
                    target: ImportTarget::ExistingTrack(device),
                    tick,
                    count: 1,
                }));
            }
            None => {
                self.set_clip_hover(None);
                self.set_drop_hover(Some(DropHover {
                    target: ImportTarget::NewTracks,
                    tick,
                    count: 1,
                }));
            }
        }
    }

    /// The drop indicator state while files hover over the view: the target and snapped tick.
    pub fn drop_hover(&self) -> Option<(ImportTarget, i64)> {
        self.drop_hover.as_ref().map(|h| (h.target.clone(), h.tick))
    }

    /// Sets the waveform peaks of an asset (its content hash), replacing earlier ones. The
    /// view draws audio clips of assets without peaks as an empty body with the file name.
    pub fn set_peaks(&mut self, asset: &str, peaks: Arc<PeakPyramid>) {
        self.peaks.insert(asset.to_string(), peaks);
        self.repaint = true;
    }

    /// Sets the samples of an asset held in RAM (planar, one `Vec` per channel, shared with the
    /// engine), which the waveform reads below the finest peak level. Assets without samples
    /// (streamed from disk) keep the finest level at every zoom.
    pub fn set_samples(&mut self, asset: &str, samples: Arc<[Vec<f32>]>) {
        self.samples.insert(asset.to_string(), samples);
        self.repaint = true;
    }

    /// Sets the clips whose waveform is the render of their ARA edit instead of their own file:
    /// each is drawn from the peaks and samples stored under its [`PlayedWave::key`], shifted by
    /// its base. A clip with no entry, or whose key has no peaks yet, draws its own asset.
    pub fn set_played(&mut self, played: BTreeMap<ClipId, PlayedWave>) {
        if self.played != played {
            self.played = played;
            self.repaint = true;
        }
    }

    /// Whether the samples of an asset are held (see [`Self::set_samples`]).
    pub fn has_samples(&self, asset: &str) -> bool {
        self.samples.contains_key(asset)
    }

    /// Forgets the peaks of an asset.
    pub fn clear_peaks(&mut self, asset: &str) {
        let had_samples = self.samples.remove(asset).is_some();
        if self.peaks.remove(asset).is_some() || had_samples {
            self.repaint = true;
        }
    }

    /// The y of the middle of the ruler's lower band, where the flags hang and a press locates.
    pub fn loop_band_y(&self) -> f64 {
        self.bounds.y0 + (LABEL_BAND + RULER_HEIGHT) / 2.0
    }

    /// The y of the middle of a flag in row `row` (0 is the top row, 1 the one below it).
    pub fn flag_row_y(&self, row: usize) -> f64 {
        self.flag_top(row) + FLAG_H / 2.0
    }

    /// The y of the middle of the song End's flag in the ruler (it takes the top row).
    pub fn end_flag_y(&self) -> f64 {
        self.flag_row_y(0)
    }

    fn flag_top(&self, row: usize) -> f64 {
        self.bounds.y0 + LABEL_BAND + 1.0 + row as f64 * FLAG_H
    }

    /// The flags of the ruler for a loop `range` and an End: the End and the right locator
    /// hang to the side that keeps them apart when they share a tick (End to the right of its
    /// line, the right locator to the left of its own), the left locator to the right. A flag
    /// whose body would cover one placed before it (End, right, left) takes the second row.
    fn flags(&self, range: (i64, i64), end: i64) -> [Flag; 3] {
        let mk = |kind, tick, right| Flag {
            kind,
            x: self.axis.tick_to_x(tick),
            right,
            row: 0,
        };
        let mut out = [
            mk(FlagKind::End, end, true),
            mk(FlagKind::Right, range.1, false),
            mk(FlagKind::Left, range.0, true),
        ];
        for i in 1..out.len() {
            let body = out[i].body(0.0);
            if out[..i]
                .iter()
                .any(|o| o.row == 0 && o.body(0.0).x0 < body.x1 && body.x0 < o.body(0.0).x1)
            {
                out[i].row = 1;
            }
        }
        out
    }

    /// The area a press grabs a flag by: its body, widened by [`LINE_GRAB`] over its line.
    fn flag_grab_rect(&self, f: &Flag) -> Rect {
        let top = self.flag_top(f.row);
        let r = f.body(top);
        if f.right {
            Rect::new(r.x0 - LINE_GRAB, r.y0, r.x1, r.y1)
        } else {
            Rect::new(r.x0, r.y0, r.x1 + LINE_GRAB, r.y1)
        }
    }

    /// The loop range as shown: the dragged one while a locator is dragged, else the song's.
    fn shown_loop(&self) -> (i64, i64) {
        match &self.drag {
            Drag::LoopEdge {
                range, moved: true, ..
            } => *range,
            _ => self.song.loop_range,
        }
    }

    /// The y of the bar-label band of the ruler (click to locate).
    pub fn ruler_label_y(&self) -> f64 {
        self.bounds.y0 + LABEL_BAND / 2.0
    }

    /// Centre of the snap selector.
    pub fn snap_button_center(&self) -> Point {
        self.snap_rect().center()
    }

    /// Labels of the rows of the open menu (the "add automation lane" param picker or an
    /// audio input selector), empty when no menu is open.
    pub fn menu_labels(&self) -> Vec<String> {
        self.menu
            .as_ref()
            .map(|m| m.items.iter().map(|(_, l)| l.clone()).collect())
            .unwrap_or_default()
    }

    /// The row of the current choice of the open menu (the input selector marks the cabled
    /// input), if any.
    pub fn menu_current(&self) -> Option<usize> {
        self.menu.as_ref()?.current
    }

    /// Param keys offered by the open "add automation lane" menu (empty when closed).
    pub fn param_menu_items(&self) -> Vec<String> {
        self.menu
            .as_ref()
            .map(|m| m.items.iter().map(|(k, _)| k.clone()).collect())
            .unwrap_or_default()
    }

    /// Which rows of the open "add automation lane" menu are checked: the params that already
    /// have a lane (a click on one removes it).
    pub fn param_menu_checked(&self) -> Vec<bool> {
        self.menu
            .as_ref()
            .map(|m| m.checked.clone())
            .unwrap_or_default()
    }

    /// Centre of menu row `i`, when visible.
    pub fn param_menu_row_center(&self, i: usize) -> Option<Point> {
        self.menu.as_ref()?.row_rect(i).map(|r| r.center())
    }

    /// The y range `(top = max, bottom = min)` of values inside an automation clip.
    pub fn automation_value_range(&self, id: ClipId) -> Option<(f64, f64)> {
        let r = self.clip_rect(id)?;
        matches!(self.find_clip(id)?.2.content, ClipContent::Automation(_)).then(|| value_range(r))
    }

    /// Position of automation point `index` of a clip (its first occurrence).
    pub fn automation_point_pos(&self, id: ClipId, index: usize) -> Option<Point> {
        let (track, lane, clip) = self.find_clip(id)?;
        self.point_positions(track, lane, clip)
            .into_iter()
            .find(|(i, _)| *i == index)
            .map(|(_, p)| p)
    }

    // ------------------------------------------------------------------ sync

    /// Updates the view from the document. Emits nothing; cheap when nothing changed.
    pub fn sync(&mut self, doc: &RackDoc, registry: &Registry) {
        self.synced_rev = None;
        self.sync_doc(doc, registry);
    }

    /// [`Self::sync`] for a document known by its revision ([`atomik_model::Document::revision`]):
    /// the view has nothing to read while the revision is the one it last synced at (the
    /// device signature, the audio headers and the VCA chips are not built, the song is not
    /// compared), unless something marked the view out of date (`synced` false).
    pub fn sync_at(&mut self, doc: &RackDoc, registry: &Registry, revision: u64) {
        if self.synced && self.synced_rev == Some(revision) {
            return;
        }
        self.sync_doc(doc, registry);
        self.synced_rev = Some(revision);
    }

    /// Tells the view the revision ([`atomik_model::Document::revision`]) of the document the
    /// next `handle`, `command` and `paint` calls get, so their own sync can skip the compare
    /// while it is unchanged; `None` (the default) syncs every time. The host sets it right
    /// before such a call and clears it right after: a stale number would hide a change.
    pub fn set_doc_revision(&mut self, revision: Option<u64>) {
        self.doc_rev = revision;
    }

    /// The sync `handle`, `command` and `paint` start with.
    fn sync_current(&mut self, doc: &RackDoc, registry: &Registry) {
        match self.doc_rev {
            Some(revision) => self.sync_at(doc, registry, revision),
            None => self.sync(doc, registry),
        }
    }

    fn sync_doc(&mut self, doc: &RackDoc, registry: &Registry) {
        let sig: Vec<_> = doc
            .devices
            .iter()
            .map(|d| (d.key.clone(), d.type_id.clone(), d.name.clone(), d.color))
            .collect();
        let headers: Vec<AudioHeader> = doc
            .song
            .tracks
            .iter()
            .filter(|t| t.is_audio())
            .map(|t| AudioHeader {
                device: t.device.clone(),
                input: audio::input_selection(&doc.cables, &t.device),
                source: atomik_model::rec_source(doc, &t.device, registry),
                monitor: doc
                    .param_value(&t.device, "monitor", registry)
                    .map_or(MONITOR_AUTO, |v| v.round().clamp(0.0, 2.0) as u8),
            })
            .collect();
        let neutral = self.st.base.text_muted;
        let chips: BTreeMap<DeviceKey, VcaChip> = doc
            .song
            .tracks
            .iter()
            .filter_map(|t| {
                let channel = doc.console.channel_of(&t.device)?;
                let group = doc.console.vca_of(&channel.channel)?;
                let color = group.color.map_or(neutral, crate::console_vca::color_of);
                Some((
                    t.device.clone(),
                    VcaChip {
                        color,
                        group: group.id,
                    },
                ))
            })
            .collect();
        let channels: BTreeMap<DeviceKey, DeviceKey> = doc
            .song
            .tracks
            .iter()
            .filter_map(|t| {
                let channel = doc.console.channel_of(&t.device)?;
                Some((t.device.clone(), channel.channel.clone()))
            })
            .collect();
        let faders = folder_fader::faders_of(doc, registry);
        let sources = if headers.is_empty() {
            Vec::new()
        } else {
            atomik_model::source_options(doc)
        };
        if self.synced
            && (Arc::ptr_eq(&self.song, &doc.song) || self.song == doc.song)
            && self.rec_sources == sources
            && self.vca_chips == chips
            && self.folder_faders == faders
            && self.track_channels == channels
            && self.device_sig == sig
            && self.assets == doc.assets
            && self.input_channels == doc.input_channels
            && self.audio_headers == headers
            && self.vid.clip == doc.video
        {
            return;
        }
        self.vid.clip.clone_from(&doc.video);
        self.video_synced(doc.video.as_ref());
        self.audio_headers = headers;
        self.rec_sources = sources;
        let takes_changed = self.song.org.open_takes != doc.song.org.open_takes;
        self.song = doc.song.clone();
        if takes_changed {
            // Loaded, undone or redone: the take rows follow the document.
            self.tk.open.clone_from(&self.song.org.open_takes);
        }
        self.tempo = TempoMap::new(&self.song.tempo);
        self.tempo_curve = crate::tempo_lane::TempoCurve::new(&self.song.tempo);
        self.bars = Bars::of(&self.song);
        self.rebuild_audio_ui();
        self.assets.clone_from(&doc.assets);
        self.input_channels = doc.input_channels;
        self.device_sig = sig;
        self.vca_chips = chips;
        self.folder_faders = faders;
        self.track_channels = channels;
        self.synced = true;
        self.drop_orphaned_drag();
        self.rebuild(doc, registry);
        self.repaint = true;
    }

    /// An undo or redo that lands in the middle of a gesture can take away what the gesture holds
    /// (the clip it drags, the point it moves, the track it draws on). The gesture is cancelled then,
    /// as in other editors, and nothing is sent for it: its changes went with the undo, so
    /// restoring the clips as Escape does would address clips that are gone. What the host is owed
    /// (the end of a merged edit, the close of a stretch or crossfade preview) goes out with the
    /// answer to the next event. A rubber band only forgets the clips that are gone.
    fn drop_orphaned_drag(&mut self) {
        let song = &self.song;
        let has = |id: ClipId| find_clip(song, id).is_some();
        let lane = |track: usize, lane: usize| {
            song.tracks.get(track).is_some_and(|t| lane < t.lanes.len())
        };
        let lost = match &self.drag {
            Drag::Move { originals, .. } | Drag::Trim { originals, .. } => {
                !originals.iter().all(|c| has(c.id))
            }
            Drag::Stretch {
                clip, originals, ..
            } => !has(clip.id) || !originals.iter().all(|c| has(c.id)),
            Drag::Resize {
                clip,
                others,
                repeat,
                ..
            } => {
                !has(clip.id)
                    || !others.iter().all(|c| has(c.id))
                    || repeat.as_ref().is_some_and(|r| !r.ids().all(has))
            }
            Drag::Crossfade { clip, .. } => !has(clip.id),
            Drag::Audio { clip, others, .. } => {
                !has(clip.id) || !others.iter().all(|o| has(o.clip.id))
            }
            Drag::Point { id, .. } | Drag::Bend { id, .. } => !has(*id),
            Drag::Series(s) => !has(s.id),
            Drag::Razor {
                track,
                lane: l,
                clip,
                ..
            } => !lane(*track, *l) || clip.is_some_and(|c| !has(c)),
            Drag::Draw {
                device, lane: l, ..
            } => !song
                .tracks
                .iter()
                .any(|t| &t.device == device && *l < t.lanes.len()),
            Drag::Static(d) => !song.tracks.iter().any(|t| &t.device == d.device()),
            Drag::FolderFader(d) => !self.folder_faders.contains_key(&d.group()),
            Drag::TempoPoint { index, .. } => *index >= song.tempo.len(),
            Drag::Meter { index, .. } => *index >= song.meter.len(),
            Drag::Marquee { .. } => {
                if let Drag::Marquee { base, .. } = &mut self.drag {
                    base.retain(|id| find_clip(song, *id).is_some());
                }
                false
            }
            _ => false,
        };
        if !lost {
            return;
        }
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Stretch { open: true, .. } => {
                self.lost_drag.push(UiAction::StretchEnd { commit: false });
            }
            Drag::Crossfade { open: true, .. } => {
                self.lost_drag
                    .push(UiAction::CrossfadeEnd { commit: false });
            }
            _ => {}
        }
        self.lost_drag.push(UiAction::EndMerge);
        self.repaint = true;
    }

    fn rebuild(&mut self, doc: &RackDoc, registry: &Registry) {
        let mut rows = Vec::new();
        let mut y = 0.0;
        self.lane_params = self
            .song
            .tracks
            .iter()
            .map(|t| {
                t.lanes
                    .iter()
                    .map(|l| match &l.kind {
                        LaneKind::Notes | LaneKind::Audio => None,
                        LaneKind::Automation(p) => {
                            Some(sp::param_desc(doc, registry, &t.device, p))
                        }
                    })
                    .collect()
            })
            .collect();
        self.org_shape();
        for e in self.song.outline() {
            if e.hidden {
                continue;
            }
            let ti = match e.kind {
                atomik_model::OutlineKind::Folder(group) => {
                    rows.push(Row {
                        kind: RowKind::Folder { group },
                        y,
                        h: FOLDER_ROW_HEIGHT,
                    });
                    y += FOLDER_ROW_HEIGHT;
                    continue;
                }
                atomik_model::OutlineKind::Track(ti) => ti,
            };
            let t = &self.song.tracks[ti];
            let h = self.track_row_height(&t.device);
            rows.push(Row {
                kind: RowKind::Lane { track: ti, lane: 0 },
                y,
                h,
            });
            y += h;
            for (kind, h) in self.take_rows(ti, 0) {
                rows.push(Row { kind, y, h });
                y += h;
            }
            // The note lanes after the first stay when the track collapses; the automation
            // lanes behind them fold away.
            let notes = t.stack_lane_count().max(1);
            for li in 1..t.lanes.len() {
                if li >= notes && self.collapsed.contains(&t.device) {
                    break;
                }
                let lane_h = self.lane_height_of(ti, li);
                rows.push(Row {
                    kind: RowKind::Lane {
                        track: ti,
                        lane: li,
                    },
                    y,
                    h: lane_h,
                });
                y += lane_h;
                for (kind, h) in self.take_rows(ti, li) {
                    rows.push(Row { kind, y, h });
                    y += h;
                }
            }
        }
        for d in &doc.devices {
            if sp::has_notes_input(registry, &d.type_id)
                && !self.song.tracks.iter().any(|t| t.device == d.key)
            {
                rows.push(Row {
                    kind: RowKind::AddTrack(d.key.clone()),
                    y,
                    h: ADD_ROW_HEIGHT,
                });
                y += ADD_ROW_HEIGHT;
            }
        }
        rows.push(Row {
            kind: RowKind::AddAudio,
            y,
            h: ADD_ROW_HEIGHT,
        });
        y += ADD_ROW_HEIGHT;
        self.rows = rows;
        self.content_height = y;
        self.apply_reveal();
        self.lanes_sync();
        let song = &self.song;
        self.selection.retain(|id| find_clip(song, *id).is_some());
        if self
            .selected_track
            .as_ref()
            .is_some_and(|d| !song.tracks.iter().any(|t| &t.device == d))
        {
            self.selected_track = None;
        }
        if let Some((id, set)) = &mut self.point_sel {
            let len = match find_clip(song, *id).map(|(_, _, c)| &c.content) {
                Some(ClipContent::Automation(p)) => p.len(),
                _ => 0,
            };
            set.retain(|i| *i < len);
        }
        if self.point_sel.as_ref().is_some_and(|(_, s)| s.is_empty()) {
            self.point_sel = None;
        }
        if let Some(m) = &self.menu
            && !matches!(m.kind, MenuKind::Harmony(_))
            && !song.tracks.iter().any(|t| t.device == m.device)
        {
            self.menu = None;
        }
        let (tempos, meters) = (song.tempo.len(), song.meter.len());
        self.tempo_sel = self.tempo_sel.filter(|i| *i < tempos);
        self.meter_sel = self.meter_sel.filter(|i| *i < meters);
        self.retain_envelope_selection();
        self.marker_sync();
        self.harmony_synced();
        self.takes_sync();
        self.org_sync();
        self.clamp_scroll();
    }

    // ------------------------------------------------------------------ geometry (private)

    /// The bottom of the ruler (the tempo lane, when shown, sits below it).
    fn ruler_bottom(&self) -> f64 {
        self.bounds.y0 + RULER_HEIGHT
    }

    /// The bottom of the marker strip (the ruler's bottom when it is hidden).
    fn markers_bottom(&self) -> f64 {
        self.overview_bottom()
            + if self.mk.strip {
                MARKER_STRIP_HEIGHT
            } else {
                0.0
            }
    }

    /// The bottom of the tempo lane (the marker strip's bottom when it is hidden).
    fn tempo_bottom(&self) -> f64 {
        self.markers_bottom()
            + if self.tempo_lane {
                TEMPO_LANE_HEIGHT
            } else {
                0.0
            }
    }

    /// The bottom of the energy lane (the tempo lane's bottom when it is hidden).
    fn energy_bottom(&self) -> f64 {
        self.tempo_bottom()
            + if self.energy_lane {
                energy_lane::ENERGY_LANE_HEIGHT
            } else {
                0.0
            }
    }

    /// The top of the track lanes: under the video row, which sits under the energy lane.
    fn lanes_top(&self) -> f64 {
        self.harmony_bottom() + self.video_row_height()
    }

    /// The tempo lane over the timeline (empty height when hidden).
    fn tempo_rect(&self) -> Rect {
        Rect::new(
            self.axis.x0,
            self.markers_bottom(),
            self.bounds.x1.max(self.axis.x0),
            self.tempo_bottom(),
        )
    }

    /// The energy lane over the timeline, under the tempo lane (empty height when hidden).
    fn energy_rect(&self) -> Rect {
        Rect::new(
            self.axis.x0,
            self.tempo_bottom(),
            self.bounds.x1.max(self.axis.x0),
            self.energy_bottom(),
        )
    }

    /// The snap grid of a gesture: the resolution over the meter map, or none while the
    /// disable-snap role is held.
    fn grid(&self, modifiers: Modifiers) -> SnapGrid {
        if self.vp.snap_disabled(modifiers) {
            SnapGrid::off()
        } else {
            SnapGrid::new(self.snap, self.bars.clone()).zoomed(self.axis.px_per_tick)
        }
    }

    fn timeline_rect(&self) -> Rect {
        Rect::new(
            self.axis.x0,
            self.lanes_top(),
            self.bounds.x1.max(self.axis.x0),
            self.bounds.y1.max(self.lanes_top()),
        )
    }

    fn ruler_rect(&self) -> Rect {
        Rect::new(
            self.axis.x0,
            self.bounds.y0,
            self.bounds.x1.max(self.axis.x0),
            self.ruler_bottom(),
        )
    }

    /// The horizontal scrollbar track along the bottom of the timeline.
    fn hscroll_rect(&self) -> Rect {
        let tl = self.timeline_rect();
        Rect::new(tl.x0, (tl.y1 - HSCROLL_HEIGHT).max(tl.y0), tl.x1, tl.y1)
    }

    /// Total scrollable span in ticks: the song End or the content end (whichever is later) plus
    /// room, never less than the view.
    fn hscroll_total(&self) -> f64 {
        let end = self
            .song
            .tracks
            .iter()
            .flat_map(|t| t.lanes.iter())
            .flat_map(|l| l.clips.iter())
            .map(|c| c.start + c.length)
            .max()
            .unwrap_or(0)
            .max(self.song.end_tick()) as f64;
        let view = self.hscroll_rect().width() / self.axis.px_per_tick;
        (end + 4.0 * self.bars.bar_ticks_at(end as i64) as f64)
            .max(self.axis.scroll + view)
            .max(1.0)
    }

    /// The scrollbar thumb rectangle.
    fn hscroll_thumb(&self) -> Rect {
        let tr = self.hscroll_rect();
        let total = self.hscroll_total();
        let view = tr.width() / self.axis.px_per_tick;
        let len = (tr.width() * (view / total).min(1.0))
            .max(24.0)
            .min(tr.width());
        let x = tr.x0 + (tr.width() - len) * (self.axis.scroll / (total - view).max(1.0)).min(1.0);
        Rect::new(x, tr.y0 + 2.0, x + len, tr.y1 - 2.0)
    }

    /// Scrolls so the thumb's left edge is at `x`.
    fn hscroll_to(&mut self, x: f64) {
        let tr = self.hscroll_rect();
        let total = self.hscroll_total();
        let view = tr.width() / self.axis.px_per_tick;
        let len = self.hscroll_thumb().width();
        let span = (tr.width() - len).max(1.0);
        let f = ((x - tr.x0) / span).clamp(0.0, 1.0);
        self.axis.scroll = f * (total - view).max(0.0);
    }

    fn snap_rect(&self) -> Rect {
        let (x, y) = (self.bounds.x0, self.bounds.y0);
        Rect::new(x + 46.0, y + 8.0, x + 100.0, y + 26.0)
    }

    /// A toolbar button in the corner: the first five right of the snap selector, the rest in a
    /// smaller row below them, right of the corner buttons.
    fn tool_rect(&self, tool: Tool) -> Rect {
        let i = Tool::ALL.iter().position(|t| *t == tool).unwrap_or(0);
        if i < 5 {
            let (x, y) = (
                self.bounds.x0 + 106.0 + i as f64 * 20.0,
                self.bounds.y0 + 8.0,
            );
            return Rect::new(x, y, x + 19.0, y + 18.0);
        }
        let (x, y) = (
            self.bounds.x0 + 130.0 + (i - 5) as f64 * 26.0,
            self.bounds.y0 + 27.0,
        );
        Rect::new(x, y, x + 25.0, y + 11.0)
    }

    fn clamp_scroll(&mut self) {
        let visible = (self.bounds.y1 - self.lanes_top()).max(0.0);
        let max = (self.content_height - visible).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, max);
    }

    fn row_rect(&self, row: &Row) -> Rect {
        let y = self.lanes_top() + row.y - self.scroll_y;
        Rect::new(self.bounds.x0, y, self.bounds.x1, y + row.h)
    }

    fn row_of(&self, track: usize, lane: usize) -> Option<&Row> {
        self.rows
            .iter()
            .find(|r| r.kind == RowKind::Lane { track, lane })
    }

    fn row_at(&self, y: f64) -> Option<&Row> {
        self.rows.iter().find(|r| {
            let rr = self.row_rect(r);
            y >= rr.y0 && y < rr.y1
        })
    }

    fn clip_rect_in(&self, row: Rect, clip: &Clip) -> Rect {
        Rect::new(
            self.axis.tick_to_x(clip.start),
            row.y0 + 3.0,
            self.axis.tick_to_x(clip.start + clip.length),
            row.y1 - 3.0,
        )
    }

    /// A header control's rectangle in the header row `row`. A row shorter than
    /// [`COMPACT_BELOW`] has one line: the chevron, the name and the three buttons, centred
    /// vertically; taller rows keep the two lines, the buttons on the second.
    fn button_rect(&self, row: Rect, button: TrackButton) -> Rect {
        let (x, y) = (self.bounds.x0, row.y0);
        if row.height() < COMPACT_BELOW {
            let cy = y + row.height() / 2.0;
            let (top, bottom) = (cy - 8.0, cy + 8.0);
            return match button {
                TrackButton::Expand => Rect::new(x + 10.0, cy - 7.0, x + 24.0, cy + 7.0),
                TrackButton::Mute => Rect::new(x + 112.0, top, x + 132.0, bottom),
                TrackButton::Solo => Rect::new(x + 136.0, top, x + 156.0, bottom),
                TrackButton::Arm => Rect::new(x + 160.0, top, x + 180.0, bottom),
                TrackButton::AddLane
                | TrackButton::Input
                | TrackButton::Monitor
                | TrackButton::Tuner
                | TrackButton::Keys
                | TrackButton::Controllers => Rect::ZERO,
            };
        }
        match button {
            TrackButton::Expand => Rect::new(x + 10.0, y + 9.0, x + 24.0, y + 23.0),
            TrackButton::Mute => Rect::new(x + 30.0, y + 33.0, x + 50.0, y + 49.0),
            TrackButton::Solo => Rect::new(x + 54.0, y + 33.0, x + 74.0, y + 49.0),
            TrackButton::Arm => Rect::new(x + 78.0, y + 33.0, x + 98.0, y + 49.0),
            TrackButton::AddLane => Rect::new(x + 108.0, y + 33.0, x + 162.0, y + 49.0),
            TrackButton::Input => Rect::new(x + 104.0, y + 33.0, x + 164.0, y + 49.0),
            TrackButton::Monitor => Rect::new(x + 168.0, y + 33.0, x + 200.0, y + 49.0),
            TrackButton::Tuner => Rect::new(x + 168.0, y + 8.0, x + 200.0, y + 24.0),
            TrackButton::Keys => Rect::new(x + 172.0, y + 8.0, x + 187.0, y + 24.0),
            TrackButton::Controllers => Rect::new(x + 144.0, y + 8.0, x + 168.0, y + 24.0),
        }
    }

    /// A control's rectangle in the header of track `track`, whose first lane is the row `row`:
    /// [`Self::button_rect`] moved right by the track's indent. The buttons that sit before the
    /// right end of the header move with it; the input selector gives up width instead, and the
    /// monitor button, at the right end, stays. A compact row moves its buttons by at most
    /// [`COMPACT_SHIFT`], so the last one stays inside the header.
    fn track_button_rect(&self, row: Rect, track: usize, button: TrackButton) -> Rect {
        let r = self.button_rect(row, button);
        let indent = self.track_indent(track);
        let by = |dx: f64| Rect::new(r.x0 + dx, r.y0, r.x1 + dx, r.y1);
        match button {
            // The automation track's picker is a small "+" before its first lane's controls.
            TrackButton::AddLane if self.is_automation_track(track) => {
                Rect::new(r.x0 - 4.0 + indent, r.y0, r.x0 + 22.0 + indent, r.y1)
            }
            TrackButton::Expand | TrackButton::AddLane => by(indent),
            TrackButton::Mute | TrackButton::Solo | TrackButton::Arm => {
                by(if row.height() < COMPACT_BELOW {
                    indent.min(COMPACT_SHIFT)
                } else {
                    indent
                })
            }
            TrackButton::Input => Rect::new(r.x0 + indent, r.y0, r.x1, r.y1),
            TrackButton::Monitor
            | TrackButton::Tuner
            | TrackButton::Keys
            | TrackButton::Controllers => r,
        }
    }

    fn find_clip(&self, id: ClipId) -> Option<(usize, usize, &Clip)> {
        find_clip(&self.song, id)
    }

    fn param_of(&self, track: usize, lane: usize) -> ParamDescriptor {
        self.lane_params
            .get(track)
            .and_then(|l| l.get(lane).copied().flatten())
            .unwrap_or(sp::FALLBACK_PARAM)
    }

    fn point_positions(&self, track: usize, lane: usize, clip: &Clip) -> Vec<(usize, Point)> {
        let ClipContent::Automation(points) = &clip.content else {
            return Vec::new();
        };
        let Some(row) = self.row_of(track, lane) else {
            return Vec::new();
        };
        let r = self.clip_rect_in(self.row_rect(row), clip);
        let (top, bottom) = value_range(r);
        let p = self.param_of(track, lane);
        let mut out = Vec::new();
        for w in seq_edit::content_windows(clip) {
            let len = w.song_end - w.song_start;
            for (i, ap) in points.iter().enumerate() {
                if ap.tick >= w.content_start && ap.tick < w.content_start + len {
                    let x = self
                        .axis
                        .tick_to_x(w.song_start + ap.tick - w.content_start);
                    let n = f64::from(seq_edit::value_to_norm(&p, ap.value));
                    out.push((i, Point::new(x, bottom - n * (bottom - top))));
                }
            }
        }
        out
    }

    /// What is under `pos`: the grabs of the playhead, the loop locators and the marker lines
    /// first, then the rest ([`Self::hit_base`]).
    fn hit(&self, pos: Point) -> Hit {
        self.line_hit(pos).unwrap_or_else(|| self.hit_base(pos))
    }

    /// The thin things drawn over the timeline that a press grabs: the playhead (flag in the
    /// ruler, line in the grid), the loop locators, the marker lines. In the grid they only
    /// answer to the Select tool and sit within [`LINE_GRAB`] of the line, and a clip's own
    /// controls keep their press.
    fn line_hit(&self, pos: Point) -> Option<Hit> {
        if self.menu.as_ref().is_some_and(|m| m.rect().contains(pos))
            || (self.list_on() && self.marker_list_rect().contains(pos))
            || !self.bounds.contains(pos)
            || self.hscroll_rect().contains(pos)
            || self.vscroll_zone().contains(pos)
            || pos.x < self.timeline_rect().x0
        {
            return None;
        }
        let near = |tick: i64| (self.axis.tick_to_x(tick) - pos.x).abs() <= LINE_GRAB;
        let ruler = self.ruler_bottom();
        if pos.y < ruler {
            if pos.y < self.bounds.y0 + LABEL_BAND {
                return None;
            }
            if pos.y >= ruler - PLAYHEAD_FLAG && near(self.playhead) {
                return Some(Hit::Playhead);
            }
            let (a, z) = self.song.loop_range;
            let dist = |t: i64| (self.axis.tick_to_x(t) - pos.x).abs();
            // The flags first, the right locator's before the left's and both before the End's
            // (R and E often share the song's last tick: the locator wins where they touch);
            // the lines only where no flag is under the pointer, locators before the End.
            let flags = self.flags((a, z), self.song.end_tick());
            for kind in [FlagKind::Right, FlagKind::Left, FlagKind::End] {
                let f = flags.iter().find(|f| f.kind == kind)?;
                if self.flag_grab_rect(f).contains(pos) {
                    return Some(match kind {
                        FlagKind::Left => Hit::LoopEdge(false),
                        FlagKind::Right => Hit::LoopEdge(true),
                        FlagKind::End => Hit::EndMark,
                    });
                }
            }
            if near(a) || near(z) {
                return Some(Hit::LoopEdge(dist(z) <= dist(a)));
            }
            return near(self.song.end_tick()).then_some(Hit::EndMark);
        }
        if pos.y < self.lanes_top() || self.vp.shown_tool() != Tool::Select {
            return None;
        }
        // The handle of a lane's static value is drawn over the clips.
        if let Some(hit) = self.static_handle_at(pos) {
            return Some(hit);
        }
        // A clip's own controls (edges, fades, points, mute) keep their press.
        if matches!(
            self.hit_base(pos),
            Hit::Clip { part, .. }
                if !matches!(part, ClipPart::Body | ClipPart::AutoBody | ClipPart::Header)
        ) {
            return None;
        }
        // Clear of the timeline's left edge, where a stopped playhead sits and a band starts.
        if pos.x - self.timeline_rect().x0 <= 2.0 * LINE_GRAB {
            return None;
        }
        if near(self.playhead) {
            return Some(Hit::Playhead);
        }
        self.marker_line_at(pos.x).map(Hit::MarkerLine)
    }

    fn hit_base(&self, pos: Point) -> Hit {
        if let Some(m) = &self.menu {
            if let Some(i) = m.row_at(pos) {
                return Hit::Menu(i);
            }
            if m.rect().contains(pos) {
                return Hit::Empty;
            }
        }
        if self.list_on() && self.marker_list_rect().contains(pos) {
            return Hit::Panel(self.list_hit(pos));
        }
        if !self.bounds.contains(pos) {
            return Hit::Empty;
        }
        let tl = self.timeline_rect();
        if self.hscroll_rect().contains(pos) {
            return Hit::HScroll;
        }
        if let Some(h) = self.nav_hit(pos) {
            return h;
        }
        if pos.y < self.ruler_bottom() {
            if pos.x < tl.x0 {
                if let Some(t) = Tool::ALL
                    .into_iter()
                    .find(|t| self.tool_rect(*t).contains(pos))
                {
                    return Hit::Tool(t);
                }
                if let Some(b) = CornerButton::ALL
                    .into_iter()
                    .find(|b| self.corner_button_rect(*b).contains(pos))
                {
                    return Hit::CornerButton(b);
                }
                return if self.snap_rect().contains(pos) {
                    Hit::Snap
                } else {
                    Hit::Corner
                };
            }
            if pos.y < self.bounds.y0 + LABEL_BAND {
                if let Some(i) = (0..self.song.meter.len())
                    .find(|i| self.meter_tag_rect(*i).is_some_and(|r| r.contains(pos)))
                {
                    return Hit::MeterTag(i);
                }
                return Hit::RulerLabel;
            }
            return Hit::RulerBand;
        }
        if pos.y < self.overview_bottom() {
            // The overview strip's header cell (the strip itself answered above).
            return Hit::Empty;
        }
        if pos.y < self.markers_bottom() {
            // The marker strip (only when it is shown).
            if pos.x < tl.x0 {
                return Hit::Empty;
            }
            return self.strip_hit(pos);
        }
        if pos.y >= self.energy_bottom() && pos.y < self.harmony_bottom() {
            // The key and chord lanes (only when they are shown).
            return self.harmony_hit(pos);
        }
        if pos.y >= self.harmony_bottom() && pos.y < self.lanes_top() {
            // The video row (only when the song has a film and the row is on).
            return self.video_hit(pos);
        }
        if pos.y >= self.tempo_bottom() && pos.y < self.energy_bottom() {
            // The energy lane (only when it is shown): nothing to press.
            return if pos.x < tl.x0 {
                Hit::Empty
            } else {
                Hit::EnergyLane
            };
        }
        if pos.y < self.tempo_bottom() {
            // The tempo lane (only when it is shown).
            if pos.x < tl.x0 {
                return if self.tempo_lane && self.tempo_arm_rect().contains(pos) {
                    Hit::TempoArm
                } else {
                    Hit::Empty
                };
            }
            let lane_rect = self.tempo_rect();
            let range = lane::bpm_range(&self.song.tempo);
            let nearest = self
                .song
                .tempo
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    (
                        i,
                        lane::point_pos(e, lane_rect, &self.axis, range).distance(pos),
                    )
                })
                .filter(|(_, d)| *d <= lane::POINT_HIT)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            return nearest.map_or(Hit::TempoLane, |(i, _)| Hit::TempoPoint(i));
        }
        let Some(row) = self.row_at(pos.y) else {
            return Hit::Empty;
        };
        let rr = self.row_rect(row);
        match &row.kind {
            kind @ (RowKind::TakeGroup { .. } | RowKind::Take { .. }) => {
                self.takes_hit(kind, rr, pos).unwrap_or(Hit::Empty)
            }
            RowKind::Folder { group } => {
                if pos.x < tl.x0 {
                    self.folder_hit(*group, rr, pos)
                } else if let Some(i) = self.folder_clip_at(*group, pos) {
                    Hit::FolderClip(*group, i)
                } else {
                    Hit::Folder(*group)
                }
            }
            RowKind::AddTrack(d) => {
                if pos.x < tl.x0 {
                    Hit::AddTrack(d.clone())
                } else {
                    Hit::Empty
                }
            }
            RowKind::AddAudio => {
                if pos.x < tl.x0 {
                    Hit::AddAudio
                } else {
                    Hit::Empty
                }
            }
            RowKind::Lane { track, lane } => {
                let (track, lane) = (*track, *lane);
                if pos.x < tl.x0 {
                    if lane == 0 && pos.y >= rr.y1 - heights::EDGE_GRAB {
                        return Hit::TrackEdge(track);
                    }
                    if lane == 0 {
                        for &b in self.header_buttons(track) {
                            if button_shown(rr, b)
                                && self.track_button_rect(rr, track, b).contains(pos)
                            {
                                return Hit::Button(track, b);
                            }
                        }
                        if self.is_automation_track(track) && rr.height() >= COMPACT_BELOW {
                            for b in [LaneButton::Arm, LaneButton::Mode] {
                                if self.lane_button_rect(rr, track, 0, b).contains(pos) {
                                    return Hit::LaneButton(track, 0, b);
                                }
                            }
                        }
                        if let Some(h) = self.meter_hit(rr, track, pos) {
                            return h;
                        }
                        if let Some(h) = self.comment_hit(rr, track, pos) {
                            return h;
                        }
                        if let Some(h) = self.note_lane_header_hit(rr, track, 0, pos) {
                            return h;
                        }
                        if let Some(h) = self.track_name_hit(rr, track, pos) {
                            return h;
                        }
                    } else if self.is_extra_note_lane(track, lane) {
                        return self
                            .note_lane_header_hit(rr, track, lane, pos)
                            .unwrap_or(Hit::NoteLaneHeader(track, lane));
                    } else if self.is_automation_lane(track, lane) {
                        let folded = self.is_lane_folded(track, lane);
                        let buttons: &[LaneButton] = if folded {
                            &[LaneButton::Fold]
                        } else {
                            &[
                                LaneButton::Fold,
                                LaneButton::Arm,
                                LaneButton::Mode,
                                LaneButton::Mute,
                                LaneButton::Delete,
                            ]
                        };
                        for &b in buttons {
                            if self.lane_button_rect(rr, track, lane, b).contains(pos) {
                                return Hit::LaneButton(track, lane, b);
                            }
                        }
                    }
                    return Hit::Header(track);
                }
                if self.is_lane_folded(track, lane) {
                    // A folded lane is a strip to look at: nothing in it can be edited.
                    return Hit::Empty;
                }
                let Some(l) = self.song.tracks.get(track).and_then(|t| t.lanes.get(lane)) else {
                    return Hit::Empty;
                };
                // The clips of a frozen track are hidden behind its render: nothing to grab.
                if (lane == 0 || self.is_stack_lane(track, lane))
                    && self.song.tracks[track].frozen.is_some()
                {
                    return Hit::Lane { track, lane };
                }
                for clip in l.clips.iter().rev() {
                    let r = self.clip_rect_in(rr, clip);
                    if !(r.contains(pos)) {
                        continue;
                    }
                    let id = clip.id;
                    let automation = matches!(clip.content, ClipContent::Automation(_));
                    if automation {
                        let pts = self.point_positions(track, lane, clip);
                        let ps: Vec<Point> = pts.iter().map(|(_, p)| *p).collect();
                        if let Some(k) = seq_edit::nearest_point(&ps, pos, POINT_RADIUS) {
                            return Hit::Clip {
                                track,
                                lane,
                                id,
                                part: ClipPart::Point(pts[k].0),
                            };
                        }
                    }
                    if mute_button_rect(r, tl, matches!(clip.content, ClipContent::Audio(_)))
                        .is_some_and(|b| b.contains(pos))
                    {
                        return Hit::Clip {
                            track,
                            lane,
                            id,
                            part: ClipPart::Mute,
                        };
                    }
                    if let ClipContent::Audio(a) = &clip.content
                        && let Some(i) = self.envelope_point_at(pos, r, clip, a, tl)
                    {
                        return Hit::Clip {
                            track,
                            lane,
                            id,
                            part: ClipPart::GainPoint(i),
                        };
                    }
                    if let Some(part) = self.audio_handle_at(pos, r, clip, tl) {
                        return Hit::Clip {
                            track,
                            lane,
                            id,
                            part,
                        };
                    }
                    if self.crossfade_handle_at(pos, r, clip) {
                        return Hit::Clip {
                            track,
                            lane,
                            id,
                            part: ClipPart::CrossfadeLength,
                        };
                    }
                    if loop_handle_rect(r, tl, clip)
                        .is_some_and(|h| h.inflate(1.0, 1.0).contains(pos))
                    {
                        return Hit::Clip {
                            track,
                            lane,
                            id,
                            part: ClipPart::LoopHandle,
                        };
                    }
                    let part = match seq_edit::hit_span(pos.x, r.x0, r.x1, EDGE_PX) {
                        Some(SpanPart::End) => ClipPart::Edge,
                        _ if pos.x < r.x0 + EDGE_PX.min(r.width() / 3.0) => ClipPart::EdgeStart,
                        _ if pos.y < r.y0 + clip_header(clip, r) => ClipPart::Header,
                        _ if automation => ClipPart::AutoBody,
                        _ => ClipPart::Body,
                    };
                    return Hit::Clip {
                        track,
                        lane,
                        id,
                        part,
                    };
                }
                Hit::Lane { track, lane }
            }
        }
    }

    fn merge_id(&mut self) -> u64 {
        let m = self.next_merge;
        self.next_merge += 1;
        m
    }

    // ------------------------------------------------------------------ events

    /// Handles one event and returns what the app must do. Calls [`Self::sync`] first.
    /// `Resize` is ignored (use [`Self::set_bounds`]).
    pub fn handle(&mut self, event: &UiEvent, doc: &RackDoc, registry: &Registry) -> Vec<UiAction> {
        self.sync_current(doc, registry);
        let mut out = std::mem::take(&mut self.lost_drag);
        if self.split_route(event) {
            return out;
        }
        if self.insp_on() && self.insp_event(event, &mut out) {
            return out;
        }
        if self.org_edit_event(event) || self.rename_event(event) {
            return out;
        }
        match event {
            UiEvent::Ime(_) => {}
            UiEvent::ScaleChanged(s) => self.set_scale(*s),
            UiEvent::Resize(_) => {}
            UiEvent::ModifiersChanged { modifiers } => {
                if self.vp.set_held(*modifiers) {
                    self.repaint = true;
                }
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
                self.pointer_up(*pos, *modifiers, &mut out)
            }
            UiEvent::PointerLeave => {
                if self.hover.take().is_some() {
                    self.repaint = true;
                }
            }
            UiEvent::Wheel {
                delta,
                pos,
                modifiers,
            } => self.wheel(delta.x, delta.y, *pos, *modifiers),
            UiEvent::Key {
                key,
                modifiers,
                pressed: true,
            } => self.key(key, *modifiers, &mut out),
            UiEvent::Key { .. } => {}
            UiEvent::FileHover { pos, paths } => self.file_hover(*pos, paths, doc, registry),
            UiEvent::FileHoverCancel => {
                self.set_drop_hover(None);
                self.set_clip_hover(None);
                self.set_header_hover(None);
            }
            UiEvent::FileDrop { pos, paths } => {
                self.set_drop_hover(None);
                self.set_clip_hover(None);
                self.set_header_hover(None);
                // MIDI files land on the note lane under the pointer, else make new tracks.
                // Library items are never imported as audio: a clip lands on a note lane,
                // every other item (and a clip anywhere else) is refused.
                let midi = library_drop::midi_files(paths);
                if !midi.is_empty() {
                    if let Some(tick) = self.drop_tick_at(*pos) {
                        let lane = self
                            .clip_drop_target_at(*pos)
                            .map(|(track, lane, _)| (track, lane));
                        out.push(UiAction::ImportMidi {
                            paths: midi,
                            lane,
                            tick,
                        });
                    }
                } else if paths.iter().any(|p| library_drop::is_library(p)) {
                    if let Some((path, (drop, _))) =
                        self.header_library_drop(paths, *pos, doc, registry)
                    {
                        out.push(match drop {
                            HeaderDrop::Replace(device) => {
                                UiAction::ReplaceWithLibrary { path, device }
                            }
                            HeaderDrop::Insert(place) => {
                                UiAction::InsertLibraryTrack { path, place }
                            }
                        });
                    } else if let Some(path) = library_drop::clip_item(paths)
                        && let Some((track, lane, tick)) = self.clip_drop_target_at(*pos)
                    {
                        out.push(UiAction::InsertLibraryClip {
                            path: path.clone(),
                            track,
                            lane,
                            tick,
                        });
                    }
                } else if !paths.is_empty()
                    && let Some((target, tick)) = self.drop_target_at(*pos)
                {
                    out.push(UiAction::ImportAudio {
                        paths: paths.clone(),
                        target,
                        tick,
                    });
                }
            }
        }
        out
    }

    fn set_clip_hover(&mut self, hover: Option<(DeviceKey, usize, i64)>) {
        if self.clip_hover != hover {
            self.clip_hover = hover;
            self.repaint = true;
        }
    }

    fn file_hover(
        &mut self,
        pos: Point,
        paths: &[std::path::PathBuf],
        doc: &RackDoc,
        registry: &Registry,
    ) {
        if !library_drop::midi_files(paths).is_empty() {
            self.set_header_hover(None);
            // The marker of a lane drop over a note lane, the new-tracks indicator elsewhere.
            let lane = self.clip_drop_target_at(pos);
            self.set_clip_hover(lane.clone());
            let hover = match lane {
                Some(_) => None,
                None => self.drop_tick_at(pos).map(|tick| DropHover {
                    target: ImportTarget::NewTracks,
                    tick,
                    count: paths.len(),
                }),
            };
            self.set_drop_hover(hover);
            return;
        }
        if paths.iter().any(|p| library_drop::is_library(p)) {
            self.set_drop_hover(None);
            let header = self
                .header_library_drop(paths, pos, doc, registry)
                .map(|(_, found)| found);
            self.show_header_drop(header);
            let target = library_drop::clip_item(paths).and_then(|_| self.clip_drop_target_at(pos));
            self.set_clip_hover(target);
            return;
        }
        self.set_clip_hover(None);
        self.set_header_hover(None);
        let hover = if paths.is_empty() {
            None
        } else {
            self.drop_target_at(pos).map(|(target, tick)| DropHover {
                target,
                tick,
                count: paths.len(),
            })
        };
        self.set_drop_hover(hover);
    }

    fn set_drop_hover(&mut self, hover: Option<DropHover>) {
        if self.drop_hover != hover {
            self.drop_hover = hover;
            self.repaint = true;
        }
    }

    fn step(&self, modifiers: Modifiers) -> SnapGrid {
        self.grid(modifiers)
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
        self.repaint = true;
        if !matches!(self.drag, Drag::None) {
            return;
        }
        // A menu that opened on a boundary is over once the pointer goes somewhere else.
        self.mk.ctx_boundary = None;
        if button == PointerButton::Middle {
            self.drag = Drag::Pan { last: pos };
            return;
        }
        if self.menu.is_none() {
            let nav = self.hit(pos);
            if self.nav_down(pos, button, &nav) {
                return;
            }
        }
        if button == PointerButton::Primary && self.menu.is_none() && self.hit(pos) == Hit::HScroll
        {
            let thumb = self.hscroll_thumb();
            let grab = if thumb.contains(pos) {
                pos.x - thumb.x0
            } else {
                thumb.width() / 2.0
            };
            self.drag = Drag::HScroll { grab };
            self.hscroll_to(pos.x - grab);
            return;
        }
        // The lines drawn over the timeline are grabbed with the primary button only; the other
        // buttons reach what lies under them.
        // Shift and Ctrl (band, toggle) keep the grid under a line as well.
        let hit = match self.hit(pos) {
            Hit::Playhead | Hit::MarkerLine(_)
                if button != PointerButton::Primary
                    || (pos.y >= self.ruler_bottom()
                        && (modifiers.shift || modifiers.command())) =>
            {
                self.hit_base(pos)
            }
            h => h,
        };
        if button == PointerButton::Secondary && self.field_right_click(pos) {
            return;
        }
        if self.rename_press(pos, clicks, modifiers.shift, out) {
            return;
        }
        if self.org_edit_press(pos, clicks, modifiers.shift, out) {
            return;
        }
        if let Some(m) = self.menu.take() {
            if let Hit::Menu(i) = hit
                && button == PointerButton::Primary
            {
                match &m.kind {
                    MenuKind::Param => {
                        let (device, param) = (m.device.clone(), m.items[i].0.clone());
                        out.push(song_cmd(if m.checked.get(i).copied().unwrap_or(false) {
                            SongCommand::RemoveAutomationLane { device, param }
                        } else {
                            SongCommand::AddAutomationLane { device, param }
                        }));
                    }
                    MenuKind::Takes(commands) => {
                        if let Some(cmd) = commands.get(i) {
                            out.push(cmd.clone());
                        }
                    }
                    MenuKind::Harmony(rows) => {
                        if let Some(row) = rows.get(i) {
                            self.harmony_row(row, out);
                        }
                    }
                    MenuKind::Input(options) => {
                        let (current, source) = self
                            .audio_header(&m.device)
                            .map_or((InputSel::Off, RecSource::Interface), |h| {
                                (h.input, h.source)
                            });
                        // One undo step for the whole change.
                        let cables = audio::source_change(&m.device, source, current, options[i]);
                        if !cables.is_empty() {
                            out.push(UiAction::Command(Command::Batch(cables)));
                        }
                    }
                }
            }
            return;
        }
        let primary = button == PointerButton::Primary;
        // A press anywhere but on a header forgets the automation lane picked before.
        if !matches!(hit, Hit::Header(_) | Hit::LaneButton(..)) {
            self.picked_lane = None;
            self.picked_note_lane = None;
        }
        let tool = self.vp.effective_tool(modifiers);
        // The hand and the magnifier take every press over the lanes (a clip's mute button
        // keeps its own).
        if primary
            && matches!(tool, Tool::Hand | Tool::Magnifier)
            && self.timeline_rect().contains(pos)
            && match hit {
                Hit::Clip { part, .. } => part != ClipPart::Mute,
                Hit::Lane { .. } | Hit::Empty => true,
                _ => false,
            }
        {
            self.drag = if tool == Tool::Hand {
                Drag::Pan { last: pos }
            } else {
                Drag::Zoom {
                    start: pos,
                    end: pos,
                    moved: false,
                    out: modifiers.shift,
                }
            };
            return;
        }
        if primary {
            // A press on an empty stretch of a lane is where a paste lands; a press anywhere
            // else gives that spot up.
            self.lane_click = match &hit {
                Hit::Lane { track, .. } => self
                    .song
                    .tracks
                    .get(*track)
                    .map(|t| (t.device.clone(), self.axis.x_to_tick(pos.x).max(0))),
                _ => None,
            };
            if self.range_press(&hit, pos, modifiers, tool) {
                return;
            }
            self.range_sel = None;
        }
        if !matches!(
            hit,
            Hit::Clip {
                part: ClipPart::GainPoint(_),
                ..
            }
        ) {
            self.au.env_sel = None;
        }
        if !matches!(hit, Hit::TempoPoint(_) | Hit::MeterTag(_)) {
            self.tempo_sel = None;
            self.meter_sel = None;
        }
        if !matches!(hit, Hit::VideoBar(_) | Hit::VideoHeader) {
            self.video_deselect();
        }
        if !matches!(hit, Hit::Harmony(_)) {
            self.harmony_deselect();
        }
        if !matches!(
            hit,
            Hit::Marker(_) | Hit::MarkerLine(_) | Hit::Range(..) | Hit::Panel(_)
        ) {
            self.mk.sel = None;
        }
        let in_ruler = matches!(
            hit,
            Hit::RulerLabel | Hit::RulerBand | Hit::LoopEdge(_) | Hit::Playhead | Hit::EndMark
        ) && pos.y < self.ruler_bottom();
        if primary
            && in_ruler
            && let Some(right) = locator_edge(modifiers)
        {
            // The modifier picks the locator (see `locator_edge`).
            // The modifier is the gesture here, not the no-snap hold: the locator always snaps.
            let grid = self.step(Modifiers::NONE);
            let t = snap_round(self.axis.x_to_tick(pos.x), grid.clone()).max(0);
            let min = seq_edit::min_length(grid, MIN_TICKS);
            out.push(song_cmd(SongCommand::SetLoop {
                range: locator_range(self.song.loop_range, right, t, min),
                enabled: self.song.loop_enabled,
            }));
            return;
        }
        if primary && in_ruler && modifiers.shift && !modifiers.alt && !modifiers.command() {
            // Shift+click sets the End marker at the snapped tick (never at zero).
            let t = snap_round(self.axis.x_to_tick(pos.x), self.step(Modifiers::NONE)).max(1);
            if t != self.song.end_tick() {
                out.push(song_cmd(SongCommand::SetSongEnd(t)));
            }
            return;
        }
        match hit {
            Hit::MarkerLine(id) => self.marker_down(id, pos, button, clicks, tool, out),
            Hit::Playhead => {
                self.drag = Drag::Playhead {
                    grab: self.axis.x_to_tick(pos.x) - self.playhead,
                    last: self.playhead,
                };
            }
            Hit::StaticHandle(track, lane) if primary => self.static_down(track, lane, pos),
            Hit::EndMark if primary => {
                let end = self.song.end_tick();
                self.drag = Drag::End {
                    start: pos,
                    original: end,
                    end,
                    moved: false,
                };
            }
            Hit::LoopEdge(right) if primary => {
                let r = self.song.loop_range;
                self.drag = Drag::LoopEdge {
                    start: pos,
                    right,
                    original: r,
                    range: r,
                    moved: false,
                };
            }
            Hit::Marker(id) => self.marker_down(id, pos, button, clicks, tool, out),
            Hit::Range(id, part) => self.range_down(id, part, pos, button, clicks, tool, out),
            Hit::MarkerStrip(row) => {
                self.strip_down(row, pos, button, modifiers, clicks, tool, out);
            }
            Hit::Panel(h) => self.list_down(h, pos, button, clicks, out),
            Hit::TempoPoint(i) => self.tempo_point_down(i, button, pos, tool, out),
            Hit::TempoArm if primary => out.push(UiAction::ToggleTempoArm),
            Hit::Harmony(part) => self.harmony_down(part, pos, button, modifiers, clicks, out),
            Hit::VideoToggle if primary => self.video_toggle(),
            Hit::VideoHeader => self.video_down(None, pos, button),
            Hit::VideoBar(part) => self.video_down(Some(part), pos, button),
            Hit::TempoLane => self.tempo_lane_down(pos, button, modifiers, clicks, tool, out),
            Hit::MeterTag(i) => self.meter_tag_down(i, button, pos, tool, out),
            Hit::RulerLabel | Hit::RulerBand | Hit::LoopEdge(_) | Hit::EndMark
                if button == PointerButton::Secondary =>
            {
                // The tick the End and locator entries of the menu would set: the snapped one
                // under the pointer (the End never at zero, the left locator may be).
                let snapped = snap_round(self.axis.x_to_tick(pos.x), self.step(modifiers));
                self.mk.ctx_tick = snapped.max(1);
                self.mk.ctx_loop_tick = snapped.max(0);
                self.ctx_bar =
                    u32::try_from(self.bars.bar_of(self.axis.x_to_tick(pos.x)).max(1)).unwrap_or(1);
                self.ctx_meter = None;
                self.mk.ctx_boundary = Some(self.song.nearest_bar_line(self.axis.x_to_tick(pos.x)));
                out.push(UiAction::ContextMenu {
                    target: ContextTarget::RulerMeter,
                    at: pos,
                });
            }
            Hit::TrackEdge(track) if primary => self.height_down(track, pos, clicks, out),
            Hit::Snap if primary => {
                self.drag = Drag::Snap {
                    steps: StepDrag::new(pos.y),
                }
            }
            Hit::Snap => self.snap = self.snap.cycle(false),
            Hit::Tool(t) if primary => self.set_tool(t),
            Hit::CornerButton(b) if primary => out.extend(self.corner_action(b)),
            Hit::CornerButton(CornerButton::Quantize) => {
                out.push(UiAction::Quantize(QuantizeAction::Options));
            }
            Hit::RulerLabel if primary && tool == Tool::Razor => {
                // The razor in the ruler splits every track at the snapped position.
                let at = snap_round(self.axis.x_to_tick(pos.x), self.step(modifiers));
                out.extend(self.split_all_at(at, None));
            }
            Hit::RulerLabel | Hit::RulerBand if primary => {
                // A press locates; the drag goes on locating the snapped tick under the pointer.
                let t = snap_round(self.axis.x_to_tick(pos.x), self.step(modifiers)).max(0);
                out.push(UiAction::Transport(TransportAction::Locate(t)));
                self.drag = Drag::Playhead { grab: 0, last: t };
            }
            Hit::TakePick(..) | Hit::TakeDelete(..) | Hit::TakeSpan(..) | Hit::TakeStrip(_)
                if button == PointerButton::Secondary =>
            {
                // Several selected tracks stay selected under the menu: it can link their groups.
                let group = match hit {
                    Hit::TakePick(g, _)
                    | Hit::TakeDelete(g, _)
                    | Hit::TakeSpan(g, _)
                    | Hit::TakeStrip(g) => g,
                    _ => 0,
                };
                if self.selection_groups(group).is_empty() {
                    self.selected_track = None;
                }
                self.takes_menu(&hit, pos);
            }
            Hit::TakeToggle(_)
            | Hit::TakeFlatten(_)
            | Hit::TakePick(..)
            | Hit::TakeDelete(..)
            | Hit::TakeSpan(..)
            | Hit::TakeStrip(_)
                if primary =>
            {
                // A comp in one of several selected tracks keeps them selected: it is linked.
                let linked =
                    matches!(hit, Hit::TakeSpan(g, _) if !self.linked_groups(g).is_empty());
                if !linked {
                    self.selected_track = None;
                }
                self.takes_down(&hit, pos, modifiers, doc, registry, out);
            }
            Hit::FolderFader(g) if primary => self.folder_fader_down(g, pos, clicks, out),
            Hit::FolderFader(g) => {
                self.folder_down(&Hit::Folder(g), pos, button, modifiers, clicks, out);
            }
            Hit::FolderToggle(_)
            | Hit::FolderButton(..)
            | Hit::Folder(_)
            | Hit::TrackName(_)
            | Hit::Comment(_) => {
                self.folder_down(&hit, pos, button, modifiers, clicks, out);
            }
            Hit::FolderClip(..) => {
                self.folder_clip_down(&hit, pos, button, modifiers, clicks, out);
            }
            Hit::Button(track, b) if primary => self.track_button(track, b, doc, registry, out),
            Hit::TrackMeter(track) => {
                // The meter is part of the header: a press picks the track like any press on it
                // (select, extend, drag, menu), and a primary one also clears the clip lamp.
                if primary {
                    self.meter_click(track);
                }
                self.header_down(track, button, modifiers, pos, out);
            }
            Hit::LaneButton(track, lane, b) if primary => self.lane_button(track, lane, b, out),
            Hit::NoteLaneHeader(track, lane) => {
                let secondary = button == PointerButton::Secondary;
                self.note_lane_header_down(track, lane, secondary, modifiers, clicks, pos, out);
            }
            Hit::AddTrack(device) if primary => {
                out.push(song_cmd(SongCommand::AddTrack { device }));
            }
            Hit::AddAudio if primary => {
                out.push(song_cmd(SongCommand::AddAudioTrack { name: None }));
            }
            Hit::Clip {
                track,
                lane,
                id,
                part,
            } => self.clip_down(track, lane, id, part, pos, button, modifiers, clicks, out),
            Hit::Header(track) => {
                self.header_down(track, button, modifiers, pos, out);
                // A double-click on the header itself (not on its name or a button) shows the
                // track's device in the rack.
                if primary && clicks >= 2 && !modifiers.shift && !modifiers.command() {
                    let device = self.song.tracks[track].device.clone();
                    out.push(UiAction::RevealInRack(device));
                }
            }
            Hit::Lane { track, lane } if button == PointerButton::Secondary => {
                self.pick_note_lane(track, lane);
                self.lane_click = self
                    .song
                    .tracks
                    .get(track)
                    .map(|t| (t.device.clone(), self.axis.x_to_tick(pos.x).max(0)));
                out.push(UiAction::ContextMenu {
                    target: ContextTarget::Lane,
                    at: pos,
                });
            }
            Hit::Lane { track, lane } if primary && tool == Tool::Razor => {
                self.start_razor(track, lane, None, pos, modifiers);
            }
            // The eraser's drag over empty lanes is a band that deletes the clips it touches.
            Hit::Lane { .. } if primary && tool == Tool::Eraser => self.start_erase_band(pos),
            Hit::Lane { .. } if primary && matches!(tool, Tool::Speaker | Tool::Mute) => {}
            Hit::Empty
                if primary
                    && tool == Tool::Eraser
                    && self.bounds.contains(pos)
                    && pos.x >= self.timeline_rect().x0
                    && pos.y >= self.lanes_top() =>
            {
                self.start_erase_band(pos);
            }
            // Shift or Ctrl on an empty lane starts the rubber band (a plain drag draws).
            Hit::Lane { .. }
                if primary
                    && tool == Tool::Select
                    && clicks < 2
                    && (modifiers.shift || modifiers.command())
                    && !modifiers.alt =>
            {
                self.start_marquee(pos, true);
            }
            // Below the last track, in the header column, the drag is a band over the headers.
            Hit::Empty
                if primary
                    && tool == Tool::Select
                    && self.bounds.contains(pos)
                    && pos.x < self.timeline_rect().x0
                    && pos.y >= self.lanes_top() =>
            {
                self.begin_header_band(pos, modifiers.shift || modifiers.command());
            }
            // Below the last track the plain drag is the rubber band.
            Hit::Empty
                if primary
                    && tool == Tool::Select
                    && self.bounds.contains(pos)
                    && pos.x >= self.timeline_rect().x0
                    && pos.y >= self.lanes_top() =>
            {
                self.start_marquee(pos, modifiers.shift || modifiers.command());
            }
            Hit::Lane { track, lane } if primary => {
                self.selected_track = None;
                self.point_sel = None;
                self.pick_note_lane(track, lane);
                // Audio lanes hold recordings and imported files: nothing is drawn on them.
                if self.song.tracks[track].is_audio() {
                    // A drag from empty space is the rubber band over clips, as on a note lane;
                    // a click without a drag gives up the clip selection when it ends.
                    if tool == Tool::Select {
                        self.start_marquee(pos, false);
                    } else {
                        self.selection.clear();
                    }
                    return;
                }
                let t = self.axis.x_to_tick(pos.x);
                let device = self.song.tracks[track].device.clone();
                let automation = self.is_automation_lane(track, lane);
                if clicks >= 2 {
                    // A double-click on an empty automation lane with the Select tool adds a
                    // point (a clip over the bar clicked, with a point at the pointer).
                    if automation
                        && tool == Tool::Select
                        && let Some(add) =
                            self.new_automation_point(&device, lane, t, pos, modifiers)
                    {
                        out.push(add);
                        return;
                    }
                    // A double-click on any other empty lane creates a one-bar clip.
                    let start = snap_floor(t, self.step(modifiers)).max(0);
                    let length = self.new_clip_length(start, modifiers);
                    out.push(self.drawn_clip((device, lane), automation, (start, length), pos));
                    return;
                }
                self.drag = Drag::Draw {
                    start: pos,
                    device,
                    lane,
                    automation,
                    t0: t,
                    t1: t,
                    moved: false,
                    modifiers,
                    pencil: tool == Tool::Pencil,
                };
            }
            _ => {}
        }
    }

    /// A press on a track header: selects the track (the clip selection gives way), Shift selects
    /// the range of tracks from the anchor (the track last picked with a plain click or Ctrl) to
    /// it in the order shown, Ctrl adds the track to the selection or takes it out, and a right
    /// click opens the header menu. A right click on one of several selected tracks keeps them
    /// all selected, so the menu can act on every one.
    fn header_down(
        &mut self,
        track: usize,
        button: PointerButton,
        modifiers: Modifiers,
        pos: Point,
        out: &mut Vec<UiAction>,
    ) {
        let device = self.song.tracks[track].device.clone();
        if button == PointerButton::Primary
            && modifiers.alt
            && !(modifiers.shift || modifiers.command())
        {
            // Alt starts a rubber band over the headers.
            self.begin_header_band(pos, false);
            return;
        }
        if button == PointerButton::Primary && (modifiers.shift || modifiers.command()) {
            if modifiers.shift {
                // Shift selects the range from the anchor (Shift+Ctrl adds it to the selection).
                self.select_track_range(&device, modifiers.command());
            } else {
                // Ctrl adds the track to the selection or takes it out.
                self.toggle_selected_track(&device);
            }
            return;
        }
        // The automation lane whose header was pressed is the one the lane items of the menu act
        // on (none when the press was on a track header or a note lane).
        self.picked_note_lane = None;
        self.picked_lane = self.row_at(pos.y).and_then(|r| match r.kind {
            RowKind::Lane { track: t, lane } if t == track && lane > 0 => self.lane_id(t, lane),
            RowKind::Lane { track: t, lane: 0 } if t == track && self.is_automation_track(t) => {
                self.lane_id(t, 0)
            }
            _ => None,
        });
        // A press on one of several selected tracks keeps the selection, so the drag can take
        // them all; a release without a drag then picks the one.
        let selected = self.selected_tracks();
        let keep = self.og.group.is_none() && selected.len() > 1 && selected.contains(&device);
        if !keep {
            self.set_selected_track(Some(device.clone()));
        } else if button == PointerButton::Secondary {
            // The items of the menu that take one track act on the one clicked.
            self.make_primary_track(&device);
        }
        if button == PointerButton::Secondary {
            out.push(UiAction::ContextMenu {
                target: ContextTarget::TrackHeader,
                at: pos,
            });
        }
        // The first row of a track is its header: a drag from it moves the track.
        let on_header = self
            .row_at(pos.y)
            .is_some_and(|r| matches!(r.kind, RowKind::Lane { track: t, lane: 0 } if t == track));
        if button == PointerButton::Primary && on_header {
            let devices = if keep { selected } else { vec![device.clone()] };
            self.begin_track_move(device, devices, pos);
        }
    }

    /// The controls in the header of a track: audio tracks have an input selector and a
    /// monitor button where note tracks have the "add automation lane" button.
    fn header_buttons(&self, track: usize) -> &'static [TrackButton] {
        let t = &self.song.tracks[track];
        if t.is_audio() {
            &AUDIO_BUTTONS
        } else if t.is_automation_only() {
            &AUTOMATION_BUTTONS
        } else if t.controllers.is_empty() {
            &NOTE_BUTTONS
        } else {
            &NOTE_BUTTONS_CC
        }
    }

    /// Opens a menu, moved up when it would run below the view.
    fn open_menu(&mut self, mut menu: Menu) {
        menu.list.keep_above(self.bounds.y1, self.bounds.y0);
        self.menu = Some(menu);
    }

    /// The cached header state of an audio track.
    /// Tells which audio tracks have their tuner showing (the lamp of the header's TUNE button).
    pub fn set_tuner_tracks<'a>(&mut self, shown: impl IntoIterator<Item = &'a DeviceKey>) {
        let shown: BTreeSet<DeviceKey> = shown.into_iter().cloned().collect();
        if shown != self.tuner_tracks {
            self.tuner_tracks = shown;
            self.repaint = true;
        }
    }

    /// Whether the TUNE lamp of `device`'s header is lit.
    pub fn tuner_lamp(&self, device: &DeviceKey) -> bool {
        self.tuner_tracks.contains(device)
    }

    fn audio_header(&self, device: &DeviceKey) -> Option<&AudioHeader> {
        self.audio_headers.iter().find(|h| &h.device == device)
    }

    /// Whether track `track` is an automation track: automation lanes alone, its first lane in
    /// the header row (see [`atomik_model::song::Track::is_automation_only`]).
    fn is_automation_track(&self, track: usize) -> bool {
        self.song
            .tracks
            .get(track)
            .is_some_and(|t| t.is_automation_only())
    }

    /// Whether lane `lane` of track `track` is an automation lane.
    fn is_automation_lane(&self, track: usize, lane: usize) -> bool {
        self.song
            .tracks
            .get(track)
            .and_then(|t| t.lanes.get(lane))
            .is_some_and(|l| matches!(l.kind, LaneKind::Automation(_)))
    }

    /// The `(device, param)` of an automation lane.
    fn lane_id(&self, track: usize, lane: usize) -> Option<(DeviceKey, String)> {
        let t = self.song.tracks.get(track)?;
        match &t.lanes.get(lane)?.kind {
            LaneKind::Automation(p) => Some((t.device.clone(), p.clone())),
            LaneKind::Notes | LaneKind::Audio => None,
        }
    }

    fn lane_button(&mut self, track: usize, lane: usize, b: LaneButton, out: &mut Vec<UiAction>) {
        self.picked_note_lane = None;
        self.picked_lane = self.lane_id(track, lane);
        if b == LaneButton::Mute {
            self.lane_mute_button(track, lane, out);
            return;
        }
        if b == LaneButton::Solo {
            self.lane_solo_button(track, lane, out);
            return;
        }
        if b == LaneButton::Arm && self.is_stack_lane(track, lane) {
            // The record dot of a note lane header.
            if let Some(device) = self.song.tracks.get(track).map(|t| t.device.clone()) {
                self.toggle_lane_record(&device, lane);
            }
            return;
        }
        let Some((device, param)) = self.lane_id(track, lane) else {
            return;
        };
        match b {
            LaneButton::Delete => {
                out.push(song_cmd(SongCommand::RemoveAutomationLane {
                    device,
                    param,
                }));
            }
            LaneButton::Fold => {
                // The click acts on what is drawn: the followed lane is open whatever the
                // project says, and a click folds it (it stays folded until another parameter
                // is followed).
                let folded = !self.is_lane_folded(track, lane);
                if self.is_followed(track, lane) {
                    self.follow_folded = folded;
                    self.synced = false;
                    self.repaint = true;
                }
                if self.song.lane_folded(&device, &param) != folded {
                    out.push(song_cmd(SongCommand::SetLaneFolded {
                        device,
                        param,
                        folded,
                    }));
                }
            }
            LaneButton::Mute | LaneButton::Solo => {}
            LaneButton::Arm => out.push(UiAction::ToggleLaneArm { device, param }),
            LaneButton::Mode => {
                let mode = self.song.write_mode(&device, &param).next();
                out.push(song_cmd(SongCommand::SetLaneWriteMode {
                    device,
                    param,
                    mode,
                }));
            }
        }
    }

    fn track_button(
        &mut self,
        track: usize,
        b: TrackButton,
        doc: &RackDoc,
        registry: &Registry,
        out: &mut Vec<UiAction>,
    ) {
        let t = &self.song.tracks[track];
        let flags = |muted, solo, armed| {
            song_cmd(SongCommand::SetTrackFlags {
                device: t.device.clone(),
                muted,
                solo,
                armed,
            })
        };
        match b {
            TrackButton::Mute => out.push(flags(!t.muted, t.solo, t.armed)),
            TrackButton::Solo => out.push(flags(t.muted, !t.solo, t.armed)),
            TrackButton::Arm => out.push(flags(t.muted, t.solo, !t.armed)),
            TrackButton::Expand => {
                let d = t.device.clone();
                let expanded = self.collapsed.contains(&d);
                self.set_expanded(&d, expanded);
                self.sync(doc, registry);
            }
            TrackButton::AddLane => {
                let used: BTreeSet<&str> = t
                    .lanes
                    .iter()
                    .filter_map(|l| match &l.kind {
                        LaneKind::Automation(p) => Some(p.as_str()),
                        LaneKind::Notes | LaneKind::Audio => None,
                    })
                    .collect();
                // Every parameter the track can have a lane for; the ones it has are checked
                // and a click on one removes its lane.
                let items: Vec<(String, String)> = doc
                    .device(&t.device)
                    .and_then(|d| registry.get(&d.type_id))
                    .map(|f| {
                        f.descriptor
                            .params
                            .iter()
                            .filter(|p| !atomik_model::console::is_hidden_param(p.key))
                            .map(|p| (p.key.to_string(), p.name.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                if items.is_empty() {
                    return;
                }
                let checked = items
                    .iter()
                    .map(|(k, _)| used.contains(k.as_str()))
                    .collect();
                let Some(row) = self.row_of(track, 0) else {
                    return;
                };
                let br = self.track_button_rect(self.row_rect(row), track, TrackButton::AddLane);
                let mut menu = Menu::new(
                    t.device.clone(),
                    MenuKind::Param,
                    items,
                    Point::new(br.x0, br.y1 + 2.0),
                    0,
                );
                menu.checked = checked;
                self.open_menu(menu);
            }
            TrackButton::Input => {
                let device = t.device.clone();
                let (input, source) = self
                    .audio_header(&device)
                    .map_or((InputSel::Off, RecSource::Interface), |h| {
                        (h.input, h.source)
                    });
                // Recording a strip shows as the one checked row; else the cables' selection.
                let current = if source.is_strip() {
                    InputSel::Source(source)
                } else {
                    input
                };
                let mut options = audio::input_options(self.input_channels);
                let mut items: Vec<(String, String)> = options
                    .iter()
                    .map(|o| (audio::input_label(*o), audio::input_label(*o)))
                    .collect();
                for (s, label) in &self.rec_sources {
                    options.push(InputSel::Source(*s));
                    items.push((label.clone(), label.clone()));
                }
                let Some(row) = self.row_of(track, 0) else {
                    return;
                };
                let br = self.track_button_rect(self.row_rect(row), track, TrackButton::Input);
                let mut menu = Menu::new(
                    device,
                    MenuKind::Input(options.clone()),
                    items,
                    Point::new(br.x0, br.y1 + 2.0),
                    0,
                );
                menu.current = options.iter().position(|o| *o == current);
                self.open_menu(menu);
            }
            TrackButton::Controllers => {
                let device = t.device.clone();
                self.set_selected_track(Some(device.clone()));
                out.push(UiAction::OpenTrackControllers(device));
            }
            TrackButton::Keys => {
                // Standard mode follows the selection: the arrow only shows where the keyboard
                // plays. Separated mode lets a click choose; a second click hands it back.
                if self.keys_separated {
                    let device = t.device.clone();
                    let next = (self.keys_track.as_ref() != Some(&device)).then_some(device);
                    out.push(UiAction::SetMasterKeyboard(next));
                }
            }
            TrackButton::Tuner => {
                let device = t.device.clone();
                let on = !self.tuner_tracks.contains(&device);
                // The lamp follows at once; the app confirms it with the next [`Self::set_tuner_tracks`].
                if on {
                    self.tuner_tracks.insert(device.clone());
                } else {
                    self.tuner_tracks.remove(&device);
                }
                self.repaint = true;
                out.push(UiAction::SetTuner { device, on });
            }
            TrackButton::Monitor => {
                let device = t.device.clone();
                let mode = self
                    .audio_header(&device)
                    .map_or(MONITOR_AUTO, |h| h.monitor);
                out.push(UiAction::Command(Command::SetParam {
                    key: device,
                    param: "monitor".to_string(),
                    value: f32::from((mode + 1) % 3),
                    merge: None,
                }));
            }
        }
    }

    #[allow(clippy::too_many_arguments, reason = "hit fields are passed through")]
    fn clip_down(
        &mut self,
        track: usize,
        lane: usize,
        id: ClipId,
        part: ClipPart,
        pos: Point,
        button: PointerButton,
        modifiers: Modifiers,
        clicks: u8,
        out: &mut Vec<UiAction>,
    ) {
        let Some((_, _, clip)) = self.find_clip(id) else {
            return;
        };
        let clip = clip.clone();
        let primary = button == PointerButton::Primary;
        if part == ClipPart::Mute {
            // The button acts on its own clip only: no selection change, no drag, any tool.
            if primary {
                out.push(mute_cmd(vec![id], !clip.muted));
            }
            return;
        }
        self.pick_note_lane(track, lane);
        // A right click on a fade handle chooses the shape of that fade.
        if button == PointerButton::Secondary
            && matches!(part, ClipPart::FadeIn | ClipPart::FadeOut)
            && id != FROZEN_CLIP
            && let ClipContent::Audio(a) = &clip.content
        {
            self.selection.select_only(id);
            self.open_fade_menu(track, &clip, a, part == ClipPart::FadeOut, pos);
            return;
        }
        // The scale-selection role on a clip's end edge: the whole selection scales about its
        // start, the grabbed edge following the pointer; on a start edge about its latest end.
        if primary
            && matches!(part, ClipPart::Edge | ClipPart::EdgeStart)
            && id != FROZEN_CLIP
            && self.scale_role(modifiers)
        {
            if !self.selection.contains(&id) {
                self.selection.select_only(id);
            }
            self.point_sel = None;
            self.selected_track = None;
            self.begin_scale(clip, part == ClipPart::EdgeStart, pos);
            return;
        }
        // The stretch role on a clip's start or end edge: the clip's length changes by a ratio
        // and everything in it follows (the body keeps the alternate tool).
        if primary
            && matches!(part, ClipPart::Edge | ClipPart::EdgeStart)
            && id != FROZEN_CLIP
            && self.stretch_role(modifiers)
        {
            self.selection.click(id, modifiers.command(), false);
            if self.selection.contains(&id) {
                self.point_sel = None;
                self.selected_track = None;
                self.begin_stretch(clip, part == ClipPart::EdgeStart, pos);
            }
            return;
        }
        // The crossfade length handle works for a plain press with the select tool; with any
        // other tool or button the pointer is on the clip's body.
        let part = if part == ClipPart::CrossfadeLength {
            if primary
                && id != FROZEN_CLIP
                && self.vp.effective_tool(modifiers) == Tool::Select
                && self.crossfade_length_press(id, pos, modifiers)
            {
                return;
            }
            ClipPart::Body
        } else {
            part
        };
        // A plain press in the crossfade zone at the start of an audio clip drags the zone.
        if primary
            && part == ClipPart::Body
            && id != FROZEN_CLIP
            && self.vp.effective_tool(modifiers) == Tool::Select
            && self.crossfade_press(id, pos, modifiers)
        {
            return;
        }
        if primary {
            // A double-click on a clip opens its editor with the pencil too (the tour and the
            // manual ask for it); the other tools keep their own click.
            if clicks >= 2
                && self.vp.effective_tool(modifiers) == Tool::Pencil
                && id != FROZEN_CLIP
                && matches!(part, ClipPart::Body | ClipPart::Header)
            {
                match clip.content {
                    ClipContent::Notes(_) => {
                        self.selection.select_only(id);
                        out.push(UiAction::OpenPianoRoll(id));
                        return;
                    }
                    ClipContent::Audio(_) => {
                        self.selection.select_only(id);
                        out.push(UiAction::OpenAudioEditor(id));
                        return;
                    }
                    _ => {}
                }
            }
            match self.vp.effective_tool(modifiers) {
                Tool::Speaker => {
                    self.start_audition(&clip, pos, out);
                    return;
                }
                Tool::Razor => {
                    self.start_razor(track, lane, Some(id), pos, modifiers);
                    return;
                }
                // A click toggles the clip's mute, all the selected clips' when it is one of them.
                Tool::Mute => {
                    let ids = if self.selection.contains(&id) {
                        self.selection.items().iter().copied().collect()
                    } else {
                        vec![id]
                    };
                    out.push(mute_cmd(ids, !clip.muted));
                    return;
                }
                // The hand and the magnifier take the press before it gets here.
                Tool::Hand | Tool::Magnifier => return,
                Tool::Eraser => {
                    match (&part, &clip.content) {
                        (ClipPart::Point(i), ClipContent::Automation(points)) => {
                            out.push(content_cmd(id, seq_edit::remove_point(points, *i), None));
                        }
                        (ClipPart::GainPoint(i), ClipContent::Audio(a)) => {
                            out.push(
                                self.envelope_edit_cmd(&clip, a, |p| audio::envelope_remove(p, *i)),
                            );
                        }
                        _ => {
                            self.selection.clear();
                            out.push(song_cmd(SongCommand::RemoveClip { id }));
                        }
                    }
                    return;
                }
                // The pencil only draws: clips are not selected or moved; automation points
                // still draw and move.
                Tool::Pencil
                    if matches!(clip.content, ClipContent::Audio(_))
                        && matches!(part, ClipPart::Body | ClipPart::Header) =>
                {
                    // On an audio clip the pencil draws a gain envelope point.
                    self.pencil_envelope(&clip, pos, modifiers, out);
                    return;
                }
                Tool::Pencil
                    if !matches!(
                        part,
                        ClipPart::Point(_) | ClipPart::AutoBody | ClipPart::GainPoint(_)
                    ) =>
                {
                    return;
                }
                _ => {}
            }
        }
        if primary && !matches!(part, ClipPart::Point(_)) {
            self.point_sel = None;
            self.selected_track = None;
        }
        match part {
            // A pattern lane's clip has the pattern picker in place of the clip menu.
            ClipPart::Body | ClipPart::Header | ClipPart::AutoBody
                if button == PointerButton::Secondary && self.is_pattern_lane(track, lane) =>
            {
                if !self.selection.contains(&id) {
                    self.selection.select_only(id);
                }
                self.point_sel = None;
                self.selected_track = None;
                self.open_pattern_menu(track, lane, &clip, pos);
            }
            ClipPart::Body | ClipPart::Header | ClipPart::AutoBody | ClipPart::LoopHandle
                if button == PointerButton::Secondary =>
            {
                // A right click works on what it points at: a clip outside the selection
                // becomes the selection, one inside keeps it.
                if !self.selection.contains(&id) {
                    self.selection.select_only(id);
                }
                self.point_sel = None;
                self.selected_track = None;
                out.push(UiAction::ContextMenu {
                    target: ContextTarget::Clip,
                    at: pos,
                });
            }
            ClipPart::Point(i) => {
                let ClipContent::Automation(points) = &clip.content else {
                    return;
                };
                if !primary {
                    if button == PointerButton::Secondary {
                        out.push(content_cmd(id, seq_edit::remove_point(points, i), None));
                    }
                    return;
                }
                if modifiers.shift {
                    out.push(content_cmd(id, seq_edit::toggle_curve(points, i), None));
                    return;
                }
                self.selected_track = None;
                if modifiers.command() {
                    // Ctrl-click adds a point to the selection, or takes it out again.
                    let mut set = match &self.point_sel {
                        Some((c, s)) if *c == id => s.clone(),
                        _ => BTreeSet::new(),
                    };
                    if !set.remove(&i) {
                        set.insert(i);
                    }
                    self.selection.select_only(id);
                    self.point_sel = (!set.is_empty()).then_some((id, set));
                    return;
                }
                self.selection.select_only(id);
                let keep = matches!(&self.point_sel, Some((c, s)) if *c == id && s.contains(&i));
                if !keep {
                    self.point_sel = Some((id, BTreeSet::from([i])));
                }
                let merge = self.merge_id();
                self.start_point_drag(track, lane, &clip, points.clone(), i, pos, merge, false);
            }
            ClipPart::GainPoint(i) => {
                let ClipContent::Audio(a) = &clip.content else {
                    return;
                };
                if !primary {
                    if button == PointerButton::Secondary {
                        out.push(
                            self.envelope_edit_cmd(&clip, a, |p| audio::envelope_remove(p, i)),
                        );
                    }
                    return;
                }
                self.selection.select_only(id);
                self.selected_track = None;
                // Shift or Ctrl (Cmd) adds the point to the selection or takes it out again;
                // a plain press on a point of the selection drags them all, on any other point
                // selects it alone.
                if modifiers.shift || modifiers.command() {
                    self.toggle_envelope_point(id, i);
                    return;
                }
                if !self.envelope_point_selected(id, i) {
                    self.au.env_sel = Some((id, BTreeSet::from([i])));
                }
                self.start_envelope_drag(&clip, a, a.envelope.clone(), i, pos, out);
            }
            ClipPart::AutoBody if primary => {
                let ClipContent::Automation(points) = &clip.content else {
                    return;
                };
                // The fine-adjust role held on a segment bends it instead of adding a point.
                if self
                    .vp
                    .roles()
                    .is_active(Role::FineAdjust, modifiers, GestureClass::DragControl)
                    && self.start_bend_drag(track, lane, &clip, points, pos)
                {
                    return;
                }
                self.selection.select_only(id);
                let step = self.step(modifiers);
                let raw = self.axis.x_to_tick(pos.x);
                let w = seq_edit::content_windows(&clip)
                    .into_iter()
                    .find(|w| (w.song_start..w.song_end).contains(&raw));
                let Some(w) = w else { return };
                let shift = w.song_start - w.content_start;
                let row = self.row_of(track, lane).map(|r| self.row_rect(r));
                let Some(row) = row else { return };
                let (top, bottom) = value_range(self.clip_rect_in(row, &clip));
                let param = self.param_of(track, lane);
                let tick = (snap_round(raw, step) - shift).max(0);
                let value = seq_edit::value_from_y(&param, pos.y, top, bottom - top);
                let (list, index) = seq_edit::insert_point(
                    points,
                    AutomationPoint {
                        tick,
                        value,
                        curve: seq_edit::new_point_curve(&param),
                    },
                );
                let merge = self.merge_id();
                out.push(content_cmd(id, list.clone(), Some(merge)));
                if self.vp.effective_tool(modifiers) == Tool::Pencil {
                    // The pencil draws a series: the point just placed is where it begins.
                    self.drag = Drag::Series(Box::new(draw_series::SeriesDrag {
                        id,
                        merge,
                        base: points.clone(),
                        path: vec![(tick, value)],
                        shift,
                        top,
                        height: bottom - top,
                        param,
                        window: (
                            w.content_start,
                            w.content_start + (w.song_end - w.song_start) - 1,
                        ),
                        tolerance: self.thinning * (param.max - param.min),
                        last: list,
                    }));
                    return;
                }
                self.start_point_drag(track, lane, &clip, list, index, pos, merge, true);
                if let Drag::Point { original, .. } = &mut self.drag {
                    original.clone_from(points);
                }
            }
            ClipPart::EdgeStart if primary && !clip.content.is_audio() => {
                self.selection.click(id, modifiers.command(), false);
                if !self.selection.contains(&id) {
                    return;
                }
                let mut originals = vec![clip];
                originals.extend(
                    self.song_clips()
                        .filter(|c| c.id != id && self.selection.contains(&c.id))
                        .filter(|c| !c.content.is_audio())
                        .cloned(),
                );
                let merge = self.merge_id();
                self.drag = Drag::Trim {
                    start: pos,
                    originals,
                    merge,
                    moved: false,
                    emitted: false,
                    applied: 0,
                };
            }
            ClipPart::FadeIn | ClipPart::FadeOut | ClipPart::Gain | ClipPart::EdgeStart
                if primary =>
            {
                let ClipContent::Audio(content) = &clip.content else {
                    return;
                };
                if part == ClipPart::EdgeStart {
                    self.selection.click(id, modifiers.command(), false);
                    if !self.selection.contains(&id) {
                        return;
                    }
                } else {
                    self.selection.select_only(id);
                }
                let Some(row) = self.row_of(track, lane).map(|r| self.row_rect(r)) else {
                    return;
                };
                let (top, bottom) = value_range(self.clip_rect_in(row, &clip));
                let grab = match part {
                    ClipPart::FadeIn => AudioGrab::FadeIn,
                    ClipPart::FadeOut => AudioGrab::FadeOut,
                    ClipPart::Gain => AudioGrab::Gain(top, bottom - top),
                    _ => AudioGrab::TrimStart,
                };
                let merge = self.merge_id();
                let last = (clip.start, clip.length, content.clone());
                let others = if grab == AudioGrab::TrimStart {
                    self.song_clips()
                        .filter(|c| c.id != id && self.selection.contains(&c.id))
                        .filter_map(|c| {
                            let ClipContent::Audio(a) = &c.content else {
                                return None;
                            };
                            Some(AudioOther {
                                clip: c.clone(),
                                content: a.clone(),
                                rate: self.asset_rate(&a.asset),
                                asset_frames: self
                                    .assets
                                    .get(&a.asset)
                                    .map_or(u64::MAX >> 2, |m| m.frames),
                                last: (c.start, c.length, a.clone()),
                            })
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                self.drag = Drag::Audio {
                    start: pos,
                    rate: self.asset_rate(&content.asset),
                    asset_frames: self
                        .assets
                        .get(&content.asset)
                        .map_or(u64::MAX >> 2, |m| m.frames),
                    content: content.clone(),
                    clip,
                    grab,
                    merge,
                    moved: false,
                    emitted: false,
                    last,
                    others,
                };
            }
            ClipPart::Edge if primary => {
                self.selection.click(id, modifiers.command(), false);
                if !self.selection.contains(&id) {
                    return;
                }
                // The loop-extend gesture on an audio clip repeats what it plays, like the loop
                // handle (a reversed clip cannot loop, so it keeps the plain resize).
                if modifiers.shift
                    && id != FROZEN_CLIP
                    && matches!(&clip.content, ClipContent::Audio(a) if !a.reverse)
                {
                    self.begin_loop_drag(clip, pos);
                    return;
                }
                let merge = self.merge_id();
                let loop_mode = modifiers.shift && !matches!(clip.content, ClipContent::Audio(_));
                // The other selected clips follow the grabbed one (not while the loop length moves).
                let others: Vec<Clip> = if loop_mode {
                    Vec::new()
                } else {
                    self.song_clips()
                        .filter(|c| c.id != id && self.selection.contains(&c.id))
                        .cloned()
                        .collect()
                };
                self.drag = Drag::Resize {
                    start: pos,
                    others,
                    last: (clip.length, clip.loop_length),
                    clip,
                    merge,
                    moved: false,
                    emitted: false,
                    loop_mode,
                    looping: false,
                    repeat: None,
                };
            }
            ClipPart::LoopHandle if primary => {
                self.selection.click(id, modifiers.command(), false);
                if self.selection.contains(&id) {
                    self.begin_loop_drag(clip, pos);
                }
            }
            ClipPart::Body | ClipPart::Header if primary => {
                // A double-click on the label types the clip's name.
                if clicks >= 2 && part == ClipPart::Header && id != FROZEN_CLIP {
                    self.selection.select_only(id);
                    self.begin_clip_rename(id);
                    return;
                }
                if clicks >= 2 && matches!(clip.content, ClipContent::Notes(_)) {
                    self.selection.select_only(id);
                    out.push(UiAction::OpenPianoRoll(id));
                    return;
                }
                if clicks >= 2 && matches!(clip.content, ClipContent::Audio(_)) {
                    self.selection.select_only(id);
                    out.push(UiAction::OpenAudioEditor(id));
                    return;
                }
                let was_selected = self.selection.contains(&id);
                // The copy-drag role adds the clip to the selection, and a drag from it copies
                // the selection; a click without a drag takes a selected clip out again (on the
                // release). A modifier set that is another role (disable snap) is no copy.
                let copy =
                    self.vp
                        .roles()
                        .is_active(Role::CopyDrag, modifiers, GestureClass::DragItem);
                if copy {
                    self.selection.add(id);
                } else {
                    self.selection
                        .click(id, modifiers.command(), modifiers.shift);
                }
                if !self.selection.contains(&id) {
                    return;
                }
                let reselect = (was_selected
                    && !modifiers.command()
                    && !modifiers.shift
                    && self.selection.len() > 1)
                    .then_some(id);
                let toggle_off = (copy && was_selected).then_some(id);
                let originals: Vec<Clip> = self
                    .song_clips()
                    .filter(|c| self.selection.contains(&c.id))
                    .cloned()
                    .collect();
                let merge = self.merge_id();
                self.drag = Drag::Move {
                    start: pos,
                    grabbed_start: clip.start,
                    originals,
                    merge,
                    moved: false,
                    emitted: false,
                    last_dt: 0,
                    reselect,
                    toggle_off,
                    copy,
                    grab: (track, lane),
                    over: Some((track, lane)),
                    horizontal: false,
                };
            }
            _ => {}
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "drag state is built in one place"
    )]
    fn start_point_drag(
        &mut self,
        track: usize,
        lane: usize,
        clip: &Clip,
        points: Vec<AutomationPoint>,
        index: usize,
        pos: Point,
        merge: u64,
        emitted: bool,
    ) {
        let raw = self.axis.x_to_tick(pos.x);
        let windows = seq_edit::content_windows(clip);
        let w = windows
            .iter()
            .find(|w| (w.song_start..w.song_end).contains(&raw))
            .or(windows.first())
            .copied();
        let Some(w) = w else { return };
        let Some(row) = self.row_of(track, lane).map(|r| self.row_rect(r)) else {
            return;
        };
        let (top, bottom) = value_range(self.clip_rect_in(row, clip));
        self.drag = Drag::Point {
            start: pos,
            id: clip.id,
            merge,
            shift: w.song_start - w.content_start,
            top,
            height: bottom - top,
            param: self.param_of(track, lane),
            original: points.clone(),
            last: points.clone(),
            points,
            index,
            moved: false,
            emitted,
        };
    }

    /// Starts bending the segment of `points` under the pointer (the fine-adjust role held on an
    /// automation clip). `false` when the pointer is not over a segment, or the lane is discrete.
    fn start_bend_drag(
        &mut self,
        track: usize,
        lane: usize,
        clip: &Clip,
        points: &[AutomationPoint],
        pos: Point,
    ) -> bool {
        let raw = self.axis.x_to_tick(pos.x);
        let Some(w) = seq_edit::content_windows(clip)
            .into_iter()
            .find(|w| (w.song_start..w.song_end).contains(&raw))
        else {
            return false;
        };
        let content = raw - (w.song_start - w.content_start);
        let Some(index) = seq_edit::segment_at(points, content) else {
            return false;
        };
        let Some(row) = self.row_of(track, lane).map(|r| self.row_rect(r)) else {
            return false;
        };
        let param = self.param_of(track, lane);
        if seq_edit::is_discrete(&param) {
            return false;
        }
        let (top, bottom) = value_range(self.clip_rect_in(row, clip));
        let merge = self.merge_id();
        self.selection.select_only(clip.id);
        self.drag = Drag::Bend {
            start: pos,
            id: clip.id,
            merge,
            top,
            height: bottom - top,
            param,
            original: points.to_vec(),
            index,
            moved: false,
            emitted: false,
            last: points.to_vec(),
        };
        true
    }

    /// Moves the selected clips one snap step (a beat, a tick) earlier or later as one undo step:
    /// a batch of geometry commands, the whole group stopping at tick 0.
    fn nudge_clips(&self, id: &str) -> CommandOutcome {
        let clips = self.selected_in_order();
        let Some(first) = clips.iter().map(|c| c.start).min() else {
            return CommandOutcome::Declined;
        };
        let amount = if id.ends_with("_tick") {
            1
        } else if id.ends_with("_beat") {
            self.bars.beat_ticks_at(first)
        } else {
            self.step(Modifiers::NONE)
                .step_at(first)
                .unwrap_or_else(|| self.bars.beat_ticks_at(first))
        };
        let sign = if id.starts_with("sequencer.nudge_left") {
            -1
        } else {
            1
        };
        let dt = (sign * amount).max(-first);
        if dt == 0 {
            return CommandOutcome::Handled(Vec::new());
        }
        let moves = clips
            .iter()
            .map(|c| {
                Command::Song(SongCommand::SetClipGeometry {
                    id: c.id,
                    start: c.start + dt,
                    length: c.length,
                    offset: c.offset,
                    loop_length: c.loop_length,
                    muted: c.muted,
                    merge: None,
                })
            })
            .collect();
        CommandOutcome::Handled(vec![UiAction::Command(Command::Batch(moves))])
    }

    /// The length of a clip created at `start` by a click: one snap step (a bar with snap off).
    fn new_clip_length(&self, start: i64, modifiers: Modifiers) -> i64 {
        self.step(modifiers)
            .step_at(start)
            .unwrap_or_else(|| self.bars.bar_ticks_at(start))
            .max(1)
    }

    /// The command for a double-click on empty automation lane: a clip over the bar holding `t0` with
    /// one point at the click (the tick snapped to the grid, the value from the pointer's
    /// height), as a single undo step. `None` when the lane is not shown.
    fn new_automation_point(
        &self,
        device: &DeviceKey,
        lane: usize,
        t0: i64,
        at: Point,
        modifiers: Modifiers,
    ) -> Option<UiAction> {
        let track = self.song.tracks.iter().position(|t| &t.device == device)?;
        let row = self.row_rect(self.row_of(track, lane)?);
        let bar = self.bars.bar_of(t0.max(0));
        let start = self.bars.bar_start(bar).max(0);
        let length = (self.bars.next_bar_line(start) - start).max(1);
        let UiAction::Command(Command::Song(SongCommand::AddClip { mut clip, .. })) =
            new_clip_cmd(device.clone(), lane, true, start, length)
        else {
            return None;
        };
        let (top, bottom) = value_range(self.clip_rect_in(row, &clip));
        let param = self.param_of(track, lane);
        let tick = (snap_round(t0, self.step(modifiers)) - start).clamp(0, length - 1);
        clip.content = ClipContent::Automation(vec![AutomationPoint {
            tick,
            value: seq_edit::value_from_y(&param, at.y, top, bottom - top),
            curve: seq_edit::new_point_curve(&param),
        }]);
        Some(song_cmd(SongCommand::AddClip {
            device: device.clone(),
            lane,
            clip,
        }))
    }

    /// Starts the speaker on an audio clip: from the frame the clip plays at the pressed tick
    /// to the end of what it plays, as it is in its file, until the button is released.
    fn start_audition(&mut self, clip: &Clip, pos: Point, out: &mut Vec<UiAction>) {
        let ClipContent::Audio(a) = &clip.content else {
            return;
        };
        let Some(meta) = self.assets.get(&a.asset) else {
            return;
        };
        let at = self.axis.x_to_tick(pos.x);
        let span = atomik_model::audition_span(
            &self.song,
            meta.sample_rate,
            clip.start,
            a,
            clip.length,
            at,
            meta.frames,
        );
        if let Some(span) = span {
            out.push(UiAction::AuditionSpan {
                clip: clip.id,
                asset: a.asset.clone(),
                start_frame: span.start_frame,
                end_frame: span.end_frame,
                reverse: span.reverse,
                gain_db: a.gain_db,
            });
            self.drag = Drag::Audition;
        }
    }

    /// Starts the razor on lane `lane` of track `track`: a click splits `clip`, a drag cuts the
    /// range out.
    fn start_razor(
        &mut self,
        track: usize,
        lane: usize,
        clip: Option<ClipId>,
        pos: Point,
        modifiers: Modifiers,
    ) {
        let t = snap_round(self.axis.x_to_tick(pos.x), self.step(modifiers));
        self.drag = Drag::Razor {
            start: pos,
            track,
            lane,
            clip,
            t0: t,
            t1: t,
            moved: false,
            copy: false,
        };
    }

    fn song_clips(&self) -> impl Iterator<Item = &Clip> {
        self.song
            .tracks
            .iter()
            .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter()))
    }

    fn pointer_move(&mut self, pos: Point, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        if matches!(self.drag, Drag::None) {
            let h = self.hit(pos);
            if let Some(m) = &mut self.menu {
                let row = m.row_at(pos);
                if row != m.list.hover {
                    m.list.hover = row;
                    self.repaint = true;
                }
            }
            if self.hover.as_ref() != Some(&h) {
                self.hover = Some(h);
                self.repaint = true;
            }
            return;
        }
        if let Drag::Pan { last } = &mut self.drag {
            let d = *last - pos;
            *last = pos;
            self.axis.scroll_px(d.x);
            self.scroll_y += d.y;
            self.clamp_scroll();
            self.vp.manual_scroll();
            self.repaint = true;
            return;
        }
        if let Drag::Snap { steps } = &mut self.drag {
            let n = steps.update(pos.y, PX_PER_STEP);
            if n != 0 {
                self.snap = self.snap.offset(n);
            }
            self.repaint = true;
            return;
        }
        if let Drag::HScroll { grab } = self.drag {
            self.hscroll_to(pos.x - grab);
            self.vp.manual_scroll();
            self.repaint = true;
            return;
        }
        if self.nav_move(pos) {
            self.repaint = true;
            return;
        }
        if matches!(self.drag, Drag::TempoPoint { .. } | Drag::Meter { .. }) {
            self.tempo_drag_move(pos, modifiers, out);
            return;
        }
        if matches!(self.drag, Drag::Height) {
            self.height_move(pos, modifiers.alt, out);
            return;
        }
        if matches!(self.drag, Drag::Video) {
            self.video_move(pos, modifiers, out);
            return;
        }
        if matches!(self.drag, Drag::Harmony) {
            self.harmony_move(pos, modifiers, out);
            return;
        }
        if matches!(self.drag, Drag::LaneMove) {
            self.lane_move_move(pos, modifiers);
            return;
        }
        if matches!(self.drag, Drag::TrackMove) {
            self.track_move_move(pos, modifiers);
            return;
        }
        if matches!(self.drag, Drag::HeaderBand) {
            self.header_band_move(pos);
            return;
        }
        if matches!(self.drag, Drag::Mark) {
            let actions = self.marker_drag_move(pos, modifiers);
            out.extend(actions);
            return;
        }
        if matches!(
            self.drag,
            Drag::Playhead { .. } | Drag::LoopEdge { .. } | Drag::End { .. }
        ) {
            self.locator_move(pos, modifiers, out);
            return;
        }
        // The Select tool's plain press on an empty lane is a click until the pointer travels;
        // then it is the rubber band (only the pencil draws a clip by dragging).
        if let Drag::Draw {
            start,
            pencil: false,
            ..
        } = self.drag
            && pos.distance(start) > DRAG_THRESHOLD
        {
            self.start_marquee(start, false);
        }
        if matches!(self.drag, Drag::Marquee { .. }) {
            self.marquee_move(pos);
            return;
        }
        if let Drag::Zoom {
            start, end, moved, ..
        } = &mut self.drag
        {
            *moved |= pos.distance(*start) > DRAG_THRESHOLD;
            *end = pos;
            self.repaint = true;
            return;
        }
        if matches!(self.drag, Drag::Static(_)) {
            self.static_move(pos, out);
            return;
        }
        if matches!(self.drag, Drag::FolderFader(_)) {
            self.folder_fader_move(pos, out);
            return;
        }
        if matches!(self.drag, Drag::Range(_)) {
            self.range_move(pos, modifiers);
            return;
        }
        if matches!(self.drag, Drag::Comp { .. }) {
            self.comp_move(pos, modifiers);
            return;
        }
        if matches!(self.drag, Drag::Stretch { .. }) {
            self.stretch_move(pos, modifiers, out);
            return;
        }
        if matches!(self.drag, Drag::Crossfade { .. }) {
            self.crossfade_move(pos, modifiers, out);
            return;
        }
        let step = self.step(modifiers);
        let min = seq_edit::min_length(&step, MIN_TICKS);
        let axis = self.axis;
        let over_row = self.row_at(pos.y).and_then(|r| match r.kind {
            RowKind::Lane { track, lane } => Some((track, lane)),
            _ => None,
        });
        let snap_mode = self.vp.snap_mode();
        let roles = self.vp.roles();
        let copy_role = roles.is_active(Role::CopyDrag, modifiers, GestureClass::DragItem);
        let constrain = roles.is_active(Role::Constrain, modifiers, GestureClass::DragItem);
        let flat = roles.is_active(Role::FlatRange, modifiers, GestureClass::DragItem);
        let (tempo, assets) = (&self.tempo, &self.assets);
        // The selected envelope points go with a dragged one.
        let env_sel: BTreeSet<usize> = self
            .au
            .env_sel
            .as_ref()
            .map(|(_, s)| s.clone())
            .unwrap_or_default();
        match &mut self.drag {
            Drag::None
            | Drag::Marquee { .. }
            | Drag::Zoom { .. }
            | Drag::Pan { .. }
            | Drag::HScroll { .. }
            | Drag::VScroll(_)
            | Drag::Overview { .. }
            | Drag::Snap { .. }
            | Drag::TempoPoint { .. }
            | Drag::Height
            | Drag::Video
            | Drag::Harmony
            | Drag::TrackMove
            | Drag::HeaderBand
            | Drag::LaneMove
            | Drag::Meter { .. }
            | Drag::Audition
            | Drag::Comp { .. }
            | Drag::Stretch { .. }
            | Drag::Crossfade { .. }
            | Drag::Static(_)
            | Drag::FolderFader(_)
            | Drag::Range(_)
            | Drag::Playhead { .. }
            | Drag::LoopEdge { .. }
            | Drag::End { .. }
            | Drag::Mark => {}
            Drag::Move {
                start,
                grabbed_start,
                originals,
                merge,
                moved,
                emitted,
                last_dt,
                copy,
                over,
                horizontal,
                ..
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                if !*moved {
                    return;
                }
                if !*horizontal {
                    *over = over_row;
                }
                let delta = axis.dx_to_ticks(pos.x - start.x);
                let new = seq_edit::drag_start_by(snap_mode, *grabbed_start, delta, step);
                let min_start = originals.iter().map(|c| c.start).min().unwrap_or(0);
                // The constrain role keeps the start: the drag only changes lanes.
                let dt = if constrain {
                    0
                } else {
                    (new - *grabbed_start).max(-min_start)
                };
                if *copy {
                    // The copies land on the release; the clips stay where they are.
                    *last_dt = dt;
                } else if dt != *last_dt {
                    for c in originals.iter() {
                        out.push(geometry_cmd(
                            c,
                            c.start + dt,
                            c.length,
                            c.loop_length,
                            *merge,
                        ));
                    }
                    *last_dt = dt;
                    *emitted = true;
                }
                self.repaint = true;
            }
            Drag::Resize {
                start,
                clip,
                others,
                merge,
                moved,
                emitted,
                loop_mode,
                looping,
                repeat,
                last,
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                if !*moved {
                    return;
                }
                let delta = axis.dx_to_ticks(pos.x - start.x);
                if let Some(r) = repeat {
                    if let Some(cmd) = r.update(clip.end() + delta, &step, *merge) {
                        out.push(cmd);
                        *emitted = true;
                    }
                    self.repaint = true;
                    return;
                }
                if *looping {
                    let wanted = loops::loop_drag_wanted(clip, delta, step, min);
                    if wanted != *last {
                        out.push(loops::loop_geometry_cmd(clip, wanted.0, wanted.1, *merge));
                        *last = wanted;
                        *emitted = true;
                    }
                    self.repaint = true;
                    return;
                }
                let wanted = if *loop_mode {
                    let orig = clip.loop_length.unwrap_or(clip.length);
                    let l = seq_edit::drag_length(clip.start, clip.start + orig, delta, step, min);
                    (clip.length, Some(l))
                } else {
                    let l = seq_edit::drag_length(
                        clip.start,
                        clip.start + clip.length,
                        delta,
                        step,
                        min,
                    );
                    (l, clip.loop_length)
                };
                let (new, cmd) = resize_cmd(clip, wanted, min, tempo, assets, *merge);
                if new != *last {
                    out.push(cmd);
                    // Every other selected clip changes by what the grabbed one did.
                    let dl = new.0 - clip.length;
                    for o in others.iter() {
                        let (_, cmd) = resize_cmd(
                            o,
                            ((o.length + dl).max(min), o.loop_length),
                            min,
                            tempo,
                            assets,
                            *merge,
                        );
                        out.push(cmd);
                    }
                    *last = new;
                    *emitted = true;
                }
                self.repaint = true;
            }
            Drag::Trim {
                start,
                originals,
                merge,
                moved,
                emitted,
                applied,
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                if !*moved {
                    return;
                }
                let grabbed = originals[0].start;
                // The deltas are relative to the document, so an undo (or any other edit) in the
                // middle of the drag must not leave `applied` describing a trim that is gone.
                if let Some((_, _, now)) = self.song.clip(originals[0].id) {
                    *applied = now.start - grabbed;
                }
                let delta = axis.dx_to_ticks(pos.x - start.x);
                let wanted = seq_edit::drag_start_by(snap_mode, grabbed, delta, step) - grabbed;
                // Every start stays at tick 0 or later and every clip at least `min` long.
                let lowest = originals.iter().map(|c| c.start).min().unwrap_or(0);
                let shortest = originals.iter().map(|c| c.length).min().unwrap_or(min);
                let d = wanted.clamp(-lowest, (shortest - min).max(0));
                if d != *applied {
                    out.push(workflow_cmd(WorkflowCommand::TrimClips {
                        ids: originals.iter().map(|c| c.id).collect(),
                        start_delta: d - *applied,
                        merge: Some(*merge),
                    }));
                    *applied = d;
                    *emitted = true;
                }
                self.repaint = true;
            }
            Drag::Razor {
                start,
                t0,
                t1,
                moved,
                copy,
                ..
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                *t1 = snap_round(axis.x_to_tick(pos.x), step);
                *copy = copy_role;
                self.repaint = true;
                let _ = t0;
            }
            Drag::Audio {
                start,
                clip,
                content,
                grab,
                rate,
                asset_frames,
                merge,
                moved,
                emitted,
                last,
                others,
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                if !*moved {
                    return;
                }
                let frames = clip_frames(tempo, clip.start, clip.length, *rate);
                let at = |x: f64| {
                    tempo.frame_at_tick(axis.scroll + (x - axis.x0) / axis.px_per_tick, *rate)
                };
                let delta = (at(pos.x) - at(start.x)).round() as i64;
                let mut new = (clip.start, clip.length, content.clone());
                match grab {
                    AudioGrab::FadeIn => {
                        new.2.fade_in =
                            audio::drag_fade_in(content.fade_in, delta, frames, content.fade_out);
                    }
                    AudioGrab::FadeOut => {
                        new.2.fade_out =
                            audio::drag_fade_out(content.fade_out, delta, frames, content.fade_in);
                    }
                    AudioGrab::Gain(_, height) => {
                        new.2.gain_db = audio::gain_drag(
                            content.gain_db,
                            pos.y - start.y,
                            *height,
                            modifiers.shift,
                        );
                    }
                    AudioGrab::EnvPoint(index, top, height) => {
                        let start_frame = tempo.frame_at_tick(clip.start as f64, *rate);
                        // With a grid the point lands on its lines (a time, like the clip).
                        let frame = if step.unit().is_some() {
                            let tick = snap_round(axis.x_to_tick(pos.x), step);
                            tempo.frame_at_tick(tick as f64, *rate) - start_frame
                        } else {
                            at(pos.x) - start_frame
                        }
                        .round() as i64;
                        let db = audio::y_to_gain(pos.y, *top, *top + *height);
                        // A point cannot leave the clip: past its end the drag stays where it was.
                        let span = clip.loop_length.map_or(clip.length, |l| l.min(clip.length));
                        let end = tempo.frame_at_tick((clip.start + span) as f64, *rate);
                        let limit = (end - start_frame).round().max(0.0) as u64;
                        if let Some(p) = content.envelope.get(*index).copied()
                            && env_sel.len() > 1
                            && env_sel.contains(index)
                        {
                            // The selected points move together by what the grabbed one did.
                            new.2.envelope = audio::envelope_move_many(
                                &content.envelope,
                                &env_sel,
                                frame - p.frame as i64,
                                db - p.gain_db,
                                limit,
                            );
                        } else {
                            let moved = audio::envelope_move(&last.2.envelope, *index, frame, db);
                            if moved.iter().all(|p| p.frame <= limit) {
                                new.2.envelope = moved;
                            }
                        }
                    }
                    AudioGrab::TrimStart => {
                        let wanted =
                            snap_round(clip.start + axis.dx_to_ticks(pos.x - start.x), step);
                        new = trim_start_audio(
                            tempo,
                            *rate,
                            *asset_frames,
                            (clip.start, clip.length, content),
                            wanted,
                            min,
                        );
                    }
                }
                // The other selected audio clips trim by the distance the grabbed one did.
                let dt = new.0 - clip.start;
                let mut followed = false;
                for o in others.iter_mut() {
                    let moved = trim_start_audio(
                        tempo,
                        o.rate,
                        o.asset_frames,
                        (o.clip.start, o.clip.length, &o.content),
                        o.clip.start + dt,
                        min,
                    );
                    if moved != o.last {
                        out.push(audio_clip_cmd(
                            &o.clip,
                            moved.0,
                            moved.1,
                            moved.2.clone(),
                            *merge,
                        ));
                        o.last = moved;
                        followed = true;
                    }
                }
                if followed {
                    *emitted = true;
                }
                if new != *last {
                    out.push(audio_clip_cmd(clip, new.0, new.1, new.2.clone(), *merge));
                    *last = new;
                    *emitted = true;
                }
                self.repaint = true;
            }
            Drag::Draw {
                start,
                t1,
                moved,
                modifiers: m,
                ..
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                *t1 = axis.x_to_tick(pos.x);
                *m = modifiers;
                self.repaint = true;
            }
            Drag::Series(s) => {
                let tick = snap_round(axis.x_to_tick(pos.x), &step) - s.shift;
                let value = seq_edit::value_from_y(&s.param, pos.y, s.top, s.height);
                let mode = if flat {
                    draw_series::SeriesMode::Flat
                } else if constrain {
                    draw_series::SeriesMode::Line
                } else {
                    draw_series::SeriesMode::Freehand
                };
                if let Some(points) = s.sample(tick, value, mode, &step) {
                    out.push(content_cmd(s.id, points, Some(s.merge)));
                }
                self.repaint = true;
            }
            Drag::Bend {
                start,
                id,
                merge,
                top,
                height,
                param,
                original,
                index,
                moved,
                emitted,
                last,
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                if !*moved {
                    return;
                }
                let target = seq_edit::value_from_y(param, pos.y, *top, *height);
                let new = seq_edit::bend_to(original, *index, target, param);
                if new != *last {
                    out.push(content_cmd(*id, new.clone(), Some(*merge)));
                    *last = new;
                    *emitted = true;
                }
                self.repaint = true;
            }
            Drag::Point {
                start,
                id,
                merge,
                shift,
                top,
                height,
                param,
                points,
                index,
                moved,
                emitted,
                last,
                ..
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                if !*moved {
                    return;
                }
                let tick = snap_round(axis.x_to_tick(pos.x), step) - *shift;
                let value = seq_edit::value_from_y(param, pos.y, *top, *height);
                let new = seq_edit::move_point(points, *index, tick, value);
                if new != *last {
                    out.push(content_cmd(*id, new.clone(), Some(*merge)));
                    *last = new;
                    *emitted = true;
                }
                self.repaint = true;
            }
        }
    }

    /// The pointer moved while the playhead or a loop locator is dragged.
    fn locator_move(&mut self, pos: Point, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        let grid = self.step(modifiers);
        let min = seq_edit::min_length(&grid, MIN_TICKS);
        let raw = self.axis.x_to_tick(pos.x);
        match &mut self.drag {
            Drag::Playhead { grab, last } => {
                let t = snap_round(raw - *grab, grid).max(0);
                if t != *last {
                    *last = t;
                    out.push(UiAction::Transport(TransportAction::Locate(t)));
                }
            }
            Drag::LoopEdge {
                start,
                right,
                original,
                range,
                moved,
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                if *moved {
                    *range = locator_range(*original, *right, snap_round(raw, grid).max(0), min);
                }
            }
            Drag::End {
                start, end, moved, ..
            } => {
                *moved |= pos.distance(*start) > DRAG_THRESHOLD;
                if *moved {
                    // Never at or before the start of the song: at least one snap step.
                    *end = snap_round(raw, grid).max(min);
                }
            }
            _ => {}
        }
        self.repaint = true;
    }

    /// The mouse cursor to show: the horizontal arrows over (and while dragging) the playhead,
    /// a loop locator, a marker line, or a clip's edge (with Select, which resizes there); over
    /// the lanes and clips the active tool's own cursor (pen, eraser, blade).
    pub fn cursor(&self) -> CursorHint {
        if let Some(hint) = self.divider_cursor() {
            return hint;
        }
        let tool = self.vp.shown_tool();
        match &self.drag {
            Drag::Playhead { .. }
            | Drag::LoopEdge { .. }
            | Drag::End { .. }
            | Drag::Resize { .. }
            | Drag::Crossfade { .. }
            | Drag::Trim { .. } => CursorHint::ResizeHorizontal,
            Drag::Video => match self.video_drag_part() {
                Some(video_row::VideoPart::Body) => CursorHint::Dragging,
                _ => CursorHint::ResizeHorizontal,
            },
            Drag::Stretch { .. } => CursorHint::Stretch,
            Drag::Static(_) | Drag::FolderFader(_) => CursorHint::Move,
            Drag::Range(_) => CursorHint::Crosshair,
            Drag::Razor { .. } => CursorHint::Razor,
            Drag::Audition => CursorHint::Speaker,
            Drag::Pan { .. } => CursorHint::Grabbing,
            Drag::Overview {
                grab: crate::overview::OverviewGrab::Move { .. },
                ..
            } => CursorHint::Grabbing,
            Drag::Overview { .. } => CursorHint::ResizeHorizontal,
            // Clips, tracks and note lanes carried to another place: the closed hand, or the
            // copy cursor while the drop leaves the originals where they are.
            Drag::TrackMove | Drag::LaneMove => CursorHint::Dragging,
            Drag::Move {
                moved: true,
                copy: true,
                ..
            } => CursorHint::Copy,
            Drag::Move { moved: true, .. } => CursorHint::Dragging,
            Drag::Zoom { .. } => CursorHint::Magnifier,
            Drag::Marquee { erase: true, .. } => CursorHint::Eraser,
            Drag::Audio {
                grab: AudioGrab::TrimStart,
                ..
            } => CursorHint::ResizeHorizontal,
            Drag::Draw { pencil: true, .. } => CursorHint::Pen,
            Drag::None => match self.hover {
                Some(Hit::Playhead | Hit::LoopEdge(_) | Hit::EndMark | Hit::MarkerLine(_)) => {
                    CursorHint::ResizeHorizontal
                }
                Some(Hit::StaticHandle(..) | Hit::FolderFader(_)) => CursorHint::Move,
                Some(Hit::VideoBar(video_row::VideoPart::Body)) => CursorHint::Move,
                Some(Hit::VideoBar(_)) => CursorHint::ResizeHorizontal,
                // The stretch role over an edge: the edge stretches the clip instead.
                Some(Hit::Clip {
                    part: ClipPart::Edge | ClipPart::EdgeStart,
                    id,
                    ..
                }) if id != FROZEN_CLIP && self.stretch_hover() => CursorHint::Stretch,
                Some(Hit::Clip {
                    part: ClipPart::Edge | ClipPart::EdgeStart,
                    id,
                    ..
                }) if id != FROZEN_CLIP && self.scale_hover() => CursorHint::Stretch,
                Some(Hit::Clip {
                    part:
                        ClipPart::Edge
                        | ClipPart::EdgeStart
                        | ClipPart::LoopHandle
                        | ClipPart::CrossfadeLength,
                    ..
                }) if tool == Tool::Select => CursorHint::ResizeHorizontal,
                // The mute button acts the same with every tool.
                Some(Hit::Clip {
                    part: ClipPart::Mute,
                    ..
                }) => CursorHint::Default,
                Some(Hit::Clip { .. } | Hit::Lane { .. }) => CursorHint::of_tool(tool),
                _ => CursorHint::Default,
            },
            _ => CursorHint::Default,
        }
    }

    fn pointer_up(&mut self, pos: Point, _modifiers: Modifiers, out: &mut Vec<UiAction>) {
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.repaint = true;
        match drag {
            Drag::None
            | Drag::Pan { .. }
            | Drag::HScroll { .. }
            | Drag::VScroll(_)
            | Drag::Overview { .. }
            | Drag::Playhead { .. } => {}
            Drag::Snap { steps } => {
                if !steps.moved() {
                    self.snap = self.snap.cycle(true);
                }
            }
            Drag::End {
                original,
                end,
                moved,
                ..
            } => {
                if moved && end != original {
                    out.push(song_cmd(SongCommand::SetSongEnd(end)));
                }
            }
            Drag::LoopEdge {
                original,
                range,
                moved,
                ..
            } => {
                if moved && range != original {
                    out.push(song_cmd(SongCommand::SetLoop {
                        range,
                        enabled: self.song.loop_enabled,
                    }));
                }
            }
            Drag::Mark => self.marker_drag_up(out),
            Drag::Stretch { open: false, .. } | Drag::Crossfade { open: false, .. } => {}
            Drag::Audition => out.push(UiAction::StopAudition),
            Drag::Height => self.height_up(out),
            Drag::Video => self.video_up(out),
            Drag::Harmony => self.harmony_up(out),
            Drag::TrackMove => self.track_move_up(out),
            Drag::HeaderBand => self.header_band_up(),
            Drag::LaneMove => self.lane_move_up(out),
            Drag::Comp {
                group,
                take,
                t0,
                t1,
                moved,
                mode,
                ..
            } => self.comp_up(group, take, (t0, t1), moved, mode, out),
            Drag::Move {
                originals,
                merge,
                emitted,
                moved,
                last_dt,
                reselect,
                toggle_off,
                copy,
                grab,
                over,
                horizontal,
                ..
            } => {
                if moved && !self.bounds.contains(pos) {
                    // Dropped outside the view (on the launcher, perhaps): the host decides.
                    out.push(UiAction::ClipsDragged {
                        ids: originals.iter().map(|c| c.id).collect(),
                        pos,
                    });
                } else if moved && horizontal {
                    // A folder clip: one move of exactly the contained clips, in time only.
                    let moves: Vec<ClipMove> = originals
                        .iter()
                        .filter_map(|c| {
                            let (track, lane, _) = self.find_clip(c.id)?;
                            Some(ClipMove {
                                id: c.id,
                                track: self.song.tracks[track].device.clone(),
                                lane: Some(lane),
                                start: c.start + last_dt,
                            })
                        })
                        .collect();
                    if last_dt != 0 && !moves.is_empty() {
                        out.push(workflow_cmd(WorkflowCommand::MoveClips {
                            moves,
                            copy: false,
                            merge: Some(merge),
                        }));
                    }
                } else if moved
                    && let Some(plan) = self.drop_plan(&originals, last_dt, grab, over, copy)
                {
                    // One undo step with the live moves of the gesture.
                    out.push(workflow_cmd(WorkflowCommand::MoveClips {
                        moves: plan
                            .into_iter()
                            .map(|(id, track, lane, start)| ClipMove {
                                id,
                                track: self.song.tracks[track].device.clone(),
                                lane: Some(lane),
                                start,
                            })
                            .collect(),
                        copy,
                        merge: (!copy).then_some(merge),
                    }));
                }
                if emitted {
                    out.push(UiAction::EndMerge);
                }
                if !moved && let Some(id) = reselect {
                    self.selection.select_only(id);
                }
                if !moved && let Some(id) = toggle_off {
                    self.selection.toggle(id);
                }
            }
            Drag::Zoom {
                start,
                end,
                moved,
                out: zoom_out,
            } => self.zoom_release(start, if moved { end } else { pos }, moved, zoom_out),
            Drag::Marquee {
                start,
                end,
                moved,
                erase: true,
                ..
            } => {
                let ids = if moved {
                    self.band_clips(start, end)
                } else {
                    Vec::new()
                };
                if !ids.is_empty() {
                    self.selection.clear();
                    out.push(workflow_cmd(WorkflowCommand::RemoveClips { ids }));
                }
            }
            Drag::Marquee {
                start,
                end,
                base,
                moved,
                ..
            } => {
                if moved {
                    self.marquee_select(start, end, &base);
                } else if base.is_empty() {
                    self.selection.clear();
                    self.point_sel = None;
                }
            }
            Drag::Razor {
                track,
                lane,
                clip,
                t0,
                t1,
                moved,
                copy,
                ..
            } => {
                if !moved || t0 == t1 {
                    // A click splits the clip under the pointer.
                    if let Some(id) = clip {
                        out.extend(self.split_all_at(t0, Some(id)));
                    }
                } else {
                    let (start, end) = (t0.min(t1), t0.max(t1));
                    let ids: Vec<ClipId> = self
                        .song
                        .tracks
                        .get(track)
                        .and_then(|t| t.lanes.get(lane))
                        .map(|l| {
                            l.clips
                                .iter()
                                .filter(|c| c.start < end && c.end() > start)
                                .map(|c| c.id)
                                .collect()
                        })
                        .unwrap_or_default();
                    if !ids.is_empty() {
                        out.push(workflow_cmd(WorkflowCommand::CutOut {
                            ids,
                            start,
                            end,
                            copy,
                        }));
                    }
                }
            }
            Drag::Series(_) => out.push(UiAction::EndMerge),
            Drag::Static(d) => self.static_up(*d, out),
            Drag::FolderFader(d) => self.folder_fader_up(*d, out),
            Drag::Range(d) => self.range_up(*d),
            Drag::Bend {
                id,
                original,
                index,
                moved,
                emitted,
                ..
            } => {
                if emitted {
                    out.push(UiAction::EndMerge);
                } else if !moved {
                    // A click on a bent segment straightens it.
                    let straight = seq_edit::straighten(&original, index);
                    if straight != original {
                        out.push(content_cmd(id, straight, None));
                    }
                }
            }
            Drag::Stretch { open: true, .. } => out.push(UiAction::StretchEnd { commit: true }),
            Drag::Crossfade { open: true, .. } => {
                out.push(UiAction::CrossfadeEnd { commit: true });
            }
            Drag::Resize {
                emitted,
                repeat: Some(r),
                ..
            } => {
                if emitted {
                    out.push(UiAction::EndMerge);
                    // The last repetition takes the selection, like a duplicate: dragging its
                    // handle goes on with the same pattern.
                    let picked = r.last_pass();
                    if !picked.is_empty() {
                        self.selection.set(picked);
                    }
                }
            }
            Drag::Resize { emitted, .. }
            | Drag::Trim { emitted, .. }
            | Drag::Point { emitted, .. }
            | Drag::TempoPoint { emitted, .. }
            | Drag::Meter { emitted, .. }
            | Drag::Audio { emitted, .. } => {
                if emitted {
                    out.push(UiAction::EndMerge);
                }
            }
            Drag::Draw {
                start,
                device,
                lane,
                automation,
                t0,
                t1,
                moved,
                modifiers,
                pencil,
            } => {
                // An undo during the drag can take the track away: nothing is drawn on it.
                if !self.song.tracks.iter().any(|t| t.device == device) {
                    return;
                }
                let press = start;
                if !moved {
                    self.selection.clear();
                    self.point_sel = None;
                    if automation && !pencil {
                        // A click on empty automation lane space with the Select tool selects
                        // the lane; a double-click adds a point and the Pencil draws.
                        self.select_lane(&device, lane);
                        return;
                    }
                    if pencil {
                        // The pencil draws with a plain click: a one-bar clip.
                        let start = snap_floor(t0, self.step(modifiers)).max(0);
                        let length = self.new_clip_length(start, modifiers);
                        out.push(self.drawn_clip(
                            (device, lane),
                            automation,
                            (start, length),
                            press,
                        ));
                    }
                    return;
                }
                let (start, length) = seq_edit::draw_span(t0, t1, self.step(modifiers), MIN_TICKS);
                out.push(self.drawn_clip((device, lane), automation, (start, length), press));
            }
        }
        let _ = pos;
    }

    fn wheel(&mut self, dx: f64, dy: f64, pos: Point, modifiers: Modifiers) {
        self.repaint = true;
        if self.list_wheel(dy, pos) {
            return;
        }
        if self.hit(pos) == Hit::Snap {
            self.snap = self.snap.offset(wheel_steps(dy));
            return;
        }
        if let Some(m) = &mut self.menu
            && m.rect().contains(pos)
        {
            m.list.wheel(dy);
            return;
        }
        if modifiers.zooms_vertically() {
            // Alt or Ctrl+Shift + wheel: the vertical zoom, the row under the pointer stays
            // under it.
            self.zoom_tracks_at(
                TRACK_ZOOM_STEP.powf(crate::event::zoom_wheel_amount(dx, dy)),
                pos.y,
            );
            return;
        }
        if modifiers.command() {
            let anchor = pos.x.max(self.axis.x0);
            self.axis.zoom_at(ZOOM_STEP.powf(dy), anchor);
            self.vp.set_zoomed_to_selection(false);
            return;
        }
        self.vp.manual_scroll();
        if modifiers.shift && dx.abs() < 1e-9 {
            self.axis.scroll_px(-dy * SCROLL_STEP);
            return;
        }
        self.axis.scroll_px(-dx * SCROLL_STEP);
        self.scroll_y -= dy * SCROLL_STEP;
        self.clamp_scroll();
    }

    /// The keys that are not commands: Escape (closes a menu, cancels a drag, clears the
    /// selection) and Home. Everything else a key can do is a registry command
    /// ([`Self::command`]), so a remap or a context really applies.
    fn key(&mut self, key: &Key, modifiers: Modifiers, out: &mut Vec<UiAction>) {
        self.repaint = true;
        if self.mk.rename.is_some() {
            self.rename_key(key, modifiers, out);
            return;
        }
        if self.og.edit.is_some() {
            self.org_edit_key(key, modifiers, out);
            return;
        }
        if modifiers.command() {
            return;
        }
        match key {
            Key::Escape => {
                if self.menu.take().is_some() {
                    return;
                }
                if !matches!(self.drag, Drag::None) {
                    self.cancel_drag(out);
                } else {
                    self.selection.clear();
                    self.range_sel = None;
                    self.selected_track = None;
                    self.point_sel = None;
                    self.tempo_sel = None;
                    self.meter_sel = None;
                    self.mk.sel = None;
                    self.og.group = None;
                    self.og.extra.clear();
                    self.video_deselect();
                    self.harmony_deselect();
                }
            }
            Key::Home => {
                self.axis.scroll = 0.0;
                self.vp.manual_scroll();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ commands

    /// Runs a registry command the shell offers to this view: the edit commands
    /// on the clip selection, snap, zoom, follow, the tool palette and the transport loop
    /// commands that need the selection. A command that is not this view's, or has nothing to
    /// work on, is [`CommandOutcome::Declined`] so the next binding runs.
    pub fn command(
        &mut self,
        id: &str,
        arg: Option<&str>,
        doc: &RackDoc,
        registry: &Registry,
    ) -> CommandOutcome {
        self.sync_current(doc, registry);
        let outcome = self.run_command(id, arg);
        if outcome.is_taken() {
            self.repaint = true;
        }
        outcome
    }

    fn run_command(&mut self, id: &str, arg: Option<&str>) -> CommandOutcome {
        if let Some(tool) = Tool::from_command(id) {
            self.set_tool(tool);
            return CommandOutcome::Handled(Vec::new());
        }
        if let Some(outcome) = self.video_command(id) {
            return outcome;
        }
        if let Some(outcome) = self.harmony_command(id) {
            return outcome;
        }
        if let Some(outcome) = self.tempo_command(id, arg) {
            return outcome;
        }
        if let Some(outcome) = self.marker_command(id, arg) {
            return outcome;
        }
        if let Some(outcome) = self.org_command(id, arg) {
            return outcome;
        }
        if id == "sequencer.lane_color" {
            return self.lane_color_command(arg);
        }
        if id == "sequencer.lane_split" {
            return self.lane_split_command(arg);
        }
        if let Some(outcome) = self.lane_command(id) {
            return outcome;
        }
        if let Some(outcome) = self.audio_command(id, arg) {
            return outcome;
        }
        if let Some(outcome) = self.restructure_command(id, arg) {
            return outcome;
        }
        if let Some(outcome) = self.loop_command(id, arg) {
            return outcome;
        }
        match id {
            "edit.select_all" => {
                let all: Vec<ClipId> = self.song_clips().map(|c| c.id).collect();
                self.selection.set(all);
                self.selected_track = None;
                self.og.group = None;
                self.point_sel = None;
                self.tempo_sel = None;
                self.meter_sel = None;
                CommandOutcome::Handled(Vec::new())
            }
            "edit.duplicate" => {
                if let Some((clip, indices)) = self.selected_points() {
                    return CommandOutcome::Handled(vec![workflow_cmd(
                        WorkflowCommand::DuplicatePoints { clip, indices },
                    )]);
                }
                let ids: Vec<ClipId> = self.selected_in_order().iter().map(|c| c.id).collect();
                if !ids.is_empty() {
                    return CommandOutcome::Handled(vec![workflow_cmd(
                        WorkflowCommand::DuplicateClips { ids },
                    )]);
                }
                // Every selected track (or the tracks of the selected folder) is copied, the
                // copies together after the last of them.
                let devices = self.selected_tracks();
                if devices.is_empty() {
                    CommandOutcome::Declined
                } else {
                    CommandOutcome::Handled(vec![workflow_cmd(WorkflowCommand::DuplicateTracks {
                        devices,
                        place: None,
                    })])
                }
            }
            "edit.delete" => {
                if let Some(outcome) = self.range_delete() {
                    return outcome;
                }
                if let Some(cmd) = self.delete_envelope_points() {
                    return CommandOutcome::Handled(vec![cmd]);
                }
                if let Some((id, indices)) = self.selected_points() {
                    let points = match find_clip(&self.song, id).map(|(_, _, c)| &c.content) {
                        Some(ClipContent::Automation(p)) => p.clone(),
                        _ => return CommandOutcome::Declined,
                    };
                    let kept: Vec<AutomationPoint> = points
                        .into_iter()
                        .enumerate()
                        .filter(|(i, _)| !indices.contains(i))
                        .map(|(_, p)| p)
                        .collect();
                    self.point_sel = None;
                    return CommandOutcome::Handled(vec![content_cmd(id, kept, None)]);
                }
                let ids: Vec<ClipId> = self.selected_in_order().iter().map(|c| c.id).collect();
                match ids.as_slice() {
                    [] => {
                        // A picked lane goes alone: its track stays (an automation-only track
                        // goes with its last lane, as in Remove Automation Lane).
                        if let Some((device, param)) = self.picked_automation_lane().cloned() {
                            self.picked_lane = None;
                            return CommandOutcome::Handled(vec![song_cmd(
                                SongCommand::RemoveAutomationLane { device, param },
                            )]);
                        }
                        // The same for a picked extra note lane; when it cannot go (the track
                        // is frozen) nothing is deleted, not the track.
                        if let Some((device, lane)) = self.picked_note_lane.take() {
                            let can = self.song.track(&device).is_some_and(|t| {
                                t.frozen.is_none()
                                    && t.is_stack_lane(lane)
                                    && t.stack_lane_count() > 1
                            });
                            return CommandOutcome::Handled(if can {
                                vec![song_cmd(SongCommand::RemoveNoteLane { device, lane })]
                            } else {
                                Vec::new()
                            });
                        }
                        // A selected folder is dissolved, not deleted: its tracks stay.
                        if let Some(group) = self.og.group.take() {
                            return CommandOutcome::Handled(vec![song_cmd(SongCommand::Ungroup {
                                group,
                            })]);
                        }
                        match self.selected_track.take() {
                            Some(device) => {
                                CommandOutcome::Handled(vec![song_cmd(SongCommand::RemoveTrack {
                                    device,
                                })])
                            }
                            None => CommandOutcome::Declined,
                        }
                    }
                    [id] => {
                        CommandOutcome::Handled(vec![song_cmd(SongCommand::RemoveClip { id: *id })])
                    }
                    _ => {
                        CommandOutcome::Handled(vec![workflow_cmd(WorkflowCommand::RemoveClips {
                            ids: ids.clone(),
                        })])
                    }
                }
            }
            "sequencer.join" => {
                let ids: Vec<ClipId> = self.selected_in_order().iter().map(|c| c.id).collect();
                if ids.len() < 2 {
                    return CommandOutcome::NotApplicable(
                        "Select two or more clips on one track to join them".into(),
                    );
                }
                CommandOutcome::Handled(vec![workflow_cmd(WorkflowCommand::JoinClips { ids })])
            }
            "sequencer.extend_to_next_clip" | "sequencer.extend_to_previous_clip" => {
                let ids: Vec<ClipId> = self.selected_in_order().iter().map(|c| c.id).collect();
                if ids.is_empty() {
                    return CommandOutcome::NotApplicable("Select the clips to extend".into());
                }
                CommandOutcome::Handled(vec![workflow_cmd(WorkflowCommand::ExtendClips {
                    ids,
                    next: id == "sequencer.extend_to_next_clip",
                })])
            }
            "sequencer.delete_outside_events" => {
                let selected: Vec<ClipId> = self.selected_in_order().iter().map(|c| c.id).collect();
                let ids = if selected.is_empty() {
                    self.song_clips().map(|c| c.id).collect()
                } else {
                    selected
                };
                if ids.is_empty() {
                    return CommandOutcome::Declined;
                }
                CommandOutcome::Handled(vec![workflow_cmd(WorkflowCommand::DeleteOutsideEvents {
                    ids,
                })])
            }
            "sequencer.nudge_left"
            | "sequencer.nudge_right"
            | "sequencer.nudge_left_beat"
            | "sequencer.nudge_right_beat"
            | "sequencer.nudge_left_tick"
            | "sequencer.nudge_right_tick" => self.nudge_clips(id),
            "sequencer.set_snap_mode" => match arg.and_then(SnapMode::from_arg) {
                Some(mode) => {
                    self.vp.set_snap_mode(mode);
                    self.repaint = true;
                    CommandOutcome::Handled(Vec::new())
                }
                None => CommandOutcome::Declined,
            },
            "sequencer.select_next_track" => self.select_track(1),
            "sequencer.select_prev_track" => self.select_track(-1),
            "sequencer.extend_track_selection_down" => self.extend_track_selection(1),
            "sequencer.extend_track_selection_up" => self.extend_track_selection(-1),
            "sequencer.take_next" => self.step_take(1),
            "sequencer.take_prev" => self.step_take(-1),
            "sequencer.take_pick" => self.pick_focused_take(),
            "sequencer.split_at_playhead" => {
                let at = self.playhead;
                let only: Option<Vec<ClipId>> = (!self.selection.is_empty())
                    .then(|| self.selected_in_order().iter().map(|c| c.id).collect());
                CommandOutcome::Handled(self.split_all_at_in(at, only.as_deref()))
            }
            "sequencer.toggle_mute" => {
                let clips = self.selected_in_order();
                if clips.is_empty() {
                    return CommandOutcome::Handled(Vec::new());
                }
                // Any unmuted target mutes them all; only an all-muted selection unmutes.
                let muted = clips.iter().any(|c| !c.muted);
                let ids = clips.iter().map(|c| c.id).collect();
                CommandOutcome::Handled(vec![mute_cmd(ids, muted)])
            }
            "sequencer.toggle_chase" => {
                let track = self
                    .selected_track
                    .as_ref()
                    .and_then(|d| self.song.track(d))
                    .filter(|t| !t.is_audio());
                match track {
                    Some(t) => {
                        CommandOutcome::Handled(vec![song_cmd(SongCommand::SetTrackChase {
                            device: t.device.clone(),
                            chase: !t.chase,
                        })])
                    }
                    None => CommandOutcome::Declined,
                }
            }
            "sequencer.open_clip" => {
                // The first selected clip that has an editor: notes open the piano roll, audio
                // the audio clip editor.
                let first = self
                    .selected_in_order()
                    .into_iter()
                    .find(|c| matches!(c.content, ClipContent::Notes(_) | ClipContent::Audio(_)));
                match first {
                    Some(c) if matches!(c.content, ClipContent::Audio(_)) => {
                        CommandOutcome::Handled(vec![UiAction::OpenAudioEditor(c.id)])
                    }
                    Some(c) => CommandOutcome::Handled(vec![UiAction::OpenPianoRoll(c.id)]),
                    // No clip is selected: a take row with the focus opens its take.
                    None => match self.focused_take_clip() {
                        Some(id) if self.focused_take_is_audio() => {
                            CommandOutcome::Handled(vec![UiAction::OpenAudioEditor(id)])
                        }
                        Some(id) => CommandOutcome::Handled(vec![UiAction::OpenPianoRoll(id)]),
                        None => CommandOutcome::Declined,
                    },
                }
            }
            "sequencer.select_next_clip" => self.select_neighbour(true),
            "sequencer.select_prev_clip" => self.select_neighbour(false),
            "transport.loop_to_selection" | "transport.loop_and_play" => {
                let Some((s, e)) = self.selection_span() else {
                    return CommandOutcome::Declined;
                };
                let mut out = vec![song_cmd(SongCommand::SetLoop {
                    range: (s, e),
                    enabled: true,
                })];
                if id == "transport.loop_and_play" {
                    out.push(UiAction::Transport(TransportAction::Locate(s)));
                    out.push(UiAction::Transport(TransportAction::Play));
                }
                CommandOutcome::Handled(out)
            }
            "sequencer.snap_toggle" => {
                self.snap = self.vp.toggle_snap(self.snap);
                CommandOutcome::Handled(Vec::new())
            }
            "sequencer.set_snap" => match arg.and_then(snap_from_arg) {
                Some(snap) => {
                    self.snap = snap;
                    CommandOutcome::Handled(Vec::new())
                }
                None => CommandOutcome::Declined,
            },
            "sequencer.clear_mutes" | "sequencer.clear_solos" => {
                match self.clear_flags(id == "sequencer.clear_solos") {
                    Some(action) => CommandOutcome::Handled(vec![action]),
                    None => CommandOutcome::Declined,
                }
            }
            "sequencer.manual_rec" => CommandOutcome::Handled(vec![UiAction::ToggleManualRec]),
            "sequencer.follow" => {
                self.vp.toggle_follow();
                CommandOutcome::Handled(Vec::new())
            }
            "view.zoom_in" | "view.zoom_out" => {
                let factor = if id == "view.zoom_in" {
                    ZOOM_KEY
                } else {
                    1.0 / ZOOM_KEY
                };
                let anchor = (self.axis.x0 + self.bounds.x1) / 2.0;
                self.axis.zoom_at(factor, anchor);
                self.vp.set_zoomed_to_selection(false);
                CommandOutcome::Handled(Vec::new())
            }
            "sequencer.zoom_tracks_in" | "sequencer.zoom_tracks_out" => {
                let factor = if id == "sequencer.zoom_tracks_in" {
                    TRACK_ZOOM_STEP
                } else {
                    1.0 / TRACK_ZOOM_STEP
                };
                let anchor = (self.lanes_top() + self.bounds.y1) / 2.0;
                self.zoom_tracks_at(factor, anchor);
                CommandOutcome::Handled(Vec::new())
            }
            "sequencer.zoom_tracks_reset" => {
                let mut out = Vec::new();
                self.reset_track_heights(&mut out);
                CommandOutcome::Handled(out)
            }
            "sequencer.zoom_selection" => {
                self.zoom_selection();
                CommandOutcome::Handled(Vec::new())
            }
            _ => CommandOutcome::Declined,
        }
    }

    /// `[start, end)` of the selected clips.
    fn selection_span(&self) -> Option<(i64, i64)> {
        let sel = self.selected_in_order();
        let s = sel.iter().map(|c| c.start).min()?;
        let e = sel.iter().map(|c| c.start + c.length).max()?;
        Some((s, e))
    }

    /// Z: zoom to the selected clips, or (again, or with no selection) to the whole song.
    fn zoom_selection(&mut self) {
        let x1 = self.bounds.x1;
        match self.selection_span() {
            Some((s, e)) if !self.vp.zoomed_to_selection() => {
                self.axis.fit_span(s, e, x1);
                self.vp.set_zoomed_to_selection(true);
            }
            _ => {
                let end = self
                    .song_clips()
                    .map(|c| c.start + c.length)
                    .max()
                    .unwrap_or(0)
                    .max(self.bars.bar_ticks_at(0));
                self.axis.fit_span(0, end, x1);
                self.vp.set_zoomed_to_selection(false);
            }
        }
    }

    /// Up and Down: the track after or before the selected one (or the track of the first
    /// selected clip). With nothing selected Down starts at the first track and Up at the last.
    /// The clip selection gives way to the track selection.
    fn select_track(&mut self, delta: i64) -> CommandOutcome {
        // The tracks in a collapsed folder are skipped: they are not shown.
        let visible: Vec<usize> = (0..self.song.tracks.len())
            .filter(|i| !self.og.shape.get(*i).is_some_and(|s| s.1))
            .collect();
        if visible.is_empty() {
            return CommandOutcome::Declined;
        }
        let of_clip = self
            .selected_in_order()
            .first()
            .and_then(|c| self.find_clip(c.id).map(|(t, _, _)| t));
        let from = self
            .selected_track
            .as_ref()
            .and_then(|d| self.song.tracks.iter().position(|t| &t.device == d))
            .or(of_clip)
            .and_then(|i| visible.iter().position(|v| *v == i));
        let to = match from {
            Some(p) => (p as i64 + delta).clamp(0, visible.len() as i64 - 1) as usize,
            None if delta > 0 => 0,
            None => visible.len() - 1,
        };
        let device = self.song.tracks[visible[to]].device.clone();
        self.set_selected_track(Some(device));
        CommandOutcome::Handled(Vec::new())
    }

    /// Shift+Down and Shift+Up: the visible track below the lowest (or above the highest)
    /// selected track joins the selection. With no track selected this selects the first (or
    /// last) one, as plain Down and Up do.
    fn extend_track_selection(&mut self, delta: i64) -> CommandOutcome {
        let selected = self.selected_tracks();
        let visible: Vec<usize> = (0..self.song.tracks.len())
            .filter(|i| !self.og.shape.get(*i).is_some_and(|s| s.1))
            .collect();
        let edge = if delta > 0 {
            selected.last()
        } else {
            selected.first()
        };
        let Some(edge) = edge.and_then(|d| self.song.tracks.iter().position(|t| &t.device == d))
        else {
            return self.select_track(delta);
        };
        if self.og.group.is_some() {
            return CommandOutcome::Declined;
        }
        let Some(p) = visible.iter().position(|v| *v == edge) else {
            return CommandOutcome::Declined;
        };
        let to = p as i64 + delta;
        if to < 0 || to >= visible.len() as i64 {
            return CommandOutcome::Handled(Vec::new());
        }
        let device = self.song.tracks[visible[to as usize]].device.clone();
        self.og.extra.insert(device);
        self.repaint = true;
        CommandOutcome::Handled(Vec::new())
    }

    /// Left and Right: the clip before or after the selection in time order.
    fn select_neighbour(&mut self, forward: bool) -> CommandOutcome {
        let mut order: Vec<(i64, usize, usize, ClipId)> = Vec::new();
        for (ti, t) in self.song.tracks.iter().enumerate() {
            for (li, l) in t.lanes.iter().enumerate() {
                order.extend(l.clips.iter().map(|c| (c.start, ti, li, c.id)));
            }
        }
        order.sort();
        if order.is_empty() {
            return CommandOutcome::Declined;
        }
        let selected: Vec<usize> = order
            .iter()
            .enumerate()
            .filter(|(_, o)| self.selection.contains(&o.3))
            .map(|(i, _)| i)
            .collect();
        let target = match (selected.first(), selected.last(), forward) {
            (Some(_), Some(&last), true) => (last + 1).min(order.len() - 1),
            (Some(&first), Some(_), false) => first.saturating_sub(1),
            (_, _, true) => 0,
            (_, _, false) => order.len() - 1,
        };
        self.selection.select_only(order[target].3);
        CommandOutcome::Handled(Vec::new())
    }

    /// One `SplitClips` for every clip (of `only`, when given) that `at` falls strictly inside:
    /// one undo step however many clips it cuts. Nothing when no clip spans `at`.
    fn split_all_at_in(&self, at: i64, only: Option<&[ClipId]>) -> Vec<UiAction> {
        let ids: Vec<ClipId> = self
            .song_clips()
            .filter(|c| only.is_none_or(|ids| ids.contains(&c.id)))
            .filter(|c| at > c.start && at < c.start + c.length)
            .map(|c| c.id)
            .collect();
        if ids.is_empty() {
            return Vec::new();
        }
        vec![workflow_cmd(WorkflowCommand::SplitClips { ids, at })]
    }

    /// The razor: split `only` (one clip) or, with `None`, every clip at `at`.
    fn split_all_at(&self, at: i64, only: Option<ClipId>) -> Vec<UiAction> {
        match only {
            Some(id) => self.split_all_at_in(at, Some(&[id])),
            None => self.split_all_at_in(at, None),
        }
    }

    fn selected_in_order(&self) -> Vec<&Clip> {
        self.song_clips()
            .filter(|c| self.selection.contains(&c.id))
            .collect()
    }

    /// Where the dragged clips land when dropped: `(clip, track, lane, start)` for each, or
    /// `None` when the drop adds nothing to the live drag (a move inside the lanes) or is not
    /// allowed. The grabbed clip's track change (`over` against `grab`) applies to every clip,
    /// each keeping its own lane kind; one clip without such a lane on its target track makes
    /// the whole drop impossible. A note clip also follows the change of note lane (when the
    /// grab and the pointer are both on note lanes), clamped to the lanes of its target track.
    fn drop_plan(
        &self,
        originals: &[Clip],
        dt: i64,
        grab: (usize, usize),
        over: Option<(usize, usize)>,
        copy: bool,
    ) -> Option<Vec<(ClipId, usize, usize, i64)>> {
        let (over_track, over_lane) = over?;
        let delta = over_track as i64 - grab.0 as i64;
        let note_delta =
            if self.is_stack_lane(grab.0, grab.1) && self.is_stack_lane(over_track, over_lane) {
                over_lane as i64 - grab.1 as i64
            } else {
                0
            };
        if delta == 0 && note_delta == 0 && (!copy || dt == 0) {
            return None;
        }
        originals
            .iter()
            .map(|c| {
                let (track, lane, _) = self.find_clip(c.id)?;
                let kind = &self.song.tracks[track].lanes[lane].kind;
                let to = usize::try_from(track as i64 + delta).ok()?;
                let target = self.song.tracks.get(to)?;
                let lane_to = if kind.is_notes() || kind.is_audio() {
                    let last = target.stack_lane_count().checked_sub(1)?;
                    let to = usize::try_from(lane as i64 + note_delta)
                        .unwrap_or(0)
                        .min(last);
                    // A note clip stays on note lanes and an audio clip on audio lanes.
                    (&target.lanes.get(to)?.kind == kind).then_some(to)?
                } else {
                    target.lanes.iter().position(|l| &l.kind == kind)?
                };
                Some((c.id, to, lane_to, c.start + dt))
            })
            .collect()
    }

    /// Starts a rubber band at `pos`; `add` keeps the current selection.
    fn start_marquee(&mut self, pos: Point, add: bool) {
        self.selected_track = None;
        self.point_sel = None;
        let base = if add {
            self.selection.items().clone()
        } else {
            BTreeSet::new()
        };
        self.drag = Drag::Marquee {
            start: pos,
            end: pos,
            base,
            moved: false,
            erase: false,
        };
    }

    /// Starts the eraser's band at `pos`: the clips it touches go on the release.
    fn start_erase_band(&mut self, pos: Point) {
        self.drag = Drag::Marquee {
            start: pos,
            end: pos,
            base: self.selection.items().clone(),
            moved: false,
            erase: true,
        };
    }

    fn marquee_move(&mut self, pos: Point) {
        let Drag::Marquee {
            start,
            end,
            base,
            moved,
            erase,
        } = &mut self.drag
        else {
            return;
        };
        *moved |= pos.distance(*start) > DRAG_THRESHOLD;
        *end = pos;
        if !*moved {
            return;
        }
        if *erase {
            self.repaint = true;
            return;
        }
        let (a, b, base) = (*start, *end, base.clone());
        self.marquee_select(a, b, &base);
        self.repaint = true;
    }

    /// Selects `base` and the clips whose rectangles touch the band `a`-`b`.
    fn marquee_select(&mut self, a: Point, b: Point, base: &BTreeSet<ClipId>) {
        let picked = self.band_clips(a, b);
        // A clip the selection held when the band began may be gone (an undo during the drag).
        let song = &self.song;
        let kept = base
            .iter()
            .copied()
            .filter(|id| find_clip(song, *id).is_some());
        self.selection.set(kept.chain(picked));
    }

    /// The clips whose rectangles touch the band `a`-`b`.
    fn band_clips(&self, a: Point, b: Point) -> Vec<ClipId> {
        let tl = self.timeline_rect();
        let mut ids = Vec::new();
        let mut rects = Vec::new();
        for (row, rr) in self.visible_rows() {
            let RowKind::Lane { track, lane } = row.kind else {
                continue;
            };
            for clip in &self.song.tracks[track].lanes[lane].clips {
                ids.push(clip.id);
                rects.push(self.clip_rect_in(rr, clip).intersect(tl));
            }
        }
        seq_edit::rubber_band(a, b, &rects)
            .into_iter()
            .map(|i| ids[i])
            .collect()
    }

    /// The magnifier's click or drag ends: a click zooms in around the pointer (out with
    /// `zoom_out`), a rectangle fills the view, across and down.
    fn zoom_release(&mut self, start: Point, end: Point, moved: bool, zoom_out: bool) {
        self.vp.set_zoomed_to_selection(false);
        self.vp.manual_scroll();
        let tl = self.timeline_rect();
        let visible = (self.bounds.y1 - self.lanes_top()).max(1.0);
        let r = Rect::from_points(start, end).intersect(tl);
        if !moved || r.width() < ZOOM_BAND_MIN || zoom_out {
            let factor = if zoom_out { 0.5 } else { 2.0 };
            self.axis.zoom_at(factor, end.x);
            self.zoom_tracks_at(if zoom_out { 0.8 } else { 1.25 }, end.y);
            return;
        }
        let (a, b) = (self.axis.x_to_tick(r.x0), self.axis.x_to_tick(r.x1));
        self.axis.fit_span(a, b, self.bounds.x1);
        if r.height() >= ZOOM_BAND_MIN {
            self.zoom_tracks_at((visible / r.height()).clamp(0.25, 8.0), r.y0);
            // The band's top row now sits where it was pressed: bring it to the top.
            self.scroll_y += r.y0 - self.lanes_top();
            self.clamp_scroll();
        }
    }

    fn cancel_drag(&mut self, out: &mut Vec<UiAction>) {
        if matches!(self.drag, Drag::TempoPoint { .. } | Drag::Meter { .. }) {
            return self.cancel_tempo_drag(out);
        }
        if matches!(self.drag, Drag::Height) {
            return self.height_cancel(out);
        }
        if matches!(self.drag, Drag::Video) {
            return self.video_cancel(out);
        }
        if matches!(self.drag, Drag::Harmony) {
            return self.harmony_cancel(out);
        }
        if matches!(self.drag, Drag::LaneMove) {
            return self.lane_move_cancel();
        }
        if matches!(self.drag, Drag::TrackMove) {
            return self.track_move_cancel();
        }
        if matches!(self.drag, Drag::HeaderBand) {
            return self.header_band_cancel();
        }
        if matches!(self.drag, Drag::Mark) {
            self.drag = Drag::None;
            return self.marker_cancel_drag(out);
        }
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Move {
                originals,
                merge,
                emitted: true,
                ..
            } => {
                for c in &originals {
                    out.push(geometry_cmd(c, c.start, c.length, c.loop_length, merge));
                }
                out.push(UiAction::EndMerge);
            }
            Drag::Stretch { open: true, .. } => out.push(UiAction::StretchEnd { commit: false }),
            Drag::Crossfade { open: true, .. } => {
                out.push(UiAction::CrossfadeEnd { commit: false });
            }
            Drag::Marquee { base, .. } => {
                let song = &self.song;
                self.selection
                    .set(base.into_iter().filter(|id| find_clip(song, *id).is_some()));
            }
            Drag::Resize {
                merge,
                emitted: true,
                repeat: Some(r),
                ..
            } => {
                out.push(r.undo(merge));
                out.push(UiAction::EndMerge);
            }
            Drag::Resize {
                clip,
                merge,
                emitted: true,
                looping: true,
                ..
            } => {
                out.push(loops::loop_geometry_cmd(
                    &clip,
                    clip.length,
                    clip.loop_length,
                    merge,
                ));
                out.push(UiAction::EndMerge);
            }
            Drag::Resize {
                clip,
                others,
                merge,
                emitted: true,
                ..
            } => {
                for c in std::iter::once(&clip).chain(&others) {
                    out.push(geometry_cmd(c, c.start, c.length, c.loop_length, merge));
                }
                out.push(UiAction::EndMerge);
            }
            Drag::Trim {
                originals,
                merge,
                applied,
                emitted: true,
                ..
            } => {
                // What the document holds now, not what the drag last sent (an undo may have
                // taken it back).
                let applied = self
                    .song
                    .clip(originals[0].id)
                    .map_or(applied, |(_, _, now)| now.start - originals[0].start);
                if applied != 0 {
                    out.push(workflow_cmd(WorkflowCommand::TrimClips {
                        ids: originals.iter().map(|c| c.id).collect(),
                        start_delta: -applied,
                        merge: Some(merge),
                    }));
                }
                out.push(UiAction::EndMerge);
            }
            Drag::Audio {
                clip,
                content,
                merge,
                emitted: true,
                others,
                ..
            } => {
                for o in &others {
                    out.push(audio_clip_cmd(
                        &o.clip,
                        o.clip.start,
                        o.clip.length,
                        o.content.clone(),
                        merge,
                    ));
                }
                out.push(audio_clip_cmd(
                    &clip,
                    clip.start,
                    clip.length,
                    content,
                    merge,
                ));
                out.push(UiAction::EndMerge);
            }
            Drag::Static(d) => self.static_cancel(*d, out),
            Drag::FolderFader(d) => self.folder_fader_cancel(*d, out),
            Drag::Range(_) => {}
            Drag::Series(s) => {
                out.push(content_cmd(s.id, s.base, Some(s.merge)));
                out.push(UiAction::EndMerge);
            }
            Drag::Bend {
                id,
                merge,
                original,
                emitted: true,
                ..
            } => {
                out.push(content_cmd(id, original, Some(merge)));
                out.push(UiAction::EndMerge);
            }
            Drag::Point {
                id,
                merge,
                original,
                emitted: true,
                ..
            } => {
                out.push(content_cmd(id, original, Some(merge)));
                out.push(UiAction::EndMerge);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ painting

    /// Paints the view into its bounds. The canvas receives **physical pixels** (everything
    /// is scaled by the scale factor), like [`crate::RackView::paint`].
    pub fn paint(&mut self, canvas: &mut dyn Canvas, doc: &RackDoc, registry: &Registry) {
        if self.split.is_some() {
            self.sync_current(doc, registry);
            self.paint_split(canvas, doc, registry);
        } else {
            self.paint_pane(canvas, doc, registry);
        }
    }

    /// Paints the pane held in the view's fields.
    fn paint_pane(&mut self, canvas: &mut dyn Canvas, doc: &RackDoc, registry: &Registry) {
        self.sync_current(doc, registry);
        let b = self.bounds;
        canvas.push_transform(Affine::scale(self.scale));
        canvas.push_clip(&self.outer.into());
        sp::rect(canvas, self.outer, self.st.background);
        let tl = self.timeline_rect();
        let stamp = paint_cache::Stamp::new(self.bounds, self.outer, self.scale, self.doc_rev);
        let mut cache = std::mem::take(&mut self.pc);
        self.paint_lanes(canvas, doc, tl, &mut cache, stamp);
        self.paint_marker_strip(canvas);
        self.paint_tempo_lane(canvas);
        self.paint_energy_lane(canvas);
        self.paint_harmony_lanes(canvas);
        self.paint_video_row(canvas);
        self.paint_ruler(canvas);
        self.paint_overview(canvas, doc);
        let list = cache.headers(stamp, self.repaint || self.headers_dirty, |l| {
            self.paint_track_list(l, doc);
        });
        canvas.draw_list(list);
        self.pc = cache;
        self.paint_corner(canvas);
        self.paint_hscroll(canvas);
        self.paint_vscroll(canvas);
        let sep = self.st.separator;
        sp::line(canvas, tl.x0 - 0.5, b.y0, tl.x0 - 0.5, b.y1, sep);
        sp::line(canvas, b.x0, tl.y0 - 0.5, b.x1, tl.y0 - 0.5, sep);
        self.paint_marker_list(canvas);
        self.paint_inspector(canvas);
        self.paint_org_overlay(canvas);
        self.paint_header_drop(canvas);
        if let Some(m) = &self.menu {
            paint_menu(canvas, &self.st, m);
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
        self.playhead_dirty = false;
        self.headers_dirty = false;
    }

    fn visible_rows(&self) -> impl Iterator<Item = (&Row, Rect)> {
        let top = self.lanes_top();
        let bottom = self.bounds.y1;
        self.rows.iter().filter_map(move |r| {
            let rr = self.row_rect(r);
            (rr.y1 > top && rr.y0 < bottom).then_some((r, rr))
        })
    }

    /// The lanes: everything under the playhead comes from the cached layer, the playhead line
    /// is drawn over it, inside the same clip.
    fn paint_lanes(
        &self,
        c: &mut dyn Canvas,
        doc: &RackDoc,
        tl: Rect,
        cache: &mut paint_cache::PaintCache,
        stamp: paint_cache::Stamp,
    ) {
        let st = &self.st;
        c.push_clip(&tl.into());
        c.draw_list(cache.lanes(stamp, self.repaint, |l| self.record_lanes(l, doc, tl)));
        let col = if self.recording {
            st.record
        } else {
            st.playhead
        };
        let x = self.axis.tick_to_x(self.playhead);
        if x >= tl.x0 - 1.0 && x <= tl.x1 + 1.0 {
            let x = crate::paint::snap_hairline(x, self.scale);
            st.base.glow.vline(c, x, tl.y0, tl.y1, col);
            c.stroke_with(
                vello::kurbo::Line::new(pt(x, tl.y0), pt(x, tl.y1)),
                1.5,
                col,
            );
        }
        c.pop_clip();
    }

    /// Records what the lanes show under the playhead: lane backgrounds, grid, clips, drags and
    /// ghosts.
    fn record_lanes(&self, c: &mut dyn Canvas, doc: &RackDoc, tl: Rect) {
        let st = &self.st;
        for (row, rr) in self.visible_rows() {
            let lr = Rect::new(tl.x0, rr.y0, tl.x1, rr.y1);
            match &row.kind {
                RowKind::Lane { track, lane } => {
                    let bg = if self.is_automation_lane(*track, *lane) {
                        st.lane_auto
                    } else if track % 2 == 0 {
                        st.lane
                    } else {
                        st.lane_alt
                    };
                    sp::rect(c, lr, bg);
                    sp::grid(c, st, &self.axis, lr, &self.bars);
                }
                RowKind::AddTrack(_) | RowKind::AddAudio => sp::rect(c, lr, st.background),
                RowKind::Folder { group } => self.paint_folder_lane(c, doc, lr, *group),
                kind @ (RowKind::TakeGroup { .. } | RowKind::Take { .. }) => {
                    self.paint_take_lane(c, kind, lr);
                    sp::grid(c, st, &self.axis, lr, &self.bars);
                }
            }
            sp::line(c, lr.x0, lr.y1 - 0.5, lr.x1, lr.y1 - 0.5, st.separator);
        }
        let below = Rect::new(
            tl.x0,
            self.lanes_top() + self.content_height - self.scroll_y,
            tl.x1,
            tl.y1,
        );
        if below.height() > 0.0 {
            sp::grid(c, st, &self.axis, below, &self.bars);
        }
        if self.song.loop_enabled {
            let (a, z) = self.shown_loop();
            let r = Rect::new(self.axis.tick_to_x(a), tl.y0, self.axis.tick_to_x(z), tl.y1);
            sp::rect(c, r, st.loop_shade);
        }
        // Past the End: shaded, with a line at the End itself.
        let end_x = self.axis.tick_to_x(self.shown_end());
        if end_x < tl.x1 {
            sp::rect(
                c,
                Rect::new(end_x.max(tl.x0), tl.y0, tl.x1, tl.y1),
                st.end_shade,
            );
            let x = crate::paint::snap_hairline(end_x, self.scale);
            sp::line(c, x, tl.y0, x, tl.y1, st.end_mark.with_alpha(0.55));
        }
        for (row, rr) in self.visible_rows() {
            let RowKind::Lane { track, lane } = row.kind else {
                continue;
            };
            let t = &self.song.tracks[track];
            let accent = self.track_accent(doc, track);
            if self.is_lane_folded(track, lane) {
                self.paint_folded_lane(c, rr, track, lane, accent);
                continue;
            }
            let name = sp::track_name(doc, &t.device);
            let param = self.param_of(track, lane);
            // A frozen track shows its render in place of its own clips (they are still there).
            if (lane == 0 || self.is_stack_lane(track, lane))
                && let Some(frozen) = &t.frozen
            {
                // Its render stands in for lane 0; the other note lanes show nothing.
                if lane > 0 {
                    continue;
                }
                let clip = frozen.clip();
                let r = self.clip_rect_in(rr, &clip);
                if r.x1 >= tl.x0 - 2.0 && r.x0 <= tl.x1 + 2.0 {
                    self.paint_clip(c, r, &clip, ICE, &name, &param, false, t.muted, tl);
                }
                continue;
            }
            let muted = t.muted || t.lanes[lane].muted || t.silenced_by_lane_solo(lane);
            // A note lane with a colour of its own draws its clips in it.
            let accent = t.lanes[lane]
                .color
                .map_or(accent, |[r, g, b]| Color::from_rgb8(r, g, b));
            for clip in &t.lanes[lane].clips {
                let r = self.clip_rect_in(rr, clip);
                if r.x1 < tl.x0 - 2.0 || r.x0 > tl.x1 + 2.0 {
                    continue;
                }
                let selected = self.selection.contains(&clip.id);
                // A clip with a colour of its own is drawn in it.
                let accent = clip
                    .color
                    .map_or(accent, |[r, g, b]| Color::from_rgb8(r, g, b));
                self.paint_clip(c, r, clip, accent, &name, &param, selected, muted, tl);
            }
            self.paint_static_value(c, rr, tl, (track, lane), accent);
        }
        self.paint_lane_range(c, tl);
        if let Drag::Draw {
            device,
            lane,
            t0,
            t1,
            moved: true,
            modifiers,
            ..
        } = &self.drag
            && let Some(lr) = self.lane_rect(device, *lane)
        {
            let (s, len) = seq_edit::draw_span(*t0, *t1, self.step(*modifiers), MIN_TICKS);
            let r = Rect::new(
                self.axis.tick_to_x(s),
                lr.y0 + 3.0,
                self.axis.tick_to_x(s + len),
                lr.y1 - 3.0,
            );
            let accent = sp::device_accent(&st.base, doc, device);
            c.fill_with(RoundedRect::from_rect(r, 3.0), accent.with_alpha(0.25));
            c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.0, accent);
        }
        if let Drag::Razor {
            track,
            lane,
            t0,
            t1,
            moved: true,
            copy,
            ..
        } = &self.drag
            && let Some(device) = self.song.tracks.get(*track).map(|t| &t.device)
            && let Some(lr) = self.lane_rect(device, *lane)
            && t0 != t1
        {
            let r = Rect::new(
                self.axis.tick_to_x(*t0.min(t1)),
                lr.y0 + 1.0,
                self.axis.tick_to_x(*t0.max(t1)),
                lr.y1 - 1.0,
            );
            let accent = if *copy { st.selection } else { st.record };
            c.fill_with(RoundedRect::from_rect(r, 2.0), accent.with_alpha(0.22));
            c.stroke(
                &RoundedRect::from_rect(r, 2.0).into(),
                &Stroke::new(1.0).with_dashes(0.0, [4.0, 3.0]),
                &accent.into(),
            );
        }
        self.paint_drag_overlays(c, doc, tl);
        self.paint_drop_hint(c, doc, tl);
        self.paint_clip_drop_hint(c, doc, tl);
        self.paint_marker_lines(c, tl);
        self.paint_ghosts(c);
    }

    /// The rubber band, and where a copy or a lane change would drop the dragged clips.
    fn paint_drag_overlays(&self, c: &mut dyn Canvas, doc: &RackDoc, tl: Rect) {
        let st = &self.st;
        match &self.drag {
            Drag::Marquee {
                start,
                end,
                moved: true,
                erase,
                ..
            } => {
                let r = Rect::from_points(*start, *end);
                let color = if *erase { st.record } else { st.selection };
                c.fill_with(r, color.with_alpha(0.15));
                c.stroke_with(r, 1.0, color);
            }
            Drag::Zoom {
                start,
                end,
                moved: true,
                ..
            } => {
                let r = Rect::from_points(*start, *end);
                c.fill_with(r, st.selection.with_alpha(0.1));
                c.stroke_with(r, 1.0, st.selection);
            }
            Drag::Move {
                originals,
                last_dt,
                moved: true,
                copy,
                grab,
                over,
                ..
            } => {
                let Some(plan) = self.drop_plan(originals, *last_dt, *grab, *over, *copy) else {
                    return;
                };
                for (id, track, lane, start) in plan {
                    let Some(clip) = originals.iter().find(|c| c.id == id) else {
                        continue;
                    };
                    let device = &self.song.tracks[track].device;
                    let Some(lr) = self.lane_rect(device, lane) else {
                        continue;
                    };
                    let r = Rect::new(
                        self.axis.tick_to_x(start),
                        lr.y0 + 3.0,
                        self.axis.tick_to_x(start + clip.length),
                        lr.y1 - 3.0,
                    )
                    .intersect(tl);
                    let accent = sp::device_accent(&st.base, doc, device);
                    c.fill_with(RoundedRect::from_rect(r, 3.0), accent.with_alpha(0.25));
                    c.stroke_with(RoundedRect::from_rect(r, 3.0), 1.0, accent);
                }
            }
            _ => {}
        }
    }

    /// The drop indicator: the audio lane under the pointer highlighted (or a placeholder for
    /// the new tracks below the last row) and an insertion line at the snapped tick.
    fn paint_drop_hint(&self, c: &mut dyn Canvas, doc: &RackDoc, tl: Rect) {
        let Some(hover) = &self.drop_hover else {
            return;
        };
        let st = &self.st;
        let (area, accent) = match &hover.target {
            ImportTarget::ExistingTrack(device) => {
                let Some(r) = self.lane_rect(device, 0) else {
                    return;
                };
                (r, sp::device_accent(&st.base, doc, device))
            }
            ImportTarget::NewTracks => {
                let y = self.lanes_top() + self.content_height - self.scroll_y;
                let h = self.default_row_height() * hover.count.max(1) as f64;
                (Rect::new(tl.x0, y, tl.x1, y + h), st.selection)
            }
        };
        let shape = RoundedRect::from_rect(area.inset(-1.0), 3.0);
        c.fill_with(shape, accent.with_alpha(0.14));
        c.stroke(
            &shape.into(),
            &Stroke::new(1.0).with_dashes(0.0, [4.0, 3.0]),
            &accent.into(),
        );
        let x = crate::paint::snap_hairline(self.axis.tick_to_x(hover.tick), self.scale);
        if x >= tl.x0 && x <= tl.x1 {
            c.stroke_with(
                vello::kurbo::Line::new(pt(x, area.y0), pt(x, area.y1)),
                2.0,
                st.selection,
            );
        }
    }

    /// The marker of a library clip hovering over a note lane: the lane highlighted and an
    /// insertion line at the snapped tick.
    fn paint_clip_drop_hint(&self, c: &mut dyn Canvas, doc: &RackDoc, tl: Rect) {
        let Some((device, lane, tick)) = &self.clip_hover else {
            return;
        };
        let Some(area) = self.lane_rect(device, *lane) else {
            return;
        };
        let accent = sp::device_accent(&self.st.base, doc, device);
        let shape = RoundedRect::from_rect(area.inset(-1.0), 3.0);
        c.fill_with(shape, accent.with_alpha(0.14));
        c.stroke(
            &shape.into(),
            &Stroke::new(1.0).with_dashes(0.0, [4.0, 3.0]),
            &accent.into(),
        );
        let x = crate::paint::snap_hairline(self.axis.tick_to_x(*tick), self.scale);
        if x >= tl.x0 && x <= tl.x1 {
            c.stroke_with(
                vello::kurbo::Line::new(pt(x, area.y0), pt(x, area.y1)),
                2.0,
                self.st.selection,
            );
        }
    }

    /// Frame rate of an asset's audio, for tick / frame maths (the session rate for imported
    /// assets, which are converted on import); 48 kHz for an asset missing from the pool.
    fn asset_rate(&self, asset: &str) -> u32 {
        self.assets
            .get(asset)
            .map_or(DEFAULT_RATE, |m| m.sample_rate)
    }

    /// Logical x of a fractional tick.
    fn x_of_tick(&self, tick: f64) -> f64 {
        self.axis.x0 + (tick - self.axis.scroll) * self.axis.px_per_tick
    }

    /// The fractional tick at a logical x.
    fn tick_of_x(&self, x: f64) -> f64 {
        self.axis.scroll + (x - self.axis.x0) / self.axis.px_per_tick
    }

    /// Frames a clip lasts (its length in real time at its asset's rate).
    fn clip_frames(&self, clip: &Clip, rate: u32) -> u64 {
        self.tempo
            .frame_at(clip.start + clip.length, rate)
            .saturating_sub(self.tempo.frame_at(clip.start, rate))
    }

    /// Pixel geometry of an audio clip's handles for the clip rectangle `r` (clip lane `tl`).
    fn audio_geo(&self, r: Rect, clip: &Clip, a: &AudioClipContent, tl: Rect) -> AudioGeo {
        let rate = self.asset_rate(&a.asset);
        let start_frame = self.tempo.frame_at_tick(clip.start as f64, rate);
        let frames = self.clip_frames(clip, rate);
        let frame_x = |f: f64| self.x_of_tick(self.tempo.tick_at_frame(start_frame + f, rate));
        let fade_in_x = frame_x(a.fade_in as f64);
        let fade_out_x = frame_x(frames.saturating_sub(a.fade_out) as f64);
        let (top, bottom) = value_range(r);
        let gain_y = audio::gain_to_y(a.gain_db, top, bottom);
        let cy = r.y0 + CLIP_HEADER / 2.0;
        let hx = |x: f64| x.max(r.x0 + HANDLE_INSET).min(r.x1 - HANDLE_INSET);
        let mid = (r.x0.max(tl.x0) + r.x1.min(tl.x1)) / 2.0;
        AudioGeo {
            rate,
            start_frame,
            fade_in_x,
            fade_out_x,
            gain_y,
            fade_in: Rect::from_center_size(pt(hx(fade_in_x), cy), (HANDLE, HANDLE)),
            fade_out: Rect::from_center_size(pt(hx(fade_out_x), cy), (HANDLE, HANDLE)),
            gain: (r.width() >= GAIN_MIN_WIDTH)
                .then(|| Rect::from_center_size(pt(mid, gain_y), (GAIN_W, GAIN_H))),
        }
    }

    /// Which audio clip handle is under `pos`, if any (fade-in, fade-out, gain).
    fn audio_handle_at(&self, pos: Point, r: Rect, clip: &Clip, tl: Rect) -> Option<ClipPart> {
        let ClipContent::Audio(a) = &clip.content else {
            return None;
        };
        let g = self.audio_geo(r, clip, a, tl);
        let slop = |h: Rect| h.inflate(2.0, 2.0).contains(pos);
        if slop(g.fade_in) {
            Some(ClipPart::FadeIn)
        } else if slop(g.fade_out) {
            Some(ClipPart::FadeOut)
        } else if g.gain.is_some_and(|h| h.inflate(0.0, 2.0).contains(pos)) {
            Some(ClipPart::Gain)
        } else {
            None
        }
    }

    /// Paints the waveform, fades, gain line and handles of an audio clip.
    #[allow(clippy::too_many_arguments, reason = "painting inputs")]
    fn paint_audio(
        &self,
        c: &mut dyn Canvas,
        r: Rect,
        vis: Rect,
        body: Rect,
        clip: &Clip,
        a: &AudioClipContent,
        accent: Color,
        muted: bool,
        tl: Rect,
    ) {
        let st = &self.st;
        let g = self.audio_geo(r, clip, a, tl);
        let (top, bottom) = value_range(r);
        self.paint_audio_wave(c, vis, body, clip, a, accent, muted, tl, &g);
        let passes = audio_loop_passes(clip);
        if passes.len() > 1 {
            // Each repetition plays with its own fades, as it sounds.
            for &(start, length) in &passes {
                let x0 = self.x_of_tick(start as f64);
                let x1 = self.x_of_tick((start + length) as f64);
                if x1 < tl.x0 || x0 > tl.x1 {
                    continue;
                }
                let start_frame = self.tempo.frame_at_tick(start as f64, g.rate);
                let end_frame = self.tempo.frame_at_tick((start + length) as f64, g.rate);
                let frames = (end_frame - start_frame).max(0.0) as u64;
                let fx = |f: u64| {
                    self.x_of_tick(self.tempo.tick_at_frame(start_frame + f as f64, g.rate))
                };
                let (fin, fout) = (a.fade_in.min(frames), a.fade_out.min(frames));
                if fin > 0 {
                    let (path, line) = fade_paths(x0, fx(fin), top, bottom, a.fade_curve, true);
                    c.fill_with(path, st.fade_shade);
                    c.stroke(
                        &line.into(),
                        &Stroke::new(1.0),
                        &st.base.text.with_alpha(0.7).into(),
                    );
                }
                if fout > 0 {
                    let (path, line) =
                        fade_paths(fx(frames - fout), x1, top, bottom, a.out_curve(), false);
                    c.fill_with(path, st.fade_shade);
                    c.stroke(
                        &line.into(),
                        &Stroke::new(1.0),
                        &st.base.text.with_alpha(0.7).into(),
                    );
                }
            }
        } else {
            if a.fade_in > 0 && g.fade_in_x > r.x0 {
                let (path, line) = fade_paths(r.x0, g.fade_in_x, top, bottom, a.fade_curve, true);
                c.fill_with(path, st.fade_shade);
                c.stroke(
                    &line.into(),
                    &Stroke::new(1.0),
                    &st.base.text.with_alpha(0.7).into(),
                );
            }
            if a.fade_out > 0 && g.fade_out_x < r.x1 {
                let (path, line) =
                    fade_paths(g.fade_out_x, r.x1, top, bottom, a.out_curve(), false);
                c.fill_with(path, st.fade_shade);
                c.stroke(
                    &line.into(),
                    &Stroke::new(1.0),
                    &st.base.text.with_alpha(0.7).into(),
                );
            }
        }
        if clip.id == FROZEN_CLIP {
            // A render has no fades, gain or envelope to grab.
            return;
        }
        self.paint_audio_edits(c, r, vis, clip, a, &g);
        let hover = match &self.hover {
            Some(Hit::Clip { id, part, .. }) if *id == clip.id => Some(*part),
            _ => None,
        };
        let lit = |part: ClipPart| {
            if hover == Some(part) {
                st.selection
            } else {
                st.handle.with_alpha(0.85)
            }
        };
        let gy = crate::paint::snap_hairline(g.gain_y, self.scale);
        sp::line(c, vis.x0, gy, vis.x1, gy, st.gain_line.with_alpha(0.55));
        if let Some(h) = g.gain {
            let shape = RoundedRect::from_rect(h, 2.0);
            let col = if hover == Some(ClipPart::Gain) {
                st.handle
            } else {
                st.gain_line
            };
            c.fill_with(shape, col.with_alpha(0.9));
            c.stroke_with(shape, 1.0, st.base.plate);
        }
        for (rect, part) in [
            (g.fade_in, ClipPart::FadeIn),
            (g.fade_out, ClipPart::FadeOut),
        ] {
            let mut tri = BezPath::new();
            let (l, rr, t, b) = (rect.x0, rect.x1, rect.y0, rect.y1);
            if part == ClipPart::FadeIn {
                tri.move_to(pt(l, b));
                tri.line_to(pt(rr, t));
                tri.line_to(pt(rr, b));
            } else {
                tri.move_to(pt(l, t));
                tri.line_to(pt(rr, b));
                tri.line_to(pt(l, b));
            }
            tri.close_path();
            c.fill_with(tri, lit(part));
        }
    }

    /// Paints the waveform of an audio clip (or of a take of a comp row) inside `body`. A looped
    /// clip is painted as it plays: every repetition as a clip of its own that starts at the
    /// repetition start and plays the asset again from its source offset.
    #[allow(clippy::too_many_arguments, reason = "painting inputs")]
    fn paint_audio_wave(
        &self,
        c: &mut dyn Canvas,
        vis: Rect,
        body: Rect,
        clip: &Clip,
        a: &AudioClipContent,
        accent: Color,
        muted: bool,
        tl: Rect,
        g: &AudioGeo,
    ) {
        let passes = audio_loop_passes(clip);
        if passes.len() <= 1 {
            self.paint_audio_pass(c, vis, body, clip, a, accent, muted, tl, g);
            return;
        }
        for (start, length) in passes {
            let x0 = self.x_of_tick(start as f64).max(vis.x0);
            let x1 = self.x_of_tick((start + length) as f64).min(vis.x1);
            if x1 <= x0 || x1 < tl.x0 || x0 > tl.x1 {
                continue;
            }
            let mut piece = clip.clone();
            piece.start = start;
            piece.length = length;
            piece.loop_length = None;
            let pass_geo = AudioGeo {
                start_frame: self.tempo.frame_at_tick(start as f64, g.rate),
                ..*g
            };
            let pass_vis = Rect::new(x0, vis.y0, x1, vis.y1);
            let pass_body = Rect::new(x0, body.y0, x1, body.y1);
            self.paint_audio_pass(
                c, pass_vis, pass_body, &piece, a, accent, muted, tl, &pass_geo,
            );
        }
    }

    /// Paints the waveform of one pass of an audio clip inside `body`: the part of the asset
    /// the clip plays, its end, and the placeholder when the peaks are missing.
    #[allow(clippy::too_many_arguments, reason = "painting inputs")]
    fn paint_audio_pass(
        &self,
        c: &mut dyn Canvas,
        vis: Rect,
        body: Rect,
        clip: &Clip,
        a: &AudioClipContent,
        accent: Color,
        muted: bool,
        tl: Rect,
        g: &AudioGeo,
    ) {
        let st = &self.st;
        let meta = self.assets.get(&a.asset);
        let x_start = vis.x0.max(tl.x0).floor();
        let x_end = vis.x1.min(tl.x1).ceil();
        // Source frame under a logical x: the offset plus the real time since the clip start.
        let clip_len = self.clip_frames(clip, g.rate) as f64;
        let source = |x: f64| {
            let forward = if a.warp.enabled {
                audio::warped_source(
                    &a.warp,
                    g.rate,
                    clip.start,
                    a.source_offset,
                    self.tick_of_x(x),
                )
            } else {
                audio::source_frame(
                    &self.tempo,
                    g.rate,
                    clip.start,
                    a.source_offset,
                    self.tick_of_x(x),
                )
            };
            if a.reverse {
                // Reversed: the clip plays its span of the asset from the top down.
                2.0 * a.source_offset as f64 + clip_len - forward
            } else {
                forward
            }
        };
        if let Some(meta) = meta {
            if a.reverse {
                // Silent until the playback reaches the end of the asset.
                let silent = (a.source_offset as f64 + clip_len - meta.frames as f64).max(0.0);
                let end_x =
                    self.x_of_tick(self.tempo.tick_at_frame(g.start_frame + silent, g.rate));
                if end_x > vis.x0 {
                    let empty = Rect::new(vis.x0, body.y0, end_x.min(vis.x1), body.y1);
                    c.fill_with(empty, st.outside);
                }
            } else {
                let end_x = self.x_of_tick(if a.warp.enabled {
                    audio::warped_tick(
                        &a.warp,
                        g.rate,
                        clip.start,
                        a.source_offset,
                        meta.frames as f64,
                    )
                } else {
                    self.tempo.tick_at_frame(
                        g.start_frame + meta.frames.saturating_sub(a.source_offset) as f64,
                        g.rate,
                    )
                });
                if end_x < vis.x1 {
                    let empty = Rect::new(end_x.max(vis.x0), body.y0, vis.x1, body.y1);
                    c.fill_with(empty, st.outside);
                }
            }
            // The sound the clip plays: its own file, or the render of its ARA edit, which holds
            // source frames from `base` on.
            let played = self
                .played
                .get(&clip.id)
                .filter(|p| self.peaks.contains_key(&p.key));
            let (key, base, limit) = played.map_or((a.asset.as_str(), 0u64, meta.frames), |p| {
                (p.key.as_str(), p.base, p.frames)
            });
            let shift = base as f64;
            if let Some(peaks) = self.peaks.get(key) {
                let mid = (x_start + x_end) / 2.0;
                let fpp = (source(mid + 1.0) - source(mid)).abs().max(1e-4);
                let samples = self.samples.get(key).map(|s| &s[..]);
                let detail = WaveDetail::pick(peaks, samples, fpp);
                let gain = 10f64.powf(f64::from(a.gain_db) / 20.0);
                let wave = st.audio_wave(accent, muted);
                let bands = audio::channel_bands(body.y0 + 2.0, body.y1 - 2.0, detail.channels());
                let columns = ((x_end - x_start).max(0.0) as usize).min(MAX_COLUMNS);
                // A source frame back to its x: the inverse of `source`.
                let frame_x = |f: f64| {
                    if a.warp.enabled {
                        return self.x_of_tick(audio::warped_tick(
                            &a.warp,
                            g.rate,
                            clip.start,
                            a.source_offset,
                            f,
                        ));
                    }
                    let elapsed = if a.reverse {
                        a.source_offset as f64 + clip_len - f
                    } else {
                        f - a.source_offset as f64
                    };
                    self.x_of_tick(self.tempo.tick_at_frame(g.start_frame + elapsed, g.rate))
                };
                // The frames of the played sound: the source frames less where it starts.
                let source_played = |x: f64| source(x) - shift;
                let frame_x_played = |f: f64| frame_x(f + shift);
                for (ch, (cy, half)) in bands.into_iter().enumerate() {
                    let channel = WaveChannel {
                        detail,
                        ch,
                        cy,
                        half,
                        gain,
                        color: wave,
                        x_start,
                        columns,
                        line_x: (vis.x0, vis.x1),
                        limit,
                        frames_per_pixel: fpp,
                    };
                    paint_channel(c, &channel, &source_played, &frame_x_played);
                }
            } else {
                let text =
                    crate::paint::fit_label_raw(&meta.original_name, vis.width() - 12.0, 9.0);
                sp::label(
                    c,
                    &text,
                    vis.x0.max(tl.x0) + 6.0,
                    body.center().y + 3.0,
                    9.0,
                    st.base.text_muted,
                    Align::Start,
                );
            }
        } else {
            sp::label(
                c,
                "missing asset",
                vis.x0.max(tl.x0) + 6.0,
                body.center().y + 3.0,
                9.0,
                st.record,
                Align::Start,
            );
        }
    }

    #[allow(clippy::too_many_arguments, reason = "painting inputs")]
    fn paint_clip(
        &self,
        c: &mut dyn Canvas,
        r: Rect,
        clip: &Clip,
        accent: Color,
        name: &str,
        param: &ParamDescriptor,
        selected: bool,
        track_muted: bool,
        tl: Rect,
    ) {
        let st = &self.st;
        let muted = clip.muted || track_muted;
        // Keep huge clips inside a sane coordinate range.
        let vis = Rect::new(r.x0.max(tl.x0 - 4.0), r.y0, r.x1.min(tl.x1 + 4.0), r.y1);
        let shape = RoundedRect::from_rect(vis, 3.0);
        let fill = if matches!(clip.content, ClipContent::Audio(_)) {
            st.audio_body(accent, muted)
        } else {
            st.clip_body(accent, muted)
        };
        c.fill_with(shape, fill);
        c.push_clip(&shape.into());
        let hh = clip_header(clip, r);
        let stacked = hh == 0.0;
        if !stacked {
            let head = Rect::new(vis.x0, vis.y0, vis.x1, vis.y0 + hh);
            c.fill_with(head, st.clip_head(accent, muted).with_alpha(0.9));
        }
        let body = Rect::new(vis.x0, vis.y0 + hh, vis.x1, vis.y1);
        let windows = seq_edit::content_windows(clip);
        let light = mix(st.clip_head(accent, muted), st.base.text, 0.35);
        match &clip.content {
            ClipContent::Notes(notes) if !notes.is_empty() => {
                let lo = notes.iter().map(|n| n.key).min().unwrap_or(60);
                let hi = notes.iter().map(|n| n.key).max().unwrap_or(60);
                // Stacked bars use the played pitch range only; a clip with a header shows at
                // least an octave so a small clip does not stretch to fill the height.
                let span = if stacked {
                    f64::from(hi - lo) + 1.0
                } else {
                    f64::from(hi - lo).max(11.0) + 1.0
                };
                let lo = f64::from(lo) - ((span - 1.0) - f64::from(hi - lo)) / 2.0;
                let (y0, y1) = if stacked {
                    (body.y0 + 2.0, body.y1 - 2.0)
                } else {
                    (body.y0 + 3.0, body.y1 - 3.0)
                };
                let kh = ((y1 - y0) / span).max(1.5);
                for w in &windows {
                    let (wx0, wx1) = (
                        self.axis.tick_to_x(w.song_start),
                        self.axis.tick_to_x(w.song_end),
                    );
                    if wx1 < tl.x0 || wx0 > tl.x1 || wx1 - wx0 < 2.0 {
                        continue;
                    }
                    let len = w.song_end - w.song_start;
                    for n in notes {
                        if n.tick < w.content_start || n.tick >= w.content_start + len {
                            continue;
                        }
                        let s = w.song_start + n.tick - w.content_start;
                        let e = (s + n.length).min(w.song_end);
                        let x0 = self.axis.tick_to_x(s);
                        let x1 = self.axis.tick_to_x(e).max(x0 + 1.5);
                        if x1 < tl.x0 || x0 > tl.x1 {
                            continue;
                        }
                        let y = y1 - (f64::from(n.key) - lo + 1.0) * (y1 - y0) / span;
                        let h = if stacked {
                            kh.clamp(1.5, 5.0)
                        } else {
                            kh.clamp(2.5, 4.0)
                        };
                        c.fill_with(Rect::new(x0, y - h / 2.0, x1 - 0.5, y + h / 2.0), light);
                    }
                }
            }
            ClipContent::Automation(points) => {
                let (top, bottom) = value_range(r);
                let ny =
                    |v: f32| bottom - f64::from(seq_edit::value_to_norm(param, v)) * (bottom - top);
                let pattern = pattern_lane::is_pattern(param);
                if pattern {
                    self.paint_pattern_blocks(c, r, points, &windows, param, (accent, light), tl);
                }
                for w in windows.iter().filter(|_| !pattern) {
                    let (wx0, wx1) = (
                        self.axis.tick_to_x(w.song_start),
                        self.axis.tick_to_x(w.song_end),
                    );
                    if wx1 < tl.x0 || wx0 > tl.x1 || wx1 - wx0 < 1.0 {
                        continue;
                    }
                    let len = w.song_end - w.song_start;
                    let path = automation_path(
                        points,
                        w.content_start,
                        len,
                        |t| self.axis.tick_to_x(w.song_start + t - w.content_start),
                        &ny,
                    );
                    let Some(path) = path else { continue };
                    let mut fill = path.clone();
                    fill.line_to(pt(wx1, bottom));
                    fill.line_to(pt(wx0, bottom));
                    fill.close_path();
                    c.fill_with(fill, accent.with_alpha(0.16));
                    c.stroke(&path.into(), &Stroke::new(1.5), &light.into());
                }
                for (i, p) in self.point_positions_for(clip, r, param) {
                    if p.x < tl.x0 - 6.0 || p.x > tl.x1 + 6.0 {
                        continue;
                    }
                    let step = points.get(i).is_some_and(|ap| ap.curve == Curve::Step);
                    if step {
                        let q = Rect::from_center_size(p, (6.0, 6.0));
                        c.fill_with(q, light);
                        c.stroke_with(q, 1.0, st.base.plate);
                    } else {
                        c.fill_with(Circle::new(p, 3.2), light);
                        c.stroke_with(Circle::new(p, 3.2), 1.0, st.base.plate);
                    }
                }
            }
            ClipContent::Audio(a) => self.paint_audio(c, r, vis, body, clip, a, accent, muted, tl),
            ClipContent::Notes(_) => {}
        }
        for w in windows.iter().skip(1) {
            let x = crate::paint::snap_hairline(self.axis.tick_to_x(w.song_start), self.scale);
            if x > tl.x0 && x < tl.x1 {
                // A bevelled seam: a dark line with a light one beside it.
                sp::line(c, x, vis.y0, x, vis.y1, st.base.plate.with_alpha(0.7));
                sp::line(c, x + 1.0, vis.y0, x + 1.0, vis.y1, st.base.bevel_light);
                sp::line(c, x - 1.0, vis.y0, x - 1.0, vis.y1, st.base.bevel_dark);
                let mut notch = BezPath::new();
                notch.move_to(pt(x, vis.y0));
                notch.line_to(pt(x + 5.0, vis.y0));
                notch.line_to(pt(x, vis.y0 + 5.0));
                notch.close_path();
                c.fill_with(notch, st.base.plate);
            }
        }
        let frozen = clip.id == FROZEN_CLIP;
        let button = if frozen {
            None
        } else {
            mute_button_rect(r, tl, matches!(clip.content, ClipContent::Audio(_)))
        };
        if frozen && vis.width() > 34.0 {
            sp::snowflake(
                c,
                pt(vis.x0.max(tl.x0) + 9.0, vis.y0 + 6.5),
                3.5,
                st.base.plate,
            );
        }
        if vis.width() > 34.0 {
            // Audio clips keep the label clear of the fade-in handle.
            let x = vis.x0.max(tl.x0)
                + if frozen {
                    17.0
                } else if matches!(clip.content, ClipContent::Audio(_)) {
                    14.0
                } else {
                    4.0
                };
            let frozen_name;
            let label = match &clip.content {
                _ if clip.name.is_some() => clip.name.as_deref().unwrap_or(name),
                ClipContent::Automation(_) => param.name,
                ClipContent::Audio(_) if frozen => {
                    frozen_name = format!("{name} (frozen)");
                    &frozen_name
                }
                ClipContent::Notes(_) | ClipContent::Audio(_) => name,
            };
            // The chips: CALC while a render runs, the ARA marker and the plugin's state.
            let room = self.header_room(clip, r, tl);
            let (chips, right) = self.header_chips(clip, &room);
            self.paint_header_chips(c, clip, &chips);
            let text = fit_label(label, right - x - 4.0, 8.0);
            if stacked {
                // The name sits on the bars: small, with the plate colour behind it.
                let at = pt(x, vis.y0 + 7.5);
                c.text(
                    &TextRun::new(text.clone(), pt(at.x + 0.6, at.y + 0.6), 7.0, st.base.plate)
                        .weight(700),
                );
                c.text(&TextRun::new(text, at, 7.0, st.base.on_accent).weight(700));
            } else {
                c.text(
                    &TextRun::new(text, pt(x, vis.y0 + 9.0), 8.0, st.base.on_accent).weight(700),
                );
            }
        }
        if let Some(b) = button {
            let hover = matches!(
                &self.hover,
                Some(Hit::Clip { id, part: ClipPart::Mute, .. }) if *id == clip.id
            );
            self.paint_mute_button(c, b, clip.muted, hover);
        }
        if !frozen
            && self.loop_handle_shown(clip)
            && let Some(h) = loop_handle_rect(r, tl, clip)
        {
            let hover = matches!(
                &self.hover,
                Some(Hit::Clip { id, part: ClipPart::LoopHandle, .. }) if *id == clip.id
            );
            self.paint_loop_handle(c, h, clip.loop_length.is_some(), hover);
        }
        c.pop_clip();
        let (w, col) = if selected {
            (1.5, st.selection)
        } else if frozen {
            (1.0, ICE.with_alpha(0.85))
        } else {
            (1.0, st.base.bevel_dark)
        };
        c.stroke_with(RoundedRect::from_rect(vis, 3.0), w, col);
    }

    /// The loop handle: a bevelled plate with a loop glyph, lit while the clip loops.
    fn paint_loop_handle(&self, c: &mut dyn Canvas, h: Rect, on: bool, hover: bool) {
        let st = &self.st;
        let shape = RoundedRect::from_rect(h, 2.0);
        if on {
            c.fill_with(shape, st.base.highlight);
        } else {
            let a = if hover { 0.5 } else { 0.3 };
            c.fill_with(shape, st.base.plate.with_alpha(a));
        }
        sp::line(
            c,
            h.x0 + 1.0,
            h.y0 + 0.5,
            h.x1 - 1.0,
            h.y0 + 0.5,
            st.base.bevel_light,
        );
        sp::line(
            c,
            h.x0 + 1.0,
            h.y1 - 0.5,
            h.x1 - 1.0,
            h.y1 - 0.5,
            st.base.bevel_dark,
        );
        let ink = if on { st.base.on_accent } else { st.base.text };
        let centre = h.center();
        // A ring with an arrow head: the loop.
        c.stroke(
            &Circle::new(centre, 2.6).into(),
            &Stroke::new(1.1),
            &ink.with_alpha(0.9).into(),
        );
        let mut head = BezPath::new();
        head.move_to(pt(centre.x + 0.4, centre.y - 4.4));
        head.line_to(pt(centre.x + 3.4, centre.y - 2.6));
        head.line_to(pt(centre.x + 0.4, centre.y - 1.0));
        head.close_path();
        c.fill_with(head, ink.with_alpha(0.9));
    }

    /// The "M" toggle of a clip header: lit when the clip itself is muted.
    fn paint_mute_button(&self, c: &mut dyn Canvas, b: Rect, on: bool, hover: bool) {
        let st = &self.st;
        let shape = RoundedRect::from_rect(b, 2.0);
        if on {
            c.fill_with(shape, st.base.highlight);
        } else {
            let a = if hover { 0.45 } else { 0.22 };
            c.fill_with(shape, st.base.plate.with_alpha(a));
        }
        let ink = if on { st.base.on_accent } else { st.base.text };
        c.text(
            &TextRun::new(
                "M",
                pt(b.x0 + 2.2, b.y1 - 2.2),
                8.0,
                ink.with_alpha(if on { 1.0 } else { 0.8 }),
            )
            .weight(700),
        );
    }

    fn point_positions_for(
        &self,
        clip: &Clip,
        r: Rect,
        param: &ParamDescriptor,
    ) -> Vec<(usize, Point)> {
        let ClipContent::Automation(points) = &clip.content else {
            return Vec::new();
        };
        let (top, bottom) = value_range(r);
        let mut out = Vec::new();
        for w in seq_edit::content_windows(clip) {
            let len = w.song_end - w.song_start;
            for (i, ap) in points.iter().enumerate() {
                if ap.tick >= w.content_start && ap.tick < w.content_start + len {
                    let x = self
                        .axis
                        .tick_to_x(w.song_start + ap.tick - w.content_start);
                    let n = f64::from(seq_edit::value_to_norm(param, ap.value));
                    out.push((i, Point::new(x, bottom - n * (bottom - top))));
                }
            }
        }
        out
    }

    fn paint_hscroll(&self, c: &mut dyn Canvas) {
        let tr = self.hscroll_rect();
        sp::rect(c, tr, mix(self.st.ruler, self.st.background, 0.5));
        let active =
            matches!(self.drag, Drag::HScroll { .. }) || self.hover.as_ref() == Some(&Hit::HScroll);
        let t = if active { 0.9 } else { 0.55 };
        sp::rect(
            c,
            self.hscroll_thumb(),
            mix(self.st.separator, self.st.base.focus, t),
        );
    }

    fn paint_ruler(&self, c: &mut dyn Canvas) {
        let st = &self.st;
        let rr = self.ruler_rect();
        c.push_clip(&rr.into());
        sp::rect(c, rr, st.ruler);
        let labels = Rect::new(rr.x0, rr.y0, rr.x1, rr.y0 + LABEL_BAND);
        sp::ruler_labels(c, st, &self.axis, labels, &self.bars);
        self.paint_meter_tags(c);
        let band = Rect::new(rr.x0, rr.y0 + LABEL_BAND, rr.x1, rr.y1);
        sp::rect(c, band, mix(st.ruler, st.background, 0.5));
        let (a, z) = self.shown_loop();
        let on = self.song.loop_enabled;
        // The loop is the stretch between its flags, tinted over the whole ruler.
        let col = if on { st.loop_on } else { st.loop_off };
        let tint = Rect::new(self.axis.tick_to_x(a), rr.y0, self.axis.tick_to_x(z), rr.y1);
        sp::rect(c, tint, col.with_alpha(if on { 0.3 } else { 0.1 }));
        sp::line(c, rr.x0, band.y0 + 0.5, rr.x1, band.y0 + 0.5, st.separator);
        self.paint_flags(c, band);
        let x = self.axis.tick_to_x(self.playhead);
        let pc = if self.recording {
            st.record
        } else {
            st.playhead
        };
        let mut flag = BezPath::new();
        flag.move_to(pt(x - 5.0, rr.y1 - 7.0));
        flag.line_to(pt(x + 5.0, rr.y1 - 7.0));
        flag.line_to(pt(x, rr.y1));
        flag.close_path();
        c.fill_with(flag, pc);
        c.pop_clip();
    }

    /// The flags of the ruler: a line through the lower band for each of the loop's locators
    /// (L and R, in the loop's colour) and the song End (E), each with a flag carrying its
    /// letter that hangs from the line ([`Self::flags`]). A flag that is dragged is drawn where
    /// the pointer put it, and one that is hovered or dragged is lit.
    fn paint_flags(&self, c: &mut dyn Canvas, band: Rect) {
        let st = &self.st;
        let on = self.song.loop_enabled;
        let (a, z) = self.shown_loop();
        let flags = self.flags((a, z), self.shown_end());
        // The lines first, so a flag's body covers the line of another.
        for f in &flags {
            let col = self.flag_colour(f, on);
            let x = crate::paint::snap_hairline(f.x, self.scale);
            sp::line(c, x, band.y0 + 1.0, x, band.y1, col);
        }
        for f in flags.iter().rev() {
            let col = self.flag_colour(f, on);
            let x = crate::paint::snap_hairline(f.x, self.scale);
            let body = Flag { x, ..*f }.body(self.flag_top(f.row));
            c.fill_with(RoundedRect::from_rect(body, 2.0), col.with_alpha(0.85));
            sp::label(
                c,
                f.label(),
                body.center().x,
                body.center().y,
                8.0,
                st.background,
                Align::Center,
            );
        }
    }

    /// The colour of a flag: the End's, or the loop's (dim when the loop is off); lit while the
    /// flag is hovered or dragged.
    fn flag_colour(&self, f: &Flag, loop_on: bool) -> Color {
        let st = &self.st;
        let (base, lit) = match f.kind {
            FlagKind::End => (
                st.end_mark,
                matches!(self.drag, Drag::End { moved: true, .. })
                    || self.hover == Some(Hit::EndMark),
            ),
            kind => {
                let right = kind == FlagKind::Right;
                (
                    if loop_on { st.loop_on } else { st.loop_off },
                    matches!(&self.drag, Drag::LoopEdge { right: r, moved: true, .. } if *r == right)
                        || self.hover == Some(Hit::LoopEdge(right)),
                )
            }
        };
        if lit {
            mix(base, st.base.text, 0.35)
        } else {
            base
        }
    }

    /// The song End as shown: the dragged one while the flag is dragged, else the song's.
    fn shown_end(&self) -> i64 {
        match &self.drag {
            Drag::End {
                end, moved: true, ..
            } => *end,
            _ => self.song.end_tick(),
        }
    }

    fn paint_track_list(&self, c: &mut dyn Canvas, doc: &RackDoc) {
        let st = &self.st;
        let t = &st.base;
        let list = Rect::new(
            self.bounds.x0,
            self.lanes_top(),
            self.axis.x0,
            self.bounds.y1.max(self.lanes_top()),
        );
        c.push_clip(&list.into());
        sp::rect(c, list, st.header);
        for (row, rr) in self.visible_rows() {
            let hr = Rect::new(list.x0, rr.y0, list.x1, rr.y1);
            match &row.kind {
                RowKind::AddAudio => {
                    let r = hr.inset(-4.0);
                    c.stroke(
                        &RoundedRect::from_rect(r, 3.0).into(),
                        &Stroke::new(1.0).with_dashes(0.0, [3.0, 3.0]),
                        &t.text_muted.with_alpha(0.5).into(),
                    );
                    let col = if self.hover == Some(Hit::AddAudio) {
                        t.text
                    } else {
                        t.text_muted
                    };
                    sp::label(
                        c,
                        "+  Audio track",
                        r.x0 + 10.0,
                        r.center().y + 3.5,
                        9.5,
                        col,
                        Align::Start,
                    );
                }
                RowKind::AddTrack(d) => {
                    let r = hr.inset(-4.0);
                    c.stroke(
                        &RoundedRect::from_rect(r, 3.0).into(),
                        &Stroke::new(1.0).with_dashes(0.0, [3.0, 3.0]),
                        &t.text_muted.with_alpha(0.5).into(),
                    );
                    let name = sp::track_name(doc, d);
                    let hovered = self.hover == Some(Hit::AddTrack(d.clone()));
                    let col = if hovered { t.text } else { t.text_muted };
                    let text = fit_label(&format!("+  Track for {name}"), r.width() - 16.0, 9.5);
                    sp::label(
                        c,
                        &text,
                        r.x0 + 10.0,
                        r.center().y + 3.5,
                        9.5,
                        col,
                        Align::Start,
                    );
                }
                kind @ (RowKind::TakeGroup { .. } | RowKind::Take { .. }) => {
                    self.paint_take_header(c, kind, hr);
                }
                RowKind::Folder { group } => self.paint_folder_header(c, hr, *group),
                RowKind::Lane { track, lane } => {
                    let accent = self.track_accent(doc, *track);
                    if *lane == 0 {
                        self.paint_track_header(c, doc, hr, *track, accent);
                        self.paint_lane_chip(c, hr, *track);
                        self.paint_track_marks(c, hr, *track);
                    } else if self.is_extra_note_lane(*track, *lane) {
                        self.paint_note_lane_header(c, hr, *track, *lane, accent);
                    } else if self.is_lane_folded(*track, *lane) {
                        self.paint_folded_lane_header(c, hr, *track, *lane, accent);
                    } else {
                        sp::rect(c, hr, st.header_lane);
                        let x = hr.x0 + self.track_indent(*track);
                        sp::rect(
                            c,
                            Rect::new(x + 16.0, hr.y0 + 6.0, x + 18.0, hr.y1 - 6.0),
                            accent.with_alpha(0.7),
                        );
                        let p = self.param_of(*track, *lane);
                        let name_w = LANE_NAME_WIDTH - (x - hr.x0);
                        let name = crate::paint::fit_label_in(c, p.name, name_w, 10.0);
                        sp::label(c, &name, x + 26.0, hr.y0 + 21.0, 10.0, t.text, Align::Start);
                        let range = format!(
                            "{} – {}",
                            crate::widget::format_value(&p, p.min),
                            crate::widget::format_value(&p, p.max)
                        );
                        sp::label(
                            c,
                            &fit_label(&range, name_w, 8.0),
                            x + 26.0,
                            hr.y0 + 35.0,
                            8.0,
                            t.text_muted,
                            Align::Start,
                        );
                        self.paint_lane_buttons(c, hr, *track, *lane);
                        self.paint_lane_fold(c, hr, *track, *lane);
                        if self.is_followed(*track, *lane) {
                            c.stroke_with(
                                RoundedRect::from_rect(hr.inset(-1.5), 2.0),
                                1.5,
                                t.highlight,
                            );
                        }
                    }
                }
            }
            sp::line(c, hr.x0, hr.y1 - 0.5, hr.x1, hr.y1 - 0.5, st.separator);
            if let RowKind::Lane { track, lane: 0 } = row.kind {
                let active =
                    matches!(self.drag, Drag::Height) && self.th.drag_track() == Some(track);
                if active || self.hover == Some(Hit::TrackEdge(track)) {
                    sp::line(c, hr.x0, hr.y1 - 1.5, hr.x1, hr.y1 - 1.5, st.selection);
                }
            }
        }
        c.pop_clip();
    }

    /// The write mode and arm buttons of an automation lane header. An armed lane's button is
    /// lit with the record colour, and a red bar marks it while a take records.
    fn paint_lane_buttons(&self, c: &mut dyn Canvas, hr: Rect, track: usize, lane: usize) {
        let Some((device, param)) = self.lane_id(track, lane) else {
            return;
        };
        let st = &self.st;
        let t = &st.base;
        let armed = self.armed_lanes.contains(&(device.clone(), param.clone()));
        let hovered = |b| self.hover == Some(Hit::LaneButton(track, lane, b));
        let mode = self.song.write_mode(&device, &param);
        let mr = self.lane_button_rect(hr, track, lane, LaneButton::Mode);
        sp::button(c, st, mr, "", None, hovered(LaneButton::Mode));
        sp::label(
            c,
            mode_label(mode),
            mr.center().x,
            mr.center().y + 3.0,
            7.5,
            if armed { t.text } else { t.text_muted },
            Align::Center,
        );
        let ar = self.lane_button_rect(hr, track, lane, LaneButton::Arm);
        sp::button(
            c,
            st,
            ar,
            "W",
            armed.then_some(st.record),
            hovered(LaneButton::Arm),
        );
        if lane > 0 {
            let muted = self
                .song
                .tracks
                .get(track)
                .and_then(|t| t.lanes.get(lane))
                .is_some_and(|l| l.muted);
            let mr = self.lane_button_rect(hr, track, lane, LaneButton::Mute);
            sp::button(
                c,
                st,
                mr,
                "M",
                muted.then_some(st.mute),
                hovered(LaneButton::Mute),
            );
            let dr = self.lane_button_rect(hr, track, lane, LaneButton::Delete);
            sp::button(c, st, dr, "", None, hovered(LaneButton::Delete));
            let col = if hovered(LaneButton::Delete) {
                t.text
            } else {
                t.text_muted
            };
            let ctr = dr.center();
            for (a, b) in [((-3.0, -3.0), (3.0, 3.0)), ((-3.0, 3.0), (3.0, -3.0))] {
                c.stroke_with(
                    vello::kurbo::Line::new(
                        pt(ctr.x + a.0, ctr.y + a.1),
                        pt(ctr.x + b.0, ctr.y + b.1),
                    ),
                    1.4,
                    col,
                );
            }
        }
        if armed && self.recording {
            sp::rect(
                c,
                Rect::new(hr.x1 - 3.0, hr.y0 + 4.0, hr.x1 - 1.0, hr.y1 - 4.0),
                st.record,
            );
        }
    }

    fn paint_track_header(
        &self,
        c: &mut dyn Canvas,
        doc: &RackDoc,
        hr: Rect,
        track: usize,
        accent: Color,
    ) {
        let st = &self.st;
        let t = &st.base;
        let tr = &self.song.tracks[track];
        sp::rect(c, hr, st.header_track);
        sp::line(c, hr.x0, hr.y0 + 0.5, hr.x1, hr.y0 + 0.5, t.bevel_light);
        sp::rect(c, Rect::new(hr.x0, hr.y0, hr.x0 + 4.0, hr.y1), accent);
        // Expand chevron (dim when the track has no automation lanes).
        let er = self.track_button_rect(hr, track, TrackButton::Expand);
        let expanded = !self.collapsed.contains(&tr.device);
        let has_lanes = tr.lanes.len() > tr.stack_lane_count().max(1);
        let col = if has_lanes {
            t.text
        } else {
            t.text_muted.with_alpha(0.5)
        };
        let ctr = er.center();
        let mut chev = BezPath::new();
        if expanded {
            chev.move_to(pt(ctr.x - 4.0, ctr.y - 2.0));
            chev.line_to(pt(ctr.x + 4.0, ctr.y - 2.0));
            chev.line_to(pt(ctr.x, ctr.y + 3.0));
        } else {
            chev.move_to(pt(ctr.x - 2.0, ctr.y - 4.0));
            chev.line_to(pt(ctr.x + 3.0, ctr.y));
            chev.line_to(pt(ctr.x - 2.0, ctr.y + 4.0));
        }
        chev.close_path();
        c.fill_with(chev, col);
        let compact = hr.height() < COMPACT_BELOW;
        let frozen = tr.frozen.is_some();
        let name_width = self.track_name_width(hr, track);
        let name = crate::paint::fit_label_raw(&sp::track_name(doc, &tr.device), name_width, 11.5);
        let name_y = if compact {
            hr.y0 + hr.height() / 2.0 + 4.0
        } else {
            hr.y0 + 21.0
        };
        let name_x = hr.x0 + 30.0 + self.track_indent(track);
        c.text(&TextRun::new(name, pt(name_x, name_y), 11.5, t.text).weight(600));
        if frozen {
            // The ice mark after the name: the track plays its render.
            let x = name_x + name_width + 7.0;
            sp::snowflake(c, pt(x, name_y - 4.0), 5.0, ICE);
        }
        let hovered = |b| self.hover == Some(Hit::Button(track, b));
        let automation = tr.is_automation_only();
        // A mute or solo that comes from a folder shows dimmed on the track's own button.
        let by_folder = (
            self.song.muted_by_folder(&tr.device),
            self.song.soloed_by_folder(&tr.device),
        );
        for (b, label, on, lit) in [
            (TrackButton::Mute, "M", tr.muted, st.mute),
            (TrackButton::Solo, "S", tr.solo, st.solo),
            (TrackButton::Arm, "R", tr.armed, st.record),
        ] {
            if automation && b != TrackButton::Mute {
                continue;
            }
            let inherited = match b {
                TrackButton::Mute => by_folder.0,
                TrackButton::Solo => by_folder.1,
                _ => false,
            };
            let fill = if on {
                Some(lit)
            } else if inherited {
                Some(lit.with_alpha(0.4))
            } else {
                None
            };
            sp::button(
                c,
                st,
                self.track_button_rect(hr, track, b),
                label,
                fill,
                hovered(b),
            );
        }
        self.paint_track_meter(c, hr, track);
        if compact {
            return;
        }
        if automation {
            // The first lane's param and controls share the header's second line.
            let p = self.param_of(track, 0);
            let x = hr.x0 + 56.0 + self.track_indent(track);
            let name = crate::paint::fit_label_in(c, p.name, AUTOMATION_NAME_ROOM, 9.0);
            sp::label(c, &name, x, hr.y0 + 44.0, 9.0, t.text_muted, Align::Start);
            let ar = self.track_button_rect(hr, track, TrackButton::AddLane);
            sp::button(c, st, ar, "+", None, hovered(TrackButton::AddLane));
            self.paint_lane_buttons(c, hr, track, 0);
            return;
        }
        if !tr.is_audio() {
            // The master keyboard arrow: lit on the track the keyboard plays.
            let kr = self.track_button_rect(hr, track, TrackButton::Keys);
            let on = self.keys_track.as_ref() == Some(&tr.device);
            let hot = hovered(TrackButton::Keys) && self.keys_separated;
            sp::button(c, st, kr, "", on.then_some(t.highlight), hot);
            let ctr = kr.center();
            let mut arrow = BezPath::new();
            arrow.move_to(pt(ctr.x - 4.0, ctr.y - 4.0));
            arrow.line_to(pt(ctr.x + 4.0, ctr.y));
            arrow.line_to(pt(ctr.x - 4.0, ctr.y + 4.0));
            arrow.close_path();
            let col = if on {
                t.text
            } else if self.keys_separated {
                t.text_muted
            } else {
                t.text_muted.with_alpha(0.4)
            };
            c.fill_with(arrow, col);
            if !tr.controllers.is_empty() && button_shown(hr, TrackButton::Controllers) {
                // The CC badge: this track holds controller lanes of its own.
                let br = self.track_button_rect(hr, track, TrackButton::Controllers);
                sp::button(
                    c,
                    st,
                    br,
                    "CC",
                    Some(t.highlight),
                    hovered(TrackButton::Controllers),
                );
            }
        }
        if tr.is_audio() {
            let header = self.audio_header(&tr.device);
            let input = header.map_or(InputSel::Off, |h| h.input);
            let source = header.map_or(RecSource::Interface, |h| h.source);
            let ir = self.track_button_rect(hr, track, TrackButton::Input);
            sp::lcd(c, st, ir, hovered(TrackButton::Input).then_some(t.focus));
            // A strip shows with its name (`Channel: Bass`), the inputs by their number.
            let text = if source.is_strip() {
                self.rec_sources
                    .iter()
                    .find(|(s, _)| *s == source)
                    .map_or_else(
                        || audio::input_label(InputSel::Source(source)),
                        |(_, n)| n.clone(),
                    )
            } else {
                audio::input_label(input)
            };
            let label = fit_label(&text, ir.width() - 8.0, 9.0);
            sp::label(
                c,
                &label,
                ir.center().x,
                ir.center().y + 3.5,
                9.0,
                t.highlight,
                Align::Center,
            );
            let tr_on = self.tuner_tracks.contains(&tr.device);
            if button_shown(hr, TrackButton::Tuner) {
                let ur = self.button_rect(hr, TrackButton::Tuner);
                sp::button(
                    c,
                    st,
                    ur,
                    "",
                    tr_on.then_some(t.highlight),
                    hovered(TrackButton::Tuner),
                );
                sp::label(
                    c,
                    "TUNE",
                    ur.center().x,
                    ur.center().y + 3.0,
                    7.5,
                    if tr_on { t.text } else { t.text_muted },
                    Align::Center,
                );
            }
            let mode = header.map_or(MONITOR_AUTO, |h| h.monitor);
            let (text, lit) = match mode {
                0 => ("OFF", None),
                MONITOR_AUTO => ("AUTO", None),
                _ => ("ON", Some(st.record)),
            };
            let mr = self.button_rect(hr, TrackButton::Monitor);
            sp::button(c, st, mr, "", lit, hovered(TrackButton::Monitor));
            sp::label(
                c,
                text,
                mr.center().x,
                mr.center().y + 3.0,
                7.5,
                if lit.is_some() { t.text } else { t.text_muted },
                Align::Center,
            );
        } else {
            let ar = self.track_button_rect(hr, track, TrackButton::AddLane);
            sp::button(c, st, ar, "", None, hovered(TrackButton::AddLane));
            sp::label(
                c,
                "+ AUTO",
                ar.center().x,
                ar.center().y + 3.0,
                8.0,
                t.text_muted,
                Align::Center,
            );
        }
    }

    fn paint_corner(&self, c: &mut dyn Canvas) {
        let st = &self.st;
        let t = &st.base;
        let b = self.bounds;
        let r = Rect::new(b.x0, b.y0, self.axis.x0, self.ruler_bottom());
        sp::rect(c, r, st.header);
        c.text(
            &TextRun::new(
                if self.vp.snap_mode() == SnapMode::Relative {
                    "SNAP REL"
                } else {
                    "SNAP"
                },
                pt(r.x0 + 12.0, r.y0 + 21.0),
                8.0,
                t.text_muted,
            )
            .weight(700)
            .spacing(1.0),
        );
        let sr = self.snap_rect();
        sp::lcd(
            c,
            st,
            sr,
            (self.hover == Some(Hit::Snap)).then_some(t.focus),
        );
        sp::label(
            c,
            self.snap.label(),
            sr.center().x,
            sr.center().y + 3.5,
            9.5,
            t.highlight,
            Align::Center,
        );
        let shown = self.vp.shown_tool();
        for tool in Tool::ALL {
            let tr = self.tool_rect(tool);
            let active = tool == shown;
            sp::lcd(
                c,
                st,
                tr,
                (self.hover == Some(Hit::Tool(tool)) || active).then_some(if active {
                    t.highlight
                } else {
                    t.focus
                }),
            );
            // Measured: a font whose capitals are wide shrinks the label instead of clipping it.
            let (label, size) = crate::paint::fit_label_shrink(
                c,
                &crate::i18n::tr(tool.label()),
                tr.width() - 2.0,
                7.5,
                6.0,
                400,
            );
            sp::label(
                c,
                &label,
                tr.center().x,
                tr.center().y + 3.0,
                size,
                if active { t.highlight } else { t.text_muted },
                Align::Center,
            );
        }
        for button in CornerButton::ALL {
            let r = self.corner_button_rect(button);
            let (label, on) = match button {
                CornerButton::ClearMutes => ("M", self.song.tracks.iter().any(|t| t.muted)),
                CornerButton::ClearSolos => ("S", self.song.tracks.iter().any(|t| t.solo)),
                CornerButton::Quantize => ("QUANT", false),
                CornerButton::ManualRec => ("MAN REC", self.manual_rec),
            };
            let lit = match button {
                CornerButton::ClearMutes => st.mute,
                CornerButton::ClearSolos => st.solo,
                CornerButton::Quantize => st.loop_on,
                CornerButton::ManualRec => st.record,
            };
            let hover = self.hover == Some(Hit::CornerButton(button));
            sp::lcd(
                c,
                st,
                r,
                (hover || on).then_some(if on { lit } else { t.focus }),
            );
            sp::label(
                c,
                label,
                r.center().x,
                r.center().y + 2.5,
                7.0,
                if on { lit } else { t.text_muted },
                Align::Center,
            );
        }
    }
}

/// The snap a `sequencer.set_snap` argument names.
pub(crate) fn snap_from_arg(arg: &str) -> Option<Snap> {
    Some(match arg {
        "off" => Snap::Off,
        "bar" => Snap::Bar,
        "half" => Snap::Half,
        "beat" => Snap::Beat,
        "eighth" => Snap::Eighth,
        "sixteenth" => Snap::Sixteenth,
        "thirtysecond" => Snap::ThirtySecond,
        "sixtyfourth" => Snap::SixtyFourth,
        "onetwentyeighth" => Snap::OneTwentyEighth,
        "half_triplet" => Snap::HalfTriplet,
        "quarter_triplet" => Snap::QuarterTriplet,
        "eighth_triplet" => Snap::EighthTriplet,
        "sixteenth_triplet" => Snap::SixteenthTriplet,
        "thirtysecond_triplet" => Snap::ThirtySecondTriplet,
        "grid" => Snap::Grid,
        _ => return None,
    })
}

/// `AddClip` of an empty clip (notes, or automation in an automation lane).
fn new_clip_cmd(
    device: DeviceKey,
    lane: usize,
    automation: bool,
    start: i64,
    length: i64,
) -> UiAction {
    let content = if automation {
        ClipContent::Automation(Vec::new())
    } else {
        ClipContent::Notes(Vec::new().into())
    };
    song_cmd(SongCommand::AddClip {
        device,
        lane,
        clip: Clip {
            id: ClipId(0),
            start,
            length,
            offset: 0,
            loop_length: None,
            muted: false,
            scale: None,
            param_lanes: Vec::new(),
            midi: Default::default(),
            groove: None,
            follow_song_key: true,
            pattern_offset: 0,
            controllers: Vec::new(),
            name: None,
            color: None,
            grid: None,
            content,
        },
    })
}

fn paint_menu(c: &mut dyn Canvas, st: &SeqTheme, m: &Menu) {
    let t = &st.base;
    m.list.paint_frame(c, st);
    for i in m.list.visible() {
        let Some(rr) = m.row_rect(i) else { continue };
        if m.current == Some(i) {
            c.fill_with(
                RoundedRect::from_rect(rr, 3.0),
                st.selection.with_alpha(0.22),
            );
        }
        if m.list.hover == Some(i) {
            c.fill_with(RoundedRect::from_rect(rr, 3.0), t.browser_row);
        }
        let text = fit_label(&m.items[i].1, MENU_W - 24.0, 10.0);
        sp::label(
            c,
            &text,
            rr.x0 + 8.0,
            rr.y0 + 14.0,
            10.0,
            t.text,
            Align::Start,
        );
        if m.checked.get(i).copied().unwrap_or(false) {
            // The check mark at the right end of the row.
            let (x, y) = (rr.x1 - 14.0, rr.center().y);
            let mut tick = BezPath::new();
            tick.move_to(pt(x - 4.0, y));
            tick.line_to(pt(x - 1.0, y + 3.0));
            tick.line_to(pt(x + 4.5, y - 3.5));
            c.stroke(&tick.into(), &Stroke::new(1.6), &st.selection.into());
        }
    }
    m.list.paint_scrollbar(c, st);
}

/// The y range `(top, bottom)` for values inside an automation clip rectangle.
fn value_range(r: Rect) -> (f64, f64) {
    let (top, bottom) = (r.y0 + CLIP_HEADER + 4.0, r.y1 - 4.0);
    if bottom - top >= 4.0 {
        (top, bottom)
    } else {
        // A clip too short for the margins: a small range in the middle of the body.
        let mid = (r.y0 + CLIP_HEADER + r.y1) / 2.0;
        (mid - 2.0, mid + 2.0)
    }
}

/// Room for the name of an automation lane in its header, left of the write controls.
const LANE_NAME_WIDTH: f64 = 86.0;
/// The room of the parameter name on an automation track's second header line: from its start
/// (56 px after the indent) to the lane picker, which moves with the indent too, so the room
/// does not shrink in a folder.
const AUTOMATION_NAME_ROOM: f64 = 104.0 - 56.0 - 3.0;
// "Feedback" at 9 px (0.58 em a character, the widest estimate) fits, whatever the indent.
const _: () = assert!(AUTOMATION_NAME_ROOM >= 8.0 * 9.0 * 0.58);
/// The most a compact header (one line) moves its M, S and R buttons for the indent: the last
/// one ends 4 px inside the track list.
const COMPACT_SHIFT: f64 = 24.0;

/// The short label of a write mode on the lane header.
fn mode_label(mode: WriteMode) -> &'static str {
    match mode {
        WriteMode::Overwrite => "OVR",
        WriteMode::Touch => "TCH",
        WriteMode::Latch => "LTC",
    }
}

/// Whether a header control has room in the header row `row` (a short row drops the second
/// line of controls: the automation, input and monitor buttons).
fn button_shown(row: Rect, button: TrackButton) -> bool {
    row.height() >= COMPACT_BELOW
        || matches!(
            button,
            TrackButton::Expand | TrackButton::Mute | TrackButton::Solo | TrackButton::Arm
        )
}

/// The polyline of an automation window: content ticks `[c0, c0 + len)`, mapped with `x`
/// and `y`. `None` without points. A bent segment is drawn as a curve through sampled points.
fn automation_path(
    points: &[AutomationPoint],
    c0: i64,
    len: i64,
    x: impl Fn(i64) -> f64,
    y: &impl Fn(f32) -> f64,
) -> Option<BezPath> {
    let v0 = seq_edit::automation_value_at(points, c0)?;
    let mut path = BezPath::new();
    path.move_to(pt(x(c0), y(v0)));
    let end = c0 + len;
    let mut prev: Option<AutomationPoint> = points.iter().rev().find(|p| p.tick <= c0).copied();
    // Where the path is now (a tick), for the samples of a bent segment.
    let mut at = c0;
    let bend = |path: &mut BezPath, from: i64, to: i64| {
        const SAMPLES: i64 = 24;
        for i in 1..SAMPLES {
            let t = from + (to - from) * i / SAMPLES;
            if let Some(v) = seq_edit::automation_value_at(points, t) {
                path.line_to(pt(x(t), y(v)));
            }
        }
    };
    for p in points.iter().filter(|p| p.tick > c0 && p.tick < end) {
        if prev.is_some_and(|q| q.curve == Curve::Step) {
            path.line_to(pt(x(p.tick), y(prev.map_or(v0, |q| q.value))));
        } else if prev.is_some_and(|q| matches!(q.curve, Curve::Bend(_))) {
            bend(&mut path, at, p.tick);
        }
        path.line_to(pt(x(p.tick), y(p.value)));
        prev = Some(*p);
        at = p.tick;
    }
    let ve = if prev.is_some_and(|q| q.curve == Curve::Step) {
        prev.map_or(v0, |q| q.value)
    } else {
        if prev.is_some_and(|q| matches!(q.curve, Curve::Bend(_))) {
            bend(&mut path, at, end);
        }
        seq_edit::automation_value_at(points, end)?
    };
    path.line_to(pt(x(end), y(ve)));
    Some(path)
}

fn find_clip(song: &Song, id: ClipId) -> Option<(usize, usize, &Clip)> {
    for (ti, t) in song.tracks.iter().enumerate() {
        for (li, l) in t.lanes.iter().enumerate() {
            if let Some(c) = l.clips.iter().find(|c| c.id == id) {
                return Some((ti, li, c));
            }
        }
    }
    None
}

fn workflow_cmd(c: WorkflowCommand) -> UiAction {
    UiAction::Command(Command::Workflow(c))
}

/// The mute button of a clip header at the right end of the visible strip, `None` when the
/// clip is narrower than three buttons (it would cover the label and the edge handle).
fn mute_button_rect(r: Rect, tl: Rect, audio: bool) -> Option<Rect> {
    if r.height() < STACKED_BELOW {
        return None;
    }
    // Audio clips keep the top-right corner for the fade-out handle.
    let right = r.x1.min(tl.x1) - if audio { AUDIO_HANDLE_INSET } else { 0.0 };
    if r.width() < 3.0 * MUTE_BUTTON || right - r.x0.max(tl.x0) < 3.0 * MUTE_BUTTON {
        return None;
    }
    Some(Rect::new(
        right - 2.0 - MUTE_BUTTON,
        r.y0 + 1.0,
        right - 2.0,
        r.y0 + 1.0 + MUTE_BUTTON,
    ))
}

/// The height of the header of a clip drawn in `r`: none for a note clip of a track under 32 px,
/// which is drawn as stacked bars.
pub(crate) fn clip_header(clip: &Clip, r: Rect) -> f64 {
    if matches!(clip.content, ClipContent::Notes(_)) && r.height() < STACKED_BELOW {
        0.0
    } else {
        CLIP_HEADER
    }
}

fn mute_cmd(ids: Vec<ClipId>, muted: bool) -> UiAction {
    workflow_cmd(WorkflowCommand::SetClipsMuted { ids, muted })
}

fn song_cmd(c: SongCommand) -> UiAction {
    UiAction::Command(Command::Song(c))
}

fn audio_clip_cmd(
    c: &Clip,
    start: i64,
    length: i64,
    content: AudioClipContent,
    merge: u64,
) -> UiAction {
    song_cmd(SongCommand::SetAudioClip {
        id: c.id,
        start,
        length,
        muted: c.muted,
        content,
        merge: Some(merge),
    })
}

/// The command that resizes `clip` to `wanted` (length, loop length) and the geometry it leaves.
/// An audio clip's fades follow its length, and a reversed one moves its source offset with its
/// end and grows no further than its source.
fn resize_cmd(
    clip: &Clip,
    wanted: (i64, Option<i64>),
    min: i64,
    tempo: &TempoMap,
    assets: &BTreeMap<String, AssetMeta>,
    merge: u64,
) -> ((i64, Option<i64>), UiAction) {
    let mut new = wanted;
    let ClipContent::Audio(a) = &clip.content else {
        return (new, geometry_cmd(clip, clip.start, new.0, new.1, merge));
    };
    let rate = assets.get(&a.asset).map_or(DEFAULT_RATE, |m| m.sample_rate);
    let (length, content) =
        audio::resize_end_audio(tempo, rate, (clip.start, clip.length, a), new.0, min);
    new.0 = length;
    (new, audio_clip_cmd(clip, clip.start, new.0, content, merge))
}

fn geometry_cmd(
    c: &Clip,
    start: i64,
    length: i64,
    loop_length: Option<i64>,
    merge: u64,
) -> UiAction {
    if let ClipContent::Audio(content) = &c.content {
        return audio_clip_cmd(c, start, length, content.clone(), merge);
    }
    song_cmd(SongCommand::SetClipGeometry {
        id: c.id,
        start,
        length,
        offset: c.offset,
        loop_length,
        muted: c.muted,
        merge: Some(merge),
    })
}

fn content_cmd(id: ClipId, points: Vec<AutomationPoint>, merge: Option<u64>) -> UiAction {
    song_cmd(SongCommand::SetClipContent {
        id,
        content: ClipContent::Automation(points),
        merge,
    })
}

/// The passes of an audio clip as `(start tick, length in ticks)`, the way playback repeats it:
/// pass `k` of a clip looping every `n` ticks covers `[start + k * n, min(start + (k + 1) * n,
/// end))` and plays the asset again from the clip's source offset. One pass, the whole clip,
/// when the clip does not loop.
fn audio_loop_passes(clip: &Clip) -> Vec<(i64, i64)> {
    let end = clip.end();
    match clip.loop_length {
        Some(n) if n > 0 => {
            let mut out = Vec::new();
            let mut s = clip.start;
            while s < end {
                let e = (s + n).min(end);
                out.push((s, e - s));
                s = e;
            }
            out
        }
        _ => vec![(clip.start, clip.length)],
    }
}

/// Pixel geometry of an audio clip's handles and fade ends.
#[derive(Debug, Clone, Copy)]
struct AudioGeo {
    /// Frame rate of the clip's asset.
    rate: u32,
    /// Song frame of the clip start (fractional ticks are not rounded).
    start_frame: f64,
    /// x where the fade-in ends.
    fade_in_x: f64,
    /// x where the fade-out starts.
    fade_out_x: f64,
    /// y of the gain line.
    gain_y: f64,
    /// Fade-in handle.
    fade_in: Rect,
    /// Fade-out handle.
    fade_out: Rect,
    /// Gain handle (clips narrower than [`GAIN_MIN_WIDTH`] have none).
    gain: Option<Rect>,
}

/// The shaded area above a fade envelope and the envelope line, between `x_a` and `x_b`
/// (`top` = full gain, `bottom` = silence). `rising` for a fade-in, else a fade-out.
fn fade_paths(
    x_a: f64,
    x_b: f64,
    top: f64,
    bottom: f64,
    curve: FadeCurve,
    rising: bool,
) -> (BezPath, BezPath) {
    const STEPS: usize = 12;
    let gain = |t: f64| curve.eval(if rising { t } else { 1.0 - t });
    let point = |i: usize| {
        let t = i as f64 / STEPS as f64;
        pt(x_a + t * (x_b - x_a), bottom - gain(t) * (bottom - top))
    };
    let mut line = BezPath::new();
    line.move_to(point(0));
    for i in 1..=STEPS {
        line.line_to(point(i));
    }
    let mut shade = BezPath::new();
    shade.move_to(pt(x_a, top));
    shade.line_to(pt(x_b, top));
    for i in (0..=STEPS).rev() {
        shade.line_to(point(i));
    }
    shade.close_path();
    (shade, line)
}

#[cfg(test)]
mod loop_pass_tests {
    use super::*;

    fn clip(start: i64, length: i64, loop_length: Option<i64>) -> Clip {
        Clip {
            id: ClipId(1),
            start,
            length,
            offset: 0,
            loop_length,
            muted: false,
            scale: None,
            param_lanes: Vec::new(),
            midi: Default::default(),
            groove: None,
            follow_song_key: true,
            pattern_offset: 0,
            controllers: Vec::new(),
            name: None,
            color: None,
            grid: None,
            content: ClipContent::Notes(Vec::new().into()),
        }
    }

    #[test]
    fn a_clip_without_a_loop_is_one_pass() {
        assert_eq!(audio_loop_passes(&clip(100, 700, None)), [(100, 700)]);
    }

    #[test]
    fn a_loop_repeats_from_the_clip_start_and_cuts_the_last_pass() {
        // 2.5 repetitions: two full passes and a half one at the end.
        assert_eq!(
            audio_loop_passes(&clip(100, 500, Some(200))),
            [(100, 200), (300, 200), (500, 100)]
        );
        // A loop longer than the clip is one pass.
        assert_eq!(audio_loop_passes(&clip(0, 300, Some(900))), [(0, 300)]);
    }
}
