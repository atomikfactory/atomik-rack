//! The Keyboard and Workflow tabs of the settings dialog,
//! headless: search, learn, clear, restore, conflicts, profile, roles, export and import,
//! workflow toggles, and the display-list goldens `settings_keyboard_*` and
//! `settings_workflow_*` (regenerate with `ATOMIK_UPDATE_GOLDEN=1`).

use super::*;
use crate::keyboard_tab::Item;
use crate::keymap_store::WorkflowPrefs;
use crate::performance::{Level, Performance};
use atomik_ui::keymap::{
    Chord, Context, KeymapEditor, Mods, Os, Profile, Role, Row, RowKey, Source, UserKeymap,
};
use atomik_ui::{DisplayList, Modifiers};

const VIEW: Size = Size::new(1000.0, 800.0);

fn dialog_for(os: Os, profile: Profile, user: UserKeymap) -> SettingsDialog {
    SettingsDialog::new(AudioSettings::default(), DeviceLists::default()).with_preferences(
        KeymapEditor::new(os, profile, user),
        WorkflowPrefs::default(),
    )
}

fn dialog() -> SettingsDialog {
    dialog_for(Os::Windows, Profile::Standard, UserKeymap::default())
}

fn down(d: &mut SettingsDialog, p: Point) -> DialogOutcome {
    let out = d.handle(
        &UiEvent::PointerDown {
            pos: p,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
            clicks: 1,
        },
        VIEW,
    );
    d.handle(
        &UiEvent::PointerUp {
            pos: p,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        },
        VIEW,
    );
    out
}

fn press(d: &mut SettingsDialog, chord: &str, os: Os) -> DialogOutcome {
    let (key, modifiers) = atomik_ui::keymap::script::event_for(os, chord).unwrap();
    d.handle(
        &UiEvent::Key {
            key,
            modifiers,
            pressed: true,
        },
        VIEW,
    )
}

fn type_text(d: &mut SettingsDialog, text: &str) {
    for c in text.chars() {
        let key = if c == ' ' { Key::Space } else { Key::Char(c) };
        d.handle(
            &UiEvent::Key {
                key,
                modifiers: Modifiers::NONE,
                pressed: true,
            },
            VIEW,
        );
    }
}

fn goto(d: &mut SettingsDialog, tab: Tab) {
    let r = d.tab_strip(VIEW).iter().find(|(_, t)| *t == tab).unwrap().0;
    down(d, r.center());
    assert_eq!(d.tab(), tab);
}

fn kb(d: &SettingsDialog) -> KeyboardLayout {
    d.keyboard_layout(VIEW).unwrap()
}

/// The chord chip of a row (by command id and slot index): the search brings the row into view.
fn chip(d: &mut SettingsDialog, command: &str, slot: usize) -> Point {
    d.keyboard_search(command);
    let l = kb(d);
    let row = l
        .items
        .iter()
        .find_map(|i| match i {
            Item::Row { row, chips, .. } if row.key.command == command => Some(chips),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no row {command}"));
    row[slot].rect.center()
}

fn row_chords(d: &SettingsDialog, command: &str) -> Vec<String> {
    d.keyboard()
        .unwrap()
        .editor()
        .rows("")
        .into_iter()
        .find(|r| r.key.command == command)
        .unwrap()
        .chords
        .iter()
        .map(|c| c.to_string())
        .collect()
}

fn scroll_to_end(d: &mut SettingsDialog) {
    let l = kb(d);
    d.handle(
        &UiEvent::Wheel {
            delta: atomik_ui::kurbo::Vec2::new(0.0, -100_000.0),
            pos: l.list.center(),
            modifiers: Modifiers::NONE,
        },
        VIEW,
    );
}

fn button(l: &KeyboardLayout, which: &str) -> Point {
    let c = l.conflict.as_ref().expect("a conflict is shown");
    match which {
        "swap" => c.swap.center(),
        "unassign" => c.unassign.center(),
        _ => c.cancel.center(),
    }
}

// ------------------------------------------------------------------ tabs

#[test]
fn the_tab_strip_exists_only_with_preferences_and_switches_the_tab() {
    let plain = SettingsDialog::new(AudioSettings::default(), DeviceLists::default());
    assert!(
        plain.layout(VIEW).tabs.is_empty(),
        "the audio-only dialog is as before"
    );
    assert!(plain.keyboard_layout(VIEW).is_none());
    let mut d = dialog();
    let tabs: Vec<Tab> = d.layout(VIEW).tabs.iter().map(|(_, t)| *t).collect();
    assert_eq!(
        tabs,
        [
            Tab::Audio,
            Tab::Keyboard,
            Tab::Workflow,
            Tab::Interface,
            Tab::Surfaces,
            Tab::Sync,
            Tab::Video,
            Tab::Backup,
            Tab::Camera,
            Tab::Themes,
            Tab::Assistant
        ]
    );
    assert_eq!(d.tab(), Tab::Audio);
    goto(&mut d, Tab::Keyboard);
    goto(&mut d, Tab::Workflow);
    goto(&mut d, Tab::Audio);
}

#[test]
fn the_audio_tab_is_the_same_with_and_without_preferences() {
    let plain = SettingsDialog::new(AudioSettings::default(), DeviceLists::default());
    let with = dialog();
    let (a, b) = (plain.layout(VIEW), with.layout(VIEW));
    // The same rows in the same order; with the preferences they sit right of the sidebar.
    let rows = |l: &DialogLayout| -> Vec<(String, Choice)> {
        l.options
            .iter()
            .map(|(_, t, c)| (t.clone(), c.clone()))
            .collect()
    };
    assert_eq!(rows(&a), rows(&b));
    assert!(b.panel.x0 >= with.frame(VIEW).x0 + crate::settings_dialog::SIDEBAR - 0.5);
    assert!(
        plain.tab_strip(VIEW).is_empty(),
        "no sidebar without the preferences"
    );
    let mut la = DisplayList::new();
    let mut lb = DisplayList::new();
    plain.paint(&mut la, &Theme::dark(), VIEW);
    with.paint(&mut lb, &Theme::dark(), VIEW);
    let strip: Vec<&str> = lb.texts();
    for t in ["Keyboard", "Workflow"] {
        assert!(strip.contains(&t), "{t}");
    }
    for t in la.texts() {
        assert!(lb.texts().contains(&t), "{t} still painted");
    }
}

// ------------------------------------------------------------------ keyboard

#[test]
fn every_command_is_listed_by_area_with_its_chords_for_this_os() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let l = kb(&d);
    let groups: Vec<&str> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Group { title, .. } => Some(title.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        groups,
        [
            "Global",
            "Transport",
            "View",
            "Edit",
            "Rack",
            "Sequencer",
            "Editor",
            "Mixer",
            "Browser",
            "Files",
            "Piano Keys",
            "Create",
            "Tools"
        ]
    );
    let rows: Vec<&Row> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Row { row, .. } => Some(row),
            _ => None,
        })
        .collect();
    assert!(rows.len() > 90);
    let import = rows
        .iter()
        .find(|r| r.key.command == "file.import_audio")
        .unwrap();
    assert_eq!(import.chords[0].menu_text(Os::Windows), "Ctrl+Shift+I");
    // The same list on macOS shows the Mac chord text.
    let mut m = dialog_for(Os::Mac, Profile::Standard, UserKeymap::default());
    goto(&mut m, Tab::Keyboard);
    let mut list = DisplayList::new();
    m.paint(&mut list, &Theme::dark(), VIEW);
    assert!(list.texts().contains(&"Cmd+Opt+I"), "{:?}", list.texts());
}

#[test]
fn searching_split_finds_the_command_and_a_nonsense_query_finds_nothing() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    type_text(&mut d, "split");
    let found: Vec<String> = kb(&d)
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Row { row, .. } => Some(row.key.command.clone()),
            _ => None,
        })
        .collect();
    assert!(
        found.contains(&"sequencer.split_at_playhead".to_string()),
        "{found:?}"
    );
    assert!(found.len() < 10);
    // Esc clears the search first, then closes the dialog.
    assert_eq!(press(&mut d, "Escape", Os::Windows), DialogOutcome::Open);
    assert!(kb(&d).items.len() > 90);
    type_text(&mut d, "zzzzzz");
    assert!(
        !kb(&d).items.iter().any(|i| matches!(i, Item::Row { .. })),
        "nothing matches"
    );
    assert_eq!(press(&mut d, "Escape", Os::Windows), DialogOutcome::Open);
    assert_eq!(press(&mut d, "Escape", Os::Windows), DialogOutcome::Cancel);
}

#[test]
fn rebinding_by_pressing_the_chord_changes_only_that_binding() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let p = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, p);
    assert!(d.keyboard().unwrap().is_learning());
    assert!(
        d.capturing_keys(),
        "the shell passes raw keys while learning"
    );
    press(&mut d, "Cmd+Shift+D", Os::Windows);
    assert!(!d.keyboard().unwrap().is_learning());
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+Shift+D"]);
    let (user, _) = d.preferences().unwrap();
    assert_eq!(
        user.bindings.len(),
        1,
        "only the changed binding is in the diff"
    );
    let json = user.to_json();
    assert!(
        json.contains("edit.duplicate") && json.contains("Cmd+Shift+D"),
        "{json}"
    );
    assert!(
        d.keyboard()
            .unwrap()
            .message()
            .unwrap()
            .contains("Duplicate")
    );
}

#[test]
fn a_numpad_chord_can_be_learned() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let p = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, p);
    d.handle(
        &UiEvent::Key {
            key: Key::Numpad(atomik_ui::NumpadKey::Digit(6)),
            modifiers: Modifiers::SHIFT,
            pressed: true,
        },
        VIEW,
    );
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Shift+Numpad6"]);
}

#[test]
fn escape_aborts_learning_and_backspace_clears_the_slot() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let p = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, p);
    assert_eq!(
        press(&mut d, "Escape", Os::Windows),
        DialogOutcome::Open,
        "Esc aborts, not cancels"
    );
    assert!(!d.keyboard().unwrap().is_learning());
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+D"]);
    down(&mut d, p);
    press(&mut d, "Backspace", Os::Windows);
    assert!(row_chords(&d, "edit.duplicate").is_empty());
    // An unbound command offers a chip to add one.
    let again = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, again);
    press(&mut d, "Cmd+Alt+J", Os::Windows);
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+Alt+J"]);
}

#[test]
fn modifier_only_presses_do_not_end_learning() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let p = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, p);
    d.handle(
        &UiEvent::Key {
            key: Key::Other,
            modifiers: Modifiers::CTRL,
            pressed: true,
        },
        VIEW,
    );
    assert!(d.keyboard().unwrap().is_learning());
}

#[test]
fn a_second_chord_is_added_with_the_empty_chip() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let add = chip(&mut d, "edit.duplicate", 1);
    down(&mut d, add);
    press(&mut d, "Cmd+Alt+D", Os::Windows);
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+D", "Cmd+Alt+D"]);
}

#[test]
fn rebinding_onto_a_used_chord_shows_the_conflict_naming_both_commands() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let p = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, p);
    press(&mut d, "Cmd+C", Os::Windows);
    let l = kb(&d);
    let c = l.conflict.as_ref().expect("conflict shown");
    assert!(
        c.text.contains("Duplicate") && c.text.contains("Copy"),
        "{}",
        c.text
    );
    assert!(c.text.contains("Ctrl+C"), "{}", c.text);
    assert_eq!(
        row_chords(&d, "edit.duplicate"),
        ["Cmd+D"],
        "nothing changed yet"
    );
    let mut list = DisplayList::new();
    d.paint(&mut list, &Theme::dark(), VIEW);
    for t in ["Swap", "Cancel"] {
        assert!(list.texts().contains(&t), "{t}");
    }
    assert!(list.texts().iter().any(|t| t.starts_with("Unassign")));
}

#[test]
fn the_conflict_can_be_settled_by_swap_unassign_or_cancel() {
    let conflict = |d: &mut SettingsDialog| {
        let p = chip(d, "edit.duplicate", 0);
        down(d, p);
        press(d, "Cmd+C", Os::Windows);
    };
    // Swap.
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    conflict(&mut d);
    let b = button(&kb(&d), "swap");
    down(&mut d, b);
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+C"]);
    assert_eq!(row_chords(&d, "edit.copy"), ["Cmd+D"]);
    assert!(kb(&d).conflict.is_none());
    // Unassign the other.
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    conflict(&mut d);
    let b = button(&kb(&d), "unassign");
    down(&mut d, b);
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+C"]);
    assert!(row_chords(&d, "edit.copy").is_empty());
    // Cancel (button and Esc).
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    conflict(&mut d);
    let b = button(&kb(&d), "cancel");
    down(&mut d, b);
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+D"]);
    conflict(&mut d);
    assert_eq!(press(&mut d, "Escape", Os::Windows), DialogOutcome::Open);
    assert!(kb(&d).conflict.is_none());
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+D"]);
}

