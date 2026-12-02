//! FileBrowserView behaviour: list, selection, preview, keyboard, search, tree, menus, drag,
//! info requests and large-list performance. Driven through `handle` and the display list.

use atomik_library::{
    AudioFormat, AudioInfo, FileKind, FileRow, ItemInfo, LibrarySection, device_uri,
};
use atomik_ui::kurbo::{Point, Rect, Size, Vec2};
use atomik_ui::{
    BrowseAction, DetailData, DisplayList, FileBrowserView, Key, Modifiers, PlacesData,
    PointerButton, Theme, TreeChild, UiAction, UiEvent, action::Place,
};
use std::path::{Path, PathBuf};

// Geometry of a 300 x 600 panel at the origin with tree_fraction 0.4 (see layout.rs):
// header 0..34, tree 34..260.4, splitter 260.4..266.4, path 266.4..288.4,
// column header 288.4..308.4, list rows from 308.4 (22 px each); tree rows 20 px each.
const LIST_Y: f64 = 308.4;
const TREE_Y: f64 = 34.0;

fn row_pt(i: usize) -> Point {
    Point::new(80.0, LIST_Y + 22.0 * i as f64 + 11.0)
}

/// Rows of the library block (heading and five sections) above the Favourites entry.
const LIBRARY_ROWS: usize = 6;

/// The point of tree item `i` counted from Favourites, the first entry below the library block.
fn tree_pt(i: usize, x: f64) -> Point {
    lib_pt(LIBRARY_ROWS + i, x)
}

/// The point of tree item `i` counted from the library heading (0), which sits below the All
/// Locations entry at the top of the tree.
fn lib_pt(i: usize, x: f64) -> Point {
    Point::new(x, TREE_Y + 20.0 * (i + 1) as f64 + 10.0)
}

fn info() -> AudioInfo {
    AudioInfo {
        sample_rate: 44100,
        channels: 2,
        frames: Some(44100 * 3),
    }
}

fn audio(name: &str) -> FileRow {
    FileRow {
        path: PathBuf::from(format!("/lib/{name}")),
        name: name.to_string(),
        kind: FileKind::Audio(AudioFormat::Wav),
        size: 2048,
        info: Some(info()),
        item: None,
        favorite: false,
        tags: Vec::new(),
        author: String::new(),
        categories: Vec::new(),
    }
}

fn folder(name: &str) -> FileRow {
    FileRow {
        path: PathBuf::from(format!("/lib/{name}")),
        name: name.to_string(),
        kind: FileKind::Folder,
        size: 0,
        info: None,
        item: None,
        favorite: false,
        tags: Vec::new(),
        author: String::new(),
        categories: Vec::new(),
    }
}

fn p(name: &str) -> PathBuf {
    PathBuf::from(format!("/lib/{name}"))
}

/// Sorted order: 0 drums, 1 hat, 2 kick 1, 3 kick 2, 4 kick 10, 5 snare.
fn sample_rows() -> Vec<FileRow> {
    vec![
        audio("snare.wav"),
        audio("kick 10.wav"),
        folder("drums"),
        audio("kick 2.wav"),
        audio("hat.wav"),
        audio("kick 1.wav"),
    ]
}

fn view() -> FileBrowserView {
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    v.set_tree_fraction(0.4);
    v.set_focused(true);
    v.set_location(Place::Folder(PathBuf::from("/lib")));
    v.set_rows(sample_rows());
    v
}

fn places() -> PlacesData {
    PlacesData {
        favorites: 3,
        tags: vec![("808".into(), 4), ("snare".into(), 2)],
        lists: Vec::new(),
        factory: Vec::new(),
        bookmarks: vec![PathBuf::from("/music/drums")],
        roots: vec![PathBuf::from("/"), PathBuf::from("/home/me")],
    }
}

fn down_with(pos: Point, modifiers: Modifiers, clicks: u8) -> UiEvent {
    UiEvent::PointerDown {
        pos,
        button: PointerButton::Primary,
        modifiers,
        clicks,
    }
}

fn down(pos: Point) -> UiEvent {
    down_with(pos, Modifiers::NONE, 1)
}

fn up(pos: Point) -> UiEvent {
    UiEvent::PointerUp {
        pos,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    }
}

fn mv(pos: Point) -> UiEvent {
    UiEvent::PointerMove {
        pos,
        modifiers: Modifiers::NONE,
    }
}

fn right(pos: Point) -> UiEvent {
    UiEvent::PointerDown {
        pos,
        button: PointerButton::Secondary,
        modifiers: Modifiers::NONE,
        clicks: 1,
    }
}

fn key_with(key: Key, modifiers: Modifiers) -> UiEvent {
    UiEvent::Key {
        key,
        modifiers,
        pressed: true,
    }
}

fn key(k: Key) -> UiEvent {
    key_with(k, Modifiers::NONE)
}

fn ch(c: char) -> UiEvent {
    key(Key::Char(c))
}

fn wheel(pos: Point, dy: f64) -> UiEvent {
    UiEvent::Wheel {
        delta: Vec2::new(0.0, dy),
        pos,
        modifiers: Modifiers::NONE,
    }
}

fn browse(actions: Vec<UiAction>) -> Vec<BrowseAction> {
    actions
        .into_iter()
        .map(|a| match a {
            UiAction::Browse(b) => b,
            other => panic!("unexpected action {other:?}"),
        })
        .collect()
}

fn run(v: &mut FileBrowserView, events: &[UiEvent]) -> Vec<BrowseAction> {
    let mut all = Vec::new();
    for e in events {
        all.extend(browse(v.handle(e)));
    }
    all
}

fn typed(v: &mut FileBrowserView, text: &str) {
    for c in text.chars() {
        run(v, &[if c == ' ' { key(Key::Space) } else { ch(c) }]);
    }
}

fn paint(v: &mut FileBrowserView) -> DisplayList {
    let mut dl = DisplayList::new();
    v.paint(&mut dl);
    dl
}

/// Clears the initial RequestInfo traffic.
fn settled(mut v: FileBrowserView) -> FileBrowserView {
    v.handle(&UiEvent::Resize(Size::new(300.0, 600.0)));
    v
}

// ----- list, selection, preview -----------------------------------------------------------

#[test]
fn click_on_an_audio_row_selects_and_previews_on_press() {
    let mut v = settled(view());
    assert_eq!(
        run(&mut v, &[down(row_pt(1))]),
        vec![BrowseAction::Preview(p("hat.wav"))]
    );
    // Folders do not preview.
    assert!(run(&mut v, &[up(row_pt(1)), down(row_pt(0)), up(row_pt(0))]).is_empty());
}

#[test]
fn rows_are_naturally_sorted_with_folders_first() {
    let mut v = settled(view());
    let order: Vec<BrowseAction> = (2..5)
        .flat_map(|i| run(&mut v, &[down(row_pt(i)), up(row_pt(i))]))
        .collect();
    assert_eq!(
        order,
        vec![
            BrowseAction::Preview(p("kick 1.wav")),
            BrowseAction::Preview(p("kick 2.wav")),
            BrowseAction::Preview(p("kick 10.wav")),
        ]
    );
}

#[test]
fn double_click_on_a_folder_shows_it() {
    let mut v = settled(view());
    let acts = run(
        &mut v,
        &[
            down(row_pt(0)),
            up(row_pt(0)),
            down_with(row_pt(0), Modifiers::NONE, 2),
        ],
    );
    assert_eq!(acts, vec![BrowseAction::Show(Place::Folder(p("drums")))]);
}

#[test]
fn auto_preview_off_selects_without_sound_but_space_still_plays() {
    let mut v = settled(view());
    v.set_auto_preview(false);
    assert!(run(&mut v, &[down(row_pt(1)), up(row_pt(1))]).is_empty());
    assert_eq!(
        run(&mut v, &[key(Key::Space)]),
        vec![BrowseAction::Preview(p("hat.wav"))]
    );
    assert!(run(&mut v, &[key(Key::Down)]).is_empty());
}

#[test]
fn ctrl_click_toggles_and_shift_click_selects_a_range() {
    let mut v = settled(view());
    run(&mut v, &[down(row_pt(1)), up(row_pt(1))]);
    let acts = run(
        &mut v,
        &[down_with(row_pt(3), Modifiers::CTRL, 1), up(row_pt(3))],
    );
    assert!(acts.is_empty(), "no preview while multi-selecting");
    assert_eq!(
        run(&mut v, &[ch('f')]),
        vec![BrowseAction::ToggleFavorite(vec![
            p("hat.wav"),
            p("kick 2.wav")
        ])]
    );
    run(
        &mut v,
        &[down_with(row_pt(5), Modifiers::SHIFT, 1), up(row_pt(5))],
    );
    assert_eq!(
        run(&mut v, &[ch('F')]),
        vec![BrowseAction::ToggleFavorite(vec![
            p("kick 2.wav"),
            p("kick 10.wav"),
            p("snare.wav")
        ])]
    );
    // Ctrl-click again removes a row.
    run(
        &mut v,
        &[down_with(row_pt(4), Modifiers::CTRL, 1), up(row_pt(4))],
    );
    assert_eq!(
        run(&mut v, &[ch('f')]),
        vec![BrowseAction::ToggleFavorite(vec![
            p("kick 2.wav"),
            p("snare.wav")
        ])]
    );
}

#[test]
fn star_click_toggles_favourite_without_selecting() {
    let mut v = settled(view());
    let star = Point::new(11.0, row_pt(2).y);
    assert_eq!(
        run(&mut v, &[down(star), up(star)]),
        vec![BrowseAction::ToggleFavorite(vec![p("kick 1.wav")])]
    );
}

#[test]
fn header_click_sorts_and_toggles_descending() {
    let mut v = settled(view());
    let name = Point::new(60.0, 298.0);
    run(&mut v, &[down(name), up(name)]);
    // Descending: folders first, then snare, kick 10, kick 2, kick 1, hat.
    assert_eq!(
        run(&mut v, &[down(row_pt(1)), up(row_pt(1))]),
        vec![BrowseAction::Preview(p("snare.wav"))]
    );
    run(&mut v, &[down(name), up(name)]);
    assert_eq!(
        run(&mut v, &[down(row_pt(1)), up(row_pt(1))]),
        vec![BrowseAction::Preview(p("hat.wav"))]
    );
}

#[test]
fn clicking_the_duration_header_sorts_by_duration() {
    let mut rows = sample_rows();
    for r in &mut rows {
        if r.name == "hat.wav" {
            r.info = Some(AudioInfo {
                frames: Some(44100 * 10),
                ..info()
            });
        }
    }
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    v.set_tree_fraction(0.4);
    v.set_focused(true);
    v.set_rows(rows);
    let dur = Point::new(300.0 - 5.0 - 7.0 - 4.0 - 20.0, 298.0);
    run(&mut v, &[down(dur), up(dur)]);
    // Ascending: the 10 s hat is last.
    assert_eq!(
        run(&mut v, &[down(row_pt(5)), up(row_pt(5))]),
        vec![BrowseAction::Preview(p("hat.wav"))]
    );
}

// ----- keyboard -------------------------------------------------------------------------------

#[test]
fn up_down_move_the_selection_and_auto_preview() {
    let mut v = settled(view());
    assert_eq!(
        run(&mut v, &[key(Key::Down)]),
        vec![],
        "first Down lands on a folder (row 0)"
    );
    assert_eq!(
        run(&mut v, &[key(Key::Down)]),
        vec![BrowseAction::Preview(p("hat.wav"))]
    );
    assert_eq!(
        run(&mut v, &[key(Key::Down), key(Key::Up)]),
        vec![
            BrowseAction::Preview(p("kick 1.wav")),
            BrowseAction::Preview(p("hat.wav"))
        ]
    );
    // Clamped at the ends.
    run(&mut v, &[key(Key::End)]);
    assert!(
        run(&mut v, &[key(Key::Down)])
            .iter()
            .all(|a| matches!(a, BrowseAction::Preview(path) if *path == p("snare.wav")))
    );
}

#[test]
fn space_toggles_preview_of_the_selected_file() {
    let mut v = settled(view());
    run(&mut v, &[down(row_pt(1)), up(row_pt(1))]);
    assert_eq!(
        run(&mut v, &[key(Key::Space)]),
        vec![BrowseAction::Preview(p("hat.wav"))]
    );
    v.set_preview(Some(p("hat.wav")), 0.2);
    assert_eq!(
        run(&mut v, &[key(Key::Space)]),
        vec![BrowseAction::StopPreview]
    );
    v.set_preview(Some(p("snare.wav")), 0.2);
    assert_eq!(
        run(&mut v, &[key(Key::Space)]),
        vec![BrowseAction::Preview(p("hat.wav"))]
    );
}

#[test]
fn space_previews_a_clip_row_and_stops_it_but_selecting_it_stays_silent() {
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    v.set_tree_fraction(0.4);
    v.set_focused(true);
    v.set_location(Place::Folder(PathBuf::from("/lib")));
    let mut clip = audio("riff.atomikclip");
    clip.kind = FileKind::Clip;
    clip.info = None;
    v.set_rows(vec![clip]);
    let mut v = settled(v);
    // A click selects the clip without playing it (a library clip plays through the track).
    assert!(run(&mut v, &[down(row_pt(0)), up(row_pt(0))]).is_empty());
    assert_eq!(
        run(&mut v, &[key(Key::Space)]),
        vec![BrowseAction::Preview(p("riff.atomikclip"))]
    );
    v.set_preview(Some(p("riff.atomikclip")), 0.4);
    assert_eq!(
        run(&mut v, &[key(Key::Space)]),
        vec![BrowseAction::StopPreview]
    );
    // Enter still loads it.
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::Load(p("riff.atomikclip"))]
    );
}

