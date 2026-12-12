//! Audio in the app core: bundles, save/open, import, peaks, engine assets.
//! All fixtures are procedural and live in temporary folders.

use super::*;
use crate::app_core::{Pane, engine_config};
use crate::audio_import::DECODED_WHOLE;
use crate::sink::{RecordingSink, SinkCall};
use atomik_audio_file::{AudioData, content_hash, write_wav_f32};
use atomik_core::PPQ;
use atomik_engine::{Graph, SongInput};
use atomik_model::{ClipContent, empty_doc};
use atomik_ui::ImportTarget;

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("atomik-app-audio-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn core() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), empty_doc(), None);
    c.sink_mut().take();
    c
}

/// A mono ramp file of `frames` frames at `rate` (each frame count and `seed` gives a
/// distinct asset).
fn wav(dir: &Tmp, name: &str, frames: usize, rate: u32, seed: f32) -> PathBuf {
    let data: Vec<f32> = (0..frames)
        .map(|i| (i as f32 / frames as f32) * seed)
        .collect();
    let path = dir.path(name);
    write_wav_f32(&path, &AudioData::new(rate, vec![data]).unwrap()).unwrap();
    path
}

fn last_song(c: &mut AppCore<RecordingSink>) -> SongInput {
    let calls = c.sink_mut().take();
    calls
        .into_iter()
        .rev()
        .find_map(|call| match call {
            SinkCall::Song(input) => Some(input),
            _ => None,
        })
        .expect("a song was submitted")
}

fn audio_clips(c: &AppCore<RecordingSink>) -> Vec<(String, i64, i64, String)> {
    let mut out = Vec::new();
    for t in &c.doc().song.tracks {
        for lane in &t.lanes {
            for clip in &lane.clips {
                if let ClipContent::Audio(a) = &clip.content {
                    out.push((t.device.0.clone(), clip.start, clip.length, a.asset.clone()));
                }
            }
        }
    }
    out
}

fn import(c: &mut AppCore<RecordingSink>, paths: &[PathBuf], target: ImportTarget, tick: i64) {
    c.import_audio(paths.to_vec(), target, tick);
    c.wait_background();
}

// ------------------------------------------------------------------ import

#[test]
fn new_track_imports_name_each_track_after_its_file_and_place_clips_at_the_tick() {
    let t = Tmp::new("newtracks");
    let kick = wav(&t, "kick.wav", 48_000, 48_000, 1.0);
    let snare = wav(&t, "snare.wav", 24_000, 48_000, 0.5);
    let mut c = core();
    c.sink_mut().take();
    import(&mut c, &[kick, snare], ImportTarget::NewTracks, 4 * PPQ);
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    crate::sink::assert_new_devices_routed(&c.sink_mut().take());
    let names: Vec<&str> = c
        .doc()
        .song
        .tracks
        .iter()
        .map(|t| c.doc().device(&t.device).unwrap().name.as_str())
        .collect();
    assert_eq!(names, ["kick", "snare"]);
    let clips = audio_clips(&c);
    assert_eq!(clips.len(), 2);
    // 1 s and 0.5 s at 120 BPM: two beats and one beat.
    assert_eq!((clips[0].1, clips[0].2), (4 * PPQ, 2 * PPQ));
    assert_eq!((clips[1].1, clips[1].2), (4 * PPQ, PPQ));
    assert_eq!(c.doc().assets.len(), 2);
    assert_eq!(c.doc().assets[&clips[0].3].original_name, "kick.wav");
}

#[test]
fn existing_track_imports_follow_one_another_in_path_order() {
    let t = Tmp::new("existing");
    let a = wav(&t, "a.wav", 48_000, 48_000, 1.0);
    let b = wav(&t, "b.wav", 24_000, 48_000, 0.5);
    let d = wav(&t, "d.wav", 12_000, 48_000, 0.25);
    let mut c = core();
    import(&mut c, std::slice::from_ref(&a), ImportTarget::NewTracks, 0);
    let track = c.doc().song.tracks[0].device.clone();
    let before = audio_clips(&c).len();
    import(
        &mut c,
        &[b, d, a],
        ImportTarget::ExistingTrack(track.clone()),
        PPQ,
    );
    let clips = audio_clips(&c);
    assert_eq!(clips.len(), before + 3);
    let new: Vec<(i64, i64)> = clips[before..].iter().map(|x| (x.1, x.2)).collect();
    assert_eq!(
        new,
        [(PPQ, PPQ), (2 * PPQ, PPQ / 2), (2 * PPQ + PPQ / 2, 2 * PPQ)]
    );
    assert!(clips[before..].iter().all(|x| x.0 == track.0));
}

#[test]
fn an_import_onto_an_existing_track_lands_on_its_selected_audio_lane() {
    let t = Tmp::new("lane");
    let a = wav(&t, "a.wav", 48_000, 48_000, 1.0);
    let b = wav(&t, "b.wav", 24_000, 48_000, 0.5);
    let mut c = core();
    import(&mut c, std::slice::from_ref(&a), ImportTarget::NewTracks, 0);
    let track = c.doc().song.tracks[0].device.clone();
    // No lane picked, or a one-lane track: lane 0, as always.
    import(
        &mut c,
        std::slice::from_ref(&b),
        ImportTarget::ExistingTrack(track.clone()),
        PPQ,
    );
    assert_eq!(c.doc().song.tracks[0].lanes[0].clips.len(), 2);
    // With a second lane picked the file goes there, in one undo step.
    c.apply_command(Command::Song(SongCommand::AddNoteLane {
        device: track.clone(),
        name: None,
    }))
    .unwrap();
    c.arrangement_mut().set_selected_lane(&track, 1);
    import(
        &mut c,
        &[b],
        ImportTarget::ExistingTrack(track.clone()),
        2 * PPQ,
    );
    let lanes = &c.doc().song.tracks[0].lanes;
    assert_eq!((lanes[0].clips.len(), lanes[1].clips.len()), (2, 1));
    assert!(c.undo());
    assert_eq!(c.doc().song.tracks[0].lanes[1].clips.len(), 0);
}

