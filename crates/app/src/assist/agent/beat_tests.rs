//! "A beat from one sentence" end to end: a scripted model reads, generates, looks in the library
//! and drafts ONE proposal with an item per part, the user checks some of it, accepts, and the
//! whole thing is one undo step that renders as the golden says.
//!
//! * (a) "a 92 bpm boom-bap beat in A minor: drums, bass, chords, a reverb bus": tempo and key,
//!   three built-in instruments, generated drums, chords and bass, the chords on the chord lane, a
//!   drum bus, a send return and the sends to it;
//! * (b) "a 16-bar house loop with an intro and a drop, a sidechained bass and an arp": the same
//!   again with an intro made by moving the loop, copies of it, a sidechained compressor, sections and
//!   colours; then "repeat the drop after a break" duplicates a section with its chords and opens bars;
//! * (c) "use my warm pad preset and a melody over the chorus": the library, a melody and, in the
//!   same conversation, a question about the program answered with a citation.
//!
//! Each golden is the proposal (JSON and the lines of "What changes") and the loudness of the
//! accepted song, within 0.5 dB. Regenerate with `ATOMIK_UPDATE_GOLDEN=1`.

use super::tests::{pump, request};
use super::*;
use crate::app_core::{AppCore, default_registry};
use crate::assist::test_support::{core, golden, run as setup};
use crate::assist::tools::library_tests::{Tmp, library_core};
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeProvider, Reply};
use atomik_core::progression::{self, Extend, Key, KeyMode, MAX_SLOTS, Mood, Spread};
use atomik_model::{load_project, save_project};
use atomik_ui::{AssistantAction, UiAction};
use serde_json::{Value, json};

use crate::assist::tools::generate::{ChordPlan, generate_voiced};

type Core = AppCore<RecordingSink>;

fn run(c: &mut Core, text: &str, script: FakeProvider) -> AssistAgent {
    let handle = script.handle();
    let before = c.assist().proposals().len();
    let mut agent = AssistAgent::inline(None);
    agent.start(c, request(text, script)).unwrap();
    pump(&mut agent, c);
    assert!(
        c.assist().proposals().len() > before,
        "no proposal was drafted; the model was told:
{}",
        refusals(&handle)
    );
    agent
}

/// The chords of `plan` as `{bar, symbol, beats}` specs, one chord from `first_bar` on.
fn chord_specs(key: Key, plan: &ChordPlan, first_bar: u32, times: u32) -> Vec<Value> {
    let chords = generate_voiced(plan);
    let mut out = Vec::new();
    for t in 0..times {
        for (i, ch) in chords.iter().enumerate() {
            out.push(json!({
                "bar": first_bar + t * chords.len() as u32 + i as u32,
                "symbol": progression::symbol_in(key, ch.chord),
                "beats": 4
            }));
        }
    }
    out
}

fn plan(key: Key, mood: Mood, seed: u32) -> ChordPlan {
    ChordPlan {
        key,
        mood,
        spice: 0.3,
        slots: 4,
        beats: Some(4),
        locks: [None; MAX_SLOTS],
        seed,
        spread: Spread::Close,
        register: 1,
        extend: Extend::AsWritten,
    }
}

/// The loudness of the song as a bounce makes it, in dB RMS over every channel.
pub(super) fn render_db(c: &Core) -> f64 {
    let out = atomik_render::project::render_doc(
        c.doc(),
        &default_registry(),
        &atomik_render::project::ProjectOptions::default(),
    )
    .expect("the song renders");
    let (mut sum, mut n) = (0.0f64, 0usize);
    for ch in &out.channels {
        for x in ch {
            sum += f64::from(*x).powi(2);
            n += 1;
        }
    }
    assert!(sum > 0.0, "the accepted song makes sound");
    20.0 * (sum / n.max(1) as f64).sqrt().max(1e-9).log10()
}

/// Compares `db` with the golden `tests/golden/assist/<name>` within 0.5 dB.
pub(super) fn golden_db(name: &str, db: f64) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/assist")
        .join(name);
    if std::env::var_os("ATOMIK_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("rms_db {db:.1}\n")).unwrap();
        return;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing golden {}; run with ATOMIK_UPDATE_GOLDEN=1",
            path.display()
        )
    });
    let want: f64 = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    assert!(
        (db - want).abs() <= 0.5,
        "{name}: the render is {db:.2} dB, the golden says {want:.2} dB"
    );
}

/// The proposal `id` and its diff as the golden text (without the time and the revision).
pub(super) fn proposal_text(c: &Core, id: &str) -> String {
    let entry = c.assist().proposal(id).expect("a proposal");
    let mut proposal = serde_json::to_value(&entry.proposal).unwrap();
    proposal["created"] = Value::Null;
    proposal["base_revision"] = Value::Null;
    let mut text =
        serde_json::to_string_pretty(&json!({"proposal": proposal, "diff": entry.diff})).unwrap();
    text.push('\n');
    text
}

