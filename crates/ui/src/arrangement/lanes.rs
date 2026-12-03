//! Note lanes in the [`ArrangementView`]: a track holds one or more note lanes that feed its
//! device together (`atomik_model::Lane`, `Track::note_lanes`).
//!
//! * **Rows.** Note lane 0 is the track's header row, followed by its take rows. Each further
//!   note lane has a row of the same height with its own take rows, and stays when the track
//!   collapses (only the automation lanes fold away). The automation lanes come last.
//! * **Headers.** A lane from 1 on has a header with its label and an M button (`SetLaneMuted`).
//!   With more than one lane, the header of lane 0 gets a small chip with the same two controls
//!   on the second line, hidden when the row is [`COMPACT_BELOW`] short. A muted lane's clips are
//!   painted like the clips of a muted track.
//! * **Solo and colour.** An S button beside M solos the lane (`SetLaneSolo`; lane 0's chip has
//!   no S: the chip is 40 px wide on the line that holds the track's own M, S and R buttons, so
//!   a third control would shrink its label below legibility and an S next to the track's S
//!   would read as a second track solo; use Solo Lane in the menu): while a lane is
//!   soloed only the soloed lanes of the track play, and the clips of the others are painted like
//!   a muted lane's. `sequencer.toggle_lane_solo` does the same for the selected lane, and
//!   `sequencer.lane_color` (a palette name, or `track`) gives it a colour of its own for its
//!   clips and its header bar (`SetLaneColor`); a clip's own colour still wins.
//! * **Recording to several lanes.** `sequencer.toggle_lane_record` (Record to Lane in the track
//!   header menu) arms the selected lane to record together with the other armed lanes of its
//!   track ([`ArrangementView::take_lanes`]): a record dot on the header (the chip of lane 0
//!   gets a record-coloured outline), and a take is written to each armed lane. The dot is a
//!   ring on an unarmed lane and a click on it arms or disarms the lane (`LaneButton::Arm`; lane
//!   0's chip has no room for one: use the menu item). With none armed
//!   the take goes to the selected lane as before. Armed lanes are view state, not saved.
//! * **The selected lane** ([`ArrangementView::record_lane`]) is the lane a click on its header,
//!   on its empty part or on one of its clips picks. It is where a recording, a paste and an
//!   import land, and what the lane commands act on. It is view state, not saved, and it is
//!   clamped when lanes go away.
//! * **Rename.** A double-click on a lane's label, or `sequencer.rename_note_lane`, types the
//!   name in place with the editor of the folder names; Enter commits (`RenameLane`, a blank
//!   name puts the default back) and Escape cancels.

use super::{ArrangementView, COMPACT_BELOW, Hit, LaneButton, TRACK_LIST_WIDTH, song_cmd};
use crate::action::UiAction;
use crate::canvas::{Align, Canvas, CanvasExt};
use crate::event::{Modifiers, PointerButton};
use crate::keymap::CommandOutcome;
use crate::paint::fit_label;
use crate::seq_paint as sp;
use atomik_model::{
    ClipContent, ClipId, Command, DeviceKey, LaneKind, LaneSplit, MAX_LANE_NAME_CHARS,
    MAX_NOTE_LANES, SongCommand, SplitBy, WorkflowCommand,
};
use std::collections::BTreeSet;
use vello::kurbo::{Point, Rect, RoundedRect};

/// What the track header menu needs to know about the selected lane.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaneMenu {
    /// A note lane can be added to the selected track.
    pub can_add: bool,
    /// The selected lane can be renamed.
    pub can_rename: bool,
    /// The selected lane is a note lane (not a lane of an audio track): the split and groove
    /// items work on it.
    pub notes: bool,
    /// Lane Colour works: the selected lane can be renamed, or several tracks are selected
    /// (every note lane of each takes the colour).
    pub can_color: bool,
    /// The selected lane can be deleted (the track has more than one note lane).
    pub can_delete: bool,
    /// The selected lane is muted (the Mute item is checked).
    pub muted: bool,
    /// The selected lane is soloed (the Solo item is checked).
    pub soloed: bool,
    /// The selected lane is armed to record with other lanes (the Record to Lane item is
    /// checked).
    pub recording: bool,
    /// The split rule of the selected track's armed lanes, if it has one.
    pub split: Option<LaneSplit>,
    /// A selected track has several note lanes that can merge onto its top lane.
    pub can_merge: bool,
    /// One note clip with several pitches is selected, so it can explode into lanes.
    pub can_explode: bool,
    /// An automation lane header was pressed last: the lane items below act on it.
    pub automation: bool,
    /// That automation lane is muted (the Mute Automation Lane item is checked).
    pub automation_muted: bool,
    /// That automation lane has a static value (Clear Static Value is on).
    pub automation_static: bool,
}

