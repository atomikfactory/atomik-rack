//! The arrangement ops: copy, move, insert and delete bars, duplicate a section.

use super::*;
use crate::{RangeMarker, SongCommand};

/// `(start, length)` of the clips of lane 0 of track `t` (0-based), in start order.
fn spans(d: &Document, t: usize) -> Vec<(i64, i64)> {
    let mut v: Vec<(i64, i64)> = d.doc().song.tracks[t].lanes[0]
        .clips
        .iter()
        .map(|c| (c.start, c.length))
        .collect();
    v.sort_unstable();
    v
}

/// The fixture with a section `name` over bars `from..=to` (it is `s1`).
fn with_section(name: &str, from: i64, to: i64) -> (Document, AliasMap) {
    let (mut d, _) = fixture();
    let reg = default_registry();
    d.apply(
        Command::Song(SongCommand::SetRanges(vec![RangeMarker {
            id: 1,
            start: (from - 1) * BAR,
            end: to * BAR,
            name: name.to_owned(),
            color: None,
        }])),
        &reg,
    )
    .unwrap();
    let a = AliasMap::from_doc(d.doc());
    (d, a)
}

fn range_names(d: &Document) -> Vec<(String, i64, i64)> {
    d.doc()
        .song
        .ranges
        .iter()
        .map(|r| (r.name.clone(), r.start, r.end))
        .collect()
}

#[test]
fn copy_range_pastes_the_clips_of_the_range_at_the_bar_and_keeps_the_originals() {
    let (d, c, _) = ok(json!([{"op": "copy_range", "from_bar": 1, "to_bar": 2, "at_bar": 5}]));
    assert_eq!(spans(&d, 0), [(0, 2 * BAR), (4 * BAR, 2 * BAR)]);
    assert!(!c.destructive);
    assert!(!c.touches.clips.is_empty() && !c.touches.tracks.is_empty());
    // The copy carries the notes.
    let copy = d.doc().song.tracks[0].lanes[0]
        .clips
        .iter()
        .find(|x| x.start == 4 * BAR)
        .unwrap();
    assert_eq!(notes_of(&d, copy.id).len(), 2);
}

#[test]
fn a_clip_that_crosses_the_edge_of_a_copied_range_gives_the_part_inside() {
    // c1 spans bars 1-2; bar 2 alone is the second half of it.
    let (d, _, _) = ok(json!([{"op": "copy_range", "from_bar": 2, "to_bar": 2, "at_bar": 9}]));
    assert_eq!(spans(&d, 0), [(0, 2 * BAR), (8 * BAR, BAR)]);
}

#[test]
fn copy_range_takes_the_chosen_tracks_only_and_says_when_there_is_nothing() {
    let e = fails(
        json!([{"op": "copy_range", "from_bar": 1, "to_bar": 2, "at_bar": 5,
        "tracks": ["t2"]}]),
    );
    assert!(e.contains("nothing to copy"), "{e}");
    let (d, _, _) = ok(
        json!([{"op": "copy_range", "from_bar": 1, "to_bar": 2, "at_bar": 5,
        "tracks": ["t1", "t2"]}]),
    );
    assert_eq!(spans(&d, 0).len(), 2);
    assert!(spans(&d, 1).is_empty());
    let e = fails(json!([{"op": "copy_range", "from_bar": 6, "to_bar": 7, "at_bar": 1}]));
    assert!(e.contains("bars 6-7"), "{e}");
    let e = fails(
        json!([{"op": "copy_range", "from_bar": 1, "to_bar": 2, "at_bar": 5,
        "tracks": ["t9"]}]),
    );
    assert!(e.contains("t9"), "{e}");
}

#[test]
fn bars_are_checked_like_the_other_ops() {
    let e = fails(json!([{"op": "copy_range", "from_bar": 3, "to_bar": 2, "at_bar": 1}]));
    assert!(e.contains("before it starts"), "{e}");
    let e = fails(json!([{"op": "copy_range", "from_bar": 0, "to_bar": 2, "at_bar": 1}]));
    assert!(e.contains("bar 0"), "{e}");
    let e = fails(json!([{"op": "copy_range", "from_bar": 1, "to_bar": 2, "at_bar": 99999}]));
    assert!(e.contains("99999"), "{e}");
    let e = fails(json!([{"op": "insert_bars", "at_bar": 1, "count": 0}]));
    assert!(e.contains("count"), "{e}");
    let e = fails(json!([{"op": "delete_bars", "from_bar": 1, "to_bar": 20000}]));
    assert!(e.contains("20000"), "{e}");
}

