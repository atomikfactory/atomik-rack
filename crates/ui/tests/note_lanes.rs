//! Note lanes in the arrangement: the extra rows of a track with several note lanes, their
//! headers (label, mute, the chip on lane 0), the selected lane, clips dragged between lanes,
//! creating a clip on a lane, renaming a lane and the lane commands, run against a real
//! `Document` where the undo steps count.

mod support;

use atomik_model::{
    ClipContent, ClipId, Command, Document, Lane, LaneKind, RackDoc, SongCommand, WorkflowCommand,
};
use atomik_ui::keymap::CommandOutcome;
use atomik_ui::kurbo::Point;
use atomik_ui::timeline::Snap;
use atomik_ui::{
    ArrangementView, DisplayList, Key, LaneButton, LaneMenu, Modifiers, PointerButton, TrackButton,
    UiAction, UiEvent,
};
use support::song::*;
use support::*;

/// The song of the other arrangement tests with `keys` holding three note lanes (clips 3, 11 and
/// 12) and `bass` holding two note lanes (clips 1 and 5, and 13) before its cutoff lane.
fn doc3() -> RackDoc {
    let mut doc = song_doc();
    let keys = doc
        .song_mut()
        .tracks
        .iter_mut()
        .find(|t| t.device == key("keys"))
        .unwrap();
    keys.lanes.push(Lane::notes().with_clips(vec![notes_clip(
        11,
        BAR,
        BAR,
        vec![n(0, PPQ, 64, 0.7)],
    )]));
    keys.lanes.push(Lane::notes().with_clips(vec![notes_clip(
        12,
        2 * BAR,
        BAR,
        vec![n(0, PPQ, 67, 0.7)],
    )]));
    let bass = doc
        .song_mut()
        .tracks
        .iter_mut()
        .find(|t| t.device == key("bass"))
        .unwrap();
    bass.lanes.insert(
        1,
        Lane::notes().with_clips(vec![notes_clip(13, 0, BAR, vec![n(0, PPQ, 40, 0.7)])]),
    );
    doc.song_mut().next_clip_id = 14;
    doc
}

type Reg = atomik_device_sdk::Registry;

fn setup() -> (RackDoc, Reg, ArrangementView) {
    let (doc, reg) = (doc3(), registry());
    let mut v = arrangement(&doc, &reg);
    // Tall enough to show every row of the fixture.
    v.set_bounds(atomik_ui::kurbo::Rect::new(0.0, 0.0, 1200.0, 800.0));
    v.set_snap(Snap::Bar);
    (doc, reg, v)
}

fn run(v: &mut ArrangementView, doc: &RackDoc, reg: &Reg, events: &[UiEvent]) -> Vec<UiAction> {
    events.iter().flat_map(|e| v.handle(e, doc, reg)).collect()
}

fn click(v: &mut ArrangementView, doc: &RackDoc, reg: &Reg, at: Point) -> Vec<UiAction> {
    run(v, doc, reg, &[down(at), up(at)])
}

fn double_click(v: &mut ArrangementView, doc: &RackDoc, reg: &Reg, at: Point) -> Vec<UiAction> {
    run(
        v,
        doc,
        reg,
        &[down_with(at, PointerButton::Primary, 2), up(at)],
    )
}

fn grab(v: &ArrangementView, id: u64) -> Point {
    let r = v.clip_rect(ClipId(id)).unwrap();
    Point::new(r.x0 + 30.0, r.center().y + 6.0)
}

fn lane_mid(v: &ArrangementView, device: &str, lane: usize, x: f64) -> Point {
    Point::new(x, v.lane_rect(&key(device), lane).unwrap().center().y + 6.0)
}

fn painted(v: &mut ArrangementView, doc: &RackDoc) -> DisplayList {
    let mut dl = DisplayList::new();
    v.paint(&mut dl, doc, &registry());
    dl
}

fn typed(v: &mut ArrangementView, doc: &RackDoc, reg: &Reg, text: &str) {
    for c in text.chars() {
        run(v, doc, reg, &[press(Key::Char(c), Modifiers::NONE)]);
    }
}

fn erase(v: &mut ArrangementView, doc: &RackDoc, reg: &Reg, count: usize) {
    for _ in 0..count {
        run(v, doc, reg, &[press(Key::Backspace, Modifiers::NONE)]);
    }
}

// ------------------------------------------------------------------ rows

#[test]
fn rows_note_lanes_follow_lane_zero_and_come_before_the_automation_lanes() {
    let (_, _, v) = setup();
    let l0 = v.lane_rect(&key("bass"), 0).unwrap();
    let l1 = v.lane_rect(&key("bass"), 1).unwrap();
    let cutoff = v.lane_rect(&key("bass"), 2).unwrap();
    assert!(l0.y1 <= l1.y0 + 1e-9 && l1.y1 <= cutoff.y0 + 1e-9);
    assert_eq!(
        l1.height(),
        l0.height(),
        "extra note lanes use the track height"
    );
    assert!(cutoff.height() < l1.height());
}

#[test]
fn rows_extra_note_lanes_stay_when_the_track_collapses_its_automation_lanes() {
    let (doc, reg, mut v) = setup();
    let p = v
        .track_button_center(&key("bass"), TrackButton::Expand)
        .unwrap();
    click(&mut v, &doc, &reg, p);
    assert!(
        v.lane_rect(&key("bass"), 1).is_some(),
        "the note lane stays"
    );
    assert!(
        v.lane_rect(&key("bass"), 2).is_none(),
        "the automation lane folds away"
    );
}

