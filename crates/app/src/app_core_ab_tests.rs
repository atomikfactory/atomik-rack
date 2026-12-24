//! A/B compare on every device (`app_core_ab.rs`): the toggle swaps the two settings of a built-in
//! device, one undo step per switch with the live letter following undo and redo, Copy puts the
//! live settings in the other slot, a deleted or replaced device and a new or opened song drop
//! the slots, a save writes the live slot only, and a plugin is read before a switch (one that
//! cannot hand its state over refuses and nothing changes).

use super::*;
use crate::offline_sink::OfflineSink;
use crate::plugin_test_support::{GAIN, PKG, add_plugin, config};
use crate::sink::RecordingSink;
use atomik_model::{CreateSource, WorkflowCommand, empty_doc, save_project};
use atomik_plugin_host::{NullBackend, NullBehavior, NullPlugin, NullStats};
use atomik_render::plugins::{PluginHost, PluginIsolation};
use atomik_ui::{AbRequest, AbSide, UiAction};

const SYNTH: &str = "atomik.poly-synth";
const DELAY: &str = "atomik.stereo-delay";
const CUTOFF: &str = "filter.cutoff";

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_string())
}

fn core_with(type_id: &str, k: &str, cutoff: f32) -> AppCore<RecordingSink> {
    let mut c = AppCore::with_registry(RecordingSink::new(), default_registry(), empty_doc(), None);
    c.apply_command(Command::AddDevice {
        index: usize::MAX,
        type_id: type_id.to_string(),
        key: Some(key(k)),
    })
    .unwrap();
    if type_id == SYNTH {
        set_cutoff(&mut c, k, cutoff);
    }
    c
}

fn set_cutoff(c: &mut AppCore<RecordingSink>, k: &str, value: f32) {
    c.apply_command(Command::SetParam {
        key: key(k),
        param: CUTOFF.to_string(),
        value,
        merge: None,
    })
    .unwrap();
}

/// The cutoff in whole hertz (floats are compared as integers).
fn cutoff(c: &AppCore<RecordingSink>, k: &str) -> i32 {
    let v = c
        .doc()
        .device(&key(k))
        .unwrap()
        .params
        .get(CUTOFF)
        .copied()
        .unwrap();
    v.round() as i32
}

fn depth(c: &AppCore<RecordingSink>) -> usize {
    c.document.undo_depth()
}

/// A synth `s` that holds 1000 Hz in A and 4000 Hz in B, B live.
fn comparing() -> AppCore<RecordingSink> {
    let mut c = core_with(SYNTH, "s", 1000.0);
    assert!(c.device_ab_toggle(&key("s")));
    set_cutoff(&mut c, "s", 4000.0);
    c
}

#[test]
fn the_first_switch_makes_b_a_copy_of_a_and_changes_nothing() {
    let mut c = core_with(SYNTH, "s", 1000.0);
    let before = depth(&c);
    assert_eq!(c.ab_side(&key("s")), None);
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(c.ab_side(&key("s")), Some(AbSide::B));
    assert_eq!(cutoff(&c, "s"), 1000, "B is a copy of A");
    assert_eq!(depth(&c), before, "nothing was edited, so no undo step");
    // The view draws the chip for the live slot.
    assert_eq!(c.view().ab_side(&key("s")), Some(AbSide::B));
}

#[test]
fn a_skin_is_not_part_of_the_compared_settings() {
    let mut c = comparing();
    let skin = |c: &AppCore<RecordingSink>| c.doc().device(&key("s")).unwrap().skin.clone();
    c.apply_command(Command::SetSkin {
        key: key("s"),
        skin: "hardware".into(),
    })
    .unwrap();
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!((cutoff(&c, "s"), skin(&c).as_str()), (1000, "hardware"));
    // Slots that differ in the skin alone are the same settings: nothing to apply.
    set_cutoff(&mut c, "s", 4000.0);
    c.apply_command(Command::SetSkin {
        key: key("s"),
        skin: String::new(),
    })
    .unwrap();
    let before = depth(&c);
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(depth(&c), before);
    assert_eq!(skin(&c), "");
}

