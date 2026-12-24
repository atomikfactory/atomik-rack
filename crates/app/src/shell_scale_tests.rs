//! Scales, fold and chords in the shell: the piano roll's context menus with their submenus (the
//! check marks, choosing an item runs its command), the scale bar menus, the keys, the saved
//! window state, and one undo step per edit.

use super::*;
use crate::session::NullBackend;
use atomik_model::ClipId;
use atomik_model::theory::{ChordKind, Scale, ScaleKind};
use atomik_ui::PointerButton;
use atomik_ui::chord_edit::{ArpPattern, Stamp};
use atomik_ui::key_rows::Fold;
use atomik_ui::keymap::script::event_for;
use atomik_ui::piano_roll::ScaleBarField;

fn make(path: Option<PathBuf>) -> Shell<NullBackend> {
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(Os::Windows),
            profile: None,
            in_window_menu: true,
            settings_path: None,
            ui_state_path: path,
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1200.0, 900.0)));
    s
}

/// A shell with the demo project and its first note clip open in the piano roll.
fn roll_shell(path: Option<PathBuf>) -> (Shell<NullBackend>, ClipId) {
    let mut s = make(path);
    s.core_mut()
        .open_str(include_str!("../../../examples/projects/demo.atomik"), None)
        .unwrap();
    s.execute(AppCommand::TogglePianoRoll);
    let id = s
        .core()
        .piano_roll_clip()
        .expect("the piano roll opened on a note clip");
    s.set_focus(Pane::PianoRoll);
    (s, id)
}

fn tap(s: &mut Shell<NullBackend>, chord: &str) {
    for pressed in [true, false] {
        let (key, modifiers) = event_for(Os::Windows, chord).unwrap();
        s.handle(&UiEvent::Key {
            key,
            modifiers,
            pressed,
        });
    }
}

fn mouse(s: &mut Shell<NullBackend>, at: Point, button: PointerButton) {
    s.handle(&UiEvent::PointerDown {
        pos: at,
        button,
        modifiers: Modifiers::NONE,
        clicks: 1,
    });
    s.handle(&UiEvent::PointerUp {
        pos: at,
        button,
        modifiers: Modifiers::NONE,
    });
}

fn hover(s: &mut Shell<NullBackend>, at: Point) {
    s.handle(&UiEvent::PointerMove {
        pos: at,
        modifiers: Modifiers::NONE,
    });
}

/// An empty spot of the grid, far to the right of every note.
fn empty_spot(s: &Shell<NullBackend>) -> Point {
    let roll = s.core().piano_roll();
    let b = roll.bounds();
    Point::new(b.x1 - 40.0, roll.ruler_y() + 60.0)
}

fn scale_of(s: &Shell<NullBackend>, id: ClipId) -> Option<Scale> {
    s.core().doc().song.clip(id).unwrap().2.scale
}

fn labels(s: &Shell<NullBackend>) -> Vec<String> {
    s.context_menu()
        .unwrap()
        .entries()
        .iter()
        .filter_map(|e| match e {
            atomik_ui::context_menu::Entry::Item(i) => Some(i.label.clone()),
            atomik_ui::context_menu::Entry::Submenu(m) => Some(format!("{}>", m.label)),
            atomik_ui::context_menu::Entry::Heading(_)
            | atomik_ui::context_menu::Entry::Separator => None,
        })
        .collect()
}

/// Opens the notes menu and hovers the submenu path, then clicks the item.
fn choose(s: &mut Shell<NullBackend>, path: &[&str], command: &str, arg: &str) {
    pick(s, path, command, (!arg.is_empty()).then_some(arg));
}

fn pick(s: &mut Shell<NullBackend>, path: &[&str], command: &str, arg: Option<&str>) {
    let spot = empty_spot(s);
    mouse(s, spot, PointerButton::Secondary);
    for label in path {
        let at = s.context_menu().unwrap().submenu_center(label).unwrap();
        hover(s, at);
    }
    let m = s.context_menu().unwrap();
    let at = match arg {
        Some(a) => m.item_center_with(command, a),
        None => m.item_center(command),
    }
    .unwrap_or_else(|| panic!("{command} {arg:?}"));
    mouse(s, at, PointerButton::Primary);
    assert!(s.context_menu().is_none(), "choosing closes the menu");
}