#[test]
fn rows_a_track_height_change_applies_to_every_note_lane() {
    let (mut doc, reg, mut v) = setup();
    doc.song_mut().track_heights.insert(key("keys"), 90);
    v.sync(&doc, &reg);
    let h = |lane| v.lane_rect(&key("keys"), lane).unwrap().height();
    assert_eq!((h(0), h(1), h(2)), (90.0, 90.0, 90.0));
}

// ------------------------------------------------------------------ selected lane

#[test]
fn record_lane_is_zero_until_a_lane_is_picked() {
    let (_, _, v) = setup();
    assert_eq!(v.record_lane(&key("keys")), 0);
    assert_eq!(v.selected_lane(), None);
}

#[test]
fn record_lane_follows_a_click_on_a_lane_header() {
    let (doc, reg, mut v) = setup();
    let at = v.note_lane_header_center(&key("keys"), 2).unwrap();
    click(&mut v, &doc, &reg, at);
    assert_eq!(v.record_lane(&key("keys")), 2);
    assert_eq!(v.selected_lane(), Some((&key("keys"), 2)));
    assert_eq!(v.selected_track(), Some(&key("keys")));
}

#[test]
fn record_lane_follows_a_click_on_an_empty_note_lane() {
    let (doc, reg, mut v) = setup();
    let at = lane_mid(&v, "keys", 1, v.tick_to_x(3 * BAR));
    click(&mut v, &doc, &reg, at);
    assert_eq!(v.record_lane(&key("keys")), 1);
}

#[test]
fn record_lane_follows_a_click_on_a_clip() {
    let (doc, reg, mut v) = setup();
    click_clip(&mut v, &doc, &reg, 12);
    assert_eq!(v.record_lane(&key("keys")), 2);
    click_clip(&mut v, &doc, &reg, 3);
    assert_eq!(v.record_lane(&key("keys")), 0);
}

#[test]
fn record_lane_is_kept_per_track() {
    let (doc, reg, mut v) = setup();
    click_clip(&mut v, &doc, &reg, 12);
    click_clip(&mut v, &doc, &reg, 13);
    assert_eq!(v.record_lane(&key("keys")), 2);
    assert_eq!(v.record_lane(&key("bass")), 1);
}

#[test]
fn record_lane_is_clamped_when_the_lane_goes_away() {
    let (doc, reg, mut v) = setup();
    click_clip(&mut v, &doc, &reg, 12);
    let mut d = Document::new(doc);
    d.apply(
        Command::Song(SongCommand::RemoveNoteLane {
            device: key("keys"),
            lane: 2,
        }),
        &reg,
    )
    .unwrap();
    v.sync(d.doc(), &reg);
    assert_eq!(v.record_lane(&key("keys")), 1);
    assert!(v.lane_rect(&key("keys"), 2).is_none());
}

#[test]
fn record_lane_of_an_unknown_track_is_zero() {
    let (_, _, v) = setup();
    assert_eq!(v.record_lane(&key("nobody")), 0);
}

// ------------------------------------------------------------------ headers and mute

#[test]
fn lane_mute_button_on_a_lane_header_mutes_that_lane() {
    let (doc, reg, mut v) = setup();
    let at = v
        .note_lane_button_center(&key("keys"), 1, LaneButton::Mute)
        .unwrap();
    let acts = click(&mut v, &doc, &reg, at);
    assert_eq!(
        song_commands(&acts),
        vec![SongCommand::SetLaneMuted {
            device: key("keys"),
            lane: 1,
            muted: true
        }]
    );
}

#[test]
fn lane_mute_button_on_a_muted_lane_unmutes_it() {
    let (mut doc, reg, mut v) = setup();
    doc.song_mut().tracks[2].lanes[1].muted = true;
    v.sync(&doc, &reg);
    let at = v
        .note_lane_button_center(&key("keys"), 1, LaneButton::Mute)
        .unwrap();
    let acts = click(&mut v, &doc, &reg, at);
    assert_eq!(
        song_commands(&acts),
        vec![SongCommand::SetLaneMuted {
            device: key("keys"),
            lane: 1,
            muted: false
        }]
    );
}

#[test]
fn lane_solo_button_on_a_lane_header_solos_that_lane_and_a_soloed_one_unsolos() {
    let (mut doc, reg, mut v) = setup();
    let at = v
        .note_lane_button_center(&key("keys"), 1, LaneButton::Solo)
        .unwrap();
    let acts = click(&mut v, &doc, &reg, at);
    assert_eq!(
        song_commands(&acts),
        vec![SongCommand::SetLaneSolo {
            device: key("keys"),
            lane: 1,
            solo: true
        }]
    );
    doc.song_mut().tracks[2].lanes[1].solo = true;
    v.sync(&doc, &reg);
    let acts = click(&mut v, &doc, &reg, at);
    assert_eq!(
        song_commands(&acts),
        vec![SongCommand::SetLaneSolo {
            device: key("keys"),
            lane: 1,
            solo: false
        }]
    );
    // Lane 0's chip has no room for the button; the menu item does it.
    assert!(
        v.note_lane_button_center(&key("keys"), 0, LaneButton::Solo)
            .is_none()
    );
}

#[test]
fn a_solo_and_a_lane_colour_change_the_painting() {
    let (mut doc, reg, mut v) = setup();
    let plain = painted(&mut v, &doc);
    doc.song_mut().tracks[2].lanes[1].solo = true;
    v.sync(&doc, &reg);
    let soloed = painted(&mut v, &doc);
    assert_ne!(plain, soloed, "the other lanes are dimmed, S is lit");
    doc.song_mut().tracks[2].lanes[1].solo = false;
    doc.song_mut().tracks[2].lanes[1].color = Some([200, 30, 30]);
    v.sync(&doc, &reg);
    assert_ne!(
        plain,
        painted(&mut v, &doc),
        "the lane's clips take its colour"
    );
}

