//! Navigation chrome: the song overview strip and the vertical scrollbar with its zoom buttons
//! in the arrangement, the scrollbar and zoom buttons of the piano roll, the faint notes of the
//! neighbouring clips and the next and previous clip commands.

mod support;

use atomik_device_sdk::Registry;
use atomik_model::{ClipId, Lane, RackDoc};
use atomik_ui::arrangement::{OVERVIEW_HEIGHT, RULER_HEIGHT};
use atomik_ui::keymap::CommandOutcome;
use atomik_ui::kurbo::{Point, Rect};
use atomik_ui::{ArrangementView, DisplayList, PianoRollView, UiAction, UiEvent};
use std::path::PathBuf;
use support::song::*;
use support::*;

const UPDATE_ENV: &str = "ATOMIK_UPDATE_GOLDEN";

fn setup() -> (RackDoc, Registry, ArrangementView) {
    let (doc, reg) = (song_doc(), registry());
    let v = arrangement(&doc, &reg);
    (doc, reg, v)
}

fn send(v: &mut ArrangementView, doc: &RackDoc, reg: &Registry, e: &[UiEvent]) -> Vec<UiAction> {
    run(|ev| v.handle(ev, doc, reg), e)
}

/// The view zoomed in so the song is wider than the timeline: about 1.3 bars show.
fn zoomed(v: &mut ArrangementView) {
    v.set_px_per_tick(v.px_per_tick() * 8.0);
    v.set_scroll_ticks(0.0);
}

fn centre(r: Rect) -> Point {
    r.center()
}

// ------------------------------------------------------ overview strip

#[test]
fn the_overview_is_off_until_shown_and_takes_its_height_under_the_ruler() {
    let (doc, reg, mut v) = setup();
    assert!(!v.song_overview_visible());
    assert_eq!(v.overview_rect().height(), 0.0);
    let before = v.lane_rect(&key("bass"), 0).unwrap();
    let marker_y = v.marker_strip_rect().y0;
    v.set_song_overview(true);
    v.sync(&doc, &reg);
    let r = v.overview_rect();
    assert_eq!((r.y0, r.height()), (RULER_HEIGHT, OVERVIEW_HEIGHT));
    let after = v.lane_rect(&key("bass"), 0).unwrap();
    assert!((after.y0 - before.y0 - OVERVIEW_HEIGHT).abs() < 1e-9);
    v.set_marker_strip(true);
    assert!((v.marker_strip_rect().y0 - (marker_y + OVERVIEW_HEIGHT)).abs() < 1e-9);
    v.set_marker_strip(false);
    v.set_song_overview(false);
    assert_eq!(v.lane_rect(&key("bass"), 0).unwrap().y0, before.y0);
}

#[test]
fn a_click_outside_the_frame_centres_the_view_there() {
    let (doc, reg, mut v) = setup();
    v.set_song_overview(true);
    zoomed(&mut v);
    let strip = v.overview_rect();
    let frame = v.overview_view_rect();
    assert!(frame.width() < strip.width() / 2.0, "the frame is a part");
    let x = strip.x1 - 40.0;
    let a = send(
        &mut v,
        &doc,
        &reg,
        &[
            down(Point::new(x, strip.center().y)),
            up(Point::new(x, strip.center().y)),
        ],
    );
    assert!(
        a.is_empty(),
        "a click on the strip changes no document: {a:?}"
    );
    let now = v.overview_view_rect();
    let mid = (now.x0 + now.x1) / 2.0;
    assert!(
        (mid - x).abs() <= 2.0,
        "the frame is centred on the click ({mid} vs {x})"
    );
    assert!(v.scroll_ticks() > 0.0);
}

#[test]
fn dragging_the_frame_scrolls_by_the_strips_scale() {
    let (doc, reg, mut v) = setup();
    v.set_song_overview(true);
    zoomed(&mut v);
    let frame = v.overview_view_rect();
    let y = v.overview_rect().center().y;
    let from = Point::new(frame.center().x, y);
    let to = Point::new(from.x + 30.0, y);
    let ppt = v.px_per_tick();
    send(&mut v, &doc, &reg, &[down(from), mv(to)]);
    let moved = v.overview_view_rect();
    assert!(
        (moved.x0 - (frame.x0 + 30.0)).abs() < 1.0,
        "{} vs {}",
        moved.x0,
        frame.x0 + 30.0
    );
    assert_eq!(v.px_per_tick(), ppt, "a body drag does not zoom");
    send(&mut v, &doc, &reg, &[up(to)]);
    assert!(v.scroll_ticks() > 0.0);
}

