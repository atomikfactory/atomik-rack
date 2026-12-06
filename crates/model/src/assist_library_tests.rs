//! `load_library_item` in the compiler: patches onto a device or as a new device, clip items on a
//! lane, and what is refused. The library is a fake that holds parsed items.

use super::*;
use crate::DeviceSnapshot;
use crate::assist_compile::{LibraryContent, LibraryItems};

/// A library of the tests: items by id.
struct Lib(BTreeMap<String, LibraryContent>);

impl LibraryItems for Lib {
    fn content(&self, id: &str) -> Result<LibraryContent, String> {
        self.0
            .get(id)
            .cloned()
            .ok_or_else(|| format!("`{id}` is not a library item of this conversation"))
    }
}

fn patch_of(type_id: &str, name: &str, params: &[(&str, f64)]) -> LibraryContent {
    let mut snapshot = DeviceSnapshot::defaults(&default_registry(), type_id).unwrap();
    for (k, v) in params {
        snapshot.devices[0].params.insert((*k).to_owned(), *v as _);
    }
    LibraryContent::Patch {
        name: name.to_owned(),
        snapshot: Box::new(snapshot),
    }
}

fn clip_of(name: &str, bars: i64, notes: &[(i64, u8)]) -> LibraryContent {
    LibraryContent::Clip {
        name: name.to_owned(),
        clip: Box::new(Cx::note_clip(
            0,
            bars * BAR,
            notes
                .iter()
                .map(|&(t, k)| Note::new(t, PPQ, k, 0.8))
                .collect(),
            None,
        )),
    }
}

fn library() -> Lib {
    let mut items = BTreeMap::new();
    items.insert(
        "lib1".to_owned(),
        patch_of(SYNTH, "Warm Pad", &[("filter.cutoff", 900.0)]),
    );
    items.insert(
        "lib2".to_owned(),
        patch_of("atomik.stereo-delay", "Slap", &[]),
    );
    items.insert(
        "lib3".to_owned(),
        clip_of("Kick 01", 1, &[(0, 36), (2 * PPQ, 36)]),
    );
    let mut two = DeviceSnapshot::defaults(&default_registry(), SYNTH).unwrap();
    two.devices.push(two.devices[0].clone());
    items.insert(
        "lib4".to_owned(),
        LibraryContent::Patch {
            name: "Pair".to_owned(),
            snapshot: Box::new(two),
        },
    );
    Lib(items)
}

fn lib_run(ops: Value) -> Result<Out, CompileError> {
    let (d, a) = fixture();
    run_full(&d, &a, &NoDrafts, &library(), ops)
}

fn lib_ok(ops: Value) -> Out {
    lib_run(ops).unwrap_or_else(|e| panic!("{e}"))
}