#[test]
fn lane_commands_solo_and_colour_the_selected_lane() {
    let (doc, reg, mut v) = setup();
    select_lane(&mut v, &doc, &reg, 2);
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.toggle_lane_solo"),
        Some(vec![SongCommand::SetLaneSolo {
            device: key("keys"),
            lane: 2,
            solo: true
        }])
    );
    let outcome = v.command("sequencer.lane_color", Some("red"), &doc, &reg);
    let CommandOutcome::Handled(a) = outcome else {
        panic!("declined");
    };
    let SongCommand::SetLaneColor { lane, color, .. } = &song_commands(&a)[0] else {
        panic!("{a:?}");
    };
    assert_eq!((*lane, color.is_some()), (2, true));
    let outcome = v.command("sequencer.lane_color", Some("track"), &doc, &reg);
    let CommandOutcome::Handled(a) = outcome else {
        panic!("declined");
    };
    assert!(matches!(
        song_commands(&a)[0],
        SongCommand::SetLaneColor { color: None, .. }
    ));
    // A name that is not a colour and no argument decline.
    for arg in [Some("magenta"), None] {
        assert!(matches!(
            v.command("sequencer.lane_color", arg, &doc, &reg),
            CommandOutcome::Declined
        ));
    }
}

#[test]
fn lane_chip_on_lane_zero_shows_with_several_lanes_and_mutes_lane_zero() {
    let (doc, reg, mut v) = setup();
    let at = v
        .note_lane_button_center(&key("keys"), 0, LaneButton::Mute)
        .expect("a chip");
    let acts = click(&mut v, &doc, &reg, at);
    assert_eq!(
        song_commands(&acts),
        vec![SongCommand::SetLaneMuted {
            device: key("keys"),
            lane: 0,
            muted: true
        }]
    );
}

#[test]
fn lane_chip_is_absent_with_one_note_lane() {
    let (doc, reg) = (song_doc(), registry());
    let v = arrangement(&doc, &reg);
    assert!(
        v.note_lane_button_center(&key("keys"), 0, LaneButton::Mute)
            .is_none()
    );
}

#[test]
fn lane_chip_is_hidden_in_a_compact_header() {
    let mut doc = doc3();
    doc.song_mut().track_heights.insert(key("keys"), 40);
    let reg = registry();
    let v = arrangement(&doc, &reg);
    assert!(
        v.note_lane_button_center(&key("keys"), 0, LaneButton::Mute)
            .is_none()
    );
    assert!(
        v.note_lane_button_center(&key("keys"), 1, LaneButton::Mute)
            .is_some(),
        "lane headers keep their button"
    );
}

#[test]
fn lane_mute_paints_the_clips_of_a_muted_lane_dimmed() {
    let (mut doc, reg, mut v) = setup();
    let before = painted(&mut v, &doc);
    doc.song_mut().tracks[2].lanes[1].muted = true;
    v.sync(&doc, &reg);
    let after = painted(&mut v, &doc);
    assert_ne!(before, after);
}

#[test]
fn lane_selection_is_marked_in_the_painting() {
    let (doc, reg, mut v) = setup();
    let before = painted(&mut v, &doc);
    let at = v.note_lane_header_center(&key("keys"), 1).unwrap();
    click(&mut v, &doc, &reg, at);
    v.set_selected_track(None);
    v.set_selected_lane(&key("keys"), 1);
    let after = painted(&mut v, &doc);
    assert_ne!(before, after);
}

// ------------------------------------------------------------------ clips on lanes

#[test]
fn creating_a_clip_by_double_click_on_a_note_lane_makes_a_notes_clip() {
    let (doc, reg, mut v) = setup();
    let at = lane_mid(&v, "keys", 2, v.tick_to_x(5 * BAR));
    let acts = double_click(&mut v, &doc, &reg, at);
    let cmds = song_commands(&acts);
    assert_eq!(cmds.len(), 1, "{acts:?}");
    let SongCommand::AddClip { device, lane, clip } = &cmds[0] else {
        panic!("{cmds:?}");
    };
    assert_eq!((device, *lane), (&key("keys"), 2));
    assert!(matches!(clip.content, ClipContent::Notes(_)));
}

#[test]
fn the_pencil_on_a_note_lane_makes_a_notes_clip() {
    let (doc, reg, mut v) = setup();
    v.set_tool(atomik_ui::Tool::Pencil);
    let y = v.lane_rect(&key("keys"), 1).unwrap().center().y;
    let (a, b) = (v.tick_to_x(5 * BAR), v.tick_to_x(7 * BAR));
    let acts = run(
        &mut v,
        &doc,
        &reg,
        &[
            down(Point::new(a, y)),
            mv(Point::new((a + b) / 2.0, y)),
            mv(Point::new(b, y)),
            up(Point::new(b, y)),
        ],
    );
    let cmds = song_commands(&acts);
    let Some(SongCommand::AddClip { lane, clip, .. }) = cmds.first() else {
        panic!("{cmds:?}");
    };
    assert_eq!(*lane, 1);
    assert!(matches!(clip.content, ClipContent::Notes(_)));
}

#[test]
fn double_clicking_a_clip_on_the_third_lane_opens_the_piano_roll() {
    let (doc, reg, mut v) = setup();
    let at = grab(&v, 12);
    let acts = double_click(&mut v, &doc, &reg, at);
    assert!(
        acts.contains(&UiAction::OpenPianoRoll(ClipId(12))),
        "{acts:?}"
    );
}

/// `(clip, track, lane, start)` of every move among `actions`.
fn moves(actions: &[UiAction]) -> Vec<(u64, String, Option<usize>, i64)> {
    commands(actions)
        .into_iter()
        .filter_map(|c| match c {
            Command::Workflow(WorkflowCommand::MoveClips { moves, .. }) => Some(moves),
            _ => None,
        })
        .flatten()
        .map(|m| (m.id.0, m.track.0, m.lane, m.start))
        .collect()
}

