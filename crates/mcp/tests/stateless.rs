//! The stateless tools against the example patches and projects, and the path policy.

use atomik_mcp::{Args, Paths, Server, ToolOutput};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap()
}

fn server() -> Server {
    Server::new(Paths::new(repo(), &[]))
}

fn call(s: &mut Server, name: &str, args: Value) -> ToolOutput {
    s.call_tool(name, &Args::new(Some(&args)))
}

/// A path under `target/tmp` (inside the allowed root), made fresh.
fn tmp(name: &str) -> String {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mcp-stateless");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    path.to_string_lossy().into_owned()
}

#[test]
fn list_devices_lists_and_describes() {
    let mut s = server();
    let all = call(&mut s, "list_devices", json!({}));
    assert!(!all.is_error);
    let v = all.parsed();
    assert!(v["count"].as_u64().unwrap() > 10);
    let one = call(
        &mut s,
        "list_devices",
        json!({"type_id": "atomik.poly-synth"}),
    )
    .parsed();
    assert_eq!(one["kind"], "instrument");
    let cutoff = one["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == "filter.cutoff")
        .expect("a cutoff parameter");
    assert!(cutoff["min"].as_f64().unwrap() < cutoff["max"].as_f64().unwrap());
    assert!(
        one["sockets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["direction"] == "output")
    );
    let fx = call(&mut s, "list_devices", json!({"kind": "effect"})).parsed();
    assert!(
        fx["devices"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["kind"] == "effect")
    );
    let q = call(&mut s, "list_devices", json!({"query": "POLY"})).parsed();
    assert!(q["count"].as_u64().unwrap() >= 1);
    let unknown = call(&mut s, "list_devices", json!({"type_id": "nope"}));
    assert!(unknown.is_error);
}

#[test]
fn project_inspect_lists_the_controller_lanes_of_a_note_lane() {
    let mut s = server();
    // The demo project with a pitch bend and a mod wheel lane added to its first note clip.
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    let clip = &mut v["song"]["tracks"][0]["lanes"][0]["clips"][0];
    clip["controllers"] = json!([
        {"kind": "pitch_bend", "points": [[0, 0.0, "linear"], [100, 0.5, "step"]]},
        {"kind": "cc", "number": 1, "points": [[50, 1.0, "step"]]},
    ]);
    let path = tmp("controllers.atomik");
    std::fs::write(&path, v.to_string()).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let lane = &r.parsed()["song"]["tracks"][0]["lanes"][0];
    assert_eq!(
        lane["controllers"],
        json!([
            {"kind": "pitch_bend", "points": 2},
            {"kind": "cc", "number": 1, "points": 1},
        ])
    );
    // A project without controller data has no such field, and a bad lane names its path.
    let plain = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik"}),
    )
    .parsed();
    assert!(
        plain["song"]["tracks"][0]["lanes"][0]
            .get("controllers")
            .is_none()
    );
    v["song"]["tracks"][0]["lanes"][0]["clips"][0]["controllers"][1]["number"] = json!(200);
    let bad = tmp("controllers-bad.atomik");
    std::fs::write(&bad, v.to_string()).unwrap();
    let e = call(&mut s, "project_inspect", json!({"path": bad}));
    assert!(e.is_error);
    assert!(
        e.first_text().contains("controllers[1].number"),
        "{}",
        e.first_text()
    );
}

#[test]
fn project_inspect_lists_the_parameter_lanes_of_a_note_lane() {
    let mut s = server();
    // The demo project with a bent cutoff lane in its first note clip.
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    let device = v["song"]["tracks"][0]["device"].clone();
    let clip = &mut v["song"]["tracks"][0]["lanes"][0]["clips"][0];
    clip["param_lanes"] = json!([
        {"device": device, "param": "filter.cutoff",
         "points": [[0, 300.0, "bend", 24], [100, 2000.0, "step"]]},
    ]);
    let path = tmp("param-lanes.atomik");
    std::fs::write(&path, v.to_string()).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let lane = &r.parsed()["song"]["tracks"][0]["lanes"][0];
    assert_eq!(
        lane["param_lanes"],
        json!([{"device": device, "param": "filter.cutoff", "points": 2, "bent": 1}])
    );
    // A project without lanes has no such field, and a bad bend names its path.
    let plain = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik"}),
    )
    .parsed();
    assert!(
        plain["song"]["tracks"][0]["lanes"][0]
            .get("param_lanes")
            .is_none()
    );
    v["song"]["tracks"][0]["lanes"][0]["clips"][0]["param_lanes"][0]["points"][0][3] = json!(900);
    let bad = tmp("param-lanes-bad.atomik");
    std::fs::write(&bad, v.to_string()).unwrap();
    let e = call(&mut s, "project_inspect", json!({"path": bad}));
    assert!(e.is_error);
    assert!(
        e.first_text().contains("param_lanes[0].points[0][3]"),
        "{}",
        e.first_text()
    );
}