#[test]
fn space_previews_a_patch_or_container_row_and_stops_it_but_selecting_it_stays_silent() {
    for (name, kind) in [
        ("lead.atomikpatch", FileKind::Patch),
        ("chain.atomikcontainer", FileKind::Container),
    ] {
        let mut v = FileBrowserView::new(Theme::default());
        v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
        v.set_tree_fraction(0.4);
        v.set_focused(true);
        v.set_location(Place::Folder(PathBuf::from("/lib")));
        let mut item = audio(name);
        item.kind = kind;
        item.info = None;
        v.set_rows(vec![item]);
        let mut v = settled(v);
        assert!(run(&mut v, &[down(row_pt(0)), up(row_pt(0))]).is_empty());
        assert_eq!(
            run(&mut v, &[key(Key::Space)]),
            vec![BrowseAction::Preview(p(name))]
        );
        v.set_preview(Some(p(name)), 0.4);
        assert_eq!(
            run(&mut v, &[key(Key::Space)]),
            vec![BrowseAction::StopPreview]
        );
        assert_eq!(
            run(&mut v, &[key(Key::Enter)]),
            vec![BrowseAction::Load(p(name))]
        );
    }
}

#[test]
fn escape_stops_the_preview_and_enter_acts_on_the_cursor() {
    let mut v = settled(view());
    assert_eq!(
        run(&mut v, &[key(Key::Escape)]),
        vec![BrowseAction::StopPreview]
    );
    run(&mut v, &[down(row_pt(0)), up(row_pt(0))]);
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::Show(Place::Folder(p("drums")))]
    );
    run(&mut v, &[down(row_pt(1)), up(row_pt(1))]);
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::Preview(p("hat.wav"))]
    );
}

#[test]
fn select_path_selects_the_row_alone_and_scrolls_it_into_view() {
    let mut v = settled(view());
    run(&mut v, &[down(row_pt(0)), up(row_pt(0))]);
    assert!(v.select_path(&p("snare.wav")));
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::Preview(p("snare.wav"))],
        "the cursor moved to the row"
    );
    assert!(!v.select_path(&p("nope.wav")), "no such row");
    // A long list: the selected row far down is scrolled to.
    let rows: Vec<FileRow> = (0..200).map(|i| audio(&format!("s{i:03}.wav"))).collect();
    v.set_rows(rows);
    assert!(!paint(&mut v).texts().contains(&"s199.wav"));
    assert!(v.select_path(&p("s199.wav")));
    assert!(paint(&mut v).texts().contains(&"s199.wav"));
    assert!(v.select_path(&p("s000.wav")));
    assert!(paint(&mut v).texts().contains(&"s000.wav"));
    assert!(v.needs_repaint() || !paint(&mut v).texts().is_empty());
}

#[test]
fn backspace_and_alt_up_go_to_the_parent() {
    let mut v = settled(view());
    assert_eq!(
        run(&mut v, &[key(Key::Backspace)]),
        vec![BrowseAction::Parent]
    );
    assert_eq!(
        run(
            &mut v,
            &[key_with(
                Key::Up,
                Modifiers {
                    alt: true,
                    ..Modifiers::NONE
                }
            )]
        ),
        vec![BrowseAction::Parent]
    );
}

#[test]
fn keys_are_ignored_without_focus() {
    let mut v = settled(view());
    v.set_focused(false);
    assert!(run(&mut v, &[key(Key::Backspace), key(Key::Space), ch('f')]).is_empty());
}

#[test]
fn path_bar_segments_navigate() {
    let mut v = settled(view());
    v.set_location(Place::Folder(PathBuf::from("/music/drums/kicks")));
    let mut dl = paint(&mut v);
    assert!(dl.texts().contains(&"kicks"));
    // Segments: "/", "music", "drums", "kicks"; "music" starts after the two buttons (40), the
    // padding (8), "/" (14 wide) and a separator.
    let y = 277.0;
    let acts = run(
        &mut v,
        &[
            down(Point::new(40.0 + 8.0 + 12.0 + 12.0 + 6.0, y)),
            up(Point::new(50.0, y)),
        ],
    );
    assert_eq!(
        acts,
        vec![BrowseAction::Show(Place::Folder(PathBuf::from("/music")))]
    );
    dl = paint(&mut v);
    assert!(!dl.texts().is_empty());
}

// ----- scrolling --------------------------------------------------------------------------------

fn many(n: usize) -> Vec<FileRow> {
    (0..n).map(|i| audio(&format!("s{i:06}.wav"))).collect()
}

#[test]
fn wheel_scrolls_three_rows_per_notch_and_clamps() {
    let mut v = view();
    v.set_rows(many(100));
    v.handle(&UiEvent::Resize(Size::new(300.0, 600.0)));
    run(&mut v, &[wheel(row_pt(2), -1.0)]);
    assert_eq!(
        run(&mut v, &[down(row_pt(0)), up(row_pt(0))]),
        vec![BrowseAction::Preview(p("s000003.wav"))]
    );
    run(&mut v, &[wheel(row_pt(2), 50.0)]);
    assert_eq!(
        run(&mut v, &[down(row_pt(0)), up(row_pt(0))]),
        vec![BrowseAction::Preview(p("s000000.wav"))]
    );
    run(&mut v, &[wheel(row_pt(2), -500.0)]);
    // The row at the foot of the list: the info pane of the selected file takes the last 74 px.
    let foot = Point::new(80.0, 600.0 - 74.0 - 1.0);
    let last = run(&mut v, &[down(foot), up(foot)]);
    assert_eq!(last, vec![BrowseAction::Preview(p("s000099.wav"))]);
}

#[test]
fn scroll_bar_thumb_drags_the_list() {
    let mut v = view();
    v.set_rows(many(1000));
    let thumb = Point::new(300.0 - 5.0 - 3.0, LIST_Y + 4.0);
    assert!(run(&mut v, &[down(thumb)]).is_empty());
    assert!(v.is_dragging());
    run(&mut v, &[mv(Point::new(thumb.x, thumb.y + 100.0))]);
    run(&mut v, &[up(Point::new(thumb.x, thumb.y + 100.0))]);
    assert!(!v.is_dragging());
    let acts = run(&mut v, &[down(row_pt(0)), up(row_pt(0))]);
    let BrowseAction::Preview(path) = &acts[0] else {
        panic!("{acts:?}")
    };
    let n: usize = path.to_string_lossy()[6..12].parse().unwrap();
    assert!(n > 100, "dragged well past the top: {n}");
}

#[test]
fn keyboard_navigation_scrolls_the_cursor_into_view() {
    let mut v = view();
    v.set_rows(many(1000));
    run(&mut v, &[key(Key::End)]);
    let dl = paint(&mut v);
    assert!(dl.texts().contains(&"s000999.wav"));
    run(&mut v, &[key(Key::Home)]);
    let dl = paint(&mut v);
    assert!(dl.texts().contains(&"s000000.wav"));
}

// ----- painting --------------------------------------------------------------------------------

#[test]
fn paint_op_count_is_independent_of_the_row_count() {
    let mut small = view();
    small.set_rows(many(50));
    let mut big = view();
    big.set_rows(many(100_000));
    let (a, b) = (paint(&mut small).ops().len(), paint(&mut big).ops().len());
    assert!(b < 1500, "bounded paint: {b} ops");
    assert!(a.abs_diff(b) < 150, "{a} vs {b}");
    run(&mut big, &[key(Key::End)]);
    assert!(paint(&mut big).ops().len() < 1500);
}

#[test]
fn needs_repaint_follows_changes() {
    let mut v = view();
    paint(&mut v);
    assert!(!v.needs_repaint());
    v.set_preview(Some(p("hat.wav")), 0.5);
    assert!(v.needs_repaint());
    paint(&mut v);
    v.set_preview(Some(p("hat.wav")), 0.5);
    assert!(!v.needs_repaint());
    v.handle(&mv(row_pt(1)));
    assert!(v.needs_repaint());
    paint(&mut v);
    v.handle(&mv(Point::new(row_pt(1).x + 1.0, row_pt(1).y)));
    assert!(!v.needs_repaint(), "same row: nothing changed");
}

#[test]
fn rows_show_duration_tags_and_playing_progress() {
    let mut v = view();
    let mut rows = sample_rows();
    rows[0].tags = vec!["808".into(), "punchy".into()];
    rows[3].info = None;
    v.set_rows(rows);
    v.set_preview(Some(p("hat.wav")), 0.5);
    let dl = paint(&mut v);
    let t = dl.texts();
    assert!(t.contains(&"3.0s"));
    assert!(t.contains(&"\u{2014}"), "unknown duration");
    assert!(t.contains(&"hat.wav"));
}

#[test]
fn wide_panels_show_rate_and_size_columns() {
    let mut v = view();
    v.set_bounds(Rect::new(0.0, 0.0, 500.0, 600.0));
    let t: Vec<String> = paint(&mut v)
        .texts()
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(t.iter().any(|s| s == "Rate") && t.iter().any(|s| s == "Size"));
    assert!(t.iter().any(|s| s == "44.1k"));
    assert!(t.iter().any(|s| s == "2 KB"));
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    let t: Vec<String> = paint(&mut v)
        .texts()
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(!t.iter().any(|s| s == "Rate" || s == "Size"));
}

#[test]
fn patching_fills_in_info_and_marks() {
    let mut v = view();
    let mut rows = sample_rows();
    for r in &mut rows {
        r.info = None;
    }
    v.set_rows(rows);
    assert!(!paint(&mut v).texts().contains(&"3.0s"));
    v.patch_info(&[(p("hat.wav"), info())]);
    assert!(paint(&mut v).texts().contains(&"3.0s"));
    v.patch_marks(&[(p("hat.wav"), true, vec!["808".into()])]);
    let t: Vec<String> = paint(&mut v)
        .texts()
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(t.iter().any(|s| s == "808"), "chip: {t:?}");
}

#[test]
fn append_rows_keeps_selection_and_scroll() {
    let mut v = settled(view());
    run(&mut v, &[down(row_pt(1)), up(row_pt(1))]);
    v.append_rows(vec![audio("aaa.wav")]);
    // "aaa.wav" sorts before "hat.wav": the selected row moved down by one.
    assert_eq!(
        run(&mut v, &[ch('f')]),
        vec![BrowseAction::ToggleFavorite(vec![p("hat.wav")])]
    );
}

// ----- search ----------------------------------------------------------------------------------

#[test]
fn search_filters_per_keystroke_and_owns_the_keyboard() {
    let mut v = settled(view());
    assert!(!v.is_text_owner());
    run(
        &mut v,
        &[down(Point::new(60.0, 17.0)), up(Point::new(60.0, 17.0))],
    );
    assert!(v.is_text_owner());
    typed(&mut v, "kick");
    // Letters typed in the field are not shortcuts (f would favourite).
    typed(&mut v, " 1");
    assert!(paint(&mut v).texts().contains(&"kick 1.wav"));
    assert!(!paint(&mut v).texts().contains(&"snare.wav"));
    run(&mut v, &[key(Key::Backspace), key(Key::Backspace)]);
    run(&mut v, &[key(Key::Enter)]);
    assert!(!v.is_text_owner());
    // Three kicks remain, first row is kick 1.
    assert_eq!(
        run(&mut v, &[down(row_pt(0)), up(row_pt(0))]),
        vec![BrowseAction::Preview(p("kick 1.wav"))]
    );
    assert!(paint(&mut v).texts().contains(&"kick 10.wav"));
    assert!(!paint(&mut v).texts().contains(&"hat.wav"));
}

#[test]
fn search_understands_tags_and_favourites() {
    let mut rows = sample_rows();
    rows[0].tags = vec!["808".into()];
    rows[4].favorite = true;
    let mut v = settled(view());
    v.set_rows(rows);
    v.focus_search();
    typed(&mut v, "#808");
    let t = paint(&mut v);
    assert!(t.texts().contains(&"snare.wav") && !t.texts().contains(&"hat.wav"));
    run(&mut v, &[key(Key::Char('a'))]);
    run(&mut v, &[key_with(Key::Char('a'), Modifiers::CTRL)]);
    typed(&mut v, "fav");
    let t = paint(&mut v);
    assert!(t.texts().contains(&"kick 10.wav") || t.texts().contains(&"hat.wav"));
    assert!(!t.texts().contains(&"snare.wav"));
}

