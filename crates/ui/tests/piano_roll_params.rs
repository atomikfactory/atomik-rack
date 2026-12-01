//! The parameter lanes of a note clip in the piano roll: the PARAM chip, drawing, dragging,
//! deleting, switching the curve, thinning, stepping through the lanes and the + LANE request.
//! Gestures run through a real [`Document`], so "one undo step" is checked on the model.

mod support;

use atomik_device_sdk::Registry;
use atomik_model::{AutomationPoint, ClipId, Command, Curve, Document, ParamLane, SongCommand};
use atomik_ui::controller_lane::Chip;
use atomik_ui::keymap::CommandOutcome;
use atomik_ui::kurbo::Point;
use atomik_ui::timeline::Snap;
use atomik_ui::{Modifiers, PianoRollView, PointerButton, UiAction, UiEvent};
use support::song::*;
use support::*;

const CUTOFF: &str = "filter.cutoff";
const RESO: &str = "filter.resonance";

fn pt(tick: i64, value: f32, curve: Curve) -> AutomationPoint {
    AutomationPoint { tick, value, curve }
}

fn setup(lanes: Vec<ParamLane>) -> (PianoRollView, Document, Registry) {
    let reg = registry();
    let mut doc = song_doc();
    doc.song_mut().tracks[0].lanes[0].clips[0].param_lanes = lanes;
    let d = Document::new(doc);
    let mut v = piano_roll(d.doc(), &reg);
    v.set_controllers_open(true);
    v.set_snap(Snap::Beat);
    v.set_params_open(true);
    (v, d, reg)
}

fn lanes_of(d: &Document) -> Vec<ParamLane> {
    d.doc().song.clip(ClipId(1)).unwrap().2.param_lanes.clone()
}

fn gesture(
    v: &mut PianoRollView,
    d: &mut Document,
    reg: &Registry,
    events: &[UiEvent],
) -> Vec<UiAction> {
    let mut all = Vec::new();
    for e in events {
        let a = v.handle(e, d.doc(), reg);
        for c in song_commands(&a) {
            d.apply(Command::Song(c), reg).unwrap();
        }
        v.sync(d.doc(), reg);
        all.extend(a);
    }
    all
}

fn merges(actions: &[UiAction]) -> Vec<Option<u64>> {
    song_commands(actions)
        .into_iter()
        .filter_map(|c| match c {
            SongCommand::SetClipParamLanes { merge, .. } => Some(merge),
            _ => None,
        })
        .collect()
}

fn sweep() -> Vec<ParamLane> {
    vec![ParamLane::new(
        key("bass"),
        CUTOFF,
        vec![
            pt(0, 200.0, Curve::Linear),
            pt(PPQ, 800.0, Curve::Linear),
            pt(2 * PPQ, 3000.0, Curve::Linear),
        ],
    )]
}

fn at(v: &PianoRollView, tick: i64, value: f32) -> Point {
    v.param_point(0, tick, value).expect("a known lane")
}

fn ctrl() -> Modifiers {
    Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    }
}

#[test]
fn the_param_chip_switches_the_area_to_the_lanes_and_back() {
    let reg = registry();
    let d = Document::new(song_doc());
    let mut v = piano_roll(d.doc(), &reg);
    v.set_controllers_open(true);
    assert!(!v.params_open());
    let chip = v.controller_chip_center(Chip::Params);
    let a = v.handle(&down(chip), d.doc(), &reg);
    v.handle(&up(chip), d.doc(), &reg);
    assert!(a.is_empty() && v.params_open());
    assert_eq!(v.param_lane_shown(), None, "the clip has no lane");
    let back = v.controller_chip_center(Chip::Back);
    v.handle(&down(back), d.doc(), &reg);
    v.handle(&up(back), d.doc(), &reg);
    assert!(!v.params_open());
    assert!(v.controllers_open(), "the area stays");
}

#[test]
fn a_press_on_empty_space_adds_a_point_at_the_value_under_the_pointer() {
    let (mut v, mut d, reg) = setup(sweep());
    let p = at(&v, 3 * PPQ, 1500.0);
    let a = gesture(&mut v, &mut d, &reg, &[down(p), up(p)]);
    let lane = &lanes_of(&d)[0];
    assert_eq!(lane.points.len(), 4);
    let added = lane.points[3];
    assert_eq!(added.tick, 3 * PPQ, "on the snap grid");
    assert!((added.value - 1500.0).abs() < 60.0, "{}", added.value);
    assert!(
        merges(&a).iter().all(Option::is_some),
        "a draw is one gesture"
    );
}

#[test]
fn a_stroke_across_empty_space_draws_a_point_per_grid_step_in_one_undo_step() {
    let (mut v, mut d, reg) = setup(sweep());
    let (p0, p1, p2) = (
        at(&v, 3 * PPQ, 500.0),
        at(&v, 4 * PPQ, 1000.0),
        at(&v, 5 * PPQ, 2000.0),
    );
    let a = gesture(&mut v, &mut d, &reg, &[down(p0), mv(p1), mv(p2), up(p2)]);
    assert_eq!(lanes_of(&d)[0].points.len(), 6);
    let ids: std::collections::BTreeSet<_> = merges(&a).into_iter().flatten().collect();
    assert_eq!(ids.len(), 1, "one merge id for the whole stroke");
    assert!(a.contains(&UiAction::EndMerge));
    d.undo().expect("one undo step");
    assert_eq!(lanes_of(&d)[0].points.len(), 3, "the whole stroke is gone");
}

