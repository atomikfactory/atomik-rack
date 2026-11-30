//! The `ara-demo` example project and the bounce of a saved ARA project.
//!
//! `examples/projects/ara-demo/` holds a song whose clips carry ARA edits: the saved renders in
//! `Audio/` and the plugin's archive in `Ara/`. Both are made **without running a plugin**: the
//! sources are procedural, the archive is written with the test plugin's own codec and each render
//! is the test plugin's reference edit of its source. Regenerate the folder after an intentional
//! change with:
//!
//! ```text
//! ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-render --test ara_bounce regenerate
//! ```
//!
//! The generator uses only IEEE `+ - * /` and comparisons, so every platform makes the same files.
//!
//! The bounce plays the saved renders: it never starts the plugin, needs no `--allow-plugins`, and
//! is bit-identical across host blocks and worker counts, with the plugin installed or not.

mod common;

atomik_testkit::install_alloc_guard!();

use atomik_audio_file::{AudioData, Bundle, content_hash};
use atomik_core::PPQ;
use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_model::{
    AraBlob, AraCommand, AraRender, AraSessionInfo, AssetMeta, ClipContent, ClipId, Command,
    DeviceKey, Document, RackDoc, SongCommand, load_project, save_project,
};
use atomik_render::bundle::{existing_bundle_root, missing_assets};
use atomik_render::project::{ProjectOptions, render_project_file};
use atomik_render::{Rendered, default_registry};
use atomik_test_ara_core::archive::{ARCHIVE_ID_V2, Archive, ArchivedModification, decode, encode};
use atomik_test_ara_core::{Edit, UNITY_Q15, reference_planar};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

const UPDATE_ENV: &str = "ATOMIK_UPDATE_GOLDEN";
/// One bar at 120 BPM and 48 kHz.
const BAR: usize = 96_000;
const PLUGIN_ID: &str = "00112233445566778899aabbccddeeff";

fn projects_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/projects")
}

fn demo_root() -> PathBuf {
    projects_dir().join("ara-demo")
}

fn demo_file() -> PathBuf {
    demo_root().join("ara-demo.atomik")
}

fn plugin() -> PluginRef {
    PluginRef {
        format: PluginFormat::Vst3,
        id: PLUGIN_ID.to_owned(),
    }
}

/// A sine-shaped wave from two parabolas, no libm.
fn wave(x: f32) -> f32 {
    if x < 0.5 {
        16.0 * x * (0.5 - x)
    } else {
        -16.0 * (x - 0.5) * (1.0 - x)
    }
}

/// A stereo tone of `hz` that decays over `frames`: the left channel is the tone, the right a
/// fifth above it.
fn tone(hz: f32, frames: usize) -> AudioData {
    let (mut pl, mut pr) = (0.0f32, 0.0f32);
    let (mut l, mut r) = (Vec::with_capacity(frames), Vec::with_capacity(frames));
    for i in 0..frames {
        let amp = 0.5 * (1.0 - i as f32 / (frames as f32 * 1.5));
        l.push(wave(pl) * amp);
        r.push(wave(pr) * amp * 0.8);
        pl += hz / 48_000.0;
        pr += hz * 1.5 / 48_000.0;
        pl -= if pl >= 1.0 { 1.0 } else { 0.0 };
        pr -= if pr >= 1.0 { 1.0 } else { 0.0 };
    }
    AudioData::new(48_000, vec![l, r]).expect("valid stereo data")
}

/// The three sources: a lead, a bass and a pad.
fn sources() -> [AudioData; 3] {
    [tone(220.0, BAR), tone(55.0, BAR), tone(330.0, BAR)]
}

/// The edits of the three modifications: the lead is halved in its first half and inverted in its
/// second, the bass is halved, the pad is left as it is (an edit that preserves the signal).
fn edits() -> [Vec<Edit>; 3] {
    let edit = |start, end, gain_q15, flip| Edit {
        start,
        end,
        gain_q15,
        flip,
    };
    [
        vec![
            edit(0, (BAR / 2) as u64, UNITY_Q15 / 2, false),
            edit((BAR / 2) as u64, BAR as u64, UNITY_Q15, true),
        ],
        vec![edit(0, BAR as u64, UNITY_Q15 / 2, false)],
        vec![edit(0, BAR as u64, UNITY_Q15, false)],
    ]
}

struct Demo {
    doc: RackDoc,
    /// The bytes of the plugin's archive.
    archive: Vec<u8>,
}

fn meta(info: &atomik_audio_file::AssetInfo) -> AssetMeta {
    AssetMeta {
        channels: info.channels,
        sample_rate: info.sample_rate,
        frames: info.frames,
        original_name: info.original_name.clone(),
    }
}

