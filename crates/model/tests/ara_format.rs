//! Project format 47: the `"ara"` object and a clip's `"ara"`. Canonical save, load, save is
//! byte-identical; each malformed shape is refused with its JSON path; a project without ARA
//! differs from its version 46 file in the version line alone; a project with ARA carries no
//! `"compat"`, so an older reader refuses it.

mod common;

use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_model::{
    AraBlob, AraCommand, AraRender, AraSessionInfo, ClipContent, Command, Document, ModelError,
    PROJECT_VERSION, load_project, save_project,
};
use common::audio::*;
use common::song::*;
use serde_json::{Value, json};

fn plugin(n: u8) -> PluginRef {
    PluginRef {
        format: PluginFormat::Vst3,
        id: format!("{n:02x}").repeat(16),
    }
}

/// A project with two ARA plugins, an archive, a view state, a render and a shared edit.
fn project() -> String {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    d.apply(register(3, 200_000), &reg).unwrap();
    for (start, n) in [(0, 1), (BAR, 1), (2 * BAR, 2)] {
        d.apply(add_audio_clip("audio-track", start, BAR, n), &reg)
            .unwrap();
    }
    let ids: Vec<_> = d.doc().song.tracks[0].lanes[0]
        .clips
        .iter()
        .map(|c| c.id)
        .collect();
    let info = |name: &str| AraSessionInfo {
        name: name.into(),
        vendor: "Nobody".into(),
        version: "2.1".into(),
        url: "https://example.org".into(),
        archive_id: "doc.archive".into(),
    };
    d.apply(
        Command::Ara(AraCommand::Attach {
            clips: vec![ids[0], ids[1]],
            plugin: plugin(1),
            info: info("First"),
        }),
        &reg,
    )
    .unwrap();
    d.apply(
        Command::Ara(AraCommand::Attach {
            clips: vec![ids[2]],
            plugin: plugin(2),
            info: info("Second"),
        }),
        &reg,
    )
    .unwrap();
    let first = *d.doc().ara.edits.keys().next().unwrap();
    d.apply(
        Command::Ara(AraCommand::SyncRender {
            edit: first,
            render: Some(AraRender {
                asset: hash(3),
                start: 100,
                frames: 150_000,
                generation: 0,
            }),
        }),
        &reg,
    )
    .unwrap();
    d.apply(
        Command::Ara(AraCommand::SyncArchive {
            plugin: plugin(1),
            archive: Some(AraBlob {
                hash: hash(9),
                bytes: 4096,
            }),
            view_state: Some(std::sync::Arc::new(atomik_device_sdk::PluginStateBlob(
                vec![1, 2, 3, 4, 5],
            ))),
        }),
        &reg,
    )
    .unwrap();
    save_project(d.doc())
}

fn edited(text: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).unwrap();
    edit(&mut v);
    v.to_string()
}

fn rejects(text: &str, path: &str, needle: &str) {
    let e = load_project(text, &audio_registry()).expect_err("must be refused");
    let ModelError::Load { path: at, message } = &e else {
        panic!("expected a load error, got {e:?}")
    };
    let msg = format!("{at}: {message}");
    assert!(
        msg.starts_with(&format!("{path}: ")),
        "{msg} (wanted {path})"
    );
    assert!(msg.contains(needle), "{msg} lacks {needle:?}");
}

#[test]
fn a_project_with_ara_saves_canonically() {
    let text = project();
    let doc = load_project(&text, &audio_registry()).unwrap();
    assert_eq!(
        save_project(&doc),
        text,
        "save, load, save is byte-identical"
    );
    assert_eq!(doc.ara.sessions.len(), 2);
    assert_eq!(doc.ara.edits.len(), 2);
    assert_eq!(doc.ara.sessions[0].archive.as_ref().unwrap().bytes, 4096);
    assert_eq!(
        doc.ara.sessions[0].view_state.as_ref().unwrap().0,
        [1, 2, 3, 4, 5]
    );
    assert!(doc.validate().is_ok());
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["version"], PROJECT_VERSION);
    assert!(v.get("compat").is_none() && v.get("ignorable").is_none());
    assert_eq!(
        v["song"]["tracks"][0]["lanes"][0]["clips"][0]["audio"]["ara"],
        0
    );
}

#[test]
fn a_project_without_ara_writes_no_ara_and_keeps_compat_44() {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    d.apply(add_audio_clip("audio-track", 0, BAR, 1), &reg)
        .unwrap();
    let text = save_project(d.doc());
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v.get("ara").is_none());
    assert_eq!(v["compat"], 44);
    assert!(!text.contains("\"ara\""));
    // The counter of an edit that came and went is not saved.
    let ids: Vec<_> = d.doc().song.tracks[0].lanes[0]
        .clips
        .iter()
        .map(|c| c.id)
        .collect();
    d.apply(
        Command::Ara(AraCommand::Attach {
            clips: ids,
            plugin: plugin(1),
            info: AraSessionInfo::default(),
        }),
        &reg,
    )
    .unwrap();
    d.undo().unwrap();
    assert_eq!(save_project(d.doc()), text);
}

