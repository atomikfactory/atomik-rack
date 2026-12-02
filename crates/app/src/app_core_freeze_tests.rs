//! Freeze and bounce in place in the app core: the render runs on a worker, the result freezes the
//! track (the engine restarts without its devices and with a player), unfreeze and undo bring it
//! back, a render of a track that changed is thrown away, and the queue, the cancel and the menu
//! state. The fixtures are procedural projects in a scratch bundle.

use super::*;
use crate::sink::{RecordingSink, SinkCall, assert_new_devices_routed};
use atomik_core::PPQ;
use atomik_model::{
    Clip, ClipContent, ConsoleCommand, CreateOptions, CreateSource, InsertEffect, Note,
    WorkflowCommand, new_project_doc,
};

const BAR: i64 = 4 * PPQ;

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_owned())
}

fn notes(start: i64, length: i64) -> Clip {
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
            vec![Note::new(0, PPQ, 64, 0.8), Note::new(PPQ, PPQ, 67, 0.8)].into(),
        ),
    }
}

/// The starter project with a synth `lead` (a clip of two bars), `fx` insert effects on its
/// channel (a reverb, a delay), and a synth `bass`.
fn core_with(fx: usize) -> AppCore<RecordingSink> {
    let mut c = AppCore::with_doc(RecordingSink::new(), new_project_doc(), None);
    for k in ["lead", "bass"] {
        c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
            index: usize::MAX,
            source: CreateSource::Type("atomik.poly-synth".into()),
            key: Some(key(k)),
            options: CreateOptions::default(),
        }))
        .unwrap();
        c.apply_command(Command::Rename {
            key: key(k),
            name: k[..1].to_uppercase() + &k[1..],
        })
        .unwrap();
        c.apply_command(Command::Song(SongCommand::SetTrackFlags {
            device: key(k),
            muted: false,
            solo: false,
            armed: false,
        }))
        .unwrap();
    }
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: key("lead"),
        lane: 0,
        clip: notes(0, 2 * BAR),
    }))
    .unwrap();
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: key("bass"),
        lane: 0,
        clip: notes(BAR, BAR),
    }))
    .unwrap();
    let channel = c.doc().console.channels[0].channel.clone();
    for (slot, t) in ["atomik.reverb", "atomik.stereo-delay"]
        .into_iter()
        .take(fx)
        .enumerate()
    {
        c.apply_command(Command::Console(ConsoleCommand::SetInsert {
            channel: channel.clone(),
            slot,
            effect: Some(InsertEffect::New { type_id: t.into() }),
        }))
        .unwrap();
    }
    c.sink_mut().take();
    c
}

fn select_track(c: &mut AppCore<RecordingSink>, k: &str) {
    c.arrangement_mut().set_selected_track(Some(key(k)));
}

fn frozen(c: &AppCore<RecordingSink>, k: &str) -> Option<atomik_model::Frozen> {
    c.doc().song.track(&key(k)).and_then(|t| t.frozen.clone())
}

fn freeze(c: &mut AppCore<RecordingSink>, k: &str, through: FreezeThrough) {
    select_track(c, k);
    c.freeze_tracks(through);
    c.wait_background();
}

fn inserted(calls: &[SinkCall]) -> Vec<&'static str> {
    calls
        .iter()
        .filter_map(|c| match c {
            SinkCall::Insert { type_id, .. } => Some(*type_id),
            _ => None,
        })
        .collect()
}