#[test]
fn dragging_an_edge_zooms_and_the_far_edge_stays() {
    let (doc, reg, mut v) = setup();
    v.set_song_overview(true);
    zoomed(&mut v);
    let frame = v.overview_view_rect();
    let y = v.overview_rect().center().y;
    let (scroll, ppt) = (v.scroll_ticks(), v.px_per_tick());
    let from = Point::new(frame.x1 - 1.0, y);
    let to = Point::new(from.x + 40.0, y);
    send(&mut v, &doc, &reg, &[down(from), mv(to), up(to)]);
    assert!(
        v.px_per_tick() < ppt,
        "a wider frame shows more: zoomed out"
    );
    assert!(
        (v.scroll_ticks() - scroll).abs() < 1e-6,
        "the left edge stays"
    );
    let (scroll, ppt) = (v.scroll_ticks(), v.px_per_tick());
    let frame = v.overview_view_rect();
    let right_tick = scroll + (v.bounds().x1 - 208.0) / ppt;
    let from = Point::new(frame.x0 + 1.0, y);
    let to = Point::new(from.x + 20.0, y);
    send(&mut v, &doc, &reg, &[down(from), mv(to), up(to)]);
    assert!(
        v.px_per_tick() > ppt,
        "a narrower frame shows less: zoomed in"
    );
    let right_now = v.scroll_ticks() + (v.bounds().x1 - 208.0) / v.px_per_tick();
    assert!(
        (right_now - right_tick).abs() < 1e-3,
        "the right edge stays"
    );
}

#[test]
fn the_strip_swallows_its_presses_whatever_the_button() {
    let (doc, reg, mut v) = setup();
    v.set_song_overview(true);
    let p = centre(v.overview_rect());
    let a = send(&mut v, &doc, &reg, &[right_down(p), right_up(p)]);
    assert!(a.is_empty(), "{a:?}");
    assert_eq!(v.scroll_ticks(), 0.0);
}

#[test]
fn the_strip_has_a_tooltip_and_a_hover() {
    let (doc, reg, mut v) = setup();
    v.set_song_overview(true);
    let p = centre(v.overview_rect());
    send(&mut v, &doc, &reg, &[mv(p)]);
    let help = v.help_at(p).expect("a tooltip");
    assert_eq!(help.id.as_deref(), Some("arrangement.overview"));
}

// ------------------------------------------------------ vertical scrollbar

/// A short view so the lanes scroll.
fn short() -> (RackDoc, Registry, ArrangementView) {
    let (doc, reg) = (song_doc(), registry());
    let mut v = ArrangementView::new(atomik_ui::Theme::dark());
    v.set_bounds(Rect::new(0.0, 0.0, 1200.0, 200.0));
    v.sync(&doc, &reg);
    (doc, reg, v)
}

#[test]
fn the_scrollbar_thumb_drags_the_lanes() {
    let (doc, reg, mut v) = short();
    assert_eq!(v.scroll_y(), 0.0);
    let thumb = v.vscroll_thumb();
    let track = v.vscroll_rect();
    assert!(
        thumb.height() < track.height(),
        "the lanes are taller than the view"
    );
    let from = centre(thumb);
    let to = Point::new(from.x, track.y1);
    send(&mut v, &doc, &reg, &[down(from), mv(to), up(to)]);
    assert!(v.scroll_y() > 0.0, "scrolled to {}", v.scroll_y());
    let low = v.vscroll_thumb();
    assert!(
        (low.y1 - track.y1).abs() < 1.0,
        "the thumb is at the bottom"
    );
}

#[test]
fn a_click_in_the_track_pages_the_thumb_to_it() {
    let (doc, reg, mut v) = short();
    let track = v.vscroll_rect();
    let p = Point::new(track.center().x, track.y1 - 4.0);
    send(&mut v, &doc, &reg, &[down(p), up(p)]);
    assert!(v.scroll_y() > 0.0);
}

#[test]
fn the_zoom_buttons_step_the_track_zoom() {
    let (doc, reg, mut v) = setup();
    assert!((v.track_zoom() - 1.0).abs() < 1e-9);
    let plus = centre(v.vzoom_button_rect(true));
    let minus = centre(v.vzoom_button_rect(false));
    let a = send(&mut v, &doc, &reg, &[down(plus), up(plus)]);
    assert!(a.is_empty(), "the zoom is view state: {a:?}");
    assert!((v.track_zoom() - 1.25).abs() < 1e-9);
    send(&mut v, &doc, &reg, &[down(minus), up(minus)]);
    send(&mut v, &doc, &reg, &[down(minus), up(minus)]);
    assert!((v.track_zoom() - 0.8).abs() < 1e-9);
    let help = v.help_at(plus).expect("a tooltip");
    assert_eq!(help.id.as_deref(), Some("arrangement.vzoom_in"));
}

