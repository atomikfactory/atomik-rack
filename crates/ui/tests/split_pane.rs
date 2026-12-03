//! The split arrangement: two views of the same song, one above the other. Each pane has its
//! own scroll and zoom; the selection, the playhead and every edit are shared.

mod support;

use atomik_device_sdk::Registry;
use atomik_model::{ClipId, RackDoc, SongCommand};
use atomik_ui::arrangement::{DIVIDER_HEIGHT, RULER_HEIGHT, SplitPane};
use atomik_ui::kurbo::{Point, Rect};
use atomik_ui::timeline::Snap;
use atomik_ui::{ArrangementView, CursorHint, DisplayList, TrackButton, UiAction, UiEvent};
use std::path::PathBuf;
use support::song::*;
use support::*;

const UPDATE_ENV: &str = "ATOMIK_UPDATE_GOLDEN";

fn setup() -> (RackDoc, Registry, ArrangementView) {
    let (doc, reg) = (song_doc(), registry());
    let v = arrangement(&doc, &reg);
    (doc, reg, v)
}

fn split() -> (RackDoc, Registry, ArrangementView) {
    let (doc, reg, mut v) = setup();
    v.set_split(true);
    v.sync(&doc, &reg);
    (doc, reg, v)
}

fn send(v: &mut ArrangementView, doc: &RackDoc, reg: &Registry, e: &[UiEvent]) -> Vec<UiAction> {
    run(|ev| v.handle(ev, doc, reg), e)
}

fn in_pane(v: &ArrangementView, pane: SplitPane) -> Point {
    let r = v.pane_rect(pane);
    Point::new(r.x0 + 400.0, r.y0 + 30.0)
}

/// Moves the pointer into `pane` so it becomes the active one.
fn enter(v: &mut ArrangementView, doc: &RackDoc, reg: &Registry, pane: SplitPane) {
    let p = in_pane(v, pane);
    send(v, doc, reg, &[mv(p)]);
    assert_eq!(v.active_pane(), pane);
}

#[test]
fn the_split_halves_the_area_with_a_divider_and_one_view_gives_it_back() {
    let (doc, reg, mut v) = setup();
    let before = v.lane_rect(&key("bass"), 0).unwrap();
    assert!(!v.split_visible());
    assert_eq!(v.pane_rect(SplitPane::Top), ARR_BOUNDS);
    assert_eq!(v.divider_rect(), None);
    v.set_split(true);
    v.sync(&doc, &reg);
    assert!(v.split_visible());
    let (top, bottom) = (v.pane_rect(SplitPane::Top), v.pane_rect(SplitPane::Bottom));
    let div = v.divider_rect().unwrap();
    assert_eq!(top.y0, ARR_BOUNDS.y0);
    assert_eq!(bottom.y1, ARR_BOUNDS.y1);
    assert_eq!(div.height(), DIVIDER_HEIGHT);
    assert_eq!((top.y1, div.y1), (div.y0, bottom.y0));
    assert!((top.height() - bottom.height()).abs() <= 1.0);
    assert_eq!(v.bounds(), ARR_BOUNDS, "the host still sees the whole area");
    assert_eq!(v.active_pane(), SplitPane::Top);
    assert_eq!(v.pane_at(top.center()), Some(SplitPane::Top));
    assert_eq!(v.pane_at(bottom.center()), Some(SplitPane::Bottom));
    assert_eq!(v.pane_at(div.center()), None);
    v.set_split(false);
    v.sync(&doc, &reg);
    assert!(!v.split_visible());
    assert_eq!(v.lane_rect(&key("bass"), 0).unwrap(), before);
    assert_eq!(v.pane_rect(SplitPane::Top), ARR_BOUNDS);
}

#[test]
fn each_pane_scrolls_and_zooms_on_its_own() {
    let (doc, reg, mut v) = split();
    let ppt = v.px_per_tick();
    v.set_px_per_tick(ppt * 4.0);
    v.set_scroll_ticks(2.0 * BAR as f64);
    enter(&mut v, &doc, &reg, SplitPane::Bottom);
    assert_eq!(v.px_per_tick(), ppt, "the lower pane kept the first zoom");
    assert_eq!(v.scroll_ticks(), 0.0);
    v.set_px_per_tick(ppt * 2.0);
    v.set_scroll_ticks(BAR as f64);
    enter(&mut v, &doc, &reg, SplitPane::Top);
    assert_eq!(v.px_per_tick(), ppt * 4.0);
    assert_eq!(v.scroll_ticks(), 2.0 * BAR as f64);
    enter(&mut v, &doc, &reg, SplitPane::Bottom);
    assert_eq!(v.px_per_tick(), ppt * 2.0);
    assert_eq!(v.scroll_ticks(), BAR as f64);
}

