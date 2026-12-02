//! The overview strip of the note editor and the audio editor: the open clip in miniature under
//! the toolbar, with a frame that scrolls and zooms the editor's own axis.

mod support;

use atomik_device_sdk::Registry;
use atomik_model::{ClipId, Document};
use atomik_ui::clip_strip::STRIP_HEIGHT;
use atomik_ui::kurbo::{Point, Rect};
use atomik_ui::{AudioEditorView, DisplayList, PianoRollView, UiAction, UiEvent};
use std::path::PathBuf;
use support::audio::*;
use support::song::*;
use support::*;

const UPDATE_ENV: &str = "ATOMIK_UPDATE_GOLDEN";
const CLIP: ClipId = ClipId(10);

fn roll() -> (atomik_model::RackDoc, Registry, PianoRollView) {
    let (doc, reg) = (song_doc(), registry());
    let v = piano_roll(&doc, &reg);
    (doc, reg, v)
}

fn audio() -> (Document, Registry, AudioEditorView) {
    let reg = registry();
    let doc = Document::new(audio_doc());
    let mut v = AudioEditorView::new(atomik_ui::Theme::dark());
    v.set_bounds(Rect::new(0.0, 0.0, 1000.0, 500.0));
    v.set_peaks(HASH_A, pyramid(FRAMES_A, 2));
    v.open(CLIP);
    v.sync(doc.doc(), &reg);
    (doc, reg, v)
}

fn roll_send(
    v: &mut PianoRollView,
    doc: &atomik_model::RackDoc,
    reg: &Registry,
    e: &[UiEvent],
) -> Vec<UiAction> {
    run(|ev| v.handle(ev, doc, reg), e)
}

fn audio_send(
    v: &mut AudioEditorView,
    doc: &Document,
    reg: &Registry,
    e: &[UiEvent],
) -> Vec<UiAction> {
    run(|ev| v.handle(ev, doc.doc(), reg), e)
}

// ------------------------------------------------------ the note editor

#[test]
fn the_roll_strip_is_off_until_shown_and_pushes_the_grid_down() {
    let (doc, reg, mut v) = roll();
    assert!(!v.overview_visible());
    assert_eq!(v.overview_rect(), Rect::ZERO);
    let ruler = v.ruler_y();
    v.set_overview(true);
    v.sync(&doc, &reg);
    let r = v.overview_rect();
    assert_eq!(r.height(), STRIP_HEIGHT);
    assert!((v.ruler_y() - (ruler + STRIP_HEIGHT)).abs() < 1e-9);
    assert!(r.y1 <= v.ruler_y(), "the strip sits above the ruler");
    v.set_overview(false);
    assert_eq!(v.ruler_y(), ruler);
}

#[test]
fn the_roll_frame_covers_a_clip_that_fits_and_shrinks_when_zoomed() {
    let (doc, reg, mut v) = roll();
    v.set_overview(true);
    v.sync(&doc, &reg);
    let strip = v.overview_rect();
    let whole = v.overview_view_rect();
    assert!(whole.width() > strip.width() - 8.0, "the whole clip shows");
    // Drag the right edge to the middle: the view zooms to about half the clip.
    let ppt = v.px_per_tick();
    let y = strip.center().y;
    let edge = Point::new(whole.x1 - 1.0, y);
    let to = Point::new((whole.x0 + whole.x1) / 2.0, y);
    let a = roll_send(&mut v, &doc, &reg, &[down(edge), mv(to), up(to)]);
    assert!(a.is_empty(), "the strip edits no document: {a:?}");
    assert!(v.px_per_tick() > ppt * 1.5, "zoomed in");
    let half = v.overview_view_rect();
    assert!(half.width() < whole.width() * 0.6, "{half:?}");
}

#[test]
fn dragging_the_roll_frame_scrolls_the_grid_and_a_click_outside_centres_it() {
    let (doc, reg, mut v) = roll();
    v.set_overview(true);
    v.sync(&doc, &reg);
    let strip = v.overview_rect();
    let whole = v.overview_view_rect();
    let y = strip.center().y;
    let edge = Point::new(whole.x1 - 1.0, y);
    let mid = Point::new(whole.x0 + whole.width() * 0.25, y);
    roll_send(&mut v, &doc, &reg, &[down(edge), mv(mid), up(mid)]);
    let frame = v.overview_view_rect();
    let x0 = v.tick_to_x(0);
    // Grab the middle of the frame and drag it right.
    let from = Point::new(frame.center().x, y);
    let to = Point::new(from.x + 60.0, y);
    roll_send(&mut v, &doc, &reg, &[down(from), mv(to), up(to)]);
    assert!(v.tick_to_x(0) < x0, "the grid scrolled to the right part");
    let moved = v.overview_view_rect();
    assert!((moved.x0 - (frame.x0 + 60.0)).abs() < 1.5, "{moved:?}");
    // A press just right of the frame centres the view there.
    let far = Point::new(moved.x1 + 30.0, y);
    roll_send(&mut v, &doc, &reg, &[down(far), up(far)]);
    let now = v.overview_view_rect();
    assert!(((now.x0 + now.x1) / 2.0 - far.x).abs() <= 12.0, "{now:?}");
}

