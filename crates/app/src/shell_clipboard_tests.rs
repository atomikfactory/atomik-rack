//! Rack multi-selection, the clipboard keys and the context menus end to end: key scripts through the router and a headless `Shell`, the OS a
//! parameter. Cut, copy, paste, duplicate, select all and delete work in the rack, the
//! arrangement and the piano roll; a right click opens a menu built from the registry with the
//! derived shortcut text; every operation is one undo step.

use super::*;
use crate::clipboard::ClipboardKind;
use crate::commands::registry_command;
use crate::session::NullBackend;
use atomik_model::{Cable, ClipId, Command, DeviceKey, SocketRef, SongCommand};
use atomik_ui::PointerButton;
use atomik_ui::keymap::script::event_for;

const SYNTH: &str = "atomik.poly-synth";
const DELAY: &str = "atomik.stereo-delay";
const BAR: i64 = 4 * 15_360;

fn shell_for(os: Os) -> Shell<NullBackend> {
    shell_with(os, crate::app_core::default_registry())
}

/// A shell whose rack has no console devices (a core whose registry has no channel, bus or
/// master): the instruments and effects of a test are all there is, as in a rack-only project.
fn rack_only_shell_for(os: Os) -> Shell<NullBackend> {
    shell_with(
        os,
        atomik_model::stress::without_console(&crate::app_core::default_registry()),
    )
}

fn shell_with(os: Os, registry: atomik_device_sdk::Registry) -> Shell<NullBackend> {
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let core = AppCore::with_registry(session, registry, atomik_model::empty_doc(), None);
    let mut s = Shell::new(
        core,
        ShellOptions {
            os: Some(os),
            profile: None,
            in_window_menu: true,
            settings_path: None,
            ui_state_path: None,
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1100.0, 2400.0)));
    // Without the rack navigator, whose strip would take the right edge of the rack area.
    s.core_mut().view_mut().set_navigator_visible(false);
    s
}

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_string())
}

fn add(s: &mut Shell<NullBackend>, type_id: &str, k: &str) {
    s.core_mut()
        .apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: type_id.to_string(),
            key: Some(key(k)),
        })
        .unwrap();
}

fn cable(s: &mut Shell<NullBackend>, from: (&str, &str), to: (&str, &str)) {
    let c = Cable {
        from: SocketRef {
            device: key(from.0),
            socket: from.1.into(),
        },
        to: SocketRef {
            device: key(to.0),
            socket: to.1.into(),
        },
    };
    s.core_mut().apply_command(Command::Connect(c)).unwrap();
}

/// Three instruments `a`, `b`, `c` (a feeds nothing; b and c are effects) in the rack.
fn rack3() -> Shell<NullBackend> {
    let mut s = rack_only_shell_for(Os::Windows);
    add(&mut s, SYNTH, "a");
    add(&mut s, DELAY, "b");
    add(&mut s, DELAY, "c");
    s.core_mut().after_view_change();
    s.set_focus(Pane::Rack);
    s
}

/// [`rack3`] with its console: `a` brings its channel and the master.
fn rack3_with_console() -> Shell<NullBackend> {
    let mut s = shell_for(Os::Windows);
    add(&mut s, SYNTH, "a");
    add(&mut s, DELAY, "b");
    add(&mut s, DELAY, "c");
    s.core_mut().after_view_change();
    s.set_focus(Pane::Rack);
    s
}

fn devices(s: &Shell<NullBackend>) -> Vec<String> {
    s.core()
        .doc()
        .devices
        .iter()
        .filter(|d| !atomik_model::console::is_console_type(&d.type_id))
        .map(|d| d.key.0.clone())
        .collect()
}

fn plate(s: &Shell<NullBackend>, k: &str) -> Point {
    let p = s.core().view().plate_center(&key(k)).unwrap();
    Point::new(p.x, p.y + s.layout().rack.y0)
}

fn press(
    s: &mut Shell<NullBackend>,
    p: Point,
    button: PointerButton,
    modifiers: Modifiers,
) -> Vec<ShellRequest> {
    let mut r = s.handle(&UiEvent::PointerDown {
        pos: p,
        button,
        modifiers,
        clicks: 1,
    });
    r.extend(s.handle(&UiEvent::PointerUp {
        pos: p,
        button,
        modifiers,
    }));
    r
}

fn click(s: &mut Shell<NullBackend>, p: Point, modifiers: Modifiers) {
    press(s, p, PointerButton::Primary, modifiers);
}

fn ctrl() -> Modifiers {
    Modifiers::CTRL
}

fn tap(s: &mut Shell<NullBackend>, os: Os, chord: &str) {
    let (k, m) = event_for(os, chord).unwrap();
    for pressed in [true, false] {
        s.handle(&UiEvent::Key {
            key: k.clone(),
            modifiers: m,
            pressed,
        });
    }
}

fn selection(s: &Shell<NullBackend>) -> Vec<String> {
    s.core()
        .view()
        .selection()
        .into_iter()
        .map(|k| k.0)
        .collect()
}

fn saved(s: &Shell<NullBackend>) -> String {
    atomik_model::save_project(s.core().doc())
}

// ------------------------------------------------------------------ rack selection and keys

#[test]
fn ctrl_click_toggles_shift_click_ranges_and_ctrl_a_selects_everything() {
    let mut s = rack3();
    let (a, b, c) = (plate(&s, "a"), plate(&s, "b"), plate(&s, "c"));
    click(&mut s, a, Modifiers::NONE);
    click(&mut s, c, ctrl());
    assert_eq!(selection(&s), ["a", "c"]);
    click(&mut s, a, Modifiers::SHIFT);
    assert_eq!(selection(&s), ["a", "b", "c"], "range from the anchor");
    click(&mut s, b, Modifiers::NONE);
    assert_eq!(selection(&s), ["b"]);
    tap(&mut s, Os::Windows, "Cmd+A");
    assert_eq!(selection(&s), ["a", "b", "c"]);
}

#[test]
fn on_macos_command_click_toggles_and_the_keys_use_command() {
    let mut s = shell_for(Os::Mac);
    add(&mut s, SYNTH, "a");
    add(&mut s, DELAY, "b");
    s.core_mut().after_view_change();
    s.set_focus(Pane::Rack);
    let (a, b) = (plate(&s, "a"), plate(&s, "b"));
    click(&mut s, a, Modifiers::NONE);
    let cmd = Modifiers {
        meta: true,
        ..Modifiers::NONE
    };
    click(&mut s, b, cmd);
    assert_eq!(selection(&s), ["a", "b"]);
    tap(&mut s, Os::Mac, "Cmd+C");
    assert_eq!(s.core().clipboard().kind(), Some(ClipboardKind::Devices));
    // Ctrl+C on macOS is not the copy key.
    s.core_mut().clipboard_mut().clear();
    let ctrl_c = Modifiers::CTRL;
    for pressed in [true, false] {
        s.handle(&UiEvent::Key {
            key: Key::Char('c'),
            modifiers: ctrl_c,
            pressed,
        });
    }
    assert!(s.core().clipboard().is_empty());
}

#[test]
fn copy_paste_cut_duplicate_and_delete_by_key_in_the_rack() {
    let mut s = rack3();
    cable(&mut s, ("a", "out_l"), ("b", "in_l"));
    let a = plate(&s, "a");
    let b = plate(&s, "b");
    click(&mut s, a, Modifiers::NONE);
    click(&mut s, b, ctrl());
    tap(&mut s, Os::Windows, "Cmd+C");
    assert_eq!(s.core().clipboard().kind(), Some(ClipboardKind::Devices));
    let before = saved(&s);
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(devices(&s).len(), 5);
    assert_eq!(selection(&s).len(), 2, "the copies are selected");
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(saved(&s), before, "one undo step");
    click(&mut s, a, Modifiers::NONE);
    click(&mut s, b, ctrl());
    // Duplicate.
    tap(&mut s, Os::Windows, "Cmd+D");
    assert_eq!(devices(&s).len(), 5);
    tap(&mut s, Os::Windows, "Cmd+Z");
    // Delete the selection with the key, in one undo step.
    click(&mut s, a, Modifiers::NONE);
    click(&mut s, b, ctrl());
    tap(&mut s, Os::Windows, "Delete");
    assert_eq!(devices(&s), ["c"]);
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(saved(&s), before);
    // Cut and paste moves a device.
    let c = plate(&s, "c");
    click(&mut s, c, Modifiers::NONE);
    tap(&mut s, Os::Windows, "Cmd+X");
    assert!(!devices(&s).contains(&"c".to_string()));
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(devices(&s).len(), 3);
}

#[test]
fn up_and_down_move_the_rack_selection_and_shift_extends_it() {
    let mut s = rack3();
    tap(&mut s, Os::Windows, "Down");
    assert_eq!(selection(&s), ["a"]);
    tap(&mut s, Os::Windows, "Down");
    assert_eq!(selection(&s), ["b"]);
    tap(&mut s, Os::Windows, "Shift+Down");
    assert_eq!(selection(&s), ["b", "c"]);
    tap(&mut s, Os::Windows, "Up");
    assert_eq!(selection(&s), ["b"]);
}

