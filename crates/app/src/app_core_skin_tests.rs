//! Device skins in the app: the default skin of new devices, the Skin command of the selection,
//! and what leaves the engine and the skins alone.

use super::*;
use crate::sink::RecordingSink;
use atomik_model::{
    ConsoleCommand, ContainerCommand, CreateOptions, CreateSource, InsertEffect, SongCommand,
    WorkflowCommand,
};
use atomik_ui::skin::SkinId;

const BASS: &str = "atomik.mono-bass";
const ORGAN: &str = "atomik.organ";

fn core(default: Option<SkinId>) -> AppCore<RecordingSink> {
    let mut c = AppCore::new(RecordingSink::new());
    c.set_default_skin(default);
    c
}

fn create(c: &mut AppCore<RecordingSink>, type_id: &str) -> DeviceKey {
    let before = skin_ops::device_types(c.doc());
    c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
        index: usize::MAX,
        source: CreateSource::Type(type_id.to_owned()),
        key: None,
        options: CreateOptions::default(),
    }))
    .unwrap();
    skin_ops::device_types(c.doc())
        .into_iter()
        .find(|(k, t)| t == type_id && !before.contains_key(k))
        .unwrap()
        .0
}

fn skin(c: &AppCore<RecordingSink>, key: &DeviceKey) -> String {
    c.doc().resolve(key).unwrap().skin.clone()
}

#[test]
fn a_new_device_gets_the_default_skin_in_the_step_that_made_it() {
    let mut c = core(Some(SkinId::Hardware));
    let depth = c.document.undo_depth();
    let bass = create(&mut c, BASS);
    assert_eq!(skin(&c, &bass), "hardware");
    assert_eq!(c.document.undo_depth(), depth + 1);
    c.set_default_skin(Some(SkinId::Synthwave));
    let organ = create(&mut c, ORGAN);
    assert_eq!(
        skin(&c, &organ),
        "",
        "a type without the skin stays standard"
    );
    c.undo();
    c.undo();
    assert!(c.doc().resolve(&bass).is_none(), "one step each");
    c.redo();
    assert_eq!(skin(&c, &bass), "hardware");
}

#[test]
fn without_a_default_a_new_device_is_standard() {
    let mut c = core(None);
    let bass = create(&mut c, BASS);
    assert_eq!(skin(&c, &bass), "");
}

#[test]
fn a_device_added_from_the_browser_list_gets_it_and_a_duplicate_keeps_its_own() {
    let mut c = core(Some(SkinId::Hardware));
    c.apply_command(Command::AddDevice {
        index: 0,
        type_id: ORGAN.into(),
        key: Some(DeviceKey("o".into())),
    })
    .unwrap();
    let organ = DeviceKey("o".into());
    assert_eq!(skin(&c, &organ), "hardware");
    c.view
        .set_selection(std::slice::from_ref(&organ), Some(&organ));
    c.set_skin_of_selection(STANDARD_SKIN_ARG);
    assert_eq!(skin(&c, &organ), "");
    let before = skin_ops::device_types(c.doc());
    c.apply_command(Command::Workflow(WorkflowCommand::DuplicateDevices {
        keys: vec![organ],
        route: false,
    }))
    .unwrap();
    let copy = skin_ops::device_types(c.doc())
        .into_keys()
        .find(|k| !before.contains_key(k))
        .unwrap();
    assert_eq!(skin(&c, &copy), "", "a copy is not a new device");
}

#[test]
fn a_new_effect_gets_it_in_the_rack_on_an_insert_chain_and_in_a_container() {
    let mut c = core(Some(SkinId::Hardware));
    let bass = create(&mut c, BASS);
    let find = |c: &AppCore<RecordingSink>, type_id: &str| -> Vec<DeviceKey> {
        skin_ops::device_types(c.doc())
            .into_iter()
            .filter(|(_, t)| t == type_id)
            .map(|(k, _)| k)
            .collect()
    };
    let new = |type_id: &str| InsertEffect::New {
        type_id: type_id.to_owned(),
    };
    let channel = c.doc().console.channel_of(&bass).unwrap().channel.clone();
    let master = c.doc().console.master.clone().unwrap();
    c.apply_command(Command::Console(ConsoleCommand::SetInsert {
        channel: channel.clone(),
        slot: 0,
        effect: Some(new("atomik.compressor")),
    }))
    .unwrap();
    c.apply_command(Command::Console(ConsoleCommand::AddInsert {
        channel: master,
        slot: 0,
        effect: new("atomik.eq"),
    }))
    .unwrap();
    for type_id in ["atomik.compressor", "atomik.eq"] {
        let keys = find(&c, type_id);
        assert_eq!(keys.len(), 1, "{type_id}");
        assert_eq!(skin(&c, &keys[0]), "hardware", "{type_id}");
    }
    c.apply_command(Command::AddDevice {
        index: usize::MAX,
        type_id: "atomik.container".into(),
        key: Some(DeviceKey("box".into())),
    })
    .unwrap();
    c.apply_command(Command::Container(ContainerCommand::AddInner {
        container: DeviceKey("box".into()),
        type_id: "atomik.reverb".into(),
        index: 0,
        key: None,
        auto_split: false,
    }))
    .unwrap();
    let keys = find(&c, "atomik.reverb");
    assert_eq!(keys.len(), 1);
    assert_eq!(skin(&c, &keys[0]), "hardware");
}