#[test]
fn project_inspect_lists_the_take_groups_of_a_lane_with_their_comp() {
    use atomik_model::{Clip, ClipContent, ClipId, Command, Document, Note, SongCommand};
    let mut s = server();
    let reg = atomik_render::default_registry();
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut d = Document::new(atomik_model::load_project(&text, &reg).unwrap());
    let device = d.doc().song.tracks[0].device.clone();
    let ppq = atomik_core::PPQ;
    let take = |start: i64, length: i64, key: u8| Clip {
        id: ClipId(0),
        start,
        length,
        offset: 0,
        loop_length: None,
        muted: false,
        grid: None,
        scale: None,
        param_lanes: Vec::new(),
        midi: Default::default(),
        groove: None,
        follow_song_key: true,
        pattern_offset: 0,
        controllers: Vec::new(),
        name: None,
        color: None,
        content: ClipContent::Notes(vec![Note::new(0, ppq, key, 0.8)].into()),
    };
    d.apply(
        Command::Song(SongCommand::NewTakeGroup {
            device,
            lane: 0,
            takes: vec![
                take(0, 8 * ppq, 60),
                take(0, 8 * ppq, 62),
                take(0, 4 * ppq, 64),
            ],
        }),
        &reg,
    )
    .unwrap();
    d.apply(
        Command::Song(SongCommand::SetCompSegment {
            group: 1,
            take: 0,
            start: 2 * ppq,
            end: 3 * ppq,
        }),
        &reg,
    )
    .unwrap();
    let path = tmp("takes.atomik");
    std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let lane = &r.parsed()["song"]["tracks"][0]["lanes"][0];
    let groups = lane["take_groups"].as_array().expect("take_groups");
    assert_eq!(groups.len(), 1);
    let g = &groups[0];
    assert_eq!((g["id"].as_u64(), g["takes"].as_u64()), (Some(1), Some(3)));
    assert_eq!(
        (g["start"].as_i64(), g["end"].as_i64()),
        (Some(0), Some(8 * ppq))
    );
    assert_eq!(g["picked"], Value::Null, "the comp is not one whole take");
    assert_eq!(
        g["comp"],
        json!([
            {"take": 2, "start": 0, "end": 2 * ppq},
            {"take": 0, "start": 2 * ppq, "end": 3 * ppq},
            {"take": 2, "start": 3 * ppq, "end": 4 * ppq},
            {"take": 1, "start": 4 * ppq, "end": 8 * ppq},
        ])
    );
    assert_eq!(
        g["clips"].as_array().unwrap().len(),
        4,
        "the compiled lane clips"
    );
    // The plain demo has no such field.
    let plain = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik"}),
    )
    .parsed();
    assert!(
        plain["song"]["tracks"][0]["lanes"][0]
            .get("take_groups")
            .is_none()
    );
}

#[test]
fn project_inspect_reports_where_a_track_with_a_player_stack_enters() {
    use atomik_model::{
        Command, CreateOptions, CreateTarget, Document, WorkflowCommand, load_project,
    };
    let mut s = server();
    let reg = atomik_render::default_registry();
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut d = Document::new(load_project(&text, &reg).unwrap());
    let device = d.doc().song.tracks[0].device.clone();
    d.apply(
        Command::Workflow(WorkflowCommand::CreatePlayer {
            type_id: "atomik.arpeggiator".into(),
            target: CreateTarget::Selected(device.clone()),
            options: CreateOptions::default(),
        }),
        &reg,
    )
    .unwrap();
    let player = d.doc().song.tracks[0].notes_to.clone().expect("an entry");
    let path = tmp("stack.atomik");
    std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let tracks = r.parsed()["song"]["tracks"].clone();
    assert_eq!(tracks[0]["notes_to"], json!(player.as_str()));
    assert_eq!(tracks[0]["device"], json!(device.as_str()));
    assert!(
        tracks[1].get("notes_to").is_none(),
        "only a stacked track has it"
    );
}

