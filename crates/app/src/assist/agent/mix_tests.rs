//! Mix feedback end to end: a scripted model analyses the song, explains, proposes moves on
//! built-in devices, measures its own proposal and reports the numbers; the user accepts and one
//! undo puts the song back.
//!
//! * (a) "my mix is muddy": `strip_stats` and `masking`, a cut on the masking pair (`apply_fix`)
//!   and a low-mid cut on an EQ (`set_param`), measured; the reply cites the masking score before
//!   and after;
//! * (b) "make the drop louder without clipping": `meters`, a gain on the master and the master
//!   Clipper fix, measured: the loudness goes up and the true peak stays at or under -1 dBTP;
//! * (c) "the kick and bass fight": `kick_bass` and its fix, measured.
//!
//! Each golden is the proposal (JSON and the lines of "What changes"), the lines of its card's
//! Measured part (compared with a small tolerance on the numbers, as the renders are) and the
//! loudness of the accepted song within 0.5 dB. Regenerate with `ATOMIK_UPDATE_GOLDEN=1`.

use super::beat_tests::{accept_and_check, proposal_text};
use super::prompt::system_prompt;
use super::tests::request;
use super::*;
use crate::app_core::{AppCore, default_registry};
use crate::assist::test_support::golden;
use crate::assist::tools::analysis_tests::song;
use crate::fix_batch::FindingFix;
use crate::kick_bass::tests::scene;
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeHandle, FakeProvider, Reply};
use serde_json::json;
use std::time::Duration;

type Core = AppCore<RecordingSink>;

/// Polls until the request ends: analyses and the measurement render, so a minute, not ten
/// seconds.
fn pump_slow(agent: &mut AssistAgent, c: &mut Core) {
    for _ in 0..30_000 {
        agent.poll(c);
        if !agent.busy() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the request did not end");
}

/// The lines of the card of `id` that the measurement wrote.
fn measured(c: &Core, id: &str) -> Vec<String> {
    c.assist_card(id, "").measured
}

/// The numbers of a line, in order.
fn numbers(line: &str) -> Vec<f64> {
    line.split_whitespace()
        .filter_map(|w| w.parse::<f64>().ok())
        .collect()
}

/// The words of a line (what is not a number).
fn words(line: &str) -> Vec<String> {
    line.split_whitespace()
        .filter(|t| t.parse::<f64>().is_err())
        .map(str::to_owned)
        .collect()
}

/// Compares the measured lines with the golden `tests/golden/assist/<name>`: the same words in
/// the same places, the numbers within 0.5 (0.05 for a score or a width, which are 0 to 1), as a
/// render's numbers move a little between platforms.
fn golden_lines(name: &str, lines: &[String]) {
    let actual = format!("{}\n", lines.join("\n"));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/assist")
        .join(name);
    if std::env::var_os("ATOMIK_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| {
            panic!(
                "missing golden {}; run with ATOMIK_UPDATE_GOLDEN=1",
                path.display()
            )
        })
        .replace("\r\n", "\n");
    let want: Vec<&str> = want.lines().collect();
    assert_eq!(want.len(), lines.len(), "{name}\n{want:?}\n{lines:?}");
    for (w, a) in want.iter().zip(lines) {
        let (wn, an) = (numbers(w), numbers(a));
        let tol = if w.starts_with("masking") || w.starts_with("width") {
            0.05
        } else {
            0.5
        };
        assert!(
            words(w) == words(a)
                && wn.len() == an.len()
                && wn.iter().zip(&an).all(|(x, y)| (x - y).abs() <= tol),
            "{name}: `{a}` is not `{w}`"
        );
    }
}

/// One mix-feedback scenario: the song, the request and the model's script (given the reply it
/// ends with).
struct Scenario {
    name: &'static str,
    build: fn() -> Core,
    text: &'static str,
    script: fn(&str) -> FakeProvider,
}

/// The reply of a model that quotes the card's measured lines.
fn reply_of(lines: &[String]) -> String {
    format!(
        "Measured on {}: {}. Preview it, then accept.",
        lines[0],
        lines[1..].join("; ")
    )
}

/// Runs the request on a fresh song and returns the core, the agent and what the model saw.
fn run(s: &Scenario, reply: &str) -> (Core, AssistAgent, FakeHandle) {
    let mut c = (s.build)();
    let script = (s.script)(reply);
    let handle = script.handle();
    let mut agent = AssistAgent::new(None);
    agent.start(&mut c, request(s.text, script)).unwrap();
    pump_slow(&mut agent, &mut c);
    assert!(handle.unmet().is_empty(), "{:?}", handle.unmet());
    (c, agent, handle)
}

