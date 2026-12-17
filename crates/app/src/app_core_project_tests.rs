//! File > Import Song from Another DAW in the app core: the worker reads the song, the dialog
//! offers its tracks, and on Import one undo step adds the chosen tracks, clips, tempo, meter and
//! loop.
//!
//! The Reason test songs are not in the repository (they are made in Reason). Set
//! `ATOMIK_REASON_FIXTURES` to their folder to run those; without it they check nothing. The
//! DAWproject songs are built in code (`atomik_interchange::testing`) and always run.

use super::*;
use crate::sink::RecordingSink;
use atomik_model::{ClipContent, empty_doc};
use atomik_ui::ProjectDialogChoice as Choice;

const BAR: i64 = 4 * atomik_core::PPQ;
const BEAT: i64 = atomik_core::PPQ;

fn fixture(name: &str) -> Option<PathBuf> {
    std::env::var_os("ATOMIK_REASON_FIXTURES").map(|d| PathBuf::from(d).join(name))
}

fn core() -> AppCore<RecordingSink> {
    AppCore::with_doc(RecordingSink::new(), empty_doc(), None)
}

/// Reads `path` and opens the dialog.
fn open(c: &mut AppCore<RecordingSink>, path: PathBuf) {
    c.import_project(path);
    c.wait_background();
    assert!(c.project_dialog().is_some(), "the dialog opens");
}

