//! `apply_fix` end to end: a finding's fix in a proposal, accepted as one undo step, equal to
//! what the finding's button does, refused with a sentence when it no longer applies.

use super::*;
use crate::app_core::AppCore;
use crate::fix_batch::{FindingFix, MaskSide, replay};
use crate::sink::RecordingSink;
use atomik_dsp::masking::{BANDS, PairScore, band_centre, band_of};
use atomik_model::{
    Command, ConsoleCommand, CreateOptions, CreateSource, DeviceKey, InsertEffect, WorkflowCommand,
    insert_chain,
};
use atomik_render::mixcheck::Fix as MixFix;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::test_support::{SYNTH, core as empty_core};

fn channel_of(c: &AppCore<RecordingSink>, track: usize) -> DeviceKey {
    let device = c.doc().song.tracks[track].device.clone();
    c.doc()
        .console
        .channel_of(&device)
        .expect("a channel")
        .channel
        .clone()
}

/// Two synth tracks, a compressor on the first one's inserts, and the three findings of a mix
/// check registered: `f1` trims before the compressor, `f2` cuts the low mids of the second
/// track, `f3` makes the first mono, `f4` is the master's Clipper.
fn song() -> AppCore<RecordingSink> {
    let mut c = empty_core();
    for _ in 0..2 {
        c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
            index: usize::MAX,
            source: CreateSource::Type(SYNTH.to_owned()),
            key: None,
            options: CreateOptions::default(),
        }))
        .unwrap();
    }
    let (one, two) = (channel_of(&c, 0), channel_of(&c, 1));
    c.apply_command(Command::Console(ConsoleCommand::SetInsert {
        channel: one.clone(),
        slot: 0,
        effect: Some(InsertEffect::New {
            type_id: "atomik.compressor".to_owned(),
        }),
    }))
    .unwrap();
    let comp = insert_chain(c.doc(), c.registry(), &one)[0].clone();
    c.assist_set_finding_fix(
        "f1",
        FindingFix::MixCheck(MixFix::Trim {
            strip: one.clone(),
            device: comp,
            db: -3.0,
        }),
    );
    c.assist_set_finding_fix(
        "f2",
        FindingFix::MixCheck(MixFix::CutLowMids {
            channel: two,
            hz: 280.0,
        }),
    );
    c.assist_set_finding_fix("f3", FindingFix::MixCheck(MixFix::MonoLow { channel: one }));
    c.assist_set_finding_fix("f4", FindingFix::MasterClipper { peak_db: -2.0 });
    c.sink_mut().take();
    c
}

fn draft(title: &str, list: Value) -> ProposalDraft {
    ProposalDraft {
        request: "r1".to_owned(),
        created: "2026-12-07T10:00:00Z".to_owned(),
        title: title.to_owned(),
        summary: "Fixes.".to_owned(),
        items: serde_json::from_value(list).expect("items parse"),
    }
}

fn fix_item(id: &str, finding: &str) -> Value {
    json!({"id": id, "title": format!("Fix {finding}"),
           "ops": [{"op": "apply_fix", "finding": finding}]})
}

#[test]
fn accepting_apply_fix_is_one_undo_step_and_undo_restores() {
    let mut c = song();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let report = c
        .assist_propose(draft(
            "Tidy the mix",
            json!([
                fix_item("i1", "f1"),
                fix_item("i2", "f2"),
                fix_item("i3", "f3"),
                fix_item("i4", "f4")
            ]),
        ))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!report.destructive, "no fix removes anything");
    assert_eq!(*c.doc(), before, "a draft changes nothing");
    c.assist_preview(&report.id, None).unwrap();
    c.assist_accept(&report.id, None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert_eq!(
        c.assist_step_title().as_deref(),
        Some("Assistant: Tidy the mix")
    );
    let after = c.doc().clone();
    assert_ne!(after, before);
    assert!(c.undo());
    assert_eq!(*c.doc(), before);
    assert!(c.redo());
    assert_eq!(*c.doc(), after);
}