#[test]
fn the_toggle_swaps_the_two_settings_both_ways() {
    let mut c = comparing();
    assert_eq!(cutoff(&c, "s"), 4000);
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(
        (cutoff(&c, "s"), c.ab_side(&key("s"))),
        (1000, Some(AbSide::A))
    );
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(
        (cutoff(&c, "s"), c.ab_side(&key("s"))),
        (4000, Some(AbSide::B))
    );
    // A knob turned on the live side is kept in that side only.
    set_cutoff(&mut c, "s", 5000.0);
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(cutoff(&c, "s"), 1000);
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(cutoff(&c, "s"), 5000);
}

#[test]
fn a_switch_is_one_undo_step_and_undo_and_redo_keep_the_letter_true() {
    let mut c = comparing();
    let before = depth(&c);
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(depth(&c), before + 1, "one step for one switch");
    assert_eq!(c.ab_side(&key("s")), Some(AbSide::A));
    // Undo goes back to the settings B held, and B is the live letter again.
    assert!(c.undo());
    assert_eq!(
        (cutoff(&c, "s"), c.ab_side(&key("s"))),
        (4000, Some(AbSide::B))
    );
    // Switching again goes to A, as if nothing had happened.
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(
        (cutoff(&c, "s"), c.ab_side(&key("s"))),
        (1000, Some(AbSide::A))
    );
    assert!(c.undo());
    assert!(c.redo());
    assert_eq!(
        (cutoff(&c, "s"), c.ab_side(&key("s"))),
        (1000, Some(AbSide::A))
    );
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(cutoff(&c, "s"), 4000);
}

#[test]
fn a_new_edit_after_an_undone_switch_leaves_the_slots_alone() {
    let mut c = comparing();
    assert!(c.device_ab_toggle(&key("s")));
    assert!(c.undo());
    // The redo of the switch is gone once the user edits something else.
    set_cutoff(&mut c, "s", 4500.0);
    assert!(!c.redo());
    assert_eq!(c.ab_side(&key("s")), Some(AbSide::B));
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(cutoff(&c, "s"), 1000);
}

#[test]
fn copy_puts_the_live_settings_in_the_other_slot_without_touching_the_device() {
    let mut c = comparing();
    let before = depth(&c);
    assert!(c.device_ab_copy(&key("s")));
    assert_eq!(depth(&c), before, "copy edits nothing");
    assert_eq!(
        (cutoff(&c, "s"), c.ab_side(&key("s"))),
        (4000, Some(AbSide::B))
    );
    assert_eq!(
        c.last_rejection(),
        Some(
            format!(
                "{}: settings B copied to settings A",
                c.device_label(&key("s"))
            )
            .as_str()
        ),
        "the status line says which way"
    );
    // A now holds 4000 as well: the switch changes the letter and nothing else.
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(
        (cutoff(&c, "s"), c.ab_side(&key("s"))),
        (4000, Some(AbSide::A))
    );
    assert_eq!(depth(&c), before, "equal settings need no step");
    // From A, copy goes the other way.
    set_cutoff(&mut c, "s", 700.0);
    assert!(c.device_ab_copy(&key("s")));
    assert_eq!(
        c.last_rejection(),
        Some(
            format!(
                "{}: settings A copied to settings B",
                c.device_label(&key("s"))
            )
            .as_str()
        )
    );
    assert!(c.device_ab_toggle(&key("s")));
    assert_eq!(cutoff(&c, "s"), 700);
}

#[test]
fn copy_on_a_device_that_is_not_compared_starts_with_a_live() {
    let mut c = core_with(SYNTH, "s", 1000.0);
    assert!(c.device_ab_copy(&key("s")));
    assert_eq!(c.ab_side(&key("s")), Some(AbSide::A));
    assert_eq!(cutoff(&c, "s"), 1000);
}

