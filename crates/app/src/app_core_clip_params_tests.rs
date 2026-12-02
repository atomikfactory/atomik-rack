//! Recording knob moves into the parameter lanes of the note clips a take writes: the switch,
//! the three write modes, loop passes, parameters that keep to their track lanes, Layer
//! recording and the one undo step per take.

use super::tests::rack_only_core;
use super::*;
use crate::record::RecordedNote;
use crate::sink::RecordingSink;
use atomik_core::{NoteKind, PPQ};
use atomik_engine::TransportState;
use atomik_model::automation_rec::WriteMode;
use atomik_model::{ClipContent, Command, Curve, DeviceKey, ParamLane, SongCommand};
use atomik_ui::{TransportAction, UiAction};

const SYNTH: &str = "atomik.poly-synth";
const CUTOFF: &str = "filter.cutoff";
const RESO: &str = "filter.resonance";
const BAR: i64 = 4 * PPQ;

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_string())
}

/// A core with synth `a` (engine id 1) on an armed track with a note lane, nothing else.
fn core() -> AppCore<RecordingSink> {
    let mut c = rack_only_core();
    for cmd in [
        Command::AddDevice {
            index: usize::MAX,
            type_id: SYNTH.to_string(),
            key: Some(key("a")),
        },
        Command::Song(SongCommand::AddTrack { device: key("a") }),
        Command::Song(SongCommand::SetTrackFlags {
            device: key("a"),
            muted: false,
            solo: false,
            armed: true,
        }),
    ] {
        c.apply_command(cmd).unwrap();
    }
    c.sink_mut().take();
    c
}

/// The engine is at song tick `tick` of loop lap `lap`.
fn at(c: &mut AppCore<RecordingSink>, tick: i64, lap: u64) {
    c.sink_mut().state = TransportState {
        playing: true,
        tick,
        engine_frame: 1000 + tick as u64,
        loop_count: lap,
        loop_start: 0,
        loop_end: BAR,
        loop_enabled: lap > 0,
        ..TransportState::default()
    };
}

fn set(c: &mut AppCore<RecordingSink>, param: &str, value: f32, merge: Option<u64>) {
    c.apply_command(Command::SetParam {
        key: key("a"),
        param: param.into(),
        value,
        merge,
    })
    .unwrap();
}

fn record(c: &mut AppCore<RecordingSink>) {
    c.handle_action(UiAction::Transport(TransportAction::ToggleRecord));
}

fn release(c: &mut AppCore<RecordingSink>) {
    c.handle_action(UiAction::EndMerge);
}

/// Starts a take with the switch on and the transport at tick 0.
fn start(c: &mut AppCore<RecordingSink>) {
    c.set_clip_param_recording(true);
    record(c);
    assert!(c.is_recording());
    at(c, 0, 0);
    c.frame();
}

/// The parameter lanes of the clips of note lane 0, one entry per clip.
fn lanes(c: &AppCore<impl EngineSink>) -> Vec<Vec<ParamLane>> {
    c.doc().song.track(&key("a")).unwrap().lanes[0]
        .clips
        .iter()
        .map(|cl| cl.param_lanes.clone())
        .collect()
}

fn points(lane: &ParamLane) -> Vec<(i64, f32)> {
    lane.points.iter().map(|p| (p.tick, p.value)).collect()
}

fn undo_depth(c: &mut AppCore<RecordingSink>) -> usize {
    let mut n = 0;
    while c.undo() {
        n += 1;
    }
    while c.redo() {}
    n
}

#[test]
fn the_switch_and_the_mode_are_session_choices_with_commands() {
    let mut c = core();
    assert!(!c.clip_param_recording());
    assert_eq!(c.clip_param_mode(), WriteMode::Touch);
    c.handle_action(UiAction::Transport(TransportAction::ToggleClipParams));
    assert!(c.clip_param_recording());
    c.handle_action(UiAction::Transport(TransportAction::ClipParamMode(
        WriteMode::Latch,
    )));
    assert_eq!(c.clip_param_mode(), WriteMode::Latch);
    assert!(!c.document().can_undo() || c.clip_param_recording());
}