#[test]
fn dragging_a_point_moves_it_and_keeps_its_curve() {
    let mut lane = sweep();
    lane[0].points[1].curve = Curve::Step;
    let (mut v, mut d, reg) = setup(lane);
    let from = at(&v, PPQ, 800.0);
    let to = at(&v, 3 * PPQ, 1200.0);
    gesture(&mut v, &mut d, &reg, &[down(from), mv(to), up(to)]);
    let pts = &lanes_of(&d)[0].points;
    assert_eq!(pts.len(), 3);
    let moved = pts.iter().find(|p| p.curve == Curve::Step).expect("kept");
    assert_eq!(moved.tick, 3 * PPQ);
}

#[test]
fn the_secondary_button_deletes_a_point_and_the_last_point_drops_the_lane() {
    let (mut v, mut d, reg) = setup(vec![ParamLane::new(
        key("bass"),
        CUTOFF,
        vec![pt(0, 200.0, Curve::Linear), pt(PPQ, 800.0, Curve::Linear)],
    )]);
    let first = at(&v, 0, 200.0);
    gesture(
        &mut v,
        &mut d,
        &reg,
        &[down_with(first, PointerButton::Secondary, 1), up(first)],
    );
    assert_eq!(lanes_of(&d)[0].points.len(), 1);
    let last = at(&v, PPQ, 800.0);
    gesture(
        &mut v,
        &mut d,
        &reg,
        &[down_with(last, PointerButton::Secondary, 1), up(last)],
    );
    assert!(lanes_of(&d).is_empty(), "an empty lane is dropped");
}

#[test]
fn a_command_click_switches_the_curve_of_a_point() {
    let (mut v, mut d, reg) = setup(sweep());
    let p = at(&v, PPQ, 800.0);
    gesture(&mut v, &mut d, &reg, &[down_mods(p, ctrl(), 1), up(p)]);
    assert_eq!(lanes_of(&d)[0].points[1].curve, Curve::Step);
}

#[test]
fn thin_drops_the_points_on_a_straight_line_and_delete_removes_the_selected_one() {
    let line = vec![ParamLane::new(
        key("bass"),
        CUTOFF,
        (0..6)
            .map(|i| pt(i * PPQ, 100.0 + 100.0 * i as f32, Curve::Linear))
            .collect(),
    )];
    let (mut v, mut d, reg) = setup(line);
    let thin = v.controller_chip_center(Chip::Thin);
    gesture(&mut v, &mut d, &reg, &[down(thin), up(thin)]);
    assert_eq!(lanes_of(&d)[0].points.len(), 2, "the ends of the line stay");
    // Select the last point, then Delete.
    let p = at(&v, 5 * PPQ, 600.0);
    gesture(&mut v, &mut d, &reg, &[down(p), up(p)]);
    assert!(v.param_focus());
    match v.command("edit.delete", None, d.doc(), &reg) {
        CommandOutcome::Handled(actions) => {
            for c in song_commands(&actions) {
                d.apply(Command::Song(c), &reg).unwrap();
            }
        }
        other => panic!("{other:?}"),
    }
    v.sync(d.doc(), &reg);
    assert_eq!(lanes_of(&d)[0].points.len(), 1);
}

#[test]
fn the_lane_chip_steps_through_the_lanes_and_the_add_chip_asks_the_app() {
    let mut two = sweep();
    two.push(ParamLane::new(
        key("bass"),
        RESO,
        vec![pt(0, 0.2, Curve::Step), pt(PPQ, 0.8, Curve::Step)],
    ));
    let (mut v, mut d, reg) = setup(two);
    assert_eq!(v.param_lane_shown(), Some(0));
    let lane_chip = v.controller_chip_center(Chip::Lane);
    // The chip is 220 wide with the arrows at its ends: a press near the right end steps on.
    let right = Point::new(lane_chip.x + 106.0, lane_chip.y);
    gesture(&mut v, &mut d, &reg, &[down(right), up(right)]);
    assert_eq!(v.param_lane_shown(), Some(1), "the right arrow steps on");
    let add = v.controller_chip_center(Chip::AddLane);
    let a = gesture(&mut v, &mut d, &reg, &[down(add), up(add)]);
    assert!(a.contains(&UiAction::AddClipParamLane { clip: ClipId(1) }));
}

#[test]
fn a_lane_whose_device_is_gone_draws_no_points_and_takes_no_press() {
    let (mut v, mut d, reg) = setup(vec![ParamLane::new(
        key("nowhere"),
        CUTOFF,
        vec![pt(0, 1.0, Curve::Linear)],
    )]);
    assert_eq!(v.param_point(0, 0, 1.0), None);
    let body = v.controller_rect().center();
    let a = gesture(&mut v, &mut d, &reg, &[down(body), up(body)]);
    assert!(song_commands(&a).is_empty());
}