#[test]
fn a_drop_of_several_files_on_one_track_is_one_undo_step() {
    let t = Tmp::new("one-step");
    let a = wav(&t, "a.wav", 48_000, 48_000, 1.0);
    let b = wav(&t, "b.wav", 24_000, 48_000, 0.5);
    let d = wav(&t, "d.wav", 12_000, 48_000, 0.25);
    let mut c = core();
    import(&mut c, std::slice::from_ref(&a), ImportTarget::NewTracks, 0);
    let track = c.doc().song.tracks[0].device.clone();
    import(&mut c, &[b, d, a], ImportTarget::ExistingTrack(track), PPQ);
    assert_eq!(audio_clips(&c).len(), 4);
    assert!(c.undo());
    assert_eq!(audio_clips(&c).len(), 1, "the whole drop went in one step");
    assert!(c.redo());
    assert_eq!(audio_clips(&c).len(), 4);
}

#[test]
fn clip_lengths_are_rounded_up_to_whole_ticks() {
    let t = Tmp::new("round");
    // 100 001 frames at 120 BPM and 48 kHz need 64 001 ticks.
    let f = wav(&t, "odd.wav", 100_001, 48_000, 1.0);
    let mut c = core();
    import(&mut c, &[f], ImportTarget::NewTracks, 0);
    assert_eq!(audio_clips(&c)[0].2, 64_001);
}

#[test]
fn a_failing_file_is_reported_by_name_and_the_others_still_import() {
    let t = Tmp::new("errors");
    let good1 = wav(&t, "good1.wav", 4_800, 48_000, 1.0);
    let junk = t.path("junk.wav");
    std::fs::write(&junk, b"this is not audio").unwrap();
    let gone = t.path("gone.flac");
    let text = t.path("notes.txt");
    std::fs::write(&text, b"hello").unwrap();
    let good2 = wav(&t, "good2.wav", 9_600, 48_000, 0.5);
    let mut c = core();
    import(
        &mut c,
        &[good1, junk, gone, text, good2],
        ImportTarget::NewTracks,
        0,
    );
    assert_eq!(audio_clips(&c).len(), 2);
    let message = c
        .last_rejection()
        .expect("the failures are reported")
        .to_owned();
    for name in ["junk.wav", "gone.flac", "notes.txt"] {
        assert!(message.contains(name), "{message}");
    }
    assert!(!message.contains("good1.wav"));
}

#[test]
fn imports_run_off_the_ui_thread_and_apply_when_polled() {
    let t = Tmp::new("async");
    let f = wav(&t, "a.wav", 48_000, 48_000, 1.0);
    let mut c = core();
    c.import_audio(vec![f], ImportTarget::NewTracks, 0);
    assert!(c.is_busy());
    assert_eq!(
        c.import_progress().as_deref(),
        Some("importing audio 0/1"),
        "nothing applied yet: the call returned at once"
    );
    assert!(c.doc().assets.is_empty());
    c.wait_background();
    assert!(!c.is_busy());
    assert!(c.import_progress().is_none());
    assert_eq!(c.doc().assets.len(), 1);
}

#[test]
fn a_different_sample_rate_is_converted_to_the_session_rate() {
    let t = Tmp::new("rate");
    let f = wav(&t, "cd.wav", 44_100, 44_100, 1.0);
    let mut c = core();
    import(&mut c, &[f], ImportTarget::NewTracks, 0);
    let meta = c.doc().assets.values().next().unwrap();
    assert_eq!(meta.sample_rate, 48_000);
    assert!((meta.frames as i64 - 48_000).abs() <= 2, "{}", meta.frames);
}

#[test]
fn undo_steps_are_one_per_existing_track_file_and_two_per_new_track_file() {
    let t = Tmp::new("undo");
    let f = wav(&t, "a.wav", 4_800, 48_000, 1.0);
    let mut c = core();
    import(&mut c, std::slice::from_ref(&f), ImportTarget::NewTracks, 0);
    assert!(c.undo(), "the clip");
    assert!(
        c.doc()
            .song
            .tracks
            .iter()
            .all(|t| t.lanes[0].clips.is_empty())
    );
    assert!(c.undo(), "the track");
    assert!(c.doc().song.tracks.is_empty());
    assert!(!c.undo(), "RegisterAsset is not an undo step");
    assert_eq!(c.doc().assets.len(), 1, "and the pool keeps the asset");
    c.redo();
    c.redo();
    let track = c.doc().song.tracks[0].device.clone();
    import(&mut c, &[f], ImportTarget::ExistingTrack(track), PPQ);
    assert_eq!(audio_clips(&c).len(), 2);
    assert!(c.undo());
    assert_eq!(audio_clips(&c).len(), 1, "one step for the file");
}

#[test]
fn replacing_the_document_discards_imports_in_flight() {
    let t = Tmp::new("discard");
    let f = wav(&t, "a.wav", 48_000, 48_000, 1.0);
    let mut c = core();
    c.import_audio(vec![f], ImportTarget::NewTracks, 0);
    c.new_document();
    c.wait_background();
    assert!(c.doc().assets.is_empty() && c.doc().song.tracks.is_empty());
    assert!(c.peaks().is_empty());
}

