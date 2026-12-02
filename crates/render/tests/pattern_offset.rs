//! The pattern offset of a pattern clip, end to end: a clip with offset `n` plays its pattern
//! rotated by `n` steps (the render equals that of a pattern whose steps were rotated by hand), at
//! any block size and worker count; an offset of 0 changes nothing, byte for byte; the lane the
//! clips make yields to a `step.offset` lane of the track; a saved project plays the same.
atomik_testkit::install_alloc_guard!();

mod common;

use atomik_core::PPQ;
use atomik_model::song::flatten_pattern_offsets;
use atomik_model::{
    AutomationPoint, Clip, ClipContent, ClipId, Command, Curve, DeviceKey, Document, PatternDoc,
    RackDoc, SocketRef, SongCommand, StepDoc, empty_doc, load_project, save_project,
};
use atomik_render::default_registry;
use atomik_render::project::{ProjectOptions, song_input};
use std::num::NonZeroUsize;

const BAR: i64 = 4 * PPQ;
/// The pattern clip is longer than the song, so it also covers the tail the bounce renders after the end.
const CLIP: i64 = 4 * BAR;
const SEQ: &str = "atomik.step-sequencer";
const SYNTH: &str = "atomik.poly-synth";
const KEYS: [u8; 4] = [48, 55, 60, 67];

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_owned())
}

fn apply(d: &mut Document, c: Command) {
    d.apply(c.clone(), &default_registry())
        .unwrap_or_else(|e| panic!("{c:?}: {e}"));
}

fn sock(d: &str, s: &str) -> SocketRef {
    SocketRef {
        device: key(d),
        socket: s.to_owned(),
    }
}

fn clip(start: i64, length: i64, pattern_offset: u8, content: ClipContent) -> Clip {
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
        pattern_offset,
        controllers: Vec::new(),
        name: None,
        color: None,
        grid: None,
        content,
    }
}

/// A four-step pattern, one sixteenth a step, whose step `i` plays `KEYS[(i + shift) % 4]`.
fn pattern(shift: usize) -> PatternDoc {
    let mut p = PatternDoc::new("Four");
    p.length = 4;
    for i in 0..4 {
        p.steps[i] = StepDoc {
            on: true,
            key: KEYS[(i + shift) % 4],
            velocity: 100,
            gate: 80,
            prob: 100,
            tie: false,
        };
    }
    p
}

/// A sequencer into a synth. The sequencer has a track with a pattern lane that holds one clip
/// of `CLIP` ticks with `offset` (`None`: no pattern lane at all); its pattern is rotated by `shift`.
fn song(shift: usize, offset: Option<u8>) -> Document {
    let mut d = Document::new(empty_doc());
    for (i, (t, k)) in [(SEQ, "q"), (SYNTH, "s")].into_iter().enumerate() {
        apply(
            &mut d,
            Command::AddDevice {
                index: i,
                type_id: t.into(),
                key: Some(key(k)),
            },
        );
    }
    apply(
        &mut d,
        Command::Connect(atomik_model::Cable {
            from: sock("q", "notes_out"),
            to: sock("s", "notes_in"),
        }),
    );
    apply(
        &mut d,
        Command::SetPattern {
            device: key("q"),
            index: 0,
            pattern: pattern(shift),
            merge: None,
        },
    );
    apply(
        &mut d,
        Command::Song(SongCommand::AddTrack { device: key("q") }),
    );
    if let Some(offset) = offset {
        apply(
            &mut d,
            Command::Song(SongCommand::AddAutomationLane {
                device: key("q"),
                param: "pattern".into(),
            }),
        );
        apply(
            &mut d,
            Command::Song(SongCommand::AddClip {
                device: key("q"),
                lane: 1,
                clip: clip(
                    0,
                    CLIP,
                    offset,
                    ClipContent::Automation(vec![AutomationPoint {
                        tick: 0,
                        value: 1.0,
                        curve: Curve::Step,
                    }]),
                ),
            }),
        );
    }
    apply(&mut d, Command::Song(SongCommand::SetSongEnd(2 * BAR)));
    d
}

fn bounce(doc: &RackDoc, block: usize, workers: u16) -> Vec<f32> {
    let options = ProjectOptions {
        host_block: NonZeroUsize::new(block).unwrap(),
        workers,
        loop_count: None,
    };
    common::render_guarded(doc, &default_registry(), &options)
        .unwrap()
        .channels
        .remove(0)
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|s| s.to_bits()).collect()
}

