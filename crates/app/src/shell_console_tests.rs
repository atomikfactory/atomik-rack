//! `Shell` console hosting: the console in the lower pane, F5 /
//! Shift+F5, the Mixer menu and the per-frame meter feed. Headless (null audio backend).

use super::*;
use crate::commands::MenuEntry;
use crate::session::NullBackend;
use atomik_model::{Command, ConsoleCommand, DeviceKey};
use atomik_ui::{ConsoleButton, Key, Modifiers, PointerButton};

fn shell_at(ui_state_path: Option<PathBuf>) -> Shell<NullBackend> {
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(atomik_ui::keymap::Os::Windows),
            profile: None,
            in_window_menu: true,
            settings_path: None,
            ui_state_path,
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::Resize(Size::new(1200.0, 800.0)));
    s
}

fn shell() -> Shell<NullBackend> {
    shell_at(None)
}

fn key(key: Key, modifiers: Modifiers) -> UiEvent {
    UiEvent::Key {
        key,
        modifiers,
        pressed: true,
    }
}

/// A key press and its release (a held key would be a repeat).
fn tap(s: &mut Shell<NullBackend>, k: Key, modifiers: Modifiers) {
    s.handle(&key(k.clone(), modifiers));
    s.handle(&UiEvent::Key {
        key: k,
        modifiers,
        pressed: false,
    });
}