#[test]
fn move_range_cuts_the_range_out_and_puts_it_at_the_bar() {
    let (d, c, _) = ok(json!([{"op": "move_range", "from_bar": 1, "to_bar": 2, "at_bar": 4}]));
    assert_eq!(spans(&d, 0), [(3 * BAR, 2 * BAR)]);
    assert!(!c.destructive, "what moves is not lost");
    // Half of the clip moves: the other half stays where it was.
    let (d, _, _) = ok(json!([{"op": "move_range", "from_bar": 2, "to_bar": 2, "at_bar": 6}]));
    assert_eq!(spans(&d, 0), [(0, BAR), (5 * BAR, BAR)]);
    let e = fails(json!([{"op": "move_range", "from_bar": 1, "to_bar": 2, "at_bar": 1}]));
    assert!(e.contains("already starts"), "{e}");
}

#[test]
fn insert_bars_opens_room_and_splits_the_clip_it_lands_inside() {
    let (d, c, _) = ok(json!([{"op": "insert_bars", "at_bar": 1, "count": 8}]));
    assert_eq!(spans(&d, 0), [(8 * BAR, 2 * BAR)]);
    assert!(!c.destructive);
    let (d, _, _) = ok(json!([{"op": "insert_bars", "at_bar": 2, "count": 2}]));
    assert_eq!(spans(&d, 0), [(0, BAR), (3 * BAR, BAR)]);
    // Markers and sections after the point move too, as for the Edit menu.
    let (base, a) = with_section("verse", 3, 4);
    let (d, _, _) = run_with(
        &base,
        &a,
        &NoDrafts,
        json!([{"op": "insert_bars", "at_bar": 1, "count": 2}]),
    )
    .unwrap();
    assert_eq!(range_names(&d), [("verse".to_owned(), 4 * BAR, 6 * BAR)]);
}

#[test]
fn delete_bars_cuts_the_bars_out_and_is_destructive() {
    let (d, c, _) = ok(json!([{"op": "delete_bars", "from_bar": 1, "to_bar": 1}]));
    assert_eq!(spans(&d, 0), [(0, BAR)]);
    assert!(c.destructive);
    // Everything after moves earlier.
    let (d, _, _) = ok(json!([
        {"op": "insert_bars", "at_bar": 3, "count": 2},
        {"op": "delete_bars", "from_bar": 3, "to_bar": 4}
    ]));
    assert_eq!(spans(&d, 0), [(0, 2 * BAR)]);
}

#[test]
fn an_insert_past_everything_is_refused_with_the_apps_message() {
    let e = fails(json!([{"op": "insert_bars", "at_bar": 40, "count": 1}]));
    assert!(e.contains("nothing after the point"), "{e}");
}

#[test]
fn duplicate_section_copies_the_clips_after_it_and_marks_the_copy() {
    let (base, a) = with_section("verse", 1, 2);
    let (d, c, _) = run_with(
        &base,
        &a,
        &NoDrafts,
        json!([{"op": "duplicate_section", "section": "s1"}]),
    )
    .unwrap();
    assert_eq!(spans(&d, 0), [(0, 2 * BAR), (2 * BAR, 2 * BAR)]);
    assert_eq!(
        range_names(&d),
        [
            ("verse".to_owned(), 0, 2 * BAR),
            ("verse 2".to_owned(), 2 * BAR, 4 * BAR)
        ]
    );
    assert!(!c.destructive);
    // To a bar, with a name.
    let (d, _, _) = run_with(
        &base,
        &a,
        &NoDrafts,
        json!([{"op": "duplicate_section", "section": "s1", "at_bar": 9, "name": "outro"}]),
    )
    .unwrap();
    assert_eq!(spans(&d, 0), [(0, 2 * BAR), (8 * BAR, 2 * BAR)]);
    assert!(range_names(&d).contains(&("outro".to_owned(), 8 * BAR, 10 * BAR)));
    let e = run_with(
        &base,
        &a,
        &NoDrafts,
        json!([{"op": "duplicate_section", "section": "s7"}]),
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("s7"), "{e}");
}

