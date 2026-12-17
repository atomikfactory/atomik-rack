//! The proposal lifecycle on a headless app core: draft, preview, accept, reject, stale, the
//! recording gate, and the properties that make an accepted proposal as safe as any edit.

use super::*;
use crate::app_core::{AppCore, default_registry};
use crate::sink::RecordingSink;
use atomik_core::PPQ;
use atomik_model::{
    Clip, ClipContent, ClipId, Command, CreateOptions, CreateSource, Note, SongCommand,
    WorkflowCommand, empty_doc, load_project, save_project,
};
use atomik_ui::{TransportAction, UiAction};
use proptest::prelude::*;
use serde_json::{Value, json};

const SYNTH: &str = "atomik.poly-synth";
const BAR: i64 = 4 * PPQ;

fn note_clip(start: i64, length: i64, notes: &[(i64, u8)]) -> Clip {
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
        pattern_offset: 0,
        controllers: Vec::new(),
        name: None,
        color: None,
        grid: None,
        content: ClipContent::Notes(
            notes
                .iter()
                .map(|&(tick, key)| Note::new(tick, PPQ, key, 0.8))
                .collect(),
        ),
    }
}

/// Two synth tracks (`t1`, `t2`) and a clip of two notes on the first (`c1`).
fn core() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_registry(RecordingSink::new(), default_registry(), empty_doc(), None);
    for _ in 0..2 {
        c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
            index: usize::MAX,
            source: CreateSource::Type(SYNTH.to_owned()),
            key: None,
            options: CreateOptions::default(),
        }))
        .unwrap();
    }
    let first = c.doc().song.tracks[0].device.clone();
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: first,
        lane: 0,
        clip: note_clip(0, 2 * BAR, &[(0, 48), (PPQ, 55)]),
    }))
    .unwrap();
    c.sink_mut().take();
    c
}

fn items(v: Value) -> Vec<ProposalItem> {
    serde_json::from_value(v).expect("items parse")
}

fn draft(request: &str, title: &str, list: Value) -> ProposalDraft {
    ProposalDraft {
        request: request.to_owned(),
        created: "2026-12-03T14:02:11Z".to_owned(),
        title: title.to_owned(),
        summary: "A test proposal.".to_owned(),
        items: items(list),
    }
}

/// Two items: a lane with a clip on it (the clip depends on the lane), and a tempo.
fn lane_and_tempo() -> Value {
    json!([
        {"id": "i1", "title": "A new lane", "ops": [
            {"op": "add_note_lane", "track": "t2", "name": "bass", "ref": "$L"}]},
        {"id": "i2", "title": "A clip on it", "depends_on": ["i1"], "ops": [
            {"op": "add_clip", "lane": "$L", "start_bar": 3, "bars": 2, "ref": "$C",
             "notes": [{"start": 0, "len": 1, "key": "A1"}, {"start": 2, "len": 1, "key": 33}]}]},
        {"id": "i3", "title": "Tempo 90", "ops": [{"op": "set_tempo", "bpm": 90}]}
    ])
}

fn propose(c: &mut AppCore<RecordingSink>, list: Value) -> String {
    c.assist_propose(draft("r1", "Bass drop", list))
        .unwrap_or_else(|e| panic!("{e}"))
        .id
}

fn lanes(c: &AppCore<RecordingSink>, track: usize) -> usize {
    c.doc().song.tracks[track].lanes.len()
}

#[test]
fn a_draft_changes_nothing_and_reports_the_diff() {
    let mut c = core();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let report = c
        .assist_propose(draft("r1", "Bass drop", lane_and_tempo()))
        .unwrap();
    assert_eq!(c.doc(), &before);
    assert_eq!(c.document().undo_depth(), depth);
    assert_eq!(report.id, "p1");
    assert_eq!(report.items, ["i1", "i2", "i3"]);
    assert_eq!(report.notes, 2);
    assert!(!report.destructive);
    assert!(
        report
            .diff
            .iter()
            .any(|l| l.to_lowercase().contains("tempo")),
        "{:?}",
        report.diff
    );
    let entry = c.assist().proposal("p1").unwrap();
    assert_eq!(entry.status, Status::Open);
    assert_eq!(entry.proposal.base_revision, c.document().revision());
    assert!(entry.proposal.touches.tracks.contains(&"t2".to_owned()));
    // What the proposal makes is not a touch: only things in the song, by alias.
    assert!(entry.proposal.touches.clips.is_empty());
    assert!(
        entry
            .proposal
            .touches
            .tracks
            .iter()
            .all(|a| !a.starts_with('$'))
    );
}