/// Builds the project in `bundle`: two tracks, four clips (two share the lead's edit, one has the
/// bass, one the pad whose edit changes nothing), the saved renders and the archive.
fn build(bundle: &mut Bundle) -> Demo {
    let registry = default_registry();
    let mut d = Document::new(atomik_model::empty_doc());
    let names = ["ara-lead.wav", "ara-bass.wav", "ara-pad.wav"];
    let mut ids = Vec::new();
    for (audio, name) in sources().iter().zip(names) {
        let info = bundle.add_recording(audio, name).expect("asset written");
        d.apply(
            Command::RegisterAsset {
                hash: info.hash.clone(),
                meta: meta(&info),
            },
            &registry,
        )
        .unwrap();
        ids.push(info);
    }
    for _ in 0..2 {
        d.apply(
            Command::Song(SongCommand::AddAudioTrack { name: None }),
            &registry,
        )
        .unwrap();
    }
    d.apply(
        Command::Song(SongCommand::SetSongEnd(6 * PPQ * 4)),
        &registry,
    )
    .unwrap();
    let tracks: Vec<DeviceKey> = d
        .doc()
        .song
        .tracks
        .iter()
        .filter(|t| t.is_audio())
        .map(|t| t.device.clone())
        .collect();
    let bar = 4 * PPQ;
    let layout = [(0usize, 0i64, 0usize), (0, bar, 0), (1, 0, 1), (1, bar, 2)];
    let mut clips: Vec<ClipId> = Vec::new();
    for (track, start, source) in layout {
        d.apply(
            Command::Song(SongCommand::AddAudioClip {
                device: tracks[track].clone(),
                start,
                length: bar,
                asset: ids[source].hash.clone(),
                source_offset: 0,
                gain_db: 0.0,
                fade_in: 0,
                fade_out: 0,
                fade_curve: atomik_model::FadeCurve::Linear,
            }),
            &registry,
        )
        .unwrap();
        clips.push(d.last_clip_id().unwrap());
    }
    let info = AraSessionInfo {
        name: "Test ARA Plugin".into(),
        vendor: "Atomik Rack".into(),
        version: "1.0".into(),
        url: String::new(),
        archive_id: ARCHIVE_ID_V2.into(),
    };
    // One command per source: the first two clips share an edit.
    for group in [vec![clips[0], clips[1]], vec![clips[2]], vec![clips[3]]] {
        d.apply(
            Command::Ara(AraCommand::Attach {
                clips: group,
                plugin: plugin(),
                info: info.clone(),
            }),
            &registry,
        )
        .unwrap();
    }
    let edit_of = |clip: ClipId| match &d.doc().song.clip(clip).unwrap().2.content {
        ClipContent::Audio(a) => a.ara.unwrap(),
        _ => unreachable!(),
    };
    let modifications: Vec<(atomik_model::AraEditId, usize)> = vec![
        (edit_of(clips[0]), 0),
        (edit_of(clips[2]), 1),
        (edit_of(clips[3]), 2),
    ];
    let all = edits();
    let mut archive = Archive::default();
    for (edit, source) in &modifications {
        let e = d.doc().ara.edits[edit].clone();
        let sid = format!("s{}", e.source);
        if !archive.sources.contains(&sid) {
            archive.sources.push(sid.clone());
        }
        archive.modifications.push(ArchivedModification {
            id: format!("m{}", edit.0),
            source: sid,
            edits: all[*source].clone(),
        });
        // The render of an edit that changes the signal: the reference edit of the source. An
        // edit that preserves it costs no file (the clip plays its asset).
        if atomik_test_ara_core::preserves_signal(&all[*source]) {
            continue;
        }
        let rendered = reference_planar(&all[*source], &sources()[*source].channels);
        let audio = AudioData::new(48_000, rendered).expect("valid render");
        let r = bundle
            .add_recording(&audio, &format!("ara-render-{}.wav", edit.0))
            .expect("render written");
        d.apply(
            Command::RegisterAsset {
                hash: r.hash.clone(),
                meta: meta(&r),
            },
            &registry,
        )
        .unwrap();
        d.apply(
            Command::Ara(AraCommand::SyncRender {
                edit: *edit,
                render: Some(AraRender {
                    asset: r.hash.clone(),
                    start: 0,
                    frames: r.frames,
                    generation: 0,
                }),
            }),
            &registry,
        )
        .unwrap();
    }
    let bytes = encode(&archive, 2);
    let hash = bundle.write_blob(&bytes).expect("archive written");
    d.apply(
        Command::Ara(AraCommand::SyncArchive {
            plugin: plugin(),
            archive: Some(AraBlob {
                hash,
                bytes: bytes.len() as u64,
            }),
            view_state: None,
        }),
        &registry,
    )
    .unwrap();
    Demo {
        doc: d.doc().clone(),
        archive: bytes,
    }
}

