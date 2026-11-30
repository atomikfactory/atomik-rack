//! The ARA commands: Attach, Detach (both kinds) and MakeUnique are one undo step each and undo
//! restores the document exactly; the three syncs are not undo steps; a split and a duplicate
//! share the edit; a clip pasted into another song keeps its sound and loses the edit; Attach
//! refuses what an ARA edit cannot sit on, each time with its message.

mod common;

use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_model::song::flatten_audio;
use atomik_model::{
    AraBlob, AraCommand, AraEditId, AraRender, AraSessionInfo, AudioClipContent, ClipContent,
    ClipId, ClipSnapshot, Command, Document, FadeCurve, ModelError, PitchEdit, RackDoc,
    SongCommand, WorkflowCommand,
};
use common::audio::*;
use common::song::*;
use common::*;
use proptest::prelude::*;

const SR: u32 = 48_000;

fn plugin(n: u8) -> PluginRef {
    PluginRef {
        format: PluginFormat::Vst3,
        id: format!("{n:02x}").repeat(16),
    }
}

fn info() -> AraSessionInfo {
    AraSessionInfo {
        name: "Test ARA".into(),
        vendor: "Nobody".into(),
        version: "1.0".into(),
        url: String::new(),
        archive_id: "test.archive".into(),
    }
}

fn attach(clips: &[ClipId], p: u8) -> Command {
    Command::Ara(AraCommand::Attach {
        clips: clips.to_vec(),
        plugin: plugin(p),
        info: info(),
    })
}

fn detach(clips: &[ClipId], keep_sound: bool) -> Command {
    Command::Ara(AraCommand::Detach {
        clips: clips.to_vec(),
        keep_sound,
    })
}

fn unique(clips: &[ClipId]) -> Command {
    Command::Ara(AraCommand::MakeUnique {
        clips: clips.to_vec(),
    })
}

/// Assets 1 (480 000 frames), 2 (96 000), 3 (200 000, the render) and 4 (96 000 at 44.1 kHz),
/// one audio track and two clips of asset 1 and one of asset 2.
fn setup() -> (atomik_device_sdk::Registry, Document, [ClipId; 3]) {
    let reg = audio_registry();
    let mut d = with_audio_track(&reg);
    d.apply(register(3, 200_000), &reg).unwrap();
    d.apply(
        Command::RegisterAsset {
            hash: hash(4),
            meta: atomik_model::AssetMeta {
                channels: 2,
                sample_rate: 44_100,
                frames: 96_000,
                original_name: "slow.wav".into(),
            },
        },
        &reg,
    )
    .unwrap();
    let mut ids = Vec::new();
    for (start, n) in [(0, 1), (BAR, 1), (2 * BAR, 2)] {
        d.apply(add_audio_clip("audio-track", start, BAR, n), &reg)
            .unwrap();
        ids.push(last(&d));
    }
    (reg, d, [ids[0], ids[1], ids[2]])
}

fn audio_of(d: &Document, id: ClipId) -> AudioClipContent {
    let ClipContent::Audio(a) = &doc_clip(d.doc(), id).content else {
        panic!("not audio")
    };
    a.clone()
}

fn message(e: &ModelError) -> String {
    e.to_string()
}

fn refused(d: &mut Document, reg: &atomik_device_sdk::Registry, c: Command) -> String {
    let before = d.doc().clone();
    let e = d.apply(c, reg).expect_err("the command must be refused");
    assert_eq!(d.doc(), &before, "a refused command changes nothing");
    message(&e)
}

fn set_render(d: &mut Document, reg: &atomik_device_sdk::Registry, edit: AraEditId, start: u64) {
    d.apply(
        Command::Ara(AraCommand::SyncRender {
            edit,
            render: Some(AraRender {
                asset: hash(3),
                start,
                frames: 200_000,
                generation: 0,
            }),
        }),
        reg,
    )
    .unwrap();
}

// ---------------------------------------------------------------------------- attach

