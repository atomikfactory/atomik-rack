//! The playing-source rule: an audio clip plays the saved render of its ARA edit when that covers
//! every source frame it reads, else its own asset. Every reader of a clip's audio for sound
//! goes through it: the flattening the engine plays and the warp jobs. A document without ARA is
//! untouched.

mod common;

use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_model::song::flatten_audio;
use atomik_model::{
    AraCommand, AraRender, AraSessionInfo, AudioClipContent, ClipContent, ClipId, Command,
    Document, SongCommand, WarpSettings, clip_source_span, warp_jobs,
};
use common::audio::*;
use common::song::*;
use common::*;

const SR: u32 = 48_000;

fn plugin() -> PluginRef {
    PluginRef {
        format: PluginFormat::Vst3,
        id: "ab".repeat(16),
    }
}

fn info() -> AraSessionInfo {
    AraSessionInfo {
        name: "Test ARA".into(),
        vendor: "Nobody".into(),
        version: "1.0".into(),
        url: String::new(),
        archive_id: "test.archive".into(),
    }
}

/// A document with assets 1 (480 000 frames), 2 (96 000), the render asset 3 (200 000 frames)
/// and one audio clip of asset 1 attached to an ARA edit.
fn setup() -> (atomik_device_sdk::Registry, Document, ClipId) {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    d.apply(register(3, 200_000), &reg).unwrap();
    let a = AudioClipContent {
        source_offset: 5_000,
        ..audio(1)
    };
    d.apply(add_audio_clip_with("audio-track", 0, BAR, a), &reg)
        .unwrap();
    let id = last(&d);
    d.apply(
        Command::Ara(AraCommand::Attach {
            clips: vec![id],
            plugin: plugin(),
            info: info(),
        }),
        &reg,
    )
    .unwrap();
    (reg, d, id)
}

fn render(start: u64, frames: u64) -> AraRender {
    AraRender {
        asset: hash(3),
        start,
        frames,
        generation: 0,
    }
}

fn sync(d: &mut Document, reg: &atomik_device_sdk::Registry, r: Option<AraRender>) {
    let edit = *d.doc().ara.edits.keys().next().unwrap();
    d.apply(
        Command::Ara(AraCommand::SyncRender { edit, render: r }),
        reg,
    )
    .unwrap();
}

fn regions(d: &Document) -> Vec<atomik_model::song::AudioRegion> {
    flatten_audio(
        d.doc().song.track(&key("audio-track")).unwrap(),
        &d.doc().song,
        SR,
        &d.doc().ara,
    )
}

#[test]
fn a_clip_without_a_render_plays_its_own_asset() {
    let (_, d, id) = setup();
    let r = regions(&d);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].asset, hash(1));
    assert_eq!(r[0].source_offset, 5_000);
    let c = doc_clip(d.doc(), id);
    let ClipContent::Audio(a) = &c.content else {
        panic!()
    };
    let src = d.doc().playing_source(c, a);
    assert_eq!((src.asset, src.base), (hash(1).as_str(), 0));
    assert!(!src.is_render());
}

#[test]
fn flattening_plays_the_render_that_covers_the_clip() {
    let (reg, mut d, _) = setup();
    // The clip reads source frames 5 000 .. 101 000 (one bar at 120 BPM).
    sync(&mut d, &reg, Some(render(1_000, 200_000)));
    let r = regions(&d);
    assert_eq!(r[0].asset, hash(3), "the render is what plays");
    assert_eq!(
        r[0].source_offset, 4_000,
        "source frame 5 000 sits at 4 000 in the render"
    );
    assert_eq!(r[0].frames, 96_000);
}

#[test]
fn a_render_that_does_not_cover_the_clip_is_not_played() {
    let (reg, mut d, _) = setup();
    // Ends before the clip's last source frame (101 000).
    sync(&mut d, &reg, Some(render(1_000, 99_000)));
    assert_eq!(regions(&d)[0].asset, hash(1));
    // Starts after the clip's first source frame.
    sync(&mut d, &reg, Some(render(5_001, 150_000)));
    assert_eq!(regions(&d)[0].asset, hash(1));
    // Covers exactly.
    sync(&mut d, &reg, Some(render(5_000, 96_000)));
    let r = regions(&d);
    assert_eq!(
        (r[0].asset.as_str(), r[0].source_offset),
        (hash(3).as_str(), 0)
    );
}