#[test]
fn the_notes_menu_has_the_scale_chord_stamp_and_chords_submenus() {
    let (mut s, _) = roll_shell(None);
    let spot = empty_spot(&s);
    mouse(&mut s, spot, PointerButton::Secondary);
    let l = labels(&s);
    for want in ["Scale>", "Chord Stamp>", "Chords>", "Quantize"] {
        assert!(l.iter().any(|x| x == want), "{want} in {l:?}");
    }
}

#[test]
fn choosing_a_scale_from_the_submenus_sets_it_on_the_clip_and_the_checks_follow() {
    let (mut s, id) = roll_shell(None);
    choose(
        &mut s,
        &["Scale", "Scale Type"],
        "editor.set_scale",
        "dorian",
    );
    assert_eq!(scale_of(&s, id), Some(Scale::new(0, ScaleKind::Dorian)));
    // The next menu checks Dorian and the root C.
    let spot = empty_spot(&s);
    mouse(&mut s, spot, PointerButton::Secondary);
    let at = s.context_menu().unwrap().submenu_center("Scale").unwrap();
    hover(&mut s, at);
    let at = s
        .context_menu()
        .unwrap()
        .submenu_center("Scale Type")
        .unwrap();
    hover(&mut s, at);
    let checked: Vec<String> = s
        .context_menu()
        .unwrap()
        .all_items()
        .iter()
        .filter(|i| i.checked == Some(true) && i.command == "editor.set_scale")
        .map(|i| i.label.clone())
        .collect();
    assert_eq!(checked, ["Dorian"]);
    s.close_context_menu();
    // The root from its submenu.
    choose(&mut s, &["Scale", "Root"], "editor.set_scale_root", "d");
    assert_eq!(scale_of(&s, id), Some(Scale::new(2, ScaleKind::Dorian)));
    // Chromatic clears it.
    choose(
        &mut s,
        &["Scale", "Scale Type"],
        "editor.set_scale",
        "chromatic",
    );
    assert_eq!(scale_of(&s, id), None);
}

#[test]
fn a_scale_change_is_one_undo_step() {
    let (mut s, id) = roll_shell(None);
    choose(
        &mut s,
        &["Scale", "Scale Type"],
        "editor.set_scale",
        "blues",
    );
    assert!(scale_of(&s, id).is_some());
    tap(&mut s, "Cmd+Z");
    assert_eq!(scale_of(&s, id), None);
}

#[test]
fn the_scale_bar_fields_open_their_menus_and_choosing_runs_the_command() {
    let (mut s, id) = roll_shell(None);
    // The scale list.
    let at = s.core().piano_roll().scale_bar_center(ScaleBarField::Kind);
    mouse(&mut s, at, PointerButton::Primary);
    let m = s.context_menu().expect("the scale menu");
    assert_eq!(m.items().count(), ScaleKind::ALL.len());
    let pick = m
        .item_center_with("editor.set_scale", "natural_minor")
        .unwrap();
    mouse(&mut s, pick, PointerButton::Primary);
    assert_eq!(
        scale_of(&s, id),
        Some(Scale::new(0, ScaleKind::NaturalMinor))
    );
    // The root list: twelve notes, then A.
    let at = s.core().piano_roll().scale_bar_center(ScaleBarField::Root);
    mouse(&mut s, at, PointerButton::Primary);
    let m = s.context_menu().expect("the root menu");
    assert_eq!(m.items().count(), 12);
    let pick = m.item_center_with("editor.set_scale_root", "a").unwrap();
    mouse(&mut s, pick, PointerButton::Primary);
    assert_eq!(
        scale_of(&s, id),
        Some(Scale::new(9, ScaleKind::NaturalMinor))
    );
    // The chord list.
    let at = s.core().piano_roll().scale_bar_center(ScaleBarField::Chord);
    mouse(&mut s, at, PointerButton::Primary);
    let m = s.context_menu().expect("the chord menu");
    assert!(m.items().count() >= 22, "none and every chord");
    let pick = m.item_center_with("editor.set_chord", "sus4").unwrap();
    mouse(&mut s, pick, PointerButton::Primary);
    assert_eq!(s.core().piano_roll().stamp(), Stamp::Chord(ChordKind::Sus4));
    // Detect from the bar.
    let at = s
        .core()
        .piano_roll()
        .scale_bar_center(ScaleBarField::Detect);
    mouse(&mut s, at, PointerButton::Primary);
    assert!(scale_of(&s, id).is_some());
}