#[test]
fn rack_disconnect_runs_on_a_device_and_the_status_names_a_refusal() {
    let mut s = rack3();
    cable(&mut s, ("a", "out_l"), ("b", "in_l"));
    remap_disconnect(&mut s);
    let b = plate(&s, "b");
    click(&mut s, b, Modifiers::NONE);
    tap(&mut s, Os::Windows, "Alt+U");
    assert!(
        s.core()
            .doc()
            .cables
            .iter()
            .all(|c| c.from.device != key("b") && c.to.device != key("b"))
    );
    // Nothing left to remove: a message, no change.
    let before = saved(&s);
    tap(&mut s, Os::Windows, "Alt+U");
    assert_eq!(saved(&s), before);
    assert!(s.core().last_rejection().unwrap().contains("no cables"));
}

#[test]
fn rack_combine_and_uncombine_run_on_the_selection_in_one_undo_step_each() {
    use atomik_ui::keymap::{BindingDef, UserKeymap};
    let mut s = rack3();
    let bind = |command: &str, chord: &str| BindingDef {
        command: command.into(),
        arg: None,
        context: Context::Rack,
        chords: vec![chord.into()],
        os: None,
    };
    s.set_user_keymap(
        UserKeymap {
            bindings: vec![
                bind("rack.combine", "Alt+K"),
                bind("rack.uncombine", "Alt+J"),
            ],
            ..UserKeymap::default()
        },
        false,
    );
    let original = saved(&s);
    let (b, c) = (plate(&s, "b"), plate(&s, "c"));
    click(&mut s, b, Modifiers::NONE);
    click(&mut s, c, Modifiers::SHIFT);
    tap(&mut s, Os::Windows, "Alt+K");
    assert!(s.core().last_rejection().is_none());
    assert_eq!(selection(&s), ["container"]);
    let combined = s.core().doc().inner(&key("container")).unwrap();
    assert_eq!(combined.devices.len(), 2);
    // Uncombine: the devices are back and selected.
    tap(&mut s, Os::Windows, "Alt+J");
    assert_eq!(selection(&s), ["b", "c"]);
    assert_eq!(saved(&s), original);
    // Each is one undo step: the first brings the container back, the second the rack.
    assert!(s.core_mut().undo());
    assert!(s.core().doc().has_containers());
    assert!(s.core_mut().undo());
    assert_eq!(saved(&s), original);
}

fn remap_disconnect(s: &mut Shell<NullBackend>) {
    use atomik_ui::keymap::{BindingDef, UserKeymap};
    let user = UserKeymap {
        bindings: vec![BindingDef {
            command: "rack.disconnect".into(),
            arg: None,
            context: Context::Rack,
            chords: vec!["Alt+U".into()],
            os: None,
        }],
        ..UserKeymap::default()
    };
    s.set_user_keymap(user, false);
}

#[test]
fn the_clipboard_commands_also_work_with_a_control_focused_and_need_a_strip_in_the_console() {
    let mut s = rack3();
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    s.set_focus(Pane::Console);
    let before = saved(&s);
    tap(&mut s, Os::Windows, "Cmd+V");
    tap(&mut s, Os::Windows, "Cmd+C");
    assert_eq!(saved(&s), before);
    assert!(
        s.core().clipboard().is_empty(),
        "no strip is selected in the console: nothing to copy"
    );
}

// ------------------------------------------------------------------ context menus