#[test]
fn a_reversed_clip_reads_the_render_from_the_top_of_its_span() {
    let (reg, mut d, id) = setup();
    sync(&mut d, &reg, Some(render(1_000, 200_000)));
    let c = doc_clip(d.doc(), id).clone();
    let ClipContent::Audio(mut a) = c.content else {
        panic!()
    };
    a.reverse = true;
    set_audio_content(&mut d, &reg, id, a);
    let r = regions(&d);
    assert_eq!(r[0].asset, hash(3));
    // The clip plays source frames 5 000 .. 101 000 backwards: the first frame is 100 999 of
    // the file, which is 99 999 of the render.
    assert_eq!(r[0].source_offset, 99_999);
}

#[test]
fn the_warp_job_of_an_ara_clip_reads_the_render() {
    let (reg, mut d, id) = setup();
    let c = doc_clip(d.doc(), id).clone();
    let ClipContent::Audio(mut a) = c.content else {
        panic!()
    };
    a.warp = WarpSettings {
        enabled: true,
        source_bpm: 120.0,
        ..WarpSettings::default()
    };
    set_audio_content(&mut d, &reg, id, a);
    let own = warp_jobs(d.doc());
    let own_job = own.values().next().unwrap().clone();
    assert_eq!(own_job.asset, hash(1));
    assert_eq!(own_job.knots[0].1, 5_000.0);
    sync(&mut d, &reg, Some(render(1_000, 200_000)));
    let jobs = warp_jobs(d.doc());
    let job = jobs.values().next().unwrap();
    assert_eq!(job.asset, hash(3), "the job stretches the render");
    assert_eq!(job.knots[0].1, 4_000.0);
    assert_ne!(
        jobs.keys().next(),
        own.keys().next(),
        "a new render is a new job, so the clip stretches again"
    );
    // The region carries the same job as warp_jobs lists.
    let r = regions(&d);
    assert_eq!(r[0].warp.as_ref().unwrap().key(), job.key());
}

#[test]
fn the_source_span_of_a_clip_is_what_it_reads() {
    let (_, d, id) = setup();
    let c = doc_clip(d.doc(), id);
    let ClipContent::Audio(a) = &c.content else {
        panic!()
    };
    assert_eq!(clip_source_span(&d.doc().song, SR, c, a), (5_000, 101_000));
    // A looped clip reads its first repetition again and again.
    let mut looped = c.clone();
    looped.loop_length = Some(BAR / 2);
    assert_eq!(
        clip_source_span(&d.doc().song, SR, &looped, a),
        (5_000, 53_000)
    );
}

#[test]
fn a_document_without_ara_flattens_as_before() {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    d.apply(add_audio_clip("audio-track", 0, BAR, 1), &reg)
        .unwrap();
    let r = regions(&d);
    assert_eq!(
        (r[0].asset.as_str(), r[0].source_offset),
        (hash(1).as_str(), 0)
    );
    assert!(d.doc().ara.is_empty());
}

#[test]
fn the_playing_source_follows_a_move_of_the_clip_source() {
    // Trimming the clip's start moves the source frames it reads: a render that covered the
    // whole clip still covers it, one that covered exactly the old span does not.
    let (reg, mut d, id) = setup();
    sync(&mut d, &reg, Some(render(5_000, 96_000)));
    assert_eq!(regions(&d)[0].asset, hash(3));
    let c = doc_clip(d.doc(), id).clone();
    d.apply(
        sc(SongCommand::SetClipGeometry {
            id,
            start: c.start,
            length: c.length + BAR,
            offset: c.offset,
            loop_length: None,
            muted: false,
            merge: None,
        }),
        &reg,
    )
    .unwrap();
    assert_eq!(
        regions(&d)[0].asset,
        hash(1),
        "the longer clip reads past the render"
    );
}
