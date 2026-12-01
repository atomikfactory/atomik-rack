//! The render store (see `app_core_ara_render.rs`): coverage, patching, the generation rule, the
//! immutability of what the song holds, the memory budget, and the song and warp jobs that follow
//! a patch.

#![allow(clippy::single_range_in_vec_init)]

use super::*;
use crate::import_warp::WarpImports;
use crate::sink::{RecordingSink, SinkCall};
use atomik_audio_file::{AudioData, write_wav_f32};
use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_model::ara::AraSessionInfo;
use atomik_model::{AraCommand, ClipContent, ClipId, Command, empty_doc};
use atomik_ui::{ImportTarget, WarpValues};
use std::sync::atomic::{AtomicU64, Ordering};

fn id(n: u64) -> AraEditId {
    AraEditId(n)
}

fn patch(start: u64, frames: usize, value: f32) -> Patch {
    Patch {
        start,
        channels: vec![vec![value; frames]],
    }
}

/// The valid ranges of `edit` as `(start, end)` pairs.
fn spans(store: &RenderStore, edit: AraEditId) -> Vec<(u64, u64)> {
    store.valid(edit).iter().map(|r| (r.start, r.end)).collect()
}

fn sample(store: &RenderStore, edit: AraEditId, source_frame: u64) -> f32 {
    let (start, _, asset) = store.snapshot(edit).expect("a buffer");
    let SongAsset::Memory { data, .. } = asset else {
        panic!("not a memory asset")
    };
    data[0][(source_frame - start) as usize]
}

#[test]
fn a_patch_makes_a_buffer_and_coverage_grows_with_patches() {
    let mut s = RenderStore::default();
    assert!(s.is_empty());
    assert_eq!(
        s.patch(id(1), 0, 0, &patch(100, 50, 0.5)).unwrap(),
        PatchOutcome::Applied
    );
    assert_eq!(spans(&s, id(1)), vec![(100, 150)]);
    // An overlapping and a touching patch merge, a far one stays apart.
    s.patch(id(1), 0, 0, &patch(140, 30, 0.25)).unwrap();
    s.patch(id(1), 0, 0, &patch(170, 10, 0.75)).unwrap();
    assert_eq!(spans(&s, id(1)), vec![(100, 180)]);
    s.patch(id(1), 0, 0, &patch(300, 10, 1.0)).unwrap();
    assert_eq!(s.valid(id(1)), &[100..180, 300..310]);
    // The buffer holds the hull, the gap is silence, the patches are where they belong.
    assert_eq!(sample(&s, id(1), 100), 0.5);
    assert_eq!(sample(&s, id(1), 145), 0.25);
    assert_eq!(sample(&s, id(1), 175), 0.75);
    assert_eq!(sample(&s, id(1), 250), 0.0);
    assert_eq!(sample(&s, id(1), 305), 1.0);
    assert!(s.is_dirty(id(1)));
    // A patch before the buffer grows it at the front.
    s.patch(id(1), 0, 0, &patch(50, 50, 2.0)).unwrap();
    assert_eq!(s.valid(id(1)), &[50..180, 300..310]);
    assert_eq!(sample(&s, id(1), 50), 2.0);
    assert_eq!(sample(&s, id(1), 100), 0.5);
    assert_eq!(s.snapshot(id(1)).unwrap().0, 50);
}

#[test]
fn a_newer_generation_starts_the_valid_ranges_again_and_an_older_one_is_dropped() {
    let mut s = RenderStore::default();
    s.patch(id(1), 1, 1, &patch(0, 100, 1.0)).unwrap();
    // The edit changed again: a patch of the old generation is dropped, nothing changes.
    assert_eq!(
        s.patch(id(1), 2, 1, &patch(0, 100, 9.0)).unwrap(),
        PatchOutcome::Stale
    );
    assert_eq!(sample(&s, id(1), 10), 1.0);
    // The first patch of generation 2 is valid alone; the sound around it is kept, nearly right.
    s.patch(id(1), 2, 2, &patch(20, 10, 3.0)).unwrap();
    assert_eq!(spans(&s, id(1)), vec![(20, 30)]);
    assert_eq!(s.generation(id(1)), Some(2));
    assert_eq!(sample(&s, id(1), 10), 1.0);
    assert_eq!(sample(&s, id(1), 25), 3.0);
    // A patch older than the buffer is dropped even when the edit's own generation allows it.
    assert_eq!(
        s.patch(id(1), 0, 1, &patch(0, 5, 7.0)).unwrap(),
        PatchOutcome::Stale
    );
}