fn drag(
    v: &mut ArrangementView,
    doc: &RackDoc,
    reg: &Reg,
    from: Point,
    to: Point,
) -> Vec<UiAction> {
    let mid = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    run(v, doc, reg, &[down(from), mv(mid), mv(to), up(to)])
}

#[test]
fn drag_a_note_clip_to_another_lane_of_its_track_moves_it_there() {
    let (doc, reg, mut v) = setup();
    let from = grab(&v, 3);
    let to = lane_mid(&v, "keys", 2, from.x);
    let acts = drag(&mut v, &doc, &reg, from, to);
    assert_eq!(moves(&acts), vec![(3, "keys".to_owned(), Some(2), 0)]);
    let mut d = Document::new(doc);
    for a in &acts {
        match a {
            UiAction::Command(c) => {
                d.apply(c.clone(), &reg).unwrap();
            }
            UiAction::EndMerge => d.end_merge(),
            _ => {}
        }
    }
    let keys = d.doc().song.track(&key("keys")).unwrap();
    assert!(keys.lanes[2].clips.iter().any(|c| c.id == ClipId(3)));
    assert!(keys.lanes[0].clips.is_empty());
}

#[test]
fn drag_a_note_clip_to_another_track_shifts_its_lane_by_the_rows() {
    let (doc, reg, mut v) = setup();
    // Lane 1 of bass to lane 2 of keys: one lane down from the grab.
    let from = grab(&v, 13);
    let to = lane_mid(&v, "keys", 2, from.x);
    let acts = drag(&mut v, &doc, &reg, from, to);
    assert_eq!(moves(&acts), vec![(13, "keys".to_owned(), Some(2), 0)]);
}

#[test]
fn drag_a_note_clip_to_a_track_with_fewer_lanes_clamps_the_lane() {
    let (doc, reg, mut v) = setup();
    let from = grab(&v, 12);
    let to = lane_mid(&v, "lead", 0, from.x);
    let acts = drag(&mut v, &doc, &reg, from, to);
    assert_eq!(
        moves(&acts),
        vec![(12, "lead".to_owned(), Some(0), 2 * BAR)]
    );
}

#[test]
fn drag_a_note_clip_over_an_automation_row_of_its_own_track_moves_nothing() {
    let (doc, reg, mut v) = setup();
    let from = grab(&v, 1);
    let to = lane_mid(&v, "bass", 2, from.x);
    let acts = drag(&mut v, &doc, &reg, from, to);
    assert!(moves(&acts).is_empty(), "{acts:?}");
}

#[test]
fn drag_drop_placeholder_highlights_the_target_lane() {
    let (doc, reg, mut v) = setup();
    let from = grab(&v, 3);
    let plain = painted(&mut v, &doc);
    let to = lane_mid(&v, "keys", 2, from.x);
    run(
        &mut v,
        &doc,
        &reg,
        &[
            down(from),
            mv(Point::new(from.x + 5.0, from.y + 5.0)),
            mv(to),
        ],
    );
    assert_ne!(plain, painted(&mut v, &doc));
}

#[test]
fn drag_an_automation_clip_keeps_its_kind_rule() {
    let (doc, reg, mut v) = setup();
    // The cutoff clip (4) onto the keys track: it has no cutoff lane there, so nothing moves.
    let from = grab(&v, 4);
    let to = lane_mid(&v, "keys", 1, from.x);
    let acts = drag(&mut v, &doc, &reg, from, to);
    assert!(moves(&acts).is_empty(), "{acts:?}");
}

// ------------------------------------------------------------------ rename

#[test]
fn rename_double_click_on_a_lane_name_starts_the_inline_editor_and_enter_renames() {
    let (doc, reg, mut v) = setup();
    let at = v.note_lane_header_center(&key("keys"), 1).unwrap();
    double_click(&mut v, &doc, &reg, at);
    assert_eq!(v.org_edit_text(), Some("Notes 2"));
    erase(&mut v, &doc, &reg, "Notes 2".len());
    typed(&mut v, &doc, &reg, "Strings");
    let acts = run(&mut v, &doc, &reg, &[press(Key::Enter, Modifiers::NONE)]);
    assert_eq!(
        song_commands(&acts),
        vec![SongCommand::RenameLane {
            device: key("keys"),
            lane: 1,
            name: Some("Strings".to_owned())
        }]
    );
    assert_eq!(v.org_edit_text(), None);
}

#[test]
fn rename_unchanged_or_cancelled_emits_nothing() {
    let (doc, reg, mut v) = setup();
    assert!(v.begin_lane_rename(&key("keys"), 2));
    let acts = run(&mut v, &doc, &reg, &[press(Key::Enter, Modifiers::NONE)]);
    assert!(song_commands(&acts).is_empty());
    assert!(v.begin_lane_rename(&key("keys"), 2));
    typed(&mut v, &doc, &reg, "x");
    let acts = run(&mut v, &doc, &reg, &[press(Key::Escape, Modifiers::NONE)]);
    assert!(song_commands(&acts).is_empty());
}

#[test]
fn rename_a_blank_name_resets_a_named_lane() {
    let (mut doc, reg, mut v) = setup();
    doc.song_mut().tracks[2].lanes[1].name = Some("Strings".into());
    v.sync(&doc, &reg);
    assert!(v.begin_lane_rename(&key("keys"), 1));
    assert_eq!(v.org_edit_text(), Some("Strings"));
    erase(&mut v, &doc, &reg, "Strings".len());
    let acts = run(&mut v, &doc, &reg, &[press(Key::Enter, Modifiers::NONE)]);
    assert_eq!(
        song_commands(&acts),
        vec![SongCommand::RenameLane {
            device: key("keys"),
            lane: 1,
            name: None
        }]
    );
}

