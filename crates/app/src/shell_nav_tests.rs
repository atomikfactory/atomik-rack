//! Navigation chrome in the shell: the Song Overview toggle and its saved state, and the piano
//! roll's neighbouring-clip choice that is kept between runs.

use super::*;
use crate::session::NullBackend;
use atomik_ui::keymap::Os;

fn shell_with(ui_state: Option<&str>) -> Shell<NullBackend> {
    let dir = std::env::temp_dir().join(format!(
        "atomik-nav-ui-{}-{}",
        std::process::id(),
        ui_state.map_or(0, str::len)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ui-state.json");
    if let Some(text) = ui_state {
        std::fs::write(&path, text).unwrap();
    }
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(Os::Windows),
            profile: None,
            in_window_menu: true,
            settings_path: None,
            ui_state_path: Some(path),
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1200.0, 800.0)));
    let _ = std::fs::remove_dir_all(&dir);
    s
}

#[test]
fn the_song_overview_is_on_by_default_and_the_command_toggles_and_saves_it() {
    let mut s = shell_with(None);
    assert!(s.core().arrangement().song_overview_visible());
    assert!(s.ui_state().show_song_overview);
    assert_eq!(
        AppCommand::from_command("view.toggle_song_overview", None),
        Some(AppCommand::ToggleSongOverview)
    );
    assert_eq!(
        AppCommand::from_command("view.toggle_song_overview", None),
        Some(AppCommand::ToggleSongOverview)
    );
    assert!(s.menu_state().song_overview);
    s.execute(AppCommand::ToggleSongOverview);
    assert!(!s.core().arrangement().song_overview_visible());
    assert!(!s.ui_state().show_song_overview && !s.menu_state().song_overview);
    s.execute(AppCommand::ToggleSongOverview);
    assert!(s.core().arrangement().song_overview_visible() && s.ui_state().show_song_overview);
}

#[test]
fn the_saved_choices_are_restored_at_start() {
    let s = shell_with(Some(
        r#"{"show_song_overview": false, "piano_roll_neighbours": false}"#,
    ));
    assert!(!s.core().arrangement().song_overview_visible());
    assert!(!s.core().piano_roll().neighbours_on());
    let s = shell_with(Some(r#"{"show_song_overview": true}"#));
    assert!(s.core().arrangement().song_overview_visible());
    assert!(
        s.core().piano_roll().neighbours_on(),
        "an older file shows the neighbours"
    );
}
