//! Automation recording: knob and parameter moves into automation lanes while a take runs.
//!
//! Everything here runs on the UI thread; the audio thread only sees the lane hold
//! ([`EngineSink::hold_automation`]: a few atomics, no queue, no allocation).
//!
//! * **Arming.** A lane is armed for writing with its arm button (`AppCore::toggle_automation_arm`);
//!   the set is session state (never saved, so a reopened project cannot overwrite a lane by
//!   surprise) and survives New and Open no more than the rest of the view state. A take starts
//!   (`ToggleRecord`) when a track or a lane is armed; the lanes armed at that moment are the
//!   ones the take writes, whatever is armed later.
//! * **Capture.** While a take runs, every `ParamChanged` of a command that goes through
//!   `AppCore::apply_command` (a knob drag, a plugin window, a text entry, the MCP server) on
//!   an armed lane's parameter is offered to that lane's [`PassRecorder`] with the transport
//!   tick of the engine's latest batch. A command with a drag-merge id is a held control: Touch
//!   writes while it is held and lets go on the pointer release (`UiAction::EndMerge`, or the
//!   plugin gesture's end); a command without one touches for an instant. Undo and redo are not
//!   captured. Controller (MIDI CC) input has no path to a parameter yet, so it cannot be
//!   recorded; see the roadmap.
//! * **Press.** A touch starts at the press, not at the first change: a control that reports its
//!   press ([`atomik_ui::UiAction::ParamTouched`] of a knob, a slider, a fader or a parameter row,
//!   a plugin's begin gesture, the first message of a MIDI-learned control, the touch of a
//!   surface's fader) opens the stretch of its lane (`AppCore::press_param`) with the value the
//!   control shows, so a control held still is written as a held value, and the release ends it
//!   (the pointer release, a plugin's end gesture, the timeout of a MIDI control, the lifted
//!   finger). A press that moves nothing writes one point; a press on a parameter that has no
//!   lane writes nothing unless it then moves (a created lane or a clip lane starts at the press
//!   then). A control that does not report its press is back-dated to the pointer press on the
//!   first move. Only the primary button presses (a right click opens a menu). The engine holds
//!   the lane from the press, at the value the control shows.
//! * **Hold.** While a lane is being written (Overwrite from the start, Latch from the first
//!   touch, Touch while held) it is held in the engine, so the old points do not fight the
//!   value being moved. Between touches in Touch the lane plays as it was; a container's macro
//!   lane holds every target it expands to.
//! * **Passes.** A loop wrap ends a pass at the loop end and starts the next at the loop start
//!   (the knob's current value is its first value in Overwrite); a locate ends the take. Each
//!   pass writes its own clips, so the later laps lie on top of the earlier ones. When several
//!   passes wrote on a lane (a loop recording) they are stacked as the takes of one take group
//!   (the last pass plays, and the takes can be picked and comped like note takes).
//! * **Stop.** The take ends at the transport position and every written stretch becomes an
//!   automation clip on its lane (a take of its group after a loop recording) (ticks relative to the clip start, thinned by
//!   [`thin_points`] with `AppCore::automation_thinning` of the parameter's range). All the
//!   clips of all the lanes are one `Command::Batch`, so a take is **one undo step**. A later
//!   clip hides the older points under it, which is how Overwrite and Touch replace what was
//!   there, and undo brings the old lane back whole.
//! * **Auto-create lanes.** With the transport bar's AUTO LANES switch on (session state, never
//!   saved) a take also records the parameters that have no lane yet: the first move of one
//!   while the take runs (not a macro-driven, internal or audio-track parameter; a macro-driven
//!   one is reported) starts a Touch recorder for it, and when the take ends the new lanes and
//!   their clips are part of the same `Command::Batch`, so one undo removes both. A parameter
//!   whose lane already exists records only when that lane is armed.
//! * **Pattern changes.** A take also catches `pattern` changes of the pattern devices (step and CV
//!   sequencer, drum generator) whether or not AUTO LANES is on: the first change creates a pattern
//!   lane when none exists and records Latch from then on (each number held until the next). A
//!   change is written on the next downbeat and as a `Step` point, so the clip it makes switches
//!   the pattern on a bar line and never ramps through the numbers between two patterns. A
//!   pattern lane that exists records when it is armed, like any lane.
//! * **Clip parameter lanes.** With `AppCore::set_clip_param_recording` on and a note track armed, a
//!   take also records the parameters moved during it that have no automation lane on a track, into
//!   the parameter lanes of the note clips it writes (`AutoTake::clip_lanes`, written by
//!   `finish_automation_take` as [`ParamPass`]es and by `Take::finish_all` as `Clip::param_lanes`).
//!   They use the write mode of `AppCore::set_clip_param_mode` and the hold of a written lane.
//! * **Override.** Moving a control with a gesture while the song plays and no take runs would
//!   be undone at once by the lane that plays the parameter. The first such move puts the lane in
//!   the *overridden* set, which joins the lanes a take writes in [`EngineSink::hold_automation`]
//!   (at most [`HOLD_CAPACITY`] engine lanes; beyond that the move is refused with a message),
//!   so the engine leaves the parameter at the value the user set. The OVERRIDE lamp of the
//!   transport bar clears the set, and so do Stop and a locate. It is session state: nothing in
//!   the document changes and an offline render never sets a hold.
//! * **Tempo pass.** With the tempo lane armed (`AppCore::toggle_tempo_arm`, session state like
//!   the lane arms) a take also records the tempo: every tempo-map command during the take (a
//!   drag of a tempo point, a typed tempo, tap tempo) offers the tempo the map has at the
//!   playhead to a [`PassRecorder`] in Overwrite mode. When the take ends the tempo events inside
//!   each stretch are replaced by the thinned points (see [`tempo_pass_map`]) in one
//!   `SetTempoMap`, joined to the last tempo edit when that was the last thing done, so one undo
//!   puts the old map back. The take does not retime itself: the map is the one the user
//!   dragged while it ran, and warped audio follows the map at render time.
//! * An engine restart cancels the take without a clip, like a MIDI take.