#[test]
fn a_freeze_renders_on_a_worker_then_freezes_the_track_live() {
    let mut c = core_with(1);
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    assert!(c.freeze_busy() && c.is_busy());
    assert!(
        c.freeze_progress()
            .is_some_and(|t| t.starts_with("Freezing Lead")),
        "{:?}",
        c.freeze_progress()
    );
    assert!(
        !c.freeze_menu().can_freeze,
        "no second render while one runs"
    );
    assert!(
        frozen(&c, "lead").is_none(),
        "nothing changes before it is done"
    );
    c.wait_background();
    assert!(!c.freeze_busy() && c.freeze_progress().is_none());
    assert!(
        c.last_rejection()
            .is_some_and(|m| m.starts_with("Froze Lead")),
        "{:?}",
        c.last_rejection()
    );
    let f = frozen(&c, "lead").expect("frozen");
    assert_eq!(f.start, 0);
    assert_eq!(f.effects.len(), 1, "the whole chain: the reverb");
    assert!(
        f.length >= 2 * BAR,
        "the clips, and a tail past them: {}",
        f.length
    );
    // The render is in the pool, in the project's bundle, and its peaks are loaded.
    let meta = c.doc().assets.get(&f.audio.asset).expect("registered");
    assert_eq!(meta.channels, 2);
    assert!(c.bundle_root().unwrap().join("Audio").is_dir());
    assert!(c.peaks().contains_key(&f.audio.asset));
    assert!(c.song_assets().contains_key(&f.audio.asset));
    // The engine was not rebuilt: the player is inserted, the instrument and the reverb leave
    // (the routing without them first), the bass and the strips stay.
    let calls = c.sink_mut().take();
    assert!(
        !calls.iter().any(|c| matches!(c, SinkCall::Reset { .. })),
        "{calls:?}"
    );
    assert_eq!(inserted(&calls), ["atomik.audio-track"], "the player only");
    let removed: Vec<_> = calls
        .iter()
        .filter_map(|c| match c {
            SinkCall::Remove(id) => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(removed.len(), 2, "the instrument and the reverb: {calls:?}");
    let last_routing = calls
        .iter()
        .rposition(|c| matches!(c, SinkCall::Routing(_)))
        .expect("a routing");
    let first_remove = calls
        .iter()
        .position(|c| matches!(c, SinkCall::Remove(_)))
        .unwrap();
    let last_insert = calls
        .iter()
        .rposition(|c| matches!(c, SinkCall::Insert { .. }))
        .unwrap();
    assert!(
        last_insert < last_routing && last_routing < first_remove,
        "player, routing, removal: {calls:?}"
    );
    let SinkCall::Routing(order) = &calls[last_routing] else {
        unreachable!()
    };
    assert!(
        removed.iter().all(|id| !order.contains(id)),
        "the routing no longer names what leaves: {order:?}"
    );
    // The song the engine plays: the render on the player, no notes for the frozen synth.
    let song = calls.iter().rev().find_map(|call| match call {
        SinkCall::Song(input) => Some(input),
        _ => None,
    });
    let song = song.expect("the song was submitted again");
    assert_eq!(song.audio.len(), 1, "the render plays");
    assert_eq!(song.tracks.len(), 1, "only the bass has notes left");
}

#[test]
fn a_frozen_project_bounces_like_the_unfrozen_one() {
    let mut c = core_with(0);
    let plain = atomik_render::project::render_doc(
        c.doc(),
        c.registry(),
        &atomik_render::project::ProjectOptions::default(),
    )
    .unwrap();
    freeze(&mut c, "lead", FreezeThrough::Track);
    assert!(frozen(&c, "lead").is_some(), "{:?}", c.last_rejection());
    let after = atomik_render::project::render_doc_in(
        c.doc(),
        c.registry(),
        &atomik_render::project::ProjectOptions::default(),
        c.bundle_root(),
    )
    .unwrap();
    assert!(plain.channels[0].iter().any(|x| x.abs() > 0.01));
    assert_eq!(
        plain.channels, after.channels,
        "bit for bit, no tail to lose"
    );
}

#[test]
fn unfreeze_restores_the_track_exactly_and_undo_and_redo_move_between_the_states() {
    let mut c = core_with(1);
    let before = c.doc().song.clone();
    freeze(&mut c, "lead", FreezeThrough::Track);
    let frozen_state = c.doc().clone();
    assert!(frozen(&c, "lead").is_some());
    assert!(c.freeze_menu().can_unfreeze);

    c.sink_mut().take();
    c.unfreeze_tracks(false);
    assert!(frozen(&c, "lead").is_none());
    assert_eq!(c.doc().song, before, "exactly the song it was");
    let calls = c.sink_mut().take();
    assert!(!calls.iter().any(|c| matches!(c, SinkCall::Reset { .. })));
    assert!(
        inserted(&calls).contains(&"atomik.reverb"),
        "the effect is back"
    );
    assert_eq!(
        calls
            .iter()
            .filter(|c| matches!(c, SinkCall::Remove(_)))
            .count(),
        1,
        "the player leaves: {calls:?}"
    );

    c.undo();
    assert_eq!(c.doc(), &frozen_state, "undo of the unfreeze freezes again");
    c.undo();
    assert_eq!(c.doc().song, before, "undo of the freeze");
    c.redo();
    assert!(frozen(&c, "lead").is_some());

    // Nothing selected that is frozen: a message.
    select_track(&mut c, "bass");
    c.unfreeze_tracks(false);
    assert!(c.last_rejection().unwrap().contains("frozen track"));
}

#[test]
fn unfreeze_and_keep_the_audio_leaves_the_render_on_a_new_track() {
    let mut c = core_with(0);
    freeze(&mut c, "lead", FreezeThrough::Track);
    let asset = frozen(&c, "lead").unwrap().audio.asset;
    let tracks = c.doc().song.tracks.len();
    c.unfreeze_tracks(true);
    assert!(frozen(&c, "lead").is_none());
    assert_eq!(c.doc().song.tracks.len(), tracks + 1);
    let kept = &c.doc().song.tracks[1];
    assert!(kept.is_audio(), "right after the unfrozen track");
    assert!(matches!(&kept.lanes[0].clips[0].content, ClipContent::Audio(a) if a.asset == asset));
    c.undo();
    assert_eq!(c.doc().song.tracks.len(), tracks);
    assert!(frozen(&c, "lead").is_some(), "one step undoes both");
}

#[test]
fn freezing_up_to_the_selected_device_leaves_the_later_effects_live() {
    let mut c = core_with(2);
    let fx = track_chain_of(&c, "lead");
    // The rack's selection says where to stop.
    c.view_mut().set_selected(Some(fx[0].clone()));
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::SelectedDevice);
    c.wait_background();
    let f = frozen(&c, "lead").expect("frozen through the reverb");
    assert_eq!(f.effects, vec![fx[0].clone()]);
    // Live: the player comes, the instrument and the reverb leave, the delay is not touched.
    let calls = c.sink_mut().take();
    assert_eq!(inserted(&calls), ["atomik.audio-track"], "{calls:?}");
    assert_eq!(
        calls
            .iter()
            .filter(|c| matches!(c, SinkCall::Remove(_)))
            .count(),
        2,
        "the instrument and the reverb leave, the delay stays: {calls:?}"
    );
    assert!(!calls.iter().any(|c| matches!(c, SinkCall::Reset { .. })));

    // The instrument itself: nothing but it is frozen.
    let mut c = core_with(2);
    c.view_mut().set_selected(Some(key("lead")));
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::SelectedDevice);
    c.wait_background();
    assert!(frozen(&c, "lead").unwrap().effects.is_empty());

    // A device that is not on the track's chain, and no selection, say so.
    let mut c = core_with(1);
    select_track(&mut c, "lead");
    c.view_mut().set_selected(Some(key("bass")));
    c.freeze_tracks(FreezeThrough::SelectedDevice);
    assert!(c.last_rejection().unwrap().contains("not an insert effect"));
    c.view_mut().set_selected(None);
    c.freeze_tracks(FreezeThrough::SelectedDevice);
    assert!(
        c.last_rejection()
            .unwrap()
            .contains("Select the instrument")
    );
    assert!(!c.freeze_busy());
}

fn track_chain_of(c: &AppCore<RecordingSink>, k: &str) -> Vec<DeviceKey> {
    atomik_model::track_chain(c.doc(), c.registry(), &key(k))
        .unwrap()
        .effects
}

#[test]
fn a_render_of_a_track_that_changed_meanwhile_is_thrown_away() {
    let mut c = core_with(1);
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    assert!(c.freeze_busy());
    // An edit of the track before the render is applied.
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: key("lead"),
        lane: 0,
        clip: notes(3 * BAR, BAR),
    }))
    .unwrap();
    c.wait_background();
    assert!(frozen(&c, "lead").is_none());
    assert!(
        c.last_rejection()
            .unwrap()
            .contains("changed while it was rendered"),
        "{:?}",
        c.last_rejection()
    );
    // An edit of another track does not matter.
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    c.apply_command(Command::Song(SongCommand::SetTrackFlags {
        device: key("bass"),
        muted: true,
        solo: false,
        armed: false,
    }))
    .unwrap();
    c.wait_background();
    assert!(frozen(&c, "lead").is_some());
}

#[test]
fn a_render_can_be_cancelled_and_the_queue_runs_in_order() {
    let mut c = core_with(0);
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    c.cancel_freeze();
    c.wait_background();
    assert!(frozen(&c, "lead").is_none());
    assert!(c.last_rejection().unwrap().contains("cancelled"));
    assert!(!c.freeze_busy());
    c.cancel_freeze();
    assert!(
        c.last_rejection()
            .unwrap()
            .contains("Nothing is being frozen")
    );

    // Two tracks: one render after the other, each one undo step.
    c.arrangement_mut().set_selected_clips(&[]);
    c.arrangement_mut().set_selected_track(Some(key("lead")));
    c.arrangement_mut().toggle_selected_track(&key("bass"));
    c.freeze_tracks(FreezeThrough::Track);
    assert!(c.freeze_progress().unwrap().contains("(+1 waiting)"));
    c.wait_background();
    assert!(frozen(&c, "lead").is_some() && frozen(&c, "bass").is_some());
    c.undo();
    assert!(frozen(&c, "lead").is_some() && frozen(&c, "bass").is_none());
}

#[test]
fn what_cannot_be_frozen_is_said_and_changes_nothing() {
    let mut c = core_with(0);
    c.freeze_tracks(FreezeThrough::Track);
    assert!(c.last_rejection().unwrap().contains("Select a track"));
    // A track without clips.
    let empty = {
        let mut c = AppCore::with_doc(RecordingSink::new(), new_project_doc(), None);
        c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
            index: usize::MAX,
            source: CreateSource::Type("atomik.poly-synth".into()),
            key: Some(key("lead")),
            options: CreateOptions::default(),
        }))
        .unwrap();
        c
    };
    let mut empty = empty;
    select_track(&mut empty, "lead");
    empty.freeze_tracks(FreezeThrough::Track);
    assert!(empty.last_rejection().unwrap().contains("no clips"));
    assert!(!empty.freeze_busy());
    // Already frozen.
    freeze(&mut c, "lead", FreezeThrough::Track);
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    assert!(c.last_rejection().unwrap().contains("frozen already"));
}