#[test]
fn attach_makes_one_edit_per_distinct_asset_and_one_undo_step() {
    let (reg, mut d, [a, b, c]) = setup();
    let before = d.doc().clone();
    let depth = d.undo_depth();
    d.apply(attach(&[a, b, c], 1), &reg).unwrap();
    assert_eq!(d.undo_depth(), depth + 1, "one step for three clips");
    assert_eq!(d.undo_label(), Some("Edit with ARA Plugin"));
    let ara = &d.doc().ara;
    assert_eq!(ara.edits.len(), 2, "clips a and b share asset 1");
    assert_eq!(audio_of(&d, a).ara, audio_of(&d, b).ara);
    assert_ne!(audio_of(&d, a).ara, audio_of(&d, c).ara);
    assert_eq!(ara.sessions.len(), 1);
    assert_eq!(ara.sessions[0].plugin, plugin(1));
    assert_eq!(ara.sessions[0].info, info());
    let sources: Vec<u64> = ara.edits.values().map(|e| e.source).collect();
    assert_ne!(sources[0], sources[1], "one source number per asset");
    assert!(
        ara.edits
            .values()
            .all(|e| e.generation == 0 && e.render.is_none())
    );
    d.undo().unwrap();
    assert_eq!(d.doc().song, before.song);
    assert!(d.doc().ara.edits.is_empty() && d.doc().ara.sessions.is_empty());
    d.redo().unwrap();
    assert_eq!(d.doc().ara.edits.len(), 2);
    assert_eq!(audio_of(&d, a).ara, audio_of(&d, b).ara);
}

