//! The ARA commands of the menus (see `app_core_ara_commands.rs`): the list of plugins they
//! offer, Edit with ARA Plugin, Open, Detach, Make Unique and Reload, and what they say when they
//! refuse. The sessions run against the in-repo ARA test plugin in this process.

use super::*;

/// The registry command `id` with `arg`, run through the shell's table like a menu item or the QA
/// server would.
fn command(id: &str, arg: Option<&str>) -> crate::commands::AppCommand {
    crate::commands::AppCommand::from_command(id, arg).expect("a command of the registry")
}

#[test]
fn the_list_holds_the_usable_ara_plugins_sorted_by_name_and_the_menu_commands_point_into_it() {
    let core = ara_core();
    let list = core.ara_plugin_list();
    assert!(
        list.iter().any(|(_, name)| name == "Atomik Test ARA"),
        "the test plugin is offered: {list:?}"
    );
    let plugin = ara_plugin(&core);
    assert!(
        list.iter().all(|(p, _)| core
            .plugin_catalog()
            .entry(p)
            .is_some_and(|e| e.ara.is_some())),
        "only plugins with an ARA side"
    );
    let names: Vec<String> = list.iter().map(|(_, n)| n.to_lowercase()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "sorted by name like the browser");
    let place = list.iter().position(|(p, _)| *p == plugin).unwrap();
    assert_eq!(
        command("sequencer.ara_edit", Some(&place.to_string())),
        crate::commands::AppCommand::AraEdit(place),
        "the argument counts in the list"
    );

    // A plugin the user disabled or quarantined is not offered; the project that uses it still
    // loads it.
    let mut core = core;
    let id = plugin.type_id();
    core.plugins.user.set_disabled(&id, true);
    assert!(core.ara_plugin_list().iter().all(|(p, _)| *p != plugin));
    core.plugins.user.set_disabled(&id, false);
    assert!(core.ara_plugin_list().iter().any(|(p, _)| *p == plugin));
    while !core.plugins.user.is_quarantined(&id) {
        core.plugins.user.record_failure_because(&id, "it crashed");
    }
    assert!(core.ara_plugin_list().iter().all(|(p, _)| *p != plugin));
}

#[test]
fn the_list_offers_the_ara_plugins_of_both_formats() {
    let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    core.configure_plugins(config(true, &[PKG_ARA, PKG_ARA_CLAP]));
    let list = core.ara_plugin_list();
    for format in [
        atomik_device_sdk::PluginFormat::Vst3,
        atomik_device_sdk::PluginFormat::Clap,
    ] {
        assert!(
            list.iter()
                .any(|(p, name)| p.format == format && name == "Atomik Test ARA"),
            "{format:?} is offered: {list:?}"
        );
    }
    // A plugin of a library without an ARA factory is not offered, whatever its format.
    let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    core.configure_plugins(config(true, &["atomik-test-clap", "atomik-test-vst3"]));
    assert!(core.ara_plugin_list().is_empty());
}

#[test]
fn edit_with_refuses_with_a_reason_when_nothing_is_selected_or_the_place_is_not_in_the_list() {
    let t = Tmp::new("cmd-refuse");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    core.arrangement.set_selected_clips(&[]);
    assert!(!core.ara_edit_with(0));
    assert_eq!(
        core.last_rejection(),
        Some("Select an audio clip to edit with an ARA plugin")
    );
    core.arrangement.set_selected_clips(&clips);
    assert!(!core.ara_edit_with(99));
    assert_eq!(
        core.last_rejection(),
        Some("That ARA plugin is not in the list")
    );
    assert!(core.doc().ara.edits.is_empty(), "a refusal changes nothing");

    // Without ARA plugins the list is empty and the reason says so.
    let mut plain = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    assert!(!plain.ara_edit_with(0));
    assert_eq!(plain.last_rejection(), Some("No ARA plugin is installed"));
}

#[test]
fn a_menu_row_built_from_an_older_list_never_edits_with_another_plugin() {
    let t = Tmp::new("cmd-stale");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    let place = core
        .ara_plugin_list()
        .iter()
        .position(|(p, _)| *p == plugin)
        .unwrap();
    core.arrangement.set_selected_clips(&clips);
    // The menu was built when another plugin sat at this place.
    let other = PluginRef {
        id: "a plugin that left the list".to_string(),
        ..plugin.clone()
    };
    assert!(!core.ara_edit_with_expected(place, Some(&other)));
    assert_eq!(
        core.last_rejection(),
        Some("The list of ARA plugins changed: choose the plugin again")
    );
    assert!(core.doc().ara.edits.is_empty(), "nothing was attached");
    assert!(!core.ara_editor_wanted(&plugin), "no editor was asked for");

    // The same plugin at the place still works.
    assert!(core.ara_edit_with_expected(place, Some(&plugin)));
    assert_eq!(core.doc().ara.edits.len(), 1);
    ready(&mut core, &plugin);
    core.ara_close_editor(&plugin);
    until(&mut core, "the editor's thread to end", |c| {
        !c.ara_monitor_running(&plugin)
    });
}

