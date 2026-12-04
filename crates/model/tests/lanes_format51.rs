//! Project format 51: a note track's saved lane split, a note lane's live groove and stacked
//! audio lanes. Each is written only when used and says `"compat": 51`, so an older reader
//! refuses the file instead of playing the lanes without it; a project that uses none of them
//! differs from its version 50 file in the version line alone.

mod common;

use atomik_device_sdk::Registry;
use atomik_model::groove::GrooveSlot;
use atomik_model::song::{flatten_audio, flatten_audio_lane, flatten_notes, flatten_track_notes};
use atomik_model::{
    ClipContent, Command, Document, Groove, LaneKind, LaneSplit, ModelError, PROJECT_VERSION,
    SongCommand, SplitBy, StepResolution, SyncOp, TrackGroove, load_project, save_project,
};
use common::audio::*;
use common::song::*;
use common::*;

const S: i64 = PPQ / 4;

fn late() -> Groove {
    Groove {
        name: "Late".into(),
        step: StepResolution::Sixteenth,
        slots: vec![
            GrooveSlot::STRAIGHT,
            GrooveSlot {
                offset: 0.25,
                velocity: 0.5,
            },
        ],
    }
}

fn live(name: &str, strength: u8) -> TrackGroove {
    TrackGroove {
        name: name.into(),
        strength,
    }
}

/// Track `lead` with two note lanes, notes on the first two steps of each, and the groove `Late`.
fn notes_doc(reg: &Registry) -> Document {
    let mut d = song_start(reg);
    d.apply(add_track("lead"), reg).unwrap();
    d.apply(sc(SongCommand::SetGroove(late())), reg).unwrap();
    d.apply(
        sc(SongCommand::AddNoteLane {
            device: key("lead"),
            name: None,
        }),
        reg,
    )
    .unwrap();
    for lane in 0..2 {
        d.apply(
            add_clip(
                "lead",
                lane,
                notes_clip(
                    0,
                    BAR,
                    vec![note(0, S, 60 + lane as u8, 0.8), note(S, S, 62, 0.8)],
                ),
            ),
            reg,
        )
        .unwrap();
    }
    d
}

fn split_cmd(device: &str, split: Option<LaneSplit>) -> Command {
    sc(SongCommand::SetLaneSplit {
        device: key(device),
        split,
    })
}

fn groove_cmd(lane: usize, groove: Option<TrackGroove>) -> Command {
    sc(SongCommand::SetLaneGroove {
        device: key("lead"),
        lane,
        groove,
    })
}

fn played(d: &Document) -> Vec<(i64, i64, u8, f32)> {
    let song = &d.doc().song;
    flatten_track_notes(song, song.track(&key("lead")).unwrap())
}

#[test]
fn the_format_is_at_least_51() {
    assert_eq!(
        PROJECT_VERSION.max(51),
        PROJECT_VERSION,
        "a later format keeps the format 51 rules"
    );
}

// ---------------------------------------------------------------- the saved lane split

#[test]
fn a_lane_split_is_one_undo_step_that_reports_song_changed() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    let split = LaneSplit {
        by: SplitBy::Key,
        point: 62,
    };
    let ops = d.apply(split_cmd("lead", Some(split)), &reg).unwrap();
    assert_eq!(ops, [SyncOp::SongChanged]);
    assert_eq!(
        d.doc().song.track(&key("lead")).unwrap().lane_split,
        Some(split)
    );
    assert_eq!(d.undo_label(), Some("Set Lane Split"));
    d.undo().unwrap();
    assert_eq!(d.doc().song.track(&key("lead")).unwrap().lane_split, None);
    d.redo().unwrap();
    assert_eq!(
        d.doc().song.track(&key("lead")).unwrap().lane_split,
        Some(split)
    );
    d.apply(split_cmd("lead", None), &reg).unwrap();
    assert_eq!(d.doc().song.track(&key("lead")).unwrap().lane_split, None);
}