#[test]
fn project_inspect_reports_the_recording_input_of_an_audio_track_when_it_is_set() {
    use atomik_model::{Command, Document, SongCommand, empty_doc};
    let mut s = server();
    let reg = atomik_render::default_registry();
    let mut d = Document::new(empty_doc());
    for name in ["Plain", "Hot"] {
        d.apply(
            Command::Song(SongCommand::AddAudioTrack {
                name: Some(name.into()),
            }),
            &reg,
        )
        .unwrap();
    }
    let hot = d.doc().song.tracks[1].device.clone();
    for (param, value) in [("rec_gain", 6.5), ("rec_clip_safe", 1.0)] {
        d.apply(
            Command::SetParam {
                key: hot.clone(),
                param: param.into(),
                value,
                merge: None,
            },
            &reg,
        )
        .unwrap();
    }
    let path = tmp("rec-input.atomik");
    std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let tracks = r.parsed()["song"]["tracks"].clone();
    assert!(
        tracks[0].get("rec_input").is_none(),
        "defaults are not listed"
    );
    assert_eq!(
        tracks[1]["rec_input"],
        json!({"gain_db": 6.5, "clip_safe": true})
    );
}

#[test]
fn project_inspect_counts_the_drum_patterns_of_a_drum_generator() {
    use atomik_model::{Command, Document, empty_doc};
    let mut s = server();
    let reg = atomik_render::default_registry();
    let mut d = Document::new(empty_doc());
    for (index, type_id, key) in [
        (0, "atomik.drum-generator", "gen"),
        (1, "atomik.step-sequencer", "seq"),
    ] {
        d.apply(
            Command::AddDevice {
                index,
                type_id: type_id.into(),
                key: Some(atomik_model::DeviceKey(key.into())),
            },
            &reg,
        )
        .unwrap();
    }
    d.apply(
        Command::AddDrumPattern {
            device: atomik_model::DeviceKey("gen".into()),
        },
        &reg,
    )
    .unwrap();
    let path = tmp("drums.atomik");
    std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let devices = r.parsed()["devices"].clone();
    assert_eq!(devices[0]["type_id"], "atomik.drum-generator");
    assert_eq!(devices[0]["drum_patterns"], 2);
    assert_eq!(devices[0]["step_sequencer"], false);
    assert_eq!(devices[1]["drum_patterns"], 0);
    assert_eq!(devices[1]["step_sequencer"], true);
}

#[test]
fn project_inspect_describes_a_project_and_a_patch() {
    let mut s = server();
    let p = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik"}),
    );
    assert!(!p.is_error, "{}", p.first_text());
    let v = p.parsed();
    assert_eq!(v["kind"], "project");
    assert_eq!(v["song"]["tracks"].as_array().unwrap().len(), 2);
    assert!(
        v["song"]["tracks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["chase"] == true),
        "every track reports its chase flag, on for a project that never set it"
    );
    let lanes: Vec<&serde_json::Value> = v["song"]["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["lanes"].as_array().unwrap())
        .filter(|l| l["kind"].as_str().unwrap().starts_with("automation:"))
        .collect();
    assert!(!lanes.is_empty());
    assert!(
        lanes.iter().all(|l| l["write"] == "touch"),
        "an automation lane reports its write mode (touch unless the project says otherwise)"
    );
    assert!(
        v["song"]["tracks"][0]["lanes"][0].get("write").is_none(),
        "a note lane has no write mode"
    );
    assert!(
        v["devices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["key"] == "bass")
    );
    assert!(
        v["cables"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "bass:out_l -> channel:in_l")
    );
    assert_eq!(v["song"]["ticks_per_beat"], 15360);
    assert!(v["devices"][0].get("params").is_none());
    let with = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik", "include_params": true}),
    )
    .parsed();
    assert!(with["devices"][0]["params"].is_object());

    let patch = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/patches/minimal.json"}),
    );
    assert!(!patch.is_error, "{}", patch.first_text());
    assert_eq!(patch.parsed()["kind"], "patch");

    // A bundle folder resolves to its project file.
    let folder = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/audio-demo"}),
    );
    assert!(!folder.is_error, "{}", folder.first_text());
}

#[test]
fn validate_reports_data_not_failures() {
    let mut s = server();
    let ok = call(
        &mut s,
        "validate",
        json!({"path": "examples/patches/minimal.json"}),
    );
    assert!(!ok.is_error);
    assert_eq!(ok.parsed()["valid"], true);

    let bad = tmp("bad.json");
    std::fs::write(
        &bad,
        r#"{"format":"atomik-patch","version":1,"sample_rate":48000,"tempo_bpm":120,
            "length_beats":1,"output_channels":2,
            "devices":[{"id":"a","type":"atomik.no-such-device"}],"cables":[]}"#,
    )
    .unwrap();
    let r = call(&mut s, "validate", json!({"path": bad}));
    assert!(!r.is_error, "an invalid file is a result");
    let v = r.parsed();
    assert_eq!(v["valid"], false);
    assert!(v["error"].as_str().unwrap().contains("devices[0]"), "{v}");

    let proj = call(
        &mut s,
        "validate",
        json!({"path": "examples/projects/demo.atomik"}),
    );
    assert_eq!(proj.parsed()["valid"], true);
}