#[test]
fn each_pane_has_its_own_vertical_scroll() {
    let (doc, reg, mut v) = split();
    v.set_scroll_y(500.0);
    let top_y = v.scroll_y();
    assert!(top_y > 0.0, "the lanes are taller than the pane");
    enter(&mut v, &doc, &reg, SplitPane::Bottom);
    assert_eq!(v.scroll_y(), 0.0);
    v.set_scroll_y(20.0);
    enter(&mut v, &doc, &reg, SplitPane::Top);
    assert_eq!(v.scroll_y(), top_y);
}

#[test]
fn the_wheel_scrolls_the_pane_under_the_pointer() {
    let (doc, reg, mut v) = split();
    v.set_px_per_tick(v.px_per_tick() * 8.0);
    let before = v.scroll_ticks();
    let p = in_pane(&v, SplitPane::Bottom);
    send(
        &mut v,
        &doc,
        &reg,
        &[UiEvent::Wheel {
            delta: atomik_ui::kurbo::Vec2::new(-3.0, 0.0),
            pos: p,
            modifiers: atomik_ui::Modifiers::SHIFT,
        }],
    );
    assert_eq!(v.active_pane(), SplitPane::Bottom);
    enter(&mut v, &doc, &reg, SplitPane::Top);
    assert_eq!(v.scroll_ticks(), before, "the upper pane did not move");
}

#[test]
fn the_selection_and_the_playhead_are_shared() {
    let (doc, reg, mut v) = split();
    enter(&mut v, &doc, &reg, SplitPane::Top);
    let c = v.clip_rect(ClipId(2)).unwrap();
    send(&mut v, &doc, &reg, &[down(c.center()), up(c.center())]);
    assert_eq!(v.selected_clips(), vec![ClipId(2)]);
    enter(&mut v, &doc, &reg, SplitPane::Bottom);
    assert_eq!(
        v.selected_clips(),
        vec![ClipId(2)],
        "the lower pane sees it"
    );
    // The clip is drawn selected in the lower pane too: its rectangle exists there.
    assert!(v.clip_rect(ClipId(2)).is_some());
    v.set_playhead(2 * BAR);
    enter(&mut v, &doc, &reg, SplitPane::Top);
    assert_eq!(v.playhead(), 2 * BAR);
}

#[test]
fn an_edit_from_either_pane_is_the_same_kind_of_action() {
    let (doc, reg, mut v) = split();
    v.set_snap(Snap::Beat);
    let mut moves = Vec::new();
    for pane in [SplitPane::Top, SplitPane::Bottom] {
        enter(&mut v, &doc, &reg, pane);
        let c = v.clip_rect(ClipId(2)).unwrap();
        let from = Point::new(c.center().x, c.center().y);
        let to = Point::new(from.x + 30.0, from.y);
        let a = send(&mut v, &doc, &reg, &[down(from), mv(to), up(to)]);
        moves.push(
            song_commands(&a)
                .into_iter()
                .filter(|c| matches!(c, SongCommand::SetClipGeometry { .. }))
                .count(),
        );
    }
    assert!(moves[0] > 0 && moves[1] > 0, "both panes edit: {moves:?}");
}

#[test]
fn a_drag_keeps_its_pane_when_the_pointer_crosses_the_divider() {
    let (doc, reg, mut v) = split();
    enter(&mut v, &doc, &reg, SplitPane::Top);
    let c = v.clip_rect(ClipId(2)).unwrap();
    let from = c.center();
    send(&mut v, &doc, &reg, &[down(from)]);
    assert!(v.is_dragging());
    let low = in_pane(&v, SplitPane::Bottom);
    send(&mut v, &doc, &reg, &[mv(low)]);
    assert_eq!(v.active_pane(), SplitPane::Top, "the drag holds the pane");
    send(&mut v, &doc, &reg, &[up(low)]);
    assert!(!v.is_dragging());
    send(&mut v, &doc, &reg, &[mv(low)]);
    assert_eq!(v.active_pane(), SplitPane::Bottom);
}