use super::midimap::Resolved;
use super::*;
use crate::record::ParamPass;
use atomik_engine::HOLD_CAPACITY;
use atomik_model::automation_rec::{
    PassRecorder, Segment, WriteMode, downbeat_at_or_after, segment_clips_with, tempo_pass_map,
};
use atomik_model::song::{automation_value_at, flatten_automation};
use atomik_model::{
    AutomationPoint, Clip, ClipContent, Curve, Document, LaneKind, PATTERN_PARAM, TEMPO_MAX,
    TEMPO_MIN, TempoEvent, expand_bank_lane, expand_macro_lane,
};
use std::collections::BTreeSet;

/// The default thinning tolerance: a recorded point goes when the line between its kept
/// neighbours is within this fraction of the parameter's range.
pub const DEFAULT_AUTOMATION_THINNING: f32 = 0.005;

/// An automation lane: its track's device and its param key.
pub type LaneId = (DeviceKey, String);

/// What the app keeps for automation recording.
#[derive(Debug)]
pub(super) struct AutoRec {
    /// The lanes armed for writing.
    pub(super) armed: BTreeSet<LaneId>,
    /// The tempo lane is armed: the next take records tempo changes.
    pub(super) tempo_armed: bool,
    /// Thinning tolerance as a fraction of a parameter's range.
    thinning: f32,
    /// The running take.
    take: Option<AutoTake>,
    /// A take also records the parameters that have no lane, adding the lanes when it ends.
    pub(super) auto_create: bool,
    /// The lanes the user moved by hand while the song plays: the engine holds them.
    pub(super) overridden: BTreeSet<LaneId>,
    /// The hold last sent to the engine.
    sent: Vec<(DeviceInstanceId, ParamId)>,
    /// A note take also records the parameter moves into the parameter lanes of its clips.
    pub(super) clip_params: bool,
    /// How those moves are written.
    pub(super) clip_mode: WriteMode,
    /// The control touched last (what the piano roll's + LANE adds a lane for).
    pub(super) last_param: Option<LaneId>,
    /// The controls held down now: where each was pressed and the value it showed there. Cleared
    /// by every release.
    pressed: BTreeMap<LaneId, (i64, f32)>,
    /// The transport tick of the last primary pointer press that is still down.
    pointer_tick: Option<i64>,
    /// The pointer press that is down is not a primary one (a right click presses nothing).
    pointer_secondary: bool,
    /// A press from the pointer is open: the pointer release ends it.
    ui_pressed: bool,
}

impl AutoRec {
    pub(super) fn new() -> Self {
        Self {
            clip_params: false,
            clip_mode: WriteMode::Touch,
            last_param: None,
            pressed: BTreeMap::new(),
            pointer_tick: None,
            pointer_secondary: false,
            ui_pressed: false,
            armed: BTreeSet::new(),
            tempo_armed: false,
            thinning: DEFAULT_AUTOMATION_THINNING,
            take: None,
            auto_create: false,
            overridden: BTreeSet::new(),
            sent: Vec::new(),
        }
    }
}

/// A move of a parameter that no lane of the take owns yet, with where its control was pressed
/// (the tick and the value it showed) when the press was reported.
type PressedMove = (DeviceKey, String, f32, i64, Option<(i64, f32)>);

/// A running automation take.
#[derive(Debug)]
struct AutoTake {
    lanes: BTreeMap<LaneId, LaneTake>,
    /// The loop count of the last transport state seen (a change is a wrap).
    loop_count: u64,
    /// Parameters without a lane that were reported as not recordable (said once each).
    refused: BTreeSet<LaneId>,
    /// The tempo pass, when the tempo lane was armed at the start.
    tempo: Option<TempoTake>,
    /// The take records parameter moves into the parameter lanes of its note clips.
    clip_rec: bool,
    /// The parameters moved so far, which become lanes of the clips.
    clip_lanes: BTreeMap<LaneId, ClipLaneTake>,
    /// Loop wraps since the take began: the lap number of the current pass.
    wraps: u64,
}

/// One parameter moved during a take that records into the clips.
#[derive(Debug)]
struct ClipLaneTake {
    /// The current pass.
    pass: PassRecorder,
    /// What earlier passes wrote, by lap.
    laps: Vec<(u64, Vec<Segment>)>,
    /// The value the param had last.
    value: f32,
    /// The size of the param's range (the thinning tolerance is a fraction of it).
    range: f32,
}

/// The tempo part of a running take.
#[derive(Debug)]
struct TempoTake {
    /// The tempo map when the take began: what lies outside the written stretches.
    base: Vec<TempoEvent>,
    /// The current pass (Overwrite).
    pass: PassRecorder,
    /// What earlier passes wrote.
    done: Vec<Segment>,
    /// The tempo last seen.
    value: f32,
    /// The latest command of the take changed the tempo map, so the result can join its undo
    /// step.
    joinable: bool,
}

/// One lane of a running take.
#[derive(Debug)]
struct LaneTake {
    mode: WriteMode,
    /// The current pass.
    pass: PassRecorder,
    /// What earlier passes wrote, the stretches of each pass together (a pass that wrote
    /// nothing is not listed).
    laps: Vec<Vec<Segment>>,
    /// The value the param had last.
    value: f32,
    /// The size of the param's range (the thinning tolerance is a fraction of it).
    range: f32,
    /// The lane does not exist yet: the take adds it when it ends.
    created: bool,
}

impl<S: EngineSink> AppCore<S> {
    /// The lanes armed for automation writing, in order.
    pub fn armed_automation_lanes(&self) -> &BTreeSet<LaneId> {
        &self.autorec.armed
    }

    /// Whether the tempo lane is armed: the next take records tempo changes.
    pub fn tempo_armed(&self) -> bool {
        self.autorec.tempo_armed
    }

    /// Whether a note take also records the parameter moves into the parameter lanes of its
    /// clips (session state).
    pub fn clip_param_recording(&self) -> bool {
        self.autorec.clip_params
    }

    /// Turns the recording of parameter moves into clip parameter lanes on or off (session
    /// state, applied to the next take).
    pub fn set_clip_param_recording(&mut self, on: bool) {
        self.autorec.clip_params = on;
        self.show_transport();
    }

    /// How parameter moves are written into the clips (see [`WriteMode`]).
    pub fn clip_param_mode(&self) -> WriteMode {
        self.autorec.clip_mode
    }

    /// Sets how parameter moves are written into the clips (session state).
    pub fn set_clip_param_mode(&mut self, mode: WriteMode) {
        self.autorec.clip_mode = mode;
        self.show_transport();
    }