#[test]
fn the_assistant_makes_the_song_the_buttons_make() {
    // The fix built on its own (what a button applies), replayed as one step, is the song the
    // accepted proposal leaves.
    for finding in ["f1", "f2", "f3", "f4"] {
        let mut c = song();
        let fix = c.assist().findings.fixes().get(finding).cloned().unwrap();
        let built = crate::fix_batch::fix_batch(c.doc(), c.registry(), &fix, None).unwrap();
        let by_button = replay(c.doc(), c.registry(), &built.commands);
        let id = c
            .assist_propose(draft("One fix", json!([fix_item("i1", finding)])))
            .unwrap()
            .id;
        c.assist_accept(&id, None).unwrap();
        assert_eq!(c.doc(), by_button.doc(), "{finding}");
    }
}

#[test]
fn two_fixes_in_one_proposal_see_each_other() {
    // The second cut finds the device the first one added and takes its next free band.
    let mut c = song();
    let two = channel_of(&c, 1);
    c.assist_set_finding_fix(
        "f5",
        FindingFix::MixCheck(MixFix::CutLowMids {
            channel: two.clone(),
            hz: 400.0,
        }),
    );
    let id = c
        .assist_propose(draft(
            "Two cuts",
            json!([fix_item("i1", "f2"), fix_item("i2", "f5")]),
        ))
        .unwrap()
        .id;
    c.assist_accept(&id, None).unwrap();
    let eqs: Vec<_> = c
        .doc()
        .devices
        .iter()
        .filter(|d| d.type_id == "atomik.dynamic-eq")
        .collect();
    assert_eq!(eqs.len(), 1, "one device carries both bands");
    assert_eq!(insert_chain(c.doc(), c.registry(), &two).len(), 1);
}

#[test]
fn unknown_stale_and_misused_findings_are_sentences_for_the_model() {
    let mut c = song();
    let before = c.doc().clone();
    let e = c
        .assist_propose(draft("x", json!([fix_item("i1", "f9")])))
        .unwrap_err();
    assert!(
        e.contains("f9") && e.contains("not a finding with a fix"),
        "{e}"
    );
    // A band for a finding that takes none.
    let e = c
        .assist_propose(draft(
            "x",
            json!([{"id": "i1", "title": "x", "ops": [
                {"op": "apply_fix", "finding": "f1", "options": {"band": 3}}]}]),
        ))
        .unwrap_err();
    assert!(e.contains("takes no options"), "{e}");
    // The song changed after the analysis: the compressor the trim names is gone.
    let one = channel_of(&c, 0);
    let comp = insert_chain(c.doc(), c.registry(), &one)[0].clone();
    c.apply_command(Command::RemoveDevice { key: comp })
        .unwrap();
    let e = c
        .assist_propose(draft("x", json!([fix_item("i1", "f1")])))
        .unwrap_err();
    assert!(
        e.contains("f1") && e.contains("no longer on the chain"),
        "{e}"
    );
    assert_eq!(c.doc().tempo_bpm, before.tempo_bpm);
}

#[test]
fn a_card_that_waited_goes_stale_when_the_song_moves_on() {
    let mut c = song();
    let id = c
        .assist_propose(draft("Trim", json!([fix_item("i1", "f1")])))
        .unwrap()
        .id;
    let one = channel_of(&c, 0);
    let comp = insert_chain(c.doc(), c.registry(), &one)[0].clone();
    c.apply_command(Command::RemoveDevice { key: comp })
        .unwrap();
    let e = c.assist_accept(&id, None).unwrap_err();
    assert!(
        matches!(e, AssistError::Stale(_) | AssistError::Refused(_)),
        "{e:?}"
    );
}

