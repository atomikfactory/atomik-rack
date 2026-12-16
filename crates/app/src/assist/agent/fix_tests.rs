//! `apply_fix` end to end: a scripted model proposes the fixes of findings an analysis listed, the
//! user accepts, and the whole thing is one undo step.

use super::tests::{pump, request};
use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::{add_track, core};
use crate::fix_batch::FindingFix;
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeProvider, Reply};
use atomik_model::insert_chain;
use atomik_render::mixcheck::Fix as MixFix;
use serde_json::json;

type Core = AppCore<RecordingSink>;

/// Drums and Bass, with the findings of a mix check registered: `f1` makes the bass mono, `f2`
/// cuts the low mids of the drums, `f3` names a device that is not there.
fn song() -> Core {
    let mut c = core();
    let drums = add_track(&mut c, "Drums");
    let bass = add_track(&mut c, "Bass");
    let channel = |c: &Core, t: &atomik_model::DeviceKey| {
        c.doc().console.channel_of(t).unwrap().channel.clone()
    };
    let (d, b) = (channel(&c, &drums), channel(&c, &bass));
    c.assist_set_finding_fix(
        "f1",
        FindingFix::MixCheck(MixFix::MonoLow { channel: b.clone() }),
    );
    c.assist_set_finding_fix(
        "f2",
        FindingFix::MixCheck(MixFix::CutLowMids {
            channel: d,
            hz: 260.0,
        }),
    );
    c.assist_set_finding_fix(
        "f3",
        FindingFix::MixCheck(MixFix::Trim {
            strip: b,
            device: atomik_model::DeviceKey("gone".to_owned()),
            db: 2.0,
        }),
    );
    c
}

fn run(c: &mut Core, text: &str, script: FakeProvider) -> AssistAgent {
    let mut agent = AssistAgent::inline(None);
    agent.start(c, request(text, script)).unwrap();
    pump(&mut agent, c);
    agent
}

#[test]
fn the_model_fixes_two_findings_and_one_undo_puts_the_song_back() {
    let mut c = song();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Fix the low end",
                "summary": "Bass to mono, drums less muddy.",
                "items": [
                    {"title": "Bass mono", "ops": [{"op": "apply_fix", "finding": "f1"}]},
                    {"title": "Cut the drums' low mids", "ops": [{"op": "apply_fix", "finding": "f2"}]}
                ]
            }),
        ))
        .then(Reply::text("Preview it, then accept."));
    let handle = script.handle();
    let mut agent = run(&mut c, "fix the muddy low end", script);
    assert!(handle.unmet().is_empty());
    assert_eq!(
        c.doc(),
        &before,
        "nothing is applied before the user accepts"
    );
    let seen = handle.requests();
    assert!(
        seen[0].system.contains("apply_fix"),
        "the prompt names the op"
    );
    let report = c.assist_accept("p1", None).unwrap();
    assert!(!report.destructive);
    assert_eq!(report.items.len(), 2);
    assert_eq!(c.document().undo_depth(), depth + 1);
    let stereo = c
        .doc()
        .devices
        .iter()
        .filter(|d| d.type_id == "atomik.stereo-tool")
        .count();
    assert_eq!(stereo, 1);
    let eq = c
        .doc()
        .devices
        .iter()
        .find(|d| d.type_id == "atomik.dynamic-eq")
        .expect("a Dynamic EQ on the drums")
        .key
        .clone();
    assert!(!insert_chain(c.doc(), c.registry(), &c.doc().console.channels[0].channel).is_empty());
    let _ = eq;
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn a_finding_the_song_moved_past_comes_back_to_the_model_as_a_sentence() {
    let mut c = song();
    let before = c.doc().clone();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Trim",
                "summary": "x",
                "items": [{"title": "Trim", "ops": [{"op": "apply_fix", "finding": "f3"}]}]
            }),
        ))
        .then(Reply::text("I will run the check again."));
    let handle = script.handle();
    let mut agent = run(&mut c, "trim the bass", script);
    assert!(handle.unmet().is_empty());
    let seen = handle.requests();
    let result = format!("{:?}", seen[1].messages);
    assert!(
        result.contains("f3") && result.contains("no longer on the chain"),
        "{result}"
    );
    assert!(
        c.assist().proposal("p1").is_none(),
        "no card for a refused draft"
    );
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