impl ArrangementView {
    /// The note lane of `device`'s track that recordings, pastes and imports land on: the lane
    /// last picked, kept within the lanes that exist, 0 without a pick.
    pub fn record_lane(&self, device: &DeviceKey) -> usize {
        let Some(t) = self.song.track(device) else {
            return 0;
        };
        let last = t.stack_lane_count().saturating_sub(1);
        self.note_lane_sel.get(device).map_or(0, |l| (*l).min(last))
    }

    /// The note lanes a recording on `device`'s track goes to, ascending: the lanes armed with
    /// `sequencer.toggle_lane_record` (a take is written to each of them), or the selected
    /// lane when none is.
    pub fn take_lanes(&self, device: &DeviceKey) -> Vec<usize> {
        match self.note_lane_rec.get(device) {
            Some(set) if !set.is_empty() => set.iter().copied().collect(),
            _ => vec![self.record_lane(device)],
        }
    }

    /// The rule that splits a take between the two armed lanes of `device`'s track, if one is
    /// set: it is saved with the song ([`atomik_model::Track::lane_split`]). It only takes
    /// effect while exactly two of the track's lanes are armed ([`Self::take_split`]).
    pub fn lane_split(&self, device: &DeviceKey) -> Option<LaneSplit> {
        self.song.track(device)?.lane_split
    }

    /// The split a take of `device`'s track is written with: the track's rule when exactly two
    /// lanes are armed, else none (every armed lane gets the whole take).
    pub fn take_split(&self, device: &DeviceKey) -> Option<LaneSplit> {
        let armed = self.note_lane_rec.get(device)?;
        (armed.len() == 2)
            .then(|| self.lane_split(device))
            .flatten()
    }

    /// `sequencer.lane_split` on the selected track: `off`, `by_key` or `by_velocity` set the rule
    /// (at its default point), `lower` and `raise` move the point of the rule (a semitone for a
    /// key, 8 for a velocity; a track without a rule gets a key split first). The rule is saved
    /// with the song: one undo step (`SetLaneSplit`).
    pub(super) fn lane_split_command(&mut self, arg: Option<&str>) -> CommandOutcome {
        let Some(device) = self.selected_lane().map(|(d, _)| d.clone()) else {
            return CommandOutcome::Declined;
        };
        let ok = self
            .song
            .track(&device)
            .is_some_and(|t| t.frozen.is_none() && t.note_lane_count() > 1);
        if !ok {
            return CommandOutcome::Declined;
        }
        let current = self.lane_split(&device);
        let next = match arg {
            Some("off") => None,
            Some("by_key") => Some(LaneSplit::new(SplitBy::Key)),
            Some("by_velocity") => Some(LaneSplit::new(SplitBy::Velocity)),
            Some(dir @ ("lower" | "raise")) => {
                let base = current.unwrap_or_else(|| LaneSplit::new(SplitBy::Key));
                let step = if dir == "raise" {
                    base.step()
                } else {
                    -base.step()
                };
                Some(base.stepped(step))
            }
            _ => return CommandOutcome::Declined,
        };
        if next == current {
            return CommandOutcome::Handled(Vec::new());
        }
        CommandOutcome::Handled(vec![song_cmd(SongCommand::SetLaneSplit {
            device,
            split: next,
        })])
    }

    /// Whether note lane `lane` of `device`'s track is armed to record with its siblings.
    pub fn lane_armed_for_record(&self, device: &DeviceKey, lane: usize) -> bool {
        self.note_lane_rec
            .get(device)
            .is_some_and(|set| set.contains(&lane))
    }

    /// Arms note lane `lane` of `device`'s track for recording, or disarms it. False when it
    /// is not a note lane of an unfrozen track.
    pub fn toggle_lane_record(&mut self, device: &DeviceKey, lane: usize) -> bool {
        let ok = self
            .song
            .track(device)
            .is_some_and(|t| t.is_stack_lane(lane) && t.frozen.is_none());
        if !ok {
            return false;
        }
        let set = self.note_lane_rec.entry(device.clone()).or_default();
        if !set.remove(&lane) {
            set.insert(lane);
        }
        if set.is_empty() {
            self.note_lane_rec.remove(device);
        }
        self.repaint = true;
        true
    }

    /// The selected track and its selected note lane, if a track is selected.
    pub fn selected_lane(&self) -> Option<(&DeviceKey, usize)> {
        let d = self.selected_track.as_ref()?;
        self.song.track(d)?;
        Some((d, self.record_lane(d)))
    }

