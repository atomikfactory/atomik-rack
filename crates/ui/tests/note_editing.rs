//! Note editing in the piano roll: the Mute tool on notes, draw many (the pencil with the
//! constrain role paints a run of notes) and the multi-lane view (the lane list, the layered
//! notes of the other lanes, a click on one opens its clip). The track-level note tools are
//! tested where they run: `note_tools_ui` (the arguments) and the model tests (the edits).

mod support;

use atomik_device_sdk::Registry;
use atomik_model::{ClipContent, ClipId, Command, Lane, Note, RackDoc, SongCommand};
use atomik_ui::kurbo::Point;
use atomik_ui::timeline::Snap;
use atomik_ui::{DisplayList, Modifiers, PianoRollView, Tool, UiAction, UiEvent};
use support::song::*;
use support::*;

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::NONE
    }
}

fn roll_on(doc: &RackDoc, reg: &Registry, clip: u64) -> PianoRollView {
    let mut v = PianoRollView::new(atomik_ui::Theme::dark());
    v.set_bounds(ROLL_BOUNDS);
    v.open(ClipId(clip));
    v.sync(doc, reg);
    v
}

fn send(v: &mut PianoRollView, doc: &RackDoc, reg: &Registry, e: &[UiEvent]) -> Vec<UiAction> {
    run(|ev| v.handle(ev, doc, reg), e)
}

/// The notes of the last `SetClipContent` among `actions`.
fn last_notes(actions: &[UiAction]) -> Vec<Note> {
    song_commands(actions)
        .into_iter()
        .rev()
        .find_map(|c| match c {
            SongCommand::SetClipContent {
                content: ClipContent::Notes(n),
                ..
            } => Some(n.to_vec()),
            _ => None,
        })
        .expect("a note edit")
}

// ------------------------------------------------------------ mute tool

#[test]
fn the_mute_tool_is_a_note_tool_and_a_click_flips_one_note() {
    let (doc, reg) = (song_doc(), registry());
    let mut v = roll_on(&doc, &reg, 1);
    assert!(Tool::NOTE.contains(&Tool::Mute));
    v.set_tool(Tool::Mute);
    assert_eq!(v.tool(), Tool::Mute);
    let before = v.notes().to_vec();
    let p = v.note_rect(1).unwrap().center();
    let a = send(&mut v, &doc, &reg, &[down(p), up(p)]);
    let after = last_notes(&a);
    assert_eq!(after.len(), before.len());
    for (i, (x, y)) in before.iter().zip(&after).enumerate() {
        assert_eq!((x.tick, x.key, x.length), (y.tick, y.key, y.length));
        assert_eq!(y.muted, i == 1, "only the clicked note flips ({i})");
    }
    assert!(v.selected_notes().is_empty(), "the tool selects nothing");
}

#[test]
fn the_mute_tool_unmutes_and_works_on_a_whole_selection() {
    let (mut doc, reg) = (song_doc(), registry());
    for t in &mut doc.song_mut().tracks {
        for l in &mut t.lanes {
            for c in &mut l.clips {
                if let ClipContent::Notes(ns) = &mut c.content
                    && c.id == ClipId(1)
                {
                    ns[0].muted = true;
                }
            }
        }
    }
    let mut v = roll_on(&doc, &reg, 1);
    v.set_tool(Tool::Mute);
    let p = v.note_rect(0).unwrap().center();
    let after = last_notes(&send(&mut v, &doc, &reg, &[down(p), up(p)]));
    assert!(!after[0].muted, "a muted note is unmuted");
    // With the first two selected, a click on one flips both to the other state.
    v.set_selected_notes(&[0, 1]);
    let p = v.note_rect(1).unwrap().center();
    let after = last_notes(&send(&mut v, &doc, &reg, &[down(p), up(p)]));
    // The doc still holds note 0 muted, note 1 unmuted: the clicked one is audible, so both mute.
    assert!(after[0].muted && after[1].muted && !after[2].muted);
}

#[test]
fn the_mute_tool_has_a_button_with_a_tooltip_in_the_toolbar() {
    let (doc, reg) = (song_doc(), registry());
    let v = roll_on(&doc, &reg, 1);
    let help = v
        .help_at(v.tool_button_center(Tool::Mute))
        .expect("a tooltip");
    assert_eq!(help.id.as_deref(), Some("roll.tool_mute"));
}