#[test]
fn a_reserved_chord_is_refused_with_a_message() {
    let mut d = dialog_for(Os::Mac, Profile::Standard, UserKeymap::default());
    goto(&mut d, Tab::Keyboard);
    let p = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, p);
    press(&mut d, "Cmd+Q", Os::Mac);
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+D"]);
    assert!(
        d.keyboard()
            .unwrap()
            .message()
            .unwrap()
            .contains("reserved")
    );
}

#[test]
fn shadowing_a_global_binding_is_a_note_in_the_message_not_a_conflict() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let p = chip(&mut d, "tool.razor", 0);
    down(&mut d, p);
    press(&mut d, "Space", Os::Windows);
    assert!(kb(&d).conflict.is_none());
    assert_eq!(row_chords(&d, "tool.razor"), ["Space"]);
    assert!(d.keyboard().unwrap().message().unwrap().contains("Play"));
}

#[test]
fn reset_restores_one_command_and_restore_all_every_one() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    for (cmd, chord) in [("edit.duplicate", "Cmd+Alt+D"), ("edit.undo", "Cmd+Alt+U")] {
        let p = chip(&mut d, cmd, 0);
        down(&mut d, p);
        press(&mut d, chord, Os::Windows);
    }
    // The changed rows are marked as the user's and offer a reset.
    d.keyboard_search("edit.duplicate");
    let l = kb(&d);
    let reset = l
        .items
        .iter()
        .find_map(|i| match i {
            Item::Row { row, reset, .. } if row.key.command == "edit.duplicate" => {
                assert_eq!(row.source, Source::User);
                *reset
            }
            _ => None,
        })
        .expect("a reset button");
    down(&mut d, reset.center());
    assert_eq!(row_chords(&d, "edit.duplicate"), ["Cmd+D"]);
    assert_eq!(row_chords(&d, "edit.undo"), ["Cmd+Alt+U"]);
    let all = kb(&d).restore_all;
    down(&mut d, all.center());
    assert_eq!(row_chords(&d, "edit.undo"), ["Cmd+Z"]);
    assert!(d.preferences().unwrap().0.is_empty());
}

#[test]
fn the_profile_is_chosen_with_a_chip_and_kept() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    assert_eq!(d.keyboard().unwrap().editor().profile(), Profile::Standard);
    let legacy = kb(&d)
        .profiles
        .iter()
        .find(|(_, p, _)| *p == Profile::Legacy)
        .unwrap()
        .0;
    down(&mut d, legacy.center());
    assert_eq!(d.keyboard().unwrap().editor().profile(), Profile::Legacy);
    assert_eq!(row_chords(&d, "file.import_audio"), ["Cmd+I"]);
    assert_eq!(d.preferences().unwrap().0.profile, Some(Profile::Legacy));
}

#[test]
fn roles_are_shown_and_rebound_by_holding_modifiers() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    scroll_to_end(&mut d);
    let l = kb(&d);
    let (chip_rect, text) = l
        .items
        .iter()
        .find_map(|i| match i {
            Item::Role {
                role, chip, text, ..
            } if *role == Role::AlternateTool => Some((*chip, text.clone())),
            _ => None,
        })
        .unwrap();
    assert_eq!(text, "Alt");
    down(&mut d, chip_rect.center());
    assert!(d.capturing_keys());
    let hold = |d: &mut SettingsDialog, m: Modifiers| {
        d.handle(&UiEvent::ModifiersChanged { modifiers: m }, VIEW);
    };
    hold(
        &mut d,
        Modifiers {
            shift: true,
            ..Modifiers::NONE
        },
    );
    hold(
        &mut d,
        Modifiers {
            shift: true,
            alt: true,
            ..Modifiers::NONE
        },
    );
    hold(&mut d, Modifiers::NONE);
    assert!(!d.capturing_keys());
    assert_eq!(
        d.keyboard()
            .unwrap()
            .editor()
            .roles()
            .binding(Role::AlternateTool)
            .unwrap()
            .mods,
        Mods::parse("Alt+Shift").unwrap()
    );
    assert_eq!(
        d.preferences()
            .unwrap()
            .0
            .roles
            .get("alternate_tool")
            .unwrap(),
        "Alt+Shift"
    );
}

#[test]
fn a_role_clash_is_refused_with_a_message() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    scroll_to_end(&mut d);
    let l = kb(&d);
    let rect = l
        .items
        .iter()
        .find_map(|i| match i {
            Item::Role { role, chip, .. } if *role == Role::CopyDrag => Some(*chip),
            _ => None,
        })
        .unwrap();
    down(&mut d, rect.center());
    let hold = |d: &mut SettingsDialog, m: Modifiers| {
        d.handle(&UiEvent::ModifiersChanged { modifiers: m }, VIEW);
    };
    hold(
        &mut d,
        Modifiers {
            shift: true,
            ..Modifiers::NONE
        },
    );
    hold(&mut d, Modifiers::NONE);
    assert!(
        d.keyboard()
            .unwrap()
            .message()
            .unwrap()
            .contains("Constrain")
    );
    assert!(d.preferences().unwrap().0.roles.is_empty());
}

#[test]
fn a_loaded_conflict_is_shown_as_a_message() {
    let user = UserKeymap::from_json(
        r#"{"bindings": [{"command": "edit.cut", "context": "global", "chords": ["Cmd+C"]}]}"#,
    )
    .unwrap()
    .0;
    let mut d = dialog_for(Os::Windows, Profile::Standard, user);
    goto(&mut d, Tab::Keyboard);
    assert!(
        d.keyboard().unwrap().message().unwrap().contains("Ctrl+C")
            || d.keyboard().unwrap().message().unwrap().contains("Cmd+C")
    );
}

#[test]
fn export_and_import_are_requests_for_the_shell() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let l = kb(&d);
    assert_eq!(down(&mut d, l.export.center()), DialogOutcome::ExportKeymap);
    assert_eq!(down(&mut d, l.import.center()), DialogOutcome::ImportKeymap);
    // An imported file replaces the draft.
    let user = UserKeymap::from_json(
        r#"{"profile": "legacy", "bindings": [{"command": "edit.undo", "context": "global", "chords": ["Cmd+Alt+U"]}]}"#,
    )
    .unwrap()
    .0;
    d.replace_user(user);
    assert_eq!(row_chords(&d, "edit.undo"), ["Cmd+Alt+U"]);
    assert_eq!(d.keyboard().unwrap().editor().profile(), Profile::Legacy);
}

#[test]
fn apply_returns_the_audio_settings_and_the_drafts_cancel_discards() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let p = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, p);
    press(&mut d, "Cmd+Alt+D", Os::Windows);
    let out = press(&mut d, "Return", Os::Windows);
    assert!(matches!(out, DialogOutcome::Apply(_)));
    let (user, wf) = d.preferences().unwrap();
    assert_eq!(user.bindings.len(), 1);
    assert_eq!(wf, WorkflowPrefs::default());
}

#[test]
fn the_buttons_of_the_keyboard_tab_apply_and_cancel() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let (apply, cancel) = d.buttons(VIEW);
    assert!(matches!(
        down(&mut d, apply.center()),
        DialogOutcome::Apply(_)
    ));
    assert_eq!(down(&mut d, cancel.center()), DialogOutcome::Cancel);
}

#[test]
fn the_list_scrolls_with_the_wheel_and_stays_inside_its_bounds() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let l = kb(&d);
    assert!(l.content_height > l.list.height());
    let wheel = |dy| UiEvent::Wheel {
        delta: atomik_ui::kurbo::Vec2::new(0.0, dy),
        pos: l.list.center(),
        modifiers: Modifiers::NONE,
    };
    d.handle(&wheel(-5.0), VIEW);
    let moved = kb(&d);
    assert!(moved.items[0].top() < l.items[0].top());
    d.handle(&wheel(-10_000.0), VIEW);
    let end = kb(&d);
    assert!(end.items.last().unwrap().bottom() <= end.list.y1 + 0.5);
    d.handle(&wheel(10_000.0), VIEW);
    assert_eq!(kb(&d).items[0].top(), l.items[0].top());
}

#[test]
fn nothing_overlaps_and_everything_is_inside_the_panel() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let l = kb(&d);
    let panel = d.panel(VIEW);
    assert!(panel.y1 <= VIEW.height && panel.x1 <= VIEW.width);
    for r in [l.search, l.restore_all, l.export, l.import, l.list] {
        assert!(panel.contains(r.center()));
    }
    assert!(l.restore_all.intersect(l.export).area() <= 0.0);
    assert!(l.export.intersect(l.import).area() <= 0.0);
    let (apply, cancel) = d.buttons(VIEW);
    assert!(l.import.intersect(cancel).area() <= 0.0);
    assert!(apply.intersect(cancel).area() <= 0.0);
}

// ------------------------------------------------------------------ workflow

#[test]
fn the_workflow_tab_toggles_the_preferences_and_apply_returns_them() {
    let mut d = dialog();
    goto(&mut d, Tab::Workflow);
    let l = d.workflow_layout(VIEW).unwrap();
    assert_eq!(l.toggles.len(), 8);
    let labels: Vec<&str> = l.toggles.iter().map(|t| t.label).collect();
    assert_eq!(
        labels,
        [
            "Auto-route new devices",
            "Create keeps the browser open",
            "Follow song while playing",
            "Automation follows the selection",
            "Show tooltips",
            "Open last project at start-up",
            "Return to start on stop",
            "Show the start screen at start-up"
        ]
    );
    assert!(!l.toggles[3].on, "following the selection starts off");
    assert!(l.toggles[4].on, "tooltips start on");
    assert!(l.toggles[0].on && !l.toggles[1].on);
    down(&mut d, l.toggles[0].rect.center());
    down(&mut d, l.toggles[1].rect.center());
    let (_, wf) = d.preferences().unwrap();
    assert!(!wf.auto_route && wf.create_keeps_browser_open && !wf.follow_selection);
    let l = d.workflow_layout(VIEW).unwrap();
    down(&mut d, l.toggles[3].rect.center());
    assert!(d.preferences().unwrap().1.follow_selection);
    let l = d.workflow_layout(VIEW).unwrap();
    down(&mut d, l.toggles[4].rect.center());
    assert!(!d.preferences().unwrap().1.show_tooltips);
    assert!(!l.toggles[5].on, "reopening the last song starts off");
    let l = d.workflow_layout(VIEW).unwrap();
    down(&mut d, l.toggles[5].rect.center());
    assert!(d.preferences().unwrap().1.open_last_project);
    assert!(!l.toggles[6].on, "stop stays where it is by default");
    let l = d.workflow_layout(VIEW).unwrap();
    down(&mut d, l.toggles[6].rect.center());
    assert!(d.preferences().unwrap().1.return_to_start_on_stop);
    assert!(l.toggles[7].on, "the start screen shows by default");
    let l = d.workflow_layout(VIEW).unwrap();
    down(&mut d, l.toggles[7].rect.center());
    assert!(!d.preferences().unwrap().1.show_start_screen);
    let again = d.workflow_layout(VIEW).unwrap();
    assert!(!again.toggles[7].on);
    assert!(!again.toggles[0].on && again.toggles[1].on);
    assert!(matches!(
        press(&mut d, "Return", Os::Windows),
        DialogOutcome::Apply(_)
    ));
    // Cancel keeps nothing: the shell drops the dialog.
    let mut c = dialog();
    goto(&mut c, Tab::Workflow);
    assert_eq!(press(&mut c, "Escape", Os::Windows), DialogOutcome::Cancel);
}

#[test]
fn the_workflow_tab_steps_the_record_mode_and_the_keep_events_policy() {
    use crate::record_over::{KeepEvents, RecordMode};
    let mut d = dialog();
    goto(&mut d, Tab::Workflow);
    let l = d.workflow_layout(VIEW).unwrap();
    assert_eq!(l.cycles.len(), 11);
    assert_eq!(l.cycles[0].value, "Replace (takes)");
    assert_eq!(l.cycles[1].value, "Keep");
    assert_eq!(l.cycles[2].value, "Loops only");
    assert_eq!(l.cycles[3].value, "Standard");
    let (_, apply) = d.buttons(VIEW);
    assert!(
        l.cycles[3].rect.y1 <= apply.y0,
        "the rows sit above the Apply button"
    );
    down(&mut d, l.cycles[0].button.center());
    down(&mut d, l.cycles[1].button.center());
    down(&mut d, l.cycles[1].button.center());
    down(&mut d, l.cycles[2].button.center());
    down(&mut d, l.cycles[3].button.center());
    let (_, wf) = d.preferences().unwrap();
    assert_eq!(wf.record_mode, RecordMode::Layer);
    assert_eq!(wf.keep_events, KeepEvents::NewClip);
    assert_eq!(wf.warp_imports, crate::import_warp::WarpImports::All);
    assert_eq!(
        wf.master_keyboard,
        crate::master_keyboard::MasterKeyboard::Separated
    );
    let l = d.workflow_layout(VIEW).unwrap();
    assert_eq!(l.cycles[0].value, "Layer");
    assert_eq!(l.cycles[1].value, "New clip");
    assert_eq!(l.cycles[2].value, "All files");
    assert_eq!(l.cycles[3].value, "Separated");
}