    /// Picks note lane `lane` of `device`'s track as its selected lane (view state).
    pub fn set_selected_lane(&mut self, device: &DeviceKey, lane: usize) {
        let ok = self
            .song
            .track(device)
            .is_some_and(|t| t.is_stack_lane(lane));
        if ok && self.note_lane_sel.get(device) != Some(&lane) {
            self.note_lane_sel.insert(device.clone(), lane);
            self.repaint = true;
        }
    }

    /// A click on empty automation lane space with the Select tool: the lane is picked (the lane
    /// items of the track menu act on it) and its track is selected; the clips and points
    /// selected before are let go.
    pub(super) fn select_lane(&mut self, device: &DeviceKey, lane: usize) {
        let Some(track) = self.song.tracks.iter().position(|t| &t.device == device) else {
            return;
        };
        self.set_selected_track(Some(device.clone()));
        self.picked_note_lane = None;
        self.picked_lane = self.lane_id(track, lane);
    }

    /// Picks the lane of a row of track `track` when it is a note lane.
    pub(super) fn pick_note_lane(&mut self, track: usize, lane: usize) {
        if let Some(d) = self.song.tracks.get(track).map(|t| t.device.clone()) {
            self.set_selected_lane(&d, lane);
        }
    }

    /// Drops the picks of tracks that are gone and keeps the others inside their lanes.
    pub(super) fn lanes_sync(&mut self) {
        let song = &self.song;
        self.note_lane_sel.retain(|d, _| song.track(d).is_some());
        for (d, lane) in &mut self.note_lane_sel {
            let last = song
                .track(d)
                .map_or(0, |t| t.stack_lane_count().saturating_sub(1));
            *lane = (*lane).min(last);
        }
        // Armed lanes follow their lanes: gone tracks and lanes that stopped being note lanes
        // (a delete, a merge, a freeze) drop out.
        let before: usize = self.note_lane_rec.values().map(BTreeSet::len).sum();
        self.note_lane_rec.retain(|d, set| {
            match song.track(d) {
                Some(t) if t.frozen.is_none() => set.retain(|l| t.is_stack_lane(*l)),
                _ => set.clear(),
            }
            !set.is_empty()
        });
        let after: usize = self.note_lane_rec.values().map(BTreeSet::len).sum();
        if before != after {
            self.repaint = true;
        }
    }

    /// The colour command of the selected note lane: `sequencer.lane_color` with a palette name
    /// (`track` goes back to the track's colour).
    ///
    /// With several tracks selected it colours all of them in one step: every note lane of each
    /// takes the colour, and a track without note lanes (audio, automation only) takes it as its
    /// track colour, like `sequencer.track_color`.
    pub(super) fn lane_color_command(&self, arg: Option<&str>) -> CommandOutcome {
        if self.multi_track_selection() {
            return self.lane_color_selection(arg);
        }
        let Some((device, lane)) = self.selected_lane().map(|(d, l)| (d.clone(), l)) else {
            return CommandOutcome::Declined;
        };
        let color = match arg {
            Some("track") => None,
            Some(name) => match crate::marker_edit::palette_color(name) {
                Some(Some(rgb)) => Some(rgb),
                _ => return CommandOutcome::Declined,
            },
            None => return CommandOutcome::Declined,
        };
        let ok = self
            .song
            .track(&device)
            .is_some_and(|t| t.is_stack_lane(lane) && t.frozen.is_none());
        if !ok {
            return CommandOutcome::Declined;
        }
        CommandOutcome::Handled(vec![song_cmd(SongCommand::SetLaneColor {
            device,
            lane,
            color,
        })])
    }

    /// Whether two or more tracks are selected (a selected folder is not a track selection).
    pub(super) fn multi_track_selection(&self) -> bool {
        self.og.group.is_none() && self.selected_tracks().len() > 1
    }

    /// The colour of a `sequencer.lane_color` argument: `Some(None)` is the track's colour.
    fn lane_color_arg(arg: Option<&str>) -> Option<Option<[u8; 3]>> {
        match arg? {
            "track" => Some(None),
            name => match crate::marker_edit::palette_color(name) {
                Some(Some(rgb)) => Some(Some(rgb)),
                _ => None,
            },
        }
    }

    /// Lane Colour on several selected tracks: one batch, one undo step.
    fn lane_color_selection(&self, arg: Option<&str>) -> CommandOutcome {
        let Some(color) = Self::lane_color_arg(arg) else {
            return CommandOutcome::Declined;
        };
        let mut commands = Vec::new();
        for device in self.selected_tracks() {
            let Some(t) = self.song.track(&device) else {
                continue;
            };
            if t.note_lane_count() == 0 {
                commands.push(Command::Song(SongCommand::SetTrackColor {
                    device: device.clone(),
                    color,
                }));
                commands.push(Command::SetColor { key: device, color });
                continue;
            }
            if t.frozen.is_some() {
                continue;
            }
            // A lane that has the colour already is left out: the command would be refused.
            for lane in
                (0..t.lanes.len()).filter(|l| t.is_stack_lane(*l) && t.lanes[*l].color != color)
            {
                commands.push(Command::Song(SongCommand::SetLaneColor {
                    device: device.clone(),
                    lane,
                    color,
                }));
            }
        }
        if commands.is_empty() {
            return CommandOutcome::Declined;
        }
        CommandOutcome::Handled(vec![UiAction::Command(Command::Batch(commands))])
    }

