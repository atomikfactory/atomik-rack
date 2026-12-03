//! Stacked audio lanes in the arrangement: an audio track with several lanes has the same lane
//! headers as a note track (label, M and S, the record dot), the lane commands act on the
//! selected lane, and the split and groove items stay with the note lanes.

mod support;

use atomik_model::{ClipId, Lane, RackDoc, SongCommand};
use atomik_ui::keymap::CommandOutcome;
use atomik_ui::kurbo::Point;
use atomik_ui::{ArrangementView, LaneButton, UiEvent};
use support::audio::*;
use support::song::*;
use support::*;

type Reg = atomik_device_sdk::Registry;

/// [`audio_doc`] with a second audio lane on the first audio track (one clip, id 12).
fn stacked() -> (RackDoc, Reg, ArrangementView) {
    let (mut doc, reg) = (audio_doc(), registry());
    let t = doc
        .song_mut()
        .tracks
        .iter_mut()
        .find(|t| t.device == key("audio-track"))
        .unwrap();
    t.lanes.push(Lane::audio().with_clips(vec![audio_clip(
        12,
        2 * BAR,
        BAR,
        HASH_B,
        0,
        0.0,
        (0, 0),
    )]));
    doc.song_mut().next_clip_id = 13;
    let v = audio_arrangement(&doc, &reg);
    (doc, reg, v)
}

fn click(v: &mut ArrangementView, doc: &RackDoc, reg: &Reg, at: Point) -> Vec<atomik_ui::UiAction> {
    [down(at), up(at)]
        .iter()
        .flat_map(|e: &UiEvent| v.handle(e, doc, reg))
        .collect()
}

fn command(
    v: &mut ArrangementView,
    doc: &RackDoc,
    reg: &Reg,
    id: &str,
) -> Option<Vec<SongCommand>> {
    match v.command(id, None, doc, reg) {
        CommandOutcome::Handled(a) => Some(song_commands(&a)),
        _ => None,
    }
}

#[test]
fn the_second_audio_lane_has_a_row_and_a_header_with_mute_solo_and_the_record_dot() {
    let (doc, reg, mut v) = stacked();
    assert!(
        v.lane_rect(&key("audio-track"), 1).is_some(),
        "a row of its own"
    );
    for button in [LaneButton::Mute, LaneButton::Solo, LaneButton::Arm] {
        assert!(
            v.note_lane_button_center(&key("audio-track"), 1, button)
                .is_some(),
            "{button:?}"
        );
    }
    let at = v
        .note_lane_button_center(&key("audio-track"), 1, LaneButton::Mute)
        .unwrap();
    let actions = click(&mut v, &doc, &reg, at);
    assert_eq!(
        song_commands(&actions),
        vec![SongCommand::SetLaneMuted {
            device: key("audio-track"),
            lane: 1,
            muted: true
        }]
    );
    let at = v
        .note_lane_button_center(&key("audio-track"), 1, LaneButton::Solo)
        .unwrap();
    assert_eq!(
        song_commands(&click(&mut v, &doc, &reg, at)),
        vec![SongCommand::SetLaneSolo {
            device: key("audio-track"),
            lane: 1,
            solo: true
        }]
    );
}

#[test]
fn a_click_on_the_record_dot_arms_the_audio_lane_and_the_take_goes_there() {
    let (doc, reg, mut v) = stacked();
    let device = key("audio-track");
    assert_eq!(v.take_lanes(&device), vec![0]);
    let at = v
        .note_lane_button_center(&device, 1, LaneButton::Arm)
        .unwrap();
    click(&mut v, &doc, &reg, at);
    assert!(v.lane_armed_for_record(&device, 1));
    assert_eq!(v.take_lanes(&device), vec![1]);
}

#[test]
fn the_lane_commands_act_on_the_selected_audio_lane() {
    let (doc, reg, mut v) = stacked();
    let device = key("audio-track");
    v.set_selected_track(Some(device.clone()));
    v.set_selected_lane(&device, 1);
    assert_eq!(v.selected_lane(), Some((&device, 1)));
    let menu = v.lane_menu();
    assert!(menu.can_add && menu.can_rename && menu.can_delete && !menu.notes);
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.add_note_lane"),
        Some(vec![SongCommand::AddNoteLane {
            device: device.clone(),
            name: None
        }])
    );
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.toggle_lane_mute"),
        Some(vec![SongCommand::SetLaneMuted {
            device: device.clone(),
            lane: 1,
            muted: true
        }])
    );
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.delete_note_lane"),
        Some(vec![SongCommand::RemoveNoteLane { device, lane: 1 }])
    );
}

#[test]
fn an_audio_track_has_no_split_and_a_single_lane_audio_track_has_no_lane_menu_to_delete() {
    let (doc, reg, mut v) = stacked();
    let device = key("audio-track");
    v.set_selected_track(Some(device.clone()));
    v.set_selected_lane(&device, 1);
    assert!(
        matches!(
            v.command("sequencer.lane_split", Some("by_key"), &doc, &reg),
            CommandOutcome::Declined
        ),
        "a split shares notes between note lanes"
    );
    // The other audio track keeps one lane: it can add one, not delete its only one.
    let two = key("audio-track-2");
    v.set_selected_track(Some(two.clone()));
    let menu = v.lane_menu();
    assert!(menu.can_add && !menu.can_delete);
}

#[test]
fn clips_of_every_audio_lane_are_folder_and_row_content() {
    let (doc, _, v) = stacked();
    // Lane 1's clip is painted in its own row, below lane 0's.
    let l0 = v.lane_rect(&key("audio-track"), 0).unwrap();
    let l1 = v.lane_rect(&key("audio-track"), 1).unwrap();
    assert!(l0.y1 <= l1.y0 + 1e-9);
    assert!(v.clip_rect(ClipId(12)).is_some());
    assert_eq!(doc.song.tracks[1].stack_lane_count(), 2);
}