#[test]
fn a_key_search_filters_by_the_tags_of_the_song_key() {
    let mut rows = sample_rows();
    rows[0].tags = vec!["loop".into(), "A minor".into()];
    rows[1].tags = vec!["loop".into(), "D dorian".into()];
    let mut v = settled(view());
    v.set_rows(rows);
    v.focus_search();
    typed(&mut v, "key:song");
    let t = paint(&mut v);
    assert!(
        t.texts().contains(&"hat.wav") && t.texts().contains(&"snare.wav"),
        "a song without a key filters nothing: {:?}",
        t.texts()
    );
    // The song gets a key: only the loops tagged with it stay.
    v.set_song_key(vec!["A minor".into()]);
    assert_eq!(v.song_key_tags(), ["A minor"]);
    let t = paint(&mut v);
    let names: Vec<&str> = t
        .texts()
        .into_iter()
        .filter(|s| s.ends_with(".wav"))
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    // The key moves on: the list follows without typing again.
    v.set_song_key(vec!["D dorian".into()]);
    let t = paint(&mut v);
    let now: Vec<&str> = t
        .texts()
        .into_iter()
        .filter(|s| s.ends_with(".wav"))
        .collect();
    assert_eq!(now.len(), 1);
    assert_ne!(now, names);
    // A plain key word matches a part of the tag.
    v.set_song_key(Vec::new());
    run(&mut v, &[key_with(Key::Char('a'), Modifiers::CTRL)]);
    typed(&mut v, "key:minor");
    let t = paint(&mut v);
    let minor: Vec<&str> = t
        .texts()
        .into_iter()
        .filter(|s| s.ends_with(".wav"))
        .collect();
    assert_eq!(minor.len(), 1, "{minor:?}");
}

#[test]
fn ctrl_backspace_deletes_a_word_and_ctrl_a_replaces() {
    let mut v = settled(view());
    v.focus_search();
    typed(&mut v, "snare kick");
    run(&mut v, &[key_with(Key::Backspace, Modifiers::CTRL)]);
    let t = paint(&mut v);
    assert!(t.texts().contains(&"snare "), "{:?}", t.texts());
    run(&mut v, &[key_with(Key::Char('a'), Modifiers::CTRL)]);
    typed(&mut v, "hat");
    let t = paint(&mut v);
    assert!(t.texts().contains(&"hat"));
}

#[test]
fn escape_clears_and_unfocuses_the_search_before_stopping_the_preview() {
    let mut v = settled(view());
    v.focus_search();
    typed(&mut v, "kick");
    assert!(run(&mut v, &[key(Key::Escape)]).is_empty());
    assert!(!v.is_text_owner());
    assert!(paint(&mut v).texts().contains(&"hat.wav"), "query cleared");
    assert_eq!(
        run(&mut v, &[key(Key::Escape)]),
        vec![BrowseAction::StopPreview]
    );
}

#[test]
fn down_in_the_search_moves_to_the_list() {
    let mut v = settled(view());
    v.focus_search();
    typed(&mut v, "kick");
    assert_eq!(
        run(&mut v, &[key(Key::Down)]),
        vec![BrowseAction::Preview(p("kick 1.wav"))]
    );
    assert!(!v.is_text_owner());
}

#[test]
fn toolbar_toggles_emit_and_report_state() {
    let mut v = settled(view());
    assert!(!v.recursive() && v.auto_preview());
    // recursive: x 125..159 at width 300 (content 295 - 8 - 24 - 4 - 34), y 6..28.
    let rec = Point::new(240.0, 17.0);
    assert_eq!(
        run(&mut v, &[down(rec), up(rec)]),
        vec![BrowseAction::SetRecursive(true)]
    );
    assert!(v.recursive());
    let auto = Point::new(275.0, 17.0);
    assert_eq!(
        run(&mut v, &[down(auto), up(auto)]),
        vec![BrowseAction::SetAutoPreview(false)]
    );
    assert!(!v.auto_preview());
}

// ----- preview level -----------------------------------------------------------------------------

// The level control sits left of the toggles at width 300: x 167..221, y 6..28.
const LEVEL_X0: f64 = 167.0;
const LEVEL_X1: f64 = 221.0;

fn level_pt(fraction: f64) -> Point {
    Point::new(LEVEL_X0 + (LEVEL_X1 - LEVEL_X0) * fraction, 17.0)
}

#[test]
fn the_preview_level_starts_at_0_db_and_a_press_sets_it() {
    let mut v = settled(view());
    assert_eq!(v.preview_db(), 0.0);
    // The far left is the quietest level, the far right the loudest.
    assert_eq!(
        run(&mut v, &[down(level_pt(0.0)), up(level_pt(0.0))]),
        vec![BrowseAction::SetPreviewLevel(-60.0)]
    );
    assert_eq!(v.preview_db(), -60.0);
    assert_eq!(
        run(&mut v, &[down(level_pt(0.999)), up(level_pt(0.999))]),
        vec![BrowseAction::SetPreviewLevel(6.0)]
    );
    assert_eq!(v.preview_db(), 6.0);
}

#[test]
fn dragging_the_preview_level_follows_the_pointer_and_reports_each_change_once() {
    let mut v = settled(view());
    let mid = level_pt(0.5);
    let got = run(&mut v, &[down(mid), mv(level_pt(0.25)), mv(level_pt(0.25))]);
    assert_eq!(got.len(), 2, "{got:?}");
    // The press at the middle is -27 dB; a quarter of the way is -43.5, rounded to -44.
    assert_eq!(got[0], BrowseAction::SetPreviewLevel(-27.0));
    assert_eq!(got[1], BrowseAction::SetPreviewLevel(-44.0));
    // Past the ends the level stops at the ends.
    run(&mut v, &[mv(Point::new(LEVEL_X0 - 40.0, 17.0))]);
    assert_eq!(v.preview_db(), -60.0);
    run(&mut v, &[mv(Point::new(LEVEL_X1 + 5.0, 90.0))]);
    assert_eq!(v.preview_db(), 6.0);
    run(&mut v, &[up(Point::new(LEVEL_X1, 17.0))]);
    assert!(!v.is_dragging());
    // The drag never touched the other toggles.
    assert!(!v.recursive() && v.auto_preview());
}

#[test]
fn a_double_click_on_the_preview_level_puts_it_back_to_0_db() {
    let mut v = settled(view());
    v.set_preview_db(-20.0);
    let at = level_pt(0.2);
    let got = run(&mut v, &[down_with(at, Modifiers::NONE, 2), up(at)]);
    assert_eq!(got, vec![BrowseAction::SetPreviewLevel(0.0)]);
    assert_eq!(v.preview_db(), 0.0);
    // Already at 0 dB: nothing to report.
    assert!(run(&mut v, &[down_with(at, Modifiers::NONE, 2), up(at)]).is_empty());
}

#[test]
fn the_saved_preview_level_is_clamped_and_whole() {
    let mut v = view();
    v.set_preview_db(-100.0);
    assert_eq!(v.preview_db(), -60.0);
    v.set_preview_db(40.0);
    assert_eq!(v.preview_db(), 6.0);
    v.set_preview_db(-3.4);
    assert_eq!(v.preview_db(), -3.0);
    v.set_preview_db(f32::NAN);
    assert_eq!(v.preview_db(), 0.0);
}

#[test]
fn the_preview_level_shows_its_value_and_has_a_tooltip() {
    let mut v = settled(view());
    let texts = |v: &mut FileBrowserView| {
        let mut dl = DisplayList::new();
        v.paint(&mut dl);
        dl.texts()
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    assert!(texts(&mut v).iter().any(|t| t == "0 dB"));
    v.set_preview_db(-12.0);
    assert!(texts(&mut v).iter().any(|t| t == "-12 dB"));
    v.set_preview_db(3.0);
    assert!(texts(&mut v).iter().any(|t| t == "+3 dB"));
    let help = v.help_at(level_pt(0.5)).unwrap();
    assert!(help.text.contains("Preview level"), "{}", help.text);
}

#[test]
fn a_narrow_panel_leaves_the_search_field_its_room_and_drops_the_level_control() {
    let mut v = settled(view());
    v.set_width(200.0);
    v.set_bounds(Rect::new(0.0, 0.0, 200.0, 600.0));
    // At 200 px the field would shrink below a usable width: the control gives way, so a
    // press where it would be lands in the search field.
    let at = Point::new(100.0, 17.0);
    let got = run(&mut v, &[down(at), up(at)]);
    assert!(got.is_empty(), "{got:?}");
    assert_eq!(v.preview_db(), 0.0);
}

// ----- resize and splitter ----------------------------------------------------------------------

#[test]
fn dragging_the_right_edge_resizes_and_reports_on_release() {
    let mut v = settled(view());
    let edge = Point::new(298.0, 200.0);
    assert!(run(&mut v, &[down(edge)]).is_empty());
    assert!(v.is_dragging());
    assert!(run(&mut v, &[mv(Point::new(400.0, 210.0))]).is_empty());
    assert!((v.width() - 400.0).abs() < 1e-9);
    assert_eq!(
        run(&mut v, &[up(Point::new(400.0, 210.0))]),
        vec![BrowseAction::LayoutChanged]
    );
    assert!(!v.is_dragging());
    run(
        &mut v,
        &[down(Point::new(398.0, 200.0)), mv(Point::new(50.0, 200.0))],
    );
    assert!((v.width() - FileBrowserView::MIN_WIDTH).abs() < 1e-9);
    run(&mut v, &[up(Point::new(50.0, 200.0))]);
}

#[test]
fn set_width_clamps_to_the_minimum() {
    let mut v = view();
    v.set_width(50.0);
    assert!((v.width() - FileBrowserView::MIN_WIDTH).abs() < 1e-9);
    v.set_width(333.0);
    assert!((v.width() - 333.0).abs() < 1e-9);
}

#[test]
fn dragging_the_splitter_changes_the_tree_fraction() {
    let mut v = settled(view());
    let split = Point::new(100.0, 263.0);
    run(&mut v, &[down(split)]);
    assert!(v.is_dragging());
    run(&mut v, &[mv(Point::new(100.0, 34.0 + 566.0 * 0.7 + 3.0))]);
    assert!(
        (v.tree_fraction() - 0.7).abs() < 0.01,
        "{}",
        v.tree_fraction()
    );
    assert_eq!(
        run(&mut v, &[up(Point::new(100.0, 400.0))]),
        vec![BrowseAction::LayoutChanged]
    );
    v.set_tree_fraction(5.0);
    assert!((v.tree_fraction() - 0.9).abs() < 1e-9);
}

// ----- tree ----------------------------------------------------------------------------------------

fn tree_view() -> FileBrowserView {
    let mut v = settled(view());
    v.set_places(places());
    v
}

// Items (counted by `tree_pt` from Favourites): 0 Favourites, 1 Tags, 2 808, 3 snare,
// 4 BOOKMARKS, 5 drums, 6 LOCATIONS, 7 "/", 8 me. Above them: 0 LIBRARY, 1 Devices, 2 Patches,
// 3 Containers, 4 Clips, 5 Projects (`lib_pt`).

/// A taller panel, so the whole tree is visible.
fn tall_tree_view() -> FileBrowserView {
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 900.0));
    v.set_tree_fraction(0.4);
    v.set_focused(true);
    v.set_location(Place::Folder(PathBuf::from("/lib")));
    v.set_rows(sample_rows());
    v.handle(&UiEvent::Resize(Size::new(300.0, 900.0)));
    v.set_places(places());
    v
}

#[test]
fn tree_entries_show_places() {
    let mut v = tall_tree_view();
    assert_eq!(
        run(&mut v, &[down(tree_pt(0, 60.0)), up(tree_pt(0, 60.0))]),
        vec![BrowseAction::Show(Place::Favorites)]
    );
    assert_eq!(
        run(&mut v, &[down(tree_pt(2, 60.0)), up(tree_pt(2, 60.0))]),
        vec![BrowseAction::Show(Place::Tag("808".into()))]
    );
    assert_eq!(
        run(&mut v, &[down(tree_pt(5, 60.0)), up(tree_pt(5, 60.0))]),
        vec![BrowseAction::Show(Place::Folder(PathBuf::from(
            "/music/drums"
        )))]
    );
    // Headings do nothing.
    assert!(run(&mut v, &[down(tree_pt(4, 60.0)), up(tree_pt(4, 60.0))]).is_empty());
    let t = paint(&mut v);
    assert!(t.texts().contains(&"Favourites") && t.texts().contains(&"808"));
}

#[test]
fn tags_entry_collapses_and_expands() {
    let mut v = tree_view();
    run(&mut v, &[down(tree_pt(1, 60.0)), up(tree_pt(1, 60.0))]);
    assert!(!paint(&mut v).texts().contains(&"808"));
    run(&mut v, &[down(tree_pt(1, 15.0)), up(tree_pt(1, 15.0))]);
    assert!(paint(&mut v).texts().contains(&"808"));
}

#[test]
fn expanding_a_folder_requests_its_children_once() {
    let mut v = tall_tree_view();
    let arrow = tree_pt(5, 15.0);
    assert_eq!(
        run(&mut v, &[down(arrow), up(arrow)]),
        vec![BrowseAction::ListChildren(PathBuf::from("/music/drums"))]
    );
    assert!(
        paint(&mut v)
            .texts()
            .iter()
            .any(|t| t.contains("drums ...")),
        "loading"
    );
    // Collapse and expand again before the answer: no second request.
    assert!(run(&mut v, &[down(arrow), up(arrow), down(arrow), up(arrow)]).is_empty());
    v.set_children(
        Path::new("/music/drums"),
        vec![
            TreeChild {
                name: "kicks".into(),
                path: PathBuf::from("/music/drums/kicks"),
            },
            TreeChild {
                name: "snares".into(),
                path: PathBuf::from("/music/drums/snares"),
            },
        ],
    );
    let t = paint(&mut v);
    assert!(t.texts().contains(&"kicks") && t.texts().contains(&"snares"));
    // Clicking the child's label shows it.
    assert_eq!(
        run(&mut v, &[down(tree_pt(6, 80.0)), up(tree_pt(6, 80.0))]),
        vec![BrowseAction::Show(Place::Folder(PathBuf::from(
            "/music/drums/kicks"
        )))]
    );
}

