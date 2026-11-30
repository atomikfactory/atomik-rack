//! The live ARA buffers the song builder and the bounce play (see `atomik_render::ara_live`).
//!
//! The reference for every check is a **plain song**: the same clips on a file that holds the
//! reference edit of the source. An ARA clip must bounce the same bits as that file whether it
//! plays a live buffer or a saved render, with every feature a clip has applied after the render:
//! gain, fades, an envelope, a crossfade into its neighbour, reverse, a loop and a warp.

mod common;

atomik_testkit::install_alloc_guard!();

use atomik_audio_file::{AssetInfo, AudioData, Bundle};
use atomik_core::PPQ;
use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_engine::SongAsset;
use atomik_model::{
    AraCommand, AraEditId, AraRender, AraSessionInfo, AssetMeta, AudioClipContent, ClipContent,
    ClipId, Command, DeviceKey, Document, FadeCurve, GainPoint, RackDoc, SongCommand,
    warp_jobs_with,
};
use atomik_render::ara_live::{AraLive, LiveRender};
use atomik_render::project::ProjectOptions;
use atomik_render::{Rendered, default_registry};
use atomik_test_ara_core::{Edit, UNITY_Q15, reference_planar};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;

const BAR: i64 = 4 * PPQ;
/// Six bars at 120 BPM and 48 kHz.
const SOURCE_FRAMES: usize = 6 * 96_000;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("atomik-ara-live-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A deterministic stereo noise source (integer xorshift, no libm).
fn source() -> Vec<Vec<f32>> {
    let mut x: u32 = 0x9e37_79b9;
    let mut channel = || -> Vec<f32> {
        (0..SOURCE_FRAMES)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                ((x >> 8) as f32 / 8_388_608.0 - 1.0) * 0.4
            })
            .collect()
    };
    let l = channel();
    let r = channel();
    vec![l, r]
}

fn edits() -> Vec<Edit> {
    vec![
        Edit {
            start: 0,
            end: 200_000,
            gain_q15: UNITY_Q15 / 2,
            flip: false,
        },
        Edit {
            start: 200_000,
            end: SOURCE_FRAMES as u64,
            gain_q15: UNITY_Q15,
            flip: true,
        },
    ]
}

struct Fixture {
    _dir: TempDir,
    bundle: Bundle,
    /// The source asset and the file that holds the reference edit of it.
    source: AssetInfo,
    reference: AssetInfo,
    /// The reference audio, planar.
    rendered: Vec<Vec<f32>>,
}