#[test]
fn every_device_kind_can_be_compared_but_the_console_devices() {
    let mut c = core_with(DELAY, "fx", 0.0);
    assert!(c.device_ab_toggle(&key("fx")), "an effect");
    let mut c = AppCore::with_registry(
        RecordingSink::new(),
        default_registry(),
        atomik_model::new_project_doc(),
        None,
    );
    let master = c.doc().console.master.clone().expect("a master");
    assert!(!c.device_ab_toggle(&master));
    assert!(!c.is_comparing(&master));
    assert!(
        c.last_rejection()
            .is_some_and(|r| r.contains("not available")),
        "{:?}",
        c.last_rejection()
    );
}

#[test]
fn a_deleted_or_replaced_device_drops_its_slots_and_undo_does_not_bring_them_back() {
    let mut c = comparing();
    c.apply_command(Command::RemoveDevice { key: key("s") })
        .unwrap();
    assert!(!c.is_comparing(&key("s")));
    assert_eq!(c.view().ab_side(&key("s")), None);
    assert!(c.undo(), "the delete is undone");
    assert!(!c.is_comparing(&key("s")), "the slots do not come back");

    let mut c = core_with(DELAY, "fx", 0.0);
    assert!(c.device_ab_toggle(&key("fx")));
    c.apply_command(Command::Workflow(WorkflowCommand::ReplaceDevice {
        target: key("fx"),
        source: CreateSource::Type("atomik.reverb".to_string()),
    }))
    .unwrap();
    assert!(!c.is_comparing(&key("fx")), "the replacement starts clean");
}

#[test]
fn a_save_writes_the_live_slot_and_a_reopened_song_has_no_b() {
    let mut c = comparing();
    assert!(c.device_ab_toggle(&key("s")));
    let text = save_project(c.doc());
    let mut d = AppCore::with_registry(RecordingSink::new(), default_registry(), empty_doc(), None);
    d.open_str(&text, None).unwrap();
    assert_eq!(cutoff(&d, "s"), 1000, "what the device held when saved");
    assert!(!d.is_comparing(&key("s")));
    // Opening a song in the core that compared drops the slots too, and so does a new song.
    c.open_str(&text, None).unwrap();
    assert!(!c.is_comparing(&key("s")));
    let mut c = comparing();
    c.new_document();
    assert!(!c.is_comparing(&key("s")));
}

#[test]
fn the_view_actions_and_the_selected_device_commands_do_the_same() {
    let mut c = core_with(SYNTH, "s", 1000.0);
    c.after_view_change();
    c.view_mut().set_selection(&[key("s")], None);
    c.handle_action(UiAction::DeviceAb {
        device: key("s"),
        request: AbRequest::Toggle,
    });
    assert_eq!(c.ab_side(&key("s")), Some(AbSide::B));
    set_cutoff(&mut c, "s", 3000.0);
    assert!(c.ab_toggle_selected());
    assert_eq!(
        (cutoff(&c, "s"), c.ab_side(&key("s"))),
        (1000, Some(AbSide::A))
    );
    assert!(c.ab_copy_selected());
    c.view_mut().set_selection(&[], None);
    assert!(!c.ab_toggle_selected());
    assert!(
        c.last_rejection()
            .is_some_and(|r| r.contains("Select a device"))
    );
}

// ------------------------------------------------------------------ a plugin

