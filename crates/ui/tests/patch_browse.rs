//! The file browser aimed at a device (`set_patch_target`): the band that names the device, the
//! list that keeps folders and the patches for the device's type, the audition on select, and
//! what Enter, a double-click and Escape ask for.

use atomik_library::{AudioFormat, AudioInfo, FileKind, FileRow, ItemInfo};
use atomik_ui::kurbo::{Point, Rect, Size};
use atomik_ui::{
    BrowseAction, DisplayList, FileBrowserView, Key, Modifiers, PointerButton, Theme, UiAction,
    UiEvent, action::Place,
};
use std::path::PathBuf;

const SYNTH: &str = "atomik.poly-synth";
const DELAY: &str = "atomik.stereo-delay";

// A 300 x 600 panel with the band: banner 0..16, header 16..50, tree 50..(50 + 0.4 * 550),
// then the splitter, the path bar and the column header (6 + 22 + 20) before the rows.
const BANNER: f64 = 16.0;
const LIST_Y: f64 = BANNER + 34.0 + 550.0 * 0.4 + 6.0 + 22.0 + 20.0;

fn row_pt(i: usize) -> Point {
    Point::new(80.0, LIST_Y + 22.0 * i as f64 + 11.0)
}

fn row(name: &str, kind: FileKind, device_type: Option<&str>) -> FileRow {
    FileRow {
        path: PathBuf::from(format!("/lib/{name}")),
        name: name.to_string(),
        kind,
        size: 100,
        info: matches!(kind, FileKind::Audio(_)).then_some(AudioInfo {
            sample_rate: 44100,
            channels: 2,
            frames: Some(100),
        }),
        item: device_type.map(|t| ItemInfo {
            device_type: t.to_string(),
            ..ItemInfo::default()
        }),
        favorite: false,
        tags: Vec::new(),
        author: String::new(),
        categories: Vec::new(),
    }
}

fn rows() -> Vec<FileRow> {
    vec![
        row("Warm Pad.atomikpatch", FileKind::Patch, Some(SYNTH)),
        row("Echo.atomikpatch", FileKind::Patch, Some(DELAY)),
        row("Kit.atomikpatch", FileKind::Patch, Some("")),
        row("Unknown.atomikpatch", FileKind::Patch, None),
        row("kick.wav", FileKind::Audio(AudioFormat::Wav), None),
        row("more", FileKind::Folder, None),
    ]
}

fn aimed() -> FileBrowserView {
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    v.set_tree_fraction(0.4);
    v.set_focused(true);
    v.set_location(Place::Folder(PathBuf::from("/lib")));
    v.set_rows(rows());
    v.set_patch_target(Some(("Lead".to_string(), SYNTH.to_string())));
    v.handle(&UiEvent::Resize(Size::new(300.0, 600.0)));
    v
}

fn texts(v: &mut FileBrowserView) -> Vec<String> {
    let mut dl = DisplayList::new();
    v.paint(&mut dl);
    dl.texts().iter().map(|t| (*t).to_string()).collect()
}

fn has(texts: &[String], what: &str) -> bool {
    texts.iter().any(|t| t.contains(what))
}

fn key(k: Key) -> UiEvent {
    UiEvent::Key {
        key: k,
        modifiers: Modifiers::NONE,
        pressed: true,
    }
}

fn down(pos: Point, clicks: u8) -> UiEvent {
    UiEvent::PointerDown {
        pos,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
        clicks,
    }
}

fn browse(actions: Vec<UiAction>) -> Vec<BrowseAction> {
    actions
        .into_iter()
        .filter_map(|a| match a {
            UiAction::Browse(BrowseAction::RequestInfo(_)) => None,
            UiAction::Browse(b) => Some(b),
            other => panic!("unexpected action {other:?}"),
        })
        .collect()
}