#[test]
fn a_held_knob_becomes_a_lane_of_the_clip_and_the_track_gets_no_automation_lane() {
    let mut c = core();
    start(&mut c);
    at(&mut c, 1000, 0);
    set(&mut c, CUTOFF, 1000.0, Some(7));
    at(&mut c, 2000, 0);
    set(&mut c, CUTOFF, 5000.0, Some(7));
    at(&mut c, 3000, 0);
    set(&mut c, CUTOFF, 9000.0, Some(7));
    at(&mut c, 4000, 0);
    release(&mut c);
    at(&mut c, 8000, 0);
    record(&mut c);
    assert!(!c.is_recording());
    let track = c.doc().song.track(&key("a")).unwrap();
    assert_eq!(track.lanes.len(), 1, "no automation lane was added");
    let clip = &track.lanes[0].clips[0];
    assert!(matches!(&clip.content, ClipContent::Notes(n) if n.is_empty()));
    assert_eq!((clip.start, clip.length), (0, BAR));
    assert_eq!(clip.param_lanes.len(), 1);
    let lane = &clip.param_lanes[0];
    assert_eq!((lane.device.0.as_str(), lane.param.as_str()), ("a", CUTOFF));
    // The three moves are on a straight line: thinning keeps the ends.
    assert_eq!(points(lane), [(1000, 1000.0), (3000, 9000.0)]);
}

#[test]
fn with_the_switch_off_nothing_goes_into_the_clip() {
    let mut c = core();
    record(&mut c);
    at(&mut c, 0, 0);
    c.frame();
    at(&mut c, 1000, 0);
    set(&mut c, CUTOFF, 1000.0, Some(7));
    release(&mut c);
    at(&mut c, 8000, 0);
    record(&mut c);
    assert!(
        c.doc().song.track(&key("a")).unwrap().lanes[0]
            .clips
            .is_empty()
    );
}

#[test]
fn the_notes_of_the_take_and_the_moves_are_one_clip_and_one_undo_step() {
    let mut c = core();
    start(&mut c);
    let frame = |tick: i64| 1000 + tick as u64;
    c.sink_mut().recorded = vec![
        RecordedNote {
            device: DeviceInstanceId(1),
            kind: NoteKind::On {
                key: 60,
                velocity: 0.8,
            },
            frame: frame(100),
        },
        RecordedNote {
            device: DeviceInstanceId(1),
            kind: NoteKind::Off { key: 60 },
            frame: frame(900),
        },
    ];
    at(&mut c, 1000, 0);
    c.frame();
    set(&mut c, RESO, 0.3, Some(3));
    at(&mut c, 2000, 0);
    set(&mut c, RESO, 0.6, Some(3));
    release(&mut c);
    at(&mut c, 5000, 0);
    let before = undo_depth(&mut c);
    record(&mut c);
    let clips = &c.doc().song.track(&key("a")).unwrap().lanes[0].clips;
    assert_eq!(clips.len(), 1, "one clip holds the notes and the lane");
    assert!(matches!(&clips[0].content, ClipContent::Notes(n) if n.len() == 1));
    assert_eq!(clips[0].param_lanes.len(), 1);
    assert_eq!(clips[0].param_lanes[0].param, RESO);
    assert_eq!(undo_depth(&mut c), before + 1);
    assert!(c.undo());
    assert!(
        c.doc().song.track(&key("a")).unwrap().lanes[0]
            .clips
            .is_empty()
    );
}

#[test]
fn a_parameter_with_an_automation_lane_of_its_own_keeps_to_it() {
    let mut c = core();
    c.apply_command(Command::Song(SongCommand::AddAutomationLane {
        device: key("a"),
        param: CUTOFF.into(),
    }))
    .unwrap();
    start(&mut c);
    at(&mut c, 1000, 0);
    set(&mut c, CUTOFF, 1000.0, Some(7));
    set(&mut c, RESO, 0.5, Some(8));
    release(&mut c);
    at(&mut c, 3000, 0);
    record(&mut c);
    let lanes = lanes(&c);
    assert_eq!(lanes.len(), 1);
    let params: Vec<&str> = lanes[0].iter().map(|l| l.param.as_str()).collect();
    assert_eq!(
        params,
        [RESO],
        "the lane of the track plays over the clip's"
    );
}

