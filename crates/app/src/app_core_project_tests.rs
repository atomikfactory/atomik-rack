//! File > Import Song from Another DAW in the app core: the worker reads the song, stores its recordings,
//! and one undo step adds the tracks, clips, tempo, meter and loop.
//!
//! The test songs are not in the repository (they are made in Reason). Set
//! `ATOMIK_REASON_FIXTURES` to their folder to run these; without it they check nothing.

use super::*;
use crate::sink::RecordingSink;
use atomik_model::{ClipContent, empty_doc};

const BAR: i64 = 4 * atomik_core::PPQ;

fn fixture(name: &str) -> Option<PathBuf> {
    std::env::var_os("ATOMIK_REASON_FIXTURES").map(|d| PathBuf::from(d).join(name))
}

fn core() -> AppCore<RecordingSink> {
    AppCore::with_doc(RecordingSink::new(), empty_doc(), None)
}

fn track_named<'a>(c: &'a AppCore<RecordingSink>, name: &str) -> &'a atomik_model::song::Track {
    c.doc()
        .song
        .tracks
        .iter()
        .find(|t| c.doc().device(&t.device).is_some_and(|d| d.name == name))
        .unwrap_or_else(|| panic!("no track {name}"))
}

#[test]
fn notes_tempo_meter_and_loop_come_in_one_undo_step() {
    let Some(path) = fixture("03-tempo.reason") else {
        return;
    };
    let mut c = core();
    let before = c.doc().clone();
    c.import_project(path);
    c.wait_background();
    let doc = c.doc();
    let sub = track_named(&c, "SubTractor 1");
    assert_eq!(
        doc.device(&sub.device).unwrap().type_id,
        "atomik.poly-synth"
    );
    let clips = &sub.lanes[0].clips;
    assert_eq!(clips.len(), 2);
    assert_eq!((clips[1].start, clips[1].length), (2 * BAR, 2 * BAR));
    let ClipContent::Notes(n) = &clips[0].content else {
        panic!("notes")
    };
    assert_eq!(n.len(), 4);
    assert_eq!(doc.song.tempo[0].bpm, 120.0);
    assert!(doc.song.tempo.iter().any(|t| t.ramp));
    assert_eq!(
        doc.song.meter.last().map(|m| (m.bar, m.num, m.den)),
        Some((8, 3, 4))
    );
    assert_eq!(doc.song.loop_range, (BAR, 3 * BAR));
    c.undo();
    assert_eq!(c.doc().song, before.song);
}

#[test]
fn audio_clips_play_the_songs_recordings() {
    let Some(path) = fixture("04-audio.reason") else {
        return;
    };
    let mut c = core();
    c.import_project(path);
    c.wait_background();
    let doc = c.doc();
    let t = track_named(&c, "Audio Track 1");
    let clips = &t.lanes[0].clips;
    assert_eq!(clips.len(), 2);
    assert_eq!((clips[0].start, clips[1].start), (BAR, 4 * BAR));
    let ClipContent::Audio(a) = &clips[0].content else {
        panic!("audio")
    };
    let meta = doc
        .assets
        .get(&a.asset)
        .expect("the recording is registered");
    assert_eq!(meta.channels, 2);
    assert_eq!(meta.sample_rate, doc.sample_rate);
}

#[test]
fn a_file_that_is_not_a_reason_song_is_refused() {
    let dir = std::env::temp_dir().join(format!("atomik-project-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("not.reason");
    std::fs::write(&path, b"FORM nothing").unwrap();
    let mut c = core();
    let before = c.doc().clone();
    c.import_project(path);
    c.wait_background();
    assert_eq!(c.doc(), &before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A full production song (`ATOMIK_REASON_SONG` = its path) imports whole: every track with
/// clips, every audio clip on a registered recording.
#[test]
fn a_full_song_imports() {
    let Some(path) = std::env::var_os("ATOMIK_REASON_SONG") else {
        return;
    };
    let mut c = core();
    c.import_project(PathBuf::from(path));
    c.wait_background();
    let doc = c.doc();
    let (mut notes, mut audio) = (0, 0);
    for t in &doc.song.tracks {
        for lane in &t.lanes {
            for clip in &lane.clips {
                match &clip.content {
                    ClipContent::Notes(_) => notes += 1,
                    ClipContent::Audio(a) => {
                        assert!(doc.assets.contains_key(&a.asset));
                        audio += 1;
                    }
                    ClipContent::Automation(_) => {}
                }
            }
        }
    }
    eprintln!(
        "tracks {} note clips {notes} audio clips {audio} assets {}",
        doc.song.tracks.len(),
        doc.assets.len()
    );
    assert!(notes > 100 && audio > 200);
}
