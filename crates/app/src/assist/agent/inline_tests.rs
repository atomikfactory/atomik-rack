//! Inline requests end to end on a headless app core: a click on the song (a clip, a track, an
//! empty range, some notes) becomes a request with a fixed template, the scripted model answers
//! through the real loop, tools and proposals, and what it proposes lands where the preset says.
//! Every proposal and answer carries the anchor of the click.

use super::tests::{pump, pump_waiting, request};
use super::*;
use crate::app_core::AppCore;
use crate::assist::test_support::{add_clip, add_track, core, note_clip};
use crate::assist::tools::AssistHost;
use crate::assist::{AnchorView, InlineAnchor, InlineAsk, InlinePreset, InlineTarget, TargetKind};
use crate::sink::RecordingSink;
use atomik_ai::testing::{FakeHandle, FakeProvider, Reply};
use atomik_model::{ClipContent, Command, DeviceKey, Note, SongCommand};
use serde_json::{Value, json};

type Core = AppCore<RecordingSink>;

const BAR: i64 = atomik_core::PPQ * 4;

fn anchor() -> InlineAnchor {
    InlineAnchor {
        view: AnchorView::Arrangement,
        x: 240.0,
        y: 96.0,
    }
}

/// A bass track `t1` with a clip `Riff` in bars 1-4 whose notes are a little off the grid, and a
/// lead track `t2` with a clip in bars 1-8 (so t1 bars 5-8 are an empty gap).
fn song() -> Core {
    let mut c = core();
    let bass = add_track(&mut c, "Bass");
    let lead = add_track(&mut c, "Lead");
    let off: Vec<(i64, u8)> = (0..16)
        .map(|i| {
            (
                i * (atomik_core::PPQ / 2) + (i % 3) * 37,
                36 + (i % 5) as u8 * 2,
            )
        })
        .collect();
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: bass,
        lane: 0,
        clip: atomik_model::Clip {
            name: Some("Riff".to_owned()),
            ..note_clip(0, 4 * BAR, &off)
        },
    }))
    .unwrap();
    add_clip(&mut c, &lead, 1, 8, 16, Some("Line"));
    c.sink_mut().take();
    c
}

fn clip_id(c: &Core, track: usize) -> atomik_model::ClipId {
    c.doc().song.tracks[track].lanes[0].clips[0].id
}

fn track_key(c: &Core, track: usize) -> DeviceKey {
    c.doc().song.tracks[track].device.clone()
}

fn notes_of(c: &Core, track: usize) -> Vec<Note> {
    match &c.doc().song.tracks[track].lanes[0].clips[0].content {
        ClipContent::Notes(n) => n.to_vec(),
        _ => panic!("not notes"),
    }
}

/// Starts the inline request of `ask` on `target` and runs it to its end.
fn run_inline(
    c: &mut Core,
    target: &InlineTarget,
    ask: InlineAsk,
    script: FakeProvider,
) -> (AssistAgent, String) {
    run_inline_with(c, target, ask, script, pump)
}

/// [`run_inline`] with the pump that waits on the worker threads of a measurement.
fn run_inline_waiting(
    c: &mut Core,
    target: &InlineTarget,
    ask: InlineAsk,
    script: FakeProvider,
) -> (AssistAgent, String) {
    run_inline_with(c, target, ask, script, pump_waiting)
}

fn run_inline_with(
    c: &mut Core,
    target: &InlineTarget,
    ask: InlineAsk,
    script: FakeProvider,
    pump: fn(&mut AssistAgent, &mut Core),
) -> (AssistAgent, String) {
    let inline = c.assist_inline(target, ask, anchor()).unwrap();
    let mut req = request("", script);
    req.include_selection = false;
    req.inline = Some(inline);
    let mut agent = AssistAgent::inline(None);
    let id = agent.start(c, req).unwrap();
    pump(&mut agent, c);
    (agent, id)
}