    /// Adds a parameter lane to note clip `clip` for the control touched last, holding the
    /// value the control has now from the clip's start (the piano roll's + LANE chip): one undo
    /// step. A control that is not on a device, or one the clip has a lane for, is refused with
    /// a message.
    pub(super) fn add_clip_param_lane(&mut self, clip: ClipId) {
        let Some((device, param)) = self.autorec.last_param.clone() else {
            self.reject("touch a control first, then add its lane".to_string());
            return;
        };
        let Some(existing) = self
            .doc()
            .song
            .clip(clip)
            .filter(|(_, _, c)| c.content.is_notes())
            .map(|(_, _, c)| c.param_lanes.clone())
        else {
            self.reject("only a note clip has parameter lanes".to_string());
            return;
        };
        if existing
            .iter()
            .any(|l| l.device == device && l.param == param)
        {
            self.reject(format!("the clip already has a lane for {device} {param}"));
            return;
        }
        let Some(value) = self.lane_value(&device, &param) else {
            self.reject(format!("{device} {param} cannot have a lane"));
            return;
        };
        let mut lanes = existing;
        lanes.push(atomik_model::ParamLane::new(
            device,
            param,
            vec![AutomationPoint {
                tick: 0,
                value,
                curve: Curve::Linear,
            }],
        ));
        // A rejection is already reported.
        let _ = self.apply_command(Command::Song(SongCommand::SetClipParamLanes {
            clip,
            lanes,
            merge: None,
        }));
    }

    /// Arms or disarms the tempo lane (session state, applied to the next take).
    pub fn toggle_tempo_arm(&mut self) {
        self.autorec.tempo_armed = !self.autorec.tempo_armed;
        self.show_transport();
    }

    /// Whether the automation lane of `param` on `device`'s track is armed for writing.
    pub fn automation_armed(&self, device: &DeviceKey, param: &str) -> bool {
        self.autorec
            .armed
            .contains(&(device.clone(), param.to_owned()))
    }

    /// Arms or disarms an automation lane (a lane that does not exist is refused). It takes
    /// effect at the next take; a running take keeps the lanes it started with.
    pub fn toggle_automation_arm(&mut self, device: &DeviceKey, param: &str) {
        let lane = (device.clone(), param.to_owned());
        let exists = self
            .doc()
            .song
            .track(device)
            .is_some_and(|t| t.automation_lane(param).is_some());
        if !exists {
            self.reject(format!("{device} has no automation lane for {param}"));
            return;
        }
        if !self.autorec.armed.remove(&lane) {
            self.autorec.armed.insert(lane);
        }
        self.show_transport();
    }

    /// The thinning tolerance of recorded automation, as a fraction of a parameter's range.
    pub fn automation_thinning(&self) -> f32 {
        self.autorec.thinning
    }

    /// Sets the thinning tolerance (a fraction of the range, `0..=0.25`; 0 keeps every point).
    pub fn set_automation_thinning(&mut self, fraction: f32) {
        self.autorec.thinning = if fraction.is_finite() {
            fraction.clamp(0.0, 0.25)
        } else {
            DEFAULT_AUTOMATION_THINNING
        };
        self.arrangement
            .set_automation_thinning(self.autorec.thinning);
        self.piano_roll
            .set_controller_thinning(self.autorec.thinning);
    }

    /// Whether the lane of `param` on `device` is being written by the running take (the
    /// views draw it red).
    pub fn automation_writing(&self, device: &DeviceKey, param: &str) -> bool {
        self.autorec
            .take
            .as_ref()
            .is_some_and(|t| t.lanes.contains_key(&(device.clone(), param.to_owned())))
    }

    /// Armed lanes that still exist (an armed lane whose track or lane was removed is dropped).
    fn live_armed_lanes(&mut self) -> Vec<LaneId> {
        let song = &self.document.doc().song;
        self.autorec.armed.retain(|(d, p)| {
            song.track(d)
                .is_some_and(|t| t.automation_lane(p).is_some())
        });
        self.autorec.armed.iter().cloned().collect()
    }

    /// True when a take would write automation: some lane is armed, or new lanes are created.
    pub(super) fn has_armed_lanes(&mut self) -> bool {
        self.autorec.auto_create || self.autorec.tempo_armed || !self.live_armed_lanes().is_empty()
    }

    /// Muting an automation lane holds what its param plays: the mute and a `SetParam` with the
    /// value the lane gives at the playhead are one batch (one undo step), so the param keeps
    /// that value once the lane stops driving it. Any other command comes back unchanged, and so
    /// does the mute of a lane that plays nothing.
    pub(super) fn hold_on_mute(&self, command: Command) -> Command {
        let Command::Song(SongCommand::SetLaneMuted {
            device,
            lane,
            muted: true,
        }) = &command
        else {
            return command;
        };
        let Some(track) = self.doc().song.track(device) else {
            return command;
        };
        let Some(l) = track.lanes.get(*lane).filter(|l| !l.muted) else {
            return command;
        };
        let LaneKind::Automation(param) = &l.kind else {
            return command;
        };
        // The snapshot lane drives no param: there is no value to hold.
        if param == atomik_model::SNAPSHOT_LANE_KEY
            && self.doc().console.master.as_ref() == Some(device)
        {
            return command;
        }
        let points = flatten_automation(track, *lane);
        if points.is_empty() {
            return command;
        }
        let value = automation_value_at(&points, self.position as f64);
        // A group's lane holds the group's level, mute or solo.
        let hold = match atomik_model::vca_lane_parts(param) {
            Some((vca, atomik_model::VcaLaneKind::Level)) => {
                Command::Console(atomik_model::ConsoleCommand::SetVcaLevel {
                    vca,
                    db: value,
                    merge: None,
                })
            }
            Some((vca, atomik_model::VcaLaneKind::Mute)) => {
                Command::Console(atomik_model::ConsoleCommand::SetVcaMute {
                    vca,
                    on: value >= 0.5,
                })
            }
            Some((vca, atomik_model::VcaLaneKind::Solo)) => {
                Command::Console(atomik_model::ConsoleCommand::SetVcaSolo {
                    vca,
                    on: value >= 0.5,
                })
            }
            None => Command::SetParam {
                key: device.clone(),
                param: param.clone(),
                value,
                merge: None,
            },
        };
        Command::Batch(vec![command, hold])
    }

