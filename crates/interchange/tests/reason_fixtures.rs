//! The Reason reader against real songs, when they are on this machine.
//!
//! The songs are not in the repository (they are large and made in Reason). Set
//! `ATOMIK_REASON_FIXTURES` to the folder of the test songs (`00-empty.reason` ...
//! `10-sampler.reason`) to run these; without it they pass without checking anything.

use atomik_interchange::PPQ;
use atomik_interchange::reason::{Limits, MeterChange, ReasonFile, TempoChange};
use std::path::PathBuf;

fn fixture(name: &str) -> Option<ReasonFile> {
    let dir = std::env::var_os("ATOMIK_REASON_FIXTURES")?;
    let path = PathBuf::from(dir).join(name);
    Some(ReasonFile::open(&path, Limits::default()).expect(name))
}

const BAR: i64 = 4 * PPQ;

#[test]
fn notes_song() {
    let Some(f) = fixture("02-notes.reason") else {
        return;
    };
    let s = &f.song;
    assert_eq!(s.version, "14.1.0");
    let sub = s
        .tracks
        .iter()
        .find(|t| s.device(t.device).is_some_and(|d| d.name == "SubTractor 1"))
        .expect("SubTractor track");
    assert_eq!(sub.note_clips.len(), 2);
    let c = &sub.note_clips[0];
    assert_eq!((c.start, c.length), (0, 2 * BAR));
    let v: Vec<u8> = c.notes.iter().map(|n| n.velocity).collect();
    assert_eq!(v, [100, 64, 127, 1]);
    assert_eq!(sub.note_clips[1].start, 2 * BAR);
}

#[test]
fn tempo_meter_and_loop() {
    let Some(f) = fixture("03-tempo.reason") else {
        return;
    };
    let s = &f.song;
    assert_eq!(s.loop_range, (BAR, 3 * BAR));
    let map = s.tempo_map(20.0, 999.0);
    assert_eq!(
        map[0],
        TempoChange {
            tick: 0,
            bpm: 120.0,
            ramp: false
        }
    );
    assert_eq!(
        map[1],
        TempoChange {
            tick: 2 * BAR,
            bpm: 140.0,
            ramp: false
        }
    );
    assert!(map[2].ramp);
    assert_eq!(map.last().map(|c| c.bpm), Some(100.0));
    let mut w = Vec::new();
    let meter = s.meter_map(&mut w);
    assert_eq!(
        meter.last(),
        Some(&MeterChange {
            bar: 8,
            num: 3,
            den: 4
        })
    );
}

#[test]
fn audio_clips_find_their_audio() {
    let Some(mut f) = fixture("04-audio.reason") else {
        return;
    };
    let s = f.song.clone();
    let t = s
        .tracks
        .iter()
        .find(|t| !t.audio_clips.is_empty())
        .expect("audio track");
    assert_eq!(t.audio_clips.len(), 2);
    assert_eq!(t.audio_clips[0].start, BAR);
    assert_eq!(t.audio_clips[1].start, 4 * BAR);
    let rec = &t.recordings[0];
    assert_eq!(t.audio_clips[0].recording, Some(0));
    assert_eq!(rec.name, t.audio_clips[0].recording_name);
    assert_eq!(t.audio_clips[0].offset, 0);
    let blob = rec.blob.expect("the audio is in the song");
    assert_eq!(
        (
            s.blobs[blob].channels,
            s.blobs[blob].sample_rate,
            s.blobs[blob].frames
        ),
        (2, 44_100, 7296)
    );
    let audio = f.read_audio(blob).unwrap();
    assert_eq!(audio.len(), 2);
    assert_eq!(audio[0].len(), 7296);
    assert!(audio[0].iter().any(|&x| x != 0.0));
}

#[test]
fn a_vst3_device_keeps_its_class_and_preset() {
    let Some(f) = fixture("08-vst3.reason") else {
        return;
    };
    let serum = f
        .song
        .devices
        .iter()
        .find(|d| d.name == "Serum 2 1")
        .expect("the Serum device");
    assert_eq!(
        serum.vst3_class().as_deref(),
        Some("56534558667350736572756d20320000")
    );
    let preset = serum.vst3_preset.as_ref().expect("its state");
    assert_eq!(&preset[..4], b"VST3");
}

#[test]
fn blocks_are_counted_not_imported() {
    let Some(f) = fixture("09-blocks.reason") else {
        return;
    };
    let blocks: usize = f.song.tracks.iter().map(|t| t.block_clips).sum();
    assert!(blocks >= 1);
}

#[test]
fn every_fixture_reads() {
    let Some(dir) = std::env::var_os("ATOMIK_REASON_FIXTURES") else {
        return;
    };
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "reason") {
            let f = ReasonFile::open(&p, Limits::default())
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            assert!(!f.song.devices.is_empty(), "{}", p.display());
        }
    }
}

/// A full production song (`ATOMIK_REASON_SONG` = its path): every clip and recording reads.
#[test]
fn a_full_song() {
    let Some(path) = std::env::var_os("ATOMIK_REASON_SONG") else {
        return;
    };
    let mut f = ReasonFile::open(std::path::Path::new(&path), Limits::default()).unwrap();
    let s = f.song.clone();
    let notes: usize = s.tracks.iter().map(|t| t.note_clips.len()).sum();
    let audio: usize = s.tracks.iter().map(|t| t.audio_clips.len()).sum();
    let unresolved = s
        .tracks
        .iter()
        .flat_map(|t| &t.recordings)
        .filter(|r| r.blob.is_none())
        .count();
    eprintln!(
        "tracks {} note clips {notes} audio clips {audio} blobs {}",
        s.tracks.len(),
        s.blobs.len()
    );
    assert!(notes > 0 && audio > 0);
    assert_eq!(unresolved, 0);
    for t in &s.tracks {
        for c in &t.audio_clips {
            let r = c
                .recording
                .unwrap_or_else(|| panic!("a clip at {} has no recording", c.start));
            assert!(t.recordings[r].blob.is_some());
        }
    }
    // The kick slices all play from four bars into their bounce.
    if let Some(kick) = s
        .tracks
        .iter()
        .find(|t| s.device(t.device).is_some_and(|d| d.name == "Kick Main"))
    {
        assert!(kick.audio_clips.iter().any(|c| c.offset == 4 * BAR));
    }
    for t in &s.tracks {
        let d = s.device(t.device);
        eprintln!(
            "track {:?} ({:?}) notes {} audio {} vst3 {:?} preset {}",
            d.map(|d| d.name.as_str()),
            d.map(|d| d.type_name.as_str()),
            t.note_clips.len(),
            t.audio_clips.len(),
            d.and_then(|d| d.vst3_class()),
            d.and_then(|d| d.vst3_preset.as_ref()).map_or(0, Vec::len)
        );
    }
    let first = s.blobs.iter().position(|b| b.frames < 1_000_000).unwrap();
    assert_eq!(
        f.read_audio(first).unwrap()[0].len() as u64,
        s.blobs[first].frames
    );
}