#[test]
fn rename_refuses_an_automation_lane_or_a_missing_one() {
    let (_, _, mut v) = setup();
    assert!(!v.begin_lane_rename(&key("bass"), 2));
    assert!(!v.begin_lane_rename(&key("keys"), 9));
    assert!(!v.begin_lane_rename(&key("nobody"), 0));
}

#[test]
fn rename_editor_closes_when_its_lane_goes_away() {
    let (doc, reg, mut v) = setup();
    assert!(v.begin_lane_rename(&key("keys"), 2));
    let mut d = Document::new(doc);
    d.apply(
        Command::Song(SongCommand::RemoveNoteLane {
            device: key("keys"),
            lane: 2,
        }),
        &reg,
    )
    .unwrap();
    v.sync(d.doc(), &reg);
    assert_eq!(v.org_edit_text(), None);
}

// ------------------------------------------------------------------ lane commands

fn select_lane(v: &mut ArrangementView, doc: &RackDoc, reg: &Reg, lane: usize) {
    let at = v.note_lane_header_center(&key("keys"), lane).unwrap();
    click(v, doc, reg, at);
}

/// The song commands of a handled command, `None` when it declined.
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
fn commands_add_note_lane_targets_the_selected_track() {
    let (doc, reg, mut v) = setup();
    assert_eq!(command(&mut v, &doc, &reg, "sequencer.add_note_lane"), None);
    select_lane(&mut v, &doc, &reg, 1);
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.add_note_lane"),
        Some(vec![SongCommand::AddNoteLane {
            device: key("keys"),
            name: None
        }])
    );
}

#[test]
fn commands_delete_note_lane_removes_the_selected_lane_and_needs_two() {
    let (doc, reg, mut v) = setup();
    select_lane(&mut v, &doc, &reg, 1);
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.delete_note_lane"),
        Some(vec![SongCommand::RemoveNoteLane {
            device: key("keys"),
            lane: 1
        }])
    );
    let plain = song_doc();
    let mut one = arrangement(&plain, &reg);
    one.set_selected_track(Some(key("keys")));
    assert_eq!(
        command(&mut one, &plain, &reg, "sequencer.delete_note_lane"),
        None
    );
}

#[test]
fn commands_toggle_lane_mute_flips_the_selected_lane() {
    let (doc, reg, mut v) = setup();
    select_lane(&mut v, &doc, &reg, 2);
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.toggle_lane_mute"),
        Some(vec![SongCommand::SetLaneMuted {
            device: key("keys"),
            lane: 2,
            muted: true
        }])
    );
}

#[test]
fn commands_rename_note_lane_opens_the_editor_on_the_selected_lane() {
    let (doc, reg, mut v) = setup();
    select_lane(&mut v, &doc, &reg, 2);
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.rename_note_lane"),
        Some(Vec::new())
    );
    assert_eq!(v.org_edit_text(), Some("Notes 3"));
}

#[test]
fn commands_add_note_lane_selects_the_new_lane_once_it_exists() {
    let (doc, reg, mut v) = setup();
    select_lane(&mut v, &doc, &reg, 0);
    let _ = command(&mut v, &doc, &reg, "sequencer.add_note_lane");
    let mut d = Document::new(doc);
    d.apply(
        Command::Song(SongCommand::AddNoteLane {
            device: key("keys"),
            name: None,
        }),
        &reg,
    )
    .unwrap();
    v.sync(d.doc(), &reg);
    assert_eq!(v.record_lane(&key("keys")), 3);
}

#[test]
fn lane_menu_reports_what_the_selected_lane_allows() {
    let (doc, reg, mut v) = setup();
    assert_eq!(v.lane_menu(), LaneMenu::default());
    select_lane(&mut v, &doc, &reg, 1);
    let m = v.lane_menu();
    assert!(m.can_add && m.can_rename && m.can_delete && !m.muted);
    let plain = song_doc();
    let mut one = arrangement(&plain, &reg);
    one.set_selected_track(Some(key("keys")));
    let m = one.lane_menu();
    assert!(m.can_add && m.can_rename && !m.can_delete);
}

#[test]
fn fixture_has_contiguous_note_lanes_before_automation() {
    let doc = doc3();
    let bass = doc.song.track(&key("bass")).unwrap();
    assert_eq!(bass.note_lane_count(), 2);
    assert!(matches!(bass.lanes[2].kind, LaneKind::Automation(_)));
}

fn click_clip(v: &mut ArrangementView, doc: &RackDoc, reg: &Reg, id: u64) {
    let at = grab(v, id);
    click(v, doc, reg, at);
}

#[test]
fn rows_a_take_group_on_a_second_lane_opens_its_rows_under_that_lane() {
    let (doc, reg, mut v) = setup();
    let mut d = Document::new(doc);
    let take = |key: u8| notes_clip(50, 4 * BAR, BAR, vec![n(0, PPQ, key, 0.8)]);
    d.apply(
        Command::Song(SongCommand::NewTakeGroup {
            device: key("keys"),
            lane: 1,
            takes: vec![take(70), take(72)],
        }),
        &reg,
    )
    .unwrap();
    v.sync(d.doc(), &reg);
    let group = d.doc().song.take_groups().next().unwrap().2.id;
    let strip = v.take_group_toggle_center(group).expect("a strip");
    let lane1 = v.lane_rect(&key("keys"), 1).unwrap();
    let lane2 = v.lane_rect(&key("keys"), 2).unwrap();
    assert!(
        strip.y > lane1.y1 && strip.y < lane2.y0,
        "the strip sits between lanes 1 and 2"
    );
    // Lane 0 keeps its row directly above lane 1.
    assert!(v.lane_rect(&key("keys"), 0).unwrap().y1 <= lane1.y0 + 1e-9);
}