#[test]
fn edit_with_makes_one_edit_and_two_regions_for_two_clips_of_one_file_and_opens_the_editor() {
    let t = Tmp::new("cmd-two");
    let mut core = ara_core();
    // One file, two clips on two tracks.
    let clips = song(&mut core, &t, &["a.wav", "a.wav"]);
    assert_eq!(clips.len(), 2);
    let plugin = ara_plugin(&core);
    let place = core
        .ara_plugin_list()
        .iter()
        .position(|(p, _)| *p == plugin)
        .unwrap();
    core.arrangement.set_selected_clips(&clips);
    assert!(core.ara_edit_with(place), "{:?}", core.last_rejection());
    assert_eq!(core.doc().ara.edits.len(), 1, "the clips share one edit");
    assert_eq!(edit_of(&core, clips[0]), edit_of(&core, clips[1]));
    assert!(
        core.ara_editor_wanted(&plugin),
        "the editor is asked for at once, before the plugin is ready"
    );
    ready(&mut core, &plugin);
    until(&mut core, "the editor to open", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Open
    });
    assert_eq!(
        core.ara_graph(&plugin).map(|g| g.regions.len()),
        Some(2),
        "two regions of the one source"
    );
    assert_eq!(core.ara_graph(&plugin).map(|g| g.sources.len()), Some(1));
    until(&mut core, "the selection to reach the plugin", |c| {
        c.ara_editor_selection_sent(&plugin)
            .is_some_and(|(regions, _, _)| regions == 2)
    });
    assert_eq!(
        core.arrangement.selected_clips().len(),
        2,
        "both clips stay selected"
    );

    // Doing it again edits nothing more and raises the editor.
    assert!(core.ara_edit_with(place));
    assert_eq!(core.doc().ara.edits.len(), 1);
    core.ara_close_editor(&plugin);
    until(&mut core, "the editor's thread to end", |c| {
        !c.ara_monitor_running(&plugin)
    });
}

#[test]
fn open_needs_an_ara_clip_and_opens_the_editor_of_its_edit() {
    let t = Tmp::new("cmd-open");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav", "b.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips[..1], &plugin);
    ready(&mut core, &plugin);
    core.arrangement.set_selected_clips(&clips[1..]);
    assert!(!core.ara_open_selected());
    assert_eq!(
        core.last_rejection(),
        Some("Select a clip that is edited with an ARA plugin")
    );
    core.arrangement.set_selected_clips(&clips);
    assert!(core.ara_open_selected(), "{:?}", core.last_rejection());
    until(&mut core, "the editor to open", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Open
    });
    core.ara_close_editor(&plugin);
    until(&mut core, "the editor's thread to end", |c| {
        !c.ara_monitor_running(&plugin)
    });
}

#[test]
fn detach_can_keep_the_sound_or_restore_the_original_and_each_is_one_undo_step() {
    let t = Tmp::new("cmd-detach");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav", "b.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    core.arrangement.set_selected_clips(&clips);

    assert!(core.ara_detach_selected(false));
    assert!(clips.iter().all(|c| audio_of(&core, *c).ara.is_none()));
    assert!(core.doc().ara.edits.is_empty(), "no clip points at an edit");
    core.undo();
    assert!(clips.iter().all(|c| audio_of(&core, *c).ara.is_some()));

    // Nothing is calculating in this song, so the sound can be kept.
    assert!(core.ara_detach_selected(true));
    assert!(clips.iter().all(|c| audio_of(&core, *c).ara.is_none()));
    core.undo();
    assert!(clips.iter().all(|c| audio_of(&core, *c).ara.is_some()));

    // A clip without an edit is not something to detach.
    core.arrangement.set_selected_clips(&[]);
    assert!(!core.ara_detach_selected(true));
    assert_eq!(
        core.last_rejection(),
        Some("Select a clip that is edited with an ARA plugin")
    );
}

#[test]
fn make_unique_gives_clips_that_share_an_edit_an_edit_of_their_own() {
    let t = Tmp::new("cmd-unique");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav", "a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    assert_eq!(edit_of(&core, clips[0]), edit_of(&core, clips[1]));
    core.arrangement.set_selected_clips(&clips[1..]);
    assert!(
        core.ara_make_unique_selected(),
        "{:?}",
        core.last_rejection()
    );
    assert_ne!(edit_of(&core, clips[0]), edit_of(&core, clips[1]));
    assert_eq!(core.doc().ara.edits.len(), 2);

    // The edits are not shared any more: the model says so.
    assert!(!core.ara_make_unique_selected());
    assert!(
        core.last_rejection()
            .is_some_and(|r| r.contains("not shared")),
        "{:?}",
        core.last_rejection()
    );
}

#[test]
fn reload_restarts_a_session_that_ended_and_leaves_a_running_one_alone() {
    let t = Tmp::new("cmd-reload");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    let s = script();
    s.borrow_mut().lost = None;
    script_documents(&mut core, vec![s.clone(), s.clone()]);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    core.arrangement.set_selected_clips(&clips);

    assert!(!core.ara_reload_selected());
    assert_eq!(
        core.last_rejection(),
        Some("The ARA plugin is running: there is nothing to reload")
    );

    s.borrow_mut().lost = Some("the process ended".to_string());
    until(&mut core, "the session to crash", |c| {
        matches!(
            c.ara_session_state(&plugin),
            Some(AraSessionState::Crashed(_))
        )
    });
    s.borrow_mut().lost = None;
    assert!(core.ara_reload_selected());
    ready(&mut core, &plugin);
}