/// The tool results of the last request that were errors (what the model was told when a
/// proposal was refused), for the message of a failed assertion.
fn refusals(handle: &atomik_ai::testing::FakeHandle) -> String {
    let seen = handle.requests();
    let text = format!("{:?}", seen.last().map(|r| &r.messages));
    text.match_indices("is_error: true")
        .map(|(i, _)| text[i.saturating_sub(300)..i].to_owned())
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

fn toggle(c: &mut Core, id: &str, item: &str) {
    c.handle_action(UiAction::Assistant(AssistantAction::ToggleItem {
        proposal: id.to_owned(),
        item: item.to_owned(),
    }));
}

/// The ids of the checked items of the card of `id`, in card order.
fn checked(c: &Core, id: &str) -> Vec<String> {
    c.assist_card(id, "x")
        .items
        .iter()
        .filter(|i| i.checked)
        .map(|i| i.id.clone())
        .collect()
}

/// Accept `id` (every item), then: one undo step, the render as the golden says, the song saves
/// and reopens the same, one undo puts the song back exactly, redo gives the beat back.
pub(super) fn accept_and_check(c: &mut Core, id: &str, render_golden: &str) {
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    c.assist_accept(id, None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    let after = c.doc().clone();
    golden_db(render_golden, render_db(c));
    let text = save_project(&after);
    let back = load_project(&text, c.registry()).unwrap();
    assert_eq!(
        save_project(&back),
        text,
        "the song saves and reopens as it is"
    );
    assert!(c.undo());
    assert_eq!(c.doc(), &before, "one undo puts the song back exactly");
    assert!(c.redo());
    assert_eq!(c.doc(), &after);
}

// ------------------------------------------------------------------ (a) boom-bap

const SENTENCE_A: &str = "a 92 bpm boom-bap beat in A minor: drums, bass, chords, a reverb bus";

/// The model's work for (a): it reads the song, makes drums, chords and a bass, and proposes them.
fn script_a() -> FakeProvider {
    let key = Key::new(9, KeyMode::Minor);
    let chords = plan(key, Mood::Melancholy, 3);
    let specs = chord_specs(key, &chords, 1, 1);
    FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::tool_call(
            "gen_drums",
            json!({"style": "broken_beat", "bars": 4, "swing": 30, "fill_every": 4, "seed": 92}),
        ))
        .then(Reply::tool_call(
            "gen_chords",
            json!({"key": "A minor", "mood": "melancholy", "slots": 4, "beats_per_chord": 4, "seed": 3, "spice": 0.3}),
        ))
        .then(Reply::tool_call(
            "gen_bassline",
            json!({"chords": specs, "pattern": "root-fifth", "from_bar": 1, "to_bar": 4, "seed": 5}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Boom-bap beat in A minor",
                "summary": "92 bpm in A minor: drums, a chord pad and a bass on new tracks, the chords on the chord lane, a drum bus and a reverb the pad and drums send to.",
                "items": [
                    {"title": "92 bpm in A minor", "ops": [
                        {"op": "set_tempo", "bpm": 92},
                        {"op": "set_key", "root": "A", "scale": "natural_minor"}]},
                    {"title": "Chords on the chord lane, bars 1-4", "ops": [
                        {"op": "write_chords", "chords": specs, "mode": "merge"}]},
                    {"title": "Drums: a boom-bap groove", "ops": [
                        {"op": "create_instrument", "type_id": "atomik.drum-machine", "name": "AI drums", "ref": "$D"},
                        {"op": "add_note_lane", "track": "$D", "name": "boom-bap", "ref": "$DL"},
                        {"op": "add_clip", "lane": "$DL", "start_bar": 1, "bars": 4, "notes": "draft:g1", "name": "Boom-bap"}]},
                    {"title": "Chord pad: the chords voiced", "ops": [
                        {"op": "create_instrument", "type_id": "atomik.poly-synth", "name": "AI chords", "ref": "$C"},
                        {"op": "add_note_lane", "track": "$C", "name": "chords", "ref": "$CL"},
                        {"op": "add_clip", "lane": "$CL", "start_bar": 1, "bars": 4, "notes": "draft:g2", "name": "Chords"}]},
                    {"title": "Bass: root and fifth under the chords", "depends_on": ["i2"], "ops": [
                        {"op": "create_instrument", "type_id": "atomik.mono-bass", "name": "AI bass", "ref": "$B"},
                        {"op": "add_note_lane", "track": "$B", "name": "bass", "ref": "$BL"},
                        {"op": "add_clip", "lane": "$BL", "start_bar": 1, "bars": 4, "notes": "draft:g3", "name": "Bass"}]},
                    {"title": "A drum bus", "depends_on": ["i3"], "ops": [
                        {"op": "create_bus", "name": "Drum bus", "tracks": ["$D"], "ref": "$DB"}]},
                    {"title": "A reverb on a send return", "depends_on": ["i3"], "ops": [
                        {"op": "add_return", "type_id": "atomik.space-reverb", "name": "Room", "ref": "$R"}]},
                    {"title": "The pad and the drums send to the reverb", "depends_on": ["i3", "i4", "i7"], "ops": [
                        {"op": "set_mix", "track": "$C", "send": {"to": "$R", "level_db": -10}},
                        {"op": "set_mix", "track": "$D", "send": {"to": "$R", "level_db": -18}}]},
                    {"title": "Mark bars 1-4 as the groove", "ops": [
                        {"op": "add_section", "name": "groove", "from_bar": 1, "to_bar": 4}]}
                ]
            }),
        ))
        .then(Reply::text(
            "One card with nine parts: preview it, then accept it or uncheck what you do not want.",
        ))
}