#[test]
fn malformed_ara_shapes_are_refused_with_their_path() {
    let text = project();
    let with = |f: fn(&mut Value)| edited(&text, f);
    rejects(
        &with(|v| v["ara"]["extra"] = json!(1)),
        "ara.extra",
        "unknown field",
    );
    rejects(
        &with(|v| {
            v["ara"].as_object_mut().unwrap().remove("edits");
        }),
        "ara.edits",
        "missing field",
    );
    rejects(
        &with(|v| v["ara"]["next_edit"] = json!("x")),
        "ara.next_edit",
        "unsigned integer",
    );
    rejects(
        &with(|v| v["ara"]["edits"][0]["id"] = json!(7)),
        "ara.edits[0].id",
        "not below next_edit",
    );
    rejects(
        &with(|v| v["ara"]["edits"][1]["id"] = json!(0)),
        "ara.edits[1].id",
        "sorted by id",
    );
    rejects(
        &with(|v| v["ara"]["edits"][0]["plugin"] = json!(5)),
        "ara.edits[0].plugin",
        "names session 5",
    );
    rejects(
        &with(|v| v["ara"]["edits"][0]["asset"] = json!(hash(77))),
        "ara.edits[0].asset",
        "not in the assets pool",
    );
    rejects(
        &with(|v| v["ara"]["edits"][0]["render"]["asset"] = json!(hash(77))),
        "ara.edits[0].render.asset",
        "not in the assets pool",
    );
    rejects(
        &with(|v| v["ara"]["edits"][0]["render"]["frames"] = json!(300_000)),
        "ara.edits[0].render.frames",
        "longer than its asset",
    );
    rejects(
        &with(|v| v["ara"]["edits"][0]["render"]["start"] = json!(400_000)),
        "ara.edits[0].render.frames",
        "ends beyond its source",
    );
    rejects(
        &with(|v| v["ara"]["sessions"][0]["plugin"]["format"] = json!("au")),
        "ara.sessions[0].plugin.format",
        "vst3",
    );
    rejects(
        &with(|v| v["ara"]["sessions"][1]["plugin"] = json!({"format": "vst3", "id": "00"})),
        "ara.sessions[1].plugin",
        "sorted by plugin",
    );
    rejects(
        &with(|v| v["ara"]["sessions"][0]["archive"]["hash"] = json!("zz")),
        "ara.sessions[0].archive.hash",
        "not a valid archive id",
    );
    rejects(
        &with(|v| v["ara"]["sessions"][0]["archive"]["bytes"] = json!(0)),
        "ara.sessions[0].archive.bytes",
        "at least one byte",
    );
    rejects(
        &with(|v| v["ara"]["sessions"][0]["archive"]["bytes"] = json!(300_000_000u64)),
        "ara.sessions[0].archive.bytes",
        "outside",
    );
    rejects(
        &with(|v| v["ara"]["sessions"][0]["view_state"] = json!("not base64!")),
        "ara.sessions[0].view_state",
        "base64",
    );
    rejects(
        &with(|v| v["ara"]["sessions"][0]["name"] = json!("a\nb")),
        "ara.sessions[0].name",
        "control character",
    );
    rejects(
        &with(|v| {
            v["ara"]["edits"][1]["source"] = v["ara"]["edits"][0]["source"].clone();
            v["ara"]["edits"][1]["plugin"] = json!(0);
        }),
        "ara.edits[1].source",
        "another asset",
    );
}

#[test]
fn a_clip_must_name_an_edit_of_its_asset() {
    let text = project();
    let clip = |v: &mut Value| v["song"]["tracks"][0]["lanes"][0]["clips"][0]["audio"].clone();
    let _ = clip;
    let path = "song.tracks[0].lanes[0].clips[0].audio.ara";
    rejects(
        &edited(&text, |v| {
            v["song"]["tracks"][0]["lanes"][0]["clips"][0]["audio"]["ara"] = json!(9)
        }),
        path,
        "which the project does not have",
    );
    rejects(
        &edited(&text, |v| {
            v["song"]["tracks"][0]["lanes"][0]["clips"][2]["audio"]["ara"] = json!(0)
        }),
        "song.tracks[0].lanes[0].clips[2].audio.ara",
        "another asset",
    );
    rejects(
        &edited(&text, |v| {
            v["song"]["tracks"][0]["lanes"][0]["clips"][0]["audio"]["pitch_edits"] =
                json!([[100, 200, 50, 0, true]]);
        }),
        path,
        "takes no pitch edits",
    );
}

#[test]
fn a_file_older_than_47_has_no_ara_fields() {
    let text = project();
    let old = edited(&text, |v| v["version"] = json!(46));
    let e = load_project(&old, &audio_registry()).unwrap_err();
    assert!(e.to_string().contains("ara"), "{e}");
}

#[test]
fn an_older_reader_would_refuse_a_project_with_ara() {
    // Without "compat" a newer file is refused by a reader that does not know its version: what
    // a version 46 reader sees of this file.
    let v: Value = serde_json::from_str(&project()).unwrap();
    assert!(v.get("compat").is_none());
    let ahead = edited(&project(), |v| v["version"] = json!(PROJECT_VERSION + 1));
    let e = load_project(&ahead, &audio_registry()).unwrap_err();
    assert!(e.to_string().contains("unsupported version"), "{e}");
}

#[test]
fn the_clips_that_share_an_edit_survive_the_round_trip() {
    let doc = load_project(&project(), &audio_registry()).unwrap();
    let ids: Vec<_> = doc.song.tracks[0].lanes[0]
        .clips
        .iter()
        .map(|c| match &c.content {
            ClipContent::Audio(a) => a.ara,
            _ => None,
        })
        .collect();
    assert_eq!(ids[0], ids[1]);
    assert_ne!(ids[0], ids[2]);
    let _ = Document::new(doc);
}