#[test]
fn a_frozen_track_refuses_edits_with_a_message_that_says_to_unfreeze() {
    let mut c = core_with(0);
    freeze(&mut c, "lead", FreezeThrough::Track);
    let before = c.doc().clone();
    let e = c
        .apply_command(Command::SetParam {
            key: key("lead"),
            param: "filter.cutoff".into(),
            value: 500.0,
            merge: None,
        })
        .unwrap_err();
    assert!(e.to_string().contains("unfreeze"), "{e}");
    assert!(c.last_rejection().unwrap().contains("frozen"));
    assert_eq!(c.doc(), &before);
}

#[test]
fn the_tail_option_decides_how_much_of_the_decay_is_kept() {
    // A clip that ends with the notes, so the reverb has a tail to keep.
    let short_clip = |c: &mut AppCore<RecordingSink>| {
        let id = c.doc().song.track(&key("lead")).unwrap().lanes[0].clips[0].id;
        c.apply_command(Command::Song(SongCommand::SetClipGeometry {
            id,
            start: 0,
            length: 2 * PPQ,
            offset: 0,
            loop_length: None,
            muted: false,
            merge: None,
        }))
        .unwrap();
    };
    let mut with_tail = core_with(1);
    short_clip(&mut with_tail);
    assert!(with_tail.freeze_tail() && with_tail.freeze_menu().tail);
    freeze(&mut with_tail, "lead", FreezeThrough::Track);
    let long = frozen(&with_tail, "lead").unwrap();

    let mut without = core_with(1);
    short_clip(&mut without);
    without.toggle_freeze_tail();
    assert!(!without.freeze_tail() && !without.freeze_menu().tail);
    freeze(&mut without, "lead", FreezeThrough::Track);
    let short = frozen(&without, "lead").unwrap();
    assert_eq!(short.length, 2 * PPQ, "exactly the clip");
    assert!(
        long.length > short.length + PPQ,
        "{} > {}",
        long.length,
        short.length
    );
    assert!(
        with_tail.last_rejection().unwrap().contains("s of tail"),
        "{:?}",
        with_tail.last_rejection()
    );
}

#[test]
fn bounce_in_place_adds_a_new_track_and_leaves_the_originals() {
    let mut c = core_with(1);
    let lead_clip = c.doc().song.track(&key("lead")).unwrap().lanes[0].clips[0].id;
    let tracks = c.doc().song.tracks.len();
    c.arrangement_mut().set_selected_clips(&[lead_clip]);
    assert!(c.freeze_menu().can_bounce);
    c.bounce_in_place(false);
    assert!(
        c.freeze_progress()
            .is_some_and(|t| t.starts_with("Bouncing Lead")),
        "{:?}",
        c.freeze_progress()
    );
    c.wait_background();
    assert_eq!(c.doc().song.tracks.len(), tracks + 1);
    let new = &c.doc().song.tracks[1];
    assert!(new.is_audio() && new.frozen.is_none(), "right after Lead");
    assert_eq!(c.doc().device(&new.device).unwrap().name, "Lead (bounce)");
    let clip = &new.lanes[0].clips[0];
    assert_eq!(clip.start, 0);
    assert!(
        c.doc()
            .song
            .clip(lead_clip)
            .is_some_and(|(_, _, c)| !c.muted),
        "originals stay"
    );
    assert!(frozen(&c, "lead").is_none(), "nothing is frozen");
    assert_eq!(
        c.arrangement().selected_clips(),
        vec![clip.id],
        "the new clip is selected"
    );
    c.undo();
    assert_eq!(c.doc().song.tracks.len(), tracks, "one undo step");
}

#[test]
fn bounce_in_place_takes_a_clip_of_a_muted_second_note_lane() {
    let mut c = core_with(0);
    c.apply_command(Command::Song(SongCommand::AddNoteLane {
        device: key("lead"),
        name: None,
    }))
    .unwrap();
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: key("lead"),
        lane: 1,
        clip: notes(0, BAR),
    }))
    .unwrap();
    c.apply_command(Command::Song(SongCommand::SetLaneMuted {
        device: key("lead"),
        lane: 1,
        muted: true,
    }))
    .unwrap();
    let held = c.doc().song.track(&key("lead")).unwrap().lanes[1].clips[0].id;
    let tracks = c.doc().song.tracks.len();
    c.arrangement_mut().set_selected_clips(&[held]);
    assert!(c.freeze_menu().can_bounce);
    c.bounce_in_place(false);
    c.wait_background();
    assert_eq!(c.doc().song.tracks.len(), tracks + 1);
    let new = &c.doc().song.tracks[1];
    assert!(new.is_audio() && new.lanes[0].clips.len() == 1);
    assert!(
        c.doc().song.track(&key("lead")).unwrap().lanes[1].muted,
        "the lane stays muted"
    );
}

#[test]
fn bounce_in_place_and_mute_originals_mutes_them_in_the_same_step() {
    let mut c = core_with(0);
    let lead_clip = c.doc().song.track(&key("lead")).unwrap().lanes[0].clips[0].id;
    c.arrangement_mut().set_selected_clips(&[lead_clip]);
    c.bounce_in_place(true);
    c.wait_background();
    assert!(c.doc().song.clip(lead_clip).unwrap().2.muted);
    c.undo();
    assert!(!c.doc().song.clip(lead_clip).unwrap().2.muted);
}

#[test]
fn bounce_in_place_takes_the_clips_of_each_track_into_one_clip_per_track() {
    let mut c = core_with(0);
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: key("lead"),
        lane: 0,
        clip: notes(3 * BAR, BAR),
    }))
    .unwrap();
    let lead: Vec<ClipId> = c.doc().song.track(&key("lead")).unwrap().lanes[0]
        .clips
        .iter()
        .map(|c| c.id)
        .collect();
    let bass = c.doc().song.track(&key("bass")).unwrap().lanes[0].clips[0].id;
    let mut all = lead.clone();
    all.push(bass);
    let tracks = c.doc().song.tracks.len();
    c.arrangement_mut().set_selected_clips(&all);
    c.bounce_in_place(false);
    c.wait_background();
    assert_eq!(
        c.doc().song.tracks.len(),
        tracks + 2,
        "a new track for each source track"
    );
    let first = c.doc().song.tracks.iter().find(|t| t.is_audio()).unwrap();
    let clip = &first.lanes[0].clips[0];
    assert_eq!(clip.start, 0, "from the first clip of the track");
    assert!(
        clip.length >= 4 * BAR,
        "to the end of the last one: {}",
        clip.length
    );
}

#[test]
fn bounce_in_place_refuses_what_it_cannot_bounce() {
    let mut c = core_with(0);
    c.bounce_in_place(false);
    assert!(c.last_rejection().unwrap().contains("Select the clips"));
    // A frozen track's clips are hidden: unfreeze first.
    let clip = c.doc().song.track(&key("lead")).unwrap().lanes[0].clips[0].id;
    freeze(&mut c, "lead", FreezeThrough::Track);
    c.arrangement_mut().set_selected_clips(&[clip]);
    c.bounce_in_place(false);
    assert!(c.last_rejection().unwrap().contains("frozen"));
    assert!(!c.freeze_busy());
}