#[test]
fn a_patch_with_the_wrong_channels_or_nothing_in_it_changes_nothing() {
    let mut s = RenderStore::default();
    s.patch(id(1), 0, 0, &patch(0, 10, 1.0)).unwrap();
    let stereo = Patch {
        start: 0,
        channels: vec![vec![0.0; 10], vec![0.0; 10]],
    };
    assert!(s.patch(id(1), 0, 0, &stereo).is_err());
    assert!(s.patch(id(1), 0, 0, &patch(0, 0, 0.0)).is_err());
    assert_eq!(spans(&s, id(1)), vec![(0, 10)]);
    assert_eq!(sample(&s, id(1), 5), 1.0);
}

#[test]
fn a_buffer_the_song_holds_is_never_written_in_place() {
    let mut s = RenderStore::default();
    s.patch(id(1), 0, 0, &patch(0, 100, 1.0)).unwrap();
    let held = s.live();
    let first = held.get(id(1)).unwrap().clone();
    s.patch(id(1), 0, 0, &patch(10, 10, 5.0)).unwrap();
    let SongAsset::Memory { data, .. } = &first.asset else {
        panic!()
    };
    assert_eq!(data[0][15], 1.0, "the handed-out buffer is as it was");
    let second = s.live().get(id(1)).unwrap().clone();
    let SongAsset::Memory { data: newer, .. } = &second.asset else {
        panic!()
    };
    assert_eq!(newer[0][15], 5.0);
    assert!(!Arc::ptr_eq(data, newer));
    assert!(second.revision > first.revision, "the pool key is new");
}

#[test]
fn only_dirty_buffers_play_and_a_saved_one_plays_through_the_model_rule() {
    let mut s = RenderStore::default();
    s.patch(id(1), 0, 0, &patch(0, 100, 1.0)).unwrap();
    s.patch(id(1), 0, 0, &patch(200, 10, 1.0)).unwrap();
    let live = s.live();
    // Only the first held range reaches the song.
    let r = live.get(id(1)).unwrap();
    assert_eq!((r.start, r.frames), (0, 100));
    assert_eq!(s.dirty(), vec![id(1)]);
    s.mark_saved(id(1));
    assert!(s.live().is_empty());
    assert!(s.dirty().is_empty());
    // What was not saved (the part after the first gap) is let go of with its coverage.
    assert_eq!(s.valid(id(1)), &[0..100], "only what was saved stays valid");
}

#[test]
fn a_loaded_saved_render_is_adopted_without_a_copy_and_a_patch_makes_it_dirty() {
    let data: Arc<[Vec<f32>]> = Arc::from(vec![vec![0.5f32; 100]]);
    let asset = SongAsset::memory(Arc::clone(&data));
    let render = AraRender {
        asset: "r".into(),
        start: 1_000,
        frames: 100,
        generation: 3,
    };
    let mut s = RenderStore::default();
    assert!(s.adopt_saved(id(1), 3, &render, &asset));
    assert!(!s.adopt_saved(id(1), 3, &render, &asset), "once");
    assert_eq!(spans(&s, id(1)), vec![(1_000, 1_100)]);
    assert_eq!(s.bytes(), 0, "it shares the asset's allocation");
    assert!(s.live().is_empty(), "clean: the model's rule plays it");
    // Out of date: held, not valid.
    let mut old = RenderStore::default();
    old.adopt_saved(id(1), 4, &render, &asset);
    assert!(old.valid(id(1)).is_empty());
    // A patch copies it: the asset's data is untouched.
    s.patch(id(1), 3, 3, &patch(1_010, 5, 9.0)).unwrap();
    assert_eq!(data[0][10], 0.5);
    assert_eq!(sample(&s, id(1), 1_012), 9.0);
    assert_eq!(sample(&s, id(1), 1_050), 0.5);
    assert_eq!(s.bytes(), 100 * 4);
    assert!(s.is_dirty(id(1)));
    // A streamed asset is not adopted.
    let stream = SongAsset::stream(10, 1, Arc::new(NoSource));
    assert!(!s.adopt_saved(id(2), 0, &render, &stream));
}

struct NoSource;

impl atomik_engine::StreamSource for NoSource {
    fn read(&self, _start_frame: u64, _out: &mut [Vec<f32>]) -> usize {
        0
    }
}

