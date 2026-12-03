//! Bounce Channels to Tracks, Bounce Clip to Sampler and Bounce Clip to WAV File in the app core:
//! the renders run on a worker, the tracks (or the zone, or the file) come out of the same
//! audio the stems render makes, and everything is one undo step. The fixtures are procedural
//! projects in a scratch bundle.

use super::*;
use crate::sink::RecordingSink;
use atomik_audio_file::content_hash;
use atomik_core::PPQ;
use atomik_model::{
    Clip, ClipContent, ConsoleCommand, CreateOptions, CreateSource, InsertEffect, Note,
    WorkflowCommand, new_project_doc,
};
use atomik_render::export::ExportSpan;
use atomik_render::project::{PluginBounce, ProjectOptions};
use atomik_render::stems::{StemRequest, StemStrip, render_stems};

const BAR: i64 = 4 * PPQ;

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_owned())
}

fn notes(start: i64, length: i64) -> Clip {
    Clip {
        id: ClipId(0),
        start,
        length,
        offset: 0,
        loop_length: None,
        muted: false,
        scale: None,
        param_lanes: Vec::new(),
        midi: Default::default(),
        groove: None,
        follow_song_key: true,
        controllers: Vec::new(),
        name: None,
        color: None,
        grid: None,
        pattern_offset: 0,
        content: ClipContent::Notes(
            vec![Note::new(0, PPQ, 64, 0.8), Note::new(PPQ, PPQ, 67, 0.8)].into(),
        ),
    }
}

/// The starter project with a synth `lead` (a clip of two bars, a reverb insert), a synth `bass`
/// (a clip of a bar) and a synth `pad` that has no clip.
fn core() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), new_project_doc(), None);
    for k in ["lead", "bass", "pad"] {
        c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
            index: usize::MAX,
            source: CreateSource::Type("atomik.poly-synth".into()),
            key: Some(key(k)),
            options: CreateOptions::default(),
        }))
        .unwrap();
        c.apply_command(Command::Rename {
            key: key(k),
            name: k[..1].to_uppercase() + &k[1..],
        })
        .unwrap();
    }
    for (k, start, length) in [("lead", 0, 2 * BAR), ("bass", BAR, BAR)] {
        c.apply_command(Command::Song(SongCommand::AddClip {
            device: key(k),
            lane: 0,
            clip: notes(start, length),
        }))
        .unwrap();
    }
    let channel = channel_of(&c, "lead");
    c.apply_command(Command::Console(ConsoleCommand::SetInsert {
        channel,
        slot: 0,
        effect: Some(InsertEffect::New {
            type_id: "atomik.reverb".into(),
        }),
    }))
    .unwrap();
    c.sink_mut().take();
    c
}

fn channel_of(c: &AppCore<RecordingSink>, source: &str) -> DeviceKey {
    c.doc()
        .console
        .channel_of(&key(source))
        .expect("a channel")
        .channel
        .clone()
}

fn select_strips(c: &mut AppCore<RecordingSink>, sources: &[&str]) {
    let strips: Vec<DeviceKey> = sources.iter().map(|s| channel_of(c, s)).collect();
    c.console.set_selected_strips(&strips);
    assert_eq!(c.console.selected_strips().len(), sources.len());
}

/// The hash of the audio of the audio track named `name` (its one clip's asset).
fn asset_of(c: &AppCore<RecordingSink>, name: &str) -> String {
    let doc = c.doc();
    let track = doc
        .song
        .tracks
        .iter()
        .find(|t| doc.device(&t.device).is_some_and(|d| d.name == name))
        .unwrap_or_else(|| panic!("a track named {name}"));
    match &track.lanes[0].clips[0].content {
        ClipContent::Audio(a) => a.asset.clone(),
        other => panic!("{other:?}"),
    }
}

/// The hash of the stem of `source` the stems render makes for `strip`, straight from the
/// render crate.
fn stem_hash(c: &AppCore<RecordingSink>, source: &str, strip: StemStrip, tail: f64) -> String {
    let bundle = c.bundle_clone().expect("the session bundle");
    let registry = atomik_render::default_registry();
    let wanted = channel_of(c, source);
    let sources = atomik_model::stem_sources(c.doc(), &registry)
        .into_iter()
        .filter(|s| s.key == wanted)
        .collect();
    let request = StemRequest {
        span: ExportSpan::Song,
        tail_seconds: tail,
        strip,
        sources,
    };
    let mut hash = None;
    let mut take = |s: atomik_render::stems::Stem| {
        hash = Some(content_hash(&s.audio));
        Ok(())
    };
    render_stems(
        c.doc(),
        &registry,
        (
            &ProjectOptions {
                host_block: std::num::NonZeroUsize::new(512).unwrap(),
                workers: 0,
                loop_count: None,
            },
            Some(bundle.root()),
        ),
        &mut PluginBounce::default(),
        &request,
        (Default::default(), &mut take),
    )
    .unwrap()
    .unwrap();
    hash.unwrap()
}