    /// Whether row `lane` of track `track` is a note lane after the first (it has a header of
    /// its own).
    pub(super) fn is_extra_note_lane(&self, track: usize, lane: usize) -> bool {
        lane > 0 && self.is_stack_lane(track, lane)
    }

    /// Whether lane `lane` of track `track` is a note lane, or a lane of an audio track: the
    /// lanes that have a header with M, S and a record dot, and a name and a colour of their own.
    pub(super) fn is_stack_lane(&self, track: usize, lane: usize) -> bool {
        self.song
            .tracks
            .get(track)
            .is_some_and(|t| t.is_stack_lane(lane))
    }

    /// Whether the header of lane 0 of `track` shows the lane chip: the track has several note
    /// lanes and the row has room for a second line.
    pub(super) fn has_lane_chip(&self, hr: Rect, track: usize) -> bool {
        hr.height() >= COMPACT_BELOW
            && self
                .song
                .tracks
                .get(track)
                .is_some_and(|t| t.stack_lane_count() > 1)
    }

    /// The rectangle of the M button of lane `lane` in its header row `hr`.
    pub(super) fn lane_mute_rect(&self, hr: Rect, lane: usize) -> Rect {
        if lane == 0 {
            let x = hr.x0 + TRACK_LIST_WIDTH;
            Rect::new(x - 22.0, hr.y0 + 33.0, x - 6.0, hr.y0 + 49.0)
        } else {
            let (x, cy) = (hr.x0 + TRACK_LIST_WIDTH, hr.y0 + hr.height() / 2.0);
            Rect::new(x - 34.0, cy - 8.0, x - 14.0, cy + 8.0)
        }
    }

    /// The rectangle of the S button of lane `lane` in its header row `hr`, left of the M button.
    /// Lane 0 has none (the second line of a track header is full): `Rect::ZERO`.
    pub(super) fn lane_solo_rect(&self, hr: Rect, lane: usize) -> Rect {
        if lane == 0 {
            return Rect::ZERO;
        }
        let m = self.lane_mute_rect(hr, lane);
        Rect::new(m.x0 - 22.0, m.y0, m.x0 - 2.0, m.y1)
    }

    /// The record dot of note lane `lane`'s header, a small hit area at the left of the label
    /// (a click arms or disarms the lane). Lane 0 has none (its chip has no room): `Rect::ZERO`.
    pub(super) fn lane_arm_rect(&self, hr: Rect, track: usize, lane: usize) -> Rect {
        if lane == 0 {
            return Rect::ZERO;
        }
        let x = hr.x0 + self.track_indent(track);
        let cy = hr.y0 + hr.height() / 2.0;
        Rect::new(x + 2.0, cy - 7.0, x + 14.0, cy + 7.0)
    }

    /// The label area of lane `lane`'s header (a double-click renames, a click picks the lane).
    pub(super) fn lane_label_rect(&self, hr: Rect, track: usize, lane: usize) -> Rect {
        let solo = self.lane_solo_rect(hr, lane);
        if lane == 0 {
            let x = hr.x0 + TRACK_LIST_WIDTH;
            Rect::new(x - 46.0, hr.y0 + 33.0, x - 24.0, hr.y0 + 49.0)
        } else {
            Rect::new(
                hr.x0 + 18.0 + self.track_indent(track),
                hr.y0,
                solo.x0 - 2.0,
                hr.y1,
            )
        }
    }

    /// What a press at `pos` in the header of note lane `lane` of `track` is, for the controls
    /// that belong to the lane: its M button and its label.
    pub(super) fn note_lane_header_hit(
        &self,
        hr: Rect,
        track: usize,
        lane: usize,
        pos: Point,
    ) -> Option<Hit> {
        if lane == 0 && !self.has_lane_chip(hr, track) {
            return None;
        }
        if self.lane_arm_rect(hr, track, lane).contains(pos) {
            return Some(Hit::LaneButton(track, lane, LaneButton::Arm));
        }
        if self.lane_mute_rect(hr, lane).contains(pos) {
            return Some(Hit::LaneButton(track, lane, LaneButton::Mute));
        }
        if self.lane_solo_rect(hr, lane).contains(pos) {
            return Some(Hit::LaneButton(track, lane, LaneButton::Solo));
        }
        self.lane_label_rect(hr, track, lane)
            .contains(pos)
            .then_some(Hit::NoteLaneHeader(track, lane))
    }

