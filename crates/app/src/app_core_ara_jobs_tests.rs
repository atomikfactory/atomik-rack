//! The render pipeline of the app core (see `app_core_ara_jobs.rs`, `ara_sched.rs` and
//! `app_core_ara_flush.rs`): an edit made in the plugin's editor is rendered by the plugin's
//! render instance on a worker thread, patched into the store, and written into the project at a
//! save. Everything runs against the in-repo ARA test plugin, whose output is known bit for bit
//! ([`reference_planar`]).

use super::*;
use atomik_engine::SongAsset;
use atomik_model::ara::AraEditId;
use atomik_render::project::{ProjectOptions, render_doc_ara};
use atomik_test_ara_core::model::{Edit, UNITY_Q15, reference_planar};
use atomik_ui::TransportAction;

/// The edit the test plugin's editor makes for `gain_milli` thousandths over `span`.
fn edit_of_gain(span: (u64, u64), gain_milli: u32, flip: bool) -> Edit {
    Edit {
        start: span.0,
        end: span.1,
        gain_q15: ((f64::from(gain_milli) / 1000.0) * f64::from(UNITY_Q15)).round() as u32,
        flip,
    }
}

/// The audio of the edit's source file.
fn source_of(core: &mut AppCore<OfflineSink>, edit: AraEditId) -> Vec<Vec<f32>> {
    let asset = core.doc().ara.edits[&edit].asset.clone();
    core.import_bundle()
        .expect("a bundle")
        .load(&asset)
        .expect("the source")
        .channels
}

/// The store's buffer of `edit`: its first source frame and its channels.
fn buffer_of(core: &AppCore<OfflineSink>, edit: AraEditId) -> Option<(u64, Vec<Vec<f32>>)> {
    match core.ara_render_snapshot(edit)? {
        (start, _, SongAsset::Memory { data, .. }) => Some((start, data.iter().cloned().collect())),
        _ => None,
    }
}

/// Whether the store's buffer of `edit` is the test plugin's reference output of `edits` over
/// `source`, bit for bit, and holds at least `frames` frames. (The test plugin adds each piece to
/// a buffer of zeros, so its negative zero is a positive one: the two zeros are the same here.)
fn is_reference(
    core: &AppCore<OfflineSink>,
    edit: AraEditId,
    edits: &[Edit],
    source: &[Vec<f32>],
    frames: usize,
) -> bool {
    let Some((start, buffer)) = buffer_of(core, edit) else {
        return false;
    };
    let reference = reference_planar(edits, source);
    if buffer.len() != reference.len() || buffer.iter().any(|c| c.len() < frames) {
        eprintln!(
            "buffer of {} channels and {} frames from {start}",
            buffer.len(),
            buffer.first().map_or(0, Vec::len)
        );
        return false;
    }
    let mut same = true;
    for (c, (b, r)) in buffer.iter().zip(&reference).enumerate() {
        let bad = b
            .iter()
            .enumerate()
            .find(|(i, s)| (*s + 0.0).to_bits() != (r[start as usize + i] + 0.0).to_bits());
        if let Some((i, s)) = bad {
            eprintln!(
                "channel {c}: buffer frame {} is {s}, the reference {}",
                start as usize + i,
                r[start as usize + i]
            );
            same = false;
        }
    }
    same
}

/// Waits until the render of `edit` reaches `frames` frames at the edit's generation and nothing
/// is calculating any more.
fn rendered(core: &mut AppCore<OfflineSink>, edit: AraEditId, frames: u64) {
    until(core, "the render to land", |c| {
        c.ara_valid_ranges(edit).iter().any(|r| r.end >= frames)
            && c.ara_calculating().is_empty()
            && !c.ara_jobs_active()
    });
}

#[test]
fn an_edit_made_while_the_song_plays_shows_calc_then_plays_the_new_buffer_and_the_bounce_is_the_reference_mix()
 {
    a_live_edit_shows_calc_then_plays_the_new_buffer(PKG_ARA);
}

#[test]
fn an_edit_made_in_a_clap_plugin_while_the_song_plays_shows_calc_then_plays_the_new_buffer_and_the_bounce_is_the_reference_mix()
 {
    a_live_edit_shows_calc_then_plays_the_new_buffer(PKG_ARA_CLAP);
}