#[test]
fn a_boom_bap_beat_is_one_card_one_undo_step_and_renders_as_the_golden() {
    let mut c = core();
    let before = c.doc().clone();
    let script = script_a();
    let handle = script.handle();
    let mut agent = run(&mut c, SENTENCE_A, script);
    assert!(handle.unmet().is_empty(), "{:?}", handle.unmet());
    assert_eq!(c.doc(), &before, "nothing changes before the user accepts");
    let seen = handle.requests();
    assert!(seen[0].system.contains("Building a beat or a section"));
    assert!(seen.len() >= 5);
    assert_eq!(
        c.assist().proposals().len(),
        1,
        "one proposal, not one per part"
    );
    let card = c.assist_card("p1", "x");
    assert_eq!(card.items.len(), 9);
    assert!(card.items.iter().all(|i| !i.destructive && i.checked));
    assert!(
        card.touches.is_empty(),
        "everything it makes is new: no chip that selects nothing, got {:?}",
        card.touches
    );
    golden("beat_boom_bap_proposal.json", &proposal_text(&c, "p1"));
    accept_and_check(&mut c, "p1", "beat_boom_bap_render.txt");
    agent.shutdown(&mut c);
}

#[test]
fn unchecking_a_track_unchecks_its_clips_sends_and_bus_and_a_partial_accept_keeps_the_rest() {
    let mut c = core();
    let mut agent = run(&mut c, SENTENCE_A, script_a());
    // The card: every item is checked; unchecking the drums takes the drum bus and the sends.
    assert_eq!(checked(&c, "p1").len(), 9);
    toggle(&mut c, "p1", "i3");
    let left = checked(&c, "p1");
    for gone in ["i3", "i6", "i7", "i8"] {
        assert!(
            !left.contains(&gone.to_owned()),
            "{gone} stays checked: {left:?}"
        );
    }
    for stays in ["i1", "i2", "i4", "i5", "i9"] {
        assert!(left.contains(&stays.to_owned()), "{stays}: {left:?}");
    }
    // Unchecking the chords on the lane takes the bass that follows them.
    toggle(&mut c, "p1", "i2");
    assert!(!checked(&c, "p1").contains(&"i5".to_owned()));
    // Checking the sends again brings back everything they need.
    toggle(&mut c, "p1", "i8");
    let back = checked(&c, "p1");
    for needed in ["i3", "i4", "i7", "i8"] {
        assert!(back.contains(&needed.to_owned()), "{needed}: {back:?}");
    }
    assert!(
        !back.contains(&"i2".to_owned()),
        "the chords stay off: {back:?}"
    );

    // A partial accept: the sends and what they need, nothing else, as one undo step.
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let tracks = before.song.tracks.len();
    let report = c.assist_accept("p1", Some(&["i8".to_owned()])).unwrap();
    assert!(!report.destructive);
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    assert_eq!(
        c.doc().song.tracks.len(),
        tracks + 2,
        "the drums and the pad, no bass"
    );
    assert!(c.doc().console.returns[0].is_some(), "the reverb exists");
    assert_eq!(
        c.doc().song.harmony.chords.len(),
        0,
        "the chords were not accepted"
    );
    assert!(
        c.assist()
            .proposal("p1")
            .unwrap()
            .applied
            .contains(&"i8".to_owned())
    );
    // The rest is still on the card, and a second accept is a second step.
    assert!(c.assist_card("p1", "x").items.iter().any(|i| !i.applied));
    c.assist_accept("p1", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 2);
    assert_eq!(c.doc().song.tracks.len(), tracks + 3);
    assert!(c.undo());
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn a_preview_of_the_beat_is_the_song_and_ending_it_puts_the_song_back() {
    let mut c = core();
    let before = c.doc().clone();
    let mut agent = run(&mut c, SENTENCE_A, script_a());
    c.assist_preview("p1", None).unwrap();
    assert_eq!(
        c.doc().song.tracks.len(),
        3,
        "the previewed song has the tracks"
    );
    c.end_assist_preview();
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

// ------------------------------------------------------------------ (b) house loop

const SENTENCE_B: &str =
    "a 16-bar house loop with an intro and a drop, a sidechained bass and an arp";

fn script_b() -> FakeProvider {
    let key = Key::new(5, KeyMode::Minor);
    let chords = plan(key, Mood::Melancholy, 5);
    let four = chord_specs(key, &chords, 1, 1);
    let sixteen = chord_specs(key, &chords, 1, 4);
    let symbols: Vec<Value> = four.iter().map(|s| s["symbol"].clone()).collect();
    FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::tool_call(
            "gen_drums",
            json!({"style": "four_on_the_floor", "bars": 4, "fill_every": 4, "seed": 2}),
        ))
        .then(Reply::tool_call(
            "gen_bassline",
            json!({"chords": four, "pattern": "syncopated", "from_bar": 1, "to_bar": 4, "seed": 6}),
        ))
        .then(Reply::tool_call(
            "gen_arp",
            json!({"source": "chords", "chords": symbols, "beats_per_chord": 4, "bars": 4,
                   "order": "up", "rate": "1/16", "octaves": 2, "gate": 70}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "16-bar house loop",
                "summary": "124 bpm in F minor: a four-bar loop of drums, a sidechained bass and an arp, moved to bar 5 to leave four bars for an intro, copied across bars 5-16, with the drums alone in the intro.",
                "items": [
                    {"title": "124 bpm in F minor", "ops": [
                        {"op": "set_tempo", "bpm": 124},
                        {"op": "set_key", "root": "F", "scale": "natural_minor"}]},
                    {"title": "Drums: four on the floor", "ops": [
                        {"op": "create_instrument", "type_id": "atomik.drum-machine", "name": "AI drums", "ref": "$D"},
                        {"op": "add_note_lane", "track": "$D", "name": "house drums", "ref": "$DL"},
                        {"op": "add_clip", "lane": "$DL", "start_bar": 1, "bars": 4, "notes": "draft:g1", "name": "House drums"}]},
                    {"title": "Bass: syncopated under the chords", "ops": [
                        {"op": "create_instrument", "type_id": "atomik.mono-bass", "name": "AI bass", "ref": "$B"},
                        {"op": "add_note_lane", "track": "$B", "name": "bass", "ref": "$BL"},
                        {"op": "add_clip", "lane": "$BL", "start_bar": 1, "bars": 4, "notes": "draft:g2", "name": "Bass"}]},
                    {"title": "A compressor on the bass keyed from the drums", "depends_on": ["i2", "i3"], "ops": [
                        {"op": "add_device", "type_id": "atomik.compressor", "track": "$B", "name": "Duck", "ref": "$K"},
                        {"op": "sidechain", "effect": "$K", "source": "$D"}]},
                    {"title": "Arp: sixteenths over two octaves", "ops": [
                        {"op": "create_instrument", "type_id": "atomik.poly-synth", "name": "AI arp", "ref": "$A"},
                        {"op": "add_note_lane", "track": "$A", "name": "arp", "ref": "$AL"},
                        {"op": "add_clip", "lane": "$AL", "start_bar": 1, "bars": 4, "notes": "draft:g3", "name": "Arp"}]},
                    {"title": "Move the loop to bar 5 to leave four bars for the intro", "depends_on": ["i2", "i3", "i5"], "ops": [
                        {"op": "move_range", "from_bar": 1, "to_bar": 4, "at_bar": 5}]},
                    {"title": "The loop across the drop, bars 5-16", "depends_on": ["i6"], "ops": [
                        {"op": "copy_range", "from_bar": 5, "to_bar": 8, "at_bar": 9},
                        {"op": "copy_range", "from_bar": 5, "to_bar": 8, "at_bar": 13}]},
                    {"title": "The drums alone in the intro", "depends_on": ["i6"], "ops": [
                        {"op": "copy_range", "from_bar": 5, "to_bar": 8, "at_bar": 1, "tracks": ["$D"]}]},
                    {"title": "The chords for 16 bars", "depends_on": ["i6"], "ops": [
                        {"op": "write_chords", "chords": sixteen, "mode": "merge"}]},
                    {"title": "Mark the intro and the drop", "depends_on": ["i6"], "ops": [
                        {"op": "add_section", "name": "intro", "from_bar": 1, "to_bar": 4},
                        {"op": "add_section", "name": "drop", "from_bar": 5, "to_bar": 16}]},
                    {"title": "Colour the tracks", "depends_on": ["i2", "i3", "i5"], "ops": [
                        {"op": "run_command", "id": "sequencer.track_color", "args": {"tracks": ["$D"], "color": "red"}},
                        {"op": "run_command", "id": "sequencer.track_color", "args": {"tracks": ["$B"], "color": "blue"}},
                        {"op": "run_command", "id": "sequencer.track_color", "args": {"tracks": ["$A"], "color": "green"}}],
                    },
                    {"title": "The song ends with bar 16", "ops": [
                        {"op": "set_song_end", "bar": 16}]}
                ]
            }),
        ))
        .then(Reply::text("Twelve parts in one card: preview, then accept."))
}