#[test]
fn a_band_names_the_device_and_the_list_keeps_folders_and_the_patches_for_its_type() {
    let mut v = aimed();
    assert_eq!(v.patch_target(), Some(SYNTH));
    let t = texts(&mut v);
    assert!(has(&t, "PATCHES FOR LEAD"), "{t:?}");
    assert!(has(&t, "Warm Pad"), "{t:?}");
    assert!(
        !has(&t, "Unknown"),
        "a patch not read yet waits for its type: {t:?}"
    );
    assert!(
        !has(&t, ".atomikpatch"),
        "patches show without their extension: {t:?}"
    );
    assert!(has(&t, "more"), "folders stay: {t:?}");
    assert!(
        !has(&t, "Echo"),
        "a patch for another type is hidden: {t:?}"
    );
    assert!(
        !has(&t, "Kit"),
        "a patch of several devices is hidden: {t:?}"
    );
    assert!(!has(&t, "kick"), "audio is hidden: {t:?}");

    // The probe of the unknown patch says it is for another type: it stays hidden; for this
    // type, it shows.
    let info = |t: &str| {
        vec![(
            PathBuf::from("/lib/Unknown.atomikpatch"),
            ItemInfo {
                device_type: t.to_string(),
                ..ItemInfo::default()
            },
        )]
    };
    v.patch_item_info(&info(DELAY));
    assert!(!has(&texts(&mut v), "Unknown"));
    v.patch_item_info(&info(SYNTH));
    assert!(has(&texts(&mut v), "Unknown"));

    // Released, everything is listed again and the band is gone.
    v.set_patch_target(None);
    let t = texts(&mut v);
    assert!(has(&t, "Echo") && has(&t, "kick"), "{t:?}");
    assert!(!has(&t, "PATCHES FOR"));
}

#[test]
fn selecting_a_patch_auditions_it_and_opening_it_loads_it() {
    let mut v = aimed();
    // A click on the patch row.
    let mut warm = None;
    for i in 0..4 {
        let acts = browse(v.handle(&down(row_pt(i), 1)));
        if let [BrowseAction::Audition(p)] = acts.as_slice()
            && p.ends_with("Warm Pad.atomikpatch")
        {
            warm = Some(i);
            break;
        }
    }
    let i = warm.expect("a click on the patch auditions it");
    // A double-click opens it.
    let acts = browse(v.handle(&down(row_pt(i), 2)));
    assert!(
        matches!(acts.as_slice(), [BrowseAction::Load(p)] if p.ends_with("Warm Pad.atomikpatch")),
        "{acts:?}"
    );
    // Enter on the cursor row opens it too.
    let acts = browse(v.handle(&key(Key::Enter)));
    assert!(
        matches!(acts.as_slice(), [BrowseAction::Load(p)] if p.ends_with("Warm Pad.atomikpatch")),
        "{acts:?}"
    );
}

#[test]
fn the_arrow_keys_audition_each_patch_they_reach() {
    let mut v = aimed();
    let mut heard = Vec::new();
    for _ in 0..3 {
        for a in browse(v.handle(&key(Key::Down))) {
            if let BrowseAction::Audition(p) = a {
                heard.push(p);
            }
        }
    }
    heard.dedup();
    assert_eq!(
        heard,
        vec![PathBuf::from("/lib/Warm Pad.atomikpatch")],
        "each patch row of the type, no folder"
    );
}

#[test]
fn escape_cancels_the_audition_and_stops_the_preview_without_a_target() {
    let mut v = aimed();
    assert_eq!(
        browse(v.handle(&key(Key::Escape))),
        vec![BrowseAction::Cancel]
    );
    v.set_patch_target(None);
    assert_eq!(
        browse(v.handle(&key(Key::Escape))),
        vec![BrowseAction::StopPreview]
    );
    // Without a target a patch row does not audition.
    let acts = browse(v.handle(&key(Key::Down)));
    assert!(
        !acts.iter().any(|a| matches!(a, BrowseAction::Audition(_))),
        "{acts:?}"
    );
}

fn preset_row(id: &str, name: &str, group: &str) -> FileRow {
    FileRow {
        path: atomik_library::preset_uri("lead", id),
        name: name.to_string(),
        kind: FileKind::Preset,
        size: 0,
        info: None,
        item: Some(ItemInfo {
            detail: group.to_string(),
            category: "PRESET".to_string(),
            ..ItemInfo::default()
        }),
        favorite: false,
        tags: Vec::new(),
        author: String::new(),
        categories: Vec::new(),
    }
}

