//! A first beat, built the way the First Beat tour builds it (a new Drum machine with its starter
//! kit, a one-bar pattern, a Mono Bass with four notes), bounces near the loudness of finished
//! music: a producer who has just heard the example songs must not find the beat 14 LU quieter.

use super::*;
use crate::sink::RecordingSink;
use atomik_core::PPQ;
use atomik_model::{
    Clip, ClipContent, CreateOptions, CreateSource, Note, WorkflowCommand, new_project_doc, pad_key,
};
use atomik_render::default_registry;
use atomik_render::loudness::measure;
use atomik_render::project::{ProjectOptions, render_doc_in};

const BAR: i64 = 4 * PPQ;
const S16: i64 = PPQ / 4;

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_owned())
}

fn clip(notes: Vec<Note>) -> Clip {
    Clip {
        id: ClipId(0),
        start: 0,
        length: BAR,
        offset: 0,
        loop_length: None,
        muted: false,
        scale: None,
        param_lanes: Vec::new(),
        midi: Default::default(),
        groove: None,
        follow_song_key: true,
        pattern_offset: 0,
        controllers: Vec::new(),
        name: None,
        color: None,
        grid: None,
        content: ClipContent::Notes(notes.into()),
    }
}

/// The song the tour leads to: drums (kick, snare, hats) and four bass notes, one bar.
fn first_beat() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), new_project_doc(), None);
    for (k, ty) in [
        ("drums", "atomik.drum-machine"),
        ("bass", "atomik.mono-bass"),
    ] {
        c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
            index: usize::MAX,
            source: CreateSource::Type(ty.into()),
            key: Some(key(k)),
            options: CreateOptions::default(),
        }))
        .unwrap();
    }
    let mut drums: Vec<Note> = Vec::new();
    for step in [0, 8] {
        drums.push(Note::new(step * S16, S16, pad_key(1), 0.8));
    }
    for step in [4, 12] {
        drums.push(Note::new(step * S16, S16, pad_key(3), 0.8));
    }
    for step in (0..16).step_by(2) {
        drums.push(Note::new(step * S16, S16, pad_key(7), 0.8));
    }
    drums.sort_by_key(|n| (n.tick, n.key));
    let bass: Vec<Note> = [36u8, 36, 39, 41]
        .iter()
        .enumerate()
        .map(|(i, k)| Note::new(i as i64 * PPQ, PPQ, *k, 0.8))
        .collect();
    for (k, notes) in [("drums", drums), ("bass", bass)] {
        c.apply_command(Command::Song(SongCommand::AddClip {
            device: key(k),
            lane: 0,
            clip: clip(notes),
        }))
        .unwrap();
    }
    c
}

fn levels(c: &AppCore<RecordingSink>) -> (f32, f32) {
    let rendered = render_doc_in(
        c.doc(),
        &default_registry(),
        &ProjectOptions::default(),
        None,
    )
    .unwrap();
    let audio = atomik_audio_file::AudioData::new(rendered.sample_rate, rendered.channels).unwrap();
    let r = measure(&audio);
    (
        r.integrated_lufs.unwrap_or(-99.0),
        r.sample_peak_dbfs.unwrap_or(0.0),
    )
}

#[test]
fn a_first_beat_bounces_near_the_loudness_of_finished_music() {
    let (lufs, peak) = levels(&first_beat());
    assert!(
        (-16.5..=-14.0).contains(&lufs),
        "a first beat should sit near -15 LUFS, not 14 LU under the demos: {lufs:.1} LUFS"
    );
    assert!(peak <= -1.0, "and keep headroom: peak {peak:.1} dBFS");
}

#[test]
fn the_new_instruments_carry_the_starter_levels() {
    let c = first_beat();
    let level = |k: &str| {
        c.doc()
            .device(&key(k))
            .unwrap()
            .params
            .get("master.level")
            .copied()
    };
    assert_eq!(
        level("drums"),
        Some(atomik_model::drum_starter::STARTER_DRUM_LEVEL_DB)
    );
    assert_eq!(
        level("bass"),
        Some(atomik_model::drum_starter::STARTER_BASS_LEVEL_DB)
    );
    // A bass the user sets a level on, or a synth, is not touched.
    let mut c = first_beat();
    c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
        index: usize::MAX,
        source: CreateSource::Type("atomik.poly-synth".into()),
        key: Some(key("lead")),
        options: CreateOptions::default(),
    }))
    .unwrap();
    assert_eq!(
        c.doc()
            .device(&key("lead"))
            .unwrap()
            .params
            .get("master.level"),
        None
    );
}
