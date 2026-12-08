//! The analysis tools through `ToolRegistry::call` on a small rendered song: the numbers are
//! there and in the documented format, the answers are the same on every run, the song does not
//! change, the work runs on a worker, the finding ids are stable and the limits hold.

use super::{Begun, ToolRegistry};
use crate::app_core::AppCore;
use crate::assist::analysis::{MAX_BARS, resolve_span};
use crate::assist::test_support::{begin, call};
use crate::assist::tools::AssistHost;
use crate::sink::RecordingSink;
use atomik_audio_file::{AudioData, write_wav_f32};
use atomik_core::PPQ;
use atomik_model::{
    Clip, ClipContent, ClipId, Command, ConsoleCommand, CreateOptions, CreateSource, DeviceKey,
    InsertEffect, Note, SongCommand, WorkflowCommand, new_project_doc,
};
use atomik_ui::ImportTarget;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

const BAR: i64 = 4 * PPQ;
const SYNTH: &str = "atomik.poly-synth";
const SR: u32 = 48_000;

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_owned())
}

fn sustained(note: u8) -> Clip {
    Clip {
        id: ClipId(0),
        start: 0,
        length: 4 * BAR,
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
        content: ClipContent::Notes(vec![Note::new(0, 2 * BAR, note, 0.9)].into()),
    }
}

/// The starter project with a Kick (C2), a Bass (D1, a compressor on its inserts) and a Pad, two
/// bars long.
pub(crate) fn song() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), new_project_doc(), None);
    for (k, name, note) in [
        ("kick", "Kick", 36u8),
        ("bass", "Bass", 26),
        ("pad", "Pad", 52),
    ] {
        c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
            index: usize::MAX,
            source: CreateSource::Type(SYNTH.into()),
            key: Some(key(k)),
            options: CreateOptions::default(),
        }))
        .unwrap();
        c.apply_command(Command::Rename {
            key: key(k),
            name: name.into(),
        })
        .unwrap();
        for (p, v) in [
            ("osc1.wave", 0.0f32),
            ("env.amp.attack", 5.0),
            ("env.amp.sustain", 1.0),
        ] {
            c.apply_command(Command::SetParam {
                key: key(k),
                param: p.into(),
                value: v,
                merge: None,
            })
            .unwrap();
        }
        c.apply_command(Command::Song(SongCommand::AddClip {
            device: key(k),
            lane: 0,
            clip: sustained(note),
        }))
        .unwrap();
    }
    let bass = c
        .doc()
        .console
        .channel_of(&key("bass"))
        .unwrap()
        .channel
        .clone();
    c.apply_command(Command::Console(ConsoleCommand::SetInsert {
        channel: bass,
        slot: 0,
        effect: Some(InsertEffect::New {
            type_id: "atomik.compressor".into(),
        }),
    }))
    .unwrap();
    c.apply_command(Command::Song(SongCommand::SetSongEnd(2 * BAR)))
        .unwrap();
    c.sink_mut().take();
    c
}

fn run(c: &mut AppCore<RecordingSink>, tools: &ToolRegistry, name: &str, args: Value) -> String {
    let r = call(c, tools, name, args);
    assert!(!r.is_error, "{name}: {}", r.content);
    r.content
}

/// The alias of a track by its device key.
fn track_alias(c: &mut AppCore<RecordingSink>, k: &str) -> String {
    AssistHost::sync_aliases(c);
    c.assist().aliases().track_alias(&key(k)).expect("alias")
}