#[test]
fn the_menu_state_follows_the_selection_and_the_render() {
    let mut c = core_with(1);
    let none = c.freeze_menu();
    assert!(!none.can_freeze && !none.can_unfreeze && !none.can_bounce && !none.busy);
    select_track(&mut c, "lead");
    assert!(c.freeze_menu().can_freeze);
    assert!(!c.freeze_menu().can_unfreeze);
    c.freeze_tracks(FreezeThrough::Track);
    let busy = c.freeze_menu();
    assert!(busy.busy && !busy.can_freeze);
    c.wait_background();
    select_track(&mut c, "lead");
    let done = c.freeze_menu();
    assert!(!done.busy && !done.can_freeze && done.can_unfreeze);
}

#[test]
fn opening_another_project_drops_the_render() {
    let mut c = core_with(0);
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    assert!(c.freeze_busy());
    c.new_document();
    c.wait_background();
    assert!(!c.freeze_busy());
    assert!(c.doc().song.tracks.iter().all(|t| t.frozen.is_none()));
}

#[test]
fn a_normally_added_audio_track_is_routed_after_its_devices_arrive() {
    let mut c = core_with(0);
    c.sink_mut().take();
    c.add_audio_track();
    assert_new_devices_routed(&c.sink_mut().take());
}

#[test]
fn a_bounced_track_is_connected_to_the_engine_and_heard_alone() {
    let mut c = core_with(1);
    let lead_clip = c.doc().song.track(&key("lead")).unwrap().lanes[0].clips[0].id;
    c.arrangement_mut().set_selected_clips(&[lead_clip]);
    c.sink_mut().take();
    c.bounce_in_place(true);
    c.wait_background();
    assert_new_devices_routed(&c.sink_mut().take());
    // Right after its source, named and routed like any audio track.
    let order: Vec<_> = c
        .doc()
        .song
        .tracks
        .iter()
        .map(|t| t.device.clone())
        .collect();
    assert_eq!(order[0], key("lead"));
    let new = order[1].clone();
    assert!(c.doc().song.track(&new).unwrap().is_audio());
    assert!(c.doc().console.channel_of(&new).is_some());
    assert_eq!(c.doc().device(&new).unwrap().name, "Lead (bounce)");
    // The original is muted: the first bar is the bounce alone, and it is not silent.
    let out = atomik_render::project::render_doc_in(
        c.doc(),
        c.registry(),
        &atomik_render::project::ProjectOptions::default(),
        c.bundle_root(),
    )
    .unwrap();
    let bar = c.doc().sample_rate as usize * 2;
    let peak = out.channels[0][..bar]
        .iter()
        .fold(0.0_f32, |a, x| a.max(x.abs()));
    assert!(peak > 0.05, "the bounce is audible in the project: {peak}");
    c.undo();
    assert_eq!(c.doc().song.tracks.len(), 2);
    assert!(
        c.doc().console.channel_of(&new).is_none(),
        "undo removes the channel too"
    );
}

#[test]
fn unfreeze_and_keep_the_audio_connects_the_new_track_to_the_engine() {
    let mut c = core_with(0);
    freeze(&mut c, "lead", FreezeThrough::Track);
    c.sink_mut().take();
    c.unfreeze_tracks(true);
    assert_new_devices_routed(&c.sink_mut().take());
    let order: Vec<_> = c
        .doc()
        .song
        .tracks
        .iter()
        .map(|t| t.device.clone())
        .collect();
    assert_eq!(order[0], key("lead"));
    assert!(c.doc().song.track(&order[1]).unwrap().is_audio());
}

#[test]
fn a_freeze_that_finishes_during_playback_applies_at_once_without_a_restart() {
    let mut c = core_with(1);
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    c.handle_action(atomik_ui::UiAction::Transport(
        atomik_ui::TransportAction::Play,
    ));
    assert!(c.is_playing());
    c.sink_mut().take();
    c.wait_background();
    assert!(frozen(&c, "lead").is_some(), "the track is frozen");
    assert!(c.is_playing(), "playback was not stopped");
    let calls = c.sink_mut().take();
    assert!(
        !calls.iter().any(|c| matches!(c, SinkCall::Reset { .. })),
        "no engine restart under a running transport: {calls:?}"
    );
    assert!(
        calls.iter().any(|c| matches!(c, SinkCall::Song(_))),
        "the song that plays the render is submitted now"
    );
    assert!(
        c.last_rejection()
            .is_some_and(|m| m.starts_with("Froze Lead") && !m.contains("when playback stops")),
        "{:?}",
        c.last_rejection()
    );
    // Unfreeze and undo / redo of the freeze take the same live path, still playing.
    c.unfreeze_tracks(false);
    c.undo();
    c.redo();
    c.undo();
    c.undo();
    let calls = c.sink_mut().take();
    assert!(
        !calls.iter().any(|c| matches!(c, SinkCall::Reset { .. })),
        "{calls:?}"
    );
    assert!(c.is_playing());
    assert!(frozen(&c, "lead").is_none(), "undone twice: back to live");
}

#[test]
fn a_frozen_track_is_rendered_again_without_being_unfrozen() {
    let mut c = core_with(1);
    // A clip that ends with the notes, so the tail option changes the render.
    let id = c.doc().song.track(&key("lead")).unwrap().lanes[0].clips[0].id;
    c.apply_command(Command::Song(SongCommand::SetClipGeometry {
        id,
        start: 0,
        length: 2 * PPQ,
        offset: 0,
        loop_length: None,
        muted: false,
        merge: None,
    }))
    .unwrap();
    freeze(&mut c, "lead", FreezeThrough::Track);
    let first = frozen(&c, "lead").unwrap();
    assert!(first.length > 2 * PPQ, "the first render has a tail");
    select_track(&mut c, "lead");
    assert!(c.freeze_menu().can_refreeze && !c.freeze_menu().can_freeze);
    let steps = c.document.undo_depth();

    c.toggle_freeze_tail();
    c.refreeze_tracks();
    assert!(c.freeze_busy());
    assert!(
        c.freeze_progress()
            .is_some_and(|t| t.starts_with("Re-rendering Lead")),
        "{:?}",
        c.freeze_progress()
    );
    assert!(
        !c.freeze_menu().can_refreeze,
        "no second render while one runs"
    );
    assert_eq!(
        frozen(&c, "lead").as_ref(),
        Some(&first),
        "the old render plays until the new one is done"
    );
    c.wait_background();
    let second = frozen(&c, "lead").unwrap();
    assert_eq!(second.length, 2 * PPQ, "the render without the tail");
    assert_ne!(second.audio.asset, first.audio.asset);
    assert_eq!(second.effects, first.effects, "through the same effects");
    assert_eq!(c.document.undo_depth(), steps + 1, "one undo step");
    assert!(
        c.last_rejection().unwrap().contains("Rendered Lead again"),
        "{:?}",
        c.last_rejection()
    );

    c.undo();
    assert_eq!(frozen(&c, "lead").as_ref(), Some(&first), "undo");
    c.redo();
    assert_eq!(frozen(&c, "lead").as_ref(), Some(&second), "redo");
    // The track was frozen the whole time: unfreezing still restores it.
    c.unfreeze_tracks(false);
    assert!(frozen(&c, "lead").is_none());
}

#[test]
fn rendering_again_needs_a_frozen_track_and_a_render_that_still_matches() {
    let mut c = core_with(0);
    select_track(&mut c, "lead");
    assert!(!c.freeze_menu().can_refreeze);
    c.refreeze_tracks();
    assert!(c.last_rejection().unwrap().contains("frozen track"));
    assert!(!c.freeze_busy());
    freeze(&mut c, "lead", FreezeThrough::Track);
    select_track(&mut c, "lead");
    c.refreeze_tracks();
    assert!(c.freeze_busy());
    c.cancel_freeze();
    c.wait_background();
    assert!(
        frozen(&c, "lead").is_some(),
        "a stopped render keeps the old one"
    );
    assert!(
        c.last_rejection().unwrap().contains("cancelled"),
        "{:?}",
        c.last_rejection()
    );
}