#[test]
fn the_divider_is_dragged_and_stays_in_range() {
    let (doc, reg, mut v) = split();
    let div = v.divider_rect().unwrap();
    send(&mut v, &doc, &reg, &[mv(div.center())]);
    assert_eq!(v.cursor(), CursorHint::ResizeVertical);
    let to = Point::new(div.center().x, 120.0);
    send(&mut v, &doc, &reg, &[down(div.center()), mv(to)]);
    assert_eq!(v.cursor(), CursorHint::ResizeVertical, "while dragging");
    assert!(v.split_fraction() < 0.4);
    let top = v.pane_rect(SplitPane::Top);
    assert!((top.y1 - (120.0 - DIVIDER_HEIGHT / 2.0)).abs() <= 1.5);
    send(&mut v, &doc, &reg, &[mv(Point::new(10.0, -500.0))]);
    assert!(v.split_fraction() >= atomik_ui::arrangement::MIN_SPLIT_FRACTION);
    send(&mut v, &doc, &reg, &[up(to)]);
    let f = v.split_fraction();
    send(&mut v, &doc, &reg, &[mv(Point::new(10.0, 400.0))]);
    assert_eq!(v.split_fraction(), f, "released: the divider stays");
    v.set_split_fraction(f64::NAN);
    assert_eq!(
        v.split_fraction(),
        atomik_ui::arrangement::DEFAULT_SPLIT_FRACTION
    );
    v.set_split_fraction(5.0);
    assert_eq!(
        v.split_fraction(),
        atomik_ui::arrangement::MAX_SPLIT_FRACTION
    );
}

#[test]
fn a_press_on_the_divider_edits_nothing_and_keeps_the_selection() {
    let (doc, reg, mut v) = split();
    v.set_selected_clips(&[ClipId(1)]);
    let div = v.divider_rect().unwrap();
    let a = send(&mut v, &doc, &reg, &[down(div.center()), up(div.center())]);
    assert!(a.is_empty());
    assert_eq!(v.selected_clips(), vec![ClipId(1)]);
}

#[test]
fn the_inspector_and_the_marker_list_belong_to_the_top_pane() {
    let (doc, reg, mut v) = split();
    v.set_inspector(true);
    v.set_marker_list(true);
    v.sync(&doc, &reg);
    let top_full = v.pane_rect(SplitPane::Top);
    let bottom = v.pane_rect(SplitPane::Bottom);
    // The lower pane has the full width and no inspector strip: a lane reaches its bottom.
    enter(&mut v, &doc, &reg, SplitPane::Bottom);
    assert_eq!(v.pane_rect(SplitPane::Bottom), bottom);
    let lane = v.lane_rect(&key("bass"), 0).unwrap();
    assert_eq!(lane.x1, bottom.x1);
    enter(&mut v, &doc, &reg, SplitPane::Top);
    let lane = v.lane_rect(&key("bass"), 0).unwrap();
    assert!(
        lane.x1 < top_full.x1,
        "the marker list takes the right edge"
    );
}

#[test]
fn the_other_pane_pages_to_the_playhead_while_following() {
    let (doc, reg, mut v) = split();
    v.set_follow(true);
    v.set_playing(true);
    v.set_px_per_tick(v.px_per_tick() * 8.0);
    enter(&mut v, &doc, &reg, SplitPane::Bottom);
    v.set_px_per_tick(v.px_per_tick() * 8.0);
    v.set_playhead(3 * BAR);
    assert!(v.scroll_ticks() > 0.0, "the active pane followed");
    enter(&mut v, &doc, &reg, SplitPane::Top);
    assert!(v.scroll_ticks() > 0.0, "the other pane followed too");
}