#[test]
fn the_chord_stamp_chords_and_options_submenus_set_their_state() {
    let (mut s, _) = roll_shell(None);
    choose(&mut s, &["Chord Stamp"], "editor.set_chord", "maj7");
    assert_eq!(
        s.core().piano_roll().stamp(),
        Stamp::Chord(ChordKind::MajorSeventh)
    );
    choose(
        &mut s,
        &["Chord Stamp", "Inversion"],
        "editor.set_chord_inversion",
        "2",
    );
    assert_eq!(s.core().piano_roll().inversion(), 2);
    choose(
        &mut s,
        &["Chords", "Arpeggio Pattern"],
        "editor.set_arp_pattern",
        "up_down",
    );
    choose(
        &mut s,
        &["Chords", "Arpeggio Gate"],
        "editor.set_arp_gate",
        "75",
    );
    choose(
        &mut s,
        &["Chords", "Arpeggio Octaves"],
        "editor.set_arp_octaves",
        "3",
    );
    choose(
        &mut s,
        &["Chords", "Strum Amount"],
        "editor.set_strum_amount",
        "16",
    );
    choose(
        &mut s,
        &["Chords", "Strum Direction"],
        "editor.set_strum_direction",
        "down",
    );
    let t = s.core().piano_roll().tools();
    assert_eq!(t.arp.gate_percent, 75);
    assert_eq!(t.arp.octaves, 3);
    assert_eq!(t.strum.ticks, 3840);
    assert_eq!(
        t.strum.direction,
        atomik_ui::chord_edit::StrumDirection::Down
    );
}

#[test]
fn chordify_from_the_menu_is_one_undo_step() {
    let (mut s, id) = roll_shell(None);
    choose(&mut s, &["Chord Stamp"], "editor.set_chord", "major");
    s.core_mut().piano_roll_mut().set_selected_notes(&[0]);
    let count = |s: &Shell<NullBackend>| match &s.core().doc().song.clip(id).unwrap().2.content {
        atomik_model::ClipContent::Notes(n) => n.len(),
        _ => 0,
    };
    let before = count(&s);
    choose(&mut s, &["Chords"], "editor.chordify", "");
    assert_eq!(count(&s), before + 2, "a triad out of one note");
    tap(&mut s, "Cmd+Z");
    assert_eq!(count(&s), before, "one undo step");
}