#[test]
fn bounce_channels_adds_a_track_per_selected_channel_from_the_stems_render() {
    let mut c = core();
    // The stems are compared with the strips as they were: the originals stay audible here.
    c.toggle_bounce_mutes_originals();
    let tracks = c.doc().song.tracks.len();
    select_strips(&mut c, &["lead", "bass"]);
    assert!(c.freeze_menu().can_bounce_channels);
    c.bounce_channels(StemStrip::Full);
    assert!(
        c.freeze_progress()
            .is_some_and(|t| t.starts_with("Bouncing 2 channels")),
        "{:?}",
        c.freeze_progress()
    );
    assert!(c.freeze_busy() && !c.freeze_menu().can_bounce_channels);
    c.wait_background();
    assert_eq!(
        c.doc().song.tracks.len(),
        tracks + 2,
        "{:?}",
        c.last_rejection()
    );
    // Each goes right after its own track, named after it, from the start of the song.
    let names: Vec<String> = c
        .doc()
        .song
        .tracks
        .iter()
        .map(|t| c.doc().device(&t.device).unwrap().name.clone())
        .collect();
    assert_eq!(
        names,
        ["Lead", "Lead (bounce)", "Bass", "Bass (bounce)", "Pad"]
    );
    let doc = c.doc();
    for name in ["Lead (bounce)", "Bass (bounce)"] {
        let t = doc
            .song
            .tracks
            .iter()
            .find(|t| doc.device(&t.device).is_some_and(|d| d.name == name))
            .unwrap();
        assert!(t.is_audio());
        assert_eq!(t.lanes[0].clips[0].start, 0);
    }
    // The audio is the stem of the strip, to the bit (the tail is the freeze tail's).
    let tail = FREEZE_TAIL_SECONDS;
    assert_eq!(
        asset_of(&c, "Lead (bounce)"),
        stem_hash(&c, "lead", StemStrip::Full, tail)
    );
    assert_eq!(
        asset_of(&c, "Bass (bounce)"),
        stem_hash(&c, "bass", StemStrip::Full, tail)
    );
    assert!(!c.freeze_busy());
    c.undo();
    assert_eq!(c.doc().song.tracks.len(), tracks, "one undo step for both");
    c.redo();
    assert_eq!(c.doc().song.tracks.len(), tracks + 2);
}