fn fixture() -> Fixture {
    let dir = TempDir::new();
    let mut bundle = Bundle::create(&dir.0.join("song")).unwrap();
    let src = source();
    let rendered = reference_planar(&edits(), &src);
    let source = bundle
        .add_recording(&AudioData::new(48_000, src).unwrap(), "source.wav")
        .unwrap();
    let reference = bundle
        .add_recording(
            &AudioData::new(48_000, rendered.clone()).unwrap(),
            "reference.wav",
        )
        .unwrap();
    Fixture {
        _dir: dir,
        bundle,
        source,
        reference,
        rendered,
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

fn put(
    d: &mut Document,
    asset: &str,
    start: i64,
    length: i64,
    f: impl FnOnce(&mut AudioClipContent),
) -> ClipId {
    let registry = default_registry();
    let mut a = AudioClipContent::new(asset, 0);
    f(&mut a);
    d.apply(
        Command::Song(SongCommand::AddAudioClip {
            device: DeviceKey("audio-track".into()),
            start,
            length,
            asset: asset.to_owned(),
            source_offset: a.source_offset,
            gain_db: a.gain_db,
            fade_in: a.fade_in,
            fade_out: a.fade_out,
            fade_curve: a.fade_curve,
        }),
        &registry,
    )
    .unwrap();
    let id = d.last_clip_id().unwrap();
    d.apply(
        Command::Song(SongCommand::SetAudioClip {
            id,
            start,
            length,
            muted: false,
            content: a,
            merge: None,
        }),
        &registry,
    )
    .unwrap();
    id
}

fn plugin() -> PluginRef {
    PluginRef {
        format: PluginFormat::Vst3,
        id: "00112233445566778899aabbccddeeff".to_owned(),
    }
}

fn attach(d: &mut Document, clips: Vec<ClipId>) -> AraEditId {
    let first = clips[0];
    d.apply(
        Command::Ara(AraCommand::Attach {
            clips,
            plugin: plugin(),
            info: AraSessionInfo::default(),
        }),
        &default_registry(),
    )
    .unwrap();
    let ClipContent::Audio(a) = &d.doc().song.clip(first).unwrap().2.content else {
        unreachable!()
    };
    a.ara.expect("the clip has an edit")
}

fn empty_song(f: &Fixture, end: i64) -> Document {
    let registry = default_registry();
    let mut d = Document::new(atomik_model::empty_doc());
    register(&mut d, &f.source);
    register(&mut d, &f.reference);
    d.apply(
        Command::Song(SongCommand::AddAudioTrack { name: None }),
        &registry,
    )
    .unwrap();
    d.apply(Command::Song(SongCommand::SetSongEnd(end)), &registry)
        .unwrap();
    d
}

/// One audio track with a clip of every kind on `asset`; the clips point at an ARA edit when
/// `ara` is set. Returns the document and the edit.
fn song(f: &Fixture, asset: &str, ara: bool) -> (RackDoc, Option<AraEditId>) {
    let registry = default_registry();
    let mut d = empty_song(f, 7 * BAR);
    let mut clips = Vec::new();
    // Gain, fades and an envelope; the next clip crossfades into it.
    clips.push(put(&mut d, asset, 0, BAR, |x| {
        x.gain_db = -3.0;
        x.fade_in = 4_000;
        x.fade_out = 6_000;
        x.fade_curve = FadeCurve::SCurve;
        x.envelope = vec![
            GainPoint {
                frame: 0,
                gain_db: 0.0,
            },
            GainPoint {
                frame: 20_000,
                gain_db: -6.0,
            },
            GainPoint {
                frame: 60_000,
                gain_db: 0.0,
            },
        ];
    }));
    clips.push(put(&mut d, asset, 3 * PPQ, BAR, |x| {
        x.source_offset = 100_000;
        x.xfade = Some(FadeCurve::EqualPower);
    }));
    // Reverse.
    clips.push(put(&mut d, asset, 2 * BAR, BAR / 2, |x| {
        x.reverse = true;
        x.source_offset = 5_000;
        x.gain_db = 2.0;
    }));
    // A loop.
    let looped = put(&mut d, asset, 3 * BAR, 2 * BAR, |x| {
        x.source_offset = 150_000;
    });
    d.apply(
        Command::Song(SongCommand::SetClipGeometry {
            id: looped,
            start: 3 * BAR,
            length: 2 * BAR,
            offset: 0,
            loop_length: Some(BAR / 2),
            muted: false,
            merge: None,
        }),
        &registry,
    )
    .unwrap();
    clips.push(looped);
    // A warp to the song's tempo.
    clips.push(put(&mut d, asset, 5 * BAR, BAR, |x| {
        x.warp.enabled = true;
        x.warp.source_bpm = 100.0;
        x.source_offset = 20_000;
    }));
    let edit = ara.then(|| attach(&mut d, clips));
    (d.doc().clone(), edit)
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

fn live_of(frames: Vec<Vec<f32>>, start: u64, generation: u64, revision: u64) -> LiveRender {
    LiveRender {
        start,
        frames: frames.first().map_or(0, Vec::len) as u64,
        generation,
        revision,
        asset: SongAsset::memory(Arc::<[Vec<f32>]>::from(frames)),
    }
}

fn plain_bits(f: &Fixture, block: usize, workers: u16) -> Vec<u32> {
    let (plain, _) = song(f, &f.reference.hash, false);
    let r = common::render_guarded_in(
        &plain,
        &default_registry(),
        &options(block, workers),
        Some(f.bundle.root()),
    )
    .unwrap();
    bits(&r)
}

#[test]
fn a_live_buffer_bounces_the_bits_of_a_plain_clip_on_the_reference_file() {
    let f = fixture();
    let want = plain_bits(&f, 512, 1);
    assert!(want.iter().any(|b| f32::from_bits(*b) != 0.0));
    let (ara, edit) = song(&f, &f.source.hash, true);
    let mut live = AraLive::new();
    live.insert(edit.unwrap(), live_of(f.rendered.clone(), 0, 1, 1));
    // Without the live buffer the clips play the source: not the same sound.
    let dry = common::render_guarded_in(
        &ara,
        &default_registry(),
        &options(512, 1),
        Some(f.bundle.root()),
    )
    .unwrap();
    assert!(bits(&dry) != want, "the source is not the reference");
    for (block, workers) in [(512usize, 1u16), (1, 0), (64, 2), (333, 4)] {
        let r = common::render_guarded_ara(
            &ara,
            &default_registry(),
            &options(block, workers),
            Some(f.bundle.root()),
            &live,
        )
        .unwrap();
        assert!(
            bits(&r) == want,
            "block {block}, workers {workers} differ from the plain clips"
        );
    }
}

#[test]
fn a_saved_render_bounces_the_same_bits_as_the_live_buffer() {
    let f = fixture();
    let want = plain_bits(&f, 512, 1);
    let (ara, edit) = song(&f, &f.source.hash, true);
    let mut d = Document::new(ara);
    d.apply(
        Command::Ara(AraCommand::SyncRender {
            edit: edit.unwrap(),
            render: Some(AraRender {
                asset: f.reference.hash.clone(),
                start: 0,
                frames: SOURCE_FRAMES as u64,
                generation: 0,
            }),
        }),
        &default_registry(),
    )
    .unwrap();
    let saved = common::render_guarded_in(
        d.doc(),
        &default_registry(),
        &options(64, 2),
        Some(f.bundle.root()),
    )
    .unwrap();
    assert!(bits(&saved) == want);
    let mut live = AraLive::new();
    live.insert(edit.unwrap(), live_of(f.rendered.clone(), 0, 0, 1));
    let from_live = common::render_guarded_ara(
        d.doc(),
        &default_registry(),
        &options(333, 4),
        Some(f.bundle.root()),
        &live,
    )
    .unwrap();
    assert!(bits(&from_live) == want, "the live buffer wins and agrees");
}

#[test]
fn a_live_buffer_that_starts_late_is_read_at_its_own_offset() {
    let f = fixture();
    let registry = default_registry();
    let make = |asset: &str, ara: bool| {
        let mut d = empty_song(&f, 2 * BAR);
        let id = put(&mut d, asset, 0, BAR, |x| x.source_offset = 120_000);
        let edit = ara.then(|| attach(&mut d, vec![id]));
        (d.doc().clone(), edit)
    };
    let render = |doc: &RackDoc, live: &AraLive| {
        common::render_guarded_ara(doc, &registry, &options(64, 1), Some(f.bundle.root()), live)
            .unwrap()
    };
    let (plain, _) = make(&f.reference.hash, false);
    let want = render(&plain, &AraLive::new());
    let (ara, edit) = make(&f.source.hash, true);
    // The buffer holds source frames 100 000 and on; the clip reads 120 000 .. 216 000.
    let tail: Vec<Vec<f32>> = f.rendered.iter().map(|c| c[100_000..].to_vec()).collect();
    let mut live = AraLive::new();
    live.insert(edit.unwrap(), live_of(tail, 100_000, 1, 1));
    assert!(bits(&render(&ara, &live)) == bits(&want));
    // A buffer that does not reach the clip's span is not used: the clip plays its own asset.
    let short: Vec<Vec<f32>> = f
        .rendered
        .iter()
        .map(|c| c[100_000..150_000].to_vec())
        .collect();
    let mut partial = AraLive::new();
    partial.insert(edit.unwrap(), live_of(short, 100_000, 1, 1));
    let own = render(&ara, &partial);
    let dry = render(&ara, &AraLive::new());
    assert!(bits(&own) == bits(&dry));
    assert!(bits(&own) != bits(&want));
}

#[test]
fn a_warp_job_of_an_ara_clip_reads_the_live_buffer_and_changes_with_it() {
    let f = fixture();
    let (ara, edit) = song(&f, &f.source.hash, true);
    let edit = edit.unwrap();
    let own = warp_jobs_with(&ara, &ara.ara);
    assert!(!own.is_empty());
    assert!(own.values().all(|j| j.asset == f.source.hash));
    let key_at = |revision: u64| {
        let mut live = AraLive::new();
        live.insert(edit, live_of(f.rendered.clone(), 0, 1, revision));
        let overlay = live.overlay(&ara.ara);
        let jobs = warp_jobs_with(&ara, &overlay);
        assert_eq!(jobs.len(), own.len());
        for job in jobs.values() {
            assert!(job.asset.starts_with("ara:"), "{}", job.asset);
            assert!(live.asset(&job.asset).is_some());
        }
        jobs.keys().copied().collect::<Vec<_>>()
    };
    let (one, two) = (key_at(1), key_at(2));
    assert!(one != two, "a new revision is a new warp key");
    assert!(one.iter().all(|k| !own.contains_key(k)));
    // With nothing live the overlay is the document's own data, borrowed.
    assert!(matches!(
        AraLive::new().overlay(&ara.ara),
        std::borrow::Cow::Borrowed(_)
    ));
}