fn lib_fails(ops: Value) -> String {
    match lib_run(ops) {
        Ok(_) => panic!("expected a refusal"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_patch_without_a_device_makes_a_new_instrument_with_the_sound() {
    let (d, c, refs) = lib_ok(json!([
        {"op": "load_library_item", "item": "lib1", "name": "Pad", "ref": "$P"}
    ]));
    assert_eq!(d.doc().song.tracks.len(), 3);
    let RefTarget::Device(k) = &refs["$P"] else {
        panic!()
    };
    let dev = d.doc().device(k).unwrap();
    assert_eq!(dev.name, "Pad");
    assert_eq!(dev.patch_name, "Warm Pad");
    assert!(
        (f64::from(dev.params["filter.cutoff"]) - 900.0).abs() < 1.0,
        "{:?}",
        dev.params
    );
    assert!(!c.destructive, "a new device's sound replaces nothing");
    assert!(c.touches.devices.contains(k));
    assert!(c.touches.tracks.contains(k));
    // The assistant never arms the track it makes.
    assert!(!d.doc().song.track(k).unwrap().armed);
}

#[test]
fn a_patch_with_a_device_replaces_its_sound_in_place_and_is_destructive() {
    let (d, c, _) = lib_ok(json!([
        {"op": "load_library_item", "item": "lib1", "device": "t2"}
    ]));
    assert_eq!(d.doc().song.tracks.len(), 2, "no new track");
    let key = d.doc().song.tracks[1].device.clone();
    assert!((f64::from(d.doc().device(&key).unwrap().params["filter.cutoff"]) - 900.0).abs() < 1.0);
    assert!(c.destructive);
    // On a device the same proposal made, it is not.
    let (_, c, _) = lib_ok(json!([
        {"op": "create_instrument", "type_id": SYNTH, "ref": "$I"},
        {"op": "load_library_item", "item": "lib1", "device": "$I"}
    ]));
    assert!(!c.destructive);
}

#[test]
fn an_effect_patch_goes_where_add_device_would_put_it() {
    let (d, _, refs) = lib_ok(json!([
        {"op": "load_library_item", "item": "lib2", "track": "t1", "ref": "$E"},
        {"op": "load_library_item", "item": "lib2", "master": true}
    ]));
    let reg = default_registry();
    let RefTarget::Device(e) = &refs["$E"] else {
        panic!()
    };
    let t1 = d.doc().song.tracks[0].device.clone();
    let channel = d.doc().console.channel_of(&t1).unwrap().channel.clone();
    assert_eq!(
        console_insert::insert_chain(d.doc(), &reg, &channel),
        vec![e.clone()]
    );
    assert_eq!(d.doc().device(e).unwrap().patch_name, "Slap");
    let master = d.doc().console.master.clone().unwrap();
    assert_eq!(
        console_insert::insert_chain(d.doc(), &reg, &master).len(),
        1
    );
    assert!(
        lib_fails(json!([{"op": "load_library_item", "item": "lib2"}]))
            .contains("exactly one place")
    );
}

#[test]
fn a_patch_is_refused_with_a_sentence_for_what_does_not_fit() {
    let f = |extra: Value| {
        let mut op = json!({"op": "load_library_item", "item": "lib1"});
        op.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        lib_fails(json!([op]))
    };
    assert!(f(json!({"lane": "t1.l1", "start_bar": 1})).contains("for clips"));
    assert!(f(json!({"track": "t1"})).contains("makes its own track"));
    assert!(f(json!({"device": "t1", "name": "x"})).contains("in place"));
    // The wrong device type: the model's own refusal.
    let e = lib_fails(json!([{"op": "load_library_item", "item": "lib2", "device": "t1"}]));
    assert!(e.contains("not for"), "{e}");
    let e = lib_fails(json!([{"op": "load_library_item", "item": "lib4"}]));
    assert!(e.contains("several devices"), "{e}");
    let e = lib_fails(json!([{"op": "load_library_item", "item": "lib9"}]));
    assert!(e.contains("library item"), "{e}");
    // With no library at all every id is unknown.
    let e = fails(json!([{"op": "load_library_item", "item": "lib1"}]));
    assert!(e.contains("no library"), "{e}");
}

#[test]
fn a_clip_item_lands_on_a_note_lane_at_a_bar_as_the_browser_pastes_it() {
    let (d, c, refs) = lib_ok(json!([
        {"op": "add_note_lane", "track": "t2", "name": "kicks", "ref": "$L"},
        {"op": "load_library_item", "item": "lib3", "lane": "$L", "start_bar": 3, "ref": "$K"}
    ]));
    let RefTarget::Clip(id) = &refs["$K"] else {
        panic!()
    };
    let (track, clip) = d.doc().song.clip_or_take(*id).unwrap();
    assert_eq!(track.device, d.doc().song.tracks[1].device);
    assert_eq!(clip.start, 2 * BAR);
    assert_eq!(clip.length, BAR);
    assert_eq!(clip.name.as_deref(), Some("Kick 01"));
    assert_eq!(notes_of(&d, *id).len(), 2);
    assert_eq!(c.notes, 2);
    assert!(!c.destructive);
    assert!(c.touches.clips.contains(id));
    let (d, _, refs) = lib_ok(json!([
        {"op": "load_library_item", "item": "lib3", "lane": "t1.l1", "start_bar": 1, "name": "Hit", "ref": "$K"}
    ]));
    let RefTarget::Clip(id) = &refs["$K"] else {
        panic!()
    };
    assert_eq!(
        d.doc().song.clip_or_take(*id).unwrap().1.name.as_deref(),
        Some("Hit")
    );
}

#[test]
fn a_clip_item_is_refused_without_a_place_or_with_a_patch_place() {
    let f = |extra: Value| {
        let mut op = json!({"op": "load_library_item", "item": "lib3"});
        op.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        lib_fails(json!([op]))
    };
    assert!(f(json!({})).contains("needs `lane`"));
    assert!(f(json!({"lane": "t1.l1"})).contains("needs `lane`"));
    assert!(f(json!({"device": "t1", "lane": "t1.l1", "start_bar": 1})).contains("for patches"));
    assert!(f(json!({"lane": "t1.l1", "start_bar": 0})).contains("bar 0"));
    assert!(f(json!({"lane": "t1.l9", "start_bar": 1})).contains("lane"));
}