#[test]
fn over_the_budget_clean_buffers_go_first_oldest_first_and_dirty_ones_are_named() {
    let mut s = RenderStore::default();
    // 1000 frames of one channel is 4000 bytes.
    for n in 1..=3 {
        s.patch(id(n), 0, 0, &patch(0, 1_000, n as f32)).unwrap();
    }
    s.mark_saved(id(1));
    s.mark_saved(id(2));
    assert_eq!(s.bytes(), 12_000);
    // Under the budget nothing happens, and no budget is no limit.
    assert_eq!(s.enforce(Some(12_000)), Eviction::default());
    assert_eq!(s.enforce(None), Eviction::default());
    // One buffer too many: the oldest clean one goes.
    let e = s.enforce(Some(9_000));
    assert_eq!(e.evicted, vec![id(1)]);
    assert!(e.to_save.is_empty());
    assert!(!s.has(id(1)) && s.has(id(2)) && s.has(id(3)));
    // Using a buffer makes it the youngest: patching 2 again (it becomes dirty) and saving it.
    s.patch(id(2), 0, 0, &patch(0, 10, 7.0)).unwrap();
    s.mark_saved(id(2));
    // Only 2 is clean: it goes, then the dirty 3 would have to be written out.
    let e = s.enforce(Some(1_000));
    assert_eq!(e.evicted, vec![id(2)]);
    assert_eq!(e.to_save, vec![id(3)]);
    assert!(s.has(id(3)), "a dirty buffer is never dropped");
}

// ------------------------------------------------------------------------- with the app core

struct Tmp(std::path::PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "atomik-app-ara-render-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn core() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), empty_doc(), None);
    c.set_warp_imports(WarpImports::Off);
    c.sink_mut().take();
    c
}

fn last_song(c: &mut AppCore<RecordingSink>) -> Option<atomik_engine::SongInput> {
    c.sink_mut()
        .take()
        .into_iter()
        .rev()
        .find_map(|call| match call {
            SinkCall::Song(input) => Some(input),
            _ => None,
        })
}

/// A core with one mono clip of 48 000 frames of 0.1, edited by an ARA plugin (not installed:
/// the session is Missing, which does not matter here).
fn edited(t: &Tmp) -> (AppCore<RecordingSink>, ClipId, AraEditId) {
    let path = t.0.join("a.wav");
    write_wav_f32(
        &path,
        &AudioData::new(48_000, vec![vec![0.1f32; 48_000]]).unwrap(),
    )
    .unwrap();
    let mut c = core();
    c.import_audio(vec![path], ImportTarget::NewTracks, 0);
    c.wait_background();
    let clip = c
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter().map(|c| c.id)))
        .next()
        .expect("an imported clip");
    c.apply_command(Command::Ara(AraCommand::Attach {
        clips: vec![clip],
        plugin: PluginRef {
            format: PluginFormat::Vst3,
            id: "00112233445566778899aabbccddeeff".into(),
        },
        info: AraSessionInfo::default(),
    }))
    .unwrap();
    let ClipContent::Audio(a) = &c.doc().song.clip(clip).unwrap().2.content else {
        panic!("not audio")
    };
    let edit = a.ara.expect("the clip has an edit");
    c.apply_command(Command::Ara(AraCommand::Touch { edit }))
        .unwrap();
    assert_eq!(c.doc().ara.edits[&edit].generation, 1);
    (c, clip, edit)
}

fn pool_data(input: &atomik_engine::SongInput) -> Arc<[Vec<f32>]> {
    match &input.assets[0] {
        SongAsset::Memory { data, .. } => Arc::clone(data),
        SongAsset::Stream { .. } => panic!("a stream"),
    }
}

