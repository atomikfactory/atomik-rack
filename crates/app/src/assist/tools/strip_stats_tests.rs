//! `strip_stats` through `ToolRegistry::call` on a small rendered song: the lines are there and in
//! the documented format, the numbers are the same on every run, the song does not change, bad and
//! truncated arguments are errors the model can read, and the result stays within the budget.

use super::analysis_tests::song;
use super::{ToolKind, ToolRegistry};
use crate::app_core::AppCore;
use crate::assist::summary::TOKEN_BUDGET;
use crate::assist::test_support::{BAR, begin, call, note_clip};
use crate::assist::tools::AssistHost;
use crate::sink::RecordingSink;
use atomik_model::{
    ClipContent, Command, CreateOptions, CreateSource, DeviceKey, Note, SongCommand,
    WorkflowCommand,
};
use serde_json::{Value, json};

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_owned())
}

fn run(c: &mut AppCore<RecordingSink>, tools: &ToolRegistry, args: Value) -> String {
    let r = call(c, tools, "strip_stats", args);
    assert!(!r.is_error, "{}", r.content);
    r.content
}

fn alias(c: &mut AppCore<RecordingSink>, k: &str) -> String {
    AssistHost::sync_aliases(c);
    c.assist().aliases().track_alias(&key(k)).expect("alias")
}

/// The song of the analysis tests with a second track that plays the kick's note, quieter: the
/// kick covers it.
fn song_with_a_cover() -> AppCore<RecordingSink> {
    let mut c = song();
    c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
        index: usize::MAX,
        source: CreateSource::Type("atomik.poly-synth".into()),
        key: Some(key("sub")),
        options: CreateOptions::default(),
    }))
    .unwrap();
    for (p, v) in [
        ("osc1.wave", 0.0f32),
        ("env.amp.attack", 5.0),
        ("env.amp.sustain", 1.0),
    ] {
        c.apply_command(Command::SetParam {
            key: key("sub"),
            param: p.into(),
            value: v,
            merge: None,
        })
        .unwrap();
    }
    let mut clip = note_clip(0, 2 * BAR, &[]);
    clip.content = ClipContent::Notes(vec![Note::new(0, 2 * BAR, 36, 0.25)].into());
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: key("sub"),
        lane: 0,
        clip,
    }))
    .unwrap();
    c.sink_mut().take();
    c
}

#[test]
fn the_tool_answers_with_the_mix_strip_and_mask_lines() {
    let mut c = song_with_a_cover();
    begin(&mut c);
    let tools = ToolRegistry::new();
    let (kick, bass, sub) = (
        alias(&mut c, "kick"),
        alias(&mut c, "bass"),
        alias(&mut c, "sub"),
    );
    let out = run(&mut c, &tools, json!({}));
    let lines: Vec<&str> = out.lines().collect();
    assert!(
        lines[0].starts_with("MIX range=bars 1-2 master: I=")
            && lines[0].contains(" LUFS LRA=")
            && lines[0].contains(" dBTP PLR=")
            && lines[0].contains(" corr=")
            && lines[0].contains(" width="),
        "{}",
        lines[0]
    );
    for name in [&kick, &bass, &sub] {
        let line = lines
            .iter()
            .find(|l| l.starts_with(&format!("STRIP {name} ")))
            .unwrap_or_else(|| panic!("a STRIP line for {name}: {out}"));
        for part in [
            " rms=",
            " crest=",
            " width=",
            " corr=",
            " lowmono=",
            "dB bands(dB rel master): ",
        ] {
            assert!(line.contains(part), "{part}: {line}");
        }
    }
    let kick_line = lines
        .iter()
        .find(|l| l.starts_with(&format!("STRIP {kick} ")))
        .unwrap();
    // A sustained saw-less synth tone is mono: no width, a correlation of 1.
    assert!(
        kick_line.contains(" width=0.00 corr=1.00 "),
        "a centred mono voice: {kick_line}"
    );
    // The kick and the sub play one note, the kick louder: the kick covers the sub.
    let mask = lines
        .iter()
        .find(|l| l.starts_with(&format!("MASK {sub}<-{kick} ")))
        .unwrap_or_else(|| panic!("the kick covers the sub: {out}"));
    assert!(mask.contains(" score="), "{mask}");
    assert!(
        mask.contains("Hz score=") && mask.contains(" at bars 1-2"),
        "{mask}"
    );
    assert!(
        out.len() <= TOKEN_BUDGET * 4,
        "within the budget: {}",
        out.len()
    );
    assert!(
        !out.contains("Kick") && !out.contains("Bass"),
        "aliases only, never names: {out}"
    );
}

#[test]
fn tracks_limit_the_strips_and_the_pairs_and_top_limits_the_matrix() {
    let mut c = song_with_a_cover();
    begin(&mut c);
    let tools = ToolRegistry::new();
    let (kick, bass, pad) = (
        alias(&mut c, "kick"),
        alias(&mut c, "bass"),
        alias(&mut c, "pad"),
    );
    let only = run(&mut c, &tools, json!({"tracks": [pad]}));
    assert_eq!(only.matches("STRIP ").count(), 1, "{only}");
    assert!(
        !only.contains(&format!("STRIP {kick} ")) && !only.contains(&format!("STRIP {bass} ")),
        "{only}"
    );
    let two = run(&mut c, &tools, json!({"tracks": [kick, bass]}));
    assert_eq!(two.matches("STRIP ").count(), 2, "{two}");
    let one_pair = run(&mut c, &tools, json!({"top": 1}));
    assert!(one_pair.matches("MASK ").count() <= 1, "{one_pair}");
}

#[test]
fn the_same_song_gives_the_same_numbers_and_the_song_is_not_changed() {
    let mut c = song_with_a_cover();
    let (doc, revision, depth) = (
        c.doc().clone(),
        c.document().revision(),
        c.document().undo_depth(),
    );
    let tools = ToolRegistry::new();
    begin(&mut c);
    let first = run(
        &mut c,
        &tools,
        json!({"range": {"from_bar": 1, "to_bar": 2}}),
    );
    c.assist_end_request();
    begin(&mut c);
    assert_eq!(
        first,
        run(
            &mut c,
            &tools,
            json!({"range": {"from_bar": 1, "to_bar": 2}})
        ),
        "deterministic"
    );
    assert_eq!(c.doc(), &doc);
    assert_eq!(c.document().revision(), revision);
    assert_eq!(c.document().undo_depth(), depth);
    assert!(c.assist().proposals().is_empty());
}

#[test]
fn it_is_an_analysis_and_counts_against_the_eight() {
    let tool = ToolRegistry::new();
    let t = tool.get("strip_stats").expect("registered");
    assert_eq!(t.kind, ToolKind::Analysis);
    assert_eq!(t.schema["additionalProperties"], json!(false));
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
    for args in [
        r#"{"range": {"from_bar": 1}}"#,
        r#"{"range": {"from_bar": 1, "to_bar"#,
        r#"{"extra": 1}"#,
        r#"{"top": 0}"#,
        r#"{"top": 99}"#,
        r#"{"tracks": ["t77"]}"#,
        r#"{"tracks": []}"#,
        r#"{"tracks": "t1"}"#,
        r#"{"range": {"from_bar": 9, "to_bar": 12}}"#,
        r#"{"range": {"from_bar": 4, "to_bar": 2}}"#,
    ] {
        let r = c.assist_tool_call(&tools, "strip_stats", args, 0);
        assert!(r.is_error, "{args}: {}", r.content);
    }
}
