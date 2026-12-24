//! A device's skin (project format 53): the command, what keeps it, what leaves it alone and the
//! saved field.

mod common;

use atomik_model::{
    Command, ContainerCommand, DeviceSnapshot, Document, ModelError, PROJECT_VERSION, SyncOp,
    WorkflowCommand, devices_from_text, devices_to_text, empty_doc, load_device_item, load_project,
    save_device_item, save_project,
};
use common::*;
use serde_json::Value;

const HW: &str = "hardware";

fn skin(k: &str, skin: &str) -> Command {
    Command::SetSkin {
        key: key(k),
        skin: skin.to_owned(),
    }
}

fn synths(keys: &[&str]) -> (Document, atomik_device_sdk::Registry) {
    let r = registry();
    let mut d = Document::new(empty_doc());
    for (i, k) in keys.iter().enumerate() {
        d.apply(add(i, SYNTH, Some(k)), &r).unwrap();
    }
    (d, r)
}

fn skin_of<'d>(d: &'d Document, k: &str) -> &'d str {
    &d.doc().resolve(&key(k)).unwrap().skin
}

#[test]
fn set_skin_is_a_view_change_and_one_undo_step() {
    let (mut d, r) = synths(&["a"]);
    assert_eq!(skin_of(&d, "a"), "", "a new device is standard");
    let depth = d.undo_depth();
    let ops = d.apply(skin("a", HW), &r).unwrap();
    assert_eq!(ops, [SyncOp::ViewChanged], "nothing for the engine");
    assert_eq!(skin_of(&d, "a"), HW);
    assert_eq!(d.undo_depth(), depth + 1);
    assert_eq!(d.undo_label(), Some("Set Skin"));
    assert_eq!(d.undo().unwrap(), [SyncOp::ViewChanged]);
    assert_eq!(skin_of(&d, "a"), "");
    assert_eq!(d.redo().unwrap(), [SyncOp::ViewChanged]);
    assert_eq!(skin_of(&d, "a"), HW);
}

#[test]
fn setting_the_skin_a_device_has_records_nothing() {
    let (mut d, r) = synths(&["a"]);
    d.apply(skin("a", HW), &r).unwrap();
    d.undo().unwrap();
    let depth = d.undo_depth();
    assert!(d.apply(skin("a", ""), &r).unwrap().is_empty());
    assert_eq!(d.undo_depth(), depth);
    assert!(d.can_redo(), "the redo history stays");
}

#[test]
fn an_unknown_skin_id_is_kept_and_a_bad_text_is_refused() {
    let (mut d, r) = synths(&["a"]);
    d.apply(skin("a", "from-the-future"), &r).unwrap();
    assert_eq!(skin_of(&d, "a"), "from-the-future");
    let long = "x".repeat(33);
    for bad in [" hardware", "a\nb", long.as_str()] {
        let e = d.apply(skin("a", bad), &r).unwrap_err();
        assert!(matches!(e, ModelError::BadScope(_)), "{bad:?}: {e}");
    }
    assert_eq!(skin_of(&d, "a"), "from-the-future");
    assert!(d.apply(skin("nope", HW), &r).is_err());
}

#[test]
fn a_batch_sets_several_skins_in_one_step() {
    let (mut d, r) = synths(&["a", "b"]);
    let depth = d.undo_depth();
    d.apply(Command::Batch(vec![skin("a", HW), skin("b", HW)]), &r)
        .unwrap();
    assert_eq!((skin_of(&d, "a"), skin_of(&d, "b")), (HW, HW));
    assert_eq!(d.undo_depth(), depth + 1);
    d.undo().unwrap();
    assert_eq!((skin_of(&d, "a"), skin_of(&d, "b")), ("", ""));
}

// ---- the saved field --------------------------------------------------------------------------