#[test]
fn a_section_with_no_clips_still_gets_its_copy_marked() {
    let (base, a) = with_section("break", 5, 6);
    let (d, _, _) = run_with(
        &base,
        &a,
        &NoDrafts,
        json!([{"op": "duplicate_section", "section": "s1"}]),
    )
    .unwrap();
    assert_eq!(spans(&d, 0), [(0, 2 * BAR)]);
    assert_eq!(range_names(&d).len(), 2);
}

#[test]
fn the_intro_script_inserts_eight_bars_and_copies_the_verse_into_them() {
    let (base, a) = with_section("verse", 1, 2);
    let (d, c, _) = run_with(
        &base,
        &a,
        &NoDrafts,
        json!([
            {"op": "insert_bars", "at_bar": 1, "count": 8},
            {"op": "copy_range", "from_bar": 9, "to_bar": 10, "at_bar": 1},
            {"op": "add_section", "name": "intro", "from_bar": 1, "to_bar": 2}
        ]),
    )
    .unwrap();
    assert_eq!(spans(&d, 0), [(0, 2 * BAR), (8 * BAR, 2 * BAR)]);
    assert!(range_names(&d).contains(&("verse".to_owned(), 8 * BAR, 10 * BAR)));
    assert!(!c.destructive);
}

#[test]
fn arrangement_ops_compile_the_same_every_time() {
    let ops = json!([
        {"op": "insert_bars", "at_bar": 2, "count": 3},
        {"op": "copy_range", "from_bar": 1, "to_bar": 4, "at_bar": 10},
        {"op": "move_range", "from_bar": 10, "to_bar": 11, "at_bar": 20},
        {"op": "delete_bars", "from_bar": 1, "to_bar": 1}
    ]);
    let (d, a) = fixture();
    let one = run_with(&d, &a, &NoDrafts, ops.clone()).unwrap().1;
    let two = run_with(&d, &a, &NoDrafts, ops).unwrap().1;
    assert_eq!(one, two);
}

fn chords_of(d: &Document) -> Vec<(i64, i64, u8)> {
    d.doc()
        .song
        .harmony
        .chords
        .iter()
        .map(|c| (c.tick, c.length, c.root))
        .collect()
}

#[test]
fn duplicate_section_copies_the_chords_of_its_span_to_the_shifted_bars() {
    let (base, _) = with_section("verse", 1, 2);
    let (base, _, _) = run_with(
        &base,
        &AliasMap::from_doc(base.doc()),
        &NoDrafts,
        json!([{"op": "write_chords", "mode": "replace", "chords": [
            {"bar": 1, "symbol": "Am", "beats": 4}, {"bar": 2, "symbol": "F", "beats": 4},
            {"bar": 3, "symbol": "G", "beats": 4}]}]),
    )
    .unwrap();
    let a = AliasMap::from_doc(base.doc());
    let (d, c, _) = run_with(
        &base,
        &a,
        &NoDrafts,
        json!([{"op": "duplicate_section", "section": "s1", "at_bar": 5}]),
    )
    .unwrap();
    // The chord of bar 3 is outside the section and is not copied; the two inside land at bars 5-6.
    assert_eq!(
        chords_of(&d),
        [
            (0, BAR, 9),
            (BAR, BAR, 5),
            (2 * BAR, BAR, 7),
            (4 * BAR, BAR, 9),
            (5 * BAR, BAR, 5)
        ]
    );
    assert!(!c.destructive);
    // Chords already at the destination stay: the copy fills only the gaps.
    let (d, _, _) = run_with(
        &base,
        &a,
        &NoDrafts,
        json!([{"op": "duplicate_section", "section": "s1", "at_bar": 3}]),
    )
    .unwrap();
    assert_eq!(chords_of(&d).iter().filter(|c| c.0 == 2 * BAR).count(), 1);
    assert_eq!(chords_of(&d)[2], (2 * BAR, BAR, 7));
    // copy_range stays clips only.
    let (d, _, _) = run_with(
        &base,
        &a,
        &NoDrafts,
        json!([{"op": "copy_range", "from_bar": 1, "to_bar": 2, "at_bar": 5}]),
    )
    .unwrap();
    assert_eq!(chords_of(&d).len(), 3);
}