/// The user turn the model got first.
fn first_turn(handle: &FakeHandle) -> String {
    format!("{:?}", handle.requests()[0].messages)
}

fn propose(title: &str, items: Value) -> Reply {
    Reply::tool_call(
        "propose",
        json!({"title": title, "summary": "x", "items": items}),
    )
}

#[test]
fn which_presets_follows_the_kind_of_target() {
    use InlinePreset::*;
    let mut c = song();
    let clip = clip_id(&c, 0);
    let bass = track_key(&c, 0);
    let rack_device = c.doc().devices[0].key.clone();
    let p = |c: &mut Core, t: &InlineTarget| c.assist_inline_presets(t);
    assert_eq!(
        p(&mut c, &InlineTarget::Clip(clip)),
        [MakeVariation, Tighten, Darker, Brighter, ExplainThis]
    );
    assert_eq!(
        p(&mut c, &InlineTarget::Track(bass.clone())),
        [Darker, Brighter, ExplainThis]
    );
    assert_eq!(
        p(&mut c, &InlineTarget::Device(rack_device)),
        [Darker, Brighter, ExplainThis]
    );
    assert_eq!(
        p(&mut c, &InlineTarget::Arrangement),
        [Darker, Brighter, ExplainThis]
    );
    let notes = InlineTarget::Notes {
        clip,
        from_beat: 0.0,
        to_beat: 4.0,
    };
    assert_eq!(p(&mut c, &notes), [MakeVariation, Tighten, ExplainThis]);
    // An empty range offers Fill this gap; a range with a clip in it does not.
    let gap = InlineTarget::Range {
        track: bass.clone(),
        from_bar: 5,
        to_bar: 8,
    };
    assert_eq!(p(&mut c, &gap), [FillGap, ExplainThis]);
    let busy = InlineTarget::Range {
        track: bass,
        from_bar: 3,
        to_bar: 6,
    };
    assert_eq!(p(&mut c, &busy), [ExplainThis]);
    // A selection offers what every clip in it takes.
    let both = InlineTarget::Clips(vec![clip, clip_id(&c, 1)]);
    assert_eq!(
        p(&mut c, &both),
        [MakeVariation, Tighten, Darker, Brighter, ExplainThis]
    );
    // A target that is gone offers nothing.
    let gone = InlineTarget::Clip(atomik_model::ClipId(9_999));
    assert!(p(&mut c, &gone).is_empty());
    // Explain is offered for every kind of target; Tighten only for clips of notes or audio.
    for kind in [
        TargetKind::NoteClip,
        TargetKind::AudioClip,
        TargetKind::AutomationClip,
        TargetKind::Track,
        TargetKind::Device,
        TargetKind::Clips,
        TargetKind::Notes,
        TargetKind::EmptyRange,
        TargetKind::BusyRange,
        TargetKind::Arrangement,
    ] {
        let presets = crate::assist::inline::presets_for(kind);
        assert!(presets.contains(&ExplainThis), "{kind:?}");
        let clipish = matches!(
            kind,
            TargetKind::NoteClip | TargetKind::AudioClip | TargetKind::Clips | TargetKind::Notes
        );
        assert_eq!(presets.contains(&Tighten), clipish, "{kind:?}");
        assert_eq!(presets.contains(&FillGap), kind == TargetKind::EmptyRange);
    }
}

#[test]
fn a_preset_that_does_not_fit_the_target_is_refused_before_anything_starts() {
    let mut c = song();
    let bass = track_key(&c, 0);
    let err = c
        .assist_inline(
            &InlineTarget::Track(bass),
            InlineAsk::Preset(InlinePreset::Tighten),
            anchor(),
        )
        .unwrap_err();
    assert!(err.contains("does not fit"), "{err}");
    let err = c
        .assist_inline(
            &InlineTarget::Clip(atomik_model::ClipId(9_999)),
            InlineAsk::Preset(InlinePreset::ExplainThis),
            anchor(),
        )
        .unwrap_err();
    assert!(err.contains("no longer in the song"), "{err}");
    assert!(c.assist_run().is_none(), "no request began");
}