#[test]
fn touch_writes_only_the_held_stretches_and_holds_the_value_between_them() {
    let mut c = core();
    start(&mut c);
    at(&mut c, 1000, 0);
    set(&mut c, CUTOFF, 1000.0, Some(7));
    at(&mut c, 2000, 0);
    set(&mut c, CUTOFF, 3000.0, Some(7));
    release(&mut c);
    at(&mut c, 5000, 0);
    set(&mut c, CUTOFF, 8000.0, Some(8));
    at(&mut c, 6000, 0);
    set(&mut c, CUTOFF, 9000.0, Some(8));
    release(&mut c);
    at(&mut c, 7000, 0);
    record(&mut c);
    let l = &lanes(&c)[0][0];
    assert_eq!(
        points(l),
        [
            (1000, 1000.0),
            (2000, 3000.0),
            (5000, 8000.0),
            (6000, 9000.0)
        ]
    );
    assert_eq!(l.points[1].curve, Curve::Step, "holds until the next touch");
    assert_eq!(l.points[0].curve, Curve::Linear);
}

#[test]
fn latch_writes_from_the_first_move_to_the_stop() {
    let mut c = core();
    c.set_clip_param_mode(WriteMode::Latch);
    start(&mut c);
    at(&mut c, 1000, 0);
    set(&mut c, CUTOFF, 1000.0, Some(7));
    release(&mut c);
    at(&mut c, 4000, 0);
    record(&mut c);
    let l = &lanes(&c)[0][0];
    // The value after the release is the last one the knob had: held to the clip's end.
    assert_eq!(points(l), [(1000, 1000.0)]);
}

#[test]
fn a_loop_recording_makes_one_take_per_pass_each_with_its_own_lane() {
    let mut c = core();
    c.apply_command(Command::Song(SongCommand::SetLoop {
        range: (0, BAR),
        enabled: true,
    }))
    .unwrap();
    start(&mut c);
    at(&mut c, 1000, 0);
    set(&mut c, CUTOFF, 2000.0, None);
    at(&mut c, 600, 1);
    c.frame();
    at(&mut c, 900, 1);
    set(&mut c, CUTOFF, 7000.0, None);
    at(&mut c, 1200, 1);
    record(&mut c);
    let track = c.doc().song.track(&key("a")).unwrap();
    let takes: Vec<_> = track.lanes[0]
        .take_groups
        .iter()
        .flat_map(|g| &g.takes)
        .collect();
    assert_eq!(takes.len(), 2, "one take per pass");
    assert_eq!(points(&takes[0].param_lanes[0]), [(1000, 2000.0)]);
    assert_eq!(points(&takes[1].param_lanes[0]), [(900, 7000.0)]);
}

#[test]
fn layer_recording_replaces_only_the_stretch_it_wrote() {
    use atomik_model::{AutomationPoint, merge_param_lanes};
    let pt = |tick, value| AutomationPoint {
        tick,
        value,
        curve: Curve::Linear,
    };
    let old = vec![ParamLane::new(
        key("a"),
        CUTOFF,
        vec![pt(0, 1.0), pt(500, 2.0), pt(1000, 3.0), pt(2000, 4.0)],
    )];
    let take = vec![ParamLane::new(
        key("a"),
        CUTOFF,
        vec![pt(100, 9.0), pt(600, 8.0)],
    )];
    let merged = merge_param_lanes(&old, &take, 400);
    // The take lies at 500..=1000 in the target: the old points at 500 and 1000 go.
    assert_eq!(
        points(&merged[0]),
        [(0, 1.0), (500, 9.0), (1000, 8.0), (2000, 4.0)]
    );
}