// ------------------------------------------------------------ draw many

#[test]
fn the_pencil_with_the_constrain_role_paints_one_note_per_grid_step() {
    let (doc, reg) = (song_doc(), registry());
    let mut v = roll_on(&doc, &reg, 1);
    v.set_tool(Tool::Pencil);
    v.set_snap(Snap::Sixteenth);
    let step = PPQ / 4;
    let existing = v.notes().len();
    let y = v.key_center_y(30);
    let start = Point::new(v.tick_to_x(2 * PPQ) + 1.0, y);
    let end = Point::new(v.tick_to_x(2 * PPQ + 4 * step) + 1.0, y + 30.0);
    let a = send(
        &mut v,
        &doc,
        &reg,
        &[down_mods(start, shift(), 1), mv_with(end, shift()), up(end)],
    );
    let list = last_notes(&a);
    let painted: Vec<&Note> = list.iter().filter(|n| n.key == 30).collect();
    assert_eq!(list.len(), existing + 5, "the press note and four more");
    let mut ticks: Vec<i64> = painted.iter().map(|n| n.tick).collect();
    ticks.sort_unstable();
    assert!(ticks.windows(2).all(|w| w[1] - w[0] == step), "{ticks:?}");
    assert!(painted.iter().all(|n| n.length == step));
    // Dragging down from the press lowers the velocity of the notes painted after it.
    let first = painted.iter().min_by_key(|n| n.tick).unwrap();
    let last = painted.iter().max_by_key(|n| n.tick).unwrap();
    assert!(last.velocity < first.velocity);
    // One gesture is one undo step: every edit shares one merge group, closed once.
    let merges: Vec<Option<u64>> = song_commands(&a)
        .into_iter()
        .filter_map(|c| match c {
            SongCommand::SetClipContent { merge, .. } => Some(merge),
            _ => None,
        })
        .collect();
    assert!(merges.iter().all(|m| m.is_some() && *m == merges[0]));
    assert_eq!(
        a.iter().filter(|x| matches!(x, UiAction::EndMerge)).count(),
        1
    );
}

#[test]
fn the_painted_run_keeps_what_it_painted_and_never_doubles_a_note() {
    let (doc, reg) = (song_doc(), registry());
    let mut v = roll_on(&doc, &reg, 1);
    v.set_tool(Tool::Pencil);
    v.set_snap(Snap::Sixteenth);
    let step = PPQ / 4;
    let existing = v.notes().len();
    let y = v.key_center_y(31);
    let x0 = v.tick_to_x(3 * PPQ) + 1.0;
    let px = v.px_per_tick();
    let at = |k: i64| Point::new(x0 + (k * step) as f64 * px, y);
    let a = send(
        &mut v,
        &doc,
        &reg,
        &[
            down_mods(at(0), shift(), 1),
            mv_with(at(3), shift()),
            mv_with(at(1), shift()),
            up(at(1)),
        ],
    );
    let list = last_notes(&a);
    assert_eq!(list.len(), existing + 4);
    let mut keys: Vec<(i64, u8)> = list.iter().map(|n| (n.tick, n.key)).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), list.len(), "one note per tick and key");
}

#[test]
fn a_plain_pencil_drag_still_draws_one_longer_note() {
    let (doc, reg) = (song_doc(), registry());
    let mut v = roll_on(&doc, &reg, 1);
    v.set_tool(Tool::Pencil);
    let existing = v.notes().len();
    let y = v.key_center_y(30);
    let p = Point::new(v.tick_to_x(2 * PPQ) + 1.0, y);
    let q = Point::new(v.tick_to_x(3 * PPQ), y);
    let a = send(&mut v, &doc, &reg, &[down(p), mv(q), up(q)]);
    assert_eq!(last_notes(&a).len(), existing + 1);
}

// ------------------------------------------------------------ multi lanes