/// The song with the masking finding `f7` registered: the first track covers the second in the
/// bands of 250 Hz and two bands above.
fn masking_song() -> AppCore<RecordingSink> {
    let mut c = song();
    let (loud, quiet) = (channel_of(&c, 0), channel_of(&c, 1));
    let band = band_of(250.0);
    let mut bands = [0.0; BANDS];
    bands[band] = 80.0;
    let mut masker_db = [-90.0; BANDS];
    let mut masked_db = [-90.0; BANDS];
    for b in [band, band + 2] {
        masker_db[b] = -12.0;
        masked_db[b] = -30.0;
    }
    c.assist_set_finding_fix(
        "f7",
        FindingFix::Masking {
            covering: MaskSide {
                channel: loud,
                name: "Loud".into(),
            },
            covered: MaskSide {
                channel: quiet,
                name: "Quiet".into(),
            },
            pair: Box::new(PairScore {
                masker: 0,
                masked: 1,
                bands,
                worst: band,
                score: 80.0,
                ranges: vec![(10, 40)],
                masker_db,
                masked_db,
            }),
        },
    );
    c
}

#[test]
fn a_masking_fix_takes_the_band_option() {
    let band = band_of(250.0);
    // The band the Dynamic EQ got, as its centre frequency.
    let cut_at = |options: Value| {
        let mut c = masking_song();
        let quiet = channel_of(&c, 1);
        let ops = json!([{"id": "i1", "title": "x", "ops": [
            {"op": "apply_fix", "finding": "f7", "options": options}]}]);
        let id = c.assist_propose(draft("Mask", ops)).unwrap().id;
        c.assist_accept(&id, None).unwrap();
        let eq = insert_chain(c.doc(), c.registry(), &quiet)[0].clone();
        c.doc()
            .param_value(&eq, "band2.freq", c.registry())
            .unwrap()
    };
    // Without a band: the pair's worst. With one: that one.
    assert!((cut_at(json!({})) - band_centre(band)).abs() < 1e-2);
    assert!((cut_at(json!({"band": band + 2})) - band_centre(band + 2)).abs() < 1e-2);
    let mut c = masking_song();
    let e = c
        .assist_propose(draft(
            "x",
            json!([{"id": "i1", "title": "x", "ops": [
                {"op": "apply_fix", "finding": "f7", "options": {"band": BANDS}}]}]),
        ))
        .unwrap_err();
    assert!(e.contains("no such band"), "{e}");
}

fn finding_strategy() -> impl Strategy<Value = &'static str> {
    prop_oneof![Just("f1"), Just("f2"), Just("f3"), Just("f4"), Just("f5")]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Any run of fixes (the same finding twice included): accept, with or without a preview,
    /// then undo: the document is as it was; redo gives the accepted song back.
    #[test]
    fn accept_then_undo_restores_the_document(
        findings in proptest::collection::vec(finding_strategy(), 1..6),
        preview_first in any::<bool>(),
    ) {
        let mut c = song();
        let two = channel_of(&c, 1);
        c.assist_set_finding_fix(
            "f5",
            FindingFix::MixCheck(MixFix::CutLowMids { channel: two, hz: 400.0 }),
        );
        let before = c.doc().clone();
        let items: Vec<Value> = findings
            .iter()
            .enumerate()
            .map(|(i, f)| fix_item(&format!("i{}", i + 1), f))
            .collect();
        // A fix that the earlier ones made impossible (a full chain) is a refused draft: fine.
        let Ok(report) = c.assist_propose(draft("Fixes", Value::Array(items))) else {
            return Ok(());
        };
        prop_assert_eq!(c.doc(), &before, "a draft changes nothing");
        let depth = c.document().undo_depth();
        if preview_first {
            c.assist_preview(&report.id, None).unwrap();
        }
        c.assist_accept(&report.id, None).unwrap();
        let after = c.doc().clone();
        prop_assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
        prop_assert!(c.undo());
        prop_assert_eq!(c.doc(), &before);
        prop_assert!(c.redo());
        prop_assert_eq!(c.doc(), &after);
    }
}