#[test]
fn a_range_bounce_renders_the_locators_into_a_new_track() {
    let mut c = core_with(0);
    c.toggle_freeze_tail();
    c.apply_command(Command::Song(SongCommand::SetLoop {
        range: (BAR, 2 * BAR),
        enabled: false,
    }))
    .unwrap();
    select_track(&mut c, "lead");
    assert!(c.freeze_menu().can_bounce_range);
    let tracks = c.doc().song.tracks.len();
    let clips = c.doc().song.track(&key("lead")).unwrap().lanes[0]
        .clips
        .clone();
    c.bounce_range();
    assert!(
        c.freeze_progress()
            .is_some_and(|t| t.starts_with("Bouncing Lead")),
        "{:?}",
        c.freeze_progress()
    );
    c.wait_background();
    assert_eq!(c.doc().song.tracks.len(), tracks + 1);
    let new = &c.doc().song.tracks[1];
    assert!(new.is_audio(), "right after Lead");
    let clip = &new.lanes[0].clips[0];
    assert_eq!((clip.start, clip.length), (BAR, BAR), "exactly the range");
    assert_eq!(
        c.doc().song.track(&key("lead")).unwrap().lanes[0].clips,
        clips,
        "the originals stay"
    );
    assert!(frozen(&c, "lead").is_none());
    c.undo();
    assert_eq!(c.doc().song.tracks.len(), tracks, "one undo step");
}

#[test]
fn a_range_bounce_takes_the_range_selected_on_a_lane_for_its_track() {
    let mut c = core_with(0);
    c.toggle_freeze_tail();
    // Bass plays a bar from BAR; the selected range is the second half of it.
    c.arrangement_mut()
        .set_lane_range(key("bass"), 0, BAR + BAR / 2, 2 * BAR);
    assert!(c.freeze_menu().can_bounce_range);
    c.bounce_range();
    c.wait_background();
    let new = c
        .doc()
        .song
        .tracks
        .iter()
        .find(|t| t.is_audio())
        .expect("a bounced track");
    let clip = &new.lanes[0].clips[0];
    assert_eq!((clip.start, clip.length), (BAR + BAR / 2, BAR / 2));
    assert_eq!(c.doc().device(&new.device).unwrap().name, "Bass (bounce)");
}

#[test]
fn a_range_over_several_lanes_bounces_each_track_of_its_lanes_once() {
    let mut c = core_with(0);
    c.toggle_freeze_tail();
    // The same lane listed twice stands for one track: one bounce of the second half.
    c.arrangement_mut().set_lane_ranges(
        vec![(key("bass"), 0), (key("bass"), 0)],
        BAR + BAR / 2,
        2 * BAR,
    );
    c.bounce_range();
    c.wait_background();
    let bounced: Vec<_> = c
        .doc()
        .song
        .tracks
        .iter()
        .filter(|t| t.is_audio())
        .collect();
    assert_eq!(bounced.len(), 1, "one render for the one track");
    let clip = &bounced[0].lanes[0].clips[0];
    assert_eq!((clip.start, clip.length), (BAR + BAR / 2, BAR / 2));
}

#[test]
fn a_range_bounce_says_why_it_renders_nothing() {
    let mut c = core_with(0);
    c.bounce_range();
    assert!(c.last_rejection().unwrap().contains("Select a track"));
    // Nothing of the track plays between the locators.
    c.apply_command(Command::Song(SongCommand::SetLoop {
        range: (6 * BAR, 7 * BAR),
        enabled: false,
    }))
    .unwrap();
    select_track(&mut c, "lead");
    assert!(!c.freeze_menu().can_bounce_range);
    c.bounce_range();
    assert!(
        c.last_rejection().unwrap().contains("nothing in the range"),
        "{:?}",
        c.last_rejection()
    );
    assert!(!c.freeze_busy());
    // A frozen track is not bounced.
    c.apply_command(Command::Song(SongCommand::SetLoop {
        range: (0, BAR),
        enabled: false,
    }))
    .unwrap();
    freeze(&mut c, "lead", FreezeThrough::Track);
    select_track(&mut c, "lead");
    c.bounce_range();
    assert!(c.last_rejection().unwrap().contains("frozen"));
    assert!(!c.freeze_busy());
}

#[test]
fn a_container_instrument_and_a_container_effect_can_be_frozen() {
    let mut c = core_with(2);
    let fx = atomik_model::track_chain(c.doc(), &c.registry, &key("lead"))
        .unwrap()
        .effects;
    // The first effect and then the instrument go into containers.
    c.apply_command(Command::Container(
        atomik_model::ContainerCommand::Combine {
            keys: vec![fx[0].clone()],
            name: String::new(),
        },
    ))
    .unwrap();
    c.apply_command(Command::Container(
        atomik_model::ContainerCommand::Combine {
            keys: vec![key("lead")],
            name: String::new(),
        },
    ))
    .unwrap();
    let device = c
        .doc()
        .song
        .tracks
        .iter()
        .map(|t| t.device.clone())
        .find(|k| c.doc().device(k).is_some_and(|d| d.inner.is_some()))
        .unwrap();
    assert_ne!(device, key("bass"));
    select_track(&mut c, &device.0);
    assert!(
        c.freeze_menu().can_freeze,
        "a container track can be frozen"
    );
    c.freeze_tracks(FreezeThrough::Track);
    c.wait_background();
    let f = c.doc().song.track(&device).unwrap().frozen.clone().unwrap();
    assert_eq!(f.effects.len(), 2, "the container effect and the delay");
    assert!(!f.strip);
    // Every device of the container is out of the engine now.
    let x = c.doc().expand(&c.registry);
    assert!(
        x.devices
            .iter()
            .filter(|d| atomik_model::within(&device, &d.key) && !d.key.0.ends_with("~freeze"))
            .all(|d| d.frozen)
    );
    // Rendering it again keeps the same part of the chain.
    c.refreeze_tracks();
    c.wait_background();
    let again = c.doc().song.track(&device).unwrap().frozen.clone().unwrap();
    assert_eq!(again.effects, f.effects);
    c.unfreeze_tracks(false);
    assert!(c.doc().song.track(&device).unwrap().frozen.is_none());
}

#[test]
fn freeze_with_strip_bakes_the_whole_strip_and_refreezes_the_same_way() {
    let mut c = core_with(1);
    assert!(!c.freeze_strip() && !c.freeze_menu().strip);
    c.toggle_freeze_strip();
    assert!(c.freeze_strip() && c.freeze_menu().strip);
    freeze(&mut c, "lead", FreezeThrough::Track);
    let f = frozen(&c, "lead").unwrap();
    assert!(f.strip);
    assert_eq!(f.effects.len(), 1, "the whole insert chain");
    let channel = c.doc().console.channels[0].channel.clone();
    assert!(atomik_model::frozen_devices(c.doc()).contains(&channel));
    // The channel is edited no more while the strip is frozen.
    let e = c
        .apply_command(Command::SetParam {
            key: channel.clone(),
            param: "fader".into(),
            value: 0.3,
            merge: None,
        })
        .unwrap_err();
    assert!(e.to_string().contains("frozen"), "{e}");
    select_track(&mut c, "lead");
    c.refreeze_tracks();
    c.wait_background();
    assert!(
        frozen(&c, "lead").unwrap().strip,
        "re-rendered with the strip"
    );
    // Freezing up to a device leaves the strip alone, whatever the switch says.
    c.unfreeze_tracks(false);
    select_track(&mut c, "lead");
    c.select(Some(key("lead")));
    c.freeze_tracks(FreezeThrough::SelectedDevice);
    c.wait_background();
    assert!(!frozen(&c, "lead").unwrap().strip);
}