#[test]
fn a_patch_is_played_by_the_next_song_and_an_old_one_is_dropped() {
    let t = Tmp::new("song");
    let (mut c, _, edit) = edited(&t);
    let first = last_song(&mut c).expect("a song");
    assert_eq!(
        pool_data(&first)[0][0],
        0.1,
        "the file plays before a render"
    );
    // A patch of the old generation is dropped and submits nothing.
    assert!(!c.ara_apply_patch(edit, 0, &patch(0, 48_000, 0.9)));
    assert!(last_song(&mut c).is_none());
    // The patch of the edit's generation plays at once.
    assert!(c.ara_apply_patch(edit, 1, &patch(0, 48_000, 0.5)));
    let second = last_song(&mut c).expect("the song is submitted again");
    let held = pool_data(&second);
    assert_eq!(held[0][0], 0.5);
    // A later patch makes another buffer; the one the engine holds is not touched.
    assert!(c.ara_apply_patch(edit, 1, &patch(0, 100, 0.25)));
    let third = pool_data(&last_song(&mut c).unwrap());
    assert_eq!((held[0][0], third[0][0], third[0][100]), (0.5, 0.25, 0.5));
    assert_eq!(c.ara_dirty_renders(), vec![edit]);
    assert_eq!(c.ara_valid_ranges(edit), vec![0..48_000]);
    assert_eq!(c.ara_store_bytes(), 48_000 * 4);
    // A patch for an edit the document does not have is dropped.
    assert!(!c.ara_apply_patch(AraEditId(99), 0, &patch(0, 10, 1.0)));
}

#[test]
fn the_buffer_follows_the_edit_out_of_the_document() {
    let t = Tmp::new("gone");
    let (mut c, clip, edit) = edited(&t);
    assert!(c.ara_apply_patch(edit, 1, &patch(0, 48_000, 0.5)));
    assert_eq!(c.ara_dirty_renders(), vec![edit]);
    // Removing the edit keeps its buffer while the undo history holds the edit, so an undo
    // finds it; a new project lets go of everything.
    c.apply_command(Command::Ara(AraCommand::Detach {
        clips: vec![clip],
        keep_sound: false,
    }))
    .unwrap();
    assert!(c.ara_dirty_renders().contains(&edit));
    c.undo();
    assert!(c.doc().ara.edits.contains_key(&edit));
    assert!(c.ara_dirty_renders().contains(&edit));
    c.new_document();
    assert!(c.ara_dirty_renders().is_empty());
}

#[test]
fn a_warp_job_of_an_ara_clip_reads_the_buffer_and_is_made_again_after_a_patch() {
    let t = Tmp::new("warp");
    let (mut c, clip, edit) = edited(&t);
    c.arrangement_mut().set_selected_clips(&[clip]);
    c.apply_warp(&WarpValues {
        enabled: true,
        mode: atomik_model::WarpMode::Repitch,
        bpm_tenths: 1_000,
        semitones: 0,
        cents: 0,
        scale_pct: 100,
    });
    c.wait_background();
    // The warp reads more of the source than the clip's length: the render reaches beyond it.
    assert!(c.ara_apply_patch(edit, 1, &patch(0, 96_000, 0.5)));
    c.wait_background();
    let keys = |c: &AppCore<RecordingSink>| {
        let live = c.ara_live();
        let jobs = atomik_model::warp_jobs_with(c.doc(), &live.overlay(&c.doc().ara));
        assert!(!jobs.is_empty());
        for job in jobs.values() {
            assert!(job.asset.starts_with("ara:"), "{}", job.asset);
        }
        jobs.into_keys().collect::<Vec<_>>()
    };
    let one = keys(&c);
    assert!(
        one.iter().all(|k| c.audio.warps.contains_key(k)),
        "the job of the buffer was rendered"
    );
    assert!(c.ara_apply_patch(edit, 1, &patch(0, 100, 0.25)));
    c.wait_background();
    let two = keys(&c);
    assert!(one != two, "a changed buffer is a new warp job");
    assert!(two.iter().all(|k| c.audio.warps.contains_key(k)));
    assert!(
        one.iter().all(|k| !c.audio.warps.contains_key(k)),
        "the old one went"
    );
}

// ------------------------------------------------------------------ the readers of a clip's sound

fn clip_gain(c: &AppCore<RecordingSink>, clip: ClipId) -> f32 {
    let ClipContent::Audio(a) = &c.doc().song.clip(clip).unwrap().2.content else {
        panic!("not audio")
    };
    a.gain_db
}