#[test]
fn regenerate() {
    if std::env::var_os(UPDATE_ENV).is_none() {
        return;
    }
    let _ = std::fs::remove_dir_all(demo_root());
    let mut bundle = Bundle::create(&demo_root()).expect("bundle folder");
    let demo = build(&mut bundle);
    // Only the audio belongs in the repository; the peak caches are rebuilt on demand.
    let _ = std::fs::remove_dir_all(bundle.peaks_dir());
    let keep = demo.doc.referenced_assets();
    bundle.remove_orphans(&keep).expect("orphans removed");
    std::fs::write(demo_file(), save_project(&demo.doc)).expect("project written");
}

fn options(block: usize, workers: u16) -> ProjectOptions {
    ProjectOptions {
        host_block: NonZeroUsize::new(block).unwrap(),
        workers,
        loop_count: None,
    }
}

fn bits(r: &Rendered) -> Vec<u32> {
    r.channels.iter().flatten().map(|x| x.to_bits()).collect()
}

fn committed() -> (RackDoc, Bundle) {
    let text = std::fs::read_to_string(demo_file()).expect("the example project");
    let doc = load_project(&text, &default_registry()).expect("a valid project");
    let bundle = Bundle::open(&existing_bundle_root(&demo_file()).expect("bundle")).unwrap();
    (doc, bundle)
}

