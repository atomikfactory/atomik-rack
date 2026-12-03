//! The tooltips of the arrangement: what the button under the pointer does.

use super::markers::ListHit;
use super::{
    ArrangementView, ClipPart, CornerButton, Drag, FolderButton, Hit, LaneButton, RowKind,
    TrackButton, mute_button_rect,
};
use crate::tooltip::Help;
use crate::viewport::Tool;
use vello::kurbo::{Point, Rect};

/// The help of a track header button.
fn track_button(b: TrackButton, rect: Rect) -> Help {
    let id = match b {
        TrackButton::Mute => "arrangement.track_mute",
        TrackButton::Solo => "arrangement.track_solo",
        TrackButton::Arm => "arrangement.track_arm",
        TrackButton::Expand => "arrangement.track_expand",
        TrackButton::AddLane => "arrangement.add_lane",
        TrackButton::Input => "arrangement.track_input",
        TrackButton::Monitor => "arrangement.track_monitor",
        TrackButton::Tuner => "arrangement.track_tuner",
        TrackButton::Controllers => "arrangement.track_controllers",
        TrackButton::Keys => "arrangement.track_keys",
    };
    let help = |text: &'static str| Help::new(rect, text).id(id);
    match b {
        TrackButton::Mute => help("Mute this track"),
        TrackButton::Solo => help("Solo this track: only soloed tracks are heard"),
        TrackButton::Arm => help("Arm this track for recording"),
        TrackButton::Expand => help("Show or hide the automation lanes of this track"),
        TrackButton::AddLane => help("Add an automation lane for a parameter"),
        TrackButton::Input => help("Choose the audio input this track records from"),
        TrackButton::Monitor => help("Input monitoring: click to cycle off, auto, on"),
        TrackButton::Tuner => help(
            "Tuner: show or hide this track's tuner, which reads the track's input (the track can be muted while it shows)",
        ),
        TrackButton::Controllers => help(
            "This track holds controller lanes of its own: click to edit them in the piano roll",
        ),
        TrackButton::Keys => help(
            "Master keyboard: the arrow marks the track the keyboard plays; in Separated mode click it to choose",
        ),
    }
}

/// The help of an automation or note lane header button.
fn lane_button(b: LaneButton, rect: Rect, note_lane: bool) -> Help {
    if b == LaneButton::Arm && note_lane {
        return Help::new(
            rect,
            "Arm this lane for recording: a note take is written to every armed lane of the track, an audio take to the first",
        )
        .with_command("sequencer.toggle_lane_record")
        .id("arrangement.lane_record");
    }
    let id = match b {
        LaneButton::Mute => "arrangement.lane_mute",
        LaneButton::Solo => "arrangement.lane_solo",
        LaneButton::Delete => "arrangement.lane_delete",
        LaneButton::Fold => "arrangement.lane_fold",
        LaneButton::Arm => "arrangement.lane_arm",
        LaneButton::Mode => "arrangement.lane_mode",
    };
    let help = |text: &'static str| Help::new(rect, text).id(id);
    match b {
        LaneButton::Mute => Help::new(
            rect,
            "Mute this lane (an automation lane holds the value its parameter has)",
        )
        .with_command("sequencer.toggle_lane_mute")
        .id(id),
        LaneButton::Solo => Help::new(
            rect,
            "Solo this lane: while a lane is soloed, only the soloed lanes of the track play",
        )
        .with_command("sequencer.toggle_lane_solo")
        .id(id),
        LaneButton::Delete => help("Delete this automation lane and its clips"),
        LaneButton::Fold => help("Fold the lane to a thin strip, or unfold it"),
        LaneButton::Arm => help("Arm this lane for automation recording"),
        LaneButton::Mode => help("Write mode: click to cycle overwrite, touch, latch"),
    }
}

/// The help of a corner button.
fn corner_button(b: CornerButton, rect: Rect) -> Help {
    let id = match b {
        CornerButton::ClearMutes => "arrangement.clear_mutes",
        CornerButton::ClearSolos => "arrangement.clear_solos",
        CornerButton::Quantize => "arrangement.quantize",
        CornerButton::ManualRec => "arrangement.manual_rec",
    };
    corner_help(b, rect).id(id)
}