// ------------------------------------------------------------------ lane workflows

#[test]
fn merge_note_lanes_acts_on_the_selected_tracks_with_several_lanes() {
    let (doc, reg, mut v) = setup();
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.merge_note_lanes"),
        None
    );
    select_lane(&mut v, &doc, &reg, 1);
    assert!(v.lane_menu().can_merge);
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.merge_note_lanes"),
        Some(vec![SongCommand::MergeNoteLanes {
            devices: vec![key("keys")]
        }])
    );
    let plain = song_doc();
    let mut one = arrangement(&plain, &reg);
    one.set_selected_track(Some(key("keys")));
    assert!(!one.lane_menu().can_merge);
    assert_eq!(
        command(&mut one, &plain, &reg, "sequencer.merge_note_lanes"),
        None
    );
}

#[test]
fn explode_notes_needs_one_note_clip_with_several_pitches() {
    let (mut doc, reg, _) = setup();
    let c = doc
        .song_mut()
        .tracks
        .iter_mut()
        .find(|t| t.device == key("keys"))
        .unwrap()
        .lanes[0]
        .clips
        .iter_mut()
        .find(|c| c.id == ClipId(3))
        .unwrap();
    c.content = ClipContent::Notes(vec![n(0, PPQ, 60, 0.5), n(PPQ, PPQ, 64, 0.5)].into());
    let mut v = arrangement(&doc, &reg);
    v.set_bounds(atomik_ui::kurbo::Rect::new(0.0, 0.0, 1200.0, 800.0));
    assert!(!v.lane_menu().can_explode, "nothing is selected");
    let at = grab(&v, 3);
    click(&mut v, &doc, &reg, at);
    assert!(v.lane_menu().can_explode);
    let out = v.command("sequencer.explode_notes", None, &doc, &reg);
    let CommandOutcome::Handled(actions) = out else {
        panic!("{out:?}");
    };
    assert_eq!(
        commands(&actions),
        vec![Command::Workflow(WorkflowCommand::ExplodeNotes {
            clip: ClipId(3)
        })]
    );
    // A clip of one pitch has nothing to explode.
    let at = grab(&v, 11);
    click(&mut v, &doc, &reg, at);
    assert!(!v.lane_menu().can_explode);
    assert!(matches!(
        v.command("sequencer.explode_notes", None, &doc, &reg),
        CommandOutcome::NotApplicable(_)
    ));
}

fn lane_commands(actions: &[UiAction]) -> Vec<SongCommand> {
    song_commands(actions)
        .into_iter()
        .filter(|c| matches!(c, SongCommand::MoveNoteLane { .. }))
        .collect()
}

/// A drag of the label of `device`'s lane `lane` to `to`, with `modifiers` held.
fn drag_lane(
    v: &mut ArrangementView,
    doc: &RackDoc,
    reg: &Reg,
    (device, lane): (&str, usize),
    to: Point,
    modifiers: Modifiers,
) -> Vec<UiAction> {
    let from = v.note_lane_header_center(&key(device), lane).unwrap();
    let mid = Point::new(from.x, (from.y + to.y) / 2.0);
    run(
        v,
        doc,
        reg,
        &[
            down(from),
            mv_with(mid, modifiers),
            mv_with(to, modifiers),
            UiEvent::PointerUp {
                pos: to,
                button: PointerButton::Primary,
                modifiers,
            },
        ],
    )
}

/// A point in the upper (`false`) or lower half of a lane row.
fn half(v: &ArrangementView, device: &str, lane: usize, lower: bool) -> Point {
    let r = v.lane_rect(&key(device), lane).unwrap();
    let h = r.height();
    Point::new(
        r.x0 + 40.0,
        if lower {
            r.y0 + h * 0.75
        } else {
            r.y0 + h * 0.25
        },
    )
}

#[test]
fn dragging_a_lane_header_moves_the_lane_and_ctrl_copies_it() {
    use atomik_ui::keymap::{Os, Roles};
    let (doc, reg, mut v) = setup();
    v.set_roles(Roles::defaults(Os::Windows));
    let to = half(&v, "keys", 2, true);
    let acts = drag_lane(&mut v, &doc, &reg, ("keys", 0), to, Modifiers::NONE);
    assert_eq!(
        lane_commands(&acts),
        vec![SongCommand::MoveNoteLane {
            device: key("keys"),
            lane: 0,
            to_device: key("keys"),
            to_index: 2,
            copy: false,
        }]
    );
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let to = half(&v, "bass", 0, false);
    let acts = drag_lane(&mut v, &doc, &reg, ("keys", 1), to, ctrl);
    assert_eq!(
        lane_commands(&acts),
        vec![SongCommand::MoveNoteLane {
            device: key("keys"),
            lane: 1,
            to_device: key("bass"),
            to_index: 0,
            copy: true,
        }]
    );
}

#[test]
fn dragging_a_lane_header_nowhere_useful_emits_nothing() {
    let (doc, reg, mut v) = setup();
    // Back to its own place, onto an automation lane, and a click without a drag.
    for (lane, to) in [
        (1, half(&v, "keys", 1, true)),
        (1, half(&v, "keys", 0, true)),
    ] {
        let acts = drag_lane(&mut v, &doc, &reg, ("keys", lane), to, Modifiers::NONE);
        assert_eq!(lane_commands(&acts), Vec::new(), "lane {lane}");
    }
    let cutoff = v.lane_rect(&key("bass"), 2).unwrap().center();
    let acts = drag_lane(&mut v, &doc, &reg, ("keys", 1), cutoff, Modifiers::NONE);
    assert_eq!(lane_commands(&acts), Vec::new());
    let at = v.note_lane_header_center(&key("keys"), 1).unwrap();
    assert_eq!(lane_commands(&click(&mut v, &doc, &reg, at)), Vec::new());
}