#[test]
fn a_pane_is_painted_from_its_own_layers() {
    let (doc, reg, mut v) = split();
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    let (lanes, headers) = v.layer_records();
    assert!(lanes >= 1 && headers >= 1);
    let mut again = DisplayList::new();
    v.paint(&mut again, &doc, &reg);
    assert_eq!(
        v.layer_records(),
        (lanes, headers),
        "nothing changed: replayed"
    );
    assert_eq!(dl.to_json(), again.to_json());
    // The cached paint equals the uncached one.
    v.set_layer_cache(false);
    let mut plain = DisplayList::new();
    v.paint(&mut plain, &doc, &reg);
    assert_eq!(dl.to_json(), plain.to_json());
}

#[test]
fn the_split_survives_a_new_area_and_a_song_edit() {
    let (mut doc, reg, mut v) = split();
    v.set_bounds(Rect::new(0.0, 0.0, 1000.0, 600.0));
    let (top, bottom) = (v.pane_rect(SplitPane::Top), v.pane_rect(SplitPane::Bottom));
    assert_eq!(top.y0, 0.0);
    assert_eq!(bottom.y1, 600.0);
    assert_eq!(top.x1, 1000.0);
    doc.song_mut().tracks.pop();
    v.sync(&doc, &reg);
    assert!(v.split_visible());
    assert!(top.height() > RULER_HEIGHT);
}

#[test]
fn focusing_a_pane_by_pointer_waits_for_a_menu() {
    let (doc, reg, mut v) = split();
    enter(&mut v, &doc, &reg, SplitPane::Top);
    let at = v
        .track_button_center(&key("bass"), TrackButton::AddLane)
        .unwrap();
    send(&mut v, &doc, &reg, &[down(at), up(at)]);
    assert!(!v.menu_labels().is_empty(), "the lane menu is open");
    let low = in_pane(&v, SplitPane::Bottom);
    v.focus_pane(SplitPane::Bottom);
    assert_eq!(
        v.active_pane(),
        SplitPane::Top,
        "the open menu keeps the pane"
    );
    assert!(!v.focus_pane_at(low));
}

// ------------------------------------------------------ golden

fn check(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os(UPDATE_ENV).is_some_and(|v| v == "1") {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {}; run with {UPDATE_ENV}=1", path.display()))
        .replace("\r\n", "\n");
    assert_eq!(
        expected, actual,
        "{name} differs (regenerate with {UPDATE_ENV}=1)"
    );
}

/// The ops between the clip that starts at `head` and the pop that ends it.
fn ops_of(dl: &DisplayList, head: &str) -> String {
    let json = dl.to_json();
    let mut lines = json.lines().skip_while(|l| !l.starts_with(head));
    let mut out = Vec::new();
    for l in lines.by_ref().skip(1) {
        if l.starts_with("{\"pop_clip\"") {
            break;
        }
        out.push(l);
    }
    out.join("\n")
}

#[test]
fn golden_of_a_split_arrangement_with_the_overview_in_each_pane() {
    let (mut doc, reg) = (song_doc(), registry());
    doc.song_mut().end = 6 * BAR;
    let mut v = arrangement(&doc, &reg);
    v.set_song_overview(true);
    v.set_split(true);
    v.set_split_fraction(0.55);
    v.set_playhead(2 * BAR);
    v.sync(&doc, &reg);
    // The upper pane zoomed in on the second bar, the lower one showing the whole song.
    v.set_px_per_tick(v.px_per_tick() * 4.0);
    v.set_scroll_ticks(BAR as f64);
    v.set_selected_clips(&[ClipId(2)]);
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    let mut out = String::new();
    for pane in [SplitPane::Top, SplitPane::Bottom] {
        let r = v.pane_rect(pane);
        out.push_str(&format!("# {pane:?} {r:?}\n"));
    }
    out.push_str(&format!("# divider {:?}\n", v.divider_rect().unwrap()));
    for (name, head) in [
        (
            "top overview",
            "{\"clip\":{\"rect\":[208.00,40.00,1200.00,76.00]",
        ),
        (
            "bottom overview",
            "{\"clip\":{\"rect\":[208.00,274.00,1200.00,310.00]",
        ),
    ] {
        out.push_str(&format!("# {name}\n{}\n", ops_of(&dl, head)));
    }
    let json = dl.to_json();
    let tail: Vec<&str> = json.lines().rev().take(16).collect();
    out.push_str("# divider ops\n");
    out.push_str(&tail.into_iter().rev().collect::<Vec<_>>().join("\n"));
    out.push('\n');
    check("arrangement_split_1x.json", &out);
}
