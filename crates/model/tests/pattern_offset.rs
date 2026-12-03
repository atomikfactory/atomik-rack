//! Project format 49: the pattern offset of a pattern clip. `SetClipPatternOffset`, undo, what
//! carries it (split, duplicate, the clipboard text), the field `"pattern_offset"` (written only
//! while it is not zero, refused anywhere but on a pattern lane), the file's `"compat"` and the
//! step offset lane its clips flatten to.

mod common;

use atomik_device_sdk::Registry;
use atomik_model::song::flatten_pattern_offsets;
use atomik_model::{
    ClipId, Curve, Document, ModelError, PATTERN_OFFSET_MAX, PROJECT_VERSION, SongCommand, SyncOp,
    empty_doc, load_project, save_project,
};
use common::song::*;
use common::*;
use serde_json::Value;

/// A step sequencer `q` with a note lane (clip 1) and a pattern lane (lane 1) holding clips 2
/// (bars 0 to 2, pattern 1) and 3 (bars 2 to 4, pattern 2).
fn doc(reg: &Registry) -> Document {
    let mut d = Document::new(empty_doc());
    d.apply(add(0, SEQ, Some("q")), reg).unwrap();
    d.apply(add_track("q"), reg).unwrap();
    d.apply(
        add_clip("q", 0, notes_clip(0, 2 * BAR, vec![note(0, PPQ, 60, 0.8)])),
        reg,
    )
    .unwrap();
    d.apply(
        sc(SongCommand::AddAutomationLane {
            device: key("q"),
            param: "pattern".into(),
        }),
        reg,
    )
    .unwrap();
    d.apply(
        add_clip(
            "q",
            1,
            auto_clip(0, 2 * BAR, vec![point(0, 1.0, Curve::Step)]),
        ),
        reg,
    )
    .unwrap();
    d.apply(
        add_clip(
            "q",
            1,
            auto_clip(2 * BAR, 2 * BAR, vec![point(0, 2.0, Curve::Step)]),
        ),
        reg,
    )
    .unwrap();
    d
}

fn offset_of(d: &Document, id: u64) -> u8 {
    d.doc().song.clip(ClipId(id)).unwrap().2.pattern_offset
}

fn set(
    d: &mut Document,
    ids: &[u64],
    offset: u8,
    reg: &Registry,
) -> Result<Vec<SyncOp>, ModelError> {
    d.apply(
        sc(SongCommand::SetClipPatternOffset {
            ids: ids.iter().map(|i| ClipId(*i)).collect(),
            offset,
        }),
        reg,
    )
}

#[test]
fn a_new_clip_has_no_offset() {
    let reg = registry();
    let d = doc(&reg);
    assert!([1, 2, 3].iter().all(|id| offset_of(&d, *id) == 0));
}

#[test]
fn the_command_reports_the_song_and_undoes_as_one_step() {
    let reg = registry();
    let mut d = doc(&reg);
    let before = d.doc().clone();
    assert_eq!(
        set(&mut d, &[2, 3], 6, &reg).unwrap(),
        vec![SyncOp::SongChanged]
    );
    assert_eq!((offset_of(&d, 2), offset_of(&d, 3)), (6, 6));
    assert_eq!(d.undo_label(), Some("Set Pattern Offset"));
    d.undo().unwrap();
    assert_eq!(d.doc(), &before, "both clips in one undo step");
    d.redo().unwrap();
    assert_eq!((offset_of(&d, 2), offset_of(&d, 3)), (6, 6));
    // A clip that has the offset is left alone; a change of one clip is one edit.
    set(&mut d, &[2, 3], 9, &reg).unwrap();
    set(&mut d, &[2], 9, &reg).unwrap_err();
    set(&mut d, &[2, 3], 9, &reg).unwrap_err();
    set(&mut d, &[3], 0, &reg).unwrap();
    assert_eq!((offset_of(&d, 2), offset_of(&d, 3)), (9, 0));
}