#[test]
fn a_press_on_the_roll_strip_does_not_reach_a_note() {
    let (doc, reg, mut v) = roll();
    v.set_overview(true);
    v.sync(&doc, &reg);
    let p = v.overview_rect().center();
    let a = roll_send(&mut v, &doc, &reg, &[down(p), up(p)]);
    assert!(a.is_empty());
    assert!(v.selected_notes().is_empty());
}

// ------------------------------------------------------ the audio editor

#[test]
fn the_audio_strip_is_off_until_shown_and_pushes_the_waveform_down() {
    let (d, reg, mut v) = audio();
    assert!(!v.overview_visible());
    assert_eq!(v.overview_rect().height(), 0.0);
    let wave = v.wave_rect();
    v.set_overview(true);
    v.sync(d.doc(), &reg);
    let r = v.overview_rect();
    assert_eq!(r.height(), STRIP_HEIGHT);
    assert!(r.y0 > 0.0, "under the toolbar");
    assert!((v.wave_rect().y0 - (wave.y0 + STRIP_HEIGHT)).abs() < 1e-9);
    assert!(r.y1 <= v.wave_rect().y0);
    v.set_overview(false);
    assert_eq!(v.wave_rect(), wave);
}

#[test]
fn dragging_the_audio_frame_zooms_and_scrolls_the_waveform() {
    let (d, reg, mut v) = audio();
    v.set_overview(true);
    v.sync(d.doc(), &reg);
    let strip = v.overview_rect();
    let whole = v.overview_view_rect();
    assert!(whole.width() > strip.width() - 8.0, "zoom 1 shows the clip");
    let y = strip.center().y;
    let x0 = v.tick_x(0);
    let edge = Point::new(whole.x1 - 1.0, y);
    let to = Point::new((whole.x0 + whole.x1) / 2.0, y);
    let a = audio_send(&mut v, &d, &reg, &[down(edge), mv(to), up(to)]);
    assert!(a.is_empty(), "the strip edits no document: {a:?}");
    let half = v.overview_view_rect();
    assert!(half.width() < whole.width() * 0.6, "{half:?}");
    assert_eq!(v.tick_x(0), x0, "the left edge stayed");
    // Drag the frame right: the waveform scrolls.
    let from = Point::new(half.center().x, y);
    let to = Point::new(from.x + 80.0, y);
    audio_send(&mut v, &d, &reg, &[down(from), mv(to), up(to)]);
    assert!(v.tick_x(0) < x0, "scrolled");
    let moved = v.overview_view_rect();
    assert!((moved.x0 - (half.x0 + 80.0)).abs() < 1.5, "{moved:?}");
}

#[test]
fn a_press_on_the_audio_strip_adds_no_marker() {
    let (d, reg, mut v) = audio();
    v.set_overview(true);
    v.sync(d.doc(), &reg);
    let p = v.overview_rect().center();
    let a = audio_send(&mut v, &d, &reg, &[down(p), up(p)]);
    assert!(a.is_empty());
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

fn head_of(r: Rect) -> String {
    format!(
        "{{\"clip\":{{\"rect\":[{:.2},{:.2},{:.2},{:.2}]",
        r.x0, r.y0, r.x1, r.y1
    )
}

#[test]
fn golden_of_the_note_editor_strip() {
    let (doc, reg, mut v) = roll();
    v.set_overview(true);
    v.sync(&doc, &reg);
    // Zoomed in on the middle of the clip, the playhead on the second beat.
    let strip = v.overview_rect();
    let whole = v.overview_view_rect();
    let y = strip.center().y;
    let edge = Point::new(whole.x1 - 1.0, y);
    let to = Point::new((whole.x0 + whole.x1) / 2.0, y);
    roll_send(&mut v, &doc, &reg, &[down(edge), mv(to), up(to)]);
    v.set_playhead(15_360);
    let mut dl = DisplayList::new();
    v.paint(&mut dl, &doc, &reg);
    let out = format!("{}\n", ops_of(&dl, &head_of(v.overview_rect())));
    check("piano_roll_overview_1x.json", &out);
}

#[test]
fn golden_of_the_audio_editor_strip() {
    let (d, reg, mut v) = audio();
    v.set_overview(true);
    v.sync(d.doc(), &reg);
    let strip = v.overview_rect();
    let whole = v.overview_view_rect();
    let y = strip.center().y;
    let edge = Point::new(whole.x1 - 1.0, y);
    let to = Point::new((whole.x0 + whole.x1) / 2.0, y);
    audio_send(&mut v, &d, &reg, &[down(edge), mv(to), up(to)]);
    let mut dl = DisplayList::new();
    v.paint(&mut dl, d.doc(), &reg);
    let out = format!("{}\n", ops_of(&dl, &head_of(v.overview_rect())));
    check("audio_editor_overview_1x.json", &out);
}