// ------------------------------------------------------------------------ from a real analysis

/// Polls until the request ends: an analysis renders, so a minute, not ten seconds.
fn pump_slow(agent: &mut AssistAgent, c: &mut Core) {
    for _ in 0..30_000 {
        agent.poll(c);
        if !agent.busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the request did not end");
}

/// The id of the first finding with a fix that `tool` lists on the analysis test song. The same
/// song gives the same ids on every run, so a script can name it before the request.
fn first_fixable(tool: &str) -> String {
    use crate::assist::test_support::{begin, call};
    let mut c = crate::assist::tools::analysis_tests::song();
    begin(&mut c);
    let r = call(
        &mut c,
        &crate::assist::tools::ToolRegistry::new(),
        tool,
        json!({}),
    );
    assert!(!r.is_error, "{}", r.content);
    let findings = c.assist().findings();
    findings
        .all()
        .iter()
        .find(|f| findings.fixes().get(&f.id).is_some())
        .map(|f| f.id.clone())
        .unwrap_or_else(|| panic!("{tool} lists no finding with a fix: {}", r.content))
}

/// A scripted model runs `tool`, proposes the fix of finding `id` with `apply_fix`, the user
/// accepts: one undo step, and one undo puts the song back.
fn analyse_then_fix(tool: &str, id: &str) {
    let mut c = crate::assist::tools::analysis_tests::song();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let script = FakeProvider::new()
        .then(Reply::tool_call(tool, json!({})))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Fix what the analysis found",
                "summary": "The fix button of the finding, as one item.",
                "items": [{"title": "Fix", "ops": [{"op": "apply_fix", "finding": id}]}]
            }),
        ))
        .then(Reply::text("Preview it, then accept."));
    let handle = script.handle();
    let mut agent = AssistAgent::inline(None);
    agent
        .start(&mut c, request("fix what is wrong with my mix", script))
        .unwrap();
    pump_slow(&mut agent, &mut c);
    assert!(handle.unmet().is_empty());
    let seen = handle.requests();
    let analysed = format!("{:?}", seen[1].messages);
    assert!(analysed.contains(id), "the analysis lists {id}: {analysed}");
    assert!(
        c.assist().finding(id).is_some() && c.assist().findings().fixes().get(id).is_some(),
        "the analysis registered {id} with its fix"
    );
    let card = c.assist().proposal("p1").unwrap_or_else(|| {
        panic!(
            "the proposal was refused: {:?}",
            seen.get(2).map(|r| &r.messages)
        )
    });
    assert_eq!(card.proposal.items.len(), 1);
    assert_eq!(
        c.doc(),
        &before,
        "nothing is applied before the user accepts"
    );
    let report = c.assist_accept("p1", None).unwrap();
    assert!(!report.destructive, "a fix never removes anything");
    assert_ne!(c.doc(), &before, "the fix changed the song");
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    assert!(c.undo());
    assert_eq!(c.doc(), &before, "one undo puts the song back");
    agent.shutdown(&mut c);
}

#[test]
fn a_check_mix_finding_is_fixed_with_apply_fix_and_one_undo_puts_the_song_back() {
    let id = first_fixable("check_mix");
    assert_eq!(
        id, "f2",
        "f1 is the bass root, which has no fix; f2 is the first with one"
    );
    analyse_then_fix("check_mix", &id);
}

#[test]
fn a_masking_pair_is_fixed_with_apply_fix_and_one_undo_puts_the_song_back() {
    let id = first_fixable("masking");
    assert_eq!(
        id, "f1",
        "every masking pair has a fix: the first one listed is f1"
    );
    analyse_then_fix("masking", &id);
}