#[test]
fn a_folder_without_children_becomes_a_leaf() {
    let mut v = tall_tree_view();
    let arrow = tree_pt(5, 15.0);
    run(&mut v, &[down(arrow), up(arrow)]);
    v.set_children(Path::new("/music/drums"), Vec::new());
    // The arrow zone no longer expands: it shows the folder.
    assert_eq!(
        run(&mut v, &[down(arrow), up(arrow)]),
        vec![BrowseAction::Show(Place::Folder(PathBuf::from(
            "/music/drums"
        )))]
    );
}

#[test]
fn tree_keyboard_navigates_expands_and_shows() {
    let mut v = tree_view();
    run(&mut v, &[down(tree_pt(0, 60.0)), up(tree_pt(0, 60.0))]);
    assert!(run(&mut v, &[key(Key::Down), key(Key::Down)]).is_empty());
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::Show(Place::Tag("808".into()))]
    );
    // Down skips the heading to the bookmark; Right expands it (children requested).
    run(&mut v, &[key(Key::Down), key(Key::Down)]);
    assert_eq!(
        run(&mut v, &[key(Key::Right)]),
        vec![BrowseAction::ListChildren(PathBuf::from("/music/drums"))]
    );
    v.set_children(
        Path::new("/music/drums"),
        vec![TreeChild {
            name: "kicks".into(),
            path: PathBuf::from("/music/drums/kicks"),
        }],
    );
    // Right on an expanded node enters it; Left goes back to the parent, then collapses.
    run(&mut v, &[key(Key::Right)]);
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::Show(Place::Folder(PathBuf::from(
            "/music/drums/kicks"
        )))]
    );
    run(&mut v, &[key(Key::Left)]);
    assert!(!paint(&mut v).texts().is_empty());
    run(&mut v, &[key(Key::Left)]);
    assert!(!paint(&mut v).texts().contains(&"kicks"));
    // Up from the first entry stays put.
    run(&mut v, &[key(Key::Home)]);
}

// ----- context menus ---------------------------------------------------------------------------

/// The centre of item `k` (rows of 22 px, after the 4 px padding) of a menu opened at `at`.
fn menu_item(at: Point, k: usize) -> Point {
    Point::new(at.x + 20.0, at.y + 4.0 + 22.0 * k as f64 + 11.0)
}

fn menu_view() -> FileBrowserView {
    let mut v = tree_view();
    let mut rows = sample_rows();
    rows[0].tags = vec!["808".into()]; // snare (sorted last)
    v.set_rows(rows);
    v
}

#[test]
fn list_menu_toggles_existing_tags_on_the_selection() {
    let mut v = menu_view();
    // Row 1 (hat) has no tags: choosing "808" adds it.
    let at = row_pt(1);
    assert!(run(&mut v, &[right(at)]).is_empty());
    let texts = paint(&mut v);
    assert!(texts.texts().contains(&"New tag..."));
    assert!(texts.texts().contains(&"Toggle favourite"));
    assert_eq!(
        run(&mut v, &[down(menu_item(at, 0))]),
        vec![BrowseAction::AddTag {
            paths: vec![p("hat.wav")],
            tag: "808".into()
        }]
    );
    // The menu is closed afterwards.
    assert!(!paint(&mut v).texts().contains(&"New tag..."));
}

#[test]
fn tag_item_is_checked_when_all_selected_rows_have_it_and_removes_it() {
    let mut rows = sample_rows();
    for r in &mut rows {
        if r.name.starts_with("kick") {
            r.tags = vec!["808".into()];
        }
    }
    let mut v = tree_view();
    v.set_rows(rows);
    // Select kick 1..kick 2 (rows 2 and 3), right-click inside the selection.
    run(&mut v, &[down(row_pt(2)), up(row_pt(2))]);
    run(
        &mut v,
        &[down_with(row_pt(3), Modifiers::SHIFT, 1), up(row_pt(3))],
    );
    let at = row_pt(3);
    run(&mut v, &[right(at)]);
    assert!(paint(&mut v).texts().contains(&"\u{2713}"));
    assert_eq!(
        run(&mut v, &[down(menu_item(at, 0))]),
        vec![BrowseAction::RemoveTag {
            paths: vec![p("kick 1.wav"), p("kick 2.wav")],
            tag: "808".into()
        }]
    );
    // Adding "snare" (not on any) adds it to both.
    run(&mut v, &[right(at)]);
    assert_eq!(
        run(&mut v, &[down(menu_item(at, 1))]),
        vec![BrowseAction::AddTag {
            paths: vec![p("kick 1.wav"), p("kick 2.wav")],
            tag: "snare".into()
        }]
    );
}

#[test]
fn right_click_selects_an_unselected_row_first() {
    let mut v = menu_view();
    run(&mut v, &[down(row_pt(1)), up(row_pt(1))]);
    let at = row_pt(5);
    run(&mut v, &[right(at)]);
    // Toggle favourite sits after 2 tags, a separator and "New tag...".
    let fav = Point::new(at.x + 20.0, at.y + 4.0 + 44.0 + 8.0 + 22.0 + 11.0);
    // The menu may have been moved up to fit; find it through the painted texts instead.
    let _ = fav;
    let acts = run(
        &mut v,
        &[
            key(Key::Down),
            key(Key::Down),
            key(Key::Down),
            key(Key::Down),
            key(Key::Enter),
        ],
    );
    assert_eq!(
        acts,
        vec![BrowseAction::ToggleFavorite(vec![p("snare.wav")])]
    );
}

#[test]
fn new_tag_entry_commits_with_enter_and_cancels_with_escape() {
    let mut v = menu_view();
    let at = row_pt(1);
    run(&mut v, &[right(at)]);
    // New tag... follows 2 tags and a separator.
    let new_tag = Point::new(at.x + 20.0, at.y + 4.0 + 44.0 + 8.0 + 11.0);
    assert!(run(&mut v, &[down(new_tag)]).is_empty());
    assert!(v.is_text_owner());
    typed(&mut v, "909 hits");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::AddTag {
            paths: vec![p("hat.wav")],
            tag: "909 hits".into()
        }]
    );
    assert!(!v.is_text_owner());
    run(&mut v, &[right(at), down(new_tag)]);
    typed(&mut v, "zzz");
    assert!(run(&mut v, &[key(Key::Escape)]).is_empty());
    assert!(!v.is_text_owner());
    // An empty tag adds nothing.
    run(&mut v, &[right(at), down(new_tag)]);
    assert!(run(&mut v, &[key(Key::Enter)]).is_empty());
}

#[test]
fn folder_rows_offer_bookmarking() {
    let mut v = menu_view();
    let at = row_pt(0);
    run(&mut v, &[right(at)]);
    // Tags are disabled for folders; items: 808, snare, sep, New tag, Toggle, sep, Author,
    // Categories, sep, New list, sep, Show in Folder, sep, Bookmark.
    let bm = Point::new(
        at.x + 20.0,
        at.y + 4.0 + 44.0 + 8.0 + 44.0 + 8.0 + 44.0 + 8.0 + 22.0 + 8.0 + 22.0 + 8.0 + 11.0,
    );
    assert_eq!(
        run(&mut v, &[down(bm)]),
        vec![BrowseAction::AddPlace(p("drums"))]
    );
}

#[test]
fn menu_closes_on_outside_click_and_escape() {
    let mut v = menu_view();
    run(&mut v, &[right(row_pt(1))]);
    assert!(run(&mut v, &[down(Point::new(5.0, 5.0))]).is_empty());
    assert!(!paint(&mut v).texts().contains(&"New tag..."));
    run(&mut v, &[right(row_pt(1))]);
    assert!(run(&mut v, &[key(Key::Escape)]).is_empty());
    assert!(!paint(&mut v).texts().contains(&"New tag..."));
}

#[test]
fn tag_menu_renames_and_deletes() {
    let mut v = tree_view();
    let at = tree_pt(2, 60.0);
    run(&mut v, &[right(at)]);
    assert_eq!(
        run(&mut v, &[down(menu_item(at, 1))]),
        vec![BrowseAction::DeleteTag("808".into())]
    );
    run(&mut v, &[right(at)]);
    assert!(run(&mut v, &[down(menu_item(at, 0))]).is_empty());
    assert!(v.is_text_owner());
    typed(&mut v, "909");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::RenameTag {
            from: "808".into(),
            to: "909".into()
        }]
    );
    // Unchanged name: nothing.
    run(&mut v, &[right(at), down(menu_item(at, 0))]);
    assert!(run(&mut v, &[key(Key::Enter)]).is_empty());
}

#[test]
fn bookmark_menus_in_the_tree() {
    let mut v = tall_tree_view();
    let bookmark = tree_pt(5, 60.0);
    run(&mut v, &[right(bookmark)]);
    assert_eq!(
        run(&mut v, &[down(menu_item(bookmark, 0))]),
        vec![BrowseAction::RemovePlace(PathBuf::from("/music/drums"))]
    );
    let root = tree_pt(8, 60.0);
    run(&mut v, &[right(root)]);
    assert_eq!(
        run(&mut v, &[down(menu_item(root, 0))]),
        vec![BrowseAction::AddPlace(PathBuf::from("/home/me"))]
    );
    // No menu on headings or Favourites.
    run(&mut v, &[right(tree_pt(4, 60.0))]);
    assert!(!paint(&mut v).texts().contains(&"Bookmark"));
}

// ----- drag ---------------------------------------------------------------------------------------------

#[test]
fn moving_past_the_threshold_starts_a_file_drag_once() {
    let mut v = settled(view());
    run(&mut v, &[down(row_pt(1))]);
    assert!(v.is_dragging());
    assert!(run(&mut v, &[mv(Point::new(row_pt(1).x + 3.0, row_pt(1).y))]).is_empty());
    assert!(v.is_dragging());
    assert_eq!(
        run(&mut v, &[mv(Point::new(row_pt(1).x + 12.0, row_pt(1).y))]),
        vec![BrowseAction::DragFiles(vec![p("hat.wav")])]
    );
    assert!(!v.is_dragging());
    assert!(
        run(
            &mut v,
            &[mv(Point::new(200.0, 400.0)), up(Point::new(200.0, 400.0))]
        )
        .is_empty()
    );
}

#[test]
fn dragging_a_selected_row_drags_the_whole_audio_selection() {
    let mut v = settled(view());
    run(&mut v, &[down(row_pt(0)), up(row_pt(0))]);
    run(
        &mut v,
        &[down_with(row_pt(4), Modifiers::SHIFT, 1), up(row_pt(4))],
    );
    run(&mut v, &[down(row_pt(2))]);
    let acts = run(&mut v, &[mv(Point::new(row_pt(2).x, row_pt(2).y + 20.0))]);
    assert_eq!(
        acts,
        vec![BrowseAction::DragFiles(vec![
            p("hat.wav"),
            p("kick 1.wav"),
            p("kick 2.wav"),
            p("kick 10.wav")
        ])],
        "folders are not dragged"
    );
}

#[test]
fn a_plain_click_on_a_multi_selection_collapses_it_on_release() {
    let mut v = settled(view());
    run(&mut v, &[down(row_pt(1)), up(row_pt(1))]);
    run(
        &mut v,
        &[down_with(row_pt(3), Modifiers::SHIFT, 1), up(row_pt(3))],
    );
    assert!(
        run(&mut v, &[down(row_pt(2))]).is_empty(),
        "no preview until release"
    );
    assert_eq!(
        run(&mut v, &[up(row_pt(2))]),
        vec![BrowseAction::Preview(p("kick 1.wav"))]
    );
    assert_eq!(
        run(&mut v, &[ch('f')]),
        vec![BrowseAction::ToggleFavorite(vec![p("kick 1.wav")])]
    );
}

#[test]
fn clicking_a_folder_or_the_header_does_not_hold_the_pointer() {
    let mut v = settled(view());
    run(&mut v, &[down(row_pt(0))]);
    assert!(!v.is_dragging());
    run(&mut v, &[down(Point::new(60.0, 298.0))]);
    assert!(!v.is_dragging());
}

// ----- info requests ----------------------------------------------------------------------------

fn bare(n: usize) -> Vec<FileRow> {
    (0..n)
        .map(|i| {
            let mut r = audio(&format!("s{i:06}.wav"));
            r.info = None;
            r
        })
        .collect()
}