#[test]
fn a_refused_op_comes_back_as_a_sentence_for_the_model() {
    let mut c = core();
    let e = c
        .assist_propose(draft(
            "r1",
            "x",
            json!([{"id": "i1", "title": "t", "ops": [
                {"op": "set_tempo", "bpm": 90},
                {"op": "add_clip", "lane": "t9.l1", "start_bar": 1, "bars": 1, "notes": []}]}]),
        ))
        .unwrap_err();
    assert!(
        e.contains("item `i1`") && e.contains("op 2 (add_clip)") && e.contains("t9"),
        "{e}"
    );
    assert!(c.assist().proposals().is_empty());
}

#[test]
fn an_item_must_apply_with_only_what_it_depends_on() {
    let mut c = core();
    let e = c
        .assist_propose(draft(
            "r1",
            "x",
            json!([
                {"id": "i1", "title": "lane", "ops": [
                    {"op": "add_note_lane", "track": "t1", "name": "a", "ref": "$L"}]},
                {"id": "i2", "title": "clip", "ops": [
                    {"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": 1, "notes": []}]}
            ]),
        ))
        .unwrap_err();
    assert!(e.contains("item `i2`") && e.contains("earlier op"), "{e}");
}

#[test]
fn drafting_has_limits() {
    let mut c = core();
    assert!(
        c.assist_propose(draft("r1", " ", lane_and_tempo()))
            .unwrap_err()
            .contains("title")
    );
    let many: Vec<Value> = (0..=200)
        .map(|_| json!({"op": "set_tempo", "bpm": 90}))
        .collect();
    let e = c
        .assist_propose(draft(
            "r1",
            "x",
            json!([{"id": "i1", "title": "t", "ops": many}]),
        ))
        .unwrap_err();
    assert!(e.contains("at most 200 ops"), "{e}");
    let notes: Vec<Value> = (0..4001)
        .map(|i| json!({"start": f64::from(i) / 64.0, "len": 0.01, "key": 60}))
        .collect();
    let e = c
        .assist_propose(draft(
            "r1",
            "x",
            json!([
                {"id": "i1", "title": "t", "ops": [
                    {"op": "add_clip", "lane": "t2.l1", "start_bar": 1, "bars": 64, "notes": notes}]}
            ]),
        ))
        .unwrap_err();
    assert!(e.contains("at most 4000 notes"), "{e}");
    for _ in 0..MAX_PER_REQUEST {
        propose(
            &mut c,
            json!([{"id": "i1", "title": "t", "ops": [{"op": "set_tempo", "bpm": 91}]}]),
        );
    }
    let e = c
        .assist_propose(draft(
            "r1",
            "x",
            json!([{"id": "i1", "title": "t", "ops": [{"op": "set_tempo", "bpm": 92}]}]),
        ))
        .unwrap_err();
    assert!(e.contains("at most 5 proposals"), "{e}");
    // Another request has its own five.
    assert!(
        c.assist_propose(draft(
            "r2",
            "x",
            json!([{"id": "i1", "title": "t", "ops": [{"op": "set_tempo", "bpm": 92}]}])
        ))
        .is_ok()
    );
}

#[test]
fn a_preview_changes_the_song_without_an_undo_step_and_cancel_puts_it_back() {
    let mut c = core();
    // Something to redo: cancel must give it back.
    c.apply_command(Command::SetTempo(111.0)).unwrap();
    assert!(c.undo());
    assert!(c.document().can_redo());
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let id = propose(&mut c, lane_and_tempo());
    let report = c.assist_preview(&id, None).unwrap();
    assert_eq!(report.items, ["i1", "i2", "i3"]);
    assert_ne!(c.doc(), &before);
    assert_eq!(lanes(&c, 1), 2);
    assert_eq!(c.doc().tempo_bpm, 90.0);
    assert_eq!(
        c.document().undo_depth(),
        depth,
        "a preview is no undo step"
    );
    assert_eq!(c.assist_previewing(), Some("p1"));
    assert!(
        !c.document().can_redo(),
        "undo and redo wait while a trial is open"
    );
    c.end_assist_preview();
    assert_eq!(c.doc(), &before);
    assert!(c.document().can_redo());
    assert!(c.assist_previewing().is_none());
    let entry = c.assist().proposal("p1").unwrap();
    assert_eq!(entry.status, Status::Open);
    assert_eq!(
        entry.note, None,
        "the song is the one the proposal was drafted against"
    );
    // The redo history is the one that was kept.
    assert!(c.redo());
    assert_eq!(c.doc().tempo_bpm, 111.0);
}