#[test]
fn a_bounce_is_deterministic_across_blocks_and_workers() {
    let mut s = server();
    let a = tmp("demo-a.wav");
    let b = tmp("demo-b.wav");
    let ra = call(
        &mut s,
        "bounce",
        json!({"path": "examples/projects/demo.atomik", "output": a, "block": 512}),
    );
    assert!(!ra.is_error, "{}", ra.first_text());
    let rb = call(
        &mut s,
        "bounce",
        json!({"path": "examples/projects/demo.atomik", "output": b, "block": 333, "workers": 2}),
    );
    assert!(!rb.is_error, "{}", rb.first_text());
    let audio = ra.parsed()["audio"].clone();
    assert_eq!(audio["silent"], false);
    assert_eq!(audio["channels"], 2);
    assert_eq!(audio["non_finite_samples"], 0);
    assert!(audio["duration_s"].as_f64().unwrap() > 10.0);
    assert!(audio["window_rms_dbfs"].as_array().unwrap().len() >= 10);
    assert_eq!(audio["spectrum"]["bands"].as_array().unwrap().len(), 8);

    let cmp = call(&mut s, "compare_audio", json!({"a": a, "b": b})).parsed();
    assert_eq!(cmp["bit_identical"], true, "{cmp}");
    assert_eq!(cmp["matches"], true);

    // Analysing the written file agrees with the report of the bounce.
    let an = call(&mut s, "analyze_audio", json!({"path": a})).parsed();
    assert_eq!(an["frames"], audio["frames"]);
    assert_eq!(an["peak_dbfs"], audio["peak_dbfs"]);
}

#[test]
fn a_bounce_can_compare_itself_with_a_reference() {
    let mut s = server();
    let reference = tmp("ref.wav");
    let first = call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/minimal.json", "output": reference}),
    );
    assert!(!first.is_error, "{}", first.first_text());
    let second = call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/minimal.json", "output": tmp("again.wav"),
               "reference": reference, "format": "f32"}),
    );
    let c = second.parsed()["comparison"].clone();
    assert_eq!(c["matches"], true, "{c}");
    assert_eq!(c["bit_identical"], true);
}

#[test]
fn a_changed_patch_is_caught_against_its_reference() {
    let mut s = server();
    let reference = tmp("before.wav");
    call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/minimal.json", "output": reference}),
    );
    // The same patch with the filter nearly closed: darker, so quieter in the loudness windows.
    let text = std::fs::read_to_string(repo().join("examples/patches/minimal.json")).unwrap();
    let edited = tmp("edited.json");
    std::fs::write(
        &edited,
        text.replace("\"filter.cutoff\": 1500", "\"filter.cutoff\": 120"),
    )
    .unwrap();
    let after = tmp("after.wav");
    let r = call(
        &mut s,
        "bounce",
        json!({"path": edited, "output": after, "reference": reference}),
    );
    assert!(!r.is_error, "{}", r.first_text());
    let c = r.parsed()["comparison"].clone();
    assert_eq!(c["bit_identical"], false, "{c}");
    assert_eq!(c["same_shape"], true);
    assert!(c["max_abs_diff"].as_f64().unwrap() > 0.0);
    // A tolerance wide enough accepts it; the default (the goldens' 0.5 dB) does not.
    let loose = call(
        &mut s,
        "compare_audio",
        json!({"a": reference, "b": after, "tolerance_db": 60.0}),
    )
    .parsed();
    assert_eq!(loose["matches"], true, "{loose}");
    let strict = call(&mut s, "compare_audio", json!({"a": reference, "b": after})).parsed();
    assert_eq!(strict["matches"], false, "{strict}");
}

#[test]
fn bounce_refuses_what_it_cannot_do_with_a_clear_message() {
    let mut s = server();
    let plugins = call(
        &mut s,
        "bounce",
        json!({"path": "examples/projects/plugin-demo"}),
    );
    assert!(plugins.is_error);
    assert!(
        plugins.first_text().contains("--allow-plugins"),
        "{}",
        plugins.first_text()
    );
    let patch_with_loop = call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/minimal.json", "loop_count": 2}),
    );
    assert!(patch_with_loop.is_error);
    let bad_block = call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/minimal.json", "block": 0}),
    );
    assert!(bad_block.is_error);
    let bad_format = call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/minimal.json", "format": "mp3"}),
    );
    assert!(bad_format.is_error);
}