fn with_presets() -> FileBrowserView {
    let mut v = aimed();
    let mut all = vec![
        preset_row("a", "Init", "Factory"),
        preset_row("b", "Warm", "Factory"),
    ];
    all.extend(rows());
    v.set_rows(all);
    v.handle(&UiEvent::Resize(Size::new(300.0, 600.0)));
    v
}

#[test]
fn a_plugins_presets_are_listed_next_to_its_patches_and_load_on_double_click_or_enter() {
    let mut v = with_presets();
    let t = texts(&mut v);
    assert!(has(&t, "Init") && has(&t, "Warm"), "{t:?}");
    assert!(
        has(&t, "Factory"),
        "the group shows in the detail column: {t:?}"
    );
    assert!(has(&t, "Warm Pad"), "the patches stay: {t:?}");

    // The folder comes first, then the rows by name: Init, Warm, Warm Pad (Unknown waits).
    // A single click only selects: a preset is not auditioned as a patch.
    let acts = browse(v.handle(&down(row_pt(2), 1)));
    assert!(
        !acts.iter().any(|a| matches!(a, BrowseAction::Audition(_))),
        "{acts:?}"
    );
    let uri = atomik_library::preset_uri("lead", "b");
    assert_eq!(
        browse(v.handle(&down(row_pt(2), 2))),
        vec![BrowseAction::Load(uri.clone())]
    );
    assert_eq!(
        browse(v.handle(&key(Key::Enter))),
        vec![BrowseAction::Load(uri)]
    );
}

#[test]
fn a_preset_row_has_no_drag_no_star_and_a_menu_with_load_only() {
    let mut v = with_presets();
    let at = row_pt(1);
    v.handle(&down(at, 1));
    let far = Point::new(at.x + 40.0, at.y);
    let moved = UiEvent::PointerMove {
        pos: far,
        modifiers: Modifiers::NONE,
    };
    assert!(
        browse(v.handle(&moved)).is_empty(),
        "a preset cannot be dragged"
    );
    v.handle(&UiEvent::PointerUp {
        pos: far,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    v.handle(&UiEvent::PointerDown {
        pos: at,
        button: PointerButton::Secondary,
        modifiers: Modifiers::NONE,
        clicks: 1,
    });
    let t = texts(&mut v);
    assert!(has(&t, "Load"), "{t:?}");
    assert!(
        !has(&t, "Toggle favourite") && !has(&t, "Show in Folder") && !has(&t, "New tag"),
        "{t:?}"
    );
}

#[test]
fn every_patch_of_the_list_is_read_so_the_ones_for_other_devices_can_be_hidden() {
    let mut v = FileBrowserView::new(Theme::default());
    v.set_bounds(Rect::new(0.0, 0.0, 300.0, 600.0));
    v.set_tree_fraction(0.4);
    v.set_location(Place::Folder(PathBuf::from("/lib")));
    // Far more patches than rows on screen: none of them is read for the list is not aimed yet.
    v.set_rows(
        (0..120)
            .map(|i| row(&format!("P{i:03}.atomikpatch"), FileKind::Patch, None))
            .collect(),
    );
    v.set_patch_target(Some(("Lead".to_string(), SYNTH.to_string())));
    let asked: Vec<PathBuf> = v
        .handle(&UiEvent::Resize(Size::new(300.0, 600.0)))
        .into_iter()
        .flat_map(|a| match a {
            UiAction::Browse(BrowseAction::RequestInfo(p)) => p,
            _ => Vec::new(),
        })
        .collect();
    assert_eq!(
        asked.len(),
        120,
        "all the patches are read, not the visible ones"
    );
}

#[test]
fn the_factory_list_for_a_device_hides_the_sample_folders_and_the_extensions() {
    let mut v = aimed();
    v.set_location(Place::Factory(atomik_library::LibrarySection::Patches));
    let t = texts(&mut v);
    assert!(has(&t, "Warm Pad"), "{t:?}");
    assert!(
        !has(&t, "more"),
        "the kits' sample folders are noise: {t:?}"
    );
    assert!(!has(&t, "atomikpatch"), "{t:?}");
}