#[test]
fn the_generator_is_deterministic() {
    let dir = std::env::temp_dir().join(format!("atomik-ara-demo-gen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut a = Bundle::create(&dir.join("a")).unwrap();
    let mut b = Bundle::create(&dir.join("b")).unwrap();
    let (da, db) = (build(&mut a), build(&mut b));
    assert_eq!(save_project(&da.doc), save_project(&db.doc));
    assert_eq!(da.archive, db.archive);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_committed_demo_is_intact_canonical_and_made_by_the_generator() {
    let text = std::fs::read_to_string(demo_file()).expect("the example project");
    let (doc, bundle) = committed();
    assert_eq!(save_project(&doc), text.replace("\r\n", "\n"), "canonical");
    assert!(missing_assets(&doc, Some(&bundle)).is_empty());
    assert_eq!(doc.ara.edits.len(), 3);
    assert_eq!(doc.ara_clip_count(), 4);
    assert_eq!(doc.ara.sessions.len(), 1);
    // The shared edit: two clips, one edit.
    let first: Vec<_> = doc
        .song
        .tracks
        .iter()
        .flat_map(|t| &t.lanes)
        .flat_map(|l| &l.clips)
        .collect();
    let edit_ids: Vec<_> = first
        .iter()
        .filter_map(|c| match &c.content {
            ClipContent::Audio(a) => a.ara,
            _ => None,
        })
        .collect();
    assert_eq!(edit_ids.len(), 4);
    assert_eq!(
        edit_ids
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    // Two renders (the edit that preserves the signal has none).
    assert_eq!(
        doc.ara
            .edits
            .values()
            .filter(|e| e.render.is_some())
            .count(),
        2
    );
    // Every asset and blob the folder holds is referenced, and named by its content.
    let referenced = doc.referenced_assets();
    assert!(bundle.orphans(&referenced).is_empty());
    let blobs: std::collections::BTreeSet<String> =
        doc.ara.blobs().map(|b| b.hash.clone()).collect();
    assert!(bundle.blob_orphans(&blobs).is_empty());
    for hash in &referenced {
        assert_eq!(&content_hash(&bundle.load(hash).unwrap()), hash, "{hash}");
    }
    // A fresh generation gives the committed bytes.
    let dir = std::env::temp_dir().join(format!("atomik-ara-demo-cmp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut fresh = Bundle::create(&dir).unwrap();
    let made = build(&mut fresh);
    assert_eq!(save_project(&made.doc), text.replace("\r\n", "\n"));
    let blob = doc.ara.blobs().next().unwrap();
    assert_eq!(bundle.read_blob(&blob.hash).unwrap(), made.archive);
    assert_eq!(blob.bytes, made.archive.len() as u64);
    let _ = std::fs::remove_dir_all(&dir);
    // The archive is the test plugin's: it decodes, and names the sources and edits of the project.
    let (archive, version) = decode(&made.archive).unwrap();
    assert_eq!((version, archive.modifications.len()), (2, 3));
    for (id, e) in &doc.ara.edits {
        assert!(
            archive
                .modifications
                .iter()
                .any(|m| m.id == format!("m{}", id.0) && m.source == format!("s{}", e.source))
        );
    }
    // Each render is the reference edit of its source, bit for bit.
    for (id, e) in &doc.ara.edits {
        let Some(r) = &e.render else { continue };
        let m = archive
            .modifications
            .iter()
            .find(|m| m.id == format!("m{}", id.0))
            .unwrap();
        let source = bundle.load(&e.asset).unwrap();
        let expected = reference_planar(&m.edits, &source.channels);
        let got = bundle.load(&r.asset).unwrap();
        assert!(got.channels == expected, "render of edit {}", id.0);
    }
}

#[test]
fn the_bounce_is_bit_identical_across_blocks_and_workers_and_plays_the_renders() {
    let path = demo_file();
    let registry = default_registry();
    let reference = render_project_file(&path, &registry, &options(512, 1)).expect("bounce");
    let ref_bits = bits(&reference);
    assert!(
        reference
            .channels
            .iter()
            .flatten()
            .any(|x| x.abs() > 1.0e-3),
        "the demo sounds"
    );
    for block in [1usize, 64, 333, 512] {
        for workers in [1u16, 2, 4] {
            let r = render_project_file(&path, &registry, &options(block, workers))
                .unwrap_or_else(|e| panic!("block {block}, workers {workers}: {e}"));
            assert!(
                bits(&r) == ref_bits,
                "block {block}, workers {workers} differ"
            );
        }
    }
}

#[test]
fn the_bounce_equals_the_bounce_of_plain_clips_on_the_renders_and_ignores_the_plugin() {
    let (doc, bundle) = committed();
    let registry = default_registry();
    let root = bundle.root().to_path_buf();
    let with = common::render_guarded_in(&doc, &registry, &options(512, 2), Some(&root)).unwrap();
    // The same song with every ARA edit removed, keeping the sound: plain clips on the renders.
    let mut plain = Document::new(doc.clone());
    let ids: Vec<ClipId> = doc
        .song
        .tracks
        .iter()
        .flat_map(|t| &t.lanes)
        .flat_map(|l| &l.clips)
        .map(|c| c.id)
        .collect();
    plain
        .apply(
            Command::Ara(AraCommand::Detach {
                clips: ids,
                keep_sound: true,
            }),
            &registry,
        )
        .unwrap();
    assert!(plain.doc().ara.edits.is_empty());
    let without =
        common::render_guarded_in(plain.doc(), &registry, &options(333, 4), Some(&root)).unwrap();
    assert!(bits(&with) == bits(&without), "the render is what plays");
    // The plugin is not installed anywhere in this process: nothing asked for it. A session of an
    // unknown plugin, an out-of-date render and a missing one change nothing about the sound.
    let mut stale = Document::new(doc.clone());
    let edit = *doc.ara.edits.keys().next().unwrap();
    stale
        .apply(Command::Ara(AraCommand::Touch { edit }), &registry)
        .unwrap();
    let out =
        common::render_guarded_in(stale.doc(), &registry, &options(64, 1), Some(&root)).unwrap();
    assert!(
        bits(&out) == bits(&with),
        "an out-of-date render still plays"
    );
}

#[test]
fn the_command_line_bounces_without_allow_plugins_and_reports_the_ara_clips() {
    let dir = std::env::temp_dir().join(format!("atomik-ara-demo-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("out.wav");
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = atomik_render::cli::main_with(
        [
            "atomik-render".as_ref(),
            demo_file().as_os_str(),
            "-o".as_ref(),
            out.as_os_str(),
            "--stats".as_ref(),
        ],
        &mut stdout,
        &mut stderr,
    );
    let (stdout, stderr) = (
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    );
    assert_eq!(code, 0, "{stderr}");
    assert!(out.is_file());
    for text in [&stdout, &stderr] {
        assert!(
            text.contains("ARA: 4 clips on 3 edits") && text.contains("0 out of date, 0 missing"),
            "{text}"
        );
    }
    assert!(!stderr.contains("allow-plugins"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_report_counts_out_of_date_and_missing_renders() {
    let (doc, _) = committed();
    let registry = default_registry();
    let mut d = Document::new(doc);
    let ids: Vec<_> = d.doc().ara.edits.keys().copied().collect();
    // Edit 0 gets a newer generation than its render; the edit that had no render changed.
    d.apply(Command::Ara(AraCommand::Touch { edit: ids[0] }), &registry)
        .unwrap();
    let preserving = ids
        .iter()
        .find(|i| d.doc().ara.edits[i].render.is_none())
        .copied()
        .unwrap();
    d.apply(
        Command::Ara(AraCommand::Touch { edit: preserving }),
        &registry,
    )
    .unwrap();
    let note = atomik_render::plugins::ara_note(d.doc()).unwrap();
    assert!(note.contains("1 out of date, 1 missing"), "{note}");
    assert!(atomik_render::plugins::ara_note(&atomik_model::empty_doc()).is_none());
}