#[test]
fn compare_audio_flags_a_different_shape() {
    let mut s = server();
    let a = tmp("short.wav");
    let b = tmp("long.wav");
    call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/minimal.json", "output": a}),
    );
    call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/slice-demo.json", "output": b}),
    );
    let c = call(&mut s, "compare_audio", json!({"a": a, "b": b})).parsed();
    assert_eq!(c["same_shape"], false);
    assert_eq!(c["matches"], false);
}

#[test]
fn list_plugins_reads_a_cache_and_survives_a_missing_one() {
    let mut s = server();
    let missing = tmp("no-cache.json");
    std::fs::write(&missing, "not a cache").unwrap();
    let r = call(&mut s, "list_plugins", json!({"cache": missing}));
    assert!(!r.is_error, "{}", r.first_text());
    let v = r.parsed();
    assert_eq!(v["count"], 0);
    assert!(v["cache"].as_str().unwrap().starts_with("Rebuilt"), "{v}");
}

#[test]
fn paths_outside_the_allowed_folders_are_refused() {
    let mut s = server();
    let outside = std::env::temp_dir().join("atomik-mcp-outside.json");
    std::fs::write(&outside, "{}").unwrap();
    let read = call(
        &mut s,
        "validate",
        json!({"path": outside.to_string_lossy()}),
    );
    assert!(read.is_error);
    assert!(
        read.first_text().contains("outside the allowed folders"),
        "{}",
        read.first_text()
    );
    let escape = call(
        &mut s,
        "validate",
        json!({"path": "../../../../../../../../../../../../windows/win.ini"}),
    );
    assert!(escape.is_error);
    let write = call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/minimal.json",
               "output": std::env::temp_dir().join("atomik-mcp-out.wav").to_string_lossy()}),
    );
    assert!(write.is_error);
    assert!(write.first_text().contains("outside the allowed folders"));
    // `..` through a folder that does not exist yet must not slip out either.
    let dotdot = call(
        &mut s,
        "bounce",
        json!({"path": "examples/patches/minimal.json", "output": "newdir/../../../escape.wav"}),
    );
    assert!(dotdot.is_error, "{}", dotdot.first_text());
    assert!(!repo().join("newdir").exists());
    let _ = std::fs::remove_file(outside);
}

#[test]
fn an_extra_root_allows_its_folder() {
    let extra = std::env::temp_dir().join("atomik-mcp-extra-root");
    std::fs::create_dir_all(&extra).unwrap();
    let file = extra.join("p.json");
    std::fs::copy(repo().join("examples/patches/minimal.json"), &file).unwrap();
    let mut s = Server::new(Paths::new(repo(), std::slice::from_ref(&extra)));
    let r = call(&mut s, "validate", json!({"path": file.to_string_lossy()}));
    assert!(!r.is_error, "{}", r.first_text());
    assert_eq!(r.parsed()["valid"], true);
    let _ = std::fs::remove_dir_all(extra);
}

#[test]
fn argument_types_are_checked() {
    let mut s = server();
    let r = call(&mut s, "bounce", json!({"path": 3}));
    assert!(r.is_error);
    assert!(r.first_text().contains("must be a string"));
    let r = call(
        &mut s,
        "analyze_audio",
        json!({"path": "x.wav", "window_s": "long"}),
    );
    assert!(r.is_error);
}

#[test]
fn project_inspect_lists_the_groove_library_of_a_song() {
    use atomik_model::{Command, Document, Groove, GrooveSlot, SongCommand, StepResolution};
    let mut s = server();
    let reg = atomik_render::default_registry();
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut d = Document::new(atomik_model::load_project(&text, &reg).unwrap());
    let groove = Groove {
        name: "Late 2nd".into(),
        step: StepResolution::Sixteenth,
        slots: vec![
            GrooveSlot::STRAIGHT,
            GrooveSlot {
                offset: 0.125,
                velocity: 0.5,
            },
        ],
    };
    d.apply(Command::Song(SongCommand::SetGroove(groove)), &reg)
        .unwrap();
    let path = tmp("grooves.atomik");
    std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    assert_eq!(
        r.parsed()["song"]["grooves"],
        json!([{"name": "Late 2nd", "step": "1/16", "slots": [[0.0, 1.0], [0.125, 0.5]]}])
    );
    // A song without a library has no field.
    let plain = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik"}),
    )
    .parsed();
    assert!(plain["song"].get("grooves").is_none());
}