// ------------------------------------------------------------------ engine and peaks

#[test]
fn imported_audio_reaches_the_engine_as_memory_assets_and_the_view_as_peaks() {
    let t = Tmp::new("engine");
    let f = wav(&t, "a.wav", 48_000, 48_000, 1.0);
    let mut c = core();
    import(&mut c, &[f], ImportTarget::NewTracks, PPQ);
    let hash = c.doc().assets.keys().next().unwrap().clone();
    let input = last_song(&mut c);
    assert_eq!(input.audio.len(), 1);
    let region = &input.audio[0].regions[0];
    assert_eq!((region.song_start_frame, region.frames), (24_000, 48_000));
    assert_eq!(input.assets.len(), 1);
    assert!(!input.assets[0].is_stream());
    assert_eq!(input.assets[0].frames(), 48_000);
    assert!(c.peaks().contains_key(&hash));
    assert!(c.song_assets().contains_key(&hash));
    // A restart of the engine keeps playing the audio.
    c.rebuild_engine();
    assert_eq!(last_song(&mut c).audio.len(), 1);
}

#[test]
fn the_interface_inputs_of_the_document_resolve_the_audio_track_cables() {
    let t = Tmp::new("inputs");
    let f = wav(&t, "a.wav", 4_800, 48_000, 1.0);
    let mut c = core();
    assert_eq!(engine_config(c.doc()).input_channels, 2);
    import(&mut c, &[f], ImportTarget::NewTracks, 0);
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    let interface = c.topology().descriptor(Graph::INTERFACE).unwrap();
    assert!(interface.socket_by_key("in_1").is_some());
    let audio_track = c.device_id(&DeviceKey("audio-track".into())).unwrap();
    assert!(
        c.topology().cables().any(|cable| {
            cable.from.device == Graph::INTERFACE && cable.to.device == audio_track
        }),
        "interface:in_1 is cabled to the track"
    );
}

#[test]
fn assets_in_ram_hand_their_samples_to_the_waveform_views_and_streamed_ones_do_not() {
    let t = Tmp::new("samples");
    let small = wav(&t, "small.wav", 1_000, 48_000, 1.0);
    let big = wav(&t, "big.wav", 8_000, 48_000, 0.5);
    // 1 000 mono frames are 4 000 bytes, 8 000 frames 32 000.
    let mut sink = RecordingSink::new();
    sink.stream_threshold = Some(16_000);
    let mut c = AppCore::with_doc(sink, empty_doc(), None);
    import(&mut c, &[small, big], ImportTarget::NewTracks, 0);
    let mut by_size: Vec<(u64, String)> = c
        .song_assets()
        .iter()
        .map(|(h, a)| (a.frames(), h.clone()))
        .collect();
    by_size.sort_unstable();
    let (small, big) = (&by_size[0].1, &by_size[1].1);
    assert!(c.song_assets()[big].is_stream());
    assert!(c.arrangement().has_samples(small));
    assert!(c.sample_editor().has_samples(small));
    assert!(c.slice_editor().has_samples(small));
    assert!(!c.arrangement().has_samples(big), "streamed: peaks only");
    assert!(!c.sample_editor().has_samples(big));
    assert!(!c.slice_editor().has_samples(big));
    assert!(c.peaks().contains_key(big), "the peaks are there for both");
}

// ------------------------------------------------------------------ save, open, bundles

fn import_one(
    c: &mut AppCore<RecordingSink>,
    t: &Tmp,
    name: &str,
    frames: usize,
    seed: f32,
) -> String {
    let before: Vec<String> = c.doc().assets.keys().cloned().collect();
    let f = wav(t, name, frames, 48_000, seed);
    import(c, &[f], ImportTarget::NewTracks, 0);
    c.doc()
        .assets
        .keys()
        .find(|h| !before.contains(h))
        .expect("a new asset")
        .clone()
}

#[test]
fn save_as_with_audio_makes_a_bundle_folder_and_copies_the_assets() {
    let t = Tmp::new("saveas");
    let mut c = core();
    let hash = import_one(&mut c, &t, "a.wav", 4_800, 1.0);
    let scratch = c.bundle_root().unwrap().to_path_buf();
    assert!(scratch.starts_with(std::env::temp_dir()));
    let original = std::fs::read(scratch.join("Audio").join(format!("{hash}.wav"))).unwrap();
    let dest = t.path("out");
    std::fs::create_dir_all(&dest).unwrap();
    c.save_as(&dest.join("song.atomik")).unwrap();
    let root = dest.join("song");
    assert_eq!(c.file(), Some(root.join("song.atomik").as_path()));
    assert_eq!(c.bundle_root(), Some(root.as_path()));
    assert!(!c.is_dirty());
    let copied = std::fs::read(root.join("Audio").join(format!("{hash}.wav"))).unwrap();
    assert!(copied == original, "assets are copied bit for bit");
    assert!(!scratch.exists(), "the scratch bundle is gone");
    assert!(!dest.join("song.atomik").exists(), "no stray flat file");
}