#[test]
fn accepting_a_preview_is_one_undo_step_named_for_the_proposal() {
    let mut c = core();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let id = propose(&mut c, lane_and_tempo());
    c.assist_preview(&id, None).unwrap();
    let report = c.assist_accept(&id, None).unwrap();
    assert_eq!(report.items, ["i1", "i2", "i3"]);
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert_eq!(c.document().undo_label(), Some("Assistant"));
    assert_eq!(
        c.assist_step_title().as_deref(),
        Some("Assistant: Bass drop")
    );
    assert_eq!(c.assist().proposal(&id).unwrap().status, Status::Accepted);
    assert!(c.assist_previewing().is_none());
    let after = c.doc().clone();
    assert_eq!(after.tempo_bpm, 90.0);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    assert!(c.redo());
    assert_eq!(c.doc(), &after);
}

#[test]
fn accepting_without_a_preview_applies_and_commits_at_once() {
    let mut c = core();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let id = propose(&mut c, lane_and_tempo());
    c.assist_accept(&id, None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert_eq!(
        c.assist_step_title().as_deref(),
        Some("Assistant: Bass drop")
    );
    assert_eq!(c.doc().tempo_bpm, 90.0);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
}

#[test]
fn the_history_row_carries_the_title() {
    let mut c = core();
    c.set_history_visible(true);
    let id = propose(&mut c, lane_and_tempo());
    c.assist_accept(&id, None).unwrap();
    c.sync_history();
    let labels: Vec<String> = c.history().rows().iter().map(|r| r.label.clone()).collect();
    assert_eq!(
        labels.last().map(String::as_str),
        Some("Assistant: Bass drop"),
        "{labels:?}"
    );
}

#[test]
fn accepting_some_items_brings_their_dependencies_and_nothing_else() {
    let mut c = core();
    let id = propose(&mut c, lane_and_tempo());
    let tempo = c.doc().tempo_bpm;
    let report = c.assist_accept(&id, Some(&["i2".to_owned()])).unwrap();
    assert_eq!(report.items, ["i1", "i2"]);
    assert_eq!(lanes(&c, 1), 2);
    assert_eq!(
        c.doc().tempo_bpm,
        tempo,
        "the unchecked item is not applied"
    );
    let entry = c.assist().proposal(&id).unwrap();
    assert_eq!(entry.status, Status::Open);
    assert_eq!(entry.applied, ["i1", "i2"]);
    assert_eq!(entry.remaining(), ["i3"]);
    // The rest can follow; what was done is not done twice.
    let again = c.assist_accept(&id, None).unwrap();
    assert_eq!(again.items, ["i3"]);
    assert_eq!(c.doc().tempo_bpm, 90.0);
    assert_eq!(lanes(&c, 1), 2);
    assert_eq!(c.assist().proposal(&id).unwrap().status, Status::Accepted);
    assert!(matches!(
        c.assist_accept(&id, None),
        Err(AssistError::NotOpen(_))
    ));
}

#[test]
fn a_later_item_may_use_a_ref_of_an_item_accepted_before() {
    let mut c = core();
    let id = propose(&mut c, lane_and_tempo());
    c.assist_accept(&id, Some(&["i1".to_owned()])).unwrap();
    assert_eq!(c.doc().song.tracks[1].lanes[1].clips.len(), 0);
    c.assist_accept(&id, Some(&["i2".to_owned()])).unwrap();
    assert_eq!(c.doc().song.tracks[1].lanes[1].clips.len(), 1);
}

#[test]
fn a_partial_preview_shows_only_the_checked_items() {
    let mut c = core();
    let id = propose(&mut c, lane_and_tempo());
    let tempo = c.doc().tempo_bpm;
    let report = c.assist_preview(&id, Some(&["i3".to_owned()])).unwrap();
    assert_eq!(report.items, ["i3"]);
    assert_eq!(c.doc().tempo_bpm, 90.0);
    assert_eq!(lanes(&c, 1), 1);
    // Accepting a different set ends that preview and applies the other.
    c.assist_accept(&id, Some(&["i1".to_owned()])).unwrap();
    assert_eq!(c.doc().tempo_bpm, tempo);
    assert_eq!(lanes(&c, 1), 2);
    assert!(c.assist_previewing().is_none());
    assert!(matches!(
        c.assist_accept(&id, Some(&["i9".to_owned()])),
        Err(AssistError::BadItems(_))
    ));
}

#[test]
fn reject_keeps_the_proposal_and_it_can_be_opened_again() {
    let mut c = core();
    let before = c.doc().clone();
    let id = propose(&mut c, lane_and_tempo());
    c.assist_preview(&id, None).unwrap();
    c.assist_reject(&id).unwrap();
    assert_eq!(c.doc(), &before);
    assert!(c.assist_previewing().is_none());
    assert_eq!(c.assist().proposal(&id).unwrap().status, Status::Rejected);
    assert!(matches!(
        c.assist_accept(&id, None),
        Err(AssistError::NotOpen(_))
    ));
    assert!(matches!(
        c.assist_preview(&id, None),
        Err(AssistError::NotOpen(_))
    ));
    c.assist_reopen(&id).unwrap();
    c.assist_accept(&id, None).unwrap();
    assert_eq!(c.doc().tempo_bpm, 90.0);
    assert!(matches!(c.assist_reject(&id), Err(AssistError::NotOpen(_))));
    assert!(matches!(
        c.assist_reject("p9"),
        Err(AssistError::NoProposal(_))
    ));
}

#[test]
fn a_user_edit_ends_the_preview_and_the_proposal_stays() {
    let mut c = core();
    let id = propose(&mut c, lane_and_tempo());
    c.assist_preview(&id, None).unwrap();
    c.apply_command(Command::Song(SongCommand::SetTrackFlags {
        device: c.doc().song.tracks[0].device.clone(),
        muted: true,
        solo: false,
        armed: false,
    }))
    .unwrap();
    assert!(c.assist_previewing().is_none());
    // The edit applied to the song as it was: none of the proposal is in it.
    assert!(c.doc().song.tracks[0].muted);
    assert_eq!(lanes(&c, 1), 1);
    assert_eq!(c.doc().tempo_bpm, 120.0);
    assert_eq!(c.assist().proposal(&id).unwrap().status, Status::Open);
    // The song changed since: the proposal still applies, and the card says so.
    let report = c.assist_accept(&id, None).unwrap();
    assert_eq!(report.note, Some(super::Note::Rebased));
    assert_eq!(c.doc().tempo_bpm, 90.0);
    assert!(c.doc().song.tracks[0].muted);
}

#[test]
fn undo_and_redo_end_a_preview_and_do_nothing_else() {
    let mut c = core();
    c.apply_command(Command::SetTempo(111.0)).unwrap();
    let id = propose(&mut c, lane_and_tempo());
    c.assist_preview(&id, None).unwrap();
    assert!(!c.undo());
    assert!(c.assist_previewing().is_none());
    assert_eq!(c.doc().tempo_bpm, 111.0, "the undo did not run");
    c.assist_preview(&id, None).unwrap();
    assert!(!c.redo());
    assert!(c.assist_previewing().is_none());
}

#[test]
fn a_song_that_moved_on_is_compiled_again_and_a_clip_that_is_gone_makes_it_stale() {
    let mut c = core();
    let id = propose(
        &mut c,
        json!([{"id": "i1", "title": "Delete", "ops": [{"op": "delete_clip", "clip": "c1"}]}]),
    );
    assert!(c.assist().proposal(&id).unwrap().proposal.destructive);
    // The user removes it first.
    let clip = c.doc().song.tracks[0].lanes[0].clips[0].id;
    c.apply_command(Command::Song(SongCommand::RemoveClip { id: clip }))
        .unwrap();
    let e = c.assist_accept(&id, None).unwrap_err();
    let AssistError::Stale(reason) = &e else {
        panic!("{e:?}")
    };
    assert!(
        reason.contains("c1") && reason.contains("no longer"),
        "{reason}"
    );
    assert!(matches!(
        c.assist().proposal(&id).unwrap().status,
        Status::Stale(_)
    ));
    assert!(e.to_string().contains("no longer applies"));
    // Undo brings the clip back; the proposal applies again.
    assert!(c.undo());
    let again = c.assist_preview(&id, None);
    // The clip came back under the same id, but its alias was retired: it stays stale.
    assert!(matches!(again, Err(AssistError::Stale(_))), "{again:?}");
}

#[test]
fn a_destructive_proposal_is_flagged_on_the_proposal_and_the_item() {
    let mut c = core();
    let id = propose(
        &mut c,
        json!([
            {"id": "i1", "title": "Safe", "ops": [{"op": "set_tempo", "bpm": 90}]},
            {"id": "i2", "title": "Replace the notes", "ops": [
                {"op": "write_notes", "clip": "c1", "mode": "replace", "notes": []}]},
        ]),
    );
    let entry = c.assist().proposal(&id).unwrap();
    assert!(entry.proposal.destructive);
    assert!(!entry.item("i1").unwrap().is_destructive());
    assert!(entry.item("i2").unwrap().is_destructive());
    let report = c.assist_preview(&id, Some(&["i1".to_owned()])).unwrap();
    assert!(!report.destructive);
}

#[test]
fn preview_and_accept_are_disabled_while_recording_and_work_while_playing() {
    let mut c = core();
    let id = propose(&mut c, lane_and_tempo());
    c.handle_action(UiAction::Transport(TransportAction::ToggleRecord));
    assert!(c.is_recording(), "the armed track records");
    let before = c.doc().clone();
    assert_eq!(c.assist_preview(&id, None), Err(AssistError::Recording));
    assert_eq!(c.assist_accept(&id, None), Err(AssistError::Recording));
    assert_eq!(c.doc(), &before);
    // Drafting is still fine: it works on a copy.
    assert!(
        c.assist_propose(draft(
            "r2",
            "x",
            json!([{"id": "i1", "title": "t", "ops": [{"op": "set_tempo", "bpm": 91}]}])
        ))
        .is_ok()
    );
    c.handle_action(UiAction::Transport(TransportAction::ToggleRecord));
    assert!(!c.is_recording());
    // Playing is allowed.
    c.handle_action(UiAction::Transport(TransportAction::Play));
    assert!(c.is_playing());
    assert!(c.assist_preview(&id, None).is_ok());
    assert!(c.assist_accept(&id, None).is_ok());
}

#[test]
fn starting_to_record_ends_a_preview() {
    let mut c = core();
    let id = propose(&mut c, lane_and_tempo());
    c.assist_preview(&id, None).unwrap();
    c.handle_action(UiAction::Transport(TransportAction::ToggleRecord));
    assert!(c.assist_previewing().is_none());
}

#[test]
fn the_project_format_does_not_change() {
    let mut c = core();
    let before = save_project(c.doc());
    let id = propose(&mut c, lane_and_tempo());
    assert_eq!(
        save_project(c.doc()),
        before,
        "a draft leaves the project alone"
    );
    c.assist_preview(&id, None).unwrap();
    c.end_assist_preview();
    c.assist_accept(&id, None).unwrap();
    let text = save_project(c.doc());
    assert!(text.contains("\"format\":\"atomik-project\"") || text.contains("atomik-project"));
    let back = load_project(&text, c.registry()).unwrap();
    assert_eq!(&back, c.doc(), "save and reopen give the same song");
    assert_eq!(save_project(&back), text);
    // Nothing of the assistant is in the file but the name of the lane it made.
    let lower = text.to_lowercase();
    assert!(
        !lower.contains("proposal") && !lower.contains("draft:"),
        "{text}"
    );
    assert!(text.contains("AI: bass"));
}

#[test]
fn a_new_project_forgets_the_proposals() {
    let mut c = core();
    propose(&mut c, lane_and_tempo());
    assert_eq!(c.assist().proposals().len(), 1);
    c.new_document();
    assert!(c.assist().proposals().is_empty());
}

#[test]
fn drafts_wait_in_the_store_until_applied() {
    let mut c = core();
    let id = c.assist_add_draft(vec![atomik_model::assist_ops::NoteSpec {
        start: 0.0,
        len: 1.0,
        key: atomik_model::assist_ops::KeySpec::Midi(40),
        vel: 100,
    }]);
    let p = propose(
        &mut c,
        json!([{"id": "i1", "title": "t", "ops": [
            {"op": "add_clip", "lane": "t2.l1", "start_bar": 1, "bars": 1, "notes": id, "ref": "$C"}]}]),
    );
    assert!(c.doc().song.tracks[1].lanes[0].clips.is_empty());
    c.assist_accept(&p, None).unwrap();
    assert_eq!(c.doc().song.tracks[1].lanes[0].clips.len(), 1);
    assert_eq!(c.assist().draft(&id).unwrap().len(), 1);
}

#[test]
fn a_proposal_made_while_another_is_previewed_is_drafted_against_the_song_before_it() {
    let mut c = core();
    let first = propose(&mut c, lane_and_tempo());
    c.assist_preview(&first, None).unwrap();
    // `t2.l2` exists only in the preview: the second proposal must not see it.
    let e = c
        .assist_propose(draft(
            "r2",
            "x",
            json!([{"id": "i1", "title": "t", "ops": [
                {"op": "add_clip", "lane": "t2.l2", "start_bar": 1, "bars": 1, "notes": []}]}]),
        ))
        .unwrap_err();
    assert!(e.contains("the track has 1 lane"), "{e}");
    assert!(
        c.assist_propose(draft(
            "r2",
            "x",
            json!([{"id": "i1", "title": "t", "ops": [{"op": "set_tempo", "bpm": 100}]}])
        ))
        .is_ok()
    );
    // The preview is still open and still the first proposal's.
    assert_eq!(c.assist_previewing(), Some(first.as_str()));
    assert_eq!(c.doc().tempo_bpm, 90.0);
}

#[test]
fn the_base_song_is_built_once_per_revision_and_reads_as_the_song_before_the_preview() {
    use crate::assist::tools::AssistHost;
    let mut c = core();
    let before_tempo = c.doc().tempo_bpm;
    let first = propose(&mut c, lane_and_tempo());
    c.assist_preview(&first, None).unwrap();
    assert_eq!(c.doc().tempo_bpm, 90.0, "the preview shows");
    let builds = c.assist().base.builds();
    // Reads at one revision share one copy, and they see the song as it was before the preview.
    for _ in 0..3 {
        let base = c.base();
        assert_eq!(base.song.tracks[1].lanes.len(), 1);
        assert_eq!(base.tempo_bpm, before_tempo);
    }
    c.sync_aliases();
    assert!(
        c.assist().base.builds() <= builds + 1,
        "the reads built {} snapshots, not one",
        c.assist().base.builds() - builds
    );
    let held = c.assist().base.builds();
    let _ = c.base();
    assert_eq!(
        c.assist().base.builds(),
        held,
        "a read after that clones nothing"
    );
    // Without a preview the tools borrow the live document: nothing is built.
    c.end_assist_preview();
    let held = c.assist().base.builds();
    let _ = c.base();
    assert_eq!(c.assist().base.builds(), held);
}

// ------------------------------------------------------------------ properties

/// A random op over the fixture: every one of them is valid on its own or refused cleanly.
fn op_strategy() -> impl Strategy<Value = Value> {
    prop_oneof![
        (40u32..200).prop_map(|bpm| json!({"op": "set_tempo", "bpm": bpm})),
        (1u32..=2, -20i32..6, -10i32..=10).prop_map(|(t, db, pan)| json!({
            "op": "set_mix", "track": format!("t{t}"), "fader_db": db, "pan": f64::from(pan) / 10.0})),
        (1u32..=2, 0u32..4).prop_map(|(t, n)| json!({
            "op": "add_note_lane", "track": format!("t{t}"), "name": format!("part {n}")})),
        (1u32..40, 1u32..8).prop_map(|(bar, n)| json!({
            "op": "add_clip", "lane": "t2.l1", "start_bar": bar, "bars": n,
            "notes": [{"start": 0, "len": 1, "key": 40 + n}]})),
        (1u32..=2).prop_map(|_| json!({
            "op": "write_notes", "clip": "c1", "mode": "merge",
            "notes": [{"start": 4, "len": 0.5, "key": 60}]})),
        Just(json!({"op": "write_notes", "clip": "c1", "mode": "replace",
            "notes": [{"start": 0, "len": 1, "key": 62}]})),
        (-12i8..=12).prop_map(|s| json!({
            "op": "note_tool", "clip": "c1", "tool": {"tool": "transpose", "semitones": s}})),
        (1u32..30).prop_map(|bar| json!({"op": "add_marker", "bar": bar, "name": "m"})),
        (1u32..10, 0u32..10).prop_map(|(a, n)| json!({
            "op": "add_section", "name": "s", "from_bar": a, "to_bar": a + n})),
        Just(json!({"op": "create_instrument", "type_id": SYNTH})),
        Just(json!({"op": "add_device", "type_id": "atomik.stereo-delay", "track": "t1"})),
        Just(json!({"op": "write_chords", "mode": "replace", "chords": [
            {"bar": 1, "symbol": "Am"}, {"bar": 2, "symbol": "F"}]})),
        Just(json!({"op": "set_key", "root": "A", "scale": "natural_minor"})),
        Just(json!({"op": "duplicate_clip", "clip": "c1", "start_bar": 9})),
        Just(json!({"op": "add_take", "clip": "c1",
            "notes": [{"start": 0, "len": 1, "key": 50}]})),
        // Routing: a list is a few ops that go together (flattened by `chain`).
        (0u32..3).prop_map(|n| json!([
            {"op": "add_return", "type_id": "atomik.space-reverb", "ref": format!("$R{n}")},
            {"op": "set_mix", "track": "t1", "send": {"to": format!("$R{n}"), "level_db": -12}}])),
        (0u32..3).prop_map(|n| json!([
            {"op": "create_bus", "name": format!("Bus {n}"), "tracks": ["t1"], "ref": format!("$B{n}")},
            {"op": "route_to_bus", "strip": "t2", "bus": format!("$B{n}")}])),
        Just(json!([
            {"op": "add_device", "type_id": "atomik.compressor", "track": "t2", "ref": "$K"},
            {"op": "sidechain", "effect": "$K", "source": "t1"}])),
        // Arrangement: ranges, inserted and deleted bars.
        (1u32..12, 0u32..6, 1u32..30).prop_map(|(a, n, at)| json!({
            "op": "copy_range", "from_bar": a, "to_bar": a + n, "at_bar": at})),
        (1u32..12, 0u32..6, 1u32..30).prop_map(|(a, n, at)| json!({
            "op": "move_range", "from_bar": a, "to_bar": a + n, "at_bar": at})),
        (1u32..20, 1u32..9).prop_map(|(at, n)| json!({"op": "insert_bars", "at_bar": at, "count": n})),
        (1u32..12, 0u32..4).prop_map(|(a, n)| json!({
            "op": "delete_bars", "from_bar": a, "to_bar": a + n})),
        (1u32..4, 1u32..4).prop_map(|(a, n)| json!([
            {"op": "add_section", "name": "x", "from_bar": a, "to_bar": a + n}])),
        Just(json!({"op": "create_bus", "name": "Solo"})),
        Just(json!({"op": "disconnect", "to": {"device": "interface", "port": "out_1"}})),
    ]
}

/// Ops in items that each depend on the one before; a list among the ops is flattened.
fn chain(ops: Vec<Value>, per_item: usize) -> Value {
    let ops: Vec<Value> = ops
        .into_iter()
        .flat_map(|v| match v {
            Value::Array(list) => list,
            one => vec![one],
        })
        .collect();
    let mut out: Vec<Value> = Vec::new();
    for (n, group) in ops.chunks(per_item.max(1)).enumerate() {
        let deps: Vec<String> = if n == 0 {
            Vec::new()
        } else {
            vec![format!("i{n}")]
        };
        out.push(json!({
            "id": format!("i{}", n + 1), "title": format!("part {}", n + 1),
            "depends_on": deps, "ops": group}));
    }
    Value::Array(out)
}

fn drafted(c: &mut AppCore<RecordingSink>, ops: &[Value], per_item: usize) -> Option<String> {
    // A refused list (an op that does not apply after the ones before it) is not a case.
    c.assist_propose(draft("r1", "Random", chain(ops.to_vec(), per_item)))
        .ok()
        .map(|r| r.id)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Accept, with or without a preview, then undo: the document is as it was; redo gives the
    /// accepted song back.
    #[test]
    fn accept_then_undo_restores_the_document(
        ops in proptest::collection::vec(op_strategy(), 1..8),
        per_item in 1usize..4,
        preview_first in any::<bool>(),
    ) {
        let mut c = core();
        let before = c.doc().clone();
        let Some(id) = drafted(&mut c, &ops, per_item) else { return Ok(()); };
        prop_assert_eq!(c.doc(), &before, "a draft changes nothing");
        let depth = c.document().undo_depth();
        if preview_first {
            c.assist_preview(&id, None).unwrap();
        }
        c.assist_accept(&id, None).unwrap();
        let after = c.doc().clone();
        if c.document().undo_depth() == depth {
            // The proposal changed nothing the history records.
            prop_assert_eq!(&after, &before);
        } else {
            prop_assert_eq!(c.document().undo_depth(), depth + 1, "one undo step");
            prop_assert!(c.undo());
            prop_assert_eq!(c.doc(), &before);
            prop_assert!(c.redo());
            prop_assert_eq!(c.doc(), &after);
        }
        // Whatever it made saves and reopens as the same song.
        let text = save_project(&after);
        let back = load_project(&text, c.registry()).unwrap();
        prop_assert_eq!(save_project(&back), text, "reopening and saving again gives the same file");
    }

    /// A preview, then cancel: the document and the redo history are as they were.
    #[test]
    fn cancel_restores_the_document_and_the_redo_history(
        ops in proptest::collection::vec(op_strategy(), 1..8),
        per_item in 1usize..4,
        via_edit in any::<bool>(),
    ) {
        let mut c = core();
        c.apply_command(Command::SetTempo(111.0)).unwrap();
        prop_assert!(c.undo());
        let before = c.doc().clone();
        let Some(id) = drafted(&mut c, &ops, per_item) else { return Ok(()); };
        c.assist_preview(&id, None).unwrap();
        if via_edit {
            // Any edit of the user's ends the preview; it then applies to the song as it was.
            c.end_assist_preview();
        } else {
            c.assist_reject(&id).unwrap();
        }
        prop_assert_eq!(c.doc(), &before);
        prop_assert!(c.document().can_redo());
        prop_assert!(c.redo());
        prop_assert!((c.doc().tempo_bpm - 111.0).abs() < 1e-9);
    }

    /// Partial accept: what is checked and what it depends on goes in, nothing else.
    #[test]
    fn partial_accept_honours_dependencies(
        // For each of 6 items: Some(j) is a clip on the lane item j made, None makes a lane.
        shape in proptest::collection::vec(proptest::option::of(0usize..6), 6),
        picked in proptest::collection::vec(any::<bool>(), 6),
    ) {
        let mut list = Vec::new();
        let mut kinds: Vec<Option<usize>> = Vec::new();
        for (i, dep) in shape.iter().enumerate() {
            // A clip item depends on an earlier lane item (else it makes a lane itself).
            let lane_item = dep
                .map(|j| j % (i.max(1)))
                .filter(|j| *j < i && kinds[*j].is_none());
            let id = format!("i{}", i + 1);
            match lane_item {
                Some(j) => {
                    kinds.push(Some(j));
                    list.push(json!({"id": id, "title": "clip", "depends_on": [format!("i{}", j + 1)], "ops": [
                        {"op": "add_clip", "lane": format!("$L{j}"), "start_bar": i + 1, "bars": 1, "notes": []}]}));
                }
                None => {
                    kinds.push(None);
                    list.push(json!({"id": id, "title": "lane", "ops": [
                        {"op": "add_note_lane", "track": "t2", "name": format!("lane {i}"), "ref": format!("$L{i}")}]}));
                }
            }
        }
        let mut c = core();
        let id = propose(&mut c, Value::Array(list));
        let chosen: Vec<String> = picked
            .iter()
            .enumerate()
            .filter(|(_, p)| **p)
            .map(|(i, _)| format!("i{}", i + 1))
            .collect();
        if chosen.is_empty() {
            return Ok(());
        }
        // What must be in: the checked items and the lane each clip is on.
        let mut want = [false; 6];
        for name in &chosen {
            let i: usize = name[1..].parse::<usize>().unwrap() - 1;
            want[i] = true;
            if let Some(j) = kinds[i] {
                want[j] = true;
            }
        }
        let report = c.assist_accept(&id, Some(&chosen)).unwrap();
        let applied: Vec<String> = (0..6).filter(|i| want[*i]).map(|i| format!("i{}", i + 1)).collect();
        prop_assert_eq!(&report.items, &applied);
        let lanes_made = (0..6).filter(|i| want[*i] && kinds[*i].is_none()).count();
        let clips_made = (0..6).filter(|i| want[*i] && kinds[*i].is_some()).count();
        prop_assert_eq!(lanes(&c, 1), 1 + lanes_made);
        let clips: usize = c.doc().song.tracks[1].lanes.iter().map(|l| l.clips.len()).sum();
        prop_assert_eq!(clips, clips_made);
        // Unchecking an item that others depend on takes them off the list.
        let entry = c.assist().proposal(&id).unwrap();
        prop_assert_eq!(entry.applied.len(), applied.len());
    }
}

fn drum_proposal(extra: Vec<Value>) -> Value {
    let mut ops = vec![
        json!({"op": "create_instrument", "type_id": "atomik.drum-machine", "ref": "$drums"}),
        json!({"op": "add_clip", "lane": "$drums", "start_bar": 1, "bars": 1,
               "notes": [{"start": 0, "len": 1, "key": 36}, {"start": 2, "len": 1, "key": 38}]}),
    ];
    ops.extend(extra);
    json!([{"id": "i1", "title": "Drums", "ops": ops}])
}

fn drum_device(c: &AppCore<RecordingSink>) -> atomik_model::RackDevice {
    c.doc()
        .devices
        .iter()
        .find(|d| d.type_id == "atomik.drum-machine")
        .expect("a drum machine")
        .clone()
}

#[test]
fn a_drum_machine_the_assistant_adds_plays_the_starter_kit_in_one_undo_step() {
    let mut c = core();
    let before = c.doc().clone();
    let depth = c.document().undo_depth();
    let id = propose(&mut c, drum_proposal(Vec::new()));
    c.assist_preview(&id, None).unwrap();
    assert!(
        drum_device(&c).params.contains_key("pad1.module"),
        "the preview shows the kit"
    );
    c.assist_accept(&id, None).unwrap();
    assert_eq!(c.document().undo_depth(), depth + 1);
    let kit = atomik_model::drum_starter::starter_kit_params();
    let dev = drum_device(&c);
    for (param, value) in &kit {
        assert_eq!(dev.params.get(param), Some(value), "{param}");
    }
    let out = atomik_render::project::render_doc(
        c.doc(),
        &default_registry(),
        &atomik_render::project::ProjectOptions::default(),
    )
    .expect("the song renders");
    let energy: f64 = out
        .channels
        .iter()
        .flatten()
        .map(|x| f64::from(*x).powi(2))
        .sum();
    assert!(energy > 0.0, "the assistant's drum machine is not silent");
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
}

#[test]
fn a_proposal_that_sets_the_pads_keeps_its_own_pads() {
    let mut c = core();
    let id = propose(
        &mut c,
        drum_proposal(vec![
            json!({"op": "set_param", "device": "$drums", "param": "pad1.module", "value": 3}),
        ]),
    );
    c.assist_accept(&id, None).unwrap();
    let dev = drum_device(&c);
    assert_eq!(dev.params.get("pad1.module"), Some(&3.0));
    assert!(
        !dev.params.contains_key("pad2.module"),
        "no kit on top of the proposal's own pads"
    );
}