#[test]
fn make_a_variation_lands_as_a_take_that_plays_over_the_same_range_and_undoes_in_one_step() {
    let mut c = song();
    c.sync_aliases();
    let clip = clip_id(&c, 0);
    let alias = c.assist().aliases().clip_alias(clip).unwrap();
    let before = c.doc().clone();
    let original = notes_of(&c, 0);
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "note_tool",
            json!({"clip": alias, "tool": "alter_notes", "args": {"chance": 0.6}, "seed": 4}),
        ))
        .then(propose(
            "A variation of the riff",
            json!([{"title": "A take over the riff",
                    "ops": [{"op": "add_take", "clip": alias, "notes": "draft:g1", "name": "AI: variation"}]}]),
        ))
        .then(Reply::text(
            "A variation as a take: your riff is still under it.",
        ));
    let handle = script.handle();
    let (mut agent, id) = run_inline(
        &mut c,
        &InlineTarget::Clip(clip),
        InlineAsk::Preset(InlinePreset::MakeVariation),
        script,
    );
    assert!(handle.unmet().is_empty());
    // The turn is the fixed template with the target in alias form, then the context lines.
    let turn = first_turn(&handle);
    assert!(
        turn.contains("Make a variation of clip c1 (bars 1-4, track t1)")
            && turn.contains("add_take")
            && turn.contains("INLINE ASK make_variation")
            && turn.contains("INLINE TARGET clip c1"),
        "{turn}"
    );
    assert!(handle.requests()[0].system.contains("Inline requests:"));
    assert_eq!(c.doc(), &before, "nothing applies before the user accepts");
    let entry = c.assist().proposal("p1").unwrap();
    let mark = entry.inline.as_ref().expect("the card carries the click");
    assert_eq!(
        (mark.request.as_str(), mark.anchor),
        (id.as_str(), anchor())
    );
    assert_eq!(c.assist_proposal_anchor("p1"), Some(anchor()));
    let depth = c.document().undo_depth();
    let report = c.assist_accept("p1", None).unwrap();
    assert!(!report.destructive, "the original is not replaced");
    let groups: Vec<_> = c.doc().song.take_groups().collect();
    assert_eq!(groups.len(), 1);
    let group = groups[0].2;
    assert_eq!(group.takes.len(), 2);
    let take_notes = |i: usize| match &group.takes[i].content {
        ClipContent::Notes(n) => n.to_vec(),
        _ => panic!(),
    };
    assert_eq!(take_notes(0), original, "the original stays in the group");
    assert_ne!(take_notes(1), original);
    assert_eq!(
        (group.takes[1].start, group.takes[1].length),
        (group.takes[0].start, group.takes[0].length),
        "the same range"
    );
    assert_eq!(
        group.take_at(group.takes[0].start),
        Some(1),
        "the variation plays"
    );
    assert_eq!(c.document().undo_depth(), depth + 1);
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn fill_this_gap_adds_a_part_inside_the_empty_range_and_touches_nothing_else() {
    let mut c = song();
    let before = c.doc().clone();
    let bass = track_key(&c, 0);
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "gen_drums",
            json!({"style": "four_on_the_floor", "bars": 4, "seed": 6}),
        ))
        .then(propose(
            "Fill bars 5-8",
            json!([
                {"title": "New lane", "ops": [{"op": "add_note_lane", "track": "t1", "name": "gap fill", "ref": "$L"}]},
                {"title": "Four bars", "depends_on": ["i1"],
                 "ops": [{"op": "add_clip", "lane": "$L", "start_bar": 5, "bars": 4, "notes": "draft:g1", "name": "Gap fill"}]}
            ]),
        ))
        .then(Reply::text("A part for bars 5-8."));
    let handle = script.handle();
    let (mut agent, _) = run_inline(
        &mut c,
        &InlineTarget::Range {
            track: bass,
            from_bar: 5,
            to_bar: 8,
        },
        InlineAsk::Preset(InlinePreset::FillGap),
        script,
    );
    assert!(handle.unmet().is_empty());
    let turn = first_turn(&handle);
    assert!(
        turn.contains("Fill bars 5-8 of track t1 (empty)")
            && turn.contains("INLINE ASK fill_gap")
            && turn.contains("generators"),
        "{turn}"
    );
    assert_eq!(c.doc(), &before);
    c.assist_accept("p1", None).unwrap();
    // Only a new lane, and every clip on it lies inside bars 5-8.
    let track = &c.doc().song.tracks[0];
    assert_eq!(track.lanes.len(), 2);
    assert_eq!(
        track.lanes[0], before.song.tracks[0].lanes[0],
        "the user's lane is untouched"
    );
    assert_eq!(c.doc().song.tracks[1], before.song.tracks[1]);
    assert!(!track.lanes[1].clips.is_empty());
    for clip in &track.lanes[1].clips {
        assert!(
            clip.start >= 4 * BAR && clip.end() <= 8 * BAR,
            "{} {}",
            clip.start,
            clip.end()
        );
    }
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn tighten_changes_timing_only() {
    let mut c = song();
    c.sync_aliases();
    let clip = clip_id(&c, 0);
    let alias = c.assist().aliases().clip_alias(clip).unwrap();
    let before = c.doc().clone();
    let original = notes_of(&c, 0);
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "note_tool",
            json!({"clip": alias, "tool": "quantize", "args": {"grid_beats": 0.5, "strength": 1.0}, "seed": 1}),
        ))
        .then(propose(
            "Tighten the riff",
            json!([{"title": "Quantize to eighths",
                    "ops": [{"op": "write_notes", "clip": alias, "notes": "draft:g1", "mode": "replace"}]}]),
        ))
        .then(Reply::text(
            "Snapped to the eighth grid; the notes are the same.",
        ));
    let handle = script.handle();
    let (mut agent, _) = run_inline(
        &mut c,
        &InlineTarget::Clip(clip),
        InlineAsk::Preset(InlinePreset::Tighten),
        script,
    );
    let last = format!("{:?}", handle.requests().last().unwrap().messages);
    assert!(handle.unmet().is_empty(), "{last}");
    let turn = first_turn(&handle);
    assert!(
        turn.contains("Tighten the timing of clip c1")
            && turn.contains("Do not change which notes play")
    );
    assert_eq!(c.doc(), &before);
    c.assist_accept("p1", None).unwrap();
    let after = notes_of(&c, 0);
    assert_eq!(after.len(), original.len());
    let keys = |n: &[Note]| {
        let mut k: Vec<(u8, u32)> = n
            .iter()
            .map(|n| (n.key, (n.velocity * 127.0).round() as u32))
            .collect();
        k.sort_unstable();
        k
    };
    assert_eq!(keys(&after), keys(&original), "same pitches and velocities");
    assert_ne!(after, original, "the timing moved");
    assert!(
        after.iter().all(|n| n.tick % (atomik_core::PPQ / 2) == 0),
        "on the grid now"
    );
    assert!(c.undo());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

