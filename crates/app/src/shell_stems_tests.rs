//! The method of Separate Stems in the shell: what the user chose is saved in `workflow.json`
//! and is the choice the next run starts with.

use super::*;
use crate::session::NullBackend;
use atomik_ui::StemsMethod;

fn shell(dir: &std::path::Path) -> Shell<NullBackend> {
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(atomik_ui::keymap::Os::Windows),
            profile: None,
            in_window_menu: true,
            settings_path: Some(dir.join("settings.json")),
            ui_state_path: None,
            library_path: None,
            library_root: Some(dir.join("Library")),
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1000.0, 800.0)));
    s
}

#[test]
fn the_stem_method_the_user_chose_is_saved_and_starts_the_next_run() {
    let dir = std::env::temp_dir().join(format!("atomik-shell-stems-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = shell(&dir);
    assert_eq!(s.core().stems_method(), StemsMethod::Builtin);
    // Nothing is written for the default.
    s.frame();
    let file = dir.join("workflow.json");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(!text.contains("stems_method"), "{text}");
    // The dialog chose the model (here the core is told, as the dialog's choice does).
    s.core_mut().set_stems_method(StemsMethod::Spleeter);
    s.frame();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"stems_method\": \"spleeter\""), "{text}");
    // A new run reads it back.
    let s2 = shell(&dir);
    assert_eq!(s2.core().stems_method(), StemsMethod::Spleeter);
    // And choosing the built-in split again is saved too.
    let mut s2 = s2;
    s2.core_mut().set_stems_method(StemsMethod::Builtin);
    s2.frame();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("stems_method"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