    /// Removes the automation lane of `param` on `device`'s track (one undo step).
    pub fn delete_automation_lane(&mut self, device: &DeviceKey, param: &str) {
        // A rejection is already reported.
        let _ = self.apply_command(Command::Song(SongCommand::RemoveAutomationLane {
            device: device.clone(),
            param: param.to_owned(),
        }));
    }

    /// Removes the lane that shows `param` of `device` (the control menu's Clear Automation: a
    /// param a macro drives has the macro's lane). False, with the reason shown, when there is
    /// none.
    pub fn clear_automation_of(&mut self, device: &DeviceKey, param: &str) -> bool {
        let Some((host, lane)) = self.lane_host(device, param) else {
            self.report(format!("{device} {param} has no automation lane"));
            return false;
        };
        if self
            .doc()
            .song
            .track(&host)
            .and_then(|t| t.automation_lane(&lane))
            .is_none()
        {
            self.report(format!("{device} {param} has no automation lane to clear"));
            return false;
        }
        self.delete_automation_lane(&host, &lane);
        true
    }

    /// Mutes or unmutes the automation lane of `param` on `device`'s track (a mute holds the
    /// value the lane gives at the playhead, see [`Self::hold_on_mute`]).
    pub fn toggle_automation_lane_mute(&mut self, device: &DeviceKey, param: &str) {
        let Some(t) = self.doc().song.track(device) else {
            return;
        };
        let Some(lane) = t.automation_lane(param) else {
            return;
        };
        let muted = !t.lanes[lane].muted;
        // A rejection is already reported.
        let _ = self.apply_command(Command::Song(SongCommand::SetLaneMuted {
            device: device.clone(),
            lane,
            muted,
        }));
    }

    /// Gives the lane that shows `param` of `device` the value the control has now as its static
    /// value, adding the lane when it is missing (one undo step). False, with the reason shown,
    /// when the param cannot have a lane.
    pub fn set_static_from_control(&mut self, device: &DeviceKey, param: &str) -> bool {
        let Some((host, lane)) = self.lane_host(device, param) else {
            self.report(format!(
                "{device} {param} has no automation lane: it is an internal param, an audio track's or a container's inner device"
            ));
            return false;
        };
        let Some(value) = self.lane_value(&host, &lane) else {
            return false;
        };
        let exists = self
            .doc()
            .song
            .track(&host)
            .is_some_and(|t| t.automation_lane(&lane).is_some());
        let set = Command::Song(SongCommand::SetLaneStatic {
            device: host.clone(),
            param: lane.clone(),
            value: Some(value),
            merge: None,
        });
        let command = if exists {
            set
        } else {
            Command::Batch(vec![
                Command::Song(SongCommand::AddAutomationLane {
                    device: host.clone(),
                    param: lane.clone(),
                }),
                set,
            ])
        };
        // A rejection is already reported (a lane that has that value already is one).
        self.apply_command(command).is_ok()
    }

    /// The value of the param a lane drives, as the document holds it: a device param, or the
    /// level, mute or solo of a group for a group lane.
    fn lane_value(&self, device: &DeviceKey, param: &str) -> Option<f32> {
        match atomik_model::vca_lane_parts(param) {
            Some((id, kind)) => self.doc().console.vca(id).map(|g| match kind {
                atomik_model::VcaLaneKind::Level => g.level_db,
                atomik_model::VcaLaneKind::Mute => f32::from(u8::from(g.mute)),
                atomik_model::VcaLaneKind::Solo => f32::from(u8::from(g.solo)),
            }),
            None => self.doc().param_value(device, param, &self.registry),
        }
    }

    /// Clears the static value of the lane of `param` on `device`'s track.
    pub fn clear_lane_static(&mut self, device: &DeviceKey, param: &str) {
        // A rejection is already reported.
        let _ = self.apply_command(Command::Song(SongCommand::SetLaneStatic {
            device: device.clone(),
            param: param.to_owned(),
            value: None,
            merge: None,
        }));
    }

    /// Whether a take also records the parameters that have no lane yet.
    pub fn auto_create_lanes(&self) -> bool {
        self.autorec.auto_create
    }

    /// Turns the creation of lanes during a take on or off (session state, applied to the next
    /// take: a running take keeps what it started with).
    pub fn set_auto_create_lanes(&mut self, on: bool) {
        if self.autorec.auto_create != on {
            self.autorec.auto_create = on;
            self.show_transport();
        }
    }

    /// How many lanes the user holds with a hand-moved value (the OVERRIDE lamp).
    pub fn overridden_lanes(&self) -> usize {
        self.autorec.overridden.len()
    }

    /// Lets the overridden lanes play again (the OVERRIDE lamp, Stop, a locate).
    pub fn clear_override(&mut self) {
        if self.autorec.overridden.is_empty() {
            return;
        }
        self.autorec.overridden.clear();
        self.update_automation_hold();
        self.show_transport();
    }

    /// Drops the overridden lanes whose lane is gone from the document.
    pub(super) fn prune_override(&mut self) {
        if self.autorec.overridden.is_empty() {
            return;
        }
        let song = &self.document.doc().song;
        let before = self.autorec.overridden.len();
        self.autorec.overridden.retain(|(d, p)| {
            song.track(d)
                .is_some_and(|t| t.automation_lane(p).is_some())
        });
        if self.autorec.overridden.len() != before {
            self.update_automation_hold();
            self.show_transport();
        }
    }

    /// Starts the automation part of a take at the transport position: one recorder per armed
    /// lane. Returns whether any lane records.
    pub(super) fn start_automation_take(&mut self) -> bool {
        let lanes = self.live_armed_lanes();
        let tick = self.position;
        let mut map = BTreeMap::new();
        for lane in lanes {
            let (device, param) = &lane;
            let Some(value) = self.lane_value(device, param) else {
                continue;
            };
            let range = self.lane_range(device, param);
            let mode = self.doc().song.write_mode(device, param);
            map.insert(
                lane,
                LaneTake {
                    mode,
                    pass: PassRecorder::new(mode, tick, value),
                    laps: Vec::new(),
                    value,
                    range,
                    created: false,
                },
            );
        }
        let tempo = self.autorec.tempo_armed.then(|| {
            let bpm = self.doc().song.tempo_table().map().bpm(tick as f64) as f32;
            TempoTake {
                base: self.doc().song.tempo.clone(),
                pass: PassRecorder::new(WriteMode::Overwrite, tick, bpm),
                done: Vec::new(),
                value: bpm,
                joinable: false,
            }
        });
        let writes = !map.is_empty() || self.autorec.auto_create || tempo.is_some();
        // A note track is armed and the take records parameter moves into its clips.
        let audio = self.armed_audio_tracks();
        let clip_rec = self.autorec.clip_params
            && self
                .doc()
                .song
                .tracks
                .iter()
                .any(|t| t.armed && !audio.contains(&t.device));
        // A pattern device in the rack: its pattern changes are caught whatever else is armed.
        if !writes && !clip_rec && !self.has_pattern_device() {
            return false;
        }
        let loop_count = self.sink.transport_state().loop_count;
        self.autorec.take = Some(AutoTake {
            lanes: map,
            loop_count,
            refused: BTreeSet::new(),
            tempo,
            clip_rec,
            clip_lanes: BTreeMap::new(),
            wraps: 0,
        });
        self.update_automation_hold();
        writes
    }

