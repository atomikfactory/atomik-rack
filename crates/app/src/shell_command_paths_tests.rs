//! The one-handler-per-command rule: commands that used to have a shell arm and an
//! `AppCommand` (or none) now run the same way from the keys and the menus.

use super::*;
use crate::app_core::Pane;
use crate::session::NullBackend;
use atomik_ui::TransportAction;

fn shell() -> Shell<NullBackend> {
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(atomik_ui::keymap::Os::Windows),
            profile: None,
            in_window_menu: true,
            settings_path: None,
            ui_state_path: None,
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1000.0, 800.0)));
    s
}

#[test]
fn split_sub_from_the_command_closes_the_patch_menu() {
    let mut s = shell();
    s.patch_menu = Some(DeviceKey("synth".into()));
    s.execute(AppCommand::SplitSub);
    assert!(s.patch_menu.is_none());
    // The key path reaches the same arm.
    s.patch_menu = Some(DeviceKey("synth".into()));
    s.run_command("rack.split_sub", None);
    assert!(s.patch_menu.is_none());
}

#[test]
fn scale_tempo_dialog_opens_with_the_arrangement_focused() {
    let mut s = shell();
    s.set_focus(Pane::Arrangement);
    assert!(!s.scale_open());
    assert!(
        s.run_command("sequencer.scale_tempo", Some("dialog"))
            .is_some()
    );
    assert!(s.scale_open());
}

#[test]
fn scale_tempo_dialog_opens_with_the_rack_focused() {
    let mut s = shell();
    s.set_focus(Pane::Rack);
    assert!(
        s.run_command("sequencer.scale_tempo", Some("dialog"))
            .is_some()
    );
    assert!(s.scale_open());
}

#[test]
fn stop_from_the_command_returns_to_zero_when_idle() {
    let mut s = shell();
    s.core_mut().transport_action(TransportAction::Locate(960));
    assert!(!s.core().is_playing());
    assert_ne!(s.core().position(), 0);
    s.execute(AppCommand::Transport(TransportAction::Stop));
    assert_eq!(s.core().position(), 0);
}

#[test]
fn stop_from_the_command_stops_a_playing_song() {
    let mut s = shell();
    s.core_mut().transport_action(TransportAction::Play);
    assert!(s.core().is_playing());
    s.execute(AppCommand::Transport(TransportAction::Stop));
    assert!(!s.core().is_playing());
}

fn browser_shell() -> Shell<NullBackend> {
    let mut s = shell();
    s.set_focus(Pane::Rack);
    s.core_mut().view_mut().set_browser_visible(true);
    s
}

#[test]
fn the_browser_commands_move_the_highlight_like_the_arrows() {
    let mut s = browser_shell();
    let start = s.core().view().browser().highlighted;
    assert!(s.run_command("browser.move_down", None).is_some());
    let down = s.core().view().browser().highlighted;
    assert_ne!(down, start, "Down moved");
    assert!(s.run_command("browser.move_up", None).is_some());
    assert_eq!(s.core().view().browser().highlighted, start, "Up came back");
}

#[test]
fn browser_cancel_clears_the_search_then_leaves_the_field() {
    let mut s = browser_shell();
    for c in "eq".chars() {
        s.handle(&UiEvent::Key {
            key: Key::Char(c),
            modifiers: Modifiers::NONE,
            pressed: true,
        });
    }
    assert!(!s.core().view().browser_query().is_empty());
    assert!(s.run_command("browser.cancel", None).is_some());
    assert!(s.core().view().browser_query().is_empty());
    assert!(s.core().view().search_has_focus());
    assert!(s.run_command("browser.cancel", None).is_some());
    assert!(!s.core().view().search_has_focus());
    // Not focused: the command declines, the next binding runs.
    assert!(s.run_command("browser.cancel", None).is_none());
}

#[test]
fn browser_create_adds_the_highlighted_row() {
    let mut s = browser_shell();
    s.run_command("browser.move_down", None);
    let before = s.core().document().doc().devices.len();
    assert!(s.run_command("browser.create", None).is_some());
    assert_eq!(s.core().document().doc().devices.len(), before + 1);
}

#[test]
fn browser_commands_decline_when_the_browser_has_no_keyboard() {
    let mut s = shell();
    s.set_focus(Pane::Rack);
    for id in [
        "browser.move_down",
        "browser.move_up",
        "browser.create",
        "browser.cancel",
    ] {
        assert!(s.run_command(id, None).is_none(), "{id}");
    }
}