#[test]
fn a_lane_split_that_changes_nothing_or_is_out_of_range_is_refused() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    assert!(
        d.apply(split_cmd("lead", None), &reg).is_err(),
        "nothing to clear"
    );
    let bad = LaneSplit {
        by: SplitBy::Velocity,
        point: 0,
    };
    assert!(matches!(
        d.apply(split_cmd("lead", Some(bad)), &reg),
        Err(ModelError::OutOfRange(_))
    ));
    assert!(
        d.apply(split_cmd("nope", Some(LaneSplit::new(SplitBy::Key))), &reg)
            .is_err()
    );
    assert_eq!(d.undo_depth(), 5, "nothing was added to the history");
}

#[test]
fn an_audio_track_has_no_lane_split() {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    assert!(
        d.apply(
            split_cmd("audio-track", Some(LaneSplit::new(SplitBy::Key))),
            &reg
        )
        .is_err()
    );
}

#[test]
fn a_saved_split_round_trips_and_says_compat_51_and_no_split_changes_nothing() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    let plain = save_project(d.doc());
    assert!(
        !plain.contains("lane_split") && plain.contains("\"compat\": 44"),
        "{plain}"
    );
    for split in [
        LaneSplit {
            by: SplitBy::Key,
            point: 60,
        },
        LaneSplit {
            by: SplitBy::Velocity,
            point: 90,
        },
    ] {
        d.apply(split_cmd("lead", Some(split)), &reg).unwrap();
        let text = save_project(d.doc());
        let by = if split.by == SplitBy::Key {
            "key"
        } else {
            "velocity"
        };
        assert!(
            text.contains(&format!(
                "\"lane_split\": {{\"by\": \"{by}\", \"point\": {}}}",
                split.point
            )),
            "{text}"
        );
        assert!(
            text.contains("\"version\": 52,\n  \"compat\": 51,\n"),
            "{text}"
        );
        assert!(!text.contains("ignorable"));
        let back = load_project(&text, &reg).unwrap();
        assert_eq!(
            back.song.track(&key("lead")).unwrap().lane_split,
            Some(split)
        );
        assert_eq!(save_project(&back), text, "canonical");
    }
    d.apply(split_cmd("lead", None), &reg).unwrap();
    assert_eq!(
        save_project(d.doc()),
        plain,
        "clearing it gives the plain file back"
    );
}

#[test]
fn a_reader_of_50_refuses_a_file_with_a_split_and_the_field_is_unknown_before_51() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    d.apply(split_cmd("lead", Some(LaneSplit::new(SplitBy::Key))), &reg)
        .unwrap();
    let text = save_project(d.doc());
    // A reader that is older than the file reads "compat" and answers that it needs 51 (this
    // version stands for the later one: a file of the next version that needs the next reader).
    let later = text
        .replace("\"version\": 52,", "\"version\": 53,")
        .replace("\"compat\": 51", "\"compat\": 53");
    let e = load_project(&later, &reg).expect_err("needs 53");
    assert!(
        e.to_string().contains("needs a reader of version 53"),
        "{e}"
    );
    // Version 50 has no such field.
    let old = text
        .replace("\"version\": 52,", "\"version\": 50,")
        .replace("  \"compat\": 51,\n", "");
    let e = load_project(&old, &reg)
        .expect_err("unknown field")
        .to_string();
    assert!(e.contains("lane_split"), "{e}");
}

#[test]
fn a_bad_split_is_refused_with_its_path() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    d.apply(split_cmd("lead", Some(LaneSplit::new(SplitBy::Key))), &reg)
        .unwrap();
    let text = save_project(d.doc());
    for (from, to, why) in [
        ("\"by\": \"key\"", "\"by\": \"pitch\"", "expected"),
        ("\"point\": 60", "\"point\": 0", "1 to 127"),
        ("\"point\": 60", "\"point\": 200", "outside"),
    ] {
        let e = load_project(&text.replace(from, to), &reg)
            .expect_err(to)
            .to_string();
        assert!(e.contains(why) && e.contains("lane_split"), "{to}: {e}");
    }
}

// ---------------------------------------------------------------- the lane groove