#[test]
fn only_pattern_lane_clips_take_it_and_bad_input_is_refused() {
    let reg = registry();
    let mut d = doc(&reg);
    // The note clip, an unknown clip, nothing and a value past the end.
    assert!(matches!(
        set(&mut d, &[1], 4, &reg),
        Err(ModelError::BadSong(_))
    ));
    assert!(matches!(
        set(&mut d, &[99], 4, &reg),
        Err(ModelError::UnknownKey(_))
    ));
    assert!(set(&mut d, &[], 4, &reg).is_err());
    assert!(matches!(
        set(&mut d, &[2], PATTERN_OFFSET_MAX + 1, &reg),
        Err(ModelError::OutOfRange(_))
    ));
    set(&mut d, &[2], PATTERN_OFFSET_MAX, &reg).unwrap();
    // A clip of another automation lane has none either.
    d.apply(
        sc(SongCommand::AddAutomationLane {
            device: key("q"),
            param: "transpose".into(),
        }),
        &reg,
    )
    .unwrap();
    d.apply(
        add_clip("q", 2, auto_clip(0, BAR, vec![point(0, 1.0, Curve::Step)])),
        &reg,
    )
    .unwrap();
    let other = *clip_ids(d.doc()).last().unwrap();
    assert!(set(&mut d, &[other.0], 3, &reg).is_err());
    // And a clip added with one on the wrong lane is refused.
    let mut bad = auto_clip(BAR, BAR, vec![point(0, 1.0, Curve::Step)]);
    bad.pattern_offset = 2;
    assert!(d.apply(add_clip("q", 2, bad.clone()), &reg).is_err());
    assert!(d.apply(add_clip("q", 0, bad.clone()), &reg).is_err());
    d.apply(add_clip("q", 1, bad), &reg).unwrap();
    let added = *clip_ids(d.doc()).iter().max_by_key(|id| id.0).unwrap();
    assert_eq!(
        offset_of(&d, added.0),
        2,
        "a clip added with an offset keeps it"
    );
}

#[test]
fn split_and_duplicate_keep_the_offset() {
    let reg = registry();
    let mut d = doc(&reg);
    set(&mut d, &[2], 5, &reg).unwrap();
    d.apply(
        sc(SongCommand::SplitClip {
            id: ClipId(2),
            at: BAR,
        }),
        &reg,
    )
    .unwrap();
    let on_lane: Vec<u8> = d.doc().song.tracks[0].lanes[1]
        .clips
        .iter()
        .map(|c| c.pattern_offset)
        .collect();
    assert_eq!(
        on_lane.iter().filter(|o| **o == 5).count(),
        2,
        "{on_lane:?}"
    );
    d.apply(
        sc(SongCommand::DuplicateClip {
            id: ClipId(2),
            start: 4 * BAR,
        }),
        &reg,
    )
    .unwrap();
    let last = *clip_ids(d.doc())
        .iter()
        .max_by_key(|id| id.0)
        .expect("a clip");
    assert_eq!(offset_of(&d, last.0), 5);
}

#[test]
fn the_field_is_written_only_when_set_and_round_trips_canonically() {
    let reg = registry();
    let mut d = doc(&reg);
    let plain = save_project(d.doc());
    assert!(!plain.contains("pattern_offset"));
    set(&mut d, &[3], 12, &reg).unwrap();
    let text = save_project(d.doc());
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["version"], PROJECT_VERSION);
    let clips = &v["song"]["tracks"][0]["lanes"][1]["clips"];
    assert!(clips[0].get("pattern_offset").is_none());
    assert_eq!(clips[1]["pattern_offset"], 12);
    let loaded = load_project(&text, &reg).unwrap();
    assert_eq!(&loaded, d.doc());
    assert_eq!(save_project(&loaded), text, "canonical");
}

#[test]
fn a_project_with_an_offset_needs_a_reader_of_49_and_one_without_opens_in_44() {
    let reg = registry();
    let mut d = doc(&reg);
    // Without an offset the file says a reader of 44 may open it (so a reader of 48 does) and
    // lists nothing of this format.
    let plain = save_project(d.doc());
    assert!(plain.contains("\"compat\": 44"), "{plain}");
    assert!(!plain.contains("pattern_offset"));
    // With one the file says it needs a reader of 49: a reader before 49 refuses it ("needs a
    // reader of version 49 or later") and never plays the patterns from their first step.
    set(&mut d, &[2], 4, &reg).unwrap();
    let text = save_project(d.doc());
    let head = "\"version\": 51,\n  \"compat\": 49,\n";
    assert!(text.contains(head), "{text}");
    assert!(!text.contains("ignorable"));
    // A reader of an older version is this one with the version line lowered: the field is not
    // known to it.
    let old = text.replace("\"version\": 51", "\"version\": 48");
    let e = load_project(&old, &reg).expect_err("unknown field before 49");
    assert!(e.to_string().contains("pattern_offset"), "{e}");
    // A file one version ahead that names a compat of 49 is read by this one.
    let ahead = text.replace("\"version\": 51,", "\"version\": 52,");
    assert_eq!(&load_project(&ahead, &reg).unwrap(), d.doc());
    // One with no compat is refused, and one that needs a later reader says so.
    let no_compat = ahead.replace("  \"compat\": 49,\n", "");
    let e = load_project(&no_compat, &reg).expect_err("newer, no compat");
    assert!(e.to_string().contains("unsupported version 52"), "{e}");
    let later = ahead.replace("\"compat\": 49", "\"compat\": 52");
    let e = load_project(&later, &reg).expect_err("needs 51");
    assert!(
        e.to_string().contains("needs a reader of version 52"),
        "{e}"
    );
}