fn open_menu_on(s: &mut Shell<NullBackend>, device: &str) -> Vec<(String, Option<String>, bool)> {
    let at = plate(s, device);
    open_menu_all(s, at)
}
/// The items of the first panel of the menu a right click at `at` opens.
fn open_menu(s: &mut Shell<NullBackend>, at: Point) -> Vec<(String, Option<String>, bool)> {
    press(s, at, PointerButton::Secondary, Modifiers::NONE);
    s.context_menu()
        .map(|m| {
            m.items()
                .map(|i| (i.command.clone(), i.shortcut.clone(), i.enabled))
                .collect()
        })
        .unwrap_or_default()
}
/// [`open_menu`] with the items of the submenus too (the rack menus hold Create in one). The
/// rows that name a device type (`create.device`, and the choices of Replace Device) are left
/// out: `shell_rack_menu_tests.rs` checks them.
fn open_menu_all(s: &mut Shell<NullBackend>, at: Point) -> Vec<(String, Option<String>, bool)> {
    press(s, at, PointerButton::Secondary, Modifiers::NONE);
    s.context_menu()
        .map(|m| {
            m.all_items()
                .into_iter()
                .filter(|i| i.command != "create.device" && i.arg.is_none())
                .map(|i| (i.command.clone(), i.shortcut.clone(), i.enabled))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn right_click_on_a_device_opens_the_menu_with_derived_shortcut_text() {
    let mut s = rack3();
    let items = open_menu_on(&mut s, "a");
    let ids: Vec<&str> = items.iter().map(|(c, _, _)| c.as_str()).collect();
    assert_eq!(
        ids,
        [
            "edit.cut",
            "edit.copy",
            "edit.paste",
            "edit.duplicate",
            "edit.delete",
            "create.instrument",
            "create.effect",
            "create.player",
            "rack.auto_route",
            "rack.assign_send",
            "rack.disconnect",
            "rack.go_to_track",
            "rack.select_group",
            "mixer.sort_by_name",
            "mixer.sort_by_type",
            "mixer.sort_by_track_order",
            "rack.save_to_library",
            "rack.combine",
            "rack.uncombine",
            "edit.copy_settings",
            "edit.paste_settings",
            "rack.reset_device",
            "rack.save_patch",
            "rack.browse_patch",
            "rack.patch_prev",
            "rack.patch_next",
            "device.ab_toggle",
            "device.ab_copy",
            "rack.midi_out_port",
            "rack.headphone_import",
            "rack.headphone_remove",
            "rack.mod_matrix",
            "rack.toggle_match",
            "rack.blind_ab",
            "rack.preview_player",
            "rack.wheel_generate",
            "rack.wheel_to_chord_lane",
            "rack.wheel_to_clip",
        ]
    );
    let text = |id: &str| {
        items
            .iter()
            .find(|(c, _, _)| c == id)
            .and_then(|(_, t, _)| t.clone())
    };
    assert_eq!(text("edit.copy").as_deref(), Some("Ctrl+C"));
    assert_eq!(text("edit.delete").as_deref(), Some("Delete"));
    assert_eq!(text("create.instrument").as_deref(), Some("Ctrl+I"));
    let enabled = |id: &str| items.iter().find(|(c, _, _)| c == id).unwrap().2;
    assert!(enabled("edit.cut") && enabled("edit.copy"));
    assert!(!enabled("edit.paste"), "the clipboard is empty");
    assert!(!enabled("rack.go_to_track"), "no song track yet");
    assert_eq!(
        selection(&s),
        ["a"],
        "a right click selects what it points at"
    );
}

#[test]
fn the_menu_shows_the_command_chords_of_macos() {
    let mut s = shell_for(Os::Mac);
    add(&mut s, SYNTH, "a");
    s.core_mut().after_view_change();
    s.set_focus(Pane::Rack);
    let items = open_menu_on(&mut s, "a");
    let text = |id: &str| {
        items
            .iter()
            .find(|(c, _, _)| c == id)
            .and_then(|(_, t, _)| t.clone())
    };
    assert_eq!(text("edit.copy").as_deref(), Some("Cmd+C"));
    assert_eq!(text("create.effect").as_deref(), Some("Cmd+E"));
}

#[test]
fn choosing_an_item_runs_the_command_and_closes_the_menu() {
    let mut s = rack3();
    open_menu_on(&mut s, "a");
    let at = s.context_menu().unwrap().item_center("edit.copy").unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert!(s.context_menu().is_none());
    assert_eq!(s.core().clipboard().kind(), Some(ClipboardKind::Devices));
    // Now Paste is enabled in the menu of another device and pastes after it.
    let items = open_menu_on(&mut s, "c");
    assert!(items.iter().find(|(c, _, _)| c == "edit.paste").unwrap().2);
    let at = s.context_menu().unwrap().item_center("edit.paste").unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert_eq!(devices(&s).len(), 4);
    assert!(s.core().document().can_undo());
}

#[test]
fn delete_from_the_menu_removes_the_whole_selection_in_one_step() {
    let mut s = rack3();
    let (a, c) = (plate(&s, "a"), plate(&s, "c"));
    click(&mut s, a, Modifiers::NONE);
    click(&mut s, c, ctrl());
    let before = saved(&s);
    open_menu(&mut s, c);
    assert_eq!(
        selection(&s),
        ["a", "c"],
        "a right click on a member keeps the group"
    );
    let at = s
        .context_menu()
        .unwrap()
        .item_center("edit.delete")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert_eq!(devices(&s), ["b"]);
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(saved(&s), before);
}

#[test]
fn escape_and_a_click_elsewhere_close_the_menu_without_running_anything() {
    let mut s = rack3();
    let before = saved(&s);
    open_menu_on(&mut s, "a");
    tap(&mut s, Os::Windows, "Escape");
    assert!(s.context_menu().is_none());
    open_menu_on(&mut s, "a");
    click(&mut s, Point::new(1090.0, 760.0), Modifiers::NONE);
    assert!(s.context_menu().is_none());
    assert_eq!(saved(&s), before);
}

#[test]
fn the_menu_swallows_the_keys_while_it_is_open() {
    let mut s = rack3();
    open_menu_on(&mut s, "a");
    tap(&mut s, Os::Windows, "Cmd+A");
    assert!(
        s.context_menu().is_some(),
        "keys do not run behind the menu"
    );
    assert_eq!(selection(&s), ["a"]);
}

#[test]
fn right_click_on_the_empty_rack_offers_paste_create_columns_and_select_all() {
    let mut s = rack3();
    let l = s.layout();
    let empty = Point::new(500.0, l.rack.y1 - 4.0);
    let items = open_menu_all(&mut s, empty);
    let ids: Vec<&str> = items.iter().map(|(c, _, _)| c.as_str()).collect();
    assert_eq!(
        ids,
        [
            "edit.paste",
            "create.instrument",
            "create.effect",
            "create.player",
            "rack.add_column",
            "rack.remove_column",
            "edit.select_all"
        ]
    );
    let at = s
        .context_menu()
        .unwrap()
        .item_center("edit.select_all")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert_eq!(selection(&s).len(), 3);
}

#[test]
fn go_to_track_from_the_device_menu_selects_the_track_in_the_arrangement() {
    let mut s = rack3();
    s.core_mut()
        .apply_command(Command::Song(SongCommand::AddTrack { device: key("a") }))
        .unwrap();
    s.core_mut().after_view_change();
    open_menu_on(&mut s, "a");
    let at = s
        .context_menu()
        .unwrap()
        .item_center("rack.go_to_track")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert_eq!(s.core().arrangement().selected_track(), Some(&key("a")));
    assert!(s.core().arrangement().selected_clips().is_empty());
}

fn library_in(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "atomik-shell-clipboard-library-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn save_to_library_from_the_device_menu_writes_the_selected_device_as_a_patch() {
    let lib = library_in("device");
    let mut s = rack3();
    s.set_library_default(Some(lib.clone()));
    let before = atomik_model::save_project(s.core().doc());
    open_menu_on(&mut s, "a");
    let at = s
        .context_menu()
        .unwrap()
        .item_center("rack.save_to_library")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert!(lib.join("Patches/Poly Synth.atomikpatch").is_file());
    assert_eq!(atomik_model::save_project(s.core().doc()), before);
    let _ = std::fs::remove_dir_all(lib);
}

#[test]
fn save_to_library_is_off_for_the_master_section_alone() {
    let mut s = rack3_with_console();
    s.core_mut().after_view_change();
    let master = s.core().doc().console.master.clone().unwrap();
    s.core_mut()
        .view_mut()
        .set_selection(std::slice::from_ref(&master), None);
    s.open_context_menu(Pane::Rack, ContextTarget::Device, Point::new(300.0, 300.0));
    let items: Vec<_> = s
        .context_menu()
        .unwrap()
        .all_items()
        .into_iter()
        .map(|i| (i.command.clone(), i.enabled))
        .collect();
    let on = |id: &str| items.iter().find(|(c, _)| c == id).unwrap().1;
    assert!(!on("rack.save_to_library"));
    assert!(on("create.instrument"));
}

#[test]
fn save_clip_to_library_from_the_clip_menu_writes_the_clip_file() {
    let lib = library_in("clip");
    let mut s = with_clips();
    s.set_library_default(Some(lib.clone()));
    let r = s.core().arrangement().clip_rect(ClipId(1)).unwrap();
    let items = open_menu(&mut s, r.center());
    let enabled = |id: &str| items.iter().find(|(c, _, _)| c == id).unwrap().2;
    assert!(enabled("sequencer.save_clip_to_library"), "one note clip");
    let at = s
        .context_menu()
        .unwrap()
        .item_center("sequencer.save_clip_to_library")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert!(lib.join("Clips/Poly Synth bar 1.atomikclip").is_file());
    let _ = std::fs::remove_dir_all(lib);
}

// ------------------------------------------------------------------ arrangement and roll

fn with_clips() -> Shell<NullBackend> {
    let mut s = shell_for(Os::Windows);
    add(&mut s, SYNTH, "a");
    for c in [
        SongCommand::AddTrack { device: key("a") },
        SongCommand::AddClip {
            device: key("a"),
            lane: 0,
            clip: atomik_model::Clip {
                id: ClipId(0),
                start: 0,
                length: BAR,
                offset: 0,
                loop_length: None,
                muted: false,
                scale: None,
                param_lanes: Vec::new(),
                midi: Default::default(),
                groove: None,
                follow_song_key: true,
                pattern_offset: 0,
                controllers: Vec::new(),
                name: None,
                color: None,
                grid: None,
                content: atomik_model::ClipContent::Notes(
                    vec![atomik_model::Note::new(0, 15_360, 60, 0.8)].into(),
                ),
            },
        },
    ] {
        s.core_mut().apply_command(Command::Song(c)).unwrap();
    }
    s.core_mut().after_view_change();
    s.set_focus(Pane::Arrangement);
    s
}

fn clip_count(s: &Shell<NullBackend>) -> usize {
    s.core()
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter())
        .map(|l| l.clips.len())
        .sum()
}

#[test]
fn clip_keys_copy_paste_duplicate_join_and_delete() {
    let mut s = with_clips();
    s.core_mut()
        .arrangement_mut()
        .set_selected_clips(&[ClipId(1)]);
    tap(&mut s, Os::Windows, "Cmd+C");
    s.core_mut()
        .transport_action(atomik_ui::TransportAction::Locate(2 * BAR));
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(clip_count(&s), 2);
    // Both clips selected: join them into one (they are on one lane, not looped).
    s.core_mut()
        .arrangement_mut()
        .set_selected_clips(&[ClipId(1), ClipId(2)]);
    tap(&mut s, Os::Windows, "Cmd+J");
    assert_eq!(clip_count(&s), 1);
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(clip_count(&s), 2);
    // Join with one clip selected says so.
    s.core_mut()
        .arrangement_mut()
        .set_selected_clips(&[ClipId(1)]);
    tap(&mut s, Os::Windows, "Cmd+J");
    assert!(s.core().last_rejection().unwrap().contains("two or more"));
    // Duplicate and delete.
    tap(&mut s, Os::Windows, "Cmd+D");
    assert_eq!(clip_count(&s), 3);
    tap(&mut s, Os::Windows, "Delete");
    assert_eq!(clip_count(&s), 2, "the copy was the selection");
}

/// [`with_clips`] plus a second clip at bar 3 on track `a` (id 2), an instrument track `b` and an
/// audio track, whose headers and lanes are all on screen.
fn with_two_tracks() -> Shell<NullBackend> {
    let mut s = with_clips();
    add(&mut s, SYNTH, "b");
    s.core_mut()
        .apply_command(Command::Song(SongCommand::AddTrack { device: key("b") }))
        .unwrap();
    s.core_mut()
        .apply_command(Command::Song(SongCommand::AddClip {
            device: key("a"),
            lane: 0,
            clip: atomik_model::Clip {
                id: ClipId(0),
                start: 2 * BAR,
                length: BAR,
                offset: 0,
                loop_length: None,
                muted: false,
                scale: None,
                param_lanes: Vec::new(),
                midi: Default::default(),
                groove: None,
                follow_song_key: true,
                pattern_offset: 0,
                controllers: Vec::new(),
                name: None,
                color: None,
                grid: None,
                content: atomik_model::ClipContent::Notes(
                    vec![atomik_model::Note::new(0, 15_360, 64, 0.8)].into(),
                ),
            },
        }))
        .unwrap();
    s.core_mut().after_view_change();
    s.set_focus(Pane::Arrangement);
    s
}

fn starts_on(s: &Shell<NullBackend>, device: &str) -> Vec<i64> {
    let t = s.core().doc().song.track(&key(device)).unwrap();
    let mut v: Vec<i64> = t.lanes[0].clips.iter().map(|c| c.start).collect();
    v.sort();
    v
}

fn click_clip(s: &mut Shell<NullBackend>, id: u64) {
    let at = s
        .core()
        .arrangement()
        .clip_rect(ClipId(id))
        .unwrap()
        .center();
    click(s, at, Modifiers::NONE);
    assert_eq!(s.core().arrangement().selected_clips(), vec![ClipId(id)]);
}

fn click_header(s: &mut Shell<NullBackend>, device: &str) {
    let at = s
        .core()
        .arrangement()
        .track_header_center(&key(device))
        .unwrap();
    click(s, at, Modifiers::NONE);
    assert_eq!(s.core().arrangement().selected_track(), Some(&key(device)));
}

/// The point of the lane `device` shows at song tick `tick`.
fn lane_point(s: &Shell<NullBackend>, device: &str, tick: i64) -> Point {
    let lane = s.core().arrangement().lane_rect(&key(device), 0).unwrap();
    Point::new(s.core().arrangement().tick_to_x(tick), lane.center().y)
}

#[test]
fn copy_a_clip_pick_another_track_and_paste_puts_it_there_at_the_same_time() {
    let mut s = with_two_tracks();
    click_clip(&mut s, 2);
    tap(&mut s, Os::Windows, "Cmd+C");
    click_header(&mut s, "b");
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(starts_on(&s, "b"), [2 * BAR]);
    assert_eq!(starts_on(&s, "a"), [0, 2 * BAR]);
    assert_eq!(s.core().position(), 0);
    // One undo step.
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert!(starts_on(&s, "b").is_empty());
}

#[test]
fn the_context_menu_copy_and_paste_do_the_same() {
    let mut s = with_two_tracks();
    let at = s
        .core()
        .arrangement()
        .clip_rect(ClipId(2))
        .unwrap()
        .center();
    open_menu(&mut s, at);
    let item = s.context_menu().unwrap().item_center("edit.copy").unwrap();
    click(&mut s, item, Modifiers::NONE);
    assert_eq!(s.core().clipboard().kind(), Some(ClipboardKind::Clips));
    // The track header's own menu pastes on that track.
    let header = s
        .core()
        .arrangement()
        .track_header_center(&key("b"))
        .unwrap();
    open_menu(&mut s, header);
    let item = s.context_menu().unwrap().item_center("edit.paste").unwrap();
    click(&mut s, item, Modifiers::NONE);
    assert_eq!(starts_on(&s, "b"), [2 * BAR]);
}

#[test]
fn a_click_on_a_lane_of_another_track_pastes_at_that_spot() {
    let mut s = with_two_tracks();
    click_clip(&mut s, 2);
    tap(&mut s, Os::Windows, "Cmd+C");
    let at = lane_point(&s, "b", 6 * BAR);
    click(&mut s, at, Modifiers::NONE);
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(starts_on(&s, "b"), [6 * BAR], "the spot clicked wins");
    assert_eq!(starts_on(&s, "a"), [0, 2 * BAR]);
    assert_eq!(
        s.core().position(),
        7 * BAR,
        "the playhead follows the copy"
    );
    // A repeat goes after it, on the same track.
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(starts_on(&s, "b"), [6 * BAR, 7 * BAR]);
}

#[test]
fn a_clicked_spot_from_before_the_copy_does_not_count() {
    let mut s = with_two_tracks();
    let at = lane_point(&s, "b", 6 * BAR);
    click(&mut s, at, Modifiers::NONE);
    click_clip(&mut s, 2);
    tap(&mut s, Os::Windows, "Cmd+C");
    click_header(&mut s, "b");
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(starts_on(&s, "b"), [2 * BAR]);
}

#[test]
fn the_playhead_moved_after_the_copy_decides_the_time() {
    let mut s = with_two_tracks();
    click_clip(&mut s, 2);
    tap(&mut s, Os::Windows, "Cmd+C");
    click_header(&mut s, "b");
    s.core_mut()
        .transport_action(atomik_ui::TransportAction::Locate(4 * BAR));
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(starts_on(&s, "b"), [4 * BAR]);
}

#[test]
fn pasting_on_the_source_track_lays_copies_end_to_end_from_the_playhead() {
    let mut s = with_two_tracks();
    click_clip(&mut s, 2);
    tap(&mut s, Os::Windows, "Cmd+C");
    click_header(&mut s, "a");
    s.core_mut()
        .transport_action(atomik_ui::TransportAction::Locate(4 * BAR));
    tap(&mut s, Os::Windows, "Cmd+V");
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(starts_on(&s, "a"), [0, 2 * BAR, 4 * BAR, 5 * BAR]);
}

#[test]
fn a_note_clip_on_an_audio_track_is_refused_with_a_message() {
    let mut s = with_two_tracks();
    s.core_mut()
        .apply_command(Command::Song(SongCommand::AddAudioTrack { name: None }))
        .unwrap();
    s.core_mut().after_view_change();
    let audio = s
        .core()
        .doc()
        .song
        .tracks
        .iter()
        .find(|t| t.is_audio())
        .unwrap()
        .device
        .0
        .clone();
    click_clip(&mut s, 2);
    tap(&mut s, Os::Windows, "Cmd+C");
    click_header(&mut s, &audio);
    let before = saved(&s);
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(saved(&s), before);
    assert_eq!(
        s.core().last_rejection(),
        Some("Note clips paste on instrument tracks")
    );
}
#[test]
fn up_and_down_select_tracks_and_ctrl_d_duplicates_the_selected_track() {
    let mut s = with_clips();
    tap(&mut s, Os::Windows, "Down");
    assert_eq!(s.core().arrangement().selected_track(), Some(&key("a")));
    tap(&mut s, Os::Windows, "Cmd+D");
    assert_eq!(s.core().doc().song.tracks.len(), 2);
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(s.core().doc().song.tracks.len(), 1);
}

#[test]
fn right_click_on_a_clip_opens_the_clip_menu() {
    let mut s = with_clips();
    let r = s.core().arrangement().clip_rect(ClipId(1)).unwrap();
    let items = open_menu(&mut s, r.center());
    let ids: Vec<&str> = items.iter().map(|(c, _, _)| c.as_str()).collect();
    assert_eq!(
        ids,
        [
            "edit.cut",
            "edit.copy",
            "edit.paste",
            "edit.duplicate",
            "edit.delete",
            "sequencer.open_clip",
            "sequencer.split_at_playhead",
            "sequencer.join",
            "sequencer.extend_to_next_clip",
            "sequencer.extend_to_previous_clip",
            "sequencer.rename_clip",
            "sequencer.loop_instance",
            "sequencer.explode_notes",
            "sequencer.reverse_clips",
            "sequencer.save_clip_to_library",
            "sequencer.toggle_mute",
            "edit.quantize_options",
            "sequencer.bounce_in_place",
            "sequencer.audio_reverse",
            "sequencer.audio_normalise",
            "sequencer.audio_strip_silence",
            "sequencer.audio_quantize",
            "sequencer.audio_warp",
            "sequencer.audio_warp_tempo",
            "sequencer.audio_warp_panel",
            "sequencer.audio_to_notes",
            "sequencer.detect_chords_from_audio",
            "audio.separate_stems",
            "sequencer.audio_transpose",
            "sequencer.audio_transpose",
            "sequencer.ara_edit",
            "sequencer.ara_open",
            "sequencer.ara_remove_keep",
            "sequencer.ara_remove",
            "sequencer.ara_make_unique",
            "sequencer.ara_reload",
        ]
    );
    let enabled = |id: &str| items.iter().find(|(c, _, _)| c == id).unwrap().2;
    assert!(enabled("sequencer.open_clip"), "a note clip");
    assert!(
        !enabled("sequencer.ara_edit"),
        "no ARA plugin, no audio clip"
    );
    assert!(!enabled("sequencer.join"), "one clip");
    assert!(
        !enabled("sequencer.audio_reverse") && !enabled("sequencer.audio_normalise"),
        "a note clip is not audio"
    );
    assert_eq!(s.core().arrangement().selected_clips(), vec![ClipId(1)]);
    // Duplicate from the menu.
    let at = s
        .context_menu()
        .unwrap()
        .item_center("edit.duplicate")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert_eq!(clip_count(&s), 2);
}

#[test]
fn right_click_on_a_track_header_opens_the_track_menu() {
    let mut s = with_clips();
    let at = s
        .core()
        .arrangement()
        .track_header_center(&key("a"))
        .unwrap();
    let items = open_menu(&mut s, at);
    assert!(items.iter().any(|(c, _, _)| c == "edit.duplicate"));
    assert_eq!(s.core().arrangement().selected_track(), Some(&key("a")));
    let m = s.context_menu().unwrap();
    let dup = m.items().find(|i| i.command == "edit.duplicate").unwrap();
    assert_eq!(dup.label, "Duplicate Track");
}

#[test]
fn the_track_menu_chase_item_toggles_the_flag_and_undoes() {
    let mut s = with_clips();
    let at = s
        .core()
        .arrangement()
        .track_header_center(&key("a"))
        .unwrap();
    let chase = |s: &Shell<NullBackend>| s.core().doc().song.track(&key("a")).unwrap().chase;
    let state = |s: &Shell<NullBackend>| {
        let i = s
            .context_menu()
            .unwrap()
            .items()
            .find(|i| i.command == "sequencer.toggle_chase")
            .unwrap()
            .clone();
        (i.label, i.enabled, i.checked)
    };
    assert!(chase(&s), "a track chases by default");
    open_menu(&mut s, at);
    assert_eq!(state(&s), ("Chase Notes".to_string(), true, Some(true)));
    let item = s
        .context_menu()
        .unwrap()
        .item_center("sequencer.toggle_chase")
        .unwrap();
    click(&mut s, item, Modifiers::NONE);
    assert!(!chase(&s));
    open_menu(&mut s, at);
    assert_eq!(state(&s).2, Some(false), "the check mark follows the flag");
    assert!(s.core_mut().undo());
    assert!(chase(&s), "one undo step restores it");
}

#[test]
fn piano_roll_keys_copy_paste_and_duplicate_notes() {
    let mut s = with_clips();
    s.core_mut().open_piano_roll(ClipId(1));
    s.set_focus(Pane::PianoRoll);
    s.core_mut().piano_roll_mut().set_selected_notes(&[0]);
    tap(&mut s, Os::Windows, "Cmd+C");
    assert_eq!(s.core().clipboard().kind(), Some(ClipboardKind::Notes));
    s.core_mut()
        .transport_action(atomik_ui::TransportAction::Locate(15_360));
    tap(&mut s, Os::Windows, "Cmd+V");
    let notes =
        |s: &Shell<NullBackend>| match &s.core().doc().song.clip(ClipId(1)).unwrap().2.content {
            atomik_model::ClipContent::Notes(n) => n.len(),
            _ => 0,
        };
    assert_eq!(notes(&s), 2);
    tap(&mut s, Os::Windows, "Cmd+D");
    assert_eq!(notes(&s), 3);
    tap(&mut s, Os::Windows, "Cmd+Z");
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(notes(&s), 1);
}

// ------------------------------------------------------------------ the Edit menu

#[test]
fn the_edit_menu_is_live_and_shows_the_derived_chords() {
    let mut s = rack3();
    let find = |s: &Shell<NullBackend>, label: &str| {
        s.menu_model()
            .iter()
            .flat_map(|m| m.items().cloned().collect::<Vec<_>>())
            .find(|i| i.label == label)
            .unwrap()
    };
    let copy = find(&s, "Copy");
    assert_eq!(copy.shortcut.as_deref(), Some("Ctrl+C"));
    assert!(!copy.enabled, "nothing is selected");
    assert!(!find(&s, "Paste").enabled);
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    assert!(find(&s, "Copy").enabled && find(&s, "Delete").enabled);
    // Choosing Copy from the menu works on the focused pane.
    s.execute(registry_command("edit.copy", None));
    assert_eq!(s.core().clipboard().kind(), Some(ClipboardKind::Devices));
    assert!(find(&s, "Paste").enabled);
}

#[test]
fn the_edit_menu_offers_combine_and_uncombine_on_the_rack_selection() {
    let mut s = rack3();
    let item = |s: &Shell<NullBackend>, label: &str| {
        s.menu_model()
            .iter()
            .flat_map(|m| m.items().cloned().collect::<Vec<_>>())
            .find(|i| i.label == label)
            .unwrap()
    };
    assert!(!item(&s, "Combine").enabled && !item(&s, "Uncombine").enabled);
    assert_eq!(
        item(&s, "Combine").shortcut.as_deref(),
        Some("Ctrl+Shift+G")
    );
    assert_eq!(
        item(&s, "Uncombine").shortcut.as_deref(),
        Some("Ctrl+Shift+U")
    );
    let original = saved(&s);
    let (b, c) = (plate(&s, "b"), plate(&s, "c"));
    click(&mut s, b, Modifiers::NONE);
    click(&mut s, c, Modifiers::SHIFT);
    assert!(item(&s, "Combine").enabled && !item(&s, "Uncombine").enabled);
    s.execute(AppCommand::Combine);
    assert_eq!(selection(&s), ["container"]);
    assert!(item(&s, "Uncombine").enabled, "the container is selected");
    s.execute(AppCommand::Uncombine);
    assert_eq!(saved(&s), original);
}

#[test]
fn the_default_chords_combine_and_uncombine() {
    let mut s = rack3();
    let original = saved(&s);
    let (b, c) = (plate(&s, "b"), plate(&s, "c"));
    click(&mut s, b, Modifiers::NONE);
    click(&mut s, c, Modifiers::SHIFT);
    tap(&mut s, Os::Windows, "Cmd+Shift+G");
    assert_eq!(selection(&s), ["container"]);
    tap(&mut s, Os::Windows, "Cmd+Shift+U");
    assert_eq!(selection(&s), ["b", "c"]);
    assert_eq!(saved(&s), original);
}

#[test]
fn the_device_menu_combines_and_uncombines_by_what_is_selected() {
    let mut s = rack3();
    let original = saved(&s);
    let enabled = |items: &[(String, Option<String>, bool)], id: &str| {
        items.iter().find(|(c, _, _)| c == id).map(|(_, _, e)| *e)
    };
    // One effect: it can be combined, there is no container to uncombine, and the top level has
    // nothing to move out of.
    let items = open_menu_on(&mut s, "b");
    assert_eq!(enabled(&items, "rack.combine"), Some(true));
    assert_eq!(enabled(&items, "rack.uncombine"), Some(false));
    assert_eq!(enabled(&items, "rack.move_out"), None);
    let at = s
        .context_menu()
        .unwrap()
        .item_center("rack.combine")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert_eq!(selection(&s), ["container"]);
    assert!(s.core().last_rejection().is_none());
    // The container: uncombine is on.
    let items = open_menu_on(&mut s, "container");
    assert_eq!(enabled(&items, "rack.uncombine"), Some(true));
    let at = s
        .context_menu()
        .unwrap()
        .item_center("rack.uncombine")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert_eq!(selection(&s), ["b"]);
    assert_eq!(saved(&s), original);
}

#[test]
fn the_menu_of_an_open_container_moves_a_device_out_after_it() {
    let mut s = rack3();
    let (b, c) = (plate(&s, "b"), plate(&s, "c"));
    click(&mut s, b, Modifiers::NONE);
    click(&mut s, c, Modifiers::SHIFT);
    s.execute(AppCommand::Combine);
    s.core_mut().view_mut().set_scope(&[key("container")]);
    s.core_mut().after_view_change();
    let inner = plate(&s, "b");
    click(&mut s, inner, Modifiers::NONE);
    let items = open_menu(&mut s, inner);
    let on = |id: &str| items.iter().find(|(c, _, _)| c == id).map(|(_, _, e)| *e);
    assert_eq!(on("rack.move_out"), Some(true));
    assert_eq!(on("rack.combine"), Some(false), "the top level only");
    let at = s
        .context_menu()
        .unwrap()
        .item_center("rack.move_out")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert!(s.core().last_rejection().is_none());
    assert_eq!(devices(&s), ["a", "container", "b"]);
    assert_eq!(
        s.core()
            .doc()
            .inner(&key("container"))
            .unwrap()
            .devices
            .len(),
        1
    );
    // One undo step puts it back.
    assert!(s.core_mut().undo());
    assert_eq!(devices(&s), ["a", "container"]);
}

#[test]
fn the_menu_of_a_device_in_an_unfolded_container_lists_move_out_of_container() {
    let mut s = rack3();
    let (b, c) = (plate(&s, "b"), plate(&s, "c"));
    click(&mut s, b, Modifiers::NONE);
    click(&mut s, c, Modifiers::SHIFT);
    s.execute(AppCommand::Combine);
    // The container is unfolded, not opened: the rack shows its two devices in place.
    assert_eq!(s.core().view().scope_depth(), 0);
    let inner = plate(&s, "container/b");
    click(&mut s, inner, Modifiers::NONE);
    let items = open_menu(&mut s, inner);
    let on = |id: &str| items.iter().find(|(c, _, _)| c == id).map(|(_, _, e)| *e);
    assert_eq!(on("rack.move_out"), Some(true), "{items:?}");
    let at = s
        .context_menu()
        .unwrap()
        .item_center("rack.move_out")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert!(s.core().last_rejection().is_none());
    assert_eq!(devices(&s), ["a", "container", "b"]);
    // A device of the top level has no such row.
    let top = plate(&s, "a");
    click(&mut s, top, Modifiers::NONE);
    let items = open_menu(&mut s, top);
    assert!(!items.iter().any(|(c, _, _)| c == "rack.move_out"));
}

// ------------------------------------------------------------------ goldens

fn golden(name: &str, menu: &atomik_ui::context_menu::ContextMenu) {
    let mut list = atomik_ui::DisplayList::new();
    menu.paint(&mut list, &atomik_ui::Theme::dark());
    let actual = list.to_json();
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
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

/// The menu of a selected device with something to paste: every item enabled but Go to Track
/// (no song track).
fn device_menu(os: Os) -> Shell<NullBackend> {
    let mut s = shell_for(os);
    add(&mut s, SYNTH, "a");
    add(&mut s, DELAY, "b");
    s.core_mut().after_view_change();
    s.set_focus(Pane::Rack);
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    tap(&mut s, os, "Cmd+C");
    open_menu_on(&mut s, "b");
    s
}

#[test]
fn rack_context_menu_device_matches_golden() {
    let s = device_menu(Os::Windows);
    golden("rack_context_menu_device", s.context_menu().unwrap());
}

#[test]
fn rack_context_menu_device_on_macos_matches_golden() {
    let s = device_menu(Os::Mac);
    golden("rack_context_menu_device_mac", s.context_menu().unwrap());
}

#[test]
fn rack_context_menu_background_matches_golden() {
    let mut s = rack3();
    let empty = Point::new(1090.0, s.layout().rack.y1 - 4.0);
    open_menu(&mut s, empty);
    golden("rack_context_menu_rack", s.context_menu().unwrap());
}

#[test]
fn clip_and_track_context_menus_match_golden() {
    let mut s = with_clips();
    let r = s.core().arrangement().clip_rect(ClipId(1)).unwrap();
    open_menu(&mut s, r.center());
    golden("arrangement_context_menu_clip", s.context_menu().unwrap());
    s.close_context_menu();
    let at = s
        .core()
        .arrangement()
        .track_header_center(&key("a"))
        .unwrap();
    open_menu(&mut s, at);
    golden("arrangement_context_menu_track", s.context_menu().unwrap());
}

// ------------------------------------------------------------------ the other menus

#[test]
fn right_click_on_an_empty_lane_opens_the_lane_menu_and_paste_lands_at_the_spot() {
    let mut s = with_clips();
    s.core_mut()
        .arrangement_mut()
        .set_selected_clips(&[ClipId(1)]);
    tap(&mut s, Os::Windows, "Cmd+C");
    s.core_mut()
        .transport_action(atomik_ui::TransportAction::Locate(3 * BAR));
    let lane = s.core().arrangement().lane_rect(&key("a"), 0).unwrap();
    let at = Point::new(s.core().arrangement().tick_to_x(6 * BAR), lane.center().y);
    let items = open_menu(&mut s, at);
    let ids: Vec<&str> = items.iter().map(|(c, _, _)| c.as_str()).collect();
    assert_eq!(ids, ["edit.paste", "edit.select_all"]);
    assert!(items[0].2, "the clipboard holds a clip");
    let item = s.context_menu().unwrap().item_center("edit.paste").unwrap();
    click(&mut s, item, Modifiers::NONE);
    let starts: Vec<i64> = s
        .core()
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes[0].clips.iter().map(|c| c.start))
        .collect();
    assert_eq!(starts, [0, 6 * BAR], "the spot clicked, not the playhead");
}

#[test]
fn right_click_on_the_roll_grid_opens_the_notes_menu_and_a_note_still_deletes() {
    let mut s = with_clips();
    s.core_mut().open_piano_roll(ClipId(1));
    s.set_focus(Pane::PianoRoll);
    s.core_mut().piano_roll_mut().set_selected_notes(&[0]);
    tap(&mut s, Os::Windows, "Cmd+C");
    let roll = s.core().piano_roll();
    let top = s.layout().song.unwrap().y0;
    let at = Point::new(roll.tick_to_x(3 * 15_360), top + 160.0);
    let items = open_menu(&mut s, at);
    let ids: Vec<&str> = items.iter().map(|(c, _, _)| c.as_str()).collect();
    assert_eq!(
        ids,
        [
            "edit.cut",
            "edit.copy",
            "edit.paste",
            "edit.duplicate",
            "edit.delete",
            "editor.quantize",
            "edit.quantize_options",
            "editor.toggle_note_mute",
            "edit.select_all",
            "editor.select_same_pitch",
            "editor.join_notes",
            "editor.extract_notes",
            "editor.audition_toggle",
            "editor.toggle_neighbour_clips",
            "editor.previous_clip",
            "editor.next_clip"
        ]
    );
    assert!(items.iter().find(|(c, _, _)| c == "edit.paste").unwrap().2);
    let item = s
        .context_menu()
        .unwrap()
        .item_center("edit.select_all")
        .unwrap();
    click(&mut s, item, Modifiers::NONE);
    assert_eq!(s.core().piano_roll().selected_notes(), vec![0]);
}

#[test]
fn the_clip_menu_mutes_and_unmutes_the_selection_with_a_label_that_follows() {
    let mut s = with_clips();
    let r = s.core().arrangement().clip_rect(ClipId(1)).unwrap();
    let items = open_menu(&mut s, r.center());
    let label = |s: &Shell<NullBackend>| {
        s.context_menu()
            .unwrap()
            .items()
            .find(|i| i.command == "sequencer.toggle_mute")
            .unwrap()
            .label
            .clone()
    };
    let _ = items;
    assert_eq!(label(&s), "Mute");
    let at = s
        .context_menu()
        .unwrap()
        .item_center("sequencer.toggle_mute")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    let muted = |s: &Shell<NullBackend>| s.core().doc().song.clip(ClipId(1)).unwrap().2.muted;
    assert!(muted(&s));
    assert_eq!(s.core().arrangement().selected_clips(), vec![ClipId(1)]);
    open_menu(&mut s, r.center());
    assert_eq!(label(&s), "Unmute");
    let at = s
        .context_menu()
        .unwrap()
        .item_center("sequencer.toggle_mute")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert!(!muted(&s));
}

#[test]
fn the_notes_menu_mutes_the_selected_notes_and_says_unmute_afterwards() {
    let mut s = with_clips();
    s.core_mut().open_piano_roll(ClipId(1));
    s.set_focus(Pane::PianoRoll);
    s.core_mut().piano_roll_mut().set_selected_notes(&[0]);
    let roll = s.core().piano_roll();
    let top = s.layout().song.unwrap().y0;
    let at = Point::new(roll.tick_to_x(3 * 15_360), top + 160.0);
    let label = |s: &Shell<NullBackend>| {
        s.context_menu()
            .unwrap()
            .items()
            .find(|i| i.command == "editor.toggle_note_mute")
            .unwrap()
            .label
            .clone()
    };
    let items = open_menu(&mut s, at);
    let _ = items;
    assert_eq!(label(&s), "Mute Notes");
    let item = s
        .context_menu()
        .unwrap()
        .item_center("editor.toggle_note_mute")
        .unwrap();
    click(&mut s, item, Modifiers::NONE);
    assert_eq!(
        s.core()
            .piano_roll()
            .notes()
            .iter()
            .filter(|n| n.muted)
            .count(),
        1
    );
    assert!(s.core().piano_roll().notes()[0].muted);
    open_menu(&mut s, at);
    assert_eq!(label(&s), "Unmute Notes");
}

#[test]
fn m_mutes_the_selected_clips_and_undo_restores_them() {
    let mut s = with_clips();
    s.set_focus(Pane::Arrangement);
    s.core_mut()
        .arrangement_mut()
        .set_selected_clips(&[ClipId(1)]);
    let muted = |s: &Shell<NullBackend>| s.core().doc().song.clip(ClipId(1)).unwrap().2.muted;
    tap(&mut s, Os::Windows, "M");
    assert!(muted(&s));
    tap(&mut s, Os::Windows, "M");
    assert!(!muted(&s));
    tap(&mut s, Os::Windows, "M");
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert!(!muted(&s), "one undo step");
}

// ------------------------------------------------------------------ random gestures

/// A deterministic generator (no dependency, no clock): the same seed gives the same script.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

/// Random selections and clipboard keys in the rack never end in a refused command:
/// every gesture the UI offers is valid for the document it was offered on.
#[test]
fn random_rack_gestures_never_produce_a_refused_command() {
    for seed in 0..12 {
        let mut s = rack3();
        // Copies pile up below the seven-unit synth: a window tall enough to show them all.
        s.handle(&UiEvent::Resize(Size::new(1100.0, 4800.0)));
        let mut rng = Lcg(seed + 1);
        let mut steps = 0;
        for _ in 0..40 {
            let names = devices(&s);
            match rng.next(9) {
                0 | 1 if !names.is_empty() => {
                    let k = names[rng.next(names.len())].clone();
                    let m = if rng.next(2) == 0 {
                        Modifiers::NONE
                    } else {
                        ctrl()
                    };
                    let p = plate(&s, &k);
                    click(&mut s, p, m);
                }
                2 => tap(&mut s, Os::Windows, "Cmd+A"),
                3 => tap(&mut s, Os::Windows, "Cmd+C"),
                4 => tap(&mut s, Os::Windows, "Cmd+V"),
                5 => tap(&mut s, Os::Windows, "Cmd+D"),
                6 => tap(&mut s, Os::Windows, "Cmd+X"),
                7 => tap(&mut s, Os::Windows, "Delete"),
                _ => tap(&mut s, Os::Windows, "Cmd+Z"),
            }
            steps += 1;
            // A device may be selected that a gesture already removed: pruned by the view.
            let rejection = s.core().last_rejection().map(str::to_string);
            if let Some(m) = rejection {
                assert!(
                    m.contains("Nothing is selected") || m.contains("clipboard is empty"),
                    "seed {seed} step {steps}: a refusal that is not a missing selection: {m}"
                );
            }
        }
        // Undo everything, including the three devices the test added: the empty rack is back.
        while s.core().document().can_undo() {
            s.core_mut().undo();
        }
        assert_eq!(
            saved(&s),
            atomik_model::save_project(&atomik_model::empty_doc()),
            "seed {seed}: undoing every step returns the empty rack"
        );
    }
}

#[test]
fn the_disconnect_item_is_enabled_for_a_group_too() {
    let mut s = rack3();
    cable(&mut s, ("a", "out_l"), ("b", "in_l"));
    let enabled = |items: &[(String, Option<String>, bool)]| {
        items
            .iter()
            .find(|(c, _, _)| c == "rack.disconnect")
            .unwrap()
            .2
    };
    let items = open_menu_on(&mut s, "b");
    assert!(enabled(&items), "one selected device");
    // Close the menu, select a group and open it again on a member.
    tap(&mut s, Os::Windows, "Escape");
    let c = plate(&s, "c");
    press(&mut s, c, PointerButton::Primary, Modifiers::CTRL);
    assert_eq!(selection(&s), ["b", "c"]);
    let items = open_menu_on(&mut s, "b");
    assert!(enabled(&items), "Disconnect works on a group");
}

#[test]
fn add_column_and_remove_column_from_the_rack_menu() {
    let mut s = rack3();
    let empty = Point::new(500.0, s.layout().rack.y1 - 4.0);
    let items = open_menu(&mut s, empty);
    let enabled = |items: &[(String, Option<String>, bool)], id: &str| {
        items.iter().find(|(c, _, _)| c == id).unwrap().2
    };
    assert!(enabled(&items, "rack.add_column"));
    assert!(!enabled(&items, "rack.remove_column"), "one column only");
    let at = s
        .context_menu()
        .unwrap()
        .item_center("rack.add_column")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert_eq!(s.core().doc().columns, 2);
    // Remove Column is now enabled and removes the column under the pointer, one undo step.
    let items = open_menu(&mut s, empty);
    assert!(enabled(&items, "rack.remove_column"));
    let at = s
        .context_menu()
        .unwrap()
        .item_center("rack.remove_column")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert_eq!(s.core().doc().columns, 1);
    assert!(s.core().document().can_undo());
}

// ------------------------------------------------------------------ paste into columns

/// `a` and `b` in column 0, `c` in column 1, an empty column 2, in a window wide enough to show
/// all three.
fn columns_rack() -> Shell<NullBackend> {
    let mut s = shell_for(Os::Windows);
    s.handle(&UiEvent::Resize(Size::new(2800.0, 2400.0)));
    add(&mut s, SYNTH, "a");
    add(&mut s, DELAY, "b");
    for _ in 0..2 {
        s.core_mut().apply_command(Command::AddRackColumn).unwrap();
    }
    s.core_mut()
        .apply_command(Command::AddDeviceAt {
            slot: atomik_model::RackSlot {
                column: 1,
                index: 0,
            },
            type_id: DELAY.to_string(),
            key: Some(key("c")),
        })
        .unwrap();
    s.core_mut().after_view_change();
    s.set_focus(Pane::Rack);
    s
}

/// The (key, column) of every device but the console's, in rack order.
fn placed(s: &Shell<NullBackend>) -> Vec<(String, u16)> {
    s.core()
        .doc()
        .devices
        .iter()
        .filter(|d| !atomik_model::console::is_console_type(&d.type_id))
        .map(|d| (d.key.0.clone(), d.column))
        .collect()
}

/// A view point in column `column` at rack height `y`, as the shell sees it.
fn in_column(s: &Shell<NullBackend>, column: u16, y: f64) -> Point {
    let p = s.core().view().rack_to_view(Point::new(
        f64::from(column) * (f64::from(atomik_device_sdk::RACK_WIDTH) + atomik_ui::COLUMN_GAP)
            + 300.0,
        y,
    ));
    Point::new(p.x, p.y + s.layout().rack.y0)
}

#[test]
fn keyboard_paste_with_a_selection_lands_below_it_in_its_column() {
    let mut s = columns_rack();
    let b = plate(&s, "b");
    click(&mut s, b, Modifiers::NONE);
    tap(&mut s, Os::Windows, "Cmd+C");
    // Below `c` in column 1, not below `b` in column 0 and not at the end of the rack.
    let c = plate(&s, "c");
    click(&mut s, c, Modifiers::NONE);
    let before = saved(&s);
    tap(&mut s, Os::Windows, "Cmd+V");
    let at: Vec<_> = placed(&s);
    assert_eq!(at.len(), 4);
    assert_eq!(
        at.iter().map(|(_, c)| *c).collect::<Vec<_>>(),
        [0, 0, 1, 1],
        "{at:?}"
    );
    assert_eq!(at[2].0, "c", "the copy sits below the selected device");
    // Below `a` in column 0: between `a` and `b`.
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(saved(&s), before, "one undo step");
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    tap(&mut s, Os::Windows, "Cmd+V");
    let at = placed(&s);
    assert_eq!(at[0].0, "a");
    assert_eq!(at[2].0, "b", "{at:?}");
    assert_eq!(at.iter().map(|(_, c)| *c).collect::<Vec<_>>(), [0, 0, 0, 1]);
}

#[test]
fn paste_from_the_rack_menu_lands_where_the_menu_was_opened() {
    let mut s = columns_rack();
    // Something to paste, then the selection is somewhere else (column 0).
    let b = plate(&s, "b");
    click(&mut s, b, Modifiers::NONE);
    tap(&mut s, Os::Windows, "Cmd+C");
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    // Right click on the empty rack below `c` in column 1.
    let below_c = in_column(&s, 1, 3.0 * f64::from(atomik_device_sdk::RACK_UNIT) * 4.0);
    let items = open_menu(&mut s, below_c);
    assert!(items.iter().any(|(c, _, on)| c == "edit.paste" && *on));
    let at = s.context_menu().unwrap().item_center("edit.paste").unwrap();
    click(&mut s, at, Modifiers::NONE);
    let placed_now = placed(&s);
    assert_eq!(placed_now.len(), 4);
    assert_eq!(
        placed_now.iter().map(|(_, c)| *c).collect::<Vec<_>>(),
        [0, 0, 1, 1],
        "the copy joined column 1 (the selection was in column 0): {placed_now:?}"
    );
    assert_eq!(placed_now[3].1, 1);
    // Into the empty column 2.
    tap(&mut s, Os::Windows, "Cmd+Z");
    let empty = in_column(&s, 2, 200.0);
    open_menu(&mut s, empty);
    let at = s.context_menu().unwrap().item_center("edit.paste").unwrap();
    click(&mut s, at, Modifiers::NONE);
    let col2: Vec<_> = placed(&s).into_iter().filter(|(_, c)| *c == 2).collect();
    assert_eq!(col2.len(), 1, "{:?}", placed(&s));
}

#[test]
fn a_stale_menu_position_does_not_steer_a_later_keyboard_paste() {
    let mut s = columns_rack();
    let b = plate(&s, "b");
    click(&mut s, b, Modifiers::NONE);
    tap(&mut s, Os::Windows, "Cmd+C");
    // Open the menu in column 2 and dismiss it with a click on the rack.
    let empty = in_column(&s, 2, 200.0);
    open_menu(&mut s, empty);
    let c = plate(&s, "c");
    click(&mut s, c, Modifiers::NONE);
    click(&mut s, c, Modifiers::NONE);
    tap(&mut s, Os::Windows, "Cmd+V");
    assert!(placed(&s).iter().all(|(_, c)| *c != 2), "{:?}", placed(&s));
}

/// Runs `command` as a pick in the open context menu does: the command, then the menu closes.
fn run_from_menu(s: &mut Shell<NullBackend>, command: &str, arg: Option<&str>) {
    assert!(s.context_menu().is_some(), "a menu is open");
    s.run_command(command, arg);
    s.close_context_menu();
}

/// The columns of the devices of type `type_id`, in rack order.
fn columns_of(s: &Shell<NullBackend>, type_id: &str) -> Vec<u16> {
    s.core()
        .doc()
        .devices
        .iter()
        .filter(|d| d.type_id == type_id)
        .map(|d| d.column)
        .collect()
}

#[test]
fn a_device_type_created_from_the_rack_menu_lands_in_the_clicked_column() {
    let mut s = columns_rack();
    // The selection is in column 0; the right click is on the empty column 2.
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    let before = columns_of(&s, SYNTH);
    let empty = in_column(&s, 2, 200.0);
    open_menu(&mut s, empty);
    run_from_menu(&mut s, "create.device", Some(SYNTH));
    let after = columns_of(&s, SYNTH);
    assert_eq!(after.len(), before.len() + 1, "{after:?}");
    assert!(
        after.contains(&2),
        "the new synth is in column 2: {after:?}"
    );
    // Below `c` in column 1, an effect joins column 1.
    let below_c = in_column(&s, 1, 3.0 * f64::from(atomik_device_sdk::RACK_UNIT) * 4.0);
    open_menu(&mut s, below_c);
    run_from_menu(&mut s, "create.device", Some(DELAY));
    assert_eq!(
        columns_of(&s, DELAY).iter().filter(|c| **c == 1).count(),
        2,
        "{:?}",
        placed(&s)
    );
}

#[test]
fn the_create_browser_opened_from_the_rack_menu_creates_in_the_clicked_column() {
    let mut s = columns_rack();
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    let before = s.core().doc().devices.len();
    let empty = in_column(&s, 2, 200.0);
    open_menu(&mut s, empty);
    run_from_menu(&mut s, "create.instrument", None);
    tap(&mut s, Os::Windows, "Enter");
    let doc = s.core().doc();
    assert!(doc.devices.len() > before, "an instrument was created");
    let new = doc
        .devices
        .iter()
        .find(|d| {
            !atomik_model::console::is_console_type(&d.type_id)
                && !["a", "b", "c"].contains(&d.key.0.as_str())
        })
        .expect("the new instrument");
    assert_eq!(new.column, 2, "{:?}", placed(&s));
}

/// A point on the empty rack just right of the last column.
fn past_last_column(s: &Shell<NullBackend>, y: f64) -> Point {
    let columns = s.core().doc().columns;
    let p = s.core().view().rack_to_view(Point::new(
        f64::from(columns) * (f64::from(atomik_device_sdk::RACK_WIDTH) + atomik_ui::COLUMN_GAP)
            + 20.0,
        y,
    ));
    Point::new(p.x, p.y + s.layout().rack.y0)
}

#[test]
fn a_device_created_past_the_last_column_gets_a_new_column() {
    let mut s = columns_rack();
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    assert_eq!(s.core().doc().columns, 3);
    let before = saved(&s);
    let past = past_last_column(&s, 200.0);
    open_menu(&mut s, past);
    run_from_menu(&mut s, "create.device", Some(SYNTH));
    let doc = s.core().doc();
    assert_eq!(doc.columns, 4, "a column was added: {:?}", placed(&s));
    assert!(columns_of(&s, SYNTH).contains(&3), "{:?}", placed(&s));
    // Its mix channel comes with it.
    let channels = doc
        .devices
        .iter()
        .filter(|d| atomik_model::console::is_console_type(&d.type_id) && d.column == 3)
        .count();
    assert_eq!(channels, 1, "{:?}", placed(&s));
    // One undo step takes the device and the column away.
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(saved(&s), before);
    // A right click in an existing column still creates there, with no new column.
    let empty = in_column(&s, 2, 200.0);
    open_menu(&mut s, empty);
    run_from_menu(&mut s, "create.device", Some(SYNTH));
    assert_eq!(s.core().doc().columns, 3);
    assert!(columns_of(&s, SYNTH).contains(&2), "{:?}", placed(&s));
}

#[test]
fn the_create_browser_opened_past_the_last_column_creates_in_a_new_column() {
    let mut s = columns_rack();
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    let past = past_last_column(&s, 200.0);
    open_menu(&mut s, past);
    run_from_menu(&mut s, "create.instrument", None);
    tap(&mut s, Os::Windows, "Enter");
    let doc = s.core().doc();
    assert_eq!(doc.columns, 4, "{:?}", placed(&s));
    let new = doc
        .devices
        .iter()
        .find(|d| {
            !atomik_model::console::is_console_type(&d.type_id)
                && !["a", "b", "c"].contains(&d.key.0.as_str())
        })
        .expect("the new instrument");
    assert_eq!(new.column, 3, "{:?}", placed(&s));
}

#[test]
fn paste_past_the_last_column_still_lands_in_the_last_column() {
    let mut s = columns_rack();
    let b = plate(&s, "b");
    click(&mut s, b, Modifiers::NONE);
    tap(&mut s, Os::Windows, "Cmd+C");
    let past = past_last_column(&s, 200.0);
    let delays = columns_of(&s, DELAY).len();
    open_menu(&mut s, past);
    run_from_menu(&mut s, "edit.paste", None);
    assert_eq!(columns_of(&s, DELAY).len(), delays + 1, "pasted");
    assert_eq!(s.core().doc().columns, 3, "{:?}", placed(&s));
}

#[test]
fn a_dismissed_rack_menu_does_not_steer_a_later_create() {
    let mut s = columns_rack();
    let a = plate(&s, "a");
    click(&mut s, a, Modifiers::NONE);
    let empty = in_column(&s, 2, 200.0);
    open_menu(&mut s, empty);
    tap(&mut s, Os::Windows, "Escape");
    assert!(s.context_menu().is_none());
    s.run_command("create.device", Some(SYNTH));
    assert!(!columns_of(&s, SYNTH).contains(&2), "{:?}", placed(&s));
    // Nor does the menu of a device opened after a right click on the empty rack (the first
    // right click on the device closes the open menu, the second opens the device's).
    let empty = in_column(&s, 2, 200.0);
    open_menu(&mut s, empty);
    let a = plate(&s, "a");
    open_menu(&mut s, a);
    assert!(s.context_menu().is_none());
    open_menu(&mut s, a);
    run_from_menu(&mut s, "create.device", Some(DELAY));
    assert!(!columns_of(&s, DELAY).contains(&2), "{:?}", placed(&s));
}

#[test]
fn a_lane_range_copies_cuts_deletes_and_pastes_the_parts_of_the_clips_inside_it() {
    let mut s = with_clips();
    let at = |s: &Shell<NullBackend>| {
        let mut starts: Vec<(i64, i64)> = s
            .core()
            .doc()
            .song
            .tracks
            .iter()
            .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter()))
            .map(|c| (c.start, c.length))
            .collect();
        starts.sort_unstable();
        starts
    };
    let range = |s: &mut Shell<NullBackend>| {
        s.core_mut()
            .arrangement_mut()
            .set_lane_range(key("a"), 0, BAR / 4, BAR / 2);
    };
    assert!(!s.core().has_selection(Pane::Arrangement));
    range(&mut s);
    assert!(
        s.core().has_selection(Pane::Arrangement),
        "a range can be copied"
    );
    // Copy changes nothing; Paste lands the range start at the playhead.
    tap(&mut s, Os::Windows, "Cmd+C");
    assert_eq!(at(&s), [(0, BAR)]);
    s.core_mut()
        .transport_action(atomik_ui::TransportAction::Locate(4 * BAR));
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(at(&s), [(0, BAR), (4 * BAR, BAR / 4)]);
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(at(&s), [(0, BAR)], "one undo step");
    // Cut copies and removes the part inside the range: the clip is left in two parts.
    range(&mut s);
    tap(&mut s, Os::Windows, "Cmd+X");
    assert_eq!(at(&s), [(0, BAR / 4), (BAR / 2, BAR / 2)]);
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(at(&s), [(0, BAR)], "one undo step");
    // Delete removes without copying.
    range(&mut s);
    tap(&mut s, Os::Windows, "Delete");
    assert_eq!(at(&s), [(0, BAR / 4), (BAR / 2, BAR / 2)]);
    assert!(
        s.core().arrangement().lane_range().is_none(),
        "a deleted range is spent"
    );
}