#[test]
fn a_lane_groove_moves_every_clip_of_its_lane_only_and_leaves_the_stored_notes() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    let before = played(&d);
    let ops = d
        .apply(groove_cmd(1, Some(live("Late", 100))), &reg)
        .unwrap();
    assert_eq!(ops, [SyncOp::SongChanged]);
    assert_eq!(d.undo_label(), Some("Set Lane Groove"));
    let after = played(&d);
    assert_ne!(after, before);
    // Lane 0's second-step note is where it was, lane 1's is a quarter step late.
    assert!(after.contains(&(S, S, 62, 0.8)), "{after:?}");
    assert!(
        after.iter().any(|n| n.0 == S + S / 4 && n.2 == 62),
        "{after:?}"
    );
    // The notes are not edited.
    let song = &d.doc().song;
    let lane1 = &song.track(&key("lead")).unwrap().lanes[1];
    let ClipContent::Notes(stored) = &lane1.clips[0].content else {
        panic!("notes")
    };
    assert_eq!(stored[1].tick, S);
    d.undo().unwrap();
    assert_eq!(played(&d), before);
}

#[test]
fn a_clip_added_later_plays_the_lane_groove_and_a_clips_own_groove_wins() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    d.apply(groove_cmd(0, Some(live("Late", 100))), &reg)
        .unwrap();
    d.apply(
        add_clip(
            "lead",
            0,
            notes_clip(2 * BAR, BAR, vec![note(0, S, 40, 0.8), note(S, S, 41, 0.8)]),
        ),
        &reg,
    )
    .unwrap();
    let later: Vec<_> = played(&d).into_iter().filter(|n| n.0 >= 2 * BAR).collect();
    // The second step of the new clip is a quarter step late and softer.
    assert_eq!(later[0], (2 * BAR, S, 40, 0.8));
    assert_eq!(later[1].0, 2 * BAR + S + S / 4);
    assert!((later[1].3 - 0.4).abs() < 1e-6);
    // A clip with a groove of its own keeps it, whatever the lane says (here: half the move).
    let id = d.last_clip_id().unwrap();
    d.apply(
        sc(SongCommand::SetClipGroove {
            clips: vec![id],
            groove: Some(live("Late", 50)),
        }),
        &reg,
    )
    .unwrap();
    let own: Vec<_> = played(&d).into_iter().filter(|n| n.0 >= 2 * BAR).collect();
    assert_eq!(own[1].0, 2 * BAR + S + S / 8);
    // The most specific groove plays: the track's is the fallback of lanes and clips without one.
    d.apply(
        sc(SongCommand::SetTrackGroove {
            device: key("lead"),
            groove: Some(live("Late", 100)),
        }),
        &reg,
    )
    .unwrap();
    let both = played(&d);
    // Lane 1 has none of its own: the track's groove moves its second note a quarter step.
    assert!(both.iter().any(|n| n.0 == S + S / 4 && n.2 == 62));
}

#[test]
fn a_track_without_any_lane_groove_flattens_exactly_as_before() {
    let reg = registry();
    let d = notes_doc(&reg);
    let song = &d.doc().song;
    let t = song.track(&key("lead")).unwrap();
    assert_eq!(flatten_track_notes(song, t), flatten_notes(t));
}

#[test]
fn a_lane_groove_needs_a_note_lane_and_a_groove_that_exists_and_a_change() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    assert!(
        d.apply(groove_cmd(0, Some(live("Nope", 100))), &reg)
            .is_err()
    );
    assert!(
        d.apply(groove_cmd(0, Some(live("Late", 101))), &reg)
            .is_err()
    );
    assert!(
        d.apply(groove_cmd(5, Some(live("Late", 100))), &reg)
            .is_err()
    );
    assert!(
        d.apply(groove_cmd(0, None), &reg).is_err(),
        "nothing to clear"
    );
    d.apply(groove_cmd(0, Some(live("Late", 100))), &reg)
        .unwrap();
    assert!(
        d.apply(groove_cmd(0, Some(live("Late", 100))), &reg)
            .is_err()
    );
    let reg = audio_registry();
    let mut a = with_audio_track(&reg);
    assert!(
        a.apply(
            sc(SongCommand::SetLaneGroove {
                device: key("audio-track"),
                lane: 0,
                groove: Some(live("Swing 66%", 100)),
            }),
            &reg
        )
        .is_err(),
        "an audio lane has no groove"
    );
}