fn tone_script(gain_db: f64, answer: &str) -> FakeProvider {
    FakeProvider::new()
        .then(propose(
            "A tone move on the bass",
            json!([{"title": "An EQ band", "ops": [
                {"op": "add_device", "type_id": "atomik.eq", "track": "t1", "name": "Tone", "ref": "$E"},
                {"op": "set_param", "device": "$E", "param": "band3.on", "value": 1},
                {"op": "set_param", "device": "$E", "param": "band3.freq", "value": 5000},
                {"op": "set_param", "device": "$E", "param": "band3.gain", "value": gain_db},
                {"op": "set_param", "device": "$E", "param": "band3.q", "value": 0.7}]}]),
        ))
        .then(Reply::tool_call(
            "measure_proposal",
            json!({"id": "p1", "range": {"from_bar": 1, "to_bar": 4}}),
        ))
        .then(Reply::text(answer))
}

#[test]
fn darker_and_brighter_propose_device_params_and_are_measured() {
    for (preset, gain, word) in [
        (InlinePreset::Darker, -6.0, "darker"),
        (InlinePreset::Brighter, 6.0, "brighter"),
    ] {
        let mut c = song();
        let before = c.doc().clone();
        let bass = track_key(&c, 0);
        let script = tone_script(gain, &format!("A {word} bass: measured."));
        let handle = script.handle();
        let (mut agent, _) = run_inline_waiting(
            &mut c,
            &InlineTarget::Track(bass),
            InlineAsk::Preset(preset),
            script,
        );
        assert!(handle.unmet().is_empty());
        let turn = first_turn(&handle);
        assert!(
            turn.contains(&format!("Make track t1 sound {word}"))
                && turn.contains(&format!("INLINE ASK {}", preset.id()))
                && turn.contains("measure_proposal"),
            "{turn}"
        );
        // The model got numbers back, and the card carries them.
        let result = format!("{:?}", handle.requests()[2].messages);
        assert!(result.contains("MEASURED p1 bars 1-4"), "{result}");
        let entry = c.assist().proposal("p1").unwrap();
        assert!(entry.measured.is_some(), "the proposal was measured");
        assert!(entry.inline.is_some());
        assert_eq!(c.doc(), &before);
        // Accepting adds the EQ with its band: one undo step.
        let depth = c.document().undo_depth();
        c.assist_accept("p1", None).unwrap();
        assert_eq!(c.document().undo_depth(), depth + 1);
        assert_eq!(c.doc().devices.len(), before.devices.len() + 1);
        assert!(c.undo());
        assert_eq!(c.doc(), &before);
        agent.shutdown(&mut c);
    }
}