#[test]
fn project_inspect_lists_the_folders_colours_comments_and_folds() {
    let mut s = server();
    let plain = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik"}),
    )
    .parsed();
    assert!(
        plain["song"].get("folders").is_none(),
        "a song without folders lists none"
    );
    for t in plain["song"]["tracks"].as_array().unwrap() {
        assert!(
            t.get("folder").is_none() && t.get("color").is_none() && t.get("comment").is_none()
        );
    }
    let v = call(
        &mut s,
        "project_inspect",
        json!({"path": "crates/model/tests/golden/organised_project.json"}),
    )
    .parsed();
    assert_eq!(
        v["song"]["folders"],
        json!([
            {"id": 1, "name": "Band", "collapsed": false, "tracks": ["synth", "lead", "a"],
             "color": "#ff8000"},
            {"id": 2, "name": "Rhythm \"main\"", "collapsed": true, "tracks": ["lead", "a"],
             "parent": 1}
        ])
    );
    let tracks = v["song"]["tracks"].as_array().unwrap();
    assert_eq!(tracks[0]["folder"], 1);
    assert_eq!(tracks[1]["folder"], 2);
    assert_eq!(tracks[1]["comment"], "Line one\nLine \"two\"");
    assert_eq!(tracks[3]["color"], "#12abef");
    assert!(tracks[4].get("folder").is_none());
    assert_eq!(tracks[1]["lanes"][1]["folded"], true);
    assert_eq!(tracks[1]["lanes"][0]["take_groups"][0]["open"], true);
}