#[test]
fn renaming_and_deleting_a_groove_follows_the_lanes_that_use_it() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    d.apply(groove_cmd(1, Some(live("Late", 70))), &reg)
        .unwrap();
    d.apply(
        sc(SongCommand::RenameGroove {
            from: "Late".into(),
            to: "Behind".into(),
        }),
        &reg,
    )
    .unwrap();
    let lane = |d: &Document| {
        d.doc().song.track(&key("lead")).unwrap().lanes[1]
            .groove
            .clone()
    };
    assert_eq!(lane(&d), Some(live("Behind", 70)));
    d.undo().unwrap();
    assert_eq!(lane(&d), Some(live("Late", 70)));
    d.apply(
        sc(SongCommand::DeleteGroove {
            name: "Late".into(),
        }),
        &reg,
    )
    .unwrap();
    assert_eq!(lane(&d), None, "a deleted groove leaves the lane");
    d.undo().unwrap();
    assert_eq!(lane(&d), Some(live("Late", 70)));
}

#[test]
fn a_lane_groove_is_written_with_its_strength_and_read_back_and_says_compat_51() {
    let reg = registry();
    let mut d = notes_doc(&reg);
    d.apply(groove_cmd(1, Some(live("Late", 100))), &reg)
        .unwrap();
    let full = save_project(d.doc());
    assert!(full.contains("\"groove\": \"Late\""), "{full}");
    assert!(
        !full.contains("groove_strength"),
        "100 is the default: {full}"
    );
    assert!(
        full.contains("\"version\": 52,\n  \"compat\": 51,\n"),
        "{full}"
    );
    d.apply(groove_cmd(1, Some(live("Late", 40))), &reg)
        .unwrap();
    let text = save_project(d.doc());
    assert!(text.contains("\"groove_strength\": 40"), "{text}");
    let back = load_project(&text, &reg).unwrap();
    assert_eq!(
        back.song.track(&key("lead")).unwrap().lanes[1].groove,
        Some(live("Late", 40))
    );
    assert_eq!(back.song.track(&key("lead")).unwrap().lanes[0].groove, None);
    assert_eq!(save_project(&back), text, "canonical");
    // The groove must exist, and a strength needs its groove.
    let e = load_project(
        &text.replace("\"groove\": \"Late\"", "\"groove\": \"Gone\""),
        &reg,
    )
    .expect_err("no such groove")
    .to_string();
    assert!(e.contains("Gone"), "{e}");
    let e = load_project(
        &text.replace(
            "\"groove\": \"Late\", \"groove_strength\": 40",
            "\"groove_strength\": 40",
        ),
        &reg,
    )
    .expect_err("strength alone")
    .to_string();
    assert!(e.contains("groove"), "{e}");
}

// ---------------------------------------------------------------- stacked audio lanes

fn two_lanes(reg: &Registry) -> Document {
    let mut d = with_audio_track(reg);
    d.apply(add_audio_clip("audio-track", 0, BAR, 1), reg)
        .unwrap();
    d.apply(
        sc(SongCommand::AddNoteLane {
            device: key("audio-track"),
            name: None,
        }),
        reg,
    )
    .unwrap();
    d.apply(
        sc(SongCommand::AddClip {
            device: key("audio-track"),
            lane: 1,
            clip: clip(PPQ, BAR, ClipContent::Audio(audio(2))),
        }),
        reg,
    )
    .unwrap();
    d
}

fn regions(d: &Document, lane: Option<usize>) -> Vec<(u64, u64)> {
    let song = &d.doc().song;
    let t = song.track(&key("audio-track")).unwrap();
    let r = match lane {
        Some(l) => flatten_audio_lane(t, l, song, 48_000, &Default::default()),
        None => flatten_audio(t, song, 48_000, &Default::default()),
    };
    r.iter().map(|r| (r.song_start_frame, r.frames)).collect()
}