    /// True when the rack has a device with a `pattern` param (a step or CV sequencer, a drum
    /// generator).
    pub(super) fn has_pattern_device(&self) -> bool {
        self.flat_devices().iter().any(|(_, d)| {
            self.registry
                .get(&d.type_id)
                .is_some_and(|f| f.descriptor.param_by_key(PATTERN_PARAM).is_some())
        })
    }

    /// The size of a lane's parameter range (1 for a parameter without a descriptor).
    fn lane_range(&self, device: &DeviceKey, param: &str) -> f32 {
        self.doc()
            .resolve(device)
            .and_then(|d| self.registry.get(&d.type_id))
            .and_then(|f| atomik_model::lane_param(f.descriptor, param))
            .map_or(1.0, |p| (p.max - p.min).abs().max(f32::EPSILON))
    }

    /// The tick a parameter move happens at: the latest the engine published while playing,
    /// else the last position shown.
    fn automation_tick(&self, state: &TransportState) -> i64 {
        if state.playing || state.engine_frame > 0 {
            state.tick
        } else {
            self.position
        }
    }

    /// Offers the `ParamChanged` ops of a command to the running take. `merge` is the command's
    /// drag-merge id: `Some` is a held control.
    pub(super) fn capture_automation(&mut self, ops: &[SyncOp], merge: Option<u64>) {
        if self.autorec.take.is_none() {
            self.override_lanes(ops, merge);
            return;
        }
        let state = self.sink.transport_state();
        self.advance_automation(&state);
        let tick = self.automation_tick(&state);
        let create = self.autorec.auto_create;
        // A pattern change is written on the next downbeat, so a pattern clip starts on a bar.
        let downbeat = {
            let table = self.doc().song.meter_table();
            downbeat_at_or_after(table.map(), tick)
        };
        let bpm_now = self.doc().song.tempo_table().map().bpm(tick as f64) as f32;
        // A held move of a lane whose press was not reported starts at the pointer press: the
        // values the lanes showed there (looked up once per touch).
        let back = self.back_date(ops, merge);
        let Some(take) = self.autorec.take.as_mut() else {
            return;
        };
        if let Some(t) = take.tempo.as_mut() {
            t.joinable = ops.iter().any(|op| matches!(op, SyncOp::TempoChanged(_)));
            if t.joinable {
                t.pass.change(tick, bpm_now, true);
                t.value = bpm_now;
            }
        }
        let mut touched = false;
        let mut fresh: Vec<PressedMove> = Vec::new();
        let mut clip_moves: Vec<PressedMove> = Vec::new();
        for op in ops {
            let SyncOp::ParamChanged { key, param, value } = op else {
                continue;
            };
            let at = if param == PATTERN_PARAM {
                downbeat
            } else {
                tick
            };
            let id = (key.clone(), param.clone());
            let pressed = self.autorec.pressed.get(&id).copied();
            if let Some(lane) = take.lanes.get_mut(&id) {
                if let Some((tick, shown)) = back
                    .as_ref()
                    .and_then(|(t, v)| v.get(&id).copied().or(Some(lane.value)).map(|v| (*t, v)))
                    && !lane.pass.is_writing()
                {
                    lane.pass.press(tick, shown);
                }
                lane.pass.change(at, *value, merge.is_some());
                lane.value = *value;
                touched = true;
            } else if create || param == PATTERN_PARAM {
                fresh.push((key.clone(), param.clone(), *value, at, pressed));
            } else if take.clip_rec {
                clip_moves.push((key.clone(), param.clone(), *value, at, pressed));
            }
        }
        for (device, param, value, at, press) in clip_moves {
            touched |= self.capture_clip_param(device, param, value, at, merge.is_some(), press);
        }
        for (device, param, value, at, press) in fresh {
            touched |= self.start_created_lane(device, param, value, at, merge.is_some(), press);
        }
        if touched {
            self.update_automation_hold();
        }
    }

    /// A move of a parameter during a take that records into the clips: the parameter's moves
    /// become a lane of the clip of the pass. A parameter that has a lane of its own on a track
    /// is left to it (the track's lane plays over the clip's), and so is one that cannot have a
    /// lane (internal, an audio track's, driven by a macro). True when the move was kept.
    fn capture_clip_param(
        &mut self,
        device: DeviceKey,
        param: String,
        value: f32,
        tick: i64,
        held: bool,
        press: Option<(i64, f32)>,
    ) -> bool {
        let id = (device.clone(), param.clone());
        if self
            .doc()
            .song
            .track(&device)
            .is_some_and(|t| t.automation_lane(&param).is_some())
            || self.lane_host(&device, &param).as_ref() != Some(&id)
        {
            return false;
        }
        let known = self
            .autorec
            .take
            .as_ref()
            .is_some_and(|t| t.clip_lanes.contains_key(&id));
        let range = self.lane_range(&device, &param);
        let mode = self.autorec.clip_mode;
        let Some(take) = self.autorec.take.as_mut() else {
            return false;
        };
        if !known && take.clip_lanes.len() >= atomik_model::MAX_PARAM_LANES {
            return false;
        }
        let lane = take.clip_lanes.entry(id).or_insert_with(|| {
            // The control was pressed before it moved: the stretch starts at the press.
            let (at, first) = press.filter(|_| held).unwrap_or((tick, value));
            let mut pass = PassRecorder::new(mode, at, first);
            pass.press(at, first);
            ClipLaneTake {
                pass,
                laps: Vec::new(),
                value,
                range,
            }
        });
        lane.pass.change(tick, value, held);
        lane.value = value;
        true
    }