#[test]
fn a_clip_with_offset_n_plays_the_pattern_rotated_by_n_steps_at_any_block_size() {
    let flat = bounce(song(0, None).doc(), 64, 0);
    assert!(flat.iter().any(|s| s.abs() > 0.01), "the song makes sound");
    for n in 1..4u8 {
        // The clip starts on a bar line (a whole number of passes), so it plays step n first.
        let rotated = bounce(song(usize::from(n), None).doc(), 64, 0);
        assert_ne!(bits(&rotated), bits(&flat), "rotating changes the sound");
        let doc = song(0, Some(n));
        for (block, workers) in [(64, 0), (333, 2), (1024, 1)] {
            assert_eq!(
                bits(&bounce(doc.doc(), block, workers)),
                bits(&rotated),
                "offset {n} block {block} workers {workers}"
            );
        }
    }
}

#[test]
fn an_offset_of_zero_renders_byte_for_byte_as_a_song_without_the_clip() {
    let without = bounce(song(0, None).doc(), 64, 0);
    let zero = song(0, Some(0));
    for (block, workers) in [(64, 0), (333, 2), (1024, 1)] {
        assert_eq!(
            bits(&bounce(zero.doc(), block, workers)),
            bits(&without),
            "block {block}"
        );
    }
    // And the song input has no step offset lane at all.
    assert!(lanes_of_offset(zero.doc()).is_empty());
}

/// The engine lanes of the `step.offset` param of the sequencer in `doc`.
fn lanes_of_offset(doc: &RackDoc) -> Vec<Vec<(i64, f32)>> {
    let reg = default_registry();
    let seq = key("q");
    let input = song_input(doc, &reg, |k| {
        (k == &seq).then_some(atomik_engine::DeviceInstanceId(1))
    });
    let param = reg
        .get(SEQ)
        .unwrap()
        .descriptor
        .param_by_key("step.offset")
        .unwrap()
        .id;
    input
        .tracks
        .iter()
        .flat_map(|t| t.automation.iter())
        .filter(|a| a.param == param)
        .map(|a| a.points.iter().map(|p| (p.tick.0, p.value)).collect())
        .collect()
}

#[test]
fn the_song_input_holds_the_offset_for_the_clip_and_brings_it_in_a_batch_early() {
    let doc = song(0, Some(3));
    let lanes = lanes_of_offset(doc.doc());
    assert_eq!(lanes.len(), 1);
    let want = flatten_pattern_offsets(&doc.doc().song.tracks[0], 1, 0);
    assert_eq!(want, vec![(0, 3.0, Curve::Step), (CLIP, 0.0, Curve::Step)]);
    // The lane's change back to 0 is earlier than the end of the clip by under a step (a batch
    // at the song's tempo and rate, rounded up) and later than a quarter of one.
    let (first, last) = (lanes[0][0], *lanes[0].last().unwrap());
    assert_eq!(first, (0, 3.0));
    assert_eq!(last.1, 0.0);
    let lead = CLIP - last.0;
    assert!((1..1280).contains(&lead), "lead {lead}");
}

#[test]
fn a_step_offset_lane_of_the_track_wins_over_the_clips() {
    let mut d = song(0, Some(3));
    apply(
        &mut d,
        Command::Song(SongCommand::AddAutomationLane {
            device: key("q"),
            param: "step.offset".into(),
        }),
    );
    apply(
        &mut d,
        Command::Song(SongCommand::AddClip {
            device: key("q"),
            lane: 2,
            clip: clip(
                0,
                2 * BAR,
                0,
                ClipContent::Automation(vec![AutomationPoint {
                    tick: 0,
                    value: 1.0,
                    curve: Curve::Step,
                }]),
            ),
        }),
    );
    // One lane, the track's own: the same render as a rotation by one step.
    assert_eq!(lanes_of_offset(d.doc()), vec![vec![(0, 1.0)]]);
    assert_eq!(
        bits(&bounce(d.doc(), 128, 0)),
        bits(&bounce(song(1, None).doc(), 128, 0))
    );
}

#[test]
fn a_saved_project_with_an_offset_plays_the_same() {
    let d = song(0, Some(2));
    let text = save_project(d.doc());
    assert!(text.contains("\"pattern_offset\": 2"), "{text}");
    let loaded = load_project(&text, &default_registry()).unwrap();
    assert_eq!(&loaded, d.doc());
    assert_eq!(
        bits(&bounce(&loaded, 256, 0)),
        bits(&bounce(d.doc(), 256, 0))
    );
}