#[test]
fn a_project_with_audio_saves_and_reopens_bit_exactly() {
    let t = Tmp::new("roundtrip");
    let mut c = core();
    let hash = import_one(&mut c, &t, "a.wav", 9_600, 1.0);
    c.save_as(&t.path("song.atomik")).unwrap();
    let file = t.path("song").join("song.atomik");
    let text = std::fs::read_to_string(&file).unwrap();
    let wav_path = t.path("song").join("Audio").join(format!("{hash}.wav"));
    let wav_bytes = std::fs::read(&wav_path).unwrap();
    let doc = c.doc().clone();

    let mut other = core();
    other.open(&file).unwrap();
    other.wait_background();
    assert_eq!(other.doc(), &doc);
    assert!(other.missing_assets().is_empty());
    assert!(other.peaks().contains_key(&hash), "peaks fed after open");
    assert!(
        other.arrangement().has_samples(&hash),
        "samples fed after open"
    );
    assert_eq!(other.song_assets()[&hash].frames(), 9_600);
    assert_eq!(
        last_song(&mut other).audio.len(),
        1,
        "the song got its audio"
    );
    // Open by folder works too.
    let mut by_folder = core();
    by_folder.open(&t.path("song")).unwrap();
    assert_eq!(by_folder.doc(), &doc);
    // Saving again changes nothing on disk.
    other.save().unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    assert!(std::fs::read(&wav_path).unwrap() == wav_bytes);
    // And the stored asset still is what its name says.
    let stored = Bundle::open(&t.path("song")).unwrap().load(&hash).unwrap();
    assert_eq!(content_hash(&stored), hash);
}

#[test]
fn projects_without_audio_stay_one_plain_file() {
    let t = Tmp::new("plain");
    let mut c = core();
    c.save_as(&t.path("plain.atomik")).unwrap();
    assert!(t.path("plain.atomik").is_file());
    assert!(!t.path("plain").exists(), "no bundle folder");
    assert!(c.bundle_root().is_none());
}

#[test]
fn save_removes_orphans_but_keeps_assets_the_undo_history_references() {
    let t = Tmp::new("orphans");
    let mut c = core();
    let first = import_one(&mut c, &t, "a.wav", 4_800, 1.0);
    c.save_as(&t.path("song.atomik")).unwrap();
    let root = t.path("song");
    let asset = |h: &str| root.join("Audio").join(format!("{h}.wav"));
    // A stray file nobody references, and a foreign file that is not an asset.
    let stray = "ab".repeat(32);
    std::fs::write(asset(&stray), b"stray").unwrap();
    std::fs::write(root.join("Audio").join("notes.txt"), b"keep me").unwrap();
    // A second asset whose clip is then deleted: undo history still references it.
    let second = import_one(&mut c, &t, "b.wav", 9_600, 0.5);
    let clip = c
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter())
        .flat_map(|l| l.clips.iter())
        .find(|k| matches!(&k.content, ClipContent::Audio(a) if a.asset == second))
        .unwrap()
        .id;
    c.apply_command(Command::Song(SongCommand::RemoveClip { id: clip }))
        .unwrap();
    c.save().unwrap();
    assert!(asset(&first).is_file());
    assert!(asset(&second).is_file(), "the undo history still needs it");
    assert!(!asset(&stray).exists(), "orphans are removed");
    assert!(root.join("Audio").join("notes.txt").is_file());
    let saved = std::fs::read_to_string(root.join("song.atomik")).unwrap();
    assert!(
        saved.contains(&first) && !saved.contains(&second),
        "pruned JSON"
    );
    // Undo brings the clip back and it still plays.
    assert!(c.undo());
    assert!(c.song_assets().contains_key(&second));
    // A fresh session has no history: now the unreferenced asset goes.
    let mut fresh = core();
    fresh.open(&root.join("song.atomik")).unwrap();
    fresh.wait_background();
    fresh.save().unwrap();
    assert!(asset(&first).is_file());
    // The saved song only references `first`, so `second`'s file is already gone on disk
    // after the save above; the pool matches the files.
    assert!(!asset(&second).exists());
    assert_eq!(fresh.doc().assets.len(), 1);
}

/// A core with one imported file whose only clip was then deleted: its hash. The history still
/// holds the clip, so undo brings it back.
fn deleted_import(c: &mut AppCore<RecordingSink>, t: &Tmp) -> String {
    let hash = import_one(c, t, "a.wav", 4_800, 1.0);
    let id = c.doc().song.tracks[0].lanes[0].clips[0].id;
    c.apply_command(Command::Song(SongCommand::RemoveClip { id }))
        .unwrap();
    hash
}

/// Edits that push the oldest steps out of a history of two.
fn push_history_out(c: &mut AppCore<RecordingSink>) {
    c.document.set_undo_limits(2, usize::MAX);
    c.apply_command(Command::SetMasterTune(3.0)).unwrap();
    c.apply_command(Command::SetMasterTune(4.0)).unwrap();
}

fn held(c: &AppCore<RecordingSink>, hash: &str) -> [bool; 3] {
    [
        c.doc().assets.contains_key(hash),
        c.song_assets().contains_key(hash),
        c.peaks().contains_key(hash),
    ]
}

#[test]
fn a_deleted_clips_audio_is_released_when_the_history_lets_go_of_the_last_step_that_needs_it() {
    let t = Tmp::new("release");
    let mut c = core();
    let hash = deleted_import(&mut c, &t);
    assert_eq!(
        held(&c, &hash),
        [true; 3],
        "the clip is deleted, the audio stays"
    );
    // While the steps exist, undo and redo bring the clip back with its audio.
    assert!(c.undo());
    assert_eq!(audio_clips(&c).len(), 1);
    assert_eq!(held(&c, &hash), [true; 3]);
    assert!(c.redo());
    assert_eq!(held(&c, &hash), [true; 3]);

    push_history_out(&mut c);
    assert_eq!(
        held(&c, &hash),
        [false; 3],
        "nothing can bring it back: no save needed"
    );
    // What is left of the history still undoes.
    assert!(c.undo() && c.undo());
}