#[test]
fn freeze_with_strip_says_why_a_send_in_use_stops_it() {
    let mut c = core_with(0);
    c.toggle_freeze_strip();
    let channel = c.doc().console.channels[0].channel.clone();
    c.apply_command(Command::AddDevice {
        index: usize::MAX,
        type_id: "atomik.reverb".to_owned(),
        key: Some(key("verb")),
    })
    .unwrap();
    c.apply_command(Command::Console(ConsoleCommand::SetReturn {
        slot: 0,
        effect: Some(key("verb")),
    }))
    .unwrap();
    for (param, value) in [("send1.on", 1.0), ("send1.level", 0.0)] {
        c.apply_command(Command::SetParam {
            key: channel.clone(),
            param: param.into(),
            value,
            merge: None,
        })
        .unwrap();
    }
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    assert!(!c.freeze_busy(), "nothing was started");
    assert!(
        c.last_rejection().is_some_and(|m| m.contains("send")),
        "{:?}",
        c.last_rejection()
    );
    // Without the strip the same track freezes.
    c.toggle_freeze_strip();
    freeze(&mut c, "lead", FreezeThrough::Track);
    assert!(frozen(&c, "lead").is_some_and(|f| !f.strip));
}

// ------------------------------------------------------------------ CPU readout

fn cpu_sample(busy_ms: u64, budget_ms: u64) -> atomik_engine::timing::CpuSample {
    atomik_engine::timing::CpuSample {
        busy_ns: busy_ms * 1_000_000,
        budget_ns: budget_ms * 1_000_000,
    }
}

/// Gives each device of `loads` (key, percent) a reading of one second of audio at that load,
/// twice, so the readout has a figure for it.
fn feed_loads(c: &mut AppCore<RecordingSink>, loads: &[(DeviceKey, f32)], second: u64) {
    for (k, pct) in loads {
        let id = c.device_id(k).unwrap();
        c.sink_mut().cpu.insert(
            id,
            cpu_sample((*pct as u64) * 10 * second, 1000 * second + 1000),
        );
    }
    c.frame();
}

#[test]
fn a_tracks_cpu_is_the_sum_of_its_instrument_channel_and_insert_effects() {
    let mut c = core_with(2);
    let chain = atomik_model::track_chain(c.doc(), c.registry(), &key("lead")).unwrap();
    let mut loads = vec![(key("lead"), 6.0), (chain.channel.clone(), 2.0)];
    loads.push((chain.effects[0].clone(), 8.0));
    loads.push((chain.effects[1].clone(), 4.0));
    loads.push((key("bass"), 3.0));
    feed_loads(&mut c, &loads, 0);
    feed_loads(&mut c, &loads, 1);
    let tracks = c.track_cpu();
    let lead = tracks.iter().find(|t| t.track == key("lead")).unwrap();
    assert!((lead.percent - 20.0).abs() < 0.01, "{}", lead.percent);
    assert_eq!(lead.channel, chain.channel);
    assert!(lead.freezable);
    assert_eq!(tracks[0].track, key("lead"), "heaviest first");
    c.set_cpu_meters(true);
    // The console strip of the track shows the total.
    assert!((c.console().cpu_load(&chain.channel).unwrap() - 20.0).abs() < 0.01);
    c.set_cpu_meters(false);
    assert_eq!(c.console().cpu_load(&chain.channel), None);
}

#[test]
fn the_cpu_chains_follow_a_track_added_removed_or_renamed_between_passes() {
    let mut c = core_with(1);
    let lead_chain = atomik_model::track_chain(c.doc(), c.registry(), &key("lead")).unwrap();
    let mut loads = vec![
        (key("lead"), 6.0),
        (lead_chain.channel, 2.0),
        (key("bass"), 3.0),
    ];
    feed_loads(&mut c, &loads, 0);
    feed_loads(&mut c, &loads, 1);
    let names: Vec<_> = c.track_cpu().iter().map(|t| t.name.clone()).collect();
    assert_eq!(names, ["Lead", "Bass"], "heaviest first");
    // A rename shows on the next pass, in the track and in the owner of its devices.
    c.apply_command(Command::Rename {
        key: key("bass"),
        name: "Sub".into(),
    })
    .unwrap();
    feed_loads(&mut c, &loads, 2);
    assert_eq!(c.track_cpu()[1].name, "Sub");
    // A track added between two passes is summed from then on.
    c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
        index: usize::MAX,
        source: CreateSource::Type("atomik.poly-synth".into()),
        key: Some(key("pad")),
        options: CreateOptions::default(),
    }))
    .unwrap();
    loads.push((key("pad"), 20.0));
    // The first reading of a device only starts its window; the load follows with the next.
    feed_loads(&mut c, &loads, 3);
    feed_loads(&mut c, &loads, 4);
    assert_eq!(c.track_cpu().len(), 3);
    assert_eq!(
        c.track_cpu()[0].track,
        key("pad"),
        "the new track is the heaviest"
    );
    assert!(c.track_cpu()[0].percent > 0.0);
    // A track removed between two passes leaves the list.
    c.apply_command(Command::Song(SongCommand::RemoveTrack {
        device: key("bass"),
    }))
    .unwrap();
    feed_loads(&mut c, &loads, 5);
    assert!(c.track_cpu().iter().all(|t| t.track != key("bass")));
    assert_eq!(c.track_cpu().len(), 2);
}

#[test]
fn the_heaviest_devices_name_their_tracks_and_a_container_counts_once() {
    let mut c = core_with(1);
    let chain = atomik_model::track_chain(c.doc(), c.registry(), &key("lead")).unwrap();
    let verb = chain.effects[0].clone();
    let loads = vec![
        (key("lead"), 5.0),
        (verb.clone(), 9.0),
        (chain.channel, 1.0),
    ];
    feed_loads(&mut c, &loads, 0);
    feed_loads(&mut c, &loads, 1);
    let top = c.heaviest_devices(2);
    assert_eq!(top.len(), 2);
    assert_eq!(top[0].percent, 9.0);
    assert_eq!(
        top[0].track.as_deref(),
        Some("Lead"),
        "an insert says its track"
    );
    assert_eq!(top[1].name, "Lead");
    assert_eq!(top[1].track, None, "the instrument is the track");
    assert!(top[0].peak >= top[0].percent);
}