#[test]
fn the_workflow_tab_library_row_chooses_and_resets_the_folder() {
    let mut d = dialog();
    goto(&mut d, Tab::Workflow);
    let l = d.workflow_layout(VIEW).unwrap();
    assert!(l.library.path.contains("default"), "{}", l.library.path);
    // Choose asks the platform for a folder; the dialog stays open.
    assert_eq!(
        down(&mut d, l.library.choose.center()),
        DialogOutcome::PickLibraryFolder
    );
    assert_eq!(d.preferences().unwrap().1.library_folder, None);
    // The picked folder goes into the draft and shows.
    d.set_library_folder(Some(PathBuf::from("D:/Sounds/Library")));
    let l = d.workflow_layout(VIEW).unwrap();
    assert!(l.library.path.contains("Library"), "{}", l.library.path);
    assert_eq!(
        d.preferences().unwrap().1.library_folder,
        Some(PathBuf::from("D:/Sounds/Library"))
    );
    // Default clears it.
    assert_eq!(
        down(&mut d, l.library.default.center()),
        DialogOutcome::Open
    );
    assert_eq!(d.preferences().unwrap().1.library_folder, None);
    // The row sits inside the panel and above the Apply and Cancel buttons.
    let panel = d.panel(VIEW);
    let (apply, _) = d.buttons(VIEW);
    assert!(l.library.rect.y1 <= apply.y0 && l.library.rect.y0 >= panel.y0);
}

#[test]
fn other_workflow_fields_survive_the_dialog() {
    let prefs = WorkflowPrefs::from_json(r#"{"auto_route": false, "layout_note": 7}"#).unwrap();
    let d = SettingsDialog::new(AudioSettings::default(), DeviceLists::default()).with_preferences(
        KeymapEditor::new(Os::Windows, Profile::Standard, UserKeymap::default()),
        prefs,
    );
    let (_, wf) = d.preferences().unwrap();
    assert!(wf.extra.contains_key("layout_note"));
    assert!(!wf.auto_route);
}

// ------------------------------------------------------------------ goldens

/// Every golden of a tab is also drawn in French (`tests/golden/fr/`): the same state, the
/// other language.
fn golden(name: &str, d: &SettingsDialog) {
    golden_at(name, d, VIEW);
}

/// [`golden`] for a window of another size.
fn golden_at(name: &str, d: &SettingsDialog, view: Size) {
    golden_in(name, d, atomik_ui::Lang::English, view);
    golden_in(name, d, atomik_ui::Lang::French, view);
}

fn golden_in(name: &str, d: &SettingsDialog, lang: atomik_ui::Lang, view: Size) {
    let mut list = DisplayList::new();
    atomik_ui::i18n::with_language(lang, || d.paint(&mut list, &Theme::dark(), view));
    let actual = list.to_json();
    let folder = if lang == atomik_ui::Lang::English {
        "tests/golden"
    } else {
        "tests/golden/fr"
    };
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(folder)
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
fn golden_keyboard_list() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    golden("settings_keyboard_list", &d);
}

#[test]
fn golden_keyboard_search_and_learn() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    type_text(&mut d, "dup");
    let p = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, p);
    golden("settings_keyboard_learn", &d);
}

#[test]
fn golden_keyboard_conflict() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let p = chip(&mut d, "edit.duplicate", 0);
    down(&mut d, p);
    press(&mut d, "Cmd+C", Os::Windows);
    golden("settings_keyboard_conflict", &d);
}

#[test]
fn golden_keyboard_mac_with_user_changes() {
    let user = UserKeymap::from_json(
        r#"{"profile": "legacy", "bindings": [{"command": "edit.duplicate", "context": "global", "chords": ["Cmd+Shift+D"]}]}"#,
    )
    .unwrap()
    .0;
    let mut d = dialog_for(Os::Mac, Profile::Standard, user);
    goto(&mut d, Tab::Keyboard);
    golden("settings_keyboard_mac_user", &d);
}

#[test]
fn golden_workflow() {
    let mut d = dialog();
    goto(&mut d, Tab::Workflow);
    golden("settings_workflow", &d);
    let l = d.workflow_layout(VIEW).unwrap();
    down(&mut d, l.toggles[0].rect.center());
    golden("settings_workflow_auto_route_off", &d);
}

/// The smallest display the app supports: the Workflow rows do not fit its dialog.
const SMALL: Size = Size::new(1366.0, 728.0);

fn wheel_at(d: &mut SettingsDialog, view: Size, dy: f64) {
    d.handle(
        &UiEvent::Wheel {
            delta: atomik_ui::kurbo::Vec2::new(0.0, dy),
            pos: d.panel(view).center(),
            modifiers: Modifiers::NONE,
        },
        view,
    );
}

fn goto_in(d: &mut SettingsDialog, tab: Tab, view: Size) {
    let r = d.tab_strip(view).iter().find(|(_, t)| *t == tab).unwrap().0;
    d.handle(
        &UiEvent::PointerDown {
            pos: r.center(),
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
            clicks: 1,
        },
        view,
    );
    assert_eq!(d.tab(), tab);
}

#[test]
fn the_workflow_rows_scroll_above_the_footer_when_the_window_is_short() {
    let mut d = dialog();
    goto_in(&mut d, Tab::Workflow, SMALL);
    let panel = d.panel(SMALL);
    let footer_top = panel.y1 - crate::keyboard_tab::FOOTER;
    let last = |d: &SettingsDialog| d.workflow_layout(SMALL).unwrap().cycles[3].clone();
    assert!(
        last(&d).rect.y1 > footer_top,
        "unscrolled, the last row is under the footer"
    );
    golden_at("settings_workflow_short_top", &d, SMALL);
    wheel_at(&mut d, SMALL, -50.0);
    let row = last(&d);
    assert!(
        row.rect.y1 <= footer_top,
        "scrolled to the end, the last row ends above the footer: {} > {footer_top}",
        row.rect.y1
    );
    golden_at("settings_workflow_short_end", &d, SMALL);
    // Further turns stop at the end; turning back reaches the first row again.
    wheel_at(&mut d, SMALL, -50.0);
    assert_eq!(last(&d), row);
    wheel_at(&mut d, SMALL, 50.0);
    let first = d.workflow_layout(SMALL).unwrap().toggles[0].rect;
    assert!(first.y0 >= panel.y0 + crate::keyboard_tab::TITLE - 0.5);
    // A click on a row that is scrolled out of view toggles nothing.
    wheel_at(&mut d, SMALL, -50.0);
    let hidden = d.workflow_layout(SMALL).unwrap().toggles[0].rect;
    assert!(hidden.y1 < panel.y0 + crate::keyboard_tab::TITLE);
    let before = d.preferences().unwrap().1;
    d.handle(
        &UiEvent::PointerDown {
            pos: hidden.center(),
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
            clicks: 1,
        },
        SMALL,
    );
    assert_eq!(d.preferences().unwrap().1, before);
    // The last row is reachable: its button steps the choice.
    let row = last(&d);
    d.handle(
        &UiEvent::PointerDown {
            pos: row.button.center(),
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
            clicks: 1,
        },
        SMALL,
    );
    assert_ne!(
        d.preferences().unwrap().1.master_keyboard,
        before.master_keyboard
    );
}

#[test]
fn the_workflow_rows_do_not_move_when_they_fit() {
    let big = Size::new(1920.0, 1080.0);
    let mut d = dialog();
    goto_in(&mut d, Tab::Workflow, big);
    let before = d.workflow_layout(big).unwrap();
    wheel_at(&mut d, big, -50.0);
    wheel_at(&mut d, big, 50.0);
    assert_eq!(d.workflow_layout(big).unwrap(), before);
    let footer_top = d.panel(big).y1 - crate::keyboard_tab::FOOTER;
    assert!(before.cycles[3].rect.y1 <= footer_top);
    assert_eq!(
        before.toggles[0].rect.y0,
        d.panel(big).y0 + crate::keyboard_tab::TITLE
    );
}

// ------------------------------------------------------------------ interface

fn right_click(d: &mut SettingsDialog, p: Point) {
    d.handle(
        &UiEvent::PointerDown {
            pos: p,
            button: PointerButton::Secondary,
            modifiers: Modifiers::NONE,
            clicks: 1,
        },
        VIEW,
    );
}

#[test]
fn the_performance_row_says_what_auto_picked_on_this_machine() {
    let mut d = dialog();
    goto(&mut d, Tab::Interface);
    let value = |d: &SettingsDialog| d.interface_layout(VIEW).unwrap().rows[8].value.clone();
    assert_eq!(value(&d), "Auto (Full)");
    d.set_auto_level(Level::Low);
    assert_eq!(value(&d), "Auto (Low power)");
    let button = d.interface_layout(VIEW).unwrap().rows[8].button.center();
    down(&mut d, button);
    assert_eq!(value(&d), "Full", "a chosen level does not mention Auto");
    down(&mut d, button);
    assert_eq!(value(&d), "Low power");
}

#[test]
fn the_interface_tab_steps_the_choices_and_apply_returns_them_with_the_workflow_prefs() {
    use atomik_ui::ThemeChoice;
    use atomik_ui::widget::KnobRange;
    let mut d = dialog();
    goto(&mut d, Tab::Interface);
    let l = d.interface_layout(VIEW).unwrap();
    let labels: Vec<&str> = l.rows.iter().map(|r| r.label).collect();
    assert_eq!(
        labels,
        [
            "Theme",
            "Application zoom",
            "Knob range",
            "Value tooltips",
            "Automation thinning",
            "Colour new tracks",
            "Reverse clips",
            "Versions kept",
            "Performance",
            "Skin for new instruments"
        ]
    );
    let values: Vec<&str> = l.rows.iter().map(|r| r.value.as_str()).collect();
    assert_eq!(
        values,
        [
            "Dark",
            "100 %",
            "Normal",
            "",
            "Normal",
            "",
            "Notes as bars",
            "20",
            "Auto (Full)",
            "Standard"
        ]
    );
    assert!(!l.rows[3].on, "value tooltips start off");
    // The skin of new instruments steps Standard, the skins and back.
    let skin = |d: &SettingsDialog| d.preferences().unwrap().1.new_device_skin;
    down(&mut d, l.rows[9].button.center());
    assert_eq!(skin(&d), atomik_ui::skin::SkinId::ALL.first().copied());
    right_click(&mut d, l.rows[9].button.center());
    assert_eq!(skin(&d), None);
    // The theme steps Dark, Light, System and back with the right button.
    down(&mut d, l.rows[0].button.center());
    assert_eq!(d.preferences().unwrap().1.theme, ThemeChoice::Light);
    down(&mut d, l.rows[0].button.center());
    assert_eq!(d.preferences().unwrap().1.theme, ThemeChoice::System);
    right_click(&mut d, l.rows[0].button.center());
    assert_eq!(d.preferences().unwrap().1.theme, ThemeChoice::Light);
    // The zoom walks the steps and wraps; the right button goes down.
    down(&mut d, l.rows[1].button.center());
    assert_eq!(d.preferences().unwrap().1.app_zoom, 125);
    right_click(&mut d, l.rows[1].button.center());
    right_click(&mut d, l.rows[1].button.center());
    assert_eq!(d.preferences().unwrap().1.app_zoom, 75);
    right_click(&mut d, l.rows[1].button.center());
    assert_eq!(d.preferences().unwrap().1.app_zoom, 200, "wraps");
    // The versions kept walk their steps both ways and wrap.
    right_click(&mut d, l.rows[7].button.center());
    assert_eq!(d.preferences().unwrap().1.keep_versions, 10);
    right_click(&mut d, l.rows[7].button.center());
    right_click(&mut d, l.rows[7].button.center());
    assert_eq!(d.preferences().unwrap().1.keep_versions, 200, "wraps");
    down(&mut d, l.rows[7].button.center());
    down(&mut d, l.rows[7].button.center());
    down(&mut d, l.rows[7].button.center());
    assert_eq!(d.preferences().unwrap().1.keep_versions, 20);
    // The performance setting steps Auto, Full, Low power and wraps; the right button goes back.
    let perf = |d: &SettingsDialog| d.preferences().unwrap().1.performance;
    assert_eq!(perf(&d), Performance::Auto);
    down(&mut d, l.rows[8].button.center());
    assert_eq!(perf(&d), Performance::Full);
    down(&mut d, l.rows[8].button.center());
    assert_eq!(perf(&d), Performance::LowPower);
    down(&mut d, l.rows[8].button.center());
    assert_eq!(perf(&d), Performance::Auto, "wraps");
    right_click(&mut d, l.rows[8].button.center());
    assert_eq!(perf(&d), Performance::LowPower);
    right_click(&mut d, l.rows[8].button.center());
    right_click(&mut d, l.rows[8].button.center());
    assert_eq!(perf(&d), Performance::Auto);
    down(&mut d, l.rows[2].button.center());
    down(&mut d, l.rows[2].button.center());
    assert_eq!(
        d.preferences().unwrap().1.knob_range,
        KnobRange::VeryPrecise
    );
    down(&mut d, l.rows[3].rect.center());
    down(&mut d, l.rows[4].button.center());
    down(&mut d, l.rows[5].rect.center());
    down(&mut d, l.rows[6].button.center());
    down(&mut d, l.rows[7].button.center());
    let (_, wf) = d.preferences().unwrap();
    assert_eq!(wf.keep_versions, 50);
    assert_eq!(wf.reverse_mode, crate::keymap_store::ReverseMode::Starts);
    assert!(wf.value_tooltips);
    assert!(wf.auto_color);
    assert_eq!(wf.automation_thinning, atomik_model::ThinLevel::Heavy);
    // The Workflow preferences are untouched, and Apply hands everything over.
    assert_eq!(
        WorkflowPrefs {
            theme: ThemeChoice::Dark,
            app_zoom: 100,
            knob_range: KnobRange::Normal,
            value_tooltips: false,
            automation_thinning: atomik_model::ThinLevel::Normal,
            auto_color: false,
            reverse_mode: crate::keymap_store::ReverseMode::Bars,
            keep_versions: 20,
            ..wf.clone()
        },
        WorkflowPrefs::default()
    );
    assert!(matches!(
        press(&mut d, "Return", Os::Windows),
        DialogOutcome::Apply(_)
    ));
    let mut c = dialog();
    goto(&mut c, Tab::Interface);
    assert_eq!(press(&mut c, "Escape", Os::Windows), DialogOutcome::Cancel);
}