fn plugin_core() -> (AppCore<OfflineSink>, std::sync::Arc<NullStats>, DeviceKey) {
    let config = config(true, &[PKG]);
    let scanned = config
        .cache
        .files()
        .flat_map(|f| f.plugins.iter())
        .find(|p| p.plugin.type_id() == GAIN)
        .expect("the test gain effect is scanned")
        .clone();
    let backend = NullBackend::new().with_plugin(NullPlugin {
        path: PathBuf::from("null.clap"),
        plugin: scanned.plugin,
        layout: scanned.layout,
        behavior: NullBehavior::Gain(0.5),
        latency: 0,
    });
    let stats = backend.stats();
    let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    core.plugins.host =
        PluginHost::with_backends(PluginIsolation::InProcess, vec![Box::new(backend)]);
    core.configure_plugins(config);
    add_plugin(&mut core, GAIN, "echo");
    core.frame();
    stats.edit_state(b"preset A");
    core.plugins_capture_all();
    (core, stats, key("echo"))
}

fn stored(core: &AppCore<OfflineSink>, device: &DeviceKey) -> Option<Vec<u8>> {
    core.doc()
        .resolve(device)
        .and_then(|d| d.plugin.as_ref())
        .and_then(|p| p.state.as_deref().map(|b| b.0.clone()))
}

fn live(core: &mut AppCore<OfflineSink>, device: &DeviceKey) -> Vec<u8> {
    let id = core.plugin_instance(device).unwrap();
    core.plugin_host().manager().capture_state(id).unwrap().0
}

#[test]
fn a_plugin_switches_between_two_states_and_the_live_plugin_follows() {
    let (mut core, stats, dev) = plugin_core();
    assert!(core.device_ab_toggle(&dev));
    assert_eq!(core.ab_side(&dev), Some(AbSide::B));
    // The user picks another preset in the plugin's window: it is B now.
    stats.edit_state(b"preset B");
    let before = core.document.undo_depth();
    assert!(core.device_ab_toggle(&dev), "{:?}", core.last_rejection());
    assert_eq!(core.ab_side(&dev), Some(AbSide::A));
    assert_eq!(stored(&core, &dev).as_deref(), Some(&b"preset A"[..]));
    assert_eq!(live(&mut core, &dev), b"preset A", "the plugin got A back");
    assert_eq!(core.document.undo_depth(), before + 1, "one undo step");
    assert!(core.device_ab_toggle(&dev));
    assert_eq!(live(&mut core, &dev), b"preset B");
    assert_eq!(stored(&core, &dev).as_deref(), Some(&b"preset B"[..]));
    // Undo goes back to A and the letter follows.
    assert!(core.undo());
    assert_eq!(core.ab_side(&dev), Some(AbSide::A));
    assert_eq!(live(&mut core, &dev), b"preset A");
}

#[test]
fn a_plugin_that_cannot_hand_over_its_state_refuses_and_nothing_changes() {
    let (mut core, stats, dev) = plugin_core();
    // The channel to a plugin carries a limited size; a smaller limit stands in.
    stats.set_state_limit(1000);
    stats.edit_state(&[7u8; 2000]);
    let before = (stored(&core, &dev), core.document.undo_depth());
    assert!(!core.device_ab_toggle(&dev));
    assert!(!core.is_comparing(&dev), "no slots were made");
    assert!(
        core.last_rejection()
            .is_some_and(|r| r.contains("could not be read")),
        "{:?}",
        core.last_rejection()
    );
    assert_eq!((stored(&core, &dev), core.document.undo_depth()), before);
    assert!(!core.device_ab_copy(&dev));
    assert!(!core.is_comparing(&dev));
}

#[test]
fn a_plugin_that_was_comparing_refuses_the_switch_when_its_state_grows_too_large() {
    let (mut core, stats, dev) = plugin_core();
    assert!(core.device_ab_toggle(&dev));
    stats.set_state_limit(1000);
    stats.edit_state(&[7u8; 2000]);
    let depth = core.document.undo_depth();
    assert!(!core.device_ab_toggle(&dev));
    assert_eq!(
        core.ab_side(&dev),
        Some(AbSide::B),
        "the letter did not move"
    );
    assert_eq!(core.document.undo_depth(), depth);
    assert_eq!(stored(&core, &dev).as_deref(), Some(&b"preset A"[..]));
}