#[test]
fn the_scrollbar_never_reaches_a_clip_under_it() {
    let (doc, reg, mut v) = setup();
    let track = v.vscroll_rect();
    let p = Point::new(track.center().x, track.y0 + 5.0);
    let a = send(&mut v, &doc, &reg, &[down(p), up(p)]);
    assert!(a.is_empty(), "{a:?}");
    assert!(v.selected_clips().is_empty());
}

// ------------------------------------------------------ piano roll

fn roll(open: u64) -> (RackDoc, Registry, PianoRollView) {
    let (doc, reg) = (song_doc(), registry());
    let mut v = PianoRollView::new(atomik_ui::Theme::dark());
    v.set_bounds(ROLL_BOUNDS);
    v.open(ClipId(open));
    v.sync(&doc, &reg);
    (doc, reg, v)
}

fn roll_send(v: &mut PianoRollView, doc: &RackDoc, reg: &Registry, e: &[UiEvent]) -> Vec<UiAction> {
    run(|ev| v.handle(ev, doc, reg), e)
}

#[test]
fn the_roll_shows_the_notes_of_the_other_clips_of_its_track_in_its_own_ticks() {
    let (_, _, v) = roll(1);
    // Clip 5 starts at bar 5, loops one bar and runs two: three notes, twice.
    let ghosts = v.neighbour_notes();
    assert_eq!(ghosts.len(), 6);
    assert_eq!(ghosts[0].tick, 4 * BAR);
    assert!(
        ghosts
            .iter()
            .any(|g| g.tick == 5 * BAR + 2 * PPQ && g.key == 67)
    );
    // A looped clip shows its loop window, which the neighbours do not line up with.
    let (_, _, v) = roll(5);
    assert!(v.neighbour_notes().is_empty());
}

/// A bass track of two note clips side by side: the first has one note, the second two.
fn two_clips() -> RackDoc {
    let mut doc = song_doc();
    let a = notes_clip(1, 0, 2 * BAR, vec![n(0, PPQ, 60, 0.8)]);
    let b = notes_clip(
        2,
        2 * BAR,
        2 * BAR,
        vec![n(0, PPQ, 62, 0.8), n(PPQ, PPQ, 64, 0.8)],
    );
    doc.song_mut().tracks = vec![track("bass", vec![Lane::notes().with_clips(vec![a, b])])];
    doc.song_mut().next_clip_id = 3;
    doc
}

#[test]
fn the_neighbours_can_be_turned_off_and_are_not_editable() {
    let (doc, reg) = (two_clips(), registry());
    let mut v = PianoRollView::new(atomik_ui::Theme::dark());
    v.set_bounds(ROLL_BOUNDS);
    v.open(ClipId(1));
    v.sync(&doc, &reg);
    assert!(v.neighbours_on());
    let ghosts = v.neighbour_notes().to_vec();
    assert_eq!(ghosts.len(), 2);
    assert_eq!((ghosts[0].tick, ghosts[0].key), (2 * BAR, 62));
    v.set_neighbours(false);
    v.sync(&doc, &reg);
    assert!(v.neighbour_notes().is_empty());
    v.set_neighbours(true);
    v.sync(&doc, &reg);
    assert_eq!(v.neighbour_notes().len(), 2);
    // Zoomed out so the second clip is on screen, a press on a ghost selects nothing and edits
    // nothing.
    let wheel = UiEvent::Wheel {
        delta: atomik_ui::kurbo::Vec2::new(0.0, -6.0),
        pos: Point::new(500.0, 200.0),
        modifiers: atomik_ui::Modifiers {
            ctrl: true,
            ..atomik_ui::Modifiers::NONE
        },
    };
    roll_send(&mut v, &doc, &reg, &[wheel]);
    let p = Point::new(v.tick_to_x(ghosts[0].tick) + 2.0, v.key_center_y(62));
    assert!(
        p.x < ROLL_BOUNDS.x1 && p.y < ROLL_BOUNDS.y1,
        "the ghost is on screen: {p:?}"
    );
    let a = roll_send(&mut v, &doc, &reg, &[down(p), up(p)]);
    assert!(v.selected_notes().is_empty(), "{a:?}");
    assert!(commands(&a).is_empty(), "no edit: {a:?}");
}