    /// A press on the label of a note lane header: picks the lane and the track; a double-click
    /// types the lane's name, a right click opens the track header menu (and keeps several selected
    /// tracks selected), Shift or Ctrl extends the track selection.
    #[allow(clippy::too_many_arguments, reason = "event fields are passed through")]
    pub(super) fn note_lane_header_down(
        &mut self,
        track: usize,
        lane: usize,
        secondary: bool,
        modifiers: Modifiers,
        clicks: u8,
        pos: Point,
        out: &mut Vec<UiAction>,
    ) {
        let device = self.song.tracks[track].device.clone();
        if !secondary && (modifiers.shift || modifiers.command()) {
            // Shift or Ctrl extends the track selection, as on the rest of the header.
            self.header_down(track, PointerButton::Primary, modifiers, pos, out);
            return;
        }
        // A right click on one of several selected tracks keeps them all for the menu.
        if secondary
            && self.og.group.is_none()
            && self.selected_tracks().len() > 1
            && self.selected_tracks().contains(&device)
        {
            self.make_primary_track(&device);
        } else {
            self.set_selected_track(Some(device.clone()));
        }
        self.set_selected_lane(&device, lane);
        // Delete acts on an extra lane alone; lane 0 is the track's own row.
        self.picked_note_lane = (lane > 0).then(|| (device.clone(), lane));
        if secondary {
            out.push(UiAction::ContextMenu {
                target: crate::action::ContextTarget::TrackHeader,
                at: pos,
            });
        } else if clicks >= 2 {
            self.begin_lane_rename(&device, lane);
        } else if self.song.track(&device).is_some_and(|t| t.frozen.is_none()) {
            self.begin_lane_move(device, lane, pos);
        }
    }

    /// Centre of the label of note lane `lane` of `device`'s track (`None` without that lane or
    /// without a label on screen: lane 0 of a track with one lane).
    pub fn note_lane_header_center(&self, device: &DeviceKey, lane: usize) -> Option<Point> {
        let track = self.song.tracks.iter().position(|t| &t.device == device)?;
        let hr = self.row_rect(self.row_of(track, lane)?);
        let hr = Rect::new(self.bounds.x0, hr.y0, self.axis.x0, hr.y1);
        if lane == 0 && !self.has_lane_chip(hr, track) {
            return None;
        }
        self.is_stack_lane(track, lane)
            .then(|| self.lane_label_rect(hr, track, lane).center())
    }

    /// Centre of a control in the header of note lane `lane` of `device`'s track: the M or S
    /// button or the record dot (`None` when the lane has none: lane 0 of a track with one lane,
    /// or in a compact row; lane 0 has no S and no dot).
    pub fn note_lane_button_center(
        &self,
        device: &DeviceKey,
        lane: usize,
        button: LaneButton,
    ) -> Option<Point> {
        if !matches!(
            button,
            LaneButton::Mute | LaneButton::Solo | LaneButton::Arm
        ) {
            return None;
        }
        let track = self.song.tracks.iter().position(|t| &t.device == device)?;
        let hr = self.row_rect(self.row_of(track, lane)?);
        let hr = Rect::new(self.bounds.x0, hr.y0, self.axis.x0, hr.y1);
        if !self.is_stack_lane(track, lane) || (lane == 0 && !self.has_lane_chip(hr, track)) {
            return None;
        }
        if lane == 0 && button != LaneButton::Mute {
            return None;
        }
        Some(match button {
            LaneButton::Solo => self.lane_solo_rect(hr, lane).center(),
            LaneButton::Arm => self.lane_arm_rect(hr, track, lane).center(),
            _ => self.lane_mute_rect(hr, lane).center(),
        })
    }

    /// The S button of a lane header: solos the lane, or unsolos it.
    pub(super) fn lane_solo_button(&self, track: usize, lane: usize, out: &mut Vec<UiAction>) {
        let Some(t) = self.song.tracks.get(track) else {
            return;
        };
        if t.frozen.is_some() {
            return;
        }
        let Some(l) = t.lanes.get(lane).filter(|_| t.is_stack_lane(lane)) else {
            return;
        };
        out.push(song_cmd(SongCommand::SetLaneSolo {
            device: t.device.clone(),
            lane,
            solo: !l.solo,
        }));
    }

