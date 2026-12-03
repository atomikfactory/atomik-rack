//! Bounces of stacked audio lanes: a track with one lane renders the bits it always did, the
//! lanes of a track are added into its channel before the strip, a muted lane or a lane left out
//! by a solo is not heard, and the bounce does not depend on the block size or the workers.
//!
//! The assets are constants, so the sum of the lanes is a sum of constants and the console's
//! gain (the **calibration bounce**) is the only factor between the lanes and the output.
#![allow(clippy::needless_range_loop)] // Justification: sample-index loops read clearer than zipped iterators in these checks.

atomik_testkit::install_alloc_guard!();

mod common;

use atomik_audio_file::{AudioData, Bundle};
use atomik_core::PPQ;
use atomik_model::{
    AssetMeta, AudioClipContent, Clip, ClipContent, ClipId, Command, DeviceKey, Document, RackDoc,
    SongCommand,
};
use atomik_render::project::ProjectOptions;
use atomik_render::{Rendered, default_registry};
use std::num::NonZeroUsize;
use std::path::PathBuf;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "atomik-render-lanes-{tag}-{}-{n}",
            std::process::id()
        ));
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

fn constant(value: f32, frames: usize) -> AudioData {
    AudioData::new(48_000, vec![vec![value; frames], vec![value; frames]]).unwrap()
}

struct Song {
    doc: RackDoc,
    bundle: Bundle,
    _dir: TempDir,
}

fn device() -> DeviceKey {
    DeviceKey("audio-track".into())
}

/// An audio track over two constant assets: `a` (0.25) and `b` (0.5), one clip each from the
/// start for `frames` frames, `a` on lane 0 and `b` on a second lane when `two` is set.
fn song(tag: &str, two: bool, frames: usize) -> Song {
    let dir = TempDir::new(tag);
    let mut bundle = Bundle::create(&dir.0.join("song")).unwrap();
    let registry = default_registry();
    let mut d = Document::new(atomik_model::empty_doc());
    let mut hashes = Vec::new();
    for (value, name) in [(0.25f32, "a.wav"), (0.5, "b.wav")] {
        let info = bundle
            .add_recording(&constant(value, frames), name)
            .unwrap();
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
            &registry,
        )
        .unwrap();
        hashes.push(info.hash);
    }
    d.apply(
        Command::Song(SongCommand::AddAudioTrack { name: None }),
        &registry,
    )
    .unwrap();
    d.apply(Command::Song(SongCommand::SetSongEnd(4 * PPQ)), &registry)
        .unwrap();
    let clip = |hash: &str| Clip {
        id: ClipId(0),
        start: 0,
        length: 2 * PPQ,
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
        content: ClipContent::Audio(AudioClipContent::new(hash, 0)),
    };
    d.apply(
        Command::Song(SongCommand::AddClip {
            device: device(),
            lane: 0,
            clip: clip(&hashes[0]),
        }),
        &registry,
    )
    .unwrap();
    if two {
        d.apply(
            Command::Song(SongCommand::AddNoteLane {
                device: device(),
                name: None,
            }),
            &registry,
        )
        .unwrap();
        d.apply(
            Command::Song(SongCommand::AddClip {
                device: device(),
                lane: 1,
                clip: clip(&hashes[1]),
            }),
            &registry,
        )
        .unwrap();
    }
    Song {
        doc: d.doc().clone(),
        bundle,
        _dir: dir,
    }
}

fn render(s: &Song, block: usize, workers: u16) -> Rendered {
    common::render_guarded_in(
        &s.doc,
        &default_registry(),
        &ProjectOptions {
            host_block: NonZeroUsize::new(block).unwrap(),
            workers,
            loop_count: None,
        },
        Some(s.bundle.root()),
    )
    .unwrap()
}

fn bits(r: &Rendered) -> Vec<u32> {
    r.channels.iter().flatten().map(|x| x.to_bits()).collect()
}

fn mute_lane(s: &mut Song, lane: usize) {
    let mut d = Document::new(s.doc.clone());
    d.apply(
        Command::Song(SongCommand::SetLaneMuted {
            device: device(),
            lane,
            muted: true,
        }),
        &default_registry(),
    )
    .unwrap();
    s.doc = d.doc().clone();
}

fn level(r: &Rendered, frame: usize) -> f32 {
    r.channels[0][frame]
}

#[test]
fn a_track_with_two_lanes_renders_the_sum_of_the_lanes_alone() {
    // Lane 0 alone: the calibration (the console's gain times 0.25).
    let mut only_a = song("a", true, 96_000);
    mute_lane(&mut only_a, 1);
    let a = level(&render(&only_a, 512, 0), 20_000);
    let mut only_b = song("b", true, 96_000);
    mute_lane(&mut only_b, 0);
    let b = level(&render(&only_b, 512, 0), 20_000);
    assert!(a.abs() > 0.01 && b.abs() > a.abs(), "{a} {b}");
    // Both lanes: the strip sees their sum. The console is linear here, so the output is too.
    let both = render(&song("ab", true, 96_000), 512, 0);
    assert!(
        (level(&both, 20_000) - (a + b)).abs() < 1e-6,
        "{} vs {}",
        level(&both, 20_000),
        a + b
    );
    // After the clips' end (2 beats = 48 000 frames) nothing plays on either lane.
    assert!(level(&both, 70_000).abs() < 1e-6);
}

#[test]
fn the_bounce_of_stacked_lanes_does_not_depend_on_the_block_size_or_the_workers() {
    let s = song("det", true, 96_000);
    let reference = bits(&render(&s, 512, 0));
    for (block, workers) in [(64, 0), (128, 2), (480, 3), (1024, 0)] {
        assert_eq!(
            bits(&render(&s, block, workers)),
            reference,
            "{block} x {workers}"
        );
    }
}

#[test]
fn a_one_lane_track_renders_bit_for_bit_as_before_a_second_lane_is_added_and_removed() {
    // The same track with a lane added and taken away again has the saved project of the track
    // without it, and renders the same bits.
    let plain = song("plain", false, 96_000);
    let mut stacked = song("again", true, 96_000);
    let mut d = Document::new(stacked.doc.clone());
    d.apply(
        Command::Song(SongCommand::RemoveNoteLane {
            device: device(),
            lane: 1,
        }),
        &default_registry(),
    )
    .unwrap();
    stacked.doc = d.doc().clone();
    assert_eq!(stacked.doc.song.tracks[0].lanes.len(), 1);
    assert_eq!(
        bits(&render(&plain, 512, 0)),
        bits(&render(&stacked, 512, 0))
    );
}

#[test]
fn a_muted_lane_and_a_lane_left_out_by_a_solo_are_not_heard() {
    let mut muted = song("m", true, 96_000);
    mute_lane(&mut muted, 0);
    let lane1 = song("solo", true, 96_000);
    let mut d = Document::new(lane1.doc.clone());
    d.apply(
        Command::Song(SongCommand::SetLaneSolo {
            device: device(),
            lane: 1,
            solo: true,
        }),
        &default_registry(),
    )
    .unwrap();
    let soloed = Song {
        doc: d.doc().clone(),
        bundle: lane1.bundle,
        _dir: lane1._dir,
    };
    assert_eq!(
        bits(&render(&muted, 512, 0)),
        bits(&render(&soloed, 512, 0))
    );
    assert!(matches!(
        soloed.doc.song.tracks[0].lanes[1].kind,
        atomik_model::LaneKind::Audio
    ));
}