#[test]
fn project_inspect_lists_the_audio_clips_with_their_editing() {
    use atomik_model::{
        AudioClipContent, ClipContent, Command, Document, FadeCurve, GainPoint, SongCommand,
    };
    let mut s = server();
    let reg = atomik_render::default_registry();
    let text = std::fs::read_to_string(repo().join("examples/projects/audio-demo.atomik")).unwrap();
    let mut d = Document::new(atomik_model::load_project(&text, &reg).unwrap());
    let (device, clip) = {
        let t = d.doc().song.tracks.iter().find(|t| t.is_audio()).unwrap();
        (t.device.clone(), t.lanes[0].clips[0].clone())
    };
    let ClipContent::Audio(mut a) = clip.content.clone() else {
        panic!("an audio clip")
    };
    // The plain clip first: no editing fields beyond the always-present ones.
    let path = tmp("audio-plain.atomik");
    std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
    let plain = call(&mut s, "project_inspect", json!({"path": path})).parsed();
    let lane = plain["song"]["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["device"] == device.as_str())
        .unwrap()["lanes"][0]
        .clone();
    let first = &lane["audio_clips"][0];
    assert_eq!(first["id"].as_u64(), Some(clip.id.0));
    assert!(first.get("reverse").is_none() && first.get("envelope").is_none());
    assert_eq!(first["fade_curve"], a.fade_curve.id());
    assert!(first.get("fade_out_curve").is_none());
    // Reversed, with an envelope and another curve and crossfade.
    a.reverse = true;
    a.fade_curve = FadeCurve::SCurve;
    a.fade_out_curve = Some(FadeCurve::Exponential);
    a.xfade = None;
    a.envelope = vec![
        GainPoint {
            frame: 0,
            gain_db: -6.0,
        },
        GainPoint {
            frame: 100,
            gain_db: 0.0,
        },
    ];
    d.apply(
        Command::Song(SongCommand::SetAudioClip {
            id: clip.id,
            start: clip.start,
            length: clip.length,
            muted: false,
            content: AudioClipContent { ..a },
            merge: None,
        }),
        &reg,
    )
    .unwrap();
    let path = tmp("audio-edited.atomik");
    std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let v = r.parsed();
    let lane = &v["song"]["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["device"] == device.as_str())
        .unwrap()["lanes"][0];
    let c = &lane["audio_clips"][0];
    assert_eq!(c["reverse"], true);
    assert_eq!(c["envelope"], 2);
    assert_eq!(c["fade_curve"], "s_curve");
    assert_eq!(c["fade_out_curve"], "exponential");
    assert_eq!(c["crossfade"], "off");
    assert!(c.get("crossfade_ticks").is_none());
}

#[test]
fn project_inspect_lists_the_warp_of_an_audio_clip() {
    use atomik_model::{
        AudioClipContent, ClipContent, Command, Document, SongCommand, WarpMarker, WarpMode,
        WarpSettings,
    };
    let mut s = server();
    let reg = atomik_render::default_registry();
    let text = std::fs::read_to_string(repo().join("examples/projects/audio-demo.atomik")).unwrap();
    let mut d = Document::new(atomik_model::load_project(&text, &reg).unwrap());
    let (device, clip) = {
        let t = d.doc().song.tracks.iter().find(|t| t.is_audio()).unwrap();
        (t.device.clone(), t.lanes[0].clips[0].clone())
    };
    let ClipContent::Audio(a) = clip.content.clone() else {
        panic!("an audio clip")
    };
    let lane_of = |s: &mut _, d: &Document, name: &str| {
        let path = tmp(name);
        std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
        let v = call(s, "project_inspect", json!({"path": path})).parsed();
        v["song"]["tracks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["device"] == device.as_str())
            .unwrap()["lanes"][0]
            .clone()
    };
    // No warp, no field.
    let lane = lane_of(&mut s, &d, "warp-none.atomik");
    assert!(lane["audio_clips"][0].get("warp").is_none());
    d.apply(
        Command::Song(SongCommand::SetAudioClip {
            id: clip.id,
            start: clip.start,
            length: clip.length,
            muted: false,
            content: AudioClipContent {
                warp: WarpSettings {
                    enabled: true,
                    mode: WarpMode::Tonal,
                    source_bpm: 96.5,
                    transpose_cents: -300,
                    markers: vec![WarpMarker { tick: 0, source: 0 }],
                    ..WarpSettings::default()
                },
                ..a
            },
            merge: None,
        }),
        &reg,
    )
    .unwrap();
    let lane = lane_of(&mut s, &d, "warp-on.atomik");
    let w = &lane["audio_clips"][0]["warp"];
    assert_eq!(w["enabled"], true);
    assert_eq!(w["mode"], "tonal");
    assert_eq!(w["bpm"], 96.5);
    assert_eq!(w["transpose_cents"], -300);
    assert_eq!(w["markers"], 1);
}

#[test]
fn project_inspect_lists_the_note_lanes_with_index_label_name_and_mute() {
    let mut s = server();
    // The demo project with two more note lanes on its first track: one named and muted, one plain.
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    let lanes = v["song"]["tracks"][0]["lanes"].as_array_mut().unwrap();
    lanes.insert(
        1,
        json!({"kind": "notes", "name": "Strings", "muted": true, "clips": []}),
    );
    lanes.insert(
        2,
        json!({"kind": "notes", "solo": true, "color": "#c81e1e", "clips": []}),
    );
    let path = tmp("note-lanes.atomik");
    std::fs::write(&path, v.to_string()).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let lanes = r.parsed()["song"]["tracks"][0]["lanes"].clone();
    assert_eq!(
        (lanes[0]["index"].as_u64(), lanes[0]["label"].as_str()),
        (Some(0), Some("Notes"))
    );
    assert!(lanes[0].get("name").is_none() && lanes[0].get("muted").is_none());
    assert_eq!(
        (
            lanes[1]["index"].as_u64(),
            lanes[1]["label"].as_str(),
            lanes[1]["name"].as_str()
        ),
        (Some(1), Some("Strings"), Some("Strings"))
    );
    assert_eq!(lanes[1]["muted"], true);
    assert_eq!(lanes[2]["label"], "Notes 3");
    assert!(lanes[2].get("name").is_none() && lanes[2].get("muted").is_none());
    assert_eq!(
        (lanes[2]["solo"].as_bool(), lanes[2]["color"].as_str()),
        (Some(true), Some("#c81e1e"))
    );
    assert!(lanes[1].get("solo").is_none() && lanes[1].get("color").is_none());
}

#[test]
fn project_inspect_leaves_the_other_lane_kinds_as_they_were() {
    let mut s = server();
    let r = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik"}),
    )
    .parsed();
    let tracks = r["song"]["tracks"].as_array().unwrap();
    let lanes: Vec<&Value> = tracks
        .iter()
        .flat_map(|t| t["lanes"].as_array().unwrap())
        .filter(|l| l["kind"].as_str().unwrap().starts_with("automation"))
        .collect();
    assert!(!lanes.is_empty());
    assert!(
        lanes
            .iter()
            .all(|l| l.get("label").is_none() && l.get("muted").is_none())
    );
}

#[test]
fn project_inspect_marks_an_automation_track_and_lists_its_lanes() {
    use atomik_model::{Command, Document, SongCommand, load_project};
    let mut s = server();
    let reg = atomik_render::default_registry();
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut d = Document::new(load_project(&text, &reg).unwrap());
    // The first console channel of the demo gets a lane on its fader.
    let channel = d.doc().console.channels[0].channel.clone();
    d.apply(
        Command::Song(SongCommand::AddAutomationLane {
            device: channel.clone(),
            param: "fader".into(),
        }),
        &reg,
    )
    .unwrap();
    let path = tmp("automation-track.atomik");
    std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let tracks = r.parsed()["song"]["tracks"].clone();
    let t = tracks
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["device"] == json!(channel.as_str()))
        .expect("the channel's track");
    assert_eq!(t["automation_only"], json!(true));
    assert_eq!(t["lanes"][0]["kind"], json!("automation:fader"));
    assert!(t["lanes"][0].get("label").is_none(), "no note lane label");
    assert!(
        tracks[0].get("automation_only").is_none(),
        "only an automation track has it"
    );
}

#[test]
fn project_inspect_lists_a_muted_automation_lane_and_its_static_value() {
    use atomik_model::{Command, Document, SongCommand, load_project};
    let mut s = server();
    let reg = atomik_render::default_registry();
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut d = Document::new(load_project(&text, &reg).unwrap());
    let channel = d.doc().console.channels[0].channel.clone();
    for c in [
        SongCommand::AddAutomationLane {
            device: channel.clone(),
            param: "fader".into(),
        },
        SongCommand::SetLaneMuted {
            device: channel.clone(),
            lane: 0,
            muted: true,
        },
        SongCommand::SetLaneStatic {
            device: channel.clone(),
            param: "fader".into(),
            value: Some(0.5),
            merge: None,
        },
    ] {
        d.apply(Command::Song(c), &reg).unwrap();
    }
    let path = tmp("muted-static-lane.atomik");
    std::fs::write(&path, atomik_model::save_project(d.doc())).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let tracks = r.parsed()["song"]["tracks"].clone();
    let t = tracks
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["device"] == json!(channel.as_str()))
        .expect("the channel's track");
    assert_eq!(t["lanes"][0]["muted"], json!(true));
    assert_eq!(t["lanes"][0]["static"], json!(0.5));
}