#[test]
fn a_second_attach_with_the_same_plugin_keeps_one_session_and_one_source_per_asset() {
    let (reg, mut d, [a, b, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    d.apply(attach(&[b], 1), &reg).unwrap();
    let ara = &d.doc().ara;
    assert_eq!(ara.sessions.len(), 1);
    assert_eq!(ara.edits.len(), 2);
    let sources: Vec<u64> = ara.edits.values().map(|e| e.source).collect();
    assert_eq!(
        sources[0], sources[1],
        "the same asset is one source in the session"
    );
    // Attaching a clip that already has the edit of this plugin is refused as a no-op.
    let m = refused(&mut d, &reg, attach(&[a], 1));
    assert!(m.contains("already edited with this plugin"), "{m}");
}

#[test]
fn attach_refuses_what_an_edit_cannot_sit_on() {
    let (reg, mut d, [a, b, _]) = setup();
    // A clip with pitch edits (the built-in vocal pitch edits do not combine with ARA).
    d.apply(
        sc(SongCommand::SetPitchEdits {
            id: a,
            edits: vec![PitchEdit {
                src_start: 1000,
                src_end: 5000,
                shift_cents: 100,
                drift: 0,
                vibrato_keep: true,
            }],
            merge: None,
        }),
        &reg,
    )
    .unwrap();
    let m = refused(&mut d, &reg, attach(&[a], 1));
    assert!(m.contains("has pitch edits"), "{m}");
    // A clip at another sample rate than the project.
    d.apply(add_audio_clip("audio-track", 4 * BAR, BAR, 4), &reg)
        .unwrap();
    let slow = last(&d);
    let m = refused(&mut d, &reg, attach(&[slow], 1));
    assert!(m.contains("44100 Hz") && m.contains("48000 Hz"), "{m}");
    // A clip another ARA plugin already edits.
    d.apply(attach(&[b], 1), &reg).unwrap();
    let m = refused(&mut d, &reg, attach(&[b], 2));
    assert!(m.contains("already edited with another ARA plugin"), "{m}");
    // Unknown clip, no clips, a clip twice.
    assert!(matches!(
        d.apply(attach(&[ClipId(999)], 1), &reg),
        Err(ModelError::UnknownKey(_))
    ));
    assert!(refused(&mut d, &reg, attach(&[], 1)).contains("no clips"));
    assert!(refused(&mut d, &reg, attach(&[slow, slow], 1)).contains("listed twice"));
}

#[test]
fn attach_refuses_a_note_clip_with_its_message() {
    let (reg, mut d, _) = setup();
    d.apply(add(0, SYNTH, Some("synth")), &reg).unwrap();
    d.apply(add_track("synth"), &reg).unwrap();
    d.apply(
        add_clip("synth", 0, notes_clip(0, BAR, vec![note(0, 480, 60, 0.8)])),
        &reg,
    )
    .unwrap();
    let id = last(&d);
    let m = refused(&mut d, &reg, attach(&[id], 1));
    assert!(m.contains("not an audio clip"), "{m}");
}

#[test]
fn ara_commands_on_a_frozen_track_are_refused_like_other_clip_edits() {
    // A frozen audio track: attach first, then freeze the track.
    let (reg, mut d, [a, b, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    let frozen = atomik_model::Frozen {
        start: 0,
        length: 3 * BAR,
        audio: audio(2),
        effects: Vec::new(),
        strip: false,
    };
    let froze = d.apply(
        sc(SongCommand::FreezeTrack {
            device: key("audio-track"),
            frozen,
        }),
        &reg,
    );
    froze.expect("the audio track freezes");
    for c in [attach(&[b], 1), detach(&[a], true), unique(&[a])] {
        let m = refused(&mut d, &reg, c);
        assert!(m.contains("is frozen"), "{m}");
    }
}

// ---------------------------------------------------------------------------- detach

#[test]
fn detach_discarding_the_edit_plays_the_asset_again_and_undo_brings_the_edit_back() {
    let (reg, mut d, [a, _, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    let edit = *d.doc().ara.edits.keys().next().unwrap();
    set_render(&mut d, &reg, edit, 0);
    let before = d.doc().clone();
    let depth = d.undo_depth();
    d.apply(detach(&[a], false), &reg).unwrap();
    assert_eq!(d.undo_depth(), depth + 1);
    let plain = audio_of(&d, a);
    assert_eq!((plain.ara, plain.asset.as_str()), (None, hash(1).as_str()));
    assert!(
        d.doc().ara.edits.is_empty() && d.doc().ara.sessions.is_empty(),
        "the last reference took the edit and the session with it"
    );
    d.undo().unwrap();
    assert_eq!(
        d.doc(),
        &before,
        "undo brings the edit back with its render"
    );
    d.redo().unwrap();
    assert!(d.doc().ara.edits.is_empty());
}

#[test]
fn detach_keeping_the_sound_makes_a_plain_clip_on_the_render() {
    let (reg, mut d, [a, _, _]) = setup();
    let mut moved = audio_of(&d, a);
    moved.source_offset = 5_000;
    moved.gain_db = -3.0;
    moved.fade_in = 480;
    set_audio_content(&mut d, &reg, a, moved);
    d.apply(attach(&[a], 1), &reg).unwrap();
    let edit = *d.doc().ara.edits.keys().next().unwrap();
    set_render(&mut d, &reg, edit, 1_000);
    let playing_before = {
        let r = flatten_audio(
            d.doc().song.track(&key("audio-track")).unwrap(),
            &d.doc().song,
            SR,
            &d.doc().ara,
        );
        (r[0].asset.clone(), r[0].source_offset)
    };
    assert_eq!(playing_before, (hash(3), 4_000));
    d.apply(detach(&[a], true), &reg).unwrap();
    let plain = audio_of(&d, a);
    assert_eq!(plain.ara, None);
    assert_eq!(plain.asset, hash(3), "the asset is the render");
    assert_eq!(
        plain.source_offset, 4_000,
        "the offset is where the render holds the source frame"
    );
    assert_eq!(
        (plain.gain_db, plain.fade_in),
        (-3.0, 480),
        "the clip's own settings stay"
    );
    let r = flatten_audio(
        d.doc().song.track(&key("audio-track")).unwrap(),
        &d.doc().song,
        SR,
        &d.doc().ara,
    );
    assert_eq!(
        (r[0].asset.clone(), r[0].source_offset),
        playing_before,
        "it plays the same"
    );
}

#[test]
fn detach_keeping_the_sound_without_a_render_keeps_the_asset() {
    let (reg, mut d, [a, _, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    d.apply(detach(&[a], true), &reg).unwrap();
    let plain = audio_of(&d, a);
    assert_eq!(
        (plain.ara, plain.asset.as_str(), plain.source_offset),
        (None, hash(1).as_str(), 0)
    );
    let m = refused(&mut d, &reg, detach(&[a], false));
    assert!(m.contains("has no ARA edit"), "{m}");
}

#[test]
fn deleting_the_last_clip_of_an_edit_removes_it_and_undo_brings_it_back() {
    let (reg, mut d, [a, b, _]) = setup();
    d.apply(attach(&[a, b], 1), &reg).unwrap();
    let edit = *d.doc().ara.edits.keys().next().unwrap();
    set_render(&mut d, &reg, edit, 0);
    d.apply(sc(SongCommand::RemoveClip { id: a }), &reg)
        .unwrap();
    assert_eq!(d.doc().ara.edits.len(), 1, "clip b still points at it");
    let before = d.doc().clone();
    d.apply(sc(SongCommand::RemoveClip { id: b }), &reg)
        .unwrap();
    assert!(d.doc().ara.edits.is_empty() && d.doc().ara.sessions.is_empty());
    d.undo().unwrap();
    assert_eq!(d.doc(), &before);
}

// ------------------------------------------------------------------ sharing and unique

#[test]
fn a_split_and_a_duplicate_share_the_edit() {
    let (reg, mut d, [a, _, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    let edit = audio_of(&d, a).ara.unwrap();
    d.apply(sc(SongCommand::SplitClip { id: a, at: BAR / 2 }), &reg)
        .unwrap();
    let right = last(&d);
    assert_eq!(
        audio_of(&d, right).ara,
        Some(edit),
        "the split halves share the edit"
    );
    d.apply(
        sc(SongCommand::DuplicateClip {
            id: a,
            start: 8 * BAR,
        }),
        &reg,
    )
    .unwrap();
    let copy = last(&d);
    assert_eq!(audio_of(&d, copy).ara, Some(edit));
    assert_eq!(d.doc().ara.edits.len(), 1, "still one edit for three clips");
}

#[test]
fn make_unique_clones_the_edit_for_the_selected_clips() {
    let (reg, mut d, [a, b, _]) = setup();
    d.apply(attach(&[a, b], 1), &reg).unwrap();
    let shared = audio_of(&d, a).ara.unwrap();
    set_render(&mut d, &reg, shared, 100);
    d.apply(Command::Ara(AraCommand::Touch { edit: shared }), &reg)
        .unwrap();
    let before = d.doc().clone();
    let depth = d.undo_depth();
    d.apply(unique(&[b]), &reg).unwrap();
    assert_eq!(d.undo_depth(), depth + 1);
    assert_eq!(d.undo_label(), Some("Make ARA Edit Unique"));
    let new = audio_of(&d, b).ara.unwrap();
    assert_ne!(new, shared);
    assert_eq!(audio_of(&d, a).ara, Some(shared));
    let (old_edit, new_edit) = (&d.doc().ara.edits[&shared], &d.doc().ara.edits[&new]);
    assert_eq!(
        (
            old_edit.asset.as_str(),
            old_edit.source,
            old_edit.generation,
            old_edit.render.clone()
        ),
        (
            new_edit.asset.as_str(),
            new_edit.source,
            new_edit.generation,
            new_edit.render.clone()
        ),
        "the clone starts as the edit it came from"
    );
    d.undo().unwrap();
    assert_eq!(d.doc().song, before.song);
    assert_eq!(d.doc().ara.edits.len(), 1);
    // Selecting every clip of the edit leaves nothing to separate.
    let m = refused(&mut d, &reg, unique(&[a, b]));
    assert!(m.contains("not shared"), "{m}");
    let m = refused(&mut d, &reg, unique(&[ClipId(3)]));
    assert!(m.contains("no ARA edit") || m.contains("not shared"), "{m}");
}

// --------------------------------------------------------------------------- the syncs

#[test]
fn the_syncs_are_not_undo_steps() {
    let (reg, mut d, [a, _, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    let edit = audio_of(&d, a).ara.unwrap();
    let depth = d.undo_depth();
    let revision = d.revision();
    set_render(&mut d, &reg, edit, 0);
    d.apply(Command::Ara(AraCommand::Touch { edit }), &reg)
        .unwrap();
    d.apply(
        Command::Ara(AraCommand::SyncArchive {
            plugin: plugin(1),
            archive: Some(AraBlob {
                hash: hash(9),
                bytes: 1234,
            }),
            view_state: None,
        }),
        &reg,
    )
    .unwrap();
    assert_eq!(d.undo_depth(), depth, "no step was added");
    assert_ne!(d.revision(), revision);
    let e = &d.doc().ara.edits[&edit];
    assert_eq!(e.generation, 1);
    assert!(e.render.is_some());
    assert_eq!(
        d.doc().ara.sessions[0].archive.as_ref().unwrap().bytes,
        1234
    );
    // Undoing the attach takes the edit away; the syncs do not come back with a redo (the
    // plugin and the app send them again).
    d.undo().unwrap();
    assert!(d.doc().ara.edits.is_empty());
}

#[test]
fn the_syncs_check_what_they_name() {
    let (reg, mut d, [a, _, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    let edit = audio_of(&d, a).ara.unwrap();
    let render = |asset: String, start: u64, frames: u64| AraRender {
        asset,
        start,
        frames,
        generation: 0,
    };
    let sync = |edit, render| Command::Ara(AraCommand::SyncRender { edit, render });
    assert!(refused(&mut d, &reg, sync(AraEditId(77), None)).contains("does not exist"));
    assert!(
        refused(&mut d, &reg, sync(edit, Some(render(hash(8), 0, 10)))).contains("not in the pool")
    );
    assert!(
        refused(&mut d, &reg, sync(edit, Some(render(hash(3), 0, 300_000))))
            .contains("holds 200000")
    );
    assert!(
        refused(
            &mut d,
            &reg,
            sync(edit, Some(render(hash(3), 400_000, 100_000)))
        )
        .contains("ends beyond its source")
    );
    assert!(refused(&mut d, &reg, sync(edit, Some(render(hash(4), 0, 10)))).contains("44100 Hz"));
    assert!(
        refused(
            &mut d,
            &reg,
            Command::Ara(AraCommand::SyncArchive {
                plugin: plugin(7),
                archive: None,
                view_state: None
            })
        )
        .contains("no session")
    );
    assert!(
        refused(
            &mut d,
            &reg,
            Command::Ara(AraCommand::SyncArchive {
                plugin: plugin(1),
                archive: Some(AraBlob {
                    hash: "nothex".into(),
                    bytes: 1
                }),
                view_state: None
            })
        )
        .contains("not a valid archive id")
    );
}

// ------------------------------------------------------- other commands and the clip rules

#[test]
fn an_ara_clip_takes_no_pitch_edits_and_keeps_its_edit_through_content_changes() {
    let (reg, mut d, [a, _, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    let edit = audio_of(&d, a).ara;
    let m = refused(
        &mut d,
        &reg,
        sc(SongCommand::SetPitchEdits {
            id: a,
            edits: vec![PitchEdit {
                src_start: 10,
                src_end: 900,
                shift_cents: 50,
                drift: 0,
                vibrato_keep: true,
            }],
            merge: None,
        }),
    );
    assert!(m.contains("remove the ARA edit"), "{m}");
    let mut c = audio_of(&d, a);
    c.gain_db = -6.0;
    c.fade_curve = FadeCurve::SCurve;
    set_audio_content(&mut d, &reg, a, c);
    assert_eq!(audio_of(&d, a).ara, edit);
    // A clip may not name an edit that does not exist or one made from another asset.
    let mut c = audio_of(&d, a);
    c.ara = Some(AraEditId(40));
    let m = refused(
        &mut d,
        &reg,
        sc(SongCommand::SetAudioClip {
            id: a,
            start: 0,
            length: BAR,
            muted: false,
            content: c,
            merge: None,
        }),
    );
    assert!(m.contains("does not exist"), "{m}");
    let mut c = audio_of(&d, a);
    c.asset = hash(2);
    let m = refused(
        &mut d,
        &reg,
        sc(SongCommand::SetAudioClip {
            id: a,
            start: 0,
            length: BAR,
            muted: false,
            content: c,
            merge: None,
        }),
    );
    assert!(m.contains("was made from"), "{m}");
}

#[test]
fn relink_moves_the_edit_to_the_new_source_and_marks_the_render_out_of_date() {
    let (reg, mut d, [a, _, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    let edit = audio_of(&d, a).ara.unwrap();
    set_render(&mut d, &reg, edit, 0);
    d.apply(register(5, 480_000), &reg).unwrap();
    d.apply(
        Command::RelinkAsset {
            from: hash(1),
            to: hash(5),
        },
        &reg,
    )
    .unwrap();
    assert_eq!(audio_of(&d, a).asset, hash(5));
    let e = &d.doc().ara.edits[&edit];
    assert_eq!(e.asset, hash(5));
    assert_eq!(e.generation, 1, "the render was made from other audio");
    assert!(e.render_out_of_date());
    assert!(d.doc().validate().is_ok());
    d.undo().unwrap();
    assert_eq!(d.doc().ara.edits[&edit].asset, hash(1));
    assert_eq!(d.doc().ara.edits[&edit].generation, 0);
}

#[test]
fn the_assets_an_edit_uses_are_referenced() {
    let (reg, mut d, [a, _, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    let edit = audio_of(&d, a).ara.unwrap();
    assert!(!d.doc().referenced_assets().contains(&hash(3)));
    set_render(&mut d, &reg, edit, 0);
    let used = d.doc().referenced_assets();
    assert!(used.contains(&hash(1)) && used.contains(&hash(3)));
    let usage = d.doc().asset_usage();
    assert_eq!(usage[&hash(3)].renders, 1);
    assert!(usage[&hash(3)].assigned());
}

// ------------------------------------------------------------------------------ pasting

#[test]
fn a_paste_into_another_song_is_a_plain_clip_on_the_render() {
    let (reg, mut d, [a, _, _]) = setup();
    d.apply(attach(&[a], 1), &reg).unwrap();
    let edit = audio_of(&d, a).ara.unwrap();
    set_render(&mut d, &reg, edit, 0);
    let snapshot = ClipSnapshot::capture(d.doc(), &[a]).unwrap();
    assert!(snapshot.entries[0].plain.is_some());
    assert!(
        snapshot.assets.contains_key(&hash(3)),
        "the render travels in the pool entries"
    );
    // Inside the song the paste keeps the edit (the same edit, shared).
    d.apply(
        Command::Workflow(WorkflowCommand::PasteClips {
            track: Some(key("audio-track")),
            lane: None,
            at_tick: 8 * BAR,
            clips: snapshot.clone(),
        }),
        &reg,
    )
    .unwrap();
    assert_eq!(audio_of(&d, last(&d)).ara, Some(edit));
    // Into a song that has no such edit it is a plain clip on the render.
    let mut other = with_audio_track(&reg);
    other.apply(register(3, 200_000), &reg).unwrap();
    other
        .apply(
            Command::Workflow(WorkflowCommand::PasteClips {
                track: Some(key("audio-track")),
                lane: None,
                at_tick: 0,
                clips: snapshot,
            }),
            &reg,
        )
        .unwrap();
    let pasted = audio_of(&other, last(&other));
    assert_eq!(
        (pasted.ara, pasted.asset.as_str()),
        (None, hash(3).as_str())
    );
    assert!(other.doc().ara.is_empty());
}

// ------------------------------------------------------------- undo exactness (property)

#[derive(Debug, Clone)]
enum Op {
    Attach(usize, u8),
    Detach(usize, bool),
    Unique(usize),
    Split(usize),
    Duplicate(usize),
    Remove(usize),
    Move(usize, i64),
    Render(usize),
    Touch(usize),
}

fn op() -> impl Strategy<Value = Op> {
    let i = || 0usize..16;
    prop_oneof![
        4 => (i(), 1u8..=2).prop_map(|(c, p)| Op::Attach(c, p)),
        2 => (i(), any::<bool>()).prop_map(|(c, k)| Op::Detach(c, k)),
        2 => i().prop_map(Op::Unique),
        3 => i().prop_map(Op::Split),
        3 => i().prop_map(Op::Duplicate),
        2 => i().prop_map(Op::Remove),
        2 => (i(), 0i64..6).prop_map(|(c, b)| Op::Move(c, b * BAR)),
        2 => i().prop_map(Op::Render),
        1 => i().prop_map(Op::Touch),
    ]
}

fn clip_ids(d: &RackDoc) -> Vec<ClipId> {
    d.song
        .track(&key("audio-track"))
        .map(|t| t.lanes[0].clips.iter().map(|c| c.id).collect())
        .unwrap_or_default()
}

fn resolve(o: &Op, d: &RackDoc) -> Option<(Command, bool)> {
    let ids = clip_ids(d);
    let pick = |i: &usize| ids.get(i % ids.len().max(1)).copied();
    let clip = |i: &usize| pick(i).map(|id| doc_clip(d, id).clone());
    Some(match o {
        Op::Attach(i, p) => (attach(&[pick(i)?], *p), true),
        Op::Detach(i, k) => (detach(&[pick(i)?], *k), true),
        Op::Unique(i) => (unique(&[pick(i)?]), true),
        Op::Split(i) => {
            let c = clip(i)?;
            (
                sc(SongCommand::SplitClip {
                    id: c.id,
                    at: c.start + c.length / 2,
                }),
                true,
            )
        }
        Op::Duplicate(i) => {
            let c = clip(i)?;
            (
                sc(SongCommand::DuplicateClip {
                    id: c.id,
                    start: c.start + c.length,
                }),
                true,
            )
        }
        Op::Remove(i) => (sc(SongCommand::RemoveClip { id: pick(i)? }), true),
        Op::Move(i, to) => {
            let c = clip(i)?;
            (
                sc(SongCommand::SetClipGeometry {
                    id: c.id,
                    start: *to,
                    length: c.length,
                    offset: c.offset,
                    loop_length: c.loop_length,
                    muted: c.muted,
                    merge: None,
                }),
                true,
            )
        }
        Op::Render(i) => {
            let edit = match &clip(i)?.content {
                ClipContent::Audio(a) => a.ara?,
                _ => return None,
            };
            (
                Command::Ara(AraCommand::SyncRender {
                    edit,
                    render: Some(AraRender {
                        asset: hash(3),
                        start: 0,
                        frames: 200_000,
                        generation: 0,
                    }),
                }),
                false,
            )
        }
        Op::Touch(i) => {
            let edit = match &clip(i)?.content {
                ClipContent::Audio(a) => a.ara?,
                _ => return None,
            };
            (Command::Ara(AraCommand::Touch { edit }), false)
        }
    })
}

/// The document with the counter that never goes back set aside.
fn normal(d: &Document) -> RackDoc {
    let mut doc = d.doc().clone();
    doc.ara.next_edit = 0;
    doc
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Undo and redo restore the document exactly over any command sequence with splits,
    /// duplicates, moves and deletes; the syncs are not steps.
    #[test]
    fn undo_and_redo_restore_the_document_exactly(ops in prop::collection::vec(op(), 1..24)) {
        let (reg, mut d, _) = setup();
        // States after every undoable step, taken with the syncs that came before it applied.
        let mut states: Vec<RackDoc> = vec![normal(&d)];
        let mut steps = 0usize;
        for o in &ops {
            let Some((c, undoable)) = resolve(o, d.doc()) else { continue };
            let depth = d.undo_depth();
            if d.apply(c, &reg).is_err() {
                continue;
            }
            prop_assert!(d.doc().validate().is_ok(), "{:?}", d.doc().validate());
            if undoable {
                prop_assert_eq!(d.undo_depth(), depth + 1);
                steps += 1;
                states.push(normal(&d));
            } else {
                prop_assert_eq!(d.undo_depth(), depth, "a sync is not an undo step");
                // The sync changed the current state; the recorded one follows it.
                *states.last_mut().unwrap() = normal(&d);
            }
        }
        // Undo everything: the song is the initial one and no edit is left over.
        for _ in 0..steps {
            prop_assert!(d.undo().is_some());
            prop_assert!(d.doc().validate().is_ok(), "{:?}", d.doc().validate());
        }
        prop_assert_eq!(&d.doc().song, &states[0].song);
        prop_assert!(d.doc().ara.edits.is_empty() && d.doc().ara.sessions.is_empty());
        // Redo everything: the song is the final one again.
        for _ in 0..steps {
            prop_assert!(d.redo().is_some());
            prop_assert!(d.doc().validate().is_ok(), "{:?}", d.doc().validate());
        }
        prop_assert_eq!(&d.doc().song, &states[steps].song);
        let refs: std::collections::BTreeSet<_> = d
            .doc()
            .song
            .tracks
            .iter()
            .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter()))
            .filter_map(|c| match &c.content { ClipContent::Audio(a) => a.ara, _ => None })
            .collect();
        let have: std::collections::BTreeSet<_> = d.doc().ara.edits.keys().copied().collect();
        prop_assert_eq!(refs, have, "the edits are exactly the ones the clips point at");
    }

    /// Undoing step by step lands on each earlier state's song.
    #[test]
    fn each_undo_lands_on_the_song_before_its_step(ops in prop::collection::vec(op(), 1..16)) {
        let (reg, mut d, _) = setup();
        let mut songs = vec![d.doc().song.clone()];
        for o in &ops {
            let Some((c, undoable)) = resolve(o, d.doc()) else { continue };
            if d.apply(c, &reg).is_err() {
                continue;
            }
            if undoable {
                songs.push(d.doc().song.clone());
            }
        }
        while songs.len() > 1 {
            songs.pop();
            prop_assert!(d.undo().is_some());
            prop_assert_eq!(&d.doc().song, songs.last().unwrap());
        }
    }
}