#[test]
fn the_interface_tab_starts_from_the_saved_preferences_and_keeps_the_workflow_drafts() {
    use atomik_ui::ThemeChoice;
    let saved = WorkflowPrefs {
        theme: ThemeChoice::Light,
        app_zoom: 150,
        ..WorkflowPrefs::default()
    };
    let mut d = SettingsDialog::new(AudioSettings::default(), DeviceLists::default())
        .with_preferences(
            KeymapEditor::new(Os::Windows, Profile::Standard, UserKeymap::default()),
            saved,
        );
    goto(&mut d, Tab::Interface);
    let l = d.interface_layout(VIEW).unwrap();
    assert_eq!(l.rows[0].value, "Light");
    assert_eq!(l.rows[1].value, "150 %");
    // A change on the Workflow tab and one on this tab both reach the result.
    goto(&mut d, Tab::Workflow);
    let w = d.workflow_layout(VIEW).unwrap();
    down(&mut d, w.toggles[0].rect.center());
    goto(&mut d, Tab::Interface);
    down(&mut d, l.rows[3].rect.center());
    let (_, out) = d.preferences().unwrap();
    assert!(!out.auto_route && out.value_tooltips);
    assert_eq!((out.theme, out.app_zoom), (ThemeChoice::Light, 150));
}

#[test]
fn the_tab_strip_leaves_room_for_the_title_of_every_tab() {
    for lang in atomik_ui::Lang::ALL {
        atomik_ui::i18n::with_language(lang, tab_strip_leaves_room);
    }
}

fn tab_strip_leaves_room() {
    let mut size = None;
    for tab in Tab::ALL {
        let mut d = dialog();
        goto(&mut d, tab);
        let strip = d.tab_strip(VIEW);
        assert_eq!(strip.len(), Tab::ALL.len());
        let panel = d.panel(VIEW);
        let frame = d.frame(VIEW);
        // One size for every tab: switching never moves the dialog.
        assert_eq!(
            *size.get_or_insert(frame),
            frame,
            "{tab:?} changes the size"
        );
        // The sidebar is a column left of the tab's panel, the title has the panel's width.
        let title = crate::menubar::text_width(atomik_ui::i18n::t(tab.title())) * 16.0 / 13.0;
        assert!(PAD + title < panel.width() - 8.0, "{tab:?}: the title fits");
        for (r, t) in &strip {
            assert!(
                r.x0 >= frame.x0 && r.x1 <= panel.x0,
                "{t:?} is in the sidebar"
            );
            assert!(r.y1 <= frame.y1, "{t:?} is inside the dialog");
            let label = crate::menubar::text_width(atomik_ui::i18n::t(t.label()));
            assert!(label + 12.0 <= r.width(), "{t:?}: its label fits its row");
        }
        for pair in strip.windows(2) {
            assert!(pair[0].0.y1 <= pair[1].0.y0, "rows do not overlap");
        }
    }
}

#[test]
fn golden_interface() {
    let mut d = dialog();
    goto(&mut d, Tab::Interface);
    golden("settings_interface", &d);
    let l = d.interface_layout(VIEW).unwrap();
    down(&mut d, l.rows[0].button.center());
    down(&mut d, l.rows[3].rect.center());
    golden("settings_interface_light_tooltips", &d);
}

#[test]
fn the_video_tab_chooses_and_resets_the_ffmpeg_folder_and_apply_returns_it() {
    let mut d = dialog();
    goto(&mut d, Tab::Video);
    let l = d.video_layout(VIEW).unwrap();
    assert!(l.folder.path.contains("system path"), "{}", l.folder.path);
    assert_eq!(d.preferences().unwrap().1.ffmpeg_folder, None);
    // Choose asks the platform for a folder; the dialog stays open.
    assert_eq!(
        down(&mut d, l.folder.choose.center()),
        DialogOutcome::PickFfmpegFolder
    );
    // The picked folder goes into the draft and shows.
    d.set_ffmpeg_folder(Some(PathBuf::from("/opt/ffmpeg/bin")));
    let l = d.video_layout(VIEW).unwrap();
    assert!(l.folder.path.contains("ffmpeg"), "{}", l.folder.path);
    assert_eq!(
        d.preferences().unwrap().1.ffmpeg_folder,
        Some(PathBuf::from("/opt/ffmpeg/bin"))
    );
    // Default goes back to the system path.
    assert_eq!(down(&mut d, l.folder.default.center()), DialogOutcome::Open);
    assert_eq!(d.preferences().unwrap().1.ffmpeg_folder, None);
    // An empty path is no folder.
    d.set_ffmpeg_folder(Some(PathBuf::new()));
    assert_eq!(d.preferences().unwrap().1.ffmpeg_folder, None);
    // Everything sits inside the panel, above the Apply and Cancel buttons.
    let panel = d.panel(VIEW);
    let (apply, _) = d.buttons(VIEW);
    let last_note = l.notes.last().unwrap().0.y;
    assert!(
        l.folder.rect.y0 >= panel.y0 && last_note < apply.y0,
        "{last_note} {apply:?}"
    );
}

#[test]
fn the_video_tab_starts_from_the_saved_folder_and_keeps_the_other_drafts() {
    let prefs = WorkflowPrefs {
        ffmpeg_folder: Some(PathBuf::from("/ff")),
        auto_route: false,
        ..WorkflowPrefs::default()
    };
    let mut d = SettingsDialog::new(AudioSettings::default(), DeviceLists::default())
        .with_preferences(
            KeymapEditor::new(Os::Windows, Profile::Standard, UserKeymap::default()),
            prefs,
        );
    goto(&mut d, Tab::Video);
    let (_, wf) = d.preferences().unwrap();
    assert_eq!(wf.ffmpeg_folder, Some(PathBuf::from("/ff")));
    assert!(!wf.auto_route);
}

#[test]
fn the_video_tab_shows_what_was_found_wrapped_and_in_the_panel() {
    let mut d = dialog();
    goto(&mut d, Tab::Video);
    let long = "FFmpeg was not found in /tools/ffmpeg (no ffmpeg): video needs it. Install it and set its folder here.";
    d.set_video_status(long.to_owned());
    let l = d.video_layout(VIEW).unwrap();
    assert!(l.status.1.len() >= 2, "{:?}", l.status.1);
    assert!(l.status.1.iter().all(|line| line.chars().count() <= 84));
    assert_eq!(l.status.1.join(" "), long);
    let mut list = DisplayList::new();
    d.paint(&mut list, &Theme::dark(), VIEW);
    let texts = list.texts();
    for t in [
        "Video",
        "FFmpeg folder",
        "FFmpeg status",
        "Choose...",
        "Default",
    ] {
        assert!(texts.contains(&t), "{t} in {texts:?}");
    }
    assert!(
        texts.iter().any(|t| t.contains("video needs it")),
        "{texts:?}"
    );
    // The panel grows with the status and stays inside the window.
    let panel = d.panel(VIEW);
    assert!(panel.y1 <= VIEW.height && panel.y0 >= 0.0);
    let (apply, _) = d.buttons(VIEW);
    assert!(l.notes.last().unwrap().0.y < apply.y0);
}

#[test]
fn golden_video() {
    let mut d = dialog();
    goto(&mut d, Tab::Video);
    d.set_video_status("FFmpeg 7.1 found at /usr/local/bin".to_owned());
    golden("settings_video", &d);
}

#[test]
fn the_video_tab_holds_the_update_question_and_apply_returns_the_answer() {
    let mut d = dialog();
    goto(&mut d, Tab::Video);
    assert_eq!(d.preferences().unwrap().1.update_check, None);
    let l = d.video_layout(VIEW).unwrap();
    let mut list = DisplayList::new();
    d.paint(&mut list, &Theme::dark(), VIEW);
    let texts = list.texts();
    for t in [
        "Video & updates",
        "New versions",
        "Check for new versions once a day",
        "Yes",
        "No",
    ] {
        assert!(texts.contains(&t), "{t} in {texts:?}");
    }
    assert!(
        texts.iter().any(|t| t.contains("Not answered yet")),
        "{texts:?}"
    );
    assert_eq!(down(&mut d, l.updates.yes.center()), DialogOutcome::Open);
    assert_eq!(d.preferences().unwrap().1.update_check, Some(true));
    down(&mut d, l.updates.no.center());
    assert_eq!(d.preferences().unwrap().1.update_check, Some(false));
    down(&mut d, l.updates.yes.center());
    assert_eq!(d.preferences().unwrap().1.update_check, Some(true));
    // The question does not disturb the FFmpeg folder, and sits inside the panel above the
    // Apply and Cancel buttons.
    assert_eq!(d.preferences().unwrap().1.ffmpeg_folder, None);
    let panel = d.panel(VIEW);
    let (apply, _) = d.buttons(VIEW);
    let last_note = l.updates.notes.last().unwrap().0.y;
    assert!(
        l.updates.rect.y0 >= panel.y0 && last_note < apply.y0,
        "{last_note} {apply:?}"
    );
}

#[test]
fn the_update_answer_starts_from_the_saved_one_and_keeps_the_other_drafts() {
    for saved in [None, Some(true), Some(false)] {
        let prefs = WorkflowPrefs {
            update_check: saved,
            auto_route: false,
            ..WorkflowPrefs::default()
        };
        let mut d = SettingsDialog::new(AudioSettings::default(), DeviceLists::default())
            .with_preferences(
                KeymapEditor::new(Os::Windows, Profile::Standard, UserKeymap::default()),
                prefs,
            );
        goto(&mut d, Tab::Video);
        let (_, wf) = d.preferences().unwrap();
        assert_eq!(wf.update_check, saved);
        assert!(!wf.auto_route);
    }
}

// ------------------------------------------------------------------ backup

#[test]
fn the_backup_tab_starts_off_with_ten_copies_and_the_audio_on() {
    let mut d = dialog();
    goto(&mut d, Tab::Backup);
    let l = d.backup_layout(VIEW).unwrap();
    assert!(l.folder.path.starts_with("None"), "{}", l.folder.path);
    assert_eq!(l.keep.value, "10");
    assert!(l.audio.on);
    let wf = d.preferences().unwrap().1;
    assert_eq!(wf.backup_folder, None);
    assert_eq!((wf.backup_keep, wf.backup_audio), (10, true));
    // Everything sits inside the panel, above the Apply and Cancel buttons.
    let panel = d.panel(VIEW);
    let (apply, _) = d.buttons(VIEW);
    let last_note = l.notes.last().unwrap().0.y;
    assert!(
        l.folder.rect.y0 >= panel.y0 && last_note < apply.y0,
        "{last_note} {apply:?}"
    );
    // The other tabs have no backup layout.
    goto(&mut d, Tab::Video);
    assert!(d.backup_layout(VIEW).is_none());
}