    /// The M button of a lane header: mutes the lane, or unmutes it.
    pub(super) fn lane_mute_button(&self, track: usize, lane: usize, out: &mut Vec<UiAction>) {
        let Some(t) = self.song.tracks.get(track) else {
            return;
        };
        let Some(l) = t
            .lanes
            .get(lane)
            .filter(|l| t.is_stack_lane(lane) || matches!(l.kind, LaneKind::Automation(_)))
        else {
            return;
        };
        out.push(song_cmd(SongCommand::SetLaneMuted {
            device: t.device.clone(),
            lane,
            muted: !l.muted,
        }));
    }

    // ------------------------------------------------------------------ rename

    /// Starts typing the name of note lane `lane` of `device`'s track. False without such a
    /// lane (an automation lane has no name to type) or on a frozen track.
    pub fn begin_lane_rename(&mut self, device: &DeviceKey, lane: usize) -> bool {
        let Some(t) = self.song.track(device) else {
            return false;
        };
        if !t.is_stack_lane(lane) || t.frozen.is_some() {
            return false;
        }
        let label = t.lane_label(lane);
        self.begin_lane_edit(device.clone(), lane, label);
        true
    }

    /// The commit of a typed lane name: `RenameLane` when it changes the name, a blank text
    /// puts the default back.
    pub(super) fn lane_rename_command(
        &self,
        device: &DeviceKey,
        lane: usize,
        text: &str,
    ) -> Option<UiAction> {
        let t = self.song.track(device)?;
        let current = t.lanes.get(lane).filter(|_| t.is_stack_lane(lane))?;
        let name: String = text.trim().chars().take(MAX_LANE_NAME_CHARS).collect();
        let name = name.trim_end();
        let name = (!name.is_empty()).then(|| name.to_owned());
        if current.name == name {
            return None;
        }
        Some(song_cmd(SongCommand::RenameLane {
            device: device.clone(),
            lane,
            name,
        }))
    }

    // ------------------------------------------------------------------ menu and commands

    /// What the "Add Note Lane", "Rename Note Lane...", "Delete Note Lane" and "Mute Lane"
    /// items of the track header menu need: the state of the selected track and lane.
    pub fn lane_menu(&self) -> LaneMenu {
        let workflows = LaneMenu {
            can_color: self.multi_track_selection(),
            can_merge: !self.merge_targets().is_empty(),
            can_explode: self.explode_target().is_some(),
            ..self.automation_menu()
        };
        let Some((d, lane)) = self.selected_lane() else {
            return workflows;
        };
        let Some(t) = self.song.track(d) else {
            return workflows;
        };
        if t.is_automation_only() || t.frozen.is_some() {
            return workflows;
        }
        LaneMenu {
            can_add: t.stack_lane_count() < MAX_NOTE_LANES,
            can_rename: true,
            notes: t.is_note_lane(lane),
            can_color: true,
            can_delete: t.stack_lane_count() > 1,
            muted: t.lanes.get(lane).is_some_and(|l| l.muted),
            soloed: t.lanes.get(lane).is_some_and(|l| l.solo),
            recording: self.lane_armed_for_record(d, lane),
            split: t.lane_split,
            ..workflows
        }
    }

    /// The automation part of [`LaneMenu`].
    fn automation_menu(&self) -> LaneMenu {
        let (automation, automation_muted, automation_static) = self.automation_lane_menu();
        LaneMenu {
            automation,
            automation_muted,
            automation_static,
            ..LaneMenu::default()
        }
    }

    /// The tracks Merge Note Lanes works on: the selected tracks (else the tracks of the
    /// selected clips) that have several note lanes and are not frozen.
    fn merge_targets(&self) -> Vec<DeviceKey> {
        self.command_tracks()
            .into_iter()
            .filter(|d| {
                self.song
                    .track(d)
                    .is_some_and(|t| t.note_lane_count() > 1 && t.frozen.is_none())
            })
            .collect()
    }

    /// The clip Explode Notes works on: the one selected clip when it is a note clip of more
    /// than one pitch on an unfrozen track (the model's own checks come with the command).
    fn explode_target(&self) -> Option<ClipId> {
        let [c] = self.selected_in_order()[..] else {
            return None;
        };
        let ClipContent::Notes(notes) = &c.content else {
            return None;
        };
        self.song
            .clip(c.id)
            .filter(|(t, _, _)| t.frozen.is_none())?;
        let first = notes.first()?.key;
        notes.iter().any(|n| n.key != first).then_some(c.id)
    }