fn a_live_edit_shows_calc_then_plays_the_new_buffer(package: &str) {
    let t = Tmp::new("live");
    let mut core = ara_core_of(package);
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);
    core.transport_action(TransportAction::Play);
    assert!(core.is_playing());

    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    assert!(
        core.calculating_clips().contains(&clips[0]),
        "the clip shows CALC while its render is out"
    );
    assert!(
        buffer_of(&core, edit).is_none(),
        "nothing has landed before the quiet wait is over"
    );

    rendered(&mut core, edit, 19_990);
    assert!(
        !core.calculating_clips().contains(&clips[0]),
        "CALC is gone once the buffer plays"
    );
    assert!(core.is_playing(), "the transport never stopped");
    assert_eq!(
        core.ara_dirty_renders(),
        vec![edit],
        "newer than the saved render"
    );
    let source = source_of(&mut core, edit);
    let edits = [edit_of_gain((100, 5_000), 500, false)];
    assert!(is_reference(&core, edit, &edits, &source, 19_990));

    // What the session bounces is the mix of a plain clip on a file holding the reference audio.
    let live = render_doc_ara(
        core.doc(),
        &default_registry(),
        &ProjectOptions::default(),
        core.bundle_root(),
        &core.ara_live(),
    )
    .expect("the session bounces")
    .channels;
    let mut plain = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    let file = t.path("reference.wav");
    write_wav_f32(
        &file,
        &AudioData::new(RATE, reference_planar(&edits, &source)).unwrap(),
    )
    .unwrap();
    plain.import_audio(vec![file], ImportTarget::NewTracks, 0);
    plain.wait_background();
    assert!(
        same_bits(&live, &played(&plain)),
        "the session bounce is the reference mix"
    );
    // Without the live buffers the bounce is the file as it was: they are what changes it.
    assert!(!same_bits(&played(&core), &live));
    editor.close(&mut core);
}

#[test]
fn twenty_reports_within_a_hundred_milliseconds_start_one_job_and_the_buffer_is_the_reference_of_all_edits()
 {
    let t = Tmp::new("twenty");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);

    let mut editor = Editor::open(&mut core, &plugin);
    let mut edits = Vec::new();
    for i in 0..20u64 {
        let span = (i * 400, i * 400 + 700);
        let (gain, flip) = (900 - 10 * i as u32, i % 3 == 0);
        editor.edit(&mut core, span, gain, flip);
        edits.push(edit_of_gain(span, gain, flip));
        // The frame clock moves four milliseconds: the twenty reports fit in 80.
        tick(&mut core, 0.004);
    }
    rendered(&mut core, edit, 19_990);
    assert_eq!(
        core.ara_stats(&plugin).unwrap().renders,
        1,
        "one job for all the reports"
    );
    let source = source_of(&mut core, edit);
    assert!(is_reference(&core, edit, &edits, &source, 19_990));
    editor.close(&mut core);
}

#[test]
fn a_report_while_a_job_runs_ends_in_the_reference_of_all_the_edits() {
    let t = Tmp::new("running");
    let mut core = ara_core();
    // Twenty seconds of audio: the job is long enough to be seen running.
    let path = stereo(&t, "long.wav", 960_000);
    core.import_audio(vec![path], ImportTarget::NewTracks, 0);
    core.wait_background();
    let clips: Vec<ClipId> = core
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter().map(|c| c.id)))
        .collect();
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);

    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    until(&mut core, "the first job to start", |c| {
        c.ara_stats(&plugin).unwrap().renders >= 1
    });
    // The plugin reports again over the range the job renders.
    editor.edit(&mut core, (2_000, 9_000), 300, true);
    rendered(&mut core, edit, 959_990);
    assert_eq!(core.ara_stats(&plugin).unwrap().renders, 2);
    let source = source_of(&mut core, edit);
    let edits = [
        edit_of_gain((100, 5_000), 500, false),
        edit_of_gain((2_000, 9_000), 300, true),
    ];
    assert!(
        is_reference(&core, edit, &edits, &source, 959_990),
        "no frame of the first job's generation is left"
    );
    editor.close(&mut core);
}

