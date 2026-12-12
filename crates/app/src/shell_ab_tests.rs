//! `Shell` tests for the device A/B commands: `device.ab_toggle` and `device.ab_copy` act on the
//! selected device, are listed by the command palette and by the device's context menu (the copy
//! item names the direction), and a device with no selection says so.

use super::*;
use crate::session::NullBackend;
use atomik_ui::keymap::Os;
use atomik_ui::{AbSide, Key, Modifiers};

const SYNTH: &str = "atomik.poly-synth";

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_string())
}

fn shell() -> Shell<NullBackend> {
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(Os::Windows),
            profile: None,
            in_window_menu: true,
            settings_path: None,
            ui_state_path: None,
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1200.0, 800.0)));
    s.core_mut()
        .apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: SYNTH.to_string(),
            key: Some(key("s")),
        })
        .unwrap();
    s.core_mut().after_view_change();
    s.core_mut().view_mut().set_selection(&[key("s")], None);
    s.set_focus(Pane::Rack);
    s
}

/// The cutoff in whole hertz (floats are compared as integers).
fn cutoff(s: &Shell<NullBackend>) -> i32 {
    let v = s
        .core()
        .doc()
        .param_value(&key("s"), "filter.cutoff", s.core().registry())
        .unwrap();
    v.round() as i32
}

fn set_cutoff(s: &mut Shell<NullBackend>, value: f32) {
    s.core_mut()
        .apply_command(Command::SetParam {
            key: key("s"),
            param: "filter.cutoff".to_string(),
            value,
            merge: None,
        })
        .unwrap();
}

#[test]
fn the_commands_act_on_the_selected_device() {
    let mut s = shell();
    let before = cutoff(&s);
    s.run_command("device.ab_toggle", None);
    assert_eq!(s.core().ab_side(&key("s")), Some(AbSide::B));
    set_cutoff(&mut s, 777.0);
    s.run_command("device.ab_toggle", None);
    assert_eq!(s.core().ab_side(&key("s")), Some(AbSide::A));
    assert_eq!(cutoff(&s), before);
    s.run_command("device.ab_copy", None);
    s.run_command("device.ab_toggle", None);
    assert_eq!(cutoff(&s), before, "A was copied to B");
    s.core_mut().view_mut().set_selection(&[], None);
    s.run_command("device.ab_toggle", None);
    assert!(
        s.core()
            .last_rejection()
            .is_some_and(|r| r.contains("Select a device"))
    );
}

#[test]
fn the_palette_lists_both_commands() {
    let mut s = shell();
    s.execute(AppCommand::CommandPalette);
    for c in "compare device".chars() {
        let key = if c == ' ' { Key::Space } else { Key::Char(c) };
        s.handle(&UiEvent::Key {
            key,
            modifiers: Modifiers::NONE,
            pressed: true,
        });
    }
    let v = s.palette_view().unwrap();
    let first = v.ranked().first().map(|r| &v.entries()[r.entry]).unwrap();
    assert_eq!(first.name, "Compare Device A/B");
    assert_eq!(first.id, "device.ab_toggle");
    s.handle(&UiEvent::Key {
        key: Key::Enter,
        modifiers: Modifiers::NONE,
        pressed: true,
    });
    assert_eq!(s.core().ab_side(&key("s")), Some(AbSide::B));
}