#[test]
fn audio_that_a_redo_step_or_the_clipboard_needs_is_not_released() {
    let t = Tmp::new("release-keep");
    let mut c = core();
    let hash = import_one(&mut c, &t, "a.wav", 4_800, 1.0);
    // Undone: only the redo step holds the clip. A new edit drops the redo history, and the
    // audio goes with it.
    assert!(c.undo() && c.undo());
    assert_eq!(held(&c, &hash), [true; 3], "redo can bring it back");
    c.document.set_undo_limits(2, usize::MAX);
    c.apply_command(Command::SetMasterTune(3.0)).unwrap();
    assert_eq!(held(&c, &hash), [false; 3], "the redo steps are gone");

    // A copied clip keeps its audio for the paste, even after the history let go of the clip.
    let mut c = core();
    let hash = import_one(&mut c, &t, "b.wav", 9_600, 0.5);
    let clip = c.doc().song.tracks[0].lanes[0].clips[0].id;
    c.arrangement_mut().set_selected_clips(&[clip]);
    c.pane_command(Pane::Arrangement, "edit.copy", None);
    c.apply_command(Command::Song(SongCommand::RemoveClip { id: clip }))
        .unwrap();
    push_history_out(&mut c);
    assert_eq!(
        held(&c, &hash),
        [true; 3],
        "the clipboard holds a copy of the clip"
    );
}

#[test]
fn removing_the_last_clip_and_saving_in_a_fresh_session_deletes_the_asset() {
    let t = Tmp::new("lastclip");
    let mut c = core();
    let hash = import_one(&mut c, &t, "a.wav", 4_800, 1.0);
    c.save_as(&t.path("song.atomik")).unwrap();
    let file = t.path("song").join("song.atomik");
    let mut fresh = core();
    fresh.open(&file).unwrap();
    fresh.wait_background();
    let id = fresh.doc().song.tracks[0].lanes[0].clips[0].id;
    fresh
        .apply_command(Command::Song(SongCommand::RemoveClip { id }))
        .unwrap();
    fresh.save().unwrap();
    let asset = t.path("song").join("Audio").join(format!("{hash}.wav"));
    assert!(asset.exists(), "this session's undo history still needs it");
    assert!(fresh.undo(), "and undo brings the clip back");
    assert!(fresh.song_assets().contains_key(&hash));
    fresh.undo();
    // The saved project no longer lists it; a new session saving cleans the file up once no kept
    // version uses it (one automatic version is kept, and it has no clip either).
    let mut next = core();
    next.set_keep_versions(1);
    next.open(&file).unwrap();
    next.wait_background();
    assert!(next.doc().assets.is_empty());
    next.apply_command(Command::SetMasterTune(3.0)).unwrap();
    next.save().unwrap();
    assert!(!asset.exists());
    assert!(
        next.peaks().is_empty(),
        "peaks of pruned assets are cleared"
    );
}

#[test]
fn missing_assets_are_reported_and_their_clips_stay_silent() {
    let t = Tmp::new("missing");
    let mut c = core();
    let hash = import_one(&mut c, &t, "a.wav", 4_800, 1.0);
    c.save_as(&t.path("song.atomik")).unwrap();
    let root = t.path("song");
    std::fs::remove_file(root.join("Audio").join(format!("{hash}.wav"))).unwrap();
    let mut other = core();
    other.open(&root.join("song.atomik")).unwrap();
    other.wait_background();
    let missing = other.missing_assets();
    assert_eq!(missing.len(), 1);
    assert_eq!(
        (missing[0].hash.as_str(), missing[0].name.as_str()),
        (hash.as_str(), "a.wav")
    );
    assert!(other.last_rejection().unwrap().contains("a.wav"));
    assert_eq!(audio_clips(&other).len(), 1, "the clip is still there");
    assert!(last_song(&mut other).audio.is_empty(), "and plays silence");
    // Saving does not lose the reference.
    other.save().unwrap();
    let saved = std::fs::read_to_string(root.join("song.atomik")).unwrap();
    assert!(saved.contains(&hash));
    // A project opened without any bundle folder reports everything missing.
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::write(t.path("lone.atomik"), saved).unwrap();
    let mut lone = core();
    lone.open(&t.path("lone.atomik")).unwrap();
    assert_eq!(lone.missing_assets().len(), 1);
}

#[test]
fn a_save_in_place_of_a_flat_project_uses_the_sibling_bundle_folder() {
    let t = Tmp::new("flat");
    let mut c = core();
    c.save_as(&t.path("flat.atomik")).unwrap();
    assert_eq!(c.file(), Some(t.path("flat.atomik").as_path()));
    let hash = import_one(&mut c, &t, "a.wav", 4_800, 1.0);
    c.save().unwrap();
    assert_eq!(
        c.file(),
        Some(t.path("flat.atomik").as_path()),
        "Save never moves the file"
    );
    assert!(
        t.path("flat")
            .join("Audio")
            .join(format!("{hash}.wav"))
            .is_file()
    );
    let mut other = core();
    other.open(&t.path("flat.atomik")).unwrap();
    other.wait_background();
    assert!(other.missing_assets().is_empty());
    assert_eq!(other.doc(), c.doc());
}

#[test]
fn imports_after_opening_a_bundle_write_straight_into_it() {
    let t = Tmp::new("direct");
    let mut c = core();
    import_one(&mut c, &t, "a.wav", 4_800, 1.0);
    c.save_as(&t.path("song.atomik")).unwrap();
    let mut other = core();
    other.open(&t.path("song").join("song.atomik")).unwrap();
    other.wait_background();
    let second = import_one(&mut other, &t, "b.wav", 9_600, 0.5);
    assert_eq!(other.bundle_root(), Some(t.path("song").as_path()));
    assert!(
        t.path("song")
            .join("Audio")
            .join(format!("{second}.wav"))
            .is_file()
    );
}