#[test]
fn every_analysis_tool_answers_in_the_documented_format() {
    let mut c = song();
    begin(&mut c);
    let tools = ToolRegistry::new();
    let (bass, kick) = (track_alias(&mut c, "bass"), track_alias(&mut c, "kick"));
    let mix = run(&mut c, &tools, "check_mix", json!({}));
    assert!(mix.starts_with("MIXCHECK range=bars 1-2 strips="), "{mix}");
    assert!(
        mix.contains(&format!("FINDING f1 kind=bass_root strip={bass} root=")),
        "the bass root of D1 is under 40 Hz: {mix}"
    );
    assert!(mix.contains("fix=none") && mix.contains(" why=\""), "{mix}");
    let mask = run(&mut c, &tools, "masking", json!({"top": 3}));
    assert!(mask.starts_with("MASKING range=bars 1-2 tracks="), "{mask}");
    let meters = run(
        &mut c,
        &tools,
        "meters",
        json!({"range": {"from_bar": 1, "to_bar": 2}}),
    );
    assert!(
        meters.starts_with("METERS range=bars 1-2 source=master seconds=4.0"),
        "{meters}"
    );
    for part in [
        "\nLOUD M=",
        " LUFS LRA=",
        " dBTP SP=",
        "\nSTEREO corr=",
        "\nBANDS (dB",
        "\nTONAL target=Balanced",
    ] {
        assert!(meters.contains(part), "{part}: {meters}");
    }
    assert_eq!(
        meters
            .lines()
            .find(|l| l.starts_with("BANDS"))
            .unwrap()
            .matches(':')
            .count(),
        31,
        "the 31 third-octave bands"
    );
    let kb = run(&mut c, &tools, "kick_bass", json!({}));
    assert!(
        kb.starts_with(&format!("KICKBASS kick={kick} bass={bass} hits=")),
        "{kb}"
    );
    let energy = run(&mut c, &tools, "energy_map", json!({}));
    assert!(
        energy.starts_with("ENERGY sections=1 flags=0\nSECTION 1 name="),
        "{energy}"
    );
    let res = run(&mut c, &tools, "resonances", json!({"track": bass}));
    assert!(
        res.starts_with(&format!(
            "RESONANCES source={bass} range=bars 1-2 listened=4.0s found="
        )),
        "{res}"
    );
    let bounce = run(&mut c, &tools, "bounce_report", json!({}));
    assert!(
        bounce.starts_with("BOUNCE range=bars 1-2 seconds=4.00 rate=48000 channels=2"),
        "{bounce}"
    );
    for part in [
        "\nLEVELS peak=",
        "\nLOUD I=",
        "\nZONE punch=",
        "\nNOTE no file was written",
    ] {
        assert!(bounce.contains(part), "{part}: {bounce}");
    }
    // The eighth analysis of the request (no audio clip here: an error the model can read); the
    // ninth is refused by the limit.
    let eight = call(&mut c, &tools, "chords_from_audio", json!({}));
    assert!(
        eight.is_error && eight.content.contains("no audio clip"),
        "{}",
        eight.content
    );
    let nine = call(&mut c, &tools, "check_mix", json!({}));
    assert!(
        nine.is_error && nine.content.contains("8 analyses"),
        "{}",
        nine.content
    );
}

#[test]
fn the_same_song_gives_the_same_numbers_and_the_same_finding_ids() {
    let mut c = song();
    let tools = ToolRegistry::new();
    begin(&mut c);
    let first = run(&mut c, &tools, "check_mix", json!({}));
    let meters = run(&mut c, &tools, "meters", json!({}));
    let kb = run(&mut c, &tools, "kick_bass", json!({}));
    let ids = c.assist().findings().len();
    assert!(ids >= 1);
    c.assist_end_request();
    begin(&mut c);
    assert_eq!(
        first,
        run(&mut c, &tools, "check_mix", json!({})),
        "check_mix is deterministic"
    );
    assert_eq!(
        meters,
        run(&mut c, &tools, "meters", json!({})),
        "meters are deterministic"
    );
    assert_eq!(
        kb,
        run(&mut c, &tools, "kick_bass", json!({})),
        "kick_bass is deterministic"
    );
    assert_eq!(
        c.assist().findings().len(),
        ids,
        "the same findings keep their ids"
    );
    let f1 = c.assist().finding("f1").expect("f1 is stored");
    assert_eq!(f1.id, "f1");
    assert!(c.assist().finding("f99").is_none());
}

