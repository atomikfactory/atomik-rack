//! The renders that are not the plain bounce play the live ARA buffers too: a freeze, the stems,
//! an audio export (through the thread's scope, `atomik_render::ara_live::with_live`) and the
//! clip launcher's audio slots (`launch_input_ara`). The reference is a plain clip on a file that
//! holds the audio of the live buffer.

use atomik_audio_file::{AssetInfo, AudioData, Bundle};
use atomik_core::PPQ;
use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_engine::SongAsset;
use atomik_model::{
    AraCommand, AraEditId, AraSessionInfo, AssetMeta, ClipContent, Command, DeviceKey, Document,
    FadeCurve, LauncherClip, RackDoc, SongCommand, stem_sources,
};
use atomik_render::ara_live::{AraLive, LiveRender, with_live};
use atomik_render::default_registry;
use atomik_render::export::{ExportRequest, ExportSpan, render_export};
use atomik_render::freeze::{FreezeRequest, render_freeze};
use atomik_render::plugin_pass::RenderControl;
use atomik_render::project::{PluginBounce, ProjectOptions};
use atomik_render::stems::{Stem, StemRequest, StemStrip, render_stems};
use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const BAR: i64 = 4 * PPQ;
const FRAMES: usize = 96_000;

struct Fixture {
    dir: PathBuf,
    root: PathBuf,
    source: AssetInfo,
    reference: AssetInfo,
    /// The audio of the live buffer.
    edited: Vec<Vec<f32>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn noise(seed: u32, gain: f32) -> Vec<Vec<f32>> {
    let mut x = seed;
    let mut channel = || -> Vec<f32> {
        (0..FRAMES)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                ((x >> 8) as f32 / 8_388_608.0 - 1.0) * gain
            })
            .collect()
    };
    let l = channel();
    let r = channel();
    vec![l, r]
}