fn click(s: &mut Shell<NullBackend>, p: Point) {
    s.handle(&UiEvent::PointerDown {
        pos: p,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
        clicks: 1,
    });
    s.handle(&UiEvent::PointerUp {
        pos: p,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
}

fn add_synth(s: &mut Shell<NullBackend>, k: &str) {
    s.core_mut()
        .apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: "atomik.poly-synth".into(),
            key: Some(DeviceKey(k.into())),
        })
        .unwrap();
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atomik-app-console-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn f5_swaps_the_arrangement_and_the_console_in_the_lower_pane() {
    let mut s = shell();
    assert_eq!(s.lower_pane(), Pane::Arrangement);
    tap(&mut s, Key::F(5), Modifiers::NONE);
    assert_eq!(s.lower_pane(), Pane::Console);
    let l = s.layout();
    assert_eq!(Some(s.core().console().bounds()), l.song);
    assert!(l.rack.height() > 0.0, "the rack stays above");
    assert!(s.menu_state().console);
    tap(&mut s, Key::F(5), Modifiers::NONE);
    assert_eq!(s.lower_pane(), Pane::Arrangement);
    assert!(!s.menu_state().console);
}

#[test]
fn f5_shows_the_song_area_when_it_was_hidden() {
    let mut s = shell();
    s.execute(AppCommand::ToggleSong);
    assert!(s.layout().song.is_none());
    tap(&mut s, Key::F(5), Modifiers::NONE);
    assert!(s.layout().song.is_some());
    assert_eq!(s.lower_pane(), Pane::Console);
}

#[test]
fn shift_f5_maximises_the_console_over_the_rack_and_restores_it() {
    let mut s = shell();
    tap(&mut s, Key::F(5), Modifiers::SHIFT);
    assert_eq!(s.lower_pane(), Pane::Console);
    assert!(s.menu_state().console_maximised);
    let l = s.layout();
    let song = l.song.unwrap();
    assert_eq!(l.rack.height(), 0.0);
    assert!(l.divider.is_none());
    assert_eq!(song.y0, MENU_BAR_HEIGHT, "from the menu bar down");
    assert_eq!(song.y1, l.transport.y0, "to the transport bar");
    assert_eq!(s.core().console().bounds(), song);
    // Clicks at the top of the window reach the console, not the rack.
    assert_eq!(
        s.hit_pane(Point::new(300.0, MENU_BAR_HEIGHT + 20.0)),
        Some(Pane::Console)
    );
    tap(&mut s, Key::F(5), Modifiers::SHIFT);
    assert!(!s.menu_state().console_maximised);
    assert!(s.layout().rack.height() > 0.0);
    assert_eq!(s.lower_pane(), Pane::Console, "restored, still showing");
    // F5 while maximised hides the console and un-maximises.
    tap(&mut s, Key::F(5), Modifiers::SHIFT);
    tap(&mut s, Key::F(5), Modifiers::NONE);
    assert_eq!(s.lower_pane(), Pane::Arrangement);
    assert!(!s.menu_state().console_maximised);
}

#[test]
fn the_console_toolbar_buttons_toggle_and_maximise() {
    let mut s = shell();
    add_synth(&mut s, "a");
    s.execute(AppCommand::ToggleConsole);
    let max = s
        .core()
        .console()
        .button_center(ConsoleButton::Maximise)
        .unwrap();
    click(&mut s, max);
    assert!(s.menu_state().console_maximised);
    let arrange = s
        .core()
        .console()
        .button_center(ConsoleButton::Arrange)
        .unwrap();
    click(&mut s, arrange);
    assert_eq!(s.lower_pane(), Pane::Arrangement);
    assert!(!s.menu_state().console_maximised);
}

#[test]
fn clicking_the_console_focuses_it_and_keys_go_there() {
    let mut s = shell();
    add_synth(&mut s, "a");
    s.execute(AppCommand::ToggleConsole);
    let song = s.layout().song.unwrap();
    click(&mut s, Point::new(song.x0 + 40.0, song.y1 - 40.0));
    assert_eq!(s.focus(), Pane::Console);
    assert!(s.core().console().focused());
    s.execute(AppCommand::ToggleConsole);
    assert_ne!(s.focus(), Pane::Console, "a hidden pane loses the focus");
}

#[test]
fn the_mixer_menu_and_the_view_menu_without_a_console_devices_switch() {
    let s = shell();
    let model = s.menu_model();
    let titles: Vec<_> = model.iter().map(|m| m.title).collect();
    assert_eq!(
        titles,
        [
            "File",
            "Edit",
            "View",
            "Transport",
            "Mixer",
            "Analyze",
            "Create",
            "Track",
            "Audio",
            "Options",
            "Window",
            "Help"
        ]
    );
    let mixer: Vec<_> = model[4]
        .items()
        .map(|i| (i.label.as_ref(), i.shortcut.as_deref()))
        .collect();
    assert_eq!(
        mixer,
        [
            ("Console", Some("F5")),
            ("Maximise Console", Some("Shift+F5")),
            ("Add Channel\u{2026}", None),
            ("Route to New Output Bus", Some("Ctrl+G")),
            ("Create Parallel Channel", None),
            ("Delete Channel", None),
            ("By Name", None),
            ("By Type", None),
            ("By Track Order", None),
            ("Create VCA from Selection", None),
            ("Create VCA from Folder", None),
            ("Route Folder to New Bus", None),
            ("Stop Routing Folder", None),
            ("Add to VCA", None),
            ("Remove from VCA", None),
            ("Delete VCA", None),
            ("Route Group to New Bus", None),
            ("Stop Routing Group", None),
            ("Nest Group in Group", None),
            ("Take Group Out of Group", None),
            ("Link Faders", None),
            ("Toggle Polarity", None),
            ("Bypass All Inserts", None),
            ("Clear Inserts", None),
            ("Copy Channel Settings", None),
            ("Paste Channel Settings", None),
            ("Reset Channel", None),
            ("Lock / Unlock Channel", None),
            ("Store Snapshot", None),
            ("Update Snapshot", None),
            ("Recall Snapshot", None),
            ("Recall Next Snapshot", Some("Ctrl+Alt+PageDown")),
            ("Recall Previous Snapshot", Some("Ctrl+Alt+PageUp")),
            ("Morph to Next Snapshot", None),
            ("Morph to Previous Snapshot", None),
            ("1 Second", None),
            ("2 Seconds", None),
            ("4 Seconds", None),
            ("8 Seconds", None),
            ("Snapshot Includes Effects", None),
            ("Compare A/B", Some("Ctrl+Alt+B")),
            ("End Compare", None),
            ("Delete Snapshot", None),
            ("Delay Compensation", None),
            ("Align Returns", None),
            ("Sends Follow Bus", None),
            ("Peak Meters", None),
            ("PPM Meters", None),
            ("VU Meters", None),
            ("MIDI Learn", None),
            ("MIDI Mappings\u{2026}", None),
            ("Previous track", None),
            ("Next track", None),
            ("Undo", None),
            ("Redo", None),
            ("Previous preset", None),
            ("Next preset", None),
            ("Lock Surfaces to Selection", None),
            ("Export MIDI Mapping Preset\u{2026}", None),
            ("Import MIDI Mapping Preset\u{2026}", None),
            ("Clear MIDI Mappings", None),
            ("Macros\u{2026}", None),
            ("New Macro Bank", None),
        ]
    );
    assert!(model[4].entries.contains(&MenuEntry::Separator));
    let view: Vec<_> = model[2].items().map(|i| i.label.as_ref()).collect();
    assert!(
        !view.contains(&"Show Console Devices in Rack"),
        "the console devices are always in the rack: {view:?}"
    );
    assert!(view.contains(&"Show Console Links"), "{view:?}");
}

#[test]
fn the_analyze_menu_gathers_the_analysis_tools_and_the_reference_panel_is_one_click_in() {
    let s = shell();
    let model = s.menu_model();
    assert_eq!(model[5].title, "Analyze", "Analyze follows Mixer");
    let analyze = &model[5];
    let rows: Vec<_> = analyze
        .items()
        .map(|i| (i.label.as_ref(), i.shortcut.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("Sound Analyst\u{2026}", None),
            ("Reference Panel\u{2026}", None),
            ("Listen to Reference", Some("Ctrl+Shift+R")),
            ("Add Reference Track\u{2026}", None),
            ("Reference 1", None),
            ("Next Reference Track", None),
            ("Remove Reference Track", None),
            ("Start at Playhead Position", None),
            ("Follow Playhead", None),
            ("Match Reference Level", None),
            ("Full Range", None),
            ("Sub", None),
            ("Low", None),
            ("Mid", None),
            ("High", None),
            ("Left and Right", None),
            ("Mid", None),
            ("Side", None),
            ("Headphones", None),
            ("Small Speaker", None),
            ("Club Sub", None),
            ("Mono", None),
            ("Check Mix\u{2026}", None),
            ("Masking Map\u{2026}", None),
            ("Kick and Bass Check\u{2026}", None),
            ("Will the Bass Read?\u{2026}", None),
            ("Find Repetition\u{2026}", None),
            ("Delivery Targets\u{2026}", None),
            ("Bounce Channels to Tracks", None),
            ("Bounce Channels to Tracks (Before Fader)", None),
            ("Bounce Channels to Tracks (Dry)", None),
            ("Mute Originals", None),
        ]
    );
    // The panel is a row of the menu itself, not buried in the Reference submenu.
    assert!(
        analyze
            .entries
            .iter()
            .any(|e| matches!(e, MenuEntry::Item(i) if i.is(AppCommand::ReferencePanel)))
    );
}

#[test]
fn the_console_links_choice_persists_in_ui_state_and_the_retired_devices_key_is_ignored() {
    let path = temp("ui-state-notice.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    assert!(!s.core().view().show_console_links());
    assert!(!s.menu_state().console_links);
    s.execute(AppCommand::ToggleConsoleLinks);
    assert!(s.core().view().show_console_links());
    assert!(s.menu_state().console_links);
    s.flush_ui_state();
    let saved = UiState::load(&path);
    assert!(saved.show_console_links);

    // A new start reads it back.
    let s2 = shell_at(Some(path.clone()));
    assert!(s2.core().view().show_console_links());

    // A file from before the update has no keys: links off. A file that still carries the
    // retired switch of the console devices loads, and the rack shows them all the same.
    std::fs::write(
        &path,
        r#"{"rack_split": 0.4, "show_console_devices": false}"#,
    )
    .unwrap();
    let s3 = shell_at(Some(path.clone()));
    assert!(!s3.core().view().show_console_links());
    assert_eq!(
        s3.core().last_rejection(),
        None,
        "no notice for an old file"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn the_view_toggles_are_registry_commands_with_menu_items() {
    let mut s = shell();
    let links = s
        .menu_model()
        .iter()
        .flat_map(|m| m.items())
        .find(|i| i.label == "Show Console Links")
        .map(|i| (i.app_command().unwrap(), i.checked));
    assert_eq!(links, Some((AppCommand::ToggleConsoleLinks, Some(false))));
    assert_eq!(
        AppCommand::ToggleConsoleLinks.command_id(),
        Some(("view.toggle_console_links", None))
    );
    // The command runs through the key and menu path (no default key, so by id).
    s.execute(AppCommand::ToggleConsoleLinks);
    s.execute(AppCommand::ToggleConsoleLinks);
    assert!(!s.core().view().show_console_links());
}

#[test]
fn the_rack_navigator_toggles_from_the_view_menu_and_persists_in_ui_state() {
    let path = temp("ui-state-navigator.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    // On by default: the strip is there and the View menu item is checked.
    assert!(s.core().view().navigator_visible());
    assert!(s.menu_state().rack_navigator);
    let item = s
        .menu_model()
        .iter()
        .flat_map(|m| m.items())
        .find(|i| i.label == "Rack Navigator")
        .map(|i| (i.app_command().unwrap(), i.checked));
    assert_eq!(item, Some((AppCommand::ToggleRackNavigator, Some(true))));
    assert_eq!(
        AppCommand::ToggleRackNavigator.command_id(),
        Some(("view.toggle_rack_navigator", None))
    );
    s.execute(AppCommand::ToggleRackNavigator);
    assert!(!s.core().view().navigator_visible());
    assert!(!s.menu_state().rack_navigator);
    s.flush_ui_state();
    assert!(!UiState::load(&path).show_rack_navigator);
    // A new start reads it back; a file from before the update shows the strip.
    assert!(
        !shell_at(Some(path.clone()))
            .core()
            .view()
            .navigator_visible()
    );
    std::fs::write(&path, r#"{"rack_split": 0.4}"#).unwrap();
    assert!(
        shell_at(Some(path.clone()))
            .core()
            .view()
            .navigator_visible()
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn deleting_the_master_says_why_and_changes_nothing() {
    let mut s = shell();
    add_synth(&mut s, "a");
    let master = s.core().doc().console.master.clone().unwrap();
    let before = s.core().doc().clone();
    s.core_mut().view_mut().set_selected(Some(master));
    s.execute(AppCommand::Delete);
    assert_eq!(
        s.core().last_rejection(),
        Some("The Master Section cannot be deleted")
    );
    assert_eq!(s.core().doc(), &before);
}

#[test]
fn the_context_menu_gates_the_master_and_use_as_send_effect() {
    let mut s = shell();
    add_synth(&mut s, "a");
    s.core_mut()
        .apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: "atomik.reverb".into(),
            key: Some(DeviceKey("verb".into())),
        })
        .unwrap();
    let master = s.core().doc().console.master.clone().unwrap();
    s.core_mut().view_mut().set_selected(Some(master));
    let e = s.menu_enable(Pane::Rack);
    assert!(e.master_only, "the master alone cannot be cut or deleted");
    assert!(!e.assign_send, "the master is not an effect");
    s.core_mut()
        .view_mut()
        .set_selected(Some(DeviceKey("verb".into())));
    let e = s.menu_enable(Pane::Rack);
    assert!(!e.master_only && e.assign_send, "{e:?}");
    // Once it is on a return the item is disabled.
    s.core_mut()
        .apply_command(Command::Console(ConsoleCommand::SetReturn {
            slot: 0,
            effect: Some(DeviceKey("verb".into())),
        }))
        .unwrap();
    assert!(!s.menu_enable(Pane::Rack).assign_send);
}

#[test]
fn delay_compensation_toggles_the_document_switch() {
    let mut s = shell();
    add_synth(&mut s, "a");
    assert!(s.menu_state().compensation);
    s.execute(AppCommand::ToggleCompensation);
    assert!(!s.core().doc().console.compensation);
    assert!(!s.core().topology().compensation());
    assert!(!s.menu_state().compensation);
    s.execute(AppCommand::Undo);
    assert!(s.core().doc().console.compensation);
}

#[test]
fn align_returns_toggles_the_document_switch_and_reaches_the_routing() {
    let mut s = shell();
    add_synth(&mut s, "a");
    // The test shell starts from a plain document: off.
    assert!(!s.menu_state().align_returns);
    assert!(!s.core().topology().align_inputs());
    s.execute(AppCommand::ToggleReturnAlignment);
    assert!(s.core().doc().console.align_returns);
    assert!(s.core().topology().align_inputs());
    assert!(s.menu_state().align_returns);
    s.execute(AppCommand::Undo);
    assert!(!s.core().doc().console.align_returns);
    assert!(!s.core().topology().align_inputs());
}

#[test]
fn add_channel_shows_the_console_and_opens_its_picker() {
    let mut s = shell();
    add_synth(&mut s, "a");
    let channel = s.core().doc().console.channels[0].channel.clone();
    s.core_mut()
        .apply_command(Command::Console(ConsoleCommand::RemoveChannel { channel }))
        .unwrap();
    s.execute(AppCommand::AddChannel);
    assert_eq!(s.lower_pane(), Pane::Console);
    let items = s.core().console().menu_items();
    assert!(!items.is_empty(), "the add-channel picker is open");
}

#[test]
fn add_channel_with_every_instrument_channelled_still_offers_an_empty_channel() {
    let mut s = shell();
    add_synth(&mut s, "a");
    assert_eq!(s.core().doc().console.channels.len(), 1);
    s.execute(AppCommand::AddChannel);
    assert_eq!(s.core().console().menu_items(), ["Empty Mix Channel"]);
}

fn fold(s: &mut Shell<NullBackend>, key: &DeviceKey, folded: bool) {
    s.core_mut()
        .apply_command(Command::SetFolded {
            key: key.clone(),
            folded,
        })
        .unwrap();
}

#[test]
fn frames_feed_the_meters_only_while_the_console_or_a_mix_panel_shows() {
    let mut s = shell();
    add_synth(&mut s, "a");
    let ch = s.core().doc().console.channels[0].channel.clone();
    // Folded strips and a folded master draw no panel and the console is hidden: nothing reads
    // the meters.
    let master = s.core().doc().console.master.clone().unwrap();
    fold(&mut s, &ch, true);
    fold(&mut s, &master, true);
    assert!(!s.core().view().shows_mix_panels());
    s.frame_at(0.0);
    assert!(s.core().console().meter(&ch).is_none(), "hidden: not fed");
    // The console shows.
    s.execute(AppCommand::ToggleConsole);
    s.frame_at(0.1);
    s.frame_at(0.2);
    assert!(s.core().console().meter(&ch).is_some());
}

#[test]
fn an_open_mix_channel_panel_in_the_rack_gets_the_meter_feed_without_the_console() {
    let mut s = shell();
    add_synth(&mut s, "a");
    let ch = s.core().doc().console.channels[0].channel.clone();
    fold(&mut s, &ch, false);
    assert!(s.core().view().shows_mix_panels());
    assert_ne!(s.lower_pane(), Pane::Console);
    s.frame_at(0.0);
    s.frame_at(0.1);
    assert!(
        s.core().console().meter(&ch).is_some(),
        "the rack's panel reads the same meters"
    );
}

#[test]
fn the_console_state_is_saved_in_the_ui_state() {
    let path = temp("ui-state.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    s.execute(AppCommand::MaximiseConsole);
    s.flush_ui_state();
    let t = shell_at(Some(path.clone()));
    assert_eq!(t.lower_pane(), Pane::Console);
    assert!(t.menu_state().console_maximised);
    std::fs::remove_file(&path).ok();
}

#[test]
fn the_shell_paints_the_console_pane() {
    let mut s = shell();
    add_synth(&mut s, "a");
    s.execute(AppCommand::ToggleConsole);
    let mut list = atomik_ui::DisplayList::new();
    s.paint(&mut list);
    assert!(!s.needs_repaint());
    s.execute(AppCommand::MaximiseConsole);
    let mut list = atomik_ui::DisplayList::new();
    s.paint(&mut list);
}

#[test]
fn the_console_view_knows_when_it_is_maximised() {
    let path = temp("ui-state-max.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    assert!(!s.core().console().maximised());
    tap(&mut s, Key::F(5), Modifiers::SHIFT);
    assert!(s.core().console().maximised(), "MAX is lit");
    tap(&mut s, Key::F(5), Modifiers::SHIFT);
    assert!(!s.core().console().maximised());
    s.execute(AppCommand::MaximiseConsole);
    s.execute(AppCommand::ToggleConsole);
    assert!(!s.core().console().maximised(), "hiding un-maximises");
    s.execute(AppCommand::MaximiseConsole);
    s.flush_ui_state();
    // Restored from ui-state.json at start.
    let t = shell_at(Some(path.clone()));
    assert!(t.core().console().maximised());
    // Hiding the song area shows the normal layout.
    let mut t = t;
    t.execute(AppCommand::ToggleSong);
    assert!(!t.core().console().maximised());
    std::fs::remove_file(&path).ok();
}

#[test]
fn file_new_in_the_shell_makes_the_starter_project_and_is_confirmed_when_dirty() {
    let mut s = shell();
    add_synth(&mut s, "lead");
    assert!(s.core().is_dirty());
    // Dirty: New asks first.
    let requests = s.execute(AppCommand::New);
    assert!(requests.iter().any(|r| matches!(
        r,
        ShellRequest::ConfirmSave {
            then: PendingAction::Command(AppCommand::New)
        }
    )));
    s.confirmed(AppCommand::New);
    assert_eq!(
        atomik_model::save_project(s.core().doc()),
        atomik_model::save_project(&atomik_model::new_project_doc())
    );
    assert!(!s.core().is_dirty());
    // The master shows in the rack, first after Audio I/O.
    assert!(
        s.core()
            .view()
            .plate_center(&DeviceKey("master".into()))
            .is_some()
    );
    assert_eq!(s.core().doc().devices.len(), 1);
    assert_eq!(s.core().doc().devices[0].key, DeviceKey("master".into()));
}

// ---------------------------------------------------------------- keys and the text owner

use atomik_ui::keymap::{Context, ContextStack};

/// A console with `n` synth channels on show and focused.
fn console_with(n: usize) -> Shell<NullBackend> {
    let mut s = shell();
    for i in 0..n {
        add_synth(&mut s, &format!("s{i}"));
    }
    s.execute(AppCommand::ToggleConsole);
    s.set_focus(Pane::Console);
    s
}

fn first_channel(s: &Shell<NullBackend>) -> DeviceKey {
    s.core().doc().console.channels[0].channel.clone()
}

fn param(s: &Shell<NullBackend>, device: &DeviceKey, name: &str) -> f32 {
    // An untouched parameter is absent from the document: the fader sits at unity.
    s.core()
        .doc()
        .device(device)
        .unwrap()
        .params
        .get(name)
        .copied()
        .unwrap_or(0.75)
}

#[test]
fn the_console_context_is_mixer_until_a_name_is_typed() {
    let mut s = console_with(1);
    assert_eq!(s.context_stack(), ContextStack::new(&[Context::Mixer]));
    let channel = first_channel(&s);
    assert!(s.core_mut().console_mut().begin_rename(&channel));
    assert_eq!(
        s.context_stack(),
        ContextStack::new(&[Context::Text, Context::Mixer])
    );
    assert!(s.context_stack().is_text());
    tap(&mut s, Key::Escape, Modifiers::NONE);
    assert_eq!(s.context_stack(), ContextStack::new(&[Context::Mixer]));
}

#[test]
fn space_and_delete_do_not_leak_out_of_a_console_name() {
    let mut s = console_with(1);
    let channel = first_channel(&s);
    let devices = s.core().doc().devices.len();
    assert!(s.core_mut().console_mut().begin_rename(&channel));
    s.core_mut().select(Some(DeviceKey("s0".into())));
    for k in [Key::Space, Key::Delete, Key::Backspace, Key::Char('r')] {
        tap(&mut s, k, Modifiers::NONE);
    }
    assert!(!s.core().is_playing(), "Space is a typed space, not play");
    assert!(!s.core().is_recording());
    assert_eq!(
        s.core().doc().devices.len(),
        devices,
        "Delete deleted nothing"
    );
    assert!(
        s.core().console().is_text_owner(),
        "typing does not end the edit"
    );
}

#[test]
fn enter_renames_and_escape_cancels_through_the_shell() {
    let mut s = console_with(1);
    let channel = first_channel(&s);
    let name = |s: &Shell<NullBackend>| {
        s.core()
            .doc()
            .device(&DeviceKey("s0".into()))
            .unwrap()
            .name
            .clone()
    };
    assert!(s.core_mut().console_mut().begin_rename(&channel));
    for _ in 0..40 {
        tap(&mut s, Key::Backspace, Modifiers::NONE);
    }
    for c in "Lead".chars() {
        tap(&mut s, Key::Char(c), Modifiers::NONE);
    }
    tap(&mut s, Key::Escape, Modifiers::NONE);
    assert!(!s.core().console().is_text_owner());
    assert_ne!(name(&s), "Lead", "Escape cancels");
    assert!(s.core_mut().console_mut().begin_rename(&channel));
    for _ in 0..40 {
        tap(&mut s, Key::Backspace, Modifiers::NONE);
    }
    for c in "Lead".chars() {
        tap(&mut s, Key::Char(c), Modifiers::NONE);
    }
    tap(&mut s, Key::Enter, Modifiers::NONE);
    assert!(!s.core().console().is_text_owner());
    assert_eq!(name(&s), "Lead", "Enter commits");
    assert!(s.core().document().can_undo());
}

#[test]
fn a_command_chord_no_binding_took_is_not_typed_into_a_console_name() {
    let mut s = console_with(1);
    let channel = first_channel(&s);
    assert!(s.core_mut().console_mut().begin_rename(&channel));
    let before = s.core().console().rename_text().unwrap().to_string();
    // Ctrl+Shift+Q has no binding in any profile (Ctrl+Alt is AltGr, which types).
    tap(
        &mut s,
        Key::Char('q'),
        Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::NONE
        },
    );
    assert_eq!(s.core().console().rename_text(), Some(before.as_str()));
}

#[test]
fn a_command_chord_still_runs_while_a_console_name_is_typed() {
    let mut s = console_with(1);
    let channel = first_channel(&s);
    assert!(s.core_mut().console_mut().begin_rename(&channel));
    let shown = s.menu_state().console;
    tap(&mut s, Key::F(5), Modifiers::NONE);
    assert_ne!(s.menu_state().console, shown, "F5 is not typing");
}

#[test]
fn the_arrows_are_mixer_commands_that_step_the_focused_control_and_scroll() {
    let mut s = console_with(12);
    let channel = first_channel(&s);
    let p = s
        .core()
        .console()
        .control_center(&channel, "fader")
        .unwrap();
    click(&mut s, p);
    let v0 = param(&s, &channel, "fader");
    tap(&mut s, Key::Up, Modifiers::NONE);
    let v1 = param(&s, &channel, "fader");
    assert!(v1 > v0, "Up raises the focused fader");
    tap(&mut s, Key::Down, Modifiers::NONE);
    assert!(param(&s, &channel, "fader") < v1);
    tap(&mut s, Key::Down, Modifiers::SHIFT);
    tap(&mut s, Key::PageUp, Modifiers::NONE);
    assert_eq!(s.core().console().scroll_x(), 0.0);
    // The shell of these tests resolves chords as Windows does, whatever the host: the command
    // role is Ctrl there, so Ctrl is held on every host.
    tap(&mut s, Key::Right, Modifiers::CTRL);
    let one = s.core().console().scroll_x();
    assert!(one > 0.0, "Ctrl+Right scrolls the strips");
    tap(&mut s, Key::End, Modifiers::NONE);
    assert!(s.core().console().scroll_x() > one);
    tap(&mut s, Key::Home, Modifiers::NONE);
    assert_eq!(s.core().console().scroll_x(), 0.0);
}

#[test]
fn the_mixer_keys_only_run_in_the_console() {
    let mut s = console_with(12);
    s.set_focus(Pane::Rack);
    tap(&mut s, Key::Right, Modifiers::NONE);
    assert_eq!(s.core().console().scroll_x(), 0.0);
}

#[test]
fn the_arrows_select_strips_and_select_all_and_a_ganged_fader_is_one_undo_step() {
    let mut s = console_with(3);
    let strips = s.core().console().strip_keys();
    tap(&mut s, Key::Right, Modifiers::NONE);
    assert_eq!(s.core().console().selected_strips(), [strips[0].clone()]);
    tap(&mut s, Key::Right, Modifiers::SHIFT);
    assert_eq!(s.core().console().selected_strips(), strips[..2]);
    s.execute(AppCommand::SelectAll);
    assert_eq!(s.core().console().selected_strips().len(), strips.len());
    // Drag the first fader: every selected fader follows, and one undo puts them all back.
    let before: Vec<f32> = strips.iter().map(|k| param(&s, k, "fader")).collect();
    let depth = s.core().document().undo_depth();
    let p = s
        .core()
        .console()
        .control_center(&strips[0], "fader")
        .unwrap();
    s.handle(&UiEvent::PointerDown {
        pos: p,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
        clicks: 1,
    });
    for dy in [10.0, 20.0, 30.0] {
        s.handle(&UiEvent::PointerMove {
            pos: Point::new(p.x, p.y + dy),
            modifiers: Modifiers::NONE,
        });
    }
    s.handle(&UiEvent::PointerUp {
        pos: Point::new(p.x, p.y + 30.0),
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    let after: Vec<f32> = strips.iter().map(|k| param(&s, k, "fader")).collect();
    assert!(after.iter().zip(&before).all(|(a, b)| a < b), "{after:?}");
    assert_eq!(s.core().document().undo_depth(), depth + 1);
    s.execute(AppCommand::Undo);
    let undone: Vec<f32> = strips.iter().map(|k| param(&s, k, "fader")).collect();
    assert_eq!(undone, before);
}
#[test]
fn ctrl_g_routes_the_selected_instruments_to_a_new_output_bus() {
    use atomik_model::console::OutputDest;
    let mut s = shell();
    add_synth(&mut s, "a");
    add_synth(&mut s, "b");
    s.core_mut()
        .view_mut()
        .set_selection(&[DeviceKey("a".into())], Some(&DeviceKey("a".into())));
    tap(&mut s, Key::Char('g'), Modifiers::CTRL);
    let doc = s.core().doc();
    assert_eq!(doc.console.buses.len(), 1);
    let ch = doc
        .console
        .channel_of(&DeviceKey("a".into()))
        .unwrap()
        .channel
        .clone();
    assert_eq!(
        atomik_model::console::output_dest(doc, &ch),
        OutputDest::Bus(doc.console.buses[0].bus.clone())
    );
    let other = doc
        .console
        .channel_of(&DeviceKey("b".into()))
        .unwrap()
        .channel
        .clone();
    assert_eq!(
        atomik_model::console::output_dest(doc, &other),
        OutputDest::Master
    );
}

#[test]
fn route_to_new_bus_is_a_mixer_menu_item_with_the_shortcut() {
    let s = shell();
    let menus = s.menu_model();
    let mixer = menus.iter().find(|m| m.title == "Mixer").unwrap();
    let item = mixer
        .items()
        .find(|i| i.is(AppCommand::RouteToNewBus))
        .expect("in the Mixer menu");
    assert_eq!(item.label, "Route to New Output Bus");
    assert_eq!(item.shortcut.as_deref(), Some("Ctrl+G"));
    assert_eq!(
        AppCommand::RouteToNewBus.command_id(),
        Some(("mixer.route_to_new_bus", None))
    );
    assert_eq!(
        AppCommand::from_command("mixer.route_to_new_bus", None),
        Some(AppCommand::RouteToNewBus)
    );
}

#[test]
fn the_console_is_a_text_context_while_a_bus_name_is_edited() {
    let mut s = shell();
    add_synth(&mut s, "a");
    s.core_mut()
        .apply_command(Command::Console(ConsoleCommand::CreateBus {
            name: "Drums".into(),
            dest: atomik_model::console::OutputDest::Master,
        }))
        .unwrap();
    tap(&mut s, Key::F(5), Modifiers::NONE);
    let bus = DeviceKey("bus".into());
    let p = s
        .core()
        .console()
        .name_center(&bus)
        .expect("bus strip shown");
    s.handle(&UiEvent::PointerDown {
        pos: p,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
        clicks: 2,
    });
    assert!(s.core().console().is_text_owner());
    assert!(s.context_stack().is_text());
    // Letters go to the name, not to a command; Enter commits through the core.
    for ch in "xy".chars() {
        tap(&mut s, Key::Char(ch), Modifiers::NONE);
    }
    assert_eq!(s.core().console().rename_text(), Some("Drumsxy"));
    tap(&mut s, Key::Enter, Modifiers::NONE);
    assert_eq!(s.core().doc().console.buses[0].name, "Drumsxy");
    assert!(!s.core().console().is_text_owner());
}

fn click_with(s: &mut Shell<NullBackend>, p: Point, modifiers: Modifiers, clicks: u8) {
    s.handle(&UiEvent::PointerDown {
        pos: p,
        button: PointerButton::Primary,
        modifiers,
        clicks,
    });
    s.handle(&UiEvent::PointerUp {
        pos: p,
        button: PointerButton::Primary,
        modifiers,
    });
}

/// A shell with the console shown and synths `a` and `b`; their channel keys.
fn console_with_two_channels() -> (Shell<NullBackend>, DeviceKey, DeviceKey) {
    let mut s = shell();
    add_synth(&mut s, "a");
    add_synth(&mut s, "b");
    s.execute(AppCommand::ToggleConsole);
    let doc = s.core().doc();
    let ch = |k: &str| {
        doc.console
            .channel_of(&DeviceKey(k.into()))
            .unwrap()
            .channel
            .clone()
    };
    let (a, b) = (ch("a"), ch("b"));
    (s, a, b)
}

fn click_name(s: &mut Shell<NullBackend>, strip: &DeviceKey, modifiers: Modifiers, clicks: u8) {
    let p = s.core().console().name_center(strip).expect("strip shown");
    click_with(s, p, modifiers, clicks);
}

#[test]
fn a_plain_click_on_one_strip_moves_the_focus_to_the_rack() {
    let (mut s, a, _) = console_with_two_channels();
    click_name(&mut s, &a, Modifiers::NONE, 1);
    assert_eq!(s.core().console().selected_strips(), [a]);
    assert_eq!(s.focus(), Pane::Rack);
    assert!(!s.core().console().focused());
}

#[test]
fn a_multi_select_click_keeps_the_console_focus_and_ctrl_g_routes_every_strip() {
    use atomik_model::console::OutputDest;
    let (mut s, a, b) = console_with_two_channels();
    click_name(&mut s, &a, Modifiers::CTRL, 1);
    assert_eq!(
        s.focus(),
        Pane::Console,
        "a modifier click keeps the console"
    );
    click_name(&mut s, &b, Modifiers::CTRL, 1);
    assert_eq!(s.core().console().selected_strips().len(), 2);
    assert_eq!(s.focus(), Pane::Console);
    tap(&mut s, Key::Char('g'), Modifiers::CTRL);
    let doc = s.core().doc();
    assert_eq!(doc.console.buses.len(), 1);
    let bus = doc.console.buses[0].bus.clone();
    for ch in [&a, &b] {
        assert_eq!(
            atomik_model::console::output_dest(doc, ch),
            OutputDest::Bus(bus.clone())
        );
    }
}

#[test]
fn shift_range_and_double_click_rename_keep_the_console_focus() {
    let (mut s, a, b) = console_with_two_channels();
    click_name(&mut s, &a, Modifiers::SHIFT, 1);
    click_name(&mut s, &b, Modifiers::SHIFT, 1);
    assert_eq!(s.focus(), Pane::Console);
    // Back to one plain click (rack focus), then a double-click edits the name in the console.
    click_name(&mut s, &a, Modifiers::NONE, 1);
    assert_eq!(s.focus(), Pane::Rack);
    click_name(&mut s, &a, Modifiers::NONE, 2);
    assert_eq!(s.focus(), Pane::Console);
    assert!(s.core().console().is_text_owner());
}

#[test]
fn the_vca_commands_are_mixer_menu_items_without_keys_and_name_a_group_by_id() {
    let s = shell();
    let menus = s.menu_model();
    let mixer = menus.iter().find(|m| m.title == "Mixer").unwrap();
    for (label, command, id) in [
        (
            "Create VCA from Selection",
            AppCommand::CreateVca,
            "mixer.create_vca",
        ),
        ("Add to VCA", AppCommand::AddToVca(None), "mixer.add_to_vca"),
        (
            "Remove from VCA",
            AppCommand::RemoveFromVca,
            "mixer.remove_from_vca",
        ),
        (
            "Delete VCA",
            AppCommand::DeleteVca(None),
            "mixer.delete_vca",
        ),
        (
            "Route Group to New Bus",
            AppCommand::RouteVca(None),
            "mixer.route_vca",
        ),
        (
            "Stop Routing Group",
            AppCommand::UnrouteVca(None),
            "mixer.unroute_vca",
        ),
        (
            "Nest Group in Group",
            AppCommand::NestVca(None),
            "mixer.nest_vca",
        ),
        (
            "Take Group Out of Group",
            AppCommand::UnnestVca(None),
            "mixer.unnest_vca",
        ),
    ] {
        let item = mixer
            .items()
            .find(|i| i.is(command))
            .unwrap_or_else(|| panic!("{label} is in the Mixer menu"));
        assert_eq!(item.label, label);
        assert_eq!(item.shortcut, None, "no default key");
        assert!(!item.enabled, "nothing is selected, and there is no group");
        assert_eq!(command.command_id(), Some((id, None)));
        assert_eq!(AppCommand::from_command(id, None), Some(command));
    }
    // The group is the argument; a command that names one has no static id.
    assert_eq!(
        AppCommand::from_command("mixer.add_to_vca", Some("3")),
        Some(AppCommand::AddToVca(Some(3)))
    );
    assert_eq!(
        AppCommand::from_command("mixer.delete_vca", Some("7")),
        Some(AppCommand::DeleteVca(Some(7)))
    );
    assert_eq!(
        AppCommand::from_command("mixer.route_vca", Some("2")),
        Some(AppCommand::RouteVca(Some(2)))
    );
    assert_eq!(
        AppCommand::from_command("mixer.unroute_vca", Some("2")),
        Some(AppCommand::UnrouteVca(Some(2)))
    );
    assert_eq!(AppCommand::RouteVca(Some(2)).command_id(), None);
    assert_eq!(
        AppCommand::from_command("mixer.nest_vca", Some("2")),
        Some(AppCommand::NestVca(Some(2)))
    );
    assert_eq!(
        AppCommand::from_command("mixer.unnest_vca", Some("2")),
        Some(AppCommand::UnnestVca(Some(2)))
    );
    assert_eq!(AppCommand::NestVca(Some(2)).command_id(), None);
    assert_eq!(
        AppCommand::from_command("mixer.add_to_vca", Some("x")),
        None
    );
    assert_eq!(AppCommand::AddToVca(Some(3)).command_id(), None);
}

#[test]
fn the_vca_menu_items_enable_with_the_selection_and_run_through_the_shell() {
    let mut s = shell();
    s.core_mut()
        .apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: "atomik.poly-synth".into(),
            key: Some(DeviceKey("a".into())),
        })
        .unwrap();
    s.core_mut()
        .view_mut()
        .set_selection(&[DeviceKey("a".into())], Some(&DeviceKey("a".into())));
    let enabled = |s: &Shell<NullBackend>, command: AppCommand| {
        s.menu_model()
            .iter()
            .flat_map(|m| m.items())
            .find(|i| i.is(command))
            .map(|i| i.enabled)
    };
    assert_eq!(enabled(&s, AppCommand::CreateVca), Some(true));
    assert_eq!(enabled(&s, AppCommand::AddToVca(None)), Some(false));
    s.execute(AppCommand::CreateVca);
    assert_eq!(s.core().doc().console.vcas.len(), 1);
    assert_eq!(enabled(&s, AppCommand::AddToVca(None)), Some(true));
    assert_eq!(enabled(&s, AppCommand::RemoveFromVca), Some(true));
    assert_eq!(enabled(&s, AppCommand::DeleteVca(None)), Some(true));
    s.execute(AppCommand::RemoveFromVca);
    assert!(s.core().doc().console.vcas[0].members.is_empty());
    s.execute(AppCommand::DeleteVca(Some(1)));
    assert!(s.core().doc().console.vcas.is_empty());
}

#[test]
fn the_group_routing_items_run_through_the_shell_and_name_the_groups() {
    let mut s = shell();
    s.core_mut()
        .apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: "atomik.poly-synth".into(),
            key: Some(DeviceKey("a".into())),
        })
        .unwrap();
    s.core_mut()
        .view_mut()
        .set_selection(&[DeviceKey("a".into())], Some(&DeviceKey("a".into())));
    let enabled = |s: &Shell<NullBackend>, command: AppCommand| {
        s.menu_model()
            .iter()
            .flat_map(|m| m.items())
            .find(|i| i.is(command))
            .map(|i| i.enabled)
    };
    assert_eq!(enabled(&s, AppCommand::RouteVca(None)), Some(false));
    s.execute(AppCommand::CreateVca);
    assert_eq!(enabled(&s, AppCommand::RouteVca(None)), Some(true));
    assert_eq!(enabled(&s, AppCommand::UnrouteVca(None)), Some(false));
    // The named rows are in the Mixer menu, one per group.
    for command in [
        AppCommand::RouteVca(Some(1)),
        AppCommand::UnrouteVca(Some(1)),
    ] {
        assert!(enabled(&s, command).is_some(), "{command:?} has a row");
    }
    s.execute(AppCommand::RouteVca(None));
    assert!(s.core().doc().console.vcas[0].bus.is_some());
    assert_eq!(enabled(&s, AppCommand::UnrouteVca(Some(1))), Some(true));
    s.execute(AppCommand::UnrouteVca(Some(1)));
    assert!(s.core().doc().console.vcas[0].bus.is_none());
}

#[test]
fn polarity_and_insert_bypass_are_mixer_menu_items_without_keys_that_enable_with_the_selection() {
    let mut s = shell();
    let mixer_item = |s: &Shell<NullBackend>, command: AppCommand| {
        s.menu_model()
            .into_iter()
            .find(|m| m.title == "Mixer")
            .and_then(|m| m.items().find(|i| i.is(command)).cloned())
            .expect("in the Mixer menu")
    };
    for (label, command, id) in [
        (
            "Toggle Polarity",
            AppCommand::TogglePolarity,
            "mixer.toggle_polarity",
        ),
        (
            "Bypass All Inserts",
            AppCommand::BypassAllInserts,
            "mixer.bypass_all_inserts",
        ),
    ] {
        let item = mixer_item(&s, command);
        assert_eq!(item.label, label);
        assert_eq!(item.shortcut, None, "no default key");
        assert!(!item.enabled, "nothing is selected");
        assert_eq!(command.command_id(), Some((id, None)));
        assert_eq!(AppCommand::from_command(id, None), Some(command));
    }
    add_synth(&mut s, "a");
    let a = DeviceKey("a".into());
    s.core_mut()
        .view_mut()
        .set_selection(std::slice::from_ref(&a), Some(&a));
    assert!(mixer_item(&s, AppCommand::TogglePolarity).enabled);
    assert!(
        !mixer_item(&s, AppCommand::BypassAllInserts).enabled,
        "no insert effect yet"
    );
    s.execute(AppCommand::TogglePolarity);
    let strip = s
        .core()
        .doc()
        .console
        .channel_of(&a)
        .unwrap()
        .channel
        .clone();
    let phase = |s: &Shell<NullBackend>| {
        let device = s.core().doc().device(&strip).unwrap();
        device.params.get("input.phase").copied().unwrap_or(0.0)
    };
    assert_eq!(phase(&s), 1.0);
    s.execute(AppCommand::TogglePolarity);
    assert_eq!(phase(&s), 0.0);
}

#[test]
fn the_snapshot_menu_items_run_through_the_shell_and_enable_with_the_snapshots() {
    let mut s = shell();
    for (label, command, id, key) in [
        (
            "Store Snapshot",
            AppCommand::StoreSnapshot,
            "mixer.store_snapshot",
            None,
        ),
        (
            "Update Snapshot",
            AppCommand::UpdateSnapshot(None),
            "mixer.update_snapshot",
            None,
        ),
        (
            "Recall Snapshot",
            AppCommand::RecallSnapshot(None),
            "mixer.recall_snapshot",
            None,
        ),
        (
            "Recall Next Snapshot",
            AppCommand::RecallNextSnapshot,
            "mixer.recall_next_snapshot",
            Some("Ctrl+Alt+PageDown"),
        ),
        (
            "Recall Previous Snapshot",
            AppCommand::RecallPreviousSnapshot,
            "mixer.recall_previous_snapshot",
            Some("Ctrl+Alt+PageUp"),
        ),
        (
            "Morph to Next Snapshot",
            AppCommand::MorphSnapshot(None),
            "mixer.morph_snapshot",
            None,
        ),
        (
            "Morph to Previous Snapshot",
            AppCommand::MorphPreviousSnapshot,
            "mixer.morph_previous_snapshot",
            None,
        ),
        (
            "Snapshot Includes Effects",
            AppCommand::SnapshotEffects,
            "mixer.snapshot_effects",
            None,
        ),
        (
            "Compare A/B",
            AppCommand::CompareSnapshot(None),
            "mixer.compare_snapshot",
            Some("Ctrl+Alt+B"),
        ),
        (
            "End Compare",
            AppCommand::EndCompare,
            "mixer.end_compare",
            None,
        ),
        (
            "Delete Snapshot",
            AppCommand::DeleteSnapshot(None),
            "mixer.delete_snapshot",
            None,
        ),
    ] {
        let item = mixer_item(&s, command);
        assert_eq!(item.label, label);
        assert_eq!(item.shortcut.as_deref(), key, "{label}");
        assert_eq!(item.enabled, id == "mixer.store_snapshot", "{label}");
        assert_eq!(command.command_id(), Some((id, None)));
        assert_eq!(AppCommand::from_command(id, None), Some(command));
    }
    // A snapshot is the argument; a command that names one has no static id.
    assert_eq!(
        AppCommand::from_command("mixer.recall_snapshot", Some("3")),
        Some(AppCommand::RecallSnapshot(Some(3)))
    );
    assert_eq!(
        AppCommand::from_command("mixer.delete_snapshot", Some("x")),
        None
    );
    assert_eq!(AppCommand::RecallSnapshot(Some(3)).command_id(), None);

    add_synth(&mut s, "a");
    s.execute(AppCommand::StoreSnapshot);
    assert_eq!(s.core().doc().console.snapshots.len(), 1);
    for command in [
        AppCommand::RecallSnapshot(None),
        AppCommand::RecallNextSnapshot,
        AppCommand::RecallPreviousSnapshot,
        AppCommand::CompareSnapshot(None),
        AppCommand::DeleteSnapshot(None),
    ] {
        assert!(mixer_item(&s, command).enabled, "{command:?}");
    }
    assert!(!mixer_item(&s, AppCommand::EndCompare).enabled);
    assert!(
        !mixer_item(&s, AppCommand::UpdateSnapshot(None)).enabled,
        "the mix is the snapshot"
    );
    s.execute(AppCommand::CompareSnapshot(None));
    assert!(s.core().doc().console.compare.is_some());
    assert!(mixer_item(&s, AppCommand::EndCompare).enabled);
    s.execute(AppCommand::EndCompare);
    assert!(s.core().doc().console.compare.is_none());
    s.execute(AppCommand::DeleteSnapshot(None));
    assert!(s.core().doc().console.snapshots.is_empty());
}

#[test]
fn the_snapshot_bar_of_the_console_stores_recalls_and_compares_through_the_shell() {
    let mut s = shell();
    add_synth(&mut s, "a");
    s.execute(AppCommand::ToggleConsole);
    let channel = s.core().doc().console.channels[0].channel.clone();
    let fader = |s: &Shell<NullBackend>| {
        s.core()
            .doc()
            .param_value(&channel, "fader", s.core().registry())
            .unwrap()
    };
    let store = s
        .core()
        .console()
        .button_center(ConsoleButton::StoreSnapshot)
        .unwrap();
    click(&mut s, store);
    assert_eq!(s.core().doc().console.snapshots[0].name, "A");
    s.core_mut()
        .apply_command(Command::SetParam {
            key: channel.clone(),
            param: "fader".into(),
            value: 0.2,
            merge: None,
        })
        .unwrap();
    // The chip recalls (one undo step), the A/B button compares and flips.
    let chip = s.core().console().snapshot_center(1).unwrap();
    click(&mut s, chip);
    assert_ne!(fader(&s), 0.2);
    let original = fader(&s);
    s.core_mut().undo();
    assert_eq!(fader(&s), 0.2);
    let ab = s
        .core()
        .console()
        .button_center(ConsoleButton::Compare)
        .unwrap();
    click(&mut s, ab);
    assert_eq!(fader(&s), original);
    assert_eq!(s.core().console().compare_state(), Some((1, true)));
    click(&mut s, ab);
    assert_eq!(fader(&s), 0.2);
    let end = s
        .core()
        .console()
        .button_center(ConsoleButton::EndCompare)
        .unwrap();
    click(&mut s, end);
    assert!(s.core().doc().console.compare.is_none());
    assert_eq!(fader(&s), 0.2);
    // Double-click names the snapshot: the console owns the keyboard while it is typed.
    let chip = s.core().console().snapshot_center(1).unwrap();
    click_with(&mut s, chip, Modifiers::NONE, 2);
    assert!(s.core().console().is_text_owner());
    for c in "Chorus".chars() {
        tap(&mut s, Key::Char(c), Modifiers::NONE);
    }
    tap(&mut s, Key::Enter, Modifiers::NONE);
    assert!(s.core().doc().console.snapshots[0].name.ends_with("Chorus"));
}

#[test]
fn the_morph_commands_run_through_the_shell_and_the_frames_play_the_morph() {
    let mut s = shell();
    add_synth(&mut s, "a");
    let channel = s.core().doc().console.channels[0].channel.clone();
    let fader = |s: &Shell<NullBackend>| {
        s.core()
            .doc()
            .param_value(&channel, "fader", s.core().registry())
            .unwrap()
    };
    let set_fader = |s: &mut Shell<NullBackend>, value: f32| {
        s.core_mut()
            .apply_command(Command::SetParam {
                key: channel.clone(),
                param: "fader".into(),
                value,
                merge: None,
            })
            .unwrap();
    };
    set_fader(&mut s, 0.2);
    s.execute(AppCommand::StoreSnapshot);
    set_fader(&mut s, 0.8);
    s.execute(AppCommand::StoreSnapshot);
    // The ids and the arguments of the commands.
    assert_eq!(
        AppCommand::from_command("mixer.morph_snapshot", Some("2")),
        Some(AppCommand::MorphSnapshot(Some(2)))
    );
    assert_eq!(
        AppCommand::from_command("mixer.morph_time", Some("4")),
        Some(AppCommand::MorphTime(4))
    );
    assert_eq!(
        AppCommand::from_command("mixer.morph_time", Some("3")),
        None
    );
    assert_eq!(
        AppCommand::MorphTime(8).command_id(),
        Some(("mixer.morph_time", Some("8")))
    );
    assert_eq!(AppCommand::MorphSnapshot(Some(1)).command_id(), None);
    assert!(mixer_item(&s, AppCommand::MorphSnapshot(None)).enabled);
    // Morph time 1 second from the second snapshot to the next (the first, wrapping round).
    s.execute(AppCommand::MorphTime(1));
    assert!(mixer_item(&s, AppCommand::MorphTime(1)).checked == Some(true));
    s.execute(AppCommand::MorphSnapshot(None));
    assert!(s.core().snapshot_morphing());
    assert!(!mixer_item(&s, AppCommand::MorphSnapshot(None)).enabled);
    s.frame_at(100.0);
    s.frame_at(100.5);
    let mid = fader(&s);
    assert!(mid < 0.8 && mid > 0.2, "{mid}");
    s.frame_at(101.0);
    assert!(!s.core().snapshot_morphing());
    assert_eq!(fader(&s), 0.2);
    // The command with the id of a snapshot goes the same way.
    s.execute(AppCommand::MorphSnapshot(Some(2)));
    assert!(s.core().snapshot_morphing());
}

fn mixer_item(s: &Shell<NullBackend>, command: AppCommand) -> crate::commands::MenuItem {
    s.menu_model()
        .into_iter()
        .find(|m| m.title == "Mixer")
        .and_then(|m| m.items().find(|i| i.is(command)).cloned())
        .expect("in the Mixer menu")
}

#[test]
fn the_audio_track_meters_are_fed_every_frame_without_the_console_and_idle_ones_repaint_nothing() {
    let mut s = shell();
    s.core_mut()
        .apply_command(Command::Song(atomik_model::SongCommand::AddAudioTrack {
            name: Some("Mic".to_owned()),
        }))
        .unwrap();
    let track = s.core().doc().song.tracks.last().unwrap().device.clone();
    assert!(!s.console_visible());
    s.frame_at(0.0);
    let mut list = atomik_ui::DisplayList::new();
    s.paint(&mut list);
    assert!(
        list.texts().contains(&"-inf"),
        "the header shows the readout: {:?}",
        list.texts()
    );
    assert!(s.core().arrangement().track_meter(&track).is_some());
    // Silence frame after frame: the main window is not asked to repaint for the meters.
    for t in [0.1, 0.2, 0.3] {
        s.frame_at(t);
        assert!(!s.needs_repaint(), "an idle meter costs no frame at {t}");
    }
    // A peak on the track is fed from the same frame and does ask for one, in the main window
    // only (the meter is on the arrangement's header, whatever has the focus).
    s.core_mut().arrangement_mut().feed_track_levels(
        &[atomik_ui::TrackLevel {
            device: track,
            source: atomik_ui::MeterSource::Playback,
            peaks: [0.5, 0.5],
            stereo: true,
        }],
        0.4,
    );
    assert!(s.needs_repaint_in(WindowKind::Main));
}

#[test]
fn the_view_menu_switches_the_cpu_meters_on_and_off() {
    let mut s = shell();
    let view: Vec<_> = s.menu_model()[2]
        .items()
        .map(|i| i.label.as_ref().to_string())
        .collect();
    assert!(view.contains(&"Show Device CPU".to_string()), "{view:?}");
    // Off at start; the command id is the one the menu, the keymap and the QA server share.
    assert!(!s.menu_state().cpu_meters);
    assert_eq!(
        AppCommand::ToggleCpuMeters.command_id(),
        Some(("view.toggle_cpu_meters", None))
    );
    s.execute(AppCommand::ToggleCpuMeters);
    assert!(s.menu_state().cpu_meters && s.core().cpu_meters_on());
    s.execute(AppCommand::ToggleCpuMeters);
    assert!(!s.menu_state().cpu_meters && !s.core().cpu_meters_on());
}

#[test]
fn the_view_menu_shows_and_hides_the_big_meter() {
    let mut s = shell();
    let view: Vec<_> = s.menu_model()[2]
        .items()
        .map(|i| i.label.as_ref().to_string())
        .collect();
    assert!(view.contains(&"Big Meter".to_string()), "{view:?}");
    assert!(!s.menu_state().big_meter && !s.core().view().big_meter_visible());
    assert_eq!(
        AppCommand::ToggleBigMeter.command_id(),
        Some(("view.toggle_big_meter", None))
    );
    s.execute(AppCommand::ToggleBigMeter);
    assert!(s.menu_state().big_meter && s.core().view().big_meter_visible());
    s.execute(AppCommand::ToggleBigMeter);
    assert!(!s.menu_state().big_meter);
}

#[test]
fn the_meter_switches_are_kept_for_the_next_start() {
    use atomik_ui::big_meter::MeterMode;
    let path = temp("ui-state-meter-switches.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    assert!(!s.core().cpu_meters_on() && !s.core().view().big_meter_visible());
    s.execute(AppCommand::ToggleCpuMeters);
    s.execute(AppCommand::ToggleBigMeter);
    // The buttons of the Big Meter change the view itself; the next sync keeps them.
    s.core_mut().view_mut().set_big_meter_options(
        MeterMode::Ppm,
        atomik_ui::big_meter::HoldMode::Infinite,
        -12.0,
    );
    // The user picks a pair: it is kept by the name of its left socket.
    let origin = s.core().view().big_meter_rect().unwrap().origin();
    let hit = atomik_ui::big_meter::Layout::at(origin).prev().center();
    let mut out = Vec::new();
    s.core_mut().view_mut().big_meter_press_at(
        origin,
        hit,
        atomik_ui::PointerButton::Primary,
        &mut out,
    );
    let key = s
        .core()
        .view()
        .big_pair_key()
        .expect("a picked pair has a key");
    s.save_zoom_state();
    s.flush_ui_state();
    let saved = UiState::load(&path);
    assert_eq!(saved.big_meter_pair.as_ref(), Some(&key));
    assert!(saved.show_cpu_meters && saved.big_meter_visible);
    assert_eq!(saved.big_meter_mode, MeterMode::Ppm);
    assert_eq!(
        saved.big_meter_hold,
        atomik_ui::big_meter::HoldMode::Infinite
    );
    assert_eq!(saved.big_meter_reference_db, -12.0);
    // A new start comes back with both on, the same ballistics, hold and reference.
    let s2 = shell_at(Some(path.clone()));
    assert!(s2.core().cpu_meters_on() && s2.menu_state().cpu_meters);
    let big = s2.core().view().big_meter();
    assert!(big.visible && s2.menu_state().big_meter);
    assert_eq!(big.mode, MeterMode::Ppm);
    assert_eq!(big.hold, atomik_ui::big_meter::HoldMode::Infinite);
    assert_eq!(big.vu_reference_db, -12.0);
    assert_eq!(s2.core().view().big_pair_key(), Some(key));
    // Switched off again, and an old file or a wild reference gives the defaults.
    let mut s2 = s2;
    s2.execute(AppCommand::ToggleCpuMeters);
    s2.execute(AppCommand::ToggleBigMeter);
    s2.flush_ui_state();
    let off = UiState::load(&path);
    assert!(!off.show_cpu_meters && !off.big_meter_visible);
    std::fs::write(&path, r#"{"big_meter_reference_db": 99.0}"#).unwrap();
    let s3 = shell_at(Some(path.clone()));
    assert!(!s3.core().cpu_meters_on() && !s3.core().view().big_meter_visible());
    assert_eq!(s3.core().view().big_meter().vu_reference_db, -9.0);
    assert_eq!(s3.core().view().big_meter().mode, MeterMode::Vu);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn create_mixer_channel_makes_a_source_less_channel_and_selects_it() {
    let mut s = shell();
    add_synth(&mut s, "a");
    let before = s.core().doc().console.channels.len();
    s.execute(AppCommand::CreateMixerChannel);
    let console = &s.core().doc().console;
    assert_eq!(console.channels.len(), before + 1);
    let made = console.channels.last().unwrap();
    assert_eq!(made.source, None);
    assert_eq!(
        s.core().console().selected_strips(),
        std::slice::from_ref(&made.channel)
    );
    s.execute(AppCommand::Undo);
    assert_eq!(s.core().doc().console.channels.len(), before);
}

#[test]
fn delete_channel_removes_a_mix_channel_and_its_parallel_channels() {
    let mut s = shell();
    s.execute(AppCommand::ToggleConsole);
    s.set_focus(Pane::Console);
    s.execute(AppCommand::CreateMixerChannel);
    let strip = s.core().doc().console.channels[0].channel.clone();
    s.core_mut()
        .console_mut()
        .set_selected_strips(std::slice::from_ref(&strip));
    s.execute(AppCommand::CreateParallel);
    assert_eq!(s.core().doc().console.parallels.len(), 1);
    assert_eq!(s.core().doc().console.channels.len(), 2);
    s.core_mut()
        .console_mut()
        .set_selected_strips(std::slice::from_ref(&strip));
    s.execute(AppCommand::RemoveChannel);
    assert!(s.core().doc().console.channels.is_empty());
    assert!(s.core().doc().console.parallels.is_empty());
    s.execute(AppCommand::Undo);
    assert_eq!(s.core().doc().console.channels.len(), 2);
}

#[test]
fn delete_channel_takes_the_instrument_and_asks_first_when_its_track_has_clips() {
    let mut s = shell();
    s.execute(AppCommand::ToggleConsole);
    s.set_focus(Pane::Console);
    add_synth(&mut s, "a");
    let strip = s.core().doc().console.channels[0].channel.clone();
    // No clips: the instrument and its track go at once.
    s.core_mut()
        .console_mut()
        .set_selected_strips(std::slice::from_ref(&strip));
    s.execute(AppCommand::RemoveChannel);
    assert!(s.core().doc().device(&DeviceKey("a".into())).is_none());
    s.execute(AppCommand::Undo);
    assert!(s.core().doc().device(&DeviceKey("a".into())).is_some());
    // With a clip the first call only says so.
    let clip = atomik_model::Clip {
        id: atomik_model::ClipId(0),
        start: 0,
        length: 960,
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
            vec![atomik_model::Note::new(0, 480, 60, 0.8)].into(),
        ),
    };
    s.core_mut()
        .apply_command(Command::Song(atomik_model::SongCommand::AddTrack {
            device: DeviceKey("a".into()),
        }))
        .unwrap();
    s.core_mut()
        .apply_command(Command::Song(atomik_model::SongCommand::AddClip {
            device: DeviceKey("a".into()),
            lane: 0,
            clip,
        }))
        .unwrap();
    s.core_mut()
        .console_mut()
        .set_selected_strips(std::slice::from_ref(&strip));
    s.execute(AppCommand::RemoveChannel);
    assert!(
        s.core().doc().device(&DeviceKey("a".into())).is_some(),
        "asked first"
    );
    s.core_mut()
        .console_mut()
        .set_selected_strips(std::slice::from_ref(&strip));
    s.execute(AppCommand::RemoveChannel);
    assert!(
        s.core().doc().device(&DeviceKey("a".into())).is_none(),
        "confirmed"
    );
}

#[test]
fn sends_follow_bus_is_a_mixer_menu_check_and_one_undo_step() {
    let mut s = shell();
    add_synth(&mut s, "a");
    // The test shell starts from a plain document: off.
    assert!(!s.menu_state().send_follow);
    s.execute(AppCommand::ToggleSendFollow);
    assert!(s.core().doc().console.send_follow);
    assert!(s.menu_state().send_follow);
    s.execute(AppCommand::Undo);
    assert!(!s.core().doc().console.send_follow);
}

#[test]
fn the_track_panel_docks_on_the_right_and_follows_the_view_menu() {
    let mut s = shell_at(None);
    assert!(!s.menu_state().track_panel);
    assert!(s.layout().track_panel.is_none());
    let before = s.layout();
    let item = s
        .menu_model()
        .iter()
        .flat_map(|m| m.items())
        .find(|i| i.label == "Track Panel")
        .map(|i| (i.app_command().unwrap(), i.checked));
    assert_eq!(item, Some((AppCommand::ToggleTrackPanel, Some(false))));
    assert_eq!(
        AppCommand::ToggleTrackPanel.command_id(),
        Some(("view.toggle_track_panel", None))
    );
    s.execute(AppCommand::ToggleTrackPanel);
    assert!(s.menu_state().track_panel);
    let l = s.layout();
    let panel = l.track_panel.expect("the panel shows");
    assert!((panel.x1 - s.size().width).abs() < 1.0, "on the right");
    assert!(
        l.rack.x1 <= panel.x0 + 0.5 && l.transport.x1 <= panel.x0 + 0.5,
        "the rack and the transport bar stop at the panel"
    );
    assert!(l.rack.width() < before.rack.width());
    assert_eq!(s.hit_pane(panel.center()), Some(Pane::TrackPanel));
    assert_eq!(
        s.pane_rect(Pane::TrackPanel).map(|(_, r)| r),
        Some(panel),
        "the pane is where the layout says"
    );
    s.execute(AppCommand::ToggleTrackPanel);
    assert!(s.layout().track_panel.is_none());
    assert_eq!(s.layout().rack, before.rack);
}

#[test]
fn sorting_the_rack_from_the_view_menu_is_one_undo_step_and_the_menu_follows() {
    let mut s = shell_at(None);
    assert_eq!(s.menu_state().rack_sort, atomik_model::RackSort::Free);
    let checked = |s: &Shell<NullBackend>, label: &str| {
        s.menu_model()
            .iter()
            .flat_map(|m| m.items())
            .find(|i| i.label == label)
            .and_then(|i| i.checked)
    };
    assert_eq!(checked(&s, "No Grouping"), Some(true));
    assert_eq!(
        AppCommand::SetRackSort(atomik_model::RackSort::AutoGroup).command_id(),
        Some(("view.rack_sort", Some("auto_group")))
    );
    let steps = s.core().document().undo_depth();
    s.execute(AppCommand::SetRackSort(atomik_model::RackSort::PerTrack));
    assert_eq!(s.core().doc().sort_mode, atomik_model::RackSort::PerTrack);
    assert_eq!(s.core().document().undo_depth(), steps + 1);
    assert_eq!(checked(&s, "Rack per Track"), Some(true));
    assert_eq!(checked(&s, "No Grouping"), Some(false));
    // The single column view is view state: the document does not change.
    let rev = s.core().document().revision();
    s.execute(AppCommand::ToggleSingleColumn);
    assert!(s.core().view().single_column());
    assert_eq!(s.core().document().revision(), rev);
    assert_eq!(checked(&s, "Single Column"), Some(true));
}

// ---------------------------------------------------------------- groups: follow, link, names

fn menu_row(s: &Shell<NullBackend>, command: AppCommand) -> Option<crate::commands::MenuItem> {
    s.menu_model()
        .iter()
        .flat_map(|m| m.items())
        .find(|i| i.is(command))
        .cloned()
}

/// Three synths `a`, `b`, `c` with tracks, and the folder 1 over `a` and `b`.
fn folder_shell() -> Shell<NullBackend> {
    let mut s = shell();
    for k in ["a", "b", "c"] {
        add_synth(&mut s, k);
    }
    for k in ["a", "b", "c"] {
        s.core_mut()
            .apply_command(Command::Song(atomik_model::SongCommand::AddTrack {
                device: DeviceKey(k.into()),
            }))
            .unwrap();
    }
    s.core_mut()
        .apply_command(Command::Song(atomik_model::SongCommand::GroupTracks {
            devices: vec![DeviceKey("a".into()), DeviceKey("b".into())],
            name: "Strings".into(),
        }))
        .unwrap();
    s
}

#[test]
fn link_faders_is_a_mixer_menu_check_that_persists_in_ui_state() {
    let path = temp("ui-state-link.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    assert!(!s.menu_state().link_faders && !s.core().console().link_faders());
    let item = menu_row(&s, AppCommand::LinkFaders).expect("Link Faders is in the Mixer menu");
    assert_eq!(
        (item.label.as_ref(), item.checked),
        ("Link Faders", Some(false))
    );
    assert_eq!(item.shortcut, None, "no default key");
    assert_eq!(
        AppCommand::LinkFaders.command_id(),
        Some(("mixer.link_faders", None))
    );
    s.execute(AppCommand::LinkFaders);
    assert!(s.core().console().link_faders() && s.menu_state().link_faders);
    assert_eq!(
        menu_row(&s, AppCommand::LinkFaders).unwrap().checked,
        Some(true)
    );
    s.flush_ui_state();
    assert!(UiState::load(&path).link_faders);
    // A new start reads it back; an old file without the key means off.
    let s2 = shell_at(Some(path.clone()));
    assert!(s2.core().console().link_faders());
    std::fs::write(&path, r#"{"rack_split": 0.4}"#).unwrap();
    assert!(!shell_at(Some(path.clone())).core().console().link_faders());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn the_morph_time_persists_in_ui_state() {
    let path = temp("ui-state-morph.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    assert_eq!(s.core().snapshot_menu().morph_seconds, 2, "two by default");
    s.execute(AppCommand::MorphTime(8));
    s.flush_ui_state();
    assert_eq!(UiState::load(&path).morph_seconds, 8);
    let s2 = shell_at(Some(path.clone()));
    assert_eq!(s2.core().snapshot_menu().morph_seconds, 8);
    // A value outside the choices still clamps, and an absent key means two seconds.
    std::fs::write(&path, r#"{"morph_seconds": 90}"#).unwrap();
    assert_eq!(
        shell_at(Some(path.clone()))
            .core()
            .snapshot_menu()
            .morph_seconds,
        8
    );
    std::fs::write(&path, r#"{"rack_split": 0.4}"#).unwrap();
    assert_eq!(
        shell_at(Some(path.clone()))
            .core()
            .snapshot_menu()
            .morph_seconds,
        2
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn meter_mode_is_a_mixer_submenu_that_persists_in_ui_state() {
    use atomik_ui::big_meter::MeterMode;
    let path = temp("ui-state-meters.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    assert_eq!(
        s.core().console().meter_mode(),
        MeterMode::Peak,
        "peak by default"
    );
    let checked =
        |s: &Shell<NullBackend>, m| menu_row(s, AppCommand::MeterMode(m)).unwrap().checked;
    assert_eq!(checked(&s, MeterMode::Peak), Some(true));
    assert_eq!(checked(&s, MeterMode::Vu), Some(false));
    assert_eq!(
        AppCommand::MeterMode(MeterMode::Ppm).command_id(),
        Some(("mixer.meter_mode", Some("ppm")))
    );
    assert_eq!(
        AppCommand::from_command("mixer.meter_mode", Some("vu")),
        Some(AppCommand::MeterMode(MeterMode::Vu))
    );
    assert_eq!(
        AppCommand::from_command("mixer.meter_mode", Some("loud")),
        None
    );
    s.execute(AppCommand::MeterMode(MeterMode::Vu));
    assert_eq!(s.core().console().meter_mode(), MeterMode::Vu);
    assert_eq!(checked(&s, MeterMode::Vu), Some(true));
    assert_eq!(checked(&s, MeterMode::Peak), Some(false));
    s.flush_ui_state();
    assert_eq!(UiState::load(&path).meter_mode, MeterMode::Vu);
    let s2 = shell_at(Some(path.clone()));
    assert_eq!(s2.core().console().meter_mode(), MeterMode::Vu);
    std::fs::write(&path, r#"{"rack_split": 0.4}"#).unwrap();
    assert_eq!(
        shell_at(Some(path.clone())).core().console().meter_mode(),
        MeterMode::Peak
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn create_vca_from_folder_makes_a_group_that_follows_the_selected_folder() {
    let mut s = folder_shell();
    assert_eq!(
        menu_row(&s, AppCommand::CreateVcaForFolder).map(|i| i.enabled),
        Some(false),
        "no folder is selected"
    );
    s.core_mut().arrangement_mut().set_selected_group(Some(1));
    s.set_focus(Pane::Arrangement);
    assert_eq!(
        menu_row(&s, AppCommand::CreateVcaForFolder).map(|i| i.enabled),
        Some(true)
    );
    s.execute(AppCommand::CreateVcaForFolder);
    let doc = s.core().doc();
    let group = &doc.console.vcas[0];
    assert_eq!(group.name, "Strings", "named after the folder");
    assert_eq!(group.follows, Some(1));
    assert_eq!(group.members.len(), 2);
    // A group already follows it: the item is off.
    assert_eq!(
        menu_row(&s, AppCommand::CreateVcaForFolder).map(|i| i.enabled),
        Some(false)
    );
    // A track moved into the folder joins the group in the same step.
    s.core_mut()
        .apply_command(Command::Song(atomik_model::SongCommand::MoveTracks {
            devices: vec![DeviceKey("c".into())],
            place: atomik_model::TrackPlace {
                to_index: 2,
                into: Some(1),
            },
        }))
        .unwrap();
    assert_eq!(s.core().doc().console.vcas[0].members.len(), 3);
    s.core_mut().undo();
    assert_eq!(s.core().doc().console.vcas[0].members.len(), 2);
}

#[test]
fn route_folder_plays_the_selected_folder_into_a_bus_and_stop_routing_undoes_it() {
    let mut s = folder_shell();
    let enabled = |s: &Shell<NullBackend>, c: AppCommand| menu_row(s, c).map(|i| i.enabled);
    assert_eq!(enabled(&s, AppCommand::RouteFolder(None)), Some(false));
    assert_eq!(enabled(&s, AppCommand::UnrouteFolder), Some(false));
    s.core_mut().arrangement_mut().set_selected_group(Some(1));
    s.set_focus(Pane::Arrangement);
    assert_eq!(enabled(&s, AppCommand::RouteFolder(None)), Some(true));
    assert_eq!(
        enabled(&s, AppCommand::UnrouteFolder),
        Some(false),
        "not routed yet"
    );
    let before = s.core().doc().clone();
    s.execute(AppCommand::RouteFolder(None));
    let doc = s.core().doc();
    let route = doc.console.folder_route(1).expect("a route");
    assert_eq!(route.members.len(), 2);
    assert_eq!(
        doc.console
            .bus_by_name("Strings Bus")
            .map(|b| b.bus.clone()),
        Some(route.bus.clone()),
        "the bus is named after the folder"
    );
    assert_eq!(enabled(&s, AppCommand::UnrouteFolder), Some(true));
    // The menu now lists the bus, and a row routes the folder to it (a no-op here: it is there).
    let rows: Vec<String> = s
        .menu_model()
        .iter()
        .flat_map(|m| m.items())
        .filter(|i| matches!(i.app_command(), Some(AppCommand::RouteFolder(Some(_)))))
        .map(|i| i.label.to_string())
        .collect();
    assert_eq!(rows, ["Strings Bus"]);
    s.core_mut().undo();
    assert_eq!(s.core().doc(), &before, "one undo step");
    s.core_mut().redo();
    s.execute(AppCommand::UnrouteFolder);
    assert!(s.core().doc().console.folder_routes.is_empty());
    // The command ids: `mixer.route_folder` with no argument makes a bus, with a number picks one.
    assert_eq!(
        AppCommand::from_command("mixer.route_folder", None),
        Some(AppCommand::RouteFolder(None))
    );
    assert_eq!(
        AppCommand::from_command("mixer.route_folder", Some("2")),
        Some(AppCommand::RouteFolder(Some(2)))
    );
    assert_eq!(
        AppCommand::from_command("mixer.route_folder", Some("0")),
        None
    );
    assert_eq!(AppCommand::RouteFolder(Some(2)).command_id(), None);
    assert_eq!(
        AppCommand::UnrouteFolder.command_id(),
        Some(("mixer.unroute_folder", None))
    );
    s.execute(AppCommand::RouteFolder(Some(1)));
    assert_eq!(
        s.core()
            .doc()
            .console
            .folder_route(1)
            .map(|r| r.bus.clone()),
        s.core().doc().console.buses.first().map(|b| b.bus.clone()),
        "route to the first bus"
    );
    let before_bad = s.core().doc().clone();
    s.execute(AppCommand::RouteFolder(Some(9)));
    assert_eq!(s.core().doc(), &before_bad, "there is no bus 9");
}

#[test]
fn the_mixer_menu_names_each_group_in_add_to_group_and_delete_group() {
    let mut s = folder_shell();
    let submenus = |s: &Shell<NullBackend>| -> Vec<(String, Vec<String>)> {
        s.menu_model()
            .iter()
            .find(|m| m.title == "Mixer")
            .and_then(|m| crate::commands::find_submenu(&m.entries, "Groups and VCAs").cloned())
            .unwrap()
            .entries
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Submenu(sub) => Some((
                    sub.label.to_string(),
                    sub.items().map(|i| i.label.to_string()).collect(),
                )),
                _ => None,
            })
            .collect()
    };
    assert!(
        submenus(&s).iter().all(|(l, _)| l != "Add to Group"),
        "no group, no submenus"
    );
    s.core_mut()
        .view_mut()
        .set_selection(&[DeviceKey("a".into())], Some(&DeviceKey("a".into())));
    s.execute(AppCommand::CreateVca);
    s.core_mut()
        .apply_command(Command::Console(ConsoleCommand::CreateVca {
            name: "Pads".into(),
            members: Vec::new(),
        }))
        .unwrap();
    let subs = submenus(&s);
    let add = subs
        .iter()
        .find(|(l, _)| l == "Add to Group")
        .expect("Add to Group");
    let del = subs
        .iter()
        .find(|(l, _)| l == "Delete Group")
        .expect("Delete Group");
    assert_eq!(add.1, ["VCA 1", "Pads"]);
    assert_eq!(del.1, ["VCA 1", "Pads"]);
    // The rows run the commands that name the group.
    s.core_mut()
        .view_mut()
        .set_selection(&[DeviceKey("b".into())], Some(&DeviceKey("b".into())));
    let row = menu_row(&s, AppCommand::AddToVca(Some(2))).expect("a row for Pads");
    assert_eq!(row.label, "Pads");
    assert!(row.enabled);
    s.execute(AppCommand::AddToVca(Some(2)));
    assert_eq!(s.core().doc().console.vca(2).unwrap().members.len(), 1);
    s.execute(AppCommand::DeleteVca(Some(2)));
    assert!(s.core().doc().console.vca(2).is_none());
    assert_eq!(
        submenus(&s)
            .iter()
            .find(|(l, _)| l == "Add to Group")
            .unwrap()
            .1,
        ["VCA 1"]
    );
}

#[test]
fn the_reference_commands_reach_the_core_and_the_menu_state_follows() {
    use atomik_engine::{ReferenceBand, ReferenceSolo};
    let mut s = shell();
    // The key with no reference says so and changes nothing.
    s.execute(AppCommand::ToggleReference);
    assert!(!s.menu_state().reference.listening);
    assert!(
        s.core()
            .last_rejection()
            .is_some_and(|m| m.contains("Add a reference"))
    );
    // Add asks for a file; the picked file joins the list.
    assert_eq!(
        s.execute(AppCommand::AddReference),
        vec![ShellRequest::PickReference]
    );
    s.add_reference_file(std::path::Path::new("no-such-reference.wav"));
    assert_eq!(s.menu_state().reference.count, 1);
    // The same file again is refused with a message.
    s.add_reference_file(std::path::Path::new("no-such-reference.wav"));
    assert_eq!(s.menu_state().reference.count, 1);
    assert!(
        s.core()
            .last_rejection()
            .is_some_and(|m| m.contains("not added"))
    );
    s.execute(AppCommand::ReferenceBand(ReferenceBand::Low));
    s.execute(AppCommand::ReferenceSolo(ReferenceSolo::Side));
    s.execute(AppCommand::ReferenceMatch);
    s.execute(AppCommand::ReferenceCue(true));
    let menu = s.menu_state().reference;
    assert_eq!(menu.band, ReferenceBand::Low);
    assert_eq!(menu.solo, ReferenceSolo::Side);
    assert!(!menu.level_match && menu.has_cue);
    s.execute(AppCommand::ReferenceCue(false));
    assert!(!s.menu_state().reference.has_cue);
    s.execute(AppCommand::RemoveReference);
    assert_eq!(s.menu_state().reference.count, 0);
    // The ids the keymap and the MCP use round-trip.
    for command in [
        AppCommand::ToggleReference,
        AppCommand::SelectReference(15),
        AppCommand::ReferenceBand(ReferenceBand::High),
        AppCommand::ReferenceSolo(ReferenceSolo::Mid),
        AppCommand::ReferenceCue(true),
    ] {
        let (id, arg) = command.command_id().expect("has an id");
        assert_eq!(AppCommand::from_command(id, arg), Some(command));
    }
}

#[test]
fn the_reference_panel_opens_from_the_menu_and_the_ids_round_trip() {
    let (id, arg) = AppCommand::ReferencePanel.command_id().expect("has an id");
    assert_eq!(
        AppCommand::from_command(id, arg),
        Some(AppCommand::ReferencePanel)
    );
    let mut s = shell();
    assert!(!s.zone_open());
    s.execute(AppCommand::ReferencePanel);
    assert!(s.zone_open());
    // Nothing is listed: the panel says what to do and no analysis starts.
    let data = s.zone_view().unwrap().data().clone();
    assert!(data.references.is_empty() && !data.busy);
    assert!(data.status.contains("Add a reference"), "{}", data.status);
    assert_eq!(data.rows.len(), 7);
    // Esc closes it and the song is as it was.
    s.handle(&key(Key::Escape, Modifiers::default()));
    assert!(!s.zone_open());
}

#[test]
#[allow(clippy::disallowed_methods)] // a real worker is waited for in real time
fn the_reference_panel_lists_selects_and_refreshes_through_its_buttons() {
    let mut s = shell();
    s.add_reference_file(std::path::Path::new("no-such-one.wav"));
    s.add_reference_file(std::path::Path::new("no-such-two.wav"));
    s.execute(AppCommand::ReferencePanel);
    let data = s.zone_view().unwrap().data().clone();
    assert_eq!(data.references.len(), 2);
    assert!(data.references[1].selected);
    // A click on the first row selects it.
    let first = {
        let v = s.zone_view().unwrap();
        let p = v.panel();
        Point::new(p.x0 + 60.0, p.y0 + 34.0 + 30.0 + 22.0 + 10.0)
    };
    click(&mut s, first);
    s.frame();
    assert!(s.zone_view().unwrap().data().references[0].selected);
    assert_eq!(s.core().reference_info().selected, 0);
    // Down moves to the next one.
    s.handle(&key(Key::Down, Modifiers::default()));
    assert_eq!(s.core().reference_info().selected, 1);
    // REFRESH measures (the files are missing, so every reading is an error) and the panel
    // follows the worker.
    let refresh = s.zone_view().unwrap().refresh_rect().center();
    click(&mut s, refresh);
    assert!(s.core().zone_busy() || s.core().zone_measured());
    let start = std::time::Instant::now();
    while s.core().zone_busy() {
        s.frame();
        assert!(
            start.elapsed().as_secs() < 60,
            "the analysis did not finish"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    s.frame();
    let data = s.zone_view().unwrap().data().clone();
    assert!(!data.busy);
    assert!(data.status.contains("could not be read"), "{}", data.status);
    // CLOSE closes it.
    let close = s.zone_view().unwrap().close_rect().center();
    click(&mut s, close);
    assert!(!s.zone_open());
}

#[test]
fn route_folder_works_from_the_console_selection_and_is_off_when_it_cannot_apply() {
    let mut s = folder_shell();
    s.execute(AppCommand::ToggleConsole);
    s.set_focus(Pane::Console);
    assert_eq!(s.live_pane(s.focus), Pane::Console);
    let enabled = |s: &Shell<NullBackend>, c: AppCommand| menu_row(s, c).map(|i| i.enabled);
    let strip = |s: &Shell<NullBackend>, k: &str| {
        s.core()
            .doc()
            .console
            .channel_of(&DeviceKey(k.into()))
            .map(|c| c.channel.clone())
            .unwrap()
    };
    // Nothing selected, or a strip outside the folder: nothing to route.
    assert_eq!(enabled(&s, AppCommand::RouteFolder(None)), Some(false));
    let (a, b, c) = (strip(&s, "a"), strip(&s, "b"), strip(&s, "c"));
    s.core_mut()
        .console_mut()
        .set_selected_strips(&[a.clone(), c.clone()]);
    assert_eq!(enabled(&s, AppCommand::RouteFolder(None)), Some(false));
    let before = s.core().doc().clone();
    s.execute(AppCommand::RouteFolder(None));
    assert_eq!(s.core().doc(), &before, "nothing to route changes nothing");
    // The channels of two tracks of the folder: the folder is routed.
    s.core_mut().console_mut().set_selected_strips(&[a, b]);
    assert_eq!(enabled(&s, AppCommand::RouteFolder(None)), Some(true));
    assert_eq!(enabled(&s, AppCommand::UnrouteFolder), Some(false));
    s.execute(AppCommand::RouteFolder(None));
    let route = s.core().doc().console.folder_route(1).expect("a route");
    assert_eq!(route.members.len(), 2);
    assert_eq!(enabled(&s, AppCommand::UnrouteFolder), Some(true));
    // Stopping goes back to the master and removes the bus the route made.
    s.execute(AppCommand::UnrouteFolder);
    let doc = s.core().doc();
    assert!(doc.console.folder_routes.is_empty());
    assert!(doc.console.buses.is_empty(), "the folder's bus is gone");
}

#[test]
fn the_recording_meter_window_opens_and_closes_from_the_view_menu_and_is_remembered() {
    let path = temp("ui-state-recmeter.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    let view: Vec<_> = s.menu_model()[2]
        .items()
        .map(|i| i.label.as_ref().to_string())
        .collect();
    assert!(view.contains(&"Recording Meter".to_string()), "{view:?}");
    assert_eq!(
        AppCommand::ToggleRecordingMeter.command_id(),
        Some(("view.toggle_recording_meter", None))
    );
    assert!(!s.detached(WindowKind::RecordingMeter) && !s.menu_state().recording_meter);
    s.execute(AppCommand::ToggleRecordingMeter);
    assert!(s.detached(WindowKind::RecordingMeter) && s.menu_state().recording_meter);
    assert!(s.windows_wanted().contains(&WindowKind::RecordingMeter));
    assert_eq!(
        s.window_of(Pane::RecordingMeter),
        WindowKind::RecordingMeter
    );
    // It fills its own window and says that no track is armed.
    let (window, rect) = s.pane_rect(Pane::RecordingMeter).unwrap();
    assert_eq!((window, rect.y0), (WindowKind::RecordingMeter, 0.0));
    assert!(s.bar_height_in(WindowKind::RecordingMeter) == 0.0);
    let mut dl = atomik_ui::DisplayList::new();
    s.paint_in(WindowKind::RecordingMeter, &mut dl);
    assert!(
        dl.texts().contains(&"No track is armed"),
        "{:?}",
        dl.texts()
    );
    // The open window is saved; a new start opens it again, and closing it forgets it.
    s.flush_ui_state();
    assert!(UiState::load(&path).windows.recording_meter.detached);
    let mut s2 = shell_at(Some(path.clone()));
    assert!(s2.detached(WindowKind::RecordingMeter));
    s2.execute(AppCommand::ToggleRecordingMeter);
    assert!(!s2.detached(WindowKind::RecordingMeter));
    assert!(!s2.windows_wanted().contains(&WindowKind::RecordingMeter));
    let _ = std::fs::remove_file(&path);
}

/// A primary press at `pos` in the Big Meter window.
fn press_in_big_meter_window(s: &mut Shell<NullBackend>, pos: Point) {
    s.handle_in(
        WindowKind::BigMeter,
        &UiEvent::PointerDown {
            pos,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
            clicks: 1,
        },
    );
}

#[test]
fn detaching_the_big_meter_opens_a_window_and_docking_returns_the_overlay() {
    let mut s = shell();
    s.handle(&UiEvent::Resize(Size::new(1400.0, 900.0)));
    assert_eq!(
        AppCommand::DetachBigMeter.command_id(),
        Some(("view.detach_big_meter", None))
    );
    let view: Vec<_> = s.menu_model()[2]
        .items()
        .map(|i| i.label.as_ref().to_string())
        .collect();
    assert!(view.contains(&"Detach Big Meter".to_string()), "{view:?}");
    // Docked and shown, the overlay sits over the rack.
    s.execute(AppCommand::ToggleBigMeter);
    assert!(s.core().view().big_meter_rect().is_some());
    // Detaching: a window opens, sized for the meter, and the rack stops drawing it.
    s.execute(AppCommand::DetachBigMeter);
    assert!(s.detached(WindowKind::BigMeter) && s.menu_state().big_meter_detached);
    assert!(s.windows_wanted().contains(&WindowKind::BigMeter));
    assert!(s.core().view().big_meter_visible());
    assert!(s.core().view().big_meter_rect().is_none());
    let size = s.window_size(WindowKind::BigMeter).unwrap();
    assert_eq!(size, crate::app_core::big_meter_window_size());
    assert_eq!(
        WindowKind::BigMeter.title("Atomik Rack \u{2014} Song".to_string()),
        "Big Meter \u{2014} Song"
    );
    // It paints, and does not wake the main window with its own changes.
    let mut dl = atomik_ui::DisplayList::new();
    s.paint_in(WindowKind::BigMeter, &mut dl);
    assert!(!s.needs_repaint_in(WindowKind::BigMeter));
    // A press in the window reaches the meter (the mode buttons are in it).
    let layout = atomik_ui::big_meter::Layout::at(Point::new(
        crate::app_core::BIG_METER_MARGIN,
        crate::app_core::BIG_METER_MARGIN,
    ));
    press_in_big_meter_window(&mut s, Point::new(2.0, 2.0));
    assert!(
        s.detached(WindowKind::BigMeter),
        "a press outside does nothing"
    );
    // The detach button docks it again: the window closes, the overlay is back.
    press_in_big_meter_window(&mut s, layout.detach().center());
    assert!(!s.detached(WindowKind::BigMeter));
    assert!(!s.windows_wanted().contains(&WindowKind::BigMeter));
    assert!(s.core().view().big_meter_visible());
    assert!(s.core().view().big_meter_rect().is_some());
    // The command is a toggle, too.
    s.execute(AppCommand::DetachBigMeter);
    s.execute(AppCommand::DetachBigMeter);
    assert!(!s.windows_wanted().contains(&WindowKind::BigMeter));
}

#[test]
fn the_big_meter_window_closes_with_its_close_button_and_the_toggle() {
    let mut s = shell();
    s.handle(&UiEvent::Resize(Size::new(1400.0, 900.0)));
    // Detaching a hidden meter shows it, in its window.
    assert!(!s.core().view().big_meter_visible());
    s.execute(AppCommand::DetachBigMeter);
    assert!(s.core().view().big_meter_visible() && s.detached(WindowKind::BigMeter));
    // Its close button hides the meter and closes the window.
    let layout = atomik_ui::big_meter::Layout::at(Point::new(
        crate::app_core::BIG_METER_MARGIN,
        crate::app_core::BIG_METER_MARGIN,
    ));
    press_in_big_meter_window(&mut s, layout.close().center());
    assert!(!s.detached(WindowKind::BigMeter));
    assert!(!s.windows_wanted().contains(&WindowKind::BigMeter));
    assert!(!s.core().view().big_meter_visible() && !s.menu_state().big_meter);
    assert!(!s.core().view().big_meter_detached());
    // The View menu toggle while detached hides it and closes the window too.
    s.execute(AppCommand::DetachBigMeter);
    s.execute(AppCommand::ToggleBigMeter);
    assert!(!s.windows_wanted().contains(&WindowKind::BigMeter));
    assert!(!s.core().view().big_meter_visible());
    // The OS close button does the same.
    s.execute(AppCommand::DetachBigMeter);
    s.window_closed(WindowKind::BigMeter);
    assert!(!s.windows_wanted().contains(&WindowKind::BigMeter));
    assert!(!s.core().view().big_meter_visible() && !s.core().view().big_meter_detached());
}

#[test]
fn the_big_meter_has_hover_help_in_its_window_and_over_the_rack_and_help_mode_follows() {
    let mut s = shell();
    s.handle(&UiEvent::Resize(Size::new(1400.0, 900.0)));
    s.execute(AppCommand::DetachBigMeter);
    assert!(s.detached(WindowKind::BigMeter));
    let margin = crate::app_core::BIG_METER_MARGIN;
    let window = atomik_ui::big_meter::Layout::at(Point::new(margin, margin));
    let at = window.detach().center();
    let help = s.help_lookup(WindowKind::BigMeter, at, false).unwrap();
    assert_eq!(help.id.as_deref(), Some("rack.big_meter.detach"));
    // The bare panel says nothing.
    let bare = Point::new(
        window.panel().x0 + 140.0 * atomik_ui::big_meter::SCALE,
        window.panel().y0 + 95.0 * atomik_ui::big_meter::SCALE,
    );
    assert!(s.help_lookup(WindowKind::BigMeter, bare, false).is_none());
    // Help Mode: pointing at the meter in its window fills the panel of the main window.
    s.execute(AppCommand::HelpMode);
    let mv = |pos| UiEvent::PointerMove {
        pos,
        modifiers: Modifiers::NONE,
    };
    s.handle_in(
        WindowKind::BigMeter,
        &mv(window.mode(atomik_ui::big_meter::MeterMode::Ppm).center()),
    );
    assert_eq!(s.help_card().title, "Meter ballistics");
    s.handle_in(WindowKind::BigMeter, &mv(window.clip(1).center()));
    assert_eq!(s.help_card().title, "Clip lamp");
    s.execute(AppCommand::HelpMode);
    // Docked over the rack the overlay answers too, in main-window coordinates.
    s.execute(AppCommand::DetachBigMeter);
    let rect = s.core().view().big_meter_rect().expect("docked again");
    let rack = s.layout().rack.origin().to_vec2();
    let over = atomik_ui::big_meter::Layout::at(rect.origin())
        .close()
        .center()
        + rack;
    let help = s.help_lookup(WindowKind::Main, over, false).unwrap();
    assert_eq!(help.id.as_deref(), Some("rack.big_meter.close"));
}

#[test]
fn the_detached_big_meter_is_remembered_with_its_visibility() {
    let path = temp("ui-state-big-meter-window.json");
    let _ = std::fs::remove_file(&path);
    let mut s = shell_at(Some(path.clone()));
    s.execute(AppCommand::DetachBigMeter);
    s.flush_ui_state();
    let saved = UiState::load(&path);
    assert!(saved.windows.big_meter.detached && saved.big_meter_visible);
    let mut s2 = shell_at(Some(path.clone()));
    assert!(s2.detached(WindowKind::BigMeter));
    assert!(s2.windows_wanted().contains(&WindowKind::BigMeter));
    assert!(s2.core().view().big_meter_visible() && s2.core().view().big_meter_detached());
    assert!(s2.core().view().big_meter_rect().is_none());
    s2.execute(AppCommand::DetachBigMeter);
    assert!(!s2.core().view().big_meter_detached());
    let _ = std::fs::remove_file(&path);
}

/// Three synths named so that the name order differs from the console order, with their tracks.
fn three_named(s: &mut Shell<NullBackend>) {
    for (k, name) in [("a", "Synth 10"), ("b", "synth 2"), ("c", "Bass")] {
        add_synth(s, k);
        s.core_mut()
            .apply_command(Command::Rename {
                key: DeviceKey(k.into()),
                name: name.into(),
            })
            .unwrap();
        s.core_mut()
            .apply_command(Command::Song(atomik_model::SongCommand::AddTrack {
                device: DeviceKey(k.into()),
            }))
            .unwrap();
    }
}

fn console_sources(s: &Shell<NullBackend>) -> Vec<String> {
    s.core()
        .doc()
        .console
        .channels
        .iter()
        .filter_map(|c| c.source.as_ref().map(|k| k.0.clone()))
        .collect()
}

#[test]
fn sort_selected_orders_the_channels_by_name_in_one_undo_step_and_says_so() {
    let mut s = shell();
    s.execute(AppCommand::ToggleConsole);
    s.set_focus(Pane::Console);
    three_named(&mut s);
    assert_eq!(console_sources(&s), ["a", "b", "c"]);
    let strips: Vec<DeviceKey> = s
        .core()
        .doc()
        .console
        .channels
        .iter()
        .map(|c| c.channel.clone())
        .collect();
    s.core_mut().console_mut().set_selected_strips(&strips);
    assert!(s.core().strip_menu(Pane::Console).can_sort);
    s.execute(AppCommand::SortChannels(atomik_model::SortKey::Name));
    assert_eq!(console_sources(&s), ["c", "b", "a"]);
    assert_eq!(s.core().last_rejection(), Some("Sorted 2 channels by name"));
    // The tracks followed, and one undo puts all of it back.
    let tracks = |s: &Shell<NullBackend>| -> Vec<String> {
        s.core()
            .doc()
            .song
            .tracks
            .iter()
            .map(|t| t.device.0.clone())
            .collect()
    };
    assert_eq!(tracks(&s), ["c", "b", "a"]);
    s.execute(AppCommand::Undo);
    assert_eq!(console_sources(&s), ["a", "b", "c"]);
    assert_eq!(tracks(&s), ["a", "b", "c"]);
}

#[test]
fn sort_selected_needs_two_channels_and_says_so() {
    let mut s = shell();
    s.execute(AppCommand::ToggleConsole);
    s.set_focus(Pane::Console);
    three_named(&mut s);
    let one = s.core().doc().console.channels[0].channel.clone();
    s.core_mut()
        .console_mut()
        .set_selected_strips(std::slice::from_ref(&one));
    assert!(!s.core().strip_menu(Pane::Console).can_sort);
    s.execute(AppCommand::SortChannels(atomik_model::SortKey::Type));
    assert_eq!(
        s.core().last_rejection(),
        Some("Select two or more channels to sort")
    );
    assert_eq!(console_sources(&s), ["a", "b", "c"]);
}
