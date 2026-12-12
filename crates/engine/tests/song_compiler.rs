//! The incremental song compiler equals a full compile after every edit of a random edit
//! sequence (move or rewrite clips, add and remove tracks, tempo changes, mute, automation,
//! invalid notes), and an edit of one track recompiles only that track.

use atomik_core::{MeterEvent, ParamId, Tempo, Ticks};
use atomik_device_sdk::SocketId;
use atomik_engine::{
    DeviceInstanceId, SongAutomation, SongCompiler, SongCurve, SongInput, SongNote, SongPoint,
    SongTempo, SongTrack, compile_song,
};
use proptest::prelude::*;

fn track(device: u32, notes: Vec<SongNote>) -> SongTrack {
    SongTrack {
        device: DeviceInstanceId(device),
        notes_socket: SocketId(0),
        notes,
        automation: Vec::new(),
        chase: true,
        controllers: Vec::new(),
        expression: Vec::new(),
    }
}

fn note(tick: i64, length: i64, key: u8) -> SongNote {
    SongNote {
        tick: Ticks(tick),
        length,
        key,
        velocity: 0.8,
    }
}

fn input(tracks: Vec<SongTrack>, bpm: f64) -> SongInput {
    SongInput {
        tracks,
        tempo: vec![SongTempo {
            tick: Ticks(0),
            tempo: Tempo::new(bpm).unwrap(),
            ramp: false,
        }],
        meter: vec![MeterEvent::new(1, 4, 4)],
        audio: Vec::new(),
        assets: Vec::new(),
        harmony: Default::default(),
    }
}

/// A full compile and the incremental one agree (content or error).
fn same(compiler: &mut SongCompiler, input: &SongInput) {
    let full = compile_song(input);
    let incremental = compiler.compile(input);
    match (full, incremental) {
        (Ok(a), Ok(b)) => assert!(a.content_eq(&b), "incremental differs from a full compile"),
        (Err(a), Err(b)) => assert_eq!(a, b),
        (a, b) => panic!("outcome differs: full {a:?} incremental {b:?}"),
    }
}

#[derive(Debug, Clone)]
enum Edit {
    /// Rewrite a track's notes.
    Rewrite(usize, Vec<(i64, i64, u8)>),
    /// Move every note of a track by a tick offset.
    Move(usize, i64),
    AddTrack(u32),
    RemoveTrack(usize),
    Tempo(u16),
    /// Mute: the track leaves the input; the next `Unmute` brings it back.
    Mute(usize),
    Unmute,
    Automate(usize, Vec<(i64, f32)>),
    /// An invalid note (zero length): the compile must fail the same way.
    Invalid(usize),
}

fn arb_notes() -> impl Strategy<Value = Vec<(i64, i64, u8)>> {
    prop::collection::vec((0i64..4000, 1i64..600, 30u8..90), 0..24)
}

fn arb_edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        (0usize..6, arb_notes()).prop_map(|(t, n)| Edit::Rewrite(t, n)),
        (0usize..6, -300i64..900).prop_map(|(t, d)| Edit::Move(t, d)),
        (0u32..8).prop_map(Edit::AddTrack),
        (0usize..6).prop_map(Edit::RemoveTrack),
        (30u16..300).prop_map(Edit::Tempo),
        (0usize..6).prop_map(Edit::Mute),
        Just(Edit::Unmute),
        (
            0usize..6,
            prop::collection::vec((0i64..4000, 0.0f32..1.0), 0..6)
        )
            .prop_map(|(t, p)| Edit::Automate(t, p)),
        (0usize..6).prop_map(Edit::Invalid),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// After every edit the incremental result equals a full compile.
    #[test]
    fn incremental_compile_equals_full_compile_after_every_edit(
        start in prop::collection::vec(arb_notes(), 1..5),
        edits in prop::collection::vec(arb_edit(), 1..24),
    ) {
        let mut tracks: Vec<SongTrack> = start
            .iter()
            .enumerate()
            .map(|(k, n)| track(k as u32, n.iter().map(|&(t, l, key)| note(t, l, key)).collect()))
            .collect();
        let mut muted: Vec<SongTrack> = Vec::new();
        let mut bpm = 120.0;
        let mut compiler = SongCompiler::new();
        same(&mut compiler, &input(tracks.clone(), bpm));
        for edit in edits {
            let mut bad = None;
            match edit {
                Edit::Rewrite(t, n) => {
                    if let Some(tr) = tracks.get_mut(t) {
                        tr.notes = n.iter().map(|&(t, l, k)| note(t, l, k)).collect();
                    }
                }
                Edit::Move(t, d) => {
                    if let Some(tr) = tracks.get_mut(t) {
                        for n in &mut tr.notes {
                            n.tick = Ticks((n.tick.0 + d).max(0));
                        }
                    }
                }
                Edit::AddTrack(id) => tracks.push(track(id, vec![note(0, 100, 60)])),
                Edit::RemoveTrack(t) => {
                    if t < tracks.len() {
                        tracks.remove(t);
                    }
                }
                Edit::Tempo(b) => bpm = f64::from(b),
                Edit::Mute(t) => {
                    if t < tracks.len() {
                        muted.push(tracks.remove(t));
                    }
                }
                Edit::Unmute => tracks.extend(muted.pop()),
                Edit::Automate(t, pts) => {
                    if let Some(tr) = tracks.get_mut(t) {
                        tr.automation = vec![SongAutomation {
                            param: ParamId(1),
                            points: pts
                                .iter()
                                .map(|&(tick, value)| SongPoint {
                                    tick: Ticks(tick),
                                    value,
                                    curve: SongCurve::Linear,
                                })
                                .collect(),
                        }];
                    }
                }
                Edit::Invalid(t) => {
                    if let Some(tr) = tracks.get(t) {
                        let mut broken = tr.clone();
                        broken.notes.push(note(10, 0, 60));
                        bad = Some((t, broken));
                    }
                }
            }
            if let Some((t, broken)) = bad {
                let mut with_bad = tracks.clone();
                with_bad[t] = broken;
                same(&mut compiler, &input(with_bad, bpm));
            }
            same(&mut compiler, &input(tracks.clone(), bpm));
        }
    }
}

#[test]
fn one_edited_track_is_the_only_one_recompiled() {
    let mut tracks: Vec<SongTrack> = (0..40)
        .map(|k| {
            track(
                k,
                (0..50)
                    .map(|i| note(i * 100, 50, 40 + (i % 30) as u8))
                    .collect(),
            )
        })
        .collect();
    let mut compiler = SongCompiler::new();
    compiler.compile(&input(tracks.clone(), 120.0)).unwrap();
    assert_eq!(compiler.recompiled(), 40, "the first compile builds all");
    compiler.compile(&input(tracks.clone(), 120.0)).unwrap();
    assert_eq!(compiler.recompiled(), 0, "nothing changed");
    // A tempo change recompiles no track (tracks are in ticks) and still equals a full compile.
    same(&mut compiler, &input(tracks.clone(), 90.0));
    assert_eq!(compiler.recompiled(), 0);
    tracks[7].notes[3].tick = Ticks(12_345);
    same(&mut compiler, &input(tracks.clone(), 90.0));
    assert_eq!(compiler.recompiled(), 1, "only the moved clip's track");
    tracks.remove(0);
    same(&mut compiler, &input(tracks, 90.0));
    assert_eq!(
        compiler.recompiled(),
        0,
        "a removed track recompiles nothing"
    );
}