#[test]
fn the_loader_refuses_a_stored_zero_a_big_value_and_a_clip_of_another_lane() {
    let reg = registry();
    let mut d = doc(&reg);
    set(&mut d, &[2], 7, &reg).unwrap();
    let text = save_project(d.doc());
    for (from, to, why) in [
        ("\"pattern_offset\": 7", "\"pattern_offset\": 0", "above 0"),
        (
            "\"pattern_offset\": 7",
            "\"pattern_offset\": 64",
            "outside 0..=63",
        ),
        (
            "\"pattern_offset\": 7",
            "\"pattern_offset\": -1",
            "pattern_offset",
        ),
        (
            "\"pattern_offset\": 7",
            "\"pattern_offset\": 1.5",
            "pattern_offset",
        ),
    ] {
        let e = load_project(&text.replace(from, to), &reg).expect_err(to);
        assert!(e.to_string().contains(why), "{to}: {e}");
    }
    // The same clip on a lane of another param.
    let moved = text.replace("\"param\": \"pattern\"", "\"param\": \"transpose\"");
    let e = load_project(&moved, &reg).expect_err("not a pattern lane");
    assert!(e.to_string().contains("pattern lane"), "{e}");
}

#[test]
fn the_clipboard_text_carries_the_offset() {
    let reg = registry();
    let mut d = doc(&reg);
    set(&mut d, &[2], 3, &reg).unwrap();
    let snapshot = atomik_model::ClipSnapshot::capture(d.doc(), &[ClipId(2)]).expect("a snapshot");
    let text = atomik_model::clips_to_text(&snapshot);
    assert!(text.contains("\"pattern_offset\": 3"), "{text}");
    let back = atomik_model::clips_from_text(&text).unwrap();
    let clip = back.entries[0].clip.clone();
    assert_eq!(clip.pattern_offset, 3);
}

// ------------------------------------------------------------------------ the lane

fn flat(d: &Document, lead: i64) -> Vec<(i64, f32, Curve)> {
    flatten_pattern_offsets(&d.doc().song.tracks[0], 1, lead)
}

#[test]
fn no_offset_means_no_lane() {
    let reg = registry();
    let d = doc(&reg);
    assert!(flat(&d, 0).is_empty());
    assert!(flat(&d, 700).is_empty());
}

#[test]
fn a_clip_with_an_offset_makes_a_lane_that_returns_to_zero_after_it() {
    let reg = registry();
    let mut d = doc(&reg);
    set(&mut d, &[2], 5, &reg).unwrap();
    // Clip 2 plays bars 0 to 2, then clip 3 (no offset): the lane holds 5 and drops at bar 2.
    assert_eq!(
        flat(&d, 0),
        vec![(0, 5.0, Curve::Step), (2 * BAR, 0.0, Curve::Step)]
    );
    // With a lead every change is that many ticks early (not before tick 0).
    assert_eq!(
        flat(&d, 700),
        vec![(0, 5.0, Curve::Step), (2 * BAR - 700, 0.0, Curve::Step)]
    );
}

#[test]
fn a_later_clip_gets_a_zero_before_it_and_its_own_value() {
    let reg = registry();
    let mut d = doc(&reg);
    set(&mut d, &[3], 9, &reg).unwrap();
    assert_eq!(
        flat(&d, 100),
        vec![
            (0, 0.0, Curve::Step),
            (2 * BAR - 100, 9.0, Curve::Step),
            (4 * BAR - 100, 0.0, Curve::Step)
        ]
    );
    // Two clips side by side with the same offset make no change between them.
    set(&mut d, &[2], 9, &reg).unwrap();
    assert_eq!(
        flat(&d, 0),
        vec![(0, 9.0, Curve::Step), (4 * BAR, 0.0, Curve::Step)]
    );
    // A muted clip plays nothing and so asks for nothing.
    d.apply(
        sc(SongCommand::SetClipGeometry {
            id: ClipId(3),
            start: 2 * BAR,
            length: 2 * BAR,
            offset: 0,
            loop_length: None,
            muted: true,
            merge: None,
        }),
        &reg,
    )
    .unwrap();
    assert_eq!(
        flat(&d, 0),
        vec![(0, 9.0, Curve::Step), (2 * BAR, 0.0, Curve::Step)]
    );
}

#[test]
fn changes_closer_than_the_lead_never_go_back_in_time() {
    let reg = registry();
    let mut d = doc(&reg);
    set(&mut d, &[2], 5, &reg).unwrap();
    set(&mut d, &[3], 6, &reg).unwrap();
    let lane = flat(&d, 5 * BAR);
    assert!(lane.windows(2).all(|w| w[0].0 < w[1].0), "{lane:?}");
    assert_eq!(lane[0].0, 0);
}