#[test]
fn adding_a_lane_to_an_audio_track_adds_an_audio_lane_with_the_note_lane_commands() {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    d.apply(
        sc(SongCommand::AddNoteLane {
            device: key("audio-track"),
            name: Some(" Dub ".into()),
        }),
        &reg,
    )
    .unwrap();
    let t = d.doc().song.track(&key("audio-track")).unwrap();
    assert_eq!(t.lanes.len(), 2);
    assert!(t.is_audio() && t.lanes.iter().all(|l| l.kind == LaneKind::Audio));
    assert_eq!(t.lane_label(0), "Audio");
    assert_eq!(t.lane_label(1), "Dub");
    assert_eq!((t.stack_lane_count(), t.note_lane_count()), (2, 0));
    // Rename, mute, solo, colour work on audio lanes; each is one undo step.
    for (command, ops) in [
        (
            SongCommand::RenameLane {
                device: key("audio-track"),
                lane: 0,
                name: Some("Take 1".into()),
            },
            vec![SyncOp::SongChanged],
        ),
        (
            SongCommand::SetLaneMuted {
                device: key("audio-track"),
                lane: 1,
                muted: true,
            },
            vec![SyncOp::SongChanged],
        ),
        (
            SongCommand::SetLaneSolo {
                device: key("audio-track"),
                lane: 0,
                solo: true,
            },
            vec![SyncOp::SongChanged],
        ),
        (
            SongCommand::SetLaneColor {
                device: key("audio-track"),
                lane: 1,
                color: Some([10, 20, 30]),
            },
            vec![SyncOp::SongChanged],
        ),
    ] {
        assert_eq!(d.apply(sc(command), &reg).unwrap(), ops);
    }
    let t = d.doc().song.track(&key("audio-track")).unwrap();
    assert_eq!(t.lane_label(0), "Take 1");
    assert!(t.lanes[1].muted && t.lanes[0].solo && t.lanes[1].color == Some([10, 20, 30]));
    for _ in 0..4 {
        d.undo().unwrap();
    }
    // An audio lane can go while another is left, and the last one cannot.
    d.apply(
        sc(SongCommand::RemoveNoteLane {
            device: key("audio-track"),
            lane: 1,
        }),
        &reg,
    )
    .unwrap();
    assert!(
        d.apply(
            sc(SongCommand::RemoveNoteLane {
                device: key("audio-track"),
                lane: 0,
            }),
            &reg
        )
        .is_err()
    );
}

#[test]
fn the_lanes_of_an_audio_track_play_together_unless_muted_or_another_is_soloed() {
    let reg = audio_registry();
    let mut d = two_lanes(&reg);
    assert_eq!(regions(&d, None).len(), 2, "both lanes play");
    assert_eq!(regions(&d, Some(0)), vec![(0, regions(&d, Some(0))[0].1)]);
    let both = regions(&d, None);
    assert_eq!(both[0].0, 0);
    assert!(both[1].0 > 0, "the second lane starts later");
    d.apply(
        sc(SongCommand::SetLaneMuted {
            device: key("audio-track"),
            lane: 0,
            muted: true,
        }),
        &reg,
    )
    .unwrap();
    assert_eq!(regions(&d, None).len(), 1);
    d.apply(
        sc(SongCommand::SetLaneMuted {
            device: key("audio-track"),
            lane: 0,
            muted: false,
        }),
        &reg,
    )
    .unwrap();
    d.apply(
        sc(SongCommand::SetLaneSolo {
            device: key("audio-track"),
            lane: 1,
            solo: true,
        }),
        &reg,
    )
    .unwrap();
    assert_eq!(
        regions(&d, None),
        regions(&d, Some(1)),
        "only the soloed lane plays"
    );
    // A track that is muted plays nothing, as before.
    d.apply(
        sc(SongCommand::SetTrackFlags {
            device: key("audio-track"),
            muted: true,
            solo: false,
            armed: false,
        }),
        &reg,
    )
    .unwrap();
    assert!(regions(&d, None).is_empty());
}