// ------------------------------------------------------------------ dialog target

#[test]
fn the_dialog_imports_onto_the_selected_audio_track_at_the_snapped_playhead() {
    let t = Tmp::new("dialog");
    let f = wav(&t, "a.wav", 4_800, 48_000, 1.0);
    let mut c = core();
    let (target, tick) = c.import_dialog_target();
    assert_eq!((target, tick), (ImportTarget::NewTracks, 0));
    import(&mut c, &[f], ImportTarget::NewTracks, 0);
    let track = c.doc().song.tracks[0].device.clone();
    c.select(Some(track.clone()));
    c.transport_action(atomik_ui::TransportAction::Locate(PPQ + 5));
    let (target, tick) = c.import_dialog_target();
    assert_eq!(target, ImportTarget::ExistingTrack(track));
    // Snapped to the default 1/16 grid (PPQ / 4 = 3840 ticks): PPQ + 5 rounds to PPQ.
    assert_eq!(tick, PPQ);
    c.select(None);
    assert_eq!(c.import_dialog_target().0, ImportTarget::NewTracks);
}

#[test]
fn the_import_destination_and_position_settings_steer_the_dialog() {
    use crate::import_warp::{ImportDestination, ImportPosition};
    let t = Tmp::new("dialog-settings");
    let f = wav(&t, "a.wav", 4_800, 48_000, 1.0);
    let mut c = core();
    import(&mut c, &[f], ImportTarget::NewTracks, 0);
    let track = c.doc().song.tracks[0].device.clone();
    c.select(Some(track.clone()));
    c.transport_action(atomik_ui::TransportAction::Locate(PPQ + 5));

    // New tracks, whatever is selected.
    c.set_import_destination(ImportDestination::NewTracks, ImportPosition::Playhead);
    assert_eq!(c.import_dialog_target(), (ImportTarget::NewTracks, PPQ));
    // The selected track, from the start of the song.
    c.set_import_destination(ImportDestination::Selected, ImportPosition::Start);
    assert_eq!(
        c.import_dialog_target(),
        (ImportTarget::ExistingTrack(track), 0)
    );
    // With nothing selected the selected-track choice falls back to new tracks.
    c.select(None);
    assert_eq!(c.import_dialog_target(), (ImportTarget::NewTracks, 0));
}

#[test]
fn the_arrangement_drop_action_imports_through_the_core() {
    let t = Tmp::new("action");
    let f = wav(&t, "a.wav", 4_800, 48_000, 1.0);
    let mut c = core();
    c.handle_action(atomik_ui::UiAction::ImportAudio {
        paths: vec![f],
        target: ImportTarget::NewTracks,
        tick: 0,
    });
    c.wait_background();
    assert_eq!(audio_clips(&c).len(), 1);
}

#[test]
fn the_audio_demo_example_opens_with_its_bundle_and_plays() {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/projects/audio-demo.atomik");
    let mut c = core();
    c.open(&file).unwrap();
    c.wait_background();
    assert!(c.missing_assets().is_empty(), "{:?}", c.missing_assets());
    assert!(c.last_rejection().is_none(), "{:?}", c.last_rejection());
    assert_eq!(c.song_assets().len(), 1);
    assert_eq!(c.peaks().len(), 1);
    let input = last_song(&mut c);
    assert_eq!(input.audio.len(), 1);
    assert_eq!(input.audio[0].regions.len(), 3);
}