/// `with_clips` plus a cutoff lane under the note lane of track `a`, holding one clip of a bar.
fn with_two_lanes() -> Shell<NullBackend> {
    let mut s = with_clips();
    for c in [
        SongCommand::AddAutomationLane {
            device: key("a"),
            param: "filter.cutoff".into(),
        },
        SongCommand::AddClip {
            device: key("a"),
            lane: 1,
            clip: atomik_model::Clip {
                id: ClipId(0),
                start: 0,
                length: BAR,
                offset: 0,
                loop_length: None,
                muted: false,
                scale: None,
                param_lanes: Vec::new(),
                midi: Default::default(),
                groove: None,
                follow_song_key: true,
                pattern_offset: 0,
                controllers: Vec::new(),
                name: None,
                color: None,
                grid: None,
                content: atomik_model::ClipContent::Automation(vec![
                    atomik_model::AutomationPoint {
                        tick: 0,
                        value: 500.0,
                        curve: atomik_model::Curve::Linear,
                    },
                ]),
            },
        },
    ] {
        s.core_mut().apply_command(Command::Song(c)).unwrap();
    }
    s.core_mut().after_view_change();
    s.set_focus(Pane::Arrangement);
    s
}

/// The `(start, length)` of the clips of each lane of track `a`.
fn lane_clips(s: &Shell<NullBackend>) -> Vec<Vec<(i64, i64)>> {
    let t = s.core().doc().song.track(&key("a")).unwrap().clone();
    t.lanes
        .iter()
        .map(|l| {
            let mut v: Vec<(i64, i64)> = l.clips.iter().map(|c| (c.start, c.length)).collect();
            v.sort_unstable();
            v
        })
        .collect()
}