#[test]
fn set_skin_applies_to_every_selected_device_that_has_it_in_one_step() {
    let mut c = core(None);
    let bass = create(&mut c, BASS);
    let organ = create(&mut c, ORGAN);
    let mixer = DeviceKey("mixer".into());
    c.apply_command(Command::AddDevice {
        index: 0,
        type_id: "atomik.line-mixer".into(),
        key: Some(mixer.clone()),
    })
    .unwrap();
    let keys = [bass.clone(), organ.clone(), mixer.clone()];
    c.view.set_selection(&keys, Some(&bass));
    assert_eq!(c.skin_menu(), Some((BASS.to_owned(), String::new())));
    let depth = c.document.undo_depth();
    c.set_skin_of_selection("hardware");
    assert_eq!(
        (skin(&c, &bass), skin(&c, &organ), skin(&c, &mixer)),
        ("hardware".into(), "hardware".into(), String::new())
    );
    assert_eq!(c.document.undo_depth(), depth + 1);
    // Choosing it again records nothing.
    c.set_skin_of_selection("hardware");
    assert_eq!(c.document.undo_depth(), depth + 1);
    c.undo();
    assert_eq!(
        (skin(&c, &bass), skin(&c, &organ)),
        (String::new(), String::new())
    );
    c.view
        .set_selection(std::slice::from_ref(&mixer), Some(&mixer));
    assert_eq!(c.skin_menu(), None);
}

#[test]
fn a_skin_change_does_not_reach_the_engine() {
    let mut c = core(None);
    let bass = create(&mut c, BASS);
    c.apply_command(Command::Song(SongCommand::SetTrackFlags {
        device: bass.clone(),
        muted: false,
        solo: false,
        armed: false,
    }))
    .unwrap();
    c.view
        .set_selection(std::slice::from_ref(&bass), Some(&bass));
    let sent = c.sink().calls.len();
    c.set_skin_of_selection("hardware");
    assert_eq!(c.sink().calls.len(), sent, "nothing for the engine");
    c.undo();
    assert_eq!(c.sink().calls.len(), sent);
}

#[test]
fn the_commands_arguments_are_standard_and_every_skin() {
    let mut want = vec![STANDARD_SKIN_ARG];
    want.extend(SkinId::ALL.map(SkinId::id));
    assert_eq!(atomik_ui::keymap::SKIN_ARGS, want.as_slice());
}