fn corner_help(b: CornerButton, rect: Rect) -> Help {
    match b {
        CornerButton::ClearMutes => {
            Help::new(rect, "Clear every mute").with_command("sequencer.clear_mutes")
        }
        CornerButton::ClearSolos => {
            Help::new(rect, "Clear every solo").with_command("sequencer.clear_solos")
        }
        CornerButton::Quantize => Help::new(
            rect,
            "Quantize the selected clips with the quantize panel's last settings; right click for the panel",
        )
        .with_command("editor.quantize"),
        CornerButton::ManualRec => Help::new(
            rect,
            "Manual Rec: selecting a track no longer arms it; arm tracks with their R buttons",
        )
        .with_command("sequencer.manual_rec"),
    }
}

/// The help of a toolbar tool.
fn tool(t: Tool, rect: Rect) -> Help {
    let text = match t {
        Tool::Select => "Select tool: click to select, drag to move, resize or box select",
        Tool::Pencil => "Pencil tool: click to draw a clip or an automation point",
        Tool::Eraser => "Eraser tool: click a clip or a point to delete it",
        Tool::Razor => "Razor tool: click a clip to split it, or a take row to cut the comp there",
        Tool::Speaker => {
            "Speaker tool: press on an audio clip to hear it as it is in its file, release to stop"
        }
        Tool::Mute => "Mute tool: click a clip to mute or unmute it",
        Tool::Magnifier => {
            "Magnifier tool: click to zoom in, Shift-click to zoom out, drag to zoom to a rectangle"
        }
        Tool::Hand => "Hand tool: drag to scroll the view",
    };
    let id = match t {
        Tool::Select => "arrangement.tool_select",
        Tool::Pencil => "arrangement.tool_pencil",
        Tool::Eraser => "arrangement.tool_eraser",
        Tool::Razor => "arrangement.tool_razor",
        Tool::Speaker => "arrangement.tool_speaker",
        Tool::Mute => "arrangement.tool_mute",
        Tool::Magnifier => "arrangement.tool_magnifier",
        Tool::Hand => "arrangement.tool_hand",
    };
    Help::new(rect, text).with_command(t.command_id()).id(id)
}