#[test]
fn the_ghosts_are_drawn_faint_and_only_when_on() {
    let (doc, reg) = (two_clips(), registry());
    let mut v = PianoRollView::new(atomik_ui::Theme::dark());
    v.set_bounds(ROLL_BOUNDS);
    v.open(ClipId(1));
    v.sync(&doc, &reg);
    // Zoomed out so the second clip is on screen.
    let wheel = UiEvent::Wheel {
        delta: atomik_ui::kurbo::Vec2::new(0.0, -6.0),
        pos: Point::new(500.0, 200.0),
        modifiers: atomik_ui::Modifiers {
            ctrl: true,
            ..atomik_ui::Modifiers::NONE
        },
    };
    roll_send(&mut v, &doc, &reg, &[wheel]);
    let mut on = DisplayList::new();
    v.paint(&mut on, &doc, &reg);
    v.set_neighbours(false);
    let mut off = DisplayList::new();
    v.paint(&mut off, &doc, &reg);
    let (on, off) = (on.to_json(), off.to_json());
    assert!(
        on.lines().count() >= off.lines().count() + 4,
        "the two ghosts add a fill and an outline each"
    );
}

#[test]
fn next_and_previous_clip_open_the_neighbour_in_start_order() {
    let (doc, reg, mut v) = roll(1);
    let out = v.command("editor.next_clip", None, &doc, &reg);
    assert!(matches!(
        &out,
        CommandOutcome::Handled(a) if matches!(a.as_slice(), [UiAction::OpenPianoRoll(ClipId(5))])
    ));
    assert!(matches!(
        v.command("editor.previous_clip", None, &doc, &reg),
        CommandOutcome::Declined
    ));
    let (doc, reg, mut v) = roll(5);
    assert!(matches!(
        v.command("editor.next_clip", None, &doc, &reg),
        CommandOutcome::Declined
    ));
    assert!(matches!(
        v.command("editor.previous_clip", None, &doc, &reg),
        CommandOutcome::Handled(a) if matches!(a.as_slice(), [UiAction::OpenPianoRoll(ClipId(1))])
    ));
}

#[test]
fn the_roll_scrollbar_and_zoom_buttons_work() {
    let (doc, reg, mut v) = roll(1);
    let keys = v.key_height();
    let plus = centre(v.vzoom_button_rect(true));
    roll_send(&mut v, &doc, &reg, &[down(plus), up(plus)]);
    assert!((v.key_height() - keys * 1.25).abs() < 1e-9);
    let minus = centre(v.vzoom_button_rect(false));
    roll_send(&mut v, &doc, &reg, &[down(minus), up(minus)]);
    assert!((v.key_height() - keys).abs() < 1e-9);
    // Zoomed in, the thumb is shorter than its track and dragging it scrolls the keys.
    for _ in 0..4 {
        roll_send(&mut v, &doc, &reg, &[down(plus), up(plus)]);
    }
    let (track, thumb) = (v.vscroll_rect(), v.vscroll_thumb());
    assert!(thumb.height() < track.height());
    let y0 = v.key_center_y(60);
    let from = centre(thumb);
    let to = Point::new(from.x, track.y1);
    roll_send(&mut v, &doc, &reg, &[down(from), mv(to), up(to)]);
    assert!(v.key_center_y(60) < y0, "the keys scrolled up");
    let help = v.help_at(plus).expect("a tooltip");
    assert_eq!(help.id.as_deref(), Some("roll.vzoom_in"));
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
fn golden_of_the_overview_strip_whole_and_zoomed_with_a_loop_and_a_marker() {
    let mut out = String::new();
    for (name, zoom) in [("whole", false), ("zoomed", true)] {
        let (mut doc, reg) = (song_doc(), registry());
        doc.song_mut().end = 6 * BAR;
        doc.song_mut().markers.push(atomik_model::Marker {
            id: 1,
            tick: 3 * BAR,
            name: "Chorus".into(),
            color: Some([0xe0, 0x60, 0x60]),
        });
        let mut v = arrangement(&doc, &reg);
        v.set_song_overview(true);
        if zoom {
            zoomed(&mut v);
            v.set_scroll_ticks(2.0 * BAR as f64);
        }
        v.set_playhead(2 * BAR + PPQ);
        v.sync(&doc, &reg);
        let mut dl = DisplayList::new();
        v.paint(&mut dl, &doc, &reg);
        out.push_str(&format!(
            "# {name}\n{}\n",
            ops_of(&dl, "{\"clip\":{\"rect\":[208.00,40.00,1200.00,76.00]")
        ));
    }
    check("arrangement_overview_1x.json", &out);
}
