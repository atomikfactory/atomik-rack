//! `WorkflowCommand::ImportProject`: instrument and audio tracks, their clips, the tempo and
//! meter maps and the loop of another DAW's song in one undo step, and the rejections that leave
//! the document alone.

mod common;

use atomik_core::{MeterEvent, PPQ};
use atomik_device_sdk::PluginStateBlob;
use atomik_model::song::TempoEvent;
use atomik_model::{
    ClipContent, Command, CreateSource, Document, ProjectAudioClip, ProjectImport, ProjectTrack,
    ProjectTrackContent, WorkflowCommand,
};
use common::audio::*;
use common::song::*;
use common::*;

const BAR: i64 = PPQ * 4;

fn notes_track(name: &str, clips: Vec<atomik_model::Clip>) -> ProjectTrack {
    ProjectTrack {
        name: name.to_owned(),
        content: ProjectTrackContent::Notes {
            source: CreateSource::Type(SYNTH.to_owned()),
            state: None,
            clips,
        },
    }
}

fn audio_track(name: &str, clips: Vec<ProjectAudioClip>) -> ProjectTrack {
    ProjectTrack {
        name: name.to_owned(),
        content: ProjectTrackContent::Audio { clips },
    }
}

fn audio_clip(start: i64, length: i64, n: u8, source_offset: u64) -> ProjectAudioClip {
    ProjectAudioClip {
        start,
        length,
        asset: hash(n),
        source_offset,
        gain_db: 0.0,
    }
}

fn run(
    d: &mut Document,
    reg: &atomik_device_sdk::Registry,
    i: ProjectImport,
) -> Result<(), String> {
    d.apply(Command::Workflow(WorkflowCommand::ImportProject(i)), reg)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[test]
fn a_whole_arrangement_comes_in_one_undo_step() {
    let reg = audio_registry();
    let mut d = with_assets(&reg);
    let before = d.doc().clone();
    let import = ProjectImport {
        tracks: vec![
            notes_track(
                "SubTractor 1",
                vec![
                    notes_clip(
                        0,
                        2 * BAR,
                        vec![note(0, PPQ, 60, 0.8), note(PPQ, PPQ, 62, 0.5)],
                    ),
                    notes_clip(2 * BAR, 2 * BAR, vec![note(0, PPQ, 60, 0.8)]),
                ],
            ),
            audio_track(
                "Audio Track 1",
                vec![
                    audio_clip(BAR, BAR, 1, 0),
                    audio_clip(4 * BAR, BAR, 1, 24_000),
                ],
            ),
        ],
        tempo: Some(vec![
            TempoEvent::step(0, 120.0),
            TempoEvent::step(2 * BAR, 140.0),
            TempoEvent {
                tick: 4 * BAR,
                bpm: 140.0,
                ramp: true,
            },
            TempoEvent::step(6 * BAR, 100.0),
        ]),
        meter: Some(vec![MeterEvent::new(1, 4, 4), MeterEvent::new(8, 3, 4)]),
        loop_range: Some((BAR, 3 * BAR)),
    };
    run(&mut d, &reg, import).unwrap();
    let doc = d.doc();
    assert_eq!(doc.song.tracks.len(), before.song.tracks.len() + 2);
    let added = &doc.song.tracks[before.song.tracks.len()..];
    let names: Vec<_> = added
        .iter()
        .map(|t| doc.device(&t.device).unwrap().name.clone())
        .collect();
    assert_eq!(names, ["SubTractor 1", "Audio Track 1"]);
    assert!(added.iter().all(|t| !t.armed));
    let notes = &added[0].lanes[0].clips;
    assert_eq!(notes.len(), 2);
    assert_eq!((notes[1].start, notes[1].length), (2 * BAR, 2 * BAR));
    let ClipContent::Notes(n) = &notes[0].content else {
        panic!("notes")
    };
    assert_eq!(n.len(), 2);
    let audio = &added[1].lanes[0].clips;
    assert_eq!(audio.len(), 2);
    let ClipContent::Audio(a) = &audio[1].content else {
        panic!("audio")
    };
    assert_eq!((audio[1].start, a.source_offset), (4 * BAR, 24_000));
    assert_eq!(doc.song.tempo.len(), 4);
    assert!(doc.song.tempo[2].ramp);
    assert_eq!(doc.song.meter.len(), 2);
    assert_eq!(doc.song.loop_range, (BAR, 3 * BAR));
    assert!(doc.song.end >= 5 * BAR);

    d.undo().unwrap();
    assert_eq!(d.doc(), &before, "one undo removes everything");
    d.redo().unwrap();
    assert_eq!(d.doc().song.tracks.len(), before.song.tracks.len() + 2);
}

#[test]
fn a_track_can_play_a_plugin_with_its_saved_state() {
    let mut reg = audio_registry();
    common::plugin::register_plugins(&mut reg);
    let mut d = with_assets(&reg);
    let before = d.doc().clone();
    let import = ProjectImport {
        tracks: vec![ProjectTrack {
            name: "Bass".into(),
            content: ProjectTrackContent::Notes {
                source: CreateSource::Plugin {
                    plugin: common::plugin::synth_ref(),
                    layout: common::plugin::synth_layout(),
                    path_hint: None,
                },
                state: Some(PluginStateBlob(b"saved by the other song".to_vec())),
                clips: vec![notes_clip(0, BAR, vec![note(0, PPQ, 36, 0.8)])],
            },
        }],
        ..ProjectImport::default()
    };
    run(&mut d, &reg, import).unwrap();
    let doc = d.doc();
    let t = doc.song.tracks.last().unwrap();
    let dev = doc.device(&t.device).unwrap();
    assert_eq!(dev.name, "Bass");
    let plugin = dev.plugin.as_ref().expect("a plugin device");
    assert_eq!(plugin.plugin_ref(), common::plugin::synth_ref());
    assert_eq!(
        plugin.state.as_deref().map(|s| s.0.as_slice()),
        Some(&b"saved by the other song"[..])
    );
    assert_eq!(t.lanes[0].clips.len(), 1);
    d.undo().unwrap();
    assert_eq!(d.doc(), &before);
}

#[test]
fn rejected_imports_change_nothing() {
    let reg = audio_registry();
    let mut d = with_assets(&reg);
    let before = d.doc().clone();
    // An asset that is not registered.
    let bad_asset = ProjectImport {
        tracks: vec![
            notes_track("ok", vec![notes_clip(0, BAR, vec![note(0, PPQ, 60, 0.8)])]),
            audio_track("bad", vec![audio_clip(0, BAR, 9, 0)]),
        ],
        ..ProjectImport::default()
    };
    assert!(run(&mut d, &reg, bad_asset).is_err());
    // A tempo map that does not start at 0.
    let bad_tempo = ProjectImport {
        tempo: Some(vec![TempoEvent::step(BAR, 120.0)]),
        ..ProjectImport::default()
    };
    assert!(run(&mut d, &reg, bad_tempo).is_err());
    assert!(run(&mut d, &reg, ProjectImport::default()).is_err());
    assert_eq!(d.doc(), &before);
}