    /// The first move of a parameter that has no lane during a take with lane creation on:
    /// starts a Touch recorder for the lane the take will add. A parameter that cannot have its
    /// own lane (internal, an audio track's, inside a container) is left alone; one a macro drives
    /// is reported once. True when a recorder started.
    fn start_created_lane(
        &mut self,
        device: DeviceKey,
        param: String,
        value: f32,
        tick: i64,
        held: bool,
        press: Option<(i64, f32)>,
    ) -> bool {
        let id = (device.clone(), param.clone());
        if self
            .doc()
            .song
            .track(&device)
            .is_some_and(|t| t.automation_lane(&param).is_some())
        {
            // A lane that exists records when it is armed, like any lane.
            return false;
        }
        if self.lane_host(&device, &param).as_ref() != Some(&id) {
            if self.doc().bank_driver(&device, &param).is_some()
                && let Some(take) = self.autorec.take.as_mut()
                && take.refused.insert(id)
            {
                self.report(format!(
                    "{device} {param} is driven by a macro, so no lane is created for it: automate the macro instead"
                ));
            }
            return false;
        }
        let range = self.lane_range(&device, &param);
        let Some(take) = self.autorec.take.as_mut() else {
            return false;
        };
        // A pattern lane holds each number until the next change: Latch, not an instant touch.
        let mode = if param == PATTERN_PARAM {
            WriteMode::Latch
        } else {
            WriteMode::Touch
        };
        // The control was pressed before it moved: the stretch starts at the press (a pattern
        // change is written on its downbeat, whatever the press).
        let (at, first) = press
            .filter(|_| held && param != PATTERN_PARAM)
            .unwrap_or((tick, value));
        let mut pass = PassRecorder::new(mode, at, first);
        pass.press(at, first);
        pass.change(tick, value, held);
        take.lanes.insert(
            id,
            LaneTake {
                mode,
                pass,
                laps: Vec::new(),
                value,
                range,
                created: true,
            },
        );
        true
    }

    /// Without a take: a control moved by hand while the song plays holds its lane, so the lane
    /// does not take the value back at the next batch (see the module docs).
    fn override_lanes(&mut self, ops: &[SyncOp], merge: Option<u64>) {
        if merge.is_none() || !(self.playing || self.sink.transport_state().playing) {
            return;
        }
        let mut added = false;
        for op in ops {
            let SyncOp::ParamChanged { key, param, .. } = op else {
                continue;
            };
            let id = (key.clone(), param.clone());
            if self.autorec.overridden.contains(&id) {
                continue;
            }
            let has_lane = self
                .doc()
                .song
                .track(key)
                .is_some_and(|t| t.automation_lane(param).is_some());
            if !has_lane
                || !self
                    .doc()
                    .automation_values_at(self.position as f64)
                    .contains_key(&id)
            {
                continue;
            }
            // One more lane may not push the engine's hold past its capacity.
            let mut engine = Vec::new();
            for (d, p) in self.autorec.overridden.iter().chain(std::iter::once(&id)) {
                self.engine_lanes(d, p, &mut engine);
            }
            engine.sort();
            engine.dedup();
            if engine.len() > HOLD_CAPACITY {
                self.report(format!(
                    "At most {HOLD_CAPACITY} lanes can hold a value you moved: press OVERRIDE to let them play again"
                ));
                continue;
            }
            self.autorec.overridden.insert(id);
            added = true;
        }
        if added {
            self.update_automation_hold();
            self.show_transport();
        }
    }

    /// The pointer went down (`primary`: the main button). Only a primary press touches a control;
    /// its tick is where a control that reports no press is back-dated to.
    pub fn pointer_pressed(&mut self, primary: bool) {
        self.autorec.pointer_secondary = !primary;
        self.autorec.pointer_tick = None;
        if primary && self.autorec.take.is_some() {
            let state = self.sink.transport_state();
            self.autorec.pointer_tick = Some(self.automation_tick(&state));
        }
    }

    /// The pointer went up: a press that came from the pointer ends with it.
    pub fn pointer_released(&mut self) {
        self.autorec.pointer_tick = None;
        self.autorec.pointer_secondary = false;
        if self.autorec.ui_pressed {
            self.release_automation();
        }
    }

    /// A control of the UI was pressed (`UiAction::ParamTouched`): see [`Self::press_param`].
    pub(super) fn press_from_pointer(&mut self, device: &DeviceKey, param: &str) {
        if self.autorec.pointer_secondary || self.autorec.take.is_none() {
            return;
        }
        self.autorec.ui_pressed = true;
        self.press_param(device, param);
    }

    /// The value a lane's control shows at `tick`: what the lane plays there, else the document's
    /// value.
    fn shown_value(&self, id: &LaneId, tick: i64) -> Option<f32> {
        self.doc()
            .automation_values_at(tick as f64)
            .get(id)
            .copied()
            .or_else(|| self.lane_value(&id.0, &id.1))
    }

    /// The shown values at the pointer press, when a held move of a lane that a take writes
    /// arrives with no press reported for it (its stretch is not open yet).
    fn back_date(
        &self,
        ops: &[SyncOp],
        merge: Option<u64>,
    ) -> Option<(i64, atomik_model::ShownValues)> {
        let take = self.autorec.take.as_ref()?;
        let tick = self.autorec.pointer_tick.filter(|_| merge.is_some())?;
        let waiting = ops.iter().any(|op| {
            matches!(op, SyncOp::ParamChanged { key, param, .. }
                if take.lanes.get(&(key.clone(), param.clone())).is_some_and(|l| !l.pass.is_writing()))
        });
        waiting.then(|| (tick, self.doc().automation_values_at(tick as f64)))
    }