#[test]
fn the_backup_tab_chooses_the_folder_and_none_clears_it() {
    let mut d = dialog();
    goto(&mut d, Tab::Backup);
    let l = d.backup_layout(VIEW).unwrap();
    // Choose asks the platform for a folder; the dialog stays open.
    assert_eq!(
        down(&mut d, l.folder.choose.center()),
        DialogOutcome::PickBackupFolder
    );
    d.set_backup_folder(Some(PathBuf::from("/mnt/other/backups")));
    let l = d.backup_layout(VIEW).unwrap();
    assert_eq!(l.folder.path, "/mnt/other/backups");
    assert_eq!(
        d.preferences().unwrap().1.backup_folder,
        Some(PathBuf::from("/mnt/other/backups"))
    );
    assert_eq!(down(&mut d, l.folder.none.center()), DialogOutcome::Open);
    assert_eq!(d.preferences().unwrap().1.backup_folder, None);
    // An empty path is no folder.
    d.set_backup_folder(Some(PathBuf::new()));
    assert_eq!(d.preferences().unwrap().1.backup_folder, None);
    // A long path keeps its tail.
    d.set_backup_folder(Some(PathBuf::from(format!("/mnt/{}/tail", "x".repeat(80)))));
    let shown = d.backup_layout(VIEW).unwrap().folder.path;
    assert!(
        shown.starts_with('\u{2026}') && shown.ends_with("/tail"),
        "{shown}"
    );
}

#[test]
fn the_keep_count_steps_between_one_and_fifty_and_shift_moves_by_ten() {
    let mut d = dialog();
    goto(&mut d, Tab::Backup);
    let keep = |d: &SettingsDialog| d.preferences().unwrap().1.backup_keep;
    let l = d.backup_layout(VIEW).unwrap();
    down(&mut d, l.keep.more.center());
    assert_eq!(keep(&d), 11);
    down(&mut d, l.keep.less.center());
    down(&mut d, l.keep.less.center());
    assert_eq!(keep(&d), 9);
    assert_eq!(d.backup_layout(VIEW).unwrap().keep.value, "9");
    // Shift moves by ten, and the ends hold.
    let shift_click = |d: &mut SettingsDialog, p: Point| {
        d.handle(
            &UiEvent::PointerDown {
                pos: p,
                button: PointerButton::Primary,
                modifiers: Modifiers {
                    shift: true,
                    ..Modifiers::NONE
                },
                clicks: 1,
            },
            VIEW,
        );
    };
    shift_click(&mut d, l.keep.more.center());
    assert_eq!(keep(&d), 19);
    for _ in 0..6 {
        shift_click(&mut d, l.keep.more.center());
    }
    assert_eq!(keep(&d), 50);
    for _ in 0..6 {
        shift_click(&mut d, l.keep.less.center());
    }
    assert_eq!(keep(&d), 1);
    down(&mut d, l.keep.less.center());
    assert_eq!(keep(&d), 1);
}

#[test]
fn include_audio_toggles_and_apply_returns_every_backup_setting() {
    let mut d = dialog();
    goto(&mut d, Tab::Backup);
    let l = d.backup_layout(VIEW).unwrap();
    down(&mut d, l.audio.rect.center());
    assert!(!d.backup_layout(VIEW).unwrap().audio.on);
    assert!(!d.preferences().unwrap().1.backup_audio);
    d.set_backup_folder(Some(PathBuf::from("/b")));
    down(&mut d, l.keep.more.center());
    let wf = d.preferences().unwrap().1;
    assert_eq!(
        (wf.backup_folder, wf.backup_keep, wf.backup_audio),
        (Some(PathBuf::from("/b")), 11, false)
    );
    down(&mut d, l.audio.check.center());
    assert!(d.preferences().unwrap().1.backup_audio);
}

#[test]
fn the_backup_tab_starts_from_the_saved_settings_and_keeps_the_other_drafts() {
    let prefs = WorkflowPrefs {
        backup_folder: Some(PathBuf::from("/saved")),
        backup_keep: 3,
        backup_audio: false,
        auto_route: false,
        ..WorkflowPrefs::default()
    };
    let mut d = SettingsDialog::new(AudioSettings::default(), DeviceLists::default())
        .with_preferences(
            KeymapEditor::new(Os::Windows, Profile::Standard, UserKeymap::default()),
            prefs,
        );
    goto(&mut d, Tab::Backup);
    let l = d.backup_layout(VIEW).unwrap();
    assert_eq!((l.keep.value.as_str(), l.audio.on), ("3", false));
    let wf = d.preferences().unwrap().1;
    assert_eq!(wf.backup_folder, Some(PathBuf::from("/saved")));
    assert!(!wf.auto_route);
    // Enter applies and Esc cancels, as in the other tabs.
    assert!(matches!(
        press(&mut d, "Enter", Os::Windows),
        DialogOutcome::Apply(_)
    ));
    assert_eq!(press(&mut d, "Escape", Os::Windows), DialogOutcome::Cancel);
}

#[test]
fn golden_backup() {
    let mut d = dialog();
    goto(&mut d, Tab::Backup);
    d.set_backup_folder(Some(PathBuf::from("/mnt/other/backups")));
    golden("settings_backup", &d);
}

// ------------------------------------------------------------------ assistant

fn assistant_dialog() -> SettingsDialog {
    use crate::assistant_prefs::AssistantPrefs;
    use crate::assistant_tab::AssistantEnv;
    use atomik_ai::{ProviderKind, Totals};
    let mut prefs = AssistantPrefs::default();
    prefs.add_provider(ProviderKind::Anthropic);
    prefs.add_provider(ProviderKind::Ollama);
    prefs.enabled = true;
    let env = AssistantEnv {
        key_note: "Keys are kept in the system's own key store.".into(),
        keys: vec![ProviderKind::Anthropic],
        consents: vec![(ProviderKind::Anthropic, "api.anthropic.com".into())],
        session: Totals {
            requests: 3,
            input_tokens: 4200,
            output_tokens: 900,
            cost_usd: 0.0615,
            unpriced: 0,
        },
        month: Totals {
            requests: 41,
            input_tokens: 90_000,
            output_tokens: 12_000,
            cost_usd: 1.2,
            unpriced: 2,
        },
        testing: false,
        mcp_status: "Waiting for an MCP client on this computer".into(),
        mcp_command: "claude mcp add atomik-rack -- \"atomik-mcp-bridge\"".into(),
    };
    dialog().with_assistant(prefs, env)
}

#[test]
fn golden_assistant_off() {
    let mut d = dialog();
    goto(&mut d, Tab::Assistant);
    golden("settings_assistant_off", &d);
}

#[test]
fn golden_assistant_set_up() {
    let mut d = assistant_dialog();
    goto(&mut d, Tab::Assistant);
    golden("settings_assistant", &d);
    // Further down: the cost, what is sent, the history and the send log.
    let wheel = UiEvent::Wheel {
        delta: atomik_ui::kurbo::Vec2::new(0.0, -40.0),
        pos: d.panel(VIEW).center(),
        modifiers: Modifiers::NONE,
    };
    d.handle(&wheel, VIEW);
    golden("settings_assistant_scrolled", &d);
}

// ------------------------------------------------------------------ camera

fn camera_layout(d: &SettingsDialog) -> crate::camera_tab::CameraLayout {
    d.camera_layout(VIEW).unwrap()
}

#[test]
fn golden_camera() {
    let mut d = dialog();
    goto(&mut d, Tab::Camera);
    d.set_camera_models(crate::vision_link::ModelState::Ready);
    golden("settings_camera", &d);
    // With the camera list asked for, a camera chosen and the models missing.
    d.set_camera_list(vec![crate::vision_link::CameraEntry {
        id: "cam-1".into(),
        name: "Desk Camera".into(),
    }]);
    let at = camera_layout(&d).camera.next.center();
    down(&mut d, at);
    d.set_camera_models(crate::vision_link::ModelState::Missing);
    golden("settings_camera_chosen", &d);
}

fn page_layout(d: &SettingsDialog) -> crate::camera_gestures_tab::PageLayout {
    d.camera_page_layout(VIEW)
        .expect("the gesture commands page is open")
}

fn open_gestures(d: &mut SettingsDialog) {
    goto(d, Tab::Camera);
    d.set_camera_models(crate::vision_link::ModelState::Ready);
    let at = camera_layout(d).gestures.edit.center();
    down(d, at);
}

#[test]
fn golden_camera_gestures() {
    use atomik_model::CameraGesture;
    let mut d = dialog();
    open_gestures(&mut d);
    golden("settings_camera_gestures", &d);
    // Suggested fills in three rows and the hand of the fist is the left one.
    let at = page_layout(&d).suggested.center();
    down(&mut d, at);
    let fist = page_layout(&d)
        .rows
        .iter()
        .find(|r| r.gesture == CameraGesture::Fist)
        .unwrap()
        .hand
        .center();
    down(&mut d, fist);
    golden("settings_camera_gestures_suggested", &d);
    // The picker for the point gesture, narrowed by a search.
    let point = page_layout(&d)
        .rows
        .iter()
        .find(|r| r.gesture == CameraGesture::Point)
        .unwrap()
        .command
        .center();
    down(&mut d, point);
    type_text(&mut d, "play");
    golden("settings_camera_gestures_picker", &d);
}

#[test]
fn the_gesture_table_is_empty_by_default_and_apply_returns_what_was_chosen() {
    use atomik_model::CameraGesture;
    let mut d = dialog();
    open_gestures(&mut d);
    assert!(d.preferences().unwrap().1.camera.gestures.is_empty());
    let at = page_layout(&d).suggested.center();
    down(&mut d, at);
    let rows = d.preferences().unwrap().1.camera.gestures;
    assert_eq!(rows, crate::camera_gestures::suggested());
    // A command picked by typing: the point gesture runs Undo.
    let point = page_layout(&d)
        .rows
        .iter()
        .find(|r| r.gesture == CameraGesture::Point)
        .unwrap()
        .command
        .center();
    down(&mut d, point);
    type_text(&mut d, "undo");
    press(&mut d, "Enter", Os::Windows);
    let rows = d.preferences().unwrap().1.camera.gestures;
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[3].gesture, CameraGesture::Point);
    assert_eq!(rows[3].command, "edit.undo");
    // Escape goes back to the settings, not out of the dialog.
    assert!(matches!(
        press(&mut d, "Escape", Os::Windows),
        DialogOutcome::Open
    ));
    assert!(d.camera_page_layout(VIEW).is_none());
    assert!(
        camera_layout(&d).gestures.status.starts_with('4'),
        "{}",
        camera_layout(&d).gestures.status
    );
}

#[test]
fn use_for_this_project_only_edits_a_copy_that_apply_hands_to_the_project() {
    use atomik_model::{CameraGesture, CameraOverride, GestureHand, GestureRow};
    let mut d = dialog();
    goto(&mut d, Tab::Camera);
    assert_eq!(d.camera_project(), None);
    // On: the project keeps a copy of what is set now.
    let at = camera_layout(&d).project.rect.center();
    down(&mut d, at);
    assert_eq!(
        d.camera_project(),
        Some(CameraOverride {
            mode: "knob".into(),
            gestures: Vec::new()
        })
    );
    // The mode and the table now edit the project's copy; the settings keep theirs.
    let midi = camera_layout(&d).mode.choices[1].1.center();
    down(&mut d, midi);
    let at = camera_layout(&d).gestures.edit.center();
    down(&mut d, at);
    let at = page_layout(&d).suggested.center();
    down(&mut d, at);
    let project = d.camera_project().unwrap();
    assert_eq!(project.mode, "midi");
    assert_eq!(project.gestures.len(), 3);
    assert_eq!(
        project.gestures[0],
        GestureRow {
            gesture: CameraGesture::Fist,
            hand: GestureHand::Either,
            command: "transport.stop".into()
        }
    );
    let own = d.preferences().unwrap().1.camera;
    assert_eq!(own.mode, crate::keymap_store::CameraMode::Knob);
    assert!(own.gestures.is_empty());
    // Off: back to the settings, and the project keeps nothing.
    press(&mut d, "Escape", Os::Windows);
    let at = camera_layout(&d).project.rect.center();
    down(&mut d, at);
    assert_eq!(d.camera_project(), None);
    // A project that has its own settings opens with the switch on and its copy shown.
    let mut d = dialog();
    d.set_camera_project(Some(&CameraOverride {
        mode: "both".into(),
        gestures: vec![GestureRow {
            gesture: CameraGesture::Peace,
            hand: GestureHand::Left,
            command: "edit.redo".into(),
        }],
    }));
    goto(&mut d, Tab::Camera);
    let l = camera_layout(&d);
    assert!(l.project.on);
    assert!(l.gestures.status.starts_with('1'), "{}", l.gestures.status);
    assert_eq!(d.camera_project().unwrap().mode, "both");
}