#[test]
fn escape_cancels_a_lane_drag() {
    let (doc, reg, mut v) = setup();
    let from = v.note_lane_header_center(&key("keys"), 0).unwrap();
    let to = half(&v, "keys", 2, true);
    run(&mut v, &doc, &reg, &[down(from), mv(to)]);
    assert!(v.lane_drop().is_some());
    run(&mut v, &doc, &reg, &[press(Key::Escape, Modifiers::NONE)]);
    assert!(v.lane_drop().is_none());
    assert_eq!(
        lane_commands(&run(&mut v, &doc, &reg, &[up(to)])),
        Vec::new()
    );
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

    /// Whatever lane is dragged to wherever, the emitted command is one the model accepts.
    #[test]
    fn lane_drags_only_emit_commands_the_model_accepts(
        from in (0usize..2, 0usize..3),
        y in 60.0f64..420.0,
        copy in proptest::prelude::any::<bool>(),
    ) {
        use atomik_ui::keymap::{Os, Roles};
        let (doc, reg, mut v) = setup();
        v.set_roles(Roles::defaults(Os::Windows));
        let (device, lane) = (["keys", "bass"][from.0], from.1);
        let count = doc.song.track(&key(device)).unwrap().note_lane_count();
        let Some(origin) = v.note_lane_header_center(&key(device), lane % count) else {
            return Ok(());
        };
        let modifiers = Modifiers { ctrl: copy, ..Modifiers::NONE };
        let to = Point::new(origin.x, y);
        let acts = drag_lane(&mut v, &doc, &reg, (device, lane % count), to, modifiers);
        let mut d = Document::new(doc);
        for c in commands(&acts) {
            proptest::prop_assert!(d.apply(c, &reg).is_ok());
            d.doc().validate().unwrap();
        }
    }
}

#[test]
fn record_to_lane_arms_lanes_together_and_the_menu_shows_it() {
    let (doc, reg, mut v) = setup();
    let keys = key("keys");
    // Nothing armed: a take goes to the selected lane.
    select_lane(&mut v, &doc, &reg, 1);
    assert_eq!(v.take_lanes(&keys), vec![1]);
    assert!(!v.lane_menu().recording);
    assert_eq!(
        command(&mut v, &doc, &reg, "sequencer.toggle_lane_record"),
        Some(Vec::new()),
        "a view-state toggle sends no song command"
    );
    assert!(v.lane_armed_for_record(&keys, 1));
    assert!(v.lane_menu().recording, "the menu item is checked");
    select_lane(&mut v, &doc, &reg, 2);
    assert!(!v.lane_menu().recording);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    // Armed lanes record together whichever lane is selected.
    select_lane(&mut v, &doc, &reg, 0);
    assert_eq!(v.take_lanes(&keys), vec![1, 2]);
    // Disarming the last ones puts the selected lane back.
    select_lane(&mut v, &doc, &reg, 2);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    select_lane(&mut v, &doc, &reg, 1);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    select_lane(&mut v, &doc, &reg, 2);
    assert_eq!(v.take_lanes(&keys), vec![2]);
}

#[test]
fn an_armed_lane_is_painted_and_a_single_lane_track_cannot_arm() {
    let (doc, reg, mut v) = setup();
    select_lane(&mut v, &doc, &reg, 1);
    let plain = painted(&mut v, &doc);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    assert_ne!(plain, painted(&mut v, &doc), "a record dot appears");
    select_lane(&mut v, &doc, &reg, 0);
    let chip = painted(&mut v, &doc);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    assert_ne!(
        chip,
        painted(&mut v, &doc),
        "the chip of lane 0 is outlined"
    );
    // A track with one lane declines (the menu item is off too).
    let mut one = arrangement(&song_doc(), &reg);
    one.set_selected_track(Some(key("bass")));
    assert_eq!(
        command(&mut one, &song_doc(), &reg, "sequencer.toggle_lane_record"),
        None
    );
}

#[test]
fn an_armed_lane_drops_out_when_its_lane_is_deleted() {
    let (mut doc, reg, mut v) = setup();
    let keys = key("keys");
    select_lane(&mut v, &doc, &reg, 2);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    assert_eq!(v.take_lanes(&keys), vec![2]);
    doc.song_mut().tracks[2].lanes.remove(2);
    v.sync(&doc, &reg);
    assert!(!v.lane_armed_for_record(&keys, 2));
    assert_eq!(v.take_lanes(&keys), vec![1], "the selected lane is clamped");
}

// ------------------------------------------------------------------ the record dot

#[test]
fn a_click_on_the_record_dot_of_a_lane_header_arms_and_disarms_that_lane() {
    let (doc, reg, mut v) = setup();
    let keys = key("keys");
    let at = v
        .note_lane_button_center(&keys, 1, LaneButton::Arm)
        .expect("lane 1 has a dot");
    assert!(!v.lane_armed_for_record(&keys, 1));
    let acts = click(&mut v, &doc, &reg, at);
    assert!(song_commands(&acts).is_empty(), "arming is view state");
    assert!(v.lane_armed_for_record(&keys, 1));
    assert!(v.lane_armed_for_record(&keys, 1) && v.take_lanes(&keys) == vec![1]);
    click(&mut v, &doc, &reg, at);
    assert!(!v.lane_armed_for_record(&keys, 1));
    // The dot is armed on its own lane: the others are not touched.
    let at2 = v
        .note_lane_button_center(&keys, 2, LaneButton::Arm)
        .unwrap();
    click(&mut v, &doc, &reg, at);
    click(&mut v, &doc, &reg, at2);
    assert_eq!(v.take_lanes(&keys), vec![1, 2]);
}