fn clips_of(c: &Core, track: usize) -> Vec<i64> {
    let mut v: Vec<i64> = c.doc().song.tracks[track]
        .lanes
        .iter()
        .flat_map(|l| {
            l.clips
                .iter()
                .map(|x| x.start / crate::assist::test_support::BAR)
        })
        .collect();
    v.sort_unstable();
    v
}

#[test]
fn a_sixteen_bar_house_loop_is_one_card_and_a_duplicated_drop_brings_its_chords() {
    let mut c = core();
    let before = c.doc().clone();
    let script = script_b();
    let handle = script.handle();
    let mut agent = run(&mut c, SENTENCE_B, script);
    assert!(handle.unmet().is_empty(), "{:?}", handle.unmet());
    assert_eq!(c.doc(), &before, "nothing changes before the user accepts");
    assert_eq!(c.assist().proposals().len(), 1);
    assert_eq!(c.assist_card("p1", "x").items.len(), 12);
    golden("beat_house_loop_proposal.json", &proposal_text(&c, "p1"));
    let depth = c.document().undo_depth();
    c.assist_accept("p1", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
    // Drums: the intro and the drop. Bass and arp: the drop only.
    assert_eq!(clips_of(&c, 0), [0, 4, 8, 12]);
    assert_eq!(clips_of(&c, 1), [4, 8, 12]);
    assert_eq!(clips_of(&c, 2), [4, 8, 12]);
    let ranges: Vec<(&str, i64)> = c
        .doc()
        .song
        .ranges
        .iter()
        .map(|r| (r.name.as_str(), r.start / crate::assist::test_support::BAR))
        .collect();
    assert_eq!(ranges, [("intro", 0), ("drop", 4)]);
    assert_eq!(c.doc().song.harmony.chords.len(), 16);
    // The bass compressor is keyed from the drums.
    let keyed = c
        .doc()
        .cables
        .iter()
        .filter(|cable| cable.to.socket.starts_with("sc_in_"))
        .count();
    assert_eq!(keyed, 2);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    assert!(c.redo());
    golden_db("beat_house_loop_render.txt", render_db(&c));

    // "Repeat the drop": the follow-up request duplicates the section with its chords.
    let song = c.doc().clone();
    let depth = c.document().undo_depth();
    let again = FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Repeat the drop after a break",
                "items": [
                    {"title": "Duplicate the drop after itself", "ops": [
                        {"op": "duplicate_section", "section": "s2"}]},
                    {"title": "Open a four-bar break before the drop", "ops": [
                        {"op": "insert_bars", "at_bar": 5, "count": 4}]}
                ]
            }),
        ))
        .then(Reply::text("The drop repeats, chords included."));
    let handle = again.handle();
    let mut second = run(
        &mut c,
        "repeat the drop once more, after a 4-bar break",
        again,
    );
    let seen = format!("{:?}", handle.requests()[1].messages);
    assert!(
        seen.contains("drop"),
        "the summary names the section: {seen}"
    );
    c.assist_accept("p2", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert_eq!(c.doc().song.harmony.chords.len(), 28);
    assert_eq!(c.doc().song.ranges.len(), 3);
    assert!(c.undo());
    assert_eq!(c.doc(), &song);
    second.shutdown(&mut c);
    agent.shutdown(&mut c);
}