#[test]
fn visible_rows_without_info_are_requested_once() {
    let mut v = view();
    v.set_rows(bare(100));
    let acts = run(&mut v, &[mv(Point::new(1.0, 1.0))]);
    let [BrowseAction::RequestInfo(paths)] = &acts[..] else {
        panic!("{acts:?}")
    };
    // 292 px of list: 14 rows (13.27 rows, the last one partial).
    assert_eq!(paths.len(), 14);
    assert_eq!(paths[0], p("s000000.wav"));
    assert!(
        run(&mut v, &[mv(Point::new(2.0, 2.0))]).is_empty(),
        "deduped"
    );
    // Scrolling reveals more rows: only new ones are asked for.
    let acts = run(&mut v, &[wheel(row_pt(2), -3.0)]);
    let [BrowseAction::RequestInfo(paths)] = &acts[..] else {
        panic!("{acts:?}")
    };
    assert_eq!(paths.first().unwrap(), &p("s000014.wav"));
    assert!(paths.len() <= 10);
    // New rows reset the memory.
    v.set_rows(bare(100));
    assert_eq!(
        run(&mut v, &[UiEvent::Resize(Size::new(300.0, 600.0))]).len(),
        1
    );
}

#[test]
fn rows_with_info_and_folders_are_not_requested() {
    let mut v = view();
    assert!(run(&mut v, &[mv(Point::new(1.0, 1.0))]).is_empty());
    let mut rows = bare(3);
    rows.push(folder("zzz"));
    v.set_rows(rows);
    let acts = run(&mut v, &[mv(Point::new(1.0, 1.0))]);
    let [BrowseAction::RequestInfo(paths)] = &acts[..] else {
        panic!("{acts:?}")
    };
    assert_eq!(paths.len(), 3);
    v.patch_info(&[(p("s000001.wav"), info())]);
    v.set_rows(bare(3));
    assert_eq!(run(&mut v, &[mv(Point::new(3.0, 3.0))]).len(), 1);
}

#[test]
fn filtering_requests_the_rows_that_became_visible() {
    let mut v = view();
    v.set_rows(bare(100));
    run(&mut v, &[mv(Point::new(1.0, 1.0))]);
    v.focus_search();
    typed(&mut v, "s0000");
    let acts = run(&mut v, &[mv(Point::new(1.0, 1.0))]);
    // Everything visible was already asked for, or is now: no duplicates ever.
    for a in &acts {
        if let BrowseAction::RequestInfo(paths) = a {
            let mut seen = paths.clone();
            seen.sort();
            seen.dedup();
            assert_eq!(seen.len(), paths.len());
        }
    }
}

// ----- large lists ---------------------------------------------------------------------------------

#[test]
fn a_hundred_thousand_rows_filter_sort_and_select() {
    let mut v = view();
    v.set_rows(many(100_000));
    v.focus_search();
    typed(&mut v, "s0999");
    assert!(paint(&mut v).texts().contains(&"s099900.wav"));
    run(&mut v, &[key(Key::Escape)]);
    run(&mut v, &[key(Key::End)]);
    assert!(paint(&mut v).texts().contains(&"s099999.wav"));
}

#[test]
#[ignore = "timing: run with --release"]
#[allow(
    clippy::disallowed_methods,
    reason = "release timing probe, never part of production code"
)]
fn filtering_and_sorting_a_hundred_thousand_rows_is_fast() {
    use std::time::Instant;
    let mut v = view();
    v.set_rows(many(100_000));
    v.focus_search();
    typed(&mut v, "s00");
    let t = Instant::now();
    typed(&mut v, "1");
    let filter = t.elapsed();
    let hdr = Point::new(60.0, 298.0);
    let t = Instant::now();
    v.handle(&down(hdr));
    let sort = t.elapsed();
    println!("filter {filter:?}, sort {sort:?}");
    assert!(filter.as_millis() <= 8, "filter {filter:?}");
    assert!(sort.as_millis() <= 30, "sort {sort:?}");
}

// ----- library sections and items ------------------------------------------------------------------

fn item_row(name: &str, kind: FileKind, detail: &str) -> FileRow {
    FileRow {
        kind,
        size: 900,
        info: None,
        item: Some(ItemInfo {
            detail: detail.into(),
            category: String::new(),
            ..Default::default()
        }),
        ..audio(name)
    }
}

fn device_row(type_id: &str, name: &str, category: &str) -> FileRow {
    FileRow {
        path: device_uri(type_id),
        name: name.to_string(),
        kind: FileKind::Device,
        size: 0,
        info: None,
        item: Some(ItemInfo {
            detail: category.into(),
            category: category.into(),
            ..Default::default()
        }),
        favorite: false,
        tags: Vec::new(),
        author: String::new(),
        categories: Vec::new(),
    }
}

/// A panel listing `rows` (sorted by name) in a library section, the library folder set.
fn library_view(section: LibrarySection, rows: Vec<FileRow>) -> FileBrowserView {
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    v.set_tree_fraction(0.4);
    v.set_focused(true);
    v.set_library_folder(Some(PathBuf::from("/lib")));
    v.set_location(Place::Library(section));
    v.set_rows(rows);
    settled(v)
}

/// Sorted order: 0 Box, 1 Lead, 2 Riff, 3 Song.
fn patch_rows() -> Vec<FileRow> {
    vec![
        item_row(
            "Lead.atomikpatch",
            FileKind::Patch,
            "2 devices: Poly, Delay",
        ),
        item_row(
            "Box.atomikcontainer",
            FileKind::Container,
            "Container, 3 inside",
        ),
        item_row("Riff.atomikclip", FileKind::Clip, "2 bars, 8 notes"),
        item_row("Song.atomik", FileKind::Project, "120 BPM, 4 tracks"),
    ]
}

fn click(v: &mut FileBrowserView, row: usize) -> Vec<BrowseAction> {
    run(v, &[down(row_pt(row)), up(row_pt(row))])
}

fn click_at(v: &mut FileBrowserView, at: Point) -> Vec<BrowseAction> {
    run(v, &[down(at), up(at)])
}

#[test]
fn tree_starts_with_the_library_sections_and_shows_them() {
    let mut v = settled(view());
    let dl = paint(&mut v);
    for label in ["Devices", "Patches", "Containers", "Clips", "Projects"] {
        assert!(dl.texts().contains(&label), "{label}");
    }
    for (i, section) in LibrarySection::ALL.into_iter().enumerate() {
        assert_eq!(
            click_at(&mut v, lib_pt(1 + i, 60.0)),
            vec![BrowseAction::Show(Place::Library(section))],
            "{section:?}"
        );
    }
    // The heading does nothing.
    assert!(click_at(&mut v, lib_pt(0, 60.0)).is_empty());
}

#[test]
fn a_library_section_is_highlighted_as_the_location() {
    let mut v = settled(view());
    let plain = paint(&mut v).to_json();
    v.set_location(Place::Library(LibrarySection::Clips));
    assert_ne!(paint(&mut v).to_json(), plain);
    assert_eq!(v.location(), Some(&Place::Library(LibrarySection::Clips)));
}

#[test]
fn an_empty_library_folder_section_shows_the_hint() {
    let hint = "Nothing saved yet: right-click a device or clip and choose Save to Library";
    for section in [
        LibrarySection::Patches,
        LibrarySection::Containers,
        LibrarySection::Clips,
        LibrarySection::Projects,
    ] {
        let mut v = library_view(section, Vec::new());
        assert!(paint(&mut v).texts().contains(&hint), "{section:?}");
    }
    // A plain folder says "Nothing here", and so do the devices.
    let mut v = library_view(LibrarySection::Devices, Vec::new());
    assert!(!paint(&mut v).texts().contains(&hint));
    let mut v = settled(view());
    v.set_rows(Vec::new());
    assert!(!paint(&mut v).texts().contains(&hint));
    // A search without a match is not "nothing saved".
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    run(&mut v, &[key_with(Key::Char('f'), Modifiers::CTRL)]);
    typed(&mut v, "zzz");
    assert!(!paint(&mut v).texts().contains(&hint));
}

#[test]
fn the_path_bar_names_a_library_section() {
    let mut v = library_view(LibrarySection::Containers, patch_rows());
    assert!(paint(&mut v).texts().contains(&"Containers"));
}

#[test]
fn enter_on_an_item_row_loads_it() {
    let mut rows = patch_rows();
    rows.push(device_row("atomik.poly", "Poly Synth", "INSTRUMENT"));
    let mut v = library_view(LibrarySection::Patches, rows);
    // Sorted: Box, Lead, Poly Synth, Riff, Song.
    for (row, path) in [
        (0, p("Box.atomikcontainer")),
        (1, p("Lead.atomikpatch")),
        (2, device_uri("atomik.poly")),
        (3, p("Riff.atomikclip")),
        (4, p("Song.atomik")),
    ] {
        click(&mut v, row);
        assert_eq!(
            run(&mut v, &[key(Key::Enter)]),
            vec![BrowseAction::Load(path.clone())],
            "{path:?}"
        );
    }
}

#[test]
fn double_click_on_an_item_row_loads_it_and_a_single_click_only_selects() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    assert!(
        click(&mut v, 1).is_empty(),
        "auto-preview is on: still silent"
    );
    let acts = run(
        &mut v,
        &[down_with(row_pt(1), Modifiers::NONE, 2), up(row_pt(1))],
    );
    assert_eq!(acts, vec![BrowseAction::Load(p("Lead.atomikpatch"))]);
}

#[test]
fn only_space_previews_an_item_and_only_a_patch_container_or_clip() {
    let mut rows = patch_rows();
    rows.push(device_row("atomik.poly", "Poly Synth", "INSTRUMENT"));
    let mut v = library_view(LibrarySection::Patches, rows);
    click(&mut v, 0);
    // The cursor is on the container: Space plays it (the arrows alone never do).
    assert_eq!(
        run(&mut v, &[key(Key::Space)]),
        vec![BrowseAction::Preview(p("Box.atomikcontainer"))]
    );
    assert!(run(&mut v, &[key(Key::Down)]).is_empty());
    assert_eq!(
        run(&mut v, &[key(Key::Space)]),
        vec![BrowseAction::Preview(p("Lead.atomikpatch"))]
    );
    // A device row does not preview.
    assert!(run(&mut v, &[key(Key::Down)]).is_empty());
    assert!(run(&mut v, &[key(Key::Space)]).is_empty());
    assert!(run(&mut v, &[key(Key::Down)]).is_empty());
    // The cursor is on the clip now: Space plays it (the arrows alone never do).
    assert_eq!(
        run(&mut v, &[key(Key::Space)]),
        vec![BrowseAction::Preview(p("Riff.atomikclip"))]
    );
    assert!(run(&mut v, &[key(Key::Down)]).is_empty());
    assert!(run(&mut v, &[key(Key::Space)]).is_empty());
}

#[test]
fn dragging_an_item_row_drags_the_item_and_a_device_row_its_uri() {
    let mut rows = patch_rows();
    rows.push(device_row("atomik.poly", "Poly Synth", "INSTRUMENT"));
    let mut v = library_view(LibrarySection::Patches, rows);
    run(&mut v, &[down(row_pt(1))]);
    let far = Point::new(row_pt(1).x + 40.0, row_pt(1).y);
    assert_eq!(
        run(&mut v, &[mv(far)]),
        vec![BrowseAction::DragFiles(vec![p("Lead.atomikpatch")])]
    );
    run(&mut v, &[up(far)]);
    run(&mut v, &[down(row_pt(2))]);
    let far = Point::new(row_pt(2).x + 40.0, row_pt(2).y);
    assert_eq!(
        run(&mut v, &[mv(far)]),
        vec![BrowseAction::DragFiles(vec![device_uri("atomik.poly")])]
    );
}

#[test]
fn f_toggles_the_favourite_of_an_item() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    click(&mut v, 1);
    assert_eq!(
        run(&mut v, &[ch('f')]),
        vec![BrowseAction::ToggleFavorite(vec![p("Lead.atomikpatch")])]
    );
}

#[test]
fn item_rows_show_their_detail_and_devices_their_category() {
    let mut rows = patch_rows();
    rows.push(device_row("atomik.poly", "Poly Synth", "INSTRUMENT"));
    let mut v = library_view(LibrarySection::Patches, rows);
    let dl = paint(&mut v);
    let t = dl.texts();
    assert!(t.contains(&"2 devices: Poly, Delay"));
    assert!(t.contains(&"2 bars, 8 notes"));
    assert!(t.contains(&"INSTRUMENT"));
    assert!(!t.contains(&"\u{2014}"), "no duration text for items");
}

#[test]
fn visible_item_rows_without_detail_are_requested_once_and_devices_never() {
    let mut rows = patch_rows();
    for r in &mut rows {
        r.item = None;
    }
    rows.push(device_row("atomik.poly", "Poly Synth", "INSTRUMENT"));
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    v.set_location(Place::Library(LibrarySection::Patches));
    v.set_rows(rows);
    let acts = run(&mut v, &[UiEvent::Resize(Size::new(300.0, 600.0))]);
    let [BrowseAction::RequestInfo(paths)] = acts.as_slice() else {
        panic!("{acts:?}");
    };
    assert_eq!(paths.len(), 4);
    assert!(!paths.contains(&device_uri("atomik.poly")));
    assert!(run(&mut v, &[UiEvent::Resize(Size::new(300.0, 600.0))]).is_empty());
    // The answer fills the detail column and nothing is asked again.
    v.patch_item_info(&[(
        p("Lead.atomikpatch"),
        ItemInfo {
            detail: "2 devices: Poly, Delay".into(),
            category: String::new(),
            ..Default::default()
        },
    )]);
    assert!(paint(&mut v).texts().contains(&"2 devices: Poly, Delay"));
    assert!(run(&mut v, &[UiEvent::Resize(Size::new(300.0, 600.0))]).is_empty());
}