fn root(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn a_skin_round_trips_and_asks_for_a_reader_of_53() {
    let (mut d, r) = synths(&["a", "b"]);
    d.apply(skin("a", HW), &r).unwrap();
    d.apply(skin("b", "from-the-future"), &r).unwrap();
    let text = save_project(d.doc());
    let v = root(&text);
    assert_eq!(PROJECT_VERSION, 53);
    assert_eq!(v["compat"], 53, "an older version would drop the skins");
    assert_eq!(v["devices"][0]["skin"], HW);
    let loaded = load_project(&text, &r).unwrap();
    assert_eq!(&loaded, d.doc());
    assert_eq!(save_project(&loaded), text);
}

#[test]
fn a_song_without_a_skin_says_nothing_of_it() {
    let (d, r) = synths(&["a"]);
    let text = save_project(d.doc());
    assert!(!text.contains("skin"));
    assert!(root(&text)["compat"].as_u64().unwrap() < 52);
    // A version 52 file is the same but for the version line.
    let old = text.replacen("\"version\": 53", "\"version\": 52", 1);
    let loaded = load_project(&old, &r).unwrap();
    assert_eq!(save_project(&loaded), text);
}

#[test]
fn an_older_version_has_no_skin_field_and_a_bad_skin_is_refused() {
    let (mut d, r) = synths(&["a"]);
    d.apply(skin("a", HW), &r).unwrap();
    let text = save_project(d.doc());
    let old = text
        .replacen("\"version\": 53", "\"version\": 52", 1)
        .replacen("\"compat\": 53", "\"compat\": 52", 1);
    assert!(load_project(&old, &r).is_err());
    for bad in ["", " x", &"x".repeat(33)] {
        let edited = text.replacen("\"skin\": \"hardware\"", &format!("\"skin\": \"{bad}\""), 1);
        let e = load_project(&edited, &r).unwrap_err();
        assert!(e.to_string().contains("skin"), "{bad:?}: {e}");
    }
}

// ---- what keeps a skin and what leaves it alone ------------------------------------------------

fn skinned(keys: &[&str]) -> (Document, atomik_device_sdk::Registry) {
    let (mut d, r) = synths(keys);
    for k in keys {
        d.apply(skin(k, HW), &r).unwrap();
    }
    (d, r)
}

fn wf(c: WorkflowCommand) -> Command {
    Command::Workflow(c)
}

fn combine(keys: &[&str]) -> Command {
    Command::Container(ContainerCommand::Combine {
        keys: keys.iter().map(|k| key(k)).collect(),
        name: String::new(),
    })
}

fn skins(d: &Document) -> Vec<String> {
    fn walk(devices: &[atomik_model::RackDevice], out: &mut Vec<String>) {
        for x in devices {
            if x.type_id == SYNTH {
                out.push(x.skin.clone());
            }
            if let Some(i) = x.inner.as_deref() {
                walk(&i.devices, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(&d.doc().devices, &mut out);
    out
}

#[test]
fn duplicating_and_pasting_into_another_song_keep_the_skin() {
    let (mut d, r) = skinned(&["a"]);
    d.apply(
        wf(WorkflowCommand::DuplicateDevices {
            keys: vec![key("a")],
            route: false,
        }),
        &r,
    )
    .unwrap();
    assert_eq!(skins(&d), [HW, HW]);
    // The clipboard text another running song reads.
    let copied = DeviceSnapshot::capture(d.doc(), &[key("a")], false).unwrap();
    let snapshot = devices_from_text(&devices_to_text(&copied, 48_000, 120.0), &r).unwrap();
    let mut other = Document::new(empty_doc());
    other
        .apply(
            wf(WorkflowCommand::PasteDevices {
                snapshot,
                container: None,
                at: 0,
                route: false,
            }),
            &r,
        )
        .unwrap();
    assert_eq!(skins(&other), [HW]);
}

#[test]
fn containers_and_combine_keep_the_skin_and_a_device_inside_can_be_skinned() {
    let (mut d, r) = skinned(&["a", "b"]);
    d.apply(combine(&["a", "b"]), &r).unwrap();
    assert_eq!(skins(&d), [HW, HW]);
    d.apply(skin("container/a", ""), &r).unwrap();
    assert_eq!(skins(&d), ["", HW]);
    d.undo().unwrap();
    let text = save_project(d.doc());
    assert_eq!(
        root(&text)["compat"],
        53,
        "a skin inside a container counts"
    );
    assert_eq!(&load_project(&text, &r).unwrap(), d.doc());
    d.apply(
        Command::Container(ContainerCommand::Uncombine {
            container: key("container"),
        }),
        &r,
    )
    .unwrap();
    assert_eq!(skins(&d), [HW, HW]);
}

#[test]
fn applying_a_patch_and_reset_device_keep_the_skin() {
    let (mut d, r) = synths(&["source", "a"]);
    let param = Command::SetParam {
        key: key("source"),
        param: "master.level".into(),
        value: -20.0,
        merge: None,
    };
    d.apply(param, &r).unwrap();
    d.apply(skin("a", HW), &r).unwrap();
    // The patch of a skinned device would not change the target's skin either.
    d.apply(skin("source", "from-the-future"), &r).unwrap();
    let patch = DeviceSnapshot::capture(d.doc(), &[key("source")], false).unwrap();
    d.apply(
        wf(WorkflowCommand::ApplyPatch {
            device: key("a"),
            snapshot: patch,
        }),
        &r,
    )
    .unwrap();
    assert_eq!(skin_of(&d, "a"), HW);
    d.apply(wf(WorkflowCommand::ResetDevice { device: key("a") }), &r)
        .unwrap();
    assert_eq!(skin_of(&d, "a"), HW);
    assert!(d.doc().devices[1].params.is_empty());
}

#[test]
fn a_container_patch_leaves_the_skins_inside_alone() {
    let (mut d, r) = synths(&["a", "b"]);
    d.apply(combine(&["a", "b"]), &r).unwrap();
    let mut patch = DeviceSnapshot::capture(d.doc(), &[key("container")], false).unwrap();
    d.apply(skin("container/a", HW), &r).unwrap();
    // A patch that differs only in skins changes nothing.
    let apply = |patch: &DeviceSnapshot| {
        wf(WorkflowCommand::ApplyPatch {
            device: key("container"),
            snapshot: patch.clone(),
        })
    };
    assert!(d.apply(apply(&patch), &r).is_err());
    let inner = patch.devices[0].inner.as_mut().unwrap();
    inner.devices[1].params.insert("master.level".into(), -20.0);
    d.apply(apply(&patch), &r).unwrap();
    assert_eq!(skins(&d), [HW, ""]);
}

#[test]
fn a_saved_patch_or_library_item_stores_no_skin() {
    let (mut d, r) = skinned(&["a", "b"]);
    d.apply(combine(&["a", "b"]), &r).unwrap();
    let snapshot = DeviceSnapshot::capture(d.doc(), &[key("container")], false).unwrap();
    let text = save_device_item(&snapshot, d.doc());
    assert!(!text.contains("\"skin\""));
    let loaded = load_device_item(&text, &r).unwrap();
    let inner = loaded.devices[0].inner.as_deref().unwrap();
    assert!(inner.devices.iter().all(|x| x.skin.is_empty()));
}