#[test]
fn the_house_loop_saves_and_reopens_and_undoes_exactly() {
    let mut c = core();
    let mut agent = run(&mut c, SENTENCE_B, script_b());
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    c.assist_accept("p1", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    let after = c.doc().clone();
    let text = save_project(&after);
    let back = load_project(&text, c.registry()).unwrap();
    assert_eq!(
        save_project(&back),
        text,
        "the song saves and reopens as it is"
    );
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn unchecking_the_bass_track_takes_its_sidechain_and_the_arrangement_that_needs_it() {
    let mut c = core();
    let mut agent = run(&mut c, SENTENCE_B, script_b());
    toggle(&mut c, "p1", "i3");
    let left = checked(&c, "p1");
    for gone in ["i3", "i4", "i6", "i7", "i8", "i9", "i10", "i11"] {
        assert!(!left.contains(&gone.to_owned()), "{gone}: {left:?}");
    }
    assert_eq!(left, ["i1", "i2", "i5", "i12"]);
    // What is left applies by itself: tempo, drums and arp, no bass.
    let tracks = c.doc().song.tracks.len();
    c.assist_accept("p1", Some(&left)).unwrap();
    assert_eq!(c.doc().song.tracks.len(), tracks + 2);
    assert!(c.undo());
    agent.shutdown(&mut c);
}

// ------------------------------------------------------------------ (c) pad and melody

const SENTENCE_C: &str = "use my warm pad preset and a melody over the chorus";

fn script_c() -> FakeProvider {
    FakeProvider::new()
        .then(Reply::tool_call("song_summary", json!({})))
        .then(Reply::tool_call("library_items", json!({"query": "warm pad"})))
        .then(Reply::tool_call(
            "gen_chords",
            json!({"key": "A minor", "slots": 4, "beats_per_chord": 4,
                   "locked": ["Am", "F", "C", "G"], "voicing": {"register": 1}}),
        ))
        .then(Reply::tool_call(
            "gen_melody",
            json!({"scale": {"root": "A", "type": "natural_minor"}, "follow": "chords",
                   "from_bar": 5, "to_bar": 8, "contour": "arch", "density": 0.4, "seed": 4}),
        ))
        .then(Reply::tool_call(
            "propose",
            json!({
                "title": "Warm pad and a melody for the chorus",
                "summary": "Your Warm Pad preset on a new track playing the chorus chords, and an arching A minor melody on a new lead track.",
                "items": [
                    {"title": "Your Warm Pad preset on a new track", "ops": [
                        {"op": "load_library_item", "item": "lib1", "name": "Warm pad", "ref": "$P"}]},
                    {"title": "The pad plays the chorus chords, bars 5-8", "depends_on": ["i1"], "ops": [
                        {"op": "add_note_lane", "track": "$P", "name": "pad chords", "ref": "$PL"},
                        {"op": "add_clip", "lane": "$PL", "start_bar": 5, "bars": 4, "notes": "draft:g1", "name": "Pad chords"}]},
                    {"title": "A lead track with a melody over the chorus", "ops": [
                        {"op": "create_instrument", "type_id": "atomik.poly-synth", "name": "AI lead", "ref": "$M"},
                        {"op": "add_note_lane", "track": "$M", "name": "melody", "ref": "$ML"},
                        {"op": "add_clip", "lane": "$ML", "start_bar": 5, "bars": 4, "notes": "draft:g2", "name": "Melody"}]}
                ]
            }),
        ))
        .then(Reply::text("A pad and a melody for the chorus: preview it first."))
}

fn question_script() -> FakeProvider {
    FakeProvider::new()
        .then(Reply::tool_call(
            "manual_search",
            json!({"query": "help mode", "lang": "en"}),
        ))
        .then(Reply::tool_call(
            "manual_section",
            json!({"anchor": "help-mode"}),
        ))
        .then(Reply::text(
            "Help Mode explains the control under the pointer. [Manual: Help Mode]",
        ))
}

/// The user's library and a song with a chorus: Am F C G over bars 5-8.
fn chorus_song(tmp: &Tmp) -> Core {
    let mut c = library_core(tmp);
    setup(
        &mut c,
        json!([
            {"op": "write_chords", "mode": "replace", "chords": [
                {"bar": 5, "symbol": "Am", "beats": 4}, {"bar": 6, "symbol": "F", "beats": 4},
                {"bar": 7, "symbol": "C", "beats": 4}, {"bar": 8, "symbol": "G", "beats": 4}]},
            {"op": "add_section", "name": "chorus", "from_bar": 5, "to_bar": 8}
        ]),
    );
    c
}

#[test]
fn a_warm_pad_and_a_melody_over_the_chorus_and_a_question_answered_with_a_citation() {
    let tmp = Tmp::new("beat-c");
    let mut c = chorus_song(&tmp);
    let before = c.doc().clone();
    let script = script_c();
    let handle = script.handle();
    let mut agent = AssistAgent::inline(None);
    agent.start(&mut c, request(SENTENCE_C, script)).unwrap();
    pump(&mut agent, &mut c);
    assert!(
        c.assist().proposal("p2").is_some(),
        "the model was told:
{}",
        refusals(&handle)
    );
    assert!(handle.unmet().is_empty(), "{:?}", handle.unmet());
    assert_eq!(c.doc(), &before, "nothing changes before the user accepts");
    let seen = handle.requests();
    let results = format!("{:?}", seen.last().unwrap().messages);
    assert!(!results.contains("atomik-assist-library") && !results.contains(".atomikpatch"));
    assert_eq!(c.assist_card("p2", "x").items.len(), 3);
    golden("beat_pad_melody_proposal.json", &proposal_text(&c, "p2"));

    // The same conversation: a question about the program, answered from the manual.
    let q = question_script();
    let qh = q.handle();
    agent
        .start(&mut c, request("what does help mode do?", q))
        .unwrap();
    pump(&mut agent, &mut c);
    assert!(qh.unmet().is_empty());
    let Some(Entry::Assistant(answer)) = agent.chat().entries.last() else {
        panic!("no answer: {:?}", agent.chat().entries);
    };
    let cited = crate::assist::teach::resolve_citations(answer);
    assert_eq!(cited.links.len(), 1, "{answer}");
    assert_eq!(cited.links[0].section, "help-mode");
    assert!(
        agent
            .chat()
            .entries
            .iter()
            .any(|e| matches!(e, Entry::User(t) if t == SENTENCE_C)),
        "the beat request is still in the conversation"
    );
    assert_eq!(c.doc(), &before, "a question changes nothing");
    assert_eq!(
        c.assist_card("p2", "x").items.len(),
        3,
        "the card is still there"
    );

    // Uncheck the pad's track: its chords go with it; the melody stays.
    toggle(&mut c, "p2", "i1");
    assert_eq!(checked(&c, "p2"), ["i3"]);
    toggle(&mut c, "p2", "i2");
    assert_eq!(
        checked(&c, "p2"),
        ["i1", "i2", "i3"],
        "checking a part brings what it needs"
    );
    accept_and_check(&mut c, "p2", "beat_pad_melody_render.txt");
    agent.shutdown(&mut c);
}

#[test]
fn the_warm_pad_preset_is_loaded_as_the_library_item_says() {
    let tmp = Tmp::new("beat-c2");
    let mut c = chorus_song(&tmp);
    let mut agent = run(&mut c, SENTENCE_C, script_c());
    c.assist_accept("p2", None).unwrap();
    let pad = &c.doc().song.tracks[0].device;
    let cutoff = f64::from(c.doc().device(pad).unwrap().params["filter.cutoff"]);
    assert!((cutoff - 900.0).abs() < 1.0, "the preset's sound: {cutoff}");
    agent.shutdown(&mut c);
}

// ------------------------------------------------------------------ undo and redo of a partial accept

fn applied_of(c: &Core, id: &str) -> Vec<String> {
    let mut v = c.assist().proposal(id).unwrap().applied.clone();
    v.sort();
    v
}

fn card_applied(c: &Core, id: &str) -> Vec<String> {
    let mut v: Vec<String> = c
        .assist_card(id, "x")
        .items
        .iter()
        .filter(|i| i.applied)
        .map(|i| i.id.clone())
        .collect();
    v.sort();
    v
}

#[test]
fn undoing_a_partial_accept_marks_its_items_not_applied_and_the_card_can_be_accepted_whole() {
    let mut c = core();
    let before = c.doc().clone();
    let mut agent = run(&mut c, SENTENCE_A, script_a());
    c.assist_accept("p1", Some(&["i8".to_owned()])).unwrap();
    assert_eq!(applied_of(&c, "p1"), ["i3", "i4", "i7", "i8"]);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    assert!(
        card_applied(&c, "p1").is_empty(),
        "nothing is applied any more"
    );
    assert_eq!(c.assist_card("p1", "x").items.len(), 9);
    // Accept the whole card: one undo step, and one undo puts the song back.
    let depth = c.document().undo_depth();
    c.assist_accept("p1", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert_eq!(c.doc().song.tracks.len(), 3);
    assert!(c.assist().proposal("p1").unwrap().remaining().is_empty());
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    assert!(card_applied(&c, "p1").is_empty());
    agent.shutdown(&mut c);
}

#[test]
fn an_item_that_needs_a_ref_of_an_undone_item_applies_again_with_it() {
    let mut c = core();
    let before = c.doc().clone();
    let mut agent = run(&mut c, SENTENCE_A, script_a());
    c.assist_accept("p1", Some(&["i3".to_owned()])).unwrap();
    let drums = c.doc().clone();
    // The drum bus names $D, which the first step made.
    c.assist_accept("p1", Some(&["i6".to_owned()])).unwrap();
    assert!(c.undo(), "the bus step");
    assert_eq!(c.doc(), &drums);
    assert_eq!(
        applied_of(&c, "p1"),
        ["i3"],
        "the drums stay, the bus is open again"
    );
    c.assist_accept("p1", Some(&["i6".to_owned()])).unwrap();
    assert_eq!(applied_of(&c, "p1"), ["i3", "i6"]);
    // Both steps undone, then the bus alone brings the drums with it.
    assert!(c.undo());
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    c.assist_accept("p1", Some(&["i6".to_owned()])).unwrap();
    assert_eq!(applied_of(&c, "p1"), ["i3", "i6"]);
    agent.shutdown(&mut c);
}

#[test]
fn redo_marks_the_items_applied_again_and_a_new_edit_drops_them_for_good() {
    let mut c = core();
    let mut agent = run(&mut c, SENTENCE_A, script_a());
    c.assist_accept("p1", Some(&["i8".to_owned()])).unwrap();
    let partial = card_applied(&c, "p1");
    assert_eq!(partial, ["i3", "i4", "i7", "i8"]);
    assert!(c.undo());
    assert!(card_applied(&c, "p1").is_empty());
    assert!(c.redo());
    assert_eq!(
        card_applied(&c, "p1"),
        partial,
        "the card shows the partial state"
    );
    assert!(matches!(
        c.assist().proposal("p1").unwrap().status,
        crate::assist::Status::Open
    ));
    // Undo, then a different edit: the redo side is gone and so are the marks.
    assert!(c.undo());
    c.apply_command(atomik_model::Command::SetTempo(100.0))
        .unwrap();
    assert!(!c.redo());
    assert!(card_applied(&c, "p1").is_empty());
    agent.shutdown(&mut c);
}

mod undo_properties {
    use super::*;
    use crate::assist::{ProposalDraft, ProposalItem};
    use proptest::prelude::*;

    #[derive(Debug, Clone)]
    enum Act {
        Accept(u8),
        Undo,
        Redo,
    }

    fn items() -> Vec<ProposalItem> {
        let item = |id: &str, deps: &[&str], ops: Value| ProposalItem {
            id: id.to_owned(),
            title: id.to_owned(),
            depends_on: deps.iter().map(|d| (*d).to_owned()).collect(),
            ops: serde_json::from_value(ops).unwrap(),
        };
        vec![
            item("i1", &[], json!([{"op": "set_tempo", "bpm": 100}])),
            item(
                "i2",
                &[],
                json!([{"op": "create_instrument", "type_id": "atomik.poly-synth", "name": "A", "ref": "$A"}]),
            ),
            item(
                "i3",
                &["i2"],
                json!([{"op": "create_bus", "name": "Bus", "tracks": ["$A"], "ref": "$B"}]),
            ),
            item(
                "i4",
                &["i2"],
                json!([{"op": "add_return", "type_id": "atomik.space-reverb", "ref": "$R"}]),
            ),
            item(
                "i5",
                &["i2", "i4"],
                json!([{"op": "set_mix", "track": "$A", "send": {"to": "$R", "level_db": -12}}]),
            ),
            item(
                "i6",
                &[],
                json!([{"op": "add_section", "name": "s", "from_bar": 1, "to_bar": 2}]),
            ),
        ]
    }

    fn act() -> impl Strategy<Value = Act> {
        prop_oneof![
            (1u8..64).prop_map(Act::Accept),
            Just(Act::Undo),
            Just(Act::Redo),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]

        /// Random partial accepts, undos and redos: the card always says what the undo
        /// history says, and in the end the whole card still accepts as one step.
        #[test]
        fn the_card_follows_undo_and_redo(acts in proptest::collection::vec(act(), 1..12)) {
            let mut c = core();
            let before = c.doc().clone();
            let draft = ProposalDraft {
                request: "r1".to_owned(),
                created: "2026-12-06T10:00:00Z".to_owned(),
                title: "Parts".to_owned(),
                summary: String::new(),
                items: items(),
            };
            let id = c.assist_propose(draft).unwrap().id;
            let all = items();
            // The model: the steps applied (newest last) and the ones redo would redo.
            let mut done: Vec<Vec<String>> = Vec::new();
            let mut redo: Vec<Vec<String>> = Vec::new();
            for a in acts {
                match a {
                    Act::Accept(mask) => {
                        let chosen: Vec<String> = all
                            .iter()
                            .enumerate()
                            .filter(|(n, _)| mask & (1 << n) != 0)
                            .map(|(_, i)| i.id.clone())
                            .collect();
                        let want = crate::assist::proposal::closure(&all, &chosen).unwrap();
                        let have: Vec<String> = done.iter().flatten().cloned().collect();
                        let todo: Vec<String> =
                            want.into_iter().filter(|i| !have.contains(i)).collect();
                        let r = c.assist_accept(&id, Some(&chosen));
                        if todo.is_empty() {
                            prop_assert!(r.is_err());
                        } else {
                            prop_assert!(r.is_ok(), "{:?}", r.err());
                            done.push(todo);
                            redo.clear();
                        }
                    }
                    Act::Undo => {
                        let did = c.undo();
                        prop_assert_eq!(did, !done.is_empty());
                        if let Some(s) = done.pop() {
                            redo.push(s);
                        }
                    }
                    Act::Redo => {
                        let did = c.redo();
                        prop_assert_eq!(did, !redo.is_empty());
                        if let Some(s) = redo.pop() {
                            done.push(s);
                        }
                    }
                }
                let mut want: Vec<String> = done.iter().flatten().cloned().collect();
                want.sort();
                prop_assert_eq!(applied_of(&c, &id), want.clone());
                prop_assert_eq!(card_applied(&c, &id), want);
            }
            // However it went: undo everything, and the whole card is one step again.
            while c.undo() {}
            prop_assert_eq!(c.doc(), &before);
            prop_assert!(applied_of(&c, &id).is_empty());
            let depth = c.document().undo_depth();
            prop_assert!(c.assist_accept(&id, None).is_ok());
            prop_assert_eq!(c.document().undo_depth(), depth + 1);
            prop_assert!(c.undo());
            prop_assert_eq!(c.doc(), &before);
        }
    }
}

// ------------------------------------------------------------------ generators follow the drafted chords

#[test]
fn a_bass_a_melody_and_an_arp_follow_the_chords_the_request_drafted_without_being_given_them() {
    let mut c = core();
    let before = c.doc().clone();
    let chords = json!([
        {"bar": 1, "symbol": "Am", "beats": 4}, {"bar": 2, "symbol": "F", "beats": 4},
        {"bar": 3, "symbol": "C", "beats": 4}, {"bar": 4, "symbol": "G", "beats": 4}
    ]);
    let chords_item = json!({"title": "Chords on the chord lane", "ops": [
        {"op": "set_key", "root": "A", "scale": "natural_minor"},
        {"op": "write_chords", "chords": chords, "mode": "merge"}]});
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({"title": "Chords first", "items": [chords_item.clone()]}),
        ))
        .then(Reply::tool_call(
            "gen_bassline",
            json!({"pattern": "root", "from_bar": 1, "to_bar": 4, "seed": 1}),
        ))
        .then(Reply::tool_call(
            "gen_melody",
            json!({"follow": "chords", "from_bar": 1, "to_bar": 4, "seed": 2}),
        ))
        .then(Reply::tool_call(
            "gen_arp",
            json!({"source": "chord_lane", "from_bar": 1, "bars": 4}),
        ))
        // Chords you give always win over the drafted ones.
        .then(Reply::tool_call(
            "gen_bassline",
            json!({"chords": [{"bar": 1, "symbol": "F", "beats": 16}], "from_bar": 1, "to_bar": 4}),
        ))
        .then(Reply::tool_call(
            "revise_proposal",
            json!({"id": "p1", "title": "Chords and a bass", "items": [
                chords_item,
                {"title": "Bass under the chords", "depends_on": ["i1"], "ops": [
                    {"op": "create_instrument", "type_id": "atomik.mono-bass", "name": "AI bass", "ref": "$B"},
                    {"op": "add_note_lane", "track": "$B", "name": "bass", "ref": "$BL"},
                    {"op": "add_clip", "lane": "$BL", "start_bar": 1, "bars": 4, "notes": "draft:g1"}]}
            ]}),
        ))
        .then(Reply::text("Chords and a bass: preview it, then accept."));
    let handle = script.handle();
    let mut agent = AssistAgent::inline(None);
    agent
        .start(
            &mut c,
            request("chords in A minor and a bass under them", script),
        )
        .unwrap();
    pump(&mut agent, &mut c);
    assert!(handle.unmet().is_empty(), "{:?}", handle.unmet());
    assert_eq!(c.doc(), &before, "nothing changes before the user accepts");
    let seen = handle.requests();
    let told = format!("{:?}", seen.last().unwrap().messages);
    assert_eq!(
        told.matches("the chords drafted in p1").count(),
        3,
        "the bass, the melody and the arp say which chords they followed: {told}"
    );
    assert!(told.contains("the chords you wrote"), "{told}");
    // The bass follows A, F, C, G: its first note of each bar is the root of that bar's chord.
    let bass = c.assist().draft("draft:g1").expect("the bass draft");
    let roots: Vec<u8> = bass
        .iter()
        .filter(|n| n.start % 4.0 == 0.0)
        .map(|n| match &n.key {
            atomik_model::assist_ops::KeySpec::Midi(k) => k % 12,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(roots, [9, 5, 0, 7]);
    // The revised card is one proposal holding chords and bass, accepted as one undo step.
    assert_eq!(c.assist().proposals().len(), 1);
    let depth = c.document().undo_depth();
    c.assist_accept("p1", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert_eq!(c.doc().song.harmony.chords.len(), 4);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn without_drafted_chords_a_generator_still_reads_the_song_and_says_so() {
    let mut c = core();
    setup(
        &mut c,
        json!([{"op": "write_chords", "mode": "replace", "chords": [
            {"bar": 1, "symbol": "Dm", "beats": 16}]}]),
    );
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "gen_bassline",
            json!({"from_bar": 1, "to_bar": 4}),
        ))
        .then(Reply::text("Drafted a bass."));
    let handle = script.handle();
    let mut agent = AssistAgent::inline(None);
    agent.start(&mut c, request("a bass", script)).unwrap();
    pump(&mut agent, &mut c);
    let told = format!("{:?}", handle.requests().last().unwrap().messages);
    assert!(told.contains("the song's chord lane"), "{told}");
    assert!(!told.contains("drafted in"), "{told}");
    agent.shutdown(&mut c);
}

// ------------------------------------------------------------------ the song end

#[test]
fn a_requested_length_ends_the_song_in_one_undo_step() {
    let mut c = core();
    let before = c.doc().clone();
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "propose",
            json!({"title": "An eight-bar song", "items": [
                {"title": "The song ends with bar 8", "ops": [{"op": "set_song_end", "bar": 8}]}]}),
        ))
        .then(Reply::text("Eight bars."));
    let mut agent = run(&mut c, "make the song 8 bars long", script);
    assert_eq!(c.doc(), &before);
    let diff = c.assist().proposal("p1").unwrap().diff.join("|");
    assert!(diff.contains("~ Length: 16 bars"), "{diff}");
    assert!(diff.contains("-> 8 bars"), "{diff}");
    assert!(!diff.contains("Cables"), "{diff}");
    let depth = c.document().undo_depth();
    c.assist_accept("p1", None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert_eq!(
        c.doc().song.end_tick(),
        8 * crate::assist::test_support::BAR
    );
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}