#[test]
fn the_keys_toggle_snap_to_scale_and_fold_and_the_window_state_is_saved() {
    let dir = std::env::temp_dir().join(format!("atomik-scale-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ui-state.json");
    let _ = std::fs::remove_file(&path);
    let (mut s, id) = roll_shell(Some(path.clone()));
    assert!(!s.core().piano_roll().snap_to_scale());
    tap(&mut s, "Shift+S");
    assert!(s.core().piano_roll().snap_to_scale());
    assert!(s.ui_state().piano_roll_snap_scale);
    // No scale yet: the fold key folds to the used notes.
    tap(&mut s, "Shift+F");
    assert_eq!(s.core().piano_roll().fold(), Fold::Used);
    tap(&mut s, "Shift+F");
    assert_eq!(s.core().piano_roll().fold(), Fold::Off);
    choose(
        &mut s,
        &["Scale", "Scale Type"],
        "editor.set_scale",
        "major",
    );
    tap(&mut s, "Shift+F");
    assert_eq!(s.core().piano_roll().fold(), Fold::Scale);
    assert_eq!(s.ui_state().piano_roll_fold, Fold::Scale);
    s.flush_ui_state();
    let saved = crate::ui_state::UiState::load(&path);
    assert!(saved.piano_roll_snap_scale && saved.piano_roll_fold == Fold::Scale);
    // A new shell reads them back.
    let (s2, _) = roll_shell(Some(path.clone()));
    assert!(s2.core().piano_roll().snap_to_scale());
    assert_eq!(s2.core().piano_roll().fold(), Fold::Scale);
    let _ = id;
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_chordify_key_builds_the_stamp_chord_on_the_selection() {
    let (mut s, id) = roll_shell(None);
    let count = |s: &Shell<NullBackend>| match &s.core().doc().song.clip(id).unwrap().2.content {
        atomik_model::ClipContent::Notes(n) => n.len(),
        _ => 0,
    };
    let before = count(&s);
    s.core_mut().piano_roll_mut().set_selected_notes(&[0]);
    // No stamp: nothing happens.
    tap(&mut s, "Shift+C");
    assert_eq!(count(&s), before);
    choose(&mut s, &["Chord Stamp"], "editor.set_chord", "major");
    s.core_mut().piano_roll_mut().set_selected_notes(&[0]);
    tap(&mut s, "Shift+C");
    assert_eq!(count(&s), before + 2, "a triad out of one note");
    tap(&mut s, "Cmd+Z");
    assert_eq!(count(&s), before, "one undo step");
}

fn golden(name: &str, menu: &atomik_ui::context_menu::ContextMenu) {
    golden_in("tests/golden", name, menu);
}

/// The golden of `menu` under `dir` (the French ones are in `tests/golden/fr`).
fn golden_in(dir: &str, name: &str, menu: &atomik_ui::context_menu::ContextMenu) {
    let mut list = atomik_ui::DisplayList::new();
    menu.paint(&mut list, &atomik_ui::Theme::dark());
    let actual = list.to_json();
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(dir)
        .join(format!("{name}_1x.json"));
    if std::env::var_os("ATOMIK_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &actual).unwrap();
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
    assert!(
        expected == actual,
        "{} differs (regenerate with ATOMIK_UPDATE_GOLDEN=1)",
        path.display()
    );
}

#[test]
fn the_notes_menu_with_the_scale_submenus_open_matches_golden() {
    let (mut s, _) = roll_shell(None);
    let spot = empty_spot(&s);
    mouse(&mut s, spot, PointerButton::Secondary);
    for label in ["Scale", "Scale Type"] {
        let at = s.context_menu().unwrap().submenu_center(label).unwrap();
        hover(&mut s, at);
    }
    assert_eq!(
        s.context_menu().unwrap().open_path(),
        ["Scale", "Scale Type"]
    );
    golden("piano_roll_context_menu_scale", s.context_menu().unwrap());
}

#[test]
fn the_scale_menu_has_a_follow_song_key_check_in_english_and_french() {
    for (lang, dir) in [
        (atomik_ui::Lang::English, "tests/golden"),
        (atomik_ui::Lang::French, "tests/golden/fr"),
    ] {
        atomik_ui::i18n::with_language(lang, || {
            let (mut s, _) = roll_shell(None);
            let spot = empty_spot(&s);
            mouse(&mut s, spot, PointerButton::Secondary);
            let menu = s.context_menu().unwrap();
            let at = menu
                .submenu_center("Scale")
                .or_else(|| menu.submenu_center("Gamme"))
                .unwrap();
            hover(&mut s, at);
            golden_in(
                dir,
                "piano_roll_context_menu_follow_key",
                s.context_menu().unwrap(),
            );
        });
    }
}

#[test]
fn the_cursor_follows_the_piano_roll_and_goes_back_to_the_arrow_elsewhere() {
    let (mut s, _) = roll_shell(None);
    assert_eq!(s.cursor(), CursorHint::Default);
    let r = s.core().piano_roll().note_rect(0).expect("a note");
    let edge = atomik_ui::kurbo::Point::new(r.x1 - 2.0, r.center().y);
    s.handle(&UiEvent::PointerMove {
        pos: edge,
        modifiers: Modifiers::NONE,
    });
    assert_eq!(s.cursor(), CursorHint::ResizeHorizontal);
    let body = r.center();
    s.handle(&UiEvent::PointerMove {
        pos: body,
        modifiers: Modifiers::NONE,
    });
    assert_eq!(s.cursor(), CursorHint::Move);
    // Over another pane the roll gets a PointerLeave and the arrow comes back.
    s.handle(&UiEvent::PointerMove {
        pos: atomik_ui::kurbo::Point::new(5.0, 5.0),
        modifiers: Modifiers::NONE,
    });
    assert_eq!(s.cursor(), CursorHint::Default);
}

fn press_key(s: &mut Shell<NullBackend>, key: Key) {
    for pressed in [true, false] {
        s.handle(&UiEvent::Key {
            key: key.clone(),
            modifiers: Modifiers::NONE,
            pressed,
        });
    }
}

/// Presses Down until the innermost open panel highlights `label`.
fn down_to(s: &mut Shell<NullBackend>, label: &str) {
    for _ in 0..40 {
        if s.context_menu().unwrap().highlighted() == Some(label) {
            return;
        }
        press_key(s, Key::Down);
    }
    panic!("{label} not reached by Down");
}

#[test]
fn the_arpeggio_submenu_is_reachable_with_a_straight_pointer_path_across_the_parent_rows() {
    let (mut s, _) = roll_shell(None);
    let spot = empty_spot(&s);
    mouse(&mut s, spot, PointerButton::Secondary);
    let chords = s.context_menu().unwrap().submenu_center("Chords").unwrap();
    hover(&mut s, chords);
    let arp = s
        .context_menu()
        .unwrap()
        .submenu_center("Arpeggio Pattern")
        .unwrap();
    // The straight path from the "Chords" row to the arpeggio row crosses rows of the parent
    // menu (it ends in the submenu, which sits beside the parent panel).
    let parent = s.context_menu().unwrap().row_rects();
    let crossed = (1..=40)
        .map(|i| chords.lerp(arp, f64::from(i) / 40.0))
        .any(|p| {
            let row = parent.iter().position(|r| r.contains(p));
            row.is_some() && !parent[row.unwrap()].contains(chords)
        });
    assert!(crossed, "the path must cross another row of the parent");
    let mut t = 10.0;
    // Slowly: 50 ms per move, so the delay alone would not hold the submenu.
    for i in 1..=40 {
        hover(&mut s, chords.lerp(arp, f64::from(i) / 40.0));
        t += 0.05;
        s.frame_at(t);
        let open = s.context_menu().unwrap().open_path();
        assert_eq!(open.first(), Some(&"Chords"), "step {i}: {open:?}");
    }
    hover(&mut s, arp);
    s.frame_at(t + 1.0);
    assert_eq!(
        s.context_menu().unwrap().open_path(),
        ["Chords", "Arpeggio Pattern"]
    );
    let down = s
        .context_menu()
        .unwrap()
        .item_center_with("editor.set_arp_pattern", "down")
        .unwrap();
    mouse(&mut s, down, PointerButton::Primary);
    assert_eq!(s.core().piano_roll().tools().arp.pattern, ArpPattern::Down);
}

#[test]
fn the_arpeggio_submenu_is_reachable_with_the_keys_and_the_keys_do_not_reach_the_transport() {
    let (mut s, _) = roll_shell(None);
    let spot = empty_spot(&s);
    mouse(&mut s, spot, PointerButton::Secondary);
    // Space with the menu open is not play, and Escape closes only the innermost submenu.
    press_key(&mut s, Key::Space);
    assert!(!s.core().is_playing(), "Space is not the transport's now");
    assert!(s.context_menu().is_some());
    down_to(&mut s, "Chords");
    press_key(&mut s, Key::Right);
    down_to(&mut s, "Arpeggio Pattern");
    press_key(&mut s, Key::Right);
    assert_eq!(
        s.context_menu().unwrap().open_path(),
        ["Chords", "Arpeggio Pattern"]
    );
    assert_eq!(s.context_menu().unwrap().highlighted(), Some("Up"));
    press_key(&mut s, Key::Escape);
    assert_eq!(s.context_menu().unwrap().open_path(), ["Chords"]);
    press_key(&mut s, Key::Right);
    press_key(&mut s, Key::Down);
    assert_eq!(s.context_menu().unwrap().highlighted(), Some("Down"));
    press_key(&mut s, Key::Enter);
    assert!(s.context_menu().is_none(), "Enter chose it");
    assert_eq!(s.core().piano_roll().tools().arp.pattern, ArpPattern::Down);
    assert!(!s.core().is_playing());
    // Escape at the root closes the menu.
    mouse(&mut s, spot, PointerButton::Secondary);
    press_key(&mut s, Key::Escape);
    assert!(s.context_menu().is_none());
}

#[test]
fn keys_in_an_open_menu_bar_move_between_menus_and_do_not_start_playback() {
    let (mut s, _) = roll_shell(None);
    let titles = MenuBar::title_rects(&s.menu_model());
    mouse(&mut s, titles[0].center(), PointerButton::Primary);
    assert_eq!(s.menubar.as_ref().unwrap().open_menu(), Some(0));
    press_key(&mut s, Key::Space);
    assert!(!s.core().is_playing(), "Space with a menu open is not play");
    press_key(&mut s, Key::Right);
    assert_eq!(s.menubar.as_ref().unwrap().open_menu(), Some(1));
    press_key(&mut s, Key::Escape);
    assert!(!s.menubar.as_ref().unwrap().is_open());
}

#[test]
fn the_snap_settings_are_saved_and_the_next_session_starts_with_them() {
    use atomik_ui::SnapMode;
    use atomik_ui::timeline::Snap;
    let dir = std::env::temp_dir().join(format!("atomik-snap-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ui-state.json");
    let _ = std::fs::remove_file(&path);
    let (mut s, _) = roll_shell(Some(path.clone()));
    assert_eq!(
        s.core().arrangement().snap(),
        Snap::Sixteenth,
        "the default"
    );
    s.core_mut().arrangement_mut().set_snap(Snap::Eighth);
    s.core_mut().piano_roll_mut().set_snap(Snap::ThirtySecond);
    s.core_mut()
        .piano_roll_mut()
        .set_snap_mode(SnapMode::Relative);
    // Any event runs the save check.
    tap(&mut s, "Shift+F");
    tap(&mut s, "Shift+F");
    assert_eq!(s.ui_state().arrangement_snap, Snap::Eighth);
    assert_eq!(s.ui_state().piano_roll_snap, Snap::ThirtySecond);
    assert_eq!(s.ui_state().snap_mode, SnapMode::Relative);
    assert_eq!(
        s.core().arrangement().snap_mode(),
        SnapMode::Relative,
        "the two views share the mode"
    );
    s.flush_ui_state();
    let saved = crate::ui_state::UiState::load(&path);
    assert_eq!(saved.arrangement_snap, Snap::Eighth);
    let (s2, _) = roll_shell(Some(path.clone()));
    assert_eq!(s2.core().arrangement().snap(), Snap::Eighth);
    assert_eq!(s2.core().piano_roll().snap(), Snap::ThirtySecond);
    assert_eq!(s2.core().piano_roll().snap_mode(), SnapMode::Relative);
    assert_eq!(s2.core().arrangement().snap_mode(), SnapMode::Relative);
    // An older file has none of the keys and keeps the defaults.
    let old = crate::ui_state::UiState::default();
    assert_eq!(old.arrangement_snap, Snap::Sixteenth);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_notes_menu_turns_note_audition_off_and_the_choice_is_kept() {
    let dir = std::env::temp_dir().join(format!("atomik-audition-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ui-state.json");
    let _ = std::fs::remove_file(&path);
    let (mut s, _) = roll_shell(Some(path.clone()));
    assert!(s.core().piano_roll().note_audition_on());
    choose(&mut s, &[], "editor.audition_toggle", "");
    assert!(!s.core().piano_roll().note_audition_on());
    assert!(!s.ui_state().piano_roll_audition);
    s.flush_ui_state();
    let (mut s2, _) = roll_shell(Some(path.clone()));
    assert!(
        !s2.core().piano_roll().note_audition_on(),
        "kept for the next session"
    );
    // The menu shows it checked off, and choosing again turns it back on.
    choose(&mut s2, &[], "editor.audition_toggle", "");
    assert!(s2.core().piano_roll().note_audition_on());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_inspector_fade_unit_is_kept_between_sessions() {
    use atomik_ui::FadeUnit;
    let dir = std::env::temp_dir().join(format!("atomik-fade-unit-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ui-state.json");
    let _ = std::fs::remove_file(&path);
    let (mut s, _) = roll_shell(Some(path.clone()));
    assert_eq!(s.core().transport_bar().fade_unit(), FadeUnit::Ms);
    s.core_mut()
        .transport_bar_mut()
        .set_fade_unit(FadeUnit::Ticks);
    // Any event runs the save check.
    tap(&mut s, "Shift+F");
    tap(&mut s, "Shift+F");
    s.flush_ui_state();
    assert_eq!(
        crate::ui_state::UiState::load(&path).fade_unit,
        FadeUnit::Ticks
    );
    let (s2, _) = roll_shell(Some(path.clone()));
    assert_eq!(s2.core().transport_bar().fade_unit(), FadeUnit::Ticks);
    // An older file has no key and shows milliseconds.
    std::fs::write(&path, r#"{"rack_split": 0.4}"#).unwrap();
    assert_eq!(
        crate::ui_state::UiState::load(&path).fade_unit,
        FadeUnit::Ms
    );
    let _ = std::fs::remove_dir_all(&dir);
}