/// A bass track of two note lanes: lane 0 has clip 1, lane 1 has clip 2, over the same bars.
fn two_lanes() -> RackDoc {
    let mut doc = song_doc();
    let a = notes_clip(
        1,
        0,
        2 * BAR,
        vec![n(0, PPQ, 60, 0.8), n(PPQ, PPQ, 62, 0.8)],
    );
    let b = notes_clip(
        2,
        0,
        2 * BAR,
        vec![n(0, PPQ, 67, 0.8), n(2 * PPQ, PPQ, 69, 0.7)],
    );
    let mut second = Lane::notes().with_clips(vec![b]);
    second.color = Some([200, 60, 60]);
    doc.song_mut().tracks = vec![track(
        "bass",
        vec![Lane::notes().with_clips(vec![a]), second],
    )];
    doc.song_mut().next_clip_id = 3;
    doc
}

#[test]
fn the_lane_list_has_a_chip_for_each_note_lane() {
    let (doc, reg) = (two_lanes(), registry());
    let v = roll_on(&doc, &reg, 1);
    assert_eq!(v.lane_chip_count(), 2);
    assert_eq!(v.neighbour_notes().len(), 2, "lane 2's notes");
    // One lane has nothing to layer: no list.
    let single = song_doc();
    let v = roll_on(&single, &reg, 1);
    assert_eq!(v.lane_chip_count(), 0);
}

#[test]
fn a_chip_hides_and_shows_the_notes_of_its_lane() {
    let (doc, reg) = (two_lanes(), registry());
    let mut v = roll_on(&doc, &reg, 1);
    let mut shown = DisplayList::new();
    v.paint(&mut shown, &doc, &reg);
    let chip = v.lane_chip_center(1).expect("a chip for lane 2");
    let a = send(&mut v, &doc, &reg, &[down(chip), up(chip)]);
    assert!(a.is_empty(), "a view change only: {a:?}");
    assert!(!v.lane_shown(1));
    let mut hidden = DisplayList::new();
    v.paint(&mut hidden, &doc, &reg);
    assert!(
        shown.to_json().lines().count() > hidden.to_json().lines().count(),
        "the hidden lane's notes are not drawn"
    );
    // A hidden lane's notes cannot be clicked.
    let p = Point::new(v.tick_to_x(0) + 2.0, v.key_center_y(67));
    let a = send(&mut v, &doc, &reg, &[down(p), up(p)]);
    assert!(!a.iter().any(|x| matches!(x, UiAction::OpenPianoRoll(_))));
    send(&mut v, &doc, &reg, &[down(chip), up(chip)]);
    assert!(v.lane_shown(1));
    // The open clip's own lane cannot be hidden.
    let own = v.lane_chip_center(0).unwrap();
    send(&mut v, &doc, &reg, &[down(own), up(own)]);
    assert!(v.lane_shown(0));
}

#[test]
fn a_click_on_another_lanes_note_with_select_opens_that_clip() {
    let (doc, reg) = (two_lanes(), registry());
    let mut v = roll_on(&doc, &reg, 1);
    let p = Point::new(v.tick_to_x(0) + 2.0, v.key_center_y(67));
    let a = send(&mut v, &doc, &reg, &[down(p), up(p)]);
    assert!(
        matches!(a.as_slice(), [UiAction::OpenPianoRoll(ClipId(2))]),
        "{a:?}"
    );
    assert!(
        !a.iter()
            .any(|x| matches!(x, UiAction::Command(Command::Song(_)))),
        "no edit"
    );
    // The pencil draws over a ghost instead.
    v.set_tool(Tool::Pencil);
    let a = send(&mut v, &doc, &reg, &[down(p), up(p)]);
    assert!(
        song_commands(&a)
            .iter()
            .any(|c| matches!(c, SongCommand::SetClipContent { .. }))
    );
}

#[test]
fn the_ghosts_take_their_lane_colour() {
    let (doc, reg) = (two_lanes(), registry());
    let mut v = roll_on(&doc, &reg, 1);
    let mut list = DisplayList::new();
    v.paint(&mut list, &doc, &reg);
    // Lane 2 is coloured (200, 60, 60): its notes are filled and outlined with it.
    let json = list.to_json();
    assert!(json.contains("#c83c3c47"), "the lane's fill");
    assert!(json.contains("#c83c3cb3"), "the lane's outline");
}