#[test]
fn the_freeze_hint_suggests_the_heaviest_freezable_track_once_and_freezes_it() {
    let mut c = core_with(1);
    let loads = vec![(key("lead"), 40.0), (key("bass"), 10.0)];
    feed_loads(&mut c, &loads, 0);
    feed_loads(&mut c, &loads, 1);
    // Not playing: nothing, however high the load.
    for t in 0..8 {
        c.transport_frame(f64::from(t));
        assert_eq!(c.cpu_hint_poll(95.0, true), None);
    }
    c.handle_action(atomik_ui::UiAction::Transport(
        atomik_ui::TransportAction::Play,
    ));
    let mut hint = None;
    for t in 10..20 {
        c.transport_frame(f64::from(t));
        hint = hint.or(c.cpu_hint_poll(95.0, true));
    }
    let hint = hint.expect("five seconds above 70 % while playing");
    assert_eq!(hint.track, key("lead"));
    assert!((hint.percent - 40.0).abs() < 0.01);
    // The track is not suggested again; the next one is.
    let mut again = Vec::new();
    for t in 20..40 {
        c.transport_frame(f64::from(t));
        again.extend(c.cpu_hint_poll(95.0, true));
    }
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].track, key("bass"));
    // Freeze runs on the suggested track whatever is selected.
    c.handle_action(atomik_ui::UiAction::Transport(
        atomik_ui::TransportAction::Stop,
    ));
    c.freeze_track_of(&hint.track);
    c.wait_background();
    assert!(frozen(&c, "lead").is_some());
    assert!(frozen(&c, "bass").is_none());
    // A new song starts a new watch.
    c.new_document();
    assert!(c.track_cpu().is_empty());
}

#[test]
fn a_frozen_track_is_never_suggested() {
    let mut c = core_with(1);
    freeze(&mut c, "lead", FreezeThrough::Track);
    let loads = vec![(key("bass"), 10.0)];
    feed_loads(&mut c, &loads, 0);
    feed_loads(&mut c, &loads, 1);
    assert!(
        c.track_cpu()
            .iter()
            .all(|t| t.track != key("lead") || !t.freezable)
    );
    c.handle_action(atomik_ui::UiAction::Transport(
        atomik_ui::TransportAction::Play,
    ));
    let mut hints = Vec::new();
    for t in 0..12 {
        c.transport_frame(f64::from(t));
        hints.extend(c.cpu_hint_poll(95.0, true));
    }
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].track, key("bass"));
}

// ------------------------------------------------------------------ in-process plugins

/// A freeze renders plugins on the worker whether the app runs them in a sandbox or in its own
/// process: the worker loads a second instance of its own from the saved state, so no setting
/// refuses it.
#[test]
fn a_freeze_renders_in_process_plugins_on_the_worker() {
    use crate::plugin_test_support::{SYNTH, add_plugin, plugin_core};
    let mut c = plugin_core(RecordingSink::new());
    assert!(
        c.plugins.freeze_isolation.is_none(),
        "the app's plugins are in its process"
    );
    add_plugin(&mut c, SYNTH, "lead");
    c.apply_command(Command::Song(SongCommand::AddTrack {
        device: key("lead"),
    }))
    .unwrap();
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: key("lead"),
        lane: 0,
        clip: notes(0, 2 * BAR),
    }))
    .unwrap();
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    c.wait_background();
    assert!(
        c.last_rejection().is_some_and(|m| m.starts_with("Froze ")),
        "{:?}",
        c.last_rejection()
    );
    let f = frozen(&c, "lead").expect("frozen without the sandbox");
    let meta = c.doc().assets.get(&f.audio.asset).expect("registered");
    assert_eq!(meta.channels, 2);
    assert!(
        f.length >= 2 * BAR,
        "the render covers the clip: {}",
        f.length
    );
}

// ------------------------------------------------------------------ the tempo while frozen

fn stale(c: &AppCore<RecordingSink>, k: &str) -> bool {
    let doc = c.doc();
    frozen(c, k).is_some_and(|f| f.is_stale(doc))
}

fn tempo(c: &AppCore<RecordingSink>) -> f64 {
    c.doc().song.tempo[0].bpm
}

/// A tempo edit is allowed while a track is frozen: the render made at the old tempo is silent
/// (never played out of step), the track renders again by itself, and the new render swaps in.
#[test]
fn a_tempo_edit_renders_the_frozen_track_again_and_the_track_is_silent_until_then() {
    let mut c = core_with(1);
    freeze(&mut c, "lead", FreezeThrough::Track);
    let old = frozen(&c, "lead").unwrap();
    assert!(!stale(&c, "lead"));
    c.apply_command(Command::SetTempo(100.0)).unwrap();
    assert!(
        stale(&c, "lead"),
        "the old render does not fit the new tempo"
    );
    assert!(c.freeze_busy(), "the app queued a render by itself");
    assert!(
        c.freeze_progress()
            .is_some_and(|t| t.starts_with("Re-rendering Lead")),
        "{:?}",
        c.freeze_progress()
    );
    assert!(
        c.last_rejection()
            .is_some_and(|m| m.contains("rendered again for the new tempo") && m.contains("silent")),
        "{:?}",
        c.last_rejection()
    );
    // Until it is done the old render stays the track's (undo needs it) but plays nothing.
    assert_eq!(frozen(&c, "lead").as_ref(), Some(&old));
    c.wait_background();
    assert!(!c.freeze_busy());
    let new = frozen(&c, "lead").unwrap();
    assert_ne!(new.audio.asset, old.audio.asset, "a new render");
    assert!(!stale(&c, "lead"), "made at the new tempo");
    assert_eq!(new.effects, old.effects, "through the same effects");
    // The 100 BPM render is longer than the 120 BPM one in ticks? No: the same ticks, more frames.
    assert!(
        c.doc().assets[&new.audio.asset].frames > c.doc().assets[&old.audio.asset].frames,
        "the same bars take longer at a slower tempo"
    );
}

/// The swap joins the tempo edit's undo step: one Undo returns the tempo and the old render
/// (still in the pool), one Redo the tempo and the new one.
#[test]
fn undo_of_a_tempo_edit_brings_the_old_render_back_with_the_old_tempo() {
    let mut c = core_with(1);
    freeze(&mut c, "lead", FreezeThrough::Track);
    let old = frozen(&c, "lead").unwrap();
    let depth = c.document.undo_depth();
    c.apply_command(Command::SetTempo(100.0)).unwrap();
    c.wait_background();
    let new = frozen(&c, "lead").unwrap();
    assert_eq!(
        c.document.undo_depth(),
        depth + 1,
        "the swap is part of the tempo step"
    );
    assert!(c.undo());
    assert_eq!(tempo(&c), 120.0);
    assert_eq!(frozen(&c, "lead").as_ref(), Some(&old));
    assert!(!stale(&c, "lead"), "the old render fits the old tempo");
    assert!(!c.freeze_busy(), "nothing to render again");
    assert!(c.doc().assets.contains_key(&old.audio.asset));
    assert!(c.redo());
    assert_eq!(tempo(&c), 100.0);
    assert_eq!(frozen(&c, "lead").as_ref(), Some(&new));
    assert!(!stale(&c, "lead"));
}

/// An edit made while the render runs ends the fold: the swap is a step of its own, and the
/// tempo step undoes to the old tempo with a silent old render that renders again.
#[test]
fn a_swap_after_other_edits_is_a_step_of_its_own() {
    let mut c = core_with(1);
    freeze(&mut c, "lead", FreezeThrough::Track);
    let depth = c.document.undo_depth();
    c.apply_command(Command::SetTempo(100.0)).unwrap();
    c.apply_command(Command::Rename {
        key: key("bass"),
        name: "Sub".into(),
    })
    .unwrap();
    c.wait_background();
    assert!(!stale(&c, "lead"));
    assert_eq!(c.document.undo_depth(), depth + 3, "tempo, rename, swap");
}