#[test]
fn an_analysis_changes_nothing_in_the_song() {
    let mut c = song();
    let (doc, revision, depth) = (
        c.doc().clone(),
        c.document().revision(),
        c.document().undo_depth(),
    );
    let tools = ToolRegistry::new();
    begin(&mut c);
    for (name, args) in [
        ("check_mix", json!({})),
        ("masking", json!({})),
        ("meters", json!({"at_bar": 2})),
        ("energy_map", json!({})),
        (
            "bounce_report",
            json!({"range": {"from_bar": 1, "to_bar": 1}}),
        ),
    ] {
        run(&mut c, &tools, name, args);
    }
    assert_eq!(c.doc(), &doc);
    assert_eq!(c.document().revision(), revision);
    assert_eq!(c.document().undo_depth(), depth);
    assert!(c.assist().proposals().is_empty());
}

#[test]
fn an_analysis_runs_on_a_worker_and_the_caller_is_not_blocked() {
    let mut c = song();
    begin(&mut c);
    let tools = ToolRegistry::new();
    let begun = c.assist_tool_begin(&tools, "check_mix", "{}", 0);
    let Begun::Pending(pending) = begun else {
        panic!("an analysis is a pending call, not an answer");
    };
    assert_eq!(
        c.assist_analyses_running(),
        1,
        "a run is in flight while the caller is free"
    );
    let result = loop {
        if let Some(r) = c.assist_tool_poll(&tools, &pending) {
            break r;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    assert!(!result.is_error, "{}", result.content);
    assert_eq!(c.assist_analyses_running(), 0);
    let threads = crate::assist_analysis_worker::worker_threads();
    assert!(
        !threads.is_empty() && !threads.contains(&std::thread::current().id()),
        "the analysis ran on the worker thread, not on the caller's"
    );
}

#[test]
fn ending_the_request_stops_the_analyses_it_started() {
    let mut c = song();
    begin(&mut c);
    let tools = ToolRegistry::new();
    let Begun::Pending(_) = c.assist_tool_begin(&tools, "check_mix", "{}", 0) else {
        panic!("pending");
    };
    assert_eq!(c.assist_analyses_running(), 1);
    c.assist_end_request();
    assert_eq!(c.assist_analyses_running(), 0);
}

#[test]
fn a_long_range_is_cut_and_the_result_says_how() {
    let mut c = AppCore::with_doc(RecordingSink::new(), new_project_doc(), None);
    c.apply_command(Command::Song(SongCommand::SetSongEnd(100 * BAR)))
        .unwrap();
    let doc = c.doc().clone();
    let span = resolve_span(&doc, Some((1, 200))).unwrap();
    assert_eq!((span.from_bar, span.to_bar), (1, MAX_BARS));
    let label = span.label();
    assert!(
        label.starts_with("bars 1-64 (") && label.contains("at most 64 bars"),
        "{label}"
    );
    let past = resolve_span(&doc, Some((101, 102)));
    assert!(past.is_err_and(|e| e.contains("after the end of the song")));
    let tail = resolve_span(&doc, Some((98, 110))).unwrap();
    assert_eq!(tail.to_bar, 100);
    assert!(tail.label().contains("the song ends in bar 100"));
    let backwards = resolve_span(&doc, Some((5, 2)));
    assert!(backwards.is_err());
}

#[test]
fn invalid_and_truncated_arguments_are_error_results() {
    let mut c = song();
    c.set_assist_limits(crate::assist::tools::RequestLimits {
        analyses: 100,
        ..crate::assist::test_support::roomy()
    });
    begin(&mut c);
    let tools = ToolRegistry::new();
    for (name, args) in [
        ("check_mix", r#"{"range": {"from_bar": 1}}"#),
        ("check_mix", r#"{"range": {"from_bar": 1, "to_bar"#),
        ("check_mix", r#"{"extra": 1}"#),
        ("masking", r#"{"top": 99}"#),
        (
            "meters",
            r#"{"range": {"from_bar": 1, "to_bar": 2}, "at_bar": 2}"#,
        ),
        ("meters", r#"{"device": "d9999"}"#),
        ("kick_bass", r#"{"kick": "t77"}"#),
        ("resonances", "{}"),
        ("resonances", r#"{"track": "t1", "device": "d1"}"#),
        ("chords_from_audio", r#"{"clip": "c1"}"#),
        ("chords_from_audio", "{}"),
    ] {
        let r = c.assist_tool_call(&tools, name, args, 0);
        assert!(r.is_error, "{name} {args}: {}", r.content);
    }
}

/// A generated file: a bar-long chord struck twice, as the chord detection's own tests use.
fn tone(x: &mut [f32], key: u8, from: f64, to: f64) {
    let f = |s: f64| (s * f64::from(SR)).round() as usize;
    let (a, b) = (f(from), f(to).min(x.len()));
    let f0 = 440.0 * ((f64::from(key) - 69.0) / 12.0).exp2();
    let (attack, release) = (f(0.004) as f64, f(0.02) as f64);
    for (i, v) in x[a..b].iter_mut().enumerate() {
        let t = i as f64 / f64::from(SR);
        let env = (i as f64 / attack)
            .min((b - a - i) as f64 / release)
            .min(1.0);
        let mut s = 0.0;
        for h in 1..=6 {
            let fall = (-t * 0.6 * (1.0 + 0.6 * h as f64)).exp();
            s += fall / h as f64 * (std::f64::consts::TAU * f0 * h as f64 * t).sin();
        }
        *v += (0.08 * env * s) as f32;
    }
}

#[test]
fn chords_are_read_from_an_audio_clip() {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "atomik-assist-chords-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut x = vec![0.0f32; 4 * 2 * SR as usize];
    let chords: [&[u8]; 4] = [
        &[36, 60, 64, 67],
        &[43, 67, 71, 74],
        &[45, 69, 72, 76],
        &[41, 65, 69, 72],
    ];
    for (i, keys) in chords.iter().enumerate() {
        for half in 0..2 {
            let from = 2.0 * i as f64 + f64::from(half);
            for k in *keys {
                tone(&mut x, *k, from, from + 1.0);
            }
        }
    }
    let path = dir.join("chords.wav");
    write_wav_f32(&path, &AudioData::new(SR, vec![x]).unwrap()).unwrap();
    let mut c = AppCore::with_doc(RecordingSink::new(), atomik_model::empty_doc(), None);
    c.set_warp_imports(crate::import_warp::WarpImports::Off);
    c.import_audio(vec![path], ImportTarget::NewTracks, 0);
    c.wait_background();
    let id = c.doc().song.tracks.last().unwrap().lanes[0].clips[0].id;
    AssistHost::sync_aliases(&mut c);
    let clip = c.assist().aliases().clip_alias(id).unwrap();
    let before = c.doc().clone();
    begin(&mut c);
    let tools = ToolRegistry::new();
    let r = run(&mut c, &tools, "chords_from_audio", json!({"clip": clip}));
    assert!(
        r.starts_with(&format!("CHORDS source={clip} range=bars 1-")),
        "{r}"
    );
    assert!(
        r.lines()
            .next()
            .unwrap()
            .contains(" chords=4 key=\"C major\" confidence="),
        "{r}"
    );
    let lines: Vec<&str> = r.lines().filter(|l| l.starts_with("CHORD ")).collect();
    let symbols: Vec<&str> = lines.iter().map(|l| l.split(' ').nth(3).unwrap()).collect();
    assert_eq!(symbols, ["C", "G", "Am", "F"], "{r}");
    assert!(lines[0].starts_with("CHORD bar 1 C conf="), "{}", lines[0]);
    assert_eq!(c.doc(), &before, "reading chords changes nothing");
    let _ = std::fs::remove_dir_all(&dir);
}