/// The whole flow of a scenario, ending with the song accepted and undone. Returns the core
/// (undone, with the proposal still there) for the caller's own checks.
fn flow(s: &Scenario) -> (Core, AssistAgent, FakeHandle) {
    // A first run measures; the second is the conversation whose reply quotes those numbers.
    // Measuring is deterministic, so both cards must say the same.
    let (mut c, mut agent, _) = run(s, "pending");
    let first = measured(&c, "p1");
    agent.shutdown(&mut c);
    assert!(first.len() >= 2, "the first run measured: {first:?}");
    let reply = reply_of(&first);
    let (mut c, agent, handle) = run(s, &reply);
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    assert_eq!(c.assist().proposals().len(), 1, "one card");
    let lines = measured(&c, "p1");
    assert_eq!(lines, first, "the same song measures the same twice");
    // The reply is the numbers of the card, and the model was given the same numbers.
    let Some(Entry::Assistant(last)) = agent
        .chat()
        .entries
        .iter()
        .rev()
        .find(|e| matches!(e, Entry::Assistant(_)))
    else {
        panic!("no reply")
    };
    assert_eq!(*last, reply, "the reply quotes the card");
    let seen = handle.requests();
    assert!(seen[0].system.contains("measure_proposal"));
    let result = format!("{:?}", seen.last().unwrap().messages);
    for l in lines.iter().filter(|l| l.starts_with("masking")) {
        let pair = l.split_whitespace().nth(1).unwrap();
        let n = numbers(l);
        assert!(
            result.contains(&format!("MASK {pair}"))
                && result.contains(&format!("score {:.2} -> {:.2}", n[0], n[1])),
            "the model was given the card's masking numbers: {l}\n{result}"
        );
    }
    for l in lines.iter().filter(|l| l.starts_with("master ")) {
        let n = numbers(l);
        assert!(
            result.contains(&format!("{:.1} -> {:.1} LUFS", n[0], n[1])),
            "the model was given the card's loudness: {l}\n{result}"
        );
    }
    assert_eq!(c.doc(), &before, "nothing changes before the user accepts");
    assert_eq!(c.document().undo_depth(), depth);
    // What it touches is only things in the song, by alias: no `$ref`, no type id.
    let t = &c.assist().proposal("p1").unwrap().proposal.touches;
    for (list, prefix) in [(&t.tracks, 't'), (&t.devices, 'd'), (&t.clips, 'c')] {
        for a in list {
            assert!(
                a.starts_with(prefix) && a[1..].chars().all(|ch| ch.is_ascii_digit()),
                "`{a}` is not an alias of {prefix}#: {t:?}"
            );
        }
    }
    // The goldens: the proposal with its diff, the measured lines.
    golden(
        &format!("{}_proposal.json", s.name),
        &proposal_text(&c, "p1"),
    );
    golden_lines(&format!("{}_measured.txt", s.name), &lines);
    // Accept: one undo step, the render as the golden says, undo restores the song exactly.
    accept_and_check(&mut c, "p1", &format!("{}_render.txt", s.name));
    (c, agent, handle)
}

// ------------------------------------------------------------------------------ (a) muddy

fn script_muddy(reply: &str) -> FakeProvider {
    FakeProvider::new()
        .then(Reply::tool_call(
            "strip_stats",
            json!({"range": {"from_bar": 1, "to_bar": 2}}),
        ))
        .then(Reply::tool_call(
            "masking",
            json!({"range": {"from_bar": 1, "to_bar": 2}}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Clear the mud",
                "summary": "The pad covers the bass between 160 Hz and 2.6 kHz and piles up in the low mids: a dynamic cut for that pair, and a bell of low mids off the pad.",
                "items": [
                    {"title": "A dynamic cut for the bass and pad pair", "ops": [
                        {"op": "apply_fix", "finding": "f1"}]},
                    {"title": "Low-mid cut on the pad", "ops": [
                        {"op": "add_device", "type_id": "atomik.eq", "track": "t3", "name": "Mud cut", "ref": "$E"},
                        {"op": "set_param", "device": "$E", "param": "band3.on", "value": 1},
                        {"op": "set_param", "device": "$E", "param": "band3.freq", "value": 200},
                        {"op": "set_param", "device": "$E", "param": "band3.gain", "value": -12},
                        {"op": "set_param", "device": "$E", "param": "band3.q", "value": 0.5}]}
                ]
            }),
        ))
        .then(Reply::tool_call(
            "measure_proposal",
            json!({"id": "p1", "range": {"from_bar": 1, "to_bar": 2}}),
        ))
        .then(Reply::text(reply))
}

#[test]
fn a_muddy_mix_is_analysed_cut_measured_and_the_reply_cites_the_masking_score() {
    let s = Scenario {
        name: "mix_muddy",
        build: song,
        text: "my mix is muddy",
        script: script_muddy,
    };
    let (mut c, mut agent, handle) = flow(&s);
    let seen = handle.requests();
    let analysed = format!("{:?}", seen[1].messages);
    assert!(analysed.contains("STRIP t3") && analysed.contains("MASK t2<-t3"));
    // The masking score of the pair the cut is about went down, and the reply says so.
    let lines = measured(&c, "p1");
    let pad = lines
        .iter()
        .find(|l| l.starts_with("masking t2<-t3"))
        .expect("the masking pair the cut is about");
    let n = numbers(pad);
    assert!(n[1] < n[0], "{pad}");
    agent.shutdown(&mut c);
}