#[test]
fn project_inspect_lists_clip_names_colours_and_loops_of_a_lane() {
    let mut s = server();
    // The demo project with a name and a colour on its first note clip, and a loop on it.
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    let id = {
        let clip = &mut v["song"]["tracks"][0]["lanes"][0]["clips"][0];
        clip["name"] = json!("Verse hook");
        clip["color"] = json!("#e05a4f");
        clip["loop_length"] = json!(61440);
        clip["id"].clone()
    };
    let path = tmp("clip-meta.atomik");
    std::fs::write(&path, v.to_string()).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let lane = &r.parsed()["song"]["tracks"][0]["lanes"][0];
    assert_eq!(
        lane["named_clips"],
        json!([{"id": id, "name": "Verse hook", "color": "#e05a4f", "loop_length": 61440}])
    );
    // The plain demo names and colours no clip; its looped clips are listed with their loop only.
    let plain = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik"}),
    )
    .parsed();
    for track in plain["song"]["tracks"].as_array().unwrap() {
        for lane in track["lanes"].as_array().unwrap() {
            for clip in lane["named_clips"].as_array().into_iter().flatten() {
                assert!(
                    clip.get("name").is_none() && clip.get("color").is_none(),
                    "{clip}"
                );
                assert!(clip.get("loop_length").is_some(), "{clip}");
            }
        }
    }
    // A bad name names its path.
    v["song"]["tracks"][0]["lanes"][0]["clips"][0]["name"] = json!(" padded");
    let bad = tmp("clip-meta-bad.atomik");
    std::fs::write(&bad, v.to_string()).unwrap();
    let e = call(&mut s, "project_inspect", json!({"path": bad}));
    assert!(e.is_error);
    assert!(
        e.first_text().contains("clips[0].name"),
        "{}",
        e.first_text()
    );
}

#[test]
fn project_inspect_shows_the_linked_video_and_whether_its_file_is_there() {
    let mut s = server();
    let text = std::fs::read_to_string(repo().join("examples/projects/demo.atomik")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["video"] = json!({
        "path": "no-such-folder/film.mov", "start_us": 2_500_000, "in_us": 1_000_000,
        "out_us": 9_000_000, "duration_us": 12_000_000, "fps_num": 24000, "fps_den": 1001,
        "width": 1920, "height": 1080, "timecode": "01:00:00:00", "audio": true
    });
    let path = tmp("video.atomik");
    std::fs::write(&path, v.to_string()).unwrap();
    let r = call(&mut s, "project_inspect", json!({"path": path}));
    assert!(!r.is_error, "{}", r.first_text());
    let film = &r.parsed()["song"]["video"];
    assert_eq!(film["name"], "film.mov");
    assert_eq!(film["missing"], true);
    assert_eq!(film["start_s"], 2.5);
    assert_eq!(film["trim_in_s"], 1.0);
    assert_eq!(film["end_s"], 10.5);
    assert_eq!(film["duration_s"], 12.0);
    assert_eq!(film["fps"], 23.976024);
    assert_eq!(film["timecode"], "01:00:00:00");
    assert_eq!(film["has_audio"], true);
    // A project without a film has no such field.
    let plain = call(
        &mut s,
        "project_inspect",
        json!({"path": "examples/projects/demo.atomik"}),
    )
    .parsed();
    assert!(plain["song"].get("video").is_none());
}