#[test]
fn a_loaded_library_patch_is_a_new_device_and_a_paste_is_not() {
    let dir = std::env::temp_dir().join(format!("atomik-app-skin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut c = core(None);
    let bass = create(&mut c, BASS);
    let snapshot =
        atomik_model::DeviceSnapshot::capture(c.doc(), std::slice::from_ref(&bass), false).unwrap();
    let path = dir.join("Plain Bass.atomikpatch");
    std::fs::write(&path, atomik_model::save_device_item(&snapshot, c.doc())).unwrap();
    c.set_default_skin(Some(SkinId::Hardware));
    let before = skin_ops::device_types(c.doc());
    c.load_library_item(&path, crate::app_core::LoadTarget::Default);
    let loaded = skin_ops::device_types(c.doc())
        .into_iter()
        .find(|(k, t)| t == BASS && !before.contains_key(k))
        .unwrap()
        .0;
    assert_eq!(skin(&c, &loaded), "hardware");
    assert_eq!(skin(&c, &bass), "", "the devices there already keep theirs");
    // A paste of the standard bass stays standard.
    let before = skin_ops::device_types(c.doc());
    c.apply_command(Command::Workflow(WorkflowCommand::PasteDevices {
        snapshot,
        container: None,
        at: usize::MAX,
        route: false,
    }))
    .unwrap();
    let pasted = skin_ops::device_types(c.doc())
        .into_keys()
        .find(|k| !before.contains_key(k))
        .unwrap();
    assert_eq!(skin(&c, &pasted), "");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_device_menu_lists_the_skins_of_the_device_with_its_own_checked() {
    use crate::context_menus::{MenuEnable, specs, with_skin_menu};
    use atomik_ui::ContextTarget;
    use atomik_ui::context_menu::Spec;
    let menu = |device| {
        with_skin_menu(specs(ContextTarget::Device, &MenuEnable::default()), device)
            .into_iter()
            .find_map(|s| match s {
                Spec::Submenu {
                    label: "Skin",
                    items,
                    ..
                } => Some(
                    items
                        .into_iter()
                        .filter_map(|i| match i {
                            Spec::Item {
                                command: "rack.set_skin",
                                arg,
                                checked,
                                ..
                            } => Some((arg.unwrap(), checked.unwrap())),
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
    };
    assert_eq!(menu(None), None);
    let want = |current: &str| {
        let mut v = vec![(STANDARD_SKIN_ARG, current.is_empty())];
        v.extend(atomik_ui::skin::skins_for(BASS).map(|s| (s.id(), s.id() == current)));
        Some(v)
    };
    for current in ["", "hardware", "from-the-future"] {
        assert_eq!(menu(Some((BASS, current))), want(current), "{current:?}");
    }
}

#[test]
fn the_new_device_skin_is_a_setting_that_old_files_lack() {
    use crate::keymap_store::WorkflowPrefs;
    assert_eq!(
        WorkflowPrefs::from_json("{}").unwrap().new_device_skin,
        None
    );
    let choices = crate::interface_tab::new_skin_choices();
    assert_eq!(
        choices,
        [None, Some(SkinId::Hardware), Some(SkinId::Synthwave)],
        "only the skins several devices have"
    );
    // A skin of one device written in the file by hand is not a default.
    assert_eq!(
        WorkflowPrefs::from_json(r#"{"new_device_skin":"aurora"}"#)
            .unwrap()
            .new_device_skin,
        None
    );
    for &choice in &choices {
        let prefs = WorkflowPrefs {
            new_device_skin: choice,
            ..WorkflowPrefs::default()
        };
        assert_eq!(WorkflowPrefs::from_json(&prefs.to_json()).unwrap(), prefs);
    }
    // The row steps through Standard and every skin, both ways round.
    let mut at = None;
    for _ in 0..choices.len() {
        at = crate::interface_tab::step_skin(at, false);
    }
    assert_eq!(at, None);
    assert_eq!(
        crate::interface_tab::step_skin(None, true),
        Some(SkinId::Synthwave)
    );
}

#[test]
fn a_chosen_skin_is_what_the_next_device_of_the_type_gets() {
    let mut c = core(Some(SkinId::Hardware));
    let pick = |c: &mut AppCore<RecordingSink>, key: &DeviceKey, skin: &str| {
        c.view.set_selection(std::slice::from_ref(key), Some(key));
        c.set_skin_of_selection(skin);
    };
    let bass = create(&mut c, BASS);
    pick(&mut c, &bass, "synthwave");
    let depth = c.document.undo_depth();
    let second = create(&mut c, BASS);
    assert_eq!(skin(&c, &second), "synthwave");
    assert_eq!(
        c.document.undo_depth(),
        depth + 1,
        "one step with the create"
    );
    let organ = create(&mut c, ORGAN);
    assert_eq!(skin(&c, &organ), "hardware", "another type: the setting");
    // Standard is a choice too, and goes before the setting.
    pick(&mut c, &second, STANDARD_SKIN_ARG);
    let third = create(&mut c, BASS);
    assert_eq!(skin(&c, &third), "");
    assert_eq!(skin(&c, &bass), "synthwave", "the others keep theirs");
    // Choosing the skin a device already has counts.
    pick(&mut c, &bass, "synthwave");
    let fourth = create(&mut c, BASS);
    assert_eq!(skin(&c, &fourth), "synthwave");
}

#[test]
fn a_chosen_skin_works_without_the_setting_and_an_unknown_one_falls_back_to_it() {
    let mut c = core(None);
    c.set_type_skins([(BASS.to_owned(), "synthwave".to_owned())].into());
    let bass = create(&mut c, BASS);
    assert_eq!(skin(&c, &bass), "synthwave");
    c.set_type_skins([(BASS.to_owned(), "from-the-future".to_owned())].into());
    let bass = create(&mut c, BASS);
    assert_eq!(skin(&c, &bass), "");
    c.set_default_skin(Some(SkinId::Hardware));
    let bass = create(&mut c, BASS);
    assert_eq!(skin(&c, &bass), "hardware");
}

#[test]
fn the_chosen_skins_are_saved_with_the_preferences() {
    use crate::keymap_store::WorkflowPrefs;
    let prefs = WorkflowPrefs {
        instrument_skins: [
            (BASS.to_owned(), "from-the-future".to_owned()),
            (ORGAN.to_owned(), STANDARD_SKIN_ARG.to_owned()),
        ]
        .into(),
        ..WorkflowPrefs::default()
    };
    assert_eq!(WorkflowPrefs::from_json(&prefs.to_json()).unwrap(), prefs);
    let odd = WorkflowPrefs::from_json(r#"{"instrument_skins":{"a":1,"b":"hardware"}}"#).unwrap();
    assert_eq!(
        odd.instrument_skins,
        [("b".to_owned(), "hardware".to_owned())].into()
    );
}