#[test]
fn a_range_over_two_lanes_copies_cuts_deletes_and_pastes_each_part_on_its_own_lane() {
    let mut s = with_two_lanes();
    let range = |s: &mut Shell<NullBackend>| {
        s.core_mut().arrangement_mut().set_lane_ranges(
            vec![(key("a"), 0), (key("a"), 1)],
            BAR / 4,
            BAR / 2,
        );
    };
    let whole = vec![vec![(0, BAR)], vec![(0, BAR)]];
    assert_eq!(lane_clips(&s), whole);
    range(&mut s);
    assert!(s.core().has_selection(Pane::Arrangement));
    // Copy changes nothing; Paste puts the part of each lane back on that lane at the playhead.
    tap(&mut s, Os::Windows, "Cmd+C");
    assert_eq!(lane_clips(&s), whole);
    s.core_mut()
        .transport_action(atomik_ui::TransportAction::Locate(4 * BAR));
    tap(&mut s, Os::Windows, "Cmd+V");
    assert_eq!(
        lane_clips(&s),
        vec![
            vec![(0, BAR), (4 * BAR, BAR / 4)],
            vec![(0, BAR), (4 * BAR, BAR / 4)]
        ]
    );
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(lane_clips(&s), whole, "one undo step for both lanes");
    // Cut copies and removes the part inside the range from both lanes.
    range(&mut s);
    tap(&mut s, Os::Windows, "Cmd+X");
    let cut = vec![vec![(0, BAR / 4), (BAR / 2, BAR / 2)]; 2];
    assert_eq!(lane_clips(&s), cut);
    tap(&mut s, Os::Windows, "Cmd+Z");
    assert_eq!(lane_clips(&s), whole, "one undo step for both lanes");
    // Delete removes without copying.
    range(&mut s);
    tap(&mut s, Os::Windows, "Delete");
    assert_eq!(lane_clips(&s), cut);
    assert!(s.core().arrangement().lane_ranges().is_none());
}