/// The geometry of `clip` moved by `start_shift` ticks, with another length and a loop length.
fn set_geometry(
    core: &mut AppCore<OfflineSink>,
    clip: ClipId,
    start_shift: i64,
    length: Option<i64>,
    loop_length: Option<i64>,
) {
    let c = core.doc().song.clip(clip).unwrap().2.clone();
    core.apply_command(Command::Song(SongCommand::SetClipGeometry {
        id: clip,
        start: c.start + start_shift,
        length: length.unwrap_or(c.length),
        offset: c.offset,
        loop_length,
        muted: false,
        merge: None,
    }))
    .unwrap();
}

/// Changes the audio content of `clip`.
fn set_content(
    core: &mut AppCore<OfflineSink>,
    clip: ClipId,
    change: impl FnOnce(&mut atomik_model::AudioClipContent),
) {
    let mut content = audio_of(core, clip);
    change(&mut content);
    let c = core.doc().song.clip(clip).unwrap().2.clone();
    core.apply_command(Command::Song(SongCommand::SetAudioClip {
        id: clip,
        start: c.start,
        length: c.length,
        muted: false,
        content,
        merge: None,
    }))
    .unwrap();
}

#[test]
fn trimming_a_clip_outward_renders_the_missing_part_and_moving_looping_and_warping_render_nothing()
{
    let t = Tmp::new("trim");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let clip = clips[0];
    let whole = core.doc().song.clip(clip).unwrap().2.length;
    // The clip reads the first half of its file.
    set_geometry(&mut core, clip, 0, Some(whole / 2), None);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clip);
    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    rendered(&mut core, edit, 9_990);
    let first = core.ara_stats(&plugin).unwrap();
    assert_eq!(first.renders, 1);
    let (_, end) = first.last_render.unwrap();
    assert!(
        (9_990..=10_000).contains(&end),
        "the half the clip read: {end}"
    );
    assert!(
        core.ara_valid_ranges(edit).iter().all(|r| r.end <= 10_000),
        "nothing past what the clip reads"
    );

    // Moving, looping, reversing and warping read the same source: nothing renders.
    set_geometry(&mut core, clip, 4 * PPQ, None, Some(whole / 4));
    set_geometry(&mut core, clip, 0, None, None);
    let bpm = core.doc().tempo_bpm;
    set_content(&mut core, clip, |c| {
        c.reverse = true;
        c.warp.enabled = true;
        c.warp.source_bpm = bpm;
        c.warp.transpose_cents = 100;
    });
    for _ in 0..12 {
        tick(&mut core, 0.25);
        core.frame();
    }
    assert!(core.ara_calculating().is_empty());
    assert_eq!(
        core.ara_stats(&plugin).unwrap().renders,
        1,
        "moving, looping, reversing and warping rendered nothing"
    );

    // Back to a plain clip of the whole file: only the missing half renders.
    set_content(&mut core, clip, |c| {
        c.reverse = false;
        c.warp = atomik_model::WarpSettings::default();
    });
    set_geometry(&mut core, clip, 0, Some(whole), None);
    rendered(&mut core, edit, 19_990);
    let second = core.ara_stats(&plugin).unwrap();
    assert_eq!(second.renders, 2, "one more job");
    let (from, to) = second.last_render.unwrap();
    assert!(
        (9_900..=10_000).contains(&from) && to >= 19_990,
        "the missing part, whole blocks: {from}..{to}"
    );
    let source = source_of(&mut core, edit);
    let edits = [edit_of_gain((100, 5_000), 500, false)];
    assert!(is_reference(&core, edit, &edits, &source, 19_990));
    editor.close(&mut core);
}