#[test]
fn the_search_matches_the_category_of_a_device_row() {
    let mut v = library_view(
        LibrarySection::Devices,
        vec![
            device_row("atomik.poly", "Poly Synth", "INSTRUMENT"),
            device_row("atomik.delay", "Delay", "EFFECT"),
        ],
    );
    run(&mut v, &[key_with(Key::Char('f'), Modifiers::CTRL)]);
    typed(&mut v, "effect");
    let dl = paint(&mut v);
    assert!(dl.texts().contains(&"Delay") && !dl.texts().contains(&"Poly Synth"));
}

/// Which of the item entries a right click on list row `row` adds to the painted texts.
fn menu_labels(v: &mut FileBrowserView, row: usize) -> Vec<String> {
    run(v, &[right(row_pt(row))]);
    let texts: Vec<String> = paint(v).texts().iter().map(|s| (*s).to_string()).collect();
    ["Load", "Open as Project", "Rename..."]
        .into_iter()
        .filter(|l| texts.iter().any(|t| t == l))
        .map(str::to_string)
        .collect()
}

#[test]
fn list_menu_offers_load_open_as_project_and_rename_by_kind() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    let all = ["Load", "Open as Project", "Rename..."];
    assert_eq!(menu_labels(&mut v, 0), all, "container");
    run(&mut v, &[key(Key::Escape)]);
    assert_eq!(menu_labels(&mut v, 1), all, "patch");
    run(&mut v, &[key(Key::Escape)]);
    assert_eq!(menu_labels(&mut v, 2), ["Load", "Rename..."], "clip");
    run(&mut v, &[key(Key::Escape)]);
    assert_eq!(menu_labels(&mut v, 3), all, "project");
}

#[test]
fn rename_is_only_offered_inside_the_library_folder() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    v.set_library_folder(Some(PathBuf::from("/elsewhere")));
    assert_eq!(menu_labels(&mut v, 1), ["Load", "Open as Project"]);
    run(&mut v, &[key(Key::Escape)]);
    v.set_library_folder(None);
    assert_eq!(menu_labels(&mut v, 1), ["Load", "Open as Project"]);
    run(&mut v, &[key(Key::Escape)]);
    // A file below the library folder counts as inside.
    v.set_library_folder(Some(PathBuf::from("/")));
    assert_eq!(
        menu_labels(&mut v, 1),
        ["Load", "Open as Project", "Rename..."]
    );
}

#[test]
fn device_rows_offer_only_load() {
    let mut v = library_view(
        LibrarySection::Devices,
        vec![device_row("atomik.poly", "Poly Synth", "INSTRUMENT")],
    );
    assert_eq!(menu_labels(&mut v, 0), ["Load"]);
    assert_eq!(
        run(&mut v, &[down(menu_item(row_pt(0), 0))]),
        vec![BrowseAction::Load(device_uri("atomik.poly"))]
    );
}

#[test]
fn menu_load_and_open_as_project_emit_their_actions() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    // Row 0: the longer menu of an item (it ends in Delete) still fits below it.
    let at = row_pt(0);
    run(&mut v, &[right(at)]);
    assert_eq!(
        run(&mut v, &[down(menu_item(at, 0))]),
        vec![BrowseAction::Load(p("Box.atomikcontainer"))]
    );
    run(&mut v, &[right(at)]);
    assert_eq!(
        run(&mut v, &[down(menu_item(at, 1))]),
        vec![BrowseAction::OpenProject(p("Box.atomikcontainer"))]
    );
}

#[test]
fn rename_entry_starts_with_the_stem_and_commits_the_new_name() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    let at = row_pt(0);
    run(&mut v, &[right(at)]);
    assert!(run(&mut v, &[down(menu_item(at, 2))]).is_empty());
    assert!(v.is_text_owner());
    assert!(
        paint(&mut v).texts().contains(&"Box"),
        "prefilled with the stem"
    );
    // The text is selected: typing replaces it.
    typed(&mut v, "Pad");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::RenameItem {
            path: p("Box.atomikcontainer"),
            to: "Pad".into()
        }]
    );
    assert!(!v.is_text_owner());
}

#[test]
fn rename_with_the_same_empty_or_cancelled_name_emits_nothing() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    let at = row_pt(1);
    run(&mut v, &[right(at), down(menu_item(at, 2))]);
    assert!(run(&mut v, &[key(Key::Enter)]).is_empty(), "unchanged");
    run(&mut v, &[right(at), down(menu_item(at, 2))]);
    run(&mut v, &[key(Key::Backspace)]);
    assert!(run(&mut v, &[key(Key::Enter)]).is_empty(), "empty");
    run(&mut v, &[right(at), down(menu_item(at, 2))]);
    typed(&mut v, "zzz");
    assert!(run(&mut v, &[key(Key::Escape)]).is_empty());
    assert!(!v.is_text_owner());
}

#[test]
fn f2_starts_the_rename_of_the_cursor_item_inside_the_library_only() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    click(&mut v, 1);
    assert!(run(&mut v, &[key(Key::F(2))]).is_empty());
    assert!(v.is_text_owner());
    assert!(paint(&mut v).texts().contains(&"Rename"), "path bar label");
    typed(&mut v, "Pad");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::RenameItem {
            path: p("Lead.atomikpatch"),
            to: "Pad".into()
        }]
    );
    // Outside the library folder, on an audio file or on a device: nothing.
    v.set_library_folder(Some(PathBuf::from("/elsewhere")));
    click(&mut v, 1);
    run(&mut v, &[key(Key::F(2))]);
    assert!(!v.is_text_owner());
    let mut v = settled(view());
    v.set_library_folder(Some(PathBuf::from("/lib")));
    click(&mut v, 1);
    run(&mut v, &[key(Key::F(2))]);
    assert!(!v.is_text_owner());
    let mut v = library_view(
        LibrarySection::Devices,
        vec![device_row("atomik.poly", "Poly Synth", "INSTRUMENT")],
    );
    click(&mut v, 0);
    run(&mut v, &[key(Key::F(2))]);
    assert!(!v.is_text_owner());
}

#[test]
fn set_library_folder_cancels_a_rename_that_is_no_longer_allowed() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    click(&mut v, 1);
    run(&mut v, &[key(Key::F(2))]);
    assert!(v.is_text_owner());
    v.set_library_folder(None);
    assert!(!v.is_text_owner());
}

#[test]
fn begin_rename_selects_the_row_and_starts_the_entry_inside_the_library_only() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    assert!(v.begin_rename(&p("Lead.atomikpatch")));
    assert!(v.is_text_owner());
    typed(&mut v, "Pad");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::RenameItem {
            path: p("Lead.atomikpatch"),
            to: "Pad".into()
        }]
    );
    assert!(!v.begin_rename(&p("Nothing.atomikpatch")), "no such row");
    v.set_library_folder(Some(PathBuf::from("/elsewhere")));
    assert!(
        !v.begin_rename(&p("Lead.atomikpatch")),
        "outside the library"
    );
    assert!(!v.is_text_owner());
}

// ----- goldens -------------------------------------------------------------------------------------

fn check_golden(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("ATOMIK_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| {
            panic!(
                "missing golden {}; run with ATOMIK_UPDATE_GOLDEN=1",
                path.display()
            )
        })
        .replace("\r\n", "\n");
    if expected != actual {
        let line = expected
            .lines()
            .zip(actual.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(expected.lines().count().min(actual.lines().count()));
        panic!(
            "{name} differs from golden at line {}:\n  golden: {:?}\n  actual: {:?}",
            line + 1,
            expected.lines().nth(line),
            actual.lines().nth(line)
        );
    }
}

fn golden_rows() -> Vec<FileRow> {
    let mut rows = sample_rows();
    for r in &mut rows {
        match r.name.as_str() {
            "kick 1.wav" => {
                r.tags = vec!["808".into(), "punchy".into()];
                r.favorite = true;
            }
            "kick 2.wav" => r.tags = vec!["808".into()],
            "snare.wav" => r.info = None,
            _ => {}
        }
    }
    rows
}

fn golden_view(width: f64) -> FileBrowserView {
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, width, 600.0));
    v.set_tree_fraction(0.4);
    v.set_focused(true);
    v.set_places(places());
    v.set_location(Place::Folder(PathBuf::from("/lib")));
    v.set_rows(golden_rows());
    v
}

#[test]
fn golden_empty() {
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    check_golden("file_browser_empty_1x.json", &paint(&mut v).to_json());
}

#[test]
fn golden_tree_and_list() {
    let mut v = golden_view(300.0);
    v.set_children(
        Path::new("/music/drums"),
        vec![TreeChild {
            name: "kicks".into(),
            path: PathBuf::from("/music/drums/kicks"),
        }],
    );
    // One wheel notch scrolls the tree three rows: the drums bookmark sits at index 11 - 3.
    run(&mut v, &[wheel(lib_pt(0, 60.0), -1.0)]);
    let arrow = lib_pt(LIBRARY_ROWS + 5 - 3, 15.0);
    run(&mut v, &[down(arrow), up(arrow)]);
    run(&mut v, &[down(row_pt(3)), up(row_pt(3))]);
    v.set_preview(Some(p("hat.wav")), 0.4);
    check_golden("file_browser_tree_list_1x.json", &paint(&mut v).to_json());
}

#[test]
fn golden_narrow() {
    let mut v = golden_view(FileBrowserView::MIN_WIDTH);
    run(
        &mut v,
        &[
            down(Point::new(60.0, row_pt(2).y)),
            up(Point::new(60.0, row_pt(2).y)),
        ],
    );
    check_golden("file_browser_narrow_1x.json", &paint(&mut v).to_json());
}

#[test]
fn golden_menu() {
    let mut v = golden_view(300.0);
    run(&mut v, &[right(row_pt(2))]);
    run(&mut v, &[mv(menu_item(row_pt(2), 0))]);
    check_golden("file_browser_menu_1x.json", &paint(&mut v).to_json());
}

#[test]
fn golden_library_items() {
    let mut rows = patch_rows();
    rows.push(device_row("atomik.poly", "Poly Synth", "INSTRUMENT"));
    let mut v = library_view(LibrarySection::Patches, rows);
    run(&mut v, &[down(row_pt(1)), up(row_pt(1))]);
    check_golden("file_browser_library_1x.json", &paint(&mut v).to_json());
}

#[test]
fn take_info_requests_polls_visible_rows_without_an_event() {
    let mut v = FileBrowserView::new(atomik_ui::Theme::dark());
    v.set_bounds(vello::kurbo::Rect::new(0.0, 0.0, 300.0, 800.0));
    let row = atomik_library::FileRow {
        path: std::path::PathBuf::from("/s/a.wav"),
        name: "a.wav".into(),
        kind: atomik_library::FileKind::Audio(atomik_library::AudioFormat::Wav),
        size: 1,
        info: None,
        item: None,
        favorite: false,
        tags: Vec::new(),
        author: String::new(),
        categories: Vec::new(),
    };
    v.set_rows(vec![row]);
    assert_eq!(
        v.take_info_requests(),
        vec![std::path::PathBuf::from("/s/a.wav")]
    );
    assert!(
        v.take_info_requests().is_empty(),
        "each path is requested once"
    );
}

#[test]
fn ctrl_a_in_the_list_selects_every_file() {
    let mut v = settled(view());
    run(&mut v, &[down(row_pt(1)), up(row_pt(1))]);
    run(&mut v, &[key_with(Key::Char('a'), Modifiers::CTRL)]);
    let files = sample_rows()
        .into_iter()
        .filter(|r| matches!(r.kind, FileKind::Audio(_)))
        .count();
    match run(&mut v, &[ch('f')]).as_slice() {
        [BrowseAction::ToggleFavorite(paths)] => assert_eq!(paths.len(), files),
        other => panic!("expected one ToggleFavorite, got {other:?}"),
    }
}

// ----- history, path pop-up, Show in Folder, info and favourite lists -----------------------------

fn at_place(v: &mut FileBrowserView, name: &str) {
    v.set_location(Place::Folder(PathBuf::from(format!("/music/{name}"))));
}

fn folder_place(name: &str) -> Place {
    Place::Folder(PathBuf::from(format!("/music/{name}")))
}

const BACK: Point = Point::new(12.0, 277.0);
const FORWARD: Point = Point::new(31.0, 277.0);

#[test]
fn back_and_forward_walk_the_places_that_were_shown() {
    let mut v = settled(view());
    for name in ["a", "b", "c"] {
        at_place(&mut v, name);
    }
    assert_eq!(v.back_place(), Some(&folder_place("b")));
    assert_eq!(v.forward_place(), None);
    assert!(run(&mut v, &[down(FORWARD), up(FORWARD)]).is_empty());
    // Back asks for the place before; the answer is not a new branch.
    assert_eq!(
        run(&mut v, &[down(BACK), up(BACK)]),
        vec![BrowseAction::Show(folder_place("b"))]
    );
    at_place(&mut v, "b");
    assert_eq!(v.back_place(), Some(&folder_place("a")));
    assert_eq!(v.forward_place(), Some(&folder_place("c")));
    assert_eq!(
        run(&mut v, &[down(FORWARD), up(FORWARD)]),
        vec![BrowseAction::Show(folder_place("c"))]
    );
    at_place(&mut v, "c");
    assert_eq!(v.forward_place(), None);
    assert_eq!(v.back_place(), Some(&folder_place("b")));
}