/// A drag of the tempo map waits for its end before it renders; a tempo edit that leaves the
/// render as it is (after its end) renders nothing.
#[test]
fn a_tempo_drag_renders_once_at_its_end_and_an_edit_past_the_render_renders_nothing() {
    let mut c = core_with(1);
    freeze(&mut c, "lead", FreezeThrough::Track);
    for bpm in [110.0, 105.0, 100.0] {
        c.apply_command(Command::Song(SongCommand::DragTempoMap {
            map: vec![atomik_model::TempoEvent::step(0, bpm)],
            merge: 7,
        }))
        .unwrap();
        assert!(!c.freeze_busy(), "not while the drag goes on");
    }
    c.handle_action(atomik_ui::UiAction::EndMerge);
    assert!(c.freeze_busy(), "at its end");
    c.wait_background();
    assert!(!stale(&c, "lead"));
    // A new tempo far after the render does not touch it.
    c.apply_command(Command::Song(SongCommand::SetTempoMap(vec![
        atomik_model::TempoEvent::step(0, 100.0),
        atomik_model::TempoEvent::step(40 * BAR, 140.0),
    ])))
    .unwrap();
    assert!(!c.freeze_busy() && !stale(&c, "lead"));
}

/// A tempo that changes again while the render runs: the render that ran is dropped without a
/// word and one at the last tempo takes its place.
#[test]
fn a_second_tempo_edit_replaces_the_render_that_is_running() {
    let mut c = core_with(1);
    freeze(&mut c, "lead", FreezeThrough::Track);
    c.apply_command(Command::SetTempo(100.0)).unwrap();
    assert!(c.freeze_busy());
    c.apply_command(Command::SetTempo(90.0)).unwrap();
    c.wait_background();
    assert!(!c.freeze_busy());
    assert_eq!(tempo(&c), 90.0);
    assert!(!stale(&c, "lead"), "the render fits the last tempo");
}

#[test]
fn a_freeze_that_may_not_fit_asks_first_and_goes_on_when_asked_again() {
    use crate::platform::memory::MemoryInfo;
    let mut c = core_with(1);
    c.set_memory_info(MemoryInfo {
        total: Some(8 << 30),
        available: Some(1 << 20),
    });
    select_track(&mut c, "lead");
    c.freeze_tracks(FreezeThrough::Track);
    assert!(!c.freeze_busy(), "nothing started");
    let said = c.last_rejection().unwrap();
    assert!(
        said.contains("needs about") && said.contains("is free"),
        "{said}"
    );
    assert!(frozen(&c, "lead").is_none());
    // The same freeze again goes on.
    c.freeze_tracks(FreezeThrough::Track);
    assert!(c.freeze_busy());
    c.wait_background();
    assert!(frozen(&c, "lead").is_some());
}

// ------------------------------------------------------------------ live, on a real engine

use crate::offline_sink::OfflineSink;

/// The starter project with one synth track `lead` (two bars of notes), on a real offline engine.
fn offline_core() -> AppCore<OfflineSink> {
    let mut c = AppCore::with_doc(OfflineSink::new(), new_project_doc(), None);
    c.apply_command(Command::Workflow(WorkflowCommand::CreateInstrument {
        index: usize::MAX,
        source: CreateSource::Type("atomik.poly-synth".into()),
        key: Some(key("lead")),
        options: CreateOptions::default(),
    }))
    .unwrap();
    c.apply_command(Command::Song(SongCommand::AddClip {
        device: key("lead"),
        lane: 0,
        clip: notes(0, 2 * BAR),
    }))
    .unwrap();
    c.apply_command(Command::Song(SongCommand::SetTrackFlags {
        device: key("lead"),
        muted: false,
        solo: false,
        armed: false,
    }))
    .unwrap();
    c
}

fn play_offline(c: &mut AppCore<OfflineSink>) {
    c.handle_action(atomik_ui::UiAction::Transport(
        atomik_ui::TransportAction::Play,
    ));
    // The streamer's read-ahead: frames until the transport starts.
    for _ in 0..200 {
        c.frame();
        if c.sink_mut().transport_state().playing {
            break;
        }
    }
}

fn freeze_offline(c: &mut AppCore<OfflineSink>) {
    c.arrangement_mut().set_selected_track(Some(key("lead")));
    c.freeze_tracks(FreezeThrough::Track);
    c.wait_background();
    assert!(
        c.doc().song.track(&key("lead")).unwrap().frozen.is_some(),
        "{:?}",
        c.last_rejection()
    );
}

/// What the engine plays from the block of the swap on is the frozen render: a project frozen
/// while the transport runs sounds, from there, like the same project frozen before it played.
#[test]
fn a_live_freeze_plays_the_render_from_the_swap_block_on() {
    const BLOCK: usize = 64;
    let swap_after = 40 * BLOCK;
    let after = 120 * BLOCK;

    // The reference: frozen while stopped, then played from the start.
    let mut reference = offline_core();
    freeze_offline(&mut reference);
    play_offline(&mut reference);
    let wanted = reference
        .sink_mut()
        .render_blocks(swap_after + after, BLOCK);

    // Frozen while playing: the live synth for a while, then the render.
    let mut c = offline_core();
    play_offline(&mut c);
    let mut heard = c.sink_mut().render_blocks(swap_after, BLOCK);
    let live_peak = heard[0].iter().fold(0.0_f32, |a, x| a.max(x.abs()));
    assert!(live_peak > 0.0, "the live synth is heard before the freeze");
    freeze_offline(&mut c);
    assert!(c.is_playing(), "the transport kept playing");
    let tail = c.sink_mut().render_blocks(after, BLOCK);
    for (h, t) in heard.iter_mut().zip(tail) {
        h.extend(t);
    }

    for ch in 0..2 {
        assert_eq!(
            heard[ch][swap_after..],
            wanted[ch][swap_after..],
            "channel {ch}: the render plays from the swap block on, bit for bit"
        );
    }
    let peak = wanted[0][swap_after..]
        .iter()
        .fold(0.0_f32, |a, x| a.max(x.abs()));
    assert!(peak > 0.0, "the render is not silence: {peak}");

    // Undo and redo of the freeze are live too, and the engine accepts every removal.
    for step in 0..2 {
        if step == 0 {
            c.undo();
        } else {
            c.redo();
        }
        assert!(c.is_playing());
        assert!(
            c.last_rejection().is_none_or(|m| !m.starts_with("engine")),
            "{:?}",
            c.last_rejection()
        );
    }
    assert!(c.doc().song.track(&key("lead")).unwrap().frozen.is_some());
}

/// Unfreezing while the transport runs puts the live chain back without stopping.
#[test]
fn a_live_unfreeze_brings_the_chain_back_while_playing() {
    const BLOCK: usize = 64;
    let mut c = offline_core();
    freeze_offline(&mut c);
    play_offline(&mut c);
    c.sink_mut().render_blocks(10 * BLOCK, BLOCK);
    c.unfreeze_tracks(false);
    assert!(c.is_playing());
    // The engine took the synth and the routing without a restart: the track sounds again from
    // the position it is at, so a note that starts later is heard.
    let out = c.sink_mut().render_blocks(500 * BLOCK, BLOCK);
    assert!(
        out[0].iter().any(|x| x.abs() > 0.0),
        "{:?}",
        c.last_rejection()
    );
    assert!(c.sink_mut().transport_state().playing);
    assert!(
        c.last_rejection().is_none_or(|m| !m.contains("engine")),
        "{:?}",
        c.last_rejection()
    );
}