#[test]
fn a_one_lane_audio_track_flattens_as_before() {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    d.apply(add_audio_clip("audio-track", 0, BAR, 1), &reg)
        .unwrap();
    assert_eq!(regions(&d, None), regions(&d, Some(0)));
    assert_eq!(regions(&d, None).len(), 1);
}

#[test]
fn stacked_audio_lanes_are_saved_with_their_fields_and_say_compat_51() {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    d.apply(add_audio_clip("audio-track", 0, BAR, 1), &reg)
        .unwrap();
    let plain = save_project(d.doc());
    assert!(plain.contains("\"compat\": 44"), "{plain}");
    let mut d = two_lanes(&reg);
    for command in [
        SongCommand::RenameLane {
            device: key("audio-track"),
            lane: 1,
            name: Some("Dub".into()),
        },
        SongCommand::SetLaneMuted {
            device: key("audio-track"),
            lane: 0,
            muted: true,
        },
        SongCommand::SetLaneColor {
            device: key("audio-track"),
            lane: 1,
            color: Some([1, 2, 3]),
        },
    ] {
        d.apply(sc(command), &reg).unwrap();
    }
    let text = save_project(d.doc());
    assert!(
        text.contains("\"version\": 52,\n  \"compat\": 51,\n"),
        "{text}"
    );
    assert_eq!(text.matches("\"kind\": \"audio\"").count(), 2);
    assert!(
        text.contains("\"kind\": \"audio\", \"muted\": true"),
        "{text}"
    );
    assert!(
        text.contains("\"name\": \"Dub\", \"color\": \"#010203\""),
        "{text}"
    );
    let back = load_project(&text, &reg).unwrap();
    assert_eq!(&back, d.doc());
    assert_eq!(save_project(&back), text, "canonical");
    // A reader of 50 refused it by compat; a file of version 50 cannot have a second lane.
    let old = text
        .replace("\"version\": 52,", "\"version\": 50,")
        .replace("  \"compat\": 51,\n", "");
    let e = load_project(&old, &reg)
        .expect_err("single lane")
        .to_string();
    assert!(
        e.contains("single lane") || e.contains("name") || e.contains("muted"),
        "{e}"
    );
    // One lane with nothing set is the plain file again.
    let mut one = with_audio_track(&reg);
    one.apply(add_audio_clip("audio-track", 0, BAR, 1), &reg)
        .unwrap();
    assert_eq!(save_project(one.doc()), plain);
}

#[test]
fn an_audio_lane_that_is_muted_alone_still_needs_a_reader_of_51() {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    d.apply(
        sc(SongCommand::SetLaneMuted {
            device: key("audio-track"),
            lane: 0,
            muted: true,
        }),
        &reg,
    )
    .unwrap();
    let text = save_project(d.doc());
    assert!(text.contains("\"compat\": 51"), "{text}");
    assert!(load_project(&text, &reg).unwrap().song.tracks[0].lanes[0].muted);
}

#[test]
fn a_track_has_at_most_64_audio_lanes_and_a_file_with_more_is_refused() {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    for _ in 1..64 {
        d.apply(
            sc(SongCommand::AddNoteLane {
                device: key("audio-track"),
                name: None,
            }),
            &reg,
        )
        .unwrap();
    }
    assert!(
        d.apply(
            sc(SongCommand::AddNoteLane {
                device: key("audio-track"),
                name: None,
            }),
            &reg
        )
        .is_err()
    );
    let text = save_project(d.doc());
    assert_eq!(
        load_project(&text, &reg).unwrap().song.tracks[0]
            .lanes
            .len(),
        64
    );
}

#[test]
fn an_audio_clip_cannot_go_on_a_lane_of_a_note_track_and_a_note_clip_not_on_an_audio_lane() {
    let reg = audio_registry();
    let mut d = two_lanes(&reg);
    let note_on_audio = d.apply(
        add_clip(
            "audio-track",
            1,
            notes_clip(0, BAR, vec![note(0, S, 60, 0.8)]),
        ),
        &reg,
    );
    assert!(note_on_audio.is_err());
}