#[test]
fn the_camera_tab_edits_the_drafts_and_apply_returns_them() {
    let mut d = dialog();
    goto(&mut d, Tab::Camera);
    let defaults = d.preferences().unwrap().1.camera;
    assert_eq!(defaults, crate::keymap_store::CameraPrefs::default());
    let l = camera_layout(&d);
    assert_eq!(l.turn.value, "150\u{b0}");
    assert_eq!(l.sensitivity.value, "100%");
    // The hand: left.
    down(&mut d, l.hand.choices[1].1.center());
    assert_eq!(
        d.preferences().unwrap().1.camera.hand,
        crate::keymap_store::HandChoice::Left
    );
    // The twist: 10 degrees a press, never under 30 or over 360.
    for _ in 0..30 {
        let at = camera_layout(&d).turn.less.center();
        down(&mut d, at);
    }
    assert_eq!(d.preferences().unwrap().1.camera.full_turn, 30);
    for _ in 0..40 {
        let at = camera_layout(&d).turn.more.center();
        down(&mut d, at);
    }
    assert_eq!(d.preferences().unwrap().1.camera.full_turn, 360);
    // The check boxes and the sensitivity.
    let at = camera_layout(&d).fine.rect.center();
    down(&mut d, at);
    let at = camera_layout(&d).preview.rect.center();
    down(&mut d, at);
    for _ in 0..20 {
        let at = camera_layout(&d).sensitivity.more.center();
        down(&mut d, at);
    }
    let at = camera_layout(&d).reverse.rect.center();
    down(&mut d, at);
    let camera = d.preferences().unwrap().1.camera;
    assert!(!camera.fine && !camera.preview);
    assert!(camera.reverse);
    assert_eq!(camera.sensitivity, 150);
    // The row shows the dead zone, and Calibrate hands the drafts back to be applied.
    let l = camera_layout(&d);
    assert!(
        l.calibrate.text.starts_with("Dead zone 1.5"),
        "{}",
        l.calibrate.text
    );
    assert!(matches!(
        down(&mut d, l.calibrate.button.center()),
        DialogOutcome::CalibrateCamera(_)
    ));
    // The other drafts are as they were.
    assert_eq!(
        d.preferences().unwrap().1.backup_keep,
        crate::keymap_store::DEFAULT_BACKUP_KEEP
    );
}

#[test]
fn the_camera_list_is_asked_for_only_by_refresh_and_the_arrows_walk_it() {
    let mut d = dialog();
    goto(&mut d, Tab::Camera);
    let l = camera_layout(&d);
    assert!(l.camera.name.starts_with("Automatic"), "{}", l.camera.name);
    // Arrows with no list stay on Automatic.
    assert!(matches!(
        down(&mut d, l.camera.next.center()),
        DialogOutcome::Open
    ));
    assert_eq!(d.preferences().unwrap().1.camera.camera, None);
    assert_eq!(
        down(&mut d, l.camera.refresh.center()),
        DialogOutcome::ListCameras
    );
    d.set_camera_list(
        ["a", "b"]
            .into_iter()
            .map(|n| crate::vision_link::CameraEntry {
                id: format!("id-{n}"),
                name: format!("Camera {n}"),
            })
            .collect(),
    );
    let pick = |d: &mut SettingsDialog, next: bool| {
        let l = camera_layout(d);
        down(d, if next { l.camera.next } else { l.camera.prev }.center());
        d.preferences().unwrap().1.camera.camera
    };
    assert_eq!(pick(&mut d, true), Some("id-a".to_owned()));
    assert_eq!(camera_layout(&d).camera.name, "Camera a");
    assert_eq!(pick(&mut d, true), Some("id-b".to_owned()));
    assert_eq!(pick(&mut d, true), None, "back to Automatic");
    assert_eq!(pick(&mut d, false), Some("id-b".to_owned()));
}

#[test]
fn delete_downloaded_models_asks_the_shell_only_when_there_is_something_to_delete() {
    let mut d = dialog();
    goto(&mut d, Tab::Camera);
    d.set_camera_models(crate::vision_link::ModelState::Missing);
    let l = camera_layout(&d);
    assert!(!l.models.can_delete);
    assert_eq!(down(&mut d, l.models.delete.center()), DialogOutcome::Open);
    d.set_camera_models(crate::vision_link::ModelState::Ready);
    let l = camera_layout(&d);
    assert!(l.models.can_delete);
    assert_eq!(
        down(&mut d, l.models.delete.center()),
        DialogOutcome::DeleteCameraModels
    );
    d.set_camera_models(crate::vision_link::ModelState::Corrupt);
    assert!(
        camera_layout(&d).models.can_delete,
        "a damaged file can go too"
    );
}

#[test]
fn the_camera_tab_stays_inside_its_panel_and_no_row_overlaps() {
    let mut d = dialog();
    goto(&mut d, Tab::Camera);
    let l = camera_layout(&d);
    let panel = d.panel(VIEW);
    let rows = [
        l.camera.rect,
        l.hand.rect,
        l.turn.rect,
        l.fine.rect,
        l.sensitivity.rect,
        l.preview.rect,
        l.models.rect,
    ];
    for r in rows {
        assert!(
            panel.contains(r.center()) && r.x1 <= panel.x1 && r.y1 <= panel.y1,
            "{r:?}"
        );
    }
    for pair in rows.windows(2) {
        assert!(pair[0].y1 <= pair[1].y0, "rows do not overlap");
    }
    for (_, r) in &l.hand.choices {
        assert!(r.x0 >= l.camera.rect.x0 && r.x1 <= l.camera.rect.x1);
    }
    let (apply, _) = d.buttons(VIEW);
    assert!(l.models.rect.y1 <= apply.y0 && l.notes.iter().all(|(p, _)| p.y < apply.y0));
    assert!(l.camera.prev.x1 <= l.camera.next.x0 && l.camera.next.x1 <= l.camera.refresh.x0);
}

#[test]
fn golden_backup_off() {
    let mut d = dialog();
    goto(&mut d, Tab::Backup);
    golden("settings_backup_off", &d);
}

#[test]
fn the_row_keys_are_the_registry_keys() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    let key = RowKey {
        command: "edit.undo".into(),
        arg: None,
        context: Context::Global,
    };
    let rows = d.keyboard().unwrap().editor().rows("undo");
    assert!(rows.iter().any(|r| r.key == key));
    let chord = Chord::parse("Cmd+Z").unwrap();
    assert_eq!(rows.iter().find(|r| r.key == key).unwrap().chords, [chord]);
}

// ------------------------------------------------------------------ surfaces

fn surface_lists() -> DeviceLists {
    DeviceLists {
        midi_ports: vec!["Example Surface".into(), "Example Keyboard".into()],
        midi_outputs: vec!["Example Surface".into()],
        ..DeviceLists::default()
    }
}

fn surfaces_dialog(current: AudioSettings) -> SettingsDialog {
    SettingsDialog::new(current, surface_lists()).with_preferences(
        KeymapEditor::new(Os::Windows, Profile::Standard, UserKeymap::default()),
        WorkflowPrefs::default(),
    )
}

/// The centre of the option labelled `label` in the section `title` of the tab that shows.
fn option_at(d: &SettingsDialog, title: &str, label: &str) -> Point {
    let sections = d.sections();
    let section = sections.iter().find(|s| s.title == title).unwrap();
    let choice = &section
        .options
        .iter()
        .find(|(l, _)| l == label)
        .unwrap_or_else(|| panic!("no option {label} in {title}"))
        .1;
    d.layout(VIEW)
        .options
        .iter()
        .find(|(_, _, c)| c == choice)
        .unwrap()
        .0
        .center()
}

fn pick(d: &mut SettingsDialog, title: &str, label: &str) {
    let at = option_at(d, title, label);
    down(d, at);
}

#[test]
fn an_osc_surface_has_a_network_port_in_place_of_the_midi_ports() {
    let mut d = surfaces_dialog(AudioSettings::default());
    goto(&mut d, Tab::Surfaces);
    d.choose(Choice::SurfaceDriver(Some("osc".into())));
    let titles: Vec<&str> = d.sections().iter().map(|s| s.title).collect();
    assert_eq!(
        titles,
        [
            "Control surface",
            "OSC port (this computer listens here)",
            "OSC answers go to port",
            "OSC reachable from",
            "MIDI Out device port",
            "Surfaces",
            "Controller profiles"
        ]
    );
    d.choose(Choice::OscPort(Some(8000)));
    d.choose(Choice::OscReplyPort(Some(9001)));
    d.choose(Choice::OscLan(true));
    let s = d.draft().surfaces[0].clone();
    assert_eq!(
        (s.osc_port, s.osc_reply_port, s.osc_lan),
        (Some(8000), Some(9001), true)
    );
    assert_eq!(s.osc_port(), 8000);
    assert!(s.runs(), "an OSC surface needs no MIDI port");
    let sections = d.sections();
    let chosen = |i: usize| -> Vec<bool> {
        sections[i]
            .options
            .iter()
            .map(|(_, c)| d.is_selected(c))
            .collect()
    };
    assert!(chosen(1).contains(&true) && chosen(3).contains(&true));
    // Back to a MIDI driver: the two ports return.
    d.choose(Choice::SurfaceDriver(Some("mcu".into())));
    assert_eq!(d.sections()[1].title, "Surface MIDI input");
}

#[test]
fn the_surfaces_tab_offers_a_driver_and_the_two_ports() {
    let mut d = surfaces_dialog(AudioSettings::default());
    goto(&mut d, Tab::Surfaces);
    let titles: Vec<&str> = d.sections().iter().map(|s| s.title).collect();
    assert_eq!(
        titles,
        [
            "Control surface",
            "Surface MIDI input",
            "Surface MIDI output",
            "MIDI Out device port",
            "Surfaces",
            "Controller profiles"
        ]
    );
    let sections = d.sections();
    let labels =
        |i: usize| -> Vec<String> { sections[i].options.iter().map(|(l, _)| l.clone()).collect() };
    assert_eq!(
        labels(0),
        [
            "None",
            "Control surface (MCU-compatible)",
            "Extender of the control surface (MCU-compatible)",
            "Control surface (HUI-compatible)",
            "OSC (tablet or other software, over the network)",
            "Generic controller (mapped)"
        ]
    );
    assert_eq!(labels(1), ["None", "Example Surface", "Example Keyboard"]);
    assert_eq!(labels(2), ["None", "Example Surface"]);
    assert_eq!(labels(3), ["None", "Example Surface"]);
    // Nothing is chosen by default.
    for (_, _, c) in &d.layout(VIEW).options {
        assert_eq!(
            d.is_selected(c),
            matches!(
                c,
                Choice::SurfaceDriver(None)
                    | Choice::SurfaceInput(None)
                    | Choice::SurfaceOutput(None)
                    | Choice::MidiOutPort(None)
            )
        );
    }
    // The tab has no audio sections and no tab-strip overlap with the panel.
    assert!(d.layout(VIEW).panel.contains(d.layout(VIEW).apply.center()));
}

#[test]
fn choosing_a_surface_is_applied_with_the_settings() {
    let mut d = surfaces_dialog(AudioSettings::default());
    goto(&mut d, Tab::Surfaces);
    pick(
        &mut d,
        "Control surface",
        "Control surface (MCU-compatible)",
    );
    pick(&mut d, "Surface MIDI input", "Example Surface");
    pick(&mut d, "Surface MIDI output", "Example Surface");
    let apply = d.layout(VIEW).apply.center();
    let DialogOutcome::Apply(s) = down(&mut d, apply) else {
        panic!("apply");
    };
    assert_eq!(s.surfaces.len(), 1);
    assert_eq!(s.surfaces[0].driver.as_deref(), Some("mcu"));
    assert_eq!(s.surfaces[0].input.as_deref(), Some("Example Surface"));
    assert_eq!(s.surfaces[0].output.as_deref(), Some("Example Surface"));
    // Choosing None again clears one.
    let mut d = surfaces_dialog(s);
    goto(&mut d, Tab::Surfaces);
    pick(&mut d, "Surface MIDI output", "None");
    assert_eq!(d.draft().surfaces[0].output, None);
    assert_eq!(
        d.draft().surfaces[0].input.as_deref(),
        Some("Example Surface")
    );
}

#[test]
fn the_port_of_the_midi_out_devices_is_chosen_with_the_settings() {
    let mut d = surfaces_dialog(AudioSettings::default());
    goto(&mut d, Tab::Surfaces);
    pick(&mut d, "MIDI Out device port", "Example Surface");
    assert_eq!(d.draft().midi_out_port.as_deref(), Some("Example Surface"));
    assert_eq!(
        d.draft().surfaces.len(),
        0,
        "the surface's own port is separate"
    );
    let apply = d.layout(VIEW).apply.center();
    let DialogOutcome::Apply(s) = down(&mut d, apply) else {
        panic!("apply");
    };
    assert_eq!(s.midi_out_port.as_deref(), Some("Example Surface"));
    // A saved port that is not plugged in stays selectable, and None clears it.
    let gone = AudioSettings {
        midi_out_port: Some("Old Synth".into()),
        ..AudioSettings::default()
    };
    let mut d = surfaces_dialog(gone);
    goto(&mut d, Tab::Surfaces);
    let last = d.sections()[3].options.last().unwrap().clone();
    assert_eq!(last.0, "Old Synth (not found)");
    assert!(d.is_selected(&last.1));
    pick(&mut d, "MIDI Out device port", "None");
    assert_eq!(d.draft().midi_out_port, None);
}