    /// The control of `param` on `device` was pressed while a take runs: the stretch its lane
    /// writes (Touch, Latch) starts here, with the value the control shows, and the engine holds
    /// the lane at that value from now on (see the module docs). A parameter without a lane of
    /// its own is only remembered (a created lane or a clip lane starts at the press if it then
    /// moves). Not a pattern parameter.
    pub(super) fn press_param(&mut self, device: &DeviceKey, param: &str) {
        if self.autorec.take.is_none() {
            return;
        }
        let state = self.sink.transport_state();
        self.advance_automation(&state);
        let tick = self.automation_tick(&state);
        let id = (device.clone(), param.to_owned());
        let Some(shown) = self.shown_value(&id, tick) else {
            return;
        };
        self.autorec.pressed.insert(id.clone(), (tick, shown));
        if param == PATTERN_PARAM {
            return;
        }
        let Some(take) = self.autorec.take.as_mut() else {
            return;
        };
        let mut writing = false;
        if let Some(lane) = take.lanes.get_mut(&id) {
            lane.pass.press(tick, shown);
            writing = true;
        }
        if let Some(lane) = take.clip_lanes.get_mut(&id) {
            lane.pass.press(tick, shown);
            writing = true;
        }
        if writing {
            // The engine holds the lane: it must hold the value the control shows, not the one
            // the document kept while the lane played.
            if self.lane_host(device, param).as_ref() == Some(&id) {
                self.send_param(device, param, shown);
            }
            self.update_automation_hold();
        }
    }

    /// A control that is driven by a MIDI message or a surface was pressed: see
    /// [`Self::press_param`].
    pub(super) fn press_resolved(&mut self, r: &Resolved) {
        if let Resolved::Param { key, desc } = r {
            self.press_param(key, desc.key);
        }
    }

    /// The pointer was released (a drag ended): Touch lets go.
    pub(super) fn release_automation(&mut self) {
        self.autorec.pressed.clear();
        self.autorec.ui_pressed = false;
        let tick = self.automation_tick(&self.sink.transport_state());
        let Some(take) = self.autorec.take.as_mut() else {
            return;
        };
        for lane in take.lanes.values_mut() {
            lane.pass.release(tick);
        }
        for lane in take.clip_lanes.values_mut() {
            lane.pass.release(tick);
        }
        self.update_automation_hold();
    }

    /// A loop wrap since the last look ends the pass at the loop end and starts the next at the
    /// loop start. Called with every transport state the take sees.
    pub(super) fn advance_automation(&mut self, state: &TransportState) {
        let Some(take) = self.autorec.take.as_mut() else {
            return;
        };
        if state.loop_count == take.loop_count {
            return;
        }
        let lap = take.wraps;
        take.wraps += state.loop_count.saturating_sub(take.loop_count).max(1);
        take.loop_count = state.loop_count;
        for lane in take.clip_lanes.values_mut() {
            let next = PassRecorder::new(self.autorec.clip_mode, state.loop_start, lane.value);
            let ended = std::mem::replace(&mut lane.pass, next);
            let wrote = ended.finish(state.loop_end);
            if !wrote.is_empty() {
                lane.laps.push((lap, wrote));
            }
        }
        for lane in take.lanes.values_mut() {
            let next = PassRecorder::new(lane.mode, state.loop_start, lane.value);
            let ended = std::mem::replace(&mut lane.pass, next);
            let wrote = ended.finish(state.loop_end);
            if !wrote.is_empty() {
                lane.laps.push(wrote);
            }
        }
        if let Some(t) = take.tempo.as_mut() {
            let next = PassRecorder::new(WriteMode::Overwrite, state.loop_start, t.value);
            let ended = std::mem::replace(&mut t.pass, next);
            t.done.extend(ended.finish(state.loop_end));
        }
        self.update_automation_hold();
    }

    /// Sends the lanes the engine must leave alone, the ones a take is writing and the ones
    /// the user overrides, when the set changed. A lane a take will add has no lane in the
    /// engine yet, so it holds nothing.
    pub(super) fn update_automation_hold(&mut self) {
        let mut lanes: Vec<LaneId> = self
            .autorec
            .take
            .as_ref()
            .map(|take| {
                take.lanes
                    .iter()
                    .filter(|(_, l)| l.pass.is_writing() && !l.created)
                    .map(|(id, _)| id.clone())
                    .collect()
            })
            .unwrap_or_default();
        if let Some(take) = &self.autorec.take {
            lanes.extend(
                take.clip_lanes
                    .iter()
                    .filter(|(_, l)| l.pass.is_writing())
                    .map(|(id, _)| id.clone()),
            );
        }
        lanes.extend(self.autorec.overridden.iter().cloned());
        let mut held = Vec::new();
        for (device, param) in &lanes {
            self.engine_lanes(device, param, &mut held);
        }
        held.sort();
        held.dedup();
        if self.autorec.sent != held {
            self.sink.hold_automation(&held);
            self.autorec.sent = held;
        }
    }

    /// The lanes a running take is writing now, and the ones the user overrides (they show the
    /// user's value, not the lane's).
    pub(super) fn writing_automation_lanes(&self) -> Vec<LaneId> {
        let mut out: Vec<LaneId> = self.autorec.take.as_ref().map_or_else(Vec::new, |take| {
            take.lanes
                .iter()
                .filter(|(_, l)| l.pass.is_writing())
                .map(|(id, _)| id.clone())
                .collect()
        });
        if let Some(take) = &self.autorec.take {
            out.extend(
                take.clip_lanes
                    .iter()
                    .filter(|(_, l)| l.pass.is_writing())
                    .map(|(id, _)| id.clone()),
            );
        }
        out.extend(self.autorec.overridden.iter().cloned());
        out
    }

    /// True while an automation take is being recorded.
    pub(super) fn automation_take_running(&self) -> bool {
        self.autorec.take.is_some()
    }

    /// The engine `(device, param)` pairs that play the lane of `param` on `device`: itself,
    /// or for a container's macro every target it expands to.
    fn engine_lanes(
        &self,
        device: &DeviceKey,
        param: &str,
        out: &mut Vec<(DeviceInstanceId, ParamId)>,
    ) {
        let doc = self.doc();
        let one = |key: &DeviceKey, param: &str| {
            let id = self.ids.get(key).copied()?;
            let pid = containers::type_of(doc, key)
                .and_then(|t| self.registry.get(&t))
                .and_then(|f| f.descriptor.param_by_key(param))
                .map(|p| p.id)?;
            Some((id, pid))
        };
        if let Some((id, kind)) = atomik_model::vca_lane_parts(param) {
            // A group's lane plays on the `internal.vca_db`, `internal.vca_mute` or
            // `internal.vca_solo` of every member.
            for (member, target) in doc.vca_kind_targets(id, kind) {
                out.extend(one(&member, target));
            }
        } else if containers::is_container(doc, device) {
            let targets = expand_macro_lane(doc, &self.registry, device, param, &[]);
            for (target, target_param, _) in targets.into_iter().flatten() {
                out.extend(one(&target, &target_param));
            }
        } else if let Some(targets) = expand_bank_lane(doc, &self.registry, device, param, &[]) {
            // A macro bank's lane holds every param its macro drives.
            for (target, target_param, _) in targets {
                out.extend(one(&target, &target_param));
            }
        } else {
            out.extend(one(device, param));
        }
    }