    /// Merge Note Lanes and Explode Notes to Lanes.
    fn lane_workflow_command(&mut self, id: &str) -> Option<CommandOutcome> {
        match id {
            "sequencer.merge_note_lanes" => {
                let devices = self.merge_targets();
                if devices.is_empty() {
                    return Some(CommandOutcome::NotApplicable(
                        "Select tracks with more than one note lane to merge".into(),
                    ));
                }
                for d in &devices {
                    self.note_lane_sel.remove(d);
                }
                Some(CommandOutcome::Handled(vec![song_cmd(
                    SongCommand::MergeNoteLanes { devices },
                )]))
            }
            "sequencer.explode_notes" => {
                let Some(clip) = self.explode_target() else {
                    return Some(CommandOutcome::NotApplicable(
                        "Select one note clip with more than one pitch to explode".into(),
                    ));
                };
                if let Some(why) = self.song.explode_refusal(clip) {
                    return Some(CommandOutcome::NotApplicable(why));
                }
                Some(CommandOutcome::Handled(vec![super::workflow_cmd(
                    WorkflowCommand::ExplodeNotes { clip },
                )]))
            }
            _ => None,
        }
    }

    /// The automation lane whose header was pressed last, if it still exists: what the lane items
    /// of the track header menu act on (`sequencer.delete_automation_lane` and the like).
    pub fn picked_automation_lane(&self) -> Option<&(DeviceKey, String)> {
        let lane = self.picked_lane.as_ref()?;
        self.song.track(&lane.0)?.automation_lane(&lane.1)?;
        Some(lane)
    }

    /// The state of the picked automation lane for the track header menu (all false without
    /// one).
    pub fn automation_lane_menu(&self) -> (bool, bool, bool) {
        let Some((d, p)) = self.picked_automation_lane() else {
            return (false, false, false);
        };
        let lane = self
            .song
            .track(d)
            .and_then(|t| t.automation_lane(p).and_then(|i| t.lanes.get(i)));
        (
            true,
            lane.is_some_and(|l| l.muted),
            lane.is_some_and(|l| l.static_value.is_some()),
        )
    }

    /// The lane commands of the registry. `None` for a command that is not one of them.
    pub(super) fn lane_command(&mut self, id: &str) -> Option<CommandOutcome> {
        if let Some(outcome) = self.lane_workflow_command(id) {
            return Some(outcome);
        }
        if !matches!(
            id,
            "sequencer.add_note_lane"
                | "sequencer.rename_note_lane"
                | "sequencer.delete_note_lane"
                | "sequencer.toggle_lane_mute"
                | "sequencer.toggle_lane_solo"
                | "sequencer.toggle_lane_record"
        ) {
            return None;
        }
        let Some((device, lane)) = self.selected_lane().map(|(d, l)| (d.clone(), l)) else {
            return Some(CommandOutcome::Declined);
        };
        let menu = self.lane_menu();
        let allowed = match id {
            "sequencer.add_note_lane" => menu.can_add,
            "sequencer.rename_note_lane" => menu.can_rename,
            "sequencer.delete_note_lane" | "sequencer.toggle_lane_record" => menu.can_delete,
            _ => menu.can_rename,
        };
        if !allowed {
            return Some(CommandOutcome::Declined);
        }
        let command = match id {
            "sequencer.add_note_lane" => {
                // The new lane comes last among the note lanes: it becomes the selected one.
                let at = self.song.track(&device).map_or(0, |t| t.stack_lane_count());
                self.note_lane_sel.insert(device.clone(), at);
                SongCommand::AddNoteLane { device, name: None }
            }
            "sequencer.rename_note_lane" => {
                self.begin_lane_rename(&device, lane);
                return Some(CommandOutcome::Handled(Vec::new()));
            }
            "sequencer.delete_note_lane" => SongCommand::RemoveNoteLane { device, lane },
            "sequencer.toggle_lane_record" => {
                self.toggle_lane_record(&device, lane);
                return Some(CommandOutcome::Handled(Vec::new()));
            }
            "sequencer.toggle_lane_solo" => SongCommand::SetLaneSolo {
                device,
                lane,
                solo: !menu.soloed,
            },
            _ => SongCommand::SetLaneMuted {
                device,
                lane,
                muted: !menu.muted,
            },
        };
        Some(CommandOutcome::Handled(vec![song_cmd(command)]))
    }

    // ------------------------------------------------------------------ painting