#[test]
fn a_save_waits_for_the_render_writes_it_once_and_a_second_save_writes_no_file() {
    let t = Tmp::new("flush");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);
    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    // The save does not wait for the quiet time: it asks for the render and waits for it.
    assert!(buffer_of(&core, edit).is_none());
    save_as(&mut core, &t.path("song.atomik"));
    assert!(
        core.last_rejection().is_none(),
        "everything finished, nothing to tell the user"
    );
    let saved = core.doc().ara.edits[&edit].clone();
    let render = saved.render.clone().expect("the render is in the project");
    assert_eq!(render.generation, saved.generation, "up to date");
    assert!(!saved.render_out_of_date());
    assert!(core.ara_dirty_renders().is_empty(), "the buffer is clean");
    assert!(
        bundle_files(&core, "Audio")
            .iter()
            .any(|(name, _, _)| name.starts_with(&render.asset)),
        "the render is a file of the bundle"
    );
    assert_eq!(
        bundle_files(&core, "Audio").len(),
        2,
        "the file and its render, nothing orphaned"
    );

    // The project plays the reference without the live buffers.
    let source = source_of(&mut core, edit);
    let edits = [edit_of_gain((100, 5_000), 500, false)];
    let mut plain = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    let file = t.path("reference.wav");
    write_wav_f32(
        &file,
        &AudioData::new(RATE, reference_planar(&edits, &source)).unwrap(),
    )
    .unwrap();
    plain.import_audio(vec![file], ImportTarget::NewTracks, 0);
    plain.wait_background();
    assert!(
        same_bits(&played(&core), &played(&plain)),
        "the saved project plays the reference mix"
    );

    let (ara, audio) = (bundle_files(&core, "Ara"), bundle_files(&core, "Audio"));
    std::thread::sleep(Duration::from_millis(30));
    core.save_interactive().unwrap();
    core.settle_save();
    assert_eq!(
        bundle_files(&core, "Audio"),
        audio,
        "no render written again"
    );
    assert_eq!(bundle_files(&core, "Ara"), ara);
    editor.close(&mut core);
}

/// An edit the plugin reported and has not rendered: a session with one clip, the editor open.
fn pending_render(tag: &str) -> (Tmp, AppCore<OfflineSink>, AraEditId, Editor) {
    let t = Tmp::new(tag);
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);
    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    assert!(buffer_of(&core, edit).is_none(), "nothing is rendered yet");
    (t, core, edit, editor)
}

#[test]
fn a_save_of_the_window_waits_for_the_renders_without_freezing_the_frames_and_shows_a_notice() {
    let (t, mut core, edit, editor) = pending_render("flush-live");
    core.set_background_save(true);
    core.save_as_interactive(&t.path("song.atomik")).unwrap();
    // The call came back with the save waiting: a blocking wait would have ended before it.
    assert!(core.save_waiting(), "the save waits for the render");
    assert!(
        matches!(
            core.plugin_banner(),
            Some(atomik_ui::BannerKind::RendersPending { edits: 1, .. })
        ),
        "{:?}",
        core.plugin_banner()
    );
    assert!(!core.saving(), "nothing is written yet");

    // The frames go on meanwhile: each returns, and the save starts by itself when the render
    // is done.
    let mut frames_during_the_wait = 0;
    until(&mut core, "the waiting save to start", |c| {
        if c.save_waiting() {
            frames_during_the_wait += 1;
        }
        !c.save_waiting()
    });
    assert!(frames_during_the_wait >= 1);
    assert!(core.plugin_banner().is_none(), "the notice goes");
    core.settle_save();
    assert!(
        core.last_rejection().is_none(),
        "the render finished: nothing to tell, {:?}",
        core.last_rejection()
    );
    let saved = core.doc().ara.edits[&edit].clone();
    assert!(
        saved.render.is_some(),
        "the render is in the project: {saved:?} dirty {:?} log {:?}",
        core.ara_dirty_renders(),
        core.plugin_log()
    );
    assert!(!saved.render_out_of_date(), "and it is up to date");
    assert!(
        core.file.as_ref().is_some_and(|f| f.exists()),
        "{:?}",
        core.file
    );
    editor.close(&mut core);
}

#[test]
fn save_now_ends_the_wait_and_the_save_goes_on_with_the_renders_as_they_are() {
    let (t, mut core, edit, editor) = pending_render("flush-skip");
    core.set_background_save(true);
    core.save_as_interactive(&t.path("song.atomik")).unwrap();
    assert!(core.save_waiting());
    // The notice's SAVE NOW.
    core.handle_action(atomik_ui::UiAction::PluginBanner(
        atomik_ui::plugin_data::PluginBannerAction::SaveNow,
    ));
    // A second save asked for meanwhile does not start another wait.
    core.save_as_interactive(&t.path("song.atomik")).unwrap();
    until(&mut core, "the save to start", |c| !c.save_waiting());
    core.settle_save();
    assert!(
        core.file.as_ref().is_some_and(|f| f.exists()),
        "the project was saved: {:?}",
        core.file
    );
    assert!(core.plugin_banner().is_none());
    // What was not done is saved as out of date and said once; what was done is as it is.
    match core.last_rejection() {
        None => assert!(core.doc().ara.edits[&edit].render.is_some()),
        Some(text) => assert!(text.contains("still rendering"), "{text}"),
    }
    editor.close(&mut core);
}