#[test]
fn the_device_menu_runs_the_preview_command_on_a_player_only() {
    let mut s = rack3();
    add(&mut s, "atomik.arpeggiator", "arp");
    s.core_mut().after_view_change();
    let on = |items: &[(String, Option<String>, bool)]| {
        items
            .iter()
            .find(|(c, _, _)| c == "rack.preview_player")
            .map(|(_, _, e)| *e)
    };
    // An instrument is not a player: the item is listed but off.
    let items = open_menu_on(&mut s, "a");
    assert_eq!(on(&items), Some(false));
    let mut s = rack3();
    add(&mut s, "atomik.arpeggiator", "arp");
    s.core_mut().after_view_change();
    // A player has it on, and the item runs the command on it. The shell of a test has no audio
    // engine, so the command answers that previewing needs one (the engine side is in the app
    // core tests).
    let arp = plate(&s, "arp");
    let items = open_menu(&mut s, arp);
    assert_eq!(on(&items), Some(true));
    let at = s
        .context_menu()
        .unwrap()
        .item_center("rack.preview_player")
        .unwrap();
    click(&mut s, at, Modifiers::NONE);
    assert!(
        s.core()
            .last_rejection()
            .is_some_and(|m| m.contains("Previewing needs audio")),
        "{:?}",
        s.core().last_rejection()
    );
}