fn fixture(tag: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!("atomik-ara-renders-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let root = dir.join("song");
    let mut bundle = Bundle::create(&root).unwrap();
    let source = bundle
        .add_recording(
            &AudioData::new(48_000, noise(7, 0.4)).unwrap(),
            "source.wav",
        )
        .unwrap();
    let edited = noise(99, 0.2);
    let reference = bundle
        .add_recording(
            &AudioData::new(48_000, edited.clone()).unwrap(),
            "reference.wav",
        )
        .unwrap();
    Fixture {
        dir,
        root,
        source,
        reference,
        edited,
    }
}

fn register(d: &mut Document, info: &AssetInfo) {
    d.apply(
        Command::RegisterAsset {
            hash: info.hash.clone(),
            meta: AssetMeta {
                channels: info.channels,
                sample_rate: info.sample_rate,
                frames: info.frames,
                original_name: info.original_name.clone(),
            },
        },
        &default_registry(),
    )
    .unwrap();
}

/// One audio track with one clip on `asset`; with `ara` the clip is edited by a plugin.
fn song(f: &Fixture, asset: &str, ara: bool) -> (RackDoc, Option<AraEditId>) {
    let registry = default_registry();
    let mut d = Document::new(atomik_model::empty_doc());
    register(&mut d, &f.source);
    register(&mut d, &f.reference);
    d.apply(
        Command::Song(SongCommand::AddAudioTrack { name: None }),
        &registry,
    )
    .unwrap();
    d.apply(Command::Song(SongCommand::SetSongEnd(2 * BAR)), &registry)
        .unwrap();
    d.apply(
        Command::Song(SongCommand::AddAudioClip {
            device: DeviceKey("audio-track".into()),
            start: 0,
            length: BAR,
            asset: asset.to_owned(),
            source_offset: 0,
            gain_db: 0.0,
            fade_in: 0,
            fade_out: 0,
            fade_curve: FadeCurve::Linear,
        }),
        &registry,
    )
    .unwrap();
    let clip = d.last_clip_id().unwrap();
    let edit = ara.then(|| {
        d.apply(
            Command::Ara(AraCommand::Attach {
                clips: vec![clip],
                plugin: PluginRef {
                    format: PluginFormat::Vst3,
                    id: "00112233445566778899aabbccddeeff".to_owned(),
                },
                info: AraSessionInfo::default(),
            }),
            &registry,
        )
        .unwrap();
        let ClipContent::Audio(a) = &d.doc().song.clip(clip).unwrap().2.content else {
            unreachable!()
        };
        a.ara.expect("an edit")
    });
    (d.doc().clone(), edit)
}

fn live(f: &Fixture, edit: AraEditId) -> AraLive {
    let mut live = AraLive::new();
    live.insert(
        edit,
        LiveRender {
            start: 0,
            frames: FRAMES as u64,
            generation: 1,
            revision: 1,
            asset: SongAsset::memory(Arc::<[Vec<f32>]>::from(f.edited.clone())),
        },
    );
    live
}

fn options() -> ProjectOptions {
    ProjectOptions {
        host_block: NonZeroUsize::new(512).unwrap(),
        workers: 0,
        loop_count: None,
    }
}

fn bits(channels: &[Vec<f32>]) -> Vec<u32> {
    channels.iter().flatten().map(|x| x.to_bits()).collect()
}

fn freeze(doc: &RackDoc, root: &Path) -> Vec<Vec<f32>> {
    let request = FreezeRequest {
        device: DeviceKey("audio-track".into()),
        effects: 0,
        strip: false,
        clips: None,
        span: (0, BAR),
        tail_seconds: 0.0,
    };
    render_freeze(
        doc,
        &default_registry(),
        (&options(), Some(root)),
        &mut PluginBounce::default(),
        &request,
        RenderControl::default(),
    )
    .expect("renders")
    .expect("not stopped")
    .audio
    .channels
}

fn stems(doc: &RackDoc, root: &Path) -> Vec<Vec<Vec<f32>>> {
    let request = StemRequest {
        span: ExportSpan::Song,
        tail_seconds: 0.0,
        strip: StemStrip::Full,
        sources: stem_sources(doc, &default_registry()),
    };
    let mut out = Vec::new();
    let mut take = |s: Stem| {
        out.push(s.audio.channels);
        Ok(())
    };
    render_stems(
        doc,
        &default_registry(),
        (&options(), Some(root)),
        &mut PluginBounce::default(),
        &request,
        (RenderControl::default(), &mut take),
    )
    .expect("renders")
    .expect("not stopped");
    out
}

fn export(doc: &RackDoc, root: &Path) -> Vec<Vec<f32>> {
    let request = ExportRequest {
        span: ExportSpan::Song,
        tail_seconds: 0.0,
    };
    render_export(
        doc,
        &default_registry(),
        (&options(), Some(root)),
        &mut PluginBounce::default(),
        &request,
        RenderControl::default(),
    )
    .expect("renders")
    .expect("not stopped")
    .audio
    .channels
}

#[test]
fn a_freeze_plays_the_live_buffer_like_a_plain_clip_on_the_same_audio() {
    let f = fixture("freeze");
    let (plain, _) = song(&f, &f.reference.hash, false);
    let want = freeze(&plain, &f.root);
    assert!(want.iter().flatten().any(|s| s.abs() > 0.01));
    let (ara, edit) = song(&f, &f.source.hash, true);
    let saved = freeze(&ara, &f.root);
    assert_ne!(
        bits(&saved),
        bits(&want),
        "without the scope the file plays"
    );
    let played = with_live(live(&f, edit.unwrap()), || freeze(&ara, &f.root));
    assert_eq!(bits(&played), bits(&want));
    // The scope ended with the closure.
    assert_eq!(bits(&freeze(&ara, &f.root)), bits(&saved));
}

#[test]
fn the_stems_play_the_live_buffer_like_a_plain_clip_on_the_same_audio() {
    let f = fixture("stems");
    let (plain, _) = song(&f, &f.reference.hash, false);
    let want = stems(&plain, &f.root);
    let (ara, edit) = song(&f, &f.source.hash, true);
    let played = with_live(live(&f, edit.unwrap()), || stems(&ara, &f.root));
    assert_eq!(want.len(), played.len());
    for (w, p) in want.iter().zip(&played) {
        assert_eq!(bits(w), bits(p));
    }
    assert_ne!(bits(&want[0]), bits(&stems(&ara, &f.root)[0]));
}

#[test]
fn an_export_plays_the_live_buffer_like_a_plain_clip_on_the_same_audio() {
    let f = fixture("export");
    let (plain, _) = song(&f, &f.reference.hash, false);
    let want = export(&plain, &f.root);
    let (ara, edit) = song(&f, &f.source.hash, true);
    let played = with_live(live(&f, edit.unwrap()), || export(&ara, &f.root));
    assert_eq!(bits(&played), bits(&want));
    assert_ne!(bits(&export(&ara, &f.root)), bits(&want));
}

#[test]
fn a_launcher_slot_of_an_ara_clip_plays_the_live_buffer() {
    let f = fixture("launch");
    let (mut doc, edit) = song(&f, &f.source.hash, true);
    let key = DeviceKey("audio-track".into());
    let clip = doc.song.track(&key).unwrap().lanes[0].clips[0].clone();
    std::sync::Arc::make_mut(&mut doc.song)
        .launcher
        .slots
        .insert(
            key,
            vec![Some(LauncherClip {
                clip,
                quantize: None,
            })],
        );
    let registry = default_registry();
    let bundle = Bundle::open(&f.root).unwrap();
    let mut assets: BTreeMap<String, SongAsset> = BTreeMap::new();
    for info in [&f.source, &f.reference] {
        let data = bundle.load(&info.hash).unwrap();
        assets.insert(
            info.hash.clone(),
            SongAsset::memory(Arc::<[Vec<f32>]>::from(data.channels)),
        );
    }
    let id_of = |_: &DeviceKey| Some(atomik_engine::DeviceInstanceId(1));
    // The first sample the slot's first region reads, by the asset it points at.
    let first = |live: &AraLive| -> f32 {
        let plans = atomik_render::project::launch_input_ara(&doc, &registry, id_of, &assets, live);
        let slot = plans[0].input.slots[0].as_ref().expect("a slot");
        let audio = slot.audio.as_ref().expect("audio");
        let asset = &audio.assets[audio.regions[0].asset.0 as usize];
        match asset {
            SongAsset::Memory { data, .. } => data[0][0],
            SongAsset::Stream { .. } => panic!("a stream"),
        }
    };
    let saved = first(&AraLive::new());
    let played = first(&live(&f, edit.unwrap()));
    assert!((saved - f.source_first()).abs() < 1e-9);
    assert!((played - f.edited[0][0]).abs() < 1e-9);
    assert!((saved - played).abs() > 1e-6);
}

impl Fixture {
    fn source_first(&self) -> f32 {
        noise(7, 0.4)[0][0]
    }
}