#[test]
fn the_record_dot_is_a_ring_until_armed_and_lane_0_has_none() {
    let (doc, reg, mut v) = setup();
    let keys = key("keys");
    assert_eq!(v.note_lane_button_center(&keys, 0, LaneButton::Arm), None);
    let plain = painted(&mut v, &doc);
    let at = v
        .note_lane_button_center(&keys, 1, LaneButton::Arm)
        .unwrap();
    click(&mut v, &doc, &reg, at);
    assert_ne!(plain, painted(&mut v, &doc), "the dot fills");
}

#[test]
fn the_record_dot_has_its_own_help() {
    let (doc, reg, mut v) = setup();
    let at = v
        .note_lane_button_center(&key("keys"), 1, LaneButton::Arm)
        .unwrap();
    v.sync(&doc, &reg);
    let help = v.help_at(at).expect("help over the dot");
    assert_eq!(help.id.as_deref(), Some("arrangement.lane_record"));
}

// ------------------------------------------------------------------ splitting a take

/// Runs `sequencer.lane_split` and, as the app does, stores the rule it asks for in the song.
fn lane_split_cmd(v: &mut ArrangementView, doc: &mut RackDoc, reg: &Reg, arg: &str) -> bool {
    let CommandOutcome::Handled(actions) = v.command("sequencer.lane_split", Some(arg), doc, reg)
    else {
        return false;
    };
    for action in actions {
        if let UiAction::Command(Command::Song(SongCommand::SetLaneSplit { device, split })) =
            action
        {
            doc.song_mut()
                .tracks
                .iter_mut()
                .find(|t| t.device == device)
                .unwrap()
                .lane_split = split;
        }
    }
    v.sync(doc, reg);
    true
}

#[test]
fn lane_split_sets_steps_and_clears_the_rule_of_the_selected_track() {
    use atomik_model::{LaneSplit, SplitBy};
    let (mut doc, reg, mut v) = setup();
    let keys = key("keys");
    select_lane(&mut v, &doc, &reg, 1);
    assert!(lane_split_cmd(&mut v, &mut doc, &reg, "by_key"));
    assert_eq!(v.lane_split(&keys), Some(LaneSplit::new(SplitBy::Key)));
    assert_eq!(v.lane_menu().split, v.lane_split(&keys));
    assert!(lane_split_cmd(&mut v, &mut doc, &reg, "raise"));
    assert_eq!(v.lane_split(&keys).unwrap().point, 61);
    assert!(lane_split_cmd(&mut v, &mut doc, &reg, "lower"));
    assert!(lane_split_cmd(&mut v, &mut doc, &reg, "lower"));
    assert_eq!(v.lane_split(&keys).unwrap().point, 59);
    assert!(lane_split_cmd(&mut v, &mut doc, &reg, "by_velocity"));
    assert_eq!(v.lane_split(&keys).unwrap().by, SplitBy::Velocity);
    assert!(lane_split_cmd(&mut v, &mut doc, &reg, "raise"));
    assert_eq!(v.lane_split(&keys).unwrap().point, 72, "8 per step");
    assert!(lane_split_cmd(&mut v, &mut doc, &reg, "off"));
    assert_eq!(v.lane_split(&keys), None);
    // An argument that is none of them declines.
    assert!(!lane_split_cmd(&mut v, &mut doc, &reg, "sideways"));
}

#[test]
fn the_split_only_takes_effect_with_exactly_two_armed_lanes() {
    let (mut doc, reg, mut v) = setup();
    let keys = key("keys");
    select_lane(&mut v, &doc, &reg, 1);
    lane_split_cmd(&mut v, &mut doc, &reg, "by_key");
    assert_eq!(v.take_split(&keys), None, "no lane armed");
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    assert_eq!(v.take_split(&keys), None, "one lane armed");
    select_lane(&mut v, &doc, &reg, 2);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    assert!(v.take_split(&keys).is_some(), "two lanes armed");
    select_lane(&mut v, &doc, &reg, 0);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    assert_eq!(v.take_split(&keys), None, "three lanes armed");
}

#[test]
fn lane_split_needs_a_track_with_several_lanes_and_the_headers_tag_the_two_lanes() {
    let (mut doc, reg, mut v) = setup();
    // A track with one lane declines.
    let mut one_doc = song_doc();
    let mut one = arrangement(&one_doc, &reg);
    one.set_selected_track(Some(key("bass")));
    assert!(!lane_split_cmd(&mut one, &mut one_doc, &reg, "by_key"));
    // With two lanes armed the headers show what each takes.
    select_lane(&mut v, &doc, &reg, 1);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    select_lane(&mut v, &doc, &reg, 2);
    command(&mut v, &doc, &reg, "sequencer.toggle_lane_record");
    let plain = painted(&mut v, &doc);
    lane_split_cmd(&mut v, &mut doc, &reg, "by_key");
    let tagged = painted(&mut v, &doc).to_json();
    assert!(tagged.contains("<60"), "the lower lane says what it takes");
    assert!(tagged.contains(">=60"), "the upper lane too");
    assert_ne!(plain.to_json(), tagged);
}

#[test]
fn the_split_goes_when_its_track_goes() {
    let (mut doc, reg, mut v) = setup();
    select_lane(&mut v, &doc, &reg, 1);
    lane_split_cmd(&mut v, &mut doc, &reg, "by_key");
    assert!(v.lane_split(&key("keys")).is_some());
    doc.song_mut().tracks.retain(|t| t.device != key("keys"));
    v.sync(&doc, &reg);
    assert_eq!(v.lane_split(&key("keys")), None);
}