    /// Ends the automation take at the transport position and writes it: one
    /// `Command::Batch` of `AddClip`s (one undo step). A take that wrote nothing changes
    /// nothing.
    ///
    /// Returns the parameter moves a take that records into the clips caught, one entry per
    /// parameter and lap, for the note clips the take is about to write.
    pub(super) fn finish_automation_take(&mut self, state: &TransportState) -> Vec<ParamPass> {
        self.advance_automation(state);
        let Some(take) = self.autorec.take.take() else {
            return Vec::new();
        };
        self.update_automation_hold();
        let end = self.automation_tick(state);
        if let Some(t) = take.tempo {
            self.finish_tempo_pass(t, end);
        }
        let mut passes = Vec::new();
        for ((device, param), lane) in take.clip_lanes {
            let mut laps = lane.laps;
            let last = lane.pass.finish(end);
            if !last.is_empty() {
                laps.push((take.wraps, last));
            }
            let tolerance = self.autorec.thinning * lane.range;
            for (lap, segments) in laps {
                passes.push(ParamPass {
                    lap,
                    device: device.clone(),
                    param: param.clone(),
                    segments,
                    tolerance,
                });
            }
        }
        let doc = self.document.doc();
        // The lanes the take adds come first, then every clip: one batch, one undo step. A
        // scratch copy tells which index each new lane gets.
        let mut scratch: Option<Document> = None;
        let mut adds = Vec::new();
        let mut commands = Vec::new();
        for ((device, param), lane) in take.lanes {
            let mut laps = lane.laps;
            let last = lane.pass.finish(end);
            if !last.is_empty() {
                laps.push(last);
            }
            let tolerance = self.autorec.thinning * lane.range;
            // A pattern number holds until the next: stepped points, never a ramp between two.
            let curve = if param == PATTERN_PARAM {
                Curve::Step
            } else {
                Curve::Linear
            };
            let laps: Vec<_> = laps
                .iter()
                .map(|segments| segment_clips_with(segments, tolerance, curve))
                .filter(|clips| !clips.is_empty())
                .collect();
            if laps.is_empty() {
                continue;
            }
            let lap_count = laps.len();
            let index = if lane.created {
                let add = Command::Song(SongCommand::AddAutomationLane {
                    device: device.clone(),
                    param: param.clone(),
                });
                let scratch = scratch.get_or_insert_with(|| Document::new(doc.clone()));
                // A lane that cannot be added (its device is gone, its track frozen) is dropped.
                if scratch.apply(add.clone(), &self.registry).is_err() {
                    continue;
                }
                adds.push(add);
                scratch
                    .doc()
                    .song
                    .track(&device)
                    .and_then(|t| t.automation_lane(&param))
            } else {
                doc.song
                    .track(&device)
                    .and_then(|t| t.automation_lane(&param))
            };
            let Some(index) = index else {
                continue;
            };
            // A loop recording (several passes wrote) stacks the passes as the takes of one group,
            // the last pass playing until the user picks or comps; a single pass is plain clips.
            let total: usize = laps.iter().map(Vec::len).sum();
            let clips = laps
                .into_iter()
                .flatten()
                .map(|(start, length, points)| automation_clip(start, length, points));
            if lap_count > 1 && total <= atomik_model::MAX_TAKES {
                commands.push(Command::Song(SongCommand::NewTakeGroup {
                    device: device.clone(),
                    lane: index,
                    takes: clips.collect(),
                }));
            } else {
                for clip in clips {
                    commands.push(Command::Song(SongCommand::AddClip {
                        device: device.clone(),
                        lane: index,
                        clip,
                    }));
                }
            }
        }
        if commands.is_empty() {
            return passes;
        }
        adds.extend(commands);
        let commands = adds;
        // A rejection is already reported.
        let _ = self.apply_command(Command::Batch(commands));
        self.document.end_merge();
        passes
    }

    /// Writes the tempo pass of a take that ends at `end`: the base map with the written
    /// stretches laid over it, in one `SetTempoMap` that joins the undo step of the last tempo
    /// edit when that was the last command of the take. A take where the tempo never changed
    /// leaves the map alone.
    fn finish_tempo_pass(&mut self, tempo: TempoTake, end: i64) {
        let TempoTake {
            base,
            pass,
            mut done,
            joinable,
            ..
        } = tempo;
        done.extend(pass.finish(end));
        // A stretch whose tempo never moved wrote nothing.
        done.retain(|s| s.points.iter().any(|p| (p.1 - s.points[0].1).abs() > 1e-4));
        if done.is_empty() {
            return;
        }
        let range = (TEMPO_MAX - TEMPO_MIN) as f32;
        let map = tempo_pass_map(&base, &done, self.autorec.thinning * range);
        if map == self.doc().song.tempo {
            return;
        }
        self.join_next = joinable;
        // A rejection is already reported.
        let _ = self.apply_command(Command::Song(SongCommand::SetTempoMap(map)));
        self.join_next = false;
    }

    /// Throws a running automation take away without a clip, and the overrides with it (engine
    /// restart: the new engine holds nothing).
    pub(super) fn cancel_automation_take(&mut self) {
        let had = self.autorec.take.take().is_some() || !self.autorec.overridden.is_empty();
        self.autorec.overridden.clear();
        self.autorec.sent.clear();
        if had {
            self.sink.hold_automation(&[]);
            self.show_transport();
        }
    }
}

/// A clip for a written stretch (the id is allocated by the command).
fn automation_clip(start: i64, length: i64, points: Vec<AutomationPoint>) -> Clip {
    Clip {
        id: ClipId(0),
        start,
        length,
        offset: 0,
        loop_length: None,
        muted: false,
        grid: None,
        scale: None,
        param_lanes: Vec::new(),
        midi: Default::default(),
        groove: None,
        follow_song_key: true,
        pattern_offset: 0,
        controllers: Vec::new(),
        name: None,
        color: None,
        content: ClipContent::Automation(points),
    }
}