// ------------------------------------------------------------------------------- (b) louder

fn loud_song() -> Core {
    let mut c = song();
    // The peaks finding a check of the loud drop would have listed, with its Clipper fix.
    c.assist_set_finding_fix("f1", FindingFix::MasterClipper { peak_db: 0.0 });
    c
}

fn script_louder(reply: &str) -> FakeProvider {
    FakeProvider::new()
        .then(Reply::tool_call(
            "meters",
            json!({"range": {"from_bar": 1, "to_bar": 2}}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Louder, without clipping",
                "summary": "The master is at -15 LUFS with 6 dB of headroom: 9 dB more gain, then a Clipper at the end of the master to keep the peaks under the ceiling.",
                "items": [
                    {"title": "9 dB more on the master", "ops": [
                        {"op": "add_device", "type_id": "atomik.gain-tool", "master": true, "name": "Louder", "ref": "$G"},
                        {"op": "set_param", "device": "$G", "param": "gain", "value": 9}]},
                    {"title": "A Clipper on the master", "depends_on": ["i1"], "ops": [
                        {"op": "apply_fix", "finding": "f1"}]}
                ]
            }),
        ))
        .then(Reply::tool_call(
            "measure_proposal",
            json!({"id": "p1", "range": {"from_bar": 1, "to_bar": 2}}),
        ))
        .then(Reply::text(reply))
}

#[test]
fn a_louder_drop_without_clipping_measures_louder_and_a_true_peak_under_minus_one() {
    let s = Scenario {
        name: "mix_louder",
        build: loud_song,
        text: "make the drop louder without clipping",
        script: script_louder,
    };
    let (mut c, mut agent, _) = flow(&s);
    let d = c.assist().proposal("p1").unwrap().measured.clone().unwrap();
    let m = d.master.expect("a master");
    let (l0, l1) = (m.loudness.before.unwrap(), m.loudness.after.unwrap());
    let tp = m.true_peak.after.unwrap();
    assert!(l1 > l0 + 3.0, "louder: {l0} -> {l1}");
    assert!(tp <= -1.0, "the true peak stays under -1 dBTP: {tp}");
    agent.shutdown(&mut c);
}

// ---------------------------------------------------------------------- (c) kick and bass

fn kick_bass_song() -> Core {
    AppCore::with_registry(RecordingSink::new(), default_registry(), scene(180.0), None)
}

/// The id of the first finding with a fix that `kick_bass` lists on the kick and bass song (the
/// same song gives the same id on every run).
fn kick_bass_finding() -> String {
    use crate::assist::test_support::{begin, call};
    let mut c = kick_bass_song();
    begin(&mut c);
    let r = call(
        &mut c,
        &crate::assist::tools::ToolRegistry::new(),
        "kick_bass",
        json!({}),
    );
    assert!(!r.is_error, "{}", r.content);
    let findings = c.assist().findings();
    findings
        .all()
        .iter()
        .find(|f| findings.fixes().get(&f.id).is_some())
        .map(|f| f.id.clone())
        .unwrap_or_else(|| panic!("kick_bass lists no fix: {}", r.content))
}

fn script_kick_bass(reply: &str) -> FakeProvider {
    let id = kick_bass_finding();
    FakeProvider::new()
        .then(Reply::tool_call("kick_bass", json!({})))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Stop the kick and bass cancelling",
                "summary": "The two start out of phase and take each other's low end away: the fix of the check lines them up.",
                "items": [{"title": "Fix the kick and bass phase", "ops": [
                    {"op": "apply_fix", "finding": id}]}]
            }),
        ))
        .then(Reply::tool_call(
            "measure_proposal",
            json!({"id": "p1", "range": {"from_bar": 1, "to_bar": 2}}),
        ))
        .then(Reply::text(reply))
}

#[test]
fn a_kick_and_bass_that_fight_get_the_fix_of_the_check_measured() {
    let s = Scenario {
        name: "mix_kick_bass",
        build: kick_bass_song,
        text: "the kick and bass fight",
        script: script_kick_bass,
    };
    let (mut c, mut agent, _) = flow(&s);
    let lines = measured(&c, "p1");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("master ") || l.starts_with("level ")),
        "the fix moved a number: {lines:?}"
    );
    agent.shutdown(&mut c);
}

#[test]
fn the_prompt_names_the_mix_feedback_steps_in_its_one_text() {
    let p = system_prompt();
    for word in [
        "A question about the mix",
        "fewest",
        "apply_fix",
        "atomik.eq",
        "measure_proposal",
        "Never claim an improvement",
    ] {
        assert!(p.contains(word), "{word}");
    }
    assert_eq!(p, system_prompt());
}