    /// The header of a note lane after the first: accent bar, label, M button.
    pub(super) fn paint_note_lane_header(
        &self,
        c: &mut dyn Canvas,
        hr: Rect,
        track: usize,
        lane: usize,
        accent: vello::peniko::Color,
    ) {
        let st = &self.st;
        let t = &st.base;
        let tr = &self.song.tracks[track];
        let accent = tr.lanes[lane]
            .color
            .map_or(accent, |[r, g, b]| vello::peniko::Color::from_rgb8(r, g, b));
        let x = hr.x0 + self.track_indent(track);
        sp::rect(c, hr, st.header_lane);
        sp::rect(
            c,
            Rect::new(x + 16.0, hr.y0 + 6.0, x + 18.0, hr.y1 - 6.0),
            accent.with_alpha(0.7),
        );
        let tag = self.split_tag(track, lane);
        let room =
            self.lane_label_rect(hr, track, lane).width() - tag.as_ref().map_or(0.0, |_| 36.0);
        let label = fit_label(&tr.lane_label(lane), room, 10.0);
        let cy = hr.y0 + hr.height() / 2.0 + 3.5;
        sp::label(c, &label, x + 26.0, cy, 10.0, t.text, Align::Start);
        // The record dot: filled when this lane takes the next take with the other armed lanes,
        // a ring otherwise; a click on it arms or disarms the lane.
        let dot = vello::kurbo::Circle::new((x + 8.0, hr.y0 + hr.height() / 2.0), 3.0);
        let hot = self.hover == Some(Hit::LaneButton(track, lane, LaneButton::Arm));
        if self.lane_armed_for_record(&tr.device, lane) {
            c.fill_with(dot, st.record);
        } else {
            c.stroke_with(dot, 1.0, if hot { st.record } else { t.text_muted });
        }
        self.paint_note_lane_buttons(c, hr, track, lane);
        if let Some(tag) = tag {
            let solo = self.lane_solo_rect(hr, lane);
            sp::label(c, &tag, solo.x0 - 4.0, cy, 8.0, t.text_muted, Align::End);
        }
        if self.selected_note_lane(track) == Some(lane) {
            c.stroke_with(
                RoundedRect::from_rect(hr.inset(-1.5), 2.0),
                1.5,
                st.selection,
            );
        }
    }

    /// The tag a header shows for the split of a take between two armed lanes: what the lane
    /// takes (`<60` below a key, `>=60` from it, `v<64` and `v>=64` for velocities).
    fn split_tag(&self, track: usize, lane: usize) -> Option<String> {
        let device = &self.song.tracks.get(track)?.device;
        let split = self.take_split(device)?;
        let armed = self.note_lane_rec.get(device)?;
        let upper = *armed.iter().nth(1)? == lane;
        if !upper && *armed.iter().next()? != lane {
            return None;
        }
        let by = match split.by {
            SplitBy::Key => "",
            SplitBy::Velocity => "v",
        };
        Some(if upper {
            format!("{by}>={}", split.point)
        } else {
            format!("{by}<{}", split.point)
        })
    }

    /// The chip on the header of lane 0 of a track with several note lanes: its label and M.
    pub(super) fn paint_lane_chip(&self, c: &mut dyn Canvas, hr: Rect, track: usize) {
        if !self.has_lane_chip(hr, track) {
            return;
        }
        let st = &self.st;
        let label = self.lane_label_rect(hr, track, 0);
        let selected = self.selected_note_lane(track) == Some(0);
        let hot = self.hover == Some(Hit::NoteLaneHeader(track, 0));
        let shape = RoundedRect::from_rect(label, 2.0);
        let armed = self.lane_armed_for_record(&self.song.tracks[track].device, 0);
        let col = if armed {
            st.record
        } else if selected {
            st.selection
        } else {
            st.base.text_muted
        };
        c.stroke_with(shape, 1.0, if hot { st.base.text } else { col });
        let text = fit_label(
            &self.song.tracks[track].lane_label(0),
            label.width() - 4.0,
            7.5,
        );
        sp::label(
            c,
            &text,
            label.center().x,
            label.center().y + 3.0,
            7.5,
            if selected {
                st.base.text
            } else {
                st.base.text_muted
            },
            Align::Center,
        );
        self.paint_note_lane_buttons(c, hr, track, 0);
    }

    /// The S and M buttons of a note lane header.
    fn paint_note_lane_buttons(&self, c: &mut dyn Canvas, hr: Rect, track: usize, lane: usize) {
        let st = &self.st;
        let l = &self.song.tracks[track].lanes[lane];
        let hovered = |b| self.hover == Some(Hit::LaneButton(track, lane, b));
        if lane > 0 {
            sp::button(
                c,
                st,
                self.lane_solo_rect(hr, lane),
                "S",
                l.solo.then_some(st.solo),
                hovered(LaneButton::Solo),
            );
        }
        sp::button(
            c,
            st,
            self.lane_mute_rect(hr, lane),
            "M",
            l.muted.then_some(st.mute),
            hovered(LaneButton::Mute),
        );
    }

    /// The selected note lane of a track when the lane picker is meaningful (several lanes).
    fn selected_note_lane(&self, track: usize) -> Option<usize> {
        let t = self.song.tracks.get(track)?;
        (t.stack_lane_count() > 1).then(|| self.record_lane(&t.device))
    }
}