#[test]
fn a_reader_hears_the_live_buffer_in_the_frames_of_the_clips_own_asset() {
    let t = Tmp::new("sound");
    let (mut c, clip, edit) = edited(&t);
    // The file holds 0.1 everywhere; the render holds 0.5, from frame 1 000 on.
    assert!(c.ara_apply_patch(edit, 1, &patch(1_000, 47_000, 0.5)));
    let song = &c.doc().song;
    let (_, _, found) = song.clip(clip).unwrap();
    let ClipContent::Audio(a) = &found.content else {
        panic!()
    };
    // The clip reads source frames 0 .. 48 000: the render does not cover them, so the file plays.
    let (asset, name) = c.sound_of(found, a).expect("a sound");
    assert_eq!(name, a.asset);
    assert!(!asset.is_stream());
    // A render that covers the span is the sound, and it is read at the file's frames.
    assert!(c.ara_apply_patch(edit, 1, &patch(0, 1_000, 0.5)));
    let (_, _, found) = c.doc().song.clip(clip).unwrap();
    let ClipContent::Audio(a) = &found.content else {
        panic!()
    };
    let (asset, name) = c.sound_of(found, a).expect("a sound");
    assert!(name.starts_with("ara:"), "{name}");
    // A render that starts at frame 0 is the sound as it is: no view is needed.
    let SongAsset::Memory { data, .. } = &asset else {
        panic!("the buffer itself")
    };
    assert_eq!(data[0][998..1_002], [0.5; 4]);
}

#[test]
fn a_view_of_a_render_that_starts_late_is_silent_before_it_and_ends_with_it() {
    let inner = SongAsset::memory(Arc::from(vec![(0..10).map(|i| i as f32 + 1.0).collect()]));
    let view = SourceView { inner, base: 5 };
    let mut out = vec![vec![9.0f32; 8]];
    assert_eq!(view.read(3, &mut out), 8);
    assert_eq!(out[0], vec![0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let mut out = vec![vec![9.0f32; 8]];
    assert_eq!(view.read(10, &mut out), 5, "the render ends at frame 15");
    assert_eq!(out[0][..5], [6.0, 7.0, 8.0, 9.0, 10.0]);
    let mut out = vec![vec![9.0f32; 4]];
    assert_eq!(view.read(15, &mut out), 0);
    assert_eq!(view.read(0, &mut [vec![0.0; 3]]), 3);
}

#[test]
fn normalise_reads_what_the_clip_plays() {
    let t = Tmp::new("normalise");
    let (mut c, clip, edit) = edited(&t);
    c.arrangement_mut().set_selected_clips(&[clip]);
    c.normalise_audio();
    let from_file = clip_gain(&c, clip);
    assert!(
        (from_file - atomik_model::normalise_gain_db(0.1, 0.0).unwrap()).abs() < 1e-3,
        "{from_file}"
    );
    // Back to the start, then the render: a quieter 0.25 peak.
    c.undo();
    assert!(c.ara_apply_patch(edit, 1, &patch(0, 48_000, 0.25)));
    c.arrangement_mut().set_selected_clips(&[clip]);
    c.normalise_audio();
    let from_render = clip_gain(&c, clip);
    assert!(
        (from_render - atomik_model::normalise_gain_db(0.25, 0.0).unwrap()).abs() < 1e-3,
        "{from_render}"
    );
}

#[test]
fn the_audition_of_an_edited_clip_starts() {
    let t = Tmp::new("audition");
    let (mut c, clip, edit) = edited(&t);
    assert!(c.ara_apply_patch(edit, 1, &patch(0, 48_000, 0.5)));
    c.sink_mut().take();
    let asset = c.doc().ara.edits[&edit].asset.clone();
    c.audition_span(clip, &asset, (0, 100), false, 0.0);
    let calls = c.sink_mut().take();
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, SinkCall::PreviewStart { .. })),
        "{calls:?}"
    );
}

#[test]
fn the_peaks_of_a_long_buffer_are_built_on_a_worker_and_the_frame_only_hands_them_over() {
    let t = Tmp::new("peaks");
    let (mut c, _, edit) = edited(&t);
    // Three million frames: a frame that built their peaks itself would show it.
    assert!(c.ara_apply_patch(edit, 1, &patch(0, 3_000_000, 0.5)));
    c.show_ara_waves();
    assert_eq!(
        c.ara_wave_key(edit),
        None,
        "the frame asked for the peaks and went on"
    );
    assert!(c.audio.pending > 0, "a worker is building them");
    // A second frame while it builds starts nothing more.
    let before = c.audio.pending;
    c.show_ara_waves();
    assert_eq!(c.audio.pending, before);
    c.wait_background();
    let key = c.ara_wave_key(edit).expect("the peaks arrived");
    assert!(key.starts_with(&format!("ara:{}:", edit.0)));
    // The same revision is not built again.
    c.show_ara_waves();
    assert_eq!(c.audio.pending, 0);
    assert_eq!(c.ara_wave_key(edit), Some(key));
}