#[test]
fn a_float_file_with_non_finite_samples_imports_as_silence_and_says_so() {
    let t = Tmp::new("nan");
    let path = t.path("bad.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for s in [0.5f32, f32::NAN, 0.25, f32::INFINITY, -0.5] {
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
    let mut c = core();
    import(&mut c, &[path], ImportTarget::NewTracks, 0);
    assert_eq!(audio_clips(&c).len(), 1, "the clip is placed");
    let message = c
        .last_rejection()
        .expect("the repair is reported")
        .to_owned();
    assert!(
        message.contains("bad.wav") && message.contains("2 invalid samples"),
        "{message}"
    );
}

#[test]
fn a_project_file_over_the_size_cap_is_refused_unread_and_nothing_changes() {
    let t = Tmp::new("bigproject");
    let big = t.path("big.atomik");
    let file = std::fs::File::create(&big).unwrap();
    file.set_len(atomik_model::MAX_DOCUMENT_BYTES + 1).unwrap();
    drop(file);
    let mut c = core();
    let before = c.doc().clone();
    let err = c.open(&big).unwrap_err().to_string();
    assert!(
        err.contains("big.atomik") && err.contains("256.0 MiB"),
        "{err}"
    );
    assert_eq!(c.doc(), &before);
}

// ------------------------------------------------------------------ paste from another instance

/// Two cores that share one in-memory system clipboard; the first imported `kick.wav` onto a
/// track and copied that clip, the second has an audio track of its own (another file).
fn two_instances(t: &Tmp) -> (AppCore<RecordingSink>, AppCore<RecordingSink>, String) {
    use crate::clipboard::ClipboardKind;
    let os = crate::clipboard_os::FakeClipboard::default();
    let mut a = core();
    a.set_os_clipboard(Box::new(os.clone()));
    let kick = wav(t, "kick.wav", 4_800, 48_000, 1.0);
    import(&mut a, &[kick], ImportTarget::NewTracks, 0);
    let hash = audio_clips(&a)[0].3.clone();
    let clip = a.doc().song.tracks[0].lanes[0].clips[0].id;
    a.arrangement_mut().set_selected_clips(&[clip]);
    a.pane_command(Pane::Arrangement, "edit.copy", None);
    assert_eq!(a.clipboard().kind(), Some(ClipboardKind::Clips));
    let mut b = core();
    b.set_os_clipboard(Box::new(os));
    let other = wav(t, "other.wav", 2_400, 48_000, 0.5);
    import(&mut b, &[other], ImportTarget::NewTracks, 0);
    let track = b.doc().song.tracks[0].device.clone();
    b.arrangement_mut().set_selected_track(Some(track));
    assert!(!b.doc().assets.contains_key(&hash));
    (a, b, hash)
}

#[test]
fn an_audio_clip_copied_in_another_instance_brings_its_file_on_paste() {
    let t = Tmp::new("xinstance");
    let (a, mut b, hash) = two_instances(&t);
    b.transport_action(atomik_ui::TransportAction::Locate(8 * PPQ));
    b.pane_command(Pane::Arrangement, "edit.paste", None);
    b.wait_background();
    assert!(b.last_rejection().is_none(), "{:?}", b.last_rejection());
    assert!(
        b.doc().assets.contains_key(&hash),
        "the asset is in the pool"
    );
    assert!(
        audio_clips(&b)
            .iter()
            .any(|c| c.3 == hash && c.1 == 8 * PPQ)
    );
    // The file was fetched into the pasting instance's own bundle, not just referenced.
    let bundle = Bundle::open(b.bundle_root().unwrap()).unwrap();
    assert!(
        bundle.exists(&hash),
        "the file is in the bundle of the second instance"
    );
    assert_ne!(a.bundle_root(), b.bundle_root());
}

#[test]
fn an_audio_clip_whose_file_cannot_be_reached_pastes_as_missing_media_and_says_so() {
    let t = Tmp::new("xmissing");
    let (a, mut b, hash) = two_instances(&t);
    // The copying instance's audio folder is gone before the paste.
    std::fs::remove_dir_all(a.bundle_root().unwrap()).unwrap();
    b.pane_command(Pane::Arrangement, "edit.paste", None);
    b.wait_background();
    assert!(
        b.doc().assets.contains_key(&hash),
        "the clip is pasted with its pool entry"
    );
    assert!(audio_clips(&b).iter().any(|c| c.3 == hash));
    let message = b.last_rejection().unwrap_or_default();
    assert!(message.contains("could not be found"), "{message}");
    let bundle = Bundle::open(b.bundle_root().unwrap()).unwrap();
    assert!(!bundle.exists(&hash), "nothing was invented");
}

// ------------------------------------------------------------------ the session budget

const MIB: u64 = 1 << 20;

/// A core whose sink says `budget` bytes of audio may stay in RAM.
fn core_with_budget(budget: Option<u64>) -> AppCore<RecordingSink> {
    let mut sink = RecordingSink::new();
    sink.stream_budget = budget;
    let mut c = AppCore::with_doc(sink, empty_doc(), None);
    c.sink_mut().take();
    c
}

/// A saved project of four mono files: three a little above the 4 MiB floor (4.96, 4.77 and
/// 4.58 MiB decoded) and a tiny one. The path of the project file and the hashes, largest
/// first.
fn saved_stems(t: &Tmp, seed: f32) -> (PathBuf, Vec<String>) {
    let mut c = core();
    let hashes = [1_300_000, 1_250_000, 1_200_000, 1_000]
        .iter()
        .enumerate()
        .map(|(n, frames)| import_one(&mut c, t, &format!("s{n}.wav"), *frames, seed + n as f32))
        .collect();
    c.save_as(&t.path("song.atomik")).unwrap();
    (t.path("song").join("song.atomik"), hashes)
}

fn streams(c: &AppCore<RecordingSink>, hashes: &[String]) -> Vec<bool> {
    hashes
        .iter()
        .map(|h| c.song_assets()[h].is_stream())
        .collect()
}

fn decoded_whole(hash: &str) -> bool {
    DECODED_WHOLE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .any(|h| h == hash)
}

#[test]
fn opening_over_the_budget_streams_the_largest_and_never_decodes_it() {
    let t = Tmp::new("budget-open");
    let (file, hashes) = saved_stems(&t, 11.0);
    // The importing session decoded them all; start the count from the open.
    DECODED_WHOLE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .retain(|h| !hashes.contains(h));
    // 14.3 MiB held, 10 allowed: the largest streams, the rest (9.35 MiB) fits.
    let mut c = core_with_budget(Some(10 * MIB));
    c.open(&file).unwrap();
    c.wait_background();
    assert_eq!(streams(&c, &hashes), [true, false, false, false]);
    assert!(
        !decoded_whole(&hashes[0]),
        "a streamed asset is never read into memory"
    );
    assert!(hashes[1..].iter().all(|h| decoded_whole(h)));
    let expected = (1_250_000 + 1_200_000 + 1_000) * 4;
    assert_eq!(c.resident_audio_bytes(), expected);
    // Two opens of the same project agree.
    let mut again = core_with_budget(Some(10 * MIB));
    again.open(&file).unwrap();
    again.wait_background();
    assert_eq!(streams(&again, &hashes), streams(&c, &hashes));
    // No budget: today's rule, everything is in RAM.
    let mut plain = core_with_budget(None);
    plain.open(&file).unwrap();
    plain.wait_background();
    assert_eq!(streams(&plain, &hashes), [false; 4]);
    // A budget below even the three big ones leaves the tiny one (below the floor) in RAM.
    let mut tiny = core_with_budget(Some(1));
    tiny.open(&file).unwrap();
    tiny.wait_background();
    assert_eq!(streams(&tiny, &hashes), [true, true, true, false]);
}

#[test]
fn the_budget_follows_the_injected_memory_and_a_small_project_is_untouched() {
    use crate::platform::memory::MemoryInfo;
    let t = Tmp::new("budget-memory");
    let (file, hashes) = saved_stems(&t, 21.0);
    for (total, budget) in [(4u64 << 30, Some(1u64 << 30)), (16 << 30, Some(4 << 30))] {
        let mut c = core();
        c.set_memory_info(MemoryInfo {
            total: Some(total),
            available: Some(total / 2),
        });
        assert_eq!(c.audio_budget(), budget);
        c.open(&file).unwrap();
        c.wait_background();
        assert_eq!(
            streams(&c, &hashes),
            [false; 4],
            "14 MiB is far below {total}"
        );
    }
    let c = core();
    assert_eq!(
        c.audio_budget(),
        None,
        "a unit test does not read the machine"
    );
    // The hidden override wins over the machine.
    let mut c = core_with_budget(Some(5 * MIB));
    c.set_memory_info(MemoryInfo {
        total: Some(64 << 30),
        available: None,
    });
    assert_eq!(c.audio_budget(), Some(5 * MIB));
}

#[test]
fn the_resident_total_follows_import_release_and_undo_and_an_import_streams_over_the_budget() {
    let t = Tmp::new("budget-total");
    let mut c = core_with_budget(Some(8 * MIB));
    assert_eq!(c.resident_audio_bytes(), 0);
    let a = import_one(&mut c, &t, "a.wav", 1_300_000, 31.0);
    assert_eq!(c.resident_audio_bytes(), 1_300_000 * 4);
    assert!(!c.song_assets()[&a].is_stream());
    // 4.96 + 4.77 MiB is over 8: the new asset streams; what is handed over is not converted.
    let b = import_one(&mut c, &t, "b.wav", 1_250_000, 32.0);
    assert!(c.song_assets()[&b].is_stream());
    assert!(!c.song_assets()[&a].is_stream());
    assert_eq!(
        c.resident_audio_bytes(),
        1_300_000 * 4,
        "a streamed asset is not resident"
    );
    // A small import is below the floor: it stays in RAM whatever the total.
    let s = import_one(&mut c, &t, "s.wav", 1_000, 33.0);
    assert!(!c.song_assets()[&s].is_stream());
    assert_eq!(c.resident_audio_bytes(), (1_300_000 + 1_000) * 4);
    // Delete the clip of `a`: the history keeps the audio, then lets go.
    let clip = c.doc().song.tracks[0].lanes[0].clips[0].id;
    c.apply_command(Command::Song(SongCommand::RemoveClip { id: clip }))
        .unwrap();
    assert_eq!(
        c.resident_audio_bytes(),
        (1_300_000 + 1_000) * 4,
        "undo can bring it back"
    );
    assert!(c.undo());
    assert_eq!(c.resident_audio_bytes(), (1_300_000 + 1_000) * 4);
    assert!(c.redo());
    push_history_out(&mut c);
    assert_eq!(c.resident_audio_bytes(), 1_000 * 4, "memory comes back");
    assert!(
        c.song_assets()[&b].is_stream(),
        "what streams keeps streaming after a deletion"
    );
}

#[test]
fn a_bounce_of_a_project_opened_under_a_tiny_budget_equals_one_opened_with_none() {
    use atomik_ui::{ExportScope, ExportValues};
    let t = Tmp::new("budget-bounce");
    let (file, hashes) = saved_stems(&t, 41.0);
    let values = ExportValues {
        also_mp3: false,
        ..crate::export_presets::builtin()[0].values
    };
    let bounce = |budget: Option<u64>, name: &str| -> Vec<u8> {
        let mut c = core_with_budget(budget);
        c.open(&file).unwrap();
        c.wait_background();
        if budget.is_some() {
            assert!(
                streams(&c, &hashes).iter().any(|s| *s),
                "the live engine streams under this budget"
            );
        }
        c.start_audio_export(ExportScope::Song, t.path(name), values)
            .unwrap();
        c.wait_background();
        std::fs::read(t.path(name)).unwrap()
    };
    let tiny = bounce(Some(1), "tiny.wav");
    let none = bounce(None, "none.wav");
    assert!(tiny.len() > 1_000, "the export has audio");
    assert!(
        tiny == none,
        "a bounce never streams: the bytes are the same"
    );
}

#[test]
fn an_audio_clip_does_not_paste_on_an_instrument_track() {
    let t = Tmp::new("paste-kind");
    let mut c = core();
    import_one(&mut c, &t, "a.wav", 4_800, 1.0);
    let clip = c.doc().song.tracks[0].lanes[0].clips[0].id;
    c.apply_command(atomik_model::Command::AddDevice {
        index: usize::MAX,
        type_id: "atomik.poly-synth".into(),
        key: Some(atomik_model::DeviceKey("s".into())),
    })
    .unwrap();
    c.apply_command(atomik_model::Command::Song(
        atomik_model::SongCommand::AddTrack {
            device: atomik_model::DeviceKey("s".into()),
        },
    ))
    .unwrap();
    c.arrangement_mut().set_selected_clips(&[clip]);
    c.pane_command(Pane::Arrangement, "edit.copy", None);
    c.arrangement_mut()
        .set_selected_track(Some(atomik_model::DeviceKey("s".into())));
    let before = atomik_model::save_project(c.doc());
    c.pane_command(Pane::Arrangement, "edit.paste", None);
    assert_eq!(atomik_model::save_project(c.doc()), before);
    assert_eq!(
        c.last_rejection(),
        Some("Audio clips paste on audio tracks")
    );
}