/// Presses Import and waits for the import.
fn import(c: &mut AppCore<RecordingSink>) {
    c.project_dialog_choice(Choice::Import);
    c.wait_background();
    assert!(c.project_dialog().is_none());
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
    open(&mut c, path);
    let dialog = c.project_dialog().unwrap();
    assert_eq!(dialog.tracks.len(), 1);
    assert_eq!(dialog.tracks[0].name, "SubTractor 1");
    assert_eq!(
        dialog.tracks[0].instrument,
        c.registry().descriptor("atomik.poly-synth").unwrap().name
    );
    assert!(
        c.doc().song.tracks.is_empty(),
        "nothing changes before Import"
    );
    import(&mut c);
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
    open(&mut c, path);
    import(&mut c);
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
fn the_dialog_leaves_tracks_out_changes_instruments_and_keeps_the_tempo() {
    let Some(path) = fixture("08-vst3.reason") else {
        return;
    };
    let mut c = core();
    let before = c.doc().clone();
    open(&mut c, path);
    let names: Vec<String> = c
        .project_dialog()
        .unwrap()
        .tracks
        .iter()
        .map(|t| t.name.clone())
        .collect();
    let sub = names.iter().position(|n| n == "SubTractor 1").unwrap();
    let audio = names.iter().position(|n| n == "Audio Track 1").unwrap();
    c.project_dialog_choice(Choice::ToggleTrack(audio));
    c.project_dialog_choice(Choice::NextInstrument(sub));
    c.project_dialog_choice(Choice::ToggleSongSettings);
    import(&mut c);
    let doc = c.doc();
    assert!(
        doc.song
            .tracks
            .iter()
            .all(|t| doc.device(&t.device).unwrap().name != "Audio Track 1")
    );
    let t = track_named(&c, "SubTractor 1");
    assert_eq!(
        doc.device(&t.device).unwrap().type_id,
        "atomik.wavetable-synth"
    );
    assert_eq!(doc.song.tempo, before.song.tempo, "the tempo stays");
    assert_eq!(doc.song.meter, before.song.meter);
}

#[test]
fn cancel_imports_nothing() {
    let Some(path) = fixture("02-notes.reason") else {
        return;
    };
    let mut c = core();
    let before = c.doc().clone();
    open(&mut c, path);
    c.project_dialog_choice(Choice::Cancel);
    c.wait_background();
    assert!(c.project_dialog().is_none());
    assert_eq!(c.doc(), &before);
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
    assert!(c.project_dialog().is_none());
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
    open(&mut c, PathBuf::from(path));
    import(&mut c);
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
    assert!(notes > 0 && audio > 0);
}

/// The state blob made from a song's `.vstpreset` is the one the VST3 host itself makes.
#[test]
fn a_vst3_state_matches_the_host_layout() {
    const CLASS: &str = "56534558667350736572756d20320000";
    let blob = crate::app_core::project::vst3_state(b"component", b"controller");
    let preset = atomik_plugin_vst3::vstpreset_from_state(CLASS, &blob).unwrap();
    assert_eq!(
        atomik_plugin_vst3::state_from_vstpreset(CLASS, &preset).unwrap(),
        blob
    );
    let (comp, cont) = atomik_interchange::vstpreset::sections(&preset, CLASS).unwrap();
    assert_eq!(crate::app_core::project::vst3_state(&comp, &cont), blob);
}

/// A track whose plugin is not installed gets a built-in instrument, and the dialog says which
/// plugins are missing.
#[test]
fn a_plugin_that_is_not_installed_falls_back_and_is_named() {
    let Some(path) = fixture("08-vst3.reason") else {
        return;
    };
    let mut c = core();
    open(&mut c, path);
    let dialog = c.project_dialog().unwrap();
    let serum = dialog
        .tracks
        .iter()
        .find(|t| t.source == "Serum 2")
        .expect("the Serum track");
    assert_eq!(
        serum.instrument,
        c.registry().descriptor("atomik.poly-synth").unwrap().name
    );
    assert!(
        dialog.left_out[0].contains("not installed") && dialog.left_out[0].contains("Serum 2"),
        "{:?}",
        dialog.left_out
    );
}

/// A temporary folder for the test files of one test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atomik-dawp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The sample DAWproject song written to `dir`.
fn sample_dawproject(dir: &Path) -> PathBuf {
    let path = dir.join("song.dawproject");
    std::fs::write(&path, atomik_interchange::testing::sample_dawproject()).unwrap();
    path
}

/// A DAWproject song goes through the same dialog and one undo step as a Reason song: tracks
/// with their notes, an audio track with its embedded recording, the tempo ramp, the meter.
#[test]
fn a_dawproject_song_imports_in_one_undo_step() {
    let dir = temp_dir("import");
    let path = sample_dawproject(&dir);
    let mut c = core();
    let before = c.doc().clone();
    open(&mut c, path);
    let dialog = c.project_dialog().unwrap();
    let names: Vec<&str> = dialog.tracks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Lead", "Pads", "Drums"]);
    assert_eq!(dialog.tracks[0].source, "Serum 2");
    assert!(dialog.tracks[2].audio);
    // The plugin is not installed here: said, and a built-in instrument plays the track. What
    // the song cannot bring is listed, with the built-in device the reader could not know.
    let left = dialog.left_out.join("\n");
    assert!(
        left.contains("not installed") && left.contains("Serum 2"),
        "{left}"
    );
    assert!(
        left.contains("Polymer") && left.contains("Reverb"),
        "{left}"
    );
    assert!(
        c.doc().song.tracks.is_empty(),
        "nothing changes before Import"
    );
    import(&mut c);
    let doc = c.doc();
    assert_eq!(doc.song.tracks.len(), 3);
    let lead = track_named(&c, "Lead");
    let clips = &lead.lanes[0].clips;
    assert_eq!(clips.len(), 2);
    assert_eq!((clips[1].start, clips[1].length), (8 * BEAT, 8 * BEAT));
    let ClipContent::Notes(n) = &clips[0].content else {
        panic!("notes")
    };
    assert_eq!(n.len(), 3);
    let ClipContent::Notes(looped) = &clips[1].content else {
        panic!("notes")
    };
    assert_eq!(looped.len(), 4, "the loop is repeated to fill the clip");
    let drums = track_named(&c, "Drums");
    let ClipContent::Audio(a) = &drums.lanes[0].clips[0].content else {
        panic!("audio")
    };
    assert_eq!(
        (
            drums.lanes[0].clips[0].start,
            drums.lanes[0].clips[0].length
        ),
        (4 * BEAT, 2 * BEAT)
    );
    assert_eq!(a.source_offset, 0);
    let meta = doc
        .assets
        .get(&a.asset)
        .expect("the embedded audio is registered");
    assert_eq!(meta.sample_rate, doc.sample_rate);
    assert!(meta.frames > 0);
    assert!(doc.song.tempo.iter().any(|t| t.ramp));
    assert_eq!(
        doc.song.meter.last().map(|m| (m.bar, m.num, m.den)),
        Some((8, 3, 4))
    );
    c.undo();
    assert_eq!(c.doc().song, before.song);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A track left out in the dialog stays out, and keeping the song's own tempo leaves it alone.
#[test]
fn a_dawproject_track_can_be_left_out() {
    let dir = temp_dir("leave-out");
    let path = sample_dawproject(&dir);
    let mut c = core();
    let before_tempo = c.doc().song.tempo.clone();
    open(&mut c, path);
    c.project_dialog_choice(Choice::ToggleTrack(1));
    c.project_dialog_choice(Choice::ToggleSongSettings);
    import(&mut c);
    let names: Vec<String> = c
        .doc()
        .song
        .tracks
        .iter()
        .filter_map(|t| c.doc().device(&t.device).map(|d| d.name.clone()))
        .collect();
    assert_eq!(names, ["Lead", "Drums"]);
    assert_eq!(c.doc().song.tempo, before_tempo);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `.dawproject` file that is damaged is refused and changes nothing.
#[test]
fn a_damaged_dawproject_is_refused() {
    let dir = temp_dir("damaged");
    let good = atomik_interchange::testing::sample_dawproject();
    for (name, bytes) in [
        ("empty.dawproject", Vec::new()),
        ("text.dawproject", b"not a zip".to_vec()),
        ("cut.dawproject", good[..good.len() / 2].to_vec()),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        let mut c = core();
        let before = c.doc().clone();
        c.import_project(path);
        c.wait_background();
        assert!(c.project_dialog().is_none(), "{name}");
        assert_eq!(c.doc(), &before, "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