#[test]
fn going_somewhere_new_after_stepping_back_drops_the_places_ahead() {
    let mut v = settled(view());
    for name in ["a", "b", "c"] {
        at_place(&mut v, name);
    }
    run(&mut v, &[down(BACK)]);
    at_place(&mut v, "b");
    at_place(&mut v, "z");
    assert_eq!(v.forward_place(), None, "c is gone");
    assert_eq!(v.back_place(), Some(&folder_place("b")));
    // Showing the same place again (a refresh) adds nothing.
    at_place(&mut v, "z");
    assert_eq!(v.back_place(), Some(&folder_place("b")));
}

#[test]
fn history_covers_every_kind_of_place_and_is_bounded() {
    let mut v = settled(view());
    v.set_location(Place::Favorites);
    v.set_location(Place::Tag("808".into()));
    v.set_location(Place::List("Drums".into()));
    v.set_location(Place::Library(LibrarySection::Clips));
    assert_eq!(v.back_place(), Some(&Place::List("Drums".into())));
    for i in 0..200 {
        at_place(&mut v, &format!("n{i}"));
    }
    let mut steps = 0;
    while let Some(place) = v.back_place().cloned() {
        let acts = run(&mut v, &[down(BACK), up(BACK)]);
        assert_eq!(acts, vec![BrowseAction::Show(place.clone())]);
        v.set_location(place);
        steps += 1;
        assert!(steps < 100, "the history must be bounded");
    }
    assert_eq!(steps, 63, "64 places are remembered");
}

#[test]
fn the_buttons_have_tooltips_and_paint_dim_without_somewhere_to_go() {
    let mut v = settled(view());
    assert!(paint(&mut v).texts().contains(&"<"));
    assert!(v.help_at(BACK).is_some());
    assert!(v.help_at(FORWARD).is_some());
    at_place(&mut v, "a");
    at_place(&mut v, "b");
    let back = v.help_at(BACK).unwrap();
    assert!(back.text.contains("previous"), "{}", back.text);
}

#[test]
fn right_click_on_the_path_bar_offers_every_folder_above() {
    let mut v = settled(view());
    at_place(&mut v, "drums/kicks");
    let at = Point::new(120.0, 277.0);
    assert!(run(&mut v, &[right(at)]).is_empty());
    let texts = paint(&mut v);
    for label in ["kicks", "drums", "music"] {
        assert!(texts.texts().contains(&label), "{label}");
    }
    // Nearest first: kicks, drums, music, root. Choosing "drums" shows that folder.
    assert_eq!(
        run(&mut v, &[down(menu_item(at, 1))]),
        vec![BrowseAction::Show(folder_place("drums"))]
    );
    // Escape closes it without a request.
    run(&mut v, &[right(at)]);
    assert!(run(&mut v, &[key(Key::Escape)]).is_empty());
    // Away from a folder there is nothing to offer.
    v.set_location(Place::Favorites);
    assert!(run(&mut v, &[right(at)]).is_empty());
    assert!(!paint(&mut v).texts().contains(&"music"));
}

/// The centre of the item that follows `before` pixels of earlier items and separators.
fn menu_after(at: Point, before: f64) -> Point {
    Point::new(at.x + 20.0, at.y + 4.0 + before + 11.0)
}

/// Height of the row menu of `menu_view` (two tags) down to "Edit Author...".
const TO_AUTHOR: f64 = 44.0 + 8.0 + 44.0 + 8.0;

#[test]
fn show_in_folder_names_the_row_that_was_clicked() {
    let mut v = menu_view();
    let at = row_pt(1);
    run(&mut v, &[right(at)]);
    // 808, snare, sep, New tag, Toggle, sep, Author, Categories, sep, New list, sep, Show.
    let show = menu_after(at, TO_AUTHOR + 44.0 + 8.0 + 22.0 + 8.0);
    assert_eq!(
        run(&mut v, &[down(show)]),
        vec![BrowseAction::Reveal(p("hat.wav"))]
    );
    // A folder row can be shown too; a device row cannot.
    run(&mut v, &[right(row_pt(0))]);
    assert!(paint(&mut v).texts().contains(&"Show in Folder"));
    v.set_rows(vec![FileRow {
        kind: FileKind::Device,
        path: device_uri("atomik.delay"),
        ..audio("Delay")
    }]);
    run(&mut v, &[key(Key::Escape), right(row_pt(0))]);
    assert!(!paint(&mut v).texts().contains(&"Show in Folder"));
}

fn hat_meta(v: &mut FileBrowserView) {
    v.patch_meta(&[(
        p("hat.wav"),
        "Old Name".to_string(),
        vec!["Drums".to_string(), "Kits".to_string()],
    )]);
}

#[test]
fn edit_author_prefills_replaces_and_clears() {
    let mut v = menu_view();
    hat_meta(&mut v);
    let at = row_pt(1);
    run(&mut v, &[right(at), down(menu_after(at, TO_AUTHOR))]);
    assert!(v.is_text_owner());
    assert!(paint(&mut v).texts().contains(&"Author"));
    assert!(paint(&mut v).texts().contains(&"Old Name"), "prefilled");
    typed(&mut v, "Ada");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::SetAuthor {
            paths: vec![p("hat.wav")],
            author: "Ada".into()
        }]
    );
    // Emptying the field and confirming clears the author.
    run(&mut v, &[right(at), down(menu_after(at, TO_AUTHOR))]);
    run(&mut v, &[key(Key::Backspace)]);
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::SetAuthor {
            paths: vec![p("hat.wav")],
            author: String::new()
        }]
    );
    // Escape changes nothing.
    run(&mut v, &[right(at), down(menu_after(at, TO_AUTHOR))]);
    assert!(run(&mut v, &[key(Key::Escape)]).is_empty());
    assert!(!v.is_text_owner());
}

#[test]
fn edit_categories_prefills_the_list_and_sends_the_text() {
    let mut v = menu_view();
    hat_meta(&mut v);
    let at = row_pt(1);
    let item = menu_after(at, TO_AUTHOR + 22.0);
    run(&mut v, &[right(at), down(item)]);
    assert!(paint(&mut v).texts().contains(&"Drums, Kits"));
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::SetCategories {
            paths: vec![p("hat.wav")],
            categories: "Drums, Kits".into()
        }]
    );
    run(&mut v, &[right(at), down(item)]);
    typed(&mut v, "Percussion");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::SetCategories {
            paths: vec![p("hat.wav")],
            categories: "Percussion".into()
        }]
    );
}

#[test]
fn a_folder_row_has_no_info_to_edit() {
    let mut v = menu_view();
    let at = row_pt(0);
    run(&mut v, &[right(at), down(menu_after(at, TO_AUTHOR))]);
    // The item is disabled for folders: choosing it opens no entry.
    assert!(!v.is_text_owner());
}

fn list_view() -> FileBrowserView {
    let mut v = menu_view();
    v.set_places(PlacesData {
        lists: vec![("Drums".into(), 2), ("Pads".into(), 0)],
        ..places()
    });
    v
}

#[test]
fn favourite_lists_are_tree_places_below_favourites() {
    let mut v = list_view();
    // 0 Favourites, 1 Drums, 2 Pads, 3 Tags, ...
    assert_eq!(
        run(&mut v, &[down(tree_pt(1, 60.0)), up(tree_pt(1, 60.0))]),
        vec![BrowseAction::Show(Place::List("Drums".into()))]
    );
    v.set_location(Place::List("Drums".into()));
    assert!(paint(&mut v).texts().contains(&"Drums"));
    let texts = paint(&mut v);
    assert!(texts.texts().contains(&"Pads") && texts.texts().contains(&"Tags"));
}

#[test]
fn a_list_menu_renames_and_deletes() {
    let mut v = list_view();
    let at = tree_pt(1, 60.0);
    run(&mut v, &[right(at)]);
    assert_eq!(
        run(&mut v, &[down(menu_item(at, 1))]),
        vec![BrowseAction::DeleteList("Drums".into())]
    );
    run(&mut v, &[right(at), down(menu_item(at, 0))]);
    assert!(v.is_text_owner());
    assert!(paint(&mut v).texts().contains(&"Rename"));
    typed(&mut v, "Kits");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::RenameList {
            from: "Drums".into(),
            to: "Kits".into()
        }]
    );
    // The same name changes nothing.
    run(&mut v, &[right(at), down(menu_item(at, 0))]);
    assert!(run(&mut v, &[key(Key::Enter)]).is_empty());
}

#[test]
fn the_favourites_entry_makes_a_new_list() {
    let mut v = list_view();
    let at = tree_pt(0, 60.0);
    run(&mut v, &[right(at), down(menu_item(at, 0))]);
    assert!(v.is_text_owner());
    assert!(paint(&mut v).texts().contains(&"New list"));
    typed(&mut v, "Pads2");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::NewList("Pads2".into())]
    );
    // An empty name makes nothing.
    run(&mut v, &[right(at), down(menu_item(at, 0))]);
    assert!(run(&mut v, &[key(Key::Enter)]).is_empty());
}

#[test]
fn row_menu_puts_files_in_lists_and_takes_them_out() {
    let mut v = list_view();
    let at = row_pt(1);
    // After Categories: sep, then "Add to Drums", "Add to Pads", "New list...".
    let add = TO_AUTHOR + 44.0 + 8.0;
    assert_eq!(
        run(&mut v, &[right(at), down(menu_after(at, add))]),
        vec![BrowseAction::AddToList {
            paths: vec![p("hat.wav")],
            list: "Drums".into()
        }]
    );
    run(&mut v, &[right(at), down(menu_after(at, add + 44.0))]);
    assert!(v.is_text_owner());
    typed(&mut v, "Fresh");
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::AddToList {
            paths: vec![p("hat.wav")],
            list: "Fresh".into()
        }]
    );
    // Inside a list the menu can take the file out of it.
    v.set_location(Place::List("Drums".into()));
    run(&mut v, &[right(at)]);
    assert!(paint(&mut v).texts().contains(&"Remove from Drums"));
    // The longer menu no longer fits below the row: it is moved up to end at the panel bottom.
    let height = 274.0 + 8.0;
    let top = at.y.min(600.0 - height);
    let remove = Point::new(at.x + 20.0, top + 4.0 + add + 66.0 + 11.0);
    assert_eq!(
        run(&mut v, &[down(remove)]),
        vec![BrowseAction::RemoveFromList {
            paths: vec![p("hat.wav")],
            list: "Drums".into()
        }]
    );
}

#[test]
fn the_search_field_filters_with_kind_in_author_and_cat() {
    let mut v = settled(view());
    hat_meta(&mut v);
    v.focus_search();
    let shown = |v: &mut FileBrowserView| -> Vec<String> {
        let texts = paint(v);
        ["drums", "hat.wav", "kick 1.wav", "snare.wav"]
            .iter()
            .filter(|n| texts.texts().contains(n))
            .map(|n| (*n).to_string())
            .collect()
    };
    typed(&mut v, "kind:folder");
    assert_eq!(shown(&mut v), ["drums"]);
    run(&mut v, &[key(Key::Escape)]);
    v.focus_search();
    typed(&mut v, "author:old");
    assert_eq!(shown(&mut v), ["hat.wav"]);
    run(&mut v, &[key(Key::Escape)]);
    v.focus_search();
    typed(&mut v, "cat:kits kind:audio");
    assert_eq!(shown(&mut v), ["hat.wav"]);
    run(&mut v, &[key(Key::Escape)]);
    v.focus_search();
    typed(&mut v, "in:lib kind:audio hat");
    assert_eq!(shown(&mut v), ["hat.wav"]);
    run(&mut v, &[key(Key::Escape)]);
    v.focus_search();
    typed(&mut v, "in:nowhere");
    assert!(shown(&mut v).is_empty());
}

// ----- the info pane ---------------------------------------------------------------------------------

/// The y where the pane of a 300 x 600 panel starts.
const PANE_Y: f64 = 600.0 - 74.0;

#[test]
fn the_info_pane_follows_the_one_selected_file_and_asks_for_its_detail_once() {
    let mut v = golden_view(300.0);
    assert_eq!(v.take_detail_request(), None, "nothing is selected");
    // Row 0 is the folder: a folder has no pane.
    click(&mut v, 0);
    assert_eq!(v.take_detail_request(), None);
    assert!(!paint(&mut v).texts().iter().any(|t| t.contains("stereo")));
    // A file: the pane names it, and its detail is asked for once.
    click(&mut v, 1);
    assert_eq!(v.take_detail_request(), Some(p("hat.wav")));
    assert_eq!(v.take_detail_request(), None, "once");
    let facts = paint(&mut v);
    assert!(
        facts
            .texts()
            .iter()
            .any(|t| t.contains("WAV") && t.contains("stereo")),
        "{:?}",
        facts.texts()
    );
    v.set_detail(
        p("hat.wav"),
        DetailData {
            tempo: Some(93.5),
            levels: vec![0.2, 0.9, 0.5],
            peaks: Vec::new(),
        },
    );
    let with = paint(&mut v);
    assert!(
        with.texts().iter().any(|t| t.contains("93.5 BPM")),
        "{:?}",
        with.texts()
    );
    // Another file asks again; the first one is not asked for after it has its detail.
    click(&mut v, 2);
    assert_eq!(v.take_detail_request(), Some(p("kick 1.wav")));
    click(&mut v, 1);
    assert_eq!(v.take_detail_request(), None);
    // A selection of several files has no pane.
    run(&mut v, &[down_with(row_pt(3), Modifiers::SHIFT, 1)]);
    assert_eq!(v.take_detail_request(), None);
}