#[test]
fn a_saved_surface_that_is_not_there_stays_selectable() {
    let current = AudioSettings {
        surfaces: vec![crate::settings::SurfaceSettings {
            driver: Some("legacy".into()),
            input: Some("Old Desk".into()),
            output: Some("Old Desk".into()),
            ..crate::settings::SurfaceSettings::named("Desk")
        }],
        ..AudioSettings::default()
    };
    let mut d = surfaces_dialog(current);
    goto(&mut d, Tab::Surfaces);
    let sections = d.sections();
    let last = |i: usize| sections[i].options.last().unwrap().0.clone();
    assert_eq!(last(0), "legacy (unknown driver)");
    assert_eq!(last(1), "Old Desk (not found)");
    assert_eq!(last(2), "Old Desk (not found)");
    for (_, _, c) in &d.layout(VIEW).options {
        if matches!(c, Choice::SurfaceDriver(Some(n)) | Choice::SurfaceInput(Some(n)) | Choice::SurfaceOutput(Some(n)) if n == "legacy" || n == "Old Desk")
        {
            assert!(d.is_selected(c));
        }
    }
}

#[test]
fn the_other_tabs_do_not_show_the_surface_sections_and_back_to_audio_shows_the_audio_ones() {
    let mut d = surfaces_dialog(AudioSettings::default());
    assert!(d.sections().iter().all(|s| s.title != "Control surface"));
    goto(&mut d, Tab::Surfaces);
    assert!(d.sections().iter().all(|s| s.title != "Audio host"));
    goto(&mut d, Tab::Audio);
    assert!(d.sections().iter().any(|s| s.title == "Audio host"));
    let mut list = DisplayList::new();
    goto(&mut d, Tab::Surfaces);
    d.paint(&mut list, &Theme::dark(), VIEW);
    let texts = list.texts();
    for t in [
        "Controllers",
        "Surfaces",
        "Controller profiles",
        "Surface MIDI input",
        "Example Surface",
    ] {
        assert!(texts.contains(&t), "{t} in {texts:?}");
    }
}

#[test]
fn only_the_roles_a_gesture_reads_are_listed() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    scroll_to_end(&mut d);
    let listed: Vec<Role> = kb(&d)
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Role { role, .. } => Some(*role),
            _ => None,
        })
        .collect();
    let expected: Vec<Role> = Role::listed().collect();
    assert_eq!(listed, expected);
    assert!(
        listed.contains(&Role::Constrain),
        "the constrain role has gestures now"
    );
    assert!(listed.contains(&Role::FineAdjust) && listed.contains(&Role::CopyDrag));
}

#[test]
fn a_remap_of_an_unlisted_role_survives_a_save_and_load() {
    use atomik_ui::keymap::UserKeymap;
    let text = r#"{"version": 1, "roles": {"constrain": "Alt"}}"#;
    let (user, _) = UserKeymap::from_json(text).unwrap();
    assert!(user.roles.contains_key("constrain"));
    let (again, _) = UserKeymap::from_json(&user.to_json()).unwrap();
    assert_eq!(again.roles.get("constrain"), user.roles.get("constrain"));
}

// ---- The Sync tab -------------------------------------------------------------------------

fn sync_dialog(current: AudioSettings) -> SettingsDialog {
    let mut d = surfaces_dialog(current);
    goto(&mut d, Tab::Sync);
    d
}

#[test]
fn the_sync_tab_lists_the_clock_out_and_in_settings() {
    let d = sync_dialog(AudioSettings::default());
    let titles: Vec<&str> = d.sections().iter().map(|s| s.title).collect();
    assert_eq!(
        titles,
        [
            "MIDI clock out",
            "Clock out ports",
            "Offset of every clock out port",
            "While the transport is stopped",
            "Song position",
            "A locate while playing",
            "MIDI clock in port",
            "Follow the clock in",
            "Follow the tempo only",
            "Clock lock",
        ]
    );
    let sections = d.sections();
    let labels =
        |i: usize| -> Vec<String> { sections[i].options.iter().map(|(l, _)| l.clone()).collect() };
    assert_eq!(labels(1), ["Example Surface"]);
    assert_eq!(
        labels(2),
        [
            "-20 ms", "-10 ms", "-5 ms", "0 ms", "+5 ms", "+10 ms", "+20 ms"
        ]
    );
    assert_eq!(labels(6), ["None", "Example Surface", "Example Keyboard"]);
    // Defaults: off, no port, offset 0, position and restart on.
    for (_, label, c) in &d.layout(VIEW).options {
        let want = matches!(
            c,
            Choice::ClockOut(false)
                | Choice::ClockOffset(0)
                | Choice::ClockWhileStopped(false)
                | Choice::ClockPosition(true)
                | Choice::ClockRestart(true)
                | Choice::ClockInPort(None)
                | Choice::ClockFollow(false)
                | Choice::ClockTempoOnly(false)
                | Choice::ClockLock(crate::settings::ClockLock::Normal)
        );
        assert_eq!(d.is_selected(c), want, "{label}");
    }
}

#[test]
fn the_clock_choices_are_applied_with_the_settings() {
    let mut d = sync_dialog(AudioSettings::default());
    for choice in [
        Choice::ClockOut(true),
        Choice::ClockPort("Example Surface".into()),
        Choice::ClockOffset(-5),
        Choice::ClockWhileStopped(true),
        Choice::ClockPosition(false),
        Choice::ClockRestart(false),
        Choice::ClockInPort(Some("Example Keyboard".into())),
        Choice::ClockFollow(true),
        Choice::ClockTempoOnly(true),
        Choice::ClockLock(crate::settings::ClockLock::Tight),
    ] {
        d.choose(choice);
    }
    let apply = d.layout(VIEW).apply.center();
    let DialogOutcome::Apply(s) = down(&mut d, apply) else {
        panic!("apply");
    };
    let y = &s.sync;
    assert!(y.clock_out && y.send_while_stopped && y.follow_clock);
    assert!(!y.send_position && !y.restart_on_locate);
    assert_eq!(y.out_ports.len(), 1);
    assert_eq!(
        (y.out_ports[0].name.as_str(), y.out_ports[0].offset_ms),
        ("Example Surface", -5)
    );
    assert_eq!(y.clock_in_port.as_deref(), Some("Example Keyboard"));
    assert!(y.follow_tempo_only);
    assert_eq!(y.clock_lock, crate::settings::ClockLock::Tight);
    // The offset moves the ports that are on: choosing it again with the port on sets it.
    let mut d = sync_dialog(s);
    d.choose(Choice::ClockOffset(10));
    assert_eq!(d.draft().sync.out_ports[0].offset_ms, 10);
    assert!(d.is_selected(&Choice::ClockOffset(10)));
    assert!(!d.is_selected(&Choice::ClockOffset(0)));
    // A click on a port switches it off again.
    d.choose(Choice::ClockPort("Example Surface".into()));
    assert!(d.draft().sync.out_ports.is_empty());
    d.choose(Choice::ClockInPort(None));
    assert_eq!(d.draft().sync.clock_in_port, None);
}

#[test]
fn a_saved_clock_port_that_is_not_there_stays_selectable_and_an_odd_offset_is_listed() {
    let current = AudioSettings {
        sync: crate::settings::SyncSettings {
            clock_out: true,
            out_ports: vec![crate::settings::ClockOutPort {
                name: "Old Drum Machine".into(),
                offset_ms: 7,
            }],
            clock_in_port: Some("Old Sequencer".into()),
            follow_clock: true,
            ..crate::settings::SyncSettings::default()
        },
        ..AudioSettings::default()
    };
    let d = sync_dialog(current);
    let sections = d.sections();
    assert_eq!(
        sections[1].options.last().unwrap().0,
        "Old Drum Machine (not found)"
    );
    assert!(d.is_selected(&sections[1].options.last().unwrap().1));
    assert!(
        sections[2]
            .options
            .iter()
            .any(|(l, c)| l == "+7 ms" && d.is_selected(c))
    );
    assert_eq!(
        sections[6].options.last().unwrap().0,
        "Old Sequencer (not found)"
    );
    assert!(d.is_selected(&sections[6].options.last().unwrap().1));
}

#[test]
fn the_sync_tab_paints_its_titles_and_the_other_tabs_do_not_show_its_sections() {
    let mut d = sync_dialog(AudioSettings::default());
    let mut list = DisplayList::new();
    d.paint(&mut list, &Theme::dark(), VIEW);
    let texts = list.texts();
    for t in ["MIDI clock", "Sync", "MIDI clock out", "Clock out ports"] {
        assert!(texts.contains(&t), "{t} in {texts:?}");
    }
    goto(&mut d, Tab::Audio);
    assert!(d.sections().iter().all(|s| s.title != "MIDI clock out"));
}

#[test]
fn the_controller_chips_ask_the_shell_for_the_wizard_and_the_files() {
    let mut d = surfaces_dialog(AudioSettings::default());
    goto(&mut d, Tab::Surfaces);
    let labels: Vec<String> = d
        .sections()
        .iter()
        .find(|s| s.title == "Controller profiles")
        .unwrap()
        .options
        .iter()
        .map(|(l, _)| l.clone())
        .collect();
    // There is no profile to export while the surface runs none.
    assert_eq!(labels, ["Set Up Controller...", "Import Profile..."]);
    let at = option_at(&d, "Controller profiles", "Set Up Controller...");
    assert_eq!(down(&mut d, at), DialogOutcome::SetUpController);
    let at = option_at(&d, "Controller profiles", "Import Profile...");
    assert_eq!(down(&mut d, at), DialogOutcome::ImportController);
    // The dialog stays open and unchanged.
    assert!(d.draft().surfaces.is_empty());
}

#[test]
fn a_controller_that_was_set_up_joins_the_draft_and_can_be_exported() {
    let mut d = surfaces_dialog(AudioSettings::default());
    goto(&mut d, Tab::Audio);
    d.adopt_surface(SurfaceSettings {
        name: "Desk In".to_owned(),
        enabled: true,
        driver: Some("profile:desk-in".to_owned()),
        input: Some("Example Surface".to_owned()),
        output: None,
        ..SurfaceSettings::default()
    });
    assert_eq!(d.tab(), Tab::Surfaces, "the tab shows what was added");
    assert_eq!(d.edited_profile().as_deref(), Some("desk-in"));
    let at = option_at(&d, "Controller profiles", "Export Profile...");
    assert_eq!(down(&mut d, at), DialogOutcome::ExportController);
    // The driver chip names the profile instead of calling it unknown.
    let sections = d.sections();
    let drivers = &sections
        .iter()
        .find(|s| s.title == "Control surface")
        .unwrap();
    assert!(
        drivers
            .options
            .iter()
            .any(|(l, _)| l == "Controller profile (desk-in)")
    );
    // The same name replaces, another name is added.
    d.adopt_surface(SurfaceSettings {
        name: "Desk In".to_owned(),
        enabled: false,
        driver: Some("profile:desk-in".to_owned()),
        input: None,
        output: None,
        ..SurfaceSettings::default()
    });
    assert_eq!(d.draft().surfaces.len(), 1);
    assert!(!d.draft().surfaces[0].enabled);
    d.adopt_surface(SurfaceSettings::named("Other"));
    assert_eq!(d.draft().surfaces.len(), 2);
    assert_eq!(d.edited_profile(), None);
}

#[test]
fn the_controllers_tab_shows_the_switches_of_the_profile_being_edited() {
    use crate::controller_profile::ProfileOptions;
    let switches = |d: &SettingsDialog| {
        d.sections()
            .iter()
            .any(|s| s.title.starts_with("Pick up values"))
    };
    let mut d = surfaces_dialog(AudioSettings::default());
    d.set_profile_options(
        [("desk-in".to_owned(), ProfileOptions::default())]
            .into_iter()
            .collect(),
    );
    goto(&mut d, Tab::Surfaces);
    assert!(!switches(&d), "no controller profile is edited");
    d.adopt_surface(SurfaceSettings {
        name: "Desk In".to_owned(),
        enabled: true,
        driver: Some("profile:desk-in".to_owned()),
        input: Some("Example Surface".to_owned()),
        output: None,
        ..SurfaceSettings::default()
    });
    assert!(switches(&d));
    // A new profile picks values up and keeps no page per device.
    assert!(d.is_selected(&Choice::ProfilePickup(true)));
    assert!(d.is_selected(&Choice::ProfileKeepPage(false)));
    assert!(d.profile_changes().is_empty());
    d.pick(Choice::ProfilePickup(false));
    d.pick(Choice::ProfileKeepPage(true));
    assert!(d.is_selected(&Choice::ProfilePickup(false)));
    assert!(d.is_selected(&Choice::ProfileKeepPage(true)));
    assert_eq!(
        d.profile_changes(),
        [(
            "desk-in".to_owned(),
            ProfileOptions {
                pickup: false,
                keep_page: true
            }
        )]
    );
    // Putting them back is no change; a controller with no saved profile has no switches.
    d.pick(Choice::ProfilePickup(true));
    d.pick(Choice::ProfileKeepPage(false));
    assert!(d.profile_changes().is_empty());
    d.adopt_surface(SurfaceSettings {
        name: "Other".to_owned(),
        enabled: true,
        driver: Some("profile:missing".to_owned()),
        input: None,
        output: None,
        ..SurfaceSettings::default()
    });
    assert!(!switches(&d));
}