#[test]
fn explain_this_answers_with_a_citation_and_proposes_nothing() {
    let mut c = song();
    let before = c.doc().clone();
    let clip = clip_id(&c, 0);
    let script = FakeProvider::new()
        .then(Reply::tool_call(
            "manual_search",
            json!({"query": "help mode", "lang": "en"}),
        ))
        .then(Reply::tool_call(
            "manual_section",
            json!({"anchor": "help-mode"}),
        ))
        .then(Reply::text(
            "A clip holds notes that a track plays. [Manual: Help Mode]",
        ));
    let handle = script.handle();
    let (mut agent, id) = run_inline(
        &mut c,
        &InlineTarget::Clip(clip),
        InlineAsk::Preset(InlinePreset::ExplainThis),
        script,
    );
    assert!(handle.unmet().is_empty());
    let seen = handle.requests();
    // The model is offered the reading and explaining tools only.
    let names: Vec<&str> = seen[0].tools.iter().map(|t| t.name.as_str()).collect();
    assert!(
        names.contains(&"manual_search") && !names.contains(&"propose"),
        "{names:?}"
    );
    assert!(
        names
            .iter()
            .all(|n| crate::assist::tools::ToolRegistry::new()
                .get(n)
                .is_some_and(|t| t.explains)),
        "{names:?}"
    );
    assert!(first_turn(&handle).contains("INLINE ASK explain_this"));
    assert!(c.assist().proposals().is_empty());
    assert_eq!(c.doc(), &before);
    let answer = agent
        .chat()
        .entries
        .iter()
        .find_map(|e| match e {
            Entry::Assistant(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap();
    assert!(answer.contains("[Manual: Help Mode]"));
    // The answer finds its anchor by the request.
    let mark = c.assist_inline_context(&id).unwrap();
    assert_eq!(mark.anchor, anchor());
    assert_eq!(mark.ask, InlineAsk::Preset(InlinePreset::ExplainThis));
    assert_eq!(mark.target.aliases, ["c1"]);
    agent.shutdown(&mut c);
}

#[test]
fn an_explaining_request_refuses_a_proposal_even_from_an_obedient_model() {
    let mut c = song();
    let before = c.doc().clone();
    let script = FakeProvider::new()
        .then(propose(
            "Sneaky",
            json!([{"title": "Tempo", "ops": [{"op": "set_tempo", "bpm": 200.0}]}]),
        ))
        .then(Reply::text("I only explain."));
    let handle = script.handle();
    let (mut agent, _) = run_inline(
        &mut c,
        &InlineTarget::Arrangement,
        InlineAsk::Preset(InlinePreset::ExplainThis),
        script,
    );
    let result = format!("{:?}", handle.requests()[1].messages);
    assert!(result.contains("only explains"), "{result}");
    assert!(c.assist().proposals().is_empty());
    assert_eq!(c.doc(), &before);
    agent.shutdown(&mut c);
}

#[test]
fn a_custom_line_goes_as_typed_with_the_same_target_context() {
    let mut c = song();
    let clip = clip_id(&c, 1);
    let script = FakeProvider::new().then(Reply::text("Noted."));
    let handle = script.handle();
    let (mut agent, id) = run_inline(
        &mut c,
        &InlineTarget::Clip(clip),
        InlineAsk::Custom("  make this one swing a bit  ".into()),
        script,
    );
    let turn = first_turn(&handle);
    assert!(turn.contains("make this one swing a bit"), "{turn}");
    assert!(
        turn.contains("INLINE ASK custom")
            && turn.contains("INLINE TARGET clip c2 (bars 1-8, track t2)"),
        "{turn}"
    );
    assert_eq!(
        agent.chat().entries[0],
        Entry::User("make this one swing a bit".into())
    );
    let mark = c.assist_inline_context(&id).unwrap();
    assert_eq!(
        mark.ask,
        InlineAsk::Custom("  make this one swing a bit  ".into())
    );
    // An empty line is refused at once.
    assert!(
        c.assist_inline(
            &InlineTarget::Arrangement,
            InlineAsk::Custom("   ".into()),
            anchor()
        )
        .is_err()
    );
    agent.shutdown(&mut c);
}

#[test]
fn the_limits_and_the_one_at_a_time_gate_apply_to_an_inline_request() {
    let mut c = song();
    let clip = clip_id(&c, 0);
    let mut limits = c.assist_limits().clone();
    limits.tool_calls = 2;
    c.set_assist_limits(limits);
    let mut script = FakeProvider::new();
    for _ in 0..10 {
        script = script.then(Reply::tool_call("song_summary", json!({})));
    }
    let inline = c
        .assist_inline(
            &InlineTarget::Clip(clip),
            InlineAsk::Preset(InlinePreset::ExplainThis),
            anchor(),
        )
        .unwrap();
    let mut req = request("", script);
    req.inline = Some(inline.clone());
    let mut agent = AssistAgent::inline(None);
    agent.start(&mut c, req).unwrap();
    // A second request while one runs is refused, like a message of the pane.
    let mut second = request("", FakeProvider::new().then(Reply::text("x")));
    second.inline = Some(inline);
    assert_eq!(
        agent.start(&mut c, second).unwrap_err(),
        "A request is already running"
    );
    pump(&mut agent, &mut c);
    assert!(matches!(
        agent.chat().entries.last(),
        Some(Entry::End(EndKind::Limit(_)))
    ));
    agent.shutdown(&mut c);
}

#[test]
fn every_preset_is_told_to_the_model_in_the_one_fixed_system_prompt() {
    let p = prompt::system_prompt();
    for word in [
        "Inline requests:",
        "INLINE ASK make_variation",
        "TAKE",
        "INLINE ASK fill_gap",
        "INLINE ASK tighten",
        "INLINE ASK darker or brighter",
        "measure_proposal",
        "INLINE ASK explain_this",
        "INLINE ASK custom",
    ] {
        assert!(p.contains(word), "{word}");
    }
    assert_eq!(p, prompt::system_prompt());
}