#[test]
fn bouncing_the_same_channels_again_gives_the_same_audio() {
    let mut c = core();
    c.toggle_bounce_mutes_originals();
    select_strips(&mut c, &["lead"]);
    c.bounce_channels(StemStrip::Full);
    c.wait_background();
    let first = asset_of(&c, "Lead (bounce)");
    c.bounce_channels(StemStrip::Full);
    c.wait_background();
    // Two tracks of that name now, both the same audio.
    let doc = c.doc();
    let same: Vec<String> = doc
        .song
        .tracks
        .iter()
        .filter(|t| {
            doc.device(&t.device)
                .is_some_and(|d| d.name == "Lead (bounce)")
        })
        .map(|t| match &t.lanes[0].clips[0].content {
            ClipContent::Audio(a) => a.asset.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(same.len(), 2);
    assert!(same.iter().all(|a| *a == first));
}

#[test]
fn a_bounce_before_the_fader_ignores_the_fader_and_a_dry_one_the_whole_strip() {
    let mut c = core();
    c.toggle_bounce_mutes_originals();
    select_strips(&mut c, &["lead"]);
    c.bounce_channels(StemStrip::PreFader);
    c.wait_background();
    let before = asset_of(&c, "Lead (bounce before fader)");
    assert_eq!(
        before,
        stem_hash(&c, "lead", StemStrip::PreFader, FREEZE_TAIL_SECONDS)
    );
    // The fader pulled down changes the strip, not the signal before it.
    let channel = channel_of(&c, "lead");
    c.apply_command(Command::SetParam {
        key: channel,
        param: "fader".into(),
        value: 0.3,
        merge: None,
    })
    .unwrap();
    c.bounce_channels(StemStrip::PreFader);
    c.wait_background();
    let doc = c.doc();
    let hashes: Vec<String> = doc
        .song
        .tracks
        .iter()
        .filter(|t| {
            doc.device(&t.device)
                .is_some_and(|d| d.name == "Lead (bounce before fader)")
        })
        .map(|t| match &t.lanes[0].clips[0].content {
            ClipContent::Audio(a) => a.asset.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(hashes, [before.clone(), before.clone()]);
    c.bounce_channels(StemStrip::Full);
    c.wait_background();
    assert_ne!(
        asset_of(&c, "Lead (bounce)"),
        before,
        "the fader is in the strip"
    );
    // The dry bounce is the source before the reverb insert and the strip.
    c.bounce_channels(StemStrip::Dry);
    c.wait_background();
    let dry = asset_of(&c, "Lead (dry bounce)");
    assert_ne!(dry, before);
    assert_eq!(
        dry,
        stem_hash(&c, "lead", StemStrip::Dry, FREEZE_TAIL_SECONDS)
    );
}

#[test]
fn nothing_selected_or_a_silent_strip_adds_nothing_and_says_so() {
    let mut c = core();
    c.bounce_channels(StemStrip::Full);
    assert!(
        c.last_rejection()
            .is_some_and(|m| m.contains("Select the mixer channels")),
        "{:?}",
        c.last_rejection()
    );
    assert!(!c.freeze_menu().can_bounce_channels);
    // A silent channel: nothing to add, and it is named.
    let tracks = c.doc().song.tracks.len();
    select_strips(&mut c, &["pad"]);
    c.bounce_channels(StemStrip::Full);
    c.wait_background();
    assert_eq!(c.doc().song.tracks.len(), tracks);
    assert!(
        c.last_rejection()
            .is_some_and(|m| m.contains("silent: Pad")),
        "{:?}",
        c.last_rejection()
    );
}

#[test]
fn a_tempo_change_while_the_channels_render_throws_the_render_away() {
    let mut c = core();
    select_strips(&mut c, &["lead"]);
    let tracks = c.doc().song.tracks.len();
    c.bounce_channels(StemStrip::Full);
    c.apply_command(Command::Song(SongCommand::SetTempoMap(vec![
        atomik_model::TempoEvent::step(0, 90.0),
    ])))
    .unwrap();
    c.wait_background();
    assert_eq!(c.doc().song.tracks.len(), tracks);
    assert!(
        c.last_rejection()
            .is_some_and(|m| m.contains("tempo or the meter changed")),
        "{:?}",
        c.last_rejection()
    );
}

fn select_lead_clip(c: &mut AppCore<RecordingSink>) -> ClipId {
    let id = c.doc().song.track(&key("lead")).unwrap().lanes[0].clips[0].id;
    c.arrangement_mut().set_selected_clips(&[id]);
    id
}

#[test]
fn bounce_clip_to_sampler_adds_a_sampler_with_the_sample_in_one_undo_step() {
    let mut c = core();
    let devices = c.doc().devices.len();
    select_lead_clip(&mut c);
    c.view_mut().set_selected(None);
    c.bounce_clips_to_sampler();
    c.wait_background();
    // The sampler and its channel strip.
    assert_eq!(
        c.doc().devices.len(),
        devices + 2,
        "{:?}",
        c.last_rejection()
    );
    let sampler = c
        .doc()
        .devices
        .iter()
        .find(|d| d.type_id == "atomik.sampler")
        .expect("a new sampler");
    assert_eq!(sampler.zones.len(), 1);
    // The sample is the render of the clip through the track, as Bounce in Place makes it.
    let sample = sampler.zones[0].asset.clone();
    c.bounce_in_place(false);
    c.wait_background();
    assert_eq!(asset_of(&c, "Lead (bounce)"), sample);
    // The bounce in place is one step, the sampler and its zone another.
    c.undo();
    c.undo();
    assert_eq!(
        c.doc().devices.len(),
        devices,
        "the sampler and its zone are one step"
    );
}

#[test]
fn bounce_clip_to_sampler_uses_the_selected_sampler() {
    let mut c = core();
    c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
        index: usize::MAX,
        source: CreateSource::Type("atomik.sampler".into()),
        key: Some(key("keys")),
        options: CreateOptions::default(),
    }))
    .unwrap();
    let devices = c.doc().devices.len();
    select_lead_clip(&mut c);
    c.view_mut().set_selected(Some(key("keys")));
    c.bounce_clips_to_sampler();
    c.wait_background();
    assert_eq!(c.doc().devices.len(), devices, "no new device");
    assert_eq!(c.doc().device(&key("keys")).unwrap().zones.len(), 1);
    c.undo();
    assert!(c.doc().device(&key("keys")).unwrap().zones.is_empty());
}

#[test]
fn bounce_clip_to_file_writes_the_render_as_a_wav_file() {
    let mut c = core();
    select_lead_clip(&mut c);
    let dir = std::env::temp_dir().join(format!("atomik-bounce-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("lead.wav");
    let tracks = c.doc().song.tracks.len();
    c.bounce_clips_to_file(&path);
    c.wait_background();
    assert_eq!(c.doc().song.tracks.len(), tracks, "no track is added");
    let audio = atomik_audio_file::read_wav_f32(&path).expect("the file");
    assert_eq!(audio.channels.len(), 2);
    assert_eq!(audio.sample_rate, c.doc().sample_rate);
    // The same audio as Bounce in Place renders.
    c.bounce_in_place(false);
    c.wait_background();
    assert_eq!(asset_of(&c, "Lead (bounce)"), content_hash(&audio));
    assert!(!dir.join("lead.wav.partial").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bounce_clip_to_file_into_a_missing_folder_says_so() {
    let mut c = core();
    select_lead_clip(&mut c);
    let path = std::env::temp_dir()
        .join(format!("atomik-no-such-{}", std::process::id()))
        .join("x.wav");
    c.bounce_clips_to_file(&path);
    c.wait_background();
    assert!(
        c.last_rejection()
            .is_some_and(|m| m.contains("cannot write")),
        "{:?}",
        c.last_rejection()
    );
    assert!(!path.exists());
}

// ------------------------------------------------------------------ mute originals

/// The master mix of the session's document (the bundle holds the bounced audio).
fn mix_of(c: &AppCore<RecordingSink>) -> Vec<Vec<f32>> {
    // No bundle before the first bounce: the song holds no audio then.
    let bundle = c.bundle_clone();
    atomik_render::project::render_doc_in(
        c.doc(),
        &atomik_render::default_registry(),
        &ProjectOptions {
            host_block: std::num::NonZeroUsize::new(512).unwrap(),
            workers: 0,
            loop_count: None,
        },
        bundle.as_ref().map(|b| b.root()),
    )
    .unwrap()
    .channels
}

fn muted(c: &AppCore<RecordingSink>, source: &str) -> bool {
    c.doc()
        .param_value(&channel_of(c, source), "mute", &c.registry)
        .is_some_and(|v| v >= 0.5)
}

#[test]
fn bounce_channels_mutes_the_originals_by_default_in_the_same_undo_step() {
    let mut c = core();
    assert!(c.bounce_mutes_originals() && c.freeze_menu().mute_channels);
    let tracks = c.doc().song.tracks.len();
    select_strips(&mut c, &["lead", "bass"]);
    c.bounce_channels(StemStrip::Full);
    c.wait_background();
    assert_eq!(c.doc().song.tracks.len(), tracks + 2);
    assert!(muted(&c, "lead") && muted(&c, "bass") && !muted(&c, "pad"));
    assert!(
        c.last_rejection()
            .is_some_and(|m| m.contains("originals muted")),
        "{:?}",
        c.last_rejection()
    );
    // One undo brings back the tracks and the sound of the originals.
    c.undo();
    assert_eq!(c.doc().song.tracks.len(), tracks);
    assert!(!muted(&c, "lead") && !muted(&c, "bass"));
    c.redo();
    assert_eq!(c.doc().song.tracks.len(), tracks + 2);
    assert!(muted(&c, "lead") && muted(&c, "bass"));
}

#[test]
fn bounce_channels_keeps_the_originals_when_mute_originals_is_off() {
    let mut c = core();
    c.toggle_bounce_mutes_originals();
    assert!(!c.bounce_mutes_originals());
    select_strips(&mut c, &["lead"]);
    c.bounce_channels(StemStrip::Full);
    c.wait_background();
    assert!(!muted(&c, "lead"));
}

#[test]
fn bounce_channels_leaves_an_already_muted_strip_alone() {
    let mut c = core();
    let lead = channel_of(&c, "lead");
    c.apply_command(Command::SetParam {
        key: lead,
        param: "mute".into(),
        value: 1.0,
        merge: None,
    })
    .unwrap();
    select_strips(&mut c, &["lead", "bass"]);
    c.bounce_channels(StemStrip::Full);
    c.wait_background();
    assert!(muted(&c, "lead") && muted(&c, "bass"));
    c.undo();
    assert!(muted(&c, "lead"), "the first mute is not part of the step");
    assert!(!muted(&c, "bass"));
}

#[test]
fn the_mix_after_a_bounce_with_the_originals_muted_is_the_mix_before() {
    let mut c = core();
    let before = mix_of(&c);
    select_strips(&mut c, &["lead", "bass"]);
    c.bounce_channels(StemStrip::Full);
    c.wait_background();
    let after = mix_of(&c);
    assert_eq!(before.len(), after.len());
    let frames = before[0].len();
    assert!(after[0].len() >= frames);
    let mut peak = 0.0f32;
    let mut worst = 0.0f32;
    for (b, a) in before.iter().zip(&after) {
        for (x, y) in b.iter().zip(a) {
            peak = peak.max(x.abs());
            worst = worst.max((x - y).abs());
        }
    }
    assert!(peak > 0.01, "the song makes sound: {peak}");
    assert!(
        worst <= peak * 1e-4,
        "the mix moved by {worst} for a peak of {peak}"
    );
}
