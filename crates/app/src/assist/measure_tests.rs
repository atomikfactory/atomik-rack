//! `measure_proposal`: the numbers of a proposal before and after, on a worker, from the song to
//! the card. The songs make real sound (built-in synths) and the renders are real.

use super::test_support::*;
use super::tools::{Begun, MeasureQuery, ToolRegistry};
use super::{AnalysisOutput, ProposalDraft, ProposalItem};
use crate::app_core::AppCore;
use crate::sink::RecordingSink;
use serde_json::{Value, json};

type Core = AppCore<RecordingSink>;

/// Tracks `(name, key, fader dB)`, each playing a held note (and its fifth) over bars 1-2 of the
/// song at 120 bpm, so a render of bars 1-2 is four seconds of sound.
fn song(tracks: &[(&str, &str, f64)]) -> Core {
    let mut c = core();
    let creates: Vec<Value> = tracks
        .iter()
        .map(|(name, _, _)| json!({"op": "create_instrument", "type_id": SYNTH, "name": name}))
        .collect();
    run(&mut c, Value::Array(creates));
    let mut ops: Vec<Value> = Vec::new();
    for (i, (_, key, fader)) in tracks.iter().enumerate() {
        let t = format!("t{}", i + 1);
        ops.push(
            json!({"op": "add_clip", "lane": format!("{t}.l1"), "start_bar": 1, "bars": 2,
            "notes": [{"start": 0, "len": 8, "key": key, "vel": 100}]}),
        );
        ops.push(json!({"op": "set_mix", "track": t, "fader_db": fader}));
    }
    run(&mut c, Value::Array(ops));
    c.sink_mut().take();
    c
}

/// Drafts a proposal of one item with `ops` and returns its id.
fn draft(c: &mut Core, ops: Value) -> String {
    let n = c.assist().proposals().len() + 1;
    c.assist_propose(ProposalDraft {
        request: format!("m{n}"),
        created: "2026-12-07T10:00:00Z".to_owned(),
        title: "A mix change".to_owned(),
        summary: String::new(),
        items: vec![ProposalItem {
            id: "i1".to_owned(),
            title: "Change".to_owned(),
            depends_on: Vec::new(),
            ops: serde_json::from_value(ops).expect("ops parse"),
        }],
    })
    .unwrap_or_else(|e| panic!("{e}"))
    .id
}

fn query(id: &str, from: u32, to: u32) -> MeasureQuery {
    MeasureQuery {
        proposal: id.to_owned(),
        items: None,
        from_bar: from,
        to_bar: to,
    }
}

/// What the run `id` answered, as the tool's report takes it: the numbers go on the proposal
/// and the text comes back.
fn report(c: &mut Core, answer: super::analysis::Answer) -> Result<String, String> {
    match answer? {
        AnalysisOutput::Measured(found) => c.assist_measured(*found),
        other => Err(format!("not a measurement: {other:?}")),
    }
}

/// The answer of run `id` if its worker is done (as the agent polls it once a frame).
fn poll(c: &mut Core, id: u64) -> Option<Result<String, String>> {
    let answer = c.assist_analysis_poll(id)?;
    Some(report(c, answer))
}

/// Waits for run `id` and takes its answer.
fn wait(c: &mut Core, id: u64) -> Result<String, String> {
    let answer = c.assist_analysis_wait(id);
    report(c, answer)
}

/// Starts a measurement, waits for the worker and takes the answer.
fn measure(c: &mut Core, q: MeasureQuery) -> Result<String, String> {
    let id = c.assist_start_measure(q)?;
    wait(c, id)
}