impl ArrangementView {
    /// What the button under `pos` does, for its tooltip (`None` while a menu is open or a
    /// gesture runs, and away from any button).
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        if self.menu.is_some() || !matches!(self.drag, Drag::None) {
            return None;
        }
        if let Some(h) = self.insp_help(pos) {
            return Some(h);
        }
        if let Some(div) = self.divider_rect().filter(|d| d.contains(pos)) {
            return Some(
                Help::new(
                    div,
                    "Split divider: drag to share the height between the two views",
                )
                .with_command("view.toggle_split_arrangement")
                .id("arrangement.split_divider"),
            );
        }
        let rect_of =
            |track: usize, lane: usize| self.row_of(track, lane).map(|r| self.row_rect(r));
        let help = |rect: Rect, text: &'static str| Some(Help::new(rect, text));
        let hit = self.hit_base(pos);
        if let Some(h) = self.chip_help(&hit, pos) {
            return Some(h);
        }
        match hit {
            Hit::Snap => Some(
                Help::new(
                    self.snap_rect(),
                    "Snap grid: click to step to the next value, drag or scroll to choose",
                )
                .id("arrangement.snap"),
            ),
            Hit::Tool(t) => Some(tool(t, self.tool_rect(t))),
            Hit::Overview => Some(
                Help::new(
                    self.overview_rect(),
                    "Song overview: drag the frame to scroll, drag its edges to zoom, click to jump there",
                )
                .with_command("view.toggle_song_overview")
                .id("arrangement.overview"),
            ),
            Hit::VZoom(plus) => Some(
                Help::new(
                    self.vzoom_button_rect(plus),
                    if plus {
                        "Make the tracks taller"
                    } else {
                        "Make the tracks shorter"
                    },
                )
                .id(if plus {
                    "arrangement.vzoom_in"
                } else {
                    "arrangement.vzoom_out"
                }),
            ),
            Hit::CornerButton(b) => Some(corner_button(b, self.corner_button_rect(b))),
            Hit::Button(track, b) => {
                let rr = rect_of(track, 0)?;
                Some(track_button(b, self.track_button_rect(rr, track, b)))
            }
            Hit::TrackMeter(track) => self.meter_help(rect_of(track, 0)?, track),
            Hit::LaneButton(track, lane, b) => {
                let rr = rect_of(track, lane)?;
                let rect = if b == LaneButton::Mute && self.is_stack_lane(track, lane) {
                    let hr = Rect::new(self.bounds.x0, rr.y0, self.axis.x0, rr.y1);
                    self.lane_mute_rect(hr, lane)
                } else if b == LaneButton::Solo && self.is_stack_lane(track, lane) {
                    let hr = Rect::new(self.bounds.x0, rr.y0, self.axis.x0, rr.y1);
                    self.lane_solo_rect(hr, lane)
                } else if b == LaneButton::Arm && self.is_stack_lane(track, lane) {
                    let hr = Rect::new(self.bounds.x0, rr.y0, self.axis.x0, rr.y1);
                    self.lane_arm_rect(hr, track, lane)
                } else {
                    self.lane_button_rect(rr, track, lane, b)
                };
                Some(lane_button(b, rect, self.is_stack_lane(track, lane)))
            }
            Hit::FolderToggle(g) => {
                let rr = self.folder_row(g)?;
                help(
                    self.folder_chevron_rect(rr, g),
                    "Collapse or expand this folder",
                )
            }
            Hit::FolderButton(g, b) => {
                let rr = self.folder_row(g)?;
                let rect = self.button_rect(rr, super::organise::track_button(b));
                help(
                    rect,
                    match b {
                        FolderButton::Mute => "Mute every track of this folder",
                        FolderButton::Solo => "Solo every track of this folder",
                        FolderButton::Arm => "Arm every track of this folder for recording",
                    },
                )
            }
            Hit::FolderFader(g) => {
                let rr = self.folder_row(g)?;
                help(self.folder_fader_rect(rr, g)?, self.folder_fader_help(g)?)
            }
            Hit::AddTrack(device) => {
                let rr = self.add_track_row(&device)?;
                Some(
                    Help::new(
                        Rect::new(self.bounds.x0, rr.y0, self.axis.x0, rr.y1),
                        "Add a song track for this device",
                    )
                    .id("arrangement.add_track"),
                )
            }
            Hit::AddAudio => {
                let rr = self.add_audio_row()?;
                Some(
                    Help::new(
                        Rect::new(self.bounds.x0, rr.y0, self.axis.x0, rr.y1),
                        "Add an audio track",
                    )
                    .id("arrangement.add_audio"),
                )
            }
            Hit::TakeToggle(g) => {
                let rr = self.take_group_row(g)?;
                help(
                    self.group_toggle_rect(rr),
                    "Show or hide the takes of this group",
                )
            }
            Hit::TakeFlatten(g) => {
                let rr = self.take_group_row(g)?;
                help(
                    self.flatten_rect(rr),
                    "Keep what plays as plain clips and drop the takes",
                )
            }
            Hit::TakePick(g, i) => {
                let rr = self.take_row_rect(g, i)?;
                help(
                    Rect::new(self.bounds.x0, rr.y0, self.axis.x0, rr.y1),
                    "Play only this take",
                )
            }
            Hit::TakeDelete(g, i) => {
                let rr = self.take_row_rect(g, i)?;
                help(self.take_delete_rect(rr), "Delete this take")
            }
            Hit::Clip {
                id,
                part: ClipPart::Mute,
                ..
            } => {
                let r = self.clip_rect(id)?;
                let rect = mute_button_rect(r, self.timeline_rect(), self.is_audio(id))?;
                help(rect, "Mute this clip")
            }
            Hit::Panel(ListHit::AddMarker) => {
                help(self.list_add_marker_rect(), "Add a marker at the playhead")
            }
            Hit::Panel(ListHit::AddRange) => {
                help(self.list_add_range_rect(), "Add a range from the loop")
            }
            Hit::Panel(ListHit::Delete(sel)) => {
                help(self.list_delete_rect(sel)?, "Delete this marker or range")
            }
            _ => None,
        }
    }
}

impl ArrangementView {
    /// The rectangle of the row of kind `want`.
    fn row_where(&self, want: impl Fn(&RowKind) -> bool) -> Option<Rect> {
        self.rows
            .iter()
            .find(|r| want(&r.kind))
            .map(|r| self.row_rect(r))
    }

    fn folder_row(&self, group: u32) -> Option<Rect> {
        self.row_where(|k| matches!(k, RowKind::Folder { group: g } if *g == group))
    }

    fn add_track_row(&self, device: &atomik_model::DeviceKey) -> Option<Rect> {
        self.row_where(|k| matches!(k, RowKind::AddTrack(d) if d == device))
    }

    fn add_audio_row(&self) -> Option<Rect> {
        self.row_where(|k| matches!(k, RowKind::AddAudio))
    }

    fn take_group_row(&self, group: u32) -> Option<Rect> {
        self.row_where(|k| matches!(k, RowKind::TakeGroup { group: g, .. } if *g == group))
    }

    fn take_row_rect(&self, group: u32, take: usize) -> Option<Rect> {
        self.row_where(
            |k| matches!(k, RowKind::Take { group: g, take: t, .. } if *g == group && *t == take),
        )
    }
}