#[test]
fn opening_another_project_while_a_save_waits_finishes_the_save_first() {
    let (t, mut core, edit, editor) = pending_render("flush-settle");
    core.set_background_save(true);
    core.save_as_interactive(&t.path("song.atomik")).unwrap();
    assert!(core.save_waiting());
    // Whatever replaces the project settles the save first: it runs the way a script's does.
    core.settle_save();
    assert!(!core.save_waiting() && !core.saving());
    assert!(
        core.file.as_ref().is_some_and(|f| f.exists()),
        "{:?}",
        core.file
    );
    assert!(
        core.doc().ara.edits[&edit].render.is_some(),
        "the blocking path waited for the render"
    );
    editor.close(&mut core);
}

#[test]
fn a_render_that_cannot_be_made_is_saved_as_out_of_date_and_listed_once() {
    let t = Tmp::new("late");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);
    save_render(&mut core, clips[0], 0.5, 0);
    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    // The plugin's render instance does not start: no render can be made.
    core.ara_fail_render_instances();
    core.save_as_interactive(&t.path("song.atomik")).unwrap();
    core.settle_save();
    let text = core.last_rejection().expect("the user is told");
    assert!(
        text.contains("still rendering") && text.matches("Edit").count() == 1,
        "{text}"
    );
    assert!(
        core.doc().ara.edits[&edit].render_out_of_date(),
        "the render the project holds is older than the edit"
    );
    editor.close(&mut core);
}

#[test]
fn a_buffer_the_store_cannot_keep_is_written_into_the_project_at_the_next_frame() {
    let t = Tmp::new("early");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);
    let patch = atomik_plugin_ara::Patch {
        start: 0,
        channels: vec![vec![0.25; 4_000], vec![0.5; 4_000]],
    };
    assert!(core.ara_apply_patch(edit, 0, &patch));
    assert_eq!(core.ara_dirty_renders(), vec![edit]);
    assert!(core.doc().ara.edits[&edit].render.is_none());

    // The store named the buffer: the next frame writes it.
    core.ara.early.insert(edit);
    core.frame();
    let render = core.doc().ara.edits[&edit]
        .render
        .clone()
        .expect("written into the project");
    assert_eq!((render.start, render.frames), (0, 4_000));
    assert!(core.ara_dirty_renders().is_empty());
}

#[test]
fn a_snapshot_after_an_edit_opens_and_renders_the_edit_again_by_itself() {
    let t = Tmp::new("again");
    let recovery = t.path("recovery");
    std::fs::create_dir_all(&recovery).unwrap();
    let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    let mut c = config(true, &[PKG_ARA]);
    c.paths.recovery = Some(recovery.clone());
    core.configure_plugins(c);
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    save_render(&mut core, clips[0], 1.0, 0);
    let edit = edit_of(&core, clips[0]);
    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    // The archive follows after a quiet second; the snapshot carries it.
    tick(&mut core, 2.0);
    assert_eq!(core.ara_stats(&plugin).unwrap().archives, 1);
    editor.close(&mut core);
    core.request_recovery_snapshot();
    tick(&mut core, 1.0);
    core.wait_recovery_writes();
    let snapshot = atomik_plugin_host::RecoveryDir::new(&recovery)
        .newest()
        .expect("a recovery snapshot");

    let mut reopened = ara_core();
    reopened.open_recovery(&snapshot).unwrap();
    reopened.wait_background();
    ready(&mut reopened, &plugin);
    let again = edit_of(&reopened, ClipId(clips[0].0));
    assert!(reopened.doc().ara.edits[&again].render_out_of_date());
    rendered(&mut reopened, again, 19_990);
    let source = source_of(&mut reopened, again);
    let edits = [edit_of_gain((100, 5_000), 500, false)];
    assert!(
        is_reference(&reopened, again, &edits, &source, 19_990),
        "the restored plugin rendered its edit again without being asked"
    );
}