#[test]
fn a_fader_down_six_db_moves_that_strip_and_the_master_by_six_db() {
    let mut c = song(&[("Bass", "A2", 0.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t1", "fader_db": -6}]),
    );
    let text = measure(&mut c, query(&id, 1, 2)).unwrap();
    assert!(
        text.starts_with(&format!("MEASURED {id} bars 1-2 items i1")),
        "{text}"
    );
    let d = c.assist().proposal(&id).unwrap().measured.clone().unwrap();
    assert_eq!((d.from_bar, d.to_bar), (1, 2));
    assert_eq!(d.strips.len(), 1);
    let strip = &d.strips[0];
    assert_eq!(strip.label, "t1");
    let level = strip.level.delta().expect("the bass is audible");
    assert!((level + 6.0).abs() < 0.15, "strip level moved {level} dB");
    let peak = strip.peak.delta().unwrap();
    assert!((peak + 6.0).abs() < 0.15, "strip peak moved {peak} dB");
    // It is the only sound in the song: the master follows the strip, in loudness and in peaks.
    let master = d.master.as_ref().expect("the song has a master");
    let loud = master.loudness.delta().unwrap();
    assert!((loud + 6.0).abs() < 0.2, "master loudness moved {loud} LU");
    let tp = master.true_peak.delta().unwrap();
    assert!((tp + 6.0).abs() < 0.3, "true peak moved {tp} dB");
    // A gain change keeps the stereo image.
    assert!(master.width.delta().unwrap().abs() < 0.01);
    assert!(master.correlation.delta().unwrap().abs() < 0.01);
    // Every band that has sound drops by the same six dB.
    let moved: Vec<f32> = master.bands.iter().filter_map(|b| b.delta()).collect();
    assert!(moved.len() >= 4, "bands with sound: {}", moved.len());
    for m in &moved {
        assert!((m + 6.0).abs() < 0.6, "a band moved {m} dB");
    }
    // The text names the numbers the model reports.
    assert!(text.contains("STRIP t1 \"Bass\" rms="), "{text}");
    assert!(text.contains("MASTER I="), "{text}");
    assert!(text.contains("MASK none"), "{text}");
}

#[test]
fn two_tracks_the_master_change_is_between_nothing_and_the_fader() {
    let mut c = song(&[("Bass", "A2", 0.0), ("Lead", "E4", 0.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t1", "fader_db": -6}]),
    );
    measure(&mut c, query(&id, 1, 2)).unwrap();
    let d = c.assist().proposal(&id).unwrap().measured.clone().unwrap();
    let master = d.master.as_ref().unwrap().loudness.delta().unwrap();
    assert!(master < -0.3 && master > -6.0, "master moved {master}");
    // Only the touched strip is detailed.
    assert_eq!(d.strips.len(), 1);
    assert_eq!(d.strips[0].label, "t1");
}

#[test]
fn the_numbers_are_the_same_every_time() {
    let mut c = song(&[("Bass", "A2", 0.0), ("Lead", "E4", -3.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t2", "fader_db": -9}]),
    );
    let a = measure(&mut c, query(&id, 1, 2)).unwrap();
    let b = measure(&mut c, query(&id, 1, 2)).unwrap();
    assert_eq!(a, b);
    assert!(a.contains("STRIP t2"), "{a}");
}

#[test]
fn measuring_changes_nothing_and_the_render_is_on_a_worker() {
    let mut c = song(&[("Bass", "A2", 0.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t1", "fader_db": -6}]),
    );
    let (doc, revision, depth) = (
        c.doc().clone(),
        c.document().revision(),
        c.document().undo_depth(),
    );
    let status = c.assist().proposal(&id).unwrap().status.clone();
    let ticket = c.assist_start_measure(query(&id, 1, 2)).unwrap();
    // Back at once, with the render still to come: the answer arrives on the run's channel,
    // which the agent polls once a frame like every other analysis.
    assert!(c.assist_measuring());
    assert_eq!(c.assist_analyses_running(), 1);
    assert!(poll(&mut c, ticket).is_none());
    assert!(wait(&mut c, ticket).is_ok());
    assert!(!c.assist_measuring());
    assert!(poll(&mut c, ticket).is_none(), "an answer is taken once");
    assert_eq!(c.doc(), &doc);
    assert_eq!(c.document().revision(), revision);
    assert_eq!(c.document().undo_depth(), depth);
    assert!(!c.document().in_trial());
    let entry = c.assist().proposal(&id).unwrap();
    assert_eq!(entry.status, status);
    assert!(entry.applied.is_empty(), "nothing of it is in the song");
}

#[test]
fn a_masking_pair_scores_lower_after_the_louder_track_comes_down() {
    // The same note on both tracks, the first 18 dB louder: it covers the second.
    let mut c = song(&[("Loud", "A2", 0.0), ("Quiet", "A2", -18.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t1", "fader_db": -18}]),
    );
    let text = measure(&mut c, query(&id, 1, 2)).unwrap();
    let d = c.assist().proposal(&id).unwrap().measured.clone().unwrap();
    let pair = d.masking.first().expect("the pair is listed");
    assert_eq!((pair.masked.as_str(), pair.masker.as_str()), ("t2", "t1"));
    assert!(pair.before > 0.3, "before {}", pair.before);
    assert!(pair.after < 0.02, "after {}", pair.after);
    assert!(text.contains("MASK t2<-t1 "), "{text}");
    assert!(text.contains(" score "), "{text}");
}

#[test]
fn the_card_shows_the_numbers_in_english_and_in_french_and_a_revision_clears_them() {
    use atomik_ui::i18n::{Lang, with_language, with_misses};
    let mut c = song(&[("Loud", "A2", 0.0), ("Quiet", "A2", -18.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t1", "fader_db": -18}]),
    );
    assert!(
        c.assist_card(&id, "").measured.is_empty(),
        "nothing measured yet"
    );
    measure(&mut c, query(&id, 1, 2)).unwrap();
    let english = c.assist_card(&id, "").measured;
    assert_eq!(english[0], "bars 1-2");
    assert!(
        english
            .iter()
            .any(|l| l.starts_with("master ") && l.ends_with(" LUFS") && l.contains(" -> ")),
        "{english:?}"
    );
    assert!(
        english
            .iter()
            .any(|l| l.starts_with("level t1 ") && l.ends_with(" dB")),
        "{english:?}"
    );
    assert!(
        english
            .iter()
            .any(|l| l.starts_with("masking t2<-t1 ") && l.ends_with(" -> 0.00")),
        "{english:?}"
    );
    let (french, missing) =
        with_misses(|| with_language(Lang::French, || c.assist_card(&id, "").measured));
    assert!(missing.is_empty(), "no French entry for: {missing:?}");
    assert_eq!(french[0], "mesures 1-2");
    assert!(
        french.iter().any(|l| l.starts_with("niveau t1 ")),
        "{french:?}"
    );
    assert!(
        french.iter().any(|l| l.starts_with("masquage t2<-t1 ")),
        "{french:?}"
    );
    assert!(french.iter().any(|l| l.contains("LUFS")), "{french:?}");
    // The card's fingerprint moves when the numbers arrive, and they are gone after a revision.
    c.assist_revise(
        &id,
        super::tools::Revision {
            title: Some("Another title".to_owned()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(c.assist_card(&id, "").measured.is_empty());
}

#[test]
fn only_the_checked_items_are_applied_on_the_copy() {
    let mut c = song(&[("Bass", "A2", 0.0), ("Lead", "E4", 0.0)]);
    let n = c.assist().proposals().len() + 1;
    let item = |id: &str, track: &str| ProposalItem {
        id: id.to_owned(),
        title: format!("Fader {track}"),
        depends_on: Vec::new(),
        ops: serde_json::from_value(json!([{"op": "set_mix", "track": track, "fader_db": -6}]))
            .unwrap(),
    };
    let id = c
        .assist_propose(ProposalDraft {
            request: format!("m{n}"),
            created: "2026-12-07T10:00:00Z".to_owned(),
            title: "Two faders".to_owned(),
            summary: String::new(),
            items: vec![item("i1", "t1"), item("i2", "t2")],
        })
        .unwrap()
        .id;
    let mut q = query(&id, 1, 2);
    q.items = Some(vec!["i2".to_owned()]);
    measure(&mut c, q).unwrap();
    let d = c.assist().proposal(&id).unwrap().measured.clone().unwrap();
    assert_eq!(d.items, ["i2"]);
    assert_eq!(d.strips.len(), 1);
    assert_eq!(d.strips[0].label, "t2");
}

#[test]
fn what_cannot_be_measured_comes_back_as_a_sentence() {
    let mut c = song(&[("Bass", "A2", 0.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t1", "fader_db": -6}]),
    );
    let e = c.assist_start_measure(query("p9", 1, 2)).unwrap_err();
    assert!(e.contains("no proposal `p9`"), "{e}");
    let mut q = query(&id, 1, 2);
    q.items = Some(vec!["i7".to_owned()]);
    assert!(c.assist_start_measure(q).is_err());
    let e = c.assist_start_measure(query(&id, 1, 400)).unwrap_err();
    assert!(e.contains("measure at most 180 seconds"), "{e}");
    // Two at once is the most.
    let a = c.assist_start_measure(query(&id, 1, 2)).unwrap();
    let b = c.assist_start_measure(query(&id, 1, 2)).unwrap();
    let e = c.assist_start_measure(query(&id, 1, 2)).unwrap_err();
    assert!(e.contains("two measurements"), "{e}");
    assert!(wait(&mut c, a).is_ok());
    assert!(wait(&mut c, b).is_ok());
    // Once they are answered another may start.
    let again = c.assist_start_measure(query(&id, 1, 2)).unwrap();
    assert!(wait(&mut c, again).is_ok());
    // A proposal the user accepted is in the song: nothing is left to compare.
    c.assist_accept(&id, None).unwrap();
    let e = c.assist_start_measure(query(&id, 1, 2)).unwrap_err();
    assert!(e.contains("in the song already"), "{e}");
}

#[test]
fn a_request_that_ends_stops_its_measurements() {
    let mut c = song(&[("Bass", "A2", 0.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t1", "fader_db": -6}]),
    );
    begin(&mut c);
    let ticket = c.assist_start_measure(query(&id, 1, 2)).unwrap();
    c.assist_end_request();
    assert!(!c.assist_measuring());
    assert_eq!(c.assist_analyses_running(), 0);
    assert!(poll(&mut c, ticket).is_none(), "nobody is waiting for it");
    assert!(c.assist().proposal(&id).unwrap().measured.is_none());
}

// ------------------------------------------------------------------------ the tool

fn registry() -> ToolRegistry {
    ToolRegistry::new()
}

#[test]
fn the_tool_is_an_analysis_with_a_closed_schema_and_counts_as_one() {
    let t = registry();
    let tool = t.get("measure_proposal").expect("registered");
    assert_eq!(tool.kind, super::tools::ToolKind::Analysis);
    assert_eq!(tool.schema["additionalProperties"], false);
    assert_eq!(
        tool.schema["properties"]["range"]["additionalProperties"],
        false
    );
    assert_eq!(tool.schema["required"], json!(["id", "range"]));
    let mut c = song(&[("Bass", "A2", 0.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t1", "fader_db": -6}]),
    );
    begin(&mut c);
    let r = call(
        &mut c,
        &t,
        "measure_proposal",
        json!({"id": id, "range": {"from_bar": 1, "to_bar": 2}}),
    );
    // The blocking call (tests, QA tools) waits for the worker and gives the text.
    assert!(!r.is_error, "{}", r.content);
    assert_eq!(c.assist_run().unwrap().analyses(), 1);
    assert!(r.content.contains("STRIP t1"), "{}", r.content);
    // The app starts it like every analysis: pending, then polled.
    let begun = c.assist_tool_begin(
        &t,
        "measure_proposal",
        &json!({"id": id, "range": {"from_bar": 1, "to_bar": 2}}).to_string(),
        0,
    );
    let Begun::Pending(pending) = begun else {
        panic!("the answer comes from the worker: {begun:?}");
    };
    assert_eq!(c.assist_run().unwrap().analyses(), 2);
    let mut answer = None;
    for _ in 0..10_000 {
        answer = c.assist_tool_poll(&t, &pending);
        if answer.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let answer = answer.expect("the worker answered");
    assert!(!answer.is_error, "{}", answer.content);
    assert!(
        answer.content.starts_with(&format!("MEASURED {id}")),
        "{}",
        answer.content
    );
}

#[test]
fn the_tool_refuses_bad_arguments_without_starting_anything() {
    let t = registry();
    let mut c = song(&[("Bass", "A2", 0.0)]);
    let id = draft(
        &mut c,
        json!([{"op": "set_mix", "track": "t1", "fader_db": -6}]),
    );
    begin(&mut c);
    let range = json!({"from_bar": 1, "to_bar": 2});
    let mut bad = |name: &str, args: Value, want: &str| {
        let r = c.assist_tool_call(&t, name, &args.to_string(), 0);
        assert!(r.is_error, "{args}: {}", r.content);
        assert!(r.content.contains(want), "{args}: {}", r.content);
    };
    bad("measure_proposal", json!({"id": id}), "range");
    bad("measure_proposal", json!({"range": range}), "id");
    bad(
        "measure_proposal",
        json!({"id": "p1", "range": range, "path": "x"}),
        "path",
    );
    bad(
        "measure_proposal",
        json!({"id": "p1", "range": {"from_bar": 0, "to_bar": 2}}),
        "from_bar",
    );
    bad(
        "measure_proposal",
        json!({"id": "p1", "range": {"from_bar": 5, "to_bar": 2}}),
        "before from_bar",
    );
    bad(
        "measure_proposal",
        json!({"id": "p1", "range": {"from_bar": 1, "to_bar": 2, "step": 1}}),
        "step",
    );
    bad(
        "measure_proposal",
        json!({"id": "p4", "range": range}),
        "no proposal `p4`",
    );
    // A truncated call.
    let r = c.assist_tool_call(
        &t,
        "measure_proposal",
        "{\"id\": \"p1\", \"range\": {\"from_b",
        0,
    );
    assert!(
        r.is_error && r.content.contains("not valid JSON"),
        "{}",
        r.content
    );
    assert!(!c.assist_measuring());
}