#[test]
fn the_pane_takes_the_foot_of_the_list_and_a_click_there_selects_nothing() {
    let mut v = golden_view(300.0);
    click(&mut v, 1);
    let before = v.take_detail_request();
    assert!(before.is_some());
    // The foot of the list is the pane now: a click in it leaves the selection alone.
    let acts = click_at(&mut v, Point::new(80.0, PANE_Y + 30.0));
    assert!(acts.is_empty(), "{acts:?}");
    assert!(paint(&mut v).texts().iter().any(|t| t.contains("WAV")));
}

#[test]
fn a_short_panel_has_no_pane() {
    let mut v = golden_view(300.0);
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 340.0));
    click(&mut v, 1);
    assert!(
        !paint(&mut v).texts().iter().any(|t| t.contains("stereo")),
        "no room for the pane"
    );
}

// ----- MIDI files --------------------------------------------------------------------------

fn midi_row(name: &str) -> FileRow {
    FileRow {
        kind: FileKind::Midi,
        info: None,
        size: 1500,
        ..audio(name)
    }
}

/// Sorted order: 0 groove.mid, 1 kick.wav.
fn midi_view() -> FileBrowserView {
    let mut v = view();
    v.set_rows(vec![audio("kick.wav"), midi_row("groove.mid")]);
    settled(v)
}

#[test]
fn a_midi_row_is_labelled_and_is_never_probed_for_a_header() {
    let mut v = midi_view();
    let acts = run(&mut v, &[mv(Point::new(1.0, 1.0))]);
    assert!(acts.is_empty(), "no info request for a MIDI file: {acts:?}");
    let dl = paint(&mut v);
    let t = dl.texts();
    assert!(t.contains(&"groove.mid") && t.contains(&"MIDI"), "{t:?}");
    assert!(t.contains(&"3.0s"), "the audio row still shows its length");
}

#[test]
fn double_click_and_enter_on_a_midi_row_load_it_and_a_single_click_only_selects() {
    let mut v = midi_view();
    assert!(
        click(&mut v, 0).is_empty(),
        "a click neither previews nor loads"
    );
    assert_eq!(
        run(
            &mut v,
            &[down_with(row_pt(0), Modifiers::NONE, 2), up(row_pt(0))]
        ),
        vec![BrowseAction::Load(p("groove.mid"))]
    );
    click(&mut v, 0);
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::Load(p("groove.mid"))]
    );
}

#[test]
fn golden_info_pane() {
    let mut v = golden_view(300.0);
    click(&mut v, 3);
    v.set_detail(
        p("kick 1.wav"),
        DetailData {
            tempo: Some(120.0),
            levels: (0..40).map(|i| (i as f32 * 0.7).sin().abs()).collect(),
            peaks: Vec::new(),
        },
    );
    v.set_preview(Some(p("kick 1.wav")), 0.25);
    check_golden("file_browser_info_pane_1x.json", &paint(&mut v).to_json());
}

#[test]
fn golden_info_pane_peaks() {
    let mut v = golden_view(300.0);
    click(&mut v, 3);
    v.set_detail(
        p("kick 1.wav"),
        DetailData {
            tempo: None,
            levels: Vec::new(),
            peaks: (0..120)
                .map(|i| {
                    let a = (i as f32 * 0.21).sin().abs() * 0.8;
                    [-a * 0.6, a]
                })
                .collect(),
        },
    );
    check_golden(
        "file_browser_info_pane_peaks_1x.json",
        &paint(&mut v).to_json(),
    );
}

#[test]
fn space_on_a_midi_row_previews_its_notes_and_selecting_it_stays_silent() {
    let mut v = midi_view();
    let acts = click(&mut v, 0);
    assert!(
        !acts.iter().any(|a| matches!(a, BrowseAction::Preview(_))),
        "{acts:?}"
    );
    let acts = run(&mut v, &[key(Key::Space)]);
    assert!(
        acts.iter().any(|a| matches!(a, BrowseAction::Preview(_))),
        "{acts:?}"
    );
}

#[test]
fn the_row_menu_of_a_midi_file_offers_import_and_the_type_filter_finds_it() {
    let mut v = midi_view();
    let at = row_pt(0);
    run(&mut v, &[right(at)]);
    let texts: Vec<String> = paint(&mut v)
        .texts()
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert!(texts.iter().any(|t| t == "Import"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "Load" || t == "Rename..."));
    assert_eq!(
        run(&mut v, &[down(menu_item(at, 0))]),
        vec![BrowseAction::Load(p("groove.mid"))]
    );
    v.focus_search();
    typed(&mut v, "kind:midi");
    let dl = paint(&mut v);
    assert!(dl.texts().contains(&"groove.mid") && !dl.texts().contains(&"kick.wav"));
}

// ----- waveform thumbnails ---------------------------------------------------------------------

#[test]
fn thumbnails_are_asked_for_once_per_visible_audio_row_only() {
    let mut v = view();
    let mut asked = v.take_thumb_requests();
    asked.sort();
    assert_eq!(
        asked,
        vec![
            p("hat.wav"),
            p("kick 1.wav"),
            p("kick 10.wav"),
            p("kick 2.wav"),
            p("snare.wav")
        ],
        "audio rows, not the folder"
    );
    assert!(v.take_thumb_requests().is_empty(), "each path once");
    // New rows ask again, except for a file whose thumbnail is known at its current size.
    v.set_thumb(p("hat.wav"), 2048, vec![10, 200, 30]);
    v.set_thumb(p("snare.wav"), 999, vec![10]);
    v.set_rows(sample_rows());
    let mut asked = v.take_thumb_requests();
    asked.sort();
    assert!(!asked.contains(&p("hat.wav")), "{asked:?}");
    assert!(
        asked.contains(&p("snare.wav")),
        "its size changed: {asked:?}"
    );
}

#[test]
fn thumbnails_of_unseen_rows_wait_until_they_scroll_into_view() {
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    v.set_location(Place::Folder(PathBuf::from("/lib")));
    v.set_rows((0..300).map(|i| audio(&format!("s{i:03}.wav"))).collect());
    let first = v.take_thumb_requests();
    assert!(!first.is_empty() && first.len() < 40, "{}", first.len());
    assert!(!first.contains(&p("s299.wav")));
}

#[test]
fn a_row_draws_its_thumbnail_only_when_it_has_one_and_there_is_room() {
    let wide = |v: &mut FileBrowserView| v.set_bounds(Rect::new(0.0, 0.0, 800.0, 600.0));
    let mut v = view();
    wide(&mut v);
    let plain = paint(&mut v).ops().len();
    v.set_thumb(p("hat.wav"), 2048, vec![0, 128, 255, 128, 0, 64]);
    let with = paint(&mut v).ops().len();
    assert_eq!(with, plain + 6, "one bar per level");
    // A thumbnail of another size, an empty one and a narrow panel draw nothing.
    v.set_thumb(p("hat.wav"), 1, vec![255; 6]);
    assert_eq!(paint(&mut v).ops().len(), plain);
    v.set_thumb(p("hat.wav"), 2048, Vec::new());
    assert_eq!(paint(&mut v).ops().len(), plain);
    v.set_thumb(p("hat.wav"), 2048, vec![0, 128, 255]);
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    let narrow = paint(&mut v).ops().len();
    v.set_thumb(p("hat.wav"), 2048, Vec::new());
    assert_eq!(narrow, paint(&mut v).ops().len(), "no room: nothing drawn");
}

#[test]
fn the_thumbnail_cache_is_bounded() {
    let mut v = view();
    let row = |name: &str| FileRow {
        path: PathBuf::from(name),
        size: 1,
        ..audio("x.wav")
    };
    v.set_thumb(PathBuf::from("/t/old.wav"), 1, vec![1]);
    for i in 0..4_100 {
        v.set_thumb(PathBuf::from(format!("/t/{i}.wav")), 1, vec![1]);
    }
    v.set_rows(vec![row("/t/old.wav"), row("/t/4099.wav")]);
    assert_eq!(
        v.take_thumb_requests(),
        vec![PathBuf::from("/t/old.wav")],
        "the full cache started again: the old one is asked for, the recent one is kept"
    );
}

// ----- deleting library items ------------------------------------------------------------------

fn asks_to_delete(v: &mut FileBrowserView) -> bool {
    paint(v)
        .texts()
        .iter()
        .any(|t| t.starts_with("Delete '") && t.ends_with("Esc cancels"))
}

#[test]
fn the_row_menu_of_an_item_offers_delete_and_asks_before_it_emits() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    let at = row_pt(0);
    run(&mut v, &[right(at)]);
    assert!(paint(&mut v).texts().contains(&"Delete..."));
    // Rows: Load, Open as Project, Rename, sep, New tag, Toggle, sep, Author, Categories, sep,
    // New list, sep, Show in Folder, sep, Delete.
    let delete = menu_after(
        at,
        3.0 * 22.0 + 8.0 + 2.0 * 22.0 + 8.0 + 2.0 * 22.0 + 8.0 + 22.0 + 8.0 + 22.0 + 8.0,
    );
    assert!(run(&mut v, &[down(delete)]).is_empty(), "it only asks");
    assert!(asks_to_delete(&mut v));
    assert!(
        paint(&mut v)
            .texts()
            .iter()
            .any(|t| t.contains("Delete 'Box")),
        "the question names the item"
    );
    assert_eq!(
        run(&mut v, &[key(Key::Enter)]),
        vec![BrowseAction::DeleteItem(p("Box.atomikcontainer"))]
    );
    assert!(!asks_to_delete(&mut v));
}

#[test]
fn the_delete_key_asks_about_the_cursor_item_and_escape_or_a_click_cancels() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    click(&mut v, 2);
    assert!(run(&mut v, &[key(Key::Delete)]).is_empty());
    assert!(asks_to_delete(&mut v));
    assert!(
        paint(&mut v)
            .texts()
            .iter()
            .any(|t| t.contains("Riff.atomikclip"))
    );
    assert!(run(&mut v, &[key(Key::Escape)]).is_empty());
    assert!(!asks_to_delete(&mut v));
    // A second Delete does not confirm; other keys cancel without an action.
    run(&mut v, &[key(Key::Delete)]);
    assert!(run(&mut v, &[key(Key::Delete)]).is_empty());
    assert!(!asks_to_delete(&mut v), "any other key cancels");
    run(&mut v, &[key(Key::Delete)]);
    assert!(run(&mut v, &[ch('x')]).is_empty());
    assert!(!asks_to_delete(&mut v));
    // A click cancels and does nothing else.
    run(&mut v, &[key(Key::Delete)]);
    assert!(run(&mut v, &[down(row_pt(0)), up(row_pt(0))]).is_empty());
    assert!(!asks_to_delete(&mut v));
    // A new listing drops a pending question.
    run(&mut v, &[key(Key::Delete)]);
    v.set_rows(patch_rows());
    assert!(!asks_to_delete(&mut v));
}

#[test]
fn delete_is_not_offered_for_projects_devices_audio_or_items_outside_the_library() {
    let mut v = library_view(LibrarySection::Patches, patch_rows());
    // Row 3 is the project.
    click(&mut v, 3);
    assert!(run(&mut v, &[key(Key::Delete)]).is_empty());
    assert!(!asks_to_delete(&mut v));
    run(&mut v, &[right(row_pt(3))]);
    assert!(!paint(&mut v).texts().contains(&"Delete..."));
    run(&mut v, &[key(Key::Escape)]);
    // A device row and an audio file.
    let mut rows = vec![device_row("atomik.poly", "Poly Synth", "INSTRUMENT")];
    rows.push(audio("kick.wav"));
    v.set_rows(rows);
    for row in 0..2 {
        click(&mut v, row);
        run(&mut v, &[key(Key::Delete)]);
        assert!(!asks_to_delete(&mut v), "row {row}");
    }
    // An item beyond the library folder.
    v.set_rows(patch_rows());
    v.set_library_folder(Some(PathBuf::from("/elsewhere")));
    click(&mut v, 1);
    run(&mut v, &[key(Key::Delete)]);
    assert!(!asks_to_delete(&mut v));
    // Dropping the library folder while a question is open closes it.
    v.set_library_folder(Some(PathBuf::from("/lib")));
    click(&mut v, 1);
    run(&mut v, &[key(Key::Delete)]);
    assert!(asks_to_delete(&mut v));
    v.set_library_folder(Some(PathBuf::from("/elsewhere")));
    assert!(!asks_to_delete(&mut v));
}