#[test]
fn the_keyboard_search_selects_all_replaces_and_undoes_inside_the_field() {
    let mut d = dialog();
    goto(&mut d, Tab::Keyboard);
    type_text(&mut d, "split");
    let all = kb(&d).items.len();
    press(&mut d, "Cmd+A", Os::Windows);
    type_text(&mut d, "zzzzzz");
    assert!(
        !kb(&d).items.iter().any(|i| matches!(i, Item::Row { .. })),
        "the typing replaced the selected text"
    );
    press(&mut d, "Cmd+Z", Os::Windows);
    assert_eq!(kb(&d).items.len(), all, "undo brought `split` back");
    press(&mut d, "Cmd+A", Os::Windows);
    press(&mut d, "Backspace", Os::Windows);
    assert!(kb(&d).items.len() > 90, "everything is listed again");
}

// ------------------------------------------------------------------ French

/// What each tab draws in French that has no French entry: the names of devices and ports that
/// the fixtures give are the only words left.
#[test]
fn every_tab_in_french_is_translated() {
    let mut missing = std::collections::BTreeSet::new();
    let mut d = dialog();
    for tab in Tab::ALL {
        goto(&mut d, tab);
        let (_, misses) = atomik_ui::i18n::with_misses(|| {
            atomik_ui::i18n::with_language(atomik_ui::Lang::French, || {
                let mut list = DisplayList::new();
                d.paint(&mut list, &Theme::dark(), VIEW);
            })
        });
        for m in misses {
            let plain = m.chars().filter(|c| c.is_alphabetic()).count() <= 2
                || m.chars().any(|c| c.is_ascii_digit())
                || (m.ends_with('.') && m.chars().count() <= 14)
                || m.contains('+')
                // A label with its argument in brackets, made of two texts the language has.
                || m.ends_with(')')
                || m.starts_with("Numpad")
                || atomik_ui::i18n::is_part_of_an_entry(atomik_ui::Lang::French, &m)
                || m.ends_with("...")
                || m.ends_with(".json")
                || m.ends_with(".md");
            if !plain {
                missing.insert(format!("{tab:?}: {m}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "texts with no French entry:
{}",
        missing.into_iter().collect::<Vec<_>>().join(
            "
"
        )
    );
}

#[test]
fn the_tab_strip_fits_in_french() {
    atomik_ui::i18n::with_language(atomik_ui::Lang::French, || {
        let d = dialog();
        let strip = d.tab_strip(VIEW);
        assert_eq!(strip.len(), Tab::ALL.len());
        for pair in strip.windows(2) {
            assert!(pair[0].0.y1 <= pair[1].0.y0 + 0.5, "tabs overlap");
        }
        let frame = d.frame(VIEW);
        for (r, tab) in &strip {
            assert!(frame.contains(r.center()), "{tab:?} leaves the dialog");
            let label = atomik_ui::i18n::t(tab.label());
            assert!(
                crate::menubar::text_width(label) + 12.0 <= r.width(),
                "{label} does not fit its tab"
            );
        }
    });
}

#[test]
fn the_language_section_changes_the_draft() {
    let mut d = dialog();
    goto(&mut d, Tab::Video);
    assert_eq!(
        d.preferences().unwrap().1.language,
        atomik_ui::LanguageChoice::System
    );
    let l = d.video_layout(VIEW).unwrap();
    let (rect, choice) = l.language.buttons[2];
    assert_eq!(
        choice,
        atomik_ui::LanguageChoice::Is(atomik_ui::Lang::French)
    );
    down(&mut d, rect.center());
    assert_eq!(
        d.preferences().unwrap().1.language,
        atomik_ui::LanguageChoice::Is(atomik_ui::Lang::French)
    );
}

// ------------------------------------------------------------------ the Themes tab

fn theme_rows() -> Vec<crate::themes_tab::ThemeRow> {
    crate::themes::ThemeLibrary::builtin_only()
        .entries()
        .iter()
        .map(crate::themes_tab::ThemeRow::of)
        .collect()
}

fn themed_dialog() -> SettingsDialog {
    dialog().with_themes(theme_rows(), true)
}

fn user_row(name: &str) -> crate::themes_tab::ThemeRow {
    let mut row = theme_rows().remove(2);
    row.id = format!("user:{}", name.to_lowercase());
    row.name = name.to_string();
    row.builtin = false;
    row
}

#[test]
fn the_themes_tab_lists_the_builtin_themes_with_the_one_in_use_marked() {
    let mut d = themed_dialog();
    goto(&mut d, Tab::Themes);
    let t = d.themes_tab().unwrap();
    let names: Vec<_> = t.rows().iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Dark", "Light", "Synthwave"]);
    assert!(t.rows().iter().all(|r| r.builtin));
    assert_eq!(t.active(), "dark");
    let l = d.themes_layout(VIEW).unwrap();
    assert_eq!(l.rows.len(), 3);
    assert_eq!(l.buttons.len(), 7);
    // The strip and the tab's own parts stay inside the panel.
    let panel = d.panel(VIEW);
    for (_, r) in &l.buttons {
        assert!(panel.contains(r.center()));
    }
    let strip = d.tab_strip(VIEW);
    assert_eq!(strip.len(), 11);
    for pair in strip.windows(2) {
        assert!(pair[0].0.y1 <= pair[1].0.y0, "tabs do not overlap");
    }
}

/// A click on a theme asks the shell to use it, and the drafts follow: Dark and Light are the
/// choices, any other theme is the theme id.
#[test]
fn a_click_on_a_theme_uses_it_and_the_drafts_follow() {
    let mut d = themed_dialog();
    goto(&mut d, Tab::Themes);
    let l = d.themes_layout(VIEW).unwrap();
    let out = down(&mut d, l.rows[2].center());
    assert_eq!(
        out,
        DialogOutcome::Theme(crate::themes_tab::ThemeAction::Use("synthwave".into()))
    );
    let wf = d.preferences().unwrap().1;
    assert_eq!(wf.theme_id, "synthwave");
    assert_eq!(d.themes_tab().unwrap().active(), "synthwave");
    // The Interface row names it.
    goto(&mut d, Tab::Interface);
    let rows = d.interface_layout(VIEW).unwrap().rows;
    assert_eq!(rows[0].value, "Synthwave");
    // Stepping the row there goes back to the choices.
    let b = rows[0].button.center();
    down(&mut d, b);
    let wf = d.preferences().unwrap().1;
    assert_eq!(wf.theme_id, "");
    assert_eq!(wf.theme, atomik_ui::ThemeChoice::Light);
    assert_eq!(d.themes_tab().unwrap().active(), "light");
    // Light and Dark in the list are the choices.
    goto(&mut d, Tab::Themes);
    let l = d.themes_layout(VIEW).unwrap();
    down(&mut d, l.rows[0].center());
    let wf = d.preferences().unwrap().1;
    assert_eq!(
        (wf.theme_id.as_str(), wf.theme),
        ("", atomik_ui::ThemeChoice::Dark)
    );
}

fn hit(d: &mut SettingsDialog, b: crate::themes_tab::Button) -> DialogOutcome {
    let at = d
        .themes_layout(VIEW)
        .unwrap()
        .buttons
        .iter()
        .find(|(x, _)| *x == b)
        .unwrap()
        .1
        .center();
    down(d, at)
}

/// Rename, Delete and Edit work on a user theme only; Rename types in the row, Delete asks first.
#[test]
fn the_buttons_work_on_user_themes_and_ask_before_deleting() {
    use crate::themes_tab::{Button, ThemeAction};
    let mut rows = theme_rows();
    rows.push(user_row("Night drive"));
    let mut d = dialog().with_themes(rows, true);
    goto(&mut d, Tab::Themes);
    // A built-in theme: Duplicate works, the others say why not.
    assert_eq!(
        hit(&mut d, Button::Duplicate),
        DialogOutcome::Theme(ThemeAction::Duplicate("dark".into()))
    );
    for b in [Button::Rename, Button::Delete, Button::Edit] {
        assert_eq!(hit(&mut d, b), DialogOutcome::Open, "{b:?}");
        assert!(!d.themes_tab().unwrap().is_renaming());
        assert!(!d.themes_tab().unwrap().is_confirming());
    }
    assert!(!d.themes_tab().unwrap().enabled(Button::Delete));
    assert!(d.themes_tab().unwrap().enabled(Button::Export));

    // Select the user theme.
    let l = d.themes_layout(VIEW).unwrap();
    down(&mut d, l.rows[3].center());
    assert_eq!(
        d.themes_tab().unwrap().selected().unwrap().name,
        "Night drive"
    );
    assert_eq!(
        hit(&mut d, Button::Edit),
        DialogOutcome::Theme(ThemeAction::Edit("user:night drive".into()))
    );
    assert_eq!(
        hit(&mut d, Button::Export),
        DialogOutcome::Theme(ThemeAction::Export("user:night drive".into()))
    );
    // Rename: the name is typed in the row; Esc keeps it, Enter hands it over.
    hit(&mut d, Button::Rename);
    assert_eq!(d.themes_tab().unwrap().rename_text(), Some("Night drive"));
    assert_eq!(press(&mut d, "Escape", Os::Windows), DialogOutcome::Open);
    assert!(!d.themes_tab().unwrap().is_renaming());
    hit(&mut d, Button::Rename);
    type_text(&mut d, "Drive 2");
    assert_eq!(d.themes_tab().unwrap().rename_text(), Some("Drive 2"));
    assert_eq!(
        press(&mut d, "Enter", Os::Windows),
        DialogOutcome::Theme(ThemeAction::Rename(
            "user:night drive".into(),
            "Drive 2".into()
        ))
    );
    // Delete asks; Keep leaves it, Delete goes ahead.
    hit(&mut d, Button::Delete);
    assert!(d.themes_tab().unwrap().is_confirming());
    // While the question shows, the second button is Keep.
    assert_eq!(hit(&mut d, Button::Duplicate), DialogOutcome::Open);
    assert!(!d.themes_tab().unwrap().is_confirming());
    hit(&mut d, Button::Delete);
    assert_eq!(press(&mut d, "Escape", Os::Windows), DialogOutcome::Open);
    assert!(!d.themes_tab().unwrap().is_confirming());
    hit(&mut d, Button::Delete);
    assert_eq!(
        hit(&mut d, Button::Delete),
        DialogOutcome::Theme(ThemeAction::Delete("user:night drive".into()))
    );
    // Import, Export of a built-in theme and the folder.
    assert_eq!(
        hit(&mut d, Button::Import),
        DialogOutcome::Theme(ThemeAction::Import)
    );
    assert_eq!(
        hit(&mut d, Button::OpenFolder),
        DialogOutcome::Theme(ThemeAction::OpenFolder)
    );
}

#[test]
fn an_old_settings_file_with_dark_gives_dark_and_the_dialog_keeps_the_drafts() {
    let prefs = WorkflowPrefs::from_json(r#"{"theme": "dark", "auto_route": false}"#).unwrap();
    let mut d = SettingsDialog::new(AudioSettings::default(), DeviceLists::default())
        .with_preferences(
            KeymapEditor::new(Os::Windows, Profile::Standard, UserKeymap::default()),
            prefs,
        )
        .with_themes(theme_rows(), true);
    let wf = d.preferences().unwrap().1;
    assert_eq!(wf.theme, atomik_ui::ThemeChoice::Dark);
    assert_eq!(wf.theme_id, "");
    assert!(!wf.auto_route);
    goto(&mut d, Tab::Themes);
    assert_eq!(d.themes_tab().unwrap().active(), "dark");
}

#[test]
fn golden_themes() {
    let mut d = themed_dialog();
    goto(&mut d, Tab::Themes);
    golden("settings_themes", &d);
    let l = d.themes_layout(VIEW).unwrap();
    down(&mut d, l.rows[2].center());
    golden("settings_themes_synthwave", &d);
}

#[test]
fn golden_themes_with_a_user_theme_and_a_message() {
    let mut rows = theme_rows();
    rows.push(user_row("Night drive"));
    let mut d = dialog().with_themes(rows.clone(), true);
    goto(&mut d, Tab::Themes);
    let l = d.themes_layout(VIEW).unwrap();
    down(&mut d, l.rows[3].center());
    d.set_themes(
        rows,
        Some("user:night drive"),
        "A theme named Dark exists already".into(),
    );
    golden("settings_themes_user", &d);
}

#[test]
fn golden_settings_in_the_synthwave_theme() {
    let mut d = themed_dialog();
    goto(&mut d, Tab::Interface);
    let mut list = DisplayList::new();
    d.paint(&mut list, &Theme::synthwave(), VIEW);
    let actual = list.to_json();
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/settings_interface_synthwave_1x.json");
    if std::env::var_os("ATOMIK_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {}", path.display()))
        .replace("\r\n", "\n");
    assert!(expected == actual, "{} differs", path.display());
}