#[test]
fn relinking_the_source_renders_the_edit_again_from_the_new_audio() {
    let t = Tmp::new("relink-render");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);
    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    rendered(&mut core, edit, 19_990);
    let generation = core.doc().ara.edits[&edit].generation;

    let old = core.doc().ara.edits[&edit].asset.clone();
    let other: Vec<Vec<f32>> = (0..2)
        .map(|c| {
            (0..20_000)
                .map(|i| ((i * 3 + c) % 500) as f32 / 500.0 - 0.5)
                .collect()
        })
        .collect();
    let mut bundle = core.import_bundle().unwrap();
    let info = bundle
        .add_recording(&AudioData::new(RATE, other).unwrap(), "other")
        .unwrap();
    core.apply_command(Command::RegisterAsset {
        hash: info.hash.clone(),
        meta: atomik_model::AssetMeta {
            channels: info.channels,
            sample_rate: info.sample_rate,
            frames: info.frames,
            original_name: info.original_name.clone(),
        },
    })
    .unwrap();
    core.apply_command(Command::RelinkAsset {
        from: old,
        to: info.hash,
    })
    .unwrap();
    assert!(core.doc().ara.edits[&edit].generation > generation);
    rendered(&mut core, edit, 19_990);
    let source = source_of(&mut core, edit);
    let edits = [edit_of_gain((100, 5_000), 500, false)];
    assert!(
        is_reference(&core, edit, &edits, &source, 19_990),
        "the buffer is the edit applied to the new audio"
    );
    editor.close(&mut core);
}

/// With `ATOMIK_ARA_PLUGIN` set to a real ARA plugin (a `.vst3` file or bundle) the plugin goes
/// through the whole path: scan, attach, open its editor, edit, render, save, and reopen without
/// the plugin (the project plays the saved render) and with it (the archive is restored). The
/// hand-check kit of the owner says how to run it. Skipped when the variable is unset.
#[test]
#[ignore = "needs a real ARA plugin: set ATOMIK_ARA_PLUGIN to its .vst3 file"]
fn a_real_ara_plugin_scans_attaches_edits_renders_saves_and_reopens_without_it() {
    let Some(file) = std::env::var_os("ATOMIK_ARA_PLUGIN").map(PathBuf::from) else {
        eprintln!("ATOMIK_ARA_PLUGIN is not set: skipped");
        return;
    };
    let configured = |enabled: bool| {
        let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
        let mut config = config(enabled, &[]);
        config.cache = atomik_render::plugins::scan_in_process(std::slice::from_ref(&file));
        core.configure_plugins(config);
        core
    };
    let t = Tmp::new("real");
    let mut core = configured(true);
    let plugin = core
        .plugin_catalog()
        .entries()
        .iter()
        .find(|e| e.ara.is_some())
        .map(|e| e.plugin.clone())
        .expect("the file holds a plugin with an ARA side (scan)");
    let clips = song(&mut core, &t, &["a.wav"]);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);

    // Attach: the editor opens and its analysis ends.
    assert!(core.ara_open_editor(AraEditorTarget::Clip(clips[0])));
    until(&mut core, "the editor to open", |c| {
        c.ara_editor_state(&plugin) == AraEditorState::Open
    });
    until(&mut core, "the analysis to end", |c| {
        c.ara_calculating().is_empty() && !c.ara_jobs_active()
    });
    // Edit: the plugin reports a change of the edit (an edit in its window does the same), and
    // the render follows.
    core.apply_command(Command::Ara(AraCommand::Touch { edit }))
        .unwrap();
    rendered(&mut core, edit, 19_990);
    core.ara_close_editor(&plugin);
    until(&mut core, "the editor's thread to end", |c| {
        !c.ara_monitor_running(&plugin)
    });
    let heard = played(&core);

    // Save, then reopen without the plugin and with it.
    let saved = save_as(&mut core, &t.path("song.atomik"));
    drop(core);
    let mut off = configured(false);
    off.open(&saved).unwrap();
    off.wait_background();
    assert!(
        same_bits(&heard, &played(&off)),
        "the project plays the saved render without the plugin"
    );
    drop(off);
    let mut with = configured(true);
    with.open(&saved).unwrap();
    with.wait_background();
    ready(&mut with, &plugin);
    assert!(
        same_bits(&heard, &played(&with)),
        "and with it, once the archive is restored"
    );
    assert_eq!(with.ara_stats(&plugin).unwrap().restores, 1);
}
